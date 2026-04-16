use anyhow::{Context, Result};
use migrations_core::{CompressionAlgorithm, DestinationConfig, MigrationOptions, SourceConfig};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub name: String,
    pub source: SourceConfigSpec,
    pub destination: DestinationConfigSpec,
    #[serde(default)]
    pub options: OptionsSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SourceConfigSpec {
    Filesystem { path: String, filter: Option<String> },
    S3 {
        bucket: String,
        prefix: String,
        #[serde(default = "default_region")]
        region: String,
    },
    Azure {
        account: String,
        container: String,
        #[serde(default)]
        prefix: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DestinationConfigSpec {
    Filesystem { path: String },
    S3 {
        bucket: String,
        #[serde(default)]
        prefix: String,
        #[serde(default = "default_storage_class")]
        storage_class: String,
    },
    Azure {
        account: String,
        container: String,
        #[serde(default = "default_tier")]
        tier: String,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OptionsSpec {
    pub compress: Option<String>,
    #[serde(default)]
    pub encrypt: bool,
    #[serde(default = "default_verify")]
    pub verify: bool,
    pub retention_days: Option<u32>,
}

fn default_region() -> String {
    "us-east-1".to_string()
}

fn default_storage_class() -> String {
    "STANDARD".to_string()
}

fn default_tier() -> String {
    "Hot".to_string()
}

fn default_verify() -> bool {
    true
}

impl Config {
    pub fn load<P: AsRef<Path>>(path: P) -> Result<Self> {
        let content = std::fs::read_to_string(&path)
            .with_context(|| format!("Failed to read config file: {}", path.as_ref().display()))?;

        let config: Config = toml::from_str(&content)
            .with_context(|| format!("Failed to parse config file: {}", path.as_ref().display()))?;

        Ok(config)
    }

    pub fn to_source_config(&self) -> SourceConfig {
        match &self.source {
            SourceConfigSpec::Filesystem { path, filter } => SourceConfig::Filesystem {
                path: path.clone(),
                filter: filter.clone(),
            },
            SourceConfigSpec::S3 {
                bucket,
                prefix,
                region,
            } => SourceConfig::S3 {
                bucket: bucket.clone(),
                prefix: prefix.clone(),
                region: region.clone(),
            },
            SourceConfigSpec::Azure {
                account,
                container,
                prefix,
            } => SourceConfig::Azure {
                account: account.clone(),
                container: container.clone(),
                prefix: prefix.clone(),
            },
        }
    }

    pub fn to_destination_config(&self) -> DestinationConfig {
        match &self.destination {
            DestinationConfigSpec::Filesystem { path } => DestinationConfig::Filesystem {
                path: path.clone(),
            },
            DestinationConfigSpec::S3 {
                bucket,
                prefix,
                storage_class,
            } => DestinationConfig::S3 {
                bucket: bucket.clone(),
                prefix: prefix.clone(),
                storage_class: storage_class.clone(),
            },
            DestinationConfigSpec::Azure {
                account,
                container,
                tier,
            } => DestinationConfig::Azure {
                account: account.clone(),
                container: container.clone(),
                tier: tier.clone(),
            },
        }
    }

    pub fn to_migration_options(&self) -> MigrationOptions {
        let compress = self.options.compress.as_ref().map(|c| match c.as_str() {
            "zstd" => CompressionAlgorithm::Zstd { level: 3 },
            "lz4" => CompressionAlgorithm::Lz4,
            _ => CompressionAlgorithm::Zstd { level: 3 },
        });

        MigrationOptions {
            compress,
            encrypt: self.options.encrypt,
            verify: self.options.verify,
            retention_days: self.options.retention_days,
            dry_run: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_filesystem_config() {
        let toml = r#"
name = "backup-logs"

[source]
type = "filesystem"
path = "/var/log"
filter = "*.log"

[destination]
type = "filesystem"
path = "/backup/archive"

[options]
compress = "zstd"
verify = true
retention_days = 365
"#;

        let config: Config = toml::from_str(toml).unwrap();
        assert_eq!(config.name, "backup-logs");
        assert!(config.options.verify);
        assert_eq!(config.options.retention_days, Some(365));
    }
}
