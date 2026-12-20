use crate::entities::{
    CONFLICT_COPY_MARKER, CloudState, FilterRule, LEGACY_SYNC_TEMP_DIR_NAME, SYNC_TEMP_DIR_NAME,
    SyncMode, SyncTask, SyncedEntryState, TaskStatus, normalize_sync_path,
};
use std::collections::{BTreeMap, BTreeSet};

/// User-triggered on-demand cloud action invoked from a file manager context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CloudVfsAction {
    /// Download a cloud-only placeholder into local backing cache (`Hydrated`).
    Hydrate,
    /// Free local disk space by removing cached data and reverting to `CloudOnly`.
    Dehydrate,
    /// Mark entry as "always keep on this device" (`Pinned`) and hydrate if needed.
    Pin,
    /// Remove local pin (`Pinned` -> `Hydrated`).
    Unpin,
}

impl CloudVfsAction {
    pub fn as_protocol_name(&self) -> &'static str {
        match self {
            Self::Hydrate => "HYDRATE",
            Self::Dehydrate => "DEHYDRATE",
            Self::Pin => "PIN",
            Self::Unpin => "UNPIN",
        }
    }

    pub fn from_protocol_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_uppercase().as_str() {
            "HYDRATE" => Some(Self::Hydrate),
            "DEHYDRATE" => Some(Self::Dehydrate),
            "PIN" => Some(Self::Pin),
            "UNPIN" => Some(Self::Unpin),
            _ => None,
        }
    }
}

/// Visual status indicator shown by external file managers (e.g. KDE Dolphin, GNOME Nautilus)
/// for sync root folders and managed files/directories across all three sync modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileSyncIndicator {
    /// Root folder badge: Two-Way sync (standard).
    RootTwoWay,
    /// Root folder badge: Two-Way sync + On-Demand cloud sync (`open_cloud = true`).
    RootTwoWayCloud,
    /// Root folder badge: Download-Only sync (standard).
    RootDownloadOnly,
    /// Root folder badge: Download-Only sync + Mirror mode (`open_mirror = true`).
    RootDownloadMirror,
    /// Root folder badge: Upload-Only sync (standard).
    RootUploadOnly,
    /// Root folder badge: Upload-Only sync + Mirror mode (`open_mirror = true`).
    RootUploadMirror,
    /// File or directory is synchronized and available locally.
    Synced,
    /// File or directory is a zero-byte cloud placeholder (on-demand sync, not yet downloaded).
    CloudOnly,
    /// File or directory is pinned locally ("始终存储本地").
    Pinned,
    /// File or directory is actively uploading, downloading, or reconciling.
    Syncing,
    /// Local file or directory has pending changes awaiting the next sync cycle.
    Pending,
    /// Last sync attempt for this file or task failed.
    Error,
    /// File is a conflict copy (or locally diverged in download-only mode) or directory contains conflicts.
    Conflict,
    /// Owning sync task is currently paused.
    Paused,
    /// Excluded by task filter rules, outside selective sync paths, or retained local-only in non-mirror download mode.
    Ignored,
    /// Not managed by any active sync task (or internal staging directory).
    None,
}

impl FileSyncIndicator {
    /// Stable wire code exchanged over the file manager status IPC protocol.
    pub fn as_protocol_code(&self) -> &'static str {
        match self {
            Self::RootTwoWay => "ROOT_TWO_WAY",
            Self::RootTwoWayCloud => "ROOT_TWO_WAY_CLOUD",
            Self::RootDownloadOnly => "ROOT_DOWNLOAD_ONLY",
            Self::RootDownloadMirror => "ROOT_DOWNLOAD_MIRROR",
            Self::RootUploadOnly => "ROOT_UPLOAD_ONLY",
            Self::RootUploadMirror => "ROOT_UPLOAD_MIRROR",
            Self::Synced => "OK",
            Self::CloudOnly => "CLOUD",
            Self::Pinned => "PINNED",
            Self::Syncing => "SYNC",
            Self::Pending => "PENDING",
            Self::Error => "ERROR",
            Self::Conflict => "CONFLICT",
            Self::Paused => "PAUSED",
            Self::Ignored => "IGNORE",
            Self::None => "NOP",
        }
    }

    pub fn from_protocol_code(code: &str) -> Self {
        match code.trim().to_ascii_uppercase().as_str() {
            "ROOT_TWO_WAY" => Self::RootTwoWay,
            "ROOT_TWO_WAY_CLOUD" => Self::RootTwoWayCloud,
            "ROOT_DOWNLOAD_ONLY" => Self::RootDownloadOnly,
            "ROOT_DOWNLOAD_MIRROR" => Self::RootDownloadMirror,
            "ROOT_UPLOAD_ONLY" => Self::RootUploadOnly,
            "ROOT_UPLOAD_MIRROR" => Self::RootUploadMirror,
            "OK" => Self::Synced,
            "CLOUD" => Self::CloudOnly,
            "PINNED" => Self::Pinned,
            "SYNC" => Self::Syncing,
            "PENDING" => Self::Pending,
            "ERROR" => Self::Error,
            "CONFLICT" => Self::Conflict,
            "PAUSED" => Self::Paused,
            "IGNORE" => Self::Ignored,
            _ => Self::None,
        }
    }
}

/// Formats a list of overlay indicators into the wire protocol code list (e.g. `OK`,
/// `ROOT_TWO_WAY_CLOUD,SYNC`, or `NOP`).
pub fn format_overlay_codes(overlays: &[FileSyncIndicator]) -> String {
    let mut codes = Vec::with_capacity(overlays.len());
    for ind in overlays {
        if *ind != FileSyncIndicator::None {
            let code = ind.as_protocol_code();
            if !codes.contains(&code) {
                codes.push(code);
            }
        }
    }
    if codes.is_empty() {
        "NOP".to_owned()
    } else {
        codes.join(",")
    }
}

/// Lightweight local filesystem probe passed into domain status resolution
/// (keeps `milu-deer-domain` strictly free of filesystem I/O).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalPathProbe {
    pub exists: bool,
    pub is_dir: bool,
    pub size: u64,
    pub mtime: i64,
}

