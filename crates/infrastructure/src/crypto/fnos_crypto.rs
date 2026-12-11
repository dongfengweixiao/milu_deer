//! fnOS & 飞牛同步 cryptography:
//! - RSAES-PKCS1-v1_5 + AES-256-CBC-PKCS7 hybrid login (shared with leaping_tiger)
//! - HMAC-SHA256 authenticated WebSocket RPC frame signing
//! - Decompiled 飞牛同步 `/sync/*` `x-sign` HMAC-SHA256 signing (`0x140e1b011..0x140e1b997`)
//! - FN Connect directory API `authx` (MD5) & `fn-sign` (SHA-256) signing

use aes::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use hmac::{Hmac, Mac};
use num_bigint::BigUint;
use rand::{Rng, RngCore};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

type Aes256CbcEnc = cbc::Encryptor<aes::Aes256>;
type Aes256CbcDec = cbc::Decryptor<aes::Aes256>;
type HmacSha256 = Hmac<Sha256>;

/// Decompiled from `fn-sync-client.exe` `0x140e1b044` & `0x140e1b0f0`.
pub const SYNC_SIGN_PREFIX: &str = "Fb93ZNftshbftT9143nbFtf8Md";
pub const SYNC_SIGN_HMAC_KEY: &[u8] = b"zF01TfcmzRhmcs3qlzk4zh36nC";
pub const SYNC_SIGN_NONCE_MIN: u64 = 10_000;
pub const SYNC_SIGN_NONCE_MAX: u64 = 100_000_000;

pub struct EncryptedSessionPayload {
    pub aes_key: [u8; 32],
    pub iv: [u8; 16],
    pub envelope_json: String,
}

#[derive(Debug, Serialize)]
struct EncryptedEnvelope {
    req: &'static str,
    iv: String,
    rsa: String,
    aes: String,
}

fn read_der_tlv(input: &[u8]) -> Result<(u8, &[u8], &[u8]), String> {
    if input.len() < 2 {
        return Err("DER truncated".into());
    }
    let tag = input[0];
    let len_byte = input[1];
    let (len, header_len) = if len_byte & 0x80 == 0 {
        (len_byte as usize, 2usize)
    } else {
        let count = (len_byte & 0x7f) as usize;
        if count == 0 || count > 4 || input.len() < 2 + count {
            return Err("Invalid DER length".into());
        }
        let mut len = 0usize;
        for &b in &input[2..2 + count] {
            len = (len << 8) | (b as usize);
        }
        (len, 2 + count)
    };
    if input.len() < header_len + len {
        return Err("DER payload truncated".into());
    }
    Ok((
        tag,
        &input[header_len..header_len + len],
        &input[header_len + len..],
    ))
}

pub fn parse_rsa_public_key_pem(pem: &str) -> Result<(BigUint, BigUint, usize), String> {
    let b64: String = pem
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("-----"))
        .collect();
    let der = B64
        .decode(b64.as_bytes())
        .map_err(|e| format!("Invalid PEM base64: {e}"))?;

    let (tag, seq, _) = read_der_tlv(&der)?;
    if tag != 0x30 {
        return Err("Expected outer DER SEQUENCE".into());
    }

    let (first_tag, first_val, rest) = read_der_tlv(seq)?;
    let (n_bytes, e_bytes) = if first_tag == 0x02 {
        let (e_tag, e_val, _) = read_der_tlv(rest)?;
        if e_tag != 0x02 {
            return Err("Expected RSA exponent INTEGER".into());
        }
        (first_val, e_val)
    } else if first_tag == 0x30 {
        let (bit_tag, bit_val, _) = read_der_tlv(rest)?;
        if bit_tag != 0x03 || bit_val.is_empty() {
            return Err("Expected SPKI BIT STRING".into());
        }
        let inner = &bit_val[1..];
        let (inner_tag, inner_seq, _) = read_der_tlv(inner)?;
        if inner_tag != 0x30 {
            return Err("Expected inner RSAPublicKey SEQUENCE".into());
        }
        let (n_tag, n_val, inner_rest) = read_der_tlv(inner_seq)?;
        let (e_tag, e_val, _) = read_der_tlv(inner_rest)?;
        if n_tag != 0x02 || e_tag != 0x02 {
            return Err("Expected RSA modulus/exponent INTEGERs".into());
        }
        (n_val, e_val)
    } else {
        return Err("Unrecognized RSA DER structure".into());
    };

    let n = BigUint::from_bytes_be(n_bytes);
    let e = BigUint::from_bytes_be(e_bytes);
    let key_bytes = n.bits().div_ceil(8) as usize;
    if key_bytes < 64 {
        return Err("RSA key too short".into());
    }
    Ok((n, e, key_bytes))
}

