//! "Add a card" (Project 02 P2-6c, picks 9A; the web's
//! `overview-gallery.tsx`): while arranging, the cards a person may put on
//! their Overview and doesn't show, in a drawer from the right in the
//! drawers' glass. New cards first, marked New until the library has been
//! opened once (`services::card_library`), then the hidden ones. Each shows
//! a small drawing of the card, what it is and the sizes it takes; Add puts
//! it on the draft, at the end.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::VzApp;
use crate::i18n::t;
use crate::services::card_library;
use crate::services::overview_layout::Block;
use crate::tr;
use crate::ui::kit::Button;
use crate::ui::theme::{Palette, RADIUS_CONTROL, Typeset as _, palette, space, text};

/// The library while it is open: its focus (Escape closes it) and the cards
/// it marks New, as they were when it opened.
pub(crate) struct Library {
    focus: FocusHandle,
    fresh: Vec<Block>,
}

/// What a newer card shows (the web's words); the rest come back as they were.
fn about(b: Block) -> &'static str {
    match b {
        Block::DueToday => t("Who still pays today, and how much", "Quién paga hoy todavía, y cuánto"),
        Block::Overdue => t("How late: 1–30, 31–90 and over 90 days", "Cuánto atraso: 1–30, 31–90 y más de 90 días"),
        Block::NextDays => t("What falls due each day this week", "Lo que vence cada día de esta semana"),
        Block::Collected => t("Payments in, against last month", "Pagos recibidos, frente al mes pasado"),
        Block::Cash => t("Capital and interest you can lend", "Capital e interés que puedes prestar"),
        Block::TopBalances => t("The five largest loans still owed", "Los cinco préstamos con más saldo"),
        Block::Notes => t("A note only you can see, saved as you type", "Una nota que solo tú ves, guardada mientras escribes"),
        _ => t("Back on your Overview, at the end", "De vuelta en tu Resumen, al final"),
    }
}

/// What a card looks like, drawn small: a list's rows, a week's bars, a
/// chart rising, money split in two, one figure, or late bands.
enum Sketch {
    Rows,
    Week,
    Rising,
    Split,
    Figure,
    Bands,
    Tiles,
    Note,
}

fn sketch(b: Block) -> Sketch {
    match b {
        Block::NextDays => Sketch::Week,
        Block::Growth => Sketch::Rising,
        Block::Money | Block::Capital => Sketch::Split,
        Block::Collected | Block::Cash | Block::Clients => Sketch::Figure,
        Block::Overdue => Sketch::Bands,
        Block::Figures | Block::Status => Sketch::Tiles,
        Block::Notes => Sketch::Note,
        _ => Sketch::Rows,
    }
}

const PREVIEW_W: f32 = 88.;
const PREVIEW_H: f32 = 58.;

/// The quiet New mark (the web's `.gal-new`).
pub(crate) fn new_mark(p: &Palette) -> Div {
    div().flex_none().px(px(8.)).rounded_full().bg(p.accent).text_color(p.on_accent).typeset(text::MICRO).child(t("New", "Nuevo"))
}

/// A line of the drawing.
fn bar(w: f32, h: f32, color: Hsla) -> Div {
    div().flex_none().w(px(w)).h(px(h)).rounded(px(h.min(3.))).bg(color)
}

