use crate::use_cases::RefreshNasTokenUseCase;
use milu_deer_domain::entities::{
    CloudState, CloudVfsAction, LogStatus, SyncActionCode, SyncLogEntry, SyncMode, SyncTask,
    SyncedEntryState, TaskStatus,
};
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::{
    FileStatusPublisher, LocalFileSystem, NasGateway, SyncRepository, SyncTransferSession,
};
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn normalize_remote_root(nas_path: &str) -> String {
    let trimmed = nas_path.trim().replace('\\', "/");
    let trimmed = trimmed.trim_matches('/');
    if trimmed.is_empty() {
        "/".to_owned()
    } else {
        format!("/{trimmed}")
    }
}

fn join_remote(root: &str, rel: &str) -> String {
    let r = root.trim_end_matches('/');
    let rel_clean = rel.trim_start_matches('/');
    if r.is_empty() {
        format!("/{rel_clean}")
    } else {
        format!("{r}/{rel_clean}")
    }
}

fn join_local(root: &str, rel: &str) -> String {
    let clean_root = root.trim_end_matches(['/', '\\']);
    let clean_rel = rel.trim_start_matches(['/', '\\']);
    format!("{clean_root}/{clean_rel}")
}

fn normalize_rel(rel: &str) -> String {
    rel.trim()
        .replace('\\', "/")
        .trim_matches('/')
        .to_owned()
}

fn file_name_of(rel: &str) -> String {
    rel.rsplit('/').next().unwrap_or(rel).to_owned()
}

/// Summary returned by [`ManageCloudFileUseCase`] after completing a user-triggered
/// on-demand cloud action (`Hydrate` / `Dehydrate` / `Pin` / `Unpin`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudActionResult {
    pub action: CloudVfsAction,
    pub hydrated_files: u64,
    pub dehydrated_files: u64,
    pub state_changed_entries: u64,
    pub skipped_dirty_or_pinned: u64,
    pub summary: String,
}

/// Executes on-demand cloud file operations (hydration, dehydration, pinning, unpinning)
/// for a `SyncMode::TwoWay` task with `open_cloud = true`.
pub struct ManageCloudFileUseCase<'a, G: NasGateway, R: SyncRepository, F: LocalFileSystem> {
    gateway: &'a G,
    repo: &'a R,
    fs: &'a F,
    status_publisher: Option<&'a dyn FileStatusPublisher>,
}

