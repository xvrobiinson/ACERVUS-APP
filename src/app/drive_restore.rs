//! Restoring an encrypted Google Drive copy (`.acvb`, B3 Q9) over the cloud
//! business open on this PC. The copy's header is read first: a copy of
//! another business is refused before any key is used. The key is this
//! PC's for the business when its id matches; otherwise the Owner types the
//! recovery key the copy was made with, which opens that copy only and is
//! never kept (the owner's call, 2026-12-03: a key kept from an old copy
//! could restart backups under an old key). The books are decrypted into the
//! app's own temp folder and go through the same two-step restore (S6) as
//! any backup; the decrypted file is deleted when the restore window
//! closes, and any left behind (a crash) at the next launch.

use std::path::{Path, PathBuf};

use gpui_kit::*;

use super::VzApp;
use super::drive::{LEFT_BEHIND, sweep, temp_copy_name};
use crate::i18n::t;
use crate::sync::encrypted::{self, OpenError, RecoveryCode};
use crate::sync::vault;
use crate::sync::wire::Need;
use crate::tr;

/// The app's own folder for copies decrypted for a restore.
pub(super) fn restore_temp() -> PathBuf {
    #[cfg(test)]
    if let Some(dir) = tests::TEMP.with(|t| t.borrow().clone()) {
        return dir;
    }
    std::env::temp_dir().join("acervus-restore")
}

/// Deletes copies a restore left decrypted (a crash). One younger than 10
/// minutes may be another window's restore and stays until the next launch.
pub fn sweep_restore_temp() {
    sweep(&restore_temp(), LEFT_BEHIND);
}

/// Deletes this run's decrypted copies as the app quits (a restore window
/// still open); other windows' copies stay.
pub fn forget_restore_copies() {
    forget_copies_of(&restore_temp(), std::process::id());
}

fn forget_copies_of(dir: &Path, process: u32) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let process = process.to_string();
    for entry in entries.flatten() {
        // `<tag>-<process>-<nanos>.db` (`temp_copy_name`).
        if entry.file_name().to_string_lossy().split('-').nth(1) == Some(process.as_str())
            && let Err(e) = std::fs::remove_file(entry.path())
        {
            log::warn!("a decrypted backup was not deleted: {}", e.kind());
        }
    }
}

/// A Drive copy's books, decrypted for a restore, and when the copy was
/// made (authenticated). The file is deleted when this is dropped.
pub(crate) struct DecryptedCopy {
    path: PathBuf,
    made: chrono::DateTime<chrono::Utc>,
}

impl DecryptedCopy {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn made(&self) -> chrono::DateTime<chrono::Utc> {
        self.made
    }
}

impl Drop for DecryptedCopy {
    /// Deletes the books and any file SQLite kept beside them while they
    /// were read (copies are single files, but nothing readable stays).
    fn drop(&mut self) {
        let files = ["", "-wal", "-shm", "-journal"].map(|end| {
            let mut file = self.path.clone().into_os_string();
            file.push(end);
            PathBuf::from(file)
        });
        for file in files {
            if let Err(e) = std::fs::remove_file(&file)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                log::warn!("a decrypted backup was not deleted: {}", e.kind());
            }
        }
    }
}

/// What opening a copy found.
pub(crate) enum Opened {
    /// The books, ready for the two-step restore.
    Plain(DecryptedCopy),
    /// The copy needs the recovery key of this key id.
    NeedsKey(String),
}

/// Whether the file at `path` is an encrypted Acervus copy (by its first
/// bytes, never its name).
pub(crate) fn is_encrypted_copy(path: &Path) -> bool {
    use std::io::Read as _;
    let mut magic = [0u8; 8];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut magic)).is_ok() && &magic == encrypted::MAGIC
}

