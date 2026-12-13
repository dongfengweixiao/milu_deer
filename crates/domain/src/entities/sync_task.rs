use crate::errors::DomainError;

pub const MAX_SYNC_TASKS: usize = 100;
pub const MAX_TASK_NAME_CHARS: usize = 32;
pub const DEFAULT_SIZE_LOWER_BOUND_BYTES: u64 = 10 * 1024; // 10 KB
pub const DEFAULT_SIZE_UPPER_BOUND_BYTES: u64 = 10 * 1024 * 1024 * 1024; // 10 GB
pub const MAX_SIZE_UPPER_BOUND_BYTES: u64 = 100 * 1024 * 1024 * 1024; // 100 GB
pub const SYNC_TEMP_DIR_NAME: &str = ".fnsync_temp_dir";
pub const LEGACY_SYNC_TEMP_DIR_NAME: &str = ".sync_temp_dir";
pub const CONFLICT_COPY_MARKER: &str = " Conflicted Copy ";
pub const SYSTEM_ALWAYS_IGNORED_EXTS: &[&str] = &["tmp", "temp"];
pub const DEFAULT_IGNORE_EXTS: &[&str] = &["lnk", "pst", "swp"];

/// Sync direction matching `sync_sdk` (`x-sync-mode`: 0=UpOnly, 1=DownOnly, 2=Both).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncMode {
    TwoWay,
    UploadOnly,
    DownloadOnly,
}

impl SyncMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::TwoWay => "twoWay",
            Self::UploadOnly => "uploadOnly",
            Self::DownloadOnly => "downloadOnly",
        }
    }

    pub fn x_sync_mode_header(&self) -> &'static str {
        match self {
            Self::UploadOnly => "0",
            Self::DownloadOnly => "1",
            Self::TwoWay => "2",
        }
    }

    pub fn from_str(value: &str) -> Result<Self, DomainError> {
        match value.trim() {
            "twoWay" | "two_way" | "both" | "Both" | "2" => Ok(Self::TwoWay),
            "uploadOnly" | "upload_only" | "upOnly" | "UpOnly" | "0" => Ok(Self::UploadOnly),
            "downloadOnly" | "download_only" | "downOnly" | "DownOnly" | "1" => {
                Ok(Self::DownloadOnly)
            }
            _ => Err(DomainError::Validation("请选择同步方向".into())),
        }
    }
}

/// Task lifecycle states matching `TaskStatus` in fn-sync-client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TaskStatus {
    Init = 1,
    Syncing = 2,
    Paused = 3,
    Completed = 4,
    Failed = 5,
    SegmentCompleted = 6,
    Error = 7,
    Idle = 8,
    AccountError = 9,
    FailedLocalDir = 10,
    FailedNasDir = 11,
    VersionIncorrect = 12,
    NasNoAclSupport = 14,
    NasNoPerm = 15,
    NasFileNotExists = 16,
    SecurityCodeError = 17,
}

impl TaskStatus {
    pub fn code(&self) -> u8 {
        *self as u8
    }

    pub fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Init,
            2 => Self::Syncing,
            3 => Self::Paused,
            4 => Self::Completed,
            5 => Self::Failed,
            6 => Self::SegmentCompleted,
            7 => Self::Error,
            8 => Self::Idle,
            9 => Self::AccountError,
            10 => Self::FailedLocalDir,
            11 => Self::FailedNasDir,
            12 => Self::VersionIncorrect,
            14 => Self::NasNoAclSupport,
            15 => Self::NasNoPerm,
            16 => Self::NasFileNotExists,
            17 => Self::SecurityCodeError,
            _ => Self::Idle,
        }
    }
}

/// Filter rule attached to a sync task (`task_filter_rules` + `getDefaultFilterRule`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterRule {
    pub ignore_dotfiles: bool,
    pub enable_ignore_ext: bool,
    pub ignore_extensions: Vec<String>,
    pub enable_size_lower: bool,
    pub size_lower_bound: u64,
    pub enable_size_upper: bool,
    pub size_upper_bound: u64,
}

impl Default for FilterRule {
    fn default() -> Self {
        Self {
            ignore_dotfiles: true,
            enable_ignore_ext: true,
            ignore_extensions: DEFAULT_IGNORE_EXTS
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            enable_size_lower: false,
            size_lower_bound: DEFAULT_SIZE_LOWER_BOUND_BYTES,
            enable_size_upper: false,
            size_upper_bound: DEFAULT_SIZE_UPPER_BOUND_BYTES,
        }
    }
}

impl FilterRule {
    /// Normalizes and validates filter rules according to fn-sync-client constraints.
    pub fn validate(&self) -> Result<(), DomainError> {
        if self.enable_size_upper && self.size_upper_bound >= MAX_SIZE_UPPER_BOUND_BYTES {
            return Err(DomainError::Validation("请输入小于 100GB 的值".into()));
        }
        if self.enable_size_lower
            && self.enable_size_upper
            && self.size_lower_bound > self.size_upper_bound
        {
            return Err(DomainError::Validation("最小值不能大于最大值".into()));
        }
        for ext in &self.ignore_extensions {
            let clean = ext.trim().trim_start_matches('.');
            if clean.is_empty() {
                continue;
            }
            if !clean.is_ascii() || clean.contains(char::is_whitespace) {
                return Err(DomainError::Validation(
                    "扩展名只能包含英文、数字、英文符号".into(),
                ));
            }
        }
        Ok(())
    }

