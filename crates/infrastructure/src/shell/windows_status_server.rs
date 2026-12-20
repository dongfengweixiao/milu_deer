//! Windows File Explorer status IPC server (Named Pipe + `CfSetInSyncState` + debounced
//! `SHChangeNotify`) implementing [`FileStatusPublisher`].
//!
//! Speaks the unified Milu Deer line protocol (UTF-8, `\n`-terminated) with the Explorer
//! COM/WinRT shell extension DLL (`integrations/windows/shell_ext`):
//! - `VERSION` -> `VERSION:1.0:milu-deer`
//! - `GET_REGISTERED_PATHS` -> `REGISTER_PATH:<root>` lines
//! - `GET_ROOTS_SUMMARY` -> `ROOTS:<root1>\t<root2>` (single-line fast cache refresh)
//! - `RETRIEVE_FILE_STATUS:<path>` -> `STATUS:<CODE_CSV>:<path>`
//! - `GET_CUSTOM_STATE:<path>` -> `CUSTOM_STATE:<id>:<CODE_CSV>:<path>`
//! - `IS_CLOUD_PATH:<path>` -> `CLOUD_PATH:<0|1>:<path>`
//! - `ACTION_HYDRATE:<path>` / `ACTION_DEHYDRATE:<path>` / `ACTION_PIN:<path>` /
//!   `ACTION_UNPIN:<path>` / `ACTION_SYNC_NOW:<path>` -> `ACTION_OK:...` / `ACTION_ERR:...`

use crate::shell::STATUS_PROTOCOL_VERSION;
use crate::vfs::{
    current_windows_user_key, custom_state_id_for_indicator, set_path_in_sync_state,
};
use milu_deer_domain::entities::{
    CloudVfsAction, FileStatusIndex, FileSyncIndicator, LocalPathProbe, SyncTask,
    SyncedEntryState, format_overlay_codes,
};
use milu_deer_domain::ports::{CloudActionHandler, FileStatusPublisher};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// Debounce interval for coalescing `SHChangeNotify` Explorer refreshes during bulk syncs.
const SH_NOTIFY_DEBOUNCE_MS: u64 = 100;

