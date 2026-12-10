//! The bell, and the face at the rail's foot whose ring shows how the app is
//! doing, most serious first, opening the profile panel (Visual Evolution
//! P1-6, the web's item 9): who is signed in, Sync with what needs a look,
//! Help, Reports, the businesses, Back up database, the tour, Sign out, and a
//! bar with New business, light/dark and Settings. Every row opens what it
//! opened before; nothing here keeps state of its own but `account_open`
//! and the panel's focus.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::cloud::SyncStatus;
use super::{Route, VzApp};
use crate::i18n::t;
use crate::services::settings::ThemePref;
use crate::sync::wire::{Need, Role};
use crate::tr;
use crate::ui::components::icon;
use crate::ui::kit::{Badge, BadgeTone, Button, StatusAvatar};
use crate::ui::screens::role_label;
use crate::ui::theme::{Palette, Typeset as _, palette, text};
use crate::ui::web_icon::web_icon;

/// How serious, most serious first: 3 act now, 2 have a look, 1 all good,
/// 0 still checking.
pub(crate) type Severity = u8;

/// What a reason's button does.
#[derive(Clone, Copy)]
enum Fix {
    Settings,
    Payments,
    Update,
    Backup,
}

pub(crate) struct Reason {
    sev: Severity,
    pub(crate) text: String,
    fix: Option<(&'static str, Fix)>,
}

/// A backup older than this needs a look.
const BACKUP_DAYS: i64 = 7;

impl VzApp {
    /// The app's state from real conditions only: sync, this version, the
    /// backups (admins, who can make one), collector payments to confirm
    /// (office staff). New messages are left out; the bell counts them.
    pub(crate) fn app_status(&self) -> (Severity, Vec<Reason>) {
        let mut out = Vec::new();
        let admin = self.can(Need::Books);
        match self.sync_status() {
            None | Some(SyncStatus::NotLinked) => return (0, out),
            Some(SyncStatus::UpdateRequired) => out.push(Reason {
                sev: 3,
                text: t("This version is too old to sync", "Esta versión es muy vieja para sincronizar").into(),
                fix: Some((t("Update", "Actualizar"), Fix::Update)),
            }),
            Some(SyncStatus::NeedsReview(n)) => out.push(Reason {
                sev: 3,
                text: tr!("{n} change(s) were refused by the cloud", "La nube rechazó {n} cambio(s)"),
                fix: Some((t("Review", "Revisar"), Fix::Settings)),
            }),
            Some(SyncStatus::Offline(0)) => out.push(Reason { sev: 2, text: t("Offline", "Sin conexión").into(), fix: None }),
            Some(SyncStatus::Offline(n)) => out.push(Reason {
                sev: 2,
                text: tr!("Offline: {n} change(s) wait to be sent", "Sin conexión: {n} cambio(s) esperan"),
                fix: None,
            }),
            Some(SyncStatus::Synced | SyncStatus::Sending(_)) => {}
        }
        if admin {
            if let Some(e) = self.cloud.as_ref().and_then(|c| c.drive.error.clone()) {
                out.push(Reason { sev: 3, text: e, fix: Some((t("Open", "Abrir"), Fix::Settings)) });
            } else if let Some(notice) = self.drive_notice() {
                // Drive backups on before encryption wait for a recovery key
                // without failing, so nothing else would say they stopped.
                out.push(Reason { sev: 3, text: notice.into(), fix: Some((t("Open", "Abrir"), Fix::Settings)) });
            }
            let old = match &self.settings().last_backup_at {
                None => Some(t("Not backed up yet", "Sin copia de seguridad").to_string()),
                Some(when) => chrono::NaiveDateTime::parse_from_str(when, "%Y-%m-%d %H:%M").ok().and_then(|at| {
                    let days = (chrono::Local::now().naive_local() - at).num_days();
                    (days >= BACKUP_DAYS).then(|| tr!("Not backed up in {days} days", "Sin copia en {days} días"))
                }),
            };
            if let Some(text) = old {
                out.push(Reason { sev: 2, text, fix: Some((t("Back up", "Copiar"), Fix::Backup)) });
            }
        }
        // Only for those who can confirm them (Owner, Admin, Manager), like the bell.
        {
            let n = self.waiting_to_confirm();
            if n > 0 {
                out.push(Reason {
                    sev: 2,
                    text: tr!("{n} collector payment(s) to confirm", "{n} pago(s) de cobradores por confirmar"),
                    fix: Some((t("Open", "Abrir"), Fix::Payments)),
                });
            }
        }
        if let Some(r) = &self.updates.available {
            let v = &r.version;
            out.push(Reason {
                sev: 2,
                text: tr!("Version {v} is ready", "La versión {v} está lista"),
                fix: Some((t("See what's new", "Novedades"), Fix::Update)),
            });
        }
        out.sort_by_key(|r| std::cmp::Reverse(r.sev));
        (out.first().map_or(1, |r| r.sev), out)
    }

