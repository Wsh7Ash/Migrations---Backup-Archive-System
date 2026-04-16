use anyhow::{Context, Result};
use db::Database;
use migrations_core::{ArchiveQuery, ArchiveStatus, FileId, MigrationId, RestoreOptions};
use std::path::PathBuf;

pub async fn execute(
    db_path: PathBuf,
    migration_id: Option<MigrationId>,
    file_id: Option<FileId>,
    tags: Vec<String>,
    path_pattern: Option<String>,
    dest: PathBuf,
    overwrite: bool,
) -> Result<()> {
    if !db_path.exists() {
        anyhow::bail!(
            "Database not found at: {}. Run 'migrations init' first.",
            db_path.display()
        );
    }

    // Create destination directory if needed
    tokio::fs::create_dir_all(&dest).await?;

    let db = Database::open(&db_path)?;

    // Build query
    let mut query = ArchiveQuery {
        tags,
        source_path_pattern: path_pattern,
        status: Some(ArchiveStatus::Active),
        ..Default::default()
    };

    if let Some(mid) = migration_id {
        query.migration_id = Some(mid);
    }

    let files = db.query_files(&query)?;

    if files.is_empty() {
        println!("No files found matching the restore criteria.");
        return Ok(());
    }

    println!("Found {} file(s) to restore", files.len());
    println!("Destination: {}", dest.display());
    println!();

    let mut restored = 0;
    let mut failed = 0;

    for file in &files {
        // Check if file already exists
        let dest_path = dest.join(&file.source_path);
        
        if dest_path.exists() && !overwrite {
            println!("  ⊘ {} - already exists (use --overwrite)", file.source_path);
            continue;
        }

        // Create parent directories
        if let Some(parent) = dest_path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }

        // For filesystem-to-filesystem restore, copy from destination_path
        // This is a simplified restore - full implementation would read from the stored location
        match tokio::fs::copy(&file.destination_path, &dest_path).await {
            Ok(bytes) => {
                restored += 1;
                println!("  ✓ {} -> {} ({} bytes)", 
                    file.source_path, 
                    dest_path.display(),
                    bytes
                );
                
                // Update file status
                let _ = db.update_file_status(file.file_id, ArchiveStatus::Restored);
            }
            Err(e) => {
                failed += 1;
                println!("  ✗ {} - failed: {}", file.source_path, e);
            }
        }
    }

    println!();
    println!("Restore complete: {} restored, {} failed", restored, failed);

    Ok(())
}