/// Resolves the per-user Windows Named Pipe path for Explorer status IPC.
///
/// Resolution order:
/// 1. `MILU_DEER_STATUS_PIPE` environment override (if non-empty)
/// 2. `\\.\pipe\milu-deer-file-status-<sanitized_username>`
pub fn default_windows_status_pipe_name() -> String {
    if let Ok(override_pipe) = std::env::var("MILU_DEER_STATUS_PIPE") {
        let trimmed = override_pipe.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    let user_key: String = current_windows_user_key()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let suffix = if user_key.is_empty() {
        "default"
    } else {
        user_key.as_str()
    };
    format!(r"\\.\pipe\milu-deer-file-status-{suffix}")
}

/// Pure command processor shared between the Named Pipe worker threads and unit tests.
pub fn process_windows_status_command(
    cmd_line: &str,
    index: &Arc<Mutex<FileStatusIndex>>,
    action_handler: &Arc<Mutex<Option<Arc<dyn CloudActionHandler>>>>,
) -> Vec<String> {
    let trimmed = cmd_line.trim_end_matches(['\r', '\n']);
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed == "VERSION" {
        return vec![format!("VERSION:{STATUS_PROTOCOL_VERSION}:milu-deer\n")];
    }
    if trimmed == "GET_REGISTERED_PATHS" {
        return index
            .lock()
            .map(|idx| {
                idx.registered_roots()
                    .into_iter()
                    .map(|root| format!("REGISTER_PATH:{root}\n"))
                    .collect()
            })
            .unwrap_or_default();
    }
    if trimmed == "GET_ROOTS_SUMMARY" {
        let joined = index
            .lock()
            .map(|idx| idx.registered_roots().join("\t"))
            .unwrap_or_default();
        return vec![format!("ROOTS:{joined}\n")];
    }
    if let Some(raw_path) = trimmed
        .strip_prefix("RETRIEVE_FILE_STATUS:")
        .or_else(|| trimmed.strip_prefix("RETRIEVE_FOLDER_STATUS:"))
    {
        let probe = probe_local_path(raw_path);
        let overlays = index
            .lock()
            .map(|idx| idx.resolve_path_overlays(raw_path, probe))
            .unwrap_or_default();
        return vec![format!(
            "STATUS:{}:{raw_path}\n",
            format_overlay_codes(&overlays)
        )];
    }
    if let Some(raw_path) = trimmed.strip_prefix("GET_CUSTOM_STATE:") {
        let probe = probe_local_path(raw_path);
        let overlays = index
            .lock()
            .map(|idx| idx.resolve_path_overlays(raw_path, probe))
            .unwrap_or_default();
        let custom_id = overlays
            .iter()
            .find_map(|ind| custom_state_id_for_indicator(*ind))
            .unwrap_or(0);
        return vec![format!(
            "CUSTOM_STATE:{custom_id}:{}:{raw_path}\n",
            format_overlay_codes(&overlays)
        )];
    }
    if let Some(raw_path) = trimmed.strip_prefix("IS_CLOUD_PATH:") {
        let is_cloud = index
            .lock()
            .map(|idx| idx.is_on_demand_path(raw_path))
            .unwrap_or(false);
        return vec![format!(
            "CLOUD_PATH:{}:{raw_path}\n",
            if is_cloud { 1 } else { 0 }
        )];
    }
    if let Some(raw_path) = trimmed.strip_prefix("ACTION_SYNC_NOW:") {
        let handler = action_handler.lock().ok().and_then(|g| g.clone());
        let Some(handler) = handler else {
            return vec!["ACTION_ERR:SYNC_NOW:同步服务未就绪\n".to_owned()];
        };
        return match handler.handle_sync_now(raw_path) {
            Ok(summary) => {
                let clean = summary.replace(['\r', '\n'], " ");
                vec![format!("ACTION_OK:SYNC_NOW:{clean}\n")]
            }
            Err(err) => {
                let clean = err.to_string().replace(['\r', '\n'], " ");
                vec![format!("ACTION_ERR:SYNC_NOW:{clean}\n")]
            }
        };
    }
    if let Some(rest) = trimmed.strip_prefix("ACTION_") {
        if let Some((action_name, raw_path)) = rest.split_once(':') {
            if let Some(action) = CloudVfsAction::from_protocol_name(action_name) {
                let handler = action_handler.lock().ok().and_then(|g| g.clone());
                let Some(handler) = handler else {
                    return vec![format!(
                        "ACTION_ERR:{}:按需同步服务未就绪\n",
                        action.as_protocol_name()
                    )];
                };
                return match handler.handle_cloud_action(raw_path, action) {
                    Ok(summary) => {
                        let clean = summary.replace(['\r', '\n'], " ");
                        vec![format!("ACTION_OK:{}:{clean}\n", action.as_protocol_name())]
                    }
                    Err(err) => {
                        let clean = err.to_string().replace(['\r', '\n'], " ");
                        vec![format!("ACTION_ERR:{}:{clean}\n", action.as_protocol_name())]
                    }
                };
            }
        }
    }
    Vec::new()
}

/// Real-time Windows Named Pipe IPC server + debounced `SHChangeNotify` publisher for
/// Windows File Explorer (`CfApi` + Sparse Package COM extension).
pub struct WindowsFileStatusServer {
    index: Arc<Mutex<FileStatusIndex>>,
    action_handler: Arc<Mutex<Option<Arc<dyn CloudActionHandler>>>>,
    pipe_name: Option<String>,
    enable_shell_notify: bool,
    notify_queue: Arc<(Mutex<BTreeSet<String>>, Condvar)>,
    stop: Arc<AtomicBool>,
    accept_thread: Option<JoinHandle<()>>,
    notify_thread: Option<JoinHandle<()>>,
}

impl WindowsFileStatusServer {
    /// Creates an inactive in-memory instance without creating a Named Pipe or emitting
    /// `SHChangeNotify` events (used in tests and non-Windows targets).
    pub fn disabled() -> Self {
        Self {
            index: Arc::new(Mutex::new(FileStatusIndex::new())),
            action_handler: Arc::new(Mutex::new(None)),
            pipe_name: None,
            enable_shell_notify: false,
            notify_queue: Arc::new((Mutex::new(BTreeSet::new()), Condvar::new())),
            stop: Arc::new(AtomicBool::new(true)),
            accept_thread: None,
            notify_thread: None,
        }
    }

    /// Starts the Named Pipe server on the per-user default pipe path.
    /// Never fails startup: degrades gracefully to [`Self::disabled`] on error.
    pub fn start_default() -> Self {
        #[cfg(windows)]
        {
            let pipe_name = default_windows_status_pipe_name();
            match Self::start_at(pipe_name.clone(), true) {
                Ok(server) => {
                    tracing::info!(
                        pipe = %pipe_name,
                        "Started Windows File Explorer status Named Pipe server"
                    );
                    server
                }
                Err(err) => {
                    tracing::warn!(
                        pipe = %pipe_name,
                        error = %err,
                        "Failed to start Windows File Explorer status Named Pipe server"
                    );
                    Self::disabled()
                }
            }
        }
        #[cfg(not(windows))]
        {
            Self::disabled()
        }
    }

    /// Starts the Named Pipe server at an explicit pipe name (useful for isolated unit tests).
    #[cfg(windows)]
    pub fn start_at(pipe_name: String, enable_shell_notify: bool) -> std::io::Result<Self> {
        let index = Arc::new(Mutex::new(FileStatusIndex::new()));
        let action_handler: Arc<Mutex<Option<Arc<dyn CloudActionHandler>>>> =
            Arc::new(Mutex::new(None));
        let notify_queue = Arc::new((Mutex::new(BTreeSet::<String>::new()), Condvar::new()));
        let stop = Arc::new(AtomicBool::new(false));

        let accept_pipe = pipe_name.clone();
        let accept_index = Arc::clone(&index);
        let accept_handler = Arc::clone(&action_handler);
        let accept_stop = Arc::clone(&stop);

        // Pre-bind first pipe instance synchronously so callers can connect immediately after start_at returns.
        let initial_pipe = create_pipe_instance(&accept_pipe)?;

        let accept_thread = std::thread::Builder::new()
            .name("milu-win-pipe-ipc".into())
            .spawn(move || {
                run_named_pipe_accept_loop(
                    initial_pipe,
                    accept_pipe,
                    accept_index,
                    accept_handler,
                    accept_stop,
                );
            })?;

        let notify_thread = if enable_shell_notify {
            let queue = Arc::clone(&notify_queue);
            let n_stop = Arc::clone(&stop);
            Some(
                std::thread::Builder::new()
                    .name("milu-win-shnotify".into())
                    .spawn(move || run_sh_change_notify_loop(queue, n_stop))?,
            )
        } else {
            None
        };

        Ok(Self {
            index,
            action_handler,
            pipe_name: Some(pipe_name),
            enable_shell_notify,
            notify_queue,
            stop,
            accept_thread: Some(accept_thread),
            notify_thread,
        })
    }

    pub fn pipe_name(&self) -> Option<&str> {
        self.pipe_name.as_deref()
    }

    pub fn set_cloud_action_handler(&self, handler: Arc<dyn CloudActionHandler>) {
        if let Ok(mut guard) = self.action_handler.lock() {
            *guard = Some(handler);
        }
    }

    pub fn resolve_status(&self, abs_path: &str) -> FileSyncIndicator {
        let probe = probe_local_path(abs_path);
        self.index
            .lock()
            .map(|idx| idx.resolve_path(abs_path, probe))
            .unwrap_or(FileSyncIndicator::None)
    }

    pub fn resolve_overlays(&self, abs_path: &str) -> Vec<FileSyncIndicator> {
        let probe = probe_local_path(abs_path);
        self.index
            .lock()
            .map(|idx| idx.resolve_path_overlays(abs_path, probe))
            .unwrap_or_default()
    }

    pub fn find_task_id_for_path(&self, abs_path: &str) -> Option<u64> {
        self.index
            .lock()
            .ok()
            .and_then(|idx| idx.find_task_id_for_path(abs_path))
    }

    fn enqueue_shell_refresh(&self, paths: impl IntoIterator<Item = String>) {
        if !self.enable_shell_notify {
            return;
        }
        let (lock, cvar) = &*self.notify_queue;
        if let Ok(mut set) = lock.lock() {
            let mut added = false;
            for p in paths {
                if !p.is_empty() && set.insert(p) {
                    added = true;
                }
            }
            if added {
                cvar.notify_one();
            }
        }
    }
}

impl Drop for WindowsFileStatusServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let (_, cvar) = &*self.notify_queue;
        cvar.notify_all();

        #[cfg(windows)]
        if let Some(ref pipe) = self.pipe_name {
            wake_named_pipe_accept_loop(pipe);
        }

        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.notify_thread.take() {
            let _ = handle.join();
        }
    }
}