pub fn rsa_encrypt_pkcs1v15(pem: &str, plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let (n, e, k) = parse_rsa_public_key_pem(pem)?;
    if plaintext.len() + 11 > k {
        return Err("Message too long for RSA key".into());
    }
    let ps_len = k - plaintext.len() - 3;
    let mut em = Vec::with_capacity(k);
    em.push(0x00);
    em.push(0x02);
    let mut rng = rand::thread_rng();
    while em.len() < 2 + ps_len {
        let mut b = [0u8; 1];
        rng.fill_bytes(&mut b);
        if b[0] != 0 {
            em.push(b[0]);
        }
    }
    em.push(0x00);
    em.extend_from_slice(plaintext);

    let m = BigUint::from_bytes_be(&em);
    let c = m.modpow(&e, &n);
    let mut out = c.to_bytes_be();
    if out.len() < k {
        let mut padded = vec![0u8; k - out.len()];
        padded.extend_from_slice(&out);
        out = padded;
    }
    Ok(out)
}

pub fn encrypt_fnos_payload_with_session(
    rsa_pub_pem: &str,
    payload_json: &str,
) -> Result<EncryptedSessionPayload, String> {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut rng = rand::thread_rng();
    let mut aes_key = [0u8; 32];
    let mut raw = [0u8; 32];
    rng.fill_bytes(&mut raw);
    for (slot, b) in aes_key.iter_mut().zip(raw.iter()) {
        *slot = ALPHABET[(*b as usize) % ALPHABET.len()];
    }

    let mut iv = [0u8; 16];
    rng.fill_bytes(&mut iv);

    let rsa_cipher = rsa_encrypt_pkcs1v15(rsa_pub_pem, &aes_key)?;
    let msg = payload_json.as_bytes();
    let padded_len = (msg.len() / 16 + 1) * 16;
    let mut buf = vec![0u8; padded_len];
    buf[..msg.len()].copy_from_slice(msg);
    let aes_cipher = Aes256CbcEnc::new(&aes_key.into(), &iv.into())
        .encrypt_padded_mut::<Pkcs7>(&mut buf, msg.len())
        .map_err(|e| format!("AES padding error: {e}"))?
        .to_vec();

    let envelope = EncryptedEnvelope {
        req: "encrypted",
        iv: B64.encode(iv),
        rsa: B64.encode(rsa_cipher),
        aes: B64.encode(aes_cipher),
    };
    let envelope_json = serde_json::to_string(&envelope).map_err(|e| e.to_string())?;
    Ok(EncryptedSessionPayload {
        aes_key,
        iv,
        envelope_json,
    })
}

pub fn decrypt_fnos_secret(
    aes_key: &[u8; 32],
    iv: &[u8; 16],
    encrypted_secret_b64: &str,
) -> Result<String, String> {
    let mut buf = B64
        .decode(encrypted_secret_b64.trim().as_bytes())
        .map_err(|e| format!("Invalid secret base64: {e}"))?;
    let plain = Aes256CbcDec::new(aes_key.into(), iv.into())
        .decrypt_padded_mut::<Pkcs7>(&mut buf)
        .map_err(|e| format!("AES secret decrypt error: {e}"))?;
    Ok(B64.encode(plain))
}

pub fn sign_fnos_ws_frame(secret_b64: &str, payload_json: &str) -> String {
    if secret_b64.is_empty() {
        return payload_json.to_owned();
    }
    let key_bytes = B64
        .decode(secret_b64.as_bytes())
        .unwrap_or_else(|_| secret_b64.as_bytes().to_vec());
    let mut mac = HmacSha256::new_from_slice(&key_bytes).expect("HMAC accepts any key length");
    mac.update(payload_json.as_bytes());
    let sig = B64.encode(mac.finalize().into_bytes());
    format!("{sig}{payload_json}")
}

pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Computes the decompiled 飞牛同步 `x-sign` header (`0x140e1b011..0x140e1b997`):
/// `nonce={nonce}&timestamp={ts_ms}&sign={hex(HMAC-SHA256(KEY, "{PREFIX}_{path}_{nonce}_{ts_ms}_{sha256(action_or_body)}"))}`
pub fn build_sync_x_sign(path: &str, action_or_payload: &[u8]) -> String {
    let nonce: u64 = rand::thread_rng().gen_range(SYNC_SIGN_NONCE_MIN..SYNC_SIGN_NONCE_MAX);
    let ts_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    build_sync_x_sign_with(path, action_or_payload, nonce, ts_ms)
}

pub fn build_sync_x_sign_with(
    path: &str,
    action_or_payload: &[u8],
    nonce: u64,
    ts_ms: u64,
) -> String {
    let payload_hash = sha256_hex(action_or_payload);
    let msg = format!("{SYNC_SIGN_PREFIX}_{path}_{nonce}_{ts_ms}_{payload_hash}");
    let mut mac =
        HmacSha256::new_from_slice(SYNC_SIGN_HMAC_KEY).expect("HMAC accepts any key length");
    mac.update(msg.as_bytes());
    let bytes = mac.finalize().into_bytes();
    let mut hex_sig = String::with_capacity(64);
    for b in bytes {
        hex_sig.push_str(&format!("{b:02x}"));
    }
    format!("nonce={nonce}&timestamp={ts_ms}&sign={hex_sig}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_x_sign_matches_decompiled_format() {
        let header = build_sync_x_sign_with("/sync/comm", b"query_nas_os_edition", 123456, 1700000000000);
        assert!(header.starts_with("nonce=123456&timestamp=1700000000000&sign="));
        let sig = header.split("sign=").nth(1).unwrap();
        assert_eq!(sig.len(), 64);
    }
}
