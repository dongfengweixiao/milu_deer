use milu_deer_application::dto::{CreateTaskInput, UpdateTaskInput};
use milu_deer_application::use_cases::{
    BrowseRemoteDirsUseCase, CreateTaskUseCase, ManageLogsUseCase, ManageSettingsUseCase,
    MutateTaskStateUseCase, RunSyncCycleUseCase, UpdateTaskUseCase,
};
use milu_deer_domain::entities::{
    AddressSpec, AppSettings, ConnectionType, DiscoveredDevice, FilterRule, LogQueryFilter,
    NasAccount, NasServerProbe, RemoteDirEntry, RemoteSyncEntry, SyncMode, TaskStatus,
    parse_fnos_address,
};
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::{
    NasGateway, NasLoginSession, RefreshedNasToken, SyncRepository, SyncTransferSession,
};
use milu_deer_infrastructure::fs::{StdLocalFileSystem, load_env_prefill};
use milu_deer_infrastructure::network::FnosNasGateway;
use milu_deer_infrastructure::repositories::JsonSyncRepository;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

fn unique_temp_dir(prefix: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let p = std::env::temp_dir().join(format!("{prefix}_{stamp}_{seq}"));
    fs::create_dir_all(&p).unwrap();
    p
}

fn set_mtime(path: &Path, secs: u64) {
    let f = fs::File::options().write(true).open(path).unwrap();
    f.set_modified(UNIX_EPOCH + Duration::from_secs(secs))
        .unwrap();
}

/// Disk-backed fake NAS implementing `SyncTransferSession` for deterministic unit testing
/// of all three sync modes (`TwoWay`, `DownloadOnly`, `UploadOnly`), mirror mode, and conflicts.
struct FakeDiskNasGateway {
    remote_root_dir: PathBuf,
    remote_prefix: String,
}

impl FakeDiskNasGateway {
    fn new(remote_root_dir: PathBuf, remote_prefix: &str) -> Self {
        Self {
            remote_root_dir,
            remote_prefix: format!("/{}", remote_prefix.trim_matches('/')),
        }
    }
}

struct FakeSyncSession {
    remote_root_dir: PathBuf,
    remote_prefix: String,
    reject_auth: bool,
}

impl FakeSyncSession {
    fn resolve_path(&self, remote_full_path: &str) -> PathBuf {
        let norm = format!("/{}", remote_full_path.trim_matches('/'));
        if norm == self.remote_prefix {
            return self.remote_root_dir.clone();
        }
        let rel = norm
            .strip_prefix(&format!("{}/", self.remote_prefix))
            .unwrap_or_else(|| norm.trim_start_matches('/'));
        let mut p = self.remote_root_dir.clone();
        for seg in rel.split('/').filter(|s| !s.is_empty()) {
            p.push(seg);
        }
        p
    }

    fn walk_remote(
        &self,
        dir: &Path,
        out: &mut Vec<RemoteSyncEntry>,
    ) -> Result<(), DomainError> {
        let rd = fs::read_dir(dir)
            .map_err(|e| DomainError::FileSystem(format!("fake nas read_dir failed: {e}")))?;
        for entry in rd.flatten() {
            let path = entry.path();
            let meta = entry
                .metadata()
                .map_err(|e| DomainError::FileSystem(e.to_string()))?;
            let rel = path
                .strip_prefix(&self.remote_root_dir)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_dir = meta.is_dir();
            let size = if is_dir { 0 } else { meta.len() };
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            out.push(RemoteSyncEntry {
                rel_path: rel.clone(),
                full_path: format!("{}/{rel}", self.remote_prefix),
                name,
                is_dir,
                size,
                mtime,
                ctime: mtime,
            });
            if is_dir {
                self.walk_remote(&path, out)?;
            }
        }
        Ok(())
    }
}

impl SyncTransferSession for FakeSyncSession {
    fn travel_tree(&mut self, _remote_root: &str) -> Result<Vec<RemoteSyncEntry>, DomainError> {
        if self.reject_auth {
            return Err(DomainError::Authentication(
                "NAS 同步鉴权失败 (/sync/travel HTTP 401)".into(),
            ));
        }
        let mut out = Vec::new();
        if self.remote_root_dir.is_dir() {
            self.walk_remote(&self.remote_root_dir, &mut out)?;
        }
        Ok(out)
    }

    fn create_dir(&mut self, remote_full_path: &str, _mtime: i64) -> Result<(), DomainError> {
        let p = self.resolve_path(remote_full_path);
        fs::create_dir_all(p).map_err(|e| DomainError::FileSystem(e.to_string()))
    }

    fn upload_file(
        &mut self,
        local_full_path: &str,
        remote_full_path: &str,
        mtime: i64,
        _max_bytes_per_sec: Option<u64>,
    ) -> Result<(i64, u64), DomainError> {
        let dst = self.resolve_path(remote_full_path);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| DomainError::FileSystem(e.to_string()))?;
        }
        let bytes = fs::copy(local_full_path, &dst)
            .map_err(|e| DomainError::FileSystem(e.to_string()))?;
        if mtime > 0 {
            let f = fs::File::options()
                .write(true)
                .open(&dst)
                .map_err(|e| DomainError::FileSystem(e.to_string()))?;
            let _ = f.set_modified(UNIX_EPOCH + Duration::from_secs(mtime as u64));
        }
        Ok((mtime, bytes))
    }

    fn download_file(
        &mut self,
        remote_full_path: &str,
        _local_root_path: &str,
        local_full_path: &str,
        _max_bytes_per_sec: Option<u64>,
    ) -> Result<(i64, u64), DomainError> {
        let src = self.resolve_path(remote_full_path);
        let dst = Path::new(local_full_path);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| DomainError::FileSystem(e.to_string()))?;
        }
        let meta = fs::metadata(&src).map_err(|e| DomainError::FileSystem(e.to_string()))?;
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let bytes = fs::copy(&src, dst).map_err(|e| DomainError::FileSystem(e.to_string()))?;
        Ok((mtime, bytes))
    }

    fn delete_path(&mut self, remote_full_path: &str) -> Result<(), DomainError> {
        let target = self.resolve_path(remote_full_path);
        if !target.exists() {
            return Ok(());
        }
        if target.is_dir() {
            fs::remove_dir_all(target).map_err(|e| DomainError::FileSystem(e.to_string()))
        } else {
            fs::remove_file(target).map_err(|e| DomainError::FileSystem(e.to_string()))
        }
    }
}