impl FileStatusPublisher for WindowsFileStatusServer {
    fn sync_tasks_snapshot(&self, tasks: &[SyncTask]) {
        let changes = match self.index.lock() {
            Ok(mut idx) => idx.replace_all_tasks(tasks),
            Err(_) => return,
        };
        let mut refresh = changes.unregistered_roots;
        refresh.extend(changes.registered_roots);
        refresh.extend(changes.refresh_roots);
        self.enqueue_shell_refresh(refresh);
    }

    fn upsert_task(&self, task: &SyncTask) {
        let changes = match self.index.lock() {
            Ok(mut idx) => idx.upsert_task(task),
            Err(_) => return,
        };
        let mut refresh = changes.unregistered_roots;
        refresh.extend(changes.registered_roots);
        refresh.extend(changes.refresh_roots);
        self.enqueue_shell_refresh(refresh);
    }

    fn remove_task(&self, task_id: u64) {
        let removed = match self.index.lock() {
            Ok(mut idx) => idx.remove_task(task_id),
            Err(_) => return,
        };
        if let Some(root) = removed {
            self.enqueue_shell_refresh([root]);
        }
    }

    fn begin_sync_cycle(&self, task_id: u64) {
        let root = match self.index.lock() {
            Ok(mut idx) => idx.begin_sync_cycle(task_id),
            Err(_) => return,
        };
        if let Some(root) = root {
            self.enqueue_shell_refresh([root]);
        }
    }