/// Live per-task state maintained for resolving file manager overlay badges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskOverlayState {
    pub task_id: u64,
    pub pc_path: String,
    pub mode: SyncMode,
    pub open_cloud: bool,
    pub open_mirror: bool,
    pub status: TaskStatus,
    pub filter_rule: FilterRule,
    pub selective_paths: Vec<String>,
    pub synced_entries: BTreeMap<String, SyncedEntryState>,
    pub syncing_paths: BTreeSet<String>,
    pub error_paths: BTreeSet<String>,
    pub conflict_paths: BTreeSet<String>,
}

impl TaskOverlayState {
    pub fn from_task(task: &SyncTask) -> Self {
        let mut synced_entries = BTreeMap::new();
        let mut conflict_paths = BTreeSet::new();
        for entry in &task.sync_snapshot {
            let rel = normalize_rel_path(&entry.rel_path);
            if rel.is_empty() {
                continue;
            }
            if !entry.is_dir && is_conflict_copy_path(&rel) {
                conflict_paths.insert(rel.clone());
            }
            synced_entries.insert(rel, entry.clone());
        }

        Self {
            task_id: task.id,
            pc_path: normalize_sync_path(&task.pc_path),
            mode: task.mode,
            open_cloud: task.open_cloud,
            open_mirror: task.open_mirror,
            status: task.status,
            filter_rule: task.filter_rule.clone(),
            selective_paths: task.selective_paths.clone(),
            synced_entries,
            syncing_paths: BTreeSet::new(),
            error_paths: BTreeSet::new(),
            conflict_paths,
        }
    }

    /// Returns the distinct root-folder mode indicator for this task's sync mode & options.
    pub fn root_mode_indicator(&self) -> FileSyncIndicator {
        match (self.mode, self.open_cloud, self.open_mirror) {
            (SyncMode::TwoWay, false, _) => FileSyncIndicator::RootTwoWay,
            (SyncMode::TwoWay, true, _) => FileSyncIndicator::RootTwoWayCloud,
            (SyncMode::DownloadOnly, _, false) => FileSyncIndicator::RootDownloadOnly,
            (SyncMode::DownloadOnly, _, true) => FileSyncIndicator::RootDownloadMirror,
            (SyncMode::UploadOnly, _, false) => FileSyncIndicator::RootUploadOnly,
            (SyncMode::UploadOnly, _, true) => FileSyncIndicator::RootUploadMirror,
        }
    }
}

/// Diff returned when updating tasks in [`FileStatusIndex`] so IPC servers can
/// broadcast `REGISTER_PATH`, `UNREGISTER_PATH`, and `UPDATE_VIEW` events.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TaskIndexChanges {
    pub registered_roots: Vec<String>,
    pub unregistered_roots: Vec<String>,
    pub refresh_roots: Vec<String>,
}

/// Pure domain index tracking two-way sync tasks and resolving overlay badges
/// for any queried local path.
#[derive(Debug, Default, Clone)]
pub struct FileStatusIndex {
    tasks: BTreeMap<u64, TaskOverlayState>,
}

