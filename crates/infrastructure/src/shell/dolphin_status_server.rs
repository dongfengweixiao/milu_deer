#[cfg(unix)]
use milu_deer_domain::entities::CloudVfsAction;
use milu_deer_domain::entities::{
    FileStatusIndex, FileSyncIndicator, LocalPathProbe, SyncTask, SyncedEntryState,
    format_overlay_codes,
};
use milu_deer_domain::ports::{CloudActionHandler, FileStatusPublisher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[cfg(unix)]
use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, PermissionsExt};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(unix)]
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(unix)]
use std::thread::JoinHandle;
#[cfg(unix)]
use std::time::Duration;

/// Wire protocol version spoken between Milu Deer and the KDE Dolphin overlay plugin.
pub const STATUS_PROTOCOL_VERSION: &str = "1.0";

/// Resolves the default Unix domain socket path for Linux file manager overlay status queries
/// (shared by KDE Dolphin, GNOME Nautilus, etc.).
///
/// Resolution order:
/// 1. `MILU_DEER_STATUS_SOCKET` environment override (if non-empty)
/// 2. `$XDG_RUNTIME_DIR/milu-deer/file-status.sock`
/// 3. `/tmp/milu-deer-<uid>/file-status.sock`
pub fn default_dolphin_status_socket_path() -> PathBuf {
    if let Ok(override_path) = std::env::var("MILU_DEER_STATUS_SOCKET") {
        let trimmed = override_path.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }

    if let Ok(runtime_dir) = std::env::var("XDG_RUNTIME_DIR") {
        let trimmed = runtime_dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed)
                .join("milu-deer")
                .join("file-status.sock");
        }
    }

    #[cfg(unix)]
    let uid = std::fs::metadata("/proc/self")
        .map(|m| m.uid())
        .unwrap_or(0);
    #[cfg(not(unix))]
    let uid = 0u32;

    std::env::temp_dir()
        .join(format!("milu-deer-{uid}"))
        .join("file-status.sock")
}

#[cfg(unix)]
struct ConnectedClient {
    id: u64,
    writer: UnixStream,
}

/// Real-time Unix domain socket server exposing two-way sync file status indicators
/// to external Linux file manager plugins (KDE Dolphin `KOverlayIconPlugin`).
pub struct DolphinStatusServer {
    index: Arc<Mutex<FileStatusIndex>>,
    action_handler: Arc<Mutex<Option<Arc<dyn CloudActionHandler>>>>,
    socket_path: Option<PathBuf>,
    #[cfg(unix)]
    clients: Arc<Mutex<Vec<ConnectedClient>>>,
    #[cfg(unix)]
    stop: Arc<AtomicBool>,
    #[cfg(unix)]
    accept_thread: Option<JoinHandle<()>>,
}

impl DolphinStatusServer {
    /// Creates an inactive in-memory instance without binding a socket (useful for tests
    /// or platforms without Unix domain socket file-manager integration).
    pub fn disabled() -> Self {
        Self {
            index: Arc::new(Mutex::new(FileStatusIndex::new())),
            action_handler: Arc::new(Mutex::new(None)),
            socket_path: None,
            #[cfg(unix)]
            clients: Arc::new(Mutex::new(Vec::new())),
            #[cfg(unix)]
            stop: Arc::new(AtomicBool::new(true)),
            #[cfg(unix)]
            accept_thread: None,
        }
    }

    /// Registers a handler for file manager context-menu on-demand cloud actions
    /// (`ACTION_HYDRATE`, `ACTION_DEHYDRATE`, `ACTION_PIN`, `ACTION_UNPIN`).
    pub fn set_cloud_action_handler(&self, handler: Arc<dyn CloudActionHandler>) {
        if let Ok(mut guard) = self.action_handler.lock() {
            *guard = Some(handler);
        }
    }

    /// Starts the status server at the OS default socket path.
    ///
    /// Never fails application startup: if binding fails, logs a warning and falls back
    /// to an inactive instance.
    pub fn start_default() -> Self {
        #[cfg(unix)]
        {
            let path = default_dolphin_status_socket_path();
            match Self::start_at(path.clone()) {
                Ok(server) => {
                    tracing::info!(
                        socket = %path.display(),
                        "Started Dolphin file status IPC server"
                    );
                    server
                }
                Err(err) => {
                    tracing::warn!(
                        socket = %path.display(),
                        error = %err,
                        "Failed to start Dolphin file status IPC server; continuing without overlay IPC"
                    );
                    Self::disabled()
                }
            }
        }
        #[cfg(not(unix))]
        {
            Self::disabled()
        }
    }

