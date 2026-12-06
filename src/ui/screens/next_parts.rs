//! Shared pieces of the native redesign, the web's
//! building blocks: the page heading, the small figure card (`.six-card`),
//! the feed row (`.ov-feed-list li`), the date tile, the round Emerald
//! receipt button and the status pill. Sizes and colors are the web's.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::VzApp;
use crate::i18n::t;
use crate::ui::components::sel;
use crate::ui::kit::Card;
use crate::ui::theme::{Elevation, Palette, Typeset as _, elevation, font, tabular, text};
use crate::ui::web_icon::{web_icon, web_icon_bold};

/// A page's heading (`.topbar.page-head`): the title (22/28, 600) and a muted
/// line under it, actions on the right.
pub(crate) fn page_head(p: &Palette, title: &str, sub: Option<String>, actions: Vec<AnyElement>) -> Div {
    h_flex()
        .items_start()
        .gap(px(12.))
        .child(
            v_flex()
                .flex_1()
                .min_w(px(160.))
                // The title's middle on the tools' middle (36 tall).
                .pt(px(3.))
                .gap(px(2.))
                .child(
                    div()
                        .font_family(font::DISPLAY)
                        .text_size(px(24.))
                        .line_height(px(30.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .child(title.to_string()),
                )
                .children(sub.map(|s| div().text_size(px(13.5)).font_features(tabular()).text_color(p.muted).child(sel(s)))),
        )
        .child(h_flex().flex_none().flex_wrap().justify_end().gap(px(8.)).children(actions))
        // The frame's search, Team and bell sit here.
        .child(div().flex_none().w(px(crate::app::TOOLS_ROOM)))
}

/// A card's head row (16 20 6): the title, then an action on the right.
pub(crate) fn head(p: &Palette, title: impl IntoElement, action: Option<AnyElement>) -> Div {
    h_flex()
        .items_center()
        .gap(px(10.))
        .pt(px(16.))
        .px(px(20.))
        .pb(px(10.))
        .child(div().typeset(text::HEADING).text_color(p.text).child(title))
        .child(div().flex_1())
        .children(action)
}

/// A count chip beside a title.
pub(crate) fn count_chip(p: &Palette, n: usize) -> Div {
    h_flex()
        .flex_none()
        .h(px(22.))
        .min_w(px(22.))
        .px(px(7.))
        .justify_center()
        .rounded_full()
        .bg(p.raised)
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.text)
        .child(n.to_string())
}

/// A web card: 24px corners on the soft shadow, growing to its row's height.
pub(crate) fn card() -> Card {
    Card::new().flex_1()
}

/// The small figure card (`.six-card`): label and icon tile on top, the
/// amount (22, 600; it shrinks to fit, never cut), up to two lines under it.
pub(crate) struct Figure {
    pub icon: &'static str,
    pub label: String,
    pub amount: String,
    pub color: Option<Hsla>,
    pub lines: Vec<(String, Option<Hsla>)>,
    /// The label turns red too (overdue).
    pub alarm: bool,
}

pub(crate) fn figure_card(p: &Palette, f: Figure, width: f32) -> Div {
    // Manrope's tabular figures are 0.62em wide at every weight, and a whole
    // amount with its separators averages under that (measured, P1-2b): the
    // size that fits the card.
    let fit = ((width - 38.) / (f.amount.chars().count().max(1) as f32 * 0.62)).clamp(15., 22.);
    let label_color = if f.alarm { p.negative } else { p.muted };
    v_flex()
        .flex_1()
        .flex_basis(px(0.))
        .min_w_0()
        .gap(px(10.))
        .px(px(18.))
        .py(px(16.))
        .rounded(px(24.))
        .bg(p.surface)
        .border_1()
        .border_color(p.card_edge())
        .shadow(elevation(p, Elevation::Raised))
        .child(
            h_flex()
                .items_start()
                .gap(px(8.))
                .min_h(px(34.))
                .child(div().flex_1().min_w_0().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(label_color).child(f.label))
                .child(
                    h_flex()
                        .flex_none()
                        .size(px(30.))
                        .justify_center()
                        .rounded(px(10.))
                        .bg(if f.alarm { p.negative_tint } else { p.accent_tint })
                        .child(web_icon(f.icon, if f.alarm { p.negative } else { p.accent_text }, 15.)),
                ),
        )
        .child(
            div()
                .whitespace_nowrap()
                .text_size(px(fit))
                .font_weight(FontWeight::SEMIBOLD)
                .font_features(tabular())
                .text_color(f.color.unwrap_or(p.text))
                .child(sel(f.amount)),
        )
        .children(
            f.lines
                .into_iter()
                .map(|(l, c)| div().text_size(px(11.5)).font_features(tabular()).text_color(c.unwrap_or(p.muted)).child(sel(l))),
        )
}

/// A row of figure cards: `per_row` a row, equal heights.
pub(crate) fn figure_rows(p: &Palette, figures: Vec<Figure>, width: f32, per_row: usize) -> Div {
    let per_row = per_row.max(1);
    let card_w = (width - 14. * (per_row as f32 - 1.)) / per_row as f32;
    let mut rows = Vec::new();
    let mut it = figures.into_iter().peekable();
    while it.peek().is_some() {
        let cells: Vec<Div> = it.by_ref().take(per_row).map(|f| figure_card(p, f, card_w)).collect();
        rows.push(h_flex().items_stretch().gap(px(14.)).children(cells));
    }
    v_flex().gap(px(14.)).children(rows)
}

/// A feed row (`.ov-feed-list li`): raised, 16px corners, 12 between its parts.
pub(crate) fn feed_row(p: &Palette, id: impl Into<ElementId>) -> Stateful<Div> {
    h_flex().id(id).gap(px(12.)).px(px(12.)).py(px(10.)).rounded(px(16.)).bg(p.raised)
}

/// "<who> paid +amount" with the amount bold and green.
pub(crate) fn paid_line(p: &Palette, words: String, amount: String) -> Div {
    let (inflow, _) = p.feed_money();
    h_flex()
        .flex_wrap()
        .gap(px(4.))
        .text_size(px(13.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.text)
        .child(words)
        .child(div().font_weight(FontWeight::BOLD).font_features(tabular()).text_color(inflow).child(sel(amount)))
}

/// A muted second line (12px); money in it wraps, never cut.
pub(crate) fn sub_line(p: &Palette, words: String) -> Div {
    div().text_size(px(12.)).font_features(tabular()).text_color(p.muted).child(sel(words))
}

/// The date tile on the client's payments (`.cl-date`): day over month.
pub(crate) fn date_tile(p: &Palette, day: u32, month: &str) -> Div {
    v_flex()
        .flex_none()
        .size(px(40.))
        .items_center()
        .justify_center()
        .rounded(px(12.))
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .child(div().text_size(px(14.)).line_height(px(16.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(day.to_string()))
        .child(div().text_size(px(12.)).line_height(px(14.)).text_color(p.muted).child(month.to_string()))
}

/// A status pill: a dot and a word (`.cl-status`).
pub(crate) fn status_pill(bg: Hsla, ink: Hsla, words: &str) -> Div {
    h_flex()
        .flex_none()
        .h(px(34.))
        .px(px(14.))
        .gap(px(7.))
        .rounded_full()
        .bg(bg)
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink)
        .child(div().size(px(7.)).rounded_full().bg(ink))
        .child(words.to_string())
}

/// A quiet empty line with an icon.
pub(crate) fn empty_line(p: &Palette, glyph: &'static str, words: String) -> AnyElement {
    v_flex()
        .items_center()
        .gap(px(8.))
        .py(px(28.))
        .text_size(px(13.5))
        .text_color(p.muted)
        .child(web_icon(glyph, p.muted, 22.))
        .child(words)
        .into_any_element()
}

/// The dark pill button (`.cl-btn.dark`): white words on the brand (Ocean in Midnight).
pub(crate) fn emerald_button(p: &Palette, id: impl Into<ElementId>, icon: Option<&'static str>, label: &str, small: bool) -> Stateful<Div> {
    let (from, to) = p.pill_button();
    let ink = p.fab().ink;
    h_flex()
        .id(id)
        .flex_none()
        .h(px(if small { 32. } else { 36. }))
        .px(px(14.))
        .gap(px(6.))
        .rounded_full()
        .cursor_pointer()
        .bg(linear_gradient(180., linear_color_stop(from, 0.), linear_color_stop(to, 1.)))
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink)
        .children(icon.map(|i| web_icon(i, ink, 14.)))
        .child(label.to_string())
}

impl VzApp {
    /// The web's Filter button (`.filter-btn`): a 40px pill, the sliders,
    /// and how many filters are on.
    pub(crate) fn filter_pill(&self, p: &Palette, page: crate::ui::forms::filter::FilterPage, cx: &mut Context<Self>) -> AnyElement {
        let on = self.filter_chips_of(page).len();
        let hover = p.hover;
        h_flex()
            .id(("next-filter", page as u64))
            .flex_none()
            .h(px(40.))
            .px(px(14.))
            .gap(px(7.))
            .rounded_full()
            .cursor_pointer()
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .hover(move |s| s.bg(hover))
            .text_size(px(13.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.text)
            .child(web_icon("sliders", p.muted, 15.))
            .child(t("Filter", "Filtrar"))
            .when(on > 0, |d| {
                d.child(
                    h_flex()
                        .h(px(19.))
                        .min_w(px(19.))
                        .px(px(5.))
                        .justify_center()
                        .rounded_full()
                        .bg(p.accent)
                        .text_color(p.on_accent)
                        .text_size(px(11.))
                        .font_features(tabular())
                        .child(on.to_string()),
                )
            })
            .on_click(cx.listener(move |this, _, w, cx| this.open_filter(page, w, cx)))
            .into_any_element()
    }

    /// The round Emerald receipt button (`.rc-btn`): opens the payment's receipt.
    pub(crate) fn receipt_button(&self, p: &Palette, payment_id: i64, cx: &mut Context<Self>) -> AnyElement {
        let (from, to) = p.emerald_button();
        h_flex()
            .id(("next-receipt", payment_id as u64))
            .flex_none()
            .size(px(32.))
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .bg(linear_gradient(180., linear_color_stop(from, 0.), linear_color_stop(to, 1.)))
            .shadow(vec![BoxShadow {
                color: to.opacity(0.7),
                offset: point(px(0.), px(4.)),
                blur_radius: px(10.),
                spread_radius: px(-6.),
                inset: false,
            }])
            .child(web_icon_bold("receipt", p.fab().ink, 15.))
            .tooltip(|w, cx| gpui_kit::component::tooltip::Tooltip::new(t("Receipt", "Recibo")).build(w, cx))
            .on_click(cx.listener(move |this, _, w, cx| {
                cx.stop_propagation();
                this.open_receipt(payment_id, w, cx);
            }))
            .into_any_element()
    }
}

/// A short month name ("Nov").
pub(crate) fn short_month(m0: u32) -> &'static str {
    [
        t("Jan", "ene"),
        t("Feb", "feb"),
        t("Mar", "mar"),
        t("Apr", "abr"),
        t("May", "may"),
        t("Jun", "jun"),
        t("Jul", "jul"),
        t("Aug", "ago"),
        t("Sep", "sep"),
        t("Oct", "oct"),
        t("Nov", "nov"),
        t("Dec", "dic"),
    ][m0 as usize % 12]
}

/// Whether a two-column row fits (the web's 1-column switch near 1,000px).
pub(crate) fn two_columns(width: f32) -> bool {
    width >= 1000.
}

/// An outline button in the web's style (36 tall, pill).
pub(crate) fn soft_button(p: &Palette, id: impl Into<ElementId>, icon: Option<&'static str>, label: &str) -> Stateful<Div> {
    let hover = p.hover;
    h_flex()
        .id(id)
        .flex_none()
        .h(px(36.))
        .px(px(14.))
        .gap(px(6.))
        .rounded_full()
        .cursor_pointer()
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.text)
        .hover(move |s| s.bg(hover))
        .children(icon.map(|i| web_icon(i, p.text, 14.)))
        .child(label.to_string())
}

/// Hides a value with a dash when it is zero (the web's tables).
pub(crate) fn dash(m: &crate::domain::money::MoneyFormat, v: i64) -> String {
    if v == 0 { "—".into() } else { m.format(v) }
}

/// The web's table box (`.tbl-wrap`): 16px corners, a hairline, the card shadow.
pub(crate) fn table_card(p: &Palette) -> Div {
    div().rounded(px(16.)).bg(p.surface).border_1().border_color(p.border).shadow(elevation(p, Elevation::Raised)).overflow_hidden()
}

/// The table's head row (`.tbl th`): raised, 12px muted words.
pub(crate) fn table_head(p: &Palette) -> Div {
    h_flex().gap(px(16.)).px(px(16.)).py(px(9.)).bg(p.raised).border_b_1().border_color(p.border)
}

/// A table row (`.tbl tr.link`): 13.5px, a rule above all but the first, hover.
pub(crate) fn table_line(p: &Palette, id: impl Into<ElementId>, first: bool) -> Stateful<Div> {
    let (rule, hover) = (p.rule, p.hover);
    h_flex()
        .id(id)
        .gap(px(16.))
        .px(px(16.))
        .py(px(11.))
        .when(!first, move |d| d.border_t_1().border_color(rule))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .text_size(px(13.5))
}

/// A fixed-width table cell.
pub(crate) fn cell(width: f32) -> Div {
    div().w(px(width)).flex_none().min_w_0()
}

/// A right-aligned number cell: tabular figures, never wrapped or cut.
pub(crate) fn num(width: f32) -> Div {
    cell(width).flex().justify_end().font_features(tabular()).whitespace_nowrap()
}

/// The web's table face (`.cell-who .avatar`): initials in a quiet 30px ring.
pub(crate) fn face(p: &Palette, name: &str) -> Div {
    let initials: String = name.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect::<String>().to_uppercase();
    h_flex()
        .flex_none()
        .size(px(30.))
        .justify_center()
        .rounded_full()
        .bg(p.raised)
        .border_1()
        .border_color(p.border)
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.muted)
        .child(initials)
}

/// A pill of tabs (`.tabs-pill`): raised, the open tab on the card's surface.
pub(crate) fn tabs_pill(p: &Palette) -> Div {
    h_flex().flex_none().p(px(3.)).gap(px(2.)).rounded_full().bg(p.raised).border_1().border_color(p.border)
}

/// One tab in a `tabs_pill`, with an optional count (`.tab-count`) after its word.
pub(crate) fn tab(p: &Palette, id: impl Into<ElementId>, label: &str, n: Option<usize>, on: bool) -> Stateful<Div> {
    h_flex()
        .id(id)
        .h(px(32.))
        .px(px(14.))
        .gap(px(6.))
        .rounded_full()
        .cursor_pointer()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if on { p.text } else { p.muted })
        .when(on, |d| d.bg(p.surface).shadow(elevation(p, Elevation::Raised)))
        .child(label.to_string())
        .children(n.filter(|n| *n > 0).map(|n| {
            h_flex()
                .h(px(18.))
                .min_w(px(18.))
                .px(px(5.))
                .justify_center()
                .rounded(px(9.))
                .bg(p.warning_tint)
                .text_color(p.warning)
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .font_features(tabular())
                .child(n.to_string())
        }))
}
