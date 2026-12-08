//! Backups to the person's Google Drive, the "cloud backup" (the Drive work
//! itself is in `sync::drive`). A backup holds the whole books, so only the
//! business's Owner makes them (W9, U1), and only once they turn them on for
//! that business's books on this PC: "Turn on" asks Google for the
//! `drive.file` permission then (signing in doesn't). A backup goes up right
//! away, every day after that, and after each "Back up database". The
//! choice, and the last upload, are kept in the books open on this PC (one
//! file per business). The server's own check is S13's token gate.
//!
//! Every copy is encrypted before it leaves (B3 Q9) with the business's
//! recovery code kept on this PC (`vault::drive_code`). Without it nothing
//! goes up: backups that were on before encryption pause until the Owner
//! sets one up. Before every upload the cloud is asked which key the
//! business uses now (`sync::drive_keys`, B3 Q9 5b): a copy goes up only
//! when it names this PC's; with none named yet, this PC's is registered
//! first. Otherwise Drive uploads pause; the daily copy on the PC goes on.
//!
//! "Make a new recovery key" (5b-4): the Owner, after Windows Hello (or the
//! current key typed where Hello isn't set up), sees and checks the new key;
//! this PC keeps the old one (only to open older copies) and the new one
//! before the cloud is told, over the generation it names now. A PC whose
//! key the cloud no longer names takes the new one the same way a new PC
//! does, keeping its old one too.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui_kit::*;

use super::VzApp;
use crate::i18n::t;
use crate::sync::auth::{self, AuthError, GoogleDone};
use crate::sync::drive::{self, CopiesKey, DriveError, Uploaded};
use crate::sync::drive_keys::{self, Active, Pending, Rotation, Step, Turn, Verdict};
use crate::sync::encrypted::{self, BackupKey, Encrypted, Made, RecoveryCode};
use crate::sync::outbox::Outcome;
use crate::sync::vault::{self, Confirmed};
use crate::sync::wire::Need;
use crate::tr;
use crate::ui::forms::drive_key::{DriveKeyForm, Source, Start};

/// "on" or "off" once the Owner chose for these books; unset is off (before
/// W9 it followed the Google connection).
const ON: &str = "drive_backups";
/// The backups folder's Drive id.
pub(super) const FOLDER: &str = "drive_folder";
/// How many copies from before encryption the last backup found in Drive.
pub(super) const PLAIN: &str = "drive_plain";
/// When the last backup reached Drive (RFC 3339).
const LAST: &str = "drive_last";
/// How often the automatic backup runs.
const EVERY: chrono::Duration = chrono::Duration::hours(24);
/// After a failed automatic backup, the wait before the next try.
const RETRY: Duration = Duration::from_secs(60 * 60);

/// Drive backups' state while the app runs.
#[derive(Default)]
pub(crate) struct Drive {
    /// Turning on: waiting for the browser; setting it stops the wait.
    pub(crate) linking: Option<Arc<AtomicBool>>,
    pub(crate) uploading: bool,
    /// Why the last attempt failed, shown in Settings until one succeeds.
    pub(crate) error: Option<String>,
    last_try: Option<Instant>,
    /// Whether the account's Google connection has the Drive permission,
    /// once asked (unknown until the cloud answers).
    pub(crate) connected: Option<bool>,
    checking: bool,
    /// Looking in Drive for the key this business's copies need.
    pub(crate) looking: bool,
    /// Waiting for Windows Hello before the key is shown again.
    pub(crate) confirming: bool,
    /// Listing or moving old plain copies to Drive's trash.
    pub(crate) trashing: bool,
    /// Counts the key checks begun (B3 Q9 5b): an answer for an older one
    /// (signed out and in meanwhile) is dropped.
    flow: u64,
    /// The business whose last check found the cloud naming another key
    /// than this PC's: its Drive card offers to enter it.
    pub(crate) other_key: Option<String>,
    /// Making a new recovery key: Windows Hello, then the cloud's answers.
    pub(crate) rotating: bool,
    /// Whether this PC has the recovery code of the business named here, so
    /// the Drive card doesn't ask Credential Manager each time it's drawn.
    /// Cleared when a code is kept or forgotten (`drive_code_changed`).
    code_here: RefCell<Option<(String, bool)>>,
    /// The same for this PC's old recovery keys (B3 Q9 5b-5): whether it
    /// keeps any other than the key in use, so the card can offer the
    /// copies made with them.
    pub(super) old_here: RefCell<Option<(String, bool)>>,
}

/// The app's own folder for the plain copy made just before encrypting:
/// swept before each Drive backup and at launch, so a copy left by a
/// failure or a crash doesn't stay.
fn drive_temp() -> std::path::PathBuf {
    std::env::temp_dir().join("acervus-drive")
}

/// A copy older than this was left behind; a copy in use (another window,
/// a demo database beside the real one) is seconds old.
pub(super) const LEFT_BEHIND: Duration = Duration::from_secs(10 * 60);

/// The plain copy's name: its own for each window and each moment, so a
/// demo window beside the real one never reads or overwrites the other's
/// books (a minute's stamp isn't enough).
pub(super) fn temp_copy_name(business: &str, process: u32, at: std::time::SystemTime) -> String {
    let nanos = at.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default();
    format!("{}-{process}-{nanos}.db", drive::tag(business))
}

/// Deletes what Drive backups left in their temp folder.
pub fn sweep_drive_temp() {
    sweep(&drive_temp(), LEFT_BEHIND);
}

pub(super) fn sweep(dir: &std::path::Path, older_than: Duration) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let age = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if age.is_some_and(|a| a < older_than) {
            continue;
        }
        if let Err(e) = std::fs::remove_file(entry.path()) {
            log::warn!("a temporary Drive backup was not deleted: {}", e.kind());
        }
    }
}

impl VzApp {
    /// Whether this person may back the books up to Drive: the business's
    /// Owner only, as the cloud tells this PC.
    pub(crate) fn drive_allowed(&self) -> bool {
        self.role().is_some_and(|r| r.allows(Need::Owner))
    }

    /// The business these books follow, and its recovery code on this PC.
    pub(super) fn drive_code(&self) -> Option<(String, RecoveryCode)> {
        let business = self.store.cloud_link().ok().flatten()?.business_id;
        let code = vault::drive_code(&business)?;
        Some((business, code))
    }

    /// Whether the Owner turned backups on for these books.
    fn drive_chosen(&self) -> bool {
        self.drive_allowed() && self.store.pref(ON).ok().flatten().as_deref() == Some("on")
    }

    /// Whether this PC has the recovery code of the business these books
    /// follow (remembered; see `Drive::code_here`).
    fn drive_code_here(&self) -> bool {
        let Some(business) = self.store.cloud_link().ok().flatten().map(|l| l.business_id) else { return false };
        let Some(c) = &self.cloud else { return vault::drive_code(&business).is_some() };
        if let Some((known, here)) = &*c.drive.code_here.borrow()
            && *known == business
        {
            return *here;
        }
        let here = vault::drive_code(&business).is_some();
        *c.drive.code_here.borrow_mut() = Some((business, here));
        here
    }

    /// A recovery code was kept or forgotten on this PC: asked again.
    pub(crate) fn drive_code_changed(&self) {
        if let Some(c) = &self.cloud {
            c.drive.code_here.borrow_mut().take();
            c.drive.old_here.borrow_mut().take();
        }
    }

    /// Whether backups go to Drive: for the Owner, once turned on for these
    /// books, with the business's recovery code on this PC.
    pub(crate) fn drive_on(&self) -> bool {
        self.drive_chosen() && self.drive_code_here()
    }

    /// Turned on, but no recovery code on this PC: on before copies were
    /// encrypted, or a new PC. Paused until the Owner sets one up.
    pub(crate) fn drive_needs_key(&self) -> bool {
        self.drive_chosen() && !self.drive_code_here()
    }

