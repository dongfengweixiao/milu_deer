//! Thin async NSH interface adapter & composition root bridging Milu Deer use cases to TSX.
//!
//! Contains NO core business rules; delegates every operation to `milu-deer-application`
//! and runs blocking I/O off the NSH engine thread via `blocking(...)`.

use milu_deer_application::dto::{
    CreateTaskInput, UpdateTaskInput, compute_dashboard_summary,
};
use milu_deer_application::use_cases::{
    BrowseRemoteDirsUseCase, ConnectNasUseCase, CreateRemoteDirUseCase, CreateTaskUseCase,
    DeleteNasAccountUseCase, DiscoverLanDevicesUseCase, GetBootstrapUseCase, ManageLogsUseCase,
    ManageSettingsUseCase, MutateTaskStateUseCase, ProbeNasServerUseCase, UpdateTaskUseCase,
};
use milu_deer_domain::entities::{AppSettings, LogQueryFilter};
use milu_deer_domain::ports::{FileStatusPublisher, LocalFileSystem, SyncRepository};
use milu_deer_infrastructure::create_shared_io_runtime;
use milu_deer_infrastructure::crypto::{
    InMemoryMasterKeyStore, KeyringMasterKeyStore, MasterKeyStore,
};
use milu_deer_infrastructure::fs::{AppPaths, StdLocalFileSystem, load_env_prefill};
use milu_deer_infrastructure::logging::init_logging_in_dir;
use milu_deer_infrastructure::network::FnosNasGateway;
use milu_deer_infrastructure::repositories::SqliteSyncRepository;
use milu_deer_infrastructure::shell::{
    PlatformFileStatusServer, SparsePackageOutcome, detect_package_identity,
    ensure_sparse_package_registered,
};
use milu_deer_infrastructure::vfs::{CloudHydrator, PlatformCloudVfsManager};
use nsh_core::file_dialog::OpenDialog;
use nsh_core::prelude::*;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use tokio::sync::broadcast;

use super::cloud_bridge::SyncControllerCloudBridge;
use super::dto::{
    AppSettingsDto, BootstrapDto, CreateTaskPayloadDto, DashboardSummaryDto, DiscoveredDeviceDto,
    LocalDirItemDto, LogQueryPayloadDto, NasAccountDto, NasServerProbeDto, RemoteDirEntryDto,
    StatePushDto, SyncLogEntryDto, SyncTaskDto, SyncTriggerResultDto, UpdateTaskPayloadDto,
};
use super::worker::SyncWorkerHandle;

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

/// Lazily initialized heavy runtime services (SQLite, network gateway, FUSE, worker).
pub(crate) struct SyncRuntime {
    pub gateway: Arc<FnosNasGateway>,
    pub repo: Arc<SqliteSyncRepository>,
    pub fs: Arc<StdLocalFileSystem>,
    pub status_server: Arc<PlatformFileStatusServer>,
    pub vfs_manager: Arc<PlatformCloudVfsManager>,
    pub worker: Arc<SyncWorkerHandle>,
}

fn build_state_push(
    repo: &SqliteSyncRepository,
    revision: &AtomicU64,
    logs_changed: bool,
) -> Option<StatePushDto> {
    let accounts = repo.list_accounts().ok()?;
    let tasks = repo.list_tasks().ok()?;
    let summary = compute_dashboard_summary(&accounts, &tasks);
    let rev = revision.fetch_add(1, Ordering::SeqCst) + 1;
    Some(StatePushDto {
        revision: rev,
        accounts: accounts.iter().map(NasAccountDto::from).collect(),
        tasks: tasks.iter().map(SyncTaskDto::from).collect(),
        summary: DashboardSummaryDto::from(&summary),
        logs_changed,
    })
}

