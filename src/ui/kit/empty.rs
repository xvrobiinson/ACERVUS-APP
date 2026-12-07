//! Empty: what a list or card shows when it has nothing yet (the web's
//! `Empty`, src/ui/kit.tsx; `.empty` in styles.css): a faint icon and the
//! words, centred and muted. Optionally a heading above the words and a
//! button under them, for the places that had one. Visual Evolution P1-8a.

use gpui_kit::component::v_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::interact::faded;
use crate::ui::theme::{Typeset as _, palette, text};
use crate::ui::web_icon::web_icon;

#[derive(IntoElement)]
pub struct Empty {
    glyph: &'static str,
    words: SharedString,
    title: Option<SharedString>,
    action: Option<AnyElement>,
}

impl Empty {
    /// The web's line icon `glyph` (`web_icon`) over `words`.
    pub fn new(glyph: &'static str, words: impl Into<SharedString>) -> Self {
        Self { glyph, words: words.into(), title: None, action: None }
    }

    /// A short heading above the words, in the text's colour.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// A button under the words ("Add your first client"), when there is one.
    pub fn action(mut self, action: Option<AnyElement>) -> Self {
        self.action = action;
        self
    }
}

impl RenderOnce for Empty {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        v_flex()
            .w_full()
            .items_center()
            .gap(px(8.))
            .py(px(28.))
            .px(px(16.))
            // The web's icon: 28px at 60%.
            .child(web_icon(self.glyph, faded(p.muted, 0.6), 28.))
            .when_some(self.title, |d, t| d.child(div().pt(px(2.)).typeset(text::LABEL).text_color(p.text).text_center().child(t)))
            .child(div().max_w(px(420.)).typeset(text::BODY).text_color(p.muted).text_center().child(self.words))
            .when_some(self.action, |d, a| d.child(div().pt(px(6.)).child(a)))
    }
}