    /// Evaluates whether a relative file/folder entry should be excluded from synchronization.
    pub fn should_exclude(&self, rel_path: &str, is_dir: bool, file_size: u64) -> bool {
        let normalized = rel_path.replace('\\', "/");
        for segment in normalized.split('/').filter(|s| !s.is_empty()) {
            if segment == SYNC_TEMP_DIR_NAME || segment == LEGACY_SYNC_TEMP_DIR_NAME {
                return true;
            }
            if self.ignore_dotfiles && segment.starts_with('.') {
                return true;
            }
        }

        if is_dir {
            return false;
        }

        let file_name = normalized.rsplit('/').next().unwrap_or(&normalized);
        if let Some((_, ext)) = file_name.rsplit_once('.') {
            let ext_lower = ext.to_ascii_lowercase();
            if SYSTEM_ALWAYS_IGNORED_EXTS
                .iter()
                .any(|sys_ext| *sys_ext == ext_lower)
            {
                return true;
            }
            if self.enable_ignore_ext
                && self
                    .ignore_extensions
                    .iter()
                    .any(|e| e.trim().trim_start_matches('.').eq_ignore_ascii_case(&ext_lower))
            {
                return true;
            }
        }

        if self.enable_size_lower && file_size < self.size_lower_bound {
            return true;
        }
        if self.enable_size_upper && file_size > self.size_upper_bound {
            return true;
        }

        false
    }
}

/// Core sync task entity (`tasks` table + filter rules + selective sync paths).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncTask {
    pub id: u64,
    pub nas_acc_id: u64,
    pub name: String,
    pub address: String,
    pub conn_type: String,
    pub mode: SyncMode,
    pub nas_path: String,
    pub pc_path: String,
    pub status: TaskStatus,
    pub open_cloud: bool,
    pub open_mirror: bool,
    pub filter_rule: FilterRule,
    pub selective_paths: Vec<String>,
    pub sync_snapshot: Vec<SyncedEntryState>,
    pub total_items: u64,
    pub synced_items: u64,
    pub error_items: u64,
    pub upload_speed_bps: u64,
    pub download_speed_bps: u64,
    pub last_sync_at: Option<i64>,
    pub last_error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Normalized path comparison helper for overlap detection.
