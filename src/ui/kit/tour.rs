//! Tour: the quick look's overlay (2026-11-10; the web's src/ui/tour.tsx and
//! src/first-run.css since Visual Evolution P1-10a). The page dims; what a
//! step explains stays lit with a ring and a soft glow (GPUI has no blur: a
//! shadow), a line draws from the card to it, and the card shows its group
//! ("Your numbers"…) and the steps as linked groups of dots, with Back, Next
//! and Skip tutorial under it. Nothing behind takes clicks while it shows.
//!
//! Elements a step can point at mark themselves with `tour_mark(key, …)`,
//! which records where they were drawn into `TourTargets`; the overlay reads
//! those places on the next frame (the card too, for the line).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Button, Callback};
use crate::i18n::t;
use crate::ui::theme::{Elevation, Typeset as _, elevation, palette, space, text};

/// Where each marked element was drawn, by its key: the last frame's
/// (read) and this frame's (written as it is drawn), so something no longer
/// shown is forgotten after one frame.
#[derive(Clone, Default)]
pub struct TourTargets(Rc<RefCell<Places>>);

#[derive(Default)]
struct Places {
    seen: HashMap<&'static str, Bounds<Pixels>>,
    now: HashMap<&'static str, Bounds<Pixels>>,
}

impl TourTargets {
    pub fn get(&self, key: &str) -> Option<Bounds<Pixels>> {
        self.0.borrow().seen.get(key).copied()
    }
    /// A new frame: what was drawn becomes what is read.
    pub fn next_frame(&self) {
        let mut p = self.0.borrow_mut();
        p.seen = std::mem::take(&mut p.now);
    }
}

