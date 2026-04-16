use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use clap::{Parser, Subcommand};
use db::Database;
use indicatif::{ProgressBar, ProgressStyle};
use migrations_core::{
    ArchiveQuery, ArchiveRecord, ArchiveStatus, CompressionAlgorithm, DestinationConfig,
    FileId, FileMetadata, FileEntry, MigrationConfig, MigrationOptions, MigrationResult,
    MigrationStatus, SourceConfig, WrittenFileInfo,
};
use adapters_fs::{FilesystemSource, FilesystemDestination};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::{debug, error, info, warn};
use uuid::Uuid;

mod commands;
mod config;
mod engine;

use commands::*;
use config::Config;
use engine::MigrationEngine;

#[derive(Parser)]
#[command(name = "migrations")]
#[command(about = "Backup & Archive Migration System")]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Path to database file
    #[arg(short, long, global = true, default_value = "~/.migrations/migrations.db")]
    database: PathBuf,

    /// Enable verbose logging
    #[arg(short, long, global = true)]
    verbose: bool,
}

#[derive(Subcommand)]
enum Commands {
    /// Initialize the migrations database
    Init {
        /// Force re-initialization if database exists
        #[arg(short, long)]
        force: bool,
    },

    /// Plan a migration (dry run)
    Plan {
        /// Path to configuration file
        #[arg(short, long)]
        config: PathBuf,
    },

    /// Run a migration
    Run {
        /// Path to configuration file
        #[arg(short, long)]
        config: PathBuf,

        /// Skip confirmation prompt
        #[arg(short, long)]
        yes: bool,
    },

    /// List archived files
    Ls {
        /// Migration ID to filter by
        #[arg(short, long)]
        migration: Option<uuid::Uuid>,

        /// Tag to filter by
        #[arg(short, long)]
        tag: Vec<String>,

        /// Date from (ISO 8601)
        #[arg(long)]
        from: Option<DateTime<Utc>>,

        /// Date to (ISO 8601)
        #[arg(long)]
        to: Option<DateTime<Utc>>,

        /// Path pattern to search
        #[arg(short, long)]
        path: Option<String>,

        /// Status filter
        #[arg(short, long)]
        status: Option<String>,

        /// Limit results
        #[arg(short, long, default_value = "100")]
        limit: usize,
    },

    /// Restore files from archive
    Restore {
        /// Migration ID to restore from
        #[arg(short, long)]
        migration: Option<uuid::Uuid>,

        /// Specific file ID to restore
        #[arg(short, long)]
        file: Option<uuid::Uuid>,

        /// Tag to filter by
        #[arg(short, long)]
        tag: Vec<String>,

        /// Path pattern to filter
        #[arg(short, long)]
        path: Option<String>,

        /// Destination directory for restored files
        #[arg(short, long)]
        dest: PathBuf,

        /// Overwrite existing files
        #[arg(long)]
        overwrite: bool,
    },

    /// Verify migration integrity
    Verify {
        /// Migration ID to verify
        migration: uuid::Uuid,
    },

    /// Show statistics for a migration
    Stats {
        /// Migration ID
        migration: uuid::Uuid,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    // Initialize logging
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(if cli.verbose {
            tracing::Level::DEBUG
        } else {
            tracing::Level::INFO
        })
        .with_writer(std::io::stderr)
        .finish();

    tracing::subscriber::set_global_default(subscriber)?;

    // Expand database path
    let db_path = expand_path(&cli.database)?;

    match cli.command {
        Commands::Init { force } => {
            commands::init::execute(db_path, force).await?;
        }
        Commands::Plan { config } => {
            let config_path = expand_path(&config)?;
            commands::plan::execute(db_path, config_path).await?;
        }
        Commands::Run { config, yes } => {
            let config_path = expand_path(&config)?;
            commands::run::execute(db_path, config_path, yes).await?;
        }
        Commands::Ls {
            migration,
            tag,
            from,
            to,
            path,
            status,
            limit,
        } => {
            commands::list::execute(
                db_path,
                ArchiveQuery {
                    migration_id: migration.map(|u| u.into()),
                    source_path_pattern: path,
                    tags: tag,
                    date_from: from,
                    date_to: to,
                    status: status.and_then(|s| parse_status(&s)),
                },
                limit,
            )
            .await?;
        }
        Commands::Restore {
            migration,
            file,
            tag,
            path,
            dest,
            overwrite,
        } => {
            let dest_path = expand_path(&dest)?;
            commands::restore::execute(
                db_path,
                migration.map(|u| u.into()),
                file.map(|u| u.into()),
                tag,
                path,
                dest_path,
                overwrite,
            )
            .await?;
        }
        Commands::Verify { migration } => {
            commands::verify::execute(db_path, migration.into()).await?;
        }
        Commands::Stats { migration } => {
            commands::stats::execute(db_path, migration.into()).await?;
        }
    }

    Ok(())
}

fn expand_path(path: &Path) -> Result<PathBuf> {
    let path_str = path.to_string_lossy();
    if path_str.starts_with("~/") {
        let home = dirs::home_dir().context("Could not find home directory")?;
        Ok(home.join(&path_str[2..]))
    } else {
        Ok(path.to_path_buf())
    }
}

fn parse_status(s: &str) -> Option<ArchiveStatus> {
    match s.to_lowercase().as_str() {
        "active" => Some(ArchiveStatus::Active),
        "restored" => Some(ArchiveStatus::Restored),
        "expired" => Some(ArchiveStatus::Expired),
        "deleted" => Some(ArchiveStatus::Deleted),
        _ => None,
    }
}
