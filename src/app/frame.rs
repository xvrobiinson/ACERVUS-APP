//! The app's frame (the web's
//! src/ui/side-nav.tsx and side-nav.css at bc2c1d4): a narrow floating deep
//! green rail on the left with the mark, the sections as icons (tooltips, a
//! mint circle with a breathing glow on the open one, badge dots), Help,
//! Settings and the account at its foot; the page beside it. Windows keeps
//! its own title bar and the Reports window (a rail entry of its own).

use std::time::Duration;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Route, VzApp};
use crate::i18n::t;
use crate::sync::wire::Need;
use crate::ui::kit::{Logo, tour_mark};
use crate::ui::theme::{SideColors, palette};
use crate::ui::web_icon::web_icon;

/// The rail: 72 wide, 16 from the window's edges (side-nav.css `.side`).
const RAIL_W: f32 = 72.;
const RAIL_GAP: f32 = 16.;
/// The page starts after the rail: 16 + 72 + 16.
const BESIDE_RAIL: f32 = RAIL_GAP + RAIL_W + RAIL_GAP;

/// Room every page's title row leaves on its right for the page tools
/// (search, Team, the bell: three 36px buttons 8 apart), which sit in that
/// row, level with the title, as on the web's `.topbar`.
pub(crate) const TOOLS_ROOM: f32 = 3. * 36. + 2. * 8.;
/// The tools' distance from the page's top, the same as the title's.
const PAGE_TOP: f32 = 16.;
/// Under this window height the rail keeps only its sections and the
/// profile face: with Help and Settings it needs about 648px (P1-12a). Both
/// stay in the profile panel.
const RAIL_SHORT: f32 = 660.;

/// Whether the rail shows Help and Settings at this window height.
pub(crate) fn rail_has_foot(viewport_height: f32) -> bool {
    viewport_height >= RAIL_SHORT
}

/// The page's space on its right: the same 16 as the rail keeps from the
/// window and from the cards (owner, 2026-11-26: the cards close to the rail,
/// and on big screens no empty band; the content fills the window).
pub(crate) fn hpad(_viewport: f32) -> f32 {
    RAIL_GAP
}

/// The width a screen's content gets beside the rail.
pub(crate) fn content_width(viewport: f32) -> f32 {
    viewport - BESIDE_RAIL - hpad(viewport)
}

/// What a rail link does.
#[derive(Clone, Copy)]
enum Go {
    To(Route),
    Help,
}

struct Link {
    id: &'static str,
    icon: &'static str,
    label: &'static str,
    go: Go,
    /// A dot on the icon: red for late loans, amber for payments to confirm.
    dot: Option<Hsla>,
}

