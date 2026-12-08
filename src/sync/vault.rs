//! Secrets kept by Windows for the signed-in Windows user:
//!
//! - the cloud session, in Credential Manager (one entry per deployment), so
//!   it is never in a file next to the database or in a backup;
//! - ID photos kept for offline use, encrypted with DPAPI, so a copied file
//!   or another Windows user on the same PC can't read them;
//! - each business's Google Drive recovery code (B3 Q9), in Credential
//!   Manager, shown again only after Windows Hello says it's this user;
//!   after a new key (B3 Q9 5b-4), the old ones in an entry of their own,
//!   kept only to open older copies, and the new one, until the cloud
//!   confirms it, in another.
//!
//! Tests keep Credential Manager entries in memory, never in Windows.

use crate::sync::auth::Session;
use crate::sync::encrypted::{self, RecoveryCode};

#[cfg(not(test))]
use imp::{delete as cred_delete, read as cred_read, write as cred_write};
#[cfg(test)]
use memory::{delete as cred_delete, read as cred_read, write as cred_write};

/// What is remembered about a signed-in session.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Stored {
    pub email: String,
    #[serde(with = "session_text")]
    pub session: Session,
}

mod session_text {
    use super::Session;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(s: &Session, out: S) -> Result<S::Ok, S::Error> {
        out.serialize_str(s.as_str())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Session, D::Error> {
        Ok(Session::from_stored(String::deserialize(d)?))
    }
}

/// The start of every Credential Manager entry's name. Debug builds can
/// play a second PC on the same Windows user (`ACERVUS_PC`, a short name
/// of lowercase letters, digits and dashes): its entries, the session and
/// the Drive keys, are kept apart from the first's (its books need a
/// folder of their own too: `ACERVUS_DB`). It is also the window's title,
/// so the two windows can be told apart. Release builds and unit tests
/// never read it; a debug run of the integration tests with it set would
/// use the second PC's entries.
pub(crate) fn prefix() -> &'static str {
    static PREFIX: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    PREFIX.get_or_init(|| {
        let pc = if cfg!(debug_assertions) && !cfg!(test) { std::env::var("ACERVUS_PC").ok() } else { None };
        if let Some(pc) = &pc {
            log::warn!("playing another PC ({pc}): Credential Manager entries of its own");
        }
        prefix_for(pc.as_deref())
    })
}

/// The prefix for the PC named `pc` (see `prefix`); a name that isn't
/// short lowercase letters, digits and dashes is refused, so the app stops
/// rather than mixing two PCs' keys.
fn prefix_for(pc: Option<&str>) -> String {
    match pc {
        None => "Acervus Finance".into(),
        Some(pc) => {
            let fine = (1..=16).contains(&pc.len()) && pc.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
            assert!(fine, "ACERVUS_PC must be 1 to 16 lowercase letters, digits or dashes");
            format!("Acervus Finance (pc {pc})")
        }
    }
}

/// The Credential Manager entry for a deployment.
fn target(cloud: &str) -> String {
    format!("{}/sync/{cloud}", prefix())
}

pub fn save(cloud: &str, stored: &Stored) -> Result<(), String> {
    if crate::app::demo_active() {
        return Err("demo mode".into());
    }
    let json = serde_json::to_vec(stored).map_err(|e| e.to_string())?;
    cred_write(&target(cloud), &stored.email, &json)
}

/// The remembered session, or `None` when there is none (or it can't be read).
pub fn load(cloud: &str) -> Option<Stored> {
    if crate::app::demo_active() {
        return None;
    }
    let bytes = cred_read(&target(cloud))?;
    serde_json::from_slice(&bytes).ok()
}

pub fn forget(cloud: &str) {
    if crate::app::demo_active() {
        return;
    }
    cred_delete(&target(cloud));
}

/// The Credential Manager entry for a business's Google Drive recovery
/// code: never in the database, so never inside a backup.
fn drive_key_target(business: &str) -> String {
    format!("{}/drive-key/{business}", prefix())
}

