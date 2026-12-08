//! Splash: the launch splash, as the web app's ("Ticker" with the "Light
//! sweep" wait, `public/splash.js` and `#boot` in its index.html; Visual
//! Evolution P1-4b). On the colour theme's Mist the ring draws itself, the
//! dot lands and the letters of Acervus roll up, Finance under them. If the
//! app is still loading half a second later, a soft light sweeps across the
//! name, and after 10 s a quiet "Still loading…" shows under it. Once the
//! app is ready the screen fades in while the logo flies to the rail's ring
//! (or, with no rail on screen, the logo and name fade away). No fixed
//! minimum: it ends when the app is ready. With Windows' animation effects
//! off, the logo and name show at once and the splash fades in 250 ms.
//!
//! The caller owns the clock (`app::motion`): it keeps the screen back
//! until `SplashPlan::reveal_at` and removes the splash at `ends_at`.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::interact::{faded, mix};
use super::logo::{MarkLook, paint_mark};
use crate::ui::theme::{BootColors, Typeset as _, palette, text};

/// The logo's side (the web's clamp(84px, 14vmin, 108px)).
const TILE: f32 = 104.0;
/// The name's size and the height of each letter's box.
const NAME: f32 = 30.0;
const LETTER_H: f32 = NAME * 1.15;

/// The splash's timing, in time since it started (the web's
/// `acervusSplashPlan`). `still`: Windows' animation effects are off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplashPlan {
    still: bool,
}

impl SplashPlan {
    /// After this long the splash opens even if the app isn't ready: the
    /// screen under it then says what it waits for (the business welcome's
    /// "Getting your businesses…", "Waiting for a connection").
    pub const GIVE_UP: Duration = Duration::from_secs(20);
    /// "Still loading…" shows after this long (with animation effects on).
    const STILL_LOADING: Duration = Duration::from_secs(10);
    /// The logo's flight to the rail's ring.
    const FLIGHT: Duration = Duration::from_millis(900);

    pub fn new(still: bool) -> Self {
        Self { still }
    }

    pub fn still(self) -> bool {
        self.still
    }

    /// The ring has drawn, the dot landed, the name rolled up.
    pub fn logo_done(self) -> Duration {
        ms(if self.still { 350 } else { 1350 })
    }

    /// The sweep starts only after half a second of real waiting, so a near
    /// miss never flashes it.
    pub fn wait_at(self) -> Duration {
        self.logo_done() + ms(500)
    }

    /// When "Still loading…" shows. Without animation nothing moves to say
    /// the app is working, so it shows as soon as the wait is real.
    pub fn line_at(self) -> Duration {
        if self.still { self.wait_at() } else { Self::STILL_LOADING }
    }

    /// When it opens, for an app ready at `ready`: never before the logo is
    /// done, and a breath after it (longer after a real wait).
    pub fn reveal_at(self, ready: Duration) -> Duration {
        let breath = |m| if self.still { Duration::ZERO } else { ms(m) };
        if ready > self.wait_at() { ready + breath(180) } else { ready.max(self.logo_done()) + breath(120) }
    }

    /// How long the opening takes.
    pub fn reveal(self) -> Duration {
        ms(if self.still { 250 } else { 1050 })
    }

    /// When the splash is gone.
    pub fn ends_at(self, ready: Duration) -> Duration {
        self.reveal_at(ready) + self.reveal()
    }
}

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[derive(IntoElement)]
pub struct Splash {
    plan: SplashPlan,
    /// Time since it started.
    at: Duration,
    /// When the app was ready, if it is.
    ready: Option<Duration>,
    /// The rail's ring this frame (its bounds), to fly to.
    target: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// "Still loading…", in the app's language.
    line: SharedString,
}

impl Splash {
    pub fn new(
        plan: SplashPlan,
        at: Duration,
        ready: Option<Duration>,
        target: Rc<Cell<Option<Bounds<Pixels>>>>,
        line: impl Into<SharedString>,
    ) -> Self {
        Self { plan, at, ready, target, line: line.into() }
    }
}

/// A CSS cubic-bezier(x1, y1, x2, y2) easing at `t`.
fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let at = |a: f32, b: f32, s: f32| 3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s.powi(3);
    // x grows with s on every curve used here, so halving finds it.
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if at(x1, x2, mid) < t { lo = mid } else { hi = mid }
    }
    at(y1, y2, (lo + hi) / 2.0)
}

/// Progress of a step that starts at `from` seconds and lasts `len`.
fn step(s: f32, from: f32, len: f32) -> f32 {
    ((s - from) / len).clamp(0.0, 1.0)
}

/// Quick, then a long soft landing (the web's cubic-bezier(0.16, 1, 0.3, 1)).
fn land(t: f32) -> f32 {
    bezier(0.16, 1.0, 0.3, 1.0, t)
}

/// CSS `ease` and `ease-in-out`.
fn ease(t: f32) -> f32 {
    bezier(0.25, 0.1, 0.25, 1.0, t)
}
fn ease_in_out(t: f32) -> f32 {
    bezier(0.42, 0.0, 0.58, 1.0, t)
}

