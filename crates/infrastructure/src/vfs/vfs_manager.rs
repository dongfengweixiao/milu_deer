//! Manages FUSE3 virtual filesystem mounts for all active Linux on-demand sync
//! (`SyncMode::TwoWay && open_cloud == true`) tasks.

use crate::vfs::cloud_tree::{CloudHydrator, CloudVfsState};
use crate::vfs::fuse3_mount::{Fuse3MountSession, is_fuse_mounted};
use milu_deer_domain::entities::{SyncMode, SyncTask, normalize_sync_path};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

/// Read-only notice file placed in the underlying mountpoint directory before FUSE3 mounts.
///
/// While Milu Deer is running and FUSE3 is mounted, this file is hidden beneath the mountpoint.
/// When Milu Deer exits and unmounts FUSE3, this file becomes visible to reassure the user
/// that their files are safely preserved in `cloud_cache` and on the NAS.
pub const OFFLINE_MOUNT_NOTICE_FILE: &str = "请启动MiluDeer以访问按需同步文件.txt";

struct ActiveCloudMount {
    mount_point: String,
    state: Arc<CloudVfsState>,
    _session: Option<Fuse3MountSession>,
}

/// Coordinates per-task backing cache directories, FUSE3 mount lifecycles,
/// snapshot updates, and path-to-task resolution for Linux on-demand sync.
pub struct LinuxFuseVfsManager {
    cache_base_dir: PathBuf,
    hydrator: Arc<dyn CloudHydrator>,
    enable_kernel_mount: bool,
    mounts: Mutex<HashMap<u64, ActiveCloudMount>>,
}

impl LinuxFuseVfsManager {
    /// Creates a production VFS manager backed by `cache_base_dir` that mounts real
    /// FUSE3 filesystems on Linux when `enable_kernel_mount` is true.
    pub fn new(
        cache_base_dir: PathBuf,
        hydrator: Arc<dyn CloudHydrator>,
        enable_kernel_mount: bool,
    ) -> Self {
        Self {
            cache_base_dir,
            hydrator,
            enable_kernel_mount,
            mounts: Mutex::new(HashMap::new()),
        }
    }

    /// Returns the physical backing cache directory for `task_id`.
    pub fn cache_root_for_task(&self, task_id: u64) -> PathBuf {
        self.cache_base_dir.join(format!("task_{task_id}"))
    }

    /// Returns the physical local directory that `RunSyncCycleUseCase` should scan and
    /// write to: the backing `cache_root` for active `TwoWay + open_cloud` tasks, or
    /// `task.pc_path` for regular full-sync tasks.
    pub fn effective_local_root(&self, task: &SyncTask) -> String {
        if is_on_demand_task(task) {
            self.cache_root_for_task(task.id)
                .to_string_lossy()
                .into_owned()
        } else {
            task.pc_path.clone()
        }
    }

    /// Synchronizes all active mounts against a complete task list (e.g. startup or account removal).
    pub fn sync_all_tasks(&self, tasks: &[SyncTask]) {
        let active_ids: BTreeSet<u64> = tasks
            .iter()
            .filter(|t| is_on_demand_task(t))
            .map(|t| t.id)
            .collect();

        // Unmount & restore tasks no longer active or no longer on-demand
        let stale_ids: Vec<u64> = self
            .mounts
            .lock()
            .map(|m| {
                m.keys()
                    .copied()
                    .filter(|id| !active_ids.contains(id))
                    .collect()
            })
            .unwrap_or_default();
        for id in stale_ids {
            self.deactivate_task(id, true);
        }

        for task in tasks {
            if is_on_demand_task(task) {
                self.sync_task(task);
            }
        }
    }

