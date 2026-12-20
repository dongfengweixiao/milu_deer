use milu_deer_domain::entities::{FilterRule, LocalFileEntry};
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::{LocalDirItem, LocalFileSystem};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Windows NTFS file attribute flags indicating a dehydrated Cloud Files API (`CfApi`) placeholder.
/// Reading such a file from user space would implicitly trigger on-demand hydration, so sync tree
/// scans must skip them to keep `CloudOnly` reconciliation consistent with `RunSyncCycleUseCase`.
pub const WIN_FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
pub const WIN_FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
pub const WIN_FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

/// Returns `true` when Windows NTFS attributes indicate a dehydrated CfApi cloud placeholder file.
pub const fn is_dehydrated_cloud_placeholder_attrs(file_attributes: u32) -> bool {
    (file_attributes
        & (WIN_FILE_ATTRIBUTE_OFFLINE
            | WIN_FILE_ATTRIBUTE_RECALL_ON_OPEN
            | WIN_FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS))
        != 0
}

/// Production local filesystem adapter using BLAKE3 hashing matching `fn-sync-client.exe`.
#[derive(Debug, Default, Clone)]
pub struct StdLocalFileSystem;

impl StdLocalFileSystem {
    pub fn compute_blake3_hex(path: &Path) -> Result<String, DomainError> {
        let mut file = fs::File::open(path)
            .map_err(|e| DomainError::FileSystem(format!("打开文件失败: {e}")))?;
        let mut hasher = blake3::Hasher::new();
        let mut buf = [0u8; 65536];
        loop {
            let n = file
                .read(&mut buf)
                .map_err(|e| DomainError::FileSystem(format!("读取文件失败: {e}")))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(hasher.finalize().to_hex().to_string())
    }

    /// Resolves an optional initial path for the OS folder picker to an existing directory.
    /// Returns the path itself when it is an existing directory, or its existing parent
    /// directory when the user passed a file or not-yet-created leaf path.
    #[cfg(any(target_os = "linux", test))]
    fn resolve_initial_picker_dir(initial_path: Option<&str>) -> Option<PathBuf> {
        let trimmed = initial_path?.trim();
        if trimmed.is_empty() {
            return None;
        }
        let candidate = Path::new(trimmed);
        if candidate.is_dir() {
            return Some(candidate.to_path_buf());
        }
        candidate
            .parent()
            .filter(|parent| parent.is_dir())
            .map(Path::to_path_buf)
    }

    fn walk_dir_recursive(
        root: &Path,
        current: &Path,
        filter_rule: &FilterRule,
        selective_paths: &[String],
        entries: &mut Vec<LocalFileEntry>,
        skipped: &mut u64,
        depth: usize,
    ) -> Result<(), DomainError> {
        if depth > 12 || entries.len() >= 2000 {
            return Ok(());
        }
        let read_dir = fs::read_dir(current)
            .map_err(|e| DomainError::FileSystem(format!("读取本地目录失败: {e}")))?;

        for item in read_dir.flatten() {
            let path = item.path();
            let meta = match item.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let is_dir = meta.is_dir();
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if !is_dir && is_dehydrated_cloud_placeholder_attrs(meta.file_attributes()) {
                    // Never open/hash dehydrated Windows CfApi placeholders; they belong to the
                    // `CloudOnly` set in `task.sync_snapshot` and must remain dehydrated during scan.
                    continue;
                }
            }
            let size = if is_dir { 0 } else { meta.len() };
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let name = item.file_name().to_string_lossy().to_string();

            if filter_rule.should_exclude(&rel, is_dir, size) {
                *skipped += 1;
                continue;
            }

            if !selective_paths.is_empty() {
                let included = selective_paths.iter().any(|allowed| {
                    let clean = allowed.trim().trim_matches('/').replace('\\', "/");
                    clean.is_empty()
                        || rel == clean
                        || rel.starts_with(&format!("{clean}/"))
                        || clean.starts_with(&format!("{rel}/"))
                });
                if !included {
                    *skipped += 1;
                    continue;
                }
            }

            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);

            let blake3_hex = if is_dir || size > 64 * 1024 * 1024 {
                String::new()
            } else {
                Self::compute_blake3_hex(&path).unwrap_or_default()
            };

            entries.push(LocalFileEntry {
                rel_path: rel,
                name,
                is_dir,
                size,
                mtime,
                blake3_hex,
            });

            if is_dir {
                let _ = Self::walk_dir_recursive(
                    root,
                    &path,
                    filter_rule,
                    selective_paths,
                    entries,
                    skipped,
                    depth + 1,
                );
            }
        }
        Ok(())
    }
}

