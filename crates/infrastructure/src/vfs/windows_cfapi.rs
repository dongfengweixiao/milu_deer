//! Windows Cloud Files API (`CfApi`) + WinRT `StorageProviderSyncRootManager` engine.
//!
//! Operates **in-place** on each sync task's `pc_path` (unlike Linux FUSE3 which overlays a
//! virtual filesystem over a backing cache):
//! - Registers NTFS sync roots via `StorageProviderSyncRootManager::Register` (with graceful
//!   degradation on non-NTFS volumes or when OS registration is disabled in tests).
//! - Connects `CfConnectSyncRoot` callbacks (`FETCH_DATA`, `CANCEL_FETCH_DATA`,
//!   `NOTIFY_DEHYDRATE_COMPLETION`, `NOTIFY_DELETE_COMPLETION`, `NOTIFY_RENAME_COMPLETION`).
//! - Reconciles `SyncTask::sync_snapshot` entries in-place: creates zero-footprint placeholders
//!   for `CloudOnly` entries, converts local files to placeholders, and updates native
//!   `CfSetInSyncState` / `CfSetPinState` so Windows Explorer displays native OneDrive-style
//!   cloud/checkmark status badges and supports on-demand hydration & dehydration.

use crate::vfs::cloud_tree::CloudHydrator;
use milu_deer_domain::entities::{
    CloudState, FileSyncIndicator, SyncMode, SyncTask, SyncedEntryState, normalize_sync_path,
};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Cloud provider display identifier used in Windows `StorageProviderSyncRootManager`.
pub const SYNC_ROOT_PROVIDER_NAME: &str = "MiluDeer";
pub const SYNC_ROOT_PROVIDER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Fixed GUID identifying the Milu Deer Cloud Filter provider.
pub const SYNC_ROOT_PROVIDER_GUID_DATA1: u32 = 0xb4e1_c2a0;
pub const SYNC_ROOT_PROVIDER_GUID_DATA2: u16 = 0x7f3d;
pub const SYNC_ROOT_PROVIDER_GUID_DATA3: u16 = 0x4b58;
pub const SYNC_ROOT_PROVIDER_GUID_DATA4: [u8; 8] = [0x9a, 0x12, 0x1d, 0x6e, 0xf5, 0x00, 0x00, 0x00];

/// Custom property definition IDs shared between `StorageProviderSyncRootInfo` and the
/// Explorer `IStorageProviderItemPropertySource` COM extension (`integrations/windows/shell_ext`).
pub const CUSTOM_STATE_CONFLICT: u32 = 1;
pub const CUSTOM_STATE_PAUSED: u32 = 2;
pub const CUSTOM_STATE_IGNORED: u32 = 3;
pub const CUSTOM_STATE_ERROR: u32 = 4;
pub const CUSTOM_STATE_PENDING: u32 = 5;
pub const CUSTOM_STATE_SYNCING: u32 = 6;

/// Metadata for each custom state registered with Windows Explorer's "Status" column.
pub const CUSTOM_STATE_DEFINITIONS: &[(u32, &str)] = &[
    (CUSTOM_STATE_CONFLICT, "存在同步冲突"),
    (CUSTOM_STATE_PAUSED, "同步已暂停"),
    (CUSTOM_STATE_IGNORED, "已忽略"),
    (CUSTOM_STATE_ERROR, "同步失败"),
    (CUSTOM_STATE_PENDING, "等待同步"),
    (CUSTOM_STATE_SYNCING, "正在同步"),
];

/// Maps a domain [`FileSyncIndicator`] to a registered Windows custom state ID (if it is an
/// extended state beyond the native CfApi cloud/hydrated/pinned badges).
pub const fn custom_state_id_for_indicator(indicator: FileSyncIndicator) -> Option<u32> {
    match indicator {
        FileSyncIndicator::Conflict => Some(CUSTOM_STATE_CONFLICT),
        FileSyncIndicator::Paused => Some(CUSTOM_STATE_PAUSED),
        FileSyncIndicator::Ignored => Some(CUSTOM_STATE_IGNORED),
        FileSyncIndicator::Error => Some(CUSTOM_STATE_ERROR),
        FileSyncIndicator::Pending => Some(CUSTOM_STATE_PENDING),
        FileSyncIndicator::Syncing => Some(CUSTOM_STATE_SYNCING),
        _ => None,
    }
}

/// Formats a Windows `StorageProviderSyncRootManager` ID using the required 3-part
/// `<ProviderId>!<UserKey>!<AccountOrTaskId>` structure.
pub fn format_sync_root_id(user_key: &str, task_id: u64) -> String {
    let clean_user: String = user_key
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let user_part = if clean_user.is_empty() {
        "local".to_owned()
    } else {
        clean_user
    };
    format!("{SYNC_ROOT_PROVIDER_NAME}!{user_part}!task-{task_id}")
}

/// Converts a Unix timestamp (seconds since 1970-01-01) into a Windows `FILETIME`
/// (100-nanosecond intervals since 1601-01-01).
pub const fn unix_secs_to_win_filetime(unix_secs: i64) -> i64 {
    const WINDOWS_EPOCH_DIFF_SECS: i64 = 11_644_473_600;
    const TICKS_PER_SEC: i64 = 10_000_000;
    if unix_secs <= 0 {
        return 0;
    }
    unix_secs
        .saturating_add(WINDOWS_EPOCH_DIFF_SECS)
        .saturating_mul(TICKS_PER_SEC)
}

/// Encodes `(task_id, rel_path)` into a compact UTF-8 CfApi `FileIdentity` payload.
pub fn encode_placeholder_identity(task_id: u64, rel_path: &str) -> Vec<u8> {
    let norm = rel_path.trim().replace('\\', "/");
    let clean = norm.trim_matches('/');
    format!("{task_id}:{clean}").into_bytes()
}

/// Decodes a CfApi `FileIdentity` payload created by [`encode_placeholder_identity`].
pub fn decode_placeholder_identity(bytes: &[u8]) -> Option<(u64, String)> {
    let text = std::str::from_utf8(bytes).ok()?;
    let (id_str, rel) = text.split_once(':')?;
    let task_id = id_str.parse::<u64>().ok()?;
    let clean = rel.trim().replace('\\', "/").trim_matches('/').to_owned();
    if clean.is_empty() {
        return None;
    }
    Some((task_id, clean))
}

/// Resolves the current user identifier string used to scope sync root IDs & Named Pipes.
pub fn current_windows_user_key() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "default".into())
}

#[cfg(windows)]
struct ActiveCfConnection {
    connection_key: windows::Win32::Storage::CloudFilters::CF_CONNECTION_KEY,
    callback_ctx: *mut CfCallbackContext,
}

