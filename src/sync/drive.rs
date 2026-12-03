//! Backups to the person's own Google Drive (docs/DESKTOP-SYNC-PLAN.md in
//! the PWA repo, phase 4). The app asks only for `drive.file`: it can see
//! and change the files it made, nothing else in the Drive. Backups go into
//! one folder, "Acervus Finance backups"; the newest `KEEP` of each business
//! are kept.
//!
//! Only an encrypted copy (`sync::encrypted::Encrypted`) can be uploaded
//! (B3 Q9): `backup` takes nothing else. Its name is
//! `acervus-backup-<tag>-YYYY-MM-DD-HHMM.acvb`, the tag being 8 hex
//! characters of the business id's SHA-256, so each business's copies are
//! told apart without the id itself. Old plain copies
//! (`acervus-finance-backup-….db`) are never pruned.
//!
//! The Google access token comes from the cloud (`auth::google_token`),
//! which keeps the refresh token. Plain blocking HTTPS calls, made off the
//! app's thread.

use crate::sync::encrypted::Encrypted;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::i18n::t;
use crate::sync::auth::{GoogleToken, agent};

/// The one permission asked for: files this app creates.
pub const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";
/// The folder backups go into.
pub const FOLDER: &str = "Acervus Finance backups";
/// How many backups stay in the folder.
pub const KEEP: usize = 30;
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
    /// Older backups deleted to keep the newest `KEEP`.
    pub pruned: usize,
}

/// Uploads an encrypted copy, named for its business and the local time,
/// then deletes that business's oldest copies beyond `KEEP`. `folder` is the
/// folder id from last time, if any.
pub fn backup(token: &GoogleToken, copy: &Encrypted, folder: Option<&str>) -> Result<Uploaded, DriveError> {
    if !token.has(SCOPE) {
        return Err(DriveError::NotConnected);
    }
    let business = &copy.header().business;
    let name = encrypted_backup_name(business, chrono::Local::now().naive_local());
    let folder = ensure_folder(token, folder)?;
    upload(token, &folder, &name, copy.bytes())?;
    let pruned = prune(token, &folder, &tag(business), KEEP)?;
    Ok(Uploaded { folder, pruned })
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
        ("DELETE", _) => agent.delete(url).header("Authorization", &auth).call(),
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
    if let Some(id) = known.filter(|id| is_drive_id(id)) {
        match send(token, "GET", &format!("{API}/files/{id}?fields=id,trashed"), None) {
            Ok(r) if r.body.get("trashed") == Some(&Value::Bool(false)) => return Ok(id.to_string()),
            Ok(_) | Err(DriveError::Refused(_)) => {}
            Err(e) => return Err(e),
        }
    }
    let q = format!("name = '{FOLDER}' and mimeType = '{FOLDER_TYPE}' and trashed = false");
    let found = send(token, "GET", &format!("{API}/files?q={}&fields=files(id)&pageSize=1", encode(&q)), None)?;
    if let Some(id) = found.body.pointer("/files/0/id").and_then(|i| i.as_str()) {
        // It goes into a later search, so it must look like an id.
        return if is_drive_id(id) { Ok(id.to_string()) } else { Err(DriveError::Refused("bad folder id".into())) };
    }
    let made =
        send(token, "POST", &format!("{API}/files?fields=id"), Some(Body::Json(json!({ "name": FOLDER, "mimeType": FOLDER_TYPE }))))?;
    made.body.get("id").and_then(|i| i.as_str()).map(str::to_string).ok_or_else(|| DriveError::Refused("no folder id".into()))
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

/// The ids to delete from `files` (id, name; newest first): the encrypted
/// copies of the business tagged `tag` beyond the newest `keep`. Any other
/// file in the folder stays, old plain copies and other businesses' too.
fn backups_to_delete<'a>(files: &'a [(String, String)], tag: &str, keep: usize) -> Vec<&'a str> {
    files.iter().filter(|(id, name)| is_encrypted_backup_name(name, tag) && is_drive_id(id)).skip(keep).map(|(id, _)| id.as_str()).collect()
}

/// Deletes the business's oldest copies in the folder beyond `keep`. Only
/// the newest 200 files are looked at, and other files count against that,
/// so a folder full of other files can hide old copies (they are then
/// kept, never deleted by mistake).
fn prune(token: &GoogleToken, folder: &str, tag: &str, keep: usize) -> Result<usize, DriveError> {
    if !is_drive_id(folder) {
        return Err(DriveError::Refused("bad folder id".into()));
    }
    let q = format!("'{folder}' in parents and trashed = false");
    let url = format!("{API}/files?q={}&orderBy=createdTime%20desc&fields=files(id,name)&pageSize=200", encode(&q));
    let list = send(token, "GET", &url, None)?;
    let files: Vec<(String, String)> = list
        .body
        .get("files")
        .and_then(|f| f.as_array())
        .map(|a| a.iter().filter_map(|f| Some((f.get("id")?.as_str()?.to_string(), f.get("name")?.as_str()?.to_string()))).collect())
        .unwrap_or_default();
    let mut pruned = 0;
    for id in backups_to_delete(&files, tag, keep) {
        match send(token, "DELETE", &format!("{API}/files/{}", encode(id)), None) {
            Ok(_) => pruned += 1,
            // One that can't go now is tried again next time.
            Err(e) => log::warn!("an old Drive backup was not deleted: {e}"),
        }
    }
    Ok(pruned)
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
        let gone = backups_to_delete(&files, &tag("biz_A"), KEEP);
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
        assert_eq!(backups_to_delete(&files, &tag("biz_A"), KEEP), ["id1"]);
    }

    #[test]
    fn nothing_goes_when_there_are_few_copies() {
        let files = vec![file(1, &copy_named(1)), file(2, "other.txt")];
        assert!(backups_to_delete(&files, &tag("biz_A"), KEEP).is_empty());
    }

    #[test]
    fn folder_ids_with_query_characters_are_refused() {
        assert!(is_drive_id("1aB_-9"));
        for bad in ["", "x' or name contains 'a", "a b", "a'", "a/b", "a\\"] {
            assert!(!is_drive_id(bad), "{bad}");
        }
        let token = GoogleToken::new("x".into(), vec![SCOPE.into()]);
        assert_eq!(prune(&token, "x' in parents or '1", &tag("biz_A"), KEEP), Err(DriveError::Refused("bad folder id".into())));
    }

    #[test]
    fn nothing_is_sent_without_the_drive_permission() {
        use crate::sync::encrypted::{Made, RecoveryCode, encrypt};
        let token = GoogleToken::new("x".into(), vec!["openid".into(), "email".into()]);
        let made = Made { at: chrono::Utc::now(), app: "0.17.0".into(), schema: 12 };
        let copy = encrypt(&RecoveryCode::from_secret([1; 16]).key("biz_A"), "biz_A", b"books", &made).unwrap();
        assert_eq!(backup(&token, &copy, None), Err(DriveError::NotConnected));
    }
}