    /// Ensures `task` is mounted (if `TwoWay && open_cloud`) and its virtual metadata tree
    /// is up to date, or cleanly deactivates it (restoring cached files & removing offline notice)
    /// if it is no longer an on-demand task.
    pub fn sync_task(&self, task: &SyncTask) {
        if !is_on_demand_task(task) {
            self.deactivate_task(task.id, true);
            return;
        }

        let norm_mount = normalize_sync_path(&task.pc_path);
        let needs_remount = {
            let guard = self.mounts.lock().unwrap_or_else(|e| e.into_inner());
            match guard.get(&task.id) {
                Some(existing) if existing.mount_point == norm_mount => {
                    existing.state.refresh_from_task(task);
                    return;
                }
                Some(_) => true,
                None => false,
            }
        };

        if needs_remount {
            self.deactivate_task(task.id, true);
        }

        let cache_root = self.cache_root_for_task(task.id);
        if let Err(err) = fs::create_dir_all(&cache_root) {
            tracing::error!(
                task_id = task.id,
                cache_root = %cache_root.display(),
                error = %err,
                "Failed to create on-demand cloud cache directory"
            );
            return;
        }

        // Before mounting FUSE3 over an existing local directory:
        // 1. Move any pre-existing real user files into `cache_root` (skipping notice/temp files)
        //    so they remain visible through FUSE3 instead of being hidden underneath.
        // 2. Write a read-only offline notice file into the underlying mountpoint so that if
        //    Milu Deer later exits (or crashes) and FUSE3 unmounts, the user immediately sees
        //    where their data is safely stored rather than an alarming empty folder.
        let mount_path = Path::new(&task.pc_path);
        if !is_fuse_mounted(mount_path) {
            let _ = fs::create_dir_all(mount_path);
            migrate_existing_files_to_cache(mount_path, &cache_root);
            write_offline_notice_file(mount_path, &cache_root);
        }

        let state = Arc::new(CloudVfsState::new(
            task,
            cache_root,
            Arc::clone(&self.hydrator),
        ));

        let session = if self.enable_kernel_mount {
            match Fuse3MountSession::mount(Arc::clone(&state)) {
                Ok(s) => Some(s),
                Err(err) => {
                    tracing::error!(
                        task_id = task.id,
                        mount_point = %task.pc_path,
                        error = %err,
                        "Failed to mount FUSE3 on-demand sync folder"
                    );
                    None
                }
            }
        } else {
            None
        };

        let mut guard = self.mounts.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(
            task.id,
            ActiveCloudMount {
                mount_point: norm_mount,
                state,
                _session: session,
            },
        );
    }

    /// Cleanly unmounts the FUSE3 filesystem for `task_id` without removing the offline notice
    /// file (used on process shutdown so the notice file appears when Milu Deer is closed).
    pub fn unmount_task(&self, task_id: u64) {
        let removed = {
            let mut guard = self.mounts.lock().unwrap_or_else(|e| e.into_inner());
            guard.remove(&task_id)
        };
        drop(removed);
    }

    /// Permanently deactivates on-demand mode for `task_id` (e.g. `open_cloud` disabled,
    /// sync mode changed, path changed, or task deleted):
    /// 1. Unmounts FUSE3 cleanly.
    /// 2. Removes the offline notice file from the underlying mountpoint.
    /// 3. Optionally moves hydrated local files from `cache_root` back into `pc_path`.
    pub fn deactivate_task(&self, task_id: u64, restore_cached_files: bool) {
        let removed = {
            let mut guard = self.mounts.lock().unwrap_or_else(|e| e.into_inner());
            guard.remove(&task_id)
        };
        let Some(active) = removed else {
            return;
        };
        let mount_path = PathBuf::from(&active.mount_point);
        let cache_root = active.state.cache_root().to_path_buf();
        // Drop active mount FIRST so FUSE3 unmounts before touching the underlying directory!
        drop(active);

        remove_offline_notice_file(&mount_path);
        if restore_cached_files && !is_fuse_mounted(&mount_path) {
            restore_cache_files_to_mount_point(&cache_root, &mount_path);
        }
    }

    /// Drains user-initiated deletions of `CloudOnly` placeholders recorded via FUSE3.
    pub fn take_pending_cloud_deletions(&self, task_id: u64) -> BTreeSet<String> {
        self.mounts
            .lock()
            .ok()
            .and_then(|g| g.get(&task_id).map(|m| m.state.take_pending_deletions()))
            .unwrap_or_default()
    }

    /// Restores drained deletions if a sync cycle errored before propagating them.
    pub fn restore_pending_cloud_deletions(&self, task_id: u64, paths: BTreeSet<String>) {
        if let Ok(g) = self.mounts.lock() {
            if let Some(m) = g.get(&task_id) {
                m.state.restore_pending_deletions(paths);
            }
        }
    }

    /// Returns the `CloudVfsState` handle for `task_id` (useful for tests and diagnostics).
    pub fn get_state(&self, task_id: u64) -> Option<Arc<CloudVfsState>> {
        self.mounts
            .lock()
            .ok()
            .and_then(|g| g.get(&task_id).map(|m| Arc::clone(&m.state)))
    }

    /// Resolves a user-visible path inside a mounted on-demand task into
    /// `(task_id, rel_path, cache_root)` for context-menu actions (`Hydrate`/`Dehydrate`/`Pin`/`Unpin`).
    pub fn resolve_abs_path(&self, abs_path: &str) -> Option<(u64, String, PathBuf)> {
        let norm = normalize_sync_path(abs_path);
        let guard = self.mounts.lock().ok()?;
        let mut best: Option<(u64, String, PathBuf, usize)> = None;

        for (&task_id, active) in guard.iter() {
            if norm == active.mount_point {
                return Some((task_id, String::new(), active.state.cache_root().to_path_buf()));
            }
            let prefix = format!("{}/", active.mount_point);
            if let Some(rest) = norm.strip_prefix(&prefix) {
                let root_len = active.mount_point.len();
                if best.as_ref().is_none_or(|b| root_len > b.3) {
                    best = Some((
                        task_id,
                        rest.to_owned(),
                        active.state.cache_root().to_path_buf(),
                        root_len,
                    ));
                }
            }
        }

        best.map(|(id, rel, cache, _)| (id, rel, cache))
    }
}

