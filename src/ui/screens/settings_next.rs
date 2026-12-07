//! The native Settings page: the web's grouped list (Acervus-PWA-app
//! src/ui/settings-list.tsx, src/settings-list.css; Visual Evolution P1-3a).
//! Four short groups of rows, each with its value on the right and the
//! arrow, Sign out last in red. Wide windows keep the list on the left and
//! show the picked row's page beside it; narrow ones open it in a popup.
//! Windows' own rows sit in the matching groups: WhatsApp's wording inside
//! Receipts and messages, Cloud sync and Google Drive inside Data, Privacy
//! and Keyboard shortcuts with the preferences.

use gpui_kit::assets::IconName;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::next_parts::{card, page_head, tab, tabs_pill};
use super::settings::SettingsPanel;
use crate::app::VzApp;
use crate::i18n::Lang;
use crate::i18n::t;
use crate::services::settings::{ChartRange, ColorTheme, PRIVACY_MINUTES, ThemePref};
use crate::ui::components::{icon, sel};
use crate::ui::kit::Button;
use crate::ui::screens::role_label;
use crate::ui::theme::{Elevation, Palette, elevation, tabular};

/// Every row that opens a page, in the list's order. Who sees which is
/// decided in `render_settings`.
pub(crate) const PANELS: [SettingsPanel; 12] = [
    SettingsPanel::Account,
    SettingsPanel::Business,
    SettingsPanel::Receipts,
    SettingsPanel::Team,
    SettingsPanel::Lending,
    SettingsPanel::Appearance,
    SettingsPanel::Language,
    SettingsPanel::Formats,
    SettingsPanel::Privacy,
    SettingsPanel::Keyboard,
    SettingsPanel::Data,
    SettingsPanel::About,
];

/// A row of the list: a page, or Help, which opens How Acervus works (with
/// Replay the tour in it).
#[derive(Clone, Copy, PartialEq)]
enum Row {
    Page(SettingsPanel),
    Help,
}

/// The four groups (the web's `settings-rows.ts`), Windows' rows placed in
/// the one they belong to. Empty groups are left out.
fn groups(panels: &[SettingsPanel]) -> Vec<(&'static str, Vec<Row>)> {
    use SettingsPanel as S;
    let pages = |list: &[S]| list.iter().filter(|x| panels.contains(x)).map(|&x| Row::Page(x)).collect::<Vec<_>>();
    let mut help = vec![Row::Help];
    help.extend(pages(&[S::Data, S::About]));
    vec![
        (t("Account", "Cuenta"), pages(&[S::Account])),
        (t("Business", "Negocio"), pages(&[S::Business, S::Receipts, S::Team, S::Lending])),
        (t("Preferences", "Preferencias"), pages(&[S::Appearance, S::Language, S::Formats, S::Privacy, S::Keyboard])),
        (t("Help and data", "Ayuda y datos"), help),
    ]
    .into_iter()
    .filter(|(_, rows)| !rows.is_empty())
    .collect()
}

/// A card's row (`.pg-setrow`): the title and a line under it, the control
/// on the right; a rule above all but the first.
/// The control goes under the words when the panel leaves them less than
/// [`ROW_WORDS`] beside it (P1-12a: at 1024 wide the colour theme's words
/// were squeezed to six lines).
fn set_row(p: &Palette, first: bool, title: &str, hint: Option<&str>, control: impl IntoElement) -> Div {
    h_flex()
        .flex_wrap()
        .justify_between()
        .gap_x(px(16.))
        .gap_y(px(10.))
        .px(px(20.))
        .py(px(14.))
        .when(!first, |d| d.border_t_1().border_color(p.rule))
        .child(
            v_flex()
                .flex_1()
                .min_w(px(ROW_WORDS))
                .gap(px(2.))
                .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(title.to_string()))
                .children(hint.map(|h| div().text_size(px(12.5)).text_color(p.muted).child(h.to_string()))),
        )
        .child(div().flex_none().child(control))
}

/// The least room a settings row's words keep beside its control.
const ROW_WORDS: f32 = 200.;

