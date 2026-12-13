use milu_deer_domain::entities::{
    AppSettings, FilterRule, NasAccount, SyncLogEntry, SyncMode, SyncTask, TaskStatus,
};

#[derive(Debug, Clone)]
pub struct CreateTaskInput {
    pub nas_acc_id: u64,
    pub name: String,
    pub mode: SyncMode,
    pub nas_path: String,
    pub pc_path: String,
    pub open_cloud: bool,
    pub open_mirror: bool,
    pub filter_rule: FilterRule,
    pub selective_paths: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct UpdateTaskInput {
    pub task_id: u64,
    pub name: String,
    pub mode: SyncMode,
    pub nas_path: String,
    pub pc_path: String,
    pub open_cloud: bool,
    pub open_mirror: bool,
    pub filter_rule: FilterRule,
    pub selective_paths: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DashboardSummary {
    pub total_tasks: usize,
    pub syncing_tasks: usize,
    pub paused_tasks: usize,
    pub completed_tasks: usize,
    pub error_tasks: usize,
    pub connected_accounts: usize,
    pub total_upload_bps: u64,
    pub total_download_bps: u64,
    pub global_status: String,
}

#[derive(Debug, Clone)]
pub struct BootstrapSnapshot {
    pub accounts: Vec<NasAccount>,
    pub tasks: Vec<SyncTask>,
    pub recent_logs: Vec<SyncLogEntry>,
    pub settings: AppSettings,
    pub summary: DashboardSummary,
    pub update_check_enabled: bool,
}

pub fn compute_dashboard_summary(
    accounts: &[NasAccount],
    tasks: &[SyncTask],
) -> DashboardSummary {
    let mut syncing = 0usize;
    let mut paused = 0usize;
    let mut completed = 0usize;
    let mut error = 0usize;
    let mut up_bps = 0u64;
    let mut down_bps = 0u64;

    for t in tasks {
        match t.status {
            TaskStatus::Init | TaskStatus::Syncing => syncing += 1,
            TaskStatus::Paused => paused += 1,
            TaskStatus::Completed | TaskStatus::Idle | TaskStatus::SegmentCompleted => {
                completed += 1
            }
            _ => error += 1,
        }
        up_bps = up_bps.saturating_add(t.upload_speed_bps);
        down_bps = down_bps.saturating_add(t.download_speed_bps);
    }

    let global_status = if tasks.is_empty() {
        "no_task"
    } else if syncing > 0 {
        "syncing"
    } else if error > 0 {
        "error"
    } else if paused == tasks.len() {
        "all_paused"
    } else {
        "completed"
    };

    DashboardSummary {
        total_tasks: tasks.len(),
        syncing_tasks: syncing,
        paused_tasks: paused,
        completed_tasks: completed,
        error_tasks: error,
        connected_accounts: accounts.iter().filter(|a| a.connected).count(),
        total_upload_bps: up_bps,
        total_download_bps: down_bps,
        global_status: global_status.to_owned(),
    }
}
