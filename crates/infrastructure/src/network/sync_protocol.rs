//! Native 飞牛同步 (`/sync/*`) binary transfer protocol implementation.
//!
//! Live-verified against fnOS `0.20.12` sync server:
//! - WebSocket ECDH X25519 + ChaCha20-Poly1305 session registration (`/sync/event/register`)
//! - HTTP `Authorization: Bearer <AEAD(nonce_be8 || tm_be16 || x_file_b64)>` authentication
//! - `POST /sync/travel` (encrypted recursive protobuf `TravelNode` tree listing)
//! - `POST /sync/gendir` (remote directory creation)
//! - `POST /sync/upload` + `POST /sync/genapply` (two-step streaming upload with MD5 verification)
//! - `POST /sync/gendiff` (streaming download with atomic `.fnsync_temp_dir` staging)
//! - `POST /sync/delete` (remote file/directory deletion)

use crate::crypto::{
    SyncAeadCipher, SyncX25519Keypair, build_sync_http_auth_header, build_sync_x_sign,
    generate_uuid_v4, md5_file_hex,
};
use crate::network::fnos_client::{build_tls_config, build_ws_connector};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use futures_util::{SinkExt, StreamExt};
use milu_deer_domain::entities::{NasAccount, RemoteSyncEntry, is_private_host};
use milu_deer_domain::errors::DomainError;
use milu_deer_domain::ports::SyncTransferSession;
use rand::Rng;
use rustls::pki_types::ServerName;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv6Addr, UdpSocket};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::TcpStream;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;
use tokio::time::{sleep, timeout};
use tokio_rustls::TlsConnector;
use tokio_tungstenite::connect_async_tls_with_config;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;

const HANDSHAKE_TIMEOUT_MS: u64 = 20_000;
const CONTROL_HTTP_TIMEOUT_MS: u64 = 30_000;
const TRANSFER_IO_TIMEOUT_SECS: u64 = 120;
const STREAM_CHUNK_SIZE: usize = 64 * 1024;
const MAX_HEADER_BYTES: usize = 64 * 1024;

/// Unified TCP / Rustls async byte stream for `/sync/*` HTTP/1.1 streaming requests.
enum SyncNetStream {
    Plain(TcpStream),
    Tls(Box<tokio_rustls::client::TlsStream<TcpStream>>),
}

impl AsyncRead for SyncNetStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_read(cx, buf),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for SyncNetStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_write(cx, buf),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_flush(cx),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_shutdown(cx),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_shutdown(cx),
        }
    }
}

struct ParsedHttpHead {
    status: u16,
    headers: HashMap<String, String>,
    initial_body: Vec<u8>,
}

fn normalize_remote_path(path: &str) -> String {
    let clean = path.trim().replace('\\', "/");
    let trimmed = clean.trim_matches('/');
    if trimmed.is_empty() {
        "/".to_owned()
    } else {
        format!("/{trimmed}")
    }
}

fn parent_remote_path(path: &str) -> String {
    let norm = normalize_remote_path(path);
    match norm.rsplit_once('/') {
        Some(("", _)) | None => "/".to_owned(),
        Some((parent, _)) => parent.to_owned(),
    }
}

fn detect_local_lan_ip() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        let _ = sock.connect("192.168.10.1:80");
        if let Ok(addr) = sock.local_addr() {
            if let IpAddr::V4(v4) = addr.ip() {
                return v4.to_string();
            }
        }
    }
    "127.0.0.1".to_owned()
}

fn unix_ms_now() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn format_dial_and_host_header(host: &str, port: u16, use_https: bool) -> (String, String, String) {
    let clean_host = host.trim().trim_matches(['[', ']']).to_owned();
    let dial_target = if clean_host.parse::<Ipv6Addr>().is_ok() {
        format!("[{clean_host}]:{port}")
    } else {
        format!("{clean_host}:{port}")
    };
    let host_header = if (use_https && port == 443) || (!use_https && port == 80) {
        clean_host.clone()
    } else {
        dial_target.clone()
    };
    (clean_host, dial_target, host_header)
}

async fn connect_http_stream(
    host: &str,
    port: u16,
    use_https: bool,
    trust_self_signed: bool,
) -> Result<(SyncNetStream, String), DomainError> {
    let (clean_host, dial_target, host_header) = format_dial_and_host_header(host, port, use_https);
    let tcp = timeout(
        Duration::from_millis(HANDSHAKE_TIMEOUT_MS),
        TcpStream::connect(&dial_target),
    )
    .await
    .map_err(|_| DomainError::Network(format!("连接同步服务超时 ({dial_target})")))?
    .map_err(|e| DomainError::Network(format!("无法连接同步服务 ({dial_target}): {e}")))?;

    let _ = tcp.set_nodelay(true);

    if use_https {
        let connector = TlsConnector::from(build_tls_config(trust_self_signed));
        let server_name = ServerName::try_from(clean_host)
            .map_err(|e| DomainError::Network(format!("TLS 主机名无效: {e}")))?;
        let tls = timeout(
            Duration::from_millis(HANDSHAKE_TIMEOUT_MS),
            connector.connect(server_name, tcp),
        )
        .await
        .map_err(|_| DomainError::Network("同步服务 TLS 握手超时".into()))?
        .map_err(|e| DomainError::Network(format!("同步服务 TLS 握手失败: {e}")))?;
        Ok((SyncNetStream::Tls(Box::new(tls)), host_header))
    } else {
        Ok((SyncNetStream::Plain(tcp), host_header))
    }
}

