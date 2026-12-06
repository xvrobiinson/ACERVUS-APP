//! Copies in Google Drive made with an old recovery key (B3 Q9 5b-5): after
//! a new key, older copies stay until the Owner chooses. "Copies made with
//! an old key…" first asks the cloud, which must name this PC's key; then
//! one of the business's newest copies must open with it into whole books
//! (restorable, not merely uploaded); then each copy whose header names
//! one of this PC's old keys is downloaded and must decrypt with it. Only
//! those are listed, and only once the Owner confirms do exactly those go
//! to Drive's trash (kept 30 days). Nothing is ever deleted, and the old
//! keys stay on this PC so trashed copies can still be opened.

use gpui_kit::*;

use super::VzApp;
use super::drive::no_cloud;
use crate::i18n::t;
use crate::sync::drive::{self, OldCopies};
use crate::sync::drive_keys::{self, Verdict};
use crate::sync::encrypted::BackupKey;
use crate::sync::outbox::Outcome;
use crate::sync::vault;
use crate::tr;
use crate::ui::forms::drive_trash::Kind;

impl VzApp {
    /// Whether this PC keeps old recovery keys, other than the one in use,
    /// for the business open (asked once, until a key is kept or replaced:
    /// `drive_code_changed`).
    pub(crate) fn drive_old_keys_here(&self) -> bool {
        let Some(business) = self.store.cloud_link().ok().flatten().map(|l| l.business_id) else { return false };
        if let Some(c) = &self.cloud
            && let Some((known, here)) = &*c.drive.old_here.borrow()
            && *known == business
        {
            return *here;
        }
        let here = vault::drive_code(&business).is_some_and(|code| {
            let mine = code.key(&business).id();
            vault::old_drive_codes(&business).is_ok_and(|old| old.iter().any(|c| c.key(&business).id() != mine))
        });
        if let Some(c) = &self.cloud {
            *c.drive.old_here.borrow_mut() = Some((business, here));
        }
        here
    }

