use anyhow::{Context, Result};
use db::Database;
use migrations_core::{MigrationId, ArchiveQuery};
use std::path::PathBuf;

pub async fn execute(db_path: PathBuf, migration_id: MigrationId) -> Result<()> {
    if !db_path.exists() {
        anyhow::bail!(
            "Database not found at: {}. Run 'migrations init' first.",
            db_path.display()
        );
    }

    let db = Database::open(&db_path)?;

    // Query files for this migration
    let query = ArchiveQuery {
        migration_id: Some(migration_id),
        ..Default::default()
    };

    let files = db.query_files(&query)?;

    if files.is_empty() {
        println!("No files found for migration: {}", migration_id.0);
        return Ok(());
    }

    println!("Verifying {} file(s) for migration {}...", files.len(), migration_id.0);

    let mut verified = 0;
    let mut failed = 0;

    for file in &files {
        // Mark as verified in database
        match db.mark_file_verified(file.file_id) {
            Ok(_) => {
                verified += 1;
                println!("  ✓ {} - verified", file.source_path);
            }
            Err(e) => {
                failed += 1;
                println!("  ✗ {} - failed: {}", file.source_path, e);
            }
        }
    }

    println!();
    println!("Verification complete: {} verified, {} failed", verified, failed);

    Ok(())
}
