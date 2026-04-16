use anyhow::{Context, Result};
use std::path::PathBuf;
use tracing::info;

use crate::config::Config;

pub async fn execute(db_path: PathBuf, config_path: PathBuf) -> Result<()> {
    // Ensure database exists
    if !db_path.exists() {
        anyhow::bail!(
            "Database not found at: {}. Run 'migrations init' first.",
            db_path.display()
        );
    }

    // Load configuration
    let config = Config::load(&config_path)?;

    println!("╔═══════════════════════════════════════════════════════════╗");
    println!("║              MIGRATION PLAN (Dry Run)                     ║");
    println!("╚═══════════════════════════════════════════════════════════╝");
    println!();
    println!("Name:          {}", config.name);
    println!();

    // Display source
    println!("Source:");
    match &config.source {
        crate::config::SourceConfigSpec::Filesystem { path, filter } => {
            println!("  Type:        Filesystem");
            println!("  Path:        {}", path);
            if let Some(f) = filter {
                println!("  Filter:      {}", f);
            }
        }
        crate::config::SourceConfigSpec::S3 { bucket, prefix, region } => {
            println!("  Type:        S3");
            println!("  Bucket:      {}", bucket);
            println!("  Prefix:      {}", prefix);
            println!("  Region:      {}", region);
        }
        crate::config::SourceConfigSpec::Azure {
            account,
            container,
            prefix,
        } => {
            println!("  Type:        Azure Blob Storage");
            println!("  Account:     {}", account);
            println!("  Container:   {}", container);
            println!("  Prefix:      {}", prefix);
        }
    }
    println!();

    // Display destination
    println!("Destination:");
    match &config.destination {
        crate::config::DestinationConfigSpec::Filesystem { path } => {
            println!("  Type:        Filesystem");
            println!("  Path:        {}", path);
        }
        crate::config::DestinationConfigSpec::S3 {
            bucket,
            prefix,
            storage_class,
        } => {
            println!("  Type:        S3");
            println!("  Bucket:      {}", bucket);
            println!("  Prefix:      {}", prefix);
            println!("  Storage:     {}", storage_class);
        }
        crate::config::DestinationConfigSpec::Azure {
            account,
            container,
            tier,
        } => {
            println!("  Type:        Azure Blob Storage");
            println!("  Account:     {}", account);
            println!("  Container:   {}", container);
            println!("  Tier:        {}", tier);
        }
    }
    println!();

    // Display options
    println!("Options:");
    println!("  Compression: {}", config.options.compress.as_deref().unwrap_or("none"));
    println!("  Encryption:  {}", if config.options.encrypt { "yes" } else { "no" });
    println!("  Verify:      {}", if config.options.verify { "yes" } else { "no" });
    if let Some(days) = config.options.retention_days {
        println!("  Retention:   {} days", days);
    }
    println!();

    // Scan source to get file count
    match &config.source {
        crate::config::SourceConfigSpec::Filesystem { path, filter } => {
            use adapters_fs::FilesystemSource;
            use migrations_core::Source;

            let source = FilesystemSource::new(path, filter.as_deref())
                .with_context(|| format!("Failed to open source: {}", path))?;

            let files = source.list_files().await?;
            let total_size: u64 = files.iter().map(|f| f.size_bytes).sum();

            println!("Found {} files to migrate", files.len());
            println!("Total size: {} bytes ({:.2} MB)", 
                total_size, 
                total_size as f64 / 1_048_576.0
            );

            if files.len() <= 10 {
                println!();
                println!("Files:");
                for file in &files {
                    println!("  - {} ({} bytes)", file.source_path, file.size_bytes);
                }
            } else {
                println!();
                println!("First 10 files:");
                for file in files.iter().take(10) {
                    println!("  - {} ({} bytes)", file.source_path, file.size_bytes);
                }
                println!("  ... and {} more", files.len() - 10);
            }
        }
        _ => {
            println!("Note: File scanning for cloud sources will occur during run.");
        }
    }

    println!();
    println!("To execute this migration, run:");
    println!("  migrations run --config {}", config_path.display());

    info!("Plan generated for: {}", config.name);
    Ok(())
}