    /// What the ring says, most serious first, for tests.
    #[cfg(test)]
    pub(super) fn status_lines(&self) -> (Severity, Vec<String>) {
        self.begin_frame();
        let (sev, reasons) = self.app_status();
        (sev, reasons.into_iter().map(|r| r.text).collect())
    }

    fn ring_color(p: &Palette, sev: Severity) -> Hsla {
        match sev {
            3 => p.negative,
            2 => p.warning,
            1 => p.info,
            _ => p.faint,
        }
    }

    fn initials(&self) -> String {
        let (name, email) = self.who();
        super::initials_of(&name, if email.is_empty() { "?" } else { &email })
    }

    fn role_badge(role: Option<Role>) -> IconName {
        match role {
            None => IconName::ShieldCheck,
            Some(r) => crate::ui::screens::role_icon(r),
        }
    }

    fn run_fix(&mut self, fix: Fix, window: &mut Window, cx: &mut Context<Self>) {
        self.account_open = false;
        match fix {
            Fix::Settings => self.navigate(Route::Settings, window, cx),
            Fix::Payments => self.navigate(Route::Payments, window, cx),
            Fix::Update => self.open_update(window, cx),
            Fix::Backup => self.backup_now(&super::BackupNow, window, cx),
        }
        cx.notify();
    }

    /// Collector payments waiting for an admin (none for collectors).
    pub(crate) fn waiting_to_confirm(&self) -> usize {
        if !self.can(Need::PaymentsConfirm) {
            return 0;
        }
        self.cloud_copy().map_or(0, |s| s.waiting().count())
    }

    pub(crate) fn unread_messages(&self) -> usize {
        self.messages().iter().filter(|m| m.read_at.is_none()).count()
    }

