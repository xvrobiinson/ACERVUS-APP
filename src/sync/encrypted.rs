//! What a Google Drive copy is encrypted with (B3 Q9; the design and the
//! owner's decisions are in docs/B3-Q9-DRIVE-ENCRYPTION-DESIGN.md).
//!
//! - A **recovery code** per business: 128 random bits from Windows, shown
//!   once as 30 Crockford base32 characters in 6 groups of 5. The last 4 are a
//!   CRC-20 (x^20 + x^3 + 1) over the 128 bits and 2 zero bits; it catches any
//!   error within 20 bits in a row, so every wrong character and every two
//!   neighbours swapped, by construction.
//! - The **key**: HKDF-SHA256 of the code's bits, salt "acervus drive backup",
//!   info "v1|<business id>", 32 bytes for AES-256-GCM. Its **id** (info
//!   "id|v1|<business id>", 6 bytes) names it in each file without revealing
//!   it. One code gives each business its own key.
//! - **File format 1**: "ACVRBK01", the header's length (2 bytes, little
//!   endian), the header (JSON, within the first 4 KB), then AES-256-GCM of
//!   the books with its 16-byte tag. The magic, length and header are the
//!   associated data: changing any byte of the file makes it fail.
//!
//! The strength is the code's 128 bits; AES-256 adds no more than that.
//!
//! The code and key are cleared from memory when dropped. Best effort: the
//! working copies made while reading or showing a code, HKDF's internal key
//! and the cipher's key schedule are not.

use aes_gcm::aead::{AeadInPlace, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce, Tag};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use chrono::{DateTime, SecondsFormat, Utc};
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use super::vault;

/// The first 8 bytes of every encrypted copy.
pub const MAGIC: &[u8; 8] = b"ACVRBK01";
/// The largest books encrypted or opened, so memory stays bounded.
pub const MAX_PLAIN: usize = 512 * 1024 * 1024;
/// The header ends within this many bytes, so the newest copy in Drive
/// names its key from a small read.
pub const HEAD: usize = 4096;

const VERSION: u64 = 1;
const ALG: &str = "A256GCM";
const SALT: &[u8] = b"acervus drive backup";
const TAG: usize = 16;
const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CODE_CHARS: usize = 30;
/// The 128 secret bits and 2 zero bits that fill the 26th character.
const DATA_BITS: usize = 130;
/// x^20 + x^3 + 1, without its x^20.
const CRC_POLY: u32 = 0x9;
const CRC_MASK: u32 = 0xF_FFFF;

/// Overwrites secret bytes before their memory is given back.
pub(crate) fn wipe(bytes: &mut [u8]) {
    for b in bytes.iter_mut() {
        // SAFETY: `b` is a valid, aligned `&mut u8`; the write is volatile so
        // the compiler can't drop it as a dead store.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
}

/// A business's recovery code: what the Owner keeps away from the PC.
pub struct RecoveryCode([u8; 16]);

impl Drop for RecoveryCode {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

impl std::fmt::Debug for RecoveryCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RecoveryCode(..)")
    }
}

/// Why a typed recovery code was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeError {
    /// Not 30 characters (dashes and spaces aside).
    Length,
    /// A character that's not in the code's alphabet.
    Character,
    /// The check doesn't match: a typo.
    Check,
}

impl RecoveryCode {
    /// A new code, from Windows's random number generator.
    pub fn generate() -> Result<Self, String> {
        let mut secret = [0u8; 16];
        vault::random(&mut secret)?;
        Ok(Self(secret))
    }

    pub fn from_secret(secret: [u8; 16]) -> Self {
        Self(secret)
    }

    pub fn secret(&self) -> &[u8; 16] {
        &self.0
    }

    /// A code as typed: any case, with or without dashes or spaces; O reads
    /// as 0, and I and L as 1.
    pub fn parse(typed: &str) -> Result<Self, CodeError> {
        let mut values = [0u8; CODE_CHARS];
        let result = Self::read(typed, &mut values);
        wipe(&mut values);
        result
    }

