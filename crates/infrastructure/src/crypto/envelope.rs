//! Envelope encryption for NAS login credentials:
//! - A single 256-bit Master Key is stored in the OS credential vault via `keyring`
//!   (Windows Credential Manager / macOS Keychain / Linux Secret Service), with a
//!   strict-permission local key-file fallback only when no OS keyring daemon is available.
//! - Account credentials (`token`, `long_token`, `secret`, `back_id`) are encrypted
//!   locally using `AES-256-GCM` (AEAD) with a fresh 96-bit random nonce per write
//!   and domain-separated Associated Data (AAD).

use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use milu_deer_domain::errors::DomainError;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use zeroize::{Zeroize, Zeroizing};

const ENVELOPE_PREFIX: &str = "enc:v1:";
const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;

pub const KEYRING_SERVICE: &str = "io.github.dongfengweixiao.milu_deer";
pub const KEYRING_MASTER_KEY_USER: &str = "envelope_master_key_v1";

/// Sensitive session credentials protected by envelope encryption.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountCredentials {
    pub token: String,
    pub long_token: String,
    pub secret: String,
    pub back_id: String,
}

/// Port for storing/retrieving the 256-bit envelope Master Key.
pub trait MasterKeyStore: Send + Sync {
    fn load_or_create_master_key(&self) -> Result<Zeroizing<[u8; KEY_LEN]>, DomainError>;
}

fn generate_random_key() -> Result<Zeroizing<[u8; KEY_LEN]>, DomainError> {
    let rng = SystemRandom::new();
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    rng.fill(&mut *key)
        .map_err(|_| DomainError::Storage("生成主密钥随机数失败".into()))?;
    Ok(key)
}

fn decode_master_key(encoded: &str) -> Result<Zeroizing<[u8; KEY_LEN]>, DomainError> {
    let raw = Zeroizing::new(
        B64.decode(encoded.trim())
            .map_err(|e| DomainError::Storage(format!("主密钥 Base64 解码失败: {e}")))?,
    );
    if raw.len() != KEY_LEN {
        return Err(DomainError::Storage(format!(
            "主密钥长度非法: 期望 {KEY_LEN} 字节，实际 {} 字节",
            raw.len()
        )));
    }
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    key.copy_from_slice(&raw);
    Ok(key)
}

/// OS credential vault master-key store backed by `keyring`, with a safe local
/// fallback file (0600 on Unix) when the OS keyring service is unavailable.
pub struct KeyringMasterKeyStore {
    service: String,
    username: String,
    fallback_key_path: Option<PathBuf>,
}

impl KeyringMasterKeyStore {
    pub fn new(fallback_key_path: Option<PathBuf>) -> Self {
        Self {
            service: KEYRING_SERVICE.to_owned(),
            username: KEYRING_MASTER_KEY_USER.to_owned(),
            fallback_key_path,
        }
    }

    pub fn with_entry(
        service: impl Into<String>,
        username: impl Into<String>,
        fallback_key_path: Option<PathBuf>,
    ) -> Self {
        Self {
            service: service.into(),
            username: username.into(),
            fallback_key_path,
        }
    }

    fn load_or_create_fallback_file(&self) -> Result<Zeroizing<[u8; KEY_LEN]>, DomainError> {
        let Some(ref path) = self.fallback_key_path else {
            return Err(DomainError::Storage(
                "系统凭据库不可用且未配置本地回退密钥路径".into(),
            ));
        };

        if let Ok(raw) = fs::read_to_string(path) {
            return decode_master_key(&raw);
        }

        let key = generate_random_key()?;
        let encoded = Zeroizing::new(B64.encode(&*key));
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| DomainError::Storage(format!("创建密钥目录失败: {e}")))?;
        }
        write_restricted_key_file(path, &encoded)?;
        tracing::warn!(
            path = %path.display(),
            "OS keyring unavailable; stored envelope master key in restricted local fallback file"
        );
        Ok(key)
    }
}

