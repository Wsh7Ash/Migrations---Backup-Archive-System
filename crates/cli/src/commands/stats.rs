use anyhow::{Context, Result};
use db::Database;
use migrations_core::MigrationId;
use std::path::PathBuf;

pub async fn execute(db_path: PathBuf, migration_id: MigrationId) -> Result<()> {
    if !db_path.exists() {
        anyhow::bail!(
            "Database not found at: {}. Run 'migrations init' first.",
            db_path.display()
        );
    }

    let db = Database::open(&db_path)?;
    let stats = db.get_migration_stats(migration_id)?;

    println!("╔═══════════════════════════════════════════════════════════╗");
    println!("║              MIGRATION STATISTICS                         ║");
    println!("╚═══════════════════════════════════════════════════════════╝");
    println!();
    println!("Migration ID: {}", migration_id.0);
    println!();
    println!("Files:");
    println!("  Total:    {}", stats.files_total);
    println!("  Success:  {}", stats.files_success);
    println!("  Failed:   {}", stats.files_failed);
    println!();
    println!("Size:");
    println!("  Original: {} bytes", stats.bytes_total);
    println!("  Stored:   {} bytes", stats.bytes_stored);
    
    if stats.bytes_total > 0 {
        let ratio = stats.bytes_stored as f64 / stats.bytes_total as f64;
        println!("  Ratio:    {:.2}%", ratio * 100.0);
    }

    Ok(())
}
