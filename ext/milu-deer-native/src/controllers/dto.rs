//! Structured NSH `JsObject` / `PropEnum` DTOs bridging `milu-deer-domain` and TSX.

use milu_deer_application::dto::{
    BootstrapSnapshot, CreateTaskInput, DashboardSummary, UpdateTaskInput,
};
use milu_deer_domain::entities::{
    AppSettings, DiscoveredDevice, FilterRule, LogQueryFilter, LogStatus, NasAccount,
    NasServerProbe, RemoteDirEntry, SyncLogEntry, SyncMode, SyncTask,
};
use milu_deer_domain::ports::LocalDirItem;
use milu_deer_infrastructure::fs::EnvPrefill;
use nsh_core::prelude::*;
use std::time::{SystemTime, UNIX_EPOCH};

/// Synchronization direction mode for a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PropEnum)]
pub enum SyncModeDto {
    /// Synchronize local and NAS changes in both directions.
    #[default]
    TwoWay,
    /// Upload local changes to the NAS only.
    UploadOnly,
    /// Download NAS changes to the local folder only.
    DownloadOnly,
}

impl From<SyncMode> for SyncModeDto {
    fn from(mode: SyncMode) -> Self {
        match mode {
            SyncMode::TwoWay => Self::TwoWay,
            SyncMode::UploadOnly => Self::UploadOnly,
            SyncMode::DownloadOnly => Self::DownloadOnly,
        }
    }
}

impl From<SyncModeDto> for SyncMode {
    fn from(mode: SyncModeDto) -> Self {
        match mode {
            SyncModeDto::TwoWay => Self::TwoWay,
            SyncModeDto::UploadOnly => Self::UploadOnly,
            SyncModeDto::DownloadOnly => Self::DownloadOnly,
        }
    }
}

/// Persisted NAS account metadata exposed to TSX (never includes raw secrets).
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct NasAccountDto {
    /// Local SQLite account identifier.
    pub id: u64,
    /// Remote fnOS NAS device identifier.
    pub nas_id: String,
    /// Remote fnOS user ID.
    pub uid: u64,
    /// Display name of the NAS device.
    pub nas_name: String,
    /// Original connection address entered by the user.
    pub address: String,
    /// Resolved host or IP address.
    pub host: String,
    /// Resolved service port.
    pub port: u16,
    /// Whether HTTPS / WSS is used for this account.
    pub use_https: bool,
    /// Authenticated NAS username.
    pub username: String,
    /// Connection classification (`ip`, `domain`, `fnid`).
    pub conn_type: String,
    /// Optional FN Connect identifier.
    pub fn_id: Option<String>,
    /// Reported fnOS version string.
    pub fnos_version: String,
    /// Reported fnOS edition (`Mainland` / `Overseas`).
    pub os_edition: String,
    /// Whether the fnSync app was detected on the NAS.
    pub sync_app_installed: bool,
    /// Whether the saved account session is currently healthy.
    pub connected: bool,
    /// Creation timestamp in Unix milliseconds.
    pub created_at: i64,
    /// Last update timestamp in Unix milliseconds.
    pub updated_at: i64,
}

impl From<&NasAccount> for NasAccountDto {
    fn from(a: &NasAccount) -> Self {
        Self {
            id: a.id,
            nas_id: a.nas_id.clone(),
            uid: a.uid,
            nas_name: a.nas_name.clone(),
            address: a.address.clone(),
            host: a.host.clone(),
            port: a.port,
            use_https: a.use_https,
            username: a.username.clone(),
            conn_type: a.conn_type.as_str().to_owned(),
            fn_id: a.fn_id.clone(),
            fnos_version: a.fnos_version.clone(),
            os_edition: a.os_edition.clone(),
            sync_app_installed: a.sync_app_installed,
            connected: a.connected,
            created_at: a.created_at,
            updated_at: a.updated_at,
        }
    }
}