async fn read_http_head(stream: &mut SyncNetStream) -> Result<ParsedHttpHead, DomainError> {
    let mut raw = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let header_end = loop {
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if raw.len() > MAX_HEADER_BYTES {
            return Err(DomainError::Network("同步服务 HTTP 响应头过大".into()));
        }
        let n = timeout(
            Duration::from_secs(TRANSFER_IO_TIMEOUT_SECS),
            stream.read(&mut chunk),
        )
        .await
        .map_err(|_| DomainError::Network("读取同步服务响应头超时".into()))?
        .map_err(|e| DomainError::Network(format!("读取同步服务响应头失败: {e}")))?;
        if n == 0 {
            return Err(DomainError::Network("同步服务提前关闭了连接".into()));
        }
        raw.extend_from_slice(&chunk[..n]);
    };

    let head_str = String::from_utf8_lossy(&raw[..header_end]);
    let mut lines = head_str.lines();
    let status_line = lines.next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| DomainError::Network(format!("无效的 HTTP 状态行: {status_line}")))?;

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }

    let initial_body = raw[header_end + 4..].to_vec();
    Ok(ParsedHttpHead {
        status,
        headers,
        initial_body,
    })
}

async fn throttle_if_needed(
    transferred: u64,
    started_at: Instant,
    max_bytes_per_sec: Option<u64>,
) {
    let Some(limit) = max_bytes_per_sec.filter(|&v| v > 0) else {
        return;
    };
    let expected = Duration::from_secs_f64(transferred as f64 / limit as f64);
    let elapsed = started_at.elapsed();
    if expected > elapsed {
        let delta = expected - elapsed;
        if delta >= Duration::from_millis(2) {
            sleep(delta.min(Duration::from_secs(2))).await;
        }
    }
}

/// Streaming HTTP/1.1 body reader supporting `Transfer-Encoding: chunked`, `Content-Length`,
/// and EOF-delimited bodies, writing directly into any `std::io::Write` sink.
async fn stream_http_body_to_writer<W: Write>(
    stream: &mut SyncNetStream,
    head: &ParsedHttpHead,
    writer: &mut W,
    max_bytes_per_sec: Option<u64>,
) -> Result<u64, DomainError> {
    let is_chunked = head
        .headers
        .get("transfer-encoding")
        .map(|v| v.to_ascii_lowercase().contains("chunked"))
        .unwrap_or(false);
    let content_length = head
        .headers
        .get("content-length")
        .and_then(|v| v.trim().parse::<u64>().ok());

    let started = Instant::now();
    let mut total_written = 0u64;

    if is_chunked {
        let mut pending = head.initial_body.clone();
        let mut tmp = [0u8; STREAM_CHUNK_SIZE];
        loop {
            // Find chunk-size line ending in \r\n
            let line_end = loop {
                if let Some(pos) = pending.windows(2).position(|w| w == b"\r\n") {
                    break pos;
                }
                let n = timeout(
                    Duration::from_secs(TRANSFER_IO_TIMEOUT_SECS),
                    stream.read(&mut tmp),
                )
                .await
                .map_err(|_| DomainError::Network("读取分块响应超时".into()))?
                .map_err(|e| DomainError::Network(format!("读取分块响应失败: {e}")))?;
                if n == 0 {
                    return Err(DomainError::Network("分块响应意外截断".into()));
                }
                pending.extend_from_slice(&tmp[..n]);
            };

            let size_line = String::from_utf8_lossy(&pending[..line_end]).into_owned();
            let hex_part = size_line.split(';').next().unwrap_or("").trim();
            let chunk_size = usize::from_str_radix(hex_part, 16)
                .map_err(|_| DomainError::Network(format!("无效的分块大小: {size_line}")))?;
            pending.drain(..line_end + 2);

            if chunk_size == 0 {
                break;
            }

            let mut remaining = chunk_size;
            while remaining > 0 {
                if pending.is_empty() {
                    let n = timeout(
                        Duration::from_secs(TRANSFER_IO_TIMEOUT_SECS),
                        stream.read(&mut tmp),
                    )
                    .await
                    .map_err(|_| DomainError::Network("读取分块数据超时".into()))?
                    .map_err(|e| DomainError::Network(format!("读取分块数据失败: {e}")))?;
                    if n == 0 {
                        return Err(DomainError::Network("分块数据意外结束".into()));
                    }
                    pending.extend_from_slice(&tmp[..n]);
                }
                let take = remaining.min(pending.len());
                writer
                    .write_all(&pending[..take])
                    .map_err(|e| DomainError::FileSystem(format!("写入下载数据失败: {e}")))?;
                pending.drain(..take);
                remaining -= take;
                total_written += take as u64;
                throttle_if_needed(total_written, started, max_bytes_per_sec).await;
            }

            // Consume trailing \r\n after chunk payload
            while pending.len() < 2 {
                let n = timeout(
                    Duration::from_secs(TRANSFER_IO_TIMEOUT_SECS),
                    stream.read(&mut tmp),
                )
                .await
                .map_err(|_| DomainError::Network("读取分块结束符超时".into()))?
                .map_err(|e| DomainError::Network(format!("读取分块结束符失败: {e}")))?;
                if n == 0 {
                    break;
                }
                pending.extend_from_slice(&tmp[..n]);
            }
            if pending.starts_with(b"\r\n") {
                pending.drain(..2);
            }
        }
        return Ok(total_written);
    }

    if let Some(expected_len) = content_length {
        if !head.initial_body.is_empty() {
            let take = (expected_len as usize).min(head.initial_body.len());
            writer
                .write_all(&head.initial_body[..take])
                .map_err(|e| DomainError::FileSystem(format!("写入响应数据失败: {e}")))?;
            total_written += take as u64;
        }
        let mut buf = [0u8; STREAM_CHUNK_SIZE];
        while total_written < expected_len {
            let remaining = (expected_len - total_written) as usize;
            let to_read = remaining.min(buf.len());
            let n = timeout(
                Duration::from_secs(TRANSFER_IO_TIMEOUT_SECS),
                stream.read(&mut buf[..to_read]),
            )
            .await
            .map_err(|_| DomainError::Network("下载数据超时".into()))?
            .map_err(|e| DomainError::Network(format!("下载数据失败: {e}")))?;
            if n == 0 {
                return Err(DomainError::Network(format!(
                    "下载数据不完整：已收 {total_written} / 预期 {expected_len} 字节"
                )));
            }
            writer
                .write_all(&buf[..n])
                .map_err(|e| DomainError::FileSystem(format!("写入下载文件失败: {e}")))?;
            total_written += n as u64;
            throttle_if_needed(total_written, started, max_bytes_per_sec).await;
        }
        return Ok(total_written);
    }

    // Fallback: read until EOF
    if !head.initial_body.is_empty() {
        writer
            .write_all(&head.initial_body)
            .map_err(|e| DomainError::FileSystem(format!("写入响应数据失败: {e}")))?;
        total_written += head.initial_body.len() as u64;
    }
    let mut buf = [0u8; STREAM_CHUNK_SIZE];
    loop {
        let n = timeout(
            Duration::from_secs(TRANSFER_IO_TIMEOUT_SECS),
            stream.read(&mut buf),
        )
        .await
        .map_err(|_| DomainError::Network("读取响应超时".into()))?
        .map_err(|e| DomainError::Network(format!("读取响应失败: {e}")))?;
        if n == 0 {
            break;
        }
        writer
            .write_all(&buf[..n])
            .map_err(|e| DomainError::FileSystem(format!("写入响应数据失败: {e}")))?;
        total_written += n as u64;
        throttle_if_needed(total_written, started, max_bytes_per_sec).await;
    }
    Ok(total_written)
}