    /// Starts the Unix domain socket server at an explicit path (used by tests & custom setups).
    #[cfg(unix)]
    pub fn start_at(socket_path: PathBuf) -> std::io::Result<Self> {
        if let Some(parent) = socket_path.parent() {
            std::fs::create_dir_all(parent)?;
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }

        // Remove stale socket file if it exists
        if socket_path.exists() {
            let _ = std::fs::remove_file(&socket_path);
        }

        let listener = UnixListener::bind(&socket_path)?;
        let _ = std::fs::set_permissions(&socket_path, std::fs::Permissions::from_mode(0o600));
        listener.set_nonblocking(true)?;

        let index = Arc::new(Mutex::new(FileStatusIndex::new()));
        let action_handler: Arc<Mutex<Option<Arc<dyn CloudActionHandler>>>> =
            Arc::new(Mutex::new(None));
        let clients: Arc<Mutex<Vec<ConnectedClient>>> = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let next_client_id = Arc::new(AtomicU64::new(1));

        let accept_index = Arc::clone(&index);
        let accept_handler = Arc::clone(&action_handler);
        let accept_clients = Arc::clone(&clients);
        let accept_stop = Arc::clone(&stop);

        let accept_thread = std::thread::Builder::new()
            .name("milu-dolphin-ipc".into())
            .spawn(move || {
                while !accept_stop.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((stream, _addr)) => {
                            let client_id = next_client_id.fetch_add(1, Ordering::Relaxed);
                            if let Ok(writer) = stream.try_clone() {
                                let _ = writer.set_nonblocking(false);
                                let _ = writer.set_write_timeout(Some(Duration::from_secs(2)));

                                // Greet client with version and current registered two-way roots
                                let mut initial_lines = vec![format!(
                                    "VERSION:{STATUS_PROTOCOL_VERSION}:milu-deer\n"
                                )];
                                if let Ok(idx) = accept_index.lock() {
                                    for root in idx.registered_roots() {
                                        initial_lines.push(format!("REGISTER_PATH:{root}\n"));
                                    }
                                }

                                let mut greeting_ok = true;
                                if let Ok(mut init_writer) = writer.try_clone() {
                                    for line in &initial_lines {
                                        if init_writer.write_all(line.as_bytes()).is_err() {
                                            greeting_ok = false;
                                            break;
                                        }
                                    }
                                    let _ = init_writer.flush();
                                }

                                if greeting_ok {
                                    if let Ok(mut guard) = accept_clients.lock() {
                                        guard.push(ConnectedClient {
                                            id: client_id,
                                            writer,
                                        });
                                    }

                                    let reader_index = Arc::clone(&accept_index);
                                    let reader_handler = Arc::clone(&accept_handler);
                                    let reader_clients = Arc::clone(&accept_clients);
                                    let reader_stop = Arc::clone(&accept_stop);
                                    let _ = std::thread::Builder::new()
                                        .name(format!("milu-dolphin-client-{client_id}"))
                                        .spawn(move || {
                                            handle_client_connection(
                                                client_id,
                                                stream,
                                                reader_index,
                                                reader_handler,
                                                reader_clients,
                                                reader_stop,
                                            );
                                        });
                                }
                            }
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(50));
                        }
                        Err(err) => {
                            tracing::debug!(error = %err, "Dolphin status socket accept error");
                            std::thread::sleep(Duration::from_millis(100));
                        }
                    }
                }
            })?;

        Ok(Self {
            index,
            action_handler,
            socket_path: Some(socket_path),
            clients,
            stop,
            accept_thread: Some(accept_thread),
        })
    }

    /// Returns the active Unix socket path, if the server is running.
    pub fn socket_path(&self) -> Option<&Path> {
        self.socket_path.as_deref()
    }

    /// Resolves the live file status indicator for `abs_path` directly in-process.
    pub fn resolve_status(&self, abs_path: &str) -> FileSyncIndicator {
        let probe = probe_local_path(abs_path);
        self.index
            .lock()
            .map(|idx| idx.resolve_path(abs_path, probe))
            .unwrap_or(FileSyncIndicator::None)
    }

    /// Resolves the full ordered overlay badge list for `abs_path` (including root mode badges).
    pub fn resolve_overlays(&self, abs_path: &str) -> Vec<FileSyncIndicator> {
        let probe = probe_local_path(abs_path);
        self.index
            .lock()
            .map(|idx| idx.resolve_path_overlays(abs_path, probe))
            .unwrap_or_default()
    }

    /// Returns the owning sync task ID if `abs_path` equals or falls inside any tracked sync root.
    pub fn find_task_id_for_path(&self, abs_path: &str) -> Option<u64> {
        self.index
            .lock()
            .ok()
            .and_then(|idx| idx.find_task_id_for_path(abs_path))
    }

    fn broadcast_lines(&self, lines: &[String]) {
        #[cfg(unix)]
        {
            if lines.is_empty() {
                return;
            }
            let Ok(mut guard) = self.clients.lock() else {
                return;
            };
            guard.retain_mut(|client| {
                for line in lines {
                    if client.writer.write_all(line.as_bytes()).is_err() {
                        return false;
                    }
                }
                client.writer.flush().is_ok()
            });
        }
        #[cfg(not(unix))]
        let _ = lines;
    }
}