/// Why a copy didn't open, in the person's words.
fn not_opened(e: OpenError) -> String {
    match e {
        OpenError::NotABackup => t(
            "This file isn't an Acervus backup, or it's damaged. Nothing changed.",
            "Este archivo no es una copia de Acervus, o está dañado. Nada cambió.",
        ),
        OpenError::Newer => t(
            "This backup was made by a newer version of Acervus. Update the app, then restore it.",
            "Esta copia se hizo con una versión más nueva de Acervus. Actualiza la app y luego restáurala.",
        ),
        OpenError::TooLarge => {
            t("This backup is over 512 MB, too large to restore.", "Esta copia pasa de 512 MB, demasiado grande para restaurarla.")
        }
        OpenError::OtherBusiness => t(
            "This backup is of another business. Open that business to restore it.",
            "Esta copia es de otro negocio. Abre ese negocio para restaurarla.",
        ),
        OpenError::WrongKey => t("This key doesn't open this backup.", "Esta clave no abre esta copia."),
        OpenError::Damaged => t(
            "This backup was changed or damaged, so it can't be restored. Nothing changed.",
            "Esta copia fue cambiada o está dañada, así que no se puede restaurar. Nada cambió.",
        ),
    }
    .to_string()
}

/// Opens the copy at `path` for `business` with whichever of `codes` it
/// was made with, into `dir`.
pub(crate) fn open_copy(path: &Path, business: &str, codes: &[RecoveryCode], dir: &Path) -> Result<Opened, String> {
    open_copy_within(path, business, codes, dir, encrypted::MAX_PLAIN)
}

fn open_copy_within(path: &Path, business: &str, codes: &[RecoveryCode], dir: &Path, limit: usize) -> Result<Opened, String> {
    let unread = |e: std::io::Error| {
        let why = e.kind().to_string();
        tr!("This backup couldn't be read ({why}). Nothing changed.", "No se pudo leer esta copia ({why}). Nada cambió.")
    };
    // The size first, so a huge file is never read into memory.
    let len = std::fs::metadata(path).map_err(unread)?.len();
    if len > (limit + encrypted::HEAD + 16) as u64 {
        return Err(not_opened(OpenError::TooLarge));
    }
    let file = std::fs::read(path).map_err(unread)?;
    open_bytes(&file, business, codes, dir)
}

/// Opens a copy's bytes for `business` with whichever of `codes` its
/// header names (the one in use, or an old one kept after a new key),
/// into `dir`. The decryption itself proves it.
fn open_bytes(file: &[u8], business: &str, codes: &[RecoveryCode], dir: &Path) -> Result<Opened, String> {
    // Not yet authenticated: only used to refuse early and pick the key.
    let header = encrypted::read_header(file).map_err(not_opened)?;
    if header.business != business {
        return Err(not_opened(OpenError::OtherBusiness));
    }
    let Some(key) = codes.iter().map(|c| c.key(business)).find(|k| k.id() == header.key_id) else {
        return Ok(Opened::NeedsKey(header.key_id));
    };
    let mut plain = encrypted::decrypt(&key, business, file).map_err(not_opened)?;
    // Decrypted: the header, `made` included, is authentic now.
    let made = chrono::DateTime::parse_from_rfc3339(&header.made).map(|d| d.to_utc());
    let failed = |e: std::io::Error| {
        let why = e.kind().to_string();
        tr!(
            "The backup couldn't be opened for the restore ({why}). Nothing changed.",
            "No se pudo abrir la copia para restaurarla ({why}). Nada cambió."
        )
    };
    let written = made.map_err(|_| not_opened(OpenError::NotABackup)).and_then(|made| {
        use std::io::Write as _;
        let path = dir.join(temp_copy_name(business, std::process::id(), std::time::SystemTime::now()));
        // A new file only: never one already there under that name.
        let mut file = std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::OpenOptions::new().write(true).create_new(true).open(&path))
            .map_err(failed)?;
        // From here the file is ours: dropping `copy` on a failed write deletes it.
        let copy = DecryptedCopy { path, made };
        let wrote = file.write_all(&plain);
        drop(file);
        wrote.map(|()| copy).map_err(failed)
    });
    encrypted::wipe(&mut plain);
    written.map(Opened::Plain)
}