impl FileStatusIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the entire index from a full list of persisted tasks (tracks all 3 sync modes).
    pub fn replace_all_tasks(&mut self, tasks: &[SyncTask]) -> TaskIndexChanges {
        let old_roots: BTreeSet<String> = self.tasks.values().map(|t| t.pc_path.clone()).collect();
        self.tasks.clear();

        for task in tasks {
            self.tasks.insert(task.id, TaskOverlayState::from_task(task));
        }

        let new_roots: BTreeSet<String> = self.tasks.values().map(|t| t.pc_path.clone()).collect();
        let registered_roots = new_roots.difference(&old_roots).cloned().collect();
        let unregistered_roots = old_roots.difference(&new_roots).cloned().collect();
        let refresh_roots = new_roots.into_iter().collect();

        TaskIndexChanges {
            registered_roots,
            unregistered_roots,
            refresh_roots,
        }
    }

    /// Inserts or updates a task across all sync modes (`TwoWay`, `DownloadOnly`, `UploadOnly`).
    pub fn upsert_task(&mut self, task: &SyncTask) -> TaskIndexChanges {
        let mut changes = TaskIndexChanges::default();
        let prev = self.tasks.get(&task.id).cloned();

        let mut next = TaskOverlayState::from_task(task);
        if let Some(old) = prev {
            if old.pc_path != next.pc_path {
                changes.unregistered_roots.push(old.pc_path);
                changes.registered_roots.push(next.pc_path.clone());
            } else if task.status == TaskStatus::Syncing {
                // Preserve in-flight transfer markers while a cycle is still running
                next.syncing_paths = old.syncing_paths;
                next.error_paths = old.error_paths;
                next.conflict_paths.extend(old.conflict_paths);
            } else if task.status == TaskStatus::SegmentCompleted
                || is_task_error_status(task.status)
            {
                // Keep per-file error markers after a cycle ends with errors
                next.error_paths = old.error_paths;
                next.conflict_paths.extend(old.conflict_paths);
            }
        } else {
            changes.registered_roots.push(next.pc_path.clone());
        }

        changes.refresh_roots.push(next.pc_path.clone());
        self.tasks.insert(task.id, next);
        changes
    }

    /// Removes a deleted task from the index, returning its root path if it was tracked.
    pub fn remove_task(&mut self, task_id: u64) -> Option<String> {
        self.tasks.remove(&task_id).map(|t| t.pc_path)
    }

    /// Clears transient per-file error/syncing markers when a new two-way sync cycle begins.
    pub fn begin_sync_cycle(&mut self, task_id: u64) -> Option<String> {
        let state = self.tasks.get_mut(&task_id)?;
        state.syncing_paths.clear();
        state.error_paths.clear();
        Some(state.pc_path.clone())
    }

    /// Marks a relative path as actively syncing and returns its normalized absolute path.
    pub fn mark_path_syncing(&mut self, task_id: u64, rel_path: &str) -> Option<String> {
        let state = self.tasks.get_mut(&task_id)?;
        let rel = normalize_rel_path(rel_path);
        if rel.is_empty() {
            return Some(state.pc_path.clone());
        }
        state.error_paths.remove(&rel);
        state.syncing_paths.insert(rel.clone());
        Some(join_normalized(&state.pc_path, &rel))
    }

    /// Marks a relative path as finished syncing and returns its normalized absolute path.
    pub fn mark_path_synced(
        &mut self,
        task_id: u64,
        rel_path: &str,
        entry: Option<SyncedEntryState>,
    ) -> Option<String> {
        let state = self.tasks.get_mut(&task_id)?;
        let rel = normalize_rel_path(rel_path);
        if rel.is_empty() {
            return Some(state.pc_path.clone());
        }
        state.syncing_paths.remove(&rel);
        state.error_paths.remove(&rel);
        if let Some(snap) = entry {
            if !snap.is_dir && is_conflict_copy_path(&rel) {
                state.conflict_paths.insert(rel.clone());
            }
            state.synced_entries.insert(rel.clone(), snap);
        }
        Some(join_normalized(&state.pc_path, &rel))
    }

    /// Marks a relative path as having failed synchronization and returns its normalized absolute path.
    pub fn mark_path_error(&mut self, task_id: u64, rel_path: &str) -> Option<String> {
        let state = self.tasks.get_mut(&task_id)?;
        let rel = normalize_rel_path(rel_path);
        if rel.is_empty() {
            return Some(state.pc_path.clone());
        }
        state.syncing_paths.remove(&rel);
        state.error_paths.insert(rel.clone());
        Some(join_normalized(&state.pc_path, &rel))
    }

    /// Marks a relative path as a conflict copy and returns its normalized absolute path.
    pub fn mark_path_conflict(&mut self, task_id: u64, rel_path: &str) -> Option<String> {
        let state = self.tasks.get_mut(&task_id)?;
        let rel = normalize_rel_path(rel_path);
        if rel.is_empty() {
            return Some(state.pc_path.clone());
        }
        state.conflict_paths.insert(rel.clone());
        Some(join_normalized(&state.pc_path, &rel))
    }

    /// Returns all currently registered sync root paths across all sync modes.
    pub fn registered_roots(&self) -> Vec<String> {
        self.tasks.values().map(|t| t.pc_path.clone()).collect()
    }

    /// Returns true if `abs_path` belongs to a tracked `TwoWay` task with `open_cloud = true`.
    pub fn is_on_demand_path(&self, abs_path: &str) -> bool {
        let norm_path = normalize_sync_path(abs_path);
        self.find_matching_task(&norm_path)
            .is_some_and(|(task, _)| task.mode == SyncMode::TwoWay && task.open_cloud)
    }

    /// Returns the owning sync task ID if `abs_path` equals or falls inside any tracked sync root.
    pub fn find_task_id_for_path(&self, abs_path: &str) -> Option<u64> {
        let norm_path = normalize_sync_path(abs_path);
        self.find_matching_task(&norm_path).map(|(task, _)| task.task_id)
    }

    /// Resolves the ordered list of overlay indicators for `abs_path`.
    ///
    /// - For a **sync root directory** (`pc_path`), always returns its distinct mode badge
    ///   (`RootTwoWay`, `RootTwoWayCloud`, `RootDownloadOnly`, `RootDownloadMirror`,
    ///   `RootUploadOnly`, `RootUploadMirror`), plus a secondary live state badge when
    ///   actively `Syncing`, `Error`, `Conflict`, `Paused`, or `Pending`.
    /// - For a **child file or subdirectory**, returns a single live status indicator
    ///   (or an empty list if unmanaged).
    pub fn resolve_path_overlays(
        &self,
        abs_path: &str,
        probe: Option<LocalPathProbe>,
    ) -> Vec<FileSyncIndicator> {
        let norm_path = normalize_sync_path(abs_path);
        let Some((task, rel_path)) = self.find_matching_task(&norm_path) else {
            return Vec::new();
        };

        if rel_path.is_empty() {
            let mut overlays = vec![task.root_mode_indicator()];
            let live_state = resolve_root_status(task);
            if !matches!(
                live_state,
                FileSyncIndicator::Synced | FileSyncIndicator::None
            ) {
                overlays.push(live_state);
            }
            return overlays;
        }

        let status = self.resolve_child_path(task, &rel_path, probe);
        if status == FileSyncIndicator::None {
            Vec::new()
        } else {
            vec![status]
        }
    }

    /// Resolves the primary [`FileSyncIndicator`] for `abs_path` using current task states
    /// and an optional local filesystem metadata probe.
    pub fn resolve_path(
        &self,
        abs_path: &str,
        probe: Option<LocalPathProbe>,
    ) -> FileSyncIndicator {
        let norm_path = normalize_sync_path(abs_path);
        let Some((task, rel_path)) = self.find_matching_task(&norm_path) else {
            return FileSyncIndicator::None;
        };

        if rel_path.is_empty() {
            return resolve_root_status(task);
        }

        self.resolve_child_path(task, &rel_path, probe)
    }

    fn resolve_child_path(
        &self,
        task: &TaskOverlayState,
        rel_path: &str,
        probe: Option<LocalPathProbe>,
    ) -> FileSyncIndicator {
        // Never show badges on Milu Deer internal atomic staging directories
        if is_internal_temp_path(rel_path) {
            return FileSyncIndicator::None;
        }

        let is_dir = probe
            .map(|p| p.is_dir)
            .or_else(|| lookup_synced_entry(task, rel_path).map(|e| e.is_dir))
            .unwrap_or(false);
        let file_size = probe.map(|p| p.size).unwrap_or(0);

        if task.filter_rule.should_exclude(rel_path, is_dir, file_size)
            || !matches_selective(rel_path, &task.selective_paths)
        {
            return FileSyncIndicator::Ignored;
        }

        if task.status == TaskStatus::Paused {
            return FileSyncIndicator::Paused;
        }

        if is_dir {
            resolve_dir_status(task, rel_path)
        } else {
            resolve_file_status(task, rel_path, probe)
        }
    }

    fn find_matching_task<'a>(&'a self, norm_path: &str) -> Option<(&'a TaskOverlayState, String)> {
        let mut best: Option<(&'a TaskOverlayState, String)> = None;
        for task in self.tasks.values() {
            if paths_equal(norm_path, &task.pc_path) {
                return Some((task, String::new()));
            }
            if let Some(rest) = strip_path_prefix(norm_path, &task.pc_path) {
                let replace = best
                    .as_ref()
                    .is_none_or(|(prev, _)| task.pc_path.len() > prev.pc_path.len());
                if replace {
                    best = Some((task, rest.to_owned()));
                }
            }
        }
        best
    }
}