/// One colour theme to pick (`.pal-opt`): its preview and its name; the
/// chosen one has the accent's edge.
fn theme_option(p: &Palette, theme: ColorTheme, on: bool) -> Stateful<Div> {
    let (rail, page, dot) = Palette::theme_chip(theme);
    let mut edge = p.shadow_ink;
    edge.a = 0.08;
    let chip = h_flex()
        .flex_none()
        .w(px(34.))
        .h(px(26.))
        .rounded(px(7.))
        .overflow_hidden()
        .border_1()
        .border_color(edge)
        .child(div().w(px(9.)).h_full().bg(rail))
        .child(h_flex().flex_1().h_full().justify_center().bg(page).child(div().size(px(8.)).rounded_full().bg(dot)));
    h_flex()
        .id(SharedString::from(format!("set-palette-{}", theme.key())))
        .h(px(40.))
        .pl(px(6.))
        .pr(px(12.))
        .gap(px(8.))
        .rounded(px(12.))
        .border_1()
        .border_color(if on { p.accent } else { p.border })
        .when(on, |d| d.shadow(vec![BoxShadow::new(px(0.), px(0.), p.accent).spread_radius(px(1.))]))
        .bg(p.surface)
        .cursor_pointer()
        .hover(|s| s.bg(p.hover))
        .text_size(px(13.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.text)
        .child(chip)
        .child(theme.name())
}

/// A card's title row with a rule under it (`.card-head`).
fn card_title(p: &Palette, title: &str) -> Div {
    div()
        .px(px(20.))
        .pt(px(18.))
        .pb(px(12.))
        .border_b_1()
        .border_color(p.rule)
        .text_size(px(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.text)
        .child(title.to_string())
}

/// The small uppercase label over a group of rows (`.st-label`).
fn group_label(p: &Palette, words: &str, first: bool) -> Div {
    div()
        .mt(px(if first { 4. } else { 22. }))
        .mb(px(8.))
        .mx(px(6.))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.muted)
        .child(words.to_uppercase())
}

/// A color mode's name, as the web says it.
fn mode_name(v: ThemePref) -> &'static str {
    match v {
        ThemePref::Light => t("Light", "Claro"),
        ThemePref::Dark => t("Dark", "Oscuro"),
        ThemePref::System => t("System", "Sistema"),
    }
}

/// A group's card (`.st-group`): the rows on the surface, a rule between
/// them from the name's edge.
fn group_card(p: &Palette, rows: Vec<Stateful<Div>>) -> Div {
    let rule = p.rule;
    v_flex().bg(p.surface).rounded(px(20.)).shadow(elevation(p, Elevation::Raised)).overflow_hidden().children(
        rows.into_iter()
            .enumerate()
            .map(move |(i, r)| r.when(i > 0, |d| d.child(div().absolute().top_0().left(px(62.)).right_0().h(px(1.)).bg(rule)))),
    )
}

/// One row (`.st-row`): the icon tile, the name, the value on the right and
/// the arrow. The open page's row takes the selected colors; Sign out is red.
fn st_row(p: &Palette, id: SharedString, glyph: IconName, name: &str, value: Option<String>, on: bool, danger: bool) -> Stateful<Div> {
    let hover = p.hover;
    let sel = p.settings_selected();
    let (tile_bg, tile_ink, name_ink) = if danger {
        (p.negative_tint, p.negative, p.negative)
    } else if on {
        (sel.tile, sel.tile_ink, sel.name)
    } else {
        (p.accent_tint, p.accent_text, p.text)
    };
    h_flex()
        .id(id)
        .relative()
        .min_h(px(56.))
        .px(px(14.))
        .py(px(8.))
        .gap(px(12.))
        .cursor_pointer()
        .when(on, |d| d.bg(sel.bg))
        .when(!on, |d| d.hover(move |s| s.bg(hover)))
        .child(h_flex().flex_none().size(px(36.)).rounded(px(11.)).justify_center().bg(tile_bg).child(icon(glyph, tile_ink, 18.)))
        .child(div().flex_none().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).text_color(name_ink).child(name.to_string()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_right()
                .text_size(px(14.))
                .font_features(tabular())
                .text_color(p.faint)
                .children(value),
        )
        .when(!danger, |d| d.child(icon(IconName::ChevronRight, p.faint, 16.)))
}