    /// What the Drive card tells the Owner while backups wait for a
    /// recovery key.
    pub(crate) fn drive_notice(&self) -> Option<&'static str> {
        self.drive_needs_key().then(|| {
            t(
                "Drive backups are now encrypted. Set up a recovery key to continue.",
                "Las copias en Google Drive ahora están cifradas. Configura una clave de recuperación para continuar.",
            )
        })
    }

    /// An Owner whose backups went up by themselves before W9 (Google
    /// connected, never chosen): the Drive card says they now wait to be
    /// turned on, until the Owner chooses.
    pub(crate) fn drive_was_automatic(&self) -> bool {
        self.drive_allowed()
            && self.store.pref(ON).ok().flatten().is_none()
            && self.cloud.as_ref().is_some_and(|c| c.drive.connected == Some(true))
    }

    /// Asks the cloud whether the Google connection has the Drive permission.
    fn check_drive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.cloud.as_mut().filter(|_| !super::demo::active()) else { return };
        if c.drive.checking {
            return;
        }
        let Some(stored) = vault::load(&c.endpoints.cloud) else { return };
        c.drive.checking = true;
        let ep = c.endpoints.clone();
        let task = cx.background_spawn(async move { auth::google_token(&ep, &stored.session) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |app, window, cx| {
                let Some(c) = &mut app.cloud else { return };
                c.drive.checking = false;
                c.drive.connected = match result {
                    Ok(token) => Some(token.has(drive::SCOPE)),
                    Err(AuthError::GoogleNotLinked) => Some(false),
                    // Offline or a hiccup: asked again at the next check.
                    Err(e) => {
                        log::info!("Drive connection not known yet: {e}");
                        None
                    }
                };
                cx.notify();
                if c.drive.connected == Some(true) {
                    app.maybe_drive_backup(window, cx);
                }
            });
        })
        .detach();
    }

    /// When the last backup reached Drive, in local time.
    pub(crate) fn drive_last(&self) -> Option<chrono::DateTime<chrono::Local>> {
        let stamp = self.store.pref(LAST).ok().flatten()?;
        chrono::DateTime::parse_from_rfc3339(&stamp).ok().map(|d| d.with_timezone(&chrono::Local))
    }

    /// Turns Drive backups on: the browser asks Google for the permission,
    /// then the first backup goes up.
    pub(crate) fn turn_on_drive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.drive_allowed() {
            return;
        }
        let Some(c) = &mut self.cloud else { return };
        if c.drive.linking.is_some() {
            return;
        }
        // Already connected (turned off for these books, or waiting for a
        // recovery key): no browser.
        if c.drive.connected == Some(true) {
            self.drive_connected(window, cx);
            return cx.notify();
        }
        let Some(stored) = vault::load(&c.endpoints.cloud) else { return };
        let stop = Arc::new(AtomicBool::new(false));
        c.drive.linking = Some(stop.clone());
        c.drive.error = None;
        cx.notify();
        let ep = c.endpoints.clone();
        let dark = crate::ui::theme::palette(cx).dark;
        cx.spawn_in(window, async move |this, cx| {
            let (tx, rx) = futures::channel::oneshot::channel();
            let stop2 = stop.clone();
            // The wait can take minutes: a thread of its own.
            let spawned = std::thread::Builder::new().name("drive-link".into()).spawn(move || {
                let result = auth::start_google_link(&ep, &stored.session, &[drive::SCOPE]).and_then(|g| {
                    if let Err(why) = crate::shell::browse(&g.url).recv().unwrap_or_else(|_| Err("stopped".into())) {
                        log::warn!("browser not opened: {why}");
                        return Err(AuthError::Refused(t("The browser could not be opened", "No se pudo abrir el navegador").into()));
                    }
                    match auth::finish_google(&ep, g, &stop2, dark)? {
                        GoogleDone::Linked => {}
                        GoogleDone::SignedIn(..) => return Err(AuthError::GoogleNotFinished),
                    }
                    // The permission must really be there (the person can
                    // untick it on Google's page).
                    let token = auth::google_token(&ep, &stored.session)?;
                    if token.has(drive::SCOPE) { Ok(()) } else { Err(AuthError::GoogleNotLinked) }
                });
                let _ = tx.send(result);
            });
            let result = match spawned {
                Ok(_) => rx.await.unwrap_or(Err(AuthError::GoogleNotFinished)),
                Err(e) => Err(AuthError::Refused(e.to_string())),
            };
            let _ = this.update_in(cx, |app, window, cx| {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                let Some(c) = &mut app.cloud else { return };
                c.drive.linking = None;
                match result {
                    Ok(()) => {
                        c.drive.connected = Some(true);
                        // Checks it's still the Owner after the wait in the browser.
                        app.drive_connected(window, cx);
                    }
                    Err(e) => c.drive.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Google Drive is connected: backups turn on at once when this PC has
    /// the business's recovery key, else once it is set up.
    fn drive_connected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.drive_allowed() {
            return;
        }
        if !self.drive_code_here() {
            return self.set_up_drive_key(window, cx);
        }
        if let Err(e) = self.store.set_pref(ON, Some("on")) {
            log::error!("Drive backups not turned on: {e:#}");
        }
        self.drive_backup(false, window, cx);
    }

    /// Asks the cloud which key the business's backups use (B3 Q9 5b): if
    /// it names one, that key is asked for (and only it is taken); with
    /// none named yet, Drive is looked in (`look_in_drive`).
    pub(crate) fn set_up_drive_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(link) = self.store.cloud_link().ok().flatten() else { return };
        if self.cloud.as_ref().is_none_or(|c| c.drive.looking) {
            return;
        }
        let args = serde_json::json!({ "businessId": link.business_id });
        let Some(answer) = self.cloud_query(drive_keys::ACTIVE, args) else { return };
        let Some(c) = &mut self.cloud else { return };
        c.drive.looking = true;
        c.drive.error = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let outcome = answer.await.unwrap_or(Outcome::NoAnswer);
            let _ = this.update_in(cx, |app, window, cx| app.drive_key_named(link.business_id, link.business_name, outcome, window, cx));
        })
        .detach();
    }

    fn drive_key_named(&mut self, business: String, name: String, outcome: Outcome, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.store.cloud_link().ok().flatten().map(|l| l.business_id);
        let allowed = self.drive_allowed();
        // This PC's key for the business, if it has one (5b-4: the cloud
        // names another now).
        let mine = self.drive_code().filter(|(b, _)| *b == business).map(|(b, code)| code.key(&b).id());
        let Some(c) = &mut self.cloud else { return };
        c.drive.looking = false;
        cx.notify();
        // Another business opened meanwhile, or not the Owner any more.
        if !allowed || open.as_deref() != Some(&business) {
            return;
        }
        let msg = match &outcome {
            Outcome::Accepted(v) => match drive_keys::read_active(v) {
                // This PC's after all: the next backup goes.
                Some(Active::Key { key_id, .. }) if mine.as_deref() == Some(key_id.as_str()) => {
                    c.drive.other_key = None;
                    return self.drive_backup(false, window, cx);
                }
                Some(Active::Key { key_id, .. }) => {
                    let from = if mine.is_some() { Source::Replace } else { Source::Cloud };
                    return self.open_drive_key(business, name, Start::Enter { key_id, from }, window, cx);
                }
                // A key here and none named: the next backup registers it.
                Some(Active::NoneYet) if mine.is_some() => return self.drive_backup(false, window, cx),
                Some(Active::NoneYet) => return self.look_in_drive(business, name, window, cx),
                None => None,
            },
            Outcome::NoAnswer | Outcome::NotSent => Some(no_cloud().to_string()),
            Outcome::Refused(_) => None,
        };
        let msg = msg.unwrap_or_else(|| not_confirmed().to_string());
        c.drive.error = Some(msg.clone());
        self.notify_error(msg, window, cx);
    }

    /// No key named by the cloud yet: looks in Drive for this business's
    /// copies. The key they were made with is asked for (and must open one
    /// before it is kept), or, with none there, a new key is made and shown.
    fn look_in_drive(&mut self, business: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.store.pref(FOLDER).ok().flatten();
        let Some(c) = &mut self.cloud else { return };
        if c.drive.looking {
            return;
        }
        let Some(stored) = vault::load(&c.endpoints.cloud) else { return };
        c.drive.looking = true;
        cx.notify();
        let ep = c.endpoints.clone();
        let id = business.clone();
        let task = cx.background_spawn(async move {
            let token = auth::google_token(&ep, &stored.session).map_err(drive_error)?;
            drive::newest_key_id(&token, folder.as_deref(), &id)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |app, window, cx| app.drive_key_found(business, name, result, window, cx));
        })
        .detach();
    }

    /// Checks a typed key before it is kept; `form` hears how it went (`Ok`:
    /// keep it). Named by the cloud: the cloud must still name it (another
    /// PC may have made a new key while the dialog was open). Named only by
    /// the copies in Drive, with none named by the cloud yet (the owner's
    /// choice A, 2026-12-03): the business's newest copies are downloaded
    /// and one must open with it into this business's books. A Drive file's
    /// header alone never decides the key the cloud is then told about.
    pub(crate) fn check_drive_key(
        &mut self,
        business: &str,
        code: RecoveryCode,
        from: Source,
        form: WeakEntity<DriveKeyForm>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.may_set_drive_key(business)?;
        if from != Source::Drive {
            let mine = code.key(business).id();
            let args = serde_json::json!({ "businessId": business });
            let Some(answer) = self.cloud_query(drive_keys::ACTIVE, args) else { return Err(no_cloud().to_string()) };
            cx.spawn_in(window, async move |_, cx| {
                let result = still_named(&answer.await.unwrap_or(Outcome::NoAnswer), &mine);
                let _ = form.update_in(cx, |f, window, cx| f.checked(result, window, cx));
            })
            .detach();
            return Ok(());
        }
        let folder = self.store.pref(FOLDER).ok().flatten();
        let stored = self.cloud.as_ref().and_then(|c| vault::load(&c.endpoints.cloud).map(|s| (c.endpoints.clone(), s)));
        let Some((ep, stored)) = stored else { return Err(DriveError::Offline.to_string()) };
        let business = business.to_string();
        let dir = super::drive_restore::restore_temp();
        let task = cx.background_spawn(async move {
            let token = auth::google_token(&ep, &stored.session).map_err(drive_error)?;
            let copies = drive::newest_copies(&token, folder.as_deref(), &business)?;
            super::drive_restore::recoverable(copies, &business, &code, &dir)
        });
        cx.spawn_in(window, async move |_, cx| {
            let result = opened(task.await);
            let _ = form.update_in(cx, |f, window, cx| f.checked(result, window, cx));
        })
        .detach();
        Ok(())
    }

    fn drive_key_found(
        &mut self,
        business: String,
        name: String,
        result: Result<CopiesKey, DriveError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self.store.cloud_link().ok().flatten().map(|l| l.business_id);
        let allowed = self.drive_allowed();
        let Some(c) = &mut self.cloud else { return };
        c.drive.looking = false;
        cx.notify();
        // Another business opened meanwhile, or not the Owner any more.
        if !allowed || open.as_deref() != Some(&business) {
            return;
        }
        let start = match result {
            Ok(CopiesKey::Key(key_id)) => Start::Enter { key_id, from: Source::Drive },
            Ok(CopiesKey::Unreadable) => Start::Unreadable,
            Ok(CopiesKey::NoCopies) => match RecoveryCode::generate() {
                Ok(code) => Start::New(code),
                Err(e) => {
                    log::error!("no recovery key made: {e}");
                    let msg = t("Something went wrong. Try again.", "Algo salió mal. Vuelve a intentarlo.");
                    c.drive.error = Some(msg.to_string());
                    return self.notify_error(msg, window, cx);
                }
            },
            Err(e) => {
                log::warn!("Drive copies not looked at: {e}");
                let msg = e.to_string();
                c.drive.error = Some(msg.clone());
                return self.notify_error(msg, window, cx);
            }
        };
        self.open_drive_key(business, name, start, window, cx);
    }

    /// Keeps `code` on this PC as `business`'s recovery key and turns its
    /// backups on, the first going up now. Refused unless `business` is
    /// still the one open and this person its Owner.
    pub(crate) fn drive_key_kept(
        &mut self,
        business: &str,
        code: &RecoveryCode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.may_set_drive_key(business)?;
        // Never replaces another key kept here: it may be the only copy of
        // the key older backups need.
        if vault::drive_code(business).is_some_and(|kept| kept.secret() != code.secret()) {
            self.drive_code_changed();
            return Err(t(
                "This PC already has another recovery key for this business. Nothing was changed.",
                "Esta PC ya tiene otra clave de recuperación para este negocio. No se cambió nada.",
            )
            .to_string());
        }
        let kept = vault::save_drive_code(business, code).and_then(|()| match vault::drive_code(business) {
            Some(read) if read.secret() == code.secret() => Ok(()),
            _ => Err("not read back".to_string()),
        });
        self.drive_code_changed();
        if let Err(e) = kept {
            log::error!("Drive recovery key not kept: {e}");
            return Err(t(
                "Windows couldn't keep the recovery key on this PC. Backups stay off. Try again.",
                "Windows no pudo guardar la clave de recuperación en esta PC. Las copias siguen desactivadas. Vuelve a intentarlo.",
            )
            .to_string());
        }
        if let Err(e) = self.store.set_pref(ON, Some("on")) {
            log::error!("Drive backups not turned on: {e:#}");
        }
        if let Some(c) = &mut self.cloud {
            c.drive.error = None;
        }
        self.drive_backup(false, window, cx);
        cx.notify();
        Ok(())
    }

    /// Only the business's Owner sets its recovery key on this PC, and only
    /// for the business open.
    fn may_set_drive_key(&self, business: &str) -> Result<(), String> {
        if !self.drive_allowed() {
            return Err(t(
                "Only the business's Owner can back up to Google Drive.",
                "Solo el dueño del negocio puede hacer copias en Google Drive.",
            )
            .to_string());
        }
        if self.store.cloud_link().ok().flatten().map(|l| l.business_id).as_deref() != Some(business) {
            return Err(
                t("Another business is open now. Nothing was changed.", "Ahora está abierto otro negocio. No se cambió nada.").to_string()
            );
        }
        Ok(())
    }

    /// The key the cloud names now, made on another PC (5b-4), typed in
    /// and checked with the cloud again: it becomes this PC's, and the one
    /// this PC had is kept to open older copies. Backups go on with it.
    pub(crate) fn drive_key_replaced(
        &mut self,
        business: &str,
        code: &RecoveryCode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.may_set_drive_key(business)?;
        let replaced = vault::replace_drive_code(business, code);
        self.drive_code_changed();
        if let Err(e) = replaced {
            log::error!("Drive recovery key not replaced: {e}");
            return Err(old_not_kept(&e).to_string());
        }
        // A new key made here earlier is moot now; kept with the old ones
        // (its answer may yet land), never lost.
        retire_new_key(business);
        if let Some(c) = &mut self.cloud {
            c.drive.error = None;
            c.drive.other_key = None;
        }
        self.drive_backup(false, window, cx);
        cx.notify();
        Ok(())
    }

    /// "Make a new recovery key" (5b-4): the Owner, with backups on.
    /// Windows Hello first (where it isn't set up, the current key is typed
    /// instead); Hello alone proves only the person at the PC, the cloud
    /// checks the Owner.
    pub(crate) fn make_new_drive_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.drive_on() {
            return;
        }
        let Some(link) = self.store.cloud_link().ok().flatten() else { return };
        let waiting = vault::next_drive_code(&link.business_id).is_some();
        let Some(c) = &mut self.cloud else { return };
        if c.drive.confirming || c.drive.rotating || c.drive.uploading {
            return;
        }
        // A new key made earlier and not settled: it may be the business's
        // now. The next check settles it.
        if waiting {
            self.notify_error(still_waiting(), window, cx);
            return self.drive_backup(false, window, cx);
        }
        c.drive.rotating = true;
        cx.notify();
        let owner = crate::file_picker::owner_of(window);
        let message = t(
            "Confirm it's you to make a new recovery key for this business's Google Drive backups.",
            "Confirma que eres tú para crear una clave de recuperación nueva para las copias de este negocio en Google Drive.",
        );
        let task = cx.background_spawn(async move { vault::confirm_it_is_you(owner, message) });
        cx.spawn_in(window, async move |this, cx| {
            let answer = task.await;
            let _ = this.update_in(cx, |app, window, cx| app.rotation_confirmed(link.business_id, link.business_name, answer, window, cx));
        })
        .detach();
    }

    /// Windows Hello answered for a new key: the new key is shown, or
    /// (Hello not set up) the current key is asked for first.
    pub(crate) fn rotation_confirmed(
        &mut self,
        business: String,
        name: String,
        answer: Confirmed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self.store.cloud_link().ok().flatten().map(|l| l.business_id);
        let on = self.drive_on();
        let Some(c) = &mut self.cloud else { return };
        c.drive.rotating = false;
        cx.notify();
        if !on || open.as_deref() != Some(&business) {
            return;
        }
        let start = match answer {
            Confirmed::Yes => match RecoveryCode::generate() {
                Ok(code) => Start::Rotate(code),
                Err(e) => {
                    log::error!("no recovery key made: {e}");
                    return self.notify_error(t("Something went wrong. Try again.", "Algo salió mal. Vuelve a intentarlo."), window, cx);
                }
            },
            Confirmed::NotSetUp => Start::Current,
            other => {
                if let Confirmed::Failed(e) = &other {
                    log::warn!("Windows Hello couldn't ask: {e}");
                }
                if let Err(Some(why)) = hello_refusal(&other) {
                    self.notify_error(why, window, cx);
                }
                return;
            }
        };
        self.open_drive_key(business, name, start, window, cx);
    }

    /// Whether `code`, typed in where Windows Hello isn't set up, is this
    /// PC's key for `business` now.
    pub(crate) fn current_drive_key(&self, business: &str, code: &RecoveryCode) -> Result<(), String> {
        self.may_set_drive_key(business)?;
        match self.drive_code() {
            Some((b, kept)) if b == business && kept.secret() == code.secret() => Ok(()),
            _ => Err(t(
                "That isn't this business's current recovery key on this PC.",
                "Esa no es la clave de recuperación actual de este negocio en esta PC.",
            )
            .to_string()),
        }
    }

    /// Makes `new` the business's key, once the Owner has seen and checked
    /// it; `form` hears how it went. This PC keeps the old key (to open
    /// older copies) and the new one before the cloud is told, so whatever
    /// happens next nothing is lost. The cloud must name this PC's key
    /// now; the new one is set over that generation, then must be named.
    pub(crate) fn rotate_drive_key(
        &mut self,
        business: &str,
        new: RecoveryCode,
        form: WeakEntity<DriveKeyForm>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.may_set_drive_key(business)?;
        let Some((_, current)) = self.drive_code().filter(|(b, _)| b == business) else {
            return Err(t("This PC doesn't have the recovery key.", "Esta PC no tiene la clave de recuperación.").to_string());
        };
        let busy = self.cloud.as_ref().is_none_or(|c| c.drive.rotating || c.drive.uploading);
        if busy {
            return Err(t(
                "A backup is going to Google Drive now. Try again in a moment.",
                "Una copia se está enviando a Google Drive ahora. Vuelve a intentarlo en un momento.",
            )
            .to_string());
        }
        let (mine, next) = (current.key(business).id(), new.key(business).id());
        if mine == next {
            return Err(t("Something went wrong. Try again.", "Algo salió mal. Vuelve a intentarlo.").to_string());
        }
        // The same new key again (a retry): the cloud may have heard of it.
        let waiting = vault::next_drive_code(business);
        if waiting.as_ref().is_some_and(|waiting| waiting.secret() != new.secret()) {
            return Err(still_waiting().to_string());
        }
        let sent = waiting.is_some();
        drop(waiting);
        let kept = vault::keep_old_drive_code(business, &current);
        self.drive_code_changed();
        if let Err(e) = kept {
            log::error!("old Drive recovery key not kept: {e}");
            return Err(old_not_kept(&e).to_string());
        }
        drop(current);
        if let Err(e) = vault::save_next_drive_code(business, &new) {
            log::error!("new Drive recovery key not kept: {e}");
            if !sent {
                vault::forget_next_drive_code(business);
            }
            return Err(t(
                "Windows couldn't keep the new recovery key on this PC. Nothing was changed.",
                "Windows no pudo guardar la clave de recuperación nueva en esta PC. No se cambió nada.",
            )
            .to_string());
        }
        drop(new);
        let Some(answer) = self.cloud_query(drive_keys::ACTIVE, serde_json::json!({ "businessId": business })) else {
            if !sent {
                vault::forget_next_drive_code(business);
            }
            return Err(no_cloud().to_string());
        };
        if let Some(c) = &mut self.cloud {
            c.drive.rotating = true;
        }
        cx.notify();
        let key = NewKey { business: business.to_string(), mine, next, sent };
        self.rotation_asked(answer, Turn::Ask, key, form, window, cx);
        Ok(())
    }

    fn rotation_asked(
        &mut self,
        answer: futures::channel::oneshot::Receiver<Outcome>,
        turn: Turn,
        key: NewKey,
        form: WeakEntity<DriveKeyForm>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let outcome = answer.await.unwrap_or(Outcome::NoAnswer);
            let step = drive_keys::rotation(turn, &outcome, &key.mine, &key.next);
            let _ = this.update_in(cx, |app, window, cx| app.rotation_step(step, key, form, window, cx));
        })
        .detach();
    }

    /// Goes on with a new key after the cloud's answer, while the same
    /// Owner, business, key and new key are still here; tells `form` (or,
    /// closed, a message) how it ended. A new key the cloud may have heard
    /// of is never dropped: it waits, or goes with the old keys.
    fn rotation_step(
        &mut self,
        step: Rotation,
        mut key: NewKey,
        form: WeakEntity<DriveKeyForm>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let business = key.business.clone();
        let still = self.may_set_drive_key(&business).is_ok()
            && self.drive_code().is_some_and(|(b, code)| b == business && code.key(&b).id() == key.mine)
            && vault::next_drive_code(&business).is_some_and(|code| code.key(&business).id() == key.next);
        let args = serde_json::json!({ "businessId": business });
        let result = if !still {
            // Settled at the next check, if the cloud named it.
            Err(t(
                "This business or its recovery key changed meanwhile. Nothing more was done.",
                "Este negocio o su clave de recuperación cambió mientras tanto. No se hizo nada más.",
            )
            .to_string())
        } else {
            let asked = match &step {
                Rotation::Set(generation) => {
                    let answer = self.cloud_call(drive_keys::SET_ACTIVE, drive_keys::set_key(&business, &key.next, *generation));
                    // From here the cloud may hear of it, whatever comes back.
                    key.sent |= answer.is_some();
                    Some((Turn::Set, answer))
                }
                Rotation::Confirm => Some((Turn::Confirm, self.cloud_query(drive_keys::ACTIVE, args))),
                _ => None,
            };
            match (asked, &step) {
                (Some((turn, Some(answer))), _) => {
                    return self.rotation_asked(answer, turn, key, form, window, cx);
                }
                // Signed out: not sent this time.
                (Some((Turn::Set, None)), _) => {
                    key.drop_new();
                    Err(no_cloud().to_string())
                }
                (Some(_), _) => Err(unsure().to_string()),
                (None, Rotation::Done) => self.next_key_in_use(&business, &key.next),
                (None, Rotation::Changed) => {
                    key.drop_new();
                    Err(t(
                        "Another PC changed this business's recovery key meanwhile. Nothing was changed here.",
                        "Otra PC cambió la clave de recuperación de este negocio mientras tanto. Aquí no se cambió nada.",
                    )
                    .to_string())
                }
                (None, Rotation::Refused) => {
                    key.drop_new();
                    Err(t(
                        "The cloud didn't take the new key. Nothing was changed. Try again later.",
                        "La nube no aceptó la clave nueva. No se cambió nada. Vuelve a intentarlo más tarde.",
                    )
                    .to_string())
                }
                (None, Rotation::NoCloud) => {
                    key.drop_new();
                    Err(no_cloud().to_string())
                }
                (None, _) => Err(unsure().to_string()),
            }
        };
        if let Some(c) = &mut self.cloud {
            c.drive.rotating = false;
        }
        cx.notify();
        match &result {
            Ok(()) => {
                log::info!("new Drive recovery key in use");
                self.notify_success(t("The new recovery key is in use", "La clave de recuperación nueva está en uso"), window, cx);
                self.drive_backup(false, window, cx);
            }
            Err(why) => log::warn!("new Drive recovery key not in use: {step:?} ({why})"),
        }
        let told = form.update(cx, |f, cx| f.rotated(result.clone(), window, cx));
        if let (Err(_), Err(why)) = (told, result) {
            self.notify_error(why, window, cx);
        }
    }

    /// The cloud names `next_id`, the new key made on this PC: it is this
    /// PC's key now (the one before is already kept with the old ones).
    fn next_key_in_use(&mut self, business: &str, next_id: &str) -> Result<(), String> {
        let Some(next) = vault::next_drive_code(business).filter(|n| n.key(business).id() == next_id) else {
            return Err(t("Something went wrong. Try again.", "Algo salió mal. Vuelve a intentarlo.").to_string());
        };
        let replaced = vault::replace_drive_code(business, &next);
        self.drive_code_changed();
        if let Err(e) = replaced {
            log::error!("new Drive recovery key not made this PC's: {e}");
            return Err(t(
                "The cloud uses the new key now, but Windows couldn't keep it on this PC. Enter it again from the Google Drive card.",
                "La nube ya usa la clave nueva, pero Windows no pudo guardarla en esta PC. Escríbela otra vez desde la tarjeta de Google Drive.",
            )
            .to_string());
        }
        vault::forget_next_drive_code(business);
        if let Some(c) = &mut self.cloud {
            c.drive.error = None;
            c.drive.other_key = None;
        }
        Ok(())
    }

    /// Whether the cloud named another key than this PC's for the business
    /// open, at its last check: its Drive card offers to enter it.
    pub(crate) fn drive_other_key(&self) -> bool {
        let open = self.store.cloud_link().ok().flatten().map(|l| l.business_id);
        self.cloud.as_ref().and_then(|c| c.drive.other_key.as_deref()).is_some_and(|b| open.as_deref() == Some(b))
    }

    /// "Show recovery key": Windows Hello first, then the key kept on this PC.
    pub(crate) fn show_drive_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.drive_allowed() {
            return;
        }
        let Some(link) = self.store.cloud_link().ok().flatten() else { return };
        let Some(c) = &mut self.cloud else { return };
        if c.drive.confirming {
            return;
        }
        c.drive.confirming = true;
        cx.notify();
        let owner = crate::file_picker::owner_of(window);
        let message = t(
            "Confirm it's you to see the recovery key of this business's Google Drive backups.",
            "Confirma que eres tú para ver la clave de recuperación de las copias de este negocio en Google Drive.",
        );
        let task = cx.background_spawn(async move { vault::confirm_it_is_you(owner, message) });
        cx.spawn_in(window, async move |this, cx| {
            let answer = task.await;
            let _ = this.update_in(cx, |app, window, cx| app.drive_key_confirmed(link.business_id, link.business_name, answer, window, cx));
        })
        .detach();
    }

    fn drive_key_confirmed(&mut self, business: String, name: String, answer: Confirmed, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.store.cloud_link().ok().flatten().map(|l| l.business_id);
        let allowed = self.drive_allowed();
        let Some(c) = &mut self.cloud else { return };
        c.drive.confirming = false;
        cx.notify();
        if !allowed || open.as_deref() != Some(&business) {
            return;
        }
        if let Confirmed::Failed(e) = &answer {
            log::warn!("Windows Hello couldn't ask: {e}");
        }
        match hello_refusal(&answer) {
            Ok(()) => match vault::drive_code(&business) {
                Some(code) => self.open_drive_key(business, name, Start::Reveal(code), window, cx),
                None => {
                    self.drive_code_changed();
                    self.notify_error(
                        t("This PC doesn't have the recovery key.", "Esta PC no tiene la clave de recuperación."),
                        window,
                        cx,
                    );
                }
            },
            Err(Some(why)) => self.notify_error(why, window, cx),
            Err(None) => {}
        }
    }

    /// "Save as a file…": the recovery key in a text file where the Owner
    /// chooses. Never saved anywhere without asking.
    pub(crate) fn save_drive_key_file(&mut self, file: String, text: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.begin_file_dialog("recovery key", window, cx) {
            return;
        }
        let dir = dirs::document_dir().or_else(dirs::home_dir).unwrap_or_default();
        let rx = cx.prompt_for_new_path(&dir, Some(&file));
        cx.spawn_in(window, async move |this, cx| {
            let result = rx.await;
            let _ = this.update_in(cx, |app, window, cx| match app.end_file_dialog("recovery key", result) {
                Ok(Some(path)) => match std::fs::write(&path, text.as_bytes()) {
                    Ok(()) => app.notify_success(t("Recovery key saved", "Clave de recuperación guardada"), window, cx),
                    Err(e) => {
                        log::warn!("recovery key file not saved: {}", e.kind());
                        app.notify_error(tr!("The file wasn't saved: {e}", "El archivo no se guardó: {e}"), window, cx);
                    }
                },
                Ok(None) => {}
                Err(why) => app.notify_error(
                    tr!(
                        "The Save window couldn't open ({why}). Copy the key instead.",
                        "La ventana Guardar no se pudo abrir ({why}). Copia la clave en su lugar."
                    ),
                    window,
                    cx,
                ),
            });
        })
        .detach();
    }

    /// Stops waiting for the browser while turning Drive backups on.
    pub(crate) fn cancel_drive_link(&mut self, cx: &mut Context<Self>) {
        if let Some(stop) = self.cloud.as_mut().and_then(|c| c.drive.linking.take()) {
            stop.store(true, Ordering::Relaxed);
        }
        cx.notify();
    }

    /// Turns Drive backups off for these books. Backups already in Drive
    /// stay there.
    pub(crate) fn turn_off_drive(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = self.store.set_pref(ON, Some("off")) {
            log::error!("Drive backups not turned off: {e:#}");
        }
        if let Some(c) = &mut self.cloud {
            c.drive.error = None;
        }
        cx.notify();
    }

    /// The daily backup, when it's due (called every minute).
    pub(crate) fn maybe_drive_backup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Others never ask the cloud for a Google token, and the demo never
        // asks the real cloud.
        if super::demo::active() || !self.drive_allowed() {
            return;
        }
        let Some(c) = &self.cloud else { return };
        if c.online && c.drive.connected.is_none() {
            return self.check_drive(window, cx);
        }
        if c.linked.is_none()
            || !c.online
            || c.drive.uploading
            || c.drive.linking.is_some()
            || c.drive.last_try.is_some_and(|t| t.elapsed() < RETRY)
        {
            return;
        }
        if !self.drive_on() || self.drive_last().is_some_and(|last| chrono::Local::now() - last < EVERY) {
            return;
        }
        self.drive_backup(true, window, cx);
    }

    /// Sends a backup of the books open on this PC to Drive now. `quiet`
    /// (the daily one) shows no message unless it fails.
    pub(crate) fn drive_backup(&mut self, quiet: bool, window: &mut Window, cx: &mut Context<Self>) {
        if super::demo::active() || !self.drive_allowed() {
            return;
        }
        let code = self.drive_code();
        let Some(c) = &mut self.cloud else { return };
        // While a new key is being set, its own steps ask the cloud.
        if c.drive.uploading || c.drive.rotating {
            return;
        }
        // Never a plain copy: without the business's code, nothing goes.
        let Some((business, code)) = code else {
            let msg = t(
                "Set up a recovery key before backing up to Google Drive.",
                "Configura una clave de recuperación antes de copiar a Google Drive.",
            );
            c.drive.error = Some(msg.to_string());
            if !quiet {
                self.notify_error(msg.to_string(), window, cx);
            }
            return cx.notify();
        };
        // B3 Q9 5b: the cloud says which key the business uses now, before
        // anything is made.
        let mine = code.key(&business).id();
        drop(code);
        // A new key made here and not settled (5b-4): the same answer says
        // whether it is in use.
        let next = vault::next_drive_code(&business).map(|n| n.key(&business).id()).filter(|n| *n != mine);
        let books = self.store.path().to_path_buf();
        // Not signed in: nothing to ask, nothing goes.
        let Some(answer) = self.cloud_query(drive_keys::ACTIVE, serde_json::json!({ "businessId": business })) else { return };
        self.key_asked(answer, Step::Check, quiet, business, mine, next, books, window, cx);
    }

    /// Waits for the cloud's answer at `step`, then goes on with
    /// `key_checked`. Uploads stay blocked meanwhile.
    #[allow(clippy::too_many_arguments)]
    fn key_asked(
        &mut self,
        answer: futures::channel::oneshot::Receiver<Outcome>,
        step: Step,
        quiet: bool,
        business: String,
        mine: String,
        next: Option<String>,
        books: std::path::PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(c) = &mut self.cloud else { return };
        c.drive.flow += 1;
        let flow = c.drive.flow;
        c.drive.uploading = true;
        c.drive.last_try = Some(Instant::now());
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let outcome = answer.await.unwrap_or(Outcome::NoAnswer);
            let verdict = drive_keys::after(step, &outcome, &mine);
            let settle = next.map(|n| (drive_keys::pending(&outcome, &n), n));
            let _ =
                this.update_in(cx, |app, window, cx| app.key_checked(flow, verdict, settle, quiet, &business, &mine, &books, window, cx));
        })
        .detach();
    }

    /// Acts on what the cloud said about the key in check `flow`, if it is
    /// still the latest and the same books, business, key and Owner are
    /// still here (and, for the daily copy, backups are still on); returns
    /// what it did. `settle`: what it said about a new key waiting here.
    #[allow(clippy::too_many_arguments)]
    fn key_checked(
        &mut self,
        flow: u64,
        verdict: Verdict,
        settle: Option<(Pending, String)>,
        quiet: bool,
        business: &str,
        mine: &str,
        books: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Checked {
        let Some(c) = &mut self.cloud else { return Checked::Dropped };
        // An older check's answer: the newer one owns `uploading`.
        if c.drive.flow != flow {
            return Checked::Dropped;
        }
        c.drive.uploading = false;
        cx.notify();
        let code = self.drive_code().filter(|(b, code)| b == business && code.key(b).id() == mine);
        let here = self.drive_allowed() && self.store.path() == books && (!quiet || self.drive_on());
        let Some((_, code)) = code.filter(|_| here) else { return Checked::Dropped };
        match settle {
            // The new key made here is the business's: this PC's now, and
            // the check starts again with it.
            Some((Pending::InUse, next)) => match self.next_key_in_use(business, &next) {
                Ok(()) => {
                    log::info!("new Drive recovery key in use, settled at the backup check");
                    self.drive_backup(quiet, window, cx);
                    return Checked::Asked(Step::Check);
                }
                Err(e) => log::error!("{e}"),
            },
            // Not named: kept with the old keys (a late answer may yet name
            // it), never lost.
            Some((Pending::Drop, _)) => retire_new_key(business),
            Some((Pending::Wait, _)) | None => {}
        }
        if let Some(c) = &mut self.cloud {
            match verdict {
                Verdict::Upload => c.drive.other_key = None,
                Verdict::OtherKey => c.drive.other_key = Some(business.to_string()),
                _ => {}
            }
        }
        let asked = match verdict {
            Verdict::Upload => {
                self.drive_upload(quiet, business.to_string(), code, window, cx);
                return Checked::Upload;
            }
            Verdict::Register => Some((Step::Register, self.cloud_call(drive_keys::SET_ACTIVE, drive_keys::first_key(business, mine)))),
            Verdict::Confirm => Some((Step::Confirm, self.cloud_query(drive_keys::ACTIVE, serde_json::json!({ "businessId": business })))),
            _ => None,
        };
        if let Some((step, answer)) = asked {
            let Some(answer) = answer else { return Checked::Dropped };
            self.key_asked(answer, step, quiet, business.to_string(), mine.to_string(), None, books.to_path_buf(), window, cx);
            return Checked::Asked(step);
        }
        let pause = match verdict {
            Verdict::Offline => DriveError::Offline.to_string(),
            Verdict::OtherKey => t(
                "Google Drive backups are paused on this PC: this business uses another recovery key now, made on another PC. Enter the new key to back up from this PC; copies on this PC go on.",
                "Las copias a Google Drive están en pausa en esta PC: este negocio usa ahora otra clave de recuperación, creada en otra PC. Escribe la clave nueva para copiar desde esta PC; las copias en esta PC siguen.",
            )
            .to_string(),
            _ => t(
                "Google Drive backups are paused: the cloud couldn't confirm this business's recovery key. The app tries again later; copies on this PC go on.",
                "Las copias a Google Drive están en pausa: la nube no pudo confirmar la clave de recuperación de este negocio. La app lo intenta de nuevo más tarde; las copias en esta PC siguen.",
            )
            .to_string(),
        };
        log::warn!("Drive backup paused: {verdict:?}");
        let Some(c) = &mut self.cloud else { return Checked::Paused };
        // The daily copy says it once; the card keeps saying it.
        let again = c.drive.error.as_deref() == Some(pause.as_str());
        c.drive.error = Some(pause.clone());
        if !quiet || (verdict != Verdict::Offline && !again) {
            self.notify_error(pause, window, cx);
        }
        Checked::Paused
    }

    /// Makes, encrypts and uploads the copy, once the cloud named this
    /// PC's key.
    fn drive_upload(&mut self, quiet: bool, business: String, code: RecoveryCode, window: &mut Window, cx: &mut Context<Self>) {
        let key = code.key(&business);
        let Some(c) = &mut self.cloud else { return };
        let Some(stored) = vault::load(&c.endpoints.cloud) else { return };
        // A verified copy in the app's temp folder, read, deleted and
        // encrypted before anything is sent.
        sweep_drive_temp();
        let file = drive_temp().join(temp_copy_name(&business, std::process::id(), std::time::SystemTime::now()));
        if let Err(e) = self.store.backup_to(&file) {
            for left in [file.clone(), file.with_extension("partial")] {
                let _ = std::fs::remove_file(left);
            }
            // The error names the temp folder: its kind only in the log (S7).
            log::error!("Drive backup not made: {}", crate::services::error_kind(&e));
            let msg = tr!("Backup failed: {e:#}", "La copia falló: {e:#}");
            self.notify_error(msg, window, cx);
            return;
        }
        let Some(c) = &mut self.cloud else { return };
        c.drive.uploading = true;
        c.drive.last_try = Some(Instant::now());
        cx.notify();
        let ep = c.endpoints.clone();
        let folder = self.store.pref(FOLDER).ok().flatten();
        // The books this copy is of: the upload is recorded only in them.
        let books = self.store.path().to_path_buf();
        let task = cx.background_spawn(async move {
            let copy = encrypt_file(&file, &key, &business).map_err(DriveError::Refused)?;
            auth::google_token(&ep, &stored.session)
                .map_err(drive_error)
                .and_then(|token| drive::backup(&token, &copy, &key, folder.as_deref()))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |app, window, cx| app.drive_backup_done(result, quiet, &books, window, cx));
        })
        .detach();
    }

    fn drive_backup_done(
        &mut self,
        result: Result<Uploaded, DriveError>,
        quiet: bool,
        books: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(c) = &mut self.cloud else { return };
        c.drive.uploading = false;
        match result {
            // Another business opened while it went up: its books aren't
            // these, so nothing is written to them. Not opened again either
            // (that business may be gone); its next daily copy comes sooner.
            Ok(up) if self.store.path() != books => {
                c.drive.error = None;
                log::info!("backup sent to Google Drive ({} old ones moved to Drive's trash); another business is open now", up.trashed);
                if !quiet {
                    self.notify_success(t("Backup saved to Google Drive", "Copia guardada en Google Drive"), window, cx);
                }
            }
            Ok(up) => {
                c.drive.error = None;
                let now = chrono::Local::now().to_rfc3339();
                for (key, value) in [(LAST, now.as_str()), (FOLDER, up.folder.as_str())] {
                    if let Err(e) = self.store.set_pref(key, Some(value)) {
                        log::warn!("Drive backup not recorded: {e:#}");
                    }
                }
                // Not counted this time: the last count stays.
                if let Some(plain) = up.plain
                    && let Err(e) = self.store.set_pref(PLAIN, Some(&plain.to_string()))
                {
                    log::warn!("old Drive copies not counted: {e:#}");
                }
                if let Err(e) = self.store.record_backup_time() {
                    log::warn!("could not record backup time: {e}");
                }
                log::info!("backup sent to Google Drive ({} old ones moved to Drive's trash)", up.trashed);
                if !quiet {
                    self.notify_success(t("Backup saved to Google Drive", "Copia guardada en Google Drive"), window, cx);
                }
                self.reload(cx);
            }
            Err(e) => {
                log::warn!("Drive backup failed: {e}");
                let msg = e.to_string();
                c.drive.error = Some(msg.clone());
                // Offline is expected now and then; the next try is soon.
                if !quiet || e != DriveError::Offline {
                    self.notify_error(msg, window, cx);
                }
            }
        }
        cx.notify();
    }
}

