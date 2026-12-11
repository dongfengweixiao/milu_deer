/// Sync log action types matching `logs.action_code` in fn-sync-client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SyncActionCode {
    Upload = 1,
    Download = 2,
    CreateDir = 3,
    Delete = 4,
    Rename = 5,
    MetaCreate = 6,
    Conflict = 7,
}

impl SyncActionCode {
    pub fn code(&self) -> u8 {
        *self as u8
    }

    pub fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Upload,
            2 => Self::Download,
            3 => Self::CreateDir,
            4 => Self::Delete,
            5 => Self::Rename,
            6 => Self::MetaCreate,
            7 => Self::Conflict,
            _ => Self::Upload,
        }
    }

    pub fn label_zh(&self) -> &'static str {
        match self {
            Self::Upload => "已上传",
            Self::Download => "已下载",
            Self::CreateDir => "新建目录",
            Self::Delete => "已删除",
            Self::Rename => "重命名",
            Self::MetaCreate => "下载元数据",
            Self::Conflict => "冲突副本",
        }
    }
}

/// Sync log outcome (`0 = failed`, `1 = success`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum LogStatus {
    Failed = 0,
    Success = 1,
}

impl LogStatus {
    pub fn code(&self) -> u8 {
        *self as u8
    }

    pub fn from_code(code: u8) -> Self {
        if code == 1 {
            Self::Success
        } else {
            Self::Failed
        }
    }
}

/// Persisted sync activity log record (`logs` table).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncLogEntry {
    pub id: u64,
    pub task_id: u64,
    pub task_name: String,
    pub is_dir: bool,
    pub name: String,
    pub path: String,
    pub sync_folder: String,
    pub action_code: SyncActionCode,
    pub status: LogStatus,
    pub file_size: u64,
    pub failed_code: i32,
    pub failed_text: Option<String>,
    pub created_at: i64,
}

/// Query filter for the Sync Logs screen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogQueryFilter {
    pub task_id: Option<u64>,
    pub status: Option<LogStatus>,
    pub search_query: Option<String>,
    pub since_ms: Option<i64>,
    pub limit: usize,
}