    fn read(typed: &str, values: &mut [u8; CODE_CHARS]) -> Result<Self, CodeError> {
        let mut n = 0;
        for c in typed.chars().filter(|&c| c != '-' && !c.is_whitespace()) {
            let c = match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            };
            let value = CROCKFORD.iter().position(|&a| char::from(a) == c).ok_or(CodeError::Character)?;
            // One past the length is enough to know it's too long.
            *values.get_mut(n).ok_or(CodeError::Length)? = value as u8;
            n += 1;
        }
        if n != CODE_CHARS {
            return Err(CodeError::Length);
        }
        let bit = |i: usize| (values[i / 5] >> (4 - i % 5)) & 1 == 1;
        let data: Vec<bool> = (0..DATA_BITS).map(bit).collect();
        let check = (DATA_BITS..CODE_CHARS * 5).fold(0u32, |acc, i| (acc << 1) | u32::from(bit(i)));
        if crc20(&data) != check || data[128] || data[129] {
            return Err(CodeError::Check);
        }
        let mut code = Self([0u8; 16]);
        for (i, &b) in data[..128].iter().enumerate() {
            code.0[i / 8] |= u8::from(b) << (7 - i % 8);
        }
        Ok(code)
    }

    /// The 30 characters, check last.
    fn chars(&self) -> Vec<u8> {
        let mut bits: Vec<bool> = self.0.iter().flat_map(|b| (0..8).rev().map(move |i| (b >> i) & 1 == 1)).collect();
        bits.extend([false, false]);
        let crc = crc20(&bits);
        bits.extend((0..20).rev().map(|i| (crc >> i) & 1 == 1));
        bits.chunks(5).map(|c| CROCKFORD[c.iter().fold(0usize, |acc, &b| (acc << 1) | usize::from(b))]).collect()
    }

    /// The code to show the Owner: 6 groups of 5, joined by dashes. On
    /// purpose not `Display`, so it can't end up in a log by accident.
    pub fn shown(&self) -> String {
        (1..=6).map(|n| self.group(n)).collect::<Vec<_>>().join("-")
    }

    /// Group `n` (1 to 6), for asking the Owner to type it back.
    pub fn group(&self, n: usize) -> String {
        assert!((1..=6).contains(&n), "a code has 6 groups");
        self.chars()[(n - 1) * 5..n * 5].iter().map(|&c| char::from(c)).collect()
    }

    /// The key this code gives `business`'s copies.
    pub fn key(&self, business: &str) -> BackupKey {
        let hk = Hkdf::<Sha256>::new(Some(SALT), &self.0);
        let mut key = [0u8; 32];
        let mut id = [0u8; 6];
        hk.expand(format!("v1|{business}").as_bytes(), &mut key).expect("32 bytes is a valid HKDF-SHA256 length");
        hk.expand(format!("id|v1|{business}").as_bytes(), &mut id).expect("6 bytes is a valid HKDF-SHA256 length");
        BackupKey { key, id }
    }
}

/// The CRC-20 of `bits` (most significant first): the remainder of
/// bits · x^20 divided by x^20 + x^3 + 1.
fn crc20(bits: &[bool]) -> u32 {
    bits.iter().fold(0u32, |reg, &bit| {
        let top = (reg >> 19) & 1 == 1;
        let reg = (reg << 1) & CRC_MASK;
        if top != bit { reg ^ CRC_POLY } else { reg }
    })
}

/// One business's key, made from its recovery code.
pub struct BackupKey {
    key: [u8; 32],
    id: [u8; 6],
}

impl Drop for BackupKey {
    fn drop(&mut self) {
        wipe(&mut self.key);
    }
}

impl std::fmt::Debug for BackupKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "BackupKey {{ id: {} }}", self.id())
    }
}

impl BackupKey {
    /// The key's id, 12 hex characters: says which code a copy needs.
    pub fn id(&self) -> String {
        self.id.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[cfg(test)]
    pub(crate) fn bytes(&self) -> &[u8; 32] {
        &self.key
    }
}

/// What a copy's header says. All of it is authenticated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Header {
    pub v: u64,
    pub alg: String,
    pub key_id: String,
    pub business: String,
    /// When the copy was made (RFC 3339, UTC), not when it was downloaded.
    pub made: String,
    pub app: String,
    pub schema: i64,
    pub nonce: String,
}

/// About the books being encrypted, for the header.
pub struct Made {
    pub at: DateTime<Utc>,
    pub app: String,
    pub schema: i64,
}

/// An encrypted copy, ready for Drive. Only `encrypt` makes one.
pub struct Encrypted {
    bytes: Vec<u8>,
    header: Header,
}

impl Encrypted {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn header(&self) -> &Header {
        &self.header
    }
}

/// Why books weren't encrypted.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SealError {
    #[error("the books are over 512 MB")]
    TooLarge,
    #[error("the header doesn't fit in the first 4 KB")]
    Header,
    #[error("no random bytes from Windows: {0}")]
    Random(String),
}

/// Why a copy wasn't opened. The words are for the log; none names the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum OpenError {
    #[error("not an encrypted Acervus backup")]
    NotABackup,
    #[error("made by a newer version of Acervus")]
    Newer,
    #[error("over 512 MB")]
    TooLarge,
    #[error("a backup of another business")]
    OtherBusiness,
    #[error("made with another recovery key")]
    WrongKey,
    #[error("changed or damaged")]
    Damaged,
}

/// True for books (or a copy's contents) over 512 MB. Also for a caller to
/// check a Drive file's size before downloading it.
pub fn too_large(len: usize) -> bool {
    len > MAX_PLAIN
}

