use crate::entities::{
    AddressSpec, DiscoveredDevice, NasAccount, NasServerProbe, RemoteDirEntry, StoragePoolInfo,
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
}