impl NasGateway for FakeDiskNasGateway {
    fn probe_server(&self, spec: &AddressSpec) -> Result<NasServerProbe, DomainError> {
        Ok(NasServerProbe {
            address: spec.raw.clone(),
            host: spec.host.clone(),
            port: spec.port,
            use_https: spec.use_https,
            conn_type: spec.conn_type,
            reachable: true,
            sync_app_installed: true,
            fn_id: Some("mock-nas".into()),
            os_edition: Some("Mainland".into()),
            sync_server_version: Some("0.20.12".into()),
            message: "ok".into(),
        })
    }

    fn login(
        &self,
        _spec: &AddressSpec,
        _username: &str,
        _password: &str,
    ) -> Result<NasLoginSession, DomainError> {
        Ok(NasLoginSession {
            nas_id: "mock-machine-id".into(),
            uid: 1000,
            nas_name: "MockNAS".into(),
            token: "tok".into(),
            long_token: "ltok".into(),
            secret: "c2VjcmV0".into(),
            back_id: "0000000000000001".into(),
            fn_id: Some("mock-nas".into()),
            fnos_version: "1.2.1202".into(),
            os_edition: "Mainland".into(),
            sync_app_installed: true,
            storage_pools: vec![],
        })
    }

    fn refresh_token(&self, account: &NasAccount) -> Result<RefreshedNasToken, DomainError> {
        if account.long_token == "REVOKED_LONG_TOKEN" {
            return Err(DomainError::Authentication(
                "长效登录凭证已失效 (errno=135168)，请重新登录 NAS".into(),
            ));
        }
        Ok(RefreshedNasToken {
            token: "FRESH_TOKEN".into(),
            long_token: None,
            back_id: "00000000000000ff".into(),
        })
    }

    fn discover_lan_devices(&self) -> Result<Vec<DiscoveredDevice>, DomainError> {
        Ok(vec![])
    }

    fn list_remote_entries(
        &self,
        account: &NasAccount,
        _path: Option<&str>,
        _is_team: bool,
    ) -> Result<Vec<RemoteDirEntry>, DomainError> {
        if account.token == "EXPIRED_TOKEN" {
            return Err(DomainError::Authentication("用户登录信息失效".into()));
        }
        Ok(vec![RemoteDirEntry {
            name: "work".into(),
            path: "vol1/1000/work".into(),
            is_dir: true,
            size: 0,
            mtime: 100,
            volume: 1,
            is_team: false,
        }])
    }

    fn create_remote_dir(&self, _account: &NasAccount, path: &str) -> Result<(), DomainError> {
        let session = FakeSyncSession {
            remote_root_dir: self.remote_root_dir.clone(),
            remote_prefix: self.remote_prefix.clone(),
            reject_auth: false,
        };
        let p = session.resolve_path(path);
        fs::create_dir_all(p).map_err(|e| DomainError::FileSystem(e.to_string()))
    }

    fn open_sync_session(
        &self,
        account: &NasAccount,
        _watch_root: &str,
    ) -> Result<Box<dyn SyncTransferSession>, DomainError> {
        Ok(Box::new(FakeSyncSession {
            remote_root_dir: self.remote_root_dir.clone(),
            remote_prefix: self.remote_prefix.clone(),
            reject_auth: account.token == "EXPIRED_TOKEN",
        }))
    }
}

fn seed_mock_account(repo: &JsonSyncRepository) -> NasAccount {
    repo.save_account(NasAccount {
        id: 0,
        nas_id: "mock-machine".into(),
        uid: 1000,
        nas_name: "TestNAS".into(),
        address: "http://192.168.10.156:5666".into(),
        host: "192.168.10.156".into(),
        port: 5666,
        use_https: false,
        username: "deehy".into(),
        conn_type: ConnectionType::Lan,
        token: "t".into(),
        long_token: "lt".into(),
        secret: "s".into(),
        back_id: "0000000000000000".into(),
        fn_id: Some("deehynas-arm".into()),
        fnos_version: "1.2.1202".into(),
        os_edition: "Mainland".into(),
        sync_app_installed: true,
        connected: true,
        created_at: 1,
        updated_at: 1,
    })
    .unwrap()
}

