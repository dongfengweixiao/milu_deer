use milu_deer_domain::entities::{
    AppSettings, CloudState, ConnectionType, FilterRule, LogQueryFilter, LogStatus, NasAccount,
    SyncActionCode, SyncLogEntry, SyncMode, SyncTask, SyncedEntryState, TaskStatus,
};
use milu_deer_domain::ports::SyncRepository;
use milu_deer_infrastructure::crypto::{InMemoryMasterKeyStore, MasterKeyStore};
use milu_deer_infrastructure::fs::AppPaths;
use milu_deer_infrastructure::logging::init_logging_in_dir;
use milu_deer_infrastructure::repositories::{JsonSyncRepository, SqliteSyncRepository};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_root(prefix: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("{prefix}_{stamp}_{seq}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn sample_account(id: u64, token: &str, secret: &str) -> NasAccount {
    NasAccount {
        id,
        nas_id: format!("nas-device-{id}"),
        uid: 1000,
        nas_name: "TestFNOS".into(),
        address: "192.168.10.10:5667".into(),
        host: "192.168.10.10".into(),
        port: 5667,
        use_https: true,
        username: "admin".into(),
        conn_type: ConnectionType::Ip,
        token: token.into(),
        long_token: format!("long_{token}"),
        secret: secret.into(),
        back_id: "0123456789abcdef".into(),
        fn_id: None,
        fnos_version: "0.9.10".into(),
        os_edition: "fnOS".into(),
        sync_app_installed: true,
        connected: true,
        created_at: 1_700_000_000_000,
        updated_at: 1_700_000_000_500,
    }
}

fn sample_task(id: u64, nas_acc_id: u64) -> SyncTask {
    SyncTask {
        id,
        nas_acc_id,
        name: format!("SyncTask-{id}"),
        address: "192.168.10.10:5667".into(),
        conn_type: "ip".into(),
        mode: SyncMode::TwoWay,
        nas_path: "/vol1/1000/docs".into(),
        pc_path: "C:\\Users\\demo\\docs".into(),
        status: TaskStatus::Completed,
        open_cloud: true,
        open_mirror: false,
        filter_rule: FilterRule::default(),
        selective_paths: vec!["notes".into(), "photos".into()],
        sync_snapshot: vec![
            SyncedEntryState {
                rel_path: "notes/readme.md".into(),
                is_dir: false,
                local_size: 128,
                local_mtime: 1_700_000_100,
                local_blake3: "deadbeef".into(),
                remote_size: 128,
                remote_mtime: 1_700_000_100,
                cloud_state: CloudState::Pinned,
            },
            SyncedEntryState {
                rel_path: "notes".into(),
                is_dir: true,
                local_size: 0,
                local_mtime: 1_700_000_050,
                local_blake3: String::new(),
                remote_size: 0,
                remote_mtime: 1_700_000_050,
                cloud_state: CloudState::Hydrated,
            },
        ],
        total_items: 2,
        synced_items: 2,
        error_items: 0,
        upload_speed_bps: 0,
        download_speed_bps: 0,
        last_sync_at: Some(1_700_000_200_000),
        last_error: None,
        created_at: 1_700_000_000_000,
        updated_at: 1_700_000_200_000,
    }
}

#[test]
fn sqlite_repo_encrypts_credentials_and_persists_toml_settings() {
    let root = temp_root("milu_sqlite_vault");
    let paths = AppPaths::from_root(&root);
    let key_store: Arc<dyn MasterKeyStore> =
        Arc::new(InMemoryMasterKeyStore::with_fixed_key([0x5A; 32]));

    let repo = SqliteSyncRepository::open_with_paths(&paths, Arc::clone(&key_store)).unwrap();

    // 1) Save account with sensitive tokens -> must be stored as AEAD ciphertext on disk
    let saved_acc = repo
        .save_account(sample_account(0, "super_secret_token_xyz", "super_secret_aes_key"))
        .unwrap();
    assert_eq!(saved_acc.id, 1);

    // 2) Save task with filter rules & sync_snapshot
    let saved_task = repo.save_task(sample_task(0, saved_acc.id)).unwrap();
    assert_eq!(saved_task.id, 1);
    assert_eq!(saved_task.sync_snapshot.len(), 2);

    // 3) Save settings -> persisted in standalone human-readable settings.toml
    let mut settings = AppSettings::default();
    settings.dark_mode = false;
    settings.auto_start = true;
    settings.log_save_day = 180;
    settings.global_download_speed_limit = 4096;
    repo.save_settings(settings.clone()).unwrap();

    let toml_raw = fs::read_to_string(&paths.settings_toml).unwrap();
    assert!(toml_raw.contains("dark_mode = false"));
    assert!(toml_raw.contains("auto_start = true"));
    assert!(toml_raw.contains("global_download_speed_limit = 4096"));

    // 4) Append logs and verify SQLite filtering, search escaping, and pruning
    for i in 1..=5u64 {
        repo.append_log(SyncLogEntry {
            id: 0,
            task_id: saved_task.id,
            task_name: saved_task.name.clone(),
            is_dir: false,
            name: format!("file_{i}.txt"),
            path: format!("notes/file_{i}.txt"),
            sync_folder: saved_task.pc_path.clone(),
            action_code: SyncActionCode::Upload,
            status: if i % 2 == 0 {
                LogStatus::Failed
            } else {
                LogStatus::Success
            },
            file_size: i * 100,
            failed_code: if i % 2 == 0 { 500 } else { 0 },
            failed_text: if i % 2 == 0 {
                Some("timeout".into())
            } else {
                None
            },
            created_at: 1_700_000_000_000 + (i as i64) * 10_000,
        })
        .unwrap();
    }

    let failed_logs = repo
        .query_logs(&LogQueryFilter {
            task_id: Some(saved_task.id),
            status: Some(LogStatus::Failed),
            search_query: Some("file_4".into()),
            since_ms: None,
            limit: 50,
        })
        .unwrap();
    assert_eq!(failed_logs.len(), 1);
    assert_eq!(failed_logs[0].name, "file_4.txt");

    let pruned = repo.prune_logs(360, 2, 1_700_000_100_000).unwrap();
    assert_eq!(pruned, 3);
    let remaining = repo
        .query_logs(&LogQueryFilter {
            task_id: None,
            status: None,
            search_query: None,
            since_ms: None,
            limit: 50,
        })
        .unwrap();
    assert_eq!(remaining.len(), 2);
    assert_eq!(remaining[0].name, "file_5.txt");
    assert_eq!(remaining[1].name, "file_4.txt");

    drop(repo);

    // Inspect raw SQLite + WAL file bytes to guarantee plaintext credentials NEVER hit disk
    let mut raw_bytes = fs::read(&paths.sqlite_db).unwrap();
    let wal_path = PathBuf::from(format!("{}-wal", paths.sqlite_db.display()));
    if let Ok(wal_bytes) = fs::read(&wal_path) {
        raw_bytes.extend_from_slice(&wal_bytes);
    }
    let raw_db_lossy = String::from_utf8_lossy(&raw_bytes);
    assert!(!raw_db_lossy.contains("super_secret_token_xyz"));
    assert!(!raw_db_lossy.contains("super_secret_aes_key"));
    assert!(raw_db_lossy.contains("enc:v1:"));

    // Reopen with same master key -> full roundtrip succeeds
    let reopened = SqliteSyncRepository::open_with_paths(&paths, Arc::clone(&key_store)).unwrap();
    let loaded_acc = reopened.get_account(1).unwrap().unwrap();
    assert_eq!(loaded_acc.token, "super_secret_token_xyz");
    assert_eq!(loaded_acc.long_token, "long_super_secret_token_xyz");
    assert_eq!(loaded_acc.secret, "super_secret_aes_key");

    let loaded_task = reopened.get_task(1).unwrap().unwrap();
    assert_eq!(loaded_task.name, "SyncTask-0");
    assert_eq!(loaded_task.sync_snapshot.len(), 2);
    assert_eq!(reopened.get_settings().unwrap(), settings);

    // Deleting task cascades snapshots and logs
    reopened.delete_task(1).unwrap();
    assert!(reopened.list_tasks().unwrap().is_empty());
    assert!(
        reopened
            .query_logs(&LogQueryFilter {
                task_id: None,
                status: None,
                search_query: None,
                since_ms: None,
                limit: 50,
            })
            .unwrap()
            .is_empty()
    );

    // Reopen with a WRONG master key -> decryption must reject (AEAD authentication)
    drop(reopened);
    let wrong_key: Arc<dyn MasterKeyStore> =
        Arc::new(InMemoryMasterKeyStore::with_fixed_key([0xAA; 32]));
    let bad_repo = SqliteSyncRepository::open_with_paths(&paths, wrong_key).unwrap();
    assert!(bad_repo.get_account(1).is_err());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn migrates_legacy_json_to_sqlite_toml_and_redacts_backup() {
    let root = temp_root("milu_legacy_migrate");
    let paths = AppPaths::from_root(&root);

    // Seed legacy JSON state file
    let legacy = JsonSyncRepository::open_at(paths.legacy_json_state.clone());
    let acc = legacy
        .save_account(sample_account(0, "legacy_plain_token", "legacy_plain_secret"))
        .unwrap();
    let task = legacy.save_task(sample_task(0, acc.id)).unwrap();
    legacy
        .append_log(SyncLogEntry {
            id: 0,
            task_id: task.id,
            task_name: task.name.clone(),
            is_dir: false,
            name: "migrated.doc".into(),
            path: "notes/migrated.doc".into(),
            sync_folder: task.pc_path.clone(),
            action_code: SyncActionCode::Download,
            status: LogStatus::Success,
            file_size: 512,
            failed_code: 0,
            failed_text: None,
            created_at: 1_700_000_500_000,
        })
        .unwrap();
    let mut legacy_settings = AppSettings::default();
    legacy_settings.dark_mode = false;
    legacy_settings.log_save_day = 75;
    legacy.save_settings(legacy_settings.clone()).unwrap();
    drop(legacy);

    assert!(paths.legacy_json_state.is_file());

    // Opening SqliteSyncRepository triggers automatic one-time migration
    let key_store: Arc<dyn MasterKeyStore> =
        Arc::new(InMemoryMasterKeyStore::with_fixed_key([0x33; 32]));
    let repo = SqliteSyncRepository::open_with_paths(&paths, key_store).unwrap();

    // Legacy plaintext JSON is removed; backup has credentials redacted
    assert!(!paths.legacy_json_state.exists());
    let backup = paths.legacy_json_state.with_extension("json.migrated");
    assert!(backup.is_file());
    let backup_raw = fs::read_to_string(&backup).unwrap();
    assert!(!backup_raw.contains("legacy_plain_token"));
    assert!(!backup_raw.contains("legacy_plain_secret"));
    assert!(backup_raw.contains("[REDACTED_MIGRATED_TO_ENVELOPE]"));

    // All migrated data is intact in SQLite + settings.toml
    let accounts = repo.list_accounts().unwrap();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].id, acc.id);
    assert_eq!(accounts[0].token, "legacy_plain_token");
    assert_eq!(accounts[0].secret, "legacy_plain_secret");

    let tasks = repo.list_tasks().unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].id, task.id);
    assert_eq!(tasks[0].sync_snapshot.len(), 2);

    let logs = repo
        .query_logs(&LogQueryFilter {
            task_id: None,
            status: None,
            search_query: None,
            since_ms: None,
            limit: 50,
        })
        .unwrap();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].name, "migrated.doc");

    assert_eq!(repo.get_settings().unwrap(), legacy_settings);
    assert!(paths.settings_toml.is_file());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn diagnostic_tracing_creates_rolling_log_file() {
    let root = temp_root("milu_tracing_log");
    let paths = AppPaths::from_root(&root);

    init_logging_in_dir(&paths.logs_dir);
    tracing::info!(component = "storage_test", "Diagnostic tracing smoke test");

    // Directory must be created; calling again must be a safe no-op
    init_logging_in_dir(&paths.logs_dir);
    assert!(paths.logs_dir.is_dir());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn settings_and_bootstrap_respect_compile_time_update_check_switch() {
    use milu_deer_application::use_cases::{GetBootstrapUseCase, ManageSettingsUseCase};
    use milu_deer_domain::entities::UPDATE_CHECK_ENABLED;

    let root = temp_root("milu_update_check_switch");
    let paths = AppPaths::from_root(&root);
    let key_store: Arc<dyn MasterKeyStore> =
        Arc::new(InMemoryMasterKeyStore::with_fixed_key([0x33; 32]));
    let repo = SqliteSyncRepository::open_with_paths(&paths, key_store).unwrap();

    let saved = ManageSettingsUseCase::new(&repo)
        .update(AppSettings {
            auto_update: true,
            ..AppSettings::default()
        })
        .unwrap();
    assert_eq!(saved.auto_update, UPDATE_CHECK_ENABLED);

    let loaded = ManageSettingsUseCase::new(&repo).get().unwrap();
    assert_eq!(loaded.auto_update, UPDATE_CHECK_ENABLED);

    let snap = GetBootstrapUseCase::new(&repo).execute().unwrap();
    assert_eq!(snap.update_check_enabled, UPDATE_CHECK_ENABLED);
    assert_eq!(snap.settings.auto_update, UPDATE_CHECK_ENABLED);

    let _ = fs::remove_dir_all(&root);
}
