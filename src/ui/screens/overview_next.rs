//! The native Overview: the web's Overview
//! (Acervus-PWA-app at bc2c1d4: src/screens/overview-header.tsx,
//! calendar-strip.tsx, status-rotator.tsx, attention-card.tsx,
//! payments-feed.tsx; overview.css, overview-cards.css) drawn in GPUI. The
//! header card and the week strip side by side, the six figures (the app's
//! own), then the blocks in the person's saved order: the growth chart, Needs
//! attention today and the Payments feed in the web's look, the rest as today.
//! Arrange sits at the very end.

use std::time::Duration;

use chrono::{Datelike as _, NaiveDate};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::links::CardLink;
use crate::app::{Route, VzApp};
use crate::domain::periods::Period;
use crate::i18n::t;
use crate::services::overview_layout::Block;
use crate::services::settings::{ColorTheme, MidnightNote};
use crate::sync::wire::Need;
use crate::tr;
use crate::ui::components::{avatar, sel};
use crate::ui::kit::Empty;
use crate::ui::kit::interact::reach;
use crate::ui::kit::{Card, Glide, tour_mark};
use crate::ui::theme::{Elevation, Palette, Typeset as _, WelcomeCard, elevation, font, palette, tabular, text};
use crate::ui::web_icon::web_icon;

/// How long each status line stays before the next fades in (status-rotator.tsx).
const DWELL_MS: f32 = 4500.;
/// Each fade, out then in (overview.css `.ov-status-item`).
const FADE_MS: f32 = 300.;
/// Late loans and payments the cards list.
const LATE_SHOWN: usize = 4;
const FEED_SHOWN: usize = 6;

/// One line of the header card's rotating status.
#[derive(Clone)]
struct Status {
    icon: &'static str,
    /// `Some(true)` good (green icon), `Some(false)` critical (red).
    tone: Option<bool>,
    title: String,
    sub: Option<String>,
}

impl VzApp {
    /// The Overview. Arranging shows the same page under its bar: the
    /// figures, then each card framed with its tools (and taking no clicks);
    /// the hidden ones are in Add a card.
    pub(crate) fn render_overview_next(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.customizing {
            let p = palette(cx);
            let width = self.content_width(window);
            let figures = self.hero_figures(window, cx);
            let blocks = self.next_blocks(&p, width, window, cx);
            return v_flex()
                .gap(px(14.))
                .child(self.customize_bar(&p, cx))
                .child(figures)
                .children(blocks)
                // Room at the page's end.
                .child(div().h(px(64.)))
                .into_any_element();
        }
        self.load_support(window, cx);
        let p = palette(cx);
        let width = self.content_width(window);
        let head = self.head_card(window, cx);
        let week = self.week_card(window, cx);
        // The card and the strip sit side by side (3 + 1) when there is room.
        let top = if width >= 860. {
            h_flex()
                .items_stretch()
                .gap(px(14.))
                .child(div().flex().flex_col().flex_grow(3.).flex_basis(px(0.)).min_w_0().child(head))
                .child(div().flex().flex_col().flex_grow(1.).flex_basis(px(0.)).min_w(px(280.)).child(week))
                .into_any_element()
        } else {
            v_flex().gap(px(14.)).child(head).child(week).into_any_element()
        };
        let figures = div().relative().child(self.hero_figures(window, cx)).child(tour_mark("figures", &self.tour_targets));
        let setup = self.setup_card(width, window, cx);
        let blocks = self.next_blocks(&p, width, window, cx);
        let arrange = v_flex().items_center().gap(px(4.)).pt(px(4.)).child(self.arrange_link(&p, cx)).children(self.saved_here_note(&p));
        v_flex()
            .gap(px(14.))
            .child(top)
            .children(self.midnight_note(window, cx))
            .children(self.support_banner(&p, cx))
            .children(self.pending_banner(&p, cx))
            .children(setup)
            .child(figures)
            .children(blocks)
            .child(arrange)
            .into_any_element()
    }