/// Result of probing a NAS server endpoint before login.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct NasServerProbeDto {
    /// Original address string probed.
    pub address: String,
    /// Resolved host or IP.
    pub host: String,
    /// Resolved port.
    pub port: u16,
    /// Whether HTTPS was used.
    pub use_https: bool,
    /// Connection classification (`ip`, `domain`, `fnid`).
    pub conn_type: String,
    /// Whether the NAS responded to `/trimfn`.
    pub reachable: bool,
    /// Whether the fnSync backend app is installed and reachable.
    pub sync_app_installed: bool,
    /// Optional FN ID reported by the NAS.
    pub fn_id: Option<String>,
    /// Optional fnOS edition reported by `/sync/comm`.
    pub os_edition: Option<String>,
    /// Optional fnSync server version.
    pub sync_server_version: Option<String>,
    /// Human-readable probe status message.
    pub message: String,
}

impl From<NasServerProbe> for NasServerProbeDto {
    fn from(p: NasServerProbe) -> Self {
        Self {
            address: p.address,
            host: p.host,
            port: p.port,
            use_https: p.use_https,
            conn_type: p.conn_type.as_str().to_owned(),
            reachable: p.reachable,
            sync_app_installed: p.sync_app_installed,
            fn_id: p.fn_id,
            os_edition: p.os_edition,
            sync_server_version: p.sync_server_version,
            message: p.message,
        }
    }
}

/// A fnOS NAS device discovered on the local LAN subnet.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct DiscoveredDeviceDto {
    /// IPv4 address on the LAN.
    pub host: String,
    /// Discovered service port.
    pub port: u16,
    /// Optional FN ID if exposed.
    pub fn_id: Option<String>,
    /// Display hostname of the device.
    pub host_name: String,
    /// Whether fnSync is installed on the device.
    pub sync_app_installed: bool,
    /// Measured TCP/HTTP probe latency in milliseconds.
    pub latency_ms: u32,
}

impl From<DiscoveredDevice> for DiscoveredDeviceDto {
    fn from(d: DiscoveredDevice) -> Self {
        Self {
            host: d.host,
            port: d.port,
            fn_id: d.fn_id,
            host_name: d.host_name,
            sync_app_installed: d.sync_app_installed,
            latency_ms: d.latency_ms,
        }
    }
}

/// Remote NAS directory or file entry returned while browsing.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct RemoteDirEntryDto {
    /// Entry base name.
    pub name: String,
    /// Full remote NAS path.
    pub path: String,
    /// Whether this entry is a directory.
    pub is_dir: bool,
    /// File size in bytes (`0` for directories).
    pub size: u64,
    /// Last modified timestamp in Unix seconds.
    pub mtime: i64,
    /// Volume index on the NAS.
    pub volume: u32,
    /// Whether the entry belongs to team shared files.
    pub is_team: bool,
}

impl From<&RemoteDirEntry> for RemoteDirEntryDto {
    fn from(e: &RemoteDirEntry) -> Self {
        Self {
            name: e.name.clone(),
            path: e.path.clone(),
            is_dir: e.is_dir,
            size: e.size,
            mtime: e.mtime,
            volume: e.volume,
            is_team: e.is_team,
        }
    }
}

/// Local PC directory entry returned when listing local folders.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct LocalDirItemDto {
    /// Display folder name.
    pub name: String,
    /// Absolute local filesystem path.
    pub path: String,
    /// Whether the item is a directory.
    pub is_dir: bool,
    /// Entry size in bytes.
    pub size: u64,
}

impl From<LocalDirItem> for LocalDirItemDto {
    fn from(i: LocalDirItem) -> Self {
        Self {
            name: i.name,
            path: i.path,
            is_dir: i.is_dir,
            size: i.size,
        }
    }
}

/// File exclusion rules configured on a sync task.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct FilterRuleDto {
    /// Ignore hidden files and directories starting with `.`.
    pub ignore_dotfiles: bool,
    /// Enable extension-based filtering.
    pub enable_ignore_ext: bool,
    /// List of ignored file extensions (without leading dot).
    pub ignore_extensions: Vec<String>,
    /// Enable minimum file size exclusion.
    pub enable_size_lower: bool,
    /// Minimum size threshold in bytes.
    pub size_lower_bound: u64,
    /// Enable maximum file size exclusion.
    pub enable_size_upper: bool,
    /// Maximum size threshold in bytes.
    pub size_upper_bound: u64,
}

