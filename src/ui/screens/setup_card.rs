//! "Set up your lending book" (Visual Evolution P1-10b, the owner's picks
//! 3A–5A; the web's src/screens/setup-card.tsx, src/lib/first-run.ts and
//! src/first-run.css). The first steps on a new business in two groups,
//! Your money (starting capital) and Your first loan (a client, then the
//! loan), linked by a line that fills up to the next step, which is the lit
//! one. After the quick look, or once a start while it waits, it comes
//! forward as a must-do: the page dims around it, with "Do it later" (until
//! the next start) and Escape. When the first loan is saved while it was
//! showing, "Your book is ready" shows once. Owner and Admins only (they may
//! add capital and lend), online, while the business has no loan.

use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{Route, VzApp};
use crate::domain::portfolio::CapitalKind;
use crate::i18n::t;
use crate::sync::wire::Need;
use crate::tr;
use crate::ui::components::icon;
use crate::ui::kit::{Button, Card, spotlight_only, tour_mark};
use crate::ui::theme::{Elevation, Palette, Typeset as _, elevation, palette, tabular, text};

/// How long the line takes to fill to the next step (the web's 700 ms).
const FILL: Duration = Duration::from_millis(700);
/// The steps' numbers mark themselves under these keys, for the line.
const NUMBERS: [&str; 3] = ["setup-n0", "setup-n1", "setup-n2"];
/// The card marks itself under this key, for the must-do's light.
const CARD_KEY: &str = "setup-card";
/// Wider than this, the groups sit side by side (the web's 760px).
const SIDE_BY_SIDE: f32 = 760.;

/// The setup waits for someone who may add capital and lend (the Owner and
/// Admins), online, while the business has no loan (the web's `setupPending`).
/// Only once the business's copy from the cloud is here: until then its
/// books on this PC may be empty though it has loans.
pub(crate) fn setup_pending(may: bool, online: bool, copy_here: bool, loans: usize) -> bool {
    may && online && copy_here && loans == 0
}

/// The business the setup showed on next, and whether "Your book is ready"
/// shows now: once, when that business has its first loan; a switch to
/// another business forgets it.
pub(crate) fn setup_after(was: Option<String>, pending: bool, here: Option<String>, has_loan: bool) -> (Option<String>, bool) {
    match was {
        _ if pending => (here, false),
        Some(w) if Some(&w) == here.as_ref() => {
            if has_loan {
                (None, true)
            } else {
                (Some(w), false)
            }
        }
        _ => (None, false),
    }
}

/// How many steps are done, and the first that isn't (the count of steps
/// when all are; the web's `setupState`).
pub(crate) fn setup_state(done: &[bool]) -> (usize, usize) {
    (done.iter().filter(|d| **d).count(), done.iter().position(|d| !d).unwrap_or(done.len()))
}

/// One step of the setup.
struct Step {
    id: &'static str,
    done: bool,
    title: &'static str,
    body: &'static str,
    label: &'static str,
    go: fn(&mut VzApp, &mut Window, &mut Context<VzApp>),
}

impl VzApp {
    /// The setup waits for this person on this business (the isolated demo's
    /// stand-in shows it over the demo's books).
    pub(crate) fn setup_waits(&self) -> bool {
        if self.setup_demo {
            return true;
        }
        let (online, copy_here) = self.cloud.as_ref().map_or((false, false), |c| (c.online, c.synced_at.is_some()));
        setup_pending(self.can(Need::Money) && self.can(Need::Loans), online, copy_here, self.snap.loans.len())
    }

    /// Brings the setup forward as a must-do, at the top of the page.
    pub(crate) fn bring_setup_forward(&mut self) {
        self.setup_focused = true;
        self.setup_must = true;
        self.page_scroll.set_offset(point(px(0.), px(0.)));
    }

    /// "Do it later": back to its place on the Overview until the next start.
    pub(crate) fn setup_do_later(&mut self, cx: &mut Context<Self>) {
        self.setup_later = true;
        self.setup_must = false;
        cx.notify();
    }