impl LocalFileSystem for StdLocalFileSystem {
    fn ensure_directory(&self, path: &str) -> Result<(), DomainError> {
        let p = Path::new(path);
        if p.exists() {
            if !p.is_dir() {
                return Err(DomainError::Validation(format!("路径不是目录：{path}")));
            }
            return Ok(());
        }
        fs::create_dir_all(p)
            .map_err(|e| DomainError::FileSystem(format!("无法创建本地同步目录 {path}: {e}")))
    }

    fn list_local_dirs(&self, path: Option<&str>) -> Result<Vec<LocalDirItem>, DomainError> {
        let trimmed = path.unwrap_or("").trim();
        if trimmed.is_empty() {
            let mut items = Vec::new();
            // Include user home & common Windows folders first
            if let Ok(profile) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
                let base = PathBuf::from(&profile);
                if base.is_dir() {
                    items.push(LocalDirItem {
                        name: "用户主目录".into(),
                        path: base.to_string_lossy().to_string(),
                        is_dir: true,
                        size: 0,
                    });
                }
                for (label, sub) in [
                    ("桌面 (Desktop)", "Desktop"),
                    ("文档 (Documents)", "Documents"),
                    ("下载 (Downloads)", "Downloads"),
                ] {
                    let sub_path = base.join(sub);
                    if sub_path.is_dir() {
                        items.push(LocalDirItem {
                            name: label.into(),
                            path: sub_path.to_string_lossy().to_string(),
                            is_dir: true,
                            size: 0,
                        });
                    }
                }
            }
            // Enumerate available Windows drive roots so the user can drill into folders
            #[cfg(windows)]
            {
                for letter in b'C'..=b'Z' {
                    let root = format!("{}:\\", letter as char);
                    if Path::new(&root).is_dir() {
                        items.push(LocalDirItem {
                            name: format!("本地磁盘 ({}:)", letter as char),
                            path: root,
                            is_dir: true,
                            size: 0,
                        });
                    }
                }
            }
            return Ok(items);
        }

        let target = Path::new(trimmed);
        if !target.is_dir() {
            return Err(DomainError::FileSystem(format!(
                "本地目录丢失或没权限：{trimmed}"
            )));
        }