/// An empty layer over its parent (which must be \`relative\`) that records
/// where the parent was drawn, for the tour to point at.
pub fn tour_mark(key: &'static str, targets: &TourTargets) -> impl IntoElement {
    let targets = targets.clone();
    canvas(
        move |bounds, _, _| {
            targets.0.borrow_mut().now.insert(key, bounds);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// One step: what it points at (the first key drawn), or nothing for a card
/// in the middle, and the part of the quick look it belongs to.
pub struct TourStep {
    pub targets: &'static [&'static str],
    pub title: &'static str,
    pub text: &'static str,
    pub group: Option<&'static str>,
}

/// One part of a new owner's welcome (the web's `.tour-parts li`): its
/// name, a note under it, and whether it must be done.
pub struct TourPart {
    pub title: &'static str,
    pub note: &'static str,
    pub must: bool,
}

/// A new owner's welcome in place of the first card (Visual Evolution
/// P1-10b): who it greets, the parts ahead linked, and its own Skip.
pub struct TourWelcome {
    pub title: SharedString,
    pub text: SharedString,
    pub parts: Vec<TourPart>,
    pub skip: &'static str,
}

/// The last card's words and button when something follows the tour.
pub struct TourFinish {
    pub title: &'static str,
    pub text: &'static str,
    pub button: &'static str,
}

/// A dot in the progress: a step already seen, this one, or one to come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dot {
    Past,
    On,
    Next,
}

/// One group of the progress (the web's `chain`): its dots, and whether
/// the step shown is in it.
#[derive(Debug, PartialEq, Eq)]
pub struct Link {
    pub dots: Vec<Dot>,
    pub current: bool,
}

/// The middle steps' groups as linked groups of dots, step `at` (counted
/// from 0 among them) on.
pub fn chain(groups: &[Option<&str>], at: usize) -> Vec<Link> {
    let mut out: Vec<(Option<&str>, Link)> = Vec::new();
    for (i, g) in groups.iter().enumerate() {
        let dot = match i.cmp(&at) {
            std::cmp::Ordering::Less => Dot::Past,
            std::cmp::Ordering::Equal => Dot::On,
            std::cmp::Ordering::Greater => Dot::Next,
        };
        match out.last_mut() {
            Some((label, link)) if label == g => link.dots.push(dot),
            _ => out.push((*g, Link { dots: vec![dot], current: false })),
        }
        if i == at
            && let Some((_, link)) = out.last_mut()
        {
            link.current = true;
        }
    }
    out.into_iter().map(|(_, l)| l).collect()
}

/// The card's width, the room kept around what it points at, and the gap
/// between them (the web's).
const CARD_W: f32 = 340.;
/// The welcome's wider card (the web's `.tour-card.welcome`).
const WELCOME_W: f32 = 460.;
const PAD: f32 = 8.;
const GAP: f32 = 34.;
/// About how tall a card is, until it has been drawn once.
const CARD_H: f32 = 190.;
/// How long the line takes to draw.
const DRAW: Duration = Duration::from_millis(420);
/// The card marks itself under this key, for the line.
const CARD_KEY: &str = "tour-card";

/// Moves the tour to a step.
type GoTo = Rc<dyn Fn(usize, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Tour {
    steps: Rc<Vec<TourStep>>,
    at: usize,
    targets: TourTargets,
    on_at: GoTo,
    on_skip: Callback,
    on_finish: Callback,
    settled: bool,
    backward: bool,
    since: Duration,
    welcome: Option<TourWelcome>,
    finish: Option<TourFinish>,
}

impl Tour {
    pub fn new(
        steps: Rc<Vec<TourStep>>,
        at: usize,
        targets: TourTargets,
        on_at: impl Fn(usize, &mut Window, &mut App) + 'static,
        on_skip: Callback,
        on_finish: Callback,
    ) -> Self {
        Self {
            steps,
            at,
            targets,
            on_at: Rc::new(on_at),
            on_skip,
            on_finish,
            settled: true,
            backward: false,
            since: DRAW,
            welcome: None,
            finish: None,
        }
    }

    /// False for the first frames after the screen changed: what the steps
    /// point at may not be read yet, so none is skipped as missing.
    pub fn settled(mut self, settled: bool) -> Self {
        self.settled = settled;
        self
    }

    /// The person went Back: a step with nothing to point at is skipped
    /// backwards.
    pub fn backward(mut self, backward: bool) -> Self {
        self.backward = backward;
        self
    }

    /// How long this step has shown, so its line draws in.
    pub fn since(mut self, since: Duration) -> Self {
        self.since = since;
        self
    }

    /// A new owner's welcome in place of the first card.
    pub fn welcome_as(mut self, welcome: Option<TourWelcome>) -> Self {
        self.welcome = welcome;
        self
    }

    /// Other words and button on the last card.
    pub fn finish_as(mut self, finish: Option<TourFinish>) -> Self {
        self.finish = finish;
        self
    }

    /// Where step \`at\` points, if it points at something drawn.
    fn target(&self, at: usize) -> Option<Bounds<Pixels>> {
        self.steps.get(at)?.targets.iter().find_map(|k| self.targets.get(k))
    }
}

/// Where the card goes: beside what it explains when there is room, else
/// under or over it; never over it (the web's).
fn place(b: Bounds<Pixels>, ch: f32, vw: f32, vh: f32) -> (f32, f32) {
    let (x, y, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
    let mid = (y + h / 2. - ch / 2.).clamp(12., (vh - ch - 12.).max(12.));
    if vw >= 700. && x + w + GAP + CARD_W < vw - 12. {
        return (x + w + GAP, mid);
    }
    if vw >= 700. && x - GAP - CARD_W > 12. {
        return (x - GAP - CARD_W, mid);
    }
    let left = (x + w / 2. - CARD_W / 2.).clamp(12., (vw - CARD_W - 12.).max(12.));
    let top = if y + h + GAP + ch < vh - 12. { y + h + GAP } else { (y - GAP - ch).max(12.) };
    (left, top)
}

/// The line from the card's side nearest the target to the target's edge,
/// as a soft curve: its start, two control points and its end.
fn wire(c: Bounds<Pixels>, r: Bounds<Pixels>) -> Option<[Point<Pixels>; 4]> {
    let (cl, ct, cw, ch) = (f32::from(c.origin.x), f32::from(c.origin.y), f32::from(c.size.width), f32::from(c.size.height));
    let (rl, rt, rw, rh) = (f32::from(r.origin.x), f32::from(r.origin.y), f32::from(r.size.width), f32::from(r.size.height));
    let (cr, cb, rr, rb) = (cl + cw, ct + ch, rl + rw, rt + rh);
    let tx = (cl + cw / 2.).clamp(rl + 14., (rr - 14.).max(rl + 14.));
    let ty = (ct + ch / 2.).clamp(rt + 14., (rb - 14.).max(rt + 14.));
    let side_y = ty.clamp(ct + 24., (cb - 24.).max(ct + 24.));
    let side_x = tx.clamp(cl + 24., (cr - 24.).max(cl + 24.));
    let (s, e) = if cl > rr + 8. {
        ((cl, side_y), (rr + PAD, ty))
    } else if cr < rl - 8. {
        ((cr, side_y), (rl - PAD, ty))
    } else if ct > rb + 8. {
        ((side_x, ct), (tx, rb + PAD))
    } else if cb < rt - 8. {
        ((side_x, cb), (tx, rt - PAD))
    } else {
        return None;
    };
    let sideways = (s.0 - e.0).abs() > (s.1 - e.1).abs();
    let (mx, my) = ((s.0 + e.0) / 2., (s.1 + e.1) / 2.);
    let (a, b) = if sideways { ((mx, s.1), (mx, e.1)) } else { ((s.0, my), (e.0, my)) };
    let pt = |(x, y): (f32, f32)| point(px(x), px(y));
    Some([pt(s), pt(a), pt(b), pt(e)])
}

/// The point at `t` along a cubic curve.
fn along(c: &[Point<Pixels>; 4], t: f32) -> Point<Pixels> {
    let u = 1. - t;
    let mix = |f: fn(&Point<Pixels>) -> Pixels| {
        px(u * u * u * f32::from(f(&c[0]))
            + 3. * u * u * t * f32::from(f(&c[1]))
            + 3. * u * t * t * f32::from(f(&c[2]))
            + t * t * t * f32::from(f(&c[3])))
    };
    point(mix(|p| p.x), mix(|p| p.y))
}

/// A rounded rectangle as a closed sub-path (corners as cubic curves).
fn rounded(b: &mut PathBuilder, r: Bounds<Pixels>, radius: f32) {
    let (l, t) = (f32::from(r.origin.x), f32::from(r.origin.y));
    let (rt, bt) = (l + f32::from(r.size.width), t + f32::from(r.size.height));
    // Never more than half the shorter side, so the corners can't cross.
    let radius = radius.min((rt - l).min(bt - t) / 2.).max(0.);
    let k = radius * 0.4477; // 1 - 0.5523: how far the handles sit from the corner
    let p = |x: f32, y: f32| point(px(x), px(y));
    b.move_to(p(l + radius, t));
    b.line_to(p(rt - radius, t));
    b.cubic_bezier_to(p(rt, t + radius), p(rt - k, t), p(rt, t + k));
    b.line_to(p(rt, bt - radius));
    b.cubic_bezier_to(p(rt - radius, bt), p(rt, bt - k), p(rt - k, bt));
    b.line_to(p(l + radius, bt));
    b.cubic_bezier_to(p(l, bt - radius), p(l + k, bt), p(l, bt - k));
    b.line_to(p(l, t + radius));
    b.cubic_bezier_to(p(l + radius, t), p(l, t + k), p(l + k, t));
    b.close();
}

/// `r` grown by `by` on every side.
fn grown(r: Bounds<Pixels>, by: f32) -> Bounds<Pixels> {
    Bounds::new(point(r.origin.x - px(by), r.origin.y - px(by)), size(r.size.width + px(by * 2.), r.size.height + px(by * 2.)))
}

/// The radius of the lit hole (the web's 22 with its 8 of room).
const HOLE_R: f32 = 18.;

/// A filled dot.
fn dot(window: &mut Window, at: Point<Pixels>, r: f32, color: Hsla) {
    window.paint_quad(fill(Bounds::centered_at(at, size(px(r * 2.), px(r * 2.))), color).corner_radii(px(r)));
}

/// The page dimmed around `hole` (rounded by `radius`), with a soft glow and
/// a 3px ring in `ink` round it (the web's `.tour-ring`). GPUI's shadows fill
/// their box, so all of it is drawn as paths.
fn spotlight(hole: Bounds<Pixels>, radius: f32, ink: Hsla, dim: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let mut veil = PathBuilder::fill().with_style(PathStyle::Fill(FillOptions::even_odd()));
            rounded(&mut veil, grown(bounds, 1.), 0.);
            rounded(&mut veil, hole, radius);
            if let Ok(path) = veil.build() {
                window.paint_path(path, dim);
            }
            // The glow: rings fading outwards.
            for k in 0..7 {
                let by = 4. + k as f32 * 2.5;
                let mut g = PathBuilder::stroke(px(2.5));
                rounded(&mut g, grown(hole, by), radius + by);
                if let Ok(path) = g.build() {
                    window.paint_path(path, ink.opacity(0.22 * (1. - k as f32 / 7.)));
                }
            }
            let mut ring = PathBuilder::stroke(px(3.));
            rounded(&mut ring, grown(hole, 1.5), radius + 1.5);
            if let Ok(path) = ring.build() {
                window.paint_path(path, ink);
            }
        },
    )
    .absolute()
    .inset_0()
}

/// A layer over the window that dims all but `target` (lit as the tour lights
/// a step, `radius` being the target's own corners) and takes the clicks
/// around it, so only what is lit can be used; the page still scrolls under
/// it. The setup's must-do (Visual Evolution P1-10b).
pub fn spotlight_only(target: Bounds<Pixels>, radius: f32, palette: &crate::ui::theme::Palette) -> Div {
    let hole = grown(target, PAD);
    // Clicks are taken up to the target's own edge, not the lit room round it.
    let (l, t, r, b) = (target.origin.x, target.origin.y, target.origin.x + target.size.width, target.origin.y + target.size.height);
    let block = |id: &'static str| div().id(id).absolute().block_mouse_except_scroll();
    div()
        .absolute()
        .inset_0()
        .child(spotlight(hole, radius + PAD, palette.primary().fill, palette.tour_dim()))
        .child(block("spot-top").left_0().right_0().top_0().h(t.max(px(0.))))
        .child(block("spot-bottom").left_0().right_0().bottom_0().top(b))
        .child(block("spot-left").left_0().top(t).h(target.size.height).w(l.max(px(0.))))
        .child(block("spot-right").right_0().top(t).h(target.size.height).left(r))
}

/// A new owner's welcome: the parts ahead, numbered and linked, the one that
/// must be done in the primary colour with a "Must do" mark (the web's
/// `.tour-parts`).
fn parts(p: &crate::ui::theme::Palette, ink: Hsla, parts: &[TourPart]) -> Div {
    let primary = p.primary();
    v_flex().pt(px(12.)).children(parts.iter().enumerate().map(|(i, part)| {
        let (bg, fg) = if part.must { (primary.fill, primary.ink) } else { (p.accent_tint, p.accent_text) };
        h_flex()
            .relative()
            .items_start()
            .gap(px(12.))
            .py(px(8.))
            // The link from the part above, under this part's number.
            .when(i > 0, |d| {
                d.child(div().absolute().left(px(16.)).top(px(-8.)).h(px(24.)).w(px(2.)).rounded(px(1.)).bg(ink.opacity(0.45)))
            })
            .child(
                h_flex()
                    .flex_none()
                    .size(px(34.))
                    .rounded_full()
                    .justify_center()
                    .bg(bg)
                    .text_color(fg)
                    .typeset(text::HEADING)
                    .font_features(crate::ui::theme::tabular())
                    .child((i + 1).to_string()),
            )
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(h_flex().gap(px(6.)).child(div().typeset(text::HEADING).text_color(p.text).child(part.title)).when(
                        part.must,
                        |d| {
                            d.child(
                                div()
                                    .flex_none()
                                    .px(px(8.))
                                    .py(px(1.))
                                    .rounded_full()
                                    .bg(p.warning_tint)
                                    .text_color(p.warning)
                                    .typeset(text::MICRO)
                                    .font_weight(FontWeight::BOLD)
                                    .child(t("Must do", "Obligatorio")),
                            )
                        },
                    ))
                    .child(div().typeset(text::BODY).text_color(p.muted).child(part.note)),
            )
    }))
}

