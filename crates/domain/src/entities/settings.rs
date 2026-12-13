use crate::errors::DomainError;

pub const DEFAULT_LOG_SAVE_DAY: u32 = 360;
pub const DEFAULT_LOG_SAVE_SIZE: u64 = 1_000_000;
pub const UNLIMITED_SPEED: i64 = -1;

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
            language: "zh-CN".to_owned(),
            dark_mode: true,
            log_save_day: DEFAULT_LOG_SAVE_DAY,
            log_save_size: DEFAULT_LOG_SAVE_SIZE,
            global_upload_speed_limit: UNLIMITED_SPEED,
            global_download_speed_limit: UNLIMITED_SPEED,
        }
    }
}

impl AppSettings {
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
