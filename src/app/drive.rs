//! Backups to the person's Google Drive, the "cloud backup" (the Drive work
//! itself is in `sync::drive`). A backup holds the whole books, so only the
//! business's Owner makes them (W9, U1), and only once they turn them on for
//! that business's books on this PC: "Turn on" asks Google for the
//! `drive.file` permission then (signing in doesn't). A backup goes up right
//! away, every day after that, and after each "Back up database". The
//! choice, and the last upload, are kept in the books open on this PC (one
//! file per business). The server's own check is S13's token gate.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui_kit::*;

use super::VzApp;
use crate::i18n::t;
use crate::sync::auth::{self, AuthError, GoogleDone};
use crate::sync::drive::{self, DriveError, Uploaded};
use crate::sync::vault;
use crate::sync::wire::Need;
use crate::tr;

/// "on" or "off" once the Owner chose for these books; unset is off (before
/// W9 it followed the Google connection).
const ON: &str = "drive_backups";
/// The backups folder's Drive id.
const FOLDER: &str = "drive_folder";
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
}

impl VzApp {
    /// Whether this person may back the books up to Drive: the business's
    /// Owner only, as the cloud tells this PC.
    pub(crate) fn drive_allowed(&self) -> bool {
        self.role().is_some_and(|r| r.allows(Need::Owner))
    }

    /// What the Drive card tells the Owner until Drive copies are encrypted
    /// (the Q9 release gate, owner 2026-12-02). None for anyone who can't
    /// back up to Drive.
    pub(crate) fn drive_notice(&self) -> Option<&'static str> {
        self.drive_allowed()
            .then(|| t("Copies in Google Drive are not encrypted yet.", "Las copias en Google Drive aún no están cifradas."))
    }

    /// Whether backups go to Drive: for the Owner, once turned on for these
    /// books.
    pub(crate) fn drive_on(&self) -> bool {
        self.drive_allowed() && self.store.pref(ON).ok().flatten().as_deref() == Some("on")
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
        let Some(c) = &mut self.cloud else { return };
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
        // Already connected (turned off for these books): on again at once.
        if c.drive.connected == Some(true) {
            if let Err(e) = self.store.set_pref(ON, Some("on")) {
                log::error!("Drive backups not turned on: {e:#}");
            }
            self.drive_backup(false, window, cx);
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
                // Still the Owner after the wait in the browser.
                let allowed = app.drive_allowed();
                let Some(c) = &mut app.cloud else { return };
                c.drive.linking = None;
                match result {
                    Ok(()) => {
                        c.drive.connected = Some(true);
                        if !allowed {
                            return cx.notify();
                        }
                        if let Err(e) = app.store.set_pref(ON, Some("on")) {
                            log::error!("Drive backups not turned on: {e:#}");
                        }
                        app.drive_backup(false, window, cx);
                    }
                    Err(e) => c.drive.error = Some(e.to_string()),
                }
                cx.notify();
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
        // Others never ask the cloud for a Google token.
        if !self.drive_allowed() {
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
        if !self.drive_allowed() {
            return;
        }
        let name = self.default_backup_name();
        let Some(c) = &mut self.cloud else { return };
        if c.drive.uploading {
            return;
        }
        let Some(stored) = vault::load(&c.endpoints.cloud) else { return };
        // A verified copy in the temp folder, deleted once sent.
        let file = std::env::temp_dir().join(format!("acervus-drive-{}", name));
        if let Err(e) = self.store.backup_to(&file) {
            log::error!("Drive backup not made: {e:#}");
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
            let result = auth::google_token(&ep, &stored.session)
                .map_err(|e| match e {
                    AuthError::Offline => DriveError::Offline,
                    AuthError::GoogleNotLinked => DriveError::NotConnected,
                    e => DriveError::Refused(e.to_string()),
                })
                .and_then(|token| drive::backup(&token, &file, &name, folder.as_deref()));
            if let Err(e) = std::fs::remove_file(&file) {
                log::warn!("temporary backup not deleted: {e}");
            }
            result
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
                log::info!("backup sent to Google Drive ({} old ones deleted); another business is open now", up.pruned);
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
                if let Err(e) = self.store.record_backup_time() {
                    log::warn!("could not record backup time: {e}");
                }
                log::info!("backup sent to Google Drive ({} old ones deleted)", up.pruned);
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
        let up = || Ok(Uploaded { folder: "folder1".into(), pruned: 0 });
        let recorded = |store: &Store| (store.pref(LAST).unwrap().is_some(), store.pref(FOLDER).unwrap());
        cx.update(|window, cx| {
            app.update(cx, |app, cx| {
                app.demo_gate(Vec::new(), Vec::new(), window, cx);
                let a = app.store.path().to_path_buf();
                // Still the same books: recorded there.
                app.drive_backup_done(up(), true, &a, window, cx);
                assert_eq!(recorded(&app.store), (true, Some("folder1".into())));
                // Another business opened meanwhile: nothing is written to it.
                app.store = Store::open(dir.path().join("data/b.db")).unwrap();
                app.drive_backup_done(up(), true, &a, window, cx);
                assert_eq!(recorded(&app.store), (false, None));
                assert!(!app.cloud.as_ref().unwrap().drive.uploading);
            })
        });
    }
}
