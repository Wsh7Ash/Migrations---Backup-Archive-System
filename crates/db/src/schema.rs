//! Database schema definitions

pub const MIGRATIONS_TABLE_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS migrations (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    config TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    created_at TIMESTAMP NOT NULL,
    started_at TIMESTAMP,
    completed_at TIMESTAMP,
    error_message TEXT
)
"#;

pub const FILES_TABLE_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS files (
    id TEXT PRIMARY KEY,
    migration_id TEXT NOT NULL,
    source_path TEXT NOT NULL,
    destination_path TEXT NOT NULL,
    original_size INTEGER NOT NULL,
    stored_size INTEGER NOT NULL,
    checksum TEXT NOT NULL,
    compression TEXT,
    encryption TEXT,
    content_type TEXT,
    stored_at TIMESTAMP NOT NULL,
    retention_until TIMESTAMP,
    verified_at TIMESTAMP,
    status TEXT NOT NULL DEFAULT 'active',
    FOREIGN KEY (migration_id) REFERENCES migrations(id) ON DELETE CASCADE
)
"#;

pub const TAGS_TABLE_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS tags (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    file_id TEXT NOT NULL,
    tag TEXT NOT NULL,
    FOREIGN KEY (file_id) REFERENCES files(id) ON DELETE CASCADE
)
"#;