#[test]
fn two_way_sync_filters_transfers_deletes_and_creates_conflict_copies() {
    let repo = JsonSyncRepository::in_memory();
    let local_fs = StdLocalFileSystem;
    let account = seed_mock_account(&repo);

    let local_dir = unique_temp_dir("milu_twoway_local");
    let remote_dir = unique_temp_dir("milu_twoway_remote");

    // Seed local files + filtered items
    fs::create_dir_all(local_dir.join("LocalSubDir")).unwrap();
    fs::write(local_dir.join("report.txt"), b"hello milu deer").unwrap();
    fs::write(local_dir.join("LocalSubDir/nested.txt"), b"nested local").unwrap();
    fs::write(local_dir.join(".hidden"), b"ignore me").unwrap();
    fs::write(local_dir.join("scratch.tmp"), b"always excluded").unwrap();
    fs::write(local_dir.join("link.lnk"), b"default ext excluded").unwrap();

    // Seed remote files
    fs::create_dir_all(remote_dir.join("RemoteFolder")).unwrap();
    fs::write(remote_dir.join("guide.pdf"), b"remote guide bytes").unwrap();
    fs::write(remote_dir.join("RemoteFolder/note.md"), b"# remote note").unwrap();

    let pc_path = local_dir.to_string_lossy().to_string();

    // Drive root rejection check
    let bad_root = CreateTaskUseCase::new(&repo, &local_fs).execute(CreateTaskInput {
        nas_acc_id: account.id,
        name: "BadDrive".into(),
        mode: SyncMode::TwoWay,
        nas_path: "vol1/1000/docs".into(),
        pc_path: "C:\\".into(),
        open_cloud: true,
        open_mirror: false,
        filter_rule: FilterRule::default(),
        selective_paths: vec![],
    });
    assert!(bad_root.is_err());

    let status_server = milu_deer_infrastructure::shell::DolphinStatusServer::disabled();

    let task = CreateTaskUseCase::new(&repo, &local_fs)
        .with_status_publisher(&status_server)
        .execute(CreateTaskInput {
            nas_acc_id: account.id,
            name: "工作文档".into(),
            mode: SyncMode::TwoWay,
            nas_path: "vol1/1000/work".into(),
            pc_path: pc_path.clone(),
            open_cloud: false,
            open_mirror: false,
            filter_rule: FilterRule::default(),
            selective_paths: vec![],
        })
        .unwrap();
    assert_eq!(
        status_server.resolve_status(&pc_path),
        milu_deer_domain::entities::FileSyncIndicator::Pending
    );

    // Overlap rejection check
    let overlap = CreateTaskUseCase::new(&repo, &local_fs).execute(CreateTaskInput {
        nas_acc_id: account.id,
        name: "重叠任务".into(),
        mode: SyncMode::UploadOnly,
        nas_path: "vol1/1000/other".into(),
        pc_path: local_dir.join("LocalSubDir").to_string_lossy().to_string(),
        open_cloud: false,
        open_mirror: false,
        filter_rule: FilterRule::default(),
        selective_paths: vec![],
    });
    assert!(overlap.is_err());

    let gateway = FakeDiskNasGateway::new(remote_dir.clone(), "vol1/1000/work");

    // Cycle 1: initial two-way merge
    let r1 = RunSyncCycleUseCase::new(&gateway, &repo, &local_fs)
        .with_status_publisher(&status_server)
        .execute(task.id)
        .unwrap();
    assert_eq!(
        status_server.resolve_status(&local_dir.join("report.txt").to_string_lossy()),
        milu_deer_domain::entities::FileSyncIndicator::Synced
    );
    assert_eq!(
        status_server.resolve_status(&local_dir.join("guide.pdf").to_string_lossy()),
        milu_deer_domain::entities::FileSyncIndicator::Synced
    );
    assert_eq!(
        status_server.resolve_status(&local_dir.join(".hidden").to_string_lossy()),
        milu_deer_domain::entities::FileSyncIndicator::Ignored
    );
    assert_eq!(r1.error_count, 0);
    assert_eq!(r1.skipped_filtered, 3); // .hidden, scratch.tmp, link.lnk
    assert_eq!(r1.uploaded_count, 2); // report.txt, LocalSubDir/nested.txt
    assert_eq!(r1.downloaded_count, 2); // guide.pdf, RemoteFolder/note.md
    assert_eq!(r1.dirs_created, 2); // LocalSubDir -> remote, RemoteFolder -> local
    assert_eq!(
        fs::read(remote_dir.join("report.txt")).unwrap(),
        b"hello milu deer"
    );
    assert_eq!(
        fs::read(local_dir.join("guide.pdf")).unwrap(),
        b"remote guide bytes"
    );
    assert!(!remote_dir.join(".hidden").exists());

    // Cycle 2: steady-state 0-diff no-op
    let r2 = RunSyncCycleUseCase::new(&gateway, &repo, &local_fs)
        .execute(task.id)
        .unwrap();
    assert_eq!(r2.error_count, 0);
    assert_eq!(r2.uploaded_count, 0);
    assert_eq!(r2.downloaded_count, 0);
    assert_eq!(r2.deleted_local_count, 0);
    assert_eq!(r2.deleted_remote_count, 0);

    // Cycle 3:
    // - Delete LocalSubDir/nested.txt locally -> should delete on NAS
    // - Delete RemoteFolder/note.md on NAS -> should delete locally
    // - Edit report.txt on BOTH sides simultaneously -> Conflicted Copy + download remote
    fs::remove_file(local_dir.join("LocalSubDir/nested.txt")).unwrap();
    fs::remove_file(remote_dir.join("RemoteFolder/note.md")).unwrap();

    fs::write(local_dir.join("report.txt"), b"local edited version").unwrap();
    set_mtime(&local_dir.join("report.txt"), 1_750_000_100);
    assert_eq!(
        status_server.resolve_status(&local_dir.join("report.txt").to_string_lossy()),
        milu_deer_domain::entities::FileSyncIndicator::Pending
    );
    fs::write(remote_dir.join("report.txt"), b"remote edited version!").unwrap();
    set_mtime(&remote_dir.join("report.txt"), 1_750_000_200);

    let r3 = RunSyncCycleUseCase::new(&gateway, &repo, &local_fs)
        .with_status_publisher(&status_server)
        .execute(task.id)
        .unwrap();
    assert_eq!(r3.error_count, 0);
    assert_eq!(r3.deleted_remote_count, 1);
    assert_eq!(r3.deleted_local_count, 1);
    assert_eq!(r3.conflict_count, 1);
    assert!(!remote_dir.join("LocalSubDir/nested.txt").exists());
    assert!(!local_dir.join("RemoteFolder/note.md").exists());
    assert_eq!(
        fs::read(local_dir.join("report.txt")).unwrap(),
        b"remote edited version!"
    );

    // Verify conflict copy exists both locally and on NAS with local edited content
    let conflict_local: Vec<_> = fs::read_dir(&local_dir)
        .unwrap()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .contains("Conflicted Copy")
        })
        .collect();
    assert_eq!(conflict_local.len(), 1);
    assert_eq!(
        fs::read(conflict_local[0].path()).unwrap(),
        b"local edited version"
    );
    let conflict_name = conflict_local[0].file_name();
    assert_eq!(
        status_server.resolve_status(&conflict_local[0].path().to_string_lossy()),
        milu_deer_domain::entities::FileSyncIndicator::Conflict
    );
    assert_eq!(
        fs::read(remote_dir.join(&conflict_name)).unwrap(),
        b"local edited version"
    );

    // Pause / Resume / Logs / Settings checks
    let paused = MutateTaskStateUseCase::new(&repo).pause(task.id).unwrap();
    assert_eq!(paused.status, TaskStatus::Paused);
    assert!(
        RunSyncCycleUseCase::new(&gateway, &repo, &local_fs)
            .execute(task.id)
            .is_err()
    );
    let resumed = MutateTaskStateUseCase::new(&repo).resume(task.id).unwrap();
    assert_eq!(resumed.status, TaskStatus::Idle);

    let logs = ManageLogsUseCase::new(&repo, &local_fs)
        .query(&LogQueryFilter {
            task_id: Some(task.id),
            ..Default::default()
        })
        .unwrap();
    assert!(logs.len() >= 6);

    let mut settings = AppSettings::default();
    settings.global_upload_speed_limit = 2048;
    let saved = ManageSettingsUseCase::new(&repo).update(settings).unwrap();
    assert_eq!(saved.global_upload_speed_limit, 2048);

    let _ = fs::remove_dir_all(&local_dir);
    let _ = fs::remove_dir_all(&remote_dir);
}

