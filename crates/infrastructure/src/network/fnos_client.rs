//! Live fnOS & 飞牛同步 network gateway implementation.
//!
//! Implements:
//! - HTTP probing: `/trimfn`, `/fn-sync/`, and HMAC-SHA256 signed `/sync/comm` (`query_nas_os_edition`)
//! - WebSocket RPC: `ws(s)://<host>:<port>/websocket?type=main` (`util.crypto.getRSAPub`,
//!   RSA+AES `user.login`, `user.authToken`, `appcgi.sysinfo.*`, `appcgi.netsvr.conn.status`,
//!   `stor.listStor`, `file.lsDir`, `file.ls`, `file.team.lsDir`, `file.mkdir`)
//! - LAN `/24` subnet discovery on port 5666 with `/trimfn` & `/fn-sync/` verification

use crate::crypto::{
    build_sync_x_sign, decrypt_fnos_secret, encrypt_fnos_payload_with_session, sign_fnos_ws_frame,
};
use futures_util::{SinkExt, StreamExt};
use milu_deer_domain::entities::{
    AddressSpec, DiscoveredDevice, FNOS_DEFAULT_HTTP_PORT, FNOS_DEFAULT_HTTPS_PORT, NasAccount,
    NasServerProbe, RemoteDirEntry, StoragePoolInfo, TEAM_FOLDER_SEGMENT, is_private_host,
};
use crate::network::sync_protocol::FnosSyncSession;
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::{NasGateway, NasLoginSession, RefreshedNasToken, SyncTransferSession};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    ClientConfig, DigitallySignedStruct, Error as TlsError, RootCertStore, SignatureScheme,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::runtime::Runtime;
use tokio::sync::Mutex as AsyncMutex;
use tokio::time::timeout;
use tokio_rustls::TlsConnector;
use tokio_tungstenite::{Connector, connect_async_tls_with_config, tungstenite::Message};

/// Returns a platform-appropriate device identifier reported to fnOS / fnSync servers.
pub(crate) fn platform_device_name() -> &'static str {
    if cfg!(windows) {
        "MiluDeer-Windows"
    } else if cfg!(target_os = "macos") {
        "MiluDeer-macOS"
    } else if cfg!(target_os = "linux") {
        "MiluDeer-Linux"
    } else {
        "MiluDeer-Desktop"
    }
}

const WS_POOL_IDLE_TTL: Duration = Duration::from_secs(90);
const WS_POOL_MAX_ENTRIES: usize = 8;

type FnosWsStream = tokio_tungstenite::WebSocketStream<
    tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
>;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct WsPoolKey {
    host: String,
    port: u16,
    use_https: bool,
    token: String,
}

struct PooledWsConn {
    ws: FnosWsStream,
    back_id: String,
    last_used: Instant,
}

#[derive(Default)]
struct WsRpcPool {
    conns: AsyncMutex<HashMap<WsPoolKey, PooledWsConn>>,
}

impl WsRpcPool {
    async fn checkout(&self, key: &WsPoolKey) -> Option<(FnosWsStream, String)> {
        let mut guard = self.conns.lock().await;
        let now = Instant::now();
        guard.retain(|_, entry| now.duration_since(entry.last_used) < WS_POOL_IDLE_TTL);
        guard.remove(key).map(|entry| (entry.ws, entry.back_id))
    }

    async fn checkin(&self, key: WsPoolKey, ws: FnosWsStream, back_id: String) {
        let mut guard = self.conns.lock().await;
        let now = Instant::now();
        guard.retain(|_, entry| now.duration_since(entry.last_used) < WS_POOL_IDLE_TTL);
        if guard.len() >= WS_POOL_MAX_ENTRIES && !guard.contains_key(&key) {
            if let Some(oldest_key) = guard
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(k, _)| k.clone())
            {
                guard.remove(&oldest_key);
            }
        }
        guard.insert(
            key,
            PooledWsConn {
                ws,
                back_id,
                last_used: now,
            },
        );
    }

    async fn send_authenticated_rpc<F>(
        &self,
        host: &str,
        port: u16,
        use_https: bool,
        token: &str,
        secret: &str,
        build_req: F,
    ) -> Result<Value, DomainError>
    where
        F: Fn(&str) -> Value,
    {
        let key = WsPoolKey {
            host: host.to_owned(),
            port,
            use_https,
            token: token.to_owned(),
        };

        // Attempt 1: reuse an existing authenticated WebSocket from the pool.
        if let Some((mut ws, back_id)) = self.checkout(&key).await {
            let reqid = next_reqid(&back_id);
            let frame = sign_fnos_ws_frame(secret, &build_req(&reqid).to_string());
            if let Ok(resp) = ws_send_and_wait(&mut ws, &reqid, frame).await {
                self.checkin(key, ws, back_id).await;
                return Ok(resp);
            }
            let _ = ws.close(None).await;
        }

        // Attempt 2: establish a fresh connection, authenticate, send, and return to pool.
        let mut ws = connect_ws(host, port, use_https)
            .await
            .map_err(DomainError::Network)?;
        let back_id = authenticate_ws_with_token(&mut ws, token, secret)
            .await
            .map_err(DomainError::Authentication)?;
        let reqid = next_reqid(&back_id);
        let frame = sign_fnos_ws_frame(secret, &build_req(&reqid).to_string());
        let resp = ws_send_and_wait(&mut ws, &reqid, frame)
            .await
            .map_err(DomainError::Network)?;
        self.checkin(key, ws, back_id).await;
        Ok(resp)
    }
}

