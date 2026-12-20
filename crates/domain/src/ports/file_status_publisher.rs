use crate::entities::{CloudVfsAction, SyncTask, SyncedEntryState};
use crate::errors::DomainError;

/// Port for handling user-triggered on-demand cloud actions from file manager context menus
/// (e.g. KDE Dolphin / GNOME Nautilus / Windows Explorer "下载文件 / 释放空间 / 始终存储本地 / 立即同步").
pub trait CloudActionHandler: Send + Sync {
    fn handle_cloud_action(
        &self,
        abs_path: &str,
        action: CloudVfsAction,
    ) -> Result<String, DomainError>;

    /// Triggers an immediate synchronization cycle for the task owning `abs_path`.
    fn handle_sync_now(&self, _abs_path: &str) -> Result<String, DomainError> {
        Err(DomainError::Validation(
            "当前环境暂不支持快捷立即同步".into(),
        ))
    }
}

/// Port for publishing live two-way synchronization states to external file
/// manager integrations (such as KDE Dolphin and GNOME Nautilus).
pub trait FileStatusPublisher: Send + Sync {
    /// Replaces all tracked tasks from a full snapshot (e.g. startup or account removal).
    fn sync_tasks_snapshot(&self, tasks: &[SyncTask]);

    /// Inserts or updates a task's status snapshot (non-two-way tasks are unregistered).
    fn upsert_task(&self, task: &SyncTask);

    /// Unregisters a deleted sync task.
    fn remove_task(&self, task_id: u64);

    /// Resets transient per-file markers at the start of a sync cycle.
    fn begin_sync_cycle(&self, task_id: u64);

    /// Marks an entry relative to the task root as actively transferring.
    fn mark_path_syncing(&self, task_id: u64, rel_path: &str);

    /// Marks an entry relative to the task root as successfully synchronized.
    fn mark_path_synced(&self, task_id: u64, rel_path: &str, entry: Option<SyncedEntryState>);

    /// Marks an entry relative to the task root as failed during synchronization.
    fn mark_path_error(&self, task_id: u64, rel_path: &str);

    /// Marks an entry relative to the task root as a conflicted copy.
    fn mark_path_conflict(&self, task_id: u64, rel_path: &str);
}

/// Default no-op publisher used in unit tests and environments without file manager integration.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopFileStatusPublisher;

impl FileStatusPublisher for NoopFileStatusPublisher {
    fn sync_tasks_snapshot(&self, _tasks: &[SyncTask]) {}
    fn upsert_task(&self, _task: &SyncTask) {}
    fn remove_task(&self, _task_id: u64) {}
    fn begin_sync_cycle(&self, _task_id: u64) {}
    fn mark_path_syncing(&self, _task_id: u64, _rel_path: &str) {}
    fn mark_path_synced(&self, _task_id: u64, _rel_path: &str, _entry: Option<SyncedEntryState>) {}
    fn mark_path_error(&self, _task_id: u64, _rel_path: &str) {}
    fn mark_path_conflict(&self, _task_id: u64, _rel_path: &str) {}
}
