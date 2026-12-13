use milu_deer_domain::entities::{
    DiscoveredDevice, NasAccount, NasServerProbe, RemoteDirEntry, TaskStatus, parse_fnos_address,
};
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::{NasGateway, SyncRepository};
use std::time::{SystemTime, UNIX_EPOCH};

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Probes an fnOS server (`/trimfn`, `/fn-sync/`, `/sync/comm`) without authenticating.
pub struct ProbeNasServerUseCase<'a, G: NasGateway> {
    gateway: &'a G,
}

impl<'a, G: NasGateway> ProbeNasServerUseCase<'a, G> {
    pub fn new(gateway: &'a G) -> Self {
        Self { gateway }
    }

    pub fn execute(&self, address: &str, prefer_https: bool) -> Result<NasServerProbe, DomainError> {
        let spec = parse_fnos_address(address, prefer_https)?;
        self.gateway.probe_server(&spec)
    }
}

/// Connects and authenticates against a fnOS NAS, updating or saving the `NasAccount`.
pub struct ConnectNasUseCase<'a, G: NasGateway, R: SyncRepository> {
    gateway: &'a G,
    repo: &'a R,
}

impl<'a, G: NasGateway, R: SyncRepository> ConnectNasUseCase<'a, G, R> {
    pub fn new(gateway: &'a G, repo: &'a R) -> Self {
        Self { gateway, repo }
    }

    pub fn execute(
        &self,
        address: &str,
        username: &str,
        password: &str,
        prefer_https: bool,
    ) -> Result<NasAccount, DomainError> {
        let clean_user = username.trim();
        if clean_user.is_empty() {
            return Err(DomainError::Validation("请输入账号".into()));
        }
        if password.is_empty() {
            return Err(DomainError::Validation("请输入密码".into()));
        }

        let spec = parse_fnos_address(address, prefer_https)?;
        let session = self.gateway.login(&spec, clean_user, password)?;

        let existing = self.repo.list_accounts()?;
        let matched = existing
            .into_iter()
            .find(|acc| !acc.nas_id.is_empty() && acc.nas_id == session.nas_id);

        if let Some(prev) = &matched {
            if prev.username != clean_user && prev.connected {
                return Err(DomainError::Conflict(
                    "当前NAS已登录，不允许登录其它账号".into(),
                ));
            }
        }

        let ts = now_ms();
        let account = NasAccount {
            id: matched.as_ref().map(|a| a.id).unwrap_or(0),
            nas_id: session.nas_id,
            uid: session.uid,
            nas_name: session.nas_name,
            address: spec.raw,
            host: spec.host,
            port: spec.port,
            use_https: spec.use_https,
            username: clean_user.to_owned(),
            conn_type: spec.conn_type,
            token: session.token,
            long_token: session.long_token,
            secret: session.secret,
            back_id: session.back_id,
            fn_id: session.fn_id.or(spec.fn_id),
            fnos_version: session.fnos_version,
            os_edition: session.os_edition,
            sync_app_installed: session.sync_app_installed,
            connected: true,
            created_at: matched.as_ref().map(|a| a.created_at).unwrap_or(ts),
            updated_at: ts,
        };

        let saved = self.repo.save_account(account)?;

        // If re-authenticating an existing account, restore tasks stuck in AccountError
        // so the background worker and UI recover cleanly.
        if let Ok(tasks) = self.repo.list_tasks() {
            for mut task in tasks {
                if task.nas_acc_id == saved.id && task.status == TaskStatus::AccountError {
                    task.status = TaskStatus::Init;
                    task.last_error = None;
                    task.updated_at = ts;
                    let _ = self.repo.save_task(task);
                }
            }
        }

        Ok(saved)
    }
}

/// Deletes a saved NAS account and any tasks bound to it.
pub struct DeleteNasAccountUseCase<'a, R: SyncRepository> {
    repo: &'a R,
}

impl<'a, R: SyncRepository> DeleteNasAccountUseCase<'a, R> {
    pub fn new(repo: &'a R) -> Self {
        Self { repo }
    }

    pub fn execute(&self, account_id: u64) -> Result<(), DomainError> {
        let tasks = self.repo.list_tasks()?;
        for task in tasks {
            if task.nas_acc_id == account_id {
                self.repo.delete_task(task.id)?;
            }
        }
        self.repo.delete_account(account_id)
    }
}

/// Discovers fnOS devices on the local LAN.
pub struct DiscoverLanDevicesUseCase<'a, G: NasGateway> {
    gateway: &'a G,
}

impl<'a, G: NasGateway> DiscoverLanDevicesUseCase<'a, G> {
    pub fn new(gateway: &'a G) -> Self {
        Self { gateway }
    }