#[test]
fn download_only_sync_respects_open_mirror_setting() {
    let repo = JsonSyncRepository::in_memory();
    let local_fs = StdLocalFileSystem;
    let account = seed_mock_account(&repo);

    let local_dir = unique_temp_dir("milu_downonly_local");
    let remote_dir = unique_temp_dir("milu_downonly_remote");

    fs::write(local_dir.join("local_only.txt"), b"keep when not mirror").unwrap();
    fs::write(remote_dir.join("from_nas.txt"), b"nas v1").unwrap();

    let task = CreateTaskUseCase::new(&repo, &local_fs)
        .execute(CreateTaskInput {
            nas_acc_id: account.id,
            name: "仅下载任务".into(),
            mode: SyncMode::DownloadOnly,
            nas_path: "vol1/1000/down".into(),
            pc_path: local_dir.to_string_lossy().to_string(),
            open_cloud: false,
            open_mirror: false,
            filter_rule: FilterRule::default(),
            selective_paths: vec![],
        })
        .unwrap();

    let gateway = FakeDiskNasGateway::new(remote_dir.clone(), "vol1/1000/down");

    // 1. open_mirror = false: downloads from_nas.txt, NEVER uploads or deletes local_only.txt
    let r1 = RunSyncCycleUseCase::new(&gateway, &repo, &local_fs)
        .execute(task.id)
        .unwrap();
    assert_eq!(r1.error_count, 0);
    assert_eq!(r1.downloaded_count, 1);
    assert_eq!(r1.uploaded_count, 0);
    assert_eq!(r1.deleted_local_count, 0);
    assert!(local_dir.join("local_only.txt").exists());
    assert!(!remote_dir.join("local_only.txt").exists());
    assert_eq!(fs::read(local_dir.join("from_nas.txt")).unwrap(), b"nas v1");

    // 2. Delete from_nas.txt on NAS while open_mirror = false -> local file MUST be retained
    fs::remove_file(remote_dir.join("from_nas.txt")).unwrap();
    let r2 = RunSyncCycleUseCase::new(&gateway, &repo, &local_fs)
        .execute(task.id)
        .unwrap();
    assert_eq!(r2.deleted_local_count, 0);
    assert!(local_dir.join("from_nas.txt").exists());

    // 3. Enable open_mirror = true -> local-only files MUST be deleted to mirror NAS
    UpdateTaskUseCase::new(&repo, &local_fs)
        .execute(UpdateTaskInput {
            task_id: task.id,
            name: task.name.clone(),
            mode: SyncMode::DownloadOnly,
            nas_path: task.nas_path.clone(),
            pc_path: task.pc_path.clone(),
            open_cloud: false,
            open_mirror: true,
            filter_rule: FilterRule::default(),
            selective_paths: vec![],
        })
        .unwrap();

    let r3 = RunSyncCycleUseCase::new(&gateway, &repo, &local_fs)
        .execute(task.id)
        .unwrap();
    assert_eq!(r3.error_count, 0);
    assert_eq!(r3.uploaded_count, 0);
    assert_eq!(r3.deleted_local_count, 2); // local_only.txt + from_nas.txt
    assert!(!local_dir.join("local_only.txt").exists());
    assert!(!local_dir.join("from_nas.txt").exists());

    let _ = fs::remove_dir_all(&local_dir);
    let _ = fs::remove_dir_all(&remote_dir);
}

