//! Thin NSH interface adapter & composition root bridging Milu Deer use cases to TSX.
//!
//! Contains NO core business rules; delegates every operation to `milu-deer-application`.

use milu_deer_application::dto::{CreateTaskInput, UpdateTaskInput};
use milu_deer_application::use_cases::{
    BrowseRemoteDirsUseCase, ConnectNasUseCase, CreateRemoteDirUseCase, CreateTaskUseCase,
    DeleteNasAccountUseCase, DiscoverLanDevicesUseCase, GetBootstrapUseCase,
    ManageCloudFileUseCase, ManageLogsUseCase, ManageSettingsUseCase, MutateTaskStateUseCase,
    ProbeNasServerUseCase, RunSyncCycleUseCase, UpdateTaskUseCase,
};
use milu_deer_domain::entities::{
    AppSettings, CloudVfsAction, FilterRule, LogQueryFilter, LogStatus, NasAccount, RemoteDirEntry,
    SyncLogEntry, SyncMode, SyncTask, SyncedEntryState, TaskStatus,
};
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::{
    CloudActionHandler, FileStatusPublisher, LocalFileSystem, SyncRepository,
};
use milu_deer_infrastructure::crypto::{
    InMemoryMasterKeyStore, KeyringMasterKeyStore, MasterKeyStore,
};
use milu_deer_infrastructure::fs::{AppPaths, StdLocalFileSystem, load_env_prefill};
use milu_deer_infrastructure::logging::init_logging_in_dir;
use milu_deer_infrastructure::network::FnosNasGateway;
use milu_deer_infrastructure::repositories::SqliteSyncRepository;
use milu_deer_infrastructure::shell::DolphinStatusServer;
use milu_deer_infrastructure::vfs::{CloudHydrator, LinuxFuseVfsManager};
use nsh_core::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const AUTO_SYNC_POLL_INTERVAL_MS: u64 = 3_000;
const AUTO_SYNC_ERROR_BACKOFF_SECS: u64 = 15;

fn ok_json(data: Value) -> String {
    json!({ "ok": true, "data": data }).to_string()
}

fn err_json(msg: impl ToString) -> String {
    json!({ "ok": false, "error": msg.to_string() }).to_string()
}

fn account_to_json(a: &NasAccount) -> Value {
    json!({
        "id": a.id,
        "nasId": a.nas_id,
        "uid": a.uid,
        "nasName": a.nas_name,
        "address": a.address,
        "host": a.host,
        "port": a.port,
        "useHttps": a.use_https,
        "username": a.username,
        "connType": a.conn_type.as_str(),
        "fnId": a.fn_id,
        "fnosVersion": a.fnos_version,
        "osEdition": a.os_edition,
        "syncAppInstalled": a.sync_app_installed,
        "connected": a.connected,
        "createdAt": a.created_at,
        "updatedAt": a.updated_at,
    })
}

fn filter_rule_to_json(r: &FilterRule) -> Value {
    json!({
        "ignoreDotfiles": r.ignore_dotfiles,
        "enableIgnoreExt": r.enable_ignore_ext,
        "ignoreExtensions": r.ignore_extensions,
        "enableSizeLower": r.enable_size_lower,
        "sizeLowerBound": r.size_lower_bound,
        "enableSizeUpper": r.enable_size_upper,
        "sizeUpperBound": r.size_upper_bound,
    })
}

fn task_to_json(t: &SyncTask) -> Value {
    json!({
        "id": t.id,
        "nasAccId": t.nas_acc_id,
        "name": t.name,
        "address": t.address,
        "connType": t.conn_type,
        "mode": t.mode.as_str(),
        "nasPath": t.nas_path,
        "pcPath": t.pc_path,
        "status": t.status.code(),
        "openCloud": t.open_cloud,
        "openMirror": t.open_mirror,
        "filterRule": filter_rule_to_json(&t.filter_rule),
        "selectivePaths": t.selective_paths,
        "totalItems": t.total_items,
        "syncedItems": t.synced_items,
        "errorItems": t.error_items,
        "uploadSpeedBps": t.upload_speed_bps,
        "downloadSpeedBps": t.download_speed_bps,
        "lastSyncAt": t.last_sync_at,
        "lastError": t.last_error,
        "createdAt": t.created_at,
        "updatedAt": t.updated_at,
    })
}

fn log_to_json(l: &SyncLogEntry) -> Value {
    json!({
        "id": l.id,
        "taskId": l.task_id,
        "taskName": l.task_name,
        "isDir": l.is_dir,
        "name": l.name,
        "path": l.path,
        "syncFolder": l.sync_folder,
        "actionCode": l.action_code.code(),
        "actionLabel": l.action_code.label_zh(),
        "status": l.status.code(),
        "fileSize": l.file_size,
        "failedCode": l.failed_code,
        "failedText": l.failed_text,
        "createdAt": l.created_at,
    })
}

