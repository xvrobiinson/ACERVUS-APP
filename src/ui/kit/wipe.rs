//! Wipe: when what it shows changes after it first appeared, the new
//! content is uncovered from the left over 640 ms instead of just jumping
//! (the web's `.mask-wipe`, round 8 U6; Visual Evolution P1-8b 4A). Not on
//! the first showing, never with reduced motion. GPUI has no soft masks: the
//! content is clipped twice, the leading 14% at 40%, which reads as a soft
//! edge.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::h_flex;
use gpui_kit::*;

use super::interact::scoped;
use super::motion::ease_out;

/// How long the wipe takes (the web's 640 ms).
pub const WIPE: Duration = Duration::from_millis(640);
/// The soft edge's width, as a share of the content.
const EDGE: f32 = 0.14;

#[derive(IntoElement)]
pub struct Wipe {
    id: ElementId,
    shows: SharedString,
    content: Rc<dyn Fn() -> AnyElement>,
}

/// What was shown last and when it last changed.
struct Seen {
    shows: SharedString,
    changed: Option<Instant>,
}

impl Wipe {
    /// `shows` says what the content shows (the formatted amount), so a
    /// change is noticed; `content` draws it (called more than once).
    pub fn new(id: impl Into<ElementId>, shows: impl Into<SharedString>, content: impl Fn() -> AnyElement + 'static) -> Self {
        Self { id: id.into(), shows: shows.into(), content: Rc::new(content) }
    }
}

/// Notes what a wipe under `id` shows now, for a part that draws it some
/// other way while it hasn't changed (a count-up on its first showing), and
/// says whether a wipe is under way.
pub fn note(id: &ElementId, shows: &SharedString, window: &mut Window, cx: &mut App) -> bool {
    let state = window.use_keyed_state(scoped(id, "seen"), cx, |_, _| Seen { shows: shows.clone(), changed: None });
    state.update(cx, |s, _| s.see(shows, Instant::now()))
}

impl Seen {
    /// Takes what shows at `now` and says whether a wipe is under way: never
    /// for what showed first, from each change for the wipe's length.
    fn see(&mut self, shows: &SharedString, now: Instant) -> bool {
        if &self.shows != shows {
            self.shows = shows.clone();
            self.changed = Some(now);
        }
        self.changed.is_some_and(|at| now.saturating_duration_since(at) < WIPE + Duration::from_millis(60))
    }
}

impl RenderOnce for Wipe {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let shows = self.shows;
        let running = note(&self.id, &shows, window, cx);
        let content = self.content;
        if !running || cx.reduce_motion() {
            return div().child(content()).into_any_element();
        }
        // A new id per amount starts the wipe again when it changes again.
        let key = ElementId::NamedChild(Arc::new(self.id), shows);
        let sizing = div().opacity(0.).child(content());
        let layer = move |share: f32, alpha: f32| {
            h_flex()
                .absolute()
                .top_0()
                .left_0()
                .h_full()
                .w(relative(share.clamp(0.0, 1.0)))
                .overflow_hidden()
                .opacity(alpha)
                .child(div().flex_none().whitespace_nowrap().child(content()))
        };
        // Sized to the content, not to a wider card, so the edge and the
        // timing are the amount's own.
        h_flex()
            .child(div().relative().flex_none().child(sizing).with_animation(
                key,
                Animation::new(WIPE).with_easing(ease_out),
                move |d, t| {
                    let reveal = t * (1.0 + EDGE);
                    d.child(layer(reveal, 0.4)).child(layer(reveal - EDGE, 1.0))
                },
            ))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn wipes_only_after_a_change_and_again_after_the_next() {
        let start = Instant::now();
        let mut seen = Seen { shows: "RD$5.00".into(), changed: None };
        assert!(!seen.see(&"RD$5.00".into(), start), "first showing never wipes");
        let later = start + Duration::from_secs(3);
        assert!(seen.see(&"RD$7.00".into(), later), "a change wipes");
        assert!(seen.see(&"RD$7.00".into(), later + Duration::from_millis(300)));
        assert!(!seen.see(&"RD$7.00".into(), later + Duration::from_secs(1)), "then it ends");
        let again = later + Duration::from_secs(2);
        assert!(seen.see(&"RD$9.00".into(), again), "the next change wipes again");
    }
}