fn write_restricted_key_file(path: &PathBuf, content: &str) -> Result<(), DomainError> {
    use std::io::Write;
    let tmp = path.with_extension("key.tmp");
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(|e| DomainError::Storage(format!("写入本地回退密钥失败: {e}")))?;
        f.write_all(content.as_bytes())
            .map_err(|e| DomainError::Storage(format!("写入本地回退密钥失败: {e}")))?;
        let _ = f.sync_all();
    }
    #[cfg(not(unix))]
    {
        let mut f = fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(&tmp)
            .map_err(|e| DomainError::Storage(format!("写入本地回退密钥失败: {e}")))?;
        f.write_all(content.as_bytes())
            .map_err(|e| DomainError::Storage(format!("写入本地回退密钥失败: {e}")))?;
        let _ = f.sync_all();
    }
    if fs::rename(&tmp, path).is_err() {
        fs::copy(&tmp, path)
            .map_err(|e| DomainError::Storage(format!("替换本地回退密钥失败: {e}")))?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

/// Returns `true` only when the active OS keyring backend persists credentials across restarts.
pub fn is_persistent_keyring_backend(
    persistence: &keyring::credential::CredentialPersistence,
) -> bool {
    matches!(
        persistence,
        keyring::credential::CredentialPersistence::UntilDelete
    )
}

impl MasterKeyStore for KeyringMasterKeyStore {
    fn load_or_create_master_key(&self) -> Result<Zeroizing<[u8; KEY_LEN]>, DomainError> {
        let persistence = keyring::default::default_credential_builder().persistence();
        if !is_persistent_keyring_backend(&persistence) {
            let kind = match persistence {
                keyring::credential::CredentialPersistence::EntryOnly => "EntryOnly",
                keyring::credential::CredentialPersistence::ProcessOnly => "ProcessOnly",
                keyring::credential::CredentialPersistence::UntilDelete => "UntilDelete",
                _ => "Unknown",
            };
            tracing::warn!(
                persistence = kind,
                "OS keyring backend is non-persistent; falling back to restricted local key file"
            );
            return self.load_or_create_fallback_file();
        }

        let entry = match keyring::Entry::new(&self.service, &self.username) {
            Ok(e) => e,
            Err(err) => {
                tracing::warn!(error = %err, "Failed to initialize OS keyring entry; falling back");
                return self.load_or_create_fallback_file();
            }
        };

        match entry.get_password() {
            Ok(secret) => {
                tracing::debug!("Loaded envelope master key from OS keyring");
                decode_master_key(&secret)
            }
            Err(keyring::Error::NoEntry) => {
                // If a fallback key already exists from a previous headless run, prefer migrating it
                // into the keyring so existing encrypted blobs stay readable.
                let key = if let Some(ref fb_path) = self.fallback_key_path {
                    if let Ok(raw) = fs::read_to_string(fb_path) {
                        decode_master_key(&raw)?
                    } else {
                        generate_random_key()?
                    }
                } else {
                    generate_random_key()?
                };

                let encoded = Zeroizing::new(B64.encode(&*key));
                match entry.set_password(&encoded) {
                    Ok(()) => {
                        tracing::info!(
                            service = %self.service,
                            "Stored new envelope master key in OS keyring"
                        );
                        if let Some(ref fb_path) = self.fallback_key_path {
                            let _ = fs::remove_file(fb_path);
                        }
                        Ok(key)
                    }
                    Err(err) => {
                        tracing::warn!(
                            error = %err,
                            "OS keyring rejected set_password; using local fallback key file"
                        );
                        if let Some(ref fb_path) = self.fallback_key_path {
                            if let Some(parent) = fb_path.parent() {
                                fs::create_dir_all(parent).map_err(|e| {
                                    DomainError::Storage(format!("创建密钥目录失败: {e}"))
                                })?;
                            }
                            write_restricted_key_file(fb_path, &encoded)?;
                            Ok(key)
                        } else {
                            Err(DomainError::Storage(format!("保存主密钥至系统凭据库失败: {err}")))
                        }
                    }
                }
            }
            Err(err) => {
                tracing::warn!(
                    error = %err,
                    "OS keyring read error; falling back to restricted local key file"
                );
                self.load_or_create_fallback_file()
            }
        }
    }
}

/// Deterministic in-memory master key store for unit & integration tests.
pub struct InMemoryMasterKeyStore {
    key: Mutex<Option<Zeroizing<[u8; KEY_LEN]>>>,
}

impl Default for InMemoryMasterKeyStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryMasterKeyStore {
    pub fn new() -> Self {
        Self {
            key: Mutex::new(None),
        }
    }

    pub fn with_fixed_key(key: [u8; KEY_LEN]) -> Self {
        Self {
            key: Mutex::new(Some(Zeroizing::new(key))),
        }
    }
}

impl MasterKeyStore for InMemoryMasterKeyStore {
    fn load_or_create_master_key(&self) -> Result<Zeroizing<[u8; KEY_LEN]>, DomainError> {
        let mut guard = self
            .key
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        if let Some(ref existing) = *guard {
            return Ok(Zeroizing::new(**existing));
        }
        let created = generate_random_key()?;
        let copy = Zeroizing::new(*created);
        *guard = Some(created);
        Ok(copy)
    }
}

/// AEAD envelope cipher (`AES-256-GCM`) caching the resolved Master Key in memory
/// (so the OS keyring is only queried once per process lifetime).
pub struct EnvelopeCipher {
    key_store: Arc<dyn MasterKeyStore>,
    cached_key: Mutex<Option<Zeroizing<[u8; KEY_LEN]>>>,
    rng: SystemRandom,
}

impl EnvelopeCipher {
    pub fn new(key_store: Arc<dyn MasterKeyStore>) -> Self {
        Self {
            key_store,
            cached_key: Mutex::new(None),
            rng: SystemRandom::new(),
        }
    }

    fn resolve_key(&self) -> Result<Zeroizing<[u8; KEY_LEN]>, DomainError> {
        let mut guard = self
            .cached_key
            .lock()
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        if let Some(ref cached) = *guard {
            return Ok(Zeroizing::new(**cached));
        }
        let loaded = self.key_store.load_or_create_master_key()?;
        let copy = Zeroizing::new(*loaded);
        *guard = Some(loaded);
        Ok(copy)
    }

    /// Encrypts `creds` with AES-256-GCM using a fresh 96-bit nonce and `aad`.
    pub fn encrypt_credentials(
        &self,
        aad: &[u8],
        creds: &AccountCredentials,
    ) -> Result<String, DomainError> {
        let key_bytes = self.resolve_key()?;
        let unbound = UnboundKey::new(&AES_256_GCM, &*key_bytes)
            .map_err(|_| DomainError::Storage("初始化 AES-256-GCM 密钥失败".into()))?;
        let key = LessSafeKey::new(unbound);

        let mut nonce_bytes = [0u8; NONCE_LEN];
        self.rng
            .fill(&mut nonce_bytes)
            .map_err(|_| DomainError::Storage("生成 AEAD Nonce 失败".into()))?;
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);

        let mut plaintext = serde_json::to_vec(creds)
            .map_err(|e| DomainError::Storage(format!("序列化账号凭据失败: {e}")))?;

        let seal_res = key.seal_in_place_append_tag(nonce, Aad::from(aad), &mut plaintext);
        if seal_res.is_err() {
            plaintext.zeroize();
            return Err(DomainError::Storage("AEAD 加密账号凭据失败".into()));
        }

        let mut payload = Vec::with_capacity(NONCE_LEN + plaintext.len());
        payload.extend_from_slice(&nonce_bytes);
        payload.extend_from_slice(&plaintext);
        plaintext.zeroize();

        Ok(format!("{ENVELOPE_PREFIX}{}", B64.encode(payload)))
    }

    /// Authenticates and decrypts an envelope ciphertext produced by `encrypt_credentials`.
    pub fn decrypt_credentials(
        &self,
        aad: &[u8],
        blob: &str,
    ) -> Result<AccountCredentials, DomainError> {
        let Some(encoded) = blob.strip_prefix(ENVELOPE_PREFIX) else {
            return Err(DomainError::Storage(
                "账号凭据密文格式不受支持或已损坏".into(),
            ));
        };

        let mut payload = B64
            .decode(encoded)
            .map_err(|e| DomainError::Storage(format!("账号凭据 Base64 解码失败: {e}")))?;
        if payload.len() <= NONCE_LEN {
            return Err(DomainError::Storage("账号凭据密文长度不足".into()));
        }

        let mut nonce_bytes = [0u8; NONCE_LEN];
        nonce_bytes.copy_from_slice(&payload[..NONCE_LEN]);
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);

        let key_bytes = self.resolve_key()?;
        let unbound = UnboundKey::new(&AES_256_GCM, &*key_bytes)
            .map_err(|_| DomainError::Storage("初始化 AES-256-GCM 密钥失败".into()))?;
        let key = LessSafeKey::new(unbound);

        let mut ciphertext = payload.split_off(NONCE_LEN);
        let decrypted = key
            .open_in_place(nonce, Aad::from(aad), &mut ciphertext)
            .map_err(|_| {
                DomainError::Storage("解密账号凭据失败（密钥不匹配或密文已被篡改）".into())
            })?;

        let creds = serde_json::from_slice::<AccountCredentials>(decrypted)
            .map_err(|e| DomainError::Storage(format!("解析账号凭据失败: {e}")));
        ciphertext.zeroize();
        creds
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_roundtrip_and_tamper_detection() {
        let store = Arc::new(InMemoryMasterKeyStore::with_fixed_key([0x42; 32]));
        let cipher = EnvelopeCipher::new(store);

        let creds = AccountCredentials {
            token: "tok_secret_123".into(),
            long_token: "long_tok_456".into(),
            secret: "aes_secret_789".into(),
            back_id: "0123456789abcdef".into(),
        };
        let aad = b"milu-deer:account:v1:1";

        let blob1 = cipher.encrypt_credentials(aad, &creds).unwrap();
        let blob2 = cipher.encrypt_credentials(aad, &creds).unwrap();

        assert!(blob1.starts_with(ENVELOPE_PREFIX));
        // Plaintext credentials must never appear in ciphertext
        assert!(!blob1.contains("tok_secret_123"));
        assert!(!blob1.contains("aes_secret_789"));
        // Fresh random nonce produces distinct ciphertexts for identical plaintext
        assert_ne!(blob1, blob2);

        let decoded = cipher.decrypt_credentials(aad, &blob1).unwrap();
        assert_eq!(decoded, creds);

        // Wrong AAD must fail AEAD authentication
        assert!(cipher.decrypt_credentials(b"milu-deer:account:v1:2", &blob1).is_err());

        // Tampered ciphertext must fail AEAD authentication
        let mut tampered = blob1.clone();
        let last = tampered.pop().unwrap();
        tampered.push(if last == 'A' { 'B' } else { 'A' });
        assert!(cipher.decrypt_credentials(aad, &tampered).is_err());
    }

    #[test]
    fn keyring_persistence_guard_rejects_ephemeral_backends() {
        use keyring::credential::CredentialPersistence;
        assert!(is_persistent_keyring_backend(
            &CredentialPersistence::UntilDelete
        ));
        assert!(!is_persistent_keyring_backend(
            &CredentialPersistence::EntryOnly
        ));
        assert!(!is_persistent_keyring_backend(
            &CredentialPersistence::ProcessOnly
        ));
    }

    #[test]
    fn restricted_fallback_key_file_writes_atomically() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("milu_key_atomic_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("master.key");

        write_restricted_key_file(&path, "first-key").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "first-key");
        write_restricted_key_file(&path, "second-key").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second-key");
        assert!(!path.with_extension("key.tmp").exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