    /// "Copies made with an old key…": the cloud must name this PC's key
    /// first; this PC may be the one behind.
    pub(crate) fn review_old_copies(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.drive_on() {
            return;
        }
        let Some((business, code)) = self.drive_code() else { return };
        let busy = self.cloud.as_ref().is_none_or(|c| !c.online || c.drive.uploading || c.drive.rotating || c.drive.trashing);
        if busy {
            return;
        }
        let mine = code.key(&business).id();
        drop(code);
        let Some(answer) = self.cloud_query(drive_keys::ACTIVE, serde_json::json!({ "businessId": business })) else {
            return self.notify_error(no_cloud(), window, cx);
        };
        if let Some(c) = &mut self.cloud {
            c.drive.trashing = true;
        }
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let outcome = answer.await.unwrap_or(Outcome::NoAnswer);
            let _ = this.update_in(cx, |app, window, cx| app.old_copies_named(&outcome, &business, &mine, window, cx));
        })
        .detach();
    }

    /// The cloud answered: with the same Owner, business and key still here
    /// and the cloud naming this PC's key, the newest backup is proven
    /// restorable, then the old-key copies are proven and listed.
    fn old_copies_named(&mut self, outcome: &Outcome, business: &str, mine: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(c) = &mut self.cloud {
            c.drive.trashing = false;
        }
        cx.notify();
        let code = self.drive_code().filter(|(b, code)| b == business && code.key(b).id() == mine);
        let Some((_, code)) = code.filter(|_| self.drive_on()) else { return };
        if let Err(why) = named_here(outcome, mine) {
            return self.notify_error(why, window, cx);
        }
        let old = match vault::old_drive_codes(business) {
            Ok(old) if old.iter().any(|c| c.key(business).id() != mine) => old,
            Ok(_) => return self.notify_success(none_found(), window, cx),
            Err(e) => {
                log::error!("old Drive recovery keys not read: {e}");
                return self.notify_error(
                    t(
                        "Windows couldn't read the old recovery keys on this PC. Nothing was changed.",
                        "Windows no pudo leer las claves de recuperación viejas en esta PC. No se cambió nada.",
                    ),
                    window,
                    cx,
                );
            }
        };
        let (business, mine) = (business.to_string(), mine.to_string());
        let dir = super::drive_restore::restore_temp();
        self.plain_job(
            move |token, folder| {
                let copies = drive::newest_copies(token, folder, &business)?;
                let Some(made) = super::drive_restore::recoverable(copies, &business, &code, &dir)? else { return Ok(None) };
                let keys: Vec<BackupKey> = old.iter().map(|c| c.key(&business)).collect();
                let found = drive::old_key_copies(token, folder, &business, &keys, &code.key(&business))?;
                Ok(Some((made, found)))
            },
            move |app, result, window, cx| match result {
                Err(e) => app.notify_error(e.to_string(), window, cx),
                // Nothing proves the backups made with the key in use can
                // be restored: the older copies stay.
                Ok(None) => app.notify_error(
                    t(
                        "No backup in Google Drive made with the recovery key in use could be opened, so the older copies stay. Back up now, then try again.",
                        "Ninguna copia en Google Drive hecha con la clave de recuperación en uso se pudo abrir, así que las copias anteriores se quedan. Copia ahora y vuelve a intentarlo.",
                    ),
                    window,
                    cx,
                ),
                Ok(Some((_, found))) if found.copies.is_empty() => app.notify_success(none_found(), window, cx),
                Ok(Some((made, found))) => {
                    let made = local(&made.to_rfc3339());
                    let (kind, ids) = old_kind(found, &mine);
                    app.open_drive_trash(ids, made, kind, window, cx);
                }
            },
            window,
            cx,
        );
    }

    /// The Owner confirmed: the key the copies were proven against
    /// (`reviewed`) must still be this PC's, and the cloud must still name
    /// it; then exactly the copies shown, proven again, go to Drive's trash.
    pub(crate) fn trash_old_copies(&mut self, shown: Vec<String>, reviewed: String, window: &mut Window, cx: &mut Context<Self>) {
        let code = self.drive_code().filter(|(b, code)| code.key(b).id() == reviewed);
        let Some((business, code)) = code.filter(|_| self.drive_on()) else {
            return self.notify_error(
                t(
                    "This business or its recovery key changed meanwhile. Nothing more was done.",
                    "Este negocio o su clave de recuperación cambió mientras tanto. No se hizo nada más.",
                ),
                window,
                cx,
            );
        };
        drop(code);
        let busy = self.cloud.as_ref().is_none_or(|c| !c.online || c.drive.uploading || c.drive.rotating || c.drive.trashing);
        let answer = (!busy).then(|| self.cloud_query(drive_keys::ACTIVE, serde_json::json!({ "businessId": business }))).flatten();
        let Some(answer) = answer else {
            return self.notify_error(t("Nothing was moved to Drive's trash.", "No se movió nada a la papelera de Drive."), window, cx);
        };
        if let Some(c) = &mut self.cloud {
            c.drive.trashing = true;
        }
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let outcome = answer.await.unwrap_or(Outcome::NoAnswer);
            let _ = this.update_in(cx, |app, window, cx| app.old_copies_moved(&outcome, &business, &reviewed, shown, window, cx));
        })
        .detach();
    }

    /// The cloud answered before moving: with the same business and key
    /// still here and the cloud naming it, the shown copies are proven again
    /// and moved.
    fn old_copies_moved(
        &mut self,
        outcome: &Outcome,
        business: &str,
        mine: &str,
        shown: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(c) = &mut self.cloud {
            c.drive.trashing = false;
        }
        cx.notify();
        let code = self.drive_code().filter(|(b, code)| b == business && code.key(b).id() == mine);
        let Some((_, code)) = code.filter(|_| self.drive_on()) else { return };
        if let Err(why) = named_here(outcome, mine) {
            return self.notify_error(why, window, cx);
        }
        let old = match vault::old_drive_codes(business) {
            Ok(old) => old,
            Err(e) => {
                log::error!("old Drive recovery keys not read: {e}");
                return self.notify_error(t("Nothing was moved to Drive's trash.", "No se movió nada a la papelera de Drive."), window, cx);
            }
        };
        let business = business.to_string();
        self.plain_job(
            move |token, folder| {
                let keys: Vec<BackupKey> = old.iter().map(|c| c.key(&business)).collect();
                drive::trash_old(token, folder, &business, &shown, &keys, &code.key(&business))
            },
            move |app, result, window, cx| match result {
                Err(e) => app.notify_error(e.to_string(), window, cx),
                Ok(0) => app.notify_error(t("Nothing was moved to Drive's trash.", "No se movió nada a la papelera de Drive."), window, cx),
                Ok(moved) => app.notify_success(
                    tr!(
                        "Moved to Drive's trash: {moved}. Google keeps them there for 30 days.",
                        "Movidas a la papelera de Drive: {moved}. Google las guarda ahí 30 días."
                    ),
                    window,
                    cx,
                ),
            },
            window,
            cx,
        );
    }
}