/// Decompiled native timing constants from `fn-sync-client.exe`:
/// - `0x1407B9E14` (`wsconnect`): 20s WebSocket connect wait timeout
/// - `0x1407BB8F2` (`wsconnect`) & `0x140A61093` (`downloader`): 10s read/recv timeout
/// - `0x1407BED6E` (`wsconnect`) & `0x140A869C7` (`uploader`): 3s retry/write timeout
/// - `0x140879E8F` & `0x140879EC1` (`ws_session.rs`): 30s heartbeat & 60s keepalive
const WS_CONNECT_TIMEOUT_MS: u64 = 20_000;
const HTTP_TIMEOUT_MS: u64 = 10_000;
#[allow(dead_code)]
const WS_RECONNECT_DELAY_MS: u64 = 3_000;
#[allow(dead_code)]
const WS_HEARTBEAT_INTERVAL_MS: u64 = 30_000;
#[allow(dead_code)]
const WS_KEEPALIVE_TIMEOUT_MS: u64 = 60_000;
#[allow(dead_code)]
const UPLOAD_WRITE_TIMEOUT_MS: u64 = 3_000;
const LAN_SCAN_TIMEOUT_MS: u64 = 280;

static REQ_COUNTER: AtomicU64 = AtomicU64::new(1);

fn next_reqid(back_id: &str) -> String {
    let ts_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let seq = (REQ_COUNTER.fetch_add(1, Ordering::Relaxed) & 0xffff) as u16;
    let bid = if back_id.len() == 16 {
        back_id
    } else {
        "0000000000000000"
    };
    format!("{ts_secs:08x}{bid}{seq:04x}")
}

#[derive(Debug)]
struct TrustLanSelfSignedVerifier;

impl ServerCertVerifier for TrustLanSelfSignedVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![
            SignatureScheme::RSA_PKCS1_SHA256,
            SignatureScheme::RSA_PKCS1_SHA384,
            SignatureScheme::RSA_PKCS1_SHA512,
            SignatureScheme::ECDSA_NISTP256_SHA256,
            SignatureScheme::ECDSA_NISTP384_SHA384,
            SignatureScheme::ECDSA_NISTP521_SHA512,
            SignatureScheme::RSA_PSS_SHA256,
            SignatureScheme::RSA_PSS_SHA384,
            SignatureScheme::RSA_PSS_SHA512,
            SignatureScheme::ED25519,
        ]
    }
}

#[allow(deprecated)]
fn ensure_rustls_provider() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

pub(crate) fn build_tls_config(trust_self_signed: bool) -> Arc<ClientConfig> {
    ensure_rustls_provider();
    if trust_self_signed {
        Arc::new(
            ClientConfig::builder()
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(TrustLanSelfSignedVerifier))
                .with_no_client_auth(),
        )
    } else {
        let mut root_store = RootCertStore::empty();
        root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        Arc::new(
            ClientConfig::builder()
                .with_root_certificates(root_store)
                .with_no_client_auth(),
        )
    }
}

pub(crate) fn build_ws_connector(use_https: bool, trust_self_signed: bool) -> Option<Connector> {
    if !use_https {
        return None;
    }
    Some(Connector::Rustls(build_tls_config(trust_self_signed)))
}

fn decode_chunked_body(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < raw.len() {
        let Some(rel_end) = raw[i..].windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_line = String::from_utf8_lossy(&raw[i..i + rel_end]);
        let hex_part = size_line.split(';').next().unwrap_or("").trim();
        let Ok(chunk_len) = usize::from_str_radix(hex_part, 16) else {
            break;
        };
        i += rel_end + 2;
        if chunk_len == 0 {
            break;
        }
        let end = (i + chunk_len).min(raw.len());
        out.extend_from_slice(&raw[i..end]);
        i = end;
        if raw.get(i..i + 2) == Some(b"\r\n") {
            i += 2;
        }
    }
    out
}