    fn mark_path_syncing(&self, task_id: u64, rel_path: &str) {
        let abs_path = match self.index.lock() {
            Ok(mut idx) => idx.mark_path_syncing(task_id, rel_path),
            Err(_) => return,
        };
        if let Some(abs_path) = abs_path {
            if self.enable_shell_notify {
                set_path_in_sync_state(&abs_path, false);
            }
            let mut batch = vec![abs_path.clone()];
            if let Some(parent) = parent_dir_str(&abs_path) {
                batch.push(parent);
            }
            self.enqueue_shell_refresh(batch);
        }
    }

    fn mark_path_synced(&self, task_id: u64, rel_path: &str, entry: Option<SyncedEntryState>) {
        let abs_path = match self.index.lock() {
            Ok(mut idx) => idx.mark_path_synced(task_id, rel_path, entry),
            Err(_) => return,
        };
        if let Some(abs_path) = abs_path {
            if self.enable_shell_notify {
                set_path_in_sync_state(&abs_path, true);
            }
            let mut batch = vec![abs_path.clone()];
            if let Some(parent) = parent_dir_str(&abs_path) {
                batch.push(parent);
            }
            self.enqueue_shell_refresh(batch);
        }
    }

    fn mark_path_error(&self, task_id: u64, rel_path: &str) {
        let abs_path = match self.index.lock() {
            Ok(mut idx) => idx.mark_path_error(task_id, rel_path),
            Err(_) => return,
        };
        if let Some(abs_path) = abs_path {
            if self.enable_shell_notify {
                set_path_in_sync_state(&abs_path, false);
            }
            let mut batch = vec![abs_path.clone()];
            if let Some(parent) = parent_dir_str(&abs_path) {
                batch.push(parent);
            }
            self.enqueue_shell_refresh(batch);
        }
    }

    fn mark_path_conflict(&self, task_id: u64, rel_path: &str) {
        let abs_path = match self.index.lock() {
            Ok(mut idx) => idx.mark_path_conflict(task_id, rel_path),
            Err(_) => return,
        };
        if let Some(abs_path) = abs_path {
            if self.enable_shell_notify {
                set_path_in_sync_state(&abs_path, false);
            }
            let mut batch = vec![abs_path.clone()];
            if let Some(parent) = parent_dir_str(&abs_path) {
                batch.push(parent);
            }
            self.enqueue_shell_refresh(batch);
        }
    }
}