    /// The one-time note when Acervus turns Midnight (the web's D12,
    /// `screens/midnight-note.tsx`): decided on the Overview's first view
    /// once the splash has opened and the tour's state is known (kept here,
    /// or the account has answered); shown while the theme is still Midnight.
    /// "Open Appearance" goes to Settings, where Appearance is the first card.
    fn midnight_note(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tour_known = !self.settings().tour.is_empty() || self.prefs_known;
        if self.midnight_note_due.is_none() && !self.motion.covering && tour_known {
            let s = self.settings();
            let (show, keep) = s.midnight_note.due(!s.tour.is_empty(), s.color_theme);
            self.midnight_note_due = Some(show);
            if let Some(n) = keep {
                cx.defer_in(window, move |this, w, cx| this.update_settings(|s| s.midnight_note = n, w, cx));
            }
        }
        let s = self.settings();
        if self.midnight_note_due != Some(true) || s.color_theme != ColorTheme::Midnight || s.midnight_note == MidnightNote::Seen {
            return None;
        }
        let close = |this: &mut Self, w: &mut Window, cx: &mut Context<Self>| {
            this.midnight_note_due = Some(false);
            this.update_settings(|s| s.midnight_note = MidnightNote::Seen, w, cx);
        };
        let words = t(
            "Acervus is now Midnight. You can switch back to Emerald in Settings › Appearance.",
            "Acervus ahora es Midnight. Puedes volver a Emerald en Ajustes › Apariencia.",
        );
        let buttons = h_flex()
            .gap(px(8.))
            .items_center()
            .child(
                crate::ui::kit::Button::new("midnight-note-open")
                    .small()
                    .primary()
                    .label(t("Open Appearance", "Abrir Apariencia"))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        close(this, w, cx);
                        this.navigate(Route::Settings, w, cx);
                    })),
            )
            .child(
                crate::ui::kit::Button::new("midnight-note-close")
                    .small()
                    .ghost()
                    .icon(gpui_kit::assets::IconName::Close)
                    .tooltip(t("Close", "Cerrar"))
                    .on_click(cx.listener(move |this, _, w, cx| close(this, w, cx))),
            );
        Some(crate::ui::kit::Banner::new(crate::ui::kit::BannerTone::Info, words).action(buttons).into_any_element())
    }

    /// The blocks in the saved order, in rows of four columns as on the web
    /// (overview-layout.ts): Large takes the row, Medium two columns, Small
    /// one. The cards in a row are as tall as each other. Narrower, a row of
    /// three puts its first block on a row of its own; below 700 everything
    /// stacks.
    fn next_blocks(&mut self, p: &Palette, width: f32, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let w = crate::ui::theme::Width::of(width);
        let s = self.summary_now();
        let allowed: Vec<Block> = self.overview_blocks().into_iter().filter(|b| *b != Block::Figures).collect();
        let layout = self.shown_layout().clone();
        let units = |b: Block| layout.size_of(b).units();
        let arranging = self.customizing;
        let rows = layout.rows(&allowed);
        let glide = self.motion.gliding();
        let mut out = Vec::new();
        for row in rows {
            let mut cells: Vec<(Block, AnyElement)> = Vec::new();
            for b in &row {
                let el = match b {
                    Block::Growth => self.growth_card(p, w, cx),
                    Block::Today => self.attention_card(p, cx),
                    Block::Recent => self.feed_card(p, window, cx),
                    Block::Capital => self.capital_card(p),
                    Block::Clients => self.clients_card(p, cx),
                    Block::Money => self.allocation_card(p, &s, row.len() > 1, cx),
                    Block::Attention => self.attention_list(p, cx),
                    Block::Reminders => self.reminders_list(p, cx),
                    Block::Mine => self.mine_card(p, cx),
                    Block::Status => self.status_card(p, cx),
                    Block::DueToday => self.due_today_card(p, layout.size_of(*b), cx),
                    Block::Overdue => self.overdue_card(p),
                    Block::NextDays => self.next_days_card(p),
                    Block::Collected => self.collected_card(p),
                    Block::Cash => self.cash_card(p),
                    Block::TopBalances => self.top_balances_card(p, layout.size_of(*b), cx),
                    Block::Notes => self.notes_card(p, window, cx),
                    Block::Figures => continue,
                };
                // Arranging comes before the card's own links and buttons.
                let el = if !arranging && let Some(to) = card_opens(*b) {
                    crate::ui::kit::Opens::new(SharedString::from(format!("ov-opens-{}", b.key())), el, self.link(to, cx))
                        .into_any_element()
                } else if arranging {
                    let inert = div()
                        .relative()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .w_full()
                        .child(el)
                        .child(div().absolute().inset_0().block_mouse_except_scroll());
                    self.block_frame(p, *b, inert.into_any_element(), cx)
                } else {
                    el
                };
                cells.push((*b, Glide::new(SharedString::from(format!("ov-glide-{}", b.key())), el).armed(glide).into_any_element()));
            }
            let cell = |b: Block, el: AnyElement| {
                div().flex().flex_col().flex_grow(units(b) as f32).flex_basis(px(0.)).min_w_0().child(el).into_any_element()
            };
            let line = |cells: Vec<(Block, AnyElement)>| {
                h_flex().items_stretch().gap(px(14.)).children(cells.into_iter().map(|(b, el)| cell(b, el))).into_any_element()
            };
            if width < 700. || cells.len() == 1 {
                out.push(v_flex().gap(px(14.)).children(cells.into_iter().map(|(_, el)| el)).into_any_element());
            } else if cells.len() == 3 && width < 1000. {
                let mut it = cells.into_iter();
                let first = it.next().map(|(_, el)| el);
                out.push(v_flex().gap(px(14.)).children(first).child(line(it.collect())).into_any_element());
            } else {
                out.push(line(cells));
            }
        }
        out
    }

    /// Loans and capital (capital-clients.tsx): open and overdue counts, 36
    /// ticks for the share of the portfolio still available, then the two
    /// accounts.
    fn capital_card(&self, p: &Palette) -> AnyElement {
        let s = self.summary_now();
        let money = self.settings().money();
        const TICKS: usize = 36;
        let on = if s.portfolio_value > 0 {
            ((TICKS as f64 * s.available_capital as f64 / s.portfolio_value as f64).round() as usize).min(TICKS)
        } else {
            0
        };
        let share = crate::domain::money::percent_label(s.available_capital, s.portfolio_value).filter(|_| s.portfolio_value > 0);
        let caption = match share {
            Some(sh) => tr!("Available capital: {sh} of portfolio", "Capital disponible: {sh} del portafolio"),
            None => t("Available capital: ready to lend", "Capital disponible: listo para prestar").to_string(),
        };
        let pg = p.pages();
        let big = |v: usize, c: Hsla| {
            div()
                .font_family(font::DISPLAY)
                .text_size(px(42.))
                .line_height(px(42.))
                .font_weight(FontWeight::MEDIUM)
                .font_features(tabular())
                .text_color(c)
                .child(v.to_string())
        };
        let tile = |v: i64, label: &'static str| {
            h_flex()
                .justify_between()
                .gap(px(8.))
                .px(px(12.))
                .py(px(10.))
                .rounded(px(14.))
                .bg(p.raised)
                .child(div().text_size(px(12.)).text_color(p.muted).child(label))
                .child(
                    div()
                        .text_size(px(14.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_features(tabular())
                        .text_color(p.text)
                        .child(sel(money.format(v))),
                )
        };
        Card::new()
            .flex_1()
            .child(
                v_flex()
                    .h_full()
                    .child(card_head(
                        p,
                        div().typeset(text::HEADING).text_color(p.text).child(t("Loans and capital", "Préstamos y capital")),
                        None,
                    ))
                    .child(
                        h_flex()
                            .gap(px(12.))
                            .px(px(20.))
                            .child(big(s.active_loans, p.text))
                            .child(div().w(px(1.5)).h(px(34.)).bg(p.border))
                            .child(big(s.overdue_loans, p.negative))
                            .child(
                                v_flex().text_size(px(12.)).line_height(px(15.)).text_color(p.muted).child(t("open", "abiertos")).child(
                                    h_flex()
                                        .gap(px(5.))
                                        .child(div().size(px(6.)).rounded_full().bg(p.negative))
                                        .child(t("overdue", "atrasados")),
                                ),
                            ),
                    )
                    .child(
                        h_flex().h(px(22.)).gap(px(3.)).mx(px(20.)).mt(px(16.)).mb(px(6.)).children(
                            (0..TICKS).map(|i| div().flex_1().h_full().rounded(px(2.)).bg(if i < on { pg.bar } else { p.active })),
                        ),
                    )
                    .child(div().mx(px(20.)).mb(px(10.)).text_size(px(12.)).text_color(p.muted).child(sel(caption)))
                    .child(div().flex_1())
                    .child(
                        v_flex()
                            .gap(px(6.))
                            .px(px(12.))
                            .pb(px(14.))
                            .child(tile(s.available_capital, t("Available capital", "Capital disponible")))
                            .child(tile(s.available_interest, t("Available interest", "Interés disponible"))),
                    ),
            )
            .into_any_element()
    }

    /// Clients (capital-clients.tsx): up to six faces, the late ones first,
    /// each with a red dot when something is late.
    fn clients_card(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let late: std::collections::HashSet<i64> = self.late_loans().iter().map(|x| x.1).collect();
        let mut faces: Vec<(i64, String, bool)> =
            self.snap.clients.iter().filter(|c| !c.is_archived()).map(|c| (c.id, c.full_name.clone(), late.contains(&c.id))).collect();
        let total = faces.len();
        faces.sort_by_key(|f| !f.2);
        faces.truncate(6);
        let head = card_head(
            p,
            h_flex()
                .gap(px(8.))
                .child(div().typeset(text::HEADING).text_color(p.text).child(t("Clients", "Clientes")))
                .child(chip(p, total, false)),
            Some(ghost_link("ov-clients-all", t("All", "Todos"), p, cx, |this, w, cx| this.navigate(Route::Clients, w, cx))),
        );
        if faces.is_empty() {
            return Card::new()
                .flex_1()
                .child(head)
                .child(Empty::new("users", t("No clients yet.", "Aún no hay clientes.")).into_any_element())
                .into_any_element();
        }
        let surface = p.surface;
        let rows: Vec<Vec<(i64, String, bool)>> = faces.chunks(3).map(|c| c.to_vec()).collect();
        Card::new()
            .flex_1()
            .child(head)
            .child(v_flex().gap(px(12.)).px(px(16.)).pt(px(4.)).pb(px(18.)).children(rows.into_iter().map(|row| {
                h_flex().gap(px(6.)).children(row.into_iter().map(|(id, name, late)| {
                    let first = name.split_whitespace().next().unwrap_or_default().to_string();
                    v_flex()
                        .id(("ov-face", id as u64))
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap(px(6.))
                        .p(px(2.))
                        .rounded(px(12.))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.hover))
                        .child(div().relative().child(avatar(p, &name, id, 46.)).when(late, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .top(px(-1.))
                                    .right(px(-1.))
                                    .size(px(10.))
                                    .rounded_full()
                                    .bg(p.negative)
                                    .border_2()
                                    .border_color(surface),
                            )
                        }))
                        .child(div().max_w_full().truncate().text_size(px(12.)).text_color(p.muted).child(first))
                        .on_click(cx.listener(move |this, _, w, cx| this.open_row(Route::Client(id), w, cx)))
                }))
            })))
            .into_any_element()
    }

    /// Arrange, at the very end of the Overview (overview-cards.css `.ov-arrange-end`).
    fn arrange_link(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let (muted, ink, surface) = (p.muted, p.text, p.surface);
        h_flex()
            .id("ov-arrange-end")
            .min_h(px(44.))
            .px(px(14.))
            .py(px(8.))
            .gap(px(8.))
            .rounded_full()
            .cursor_pointer()
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(muted)
            .hover(move |s| s.bg(surface).text_color(ink))
            .child(web_icon("sliders", muted, 15.))
            .child(t("Arrange", "Organizar"))
            .on_click(cx.listener(|this, _, _, cx| this.start_arranging(cx)))
            .into_any_element()
    }

    /// While this person's arranged cards haven't reached their account.
    fn saved_here_note(&self, p: &Palette) -> Option<AnyElement> {
        if !self.overview_waiting() {
            return None;
        }
        let words = t(
            "Your Overview is saved on this PC. It goes to your account when you're online.",
            "Tu Resumen está guardado en esta PC. Pasará a tu cuenta cuando tengas conexión.",
        );
        Some(h_flex().justify_center().typeset(text::CAPTION).text_color(p.muted).child(words).into_any_element())
    }

    // ----- the header card ---------------------------------------------

    fn head_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let hc = p.head();
        // Light, or colored in the theme's deep colour (Settings › Appearance).
        let wc = p.welcome_card(self.settings().welcome_colored);
        let s = self.summary_now();
        let (title, switchable, menu) = self.brand_switcher(cx);
        let letters: String = title.split_whitespace().take(2).filter_map(|w| w.chars().next()).flat_map(char::to_uppercase).collect();
        let seal = match &self.logo {
            Some(logo) => div()
                .size(px(68.))
                .rounded(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .bg(linear_gradient(160., linear_color_stop(hc.logo_from, 0.), linear_color_stop(hc.logo_to, 1.)))
                .shadow(elevation(&p, Elevation::Raised))
                .child(img(logo.clone()).size(px(44.)).object_fit(ObjectFit::Contain)),
            None => div()
                .size(px(68.))
                .rounded(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .map(|d| match wc.glass_seal {
                    // On the colored card the seal is a soft white glass.
                    Some((from, to, edge)) => {
                        d.bg(linear_gradient(160., linear_color_stop(from, 0.), linear_color_stop(to, 1.))).border_1().border_color(edge)
                    }
                    None => d.bg(linear_gradient(160., linear_color_stop(hc.seal_from, 0.), linear_color_stop(hc.seal_to, 1.))),
                })
                .text_size(px(22.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hc.seal_ink)
                .child(letters),
        };
        // The switch: a small round button centered under the seal.
        let tint = wc.text;
        let switch = switchable.then(|| {
            div()
                .relative()
                .child(
                    h_flex()
                        .id("ov-biz-switch")
                        .size(px(28.))
                        .justify_center()
                        .rounded_full()
                        .cursor_pointer()
                        .bg(tint.opacity(if self.brand_open { 0.18 } else { 0.10 }))
                        .hover(move |s| s.bg(tint.opacity(0.18)))
                        .child(web_icon("swap", wc.text.opacity(0.7), 14.))
                        .tooltip(|w, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(t("Switch business", "Cambiar de negocio")).build(w, cx)
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.brand_open = !this.brand_open;
                            cx.notify();
                        })),
                )
                .children(menu)
        });
        let seal_col = v_flex().flex_none().items_center().gap(px(6.)).child(seal).children(switch);

        let (name, _) = self.who();
        let first = name.split_whitespace().next().unwrap_or_default().to_string();
        let hello = h_flex()
            .items_end()
            .mb(px(4.))
            .text_size(px(15.))
            .line_height(px(20.))
            .text_color(wc.muted)
            .child(crate::app::greeting())
            .when(!first.is_empty(), |d| {
                d.child(", ").child(div().font_family(font::SERIF).italic().text_size(px(17.)).text_color(wc.name).child(first.clone()))
            });
        let late = s.overdue_loans;
        let sub = h_flex()
            .flex_wrap()
            .gap(px(4.))
            .text_size(px(13.5))
            .line_height(px(19.))
            .text_color(wc.muted)
            .map(|d| {
                if late > 0 {
                    let n = if late == 1 { t("1 loan", "1 préstamo").to_string() } else { tr!("{late} loans", "{late} préstamos") };
                    d.child(div().font_weight(FontWeight::SEMIBOLD).text_color(wc.text).child(n)).child(if late == 1 {
                        t("needs attention today", "requiere atención hoy")
                    } else {
                        t("need attention today", "requieren atención hoy")
                    })
                } else {
                    d.child(t("Nothing needs you today", "Nada requiere tu atención hoy"))
                }
            })
            .child("·")
            .child(crate::app::short_day());
        let text_col = v_flex()
            .flex_1()
            .min_w_0()
            .justify_center()
            .child(hello)
            .child(
                div()
                    .mb(px(8.))
                    .font_family(font::DISPLAY)
                    .text_size(px(34.))
                    .line_height(px(37.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(wc.text)
                    .child(sel(title)),
            )
            .child(sub);
        let on_card =
            crate::ui::theme::HeroColors { ink: wc.text, glass: wc.tool, glass_edge: wc.tool_ring, glass_hover: wc.tool_hover, ..p.hero() };
        let tools =
            h_flex().relative().gap(px(8.)).children(self.head_tools(on_card, window, cx)).child(tour_mark("right", &self.tour_targets));
        let status = self.status_rotator(&wc, window, cx);
        let right = v_flex().flex_none().items_end().justify_between().gap(px(12.)).child(tools).child(status);

        // Flat, the page's surface, like the web's `.ov-head.light`.
        div()
            .relative()
            .h_full()
            .rounded(px(24.))
            .overflow_hidden()
            .bg(linear_gradient(120., linear_color_stop(wc.ground.0, 0.), linear_color_stop(wc.ground.1, 1.)))
            .shadow(elevation(&p, Elevation::Raised))
            .child(
                h_flex()
                    .relative()
                    .h_full()
                    .items_center()
                    .gap(px(22.))
                    .pl(px(26.))
                    .pr(px(20.))
                    .py(px(20.))
                    .child(seal_col)
                    .child(text_col)
                    .child(right),
            )
            .into_any_element()
    }

    /// Open loans, what falls due this week and the sync, one at a time
    /// (all three, still, under less motion).
    fn status_rotator(&self, wc: &WelcomeCard, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let items = self.status_items();
        let (muted, text_c, neg, neg_tint, neg_ring, tool, ring, ok) =
            (wc.muted, wc.text, wc.crit_ink, wc.crit_fill, wc.crit_ring, wc.tool, wc.tool_ring, wc.ok);
        let item = move |it: &Status| {
            let (fill, ink, edge) = match it.tone {
                Some(false) => (neg_tint, neg, neg_ring),
                Some(true) => (tool, ok, Some(ring)),
                None => (tool, text_c, Some(ring)),
            };
            h_flex()
                .gap(px(12.))
                .child(
                    h_flex()
                        .flex_none()
                        .size(px(40.))
                        .justify_center()
                        .rounded_full()
                        .bg(fill)
                        .when_some(edge, |d, e| d.border_1().border_color(e))
                        .child(web_icon(it.icon, ink, 18.)),
                )
                .child(
                    v_flex()
                        .gap(px(2.))
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .font_features(tabular())
                                .text_color(if it.tone == Some(false) { neg } else { text_c })
                                .child(it.title.clone()),
                        )
                        .children(it.sub.clone().map(|s| div().text_size(px(12.)).font_features(tabular()).text_color(muted).child(s))),
                )
        };
        if cx.reduce_motion() || items.len() < 2 {
            return v_flex().gap(px(10.)).children(items.iter().map(item)).into_any_element();
        }
        let n = items.len();
        let total = Duration::from_millis((DWELL_MS * n as f32) as u64);
        div()
            .with_animation(SharedString::from(format!("ov-status-{n}")), Animation::new(total).repeat(), move |d, t| {
                let at = (t * n as f32).min(n as f32 - 0.0001);
                let i = at as usize;
                let ms = (at - i as f32) * DWELL_MS;
                let alpha = (ms / FADE_MS).min((DWELL_MS - ms) / FADE_MS).clamp(0., 1.);
                // The page dots: short bars, the current one longer and filling.
                let dots = h_flex().gap(px(6.)).pl(px(52.)).children((0..n).map(|k| {
                    let on = k == i;
                    div()
                        .w(px(if on { 26. } else { 14. }))
                        .h(px(4.))
                        .rounded(px(2.))
                        .bg(text_c.opacity(0.18))
                        .when(on, |d| d.child(div().h_full().w(relative(ms / DWELL_MS)).rounded(px(2.)).bg(text_c.opacity(0.75))))
                }));
                d.flex().flex_col().gap(px(10.)).child(item(&items[i]).opacity(alpha)).child(dots)
            })
            .into_any_element()
    }

    fn status_items(&self) -> Vec<Status> {
        let s = self.summary_now();
        let money = self.settings().money();
        let admin = self.can(Need::Books);
        let n = s.active_loans;
        let mut out = vec![Status {
            icon: "loans",
            tone: None,
            title: if n == 1 {
                t("1 open loan", "1 préstamo abierto").to_string()
            } else {
                tr!("{n} open loans", "{n} préstamos abiertos")
            },
            sub: admin.then(|| {
                let lent = money.format(s.outstanding_principal);
                tr!("{lent} lent out", "{lent} prestado")
            }),
        }];
        // What falls due this week, soonest first.
        let week = self.due_this_week();
        if let Some((_, _, who)) = week.first() {
            let k = week.len();
            let sum = money.format(week.iter().map(|w| w.1).sum());
            let name = self.snap.client_name(*who).to_string();
            out.push(Status {
                icon: "calendar",
                tone: None,
                title: if k == 1 {
                    t("1 installment due this week", "1 cuota vence esta semana").to_string()
                } else {
                    tr!("{k} installments due this week", "{k} cuotas vencen esta semana")
                },
                sub: Some(format!("{sum} · {name}")),
            });
        }
        let (sev, reasons) = self.app_status();
        out.push(Status {
            icon: match sev {
                3 => "alert",
                1 => "check",
                _ => "sync",
            },
            tone: match sev {
                3 => Some(false),
                1 => Some(true),
                _ => None,
            },
            title: self.headline(sev).to_string(),
            sub: reasons.first().map(|r| r.text.clone()),
        });
        out
    }

    // ----- the week strip ----------------------------------------------

    fn week_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        // One per business: switching starts again on this week.
        let key = SharedString::from(format!("ov-week-{}", self.cloud.as_ref().and_then(|c| c.linked.clone()).unwrap_or_default()));
        let offset = window.use_keyed_state(ElementId::Name(key), cx, |_, _| 0i64);
        let at = *offset.read(cx);
        let today = self.today;
        let start = today + chrono::Duration::days(7 * at);
        let days: Vec<NaiveDate> = crate::services::calendar::week_of(start).into_iter().take(6).collect();
        let first = days.first().copied().unwrap_or(today);
        let title = format!("{} {}", month_name(first.month0()), first.year());
        let nav = |id: &'static str, glyph: &'static str, step: i64, cx: &mut Context<Self>| {
            let offset = offset.clone();
            h_flex()
                .id(id)
                .size(px(32.))
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .bg(p.raised)
                .hover(|s| s.bg(p.hover))
                .relative()
                .child(web_icon(glyph, p.text, 15.))
                // A 44px area to click around the 32px circle (P1-7, 6A).
                .child(reach(SharedString::from(format!("{id}-reach")), 32., 32.).cursor_pointer().on_click(cx.listener(
                    move |_, _, _, cx| {
                        offset.update(cx, |o, cx| {
                            *o += step;
                            cx.notify();
                        });
                    },
                )))
        };
        let head = h_flex()
            .gap(px(10.))
            .child(
                div()
                    .whitespace_nowrap()
                    .font_family(font::DISPLAY)
                    .text_size(px(24.))
                    .line_height(px(30.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text)
                    .child(title),
            )
            .child(div().flex_1())
            // 12 apart, so their areas to click meet without overlapping.
            .child(h_flex().gap(px(12.)).child(nav("ov-week-prev", "left", -1, cx)).child(nav("ov-week-next", "right", 1, cx)));
        let (on_fill, on_num, on_day, on_dot) = p.week_today();
        let cells = days.iter().map(|d| {
            let on = *d == today;
            v_flex()
                .relative()
                .flex_1()
                .items_center()
                .gap(px(6.))
                .pt(px(8.))
                .pb(px(12.))
                .rounded(px(14.))
                .when(on, |c| {
                    c.bg(on_fill).when(!p.dark, |c| {
                        c.shadow(vec![BoxShadow {
                            color: on_fill.opacity(0.8),
                            offset: point(px(0.), px(10.)),
                            blur_radius: px(20.),
                            spread_radius: px(-12.),
                            inset: false,
                        }])
                    })
                })
                .child(div().text_size(px(11.5)).text_color(if on { on_day } else { p.muted }).child(weekday_short(d.weekday())))
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::MEDIUM)
                        .font_features(tabular())
                        .text_color(if on { on_num } else { p.text })
                        .child(d.day().to_string()),
                )
                .when(on, |c| c.child(div().absolute().bottom(px(5.)).size(px(4.)).rounded_full().bg(on_dot)))
        });
        let next = self.next_due().map(|(day, client, left)| (day, self.snap.client_name(client).to_string(), left));
        let money = self.settings().money();
        let ds = self.settings().date_style;
        let link = h_flex()
            .id("ov-week-next-due")
            .min_h(px(36.))
            .mt(px(10.))
            .px(px(12.))
            .py(px(8.))
            .gap(px(8.))
            .rounded_full()
            .cursor_pointer()
            .bg(p.raised)
            .hover(|s| s.bg(p.hover))
            .text_size(px(12.5))
            .text_color(p.muted)
            .child(web_icon("calendar", p.muted, 14.))
            .map(|d| match &next {
                Some((day, who, left)) => d
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(t("Next due", "Próximo vencimiento"))
                            .child(div().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(ds.format_short(*day, today)))
                            .child(div().truncate().child(format!("· {who}"))),
                    )
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::SEMIBOLD)
                            .font_features(tabular())
                            .text_color(p.text)
                            .child(money.format(*left)),
                    ),
                None => d.child(t("Nothing due soon", "Nada vence pronto")),
            })
            .on_click(cx.listener(|this, _, w, cx| this.navigate(Route::Calendar, w, cx)));
        v_flex()
            .h_full()
            .justify_center()
            .pt(px(16.))
            .pr(px(16.))
            .pb(px(14.))
            .pl(px(18.))
            .rounded(px(24.))
            .bg(p.surface)
            .border_1()
            .border_color(p.card_edge())
            .shadow(elevation(&p, Elevation::Raised))
            .child(head)
            .child(h_flex().mt(px(14.)).gap(px(4.)).children(cells))
            .child(link)
            .into_any_element()
    }

    // ----- Needs attention today ---------------------------------------

    /// A loan on an Overview card (Needs attention today, Due today, Top
    /// balances): the client, a line under the name, the amount and a
    /// chevron; it opens the loan.
    pub(super) fn loan_row(
        &self,
        p: &Palette,
        id: impl Into<ElementId>,
        loan: i64,
        sub: impl IntoElement,
        amount: crate::domain::money::Cents,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let client = self.snap.loan(loan).map_or(0, |l| l.client_id);
        let name = self.snap.client_name(client).to_string();
        h_flex()
            .id(id.into())
            .gap(px(12.))
            .pl(px(12.))
            .pr(px(10.))
            .py(px(8.))
            .rounded(px(16.))
            .cursor_pointer()
            .bg(p.raised)
            .hover(|s| s.bg(p.hover))
            .child(avatar(p, &name, client, 34.))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().typeset(text::BODY_STRONG).text_color(p.text).child(name))
                    .child(div().typeset(text::CAPTION).text_color(p.muted).child(sub)),
            )
            .child(
                div()
                    .flex_none()
                    .typeset(text::BODY_STRONG)
                    .font_weight(FontWeight::SEMIBOLD)
                    .font_features(tabular())
                    .text_color(p.text)
                    .child(sel(self.settings().money().format(amount))),
            )
            .child(
                h_flex()
                    .flex_none()
                    .size(px(30.))
                    .justify_center()
                    .rounded_full()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .child(web_icon("chevron", p.text, 14.)),
            )
            .on_click(cx.listener(move |this, _, w, cx| this.open_row(Route::Loan(loan), w, cx)))
    }

    fn attention_card(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let money = self.settings().money();
        // Oldest first.
        let late = self.late_loans();
        let behind = if self.can(Need::Books) { self.summary_now().overdue_amount } else { late.iter().map(|x| x.2).sum() };
        let n = late.len();
        let head = card_head(
            p,
            h_flex()
                .gap(px(8.))
                .child(h_flex().flex_none().size(px(26.)).justify_center().rounded_full().bg(p.accent).child(web_icon(
                    "alert",
                    p.on_accent,
                    14.,
                )))
                .child(div().typeset(text::HEADING).text_color(p.text).child(t("Needs attention today", "Requiere atención hoy")))
                .when(n > 0, |d| d.child(chip(p, n, true))),
            (n > 0).then(|| {
                ghost_link("ov-attn-all", t("All late loans", "Todos los atrasados"), p, cx, |this, w, cx| this.go_late_loans(w, cx))
            }),
        );
        if n == 0 {
            return Card::new()
                .flex_1()
                .relative()
                .child(head)
                .child(Empty::new("check", t("Nothing is late today.", "Nada está atrasado hoy.")).into_any_element())
                .child(tour_mark("today", &self.tour_targets))
                .into_any_element();
        }
        let rows = late.iter().take(LATE_SHOWN).map(|&(loan, _, amount, days)| {
            let when =
                if days == 1 { t("1 day late", "1 día de atraso").to_string() } else { tr!("{days} days late", "{days} días de atraso") };
            let sub = h_flex().gap(px(6.)).child(div().size(px(6.)).rounded_full().bg(p.negative)).child(when);
            self.loan_row(p, ("ov-attn", loan as u64), loan, sub, amount, cx)
        });
        let more = n.saturating_sub(LATE_SHOWN);
        let total = money.format(behind);
        let mut foot = tr!("{total} behind in total", "{total} sin pagar en total");
        if more > 0 {
            foot += &if more == 1 {
                t(" · 1 more late loan", " · 1 préstamo atrasado más").to_string()
            } else {
                tr!(" · {more} more late loans", " · {more} préstamos atrasados más")
            };
        }
        Card::new()
            .flex_1()
            .child(
                v_flex()
                    .h_full()
                    .child(head)
                    .child(v_flex().px(px(12.)).pt(px(2.)).pb(px(4.)).gap(px(6.)).children(rows))
                    .child(div().flex_1())
                    .child(div().mx(px(20.)).pt(px(10.)).pb(px(16.)).text_size(px(12.5)).text_color(p.muted).child(sel(foot))),
            )
            .relative()
            .child(tour_mark("today", &self.tour_targets))
            .into_any_element()
    }

    // ----- the Payments feed -------------------------------------------

    fn feed_card(&self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let may_confirm = self.can(Need::PaymentsConfirm);
        let chosen = window.use_keyed_state("ov-feed-confirm", cx, |_, _| false);
        let confirming = may_confirm && *chosen.read(cx);
        let head = card_head(
            p,
            div().typeset(text::HEADING).text_color(p.text).child(t("Payments", "Pagos")),
            Some(ghost_link("ov-feed-all", t("All payments", "Todos los pagos"), p, cx, |this, w, cx| {
                this.navigate(Route::Payments, w, cx)
            })),
        );
        let tab = |id: &'static str, label: String, on: bool, to_confirm: bool, cx: &mut Context<Self>| {
            let chosen = chosen.clone();
            let (ink, line) = (if on { p.text } else { p.muted }, p.emerald());
            v_flex()
                .id(id)
                .relative()
                .min_h(px(32.))
                .pb(px(10.))
                .cursor_pointer()
                .text_size(px(13.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(ink)
                .child(label)
                .when(on, |d| d.child(div().absolute().left_0().right_0().bottom(px(-1.)).h(px(2.)).rounded(px(2.)).bg(line)))
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.stop_propagation();
                    chosen.update(cx, |c, cx| {
                        *c = to_confirm;
                        cx.notify();
                    });
                }))
        };
        let waiting = self.waiting_to_confirm();
        let tabs = h_flex()
            .gap(px(18.))
            .px(px(20.))
            .border_b_1()
            .border_color(p.rule)
            .child(tab("ov-tab-recent", t("Recent", "Recientes").to_string(), !confirming, false, cx))
            .when(may_confirm, |d| {
                d.child(tab("ov-tab-confirm", format!("{} {waiting}", t("To confirm", "Por confirmar")), confirming, true, cx))
            });
        let body = if confirming { self.feed_waiting(p, cx) } else { self.feed_recent(p, cx) };
        Card::new().flex_1().child(v_flex().h_full().child(head).child(tabs).child(body)).into_any_element()
    }

    fn feed_recent(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let money = self.settings().money();
        let ds = self.settings().date_style;
        let (inflow, _) = p.feed_money();
        let recent: Vec<_> = self.snap.payments.iter().rev().filter(|x| !x.is_reversed()).take(FEED_SHOWN).collect();
        // Admins also see expenses, as on the web (WD-3).
        let expenses: Vec<_> = if self.can(Need::Books) {
            let mut e: Vec<_> = self.snap.entries.iter().filter(|e| e.kind == crate::domain::portfolio::EntryKind::Expense).collect();
            e.sort_by_key(|e| std::cmp::Reverse((e.occurred_on, e.id)));
            e.truncate(FEED_SHOWN);
            e
        } else {
            Vec::new()
        };
        if recent.is_empty() && expenses.is_empty() {
            return Empty::new("receipt", t("No payments yet.", "Aún no hay pagos.")).into_any_element();
        }
        let (from, to) = p.emerald_button();
        let pay_days: Vec<NaiveDate> = recent.iter().map(|x| x.paid_on).collect();
        let rows = recent.into_iter().map(|pay| {
            let client = self.snap.loan(pay.loan_id).map(|l| l.client_id).unwrap_or(0);
            let name = self.snap.client_name(client).to_string();
            let (loan, id) = (pay.loan_id, pay.id);
            let (when, i, c) = (ds.format_short(pay.paid_on, self.today), money.format(pay.interest), money.format(pay.principal));
            // The parts add up to the amount: a late fee shows too.
            let split = if pay.fee > 0 {
                let f = money.format(pay.fee);
                tr!("{when} · interest {i} · capital {c} · fee {f}", "{when} · interés {i} · capital {c} · cargo {f}")
            } else {
                tr!("{when} · interest {i} · capital {c}", "{when} · interés {i} · capital {c}")
            };
            let wa = self.wa_receipt_button(pay.id, cx);
            h_flex()
                .id(("ov-feed", id as u64))
                .gap(px(12.))
                .px(px(12.))
                .py(px(10.))
                .rounded(px(16.))
                .cursor_pointer()
                .bg(p.raised)
                .hover(|s| s.bg(p.hover))
                .child(avatar(p, &name, client, 36.))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            h_flex()
                                .gap(px(4.))
                                .text_size(px(13.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text)
                                .child(tr!("{name} paid", "{name} pagó"))
                                .child(
                                    div()
                                        .font_weight(FontWeight::BOLD)
                                        .font_features(tabular())
                                        .text_color(inflow)
                                        .child(sel(format!("+{}", money.format(pay.amount)))),
                                ),
                        )
                        .child(div().text_size(px(12.)).font_features(tabular()).text_color(p.muted).child(sel(split))),
                )
                .children(wa)
                .child(
                    h_flex()
                        .id(("ov-receipt", id as u64))
                        .flex_none()
                        .size(px(32.))
                        .justify_center()
                        .rounded_full()
                        .bg(linear_gradient(180., linear_color_stop(from, 0.), linear_color_stop(to, 1.)))
                        .shadow(vec![BoxShadow {
                            color: to.opacity(0.7),
                            offset: point(px(0.), px(4.)),
                            blur_radius: px(10.),
                            spread_radius: px(-6.),
                            inset: false,
                        }])
                        .child(crate::ui::web_icon::web_icon_bold("receipt", p.fab().ink, 15.))
                        .tooltip(|w, cx| gpui_kit::component::tooltip::Tooltip::new(t("Receipt", "Recibo")).build(w, cx))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            cx.stop_propagation();
                            this.open_receipt(id, w, cx);
                        })),
                )
                .on_click(cx.listener(move |this, _, w, cx| this.open_row(Route::Loan(loan), w, cx)))
        });
        let mut all: Vec<(NaiveDate, AnyElement)> = pay_days.into_iter().zip(rows).map(|(d, r)| (d, r.into_any_element())).collect();
        let (_, outflow) = p.feed_money();
        for e in expenses {
            let when = ds.format_short(e.occurred_on, self.today);
            let words = if e.description.is_empty() { t("Expense", "Gasto").to_string() } else { e.description.clone() };
            let row = h_flex()
                .id(("ov-feed-exp", e.id as u64))
                .gap(px(12.))
                .px(px(12.))
                .py(px(10.))
                .rounded(px(16.))
                .bg(p.raised)
                .child(
                    h_flex()
                        .flex_none()
                        .size(px(36.))
                        .justify_center()
                        .rounded_full()
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.border)
                        .child(web_icon("wallet", p.muted, 16.)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            h_flex()
                                .flex_wrap()
                                .gap(px(4.))
                                .text_size(px(13.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text)
                                .child(words)
                                .child(
                                    div()
                                        .font_weight(FontWeight::BOLD)
                                        .font_features(tabular())
                                        .text_color(outflow)
                                        .child(sel(format!("−{}", money.format(e.amount)))),
                                ),
                        )
                        .child(div().text_size(px(12.)).text_color(p.muted).child(format!("{when} · {}", e.account.label()))),
                )
                .child(
                    div()
                        .id(("ov-feed-exp-go", e.id as u64))
                        .flex_none()
                        .h(px(28.))
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .rounded_full()
                        .cursor_pointer()
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.border)
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .child(t("Details", "Detalles"))
                        .on_click(cx.listener(|this, _, w, cx| {
                            cx.stop_propagation();
                            this.navigate(Route::Money, w, cx)
                        })),
                );
            all.push((e.occurred_on, row.into_any_element()));
        }
        // Newest first; a stable sort keeps each day's own order.
        all.sort_by_key(|x| std::cmp::Reverse(x.0));
        all.truncate(FEED_SHOWN);
        v_flex().px(px(12.)).pt(px(10.)).pb(px(14.)).gap(px(8.)).children(all.into_iter().map(|(_, r)| r)).into_any_element()
    }

    fn feed_waiting(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let money = self.settings().money();
        let ds = self.settings().date_style;
        let Some(snap) = self.cloud_copy() else {
            return Empty::new("check", t("Nothing is waiting for you.", "Nada espera tu confirmación.")).into_any_element();
        };
        let all = snap.waiting().count();
        let waiting: Vec<_> = snap.waiting().take(FEED_SHOWN).collect();
        if waiting.is_empty() {
            return Empty::new("check", t("Nothing is waiting for you.", "Nada espera tu confirmación.")).into_any_element();
        }
        let rows = waiting.into_iter().map(|w| {
            let when = ds.format_short(w.paid_on.0, self.today);
            // Confirming happens on the Payments screen, as today.
            h_flex()
                .id(SharedString::from(format!("ov-wait-{}", w.id)))
                .gap(px(12.))
                .px(px(12.))
                .py(px(10.))
                .rounded(px(16.))
                .cursor_pointer()
                .bg(p.raised)
                .hover(|s| s.bg(p.hover))
                .on_click(cx.listener(|this, _, w, cx| {
                    // Payments as it was, not the card's (which clears its filter).
                    cx.stop_propagation();
                    this.navigate(Route::Payments, w, cx)
                }))
                .child(avatar(p, &w.collector_name, 0, 36.))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            h_flex()
                                .gap(px(4.))
                                .text_size(px(13.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text)
                                .child(w.collector_name.clone())
                                .child(div().font_weight(FontWeight::BOLD).font_features(tabular()).child(sel(money.format(w.amount)))),
                        )
                        .child(div().text_size(px(12.)).text_color(p.muted).child(when)),
                )
        });
        let more = all.saturating_sub(FEED_SHOWN);
        v_flex()
            .px(px(12.))
            .pt(px(10.))
            .pb(px(14.))
            .gap(px(8.))
            .children(rows)
            .when(more > 0, |d| {
                d.child(
                    div().px(px(8.)).text_size(px(12.5)).text_color(p.muted).child(tr!("{more} more on Payments", "{more} más en Pagos")),
                )
            })
            .into_any_element()
    }
}