/// Whether the cloud still names the key `mine` (`Ok`: keep it), else why
/// nothing is kept.
fn still_named(outcome: &Outcome, mine: &str) -> Result<(), String> {
    match drive_keys::verdict(outcome, mine) {
        Verdict::Upload => Ok(()),
        Verdict::Offline => Err(no_cloud().to_string()),
        Verdict::OtherKey | Verdict::Register => Err(t(
            "This business's recovery key changed meanwhile. Nothing was changed. Close this and turn backups on again.",
            "La clave de recuperación de este negocio cambió mientras tanto. No se cambió nada. Cierra esto y vuelve a activar las copias.",
        )
        .to_string()),
        _ => Err(not_confirmed().to_string()),
    }
}

/// Whether a copy in Drive opened with the key (`Ok`: keep it), else why
/// nothing is kept.
fn opened(result: Result<Option<chrono::DateTime<chrono::Utc>>, DriveError>) -> Result<(), String> {
    match result {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err(t(
            "This key doesn't open the backups in Google Drive. Nothing was changed.",
            "Esta clave no abre las copias en Google Drive. No se cambió nada.",
        )
        .to_string()),
        Err(e) => Err(e.to_string()),
    }
}

/// No connection to the cloud while setting up a key.
pub(super) fn no_cloud() -> &'static str {
    t("No connection to the cloud. Try again when you're online.", "No hay conexión con la nube. Inténtalo de nuevo cuando estés en línea.")
}

