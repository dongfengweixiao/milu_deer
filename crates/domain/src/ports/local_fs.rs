use crate::entities::{FilterRule, LocalFileEntry};
use crate::errors::DomainError;

/// Local directory item returned by the local folder picker browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalDirItem {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}

/// Port abstracting local filesystem inspection, BLAKE3 hashing, and folder browsing.
pub trait LocalFileSystem: Send + Sync {
    /// Ensures a local sync directory exists (creating it if requested) and is writable.
    fn ensure_directory(&self, path: &str) -> Result<(), DomainError>;

    /// Lists subdirectories of a local directory (or Windows drive roots when `path` is empty).
    fn list_local_dirs(&self, path: Option<&str>) -> Result<Vec<LocalDirItem>, DomainError>;

    /// Opens the operating system's native folder picker dialog and returns the selected path.
    fn pick_local_folder(&self, _initial_path: Option<&str>) -> Result<Option<String>, DomainError> {
        Ok(None)
    }

    /// Scans a local sync directory, applying `filter_rule` and computing BLAKE3 hashes for files.
    /// Returns `(included_entries, skipped_filtered_count)`.
    fn scan_sync_tree(
        &self,
        root_path: &str,
        filter_rule: &FilterRule,
        selective_paths: &[String],
    ) -> Result<(Vec<LocalFileEntry>, u64), DomainError>;

    /// Creates a local subdirectory under `root_path`.
    fn create_local_dir(&self, full_path: &str) -> Result<(), DomainError>;

    /// Exports sync logs to a file in the user's Downloads/temp directory and returns the file path.
    fn export_logs_text(&self, content: &str) -> Result<String, DomainError>;
}