        let mut dirs = Vec::new();
        let read_dir = fs::read_dir(target)
            .map_err(|e| DomainError::FileSystem(format!("读取目录失败: {e}")))?;
        for entry in read_dir.flatten() {
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            if !meta.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('$') || name == "System Volume Information" {
                continue;
            }
            dirs.push(LocalDirItem {
                name,
                path: entry.path().to_string_lossy().to_string(),
                is_dir: true,
                size: 0,
            });
        }
        dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(dirs)
    }

    fn pick_local_folder(&self, initial_path: Option<&str>) -> Result<Option<String>, DomainError> {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            use std::process::Command;

            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let init_escaped = initial_path
                .map(|s| s.trim().replace('\'', "''"))
                .unwrap_or_default();
            let ps_script = format!(
                "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
                 Add-Type -AssemblyName System.Windows.Forms; \
                 $dlg = New-Object System.Windows.Forms.FolderBrowserDialog; \
                 $dlg.Description = '选择需要同步的本地文件夹'; \
                 $dlg.UseDescriptionForTitle = $true; \
                 $dlg.ShowNewFolderButton = $true; \
                 if ('{init_escaped}' -ne '' -and (Test-Path '{init_escaped}')) {{ $dlg.SelectedPath = '{init_escaped}' }}; \
                 $owner = New-Object System.Windows.Forms.Form; \
                 $owner.TopMost = $true; \
                 $res = $dlg.ShowDialog($owner); \
                 $owner.Dispose(); \
                 if ($res -eq [System.Windows.Forms.DialogResult]::OK) {{ [Console]::Out.Write($dlg.SelectedPath) }}"
            );

            let output = Command::new("powershell")
                .args(["-NoProfile", "-STA", "-Command", &ps_script])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| DomainError::FileSystem(format!("打开系统文件夹选择器失败: {e}")))?;

            if !output.status.success() {
                return Ok(None);
            }
            let selected = String::from_utf8_lossy(&output.stdout).trim().to_owned();
            if selected.is_empty() {
                Ok(None)
            } else {
                Ok(Some(selected))
            }
        }
        #[cfg(target_os = "linux")]
        {
            let mut dialog = rfd::FileDialog::new().set_title("选择需要同步的本地文件夹");
            if let Some(dir) = Self::resolve_initial_picker_dir(initial_path) {
                dialog = dialog.set_directory(dir);
            }
            let selected = dialog
                .pick_folder()
                .map(|path| path.to_string_lossy().into_owned())
                .filter(|path| !path.trim().is_empty());
            Ok(selected)
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = initial_path;
            Ok(None)
        }
    }

    fn scan_sync_tree(
        &self,
        root_path: &str,
        filter_rule: &FilterRule,
        selective_paths: &[String],
    ) -> Result<(Vec<LocalFileEntry>, u64), DomainError> {
        let root = Path::new(root_path);
        if !root.is_dir() {
            return Err(DomainError::FileSystem(format!(
                "本地目录丢失或没权限：{root_path}"
            )));
        }
        let mut entries = Vec::new();
        let mut skipped = 0u64;
        Self::walk_dir_recursive(
            root,
            root,
            filter_rule,
            selective_paths,
            &mut entries,
            &mut skipped,
            0,
        )?;
        Ok((entries, skipped))
    }

    fn create_local_dir(&self, full_path: &str) -> Result<(), DomainError> {
        fs::create_dir_all(full_path)
            .map_err(|e| DomainError::FileSystem(format!("创建本地目录失败: {e}")))
    }

    fn delete_local_path(&self, full_path: &str, is_dir: bool) -> Result<bool, DomainError> {
        let p = Path::new(full_path);
        if !p.exists() {
            return Ok(true);
        }
        if is_dir {
            // Preserve directories that still contain excluded/filtered items (`0x29679eb`).
            let mut entries = fs::read_dir(p)
                .map_err(|e| DomainError::FileSystem(format!("检查本地目录失败: {e}")))?;
            if entries.next().is_some() {
                return Ok(false);
            }
            fs::remove_dir(p)
                .map_err(|e| DomainError::FileSystem(format!("删除本地目录失败: {e}")))?;
            Ok(true)
        } else {
            match fs::remove_file(p) {
                Ok(()) => Ok(true),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
                Err(e) => Err(DomainError::FileSystem(format!("删除本地文件失败: {e}"))),
            }
        }
    }

    fn copy_local_file(&self, src_path: &str, dst_path: &str) -> Result<(), DomainError> {
        let dst = Path::new(dst_path);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| DomainError::FileSystem(format!("创建冲突副本目录失败: {e}")))?;
        }
        fs::copy(src_path, dst)
            .map_err(|e| DomainError::FileSystem(format!("创建冲突副本失败: {e}")))?;
        Ok(())
    }

    fn set_file_mtime(&self, full_path: &str, mtime_secs: i64) -> Result<(), DomainError> {
        if mtime_secs <= 0 {
            return Ok(());
        }
        let target_time = UNIX_EPOCH + std::time::Duration::from_secs(mtime_secs as u64);
        let file = fs::File::options()
            .write(true)
            .open(full_path)
            .map_err(|e| DomainError::FileSystem(format!("打开文件设置时间戳失败: {e}")))?;
        file.set_modified(target_time)
            .map_err(|e| DomainError::FileSystem(format!("设置文件修改时间失败: {e}")))?;
        Ok(())
    }

    fn export_logs_text(&self, content: &str) -> Result<String, DomainError> {
        let base_dir = directories::UserDirs::new()
            .and_then(|u| u.download_dir().map(Path::to_path_buf))
            .filter(|p| p.is_dir())
            .or_else(|| {
                std::env::var("USERPROFILE")
                    .or_else(|_| std::env::var("HOME"))
                    .map(|p| PathBuf::from(p).join("Downloads"))
                    .ok()
                    .filter(|p| p.is_dir())
            })
            .unwrap_or_else(std::env::temp_dir);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let out_path = base_dir.join(format!("milu_deer_sync_logs_{stamp}.csv"));
        fs::write(&out_path, content)
            .map_err(|e| DomainError::FileSystem(format!("导出日志文件失败: {e}")))?;
        Ok(out_path.to_string_lossy().to_string())
    }
}