/// Encrypts `plain` (a business's books) with a fresh random nonce.
pub fn encrypt(key: &BackupKey, business: &str, plain: &[u8], made: &Made) -> Result<Encrypted, SealError> {
    let mut nonce = [0u8; 12];
    vault::random(&mut nonce).map_err(SealError::Random)?;
    seal(key, business, plain, made, nonce, MAX_PLAIN)
}

fn seal(key: &BackupKey, business: &str, plain: &[u8], made: &Made, nonce: [u8; 12], limit: usize) -> Result<Encrypted, SealError> {
    if plain.len() > limit {
        return Err(SealError::TooLarge);
    }
    let header = Header {
        v: VERSION,
        alg: ALG.into(),
        key_id: key.id(),
        business: business.into(),
        made: made.at.to_rfc3339_opts(SecondsFormat::Secs, true),
        app: made.app.clone(),
        schema: made.schema,
        nonce: B64.encode(nonce),
    };
    let json = serde_json::to_vec(&header).expect("a header always serializes");
    if 10 + json.len() > HEAD {
        return Err(SealError::Header);
    }
    let mut bytes = Vec::with_capacity(10 + json.len() + plain.len() + TAG);
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&(json.len() as u16).to_le_bytes());
    bytes.extend_from_slice(&json);
    bytes.extend_from_slice(plain);
    // In place, so the books are held twice at most (theirs and this copy).
    let (aad, body) = bytes.split_at_mut(10 + json.len());
    let cipher = Aes256Gcm::new_from_slice(&key.key).expect("a 32-byte key");
    // AES-GCM refuses only input far over MAX_PLAIN.
    let tag = cipher.encrypt_in_place_detached(Nonce::from_slice(&nonce), aad, body).map_err(|_| SealError::TooLarge)?;
    bytes.extend_from_slice(&tag);
    Ok(Encrypted { bytes, header })
}

/// The header of a copy, and where its ciphertext starts. Needs only the
/// first `HEAD` bytes.
fn frame(file: &[u8]) -> Result<(Header, usize), OpenError> {
    if file.len() < 10 || &file[..8] != MAGIC {
        return Err(OpenError::NotABackup);
    }
    let end = 10 + usize::from(u16::from_le_bytes([file[8], file[9]]));
    if end > HEAD || file.len() < end {
        return Err(OpenError::NotABackup);
    }
    let json: serde_json::Value = serde_json::from_slice(&file[10..end]).map_err(|_| OpenError::NotABackup)?;
    // The version first: a newer format may have other fields.
    match json.get("v").and_then(serde_json::Value::as_u64) {
        Some(VERSION) => {}
        Some(v) if v > VERSION => return Err(OpenError::Newer),
        _ => return Err(OpenError::NotABackup),
    }
    let header: Header = serde_json::from_value(json).map_err(|_| OpenError::NotABackup)?;
    if header.alg != ALG {
        return Err(OpenError::NotABackup);
    }
    Ok((header, end))
}

/// What a copy says about itself, before any key is needed: which business,
/// which key, when it was made. **Not yet authenticated:** anyone who can
/// write to the Drive folder can change it (a relabelled `made` sorts an old
/// copy first), so trust none of it until `decrypt` succeeds, and when the
/// newest copy fails, try the next. An old, genuine copy put back looks like
/// what it is: an old copy, with its real `made` once opened.
pub fn read_header(file: &[u8]) -> Result<Header, OpenError> {
    frame(file).map(|(header, _)| header)
}

/// Opens a copy of `business`'s books. A copy of another business is
/// refused before anything is decrypted, and so is one made with another key.
pub fn decrypt(key: &BackupKey, business: &str, file: &[u8]) -> Result<Vec<u8>, OpenError> {
    open(key, business, file, MAX_PLAIN)
}

fn open(key: &BackupKey, business: &str, file: &[u8], limit: usize) -> Result<Vec<u8>, OpenError> {
    let (header, end) = frame(file)?;
    if header.business != business {
        return Err(OpenError::OtherBusiness);
    }
    if header.key_id != key.id() {
        return Err(OpenError::WrongKey);
    }
    let nonce = B64.decode(&header.nonce).ok().filter(|n| n.len() == 12).ok_or(OpenError::NotABackup)?;
    let body = &file[end..];
    if body.len() < TAG {
        return Err(OpenError::Damaged);
    }
    if body.len() - TAG > limit {
        return Err(OpenError::TooLarge);
    }
    let (ciphertext, tag) = body.split_at(body.len() - TAG);
    let mut plain = ciphertext.to_vec();
    let cipher = Aes256Gcm::new_from_slice(&key.key).expect("a 32-byte key");
    match cipher.decrypt_in_place_detached(Nonce::from_slice(&nonce), &file[..end], &mut plain, Tag::from_slice(tag)) {
        Ok(()) => Ok(plain),
        Err(_) => {
            // Never handed out, but cleared all the same.
            wipe(&mut plain);
            Err(OpenError::Damaged)
        }
    }
}

#[cfg(test)]
#[path = "tests_encrypted.rs"]
mod tests;