/// Pure-Rust recursive protobuf decoder for `POST /sync/travel` (`TravelNode`).
///
/// Wire schema (live-verified on fnOS 0.20.12):
/// ```protobuf
/// message TravelNode {
///   oneof node {
///     FileNode file = 1;
///     DirNode  dir  = 2;
///   }
/// }
/// message FileNode {
///   int64  ctime = 1;
///   int64  mtime = 2;
///   uint64 size  = 3;
///   string path  = 4;
/// }
/// message DirNode {
///   string path = 1;
///   repeated TravelNode children = 2;
///   int64  ctime = 3;
///   int64  mtime = 4;
/// }
/// ```
fn read_varint(buf: &[u8], pos: &mut usize) -> Result<u64, DomainError> {
    let mut result = 0u64;
    let mut shift = 0u32;
    loop {
        if *pos >= buf.len() {
            return Err(DomainError::Network("TravelNode protobuf varint 截断".into()));
        }
        let b = buf[*pos];
        *pos += 1;
        result |= ((b & 0x7f) as u64) << shift;
        if (b & 0x80) == 0 {
            return Ok(result);
        }
        shift += 7;
        if shift >= 64 {
            return Err(DomainError::Network("TravelNode protobuf varint 溢出".into()));
        }
    }
}

fn read_len_delimited<'a>(buf: &'a [u8], pos: &mut usize) -> Result<&'a [u8], DomainError> {
    let len = read_varint(buf, pos)? as usize;
    if *pos + len > buf.len() {
        return Err(DomainError::Network("TravelNode protobuf 长度字段越界".into()));
    }
    let slice = &buf[*pos..*pos + len];
    *pos += len;
    Ok(slice)
}

fn skip_pb_field(buf: &[u8], pos: &mut usize, wire_type: u64) -> Result<(), DomainError> {
    match wire_type {
        0 => {
            let _ = read_varint(buf, pos)?;
            Ok(())
        }
        1 => {
            if *pos + 8 > buf.len() {
                return Err(DomainError::Network("TravelNode protobuf fixed64 越界".into()));
            }
            *pos += 8;
            Ok(())
        }
        2 => {
            let _ = read_len_delimited(buf, pos)?;
            Ok(())
        }
        5 => {
            if *pos + 4 > buf.len() {
                return Err(DomainError::Network("TravelNode protobuf fixed32 越界".into()));
            }
            *pos += 4;
            Ok(())
        }
        other => Err(DomainError::Network(format!(
            "TravelNode 未知 protobuf wire type: {other}"
        ))),
    }
}

fn strip_remote_root_rel(full_path: &str, remote_root: &str) -> Option<String> {
    let norm_full = normalize_remote_path(full_path);
    let norm_root = normalize_remote_path(remote_root);
    if norm_full == norm_root {
        return None;
    }
    let prefix = if norm_root == "/" {
        "/".to_owned()
    } else {
        format!("{norm_root}/")
    };
    let rel = norm_full
        .strip_prefix(&prefix)
        .unwrap_or_else(|| norm_full.trim_start_matches('/'));
    if rel.is_empty() {
        None
    } else {
        Some(rel.to_owned())
    }
}