#[test]
fn upload_only_sync_respects_open_mirror_setting() {
    let repo = JsonSyncRepository::in_memory();
    let local_fs = StdLocalFileSystem;
    let account = seed_mock_account(&repo);

    let local_dir = unique_temp_dir("milu_uponly_local");
    let remote_dir = unique_temp_dir("milu_uponly_remote");

    fs::write(local_dir.join("from_pc.txt"), b"pc v1").unwrap();
    fs::write(remote_dir.join("remote_only.txt"), b"keep on nas when not mirror").unwrap();

    let task = CreateTaskUseCase::new(&repo, &local_fs)
        .execute(CreateTaskInput {
            nas_acc_id: account.id,
            name: "仅上传任务".into(),
            mode: SyncMode::UploadOnly,
            nas_path: "vol1/1000/up".into(),
            pc_path: local_dir.to_string_lossy().to_string(),
            open_cloud: false,
            open_mirror: false,
            filter_rule: FilterRule::default(),
            selective_paths: vec![],
        })
        .unwrap();

    let gateway = FakeDiskNasGateway::new(remote_dir.clone(), "vol1/1000/up");

    // 1. open_mirror = false: uploads from_pc.txt, NEVER downloads or deletes remote_only.txt
    let r1 = RunSyncCycleUseCase::new(&gateway, &repo, &local_fs)
        .execute(task.id)
        .unwrap();
    assert_eq!(r1.error_count, 0);
    assert_eq!(r1.uploaded_count, 1);
    assert_eq!(r1.downloaded_count, 0);
    assert_eq!(r1.deleted_remote_count, 0);
    assert!(remote_dir.join("remote_only.txt").exists());
    assert!(!local_dir.join("remote_only.txt").exists());
    assert_eq!(fs::read(remote_dir.join("from_pc.txt")).unwrap(), b"pc v1");

    // 2. Delete from_pc.txt locally while open_mirror = false -> NAS file MUST be retained
    fs::remove_file(local_dir.join("from_pc.txt")).unwrap();
    let r2 = RunSyncCycleUseCase::new(&gateway, &repo, &local_fs)
        .execute(task.id)
        .unwrap();
    assert_eq!(r2.deleted_remote_count, 0);
    assert!(remote_dir.join("from_pc.txt").exists());

    // 3. Enable open_mirror = true -> remote-only files MUST be deleted on NAS
    UpdateTaskUseCase::new(&repo, &local_fs)
        .execute(UpdateTaskInput {
            task_id: task.id,
            name: task.name.clone(),
            mode: SyncMode::UploadOnly,
            nas_path: task.nas_path.clone(),
            pc_path: task.pc_path.clone(),
            open_cloud: false,
            open_mirror: true,
            filter_rule: FilterRule::default(),
            selective_paths: vec![],
        })
        .unwrap();

    let r3 = RunSyncCycleUseCase::new(&gateway, &repo, &local_fs)
        .execute(task.id)
        .unwrap();
    assert_eq!(r3.error_count, 0);
    assert_eq!(r3.downloaded_count, 0);
    assert_eq!(r3.deleted_remote_count, 2); // remote_only.txt + from_pc.txt
    assert!(!remote_dir.join("remote_only.txt").exists());
    assert!(!remote_dir.join("from_pc.txt").exists());

    let _ = fs::remove_dir_all(&local_dir);
    let _ = fs::remove_dir_all(&remote_dir);
}

struct LiveCleanupGuard<'a> {
    gateway: &'a FnosNasGateway,
    account: NasAccount,
    remote_root: String,
    local_dirs: Vec<PathBuf>,
}

impl Drop for LiveCleanupGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut session) = self
            .gateway
            .open_sync_session(&self.account, &self.remote_root)
        {
            let _ = session.delete_path(&self.remote_root);
        }
        for d in &self.local_dirs {
            let _ = fs::remove_dir_all(d);
        }
    }
}