/// Whether one of `copies` (a business's newest encrypted copies in Drive,
/// newest first) opens with `code` into whole books of `business`: proof
/// the backups in Drive can be restored, not merely that they went up.
/// When the newest that does was made; `None` if none does. A copy Drive
/// refused (too large, gone since the listing) is passed over; no
/// connection ends the check. The books are decrypted into `dir` to be
/// checked, then deleted.
pub(crate) fn recoverable(
    copies: impl IntoIterator<Item = Result<Vec<u8>, crate::sync::drive::DriveError>>,
    business: &str,
    code: &RecoveryCode,
    dir: &Path,
) -> Result<Option<chrono::DateTime<chrono::Utc>>, crate::sync::drive::DriveError> {
    use crate::sync::drive::DriveError;
    let mut refused = None;
    for copy in copies {
        let copy = match copy {
            Ok(copy) => copy,
            Err(e @ DriveError::Refused(_)) => {
                refused = Some(e);
                continue;
            }
            Err(e) => return Err(e),
        };
        let Ok(Opened::Plain(opened)) = open_bytes(&copy, business, std::slice::from_ref(code), dir) else { continue };
        let whole = crate::services::Store::inspect_backup(opened.path()).is_ok();
        let ours = crate::sync::replica::file_link(opened.path()).ok().flatten().is_some_and(|l| l.business_id == business);
        if whole && ours {
            return Ok(Some(opened.made()));
        }
    }
    // Only refusals and copies that don't open: Drive's words, if any.
    refused.map_or(Ok(None), Err)
}

impl VzApp {
    /// The cloud business open on this PC.
    fn open_business(&self) -> Option<String> {
        self.store.cloud_link().ok().flatten().map(|l| l.business_id)
    }

    /// Restores an encrypted Drive copy over the cloud business open here,
    /// with this PC's recovery key for it, or an old one kept here after a
    /// new key, if one opens the copy.
    pub(crate) fn restore_encrypted(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(business) = self.open_business() else {
            return self.notify_error(crate::sync::refusal::cloud_backup_here(), window, cx);
        };
        let codes = vault::drive_codes(&business);
        self.open_encrypted(path, business, codes, false, window, cx);
    }

    /// Opens the copy at `path` with one of `codes` (`typed`: the Owner
    /// entered it) on a background thread, then the two-step restore.
    pub(crate) fn open_encrypted(
        &mut self,
        path: PathBuf,
        business: String,
        codes: Vec<RecoveryCode>,
        typed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = restore_temp();
        // The codes go to the background thread and are wiped there.
        let task = cx.background_spawn(async move {
            let opened = open_copy(&path, &business, &codes, &dir);
            (path, business, opened)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (path, business, opened) = task.await;
            let _ = this.update_in(cx, |app, window, cx| app.encrypted_opened(path, business, typed, opened, window, cx));
        })
        .detach();
    }