pub fn normalize_sync_path(path: &str) -> String {
    let replaced = path.trim().replace('\\', "/");
    let trimmed = replaced.trim_end_matches('/');
    if trimmed.is_empty() {
        "/".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Returns true if `path` is a Windows drive root (e.g., `C:\` or `C:`) or POSIX `/`.
pub fn is_drive_root_path(path: &str) -> bool {
    let trimmed = path.trim().replace('\\', "/");
    if trimmed == "/" {
        return true;
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let rest = trimmed[2..].trim_matches('/');
        return rest.is_empty();
    }
    false
}

/// Returns true if two paths are identical or one is an ancestor directory of the other.
pub fn paths_overlap(a: &str, b: &str) -> bool {
    let na = normalize_sync_path(a).to_ascii_lowercase();
    let nb = normalize_sync_path(b).to_ascii_lowercase();
    if na == nb {
        return true;
    }
    let a_prefix = format!("{na}/");
    let b_prefix = format!("{nb}/");
    nb.starts_with(&a_prefix) || na.starts_with(&b_prefix)
}

/// Validates a new or updated sync task against all business rules.
pub fn validate_task_params(
    name: &str,
    nas_path: &str,
    pc_path: &str,
    filter_rule: &FilterRule,
    existing_tasks: &[SyncTask],
    editing_task_id: Option<u64>,
) -> Result<(), DomainError> {
    if editing_task_id.is_none() && existing_tasks.len() >= MAX_SYNC_TASKS {
        return Err(DomainError::LimitExceeded(
            "最多只能创建 100 个任务".into(),
        ));
    }

    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err(DomainError::Validation("请输入任务名称".into()));
    }
    if clean_name.chars().count() > MAX_TASK_NAME_CHARS {
        return Err(DomainError::Validation(
            "应用名称不能超过 32 个字符".into(),
        ));
    }
    if nas_path.trim().is_empty() {
        return Err(DomainError::Validation("请选择NAS文件路径".into()));
    }
    if pc_path.trim().is_empty() {
        return Err(DomainError::Validation("请选择电脑文件路径".into()));
    }
    if is_drive_root_path(pc_path) {
        return Err(DomainError::Validation(
            "请勿选择盘符作为同步目录。".into(),
        ));
    }

    filter_rule.validate()?;

    for other in existing_tasks {
        if Some(other.id) == editing_task_id {
            continue;
        }
        if other.name.eq_ignore_ascii_case(clean_name) {
            return Err(DomainError::Conflict(format!(
                "任务名称“{clean_name}”已存在"
            )));
        }
        if paths_overlap(&other.pc_path, pc_path) {
            return Err(DomainError::Conflict(
                "电脑文件路径与现有任务冲突或存在重叠".into(),
            ));
        }
        if paths_overlap(&other.nas_path, nas_path) {
            return Err(DomainError::Conflict(
                "NAS 文件路径与现有任务冲突或存在重叠".into(),
            ));
        }
    }

    Ok(())
}

/// Formats a conflicted copy filename using the decompiled `fn-sync-client` convention:
/// `<stem> Conflicted Copy <YYYY-MM-DD HH-MM-SS><.ext>`.
pub fn format_conflict_copy_name(file_name: &str, timestamp_str: &str) -> String {
    if let Some((stem, ext)) = file_name.rsplit_once('.') {
        if !stem.is_empty() {
            return format!("{stem}{CONFLICT_COPY_MARKER}{timestamp_str}.{ext}");
        }
    }
    format!("{file_name}{CONFLICT_COPY_MARKER}{timestamp_str}")
}

/// Snapshot of a local file discovered during sync scan (with BLAKE3 checksum).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalFileEntry {
    pub rel_path: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub mtime: i64,
    pub blake3_hex: String,
}

/// Remote file or directory discovered recursively via `/sync/travel`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteSyncEntry {
    pub rel_path: String,
    pub full_path: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub mtime: i64,
    pub ctime: i64,
}

/// Local hydration state of an entry in an on-demand sync (`open_cloud = true`) task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum CloudState {
    /// Entry exists only on the remote NAS and is exposed locally as a zero-byte FUSE3 placeholder.
    CloudOnly = 0,
    /// File data is stored locally in the backing cache and may be dehydrated to free space.
    #[default]
    Hydrated = 1,
    /// File data is pinned locally ("始终存储本地") and protected from automatic dehydration.
    Pinned = 2,
}

impl CloudState {
    pub fn code(&self) -> u8 {
        *self as u8
    }

    pub fn from_code(code: u8) -> Self {
        match code {
            0 => Self::CloudOnly,
            2 => Self::Pinned,
            _ => Self::Hydrated,
        }
    }

    pub fn is_local_available(&self) -> bool {
        !matches!(self, Self::CloudOnly)
    }
}

/// Per-path baseline snapshot recorded after each sync cycle for three-way reconciliation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncedEntryState {
    pub rel_path: String,
    pub is_dir: bool,
    pub local_size: u64,
    pub local_mtime: i64,
    pub local_blake3: String,
    pub remote_size: u64,
    pub remote_mtime: i64,
    pub cloud_state: CloudState,
}

/// Summary of a single sync reconciliation pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncCycleReport {
    pub task_id: u64,
    pub local_files_scanned: u64,
    pub remote_files_scanned: u64,
    pub uploaded_count: u64,
    pub downloaded_count: u64,
    pub deleted_local_count: u64,
    pub deleted_remote_count: u64,
    pub conflict_count: u64,
    pub dirs_created: u64,
    pub skipped_filtered: u64,
    pub error_count: u64,
    pub bytes_uploaded: u64,
    pub bytes_downloaded: u64,
    pub summary: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_filter_rule_matches_decompiled_defaults() {
        let rule = FilterRule::default();
        assert!(rule.ignore_dotfiles);
        assert!(rule.enable_ignore_ext);
        assert_eq!(rule.ignore_extensions, vec!["lnk", "pst", "swp"]);
        assert_eq!(rule.size_lower_bound, 10_240);
        assert_eq!(rule.size_upper_bound, 10_737_418_240);

        // Always excludes tmp/temp, dotfiles, temp dir, and default extensions
        assert!(rule.should_exclude(".DS_Store", false, 128));
        assert!(rule.should_exclude("notes.tmp", false, 128));
        assert!(rule.should_exclude("draft.TEMP", false, 128));
        assert!(rule.should_exclude("shortcut.lnk", false, 128));
        assert!(rule.should_exclude(".fnsync_temp_dir/part1", false, 128));
        assert!(!rule.should_exclude("docs/report.pdf", false, 2048));
    }

    #[test]
    fn validates_drive_root_overlap_and_conflict_naming() {
        assert!(is_drive_root_path("C:\\"));
        assert!(is_drive_root_path("D:"));
        assert!(!is_drive_root_path("C:\\Users\\demo\\Sync"));

        assert!(paths_overlap("C:\\Sync\\Work", "C:\\Sync\\Work\\Sub"));
        assert!(!paths_overlap("C:\\Sync\\Work", "C:\\Sync\\Work2"));

        assert_eq!(
            format_conflict_copy_name("budget.xlsx", "2026-12-12 00-44-48"),
            "budget Conflicted Copy 2026-12-12 00-44-48.xlsx"
        );
    }
}
