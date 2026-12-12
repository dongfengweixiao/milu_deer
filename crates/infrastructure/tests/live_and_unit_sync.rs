use milu_deer_application::dto::CreateTaskInput;
use milu_deer_application::use_cases::{
    CreateTaskUseCase, ManageLogsUseCase, ManageSettingsUseCase, MutateTaskStateUseCase,
    RunSyncCycleUseCase,
};
use milu_deer_domain::entities::{
    AddressSpec, AppSettings, ConnectionType, DiscoveredDevice, FilterRule, LogQueryFilter,
    NasAccount, NasServerProbe, RemoteDirEntry, SyncMode, TaskStatus, parse_fnos_address,
};
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::{NasGateway, NasLoginSession, SyncRepository};
use milu_deer_infrastructure::fs::{StdLocalFileSystem, load_env_prefill};
use milu_deer_infrastructure::network::FnosNasGateway;
use milu_deer_infrastructure::repositories::JsonSyncRepository;
use std::fs;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

struct MockNasGateway {
    remote_entries: Vec<RemoteDirEntry>,
    created_dirs: Mutex<Vec<String>>,
}

impl NasGateway for MockNasGateway {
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

    fn discover_lan_devices(&self) -> Result<Vec<DiscoveredDevice>, DomainError> {
        Ok(vec![])
    }

    fn list_remote_entries(
        &self,
        _account: &NasAccount,
        _path: Option<&str>,
        _is_team: bool,
    ) -> Result<Vec<RemoteDirEntry>, DomainError> {
        Ok(self.remote_entries.clone())
    }

    fn create_remote_dir(&self, _account: &NasAccount, path: &str) -> Result<(), DomainError> {
        self.created_dirs.lock().unwrap().push(path.to_owned());
        Ok(())
    }
}

#[test]
fn end_to_end_sync_cycle_filters_and_reconciles() {
    let repo = JsonSyncRepository::in_memory();
    let local_fs = StdLocalFileSystem;

    // Seed account
    let account = repo
        .save_account(NasAccount {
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
        .unwrap();

    // Prepare isolated local sync folder with normal files + excluded files
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let temp_dir = std::env::temp_dir().join(format!("milu_deer_sync_test_{stamp}"));
    fs::create_dir_all(temp_dir.join("LocalSubDir")).unwrap();
    fs::write(temp_dir.join("report.txt"), b"hello milu deer").unwrap();
    fs::write(temp_dir.join(".hidden"), b"ignore me").unwrap();
    fs::write(temp_dir.join("scratch.tmp"), b"always excluded").unwrap();
    fs::write(temp_dir.join("link.lnk"), b"default ext excluded").unwrap();

    let pc_path = temp_dir.to_string_lossy().to_string();

    // Verify drive root rejection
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

    // Create valid TwoWay sync task
    let task = CreateTaskUseCase::new(&repo, &local_fs)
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

    // Overlap rejection check
    let overlap = CreateTaskUseCase::new(&repo, &local_fs).execute(CreateTaskInput {
        nas_acc_id: account.id,
        name: "重叠任务".into(),
        mode: SyncMode::UploadOnly,
        nas_path: "vol1/1000/other".into(),
        pc_path: temp_dir.join("LocalSubDir").to_string_lossy().to_string(),
        open_cloud: false,
        open_mirror: false,
        filter_rule: FilterRule::default(),
        selective_paths: vec![],
    });
    assert!(overlap.is_err());

    let gateway = MockNasGateway {
        remote_entries: vec![
            RemoteDirEntry {
                name: "RemoteFolder".into(),
                path: "vol1/1000/work/RemoteFolder".into(),
                is_dir: true,
                size: 0,
                mtime: 100,
                volume: 1,
                is_team: false,
            },
            RemoteDirEntry {
                name: "guide.pdf".into(),
                path: "vol1/1000/work/guide.pdf".into(),
                is_dir: false,
                size: 4096,
                mtime: 100,
                volume: 1,
                is_team: false,
            },
        ],
        created_dirs: Mutex::new(vec![]),
    };

    let report = RunSyncCycleUseCase::new(&gateway, &repo, &local_fs)
        .execute(task.id)
        .unwrap();

    assert_eq!(report.error_count, 0);
    assert_eq!(report.skipped_filtered, 3); // .hidden, scratch.tmp, link.lnk
    assert_eq!(report.uploaded_count, 1); // report.txt
    assert_eq!(report.downloaded_count, 1); // guide.pdf
    assert_eq!(report.dirs_created, 2); // LocalSubDir -> remote, RemoteFolder -> local
    assert!(temp_dir.join("RemoteFolder").is_dir());
    assert_eq!(
        gateway.created_dirs.lock().unwrap().as_slice(),
        &["vol1/1000/work/LocalSubDir".to_owned()]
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
    assert!(logs.len() >= 4);

    let mut settings = AppSettings::default();
    settings.global_upload_speed_limit = 2048;
    let saved = ManageSettingsUseCase::new(&repo).update(settings).unwrap();
    assert_eq!(saved.global_upload_speed_limit, 2048);

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn live_fnos_server_probe_login_and_browse() {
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
    assert!(!session.nas_name.is_empty());
    assert!(!session.fnos_version.is_empty());

    let account = NasAccount {
        id: 1,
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
    };

    let dirs = gw.list_remote_entries(&account, None, false).unwrap();
    assert!(
        !dirs.is_empty(),
        "expected live NAS file.lsDir to return at least one directory"
    );
}
