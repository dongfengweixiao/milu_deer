use crate::use_cases::RefreshNasTokenUseCase;
use milu_deer_domain::entities::{
    CloudState, LocalFileEntry, LogStatus, RemoteSyncEntry, SyncActionCode, SyncCycleReport,
    SyncLogEntry, SyncMode, SyncTask, SyncedEntryState, TaskStatus, format_conflict_copy_name,
};
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::{
    FileStatusPublisher, LocalFileSystem, NasGateway, SyncRepository, SyncTransferSession,
};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

/// Proactively refresh fnOS short-lived access tokens after 6 hours (well before their ~12h TTL)
/// using the long-lived `long_token` via `user.tokenLogin`.
const PROACTIVE_TOKEN_REFRESH_AGE_MS: i64 = 6 * 3_600 * 1_000;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Formats Unix seconds (UTC+8 / local-neutral civil date) as `YYYY-MM-DD HH-MM-SS`
/// matching `fn-sync-client.exe` conflicted copy naming without external date crates.
fn format_conflict_timestamp(unix_secs: i64) -> String {
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm)
    let secs = unix_secs.max(0);
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02} {hh:02}-{mm:02}-{ss:02}")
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
    let sep = if root.contains('\\') { '\\' } else { '/' };
    let clean_root = root.trim_end_matches(['\\', '/']);
    let rel_os = if sep == '\\' {
        rel.replace('/', "\\")
    } else {
        rel.to_owned()
    };
    format!("{clean_root}{sep}{rel_os}")
}

fn rel_depth(rel: &str) -> usize {
    rel.split('/').filter(|s| !s.is_empty()).count()
}

fn file_name_of(rel: &str) -> String {
    rel.rsplit('/').next().unwrap_or(rel).to_owned()
}

fn parent_rel_of(rel: &str) -> Option<&str> {
    rel.rsplit_once('/').map(|(p, _)| p)
}

fn matches_selective(rel: &str, selective_paths: &[String]) -> bool {
    if selective_paths.is_empty() {
        return true;
    }
    selective_paths.iter().any(|allowed| {
        let clean = allowed.trim().trim_matches('/').replace('\\', "/");
        clean.is_empty()
            || rel == clean
            || rel.starts_with(&format!("{clean}/"))
            || clean.starts_with(&format!("{rel}/"))
    })
}

fn local_changed_since_baseline(local: &LocalFileEntry, prev: &SyncedEntryState) -> bool {
    if local.size != prev.local_size {
        return true;
    }
    if !local.blake3_hex.is_empty() && !prev.local_blake3.is_empty() {
        return local.blake3_hex != prev.local_blake3;
    }
    (local.mtime - prev.local_mtime).abs() > 1
}

fn remote_changed_since_baseline(remote: &RemoteSyncEntry, prev: &SyncedEntryState) -> bool {
    if remote.size != prev.remote_size {
        return true;
    }
    (remote.mtime - prev.remote_mtime).abs() > 1
}

#[derive(Default)]
struct CycleStats {
    uploaded_count: u64,
    downloaded_count: u64,
    deleted_local_count: u64,
    deleted_remote_count: u64,
    conflict_count: u64,
    dirs_created: u64,
    error_count: u64,
    bytes_uploaded: u64,
    bytes_downloaded: u64,
}

/// Runs a full three-mode synchronization pass (`TwoWay`, `DownloadOnly`, `UploadOnly`)
/// using the live 飞牛同步 `/sync/*` ECDH binary transfer protocol.
pub struct RunSyncCycleUseCase<'a, G: NasGateway, R: SyncRepository, F: LocalFileSystem> {
    gateway: &'a G,
    repo: &'a R,
    fs: &'a F,
    status_publisher: Option<&'a dyn FileStatusPublisher>,
    local_root_override: Option<&'a str>,
    pending_cloud_deletions: Option<&'a BTreeSet<String>>,
}

impl<'a, G: NasGateway, R: SyncRepository, F: LocalFileSystem> RunSyncCycleUseCase<'a, G, R, F> {
    pub fn new(gateway: &'a G, repo: &'a R, fs: &'a F) -> Self {
        Self {
            gateway,
            repo,
            fs,
            status_publisher: None,
            local_root_override: None,
            pending_cloud_deletions: None,
        }
    }

    pub fn with_status_publisher(mut self, publisher: &'a dyn FileStatusPublisher) -> Self {
        self.status_publisher = Some(publisher);
        self
    }

    /// Overrides the physical local directory scanned & written during sync.
    /// Used on Linux when `task.open_cloud == true` so the sync engine operates on the
    /// backing cache directory instead of recursing through the mounted FUSE3 filesystem.
    pub fn with_local_root_override(mut self, root: &'a str) -> Self {
        self.local_root_override = Some(root);
        self
    }

    /// Supplies relative paths of `CloudOnly` placeholders explicitly deleted by the user
    /// through the FUSE3 virtual filesystem so the sync cycle propagates deletion to NAS.
    pub fn with_pending_cloud_deletions(mut self, paths: &'a BTreeSet<String>) -> Self {
        self.pending_cloud_deletions = Some(paths);
        self
    }

    fn is_pending_cloud_deletion(&self, rel: &str) -> bool {
        self.pending_cloud_deletions
            .is_some_and(|set| set.contains(rel))
    }

    fn publish_task(&self, task: &SyncTask) {
        if let Some(publisher) = self.status_publisher {
            publisher.upsert_task(task);
        }
    }

    fn publish_begin_cycle(&self, task: &SyncTask) {
        if let Some(publisher) = self.status_publisher {
            publisher.begin_sync_cycle(task.id);
        }
    }

    fn publish_path_syncing(&self, task: &SyncTask, rel: &str) {
        if let Some(publisher) = self.status_publisher {
            publisher.mark_path_syncing(task.id, rel);
        }
    }

    fn publish_path_synced(&self, task: &SyncTask, rel: &str, entry: Option<SyncedEntryState>) {
        if let Some(publisher) = self.status_publisher {
            publisher.mark_path_synced(task.id, rel, entry);
        }
    }

    fn publish_path_error(&self, task: &SyncTask, rel: &str) {
        if let Some(publisher) = self.status_publisher {
            publisher.mark_path_error(task.id, rel);
        }
    }

