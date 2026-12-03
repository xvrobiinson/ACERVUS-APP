//! Asks the Owner before old copies from before encryption go to Drive's
//! trash (B3 Q9), and says what the trash does and doesn't do.

use gpui_kit::component::{WindowExt as _, v_flex};
use gpui_kit::*;

use super::danger_footer;
use crate::app::VzApp;
use crate::i18n::t;
use crate::tr;
use crate::ui::theme::{Typeset as _, palette, space, text};

pub struct DriveTrashForm {
    app: WeakEntity<VzApp>,
    /// The Drive ids of the copies listed just now.
    ids: Vec<String>,
    sent: bool,
}

impl DriveTrashForm {
    pub fn new(app: WeakEntity<VzApp>, ids: Vec<String>) -> Self {
        Self { app, ids, sent: false }
    }

    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sent {
            return;
        }
        self.sent = true;
        window.close_dialog(cx);
        let ids = std::mem::take(&mut self.ids);
        let _ = self.app.update(cx, |app, cx| app.trash_plain_copies(ids, window, cx));
    }
}

impl Render for DriveTrashForm {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let n = self.ids.len();
        let say = |s: String| div().typeset(text::BODY).text_color(p.text).child(s);
        v_flex()
            .gap(px(space::M))
            .child(say(tr!(
                "Old copies in your Google Drive aren't encrypted: {n}. They are from before backups were encrypted, may include other businesses you backed up with this Google account, and anyone who gets into that account can read them.",
                "Copias viejas en tu Google Drive sin cifrar: {n}. Son de antes de que las copias se cifraran, pueden incluir otros negocios que copiaste con esta cuenta de Google, y cualquiera que entre en esa cuenta puede leerlas."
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
            )))
            .child(danger_footer(
                "drive-trash-plain",
                &tr!("Move {n} to Drive's trash", "Mover {n} a la papelera de Drive"),
                !self.sent,
                cx.listener(|this, _, w, cx| this.submit(w, cx)),
            ))
    }
}