fn probe_local_path(abs_path: &str) -> Option<LocalPathProbe> {
    match std::fs::symlink_metadata(abs_path) {
        Ok(meta) => {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            Some(LocalPathProbe {
                exists: true,
                is_dir: meta.is_dir(),
                size: if meta.is_dir() { 0 } else { meta.len() },
                mtime,
            })
        }
        Err(_) => Some(LocalPathProbe {
            exists: false,
            is_dir: false,
            size: 0,
            mtime: 0,
        }),
    }
}

fn parent_dir_str(abs_path: &str) -> Option<String> {
    Path::new(abs_path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
}

// ============================================================================
// Windows Named Pipe & SHChangeNotify Runtime Implementation
// ============================================================================

#[cfg(windows)]
struct OwnedPipeHandle(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
unsafe impl Send for OwnedPipeHandle {}

#[cfg(windows)]
impl Drop for OwnedPipeHandle {
    fn drop(&mut self) {
        use windows::Win32::Foundation::CloseHandle;
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(windows)]
fn create_pipe_instance(pipe_name: &str) -> std::io::Result<OwnedPipeHandle> {
    use windows::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows::Win32::System::Pipes::{
        CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };
    use windows::core::PCWSTR;

    let wide = to_wide_null(pipe_name);
    let handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(wide.as_ptr()),
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
            PIPE_UNLIMITED_INSTANCES,
            16 * 1024,
            16 * 1024,
            1_000,
            None,
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::last_os_error());
    }
    Ok(OwnedPipeHandle(handle))
}

#[cfg(windows)]
fn wake_named_pipe_accept_loop(pipe_name: &str) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
        FILE_SHARE_NONE, OPEN_EXISTING,
    };
    use windows::core::PCWSTR;

    let wide = to_wide_null(pipe_name);
    unsafe {
        if let Ok(h) = CreateFileW(
            PCWSTR(wide.as_ptr()),
            FILE_GENERIC_READ.0 | FILE_GENERIC_WRITE.0,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        ) {
            let _ = CloseHandle(h);
        }
    }
}

#[cfg(windows)]
fn run_named_pipe_accept_loop(
    initial_pipe: OwnedPipeHandle,
    pipe_name: String,
    index: Arc<Mutex<FileStatusIndex>>,
    action_handler: Arc<Mutex<Option<Arc<dyn CloudActionHandler>>>>,
    stop: Arc<AtomicBool>,
) {
    use windows::Win32::Foundation::ERROR_PIPE_CONNECTED;
    use windows::Win32::System::Pipes::ConnectNamedPipe;

    let mut current_pipe = Some(initial_pipe);

    while !stop.load(Ordering::Acquire) {
        let pipe = match current_pipe.take() {
            Some(p) => p,
            None => match create_pipe_instance(&pipe_name) {
                Ok(p) => p,
                Err(err) => {
                    tracing::debug!(error = %err, "Failed to allocate Windows Named Pipe instance");
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                }
            },
        };

        let connected = match unsafe { ConnectNamedPipe(pipe.0, None) } {
            Ok(()) => true,
            Err(err) => err.code() == ERROR_PIPE_CONNECTED.to_hresult(),
        };

        if stop.load(Ordering::Acquire) {
            drop(pipe);
            break;
        }

        if !connected {
            drop(pipe);
            continue;
        }

        let client_index = Arc::clone(&index);
        let client_handler = Arc::clone(&action_handler);
        let client_stop = Arc::clone(&stop);
        let _ = std::thread::Builder::new()
            .name("milu-win-pipe-client".into())
            .spawn(move || handle_named_pipe_client(pipe, client_index, client_handler, client_stop));
    }
}