    fn publish_path_conflict(&self, task: &SyncTask, rel: &str) {
        if let Some(publisher) = self.status_publisher {
            publisher.mark_path_conflict(task.id, rel);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn log_action(
        &self,
        task_id: u64,
        task_name: &str,
        sync_folder: &str,
        is_dir: bool,
        name: String,
        path: String,
        action_code: SyncActionCode,
        file_size: u64,
        err: Option<String>,
    ) {
        let (status, failed_code, failed_text) = match err {
            None => (LogStatus::Success, 0, None),
            Some(msg) => (LogStatus::Failed, -1, Some(msg)),
        };
        let _ = self.repo.append_log(SyncLogEntry {
            id: 0,
            task_id,
            task_name: task_name.to_owned(),
            is_dir,
            name,
            path,
            sync_folder: sync_folder.to_owned(),
            action_code,
            status,
            file_size,
            failed_code,
            failed_text,
            created_at: now_ms(),
        });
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

        let mut account = self
            .repo
            .get_account(task.nas_acc_id)?
            .ok_or_else(|| DomainError::NotFound("NAS 账户不存在".into()))?;

        // Proactively renew the short-lived access token when older than 6 hours so long idle
        // sessions stay authenticated seamlessly without tripping AccountError.
        let mut refreshed_this_cycle = false;
        let age_ms = now_ms().saturating_sub(account.updated_at);
        if account.updated_at > 0
            && age_ms >= PROACTIVE_TOKEN_REFRESH_AGE_MS
            && !account.long_token.trim().is_empty()
        {
            if let Ok(fresh) = RefreshNasTokenUseCase::new(self.gateway, self.repo).execute(&account)
            {
                account = fresh;
                refreshed_this_cycle = true;
            }
        }

        let settings = self.repo.get_settings().unwrap_or_default();
        let upload_limit_bps = if settings.global_upload_speed_limit > 0 {
            Some((settings.global_upload_speed_limit as u64).saturating_mul(1024))
        } else {
            None
        };
        let download_limit_bps = if settings.global_download_speed_limit > 0 {
            Some((settings.global_download_speed_limit as u64).saturating_mul(1024))
        } else {
            None
        };

        let effective_local_root = self
            .local_root_override
            .unwrap_or(&task.pc_path)
            .to_owned();

        // Ensure local root (or FUSE3 backing cache root) exists before scanning
        if let Err(err) = self.fs.ensure_directory(&effective_local_root) {
            task.status = TaskStatus::FailedLocalDir;
            task.last_error = Some(err.to_string());
            task.updated_at = now_ms();
            self.publish_task(&task);
            let _ = self.repo.save_task(task);
            return Err(err);
        }

        let was_already_completed =
            task.status == TaskStatus::Completed && task.last_sync_at.is_some();

        // Mark task as Syncing upfront on initial / non-completed syncs so UI reflects progress
        if !was_already_completed {
            task.status = TaskStatus::Syncing;
            task.last_error = None;
            task.updated_at = now_ms();
            self.publish_task(&task);
            self.publish_begin_cycle(&task);
            let _ = self.repo.save_task(task.clone());
        }

        // 1. Scan local tree with FilterRule + selective_paths + BLAKE3
        let (local_entries, mut skipped_filtered) =
            match self
                .fs
                .scan_sync_tree(&effective_local_root, &task.filter_rule, &task.selective_paths)
            {
                Ok(v) => v,
                Err(err) => {
                    task.status = TaskStatus::FailedLocalDir;
                    task.last_error = Some(err.to_string());
                    task.updated_at = now_ms();
                    self.publish_task(&task);
                    let _ = self.repo.save_task(task);
                    return Err(err);
                }
            };

        // 2. Open ECDH /sync/event/register session & travel remote tree recursively.
        //    If the NAS rejects `x-user-token` with HTTP 401/403 (short token expired after ~12h),
        //    transparently exchange `long_token` via `user.tokenLogin` and retry once.
        let remote_root = normalize_remote_root(&task.nas_path);
        let (mut session, raw_remote_entries): (Box<dyn SyncTransferSession>, Vec<RemoteSyncEntry>) = {
            let attempt_open_and_travel = |acc: &milu_deer_domain::entities::NasAccount| {
                let mut sess = self.gateway.open_sync_session(acc, &remote_root)?;
                let entries = sess.travel_tree(&remote_root)?;
                Ok::<_, DomainError>((sess, entries))
            };

            match attempt_open_and_travel(&account) {
                Ok(pair) => pair,
                Err(DomainError::Authentication(_))
                    if !refreshed_this_cycle && !account.long_token.trim().is_empty() =>
                {
                    match RefreshNasTokenUseCase::new(self.gateway, self.repo).execute(&account) {
                        Ok(fresh) => {
                            account = fresh;
                            match attempt_open_and_travel(&account) {
                                Ok(pair) => pair,
                                Err(err) => {
                                    task.status = match err {
                                        DomainError::Authentication(_) => TaskStatus::AccountError,
                                        _ => TaskStatus::FailedNasDir,
                                    };
                                    task.last_error = Some(err.to_string());
                                    task.updated_at = now_ms();
                                    self.publish_task(&task);
                                    let _ = self.repo.save_task(task);
                                    return Err(err);
                                }
                            }
                        }
                        Err(refresh_err) => {
                            task.status = match refresh_err {
                                DomainError::Authentication(_) => TaskStatus::AccountError,
                                _ => TaskStatus::Failed,
                            };
                            task.last_error = Some(refresh_err.to_string());
                            task.updated_at = now_ms();
                            self.publish_task(&task);
                            let _ = self.repo.save_task(task);
                            return Err(refresh_err);
                        }
                    }
                }
                Err(err) => {
                    task.status = match err {
                        DomainError::Authentication(_) => TaskStatus::AccountError,
                        _ => TaskStatus::FailedNasDir,
                    };
                    task.last_error = Some(err.to_string());
                    task.updated_at = now_ms();
                    self.publish_task(&task);
                    let _ = self.repo.save_task(task);
                    return Err(err);
                }
            }
        };

        // Filter remote entries using identical FilterRule + selective_paths
        let mut remote_entries = Vec::with_capacity(raw_remote_entries.len());
        for entry in raw_remote_entries {
            if entry.rel_path.is_empty() {
                continue;
            }
            if task
                .filter_rule
                .should_exclude(&entry.rel_path, entry.is_dir, entry.size)
                || !matches_selective(&entry.rel_path, &task.selective_paths)
            {
                skipped_filtered += 1;
                continue;
            }
            remote_entries.push(entry);
        }

        let local_map: BTreeMap<String, LocalFileEntry> = local_entries
            .iter()
            .cloned()
            .map(|e| (e.rel_path.clone(), e))
            .collect();
        let remote_map: BTreeMap<String, RemoteSyncEntry> = remote_entries
            .iter()
            .cloned()
            .map(|e| (e.rel_path.clone(), e))
            .collect();
        let prev_map: BTreeMap<String, SyncedEntryState> = task
            .sync_snapshot
            .iter()
            .cloned()
            .map(|s| (s.rel_path.clone(), s))
            .collect();

        let all_paths: BTreeSet<String> = local_map
            .keys()
            .chain(remote_map.keys())
            .cloned()
            .collect();

        let mut stats = CycleStats::default();
        let mut next_snapshot: BTreeMap<String, SyncedEntryState> = BTreeMap::new();
        let mut dirs_to_delete_local: Vec<String> = Vec::new();
        let mut dirs_to_delete_remote: Vec<String> = Vec::new();

        // If already Completed, only switch status to Syncing when there is an actual diff to transfer
        if was_already_completed {
            let has_cloud_deletions = self
                .pending_cloud_deletions
                .is_some_and(|s| !s.is_empty());
            let has_potential_diff = if task.mode == SyncMode::TwoWay && task.open_cloud {
                has_cloud_deletions
                    || remote_map.len() != prev_map.len()
                    || local_map.iter().any(|(k, l)| {
                        prev_map.get(k).is_none_or(|p| {
                            p.is_dir != l.is_dir
                                || p.cloud_state == CloudState::CloudOnly
                                || (!l.is_dir && local_changed_since_baseline(l, p))
                        })
                    })
                    || remote_map.iter().any(|(k, r)| {
                        prev_map.get(k).is_none_or(|p| {
                            p.is_dir != r.is_dir || (!r.is_dir && remote_changed_since_baseline(r, p))
                        })
                    })
                    || prev_map.iter().any(|(k, p)| {
                        !remote_map.contains_key(k)
                            || (p.cloud_state != CloudState::CloudOnly && !local_map.contains_key(k))
                    })
            } else {
                local_map.len() != prev_map.len()
                    || remote_map.len() != prev_map.len()
                    || local_map.iter().any(|(k, l)| {
                        prev_map.get(k).is_none_or(|p| {
                            p.is_dir != l.is_dir || (!l.is_dir && local_changed_since_baseline(l, p))
                        })
                    })
                    || remote_map.iter().any(|(k, r)| {
                        prev_map.get(k).is_none_or(|p| {
                            p.is_dir != r.is_dir || (!r.is_dir && remote_changed_since_baseline(r, p))
                        })
                    })
            };
            if has_potential_diff {
                task.status = TaskStatus::Syncing;
                task.last_error = None;
                task.updated_at = now_ms();
                self.publish_task(&task);
                self.publish_begin_cycle(&task);
                let _ = self.repo.save_task(task.clone());
            }
        }

        // Phase A: Process directories top-down (shallowest first) so parent dirs exist before files
        let mut dir_paths: Vec<String> = all_paths
            .iter()
            .filter(|p| {
                local_map.get(*p).is_some_and(|e| e.is_dir)
                    || remote_map.get(*p).is_some_and(|e| e.is_dir)
            })
            .cloned()
            .collect();
        dir_paths.sort_by_key(|p| (rel_depth(p), p.clone()));

        for rel in &dir_paths {
            let local = local_map.get(rel);
            let remote = remote_map.get(rel);
            let prev = prev_map.get(rel);
            let local_full = join_local(&effective_local_root, rel);
            let remote_full = join_remote(&remote_root, rel);

            match (task.mode, local, remote) {
                // Both sides already have this directory
                (_, Some(l), Some(r)) if l.is_dir && r.is_dir => {
                    let preserved_state = prev
                        .map(|p| match p.cloud_state {
                            CloudState::Pinned => CloudState::Pinned,
                            _ => CloudState::Hydrated,
                        })
                        .unwrap_or(CloudState::Hydrated);
                    next_snapshot.insert(
                        rel.clone(),
                        SyncedEntryState {
                            rel_path: rel.clone(),
                            is_dir: true,
                            local_size: 0,
                            local_mtime: l.mtime,
                            local_blake3: String::new(),
                            remote_size: 0,
                            remote_mtime: r.mtime,
                            cloud_state: preserved_state,
                        },
                    );
                }
                // Two-way: local-only dir
                (SyncMode::TwoWay, Some(l), None) if l.is_dir => {
                    if prev.is_some() {
                        // Existed previously and was removed on NAS -> schedule local dir deletion
                        dirs_to_delete_local.push(rel.clone());
                    } else {
                        self.publish_path_syncing(&task, rel);
                        match session.create_dir(&remote_full, l.mtime.max(now_secs())) {
                            Ok(()) => {
                                stats.dirs_created += 1;
                                self.log_action(
                                    task.id,
                                    &task.name,
                                    &task.pc_path,
                                    true,
                                    l.name.clone(),
                                    remote_full,
                                    SyncActionCode::CreateDir,
                                    0,
                                    None,
                                );
                                let snap = SyncedEntryState {
                                    rel_path: rel.clone(),
                                    is_dir: true,
                                    local_size: 0,
                                    local_mtime: l.mtime,
                                    local_blake3: String::new(),
                                    remote_size: 0,
                                    remote_mtime: l.mtime,
                                    cloud_state: CloudState::Hydrated,
                                };
                                self.publish_path_synced(&task, rel, Some(snap.clone()));
                                next_snapshot.insert(rel.clone(), snap);
                            }
                            Err(e) => {
                                stats.error_count += 1;
                                self.publish_path_error(&task, rel);
                                self.log_action(
                                    task.id,
                                    &task.name,
                                    &task.pc_path,
                                    true,
                                    l.name.clone(),
                                    remote_full,
                                    SyncActionCode::CreateDir,
                                    0,
                                    Some(e.to_string()),
                                );
                            }
                        }
                    }
                }
                // Two-way: remote-only dir
                (SyncMode::TwoWay, None, Some(r)) if r.is_dir => {
                    let is_cloud_placeholder = task.open_cloud
                        && prev.is_none_or(|p| p.cloud_state == CloudState::CloudOnly)
                        && !self.is_pending_cloud_deletion(rel);
                    if is_cloud_placeholder {
                        // On-demand cloud mode: expose remote directory virtually without creating cache dir
                        next_snapshot.insert(
                            rel.clone(),
                            SyncedEntryState {
                                rel_path: rel.clone(),
                                is_dir: true,
                                local_size: 0,
                                local_mtime: 0,
                                local_blake3: String::new(),
                                remote_size: 0,
                                remote_mtime: r.mtime,
                                cloud_state: CloudState::CloudOnly,
                            },
                        );
                    } else if prev.is_some() {
                        // Existed previously and was removed locally -> schedule remote dir deletion
                        dirs_to_delete_remote.push(rel.clone());
                    } else {
                        self.publish_path_syncing(&task, rel);
                        match self.fs.create_local_dir(&local_full) {
                            Ok(()) => {
                                stats.dirs_created += 1;
                                self.log_action(
                                    task.id,
                                    &task.name,
                                    &task.pc_path,
                                    true,
                                    r.name.clone(),
                                    local_full,
                                    SyncActionCode::CreateDir,
                                    0,
                                    None,
                                );
                                let snap = SyncedEntryState {
                                    rel_path: rel.clone(),
                                    is_dir: true,
                                    local_size: 0,
                                    local_mtime: r.mtime,
                                    local_blake3: String::new(),
                                    remote_size: 0,
                                    remote_mtime: r.mtime,
                                    cloud_state: CloudState::Hydrated,
                                };
                                self.publish_path_synced(&task, rel, Some(snap.clone()));
                                next_snapshot.insert(rel.clone(), snap);
                            }
                            Err(e) => {
                                stats.error_count += 1;
                                self.publish_path_error(&task, rel);
                                self.log_action(
                                    task.id,
                                    &task.name,
                                    &task.pc_path,
                                    true,
                                    r.name.clone(),
                                    local_full,
                                    SyncActionCode::CreateDir,
                                    0,
                                    Some(e.to_string()),
                                );
                            }
                        }
                    }
                }
                // DownloadOnly: remote-only dir -> create locally
                (SyncMode::DownloadOnly, None, Some(r)) if r.is_dir => {
                    self.publish_path_syncing(&task, rel);
                    match self.fs.create_local_dir(&local_full) {
                        Ok(()) => {
                            stats.dirs_created += 1;
                            self.log_action(
                                task.id,
                                &task.name,
                                &task.pc_path,
                                true,
                                r.name.clone(),
                                local_full,
                                SyncActionCode::CreateDir,
                                0,
                                None,
                            );
                            let snap = SyncedEntryState {
                                rel_path: rel.clone(),
                                is_dir: true,
                                local_size: 0,
                                local_mtime: r.mtime,
                                local_blake3: String::new(),
                                remote_size: 0,
                                remote_mtime: r.mtime,
                                cloud_state: CloudState::Hydrated,
                            };
                            self.publish_path_synced(&task, rel, Some(snap.clone()));
                            next_snapshot.insert(rel.clone(), snap);
                        }
                        Err(e) => {
                            stats.error_count += 1;
                            self.publish_path_error(&task, rel);
                            self.log_action(
                                task.id,
                                &task.name,
                                &task.pc_path,
                                true,
                                r.name.clone(),
                                local_full,
                                SyncActionCode::CreateDir,
                                0,
                                Some(e.to_string()),
                            );
                        }
                    }
                }
                // DownloadOnly: local-only dir -> delete if open_mirror, else keep locally
                (SyncMode::DownloadOnly, Some(l), None) if l.is_dir => {
                    if task.open_mirror {
                        dirs_to_delete_local.push(rel.clone());
                    }
                }
                // UploadOnly: local-only dir -> create on NAS
                (SyncMode::UploadOnly, Some(l), None) if l.is_dir => {
                    self.publish_path_syncing(&task, rel);
                    match session.create_dir(&remote_full, l.mtime.max(now_secs())) {
                        Ok(()) => {
                            stats.dirs_created += 1;
                            self.log_action(
                                task.id,
                                &task.name,
                                &task.pc_path,
                                true,
                                l.name.clone(),
                                remote_full,
                                SyncActionCode::CreateDir,
                                0,
                                None,
                            );
                            let snap = SyncedEntryState {
                                rel_path: rel.clone(),
                                is_dir: true,
                                local_size: 0,
                                local_mtime: l.mtime,
                                local_blake3: String::new(),
                                remote_size: 0,
                                remote_mtime: l.mtime,
                                cloud_state: CloudState::Hydrated,
                            };
                            self.publish_path_synced(&task, rel, Some(snap.clone()));
                            next_snapshot.insert(rel.clone(), snap);
                        }
                        Err(e) => {
                            stats.error_count += 1;
                            self.publish_path_error(&task, rel);
                            self.log_action(
                                task.id,
                                &task.name,
                                &task.pc_path,
                                true,
                                l.name.clone(),
                                remote_full,
                                SyncActionCode::CreateDir,
                                0,
                                Some(e.to_string()),
                            );
                        }
                    }
                }
                // UploadOnly: remote-only dir -> delete on NAS if open_mirror, else retain on NAS
                (SyncMode::UploadOnly, None, Some(r)) if r.is_dir => {
                    if task.open_mirror {
                        dirs_to_delete_remote.push(rel.clone());
                    }
                }
                _ => {}
            }
        }

        // Phase B: Process files according to SyncMode + open_mirror + baseline
        let file_paths: Vec<String> = all_paths
            .iter()
            .filter(|p| {
                local_map.get(*p).is_some_and(|e| !e.is_dir)
                    || remote_map.get(*p).is_some_and(|e| !e.is_dir)
            })
            .cloned()
            .collect();

        for rel in &file_paths {
            let local = local_map.get(rel).filter(|e| !e.is_dir);
            let remote = remote_map.get(rel).filter(|e| !e.is_dir);
            let prev = prev_map.get(rel).filter(|e| !e.is_dir);
            let local_full = join_local(&effective_local_root, rel);
            let remote_full = join_remote(&remote_root, rel);
            let name = file_name_of(rel);

            match task.mode {
                SyncMode::TwoWay => {
                    self.reconcile_two_way_file(
                        &task,
                        &effective_local_root,
                        session.as_mut(),
                        rel,
                        &name,
                        &local_full,
                        &remote_full,
                        &remote_root,
                        local,
                        remote,
                        prev,
                        upload_limit_bps,
                        download_limit_bps,
                        &mut stats,
                        &mut next_snapshot,
                    );
                }
                SyncMode::DownloadOnly => {
                    self.reconcile_download_only_file(
                        &task,
                        &effective_local_root,
                        session.as_mut(),
                        rel,
                        &name,
                        &local_full,
                        &remote_full,
                        local,
                        remote,
                        prev,
                        download_limit_bps,
                        &mut stats,
                        &mut next_snapshot,
                    );
                }
                SyncMode::UploadOnly => {
                    self.reconcile_upload_only_file(
                        &task,
                        session.as_mut(),
                        rel,
                        &name,
                        &local_full,
                        &remote_full,
                        local,
                        remote,
                        prev,
                        upload_limit_bps,
                        &mut stats,
                        &mut next_snapshot,
                    );
                }
            }
        }

        // Phase C: Delete directories bottom-up (deepest first)
        dirs_to_delete_local.sort_by(|a, b| rel_depth(b).cmp(&rel_depth(a)).then_with(|| b.cmp(a)));
        for rel in dirs_to_delete_local {
            // Never delete a dir if any synced child survived inside it
            let has_surviving_child = next_snapshot
                .keys()
                .any(|k| k.starts_with(&format!("{rel}/")));
            if has_surviving_child {
                continue;
            }
            let local_full = join_local(&effective_local_root, &rel);
            let name = file_name_of(&rel);
            match self.fs.delete_local_path(&local_full, true) {
                Ok(true) => {
                    stats.deleted_local_count += 1;
                    self.log_action(
                        task.id,
                        &task.name,
                        &task.pc_path,
                        true,
                        name,
                        local_full,
                        SyncActionCode::Delete,
                        0,
                        None,
                    );
                }
                Ok(false) => {
                    // Preserved locally because excluded/filtered content remains (matches 0x29679eb)
                }
                Err(e) => {
                    stats.error_count += 1;
                    self.log_action(
                        task.id,
                        &task.name,
                        &task.pc_path,
                        true,
                        name,
                        local_full,
                        SyncActionCode::Delete,
                        0,
                        Some(e.to_string()),
                    );
                }
            }
        }

        dirs_to_delete_remote
            .sort_by(|a, b| rel_depth(b).cmp(&rel_depth(a)).then_with(|| b.cmp(a)));
        for rel in dirs_to_delete_remote {
            let has_surviving_child = next_snapshot
                .keys()
                .any(|k| k.starts_with(&format!("{rel}/")));
            if has_surviving_child {
                continue;
            }
            let remote_full = join_remote(&remote_root, &rel);
            let name = file_name_of(&rel);
            match session.delete_path(&remote_full) {
                Ok(()) => {
                    stats.deleted_remote_count += 1;
                    self.log_action(
                        task.id,
                        &task.name,
                        &task.pc_path,
                        true,
                        name,
                        remote_full,
                        SyncActionCode::Delete,
                        0,
                        None,
                    );
                }
                Err(e) => {
                    stats.error_count += 1;
                    self.log_action(
                        task.id,
                        &task.name,
                        &task.pc_path,
                        true,
                        name,
                        remote_full,
                        SyncActionCode::Delete,
                        0,
                        Some(e.to_string()),
                    );
                }
            }
        }

        // Explicitly close the ECDH sync session before saving final state
        drop(session);

        // Refresh local BLAKE3 hashes for any newly downloaded files so next cycle is a 0-diff no-op
        if stats.downloaded_count > 0 {
            if let Ok((fresh_local, _)) =
                self.fs
                    .scan_sync_tree(&effective_local_root, &task.filter_rule, &task.selective_paths)
            {
                for entry in fresh_local {
                    if let Some(snap) = next_snapshot.get_mut(&entry.rel_path) {
                        snap.local_size = entry.size;
                        snap.local_mtime = entry.mtime;
                        if !entry.blake3_hex.is_empty() {
                            snap.local_blake3 = entry.blake3_hex;
                        }
                    }
                }
            }
        }

        let ts = now_ms();
        let total = (local_entries.len() as u64)
            .max(remote_entries.len() as u64)
            .max(next_snapshot.len() as u64);
        let next_snapshot_vec: Vec<SyncedEntryState> = next_snapshot.into_values().collect();
        let ops_succeeded = stats.uploaded_count
            + stats.downloaded_count
            + stats.deleted_local_count
            + stats.deleted_remote_count
            + stats.dirs_created
            + stats.conflict_count;
        let snapshot_unchanged = task.sync_snapshot == next_snapshot_vec;
        let should_persist = !(was_already_completed
            && ops_succeeded == 0
            && stats.error_count == 0
            && snapshot_unchanged
            && task.status == TaskStatus::Completed);

        if should_persist {
            task.sync_snapshot = next_snapshot_vec;
            task.total_items = total;
            task.synced_items = total.saturating_sub(stats.error_count);
            task.error_items = stats.error_count;
            task.upload_speed_bps = 0;
            task.download_speed_bps = 0;
            task.status = if stats.error_count == 0 {
                TaskStatus::Completed
            } else if ops_succeeded > 0 {
                TaskStatus::SegmentCompleted
            } else {
                TaskStatus::Failed
            };
            task.last_sync_at = Some(ts);
            task.last_error = if stats.error_count > 0 {
                Some(format!("{} 项同步异常", stats.error_count))
            } else {
                None
            };
            task.updated_at = ts;
            let saved = self.repo.save_task(task)?;
            self.publish_task(&saved);

            // Enforce log cleanup policy automatically
            let _ = self
                .repo
                .prune_logs(settings.log_save_day, settings.log_save_size, ts);
        }

        let summary = format!(
            "上传 {}，下载 {}，本地删除 {}，NAS 删除 {}，冲突副本 {}，新建目录 {}，过滤跳过 {}",
            stats.uploaded_count,
            stats.downloaded_count,
            stats.deleted_local_count,
            stats.deleted_remote_count,
            stats.conflict_count,
            stats.dirs_created,
            skipped_filtered
        );

        Ok(SyncCycleReport {
            task_id,
            local_files_scanned: local_entries.len() as u64,
            remote_files_scanned: remote_entries.len() as u64,
            uploaded_count: stats.uploaded_count,
            downloaded_count: stats.downloaded_count,
            deleted_local_count: stats.deleted_local_count,
            deleted_remote_count: stats.deleted_remote_count,
            conflict_count: stats.conflict_count,
            dirs_created: stats.dirs_created,
            skipped_filtered,
            error_count: stats.error_count,
            bytes_uploaded: stats.bytes_uploaded,
            bytes_downloaded: stats.bytes_downloaded,
            summary,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn do_upload(
        &self,
        task: &milu_deer_domain::entities::SyncTask,
        session: &mut dyn SyncTransferSession,
        rel: &str,
        name: &str,
        local_full: &str,
        remote_full: &str,
        local: &LocalFileEntry,
        cloud_state: CloudState,
        upload_limit_bps: Option<u64>,
        stats: &mut CycleStats,
        next_snapshot: &mut BTreeMap<String, SyncedEntryState>,
    ) {
        self.publish_path_syncing(task, rel);
        match session.upload_file(local_full, remote_full, local.mtime, upload_limit_bps) {
            Ok((remote_mtime, bytes)) => {
                stats.uploaded_count += 1;
                stats.bytes_uploaded += bytes;
                self.log_action(
                    task.id,
                    &task.name,
                    &task.pc_path,
                    false,
                    name.to_owned(),
                    local_full.to_owned(),
                    SyncActionCode::Upload,
                    local.size,
                    None,
                );
                let snap = SyncedEntryState {
                    rel_path: rel.to_owned(),
                    is_dir: false,
                    local_size: local.size,
                    local_mtime: local.mtime,
                    local_blake3: local.blake3_hex.clone(),
                    remote_size: local.size,
                    remote_mtime,
                    cloud_state,
                };
                self.publish_path_synced(task, rel, Some(snap.clone()));
                next_snapshot.insert(rel.to_owned(), snap);
            }
            Err(e) => {
                stats.error_count += 1;
                self.publish_path_error(task, rel);
                self.log_action(
                    task.id,
                    &task.name,
                    &task.pc_path,
                    false,
                    name.to_owned(),
                    local_full.to_owned(),
                    SyncActionCode::Upload,
                    local.size,
                    Some(e.to_string()),
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn do_download(
        &self,
        task: &milu_deer_domain::entities::SyncTask,
        effective_local_root: &str,
        session: &mut dyn SyncTransferSession,
        rel: &str,
        name: &str,
        local_full: &str,
        remote_full: &str,
        remote: &RemoteSyncEntry,
        cloud_state: CloudState,
        download_limit_bps: Option<u64>,
        stats: &mut CycleStats,
        next_snapshot: &mut BTreeMap<String, SyncedEntryState>,
    ) {
        self.publish_path_syncing(task, rel);
        match session.download_file(
            remote_full,
            effective_local_root,
            local_full,
            download_limit_bps,
        ) {
            Ok((remote_mtime, bytes)) => {
                let effective_mtime = if remote_mtime > 0 {
                    remote_mtime
                } else {
                    remote.mtime
                };
                let _ = self.fs.set_file_mtime(local_full, effective_mtime);
                stats.downloaded_count += 1;
                stats.bytes_downloaded += bytes;
                self.log_action(
                    task.id,
                    &task.name,
                    &task.pc_path,
                    false,
                    name.to_owned(),
                    remote_full.to_owned(),
                    SyncActionCode::Download,
                    remote.size,
                    None,
                );
                let snap = SyncedEntryState {
                    rel_path: rel.to_owned(),
                    is_dir: false,
                    local_size: remote.size,
                    local_mtime: effective_mtime,
                    local_blake3: String::new(),
                    remote_size: remote.size,
                    remote_mtime: effective_mtime,
                    cloud_state,
                };
                self.publish_path_synced(task, rel, Some(snap.clone()));
                next_snapshot.insert(rel.to_owned(), snap);
            }
            Err(e) => {
                stats.error_count += 1;
                self.publish_path_error(task, rel);
                self.log_action(
                    task.id,
                    &task.name,
                    &task.pc_path,
                    false,
                    name.to_owned(),
                    remote_full.to_owned(),
                    SyncActionCode::Download,
                    remote.size,
                    Some(e.to_string()),
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn reconcile_two_way_file(
        &self,
        task: &milu_deer_domain::entities::SyncTask,
        effective_local_root: &str,
        session: &mut dyn SyncTransferSession,
        rel: &str,
        name: &str,
        local_full: &str,
        remote_full: &str,
        remote_root: &str,
        local: Option<&LocalFileEntry>,
        remote: Option<&RemoteSyncEntry>,
        prev: Option<&SyncedEntryState>,
        upload_limit_bps: Option<u64>,
        download_limit_bps: Option<u64>,
        stats: &mut CycleStats,
        next_snapshot: &mut BTreeMap<String, SyncedEntryState>,
    ) {
        let kept_local_state = prev
            .map(|p| match p.cloud_state {
                CloudState::Pinned => CloudState::Pinned,
                _ => CloudState::Hydrated,
            })
            .unwrap_or(CloudState::Hydrated);

        match (local, remote, prev) {
            // New local file -> upload (remains Hydrated locally per fnOS on-demand spec)
            (Some(l), None, None) => {
                self.do_upload(
                    task,
                    session,
                    rel,
                    name,
                    local_full,
                    remote_full,
                    l,
                    CloudState::Hydrated,
                    upload_limit_bps,
                    stats,
                    next_snapshot,
                );
            }
            // Local exists, remote missing, existed before -> remote deleted it!
            (Some(l), None, Some(p)) => {
                if p.cloud_state == CloudState::CloudOnly || local_changed_since_baseline(l, p) {
                    // Local modified after remote delete -> upload local version
                    self.do_upload(
                        task,
                        session,
                        rel,
                        name,
                        local_full,
                        remote_full,
                        l,
                        kept_local_state,
                        upload_limit_bps,
                        stats,
                        next_snapshot,
                    );
                } else {
                    // Remote deleted and local unchanged -> delete local file
                    match self.fs.delete_local_path(local_full, false) {
                        Ok(_) => {
                            stats.deleted_local_count += 1;
                            self.log_action(
                                task.id,
                                &task.name,
                                &task.pc_path,
                                false,
                                name.to_owned(),
                                local_full.to_owned(),
                                SyncActionCode::Delete,
                                l.size,
                                None,
                            );
                        }
                        Err(e) => {
                            stats.error_count += 1;
                            self.publish_path_error(task, rel);
                            self.log_action(
                                task.id,
                                &task.name,
                                &task.pc_path,
                                false,
                                name.to_owned(),
                                local_full.to_owned(),
                                SyncActionCode::Delete,
                                l.size,
                                Some(e.to_string()),
                            );
                        }
                    }
                }
            }
            // New remote file -> placeholder if open_cloud, otherwise download
            (None, Some(r), None) => {
                if task.open_cloud {
                    let snap = SyncedEntryState {
                        rel_path: rel.to_owned(),
                        is_dir: false,
                        local_size: 0,
                        local_mtime: 0,
                        local_blake3: String::new(),
                        remote_size: r.size,
                        remote_mtime: r.mtime,
                        cloud_state: CloudState::CloudOnly,
                    };
                    next_snapshot.insert(rel.to_owned(), snap);
                } else {
                    self.do_download(
                        task,
                        effective_local_root,
                        session,
                        rel,
                        name,
                        local_full,
                        remote_full,
                        r,
                        CloudState::Hydrated,
                        download_limit_bps,
                        stats,
                        next_snapshot,
                    );
                }
            }
            // Remote exists, local missing, existed before
            (None, Some(r), Some(p)) => {
                if task.open_cloud
                    && p.cloud_state == CloudState::CloudOnly
                    && !self.is_pending_cloud_deletion(rel)
                {
                    // Still an un-downloaded cloud placeholder; keep virtual entry up to date
                    next_snapshot.insert(
                        rel.to_owned(),
                        SyncedEntryState {
                            rel_path: rel.to_owned(),
                            is_dir: false,
                            local_size: 0,
                            local_mtime: 0,
                            local_blake3: String::new(),
                            remote_size: r.size,
                            remote_mtime: r.mtime,
                            cloud_state: CloudState::CloudOnly,
                        },
                    );
                } else if remote_changed_since_baseline(r, p) {
                    if task.open_cloud {
                        next_snapshot.insert(
                            rel.to_owned(),
                            SyncedEntryState {
                                rel_path: rel.to_owned(),
                                is_dir: false,
                                local_size: 0,
                                local_mtime: 0,
                                local_blake3: String::new(),
                                remote_size: r.size,
                                remote_mtime: r.mtime,
                                cloud_state: CloudState::CloudOnly,
                            },
                        );
                    } else {
                        // Remote modified after local delete -> download remote version
                        self.do_download(
                            task,
                            effective_local_root,
                            session,
                            rel,
                            name,
                            local_full,
                            remote_full,
                            r,
                            CloudState::Hydrated,
                            download_limit_bps,
                            stats,
                            next_snapshot,
                        );
                    }
                } else {
                    // Local deleted and remote unchanged -> delete remote file
                    match session.delete_path(remote_full) {
                        Ok(()) => {
                            stats.deleted_remote_count += 1;
                            self.log_action(
                                task.id,
                                &task.name,
                                &task.pc_path,
                                false,
                                name.to_owned(),
                                remote_full.to_owned(),
                                SyncActionCode::Delete,
                                r.size,
                                None,
                            );
                        }
                        Err(e) => {
                            stats.error_count += 1;
                            self.publish_path_error(task, rel);
                            self.log_action(
                                task.id,
                                &task.name,
                                &task.pc_path,
                                false,
                                name.to_owned(),
                                remote_full.to_owned(),
                                SyncActionCode::Delete,
                                r.size,
                                Some(e.to_string()),
                            );
                        }
                    }
                }
            }
            // Both exist with baseline -> three-way compare
            (Some(l), Some(r), Some(p)) => {
                let l_mod = p.cloud_state == CloudState::CloudOnly
                    || local_changed_since_baseline(l, p);
                let r_mod = remote_changed_since_baseline(r, p);
                match (l_mod, r_mod) {
                    (false, false) => {
                        next_snapshot.insert(
                            rel.to_owned(),
                            SyncedEntryState {
                                rel_path: rel.to_owned(),
                                is_dir: false,
                                local_size: l.size,
                                local_mtime: l.mtime,
                                local_blake3: l.blake3_hex.clone(),
                                remote_size: r.size,
                                remote_mtime: r.mtime,
                                cloud_state: kept_local_state,
                            },
                        );
                    }
                    (true, false) => {
                        self.do_upload(
                            task,
                            session,
                            rel,
                            name,
                            local_full,
                            remote_full,
                            l,
                            kept_local_state,
                            upload_limit_bps,
                            stats,
                            next_snapshot,
                        );
                    }
                    (false, true) => {
                        self.do_download(
                            task,
                            effective_local_root,
                            session,
                            rel,
                            name,
                            local_full,
                            remote_full,
                            r,
                            kept_local_state,
                            download_limit_bps,
                            stats,
                            next_snapshot,
                        );
                    }
                    (true, true) => {
                        // Dual-side modification conflict -> preserve local as Conflicted Copy, upload it, download remote
                        let stamp = format_conflict_timestamp(now_secs());
                        let conflict_name = format_conflict_copy_name(name, &stamp);
                        let conflict_rel = match parent_rel_of(rel) {
                            Some(parent) => format!("{parent}/{conflict_name}"),
                            None => conflict_name.clone(),
                        };
                        let conflict_local_full = join_local(effective_local_root, &conflict_rel);
                        let conflict_remote_full = join_remote(remote_root, &conflict_rel);

                        if let Err(e) = self.fs.copy_local_file(local_full, &conflict_local_full) {
                            stats.error_count += 1;
                            self.publish_path_error(task, rel);
                            self.log_action(
                                task.id,
                                &task.name,
                                &task.pc_path,
                                false,
                                conflict_name,
                                conflict_local_full,
                                SyncActionCode::Conflict,
                                l.size,
                                Some(e.to_string()),
                            );
                            return;
                        }

                        stats.conflict_count += 1;
                        self.publish_path_conflict(task, &conflict_rel);
                        self.log_action(
                            task.id,
                            &task.name,
                            &task.pc_path,
                            false,
                            conflict_name.clone(),
                            conflict_local_full.clone(),
                            SyncActionCode::Conflict,
                            l.size,
                            None,
                        );

                        // Upload conflict copy to NAS so both PC and NAS have it
                        let conflict_local_entry = LocalFileEntry {
                            rel_path: conflict_rel.clone(),
                            name: conflict_name.clone(),
                            is_dir: false,
                            size: l.size,
                            mtime: l.mtime,
                            blake3_hex: l.blake3_hex.clone(),
                        };
                        self.do_upload(
                            task,
                            session,
                            &conflict_rel,
                            &conflict_name,
                            &conflict_local_full,
                            &conflict_remote_full,
                            &conflict_local_entry,
                            CloudState::Hydrated,
                            upload_limit_bps,
                            stats,
                            next_snapshot,
                        );

                        // Download NAS version into original path
                        self.do_download(
                            task,
                            effective_local_root,
                            session,
                            rel,
                            name,
                            local_full,
                            remote_full,
                            r,
                            kept_local_state,
                            download_limit_bps,
                            stats,
                            next_snapshot,
                        );
                    }
                }
            }
            // First sync merge (both exist, no baseline)
            (Some(l), Some(r), None) => {
                if l.size == r.size && (l.mtime - r.mtime).abs() <= 2 {
                    next_snapshot.insert(
                        rel.to_owned(),
                        SyncedEntryState {
                            rel_path: rel.to_owned(),
                            is_dir: false,
                            local_size: l.size,
                            local_mtime: l.mtime,
                            local_blake3: l.blake3_hex.clone(),
                            remote_size: r.size,
                            remote_mtime: r.mtime,
                            cloud_state: CloudState::Hydrated,
                        },
                    );
                } else if l.mtime > r.mtime {
                    self.do_upload(
                        task,
                        session,
                        rel,
                        name,
                        local_full,
                        remote_full,
                        l,
                        CloudState::Hydrated,
                        upload_limit_bps,
                        stats,
                        next_snapshot,
                    );
                } else {
                    self.do_download(
                        task,
                        effective_local_root,
                        session,
                        rel,
                        name,
                        local_full,
                        remote_full,
                        r,
                        CloudState::Hydrated,
                        download_limit_bps,
                        stats,
                        next_snapshot,
                    );
                }
            }
            (None, None, _) => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn reconcile_download_only_file(
        &self,
        task: &milu_deer_domain::entities::SyncTask,
        effective_local_root: &str,
        session: &mut dyn SyncTransferSession,
        rel: &str,
        name: &str,
        local_full: &str,
        remote_full: &str,
        local: Option<&LocalFileEntry>,
        remote: Option<&RemoteSyncEntry>,
        prev: Option<&SyncedEntryState>,
        download_limit_bps: Option<u64>,
        stats: &mut CycleStats,
        next_snapshot: &mut BTreeMap<String, SyncedEntryState>,
    ) {
        match (local, remote) {
            // Remote file missing locally -> download
            (None, Some(r)) => {
                self.do_download(
                    task,
                    effective_local_root,
                    session,
                    rel,
                    name,
                    local_full,
                    remote_full,
                    r,
                    CloudState::Hydrated,
                    download_limit_bps,
                    stats,
                    next_snapshot,
                );
            }
            // Both exist -> download if remote changed (or local drifted when open_mirror / size mismatch)
            (Some(l), Some(r)) => {
                let needs_download = match prev {
                    Some(p) => {
                        remote_changed_since_baseline(r, p)
                            || (task.open_mirror && local_changed_since_baseline(l, p))
                    }
                    None => l.size != r.size || r.mtime > l.mtime + 2,
                };
                if needs_download {
                    self.do_download(
                        task,
                        effective_local_root,
                        session,
                        rel,
                        name,
                        local_full,
                        remote_full,
                        r,
                        CloudState::Hydrated,
                        download_limit_bps,
                        stats,
                        next_snapshot,
                    );
                } else {
                    next_snapshot.insert(
                        rel.to_owned(),
                        SyncedEntryState {
                            rel_path: rel.to_owned(),
                            is_dir: false,
                            local_size: l.size,
                            local_mtime: l.mtime,
                            local_blake3: l.blake3_hex.clone(),
                            remote_size: r.size,
                            remote_mtime: r.mtime,
                            cloud_state: CloudState::Hydrated,
                        },
                    );
                }
            }
            // Local-only file (absent or deleted on NAS):
            // open_mirror = true -> delete locally; open_mirror = false -> retain locally
            (Some(l), None) => {
                if task.open_mirror {
                    match self.fs.delete_local_path(local_full, false) {
                        Ok(_) => {
                            stats.deleted_local_count += 1;
                            self.log_action(
                                task.id,
                                &task.name,
                                &task.pc_path,
                                false,
                                name.to_owned(),
                                local_full.to_owned(),
                                SyncActionCode::Delete,
                                l.size,
                                None,
                            );
                        }
                        Err(e) => {
                            stats.error_count += 1;
                            self.publish_path_error(task, rel);
                            self.log_action(
                                task.id,
                                &task.name,
                                &task.pc_path,
                                false,
                                name.to_owned(),
                                local_full.to_owned(),
                                SyncActionCode::Delete,
                                l.size,
                                Some(e.to_string()),
                            );
                        }
                    }
                }
            }
            (None, None) => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn reconcile_upload_only_file(
        &self,
        task: &milu_deer_domain::entities::SyncTask,
        session: &mut dyn SyncTransferSession,
        rel: &str,
        name: &str,
        local_full: &str,
        remote_full: &str,
        local: Option<&LocalFileEntry>,
        remote: Option<&RemoteSyncEntry>,
        prev: Option<&SyncedEntryState>,
        upload_limit_bps: Option<u64>,
        stats: &mut CycleStats,
        next_snapshot: &mut BTreeMap<String, SyncedEntryState>,
    ) {
        match (local, remote) {
            // Local file missing on NAS -> upload
            (Some(l), None) => {
                self.do_upload(
                    task,
                    session,
                    rel,
                    name,
                    local_full,
                    remote_full,
                    l,
                    CloudState::Hydrated,
                    upload_limit_bps,
                    stats,
                    next_snapshot,
                );
            }
            // Both exist -> upload if local changed (or remote drifted when open_mirror / size mismatch)
            (Some(l), Some(r)) => {
                let needs_upload = match prev {
                    Some(p) => {
                        local_changed_since_baseline(l, p)
                            || (task.open_mirror && remote_changed_since_baseline(r, p))
                    }
                    None => l.size != r.size || l.mtime > r.mtime + 2,
                };
                if needs_upload {
                    self.do_upload(
                        task,
                        session,
                        rel,
                        name,
                        local_full,
                        remote_full,
                        l,
                        CloudState::Hydrated,
                        upload_limit_bps,
                        stats,
                        next_snapshot,
                    );
                } else {
                    next_snapshot.insert(
                        rel.to_owned(),
                        SyncedEntryState {
                            rel_path: rel.to_owned(),
                            is_dir: false,
                            local_size: l.size,
                            local_mtime: l.mtime,
                            local_blake3: l.blake3_hex.clone(),
                            remote_size: r.size,
                            remote_mtime: r.mtime,
                            cloud_state: CloudState::Hydrated,
                        },
                    );
                }
            }
            // Remote-only file (absent or deleted locally):
            // open_mirror = true -> delete on NAS; open_mirror = false -> retain on NAS
            (None, Some(r)) => {
                if task.open_mirror {
                    match session.delete_path(remote_full) {
                        Ok(()) => {
                            stats.deleted_remote_count += 1;
                            self.log_action(
                                task.id,
                                &task.name,
                                &task.pc_path,
                                false,
                                name.to_owned(),
                                remote_full.to_owned(),
                                SyncActionCode::Delete,
                                r.size,
                                None,
                            );
                        }
                        Err(e) => {
                            stats.error_count += 1;
                            self.log_action(
                                task.id,
                                &task.name,
                                &task.pc_path,
                                false,
                                name.to_owned(),
                                remote_full.to_owned(),
                                SyncActionCode::Delete,
                                r.size,
                                Some(e.to_string()),
                            );
                        }
                    }
                }
            }
            (None, None) => {}
        }
    }
}