fn resolve_root_status(task: &TaskOverlayState) -> FileSyncIndicator {
    if task.status == TaskStatus::Paused {
        return FileSyncIndicator::Paused;
    }
    if task.status == TaskStatus::Syncing || !task.syncing_paths.is_empty() {
        return FileSyncIndicator::Syncing;
    }
    if is_task_error_status(task.status) || !task.error_paths.is_empty() {
        return FileSyncIndicator::Error;
    }
    if !task.conflict_paths.is_empty() {
        return FileSyncIndicator::Conflict;
    }
    if task.status == TaskStatus::Completed
        || (task.status == TaskStatus::Idle && !task.synced_entries.is_empty())
    {
        return FileSyncIndicator::Synced;
    }
    FileSyncIndicator::Pending
}

fn resolve_dir_status(task: &TaskOverlayState, rel: &str) -> FileSyncIndicator {
    let ci = is_windows_style_path(&task.pc_path);
    if has_self_or_descendant(&task.syncing_paths, rel, ci) {
        return FileSyncIndicator::Syncing;
    }
    if has_self_or_descendant(&task.error_paths, rel, ci) {
        return FileSyncIndicator::Error;
    }
    if has_self_or_descendant(&task.conflict_paths, rel, ci) {
        return FileSyncIndicator::Conflict;
    }
    if lookup_synced_entry(task, rel).is_some() {
        if is_task_error_status(task.status) && task.status != TaskStatus::SegmentCompleted {
            return FileSyncIndicator::Error;
        }
        if task.open_cloud {
            let prefix = format!("{rel}/");
            let mut total_files = 0usize;
            let mut cloud_only_files = 0usize;
            let mut pinned_files = 0usize;
            for (k, entry) in &task.synced_entries {
                let matches_prefix = if ci {
                    k.len() > prefix.len()
                        && k.is_char_boundary(prefix.len())
                        && k[..prefix.len()].eq_ignore_ascii_case(&prefix)
                } else {
                    k.starts_with(&prefix)
                };
                if !matches_prefix {
                    continue;
                }
                if !entry.is_dir {
                    total_files += 1;
                    match entry.cloud_state {
                        CloudState::CloudOnly => cloud_only_files += 1,
                        CloudState::Pinned => pinned_files += 1,
                        CloudState::Hydrated => {}
                    }
                }
            }
            if total_files > 0 {
                if cloud_only_files == total_files {
                    return FileSyncIndicator::CloudOnly;
                }
                if pinned_files == total_files {
                    return FileSyncIndicator::Pinned;
                }
            }
        }
        return FileSyncIndicator::Synced;
    }
    if task.status == TaskStatus::Syncing {
        return FileSyncIndicator::Syncing;
    }
    if is_task_error_status(task.status) {
        return FileSyncIndicator::Error;
    }
    if task.mode == SyncMode::DownloadOnly && !task.open_mirror {
        // Local-only directory in non-mirror DownloadOnly mode is retained locally without syncing
        return FileSyncIndicator::Ignored;
    }
    FileSyncIndicator::Pending
}

fn resolve_file_status(
    task: &TaskOverlayState,
    rel: &str,
    probe: Option<LocalPathProbe>,
) -> FileSyncIndicator {
    let ci = is_windows_style_path(&task.pc_path);
    if set_contains_path(&task.syncing_paths, rel, ci) {
        return FileSyncIndicator::Syncing;
    }
    if set_contains_path(&task.error_paths, rel, ci) {
        return FileSyncIndicator::Error;
    }
    if set_contains_path(&task.conflict_paths, rel, ci) || is_conflict_copy_path(rel) {
        return FileSyncIndicator::Conflict;
    }
    if let Some(snap) = lookup_synced_entry(task, rel) {
        if task.mode == SyncMode::TwoWay
            && task.open_cloud
            && snap.cloud_state == CloudState::CloudOnly
        {
            return FileSyncIndicator::CloudOnly;
        }
        if let Some(p) = probe {
            if p.exists && !p.is_dir {
                let modified = p.size != snap.local_size || (p.mtime - snap.local_mtime).abs() > 1;
                if modified {
                    if task.mode == SyncMode::DownloadOnly && !task.open_mirror {
                        // Locally edited downloaded file: won't be uploaded in non-mirror download mode
                        return FileSyncIndicator::Conflict;
                    }
                    return if task.status == TaskStatus::Syncing {
                        FileSyncIndicator::Syncing
                    } else {
                        FileSyncIndicator::Pending
                    };
                }
            }
        }
        return if task.mode == SyncMode::TwoWay
            && task.open_cloud
            && snap.cloud_state == CloudState::Pinned
        {
            FileSyncIndicator::Pinned
        } else {
            FileSyncIndicator::Synced
        };
    }

    if task.status == TaskStatus::Syncing {
        return FileSyncIndicator::Syncing;
    }
    if is_task_error_status(task.status) {
        return FileSyncIndicator::Error;
    }
    if task.mode == SyncMode::DownloadOnly && !task.open_mirror {
        // Local-only file in non-mirror DownloadOnly mode is retained locally without syncing
        return FileSyncIndicator::Ignored;
    }
    FileSyncIndicator::Pending
}

fn is_task_error_status(status: TaskStatus) -> bool {
    matches!(
        status,
        TaskStatus::Failed
            | TaskStatus::SegmentCompleted
            | TaskStatus::Error
            | TaskStatus::AccountError
            | TaskStatus::FailedLocalDir
            | TaskStatus::FailedNasDir
            | TaskStatus::VersionIncorrect
            | TaskStatus::NasNoAclSupport
            | TaskStatus::NasNoPerm
            | TaskStatus::NasFileNotExists
            | TaskStatus::SecurityCodeError
    )
}

