//! The web's sheet look for form dialogs (the PWA's `Sheet` in
//! `src/ui/kit.tsx` and `.sheet` in styles.css): a 17px title with a rule
//! under it and a Close button, labels above 46px fields, a rule over the
//! footer and 44px buttons, round quick choices (F1–F4, every form since
//! the switch-over).

use gpui_kit::base::DialogClose;
use gpui_kit::component::dialog::Dialog;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Sizable, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;

use crate::i18n::t;
use crate::ui::kit::{Button, ButtonSize, Saved, Segmented};
use crate::ui::probe::Probe as _;
use crate::ui::theme::{Palette, RADIUS_CONTROL, RADIUS_SHEET, Typeset as _, space, text};
use crate::ui::web_icon::web_icon;

/// The web's sheet width on a wide screen.
pub const WIDTH: f32 = 560.0;
/// The web's wide sheet (`.sheet.wide`): Settings panels.
pub const WIDE: f32 = 860.0;
/// A field's height (the web's `.input`).
pub const FIELD_H: f32 = 46.0;
/// The dialog's room at the sides (GPUI Component's 16px, the web's too);
/// the head's and foot's rules run past it to the edges.
const SIDE: f32 = 16.0;

/// The dialog in the sheet look: our head (title, rule, Close) in place of
/// the library's title and X, no room above it or under the footer, the
/// web's corners and width, and no edge (the web's sheet has only its
/// shadow). The web's [`WIDTH`], whatever `width` says (kept for the
/// callers' own record of their old width).
pub fn frame(dialog: Dialog, title: impl Into<SharedString>, _width: f32, p: &Palette) -> Dialog {
    let title = title.into();
    dialog.close_button(false).pt(px(0.)).pb(px(0.)).rounded(px(RADIUS_SHEET)).border_color(p.surface).w(px(WIDTH)).title(head(title, p))
}

/// [`frame`] for a window without the footer bar (Reports, a filter, the
/// release notes, a question with its own buttons): room under its content.
pub fn frame_open(dialog: Dialog, title: impl Into<SharedString>, width: f32, p: &Palette) -> Dialog {
    let dialog = frame(dialog, title, width, p);
    dialog.pb(px(SIDE))
}

/// [`frame`] for a form that keeps its own wide layout (the loan form's
/// terms beside its review): its own `width`.
pub fn frame_wide(dialog: Dialog, title: impl Into<SharedString>, width: f32, p: &Palette) -> Dialog {
    let dialog = frame(dialog, title, width, p);
    dialog.w(px(width))
}

/// The title row across the whole sheet with a rule under it. Close asks
/// the dialog to cancel, like the library's X: a form with typing in it
/// asks before throwing it away.
fn head(title: SharedString, p: &Palette) -> Div {
    let hover = p.hover;
    h_flex()
        .mx(px(-SIDE))
        .pl(px(SIDE))
        .pr(px(8.))
        .pt(px(10.))
        .pb(px(6.))
        .gap(px(8.))
        .border_b_1()
        .border_color(p.rule)
        .child(div().flex_1().min_w_0().typeset(text::SHEET_TITLE).text_color(p.text).child(title))
        .child(
            DialogClose::new().flex_none().child(
                h_flex()
                    .id("sheet-close")
                    .size(px(44.))
                    .justify_center()
                    .rounded(px(RADIUS_CONTROL))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .child(web_icon("close", p.text, 18.))
                    .tooltip(|w, cx| Tooltip::new(t("Close", "Cerrar")).build(w, cx)),
            ),
        )
}

/// The form inside the sheet: 16px under the head's rule, like the web's
/// body (the dialog's own gap gives the first 8).
pub fn body(form: impl IntoElement, _p: &Palette) -> AnyElement {
    div().pt(px(8.)).child(form).into_any_element()
}

/// The dialog's clear edge above and below a sheet (gpui-component keeps
/// its `lg` spacing, 16, around a dialog).
const EDGE: f32 = 16.;
/// The head: 10 above, the 44px Close, 6 under, its rule.
const HEAD_H: f32 = 61.;
/// The footer: 12 above and under its 44px buttons, its rule.
const FOOT_H: f32 = 69.;
/// The dialog surface's 1px edge above and below.
const BORDER: f32 = 2.;
/// A sheet opened over another sits this much lower (the dialog's layer
/// offset), so it has that much less room.
const LAYER: f32 = 16.;
/// What else sits between: the dialog's 8 under the head, the body's 8, the
/// gap over the footer, the edge, and room for one sheet over another.
const BETWEEN: f32 = 8. + 8. + space::L + BORDER + LAYER;
/// Room at the scrolling fields' edges for the fields' focus rings.
const RING: f32 = 4.;
/// The least room the fields keep, however short the window.
const MIN_ROOM: f32 = 120.;

/// The most the fields of a sheet take in a window `viewport_h` tall, so the
/// footer under them stays in view (P1-12a).
pub fn fields_room(viewport_h: f32) -> f32 {
    (viewport_h - EDGE * 2. - HEAD_H - FOOT_H - BETWEEN).max(MIN_ROOM)
}

