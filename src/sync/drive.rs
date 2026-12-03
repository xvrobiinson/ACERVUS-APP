//! Backups to the person's own Google Drive (docs/DESKTOP-SYNC-PLAN.md in
//! the PWA repo, phase 4). The app asks only for `drive.file`: it can see
//! and change the files it made, nothing else in the Drive. Backups go into
//! one folder, "Acervus Finance backups". Each business's newest `KEEP`
//! copies stay; an older one goes to Drive's trash only once it is proven
//! made with the key in use, never deleted for good (the owner,
//! 2026-12-03). Copies made with another key stay until the Owner chooses.
//!
//! Only an encrypted copy (`sync::encrypted::Encrypted`) can be uploaded
//! (B3 Q9): `backup` takes nothing else. Its name is
//! `acervus-backup-<tag>-YYYY-MM-DD-HHMM.acvb`, the tag being 8 hex
//! characters of the business id's SHA-256, so each business's copies are
//! told apart without the id itself. Old plain copies
//! (`acervus-finance-backup-….db`) are never touched by the limit.
//!
//! The Google access token comes from the cloud (`auth::google_token`),
//! which keeps the refresh token. Plain blocking HTTPS calls, made off the
//! app's thread.

use crate::sync::encrypted::{BackupKey, Encrypted};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::i18n::t;
use crate::sync::auth::{GoogleToken, agent};

/// The one permission asked for: files this app creates.
pub const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";
/// The folder backups go into.
pub const FOLDER: &str = "Acervus Finance backups";
/// How many of a business's newest copies always stay in the folder; an
/// older one goes to Drive's trash only if proven made with the key in use.
pub const KEEP: usize = 30;
/// At most this many old copies are checked (each downloaded whole) and
/// moved per backup; the rest wait for the next one.
const RETIRE_AT_ONCE: usize = 1;
/// Every backup this app names starts with this and ends with `.db`; the
/// middle is the local date and time, `2026-10-01-1200`. Drive copies were
/// named so before they were encrypted; local backups still are.
pub const BACKUP_PREFIX: &str = "acervus-finance-backup-";
/// An encrypted Drive copy's name starts with this (B3 Q9).
pub const ENCRYPTED_PREFIX: &str = "acervus-backup-";
/// And ends with this.
pub const ENCRYPTED_SUFFIX: &str = ".acvb";

const API: &str = "https://www.googleapis.com/drive/v3";
const UPLOAD: &str = "https://www.googleapis.com/upload/drive/v3/files";
const FOLDER_TYPE: &str = "application/vnd.google-apps.folder";

/// Why a Drive backup failed, as a sentence for the person.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum DriveError {
    #[error(
        "{}",
        t(
            "No connection to Google Drive. The backup will be sent later.",
            "Sin conexión con Google Drive. La copia se enviará más tarde."
        )
    )]
    Offline,
    /// The permission was removed (in the Google account) or never given.
    #[error(
        "{}",
        t(
            "Google Drive isn't connected. Turn Drive backups on again.",
            "Google Drive no está conectado. Activa de nuevo las copias en Drive."
        )
    )]
    NotConnected,
    #[error(
        "{}",
        t("Your Google Drive is full. Free some space for the backups.", "Tu Google Drive está lleno. Libera espacio para las copias.")
    )]
    Full,
    #[error("{}: {reason}", t("Google Drive refused the backup", "Google Drive rechazó la copia"), reason = .0)]
    Refused(String),
}

/// What one upload did.
#[derive(Debug, PartialEq, Eq)]
pub struct Uploaded {
    /// The backups folder's id, to find it faster next time.
    pub folder: String,
    /// Older copies moved to Drive's trash to keep the newest `KEEP`.
    pub trashed: usize,
    /// Copies from before they were encrypted still in the folder (B3 Q9),
    /// if they could be counted.
    pub plain: Option<usize>,
}

/// Uploads an encrypted copy, named for its business and the local time,
/// then moves that business's oldest copies made with `key` beyond `KEEP`
/// to Drive's trash. `folder` is the folder id from last time, if any.
pub fn backup(token: &GoogleToken, copy: &Encrypted, key: &BackupKey, folder: Option<&str>) -> Result<Uploaded, DriveError> {
    if !token.has(SCOPE) {
        return Err(DriveError::NotConnected);
    }
    let business = &copy.header().business;
    let name = encrypted_backup_name(business, chrono::Local::now().naive_local());
    let folder = ensure_folder(token, folder)?;
    upload(token, &folder, &name, copy.bytes())?;
    let files = list_folder(token, &folder, None)?;
    let trashed = retire(token, &files, key, business);
    // Counted on their own: they are the folder's oldest files, so the
    // newest 200 may not hold them. Not knowing doesn't undo the backup.
    let plain = list_plain(token, &folder).map(|f| plain_in(&f).len()).ok();
    Ok(Uploaded { folder, trashed, plain })
}

/// A business's tag in its copies' names: 8 hex characters of its id's
/// SHA-256, so the id itself isn't in Drive.
pub fn tag(business: &str) -> String {
    Sha256::digest(business.as_bytes())[..4].iter().map(|b| format!("{b:02x}")).collect()
}

/// An encrypted copy's name: `acervus-backup-<tag>-YYYY-MM-DD-HHMM.acvb`.
pub fn encrypted_backup_name(business: &str, at: chrono::NaiveDateTime) -> String {
    format!("{ENCRYPTED_PREFIX}{}-{}{ENCRYPTED_SUFFIX}", tag(business), at.format("%Y-%m-%d-%H%M"))
}

/// True for exactly the names `encrypted_backup_name` makes for the
/// business tagged `tag`.
pub fn is_encrypted_backup_name(name: &str, tag: &str) -> bool {
    let Some(stamp) = name
        .strip_prefix(ENCRYPTED_PREFIX)
        .and_then(|n| n.strip_prefix(tag))
        .and_then(|n| n.strip_prefix('-'))
        .and_then(|n| n.strip_suffix(ENCRYPTED_SUFFIX))
    else {
        return false;
    };
    tag.len() == 8 && tag.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) && is_stamp(stamp)
}

/// `dddd-dd-dd-dddd`, the local date and time in a backup's name.
fn is_stamp(stamp: &str) -> bool {
    let shape = "dddd-dd-dd-dddd";
    stamp.len() == shape.len() && stamp.chars().zip(shape.chars()).all(|(c, s)| if s == 'd' { c.is_ascii_digit() } else { c == s })
}

struct Reply {
    status: u16,
    body: Value,
    location: Option<String>,
}