#[test]
fn live_fnos_server_three_sync_modes_end_to_end() {
    let Some(env) = load_env_prefill() else {
        return; // Skip cleanly when no local .env test server is configured
    };
    let spec = parse_fnos_address(&env.url, false).unwrap();
    let gw = FnosNasGateway::new();

    let probe = gw.probe_server(&spec).unwrap();
    assert!(probe.reachable, "expected test fnOS server to be reachable");
    assert!(
        probe.sync_app_installed,
        "expected 飞牛同步 server app to be installed at /fn-sync/"
    );
    assert_eq!(probe.os_edition.as_deref(), Some("Mainland"));

    let session = gw.login(&spec, &env.username, &env.password).unwrap();
    assert!(!session.token.is_empty());

    let repo = JsonSyncRepository::in_memory();
    let local_fs = StdLocalFileSystem;
    let account = repo
        .save_account(NasAccount {
            id: 0,
            nas_id: session.nas_id,
            uid: session.uid,
            nas_name: session.nas_name,
            address: spec.raw,
            host: spec.host,
            port: spec.port,
            use_https: spec.use_https,
            username: env.username,
            conn_type: spec.conn_type,
            token: session.token,
            long_token: session.long_token,
            secret: session.secret,
            back_id: session.back_id,
            fn_id: session.fn_id,
            fnos_version: session.fnos_version,
            os_edition: session.os_edition,
            sync_app_installed: session.sync_app_installed,
            connected: true,
            created_at: 0,
            updated_at: 0,
        })
        .unwrap();

    // Browse check
    let dirs = gw.list_remote_entries(&account, None, false).unwrap();
    assert!(!dirs.is_empty());

    // Create an isolated temporary NAS directory for live 3-mode sync tests
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let remote_rel = format!("vol1/{}/milu_live_e2e_{ts}", account.uid);
    let remote_abs = format!("/{remote_rel}");
    gw.create_remote_dir(&account, &remote_rel).unwrap();

    let dir_up = unique_temp_dir("milu_live_up");
    let dir_down = unique_temp_dir("milu_live_down");
    let dir_two = unique_temp_dir("milu_live_two");

    let _cleanup = LiveCleanupGuard {
        gateway: &gw,
        account: account.clone(),
        remote_root: remote_abs.clone(),
        local_dirs: vec![dir_up.clone(), dir_down.clone(), dir_two.clone()],
    };

    // === 1. LIVE UploadOnly (non-mirror -> mirror) ===
    fs::create_dir_all(dir_up.join("docs")).unwrap();
    fs::write(dir_up.join("hello.txt"), "你好飞牛同步！Live upload test\n".as_bytes()).unwrap();
    fs::write(dir_up.join("docs/empty.txt"), b"").unwrap();

    let task_up = CreateTaskUseCase::new(&repo, &local_fs)
        .execute(CreateTaskInput {
            nas_acc_id: account.id,
            name: "LiveUploadOnly".into(),
            mode: SyncMode::UploadOnly,
            nas_path: remote_rel.clone(),
            pc_path: dir_up.to_string_lossy().to_string(),
            open_cloud: false,
            open_mirror: false,
            filter_rule: FilterRule::default(),
            selective_paths: vec![],
        })
        .unwrap();

    let r_up1 = RunSyncCycleUseCase::new(&gw, &repo, &local_fs)
        .execute(task_up.id)
        .unwrap();
    assert_eq!(r_up1.error_count, 0, "live upload failed: {:?}", r_up1.summary);
    assert_eq!(r_up1.uploaded_count, 2);
    assert_eq!(r_up1.dirs_created, 1);

    // === 2. LIVE DownloadOnly (non-mirror -> mirror) ===
    // Use an independent repository simulating a second PC syncing the same NAS directory.
    let repo_down = JsonSyncRepository::in_memory();
    let acc_down = repo_down
        .save_account(NasAccount {
            id: 0,
            ..account.clone()
        })
        .unwrap();
    fs::write(dir_down.join("extra_local.txt"), b"should stay when not mirror").unwrap();
    let task_down = CreateTaskUseCase::new(&repo_down, &local_fs)
        .execute(CreateTaskInput {
            nas_acc_id: acc_down.id,
            name: "LiveDownloadOnly".into(),
            mode: SyncMode::DownloadOnly,
            nas_path: remote_rel.clone(),
            pc_path: dir_down.to_string_lossy().to_string(),
            open_cloud: false,
            open_mirror: false,
            filter_rule: FilterRule::default(),
            selective_paths: vec![],
        })
        .unwrap();

    let r_dn1 = RunSyncCycleUseCase::new(&gw, &repo_down, &local_fs)
        .execute(task_down.id)
        .unwrap();
    assert_eq!(r_dn1.error_count, 0, "live download failed: {:?}", r_dn1.summary);
    assert_eq!(r_dn1.downloaded_count, 2);
    assert_eq!(
        fs::read(dir_down.join("hello.txt")).unwrap(),
        "你好飞牛同步！Live upload test\n".as_bytes()
    );
    assert_eq!(fs::read(dir_down.join("docs/empty.txt")).unwrap(), b"");
    assert!(dir_down.join("extra_local.txt").exists());

    // Enable mirror on DownloadOnly -> extra_local.txt removed locally
    UpdateTaskUseCase::new(&repo_down, &local_fs)
        .execute(UpdateTaskInput {
            task_id: task_down.id,
            name: task_down.name.clone(),
            mode: SyncMode::DownloadOnly,
            nas_path: task_down.nas_path.clone(),
            pc_path: task_down.pc_path.clone(),
            open_cloud: false,
            open_mirror: true,
            filter_rule: FilterRule::default(),
            selective_paths: vec![],
        })
        .unwrap();
    let r_dn2 = RunSyncCycleUseCase::new(&gw, &repo_down, &local_fs)
        .execute(task_down.id)
        .unwrap();
    assert_eq!(r_dn2.error_count, 0);
    assert_eq!(r_dn2.deleted_local_count, 1);
    assert!(!dir_down.join("extra_local.txt").exists());

    // === 3. LIVE TwoWay (merge, bidirectional upload + download, and delete propagation) ===
    let repo_two = JsonSyncRepository::in_memory();
    let acc_two = repo_two
        .save_account(NasAccount {
            id: 0,
            ..account.clone()
        })
        .unwrap();
    fs::write(dir_two.join("from_twoway.txt"), b"created on two-way pc").unwrap();
    let task_two = CreateTaskUseCase::new(&repo_two, &local_fs)
        .execute(CreateTaskInput {
            nas_acc_id: acc_two.id,
            name: "LiveTwoWay".into(),
            mode: SyncMode::TwoWay,
            nas_path: remote_rel.clone(),
            pc_path: dir_two.to_string_lossy().to_string(),
            open_cloud: false,
            open_mirror: false,
            filter_rule: FilterRule::default(),
            selective_paths: vec![],
        })
        .unwrap();

    let r_two1 = RunSyncCycleUseCase::new(&gw, &repo_two, &local_fs)
        .execute(task_two.id)
        .unwrap();
    assert_eq!(r_two1.error_count, 0, "live twoway failed: {:?}", r_two1.summary);
    assert_eq!(r_two1.uploaded_count, 1); // from_twoway.txt
    assert_eq!(r_two1.downloaded_count, 2); // hello.txt + docs/empty.txt
    assert_eq!(
        fs::read(dir_two.join("hello.txt")).unwrap(),
        "你好飞牛同步！Live upload test\n".as_bytes()
    );

    // Delete from_twoway.txt locally -> TwoWay deletes it on live NAS
    fs::remove_file(dir_two.join("from_twoway.txt")).unwrap();
    let r_two2 = RunSyncCycleUseCase::new(&gw, &repo_two, &local_fs)
        .execute(task_two.id)
        .unwrap();
    assert_eq!(r_two2.error_count, 0);
    assert_eq!(r_two2.deleted_remote_count, 1);

    // Verify NAS no longer contains from_twoway.txt via live /sync/travel
    let mut verify_sess = gw.open_sync_session(&account, &remote_abs).unwrap();
    let tree = verify_sess.travel_tree(&remote_abs).unwrap();
    assert!(
        !tree.iter().any(|e| e.rel_path == "from_twoway.txt"),
        "expected from_twoway.txt to be deleted on live NAS"
    );
    assert!(tree.iter().any(|e| e.rel_path == "hello.txt"));

    // Verify UploadOnly with open_mirror=true deletes remote file when removed from dir_up
    fs::remove_file(dir_up.join("hello.txt")).unwrap();
    UpdateTaskUseCase::new(&repo, &local_fs)
        .execute(UpdateTaskInput {
            task_id: task_up.id,
            name: task_up.name.clone(),
            mode: SyncMode::UploadOnly,
            nas_path: task_up.nas_path.clone(),
            pc_path: task_up.pc_path.clone(),
            open_cloud: false,
            open_mirror: true,
            filter_rule: FilterRule::default(),
            selective_paths: vec![],
        })
        .unwrap();
    let r_up2 = RunSyncCycleUseCase::new(&gw, &repo, &local_fs)
        .execute(task_up.id)
        .unwrap();
    assert_eq!(r_up2.error_count, 0);
    assert_eq!(r_up2.deleted_remote_count, 1);
    let tree_after = verify_sess.travel_tree(&remote_abs).unwrap();
    assert!(
        !tree_after.iter().any(|e| e.rel_path == "hello.txt"),
        "expected UploadOnly mirror delete to remove hello.txt on live NAS"
    );
}