impl VzApp {
    /// The page: the title, then the list; on wide windows the open row's
    /// `pane` beside it (`.st-split`: the list 320 to 384px, 28px apart).
    pub(crate) fn settings_page_next(
        &mut self,
        p: &Palette,
        panels: &[SettingsPanel],
        selected: Option<SettingsPanel>,
        pane: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let header = page_head(p, t("Settings", "Configuración"), None, Vec::new());
        let list = self.settings_list(p, panels, selected, cx);
        let body = match pane {
            Some(pane) => h_flex()
                .w_full()
                .items_start()
                .gap(px(28.))
                .child(div().flex_none().w(px(352.)).child(list))
                .child(div().flex_1().min_w_0().child(pane))
                .into_any_element(),
            None => list.into_any_element(),
        };
        v_flex().w_full().gap(px(14.)).child(header).child(body).into_any_element()
    }

    /// The grouped list (`SettingsList`), Sign out last while signed in.
    fn settings_list(&self, p: &Palette, panels: &[SettingsPanel], selected: Option<SettingsPanel>, cx: &mut Context<Self>) -> Div {
        let mut list = v_flex().min_w_0();
        for (i, (label, rows)) in groups(panels).into_iter().enumerate() {
            let rows = rows.into_iter().map(|r| self.list_row(p, r, selected, cx)).collect();
            list = list.child(group_label(p, label, i == 0)).child(group_card(p, rows));
        }
        if self.cloud.is_some() {
            let out = st_row(p, "settings-sign-out".into(), IconName::LogOut, t("Sign out", "Cerrar sesión"), None, false, true)
                .on_click(cx.listener(|this, _, w, cx| this.sign_out(w, cx)));
            list = list.child(div().mt(px(18.)).child(group_card(p, vec![out])));
        }
        list
    }

