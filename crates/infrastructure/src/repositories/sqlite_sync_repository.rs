//! SQLite (`sqlx`, WAL mode) repository for high-frequency structured data:
//! - Accounts metadata (with AES-256-GCM envelope-encrypted session credentials)
//! - Sync tasks & normalized per-file sync snapshots (`task_sync_snapshots`)
//! - Indexed sync history logs (`sync_logs`)
//! - Low-frequency `AppSettings` delegated to standalone `TomlSettingsStore` (`settings.toml`)
//! - Automatic one-time migration from legacy `milu_deer_state.json` (redacting migrated tokens).

use crate::crypto::{AccountCredentials, EnvelopeCipher, InMemoryMasterKeyStore, KeyringMasterKeyStore, MasterKeyStore};
use crate::fs::AppPaths;
use crate::repositories::{JsonSyncRepository, TomlSettingsStore};
use milu_deer_domain::entities::{
    AppSettings, CloudState, ConnectionType, FilterRule, LogQueryFilter, LogStatus, NasAccount,
    SyncActionCode, SyncLogEntry, SyncMode, SyncTask, SyncedEntryState, TaskStatus,
};
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::SyncRepository;
use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{QueryBuilder, Row, Sqlite, SqlitePool};
use std::collections::HashMap;
use std::fs;
use std::future::Future;
use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::{Builder as RuntimeBuilder, Handle, Runtime};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredFilterRule {
    ignore_dotfiles: bool,
    enable_ignore_ext: bool,
    ignore_extensions: Vec<String>,
    enable_size_lower: bool,
    size_lower_bound: u64,
    enable_size_upper: bool,
    size_upper_bound: u64,
}

impl From<&FilterRule> for StoredFilterRule {
    fn from(r: &FilterRule) -> Self {
        Self {
            ignore_dotfiles: r.ignore_dotfiles,
            enable_ignore_ext: r.enable_ignore_ext,
            ignore_extensions: r.ignore_extensions.clone(),
            enable_size_lower: r.enable_size_lower,
            size_lower_bound: r.size_lower_bound,
            enable_size_upper: r.enable_size_upper,
            size_upper_bound: r.size_upper_bound,
        }
    }
}

impl From<StoredFilterRule> for FilterRule {
    fn from(r: StoredFilterRule) -> Self {
        Self {
            ignore_dotfiles: r.ignore_dotfiles,
            enable_ignore_ext: r.enable_ignore_ext,
            ignore_extensions: r.ignore_extensions,
            enable_size_lower: r.enable_size_lower,
            size_lower_bound: r.size_lower_bound,
            enable_size_upper: r.enable_size_upper,
            size_upper_bound: r.size_upper_bound,
        }
    }
}

fn account_aad(account_id: u64) -> Vec<u8> {
    format!("milu-deer:account-creds:v1:{account_id}").into_bytes()
}

fn escape_like_pattern(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' | '%' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            other => out.push(other),
        }
    }
    out
}

/// Production local persistence repository backed by:
/// - `sqlx` SQLite (WAL mode) for accounts, tasks, per-file sync snapshots, and indexed logs
/// - `EnvelopeCipher` (`keyring` master key + AES-256-GCM) for sensitive login credentials
/// - `TomlSettingsStore` (`settings.toml`) for application preferences
pub struct SqliteSyncRepository {
    runtime: Arc<Runtime>,
    pool: SqlitePool,
    cipher: EnvelopeCipher,
    settings_store: TomlSettingsStore,
}

impl Drop for SqliteSyncRepository {
    fn drop(&mut self) {
        self.run_async(self.pool.close());
    }
}

/// Optional environment variable forcing an in-memory master key store instead of OS keyring.
pub const ENV_IN_MEMORY_KEYSTORE: &str = "MILU_DEER_IN_MEMORY_KEYSTORE";

fn env_flag_enabled(name: &str) -> bool {
    std::env::var(name)
        .map(|v| {
            let trimmed = v.trim();
            trimmed == "1" || trimmed.eq_ignore_ascii_case("true")
        })
        .unwrap_or(false)
}

impl SqliteSyncRepository {
    /// Opens the default OS-standard storage layout (`AppPaths::resolve_default`),
    /// using the OS keyring for the envelope master key (unless `MILU_DEER_IN_MEMORY_KEYSTORE=1`
    /// is set for isolated testing), and automatically migrates any legacy `milu_deer_state.json`.
    pub fn open_default() -> Result<Self, DomainError> {
        let paths = AppPaths::resolve_default();
        let key_store: Arc<dyn MasterKeyStore> = if env_flag_enabled(ENV_IN_MEMORY_KEYSTORE) {
            tracing::info!("Using InMemoryMasterKeyStore due to MILU_DEER_IN_MEMORY_KEYSTORE");
            Arc::new(InMemoryMasterKeyStore::new())
        } else {
            Arc::new(KeyringMasterKeyStore::new(Some(
                paths.fallback_master_key.clone(),
            )))
        };
        Self::open_with_paths(&paths, key_store)
    }

    /// Opens a repository rooted at `paths` with an explicit `MasterKeyStore`
    /// (useful for deterministic integration tests without touching the OS keyring).
    pub fn open_with_paths(
        paths: &AppPaths,
        key_store: Arc<dyn MasterKeyStore>,
    ) -> Result<Self, DomainError> {
        let runtime = RuntimeBuilder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("milu-sqlx")
            .build()
            .map_err(|e| DomainError::Storage(format!("创建 SQLite 异步运行时失败: {e}")))?;
        Self::open_with_paths_and_runtime(paths, key_store, Arc::new(runtime))
    }