fn settings_to_json(s: &AppSettings) -> Value {
    json!({
        "autoStart": s.auto_start,
        "autoUpdate": s.auto_update,
        "language": s.language,
        "darkMode": s.dark_mode,
        "logSaveDay": s.log_save_day,
        "logSaveSize": s.log_save_size,
        "globalUploadSpeedLimit": s.global_upload_speed_limit,
        "globalDownloadSpeedLimit": s.global_download_speed_limit,
    })
}

fn remote_entry_to_json(e: &RemoteDirEntry) -> Value {
    json!({
        "name": e.name,
        "path": e.path,
        "isDir": e.is_dir,
        "size": e.size,
        "mtime": e.mtime,
        "volume": e.volume,
        "isTeam": e.is_team,
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FilterRulePayload {
    ignore_dotfiles: bool,
    enable_ignore_ext: bool,
    ignore_extensions: Vec<String>,
    enable_size_lower: bool,
    size_lower_bound: u64,
    enable_size_upper: bool,
    size_upper_bound: u64,
}

impl From<FilterRulePayload> for FilterRule {
    fn from(p: FilterRulePayload) -> Self {
        Self {
            ignore_dotfiles: p.ignore_dotfiles,
            enable_ignore_ext: p.enable_ignore_ext,
            ignore_extensions: p.ignore_extensions,
            enable_size_lower: p.enable_size_lower,
            size_lower_bound: p.size_lower_bound,
            enable_size_upper: p.enable_size_upper,
            size_upper_bound: p.size_upper_bound,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateTaskPayload {
    nas_acc_id: u64,
    name: String,
    mode: String,
    nas_path: String,
    pc_path: String,
    open_cloud: bool,
    #[serde(default)]
    open_mirror: bool,
    filter_rule: Option<FilterRulePayload>,
    selective_paths: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateTaskPayload {
    task_id: u64,
    name: String,
    mode: String,
    nas_path: String,
    pc_path: String,
    open_cloud: bool,
    #[serde(default)]
    open_mirror: bool,
    filter_rule: Option<FilterRulePayload>,
    selective_paths: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LogQueryPayload {
    task_id: Option<u64>,
    status: Option<u8>,
    search_query: Option<String>,
    days: Option<u32>,
    limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SettingsPayload {
    auto_start: bool,
    auto_update: bool,
    language: String,
    dark_mode: bool,
    log_save_day: u32,
    log_save_size: u64,
    global_upload_speed_limit: i64,
    global_download_speed_limit: i64,
}

/// Bridges FUSE3 on-demand hydration callbacks and file manager context-menu actions
/// (`Hydrate`/`Dehydrate`/`Pin`/`Unpin`) to [`ManageCloudFileUseCase`].
struct SyncControllerCloudBridge {
    gateway: Arc<FnosNasGateway>,
    repo: Arc<SqliteSyncRepository>,
    fs: Arc<StdLocalFileSystem>,
    status_server: Arc<DolphinStatusServer>,
    sync_lock: Arc<Mutex<()>>,
    worker_wakeup: Arc<(Mutex<u64>, Condvar)>,
    vfs_manager: Mutex<Weak<LinuxFuseVfsManager>>,
}

impl SyncControllerCloudBridge {
    fn set_vfs_manager(&self, manager: &Arc<LinuxFuseVfsManager>) {
        if let Ok(mut guard) = self.vfs_manager.lock() {
            *guard = Arc::downgrade(manager);
        }
    }

    fn wake_worker(&self) {
        let (lock, cvar) = &*self.worker_wakeup;
        if let Ok(mut seq) = lock.lock() {
            *seq = seq.wrapping_add(1);
            cvar.notify_all();
        }
    }
}

impl CloudHydrator for SyncControllerCloudBridge {
    fn hydrate(
        &self,
        task_id: u64,
        rel_path: &str,
        cache_root: &Path,
    ) -> Result<SyncedEntryState, DomainError> {
        let _guard = self
            .sync_lock
            .lock()
            .map_err(|_| DomainError::Storage("同步调度器锁异常".into()))?;
        ManageCloudFileUseCase::new(self.gateway.as_ref(), self.repo.as_ref(), self.fs.as_ref())
            .with_status_publisher(self.status_server.as_ref())
            .hydrate_file_on_demand(task_id, rel_path, &cache_root.to_string_lossy())
    }

    fn notify_local_change(&self, _task_id: u64) {
        self.wake_worker();
    }
}

impl CloudActionHandler for SyncControllerCloudBridge {
    fn handle_cloud_action(
        &self,
        abs_path: &str,
        action: CloudVfsAction,
    ) -> Result<String, DomainError> {
        let vfs = self
            .vfs_manager
            .lock()
            .ok()
            .and_then(|w| w.upgrade())
            .ok_or_else(|| DomainError::Storage("按需同步 VFS 管理器未初始化".into()))?;
        let (task_id, rel_path, cache_root) = vfs
            .resolve_abs_path(abs_path)
            .ok_or_else(|| DomainError::NotFound(format!("路径不属于已挂载的按需同步任务：{abs_path}")))?;

        let _guard = self
            .sync_lock
            .lock()
            .map_err(|_| DomainError::Storage("同步调度器忙，请稍后重试".into()))?;
        let result = ManageCloudFileUseCase::new(
            self.gateway.as_ref(),
            self.repo.as_ref(),
            self.fs.as_ref(),
        )
        .with_status_publisher(self.status_server.as_ref())
        .execute_action(task_id, &rel_path, &cache_root.to_string_lossy(), action)?;

        if let Ok(Some(updated_task)) = self.repo.get_task(task_id) {
            vfs.sync_task(&updated_task);
        }
        Ok(result.summary)
    }
}

/// Composition root controller exposed to TSX as `SyncController`.
///
/// Runs a non-blocking background auto-sync worker (polling every 3s and waking
/// immediately on task creation, edit, resume, or account reconnection) so local
/// and remote changes sync automatically without manual intervention.
#[class]
pub struct SyncController {
    gateway: Arc<FnosNasGateway>,
    repo: Arc<SqliteSyncRepository>,
    fs: Arc<StdLocalFileSystem>,
    status_server: Arc<DolphinStatusServer>,
    vfs_manager: Arc<LinuxFuseVfsManager>,
    sync_lock: Arc<Mutex<()>>,
    worker_stop: Arc<AtomicBool>,
    worker_wakeup: Arc<(Mutex<u64>, Condvar)>,
}

impl Drop for SyncController {
    fn drop(&mut self) {
        self.worker_stop.store(true, Ordering::SeqCst);
        let (lock, cvar) = &*self.worker_wakeup;
        if let Ok(mut seq) = lock.lock() {
            *seq = seq.wrapping_add(1);
            cvar.notify_all();
        }
    }
}

impl SyncController {
    fn notify_worker(&self) {
        let (lock, cvar) = &*self.worker_wakeup;
        if let Ok(mut seq) = lock.lock() {
            *seq = seq.wrapping_add(1);
            cvar.notify_all();
        }
    }

    fn spawn_background_worker(
        gateway: Arc<FnosNasGateway>,
        repo: Arc<SqliteSyncRepository>,
        fs: Arc<StdLocalFileSystem>,
        status_server: Arc<DolphinStatusServer>,
        vfs_manager: Arc<LinuxFuseVfsManager>,
        sync_lock: Arc<Mutex<()>>,
        worker_stop: Arc<AtomicBool>,
        worker_wakeup: Arc<(Mutex<u64>, Condvar)>,
    ) {
        let _ = std::thread::Builder::new()
            .name("milu-sync-worker".into())
            .spawn(move || {
                // Brief startup settle delay so initial UI render completes instantaneously
                std::thread::sleep(Duration::from_millis(500));

                let mut error_backoff: HashMap<u64, Instant> = HashMap::new();
                let mut last_seen_gen: u64 = 0;

                while !worker_stop.load(Ordering::SeqCst) {
                    let forced_wakeup = {
                        let (lock, _) = &*worker_wakeup;
                        let cur = lock.lock().map(|g| *g).unwrap_or(last_seen_gen);
                        if cur != last_seen_gen {
                            last_seen_gen = cur;
                            true
                        } else {
                            false
                        }
                    };
                    if forced_wakeup {
                        error_backoff.clear();
                    }

                    if let Ok(tasks) = repo.list_tasks() {
                        for task in tasks {
                            if worker_stop.load(Ordering::SeqCst) {
                                break;
                            }
                            if task.status == TaskStatus::Paused {
                                continue;
                            }
                            if let Some(until) = error_backoff.get(&task.id) {
                                if Instant::now() < *until {
                                    continue;
                                }
                            }

                            let Ok(_guard) = sync_lock.lock() else {
                                break;
                            };
                            // Re-check task status inside the lock in case it was paused or deleted
                            let Some(current_task) = repo
                                .get_task(task.id)
                                .ok()
                                .flatten()
                                .filter(|t| t.status != TaskStatus::Paused)
                            else {
                                continue;
                            };

                            let is_cloud = current_task.mode == SyncMode::TwoWay
                                && current_task.open_cloud;
                            let effective_root = vfs_manager.effective_local_root(&current_task);
                            let pending_deletions = if is_cloud {
                                vfs_manager.take_pending_cloud_deletions(current_task.id)
                            } else {
                                Default::default()
                            };

                            let mut use_case = RunSyncCycleUseCase::new(
                                gateway.as_ref(),
                                repo.as_ref(),
                                fs.as_ref(),
                            )
                            .with_status_publisher(status_server.as_ref());
                            if is_cloud {
                                use_case = use_case
                                    .with_local_root_override(&effective_root)
                                    .with_pending_cloud_deletions(&pending_deletions);
                            }

                            match use_case.execute(current_task.id) {
                                Ok(report) if report.error_count == 0 => {
                                    error_backoff.remove(&task.id);
                                    if is_cloud {
                                        if let Ok(Some(refreshed)) = repo.get_task(task.id) {
                                            vfs_manager.sync_task(&refreshed);
                                        }
                                    }
                                    if report.uploaded_count > 0
                                        || report.downloaded_count > 0
                                        || report.deleted_local_count > 0
                                        || report.deleted_remote_count > 0
                                    {
                                        tracing::info!(
                                            task_id = task.id,
                                            uploaded = report.uploaded_count,
                                            downloaded = report.downloaded_count,
                                            deleted_local = report.deleted_local_count,
                                            deleted_remote = report.deleted_remote_count,
                                            "Background sync cycle completed with changes"
                                        );
                                    }
                                }
                                Ok(report) => {
                                    if is_cloud {
                                        if let Ok(Some(refreshed)) = repo.get_task(task.id) {
                                            vfs_manager.sync_task(&refreshed);
                                        }
                                    }
                                    tracing::warn!(
                                        task_id = task.id,
                                        errors = report.error_count,
                                        summary = %report.summary,
                                        "Background sync cycle finished with errors; entering backoff"
                                    );
                                    error_backoff.insert(
                                        task.id,
                                        Instant::now()
                                            + Duration::from_secs(AUTO_SYNC_ERROR_BACKOFF_SECS),
                                    );
                                }
                                Err(err) => {
                                    if is_cloud {
                                        vfs_manager.restore_pending_cloud_deletions(
                                            current_task.id,
                                            pending_deletions,
                                        );
                                    }
                                    tracing::error!(
                                        task_id = task.id,
                                        error = %err,
                                        "Background sync cycle failed; entering backoff"
                                    );
                                    error_backoff.insert(
                                        task.id,
                                        Instant::now()
                                            + Duration::from_secs(AUTO_SYNC_ERROR_BACKOFF_SECS),
                                    );
                                }
                            }
                        }
                    }

                    if worker_stop.load(Ordering::SeqCst) {
                        break;
                    }

                    let (lock, cvar) = &*worker_wakeup;
                    if let Ok(guard) = lock.lock() {
                        if *guard == last_seen_gen {
                            let _ = cvar.wait_timeout(
                                guard,
                                Duration::from_millis(AUTO_SYNC_POLL_INTERVAL_MS),
                            );
                        }
                    }
                }
            });
    }
}

/// Runtime options controlling background daemons and credential storage for [`SyncController`].
#[derive(Debug, Clone)]
pub(crate) struct SyncControllerOptions {
    pub disable_auto_sync: bool,
    pub disable_status_server: bool,
    pub disable_fuse: bool,
    pub use_in_memory_keystore: bool,
}

impl SyncControllerOptions {
    fn from_env() -> Self {
        let env_true = |name: &str| {
            std::env::var(name)
                .map(|v| {
                    let trimmed = v.trim();
                    trimmed == "1" || trimmed.eq_ignore_ascii_case("true")
                })
                .unwrap_or(false)
        };
        let disable_auto_sync = cfg!(test) || env_true("MILU_DEER_DISABLE_AUTO_SYNC");
        let disable_status_server =
            disable_auto_sync || env_true("MILU_DEER_DISABLE_STATUS_SERVER");
        let disable_fuse = disable_auto_sync || env_true("MILU_DEER_DISABLE_FUSE");
        let use_in_memory_keystore = cfg!(test) || env_true("MILU_DEER_IN_MEMORY_KEYSTORE");
        Self {
            disable_auto_sync,
            disable_status_server,
            disable_fuse,
            use_in_memory_keystore,
        }
    }
}

impl SyncController {
    /// Creates a controller explicitly bound to `paths` and `options` (for isolated tests).
    pub(crate) fn new_with_paths(paths: AppPaths, options: SyncControllerOptions) -> Self {
        init_logging_in_dir(&paths.logs_dir);

        let gateway = Arc::new(FnosNasGateway::new());
        let key_store: Arc<dyn MasterKeyStore> = if options.use_in_memory_keystore {
            Arc::new(InMemoryMasterKeyStore::new())
        } else {
            Arc::new(KeyringMasterKeyStore::new(Some(
                paths.fallback_master_key.clone(),
            )))
        };
        let repo = Arc::new(match SqliteSyncRepository::open_with_paths(&paths, key_store) {
            Ok(r) => r,
            Err(err) => {
                tracing::error!(
                    error = %err,
                    "Failed to open disk SqliteSyncRepository; falling back to in-memory SQLite"
                );
                SqliteSyncRepository::in_memory()
                    .expect("in-memory SqliteSyncRepository initialization failed")
            }
        });
        let fs = Arc::new(StdLocalFileSystem);
        let sync_lock = Arc::new(Mutex::new(()));
        let worker_stop = Arc::new(AtomicBool::new(false));
        let worker_wakeup = Arc::new((Mutex::new(0u64), Condvar::new()));

        let status_server = Arc::new(if options.disable_status_server {
            DolphinStatusServer::disabled()
        } else {
            DolphinStatusServer::start_default()
        });

        let cloud_bridge = Arc::new(SyncControllerCloudBridge {
            gateway: Arc::clone(&gateway),
            repo: Arc::clone(&repo),
            fs: Arc::clone(&fs),
            status_server: Arc::clone(&status_server),
            sync_lock: Arc::clone(&sync_lock),
            worker_wakeup: Arc::clone(&worker_wakeup),
            vfs_manager: Mutex::new(Weak::new()),
        });
        let enable_kernel_fuse = cfg!(target_os = "linux") && !options.disable_fuse;
        let vfs_manager = Arc::new(LinuxFuseVfsManager::new(
            paths.cloud_cache_dir,
            Arc::clone(&cloud_bridge) as Arc<dyn CloudHydrator>,
            enable_kernel_fuse,
        ));
        cloud_bridge.set_vfs_manager(&vfs_manager);
        status_server.set_cloud_action_handler(cloud_bridge);

        if let Ok(tasks) = repo.list_tasks() {
            status_server.sync_tasks_snapshot(&tasks);
            vfs_manager.sync_all_tasks(&tasks);
        }

        if !options.disable_auto_sync {
            Self::spawn_background_worker(
                Arc::clone(&gateway),
                Arc::clone(&repo),
                Arc::clone(&fs),
                Arc::clone(&status_server),
                Arc::clone(&vfs_manager),
                Arc::clone(&sync_lock),
                Arc::clone(&worker_stop),
                Arc::clone(&worker_wakeup),
            );
        }

        Self {
            gateway,
            repo,
            fs,
            status_server,
            vfs_manager,
            sync_lock,
            worker_stop,
            worker_wakeup,
        }
    }
}

#[class]
impl SyncController {
    /// Creates a new sync controller backed by persistent local storage, live fnOS gateway,
    /// and a background automatic synchronization worker.
    pub fn new() -> Self {
        Self::new_with_paths(AppPaths::resolve_default(), SyncControllerOptions::from_env())
    }

    /// Loads saved accounts, tasks, recent logs, settings, summary, and optional `.env` prefill.
    pub fn get_bootstrap_json(&self) -> String {
        match GetBootstrapUseCase::new(self.repo.as_ref()).execute() {
            Ok(snap) => {
                let env_prefill = load_env_prefill().map(|e| {
                    json!({
                        "url": e.url,
                        "username": e.username,
                        "password": e.password,
                    })
                });
                ok_json(json!({
                    "accounts": snap.accounts.iter().map(account_to_json).collect::<Vec<_>>(),
                    "tasks": snap.tasks.iter().map(task_to_json).collect::<Vec<_>>(),
                    "recentLogs": snap.recent_logs.iter().map(log_to_json).collect::<Vec<_>>(),
                    "settings": settings_to_json(&snap.settings),
                    "summary": {
                        "totalTasks": snap.summary.total_tasks,
                        "syncingTasks": snap.summary.syncing_tasks,
                        "pausedTasks": snap.summary.paused_tasks,
                        "completedTasks": snap.summary.completed_tasks,
                        "errorTasks": snap.summary.error_tasks,
                        "connectedAccounts": snap.summary.connected_accounts,
                        "totalUploadBps": snap.summary.total_upload_bps,
                        "totalDownloadBps": snap.summary.total_download_bps,
                        "globalStatus": snap.summary.global_status,
                    },
                    "envPrefill": env_prefill,
                    "appVersion": env!("CARGO_PKG_VERSION"),
                    "updateCheckEnabled": snap.update_check_enabled,
                }))
            }
            Err(e) => err_json(e),
        }
    }

    /// Probes `/trimfn`, `/fn-sync/`, and `/sync/comm` on the target NAS.
    pub fn probe_server_json(&self, address: String, prefer_https: bool) -> String {
        match ProbeNasServerUseCase::new(self.gateway.as_ref()).execute(&address, prefer_https) {
            Ok(p) => ok_json(json!({
                "address": p.address,
                "host": p.host,
                "port": p.port,
                "useHttps": p.use_https,
                "connType": p.conn_type.as_str(),
                "reachable": p.reachable,
                "syncAppInstalled": p.sync_app_installed,
                "fnId": p.fn_id,
                "osEdition": p.os_edition,
                "syncServerVersion": p.sync_server_version,
                "message": p.message,
            })),
            Err(e) => err_json(e),
        }
    }

    /// Authenticates against fnOS via RSA+AES hybrid WebSocket login and saves the account.
    pub fn connect_nas_json(
        &self,
        address: String,
        username: String,
        password: String,
        prefer_https: bool,
    ) -> String {
        match ConnectNasUseCase::new(self.gateway.as_ref(), self.repo.as_ref()).execute(
            &address,
            &username,
            &password,
            prefer_https,
        ) {
            Ok(acc) => {
                if let Ok(tasks) = self.repo.list_tasks() {
                    self.status_server.sync_tasks_snapshot(&tasks);
                }
                self.notify_worker();
                ok_json(account_to_json(&acc))
            }
            Err(e) => err_json(e),
        }
    }

    /// Removes a saved NAS account and its associated sync tasks.
    pub fn delete_account_json(&self, account_id: u32) -> String {
        match DeleteNasAccountUseCase::new(self.repo.as_ref()).execute(account_id as u64) {
            Ok(()) => {
                if let Ok(tasks) = self.repo.list_tasks() {
                    self.status_server.sync_tasks_snapshot(&tasks);
                    self.vfs_manager.sync_all_tasks(&tasks);
                }
                ok_json(json!({ "deleted": account_id }))
            }
            Err(e) => err_json(e),
        }
    }

    /// Scans the local LAN subnet for fnOS devices.
    pub fn discover_lan_devices_json(&self) -> String {
        match DiscoverLanDevicesUseCase::new(self.gateway.as_ref()).execute() {
            Ok(list) => ok_json(json!(
                list.into_iter()
                    .map(|d| json!({
                        "host": d.host,
                        "port": d.port,
                        "fnId": d.fn_id,
                        "hostName": d.host_name,
                        "syncAppInstalled": d.sync_app_installed,
                        "latencyMs": d.latency_ms,
                    }))
                    .collect::<Vec<_>>()
            )),
            Err(e) => err_json(e),
        }
    }

    /// Lists remote NAS folders via `file.lsDir`, `file.ls`, or `file.team.lsDir`.
    pub fn list_remote_dirs_json(
        &self,
        account_id: u32,
        path: String,
        is_team: bool,
    ) -> String {
        let opt = if path.trim().is_empty() {
            None
        } else {
            Some(path.as_str())
        };
        match BrowseRemoteDirsUseCase::new(self.gateway.as_ref(), self.repo.as_ref())
            .execute(account_id as u64, opt, is_team)
        {
            Ok(entries) => {
                ok_json(json!(entries.iter().map(remote_entry_to_json).collect::<Vec<_>>()))
            }
            Err(e) => err_json(e),
        }
    }

    /// Creates a new folder on the remote NAS via `file.mkdir`.
    pub fn create_remote_dir_json(&self, account_id: u32, path: String) -> String {
        match CreateRemoteDirUseCase::new(self.gateway.as_ref(), self.repo.as_ref())
            .execute(account_id as u64, &path)
        {
            Ok(()) => ok_json(json!({ "path": path })),
            Err(e) => err_json(e),
        }
    }

    /// Lists local PC directories (or common Windows folders & drive roots when `path` is empty).
    pub fn list_local_dirs_json(&self, path: String) -> String {
        let opt = if path.trim().is_empty() {
            None
        } else {
            Some(path.as_str())
        };
        match self.fs.list_local_dirs(opt) {
            Ok(items) => ok_json(json!(
                items
                    .into_iter()
                    .map(|i| json!({
                        "name": i.name,
                        "path": i.path,
                        "isDir": i.is_dir,
                        "size": i.size,
                    }))
                    .collect::<Vec<_>>()
            )),
            Err(e) => err_json(e),
        }
    }

    /// Opens the OS native folder picker dialog and returns `{ path: string | null }`.
    pub fn pick_local_folder_json(&self, initial_path: String) -> String {
        let opt = if initial_path.trim().is_empty() {
            None
        } else {
            Some(initial_path.as_str())
        };
        match self.fs.pick_local_folder(opt) {
            Ok(path) => ok_json(json!({ "path": path })),
            Err(e) => err_json(e),
        }
    }

    /// Creates a new sync task with full domain validation.
    pub fn create_task_json(&self, payload_json: String) -> String {
        let payload: CreateTaskPayload = match serde_json::from_str(&payload_json) {
            Ok(p) => p,
            Err(e) => return err_json(format!("参数解析失败: {e}")),
        };
        let mode = match SyncMode::from_str(&payload.mode) {
            Ok(m) => m,
            Err(e) => return err_json(e),
        };
        let input = CreateTaskInput {
            nas_acc_id: payload.nas_acc_id,
            name: payload.name,
            mode,
            nas_path: payload.nas_path,
            pc_path: payload.pc_path,
            open_cloud: payload.open_cloud,
            open_mirror: payload.open_mirror,
            filter_rule: payload.filter_rule.map(Into::into).unwrap_or_default(),
            selective_paths: payload.selective_paths.unwrap_or_default(),
        };
        match CreateTaskUseCase::new(self.repo.as_ref(), self.fs.as_ref())
            .with_status_publisher(self.status_server.as_ref())
            .execute(input)
        {
            Ok(task) => {
                self.vfs_manager.sync_task(&task);
                self.notify_worker();
                ok_json(task_to_json(&task))
            }
            Err(e) => err_json(e),
        }
    }

    /// Updates an existing sync task and its filter rules.
    pub fn update_task_json(&self, payload_json: String) -> String {
        let payload: UpdateTaskPayload = match serde_json::from_str(&payload_json) {
            Ok(p) => p,
            Err(e) => return err_json(format!("参数解析失败: {e}")),
        };
        let mode = match SyncMode::from_str(&payload.mode) {
            Ok(m) => m,
            Err(e) => return err_json(e),
        };
        let input = UpdateTaskInput {
            task_id: payload.task_id,
            name: payload.name,
            mode,
            nas_path: payload.nas_path,
            pc_path: payload.pc_path,
            open_cloud: payload.open_cloud,
            open_mirror: payload.open_mirror,
            filter_rule: payload.filter_rule.map(Into::into).unwrap_or_default(),
            selective_paths: payload.selective_paths.unwrap_or_default(),
        };
        match UpdateTaskUseCase::new(self.repo.as_ref(), self.fs.as_ref())
            .with_status_publisher(self.status_server.as_ref())
            .execute(input)
        {
            Ok(task) => {
                self.vfs_manager.sync_task(&task);
                self.notify_worker();
                ok_json(task_to_json(&task))
            }
            Err(e) => err_json(e),
        }
    }

    /// Pauses a sync task.
    pub fn pause_task_json(&self, task_id: u32) -> String {
        match MutateTaskStateUseCase::new(self.repo.as_ref())
            .with_status_publisher(self.status_server.as_ref())
            .pause(task_id as u64)
        {
            Ok(task) => ok_json(task_to_json(&task)),
            Err(e) => err_json(e),
        }
    }

    /// Resumes a paused sync task.
    pub fn resume_task_json(&self, task_id: u32) -> String {
        match MutateTaskStateUseCase::new(self.repo.as_ref())
            .with_status_publisher(self.status_server.as_ref())
            .resume(task_id as u64)
        {
            Ok(task) => {
                self.notify_worker();
                ok_json(task_to_json(&task))
            }
            Err(e) => err_json(e),
        }
    }

    /// Toggles on-demand cloud sync (`open_cloud`) for a task.
    pub fn set_open_cloud_json(&self, task_id: u32, open_cloud: bool) -> String {
        match MutateTaskStateUseCase::new(self.repo.as_ref())
            .with_status_publisher(self.status_server.as_ref())
            .set_open_cloud(task_id as u64, open_cloud)
        {
            Ok(task) => {
                self.vfs_manager.sync_task(&task);
                self.notify_worker();
                ok_json(task_to_json(&task))
            }
            Err(e) => err_json(e),
        }
    }

    /// Deletes a sync task (without deleting synced local files).
    pub fn delete_task_json(&self, task_id: u32) -> String {
        match MutateTaskStateUseCase::new(self.repo.as_ref())
            .with_status_publisher(self.status_server.as_ref())
            .delete(task_id as u64)
        {
            Ok(()) => {
                self.vfs_manager.deactivate_task(task_id as u64, true);
                ok_json(json!({ "deleted": task_id }))
            }
            Err(e) => err_json(e),
        }
    }

    /// Runs a live reconciliation sync cycle for the given task under the sync lock.
    pub fn run_sync_now_json(&self, task_id: u32) -> String {
        let _guard = match self.sync_lock.lock() {
            Ok(g) => g,
            Err(_) => return err_json("同步调度器忙，请稍后重试"),
        };
        let task_opt = self.repo.get_task(task_id as u64).ok().flatten();
        let is_cloud = task_opt
            .as_ref()
            .is_some_and(|t| t.mode == SyncMode::TwoWay && t.open_cloud);
        let effective_root = task_opt
            .as_ref()
            .map(|t| self.vfs_manager.effective_local_root(t))
            .unwrap_or_default();
        let pending_deletions = if is_cloud {
            self.vfs_manager.take_pending_cloud_deletions(task_id as u64)
        } else {
            Default::default()
        };

        let mut use_case = RunSyncCycleUseCase::new(
            self.gateway.as_ref(),
            self.repo.as_ref(),
            self.fs.as_ref(),
        )
        .with_status_publisher(self.status_server.as_ref());
        if is_cloud {
            use_case = use_case
                .with_local_root_override(&effective_root)
                .with_pending_cloud_deletions(&pending_deletions);
        }

        match use_case.execute(task_id as u64) {
            Ok(report) => {
                if is_cloud {
                    if let Ok(Some(refreshed)) = self.repo.get_task(task_id as u64) {
                        self.vfs_manager.sync_task(&refreshed);
                    }
                }
                ok_json(json!({
                    "taskId": report.task_id,
                    "localFilesScanned": report.local_files_scanned,
                    "remoteFilesScanned": report.remote_files_scanned,
                    "uploadedCount": report.uploaded_count,
                    "downloadedCount": report.downloaded_count,
                    "deletedLocalCount": report.deleted_local_count,
                    "deletedRemoteCount": report.deleted_remote_count,
                    "conflictCount": report.conflict_count,
                    "dirsCreated": report.dirs_created,
                    "skippedFiltered": report.skipped_filtered,
                    "errorCount": report.error_count,
                    "bytesUploaded": report.bytes_uploaded,
                    "bytesDownloaded": report.bytes_downloaded,
                    "summary": report.summary,
                }))
            }
            Err(e) => {
                if is_cloud {
                    self.vfs_manager
                        .restore_pending_cloud_deletions(task_id as u64, pending_deletions);
                }
                err_json(e)
            }
        }
    }

    /// Queries sync logs with optional task, status, time range, and filename search filters.
    pub fn query_logs_json(&self, filter_json: String) -> String {
        let payload: LogQueryPayload = serde_json::from_str(&filter_json).unwrap_or(LogQueryPayload {
            task_id: None,
            status: None,
            search_query: None,
            days: None,
            limit: Some(200),
        });
        let since_ms = payload.days.map(|days| {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            now - (days as i64) * 86_400_000
        });
        let filter = LogQueryFilter {
            task_id: payload.task_id,
            status: payload.status.map(LogStatus::from_code),
            search_query: payload.search_query,
            since_ms,
            limit: payload.limit.unwrap_or(200),
        };
        match ManageLogsUseCase::new(self.repo.as_ref(), self.fs.as_ref()).query(&filter) {
            Ok(logs) => ok_json(json!(logs.iter().map(log_to_json).collect::<Vec<_>>())),
            Err(e) => err_json(e),
        }
    }

    /// Clears all persisted sync logs.
    pub fn clear_logs_json(&self) -> String {
        match ManageLogsUseCase::new(self.repo.as_ref(), self.fs.as_ref()).clear_all() {
            Ok(()) => ok_json(json!({ "cleared": true })),
            Err(e) => err_json(e),
        }
    }

    /// Exports sync logs to a CSV file in Downloads and returns the exported path.
    pub fn export_logs_json(&self) -> String {
        match ManageLogsUseCase::new(self.repo.as_ref(), self.fs.as_ref()).export_all() {
            Ok(path) => ok_json(json!({ "path": path })),
            Err(e) => err_json(e),
        }
    }

    /// Updates and validates global application settings.
    pub fn update_settings_json(&self, settings_json: String) -> String {
        let payload: SettingsPayload = match serde_json::from_str(&settings_json) {
            Ok(p) => p,
            Err(e) => return err_json(format!("设置格式无效: {e}")),
        };
        let settings = AppSettings {
            auto_start: payload.auto_start,
            auto_update: payload.auto_update,
            language: payload.language,
            dark_mode: payload.dark_mode,
            log_save_day: payload.log_save_day,
            log_save_size: payload.log_save_size,
            global_upload_speed_limit: payload.global_upload_speed_limit,
            global_download_speed_limit: payload.global_download_speed_limit,
        };
        match ManageSettingsUseCase::new(self.repo.as_ref()).update(settings) {
            Ok(saved) => ok_json(settings_to_json(&saved)),
            Err(e) => err_json(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SyncController, SyncControllerOptions};
    use milu_deer_infrastructure::fs::AppPaths;
    use serde_json::Value;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn new_with_paths_isolates_storage_and_in_memory_keystore() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!("milu_deer_ctrl_isolated_{stamp}"));
        let paths = AppPaths::from_root(&root);
        let ctrl = SyncController::new_with_paths(
            paths.clone(),
            SyncControllerOptions {
                disable_auto_sync: true,
                disable_status_server: true,
                disable_fuse: true,
                use_in_memory_keystore: true,
            },
        );

        let raw = ctrl.get_bootstrap_json();
        let parsed: Value = serde_json::from_str(&raw).expect("valid bootstrap json");
        assert_eq!(parsed["ok"], true);
        assert_eq!(parsed["data"]["accounts"].as_array().map(Vec::len), Some(0));
        assert_eq!(parsed["data"]["tasks"].as_array().map(Vec::len), Some(0));
        assert!(paths.sqlite_db.is_file());

        drop(ctrl);
        let _ = fs::remove_dir_all(&root);
    }
}