/// Keeps `business`'s recovery code on this PC, for this Windows user.
pub fn save_drive_code(business: &str, code: &RecoveryCode) -> Result<(), String> {
    if business.is_empty() {
        return Err("no business".into());
    }
    cred_write(&drive_key_target(business), "Google Drive backups", code.secret())
}

/// `business`'s recovery code on this PC, or `None` (none kept, or an entry
/// that isn't one). For the app's own backups; before showing it to a
/// person, `confirm_it_is_you`. Any program running as this Windows user can
/// read the entry too: Windows Hello guards what the app shows, not the entry.
pub fn drive_code(business: &str) -> Option<RecoveryCode> {
    if business.is_empty() {
        return None;
    }
    read_code(&drive_key_target(business))
}

/// The one code in the entry `target`, or `None`.
fn read_code(target: &str) -> Option<RecoveryCode> {
    let mut bytes = cred_read(target)?;
    let code = (bytes.len() == 16).then(|| code_of(&bytes));
    encrypted::wipe(&mut bytes);
    code
}

/// The code of 16 bytes.
fn code_of(bytes: &[u8]) -> RecoveryCode {
    let mut secret = [0u8; 16];
    secret.copy_from_slice(bytes);
    let code = RecoveryCode::from_secret(secret);
    encrypted::wipe(&mut secret);
    code
}

pub fn forget_drive_code(business: &str) {
    if !business.is_empty() {
        cred_delete(&drive_key_target(business));
    }
}

/// How many old codes a business keeps: far more than anyone makes, and
/// well inside what one Credential Manager entry holds (2,560 bytes).
pub const OLD_MAX: usize = 100;

/// The entry for `business`'s old codes, one after another, 16 bytes each.
fn old_target(business: &str) -> String {
    format!("{}/drive-key-old/{business}", prefix())
}

/// The entry for the new code made on this PC, until the cloud names it.
fn next_target(business: &str) -> String {
    format!("{}/drive-key-next/{business}", prefix())
}

/// `business`'s old codes, kept after a new key only to open older copies
/// (nothing is encrypted with them again). An entry that isn't a list of
/// codes is an error, never read as none: it is never written over.
pub fn old_drive_codes(business: &str) -> Result<Vec<RecoveryCode>, String> {
    if business.is_empty() {
        return Err("no business".into());
    }
    let Some(mut bytes) = cred_read(&old_target(business)) else { return Ok(Vec::new()) };
    let codes = (bytes.len() % 16 == 0 && bytes.len() <= OLD_MAX * 16)
        .then(|| bytes.as_chunks::<16>().0.iter().map(|c| code_of(c)).collect())
        .ok_or_else(|| "the old recovery keys can't be read".to_string());
    encrypted::wipe(&mut bytes);
    codes
}

/// Adds `code` to `business`'s old codes (once), read back before it
/// counts. Refused when the list is full or can't be read: an old code is
/// never dropped to make room.
pub fn keep_old_drive_code(business: &str, code: &RecoveryCode) -> Result<(), String> {
    let old = old_drive_codes(business)?;
    if old.iter().any(|c| c.secret() == code.secret()) {
        return Ok(());
    }
    if old.len() >= OLD_MAX {
        return Err("full".into());
    }
    let mut bytes: Vec<u8> = old.iter().flat_map(|c| *c.secret()).chain(*code.secret()).collect();
    let written = cred_write(&old_target(business), "Google Drive backups (old keys)", &bytes);
    encrypted::wipe(&mut bytes);
    written?;
    match old_drive_codes(business) {
        Ok(read) if read.len() == old.len() + 1 && read.iter().any(|c| c.secret() == code.secret()) => Ok(()),
        _ => Err("not read back".into()),
    }
}

/// Every code that may open `business`'s copies: the one in use first,
/// then the old ones. For opening copies only, never for making them.
pub fn drive_codes(business: &str) -> Vec<RecoveryCode> {
    let old = old_drive_codes(business).unwrap_or_else(|e| {
        log::warn!("old Drive recovery keys not read: {e}");
        Vec::new()
    });
    drive_code(business).into_iter().chain(old).collect()
}