#[test]
fn live_fnos_https_5667_chinese_path_and_5mb_file_transfer() {
    let Some(env) = load_env_prefill() else {
        return;
    };
    // Force HTTPS port 5667 matching the user's logged-in account config
    let mut spec = parse_fnos_address(&env.url, true).unwrap();
    spec.use_https = true;
    spec.port = 5667;
    spec.raw = format!("https://{}:5667", spec.host);

    let gw = FnosNasGateway::new();
    let session = gw.login(&spec, &env.username, &env.password).unwrap();

    let repo = JsonSyncRepository::in_memory();
    let local_fs = StdLocalFileSystem;
    let account = repo
        .save_account(NasAccount {
            id: 0,
            nas_id: session.nas_id,
            uid: session.uid,
            nas_name: session.nas_name,
            address: spec.raw,
            host: spec.host,
            port: spec.port,
            use_https: spec.use_https,
            username: env.username,
            conn_type: spec.conn_type,
            token: session.token,
            long_token: session.long_token,
            secret: session.secret,
            back_id: session.back_id,
            fn_id: session.fn_id,
            fnos_version: session.fnos_version,
            os_edition: session.os_edition,
            sync_app_installed: session.sync_app_installed,
            connected: true,
            created_at: 0,
            updated_at: 0,
        })
        .unwrap();

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let parent_rel = format!("vol1/{}/milu_zh_test_{ts}", account.uid);
    let remote_rel = format!("{parent_rel}/双向同步");
    let parent_abs = format!("/{parent_rel}");
    gw.create_remote_dir(&account, &parent_rel).unwrap();
    gw.create_remote_dir(&account, &remote_rel).unwrap();

    let local_up = unique_temp_dir("milu_5mb_up");
    let local_dn = unique_temp_dir("milu_5mb_dn");

    let _cleanup = LiveCleanupGuard {
        gateway: &gw,
        account: account.clone(),
        remote_root: parent_abs,
        local_dirs: vec![local_up.clone(), local_dn.clone()],
    };

    // Create a ~5.05 MB binary file matching the size of the user's all.pdf
    let mut payload = vec![0u8; 5_047_506];
    for (i, b) in payload.iter_mut().enumerate() {
        *b = ((i.wrapping_mul(31) ^ (i >> 7)) & 0xff) as u8;
    }
    fs::write(local_up.join("all.pdf"), &payload).unwrap();

    let task = CreateTaskUseCase::new(&repo, &local_fs)
        .execute(CreateTaskInput {
            nas_acc_id: account.id,
            name: "中文路径大文件双向同步".into(),
            mode: SyncMode::TwoWay,
            nas_path: remote_rel.clone(),
            pc_path: local_up.to_string_lossy().to_string(),
            open_cloud: false,
            open_mirror: false,
            filter_rule: FilterRule::default(),
            selective_paths: vec![],
        })
        .unwrap();

    let r1 = RunSyncCycleUseCase::new(&gw, &repo, &local_fs)
        .execute(task.id)
        .unwrap();
    assert_eq!(r1.error_count, 0, "5MB HTTPS Chinese upload failed: {}", r1.summary);
    assert_eq!(r1.uploaded_count, 1);
    assert_eq!(r1.bytes_uploaded, payload.len() as u64);

    // Now download it back via HTTPS 5667 into a fresh local dir and verify exact bytes
    let repo_dn = JsonSyncRepository::in_memory();
    let acc_dn = repo_dn
        .save_account(NasAccount {
            id: 0,
            ..account.clone()
        })
        .unwrap();
    let task_dn = CreateTaskUseCase::new(&repo_dn, &local_fs)
        .execute(CreateTaskInput {
            nas_acc_id: acc_dn.id,
            name: "中文路径大文件下载".into(),
            mode: SyncMode::DownloadOnly,
            nas_path: remote_rel,
            pc_path: local_dn.to_string_lossy().to_string(),
            open_cloud: false,
            open_mirror: false,
            filter_rule: FilterRule::default(),
            selective_paths: vec![],
        })
        .unwrap();

    let r2 = RunSyncCycleUseCase::new(&gw, &repo_dn, &local_fs)
        .execute(task_dn.id)
        .unwrap();
    assert_eq!(r2.error_count, 0, "5MB HTTPS Chinese download failed: {}", r2.summary);
    assert_eq!(r2.downloaded_count, 1);
    assert_eq!(fs::read(local_dn.join("all.pdf")).unwrap(), payload);
}