/// The card drawn small, in the page's colours.
fn preview(b: Block, p: &Palette) -> Div {
    let line = p.border;
    let inner =
        match sketch(b) {
            Sketch::Rows => v_flex().gap(px(6.)).children((0..3).map(|i| {
                h_flex()
                    .gap(px(5.))
                    .child(div().flex_none().size(px(6.)).rounded_full().bg(if i == 0 { p.accent } else { line }))
                    .child(bar(34. - i as f32 * 6., 4., line))
                    .child(div().flex_1())
                    .child(bar(14., 4., p.faint))
            })),
            Sketch::Week => h_flex().items_end().gap(px(4.)).h(px(34.)).children(
                [14., 26., 10., 30., 18., 8., 22.].into_iter().enumerate().map(|(i, h)| bar(6., h, if i == 0 { p.accent } else { line })),
            ),
            Sketch::Rising => h_flex().items_end().gap(px(4.)).h(px(34.)).children(
                [8., 12., 15., 20., 25., 32.].into_iter().enumerate().map(|(i, h)| bar(7., h, if i == 5 { p.accent } else { line })),
            ),
            Sketch::Split => v_flex()
                .gap(px(6.))
                .child(h_flex().h(px(8.)).rounded(px(3.)).overflow_hidden().child(bar(42., 8., p.accent)).child(bar(22., 8., line)))
                .child(bar(48., 4., line))
                .child(bar(32., 4., p.faint)),
            Sketch::Figure => v_flex().gap(px(6.)).child(bar(24., 4., p.faint)).child(bar(52., 10., p.accent)).child(bar(36., 4., line)),
            // Lines of writing, the caret at the end of the last.
            Sketch::Note => v_flex()
                .gap(px(6.))
                .child(bar(56., 4., line))
                .child(bar(50., 4., line))
                .child(h_flex().gap(px(2.)).items_center().child(bar(30., 4., line)).child(bar(2., 10., p.accent))),
            Sketch::Bands => v_flex().gap(px(5.)).child(bar(58., 6., p.negative)).child(bar(38., 6., p.warning)).child(bar(20., 6., line)),
            Sketch::Tiles => h_flex().gap(px(4.)).children((0..3).map(|i| {
                v_flex().gap(px(4.)).p(px(4.)).rounded(px(3.)).border_1().border_color(line).child(bar(12., 3., p.faint)).child(bar(
                    14.,
                    6.,
                    if i == 0 { p.accent } else { line },
                ))
            })),
        };
    div()
        .flex_none()
        .w(px(PREVIEW_W))
        .h(px(PREVIEW_H))
        .p(px(space::S))
        .flex()
        .flex_col()
        .justify_center()
        .rounded(px(RADIUS_CONTROL))
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .child(inner)
}

impl VzApp {
    /// The cards the library offers: this person's that the draft doesn't
    /// show, in the layout's order.
    pub(crate) fn library_cards(&self) -> Vec<Block> {
        let allowed = self.overview_blocks();
        let layout = self.shown_layout();
        layout.blocks.iter().copied().filter(|b| allowed.contains(b) && !layout.shows(*b)).collect()
    }

    /// How many of them are New (the bar's Add a card says so).
    pub(crate) fn library_news(&self) -> usize {
        card_library::fresh(&self.library_cards(), &self.seen_here()).len()
    }

