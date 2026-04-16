# Migrations - Backup & Archive System

A Rust-based CLI tool for scheduled/archival file migrations with verification, compression, and recovery capabilities.

## Features

- **Multi-source support**: Local filesystem, S3, Azure Blob Storage, GCS
- **Cold storage destinations**: Glacier, Archive tiers
- **Data integrity**: Checksum verification (xxHash, BLAKE3)
- **Compression**: Optional zstd/lz4 during transfer
- **Encryption**: AES-256-GCM or age encryption at rest
- **Metadata tracking**: SQLite database indexes all archived files
- **CLI interface**: Plan, run, query, and restore operations

## Quick Start

```bash
# Initialize the database
migrations init

# Create a configuration file (see config/example.toml)
cat > backup.toml << 'EOF'
name = "my-backup"

[source]
type = "filesystem"
path = "/path/to/source"

[destination]
type = "filesystem"
path = "/path/to/archive"

[options]
verify = true
EOF

# Plan a migration (dry run)
migrations plan --config backup.toml

# Run the migration
migrations run --config backup.toml

# List archived files
migrations ls

# Restore files
migrations restore --dest /recovery/path

# Verify migration integrity
migrations verify <migration-id>

# Show statistics
migrations stats <migration-id>
```

## Project Structure

```
migrations/
├── Cargo.toml              # Workspace manifest
├── crates/
│   ├── migrations-core/    # Core abstractions
│   ├── adapters-fs/        # Local filesystem adapter
│   ├── adapters-s3/        # S3/Glacier adapter
│   ├── adapters-azure/     # Azure Blob/Archive adapter
│   ├── compression/        # zstd/lz4 compression
│   ├── crypto/             # Encryption layer
│   ├── db/                 # SQLite metadata
│   └── cli/                # CLI binary
├── config/
│   └── example.toml        # Sample configuration
└── README.md
```

## Building

```bash
cd migrations
cargo build --release
```

The binary will be at `target/release/migrations`.

## Configuration

### Filesystem Source

```toml
[source]
type = "filesystem"
path = "/data/projects"
filter = "**/*.log"  # Optional glob pattern
```

### S3 Destination

```toml
[destination]
type = "s3"
bucket = "company-archive"
prefix = "logs/2024/"
storage_class = "GLACIER_DEEP_ARCHIVE"
```

### Azure Destination

```toml
[destination]
type = "azure"
account = "myaccount"
container = "archive"
tier = "Archive"
```

## License

MIT OR Apache-2.0
