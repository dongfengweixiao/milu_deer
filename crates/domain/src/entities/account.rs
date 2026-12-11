use crate::errors::DomainError;

pub const FNOS_DEFAULT_HTTP_PORT: u16 = 5666;
pub const FNOS_DEFAULT_HTTPS_PORT: u16 = 5667;
pub const TEAM_FOLDER_SEGMENT: &str = "@team";

/// Connection strategy matching fn-sync-client and leaping_tiger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionType {
    Lan,
    Ip,
    Domain,
    FnConnect,
}

impl ConnectionType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Lan => "lan",
            Self::Ip => "ip",
            Self::Domain => "domain",
            Self::FnConnect => "fnconnect",
        }
    }

    pub fn from_str_lossy(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "lan" => Self::Lan,
            "domain" => Self::Domain,
            "fnconnect" | "fn_connect" | "fnid" | "fn_id" => Self::FnConnect,
            _ => Self::Ip,
        }
    }
}

/// Parsed fnOS server address adhering to the 5 observed address forms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressSpec {
    pub raw: String,
    pub host: String,
    pub port: u16,
    pub use_https: bool,
    pub conn_type: ConnectionType,
    pub fn_id: Option<String>,
}

/// Returns true if `host` is a private/RFC1918/loopback/link-local IPv4 or ULA IPv6 literal.
pub fn is_private_host(host: &str) -> bool {
    let clean = host.trim().trim_matches(['[', ']']);
    if clean.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if let Ok(v4) = clean.parse::<std::net::Ipv4Addr>() {
        return v4.is_private() || v4.is_loopback() || v4.is_link_local();
    }
    if let Ok(v6) = clean.parse::<std::net::Ipv6Addr>() {
        let seg0 = v6.segments()[0];
        return v6.is_loopback() || (seg0 & 0xfe00) == 0xfc00 || (seg0 & 0xffc0) == 0xfe80;
    }
    false
}

/// Parses an address input (IP, IP:port, Domain, Domain:port, URL, or FN-ID) into an `AddressSpec`.
pub fn parse_fnos_address(input: &str, prefer_https: bool) -> Result<AddressSpec, DomainError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(DomainError::Validation("地址不能为空".into()));
    }

    let (scheme_https, remainder) = if let Some(rest) = trimmed.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        (false, rest)
    } else if let Some(rest) = trimmed.strip_prefix("wss://") {
        (true, rest)
    } else if let Some(rest) = trimmed.strip_prefix("ws://") {
        (false, rest)
    } else {
        (prefer_https, trimmed)
    };

    let authority = remainder.split('/').next().unwrap_or("").trim();
    if authority.is_empty() {
        return Err(DomainError::Validation("地址格式无效".into()));
    }

    // Parse bracketed IPv6: [::1] or [::1]:5666
    if authority.starts_with('[') {
        let Some(end_bracket) = authority.find(']') else {
            return Err(DomainError::Validation(
                "IPv6 地址格式无效：缺少右中括号".into(),
            ));
        };
        let host = &authority[1..end_bracket];
        if host.parse::<std::net::Ipv6Addr>().is_err() {
            return Err(DomainError::Validation(
                "IP 地址格式无效，支持 IPv4 和 IPv6".into(),
            ));
        }
        let after = &authority[end_bracket + 1..];
        let port = if after.is_empty() {
            if scheme_https {
                FNOS_DEFAULT_HTTPS_PORT
            } else {
                FNOS_DEFAULT_HTTP_PORT
            }
        } else if let Some(port_str) = after.strip_prefix(':') {
            port_str
                .parse::<u16>()
                .map_err(|_| DomainError::Validation("IPv6 地址格式有效，但端口无效".into()))?
        } else {
            return Err(DomainError::Validation("端口格式无效".into()));
        };
        let conn_type = if is_private_host(host) {
            ConnectionType::Lan
        } else {
            ConnectionType::Ip
        };
        return Ok(AddressSpec {
            raw: trimmed.to_owned(),
            host: host.to_owned(),
            port,
            use_https: scheme_https,
            conn_type,
            fn_id: None,
        });
    }

    // Bare IPv6 without brackets
    if authority.parse::<std::net::Ipv6Addr>().is_ok() {
        let conn_type = if is_private_host(authority) {
            ConnectionType::Lan
        } else {
            ConnectionType::Ip
        };
        return Ok(AddressSpec {
            raw: trimmed.to_owned(),
            host: authority.to_owned(),
            port: if scheme_https {
                FNOS_DEFAULT_HTTPS_PORT
            } else {
                FNOS_DEFAULT_HTTP_PORT
            },
            use_https: scheme_https,
            conn_type,
            fn_id: None,
        });
    }

    // Host[:port]
    let (host, explicit_port) = if let Some((h, p)) = authority.rsplit_once(':') {
        let port = p
            .parse::<u16>()
            .map_err(|_| DomainError::Validation("端口格式无效".into()))?;
        (h.trim(), Some(port))
    } else {
        (authority, None)
    };

    if host.is_empty() {
        return Err(DomainError::Validation("地址不能为空".into()));
    }

    if host.parse::<std::net::Ipv4Addr>().is_ok() || host.eq_ignore_ascii_case("localhost") {
        let port = explicit_port.unwrap_or(if scheme_https {
            FNOS_DEFAULT_HTTPS_PORT
        } else {
            FNOS_DEFAULT_HTTP_PORT
        });
        let conn_type = if is_private_host(host) {
            ConnectionType::Lan
        } else {
            ConnectionType::Ip
        };
        return Ok(AddressSpec {
            raw: trimmed.to_owned(),
            host: host.to_owned(),
            port,
            use_https: scheme_https,
            conn_type,
            fn_id: None,
        });
    }

    // Domain vs FN-ID: domains contain '.'
    if host.contains('.') {
        let port = explicit_port.unwrap_or(if scheme_https { 443 } else { 80 });
        return Ok(AddressSpec {
            raw: trimmed.to_owned(),
            host: host.to_owned(),
            port,
            use_https: scheme_https,
            conn_type: ConnectionType::Domain,
            fn_id: None,
        });
    }

    // Otherwise treat as FN-ID (e.g. "deehynas-arm")
    if explicit_port.is_some() {
        return Err(DomainError::Validation(
            "FN ID 连接方式无需填写端口".into(),
        ));
    }
    Ok(AddressSpec {
        raw: trimmed.to_owned(),
        host: format!("{host}.fnos.net"),
        port: 443,
        use_https: true,
        conn_type: ConnectionType::FnConnect,
        fn_id: Some(host.to_owned()),
    })
}