fn decode_travel_node(
    buf: &[u8],
    remote_root: &str,
    out: &mut Vec<RemoteSyncEntry>,
) -> Result<(), DomainError> {
    let mut pos = 0usize;
    while pos < buf.len() {
        let tag = read_varint(buf, &mut pos)?;
        let field_num = tag >> 3;
        let wire_type = tag & 0x7;
        match (field_num, wire_type) {
            (1, 2) => {
                // FileNode
                let sub = read_len_delimited(buf, &mut pos)?;
                let mut sp = 0usize;
                let mut mtime = 0i64;
                let mut ctime = 0i64;
                let mut size = 0u64;
                let mut path = String::new();
                while sp < sub.len() {
                    let stag = read_varint(sub, &mut sp)?;
                    match (stag >> 3, stag & 0x7) {
                        (1, 0) => ctime = read_varint(sub, &mut sp)? as i64,
                        (2, 0) => mtime = read_varint(sub, &mut sp)? as i64,
                        (3, 0) => size = read_varint(sub, &mut sp)?,
                        (4, 2) => {
                            let bytes = read_len_delimited(sub, &mut sp)?;
                            path = String::from_utf8_lossy(bytes).into_owned();
                        }
                        (_, wt) => skip_pb_field(sub, &mut sp, wt)?,
                    }
                }
                if let Some(rel_path) = strip_remote_root_rel(&path, remote_root) {
                    let name = rel_path.rsplit('/').next().unwrap_or(&rel_path).to_owned();
                    out.push(RemoteSyncEntry {
                        rel_path,
                        full_path: normalize_remote_path(&path),
                        name,
                        is_dir: false,
                        size,
                        mtime,
                        ctime,
                    });
                }
            }
            (2, 2) => {
                // DirNode
                let sub = read_len_delimited(buf, &mut pos)?;
                let mut sp = 0usize;
                let mut path = String::new();
                let mut mtime = 0i64;
                let mut ctime = 0i64;
                let mut child_slices: Vec<&[u8]> = Vec::new();
                while sp < sub.len() {
                    let stag = read_varint(sub, &mut sp)?;
                    match (stag >> 3, stag & 0x7) {
                        (1, 2) => {
                            let bytes = read_len_delimited(sub, &mut sp)?;
                            path = String::from_utf8_lossy(bytes).into_owned();
                        }
                        (2, 2) => {
                            let child = read_len_delimited(sub, &mut sp)?;
                            child_slices.push(child);
                        }
                        (3, 0) => ctime = read_varint(sub, &mut sp)? as i64,
                        (4, 0) => mtime = read_varint(sub, &mut sp)? as i64,
                        (_, wt) => skip_pb_field(sub, &mut sp, wt)?,
                    }
                }
                if let Some(rel_path) = strip_remote_root_rel(&path, remote_root) {
                    let name = rel_path.rsplit('/').next().unwrap_or(&rel_path).to_owned();
                    out.push(RemoteSyncEntry {
                        rel_path,
                        full_path: normalize_remote_path(&path),
                        name,
                        is_dir: true,
                        size: 0,
                        mtime,
                        ctime,
                    });
                }
                for child in child_slices {
                    decode_travel_node(child, remote_root, out)?;
                }
            }
            (_, wt) => skip_pb_field(buf, &mut pos, wt)?,
        }
    }
    Ok(())
}

/// Active ECDH-authenticated 飞牛同步 binary transfer session.
///
/// Keeps the `/sync/event/register` WebSocket alive in the background so the NAS retains
/// the X25519 session context for `conn_id`, and shuts it down cleanly on `Drop`.
pub struct FnosSyncSession {
    rt: Arc<Runtime>,
    host: String,
    port: u16,
    use_https: bool,
    trust_self_signed: bool,
    uid: u64,
    token: String,
    watch_root: String,
    conn_id: u64,
    trace_id: u16,
    cipher: Arc<SyncAeadCipher>,
    ws_shutdown: Option<oneshot::Sender<()>>,
}

impl Drop for FnosSyncSession {
    fn drop(&mut self) {
        if let Some(tx) = self.ws_shutdown.take() {
            let _ = tx.send(());
        }
    }
}