#[cfg(windows)]
unsafe impl Send for ActiveCfConnection {}

#[cfg(windows)]
impl Drop for ActiveCfConnection {
    fn drop(&mut self) {
        use windows::Win32::Storage::CloudFilters::CfDisconnectSyncRoot;
        unsafe {
            if !self.connection_key.is_invalid() {
                let _ = CfDisconnectSyncRoot(self.connection_key);
            }
            if !self.callback_ctx.is_null() {
                drop(Box::from_raw(self.callback_ctx));
                self.callback_ctx = std::ptr::null_mut();
            }
        }
    }
}

#[cfg(windows)]
struct CfCallbackContext {
    task_id: u64,
    sync_root_path: String,
    staging_dir: PathBuf,
    hydrator: Arc<dyn CloudHydrator>,
    pending_deletions: Arc<Mutex<BTreeSet<String>>>,
}

struct ActiveSyncRoot {
    task_id: u64,
    sync_root_id: String,
    pc_path: String,
    norm_pc_path: String,
    open_cloud: bool,
    mode: SyncMode,
    pending_deletions: Arc<Mutex<BTreeSet<String>>>,
    #[cfg(windows)]
    _connection: Option<ActiveCfConnection>,
}

/// Coordinates Windows Cloud Files API (`CfApi`) sync root registration, placeholder
/// lifecycle, on-demand hydration callbacks, and native Explorer status synchronization.
pub struct WindowsCfApiManager {
    staging_base_dir: PathBuf,
    hydrator: Arc<dyn CloudHydrator>,
    enable_os_registration: bool,
    user_key: String,
    roots: Mutex<HashMap<u64, ActiveSyncRoot>>,
}

impl WindowsCfApiManager {
    /// Creates a Windows CfApi manager.
    ///
    /// `staging_base_dir` is used only as a temporary download staging area during active
    /// `FETCH_DATA` hydration callbacks so `cldflt.sys` never encounters a sharing violation
    /// while streaming bytes into a locked placeholder.
    pub fn new(
        staging_base_dir: PathBuf,
        hydrator: Arc<dyn CloudHydrator>,
        enable_os_registration: bool,
    ) -> Self {
        Self {
            staging_base_dir,
            hydrator,
            enable_os_registration,
            user_key: current_windows_user_key(),
            roots: Mutex::new(HashMap::new()),
        }
    }

    /// Windows `CfApi` operates **in-place** on `task.pc_path`, so `effective_local_root`
    /// always returns `task.pc_path`.
    pub fn effective_local_root(&self, task: &SyncTask) -> String {
        task.pc_path.clone()
    }

    /// Synchronizes all registered Windows Sync Roots against the complete task list.
    pub fn sync_all_tasks(&self, tasks: &[SyncTask]) {
        let active_ids: BTreeSet<u64> = tasks.iter().map(|t| t.id).collect();
        let stale_ids: Vec<u64> = self
            .roots
            .lock()
            .map(|g| {
                g.keys()
                    .copied()
                    .filter(|id| !active_ids.contains(id))
                    .collect()
            })
            .unwrap_or_default();

        for id in stale_ids {
            self.deactivate_task(id, true);
        }

        for task in tasks {
            self.sync_task(task);
        }
    }

    /// Ensures `task` is registered and connected as a Windows CfApi Sync Root and reconciles
    /// its in-place placeholder/in-sync/pin states from `task.sync_snapshot`.
    pub fn sync_task(&self, task: &SyncTask) {
        let norm_path = normalize_sync_path(&task.pc_path);
        let is_cloud = task.mode == SyncMode::TwoWay && task.open_cloud;
        let sync_root_id = format_sync_root_id(&self.user_key, task.id);

        let needs_reregister = {
            let guard = self.roots.lock().unwrap_or_else(|e| e.into_inner());
            match guard.get(&task.id) {
                Some(existing)
                    if existing.norm_pc_path.eq_ignore_ascii_case(&norm_path)
                        && existing.open_cloud == is_cloud
                        && existing.mode == task.mode =>
                {
                    false
                }
                Some(_) => true,
                None => true,
            }
        };

        if needs_reregister {
            self.deactivate_task(task.id, true);
            let pending_deletions = Arc::new(Mutex::new(BTreeSet::new()));

            #[cfg(windows)]
            let connection = if self.enable_os_registration {
                self.register_and_connect_os(
                    task,
                    &sync_root_id,
                    is_cloud,
                    Arc::clone(&pending_deletions),
                )
            } else {
                None
            };

            let mut guard = self.roots.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(
                task.id,
                ActiveSyncRoot {
                    task_id: task.id,
                    sync_root_id,
                    pc_path: task.pc_path.clone(),
                    norm_pc_path: norm_path,
                    open_cloud: is_cloud,
                    mode: task.mode,
                    pending_deletions,
                    #[cfg(windows)]
                    _connection: connection,
                },
            );
        }

        #[cfg(windows)]
        if self.enable_os_registration {
            reconcile_task_placeholders(task);
        }
    }