/// The cloud refused, or its answer didn't read, while setting up a key.
fn not_confirmed() -> &'static str {
    t(
        "The cloud couldn't confirm this business's recovery key, so nothing was set up. Try again later.",
        "La nube no pudo confirmar la clave de recuperación de este negocio, así que no se configuró nada. Vuelve a intentarlo más tarde.",
    )
}

/// A new key being set (5b-4): the business, this PC's key id, the new
/// one's, and whether the cloud may have heard of it (this try or an
/// earlier one).
struct NewKey {
    business: String,
    mine: String,
    next: String,
    sent: bool,
}

impl NewKey {
    /// The new key won't be this PC's: dropped if the cloud never heard of
    /// it; else kept with the old keys, since a late answer may yet name it.
    fn drop_new(&self) {
        if self.sent {
            retire_new_key(&self.business);
        } else {
            vault::forget_next_drive_code(&self.business);
        }
    }
}

/// Moves the new key waiting here to the old keys; if that fails it keeps
/// waiting (never lost).
fn retire_new_key(business: &str) {
    if let Err(e) = vault::retire_next_drive_code(business) {
        log::error!("a new Drive recovery key keeps waiting: {e}");
    }
}

/// A new key made here earlier still waits for the cloud's word.
fn still_waiting() -> &'static str {
    t(
        "A new recovery key made earlier is still waiting for the cloud's answer. Try again after the next backup.",
        "Una clave de recuperación nueva creada antes aún espera la respuesta de la nube. Vuelve a intentarlo después de la próxima copia.",
    )
}