#[cfg(unix)]
impl Drop for DolphinStatusServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
        if let Ok(mut guard) = self.clients.lock() {
            guard.clear();
        }
        if let Some(path) = self.socket_path.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

impl FileStatusPublisher for DolphinStatusServer {
    fn sync_tasks_snapshot(&self, tasks: &[SyncTask]) {
        let changes = match self.index.lock() {
            Ok(mut idx) => idx.replace_all_tasks(tasks),
            Err(_) => return,
        };
        let mut lines = Vec::new();
        for root in changes.unregistered_roots {
            lines.push(format!("UNREGISTER_PATH:{root}\n"));
            lines.push(format!("UPDATE_VIEW:{root}\n"));
        }
        for root in changes.registered_roots {
            lines.push(format!("REGISTER_PATH:{root}\n"));
        }
        for root in changes.refresh_roots {
            lines.push(format!("UPDATE_VIEW:{root}\n"));
        }
        self.broadcast_lines(&lines);
    }

    fn upsert_task(&self, task: &SyncTask) {
        let changes = match self.index.lock() {
            Ok(mut idx) => idx.upsert_task(task),
            Err(_) => return,
        };
        let mut lines = Vec::new();
        for root in changes.unregistered_roots {
            lines.push(format!("UNREGISTER_PATH:{root}\n"));
            lines.push(format!("UPDATE_VIEW:{root}\n"));
        }
        for root in changes.registered_roots {
            lines.push(format!("REGISTER_PATH:{root}\n"));
        }
        for root in changes.refresh_roots {
            lines.push(format!("UPDATE_VIEW:{root}\n"));
        }
        self.broadcast_lines(&lines);
    }

    fn remove_task(&self, task_id: u64) {
        let removed = match self.index.lock() {
            Ok(mut idx) => idx.remove_task(task_id),
            Err(_) => return,
        };
        if let Some(root) = removed {
            self.broadcast_lines(&[
                format!("UNREGISTER_PATH:{root}\n"),
                format!("UPDATE_VIEW:{root}\n"),
            ]);
        }
    }

    fn begin_sync_cycle(&self, task_id: u64) {
        let root = match self.index.lock() {
            Ok(mut idx) => idx.begin_sync_cycle(task_id),
            Err(_) => return,
        };
        if let Some(root) = root {
            self.broadcast_lines(&[format!("UPDATE_VIEW:{root}\n")]);
        }
    }

    fn mark_path_syncing(&self, task_id: u64, rel_path: &str) {
        let abs_path = match self.index.lock() {
            Ok(mut idx) => idx.mark_path_syncing(task_id, rel_path),
            Err(_) => return,
        };
        if let Some(abs_path) = abs_path {
            let mut lines = vec![format!(
                "STATUS:{}:{abs_path}\n",
                FileSyncIndicator::Syncing.as_protocol_code()
            )];
            if let Some(parent) = parent_dir_str(&abs_path) {
                lines.push(format!("UPDATE_VIEW:{parent}\n"));
            }
            self.broadcast_lines(&lines);
        }
    }

    fn mark_path_synced(&self, task_id: u64, rel_path: &str, entry: Option<SyncedEntryState>) {
        let (abs_path, codes) = match self.index.lock() {
            Ok(mut idx) => {
                let Some(path) = idx.mark_path_synced(task_id, rel_path, entry) else {
                    return;
                };
                let probe = probe_local_path(&path);
                let overlays = idx.resolve_path_overlays(&path, probe);
                (path, format_overlay_codes(&overlays))
            }
            Err(_) => return,
        };
        let mut lines = vec![format!("STATUS:{codes}:{abs_path}\n")];
        if let Some(parent) = parent_dir_str(&abs_path) {
            lines.push(format!("UPDATE_VIEW:{parent}\n"));
        }
        self.broadcast_lines(&lines);
    }

