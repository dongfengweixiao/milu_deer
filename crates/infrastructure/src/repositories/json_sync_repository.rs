use milu_deer_domain::entities::{
    AppSettings, CloudState, ConnectionType, FilterRule, LogQueryFilter, LogStatus, NasAccount,
    SyncActionCode, SyncLogEntry, SyncMode, SyncTask, SyncedEntryState, TaskStatus,
};
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::SyncRepository;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredAccount {
    id: u64,
    nas_id: String,
    uid: u64,
    nas_name: String,
    address: String,
    host: String,
    port: u16,
    use_https: bool,
    username: String,
    conn_type: String,
    token: String,
    long_token: String,
    secret: String,
    back_id: String,
    fn_id: Option<String>,
    fnos_version: String,
    os_edition: String,
    sync_app_installed: bool,
    connected: bool,
    created_at: i64,
    updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredFilterRule {
    ignore_dotfiles: bool,
    enable_ignore_ext: bool,
    ignore_extensions: Vec<String>,
    enable_size_lower: bool,
    size_lower_bound: u64,
    enable_size_upper: bool,
    size_upper_bound: u64,
}

fn default_cloud_state_code() -> u8 {
    CloudState::Hydrated.code()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredSyncedEntry {
    rel_path: String,
    is_dir: bool,
    local_size: u64,
    local_mtime: i64,
    local_blake3: String,
    remote_size: u64,
    remote_mtime: i64,
    #[serde(default = "default_cloud_state_code")]
    cloud_state: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredTask {
    id: u64,
    nas_acc_id: u64,
    name: String,
    address: String,
    conn_type: String,
    mode: String,
    nas_path: String,
    pc_path: String,
    status: u8,
    open_cloud: bool,
    #[serde(default)]
    open_mirror: bool,
    filter_rule: StoredFilterRule,
    selective_paths: Vec<String>,
    #[serde(default)]
    sync_snapshot: Vec<StoredSyncedEntry>,
    total_items: u64,
    synced_items: u64,
    error_items: u64,
    upload_speed_bps: u64,
    download_speed_bps: u64,
    last_sync_at: Option<i64>,
    last_error: Option<String>,
    created_at: i64,
    updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredLog {
    id: u64,
    task_id: u64,
    task_name: String,
    is_dir: bool,
    name: String,
    path: String,
    sync_folder: String,
    action_code: u8,
    status: u8,
    file_size: u64,
    failed_code: i32,
    failed_text: Option<String>,
    created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredSettings {
    auto_start: bool,
    auto_update: bool,
    language: String,
    dark_mode: bool,
    log_save_day: u32,
    log_save_size: u64,
    global_upload_speed_limit: i64,
    global_download_speed_limit: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct PersistedState {
    next_account_id: u64,
    next_task_id: u64,
    next_log_id: u64,
    accounts: Vec<StoredAccount>,
    tasks: Vec<StoredTask>,
    logs: Vec<StoredLog>,
    settings: Option<StoredSettings>,
}

/// Durable local repository persisting accounts, tasks, filter rules, logs, and settings.
pub struct JsonSyncRepository {
    file_path: Option<PathBuf>,
    state: Mutex<PersistedState>,
}

impl Default for JsonSyncRepository {
    fn default() -> Self {
        Self::open_default()
    }
}

impl JsonSyncRepository {
    pub fn open_default() -> Self {
        let dir = std::env::var("LOCALAPPDATA")
            .or_else(|_| std::env::var("HOME"))
            .map(|base| PathBuf::from(base).join("MiluDeer"))
            .unwrap_or_else(|_| std::env::temp_dir().join("MiluDeer"));
        let path = dir.join("milu_deer_state.json");
        Self::open_at(path)
    }

    pub fn in_memory() -> Self {
        Self {
            file_path: None,
            state: Mutex::new(PersistedState::default()),
        }
    }

    pub fn open_at(path: PathBuf) -> Self {
        let initial = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<PersistedState>(&raw).ok())
            .unwrap_or_default();
        Self {
            file_path: Some(path),
            state: Mutex::new(initial),
        }
    }

    fn persist(&self, state: &PersistedState) -> Result<(), DomainError> {
        let Some(ref path) = self.file_path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| DomainError::Storage(format!("创建存储目录失败: {e}")))?;
        }
        let json = serde_json::to_string_pretty(state)
            .map_err(|e| DomainError::Storage(format!("序列化状态失败: {e}")))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)
            .map_err(|e| DomainError::Storage(format!("写入临时状态文件失败: {e}")))?;
        let _ = fs::rename(&tmp, path).or_else(|_| fs::copy(&tmp, path).map(|_| ()));
        let _ = fs::remove_file(&tmp);
        Ok(())
    }
}

fn to_domain_account(s: &StoredAccount) -> NasAccount {
    NasAccount {
        id: s.id,
        nas_id: s.nas_id.clone(),
        uid: s.uid,
        nas_name: s.nas_name.clone(),
        address: s.address.clone(),
        host: s.host.clone(),
        port: s.port,
        use_https: s.use_https,
        username: s.username.clone(),
        conn_type: ConnectionType::from_str_lossy(&s.conn_type),
        token: s.token.clone(),
        long_token: s.long_token.clone(),
        secret: s.secret.clone(),
        back_id: s.back_id.clone(),
        fn_id: s.fn_id.clone(),
        fnos_version: s.fnos_version.clone(),
        os_edition: s.os_edition.clone(),
        sync_app_installed: s.sync_app_installed,
        connected: s.connected,
        created_at: s.created_at,
        updated_at: s.updated_at,
    }
}

fn from_domain_account(a: &NasAccount) -> StoredAccount {
    StoredAccount {
        id: a.id,
        nas_id: a.nas_id.clone(),
        uid: a.uid,
        nas_name: a.nas_name.clone(),
        address: a.address.clone(),
        host: a.host.clone(),
        port: a.port,
        use_https: a.use_https,
        username: a.username.clone(),
        conn_type: a.conn_type.as_str().to_owned(),
        token: a.token.clone(),
        long_token: a.long_token.clone(),
        secret: a.secret.clone(),
        back_id: a.back_id.clone(),
        fn_id: a.fn_id.clone(),
        fnos_version: a.fnos_version.clone(),
        os_edition: a.os_edition.clone(),
        sync_app_installed: a.sync_app_installed,
        connected: a.connected,
        created_at: a.created_at,
        updated_at: a.updated_at,
    }
}

fn to_domain_task(s: &StoredTask) -> SyncTask {
    SyncTask {
        id: s.id,
        nas_acc_id: s.nas_acc_id,
        name: s.name.clone(),
        address: s.address.clone(),
        conn_type: s.conn_type.clone(),
        mode: SyncMode::from_str(&s.mode).unwrap_or(SyncMode::TwoWay),
        nas_path: s.nas_path.clone(),
        pc_path: s.pc_path.clone(),
        status: TaskStatus::from_code(s.status),
        open_cloud: s.open_cloud,
        open_mirror: s.open_mirror,
        filter_rule: FilterRule {
            ignore_dotfiles: s.filter_rule.ignore_dotfiles,
            enable_ignore_ext: s.filter_rule.enable_ignore_ext,
            ignore_extensions: s.filter_rule.ignore_extensions.clone(),
            enable_size_lower: s.filter_rule.enable_size_lower,
            size_lower_bound: s.filter_rule.size_lower_bound,
            enable_size_upper: s.filter_rule.enable_size_upper,
            size_upper_bound: s.filter_rule.size_upper_bound,
        },
        selective_paths: s.selective_paths.clone(),
        sync_snapshot: s
            .sync_snapshot
            .iter()
            .map(|e| SyncedEntryState {
                rel_path: e.rel_path.clone(),
                is_dir: e.is_dir,
                local_size: e.local_size,
                local_mtime: e.local_mtime,
                local_blake3: e.local_blake3.clone(),
                remote_size: e.remote_size,
                remote_mtime: e.remote_mtime,
                cloud_state: CloudState::from_code(e.cloud_state),
            })
            .collect(),
        total_items: s.total_items,
        synced_items: s.synced_items,
        error_items: s.error_items,
        upload_speed_bps: s.upload_speed_bps,
        download_speed_bps: s.download_speed_bps,
        last_sync_at: s.last_sync_at,
        last_error: s.last_error.clone(),
        created_at: s.created_at,
        updated_at: s.updated_at,
    }
}

fn from_domain_task(t: &SyncTask) -> StoredTask {
    StoredTask {
        id: t.id,
        nas_acc_id: t.nas_acc_id,
        name: t.name.clone(),
        address: t.address.clone(),
        conn_type: t.conn_type.clone(),
        mode: t.mode.as_str().to_owned(),
        nas_path: t.nas_path.clone(),
        pc_path: t.pc_path.clone(),
        status: t.status.code(),
        open_cloud: t.open_cloud,
        open_mirror: t.open_mirror,
        filter_rule: StoredFilterRule {
            ignore_dotfiles: t.filter_rule.ignore_dotfiles,
            enable_ignore_ext: t.filter_rule.enable_ignore_ext,
            ignore_extensions: t.filter_rule.ignore_extensions.clone(),
            enable_size_lower: t.filter_rule.enable_size_lower,
            size_lower_bound: t.filter_rule.size_lower_bound,
            enable_size_upper: t.filter_rule.enable_size_upper,
            size_upper_bound: t.filter_rule.size_upper_bound,
        },
        selective_paths: t.selective_paths.clone(),
        sync_snapshot: t
            .sync_snapshot
            .iter()
            .map(|e| StoredSyncedEntry {
                rel_path: e.rel_path.clone(),
                is_dir: e.is_dir,
                local_size: e.local_size,
                local_mtime: e.local_mtime,
                local_blake3: e.local_blake3.clone(),
                remote_size: e.remote_size,
                remote_mtime: e.remote_mtime,
                cloud_state: e.cloud_state.code(),
            })
            .collect(),
        total_items: t.total_items,
        synced_items: t.synced_items,
        error_items: t.error_items,
        upload_speed_bps: t.upload_speed_bps,
        download_speed_bps: t.download_speed_bps,
        last_sync_at: t.last_sync_at,
        last_error: t.last_error.clone(),
        created_at: t.created_at,
        updated_at: t.updated_at,
    }
}

fn to_domain_log(s: &StoredLog) -> SyncLogEntry {
    SyncLogEntry {
        id: s.id,
        task_id: s.task_id,
        task_name: s.task_name.clone(),
        is_dir: s.is_dir,
        name: s.name.clone(),
        path: s.path.clone(),
        sync_folder: s.sync_folder.clone(),
        action_code: SyncActionCode::from_code(s.action_code),
        status: LogStatus::from_code(s.status),
        file_size: s.file_size,
        failed_code: s.failed_code,
        failed_text: s.failed_text.clone(),
        created_at: s.created_at,
    }
}

fn from_domain_log(l: &SyncLogEntry) -> StoredLog {
    StoredLog {
        id: l.id,
        task_id: l.task_id,
        task_name: l.task_name.clone(),
        is_dir: l.is_dir,
        name: l.name.clone(),
        path: l.path.clone(),
        sync_folder: l.sync_folder.clone(),
        action_code: l.action_code.code(),
        status: l.status.code(),
        file_size: l.file_size,
        failed_code: l.failed_code,
        failed_text: l.failed_text.clone(),
        created_at: l.created_at,
    }
}

impl SyncRepository for JsonSyncRepository {
    fn list_accounts(&self) -> Result<Vec<NasAccount>, DomainError> {
        let guard = self
            .state
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(guard.accounts.iter().map(to_domain_account).collect())
    }

    fn get_account(&self, id: u64) -> Result<Option<NasAccount>, DomainError> {
        let guard = self
            .state
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(guard
            .accounts
            .iter()
            .find(|a| a.id == id)
            .map(to_domain_account))
    }

    fn save_account(&self, mut account: NasAccount) -> Result<NasAccount, DomainError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        if account.id == 0 {
            guard.next_account_id += 1;
            account.id = guard.next_account_id;
        }
        let stored = from_domain_account(&account);
        if let Some(slot) = guard.accounts.iter_mut().find(|a| a.id == account.id) {
            *slot = stored;
        } else {
            guard.accounts.push(stored);
        }
        self.persist(&guard)?;
        Ok(account)
    }

    fn delete_account(&self, id: u64) -> Result<(), DomainError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        guard.accounts.retain(|a| a.id != id);
        self.persist(&guard)
    }

    fn list_tasks(&self) -> Result<Vec<SyncTask>, DomainError> {
        let guard = self
            .state
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(guard.tasks.iter().map(to_domain_task).collect())
    }

    fn get_task(&self, id: u64) -> Result<Option<SyncTask>, DomainError> {
        let guard = self
            .state
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(guard.tasks.iter().find(|t| t.id == id).map(to_domain_task))
    }

    fn save_task(&self, mut task: SyncTask) -> Result<SyncTask, DomainError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        if task.id == 0 {
            guard.next_task_id += 1;
            task.id = guard.next_task_id;
        }
        let stored = from_domain_task(&task);
        if let Some(slot) = guard.tasks.iter_mut().find(|t| t.id == task.id) {
            *slot = stored;
        } else {
            guard.tasks.push(stored);
        }
        self.persist(&guard)?;
        Ok(task)
    }

    fn delete_task(&self, id: u64) -> Result<(), DomainError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        guard.tasks.retain(|t| t.id != id);
        guard.logs.retain(|l| l.task_id != id);
        self.persist(&guard)
    }

    fn append_log(&self, mut entry: SyncLogEntry) -> Result<SyncLogEntry, DomainError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        if entry.id == 0 {
            guard.next_log_id += 1;
            entry.id = guard.next_log_id;
        }
        guard.logs.push(from_domain_log(&entry));
        self.persist(&guard)?;
        Ok(entry)
    }

    fn query_logs(&self, filter: &LogQueryFilter) -> Result<Vec<SyncLogEntry>, DomainError> {
        let guard = self
            .state
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        let search_lower = filter
            .search_query
            .as_ref()
            .map(|q| q.trim().to_ascii_lowercase())
            .filter(|q| !q.is_empty());
        let limit = if filter.limit == 0 { 200 } else { filter.limit };

        let mut results: Vec<SyncLogEntry> = guard
            .logs
            .iter()
            .rev()
            .filter(|l| {
                if let Some(tid) = filter.task_id {
                    if l.task_id != tid {
                        return false;
                    }
                }
                if let Some(st) = filter.status {
                    if l.status != st.code() {
                        return false;
                    }
                }
                if let Some(since) = filter.since_ms {
                    if l.created_at < since {
                        return false;
                    }
                }
                if let Some(ref q) = search_lower {
                    if !l.name.to_ascii_lowercase().contains(q)
                        && !l.path.to_ascii_lowercase().contains(q)
                    {
                        return false;
                    }
                }
                true
            })
            .take(limit)
            .map(to_domain_log)
            .collect();
        results.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id)));
        Ok(results)
    }

    fn clear_logs(&self) -> Result<(), DomainError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        guard.logs.clear();
        self.persist(&guard)
    }

    fn prune_logs(&self, max_age_days: u32, max_count: u64, now_ms: i64) -> Result<u64, DomainError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        let before = guard.logs.len();
        if max_age_days > 0 {
            let cutoff = now_ms - (max_age_days as i64) * 86_400_000;
            guard.logs.retain(|l| l.created_at >= cutoff);
        }
        if max_count > 0 {
            let max_keep = max_count.min(usize::MAX as u64) as usize;
            if guard.logs.len() > max_keep {
                let drain_count = guard.logs.len() - max_keep;
                guard.logs.drain(0..drain_count);
            }
        }
        let removed = before.saturating_sub(guard.logs.len()) as u64;
        if removed > 0 {
            self.persist(&guard)?;
        }
        Ok(removed)
    }

    fn get_settings(&self) -> Result<AppSettings, DomainError> {
        let guard = self
            .state
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(guard
            .settings
            .as_ref()
            .map(|s| AppSettings {
                auto_start: s.auto_start,
                auto_update: s.auto_update,
                language: s.language.clone(),
                dark_mode: s.dark_mode,
                log_save_day: s.log_save_day,
                log_save_size: s.log_save_size,
                global_upload_speed_limit: s.global_upload_speed_limit,
                global_download_speed_limit: s.global_download_speed_limit,
            })
            .unwrap_or_default())
    }

    fn save_settings(&self, settings: AppSettings) -> Result<AppSettings, DomainError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        guard.settings = Some(StoredSettings {
            auto_start: settings.auto_start,
            auto_update: settings.auto_update,
            language: settings.language.clone(),
            dark_mode: settings.dark_mode,
            log_save_day: settings.log_save_day,
            log_save_size: settings.log_save_size,
            global_upload_speed_limit: settings.global_upload_speed_limit,
            global_download_speed_limit: settings.global_download_speed_limit,
        });
        self.persist(&guard)?;
        Ok(settings)
    }
}