#[test]
fn expired_token_auto_refreshes_and_recovers_account_error() {
    let repo = JsonSyncRepository::in_memory();
    let local_fs = StdLocalFileSystem;
    let mut account = seed_mock_account(&repo);
    account.token = "EXPIRED_TOKEN".into();
    account.long_token = "VALID_LONG_TOKEN".into();
    account = repo.save_account(account).unwrap();

    let local_dir = unique_temp_dir("milu_refresh_local");
    let remote_dir = unique_temp_dir("milu_refresh_remote");
    fs::write(local_dir.join("after_12h.txt"), b"synced after refresh").unwrap();

    let mut task = CreateTaskUseCase::new(&repo, &local_fs)
        .execute(CreateTaskInput {
            nas_acc_id: account.id,
            name: "刷新测试".into(),
            mode: SyncMode::TwoWay,
            nas_path: "vol1/1000/refresh".into(),
            pc_path: local_dir.to_string_lossy().to_string(),
            open_cloud: false,
            open_mirror: false,
            filter_rule: FilterRule::default(),
            selective_paths: vec![],
        })
        .unwrap();
    // Simulate a task already stuck in AccountError from before the fix
    task.status = TaskStatus::AccountError;
    task.last_error = Some("NAS 同步鉴权失败 (HTTP 401)".into());
    repo.save_task(task.clone()).unwrap();

    let gw = FakeDiskNasGateway::new(remote_dir.clone(), "vol1/1000/refresh");

    // 1) BrowseRemoteDirsUseCase auto-refreshes expired token and recovers sibling AccountError task
    let entries = BrowseRemoteDirsUseCase::new(&gw, &repo)
        .execute(account.id, None, false)
        .unwrap();
    assert_eq!(entries.len(), 1);
    let updated_acc = repo.get_account(account.id).unwrap().unwrap();
    assert_eq!(updated_acc.token, "FRESH_TOKEN");
    assert_eq!(updated_acc.back_id, "00000000000000ff");
    let recovered_task = repo.get_task(task.id).unwrap().unwrap();
    assert_eq!(recovered_task.status, TaskStatus::Idle);

    // 2) Simulate another 12h expiry right before RunSyncCycleUseCase -> auto-refreshes & syncs!
    let mut exp_acc = updated_acc;
    exp_acc.token = "EXPIRED_TOKEN".into();
    repo.save_account(exp_acc).unwrap();

    let report = RunSyncCycleUseCase::new(&gw, &repo, &local_fs)
        .execute(task.id)
        .unwrap();
    assert_eq!(report.error_count, 0);
    assert_eq!(report.uploaded_count, 1);
    assert_eq!(
        fs::read(remote_dir.join("after_12h.txt")).unwrap(),
        b"synced after refresh"
    );
    assert_eq!(
        repo.get_account(account.id).unwrap().unwrap().token,
        "FRESH_TOKEN"
    );

    // 3) When long_token itself is revoked, RunSyncCycleUseCase marks TaskStatus::AccountError
    let mut revoked = repo.get_account(account.id).unwrap().unwrap();
    revoked.token = "EXPIRED_TOKEN".into();
    revoked.long_token = "REVOKED_LONG_TOKEN".into();
    repo.save_account(revoked).unwrap();

    let err = RunSyncCycleUseCase::new(&gw, &repo, &local_fs)
        .execute(task.id)
        .unwrap_err();
    assert!(matches!(err, DomainError::Authentication(_)));
    assert_eq!(
        repo.get_task(task.id).unwrap().unwrap().status,
        TaskStatus::AccountError
    );

    let _ = fs::remove_dir_all(&local_dir);
    let _ = fs::remove_dir_all(&remote_dir);
}

#[test]
fn live_fnos_long_token_refresh_recovers_expired_access_token() {
    let Some(env) = load_env_prefill() else {
        return;
    };
    let mut spec = parse_fnos_address(&env.url, true).unwrap();
    spec.use_https = true;
    spec.port = 5667;
    spec.raw = format!("https://{}:5667", spec.host);

    let gw = FnosNasGateway::new();
    let session = gw.login(&spec, &env.username, &env.password).unwrap();
    assert!(!session.long_token.is_empty(), "expected stay=true login to issue longToken");

    let repo = JsonSyncRepository::in_memory();
    let local_fs = StdLocalFileSystem;
    let mut account = repo
        .save_account(NasAccount {
            id: 0,
            nas_id: session.nas_id,
            uid: session.uid,
            nas_name: session.nas_name,
            address: spec.raw,
            host: spec.host,
            port: spec.port,
            use_https: spec.use_https,
            username: env.username,
            conn_type: spec.conn_type,
            token: "EXPIRED_SHORT_TOKEN_AFTER_12H==".into(),
            long_token: session.long_token,
            secret: session.secret,
            back_id: session.back_id,
            fn_id: session.fn_id,
            fnos_version: session.fnos_version,
            os_edition: session.os_edition,
            sync_app_installed: session.sync_app_installed,
            connected: true,
            created_at: 0,
            updated_at: 0,
        })
        .unwrap();

    // 1) BrowseRemoteDirsUseCase encounters invalid short token -> transparently refreshes via user.tokenLogin!
    let dirs = BrowseRemoteDirsUseCase::new(&gw, &repo)
        .execute(account.id, None, false)
        .unwrap();
    assert!(!dirs.is_empty());
    account = repo.get_account(account.id).unwrap().unwrap();
    assert_ne!(account.token, "EXPIRED_SHORT_TOKEN_AFTER_12H==");

    // 2) Create isolated temp folder, expire short token again, and verify RunSyncCycleUseCase recovers live!
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let remote_rel = format!("vol1/{}/milu_refresh_live_{ts}", account.uid);
    let remote_abs = format!("/{remote_rel}");
    gw.create_remote_dir(&account, &remote_rel).unwrap();

    let local_dir = unique_temp_dir("milu_live_refresh");
    fs::write(local_dir.join("recovered.txt"), b"auto refreshed after 12h").unwrap();

    let _cleanup = LiveCleanupGuard {
        gateway: &gw,
        account: account.clone(),
        remote_root: remote_abs,
        local_dirs: vec![local_dir.clone()],
    };

    let task = CreateTaskUseCase::new(&repo, &local_fs)
        .execute(CreateTaskInput {
            nas_acc_id: account.id,
            name: "LiveTokenRefresh".into(),
            mode: SyncMode::UploadOnly,
            nas_path: remote_rel,
            pc_path: local_dir.to_string_lossy().to_string(),
            open_cloud: false,
            open_mirror: false,
            filter_rule: FilterRule::default(),
            selective_paths: vec![],
        })
        .unwrap();

    // Deliberately break short token to simulate 12h expiry on /sync/travel
    let mut expired = repo.get_account(account.id).unwrap().unwrap();
    expired.token = "EXPIRED_SHORT_TOKEN_FOR_SYNC_TRAVEL==".into();
    repo.save_account(expired).unwrap();

    let report = RunSyncCycleUseCase::new(&gw, &repo, &local_fs)
        .execute(task.id)
        .unwrap();
    assert_eq!(report.error_count, 0, "live sync after auto-refresh failed: {}", report.summary);
    assert_eq!(report.uploaded_count, 1);

    let refreshed = repo.get_account(account.id).unwrap().unwrap();
    assert_ne!(refreshed.token, "EXPIRED_SHORT_TOKEN_FOR_SYNC_TRAVEL==");
}