    pub fn execute(&self) -> Result<Vec<DiscoveredDevice>, DomainError> {
        self.gateway.discover_lan_devices()
    }
}

/// Refreshes an expired short-lived NAS access token using the account's persisted
/// `long_token` + HMAC `secret` (`user.tokenLogin`), persists the new token, and recovers
/// any sibling tasks stuck in `TaskStatus::AccountError`.
pub struct RefreshNasTokenUseCase<'a, G: NasGateway, R: SyncRepository> {
    gateway: &'a G,
    repo: &'a R,
}

impl<'a, G: NasGateway, R: SyncRepository> RefreshNasTokenUseCase<'a, G, R> {
    pub fn new(gateway: &'a G, repo: &'a R) -> Self {
        Self { gateway, repo }
    }

    pub fn execute(&self, account: &NasAccount) -> Result<NasAccount, DomainError> {
        if account.long_token.trim().is_empty() || account.secret.trim().is_empty() {
            return Err(DomainError::Authentication(
                "缺少长效登录凭证，请重新登录 NAS".into(),
            ));
        }

        let refreshed = self.gateway.refresh_token(account)?;
        if refreshed.token.trim().is_empty() {
            return Err(DomainError::Authentication(
                "刷新登录凭证失败：服务端未返回有效 token".into(),
            ));
        }

        let ts = now_ms();
        let mut updated = account.clone();
        updated.token = refreshed.token;
        if let Some(new_long) = refreshed.long_token.filter(|s| !s.trim().is_empty()) {
            updated.long_token = new_long;
        }
        if !refreshed.back_id.trim().is_empty() {
            updated.back_id = refreshed.back_id;
        }
        updated.connected = true;
        updated.updated_at = ts;

        let saved = self.repo.save_account(updated)?;

        if let Ok(tasks) = self.repo.list_tasks() {
            for mut task in tasks {
                if task.nas_acc_id == saved.id && task.status == TaskStatus::AccountError {
                    task.status = TaskStatus::Idle;
                    task.last_error = None;
                    task.updated_at = ts;
                    let _ = self.repo.save_task(task);
                }
            }
        }

        Ok(saved)
    }
}

/// Browses remote NAS directories (`file.lsDir`, `file.ls`, `file.team.lsDir`).
pub struct BrowseRemoteDirsUseCase<'a, G: NasGateway, R: SyncRepository> {
    gateway: &'a G,
    repo: &'a R,
}

impl<'a, G: NasGateway, R: SyncRepository> BrowseRemoteDirsUseCase<'a, G, R> {
    pub fn new(gateway: &'a G, repo: &'a R) -> Self {
        Self { gateway, repo }
    }

    pub fn execute(
        &self,
        account_id: u64,
        path: Option<&str>,
        is_team: bool,
    ) -> Result<Vec<RemoteDirEntry>, DomainError> {
        let account = self
            .repo
            .get_account(account_id)?
            .ok_or_else(|| DomainError::NotFound("NAS 账户不存在".into()))?;
        match self.gateway.list_remote_entries(&account, path, is_team) {
            Ok(entries) => Ok(entries),
            Err(DomainError::Authentication(_)) if !account.long_token.trim().is_empty() => {
                let refreshed = RefreshNasTokenUseCase::new(self.gateway, self.repo)
                    .execute(&account)?;
                self.gateway.list_remote_entries(&refreshed, path, is_team)
            }
            Err(err) => Err(err),
        }
    }
}

/// Creates a new directory on the remote NAS via `file.mkdir`.
pub struct CreateRemoteDirUseCase<'a, G: NasGateway, R: SyncRepository> {
    gateway: &'a G,
    repo: &'a R,
}

impl<'a, G: NasGateway, R: SyncRepository> CreateRemoteDirUseCase<'a, G, R> {
    pub fn new(gateway: &'a G, repo: &'a R) -> Self {
        Self { gateway, repo }
    }

    pub fn execute(&self, account_id: u64, path: &str) -> Result<(), DomainError> {
        let clean = path.trim().trim_start_matches('/');
        if clean.is_empty() {
            return Err(DomainError::Validation("请输入文件夹名称".into()));
        }
        let account = self
            .repo
            .get_account(account_id)?
            .ok_or_else(|| DomainError::NotFound("NAS 账户不存在".into()))?;
        match self.gateway.create_remote_dir(&account, clean) {
            Ok(()) => Ok(()),
            Err(DomainError::Authentication(_)) if !account.long_token.trim().is_empty() => {
                let refreshed = RefreshNasTokenUseCase::new(self.gateway, self.repo)
                    .execute(&account)?;
                self.gateway.create_remote_dir(&refreshed, clean)
            }
            Err(err) => Err(err),
        }
    }
}
