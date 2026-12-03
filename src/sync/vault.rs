//! Secrets kept by Windows for the signed-in Windows user:
//!
//! - the cloud session, in Credential Manager (one entry per deployment), so
//!   it is never in a file next to the database or in a backup;
//! - ID photos kept for offline use, encrypted with DPAPI, so a copied file
//!   or another Windows user on the same PC can't read them;
//! - each business's Google Drive recovery code (B3 Q9), in Credential
//!   Manager, shown again only after Windows Hello says it's this user.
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

/// The Credential Manager entry for a deployment.
fn target(cloud: &str) -> String {
    format!("Acervus Finance/sync/{cloud}")
}

pub fn save(cloud: &str, stored: &Stored) -> Result<(), String> {
    let json = serde_json::to_vec(stored).map_err(|e| e.to_string())?;
    cred_write(&target(cloud), &stored.email, &json)
}

/// The remembered session, or `None` when there is none (or it can't be read).
pub fn load(cloud: &str) -> Option<Stored> {
    let bytes = cred_read(&target(cloud))?;
    serde_json::from_slice(&bytes).ok()
}

pub fn forget(cloud: &str) {
    cred_delete(&target(cloud));
}

/// The Credential Manager entry for a business's Google Drive recovery
/// code: never in the database, so never inside a backup.
fn drive_key_target(business: &str) -> String {
    format!("Acervus Finance/drive-key/{business}")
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
    let mut bytes = cred_read(&drive_key_target(business))?;
    let mut secret = [0u8; 16];
    let code = (bytes.len() == 16).then(|| {
        secret.copy_from_slice(&bytes);
        RecoveryCode::from_secret(secret)
    });
    encrypted::wipe(&mut bytes);
    encrypted::wipe(&mut secret);
    code
}

pub fn forget_drive_code(business: &str) {
    if !business.is_empty() {
        cred_delete(&drive_key_target(business));
    }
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