/// The cloud's word on a new key didn't come: it waits on this PC.
fn unsure() -> &'static str {
    t(
        "The cloud hasn't confirmed the new key yet. Keep the new key you saved: the app finishes this at the next backup.",
        "La nube aún no confirmó la clave nueva. Conserva la clave nueva que guardaste: la app termina esto en la próxima copia.",
    )
}

/// Why this PC couldn't keep its old key with the old ones (`vault`'s
/// error).
fn old_not_kept(e: &str) -> &'static str {
    if e == "full" {
        t(
            "This PC already keeps 100 old recovery keys for this business, so no new one can be set. Nothing was changed.",
            "Esta PC ya guarda 100 claves de recuperación viejas para este negocio, así que no se puede poner una nueva. No se cambió nada.",
        )
    } else {
        t(
            "Windows couldn't keep the old recovery key on this PC. Nothing was changed.",
            "Windows no pudo guardar la clave de recuperación vieja en esta PC. No se cambió nada.",
        )
    }
}

/// What `key_checked` did with the cloud's answer.
#[derive(Debug, PartialEq, Eq)]
enum Checked {
    Upload,
    /// Asked the cloud again: registering, or confirming the registration.
    Asked(Step),
    Paused,
    /// The books, business, key or Owner changed meanwhile: nothing.
    Dropped,
}