impl From<&FilterRule> for FilterRuleDto {
    fn from(r: &FilterRule) -> Self {
        Self {
            ignore_dotfiles: r.ignore_dotfiles,
            enable_ignore_ext: r.enable_ignore_ext,
            ignore_extensions: r.ignore_extensions.clone(),
            enable_size_lower: r.enable_size_lower,
            size_lower_bound: r.size_lower_bound,
            enable_size_upper: r.enable_size_upper,
            size_upper_bound: r.size_upper_bound,
        }
    }
}

impl From<FilterRuleDto> for FilterRule {
    fn from(r: FilterRuleDto) -> Self {
        Self {
            ignore_dotfiles: r.ignore_dotfiles,
            enable_ignore_ext: r.enable_ignore_ext,
            ignore_extensions: r.ignore_extensions,
            enable_size_lower: r.enable_size_lower,
            size_lower_bound: r.size_lower_bound,
            enable_size_upper: r.enable_size_upper,
            size_upper_bound: r.size_upper_bound,
        }
    }
}

/// Configured synchronization task and its live progress snapshot.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SyncTaskDto {
    /// Local SQLite task identifier.
    pub id: u64,
    /// Associated NAS account identifier.
    pub nas_acc_id: u64,
    /// User-defined task name.
    pub name: String,
    /// Target NAS address string.
    pub address: String,
    /// Connection classification (`ip`, `domain`, `fnid`).
    pub conn_type: String,
    /// Synchronization direction mode.
    pub mode: SyncModeDto,
    /// Remote NAS root path.
    pub nas_path: String,
    /// Local PC root path.
    pub pc_path: String,
    /// Numeric task status code matching fnSync protocol semantics.
    pub status: u32,
    /// Whether on-demand cloud sync (FUSE3) is enabled for two-way tasks.
    pub open_cloud: bool,
    /// Whether mirror deletion propagation is enabled for one-way tasks.
    pub open_mirror: bool,
    /// Active file exclusion filter rule.
    pub filter_rule: FilterRuleDto,
    /// Optional selective sub-paths included in synchronization.
    pub selective_paths: Vec<String>,
    /// Total tracked items in the latest cycle.
    pub total_items: u64,
    /// Completed items in the latest cycle.
    pub synced_items: u64,
    /// Error items recorded in the latest cycle.
    pub error_items: u64,
    /// Current upload throughput in bytes per second.
    pub upload_speed_bps: u64,
    /// Current download throughput in bytes per second.
    pub download_speed_bps: u64,
    /// Timestamp of the last completed sync cycle in Unix milliseconds.
    pub last_sync_at: Option<i64>,
    /// Last error message recorded for this task, if any.
    pub last_error: Option<String>,
    /// Task creation timestamp in Unix milliseconds.
    pub created_at: i64,
    /// Task update timestamp in Unix milliseconds.
    pub updated_at: i64,
}

impl From<&SyncTask> for SyncTaskDto {
    fn from(t: &SyncTask) -> Self {
        Self {
            id: t.id,
            nas_acc_id: t.nas_acc_id,
            name: t.name.clone(),
            address: t.address.clone(),
            conn_type: t.conn_type.clone(),
            mode: t.mode.into(),
            nas_path: t.nas_path.clone(),
            pc_path: t.pc_path.clone(),
            status: t.status.code() as u32,
            open_cloud: t.open_cloud,
            open_mirror: t.open_mirror,
            filter_rule: FilterRuleDto::from(&t.filter_rule),
            selective_paths: t.selective_paths.clone(),
            total_items: t.total_items,
            synced_items: t.synced_items,
            error_items: t.error_items,
            upload_speed_bps: t.upload_speed_bps,
            download_speed_bps: t.download_speed_bps,
            last_sync_at: t.last_sync_at,
            last_error: t.last_error.clone(),
            created_at: t.created_at,
            updated_at: t.updated_at,
        }
    }
}