impl FnosSyncSession {
    /// Connects to `/sync/event/register`, executes the X25519 + ChaCha20-Poly1305 handshake,
    /// and returns a live `FnosSyncSession` ready for `/sync/*` transfers.
    pub fn connect(
        rt: Arc<Runtime>,
        account: &NasAccount,
        watch_root: &str,
    ) -> Result<Self, DomainError> {
        let host = account.host.clone();
        let port = account.port;
        let use_https = account.use_https;
        let trust_self_signed = is_private_host(&host);
        let uid = account.uid;
        let token = account.token.clone();
        let username = account.username.clone();
        let norm_watch_root = normalize_remote_path(watch_root);

        let (conn_id, cipher, ws_shutdown) = rt.block_on(async move {
            let session_id = generate_uuid_v4();
            let conn_id: u64 = rand::thread_rng().gen_range(100_000_000_000_000_000u64..(u64::MAX / 2));
            let keypair = SyncX25519Keypair::generate().map_err(DomainError::Network)?;
            let psk_cipher = SyncAeadCipher::from_psk().map_err(DomainError::Network)?;

            let sign_plain = build_sync_x_sign("/sync/event/register", session_id.as_bytes());
            let x_sign = psk_cipher
                .encrypt_base64(sign_plain.as_bytes())
                .map_err(DomainError::Network)?;
            let x_client = psk_cipher
                .encrypt_base64(keypair.public_bytes())
                .map_err(DomainError::Network)?;

            let scheme = if use_https { "wss" } else { "ws" };
            let authority = if host.parse::<Ipv6Addr>().is_ok() {
                format!("[{host}]:{port}")
            } else {
                format!("{host}:{port}")
            };
            let url = format!("{scheme}://{authority}/sync/event/register");

            let mut req = url
                .into_client_request()
                .map_err(|e| DomainError::Network(format!("构造同步通道 URL 失败: {e}")))?;

            let lan_ip = detect_local_lan_ip();
            let device_id = format!("milu-deer-{}", &session_id[..8]);
            let header_pairs: [(&str, String); 14] = [
                ("x-sessionid", session_id),
                ("x-connid", conn_id.to_string()),
                ("x-sign", x_sign),
                ("x-client", x_client),
                ("x-trace-id", "1".to_owned()),
                ("x-ws-wire-format", "json-v1".to_owned()),
                ("x-event-mode", "pull-v1".to_owned()),
                ("x-session-mode", "detached-v1".to_owned()),
                ("x-client-version", "0.20.11".to_owned()),
                ("x-device-name", crate::network::fnos_client::platform_device_name().to_owned()),
                ("x-username", username),
                ("x-client-app-version", "1.0.0".to_owned()),
                ("x-device-id", device_id),
                ("x-lan-ip", lan_ip),
            ];
            for (k, v) in header_pairs {
                if let (Ok(name), Ok(val)) = (
                    tokio_tungstenite::tungstenite::http::HeaderName::from_bytes(k.as_bytes()),
                    HeaderValue::from_str(&v),
                ) {
                    req.headers_mut().insert(name, val);
                }
            }

            let connector = build_ws_connector(use_https, trust_self_signed);
            let (mut ws, _resp) = timeout(
                Duration::from_millis(HANDSHAKE_TIMEOUT_MS),
                connect_async_tls_with_config(req, None, false, connector),
            )
            .await
            .map_err(|_| DomainError::Network("连接飞牛同步服务超时".into()))?
            .map_err(|e| {
                DomainError::Network(format!(
                    "无法连接飞牛同步服务（请确认 NAS 已安装并启动飞牛同步应用）: {e}"
                ))
            })?;

            // Frame 1: server sends plaintext JSON {"ServerPubKey": [u8; 60]}
            let server_pub_msg = timeout(Duration::from_millis(HANDSHAKE_TIMEOUT_MS), ws.next())
                .await
                .map_err(|_| DomainError::Network("等待同步服务公钥超时".into()))?
                .ok_or_else(|| DomainError::Network("同步服务在公钥交换阶段断开了连接".into()))?
                .map_err(|e| DomainError::Network(format!("读取同步服务公钥失败: {e}")))?;

            let pub_payload = match server_pub_msg {
                Message::Binary(b) => b.to_vec(),
                Message::Text(t) => t.as_bytes().to_vec(),
                other => {
                    return Err(DomainError::Network(format!(
                        "同步服务返回了意外的握手帧: {other:?}"
                    )));
                }
            };
            let pub_json: Value = serde_json::from_slice(&pub_payload)
                .map_err(|e| DomainError::Network(format!("解析同步服务公钥 JSON 失败: {e}")))?;
            let enc_server_pub: Vec<u8> = pub_json
                .get("ServerPubKey")
                .and_then(Value::as_array)
                .ok_or_else(|| DomainError::Network("同步服务握手响应缺少 ServerPubKey".into()))?
                .iter()
                .filter_map(|v| v.as_u64().map(|n| n as u8))
                .collect();
            let server_pub_32 = psk_cipher
                .decrypt(&enc_server_pub)
                .map_err(|e| DomainError::Network(format!("解密同步服务公钥失败: {e}")))?;
            let session_cipher = Arc::new(
                keypair
                    .agree_session_cipher(&server_pub_32)
                    .map_err(DomainError::Network)?,
            );

            // Frame 2: client sends encrypted HandShakeReq
            let hs_req = session_cipher
                .encrypt(br#"{"HandShakeReq":{"major":0,"minor":20,"patch":11}}"#)
                .map_err(DomainError::Network)?;
            ws.send(Message::Binary(hs_req.into()))
                .await
                .map_err(|e| DomainError::Network(format!("发送同步握手请求失败: {e}")))?;

            // Frame 3: server sends encrypted HandShakeResp
            let hs_resp_msg = timeout(Duration::from_millis(HANDSHAKE_TIMEOUT_MS), ws.next())
                .await
                .map_err(|_| DomainError::Network("等待同步握手响应超时".into()))?
                .ok_or_else(|| DomainError::Network("同步服务在握手确认阶段断开了连接".into()))?
                .map_err(|e| DomainError::Network(format!("读取同步握手响应失败: {e}")))?;

            let hs_resp_bytes = match hs_resp_msg {
                Message::Binary(b) => b.to_vec(),
                Message::Text(t) => t.as_bytes().to_vec(),
                other => {
                    return Err(DomainError::Network(format!(
                        "同步握手响应帧类型异常: {other:?}"
                    )));
                }
            };
            let hs_plain = session_cipher
                .decrypt(&hs_resp_bytes)
                .map_err(|e| DomainError::Network(format!("解密同步握手响应失败: {e}")))?;
            let hs_json: Value = serde_json::from_slice(&hs_plain)
                .map_err(|e| DomainError::Network(format!("解析同步握手响应失败: {e}")))?;
            if hs_json.get("HandShakeResp").is_none() {
                return Err(DomainError::Network(format!(
                    "同步握手未获通过: {}",
                    String::from_utf8_lossy(&hs_plain)
                )));
            }

            // Frame 4: client sends encrypted {"HandShakePerm":false} to keep session active
            let hs_perm = session_cipher
                .encrypt(br#"{"HandShakePerm":false}"#)
                .map_err(DomainError::Network)?;
            ws.send(Message::Binary(hs_perm.into()))
                .await
                .map_err(|e| DomainError::Network(format!("发送同步会话保持帧失败: {e}")))?;

            // Keep WebSocket alive in the background while HTTP /sync/* requests run
            let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        _ = &mut shutdown_rx => {
                            let _ = ws.close(None).await;
                            break;
                        }
                        msg = ws.next() => {
                            match msg {
                                Some(Ok(Message::Ping(p))) => {
                                    let _ = ws.send(Message::Pong(p)).await;
                                }
                                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                                _ => {}
                            }
                        }
                    }
                }
            });

            Ok::<_, DomainError>((conn_id, session_cipher, shutdown_tx))
        })?;

        Ok(Self {
            rt,
            host: account.host.clone(),
            port,
            use_https,
            trust_self_signed,
            uid,
            token,
            watch_root: norm_watch_root,
            conn_id,
            trace_id: 1,
            cipher,
            ws_shutdown: Some(ws_shutdown),
        })
    }

    fn next_trace_id(&mut self) -> u16 {
        self.trace_id = self.trace_id.wrapping_add(1);
        if self.trace_id == 0 {
            self.trace_id = 1;
        }
        self.trace_id
    }

    fn build_sync_headers(
        &mut self,
        file_path: &str,
        watch_root_override: Option<&str>,
        extra: &[(&str, String)],
    ) -> Result<Vec<(String, String)>, DomainError> {
        let norm_file = normalize_remote_path(file_path);
        let norm_root = watch_root_override
            .map(normalize_remote_path)
            .unwrap_or_else(|| self.watch_root.clone());
        let x_file_b64 = B64.encode(norm_file.as_bytes());
        let x_root_b64 = B64.encode(norm_root.as_bytes());
        let nonce: u64 = rand::thread_rng().gen_range(1001..(i64::MAX as u64));
        let tm_ms = unix_ms_now();
        let auth = build_sync_http_auth_header(&self.cipher, nonce, tm_ms, &x_file_b64)
            .map_err(DomainError::Network)?;
        let trace = self.next_trace_id();

        let mut headers = Vec::with_capacity(11 + extra.len());
        headers.push(("Authorization".into(), auth));
        headers.push(("x-magic".into(), "1".into()));
        headers.push(("x-file".into(), x_file_b64));
        headers.push(("x-watch-root".into(), x_root_b64));
        headers.push(("x-connid".into(), self.conn_id.to_string()));
        headers.push(("x-trace-id".into(), trace.to_string()));
        headers.push(("x-ops-hash".into(), "0".into()));
        headers.push(("x-uid".into(), self.uid.to_string()));
        headers.push(("x-nonce".into(), nonce.to_string()));
        headers.push(("x-tm".into(), tm_ms.to_string()));
        headers.push(("x-user-token".into(), self.token.clone()));
        for (k, v) in extra {
            headers.push(((*k).to_owned(), v.clone()));
        }
        Ok(headers)
    }

    fn format_http_request_head(
        path: &str,
        host_header: &str,
        headers: &[(String, String)],
        content_length: u64,
    ) -> String {
        let mut req = format!(
            "POST {path} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: MiluDeer/0.1.0\r\nAccept: */*\r\nConnection: close\r\nContent-Length: {content_length}\r\n"
        );
        for (k, v) in headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        req
    }

    fn map_http_error(op: &str, status: u16, headers: &HashMap<String, String>, body: &[u8]) -> DomainError {
        let x_res = headers
            .get("x-result")
            .cloned()
            .unwrap_or_default();
        let text = String::from_utf8_lossy(body).trim().to_owned();
        let x_res_lower = x_res.to_ascii_lowercase();
        let text_lower = text.to_ascii_lowercase();
        if status == 401
            || status == 403
            || x_res_lower.contains("invalidtoken")
            || x_res_lower.contains("invalid_token")
            || text_lower.contains("invalid token")
        {
            return DomainError::Authentication(format!(
                "NAS 同步鉴权失败 ({op} HTTP {status} {x_res} {text})，请重新登录 NAS"
            ));
        }
        if status == 502 || status == 503 {
            return DomainError::Network(
                "NAS 端飞牛同步服务未启动或未安装 (HTTP 502/503)".into(),
            );
        }
        DomainError::Network(format!(
            "同步操作 {op} 失败 (HTTP {status} {x_res}): {text}"
        ))
    }

    fn post_control(
        &mut self,
        endpoint: &str,
        file_path: &str,
        watch_root_override: Option<&str>,
        extra_headers: &[(&str, String)],
    ) -> Result<(u16, HashMap<String, String>, Vec<u8>), DomainError> {
        let headers = self.build_sync_headers(file_path, watch_root_override, extra_headers)?;
        let host = self.host.clone();
        let port = self.port;
        let use_https = self.use_https;
        let trust_self_signed = self.trust_self_signed;
        let ep = endpoint.to_owned();

        self.rt.block_on(async move {
            timeout(Duration::from_millis(CONTROL_HTTP_TIMEOUT_MS), async {
                let (mut stream, host_header) =
                    connect_http_stream(&host, port, use_https, trust_self_signed).await?;
                let req_head = Self::format_http_request_head(&ep, &host_header, &headers, 0);
                stream
                    .write_all(req_head.as_bytes())
                    .await
                    .map_err(|e| DomainError::Network(format!("发送 {ep} 请求失败: {e}")))?;
                stream.flush().await.ok();

                let head = read_http_head(&mut stream).await?;
                let mut body = Vec::new();
                stream_http_body_to_writer(&mut stream, &head, &mut body, None).await?;
                Ok((head.status, head.headers, body))
            })
            .await
            .map_err(|_| DomainError::Network(format!("同步请求 {ep} 超时")))?
        })
    }
}

