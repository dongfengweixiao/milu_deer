#![cfg(target_os = "linux")]

use milu_deer_application::dto::CreateTaskInput;
use milu_deer_application::use_cases::{
    CreateTaskUseCase, ManageCloudFileUseCase, RunSyncCycleUseCase,
};
use milu_deer_domain::entities::{
    AddressSpec, CloudState, CloudVfsAction, ConnectionType, DiscoveredDevice, FileSyncIndicator,
    FilterRule, NasAccount, NasServerProbe, RemoteDirEntry, RemoteSyncEntry, SyncMode,
    SyncedEntryState,
};
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::{
    CloudActionHandler, NasGateway, NasLoginSession, RefreshedNasToken, SyncRepository,
    SyncTransferSession,
};
use milu_deer_infrastructure::fs::StdLocalFileSystem;
use milu_deer_infrastructure::repositories::SqliteSyncRepository;
use milu_deer_infrastructure::shell::DolphinStatusServer;
use milu_deer_infrastructure::vfs::{
    CloudHydrator, Fuse3MountSession, LinuxFuseVfsManager, OFFLINE_MOUNT_NOTICE_FILE,
    is_fuse3_compiled,
};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

fn unique_dir(prefix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("{prefix}_{nanos}_{seq}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

struct DiskMockSession {
    remote_root: PathBuf,
    remote_prefix: String,
}

impl DiskMockSession {
    fn resolve(&self, remote_full: &str) -> PathBuf {
        let norm = remote_full.trim_start_matches('/');
        let rel = norm
            .strip_prefix(self.remote_prefix.trim_matches('/'))
            .unwrap_or(norm)
            .trim_start_matches('/');
        if rel.is_empty() {
            self.remote_root.clone()
        } else {
            self.remote_root.join(rel)
        }
    }

    fn walk(base: &Path, dir: &Path, prefix: &str, out: &mut Vec<RemoteSyncEntry>) {
        if let Ok(rd) = fs::read_dir(dir) {
            for entry in rd.flatten() {
                let path = entry.path();
                let rel = path
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                let meta = entry.metadata().unwrap();
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(1_700_000_000);
                let is_dir = meta.is_dir();
                out.push(RemoteSyncEntry {
                    rel_path: rel.clone(),
                    full_path: format!("/{}/{}", prefix.trim_matches('/'), rel),
                    name: entry.file_name().to_string_lossy().into_owned(),
                    is_dir,
                    size: if is_dir { 0 } else { meta.len() },
                    mtime,
                    ctime: mtime,
                });
                if is_dir {
                    Self::walk(base, &path, prefix, out);
                }
            }
        }
    }
}

impl SyncTransferSession for DiskMockSession {
    fn travel_tree(&mut self, _remote_root: &str) -> Result<Vec<RemoteSyncEntry>, DomainError> {
        let mut out = Vec::new();
        Self::walk(&self.remote_root, &self.remote_root, &self.remote_prefix, &mut out);
        Ok(out)
    }

    fn create_dir(&mut self, remote_full_path: &str, _mtime: i64) -> Result<(), DomainError> {
        fs::create_dir_all(self.resolve(remote_full_path))
            .map_err(|e| DomainError::FileSystem(e.to_string()))
    }

    fn upload_file(
        &mut self,
        local_full_path: &str,
        remote_full_path: &str,
        mtime: i64,
        _max_bytes_per_sec: Option<u64>,
    ) -> Result<(i64, u64), DomainError> {
        let dst = self.resolve(remote_full_path);
        if let Some(p) = dst.parent() {
            fs::create_dir_all(p).map_err(|e| DomainError::FileSystem(e.to_string()))?;
        }
        let bytes = fs::copy(local_full_path, &dst)
            .map_err(|e| DomainError::FileSystem(e.to_string()))?;
        Ok((mtime, bytes))
    }

    fn download_file(
        &mut self,
        remote_full_path: &str,
        _local_root_path: &str,
        local_full_path: &str,
        _max_bytes_per_sec: Option<u64>,
    ) -> Result<(i64, u64), DomainError> {
        let src = self.resolve(remote_full_path);
        let dst = Path::new(local_full_path);
        if let Some(p) = dst.parent() {
            fs::create_dir_all(p).map_err(|e| DomainError::FileSystem(e.to_string()))?;
        }
        let bytes = fs::copy(&src, dst).map_err(|e| DomainError::FileSystem(e.to_string()))?;
        let mtime = fs::metadata(&src)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(1_700_000_000);
        Ok((mtime, bytes))
    }

    fn delete_path(&mut self, remote_full_path: &str) -> Result<(), DomainError> {
        let p = self.resolve(remote_full_path);
        if p.is_dir() {
            fs::remove_dir_all(p).map_err(|e| DomainError::FileSystem(e.to_string()))
        } else if p.exists() {
            fs::remove_file(p).map_err(|e| DomainError::FileSystem(e.to_string()))
        } else {
            Ok(())
        }
    }
}

struct DiskMockGateway {
    remote_root: PathBuf,
    remote_prefix: String,
    hydration_downloads: AtomicU64,
}

impl DiskMockGateway {
    fn new(remote_root: PathBuf, remote_prefix: &str) -> Self {
        Self {
            remote_root,
            remote_prefix: remote_prefix.to_owned(),
            hydration_downloads: AtomicU64::new(0),
        }
    }
}

impl NasGateway for DiskMockGateway {
    fn probe_server(&self, spec: &AddressSpec) -> Result<NasServerProbe, DomainError> {
        Ok(NasServerProbe {
            address: spec.raw.clone(),
            host: spec.host.clone(),
            port: spec.port,
            use_https: spec.use_https,
            conn_type: spec.conn_type,
            reachable: true,
            sync_app_installed: true,
            fn_id: None,
            os_edition: Some("fnOS".into()),
            sync_server_version: Some("1.0".into()),
            message: "ok".into(),
        })
    }

    fn login(&self, _: &AddressSpec, _: &str, _: &str) -> Result<NasLoginSession, DomainError> {
        unreachable!()
    }
    fn refresh_token(&self, _: &NasAccount) -> Result<RefreshedNasToken, DomainError> {
        Ok(RefreshedNasToken {
            token: "fresh-tok".into(),
            long_token: None,
            back_id: "01".into(),
        })
    }
    fn discover_lan_devices(&self) -> Result<Vec<DiscoveredDevice>, DomainError> {
        Ok(vec![])
    }
    fn list_remote_entries(&self, _: &NasAccount, _: Option<&str>, _: bool) -> Result<Vec<RemoteDirEntry>, DomainError> {
        Ok(vec![])
    }
    fn create_remote_dir(&self, _: &NasAccount, _: &str) -> Result<(), DomainError> {
        Ok(())
    }
    fn open_sync_session(
        &self,
        _account: &NasAccount,
        _watch_root: &str,
    ) -> Result<Box<dyn SyncTransferSession>, DomainError> {
        self.hydration_downloads.fetch_add(1, Ordering::Relaxed);
        Ok(Box::new(DiskMockSession {
            remote_root: self.remote_root.clone(),
            remote_prefix: self.remote_prefix.clone(),
        }))
    }
}

struct TestBridge {
    gateway: Arc<DiskMockGateway>,
    repo: Arc<SqliteSyncRepository>,
    fs: Arc<StdLocalFileSystem>,
    status_server: Arc<DolphinStatusServer>,
    vfs_manager: Mutex<Option<Arc<LinuxFuseVfsManager>>>,
    local_change_notifications: AtomicU64,
}

impl CloudHydrator for TestBridge {
    fn hydrate(
        &self,
        task_id: u64,
        rel_path: &str,
        cache_root: &Path,
    ) -> Result<SyncedEntryState, DomainError> {
        ManageCloudFileUseCase::new(self.gateway.as_ref(), self.repo.as_ref(), self.fs.as_ref())
            .with_status_publisher(self.status_server.as_ref())
            .hydrate_file_on_demand(task_id, rel_path, &cache_root.to_string_lossy())
    }

    fn notify_local_change(&self, _task_id: u64) {
        self.local_change_notifications.fetch_add(1, Ordering::Relaxed);
    }
}

impl CloudActionHandler for TestBridge {
    fn handle_cloud_action(
        &self,
        abs_path: &str,
        action: CloudVfsAction,
    ) -> Result<String, DomainError> {
        let vfs = self
            .vfs_manager
            .lock()
            .unwrap()
            .clone()
            .expect("vfs set");
        let (task_id, rel_path, cache_root) = vfs
            .resolve_abs_path(abs_path)
            .ok_or_else(|| DomainError::NotFound("not mounted".into()))?;
        let res = ManageCloudFileUseCase::new(
            self.gateway.as_ref(),
            self.repo.as_ref(),
            self.fs.as_ref(),
        )
        .with_status_publisher(self.status_server.as_ref())
        .execute_action(task_id, &rel_path, &cache_root.to_string_lossy(), action)?;
        if let Ok(Some(updated)) = self.repo.get_task(task_id) {
            vfs.sync_task(&updated);
        }
        Ok(res.summary)
    }
}

fn seed_account(repo: &SqliteSyncRepository) -> NasAccount {
    repo.save_account(NasAccount {
        id: 0,
        nas_id: "nas-cloud-test".into(),
        uid: 1000,
        nas_name: "CloudNAS".into(),
        address: "http://192.168.1.50:5666".into(),
        host: "192.168.1.50".into(),
        port: 5666,
        use_https: false,
        username: "tester".into(),
        conn_type: ConnectionType::Ip,
        token: "tok".into(),
        long_token: "ltok".into(),
        secret: "sec".into(),
        back_id: "01".into(),
        fn_id: None,
        fnos_version: "1.0".into(),
        os_edition: "fnOS".into(),
        sync_app_installed: true,
        connected: true,
        created_at: 100,
        updated_at: 100,
    })
    .unwrap()
}

#[test]
fn on_demand_two_way_vfs_placeholders_hydration_pin_dehydrate_and_ipc_actions() {
    let root = unique_dir("milu_ondemand_vfs");
    let remote_dir = root.join("nas_remote");
    let mount_dir = root.join("user_cloud_mount");
    let cache_base = root.join("cloud_cache");
    let sock_path = root.join("file-status.sock");

    fs::create_dir_all(remote_dir.join("docs")).unwrap();
    fs::create_dir_all(&mount_dir).unwrap();
    fs::write(remote_dir.join("docs/manual.txt"), b"Hello from NAS cloud!").unwrap();
    fs::write(remote_dir.join("notes.txt"), b"Pinned notes content").unwrap();

    let repo = Arc::new(SqliteSyncRepository::in_memory().unwrap());
    let account = seed_account(&repo);
    let gateway = Arc::new(DiskMockGateway::new(remote_dir.clone(), "vol1/1000/cloud"));
    let local_fs = Arc::new(StdLocalFileSystem);
    let status_server = Arc::new(DolphinStatusServer::start_at(sock_path.clone()).unwrap());

    let bridge = Arc::new(TestBridge {
        gateway: Arc::clone(&gateway),
        repo: Arc::clone(&repo),
        fs: Arc::clone(&local_fs),
        status_server: Arc::clone(&status_server),
        vfs_manager: Mutex::new(None),
        local_change_notifications: AtomicU64::new(0),
    });

    // Use virtual VFS state directly (kernel mount tested separately below when /dev/fuse allows)
    let vfs_manager = Arc::new(LinuxFuseVfsManager::new(
        cache_base.clone(),
        Arc::clone(&bridge) as Arc<dyn CloudHydrator>,
        false,
    ));
    *bridge.vfs_manager.lock().unwrap() = Some(Arc::clone(&vfs_manager));
    status_server.set_cloud_action_handler(Arc::clone(&bridge) as Arc<dyn CloudActionHandler>);

    let task = CreateTaskUseCase::new(repo.as_ref(), local_fs.as_ref())
        .with_status_publisher(status_server.as_ref())
        .execute(CreateTaskInput {
            nas_acc_id: account.id,
            name: "按需同步测试".into(),
            mode: SyncMode::TwoWay,
            nas_path: "vol1/1000/cloud".into(),
            pc_path: mount_dir.to_string_lossy().into_owned(),
            open_cloud: true,
            open_mirror: false,
            filter_rule: FilterRule::default(),
            selective_paths: vec![],
        })
        .unwrap();
    vfs_manager.sync_task(&task);

    let effective_cache = vfs_manager.effective_local_root(&task);

    // 1. First sync cycle discovers remote tree as CloudOnly placeholders (0 downloads!)
    let r1 = RunSyncCycleUseCase::new(gateway.as_ref(), repo.as_ref(), local_fs.as_ref())
        .with_status_publisher(status_server.as_ref())
        .with_local_root_override(&effective_cache)
        .execute(task.id)
        .unwrap();
    assert_eq!(r1.error_count, 0);
    assert_eq!(r1.downloaded_count, 0, "open_cloud must NOT eagerly download remote files");

    let refreshed = repo.get_task(task.id).unwrap().unwrap();
    vfs_manager.sync_task(&refreshed);
    assert!(
        !Path::new(&effective_cache).join("docs/manual.txt").exists(),
        "placeholder should occupy zero files in cache_root"
    );

    // Verify FUSE3 virtual attributes show real size & 0 blocks!
    let vfs_state = vfs_manager.get_state(task.id).unwrap();
    let attr = vfs_state.getattr("/docs/manual.txt").unwrap();
    assert!(!attr.is_dir);
    assert_eq!(attr.size, b"Hello from NAS cloud!".len() as u64);
    assert_eq!(attr.blocks, 0);

    // Verify status indicator is CloudOnly ("CLOUD")
    let manual_abs = mount_dir.join("docs/manual.txt");
    assert_eq!(
        status_server.resolve_status(&manual_abs.to_string_lossy()),
        FileSyncIndicator::CloudOnly
    );

    // 2. Second sync cycle is a 0-diff no-op and must NOT delete remote CloudOnly files!
    let r2 = RunSyncCycleUseCase::new(gateway.as_ref(), repo.as_ref(), local_fs.as_ref())
        .with_status_publisher(status_server.as_ref())
        .with_local_root_override(&effective_cache)
        .execute(task.id)
        .unwrap();
    assert_eq!(r2.deleted_remote_count, 0);
    assert!(remote_dir.join("docs/manual.txt").exists());

    // 3. Opening placeholder through FUSE3 triggers transparent on-demand hydration!
    let fh = vfs_state.open("/docs/manual.txt", libc::O_RDONLY, 0).unwrap();
    let mut buf = vec![0u8; 64];
    let n = vfs_state.read(fh, 0, &mut buf).unwrap();
    vfs_state.release(fh).unwrap();
    assert_eq!(&buf[..n], b"Hello from NAS cloud!");
    assert!(Path::new(&effective_cache).join("docs/manual.txt").is_file());
    assert_eq!(
        status_server.resolve_status(&manual_abs.to_string_lossy()),
        FileSyncIndicator::Synced
    );

    // 4. Context-menu IPC over Unix socket: IS_CLOUD_PATH + PIN + DEHYDRATE (blocked when pinned) + UNPIN + DEHYDRATE
    let stream = UnixStream::connect(&sock_path).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    let mut read_until = |prefix: &str| -> String {
        let mut line = String::new();
        loop {
            line.clear();
            let n = reader.read_line(&mut line).unwrap();
            assert!(n > 0);
            let trimmed = line.trim_end_matches(['\r', '\n']);
            if trimmed.starts_with(prefix) {
                return trimmed.to_owned();
            }
        }
    };

    let notes_abs = mount_dir.join("notes.txt");
    writeln!(writer, "IS_CLOUD_PATH:{}", notes_abs.display()).unwrap();
    writer.flush().unwrap();
    assert_eq!(
        read_until("CLOUD_PATH:"),
        format!("CLOUD_PATH:1:{}", notes_abs.display())
    );

    // Pin notes.txt (auto-downloads & pins!)
    writeln!(writer, "ACTION_PIN:{}", notes_abs.display()).unwrap();
    writer.flush().unwrap();
    assert!(read_until("ACTION_").starts_with("ACTION_OK:PIN:"));
    assert!(Path::new(&effective_cache).join("notes.txt").is_file());
    assert_eq!(
        status_server.resolve_status(&notes_abs.to_string_lossy()),
        FileSyncIndicator::Pinned
    );

    // Dehydrate pinned file -> refused!
    writeln!(writer, "ACTION_DEHYDRATE:{}", notes_abs.display()).unwrap();
    writer.flush().unwrap();
    assert!(read_until("ACTION_").starts_with("ACTION_ERR:DEHYDRATE:"));

    // Unpin then dehydrate -> frees local space back to CloudOnly!
    writeln!(writer, "ACTION_UNPIN:{}", notes_abs.display()).unwrap();
    writer.flush().unwrap();
    assert!(read_until("ACTION_").starts_with("ACTION_OK:UNPIN:"));

    writeln!(writer, "ACTION_DEHYDRATE:{}", notes_abs.display()).unwrap();
    writer.flush().unwrap();
    assert!(read_until("ACTION_").starts_with("ACTION_OK:DEHYDRATE:"));
    assert!(!Path::new(&effective_cache).join("notes.txt").exists());
    assert_eq!(
        status_server.resolve_status(&notes_abs.to_string_lossy()),
        FileSyncIndicator::CloudOnly
    );

    // 5. Deleting a CloudOnly placeholder via FUSE3 propagates deletion to NAS on next sync!
    vfs_state.unlink("/notes.txt").unwrap();
    let pending_del = vfs_manager.take_pending_cloud_deletions(task.id);
    assert!(pending_del.contains("notes.txt"));
    let r3 = RunSyncCycleUseCase::new(gateway.as_ref(), repo.as_ref(), local_fs.as_ref())
        .with_status_publisher(status_server.as_ref())
        .with_local_root_override(&effective_cache)
        .with_pending_cloud_deletions(&pending_del)
        .execute(task.id)
        .unwrap();
    assert_eq!(r3.deleted_remote_count, 1);
    assert!(!remote_dir.join("notes.txt").exists());

    // 6. Creating a new local file via FUSE3 uploads to NAS and stays Hydrated locally!
    let new_fh = vfs_state.create("/created_local.txt", libc::O_RDWR).unwrap();
    vfs_state.write(new_fh, 0, b"brand new local doc").unwrap();
    vfs_state.release(new_fh).unwrap();
    assert!(bridge.local_change_notifications.load(Ordering::Relaxed) >= 1);

    let r4 = RunSyncCycleUseCase::new(gateway.as_ref(), repo.as_ref(), local_fs.as_ref())
        .with_status_publisher(status_server.as_ref())
        .with_local_root_override(&effective_cache)
        .execute(task.id)
        .unwrap();
    assert_eq!(r4.uploaded_count, 1);
    assert_eq!(
        fs::read(remote_dir.join("created_local.txt")).unwrap(),
        b"brand new local doc"
    );
    let final_task = repo.get_task(task.id).unwrap().unwrap();
    let created_snap = final_task
        .sync_snapshot
        .iter()
        .find(|e| e.rel_path == "created_local.txt")
        .unwrap();
    assert_eq!(created_snap.cloud_state, CloudState::Hydrated);

    drop(writer);
    drop(reader);
    drop(status_server);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn libfuse3_bridge_is_compiled_and_real_mount_smoke_check() {
    // On this Arch Linux workstation with libfuse3 installed, cfg(milu_has_fuse3) must be active!
    assert!(
        is_fuse3_compiled(),
        "expected libfuse3 bridge to be compiled when fuse3 pkg-config is present"
    );

    // Attempt a real kernel mount if environment permits (sandboxed kernels may disallow fusermount3)
    let root = unique_dir("milu_fuse3_smoke");
    let remote_dir = root.join("nas");
    let mount_dir = root.join("mnt");
    let cache_dir = root.join("cache");
    fs::create_dir_all(&remote_dir).unwrap();
    fs::create_dir_all(&mount_dir).unwrap();
    fs::create_dir_all(&cache_dir).unwrap();
    fs::write(remote_dir.join("hello.txt"), b"fuse3 live test").unwrap();

    let repo = Arc::new(SqliteSyncRepository::in_memory().unwrap());
    let account = seed_account(&repo);
    let gateway = Arc::new(DiskMockGateway::new(remote_dir.clone(), "vol1/1000/smoke"));
    let local_fs = Arc::new(StdLocalFileSystem);
    let status_server = Arc::new(DolphinStatusServer::disabled());

    let bridge = Arc::new(TestBridge {
        gateway: Arc::clone(&gateway),
        repo: Arc::clone(&repo),
        fs: Arc::clone(&local_fs),
        status_server: Arc::clone(&status_server),
        vfs_manager: Mutex::new(None),
        local_change_notifications: AtomicU64::new(0),
    });

    let task = CreateTaskUseCase::new(repo.as_ref(), local_fs.as_ref())
        .execute(CreateTaskInput {
            nas_acc_id: account.id,
            name: "FUSE3 Smoke".into(),
            mode: SyncMode::TwoWay,
            nas_path: "vol1/1000/smoke".into(),
            pc_path: mount_dir.to_string_lossy().into_owned(),
            open_cloud: true,
            open_mirror: false,
            filter_rule: FilterRule::default(),
            selective_paths: vec![],
        })
        .unwrap();

    RunSyncCycleUseCase::new(gateway.as_ref(), repo.as_ref(), local_fs.as_ref())
        .with_local_root_override(&cache_dir.to_string_lossy())
        .execute(task.id)
        .unwrap();
    let synced_task = repo.get_task(task.id).unwrap().unwrap();

    let state = Arc::new(milu_deer_infrastructure::vfs::CloudVfsState::new(
        &synced_task,
        cache_dir.clone(),
        bridge,
    ));

    match Fuse3MountSession::mount(state) {
        Ok(session) => {
            std::thread::sleep(Duration::from_millis(150));
            let content = fs::read(mount_dir.join("hello.txt")).expect("read via real FUSE3 mount");
            assert_eq!(content, b"fuse3 live test");
            drop(session);
        }
        Err(err) => {
            // In restricted sandboxes fusermount3 may not be permitted to call mount(2)
            eprintln!("Skipping real kernel FUSE3 mount assertion in sandbox: {err}");
        }
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn offline_notice_file_lifecycle_and_cache_restore_on_disable() {
    use std::os::unix::fs::PermissionsExt;

    let root = unique_dir("milu_offline_notice");
    let remote_dir = root.join("nas");
    let mount_dir = root.join("mount_dir");
    let cache_base = root.join("cache_base");
    fs::create_dir_all(&remote_dir).unwrap();
    fs::create_dir_all(&mount_dir).unwrap();

    // Pre-existing user file in mount_dir before enabling on-demand sync
    fs::write(mount_dir.join("preexisting.txt"), b"keep me safe").unwrap();

    let repo = Arc::new(SqliteSyncRepository::in_memory().unwrap());
    let account = seed_account(&repo);
    let gateway = Arc::new(DiskMockGateway::new(remote_dir.clone(), "vol1/1000/notice"));
    let local_fs = Arc::new(StdLocalFileSystem);
    let status_server = Arc::new(DolphinStatusServer::disabled());

    let bridge = Arc::new(TestBridge {
        gateway: Arc::clone(&gateway),
        repo: Arc::clone(&repo),
        fs: Arc::clone(&local_fs),
        status_server: Arc::clone(&status_server),
        vfs_manager: Mutex::new(None),
        local_change_notifications: AtomicU64::new(0),
    });

    let mut task = CreateTaskUseCase::new(repo.as_ref(), local_fs.as_ref())
        .execute(CreateTaskInput {
            nas_acc_id: account.id,
            name: "Notice Test".into(),
            mode: SyncMode::TwoWay,
            nas_path: "vol1/1000/notice".into(),
            pc_path: mount_dir.to_string_lossy().into_owned(),
            open_cloud: true,
            open_mirror: false,
            filter_rule: FilterRule::default(),
            selective_paths: vec![],
        })
        .unwrap();

    {
        let vfs = LinuxFuseVfsManager::new(
            cache_base.clone(),
            Arc::clone(&bridge) as Arc<dyn CloudHydrator>,
            false,
        );
        vfs.sync_task(&task);

        let cache_root = vfs.cache_root_for_task(task.id);
        let notice_path = mount_dir.join(OFFLINE_MOUNT_NOTICE_FILE);

        // Pre-existing file migrated to cache_root; offline notice written read-only in mount_dir
        assert_eq!(fs::read(cache_root.join("preexisting.txt")).unwrap(), b"keep me safe");
        assert!(!mount_dir.join("preexisting.txt").exists());
        assert!(notice_path.is_file());
        assert!(!cache_root.join(OFFLINE_MOUNT_NOTICE_FILE).exists());

        let notice_text = fs::read_to_string(&notice_path).unwrap();
        assert!(notice_text.contains(&cache_root.to_string_lossy().to_string()));
        let mode = fs::metadata(&notice_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o444);
        // Drop simulates normal app exit: notice file and cache_root remain intact!
    }

    let cache_root_after_exit = cache_base.join(format!("task_{}", task.id));
    assert!(mount_dir.join(OFFLINE_MOUNT_NOTICE_FILE).is_file());
    assert!(cache_root_after_exit.join("preexisting.txt").is_file());

    // Simulate app restart -> notice file must NOT be migrated into cache_root
    let vfs2 = LinuxFuseVfsManager::new(
        cache_base.clone(),
        Arc::clone(&bridge) as Arc<dyn CloudHydrator>,
        false,
    );
    vfs2.sync_task(&task);
    assert!(!cache_root_after_exit.join(OFFLINE_MOUNT_NOTICE_FILE).exists());
    assert!(mount_dir.join(OFFLINE_MOUNT_NOTICE_FILE).is_file());

    // Simulate user disabling open_cloud -> notice removed & cached file restored to mount_dir!
    task.open_cloud = false;
    vfs2.sync_task(&task);
    assert!(!mount_dir.join(OFFLINE_MOUNT_NOTICE_FILE).exists());
    assert_eq!(fs::read(mount_dir.join("preexisting.txt")).unwrap(), b"keep me safe");

    let _ = fs::remove_dir_all(&root);
}
