use async_trait::async_trait;
use bytes::Bytes;
use chrono::Utc;
use futures::TryStreamExt;
use migrations_core::{
    DataStream, Destination, DestinationConfig, Error, FileEntry, FileMetadata, Result,
    Source, SourceConfig, WrittenFileInfo,
};
use std::path::{Path, PathBuf};
use tokio::fs;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tracing::{debug, info, instrument};
use walkdir::WalkDir;

pub mod filter;

use filter::PathFilter;

/// Filesystem source implementation
#[derive(Debug)]
pub struct FilesystemSource {
    root_path: PathBuf,
    filter: Option<PathFilter>,
    config: SourceConfig,
}

impl FilesystemSource {
    pub fn new<P: AsRef<Path>>(path: P, filter_pattern: Option<&str>) -> Result<Self> {
        let path = path.as_ref();

        if !path.exists() {
            return Err(Error::source(format!(
                "Source path does not exist: {}",
                path.display()
            )));
        }

        let canonical = path
            .canonicalize()
            .map_err(|e| Error::source(format!("Failed to canonicalize path: {}", e)))?;

        let filter = filter_pattern
            .map(|p| PathFilter::parse(p))
            .transpose()?;

        let config = SourceConfig::Filesystem {
            path: canonical.to_string_lossy().to_string(),
            filter: filter_pattern.map(|s| s.to_string()),
        };

        Ok(Self {
            root_path: canonical,
            filter,
            config,
        })
    }

    fn to_relative_path(&self, full_path: &Path) -> Option<String> {
        full_path
            .strip_prefix(&self.root_path)
            .ok()
            .map(|p| p.to_string_lossy().to_string())
    }
}

#[async_trait]
impl Source for FilesystemSource {
    #[instrument(skip(self), fields(root = %self.root_path.display()))]
    async fn list_files(&self) -> Result<Vec<FileEntry>> {
        let mut entries = Vec::new();

        // If it's a single file, return just that
        if self.root_path.is_file() {
            let metadata = fs::metadata(&self.root_path)
                .await
                .map_err(|e| Error::source(format!("Failed to read metadata: {}", e)))?;

            let entry = FileEntry {
                id: migrations_core::types::FileId::new().0,
                source_path: self.root_path.to_string_lossy().to_string(),
                size_bytes: metadata.len(),
                modified_at: metadata
                    .modified()
                    .map(|t| t.into())
                    .unwrap_or_else(|_| Utc::now()),
                created_at: metadata
                    .created()
                    .map(|t| t.into())
                    .unwrap_or_else(|_| Utc::now()),
                checksum: None,
                metadata: FileMetadata::default(),
            };
            entries.push(entry);
            return Ok(entries);
        }

        // Walk directory
        let walker = WalkDir::new(&self.root_path).follow_links(false);

        for result in walker {
            let entry = result.map_err(|e| Error::source(format!("Walk error: {}", e)))?;

            if !entry.file_type().is_file() {
                continue;
            }

            let path = entry.path();

            // Apply filter
            if let Some(filter) = &self.filter {
                if !filter.matches(path) {
                    continue;
                }
            }

            let metadata = entry
                .metadata()
                .map_err(|e| Error::source(format!("Metadata error: {}", e)))?;

            let relative_path = self
                .to_relative_path(path)
                .unwrap_or_else(|| path.to_string_lossy().to_string());

            let file_entry = FileEntry {
                id: migrations_core::types::FileId::new().0,
                source_path: relative_path,
                size_bytes: metadata.len(),
                modified_at: metadata
                    .modified()
                    .map(|t| t.into())
                    .unwrap_or_else(|_| Utc::now()),
                created_at: metadata
                    .created()
                    .map(|t| t.into())
                    .unwrap_or_else(|_| Utc::now()),
                checksum: None,
                metadata: FileMetadata::default(),
            };

            entries.push(file_entry);
        }

        info!(count = entries.len(), "Listed files from filesystem");
        Ok(entries)
    }

    #[instrument(skip(self, entry), fields(path = %entry.source_path))]
    async fn read_file(&self, entry: &FileEntry) -> Result<DataStream> {
        let full_path = if Path::new(&entry.source_path).is_absolute() {
            PathBuf::from(&entry.source_path)
        } else {
            self.root_path.join(&entry.source_path)
        };

        let mut file = fs::File::open(&full_path)
            .await
            .map_err(|e| Error::source(format!("Failed to open file {}: {}", full_path.display(), e)))?;

        // Read entire file into memory for simplicity (for large files, would use streaming with channels)
        let mut contents = Vec::new();
        file.read_to_end(&mut contents).await.map_err(|e| Error::Io(e.to_string()))?;

        let stream = futures::stream::iter(vec![Ok(Bytes::from(contents))]);
        Ok(Box::pin(stream))
    }

    fn config(&self) -> &SourceConfig {
        &self.config
    }
}

/// Filesystem destination implementation
#[derive(Debug)]
pub struct FilesystemDestination {
    root_path: PathBuf,
    create_dirs: bool,
    config: DestinationConfig,
}