impl SyncTransferSession for FnosSyncSession {
    fn travel_tree(&mut self, remote_root: &str) -> Result<Vec<RemoteSyncEntry>, DomainError> {
        let norm_root = normalize_remote_path(remote_root);
        let extra = [
            ("x-travel-type", "normal".to_owned()),
            ("x-travel-content", "blake3-v1".to_owned()),
        ];
        let (status, headers, body) =
            self.post_control("/sync/travel", &norm_root, Some(&norm_root), &extra)?;

        if !(200..300).contains(&status) {
            return Err(Self::map_http_error("/sync/travel", status, &headers, &body));
        }
        if body.is_empty() {
            return Ok(Vec::new());
        }

        let plain_pb = self
            .cipher
            .decrypt(&body)
            .map_err(|e| DomainError::Network(format!("解密 NAS 目录树失败: {e}")))?;
        let mut entries = Vec::new();
        decode_travel_node(&plain_pb, &norm_root, &mut entries)?;
        Ok(entries)
    }

    fn create_dir(&mut self, remote_full_path: &str, mtime: i64) -> Result<(), DomainError> {
        let norm_target = normalize_remote_path(remote_full_path);
        let watch_override = if norm_target == self.watch_root {
            Some(parent_remote_path(&norm_target))
        } else {
            None
        };
        let ts = mtime.max(0).to_string();
        let extra = [("x-fmtime", ts.clone()), ("x-file-ct", ts)];
        let (status, headers, body) = self.post_control(
            "/sync/gendir",
            &norm_target,
            watch_override.as_deref(),
            &extra,
        )?;

        if (200..300).contains(&status) {
            Ok(())
        } else {
            Err(Self::map_http_error("/sync/gendir", status, &headers, &body))
        }
    }

