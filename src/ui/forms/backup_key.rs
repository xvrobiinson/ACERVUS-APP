//! The recovery key an encrypted Drive copy (`.acvb`, B3 Q9) was made with,
//! typed when this PC doesn't have it. Checked against the copy's key id
//! before anything is decrypted; then the copy opens for the two-step
//! restore (`VzApp::open_encrypted`).

use std::path::PathBuf;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{WindowExt as _, v_flex};
use gpui_kit::*;

use super::sheet::{self, field, footer};
use super::value;
use crate::app::VzApp;
use crate::i18n::t;
use crate::sync::encrypted::RecoveryCode;
use crate::ui::forms::drive_key::typed_code;
use crate::ui::theme::{Typeset as _, palette, space, text};

pub struct BackupKeyForm {
    app: WeakEntity<VzApp>,
    path: PathBuf,
    business: String,
    /// The key id in the copy's header.
    key_id: String,
    pub typed: Entity<InputState>,
    pub error: Option<String>,
    _subs: Vec<Subscription>,
}

/// The typed key, if it is one and is the key the copy names.
fn typed_key(typed: &str, business: &str, key_id: &str) -> Result<RecoveryCode, &'static str> {
    let code = typed_code(typed)?;
    if code.key(business).id() != key_id {
        return Err(t("This key doesn't open this backup.", "Esta clave no abre esta copia."));
    }
    Ok(code)
}

impl BackupKeyForm {
    pub fn new(
        app: WeakEntity<VzApp>,
        path: PathBuf,
        business: String,
        key_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let typed = cx.new(|cx| InputState::new(window, cx).placeholder("XXXXX-XXXXX-XXXXX-XXXXX-XXXXX-XXXXX"));
        let subs = vec![cx.subscribe_in(&typed, window, |this: &mut Self, _, ev: &InputEvent, _, cx| {
            if let InputEvent::Change = ev {
                this.error = None;
                cx.notify()
            }
        })];
        Self { app, path, business, key_id, typed, error: None, _subs: subs }
    }

    /// The key is the copy's: the window closes and the copy opens.
    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = match typed_key(&value(&self.typed, cx), &self.business, &self.key_id) {
            Ok(code) => code,
            Err(e) => {
                self.error = Some(e.to_string());
                return cx.notify();
            }
        };
        self.typed.update(cx, |s, cx| s.set_value(String::new(), window, cx));
        window.close_dialog(cx);
        let (path, business) = (self.path.clone(), self.business.clone());
        let _ = self.app.update(cx, |app, cx| app.open_encrypted(path, business, vec![code], true, window, cx));
    }
}

impl Render for BackupKeyForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        sheet::pinned(
            v_flex()
                .gap(px(space::L))
                .child(div().typeset(text::BODY).text_color(p.muted).child(t(
                    "This backup is encrypted with a recovery key this PC doesn't have. Enter that key to restore it.",
                    "Esta copia está cifrada con una clave de recuperación que esta PC no tiene. Escribe esa clave para restaurarla.",
                )))
                .child(field(
                    &p,
                    t("Recovery key", "Clave de recuperación"),
                    sheet::tall(Input::new(&self.typed), &p),
                    None,
                    self.error.clone(),
                )),
            footer(&p, t("Continue", "Continuar"), true, false, cx.listener(|this, _, w, cx| this.submit(w, cx))),
            window,
        )
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn only_the_key_the_copy_names_is_taken() {
        let code = RecoveryCode::from_secret([5; 16]);
        let key_id = code.key("biz_A").id();
        assert_eq!(typed_key(&code.shown().to_lowercase(), "biz_A", &key_id).unwrap().secret(), code.secret());
        assert!(typed_key(&code.shown(), "biz_B", &key_id).unwrap_err().contains("doesn't open this backup"));
        let other = RecoveryCode::from_secret([6; 16]).shown();
        assert!(typed_key(&other, "biz_A", &key_id).unwrap_err().contains("doesn't open this backup"));
        assert!(typed_key(&code.shown()[..20], "biz_A", &key_id).unwrap_err().contains("30"));
    }
}