fn send(token: &GoogleToken, method: &str, url: &str, body: Option<Body>) -> Result<Reply, DriveError> {
    let agent = agent();
    let auth = token.bearer();
    let result = match (method, body) {
        ("GET", _) => agent.get(url).header("Authorization", &auth).call(),
        ("PATCH", Some(Body::Json(v))) => agent.patch(url).header("Authorization", &auth).send_json(v),
        (_, Some(Body::Json(v))) => agent.post(url).header("Authorization", &auth).send_json(v),
        (_, Some(Body::Resumable(v, kind, len))) => agent
            .post(url)
            .header("Authorization", &auth)
            .header("X-Upload-Content-Type", kind)
            .header("X-Upload-Content-Length", len.to_string())
            .send_json(v),
        (_, Some(Body::Bytes(b))) => {
            agent.put(url).header("Authorization", &auth).header("Content-Type", "application/octet-stream").send(&b[..])
        }
        (_, None) => agent.post(url).header("Authorization", &auth).send_empty(),
    };
    let mut res = result.map_err(|e| {
        log::info!("Drive request failed: {}", crate::sync::auth::request_failure(&e));
        DriveError::Offline
    })?;
    let status = res.status().as_u16();
    let location = res.headers().get("location").and_then(|h| h.to_str().ok()).map(str::to_string);
    let body = res.body_mut().read_json::<Value>().unwrap_or(Value::Null);
    if status >= 400 {
        return Err(refusal(status, &body));
    }
    Ok(Reply { status, body, location })
}

enum Body {
    Json(Value),
    /// Starts a resumable upload: the file's details, its type and size.
    Resumable(Value, &'static str, usize),
    Bytes(Vec<u8>),
}

fn refusal(status: u16, body: &Value) -> DriveError {
    let reason = body.pointer("/error/errors/0/reason").and_then(|r| r.as_str()).unwrap_or("");
    let message = body.pointer("/error/message").and_then(|m| m.as_str()).unwrap_or("");
    log::warn!("Drive answered {status}: {reason}");
    match (status, reason) {
        (401, _) | (403, "insufficientPermissions" | "insufficientFilePermissions" | "accessNotConfigured") => DriveError::NotConnected,
        (403, "storageQuotaExceeded") => DriveError::Full,
        _ => DriveError::Refused(if message.is_empty() { format!("HTTP {status}") } else { message.to_string() }),
    }
}

/// `s` for a Drive search or a URL query.
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The backups folder: the one from last time if it's still there, else
/// one found by name among the app's files, else a new one.
fn ensure_folder(token: &GoogleToken, known: Option<&str>) -> Result<String, DriveError> {
    if let Some(id) = find_folder(token, known)? {
        return Ok(id);
    }
    let made =
        send(token, "POST", &format!("{API}/files?fields=id"), Some(Body::Json(json!({ "name": FOLDER, "mimeType": FOLDER_TYPE }))))?;
    made.body.get("id").and_then(|i| i.as_str()).map(str::to_string).ok_or_else(|| DriveError::Refused("no folder id".into()))
}

/// The backups folder if there is one: the one from last time if it's
/// still there, else one found by name among the app's files.
fn find_folder(token: &GoogleToken, known: Option<&str>) -> Result<Option<String>, DriveError> {
    if let Some(id) = known.filter(|id| is_drive_id(id)) {
        match send(token, "GET", &format!("{API}/files/{id}?fields=id,trashed"), None) {
            Ok(r) if r.body.get("trashed") == Some(&Value::Bool(false)) => return Ok(Some(id.to_string())),
            Ok(_) | Err(DriveError::Refused(_)) => {}
            Err(e) => return Err(e),
        }
    }
    let q = format!("name = '{FOLDER}' and mimeType = '{FOLDER_TYPE}' and trashed = false");
    let found = send(token, "GET", &format!("{API}/files?q={}&fields=files(id)&pageSize=1", encode(&q)), None)?;
    match found.body.pointer("/files/0/id").and_then(|i| i.as_str()) {
        // It goes into a later search, so it must look like an id.
        Some(id) if is_drive_id(id) => Ok(Some(id.to_string())),
        Some(_) => Err(DriveError::Refused("bad folder id".into())),
        None => Ok(None),
    }
}

/// How many of a business's newest copies are read to find its key.
const LOOK_AT: usize = 5;

/// What a business's copies in Drive say about their recovery key.
#[derive(Debug, PartialEq, Eq)]
pub enum CopiesKey {
    /// No copy of the business there (no folder, or none in it).
    NoCopies,
    /// The key id its newest readable copy names.
    Key(String),
    /// Copies by name, but none reads as one of the business's: damaged,
    /// made by a newer version, or a stranger's files. The key they need
    /// isn't known; a new one is made only after the Owner is warned.
    Unreadable,
}

/// Which recovery key `business`'s copies in Drive need. Only the first
/// 4 KB of its newest few copies are fetched. The header isn't
/// authenticated: it only says which key to ask the Owner for, and a typed
/// code is taken only when its own key id matches (`RecoveryCode::key`).
/// Nothing is created or changed in Drive.
pub fn newest_key_id(token: &GoogleToken, folder: Option<&str>, business: &str) -> Result<CopiesKey, DriveError> {
    if !token.has(SCOPE) {
        return Err(DriveError::NotConnected);
    }
    let Some(folder) = find_folder(token, folder)? else { return Ok(CopiesKey::NoCopies) };
    let tag = tag(business);
    let files = list_copies(token, &folder, &tag)?;
    first_key_id(copies_to_read(&files, &tag).into_iter().map(|id| fetch_head(token, id)), business)
}

/// The ids of the newest `LOOK_AT` encrypted copies of the business tagged
/// `tag` in `files` (newest first).
fn copies_to_read<'a>(files: &'a [(String, String)], tag: &str) -> Vec<&'a str> {
    files
        .iter()
        .filter(|(id, name)| is_encrypted_backup_name(name, tag) && is_drive_id(id))
        .take(LOOK_AT)
        .map(|(id, _)| id.as_str())
        .collect()
}

