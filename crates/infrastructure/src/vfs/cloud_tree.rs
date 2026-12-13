//! Core FUSE3 virtual filesystem state & POSIX operation handlers for Linux On-Demand Sync.
//!
//! Separates the user-visible FUSE mountpoint (`task.pc_path`) from the physical local
//! backing cache (`cache_root`), exposing `CloudOnly` files as zero-block placeholders that
//! hydrate transparently on first read/write while keeping `Hydrated`/`Pinned` files fast
//! and locally backed.

use crate::vfs::process_filter::should_block_hydration_for_pid;
use milu_deer_domain::entities::{CloudState, SyncTask, SyncedEntryState};
use milu_deer_domain::errors::DomainError;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(unix)]
use std::os::unix::fs::{FileExt, MetadataExt};

/// Callback port invoked by [`CloudVfsState`] when a user opens a `CloudOnly` placeholder
/// or mutates a file through the FUSE3 mountpoint.
pub trait CloudHydrator: Send + Sync {
    /// Downloads a single `CloudOnly` entry from NAS into `cache_root/<rel_path>` and
    /// returns the refreshed `SyncedEntryState`.
    fn hydrate(
        &self,
        task_id: u64,
        rel_path: &str,
        cache_root: &Path,
    ) -> Result<SyncedEntryState, DomainError>;