impl FilesystemDestination {
    pub fn new<P: AsRef<Path>>(path: P, create_dirs: bool) -> Result<Self> {
        let path = path.as_ref();

        if create_dirs && !path.exists() {
            std::fs::create_dir_all(path).map_err(|e| {
                Error::destination(format!("Failed to create destination directory: {}", e))
            })?;
        }

        let canonical = path
            .canonicalize()
            .map_err(|e| Error::destination(format!("Failed to canonicalize path: {}", e)))?;

        let config = DestinationConfig::Filesystem {
            path: canonical.to_string_lossy().to_string(),
        };

        Ok(Self {
            root_path: canonical,
            create_dirs,
            config,
        })
    }

    fn full_path(&self, relative_path: &str) -> PathBuf {
        self.root_path.join(relative_path)
    }
}

#[async_trait]
impl Destination for FilesystemDestination {
    #[instrument(skip(self, entry, data), fields(path = %entry.source_path))]
    async fn write_file(&self, entry: &FileEntry, mut data: DataStream) -> Result<WrittenFileInfo> {
        let dest_path = self.full_path(&entry.source_path);

        // Create parent directories if needed
        if let Some(parent) = dest_path.parent() {
            if self.create_dirs && !parent.exists() {
                fs::create_dir_all(parent).await.map_err(|e| {
                    Error::destination(format!(
                        "Failed to create directory {}: {}",
                        parent.display(),
                        e
                    ))
                })?;
            }
        }

        // Create temp file first
        let temp_path = dest_path.with_extension("tmp");
        let mut file = fs::File::create(&temp_path).await.map_err(|e| {
            Error::destination(format!(
                "Failed to create file {}: {}",
                temp_path.display(),
                e
            ))
        })?;

        let mut total_bytes = 0u64;
        let mut hasher = xxhash_rust::xxh3::Xxh3::new();

        // Write data stream
        while let Some(chunk) = data.try_next().await? {
            let chunk: Bytes = chunk;

            hasher.update(&chunk);

            file.write_all(&chunk).await.map_err(|e| {
                Error::destination(format!("Failed to write to file: {}", e))
            })?;

            total_bytes += chunk.len() as u64;
        }

        // Ensure data is flushed
        file.sync_all().await.map_err(|e| {
            Error::destination(format!("Failed to sync file: {}", e))
        })?;

        // Close file explicitly
        drop(file);

        // Rename temp to final
        fs::rename(&temp_path, &dest_path).await.map_err(|e| {
            Error::destination(format!(
                "Failed to rename {} to {}: {}",
                temp_path.display(),
                dest_path.display(),
                e
            ))
        })?;

        let checksum = format!("xxh3:{:016x}", hasher.digest());

        debug!(path = %dest_path.display(), bytes = total_bytes, "Wrote file");

        Ok(WrittenFileInfo {
            destination_path: dest_path.to_string_lossy().to_string(),
            bytes_written: total_bytes,
            checksum,
            stored_at: Utc::now(),
        })
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        let full = self.full_path(path);
        Ok(full.exists())
    }

    fn config(&self) -> &DestinationConfig {
        &self.config
    }
}

/// Builder for filesystem adapters
pub struct FilesystemAdapterBuilder;

impl FilesystemAdapterBuilder {
    pub fn source<P: AsRef<Path>>(path: P, filter: Option<&str>) -> Result<FilesystemSource> {
        FilesystemSource::new(path, filter)
    }

    pub fn destination<P: AsRef<Path>>(path: P, create_dirs: bool) -> Result<FilesystemDestination> {
        FilesystemDestination::new(path, create_dirs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[tokio::test]
    async fn test_filesystem_source_list() {
        let temp = TempDir::new().unwrap();
        let file_path = temp.path().join("test.txt");
        fs::write(&file_path, "hello world").await.unwrap();

        let source = FilesystemSource::new(temp.path(), None).unwrap();
        let files = source.list_files().await.unwrap();

        assert_eq!(files.len(), 1);
        assert!(files[0].source_path.contains("test.txt"));
    }

    #[tokio::test]
    async fn test_filesystem_destination_write() {
        let temp = TempDir::new().unwrap();
        let dest = FilesystemDestination::new(temp.path(), true).unwrap();

        let entry = FileEntry {
            id: uuid::Uuid::new_v4(),
            source_path: "output.txt".to_string(),
            size_bytes: 11,
            modified_at: Utc::now(),
            created_at: Utc::now(),
            checksum: None,
            metadata: FileMetadata::default(),
        };

        let data = bytes::Bytes::from_static(b"hello world");
        let stream = futures::stream::iter(vec![Ok(data)]);

        let result = dest.write_file(&entry, Box::pin(stream)).await.unwrap();

        assert_eq!(result.bytes_written, 11);
        assert!(result.checksum.starts_with("xxh3:"));

        let written = fs::read_to_string(temp.path().join("output.txt")).await.unwrap();
        assert_eq!(written, "hello world");
    }
}
