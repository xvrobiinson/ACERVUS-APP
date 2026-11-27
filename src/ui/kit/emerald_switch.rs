//! The web's Emerald theme switch (src/ui/theme.tsx `ThemeSwitch`,
//! src/ui/theme-switch.css; owner sign-off D36/D38), drawn natively for the
//! Overview prototype (debug preview only; `ThemePill` hands over to it). Off
//! (light): a chalk track and a pale orb with an Emerald edge. On (dark): a
//! black track lit Emerald from above and the Emerald orb, slid across and
//! turned. GPUI has no radial gradients, so the orb's and the track's light
//! are straight gradients from the top (an accepted limit); the one-off
//! sparkle burst is left out. Colors: `Palette::emerald_switch`.

use gpui_kit::*;

use super::ClickHandler;
use super::interact::scoped;
use crate::ui::theme::{Palette, motion};
use crate::ui::web_icon::web_icon;

/// The orb, its gap and the track's padding and rim (theme-switch.css).
const ORB: f32 = 22.;
const GAP: f32 = 2.;
const PAD: f32 = 3.;
const RIM: f32 = 3.;

fn shadow(color: Hsla, y: f32, blur: f32, spread: f32, inset: bool) -> BoxShadow {
    BoxShadow { color, offset: point(px(0.), px(y)), blur_radius: px(blur), spread_radius: px(spread), inset }
}

/// One switch: `dark` is the theme in use; a click runs `on_toggle`.
pub fn emerald_switch(id: ElementId, dark: bool, tip: SharedString, on_toggle: ClickHandler) -> Stateful<Div> {
    let c = Palette::emerald_switch(dark);
    let track_w = (ORB + GAP) * 2.;
    // The rim around the track, with its soft Emerald light.
    let rim = div()
        .absolute()
        .top(px(-RIM))
        .left(px(-RIM))
        .w(px(track_w + 2. * PAD + 2. * RIM))
        .h(px(ORB + 2. * PAD + 2. * RIM))
        .rounded_full()
        .border_1()
        .bg(c.rim)
        .border_color(c.rim_edge)
        .shadow(if dark {
            vec![shadow(c.rim_shade, 0., 0., 1., false), shadow(c.rim_glow, 0., 14., 0., false)]
        } else {
            vec![shadow(c.rim_shade, 1., 2., 0., false), shadow(c.rim_glow, 0., 8., 0., false)]
        });
    let knob = div()
        .absolute()
        .top(px(PAD))
        .size(px(ORB))
        .rounded_full()
        .border_1()
        .border_color(c.knob_edge)
        .flex()
        .items_center()
        .justify_center()
        .bg(linear_gradient(180., linear_color_stop(c.knob_from, 0.), linear_color_stop(c.knob_to, 1.)))
        .shadow(if dark {
            vec![shadow(c.knob_glow, -1.5, 1.5, 0., true), shadow(c.knob_shade, 0., 3., 4., true)]
        } else {
            vec![shadow(c.knob_glow, -1.5, 1.5, 0., true), shadow(c.knob_shade, 1., 2., 0., false)]
        })
        .child(web_icon("ts_star", c.star, 9.).with_spring(scoped(&id, "turn"), SpringAnimation::new(motion::GLIDE).to(dark), |i, t| {
            i.with_transformation(Transformation::rotate(radians(-225f32.to_radians() * t.0)))
        }))
        .with_spring(scoped(&id, "slide"), SpringAnimation::new(motion::GLIDE).to(dark), move |d, t| {
            d.left(px(PAD + (GAP * 2. + ORB) * t.0))
        });
    let track = div()
        .relative()
        .w(px(track_w + 2. * PAD))
        .h(px(ORB + 2. * PAD))
        .rounded_full()
        .border_1()
        .border_color(c.track_edge)
        .bg(linear_gradient(180., linear_color_stop(c.track_from, 0.), linear_color_stop(c.track_to, 0.8)))
        .child(knob);
    div()
        .id(id)
        .flex_none()
        .relative()
        .py(px(8.))
        .px(px(5.))
        .cursor_pointer()
        .child(div().relative().child(rim).child(track))
        .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx))
        .on_click(move |e, w, cx| on_toggle(e, w, cx))
}