    fn upload_file(
        &mut self,
        local_full_path: &str,
        remote_full_path: &str,
        mtime: i64,
        max_bytes_per_sec: Option<u64>,
    ) -> Result<(i64, u64), DomainError> {
        let norm_remote = normalize_remote_path(remote_full_path);
        let local_path = PathBuf::from(local_full_path);
        let (md5_hex, file_size) =
            md5_file_hex(&local_path).map_err(DomainError::FileSystem)?;

        // Step 1: Preflight POST /sync/upload to acquire x-path-generation
        let preflight_extra = [("x-filesize", file_size.to_string())];
        let (pre_status, pre_headers, pre_body) =
            self.post_control("/sync/upload", &norm_remote, None, &preflight_extra)?;
        if !(200..300).contains(&pre_status) {
            return Err(Self::map_http_error(
                "/sync/upload",
                pre_status,
                &pre_headers,
                &pre_body,
            ));
        }
        let path_generation = pre_headers
            .get("x-path-generation")
            .cloned()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "1".to_owned());

        // Step 2: Stream complete file in a single POST /sync/genapply
        let ts = mtime.max(0).to_string();
        let apply_extra = [
            ("Content-Type", "application/octet-stream".to_owned()),
            ("x-offset", "0".to_owned()),
            ("x-bodylen", file_size.to_string()),
            ("x-sync-target-file-len", file_size.to_string()),
            ("x-checksum", md5_hex),
            ("x-fmtime", ts.clone()),
            ("x-file-ct", ts),
            ("x-path-generation", path_generation),
            ("x-need-rsync", "false".to_owned()),
        ];
        let headers = self.build_sync_headers(&norm_remote, None, &apply_extra)?;
        let host = self.host.clone();
        let port = self.port;
        let use_https = self.use_https;
        let trust_self_signed = self.trust_self_signed;