/// Why the cloud gave no Google token, as a Drive failure.
pub(super) fn drive_error(e: AuthError) -> DriveError {
    match e {
        AuthError::Offline => DriveError::Offline,
        AuthError::GoogleNotLinked => DriveError::NotConnected,
        e => DriveError::Refused(e.to_string()),
    }
}

/// What to tell the Owner when Windows Hello didn't confirm it's them
/// (`None`: they cancelled, nothing to say); `Ok` only when it did.
fn hello_refusal(answer: &Confirmed) -> Result<(), Option<&'static str>> {
    match answer {
        Confirmed::Yes => Ok(()),
        Confirmed::Cancelled => Err(None),
        Confirmed::NotSetUp => Err(Some(t(
            "Windows Hello isn't set up on this PC, so the recovery key can't be shown. Set up a PIN, fingerprint or face in Windows Settings › Accounts › Sign-in options.",
            "Windows Hello no está configurado en esta PC, así que la clave de recuperación no se puede mostrar. Configura un PIN, una huella o el rostro en Configuración de Windows › Cuentas › Opciones de inicio de sesión.",
        ))),
        Confirmed::No | Confirmed::Failed(_) => {
            Err(Some(t("Windows couldn't confirm it's you. Try again.", "Windows no pudo confirmar que eres tú. Vuelve a intentarlo.")))
        }
    }
}

