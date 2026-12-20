pub mod dolphin_status_server;
pub mod windows_sparse_pkg;
pub mod windows_status_server;

pub use dolphin_status_server::{
    DolphinStatusServer, STATUS_PROTOCOL_VERSION, default_dolphin_status_socket_path,
};
pub use windows_sparse_pkg::{
    PackageIdentityStatus, SparsePackageOutcome, detect_package_identity,
    ensure_sparse_package_registered, path_to_file_uri,
};
pub use windows_status_server::{
    WindowsFileStatusServer, default_windows_status_pipe_name, process_windows_status_command,
};

/// Neutral alias for the shared Linux file manager status IPC server (Dolphin / Nautilus).
pub type LinuxFileStatusServer = DolphinStatusServer;

use milu_deer_domain::entities::{FileSyncIndicator, SyncTask, SyncedEntryState};
use milu_deer_domain::ports::{CloudActionHandler, FileStatusPublisher};
use std::sync::Arc;

/// Cross-platform file manager status publisher & IPC server facade.
///
/// - **Windows**: [`WindowsFileStatusServer`] (Named Pipe IPC + `CfSetInSyncState` + debounced `SHChangeNotify`).
/// - **Linux / Unix**: [`DolphinStatusServer`] (Unix domain socket IPC for Dolphin / Nautilus).
pub struct PlatformFileStatusServer {
    #[cfg(windows)]
    inner: WindowsFileStatusServer,
    #[cfg(not(windows))]
    inner: DolphinStatusServer,
}

impl PlatformFileStatusServer {
    pub fn disabled() -> Self {
        #[cfg(windows)]
        {
            Self {
                inner: WindowsFileStatusServer::disabled(),
            }
        }
        #[cfg(not(windows))]
        {
            Self {
                inner: DolphinStatusServer::disabled(),
            }
        }
    }

    pub fn start_default() -> Self {
        #[cfg(windows)]
        {
            Self {
                inner: WindowsFileStatusServer::start_default(),
            }
        }
        #[cfg(not(windows))]
        {
            Self {
                inner: DolphinStatusServer::start_default(),
            }
        }
    }

    pub fn set_cloud_action_handler(&self, handler: Arc<dyn CloudActionHandler>) {
        self.inner.set_cloud_action_handler(handler);
    }

    pub fn resolve_status(&self, abs_path: &str) -> FileSyncIndicator {
        self.inner.resolve_status(abs_path)
    }

    pub fn resolve_overlays(&self, abs_path: &str) -> Vec<FileSyncIndicator> {
        self.inner.resolve_overlays(abs_path)
    }

    pub fn find_task_id_for_path(&self, abs_path: &str) -> Option<u64> {
        self.inner.find_task_id_for_path(abs_path)
    }
}

impl FileStatusPublisher for PlatformFileStatusServer {
    fn sync_tasks_snapshot(&self, tasks: &[SyncTask]) {
        self.inner.sync_tasks_snapshot(tasks);
    }

    fn upsert_task(&self, task: &SyncTask) {
        self.inner.upsert_task(task);
    }

    fn remove_task(&self, task_id: u64) {
        self.inner.remove_task(task_id);
    }

    fn begin_sync_cycle(&self, task_id: u64) {
        self.inner.begin_sync_cycle(task_id);
    }

    fn mark_path_syncing(&self, task_id: u64, rel_path: &str) {
        self.inner.mark_path_syncing(task_id, rel_path);
    }

    fn mark_path_synced(&self, task_id: u64, rel_path: &str, entry: Option<SyncedEntryState>) {
        self.inner.mark_path_synced(task_id, rel_path, entry);
    }

    fn mark_path_error(&self, task_id: u64, rel_path: &str) {
        self.inner.mark_path_error(task_id, rel_path);
    }

    fn mark_path_conflict(&self, task_id: u64, rel_path: &str) {
        self.inner.mark_path_conflict(task_id, rel_path);
    }
}
