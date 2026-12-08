//! Pointer state that outlives a frame, so components can spring between
//! rest and hover instead of snapping.

use std::sync::Arc;

use gpui_kit::*;

/// An id scoped under another ("range" / "hover"), for the extra state a
/// component keeps next to its element.
pub fn scoped(id: &ElementId, part: &'static str) -> ElementId {
    ElementId::NamedChild(Arc::new(id.clone()), part.into())
}

/// Whether the pointer is over the element with this id, and the listener
/// to hand to its `on_hover` so the answer stays current.
pub fn hover_state(id: &ElementId, window: &mut Window, cx: &mut App) -> (bool, impl Fn(&bool, &mut Window, &mut App) + 'static) {
    let state = window.use_keyed_state(scoped(id, "hover"), cx, |_, _| false);
    let now = *state.read(cx);
    let set = move |hovered: &bool, _: &mut Window, cx: &mut App| {
        state.update(cx, |s, cx| {
            if *s != *hovered {
                *s = *hovered;
                cx.notify();
            }
        });
    };
    (now, set)
}

/// A focus handle that belongs to the element with this id.
pub fn focus_state(id: &ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    window.use_keyed_state(scoped(id, "focus"), cx, |_, cx| cx.focus_handle()).read(cx).clone()
}

/// `a` to `b` by `t`, through RGB so greys don't detour through other hues.
pub fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b): (Rgba, Rgba) = (a.into(), b.into());
    let t = t.clamp(0.0, 1.0);
    let l = |x: f32, y: f32| x + (y - x) * t;
    Rgba { r: l(a.r, b.r), g: l(a.g, b.g), b: l(a.b, b.b), a: l(a.a, b.a) }.into()
}

/// The same color with its alpha scaled, for hover fills that fade in from
/// nothing without shifting hue.
pub fn faded(c: Hsla, alpha: f32) -> Hsla {
    Hsla { a: c.a * alpha.clamp(0.0, 1.0), ..c }
}

/// The smallest area a pointer or a finger should have to aim at, the web's
/// 44px (its U8: an invisible area centred on small controls).
pub const REACH: f32 = 44.;

/// How far an area must reach past each side of a control `side` wide or
/// tall to be [`REACH`] across; nothing when it already is.
pub fn reach_pad(side: f32) -> f32 {
    ((REACH - side) / 2.).max(0.)
}

/// An invisible [`REACH`]-wide area laid over a smaller control `w` × `h`
/// (its last child; the control must be `.relative()`). It is absolute, so
/// nothing moves: margins would, since a row sized to its content counts a
/// child with negative margins as nothing wide. The click, tooltip and
/// cursor go on this area, not on the control, or a click would count twice.
pub fn reach(id: impl Into<ElementId>, w: f32, h: f32) -> Stateful<Div> {
    let (x, y) = (reach_pad(w), reach_pad(h));
    div().id(id).absolute().left(px(-x)).right(px(-x)).top(px(-y)).bottom(px(-y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn small_controls_reach_44_and_big_ones_stay() {
        assert_eq!(reach_pad(32.), 6.);
        assert_eq!(reach_pad(28.), 8.);
        assert_eq!(reach_pad(36.), 4.);
        assert_eq!(reach_pad(44.), 0.);
        assert_eq!(reach_pad(48.), 0.);
    }
}