impl RenderOnce for Tour {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let calm = cx.reduce_motion();
        // The web's ring is its accent, Ocean in Midnight: here `primary`.
        let ink = p.primary().fill;
        let n = self.steps.len();
        let at = self.at.min(n.saturating_sub(1));
        let step = &self.steps[at];
        let last = at + 1 == n;
        let middle = at > 0 && !last;
        let target = self.target(at);
        // A step that points at something not on this screen (hidden by
        // Arrange, say) moves on by itself.
        if self.settled && !step.targets.is_empty() && target.is_none() && !last {
            let on_at = self.on_at.clone();
            let to = if self.backward && at > 0 { at - 1 } else { at + 1 };
            window.on_next_frame(move |w, cx| on_at(to, w, cx));
        }
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));

        // The steps as linked groups of dots (the web's `.tour-chain`).
        let progress = middle.then(|| {
            let groups: Vec<_> = self.steps[1..n - 1].iter().map(|s| s.group).collect();
            let links = chain(&groups, at - 1);
            let line = |past: bool| div().w(px(9.)).h(px(2.)).mx(px(3.)).rounded(px(1.)).bg(if past { ink.opacity(0.6) } else { p.border });
            h_flex().children(links.iter().enumerate().map(|(i, l)| {
                let past = i > 0 && links[i - 1].dots.iter().all(|d| *d == Dot::Past);
                h_flex().when(i > 0, |d| d.child(line(past))).child(
                    h_flex()
                        .gap(px(3.))
                        .px(px(4.))
                        .py(px(3.))
                        .rounded_full()
                        .bg(if l.current { p.accent_tint } else { p.raised })
                        .children(l.dots.iter().map(|d| {
                            div().h(px(6.)).w(px(if *d == Dot::On { 15. } else { 6. })).rounded(px(3.)).bg(match d {
                                Dot::On => ink,
                                Dot::Past => ink.opacity(0.55),
                                Dot::Next => p.border,
                            })
                        })),
                )
            }))
        });
        let welcome = self.welcome.as_ref().filter(|_| at == 0);
        let finish_as = self.finish.as_ref().filter(|_| last);
        let skip_link = |id: &'static str, label: &'static str, skip: Callback| {
            div()
                .id(id)
                .typeset(text::CAPTION)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted)
                .cursor_pointer()
                .hover(|s| s.text_color(p.text))
                .child(label)
                .on_click(move |_, w, cx| skip(w, cx))
        };
        let (on_at, finish, back) = (self.on_at.clone(), self.on_finish.clone(), self.on_at.clone());
        let acts = h_flex()
            .gap(px(space::S))
            .pt(px(space::M))
            .children(progress)
            .when(at == 0, |d| {
                d.child(skip_link("tour-skip", welcome.map_or(t("Skip tutorial", "Saltar el recorrido"), |w| w.skip), self.on_skip.clone()))
            })
            .child(div().flex_1())
            .when(at > 1 && !last, |d| {
                d.child(Button::new("tour-back").small().label(t("Back", "Atrás")).on_click(move |_, w, cx| back(at - 1, w, cx)))
            })
            .child(if last {
                Button::new("tour-finish")
                    .small()
                    .primary()
                    .label(finish_as.map_or(t("Finish", "Terminar"), |f| f.button))
                    .on_click(move |_, w, cx| finish(w, cx))
            } else {
                Button::new("tour-next")
                    .small()
                    .primary()
                    .label(if at == 0 { t("Start", "Empezar") } else { t("Next", "Siguiente") })
                    .on_click(move |_, w, cx| on_at(at + 1, w, cx))
            });
        let chip = step.group.filter(|_| middle).map(|g| {
            div()
                .flex_none()
                .px(px(8.))
                .py(px(1.))
                .rounded_full()
                .bg(p.accent_tint)
                .text_color(p.accent_text)
                .typeset(text::CAPTION)
                .font_weight(FontWeight::SEMIBOLD)
                .child(g)
        });
        let cw = if welcome.is_some() { WELCOME_W.min(vw - 32.) } else { CARD_W };
        let title: SharedString = match (welcome, finish_as) {
            (Some(w), _) => w.title.clone(),
            (_, Some(f)) => f.title.into(),
            _ => step.title.into(),
        };
        let words: SharedString = match (welcome, finish_as) {
            (Some(w), _) => w.text.clone(),
            (_, Some(f)) => f.text.into(),
            _ => step.text.into(),
        };
        let card = v_flex()
            .id("tour-card")
            .absolute()
            .w(px(cw))
            .p(px(if welcome.is_some() { 22. } else { space::L }))
            .gap(px(4.))
            .rounded(px(16.))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .shadow(elevation(&p, Elevation::Floating))
            .occlude()
            .children(chip.map(|c| h_flex().child(c)))
            .child(div().typeset(if welcome.is_some() { text::WELCOME_TITLE } else { text::SHEET_TITLE }).text_color(p.text).child(title))
            .child(div().typeset(text::BODY).text_color(p.muted).child(words))
            .children(welcome.map(|w| parts(&p, ink, &w.parts)))
            .child(acts)
            .when(middle, |d| {
                d.child(h_flex().pt(px(6.)).child(skip_link(
                    "tour-skip-under",
                    t("Skip tutorial", "Saltar el recorrido"),
                    self.on_skip.clone(),
                )))
            })
            .child(tour_mark(CARD_KEY, &self.targets));
        let ch = self.targets.get(CARD_KEY).map_or(CARD_H, |b| f32::from(b.size.height));
        let card = match target {
            Some(b) => {
                let (left, top) = place(b, ch, vw, vh);
                card.left(px(left)).top(px(top))
            }
            None => card.left(px((vw - cw) / 2.)).top(px(((vh - ch) / 2.).max(12.))),
        };
        // The page steps back: around what is lit (a hole in the dim, then a
        // soft glow and the ring; GPUI's shadows fill their box, so they
        // are drawn), or all of it for a card in the middle.
        let dim = p.tour_dim();
        let lit = target.map(|b| spotlight(grown(b, PAD), HOLE_R, ink, dim));
        // The line, once the card has been drawn where it is now.
        let card_box = self.targets.get(CARD_KEY);
        let reveal = if calm { 1. } else { (self.since.as_secs_f32() / DRAW.as_secs_f32()).clamp(0., 1.) };
        let reveal = 1. - (1. - reveal).powi(3);
        // Not on a step's first frame: the card's place is still the last step's.
        let curve = target.zip(card_box).filter(|_| self.since > Duration::ZERO).and_then(|(r, c)| wire(c, r));
        let line = curve.map(|c| {
            canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    let mut b = PathBuilder::stroke(px(2.));
                    b.move_to(c[0]);
                    let steps = 32;
                    for i in 1..=steps {
                        let t = reveal * i as f32 / steps as f32;
                        b.line_to(along(&c, t));
                    }
                    if let Ok(path) = b.build() {
                        window.paint_path(path, ink);
                    }
                    dot(window, c[0], 3., ink);
                    if reveal >= 1. {
                        dot(window, c[3], 9., ink.opacity(0.4));
                        dot(window, c[3], 4., ink);
                    }
                },
            )
            .absolute()
            .inset_0()
        });
        div()
            .id("tour-layer")
            .absolute()
            .inset_0()
            // Nothing behind takes clicks while the quick look shows (the web's
            // `.tour-block`), but the page still scrolls under it, so a target
            // below the fold can be reached; Skip and Escape always close it.
            .block_mouse_except_scroll()
            .when(target.is_none(), |d| d.bg(dim))
            .children(lit)
            .children(line)
            .child(card)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn the_progress_links_steps_of_one_group() {
        let g = [Some("numbers"), Some("numbers"), Some("doing"), Some("doing"), Some("doing"), Some("finding")];
        let links = chain(&g, 2);
        assert_eq!(links.len(), 3);
        assert_eq!(links[0], Link { dots: vec![Dot::Past, Dot::Past], current: false });
        assert_eq!(links[1], Link { dots: vec![Dot::On, Dot::Next, Dot::Next], current: true });
        assert_eq!(links[2], Link { dots: vec![Dot::Next], current: false });
    }

    #[test]
    fn no_groups_or_one_step_still_make_a_progress() {
        assert!(chain(&[], 0).is_empty());
        let links = chain(&[None, None], 1);
        assert_eq!(links, vec![Link { dots: vec![Dot::Past, Dot::On], current: true }]);
    }

    #[test]
    fn odd_sizes_never_panic_and_the_hole_keeps_its_corners_apart() {
        // A target with no size, a window shorter than the card, the left side.
        let zero = Bounds::new(point(px(50.), px(50.)), size(px(0.), px(0.)));
        let _ = place(zero, 190., 1440., 100.);
        let right_edge = Bounds::new(point(px(1300.), px(400.)), size(px(120.), px(40.)));
        assert_eq!(place(right_edge, 190., 1440., 900.).0, 1300. - GAP - CARD_W);
        // A card over its target draws no line.
        let c = Bounds::new(point(px(40.), px(40.)), size(px(CARD_W), px(190.)));
        assert!(wire(c, zero).is_none());
        // A tiny hole: the radius shrinks to fit.
        let mut b = PathBuilder::fill();
        rounded(&mut b, grown(zero, PAD), HOLE_R);
        assert!(b.build().is_ok());
    }

    #[test]
    fn the_card_sits_beside_what_it_explains_and_never_over_it() {
        let b = Bounds::new(point(px(100.), px(100.)), size(px(200.), px(80.)));
        // Room on the right on a wide window.
        assert_eq!(place(b, 190., 1440., 900.).0, 100. + 200. + GAP);
        // A narrow window: under it.
        let (_, top) = place(b, 190., 600., 900.);
        assert_eq!(top, 180. + GAP);
        // The line goes from the card's side to the target's edge.
        let c = Bounds::new(point(px(334.), px(45.)), size(px(CARD_W), px(190.)));
        let w = wire(c, b).unwrap();
        assert_eq!((f32::from(w[0].x), f32::from(w[3].x)), (334., 300. + PAD));
        assert_eq!(along(&w, 0.), w[0]);
        assert_eq!(along(&w, 1.), w[3]);
    }
}