    /// The card on the Overview while the setup waits. Also notices the first
    /// loan saved while it showed ("Your book is ready") and brings it forward
    /// once a start for someone who has already seen the quick look.
    pub(crate) fn setup_card(&mut self, width: f32, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pending = self.setup_waits();
        let here = self.cloud.as_ref().and_then(|c| c.linked.clone());
        let (was, ready) = setup_after(self.setup_was.take(), pending, here, !self.snap.loans.is_empty());
        self.setup_was = was;
        self.setup_ready |= ready;
        if !pending {
            self.setup_must = false;
            return None;
        }
        self.offer_setup(window, cx);
        let p = palette(cx);
        let steps = [
            Step {
                id: "setup-capital",
                done: !self.snap.capital.is_empty(),
                title: t("Record your starting capital", "Registra tu capital inicial"),
                body: t("The money you have set aside to lend.", "El dinero que apartaste para prestar."),
                label: t("Add capital", "Agregar capital"),
                go: |app, w, cx| app.open_capital_form(CapitalKind::Contribution, w, cx),
            },
            Step {
                id: "setup-client",
                done: !self.snap.clients.is_empty(),
                title: t("Add a client", "Agrega un cliente"),
                body: t("Name and optional contact details.", "Nombre y datos de contacto opcionales."),
                label: t("New client", "Nuevo cliente"),
                go: |app, w, cx| app.open_client_form(None, w, cx),
            },
            Step {
                id: "setup-loan",
                done: false,
                title: t("Create the first loan", "Crea el primer préstamo"),
                body: t(
                    "See what the client pays, and when, before you confirm.",
                    "Mira qué paga el cliente, y cuándo, antes de confirmar.",
                ),
                label: t("New loan", "Nuevo préstamo"),
                go: |app, w, cx| app.open_loan_form(None, w, cx),
            },
        ];
        let (done, next) = setup_state(&steps.iter().map(|s| s.done).collect::<Vec<_>>());
        // A new next step fills the line to it again.
        let since = match self.setup_fill {
            Some((n, when)) if n == next => when.elapsed(),
            _ => {
                self.setup_fill = Some((next, Instant::now()));
                Duration::ZERO
            }
        };
        let calm = cx.reduce_motion();
        // The line needs the numbers' places, read a frame after they are drawn.
        let placed = NUMBERS.iter().all(|k| self.tour_targets.get(k).is_some());
        if (since < FILL && !calm) || !placed {
            window.request_animation_frame();
        }
        let reveal = if calm { 1. } else { 1. - (1. - (since.as_secs_f32() / FILL.as_secs_f32()).clamp(0., 1.)).powi(3) };
        let wide = width >= SIDE_BY_SIDE;
        let ink = p.primary().fill;
        let tile = |i: usize, s: &Step, cx: &mut Context<Self>| self.setup_step(&p, ink, i, s, i == next, wide, cx);
        let groups = [(t("Your money", "Tu dinero"), 0..1), (t("Your first loan", "Tu primer préstamo"), 1..3)];
        let groups: Vec<AnyElement> = groups
            .into_iter()
            .map(|(label, range)| {
                let n = range.len();
                let tiles: Vec<_> = range.map(|i| tile(i, &steps[i], cx)).collect();
                v_flex()
                    .gap(px(8.))
                    .min_w_0()
                    .when(wide, |d| d.flex_grow(n as f32).flex_basis(px(0.)))
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .child(div().typeset(text::MICRO).font_weight(FontWeight::BOLD).text_color(p.faint).child(label.to_uppercase()))
                            .child(div().flex_1().h(px(1.)).bg(p.border)),
                    )
                    .child(if wide { h_flex().items_stretch().gap(px(12.)).children(tiles) } else { v_flex().gap(px(12.)).children(tiles) })
                    .into_any_element()
            })
            .collect();
        let flow = if wide { h_flex().items_start().gap(px(14.)) } else { v_flex().gap(px(12.)) };
        let flow = flow.relative().child(self.setup_line(&p, ink, next, reveal)).children(groups);
        let later = self.setup_must.then(|| {
            h_flex()
                .flex_wrap()
                .gap_x(px(12.))
                .gap_y(px(6.))
                .pt(px(14.))
                .typeset(text::BODY)
                .text_color(p.muted)
                .child(t(
                    "Takes about two minutes. It waits here if you'd rather do it later.",
                    "Toma unos dos minutos. Te espera aquí si prefieres hacerlo después.",
                ))
                .child(
                    div()
                        .id("setup-later")
                        .typeset(text::CAPTION)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.muted)
                        .cursor_pointer()
                        .hover(|s| s.text_color(p.text))
                        .child(t("Do it later", "Hacerlo después"))
                        .on_click(cx.listener(|this, _, _, cx| this.setup_do_later(cx))),
                )
        });
        Some(
            div()
                .relative()
                .child(
                    Card::new()
                        .title(t("Set up your lending book", "Configura tu cartera"))
                        .action(
                            div()
                                .typeset(text::CAPTION)
                                .text_color(p.muted)
                                .font_features(tabular())
                                .child(tr!("{done} of 3 done", "{done} de 3 listos")),
                        )
                        .child(
                            v_flex()
                                .px(px(20.))
                                .pb(px(20.))
                                .gap(px(12.))
                                .child(div().typeset(text::BODY).text_color(p.muted).child(t(
                                    "Three steps, and every figure on this screen comes from what you record.",
                                    "Tres pasos, y cada cifra de esta pantalla sale de lo que registres.",
                                )))
                                .child(flow)
                                .children(later),
                        ),
                )
                .child(tour_mark(CARD_KEY, &self.tour_targets))
                .into_any_element(),
        )
    }

    /// Brings the setup forward once a start, a moment after the Overview
    /// opens, for someone who has already seen (or skipped) the quick look.
    fn offer_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let seen_look = !self.settings().tour.is_empty();
        if self.setup_focused || self.setup_later || self.tour_at.is_some() || !seen_look || self.motion.covering {
            return;
        }
        self.setup_focused = true;
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1400)).await;
            let _ = this.update(cx, |app, cx| {
                if app.tour_at.is_none() && !app.setup_later && app.route == Route::Overview && app.setup_waits() {
                    app.bring_setup_forward();
                    cx.notify();
                } else {
                    // Not now (the person left, or the tour began): next time.
                    app.setup_focused = false;
                }
            });
        })
        .detach();
    }

    /// One step: its number (a check once done), what it is and its button,
    /// the next one lit (the web's `.setup-steps li.now`).
    #[allow(clippy::too_many_arguments)]
    fn setup_step(&self, p: &Palette, ink: Hsla, i: usize, s: &Step, now: bool, wide: bool, cx: &mut Context<Self>) -> AnyElement {
        let number = h_flex()
            .relative()
            .flex_none()
            .size(px(30.))
            .rounded_full()
            .justify_center()
            .typeset(text::CAPTION)
            .font_weight(FontWeight::BOLD)
            .font_features(tabular())
            .map(|d| match (s.done, now) {
                (true, _) => d.bg(p.positive).child(icon(IconName::Check, p.surface, 14.)),
                (false, true) => d.bg(p.surface).border_2().border_color(ink).text_color(ink).child((i + 1).to_string()),
                (false, false) => d.bg(p.surface).border_1().border_color(p.border).text_color(p.muted).child((i + 1).to_string()),
            })
            .child(tour_mark(NUMBERS[i], &self.tour_targets));
        let body: SharedString = if s.done { format!("{} {}", s.body, t("Done.", "Listo.")).into() } else { s.body.into() };
        let done_at = s.body.len() + 1..body.len();
        let words =
            StyledText::new(body).with_highlights(s.done.then(|| {
                (done_at, HighlightStyle { color: Some(p.positive), font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() })
            }));
        let go = s.go;
        h_flex()
            .min_w_0()
            .when(wide, |d| d.flex_1().flex_basis(px(0.)))
            .items_start()
            .gap(px(12.))
            .p(px(14.))
            .rounded(px(12.))
            .border_1()
            .map(|d| {
                if now {
                    d.bg(p.surface).border_color(ink.opacity(0.4)).shadow(vec![BoxShadow {
                        color: ink.opacity(0.1),
                        offset: point(px(0.), px(0.)),
                        blur_radius: px(0.),
                        spread_radius: px(4.),
                        inset: false,
                    }])
                } else {
                    d.bg(p.hover).border_color(gpui_kit::transparent_black()).when(!s.done, |d| d.opacity(0.72))
                }
            })
            .child(number)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.))
                    .child(div().typeset(text::HEADING).text_color(p.text).child(s.title))
                    .child(div().typeset(text::BODY).text_color(p.muted).child(words))
                    .when(!s.done, |d| {
                        d.child(
                            h_flex().pt(px(6.)).child(
                                Button::new(s.id)
                                    .small()
                                    .when(now, |b| b.primary())
                                    .label(s.label)
                                    .on_click(cx.listener(move |this, _, w, cx| go(this, w, cx))),
                            ),
                        )
                    }),
            )
            .into_any_element()
    }

    /// The line through the steps' numbers (the web's `SetupLine`): dashed in
    /// the control colour, filled in the primary colour up to the next step.
    fn setup_line(&self, p: &Palette, ink: Hsla, next: usize, reveal: f32) -> impl IntoElement {
        let pts: Vec<_> = NUMBERS.iter().filter_map(|k| self.tour_targets.get(k)).map(|b| b.center()).collect();
        let base = p.control;
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                if pts.len() < NUMBERS.len() {
                    return;
                }
                let all = line_through(&pts, pts.len() - 1);
                let total = length(&all);
                let mut dashes = PathBuilder::stroke(px(2.));
                let mut at = 0.;
                while at < total {
                    let dash = part(&all, at, (at + 2.).min(total));
                    if let Some((first, rest)) = dash.split_first() {
                        dashes.move_to(*first);
                        rest.iter().for_each(|q| dashes.line_to(*q));
                    }
                    at += 8.;
                }
                if let Ok(path) = dashes.build() {
                    window.paint_path(path, base);
                }
                if next > 0 {
                    let done = line_through(&pts, next.min(pts.len() - 1));
                    let filled = part(&done, 0., length(&done) * reveal);
                    if let Some((first, rest)) = filled.split_first() {
                        let mut b = PathBuilder::stroke(px(2.));
                        b.move_to(*first);
                        rest.iter().for_each(|q| b.line_to(*q));
                        if let Ok(path) = b.build() {
                            window.paint_path(path, ink);
                        }
                    }
                }
            },
        )
        .absolute()
        .inset_0()
    }

    /// The must-do's light over the page while the setup is brought forward
    /// on the Overview, and "Your book is ready" once.
    pub(crate) fn render_setup_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.setup_ready {
            return Some(self.render_setup_ready(cx));
        }
        if !self.setup_must {
            return None;
        }
        if self.route != Route::Overview || self.customizing {
            self.setup_must = false;
            return None;
        }
        // Under the tour, the settings popup and the forms its steps open
        // (they fade the window themselves).
        if self.tour_at.is_some() || self.settings_panel.is_some() || gpui_kit::component::WindowExt::has_active_dialog(window, cx) {
            return None;
        }
        // Each frame, so the light follows the card as the page scrolls.
        window.request_animation_frame();
        let card = self.tour_targets.get(CARD_KEY)?;
        let p = palette(cx);
        Some(spotlight_only(card, p.card_radius(), &p).into_any_element())
    }

    /// "Your book is ready" (the web's `.setup-ready`): a centred card over
    /// the dimmed page, a check, and "Go to my Overview".
    fn render_setup_ready(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        div()
            .id("setup-ready-layer")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(p.tour_dim())
            .block_mouse_except_scroll()
            .child(
                v_flex()
                    .id("setup-ready")
                    .w(px(340.))
                    .p(px(20.))
                    .gap(px(6.))
                    .items_center()
                    .rounded(px(16.))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .shadow(elevation(&p, Elevation::Floating))
                    .occlude()
                    .child(h_flex().size(px(54.)).rounded_full().justify_center().bg(p.positive_tint).child(icon(
                        IconName::Check,
                        p.positive,
                        26.,
                    )))
                    .child(
                        div()
                            .pt(px(6.))
                            .typeset(text::SHEET_TITLE)
                            .text_color(p.text)
                            .child(t("Your book is ready", "Tu cartera está lista")),
                    )
                    .child(div().typeset(text::BODY).text_color(p.muted).text_center().child(t(
                        "Capital, a client and the first loan are in. The figures now come from them.",
                        "El capital, un cliente y el primer préstamo ya están. Las cifras ahora salen de ellos.",
                    )))
                    .child(h_flex().pt(px(12.)).child(
                        Button::new("setup-ready-go").small().primary().label(t("Go to my Overview", "Ir a mi Resumen")).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.setup_ready = false;
                                cx.notify();
                            }),
                        ),
                    )),
            )
            .into_any_element()
    }
}