    /// Opens the library; what it marks New is seen from now on.
    pub(crate) fn open_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fresh = card_library::fresh(&self.library_cards(), &self.seen_here());
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.library = Some(Library { focus, fresh });
        self.mark_library_seen(window, cx);
        cx.notify();
    }

    /// Closes it and gives the focus back to the app, so its keys work again.
    pub(crate) fn close_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.library.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// The drawer, while it is open: the title and Close, then the New
    /// cards and the hidden ones, each with Add.
    pub(crate) fn render_card_library(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::ui::kit::{DrawerSide, GlassDrawer};
        let lib = self.library.as_ref()?;
        let (focus, fresh) = (lib.focus.clone(), lib.fresh.clone());
        let p = palette(cx);
        let off = self.library_cards();
        let (new, back): (Vec<Block>, Vec<Block>) = off.iter().partition(|b| fresh.contains(b));
        let width = f32::from(window.viewport_size().width).min(470.);
        let hover = p.glass().hair;
        let head = h_flex()
            .justify_between()
            .gap(px(8.))
            .pt(px(18.))
            .pb(px(8.))
            // Clear of the edge that fades into the page.
            .pl(px(96.))
            .pr(px(14.))
            .child(div().typeset(text::SHEET_TITLE).text_color(p.text).child(t("Add a card", "Añadir una tarjeta")))
            .child(
                h_flex()
                    .id("library-close")
                    .flex_none()
                    .size(px(32.))
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .child(crate::ui::web_icon::web_icon("close", p.text, 16.))
                    .tooltip(|w, cx| Tooltip::new(t("Close", "Cerrar")).build(w, cx))
                    .on_click(cx.listener(|this, _, w, cx| this.close_library(w, cx))),
            );
        let group = |title: &'static str, cards: &[Block], cx: &mut Context<Self>| {
            (!cards.is_empty()).then(|| {
                v_flex()
                    .gap(px(4.))
                    .pt(px(14.))
                    .border_t_1()
                    .border_color(p.glass().hair)
                    .child(div().typeset(text::LABEL).text_color(p.muted).child(title))
                    .children(cards.iter().map(|b| self.library_row(&p, *b, fresh.contains(b), cx)))
            })
        };
        let list = v_flex()
            .id("library-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(space::M))
            // Clear of the edge that fades into the page, as the head.
            .pl(px(96.))
            .pr(px(20.))
            .pt(px(4.))
            .pb(px(28.))
            .when(off.is_empty(), |d| {
                d.child(
                    div()
                        .typeset(text::BODY)
                        .text_color(p.muted)
                        .child(t("Every card is on your Overview.", "Todas las tarjetas están en tu Resumen.")),
                )
            })
            .children(group(t("New", "Nuevo"), &new, cx))
            .children(group(t("Hidden from your Overview", "Ocultos en tu Resumen"), &back, cx));
        let app = cx.entity().downgrade();
        let drawer = GlassDrawer::new("card-library", DrawerSide::Right, width, move |w, cx| {
            let _ = app.update(cx, |this, cx| this.close_library(w, cx));
        })
        .focus(focus)
        .child(v_flex().relative().size_full().child(head).child(list));
        Some(drawer.into_any_element())
    }

    /// One card: its drawing, its name (New when it is), what it is and its
    /// sizes, then Add.
    fn library_row(&self, p: &Palette, b: Block, new: bool, cx: &mut Context<Self>) -> AnyElement {
        let label = b.label();
        let sizes: Vec<&str> = b.sizes().iter().map(|s| s.label()).collect();
        let name = h_flex()
            .gap(px(space::S))
            .child(div().typeset(text::BODY_STRONG).text_color(p.text).child(label))
            .when(new, |d| d.child(new_mark(p)));
        h_flex()
            .id(SharedString::from(format!("library-{}", b.key())))
            .gap(px(space::M))
            .py(px(space::S))
            .child(preview(b, p))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(name)
                    .child(div().typeset(text::CAPTION).text_color(p.muted).child(about(b)))
                    .child(div().typeset(text::CAPTION).text_color(p.faint).child(sizes.join(" · "))),
            )
            .child(
                Button::new(SharedString::from(format!("library-add-{}", b.key())))
                    .small()
                    .icon(gpui_kit::assets::IconName::Plus)
                    .label(t("Add", "Añadir"))
                    .tooltip(tr!("Add {label} to your Overview", "Añadir {label} a tu Resumen"))
                    .on_click(cx.listener(move |this, _, w, cx| this.edit_layout(|l| l.add_card(b), w, cx))),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use ::gpui;
    use gpui_kit::TestAppContext;

    use crate::services::Store;
    use crate::services::overview_layout::Block;

    /// The library offers what the draft hides; New shows once, and an added
    /// card goes on the draft, at the end, kept only on Done.
    #[gpui::test]
    fn the_library_adds_to_the_draft(cx: &mut TestAppContext) {
        let (app, cx) = crate::ui::forms::test_app(cx, Store::in_memory());
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                a.start_arranging(cx);
                let off = a.library_cards();
                assert!(Block::NEW.iter().all(|b| off.contains(b)), "{off:?}");
                assert_eq!(a.library_news(), Block::NEW.len());
                a.open_library(window, cx);
                assert_eq!(a.library.as_ref().map(|l| l.fresh.len()), Some(Block::NEW.len()));
                // Seen from now on, though the draft isn't kept; books kept
                // only on this PC keep it here and send nothing.
                assert_eq!(a.library_news(), 0);
                assert!(a.settings().seen_owner.is_empty() && !a.settings().overview_seen.is_empty());
                assert_eq!(a.seen_to_send(), None);
                a.edit_layout(|l| l.add_card(Block::Cash), window, cx);
                assert!(a.shown_layout().shows(Block::Cash));
                assert!(!a.library_cards().contains(&Block::Cash));
                assert!(!a.settings().overview_layout.shows(Block::Cash));
                a.leave_arranging(None, window, cx);
            })
        });
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        app.update(cx, |a, _| {
            assert!(a.library.is_none(), "ending arranging closes it");
            assert!(!a.settings().overview_layout.shows(Block::Cash));
            assert_eq!(a.library_news(), 0, "New stays seen");
        });
    }
}