impl SyncRuntime {
    fn initialize(
        paths: &AppPaths,
        options: &SyncControllerOptions,
        push_tx: broadcast::Sender<StatePushDto>,
        revision: Arc<AtomicU64>,
    ) -> Self {
        init_logging_in_dir(&paths.logs_dir);

        let shared_rt = create_shared_io_runtime().ok();
        let gateway = Arc::new(match &shared_rt {
            Some(rt) => FnosNasGateway::with_runtime(Arc::clone(rt)),
            None => FnosNasGateway::new(),
        });

        let key_store: Arc<dyn MasterKeyStore> = if options.use_in_memory_keystore {
            Arc::new(InMemoryMasterKeyStore::new())
        } else {
            Arc::new(KeyringMasterKeyStore::new(Some(
                paths.fallback_master_key.clone(),
            )))
        };

        let repo_res = match &shared_rt {
            Some(rt) => SqliteSyncRepository::open_with_paths_and_runtime(
                paths,
                key_store,
                Arc::clone(rt),
            ),
            None => SqliteSyncRepository::open_with_paths(paths, key_store),
        };
        let repo = Arc::new(match repo_res {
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
        let worker = Arc::new(SyncWorkerHandle::new());

        let status_server = Arc::new(if options.disable_status_server {
            PlatformFileStatusServer::disabled()
        } else {
            if cfg!(windows) {
                let identity = detect_package_identity();
                tracing::info!(?identity, "Detected Windows package identity status");
                if let Ok(exe) = std::env::current_exe() {
                    if let Some(exe_dir) = exe.parent() {
                        let sparse_msix = exe_dir.join("milu_deer_sparse.msix");
                        match ensure_sparse_package_registered(&sparse_msix, exe_dir) {
                            Ok(SparsePackageOutcome::Registered) => {
                                tracing::info!(
                                    msix = %sparse_msix.display(),
                                    "Registered Windows Sparse Package for Explorer extensions"
                                );
                            }
                            Ok(SparsePackageOutcome::AlreadyPackaged { full_name }) => {
                                tracing::debug!(
                                    package = %full_name,
                                    "Running with Windows Package Identity"
                                );
                            }
                            Ok(
                                SparsePackageOutcome::PackageFileMissing
                                | SparsePackageOutcome::Unsupported,
                            ) => {}
                            Err(err) => {
                                tracing::warn!(
                                    error = %err,
                                    "Sparse Package registration failed; continuing in Tier 1 unpackaged CfApi mode"
                                );
                            }
                        }
                    }
                }
            }
            PlatformFileStatusServer::start_default()
        });

        let cloud_bridge = Arc::new(SyncControllerCloudBridge {
            gateway: Arc::clone(&gateway),
            repo: Arc::clone(&repo),
            fs: Arc::clone(&fs),
            status_server: Arc::clone(&status_server),
            sync_lock: Arc::clone(&sync_lock),
            worker: Arc::clone(&worker),
            vfs_manager: Mutex::new(Weak::new()),
        });
        let enable_os_vfs = (cfg!(target_os = "linux") || cfg!(windows)) && !options.disable_fuse;
        let vfs_manager = Arc::new(PlatformCloudVfsManager::new(
            paths.cloud_cache_dir.clone(),
            Arc::clone(&cloud_bridge) as Arc<dyn CloudHydrator>,
            enable_os_vfs,
        ));
        cloud_bridge.set_vfs_manager(&vfs_manager);
        status_server.set_cloud_action_handler(cloud_bridge);

        if let Ok(tasks) = repo.list_tasks() {
            status_server.sync_tasks_snapshot(&tasks);
            vfs_manager.sync_all_tasks(&tasks);
        }

        if !options.disable_auto_sync {
            let hook_repo = Arc::clone(&repo);
            let hook_tx = push_tx;
            let hook_rev = revision;
            let on_cycle_changed: Arc<dyn Fn(bool) + Send + Sync> =
                Arc::new(move |logs_changed| {
                    if hook_tx.receiver_count() == 0 {
                        return;
                    }
                    if let Some(push) = build_state_push(hook_repo.as_ref(), &hook_rev, logs_changed)
                    {
                        let _ = hook_tx.send(push);
                    }
                });
            worker.spawn(
                Arc::clone(&gateway),
                Arc::clone(&repo),
                Arc::clone(&fs),
                Arc::clone(&status_server),
                Arc::clone(&vfs_manager),
                Arc::clone(&sync_lock),
                on_cycle_changed,
            );
        }

        Self {
            gateway,
            repo,
            fs,
            status_server,
            vfs_manager,
            worker,
        }
    }
}

impl Drop for SyncRuntime {
    fn drop(&mut self) {
        self.worker.stop();
    }
}

/// Shared lazy holder cloned into off-thread `blocking(...)` tasks.
#[derive(Clone)]
struct LazyRuntime {
    paths: AppPaths,
    options: SyncControllerOptions,
    cell: Arc<OnceLock<Arc<SyncRuntime>>>,
    init_lock: Arc<Mutex<()>>,
    push_tx: broadcast::Sender<StatePushDto>,
    revision: Arc<AtomicU64>,
}

impl LazyRuntime {
    fn new(paths: AppPaths, options: SyncControllerOptions) -> Self {
        let (push_tx, _) = broadcast::channel(32);
        Self {
            paths,
            options,
            cell: Arc::new(OnceLock::new()),
            init_lock: Arc::new(Mutex::new(())),
            push_tx,
            revision: Arc::new(AtomicU64::new(0)),
        }
    }

    fn subscribe(&self) -> broadcast::Receiver<StatePushDto> {
        self.push_tx.subscribe()
    }

    fn publish_state(&self, rt: &SyncRuntime, logs_changed: bool) {
        if self.push_tx.receiver_count() == 0 {
            return;
        }
        if let Some(push) = build_state_push(rt.repo.as_ref(), &self.revision, logs_changed) {
            let _ = self.push_tx.send(push);
        }
    }

    fn get_or_init(&self) -> Arc<SyncRuntime> {
        if let Some(rt) = self.cell.get() {
            return Arc::clone(rt);
        }
        let _guard = self.init_lock.lock().ok();
        if let Some(rt) = self.cell.get() {
            return Arc::clone(rt);
        }
        let initialized = Arc::new(SyncRuntime::initialize(
            &self.paths,
            &self.options,
            self.push_tx.clone(),
            Arc::clone(&self.revision),
        ));
        let _ = self.cell.set(Arc::clone(&initialized));
        initialized
    }

    fn stop_if_initialized(&self) {
        if let Some(rt) = self.cell.get() {
            rt.worker.stop();
        }
    }
}

async fn run_blocking<T, F>(lazy: LazyRuntime, op: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&SyncRuntime, &LazyRuntime) -> Result<T, String> + Send + 'static,
{
    blocking(move || {
        let rt = lazy.get_or_init();
        op(rt.as_ref(), &lazy)
    })
    .await
    .map_err(|err| format!("后台任务执行异常: {err}"))?
}

/// Composition root controller exposed to TSX as `SyncController`.
///
/// Construction is lightweight and non-blocking; storage, network, FUSE, and background
/// sync services initialize lazily off the engine thread on first async call.
#[class]
pub struct SyncController {
    lazy: LazyRuntime,
}

impl Drop for SyncController {
    fn drop(&mut self) {
        self.lazy.stop_if_initialized();
    }
}

impl SyncController {
    /// Creates a controller explicitly bound to `paths` and `options` (for isolated tests).
    pub(crate) fn new_with_paths(paths: AppPaths, options: SyncControllerOptions) -> Self {
        Self {
            lazy: LazyRuntime::new(paths, options),
        }
    }

    fn clone_lazy(this: &Instance<Self>) -> LazyRuntime {
        this.with(|ctrl| ctrl.lazy.clone())
    }
}

#[class]
impl SyncController {
    /// Creates a lightweight sync controller handle; heavy services initialize lazily off-thread.
    pub fn new() -> Self {
        Self::new_with_paths(AppPaths::resolve_default(), SyncControllerOptions::from_env())
    }

    /// Subscribes to Rust-pushed incremental state updates (accounts, tasks, summary, and log-change flag).
    /// Returns a stop function that cancels the engine-thread push task when called or when its owner unmounts.
    pub async fn on_state_change(
        this: Instance<Self>,
        #[args(snapshot)] listener: Callback<StatePushDto>,
    ) -> Stop {
        let mut rx = this.with(|ctrl| ctrl.lazy.subscribe());
        let task = spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(snapshot) => listener.post(snapshot),
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
        Stop::new(move || {
            task.cancel();
        })
    }

    /// Loads saved accounts, tasks, recent logs, settings, summary, and optional `.env` prefill.
    pub async fn get_bootstrap(this: Instance<Self>) -> Result<BootstrapDto, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, |rt, _| {
            let snap = GetBootstrapUseCase::new(rt.repo.as_ref())
                .execute()
                .map_err(|e| e.to_string())?;
            Ok(BootstrapDto::from_snapshot(&snap, load_env_prefill()))
        })
        .await
    }