impl VzApp {
    /// A screen inside the frame: the rail, then the page with `content`
    /// (the Overview draws its own header card; on other screens the three
    /// tools sit at the top right, in the title's row: page headers leave
    /// `TOOLS_ROOM` for them) and `banner` (data that failed to load).
    pub(crate) fn render_frame(
        &mut self,
        content: AnyElement,
        banner: Option<impl IntoElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = palette(cx);
        // The title bar takes the page's ground (V-1), asked again only when it changes.
        let tint = (crate::window_frame::rgb_of(p.ground), p.dark);
        if self.title_tint != Some(tint) {
            crate::window_frame::tint_title_bar(window, tint.0, tint.1);
            self.title_tint = Some(tint);
        }
        let status = self.sync_status();
        if status.is_none() {
            // Signed out: nothing waits any more.
            self.motion.sync_was_sending = false;
        }
        if let Some(status) = status {
            use crate::app::SyncStatus;
            // Waiting counts offline too, so coming back online with the
            // changes sent at once still says "up to date" (P1-9a 1A).
            self.note_sync(status.waiting(), status == SyncStatus::Synced, cx);
        }
        let viewport = f32::from(window.viewport_size().width);
        let pad = hpad(viewport);
        let overview = self.route == Route::Overview;
        let tools = (!overview).then(|| {
            let h = palette(cx).hero();
            h_flex()
                .absolute()
                .top(px(PAGE_TOP))
                .right(px(pad))
                .gap(px(8.))
                .children(self.head_tools(h, None, window, cx))
                .into_any_element()
        });
        let sync = self.sync_banner(cx);
        let covering = self.motion.covering;
        let section = self.route.section();
        let screen = crate::ui::kit::motion::rise(content, SharedString::from(format!("screen-{:?}", self.route)), Duration::ZERO);
        let page = div()
            .id(SharedString::from(format!("scroll-{section:?}")))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.page_scroll)
            .child(
                v_flex()
                    .relative()
                    .w_full()
                    .pl(px(BESIDE_RAIL))
                    .pr(px(pad))
                    .pt(px(PAGE_TOP))
                    // Room below so the + never hides the end (side-nav.css).
                    .pb(px(120.))
                    .gap(px(14.))
                    // Beside the tools, never under them.
                    .children(
                        banner.map(|b| div().when(!overview, |d| d.mr(px(TOOLS_ROOM + 12.))).rounded(px(12.)).overflow_hidden().child(b)),
                    )
                    .children(sync.map(|b| div().when(!overview, |d| d.mr(px(TOOLS_ROOM + 12.))).child(b)))
                    .when(!covering, |d| d.child(screen))
                    .children(tools),
            );
        let rail = self.render_rail(window, cx);
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(p.ground)
            .child(page)
            // The + floats 20 from the right and 22 from the bottom, on every
            // page, as on the web (owner, 2026-11-27).
            .children(self.add_button_next(cx).map(|f| {
                let mark = overview.then(|| tour_mark("add", &self.tour_targets));
                div().absolute().right(px(20.)).bottom(px(22.)).child(f).children(mark)
            }))
            // Drawn last so its tooltips sit over the page.
            .child(rail)
            // The profile panel and the Team drawer over everything, the
            // rail included (P1-6).
            .children(self.render_profile_panel(window, cx))
            // The Team drawer over everything (V-2).
            .children(self.render_team_drawer(window, cx))
            // "Add a card" while arranging (P2-6c).
            .children(self.render_card_library(window, cx))
            .into_any_element()
    }

    /// The web's + (App.tsx `quickItems`) on every page but Settings:
    /// Record payment nearest the button, New loan, New client, Expense, Income, each when the person
    /// may. On a running loan's page Record payment opens on that loan (the
    /// page's own Record payment button made way for the +).
    fn add_button_next(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::domain::portfolio::EntryKind;
        use crate::ui::kit::{Fab, FabItem};
        use gpui_kit::assets::IconName;
        // Not on Settings (Help opens over the page, which hides it).
        if self.customizing || self.route == Route::Settings {
            return None;
        }
        let this_loan = match self.route {
            Route::Loan(id) => self.snap.loan(id).filter(|l| l.status == crate::domain::ledger::ContractStatus::Active).map(|l| l.id),
            _ => None,
        };
        let items = [
            (
                self.can(Need::PaymentsRecord),
                FabItem::new(
                    t("Record payment", "Registrar pago"),
                    IconName::Receipt,
                    cx.listener(move |this, _, w, cx| this.open_payment_form(this_loan, w, cx)),
                )
                .primary(),
            ),
            (
                self.can(Need::Loans),
                FabItem::new(
                    t("New loan", "Nuevo préstamo"),
                    IconName::HandCoins,
                    cx.listener(|this, _, w, cx| this.open_loan_form(None, w, cx)),
                ),
            ),
            (
                self.can(Need::ClientsAdd),
                FabItem::new(
                    t("New client", "Nuevo cliente"),
                    IconName::Users,
                    cx.listener(|this, _, w, cx| this.open_client_form(None, w, cx)),
                ),
            ),
            (
                self.can(Need::EntriesRecord),
                FabItem::new(
                    t("Expense", "Gasto"),
                    IconName::Wallet,
                    cx.listener(|this, _, w, cx| this.open_entry_form(EntryKind::Expense, None, w, cx)),
                ),
            ),
            (
                self.can(Need::EntriesRecord),
                FabItem::new(
                    t("Income", "Ingreso"),
                    IconName::Wallet,
                    cx.listener(|this, _, w, cx| this.open_entry_form(EntryKind::Income, None, w, cx)),
                ),
            ),
        ];
        let allowed: Vec<FabItem> = items.into_iter().filter(|(ok, _)| *ok).map(|(_, i)| i).collect();
        if allowed.is_empty() {
            return None;
        }
        let fab = allowed.into_iter().fold(Fab::new("add", t("Add", "Agregar")).start_open(self.add_open_at_start), |f, i| f.item(i));
        Some(fab.into_any_element())
    }

    /// Search, Team and the bell: round buttons (on the Overview's header
    /// card, and above every other screen), in `h`'s colours; `size` sets
    /// all three (the welcome card's 32), else each keeps its own.
    pub(crate) fn head_tools(
        &mut self,
        h: crate::ui::theme::HeroColors,
        size: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut tools = vec![self.hero_search(h, size, window, cx)];
        tools.extend(self.team_button(h, size, window, cx));
        tools.extend(self.bell_button(h, size, cx));
        tools
    }

    fn rail_links(&self, side: &SideColors) -> (Vec<Link>, Vec<Link>) {
        let overdue = self.summary_now().overdue_loans;
        let waiting = self.waiting_to_confirm();
        let mut main = vec![
            Link { id: "rail-overview", icon: "home", label: t("Overview", "Resumen"), go: Go::To(Route::Overview), dot: None },
            Link { id: "rail-clients", icon: "users", label: t("Clients", "Clientes"), go: Go::To(Route::Clients), dot: None },
            Link {
                id: "rail-loans",
                icon: "loans",
                label: t("Loans", "Préstamos"),
                go: Go::To(Route::Loans),
                dot: (overdue > 0).then_some(side.alert),
            },
            Link {
                id: "rail-payments",
                icon: "receipt",
                label: t("Payments", "Pagos"),
                go: Go::To(Route::Payments),
                dot: (waiting > 0).then_some(side.waiting),
            },
            Link { id: "rail-calendar", icon: "calendar", label: t("Calendar", "Calendario"), go: Go::To(Route::Calendar), dot: None },
        ];
        // Money and Portfolio need the books (side-nav.tsx); Reports opens
        // from the account menu, as on the web (WD-1).
        if self.can(Need::Books) {
            main.push(Link { id: "rail-money", icon: "wallet", label: t("Money", "Dinero"), go: Go::To(Route::Money), dot: None });
            main.push(Link {
                id: "rail-portfolio",
                icon: "chart",
                label: t("Portfolio", "Portafolio"),
                go: Go::To(Route::Analytics),
                dot: None,
            });
        }
        let foot = vec![
            Link { id: "rail-help", icon: "info", label: t("Help", "Ayuda"), go: Go::Help, dot: None },
            Link { id: "rail-settings", icon: "settings", label: t("Settings", "Ajustes"), go: Go::To(Route::Settings), dot: None },
        ];
        (main, foot)
    }

    fn render_rail(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let side = p.side();
        let open = self.route.section();
        let calm = cx.reduce_motion();
        let (main, mut foot) = self.rail_links(&side);
        if !rail_has_foot(f32::from(window.viewport_size().height)) {
            foot.clear();
        }
        let link = |l: Link, cx: &mut Context<Self>| -> AnyElement {
            let on = matches!(l.go, Go::To(r) if r == open);
            // The welcome tour points at these, as it did at the top bar.
            let mark = match l.id {
                "rail-clients" => Some("nav-clients"),
                "rail-payments" => Some("nav-payments"),
                "rail-portfolio" => Some("nav-portfolio"),
                _ => None,
            };
            rail_link(&side, &l, on, calm)
                .when_some(mark, |d, k| d.child(tour_mark(k, &self.tour_targets)))
                .on_click(cx.listener(move |this, _, w, cx| match l.go {
                    Go::To(r) => this.navigate(r, w, cx),
                    Go::Help => this.open_help(w, cx),
                }))
                .into_any_element()
        };
        let main: Vec<AnyElement> = main.into_iter().map(|l| link(l, cx)).collect();
        let foot: Vec<AnyElement> = foot.into_iter().map(|l| link(l, cx)).collect();
        // The launch splash's logo flies here; the ring waits until it lands.
        let rail_mark = self.motion.rail_mark.clone();
        let landing = self.motion.splash.as_ref().is_some_and(|r| r.flies());
        let brand = h_flex()
            .id("rail-brand")
            .h(px(44.))
            .mb(px(10.))
            .justify_center()
            .cursor_pointer()
            // A bare white ring, no tile, in every theme (side-nav.css `.side-mark`).
            .child(
                div()
                    .relative()
                    .size(px(46.))
                    .when(!landing, |d| d.child(Logo::new(46.).colors(transparent_black(), white())))
                    .child(canvas(move |b, _, _| rail_mark.set(Some(b)), |_, _, _, _| {}).absolute().inset_0()),
            )
            .on_click(cx.listener(|this, _, w, cx| this.navigate(Route::Overview, w, cx)));
        let account = self.rail_account(window, cx);
        v_flex()
            .id("rail")
            .occlude()
            .absolute()
            .left(px(RAIL_GAP))
            .top(px(RAIL_GAP))
            .bottom(px(RAIL_GAP))
            .w(px(RAIL_W))
            .pt(px(14.))
            .pb(px(12.))
            .items_center()
            .gap(px(10.))
            .rounded(px(28.))
            .bg(side.bg)
            .shadow(vec![BoxShadow {
                color: side.shadow,
                offset: point(px(0.), px(24.)),
                blur_radius: px(48.),
                spread_radius: px(-24.),
                inset: false,
            }])
            .child(brand)
            .child(v_flex().items_center().gap(px(6.)).children(main))
            .child(div().flex_1())
            .child(v_flex().items_center().gap(px(6.)).children(foot).child(div().mt(px(4.)).child(account)))
            .into_any_element()
    }
}

