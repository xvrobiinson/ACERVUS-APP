use gpui_kit::assets::IconName;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Input;
use gpui_kit::component::select::Select;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{CompanyField, VzApp};
use crate::domain::loans::{Frequency, RATE_PRESETS};
use crate::domain::money::{NumberStyle, Rate};
use crate::i18n::{Lang, t};
use crate::services::settings::{ChartRange, Paper, ReceiptFormat, ReceiptShow, ThemePref};
use crate::sync::wire::Need;
use crate::tr;
use crate::ui::components::{icon, kbd, page_header, sel};
use crate::ui::forms::sheet;
use crate::ui::kit::{Button, Card, Dropdown, DropdownItem, ListRow, Segmented};
use crate::ui::theme::{Elevation, Palette, RADIUS_CARD, RADIUS_CONTROL, Typeset as _, Width, elevation, palette, space, tabular, text};
use crate::utils::dates::DateStyle;

/// A client detail that can be printed on receipts.
#[derive(Clone, Copy)]
enum ClientField {
    Name,
    IdNumber,
    Phone,
    Address,
}

/// A company detail that can be printed on receipts.
#[derive(Clone, Copy)]
enum CompanyPart {
    Name,
    Address,
    Phone,
}

/// A popup reads as a form; past this width lines get too long to scan.
const PANEL_MAX: f32 = 760.0;

/// A group of settings that opens in a popup from its row on the Settings
/// page. Cloud sync stays on the page itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsPanel {
    Business,
    Receipts,
    WhatsApp,
    Team,
    Appearance,
    Formats,
    Lending,
    Data,
    Privacy,
    Keyboard,
    About,
    /// The native page's Account row (S-2): only listed in the preview.
    Account,
}

impl SettingsPanel {
    fn title(self) -> &'static str {
        match self {
            Self::Business => t("Business", "Negocio"),
            Self::Receipts => t("Receipts", "Recibos"),
            Self::WhatsApp => t("WhatsApp messages", "Mensajes de WhatsApp"),
            Self::Team => t("Team", "Equipo"),
            Self::Appearance => t("Appearance", "Apariencia"),
            Self::Formats => t("Language and formats", "Idioma y formatos"),
            Self::Lending => t("Lending defaults", "Valores de préstamos"),
            Self::Data => t("Data and backups", "Datos y copias"),
            Self::Privacy => t("Privacy", "Privacidad"),
            Self::Keyboard => t("Keyboard shortcuts", "Atajos de teclado"),
            Self::About => t("About", "Acerca de"),
            Self::Account => t("Account", "Cuenta"),
        }
    }

    fn summary(self) -> &'static str {
        match self {
            Self::Business => t("Company details and logo", "Datos de la empresa y logo"),
            Self::Receipts => t("What prints, when to print, wording", "Qué se imprime, cuándo y con qué texto"),
            Self::WhatsApp => t("What reminders and receipts say", "Qué dicen los recordatorios y recibos"),
            Self::Team => t("People, roles, invitations, what collectors see", "Personas, roles, invitaciones, qué ven los cobradores"),
            Self::Appearance => t("Light or dark, dashboard chart", "Claro u oscuro, gráfico del panel"),
            Self::Formats => t("Language, currency, numbers and dates", "Idioma, moneda, números y fechas"),
            Self::Lending => t("Rate, payments and late fees for new loans", "Tasa, pagos y mora para préstamos nuevos"),
            Self::Data => t("Backups, Google Drive, exports, diagnostics", "Copias, Google Drive, exportar, diagnóstico"),
            Self::Privacy => t("How your data is handled", "Cómo se manejan tus datos"),
            Self::Keyboard => t("Every shortcut in the app", "Todos los atajos de la app"),
            Self::About => {
                t("Support and contact, updates, terms and privacy", "Soporte y contacto, actualizaciones, términos y privacidad")
            }
            Self::Account => t("Your name, photo and sign-out", "Tu nombre, foto y cierre de sesión"),
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::Business => IconName::Building2,
            Self::Receipts => IconName::ReceiptText,
            Self::WhatsApp => IconName::MessageCircle,
            Self::Team => IconName::Users,
            Self::Appearance => IconName::Palette,
            Self::Formats => IconName::Globe,
            Self::Lending => IconName::HandCoins,
            Self::Data => IconName::DatabaseBackup,
            Self::Privacy => IconName::ShieldCheck,
            Self::Keyboard => IconName::Keyboard,
            Self::About => IconName::Info,
            Self::Account => IconName::Settings,
        }
    }

    /// (icon color, square fill) for its row.
    fn hue(self, p: &Palette) -> (Hsla, Hsla) {
        match self {
            Self::Business | Self::Receipts | Self::Lending => (p.accent_text, p.accent_tint),
            Self::Appearance | Self::Data | Self::Account => (p.info, p.info_tint),
            Self::Formats | Self::Privacy | Self::Team | Self::WhatsApp => (p.positive, p.positive_tint),
            Self::Keyboard | Self::About => (p.muted, p.neutral_tint),
        }
    }
}

/// A page inside a category's popup, opened from a row on it. Its back
/// button returns to the category.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsPage {
    ReceiptLook,
    ReceiptParts,
}

impl SettingsPage {
    fn title(self) -> &'static str {
        match self {
            Self::ReceiptLook => t("Business and client details", "Datos del negocio y del cliente"),
            Self::ReceiptParts => t("What receipts show", "Qué muestran los recibos"),
        }
    }
    fn summary(self) -> &'static str {
        match self {
            Self::ReceiptLook => t(
                "Your name, contact and wording, and the client details printed",
                "Tu nombre, contacto y texto, y los datos del cliente que se imprimen",
            ),
            Self::ReceiptParts => {
                t("Full schedule or next payment, and the optional parts", "Calendario completo o próximo pago, y las partes opcionales")
            }
        }
    }
    fn icon(self) -> IconName {
        match self {
            Self::ReceiptLook => IconName::Pencil,
            Self::ReceiptParts => IconName::ReceiptText,
        }
    }
}

/// The square an icon sits in on a category row and a popup's header.
fn icon_square(name: IconName, (color, fill): (Hsla, Hsla), size: f32) -> Div {
    h_flex().flex_none().size(px(size)).rounded(px(10.)).justify_center().bg(fill).child(icon(name, color, size * 0.47))
}

/// A heading inside a popup, over a group of rows. In the native redesign
/// it is the web's card title (`.settings-panel .card` head), in words as written.
fn subhead(p: &Palette, title: &str) -> Div {
    if p.preview {
        return div().pt(px(space::S)).typeset(text::HEADING).text_color(p.text).child(title.to_string());
    }
    div().pt(px(space::S)).typeset(text::CAPTION).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(title.to_uppercase())
}
/// Narrowest a setting's name column gets before its control moves to the
/// next line.
const LABEL_MIN: f32 = 240.0;
/// Width of text fields and the currency select.
const FIELD_W: f32 = 260.0;

/// One group of settings: a card with its title, a line on what the group
/// covers, then its rows.
fn section(p: &Palette, title: &str, description: &str, body: impl IntoElement) -> Card {
    Card::new()
        .title(title.to_string())
        .child(div().px(px(space::XL)).typeset(text::CAPTION).text_color(p.muted).child(description.to_string()))
        .child(div().p(px(space::XL)).pt(px(space::L)).child(body))
}

/// A setting: name and hint on the left, its control on the right. When
/// the card is too narrow for both, the control drops below the name. The
/// web's settings rows (switches, buttons) are laid out the same way.
fn row(p: &Palette, title: &str, hint: Option<&str>, control: impl IntoElement) -> Div {
    let strong = if p.preview { text::ACTION } else { text::BODY_STRONG };
    h_flex()
        .flex_wrap()
        .justify_between()
        .gap_x(px(space::XL))
        .gap_y(px(space::S))
        .child(
            v_flex()
                .flex_1()
                .min_w(px(LABEL_MIN))
                .gap(px(2.))
                .child(div().typeset(strong).text_color(p.text).child(title.to_string()))
                .children(hint.map(|h| div().typeset(text::CAPTION).text_color(p.muted).child(h.to_string()))),
        )
        .child(div().flex_none().child(control))
}

/// A setting typed or picked in a field: in the native redesign the web's
/// field, its label above and its hint under (`Field`); the usual [`row`]
/// otherwise.
fn entry_row(p: &Palette, title: &str, hint: Option<&str>, control: impl IntoElement) -> Div {
    if !p.preview {
        return row(p, title, hint, control);
    }
    v_flex()
        .min_w_0()
        .gap(px(6.))
        .child(div().typeset(text::LABEL).text_color(p.muted).child(title.to_string()))
        .child(control)
        .children(hint.map(|h| div().typeset(text::CAPTION).text_color(p.muted).child(h.to_string())))
}

/// Fields side by side in two columns, like the web's `.form-grid.two`, in
/// the native redesign; one after another otherwise.
fn entry_grid(p: &Palette) -> Div {
    if p.preview { div().grid().grid_cols(2).gap_x(px(space::L)).gap_y(px(14.)) } else { v_flex().gap(px(space::L)) }
}