/// Whether the cloud's answer names this PC's key (`Ok`), else why
/// nothing is offered.
fn named_here(outcome: &Outcome, mine: &str) -> Result<(), &'static str> {
    match drive_keys::verdict(outcome, mine) {
        Verdict::Upload => Ok(()),
        Verdict::Offline => Err(no_cloud()),
        Verdict::OtherKey => Err(t(
            "This PC's recovery key isn't the one this business uses now, so no copies are offered. Enter the new key first.",
            "La clave de recuperación de esta PC no es la que usa este negocio ahora, así que no se ofrecen copias. Escribe primero la clave nueva.",
        )),
        _ => Err(t(
            "The cloud couldn't confirm this business's recovery key, so no copies are offered. Try again later.",
            "La nube no pudo confirmar la clave de recuperación de este negocio, así que no se ofrecen copias. Vuelve a intentarlo más tarde.",
        )),
    }
}

fn none_found() -> &'static str {
    t(
        "No copies made with an old key that this PC can open were found in Google Drive.",
        "No se encontraron en Google Drive copias hechas con una clave vieja que esta PC pueda abrir.",
    )
}

/// An RFC 3339 time in local time, as the window shows it.
fn local(at: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(at)
        .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|_| at.to_string())
}

/// What the window says about `found` (proven against the key `mine`),
/// and the ids it asks about.
fn old_kind(found: OldCopies, mine: &str) -> (Kind, Vec<String>) {
    let mut dates: Vec<&str> = found.copies.iter().map(|(_, made)| made.as_str()).collect();
    dates.sort_unstable();
    let first = dates.first().map(|d| local(d)).unwrap_or_default();
    let last = dates.last().map(|d| local(d)).unwrap_or_default();
    let kind = Kind::OldKey { first, last, more: found.more, key: mine.to_string() };
    (kind, found.copies.into_iter().map(|(id, _)| id).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    /// Only the cloud naming this PC's key lets copies be offered.
    #[test]
    fn copies_are_offered_only_when_the_cloud_names_this_pcs_key() {
        const MINE: &str = "0a1b2c3d4e5f";
        let said = |v: serde_json::Value| named_here(&Outcome::Accepted(v), MINE);
        assert_eq!(said(serde_json::json!({ "keyId": MINE, "generation": 2 })), Ok(()));
        assert!(said(serde_json::json!({ "keyId": "ffffffffffff", "generation": 3 })).unwrap_err().contains("isn't the one"));
        assert!(said(serde_json::Value::Null).unwrap_err().contains("couldn't confirm"), "no key yet");
        assert!(said(serde_json::json!({ "keyId": MINE })).unwrap_err().contains("couldn't confirm"));
        assert!(named_here(&Outcome::Refused(serde_json::json!({ "code": "forbidden" })), MINE).unwrap_err().contains("couldn't confirm"));
        assert!(named_here(&Outcome::NoAnswer, MINE).unwrap_err().contains("connection"));
    }

    #[test]
    fn the_window_gives_the_copies_dates_from_first_to_last() {
        let found = OldCopies {
            copies: vec![("b".into(), "2026-11-20T12:00:00Z".into()), ("a".into(), "2026-11-02T12:00:00Z".into())],
            more: true,
        };
        let (kind, ids) = old_kind(found, "0a1b2c3d4e5f");
        assert_eq!(ids, ["b", "a"]);
        let Kind::OldKey { first, last, more, key } = kind else { panic!("old key") };
        assert!(first.starts_with("2026-11-02") && last.starts_with("2026-11-20") && more, "{first} {last}");
        assert_eq!(key, "0a1b2c3d4e5f");
    }
}