    fn mark_path_error(&self, task_id: u64, rel_path: &str) {
        let abs_path = match self.index.lock() {
            Ok(mut idx) => idx.mark_path_error(task_id, rel_path),
            Err(_) => return,
        };
        if let Some(abs_path) = abs_path {
            let mut lines = vec![format!(
                "STATUS:{}:{abs_path}\n",
                FileSyncIndicator::Error.as_protocol_code()
            )];
            if let Some(parent) = parent_dir_str(&abs_path) {
                lines.push(format!("UPDATE_VIEW:{parent}\n"));
            }
            self.broadcast_lines(&lines);
        }
    }

    fn mark_path_conflict(&self, task_id: u64, rel_path: &str) {
        let abs_path = match self.index.lock() {
            Ok(mut idx) => idx.mark_path_conflict(task_id, rel_path),
            Err(_) => return,
        };
        if let Some(abs_path) = abs_path {
            let mut lines = vec![format!(
                "STATUS:{}:{abs_path}\n",
                FileSyncIndicator::Conflict.as_protocol_code()
            )];
            if let Some(parent) = parent_dir_str(&abs_path) {
                lines.push(format!("UPDATE_VIEW:{parent}\n"));
            }
            self.broadcast_lines(&lines);
        }
    }
}

#[cfg(unix)]
fn handle_client_connection(
    client_id: u64,
    stream: UnixStream,
    index: Arc<Mutex<FileStatusIndex>>,
    action_handler: Arc<Mutex<Option<Arc<dyn CloudActionHandler>>>>,
    clients: Arc<Mutex<Vec<ConnectedClient>>>,
    stop: Arc<AtomicBool>,
) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let Ok(mut reply_writer) = stream.try_clone() else {
        remove_client(&clients, client_id);
        return;
    };
    let _ = reply_writer.set_write_timeout(Some(Duration::from_secs(2)));

    let mut reader = BufReader::new(stream);
    let mut line = String::new();

    while !stop.load(Ordering::Acquire) {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break, // EOF
            Ok(_) => {
                let trimmed = line.trim_end_matches(['\r', '\n']);
                if trimmed.is_empty() {
                    continue;
                }
                let responses = process_client_command(trimmed, &index, &action_handler);
                let mut write_failed = false;
                for resp in responses {
                    if reply_writer.write_all(resp.as_bytes()).is_err() {
                        write_failed = true;
                        break;
                    }
                }
                if write_failed || reply_writer.flush().is_err() {
                    break;
                }
            }
            Err(err)
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(_) => break,
        }
    }

    remove_client(&clients, client_id);
}

#[cfg(unix)]
fn remove_client(clients: &Arc<Mutex<Vec<ConnectedClient>>>, client_id: u64) {
    if let Ok(mut guard) = clients.lock() {
        guard.retain(|c| c.id != client_id);
    }
}

#[cfg(unix)]
fn process_client_command(
    cmd_line: &str,
    index: &Arc<Mutex<FileStatusIndex>>,
    action_handler: &Arc<Mutex<Option<Arc<dyn CloudActionHandler>>>>,
) -> Vec<String> {
    if cmd_line == "VERSION" {
        return vec![format!("VERSION:{STATUS_PROTOCOL_VERSION}:milu-deer\n")];
    }
    if cmd_line == "GET_REGISTERED_PATHS" {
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
    if let Some(raw_path) = cmd_line
        .strip_prefix("RETRIEVE_FILE_STATUS:")
        .or_else(|| cmd_line.strip_prefix("RETRIEVE_FOLDER_STATUS:"))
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
    if let Some(raw_path) = cmd_line.strip_prefix("IS_CLOUD_PATH:") {
        let is_cloud = index
            .lock()
            .map(|idx| idx.is_on_demand_path(raw_path))
            .unwrap_or(false);
        return vec![format!(
            "CLOUD_PATH:{}:{raw_path}\n",
            if is_cloud { 1 } else { 0 }
        )];
    }
    if let Some(raw_path) = cmd_line.strip_prefix("ACTION_SYNC_NOW:") {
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
    if let Some(rest) = cmd_line.strip_prefix("ACTION_") {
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
                        vec![format!(
                            "ACTION_OK:{}:{clean}\n",
                            action.as_protocol_name()
                        )]
                    }
                    Err(err) => {
                        let clean = err.to_string().replace(['\r', '\n'], " ");
                        vec![format!(
                            "ACTION_ERR:{}:{clean}\n",
                            action.as_protocol_name()
                        )]
                    }
                };
            }
        }
    }
    Vec::new()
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