/// The line through `pts` up to point `upto`: straight along a row, a soft
/// curve between rows (the web's `SetupLine`), as points.
fn line_through(pts: &[Point<Pixels>], upto: usize) -> Vec<Point<Pixels>> {
    let mut out = vec![pts[0]];
    for w in pts[..=upto].windows(2) {
        let (a, b) = (w[0], w[1]);
        if (f32::from(b.y) - f32::from(a.y)).abs() < 2. {
            out.push(b);
            continue;
        }
        let mid = (a.y + b.y) / 2.;
        let (c1, c2) = (point(a.x, mid), point(b.x, mid));
        out.extend((1..=24).map(|i| {
            let t = i as f32 / 24.;
            let u = 1. - t;
            let mix = |p0: Pixels, p1: Pixels, p2: Pixels, p3: Pixels| {
                px(u * u * u * f32::from(p0) + 3. * u * u * t * f32::from(p1) + 3. * u * t * t * f32::from(p2) + t * t * t * f32::from(p3))
            };
            point(mix(a.x, c1.x, c2.x, b.x), mix(a.y, c1.y, c2.y, b.y))
        }));
    }
    out
}

fn dist(a: Point<Pixels>, b: Point<Pixels>) -> f32 {
    let (dx, dy) = (f32::from(b.x - a.x), f32::from(b.y - a.y));
    (dx * dx + dy * dy).sqrt()
}

