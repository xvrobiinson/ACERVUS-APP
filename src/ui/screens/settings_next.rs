//! The native Settings page: the web's Settings
//! (Acervus-PWA-app src/screens/settings.tsx, ui/appearance.tsx,
//! settings-page.css). Settings with Sign out by the title; the Appearance
//! card (Dark mode, Theme with Auto, and Windows' two chart options); the
//! Cloud sync card (Windows', S-2); the rows, in the web's order with
//! Account, then Privacy and Keyboard shortcuts (S-3); then Help. Each row
//! still opens today's panel.

use gpui_kit::assets::IconName;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::next_parts::{card, page_head, tab, tabs_pill};
use super::settings::SettingsPanel;
use crate::app::{Route, VzApp};
use crate::i18n::t;
use crate::services::settings::{ChartRange, ColorTheme, ThemePref};
use crate::ui::components::{icon, sel};
use crate::ui::kit::{Button, ListRow, ThemePill};
use crate::ui::screens::role_label;
use crate::ui::theme::{Palette, Width, tabular};

/// The rows in the web's order, then Windows' own two (S-3, owner
/// 2026-11-27). Appearance is the card on top instead of a row.
pub(crate) const PANELS: [SettingsPanel; 11] = [
    SettingsPanel::Business,
    SettingsPanel::Receipts,
    SettingsPanel::WhatsApp,
    SettingsPanel::Team,
    SettingsPanel::Formats,
    SettingsPanel::Lending,
    SettingsPanel::Account,
    SettingsPanel::Data,
    SettingsPanel::About,
    SettingsPanel::Privacy,
    SettingsPanel::Keyboard,
];

/// A card's row (`.pg-setrow`): the title and a line under it, the control
/// on the right; a rule above all but the first.
fn set_row(p: &Palette, first: bool, title: &str, hint: Option<&str>, control: impl IntoElement) -> Div {
    h_flex()
        .justify_between()
        .gap(px(16.))
        .px(px(20.))
        .py(px(14.))
        .when(!first, |d| d.border_t_1().border_color(p.rule))
        .child(
            v_flex()
                .min_w_0()
                .gap(px(2.))
                .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(title.to_string()))
                .children(hint.map(|h| div().text_size(px(12.5)).text_color(p.muted).child(h.to_string()))),
        )
        .child(div().flex_none().child(control))
}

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

/// The small uppercase label over a group of rows (`.settings-label`).
fn group_label(p: &Palette, words: &str) -> Div {
    div().pt(px(10.)).text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(words.to_uppercase())
}

impl VzApp {
    /// The page itself; `sync` is the Cloud sync card's body.
    pub(crate) fn settings_page_next(
        &mut self,
        p: &Palette,
        panels: &[SettingsPanel],
        sync: AnyElement,
        w: Width,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hover = p.hover;
        let sign_out = h_flex()
            .id("set-sign-out")
            .flex_none()
            .h(px(40.))
            .px(px(16.))
            .gap(px(8.))
            .rounded(px(10.))
            .cursor_pointer()
            .bg(p.surface)
            .border_1()
            .border_color(p.text)
            .hover(move |s| s.bg(hover))
            .text_size(px(14.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.text)
            .child(icon(IconName::LogOut, p.text, 16.))
            .child(t("Sign out", "Cerrar sesión"))
            .on_click(cx.listener(|this, _, w, cx| this.sign_out(w, cx)))
            .into_any_element();
        let header = page_head(p, t("Settings", "Configuración"), None, if self.cloud.is_some() { vec![sign_out] } else { Vec::new() });

        v_flex()
            .w_full()
            .gap(px(14.))
            .child(header)
            .child(self.appearance_card(p, cx))
            .child(
                card().child(card_title(p, t("Cloud sync", "Sincronización en la nube"))).child(
                    v_flex()
                        .gap(px(12.))
                        .px(px(20.))
                        .pt(px(12.))
                        .pb(px(20.))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(p.muted)
                                .child(t("Your business on this PC and the phone app", "Tu negocio en esta PC y en la app del teléfono")),
                        )
                        .child(sync),
                ),
            )
            .child(group_label(p, t("Preferences and configuration", "Preferencias y configuración")))
            .child(self.category_rows(p, panels, w, cx))
            .child(group_label(p, t("Help", "Ayuda")))
            .child(self.help_rows(p, w, cx))
            .into_any_element()
    }

