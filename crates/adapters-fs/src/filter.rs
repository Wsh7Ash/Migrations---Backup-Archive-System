use migrations_core::{Error, Result};
use std::path::Path;
use std::sync::Arc;

/// Path filtering for filesystem sources
#[derive(Clone)]
pub enum PathFilter {
    /// Glob pattern (e.g., "**/*.txt")
    Glob(glob::Pattern),
    /// Extension filter
    Extension(String),
    /// Custom predicate (for complex filtering)
    Custom(Arc<dyn Fn(&Path) -> bool + Send + Sync>),
}

impl std::fmt::Debug for PathFilter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Glob(_) => f.debug_tuple("Glob").field(&"...").finish(),
            Self::Extension(ext) => f.debug_tuple("Extension").field(ext).finish(),
            Self::Custom(_) => f.debug_tuple("Custom").field(&"...").finish(),
        }
    }
}

impl PathFilter {
    /// Parse a filter pattern
    pub fn parse(pattern: &str) -> Result<Self> {
        // Check if it's a glob pattern
        if pattern.contains('*') || pattern.contains('?') || pattern.contains('[') {
            let pattern = if pattern.starts_with("**/") {
                pattern.to_string()
            } else if pattern.starts_with("**") {
                pattern.to_string()
            } else {
                format!("**/{}", pattern)
            };

            let glob = glob::Pattern::new(&pattern)
                .map_err(|e| Error::config(format!("Invalid glob pattern: {}", e)))?;
            return Ok(Self::Glob(glob));
        }

        // Check if it's an extension pattern (e.g., "*.txt" or just ".txt")
        if pattern.starts_with("*.") {
            let ext = pattern.trim_start_matches("*.").to_string();
            return Ok(Self::Extension(ext));
        }

        if pattern.starts_with('.') && !pattern.contains('/') {
            let ext = pattern.trim_start_matches('.').to_string();
            return Ok(Self::Extension(ext));
        }

        // Default to glob pattern
        let glob = glob::Pattern::new(&format!("**/{}*", pattern))
            .map_err(|e| Error::config(format!("Invalid filter pattern: {}", e)))?;
        Ok(Self::Glob(glob))
    }

    /// Check if a path matches the filter
    pub fn matches(&self, path: &Path) -> bool {
        match self {
            Self::Glob(pattern) => {
                // Try matching against the full path string
                let path_str = path.to_string_lossy();
                if pattern.matches(&path_str) {
                    return true;
                }

                // Try matching against just the filename
                if let Some(filename) = path.file_name() {
                    let filename_str = filename.to_string_lossy();
                    if pattern.matches(&filename_str) {
                        return true;
                    }
                }

                false
            }
            Self::Extension(ext) => {
                path.extension()
                    .map(|e| e.to_string_lossy().eq_ignore_ascii_case(ext))
                    .unwrap_or(false)
            }
            Self::Custom(predicate) => predicate(path),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_glob_filter() {
        let filter = PathFilter::parse("*.txt").unwrap();
        assert!(filter.matches(Path::new("/path/to/file.txt")));
        assert!(filter.matches(Path::new("file.txt")));
        assert!(!filter.matches(Path::new("/path/to/file.rs")));
    }

    #[test]
    fn test_extension_filter() {
        let filter = PathFilter::parse(".rs").unwrap();
        assert!(filter.matches(Path::new("/path/to/file.rs")));
        assert!(filter.matches(Path::new("file.rs")));
        assert!(!filter.matches(Path::new("/path/to/file.txt")));
    }

    #[test]
    fn test_double_star_glob() {
        let filter = PathFilter::parse("**/*.log").unwrap();
        assert!(filter.matches(Path::new("/var/log/app.log")));
        assert!(filter.matches(Path::new("debug.log")));
        assert!(!filter.matches(Path::new("/var/log/app.txt")));
    }

    #[test]
    fn test_custom_filter() {
        let filter = PathFilter::Custom(Arc::new(|path| {
            path.file_name()
                .map(|n| n.to_string_lossy().starts_with("test"))
                .unwrap_or(false)
        }));

        assert!(filter.matches(Path::new("/path/test_file.txt")));
        assert!(!filter.matches(Path::new("/path/other_file.txt")));
    }
}