/// Reads the plain copy at `path`, deletes it, and encrypts it for
/// `business`: what goes to Drive. The plain bytes are cleared once used.
pub(crate) fn encrypt_file(path: &std::path::Path, key: &BackupKey, business: &str) -> Result<Encrypted, String> {
    encrypt_file_within(path, key, business, encrypted::MAX_PLAIN)
}

fn encrypt_file_within(path: &std::path::Path, key: &BackupKey, business: &str, limit: usize) -> Result<Encrypted, String> {
    let read = std::fs::metadata(path)
        .map_err(|e| e.to_string())
        .and_then(|m| {
            if m.len() > limit as u64 {
                Err(t(
                    "The books are over 512 MB, too large to back up to Google Drive.",
                    "Los registros pasan de 512 MB, demasiado grandes para copiarlos a Google Drive.",
                )
                .to_string())
            } else {
                Ok(())
            }
        })
        .and_then(|()| std::fs::read(path).map_err(|e| e.to_string()));
    if let Err(e) = std::fs::remove_file(path) {
        log::warn!("temporary backup not deleted: {}", e.kind());
    }
    let mut plain = read?;
    let made = Made { at: chrono::Utc::now(), app: crate::sync::CLIENT_VERSION.to_string(), schema: crate::database::SCHEMA_VERSION };
    let copy = encrypted::encrypt(key, business, &plain, &made).map_err(|e| e.to_string());
    encrypted::wipe(&mut plain);
    copy
}

#[cfg(test)]
mod tests {
    use ::gpui;
    use core::prelude::v1::test;

    use super::*;
    use crate::services::Store;