    fn encrypted_opened(
        &mut self,
        path: PathBuf,
        business: String,
        typed: bool,
        opened: Result<Opened, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The person or the business may have changed while it was read; a
        // decrypted copy is deleted as it's dropped here.
        if !self.can(Need::Restore) || self.open_business().as_deref() != Some(business.as_str()) {
            return;
        }
        match opened {
            Err(why) => self.notify_error(why, window, cx),
            Ok(Opened::NeedsKey(key_id)) if !typed => self.open_backup_key(path, business, key_id, window, cx),
            Ok(Opened::NeedsKey(_)) => self.notify_error(not_opened(OpenError::WrongKey), window, cx),
            Ok(Opened::Plain(copy)) => {
                let source = copy.path().to_path_buf();
                self.open_cloud_restore(source, Some(copy), window, cx);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use core::prelude::v1::test;
    use std::cell::RefCell;

    use super::*;
    use crate::sync::encrypted::Made;

    thread_local! {
        /// This test thread's folder for decrypted copies.
        pub(crate) static TEMP: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    }

    /// Decrypted copies go to `dir` on this test thread.
    pub(crate) fn decrypt_into(dir: &Path) {
        TEMP.with(|t| *t.borrow_mut() = Some(dir.to_path_buf()));
    }

    /// `plain` encrypted as `business`'s copy with `code`, saved at `path`.
    pub(crate) fn copy_at(path: &Path, business: &str, code: &RecoveryCode, plain: &[u8]) -> String {
        let made = Made { at: "2026-11-30T13:45:00Z".parse().unwrap(), app: "0.17.0".into(), schema: 9 };
        let copy = encrypted::encrypt(&code.key(business), business, plain, &made).unwrap();
        std::fs::write(path, copy.bytes()).unwrap();
        code.key(business).id()
    }

    fn files_in(dir: &Path) -> usize {
        std::fs::read_dir(dir).map(|d| d.count()).unwrap_or(0)
    }

    /// The right key: the books, decrypted into the folder, with when the
    /// copy was made; gone once dropped.
    #[test]
    fn a_copy_opens_with_its_key_and_is_deleted_after() {
        let dir = tempfile::tempdir().unwrap();
        let (path, temp) = (dir.path().join("copy.acvb"), dir.path().join("temp"));
        let code = RecoveryCode::generate().unwrap();
        copy_at(&path, "biz1", &code, b"the books");
        let Ok(Opened::Plain(copy)) = open_copy(&path, "biz1", std::slice::from_ref(&code), &temp) else { panic!("opened") };
        assert!(copy.path().starts_with(&temp));
        assert_eq!(std::fs::read(copy.path()).unwrap(), b"the books");
        assert_eq!(copy.made().to_rfc3339(), "2026-11-30T13:45:00+00:00");
        let kept = copy.path().to_path_buf();
        drop(copy);
        assert!(!kept.exists());
        assert_eq!(files_in(&temp), 0);
    }

    /// Another business's copy is refused before any key is tried, even
    /// with the key it was made with.
    #[test]
    fn a_copy_of_another_business_is_refused_before_any_key() {
        let dir = tempfile::tempdir().unwrap();
        let (path, temp) = (dir.path().join("copy.acvb"), dir.path().join("temp"));
        let code = RecoveryCode::generate().unwrap();
        copy_at(&path, "biz2", &code, b"the books");
        for key in [&[][..], std::slice::from_ref(&code)] {
            let Err(why) = open_copy(&path, "biz1", key, &temp) else { panic!("refused") };
            assert!(why.contains("another business"), "{why}");
        }
        assert!(!temp.exists(), "nothing written");
    }

    /// Without this PC's key, or with another, the copy asks for its own key.
    #[test]
    fn without_its_key_a_copy_asks_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let (path, temp) = (dir.path().join("copy.acvb"), dir.path().join("temp"));
        let code = RecoveryCode::generate().unwrap();
        let key_id = copy_at(&path, "biz1", &code, b"the books");
        let other = RecoveryCode::generate().unwrap();
        for key in [&[][..], std::slice::from_ref(&other)] {
            match open_copy(&path, "biz1", key, &temp) {
                Ok(Opened::NeedsKey(id)) => assert_eq!(id, key_id),
                _ => panic!("the key is asked for"),
            }
        }
        assert!(!temp.exists(), "nothing written");
    }

    /// B3 Q9 5b-4: after a new key, a copy made with an old one opens with
    /// that old one, kept on this PC, whichever comes first.
    #[test]
    fn an_old_copy_opens_with_the_old_key_kept_here() {
        let dir = tempfile::tempdir().unwrap();
        let (path, temp) = (dir.path().join("copy.acvb"), dir.path().join("temp"));
        let (old, new) = (RecoveryCode::generate().unwrap(), RecoveryCode::generate().unwrap());
        copy_at(&path, "biz1", &old, b"the books");
        let codes = [RecoveryCode::from_secret(*new.secret()), RecoveryCode::from_secret(*old.secret())];
        let Ok(Opened::Plain(copy)) = open_copy(&path, "biz1", &codes, &temp) else { panic!("opened") };
        assert_eq!(std::fs::read(copy.path()).unwrap(), b"the books");
        drop(copy);
        let Ok(Opened::NeedsKey(_)) = open_copy(&path, "biz1", std::slice::from_ref(&new), &temp) else { panic!("asked") };
    }

    /// A copy changed anywhere (header or books), cut short, or not a copy
    /// at all is refused, and nothing is written.
    #[test]
    fn a_changed_or_cut_copy_is_refused_and_nothing_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let (path, temp) = (dir.path().join("copy.acvb"), dir.path().join("temp"));
        let code = RecoveryCode::generate().unwrap();
        copy_at(&path, "biz1", &code, b"the books, long enough to change");
        let good = std::fs::read(&path).unwrap();
        let made_at = good.windows(10).position(|w| w == b"2026-11-30").unwrap();
        let mut cases = vec![good[..good.len() - 1].to_vec(), b"SQLite format 3\0".to_vec()];
        for at in [made_at, good.len() - 20, good.len() - 1] {
            let mut bad = good.clone();
            bad[at] ^= 1;
            cases.push(bad);
        }
        for bad in cases {
            std::fs::write(&path, &bad).unwrap();
            assert!(open_copy(&path, "biz1", std::slice::from_ref(&code), &temp).is_err());
        }
        assert!(!temp.exists(), "nothing written");
    }

    /// Too large: refused by its size, before it is read.
    #[test]
    fn a_copy_too_large_is_refused_before_it_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let (path, temp) = (dir.path().join("copy.acvb"), dir.path().join("temp"));
        let code = RecoveryCode::generate().unwrap();
        copy_at(&path, "biz1", &code, &[7u8; 8192]);
        let len = std::fs::metadata(&path).unwrap().len() as usize;
        let limit = len - encrypted::HEAD - 16 - 1;
        let Err(why) = open_copy_within(&path, "biz1", std::slice::from_ref(&code), &temp, limit) else { panic!("refused") };
        assert!(why.contains("512 MB"), "{why}");
        assert!(matches!(open_copy_within(&path, "biz1", std::slice::from_ref(&code), &temp, limit + 1), Ok(Opened::Plain(_))));
    }

