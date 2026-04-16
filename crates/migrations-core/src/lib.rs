use async_trait::async_trait;
use bytes::Bytes;
use chrono::{DateTime, Utc};
use std::fmt::Debug;
use std::pin::Pin;
use std::sync::Arc;
use uuid::Uuid;

pub mod error;
pub mod types;

pub use error::{Error, Result};
pub use types::*;

/// A stream of file data chunks
pub type DataStream = Pin<Box<dyn futures::Stream<Item = Result<Bytes>> + Send>>;

/// Represents a file to be migrated
#[derive(Debug, Clone)]
pub struct FileEntry {
    pub id: Uuid,
    pub source_path: String,
    pub size_bytes: u64,
    pub modified_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub checksum: Option<String>,
    pub metadata: FileMetadata,
}

/// Metadata associated with a file
#[derive(Debug, Clone, Default)]
pub struct FileMetadata {
    pub content_type: Option<String>,
    pub tags: Vec<String>,
    pub custom: serde_json::Map<String, serde_json::Value>,
}

/// Status of a migration operation
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MigrationStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
    Verified,
}

/// Configuration for a migration job
#[derive(Debug, Clone)]
pub struct MigrationConfig {
    pub id: Uuid,
    pub name: String,
    pub source: SourceConfig,
    pub destination: DestinationConfig,
    pub options: MigrationOptions,
    pub created_at: DateTime<Utc>,
}

/// Source configuration
#[derive(Debug, Clone)]
pub enum SourceConfig {
    Filesystem { path: String, filter: Option<String> },
    S3 { bucket: String, prefix: String, region: String },
    Azure { account: String, container: String, prefix: String },
    Gcs { bucket: String, prefix: String },
}

/// Destination configuration
#[derive(Debug, Clone)]
pub enum DestinationConfig {
    Filesystem { path: String },
    S3 { bucket: String, prefix: String, storage_class: String },
    Azure { account: String, container: String, tier: String },
    Gcs { bucket: String, storage_class: String },
}

/// Migration processing options
#[derive(Debug, Clone, Default)]
pub struct MigrationOptions {
    pub compress: Option<CompressionAlgorithm>,
    pub encrypt: bool,
    pub verify: bool,
    pub retention_days: Option<u32>,
    pub dry_run: bool,
}

/// Compression algorithms supported
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompressionAlgorithm {
    Zstd { level: i32 },
    Lz4,
}

/// A source that files can be read from
#[async_trait]
pub trait Source: Send + Sync + Debug {
    /// List all files available at this source
    async fn list_files(&self) -> Result<Vec<FileEntry>>;

    /// Open a file for reading, returning a stream of chunks
    async fn read_file(&self, entry: &FileEntry) -> Result<DataStream>;

    /// Get the configuration for this source
    fn config(&self) -> &SourceConfig;
}

/// A destination that files can be written to
#[async_trait]
pub trait Destination: Send + Sync + Debug {
    /// Write a file to the destination
    async fn write_file(
        &self,
        entry: &FileEntry,
        data: DataStream,
    ) -> Result<WrittenFileInfo>;

    /// Check if a file already exists at the destination
    async fn exists(&self, path: &str) -> Result<bool>;

    /// Get the configuration for this destination
    fn config(&self) -> &DestinationConfig;
}

/// Information about a successfully written file
#[derive(Debug, Clone)]
pub struct WrittenFileInfo {
    pub destination_path: String,
    pub bytes_written: u64,
    pub checksum: String,
    pub stored_at: DateTime<Utc>,
}

/// The migration engine that orchestrates transfers
#[async_trait]
pub trait MigrationEngine: Send + Sync + Debug {
    /// Execute a migration job
    async fn run(&self, config: &MigrationConfig) -> Result<MigrationResult>;

    /// Verify a completed migration
    async fn verify(&self, migration_id: Uuid) -> Result<VerificationResult>;
}

/// Result of a migration job
#[derive(Debug, Clone)]
pub struct MigrationResult {
    pub migration_id: Uuid,
    pub status: MigrationStatus,
    pub files_total: usize,
    pub files_processed: usize,
    pub bytes_total: u64,
    pub bytes_processed: u64,
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub errors: Vec<Error>,
}

/// Result of a verification operation
#[derive(Debug, Clone)]
pub struct VerificationResult {
    pub migration_id: Uuid,
    pub files_verified: usize,
    pub files_failed: usize,
    pub verified_at: DateTime<Utc>,
}

/// A pipeline transform that can modify data during migration
#[async_trait]
pub trait PipelineTransform: Send + Sync + Debug {
    /// Transform a data stream
    async fn transform(&self, input: DataStream) -> Result<DataStream>;

    /// Get the name of this transform
    fn name(&self) -> &str;
}

/// Builder for creating pipeline transforms
pub struct PipelineBuilder {
    transforms: Vec<Arc<dyn PipelineTransform>>,
}

impl Default for PipelineBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl PipelineBuilder {
    pub fn new() -> Self {
        Self {
            transforms: Vec::new(),
        }
    }

    pub fn add_transform(mut self, transform: Arc<dyn PipelineTransform>) -> Self {
        self.transforms.push(transform);
        self
    }

    pub fn build(self) -> Vec<Arc<dyn PipelineTransform>> {
        self.transforms
    }
}

/// Utility to compute checksums from data streams
pub mod checksum {
    use super::*;
    use futures::StreamExt;

    pub async fn compute_xxhash(mut stream: DataStream) -> Result<String> {
        let mut hasher = xxhash_rust::xxh3::Xxh3::new();

        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            hasher.update(&chunk);
        }

        let hash = hasher.digest();
        Ok(format!("xxh3:{:016x}", hash))
    }

    pub async fn compute_blake3(mut stream: DataStream) -> Result<String> {
        let mut hasher = blake3::Hasher::new();

        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            hasher.update(&chunk);
        }

        let hash = hasher.finalize();
        Ok(format!("blake3:{}", hash.to_hex()))
    }
}
