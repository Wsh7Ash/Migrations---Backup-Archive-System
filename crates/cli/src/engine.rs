use db::Database;
use migrations_core::{
    ArchiveRecord, ArchiveStatus, DataStream, Destination, FileId, FileMetadata, MigrationConfig,
    MigrationId, MigrationOptions, MigrationResult, MigrationStatus, Result, Source, WrittenFileInfo,
};
use std::sync::Arc;
use std::time::Instant;
use tracing::{debug, error, info, instrument, warn};

use crate::config::Config;

/// The migration engine that orchestrates file transfers
#[derive(Debug, Clone)]
pub struct MigrationEngine {
    db: Database,
}

impl MigrationEngine {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    pub async fn run(&self, config: &Config, migration_id: MigrationId) -> anyhow::Result<MigrationResult> {
        let started_at = chrono::Utc::now();
        let options = config.to_migration_options();
        let mut errors = Vec::new();
        let mut files_processed = 0u64;
        let mut bytes_processed = 0u64;

        // Create source and destination based on config
        let source = self.create_source(config)?;
        let destination = self.create_destination(config)?;

        // List files from source
        let files = source.list_files().await?;
        let files_total = files.len() as u64;
        let bytes_total: u64 = files.iter().map(|f| f.size_bytes).sum();

        info!(
            migration_id = %migration_id.0,
            files_count = files.len(),
            total_bytes = bytes_total,
            "Starting file migration"
        );

        // Update migration status
        self.db.update_migration_status(migration_id, MigrationStatus::InProgress)?;

        // Process each file
        for file in &files {
            if options.dry_run {
                debug!(path = %file.source_path, "Dry run - would migrate file");
                files_processed += 1;
                bytes_processed += file.size_bytes;
                continue;
            }

            match self.migrate_file(file, &*source, &*destination, &options, migration_id).await {
                Ok(_) => {
                    files_processed += 1;
                    bytes_processed += file.size_bytes;
                    debug!(path = %file.source_path, "File migrated successfully");
                }
                Err(e) => {
                    error!(path = %file.source_path, error = %e, "Failed to migrate file");
                    errors.push(e);
                }
            }
        }

        let completed_at = chrono::Utc::now();
        let status = if errors.is_empty() {
            MigrationStatus::Completed
        } else if files_processed > 0 {
            MigrationStatus::Completed
        } else {
            MigrationStatus::Failed
        };

        info!(
            migration_id = %migration_id.0,
            files_processed,
            errors = errors.len(),
            status = ?status,
            "Migration completed"
        );

        Ok(MigrationResult {
            migration_id: migration_id.0,
            status,
            files_total: files_total as usize,
            files_processed: files_processed as usize,
            bytes_total,
            bytes_processed,
            started_at,
            completed_at: Some(completed_at),
            errors,
        })
    }

    fn create_source(&self, config: &Config) -> anyhow::Result<Box<dyn Source>> {
        use adapters_fs::FilesystemSource;

        match &config.source {
            crate::config::SourceConfigSpec::Filesystem { path, filter } => {
                Ok(Box::new(FilesystemSource::new(path, filter.as_deref())?))
            }
            _ => anyhow::bail!("Source type not yet implemented"),
        }
    }

    fn create_destination(&self, config: &Config) -> anyhow::Result<Box<dyn Destination>> {
        use adapters_fs::FilesystemDestination;

        match &config.destination {
            crate::config::DestinationConfigSpec::Filesystem { path } => {
                Ok(Box::new(FilesystemDestination::new(path, true)?))
            }
            _ => anyhow::bail!("Destination type not yet implemented"),
        }
    }

    #[instrument(skip(self, source, destination, options), fields(file = %entry.source_path))]
    async fn migrate_file(
        &self,
        entry: &migrations_core::FileEntry,
        source: &dyn Source,
        destination: &dyn Destination,
        options: &MigrationOptions,
        migration_id: MigrationId,
    ) -> Result<()> {
        // Read file from source
        let data = source.read_file(entry).await?;

        // TODO: Apply transforms (compression, encryption) based on options

        // Write to destination
        let written = destination.write_file(entry, data).await?;

        // Create archive record
        let retention_until = options.retention_days.map(|days| {
            chrono::Utc::now() + chrono::Duration::days(days as i64)
        });

        let record = ArchiveRecord {
            file_id: FileId::new(),
            migration_id,
            source_path: entry.source_path.clone(),
            destination_path: written.destination_path,
            original_size: entry.size_bytes,
            stored_size: written.bytes_written,
            checksum: written.checksum,
            compression: options.compress.map(|c| format!("{:?}", c).to_lowercase()),
            encryption: if options.encrypt { Some("age".to_string()) } else { None },
            content_type: entry.metadata.content_type.clone(),
            tags: entry.metadata.tags.clone(),
            stored_at: written.stored_at,
            retention_until,
            verified_at: None,
            status: ArchiveStatus::Active,
        };

        // Save to database
        self.db.record_file(&record)?;

        Ok(())
    }
}