    /// An upload that finishes after the person switched business is
    /// recorded only in the books it was made from: never in the business
    /// open now, which would then skip its own daily copy.
    #[gpui::test]
    fn an_upload_is_recorded_only_in_its_own_books(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("data")).unwrap();
        let (app, cx) = crate::ui::forms::test_app(cx, Store::open(dir.path().join("data/a.db")).unwrap());
        let up = || Ok(Uploaded { folder: "folder1".into(), trashed: 0, plain: Some(3) });
        let recorded = |store: &Store| (store.pref(LAST).unwrap().is_some(), store.pref(FOLDER).unwrap(), store.pref(PLAIN).unwrap());
        cx.update(|window, cx| {
            app.update(cx, |app, cx| {
                app.demo_gate(Vec::new(), Vec::new(), window, cx);
                let a = app.store.path().to_path_buf();
                // Still the same books: recorded there.
                app.drive_backup_done(up(), true, &a, window, cx);
                assert_eq!(recorded(&app.store), (true, Some("folder1".into()), Some("3".into())));
                // Another business opened meanwhile: nothing is written to it.
                app.store = Store::open(dir.path().join("data/b.db")).unwrap();
                app.drive_backup_done(up(), true, &a, window, cx);
                assert_eq!(recorded(&app.store), (false, None, None));
                assert!(!app.cloud.as_ref().unwrap().drive.uploading);
            })
        });
    }

    /// Only Windows Hello's "verified" shows the key; cancelling says nothing.
    #[test]
    fn only_a_verified_windows_hello_shows_the_key() {
        assert_eq!(hello_refusal(&Confirmed::Yes), Ok(()));
        assert_eq!(hello_refusal(&Confirmed::Cancelled), Err(None));
        assert!(hello_refusal(&Confirmed::NotSetUp).unwrap_err().unwrap().contains("isn't set up"));
        for no in [Confirmed::No, Confirmed::Failed("0x80004005".into())] {
            let said = hello_refusal(&no).unwrap_err().unwrap();
            assert!(said.contains("couldn't confirm") && !said.contains("0x8"), "{said}");
        }
    }

    /// Turning on, connected but without a recovery key on this PC:
    /// backups stay off until the key is set up (B3 Q9).
    #[gpui::test]
    fn turning_on_without_a_recovery_key_leaves_backups_off(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("b1.db");
        drop(Store::open(path.clone()).unwrap());
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute(
                "INSERT INTO sync_state (id, business_id, business_name, timezone, user_id, role, today, applied_at) VALUES (1, 'b1', 'Cobros del Este', 'America/Santo_Domingo', 'u1', 'owner', '2026-11-04', '2026-11-04T12:00:00Z')",
                [],
            )
            .unwrap();
        let (app, cx) = crate::ui::forms::test_app(cx, Store::open(path.clone()).unwrap());
        cx.update(|window, cx| {
            app.update(cx, |app, cx| {
                app.demo_gate(Vec::new(), Vec::new(), window, cx);
                let c = app.cloud.as_mut().unwrap();
                c.linked = Some("b1".into());
                c.drive.connected = Some(true);
                assert!(app.drive_allowed());
                app.turn_on_drive(window, cx);
                assert_eq!(app.store.pref(ON).unwrap(), None);
                assert!(!app.drive_on());
            })
        });
    }

    /// Books of business `b1` kept with `role`.
    fn books_of(dir: &std::path::Path, name: &str, role: &str) -> std::path::PathBuf {
        let path = dir.join(name);
        drop(Store::open(path.clone()).unwrap());
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute(
                "INSERT INTO sync_state (id, business_id, business_name, timezone, user_id, role, today, applied_at) VALUES (1, 'b1', 'Cobros del Este', 'America/Santo_Domingo', 'u1', ?1, '2026-11-04', '2026-11-04T12:00:00Z')",
                [role],
            )
            .unwrap();
        path
    }

    /// B3 Q9 5b: only the cloud naming this PC's key lets a copy go; no key
    /// yet registers this PC's; anything else pauses Drive uploads with a
    /// reason. An answer that arrives after the books, the business's key
    /// or the Owner changed does nothing.
    #[gpui::test]
    fn a_copy_goes_only_when_the_cloud_names_this_pcs_key(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let owner = books_of(dir.path(), "b1.db", "owner");
        let admin = books_of(dir.path(), "b1-admin.db", "admin");
        let code = RecoveryCode::generate().unwrap();
        vault::save_drive_code("b1", &code).unwrap();
        let mine = code.key("b1").id();
        let (app, cx) = crate::ui::forms::test_app(cx, Store::open(owner.clone()).unwrap());
        cx.update(|window, cx| {
            app.update(cx, |app, cx| {
                app.demo_gate(Vec::new(), Vec::new(), window, cx);
                app.cloud.as_mut().unwrap().linked = Some("b1".into());
                assert!(app.drive_allowed());
                // Answering the check `back` checks ago; `daily` for the
                // daily copy, else Back up now.
                let mut answer = |app: &mut VzApp, back: u64, daily: bool, verdict: Verdict, mine: &str, books: &std::path::Path| {
                    let c = app.cloud.as_mut().unwrap();
                    c.drive.error = None;
                    let flow = c.drive.flow - back;
                    let did = app.key_checked(flow, verdict, None, daily, "b1", mine, books, window, cx);
                    (did, app.cloud.as_ref().unwrap().drive.error.clone())
                };
                assert_eq!(answer(app, 0, false, Verdict::Upload, &mine, &owner), (Checked::Upload, None));
                assert_eq!(answer(app, 0, false, Verdict::Register, &mine, &owner).0, Checked::Asked(Step::Register));
                assert!(app.cloud.as_ref().unwrap().drive.uploading, "waits for the registration");
                assert_eq!(answer(app, 0, false, Verdict::Confirm, &mine, &owner).0, Checked::Asked(Step::Confirm));
                assert!(app.cloud.as_ref().unwrap().drive.uploading, "waits for the confirmation");
                // An older check's answer: dropped, and the newer check still
                // holds uploads.
                assert_eq!(answer(app, 1, false, Verdict::Upload, &mine, &owner), (Checked::Dropped, None));
                assert!(app.cloud.as_ref().unwrap().drive.uploading);
                // The daily copy, with backups turned off meanwhile: nothing.
                assert!(!app.drive_on());
                assert_eq!(answer(app, 0, true, Verdict::Upload, &mine, &owner), (Checked::Dropped, None));
                assert!(!app.cloud.as_ref().unwrap().drive.uploading);
                let (did, said) = answer(app, 0, false, Verdict::OtherKey, &mine, &owner);
                assert_eq!(did, Checked::Paused);
                assert!(said.unwrap().contains("another recovery key"));
                assert!(!app.cloud.as_ref().unwrap().drive.uploading);
                let (did, said) = answer(app, 0, false, Verdict::Unchecked, &mine, &owner);
                assert_eq!(did, Checked::Paused);
                assert!(said.unwrap().contains("couldn't confirm"));
                assert_eq!(
                    answer(app, 0, false, Verdict::Offline, &mine, &owner),
                    (Checked::Paused, Some(DriveError::Offline.to_string()))
                );
                // Asked for another key than this PC's now: nothing.
                assert_eq!(answer(app, 0, false, Verdict::Upload, "ffffffffffff", &owner), (Checked::Dropped, None));
                // Other books opened meanwhile: nothing.
                assert_eq!(answer(app, 0, false, Verdict::Upload, &mine, &admin), (Checked::Dropped, None));
                // No longer the Owner: nothing.
                app.store = Store::open(admin.clone()).unwrap();
                assert!(!app.drive_allowed());
                assert_eq!(answer(app, 0, false, Verdict::Upload, &mine, &admin), (Checked::Dropped, None));
                assert_eq!(answer(app, 0, false, Verdict::Register, &mine, &admin), (Checked::Dropped, None));
                // The code forgotten on this PC: nothing.
                app.store = Store::open(owner.clone()).unwrap();
                vault::forget_drive_code("b1");
                assert_eq!(answer(app, 0, false, Verdict::Upload, &mine, &owner), (Checked::Dropped, None));
            })
        });
    }

    /// Back up now with no answer from the cloud about the key: nothing goes,
    /// uploads aren't left blocked, and the card says why.
    #[gpui::test]
    fn no_answer_about_the_key_sends_nothing_and_says_so(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let owner = books_of(dir.path(), "b1.db", "owner");
        vault::save_drive_code("b1", &RecoveryCode::generate().unwrap()).unwrap();
        let (app, cx) = crate::ui::forms::test_app(cx, Store::open(owner).unwrap());
        cx.update(|window, cx| {
            app.update(cx, |app, cx| {
                app.demo_gate(Vec::new(), Vec::new(), window, cx);
                app.cloud.as_mut().unwrap().linked = Some("b1".into());
                app.drive_backup(false, window, cx);
                assert!(app.cloud.as_ref().unwrap().drive.uploading, "waits for the cloud");
            })
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let c = app.read(cx).cloud.as_ref().unwrap();
            assert!(!c.drive.uploading);
            assert_eq!(c.drive.error, Some(DriveError::Offline.to_string()));
            assert_eq!(app.read(cx).store.pref(LAST).unwrap(), None, "nothing recorded as sent");
        });
    }

    /// B3 Q9 5b-3: a typed key is kept only if the cloud still names it, or
    /// (named only by Drive) a copy opened with it; anything else says why.
    #[test]
    fn a_typed_key_is_kept_only_on_the_clouds_or_a_copys_word() {
        const MINE: &str = "0a1b2c3d4e5f";
        let named = |v: serde_json::Value| still_named(&Outcome::Accepted(v), MINE);
        assert_eq!(named(serde_json::json!({ "keyId": MINE, "generation": 2 })), Ok(()));
        assert!(named(serde_json::json!({ "keyId": "ffffffffffff", "generation": 3 })).unwrap_err().contains("changed meanwhile"));
        assert!(named(serde_json::Value::Null).unwrap_err().contains("changed meanwhile"));
        assert!(named(serde_json::json!({ "keyId": MINE })).unwrap_err().contains("couldn't confirm"));
        assert!(still_named(&Outcome::Refused(serde_json::json!({ "code": "forbidden" })), MINE).unwrap_err().contains("couldn't confirm"));
        assert!(still_named(&Outcome::NotSent, MINE).unwrap_err().contains("No connection"));
        assert_eq!(opened(Ok(Some(chrono::Utc::now()))), Ok(()));
        assert!(opened(Ok(None)).unwrap_err().contains("doesn't open"));
        assert_eq!(opened(Err(DriveError::Offline)), Err(DriveError::Offline.to_string()));
    }

    /// Two windows backing up in the same minute never share a plain copy.
    #[test]
    fn each_window_and_moment_has_its_own_plain_copy() {
        let at = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let one = temp_copy_name("biz1", 10, at);
        assert_ne!(one, temp_copy_name("biz1", 11, at), "another window");
        assert_ne!(one, temp_copy_name("biz2", 10, at), "another business");
        // Windows' clock counts in 100 ns steps; one window makes one copy at a time.
        assert_ne!(one, temp_copy_name("biz1", 10, at + Duration::from_micros(1)), "another moment");
        assert!(!one.contains("biz1"), "the business id itself isn't in the name");
    }

    /// Copies left in the temp folder go; one being made right now stays.
    #[test]
    fn copies_left_behind_are_swept_and_one_in_use_stays() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old.db");
        std::fs::write(&old, b"plain").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - Duration::from_secs(3600))
            .unwrap();
        let new = dir.path().join("new.db");
        std::fs::write(&new, b"plain").unwrap();
        sweep(dir.path(), LEFT_BEHIND);
        assert!(!old.exists());
        assert!(new.exists());
    }

    /// The plain copy is deleted whatever happens: too large, or gone
    /// before it could be read.
    #[test]
    fn the_plain_copy_is_deleted_when_it_cant_be_encrypted() {
        let dir = tempfile::tempdir().unwrap();
        let key = RecoveryCode::from_secret([7; 16]).key("biz1");
        let big = dir.path().join("big.db");
        std::fs::write(&big, [1u8; 11]).unwrap();
        assert!(encrypt_file_within(&big, &key, "biz1", 10).is_err());
        assert!(!big.exists());
        assert!(encrypt_file(&dir.path().join("missing.db"), &key, "biz1").is_err());
        let fits = dir.path().join("fits.db");
        std::fs::write(&fits, [1u8; 10]).unwrap();
        assert!(encrypt_file_within(&fits, &key, "biz1", 10).is_ok());
        assert!(!fits.exists());
    }
}