/// The box a text field or list sits in: a fixed width beside a row's name,
/// or its column's width in the native redesign.
fn field_box(p: &Palette) -> Div {
    if p.preview { div().flex_1().min_w_0() } else { div().w(px(FIELD_W)) }
}

/// A select over app settings, for option sets with too many or too long
/// labels for a segmented control. `options` are (key, label).
fn select<K: Copy + PartialEq + 'static>(
    id: &str,
    options: &[(K, &str)],
    selected: K,
    cx: &Context<VzApp>,
    on_select: impl Fn(&mut VzApp, K, &mut Window, &mut Context<VzApp>) + Clone + 'static,
) -> Dropdown {
    let current = options.iter().find(|(k, _)| *k == selected).map(|(_, l)| l.to_string()).unwrap_or_default();
    // A field's height in the native redesign.
    let size = if palette(cx).preview { crate::ui::kit::ButtonSize::Large } else { crate::ui::kit::ButtonSize::Medium };
    Dropdown::new(SharedString::from(id.to_string())).label(current).size(size).align_end().items(options.iter().map(|(k, label)| {
        let (k, on_select) = (*k, on_select.clone());
        DropdownItem::new(label.to_string(), cx.listener(move |this, _, w, cx| on_select(this, k, w, cx))).selected(k == selected)
    }))
}

/// Facts read from disk for the Settings screen, refreshed every few seconds
/// rather than on every frame.
#[derive(Clone)]
pub(crate) struct SettingsFacts {
    at: std::time::Instant,
    backups: Vec<(std::path::PathBuf, std::time::SystemTime)>,
    checks: Vec<crate::diagnostics::FolderCheck>,
    windows: Option<String>,
}

impl VzApp {
    fn settings_facts(&mut self) -> &SettingsFacts {
        let stale = self.settings_facts.as_ref().is_none_or(|f| f.at.elapsed() > std::time::Duration::from_secs(5));
        if stale {
            let data_dir = self.store.path().parent().map(|d| d.to_path_buf()).unwrap_or_default();
            self.settings_facts = Some(SettingsFacts {
                at: std::time::Instant::now(),
                backups: self.store.list_backups(),
                checks: crate::diagnostics::check_folders(&[
                    (t("Data", "Datos"), data_dir),
                    (t("Backups", "Copias"), self.store.backups_dir()),
                    (t("Receipts", "Recibos"), self.store.receipts_dir()),
                ]),
                windows: crate::diagnostics::windows_version(),
            });
        }
        self.settings_facts.as_ref().expect("just set")
    }

    /// The switches for the optional parts of payment receipts, in three
    /// groups, two columns when there is room.
    fn receipt_parts(&self, p: &Palette, show: ReceiptShow, w: Width, cx: &mut Context<Self>) -> Div {
        let labels = [
            t("Loan number", "Número de préstamo"),
            t("Amount lent", "Monto prestado"),
            t("Interest rate", "Tasa de interés"),
            t("Payment cycle", "Frecuencia de pago"),
            t("Installments covered", "Cuotas cubiertas"),
            t("Interest and capital split", "División entre interés y capital"),
            t("Late fees", "Mora"),
            t("Remaining balance", "Saldo pendiente"),
            t("Payment history", "Historial de pagos"),
        ];
        let groups: [(&str, std::ops::Range<usize>); 3] = [
            (t("Loan details", "Datos del préstamo"), 0..4),
            (t("Payment details", "Datos del pago"), 4..7),
            (t("Balances", "Saldos"), 7..9),
        ];
        let format = self.settings().receipt_format;
        let format_opts: Vec<(ReceiptFormat, &str)> = ReceiptFormat::ALL.iter().map(|f| (*f, f.label())).collect();
        let format_row = row(
            p,
            t("Payment receipt", "Recibo de pago"),
            Some(match format {
                ReceiptFormat::Full => t(
                    "Every installment and the whole payment history. Also the receipt sent on WhatsApp.",
                    "Cada cuota y todo el historial de pagos. También el recibo enviado por WhatsApp.",
                ),
                ReceiptFormat::Next => t(
                    "What was paid and what to pay next, on one short page. Also the receipt sent on WhatsApp.",
                    "Lo pagado y lo próximo a pagar, en una página corta. También el recibo enviado por WhatsApp.",
                ),
            }),
            Segmented::pick("rcpt-format", format_opts.iter().copied(), format, cx, |app, v, w, cx| {
                app.update_settings(|s| s.receipt_format = v, w, cx)
            }),
        );
        let values = show.values();
        let group = |(title, range): (&str, std::ops::Range<usize>), cx: &mut Context<Self>| {
            v_flex().flex_1().flex_basis(px(0.)).min_w_0().child(subhead(p, title)).children(range.map(|i| {
                h_flex()
                    .min_h(px(40.))
                    .gap(px(space::M))
                    .border_b_1()
                    .border_color(p.rule)
                    .child(div().flex_1().min_w_0().child(labels[i]))
                    .child(Switch::new(SharedString::from(format!("rcpt-show-{i}"))).checked(values[i]).on_click(cx.listener(
                        move |this, checked: &bool, w, cx| {
                            let v = *checked;
                            this.update_settings(|s| s.receipt_show = s.receipt_show.with(i, v), w, cx)
                        },
                    )))
            }))
        };
        let [a, b, c] = groups;
        let (a, b, c) = (group(a, cx), group(b, cx), group(c, cx));
        let two = w >= Width::Medium;
        v_flex()
            .gap(px(space::S))
            .child(format_row)
            .child(div().typeset(text::CAPTION).text_color(p.muted).child(t(
                "These apply to payment and loan receipts. The business name, amounts paid, dates and receipt number always print. A loan receipt is the client's agreement: with the rate or amount off, it no longer shows those terms or the \"How payments work\" lines.",
                "Se aplican a los recibos de pago y de préstamo. El nombre del negocio, los montos pagados, las fechas y el número de recibo siempre se imprimen. El recibo del préstamo es el acuerdo con el cliente: sin la tasa o el monto, ya no muestra esos términos ni las líneas de \"Cómo funcionan los pagos\".",
            )))
            .child(
                div()
                    .flex()
                    .gap_x(px(space::XL))
                    .map(|d| {
                        if two {
                            d.flex_row()
                                .items_start()
                                .child(v_flex().flex_1().flex_basis(px(0.)).min_w_0().child(a))
                                .child(v_flex().flex_1().flex_basis(px(0.)).min_w_0().child(b).child(c))
                        } else {
                            d.flex_col().child(a).child(b).child(c)
                        }
                    }),
            )
    }