fn is_windows_style_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
        || path.starts_with("//")
}

fn paths_equal(a: &str, b: &str) -> bool {
    if is_windows_style_path(a) || is_windows_style_path(b) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

fn lookup_synced_entry<'a>(task: &'a TaskOverlayState, rel: &str) -> Option<&'a SyncedEntryState> {
    if let Some(exact) = task.synced_entries.get(rel) {
        return Some(exact);
    }
    if is_windows_style_path(&task.pc_path) {
        return task
            .synced_entries
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(rel))
            .map(|(_, v)| v);
    }
    None
}

fn set_contains_path(set: &BTreeSet<String>, rel: &str, case_insensitive: bool) -> bool {
    if set.contains(rel) {
        return true;
    }
    if case_insensitive {
        return set.iter().any(|item| item.eq_ignore_ascii_case(rel));
    }
    false
}

fn has_self_or_descendant(set: &BTreeSet<String>, rel: &str, case_insensitive: bool) -> bool {
    if set_contains_path(set, rel, case_insensitive) {
        return true;
    }
    let prefix = format!("{rel}/");
    if case_insensitive {
        return set.iter().any(|candidate| {
            candidate.len() > prefix.len()
                && candidate.is_char_boundary(prefix.len())
                && candidate[..prefix.len()].eq_ignore_ascii_case(&prefix)
        });
    }
    set.range(prefix.clone()..)
        .next()
        .is_some_and(|candidate| candidate.starts_with(&prefix))
}

fn is_internal_temp_path(rel: &str) -> bool {
    rel.split('/')
        .any(|seg| seg == SYNC_TEMP_DIR_NAME || seg == LEGACY_SYNC_TEMP_DIR_NAME)
}

fn is_conflict_copy_path(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.contains(CONFLICT_COPY_MARKER)
}

fn matches_selective(rel: &str, selective_paths: &[String]) -> bool {
    if selective_paths.is_empty() {
        return true;
    }
    selective_paths.iter().any(|allowed| {
        let clean = normalize_rel_path(allowed);
        clean.is_empty()
            || rel == clean
            || rel.starts_with(&format!("{clean}/"))
            || clean.starts_with(&format!("{rel}/"))
    })
}

fn normalize_rel_path(rel: &str) -> String {
    rel.trim()
        .replace('\\', "/")
        .trim_matches('/')
        .to_owned()
}

fn strip_path_prefix<'a>(path: &'a str, root: &str) -> Option<&'a str> {
    if root == "/" {
        return path.strip_prefix('/').filter(|s| !s.is_empty());
    }
    if is_windows_style_path(path) || is_windows_style_path(root) {
        if path.len() <= root.len() || !path.is_char_boundary(root.len()) {
            return None;
        }
        if !path[..root.len()].eq_ignore_ascii_case(root) {
            return None;
        }
        return path[root.len()..]
            .strip_prefix('/')
            .filter(|s| !s.is_empty());
    }
    path.strip_prefix(root)
        .and_then(|rest| rest.strip_prefix('/'))
        .filter(|s| !s.is_empty())
}