        self.rt.block_on(async move {
            let (mut stream, host_header) =
                connect_http_stream(&host, port, use_https, trust_self_signed).await?;
            let req_head =
                Self::format_http_request_head("/sync/genapply", &host_header, &headers, file_size);
            timeout(
                Duration::from_secs(TRANSFER_IO_TIMEOUT_SECS),
                stream.write_all(req_head.as_bytes()),
            )
            .await
            .map_err(|_| DomainError::Network("发送上传请求头超时".into()))?
            .map_err(|e| DomainError::Network(format!("发送上传请求头失败: {e}")))?;

            let mut file = File::open(&local_path)
                .map_err(|e| DomainError::FileSystem(format!("打开待上传文件失败: {e}")))?;
            let mut buf = [0u8; STREAM_CHUNK_SIZE];
            let mut sent = 0u64;
            let started = Instant::now();
            while sent < file_size {
                let want = ((file_size - sent) as usize).min(buf.len());
                let n = file
                    .read(&mut buf[..want])
                    .map_err(|e| DomainError::FileSystem(format!("读取本地文件失败: {e}")))?;
                if n == 0 {
                    break;
                }
                timeout(
                    Duration::from_secs(TRANSFER_IO_TIMEOUT_SECS),
                    stream.write_all(&buf[..n]),
                )
                .await
                .map_err(|_| DomainError::Network("上传文件数据超时".into()))?
                .map_err(|e| DomainError::Network(format!("上传文件数据失败: {e}")))?;
                sent += n as u64;
                throttle_if_needed(sent, started, max_bytes_per_sec).await;
            }
            stream.flush().await.ok();

            let head = read_http_head(&mut stream).await?;
            let mut resp_body = Vec::new();
            stream_http_body_to_writer(&mut stream, &head, &mut resp_body, None).await?;

            if !(200..300).contains(&head.status) {
                return Err(Self::map_http_error(
                    "/sync/genapply",
                    head.status,
                    &head.headers,
                    &resp_body,
                ));
            }

            let remote_mtime = head
                .headers
                .get("x-fmtime")
                .and_then(|v| v.trim().parse::<i64>().ok())
                .unwrap_or(mtime);
            Ok((remote_mtime, sent))
        })
    }

    fn download_file(
        &mut self,
        remote_full_path: &str,
        local_root_path: &str,
        local_full_path: &str,
        max_bytes_per_sec: Option<u64>,
    ) -> Result<(i64, u64), DomainError> {
        let norm_remote = normalize_remote_path(remote_full_path);
        let extra = [
            ("range", "bytes=0-".to_owned()),
            ("x-diffmd5", String::new()),
        ];
        let headers = self.build_sync_headers(&norm_remote, None, &extra)?;

        // Prepare atomic staging directory `<local_root>/.fnsync_temp_dir`
        let temp_dir = Path::new(local_root_path).join(".fnsync_temp_dir");
        fs::create_dir_all(&temp_dir)
            .map_err(|e| DomainError::FileSystem(format!("创建下载临时目录失败: {e}")))?;
        let tmp_name = format!(
            "dl_{}_{}.part",
            std::process::id(),
            rand::thread_rng().r#gen::<u64>()
        );
        let tmp_path = temp_dir.join(tmp_name);

        let host = self.host.clone();
        let port = self.port;
        let use_https = self.use_https;
        let trust_self_signed = self.trust_self_signed;
        let tmp_path_clone = tmp_path.clone();

        let result = self.rt.block_on(async move {
            let (mut stream, host_header) =
                connect_http_stream(&host, port, use_https, trust_self_signed).await?;
            let req_head =
                Self::format_http_request_head("/sync/gendiff", &host_header, &headers, 0);
            timeout(
                Duration::from_secs(TRANSFER_IO_TIMEOUT_SECS),
                stream.write_all(req_head.as_bytes()),
            )
            .await
            .map_err(|_| DomainError::Network("发送下载请求头超时".into()))?
            .map_err(|e| DomainError::Network(format!("发送下载请求头失败: {e}")))?;
            stream.flush().await.ok();

            let head = read_http_head(&mut stream).await?;
            let is_nodiff = head.status == 409
                && head
                    .headers
                    .get("x-result")
                    .map(|v| v.eq_ignore_ascii_case("nodiff"))
                    .unwrap_or(false);

            if !((200..300).contains(&head.status) || is_nodiff) {
                let mut err_body = Vec::new();
                let _ = stream_http_body_to_writer(&mut stream, &head, &mut err_body, None).await;
                return Err(Self::map_http_error(
                    "/sync/gendiff",
                    head.status,
                    &head.headers,
                    &err_body,
                ));
            }

            let mut out_file = File::create(&tmp_path_clone)
                .map_err(|e| DomainError::FileSystem(format!("创建临时下载文件失败: {e}")))?;
            let downloaded =
                stream_http_body_to_writer(&mut stream, &head, &mut out_file, max_bytes_per_sec)
                    .await?;
            out_file
                .flush()
                .map_err(|e| DomainError::FileSystem(format!("刷新下载文件失败: {e}")))?;
            drop(out_file);

            let remote_mtime = head
                .headers
                .get("x-fmtime")
                .and_then(|v| v.trim().parse::<i64>().ok())
                .unwrap_or(0);
            Ok((remote_mtime, downloaded))
        });

        let (remote_mtime, downloaded) = match result {
            Ok(v) => v,
            Err(e) => {
                let _ = fs::remove_file(&tmp_path);
                return Err(e);
            }
        };

        // Atomically move staged file into destination
        let dst = Path::new(local_full_path);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| DomainError::FileSystem(format!("创建目标目录失败: {e}")))?;
        }
        if let Err(_rename_err) = fs::rename(&tmp_path, dst) {
            // On Windows, fs::rename fails if destination already exists; replace cleanly
            if dst.exists() {
                let _ = fs::remove_file(dst);
            }
            if let Err(e2) = fs::rename(&tmp_path, dst) {
                // Cross-volume fallback: copy + remove temp
                if let Err(e3) = fs::copy(&tmp_path, dst) {
                    let _ = fs::remove_file(&tmp_path);
                    return Err(DomainError::FileSystem(format!(
                        "保存下载文件失败 ({e2}; {e3})"
                    )));
                }
                let _ = fs::remove_file(&tmp_path);
            }
        }

        Ok((remote_mtime, downloaded))
    }

    fn delete_path(&mut self, remote_full_path: &str) -> Result<(), DomainError> {
        let norm_target = normalize_remote_path(remote_full_path);
        let watch_override = if norm_target == self.watch_root {
            Some(parent_remote_path(&norm_target))
        } else {
            None
        };
        let (status, headers, body) = self.post_control(
            "/sync/delete",
            &norm_target,
            watch_override.as_deref(),
            &[],
        )?;
        if (200..300).contains(&status) || status == 404 {
            Ok(())
        } else {
            Err(Self::map_http_error("/sync/delete", status, &headers, &body))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let mut b = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
    }

    fn encode_len_field(field_num: u64, payload: &[u8], out: &mut Vec<u8>) {
        encode_varint((field_num << 3) | 2, out);
        encode_varint(payload.len() as u64, out);
        out.extend_from_slice(payload);
    }

    fn encode_varint_field(field_num: u64, val: u64, out: &mut Vec<u8>) {
        encode_varint(field_num << 3, out);
        encode_varint(val, out);
    }

    #[test]
    fn decodes_nested_travel_node_protobuf() {
        // File: /vol1/1000/root/sub/hello.txt (size 12, ctime 1700000000, mtime 1700000001)
        let mut file_pb = Vec::new();
        encode_varint_field(1, 1700000000, &mut file_pb);
        encode_varint_field(2, 1700000001, &mut file_pb);
        encode_varint_field(3, 12, &mut file_pb);
        encode_len_field(4, b"/vol1/1000/root/sub/hello.txt", &mut file_pb);
        let mut file_node = Vec::new();
        encode_len_field(1, &file_pb, &mut file_node);

        // Subdir: /vol1/1000/root/sub
        let mut sub_dir_pb = Vec::new();
        encode_len_field(1, b"/vol1/1000/root/sub", &mut sub_dir_pb);
        encode_len_field(2, &file_node, &mut sub_dir_pb);
        encode_varint_field(3, 1700000001, &mut sub_dir_pb);
        let mut sub_dir_node = Vec::new();
        encode_len_field(2, &sub_dir_pb, &mut sub_dir_node);

        // Root dir: /vol1/1000/root
        let mut root_dir_pb = Vec::new();
        encode_len_field(1, b"/vol1/1000/root", &mut root_dir_pb);
        encode_len_field(2, &sub_dir_node, &mut root_dir_pb);
        encode_varint_field(3, 1700000002, &mut root_dir_pb);
        let mut root_node = Vec::new();
        encode_len_field(2, &root_dir_pb, &mut root_node);

        let mut entries = Vec::new();
        decode_travel_node(&root_node, "/vol1/1000/root", &mut entries).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].rel_path, "sub");
        assert!(entries[0].is_dir);
        assert_eq!(entries[1].rel_path, "sub/hello.txt");
        assert!(!entries[1].is_dir);
        assert_eq!(entries[1].size, 12);
        assert_eq!(entries[1].mtime, 1700000001);
    }
}
