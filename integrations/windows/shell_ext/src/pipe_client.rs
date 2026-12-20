//! Short-timeout Windows Named Pipe IPC client with root-prefix caching so Explorer's UI
//! thread never stalls when Milu Deer is closed or synchronizing large batches.

#[cfg(windows)]
use crate::protocol::{
    CustomStateResponse, RootPrefixCache, parse_cloud_path_line, parse_custom_state_line,
    parse_roots_summary_line,
};
#[cfg(windows)]
use std::sync::{Mutex, OnceLock};
#[cfg(windows)]
use std::time::Duration;

/// Maximum time Explorer's UI thread will wait for a Named Pipe instance (ms).
#[cfg(windows)]
const PIPE_WAIT_TIMEOUT_MS: u32 = 30;
/// Cache TTL for the list of active Milu Deer sync root folders.
#[cfg(windows)]
const ROOTS_CACHE_TTL: Duration = Duration::from_secs(3);

/// Resolves the per-user Named Pipe path matching `milu-deer-infrastructure`.
pub fn default_pipe_name() -> String {
    if let Ok(override_pipe) = std::env::var("MILU_DEER_STATUS_PIPE") {
        let trimmed = override_pipe.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "default".into());
    let clean: String = user
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let suffix = if clean.is_empty() { "default" } else { &clean };
    format!(r"\\.\pipe\milu-deer-file-status-{suffix}")
}

#[cfg(windows)]
fn roots_cache() -> &'static Mutex<RootPrefixCache> {
    static CACHE: OnceLock<Mutex<RootPrefixCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(RootPrefixCache::new(ROOTS_CACHE_TTL)))
}

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Sends a single newline-terminated command to the Milu Deer Named Pipe server and returns
/// the first response line. Returns `None` immediately when Milu Deer is not running.
#[cfg(windows)]
pub fn send_single_command(command: &str) -> Option<String> {
    use std::fs::OpenOptions;
    use std::io::{BufRead, BufReader, Write};
    use windows::Win32::System::Pipes::WaitNamedPipeW;
    use windows::core::PCWSTR;

    let pipe_name = default_pipe_name();
    let wide = to_wide_null(&pipe_name);
    let available = unsafe { WaitNamedPipeW(PCWSTR(wide.as_ptr()), PIPE_WAIT_TIMEOUT_MS).as_bool() };
    if !available {
        return None;
    }

    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&pipe_name)
        .ok()?;
    let mut writer = file.try_clone().ok()?;
    let payload = if command.ends_with('\n') {
        command.to_owned()
    } else {
        format!("{command}\n")
    };
    writer.write_all(payload.as_bytes()).ok()?;
    writer.flush().ok()?;

    let mut reader = BufReader::new(file);
    let mut line = String::new();
    let n = reader.read_line(&mut line).ok()?;
    if n == 0 { None } else { Some(line) }
}

/// Returns `true` if `path` falls inside any registered Milu Deer sync root (backed by a 3s cache).
#[cfg(windows)]
pub fn is_path_in_sync_root(path: &str) -> bool {
    let needs_refresh = roots_cache()
        .lock()
        .map(|c| c.is_stale())
        .unwrap_or(true);
    if needs_refresh {
        let fresh = send_single_command("GET_ROOTS_SUMMARY")
            .and_then(|line| parse_roots_summary_line(&line))
            .unwrap_or_default();
        if let Ok(mut guard) = roots_cache().lock() {
            guard.update(fresh);
        }
    }
    roots_cache()
        .lock()
        .map(|c| c.contains_path(path))
        .unwrap_or(false)
}

/// Queries the extended custom Explorer status property (`1..=6`) for `path`.
#[cfg(windows)]
pub fn query_custom_state(path: &str) -> Option<CustomStateResponse> {
    if !is_path_in_sync_root(path) {
        return None;
    }
    let reply = send_single_command(&format!("GET_CUSTOM_STATE:{path}"))?;
    parse_custom_state_line(&reply)
}

/// Queries whether `path` belongs to an active on-demand cloud sync (`open_cloud = true`) task.
#[cfg(windows)]
pub fn query_is_cloud_path(path: &str) -> bool {
    if !is_path_in_sync_root(path) {
        return false;
    }
    send_single_command(&format!("IS_CLOUD_PATH:{path}"))
        .and_then(|reply| parse_cloud_path_line(&reply))
        .unwrap_or(false)
}

/// Dispatches a context-menu action asynchronously on a background thread so Explorer's UI
/// thread returns immediately without blocking during downloads or sync cycles.
#[cfg(windows)]
pub fn dispatch_action_async(command_line: String) {
    let _ = std::thread::Builder::new()
        .name("milu-shell-action".into())
        .spawn(move || {
            let _ = send_single_command(&command_line);
        });
}
