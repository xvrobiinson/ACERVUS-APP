//! Where the UI tests find an element on screen.
//!
//! GPUI's `debug_selector` records bounds only when GPUI itself is built
//! with debug assertions, so under `cargo test --release` (the release
//! workflow's check) every `debug_bounds` lookup came back empty. A probe
//! records in debug and release test builds alike. Outside the tests it
//! adds nothing.

use gpui_kit::*;

/// Marks an element so tests can find where it was drawn ([`drawn`]).
pub trait Probe: ParentElement + Sized {
    /// Records this element under `name`; the last one drawn wins.
    fn probe(self, name: &'static str) -> Self;
}

impl<E: ParentElement + Sized> Probe for E {
    #[cfg(test)]
    fn probe(self, name: &'static str) -> Self {
        // A layer over the element, out of the layout's flow (the app's
        // `rail_mark` does the same), that only reads its place.
        self.child(canvas(move |bounds, window, cx| record(name, bounds, window, cx), |_, _, _, _| {}).absolute().inset_0())
    }

    #[cfg(not(test))]
    #[inline]
    fn probe(self, _: &'static str) -> Self {
        self
    }
}

/// Where a probed element was last drawn.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub struct Drawn {
    /// Its place and size in the window.
    pub bounds: Bounds<Pixels>,
    /// The part of the window it can show in: the window cut by every
    /// parent that clips (a sheet's surface, a scrolling list).
    pub clip: Bounds<Pixels>,
}

#[cfg(test)]
#[derive(Default)]
struct Drawings(std::collections::HashMap<(WindowId, &'static str), Drawn>);

#[cfg(test)]
impl Global for Drawings {}

#[cfg(test)]
fn record(name: &'static str, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let drawn = Drawn { bounds, clip: window.content_mask().bounds };
    cx.default_global::<Drawings>().0.insert((window.window_handle().window_id(), name), drawn);
}

/// The last drawing of the element probed as `name` in this test window.
/// Each drawing answers once, so asking again needs a new frame: an element
/// that is no longer drawn is never reported from an old one.
#[cfg(test)]
pub fn drawn(cx: &mut VisualTestContext, name: &'static str) -> Option<Drawn> {
    cx.update(|window, cx| {
        let key = (window.window_handle().window_id(), name);
        cx.default_global::<Drawings>().0.remove(&key)
    })
}