async fn http_request(
    method: &str,
    host: &str,
    port: u16,
    use_https: bool,
    trust_self_signed: bool,
    path: &str,
    headers: &[(&str, String)],
    body: Option<&[u8]>,
    timeout_ms: u64,
) -> Result<(u16, String), String> {
    let clean_host = host.trim().trim_matches(['[', ']']);
    let dial_target = if clean_host.parse::<Ipv6Addr>().is_ok() {
        format!("[{clean_host}]:{port}")
    } else {
        format!("{clean_host}:{port}")
    };
    let host_header = if (use_https && port == 443) || (!use_https && port == 80) {
        clean_host.to_owned()
    } else {
        dial_target.clone()
    };

    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: MiluDeer/0.1.0\r\nAccept: */*\r\nConnection: close\r\n"
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    let body_bytes = body.unwrap_or(&[]);
    if body.is_some() {
        req.push_str(&format!("Content-Length: {}\r\n", body_bytes.len()));
    }
    req.push_str("\r\n");

    let fut = async {
        let tcp = TcpStream::connect(&dial_target)
            .await
            .map_err(|e| format!("无法连接到 {dial_target}: {e}"))?;
        let mut resp_bytes = Vec::with_capacity(4096);
        if use_https {
            let connector = TlsConnector::from(build_tls_config(trust_self_signed));
            let server_name = ServerName::try_from(clean_host.to_owned())
                .map_err(|e| format!("TLS 主机名无效: {e}"))?;
            let mut tls = connector
                .connect(server_name, tcp)
                .await
                .map_err(|e| format!("TLS 握手失败: {e}"))?;
            tls.write_all(req.as_bytes())
                .await
                .map_err(|e| format!("发送请求失败: {e}"))?;
            if !body_bytes.is_empty() {
                tls.write_all(body_bytes)
                    .await
                    .map_err(|e| format!("发送请求体失败: {e}"))?;
            }
            tls.flush().await.ok();
            let _ = tls.read_to_end(&mut resp_bytes).await;
        } else {
            let mut tcp = tcp;
            tcp.write_all(req.as_bytes())
                .await
                .map_err(|e| format!("发送请求失败: {e}"))?;
            if !body_bytes.is_empty() {
                tcp.write_all(body_bytes)
                    .await
                    .map_err(|e| format!("发送请求体失败: {e}"))?;
            }
            tcp.flush().await.ok();
            let _ = tcp.read_to_end(&mut resp_bytes).await;
        }

        let Some(header_end) = resp_bytes.windows(4).position(|w| w == b"\r\n\r\n") else {
            return Err("服务器返回了无效的 HTTP 响应".into());
        };
        let head = String::from_utf8_lossy(&resp_bytes[..header_end]);
        let status = head
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(0);
        let is_chunked = head.lines().any(|l| {
            let low = l.to_ascii_lowercase();
            low.starts_with("transfer-encoding:") && low.contains("chunked")
        });
        let raw_body = &resp_bytes[header_end + 4..];
        let body_vec = if is_chunked {
            decode_chunked_body(raw_body)
        } else {
            raw_body.to_vec()
        };
        Ok((status, String::from_utf8_lossy(&body_vec).into_owned()))
    };

    timeout(Duration::from_millis(timeout_ms), fut)
        .await
        .map_err(|_| format!("连接超时 ({dial_target})"))?
}

async fn query_nas_os_edition(
    host: &str,
    port: u16,
    use_https: bool,
    trust_self_signed: bool,
) -> Option<String> {
    let x_sign = build_sync_x_sign("/sync/comm", b"query_nas_os_edition");
    let headers = [
        ("x-watch-root", "Lw==".to_owned()),
        ("x-file", "Lw==".to_owned()),
        ("x-connid", "1".to_owned()),
        ("x-uid", "0".to_owned()),
        ("x-ops-hash", "0".to_owned()),
        ("x-comm-action", "query_nas_os_edition".to_owned()),
        ("x-sign", x_sign),
        ("x-trace-id", next_reqid("0000000000000000")),
    ];
    let (status, body) = http_request(
        "GET",
        host,
        port,
        use_https,
        trust_self_signed,
        "/sync/comm",
        &headers,
        None,
        HTTP_TIMEOUT_MS,
    )
    .await
    .ok()?;
    if (200..300).contains(&status) {
        let trimmed = body.trim().to_owned();
        if !trimmed.is_empty() && trimmed.len() <= 32 {
            return Some(trimmed);
        }
    }
    None
}

async fn check_trimfn_and_sync_app(
    host: &str,
    port: u16,
    use_https: bool,
    trust_self_signed: bool,
    timeout_ms: u64,
) -> (bool, Option<String>, bool) {
    let trimfn = http_request(
        "GET",
        host,
        port,
        use_https,
        trust_self_signed,
        "/trimfn",
        &[],
        None,
        timeout_ms,
    )
    .await;
    let Ok((s1, b1)) = trimfn else {
        return (false, None, false);
    };
    let fn_id = if s1 == 200 {
        let t = b1.trim().to_owned();
        if !t.is_empty() && t.len() <= 64 && !t.contains('<') && !t.contains(' ') {
            Some(t)
        } else {
            None
        }
    } else {
        None
    };

    let sync_installed = matches!(
        http_request(
            "GET",
            host,
            port,
            use_https,
            trust_self_signed,
            "/fn-sync/",
            &[],
            None,
            timeout_ms,
        )
        .await,
        Ok((200, _))
    );
    (true, fn_id, sync_installed)
}

async fn ws_send_and_wait(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    req_id: &str,
    frame: String,
) -> Result<Value, String> {
    ws.send(Message::Text(frame.into()))
        .await
        .map_err(|e| format!("WebSocket 发送失败: {e}"))?;

    let fut = async {
        while let Some(msg) = ws.next().await {
            match msg {
                Ok(Message::Text(txt)) => {
                    if let Ok(val) = serde_json::from_str::<Value>(&txt) {
                        if val.get("reqid").and_then(Value::as_str) == Some(req_id) {
                            return Ok(val);
                        }
                    }
                }
                Ok(Message::Close(_)) => return Err("服务器关闭了 WebSocket 连接".into()),
                Err(e) => return Err(format!("WebSocket 读取失败: {e}")),
                _ => {}
            }
        }
        Err("未收到服务器响应".into())
    };

    timeout(Duration::from_millis(WS_CONNECT_TIMEOUT_MS), fut)
        .await
        .map_err(|_| "RPC 请求超时".to_owned())?
}

async fn connect_ws(host: &str, port: u16, use_https: bool) -> Result<
    tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    String,
> {
    let scheme = if use_https { "wss" } else { "ws" };
    let authority = if host.parse::<Ipv6Addr>().is_ok() {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let url = format!("{scheme}://{authority}/websocket?type=main");
    let trust_self_signed = is_private_host(host);
    let connector = build_ws_connector(use_https, trust_self_signed);

    let (ws, _) = timeout(
        Duration::from_millis(WS_CONNECT_TIMEOUT_MS),
        connect_async_tls_with_config(url, None, false, connector),
    )
    .await
    .map_err(|_| "连接 NAS WebSocket 超时".to_owned())?
    .map_err(|e| format!("连接 NAS 失败: {e}"))?;
    Ok(ws)
}

async fn authenticate_ws_with_token(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    token: &str,
    secret: &str,
) -> Result<String, String> {
    // 1. util.getSI
    let reqid1 = next_reqid("0000000000000000");
    let si_req = json!({ "reqid": reqid1, "req": "util.getSI" }).to_string();
    let si_resp = ws_send_and_wait(ws, &reqid1, si_req).await?;
    let si = si_resp
        .get("si")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();

    // 2. HMAC-signed user.authToken
    let reqid2 = next_reqid("0000000000000000");
    let auth_payload = json!({
        "reqid": reqid2,
        "req": "user.authToken",
        "token": token,
        "main": true,
        "si": si,
    })
    .to_string();
    let signed = sign_fnos_ws_frame(secret, &auth_payload);
    let auth_resp = ws_send_and_wait(ws, &reqid2, signed).await?;
    if auth_resp.get("result").and_then(Value::as_str) != Some("succ") {
        return Err("用户登录信息失效，请重新登录 NAS".into());
    }
    let back_id = auth_resp
        .get("backId")
        .and_then(Value::as_str)
        .unwrap_or("0000000000000000")
        .to_owned();
    Ok(back_id)
}

fn detect_local_ipv4_prefix() -> Option<[u8; 3]> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    let _ = sock.connect("192.168.10.1:80");
    if let Ok(addr) = sock.local_addr() {
        if let IpAddr::V4(v4) = addr.ip() {
            let o = v4.octets();
            if o[0] == 10 || (o[0] == 172 && (16..=31).contains(&o[1])) || (o[0] == 192 && o[1] == 168) {
                return Some([o[0], o[1], o[2]]);
            }
        }
    }
    None
}

/// Real async fnOS & 飞牛同步 network gateway backed by a shared Tokio runtime and WS RPC pool.
pub struct FnosNasGateway {
    rt: Arc<Runtime>,
    ws_pool: Arc<WsRpcPool>,
}

impl Default for FnosNasGateway {
    fn default() -> Self {
        Self::new()
    }
}

impl FnosNasGateway {
    pub fn new() -> Self {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("milu-net")
            .build()
            .expect("failed to start tokio runtime");
        Self::with_runtime(Arc::new(rt))
    }

    /// Creates a gateway sharing an externally managed Tokio runtime.
    pub fn with_runtime(rt: Arc<Runtime>) -> Self {
        Self {
            rt,
            ws_pool: Arc::new(WsRpcPool::default()),
        }
    }
}

impl NasGateway for FnosNasGateway {
    fn probe_server(&self, spec: &AddressSpec) -> Result<NasServerProbe, DomainError> {
        let host = spec.host.clone();
        let port = spec.port;
        let use_https = spec.use_https;
        let trust_self_signed = is_private_host(&host);

        let (reachable, fn_id, sync_app_installed, os_edition) = self.rt.block_on(async {
            let (reach, fid, sync_ok) =
                check_trimfn_and_sync_app(&host, port, use_https, trust_self_signed, HTTP_TIMEOUT_MS)
                    .await;
            let edition = if reach && sync_ok {
                query_nas_os_edition(&host, port, use_https, trust_self_signed).await
            } else {
                None
            };
            (reach, fid, sync_ok, edition)
        });

        let message = if !reachable {
            "找不到设备，请检查输入正确或设备已开机".to_owned()
        } else if !sync_app_installed {
            "NAS端未安装飞牛同步应用，请先前往应用中心进行安装".to_owned()
        } else {
            "已检测到飞牛同步服务".to_owned()
        };

        Ok(NasServerProbe {
            address: spec.raw.clone(),
            host,
            port,
            use_https,
            conn_type: spec.conn_type,
            reachable,
            sync_app_installed,
            fn_id,
            os_edition,
            sync_server_version: if sync_app_installed {
                Some("0.20.12".to_owned())
            } else {
                None
            },
            message,
        })
    }

    fn login(
        &self,
        spec: &AddressSpec,
        username: &str,
        password: &str,
    ) -> Result<NasLoginSession, DomainError> {
        let host = spec.host.clone();
        let port = spec.port;
        let use_https = spec.use_https;
        let user = username.to_owned();
        let pass = password.to_owned();
        let trust_self_signed = is_private_host(&host);

        self.rt
            .block_on(async move {
                let (_, trim_fn_id, sync_app_installed) = check_trimfn_and_sync_app(
                    &host,
                    port,
                    use_https,
                    trust_self_signed,
                    HTTP_TIMEOUT_MS,
                )
                .await;
                let os_edition = if sync_app_installed {
                    query_nas_os_edition(&host, port, use_https, trust_self_signed)
                        .await
                        .unwrap_or_else(|| "Mainland".to_owned())
                } else {
                    "Mainland".to_owned()
                };

                let mut ws = connect_ws(&host, port, use_https)
                    .await
                    .map_err(DomainError::Network)?;

                // Step 1: util.crypto.getRSAPub
                let reqid1 = next_reqid("0000000000000000");
                let pub_req =
                    json!({ "reqid": reqid1, "req": "util.crypto.getRSAPub" }).to_string();
                let pub_resp = ws_send_and_wait(&mut ws, &reqid1, pub_req)
                    .await
                    .map_err(DomainError::Network)?;
                let pub_pem = pub_resp
                    .get("pub")
                    .and_then(Value::as_str)
                    .ok_or_else(|| DomainError::Network("NAS 握手失败：缺少 RSA 公钥".into()))?;
                let si = pub_resp
                    .get("si")
                    .and_then(Value::as_str)
                    .ok_or_else(|| DomainError::Network("NAS 握手失败：缺少会话 ID".into()))?;

                // Step 2: Hybrid encrypted user.login
                let reqid2 = next_reqid("0000000000000000");
                let login_payload = json!({
                    "reqid": reqid2,
                    "req": "user.login",
                    "user": user,
                    "password": pass,
                    "si": si,
                    "deviceType": "PC",
                    "deviceName": platform_device_name(),
                    "stay": true,
                })
                .to_string();
                let encrypted = encrypt_fnos_payload_with_session(pub_pem, &login_payload)
                    .map_err(|e| DomainError::Authentication(format!("参数加密失败：{e}")))?;

                let login_resp = ws_send_and_wait(&mut ws, &reqid2, encrypted.envelope_json)
                    .await
                    .map_err(DomainError::Network)?;
                if login_resp.get("result").and_then(Value::as_str) != Some("succ") {
                    let errno = login_resp.get("errno").and_then(Value::as_i64).unwrap_or(0);
                    let msg = if errno == 10001 || errno == 4100 || errno == 4001 {
                        "用户名或密码错误".to_owned()
                    } else {
                        format!("登录失败 (errno={errno})")
                    };
                    return Err(DomainError::Authentication(msg));
                }

                let token = login_resp
                    .get("token")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let long_token = login_resp
                    .get("longToken")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let back_id = login_resp
                    .get("backId")
                    .and_then(Value::as_str)
                    .unwrap_or("0000000000000000")
                    .to_owned();
                let uid = login_resp.get("uid").and_then(Value::as_u64).unwrap_or(1000);
                let mut machine_id = login_resp
                    .get("machineId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let enc_secret = login_resp
                    .get("secret")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let secret = decrypt_fnos_secret(&encrypted.aes_key, &encrypted.iv, enc_secret)
                    .map_err(|e| DomainError::Authentication(format!("会话密钥解密失败: {e}")))?;

                // Step 3: Fetch hostName, trimVersion, machineId, netsvr status, stor.listStor
                let mut nas_name = host.clone();
                let mut fnos_version = String::new();
                let mut fn_id = trim_fn_id;
                let mut storage_pools = Vec::new();

                let reqid3 = next_reqid(&back_id);
                let host_frame = sign_fnos_ws_frame(
                    &secret,
                    &json!({ "reqid": reqid3, "req": "appcgi.sysinfo.getHostName" }).to_string(),
                );
                if let Ok(r) = ws_send_and_wait(&mut ws, &reqid3, host_frame).await {
                    if let Some(d) = r.get("data") {
                        if let Some(h) = d.get("hostName").and_then(Value::as_str) {
                            nas_name = h.to_owned();
                        }
                        if let Some(v) = d.get("trimVersion").and_then(Value::as_str) {
                            fnos_version = v.to_owned();
                        }
                    }
                }

                if machine_id.is_empty() {
                    let reqid4 = next_reqid(&back_id);
                    let mid_frame = sign_fnos_ws_frame(
                        &secret,
                        &json!({ "reqid": reqid4, "req": "appcgi.sysinfo.getMachineId" })
                            .to_string(),
                    );
                    if let Ok(r) = ws_send_and_wait(&mut ws, &reqid4, mid_frame).await {
                        if let Some(m) = r.pointer("/data/machineId").and_then(Value::as_str) {
                            machine_id = m.to_owned();
                        }
                    }
                }

                if fn_id.is_none() {
                    let reqid5 = next_reqid(&back_id);
                    let conn_frame = sign_fnos_ws_frame(
                        &secret,
                        &json!({ "reqid": reqid5, "req": "appcgi.netsvr.conn.status" }).to_string(),
                    );
                    if let Ok(r) = ws_send_and_wait(&mut ws, &reqid5, conn_frame).await {
                        if let Some(fid) = r.pointer("/data/fnId").and_then(Value::as_str) {
                            if !fid.is_empty() {
                                fn_id = Some(fid.to_owned());
                            }
                        }
                    }
                }

                let reqid6 = next_reqid(&back_id);
                let stor_frame = sign_fnos_ws_frame(
                    &secret,
                    &json!({ "reqid": reqid6, "req": "stor.listStor" }).to_string(),
                );
                if let Ok(r) = ws_send_and_wait(&mut ws, &reqid6, stor_frame).await {
                    if let Some(arr) = r.get("array").and_then(Value::as_array) {
                        for item in arr {
                            storage_pools.push(StoragePoolInfo {
                                name: item
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .unwrap_or("vol")
                                    .to_owned(),
                                mountpoint: item
                                    .get("mountpoint")
                                    .and_then(Value::as_str)
                                    .unwrap_or("/vol1")
                                    .to_owned(),
                                fstype: item
                                    .get("fstype")
                                    .and_then(Value::as_str)
                                    .unwrap_or("ext4")
                                    .to_owned(),
                                total_bytes: item.get("fssize").and_then(Value::as_u64).unwrap_or(0),
                                free_bytes: item.get("frsize").and_then(Value::as_u64).unwrap_or(0),
                            });
                        }
                    }
                }

                let _ = ws.close(None).await;

                Ok(NasLoginSession {
                    nas_id: if machine_id.is_empty() {
                        format!("{host}:{port}")
                    } else {
                        machine_id
                    },
                    uid,
                    nas_name,
                    token,
                    long_token,
                    secret,
                    back_id,
                    fn_id,
                    fnos_version,
                    os_edition,
                    sync_app_installed,
                    storage_pools,
                })
            })
    }

    fn refresh_token(&self, account: &NasAccount) -> Result<RefreshedNasToken, DomainError> {
        let host = account.host.clone();
        let port = account.port;
        let use_https = account.use_https;
        let long_token = account.long_token.clone();
        let secret = account.secret.clone();
        let prev_back_id = account.back_id.clone();

        if long_token.trim().is_empty() || secret.trim().is_empty() {
            return Err(DomainError::Authentication(
                "缺少长效登录凭证，请重新登录 NAS".into(),
            ));
        }

        self.rt.block_on(async move {
            let mut ws = connect_ws(&host, port, use_https)
                .await
                .map_err(DomainError::Network)?;

            // Step 1: util.getSI
            let reqid1 = next_reqid("0000000000000000");
            let si_req = json!({ "reqid": reqid1, "req": "util.getSI" }).to_string();
            let si_resp = ws_send_and_wait(&mut ws, &reqid1, si_req)
                .await
                .map_err(DomainError::Network)?;
            let si = si_resp
                .get("si")
                .and_then(Value::as_str)
                .ok_or_else(|| DomainError::Network("刷新凭证失败：缺少会话 ID".into()))?
                .to_owned();

            // Step 2: HMAC-SHA256 signed `user.tokenLogin` (`fn-sync-client.exe` 0xae1591..0xae1edf)
            let reqid2 = next_reqid("0000000000000000");
            let payload = json!({
                "reqid": reqid2,
                "req": "user.tokenLogin",
                "si": si,
                "token": long_token,
                "deviceType": "PC",
                "deviceName": platform_device_name(),
            })
            .to_string();
            let signed = sign_fnos_ws_frame(&secret, &payload);
            let resp = ws_send_and_wait(&mut ws, &reqid2, signed)
                .await
                .map_err(DomainError::Network)?;
            let _ = ws.close(None).await;

            if resp.get("result").and_then(Value::as_str) != Some("succ") {
                let errno = resp.get("errno").and_then(Value::as_i64).unwrap_or(0);
                return Err(DomainError::Authentication(format!(
                    "长效登录凭证已失效 (errno={errno})，请重新登录 NAS"
                )));
            }

            let new_token = resp
                .get("token")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if new_token.is_empty() {
                return Err(DomainError::Authentication(
                    "刷新登录凭证失败：未返回新的访问令牌".into(),
                ));
            }
            let new_long_token = resp
                .get("longToken")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(ToOwned::to_owned);
            let new_back_id = resp
                .get("backId")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or(prev_back_id);

            Ok(RefreshedNasToken {
                token: new_token,
                long_token: new_long_token,
                back_id: new_back_id,
            })
        })
    }

    fn discover_lan_devices(&self) -> Result<Vec<DiscoveredDevice>, DomainError> {
        let Some(prefix) = detect_local_ipv4_prefix() else {
            return Ok(Vec::new());
        };
        let devices = self.rt.block_on(async move {
            let mut handles = Vec::with_capacity(254);
            for last in 1u8..=254u8 {
                let ip = format!("{}.{}.{}.{}", prefix[0], prefix[1], prefix[2], last);
                handles.push(tokio::spawn(async move {
                    let start = Instant::now();
                    let http_open = timeout(
                        Duration::from_millis(LAN_SCAN_TIMEOUT_MS),
                        TcpStream::connect(format!("{ip}:{FNOS_DEFAULT_HTTP_PORT}")),
                    )
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .is_some();

                    let https_open = if http_open {
                        timeout(
                            Duration::from_millis(LAN_SCAN_TIMEOUT_MS),
                            TcpStream::connect(format!("{ip}:{FNOS_DEFAULT_HTTPS_PORT}")),
                        )
                        .await
                        .ok()
                        .and_then(Result::ok)
                        .is_some()
                    } else {
                        false
                    };

                    if !http_open && !https_open {
                        return None;
                    }

                    let (port, use_https) = if https_open {
                        (FNOS_DEFAULT_HTTPS_PORT, true)
                    } else {
                        (FNOS_DEFAULT_HTTP_PORT, false)
                    };

                    let (reachable, fn_id, sync_ok) =
                        check_trimfn_and_sync_app(&ip, port, use_https, true, 900).await;
                    let (reachable, fn_id, sync_ok, port, use_https) =
                        if !reachable && use_https && http_open {
                            let (r2, f2, s2) = check_trimfn_and_sync_app(
                                &ip,
                                FNOS_DEFAULT_HTTP_PORT,
                                false,
                                true,
                                900,
                            )
                            .await;
                            (r2, f2, s2, FNOS_DEFAULT_HTTP_PORT, false)
                        } else {
                            (reachable, fn_id, sync_ok, port, use_https)
                        };

                    if reachable && (fn_id.is_some() || sync_ok) {
                        // Best-effort unauthenticated hostname lookup over WebSocket
                        let mut host_name = fn_id.clone().unwrap_or_else(|| ip.clone());
                        if let Ok(Ok(mut ws)) =
                            timeout(Duration::from_millis(900), connect_ws(&ip, port, use_https))
                                .await
                        {
                            let reqid = next_reqid("0000000000000000");
                            let req = json!({
                                "reqid": reqid,
                                "req": "appcgi.sysinfo.getHostName"
                            })
                            .to_string();
                            if let Ok(Ok(resp)) = timeout(
                                Duration::from_millis(900),
                                ws_send_and_wait(&mut ws, &reqid, req),
                            )
                            .await
                            {
                                if let Some(name) = resp
                                    .pointer("/data/hostName")
                                    .and_then(Value::as_str)
                                    .filter(|s| !s.trim().is_empty())
                                {
                                    host_name = name.trim().to_owned();
                                }
                            }
                            let _ = ws.close(None).await;
                        }

                        return Some(DiscoveredDevice {
                            host_name,
                            host: ip,
                            port,
                            fn_id,
                            sync_app_installed: sync_ok,
                            latency_ms: start.elapsed().as_millis() as u32,
                        });
                    }
                    None
                }));
            }
            let mut found = Vec::new();
            for h in handles {
                if let Ok(Some(dev)) = h.await {
                    found.push(dev);
                }
            }
            found.sort_by(|a, b| a.host.cmp(&b.host));
            found
        });
        Ok(devices)
    }

    fn list_remote_entries(
        &self,
        account: &NasAccount,
        path: Option<&str>,
        is_team: bool,
    ) -> Result<Vec<RemoteDirEntry>, DomainError> {
        let host = account.host.clone();
        let port = account.port;
        let use_https = account.use_https;
        let token = account.token.clone();
        let secret = account.secret.clone();
        let uid = account.uid;
        let clean_path = path
            .map(|p| p.trim().trim_start_matches('/').to_owned())
            .filter(|p| !p.is_empty());

        let pool = Arc::clone(&self.ws_pool);
        self.rt.block_on(async move {
            let resp = pool
                .send_authenticated_rpc(&host, port, use_https, &token, &secret, |reqid| {
                    if is_team && clean_path.is_none() {
                        json!({ "reqid": reqid, "req": "file.team.lsDir" })
                    } else if let Some(ref p) = clean_path {
                        json!({ "reqid": reqid, "req": "file.ls", "path": p })
                    } else {
                        json!({ "reqid": reqid, "req": "file.lsDir" })
                    }
                })
                .await?;

            if resp.get("result").and_then(Value::as_str) == Some("fail") {
                let errno = resp.get("errno").and_then(Value::as_i64).unwrap_or(0);
                return Err(DomainError::Network(format!(
                    "读取 NAS 目录失败 (errno={errno})"
                )));
            }

            let mut entries = Vec::new();
            if let Some(files) = resp.get("files").and_then(Value::as_array) {
                for f in files {
                    let name = f
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    if name.is_empty() {
                        continue;
                    }
                    let is_dir = f.get("dir").and_then(Value::as_i64).unwrap_or(0) == 1;
                    let size = f.get("size").and_then(Value::as_u64).unwrap_or(0);
                    let mtime = f.get("mtim").and_then(Value::as_i64).unwrap_or(0);
                    let vol = f.get("v").and_then(Value::as_u64).unwrap_or(1) as u32;
                    let entry_uid = f.get("uid").and_then(Value::as_u64).unwrap_or(uid);

                    let full_path = if let Some(ref base) = clean_path {
                        format!("{}/{name}", base.trim_end_matches('/'))
                    } else if is_team {
                        format!("vol{vol}/{TEAM_FOLDER_SEGMENT}/{name}")
                    } else {
                        format!("vol{vol}/{entry_uid}/{name}")
                    };

                    entries.push(RemoteDirEntry {
                        name,
                        path: full_path,
                        is_dir,
                        size,
                        mtime,
                        volume: vol,
                        is_team,
                    });
                }
            }
            entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
            Ok(entries)
        })
    }

    fn create_remote_dir(&self, account: &NasAccount, path: &str) -> Result<(), DomainError> {
        let host = account.host.clone();
        let port = account.port;
        let use_https = account.use_https;
        let token = account.token.clone();
        let secret = account.secret.clone();
        let target = path.trim().trim_start_matches('/').to_owned();

        let pool = Arc::clone(&self.ws_pool);
        self.rt.block_on(async move {
            let resp = pool
                .send_authenticated_rpc(&host, port, use_https, &token, &secret, |reqid| {
                    json!({ "reqid": reqid, "req": "file.mkdir", "path": target })
                })
                .await?;

            if resp.get("result").and_then(Value::as_str) == Some("succ") {
                Ok(())
            } else {
                let errno = resp.get("errno").and_then(Value::as_i64).unwrap_or(0);
                Err(DomainError::Network(format!(
                    "在 NAS 上新建目录失败 (errno={errno})"
                )))
            }
        })
    }

    fn open_sync_session(
        &self,
        account: &NasAccount,
        watch_root: &str,
    ) -> Result<Box<dyn SyncTransferSession>, DomainError> {
        let session = FnosSyncSession::connect(Arc::clone(&self.rt), account, watch_root)?;
        Ok(Box::new(session))
    }
}

#[cfg(test)]
mod tests {
    use super::{WsPoolKey, platform_device_name};

    #[test]
    fn platform_device_name_matches_current_os() {
        let name = platform_device_name();
        if cfg!(windows) {
            assert_eq!(name, "MiluDeer-Windows");
        } else if cfg!(target_os = "macos") {
            assert_eq!(name, "MiluDeer-macOS");
        } else if cfg!(target_os = "linux") {
            assert_eq!(name, "MiluDeer-Linux");
        } else {
            assert_eq!(name, "MiluDeer-Desktop");
        }
    }

    #[test]
    fn ws_pool_key_distinguishes_endpoints_and_tokens() {
        let a = WsPoolKey {
            host: "192.168.1.10".into(),
            port: 5667,
            use_https: true,
            token: "tok-a".into(),
        };
        let b = WsPoolKey {
            token: "tok-b".into(),
            ..a.clone()
        };
        assert_ne!(a, b);
    }
}