    /// Notifies the background sync scheduler that a local file was created, modified,
    /// renamed, or deleted through the FUSE3 mountpoint.
    fn notify_local_change(&self, task_id: u64);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VfsAttr {
    pub is_dir: bool,
    pub mode: u32,
    pub size: u64,
    pub blocks: u64,
    pub mtime: i64,
    pub nlink: u32,
    pub uid: u32,
    pub gid: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VfsDirEntry {
    pub name: String,
    pub is_dir: bool,
}

struct OpenFileHandle {
    file: File,
    rel_path: String,
    dirty: bool,
}

/// Shared state backing a single mounted FUSE3 on-demand sync task.
pub struct CloudVfsState {
    task_id: u64,
    mount_point: PathBuf,
    cache_root: PathBuf,
    entries: RwLock<BTreeMap<String, SyncedEntryState>>,
    pending_deletions: Mutex<BTreeSet<String>>,
    hydrating_locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    open_handles: Mutex<HashMap<u64, OpenFileHandle>>,
    next_fh: AtomicU64,
    hydrator: Arc<dyn CloudHydrator>,
    uid: u32,
    gid: u32,
}

impl CloudVfsState {
    pub fn new(
        task: &SyncTask,
        cache_root: PathBuf,
        hydrator: Arc<dyn CloudHydrator>,
    ) -> Self {
        let mut entries = BTreeMap::new();
        for entry in &task.sync_snapshot {
            let rel = normalize_rel(&entry.rel_path);
            if !rel.is_empty() {
                entries.insert(rel, entry.clone());
            }
        }

        #[cfg(unix)]
        let (uid, gid) = std::fs::metadata("/proc/self")
            .map(|m| (m.uid(), m.gid()))
            .unwrap_or((1000, 1000));
        #[cfg(not(unix))]
        let (uid, gid) = (1000, 1000);

        Self {
            task_id: task.id,
            mount_point: PathBuf::from(&task.pc_path),
            cache_root,
            entries: RwLock::new(entries),
            pending_deletions: Mutex::new(BTreeSet::new()),
            hydrating_locks: Mutex::new(HashMap::new()),
            open_handles: Mutex::new(HashMap::new()),
            next_fh: AtomicU64::new(1),
            hydrator,
            uid,
            gid,
        }
    }

    pub fn task_id(&self) -> u64 {
        self.task_id
    }

    pub fn mount_point(&self) -> &Path {
        &self.mount_point
    }

    pub fn cache_root(&self) -> &Path {
        &self.cache_root
    }

    /// Replaces the virtual metadata tree from an updated `SyncTask` snapshot.
    pub fn refresh_from_task(&self, task: &SyncTask) {
        let mut next = BTreeMap::new();
        for entry in &task.sync_snapshot {
            let rel = normalize_rel(&entry.rel_path);
            if !rel.is_empty() {
                next.insert(rel, entry.clone());
            }
        }
        if let Ok(mut guard) = self.entries.write() {
            *guard = next;
        }
    }

    /// Drains all `CloudOnly` placeholder paths explicitly deleted by the user through FUSE3
    /// since the last sync cycle.
    pub fn take_pending_deletions(&self) -> BTreeSet<String> {
        self.pending_deletions
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default()
    }

    /// Restores pending deletions if a sync cycle failed before propagating them.
    pub fn restore_pending_deletions(&self, paths: BTreeSet<String>) {
        if paths.is_empty() {
            return;
        }
        if let Ok(mut guard) = self.pending_deletions.lock() {
            guard.extend(paths);
        }
    }

    fn cache_path(&self, rel: &str) -> PathBuf {
        if rel.is_empty() {
            self.cache_root.clone()
        } else {
            self.cache_root.join(rel)
        }
    }

    fn per_file_lock(&self, rel: &str) -> Arc<Mutex<()>> {
        let mut guard = self
            .hydrating_locks
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        Arc::clone(
            guard
                .entry(rel.to_owned())
                .or_insert_with(|| Arc::new(Mutex::new(()))),
        )
    }

    fn ensure_hydrated_locked(&self, rel: &str, caller_pid: u32) -> Result<(), i32> {
        let local_path = self.cache_path(rel);
        if local_path.is_file() {
            return Ok(());
        }

        let is_cloud_file = self
            .entries
            .read()
            .ok()
            .and_then(|g| g.get(rel).map(|e| !e.is_dir))
            .unwrap_or(false);
        if !is_cloud_file {
            return Err(errno_enoent());
        }

        if should_block_hydration_for_pid(caller_pid) {
            tracing::debug!(
                task_id = self.task_id,
                rel_path = rel,
                pid = caller_pid,
                "Blocked automatic hydration for background indexer/thumbnailer"
            );
            return Err(errno_eacces());
        }

        let lock = self.per_file_lock(rel);
        let _file_guard = lock.lock().unwrap_or_else(|e| e.into_inner());

        // Double-check after acquiring per-file single-flight lock
        if local_path.is_file() {
            return Ok(());
        }

        tracing::info!(
            task_id = self.task_id,
            rel_path = rel,
            pid = caller_pid,
            "Hydrating cloud placeholder on demand via FUSE3"
        );
        match self.hydrator.hydrate(self.task_id, rel, &self.cache_root) {
            Ok(updated) => {
                if let Ok(mut guard) = self.entries.write() {
                    guard.insert(rel.to_owned(), updated);
                }
                Ok(())
            }
            Err(err) => {
                tracing::warn!(
                    task_id = self.task_id,
                    rel_path = rel,
                    error = %err,
                    "On-demand FUSE3 hydration failed"
                );
                Err(errno_eio())
            }
        }
    }

    pub fn getattr(&self, raw_path: &str) -> Result<VfsAttr, i32> {
        let rel = normalize_rel(raw_path);
        if rel.is_empty() {
            let mtime = fs::metadata(&self.cache_root)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or_else(now_secs);
            return Ok(VfsAttr {
                is_dir: true,
                mode: 0o040_755,
                size: 4096,
                blocks: 8,
                mtime,
                nlink: 2,
                uid: self.uid,
                gid: self.gid,
            });
        }

        let local_path = self.cache_path(&rel);
        if let Ok(meta) = fs::symlink_metadata(&local_path) {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            if meta.is_dir() {
                return Ok(VfsAttr {
                    is_dir: true,
                    mode: 0o040_755,
                    size: 4096,
                    blocks: 8,
                    mtime,
                    nlink: 2,
                    uid: self.uid,
                    gid: self.gid,
                });
            }
            let size = meta.len();
            return Ok(VfsAttr {
                is_dir: false,
                mode: 0o100_644,
                size,
                blocks: size.div_ceil(512),
                mtime,
                nlink: 1,
                uid: self.uid,
                gid: self.gid,
            });
        }

        // Virtual cloud-only entry from metadata index (zero blocks on disk!)
        if let Ok(guard) = self.entries.read() {
            if let Some(entry) = guard.get(&rel) {
                if entry.is_dir {
                    return Ok(VfsAttr {
                        is_dir: true,
                        mode: 0o040_755,
                        size: 4096,
                        blocks: 0,
                        mtime: entry.remote_mtime.max(entry.local_mtime),
                        nlink: 2,
                        uid: self.uid,
                        gid: self.gid,
                    });
                }
                return Ok(VfsAttr {
                    is_dir: false,
                    mode: 0o100_644,
                    size: entry.remote_size,
                    blocks: 0,
                    mtime: entry.remote_mtime,
                    nlink: 1,
                    uid: self.uid,
                    gid: self.gid,
                });
            }
            // Implicit virtual parent directory if descendants exist in metadata index
            let prefix = format!("{rel}/");
            if guard
                .range(prefix.clone()..)
                .next()
                .is_some_and(|(k, _)| k.starts_with(&prefix))
            {
                return Ok(VfsAttr {
                    is_dir: true,
                    mode: 0o040_755,
                    size: 4096,
                    blocks: 0,
                    mtime: now_secs(),
                    nlink: 2,
                    uid: self.uid,
                    gid: self.gid,
                });
            }
        }

        Err(errno_enoent())
    }

    pub fn readdir(&self, raw_path: &str) -> Result<Vec<VfsDirEntry>, i32> {
        let rel = normalize_rel(raw_path);
        // Verify directory exists
        let attr = self.getattr(&rel)?;
        if !attr.is_dir {
            return Err(errno_enotdir());
        }

        let mut children: BTreeMap<String, bool> = BTreeMap::new();

        // 1. Direct children from virtual metadata index
        if let Ok(guard) = self.entries.read() {
            let prefix = if rel.is_empty() {
                String::new()
            } else {
                format!("{rel}/")
            };
            for (k, entry) in guard.range(prefix.clone()..) {
                if !prefix.is_empty() && !k.starts_with(&prefix) {
                    break;
                }
                let rest = &k[prefix.len()..];
                if rest.is_empty() {
                    continue;
                }
                if let Some((first_seg, _)) = rest.split_once('/') {
                    children.entry(first_seg.to_owned()).or_insert(true);
                } else {
                    children.insert(rest.to_owned(), entry.is_dir);
                }
            }
        }

        // 2. Direct children from physical cache_root (includes newly created local files)
        let local_dir = self.cache_path(&rel);
        if let Ok(read_dir) = fs::read_dir(&local_dir) {
            for item in read_dir.flatten() {
                let name = item.file_name().to_string_lossy().into_owned();
                if name == ".fnsync_temp_dir" || name == ".sync_temp_dir" {
                    continue;
                }
                let is_dir = item.file_type().map(|t| t.is_dir()).unwrap_or(false);
                children.insert(name, is_dir);
            }
        }

        Ok(children
            .into_iter()
            .map(|(name, is_dir)| VfsDirEntry { name, is_dir })
            .collect())
    }

    pub fn open(&self, raw_path: &str, flags: i32, caller_pid: u32) -> Result<u64, i32> {
        let rel = normalize_rel(raw_path);
        if rel.is_empty() {
            return Err(errno_eisdir());
        }

        let acc_mode = flags & o_accmode();
        let wants_write = acc_mode == o_wronly() || acc_mode == o_rdwr();
        let wants_trunc = (flags & o_trunc()) != 0;

        let local_path = self.cache_path(&rel);
        if !local_path.is_file() {
            if wants_write && wants_trunc {
                // Overwriting entire placeholder: create empty local file directly
                if let Some(parent) = local_path.parent() {
                    fs::create_dir_all(parent).map_err(|_| errno_eio())?;
                }
                File::create(&local_path).map_err(|_| errno_eio())?;
            } else {
                self.ensure_hydrated_locked(&rel, caller_pid)?;
            }
        }

        let mut opts = OpenOptions::new();
        opts.read(acc_mode == o_rdonly() || acc_mode == o_rdwr());
        opts.write(wants_write);
        if wants_trunc && wants_write {
            opts.truncate(true);
        }

        let file = opts.open(&local_path).map_err(io_to_errno)?;
        let fh = self.next_fh.fetch_add(1, Ordering::Relaxed);
        let mut handles = self
            .open_handles
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        handles.insert(
            fh,
            OpenFileHandle {
                file,
                rel_path: rel,
                dirty: wants_write && wants_trunc,
            },
        );
        Ok(fh)
    }

    pub fn create(&self, raw_path: &str, flags: i32) -> Result<u64, i32> {
        let rel = normalize_rel(raw_path);
        if rel.is_empty() {
            return Err(errno_eisdir());
        }
        let local_path = self.cache_path(&rel);
        if let Some(parent) = local_path.parent() {
            fs::create_dir_all(parent).map_err(io_to_errno)?;
        }

        let acc_mode = flags & o_accmode();
        let mut opts = OpenOptions::new();
        opts.create(true)
            .read(acc_mode == o_rdonly() || acc_mode == o_rdwr())
            .write(true)
            .truncate((flags & o_trunc()) != 0);

        let file = opts.open(&local_path).map_err(io_to_errno)?;
        if let Ok(mut pending) = self.pending_deletions.lock() {
            pending.remove(&rel);
        }

        let fh = self.next_fh.fetch_add(1, Ordering::Relaxed);
        let mut handles = self
            .open_handles
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        handles.insert(
            fh,
            OpenFileHandle {
                file,
                rel_path: rel,
                dirty: true,
            },
        );
        Ok(fh)
    }

    pub fn read(&self, fh: u64, offset: u64, buf: &mut [u8]) -> Result<usize, i32> {
        let handles = self
            .open_handles
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let Some(handle) = handles.get(&fh) else {
            return Err(errno_ebadf());
        };
        #[cfg(unix)]
        {
            handle.file.read_at(buf, offset).map_err(io_to_errno)
        }
        #[cfg(not(unix))]
        {
            let _ = (handle, offset, buf);
            Err(errno_enosys())
        }
    }

    pub fn write(&self, fh: u64, offset: u64, data: &[u8]) -> Result<usize, i32> {
        let mut handles = self
            .open_handles
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let Some(handle) = handles.get_mut(&fh) else {
            return Err(errno_ebadf());
        };
        #[cfg(unix)]
        {
            let written = handle.file.write_at(data, offset).map_err(io_to_errno)?;
            handle.dirty = true;
            Ok(written)
        }
        #[cfg(not(unix))]
        {
            let _ = (handle, offset, data);
            Err(errno_enosys())
        }
    }

    pub fn truncate(
        &self,
        raw_path: &str,
        new_size: u64,
        fh: Option<u64>,
        caller_pid: u32,
    ) -> Result<(), i32> {
        if let Some(fh) = fh {
            let mut handles = self
                .open_handles
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some(handle) = handles.get_mut(&fh) {
                handle.file.set_len(new_size).map_err(io_to_errno)?;
                handle.dirty = true;
                return Ok(());
            }
        }

        let rel = normalize_rel(raw_path);
        let local_path = self.cache_path(&rel);
        if !local_path.is_file() {
            if new_size > 0 {
                self.ensure_hydrated_locked(&rel, caller_pid)?;
            } else {
                if let Some(parent) = local_path.parent() {
                    fs::create_dir_all(parent).map_err(io_to_errno)?;
                }
                File::create(&local_path).map_err(io_to_errno)?;
            }
        }
        let file = OpenOptions::new()
            .write(true)
            .open(&local_path)
            .map_err(io_to_errno)?;
        file.set_len(new_size).map_err(io_to_errno)?;
        self.hydrator.notify_local_change(self.task_id);
        Ok(())
    }

    pub fn flush(&self, fh: u64) -> Result<(), i32> {
        let handles = self
            .open_handles
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(handle) = handles.get(&fh) {
            if handle.dirty {
                let _ = handle.file.sync_data();
            }
        }
        Ok(())
    }

    pub fn release(&self, fh: u64) -> Result<(), i32> {
        let removed = {
            let mut handles = self
                .open_handles
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            handles.remove(&fh)
        };
        if let Some(handle) = removed {
            if handle.dirty {
                let _ = handle.file.sync_all();
                let rel = handle.rel_path;
                drop(handle.file);
                // Mark as Hydrated if it previously was CloudOnly
                if let Ok(mut guard) = self.entries.write() {
                    if let Some(entry) = guard.get_mut(&rel) {
                        if entry.cloud_state == CloudState::CloudOnly {
                            entry.cloud_state = CloudState::Hydrated;
                        }
                    }
                }
                self.hydrator.notify_local_change(self.task_id);
            }
        }
        Ok(())
    }

    pub fn mkdir(&self, raw_path: &str) -> Result<(), i32> {
        let rel = normalize_rel(raw_path);
        if rel.is_empty() {
            return Err(errno_eexist());
        }
        let local_path = self.cache_path(&rel);
        fs::create_dir_all(&local_path).map_err(io_to_errno)?;
        if let Ok(mut pending) = self.pending_deletions.lock() {
            pending.remove(&rel);
        }
        self.hydrator.notify_local_change(self.task_id);
        Ok(())
    }

    pub fn unlink(&self, raw_path: &str) -> Result<(), i32> {
        let rel = normalize_rel(raw_path);
        if rel.is_empty() {
            return Err(errno_eisdir());
        }
        let local_path = self.cache_path(&rel);
        let mut existed = false;
        if local_path.is_file() || local_path.is_symlink() {
            fs::remove_file(&local_path).map_err(io_to_errno)?;
            existed = true;
        }
        if let Ok(mut guard) = self.entries.write() {
            if let Some(removed) = guard.remove(&rel) {
                existed = true;
                if removed.cloud_state == CloudState::CloudOnly {
                    if let Ok(mut pending) = self.pending_deletions.lock() {
                        pending.insert(rel);
                    }
                }
            }
        }
        if !existed {
            return Err(errno_enoent());
        }
        self.hydrator.notify_local_change(self.task_id);
        Ok(())
    }

    pub fn rmdir(&self, raw_path: &str) -> Result<(), i32> {
        let rel = normalize_rel(raw_path);
        if rel.is_empty() {
            return Err(errno_ebusy());
        }
        let children = self.readdir(&rel)?;
        if !children.is_empty() {
            return Err(errno_enotempty());
        }

        let local_path = self.cache_path(&rel);
        if local_path.is_dir() {
            fs::remove_dir(&local_path).map_err(io_to_errno)?;
        }
        if let Ok(mut guard) = self.entries.write() {
            if let Some(removed) = guard.remove(&rel) {
                if removed.cloud_state == CloudState::CloudOnly {
                    if let Ok(mut pending) = self.pending_deletions.lock() {
                        pending.insert(rel);
                    }
                }
            }
        }
        self.hydrator.notify_local_change(self.task_id);
        Ok(())
    }

    pub fn rename(&self, old_raw: &str, new_raw: &str, caller_pid: u32) -> Result<(), i32> {
        let old_rel = normalize_rel(old_raw);
        let new_rel = normalize_rel(new_raw);
        if old_rel.is_empty() || new_rel.is_empty() {
            return Err(errno_einval());
        }
        if old_rel == new_rel {
            return Ok(());
        }

        let old_attr = self.getattr(&old_rel)?;
        let old_local = self.cache_path(&old_rel);
        let new_local = self.cache_path(&new_rel);

        if old_attr.is_dir {
            // Hydrate any cloud-only descendants before moving directory so NAS receives complete content
            let descendant_files: Vec<String> = self
                .entries
                .read()
                .ok()
                .map(|g| {
                    let prefix = format!("{old_rel}/");
                    g.range(prefix.clone()..)
                        .take_while(|(k, _)| k.starts_with(&prefix))
                        .filter(|(_, e)| !e.is_dir && e.cloud_state == CloudState::CloudOnly)
                        .map(|(k, _)| k.clone())
                        .collect()
                })
                .unwrap_or_default();
            for desc in descendant_files {
                self.ensure_hydrated_locked(&desc, caller_pid)?;
            }
            if !old_local.exists() {
                fs::create_dir_all(&old_local).map_err(io_to_errno)?;
            }
            if let Some(parent) = new_local.parent() {
                fs::create_dir_all(parent).map_err(io_to_errno)?;
            }
            fs::rename(&old_local, &new_local).map_err(io_to_errno)?;

            if let Ok(mut guard) = self.entries.write() {
                let prefix = format!("{old_rel}/");
                let keys: Vec<String> = guard
                    .keys()
                    .filter(|k| *k == &old_rel || k.starts_with(&prefix))
                    .cloned()
                    .collect();
                for k in keys {
                    if let Some(mut entry) = guard.remove(&k) {
                        if entry.cloud_state == CloudState::CloudOnly {
                            if let Ok(mut pending) = self.pending_deletions.lock() {
                                pending.insert(k.clone());
                            }
                        }
                        let new_k = if k == old_rel {
                            new_rel.clone()
                        } else {
                            format!("{new_rel}/{}", &k[prefix.len()..])
                        };
                        entry.rel_path = new_k.clone();
                        guard.insert(new_k, entry);
                    }
                }
            }
        } else {
            if !old_local.is_file() {
                self.ensure_hydrated_locked(&old_rel, caller_pid)?;
            }
            if let Some(parent) = new_local.parent() {
                fs::create_dir_all(parent).map_err(io_to_errno)?;
            }
            fs::rename(&old_local, &new_local).map_err(io_to_errno)?;

            if let Ok(mut guard) = self.entries.write() {
                if let Some(mut entry) = guard.remove(&old_rel) {
                    if entry.cloud_state == CloudState::CloudOnly {
                        if let Ok(mut pending) = self.pending_deletions.lock() {
                            pending.insert(old_rel);
                        }
                    }
                    entry.rel_path = new_rel.clone();
                    entry.cloud_state = if entry.cloud_state == CloudState::Pinned {
                        CloudState::Pinned
                    } else {
                        CloudState::Hydrated
                    };
                    guard.insert(new_rel, entry);
                }
            }
        }

        self.hydrator.notify_local_change(self.task_id);
        Ok(())
    }

    pub fn utimens(&self, raw_path: &str, mtime_secs: i64) -> Result<(), i32> {
        let rel = normalize_rel(raw_path);
        let local_path = self.cache_path(&rel);
        if local_path.is_file() {
            if let Ok(file) = OpenOptions::new().write(true).open(&local_path) {
                if mtime_secs > 0 {
                    let target = UNIX_EPOCH + std::time::Duration::from_secs(mtime_secs as u64);
                    let _ = file.set_modified(target);
                }
            }
        }
        Ok(())
    }
}

fn normalize_rel(raw: &str) -> String {
    raw.trim()
        .replace('\\', "/")
        .trim_matches('/')
        .to_owned()
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(target_os = "linux")]
fn o_accmode() -> i32 {
    libc::O_ACCMODE
}
#[cfg(not(target_os = "linux"))]
fn o_accmode() -> i32 {
    3
}

#[cfg(target_os = "linux")]
fn o_rdonly() -> i32 {
    libc::O_RDONLY
}
#[cfg(not(target_os = "linux"))]
fn o_rdonly() -> i32 {
    0
}

#[cfg(target_os = "linux")]
fn o_wronly() -> i32 {
    libc::O_WRONLY
}
#[cfg(not(target_os = "linux"))]
fn o_wronly() -> i32 {
    1
}

#[cfg(target_os = "linux")]
fn o_rdwr() -> i32 {
    libc::O_RDWR
}
#[cfg(not(target_os = "linux"))]
fn o_rdwr() -> i32 {
    2
}

#[cfg(target_os = "linux")]
fn o_trunc() -> i32 {
    libc::O_TRUNC
}
#[cfg(not(target_os = "linux"))]
fn o_trunc() -> i32 {
    0x200
}

#[cfg(target_os = "linux")]
fn errno_enoent() -> i32 {
    libc::ENOENT
}
#[cfg(not(target_os = "linux"))]
fn errno_enoent() -> i32 {
    2
}

#[cfg(target_os = "linux")]
fn errno_eio() -> i32 {
    libc::EIO
}
#[cfg(not(target_os = "linux"))]
fn errno_eio() -> i32 {
    5
}

#[cfg(target_os = "linux")]
fn errno_ebadf() -> i32 {
    libc::EBADF
}
#[cfg(not(target_os = "linux"))]
fn errno_ebadf() -> i32 {
    9
}

#[cfg(target_os = "linux")]
fn errno_eacces() -> i32 {
    libc::EACCES
}
#[cfg(not(target_os = "linux"))]
fn errno_eacces() -> i32 {
    13
}

#[cfg(target_os = "linux")]
fn errno_ebusy() -> i32 {
    libc::EBUSY
}
#[cfg(not(target_os = "linux"))]
fn errno_ebusy() -> i32 {
    16
}

#[cfg(target_os = "linux")]
fn errno_eexist() -> i32 {
    libc::EEXIST
}
#[cfg(not(target_os = "linux"))]
fn errno_eexist() -> i32 {
    17
}

#[cfg(target_os = "linux")]
fn errno_enotdir() -> i32 {
    libc::ENOTDIR
}
#[cfg(not(target_os = "linux"))]
fn errno_enotdir() -> i32 {
    20
}

#[cfg(target_os = "linux")]
fn errno_eisdir() -> i32 {
    libc::EISDIR
}
#[cfg(not(target_os = "linux"))]
fn errno_eisdir() -> i32 {
    21
}

#[cfg(target_os = "linux")]
fn errno_einval() -> i32 {
    libc::EINVAL
}
#[cfg(not(target_os = "linux"))]
fn errno_einval() -> i32 {
    22
}

#[cfg(target_os = "linux")]
fn errno_enotempty() -> i32 {
    libc::ENOTEMPTY
}
#[cfg(not(target_os = "linux"))]
fn errno_enotempty() -> i32 {
    39
}

#[cfg(not(unix))]
fn errno_enosys() -> i32 {
    38
}

fn io_to_errno(err: std::io::Error) -> i32 {
    err.raw_os_error().unwrap_or_else(errno_eio)
}
