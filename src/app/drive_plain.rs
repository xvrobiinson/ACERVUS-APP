//! Copies in Google Drive from before backups were encrypted (B3 Q9). Each
//! backup counts them (`Uploaded::plain`) and the Owner's Drive card says
//! how many. "Move them to Drive's trash" first downloads the business's
//! newest encrypted copies and opens one with this PC's recovery key into
//! whole books (the owner, 2026-12-03: recoverable, not merely uploaded);
//! only then are the old copies listed again and the Owner asked. Exactly
//! the copies shown that are still old plain copies are moved.
//! Nothing is ever deleted: Drive keeps its trash for 30 days.

use std::path::PathBuf;

use gpui_kit::*;

use super::VzApp;
use super::drive::{FOLDER, PLAIN, drive_error};
use crate::i18n::t;
use crate::sync::auth;
use crate::sync::drive::{self, DriveError};
use crate::sync::vault;
use crate::tr;

impl VzApp {
    /// How many old plain copies the last backup found in Drive (the
    /// Owner's only).
    pub(crate) fn drive_plain(&self) -> usize {
        if !self.drive_allowed() {
            return 0;
        }
        self.store.pref(PLAIN).ok().flatten().and_then(|n| n.parse().ok()).unwrap_or(0)
    }

    /// Starts a Drive job on a background thread with a Google token:
    /// `job`'s answer goes to `done` if the same books are still open and
    /// the person is still the Owner.
    pub(super) fn plain_job<T: Send + 'static>(
        &mut self,
        job: impl FnOnce(&auth::GoogleToken, Option<&str>) -> Result<T, DriveError> + Send + 'static,
        done: impl FnOnce(&mut Self, Result<T, DriveError>, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.drive_allowed() {
            return;
        }
        let folder = self.store.pref(FOLDER).ok().flatten();
        let books: PathBuf = self.store.path().to_path_buf();
        let Some(c) = &mut self.cloud else { return };
        if c.drive.trashing {
            return;
        }
        let Some(stored) = vault::load(&c.endpoints.cloud) else { return };
        let ep = c.endpoints.clone();
        c.drive.trashing = true;
        cx.notify();
        let task = cx.background_spawn(async move {
            auth::google_token(&ep, &stored.session).map_err(drive_error).and_then(|token| job(&token, folder.as_deref()))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |app, window, cx| {
                if let Some(c) = &mut app.cloud {
                    c.drive.trashing = false;
                }
                cx.notify();
                if app.drive_allowed() && app.store.path() == books {
                    done(app, result, window, cx);
                }
            });
        })
        .detach();
    }

    fn set_plain(&mut self, n: usize) {
        if let Err(e) = self.store.set_pref(PLAIN, Some(&n.to_string())) {
            log::warn!("old Drive copies not counted: {e:#}");
        }
    }

    /// "Move them to Drive's trash": checks an encrypted copy in Drive opens
    /// into whole books, lists the old plain copies again, then asks the
    /// Owner.
    pub(crate) fn review_plain_copies(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((business, code)) = self.drive_code() else {
            return self.notify_error(
                t(
                    "Set up a recovery key before backing up to Google Drive.",
                    "Configura una clave de recuperación antes de copiar a Google Drive.",
                )
                .to_string(),
                window,
                cx,
            );
        };
        let dir = super::drive_restore::restore_temp();
        self.plain_job(
            move |token, folder| {
                let copies = drive::newest_copies(token, folder, &business)?;
                let Some(made) = super::drive_restore::recoverable(copies, &business, &code, &dir)? else { return Ok(None) };
                Ok(Some((made, drive::plain_copies(token, folder)?)))
            },
            |app, listed, window, cx| match listed {
                Err(e) => app.notify_error(e.to_string(), window, cx),
                // Nothing in Drive proves the backups there can be restored:
                // the old copies stay.
                Ok(None) => app.notify_error(
                    t(
                        "No encrypted backup in Google Drive could be opened with your recovery key, so the old copies stay. Back up now, then try again.",
                        "Ninguna copia cifrada en Google Drive se pudo abrir con tu clave de recuperación, así que las copias viejas se quedan. Copia ahora y vuelve a intentarlo.",
                    )
                    .to_string(),
                    window,
                    cx,
                ),
                Ok(Some((made, ids))) => {
                    app.set_plain(ids.len());
                    if ids.is_empty() {
                        app.notify_success(
                            t(
                                "No old copies without encryption were found in Google Drive.",
                                "No se encontraron copias viejas sin cifrar en Google Drive.",
                            ),
                            window,
                            cx,
                        );
                    } else {
                        let made = made.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string();
                        app.open_drive_trash(ids, made, crate::ui::forms::drive_trash::Kind::Plain, window, cx);
                    }
                }
            },
            window,
            cx,
        );
    }

    /// The Owner confirmed: the copies shown go to Drive's trash, then
    /// what's left is counted again.
    pub(crate) fn trash_plain_copies(&mut self, shown: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.plain_job(
            move |token, folder| {
                let trashed = drive::trash_plain(token, folder, &shown)?;
                let left = drive::plain_copies(token, folder).map(|ids| ids.len());
                Ok((trashed, left))
            },
            |app, result, window, cx| match result {
                Err(e) => app.notify_error(e.to_string(), window, cx),
                Ok((moved, left)) => {
                    if let Ok(left) = left {
                        app.set_plain(left);
                    }
                    if moved == 0 {
                        app.notify_error(t("Nothing was moved to Drive's trash.", "No se movió nada a la papelera de Drive."), window, cx);
                    } else {
                        app.notify_success(
                            tr!(
                                "Moved to Drive's trash: {moved}. Google keeps them there for 30 days.",
                                "Movidas a la papelera de Drive: {moved}. Google las guarda ahí 30 días."
                            ),
                            window,
                            cx,
                        );
                    }
                }
            },
            window,
            cx,
        );
    }
}