    /// Probes `/trimfn`, `/fn-sync/`, and `/sync/comm` on the target NAS.
    pub async fn probe_server(
        this: Instance<Self>,
        address: String,
        prefer_https: bool,
    ) -> Result<NasServerProbeDto, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, move |rt, _| {
            ProbeNasServerUseCase::new(rt.gateway.as_ref())
                .execute(&address, prefer_https)
                .map(NasServerProbeDto::from)
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Authenticates against fnOS via RSA+AES hybrid WebSocket login and saves the account.
    pub async fn connect_nas(
        this: Instance<Self>,
        address: String,
        username: String,
        password: String,
        prefer_https: bool,
    ) -> Result<NasAccountDto, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, move |rt, lazy| {
            let acc = ConnectNasUseCase::new(rt.gateway.as_ref(), rt.repo.as_ref())
                .execute(&address, &username, &password, prefer_https)
                .map_err(|e| e.to_string())?;
            if let Ok(tasks) = rt.repo.list_tasks() {
                rt.status_server.sync_tasks_snapshot(&tasks);
            }
            rt.worker.wake_all();
            lazy.publish_state(rt, false);
            Ok(NasAccountDto::from(&acc))
        })
        .await
    }

    /// Removes a saved NAS account and its associated sync tasks.
    pub async fn delete_account(this: Instance<Self>, account_id: u64) -> Result<u64, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, move |rt, lazy| {
            DeleteNasAccountUseCase::new(rt.repo.as_ref())
                .execute(account_id)
                .map_err(|e| e.to_string())?;
            if let Ok(tasks) = rt.repo.list_tasks() {
                rt.status_server.sync_tasks_snapshot(&tasks);
                rt.vfs_manager.sync_all_tasks(&tasks);
            }
            lazy.publish_state(rt, false);
            Ok(account_id)
        })
        .await
    }

    /// Scans the local LAN subnet for fnOS devices.
    pub async fn discover_lan_devices(
        this: Instance<Self>,
    ) -> Result<Vec<DiscoveredDeviceDto>, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, |rt, _| {
            DiscoverLanDevicesUseCase::new(rt.gateway.as_ref())
                .execute()
                .map(|list| list.into_iter().map(DiscoveredDeviceDto::from).collect())
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Lists remote NAS folders via `file.lsDir`, `file.ls`, or `file.team.lsDir`.
    pub async fn list_remote_dirs(
        this: Instance<Self>,
        account_id: u64,
        path: String,
        is_team: bool,
    ) -> Result<Vec<RemoteDirEntryDto>, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, move |rt, _| {
            let opt = if path.trim().is_empty() {
                None
            } else {
                Some(path.as_str())
            };
            BrowseRemoteDirsUseCase::new(rt.gateway.as_ref(), rt.repo.as_ref())
                .execute(account_id, opt, is_team)
                .map(|entries| entries.iter().map(RemoteDirEntryDto::from).collect())
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Creates a new folder on the remote NAS via `file.mkdir`.
    pub async fn create_remote_dir(
        this: Instance<Self>,
        account_id: u64,
        path: String,
    ) -> Result<String, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, move |rt, _| {
            CreateRemoteDirUseCase::new(rt.gateway.as_ref(), rt.repo.as_ref())
                .execute(account_id, &path)
                .map_err(|e| e.to_string())?;
            Ok(path)
        })
        .await
    }

    /// Lists local PC directories (or common folders & drive roots when `path` is empty).
    pub async fn list_local_dirs(
        this: Instance<Self>,
        path: String,
    ) -> Result<Vec<LocalDirItemDto>, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, move |rt, _| {
            let opt = if path.trim().is_empty() {
                None
            } else {
                Some(path.as_str())
            };
            rt.fs
                .list_local_dirs(opt)
                .map(|items| items.into_iter().map(LocalDirItemDto::from).collect())
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Opens the OS native folder picker dialog without blocking the engine thread.
    pub async fn pick_local_folder(
        this: Instance<Self>,
        initial_path: String,
    ) -> Result<Option<String>, String> {
        let _ = this;
        let mut dialog = OpenDialog::folders().title("选择需要同步的本地文件夹");
        let trimmed = initial_path.trim();
        if !trimmed.is_empty() {
            let candidate = Path::new(trimmed);
            if candidate.is_dir() {
                dialog = dialog.directory(candidate.to_path_buf());
            } else if let Some(parent) = candidate.parent().filter(|p| p.is_dir()) {
                dialog = dialog.directory(parent.to_path_buf());
            }
        }
        match pick_paths(dialog).await {
            Ok(Some(paths)) => Ok(paths
                .into_iter()
                .next()
                .map(|p| p.to_string_lossy().into_owned())),
            Ok(None) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Creates a new sync task with full domain validation.
    pub async fn create_task(
        this: Instance<Self>,
        payload: CreateTaskPayloadDto,
    ) -> Result<SyncTaskDto, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, move |rt, lazy| {
            let input: CreateTaskInput = payload.into();
            let task = CreateTaskUseCase::new(rt.repo.as_ref(), rt.fs.as_ref())
                .with_status_publisher(rt.status_server.as_ref())
                .execute(input)
                .map_err(|e| e.to_string())?;
            rt.vfs_manager.sync_task(&task);
            rt.worker.wake_all();
            lazy.publish_state(rt, false);
            Ok(SyncTaskDto::from(&task))
        })
        .await
    }

    /// Updates an existing sync task and its filter rules.
    pub async fn update_task(
        this: Instance<Self>,
        payload: UpdateTaskPayloadDto,
    ) -> Result<SyncTaskDto, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, move |rt, lazy| {
            let input: UpdateTaskInput = payload.into();
            let task = UpdateTaskUseCase::new(rt.repo.as_ref(), rt.fs.as_ref())
                .with_status_publisher(rt.status_server.as_ref())
                .execute(input)
                .map_err(|e| e.to_string())?;
            rt.vfs_manager.sync_task(&task);
            rt.worker.wake_all();
            lazy.publish_state(rt, false);
            Ok(SyncTaskDto::from(&task))
        })
        .await
    }

    /// Pauses a sync task.
    pub async fn pause_task(this: Instance<Self>, task_id: u64) -> Result<SyncTaskDto, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, move |rt, lazy| {
            let task = MutateTaskStateUseCase::new(rt.repo.as_ref())
                .with_status_publisher(rt.status_server.as_ref())
                .pause(task_id)
                .map_err(|e| e.to_string())?;
            lazy.publish_state(rt, false);
            Ok(SyncTaskDto::from(&task))
        })
        .await
    }

    /// Resumes a paused sync task.
    pub async fn resume_task(this: Instance<Self>, task_id: u64) -> Result<SyncTaskDto, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, move |rt, lazy| {
            let task = MutateTaskStateUseCase::new(rt.repo.as_ref())
                .with_status_publisher(rt.status_server.as_ref())
                .resume(task_id)
                .map_err(|e| e.to_string())?;
            rt.worker.wake_all();
            lazy.publish_state(rt, false);
            Ok(SyncTaskDto::from(&task))
        })
        .await
    }

    /// Toggles on-demand cloud sync (`open_cloud`) for a task.
    pub async fn set_open_cloud(
        this: Instance<Self>,
        task_id: u64,
        open_cloud: bool,
    ) -> Result<SyncTaskDto, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, move |rt, lazy| {
            let task = MutateTaskStateUseCase::new(rt.repo.as_ref())
                .with_status_publisher(rt.status_server.as_ref())
                .set_open_cloud(task_id, open_cloud)
                .map_err(|e| e.to_string())?;
            rt.vfs_manager.sync_task(&task);
            rt.worker.wake_all();
            lazy.publish_state(rt, false);
            Ok(SyncTaskDto::from(&task))
        })
        .await
    }

    /// Deletes a sync task (without deleting synced local files).
    pub async fn delete_task(this: Instance<Self>, task_id: u64) -> Result<u64, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, move |rt, lazy| {
            MutateTaskStateUseCase::new(rt.repo.as_ref())
                .with_status_publisher(rt.status_server.as_ref())
                .delete(task_id)
                .map_err(|e| e.to_string())?;
            rt.vfs_manager.deactivate_task(task_id, true);
            lazy.publish_state(rt, false);
            Ok(task_id)
        })
        .await
    }

    /// Enqueues an immediate sync cycle for `task_id` on the background worker and returns immediately.
    pub async fn run_sync_now(
        this: Instance<Self>,
        task_id: u64,
    ) -> Result<SyncTriggerResultDto, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, move |rt, _| {
            let exists = rt
                .repo
                .get_task(task_id)
                .map_err(|e| e.to_string())?
                .is_some();
            if !exists {
                return Err(format!("同步任务 #{task_id} 不存在"));
            }
            rt.worker.trigger_task_now(task_id);
            Ok(SyncTriggerResultDto {
                task_id,
                queued: true,
            })
        })
        .await
    }

    /// Queries sync logs with optional task, status, time range, and filename search filters.
    pub async fn query_logs(
        this: Instance<Self>,
        filter: LogQueryPayloadDto,
    ) -> Result<Vec<SyncLogEntryDto>, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, move |rt, _| {
            let domain_filter: LogQueryFilter = filter.into();
            ManageLogsUseCase::new(rt.repo.as_ref(), rt.fs.as_ref())
                .query(&domain_filter)
                .map(|logs| logs.iter().map(SyncLogEntryDto::from).collect())
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Clears all persisted sync logs.
    pub async fn clear_logs(this: Instance<Self>) -> Result<bool, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, |rt, lazy| {
            ManageLogsUseCase::new(rt.repo.as_ref(), rt.fs.as_ref())
                .clear_all()
                .map_err(|e| e.to_string())?;
            lazy.publish_state(rt, true);
            Ok(true)
        })
        .await
    }

    /// Exports sync logs to a CSV file in Downloads and returns the exported path.
    pub async fn export_logs(this: Instance<Self>) -> Result<String, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, |rt, _| {
            ManageLogsUseCase::new(rt.repo.as_ref(), rt.fs.as_ref())
                .export_all()
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Updates and validates global application settings.
    pub async fn update_settings(
        this: Instance<Self>,
        settings: AppSettingsDto,
    ) -> Result<AppSettingsDto, String> {
        let lazy = Self::clone_lazy(&this);
        run_blocking(lazy, move |rt, _| {
            let domain_settings: AppSettings = settings.into();
            ManageSettingsUseCase::new(rt.repo.as_ref())
                .update(domain_settings)
                .map(|saved| AppSettingsDto::from(&saved))
                .map_err(|e| e.to_string())
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::{SyncController, SyncControllerOptions};
    use milu_deer_application::use_cases::GetBootstrapUseCase;
    use milu_deer_infrastructure::fs::AppPaths;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn lazy_runtime_isolates_storage_and_in_memory_keystore() {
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

        // Construction must stay completely lazy (no DB created on new()).
        assert!(!paths.sqlite_db.exists());

        let rt = ctrl.lazy.get_or_init();
        let snap = GetBootstrapUseCase::new(rt.repo.as_ref())
            .execute()
            .expect("bootstrap succeeds");
        assert!(snap.accounts.is_empty());
        assert!(snap.tasks.is_empty());
        assert!(paths.sqlite_db.is_file());

        drop(rt);
        drop(ctrl);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn publish_state_broadcasts_monotonic_revisions_only_when_subscribed() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!("milu_deer_ctrl_push_{stamp}"));
        let paths = AppPaths::from_root(&root);
        let ctrl = SyncController::new_with_paths(
            paths,
            SyncControllerOptions {
                disable_auto_sync: true,
                disable_status_server: true,
                disable_fuse: true,
                use_in_memory_keystore: true,
            },
        );
        let rt = ctrl.lazy.get_or_init();

        // Without subscribers, publish_state is a cheap no-op and does not advance revision.
        ctrl.lazy.publish_state(&rt, false);

        let mut rx = ctrl.lazy.subscribe();
        ctrl.lazy.publish_state(&rt, false);
        ctrl.lazy.publish_state(&rt, true);

        let first = rx.try_recv().expect("first push received");
        let second = rx.try_recv().expect("second push received");
        assert_eq!(first.revision, 1);
        assert!(!first.logs_changed);
        assert_eq!(second.revision, 2);
        assert!(second.logs_changed);

        drop(rx);
        drop(rt);
        drop(ctrl);
        let _ = fs::remove_dir_all(&root);
    }
}