/// The key id in the first copy of `heads` that reads as one of
/// `business`'s; later copies aren't fetched. A copy that isn't one, or
/// couldn't be fetched, is passed over. Never "no copies" when there were
/// some: a new key made then would leave the copies under the old one
/// behind. If none names a key, a failed fetch is the answer (try again),
/// else the copies are unreadable.
fn first_key_id(heads: impl IntoIterator<Item = Result<Vec<u8>, DriveError>>, business: &str) -> Result<CopiesKey, DriveError> {
    let mut failed = None;
    let mut seen = false;
    for head in heads {
        seen = true;
        match head {
            Ok(head) => {
                if let Some(key) = key_id_in(&head, business) {
                    return Ok(CopiesKey::Key(key));
                }
            }
            Err(e @ DriveError::Refused(_)) => failed = Some(e),
            Err(e) => return Err(e),
        }
    }
    match failed {
        Some(e) => Err(e),
        None if seen => Ok(CopiesKey::Unreadable),
        None => Ok(CopiesKey::NoCopies),
    }
}

/// The key id a copy's first bytes name, if they are a copy of `business`.
fn key_id_in(head: &[u8], business: &str) -> Option<String> {
    let header = crate::sync::encrypted::read_header(head).ok()?;
    let id = header.key_id;
    (header.business == business && id.len() == 12 && id.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))).then_some(id)
}

/// The first 4 KB of a file (a copy's header), never more.
fn fetch_head(token: &GoogleToken, id: &str) -> Result<Vec<u8>, DriveError> {
    const HEAD: usize = crate::sync::encrypted::HEAD;
    fetch(agent(), token, id, Some(HEAD), HEAD as u64)
}

/// A whole copy, refused past the size of a copy of 512 MB of books.
fn download(token: &GoogleToken, id: &str) -> Result<Vec<u8>, DriveError> {
    use crate::sync::encrypted::{HEAD, MAX_PLAIN};
    let limit = (MAX_PLAIN + HEAD + 16) as u64;
    // Large books take a while: the whole request may take 15 minutes.
    let wait = crate::sync::auth::agent_waiting(std::time::Duration::from_secs(15 * 60));
    let bytes = fetch(wait, token, id, None, limit + 1)?;
    if bytes.len() as u64 > limit {
        return Err(DriveError::Refused("over 512 MB".into()));
    }
    Ok(bytes)
}

/// A file's bytes (its first `range` only, when given), at most `most`.
fn fetch(agent: ureq::Agent, token: &GoogleToken, id: &str, range: Option<usize>, most: u64) -> Result<Vec<u8>, DriveError> {
    use std::io::Read as _;
    let url = format!("{API}/files/{}?alt=media", encode(id));
    let mut req = agent.get(&url).header("Authorization", &token.bearer());
    if let Some(n) = range {
        req = req.header("Range", format!("bytes=0-{}", n - 1));
    }
    let mut res = req.call().map_err(|e| {
        log::info!("Drive request failed: {}", crate::sync::auth::request_failure(&e));
        DriveError::Offline
    })?;
    let status = res.status().as_u16();
    // An empty file has no first byte to send: unreadable, not a failure.
    if status == 416 {
        return Ok(Vec::new());
    }
    if status >= 400 {
        let body = res.body_mut().read_json::<Value>().unwrap_or(Value::Null);
        return Err(refusal(status, &body));
    }
    let mut bytes = Vec::new();
    res.body_mut().as_reader().take(most).read_to_end(&mut bytes).map_err(|_| DriveError::Offline)?;
    Ok(bytes)
}

/// `business`'s newest few encrypted copies in Drive, whole, newest first,
/// each downloaded only when the caller gets to it. Nothing is changed.
pub fn newest_copies<'a>(
    token: &'a GoogleToken,
    folder: Option<&str>,
    business: &str,
) -> Result<impl Iterator<Item = Result<Vec<u8>, DriveError>> + 'a, DriveError> {
    if !token.has(SCOPE) {
        return Err(DriveError::NotConnected);
    }
    let ids: Vec<String> = match find_folder(token, folder)? {
        None => Vec::new(),
        Some(folder) => {
            copies_to_read(&list_copies(token, &folder, &tag(business))?, &tag(business)).into_iter().map(str::to_string).collect()
        }
    };
    Ok(ids.into_iter().map(move |id| download(token, &id)))
}

/// The folder's files, listed by the business's copies' names first so
/// other files can't push them out. How Drive's `contains` treats the
/// dashes isn't something the app can be sure of: an empty answer is
/// checked against the plain listing before it can mean "no copies".
fn list_copies(token: &GoogleToken, folder: &str, tag: &str) -> Result<Vec<(String, String)>, DriveError> {
    let files = list_folder(token, folder, Some(&format!("{ENCRYPTED_PREFIX}{tag}")))?;
    if copies_to_read(&files, tag).is_empty() { list_folder(token, folder, None) } else { Ok(files) }
}

/// The folder's newest 200 files (id, name), newest first; only those whose
/// name contains `named` when given (letters, digits and `-` only).
fn list_folder(token: &GoogleToken, folder: &str, named: Option<&str>) -> Result<Vec<(String, String)>, DriveError> {
    if !is_drive_id(folder) || named.is_some_and(|n| !n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')) {
        return Err(DriveError::Refused("bad folder id".into()));
    }
    let mut q = format!("'{folder}' in parents and trashed = false");
    if let Some(named) = named {
        q.push_str(&format!(" and name contains '{named}'"));
    }
    let url = format!("{API}/files?q={}&orderBy=createdTime%20desc&fields=files(id,name)&pageSize=200", encode(&q));
    let list = send(token, "GET", &url, None)?;
    Ok(list
        .body
        .get("files")
        .and_then(|f| f.as_array())
        .map(|a| a.iter().filter_map(|f| Some((f.get("id")?.as_str()?.to_string(), f.get("name")?.as_str()?.to_string()))).collect())
        .unwrap_or_default())
}

/// A resumable upload: the details first, then the bytes to the address
/// Drive gives back.
fn upload(token: &GoogleToken, folder: &str, name: &str, bytes: &[u8]) -> Result<(), DriveError> {
    // Encrypted: bytes Drive shouldn't try to read or preview.
    const KIND: &str = "application/octet-stream";
    let details = json!({ "name": name, "parents": [folder], "mimeType": KIND });
    let started =
        send(token, "POST", &format!("{UPLOAD}?uploadType=resumable&fields=id"), Some(Body::Resumable(details, KIND, bytes.len())))?;
    let to = started
        .location
        .filter(|l| l.starts_with("https://www.googleapis.com/"))
        .ok_or_else(|| DriveError::Refused("no upload address".into()))?;
    let done = send(token, "PUT", &to, Some(Body::Bytes(bytes.to_vec())))?;
    match done.status {
        200 | 201 => Ok(()),
        s => Err(DriveError::Refused(format!("HTTP {s}"))),
    }
}

/// A Drive file id: letters, digits, `_` and `-`, nothing that could change a query.
fn is_drive_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || "_-".contains(c))
}

