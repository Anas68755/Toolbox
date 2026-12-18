//! Security tools: password generator, text hash, UUID generator and the
//! encrypted Vault. The vault file format is byte-compatible with the
//! original: PBKDF2-HMAC-SHA256 key derivation, HMAC-SHA256-CTR keystream,
//! encrypt-then-MAC (`UVLT1H`), plus read support for the Fernet format
//! (`UVLT1F`) the Python app wrote when `cryptography` was installed.

use std::path::PathBuf;

use hmac::{Hmac, KeyInit, Mac};
use serde::Serialize;
use sha2::{Digest, Sha224, Sha256, Sha384, Sha512};

use crate::util::{secure_choose, secure_random_bytes};

type HmacSha256 = Hmac<Sha256>;

// ─── Password Generator ──────────────────────────────────────────────────────

pub const SYMBOLS: &str = "!@#$%^&*()-_=+[]{};:,.?/";
/// `string.punctuation` of the original's entropy estimate.
pub const PUNCTUATION: &str = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~";
const AMBIGUOUS: &str = "l1IO0o|`'\"";

#[derive(Debug, Serialize)]
pub struct PasswordReport {
    pub passwords: Vec<String>,
    pub bits: f64,
    pub level: &'static str,
    pub pool: usize,
}

/// Eight passwords from the selected pools (OS entropy, like SystemRandom).
pub fn generate_passwords(
    length: usize,
    lower: bool,
    upper: bool,
    digits: bool,
    symbols: bool,
    no_ambiguous: bool,
) -> Result<PasswordReport, String> {
    let length = length.clamp(1, 128);
    let mut pool = String::new();
    if lower {
        pool.push_str("abcdefghijklmnopqrstuvwxyz");
    }
    if upper {
        pool.push_str("ABCDEFGHIJKLMNOPQRSTUVWXYZ");
    }
    if digits {
        pool.push_str("0123456789");
    }
    if symbols {
        pool.push_str(SYMBOLS);
    }
    if no_ambiguous {
        pool = pool.chars().filter(|c| !AMBIGUOUS.contains(*c)).collect();
    }
    if pool.is_empty() {
        return Err("select at least one set".into());
    }
    let pool_chars: Vec<char> = pool.chars().collect();
    let mut passwords = Vec::with_capacity(8);
    for _ in 0..8 {
        let pw: String = (0..length)
            .map(|_| secure_choose(&pool_chars))
            .collect();
        passwords.push(pw);
    }
    let bits = entropy_bits(&passwords[0]);
    let level = if bits < 40.0 {
        "very weak"
    } else if bits < 60.0 {
        "weak"
    } else if bits < 80.0 {
        "good"
    } else if bits < 110.0 {
        "strong"
    } else {
        "excellent"
    };
    Ok(PasswordReport { passwords, bits, level, pool: pool_chars.len() })
}

/// The original's estimate: pool size from the character classes that occur,
/// bits = length · log2(pool). Non-ASCII adds 100.
pub fn entropy_bits(pw: &str) -> f64 {
    let mut pool = 0usize;
    if pw.chars().any(|c| c.is_lowercase()) {
        pool += 26;
    }
    if pw.chars().any(|c| c.is_uppercase()) {
        pool += 26;
    }
    if pw.chars().any(|c| c.is_ascii_digit()) {
        pool += 10;
    }
    if pw.chars().any(|c| PUNCTUATION.contains(c)) {
        pool += PUNCTUATION.len();
    }
    if pw.chars().any(|c| (c as u32) > 127) {
        pool += 100;
    }
    if pool == 0 {
        0.0
    } else {
        (pw.chars().count() as f64 * (pool as f64).log2() * 10.0).round() / 10.0
    }
}

// ─── Text Hash ───────────────────────────────────────────────────────────────