    /// Opens a repository rooted at `paths` sharing an externally managed Tokio runtime.
    pub fn open_with_paths_and_runtime(
        paths: &AppPaths,
        key_store: Arc<dyn MasterKeyStore>,
        runtime: Arc<Runtime>,
    ) -> Result<Self, DomainError> {
        fs::create_dir_all(&paths.config_dir)
            .map_err(|e| DomainError::Storage(format!("创建配置目录失败: {e}")))?;
        fs::create_dir_all(&paths.data_dir)
            .map_err(|e| DomainError::Storage(format!("创建数据目录失败: {e}")))?;

        let opts = SqliteConnectOptions::new()
            .filename(&paths.sqlite_db)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));

        let pool = runtime
            .block_on(async {
                SqlitePoolOptions::new()
                    .max_connections(4)
                    .connect_with(opts)
                    .await
            })
            .map_err(|e| DomainError::Storage(format!("打开 SQLite 数据库失败: {e}")))?;

        let repo = Self {
            runtime,
            pool,
            cipher: EnvelopeCipher::new(key_store),
            settings_store: TomlSettingsStore::open_at(paths.settings_toml.clone()),
        };

        repo.init_schema()?;
        repo.migrate_legacy_json_if_needed(&paths.legacy_json_state)?;

        tracing::info!(
            db = %paths.sqlite_db.display(),
            settings = %paths.settings_toml.display(),
            "Initialized SqliteSyncRepository (WAL + TOML settings + envelope encryption)"
        );
        Ok(repo)
    }

    /// Creates an isolated in-memory SQLite + in-memory keyring + in-memory settings
    /// repository for fast unit tests.
    pub fn in_memory() -> Result<Self, DomainError> {
        let runtime = Arc::new(
            RuntimeBuilder::new_multi_thread()
                .worker_threads(1)
                .enable_all()
                .thread_name("milu-sqlx-mem")
                .build()
                .map_err(|e| DomainError::Storage(format!("创建内存 SQLite 运行时失败: {e}")))?,
        );

        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .map_err(|e| DomainError::Storage(format!("解析内存 SQLite 连接串失败: {e}")))?
            .foreign_keys(true);

        let pool = runtime
            .block_on(async {
                SqlitePoolOptions::new()
                    .max_connections(1)
                    .connect_with(opts)
                    .await
            })
            .map_err(|e| DomainError::Storage(format!("打开内存 SQLite 失败: {e}")))?;

        let key_store: Arc<dyn MasterKeyStore> = Arc::new(InMemoryMasterKeyStore::new());
        let repo = Self {
            runtime,
            pool,
            cipher: EnvelopeCipher::new(key_store),
            settings_store: TomlSettingsStore::in_memory(),
        };
        repo.init_schema()?;
        Ok(repo)
    }

    fn run_async<F>(&self, fut: F) -> F::Output
    where
        F: Future + Send,
        F::Output: Send,
    {
        if Handle::try_current().is_ok() {
            std::thread::scope(|s| {
                s.spawn(|| self.runtime.block_on(fut))
                    .join()
                    .expect("milu sqlite worker thread panicked")
            })
        } else {
            self.runtime.block_on(fut)
        }
    }

    fn init_schema(&self) -> Result<(), DomainError> {
        self.run_async(async {
            let statements = [
                r#"
                CREATE TABLE IF NOT EXISTS accounts (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    nas_id TEXT NOT NULL,
                    uid INTEGER NOT NULL,
                    nas_name TEXT NOT NULL,
                    address TEXT NOT NULL,
                    host TEXT NOT NULL,
                    port INTEGER NOT NULL,
                    use_https INTEGER NOT NULL,
                    username TEXT NOT NULL,
                    conn_type TEXT NOT NULL,
                    credentials_enc TEXT NOT NULL,
                    fn_id TEXT,
                    fnos_version TEXT NOT NULL,
                    os_edition TEXT NOT NULL,
                    sync_app_installed INTEGER NOT NULL,
                    connected INTEGER NOT NULL,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                )
                "#,
                r#"
                CREATE TABLE IF NOT EXISTS tasks (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    nas_acc_id INTEGER NOT NULL,
                    name TEXT NOT NULL,
                    address TEXT NOT NULL,
                    conn_type TEXT NOT NULL,
                    mode TEXT NOT NULL,
                    nas_path TEXT NOT NULL,
                    pc_path TEXT NOT NULL,
                    status INTEGER NOT NULL,
                    open_cloud INTEGER NOT NULL,
                    open_mirror INTEGER NOT NULL DEFAULT 0,
                    filter_rule_json TEXT NOT NULL,
                    selective_paths_json TEXT NOT NULL,
                    total_items INTEGER NOT NULL DEFAULT 0,
                    synced_items INTEGER NOT NULL DEFAULT 0,
                    error_items INTEGER NOT NULL DEFAULT 0,
                    upload_speed_bps INTEGER NOT NULL DEFAULT 0,
                    download_speed_bps INTEGER NOT NULL DEFAULT 0,
                    last_sync_at INTEGER,
                    last_error TEXT,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                )
                "#,
                r#"
                CREATE INDEX IF NOT EXISTS idx_tasks_nas_acc_id
                ON tasks (nas_acc_id)
                "#,
                r#"
                CREATE TABLE IF NOT EXISTS task_sync_snapshots (
                    task_id INTEGER NOT NULL,
                    rel_path TEXT NOT NULL,
                    is_dir INTEGER NOT NULL,
                    local_size INTEGER NOT NULL,
                    local_mtime INTEGER NOT NULL,
                    local_blake3 TEXT NOT NULL,
                    remote_size INTEGER NOT NULL,
                    remote_mtime INTEGER NOT NULL,
                    cloud_state INTEGER NOT NULL DEFAULT 1,
                    PRIMARY KEY (task_id, rel_path),
                    FOREIGN KEY (task_id) REFERENCES tasks(id) ON DELETE CASCADE
                )
                "#,
                r#"
                CREATE TABLE IF NOT EXISTS sync_logs (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    task_id INTEGER NOT NULL,
                    task_name TEXT NOT NULL,
                    is_dir INTEGER NOT NULL,
                    name TEXT NOT NULL,
                    path TEXT NOT NULL,
                    sync_folder TEXT NOT NULL,
                    action_code INTEGER NOT NULL,
                    status INTEGER NOT NULL,
                    file_size INTEGER NOT NULL,
                    failed_code INTEGER NOT NULL,
                    failed_text TEXT,
                    created_at INTEGER NOT NULL
                )
                "#,
                r#"
                CREATE INDEX IF NOT EXISTS idx_sync_logs_created
                ON sync_logs (created_at DESC, id DESC)
                "#,
                r#"
                CREATE INDEX IF NOT EXISTS idx_sync_logs_task_created
                ON sync_logs (task_id, created_at DESC, id DESC)
                "#,
                r#"
                CREATE INDEX IF NOT EXISTS idx_sync_logs_status_created
                ON sync_logs (status, created_at DESC, id DESC)
                "#,
            ];

            for stmt in statements {
                sqlx::query(stmt)
                    .execute(&self.pool)
                    .await
                    .map_err(|e| DomainError::Storage(format!("初始化 SQLite 表结构失败: {e}")))?;
            }

            // Backwards-compatible migration for databases created before `cloud_state` existed
            let cols = sqlx::query("PRAGMA table_info(task_sync_snapshots)")
                .fetch_all(&self.pool)
                .await
                .map_err(sqlx_err)?;
            let has_cloud_state = cols
                .iter()
                .any(|c| c.try_get::<String, _>("name").is_ok_and(|n| n == "cloud_state"));
            if !has_cloud_state {
                sqlx::query(
                    "ALTER TABLE task_sync_snapshots ADD COLUMN cloud_state INTEGER NOT NULL DEFAULT 1",
                )
                .execute(&self.pool)
                .await
                .map_err(sqlx_err)?;
            }
            Ok(())
        })
    }

    fn is_db_empty(&self) -> Result<bool, DomainError> {
        self.run_async(async {
            let acc_count: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM accounts")
                .fetch_one(&self.pool)
                .await
                .map_err(|e| DomainError::Storage(e.to_string()))?;
            let task_count: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM tasks")
                .fetch_one(&self.pool)
                .await
                .map_err(|e| DomainError::Storage(e.to_string()))?;
            let log_count: i64 = sqlx::query_scalar("SELECT COUNT(1) FROM sync_logs")
                .fetch_one(&self.pool)
                .await
                .map_err(|e| DomainError::Storage(e.to_string()))?;
            Ok(acc_count == 0 && task_count == 0 && log_count == 0)
        })
    }

    /// Migrates existing legacy `milu_deer_state.json` into SQLite + envelope-encrypted
    /// credentials + standalone `settings.toml`, then removes the plaintext legacy file
    /// after saving a credential-redacted `.migrated` backup.
    fn migrate_legacy_json_if_needed(&self, legacy_path: &Path) -> Result<(), DomainError> {
        if !legacy_path.is_file() {
            return Ok(());
        }
        if !self.is_db_empty()? || self.settings_store.exists_on_disk() {
            return Ok(());
        }

        tracing::info!(
            legacy = %legacy_path.display(),
            "Detected legacy milu_deer_state.json; starting migration to SQLite + TOML + envelope vault"
        );

        let legacy = JsonSyncRepository::open_at(legacy_path.to_path_buf());
        let accounts = legacy.list_accounts()?;
        let tasks = legacy.list_tasks()?;
        let logs = legacy.query_logs(&LogQueryFilter {
            task_id: None,
            status: None,
            search_query: None,
            since_ms: None,
            limit: 1_000_000,
        })?;
        let settings = legacy.get_settings()?;

        for acc in accounts {
            self.save_account(acc)?;
        }
        for task in tasks {
            self.save_task(task)?;
        }
        // `query_logs` returns newest first; re-insert in ascending ID order.
        let mut sorted_logs = logs;
        sorted_logs.sort_by_key(|l| l.id);
        for log in sorted_logs {
            self.append_log(log)?;
        }
        self.settings_store.save(settings)?;

        // Write a credential-redacted backup so plaintext tokens do not remain on disk.
        let backup_path = legacy_path.with_extension("json.migrated");
        if let Ok(raw) = fs::read_to_string(legacy_path) {
            if let Ok(mut json_val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(arr) = json_val.get_mut("accounts").and_then(|v| v.as_array_mut()) {
                    for item in arr {
                        if let Some(obj) = item.as_object_mut() {
                            for field in ["token", "long_token", "secret", "back_id"] {
                                if obj.contains_key(field) {
                                    obj.insert(
                                        field.to_owned(),
                                        serde_json::Value::String(
                                            "[REDACTED_MIGRATED_TO_ENVELOPE]".to_owned(),
                                        ),
                                    );
                                }
                            }
                        }
                    }
                }
                if let Ok(redacted) = serde_json::to_string_pretty(&json_val) {
                    let _ = fs::write(&backup_path, redacted);
                }
            }
        }
        if let Err(err) = fs::remove_file(legacy_path) {
            tracing::warn!(
                path = %legacy_path.display(),
                error = %err,
                "Migration succeeded but failed to remove legacy plaintext JSON file"
            );
        } else {
            tracing::info!(
                backup = %backup_path.display(),
                "Completed legacy state migration and removed plaintext legacy JSON"
            );
        }

        Ok(())
    }

    fn row_to_account(&self, row: &sqlx::sqlite::SqliteRow) -> Result<NasAccount, DomainError> {
        let id = row.try_get::<i64, _>("id").map_err(sqlx_err)? as u64;
        let credentials_enc: String = row.try_get("credentials_enc").map_err(sqlx_err)?;
        let creds = self
            .cipher
            .decrypt_credentials(&account_aad(id), &credentials_enc)?;

        let conn_type_raw: String = row.try_get("conn_type").map_err(sqlx_err)?;
        Ok(NasAccount {
            id,
            nas_id: row.try_get("nas_id").map_err(sqlx_err)?,
            uid: row.try_get::<i64, _>("uid").map_err(sqlx_err)? as u64,
            nas_name: row.try_get("nas_name").map_err(sqlx_err)?,
            address: row.try_get("address").map_err(sqlx_err)?,
            host: row.try_get("host").map_err(sqlx_err)?,
            port: row.try_get::<i64, _>("port").map_err(sqlx_err)? as u16,
            use_https: row.try_get::<i64, _>("use_https").map_err(sqlx_err)? != 0,
            username: row.try_get("username").map_err(sqlx_err)?,
            conn_type: ConnectionType::from_str_lossy(&conn_type_raw),
            token: creds.token,
            long_token: creds.long_token,
            secret: creds.secret,
            back_id: creds.back_id,
            fn_id: row.try_get("fn_id").map_err(sqlx_err)?,
            fnos_version: row.try_get("fnos_version").map_err(sqlx_err)?,
            os_edition: row.try_get("os_edition").map_err(sqlx_err)?,
            sync_app_installed: row.try_get::<i64, _>("sync_app_installed").map_err(sqlx_err)? != 0,
            connected: row.try_get::<i64, _>("connected").map_err(sqlx_err)? != 0,
            created_at: row.try_get("created_at").map_err(sqlx_err)?,
            updated_at: row.try_get("updated_at").map_err(sqlx_err)?,
        })
    }

    fn row_to_task(
        row: &sqlx::sqlite::SqliteRow,
        snapshot: Vec<SyncedEntryState>,
    ) -> Result<SyncTask, DomainError> {
        let mode_str: String = row.try_get("mode").map_err(sqlx_err)?;
        let filter_json: String = row.try_get("filter_rule_json").map_err(sqlx_err)?;
        let selective_json: String = row.try_get("selective_paths_json").map_err(sqlx_err)?;

        let filter_rule: FilterRule = serde_json::from_str::<StoredFilterRule>(&filter_json)
            .map(FilterRule::from)
            .unwrap_or_default();
        let selective_paths: Vec<String> =
            serde_json::from_str(&selective_json).unwrap_or_default();

        Ok(SyncTask {
            id: row.try_get::<i64, _>("id").map_err(sqlx_err)? as u64,
            nas_acc_id: row.try_get::<i64, _>("nas_acc_id").map_err(sqlx_err)? as u64,
            name: row.try_get("name").map_err(sqlx_err)?,
            address: row.try_get("address").map_err(sqlx_err)?,
            conn_type: row.try_get("conn_type").map_err(sqlx_err)?,
            mode: SyncMode::from_str(&mode_str).unwrap_or(SyncMode::TwoWay),
            nas_path: row.try_get("nas_path").map_err(sqlx_err)?,
            pc_path: row.try_get("pc_path").map_err(sqlx_err)?,
            status: TaskStatus::from_code(row.try_get::<i64, _>("status").map_err(sqlx_err)? as u8),
            open_cloud: row.try_get::<i64, _>("open_cloud").map_err(sqlx_err)? != 0,
            open_mirror: row.try_get::<i64, _>("open_mirror").map_err(sqlx_err)? != 0,
            filter_rule,
            selective_paths,
            sync_snapshot: snapshot,
            total_items: row.try_get::<i64, _>("total_items").map_err(sqlx_err)? as u64,
            synced_items: row.try_get::<i64, _>("synced_items").map_err(sqlx_err)? as u64,
            error_items: row.try_get::<i64, _>("error_items").map_err(sqlx_err)? as u64,
            upload_speed_bps: row.try_get::<i64, _>("upload_speed_bps").map_err(sqlx_err)? as u64,
            download_speed_bps: row.try_get::<i64, _>("download_speed_bps").map_err(sqlx_err)? as u64,
            last_sync_at: row.try_get("last_sync_at").map_err(sqlx_err)?,
            last_error: row.try_get("last_error").map_err(sqlx_err)?,
            created_at: row.try_get("created_at").map_err(sqlx_err)?,
            updated_at: row.try_get("updated_at").map_err(sqlx_err)?,
        })
    }

    fn row_to_log(row: &sqlx::sqlite::SqliteRow) -> Result<SyncLogEntry, DomainError> {
        Ok(SyncLogEntry {
            id: row.try_get::<i64, _>("id").map_err(sqlx_err)? as u64,
            task_id: row.try_get::<i64, _>("task_id").map_err(sqlx_err)? as u64,
            task_name: row.try_get("task_name").map_err(sqlx_err)?,
            is_dir: row.try_get::<i64, _>("is_dir").map_err(sqlx_err)? != 0,
            name: row.try_get("name").map_err(sqlx_err)?,
            path: row.try_get("path").map_err(sqlx_err)?,
            sync_folder: row.try_get("sync_folder").map_err(sqlx_err)?,
            action_code: SyncActionCode::from_code(
                row.try_get::<i64, _>("action_code").map_err(sqlx_err)? as u8,
            ),
            status: LogStatus::from_code(row.try_get::<i64, _>("status").map_err(sqlx_err)? as u8),
            file_size: row.try_get::<i64, _>("file_size").map_err(sqlx_err)? as u64,
            failed_code: row.try_get::<i64, _>("failed_code").map_err(sqlx_err)? as i32,
            failed_text: row.try_get("failed_text").map_err(sqlx_err)?,
            created_at: row.try_get("created_at").map_err(sqlx_err)?,
        })
    }
}