/// True for exactly the names `default_backup_name` makes: local backups,
/// and Drive copies from before they were encrypted.
pub fn is_backup_name(name: &str) -> bool {
    let Some(stamp) = name.strip_prefix(BACKUP_PREFIX).and_then(|n| n.strip_suffix(".db")) else { return false };
    is_stamp(stamp)
}

/// The ids in `files` (id, name; newest first) past the limit: the
/// encrypted copies of the business tagged `tag` beyond the newest `keep`,
/// newest first. Any other file in the folder stays, old plain copies and
/// other businesses' too. Only candidates: `to_retire` decides.
fn past_the_limit<'a>(files: &'a [(String, String)], tag: &str, keep: usize) -> Vec<&'a str> {
    files.iter().filter(|(id, name)| is_encrypted_backup_name(name, tag) && is_drive_id(id)).skip(keep).map(|(id, _)| id.as_str()).collect()
}

/// Of `past` (newest first), the copies to move to the trash: each one's
/// header names `key` (a small read) and then the whole copy decrypts with
/// it, so it is proven a copy made with the key in use, never on Drive's
/// word alone. The first that doesn't stops the check: older copies are
/// from an older key and stay until the Owner chooses. At most
/// `RETIRE_AT_ONCE`; a failed read stops too (tried again next time).
fn to_retire(
    past: &[&str],
    key: &BackupKey,
    business: &str,
    mut head: impl FnMut(&str) -> Result<Vec<u8>, DriveError>,
    mut whole: impl FnMut(&str) -> Result<Vec<u8>, DriveError>,
) -> Vec<String> {
    use crate::sync::encrypted::{decrypt, wipe};
    let mut out = Vec::new();
    for id in past.iter().take(RETIRE_AT_ONCE) {
        let named = head(id).ok().and_then(|h| key_id_in(&h, business)).is_some_and(|k| k == key.id());
        let Some(file) = named.then(|| whole(id).ok()).flatten() else { break };
        let Ok(mut plain) = decrypt(key, business, &file) else { break };
        wipe(&mut plain);
        out.push(id.to_string());
    }
    out
}

/// Moves the business's oldest copies made with `key` beyond `KEEP` among
/// `files` (the folder's newest 200) to Drive's trash. Other files count
/// against those 200, so a folder full of other files can hide old copies
/// (they are then kept). Returns how many were moved.
fn retire(token: &GoogleToken, files: &[(String, String)], key: &BackupKey, business: &str) -> usize {
    let past = past_the_limit(files, &tag(business), KEEP);
    let ids = to_retire(&past, key, business, |id| fetch_head(token, id), |id| download(token, id));
    let mut moved = 0;
    for id in &ids {
        match trash(token, id) {
            Ok(true) => moved += 1,
            Ok(false) => log::warn!("an old Drive backup was not moved to the trash"),
            // One that can't go now is tried again next time.
            Err(e) => log::warn!("an old Drive backup was not moved to the trash: {e}"),
        }
    }
    moved
}

/// Moves one file to Drive's trash (kept there 30 days). True if Drive
/// says it is in the trash now.
fn trash(token: &GoogleToken, id: &str) -> Result<bool, DriveError> {
    let url = format!("{API}/files/{}?fields=trashed", encode(id));
    let reply = send(token, "PATCH", &url, Some(Body::Json(json!({ "trashed": true }))))?;
    Ok(reply.body.get("trashed") == Some(&Value::Bool(true)))
}

/// The ids in `files` of copies from before they were encrypted: exactly
/// the old names (`is_backup_name`), never anything else in the folder.
fn plain_in(files: &[(String, String)]) -> Vec<String> {
    files.iter().filter(|(id, name)| is_backup_name(name) && is_drive_id(id)).map(|(id, _)| id.clone()).collect()
}

/// The folder's files named like old plain copies (up to 200), listed by
/// name so newer files can't push them out. How Drive's `contains` treats
/// the dashes isn't something the app can be sure of: an empty answer is
/// checked against the plain listing.
fn list_plain(token: &GoogleToken, folder: &str) -> Result<Vec<(String, String)>, DriveError> {
    let files = list_folder(token, folder, Some(BACKUP_PREFIX))?;
    if plain_in(&files).is_empty() { list_folder(token, folder, None) } else { Ok(files) }
}

/// The copies from before they were encrypted in the backups folder.
/// Nothing is created or changed.
pub fn plain_copies(token: &GoogleToken, folder: Option<&str>) -> Result<Vec<String>, DriveError> {
    if !token.has(SCOPE) {
        return Err(DriveError::NotConnected);
    }
    let Some(folder) = find_folder(token, folder)? else { return Ok(Vec::new()) };
    Ok(plain_in(&list_plain(token, &folder)?))
}

/// How many copies made with an old key are opened, whole, in one review
/// (each download may be large); the rest wait for the next one.
pub const OLD_AT_ONCE: usize = 10;

/// Copies made with an old key (B3 Q9 5b-5), each proven: the Drive id and
/// when it was made (authenticated). `more`: others name an old key too,
/// left for the next review.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct OldCopies {
    pub copies: Vec<(String, String)>,
    pub more: bool,
}

/// The business's copies in Drive made with one of `old` (keys kept on
/// this PC after a new one, never `current`), at most `OLD_AT_ONCE`, each
/// downloaded whole and decrypted with its key (the bytes wiped at once),
/// never on Drive's word or a header alone. Nothing is changed.
pub fn old_key_copies(
    token: &GoogleToken,
    folder: Option<&str>,
    business: &str,
    old: &[BackupKey],
    current: &BackupKey,
) -> Result<OldCopies, DriveError> {
    if !token.has(SCOPE) {
        return Err(DriveError::NotConnected);
    }
    let Some(folder) = find_folder(token, folder)? else { return Ok(OldCopies::default()) };
    let tag = tag(business);
    let files = list_copies(token, &folder, &tag)?;
    let ids = encrypted_in(&files, &tag);
    proven_old(&ids, old, current, business, |id| fetch_head(token, id), |id| download(token, id))
}

/// The ids in `files` of the business's encrypted copies (tagged `tag`),
/// newest first.
fn encrypted_in<'a>(files: &'a [(String, String)], tag: &str) -> Vec<&'a str> {
    files.iter().filter(|(id, name)| is_encrypted_backup_name(name, tag) && is_drive_id(id)).map(|(id, _)| id.as_str()).collect()
}