/// Makes `code` the one in use for `business`. The one in use before, if
/// another, is added to the old codes first, so it is never lost; the new
/// one is read back before it counts.
pub fn replace_drive_code(business: &str, code: &RecoveryCode) -> Result<(), String> {
    if let Some(current) = drive_code(business) {
        if current.secret() == code.secret() {
            return Ok(());
        }
        keep_old_drive_code(business, &current)?;
    }
    save_drive_code(business, code)?;
    match drive_code(business) {
        Some(read) if read.secret() == code.secret() => Ok(()),
        _ => Err("not read back".into()),
    }
}

/// Keeps the new code made on this PC (B3 Q9 5b-4) until the cloud names
/// it, read back before it counts.
pub fn save_next_drive_code(business: &str, code: &RecoveryCode) -> Result<(), String> {
    if business.is_empty() {
        return Err("no business".into());
    }
    cred_write(&next_target(business), "Google Drive backups (new key)", code.secret())?;
    match next_drive_code(business) {
        Some(read) if read.secret() == code.secret() => Ok(()),
        _ => Err("not read back".into()),
    }
}

/// The new code made on this PC that the cloud hasn't confirmed yet.
pub fn next_drive_code(business: &str) -> Option<RecoveryCode> {
    if business.is_empty() {
        return None;
    }
    read_code(&next_target(business))
}

pub fn forget_next_drive_code(business: &str) {
    if !business.is_empty() {
        cred_delete(&next_target(business));
    }
}

/// Tests only: the app never forgets old codes.
#[cfg(test)]
pub fn forget_old_drive_codes(business: &str) {
    cred_delete(&old_target(business));
}

/// Moves the new code waiting here to the old codes: one the cloud may
/// yet name (an answer can land late) is never dropped. It stays waiting
/// if it can't be kept with them.
pub fn retire_next_drive_code(business: &str) -> Result<(), String> {
    let Some(next) = next_drive_code(business) else { return Ok(()) };
    keep_old_drive_code(business, &next)?;
    forget_next_drive_code(business);
    Ok(())
}

/// What Windows Hello said when asked whether this is the PC's user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirmed {
    Yes,
    Cancelled,
    /// No PIN, fingerprint or face set up (or turned off by policy).
    NotSetUp,
    /// Busy, or too many tries.
    No,
    /// Windows couldn't ask.
    Failed(String),
}

/// Asks Windows Hello (PIN, fingerprint or face) whether the person at the
/// PC is this Windows user, over `window` (its handle) when given. Waits for
/// the answer: call it off the UI thread.
pub fn confirm_it_is_you(window: Option<isize>, message: &str) -> Confirmed {
    imp::confirm(window, message)
}

#[cfg(windows)]
fn confirmed(answer: windows::Security::Credentials::UI::UserConsentVerificationResult) -> Confirmed {
    use windows::Security::Credentials::UI::UserConsentVerificationResult as R;
    match answer {
        R::Verified => Confirmed::Yes,
        R::Canceled => Confirmed::Cancelled,
        R::DeviceNotPresent | R::NotConfiguredForUser | R::DisabledByPolicy => Confirmed::NotSetUp,
        _ => Confirmed::No,
    }
}

/// Credential Manager for tests: in memory, so no test reads or writes the
/// real one.
#[cfg(test)]
mod memory {
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        /// One store per test (each runs on its own thread), so a code one
        /// test keeps is never seen by another.
        static STORE: RefCell<HashMap<String, Vec<u8>>> = RefCell::default();
    }

    pub fn write(target: &str, _: &str, blob: &[u8]) -> Result<(), String> {
        STORE.with_borrow_mut(|s| s.insert(target.into(), blob.to_vec()));
        Ok(())
    }

    pub fn read(target: &str) -> Option<Vec<u8>> {
        STORE.with_borrow(|s| s.get(target).cloned())
    }

    pub fn delete(target: &str) {
        STORE.with_borrow_mut(|s| s.remove(target));
    }
}

