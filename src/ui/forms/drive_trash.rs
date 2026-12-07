//! Asks the Owner before old copies go to Drive's trash (B3 Q9): from
//! before encryption, or made with an old recovery key (5b-5); and says
//! what the trash does and doesn't do.

use gpui_kit::component::{WindowExt as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::sheet::{self, danger_footer};
use crate::app::VzApp;
use crate::i18n::t;
use crate::tr;
use crate::ui::theme::{Typeset as _, palette, space, text};

/// Which old copies the window asks about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// From before backups were encrypted.
    Plain,
    /// Made with an old recovery key, proven by decrypting each: made from
    /// `first` to `last`; `more`: others are left for the next look. `key`:
    /// the id of the key in use when they were proven; moving them needs it
    /// still in use, here and in the cloud.
    OldKey { first: String, last: String, more: bool, key: String },
}

pub struct DriveTrashForm {
    app: WeakEntity<VzApp>,
    /// The Drive ids of the copies listed just now.
    ids: Vec<String>,
    /// When the encrypted copy that was opened was made.
    checked: String,
    kind: Kind,
    sent: bool,
}

impl DriveTrashForm {
    pub fn new(app: WeakEntity<VzApp>, ids: Vec<String>, checked: String, kind: Kind) -> Self {
        Self { app, ids, checked, kind, sent: false }
    }

    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sent {
            return;
        }
        self.sent = true;
        window.close_dialog(cx);
        let ids = std::mem::take(&mut self.ids);
        let _ = self.app.update(cx, |app, cx| match &self.kind {
            Kind::Plain => app.trash_plain_copies(ids, window, cx),
            Kind::OldKey { key, .. } => app.trash_old_copies(ids, key.clone(), window, cx),
        });
    }
}

impl Render for DriveTrashForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let (n, checked) = (self.ids.len(), self.checked.clone());
        let say = |s: String| div().typeset(text::BODY).text_color(p.text).child(s);
        let footer = danger_footer(
            &p,
            "drive-trash-plain",
            &tr!("Move {n} to Drive's trash", "Mover {n} a la papelera de Drive"),
            !self.sent,
            cx.listener(|this, _, w, cx| this.submit(w, cx)),
        );
        if let Kind::OldKey { first, last, more, .. } = &self.kind {
            let (first, last) = (first.clone(), last.clone());
            // One date when they all share it (one copy, or the same minute).
            let found = if first == last {
                tr!(
                    "Copies in your Google Drive made with an old recovery key: {n}, made on {first}. Each was downloaded and opened with that key.",
                    "Copias en tu Google Drive hechas con una clave de recuperación vieja: {n}, hechas el {first}. Cada una se descargó y se abrió con esa clave."
                )
            } else {
                tr!(
                    "Copies in your Google Drive made with an old recovery key: {n}, made from {first} to {last}. Each was downloaded and opened with that key.",
                    "Copias en tu Google Drive hechas con una clave de recuperación vieja: {n}, hechas del {first} al {last}. Cada una se descargó y se abrió con esa clave."
                )
            };
            let fields = v_flex()
                .gap(px(space::M))
                .child(say(found))
                .child(say(tr!(
                    "Your newest backup in Google Drive, from {checked}, was downloaded and opened with the recovery key in use, so it can be restored.",
                    "Tu copia más reciente en Google Drive, del {checked}, se descargó y se abrió con la clave de recuperación en uso, así que se puede restaurar."
                )))
                .when(*more, |this| {
                    this.child(say(
                        t(
                            "More copies made with an old key are still in Drive. Look again after these are moved.",
                            "Quedan más copias hechas con una clave vieja en Drive. Vuelve a mirar después de mover estas.",
                        )
                        .to_string(),
                    ))
                })
                .child(say(
                    t(
                        "In Drive's trash they can still be restored for 30 days. This PC keeps the old keys, so those copies can still be opened.",
                        "En la papelera de Drive todavía se pueden restaurar durante 30 días. Esta PC guarda las claves viejas, así que esas copias todavía se pueden abrir.",
                    )
                    .to_string(),
                ))
                .child(div().typeset(text::BODY).text_color(p.muted).child(t(
                    "Backups made with the recovery key in use and the books themselves aren't touched.",
                    "Las copias hechas con la clave de recuperación en uso y los registros en sí no se tocan.",
                )));
            return sheet::pinned(fields, footer, window).into_any_element();
        }
        let fields = v_flex()
            .gap(px(space::M))
            .child(say(tr!(
                "Old copies in your Google Drive aren't encrypted: {n}. They are from before backups were encrypted, may include other businesses you backed up with this Google account, and anyone who gets into that account can read them.",
                "Copias viejas en tu Google Drive sin cifrar: {n}. Son de antes de que las copias se cifraran, pueden incluir otros negocios que copiaste con esta cuenta de Google, y cualquiera que entre en esa cuenta puede leerlas."
            )))
            .child(say(tr!(
                "Your encrypted backup in Google Drive from {checked} was downloaded and opened with your recovery key, so it can be restored.",
                "Tu copia cifrada en Google Drive del {checked} se descargó y se abrió con tu clave de recuperación, así que se puede restaurar."
            )))
            .child(say(
                t(
                    "In Drive's trash they can still be restored for 30 days, by you or by anyone who gets into your Google account. To remove them for good sooner, empty the trash in Google Drive.",
                    "En la papelera de Drive todavía se pueden restaurar durante 30 días, por ti o por cualquiera que entre en tu cuenta de Google. Para quitarlas del todo antes, vacía la papelera en Google Drive.",
                )
                .to_string(),
            ))
            .child(div().typeset(text::BODY).text_color(p.muted).child(t(
                "Your encrypted backups and the books themselves aren't touched.",
                "Tus copias cifradas y los registros en sí no se tocan.",
            )));
        sheet::pinned(fields, footer, window).into_any_element()
    }
}
