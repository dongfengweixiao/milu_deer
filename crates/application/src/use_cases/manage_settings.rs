use milu_deer_domain::entities::AppSettings;
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::SyncRepository;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct ManageSettingsUseCase<'a, R: SyncRepository> {
    repo: &'a R,
}

impl<'a, R: SyncRepository> ManageSettingsUseCase<'a, R> {
    pub fn new(repo: &'a R) -> Self {
        Self { repo }
    }

    pub fn get(&self) -> Result<AppSettings, DomainError> {
        self.repo.get_settings()
    }

    pub fn update(&self, settings: AppSettings) -> Result<AppSettings, DomainError> {
        settings.validate()?;
        let saved = self.repo.save_settings(settings)?;
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let _ = self
            .repo
            .prune_logs(saved.log_save_day, saved.log_save_size, now_ms);
        Ok(saved)
    }
}