    /// A category's popup: its title (or, on a page inside it, a back
    /// button and the page's title), a close button and its settings,
    /// scrolling inside when they are taller than the window. A click
    /// outside, the button or Escape closes it (Escape goes back first on a
    /// page inside). Menus open from it draw above the veil, so picking from
    /// one never reaches it.
    fn settings_popup(
        &self,
        p: &Palette,
        which: SettingsPanel,
        page: Option<SharedString>,
        body: AnyElement,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let vp = window.viewport_size();
        let (vw, vh) = (f32::from(vp.width), f32::from(vp.height));
        if p.preview {
            return self.settings_sheet(p, which, page, body, vw, vh, cx);
        }
        div()
            .id("settings-veil")
            .absolute()
            .inset_0()
            .occlude()
            .bg(p.overlay)
            .flex()
            .justify_center()
            .items_start()
            .pt(px(56.))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.close_settings_panel(cx)))
            .child(crate::ui::kit::motion::rise(
                v_flex()
                    .id("settings-popup")
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .w(px((vw - 48.).clamp(320., PANEL_MAX)))
                    .max_h(px((vh - 104.).max(240.)))
                    .bg(crate::ui::kit::face(p))
                    .rounded(px(RADIUS_CARD + 2.))
                    .border_1()
                    .border_color(p.border)
                    .shadow(elevation(p, Elevation::Floating))
                    .overflow_hidden()
                    .child(
                        h_flex()
                            .flex_none()
                            .gap(px(space::M))
                            .px(px(space::XL))
                            .py(px(space::L))
                            .border_b_1()
                            .border_color(p.rule)
                            .map(|d| match page.clone() {
                                Some(title) => d
                                    .child(
                                        Button::new("settings-back")
                                            .ghost()
                                            .small()
                                            .icon(IconName::ArrowLeft)
                                            .tooltip({
                                                let parent = which.title();
                                                tr!("Back to {parent}", "Volver a {parent}")
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.settings_back(cx);
                                            })),
                                    )
                                    .child(div().flex_1().min_w_0().truncate().typeset(text::HEADING).text_size(px(17.)).child(title)),
                                None => d
                                    .child(icon_square(which.icon(), which.hue(p), 34.))
                                    .child(div().flex_1().min_w_0().typeset(text::HEADING).text_size(px(17.)).child(which.title())),
                            })
                            .child(
                                Button::new("settings-close")
                                    .ghost()
                                    .small()
                                    .icon(IconName::Close)
                                    .tooltip(t("Close  Esc", "Cerrar  Esc"))
                                    .on_click(cx.listener(|this, _, _, cx| this.close_settings_panel(cx))),
                            ),
                    )
                    .child(div().id("settings-popup-body").flex_1().min_h_0().overflow_y_scroll().p(px(space::XL)).child(body)),
                SharedString::from(format!("settings-popup-{which:?}")),
                std::time::Duration::ZERO,
            ))
            .into_any_element()
    }

    /// The panel in the native redesign: the web's wide sheet (`Sheet wide`
    /// in settings.tsx), its title with a rule under it, Back on a deeper
    /// page and Close, no icon square, the web's corners and no edge.
    #[allow(clippy::too_many_arguments)]
    fn settings_sheet(
        &self,
        p: &Palette,
        which: SettingsPanel,
        page: Option<SharedString>,
        body: AnyElement,
        vw: f32,
        vh: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hover = p.hover;
        let square = |id: &'static str, glyph: &'static str| {
            h_flex()
                .id(id)
                .flex_none()
                .size(px(44.))
                .justify_center()
                .rounded(px(RADIUS_CONTROL))
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .child(crate::ui::web_icon::web_icon(glyph, p.text, 18.))
        };
        let back = page.is_some().then(|| {
            square("settings-back", "back")
                .tooltip({
                    let parent = which.title();
                    let tip = tr!("Back to {parent}", "Volver a {parent}");
                    move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings_back(cx);
                }))
        });
        let title: SharedString = page.unwrap_or_else(|| which.title().into());
        div()
            .id("settings-veil")
            .absolute()
            .inset_0()
            .occlude()
            .bg(p.overlay)
            .flex()
            .justify_center()
            .items_start()
            .pt(px(56.))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.close_settings_panel(cx)))
            .child(crate::ui::kit::motion::rise(
                v_flex()
                    .id("settings-popup")
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .w(px((vw - 48.).clamp(320., crate::ui::forms::sheet::WIDE)))
                    .max_h(px((vh - 104.).max(240.)))
                    .bg(p.surface)
                    .rounded(px(crate::ui::theme::RADIUS_SHEET))
                    .shadow(elevation(p, Elevation::Floating))
                    .overflow_hidden()
                    .child(
                        h_flex()
                            .flex_none()
                            .gap(px(8.))
                            .pl(px(if back.is_some() { 8. } else { 16. }))
                            .pr(px(8.))
                            .pt(px(10.))
                            .pb(px(6.))
                            .border_b_1()
                            .border_color(p.rule)
                            .children(back)
                            .child(div().flex_1().min_w_0().truncate().typeset(text::SHEET_TITLE).text_color(p.text).child(title))
                            .child(
                                square("settings-close", "close")
                                    .tooltip(|w, cx| {
                                        gpui_kit::component::tooltip::Tooltip::new(t("Close  Esc", "Cerrar  Esc")).build(w, cx)
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| this.close_settings_panel(cx))),
                            ),
                    )
                    .child(
                        div()
                            .id("settings-popup-body")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .p(px(space::L))
                            .pt(px(space::XL))
                            .child(body),
                    ),
                SharedString::from(format!("settings-popup-{which:?}")),
                std::time::Duration::ZERO,
            ))
            .into_any_element()
    }

    pub(crate) fn close_settings_panel(&mut self, cx: &mut Context<Self>) {
        self.settings_page = None;
        if self.settings_panel.take().is_some() {
            cx.notify();
        }
    }

    /// One level up inside the popup; false when it is already at the top.
    pub(crate) fn settings_back(&mut self, cx: &mut Context<Self>) -> bool {
        if self.settings_page.take().is_some() {
            cx.notify();
            return true;
        }
        match self.team_view.clone().filter(|_| self.settings_panel == Some(SettingsPanel::Team)) {
            Some(team) => team.update(cx, |view, cx| view.back(cx)),
            None => false,
        }
    }

    /// A row on a category's popup that opens a page inside it.
    fn page_row(&self, p: &Palette, page: SettingsPage, cx: &mut Context<Self>) -> ListRow {
        ListRow::new(SharedString::from(format!("settings-page-{page:?}")))
            .boxed(true)
            .leading(icon_square(page.icon(), (p.accent_text, p.accent_tint), 32.))
            .title(page.title())
            .subtitle(page.summary())
            .trailing(icon(IconName::ChevronRight, p.muted, 16.))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings_page = Some(page);
                cx.notify();
            }))
    }

    /// Category rows, two to a line when there is room, each opening its popup.
    pub(crate) fn category_rows(&self, p: &Palette, panels: &[SettingsPanel], w: Width, cx: &mut Context<Self>) -> Div {
        let per_line = if w >= Width::Medium { 2 } else { 1 };
        let gap = px(space::M);
        let rows: Vec<AnyElement> = panels
            .iter()
            .map(|&which| {
                ListRow::new(SharedString::from(format!("settings-cat-{which:?}")))
                    .boxed(true)
                    .leading(icon_square(which.icon(), which.hue(p), 36.))
                    .title(which.title())
                    .subtitle(which.summary())
                    .trailing(icon(IconName::ChevronRight, p.muted, 16.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings_panel = Some(which);
                        this.settings_page = None;
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        let mut lines = Vec::new();
        let mut rest = rows;
        while !rest.is_empty() {
            let tail = rest.split_off(per_line.min(rest.len()));
            let short = per_line - rest.len();
            lines.push(
                h_flex()
                    .items_stretch()
                    .gap(gap)
                    .children(rest.into_iter().map(|r| div().flex_1().flex_basis(px(0.)).min_w_0().child(r)))
                    .children((0..short).map(|_| div().flex_1().flex_basis(px(0.)))),
            );
            rest = tail;
        }
        v_flex().gap(gap).children(lines)
    }

    pub(crate) fn render_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) -> (AnyElement, Option<AnyElement>) {
        let p = palette(cx);
        let w = Width::of(self.content_width(window));
        let s = self.settings().clone();
        let today = self.today;
        let db_path = self.store.path().to_path_buf();
        let db_file = Some(db_path.to_path_buf());
        let receipts_dir = self.store.receipts_dir();
        let facts = self.settings_facts().clone();
        let backups = facts.backups.clone();

        let lang_opts =
            [(Lang::En, Lang::En.label()), (Lang::Es, Lang::Es.label()), (Lang::Pap, Lang::Pap.label()), (Lang::Nl, Lang::Nl.label())];
        let number_opts: Vec<(NumberStyle, &str)> =
            [NumberStyle::CommaDot, NumberStyle::DotComma, NumberStyle::SpaceComma].iter().map(|n| (*n, n.label())).collect();
        let date_labels: Vec<(DateStyle, String)> = DateStyle::ALL.iter().map(|d| (*d, d.format(today))).collect();
        let date_opts: Vec<(DateStyle, &str)> = date_labels.iter().map(|(d, l)| (*d, l.as_str())).collect();
        let rate_labels: Vec<(Rate, String)> = RATE_PRESETS.iter().map(|r| (*r, r.percent_label())).collect();
        let rate_opts: Vec<(Rate, &str)> = rate_labels.iter().map(|(r, l)| (*r, l.as_str())).collect();
        let freq_opts: Vec<(Frequency, &str)> = Frequency::ALL.iter().map(|f| (*f, f.label())).collect();
        let fee_labels: Vec<(Rate, String)> = [0, 30_000, 50_000, 100_000]
            .iter()
            .map(|v| (Rate(*v), if *v == 0 { t("None", "Ninguno").to_string() } else { Rate(*v).percent_label() }))
            .collect();
        let fee_opts: Vec<(Rate, &str)> = fee_labels.iter().map(|(r, l)| (*r, l.as_str())).collect();
        let fee_mode_opts: Vec<(crate::domain::installments::FeeMode, &str)> =
            crate::domain::installments::FeeMode::ALL.iter().map(|m| (*m, m.label())).collect();
        // A split set on the web (say 60%) shows as itself.
        let other_split = format!("{}%", s.default_reinvest);
        let mut reinvest_opts: Vec<(u8, &str)> = vec![
            (0, t("Keep as profit", "Dejar como ganancia")),
            (25, "25%"),
            (50, "50%"),
            (75, "75%"),
            (100, t("Reinvest all", "Reinvertir todo")),
        ];
        if !reinvest_opts.iter().any(|(v, _)| *v == s.default_reinvest) {
            reinvest_opts.insert(4, (s.default_reinvest, other_split.as_str()));
        }
        let range_opts: Vec<(ChartRange, &str)> = ChartRange::ALL.iter().map(|r| (*r, r.label())).collect();
        let theme_opts = [(ThemePref::Light, t("Light", "Claro")), (ThemePref::Dark, t("Dark", "Oscuro"))];
        let paper_opts: Vec<(Paper, &str)> = Paper::ALL.iter().map(|p| (*p, p.label())).collect();
        let name_changed = self.receipt_name_input.read(cx).value().trim() != s.receipt_name;
        let address_changed = self.company_address_input.read(cx).value().trim() != s.company_address;
        let phone_changed = self.company_phone_input.read(cx).value().trim() != s.company_phone;
        let accent = p.accent;

        // The business's own settings are an admin's; the rest is this PC's.
        let manage = self.can(Need::Settings);
        let admins_only = || {
            div().typeset(text::CAPTION).text_color(p.muted).child(t(
                "Company details, formats, lending defaults and receipt choices are changed by an admin.",
                "Los datos de la empresa, los formatos, los valores de préstamos y las opciones de recibos los cambia un administrador.",
            ))
        };
        let business = v_flex()
            .gap(px(space::L))
            .when(!manage, |d| d.child(admins_only()))
            .when_some(self.cloud_copy().filter(|_| manage).map(|s| format!("{} · {}", s.business.name, s.business.timezone)), |d, line| {
                d.child(row(
                    &p,
                    t("Business name and time zone", "Nombre del negocio y zona horaria"),
                    Some(t("The name your team sees, and the “today” for due dates and late fees.", "El nombre que ve tu equipo y el “hoy” de vencimientos y mora.")),
                    h_flex().gap(px(space::S)).child(div().text_color(p.muted).child(line)).child(
                        sheet::beside_field(Button::new("business-details"), &p)
                            .label(t("Change", "Cambiar"))
                            .on_click(cx.listener(|this, _, w, cx| this.open_business_details(w, cx))),
                    ),
                ))
            })
            .when(manage, |d| d.child(entry_row(
                &p,
                t("Company name", "Nombre de la empresa"),
                Some(t(
                    "Printed at the top of every receipt. Leave it empty to print “Acervus Finance”.",
                    "Se imprime arriba en cada recibo. Déjalo vacío para imprimir “Acervus Finance”.",
                )),
                h_flex().gap(px(space::S)).child(field_box(&p).child(sheet::tall(Input::new(&self.receipt_name_input), &p))).child(
                    sheet::beside_field(Button::new("save-name"), &p)
                        .primary()
                        .label(t("Save", "Guardar"))
                        .disabled(!name_changed)
                        .on_click(cx.listener(|this, _, w, cx| this.save_receipt_name(w, cx))),
                ),
            ))
            .child(entry_row(
                &p,
                t("Company address", "Dirección de la empresa"),
                Some(t("Optional. Printed under the name when ticked below.", "Opcional. Se imprime bajo el nombre si está marcada abajo.")),
                h_flex().gap(px(space::S)).child(field_box(&p).child(sheet::tall(Input::new(&self.company_address_input), &p))).child(
                    sheet::beside_field(Button::new("save-address"), &p)
                        .primary()
                        .label(t("Save", "Guardar"))
                        .disabled(!address_changed)
                        .on_click(cx.listener(|this, _, w, cx| this.save_company(CompanyField::Address, w, cx))),
                ),
            ))
            .child(entry_row(
                &p,
                t("Company phone", "Teléfono de la empresa"),
                Some(t("Optional. Printed under the name when ticked below.", "Opcional. Se imprime bajo el nombre si está marcado abajo.")),
                h_flex().gap(px(space::S)).child(field_box(&p).child(sheet::tall(Input::new(&self.company_phone_input), &p))).child(
                    sheet::beside_field(Button::new("save-phone"), &p)
                        .primary()
                        .label(t("Save", "Guardar"))
                        .disabled(!phone_changed)
                        .on_click(cx.listener(|this, _, w, cx| this.save_company(CompanyField::Phone, w, cx))),
                ),
            ))
            .child(entry_row(
                &p,
                t("Logo", "Logo"),
                Some(t(
                    "Shown in the sidebar and on receipts. PNG, JPG, GIF, BMP or WebP, up to 20 MB. You can also drag a picture onto the box.",
                    "Aparece en el menú y en los recibos. PNG, JPG, GIF, BMP o WebP, hasta 20 MB. También puedes arrastrar una imagen al cuadro.",
                )),
                h_flex()
                    .gap(px(space::S))
                    .child(
                        h_flex()
                            .id("logo-drop")
                            .size(px(56.))
                            .flex_none()
                            .justify_center()
                            .rounded(px(RADIUS_CONTROL))
                            .border_1()
                            .border_color(p.border)
                            .bg(p.raised)
                            .overflow_hidden()
                            .drag_over::<ExternalPaths>(move |style, _, _, _| style.border_color(accent).border_2())
                            .on_drop(cx.listener(|this, paths: &ExternalPaths, w, cx| {
                                if let Some(path) = paths.paths().first() {
                                    let path = path.clone();
                                    this.use_logo_file(&path, w, cx);
                                }
                            }))
                            .child(match &self.logo {
                                Some(logo) => img(logo.clone()).size(px(52.)).object_fit(ObjectFit::Contain).into_any_element(),
                                None => icon(IconName::ImagePlus, p.faint, 18.).into_any_element(),
                            }),
                    )
                    .child(
                        sheet::beside_field(Button::new("logo-upload"), &p)
                            .icon(IconName::Upload)
                            .label(if self.logo.is_some() { t("Change", "Cambiar") } else { t("Upload logo", "Subir logo") })
                            .on_click(cx.listener(|this, _, w, cx| this.choose_logo(w, cx))),
                    )
                    .when(self.logo.is_some(), |d| {
                        d.child(
                            sheet::beside_field(Button::new("logo-remove"), &p)
                                .ghost()
                                .icon(IconName::Trash)
                                .tooltip(t("Remove logo", "Quitar logo"))
                                .on_click(cx.listener(|this, _, w, cx| this.remove_logo(w, cx))),
                        )
                    }),
            )))
            // Letting Acervus support see the books, read-only, for a while
            // (roadmap 46 and P1 of 2026-11-12, app/support.rs); the Owner only.
            // 1 hour unless they pick longer; the button names the length.
            .children(self.owned_business().map(|_| {
                let online = self.cloud.as_ref().is_some_and(|c| c.online);
                let on = self.support.on();
                let busy = self.support.busy;
                let mut hint = match self.support.until.filter(|_| on) {
                    Some(ms) => {
                        let until = crate::app::support::until_label(ms, s.date_style);
                        tr!(
                            "Support can look until {until}. They can't change anything or see ID photos.",
                            "El soporte puede mirar hasta el {until}. No puede cambiar nada ni ver fotos de identificación."
                        )
                    }
                    None => t(
                        "Off unless you turn it on, so they can help with a problem. They can only look: no changes, no ID photos. It ends by itself.",
                        "Apagado a menos que lo actives, para que te ayuden con un problema. Solo pueden mirar: sin cambios ni fotos de identificación. Termina por sí solo.",
                    )
                    .to_string(),
                };
                if let Some((at, who)) = self.support.last_opened.as_ref().filter(|_| on) {
                    let when = crate::app::support::until_label(*at, s.date_style);
                    hint.push(' ');
                    hint.push_str(&tr!("Last opened by {who} on {when}.", "Abiertos por última vez por {who} el {when}."));
                }
                // What the Owner shares (phase A item A7).
                hint.push(' ');
                hint.push_str(t(
                    "Support will see clients' contact details and ID numbers, not their photos. Each time they open your books, it shows in your history.",
                    "El soporte verá los datos de contacto y números de identificación de los clientes, no sus fotos. Cada vez que abran tus libros, aparece en tu historial.",
                ));
                let hours: Vec<(u16, &str)> =
                    crate::app::support::SUPPORT_HOURS.iter().map(|h| (*h, crate::app::support::length_label(*h))).collect();
                let picked = crate::app::support::length_label(self.support.hours);
                let control = h_flex()
                    .gap(px(space::S))
                    .when(on, |d| {
                        d.child(
                            sheet::beside_field(Button::new("support-end"), &p)
                                .danger_ghost()
                                .label(t("End support access", "Terminar el acceso de soporte"))
                                .loading(busy)
                                .disabled(!online)
                                .on_click(cx.listener(|this, _, w, cx| this.set_support(false, w, cx))),
                        )
                    })
                    .when(!on, |d| {
                        d.child(Segmented::pick("support-hours", hours.iter().copied(), self.support.hours, cx, |app, v, _, cx| {
                            app.support.hours = v;
                            cx.notify();
                        }))
                        .child(
                            sheet::beside_field(Button::new("support-allow"), &p)
                                .primary()
                                .label(tr!("Allow for {picked}", "Permitir por {picked}"))
                                .loading(busy)
                                .disabled(!online)
                                .on_click(cx.listener(|this, _, w, cx| this.set_support(true, w, cx))),
                        )
                    });
                row(&p, t("Let Acervus support see your books", "Permitir que el soporte de Acervus vea tus libros"), Some(&hint), control)
            }))
            // Deleting the business for everyone (it moved here from Cloud
            // sync's list, 2026-11-10). The same typed-name check; the Owner only.
            .children(self.cloud.as_ref().and_then(|c| c.linked.clone()).filter(|_| self.can(Need::Owner)).map(|id| {
                let name = self.business_name();
                let online = self.cloud.as_ref().is_some_and(|c| c.online);
                row(
                    &p,
                    t("Delete this business", "Eliminar este negocio"),
                    Some(t(
                        "For everyone in it, with all its records. You'll type its name to confirm.",
                        "Para todos en él, con todos sus registros. Escribirás su nombre para confirmar.",
                    )),
                    sheet::beside_field(Button::new("delete-this-business"), &p)
                        .danger_ghost()
                        .icon(IconName::Trash)
                        .label(t("Delete business…", "Eliminar negocio…"))
                        .disabled(!online)
                        .tooltip(t("Needs a connection", "Necesita conexión"))
                        .on_click(cx.listener(move |this, _, w, cx| this.open_delete_business(id.clone(), name.clone(), w, cx))),
                )
            }));

        let general = entry_grid(&p)
            .child(entry_row(
                &p,
                t("Language", "Idioma"),
                Some(t("This PC's language for the app and receipts", "El idioma de esta PC para la app y los recibos")),
                select("lang", &lang_opts, s.language, cx, |app, v, w, cx| app.update_settings(|s| s.language = v, w, cx)),
            ))
            // Language is this PC's; the formats are the business's.
            .when(!manage, |d| d.child(admins_only().col_span_full()))
            .when(manage, |d| {
                d.child(entry_row(
                    &p,
                    t("Currency", "Moneda"),
                    Some(t("Changes the symbol shown. Amounts are never converted.", "Cambia el símbolo. Los montos nunca se convierten.")),
                    field_box(&p).child(sheet::tall(Select::new(&self.currency_select), &p)),
                ))
                .child(entry_row(
                    &p,
                    t("Number format", "Formato de números"),
                    None,
                    sheet::choice_inline(
                        Segmented::pick("numfmt", number_opts.iter().copied(), s.number_style, cx, |app, v, w, cx| {
                            app.update_settings(|s| s.number_style = v, w, cx)
                        }),
                        &p,
                    ),
                ))
                .child(entry_row(
                    &p,
                    t("Date format", "Formato de fecha"),
                    None,
                    select("datefmt", &date_opts, s.date_style, cx, |app, v, w, cx| app.update_settings(|s| s.date_style = v, w, cx)),
                ))
            });

        // WhatsApp messages: each as it reads now (sample figures), and Edit.
        let whatsapp = {
            use crate::services::receipt_text::{WaMsg, fill_wa};
            let sample = crate::ui::forms::wa_text::sample_tags(self.settings(), &self.business_name(), self.today);
            let text = &self.settings().receipt_text;
            v_flex()
                .gap(px(space::M))
                .child(div().typeset(text::CAPTION).text_color(p.muted).child(t(
                    "What your clients get when you press WhatsApp, with sample figures. One wording for the whole business; every phone and PC sends it.",
                    "Lo que reciben tus clientes cuando pulsas WhatsApp, con datos de ejemplo. Un mismo texto para todo el negocio; cada teléfono y PC lo envía.",
                )))
                .children(WaMsg::ALL.iter().map(|m| {
                    let shown = fill_wa(&text.wa(*m), &sample);
                    let custom = text.wa[m.index()].is_some();
                    v_flex()
                        .gap(px(2.))
                        .child(
                            h_flex()
                                .gap(px(space::S))
                                .child(div().typeset(text::BODY_STRONG).text_color(p.text).child(m.label()))
                                .when(!custom, |d| d.child(div().typeset(text::CAPTION).text_color(p.faint).child(t("built-in", "predeterminado")))),
                        )
                        .child(div().typeset(text::CAPTION).text_color(p.muted).child(if shown.trim().is_empty() { t("(nothing)", "(nada)").to_string() } else { shown }))
                }))
                .child(
                    h_flex().child(
                        sheet::beside_field(Button::new("edit-wa-text"), &p)
                            .icon(IconName::Pencil)
                            .label(t("Edit messages", "Editar mensajes"))
                            .on_click(cx.listener(|this, _, w, cx| this.open_wa_text_form(w, cx))),
                    ),
                )
        };
        let lending_fields = entry_grid(&p)
            .child(entry_row(
                &p,
                t("Default rate", "Tasa predeterminada"),
                Some(t("Preselected for new loans", "Se preselecciona en préstamos nuevos")),
                sheet::choice_inline(
                    Segmented::pick("rate", rate_opts.iter().copied(), s.default_rate, cx, |app, v, w, cx| {
                        app.update_settings(|s| s.default_rate = v, w, cx)
                    }),
                    &p,
                ),
            ))
            .child(entry_row(
                &p,
                t("Default payments", "Pagos predeterminados"),
                None,
                select("freq", &freq_opts, s.default_frequency, cx, |app, v, w, cx| app.update_settings(|s| s.default_frequency = v, w, cx)),
            ))
            .child(entry_row(
                &p,
                t("Late fee for new installment loans", "Cargo por mora para préstamos por cuotas"),
                Some(t(
                    "Charged once on what is unpaid when an installment becomes overdue. Each loan keeps the rate it was made with.",
                    "Se cobra una vez sobre lo que falte cuando una cuota se atrasa. Cada préstamo conserva la tasa con que se hizo.",
                )),
                sheet::choice_inline(
                    Segmented::pick("fee", fee_opts.iter().copied(), s.late_fee_rate, cx, |app, v, w, cx| {
                        app.update_settings(|s| s.late_fee_rate = v, w, cx)
                    }),
                    &p,
                ),
            ))
            .child(entry_row(
                &p,
                t("How late fees are charged", "Cómo se cobra la mora"),
                Some(t(
                    "For new installment loans; each loan keeps the way it was made with.",
                    "Para préstamos por cuotas nuevos; cada préstamo conserva la forma con que se hizo.",
                )),
                select("fee-mode", &fee_mode_opts, s.late_fee_mode, cx, |app, v, w, cx| app.update_settings(|s| s.late_fee_mode = v, w, cx)),
            ))
            .child(entry_row(
                &p,
                t("Interest collected on new loans", "Interés cobrado en préstamos nuevos"),
                Some(t(
                    "The part reinvested goes to available capital; the rest stays profit. Each loan can change it. Late fees stay profit.",
                    "La parte reinvertida va al capital disponible; el resto queda como ganancia. Cada préstamo puede cambiarlo. Las moras quedan como ganancia.",
                )),
                select("reinvest", &reinvest_opts, s.default_reinvest, cx, |app, v, w, cx| app.update_settings(|s| s.default_reinvest = v, w, cx)),
            ));
        let lending = v_flex()
            .gap(px(space::L))
            .child(lending_fields)
            .child(
                v_flex()
                    .gap(px(space::XS))
                    .p(px(space::M))
                    .rounded(px(RADIUS_CONTROL))
                    .bg(p.raised)
                    .typeset(text::CAPTION)
                    .text_color(p.muted)
                    .font_features(tabular())
                    .child(t(
                        "Installment loans: each installment repays an equal part of the capital plus the period's interest (on the capital still owed, or on the amount lent with flat interest). Example: 10,000 at 10% a month in 5 installments is 3,000, 2,800, 2,600, 2,400 and 2,200.",
                        "Préstamos por cuotas: cada cuota paga una parte igual del capital más el interés del período (sobre el capital adeudado, o sobre el monto prestado con interés fijo). Ejemplo: 10,000 al 10% mensual en 5 cuotas son 3,000, 2,800, 2,600, 2,400 y 2,200.",
                    ))
                    .child(t(
                        "Interest only: 1,000 at 10% is 100 of interest. Paying 600 covers the 100 and lowers the capital to 500, so the next interest is 50.",
                        "Solo interés: 1,000 al 10% son 100 de interés. Si paga 600, cubre los 100 y el capital baja a 500, así que el próximo interés es 50.",
                    ))
                    .child(t(
                        "Late fees and interest rates may be limited by law where you lend. Check the rules that apply to you.",
                        "Los cargos por mora y las tasas pueden estar limitados por la ley donde prestas. Revisa las reglas que te aplican.",
                    )),
            );

        let receipt_look = v_flex()
            .gap(px(space::L))
            .child(row(
                &p,
                t("Company info to add to every receipt", "Datos de la empresa en cada recibo"),
                Some(t(
                    "Printed at the top. A detail that is empty is left out without a gap.",
                    "Se imprimen arriba. Un dato vacío se omite sin dejar espacio.",
                )),
                v_flex().gap(px(space::S)).children(
                    [
                        ("rcpt-co-name", t("Company name", "Nombre de la empresa"), s.receipt_company.name, CompanyPart::Name),
                        (
                            "rcpt-co-address",
                            t("Company address", "Dirección de la empresa"),
                            s.receipt_company.address,
                            CompanyPart::Address,
                        ),
                        ("rcpt-co-phone", t("Company phone", "Teléfono de la empresa"), s.receipt_company.phone, CompanyPart::Phone),
                    ]
                    .map(|(id, label, checked, which)| {
                        Checkbox::new(id).label(label).checked(checked).on_click(cx.listener(move |this, checked: &bool, w, cx| {
                            let v = *checked;
                            this.update_settings(
                                |s| {
                                    let f = &mut s.receipt_company;
                                    *match which {
                                        CompanyPart::Name => &mut f.name,
                                        CompanyPart::Address => &mut f.address,
                                        CompanyPart::Phone => &mut f.phone,
                                    } = v
                                },
                                w,
                                cx,
                            )
                        }))
                    }),
                ),
            ))
            .child(row(
                &p,
                t("Receipt wording", "Texto de los recibos"),
                Some(if s.receipt_text.is_default() {
                    t(
                        "“How payments work”, the signature captions and the closing lines. Using the built-in wording.",
                        "“Cómo funcionan los pagos”, los textos de firma y las líneas finales. Se usa el texto original.",
                    )
                } else {
                    t(
                        "“How payments work”, the signature captions and the closing lines. Changed; you can restore the original.",
                        "“Cómo funcionan los pagos”, los textos de firma y las líneas finales. Cambiado; puedes restaurar el original.",
                    )
                }),
                sheet::beside_field(Button::new("edit-wording"), &p)
                    .icon(IconName::Pencil)
                    .label(t("Edit wording", "Editar texto"))
                    .on_click(cx.listener(|this, _, w, cx| this.open_receipt_text_form(w, cx))),
            ))
            .child(row(
                &p,
                t("Client info to add to every receipt", "Datos del cliente en cada recibo"),
                Some(t(
                    "A detail the client doesn't have is left out. Photos are never printed.",
                    "Si el cliente no tiene un dato, se omite. Las fotos nunca se imprimen.",
                )),
                v_flex().gap(px(space::S)).children(
                    [
                        ("rcpt-client-name", t("Client name", "Nombre del cliente"), s.receipt_client.name, ClientField::Name),
                        ("rcpt-client-id", t("ID number", "Número de identificación"), s.receipt_client.id_number, ClientField::IdNumber),
                        ("rcpt-client-phone", t("Phone number", "Teléfono"), s.receipt_client.phone, ClientField::Phone),
                        ("rcpt-client-address", t("Address", "Dirección"), s.receipt_client.address, ClientField::Address),
                    ]
                    .map(|(id, label, checked, which)| {
                        Checkbox::new(id).label(label).checked(checked).on_click(cx.listener(move |this, checked: &bool, w, cx| {
                            let v = *checked;
                            this.update_settings(
                                |s| {
                                    let f = &mut s.receipt_client;
                                    *match which {
                                        ClientField::Name => &mut f.name,
                                        ClientField::IdNumber => &mut f.id_number,
                                        ClientField::Phone => &mut f.phone,
                                        ClientField::Address => &mut f.address,
                                    } = v
                                },
                                w,
                                cx,
                            )
                        }))
                    }),
                ),
            ));
        let receipt_parts = self.receipt_parts(&p, s.receipt_show, w, cx);
        let receipt_pages = manage.then(|| {
            v_flex().gap(px(space::S)).child(self.page_row(&p, SettingsPage::ReceiptLook, cx)).child(self.page_row(
                &p,
                SettingsPage::ReceiptParts,
                cx,
            ))
        });
        let receipts = v_flex()
            .gap(px(space::L))
            .when(manage, |d| {
                d.child(row(
                    &p,
                    t("Open the receipt after each payment", "Abrir el recibo después de cada pago"),
                    Some(t("It opens in your browser, ready to print", "Se abre en tu navegador, listo para imprimir")),
                    Switch::new("rcpt-after").checked(s.receipt_after_payment).on_click(cx.listener(|this, checked: &bool, w, cx| {
                        let v = *checked;
                        this.update_settings(|s| s.receipt_after_payment = v, w, cx)
                    })),
                ))
                .child(row(
                    &p,
                    t("Open the loan receipt after each new loan", "Abrir el recibo del préstamo al crear cada préstamo"),
                    Some(t(
                        "Amount, rate, the installment schedule and signature lines for the client",
                        "Monto, tasa, el calendario de cuotas y líneas de firma para el cliente",
                    )),
                    Switch::new("rcpt-loan").checked(s.receipt_after_loan).on_click(cx.listener(|this, checked: &bool, w, cx| {
                        let v = *checked;
                        this.update_settings(|s| s.receipt_after_loan = v, w, cx)
                    })),
                ))
            })
            .child(row(
                &p,
                t("This PC's paper", "Papel de esta PC"),
                Some(t(
                    "Letter, or the roll of a receipt printer. Rolls always print the next payment; loan receipts stay on Letter.",
                    "Carta, o el rollo de una impresora de recibos. En rollo siempre sale el próximo pago; los recibos de préstamo siguen en carta.",
                )),
                sheet::choice_inline(
                    Segmented::pick("rcpt-paper", paper_opts.iter().copied(), s.receipt_paper, cx, |app, v, w, cx| {
                        app.update_settings(|s| s.receipt_paper = v, w, cx)
                    }),
                    &p,
                ),
            ))
            .when_some(receipt_pages, |d, pages| d.child(pages))
            .child(row(
                &p,
                t("Receipts folder", "Carpeta de recibos"),
                Some(t("Every receipt is also saved here", "Cada recibo también se guarda aquí")),
                sheet::beside_field(Button::new("open-receipts"), &p).ghost().icon(IconName::FolderOpen).label(t("Open folder", "Abrir carpeta")).on_click(
                    cx.listener(move |this, _, w, cx| {
                        let _ = std::fs::create_dir_all(&receipts_dir);
                        this.open_path(receipts_dir.clone(), false, w, cx);
                    }),
                ),
            ));

        let dashboard = v_flex()
            .gap(px(space::L))
            .child(row(
                &p,
                t("Default chart range", "Rango del gráfico"),
                None,
                Segmented::pick("range-set", range_opts.iter().copied(), s.chart_range, cx, |app, v, w, cx| {
                    app.update_settings(|s| s.chart_range = v, w, cx)
                }),
            ))
            .child(row(
                &p,
                t("Show capital invested line", "Mostrar línea de capital invertido"),
                Some(t("A dashed reference line on portfolio charts", "Una línea punteada de referencia en los gráficos")),
                Switch::new("show-ref").checked(s.show_interest_line).on_click(cx.listener(|this, checked: &bool, w, cx| {
                    let v = *checked;
                    this.update_settings(|s| s.show_interest_line = v, w, cx)
                })),
            ))
            .child(row(
                &p,
                t("Theme", "Tema"),
                None,
                Segmented::pick("theme", theme_opts.iter().copied(), s.theme, cx, |app, v, w, cx| {
                    app.update_settings(|s| s.theme = v, w, cx)
                }),
            ));

        let path_text = db_path.display().to_string();
        let data = v_flex()
            .gap(px(space::L))
            .child(row(
                &p,
                t("Database location", "Ubicación de la base de datos"),
                None,
                sheet::beside_field(Button::new("open-folder"), &p)
                    .ghost()
                    .icon(IconName::FolderOpen)
                    .label(t("Show in Explorer", "Mostrar en el Explorador"))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if let Some(db) = &db_file {
                            this.open_path(db.clone(), true, w, cx);
                        }
                    })),
            ))
            .child(
                div()
                    .px(px(space::M))
                    .py(px(space::S + 2.))
                    .rounded(px(RADIUS_CONTROL))
                    .bg(p.raised)
                    .typeset(text::CAPTION)
                    .text_color(p.muted)
                    .child(sel(path_text)),
            )
            .child(row(
                &p,
                t("Back up", "Copia de seguridad"),
                Some(t(
                    "A copy is saved in the backups folder every day; the newest 7 are kept. Make one yourself any time.",
                    "Cada día se guarda una copia en la carpeta de copias; se guardan las 7 más recientes. Haz una tú cuando quieras.",
                )),
                h_flex()
                    .gap(px(space::S))
                    .child(
                        sheet::beside_field(Button::new("backup-folder"), &p)
                            .ghost()
                            .label(t("Save in backups folder", "Guardar en la carpeta de copias"))
                            .tooltip(t(
                                "No window: saves straight into the app's backups folder",
                                "Sin ventana: se guarda directo en la carpeta de copias",
                            ))
                            .on_click(cx.listener(|this, _, w, cx| this.backup_to_folder(None, w, cx))),
                    )
                    .child(
                        sheet::beside_field(Button::new("backup"), &p)
                            .icon(IconName::DatabaseBackup)
                            .label(t("Back up to…", "Copiar en…"))
                            .on_click(cx.listener(|this, _, w, cx| this.backup_now(&crate::app::BackupNow, w, cx))),
                    ),
            ))
            .child(row(
                &p,
                t("Restore", "Restaurar"),
                Some(t("The backup is checked first and a safety copy is kept", "La copia se verifica primero y se guarda un respaldo")),
                sheet::beside_field(Button::new("restore"), &p)
                    .icon(IconName::ArchiveRestore)
                    .label(t("Restore from a file…", "Restaurar un archivo…"))
                    .on_click(cx.listener(|this, _, w, cx| this.choose_restore(w, cx))),
            ))
            .when(!backups.is_empty(), |d| {
                d.child(
                    v_flex()
                        .gap(px(2.))
                        .child(
                            div()
                                .typeset(text::CAPTION)
                                .text_color(p.muted)
                                .child(t("Backups in the backups folder", "Copias en la carpeta de copias")),
                        )
                        .children(backups.iter().take(2).enumerate().map(|(i, (path, when))| {
                            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            let when = chrono::DateTime::<chrono::Local>::from(*when).format("%Y-%m-%d %H:%M").to_string();
                            let path = path.clone();
                            h_flex()
                                .justify_between()
                                .gap(px(space::M))
                                .min_h(px(space::XXL))
                                .child(div().min_w_0().truncate().typeset(text::CAPTION).text_color(p.text).child(name))
                                .child(
                                    h_flex()
                                        .gap(px(space::M))
                                        .flex_none()
                                        .child(div().typeset(text::CAPTION).font_features(tabular()).text_color(p.faint).child(when))
                                        .child(
                                            sheet::beside_field(Button::new(("restore-file", i)), &p)
                                                .ghost()
                                                .small()
                                                .label(t("Restore", "Restaurar"))
                                                .on_click(cx.listener(move |this, _, w, cx| this.restore_file(path.clone(), w, cx))),
                                        ),
                                )
                        })),
                )
            })
            .child(row(
                &p,
                t("Export", "Exportar"),
                Some(t(
                    "Clients, loans, installments, payments, fees and capital as CSV",
                    "Clientes, préstamos, cuotas, pagos, cargos y capital en CSV",
                )),
                sheet::beside_field(Button::new("export"), &p)
                    .icon(IconName::FileSpreadsheet)
                    .label(t("Export CSV", "Exportar CSV"))
                    .on_click(cx.listener(|this, _, w, cx| this.choose_export(w, cx))),
            ))
            .child(row(
                &p,
                t("Reset all data", "Borrar todos los datos"),
                Some(t(
                    "Deletes clients, loans, payments and money movements to start clean. A copy is saved first.",
                    "Borra clientes, préstamos, pagos y movimientos para empezar de cero. Antes se guarda una copia.",
                )),
                sheet::beside_field(Button::new("reset-data"), &p)
                    .danger_ghost()
                    .icon(IconName::Trash)
                    .label(t("Reset…", "Borrar…"))
                    .on_click(cx.listener(|this, _, w, cx| this.open_reset_form(w, cx))),
            ));

        let checks = facts.checks.clone();
        let windows = facts.windows.clone();
        let log_dir = crate::diagnostics::log_dir();
        let diagnostics = v_flex()
            .gap(px(space::M))
            .child(row(
                &p,
                t("Windows", "Windows"),
                None,
                div().text_color(p.muted).child(sel(windows.unwrap_or_else(|| t("Unknown", "Desconocido").into()))),
            ))
            .children(checks.into_iter().map(|c| {
                let ok = c.result.is_ok();
                let status = match &c.result {
                    Ok(()) => t("Can be written", "Se puede escribir").to_string(),
                    Err(e) => crate::tr!("Can't be written: {e}", "No se puede escribir: {e}"),
                };
                h_flex()
                    .justify_between()
                    .gap(px(space::L))
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(div().typeset(text::BODY_STRONG).child(c.label))
                            .child(div().typeset(text::CAPTION).text_color(p.muted).truncate().child(sel(c.path.display().to_string()))),
                    )
                    .child(
                        h_flex()
                            .flex_none()
                            .gap(px(6.))
                            .child(icon(
                                if ok { IconName::CircleCheck } else { IconName::CircleAlert },
                                if ok { p.positive } else { p.negative },
                                14.,
                            ))
                            .child(div().typeset(text::CAPTION).text_color(if ok { p.muted } else { p.negative }).child(status)),
                    )
            }))
            .child(row(
                &p,
                t("Log file", "Archivo de registro"),
                Some(t(
                    "Records problems such as a file window that couldn't open. It never contains names or amounts.",
                    "Registra problemas como una ventana de archivos que no se pudo abrir. Nunca contiene nombres ni montos.",
                )),
                sheet::beside_field(Button::new("open-logs"), &p)
                    .ghost()
                    .icon(IconName::FolderOpen)
                    .label(t("Open folder", "Abrir carpeta"))
                    .on_click(cx.listener(move |this, _, w, cx| match &log_dir {
                        Some(d) if d.exists() => this.open_path(d.clone(), false, w, cx),
                        _ => this.notify_error(
                            t(
                                "There is no log yet: it is written by the installed app.",
                                "Aún no hay registro: lo escribe la app instalada.",
                            ),
                            w,
                            cx,
                        ),
                    })),
            ));

        let link = |id: &'static str, label: &'static str, url: &'static str| {
            Button::new(id).small().label(label).on_click(cx.listener(move |this, _, w, cx| this.browse(url, w, cx)))
        };
        let about = v_flex()
            .gap(px(space::S))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(space::M))
                    .child(div().typeset(text::HEADING).child(sel({
                        let (app, by) = (crate::APP_NAME, crate::DEVELOPER);
                        tr!("{app}, by {by}", "{app}, por {by}")
                    })))
                    .child(div().text_color(p.muted).font_features(tabular()).child(format!(
                        "{} {}",
                        t("Version", "Versión"),
                        env!("CARGO_PKG_VERSION")
                    ))),
            )
            // Updates: check now and this version's notes (owner 2026-11-11).
            .child(div().pt(px(space::S)).typeset(text::LABEL).child(t("Updates", "Actualizaciones")))
            .child({
                use crate::app::update::Manual;
                let (line, color) = match (&self.updates.available, self.updates.manual) {
                    (Some(r), _) => {
                        let v = r.version.clone();
                        (tr!("Version {v} is ready to install.", "La versión {v} está lista para instalar."), p.text)
                    }
                    (None, Some(Manual::Checking)) => {
                        (t("Checking for a newer version…", "Buscando una versión más nueva…").to_string(), p.muted)
                    }
                    (None, Some(Manual::UpToDate)) => (
                        t("You're up to date: this is the newest version.", "Estás al día: esta es la versión más nueva.").to_string(),
                        p.positive,
                    ),
                    (None, Some(Manual::Offline)) => (
                        t(
                            "You're offline. Connect to the internet to check for updates.",
                            "Estás sin conexión. Conéctate a internet para buscar actualizaciones.",
                        )
                        .to_string(),
                        p.muted,
                    ),
                    (None, Some(Manual::Failed)) => (
                        t(
                            "Couldn't check right now. Try again in a few minutes.",
                            "No se pudo revisar ahora. Inténtalo de nuevo en unos minutos.",
                        )
                        .to_string(),
                        p.muted,
                    ),
                    (None, None) => (
                        t(
                            "Acervus also checks by itself every few hours while you're online.",
                            "Acervus también revisa por sí solo cada pocas horas mientras estás en línea.",
                        )
                        .to_string(),
                        p.muted,
                    ),
                };
                div().text_color(color).child(line)
            })
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(space::S))
                    .pt(px(space::XS))
                    .child(if self.updates.available.is_some() {
                        Button::new("about-update")
                            .small()
                            .primary()
                            .icon(IconName::CloudUpload)
                            .label(t("See what's new and update", "Ver novedades y actualizar"))
                            .on_click(cx.listener(|this, _, w, cx| this.open_update(w, cx)))
                    } else {
                        Button::new("about-check")
                            .small()
                            .icon(IconName::RefreshCw)
                            .label(t("Check for updates", "Buscar actualizaciones"))
                            .loading(self.updates.manual == Some(crate::app::update::Manual::Checking))
                            .on_click(cx.listener(|this, _, w, cx| this.check_update_now(w, cx)))
                    })
                    .child(
                        Button::new("about-notes")
                            .small()
                            .icon(IconName::FileText)
                            .label(t("See the latest release notes", "Ver las notas de la versión"))
                            .on_click(cx.listener(|this, _, w, cx| this.open_release_notes(w, cx))),
                    ),
            )
            // Support / Contact us: where to get help (owner 2026-11-11).
            .child(div().pt(px(space::S)).typeset(text::LABEL).child(t("Support / Contact us", "Soporte / Contáctanos")))
            .child(div().text_color(p.muted).child(t(
                "Questions, a problem or an idea? Write to us and we'll help.",
                "¿Preguntas, un problema o una idea? Escríbenos y te ayudamos.",
            )))
            .child(
                h_flex()
                    .gap(px(6.))
                    .text_color(p.muted)
                    .child(t("Email:", "Correo:"))
                    .child(div().text_color(p.text).child(sel(crate::SUPPORT_EMAIL))),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(space::S))
                    .pt(px(space::XS))
                    .child(
                        Button::new("about-email")
                            .small()
                            .primary()
                            .icon(IconName::Mail)
                            .label(t("Email us", "Escríbenos"))
                            .on_click(cx.listener(|this, _, w, cx| this.email_support(w, cx))),
                    )
                    // Copy too: some PCs have no mail app set up.
                    .child(Button::new("about-mail").small().icon(IconName::Copy).label(t("Copy email", "Copiar correo")).on_click(
                        cx.listener(|this, _, w, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(crate::SUPPORT_EMAIL.to_string()));
                            this.notify_success(t("Email address copied", "Correo copiado"), w, cx);
                        }),
                    ))
                    .child(
                        Button::new("about-help")
                            .small()
                            .icon(IconName::BookOpen)
                            .label(t("How Acervus works", "Cómo funciona Acervus"))
                            .on_click(cx.listener(|this, _, w, cx| this.open_help(w, cx))),
                    )
                    .child(
                        Button::new("about-tour")
                            .small()
                            .icon(IconName::Compass)
                            .label(t("Replay the tour", "Repetir el recorrido"))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.settings_panel = None;
                                this.start_tour(w, cx);
                            })),
                    )
                    .child(link("about-terms", t("Terms of Service", "Términos de servicio"), crate::TERMS_URL))
                    .child(link("about-privacy", t("Privacy Policy", "Política de privacidad"), crate::PRIVACY_URL)),
            )
            .child(div().typeset(text::CAPTION).text_color(p.faint).child(t(
                "Supported on Windows 10 (version 1809 or later) and Windows 11, 64-bit.",
                "Compatible con Windows 10 (versión 1809 o posterior) y Windows 11, de 64 bits.",
            )));

        let sync = self.sync_settings(&p, cx);
        let privacy = v_flex()
            .gap(px(space::M))
            .child(
                h_flex()
                    .gap(px(space::S))
                    .child(icon(IconName::ShieldCheck, p.positive, 16.))
                    .child(div().typeset(text::BODY_STRONG).child(t("Offline and private", "Sin internet y privado"))),
            )
            .child(div().text_color(p.muted).child(t(
                "Without signing in, the app makes no network requests, sends no telemetry and needs no account. Signed in, it talks only to the Acervus Finance cloud, to keep the business you chose in step. It never sends telemetry.",
                "Sin iniciar sesión, la app no usa internet, no envía datos y no necesita cuenta. Con sesión iniciada, solo se comunica con la nube de Acervus Finance para mantener al día el negocio que elegiste. Nunca envía datos de uso.",
            )))
            .child(div().text_color(p.muted).child(t(
                "The database is not encrypted by the app. Protect it with Windows BitLocker or device encryption, and keep backups somewhere safe.",
                "La app no cifra la base de datos. Protégela con BitLocker o el cifrado del dispositivo y guarda las copias en un lugar seguro.",
            )))
            .child(div().text_color(p.muted).child(t(
                "Client photos, which may show an ID, are kept in the database, so backups include them: treat backups as private as the photos. Photos are never printed on receipts, exported to CSV or written to the log.",
                "Las fotos de los clientes, que pueden mostrar una identificación, se guardan en la base de datos, así que las copias las incluyen: trátalas con la misma privacidad. Las fotos nunca se imprimen en recibos, se exportan a CSV ni se escriben en el registro.",
            )));

        let keys = [
            (t("Record payment", "Registrar pago"), "Ctrl P"),
            (t("New loan", "Nuevo préstamo"), "Ctrl L"),
            (t("New client", "Nuevo cliente"), "Ctrl N"),
            (t("New record", "Nuevo registro"), "Ctrl E"),
            (t("Search", "Buscar"), "Ctrl F"),
            (t("Back up", "Copia de seguridad"), "Ctrl S"),
            (t("Toggle sidebar", "Mostrar u ocultar menú"), "Ctrl B"),
            (t("Go to sections", "Ir a las secciones"), "Ctrl 1 – 6"),
            (t("Back", "Atrás"), "Alt ←"),
        ];
        let shortcuts = v_flex().gap(px(2.)).children(keys.iter().map(|(a, k)| {
            h_flex()
                .justify_between()
                .gap(px(space::M))
                .min_h(px(30.))
                .child(div().text_color(p.muted).child(a.to_string()))
                .child(kbd(&p, k))
        }));

        // Cloud sync on the page; everything else behind a row that opens
        // it in a popup.
        let today_panels = [
            SettingsPanel::Business,
            SettingsPanel::Receipts,
            SettingsPanel::WhatsApp,
            SettingsPanel::Team,
            SettingsPanel::Appearance,
            SettingsPanel::Formats,
            SettingsPanel::Lending,
            SettingsPanel::Data,
            SettingsPanel::Privacy,
            SettingsPanel::Keyboard,
            SettingsPanel::About,
        ];
        // The native page: the web's rows with Account, Appearance on top (S-1 to S-3).
        let panels: Vec<SettingsPanel> = if p.preview { super::settings_next::PANELS } else { today_panels }
            .into_iter()
            // Lending defaults are the business's: the Owner and Admins. Everyone keeps
            // Regional formats for this PC's language.
            .filter(|x| manage || (*x != SettingsPanel::Lending && *x != SettingsPanel::WhatsApp))
            // The team lives in the cloud: only for a business this PC follows.
            .filter(|x| *x != SettingsPanel::Team || (self.can(Need::TeamCollectors) && self.is_linked()))
            .collect();
        if self.settings_panel == Some(SettingsPanel::Business) {
            self.load_support(window, cx);
        }
        if self.settings_panel != Some(SettingsPanel::Team) {
            self.team_view = None;
        } else if self.team_view.is_none() {
            let app = cx.entity().downgrade();
            let (business, me) = self.cloud_copy().map_or((None, String::new()), |s| (Some(s.business.id.clone()), s.me.user_id.clone()));
            // From the Team section: straight to that person's page.
            let wanted = self.crew.wanted.take();
            self.team_view = Some(cx.new(|cx| crate::ui::screens::team::TeamView::new(app, business, me, wanted, window, cx)));
        }
        let team = self.team_view.clone();
        let account = (p.preview && self.settings_panel == Some(SettingsPanel::Account)).then(|| self.account_panel_next(&p, cx));
        // Which way the popup's content slides: deeper pages come in from
        // the right, going back from the left.
        let shown = self.settings_panel.filter(|x| panels.contains(x)).map(|which| {
            let page = match which {
                SettingsPanel::Receipts => self.settings_page.map(|x| format!("{x:?}")),
                SettingsPanel::Team => team.as_ref().and_then(|v| v.read(cx).person_title()).map(|s| s.to_string()),
                _ => None,
            };
            (format!("{which:?}/{}", page.clone().unwrap_or_default()), u8::from(page.is_some()))
        });
        let slide_key = shown.as_ref().map(|(k, _)| k.clone()).unwrap_or_default();
        let dir = self.motion.settings_slide(shown);
        let popup = self.settings_panel.filter(|x| panels.contains(x)).map(|which| {
            let page: Option<SharedString> = match which {
                SettingsPanel::Receipts => self.settings_page.map(|x| x.title().into()),
                SettingsPanel::Team => team.as_ref().and_then(|v| v.read(cx).person_title()),
                _ => None,
            };
            let body = match which {
                SettingsPanel::Business => business.into_any_element(),
                SettingsPanel::Team => team.clone().map_or_else(|| div().into_any_element(), IntoElement::into_any_element),
                SettingsPanel::Receipts => match self.settings_page {
                    Some(SettingsPage::ReceiptLook) => receipt_look.into_any_element(),
                    Some(SettingsPage::ReceiptParts) => receipt_parts.into_any_element(),
                    None => receipts.into_any_element(),
                },
                SettingsPanel::Appearance => dashboard.into_any_element(),
                SettingsPanel::Formats => general.into_any_element(),
                SettingsPanel::Lending => lending.into_any_element(),
                SettingsPanel::WhatsApp => whatsapp.into_any_element(),
                SettingsPanel::Data => v_flex()
                    .gap(px(space::L))
                    .child(data)
                    .child(subhead(&p, t("Diagnostics", "Diagnóstico")))
                    .child(div().typeset(text::CAPTION).text_color(p.muted).child(t(
                        "What to check when something doesn't work on a computer",
                        "Qué revisar si algo no funciona en una computadora",
                    )))
                    .child(diagnostics)
                    .into_any_element(),
                SettingsPanel::Privacy => privacy.into_any_element(),
                SettingsPanel::Keyboard => shortcuts.into_any_element(),
                SettingsPanel::About => about.into_any_element(),
                SettingsPanel::Account => account.unwrap_or_else(|| div().into_any_element()),
            };
            let body = crate::ui::kit::motion::slide(body, SharedString::from(format!("settings-body-{slide_key}")), dir);
            self.settings_popup(&p, which, page, body, window, cx)
        });
        if p.preview {
            return (self.settings_page_next(&p, &panels, sync, w, cx), popup);
        }
        let page = v_flex()
            .w_full()
            .gap(px(w.gap()))
            .child(
                page_header(
                    &p,
                    t("Settings", "Configuración"),
                    Some(t("Changes are saved right away.", "Los cambios se guardan al instante.").into_any_element()),
                    vec![],
                )
                .pb_0(),
            )
            .child(section(
                &p,
                t("Cloud sync", "Sincronización en la nube"),
                t("Your business on this PC and the phone app", "Tu negocio en esta PC y en la app del teléfono"),
                sync,
            ))
            .child(subhead(&p, t("Preferences and configuration", "Preferencias y configuración")))
            .child(self.category_rows(&p, &panels, w, cx))
            .into_any_element();
        (page, popup)
    }
}