impl Drop for LinuxFuseVfsManager {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.mounts.lock() {
            guard.clear();
        }
    }
}

fn is_on_demand_task(task: &SyncTask) -> bool {
    task.mode == SyncMode::TwoWay && task.open_cloud
}

/// Moves any pre-existing non-temp, non-notice entries from `mount_point` into `cache_root`
/// before mounting FUSE3 so existing local files are never hidden underneath the mountpoint.
fn migrate_existing_files_to_cache(mount_point: &Path, cache_root: &Path) {
    let Ok(read_dir) = fs::read_dir(mount_point) else {
        return;
    };
    for entry in read_dir.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == ".fnsync_temp_dir"
            || name_str == ".sync_temp_dir"
            || name_str == OFFLINE_MOUNT_NOTICE_FILE
        {
            continue;
        }
        let src = entry.path();
        let dst = cache_root.join(&name);
        if dst.exists() {
            continue;
        }
        if let Err(err) = move_path_cross_fs(&src, &dst) {
            tracing::warn!(
                src = %src.display(),
                dst = %dst.display(),
                error = %err,
                "Could not move pre-existing file into on-demand cache before FUSE3 mount"
            );
        }
    }
}

/// Writes (or refreshes) the read-only offline notice file in the underlying mountpoint directory.
fn write_offline_notice_file(mount_point: &Path, cache_root: &Path) {
    let notice_path = mount_point.join(OFFLINE_MOUNT_NOTICE_FILE);
    #[cfg(unix)]
    if notice_path.exists() {
        let _ = fs::set_permissions(&notice_path, fs::Permissions::from_mode(0o644));
    }

    let content = format!(
        "【Milu Deer 按需同步目录提示】\n\
         \n\
         此目录已开启“按需同步（FUSE3 虚拟文件系统）”。\n\
         当前 Milu Deer 未运行，虚拟文件系统已安全卸载，您的文件并未丢失：\n\
         \n\
         - 远端文件：安全保存在您的飞牛 NAS 中\n\
         - 本地已下载 / 新增文件缓存路径：\n\
           {}\n\
         \n\
         重新启动 Milu Deer 后，所有云端占位符与本地已下载文件将立即恢复显示。\n\
         （请勿手动删除此提示文件；Milu Deer 运行并挂载目录时它会自动隐藏。）\n",
        cache_root.display()
    );

    if let Err(err) = fs::write(&notice_path, content) {
        tracing::warn!(
            path = %notice_path.display(),
            error = %err,
            "Failed to write offline FUSE3 mount notice file"
        );
        return;
    }

    #[cfg(unix)]
    {
        let _ = fs::set_permissions(&notice_path, fs::Permissions::from_mode(0o444));
    }
}

/// Removes the offline notice file when a task leaves on-demand mode or is deleted.
fn remove_offline_notice_file(mount_point: &Path) {
    let notice_path = mount_point.join(OFFLINE_MOUNT_NOTICE_FILE);
    if !notice_path.exists() {
        return;
    }
    #[cfg(unix)]
    {
        let _ = fs::set_permissions(&notice_path, fs::Permissions::from_mode(0o644));
    }
    let _ = fs::remove_file(&notice_path);
}

/// Restores locally cached/hydrated files from `cache_root` back into `mount_point`
/// when the user disables `open_cloud` or deletes an on-demand sync task.
fn restore_cache_files_to_mount_point(cache_root: &Path, mount_point: &Path) {
    let Ok(read_dir) = fs::read_dir(cache_root) else {
        return;
    };
    let _ = fs::create_dir_all(mount_point);
    for entry in read_dir.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == ".fnsync_temp_dir"
            || name_str == ".sync_temp_dir"
            || name_str == OFFLINE_MOUNT_NOTICE_FILE
        {
            continue;
        }
        let src = entry.path();
        let dst = mount_point.join(&name);
        if dst.exists() {
            continue;
        }
        if let Err(err) = move_path_cross_fs(&src, &dst) {
            tracing::warn!(
                src = %src.display(),
                dst = %dst.display(),
                error = %err,
                "Failed to restore cached file back to local folder after disabling on-demand sync"
            );
        }
    }
}

/// Moves a file or directory across potentially different filesystems (falls back to
/// recursive copy + remove when `fs::rename` fails with `CrossesDevices` / `EXDEV`).
fn move_path_cross_fs(src: &Path, dst: &Path) -> std::io::Result<()> {
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::CrossesDevices => {
            copy_recursive(src, dst)?;
            if src.is_dir() {
                fs::remove_dir_all(src)
            } else {
                fs::remove_file(src)
            }
        }
        Err(err) => Err(err),
    }
}

fn copy_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    if src.is_dir() {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &dst.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dst)?;
        Ok(())
    }
}
