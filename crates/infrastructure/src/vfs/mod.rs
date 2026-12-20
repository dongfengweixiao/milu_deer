pub mod cloud_tree;
pub mod fuse3_mount;
pub mod process_filter;
pub mod vfs_manager;
pub mod windows_cfapi;

pub use cloud_tree::{CloudHydrator, CloudVfsState, VfsAttr, VfsDirEntry};
pub use fuse3_mount::{
    Fuse3MountSession, force_unmount_mountpoint, is_fuse3_compiled, is_fuse_mounted,
};
pub use process_filter::{is_background_indexer_or_thumbnailer, should_block_hydration_for_pid};
pub use vfs_manager::{LinuxFuseVfsManager, OFFLINE_MOUNT_NOTICE_FILE};
pub use windows_cfapi::{
    CUSTOM_STATE_CONFLICT, CUSTOM_STATE_DEFINITIONS, CUSTOM_STATE_ERROR, CUSTOM_STATE_IGNORED,
    CUSTOM_STATE_PAUSED, CUSTOM_STATE_PENDING, CUSTOM_STATE_SYNCING, SYNC_ROOT_PROVIDER_NAME,
    WindowsCfApiManager, current_windows_user_key, custom_state_id_for_indicator,
    decode_placeholder_identity, encode_placeholder_identity, format_sync_root_id,
    set_path_in_sync_state, unix_secs_to_win_filetime,
};

use milu_deer_domain::entities::SyncTask;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

/// Cross-platform cloud VFS & sync root manager facade.
///
/// - **Linux**: delegates to [`LinuxFuseVfsManager`] (FUSE3 overlay mount + backing cache).
/// - **Windows**: delegates to [`WindowsCfApiManager`] (in-place Cloud Files API Sync Root).
/// - **Other OSes**: operates in-place on `task.pc_path` without OS kernel VFS hooks.
pub struct PlatformCloudVfsManager {
    #[cfg(target_os = "linux")]
    inner: LinuxFuseVfsManager,
    #[cfg(windows)]
    inner: WindowsCfApiManager,
}

impl PlatformCloudVfsManager {
    pub fn new(
        cache_base_dir: PathBuf,
        hydrator: Arc<dyn CloudHydrator>,
        enable_os_integration: bool,
    ) -> Self {
        #[cfg(target_os = "linux")]
        {
            Self {
                inner: LinuxFuseVfsManager::new(cache_base_dir, hydrator, enable_os_integration),
            }
        }
        #[cfg(windows)]
        {
            Self {
                inner: WindowsCfApiManager::new(cache_base_dir, hydrator, enable_os_integration),
            }
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            let _ = (cache_base_dir, hydrator, enable_os_integration);
            Self {}
        }
    }

    pub fn effective_local_root(&self, task: &SyncTask) -> String {
        #[cfg(any(target_os = "linux", windows))]
        {
            self.inner.effective_local_root(task)
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            task.pc_path.clone()
        }
    }

    pub fn sync_all_tasks(&self, tasks: &[SyncTask]) {
        #[cfg(any(target_os = "linux", windows))]
        {
            self.inner.sync_all_tasks(tasks);
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            let _ = tasks;
        }
    }

    pub fn sync_task(&self, task: &SyncTask) {
        #[cfg(any(target_os = "linux", windows))]
        {
            self.inner.sync_task(task);
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            let _ = task;
        }
    }

    pub fn deactivate_task(&self, task_id: u64, cleanup_os_state: bool) {
        #[cfg(any(target_os = "linux", windows))]
        {
            self.inner.deactivate_task(task_id, cleanup_os_state);
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            let _ = (task_id, cleanup_os_state);
        }
    }

    pub fn take_pending_cloud_deletions(&self, task_id: u64) -> BTreeSet<String> {
        #[cfg(any(target_os = "linux", windows))]
        {
            self.inner.take_pending_cloud_deletions(task_id)
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            let _ = task_id;
            BTreeSet::new()
        }
    }

    pub fn restore_pending_cloud_deletions(&self, task_id: u64, paths: BTreeSet<String>) {
        #[cfg(any(target_os = "linux", windows))]
        {
            self.inner.restore_pending_cloud_deletions(task_id, paths);
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            let _ = (task_id, paths);
        }
    }

    pub fn resolve_abs_path(&self, abs_path: &str) -> Option<(u64, String, PathBuf)> {
        #[cfg(any(target_os = "linux", windows))]
        {
            self.inner.resolve_abs_path(abs_path)
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            let _ = abs_path;
            None
        }
    }
}