/// A persisted synchronization event log entry.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SyncLogEntryDto {
    /// Log entry identifier.
    pub id: u64,
    /// Associated sync task identifier.
    pub task_id: u64,
    /// Display name of the task at the time of logging.
    pub task_name: String,
    /// Whether the logged target is a directory.
    pub is_dir: bool,
    /// Base file or folder name.
    pub name: String,
    /// Full path of the synced entry.
    pub path: String,
    /// Root sync folder path.
    pub sync_folder: String,
    /// Numeric action code (`1`=upload, `2`=download, etc.).
    pub action_code: u32,
    /// Fallback Chinese action label.
    pub action_label: String,
    /// Result status code (`1`=success, `0`=failed).
    pub status: u32,
    /// File size in bytes.
    pub file_size: u64,
    /// Optional failure error code.
    pub failed_code: i32,
    /// Optional failure reason text.
    pub failed_text: Option<String>,
    /// Log creation timestamp in Unix milliseconds.
    pub created_at: i64,
}

impl From<&SyncLogEntry> for SyncLogEntryDto {
    fn from(l: &SyncLogEntry) -> Self {
        Self {
            id: l.id,
            task_id: l.task_id,
            task_name: l.task_name.clone(),
            is_dir: l.is_dir,
            name: l.name.clone(),
            path: l.path.clone(),
            sync_folder: l.sync_folder.clone(),
            action_code: l.action_code.code() as u32,
            action_label: l.action_code.label_zh().to_owned(),
            status: l.status.code() as u32,
            file_size: l.file_size,
            failed_code: l.failed_code,
            failed_text: l.failed_text.clone(),
            created_at: l.created_at,
        }
    }
}

/// Global application preferences persisted in `settings.toml`.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct AppSettingsDto {
    /// Launch Milu Deer automatically at OS login.
    pub auto_start: bool,
    /// Automatically check for updates in the background.
    pub auto_update: bool,
    /// UI language preference (`system`, `zh-CN`, `en`).
    pub language: String,
    /// Whether dark appearance mode is enabled.
    pub dark_mode: bool,
    /// Log retention period in days (`0` = unlimited).
    pub log_save_day: u32,
    /// Maximum retained log rows (`0` = unlimited).
    pub log_save_size: u64,
    /// Global upload speed limit in KB/s (`-1` = unlimited).
    pub global_upload_speed_limit: i64,
    /// Global download speed limit in KB/s (`-1` = unlimited).
    pub global_download_speed_limit: i64,
}

impl From<&AppSettings> for AppSettingsDto {
    fn from(s: &AppSettings) -> Self {
        Self {
            auto_start: s.auto_start,
            auto_update: s.auto_update,
            language: s.language.clone(),
            dark_mode: s.dark_mode,
            log_save_day: s.log_save_day,
            log_save_size: s.log_save_size,
            global_upload_speed_limit: s.global_upload_speed_limit,
            global_download_speed_limit: s.global_download_speed_limit,
        }
    }
}

impl From<AppSettingsDto> for AppSettings {
    fn from(s: AppSettingsDto) -> Self {
        Self {
            auto_start: s.auto_start,
            auto_update: s.auto_update,
            language: s.language,
            dark_mode: s.dark_mode,
            log_save_day: s.log_save_day,
            log_save_size: s.log_save_size,
            global_upload_speed_limit: s.global_upload_speed_limit,
            global_download_speed_limit: s.global_download_speed_limit,
        }
    }
}

/// Aggregate dashboard task and transfer metrics.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct DashboardSummaryDto {
    /// Total configured sync tasks.
    pub total_tasks: usize,
    /// Number of tasks currently connecting or syncing.
    pub syncing_tasks: usize,
    /// Number of paused tasks.
    pub paused_tasks: usize,
    /// Number of completed tasks.
    pub completed_tasks: usize,
    /// Number of tasks in an error state.
    pub error_tasks: usize,
    /// Number of connected NAS accounts.
    pub connected_accounts: usize,
    /// Aggregate upload throughput in bytes per second.
    pub total_upload_bps: u64,
    /// Aggregate download throughput in bytes per second.
    pub total_download_bps: u64,
    /// Overall status label (`no_task`, `syncing`, `error`, `paused`, `idle`).
    pub global_status: String,
}

