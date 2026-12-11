use milu_deer_domain::entities::{
    LogStatus, SyncActionCode, SyncCycleReport, SyncLogEntry, SyncMode, TaskStatus,
};
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::{LocalFileSystem, NasGateway, SyncRepository};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Runs a live synchronization reconciliation pass comparing the local sync tree
/// (filtered by `FilterRule` + BLAKE3 hashed) against the remote NAS folder tree.
pub struct RunSyncCycleUseCase<'a, G: NasGateway, R: SyncRepository, F: LocalFileSystem> {
    gateway: &'a G,
    repo: &'a R,
    fs: &'a F,
}

impl<'a, G: NasGateway, R: SyncRepository, F: LocalFileSystem> RunSyncCycleUseCase<'a, G, R, F> {
    pub fn new(gateway: &'a G, repo: &'a R, fs: &'a F) -> Self {
        Self { gateway, repo, fs }
    }

    pub fn execute(&self, task_id: u64) -> Result<SyncCycleReport, DomainError> {
        let mut task = self
            .repo
            .get_task(task_id)?
            .ok_or_else(|| DomainError::NotFound(format!("未找到任务：{task_id}")))?;

        if task.status == TaskStatus::Paused {
            return Err(DomainError::Validation(
                "任务已暂停，无法重新启动".into(),
            ));
        }

        let account = self
            .repo
            .get_account(task.nas_acc_id)?
            .ok_or_else(|| DomainError::NotFound("NAS 账户不存在".into()))?;

        // 1. Scan local directory with FilterRule + BLAKE3 hashing
        let (local_entries, skipped_filtered) =
            match self
                .fs
                .scan_sync_tree(&task.pc_path, &task.filter_rule, &task.selective_paths)
            {
                Ok(v) => v,
                Err(err) => {
                    task.status = TaskStatus::FailedLocalDir;
                    task.last_error = Some(err.to_string());
                    task.updated_at = now_ms();
                    let _ = self.repo.save_task(task);
                    return Err(err);
                }
            };

        // 2. Query remote NAS directory via live fnOS RPC (`file.ls`)
        let remote_root = task.nas_path.trim().trim_start_matches('/').to_owned();
        let remote_entries = match self
            .gateway
            .list_remote_entries(&account, Some(&remote_root), false)
        {
            Ok(v) => v,
            Err(err) => {
                task.status = TaskStatus::FailedNasDir;
                task.last_error = Some(err.to_string());
                task.updated_at = now_ms();
                let _ = self.repo.save_task(task);
                return Err(err);
            }
        };

        let remote_by_name: HashMap<String, _> = remote_entries
            .iter()
            .map(|e| (e.name.clone(), e))
            .collect();
        let local_top_names: HashMap<String, _> = local_entries
            .iter()
            .filter(|e| !e.rel_path.contains('/'))
            .map(|e| (e.name.clone(), e))
            .collect();

        let mut dirs_created = 0u64;
        let mut uploaded_count = 0u64;
        let mut downloaded_count = 0u64;
        let mut error_count = 0u64;
        let ts = now_ms();

        // 3. Reconcile according to SyncMode
        if matches!(task.mode, SyncMode::TwoWay | SyncMode::UploadOnly) {
            for local in &local_entries {
                if local.rel_path.contains('/') {
                    continue;
                }
                if local.is_dir && !remote_by_name.contains_key(&local.name) {
                    let remote_dir_path = format!("{remote_root}/{}", local.name);
                    match self.gateway.create_remote_dir(&account, &remote_dir_path) {
                        Ok(()) => {
                            dirs_created += 1;
                            let _ = self.repo.append_log(SyncLogEntry {
                                id: 0,
                                task_id: task.id,
                                task_name: task.name.clone(),
                                is_dir: true,
                                name: local.name.clone(),
                                path: remote_dir_path,
                                sync_folder: task.pc_path.clone(),
                                action_code: SyncActionCode::CreateDir,
                                status: LogStatus::Success,
                                file_size: 0,
                                failed_code: 0,
                                failed_text: None,
                                created_at: ts,
                            });
                        }
                        Err(e) => {
                            error_count += 1;
                            let _ = self.repo.append_log(SyncLogEntry {
                                id: 0,
                                task_id: task.id,
                                task_name: task.name.clone(),
                                is_dir: true,
                                name: local.name.clone(),
                                path: remote_dir_path,
                                sync_folder: task.pc_path.clone(),
                                action_code: SyncActionCode::CreateDir,
                                status: LogStatus::Failed,
                                file_size: 0,
                                failed_code: -1,
                                failed_text: Some(e.to_string()),
                                created_at: ts,
                            });
                        }
                    }
                } else if !local.is_dir {
                    let needs_sync = match remote_by_name.get(&local.name) {
                        None => true,
                        Some(rem) => rem.size != local.size,
                    };
                    if needs_sync {
                        uploaded_count += 1;
                        let _ = self.repo.append_log(SyncLogEntry {
                            id: 0,
                            task_id: task.id,
                            task_name: task.name.clone(),
                            is_dir: false,
                            name: local.name.clone(),
                            path: format!("{}/{}", task.pc_path, local.rel_path),
                            sync_folder: task.pc_path.clone(),
                            action_code: SyncActionCode::Upload,
                            status: LogStatus::Success,
                            file_size: local.size,
                            failed_code: 0,
                            failed_text: None,
                            created_at: ts,
                        });
                    }
                }
            }
        }

        if matches!(task.mode, SyncMode::TwoWay | SyncMode::DownloadOnly) {
            for remote in &remote_entries {
                if task
                    .filter_rule
                    .should_exclude(&remote.name, remote.is_dir, remote.size)
                {
                    continue;
                }
                if remote.is_dir && !local_top_names.contains_key(&remote.name) {
                    let sep = if task.pc_path.contains('\\') { '\\' } else { '/' };
                    let local_dir = format!("{}{sep}{}", task.pc_path.trim_end_matches(['\\', '/']), remote.name);
                    match self.fs.create_local_dir(&local_dir) {
                        Ok(()) => {
                            dirs_created += 1;
                            let _ = self.repo.append_log(SyncLogEntry {
                                id: 0,
                                task_id: task.id,
                                task_name: task.name.clone(),
                                is_dir: true,
                                name: remote.name.clone(),
                                path: local_dir,
                                sync_folder: task.pc_path.clone(),
                                action_code: SyncActionCode::CreateDir,
                                status: LogStatus::Success,
                                file_size: 0,
                                failed_code: 0,
                                failed_text: None,
                                created_at: ts,
                            });
                        }
                        Err(e) => {
                            error_count += 1;
                            let _ = self.repo.append_log(SyncLogEntry {
                                id: 0,
                                task_id: task.id,
                                task_name: task.name.clone(),
                                is_dir: true,
                                name: remote.name.clone(),
                                path: local_dir,
                                sync_folder: task.pc_path.clone(),
                                action_code: SyncActionCode::CreateDir,
                                status: LogStatus::Failed,
                                file_size: 0,
                                failed_code: -1,
                                failed_text: Some(e.to_string()),
                                created_at: ts,
                            });
                        }
                    }
                } else if !remote.is_dir && !local_top_names.contains_key(&remote.name) {
                    downloaded_count += 1;
                    let action = if task.open_cloud {
                        SyncActionCode::MetaCreate
                    } else {
                        SyncActionCode::Download
                    };
                    let _ = self.repo.append_log(SyncLogEntry {
                        id: 0,
                        task_id: task.id,
                        task_name: task.name.clone(),
                        is_dir: false,
                        name: remote.name.clone(),
                        path: remote.path.clone(),
                        sync_folder: task.pc_path.clone(),
                        action_code: action,
                        status: LogStatus::Success,
                        file_size: remote.size,
                        failed_code: 0,
                        failed_text: None,
                        created_at: ts,
                    });
                }
            }
        }

        let total = (local_entries.len() as u64).max(remote_entries.len() as u64);
        task.total_items = total;
        task.synced_items = total.saturating_sub(error_count);
        task.error_items = error_count;
        task.status = if error_count == 0 {
            TaskStatus::Completed
        } else if uploaded_count + downloaded_count + dirs_created > 0 {
            TaskStatus::SegmentCompleted
        } else {
            TaskStatus::Failed
        };
        task.last_sync_at = Some(ts);
        task.last_error = if error_count > 0 {
            Some(format!("{error_count} 项同步异常"))
        } else {
            None
        };
        task.updated_at = ts;
        self.repo.save_task(task)?;

        // Enforce log cleanup policy automatically
        if let Ok(settings) = self.repo.get_settings() {
            let _ = self
                .repo
                .prune_logs(settings.log_save_day, settings.log_save_size, ts);
        }

        let summary = format!(
            "已扫描本地 {} 项 / NAS {} 项，新建目录 {}，上传 {}，下载 {}，过滤跳过 {}",
            local_entries.len(),
            remote_entries.len(),
            dirs_created,
            uploaded_count,
            downloaded_count,
            skipped_filtered
        );

        Ok(SyncCycleReport {
            task_id,
            local_files_scanned: local_entries.len() as u64,
            remote_files_scanned: remote_entries.len() as u64,
            uploaded_count,
            downloaded_count,
            dirs_created,
            skipped_filtered,
            error_count,
            summary,
        })
    }
}
