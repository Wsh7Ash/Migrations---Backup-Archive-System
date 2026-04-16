//! Common types used throughout the migrations system

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Unique identifier for a file in the archive
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FileId(pub Uuid);

impl FileId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for FileId {
    fn default() -> Self {
        Self::new()
    }
}

impl From<Uuid> for FileId {
    fn from(uuid: Uuid) -> Self {
        Self(uuid)
    }
}

impl From<FileId> for Uuid {
    fn from(id: FileId) -> Self {
        id.0
    }
}

/// Unique identifier for a migration job
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MigrationId(pub Uuid);

impl MigrationId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for MigrationId {
    fn default() -> Self {
        Self::new()
    }
}

impl From<Uuid> for MigrationId {
    fn from(uuid: Uuid) -> Self {
        Self(uuid)
    }
}

impl From<MigrationId> for Uuid {
    fn from(id: MigrationId) -> Self {
        id.0
    }
}

/// Record of a file stored in the archive
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveRecord {
    pub file_id: FileId,
    pub migration_id: MigrationId,
    pub source_path: String,
    pub destination_path: String,
    pub original_size: u64,
    pub stored_size: u64,
    pub checksum: String,
    pub compression: Option<String>,
    pub encryption: Option<String>,
    pub content_type: Option<String>,
    pub tags: Vec<String>,
    pub stored_at: DateTime<Utc>,
    pub retention_until: Option<DateTime<Utc>>,
    pub verified_at: Option<DateTime<Utc>>,
    pub status: ArchiveStatus,
}

/// Status of a file in the archive
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArchiveStatus {
    Active,
    Restored,
    Expired,
    Deleted,
}

/// Query parameters for searching the archive
#[derive(Debug, Clone, Default)]
pub struct ArchiveQuery {
    pub migration_id: Option<MigrationId>,
    pub source_path_pattern: Option<String>,
    pub tags: Vec<String>,
    pub date_from: Option<DateTime<Utc>>,
    pub date_to: Option<DateTime<Utc>>,
    pub status: Option<ArchiveStatus>,
}

/// Statistics for a migration
#[derive(Debug, Clone, Default)]
pub struct MigrationStats {
    pub files_total: u64,
    pub files_success: u64,
    pub files_failed: u64,
    pub bytes_total: u64,
    pub bytes_transferred: u64,
    pub bytes_stored: u64,
}

/// Progress information during a migration
#[derive(Debug, Clone)]
pub struct MigrationProgress {
    pub migration_id: MigrationId,
    pub current_file: String,
    pub files_processed: u64,
    pub files_total: u64,
    pub bytes_processed: u64,
    pub bytes_total: u64,
    pub percent_complete: f64,
    pub estimated_seconds_remaining: Option<u64>,
}

/// Options for restore operations
#[derive(Debug, Clone, Default)]
pub struct RestoreOptions {
    pub overwrite_existing: bool,
    pub verify_checksums: bool,
    pub preserve_timestamps: bool,
}

/// Result of a restore operation
#[derive(Debug, Clone)]
pub struct RestoreResult {
    pub files_restored: u64,
    pub files_failed: u64,
    pub bytes_restored: u64,
    pub destination_path: String,
}