/// A card's head row: the title on the left, an action on the right
/// (clean.css `.card-head`: 16 20 6).
pub(super) fn card_head(_p: &Palette, title: impl IntoElement, action: Option<AnyElement>) -> Div {
    h_flex().items_center().gap(px(10.)).pt(px(16.)).px(px(20.)).pb(px(10.)).child(title).child(div().flex_1()).children(action)
}

/// A count as a chip; red when it is about late loans.
pub(super) fn chip(p: &Palette, n: usize, late: bool) -> Div {
    h_flex()
        .flex_none()
        .h(px(22.))
        .min_w(px(22.))
        .px(px(7.))
        .justify_center()
        .rounded_full()
        .bg(if late { p.negative_tint } else { p.raised })
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if late { p.negative } else { p.text })
        .child(n.to_string())
}

/// A small ghost link in a card's head ("All late loans").
/// Where each Overview card opens (Project 02's table, P2-6a): the section
/// it is about. Its rows and buttons keep their own clicks.
pub(crate) fn card_opens(b: Block) -> Option<CardLink> {
    Some(match b {
        Block::Today => CardLink::LateLoans,
        Block::Recent | Block::Mine => CardLink::Payments(Period::All),
        Block::Growth => CardLink::Route(Route::Analytics),
        Block::Money | Block::Capital => CardLink::Route(Route::Money),
        Block::Clients => CardLink::Route(Route::Clients),
        Block::Reminders | Block::DueToday => CardLink::CalendarToday,
        Block::Overdue => CardLink::LateLoans,
        Block::NextDays => CardLink::Calendar(crate::ui::screens::calendar::CalendarView::Week),
        Block::Collected => CardLink::Payments(Period::Month),
        Block::Cash => CardLink::Route(Route::Money),
        Block::TopBalances => CardLink::Loans(crate::app::LoanFilter::Open),
        // A note is typed in, never opened (the plan's table).
        Block::Figures | Block::Attention | Block::Status | Block::Notes => return None,
    })
}