fn sqlx_err(e: sqlx::Error) -> DomainError {
    DomainError::Storage(format!("SQLite 错误: {e}"))
}

impl SyncRepository for SqliteSyncRepository {
    fn list_accounts(&self) -> Result<Vec<NasAccount>, DomainError> {
        self.run_async(async {
            let rows = sqlx::query("SELECT * FROM accounts ORDER BY id ASC")
                .fetch_all(&self.pool)
                .await
                .map_err(sqlx_err)?;
            rows.iter().map(|r| self.row_to_account(r)).collect()
        })
    }

    fn get_account(&self, id: u64) -> Result<Option<NasAccount>, DomainError> {
        self.run_async(async {
            let row = sqlx::query("SELECT * FROM accounts WHERE id = ?")
                .bind(id as i64)
                .fetch_optional(&self.pool)
                .await
                .map_err(sqlx_err)?;
            match row {
                Some(ref r) => Ok(Some(self.row_to_account(r)?)),
                None => Ok(None),
            }
        })
    }

    fn save_account(&self, mut account: NasAccount) -> Result<NasAccount, DomainError> {
        let creds = AccountCredentials {
            token: account.token.clone(),
            long_token: account.long_token.clone(),
            secret: account.secret.clone(),
            back_id: account.back_id.clone(),
        };

        self.run_async(async {
            let mut tx = self.pool.begin().await.map_err(sqlx_err)?;

            if account.id == 0 {
                let res = sqlx::query(
                    r#"
                    INSERT INTO accounts (
                        nas_id, uid, nas_name, address, host, port, use_https, username,
                        conn_type, credentials_enc, fn_id, fnos_version, os_edition,
                        sync_app_installed, connected, created_at, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, '', ?, ?, ?, ?, ?, ?, ?)
                    "#,
                )
                .bind(&account.nas_id)
                .bind(account.uid as i64)
                .bind(&account.nas_name)
                .bind(&account.address)
                .bind(&account.host)
                .bind(account.port as i64)
                .bind(i64::from(account.use_https))
                .bind(&account.username)
                .bind(account.conn_type.as_str())
                .bind(&account.fn_id)
                .bind(&account.fnos_version)
                .bind(&account.os_edition)
                .bind(i64::from(account.sync_app_installed))
                .bind(i64::from(account.connected))
                .bind(account.created_at)
                .bind(account.updated_at)
                .execute(&mut *tx)
                .await
                .map_err(sqlx_err)?;

                account.id = res.last_insert_rowid() as u64;
                let enc = self
                    .cipher
                    .encrypt_credentials(&account_aad(account.id), &creds)?;
                sqlx::query("UPDATE accounts SET credentials_enc = ? WHERE id = ?")
                    .bind(&enc)
                    .bind(account.id as i64)
                    .execute(&mut *tx)
                    .await
                    .map_err(sqlx_err)?;
            } else {
                let enc = self
                    .cipher
                    .encrypt_credentials(&account_aad(account.id), &creds)?;
                sqlx::query(
                    r#"
                    INSERT INTO accounts (
                        id, nas_id, uid, nas_name, address, host, port, use_https, username,
                        conn_type, credentials_enc, fn_id, fnos_version, os_edition,
                        sync_app_installed, connected, created_at, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                    ON CONFLICT(id) DO UPDATE SET
                        nas_id = excluded.nas_id,
                        uid = excluded.uid,
                        nas_name = excluded.nas_name,
                        address = excluded.address,
                        host = excluded.host,
                        port = excluded.port,
                        use_https = excluded.use_https,
                        username = excluded.username,
                        conn_type = excluded.conn_type,
                        credentials_enc = excluded.credentials_enc,
                        fn_id = excluded.fn_id,
                        fnos_version = excluded.fnos_version,
                        os_edition = excluded.os_edition,
                        sync_app_installed = excluded.sync_app_installed,
                        connected = excluded.connected,
                        created_at = excluded.created_at,
                        updated_at = excluded.updated_at
                    "#,
                )
                .bind(account.id as i64)
                .bind(&account.nas_id)
                .bind(account.uid as i64)
                .bind(&account.nas_name)
                .bind(&account.address)
                .bind(&account.host)
                .bind(account.port as i64)
                .bind(i64::from(account.use_https))
                .bind(&account.username)
                .bind(account.conn_type.as_str())
                .bind(&enc)
                .bind(&account.fn_id)
                .bind(&account.fnos_version)
                .bind(&account.os_edition)
                .bind(i64::from(account.sync_app_installed))
                .bind(i64::from(account.connected))
                .bind(account.created_at)
                .bind(account.updated_at)
                .execute(&mut *tx)
                .await
                .map_err(sqlx_err)?;
            }

            tx.commit().await.map_err(sqlx_err)?;
            tracing::debug!(account_id = account.id, nas_id = %account.nas_id, "Saved encrypted account");
            Ok(account)
        })
    }

    fn delete_account(&self, id: u64) -> Result<(), DomainError> {
        self.run_async(async {
            sqlx::query("DELETE FROM accounts WHERE id = ?")
                .bind(id as i64)
                .execute(&self.pool)
                .await
                .map_err(sqlx_err)?;
            tracing::info!(account_id = id, "Deleted NAS account");
            Ok(())
        })
    }

    fn list_tasks(&self) -> Result<Vec<SyncTask>, DomainError> {
        self.run_async(async {
            let task_rows = sqlx::query("SELECT * FROM tasks ORDER BY id ASC")
                .fetch_all(&self.pool)
                .await
                .map_err(sqlx_err)?;

            let snap_rows = sqlx::query(
                "SELECT * FROM task_sync_snapshots ORDER BY task_id ASC, rel_path ASC",
            )
            .fetch_all(&self.pool)
            .await
            .map_err(sqlx_err)?;

            let mut snap_map: HashMap<u64, Vec<SyncedEntryState>> = HashMap::new();
            for row in snap_rows {
                let tid = row.try_get::<i64, _>("task_id").map_err(sqlx_err)? as u64;
                snap_map.entry(tid).or_default().push(SyncedEntryState {
                    rel_path: row.try_get("rel_path").map_err(sqlx_err)?,
                    is_dir: row.try_get::<i64, _>("is_dir").map_err(sqlx_err)? != 0,
                    local_size: row.try_get::<i64, _>("local_size").map_err(sqlx_err)? as u64,
                    local_mtime: row.try_get("local_mtime").map_err(sqlx_err)?,
                    local_blake3: row.try_get("local_blake3").map_err(sqlx_err)?,
                    remote_size: row.try_get::<i64, _>("remote_size").map_err(sqlx_err)? as u64,
                    remote_mtime: row.try_get("remote_mtime").map_err(sqlx_err)?,
                    cloud_state: CloudState::from_code(
                        row.try_get::<i64, _>("cloud_state").unwrap_or(1) as u8,
                    ),
                });
            }

            let mut tasks = Vec::with_capacity(task_rows.len());
            for row in &task_rows {
                let id = row.try_get::<i64, _>("id").map_err(sqlx_err)? as u64;
                let snapshot = snap_map.remove(&id).unwrap_or_default();
                tasks.push(Self::row_to_task(row, snapshot)?);
            }
            Ok(tasks)
        })
    }

    fn get_task(&self, id: u64) -> Result<Option<SyncTask>, DomainError> {
        self.run_async(async {
            let row = sqlx::query("SELECT * FROM tasks WHERE id = ?")
                .bind(id as i64)
                .fetch_optional(&self.pool)
                .await
                .map_err(sqlx_err)?;
            let Some(row) = row else {
                return Ok(None);
            };

            let snap_rows = sqlx::query(
                "SELECT * FROM task_sync_snapshots WHERE task_id = ? ORDER BY rel_path ASC",
            )
            .bind(id as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(sqlx_err)?;

            let mut snapshot = Vec::with_capacity(snap_rows.len());
            for s in snap_rows {
                snapshot.push(SyncedEntryState {
                    rel_path: s.try_get("rel_path").map_err(sqlx_err)?,
                    is_dir: s.try_get::<i64, _>("is_dir").map_err(sqlx_err)? != 0,
                    local_size: s.try_get::<i64, _>("local_size").map_err(sqlx_err)? as u64,
                    local_mtime: s.try_get("local_mtime").map_err(sqlx_err)?,
                    local_blake3: s.try_get("local_blake3").map_err(sqlx_err)?,
                    remote_size: s.try_get::<i64, _>("remote_size").map_err(sqlx_err)? as u64,
                    remote_mtime: s.try_get("remote_mtime").map_err(sqlx_err)?,
                    cloud_state: CloudState::from_code(
                        s.try_get::<i64, _>("cloud_state").unwrap_or(1) as u8,
                    ),
                });
            }

            Ok(Some(Self::row_to_task(&row, snapshot)?))
        })
    }

    fn save_task(&self, mut task: SyncTask) -> Result<SyncTask, DomainError> {
        let filter_json = serde_json::to_string(&StoredFilterRule::from(&task.filter_rule))
            .map_err(|e| DomainError::Storage(format!("序列化过滤规则失败: {e}")))?;
        let selective_json = serde_json::to_string(&task.selective_paths)
            .map_err(|e| DomainError::Storage(format!("序列化选择性路径失败: {e}")))?;

        self.run_async(async {
            let mut tx = self.pool.begin().await.map_err(sqlx_err)?;

            if task.id == 0 {
                let res = sqlx::query(
                    r#"
                    INSERT INTO tasks (
                        nas_acc_id, name, address, conn_type, mode, nas_path, pc_path, status,
                        open_cloud, open_mirror, filter_rule_json, selective_paths_json,
                        total_items, synced_items, error_items, upload_speed_bps,
                        download_speed_bps, last_sync_at, last_error, created_at, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                    "#,
                )
                .bind(task.nas_acc_id as i64)
                .bind(&task.name)
                .bind(&task.address)
                .bind(&task.conn_type)
                .bind(task.mode.as_str())
                .bind(&task.nas_path)
                .bind(&task.pc_path)
                .bind(task.status.code() as i64)
                .bind(i64::from(task.open_cloud))
                .bind(i64::from(task.open_mirror))
                .bind(&filter_json)
                .bind(&selective_json)
                .bind(task.total_items as i64)
                .bind(task.synced_items as i64)
                .bind(task.error_items as i64)
                .bind(task.upload_speed_bps as i64)
                .bind(task.download_speed_bps as i64)
                .bind(task.last_sync_at)
                .bind(&task.last_error)
                .bind(task.created_at)
                .bind(task.updated_at)
                .execute(&mut *tx)
                .await
                .map_err(sqlx_err)?;
                task.id = res.last_insert_rowid() as u64;
            } else {
                sqlx::query(
                    r#"
                    INSERT INTO tasks (
                        id, nas_acc_id, name, address, conn_type, mode, nas_path, pc_path, status,
                        open_cloud, open_mirror, filter_rule_json, selective_paths_json,
                        total_items, synced_items, error_items, upload_speed_bps,
                        download_speed_bps, last_sync_at, last_error, created_at, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                    ON CONFLICT(id) DO UPDATE SET
                        nas_acc_id = excluded.nas_acc_id,
                        name = excluded.name,
                        address = excluded.address,
                        conn_type = excluded.conn_type,
                        mode = excluded.mode,
                        nas_path = excluded.nas_path,
                        pc_path = excluded.pc_path,
                        status = excluded.status,
                        open_cloud = excluded.open_cloud,
                        open_mirror = excluded.open_mirror,
                        filter_rule_json = excluded.filter_rule_json,
                        selective_paths_json = excluded.selective_paths_json,
                        total_items = excluded.total_items,
                        synced_items = excluded.synced_items,
                        error_items = excluded.error_items,
                        upload_speed_bps = excluded.upload_speed_bps,
                        download_speed_bps = excluded.download_speed_bps,
                        last_sync_at = excluded.last_sync_at,
                        last_error = excluded.last_error,
                        created_at = excluded.created_at,
                        updated_at = excluded.updated_at
                    "#,
                )
                .bind(task.id as i64)
                .bind(task.nas_acc_id as i64)
                .bind(&task.name)
                .bind(&task.address)
                .bind(&task.conn_type)
                .bind(task.mode.as_str())
                .bind(&task.nas_path)
                .bind(&task.pc_path)
                .bind(task.status.code() as i64)
                .bind(i64::from(task.open_cloud))
                .bind(i64::from(task.open_mirror))
                .bind(&filter_json)
                .bind(&selective_json)
                .bind(task.total_items as i64)
                .bind(task.synced_items as i64)
                .bind(task.error_items as i64)
                .bind(task.upload_speed_bps as i64)
                .bind(task.download_speed_bps as i64)
                .bind(task.last_sync_at)
                .bind(&task.last_error)
                .bind(task.created_at)
                .bind(task.updated_at)
                .execute(&mut *tx)
                .await
                .map_err(sqlx_err)?;
            }

            sqlx::query("DELETE FROM task_sync_snapshots WHERE task_id = ?")
                .bind(task.id as i64)
                .execute(&mut *tx)
                .await
                .map_err(sqlx_err)?;

            for entry in &task.sync_snapshot {
                sqlx::query(
                    r#"
                    INSERT OR REPLACE INTO task_sync_snapshots (
                        task_id, rel_path, is_dir, local_size, local_mtime,
                        local_blake3, remote_size, remote_mtime, cloud_state
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
                    "#,
                )
                .bind(task.id as i64)
                .bind(&entry.rel_path)
                .bind(i64::from(entry.is_dir))
                .bind(entry.local_size as i64)
                .bind(entry.local_mtime)
                .bind(&entry.local_blake3)
                .bind(entry.remote_size as i64)
                .bind(entry.remote_mtime)
                .bind(entry.cloud_state.code() as i64)
                .execute(&mut *tx)
                .await
                .map_err(sqlx_err)?;
            }

            tx.commit().await.map_err(sqlx_err)?;
            Ok(task)
        })
    }

    fn delete_task(&self, id: u64) -> Result<(), DomainError> {
        self.run_async(async {
            let mut tx = self.pool.begin().await.map_err(sqlx_err)?;
            sqlx::query("DELETE FROM sync_logs WHERE task_id = ?")
                .bind(id as i64)
                .execute(&mut *tx)
                .await
                .map_err(sqlx_err)?;
            sqlx::query("DELETE FROM task_sync_snapshots WHERE task_id = ?")
                .bind(id as i64)
                .execute(&mut *tx)
                .await
                .map_err(sqlx_err)?;
            sqlx::query("DELETE FROM tasks WHERE id = ?")
                .bind(id as i64)
                .execute(&mut *tx)
                .await
                .map_err(sqlx_err)?;
            tx.commit().await.map_err(sqlx_err)?;
            tracing::info!(task_id = id, "Deleted sync task and associated snapshots/logs");
            Ok(())
        })
    }

    fn append_log(&self, mut entry: SyncLogEntry) -> Result<SyncLogEntry, DomainError> {
        self.run_async(async {
            if entry.id == 0 {
                let res = sqlx::query(
                    r#"
                    INSERT INTO sync_logs (
                        task_id, task_name, is_dir, name, path, sync_folder,
                        action_code, status, file_size, failed_code, failed_text, created_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                    "#,
                )
                .bind(entry.task_id as i64)
                .bind(&entry.task_name)
                .bind(i64::from(entry.is_dir))
                .bind(&entry.name)
                .bind(&entry.path)
                .bind(&entry.sync_folder)
                .bind(entry.action_code.code() as i64)
                .bind(entry.status.code() as i64)
                .bind(entry.file_size as i64)
                .bind(entry.failed_code as i64)
                .bind(&entry.failed_text)
                .bind(entry.created_at)
                .execute(&self.pool)
                .await
                .map_err(sqlx_err)?;
                entry.id = res.last_insert_rowid() as u64;
            } else {
                sqlx::query(
                    r#"
                    INSERT INTO sync_logs (
                        id, task_id, task_name, is_dir, name, path, sync_folder,
                        action_code, status, file_size, failed_code, failed_text, created_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                    ON CONFLICT(id) DO UPDATE SET
                        task_id = excluded.task_id,
                        task_name = excluded.task_name,
                        is_dir = excluded.is_dir,
                        name = excluded.name,
                        path = excluded.path,
                        sync_folder = excluded.sync_folder,
                        action_code = excluded.action_code,
                        status = excluded.status,
                        file_size = excluded.file_size,
                        failed_code = excluded.failed_code,
                        failed_text = excluded.failed_text,
                        created_at = excluded.created_at
                    "#,
                )
                .bind(entry.id as i64)
                .bind(entry.task_id as i64)
                .bind(&entry.task_name)
                .bind(i64::from(entry.is_dir))
                .bind(&entry.name)
                .bind(&entry.path)
                .bind(&entry.sync_folder)
                .bind(entry.action_code.code() as i64)
                .bind(entry.status.code() as i64)
                .bind(entry.file_size as i64)
                .bind(entry.failed_code as i64)
                .bind(&entry.failed_text)
                .bind(entry.created_at)
                .execute(&self.pool)
                .await
                .map_err(sqlx_err)?;
            }
            Ok(entry)
        })
    }

    fn query_logs(&self, filter: &LogQueryFilter) -> Result<Vec<SyncLogEntry>, DomainError> {
        let search_pattern = filter
            .search_query
            .as_ref()
            .map(|q| q.trim().to_ascii_lowercase())
            .filter(|q| !q.is_empty())
            .map(|q| format!("%{}%", escape_like_pattern(&q)));
        let limit = if filter.limit == 0 { 200 } else { filter.limit } as i64;

        self.run_async(async {
            let mut qb: QueryBuilder<'_, Sqlite> =
                QueryBuilder::new("SELECT * FROM sync_logs WHERE 1=1");

            if let Some(tid) = filter.task_id {
                qb.push(" AND task_id = ").push_bind(tid as i64);
            }
            if let Some(st) = filter.status {
                qb.push(" AND status = ").push_bind(st.code() as i64);
            }
            if let Some(since) = filter.since_ms {
                qb.push(" AND created_at >= ").push_bind(since);
            }
            if let Some(ref pat) = search_pattern {
                qb.push(" AND (LOWER(name) LIKE ")
                    .push_bind(pat.as_str())
                    .push(" ESCAPE '\\' OR LOWER(path) LIKE ")
                    .push_bind(pat.as_str())
                    .push(" ESCAPE '\\')");
            }
            qb.push(" ORDER BY created_at DESC, id DESC LIMIT ")
                .push_bind(limit);

            let rows = qb.build().fetch_all(&self.pool).await.map_err(sqlx_err)?;
            rows.iter().map(Self::row_to_log).collect()
        })
    }

    fn clear_logs(&self) -> Result<(), DomainError> {
        self.run_async(async {
            sqlx::query("DELETE FROM sync_logs")
                .execute(&self.pool)
                .await
                .map_err(sqlx_err)?;
            tracing::info!("Cleared all sync history logs");
            Ok(())
        })
    }

    fn prune_logs(
        &self,
        max_age_days: u32,
        max_count: u64,
        now_ms: i64,
    ) -> Result<u64, DomainError> {
        let cutoff = now_ms - (max_age_days as i64) * 86_400_000;
        let max_keep = max_count.min(i64::MAX as u64) as i64;

        self.run_async(async {
            let mut tx = self.pool.begin().await.map_err(sqlx_err)?;

            let r1 = if max_age_days > 0 {
                sqlx::query("DELETE FROM sync_logs WHERE created_at < ?")
                    .bind(cutoff)
                    .execute(&mut *tx)
                    .await
                    .map_err(sqlx_err)?
                    .rows_affected()
            } else {
                0
            };

            let r2 = if max_count > 0 {
                sqlx::query(
                    r#"
                DELETE FROM sync_logs
                WHERE id NOT IN (
                    SELECT id FROM sync_logs
                    ORDER BY created_at DESC, id DESC
                    LIMIT ?
                )
                "#,
                )
                .bind(max_keep)
                .execute(&mut *tx)
                .await
                .map_err(sqlx_err)?
                .rows_affected()
            } else {
                0
            };

            tx.commit().await.map_err(sqlx_err)?;
            let total = r1 + r2;
            if total > 0 {
                tracing::debug!(removed = total, "Pruned expired/excess sync history logs");
            }
            Ok(total)
        })
    }

    fn get_settings(&self) -> Result<AppSettings, DomainError> {
        self.settings_store.get()
    }

    fn save_settings(&self, settings: AppSettings) -> Result<AppSettings, DomainError> {
        self.settings_store.save(settings)
    }
}
