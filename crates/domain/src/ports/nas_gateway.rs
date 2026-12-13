use crate::entities::{
    AddressSpec, DiscoveredDevice, NasAccount, NasServerProbe, RemoteDirEntry, RemoteSyncEntry,
    StoragePoolInfo,
};
use crate::errors::DomainError;

/// Authenticated session result returned by `NasGateway::login`.
#[derive(Debug, Clone)]
pub struct NasLoginSession {
    pub nas_id: String,
    pub uid: u64,
    pub nas_name: String,
    pub token: String,
    pub long_token: String,
    pub secret: String,
    pub back_id: String,
    pub fn_id: Option<String>,
    pub fnos_version: String,
    pub os_edition: String,
    pub sync_app_installed: bool,
    pub storage_pools: Vec<StoragePoolInfo>,
}

/// Refreshed short-lived session token obtained via `user.tokenLogin` using `long_token`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshedNasToken {
    pub token: String,
    pub long_token: Option<String>,
    pub back_id: String,
}

/// Active ECDH-authenticated file transfer session against the 飞牛同步 server (`/sync/*`).
pub trait SyncTransferSession: Send {
    /// Recursively lists the remote NAS sync tree via `POST /sync/travel`.
    fn travel_tree(&mut self, remote_root: &str) -> Result<Vec<RemoteSyncEntry>, DomainError>;

    /// Creates a remote directory via `POST /sync/gendir`.
    fn create_dir(&mut self, remote_full_path: &str, mtime: i64) -> Result<(), DomainError>;

    /// Uploads a local file to `remote_full_path` via `POST /sync/upload` + `POST /sync/genapply`.
    /// Returns `(remote_mtime, bytes_uploaded)`.
    fn upload_file(
        &mut self,
        local_full_path: &str,
        remote_full_path: &str,
        mtime: i64,
        max_bytes_per_sec: Option<u64>,
    ) -> Result<(i64, u64), DomainError>;

    /// Downloads `remote_full_path` via `POST /sync/gendiff`, staging atomically in
    /// `<local_root>/.fnsync_temp_dir` before renaming to `local_full_path`.
    /// Returns `(remote_mtime, bytes_downloaded)`.
    fn download_file(
        &mut self,
        remote_full_path: &str,
        local_root_path: &str,
        local_full_path: &str,
        max_bytes_per_sec: Option<u64>,
    ) -> Result<(i64, u64), DomainError>;

    /// Deletes a remote file or directory via `POST /sync/delete`.
    fn delete_path(&mut self, remote_full_path: &str) -> Result<(), DomainError>;
}

/// Port abstracting all network communication with fnOS and 飞牛同步 servers.
pub trait NasGateway: Send + Sync {
    /// Probes `/trimfn`, `/fn-sync/`, and `/sync/comm` (`query_nas_os_edition`).
    fn probe_server(&self, spec: &AddressSpec) -> Result<NasServerProbe, DomainError>;

    /// Authenticates via fnOS WebSocket RPC (`util.crypto.getRSAPub` -> RSA+AES `user.login`)
    /// and collects host info, machineId, trimVersion, FN Connect status, and storage pools.
    fn login(
        &self,
        spec: &AddressSpec,
        username: &str,
        password: &str,
    ) -> Result<NasLoginSession, DomainError>;

    /// Exchanges a persisted `long_token` (+ HMAC `secret`) for a fresh short-lived `token`
    /// via `user.tokenLogin` without prompting the user for a password again.
    fn refresh_token(&self, account: &NasAccount) -> Result<RefreshedNasToken, DomainError>;

    /// Scans the local LAN subnet for fnOS servers exposing port 5666 + `/trimfn`.
    fn discover_lan_devices(&self) -> Result<Vec<DiscoveredDevice>, DomainError>;

    /// Lists root or nested remote directories (`file.lsDir`, `file.ls`, or `file.team.lsDir`).
    fn list_remote_entries(
        &self,
        account: &NasAccount,
        path: Option<&str>,
        is_team: bool,
    ) -> Result<Vec<RemoteDirEntry>, DomainError>;

    /// Creates a remote directory via `file.mkdir`.
    fn create_remote_dir(&self, account: &NasAccount, path: &str) -> Result<(), DomainError>;

    /// Opens an ECDH X25519 + ChaCha20-Poly1305 `/sync/event/register` session for file transfer.
    fn open_sync_session(
        &self,
        account: &NasAccount,
        watch_root: &str,
    ) -> Result<Box<dyn SyncTransferSession>, DomainError>;
}