fn ghost_link(
    id: &'static str,
    label: &'static str,
    p: &Palette,
    cx: &mut Context<VzApp>,
    go: impl Fn(&mut VzApp, &mut Window, &mut Context<VzApp>) + 'static,
) -> AnyElement {
    let hover = p.hover;
    h_flex()
        .id(id)
        .h(px(32.))
        .px(px(12.))
        .rounded_full()
        .cursor_pointer()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.text)
        .hover(move |s| s.bg(hover))
        .child(label)
        .on_click(cx.listener(move |this, _, w, cx| {
            cx.stop_propagation();
            go(this, w, cx)
        }))
        .into_any_element()
}

fn month_name(m0: u32) -> &'static str {
    [
        t("January", "enero"),
        t("February", "febrero"),
        t("March", "marzo"),
        t("April", "abril"),
        t("May", "mayo"),
        t("June", "junio"),
        t("July", "julio"),
        t("August", "agosto"),
        t("September", "septiembre"),
        t("October", "octubre"),
        t("November", "noviembre"),
        t("December", "diciembre"),
    ][m0 as usize % 12]
}

pub(super) fn weekday_short(d: chrono::Weekday) -> &'static str {
    [t("Mon", "lun"), t("Tue", "mar"), t("Wed", "mié"), t("Thu", "jue"), t("Fri", "vie"), t("Sat", "sáb"), t("Sun", "dom")]
        [d.num_days_from_monday() as usize]
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;
    use crate::services::overview_web::web_name;

    /// Every card the web has opens its section here too, Sticky Notes
    /// excepted (it is typed in), and none starts a money action (the plan's
    /// table).
    #[test]
    fn every_card_opens_its_section() {
        for b in Block::ALL {
            let to = card_opens(b);
            assert_eq!(to.is_some(), web_name(b).is_some() && b != Block::Notes, "{b:?}");
            assert!(!matches!(to, Some(CardLink::Pay(..))), "{b:?}");
        }
        assert_eq!(card_opens(Block::Today), Some(CardLink::LateLoans));
        assert_eq!(card_opens(Block::Growth), Some(CardLink::Route(Route::Analytics)));
        assert_eq!(card_opens(Block::Reminders), Some(CardLink::CalendarToday));
        assert_eq!(card_opens(Block::DueToday), Some(CardLink::CalendarToday));
        assert_eq!(card_opens(Block::Overdue), Some(CardLink::LateLoans));
        assert_eq!(card_opens(Block::Collected), Some(CardLink::Payments(Period::Month)));
        assert_eq!(card_opens(Block::TopBalances), Some(CardLink::Loans(crate::app::LoanFilter::Open)));
        assert_eq!(card_opens(Block::Notes), None);
    }
}
