use chrono::{DateTime, Utc};
use migrations_core::{
    ArchiveQuery, ArchiveRecord, ArchiveStatus, Error, FileId, MigrationId, MigrationResult,
    MigrationStats, MigrationStatus, Result,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tracing::{debug, info, warn};
use uuid::Uuid;

pub mod schema;

use schema::*;

/// Database connection pool for migrations metadata
#[derive(Debug, Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    /// Open or create a database at the given path
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        let conn = Connection::open(path).map_err(|e| Error::Database(e.to_string()))?;

        // Enable foreign keys
        conn.execute("PRAGMA foreign_keys = ON", [])
            .map_err(|e| Error::Database(e.to_string()))?;

        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };

        // Initialize schema
        db.init_schema()?;

        info!("Database initialized successfully");
        Ok(db)
    }

    /// Create an in-memory database (for testing)
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().map_err(|e| Error::Database(e.to_string()))?;

        conn.execute("PRAGMA foreign_keys = ON", [])
            .map_err(|e| Error::Database(e.to_string()))?;

        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };

        db.init_schema()?;

        Ok(db)
    }

    fn init_schema(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();

        // Create migrations table
        conn.execute(MIGRATIONS_TABLE_SQL, [])
            .map_err(|e| Error::Database(e.to_string()))?;

        // Create files table
        conn.execute(FILES_TABLE_SQL, [])
            .map_err(|e| Error::Database(e.to_string()))?;

        // Create tags table
        conn.execute(TAGS_TABLE_SQL, [])
            .map_err(|e| Error::Database(e.to_string()))?;

        // Create indexes
        conn.execute("CREATE INDEX IF NOT EXISTS idx_files_migration_id ON files(migration_id)", [])
            .map_err(|e| Error::Database(e.to_string()))?;

        conn.execute("CREATE INDEX IF NOT EXISTS idx_files_source_path ON files(source_path)", [])
            .map_err(|e| Error::Database(e.to_string()))?;

        conn.execute("CREATE INDEX IF NOT EXISTS idx_files_status ON files(status)", [])
            .map_err(|e| Error::Database(e.to_string()))?;

        conn.execute("CREATE INDEX IF NOT EXISTS idx_files_stored_at ON files(stored_at)", [])
            .map_err(|e| Error::Database(e.to_string()))?;

        conn.execute("CREATE INDEX IF NOT EXISTS idx_tags_file_id ON tags(file_id)", [])
            .map_err(|e| Error::Database(e.to_string()))?;

        conn.execute("CREATE INDEX IF NOT EXISTS idx_tags_tag ON tags(tag)", [])
            .map_err(|e| Error::Database(e.to_string()))?;

        debug!("Database schema initialized");
        Ok(())
    }

    /// Record a new migration
    pub fn record_migration(&self, id: MigrationId, name: &str, config_json: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now();

        conn.execute(
            "INSERT INTO migrations (id, name, config, status, created_at, started_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id.0.to_string(),
                name,
                config_json,
                "pending",
                now,
                now
            ],
        )
        .map_err(|e| Error::Database(e.to_string()))?;

        debug!(migration_id = %id.0, "Recorded migration");
        Ok(())
    }

    /// Update migration status
    pub fn update_migration_status(&self, id: MigrationId, status: MigrationStatus) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let status_str = match status {
            MigrationStatus::Pending => "pending",
            MigrationStatus::InProgress => "in_progress",
            MigrationStatus::Completed => "completed",
            MigrationStatus::Failed => "failed",
            MigrationStatus::Verified => "verified",
        };

        let completed_at = if status == MigrationStatus::Completed {
            Some(Utc::now())
        } else {
            None
        };

        conn.execute(
            "UPDATE migrations SET status = ?1, completed_at = ?2 WHERE id = ?3",
            params![status_str, completed_at, id.0.to_string()],
        )
        .map_err(|e| Error::Database(e.to_string()))?;

        Ok(())
    }

    /// Record a file in the archive
    pub fn record_file(&self, record: &ArchiveRecord) -> Result<()> {
        let conn = self.conn.lock().unwrap();

        conn.execute(
            "INSERT INTO files (id, migration_id, source_path, destination_path, original_size, stored_size, checksum, compression, encryption, content_type, stored_at, retention_until, status) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                record.file_id.0.to_string(),
                record.migration_id.0.to_string(),
                record.source_path,
                record.destination_path,
                record.original_size as i64,
                record.stored_size as i64,
                record.checksum,
                record.compression,
                record.encryption,
                record.content_type,
                record.stored_at,
                record.retention_until,
                format!("{:?}", record.status).to_lowercase(),
            ],
        )
        .map_err(|e| Error::Database(e.to_string()))?;

        // Insert tags
        for tag in &record.tags {
            conn.execute(
                "INSERT INTO tags (file_id, tag) VALUES (?1, ?2)",
                params![record.file_id.0.to_string(), tag],
            )
            .map_err(|e| Error::Database(e.to_string()))?;
        }

        debug!(file_id = %record.file_id.0, "Recorded file");
        Ok(())
    }

    /// Query files in the archive
    pub fn query_files(&self, query: &ArchiveQuery) -> Result<Vec<ArchiveRecord>> {
        let conn = self.conn.lock().unwrap();

        let mut sql = String::from(
            "SELECT f.id, f.migration_id, f.source_path, f.destination_path, f.original_size, f.stored_size, f.checksum, f.compression, f.encryption, f.content_type, f.stored_at, f.retention_until, f.verified_at, f.status FROM files f WHERE 1=1"
        );
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(migration_id) = &query.migration_id {
            sql.push_str(" AND f.migration_id = ?");
            params.push(Box::new(migration_id.0.to_string()));
        }

        if let Some(pattern) = &query.source_path_pattern {
            sql.push_str(" AND f.source_path LIKE ?");
            params.push(Box::new(format!("%{}%", pattern)));
        }

        if let Some(date_from) = query.date_from {
            sql.push_str(" AND f.stored_at >= ?");
            params.push(Box::new(date_from));
        }

        if let Some(date_to) = query.date_to {
            sql.push_str(" AND f.stored_at <= ?");
            params.push(Box::new(date_to));
        }

        if let Some(status) = query.status {
            sql.push_str(" AND f.status = ?");
            params.push(Box::new(format!("{:?}", status).to_lowercase()));
        }

        // Handle tags with subquery
        if !query.tags.is_empty() {
            let placeholders: Vec<String> = query.tags.iter().map(|_| "?".to_string()).collect();
            sql.push_str(&format!(
                " AND f.id IN (SELECT file_id FROM tags WHERE tag IN ({}))",
                placeholders.join(", ")
            ));
            for tag in &query.tags {
                params.push(Box::new(tag.clone()));
            }
        }

        sql.push_str(" ORDER BY f.stored_at DESC");

        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| Error::Database(e.to_string()))?;

        let param_refs: Vec<&dyn rusqlite::ToSql> = params
            .iter()
            .map(|p| p.as_ref())
            .collect();

        let records = stmt
            .query_map(&param_refs[..], |row| {
                let id: String = row.get(0)?;
                let migration_id: String = row.get(1)?;
                let status: String = row.get(13)?;

                let status = match status.as_str() {
                    "active" => ArchiveStatus::Active,
                    "restored" => ArchiveStatus::Restored,
                    "expired" => ArchiveStatus::Expired,
                    "deleted" => ArchiveStatus::Deleted,
                    _ => ArchiveStatus::Active,
                };

                // Get tags for this file
                let tags: Vec<String> = conn
                    .prepare("SELECT tag FROM tags WHERE file_id = ?")
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?
                    .query_map([id.clone()], |row| row.get(0))?
                    .filter_map(|t| t.ok())
                    .collect();

                Ok(ArchiveRecord {
                    file_id: FileId(Uuid::parse_str(&id).unwrap()),
                    migration_id: MigrationId(Uuid::parse_str(&migration_id).unwrap()),
                    source_path: row.get(2)?,
                    destination_path: row.get(3)?,
                    original_size: row.get::<_, i64>(4)? as u64,
                    stored_size: row.get::<_, i64>(5)? as u64,
                    checksum: row.get(6)?,
                    compression: row.get(7)?,
                    encryption: row.get(8)?,
                    content_type: row.get(9)?,
                    stored_at: row.get(10)?,
                    retention_until: row.get(11)?,
                    verified_at: row.get(12)?,
                    status,
                    tags,
                })
            })
            .map_err(|e| Error::Database(e.to_string()))?;

        let result: Vec<_> = records.filter_map(|r| r.ok()).collect();
        Ok(result)
    }

    /// Get migration statistics
    pub fn get_migration_stats(&self, migration_id: MigrationId) -> Result<MigrationStats> {
        let conn = self.conn.lock().unwrap();

        let files_total: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM files WHERE migration_id = ?",
                [migration_id.0.to_string()],
                |row| row.get(0),
            )
            .map_err(|e| Error::Database(e.to_string()))?;

        let files_success: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM files WHERE migration_id = ? AND status = 'active'",
                [migration_id.0.to_string()],
                |row| row.get(0),
            )
            .map_err(|e| Error::Database(e.to_string()))?;

        let bytes_total: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(original_size), 0) FROM files WHERE migration_id = ?",
                [migration_id.0.to_string()],
                |row| row.get(0),
            )
            .map_err(|e| Error::Database(e.to_string()))?;

        let bytes_stored: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(stored_size), 0) FROM files WHERE migration_id = ?",
                [migration_id.0.to_string()],
                |row| row.get(0),
            )
            .map_err(|e| Error::Database(e.to_string()))?;

        Ok(MigrationStats {
            files_total: files_total as u64,
            files_success: files_success as u64,
            files_failed: (files_total - files_success) as u64,
            bytes_total: bytes_total as u64,
            bytes_transferred: bytes_total as u64,
            bytes_stored: bytes_stored as u64,
        })
    }

    /// Mark a file as verified
    pub fn mark_file_verified(&self, file_id: FileId) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now();

        conn.execute(
            "UPDATE files SET verified_at = ?1 WHERE id = ?2",
            params![now, file_id.0.to_string()],
        )
        .map_err(|e| Error::Database(e.to_string()))?;

        Ok(())
    }

    /// Update file status
    pub fn update_file_status(&self, file_id: FileId, status: ArchiveStatus) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let status_str = format!("{:?}", status).to_lowercase();

        conn.execute(
            "UPDATE files SET status = ?1 WHERE id = ?2",
            params![status_str, file_id.0.to_string()],
        )
        .map_err(|e| Error::Database(e.to_string()))?;

        Ok(())
    }

    /// Get a file record by ID
    pub fn get_file(&self, file_id: FileId) -> Result<Option<ArchiveRecord>> {
        let conn = self.conn.lock().unwrap();

        let mut stmt = conn
            .prepare(
                "SELECT f.id, f.migration_id, f.source_path, f.destination_path, f.original_size, f.stored_size, f.checksum, f.compression, f.encryption, f.content_type, f.stored_at, f.retention_until, f.verified_at, f.status FROM files f WHERE f.id = ?"
            )
            .map_err(|e| Error::Database(e.to_string()))?;

        let record = stmt
            .query_row([file_id.0.to_string()], |row| {
                let id: String = row.get(0)?;
                let migration_id: String = row.get(1)?;
                let status: String = row.get(13)?;

                let status = match status.as_str() {
                    "active" => ArchiveStatus::Active,
                    "restored" => ArchiveStatus::Restored,
                    "expired" => ArchiveStatus::Expired,
                    "deleted" => ArchiveStatus::Deleted,
                    _ => ArchiveStatus::Active,
                };

                let tags: Vec<String> = conn
                    .prepare("SELECT tag FROM tags WHERE file_id = ?")
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?
                    .query_map([id.clone()], |row| row.get(0))?
                    .filter_map(|t| t.ok())
                    .collect();

                Ok(ArchiveRecord {
                    file_id: FileId(Uuid::parse_str(&id).unwrap()),
                    migration_id: MigrationId(Uuid::parse_str(&migration_id).unwrap()),
                    source_path: row.get(2)?,
                    destination_path: row.get(3)?,
                    original_size: row.get::<_, i64>(4)? as u64,
                    stored_size: row.get::<_, i64>(5)? as u64,
                    checksum: row.get(6)?,
                    compression: row.get(7)?,
                    encryption: row.get(8)?,
                    content_type: row.get(9)?,
                    stored_at: row.get(10)?,
                    retention_until: row.get(11)?,
                    verified_at: row.get(12)?,
                    status,
                    tags,
                })
            })
            .optional()
            .map_err(|e| Error::Database(e.to_string()))?;

        Ok(record)
    }
}

