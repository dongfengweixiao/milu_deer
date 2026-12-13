use crate::errors::DomainError;

pub const DEFAULT_LOG_SAVE_DAY: u32 = 360;
pub const DEFAULT_LOG_SAVE_SIZE: u64 = 1_000_000;
pub const UNLIMITED_SPEED: i64 = -1;

/// Compile-time switch controlling whether in-app update checking is enabled.
///
/// For packages distributed through system repositories (e.g., pacman, apt) or app stores
/// where updates are managed externally, disable this at compile time via either:
/// - Cargo feature flags: `--no-default-features` (omitting `update-check`), or
/// - Build-time environment variables: `MILU_DEER_DISABLE_UPDATE_CHECK=1`
///   (or `MILU_DEER_ENABLE_UPDATE_CHECK=0`).
pub const UPDATE_CHECK_ENABLED: bool =
    cfg!(feature = "update-check") && !cfg!(milu_disable_update_check);

/// Global application settings persisted in `system_table`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSettings {
    pub auto_start: bool,
    pub auto_update: bool,
    pub language: String,
    pub dark_mode: bool,
    pub log_save_day: u32,
    pub log_save_size: u64,
    /// Upload limit in KB/s (`-1` = unlimited).
    pub global_upload_speed_limit: i64,
    /// Download limit in KB/s (`-1` = unlimited).
    pub global_download_speed_limit: i64,
}

impl Default for AppSettings {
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

impl AppSettings {
    /// Forces `auto_update` off whenever in-app update checking is disabled.
    pub fn apply_update_check_policy(&mut self, update_check_enabled: bool) {
        if !update_check_enabled {
            self.auto_update = false;
        }
    }

    pub fn validate(&self) -> Result<(), DomainError> {
        if self.log_save_day > 9999 {
            return Err(DomainError::Validation(
                "日志保存时间请输入 0(不限制) 或 1-9999 之间的整数".into(),
            ));
        }
        if self.log_save_size != 0 && (self.log_save_size < 10_000 || self.log_save_size > 10_000_000)
        {
            return Err(DomainError::Validation(
                "日志保存数量应设为不限制(0)或 1-1000 万条之间".into(),
            ));
        }
        if self.global_upload_speed_limit < -1 || self.global_upload_speed_limit == 0 {
            return Err(DomainError::Validation(
                "最大上传速度请设为不限制(-1)或正整数 KB/s".into(),
            ));
        }
        if self.global_download_speed_limit < -1 || self.global_download_speed_limit == 0 {
            return Err(DomainError::Validation(
                "最大下载速度请设为不限制(-1)或正整数 KB/s".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compile_time_update_check_switch_matches_cfg() {
        assert_eq!(
            UPDATE_CHECK_ENABLED,
            cfg!(feature = "update-check") && !cfg!(milu_disable_update_check)
        );
    }

    #[test]
    fn default_language_follows_system_and_validates_known_locales() {
        let mut settings = AppSettings::default();
        assert_eq!(settings.language, "system");
        assert!(settings.validate().is_ok());

        for lang in ["system", "zh-CN", "en"] {
            settings.language = lang.to_owned();
            assert!(settings.validate().is_ok());
        }
    }

    #[test]
    fn update_check_policy_disables_auto_update_when_turned_off() {
        let mut settings = AppSettings {
            auto_update: true,
            ..AppSettings::default()
        };
        settings.apply_update_check_policy(true);
        assert!(settings.auto_update);

        settings.apply_update_check_policy(false);
        assert!(!settings.auto_update);
    }
}
