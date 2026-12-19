use directories::ProjectDirs;
use std::path::{Path, PathBuf};

/// Optional environment variable overriding the storage root directory (useful for tests/CI).
pub const ENV_STORAGE_ROOT: &str = "MILU_DEER_STORAGE_ROOT";

/// Standard OS-specific directories and file locations for Milu Deer.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub cloud_cache_dir: PathBuf,
    pub settings_toml: PathBuf,
    pub sqlite_db: PathBuf,
    pub fallback_master_key: PathBuf,
    pub legacy_json_state: PathBuf,
}

impl AppPaths {
    /// Resolves OS-standard paths via `directories::ProjectDirs` unless
    /// `MILU_DEER_STORAGE_ROOT` is set to a non-empty path:
    /// - Windows: `%APPDATA%\MiluDeer\MiluDeer\config\settings.toml` and
    ///   `%LOCALAPPDATA%\MiluDeer\MiluDeer\data\milu_deer.db`
    /// - macOS: `~/Library/Application Support/io.github.dongfengweixiao.MiluDeer/...`
    /// - Linux: `~/.config/miludeer/settings.toml` and `~/.local/share/miludeer/milu_deer.db`
    pub fn resolve_default() -> Self {
        let env_root = std::env::var(ENV_STORAGE_ROOT).ok();
        Self::resolve_with_override(env_root.as_deref())
    }

    /// Resolves paths using `root_override` when non-empty, otherwise OS defaults.
    pub fn resolve_with_override(root_override: Option<&str>) -> Self {
        if let Some(root) = root_override.map(str::trim).filter(|s| !s.is_empty()) {
            return Self::from_root(root);
        }

        let legacy_json_state = Self::default_legacy_json_path();

        if let Some(proj) = ProjectDirs::from("io.github.dongfengweixiao", "MiluDeer", "MiluDeer") {
            let config_dir = proj.config_dir().to_path_buf();
            let data_dir = proj.data_local_dir().to_path_buf();
            return Self::from_dirs(config_dir, data_dir, legacy_json_state);
        }

        let fallback_base = std::env::var("LOCALAPPDATA")
            .or_else(|_| std::env::var("HOME"))
            .map(|base| PathBuf::from(base).join("MiluDeer"))
            .unwrap_or_else(|_| std::env::temp_dir().join("MiluDeer"));
        Self::from_dirs(fallback_base.clone(), fallback_base, legacy_json_state)
    }

    /// Creates isolated paths rooted at `root` (for tests or custom installations).
    pub fn from_root(root: impl AsRef<Path>) -> Self {
        let root = root.as_ref();
        let config_dir = root.join("config");
        let data_dir = root.join("data");
        let legacy_json_state = root.join("milu_deer_state.json");
        Self::from_dirs(config_dir, data_dir, legacy_json_state)
    }

    pub fn from_dirs(config_dir: PathBuf, data_dir: PathBuf, legacy_json_state: PathBuf) -> Self {
        let logs_dir = data_dir.join("logs");
        let cloud_cache_dir = data_dir.join("cloud_cache");
        let settings_toml = config_dir.join("settings.toml");
        let sqlite_db = data_dir.join("milu_deer.db");
        let fallback_master_key = data_dir.join("master.key");
        Self {
            config_dir,
            data_dir,
            logs_dir,
            cloud_cache_dir,
            settings_toml,
            sqlite_db,
            fallback_master_key,
            legacy_json_state,
        }
    }

    fn default_legacy_json_path() -> PathBuf {
        let dir = std::env::var("LOCALAPPDATA")
            .or_else(|_| std::env::var("HOME"))
            .map(|base| PathBuf::from(base).join("MiluDeer"))
            .unwrap_or_else(|_| std::env::temp_dir().join("MiluDeer"));
        dir.join("milu_deer_state.json")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_with_override_isolates_all_paths_under_custom_root() {
        let root = std::env::temp_dir().join("milu_deer_custom_root_test");
        let root_str = root.to_string_lossy().to_string();
        let paths = AppPaths::resolve_with_override(Some(&root_str));

        assert_eq!(paths.config_dir, root.join("config"));
        assert_eq!(paths.data_dir, root.join("data"));
        assert_eq!(paths.sqlite_db, root.join("data").join("milu_deer.db"));
        assert_eq!(paths.settings_toml, root.join("config").join("settings.toml"));
        assert_eq!(paths.fallback_master_key, root.join("data").join("master.key"));
        assert_eq!(paths.legacy_json_state, root.join("milu_deer_state.json"));
    }

    #[test]
    fn resolve_with_override_ignores_blank_values() {
        let default_paths = AppPaths::resolve_with_override(None);
        let blank_paths = AppPaths::resolve_with_override(Some("   "));
        assert_eq!(blank_paths.data_dir, default_paths.data_dir);
        assert_eq!(blank_paths.config_dir, default_paths.config_dir);
    }
}
