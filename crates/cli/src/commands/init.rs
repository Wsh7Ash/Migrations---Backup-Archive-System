use anyhow::{Context, Result};
use std::path::PathBuf;
use tracing::info;

pub async fn execute(db_path: PathBuf, force: bool) -> Result<()> {
    // Create parent directory if needed
    if let Some(parent) = db_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .with_context(|| format!("Failed to create directory: {}", parent.display()))?;
    }

    // Check if database already exists
    if db_path.exists() && !force {
        println!("Database already exists at: {}", db_path.display());
        println!("Use --force to re-initialize (this will not delete existing data)");
        return Ok(());
    }

    // Initialize database
    db::Database::open(&db_path)
        .with_context(|| format!("Failed to initialize database at: {}", db_path.display()))?;

    info!(path = %db_path.display(), "Database initialized successfully");
    println!("✓ Database initialized at: {}", db_path.display());

    Ok(())
}