impl From<&DashboardSummary> for DashboardSummaryDto {
    fn from(s: &DashboardSummary) -> Self {
        Self {
            total_tasks: s.total_tasks,
            syncing_tasks: s.syncing_tasks,
            paused_tasks: s.paused_tasks,
            completed_tasks: s.completed_tasks,
            error_tasks: s.error_tasks,
            connected_accounts: s.connected_accounts,
            total_upload_bps: s.total_upload_bps,
            total_download_bps: s.total_download_bps,
            global_status: s.global_status.clone(),
        }
    }
}

/// Optional `.env` developer prefill credentials for quick local testing.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct EnvPrefillDto {
    /// Prefilled NAS server URL.
    pub url: String,
    /// Prefilled username.
    pub username: String,
    /// Prefilled password.
    pub password: String,
}

impl From<EnvPrefill> for EnvPrefillDto {
    fn from(e: EnvPrefill) -> Self {
        Self {
            url: e.url,
            username: e.username,
            password: e.password,
        }
    }
}

/// Full initial bootstrap snapshot hydrated when the UI starts.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct BootstrapDto {
    /// Saved NAS accounts.
    pub accounts: Vec<NasAccountDto>,
    /// Configured sync tasks.
    pub tasks: Vec<SyncTaskDto>,
    /// Recent synchronization log entries.
    pub recent_logs: Vec<SyncLogEntryDto>,
    /// Persisted application settings.
    pub settings: AppSettingsDto,
    /// Aggregate dashboard summary.
    pub summary: DashboardSummaryDto,
    /// Optional `.env` prefill values.
    pub env_prefill: Option<EnvPrefillDto>,
    /// Application semantic version string.
    pub app_version: String,
    /// Whether compile-time in-app update checking is enabled.
    pub update_check_enabled: bool,
}

impl BootstrapDto {
    pub(crate) fn from_snapshot(snap: &BootstrapSnapshot, env_prefill: Option<EnvPrefill>) -> Self {
        Self {
            accounts: snap.accounts.iter().map(NasAccountDto::from).collect(),
            tasks: snap.tasks.iter().map(SyncTaskDto::from).collect(),
            recent_logs: snap.recent_logs.iter().map(SyncLogEntryDto::from).collect(),
            settings: AppSettingsDto::from(&snap.settings),
            summary: DashboardSummaryDto::from(&snap.summary),
            env_prefill: env_prefill.map(EnvPrefillDto::from),
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            update_check_enabled: snap.update_check_enabled,
        }
    }
}

/// Incremental state push emitted by Rust whenever accounts, tasks, summary, or logs change.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct StatePushDto {
    /// Monotonically increasing revision number for ordering and deduplication.
    pub revision: u64,
    /// Current saved NAS accounts.
    pub accounts: Vec<NasAccountDto>,
    /// Current configured sync tasks with latest status and progress.
    pub tasks: Vec<SyncTaskDto>,
    /// Current aggregate dashboard summary.
    pub summary: DashboardSummaryDto,
    /// Whether new or cleared sync log entries occurred since the previous push.
    pub logs_changed: bool,
}

/// Non-blocking acknowledgement returned when scheduling an immediate sync run.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SyncTriggerResultDto {
    /// Identifier of the task scheduled for immediate synchronization.
    pub task_id: u64,
    /// Whether the task was enqueued on the background sync worker.
    pub queued: bool,
}

/// Payload for creating a new synchronization task.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct CreateTaskPayloadDto {
    /// Target NAS account identifier.
    pub nas_acc_id: u64,
    /// User-defined task name.
    pub name: String,
    /// Synchronization direction mode.
    pub mode: SyncModeDto,
    /// Remote NAS path.
    pub nas_path: String,
    /// Local PC path.
    pub pc_path: String,
    /// Whether on-demand cloud sync is enabled.
    pub open_cloud: bool,
    /// Whether mirror deletion propagation is enabled.
    #[prop(default)]
    pub open_mirror: bool,
    /// Optional exclusion filter rules.
    pub filter_rule: Option<FilterRuleDto>,
    /// Optional selective sub-paths.
    pub selective_paths: Option<Vec<String>>,
}

