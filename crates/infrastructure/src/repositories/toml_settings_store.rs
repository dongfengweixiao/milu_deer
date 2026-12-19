//! Standalone, human-readable TOML persistence for low-frequency `AppSettings`.

use milu_deer_domain::entities::{
    AppSettings, DEFAULT_LOG_SAVE_DAY, DEFAULT_LOG_SAVE_SIZE, UNLIMITED_SPEED,
};
use milu_deer_domain::errors::DomainError;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct TomlSettingsDoc {
    auto_start: bool,
    auto_update: bool,
    language: String,
    dark_mode: bool,
    log_save_day: u32,
    log_save_size: u64,
    global_upload_speed_limit: i64,
    global_download_speed_limit: i64,
}

impl Default for TomlSettingsDoc {
    fn default() -> Self {
        Self {
            auto_start: false,
            auto_update: false,
            language: "system".to_owned(),
            dark_mode: true,
            log_save_day: DEFAULT_LOG_SAVE_DAY,
            log_save_size: DEFAULT_LOG_SAVE_SIZE,
            global_upload_speed_limit: UNLIMITED_SPEED,
            global_download_speed_limit: UNLIMITED_SPEED,
        }
    }
}

impl From<&AppSettings> for TomlSettingsDoc {
    fn from(s: &AppSettings) -> Self {
        Self {
            auto_start: s.auto_start,
            auto_update: s.auto_update,
            language: s.language.clone(),
            dark_mode: s.dark_mode,
            log_save_day: s.log_save_day,
            log_save_size: s.log_save_size,
            global_upload_speed_limit: s.global_upload_speed_limit,
            global_download_speed_limit: s.global_download_speed_limit,
        }
    }
}

impl From<TomlSettingsDoc> for AppSettings {
    fn from(d: TomlSettingsDoc) -> Self {
        Self {
            auto_start: d.auto_start,
            auto_update: d.auto_update,
            language: d.language,
            dark_mode: d.dark_mode,
            log_save_day: d.log_save_day,
            log_save_size: d.log_save_size,
            global_upload_speed_limit: d.global_upload_speed_limit,
            global_download_speed_limit: d.global_download_speed_limit,
        }
    }
}

const TOML_HEADER_COMMENT: &str = "# Milu Deer application settings (TOML)\n";

/// Stores `AppSettings` in a standalone `settings.toml` file (or in memory for tests),
/// writing atomically via a sibling temporary file to prevent partial writes.
pub struct TomlSettingsStore {
    file_path: Option<PathBuf>,
    cached: Mutex<AppSettings>,
}

impl TomlSettingsStore {
    pub fn open_at(path: PathBuf) -> Self {
        let initial = match fs::read_to_string(&path) {
            Ok(raw) => match toml::from_str::<TomlSettingsDoc>(&raw) {
                Ok(doc) => AppSettings::from(doc),
                Err(err) => {
                    tracing::warn!(
                        path = %path.display(),
                        error = %err,
                        "Failed to parse settings.toml; falling back to defaults"
                    );
                    AppSettings::default()
                }
            },
            Err(_) => AppSettings::default(),
        };
        Self {
            file_path: Some(path),
            cached: Mutex::new(initial),
        }
    }

    pub fn in_memory() -> Self {
        Self {
            file_path: None,
            cached: Mutex::new(AppSettings::default()),
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.file_path.as_deref()
    }

    pub fn exists_on_disk(&self) -> bool {
        self.file_path.as_ref().is_some_and(|p| p.is_file())
    }

    pub fn get(&self) -> Result<AppSettings, DomainError> {
        let guard = self
            .cached
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(guard.clone())
    }

    pub fn save(&self, settings: AppSettings) -> Result<AppSettings, DomainError> {
        let mut guard = self
            .cached
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;

        if let Some(ref path) = self.file_path {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| DomainError::Storage(format!("创建配置目录失败: {e}")))?;
            }
            let body = toml::to_string_pretty(&TomlSettingsDoc::from(&settings))
                .map_err(|e| DomainError::Storage(format!("序列化 TOML 配置失败: {e}")))?;
            let content = format!("{TOML_HEADER_COMMENT}{body}");
            let tmp = path.with_extension("toml.tmp");
            {
                use std::io::Write;
                let mut file = fs::OpenOptions::new()
                    .create(true)
                    .truncate(true)
                    .write(true)
                    .open(&tmp)
                    .map_err(|e| DomainError::Storage(format!("写入临时配置文件失败: {e}")))?;
                file.write_all(content.as_bytes())
                    .map_err(|e| DomainError::Storage(format!("写入临时配置文件失败: {e}")))?;
                let _ = file.sync_all();
            }
            if fs::rename(&tmp, path).is_err() {
                fs::copy(&tmp, path)
                    .map_err(|e| DomainError::Storage(format!("替换配置文件失败: {e}")))?;
                let _ = fs::remove_file(&tmp);
            }
            tracing::debug!(path = %path.display(), "Saved settings.toml");
        }

        *guard = settings.clone();
        Ok(settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn toml_settings_roundtrip_and_human_readable() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("milu_toml_test_{stamp}"));
        let path = dir.join("settings.toml");

        let store = TomlSettingsStore::open_at(path.clone());
        let mut s = AppSettings::default();
        s.dark_mode = false;
        s.auto_start = true;
        s.global_upload_speed_limit = 2048;
        s.log_save_day = 90;

        store.save(s.clone()).unwrap();

        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains("dark_mode = false"));
        assert!(raw.contains("auto_start = true"));
        assert!(raw.contains("global_upload_speed_limit = 2048"));

        let reopened = TomlSettingsStore::open_at(path);
        assert_eq!(reopened.get().unwrap(), s);

        let _ = fs::remove_dir_all(&dir);
    }
}