/// The dot at `t` of its landing: (how much it shows, its size). It grows
/// a little past its size, then settles (the web's `boot-dot`).
fn dot(t: f32) -> (f32, f32) {
    if t < 0.7 {
        let e = land(t / 0.7);
        (e, 0.3 + 0.82 * e)
    } else {
        (1.0, 1.12 - 0.12 * land((t - 0.7) / 0.3))
    }
}

/// How lit letter `i` is at `s`, `from` seconds being when the sweep
/// started: a 2.6 s wave, each letter 75 ms after the one before (the web's
/// `boot-sweep`: lit at 12%, back by 30%).
fn sweep(s: f32, from: f32, i: usize) -> f32 {
    let phase = s - from - 0.075 * i as f32;
    if phase < 0.0 {
        return 0.0;
    }
    let f = (phase / 2.6).fract();
    if f < 0.12 {
        ease_in_out(f / 0.12)
    } else if f < 0.3 {
        1.0 - ease_in_out((f - 0.12) / 0.18)
    } else {
        0.0
    }
}

/// Bounds from `a` to `b` by `t`.
fn between(a: Bounds<Pixels>, b: Bounds<Pixels>, t: f32) -> Bounds<Pixels> {
    let l = |x: Pixels, y: Pixels| x + (y - x) * t;
    Bounds {
        origin: point(l(a.origin.x, b.origin.x), l(a.origin.y, b.origin.y)),
        size: size(l(a.size.width, b.size.width), l(a.size.height, b.size.height)),
    }
}

impl RenderOnce for Splash {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // The splash runs on the app's clock, so it asks for every frame.
        window.request_animation_frame();
        let c: BootColors = palette(cx).boot();
        let plan = self.plan;
        let still = plan.still();
        let s = self.at.as_secs_f32();
        let open = self.ready.map(|r| plan.reveal_at(r).as_secs_f32());
        // Time since it started to open (negative before).
        let k = open.map_or(f32::MIN, |o| s - o);
        let opening = k >= 0.0;
        // The light sweeps only when the app took longer than the logo.
        let wait_at = plan.wait_at().as_secs_f32();
        let sweeping = !still && self.ready.is_none_or(|r| r > plan.wait_at());
        let flies = opening && !still;

        // With animation effects off, everything shows at once.
        let shown = |from: f32, len: f32, curve: fn(f32) -> f32| if still { 1.0 } else { curve(step(s, from, len)) };
        let draw = shown(0.0, 0.6, |t| bezier(0.4, 0.0, 0.2, 1.0, t));
        let ring_in = shown(0.0, 0.036, |t| t);
        let (dot_in, dot_size) = if still { (1.0, 1.0) } else { dot(step(s, 0.52, 0.36)) };
        // The whole splash fades when still; else the ground fades as the logo flies.
        let fade = if still && opening { 1.0 - ease(step(k, 0.0, 0.25)) } else { 1.0 };
        let ground = if opening && !still { 1.0 - bezier(0.4, 0.0, 0.2, 1.0, step(k, 0.16, 0.62)) } else { 1.0 };
        let words = if opening && !still { 1.0 - bezier(0.0, 0.0, 0.58, 1.0, step(k, 0.0, 0.24)) } else { 1.0 };
        // With no rail to fly to, the logo goes with the words.
        let fades = if flies { 1.0 - bezier(0.0, 0.0, 0.58, 1.0, step(k, 0.0, 0.3)) } else { 1.0 };
        let flight = if flies { bezier(0.65, 0.0, 0.35, 1.0, step(k, 0.0, SplashPlan::FLIGHT.as_secs_f32())) } else { 0.0 };
        // Halfway there the ring takes the rail's white.
        let tinted = if flies { ease(step(k, 0.34, 0.35)) } else { 0.0 };

        let ink = c.ink;
        let target = self.target;
        let mark = canvas(
            |_, _, _| {},
            move |b, _, window, _| {
                // The rail is laid out by now (it is set while laying out, this frame).
                let (tile, logo, tinted) = match target.get().filter(|_| flies) {
                    Some(to) => (between(b, to, flight), 1.0, tinted),
                    None => (b, fades, 0.0),
                };
                let color = faded(mix(ink, white(), tinted), logo);
                paint_mark(
                    window,
                    tile,
                    MarkLook {
                        tile: transparent_black(),
                        edge: None,
                        ring: faded(color, ring_in),
                        dot: faded(color, dot_in),
                        draw,
                        dot_scale: dot_size,
                    },
                );
            },
        )
        .flex_none()
        .size(px(TILE));