/// Live server probe result from `/trimfn`, `/fn-sync/`, and `/sync/comm`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NasServerProbe {
    pub address: String,
    pub host: String,
    pub port: u16,
    pub use_https: bool,
    pub conn_type: ConnectionType,
    pub reachable: bool,
    pub sync_app_installed: bool,
    pub fn_id: Option<String>,
    pub os_edition: Option<String>,
    pub sync_server_version: Option<String>,
    pub message: String,
}

/// Persisted NAS account bound to a physical NAS (`nas_id` = `machineId`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NasAccount {
    pub id: u64,
    pub nas_id: String,
    pub uid: u64,
    pub nas_name: String,
    pub address: String,
    pub host: String,
    pub port: u16,
    pub use_https: bool,
    pub username: String,
    pub conn_type: ConnectionType,
    pub token: String,
    pub long_token: String,
    pub secret: String,
    pub back_id: String,
    pub fn_id: Option<String>,
    pub fnos_version: String,
    pub os_edition: String,
    pub sync_app_installed: bool,
    pub connected: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Discovered LAN NAS device from local subnet / mDNS scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredDevice {
    pub host: String,
    pub port: u16,
    pub fn_id: Option<String>,
    pub host_name: String,
    pub sync_app_installed: bool,
    pub latency_ms: u32,
}

/// Remote directory or file entry returned by `file.lsDir`, `file.ls`, or `file.team.lsDir`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteDirEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub mtime: i64,
    pub volume: u32,
    pub is_team: bool,
}

/// NAS storage pool info returned by `stor.listStor`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoragePoolInfo {
    pub name: String,
    pub mountpoint: String,
    pub fstype: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_five_fnos_address_forms() {
        let a1 = parse_fnos_address("192.168.10.156", false).unwrap();
        assert_eq!(a1.host, "192.168.10.156");
        assert_eq!(a1.port, 5666);
        assert_eq!(a1.conn_type, ConnectionType::Lan);

        let a2 = parse_fnos_address("192.168.10.156:5667", true).unwrap();
        assert_eq!(a2.port, 5667);
        assert!(a2.use_https);

        let a3 = parse_fnos_address("nas.example.com", true).unwrap();
        assert_eq!(a3.port, 443);
        assert_eq!(a3.conn_type, ConnectionType::Domain);

        let a4 = parse_fnos_address("nas.example.com:8443", true).unwrap();
        assert_eq!(a4.port, 8443);
        assert_eq!(a4.conn_type, ConnectionType::Domain);

        let a5 = parse_fnos_address("deehynas-arm", false).unwrap();
        assert_eq!(a5.fn_id.as_deref(), Some("deehynas-arm"));
        assert_eq!(a5.conn_type, ConnectionType::FnConnect);
        assert!(a5.use_https);
    }

    #[test]
    fn parses_http_url_from_env() {
        let spec = parse_fnos_address("http://192.168.10.156:5666", true).unwrap();
        assert_eq!(spec.host, "192.168.10.156");
        assert_eq!(spec.port, 5666);
        assert!(!spec.use_https);
        assert_eq!(spec.conn_type, ConnectionType::Lan);
    }
}
