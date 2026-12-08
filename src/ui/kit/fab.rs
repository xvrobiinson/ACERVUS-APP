//! Fab: the round "+" button at the bottom right. A click opens a stack of
//! what can be added above it, the primary action nearest the button
//! (approved 2026-11-05 with the redesign). It closes on a pick, Escape or
//! a click elsewhere. Put it in an absolutely placed corner of the page.

use gpui_kit::assets::IconName;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::ClickHandler;
use super::interact::{faded, hover_state, scoped};
use crate::ui::components::icon;
use crate::ui::theme::{Elevation, Typeset as _, elevation, motion, palette, text};

pub struct FabItem {
    label: SharedString,
    icon: IconName,
    hint: Option<SharedString>,
    primary: bool,
    on_select: ClickHandler,
}

impl FabItem {
    pub fn new(label: impl Into<SharedString>, icon: IconName, on_select: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        Self { label: label.into(), icon, hint: None, primary: false, on_select: std::rc::Rc::new(on_select) }
    }

    /// A keyboard shortcut shown after the label.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// The action used most: filled, and nearest the button.
    pub fn primary(mut self) -> Self {
        self.primary = true;
        self
    }
}

#[derive(IntoElement)]
pub struct Fab {
    id: ElementId,
    tip: SharedString,
    items: Vec<FabItem>,
    start_open: bool,
}

impl Fab {
    pub fn new(id: impl Into<ElementId>, tip: impl Into<SharedString>) -> Self {
        Self { id: id.into(), tip: tip.into(), items: Vec::new(), start_open: false }
    }

    /// Shows the stack open (debug start screens, for screenshots).
    pub fn start_open(mut self, open: bool) -> Self {
        self.start_open = open;
        self
    }

    /// Items in order from the button upward.
    pub fn item(mut self, item: FabItem) -> Self {
        self.items.push(item);
        self
    }
}

impl RenderOnce for Fab {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let state = window.use_keyed_state(scoped(&self.id, "open"), cx, |_, _| false);
        let open = *state.read(cx) || self.start_open;
        let set = {
            let state = state.clone();
            move |v: bool, cx: &mut App| {
                state.update(cx, |s, cx| {
                    *s = v;
                    cx.notify();
                })
            }
        };
        let (over_button, on_button_hover) = hover_state(&scoped(&self.id, "button"), window, cx);
        let calm = cx.reduce_motion();
        let rows = self.items.into_iter().enumerate().rev().map(|(ix, item)| {
            let (ink, fill, chip_ink, chip_fill) = if item.primary {
                (p.on_accent, p.accent, p.on_accent, faded(p.on_accent, 0.18))
            } else {
                (p.text, p.surface, p.accent_text, p.accent_tint)
            };
            let (f, set) = (item.on_select.clone(), set.clone());
            let rid = ElementId::NamedChild(std::sync::Arc::new(scoped(&self.id, "item")), ix.to_string().into());
            let (hovered, on_hover) = hover_state(&rid, window, cx);
            h_flex()
                .id(rid.clone())
                .gap(px(10.))
                .pl(px(7.))
                .pr(px(14.))
                .py(px(7.))
                .rounded(px(12.))
                .border_1()
                .border_color(if item.primary { p.accent } else { p.border })
                .bg(if hovered { if item.primary { p.accent_hover } else { p.hover } } else { fill })
                .shadow(elevation(&p, Elevation::Floating))
                .cursor_pointer()
                .child(h_flex().size(px(32.)).rounded(px(9.)).justify_center().bg(chip_fill).child(icon(item.icon, chip_ink, 16.)))
                .child(div().typeset(text::BODY_STRONG).text_color(ink).child(item.label))
                .children(item.hint.map(|h| {
                    div().typeset(text::CAPTION).text_color(if item.primary { faded(p.on_accent, 0.8) } else { p.faint }).child(h)
                }))
                .on_hover(on_hover)
                .on_click(move |e, w, cx| {
                    set(false, cx);
                    f(e, w, cx);
                })
                .relative()
                .map(|d| {
                    if calm {
                        return d.into_any_element();
                    }
                    // Each choice grows out of the +, the nearest first, 30 ms
                    // apart (the web's U3, P1-8b 3A): it starts as far down as
                    // the button and comes up into its place.
                    let from = (ix + 1) as f32 * 56. + 24.;
                    d.with_animation(
                        scoped(&rid, "grow"),
                        super::motion::arrival(std::time::Duration::from_millis(30 * ix as u64)),
                        move |d, t| d.opacity((t * 1.6).clamp(0.0, 1.0)).top(px(from * (1.0 - t))),
                    )
                    .into_any_element()
                })
        });
        let stack = open.then(|| {
            let close = set.clone();
            v_flex()
                .id(scoped(&self.id, "stack"))
                .occlude()
                .absolute()
                .bottom(px(68.))
                .right_0()
                .items_end()
                .gap(px(8.))
                .children(rows)
                .on_mouse_down_out(move |_, _, cx| {
                    if !over_button {
                        close(false, cx)
                    }
                })
                .on_key_down({
                    let set = set.clone();
                    move |e: &KeyDownEvent, _, cx| {
                        if e.keystroke.key == "escape" {
                            set(false, cx)
                        }
                    }
                })
        });
        let tip = self.tip;
        let toggle = set.clone();
        let (hovered, on_hover) = hover_state(&scoped(&self.id, "fab"), window, cx);
        div().relative().flex_none().children(stack.map(|s| deferred(s).with_priority(1))).child(
            h_flex()
                .id(scoped(&self.id, "button"))
                .size(px(56.))
                .rounded_full()
                .justify_center()
                .map(|d| emerald(d, &p, hovered))
                .cursor_pointer()
                .on_hover(move |h, w, cx| {
                    on_hover(h, w, cx);
                    on_button_hover(h, w, cx);
                })
                .when(!open, |d| d.tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx)))
                .on_click(move |_, _, cx| toggle(!open, cx))
                .child(swap_icon(&self.id, open, p.fab().ink, calm)),
        )
    }
}

