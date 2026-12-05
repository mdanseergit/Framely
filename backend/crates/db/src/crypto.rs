use base64::{engine::general_purpose::STANDARD as B64, Engine};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

fn resolve_master_key() -> [u8; 32] {
    if let Ok(k) = std::env::var("FRAMELY_SECRET_KEY") {
        if !k.trim().is_empty() {
            return Sha256::digest(k.as_bytes()).into();
        }
    }
    let key_path = std::path::Path::new("data").join(".framely_secret");
    if let Ok(existing) = std::fs::read(&key_path) {
        if existing.len() >= 32 {
            let mut out = [0u8; 32];
            out.copy_from_slice(&existing[..32]);
            return out;
        }
    }
    let mut raw = Vec::with_capacity(32);
    raw.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    raw.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    let key: [u8; 32] = Sha256::digest(&raw).into();
    let _ = std::fs::create_dir_all("data");
    let _ = std::fs::write(&key_path, &key);
    key
}

/// Encrypt sensitive text (API keys / cookies.txt) using SHA-256 CTR + HMAC-SHA256.
pub fn encrypt_secret(plaintext: &str) -> String {
    let key = resolve_master_key();
    let nonce = *uuid::Uuid::new_v4().as_bytes();
    let input = plaintext.as_bytes();
    let mut cipher = Vec::with_capacity(input.len());

    for (idx, chunk) in input.chunks(32).enumerate() {
        let mut h = Sha256::new();
        h.update(&key);
        h.update(&nonce);
        h.update(&(idx as u64).to_le_bytes());
        let pad = h.finalize();
        for (i, b) in chunk.iter().enumerate() {
            cipher.push(b ^ pad[i]);
        }
    }

    let mut mac = <HmacSha256 as Mac>::new_from_slice(&key).expect("HMAC key");
    mac.update(&nonce);
    mac.update(&cipher);
    let tag = mac.finalize().into_bytes();

    format!(
        "v1:{}:{}:{}",
        B64.encode(nonce),
        B64.encode(cipher),
        B64.encode(tag)
    )
}

/// Decrypt a secret produced by `encrypt_secret`. Returns None on invalid MAC or format.
pub fn decrypt_secret(encoded: &str) -> Option<String> {
    let parts: Vec<&str> = encoded.split(':').collect();
    if parts.len() != 4 || parts[0] != "v1" {
        return None;
    }
    let nonce = B64.decode(parts[1]).ok()?;
    let cipher = B64.decode(parts[2]).ok()?;
    let tag = B64.decode(parts[3]).ok()?;
    let key = resolve_master_key();

    let mut mac = <HmacSha256 as Mac>::new_from_slice(&key).ok()?;
    mac.update(&nonce);
    mac.update(&cipher);
    mac.verify_slice(&tag).ok()?;

    let mut plain = Vec::with_capacity(cipher.len());
    for (idx, chunk) in cipher.chunks(32).enumerate() {
        let mut h = Sha256::new();
        h.update(&key);
        h.update(&nonce);
        h.update(&(idx as u64).to_le_bytes());
        let pad = h.finalize();
        for (i, b) in chunk.iter().enumerate() {
            plain.push(b ^ pad[i]);
        }
    }
    String::from_utf8(plain).ok()
}
