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
use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce, UnboundKey};
use ring::agreement::{self, EphemeralPrivateKey, UnparsedPublicKey, X25519};
use ring::rand::SystemRandom;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

type Aes256CbcEnc = cbc::Encryptor<aes::Aes256>;
type Aes256CbcDec = cbc::Decryptor<aes::Aes256>;
type HmacSha256 = Hmac<Sha256>;

/// Decompiled from `fn-sync-client.exe` `0x140e1b044` & `0x140e1b0f0`.
pub const SYNC_SIGN_PREFIX: &str = "Fb93ZNftshbftT9143nbFtf8Md";
pub const SYNC_SIGN_HMAC_KEY: &[u8] = b"zF01TfcmzRhmcs3qlzk4zh36nC";
pub const SYNC_SIGN_NONCE_MIN: u64 = 10_000;
pub const SYNC_SIGN_NONCE_MAX: u64 = 100_000_000;

/// Decompiled pre-shared 32-byte ChaCha20-Poly1305 key from `fn-sync-client.exe`
/// (`0x1417bbbd0..0x1417bbd50`, `obfstr` helper `0x1417a4f10`).
pub const SYNC_ECDH_PSK: &[u8; 32] = b"Aef72m9S13^pOmz37PRh10INt2v0x#bn";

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

/// ChaCha20-Poly1305 cipher matching `fn-sync-client.exe` (`0x1417bd080` encrypt, `0x1417bbe80` decrypt):
/// Wire layout: `[0, 0, 0, 0, rand_nonce_8B] || ciphertext || poly1305_tag_16B` (minimum 28 bytes).
pub struct SyncAeadCipher {
    key: LessSafeKey,
}

impl SyncAeadCipher {
    pub fn from_psk() -> Result<Self, String> {
        Self::from_key(SYNC_ECDH_PSK)
    }

    pub fn from_key(key_bytes: &[u8]) -> Result<Self, String> {
        if key_bytes.len() != 32 {
            return Err(format!(
                "Invalid ChaCha20-Poly1305 key length: expected 32, got {}",
                key_bytes.len()
            ));
        }
        let unbound = UnboundKey::new(&CHACHA20_POLY1305, key_bytes)
            .map_err(|_| "Failed to initialize ChaCha20-Poly1305 key".to_owned())?;
        Ok(Self {
            key: LessSafeKey::new(unbound),
        })
    }

    pub fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce_bytes[4..12]);
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let mut in_out = plaintext.to_vec();
        self.key
            .seal_in_place_append_tag(nonce, Aad::empty(), &mut in_out)
            .map_err(|_| "ChaCha20-Poly1305 encrypt failed".to_owned())?;
        let mut out = Vec::with_capacity(12 + in_out.len());
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&in_out);
        Ok(out)
    }

    pub fn encrypt_base64(&self, plaintext: &[u8]) -> Result<String, String> {
        let ct = self.encrypt(plaintext)?;
        Ok(B64.encode(ct))
    }

    pub fn decrypt(&self, ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        if ciphertext.len() < 28 {
            return Err("Invalid ciphertext: too short".into());
        }
        let mut nonce_bytes = [0u8; 12];
        nonce_bytes.copy_from_slice(&ciphertext[..12]);
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let mut buf = ciphertext[12..].to_vec();
        let plain = self
            .key
            .open_in_place(nonce, Aad::empty(), &mut buf)
            .map_err(|_| "ChaCha20-Poly1305 decrypt failed".to_owned())?;
        Ok(plain.to_vec())
    }
}

/// Ephemeral X25519 keypair matching `fn-sync-client.exe` (`0x141851650` & `0x141852320`).
pub struct SyncX25519Keypair {
    private_key: EphemeralPrivateKey,
    public_bytes: [u8; 32],
}

impl SyncX25519Keypair {
    pub fn generate() -> Result<Self, String> {
        let rng = SystemRandom::new();
        let private_key = EphemeralPrivateKey::generate(&X25519, &rng)
            .map_err(|_| "Failed to generate X25519 private key".to_owned())?;
        let pub_key = private_key
            .compute_public_key()
            .map_err(|_| "Failed to compute X25519 public key".to_owned())?;
        let pub_slice = pub_key.as_ref();
        if pub_slice.len() != 32 {
            return Err("Unexpected X25519 public key length".into());
        }
        let mut public_bytes = [0u8; 32];
        public_bytes.copy_from_slice(pub_slice);
        Ok(Self {
            private_key,
            public_bytes,
        })
    }

    pub fn public_bytes(&self) -> &[u8; 32] {
        &self.public_bytes
    }

    /// Derives the raw 32-byte X25519 shared secret and constructs the session AEAD cipher.
    pub fn agree_session_cipher(self, server_pub_32: &[u8]) -> Result<SyncAeadCipher, String> {
        if server_pub_32.len() != 32 {
            return Err(format!(
                "Invalid server public key length: expected 32, got {}",
                server_pub_32.len()
            ));
        }
        let peer = UnparsedPublicKey::new(&X25519, server_pub_32);
        agreement::agree_ephemeral(self.private_key, &peer, |shared| {
            SyncAeadCipher::from_key(shared)
        })
        .map_err(|_| "X25519 key agreement failed".to_owned())?
    }
}

/// Generates a random RFC 4122 UUID v4 string (36 chars) for `x-sessionid` (`0x140d61976`).
pub fn generate_uuid_v4() -> String {
    let mut b = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13],
        b[14], b[15]
    )
}

