use directories::ProjectDirs;
use std::path::{Path, PathBuf};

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
    /// Resolves OS-standard paths via `directories::ProjectDirs`:
    /// - Windows: `%APPDATA%\MiluDeer\MiluDeer\config\settings.toml` and
    ///   `%LOCALAPPDATA%\MiluDeer\MiluDeer\data\milu_deer.db`
    /// - macOS: `~/Library/Application Support/io.github.dongfengweixiao.MiluDeer/...`
    /// - Linux: `~/.config/miludeer/settings.toml` and `~/.local/share/miludeer/milu_deer.db`
    pub fn resolve_default() -> Self {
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