/// The + and the ×, one over the other: opening crossfades them, each
/// turning a quarter as it goes (the web's `SwapIcon turn`, without its
/// blur; P1-8b 3A). With reduced motion the one that applies shows at once.
fn swap_icon(id: &ElementId, open: bool, ink: Hsla, calm: bool) -> AnyElement {
    let glyph = |name: &'static str| crate::ui::web_icon::web_icon_bold(name, ink, 24.);
    if calm {
        return glyph(if open { "close" } else { "plus" }).into_any_element();
    }
    let quarter = std::f32::consts::FRAC_PI_2;
    let layer = |name: &'static str, key: &'static str, shows: bool| {
        div().absolute().inset_0().flex().items_center().justify_center().child(glyph(name).with_spring(
            scoped(id, key),
            SpringAnimation::new(motion::CONTROL).to(open),
            move |i, t| {
                // 0 shut, 1 open; this layer's own share of the swap.
                let s = if shows { t.0 } else { 1.0 - t.0 };
                let turn = if shows { -quarter * (1.0 - t.0) } else { quarter * t.0 };
                i.with_transformation(Transformation::scale(size(0.6 + 0.4 * s, 0.6 + 0.4 * s)).with_rotation(radians(turn)))
                    .text_color(ink.opacity(s.clamp(0.0, 1.0)))
            },
        ))
    };
    div().relative().size(px(24.)).child(layer("plus", "plus", false)).child(layer("close", "close", true)).into_any_element()
}

/// The web's Emerald + (side-nav.css, Option B): a deep green body with a
/// highlight on top and a soft shadow; under the pointer a mint glow. In dark
/// it also keeps a faint mint halo at rest.
fn emerald(d: Stateful<Div>, p: &crate::ui::theme::Palette, hovered: bool) -> Stateful<Div> {
    let f = p.fab();
    let s = |color: Hsla, y: f32, blur: f32, spread: f32, inset: bool| BoxShadow {
        color,
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(spread),
        inset,
    };
    let top = s(hsla(0., 0., 1., if hovered { 0.22 } else { 0.18 }), 1., 1., 0., true);
    let shadows = if hovered {
        vec![s(f.ring, 0., 0., 4., false), s(f.glow, 0., 26., 8., false), top]
    } else if p.dark {
        vec![
            s(f.ring.opacity(0.47), 0., 0., 4., false),
            s(f.glow.opacity(0.36), 0., 14., 0., false),
            s(f.shadow, 6., 12., 0., false),
            top,
            s(hsla(0., 0., 0., 0.18), -2., 4., 0., true),
        ]
    } else {
        vec![s(f.shadow, 6., 12., 0., false), top, s(hsla(0., 0., 0., 0.18), -2., 4., 0., true)]
    };
    d.bg(linear_gradient(155., linear_color_stop(f.from, 0.), linear_color_stop(f.to, 0.82))).shadow(shadows)
}