/// CRC-32 (IEEE 802.3, reflected, like `binascii.crc32`).
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for byte in data {
        crc ^= *byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// All digests of the Text Hash tool, in the original's order.
pub fn hash_text(text: &str) -> String {
    let data = text.trim_end_matches('\n');
    let mut lines = Vec::new();
    for (name, digest) in [
        ("md5", hex_digest(data, Algo::Md5)),
        ("sha1", hex_digest(data, Algo::Sha1)),
        ("sha224", hex_digest(data, Algo::Sha224)),
        ("sha256", hex_digest(data, Algo::Sha256)),
        ("sha384", hex_digest(data, Algo::Sha384)),
        ("sha512", hex_digest(data, Algo::Sha512)),
    ] {
        lines.push(format!(" {name:<8}: {digest}"));
    }
    lines.push(format!(" {:<8}: {:08x}", "crc-ish", crc32(data.as_bytes())));
    lines.join("\n")
}

enum Algo {
    Md5,
    Sha1,
    Sha224,
    Sha256,
    Sha384,
    Sha512,
}

fn hex_digest(text: &str, algo: Algo) -> String {
    use md5::Md5;
    use sha1::Sha1;
    let bytes = text.as_bytes();
    match algo {
        Algo::Md5 => hex::encode(HashAdapter::<Md5>::digest(bytes)),
        Algo::Sha1 => hex::encode(HashAdapter::<Sha1>::digest(bytes)),
        Algo::Sha224 => hex::encode(Sha224::digest(bytes)),
        Algo::Sha256 => hex::encode(Sha256::digest(bytes)),
        Algo::Sha384 => hex::encode(Sha384::digest(bytes)),
        Algo::Sha512 => hex::encode(Sha512::digest(bytes)),
    }
}

/// Small adapter so md5/sha1 (both implementing `Digest`) fit one call site.
struct HashAdapter<D: Digest>(D);

impl<D: Digest> HashAdapter<D> {
    fn digest(bytes: &[u8]) -> Vec<u8> {
        let mut hasher = D::new();
        hasher.update(bytes);
        hasher.finalize().to_vec()
    }
}

// ─── UUID Generator ──────────────────────────────────────────────────────────

pub const UUID_KINDS: [&str; 4] = ["uuid4 (random)", "uuid1 (time)", "uuid5 (name)", "ULID-like"];

/// Generate UUIDs in one of the original's four modes, 1–500 at a time.
pub fn generate_uuids(kind: &str, name: &str, count: usize) -> Result<Vec<String>, String> {
    let count = count.clamp(1, 500);
    let mut out = Vec::with_capacity(count);
    match kind {
        k if k.starts_with("uuid4") => {
            for _ in 0..count {
                out.push(uuid::Uuid::new_v4().to_string());
            }
        }
        k if k.starts_with("uuid1") => {
            let mut node = [0u8; 6];
            let _ = secure_random_bytes(&mut node);
            for _ in 0..count {
                out.push(uuid::Uuid::now_v1(&node).to_string());
            }
        }
        k if k.starts_with("uuid5") => {
            let name = if name.trim().is_empty() { "x" } else { name.trim() };
            let namespace = uuid::Uuid::NAMESPACE_DNS;
            for _ in 0..count {
                out.push(uuid::Uuid::new_v5(&namespace, name.as_bytes()).to_string());
            }
        }
        k if k.starts_with("ULID") => {
            for _ in 0..count {
                let ts = format!("{:012x}", chrono::Utc::now().timestamp_millis().max(0));
                let rest = &uuid::Uuid::new_v4().simple().to_string()[..14];
                out.push(format!("{}{}", ts.to_uppercase(), rest.to_uppercase()));
            }
        }
        other => return Err(format!("unknown kind: {other}")),
    }
    Ok(out)
}

// ─── Vault crypto ────────────────────────────────────────────────────────────

pub const VAULT_MAGIC_H: &[u8] = b"UVLT1H";
pub const VAULT_MAGIC_F: &[u8] = b"UVLT1F";
pub const VAULT_ITERS_H: u32 = 300_000;
const VAULT_EXT: &str = ".uvault";

/// keystream_i = HMAC-SHA256(key, iv || counter_be64), concatenated.
fn vault_keystream(key: &[u8], iv: &[u8], n: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(n + 32);
    let mut counter: u64 = 0;
    while out.len() < n {
        let mut mac = HmacSha256::new_from_slice(key).map_err(|e| e.to_string())?;
        mac.update(iv);
        mac.update(&counter.to_be_bytes());
        out.extend_from_slice(&mac.finalize().into_bytes());
        counter = counter.wrapping_add(1);
    }
    out.truncate(n);
    Ok(out)
}

fn pbkdf2_256(password: &str, salt: &[u8], iters: u32, len: usize) -> Result<Vec<u8>, String> {
    let mut out = vec![0u8; len];
    pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), salt, iters, &mut out);
    Ok(out)
}

