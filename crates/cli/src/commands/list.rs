use anyhow::{Context, Result};
use db::Database;
use migrations_core::ArchiveQuery;
use std::path::PathBuf;

pub async fn execute(db_path: PathBuf, query: ArchiveQuery, limit: usize) -> Result<()> {
    if !db_path.exists() {
        anyhow::bail!(
            "Database not found at: {}. Run 'migrations init' first.",
            db_path.display()
        );
    }

    let db = Database::open(&db_path)?;
    let files = db.query_files(&query)?;

    if files.is_empty() {
        println!("No files found matching the query.");
        return Ok(());
    }

    let display_count = files.len().min(limit);
    let total_count = files.len();

    println!("Found {} file(s):", total_count);
    println!();
    println!("{:<36} {:<20} {:>12} {:<10} {}",
        "File ID", "Source Path", "Size", "Status", "Stored At"
    );
    println!("{}", "-".repeat(100));

    for file in files.iter().take(display_count) {
        let size_str = format_size(file.original_size);
        let status = format!("{:?}", file.status).to_lowercase();
        let stored = file.stored_at.format("%Y-%m-%d %H:%M");
        let path = if file.source_path.len() > 18 {
            format!("{}...", &file.source_path[..15])
        } else {
            file.source_path.clone()
        };

        println!("{:<36} {:<20} {:>12} {:<10} {}",
            file.file_id.0.to_string(),
            path,
            size_str,
            status,
            stored
        );
    }

    if total_count > display_count {
        println!();
        println!("... and {} more (use --limit to see more)", total_count - display_count);
    }

    Ok(())
}

fn format_size(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit_index = 0;

    while size >= 1024.0 && unit_index < UNITS.len() - 1 {
        size /= 1024.0;
        unit_index += 1;
    }

    format!("{:.1} {}", size, UNITS[unit_index])
}