    /// Books linked to cloud business `business`, as a backup's bytes.
    fn linked_books(dir: &Path, business: &str) -> Vec<u8> {
        let path = dir.join(format!("{business}.db"));
        drop(crate::services::Store::open(path.clone()).unwrap());
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute(
                "INSERT INTO sync_state (id, business_id, business_name, timezone, user_id, role, today, applied_at) VALUES (1, ?1, 'Cobros', 'America/Santo_Domingo', 'u1', 'owner', '2026-11-04', '2026-11-04T12:00:00Z')",
                [business],
            )
            .unwrap();
        let copy = dir.join(format!("{business}-copy.db"));
        crate::services::Store::open(path).unwrap().backup_to(&copy).unwrap();
        std::fs::read(copy).unwrap()
    }

    fn sealed(business: &str, code: &RecoveryCode, plain: &[u8]) -> Vec<u8> {
        let made = Made { at: "2026-11-30T13:45:00Z".parse().unwrap(), app: "0.17.0".into(), schema: 9 };
        encrypted::encrypt(&code.key(business), business, plain, &made).unwrap().bytes().to_vec()
    }

    /// B3 Q9 slice 5a: only a copy that opens with this PC's key into whole
    /// books of this business proves the backups in Drive can be restored;
    /// the newest that does is the answer, and nothing decrypted stays.
    #[test]
    fn only_a_copy_that_opens_into_this_business_books_is_recoverable() {
        use crate::sync::drive::DriveError;
        let dir = tempfile::tempdir().unwrap();
        let temp = dir.path().join("temp");
        let (code, other) = (RecoveryCode::generate().unwrap(), RecoveryCode::generate().unwrap());
        let books = linked_books(dir.path(), "biz1");
        let theirs = linked_books(dir.path(), "biz2");
        let mut damaged = sealed("biz1", &code, &books);
        let last = damaged.len() - 1;
        damaged[last] ^= 1;
        let never = vec![
            b"not a copy".to_vec(),
            damaged,
            sealed("biz1", &other, &books),
            sealed("biz2", &code, &books),
            sealed("biz1", &code, b"not books"),
            sealed("biz1", &code, &theirs),
        ];
        assert_eq!(recoverable(never.clone().into_iter().map(Ok), "biz1", &code, &temp), Ok(None));
        let mut then_good = never;
        then_good.push(sealed("biz1", &code, &books));
        let made = recoverable(then_good.into_iter().map(Ok), "biz1", &code, &temp).unwrap().unwrap();
        assert_eq!(made.to_rfc3339(), "2026-11-30T13:45:00+00:00");
        assert_eq!(files_in(&temp), 0, "nothing decrypted stays");
        // No connection: an error, never "recoverable", and nothing after it
        // is tried.
        let after = [Err(DriveError::Offline), Ok(sealed("biz1", &code, &books))];
        assert_eq!(recoverable(after, "biz1", &code, &temp), Err(DriveError::Offline));
        // A copy Drive refused is passed over for the next one; alone, its
        // refusal is the answer.
        let refused = || DriveError::Refused("over 512 MB".into());
        let next = [Err(refused()), Ok(sealed("biz1", &code, &books))];
        assert!(recoverable(next, "biz1", &code, &temp).unwrap().is_some());
        assert_eq!(recoverable([Err(refused())], "biz1", &code, &temp), Err(refused()));
        assert_eq!(files_in(&temp), 0, "nothing decrypted stays, whatever the answer");
    }