/// Of `ids`, the copies whose header names one of `old` (never `current`)
/// and that decrypt whole with it; at most `OLD_AT_ONCE`. A copy that
/// names another key, can't be read or doesn't decrypt is passed over
/// (never offered); no connection ends the review.
fn proven_old(
    ids: &[&str],
    old: &[BackupKey],
    current: &BackupKey,
    business: &str,
    mut head: impl FnMut(&str) -> Result<Vec<u8>, DriveError>,
    mut whole: impl FnMut(&str) -> Result<Vec<u8>, DriveError>,
) -> Result<OldCopies, DriveError> {
    use crate::sync::encrypted::{decrypt, read_header, wipe};
    let mut out = OldCopies::default();
    for id in ids {
        let head = match head(id) {
            Ok(head) => head,
            Err(DriveError::Refused(_)) => continue,
            Err(e) => return Err(e),
        };
        let Some(named) = key_id_in(&head, business) else { continue };
        let Some(key) = old.iter().find(|k| k.id() == named && named != current.id()) else { continue };
        if out.copies.len() >= OLD_AT_ONCE {
            out.more = true;
            break;
        }
        let file = match whole(id) {
            Ok(file) => file,
            Err(DriveError::Refused(_)) => continue,
            Err(e) => return Err(e),
        };
        let Ok(mut plain) = decrypt(key, business, &file) else { continue };
        wipe(&mut plain);
        // Decrypted: the header, `made` included, is authentic.
        let Ok(header) = read_header(&file) else { continue };
        out.copies.push((id.to_string(), header.made));
    }
    Ok(out)
}

/// Moves the copies made with an old key that the Owner confirmed
/// (`shown`) to Drive's trash, after proving each again as the review did:
/// still one of the business's copies, its header naming one of `old`
/// (never `current`), and its whole bytes decrypting with that key. Drive
/// keeps the trash 30 days; nothing is deleted for good. Returns how many
/// moved.
pub fn trash_old(
    token: &GoogleToken,
    folder: Option<&str>,
    business: &str,
    shown: &[String],
    old: &[BackupKey],
    current: &BackupKey,
) -> Result<usize, DriveError> {
    if !token.has(SCOPE) {
        return Err(DriveError::NotConnected);
    }
    let Some(folder) = find_folder(token, folder)? else { return Ok(0) };
    let tag = tag(business);
    let files = list_copies(token, &folder, &tag)?;
    let ids = still_old(&encrypted_in(&files, &tag), shown, old, current, business, |id| fetch_head(token, id), |id| download(token, id))?;
    trash_each(token, &ids)
}

/// Of `ids`, the ones the Owner was shown that are proven again
/// (`proven_old`: an old key named, the whole copy decrypting with it).
fn still_old(
    ids: &[&str],
    shown: &[String],
    old: &[BackupKey],
    current: &BackupKey,
    business: &str,
    head: impl FnMut(&str) -> Result<Vec<u8>, DriveError>,
    whole: impl FnMut(&str) -> Result<Vec<u8>, DriveError>,
) -> Result<Vec<String>, DriveError> {
    // At most OLD_AT_ONCE were shown, so none is left out.
    let ids: Vec<&str> = ids.iter().copied().filter(|id| shown.iter().any(|s| s == id)).take(OLD_AT_ONCE).collect();
    Ok(proven_old(&ids, old, current, business, head, whole)?.copies.into_iter().map(|(id, _)| id).collect())
}

/// Moves each of `ids` to Drive's trash; how many went.
fn trash_each(token: &GoogleToken, ids: &[String]) -> Result<usize, DriveError> {
    let mut moved = 0;
    for id in ids {
        match trash(token, id) {
            Ok(true) => moved += 1,
            Ok(false) => log::warn!("an old Drive backup was not moved to the trash"),
            // No connection or no permission: the rest would fail too.
            Err(e @ (DriveError::Offline | DriveError::NotConnected)) if moved == 0 => return Err(e),
            Err(DriveError::Offline | DriveError::NotConnected) => break,
            Err(e) => log::warn!("an old Drive backup was not moved to the trash: {e}"),
        }
    }
    Ok(moved)
}

/// Of the copies the Owner was shown (`shown`), the ones still old plain
/// copies in `files`: nothing else is ever moved.
fn to_trash(files: &[(String, String)], shown: &[String]) -> Vec<String> {
    plain_in(files).into_iter().filter(|id| shown.contains(id)).collect()
}

