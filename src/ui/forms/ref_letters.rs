//! Settings › Business › Reference letters (V2 slice 4c-2, owner pick W2;
//! the web's `settings-references.tsx`): the letters new loan references
//! start with ("PA" in PA-0128-03). Loans already made keep theirs. A synced
//! business changes them in the cloud, which checks the role and the letters
//! (`businesses:setRefPrefix`); a book kept on this PC saves them here.

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::v_flex;
use gpui_kit::*;
use serde_json::json;

use super::business::{changed, send};
use super::sheet;
use super::{error_banner, value};
use crate::app::VzApp;
use crate::domain::references::{clean_prefix, format_ref};
use crate::i18n::t;
use crate::sync::outbox::Outcome;
use crate::tr;
use crate::ui::theme::{palette, space};

/// What a new reference would look like with what was typed, or with the
/// saved letters while what was typed can't be used.
pub fn sample_ref(typed: &str, saved: &str) -> String {
    format_ref(&clean_prefix(typed).unwrap_or_else(|| saved.to_string()), 128, 3)
}

pub struct RefLettersForm {
    app: WeakEntity<VzApp>,
    /// The cloud business, or none for a book kept on this PC.
    business_id: Option<String>,
    saved: String,
    pub letters: Entity<InputState>,
    busy: bool,
    error: Option<String>,
    _subs: Vec<Subscription>,
}

impl RefLettersForm {
    pub fn new(app: WeakEntity<VzApp>, business_id: Option<String>, saved: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let letters = cx.new(|cx| InputState::new(window, cx).default_value(saved.clone()));
        let subs = vec![changed(&letters, window, cx)];
        Self { app, business_id, saved, letters, busy: false, error: None, _subs: subs }
    }

    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(letters) = clean_prefix(&value(&self.letters, cx)) else { return };
        if letters == self.saved || self.busy {
            return;
        }
        let Some(id) = self.business_id.clone() else {
            match self.app.update(cx, |app, cx| app.save_ref_letters(&letters, cx)) {
                Ok(Ok(letters)) => self.done(letters, window, cx),
                Ok(Err(e)) => {
                    self.error = Some(e);
                    cx.notify();
                }
                Err(_) => {}
            }
            return;
        };
        self.busy = true;
        self.error = None;
        cx.notify();
        let args = json!({ "businessId": id, "prefix": letters });
        send(&self.app, "businesses:setRefPrefix", args, window, cx, move |this, outcome, window, cx| {
            this.busy = false;
            if !matches!(outcome, Outcome::Accepted(_)) {
                this.error = this.app.read_with(cx, |app, _| app.call_failed(&outcome)).ok();
                return cx.notify();
            }
            this.done(letters, window, cx);
        });
    }

    fn done(&mut self, letters: String, window: &mut Window, cx: &mut Context<Self>) {
        window.close_dialog(cx);
        let said = tr!("New loans will start with {letters}", "Los préstamos nuevos empezarán con {letters}");
        let _ = self.app.update(cx, |app, cx| app.notify_success(said, window, cx));
    }
}

impl Render for RefLettersForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let typed = value(&self.letters, cx);
        let letters = clean_prefix(&typed);
        let problem = (!typed.trim().is_empty() && letters.is_none())
            .then(|| t("Use 1 to 4 letters or numbers.", "Usa de 1 a 4 letras o números.").to_string());
        let sample = sample_ref(&typed, &self.saved);
        let hint = tr!(
            "New loans only, like {sample}. References already given never change.",
            "Solo préstamos nuevos, como {sample}. Las referencias ya dadas no cambian."
        );
        sheet::pinned(
            v_flex().gap(px(space::L)).children(error_banner(&p, &self.error)).child(sheet::field(
                &p,
                t("Reference letters", "Letras de las referencias"),
                sheet::tall(Input::new(&self.letters), &p),
                Some(hint),
                problem,
            )),
            sheet::footer(
                &p,
                t("Save", "Guardar"),
                letters.is_some_and(|l| l != self.saved),
                self.busy,
                cx.listener(|this, _, w, cx| this.submit(w, cx)),
            ),
            window,
        )
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn the_sample_shows_what_was_typed_or_the_saved_letters() {
        assert_eq!(sample_ref("vz", "PA"), "VZ-0128-03");
        assert_eq!(sample_ref("", "PA"), "PA-0128-03");
        assert_eq!(sample_ref("ABCDE", "PA"), "PA-0128-03");
    }
}