/// A form's fields over its footer, as the web's `.sheet-body` and
/// `.sheet-foot`: on a window too short for the whole sheet, the fields
/// scroll and Cancel and Save stay in view under them.
/// The window comes last: the fields may still borrow it while they're built.
pub fn pinned(fields: impl IntoElement, footer: Div, window: &Window) -> Div {
    let room = fields_room(f32::from(window.viewport_size().height));
    v_flex()
        .gap(px(space::L))
        .child(v_flex().id("sheet-fields").max_h(px(room + RING * 2.)).m(px(-RING)).p(px(RING)).overflow_y_scroll().child(fields))
        .child(footer)
}

/// A label above its control, muted like the web's.
pub fn field(p: &Palette, label: &str, control: impl IntoElement, hint: Option<String>, error: Option<String>) -> Div {
    super::labeled(p, label, p.muted, control, hint, error)
}

/// A text box or list at the web's 46px with its 16px words.
pub fn tall<C: Sizable + Styled>(control: C, _p: &Palette) -> C {
    control.large().min_h(px(FIELD_H))
}

/// A quick choice, such as a ready amount: round and 34px like the web's
/// chips.
pub fn quick(id: impl Into<ElementId>, label: impl Into<SharedString>, _p: &Palette) -> Button {
    Button::new(id).size(ButtonSize::Pill).label(label)
}

/// A button beside a field, at the field's height.
pub fn beside_field(button: Button, _p: &Palette) -> Button {
    button.size(ButtonSize::Large)
}

/// The date's column beside another field: as wide as its neighbour, like
/// the web's two columns.
pub fn date_column(_p: &Palette) -> Div {
    div().flex_1().min_w(px(super::FIELD_MIN))
}

/// A choice of a few options standing alone in its row: across the whole
/// row at the web's 42px.
pub fn choice(control: Segmented, _p: &Palette) -> Segmented {
    control.tall().fill()
}

/// A choice of a few options beside something else: the web's height,
/// fitted to its labels.
pub fn choice_inline(control: Segmented, _p: &Palette) -> Segmented {
    control.tall()
}

/// Cancel and the primary action under a rule across the whole sheet, at
/// 44px.
pub fn footer(
    p: &Palette,
    primary_label: &str,
    enabled: bool,
    busy: bool,
    on_primary: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    bar(p, div(), primary(primary_label, enabled, busy, on_primary), true)
}

/// [`footer`] for the main forms, whose Save answers in place (U2): once
/// `saved`, the button says so and Cancel rests until the form closes by
/// itself ([`hold_then`]).
pub fn save_footer(
    p: &Palette,
    primary_label: &str,
    enabled: bool,
    saved: Option<Saved>,
    on_primary: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    bar(p, div(), primary(primary_label, enabled, false, on_primary).saved(saved), saved.is_none())
}

/// After a save kept by a main form: let its button show it for
/// [`Saved::pause`], then `then` (closing the form and what follows it).
pub fn hold_then<T: 'static>(window: &mut Window, cx: &mut Context<T>, then: impl FnOnce(&mut T, &mut Window, &mut Context<T>) + 'static) {
    let wait = Saved::pause(cx.reduce_motion());
    cx.spawn_in(window, async move |this, cx| {
        cx.background_executor().timer(wait).await;
        let _ = this.update_in(cx, |form, window, cx| then(form, window, cx));
    })
    .detach();
}

/// [`footer`] with something on its left, such as "Restore".
pub fn footer_with(
    p: &Palette,
    left: impl IntoElement,
    primary_label: &str,
    enabled: bool,
    busy: bool,
    on_primary: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    bar(p, left, primary(primary_label, enabled, busy, on_primary), true)
}

/// Cancel and a red action that removes something, in the sheet's footer.
pub fn danger_footer(
    p: &Palette,
    id: &'static str,
    label: &str,
    enabled: bool,
    on_confirm: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    bar(p, div(), Button::new(id).danger().size(ButtonSize::Large).label(label.to_string()).disabled(!enabled).on_click(on_confirm), true)
}

/// The main button at 44px.
fn primary(label: &str, enabled: bool, busy: bool, on_primary: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Button {
    Button::new("submit").primary().size(ButtonSize::Large).label(label.to_string()).loading(busy).disabled(!enabled).on_click(on_primary)
}

/// The footer's bar across the whole sheet: `left`, then Cancel (resting
/// unless `can_cancel`) and `action` at the right.
fn bar(p: &Palette, left: impl IntoElement, action: Button, can_cancel: bool) -> Div {
    h_flex()
        .probe("sheet-footer")
        .justify_between()
        .items_center()
        .gap(px(8.))
        .mx(px(-SIDE))
        .px(px(SIDE))
        .py(px(12.))
        .border_t_1()
        .border_color(p.rule)
        .child(left)
        .child(
            h_flex()
                .gap(px(8.))
                .child(
                    Button::new("cancel")
                        .size(ButtonSize::Large)
                        .label(t("Cancel", "Cancelar"))
                        .disabled(!can_cancel)
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                )
                .child(action),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn the_footer_stays_inside_the_window() {
        // The sheet (head, fields, footer and the gaps) fits the room the
        // dialog leaves on the minimum window, 1280 × 800 at 125% and 1080p
        // at 150%, even opened over another sheet.
        for h in [560., 608., 688., 1032.] {
            let sheet = BORDER + HEAD_H + 8. + 8. + fields_room(h) + space::L + FOOT_H;
            assert!(sheet <= h - EDGE * 2. - LAYER, "{h}");
        }
        assert_eq!(fields_room(200.), MIN_ROOM);
    }
}