    /// Disconnects and unregisters `task_id` from Windows Explorer Sync Roots.
    pub fn deactivate_task(&self, task_id: u64, unregister_sync_root: bool) {
        let removed = {
            let mut guard = self.roots.lock().unwrap_or_else(|e| e.into_inner());
            guard.remove(&task_id)
        };
        let Some(active) = removed else {
            return;
        };
        #[cfg(windows)]
        {
            let root_id = active.sync_root_id.clone();
            let root_path = active.pc_path.clone();
            // Drop CfConnection BEFORE unregistering sync root.
            drop(active);
            if self.enable_os_registration && unregister_sync_root {
                unregister_os_sync_root(&root_id, &root_path);
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (active, unregister_sync_root);
        }
    }

    /// Drains user-initiated deletions of `CloudOnly` placeholders recorded via CfApi callbacks.
    pub fn take_pending_cloud_deletions(&self, task_id: u64) -> BTreeSet<String> {
        self.roots
            .lock()
            .ok()
            .and_then(|g| {
                g.get(&task_id).map(|root| {
                    root.pending_deletions
                        .lock()
                        .map(|mut set| std::mem::take(&mut *set))
                        .unwrap_or_default()
                })
            })
            .unwrap_or_default()
    }

    /// Restores drained deletions if a sync cycle errored before propagating them.
    pub fn restore_pending_cloud_deletions(&self, task_id: u64, paths: BTreeSet<String>) {
        if paths.is_empty() {
            return;
        }
        if let Ok(g) = self.roots.lock() {
            if let Some(root) = g.get(&task_id) {
                if let Ok(mut set) = root.pending_deletions.lock() {
                    set.extend(paths);
                }
            }
        }
    }

    /// Resolves a user-visible path inside an on-demand (`TwoWay && open_cloud`) task into
    /// `(task_id, rel_path, task_pc_path)` for context-menu actions (`Hydrate`/`Dehydrate`/`Pin`/`Unpin`).
    pub fn resolve_abs_path(&self, abs_path: &str) -> Option<(u64, String, PathBuf)> {
        let norm = normalize_sync_path(abs_path);
        let guard = self.roots.lock().ok()?;
        let mut best: Option<(u64, String, PathBuf, usize)> = None;

        for root in guard.values() {
            if !root.open_cloud {
                continue;
            }
            if norm.eq_ignore_ascii_case(&root.norm_pc_path) {
                return Some((root.task_id, String::new(), PathBuf::from(&root.pc_path)));
            }
            let prefix_len = root.norm_pc_path.len();
            if norm.len() > prefix_len
                && norm.is_char_boundary(prefix_len)
                && norm[..prefix_len].eq_ignore_ascii_case(&root.norm_pc_path)
            {
                if let Some(rest) = norm[prefix_len..].strip_prefix('/') {
                    if best.as_ref().is_none_or(|b| prefix_len > b.3) {
                        best = Some((
                            root.task_id,
                            rest.to_owned(),
                            PathBuf::from(&root.pc_path),
                            prefix_len,
                        ));
                    }
                }
            }
        }

        best.map(|(id, rel, path, _)| (id, rel, path))
    }

    /// Resolves any tracked Windows sync root (regardless of `open_cloud`) to its `task_id`.
    pub fn resolve_any_task_id(&self, abs_path: &str) -> Option<u64> {
        let norm = normalize_sync_path(abs_path);
        let guard = self.roots.lock().ok()?;
        let mut best: Option<(u64, usize)> = None;

        for root in guard.values() {
            if norm.eq_ignore_ascii_case(&root.norm_pc_path) {
                return Some(root.task_id);
            }
            let prefix_len = root.norm_pc_path.len();
            if norm.len() > prefix_len
                && norm.is_char_boundary(prefix_len)
                && norm[..prefix_len].eq_ignore_ascii_case(&root.norm_pc_path)
                && norm[prefix_len..].starts_with('/')
                && best.as_ref().is_none_or(|b| prefix_len > b.1)
            {
                best = Some((root.task_id, prefix_len));
            }
        }

        best.map(|(id, _)| id)
    }

    /// Lists all tracked sync root descriptors `(task_id, sync_root_id, pc_path)` (diagnostic/test helper).
    pub fn tracked_roots(&self) -> Vec<(u64, String, String)> {
        self.roots
            .lock()
            .map(|g| {
                g.values()
                    .map(|r| (r.task_id, r.sync_root_id.clone(), r.pc_path.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    #[cfg(windows)]
    fn register_and_connect_os(
        &self,
        task: &SyncTask,
        sync_root_id: &str,
        is_cloud: bool,
        pending_deletions: Arc<Mutex<BTreeSet<String>>>,
    ) -> Option<ActiveCfConnection> {
        let root_path = Path::new(&task.pc_path);
        if !root_path.is_dir() {
            if let Err(err) = std::fs::create_dir_all(root_path) {
                tracing::warn!(
                    task_id = task.id,
                    path = %task.pc_path,
                    error = %err,
                    "Cannot create sync root folder for Windows CfApi registration"
                );
                return None;
            }
        }

        if !is_ntfs_volume(root_path) {
            tracing::warn!(
                task_id = task.id,
                path = %task.pc_path,
                "Skipping Windows CfApi Sync Root registration: volume is not NTFS"
            );
            return None;
        }

        if let Err(err) = register_os_sync_root(task, sync_root_id, is_cloud) {
            tracing::warn!(
                task_id = task.id,
                path = %task.pc_path,
                error = %err,
                "Windows StorageProviderSyncRootManager::Register failed; continuing without Explorer sync root"
            );
            return None;
        }

        let staging_dir = self
            .staging_base_dir
            .join(format!("win_hydrate_stage_{}", task.id));
        match connect_os_sync_root(
            task.id,
            &task.pc_path,
            staging_dir,
            Arc::clone(&self.hydrator),
            pending_deletions,
        ) {
            Ok(conn) => {
                tracing::info!(
                    task_id = task.id,
                    sync_root_id = %sync_root_id,
                    path = %task.pc_path,
                    open_cloud = is_cloud,
                    "Registered and connected Windows CfApi Sync Root"
                );
                Some(conn)
            }
            Err(err) => {
                tracing::warn!(
                    task_id = task.id,
                    path = %task.pc_path,
                    error = %err,
                    "CfConnectSyncRoot failed; sync root registered without active callback channel"
                );
                None
            }
        }
    }
}

impl Drop for WindowsCfApiManager {
    fn drop(&mut self) {
        // Disconnect CfApi connections cleanly on app exit while preserving registered
        // Sync Roots on disk so Explorer retains the folder structure (standard OneDrive behavior).
        if let Ok(mut guard) = self.roots.lock() {
            guard.clear();
        }
    }
}

/// Applies `CfSetInSyncState` to a single file or directory path on Windows (best-effort).
#[cfg(windows)]
pub fn set_path_in_sync_state(abs_path: &str, in_sync: bool) {
    use windows::Win32::Storage::CloudFilters::{
        CF_IN_SYNC_STATE_IN_SYNC, CF_IN_SYNC_STATE_NOT_IN_SYNC, CF_SET_IN_SYNC_FLAG_NONE,
        CfSetInSyncState,
    };

    let Ok(handle) = open_win32_handle_for_cf(Path::new(abs_path), false) else {
        return;
    };
    let state = if in_sync {
        CF_IN_SYNC_STATE_IN_SYNC
    } else {
        CF_IN_SYNC_STATE_NOT_IN_SYNC
    };
    unsafe {
        let _ = CfSetInSyncState(handle.raw(), state, CF_SET_IN_SYNC_FLAG_NONE, None);
    }
}

#[cfg(not(windows))]
pub fn set_path_in_sync_state(_abs_path: &str, _in_sync: bool) {}

// ============================================================================
// Windows OS CfApi & WinRT StorageProvider Implementation
// ============================================================================

#[cfg(windows)]
struct OwnedWinHandle(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl OwnedWinHandle {
    fn raw(&self) -> windows::Win32::Foundation::HANDLE {
        self.0
    }
}

#[cfg(windows)]
impl Drop for OwnedWinHandle {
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
fn open_win32_handle_for_cf(path: &Path, write_access: bool) -> windows::core::Result<OwnedWinHandle> {
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::core::PCWSTR;

    let wide = to_wide_null(&path.to_string_lossy());
    let access = if write_access {
        FILE_GENERIC_READ.0 | FILE_GENERIC_WRITE.0
    } else {
        FILE_GENERIC_READ.0
    };
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )?
    };
    Ok(OwnedWinHandle(handle))
}

#[cfg(windows)]
fn is_ntfs_volume(path: &Path) -> bool {
    use windows::Win32::Storage::FileSystem::{GetVolumeInformationW, GetVolumePathNameW};
    use windows::core::PCWSTR;

    let wide_path = to_wide_null(&path.to_string_lossy());
    let mut vol_root = [0u16; 260];
    let ok = unsafe { GetVolumePathNameW(PCWSTR(wide_path.as_ptr()), &mut vol_root).is_ok() };
    if !ok {
        return false;
    }
    let mut fs_name = [0u16; 64];
    let ok = unsafe {
        GetVolumeInformationW(
            PCWSTR(vol_root.as_ptr()),
            None,
            None,
            None,
            None,
            Some(&mut fs_name),
        )
        .is_ok()
    };
    if !ok {
        return false;
    }
    let len = fs_name.iter().position(|&c| c == 0).unwrap_or(fs_name.len());
    let name = String::from_utf16_lossy(&fs_name[..len]);
    name.eq_ignore_ascii_case("NTFS")
}

#[cfg(windows)]
fn ensure_com_initialized() {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

#[cfg(windows)]
fn resolve_provider_icon_resource() -> String {
    if let Ok(exe) = std::env::current_exe() {
        return format!("{},0", exe.display());
    }
    "%SystemRoot%\\system32\\imageres.dll,-1043".to_owned()
}

#[cfg(windows)]
fn register_os_sync_root(
    task: &SyncTask,
    sync_root_id: &str,
    is_cloud: bool,
) -> windows::core::Result<()> {
    use windows::Storage::Provider::{
        StorageProviderHardlinkPolicy, StorageProviderHydrationPolicy,
        StorageProviderHydrationPolicyModifier, StorageProviderInSyncPolicy,
        StorageProviderItemPropertyDefinition, StorageProviderPopulationPolicy,
        StorageProviderProtectionMode, StorageProviderSyncRootInfo, StorageProviderSyncRootManager,
    };
    use windows::Storage::StorageFolder;
    use windows::Storage::Streams::DataWriter;
    use windows::core::{GUID, HSTRING};

    ensure_com_initialized();

    let win_path = task.pc_path.replace('/', "\\");
    let folder = StorageFolder::GetFolderFromPathAsync(&HSTRING::from(&win_path))?.join()?;

    let info = StorageProviderSyncRootInfo::new()?;
    info.SetId(&HSTRING::from(sync_root_id))?;
    info.SetPath(&folder)?;

    let display_name = if task.name.trim().is_empty() {
        "Milu Deer".to_owned()
    } else {
        format!("Milu Deer - {}", task.name.trim())
    };
    info.SetDisplayNameResource(&HSTRING::from(display_name))?;
    info.SetIconResource(&HSTRING::from(resolve_provider_icon_resource()))?;
    info.SetVersion(&HSTRING::from(SYNC_ROOT_PROVIDER_VERSION))?;

    let writer = DataWriter::new()?;
    writer.WriteString(&HSTRING::from(sync_root_id))?;
    let context_buf = writer.DetachBuffer()?;
    info.SetContext(&context_buf)?;

    if is_cloud {
        info.SetHydrationPolicy(StorageProviderHydrationPolicy::Full)?;
        info.SetHydrationPolicyModifier(
            StorageProviderHydrationPolicyModifier::AutoDehydrationAllowed,
        )?;
        info.SetPopulationPolicy(StorageProviderPopulationPolicy::Full)?;
        info.SetAllowPinning(true)?;
    } else {
        info.SetHydrationPolicy(StorageProviderHydrationPolicy::AlwaysFull)?;
        info.SetHydrationPolicyModifier(StorageProviderHydrationPolicyModifier::None)?;
        info.SetPopulationPolicy(StorageProviderPopulationPolicy::AlwaysFull)?;
        info.SetAllowPinning(false)?;
    }

    info.SetInSyncPolicy(
        StorageProviderInSyncPolicy::FileCreationTime
            | StorageProviderInSyncPolicy::FileLastWriteTime
            | StorageProviderInSyncPolicy::DirectoryCreationTime,
    )?;
    info.SetHardlinkPolicy(StorageProviderHardlinkPolicy::None)?;
    info.SetShowSiblingsAsGroup(true)?;
    info.SetProtectionMode(StorageProviderProtectionMode::Unknown)?;
    let _ = info.SetProviderId(GUID::from_values(
        SYNC_ROOT_PROVIDER_GUID_DATA1,
        SYNC_ROOT_PROVIDER_GUID_DATA2,
        SYNC_ROOT_PROVIDER_GUID_DATA3,
        SYNC_ROOT_PROVIDER_GUID_DATA4,
    ));

    if let Ok(defs) = info.StorageProviderItemPropertyDefinitions() {
        for &(id, label) in CUSTOM_STATE_DEFINITIONS {
            if let Ok(def) = StorageProviderItemPropertyDefinition::new() {
                let _ = def.SetId(id as i32);
                let _ = def.SetDisplayNameResource(&HSTRING::from(label));
                let _ = defs.Append(&def);
            }
        }
    }

    StorageProviderSyncRootManager::Register(&info)
}

#[cfg(windows)]
fn unregister_os_sync_root(sync_root_id: &str, pc_path: &str) {
    use windows::Storage::Provider::StorageProviderSyncRootManager;
    use windows::Win32::Storage::CloudFilters::CfUnregisterSyncRoot;
    use windows::core::{HSTRING, PCWSTR};

    ensure_com_initialized();
    let _ = StorageProviderSyncRootManager::Unregister(&HSTRING::from(sync_root_id));
    let wide = to_wide_null(&pc_path.replace('/', "\\"));
    unsafe {
        let _ = CfUnregisterSyncRoot(PCWSTR(wide.as_ptr()));
    }
}

#[cfg(windows)]
fn connect_os_sync_root(
    task_id: u64,
    pc_path: &str,
    staging_dir: PathBuf,
    hydrator: Arc<dyn CloudHydrator>,
    pending_deletions: Arc<Mutex<BTreeSet<String>>>,
) -> windows::core::Result<ActiveCfConnection> {
    use windows::Win32::Storage::CloudFilters::{
        CF_CALLBACK_REGISTRATION, CF_CALLBACK_TYPE_CANCEL_FETCH_DATA, CF_CALLBACK_TYPE_FETCH_DATA,
        CF_CALLBACK_TYPE_NONE, CF_CALLBACK_TYPE_NOTIFY_DEHYDRATE_COMPLETION,
        CF_CALLBACK_TYPE_NOTIFY_DELETE_COMPLETION, CF_CALLBACK_TYPE_NOTIFY_RENAME_COMPLETION,
        CF_CONNECT_FLAG_BLOCK_SELF_IMPLICIT_HYDRATION, CF_CONNECT_FLAG_REQUIRE_FULL_FILE_PATH,
        CF_CONNECT_FLAG_REQUIRE_PROCESS_INFO, CfConnectSyncRoot,
    };
    use windows::core::PCWSTR;

    let ctx = Box::into_raw(Box::new(CfCallbackContext {
        task_id,
        sync_root_path: normalize_sync_path(pc_path),
        staging_dir,
        hydrator,
        pending_deletions,
    }));

    let callbacks = [
        CF_CALLBACK_REGISTRATION {
            Type: CF_CALLBACK_TYPE_FETCH_DATA,
            Callback: Some(cf_fetch_data_callback),
        },
        CF_CALLBACK_REGISTRATION {
            Type: CF_CALLBACK_TYPE_CANCEL_FETCH_DATA,
            Callback: Some(cf_cancel_fetch_data_callback),
        },
        CF_CALLBACK_REGISTRATION {
            Type: CF_CALLBACK_TYPE_NOTIFY_DEHYDRATE_COMPLETION,
            Callback: Some(cf_notify_dehydrate_completion_callback),
        },
        CF_CALLBACK_REGISTRATION {
            Type: CF_CALLBACK_TYPE_NOTIFY_DELETE_COMPLETION,
            Callback: Some(cf_notify_delete_completion_callback),
        },
        CF_CALLBACK_REGISTRATION {
            Type: CF_CALLBACK_TYPE_NOTIFY_RENAME_COMPLETION,
            Callback: Some(cf_notify_rename_completion_callback),
        },
        CF_CALLBACK_REGISTRATION {
            Type: CF_CALLBACK_TYPE_NONE,
            Callback: None,
        },
    ];

    let wide = to_wide_null(&pc_path.replace('/', "\\"));
    let connect_flags = CF_CONNECT_FLAG_REQUIRE_PROCESS_INFO
        | CF_CONNECT_FLAG_REQUIRE_FULL_FILE_PATH
        | CF_CONNECT_FLAG_BLOCK_SELF_IMPLICIT_HYDRATION;

    let key = unsafe {
        CfConnectSyncRoot(
            PCWSTR(wide.as_ptr()),
            callbacks.as_ptr(),
            Some(ctx as *const core::ffi::c_void),
            connect_flags,
        )
    };

    match key {
        Ok(connection_key) => Ok(ActiveCfConnection {
            connection_key,
            callback_ctx: ctx,
        }),
        Err(err) => {
            unsafe {
                drop(Box::from_raw(ctx));
            }
            Err(err)
        }
    }
}

#[cfg(windows)]
unsafe fn extract_rel_path_from_callback(
    info: &windows::Win32::Storage::CloudFilters::CF_CALLBACK_INFO,
    ctx: &CfCallbackContext,
) -> Option<String> {
    if !info.FileIdentity.is_null() && info.FileIdentityLength > 0 {
        let slice = unsafe {
            std::slice::from_raw_parts(
                info.FileIdentity as *const u8,
                info.FileIdentityLength as usize,
            )
        };
        if let Some((_tid, rel)) = decode_placeholder_identity(slice) {
            return Some(rel);
        }
    }
    if !info.NormalizedPath.is_null() {
        let norm_os = unsafe { info.NormalizedPath.to_string().ok()? };
        let norm = normalize_sync_path(&norm_os);
        let root_len = ctx.sync_root_path.len();
        if norm.len() > root_len
            && norm.is_char_boundary(root_len)
            && norm[..root_len].eq_ignore_ascii_case(&ctx.sync_root_path)
        {
            if let Some(rest) = norm[root_len..].strip_prefix('/') {
                return Some(rest.to_owned());
            }
        }
    }
    None
}

#[cfg(windows)]
unsafe fn send_transfer_data_error(
    info: &windows::Win32::Storage::CloudFilters::CF_CALLBACK_INFO,
    offset: i64,
    length: i64,
    ntstatus: i32,
) {
    use windows::Win32::Foundation::NTSTATUS;
    use windows::Win32::Storage::CloudFilters::{
        CF_OPERATION_INFO, CF_OPERATION_PARAMETERS, CF_OPERATION_PARAMETERS_0,
        CF_OPERATION_PARAMETERS_0_0, CF_OPERATION_TRANSFER_DATA_FLAG_NONE,
        CF_OPERATION_TYPE_TRANSFER_DATA, CfExecute,
    };

    let op_info = CF_OPERATION_INFO {
        StructSize: std::mem::size_of::<CF_OPERATION_INFO>() as u32,
        Type: CF_OPERATION_TYPE_TRANSFER_DATA,
        ConnectionKey: info.ConnectionKey,
        TransferKey: info.TransferKey,
        CorrelationVector: info.CorrelationVector,
        SyncStatus: std::ptr::null(),
        RequestKey: info.RequestKey,
    };
    let mut op_params = CF_OPERATION_PARAMETERS {
        ParamSize: std::mem::size_of::<CF_OPERATION_PARAMETERS>() as u32,
        Anonymous: CF_OPERATION_PARAMETERS_0 {
            TransferData: CF_OPERATION_PARAMETERS_0_0 {
                Flags: CF_OPERATION_TRANSFER_DATA_FLAG_NONE,
                CompletionStatus: NTSTATUS(ntstatus),
                Buffer: std::ptr::null(),
                Offset: offset,
                Length: length,
            },
        },
    };
    let _ = unsafe { CfExecute(&op_info, &mut op_params) };
}

#[cfg(windows)]
unsafe extern "system" fn cf_fetch_data_callback(
    callback_info: *const windows::Win32::Storage::CloudFilters::CF_CALLBACK_INFO,
    callback_params: *const windows::Win32::Storage::CloudFilters::CF_CALLBACK_PARAMETERS,
) {
    use std::io::{Read, Seek, SeekFrom};
    use windows::Win32::Foundation::NTSTATUS;
    use windows::Win32::Storage::CloudFilters::{
        CF_OPERATION_INFO, CF_OPERATION_PARAMETERS, CF_OPERATION_PARAMETERS_0,
        CF_OPERATION_PARAMETERS_0_0, CF_OPERATION_TRANSFER_DATA_FLAG_NONE,
        CF_OPERATION_TYPE_TRANSFER_DATA, CfExecute, CfReportProviderProgress,
    };

    const STATUS_CLOUD_FILE_UNSUCCESSFUL: i32 = 0xC000_CF07u32 as i32;
    const STATUS_CLOUD_FILE_ACCESS_DENIED: i32 = 0xC000_CF11u32 as i32;

    if callback_info.is_null() || callback_params.is_null() {
        return;
    }
    let info = unsafe { &*callback_info };
    let fetch = unsafe { (*callback_params).Anonymous.FetchData };
    if info.CallbackContext.is_null() {
        unsafe {
            send_transfer_data_error(
                info,
                fetch.RequiredFileOffset,
                fetch.RequiredLength,
                STATUS_CLOUD_FILE_UNSUCCESSFUL,
            );
        }
        return;
    }
    let ctx = unsafe { &*(info.CallbackContext as *const CfCallbackContext) };

    // Prevent Windows Search / Defender background scanners from accidentally hydrating files
    if !info.ProcessInfo.is_null() {
        let proc_info = unsafe { &*info.ProcessInfo };
        if crate::vfs::should_block_hydration_for_pid(proc_info.ProcessId) {
            tracing::debug!(
                pid = proc_info.ProcessId,
                task_id = ctx.task_id,
                "Blocked background indexer/AV hydration request in Windows CfApi"
            );
            unsafe {
                send_transfer_data_error(
                    info,
                    fetch.RequiredFileOffset,
                    fetch.RequiredLength,
                    STATUS_CLOUD_FILE_ACCESS_DENIED,
                );
            }
            return;
        }
    }

    let Some(rel_path) = (unsafe { extract_rel_path_from_callback(info, ctx) }) else {
        unsafe {
            send_transfer_data_error(
                info,
                fetch.RequiredFileOffset,
                fetch.RequiredLength,
                STATUS_CLOUD_FILE_UNSUCCESSFUL,
            );
        }
        return;
    };

    // Hydrate into a dedicated staging directory to avoid any sharing violation with cldflt.sys
    let _ = std::fs::create_dir_all(&ctx.staging_dir);
    if let Err(err) = ctx
        .hydrator
        .hydrate(ctx.task_id, &rel_path, &ctx.staging_dir)
    {
        tracing::warn!(
            task_id = ctx.task_id,
            rel_path = %rel_path,
            error = %err,
            "Windows CfApi on-demand hydration download failed"
        );
        unsafe {
            send_transfer_data_error(
                info,
                fetch.RequiredFileOffset,
                fetch.RequiredLength,
                STATUS_CLOUD_FILE_UNSUCCESSFUL,
            );
        }
        return;
    }

    let staged_file_path = ctx.staging_dir.join(rel_path.replace('/', "\\"));
    let Ok(mut file) = std::fs::File::open(&staged_file_path) else {
        unsafe {
            send_transfer_data_error(
                info,
                fetch.RequiredFileOffset,
                fetch.RequiredLength,
                STATUS_CLOUD_FILE_UNSUCCESSFUL,
            );
        }
        return;
    };

    let req_offset = fetch.RequiredFileOffset.max(0);
    let req_len = fetch.RequiredLength.max(0);
    if file.seek(SeekFrom::Start(req_offset as u64)).is_err() {
        let _ = std::fs::remove_file(&staged_file_path);
        unsafe {
            send_transfer_data_error(info, req_offset, req_len, STATUS_CLOUD_FILE_UNSUCCESSFUL);
        }
        return;
    }

    // Stream in 64 KiB (4096-byte aligned) chunks as required by CfExecute(TRANSFER_DATA)
    let mut buf = vec![0u8; 64 * 1024];
    let mut transferred: i64 = 0;
    while transferred < req_len {
        let remaining = (req_len - transferred) as usize;
        let to_read = remaining.min(buf.len());
        let n = match file.read(&mut buf[..to_read]) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => {
                unsafe {
                    send_transfer_data_error(
                        info,
                        req_offset + transferred,
                        req_len - transferred,
                        STATUS_CLOUD_FILE_UNSUCCESSFUL,
                    );
                }
                break;
            }
        };

        let op_info = CF_OPERATION_INFO {
            StructSize: std::mem::size_of::<CF_OPERATION_INFO>() as u32,
            Type: CF_OPERATION_TYPE_TRANSFER_DATA,
            ConnectionKey: info.ConnectionKey,
            TransferKey: info.TransferKey,
            CorrelationVector: info.CorrelationVector,
            SyncStatus: std::ptr::null(),
            RequestKey: info.RequestKey,
        };
        let mut op_params = CF_OPERATION_PARAMETERS {
            ParamSize: std::mem::size_of::<CF_OPERATION_PARAMETERS>() as u32,
            Anonymous: CF_OPERATION_PARAMETERS_0 {
                TransferData: CF_OPERATION_PARAMETERS_0_0 {
                    Flags: CF_OPERATION_TRANSFER_DATA_FLAG_NONE,
                    CompletionStatus: NTSTATUS(0),
                    Buffer: buf.as_ptr() as *const core::ffi::c_void,
                    Offset: req_offset + transferred,
                    Length: n as i64,
                },
            },
        };
        if unsafe { CfExecute(&op_info, &mut op_params) }.is_err() {
            break;
        }
        transferred += n as i64;
        unsafe {
            let _ = CfReportProviderProgress(
                info.ConnectionKey,
                info.TransferKey,
                req_len,
                transferred,
            );
        }
    }

    drop(file);
    let _ = std::fs::remove_file(&staged_file_path);
}

#[cfg(windows)]
unsafe extern "system" fn cf_cancel_fetch_data_callback(
    _callback_info: *const windows::Win32::Storage::CloudFilters::CF_CALLBACK_INFO,
    _callback_params: *const windows::Win32::Storage::CloudFilters::CF_CALLBACK_PARAMETERS,
) {
    // Future enhancement: cooperative cancellation token for long downloads.
}

#[cfg(windows)]
unsafe extern "system" fn cf_notify_dehydrate_completion_callback(
    callback_info: *const windows::Win32::Storage::CloudFilters::CF_CALLBACK_INFO,
    _callback_params: *const windows::Win32::Storage::CloudFilters::CF_CALLBACK_PARAMETERS,
) {
    if callback_info.is_null() {
        return;
    }
    let info = unsafe { &*callback_info };
    if info.CallbackContext.is_null() {
        return;
    }
    let ctx = unsafe { &*(info.CallbackContext as *const CfCallbackContext) };
    ctx.hydrator.notify_local_change(ctx.task_id);
}

#[cfg(windows)]
unsafe extern "system" fn cf_notify_delete_completion_callback(
    callback_info: *const windows::Win32::Storage::CloudFilters::CF_CALLBACK_INFO,
    _callback_params: *const windows::Win32::Storage::CloudFilters::CF_CALLBACK_PARAMETERS,
) {
    if callback_info.is_null() {
        return;
    }
    let info = unsafe { &*callback_info };
    if info.CallbackContext.is_null() {
        return;
    }
    let ctx = unsafe { &*(info.CallbackContext as *const CfCallbackContext) };
    if let Some(rel) = unsafe { extract_rel_path_from_callback(info, ctx) } {
        if let Ok(mut set) = ctx.pending_deletions.lock() {
            set.insert(rel);
        }
        ctx.hydrator.notify_local_change(ctx.task_id);
    }
}

#[cfg(windows)]
unsafe extern "system" fn cf_notify_rename_completion_callback(
    callback_info: *const windows::Win32::Storage::CloudFilters::CF_CALLBACK_INFO,
    _callback_params: *const windows::Win32::Storage::CloudFilters::CF_CALLBACK_PARAMETERS,
) {
    if callback_info.is_null() {
        return;
    }
    let info = unsafe { &*callback_info };
    if info.CallbackContext.is_null() {
        return;
    }
    let ctx = unsafe { &*(info.CallbackContext as *const CfCallbackContext) };
    ctx.hydrator.notify_local_change(ctx.task_id);
}

#[cfg(windows)]
fn reconcile_task_placeholders(task: &SyncTask) {
    let root_path = Path::new(&task.pc_path);
    if !root_path.is_dir() {
        return;
    }
    let is_cloud = task.mode == SyncMode::TwoWay && task.open_cloud;

    for entry in &task.sync_snapshot {
        let rel = entry.rel_path.trim().replace('\\', "/");
        let clean_rel = rel.trim_matches('/');
        if clean_rel.is_empty() {
            continue;
        }
        let rel_win = clean_rel.replace('/', "\\");
        let full_path = root_path.join(&rel_win);

        if entry.is_dir {
            if !full_path.exists() {
                let _ = std::fs::create_dir_all(&full_path);
            }
            if full_path.is_dir() {
                ensure_existing_entry_in_sync(&full_path, task.id, clean_rel, entry.cloud_state);
            }
            continue;
        }

        if is_cloud && entry.cloud_state == CloudState::CloudOnly {
            if full_path.exists() {
                dehydrate_existing_file(&full_path, task.id, clean_rel);
            } else {
                create_cloud_placeholder_file(root_path, task.id, clean_rel, entry);
            }
        } else if full_path.exists() {
            ensure_existing_entry_in_sync(&full_path, task.id, clean_rel, entry.cloud_state);
        }
    }
}

#[cfg(windows)]
fn create_cloud_placeholder_file(
    root_path: &Path,
    task_id: u64,
    clean_rel: &str,
    entry: &SyncedEntryState,
) {
    use windows::Win32::Storage::CloudFilters::{
        CF_CREATE_FLAG_NONE, CF_FS_METADATA, CF_PLACEHOLDER_CREATE_FLAG_MARK_IN_SYNC,
        CF_PLACEHOLDER_CREATE_INFO, CfCreatePlaceholders,
    };
    use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, FILE_BASIC_INFO};
    use windows::core::PCWSTR;

    let rel_win = clean_rel.replace('/', "\\");
    if let Some(parent) = root_path.join(&rel_win).parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let wide_root = to_wide_null(&root_path.to_string_lossy().replace('/', "\\"));
    let wide_rel = to_wide_null(&rel_win);
    let identity = encode_placeholder_identity(task_id, clean_rel);
    let win_time = unix_secs_to_win_filetime(entry.remote_mtime.max(entry.local_mtime));

    let mut placeholders = [CF_PLACEHOLDER_CREATE_INFO {
        RelativeFileName: PCWSTR(wide_rel.as_ptr()),
        FsMetadata: CF_FS_METADATA {
            BasicInfo: FILE_BASIC_INFO {
                CreationTime: win_time,
                LastAccessTime: win_time,
                LastWriteTime: win_time,
                ChangeTime: win_time,
                FileAttributes: FILE_ATTRIBUTE_NORMAL.0,
            },
            FileSize: entry.remote_size as i64,
        },
        FileIdentity: identity.as_ptr() as *const core::ffi::c_void,
        FileIdentityLength: identity.len() as u32,
        Flags: CF_PLACEHOLDER_CREATE_FLAG_MARK_IN_SYNC,
        Result: windows::core::HRESULT(0),
        CreateUsn: 0,
    }];

    let mut processed = 0u32;
    unsafe {
        let _ = CfCreatePlaceholders(
            PCWSTR(wide_root.as_ptr()),
            &mut placeholders,
            CF_CREATE_FLAG_NONE,
            Some(&mut processed),
        );
    }
}

#[cfg(windows)]
fn dehydrate_existing_file(full_path: &Path, task_id: u64, clean_rel: &str) {
    use windows::Win32::Storage::CloudFilters::{
        CF_CONVERT_FLAG_DEHYDRATE, CF_CONVERT_FLAG_MARK_IN_SYNC, CF_DEHYDRATE_FLAG_NONE,
        CF_PIN_STATE_UNPINNED, CF_SET_PIN_FLAG_NONE, CfConvertToPlaceholder,
        CfDehydratePlaceholder, CfSetPinState,
    };

    let Ok(handle) = open_win32_handle_for_cf(full_path, true) else {
        return;
    };
    let identity = encode_placeholder_identity(task_id, clean_rel);
    unsafe {
        let _ = CfSetPinState(
            handle.raw(),
            CF_PIN_STATE_UNPINNED,
            CF_SET_PIN_FLAG_NONE,
            None,
        );
        let convert_res = CfConvertToPlaceholder(
            handle.raw(),
            Some(identity.as_ptr() as *const core::ffi::c_void),
            identity.len() as u32,
            CF_CONVERT_FLAG_MARK_IN_SYNC | CF_CONVERT_FLAG_DEHYDRATE,
            None,
            None,
        );
        if convert_res.is_err() {
            // Already a placeholder -> dehydrate in-place
            let _ = CfDehydratePlaceholder(handle.raw(), 0, -1, CF_DEHYDRATE_FLAG_NONE, None);
        }
    }
}

#[cfg(windows)]
fn ensure_existing_entry_in_sync(
    full_path: &Path,
    task_id: u64,
    clean_rel: &str,
    cloud_state: CloudState,
) {
    use windows::Win32::Storage::CloudFilters::{
        CF_CONVERT_FLAG_MARK_IN_SYNC, CF_IN_SYNC_STATE_IN_SYNC, CF_PIN_STATE_PINNED,
        CF_PIN_STATE_UNSPECIFIED, CF_SET_IN_SYNC_FLAG_NONE, CF_SET_PIN_FLAG_NONE,
        CfConvertToPlaceholder, CfSetInSyncState, CfSetPinState,
    };

    let Ok(handle) = open_win32_handle_for_cf(full_path, true) else {
        return;
    };
    let identity = encode_placeholder_identity(task_id, clean_rel);
    unsafe {
        // Convert regular file/dir to placeholder if not already converted
        let _ = CfConvertToPlaceholder(
            handle.raw(),
            Some(identity.as_ptr() as *const core::ffi::c_void),
            identity.len() as u32,
            CF_CONVERT_FLAG_MARK_IN_SYNC,
            None,
            None,
        );
        let _ = CfSetInSyncState(
            handle.raw(),
            CF_IN_SYNC_STATE_IN_SYNC,
            CF_SET_IN_SYNC_FLAG_NONE,
            None,
        );
        let pin = match cloud_state {
            CloudState::Pinned => CF_PIN_STATE_PINNED,
            CloudState::Hydrated | CloudState::CloudOnly => CF_PIN_STATE_UNSPECIFIED,
        };
        let _ = CfSetPinState(handle.raw(), pin, CF_SET_PIN_FLAG_NONE, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use milu_deer_domain::entities::{FilterRule, TaskStatus};
    use milu_deer_domain::errors::DomainError;

    struct DummyHydrator;
    impl CloudHydrator for DummyHydrator {
        fn hydrate(
            &self,
            _task_id: u64,
            _rel_path: &str,
            _cache_root: &Path,
        ) -> Result<SyncedEntryState, DomainError> {
            Err(DomainError::NotFound("dummy".into()))
        }
        fn notify_local_change(&self, _task_id: u64) {}
    }

    fn make_task(id: u64, pc_path: &str, mode: SyncMode, open_cloud: bool) -> SyncTask {
        SyncTask {
            id,
            nas_acc_id: 1,
            name: format!("task-{id}"),
            address: "192.168.1.2".into(),
            conn_type: "lan".into(),
            mode,
            nas_path: "/vol1/1000/sync".into(),
            pc_path: pc_path.into(),
            status: TaskStatus::Completed,
            open_cloud,
            open_mirror: false,
            filter_rule: FilterRule::default(),
            selective_paths: Vec::new(),
            sync_snapshot: Vec::new(),
            total_items: 0,
            synced_items: 0,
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
    fn formats_sync_root_id_and_placeholder_identity_roundtrip() {
        assert_eq!(
            format_sync_root_id("Alice.Dev!", 42),
            "MiluDeer!AliceDev!task-42"
        );
        assert_eq!(format_sync_root_id("   ", 7), "MiluDeer!local!task-7");

        let encoded = encode_placeholder_identity(9, r"\docs\sub\report.pdf");
        assert_eq!(
            decode_placeholder_identity(&encoded),
            Some((9, "docs/sub/report.pdf".to_owned()))
        );
        assert_eq!(decode_placeholder_identity(b"invalid"), None);
    }

    #[test]
    fn converts_unix_epoch_to_windows_filetime() {
        assert_eq!(unix_secs_to_win_filetime(0), 0);
        // 1970-01-01T00:00:01Z
        assert_eq!(
            unix_secs_to_win_filetime(1),
            (11_644_473_600 + 1) * 10_000_000
        );
    }

    #[test]
    fn maps_extended_indicators_to_custom_state_ids() {
        assert_eq!(
            custom_state_id_for_indicator(FileSyncIndicator::Conflict),
            Some(CUSTOM_STATE_CONFLICT)
        );
        assert_eq!(
            custom_state_id_for_indicator(FileSyncIndicator::Paused),
            Some(CUSTOM_STATE_PAUSED)
        );
        assert_eq!(
            custom_state_id_for_indicator(FileSyncIndicator::Ignored),
            Some(CUSTOM_STATE_IGNORED)
        );
        assert_eq!(
            custom_state_id_for_indicator(FileSyncIndicator::Error),
            Some(CUSTOM_STATE_ERROR)
        );
        assert_eq!(
            custom_state_id_for_indicator(FileSyncIndicator::Synced),
            None
        );
        assert_eq!(
            custom_state_id_for_indicator(FileSyncIndicator::CloudOnly),
            None
        );
    }

    #[test]
    fn manager_operates_in_place_and_resolves_windows_paths_case_insensitively() {
        let mgr = WindowsCfApiManager::new(
            std::env::temp_dir().join("milu_cfapi_test_stage"),
            Arc::new(DummyHydrator),
            false,
        );
        let cloud_task = make_task(1, r"C:\Users\Alice\MiluCloud", SyncMode::TwoWay, true);
        let regular_task = make_task(2, r"C:\Users\Alice\MiluUpload", SyncMode::UploadOnly, false);

        // Windows CfApi always operates in-place on pc_path
        assert_eq!(mgr.effective_local_root(&cloud_task), cloud_task.pc_path);
        assert_eq!(mgr.effective_local_root(&regular_task), regular_task.pc_path);

        mgr.sync_all_tasks(&[cloud_task.clone(), regular_task.clone()]);
        assert_eq!(mgr.tracked_roots().len(), 2);

        // On-demand resolve_abs_path matches only open_cloud task, case-insensitively
        let resolved = mgr
            .resolve_abs_path(r"c:\users\alice\milucloud\Docs\Spec.pdf")
            .expect("should match on-demand cloud root");
        assert_eq!(resolved.0, 1);
        assert_eq!(resolved.1, "Docs/Spec.pdf");
        assert_eq!(resolved.2, PathBuf::from(r"C:\Users\Alice\MiluCloud"));
        assert!(mgr.resolve_abs_path(r"c:\users\alice\miluupload\a.txt").is_none());

        // resolve_any_task_id matches all sync roots (for Explorer Sync Now)
        assert_eq!(
            mgr.resolve_any_task_id(r"c:\users\alice\miluupload\a.txt"),
            Some(2)
        );

        // Pending deletions roundtrip
        let mut set = BTreeSet::new();
        set.insert("docs/old.txt".to_owned());
        mgr.restore_pending_cloud_deletions(1, set);
        let drained = mgr.take_pending_cloud_deletions(1);
        assert!(drained.contains("docs/old.txt"));
        assert!(mgr.take_pending_cloud_deletions(1).is_empty());

        // Deactivate removes tracked root
        mgr.deactivate_task(1, false);
        assert_eq!(mgr.tracked_roots().len(), 1);
    }
}
