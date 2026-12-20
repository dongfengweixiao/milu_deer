//! Pure protocol parsing, root-prefix caching, custom state metadata, and menu command
//! rules for the Milu Deer Windows Explorer Shell Extension (`milu_deer_shell_ext.dll`).

use std::time::{Duration, Instant};

/// Custom state IDs shared with `milu-deer-infrastructure::vfs::windows_cfapi`.
pub const CUSTOM_STATE_CONFLICT: i32 = 1;
pub const CUSTOM_STATE_PAUSED: i32 = 2;
pub const CUSTOM_STATE_IGNORED: i32 = 3;
pub const CUSTOM_STATE_ERROR: i32 = 4;
pub const CUSTOM_STATE_PENDING: i32 = 5;
pub const CUSTOM_STATE_SYNCING: i32 = 6;

/// Parsed response to `GET_CUSTOM_STATE:<path>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomStateResponse {
    pub custom_state_id: i32,
    pub overlay_codes: String,
    pub path: String,
}

/// Visual label and relative `.ico` asset name for a custom Explorer Status property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CustomStateDescriptor {
    pub id: i32,
    pub label: &'static str,
    pub icon_file: &'static str,
}

/// Resolves a custom state ID (`1..=6`) to its Chinese display label and relative `.ico` filename.
pub fn custom_state_descriptor(id: i32) -> Option<CustomStateDescriptor> {
    match id {
        CUSTOM_STATE_CONFLICT => Some(CustomStateDescriptor {
            id,
            label: "存在同步冲突",
            icon_file: "milu-deer-sync-conflict.ico",
        }),
        CUSTOM_STATE_PAUSED => Some(CustomStateDescriptor {
            id,
            label: "同步已暂停",
            icon_file: "milu-deer-sync-paused.ico",
        }),
        CUSTOM_STATE_IGNORED => Some(CustomStateDescriptor {
            id,
            label: "已忽略",
            icon_file: "milu-deer-sync-ignored.ico",
        }),
        CUSTOM_STATE_ERROR => Some(CustomStateDescriptor {
            id,
            label: "同步失败",
            icon_file: "milu-deer-sync-error.ico",
        }),
        CUSTOM_STATE_PENDING => Some(CustomStateDescriptor {
            id,
            label: "等待同步",
            icon_file: "milu-deer-sync-pending.ico",
        }),
        CUSTOM_STATE_SYNCING => Some(CustomStateDescriptor {
            id,
            label: "正在同步",
            icon_file: "milu-deer-sync-syncing.ico",
        }),
        _ => None,
    }
}

/// Parses `CUSTOM_STATE:<id>:<code_csv>:<path>` returned by the Named Pipe server.
pub fn parse_custom_state_line(line: &str) -> Option<CustomStateResponse> {
    let rest = line.trim_end_matches(['\r', '\n']).strip_prefix("CUSTOM_STATE:")?;
    let (id_str, after_id) = rest.split_once(':')?;
    let (codes, path) = after_id.split_once(':')?;
    let custom_state_id = id_str.parse::<i32>().ok()?;
    Some(CustomStateResponse {
        custom_state_id,
        overlay_codes: codes.to_owned(),
        path: path.to_owned(),
    })
}