#[cfg(windows)]
fn handle_named_pipe_client(
    pipe: OwnedPipeHandle,
    index: Arc<Mutex<FileStatusIndex>>,
    action_handler: Arc<Mutex<Option<Arc<dyn CloudActionHandler>>>>,
    stop: Arc<AtomicBool>,
) {
    use std::fs::File;
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::io::FromRawHandle;
    use windows::Win32::System::Pipes::DisconnectNamedPipe;

    let raw = pipe.0;
    // Transfer handle ownership to std::fs::File for buffered I/O
    std::mem::forget(pipe);
    let file = unsafe { File::from_raw_handle(raw.0) };
    let Ok(mut writer) = file.try_clone() else {
        unsafe {
            let _ = DisconnectNamedPipe(raw);
        }
        return;
    };

    let mut reader = BufReader::new(file);
    let mut line = String::new();

    while !stop.load(Ordering::Acquire) {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let responses = process_windows_status_command(&line, &index, &action_handler);
                let mut failed = false;
                for resp in responses {
                    if writer.write_all(resp.as_bytes()).is_err() {
                        failed = true;
                        break;
                    }
                }
                if failed || writer.flush().is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }

    drop(writer);
    drop(reader);
}

#[cfg(windows)]
fn run_sh_change_notify_loop(
    notify_queue: Arc<(Mutex<BTreeSet<String>>, Condvar)>,
    stop: Arc<AtomicBool>,
) {
    use windows::Win32::UI::Shell::{
        SHCNE_UPDATEITEM, SHCNF_FLUSHNOWAIT, SHCNF_PATHW, SHChangeNotify,
    };

    let (lock, cvar) = &*notify_queue;
    while !stop.load(Ordering::Acquire) {
        let batch: Vec<String> = {
            let Ok(mut guard) = lock.lock() else {
                break;
            };
            while guard.is_empty() && !stop.load(Ordering::Acquire) {
                let Ok((g, _)) = cvar.wait_timeout(guard, Duration::from_millis(500)) else {
                    return;
                };
                guard = g;
            }
            if stop.load(Ordering::Acquire) {
                break;
            }
            // Brief coalesce window to absorb bursty sync cycles
            drop(guard);
            std::thread::sleep(Duration::from_millis(SH_NOTIFY_DEBOUNCE_MS));
            let Ok(mut guard) = lock.lock() else {
                break;
            };
            std::mem::take(&mut *guard).into_iter().collect()
        };

        for path in batch {
            let win_path = path.replace('/', "\\");
            let wide = to_wide_null(&win_path);
            unsafe {
                SHChangeNotify(
                    SHCNE_UPDATEITEM,
                    SHCNF_PATHW | SHCNF_FLUSHNOWAIT,
                    Some(wide.as_ptr() as *const core::ffi::c_void),
                    None,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use milu_deer_domain::entities::{CloudState, FilterRule, SyncMode, TaskStatus};
    use milu_deer_domain::errors::DomainError;

    struct MockHandler;
    impl CloudActionHandler for MockHandler {
        fn handle_cloud_action(
            &self,
            abs_path: &str,
            action: CloudVfsAction,
        ) -> Result<String, DomainError> {
            Ok(format!("did:{}:{abs_path}", action.as_protocol_name()))
        }

        fn handle_sync_now(&self, abs_path: &str) -> Result<String, DomainError> {
            Ok(format!("queued:{abs_path}"))
        }
    }

    fn sample_task(id: u64, pc_path: &str, open_cloud: bool) -> SyncTask {
        SyncTask {
            id,
            nas_acc_id: 1,
            name: format!("task-{id}"),
            address: "192.168.1.10".into(),
            conn_type: "lan".into(),
            mode: SyncMode::TwoWay,
            nas_path: "/vol1/1000/sync".into(),
            pc_path: pc_path.into(),
            status: TaskStatus::Completed,
            open_cloud,
            open_mirror: false,
            filter_rule: FilterRule::default(),
            selective_paths: Vec::new(),
            sync_snapshot: vec![
                SyncedEntryState {
                    rel_path: "docs/report.txt".into(),
                    is_dir: false,
                    local_size: 42,
                    local_mtime: 1_700_000_000,
                    local_blake3: "abc".into(),
                    remote_size: 42,
                    remote_mtime: 1_700_000_000,
                    cloud_state: CloudState::Hydrated,
                },
                SyncedEntryState {
                    rel_path: "docs/note Conflicted Copy 2026-01-01.txt".into(),
                    is_dir: false,
                    local_size: 12,
                    local_mtime: 1_700_000_000,
                    local_blake3: "def".into(),
                    remote_size: 12,
                    remote_mtime: 1_700_000_000,
                    cloud_state: CloudState::Hydrated,
                },
            ],
            total_items: 2,
            synced_items: 2,
            error_items: 0,
            upload_speed_bps: 0,
            download_speed_bps: 0,
            last_sync_at: None,
            last_error: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn default_pipe_name_is_well_formed() {
        let name = default_windows_status_pipe_name();
        assert!(name.starts_with(r"\\.\pipe\milu-deer-file-status-"));
    }

    #[test]
    fn processes_protocol_commands_with_case_insensitive_windows_paths() {
        let index = Arc::new(Mutex::new(FileStatusIndex::new()));
        let handler: Arc<Mutex<Option<Arc<dyn CloudActionHandler>>>> =
            Arc::new(Mutex::new(Some(Arc::new(MockHandler))));

        let task = sample_task(11, r"C:\Users\Alice\SyncCloud", true);
        index.lock().unwrap().upsert_task(&task);

        assert_eq!(
            process_windows_status_command("VERSION", &index, &handler),
            vec![format!("VERSION:{STATUS_PROTOCOL_VERSION}:milu-deer\n")]
        );
        assert_eq!(
            process_windows_status_command(
                r"IS_CLOUD_PATH:c:\users\alice\synccloud\DOCS\report.txt",
                &index,
                &handler
            ),
            vec![r"CLOUD_PATH:1:c:\users\alice\synccloud\DOCS\report.txt".to_owned() + "\n"]
        );
        assert_eq!(
            process_windows_status_command(
                r"GET_CUSTOM_STATE:c:\users\alice\synccloud\docs\note Conflicted Copy 2026-01-01.txt",
                &index,
                &handler
            ),
            vec![
                r"CUSTOM_STATE:1:CONFLICT:c:\users\alice\synccloud\docs\note Conflicted Copy 2026-01-01.txt"
                    .to_owned()
                    + "\n"
            ]
        );
        assert_eq!(
            process_windows_status_command(
                r"ACTION_SYNC_NOW:c:\users\alice\synccloud\docs\report.txt",
                &index,
                &handler
            ),
            vec![r"ACTION_OK:SYNC_NOW:queued:c:\users\alice\synccloud\docs\report.txt".to_owned() + "\n"]
        );
    }

    #[cfg(windows)]
    #[test]
    fn named_pipe_server_roundtrips_multiple_queries_and_shuts_down_cleanly() {
        use std::io::{BufRead, BufReader, Write};
        use std::time::{SystemTime, UNIX_EPOCH};

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let pipe_name = format!(r"\\.\pipe\milu-deer-test-{stamp}");
        let server =
            WindowsFileStatusServer::start_at(pipe_name.clone(), false).expect("start pipe server");
        server.set_cloud_action_handler(Arc::new(MockHandler));
        server.upsert_task(&sample_task(5, r"C:\Users\Alice\WinPipeSync", true));

        let client = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&pipe_name)
            .expect("connect to named pipe");
        let mut writer = client.try_clone().expect("clone pipe handle");
        let mut reader = BufReader::new(client);

        writer.write_all(b"VERSION\n").unwrap();
        writer.flush().unwrap();
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, format!("VERSION:{STATUS_PROTOCOL_VERSION}:milu-deer\n"));

        line.clear();
        writer
            .write_all(b"GET_CUSTOM_STATE:c:\\users\\alice\\winpipesync\\docs\\note Conflicted Copy 2026-01-01.txt\n")
            .unwrap();
        writer.flush().unwrap();
        reader.read_line(&mut line).unwrap();
        assert!(line.starts_with("CUSTOM_STATE:1:CONFLICT:"));

        line.clear();
        writer
            .write_all(b"ACTION_PIN:c:\\users\\alice\\winpipesync\\docs\\report.txt\n")
            .unwrap();
        writer.flush().unwrap();
        reader.read_line(&mut line).unwrap();
        assert!(line.starts_with("ACTION_OK:PIN:did:PIN:"));

        drop(writer);
        drop(reader);
        drop(server);
    }
}
