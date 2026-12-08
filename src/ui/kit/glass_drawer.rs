//! GlassDrawer: a full-height panel from one side of the window, in the
//! drawers' glass, over the whole window faded behind it (the web's profile
//! panel and Team drawer, profile-panel.css; Visual Evolution P1-6). Its
//! inner edge fades into the page. Escape (while its focus is in it), a click
//! on the faded window and the caller's own Close shut it. With Windows'
//! animation effects off it is simply there.
//!
//! The caller lays out its content: the children fill the panel.

use std::rc::Rc;

use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::interact::scoped;
use crate::ui::theme::{motion, palette};

/// How far the panel's inner edge fades into the page (the web's mask).
const EDGE: f32 = 84.;
/// How far it slides in from (the web's `pp-in-l` / `pp-in-r`).
const SLIDE: f32 = 28.;

/// The window's side the drawer comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawerSide {
    Left,
    Right,
}

type CloseHandler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct GlassDrawer {
    id: ElementId,
    side: DrawerSide,
    width: f32,
    focus: Option<FocusHandle>,
    on_close: CloseHandler,
    children: Vec<AnyElement>,
}

impl GlassDrawer {
    pub fn new(id: impl Into<ElementId>, side: DrawerSide, width: f32, on_close: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self { id: id.into(), side, width, focus: None, on_close: Rc::new(on_close), children: Vec::new() }
    }

    /// Keys reach the drawer while this handle has focus; Escape closes it.
    pub fn focus(mut self, handle: FocusHandle) -> Self {
        self.focus = Some(handle);
        self
    }
}

impl ParentElement for GlassDrawer {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements)
    }
}

impl RenderOnce for GlassDrawer {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let g = p.glass();
        let left = self.side == DrawerSide::Left;
        let start = if cx.reduce_motion() { 1.0f32 } else { 0.0 };
        // The inner edge: the tint fading to nothing towards the page.
        let edge = div().flex_none().w(px(EDGE)).h_full().bg(if left {
            linear_gradient(90., linear_color_stop(g.tint, 0.), linear_color_stop(g.clear, 1.))
        } else {
            linear_gradient(90., linear_color_stop(g.clear, 0.), linear_color_stop(g.tint, 1.))
        });
        let solid = div().flex_1().h_full().bg(g.tint);
        let glass = h_flex().absolute().inset_0();
        let glass = if left { glass.child(solid).child(edge) } else { glass.child(edge).child(solid) };
        let (close_key, close_out) = (self.on_close.clone(), self.on_close);
        let panel = div()
            .id(self.id.clone())
            .occlude()
            .absolute()
            .top_0()
            .bottom_0()
            .when(left, |d| d.left_0())
            .when(!left, |d| d.right_0())
            .w(px(self.width))
            .text_color(p.text)
            .when_some(self.focus, |d, f| d.track_focus(&f))
            .on_key_down(move |e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    close_key(w, cx);
                }
            })
            .child(glass)
            .children(self.children)
            .with_spring(scoped(&self.id, "slide"), SpringAnimation::new(motion::GLIDE).to(1.0f32).from(start), move |d, t| {
                let t = t.clamp(0.0, 1.0);
                let off = px(-SLIDE * (1.0 - t));
                if left { d.left(off) } else { d.right(off) }.opacity(t)
            });
        // The whole window fades behind it; a click there closes it and
        // reaches nothing under it.
        let scrim = div()
            .id((self.id.clone(), "scrim"))
            .absolute()
            .inset_0()
            .bg(g.fade)
            .occlude()
            .on_mouse_down(MouseButton::Left, move |_, w, cx| close_out(w, cx))
            .with_spring(scoped(&self.id, "fade"), SpringAnimation::new(motion::GLIDE).to(1.0f32).from(start), |d, t| {
                d.opacity(t.clamp(0.0, 1.0))
            });
        deferred(div().absolute().inset_0().child(scrim).child(panel)).with_priority(2)
    }
}