/// Builds the `Authorization: Bearer <enc_b64>` header for `/sync/*` HTTP calls (`0x140b30936..0x140b30ae9`):
/// `magic_pt = nonce_u64.to_be_bytes() || tm_ms_u128.to_be_bytes() || x_file_b64.as_bytes()`
pub fn build_sync_http_auth_header(
    cipher: &SyncAeadCipher,
    nonce: u64,
    tm_ms: u128,
    x_file_b64: &str,
) -> Result<String, String> {
    let mut plain = Vec::with_capacity(24 + x_file_b64.len());
    plain.extend_from_slice(&nonce.to_be_bytes());
    plain.extend_from_slice(&tm_ms.to_be_bytes());
    plain.extend_from_slice(x_file_b64.as_bytes());
    let enc = cipher.encrypt_base64(&plain)?;
    Ok(format!("Bearer {enc}"))
}

/// Lightweight streaming RFC 1321 MD5 implementation for `x-checksum` headers (zero external crate).
struct Md5Hasher {
    state: [u32; 4],
    count: u64,
    buf: [u8; 64],
    buf_len: usize,
}

impl Md5Hasher {
    fn new() -> Self {
        Self {
            state: [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476],
            count: 0,
            buf: [0u8; 64],
            buf_len: 0,
        }
    }

    fn transform(state: &mut [u32; 4], block: &[u8; 64]) {
        const S: [u32; 64] = [
            7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14,
            20, 5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11,
            16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
        ];
        const K: [u32; 64] = [
            0xd76a_a478, 0xe8c7_b756, 0x2420_70db, 0xc1bd_ceee, 0xf57c_0faf, 0x4787_c62a,
            0xa830_4613, 0xfd46_9501, 0x6980_98d8, 0x8b44_f7af, 0xffff_5bb1, 0x895c_d7be,
            0x6b90_1122, 0xfd98_7193, 0xa679_438e, 0x49b4_0821, 0xf61e_2562, 0xc040_b340,
            0x265e_5a51, 0xe9b6_c7aa, 0xd62f_105d, 0x0244_1453, 0xd8a1_e681, 0xe7d3_fbc8,
            0x21e1_cde6, 0xc337_07d6, 0xf4d5_0d87, 0x455a_14ed, 0xa9e3_e905, 0xfcef_a3f8,
            0x676f_02d9, 0x8d2a_4c8a, 0xfffa_3942, 0x8771_f681, 0x6d9d_6122, 0xfde5_380c,
            0xa4be_ea44, 0x4bde_cfa9, 0xf6bb_4b60, 0xbebf_bc70, 0x289b_7ec6, 0xeaa1_27fa,
            0xd4ef_3085, 0x0488_1d05, 0xd9d4_d039, 0xe6db_99e5, 0x1fa2_7cf8, 0xc4ac_5665,
            0xf429_2244, 0x432a_ff97, 0xab94_23a7, 0xfc93_a039, 0x655b_59c3, 0x8f0c_cc92,
            0xffef_f47d, 0x8584_5dd1, 0x6fa8_7e4f, 0xfe2c_e6e0, 0xa301_4314, 0x4e08_11a1,
            0xf753_7e82, 0xbd3a_f235, 0x2ad7_d2bb, 0xeb86_d391,
        ];
        let mut m = [0u32; 16];
        for (i, chunk) in block.chunks_exact(4).enumerate() {
            m[i] = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        let [mut a, mut b, mut c, mut d] = *state;
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | (!b & d), i),
                16..=31 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = temp;
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.count = self.count.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let need = 64 - self.buf_len;
            let take = need.min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                Self::transform(&mut self.state, &block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            Self::transform(&mut self.state, &block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize_hex(mut self) -> String {
        let bit_len = self.count.wrapping_mul(8);
        let mut pad = [0u8; 64];
        pad[0] = 0x80;
        let pad_len = if self.buf_len < 56 {
            56 - self.buf_len
        } else {
            120 - self.buf_len
        };
        self.update(&pad[..pad_len]);
        self.update(&bit_len.to_le_bytes());
        let mut digest = [0u8; 16];
        for (i, w) in self.state.iter().enumerate() {
            digest[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        let mut out = String::with_capacity(32);
        for b in digest {
            out.push_str(&format!("{b:02x}"));
        }
        out
    }
}

pub fn md5_hex(data: &[u8]) -> String {
    let mut h = Md5Hasher::new();
    h.update(data);
    h.finalize_hex()
}

pub fn md5_file_hex(path: &Path) -> Result<(String, u64), String> {
    let mut file = File::open(path).map_err(|e| format!("打开文件失败: {e}"))?;
    let mut h = Md5Hasher::new();
    let mut buf = [0u8; 65536];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("读取文件失败: {e}"))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        total += n as u64;
    }
    Ok((h.finalize_hex(), total))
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

    #[test]
    fn md5_and_aead_roundtrip_match_rfc1321_and_sync_wire() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        let cipher = SyncAeadCipher::from_psk().unwrap();
        let ct = cipher.encrypt(b"hello fnos sync").unwrap();
        assert_eq!(ct[0..4], [0, 0, 0, 0]);
        assert_eq!(cipher.decrypt(&ct).unwrap(), b"hello fnos sync");

        let kp1 = SyncX25519Keypair::generate().unwrap();
        let kp2 = SyncX25519Keypair::generate().unwrap();
        let pub1 = *kp1.public_bytes();
        let pub2 = *kp2.public_bytes();
        let c1 = kp1.agree_session_cipher(&pub2).unwrap();
        let c2 = kp2.agree_session_cipher(&pub1).unwrap();
        let msg = c1.encrypt(b"shared secret ok").unwrap();
        assert_eq!(c2.decrypt(&msg).unwrap(), b"shared secret ok");
    }
}
