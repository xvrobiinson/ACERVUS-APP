//! ThemePill: light or dark in one click, a sun | moon pill whose thumb
//! glides to the theme in use (approved 2026-11-05 with the redesign).

use gpui_kit::*;

use super::ClickHandler;
use crate::ui::theme::palette;

#[derive(IntoElement)]
pub struct ThemePill {
    id: ElementId,
    dark: bool,
    tip: SharedString,
    on_toggle: ClickHandler,
}

impl ThemePill {
    /// `dark`: the theme in use. `tip` says what a click does.
    pub fn new(
        id: impl Into<ElementId>,
        dark: bool,
        tip: impl Into<SharedString>,
        on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self { id: id.into(), dark, tip: tip.into(), on_toggle: std::rc::Rc::new(on_toggle) }
    }
}

impl RenderOnce for ThemePill {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let _p = palette(cx);
        let (dark, f, tip) = (self.dark, self.on_toggle, self.tip);
        // The web's Emerald switch.
        super::emerald_switch(self.id, dark, tip, f).into_any_element()
    }
}