/// Moves the old plain copies the Owner confirmed (`shown`) to Drive's
/// trash, after checking again that each is one. Drive keeps the trash 30
/// days; nothing is deleted for good.
/// Returns how many were moved.
pub fn trash_plain(token: &GoogleToken, folder: Option<&str>, shown: &[String]) -> Result<usize, DriveError> {
    if !token.has(SCOPE) {
        return Err(DriveError::NotConnected);
    }
    let Some(folder) = find_folder(token, folder)? else { return Ok(0) };
    let ids = to_trash(&list_plain(token, &folder)?, shown);
    trash_each(token, &ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searches_are_encoded() {
        assert_eq!(encode("name = 'A B'"), "name%20%3D%20%27A%20B%27");
    }

    #[test]
    fn drive_refusals_become_sentences() {
        let body = |reason: &str| json!({ "error": { "errors": [{ "reason": reason }], "message": "m" } });
        assert_eq!(refusal(403, &body("insufficientPermissions")), DriveError::NotConnected);
        assert_eq!(refusal(403, &body("storageQuotaExceeded")), DriveError::Full);
        assert_eq!(refusal(401, &json!({})), DriveError::NotConnected);
        assert_eq!(refusal(500, &body("backendError")), DriveError::Refused("m".into()));
    }

    fn file(i: usize, name: &str) -> (String, String) {
        (format!("id{i}"), name.to_string())
    }

    fn backup_named(day: usize) -> String {
        format!("{BACKUP_PREFIX}2026-10-{day:02}-1200.db")
    }

    #[test]
    fn the_uploaded_name_is_a_backup_name() {
        let name = format!("{BACKUP_PREFIX}{}.db", chrono::Local::now().format("%Y-%m-%d-%H%M"));
        assert!(is_backup_name(&name));
    }

    #[test]
    fn only_the_apps_own_names_count() {
        assert!(is_backup_name("acervus-finance-backup-2026-10-01-1200.db"));
        for other in [
            "holiday.jpg",
            "acervus-finance-backup-2026-10-01-1200.db.bak",
            "acervus-finance-backup-2026-10-01.db",
            "acervus-finance-backup-notes.db",
            "my-acervus-finance-backup-2026-10-01-1200.db",
            "acervus-finance-backup-2026-10-01-1200.DB",
            "acervus-daily-b1-2026-10-01.db",
            "",
        ] {
            assert!(!is_backup_name(other), "{other}");
        }
    }

    /// B3 Q9: this business's encrypted copy on `day`.
    fn copy_named(day: usize) -> String {
        encrypted_backup_name("biz_A", chrono::NaiveDate::from_ymd_opt(2026, 10, day as u32).unwrap().and_hms_opt(12, 0, 0).unwrap())
    }

    #[test]
    fn a_business_is_tagged_by_8_hex_of_its_ids_sha256() {
        // Python: hashlib.sha256(b"biz_A").hexdigest()[:8]
        assert_eq!(tag("biz_A"), "e4bd02bf");
        assert_ne!(tag("biz_A"), tag("biz_B"));
    }

    #[test]
    fn an_encrypted_copy_is_named_by_its_business_tag_and_local_time() {
        let at = chrono::NaiveDate::from_ymd_opt(2026, 12, 2).unwrap().and_hms_opt(14, 30, 59).unwrap();
        let name = encrypted_backup_name("biz_A", at);
        assert_eq!(name, "acervus-backup-e4bd02bf-2026-12-02-1430.acvb");
        assert!(is_encrypted_backup_name(&name, "e4bd02bf"));
        assert!(!name.contains("biz_A"), "the business id itself isn't in the name");
    }

    #[test]
    fn only_this_business_encrypted_copies_count() {
        for other in [
            "acervus-backup-e4bd02bf-2026-12-02-1430.acvb.bak",
            "acervus-backup-e4bd02bf-2026-12-02-1430.ACVB",
            "acervus-backup-e4bd02bf-2026-12-02.acvb",
            "acervus-backup-E4BD02BF-2026-12-02-1430.acvb",
            "acervus-backup-00000000-2026-12-02-1430.acvb",
            "acervus-backup--2026-12-02-1430.acvb",
            "my-acervus-backup-e4bd02bf-2026-12-02-1430.acvb",
            "acervus-finance-backup-2026-12-02-1430.db",
            "acervus-finance-backup-2026-12-02-1430.acvb",
            "",
        ] {
            assert!(!is_encrypted_backup_name(other, "e4bd02bf"), "{other}");
        }
    }

    #[test]
    fn with_35_encrypted_copies_the_5_oldest_go() {
        let files: Vec<_> = (1..=35).rev().map(|d| file(d, &copy_named(d.min(28)))).collect();
        let gone = past_the_limit(&files, &tag("biz_A"), KEEP);
        assert_eq!(gone, ["id5", "id4", "id3", "id2", "id1"]);
    }

    /// Pruning touches only this business's encrypted copies: old plain
    /// copies (moved to the trash only on the Owner's click, slice 5), other
    /// businesses' copies and any other file stay, however many there are.
    #[test]
    fn old_plain_copies_other_businesses_and_other_files_are_never_pruned() {
        let mut files: Vec<_> = (1..=31).rev().map(|d| file(d, &copy_named(d.min(28)))).collect();
        files.extend((40..=80).map(|d| file(d, &backup_named(1 + d % 28))));
        files.extend((90..=130).map(|d| {
            file(d, &encrypted_backup_name("biz_B", chrono::NaiveDate::from_ymd_opt(2026, 9, 1).unwrap().and_hms_opt(0, 0, 0).unwrap()))
        }));
        files.push(file(200, "tax-return.pdf"));
        files.push(file(201, &format!("{}.old", copy_named(1))));
        assert_eq!(past_the_limit(&files, &tag("biz_A"), KEEP), ["id1"]);
    }

    /// B3 Q9 5b: the limit moves a copy to the trash only once its header
    /// names the key in use and the whole copy decrypts with it; the first
    /// that doesn't, or can't be read, stops the check, so copies of an
    /// older key (and anything Drive's metadata alone vouches for) stay.
    #[test]
    fn only_copies_proven_made_with_the_key_in_use_are_retired() {
        use crate::sync::encrypted::{Made, RecoveryCode, encrypt};
        use std::collections::HashMap;
        let (now, old) = (RecoveryCode::from_secret([1; 16]), RecoveryCode::from_secret([2; 16]));
        let key = now.key("biz_A");
        let made = Made { at: chrono::Utc::now(), app: "0.17.0".into(), schema: 12 };
        let seal = |code: &RecoveryCode, business: &str| encrypt(&code.key(business), business, b"books", &made).unwrap().bytes().to_vec();
        let mut forged = seal(&now, "biz_A");
        let last = forged.len() - 1;
        forged[last] ^= 1;
        let run = |files: Vec<(&str, Vec<u8>)>| {
            let ids: Vec<&str> = files.iter().map(|(id, _)| *id).collect();
            let by_id: HashMap<&str, Vec<u8>> = files.iter().cloned().collect();
            let get = |id: &str| by_id.get(id).cloned().ok_or(DriveError::Offline);
            to_retire(&ids, &key, "biz_A", get, get)
        };
        // Copies of the key in use: at most RETIRE_AT_ONCE (one) per backup.
        let ours = |n: usize| (0..n).map(|i| (["a", "b", "c"][i], seal(&now, "biz_A"))).collect::<Vec<_>>();
        assert_eq!(run(ours(1)), ["a"]);
        assert_eq!(run(ours(3)), ["a"]);
        // An older key's copy stops the check: it and everything older stay.
        assert_eq!(run(vec![("a", seal(&now, "biz_A")), ("b", seal(&old, "biz_A")), ("c", seal(&now, "biz_A"))]), ["a"]);
        // A header naming the key in use whose copy doesn't decrypt with it:
        // kept, never trashed on the header's word.
        assert!(run(vec![("a", forged), ("b", seal(&now, "biz_A"))]).is_empty());
        // Another business's copy, junk, or a failed read: nothing moves.
        assert!(run(vec![("a", seal(&now, "biz_B"))]).is_empty());
        assert!(run(vec![("a", b"not a copy".to_vec())]).is_empty());
        let fail = |_: &str| Err(DriveError::Offline);
        assert!(to_retire(&["a"], &key, "biz_A", fail, fail).is_empty());
        let head_only = |_: &str| Ok(seal(&now, "biz_A"));
        assert!(to_retire(&["a"], &key, "biz_A", head_only, fail).is_empty());
    }

    /// B3 Q9 5b-5: only copies whose header names one of this PC's old keys
    /// and that decrypt whole with it are offered, never the key in use's,
    /// another business's, an unknown key's or a damaged one; at most
    /// `OLD_AT_ONCE`, the rest left for later. No connection ends it.
    #[test]
    fn only_copies_proven_made_with_an_old_key_are_offered() {
        use crate::sync::encrypted::{Made, RecoveryCode, encrypt};
        use std::collections::HashMap;
        let (now, old, gone) = (RecoveryCode::from_secret([1; 16]), RecoveryCode::from_secret([2; 16]), RecoveryCode::from_secret([3; 16]));
        let (current, olds) = (now.key("biz_A"), [old.key("biz_A")]);
        let at = chrono::DateTime::parse_from_rfc3339("2026-11-02T10:00:00Z").unwrap().to_utc();
        let made = Made { at, app: "0.17.0".into(), schema: 12 };
        let seal = |code: &RecoveryCode, business: &str| encrypt(&code.key(business), business, b"books", &made).unwrap().bytes().to_vec();
        let mut forged = seal(&old, "biz_A");
        let last = forged.len() - 1;
        forged[last] ^= 1;
        let run = |files: Vec<(&str, Vec<u8>)>| {
            let ids: Vec<&str> = files.iter().map(|(id, _)| *id).collect();
            let by_id: HashMap<&str, Vec<u8>> = files.iter().cloned().collect();
            let get = |id: &str| by_id.get(id).cloned().ok_or(DriveError::Refused("gone".into()));
            proven_old(&ids, &olds, &current, "biz_A", get, get).unwrap()
        };
        let found = run(vec![
            ("now", seal(&now, "biz_A")),
            ("old", seal(&old, "biz_A")),
            ("gone", seal(&gone, "biz_A")),
            ("other", seal(&old, "biz_B")),
            ("forged", forged),
            ("junk", b"not a copy".to_vec()),
        ]);
        assert_eq!(found.copies, vec![("old".to_string(), made.at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))]);
        assert!(!found.more);
        // The key in use is never offered, even if this PC also kept it as old.
        let both = [old.key("biz_A"), now.key("biz_A")];
        let ids = ["now"];
        let get = |_: &str| Ok(seal(&now, "biz_A"));
        assert!(proven_old(&ids, &both, &current, "biz_A", get, get).unwrap().copies.is_empty());
        // At most OLD_AT_ONCE; the rest wait.
        let names: Vec<String> = (0..=OLD_AT_ONCE).map(|i| format!("o{i}")).collect();
        let many: Vec<(&str, Vec<u8>)> = names.iter().map(|n| (n.as_str(), seal(&old, "biz_A"))).collect();
        let found = run(many);
        assert_eq!((found.copies.len(), found.more), (OLD_AT_ONCE, true));
        // No connection: nothing offered.
        let offline = |_: &str| Err(DriveError::Offline);
        assert_eq!(proven_old(&["old"], &olds, &current, "biz_A", offline, offline), Err(DriveError::Offline));
        let head = |_: &str| Ok(seal(&old, "biz_A"));
        assert_eq!(proven_old(&["old"], &olds, &current, "biz_A", head, offline), Err(DriveError::Offline));
    }

    /// Only copies the Owner was shown, still named by an old key, move.
    #[test]
    fn only_shown_copies_still_named_by_an_old_key_move() {
        use crate::sync::encrypted::{Made, RecoveryCode, encrypt};
        let (now, old) = (RecoveryCode::from_secret([1; 16]), RecoveryCode::from_secret([2; 16]));
        let made = Made { at: chrono::Utc::now(), app: "0.17.0".into(), schema: 12 };
        let seal = |code: &RecoveryCode| encrypt(&code.key("biz_A"), "biz_A", b"books", &made).unwrap().bytes().to_vec();
        let (olds, current) = ([old.key("biz_A")], now.key("biz_A"));
        let get = |id: &str| Ok(if id == "a" || id == "c" { seal(&old) } else { seal(&now) });
        let shown = vec!["a".to_string(), "b".to_string()];
        assert_eq!(still_old(&["a", "b", "c"], &shown, &olds, &current, "biz_A", get, get).unwrap(), ["a"]);
        assert!(still_old(&["a"], &shown, &olds, &current, "biz_B", get, get).unwrap().is_empty(), "another business");
        let offline = |_: &str| Err(DriveError::Offline);
        assert_eq!(still_old(&["a"], &shown, &olds, &current, "biz_A", offline, offline), Err(DriveError::Offline));
        // Replaced in Drive since the review: the header still names the old
        // key, but the bytes don't decrypt. Not moved.
        let forged = |_: &str| {
            let mut f = seal(&old);
            let last = f.len() - 1;
            f[last] ^= 1;
            Ok(f)
        };
        assert!(still_old(&["a"], &shown, &olds, &current, "biz_A", get, forged).unwrap().is_empty(), "forged");
        // The key in use is never moved, even if kept with the old ones.
        let both = [old.key("biz_A"), now.key("biz_A")];
        assert!(still_old(&["b"], &shown, &both, &current, "biz_A", get, get).unwrap().is_empty(), "key in use");
        let files = vec![file(1, &copy_named(1)), file(2, "other.txt"), file(3, &copy_named(3))];
        assert_eq!(encrypted_in(&files, &tag("biz_A")).len(), 2);
    }

    #[test]
    fn nothing_goes_when_there_are_few_copies() {
        let files = vec![file(1, &copy_named(1)), file(2, "other.txt")];
        assert!(past_the_limit(&files, &tag("biz_A"), KEEP).is_empty());
    }

    #[test]
    fn folder_ids_with_query_characters_are_refused() {
        assert!(is_drive_id("1aB_-9"));
        for bad in ["", "x' or name contains 'a", "a b", "a'", "a/b", "a\\"] {
            assert!(!is_drive_id(bad), "{bad}");
        }
        let token = GoogleToken::new("x".into(), vec![SCOPE.into()]);
        assert_eq!(list_folder(&token, "x' in parents or '1", None), Err(DriveError::Refused("bad folder id".into())));
    }

    #[test]
    fn nothing_is_sent_without_the_drive_permission() {
        use crate::sync::encrypted::{Made, RecoveryCode, encrypt};
        let token = GoogleToken::new("x".into(), vec!["openid".into(), "email".into()]);
        let made = Made { at: chrono::Utc::now(), app: "0.17.0".into(), schema: 12 };
        let copy = encrypt(&RecoveryCode::from_secret([1; 16]).key("biz_A"), "biz_A", b"books", &made).unwrap();
        let key = RecoveryCode::from_secret([1; 16]).key("biz_A");
        assert_eq!(backup(&token, &copy, &key, None), Err(DriveError::NotConnected));
        assert_eq!(newest_key_id(&token, None, "biz_A"), Err(DriveError::NotConnected));
        assert_eq!(plain_copies(&token, None), Err(DriveError::NotConnected));
        assert!(matches!(newest_copies(&token, None, "biz_A"), Err(DriveError::NotConnected)));
        assert_eq!(trash_plain(&token, None, &["id1".into()]), Err(DriveError::NotConnected));
    }

    /// B3 Q9 slice 5a: only files with exactly the old plain names count
    /// as old copies; encrypted copies, look-alikes and other files never.
    #[test]
    fn only_old_plain_copies_are_counted() {
        let f = |id: &str, name: &str| (id.to_string(), name.to_string());
        let files = [
            f("enc", &encrypted_backup_name("biz_A", chrono::NaiveDate::from_ymd_opt(2026, 12, 3).unwrap().and_hms_opt(9, 0, 0).unwrap())),
            f("old1", &format!("{BACKUP_PREFIX}2026-11-30-0900.db")),
            f("old2", &format!("{BACKUP_PREFIX}2026-11-29-0900.db")),
            f("near", &format!("{BACKUP_PREFIX}2026-11-29-0900.db.txt")),
            f("near2", &format!("{BACKUP_PREFIX}notes.db")),
            f("bad id'", &format!("{BACKUP_PREFIX}2026-11-28-0900.db")),
            f("other", "my-notes.db"),
        ];
        assert_eq!(plain_in(&files), ["old1", "old2"]);
    }

    /// Only copies the Owner was shown, and still old plain copies now,
    /// are moved: one renamed or added since stays.
    #[test]
    fn only_shown_copies_that_are_still_plain_go_to_the_trash() {
        let f = |id: &str, name: &str| (id.to_string(), name.to_string());
        let files = [
            f("old1", &format!("{BACKUP_PREFIX}2026-11-30-0900.db")),
            f("new", &format!("{BACKUP_PREFIX}2026-12-01-0900.db")),
            f("renamed", "keep-this.db"),
        ];
        let shown = ["old1".to_string(), "renamed".to_string(), "gone".to_string()];
        assert_eq!(to_trash(&files, &shown), ["old1"]);
    }

    /// B3 Q9 slice 3b: a copy of `business` made with `secret`, as Drive
    /// would hand back its first 4 KB.
    fn head_of(business: &str, secret: u8) -> Vec<u8> {
        use crate::sync::encrypted::{HEAD, Made, RecoveryCode, encrypt};
        let made = Made { at: chrono::Utc::now(), app: "0.17.0".into(), schema: 12 };
        let copy = encrypt(&RecoveryCode::from_secret([secret; 16]).key(business), business, &[7u8; 9000], &made).unwrap();
        copy.bytes()[..HEAD].to_vec()
    }

    /// The first 4 KB of a copy say which key it needs, only for a copy of
    /// this business; anything else says nothing.
    #[test]
    fn a_copys_first_4_kb_name_its_key_for_its_own_business_only() {
        use crate::sync::encrypted::RecoveryCode;
        let want = RecoveryCode::from_secret([3; 16]).key("biz_A").id();
        assert_eq!(key_id_in(&head_of("biz_A", 3), "biz_A"), Some(want));
        assert_eq!(key_id_in(&head_of("biz_B", 3), "biz_A"), None, "another business's copy");
        let mut plain = b"SQLite format 3\0".to_vec();
        plain.resize(4096, 0);
        for other in [plain, vec![], b"ACVRBK01".to_vec(), head_of("biz_A", 3)[..12].to_vec()] {
            assert_eq!(key_id_in(&other, "biz_A"), None);
        }
    }

    /// Only this business's encrypted copies are read, newest first, and
    /// only the newest few.
    #[test]
    fn only_the_newest_few_of_this_business_copies_are_read() {
        let mut files = vec![file(100, "tax-return.pdf"), file(101, &backup_named(1))];
        files.push(file(
            102,
            &encrypted_backup_name("biz_B", chrono::NaiveDate::from_ymd_opt(2026, 10, 9).unwrap().and_hms_opt(0, 0, 0).unwrap()),
        ));
        files.extend((1..=9).rev().map(|d| file(d, &copy_named(d))));
        files.push(("bad id'".into(), copy_named(1)));
        assert_eq!(copies_to_read(&files, &tag("biz_A")), ["id9", "id8", "id7", "id6", "id5"]);
    }

    /// The newest readable copy's key; an unreadable one (a stranger's
    /// file, a damaged one) is passed over. A copy that couldn't be fetched
    /// never makes the app think there is none: a new key then would be
    /// made while copies under the old one exist.
    #[test]
    fn the_newest_readable_copy_names_the_key_and_copies_there_are_never_none() {
        use crate::sync::encrypted::RecoveryCode;
        let key = |s: u8| RecoveryCode::from_secret([s; 16]).key("biz_A").id();
        let junk = || Ok(b"not a copy".to_vec());
        let refused = || Err(DriveError::Refused("HTTP 500".into()));
        assert_eq!(first_key_id([junk(), Ok(head_of("biz_A", 4)), Ok(head_of("biz_A", 5))], "biz_A"), Ok(CopiesKey::Key(key(4))));
        assert_eq!(first_key_id([refused(), Ok(head_of("biz_A", 4))], "biz_A"), Ok(CopiesKey::Key(key(4))));
        assert_eq!(first_key_id(Vec::new(), "biz_A"), Ok(CopiesKey::NoCopies));
        // Copies there, none readable (damaged, a stranger's, empty): never "no copies".
        assert_eq!(first_key_id([junk(), Ok(head_of("biz_B", 4)), Ok(Vec::new())], "biz_A"), Ok(CopiesKey::Unreadable));
        assert_eq!(first_key_id([junk(), refused()], "biz_A"), Err(DriveError::Refused("HTTP 500".into())));
        assert_eq!(first_key_id([Err(DriveError::Offline), Ok(head_of("biz_A", 4))], "biz_A"), Err(DriveError::Offline));
    }

    /// Stops at the first copy that names a key: the rest aren't fetched.
    #[test]
    fn copies_after_the_one_that_names_the_key_are_not_fetched() {
        let fetched = std::cell::Cell::new(0);
        let heads = (0..5).map(|_| {
            fetched.set(fetched.get() + 1);
            Ok(head_of("biz_A", 4))
        });
        assert!(matches!(first_key_id(heads, "biz_A"), Ok(CopiesKey::Key(_))));
        assert_eq!(fetched.get(), 1);
    }
}