        let (word, sub) = crate::APP_NAME.split_once(' ').unwrap_or((crate::APP_NAME, ""));
        let letters = word.chars().enumerate().map(|(i, ch)| {
            let rise = shown(0.42 + 0.06 * i as f32, 0.44, land);
            let lit = if sweeping && s >= wait_at { sweep(s, wait_at, i) } else { 0.0 };
            div()
                .h(px(LETTER_H))
                .overflow_hidden()
                .child(div().relative().top(px(1.5 * LETTER_H * (1.0 - rise))).text_color(mix(ink, c.lit, lit)).child(ch.to_string()))
        });
        let name = h_flex().typeset(text::HERO_FIGURE).text_size(px(NAME)).line_height(px(LETTER_H)).children(letters);
        let finance = h_flex()
            .gap(px(4.5))
            .text_size(px(10.5))
            .line_height(px(14.))
            .font_weight(FontWeight::NORMAL)
            .text_color(faded(ink, 0.72 * shown(0.95, 0.4, ease)))
            .children(sub.to_uppercase().chars().map(|ch| div().child(ch.to_string())));
        let line_at = plan.line_at().as_secs_f32();
        // Only for a wait that reached it; once shown it stays until the words go.
        let line = if self.ready.is_some_and(|r| r < plan.line_at()) {
            0.0
        } else if still {
            f32::from(s >= line_at)
        } else {
            ease(step(s, line_at, 0.24))
        };
        let status = div()
            .min_h(px(18.))
            .mt(px(14.))
            .text_size(px(12.5))
            .line_height(px(18.))
            .text_color(faded(ink, 0.8 * line))
            .child(self.line.clone());

        let (from, to, angle) = c.wash;
        div()
            .id("launch-splash")
            .absolute()
            .inset_0()
            .overflow_hidden()
            // It takes the clicks until it opens.
            .when(!opening, |d| d.occlude())
            .opacity(fade)
            .child(div().absolute().inset_0().bg(c.ground).opacity(ground).child(div().size_full().bg(linear_gradient(
                angle,
                linear_color_stop(from, 0.),
                linear_color_stop(to, 1.),
            ))))
            .child(
                v_flex()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .child(mark)
                    .child(v_flex().items_center().gap(px(3.)).mt(px(20.)).opacity(words).child(name).child(finance).child(status)),
            )
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn bezier_matches_its_ends_and_the_linear_curve() {
        assert!(bezier(0.7, 0.0, 0.2, 1.0, 0.0).abs() < 1e-4);
        assert!((bezier(0.7, 0.0, 0.2, 1.0, 1.0) - 1.0).abs() < 1e-4);
        assert!((bezier(1. / 3., 1. / 3., 2. / 3., 2. / 3., 0.4) - 0.4).abs() < 1e-3);
    }

    #[test]
    fn it_opens_when_the_app_is_ready_never_on_a_timer() {
        let plan = SplashPlan::new(false);
        // Ready before the logo is done: it opens a breath after the logo.
        assert_eq!(plan.reveal_at(ms(200)), ms(1470));
        assert_eq!(plan.ends_at(ms(200)), ms(2520));
        // Ready while the logo finishes: a breath after ready.
        assert_eq!(plan.reveal_at(ms(1600)), ms(1720));
        // A long wait: it opens 180 ms after ready, whenever that is.
        assert_eq!(plan.reveal_at(ms(6000)), ms(6180));
        assert_eq!(plan.reveal_at(ms(15_000)), ms(15_180));
        // Nothing is added after the app is ready beyond the breath and the opening.
        for ready in [0, 900, 1350, 1850, 1851, 4000, 12_000] {
            let ready = ms(ready);
            assert!(plan.reveal_at(ready) >= ready);
            assert!(plan.reveal_at(ready) <= ready.max(plan.logo_done()) + ms(180));
        }
    }

    #[test]
    fn the_wait_shows_its_light_then_its_words() {
        let plan = SplashPlan::new(false);
        assert_eq!(plan.wait_at(), ms(1850));
        assert_eq!(plan.line_at(), ms(10_000));
        assert!(plan.line_at() < SplashPlan::GIVE_UP);
        // The sweep: dark until it starts, lit a moment later, letter by letter.
        assert_eq!(sweep(1.0, 1.85, 0), 0.0);
        let peak = 1.85 + 2.6 * 0.12;
        assert!((sweep(peak, 1.85, 0) - 1.0).abs() < 1e-3);
        assert!(sweep(peak, 1.85, 3) < 1.0, "later letters light later");
        assert_eq!(sweep(1.85 + 2.6 * 0.5, 1.85, 0), 0.0, "dark between waves");
    }

    #[test]
    fn without_animation_it_is_a_short_crossfade() {
        let plan = SplashPlan::new(true);
        assert_eq!(plan.logo_done(), ms(350));
        assert_eq!(plan.reveal(), ms(250));
        assert_eq!(plan.reveal_at(ms(0)), ms(350));
        assert_eq!(plan.reveal_at(ms(2000)), ms(2000));
        assert_eq!(plan.ends_at(ms(0)), ms(600));
        // Nothing moves, so the words say it is working.
        assert_eq!(plan.line_at(), plan.wait_at());
    }

    #[test]
    fn the_dot_grows_past_its_size_then_settles() {
        let (shown, size) = dot(0.0);
        assert!(shown.abs() < 1e-3 && (size - 0.3).abs() < 1e-3);
        assert!((dot(0.7).1 - 1.12).abs() < 1e-3);
        assert!((dot(1.0).1 - 1.0).abs() < 1e-3);
        assert_eq!(dot(1.0).0, 1.0);
    }
}