impl<'a, G: NasGateway, R: SyncRepository, F: LocalFileSystem>
    ManageCloudFileUseCase<'a, G, R, F>
{
    pub fn new(gateway: &'a G, repo: &'a R, fs: &'a F) -> Self {
        Self {
            gateway,
            repo,
            fs,
            status_publisher: None,
        }
    }

    pub fn with_status_publisher(mut self, publisher: &'a dyn FileStatusPublisher) -> Self {
        self.status_publisher = Some(publisher);
        self
    }

    /// Hydrates a single `CloudOnly` file on demand (invoked by the FUSE3 driver on `open()`).
    /// Returns the updated `SyncedEntryState` if hydration succeeded or the file was already local.
    pub fn hydrate_file_on_demand(
        &self,
        task_id: u64,
        rel_path: &str,
        cache_root: &str,
    ) -> Result<SyncedEntryState, DomainError> {
        let rel = normalize_rel(rel_path);
        let mut task = self.load_cloud_task(task_id)?;
        if task.status == TaskStatus::Paused {
            return Err(DomainError::Validation(
                "同步任务已暂停，无法按需下载文件".into(),
            ));
        }

        let Some(idx) = task
            .sync_snapshot
            .iter()
            .position(|e| !e.is_dir && normalize_rel(&e.rel_path) == rel)
        else {
            return Err(DomainError::NotFound(format!("未找到云端文件：{rel}")));
        };

        if task.sync_snapshot[idx].cloud_state != CloudState::CloudOnly {
            return Ok(task.sync_snapshot[idx].clone());
        }

        let target_state = CloudState::Hydrated;
        let updated = self.download_entries(&mut task, &[idx], cache_root, target_state)?;
        let saved = self.repo.save_task(task)?;
        if let Some(publisher) = self.status_publisher {
            publisher.upsert_task(&saved);
        }
        updated
            .into_iter()
            .next()
            .ok_or_else(|| DomainError::Storage(format!("按需下载文件失败：{rel}")))
    }

    /// Executes `Hydrate`, `Dehydrate`, `Pin`, or `Unpin` on a file or recursively on a folder.
    pub fn execute_action(
        &self,
        task_id: u64,
        rel_path: &str,
        cache_root: &str,
        action: CloudVfsAction,
    ) -> Result<CloudActionResult, DomainError> {
        let rel = normalize_rel(rel_path);
        let mut task = self.load_cloud_task(task_id)?;

        let target_indices = matching_indices(&task.sync_snapshot, &rel);
        if target_indices.is_empty() {
            return Err(DomainError::NotFound(format!(
                "未找到匹配的按需同步条目：{rel}"
            )));
        }

        let single_file = target_indices.len() == 1 && !task.sync_snapshot[target_indices[0]].is_dir;

        match action {
            CloudVfsAction::Hydrate => {
                if task.status == TaskStatus::Paused {
                    return Err(DomainError::Validation(
                        "同步任务已暂停，无法下载云端文件".into(),
                    ));
                }
                let to_download: Vec<usize> = target_indices
                    .iter()
                    .copied()
                    .filter(|&i| {
                        !task.sync_snapshot[i].is_dir
                            && task.sync_snapshot[i].cloud_state == CloudState::CloudOnly
                    })
                    .collect();
                let hydrated = if to_download.is_empty() {
                    0
                } else {
                    self.download_entries(&mut task, &to_download, cache_root, CloudState::Hydrated)?
                        .len() as u64
                };
                task.updated_at = now_ms();
                let saved = self.repo.save_task(task)?;
                if let Some(publisher) = self.status_publisher {
                    publisher.upsert_task(&saved);
                }
                Ok(CloudActionResult {
                    action,
                    hydrated_files: hydrated,
                    dehydrated_files: 0,
                    state_changed_entries: hydrated,
                    skipped_dirty_or_pinned: 0,
                    summary: format!("已下载 {hydrated} 个文件到本地"),
                })
            }
            CloudVfsAction::Pin => {
                if task.status == TaskStatus::Paused {
                    return Err(DomainError::Validation(
                        "同步任务已暂停，无法固定云端文件".into(),
                    ));
                }
                let to_download: Vec<usize> = target_indices
                    .iter()
                    .copied()
                    .filter(|&i| {
                        !task.sync_snapshot[i].is_dir
                            && task.sync_snapshot[i].cloud_state == CloudState::CloudOnly
                    })
                    .collect();
                let hydrated = if to_download.is_empty() {
                    0
                } else {
                    self.download_entries(&mut task, &to_download, cache_root, CloudState::Pinned)?
                        .len() as u64
                };
                let mut changed = hydrated;
                for &i in &target_indices {
                    if task.sync_snapshot[i].cloud_state != CloudState::Pinned {
                        task.sync_snapshot[i].cloud_state = CloudState::Pinned;
                        changed += 1;
                    }
                }
                task.updated_at = now_ms();
                let saved = self.repo.save_task(task)?;
                if let Some(publisher) = self.status_publisher {
                    publisher.upsert_task(&saved);
                }
                Ok(CloudActionResult {
                    action,
                    hydrated_files: hydrated,
                    dehydrated_files: 0,
                    state_changed_entries: changed,
                    skipped_dirty_or_pinned: 0,
                    summary: format!("已将 {changed} 项设为始终存储本地（新下载 {hydrated} 个）"),
                })
            }
            CloudVfsAction::Unpin => {
                let mut changed = 0u64;
                for &i in &target_indices {
                    if task.sync_snapshot[i].cloud_state == CloudState::Pinned {
                        task.sync_snapshot[i].cloud_state = CloudState::Hydrated;
                        changed += 1;
                    }
                }
                task.updated_at = now_ms();
                let saved = self.repo.save_task(task)?;
                if let Some(publisher) = self.status_publisher {
                    publisher.upsert_task(&saved);
                }
                Ok(CloudActionResult {
                    action,
                    hydrated_files: 0,
                    dehydrated_files: 0,
                    state_changed_entries: changed,
                    skipped_dirty_or_pinned: 0,
                    summary: format!("已取消 {changed} 项的始终存储本地锁定"),
                })
            }
            CloudVfsAction::Dehydrate => {
                let (local_entries, _) = self
                    .fs
                    .scan_sync_tree(cache_root, &task.filter_rule, &task.selective_paths)
                    .unwrap_or_default();
                let local_map: BTreeMap<String, _> = local_entries
                    .into_iter()
                    .map(|e| (normalize_rel(&e.rel_path), e))
                    .collect();

                let mut dehydrated = 0u64;
                let mut skipped = 0u64;

                for &i in &target_indices {
                    let entry = &mut task.sync_snapshot[i];
                    if entry.is_dir {
                        continue;
                    }
                    if entry.cloud_state == CloudState::CloudOnly {
                        continue;
                    }
                    if entry.cloud_state == CloudState::Pinned {
                        if single_file {
                            return Err(DomainError::Validation(
                                "该文件已设为“始终存储本地”，请先取消锁定再释放空间".into(),
                            ));
                        }
                        skipped += 1;
                        continue;
                    }

                    let entry_rel = normalize_rel(&entry.rel_path);
                    if let Some(local) = local_map.get(&entry_rel) {
                        let dirty = local.size != entry.local_size
                            || (!local.blake3_hex.is_empty()
                                && !entry.local_blake3.is_empty()
                                && local.blake3_hex != entry.local_blake3)
                            || (local.mtime - entry.local_mtime).abs() > 1;
                        if dirty {
                            if single_file {
                                return Err(DomainError::Validation(
                                    "文件存在尚未上传到 NAS 的本地修改，暂无法释放空间".into(),
                                ));
                            }
                            skipped += 1;
                            continue;
                        }
                    }

                    let cache_full = join_local(cache_root, &entry_rel);
                    let _ = self.fs.delete_local_path(&cache_full, false);
                    entry.cloud_state = CloudState::CloudOnly;
                    entry.local_size = 0;
                    entry.local_mtime = 0;
                    entry.local_blake3.clear();
                    dehydrated += 1;
                }

                task.updated_at = now_ms();
                let saved = self.repo.save_task(task)?;
                if let Some(publisher) = self.status_publisher {
                    publisher.upsert_task(&saved);
                }
                Ok(CloudActionResult {
                    action,
                    hydrated_files: 0,
                    dehydrated_files: dehydrated,
                    state_changed_entries: dehydrated,
                    skipped_dirty_or_pinned: skipped,
                    summary: format!(
                        "已释放 {dehydrated} 个文件的本地空间（跳过 {skipped} 个锁定或未同步文件）"
                    ),
                })
            }
        }
    }

    fn load_cloud_task(&self, task_id: u64) -> Result<SyncTask, DomainError> {
        let task = self
            .repo
            .get_task(task_id)?
            .ok_or_else(|| DomainError::NotFound(format!("未找到任务：{task_id}")))?;
        if task.mode != SyncMode::TwoWay || !task.open_cloud {
            return Err(DomainError::Validation(
                "仅开启“按需同步”的双向同步任务支持此操作".into(),
            ));
        }
        Ok(task)
    }

    fn open_session_with_refresh(
        &self,
        nas_acc_id: u64,
        remote_root: &str,
    ) -> Result<Box<dyn SyncTransferSession>, DomainError> {
        let account = self
            .repo
            .get_account(nas_acc_id)?
            .ok_or_else(|| DomainError::NotFound("NAS 账户不存在".into()))?;
        match self.gateway.open_sync_session(&account, remote_root) {
            Ok(sess) => Ok(sess),
            Err(DomainError::Authentication(_)) if !account.long_token.trim().is_empty() => {
                let fresh = RefreshNasTokenUseCase::new(self.gateway, self.repo).execute(&account)?;
                self.gateway.open_sync_session(&fresh, remote_root)
            }
            Err(err) => Err(err),
        }
    }

    fn download_entries(
        &self,
        task: &mut SyncTask,
        indices: &[usize],
        cache_root: &str,
        target_state: CloudState,
    ) -> Result<Vec<SyncedEntryState>, DomainError> {
        self.fs.ensure_directory(cache_root)?;
        let remote_root = normalize_remote_root(&task.nas_path);
        let settings = self.repo.get_settings().unwrap_or_default();
        let download_limit_bps = if settings.global_download_speed_limit > 0 {
            Some((settings.global_download_speed_limit as u64).saturating_mul(1024))
        } else {
            None
        };

        let mut session = self.open_session_with_refresh(task.nas_acc_id, &remote_root)?;
        let mut results = Vec::with_capacity(indices.len());

        for &idx in indices {
            let rel = normalize_rel(&task.sync_snapshot[idx].rel_path);
            let remote_full = join_remote(&remote_root, &rel);
            let cache_full = join_local(cache_root, &rel);
            let name = file_name_of(&rel);
            let expected_size = task.sync_snapshot[idx].remote_size;
            let expected_mtime = task.sync_snapshot[idx].remote_mtime;

            if let Some(publisher) = self.status_publisher {
                publisher.mark_path_syncing(task.id, &rel);
            }

            match session.download_file(&remote_full, cache_root, &cache_full, download_limit_bps) {
                Ok((remote_mtime, _bytes)) => {
                    let effective_mtime = if remote_mtime > 0 {
                        remote_mtime
                    } else {
                        expected_mtime
                    };
                    let _ = self.fs.set_file_mtime(&cache_full, effective_mtime);

                    let entry = &mut task.sync_snapshot[idx];
                    entry.local_size = expected_size;
                    entry.local_mtime = effective_mtime;
                    entry.local_blake3.clear();
                    entry.remote_mtime = effective_mtime;
                    entry.cloud_state = target_state;

                    let updated = entry.clone();
                    if let Some(publisher) = self.status_publisher {
                        publisher.mark_path_synced(task.id, &rel, Some(updated.clone()));
                    }
                    let _ = self.repo.append_log(SyncLogEntry {
                        id: 0,
                        task_id: task.id,
                        task_name: task.name.clone(),
                        is_dir: false,
                        name,
                        path: remote_full,
                        sync_folder: task.pc_path.clone(),
                        action_code: SyncActionCode::Download,
                        status: LogStatus::Success,
                        file_size: expected_size,
                        failed_code: 0,
                        failed_text: None,
                        created_at: now_ms(),
                    });
                    results.push(updated);
                }
                Err(err) => {
                    if let Some(publisher) = self.status_publisher {
                        publisher.mark_path_error(task.id, &rel);
                    }
                    let _ = self.repo.append_log(SyncLogEntry {
                        id: 0,
                        task_id: task.id,
                        task_name: task.name.clone(),
                        is_dir: false,
                        name,
                        path: remote_full,
                        sync_folder: task.pc_path.clone(),
                        action_code: SyncActionCode::Download,
                        status: LogStatus::Failed,
                        file_size: expected_size,
                        failed_code: -1,
                        failed_text: Some(err.to_string()),
                        created_at: now_ms(),
                    });
                    return Err(err);
                }
            }
        }

        drop(session);

        // Populate exact local BLAKE3 + size/mtime from cache_root so next sync cycle is 0-diff
        if let Ok((fresh_local, _)) =
            self.fs
                .scan_sync_tree(cache_root, &task.filter_rule, &task.selective_paths)
        {
            let fresh_map: BTreeMap<String, _> = fresh_local
                .into_iter()
                .map(|e| (normalize_rel(&e.rel_path), e))
                .collect();
            for &idx in indices {
                let rel = normalize_rel(&task.sync_snapshot[idx].rel_path);
                if let Some(local) = fresh_map.get(&rel) {
                    task.sync_snapshot[idx].local_size = local.size;
                    task.sync_snapshot[idx].local_mtime = local.mtime;
                    task.sync_snapshot[idx].local_blake3 = local.blake3_hex.clone();
                }
            }
            for item in &mut results {
                let rel = normalize_rel(&item.rel_path);
                if let Some(local) = fresh_map.get(&rel) {
                    item.local_size = local.size;
                    item.local_mtime = local.mtime;
                    item.local_blake3 = local.blake3_hex.clone();
                }
            }
        }

        Ok(results)
    }
}

fn matching_indices(snapshot: &[SyncedEntryState], rel: &str) -> Vec<usize> {
    if rel.is_empty() {
        return (0..snapshot.len()).collect();
    }
    let prefix = format!("{rel}/");
    snapshot
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let norm = normalize_rel(&e.rel_path);
            if norm == rel || norm.starts_with(&prefix) {
                Some(i)
            } else {
                None
            }
        })
        .collect()
}