fn join_normalized(root: &str, rel: &str) -> String {
    let clean_root = root.trim_end_matches('/');
    let clean_rel = rel.trim_start_matches('/');
    if clean_rel.is_empty() {
        if clean_root.is_empty() {
            "/".to_owned()
        } else {
            clean_root.to_owned()
        }
    } else if clean_root.is_empty() {
        format!("/{clean_rel}")
    } else {
        format!("{clean_root}/{clean_rel}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_two_way_task(id: u64, pc_path: &str, status: TaskStatus) -> SyncTask {
        SyncTask {
            id,
            nas_acc_id: 1,
            name: format!("task-{id}"),
            address: "192.168.1.10".into(),
            conn_type: "lan".into(),
            mode: SyncMode::TwoWay,
            nas_path: "/vol1/1000/sync".into(),
            pc_path: pc_path.into(),
            status,
            open_cloud: false,
            open_mirror: false,
            filter_rule: FilterRule::default(),
            selective_paths: Vec::new(),
            sync_snapshot: vec![
                SyncedEntryState {
                    rel_path: "docs".into(),
                    is_dir: true,
                    local_size: 0,
                    local_mtime: 100,
                    local_blake3: String::new(),
                    remote_size: 0,
                    remote_mtime: 100,
                    cloud_state: CloudState::Hydrated,
                },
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
            ],
            total_items: 2,
            synced_items: 2,
            error_items: 0,
            upload_speed_bps: 0,
            download_speed_bps: 0,
            last_sync_at: Some(1_700_000_000_000),
            last_error: None,
            created_at: 1_700_000_000_000,
            updated_at: 1_700_000_000_000,
        }
    }

    #[test]
    fn resolves_all_sync_modes_and_six_distinct_root_mode_indicators() {
        let mut index = FileStatusIndex::new();

        let two_way = sample_two_way_task(1, "/home/user/TwoWay", TaskStatus::Completed);

        let mut two_way_cloud =
            sample_two_way_task(2, "/home/user/TwoWayCloud", TaskStatus::Completed);
        two_way_cloud.open_cloud = true;

        let mut download_only =
            sample_two_way_task(3, "/home/user/DownloadOnly", TaskStatus::Completed);
        download_only.mode = SyncMode::DownloadOnly;

        let mut download_mirror =
            sample_two_way_task(4, "/home/user/DownloadMirror", TaskStatus::Completed);
        download_mirror.mode = SyncMode::DownloadOnly;
        download_mirror.open_mirror = true;

        let mut upload_only =
            sample_two_way_task(5, "/home/user/UploadOnly", TaskStatus::Completed);
        upload_only.mode = SyncMode::UploadOnly;

        let mut upload_mirror =
            sample_two_way_task(6, "/home/user/UploadMirror", TaskStatus::Completed);
        upload_mirror.mode = SyncMode::UploadOnly;
        upload_mirror.open_mirror = true;

        let changes = index.replace_all_tasks(&[
            two_way,
            two_way_cloud,
            download_only,
            download_mirror,
            upload_only,
            upload_mirror,
        ]);
        assert_eq!(changes.registered_roots.len(), 6);

        // Distinct root mode indicators when healthy (Synced)
        assert_eq!(
            index.resolve_path_overlays("/home/user/TwoWay", None),
            vec![FileSyncIndicator::RootTwoWay]
        );
        assert_eq!(
            format_overlay_codes(&index.resolve_path_overlays("/home/user/TwoWay", None)),
            "ROOT_TWO_WAY"
        );
        assert_eq!(
            index.resolve_path_overlays("/home/user/TwoWayCloud", None),
            vec![FileSyncIndicator::RootTwoWayCloud]
        );
        assert_eq!(
            format_overlay_codes(&index.resolve_path_overlays("/home/user/TwoWayCloud", None)),
            "ROOT_TWO_WAY_CLOUD"
        );
        assert_eq!(
            index.resolve_path_overlays("/home/user/DownloadOnly", None),
            vec![FileSyncIndicator::RootDownloadOnly]
        );
        assert_eq!(
            format_overlay_codes(&index.resolve_path_overlays("/home/user/DownloadOnly", None)),
            "ROOT_DOWNLOAD_ONLY"
        );
        assert_eq!(
            index.resolve_path_overlays("/home/user/DownloadMirror", None),
            vec![FileSyncIndicator::RootDownloadMirror]
        );
        assert_eq!(
            format_overlay_codes(&index.resolve_path_overlays("/home/user/DownloadMirror", None)),
            "ROOT_DOWNLOAD_MIRROR"
        );
        assert_eq!(
            index.resolve_path_overlays("/home/user/UploadOnly", None),
            vec![FileSyncIndicator::RootUploadOnly]
        );
        assert_eq!(
            format_overlay_codes(&index.resolve_path_overlays("/home/user/UploadOnly", None)),
            "ROOT_UPLOAD_ONLY"
        );
        assert_eq!(
            index.resolve_path_overlays("/home/user/UploadMirror", None),
            vec![FileSyncIndicator::RootUploadMirror]
        );
        assert_eq!(
            format_overlay_codes(&index.resolve_path_overlays("/home/user/UploadMirror", None)),
            "ROOT_UPLOAD_MIRROR"
        );

        // Live activity on root preserves the root mode indicator + appends the live state
        index.mark_path_syncing(6, "docs/report.txt");
        let mirror_syncing = index.resolve_path_overlays("/home/user/UploadMirror", None);
        assert_eq!(
            mirror_syncing,
            vec![
                FileSyncIndicator::RootUploadMirror,
                FileSyncIndicator::Syncing
            ]
        );
        assert_eq!(
            format_overlay_codes(&mirror_syncing),
            "ROOT_UPLOAD_MIRROR,SYNC"
        );

        // Only TwoWay + open_cloud = true is treated as an on-demand FUSE path
        assert!(index.is_on_demand_path("/home/user/TwoWayCloud/docs/report.txt"));
        assert!(!index.is_on_demand_path("/home/user/TwoWay/docs/report.txt"));
        assert!(!index.is_on_demand_path("/home/user/DownloadOnly/docs/report.txt"));
        assert!(!index.is_on_demand_path("/home/user/UploadOnly/docs/report.txt"));
    }

    #[test]
    fn resolves_child_statuses_for_download_only_and_upload_only_modes() {
        let mut index = FileStatusIndex::new();

        let mut download_only =
            sample_two_way_task(10, "/home/user/DownloadOnly", TaskStatus::Completed);
        download_only.mode = SyncMode::DownloadOnly;
        download_only.open_mirror = false;

        let mut download_mirror =
            sample_two_way_task(11, "/home/user/DownloadMirror", TaskStatus::Completed);
        download_mirror.mode = SyncMode::DownloadOnly;
        download_mirror.open_mirror = true;

        let mut upload_only =
            sample_two_way_task(12, "/home/user/UploadOnly", TaskStatus::Completed);
        upload_only.mode = SyncMode::UploadOnly;
        upload_only.open_mirror = false;

        index.replace_all_tasks(&[download_only.clone(), download_mirror, upload_only]);

        let matched_probe = Some(LocalPathProbe {
            exists: true,
            is_dir: false,
            size: 42,
            mtime: 1_700_000_000,
        });
        let modified_probe = Some(LocalPathProbe {
            exists: true,
            is_dir: false,
            size: 99,
            mtime: 1_700_000_050,
        });
        let untracked_file_probe = Some(LocalPathProbe {
            exists: true,
            is_dir: false,
            size: 10,
            mtime: 1_700_000_060,
        });
        let untracked_dir_probe = Some(LocalPathProbe {
            exists: true,
            is_dir: true,
            size: 0,
            mtime: 1_700_000_060,
        });

        // DownloadOnly (non-mirror): synced stays Synced, local-only is Ignored, local drift is Conflict
        assert_eq!(
            index.resolve_path("/home/user/DownloadOnly/docs/report.txt", matched_probe),
            FileSyncIndicator::Synced
        );
        assert_eq!(
            index.resolve_path(
                "/home/user/DownloadOnly/local_extra.txt",
                untracked_file_probe
            ),
            FileSyncIndicator::Ignored
        );
        assert_eq!(
            index.resolve_path("/home/user/DownloadOnly/local_dir", untracked_dir_probe),
            FileSyncIndicator::Ignored
        );
        assert_eq!(
            index.resolve_path("/home/user/DownloadOnly/docs/report.txt", modified_probe),
            FileSyncIndicator::Conflict
        );

        // DownloadOnly (mirror): local-only & local drift both resolve to Pending (will be mirrored)
        assert_eq!(
            index.resolve_path("/home/user/DownloadMirror/docs/report.txt", matched_probe),
            FileSyncIndicator::Synced
        );
        assert_eq!(
            index.resolve_path(
                "/home/user/DownloadMirror/local_extra.txt",
                untracked_file_probe
            ),
            FileSyncIndicator::Pending
        );
        assert_eq!(
            index.resolve_path("/home/user/DownloadMirror/local_dir", untracked_dir_probe),
            FileSyncIndicator::Pending
        );
        assert_eq!(
            index.resolve_path("/home/user/DownloadMirror/docs/report.txt", modified_probe),
            FileSyncIndicator::Pending
        );

        // UploadOnly: synced stays Synced, new local file/dir & modified file resolve to Pending
        assert_eq!(
            index.resolve_path("/home/user/UploadOnly/docs/report.txt", matched_probe),
            FileSyncIndicator::Synced
        );
        assert_eq!(
            index.resolve_path("/home/user/UploadOnly/new_upload.txt", untracked_file_probe),
            FileSyncIndicator::Pending
        );
        assert_eq!(
            index.resolve_path("/home/user/UploadOnly/new_dir", untracked_dir_probe),
            FileSyncIndicator::Pending
        );
        assert_eq!(
            index.resolve_path("/home/user/UploadOnly/docs/report.txt", modified_probe),
            FileSyncIndicator::Pending
        );

        // Live syncing / error / paused states work on UploadOnly & DownloadOnly too
        index.mark_path_syncing(12, "docs/report.txt");
        assert_eq!(
            index.resolve_path("/home/user/UploadOnly/docs/report.txt", matched_probe),
            FileSyncIndicator::Syncing
        );
        assert_eq!(
            index.resolve_path("/home/user/UploadOnly/docs", untracked_dir_probe),
            FileSyncIndicator::Syncing
        );
        index.mark_path_error(12, "docs/report.txt");
        assert_eq!(
            index.resolve_path("/home/user/UploadOnly/docs/report.txt", matched_probe),
            FileSyncIndicator::Error
        );

        let mut paused_dl = download_only;
        paused_dl.status = TaskStatus::Paused;
        index.upsert_task(&paused_dl);
        assert_eq!(
            index.resolve_path_overlays("/home/user/DownloadOnly", None),
            vec![FileSyncIndicator::RootDownloadOnly, FileSyncIndicator::Paused]
        );
        assert_eq!(
            index.resolve_path("/home/user/DownloadOnly/docs/report.txt", matched_probe),
            FileSyncIndicator::Paused
        );
    }

    #[test]
    fn resolves_synced_pending_syncing_error_conflict_paused_and_ignored_states() {
        let mut index = FileStatusIndex::new();
        let task = sample_two_way_task(1, "/home/user/Sync", TaskStatus::Completed);
        index.upsert_task(&task);

        // Baseline-matched file -> Synced
        assert_eq!(
            index.resolve_path(
                "/home/user/Sync/docs/report.txt",
                Some(LocalPathProbe {
                    exists: true,
                    is_dir: false,
                    size: 42,
                    mtime: 1_700_000_001,
                })
            ),
            FileSyncIndicator::Synced
        );

        // Locally modified file -> Pending
        assert_eq!(
            index.resolve_path(
                "/home/user/Sync/docs/report.txt",
                Some(LocalPathProbe {
                    exists: true,
                    is_dir: false,
                    size: 99,
                    mtime: 1_700_000_050,
                })
            ),
            FileSyncIndicator::Pending
        );

        // New untracked file -> Pending
        assert_eq!(
            index.resolve_path(
                "/home/user/Sync/docs/new.txt",
                Some(LocalPathProbe {
                    exists: true,
                    is_dir: false,
                    size: 12,
                    mtime: 1_700_000_060,
                })
            ),
            FileSyncIndicator::Pending
        );

        // Filtered dotfile & swp -> Ignored; staging temp dir -> None
        assert_eq!(
            index.resolve_path(
                "/home/user/Sync/.hidden",
                Some(LocalPathProbe {
                    exists: true,
                    is_dir: false,
                    size: 10,
                    mtime: 100,
                })
            ),
            FileSyncIndicator::Ignored
        );
        assert_eq!(
            index.resolve_path(
                "/home/user/Sync/docs/edit.swp",
                Some(LocalPathProbe {
                    exists: true,
                    is_dir: false,
                    size: 10,
                    mtime: 100,
                })
            ),
            FileSyncIndicator::Ignored
        );
        assert_eq!(
            index.resolve_path("/home/user/Sync/.fnsync_temp_dir", None),
            FileSyncIndicator::None
        );

        // Active syncing bubbles up to parent directory and root
        assert_eq!(
            index.mark_path_syncing(1, "docs/report.txt").as_deref(),
            Some("/home/user/Sync/docs/report.txt")
        );
        assert_eq!(
            index.resolve_path("/home/user/Sync/docs/report.txt", None),
            FileSyncIndicator::Syncing
        );
        assert_eq!(
            index.resolve_path(
                "/home/user/Sync/docs",
                Some(LocalPathProbe {
                    exists: true,
                    is_dir: true,
                    size: 0,
                    mtime: 100,
                })
            ),
            FileSyncIndicator::Syncing
        );
        assert_eq!(
            index.resolve_path("/home/user/Sync", None),
            FileSyncIndicator::Syncing
        );

        // Error bubbles up to parent dir and root
        index.mark_path_error(1, "docs/report.txt");
        assert_eq!(
            index.resolve_path("/home/user/Sync/docs/report.txt", None),
            FileSyncIndicator::Error
        );
        assert_eq!(
            index.resolve_path("/home/user/Sync/docs", None),
            FileSyncIndicator::Error
        );
        assert_eq!(
            index.resolve_path("/home/user/Sync", None),
            FileSyncIndicator::Error
        );

        // Recovery clears error
        index.mark_path_synced(
            1,
            "docs/report.txt",
            Some(SyncedEntryState {
                rel_path: "docs/report.txt".into(),
                is_dir: false,
                local_size: 99,
                local_mtime: 1_700_000_050,
                local_blake3: "def".into(),
                remote_size: 99,
                remote_mtime: 1_700_000_050,
                cloud_state: CloudState::Hydrated,
            }),
        );
        assert_eq!(
            index.resolve_path("/home/user/Sync/docs/report.txt", None),
            FileSyncIndicator::Synced
        );

        // Conflict copy detection
        let conflict_file = "/home/user/Sync/docs/report Conflicted Copy 2026-12-13 20-30-00.txt";
        index.mark_path_conflict(1, "docs/report Conflicted Copy 2026-12-13 20-30-00.txt");
        assert_eq!(
            index.resolve_path(conflict_file, None),
            FileSyncIndicator::Conflict
        );
        assert_eq!(
            index.resolve_path("/home/user/Sync/docs", None),
            FileSyncIndicator::Conflict
        );

        // Paused overrides badges for root, dirs, and files
        let mut paused = task.clone();
        paused.status = TaskStatus::Paused;
        index.upsert_task(&paused);
        assert_eq!(
            index.resolve_path("/home/user/Sync", None),
            FileSyncIndicator::Paused
        );
        assert_eq!(
            index.resolve_path("/home/user/Sync/docs/report.txt", None),
            FileSyncIndicator::Paused
        );
    }

    #[test]
    fn editing_task_mode_updates_root_indicator_without_unregistering() {
        let mut index = FileStatusIndex::new();
        let mut task = sample_two_way_task(7, "/home/user/Sync", TaskStatus::Completed);
        let added = index.upsert_task(&task);
        assert_eq!(added.registered_roots, vec!["/home/user/Sync"]);
        assert_eq!(
            index.resolve_path_overlays("/home/user/Sync", None),
            vec![FileSyncIndicator::RootTwoWay]
        );

        task.mode = SyncMode::UploadOnly;
        task.open_mirror = true;
        let changed = index.upsert_task(&task);
        assert!(changed.unregistered_roots.is_empty());
        assert_eq!(changed.refresh_roots, vec!["/home/user/Sync"]);
        assert_eq!(index.registered_roots(), vec!["/home/user/Sync"]);
        assert_eq!(
            index.resolve_path_overlays("/home/user/Sync", None),
            vec![FileSyncIndicator::RootUploadMirror]
        );

        let removed = index.remove_task(7);
        assert_eq!(removed.as_deref(), Some("/home/user/Sync"));
        assert!(index.registered_roots().is_empty());
        assert_eq!(
            index.resolve_path("/home/user/Sync", None),
            FileSyncIndicator::None
        );
    }

    #[test]
    fn resolves_cloud_only_and_pinned_indicators_for_on_demand_tasks() {
        let mut index = FileStatusIndex::new();
        let mut task = sample_two_way_task(9, "/home/user/CloudSync", TaskStatus::Completed);
        task.open_cloud = true;
        task.sync_snapshot = vec![
            SyncedEntryState {
                rel_path: "remote_only".into(),
                is_dir: true,
                local_size: 0,
                local_mtime: 0,
                local_blake3: String::new(),
                remote_size: 0,
                remote_mtime: 100,
                cloud_state: CloudState::CloudOnly,
            },
            SyncedEntryState {
                rel_path: "remote_only/movie.mkv".into(),
                is_dir: false,
                local_size: 0,
                local_mtime: 0,
                local_blake3: String::new(),
                remote_size: 1_000_000,
                remote_mtime: 200,
                cloud_state: CloudState::CloudOnly,
            },
            SyncedEntryState {
                rel_path: "pinned_dir".into(),
                is_dir: true,
                local_size: 0,
                local_mtime: 100,
                local_blake3: String::new(),
                remote_size: 0,
                remote_mtime: 100,
                cloud_state: CloudState::Pinned,
            },
            SyncedEntryState {
                rel_path: "pinned_dir/spec.pdf".into(),
                is_dir: false,
                local_size: 512,
                local_mtime: 300,
                local_blake3: "hash".into(),
                remote_size: 512,
                remote_mtime: 300,
                cloud_state: CloudState::Pinned,
            },
        ];
        index.upsert_task(&task);

        assert_eq!(
            index.resolve_path(
                "/home/user/CloudSync/remote_only/movie.mkv",
                Some(LocalPathProbe {
                    exists: true,
                    is_dir: false,
                    size: 1_000_000,
                    mtime: 200,
                })
            ),
            FileSyncIndicator::CloudOnly
        );
        assert_eq!(
            index.resolve_path(
                "/home/user/CloudSync/remote_only",
                Some(LocalPathProbe {
                    exists: true,
                    is_dir: true,
                    size: 0,
                    mtime: 100,
                })
            ),
            FileSyncIndicator::CloudOnly
        );
        assert_eq!(
            index.resolve_path(
                "/home/user/CloudSync/pinned_dir/spec.pdf",
                Some(LocalPathProbe {
                    exists: true,
                    is_dir: false,
                    size: 512,
                    mtime: 300,
                })
            ),
            FileSyncIndicator::Pinned
        );
        assert_eq!(
            index.resolve_path(
                "/home/user/CloudSync/pinned_dir",
                Some(LocalPathProbe {
                    exists: true,
                    is_dir: true,
                    size: 0,
                    mtime: 100,
                })
            ),
            FileSyncIndicator::Pinned
        );
    }

    #[test]
    fn resolves_windows_paths_case_insensitively_and_finds_task_id() {
        let mut index = FileStatusIndex::new();
        let mut task = sample_two_way_task(7, r"C:\Users\Alice\MiluSync", TaskStatus::Completed);
        task.open_cloud = true;
        index.upsert_task(&task);

        assert_eq!(
            index.find_task_id_for_path(r"c:\users\alice\milusync\DOCS\Report.TXT"),
            Some(7)
        );
        assert_eq!(
            index.find_task_id_for_path(r"C:/Users/Alice/MiluSync"),
            Some(7)
        );
        assert_eq!(
            index.find_task_id_for_path(r"D:\Other\Folder"),
            None
        );
        assert!(index.is_on_demand_path(r"c:\USERS\alice\MiluSync\docs\report.txt"));

        assert_eq!(
            index.resolve_path_overlays(r"c:\users\alice\milusync", None),
            vec![FileSyncIndicator::RootTwoWayCloud]
        );
        assert_eq!(
            index.resolve_path(
                r"c:\users\alice\milusync\DOCS\REPORT.TXT",
                Some(LocalPathProbe {
                    exists: true,
                    is_dir: false,
                    size: 42,
                    mtime: 1_700_000_000,
                })
            ),
            FileSyncIndicator::Synced
        );
    }
}