    /// The Appearance card (`AppearanceCard`): Dark mode, Theme (Auto
    /// follows Windows), then Windows' chart range and capital line (S-1).
    fn appearance_card(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let s = self.settings();
        let (theme, range, line, colors) = (s.theme, s.chart_range, s.show_interest_line, s.color_theme);
        let dark = p.dark;
        let switch = ThemePill::new(
            "set-dark",
            dark,
            if dark { t("Switch to light", "Cambiar a claro") } else { t("Switch to dark", "Cambiar a oscuro") },
            cx.listener(move |this, _, w, cx| {
                this.update_settings(|s| s.theme = if dark { ThemePref::Light } else { ThemePref::Dark }, w, cx)
            }),
        );
        let pick = |id: &'static str, v: ThemePref, label: &str, cx: &mut Context<Self>| {
            tab(p, id, label, None, theme == v).on_click(cx.listener(move |this, _, w, cx| this.update_settings(|s| s.theme = v, w, cx)))
        };
        let themes = tabs_pill(p)
            .child(pick("set-theme-auto", ThemePref::System, t("Auto", "Auto"), cx))
            .child(pick("set-theme-light", ThemePref::Light, t("Light", "Claro"), cx))
            .child(pick("set-theme-dark", ThemePref::Dark, t("Dark", "Oscuro"), cx));
        let palettes = h_flex().gap(px(8.)).children(
            ColorTheme::ALL
                .map(|c| theme_option(p, c, c == colors).on_click(cx.listener(move |this, _, w, cx| this.set_color_theme(c, w, cx)))),
        );
        let reset = Button::new("set-look-reset")
            .small()
            .label(t("Reset", "Restablecer"))
            .disabled(colors == ColorTheme::Midnight && theme == ThemePref::System)
            .on_click(cx.listener(|this, _, w, cx| {
                this.set_color_theme(ColorTheme::Midnight, w, cx);
                this.update_settings(|s| s.theme = ThemePref::System, w, cx);
            }));
        let ranges = tabs_pill(p).children(ChartRange::ALL.iter().map(|&r| {
            tab(p, SharedString::from(format!("set-range-{}", r.label())), r.label(), None, range == r)
                .on_click(cx.listener(move |this, _, w, cx| this.update_settings(|s| s.chart_range = r, w, cx)))
        }));
        let capital = Switch::new("set-capital-line").checked(line).on_click(cx.listener(|this, checked: &bool, w, cx| {
            let v = *checked;
            this.update_settings(|s| s.show_interest_line = v, w, cx)
        }));
        card()
            .child(card_title(p, t("Appearance", "Apariencia")))
            .child(set_row(
                p,
                true,
                t("Dark mode", "Modo oscuro"),
                Some(t("Changes the look on this PC only", "Cambia el aspecto solo en esta PC")),
                switch,
            ))
            .child(set_row(p, false, t("Color mode", "Modo de color"), Some(t("Auto follows Windows", "Auto sigue a Windows")), themes))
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
            .child(set_row(p, false, t("Default chart range", "Rango del gráfico"), None, ranges))
            .child(set_row(
                p,
                false,
                t("Show capital invested line", "Mostrar línea de capital invertido"),
                Some(t("A dashed reference line on portfolio charts", "Una línea punteada de referencia en los gráficos")),
                capital,
            ))
            .child(set_row(
                p,
                false,
                t("Default look", "Aspecto por defecto"),
                Some(t("Midnight, following Windows", "Midnight, siguiendo a Windows")),
                reset,
            ))
            .into_any_element()
    }

    /// Help (the web's two rows): how the app works, and the tour again.
    fn help_rows(&self, p: &Palette, w: Width, cx: &mut Context<Self>) -> Div {
        let tile = |glyph: IconName| {
            h_flex().flex_none().size(px(36.)).rounded(px(10.)).justify_center().bg(p.neutral_tint).child(icon(glyph, p.muted, 17.))
        };
        let help = ListRow::new("set-help")
            .boxed(true)
            .leading(tile(IconName::Info))
            .title(t("How Acervus works", "Cómo funciona Acervus"))
            .subtitle(t("Loan types, the cards, late fees, receipts", "Tipos de préstamo, las tarjetas, mora, recibos"))
            .trailing(icon(IconName::ChevronRight, p.muted, 16.))
            .on_click(cx.listener(|this, _, w, cx| this.open_help(w, cx)));
        let tour = ListRow::new("set-tour")
            .boxed(true)
            .leading(tile(IconName::ChevronRight))
            .title(t("Replay the tour", "Repetir el recorrido"))
            .subtitle(t("A one-minute look at the essentials", "Un vistazo de un minuto a lo esencial"))
            .trailing(icon(IconName::ChevronRight, p.muted, 16.))
            .on_click(cx.listener(|this, _, w, cx| {
                this.settings_panel = None;
                this.navigate(Route::Overview, w, cx);
                this.start_tour(w, cx);
            }));
        let cell = |r: ListRow| div().flex_1().flex_basis(px(0.)).min_w_0().child(r);
        if w >= Width::Medium {
            v_flex().child(h_flex().items_stretch().gap(px(12.)).child(cell(help)).child(cell(tour)))
        } else {
            v_flex().gap(px(12.)).child(help).child(tour)
        }
    }

    /// Settings › Account (the web's "This device"): who is signed in, Edit
    /// profile and Sign out, then Delete my account (moved here from the
    /// Cloud sync card, S-2).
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