/// Optional `.env` loader reading `fnosURL`, `fnosUser`, `fnosPassword` when present
/// in the project workspace or parent directory (for quick testing).
#[derive(Debug, Clone, Default)]
pub struct EnvPrefill {
    pub url: String,
    pub username: String,
    pub password: String,
}

pub fn load_env_prefill() -> Option<EnvPrefill> {
    let mut candidates = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join(".env"));
        if let Some(parent) = cwd.parent() {
            candidates.push(parent.join(".env"));
        }
        if let Some(grand) = cwd.parent().and_then(Path::parent) {
            candidates.push(grand.join(".env"));
        }
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if let Some(root) = manifest_dir
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
    {
        candidates.push(root.join(".env"));
    }

    for path in candidates {
        if let Ok(raw) = fs::read_to_string(&path) {
            let mut prefill = EnvPrefill::default();
            for line in raw.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                if let Some((k, v)) = trimmed.split_once('=') {
                    let val = v.trim().trim_matches(['"', '\'']).to_owned();
                    match k.trim() {
                        "fnosURL" => prefill.url = val,
                        "fnosUser" => prefill.username = val,
                        "fnosPassword" => prefill.password = val,
                        _ => {}
                    }
                }
            }
            if !prefill.url.is_empty() {
                return Some(prefill);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::StdLocalFileSystem;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn resolve_initial_picker_dir_handles_existing_dir_parent_and_missing_paths() {
        assert_eq!(StdLocalFileSystem::resolve_initial_picker_dir(None), None);
        assert_eq!(
            StdLocalFileSystem::resolve_initial_picker_dir(Some("   ")),
            None
        );

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!("milu_deer_picker_test_{stamp}"));
        let nested = root.join("sub");
        fs::create_dir_all(&nested).expect("create temp dirs");

        let nested_str = nested.to_string_lossy().to_string();
        assert_eq!(
            StdLocalFileSystem::resolve_initial_picker_dir(Some(&nested_str)),
            Some(nested.clone())
        );

        let missing_leaf = nested.join("not_created_yet");
        let missing_leaf_str = missing_leaf.to_string_lossy().to_string();
        assert_eq!(
            StdLocalFileSystem::resolve_initial_picker_dir(Some(&missing_leaf_str)),
            Some(nested.clone())
        );

        let completely_missing = root.join("no_such_parent").join("leaf");
        let completely_missing_str = completely_missing.to_string_lossy().to_string();
        assert_eq!(
            StdLocalFileSystem::resolve_initial_picker_dir(Some(&completely_missing_str)),
            None
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn classifies_windows_dehydrated_cloud_placeholder_attributes() {
        use super::{
            WIN_FILE_ATTRIBUTE_OFFLINE, WIN_FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
            WIN_FILE_ATTRIBUTE_RECALL_ON_OPEN, is_dehydrated_cloud_placeholder_attrs,
        };

        const FILE_ATTRIBUTE_ARCHIVE: u32 = 0x20;
        const FILE_ATTRIBUTE_PINNED: u32 = 0x0008_0000;
        const FILE_ATTRIBUTE_UNPINNED: u32 = 0x0010_0000;

        assert!(!is_dehydrated_cloud_placeholder_attrs(FILE_ATTRIBUTE_ARCHIVE));
        assert!(!is_dehydrated_cloud_placeholder_attrs(
            FILE_ATTRIBUTE_ARCHIVE | FILE_ATTRIBUTE_PINNED
        ));
        assert!(!is_dehydrated_cloud_placeholder_attrs(
            FILE_ATTRIBUTE_ARCHIVE | FILE_ATTRIBUTE_UNPINNED
        ));
        assert!(is_dehydrated_cloud_placeholder_attrs(
            FILE_ATTRIBUTE_ARCHIVE | WIN_FILE_ATTRIBUTE_OFFLINE
        ));
        assert!(is_dehydrated_cloud_placeholder_attrs(
            FILE_ATTRIBUTE_ARCHIVE | WIN_FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
        ));
        assert!(is_dehydrated_cloud_placeholder_attrs(
            FILE_ATTRIBUTE_ARCHIVE | WIN_FILE_ATTRIBUTE_RECALL_ON_OPEN
        ));
    }
}