/// Encrypt into the `UVLT1H` format: magic + iters + salt + iv + tag + body.
pub fn vault_encrypt(data: &[u8], password: &str, iters: Option<u32>) -> Result<Vec<u8>, String> {
    if password.is_empty() {
        return Err("empty password".into());
    }
    let iters = iters.unwrap_or(VAULT_ITERS_H);
    let mut salt = [0u8; 16];
    let mut iv = [0u8; 16];
    secure_random_bytes(&mut salt)?;
    secure_random_bytes(&mut iv)?;
    let km = pbkdf2_256(password, &salt, iters, 64)?;
    let (k_enc, k_mac) = km.split_at(32);
    let keystream = vault_keystream(k_enc, &iv, data.len())?;
    let body: Vec<u8> = data.iter().zip(keystream.iter()).map(|(a, b)| a ^ b).collect();
    let mut mac = HmacSha256::new_from_slice(k_mac).map_err(|e| e.to_string())?;
    mac.update(&salt);
    mac.update(&iv);
    mac.update(&body);
    let tag = mac.finalize().into_bytes();

    let mut blob = Vec::with_capacity(VAULT_MAGIC_H.len() + 4 + 16 + 16 + 32 + data.len());
    blob.extend_from_slice(VAULT_MAGIC_H);
    blob.extend_from_slice(&iters.to_be_bytes());
    blob.extend_from_slice(&salt);
    blob.extend_from_slice(&iv);
    blob.extend_from_slice(&tag);
    blob.extend_from_slice(&body);
    Ok(blob)
}

/// Decrypt either vault format; the error string distinguishes a wrong
/// master password from a corrupted or foreign file, like the original.
pub fn vault_decrypt(blob: &[u8], password: &str) -> Result<Vec<u8>, String> {
    if password.is_empty() {
        return Err("empty password".into());
    }
    if blob.starts_with(VAULT_MAGIC_H) {
        let off = VAULT_MAGIC_H.len();
        if blob.len() < off + 4 + 16 + 16 + 32 {
            return Err("corrupted vault file".into());
        }
        let iters = u32::from_be_bytes(blob[off..off + 4].try_into().unwrap());
        if !(1000..=20_000_000).contains(&iters) {
            return Err("corrupted vault file".into());
        }
        let salt = &blob[off + 4..off + 20];
        let iv = &blob[off + 20..off + 36];
        let tag = &blob[off + 36..off + 68];
        let body = &blob[off + 68..];
        let km = pbkdf2_256(password, salt, iters, 64)?;
        let (k_enc, k_mac) = km.split_at(32);
        let mut mac = HmacSha256::new_from_slice(k_mac).map_err(|e| e.to_string())?;
        mac.update(salt);
        mac.update(iv);
        mac.update(body);
        mac.verify_slice(tag).map_err(|_| "wrong master password".to_string())?;
        let keystream = vault_keystream(k_enc, iv, body.len())?;
        return Ok(body.iter().zip(keystream.iter()).map(|(a, b)| a ^ b).collect());
    }
    if blob.starts_with(VAULT_MAGIC_F) {
        // Fernet format: AES-128-CBC + HMAC over version||ts||iv||ciphertext.
        let off = VAULT_MAGIC_F.len();
        if blob.len() < off + 24 {
            return Err("corrupted vault file".into());
        }
        let iters = u32::from_be_bytes(blob[off..off + 4].try_into().unwrap());
        if !(1000..=20_000_000).contains(&iters) {
            return Err("corrupted vault file".into());
        }
        let salt = &blob[off + 4..off + 20];
        let tlen = u32::from_be_bytes(blob[off + 20..off + 24].try_into().unwrap()) as usize;
        if tlen == 0 || blob.len() < off + 24 + tlen {
            return Err("corrupted vault file".into());
        }
        let token = &blob[off + 24..off + 24 + tlen];
        let key = pbkdf2_256(password, salt, iters, 32)?;
        return fernet_decrypt(token, &key);
    }
    Err("not a vault file".into())
}

