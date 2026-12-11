use crate::entities::{AppSettings, LogQueryFilter, NasAccount, SyncLogEntry, SyncTask};
use crate::errors::DomainError;

/// Port abstracting local persistence for accounts, tasks, filter rules, logs, and settings.
pub trait SyncRepository: Send + Sync {
    fn list_accounts(&self) -> Result<Vec<NasAccount>, DomainError>;
    fn get_account(&self, id: u64) -> Result<Option<NasAccount>, DomainError>;
    fn save_account(&self, account: NasAccount) -> Result<NasAccount, DomainError>;
    fn delete_account(&self, id: u64) -> Result<(), DomainError>;

    fn list_tasks(&self) -> Result<Vec<SyncTask>, DomainError>;
    fn get_task(&self, id: u64) -> Result<Option<SyncTask>, DomainError>;
    fn save_task(&self, task: SyncTask) -> Result<SyncTask, DomainError>;
    fn delete_task(&self, id: u64) -> Result<(), DomainError>;

    fn append_log(&self, entry: SyncLogEntry) -> Result<SyncLogEntry, DomainError>;
    fn query_logs(&self, filter: &LogQueryFilter) -> Result<Vec<SyncLogEntry>, DomainError>;
    fn clear_logs(&self) -> Result<(), DomainError>;
    fn prune_logs(&self, max_age_days: u32, max_count: u64, now_ms: i64) -> Result<u64, DomainError>;

    fn get_settings(&self) -> Result<AppSettings, DomainError>;
    fn save_settings(&self, settings: AppSettings) -> Result<AppSettings, DomainError>;
}
