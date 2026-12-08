//! NameTip: a name that explains itself (the web's `NameTip`, colour themes
//! S1; Visual Evolution P1-5): a faint dotted line under the name, full
//! strength under the pointer, and the explanation in a tooltip. It
//! replaces the small "i" beside a figure's name.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;

use super::interact::faded;

#[derive(IntoElement)]
pub struct NameTip {
    id: ElementId,
    name: SharedString,
    text: SharedString,
    color: Hsla,
}

impl NameTip {
    /// `name` in `color`, explained by `text`.
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, text: impl Into<SharedString>, color: Hsla) -> Self {
        Self { id: id.into(), name: name.into(), text: text.into(), color }
    }
}

impl RenderOnce for NameTip {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (color, text) = (self.color, self.text);
        div()
            .id(self.id)
            .min_w_0()
            .text_color(color)
            // The web's dotted underline, 45% of the name's colour, 3px below.
            .pb(px(2.))
            .border_b_1()
            .border_dashed()
            .border_color(faded(color, 0.45))
            .hover(move |s| s.border_color(color))
            .cursor_default()
            .child(self.name)
            .tooltip(move |w, cx| Tooltip::new(text.clone()).build(w, cx))
    }
}
