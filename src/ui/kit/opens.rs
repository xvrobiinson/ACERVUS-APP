//! Opens: a whole card that opens the place it is about (Project 02 P2-6a),
//! with the hand and the arrow the figures already have (2026-11-11). The
//! controls inside it keep their own clicks: the kit's buttons and rows stop
//! theirs from reaching it. Selecting text in it opens nothing.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Callback;
use super::glass_figure::opens_arrow;
use super::interact::{hover_state, scoped};
use crate::ui::theme::{motion, palette};

#[derive(IntoElement)]
pub struct Opens {
    id: ElementId,
    child: AnyElement,
    go: Callback,
}

impl Opens {
    pub fn new(id: impl Into<ElementId>, child: impl IntoElement, go: Callback) -> Self {
        Self { id: id.into(), child: child.into_any_element(), go }
    }
}

impl RenderOnce for Opens {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ink = palette(cx).faint;
        let (hovered, on_hover) = hover_state(&self.id, window, cx);
        let go = self.go;
        div()
            .id(self.id.clone())
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .cursor_pointer()
            .on_hover(on_hover)
            .on_click(move |_, w, cx| {
                if gpui_kit::base::TextSelection::selected_text(w, cx).trim().is_empty() {
                    go(w, cx);
                }
            })
            .child(self.child)
            .with_spring(scoped(&self.id, "arrow"), SpringAnimation::new(motion::CONTROL).to(hovered), move |d, t| {
                d.when(t.0 > 0.01, |d| d.child(opens_arrow(ink, t.0.clamp(0., 1.), 16., 14.)))
            })
    }
}

#[cfg(test)]
mod tests {
    // `use ::gpui` and the built-in `test` for what `#[gpui::test]` expands to.
    use ::gpui;
    use core::prelude::v1::test;
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui_kit::component::v_flex;

    use super::*;
    use crate::ui::kit::{Button, ListRow, Segmented};
    use crate::ui::probe::{Probe as _, drawn};

    /// A card that opens, with a button and a row in it.
    struct Probe {
        opened: Rc<Cell<u32>>,
        pressed: Rc<Cell<u32>>,
    }

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (opened, pressed, picked, chose) = (self.opened.clone(), self.pressed.clone(), self.pressed.clone(), self.pressed.clone());
            let inside = v_flex()
                .p(px(40.))
                .gap(px(40.))
                .probe("probe-body")
                .child(
                    div()
                        .flex()
                        .probe("probe-button")
                        .child(Button::new("probe-press").label("Press").on_click(move |_, _, _| pressed.set(pressed.get() + 1))),
                )
                .child(
                    div()
                        .probe("probe-row")
                        .child(ListRow::new("probe-row-item").title("A row").on_click(move |_, _, _| picked.set(picked.get() + 10))),
                )
                .child(div().flex().probe("probe-pick").child(Segmented::new("probe-seg").cell_width(60.).option(
                    "One",
                    true,
                    move |_, _, _| chose.set(chose.get() + 100),
                )));
            div().size_full().p(px(20.)).child(Opens::new("probe-card", inside, Rc::new(move |_, _| opened.set(opened.get() + 1))))
        }
    }

    /// The card opens from its own surface; a button or a row inside it does
    /// only its own thing.
    #[gpui::test]
    fn controls_inside_keep_their_clicks(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::ui::theme::install(Default::default(), Default::default(), cx);
            cx.set_reduce_motion(true);
        });
        let (opened, pressed) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (_, cx) = cx.add_window_view({
            let (opened, pressed) = (opened.clone(), pressed.clone());
            move |_, _| Probe { opened, pressed }
        });
        cx.run_until_parked();
        let body = drawn(cx, "probe-body").expect("the card is drawn").bounds;
        cx.simulate_click(point(body.origin.x + px(10.), body.origin.y + px(10.)), Modifiers::default());
        assert_eq!((opened.get(), pressed.get()), (1, 0), "the card's own surface opens it");
        let button = drawn(cx, "probe-button").expect("the button is drawn").bounds;
        cx.simulate_click(point(button.origin.x + px(8.), button.center().y), Modifiers::default());
        assert_eq!((opened.get(), pressed.get()), (1, 1), "the button only");
        let row = drawn(cx, "probe-row").expect("the row is drawn").bounds;
        cx.simulate_click(row.center(), Modifiers::default());
        assert_eq!((opened.get(), pressed.get()), (1, 11), "the row only");
        let pick = drawn(cx, "probe-pick").expect("the picker is drawn").bounds;
        cx.simulate_click(point(pick.origin.x + px(30.), pick.center().y), Modifiers::default());
        assert_eq!((opened.get(), pressed.get()), (1, 111), "the picker only");
    }
}