/// One rail link: a 46px circle with the icon; hover lights it with a mint
/// edge and glow; the open section sits on a mint circle whose glow breathes
/// (still under less motion); a tooltip with its name shows to the right.
fn rail_link(side: &SideColors, l: &Link, on: bool, calm: bool) -> Stateful<Div> {
    let group = SharedString::from(format!("{}-g", l.id));
    let glow = |strength: f32| {
        vec![
            BoxShadow {
                color: side.on_bg.opacity(0.16),
                offset: point(px(0.), px(0.)),
                blur_radius: px(0.),
                spread_radius: px(5.),
                inset: false,
            },
            BoxShadow {
                color: side.on_bg.opacity(0.45 * strength),
                offset: point(px(0.), px(0.)),
                blur_radius: px(18.),
                spread_radius: px(1.),
                inset: false,
            },
        ]
    };
    let ring = side.ring;
    let halo = side.glow;
    let hover_bg = side.hover;
    let tip = div()
        .absolute()
        .left(px(46. + 14.))
        .top(px(23. - 14.))
        .h(px(28.))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(px(8.))
        .whitespace_nowrap()
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .invisible()
        .group_hover(group.clone(), |s| s.visible());
    let mut d = div()
        .id(l.id)
        .group(group)
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .size(px(46.))
        .rounded_full()
        .cursor_pointer()
        .text_color(if on { side.on_ink } else { side.ink });
    if on {
        // The open section: the mint circle (inset 3px) with its glow layer.
        let circle = div().absolute().top(px(3.)).left(px(3.)).size(px(40.)).rounded_full().bg(side.on_bg);
        let glow_layer = div().absolute().top(px(3.)).left(px(3.)).size(px(40.)).rounded_full().shadow(glow(1.));
        let glow_layer = if calm {
            glow_layer.opacity(0.85).into_any_element()
        } else {
            glow_layer
                .with_animation(
                    SharedString::from(format!("{}-breathe", l.id)),
                    Animation::new(Duration::from_secs(5)).repeat().with_max_fps(crate::ui::theme::motion::AMBIENT_FPS),
                    |d, t| d.opacity(0.75 - 0.25 * (std::f32::consts::TAU * t).cos()),
                )
                .into_any_element()
        };
        d = d.child(glow_layer).child(circle);
    } else {
        d = d.hover(move |s| {
            s.bg(hover_bg).text_color(white()).shadow(vec![
                BoxShadow { color: ring, offset: point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(1.), inset: true },
                BoxShadow { color: halo, offset: point(px(0.), px(0.)), blur_radius: px(18.), spread_radius: px(-2.), inset: false },
            ])
        });
    }
    let icon_color = if on { side.on_ink } else { side.ink };
    d.child(div().relative().child(web_icon(l.icon, icon_color, 20.)))
        .children(l.dot.map(|c| {
            div().absolute().top(px(7.)).right(px(7.)).size(px(8.)).rounded_full().bg(c).shadow(vec![BoxShadow {
                color: side.bg,
                offset: point(px(0.), px(0.)),
                blur_radius: px(0.),
                spread_radius: px(2.),
                inset: false,
            }])
        }))
        .child(tip.bg(side.tip_bg).text_color(side.tip_ink).child(l.label))
}

#[cfg(test)]
mod tests {
    use super::rail_has_foot;
    use core::prelude::v1::test;

    #[test]
    fn short_windows_leave_help_and_settings_to_the_panel() {
        // The minimum window (560) and 1280 × 800 at 125% (608) are short.
        assert!(!rail_has_foot(560.));
        assert!(!rail_has_foot(608.));
        assert!(rail_has_foot(688.));
    }
}