    /// The bell: messages from the business, with a blue count of new ones.
    pub(crate) fn bell_button(&self, h: crate::ui::theme::HeroColors, size: Option<f32>, cx: &mut Context<Self>) -> Option<AnyElement> {
        let face = size.unwrap_or(36.);
        let unread = self.unread_messages();
        // More unread than before: the bell swings for 0.8 s and its count
        // pops (the web's `.bell.ring`; P1-8b 5A). Not at launch, not with
        // reduced motion.
        let rings = self.cloud.as_ref().map(|c| c.bell_rings).filter(|n| *n > 0 && !cx.reduce_motion());
        let bell = icon(IconName::Bell, h.ink, 15.);
        let bell = match rings {
            Some(n) => bell
                .with_animation(
                    ElementId::NamedChild(std::sync::Arc::new("bell-swing".into()), n.to_string().into()),
                    Animation::new(std::time::Duration::from_millis(800)),
                    |i, t| i.rotate(radians(crate::ui::kit::motion::swing(t))),
                )
                .into_any_element(),
            None => bell.into_any_element(),
        };
        let badge = |d: Div| -> AnyElement {
            let b = d.child(Badge::new(unread, BadgeTone::Info));
            match rings {
                Some(n) => b
                    .with_animation(
                        ElementId::NamedChild(std::sync::Arc::new("bell-pop".into()), n.to_string().into()),
                        crate::ui::kit::motion::arrival(std::time::Duration::from_millis(120)),
                        |d, t| d.opacity(t.clamp(0.0, 1.0)).mt(px(4. * (1.0 - t))),
                    )
                    .into_any_element(),
                None => b.into_any_element(),
            }
        };
        self.is_linked().then(|| {
            let tip =
                if unread > 0 { tr!("Messages, {unread} new", "Mensajes, {unread} nuevos") } else { t("Messages", "Mensajes").to_string() };
            h_flex()
                .id("bell-head")
                .flex_none()
                .h(px(face))
                .min_w(px(face))
                .px(px(if size.is_some() { 8. } else { 10. }))
                .gap(px(6.))
                .justify_center()
                .rounded_full()
                .bg(h.glass)
                .border_1()
                .border_color(h.glass_edge)
                .cursor_pointer()
                .hover(|d| d.bg(h.glass_hover))
                .relative()
                .child(bell)
                // New messages: a blue badge on the bell's corner.
                .when(unread > 0, |d| d.child(badge(div().absolute().top(px(-3.)).right(px(-3.)))))
                // A 44px area to click around the bell (P1-7, 6A).
                .child(
                    crate::ui::kit::interact::reach("bell-head-reach", face, face)
                        .cursor_pointer()
                        .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx))
                        .on_click(cx.listener(|this, _, w, cx| this.open_messages(w, cx))),
                )
                .into_any_element()
        })
    }

    /// The face at the rail's foot: its ring says how the app is doing; a
    /// click opens the profile panel.
    pub(crate) fn rail_account(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let (sev, reasons) = self.app_status();
        let role = self.role();
        let why = if reasons.is_empty() {
            self.headline(sev).to_string()
        } else {
            reasons.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" · ")
        };
        let who = role.map(role_label).unwrap_or_default();
        let avatar = StatusAvatar::new("account", self.initials(), Self::ring_color(&p, sev), Self::role_badge(role))
            .photo(self.own_photo())
            .tooltip(format!("{who} · {why}"))
            .on_click(cx.listener(|this, _, w, cx| {
                if this.account_open {
                    this.account_open = false;
                } else {
                    this.open_account(w, cx);
                }
                cx.notify();
            }));
        div().relative().flex_none().child(avatar).into_any_element()
    }

    /// Opens the profile panel with the focus in it, so Escape closes it.
    pub(crate) fn open_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.account_focus = Some(focus);
        self.account_open = true;
        cx.notify();
    }

    pub(crate) fn headline(&self, sev: Severity) -> &'static str {
        match sev {
            3 => t("Needs your attention", "Necesita tu atención"),
            2 => t("Something needs a look", "Algo necesita revisión"),
            1 => t("Everything is up to date", "Todo está al día"),
            _ => t("Checking…", "Comprobando…"),
        }
    }

    /// The profile panel (the web's item 9, src/ui/profile-panel.tsx; Visual
    /// Evolution P1-6, the owner's 1A 2A 3A): the drawers' glass from the
    /// rail, the whole window faded behind it. Who you are; Sync with any
    /// problems under it, Help and Reports; the businesses; this app's own
    /// things (Back up database, the tour, Sign out with the version); and a
    /// floating bar with New business, light/dark and Settings.
    pub(crate) fn render_profile_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::ui::kit::{DrawerSide, GlassDrawer};
        if !self.account_open {
            // Closed: the app takes the keys back.
            if let Some(f) = self.account_focus.take()
                && f.is_focused(window)
            {
                window.focus(&self.focus, cx);
            }
            return None;
        }
        let p = palette(cx);
        let (sev, reasons) = self.app_status();
        let width = f32::from(window.viewport_size().width).min(560.);
        let app = cx.entity().downgrade();
        let list = v_flex()
            .id("pp-in")
            .absolute()
            .inset_0()
            .overflow_y_scroll()
            .gap(px(18.))
            // Clear of the rail it covers, the fading edge and the bar.
            .pt(px(26.))
            .pl(px(122.))
            .pr(px(96.))
            .pb(px(130.))
            .child(self.panel_who(&p, sev, cx))
            .child(self.panel_big(&p, sev, reasons, cx))
            .children({
                let items = self.business_items(|this| this.account_open = false, false, cx);
                (!items.is_empty()).then(|| panel_group(&p, t("Businesses", "Negocios")).children(items))
            })
            .child(panel_group(&p, t("This app", "Esta app")).children(self.panel_this_app(&p, cx)));
        let drawer = GlassDrawer::new("profile-panel", DrawerSide::Left, width, move |_, cx| {
            let _ = app.update(cx, |this, cx| {
                this.account_open = false;
                cx.notify();
            });
        })
        .when_some(self.account_focus.clone(), |d, f| d.focus(f))
        .child(list)
        .child(self.panel_dock(&p, cx));
        Some(drawer.into_any_element())
    }

    /// Who you are: the face with its ring, the name, the role and Edit
    /// profile, and Close.
    fn panel_who(&self, p: &Palette, sev: Severity, cx: &mut Context<Self>) -> Div {
        let role = self.role();
        let (name, email) = self.who();
        let hair = p.glass().hair;
        h_flex()
            .gap(px(14.))
            .child(
                StatusAvatar::new("account-big", self.initials(), Self::ring_color(p, sev), Self::role_badge(role)).photo(self.own_photo()),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().typeset(text::SHEET_TITLE).truncate().child(if name.is_empty() { email } else { name }))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .typeset(text::BODY)
                            .text_color(p.muted)
                            .children(role.map(|r| format!("{} · ", role_label(r))))
                            .child(
                                div()
                                    .id("acct-edit-profile")
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text)
                                    .cursor_pointer()
                                    .hover(|d| d.underline())
                                    .child(t("Edit profile", "Editar perfil"))
                                    .on_click(cx.listener(|this, _, w, cx| {
                                        this.account_open = false;
                                        this.open_profile(w, cx);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .id("acct-x")
                    .flex_none()
                    .self_start()
                    .size(px(40.))
                    .rounded_full()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |d| d.bg(hair))
                    .child(web_icon("close", p.muted, 18.))
                    .tooltip(|w, cx| gpui_kit::component::tooltip::Tooltip::new(t("Close", "Cerrar")).build(w, cx))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.account_open = false;
                        cx.notify();
                    })),
            )
    }

    /// The large rows: Sync, how the app is doing beside it and each problem
    /// under it with its button (the web's T A); Help; Reports.
    fn panel_big(&self, p: &Palette, sev: Severity, reasons: Vec<Reason>, cx: &mut Context<Self>) -> Div {
        let dot = |c: Hsla| div().flex_none().size(px(7.)).rounded_full().bg(c);
        let trail = h_flex()
            .ml_auto()
            .gap(px(6.))
            .typeset(text::CAPTION)
            .text_color(p.muted)
            .child(dot(Self::ring_color(p, sev)))
            .child(sync_trail(sev, reasons.len()));
        let sync = panel_row("acct-sync", "sync", t("Sync", "Sincronización"), true, p)
            .child(trail)
            .on_click(cx.listener(|this, _, w, cx| this.open_sync_settings(w, cx)));
        let trouble = (!reasons.is_empty()).then(|| {
            v_flex().ml(px(40.)).mt(px(-4.)).mb(px(8.)).gap(px(2.)).children(reasons.into_iter().enumerate().map(|(i, r)| {
                h_flex()
                    .min_h(px(32.))
                    .gap(px(8.))
                    .typeset(text::BODY)
                    .text_color(p.muted)
                    .child(dot(Self::ring_color(p, r.sev)))
                    .child(div().flex_1().min_w_0().child(r.text))
                    .children(r.fix.map(|(label, fix)| {
                        Button::new(("acct-fix", i as u64))
                            .ghost()
                            .small()
                            .label(label)
                            .on_click(cx.listener(move |this, _, w, cx| this.run_fix(fix, w, cx)))
                    }))
            }))
        });
        let help = panel_row("acct-help", "info", t("Help", "Ayuda"), true, p).on_click(cx.listener(|this, _, w, cx| {
            this.account_open = false;
            this.open_help(w, cx);
        }));
        // Reports: for those who may see the books (2A).
        let reports = self.can_report().then(|| {
            panel_row("acct-reports", "receipt", t("Reports", "Reportes"), true, p).on_click(cx.listener(|this, _, w, cx| {
                this.account_open = false;
                this.open_reports(w, cx);
            }))
        });
        // Change history: everyone but collectors, on a cloud business (1A).
        let history = (self.is_linked() && self.role() != Some(crate::sync::wire::Role::Collector)).then(|| {
            panel_row("acct-history", "history", t("Change history", "Historial de cambios"), true, p).on_click(cx.listener(
                |this, _, w, cx| {
                    this.account_open = false;
                    this.open_history(w, cx);
                },
            ))
        });
        panel_rule(p).child(sync).children(trouble).child(help).children(history).children(reports)
    }

    /// This app's own things: Back up database (those who could before),
    /// the tour, then Sign out with the version beside it.
    fn panel_this_app(&self, p: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let small = |s: String| div().ml_auto().typeset(text::CAPTION).text_color(p.muted).child(s);
        let mut rows = Vec::new();
        if self.can(Need::Books) {
            let when = match &self.settings().last_backup_at {
                Some(when) => tr!("Last backup {when}", "Última copia {when}"),
                None => t("Not backed up yet", "Sin copia de seguridad").to_string(),
            };
            rows.push(
                panel_row("acct-backup", "database", t("Back up database", "Copia de seguridad"), false, p)
                    .child(small(when))
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.account_open = false;
                        this.backup_now(&super::BackupNow, w, cx);
                    }))
                    .into_any_element(),
            );
        }
        rows.push(
            panel_row("acct-tour", "chevron", t("Take the tour", "Hacer el recorrido"), false, p)
                .on_click(cx.listener(|this, _, w, cx| {
                    this.account_open = false;
                    this.start_tour(w, cx);
                }))
                .into_any_element(),
        );
        rows.push(
            panel_row("acct-sign-out", "logout", t("Sign out", "Cerrar sesión"), false, p)
                .text_color(p.muted)
                .child(small(format!("{} {}", t("Version", "Versión"), env!("CARGO_PKG_VERSION"))))
                .on_click(cx.listener(|this, _, w, cx| {
                    this.account_open = false;
                    this.sign_out(w, cx);
                }))
                .into_any_element(),
        );
        rows
    }

    /// The floating bar: New business (online) on the left; light/dark and
    /// Settings on the right (3A).
    fn panel_dock(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let g = p.glass();
        let online = self.cloud.as_ref().is_some_and(|c| c.online);
        let dark = p.dark;
        let tool = |id: &'static str, glyph: &'static str, tip: &'static str| {
            h_flex()
                .id(id)
                .size(px(42.))
                .rounded_full()
                .justify_center()
                .cursor_pointer()
                .hover(move |d| d.bg(g.hair))
                .child(web_icon(glyph, p.text, 19.))
                .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tip).build(w, cx))
        };
        let (glyph, tip) =
            if dark { ("sun", t("Switch to light", "Cambiar a claro")) } else { ("moon", t("Switch to dark", "Cambiar a oscuro")) };
        h_flex()
            .absolute()
            .left(px(104.))
            .right(px(84.))
            .bottom(px(18.))
            .gap(px(12.))
            .children(online.then(|| {
                Button::new("pp-new").primary().icon(IconName::Plus).label(t("New business", "Nuevo negocio")).on_click(cx.listener(
                    |this, _, w, cx| {
                        this.account_open = false;
                        this.open_new_business(w, cx);
                    },
                ))
            }))
            .child(div().flex_1())
            .child(
                h_flex()
                    .h(px(52.))
                    .px(px(5.))
                    .gap(px(2.))
                    .rounded_full()
                    .bg(g.dock)
                    .border_1()
                    .border_color(g.hair)
                    // One tap: light or dark on this PC (System stays in Appearance).
                    .child(tool("pp-theme", glyph, tip).on_click(cx.listener(move |this, _, w, cx| {
                        this.update_settings(|s| s.theme = if dark { ThemePref::Light } else { ThemePref::Dark }, w, cx)
                    })))
                    .child(tool("pp-settings", "settings", t("Settings", "Configuración")).on_click(cx.listener(|this, _, w, cx| {
                        this.account_open = false;
                        this.navigate(Route::Settings, w, cx);
                        cx.notify();
                    }))),
            )
    }

    /// Settings › Data and backups, where cloud sync is.
    pub(crate) fn open_sync_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.account_open = false;
        self.navigate(Route::Settings, window, cx);
        self.settings_panel = Some(crate::ui::screens::settings::SettingsPanel::Data);
        cx.notify();
    }
}

