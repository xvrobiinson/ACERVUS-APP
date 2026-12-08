//! Soft placeholders in the shape of a list's rows while a page waits for
//! the cloud (the web's U9, `src/ui/skeleton.tsx`; Visual Evolution P1-8a).
//! Only past 300 ms, so a fast answer never flashes, and once shown for at
//! least 400 ms, so it never flickers. Windows lists load from this PC, so
//! only pages read from the cloud (Change history) use it.

use std::time::{Duration, Instant};

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use super::interact::faded;
use crate::ui::theme::{Elevation, elevation, palette};

/// How long a load may take before placeholders show.
pub const DELAY: Duration = Duration::from_millis(300);
/// How long placeholders stay once they show.
pub const MIN: Duration = Duration::from_millis(400);

/// What a page waiting for the cloud shows now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// Still under 300 ms: nothing yet.
    Nothing,
    /// The placeholders.
    Skeleton,
    /// The real content.
    Content,
}

/// When a load started and when its placeholders first showed.
#[derive(Clone, Copy, Debug, Default)]
pub struct SkeletonClock {
    started: Option<Instant>,
    shown: Option<Instant>,
}

impl SkeletonClock {
    /// A load starts now.
    pub fn start(&mut self, now: Instant) {
        self.started = Some(now);
        self.shown = None;
    }

    /// What to show at `now` (the web's `skeletonState`); marks when the
    /// placeholders first showed.
    pub fn state(&mut self, loading: bool, now: Instant) -> Wait {
        let wait = if loading {
            match self.started {
                Some(s) if now.duration_since(s) < DELAY => Wait::Nothing,
                _ => Wait::Skeleton,
            }
        } else {
            match self.shown {
                Some(s) if now.duration_since(s) < MIN => Wait::Skeleton,
                _ => Wait::Content,
            }
        };
        if wait == Wait::Skeleton && self.shown.is_none() {
            self.shown = Some(now);
        }
        wait
    }

    /// How long until what shows may change by itself (the page wakes then).
    pub fn wake_in(&self, loading: bool, now: Instant) -> Option<Duration> {
        if loading {
            let s = self.started?;
            (self.shown.is_none()).then(|| DELAY.saturating_sub(now.duration_since(s)))
        } else {
            let s = self.shown?;
            let left = MIN.saturating_sub(now.duration_since(s));
            (!left.is_zero()).then_some(left)
        }
    }
}

/// `rows` placeholder rows: a round mark, two lines and a short one at the
/// end, with a light sweeping across (still with reduced motion).
#[derive(IntoElement)]
pub struct Skeleton {
    id: SharedString,
    rows: usize,
}

impl Skeleton {
    pub fn new(id: impl Into<SharedString>, rows: usize) -> Self {
        Self { id: id.into(), rows }
    }
}

impl RenderOnce for Skeleton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let still = cx.reduce_motion();
        let fill = faded(p.text, 0.08);
        let glow = faded(p.accent, 0.14);
        let id = self.id;
        let bar = move |key: String, w: Option<f32>, h: f32, round: bool| {
            let base = div().relative().overflow_hidden().flex_none().h(px(h)).bg(fill).rounded(px(if round { h / 2. } else { 6. }));
            let base = match w {
                Some(w) => base.w(relative(w)),
                None => base.w(px(h)),
            };
            if still {
                return base.into_any_element();
            }
            let sweep = h_flex()
                .absolute()
                .top_0()
                .bottom_0()
                .w(relative(0.6))
                .child(div().h_full().w(relative(0.5)).bg(linear_gradient(
                    90.,
                    linear_color_stop(transparent_black(), 0.),
                    linear_color_stop(glow, 1.),
                )))
                .child(div().h_full().w(relative(0.5)).bg(linear_gradient(
                    90.,
                    linear_color_stop(glow, 0.),
                    linear_color_stop(transparent_black(), 1.),
                )))
                .with_animation(
                    ElementId::Name(format!("{id}-{key}").into()),
                    Animation::new(Duration::from_millis(1400)).repeat().with_easing(ease_in_out),
                    |d, t| d.left(relative(-0.6 + 1.6 * t)),
                );
            base.child(sweep).into_any_element()
        };
        let rows = (0..self.rows).map(|i| {
            h_flex()
                .w_full()
                .min_h(px(56.))
                .gap(px(12.))
                .px(px(14.))
                .py(px(10.))
                .items_center()
                .rounded(px(16.))
                .bg(p.surface)
                .shadow(elevation(&p, Elevation::Raised))
                .child(bar(format!("dot{i}"), None, 36., true))
                .child(v_flex().flex_1().min_w_0().gap(px(7.)).child(bar(format!("a{i}"), Some(0.7), 12., false)).child(bar(
                    format!("b{i}"),
                    Some(0.4),
                    12.,
                    false,
                )))
                .child(div().flex_none().w(px(84.)).child(bar(format!("c{i}"), Some(1.), 12., false)))
        });
        v_flex().w_full().gap(px(10.)).children(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn a_fast_answer_never_shows_placeholders() {
        let t0 = Instant::now();
        let mut c = SkeletonClock::default();
        c.start(t0);
        assert_eq!(c.state(true, t0 + Duration::from_millis(200)), Wait::Nothing);
        assert_eq!(c.wake_in(true, t0 + Duration::from_millis(200)), Some(Duration::from_millis(100)));
        assert_eq!(c.state(false, t0 + Duration::from_millis(250)), Wait::Content);
    }

    #[test]
    fn placeholders_stay_at_least_400_ms() {
        let t0 = Instant::now();
        let mut c = SkeletonClock::default();
        c.start(t0);
        assert_eq!(c.state(true, t0 + Duration::from_millis(300)), Wait::Skeleton);
        // The answer comes 50 ms later: the placeholders hold until 700 ms.
        let t = t0 + Duration::from_millis(350);
        assert_eq!(c.state(false, t), Wait::Skeleton);
        assert_eq!(c.wake_in(false, t), Some(Duration::from_millis(350)));
        assert_eq!(c.state(false, t0 + Duration::from_millis(700)), Wait::Content);
        assert_eq!(c.wake_in(false, t0 + Duration::from_millis(700)), None);
    }
}