/// Decode a Fernet token with the 32-byte key derived above.
fn fernet_decrypt(token: &[u8], key: &[u8]) -> Result<Vec<u8>, String> {
    use aes::cipher::{block_padding::Pkcs7, BlockModeDecrypt, KeyIvInit};
    use base64::Engine as _;

    let raw = base64::engine::general_purpose::URL_SAFE
        .decode(token)
        .map_err(|_| "wrong master password".to_string())?;
    if raw.len() < 57 || raw[0] != 0x80 || (raw.len() - 57) % 16 != 0 {
        return Err("corrupted vault file".into());
    }
    let body_len = raw.len() - 57;
    let iv = &raw[9..25];
    let ciphertext = &raw[25..25 + body_len];
    let mac_bytes = &raw[25 + body_len..];
    let mut mac = HmacSha256::new_from_slice(&key[..16]).map_err(|e| e.to_string())?;
    mac.update(&raw[..25 + body_len]);
    mac.verify_slice(mac_bytes).map_err(|_| "wrong master password".to_string())?;

    let plaintext = cbc::Decryptor::<aes::Aes128>::new_from_slices(&key[16..32], iv)
        .map_err(|_| "corrupted vault file".to_string())?
        .decrypt_padded_vec::<Pkcs7>(ciphertext)
        .map_err(|_| "corrupted vault file".to_string())?;
    Ok(plaintext)
}

// ─── Vault file store ────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VaultEntry {
    pub t: String,
    #[serde(default)]
    pub u: String,
    #[serde(default)]
    pub p: String,
    #[serde(default, rename = "url")]
    pub url: String,
    #[serde(default)]
    pub n: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultFile {
    pub entries: Vec<VaultEntry>,
}

/// The vault directory (`<data>/vaults`), names and atomic writes.
pub struct VaultStore {
    dir: PathBuf,
}

impl VaultStore {
    pub fn new(data_dir: &std::path::Path) -> Self {
        Self { dir: data_dir.join("vaults") }
    }

    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    /// The original sanitizes names to letters/digits/_/- and cuts at 40.
    pub fn sanitize_name(raw: &str) -> String {
        let mut name: String = raw
            .trim()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .take(40)
            .collect();
        name = name.trim_matches(|c| c == '_' || c == '-').to_string();
        name
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}{VAULT_EXT}"))
    }

    /// Vault names without the extension, sorted.
    pub fn list(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|f| f.ends_with(VAULT_EXT))
            .map(|f| f[..f.len() - VAULT_EXT.len()].to_string())
            .collect();
        names.sort();
        names
    }

    fn write_atomic(&self, name: &str, blob: &[u8]) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let fp = self.path(name);
        let tmp = self.dir.join(format!(".{name}.tmp"));
        std::fs::write(&tmp, blob).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &fp).map_err(|e| e.to_string())?;
        // Keep vault files readable by the owner only, like the settings file.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&fp, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    pub fn create(&self, raw_name: &str, password: &str) -> Result<String, String> {
        let name = Self::sanitize_name(raw_name);
        if name.is_empty() {
            return Err("Invalid vault name".into());
        }
        if password.len() < 4 {
            return Err("Password too short (min 4)".into());
        }
        if self.path(&name).exists() {
            return Err("Vault name exists".into());
        }
        let payload = VaultFile { entries: Vec::new() };
        let json = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
        let blob = vault_encrypt(json.as_bytes(), password, None)?;
        self.write_atomic(&name, &blob)?;
        Ok(name)
    }

    pub fn load(&self, name: &str, password: &str) -> Result<VaultFile, String> {
        let blob = std::fs::read(self.path(name)).map_err(|_| format!("Vault file: {name}"))?;
        let plain = vault_decrypt(&blob, password)?;
        let file: VaultFile = serde_json::from_slice(&plain)
            .map_err(|_| "Vault corrupted".to_string())?;
        Ok(file)
    }

    pub fn save(&self, name: &str, password: &str, entries: &[VaultEntry]) -> Result<(), String> {
        let payload = VaultFile { entries: entries.to_vec() };
        let json = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
        let blob = vault_encrypt(json.as_bytes(), password, None)?;
        self.write_atomic(name, &blob)
    }

    pub fn delete(&self, name: &str) -> Result<(), String> {
        std::fs::remove_file(self.path(name)).map_err(|e| e.to_string())
    }
}