/// The words beside Sync: how serious, in a few words (the web's
/// `syncTrail`; the lines under the row say what each problem is).
fn sync_trail(sev: Severity, problems: usize) -> &'static str {
    match (sev, problems) {
        (3, 1..) => t("Needs your attention", "Necesita tu atención"),
        (_, 1..) => t("Something needs a look", "Algo necesita revisión"),
        (0, _) => t("Checking…", "Comprobando…"),
        _ => t("Up to date", "Al día"),
    }
}

/// A row of the panel (the web's `.pp-row`; `big` for `.pp-big`): its icon
/// and words; the caller adds what goes on the right and the click.
fn panel_row(id: &'static str, glyph: &'static str, title: &str, big: bool, p: &Palette) -> Stateful<Div> {
    let hair = p.glass().hair;
    h_flex()
        .id(id)
        .gap(px(if big { 16. } else { 14. }))
        .min_h(px(if big { 54. } else { 46. }))
        .mx(px(-8.))
        .px(px(8.))
        .rounded(px(12.))
        .cursor_pointer()
        .hover(move |d| d.bg(hair))
        .typeset(if big { text::ROW_BIG } else { text::READING })
        .child(web_icon(glyph, if big { p.text } else { p.muted }, if big { 24. } else { 20. }))
        .child(title.to_string())
}

