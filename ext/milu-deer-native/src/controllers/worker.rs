//! Non-blocking background synchronization worker with targeted immediate triggers.

use milu_deer_application::use_cases::RunSyncCycleUseCase;
use milu_deer_domain::entities::{SyncMode, TaskStatus};
use milu_deer_domain::ports::SyncRepository;
use milu_deer_infrastructure::fs::StdLocalFileSystem;
use milu_deer_infrastructure::network::FnosNasGateway;
use milu_deer_infrastructure::repositories::SqliteSyncRepository;
use milu_deer_infrastructure::shell::PlatformFileStatusServer;
use milu_deer_infrastructure::vfs::PlatformCloudVfsManager;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const AUTO_SYNC_POLL_INTERVAL_MS: u64 = 3_000;
const AUTO_SYNC_ERROR_BACKOFF_SECS: u64 = 15;

#[derive(Default)]
struct WakeState {
    generation: u64,
    priority_tasks: VecDeque<u64>,
}

/// Thread-safe handle for signaling and stopping the background synchronization worker.
pub(crate) struct SyncWorkerHandle {
    stop: Arc<AtomicBool>,
    wake: Arc<(Mutex<WakeState>, Condvar)>,
}

impl SyncWorkerHandle {
    pub(crate) fn new() -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(false)),
            wake: Arc::new((Mutex::new(WakeState::default()), Condvar::new())),
        }
    }

    /// Wakes the background worker and clears error backoff across all tasks.
    pub(crate) fn wake_all(&self) {
        let (lock, cvar) = &*self.wake;
        if let Ok(mut state) = lock.lock() {
            state.generation = state.generation.wrapping_add(1);
            cvar.notify_all();
        }
    }

    /// Schedules `task_id` to run immediately on the background worker.
    pub(crate) fn trigger_task_now(&self, task_id: u64) {
        let (lock, cvar) = &*self.wake;
        if let Ok(mut state) = lock.lock() {
            if !state.priority_tasks.contains(&task_id) {
                state.priority_tasks.push_back(task_id);
            }
            state.generation = state.generation.wrapping_add(1);
            cvar.notify_all();
        }
    }

    /// Requests the background worker thread to exit cleanly.
    pub(crate) fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.wake_all();
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spawn(
        self: &Arc<Self>,
        gateway: Arc<FnosNasGateway>,
        repo: Arc<SqliteSyncRepository>,
        fs: Arc<StdLocalFileSystem>,
        status_server: Arc<PlatformFileStatusServer>,
        vfs_manager: Arc<PlatformCloudVfsManager>,
        sync_lock: Arc<Mutex<()>>,
        on_cycle_changed: Arc<dyn Fn(bool) + Send + Sync>,
    ) {
        let stop = Arc::clone(&self.stop);
        let wake = Arc::clone(&self.wake);

        let _ = std::thread::Builder::new()
            .name("milu-sync-worker".into())
            .spawn(move || {
                // Brief startup settle delay so initial UI render completes instantaneously.
                std::thread::sleep(Duration::from_millis(500));

                let mut error_backoff: HashMap<u64, Instant> = HashMap::new();
                let mut last_seen_gen: u64 = 0;

                while !stop.load(Ordering::SeqCst) {
                    let (forced_wakeup, priority_ids) = {
                        let (lock, _) = &*wake;
                        if let Ok(mut state) = lock.lock() {
                            let forced = state.generation != last_seen_gen;
                            if forced {
                                last_seen_gen = state.generation;
                            }
                            let mut ids = Vec::new();
                            while let Some(id) = state.priority_tasks.pop_front() {
                                ids.push(id);
                            }
                            (forced, ids)
                        } else {
                            (false, Vec::new())
                        }
                    };

                    if forced_wakeup {
                        error_backoff.clear();
                    }

                    // Run explicitly triggered tasks first, even if paused tasks are skipped in auto loop.
                    for task_id in &priority_ids {
                        if stop.load(Ordering::SeqCst) {
                            break;
                        }
                        error_backoff.remove(task_id);
                        run_single_task(
                            *task_id,
                            true,
                            &gateway,
                            &repo,
                            &fs,
                            &status_server,
                            &vfs_manager,
                            &sync_lock,
                            &mut error_backoff,
                            &on_cycle_changed,
                        );
                    }

                    if let Ok(tasks) = repo.list_tasks() {
                        for task in tasks {
                            if stop.load(Ordering::SeqCst) {
                                break;
                            }
                            if priority_ids.contains(&task.id) {
                                continue;
                            }
                            if task.status == TaskStatus::Paused {
                                continue;
                            }
                            if let Some(until) = error_backoff.get(&task.id) {
                                if Instant::now() < *until {
                                    continue;
                                }
                            }
                            run_single_task(
                                task.id,
                                false,
                                &gateway,
                                &repo,
                                &fs,
                                &status_server,
                                &vfs_manager,
                                &sync_lock,
                                &mut error_backoff,
                                &on_cycle_changed,
                            );
                        }
                    }

                    if stop.load(Ordering::SeqCst) {
                        break;
                    }

                    let (lock, cvar) = &*wake;
                    if let Ok(guard) = lock.lock() {
                        if guard.generation == last_seen_gen && guard.priority_tasks.is_empty() {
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

#[allow(clippy::too_many_arguments)]
fn run_single_task(
    task_id: u64,
    allow_paused: bool,
    gateway: &Arc<FnosNasGateway>,
    repo: &Arc<SqliteSyncRepository>,
    fs: &Arc<StdLocalFileSystem>,
    status_server: &Arc<PlatformFileStatusServer>,
    vfs_manager: &Arc<PlatformCloudVfsManager>,
    sync_lock: &Arc<Mutex<()>>,
    error_backoff: &mut HashMap<u64, Instant>,
    on_cycle_changed: &Arc<dyn Fn(bool) + Send + Sync>,
) {
    let Ok(_guard) = sync_lock.lock() else {
        return;
    };
    let Some(current_task) = repo
        .get_task(task_id)
        .ok()
        .flatten()
        .filter(|t| allow_paused || t.status != TaskStatus::Paused)
    else {
        return;
    };

    let is_cloud = current_task.mode == SyncMode::TwoWay && current_task.open_cloud;
    let effective_root = vfs_manager.effective_local_root(&current_task);
    let pending_deletions = if is_cloud {
        vfs_manager.take_pending_cloud_deletions(current_task.id)
    } else {
        Default::default()
    };

    let mut use_case = RunSyncCycleUseCase::new(gateway.as_ref(), repo.as_ref(), fs.as_ref())
        .with_status_publisher(status_server.as_ref());
    if is_cloud {
        use_case = use_case
            .with_local_root_override(&effective_root)
            .with_pending_cloud_deletions(&pending_deletions);
    }

    match use_case.execute(current_task.id) {
        Ok(report) if report.error_count == 0 => {
            error_backoff.remove(&task_id);
            if is_cloud || cfg!(windows) {
                if let Ok(Some(refreshed)) = repo.get_task(task_id) {
                    vfs_manager.sync_task(&refreshed);
                }
            }
            let had_file_changes = report.uploaded_count > 0
                || report.downloaded_count > 0
                || report.deleted_local_count > 0
                || report.deleted_remote_count > 0;
            if had_file_changes {
                tracing::info!(
                    task_id = task_id,
                    uploaded = report.uploaded_count,
                    downloaded = report.downloaded_count,
                    deleted_local = report.deleted_local_count,
                    deleted_remote = report.deleted_remote_count,
                    "Background sync cycle completed with changes"
                );
            }
            on_cycle_changed(had_file_changes);
        }
        Ok(report) => {
            if is_cloud || cfg!(windows) {
                if let Ok(Some(refreshed)) = repo.get_task(task_id) {
                    vfs_manager.sync_task(&refreshed);
                }
            }
            tracing::warn!(
                task_id = task_id,
                errors = report.error_count,
                summary = %report.summary,
                "Background sync cycle finished with errors; entering backoff"
            );
            error_backoff.insert(
                task_id,
                Instant::now() + Duration::from_secs(AUTO_SYNC_ERROR_BACKOFF_SECS),
            );
            on_cycle_changed(true);
        }
        Err(err) => {
            if is_cloud {
                vfs_manager.restore_pending_cloud_deletions(current_task.id, pending_deletions);
            }
            tracing::error!(
                task_id = task_id,
                error = %err,
                "Background sync cycle failed; entering backoff"
            );
            error_backoff.insert(
                task_id,
                Instant::now() + Duration::from_secs(AUTO_SYNC_ERROR_BACKOFF_SECS),
            );
            on_cycle_changed(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SyncWorkerHandle;

    #[test]
    fn trigger_task_now_deduplicates_priority_queue_and_bumps_generation() {
        let handle = SyncWorkerHandle::new();
        handle.trigger_task_now(42);
        handle.trigger_task_now(42);
        handle.trigger_task_now(7);

        let (lock, _) = &*handle.wake;
        let state = lock.lock().unwrap();
        assert_eq!(state.generation, 3);
        assert_eq!(state.priority_tasks.len(), 2);
        assert_eq!(state.priority_tasks[0], 42);
        assert_eq!(state.priority_tasks[1], 7);
    }
}