use serde::Deserialize;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_report_and_entropy() {
        let report = generate_passwords(20, true, true, true, true, false).unwrap();
        assert_eq!(report.passwords.len(), 8);
        assert!(report.passwords.iter().all(|p| p.len() == 20));
        assert_eq!(report.pool, 26 + 26 + 10 + SYMBOLS.len());
        assert_eq!(report.bits, entropy_bits(&report.passwords[0]), "self-consistent estimate");
        assert!(report.bits > 125.0, "20 chars over an 86-char pool: {}", report.bits);
        assert!(matches!(report.level, "excellent" | "strong"));
        assert_eq!(entropy_bits("password"), 37.6, "8 lowercase chars over 26");
        assert_eq!(entropy_bits(""), 0.0);
        let weak = generate_passwords(6, true, false, false, false, false).unwrap();
        assert!((weak.bits - 28.2).abs() < 0.2, "{}", weak.bits);
        assert_eq!(weak.level, "very weak");
        assert!(generate_passwords(10, false, false, false, false, false)
            .unwrap_err()
            .contains("select at least one set"));
        let clean = generate_passwords(40, true, true, true, true, true).unwrap();
        assert!(clean.passwords.iter().all(|p| !p.chars().any(|c| AMBIGUOUS.contains(c))));
        assert_eq!(clean.pool, 80, "l, 1, I, O, 0 and o removed from the 86-char pool");
    }

    #[test]
    fn passwords_use_different_draws() {
        let a = generate_passwords(32, true, true, true, true, false).unwrap();
        let b = generate_passwords(32, true, true, true, true, false).unwrap();
        assert_ne!(a.passwords, b.passwords, "OS entropy must differ");
    }

    #[test]
    fn hash_text_lists_all_digests() {
        let report = hash_text("hello");
        for part in [
            "md5     : 5d41402abc4b2a76b9719d911017c592",
            "sha1    : aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d",
            "sha224  : ea09ae9cc6768c50fcee903ed054556e5bfc8347907f12598aa24193",
            "sha256  : 2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824",
            "sha384  : 59e1748777448c69de6b800d7a33bbfb9ff1b463e44354c3553bcdb9c666fa90125a3c79f90397bdf5f6a13de828684f",
            "sha512  : 9b71d224bd62f3785d96d46ad3ea3d73319bfbc2890caadae2dff72519673ca72323c3d99ba5c11d7c7acc6e14b8c5da0c4663475c2e5c3adef46f73bcdec043",
            "crc-ish : 3610a686",
        ] {
            assert!(report.contains(part), "missing [{part}]\n{report}");
        }
    }

    #[test]
    fn crc32_matches_binascii() {
        assert_eq!(crc32(b"hello"), 907060870);
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"The quick brown fox jumps over the lazy dog"), 0x414FA339);
    }

    #[test]
    fn uuid_kinds_and_limits() {
        let v4 = generate_uuids("uuid4 (random)", "", 3).unwrap();
        assert_eq!(v4.len(), 3);
        assert!(v4.iter().all(|s| s.matches('-').count() == 4));
        assert_ne!(v4[0], v4[1]);
        let v5 = generate_uuids("uuid5 (name)", "example.com", 2).unwrap();
        assert_eq!(v5[0], v5[1], "v5 is deterministic for the same name");
        assert_eq!(
            v5[0],
            uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_DNS, b"example.com").to_string()
        );
        let ulid = generate_uuids("ULID-like", "", 1).unwrap();
        assert_eq!(ulid[0].len(), 26, "12 hex timestamp + 14 hex random");
        assert!(ulid[0].chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()));
        let v1 = generate_uuids("uuid1 (time)", "", 2).unwrap();
        assert!(v1.iter().all(|s| s.matches('-').count() == 4));
        assert!(generate_uuids("nope", "", 1).is_err());
        assert_eq!(generate_uuids("uuid4", "", 0).unwrap().len(), 1, "clamped to >= 1");
        assert_eq!(generate_uuids("uuid4", "", 900).unwrap().len(), 500, "clamped to <= 500");
    }

    #[test]
    fn vault_round_trip() {
        let data = br#"{"entries":[{"t":"Site","u":"omar","p":"s3cret!","url":"https://x.test","n":"note"}]}"#;
        let blob = vault_encrypt(data, "master pw", Some(50_000)).unwrap();
        assert!(blob.starts_with(VAULT_MAGIC_H));
        assert_eq!(vault_decrypt(&blob, "master pw").unwrap(), data.to_vec());
        assert_eq!(
            vault_decrypt(&blob, "wrong").unwrap_err(),
            "wrong master password"
        );
        assert_eq!(vault_decrypt(&blob, "").unwrap_err(), "empty password");
        assert_eq!(vault_decrypt(b"nope", "x").unwrap_err(), "not a vault file");
        let mut tampered = blob.clone();
        tampered[70] ^= 1;
        assert_eq!(vault_decrypt(&tampered, "master pw").unwrap_err(), "wrong master password");
        let mut bad_iters = blob.clone();
        bad_iters[6..10].copy_from_slice(&5u32.to_be_bytes());
        assert_eq!(vault_decrypt(&bad_iters, "master pw").unwrap_err(), "corrupted vault file");
    }

    #[test]
    fn vault_uses_a_fresh_salt_and_iv_every_time() {
        let a = vault_encrypt(b"same", "pw", None).unwrap();
        let b = vault_encrypt(b"same", "pw", None).unwrap();
        assert_ne!(a, b, "salt and iv are random per encryption");
        assert_eq!(vault_decrypt(&a, "pw").unwrap(), b"same");
        assert_eq!(vault_decrypt(&b, "pw").unwrap(), b"same");
    }

    #[test]
    fn vault_store_crud_and_names() {
        let dir = tempfile::tempdir().unwrap();
        let store = VaultStore::new(dir.path());
        assert!(store.list().is_empty());
        let name = store.create("my secrets / 2026!", "master1").unwrap();
        assert_eq!(name, "my_secrets___2026", "sanitized like the original");
        assert_eq!(store.list(), vec![name.clone()]);

        let file = store.load(&name, "master1").unwrap();
        assert!(file.entries.is_empty());
        assert_eq!(store.load(&name, "wrong").unwrap_err(), "wrong master password");

        let entries = vec![VaultEntry {
            t: "Mail".into(),
            u: "omar".into(),
            p: "pw123".into(),
            url: "https://mail.test".into(),
            n: "work".into(),
        }];
        store.save(&name, "master1", &entries).unwrap();
        let file = store.load(&name, "master1").unwrap();
        assert_eq!(file.entries, entries);
        assert_eq!(file.entries[0].t, "Mail");

        assert!(store.create(&name, "other1").unwrap_err().contains("exists"));
        assert!(store.create("short", "abc").unwrap_err().contains("too short"));
        assert!(store.create("", "abcd").unwrap_err().contains("Invalid"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(store.path(&name)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "vault files are owner-only");
        }
        store.delete(&name).unwrap();
        assert!(store.list().is_empty());
    }

    #[test]
    fn vault_entry_keys_match_the_python_dict() {
        let entry = VaultEntry { t: "T".into(), u: "U".into(), p: "P".into(), url: "L".into(), n: "N".into() };
        let json = serde_json::to_string(&entry).unwrap();
        assert_eq!(json, r#"{"t":"T","u":"U","p":"P","url":"L","n":"N"}"#);
        let parsed: VaultEntry = serde_json::from_str(r#"{"t":"T"}"#").unwrap();
        assert!(parsed.u.is_empty(), "missing fields default to empty");
    }
}
