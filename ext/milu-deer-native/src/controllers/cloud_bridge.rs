//! Bridges Linux FUSE3 / Windows CfApi on-demand hydration callbacks and file manager
//! context-menu actions (`Hydrate` / `Dehydrate` / `Pin` / `Unpin` / `SyncNow`) to
//! [`ManageCloudFileUseCase`] and [`SyncWorkerHandle`].

use milu_deer_application::use_cases::ManageCloudFileUseCase;
use milu_deer_domain::entities::{CloudVfsAction, SyncedEntryState};
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::{CloudActionHandler, SyncRepository};
use milu_deer_infrastructure::fs::StdLocalFileSystem;
use milu_deer_infrastructure::network::FnosNasGateway;
use milu_deer_infrastructure::repositories::SqliteSyncRepository;
use milu_deer_infrastructure::shell::PlatformFileStatusServer;
use milu_deer_infrastructure::vfs::{CloudHydrator, PlatformCloudVfsManager};
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};

use super::worker::SyncWorkerHandle;

pub(crate) struct SyncControllerCloudBridge {
    pub gateway: Arc<FnosNasGateway>,
    pub repo: Arc<SqliteSyncRepository>,
    pub fs: Arc<StdLocalFileSystem>,
    pub status_server: Arc<PlatformFileStatusServer>,
    pub sync_lock: Arc<Mutex<()>>,
    pub worker: Arc<SyncWorkerHandle>,
    pub vfs_manager: Mutex<Weak<PlatformCloudVfsManager>>,
}

impl SyncControllerCloudBridge {
    pub(crate) fn set_vfs_manager(&self, manager: &Arc<PlatformCloudVfsManager>) {
        if let Ok(mut guard) = self.vfs_manager.lock() {
            *guard = Arc::downgrade(manager);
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
        self.worker.wake_all();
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
            .ok_or_else(|| {
                DomainError::NotFound(format!("路径不属于已挂载的按需同步任务：{abs_path}"))
            })?;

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

    fn handle_sync_now(&self, abs_path: &str) -> Result<String, DomainError> {
        let task_id = self
            .status_server
            .find_task_id_for_path(abs_path)
            .ok_or_else(|| DomainError::NotFound(format!("路径不属于任何同步任务：{abs_path}")))?;
        self.worker.trigger_task_now(task_id);
        Ok(format!("已触发任务 #{task_id} 立即同步"))
    }
}