    /// Dropping a decrypted copy also deletes any file SQLite kept beside
    /// it; nothing readable stays.
    #[test]
    fn a_dropped_copy_leaves_nothing_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("biz1-1-2.db");
        for end in ["", "-wal", "-shm", "-journal"] {
            std::fs::write(format!("{}{end}", path.display()), b"books").unwrap();
        }
        std::fs::write(dir.path().join("biz1-1-3.db"), b"another").unwrap();
        drop(DecryptedCopy { path, made: chrono::Utc::now() });
        assert_eq!(files_in(dir.path()), 1, "only the other copy stays");
    }

    /// Encrypted copies are told by their first bytes, never their name.
    #[test]
    fn an_encrypted_copy_is_told_by_its_first_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let code = RecoveryCode::generate().unwrap();
        let named_db = dir.path().join("renamed.db");
        copy_at(&named_db, "biz1", &code, b"the books");
        assert!(is_encrypted_copy(&named_db));
        let plain = dir.path().join("plain.acvb");
        std::fs::write(&plain, b"SQLite format 3\0").unwrap();
        assert!(!is_encrypted_copy(&plain));
        std::fs::write(&plain, b"ACV").unwrap();
        assert!(!is_encrypted_copy(&plain));
        assert!(!is_encrypted_copy(&dir.path().join("missing.acvb")));
    }

    /// As the app quits, this run's decrypted copies go; another window's
    /// stay.
    #[test]
    fn this_runs_decrypted_copies_go_as_the_app_quits() {
        let dir = tempfile::tempdir().unwrap();
        let now = std::time::SystemTime::now();
        let mine = dir.path().join(temp_copy_name("biz1", 42, now));
        let theirs = dir.path().join(temp_copy_name("biz1", 4242, now));
        std::fs::write(&mine, b"books").unwrap();
        std::fs::write(&theirs, b"books").unwrap();
        forget_copies_of(dir.path(), 42);
        assert!(!mine.exists());
        assert!(theirs.exists());
    }

    /// At launch, decrypted copies left behind go; a copy another window
    /// is using (minutes old) stays.
    #[test]
    fn decrypted_copies_left_behind_are_swept() {
        let dir = tempfile::tempdir().unwrap();
        decrypt_into(dir.path());
        let (old, fresh) = (dir.path().join("old.db"), dir.path().join("fresh.db"));
        std::fs::write(&old, b"books").unwrap();
        std::fs::write(&fresh, b"books").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(3600))
            .unwrap();
        sweep_restore_temp();
        assert!(!old.exists());
        assert!(fresh.exists());
    }
}