    fn list_row(&self, p: &Palette, row: Row, selected: Option<SettingsPanel>, cx: &mut Context<Self>) -> Stateful<Div> {
        match row {
            Row::Page(which) => st_row(
                p,
                SharedString::from(format!("settings-cat-{which:?}")),
                which.icon(),
                which.title(),
                self.row_value(which),
                selected == Some(which),
                false,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings_panel = Some(which);
                this.settings_page = None;
                cx.notify();
            })),
            Row::Help => st_row(p, "set-help".into(), IconName::Info, t("How Acervus works", "Cómo funciona Acervus"), None, false, false)
                .on_click(cx.listener(|this, _, w, cx| this.open_help(w, cx))),
        }
    }

    /// What a row shows on its right (the web's `values`), when there is
    /// something short to say.
    fn row_value(&self, which: SettingsPanel) -> Option<String> {
        let s = self.settings();
        let mode = mode_name(s.theme);
        match which {
            SettingsPanel::Account => {
                let (name, email) = self.who();
                Some(if name.is_empty() { email } else { name }).filter(|v| !v.is_empty())
            }
            SettingsPanel::Business => Some(self.business_name()).filter(|v| !v.is_empty()),
            // Only for those who may change it (the web's `business` access).
            SettingsPanel::Receipts if self.can(crate::sync::wire::Need::Settings) => Some(
                if s.receipt_after_payment { t("After each payment", "Tras cada pago") } else { t("When you ask", "Cuando lo pidas") }
                    .to_string(),
            ),
            SettingsPanel::Lending => Some(s.default_rate.percent_label()),
            SettingsPanel::Appearance => Some(format!("{} · {mode}", s.color_theme.name())),
            SettingsPanel::Language => Some(s.language.label().to_string()),
            SettingsPanel::Formats => Some(format!("{} · {}", s.currency_code, s.number_style.label())),
            SettingsPanel::About => Some(env!("CARGO_PKG_VERSION").to_string()),
            _ => None,
        }
    }

    /// The open row's page beside the list (`SettingsPane`): its name and
    /// line on top (Back on a page inside it), then its settings on a card.
    /// Appearance and Language are their own cards already.
    pub(crate) fn settings_pane(
        &self,
        p: &Palette,
        which: SettingsPanel,
        page: Option<SharedString>,
        body: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hover = p.hover;
        let back = page.is_some().then(|| {
            h_flex()
                .id("settings-pane-back")
                .flex_none()
                .size(px(40.))
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .child(crate::ui::web_icon::web_icon("back", p.text, 18.))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings_back(cx);
                }))
        });
        let line = page.is_none().then(|| which.summary());
        let title: SharedString = page.unwrap_or_else(|| which.title().into());
        let head = h_flex().items_start().gap(px(10.)).mt(px(2.)).mb(px(4.)).children(back).child(
            v_flex()
                .min_w_0()
                .child(div().text_size(px(24.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(title))
                .children(line.map(|l| div().mt(px(2.)).text_size(px(14.5)).text_color(p.muted).child(l))),
        );
        let own_card = matches!(which, SettingsPanel::Appearance | SettingsPanel::Language);
        let body = if own_card { body } else { card().p(px(20.)).child(body).into_any_element() };
        v_flex().min_w_0().gap(px(12.)).child(head).child(body).into_any_element()
    }

    /// Appearance (the web's `AppearanceCard`, P1-3b): Color mode, Color
    /// theme, the Welcome card (P1-5), the Privacy screen and Default look;
    /// then Windows' two chart options under Charts.
    pub(crate) fn appearance_card(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let s = self.settings();
        let (theme, range, line, colors, minutes) = (s.theme, s.chart_range, s.show_interest_line, s.color_theme, s.privacy_minutes);
        let colored = s.welcome_colored;
        let welcome = tabs_pill(p).children([(false, t("Light (default)", "Clara (por defecto)")), (true, t("Colored", "De color"))].map(
            |(v, label)| {
                tab(p, if v { "set-welcome-colored" } else { "set-welcome-light" }, label, None, colored == v)
                    .on_click(cx.listener(move |this, _, w, cx| this.update_settings(|s| s.welcome_colored = v, w, cx)))
            },
        ));
        let pick = |id: &'static str, v: ThemePref, cx: &mut Context<Self>| {
            tab(p, id, mode_name(v), None, theme == v)
                .on_click(cx.listener(move |this, _, w, cx| this.update_settings(|s| s.theme = v, w, cx)))
        };
        let modes = tabs_pill(p)
            .child(pick("set-theme-light", ThemePref::Light, cx))
            .child(pick("set-theme-dark", ThemePref::Dark, cx))
            .child(pick("set-theme-auto", ThemePref::System, cx));
        let palettes = h_flex().flex_wrap().justify_end().gap(px(8.)).children(
            ColorTheme::ALL
                .map(|c| theme_option(p, c, c == colors).on_click(cx.listener(move |this, _, w, cx| this.set_color_theme(c, w, cx)))),
        );
        let privacy = tabs_pill(p).children(PRIVACY_MINUTES.iter().map(|&m| {
            let label = if m == 0 { t("Off", "No").to_string() } else { format!("{m} min") };
            tab(p, SharedString::from(format!("privacy-minutes-{m}")), &label, None, minutes == m)
                .on_click(cx.listener(move |this, _, w, cx| this.update_settings(|s| s.privacy_minutes = m, w, cx)))
        }));
        let reset = Button::new("set-look-reset")
            .small()
            .label(t("Reset", "Restablecer"))
            .disabled(colors == ColorTheme::Midnight && theme == ThemePref::System && !colored)
            .on_click(cx.listener(|this, _, w, cx| {
                this.set_color_theme(ColorTheme::Midnight, w, cx);
                this.update_settings(
                    |s| {
                        s.theme = ThemePref::System;
                        s.welcome_colored = false;
                    },
                    w,
                    cx,
                );
            }));
        let ranges = tabs_pill(p).children(ChartRange::ALL.iter().map(|&r| {
            tab(p, SharedString::from(format!("set-range-{}", r.label())), r.label(), None, range == r)
                .on_click(cx.listener(move |this, _, w, cx| this.update_settings(|s| s.chart_range = r, w, cx)))
        }));
        let capital = Switch::new("set-capital-line").checked(line).on_click(cx.listener(|this, checked: &bool, w, cx| {
            let v = *checked;
            this.update_settings(|s| s.show_interest_line = v, w, cx)
        }));
        v_flex()
            .gap(px(14.))
            .child(
                card()
                    .child(card_title(p, t("Appearance", "Apariencia")))
                    .child(set_row(
                        p,
                        true,
                        t("Color mode", "Modo de color"),
                        Some(t(
                            "Light, dark, or the same as your phone or computer",
                            "Claro, oscuro o igual que tu teléfono o computadora",
                        )),
                        modes,
                    ))
                    .child(set_row(
                        p,
                        false,
                        t("Color theme", "Tema de color"),
                        Some(t(
                            "Midnight is Acervus's own; Emerald and Graphite are yours to pick",
                            "Midnight es el de Acervus; Emerald y Graphite son para elegir",
                        )),
                        palettes,
                    ))
                    .child(set_row(
                        p,
                        false,
                        t("Welcome card", "Tarjeta de bienvenida"),
                        Some(t(
                            "The Overview's top card: light, or colored in your theme's deep color",
                            "La tarjeta de arriba del Resumen: clara, o del color profundo de tu tema",
                        )),
                        welcome,
                    ))
                    .child(set_row(
                        p,
                        false,
                        t("Privacy screen", "Pantalla de privacidad"),
                        Some(t(
                            "Hides the app after this long without use, and when the window is minimized. Nothing is signed out.",
                            "Oculta la app tras este tiempo sin uso y al minimizar la ventana. No se cierra la sesión.",
                        )),
                        privacy,
                    ))
                    .child(set_row(
                        p,
                        false,
                        t("Default look", "Aspecto por defecto"),
                        Some(t(
                            "Midnight, following Windows, with a light welcome card",
                            "Midnight, siguiendo a Windows, con tarjeta de bienvenida clara",
                        )),
                        reset,
                    )),
            )
            .child(
                card()
                    .child(card_title(p, t("Charts", "Gráficos")))
                    .child(set_row(p, true, t("Default chart range", "Rango del gráfico"), None, ranges))
                    .child(set_row(
                        p,
                        false,
                        t("Show capital invested line", "Mostrar línea de capital invertido"),
                        Some(t("A dashed reference line on portfolio charts", "Una línea punteada de referencia en los gráficos")),
                        capital,
                    )),
            )
            .into_any_element()
    }

    /// Language (the web's `LanguageCard`): one tap changes this PC's
    /// language; the chosen one has a tick.
    pub(crate) fn language_card(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let now = self.settings().language;
        let hover = p.hover;
        let rule = p.rule;
        card()
            .children([Lang::En, Lang::Es, Lang::Pap, Lang::Nl].into_iter().enumerate().map(|(i, lang)| {
                h_flex()
                    .id(SharedString::from(format!("set-lang-{}", lang.key())))
                    .justify_between()
                    .min_h(px(52.))
                    .px(px(20.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .when(i > 0, |d| d.border_t_1().border_color(rule))
                    .child(div().text_size(px(15.)).text_color(p.text).child(lang.label()))
                    .when(lang == now, |d| d.child(icon(IconName::Check, p.accent_text, 18.)))
                    .on_click(cx.listener(move |this, _, w, cx| this.update_settings(|s| s.language = lang, w, cx)))
            }))
            .into_any_element()
    }

    /// The Profile page: the name, email and role with the photo, Edit
    /// profile and Sign out, then Delete my account.
    pub(crate) fn account_panel_next(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let (name, email) = self.who();
        let shown = if name.is_empty() { email.clone() } else { name.clone() };
        let initials = crate::app::initials_of(&name, if email.is_empty() { "?" } else { &email });
        let face = match self.own_photo() {
            Some(photo) => img(photo).size(px(48.)).rounded_full().into_any_element(),
            None => h_flex()
                .size(px(48.))
                .flex_none()
                .justify_center()
                .rounded_full()
                .bg(p.raised)
                .border_1()
                .border_color(p.border)
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted)
                .child(initials)
                .into_any_element(),
        };
        let mut line = Vec::new();
        if !name.is_empty() {
            line.push(email.clone());
        }
        if let Some(r) = self.role() {
            line.push(role_label(r).to_string());
        }
        v_flex()
            .gap(px(16.))
            .child(
                h_flex().gap(px(14.)).child(face).child(
                    v_flex()
                        .min_w_0()
                        .gap(px(2.))
                        .child(div().truncate().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(sel(shown)))
                        .when(!line.is_empty(), |d| {
                            d.child(
                                div()
                                    .truncate()
                                    .text_size(px(13.))
                                    .font_features(tabular())
                                    .text_color(p.muted)
                                    .child(sel(line.join(" · "))),
                            )
                        }),
                ),
            )
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        Button::new("set-edit-profile")
                            .icon(IconName::Pencil)
                            .label(t("Edit profile", "Editar perfil"))
                            .on_click(cx.listener(|this, _, w, cx| this.open_profile(w, cx))),
                    )
                    .child(
                        Button::new("set-acct-sign-out")
                            .icon(IconName::LogOut)
                            .label(t("Sign out", "Cerrar sesión"))
                            .on_click(cx.listener(|this, _, w, cx| this.sign_out(w, cx))),
                    ),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_between()
                    .gap(px(12.))
                    .pt(px(14.))
                    .border_t_1()
                    .border_color(p.rule)
                    .child(div().flex_1().min_w(px(200.)).text_size(px(12.5)).text_color(p.muted).child(t(
                        "Deleted after 30 days, with an email before. You can cancel until then.",
                        "Se borra después de 30 días, con un correo antes. Puedes cancelar hasta entonces.",
                    )))
                    .child(
                        Button::new("set-delete-account")
                            .danger_ghost()
                            .icon(IconName::Trash)
                            .label(t("Delete my account", "Borrar mi cuenta"))
                            .on_click(cx.listener(|this, _, w, cx| this.open_delete_account(w, cx))),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    fn names(panels: &[SettingsPanel]) -> Vec<(&'static str, usize)> {
        groups(panels).into_iter().map(|(label, rows)| (label, rows.len())).collect()
    }

    #[test]
    fn the_rows_fall_in_the_webs_four_groups() {
        let all = groups(&PANELS);
        let labels: Vec<_> = all.iter().map(|(l, _)| *l).collect();
        assert_eq!(labels, ["Account", "Business", "Preferences", "Help and data"]);
        // Every page shows once; Help and the tour lead elsewhere.
        let pages: Vec<_> =
            all.iter().flat_map(|(_, r)| r.iter()).filter_map(|r| if let Row::Page(x) = r { Some(*x) } else { None }).collect();
        assert_eq!(pages.len(), PANELS.len());
        assert!(PANELS.iter().all(|x| pages.contains(x)));
    }

    #[test]
    fn rows_someone_may_not_see_leave_their_group_or_it_goes() {
        let no_business: Vec<_> = PANELS
            .into_iter()
            .filter(|x| !matches!(x, SettingsPanel::Business | SettingsPanel::Receipts | SettingsPanel::Team | SettingsPanel::Lending))
            .collect();
        assert_eq!(names(&no_business), [("Account", 1), ("Preferences", 5), ("Help and data", 3)]);
        let collector: Vec<_> = PANELS.into_iter().filter(|x| !matches!(x, SettingsPanel::Lending | SettingsPanel::Team)).collect();
        assert_eq!(names(&collector)[1], ("Business", 2));
    }
}
