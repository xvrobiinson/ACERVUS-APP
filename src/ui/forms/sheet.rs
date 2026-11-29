//! The web's sheet look for form dialogs (the native redesign, debug preview
//! only; the PWA's `Sheet` in `src/ui/kit.tsx` and `.sheet` in styles.css):
//! a 17px title with a rule under it and a Close button, labels above 46px
//! fields, a rule over the footer and 44px buttons, round quick choices.
//! F1 tries it on Record payment; other forms keep their look until the
//! owner approves rolling it out. Outside the preview every builder here
//! gives the form's usual look.

use gpui_kit::base::DialogClose;
use gpui_kit::component::dialog::Dialog;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Sizable, WindowExt as _, h_flex};
use gpui_kit::*;

use crate::i18n::t;
use crate::ui::kit::{Button, ButtonSize, Segmented};
use crate::ui::theme::{Palette, RADIUS_CONTROL, RADIUS_SHEET, Typeset as _, text};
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
/// shadow). Outside the preview: the usual title and `width`; in it the
/// web's [`WIDTH`], whatever `width` says.
pub fn frame(dialog: Dialog, title: impl Into<SharedString>, width: f32, p: &Palette) -> Dialog {
    let title = title.into();
    if !p.preview {
        return dialog.title(title).w(px(width));
    }
    dialog.close_button(false).pt(px(0.)).pb(px(0.)).rounded(px(RADIUS_SHEET)).border_color(p.surface).w(px(WIDTH)).title(head(title, p))
}

/// [`frame`] for a window without the footer bar (Reports, a filter, the
/// release notes, a question with its own buttons): room under its content.
pub fn frame_open(dialog: Dialog, title: impl Into<SharedString>, width: f32, p: &Palette) -> Dialog {
    let dialog = frame(dialog, title, width, p);
    if p.preview { dialog.pb(px(SIDE)) } else { dialog }
}

/// [`frame`] for a form that keeps its own wide layout (the loan form's
/// terms beside its review): `width` in the preview too.
pub fn frame_wide(dialog: Dialog, title: impl Into<SharedString>, width: f32, p: &Palette) -> Dialog {
    let dialog = frame(dialog, title, width, p);
    if p.preview { dialog.w(px(width)) } else { dialog }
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
/// body (the dialog's own gap gives the first 8). Outside the preview the
/// form goes in as it is.
pub fn body(form: impl IntoElement, p: &Palette) -> AnyElement {
    if p.preview { div().pt(px(8.)).child(form).into_any_element() } else { form.into_any_element() }
}

/// A label above its control, muted like the web's (the usual field
/// outside the preview).
pub fn field(p: &Palette, label: &str, control: impl IntoElement, hint: Option<String>, error: Option<String>) -> Div {
    super::labeled(p, label, if p.preview { p.muted } else { p.text }, control, hint, error)
}

/// A text box or list at the web's 46px with its 16px words.
pub fn tall<C: Sizable + Styled>(control: C, p: &Palette) -> C {
    if p.preview { control.large().min_h(px(FIELD_H)) } else { control }
}

/// A quick choice, such as a ready amount: round and 34px like the web's
/// chips (a small button outside the preview).
pub fn quick(id: impl Into<ElementId>, label: impl Into<SharedString>, p: &Palette) -> Button {
    Button::new(id).size(if p.preview { ButtonSize::Pill } else { ButtonSize::Small }).label(label)
}

/// A button beside a field, at the field's height (a medium button
/// outside the preview).
pub fn beside_field(button: Button, p: &Palette) -> Button {
    if p.preview { button.size(ButtonSize::Large) } else { button }
}

/// The date's column beside another field: as wide as its neighbour, like
/// the web's two columns (the usual fixed width outside the preview).
pub fn date_column(p: &Palette) -> Div {
    if p.preview { div().flex_1().min_w(px(super::FIELD_MIN)) } else { div().w(px(super::DATE_WIDTH)).flex_none() }
}

/// A choice of a few options standing alone in its row: across the whole
/// row at the web's 42px (the usual fitted control outside the preview).
pub fn choice(control: Segmented, p: &Palette) -> Segmented {
    if p.preview { control.tall().fill() } else { control }
}

/// A choice of a few options beside something else: the web's height,
/// fitted to its labels.
pub fn choice_inline(control: Segmented, p: &Palette) -> Segmented {
    if p.preview { control.tall() } else { control }
}

/// Cancel and the primary action under a rule across the whole sheet, at
/// 44px (the usual footer outside the preview).
pub fn footer(
    p: &Palette,
    primary_label: &str,
    enabled: bool,
    busy: bool,
    on_primary: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    if !p.preview {
        return super::footer(p, primary_label, enabled, busy, on_primary);
    }
    bar(p, div(), primary(primary_label, enabled, busy, on_primary))
}

/// [`footer`] with something on its left, such as "Restore" (the usual
/// `footer_with` outside the preview).
pub fn footer_with(
    p: &Palette,
    left: impl IntoElement,
    primary_label: &str,
    enabled: bool,
    busy: bool,
    on_primary: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    if !p.preview {
        return super::footer_with(p, left, primary_label, enabled, busy, on_primary);
    }
    bar(p, left, primary(primary_label, enabled, busy, on_primary))
}

/// Cancel and a red action that removes something, in the sheet's footer
/// (the usual `danger_footer` outside the preview).
pub fn danger_footer(
    p: &Palette,
    id: &'static str,
    label: &str,
    enabled: bool,
    on_confirm: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    if !p.preview {
        return super::danger_footer(id, label, enabled, on_confirm);
    }
    bar(p, div(), Button::new(id).danger().size(ButtonSize::Large).label(label.to_string()).disabled(!enabled).on_click(on_confirm))
}

/// The main button at 44px.
fn primary(label: &str, enabled: bool, busy: bool, on_primary: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Button {
    Button::new("submit").primary().size(ButtonSize::Large).label(label.to_string()).loading(busy).disabled(!enabled).on_click(on_primary)
}

/// The footer's bar across the whole sheet: `left`, then Cancel and `action`
/// at the right.
fn bar(p: &Palette, left: impl IntoElement, action: Button) -> Div {
    h_flex()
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
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                )
                .child(action),
        )
}