/// A group under a hairline (the web's `.pp-big`).
fn panel_rule(p: &Palette) -> Div {
    v_flex().pt(px(18.)).border_t_1().border_color(p.glass().hair)
}

/// A group with its heading (the web's `.pp-grp`).
fn panel_group(p: &Palette, title: &str) -> Div {
    panel_rule(p).child(div().mb(px(4.)).typeset(text::HEADING).child(title.to_string()))
}

#[cfg(test)]
mod panel_tests {
    use super::*;
    use ::gpui;
    use core::prelude::v1::test;

    /// The words beside Sync say how serious, as the web's `syncTrail`.
    #[test]
    fn the_sync_trail_names_how_serious() {
        assert_eq!(sync_trail(3, 2), "Needs your attention");
        assert_eq!(sync_trail(2, 1), "Something needs a look");
        assert_eq!(sync_trail(0, 0), "Checking…");
        assert_eq!(sync_trail(1, 0), "Up to date");
    }

    fn panel_state(app: &gpui::Entity<VzApp>, cx: &mut gpui::VisualTestContext) -> (bool, bool) {
        cx.update(|window, cx| {
            let a = app.read(cx);
            (a.account_open, a.focus.is_focused(window))
        })
    }

    /// Escape closes the profile panel, and so does a row that only marks it
    /// closed; either way the app gets the keys back.
    #[gpui::test]
    fn the_profile_panel_closes_and_gives_the_keys_back(cx: &mut gpui::TestAppContext) {
        let (app, cx) = crate::ui::forms::test_app(cx, crate::services::Store::in_memory());
        cx.update(|window, cx| app.update(cx, |a, cx| a.open_account(window, cx)));
        cx.run_until_parked();
        assert_eq!(panel_state(&app, cx), (true, false), "open, with the keys");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(panel_state(&app, cx), (false, true), "Escape");

        cx.update(|window, cx| app.update(cx, |a, cx| a.open_account(window, cx)));
        cx.run_until_parked();
        cx.update(|_, cx| {
            app.update(cx, |a, cx| {
                a.account_open = false;
                cx.notify();
            })
        });
        cx.run_until_parked();
        assert_eq!(panel_state(&app, cx), (false, true), "a row that closes it");
    }