/// Parses `CLOUD_PATH:<0|1>:<path>` returned by the Named Pipe server.
pub fn parse_cloud_path_line(line: &str) -> Option<bool> {
    let rest = line.trim_end_matches(['\r', '\n']).strip_prefix("CLOUD_PATH:")?;
    let (flag, _) = rest.split_once(':')?;
    match flag {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

/// Parses `ROOTS:<root1>\t<root2>` returned by `GET_ROOTS_SUMMARY`.
pub fn parse_roots_summary_line(line: &str) -> Option<Vec<String>> {
    let rest = line.trim_end_matches(['\r', '\n']).strip_prefix("ROOTS:")?;
    if rest.is_empty() {
        return Some(Vec::new());
    }
    let roots = rest
        .split('\t')
        .map(normalize_win_path)
        .filter(|s| !s.is_empty())
        .collect();
    Some(roots)
}

/// Normalizes a Windows path for case-insensitive prefix comparisons.
pub fn normalize_win_path(path: &str) -> String {
    let trimmed = path.trim().replace('\\', "/");
    let stripped = trimmed.strip_prefix("//?/").unwrap_or(&trimmed);
    stripped.trim_end_matches('/').to_owned()
}

/// Returns `true` when `path` equals or is a descendant of any normalized root in `roots`.
pub fn path_is_inside_roots(path: &str, roots: &[String]) -> bool {
    let norm = normalize_win_path(path);
    if norm.is_empty() {
        return false;
    }
    roots.iter().any(|root| {
        if root.is_empty() {
            return false;
        }
        if norm.eq_ignore_ascii_case(root) {
            return true;
        }
        norm.len() > root.len()
            && norm.is_char_boundary(root.len())
            && norm[..root.len()].eq_ignore_ascii_case(root)
            && norm.as_bytes()[root.len()] == b'/'
    })
}

/// Short-TTL cache of active Milu Deer sync root prefixes so Explorer's UI thread never
/// opens a Named Pipe for unrelated folders outside Milu Deer.
#[derive(Debug)]
pub struct RootPrefixCache {
    roots: Vec<String>,
    last_refresh: Option<Instant>,
    ttl: Duration,
}

impl RootPrefixCache {
    pub fn new(ttl: Duration) -> Self {
        Self {
            roots: Vec::new(),
            last_refresh: None,
            ttl,
        }
    }

    pub fn is_stale(&self) -> bool {
        self.last_refresh
            .is_none_or(|ts| ts.elapsed() >= self.ttl)
    }

    pub fn update(&mut self, roots: Vec<String>) {
        self.roots = roots;
        self.last_refresh = Some(Instant::now());
    }

    pub fn contains_path(&self, path: &str) -> bool {
        path_is_inside_roots(path, &self.roots)
    }

    pub fn has_any_roots(&self) -> bool {
        !self.roots.is_empty()
    }
}

/// Supported sub-commands under the Windows 11 top-level "麋鹿同步 (Milu Deer)" context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiluSubCommandKind {
    SyncNow,
    Hydrate,
    Pin,
    Unpin,
    Dehydrate,
}

impl MiluSubCommandKind {
    pub const ALL: [Self; 5] = [
        Self::SyncNow,
        Self::Hydrate,
        Self::Pin,
        Self::Unpin,
        Self::Dehydrate,
    ];

    pub const fn title(&self) -> &'static str {
        match self {
            Self::SyncNow => "立即同步",
            Self::Hydrate => "下载到本地",
            Self::Pin => "始终保留在此设备上",
            Self::Unpin => "取消始终保留",
            Self::Dehydrate => "释放空间",
        }
    }

    pub const fn tooltip(&self) -> &'static str {
        match self {
            Self::SyncNow => "立即触发当前 Milu Deer 同步任务的增量同步",
            Self::Hydrate => "从飞牛 NAS 下载选中云端文件的完整内容到本地",
            Self::Pin => "始终在本地保留完整副本，禁止自动释放空间",
            Self::Unpin => "允许在需要时释放此文件的本地空间",
            Self::Dehydrate => "释放本地磁盘空间并恢复为云端占位符（保留 NAS 副本）",
        }
    }

    pub const fn protocol_prefix(&self) -> &'static str {
        match self {
            Self::SyncNow => "ACTION_SYNC_NOW",
            Self::Hydrate => "ACTION_HYDRATE",
            Self::Pin => "ACTION_PIN",
            Self::Unpin => "ACTION_UNPIN",
            Self::Dehydrate => "ACTION_DEHYDRATE",
        }
    }

    pub const fn icon_file(&self) -> &'static str {
        match self {
            Self::SyncNow => "milu-deer-sync-syncing.ico",
            Self::Hydrate => "milu-deer-sync-ok.ico",
            Self::Pin => "milu-deer-sync-pinned.ico",
            Self::Unpin => "milu-deer-sync-cloud.ico",
            Self::Dehydrate => "milu-deer-sync-cloud.ico",
        }
    }

    pub const fn requires_on_demand_cloud(&self) -> bool {
        !matches!(self, Self::SyncNow)
    }

    pub const fn is_visible(&self, in_sync_root: bool, is_cloud_path: bool) -> bool {
        if !in_sync_root {
            return false;
        }
        if self.requires_on_demand_cloud() {
            is_cloud_path
        } else {
            true
        }
    }

    pub fn format_command(&self, path: &str) -> String {
        format!("{}:{path}\n", self.protocol_prefix())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_custom_state_cloud_path_and_roots_lines() {
        let parsed = parse_custom_state_line(
            "CUSTOM_STATE:1:CONFLICT:C:\\Users\\Alice\\Sync\\doc Conflicted Copy.txt\n",
        )
        .expect("parses custom state");
        assert_eq!(parsed.custom_state_id, CUSTOM_STATE_CONFLICT);
        assert_eq!(parsed.overlay_codes, "CONFLICT");
        assert_eq!(
            parsed.path,
            r"C:\Users\Alice\Sync\doc Conflicted Copy.txt"
        );
        assert_eq!(
            custom_state_descriptor(parsed.custom_state_id).unwrap().label,
            "存在同步冲突"
        );

        assert_eq!(parse_cloud_path_line("CLOUD_PATH:1:C:\\Sync\\a.txt\n"), Some(true));
        assert_eq!(parse_cloud_path_line("CLOUD_PATH:0:C:\\Sync\\a.txt\n"), Some(false));

        let roots = parse_roots_summary_line("ROOTS:C:\\SyncA\tD:/SyncB/\n").unwrap();
        assert_eq!(roots, vec!["C:/SyncA", "D:/SyncB"]);
        assert!(path_is_inside_roots(r"c:\synca\sub\file.txt", &roots));
        assert!(path_is_inside_roots(r"D:\SyncB", &roots));
        assert!(!path_is_inside_roots(r"C:\SyncA_other\file.txt", &roots));
    }

    #[test]
    fn enforces_menu_visibility_and_action_formatting() {
        assert!(MiluSubCommandKind::SyncNow.is_visible(true, false));
        assert!(!MiluSubCommandKind::Hydrate.is_visible(true, false));
        assert!(MiluSubCommandKind::Hydrate.is_visible(true, true));
        assert!(!MiluSubCommandKind::SyncNow.is_visible(false, false));

        assert_eq!(
            MiluSubCommandKind::Pin.format_command(r"C:\Sync\a.txt"),
            "ACTION_PIN:C:\\Sync\\a.txt\n"
        );
    }
}