/// `data` encrypted for the current Windows user.
pub fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
    imp::protect(data)
}

/// The original bytes of something `protect` encrypted, for the same Windows
/// user.
pub fn unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
    imp::unprotect(data)
}

/// Fills `buf` from Windows' cryptographic random generator: the recovery
/// codes and nonces of encrypted Drive copies (`sync::encrypted`).
pub fn random(buf: &mut [u8]) -> Result<(), String> {
    imp::random(buf)
}

/// A value nobody can guess (Windows' cryptographic random generator), as
/// `len` letters and digits.
pub fn random_token(len: usize) -> Result<String, String> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut out = String::with_capacity(len);
    while out.len() < len {
        let mut bytes = [0u8; 64];
        imp::random(&mut bytes)?;
        // 248 = 4 × 62: dropping larger bytes keeps every letter equally likely.
        out.extend(bytes.iter().filter(|&&b| b < 248).map(|&b| ALPHABET[(b % 62) as usize] as char).take(len - out.len()));
    }
    Ok(out)
}

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Credentials::{
        CRED_FLAGS, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW,
    };
    use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
    use windows::core::{HSTRING, PCWSTR, PWSTR};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    #[cfg_attr(test, allow(dead_code))]
    pub fn write(target: &str, user: &str, blob: &[u8]) -> Result<(), String> {
        let mut target = wide(target);
        let mut user = wide(user);
        let mut blob = blob.to_vec();
        let cred = CREDENTIALW {
            Flags: CRED_FLAGS(0),
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_mut_ptr()),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: PWSTR(user.as_mut_ptr()),
            ..Default::default()
        };
        // SAFETY: every pointer refers to a buffer that lives until the call
        // returns; Windows copies what it keeps.
        let written = unsafe { CredWriteW(&cred, 0) }.map_err(|e| e.message());
        crate::sync::encrypted::wipe(&mut blob);
        written
    }

    #[cfg_attr(test, allow(dead_code))]
    pub fn read(target: &str) -> Option<Vec<u8>> {
        let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: on success Windows hands back one allocation, read here and
        // released with CredFree.
        unsafe {
            CredReadW(&HSTRING::from(target), CRED_TYPE_GENERIC, None, &mut cred).ok()?;
            let c = &*cred;
            // An empty entry may have no blob at all: never a slice of null.
            let bytes = if c.CredentialBlob.is_null() || c.CredentialBlobSize == 0 {
                Vec::new()
            } else {
                std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
            };
            CredFree(cred as *const _);
            Some(bytes)
        }
    }

    #[cfg_attr(test, allow(dead_code))]
    pub fn delete(target: &str) {
        // SAFETY: a plain call with a string that outlives it. A missing entry
        // is fine.
        let _ = unsafe { CredDeleteW(&HSTRING::from(target), CRED_TYPE_GENERIC, None) };
    }

    fn crypt(data: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: `input` points at `data` for the duration of the call; the
        // output is one LocalAlloc'd buffer, copied and then freed.
        unsafe {
            if encrypt {
                CryptProtectData(&input, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            } else {
                CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            }
            .map_err(|e| e.message())?;
            let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(Some(HLOCAL(out.pbData as _)));
            Ok(bytes)
        }
    }

    pub fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
        crypt(data, true)
    }

    pub fn unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
        crypt(data, false)
    }

    pub fn random(buf: &mut [u8]) -> Result<(), String> {
        use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
        // SAFETY: Windows fills `buf`, which outlives the call.
        unsafe { BCryptGenRandom(None, buf, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().map_err(|e| e.message())
    }

    pub fn confirm(window: Option<isize>, message: &str) -> super::Confirmed {
        use windows::Security::Credentials::UI::UserConsentVerifier;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::System::WinRT::IUserConsentVerifierInterop;

        let message = HSTRING::from(message);
        let asked = match window {
            // Over the app's window, so the prompt comes to the front.
            Some(h) => windows::core::factory::<UserConsentVerifier, IUserConsentVerifierInterop>()
                // SAFETY: `h` is the handle of the app's open window; Windows
                // copies the message.
                .and_then(|interop| unsafe {
                    for_window(UserConsentVerifier::RequestVerificationAsync, &interop, HWND(h as *mut _), &message)
                }),
            None => UserConsentVerifier::RequestVerificationAsync(&message),
        };
        match asked.and_then(|answer| answer.join()) {
            Ok(answer) => super::confirmed(answer),
            Err(e) => super::Confirmed::Failed(e.message()),
        }
    }

    /// The window-owned request, typed like `_like`'s answer (the async type
    /// lives in a crate this one doesn't name directly).
    unsafe fn for_window<T: windows::core::Interface>(
        _like: fn(&HSTRING) -> windows::core::Result<T>,
        interop: &windows::Win32::System::WinRT::IUserConsentVerifierInterop,
        window: windows::Win32::Foundation::HWND,
        message: &HSTRING,
    ) -> windows::core::Result<T> {
        // SAFETY: as for the caller.
        unsafe { interop.RequestVerificationForWindowAsync(window, message) }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn write(_: &str, _: &str, _: &[u8]) -> Result<(), String> {
        Err("sync needs Windows".into())
    }
    pub fn read(_: &str) -> Option<Vec<u8>> {
        None
    }
    pub fn delete(_: &str) {}
    pub fn protect(_: &[u8]) -> Result<Vec<u8>, String> {
        Err("sync needs Windows".into())
    }
    pub fn unprotect(_: &[u8]) -> Result<Vec<u8>, String> {
        Err("sync needs Windows".into())
    }
    pub fn random(_: &mut [u8]) -> Result<(), String> {
        Err("sync needs Windows".into())
    }
    pub fn confirm(_: Option<isize>, _: &str) -> super::Confirmed {
        super::Confirmed::Failed("needs Windows".into())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::sync::encrypted::RecoveryCode;

    /// A debug build playing a second PC (`ACERVUS_PC`) keeps its entries
    /// apart; tests and the first PC keep the usual names.
    #[test]
    fn a_second_pc_in_a_debug_build_keeps_its_own_entries() {
        assert_eq!(prefix(), "Acervus Finance", "tests never read ACERVUS_PC");
        assert_eq!(prefix_for(None), "Acervus Finance");
        assert_eq!(prefix_for(Some("pc2")), "Acervus Finance (pc pc2)");
        for bad in ["", "PC2", "pc 2", "pc/2", "a-very-long-pc-name"] {
            assert!(std::panic::catch_unwind(|| prefix_for(Some(bad))).is_err(), "{bad:?}");
        }
    }

    /// B3 Q9: each business's Drive code has its own entry, read back as it
    /// was saved; forgetting one leaves the others. (Tests use a store in
    /// memory, never the real Credential Manager.)
    #[test]
    fn a_drive_code_is_kept_per_business_and_read_back() {
        let (a, b) = (RecoveryCode::from_secret([1; 16]), RecoveryCode::from_secret([2; 16]));
        save_drive_code("q9_biz_a", &a).unwrap();
        save_drive_code("q9_biz_b", &b).unwrap();
        assert_eq!(drive_code("q9_biz_a").unwrap().secret(), a.secret());
        assert_eq!(drive_code("q9_biz_b").unwrap().secret(), b.secret());
        forget_drive_code("q9_biz_a");
        assert!(drive_code("q9_biz_a").is_none());
        assert_eq!(drive_code("q9_biz_b").unwrap().secret(), b.secret());
        assert!(drive_code("q9_never_saved").is_none());
    }

    #[test]
    fn a_drive_entry_is_named_by_its_business_and_holds_only_the_codes_bits() {
        save_drive_code("q9_biz_c", &RecoveryCode::from_secret([3; 16])).unwrap();
        assert_eq!(cred_read("Acervus Finance/drive-key/q9_biz_c").unwrap(), vec![3; 16]);
        // Anything else in that entry is no code.
        for wrong in [&[][..], &[4; 15][..], &[4; 17][..]] {
            cred_write("Acervus Finance/drive-key/q9_biz_d", "x", wrong).unwrap();
            assert!(drive_code("q9_biz_d").is_none(), "{} bytes", wrong.len());
        }
        // No business, no entry.
        assert!(save_drive_code("", &RecoveryCode::from_secret([5; 16])).is_err());
        assert!(cred_read("Acervus Finance/drive-key/").is_none());
        assert!(drive_code("").is_none());
    }

    /// B3 Q9 5b-4: old codes are added once, read back, never dropped to
    /// make room, and an entry that isn't a list is never written over.
    #[test]
    fn old_codes_are_kept_once_and_never_dropped() {
        let code = |n: u8| RecoveryCode::from_secret([n; 16]);
        assert!(old_drive_codes("q9_old_a").unwrap().is_empty());
        keep_old_drive_code("q9_old_a", &code(1)).unwrap();
        keep_old_drive_code("q9_old_a", &code(2)).unwrap();
        keep_old_drive_code("q9_old_a", &code(1)).unwrap();
        let secrets = |b: &str| old_drive_codes(b).unwrap().iter().map(|c| *c.secret()).collect::<Vec<_>>();
        assert_eq!(secrets("q9_old_a"), vec![[1; 16], [2; 16]]);
        assert!(old_drive_codes("q9_old_b").unwrap().is_empty(), "per business");
        // Full: refused, nothing dropped.
        for n in 0..OLD_MAX as u8 {
            let mut secret = [7u8; 16];
            secret[0] = n;
            keep_old_drive_code("q9_old_c", &RecoveryCode::from_secret(secret)).unwrap();
        }
        assert_eq!(keep_old_drive_code("q9_old_c", &code(200)), Err("full".into()));
        assert_eq!(old_drive_codes("q9_old_c").unwrap().len(), OLD_MAX);
        // An entry that isn't a list: an error, and left as it is.
        cred_write("Acervus Finance/drive-key-old/q9_old_d", "x", &[9; 17]).unwrap();
        assert!(old_drive_codes("q9_old_d").is_err());
        assert!(keep_old_drive_code("q9_old_d", &code(3)).is_err());
        assert_eq!(cred_read("Acervus Finance/drive-key-old/q9_old_d").unwrap(), vec![9; 17]);
        assert!(old_drive_codes("").is_err() && keep_old_drive_code("", &code(1)).is_err());
    }

    /// A new code in use: the one before goes to the old codes first, and
    /// both still open copies (the one in use first).
    #[test]
    fn a_replaced_code_is_kept_as_an_old_one_first() {
        let (a, b, c) = (RecoveryCode::from_secret([1; 16]), RecoveryCode::from_secret([2; 16]), RecoveryCode::from_secret([3; 16]));
        replace_drive_code("q9_rep", &a).unwrap();
        assert!(old_drive_codes("q9_rep").unwrap().is_empty(), "none before");
        replace_drive_code("q9_rep", &a).unwrap();
        assert!(old_drive_codes("q9_rep").unwrap().is_empty(), "the same one: nothing to keep");
        replace_drive_code("q9_rep", &b).unwrap();
        replace_drive_code("q9_rep", &c).unwrap();
        assert_eq!(drive_code("q9_rep").unwrap().secret(), c.secret());
        let all: Vec<_> = drive_codes("q9_rep").iter().map(|c| *c.secret()).collect();
        assert_eq!(all, vec![[3; 16], [1; 16], [2; 16]]);
        // The old list can't be read: the one in use stays.
        cred_write("Acervus Finance/drive-key-old/q9_rep", "x", &[9; 5]).unwrap();
        assert!(replace_drive_code("q9_rep", &a).is_err());
        assert_eq!(drive_code("q9_rep").unwrap().secret(), c.secret());
    }

    #[test]
    fn a_new_code_waits_in_its_own_entry() {
        let code = RecoveryCode::from_secret([4; 16]);
        assert!(next_drive_code("q9_next").is_none());
        save_next_drive_code("q9_next", &code).unwrap();
        assert_eq!(next_drive_code("q9_next").unwrap().secret(), code.secret());
        assert!(drive_code("q9_next").is_none(), "not the one in use");
        forget_next_drive_code("q9_next");
        assert!(next_drive_code("q9_next").is_none());
        assert!(save_next_drive_code("", &code).is_err());
        // Retired: with the old codes, never lost; kept waiting if it can't be.
        save_next_drive_code("q9_next", &code).unwrap();
        retire_next_drive_code("q9_next").unwrap();
        assert!(next_drive_code("q9_next").is_none());
        assert_eq!(old_drive_codes("q9_next").unwrap().iter().map(|c| *c.secret()).collect::<Vec<_>>(), vec![[4; 16]]);
        save_next_drive_code("q9_next_b", &code).unwrap();
        cred_write("Acervus Finance/drive-key-old/q9_next_b", "x", &[9; 3]).unwrap();
        assert!(retire_next_drive_code("q9_next_b").is_err());
        assert_eq!(next_drive_code("q9_next_b").unwrap().secret(), code.secret());
        assert_eq!(retire_next_drive_code("q9_none"), Ok(()));
    }

    #[test]
    fn the_windows_hello_answer_says_whether_to_show_the_code() {
        use windows::Security::Credentials::UI::UserConsentVerificationResult as R;
        assert_eq!(confirmed(R::Verified), Confirmed::Yes);
        assert_eq!(confirmed(R::Canceled), Confirmed::Cancelled);
        for not_set_up in [R::DeviceNotPresent, R::NotConfiguredForUser, R::DisabledByPolicy] {
            assert_eq!(confirmed(not_set_up), Confirmed::NotSetUp);
        }
        for no in [R::DeviceBusy, R::RetriesExhausted, R(99)] {
            assert_eq!(confirmed(no), Confirmed::No);
        }
    }

    /// Shows the real Windows Hello prompt (PIN, fingerprint or face) without
    /// a window: `cargo test -- --ignored windows_hello_prompt`. Answer or
    /// cancel it; anything but a failure to ask passes.
    #[test]
    #[ignore]
    fn windows_hello_prompt() {
        let answer = confirm_it_is_you(None, "Acervus test: confirm it's you");
        eprintln!("Windows Hello answered {answer:?}");
        assert!(!matches!(answer, Confirmed::Failed(_)), "{answer:?}");
    }

    #[test]
    fn photos_round_trip_and_are_not_stored_in_the_clear() {
        let photo = b"\xff\xd8\xff not really a jpeg";
        let sealed = protect(photo).unwrap();
        assert!(!sealed.windows(photo.len()).any(|w| w == photo));
        assert_eq!(unprotect(&sealed).unwrap(), photo);
        assert!(unprotect(b"garbage").is_err());
    }

    #[test]
    fn random_tokens_are_letters_and_digits_and_differ() {
        let a = random_token(40).unwrap();
        assert_eq!(a.len(), 40);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_ne!(a, random_token(40).unwrap());
    }

    /// The real Credential Manager, by hand only (tests never touch it):
    /// `cargo test -- --ignored credential_manager_round_trip`. It writes one
    /// test entry and deletes it.
    #[test]
    #[ignore]
    fn credential_manager_round_trip() {
        let target = format!("Acervus Finance/test/{}", std::process::id());
        imp::write(&target, "test", &[7; 16]).unwrap();
        let full = imp::read(&target);
        // An empty entry: read as empty, never from a null blob.
        imp::write(&target, "test", &[]).unwrap();
        let empty = imp::read(&target);
        imp::delete(&target);
        let gone = imp::read(&target);
        assert_eq!((full, empty, gone), (Some(vec![7; 16]), Some(vec![]), None));
    }

    #[test]
    fn sessions_are_kept_and_forgotten() {
        let cloud = format!("test://vault-{}", std::process::id());
        let stored = Stored { email: "test@example.com".into(), session: Session::from_stored("a=1; b=2".into()) };
        save(&cloud, &stored).unwrap();
        assert_eq!(load(&cloud), Some(stored));
        forget(&cloud);
        assert_eq!(load(&cloud), None);
    }
}