impl From<CreateTaskPayloadDto> for CreateTaskInput {
    fn from(p: CreateTaskPayloadDto) -> Self {
        Self {
            nas_acc_id: p.nas_acc_id,
            name: p.name,
            mode: p.mode.into(),
            nas_path: p.nas_path,
            pc_path: p.pc_path,
            open_cloud: p.open_cloud,
            open_mirror: p.open_mirror,
            filter_rule: p.filter_rule.map(Into::into).unwrap_or_default(),
            selective_paths: p.selective_paths.unwrap_or_default(),
        }
    }
}

/// Payload for updating an existing synchronization task.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct UpdateTaskPayloadDto {
    /// Identifier of the task being updated.
    pub task_id: u64,
    /// Updated task name.
    pub name: String,
    /// Updated synchronization direction mode.
    pub mode: SyncModeDto,
    /// Updated remote NAS path.
    pub nas_path: String,
    /// Updated local PC path.
    pub pc_path: String,
    /// Whether on-demand cloud sync is enabled.
    pub open_cloud: bool,
    /// Whether mirror deletion propagation is enabled.
    #[prop(default)]
    pub open_mirror: bool,
    /// Optional exclusion filter rules.
    pub filter_rule: Option<FilterRuleDto>,
    /// Optional selective sub-paths.
    pub selective_paths: Option<Vec<String>>,
}

impl From<UpdateTaskPayloadDto> for UpdateTaskInput {
    fn from(p: UpdateTaskPayloadDto) -> Self {
        Self {
            task_id: p.task_id,
            name: p.name,
            mode: p.mode.into(),
            nas_path: p.nas_path,
            pc_path: p.pc_path,
            open_cloud: p.open_cloud,
            open_mirror: p.open_mirror,
            filter_rule: p.filter_rule.map(Into::into).unwrap_or_default(),
            selective_paths: p.selective_paths.unwrap_or_default(),
        }
    }
}

/// Filter parameters for querying persisted synchronization logs.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct LogQueryPayloadDto {
    /// Optional task ID filter.
    pub task_id: Option<u64>,
    /// Optional status code filter (`1`=success, `0`=failed).
    pub status: Option<u32>,
    /// Optional filename search substring.
    pub search_query: Option<String>,
    /// Optional lookback window in days.
    pub days: Option<u32>,
    /// Maximum number of log rows to return (defaults to `200`).
    pub limit: Option<usize>,
}

impl From<LogQueryPayloadDto> for LogQueryFilter {
    fn from(payload: LogQueryPayloadDto) -> Self {
        let since_ms = payload.days.map(|days| {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            now - (days as i64) * 86_400_000
        });
        Self {
            task_id: payload.task_id,
            status: payload.status.map(|code| LogStatus::from_code(code as u8)),
            search_query: payload.search_query,
            since_ms,
            limit: payload.limit.unwrap_or(200),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_mode_dto_roundtrips_all_variants() {
        for mode in [SyncMode::TwoWay, SyncMode::UploadOnly, SyncMode::DownloadOnly] {
            let dto: SyncModeDto = mode.into();
            let back: SyncMode = dto.into();
            assert_eq!(back, mode);
        }
    }

    #[test]
    fn settings_dto_roundtrips_domain_settings() {
        let mut domain = AppSettings::default();
        domain.auto_start = true;
        domain.dark_mode = false;
        domain.language = "en".into();
        domain.global_upload_speed_limit = 4096;

        let dto = AppSettingsDto::from(&domain);
        let back: AppSettings = dto.into();
        assert_eq!(back, domain);
    }

    #[test]
    fn log_query_payload_maps_limit_and_status() {
        let filter = LogQueryFilter::from(LogQueryPayloadDto {
            task_id: Some(7),
            status: Some(1),
            search_query: Some("report".into()),
            days: Some(7),
            limit: None,
        });
        assert_eq!(filter.task_id, Some(7));
        assert_eq!(filter.status, Some(LogStatus::Success));
        assert_eq!(filter.search_query.as_deref(), Some("report"));
        assert!(filter.since_ms.is_some());
        assert_eq!(filter.limit, 200);
    }
}
