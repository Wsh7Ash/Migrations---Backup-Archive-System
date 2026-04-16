use anyhow::{Context, Result};
use db::Database;
use indicatif::{ProgressBar, ProgressStyle};
use migrations_core::{ArchiveRecord, ArchiveStatus, FileId, FileMetadata, MigrationId, MigrationStatus};
use std::path::PathBuf;
use std::time::Instant;
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use crate::config::Config;
use crate::engine::MigrationEngine;

pub async fn execute(db_path: PathBuf, config_path: PathBuf, yes: bool) -> Result<()> {
    // Ensure database exists
    if !db_path.exists() {
        anyhow::bail!(
            "Database not found at: {}. Run 'migrations init' first.",
            db_path.display()
        );
    }

    // Load configuration
    let config = Config::load(&config_path)?;

    // Confirm with user
    if !yes {
        println!("This will run migration: {}", config.name);
        println!("Source:      {:?}", config.source);
        println!("Destination: {:?}", config.destination);
        print!("Continue? [y/N]: ");
        use std::io::Write;
        std::io::stdout().flush()?;
        
        let mut input = String::new();
        std::io::stdin().read_line(&mut input)?;
        
        if !input.trim().eq_ignore_ascii_case("y") {
            println!("Aborted.");
            return Ok(());
        }
    }

    // Open database
    let db = Database::open(&db_path)?;

    // Create migration record
    let migration_id = MigrationId::new();
    let config_json = serde_json::to_string(&config)?;
    db.record_migration(migration_id, &config.name, &config_json)?;

    info!(migration_id = %migration_id.0, "Starting migration");

    // Create engine and run
    let engine = MigrationEngine::new(db.clone());
    let result = engine.run(&config, migration_id).await?;

    // Update status
    let status = if result.errors.is_empty() {
        MigrationStatus::Completed
    } else if result.files_processed > 0 {
        MigrationStatus::Completed // Partial completion
    } else {
        MigrationStatus::Failed
    };
    
    db.update_migration_status(migration_id, status)?;

    // Print results
    println!();
    println!("╔═══════════════════════════════════════════════════════════╗");
    println!("║                 MIGRATION COMPLETE                        ║");
    println!("╚═══════════════════════════════════════════════════════════╝");
    println!();
    println!("Migration ID:  {}", migration_id.0);
    println!("Files:         {} / {} processed", result.files_processed, result.files_total);
    println!("Bytes:         {} / {} transferred", result.bytes_processed, result.bytes_total);
    println!("Duration:      {:?}", result.completed_at.map(|c| c - result.started_at).unwrap_or_default());
    
    if !result.errors.is_empty() {
        println!();
        println!("⚠ {} errors occurred:", result.errors.len());
        for (i, err) in result.errors.iter().take(5).enumerate() {
            println!("  {}. {}", i + 1, err);
        }
        if result.errors.len() > 5 {
            println!("  ... and {} more", result.errors.len() - 5);
        }
    }

    info!("Migration {} completed with {} errors", migration_id.0, result.errors.len());
    Ok(())
}