    /// A pick paints at once: the colour theme picked in Appearance and the
    /// panel's light/dark, never the choice before (owner's list, 2026-12-09).
    #[gpui::test]
    fn a_new_look_paints_what_was_picked(cx: &mut gpui::TestAppContext) {
        use crate::services::settings::ColorTheme;
        let (app, cx) = crate::ui::forms::test_app(cx, crate::services::Store::in_memory());
        let painted = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| (crate::ui::theme::palette(cx).color_theme, crate::ui::theme::palette(cx).dark))
        };
        for pick in [ColorTheme::Emerald, ColorTheme::Graphite, ColorTheme::Midnight] {
            cx.update(|window, cx| app.update(cx, |a, cx| a.set_color_theme(pick, window, cx)));
            assert_eq!(painted(cx).0, pick, "{pick:?}");
        }
        cx.update(|window, cx| app.update(cx, |a, cx| a.update_settings(|s| s.theme = ThemePref::Dark, window, cx)));
        assert_eq!(painted(cx), (ColorTheme::Midnight, true), "dark");
        cx.update(|window, cx| app.update(cx, |a, cx| a.update_settings(|s| s.theme = ThemePref::Light, window, cx)));
        assert_eq!(painted(cx), (ColorTheme::Midnight, false), "light");
    }
}