fn length(line: &[Point<Pixels>]) -> f32 {
    line.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// The part of `line` between `from` and `to` along it.
fn part(line: &[Point<Pixels>], from: f32, to: f32) -> Vec<Point<Pixels>> {
    let at = |a: Point<Pixels>, b: Point<Pixels>, k: f32| point(a.x + (b.x - a.x) * k, a.y + (b.y - a.y) * k);
    let mut out = Vec::new();
    let mut walked = 0.;
    for w in line.windows(2) {
        let d = dist(w[0], w[1]);
        let (start, end) = (walked, walked + d);
        walked = end;
        if end < from || d == 0. {
            continue;
        }
        if start > to {
            break;
        }
        if out.is_empty() {
            out.push(at(w[0], w[1], ((from - start) / d).clamp(0., 1.)));
        }
        out.push(at(w[0], w[1], ((to - start) / d).clamp(0., 1.)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn the_setup_is_for_those_who_may_add_capital_and_lend_online_before_the_first_loan() {
        assert!(setup_pending(true, true, true, 0));
        assert!(!setup_pending(false, true, true, 0), "a Manager or Collector");
        assert!(!setup_pending(true, false, true, 0), "offline");
        assert!(!setup_pending(true, true, false, 0), "the business's copy hasn't come yet");
        assert!(!setup_pending(true, true, true, 1), "a loan exists");
    }

    #[test]
    fn the_book_is_ready_once_after_the_first_loan_on_the_business_it_showed_on() {
        let b = |s: &str| Some(s.to_string());
        // A business opened on this PC: empty until its copy comes, then with loans.
        assert_eq!(setup_after(None, false, b("b1"), false), (None, false));
        assert_eq!(setup_after(None, false, b("b1"), true), (None, false), "never shown here: no ready card");
        // Shown, then the first loan saved.
        let (was, ready) = setup_after(None, true, b("b1"), false);
        assert_eq!((was.clone(), ready), (b("b1"), false));
        assert_eq!(setup_after(was.clone(), false, b("b1"), true), (None, true));
        // Gone offline without a loan: remembered, no card.
        assert_eq!(setup_after(was.clone(), false, b("b1"), false), (b("b1"), false));
        // Switched to another business that has loans: forgotten, no card.
        assert_eq!(setup_after(was, false, b("b2"), true), (None, false));
    }

    #[test]
    fn the_next_step_is_the_first_not_done() {
        assert_eq!(setup_state(&[false, false, false]), (0, 0));
        assert_eq!(setup_state(&[true, false, false]), (1, 1));
        assert_eq!(setup_state(&[false, true, false]), (1, 0), "a client before capital: capital is still next");
        assert_eq!(setup_state(&[true, true, true]), (3, 3));
    }

    #[test]
    fn the_line_runs_straight_along_a_row_and_its_parts_add_up() {
        let pts = [point(px(10.), px(20.)), point(px(110.), px(20.)), point(px(210.), px(20.))];
        let line = line_through(&pts, 2);
        assert_eq!(line.len(), 3);
        assert!((length(&line) - 200.).abs() < 0.01);
        let half = part(&line, 0., 100.);
        assert!((length(&half) - 100.).abs() < 0.01);
        let dash = part(&line, 95., 105.);
        assert!((length(&dash) - 10.).abs() < 0.01, "a piece across a corner keeps its length");
        assert!(part(&line, 300., 310.).is_empty());
    }

    #[test]
    fn stacked_steps_are_joined_by_a_curve() {
        let pts = [point(px(20.), px(10.)), point(px(20.), px(110.)), point(px(20.), px(210.))];
        let line = line_through(&pts, 1);
        assert_eq!(line.len(), 25);
        assert!((f32::from(line.last().unwrap().y) - 110.).abs() < 0.01);
    }
}
