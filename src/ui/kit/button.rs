//! Button: one shape for every action. Hover springs the fill in, press
//! nudges the face down a pixel, keyboard focus draws a ring, and Enter or
//! Space activate it.

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::ClickHandler;
use super::interact::{faded, focus_state, hover_state, mix, reach, scoped};
use crate::ui::components::icon;
use crate::ui::theme::{Palette, RADIUS_CHIP, RADIUS_CONTROL, TextRole, Typeset as _, motion, palette, text};

/// How a Save button answers once the save is kept (the web's U2, Visual
/// Evolution P1-7b): green with a check that draws itself and "Saved", or
/// in the theme's colour with "Saved here" while the change waits on this
/// PC to reach the cloud. The form closes after [`Saved::pause`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    Saved,
    Here,
}

impl Saved {
    /// The check drawing itself, then the hold (the web's `CONFIRM`).
    pub const DRAW: Duration = Duration::from_millis(320);
    pub const HOLD: Duration = Duration::from_millis(900);

    /// How long the button shows it before the form closes: no drawing
    /// with Windows' animation effects off.
    pub fn pause(reduced: bool) -> Duration {
        if reduced { Self::HOLD } else { Self::DRAW + Self::HOLD }
    }

    fn words(self) -> &'static str {
        match self {
            Saved::Saved => crate::i18n::t("Saved", "Guardado"),
            Saved::Here => crate::i18n::t("Saved here", "Guardado aquí"),
        }
    }
}

/// What the button is for. One `Primary` per view; most are `Secondary`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonKind {
    /// The main action of the view.
    Primary,
    /// Everything else that deserves a frame.
    #[default]
    Secondary,
    /// Actions inside rows and toolbars, framed only on hover.
    Ghost,
    /// Destroys or removes something; the main action of its view.
    Danger,
    /// A destructive action that sits among others (settings, menus): red
    /// ink, framed only on hover.
    DangerGhost,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    /// 22px: an icon action inline with text (edit next to a label).
    Mini,
    /// 28px: inside rows, cards and dense toolbars.
    Small,
    /// 32px: page actions and dialogs.
    #[default]
    Medium,
    /// 44px: a form sheet's footer (the native redesign; the web's `.btn`).
    Large,
    /// 34px and round: a quick choice in a form sheet, such as a ready
    /// amount (the web's `.chip`).
    Pill,
}

impl ButtonSize {
    pub(super) fn height(self) -> f32 {
        match self {
            Self::Mini => 22.0,
            Self::Small => 28.0,
            Self::Medium => 32.0,
            Self::Large => 44.0,
            Self::Pill => 34.0,
        }
    }

    fn pad(self) -> f32 {
        match self {
            Self::Mini => 6.0,
            Self::Small => 10.0,
            Self::Medium | Self::Pill => 12.0,
            Self::Large => 16.0,
        }
    }

    fn icon(self) -> f32 {
        match self {
            Self::Mini => 12.0,
            Self::Small => 14.0,
            Self::Medium | Self::Pill => 15.0,
            Self::Large => 16.0,
        }
    }

    fn radius(self) -> f32 {
        match self {
            Self::Mini => RADIUS_CHIP,
            Self::Pill => self.height() / 2.0,
            _ => RADIUS_CONTROL,
        }
    }

    fn text(self) -> TextRole {
        match self {
            Self::Large => text::ACTION,
            _ => text::LABEL,
        }
    }
}

/// Fill at rest, fill under the pointer, fill while pressed, ink, and the
/// edge color (transparent when the button has none).
struct Colors {
    rest: Hsla,
    hover: Hsla,
    press: Hsla,
    ink: Hsla,
    edge: Hsla,
}

fn colors(p: &Palette, kind: ButtonKind) -> Colors {
    match kind {
        ButtonKind::Primary => {
            // Ocean in Midnight, the accent otherwise (`Palette::primary`).
            let c = p.primary();
            Colors { rest: c.fill, hover: c.hover, press: c.down, ink: c.ink, edge: c.fill }
        }
        ButtonKind::Secondary => Colors { rest: p.surface, hover: p.hover, press: p.active, ink: p.text, edge: p.control },
        ButtonKind::Ghost => Colors { rest: faded(p.hover, 0.0), hover: p.hover, press: p.active, ink: p.text, edge: faded(p.hover, 0.0) },
        ButtonKind::DangerGhost => Colors {
            rest: faded(p.negative_tint, 0.0),
            hover: p.negative_tint,
            press: mix(p.negative_tint, p.negative, 0.12),
            ink: p.negative,
            edge: faded(p.negative_tint, 0.0),
        },
        ButtonKind::Danger => Colors {
            rest: p.negative,
            hover: mix(p.negative, p.shadow_ink, 0.1),
            press: mix(p.negative, p.shadow_ink, 0.2),
            ink: p.on_accent,
            edge: p.negative,
        },
    }
}

/// Framed buttons sit on a contact shadow; the primary one also casts a
/// soft glow of its own color and catches light along its top edge.
fn depth(p: &Palette, kind: ButtonKind) -> Vec<BoxShadow> {
    let contact = |a: f32| BoxShadow::new(px(0.), px(1.), faded(p.shadow_ink, a * p.shadow_gain)).blur_radius(px(2.));
    match kind {
        ButtonKind::Primary | ButtonKind::Danger => {
            let glow = if kind == ButtonKind::Primary { p.primary().fill } else { p.negative };
            vec![
                contact(0.10),
                BoxShadow::new(px(0.), px(6.), faded(glow, 0.45)).blur_radius(px(14.)).spread_radius(px(-6.)),
                BoxShadow::new(px(0.), px(1.), faded(p.on_accent, 0.16)).inset(),
            ]
        }
        ButtonKind::Secondary => vec![contact(0.05)],
        ButtonKind::Ghost | ButtonKind::DangerGhost => Vec::new(),
    }
}

/// The focus ring, outside the button's edge.
fn ring(p: &Palette) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(0.), faded(p.primary().ring, 0.35)).spread_radius(px(3.))]
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: Option<SharedString>,
    icon: Option<IconName>,
    prefix: Option<AnyElement>,
    suffix: Option<AnyElement>,
    wide: bool,
    kind: ButtonKind,
    size: ButtonSize,
    tooltip: Option<SharedString>,
    disabled: bool,
    loading: bool,
    saved: Option<Saved>,
    selected: bool,
    rest_ink: Option<Hsla>,
    palette: Option<Palette>,
    reach: bool,
    on_click: Option<ClickHandler>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: None,
            icon: None,
            prefix: None,
            suffix: None,
            wide: false,
            kind: ButtonKind::default(),
            size: ButtonSize::default(),
            tooltip: None,
            disabled: false,
            loading: false,
            saved: None,
            selected: false,
            rest_ink: None,
            palette: None,
            reach: false,
            on_click: None,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Leading icon. Without a label the button becomes a square.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Something drawn before the label in its own colors (a brand mark),
    /// where `.icon()` takes the text color.
    pub fn prefix(mut self, el: impl IntoElement) -> Self {
        self.prefix = Some(el.into_any_element());
        self
    }

    /// Fills the width of its column, label centered (a form standing alone,
    /// like signing in).
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    /// Anything after the label, such as a dropdown's chevron.
    pub fn suffix(mut self, el: impl IntoElement) -> Self {
        self.suffix = Some(el.into_any_element());
        self
    }

    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn primary(self) -> Self {
        self.kind(ButtonKind::Primary)
    }

    pub fn ghost(self) -> Self {
        self.kind(ButtonKind::Ghost)
    }

    pub fn danger(self) -> Self {
        self.kind(ButtonKind::Danger)
    }

    pub fn danger_ghost(self) -> Self {
        self.kind(ButtonKind::DangerGhost)
    }

    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    pub fn small(self) -> Self {
        self.size(ButtonSize::Small)
    }

    /// Held down: the button shows its hover fill while what it controls is
    /// open or on (a dropdown's menu, a toggle).
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// A 44 × 44 area to click or touch around an icon-only button, without
    /// changing how it looks or where it sits (Visual Evolution P1-7, 6A).
    pub fn reach(mut self) -> Self {
        self.reach = true;
        self
    }

    /// The ink while not hovered or held, for a button on a picture or a
    /// colored card (a hero figure's calendar).
    pub fn rest_ink(mut self, ink: Hsla) -> Self {
        self.rest_ink = Some(ink);
        self
    }

    /// Draws from these colors instead of the app's: the signed-out
    /// screens' own (`Palette::signed_out`), so the signed-in app keeps its look.
    pub fn palette(mut self, p: Palette) -> Self {
        self.palette = Some(p);
        self
    }

    /// Shown after the pointer rests; put the shortcut here ("Ctrl+P").
    /// Disabled buttons keep it, so it can say why.
    pub fn tooltip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tip.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Working on it: a spinner takes the icon's place, the label and
    /// width stay put, and clicks are ignored until it finishes.
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// The save was kept: the button says so in place, keeps its size and
    /// takes no clicks (see [`Saved`]).
    pub fn saved(mut self, saved: Option<Saved>) -> Self {
        self.saved = saved;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = self.palette.unwrap_or_else(|| palette(cx));
        let done = self.saved;
        let c = match done {
            Some(kind) => {
                let fill = if kind == Saved::Saved { p.positive } else { p.accent };
                Colors { rest: fill, hover: fill, press: fill, ink: p.on_accent, edge: fill }
            }
            None => colors(&p, self.kind),
        };
        let (hovered, on_hover) = hover_state(&self.id, window, cx);
        let focus = focus_state(&self.id, window, cx);
        let live = !self.disabled && !self.loading && done.is_none();
        let size = self.size;
        let square = self.label.is_none() && self.suffix.is_none() && self.prefix.is_none();
        let lit = (hovered && live) || self.selected;
        let ink = match self.rest_ink {
            Some(ink) if !lit => ink,
            _ if self.kind == ButtonKind::Ghost && !lit && self.label.is_none() => p.muted,
            _ => c.ink,
        };
        let mut shadows = depth(&p, self.kind);
        if done.is_some() {
            // The web's 5px halo of the button's own colour.
            shadows.push(BoxShadow::new(px(0.), px(0.), faded(c.rest, 0.16)).spread_radius(px(5.)));
        }
        let focus_shadows = [shadows.clone(), ring(&p)].concat();
        // The hover, tooltip and click go on the wider area when it reaches.
        let reaching = self.reach && square;
        let tip = self.tooltip.filter(|_| !self.loading);
        // A pressed button is the only thing pressed: a card it sits in
        // (`Opens`) doesn't open too.
        let click: Option<ClickHandler> = self.on_click.filter(|_| live).map(|f| -> ClickHandler {
            Rc::new(move |e, w, cx| {
                cx.stop_propagation();
                f(e, w, cx)
            })
        });
        let mut on_hover = Some(on_hover);
        let mut wiring = Some((tip, click));

        let face = h_flex()
            .id(self.id.clone())
            .relative()
            .flex_none()
            .h(px(size.height()))
            .when(square, |d| d.w(px(size.height())).justify_center())
            .when(!square, |d| d.px(px(size.pad())))
            .when(self.wide, |d| d.w_full().justify_center())
            .gap(px(6.))
            .rounded(px(size.radius()))
            .border_1()
            .border_color(c.edge)
            .shadow(shadows)
            .text_color(ink)
            .typeset(size.text())
            .whitespace_nowrap()
            .map(|d| {
                let idle = h_flex()
                    .gap(px(6.))
                    .items_center()
                    .when(self.loading, |d| d.child(Spinner::new().color(ink).with_size(px(size.icon()))))
                    .when(!self.loading, |d| d.children(self.icon.map(|i| icon(i, ink, size.icon()))).children(self.prefix))
                    .children(self.label)
                    .children(self.suffix);
                match done {
                    None => d.child(idle),
                    // Both in one cell, so the button keeps the wider one's size.
                    Some(kind) => d.child(
                        div()
                            .grid()
                            .grid_cols(1)
                            .child(idle.row_start(1).col_start(1).opacity(0.))
                            .child(done_label(&self.id, kind, ink, size.icon(), cx.reduce_motion()).row_start(1).col_start(1)),
                    ),
                }
            })
            .when(live, |d| {
                d.track_focus(&focus.tab_stop(true))
                    .when(!reaching, |d| d.cursor_pointer().on_hover(on_hover.take().expect("hover once")))
                    .active(move |s| s.bg(c.press).top(px(1.)))
                    .focus_visible(move |s| s.border_color(p.primary().ring).shadow(focus_shadows))
            })
            .when(self.disabled && done.is_none(), |d| d.opacity(0.5))
            .when(!reaching, |d| {
                let (tip, click) = wiring.take().expect("wired once");
                wire(d, tip, click)
            })
            .when(reaching, |d| {
                let (tip, click) = wiring.take().expect("wired once");
                // The face keeps Enter and Space (gpui sends them to the
                // focused element's own click), and its pressed look; the
                // pointer's clicks are the area's, so none counts twice.
                let d = d.when_some(click.clone(), |d, f| {
                    d.on_click(move |e, w, cx| {
                        if matches!(e, ClickEvent::Keyboard(_)) {
                            f(e, w, cx)
                        }
                    })
                });
                let side = size.height();
                let area = reach(scoped(&self.id, "reach"), side, side)
                    .when_some(on_hover.take().filter(|_| live), |d, h| d.cursor_pointer().on_hover(h));
                d.child(wire(area, tip, click))
            });

        face.with_spring(scoped(&self.id, "fill"), SpringAnimation::new(motion::CONTROL).to(lit), move |d, t| {
            d.bg(mix(c.rest, c.hover, t.0))
        })
    }
}

/// The button's tooltip and click, on its face or on the area around it.
fn wire(d: Stateful<Div>, tip: Option<SharedString>, click: Option<ClickHandler>) -> Stateful<Div> {
    d.when_some(tip, |d, tip| d.tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx)))
        .when_some(click, |d, f| d.on_click(move |e, w, cx| f(e, w, cx)))
}

/// The check, drawn left to right over [`Saved::DRAW`], and the words.
fn done_label(id: &ElementId, kind: Saved, ink: Hsla, size: f32, still: bool) -> Div {
    let check = div().w(px(size)).h(px(size)).overflow_hidden().child(icon(IconName::Check, ink, size));
    let check = if still {
        check.into_any_element()
    } else {
        check
            .with_animation(scoped(id, "drawn"), Animation::new(Saved::DRAW).with_easing(super::motion::ease_out), move |d, t| {
                d.w(px(size * t))
            })
            .into_any_element()
    };
    h_flex().justify_center().items_center().gap(px(6.)).child(div().w(px(size)).child(check)).child(kind.words())
}

#[cfg(test)]
mod tests {
    use super::ButtonSize;
    use crate::ui::theme::{RADIUS_CHIP, RADIUS_CONTROL};

    /// The sizes the app already uses keep their measures; the form sheet's
    /// Large and Pill are the web's 44px button and 34px round chip.
    #[::core::prelude::v1::test]
    fn sizes() {
        let m = |s: ButtonSize| (s.height(), s.pad(), s.icon(), s.radius());
        assert_eq!(m(ButtonSize::Mini), (22.0, 6.0, 12.0, RADIUS_CHIP));
        assert_eq!(m(ButtonSize::Small), (28.0, 10.0, 14.0, RADIUS_CONTROL));
        assert_eq!(m(ButtonSize::Medium), (32.0, 12.0, 15.0, RADIUS_CONTROL));
        assert_eq!(m(ButtonSize::Large), (44.0, 16.0, 16.0, RADIUS_CONTROL));
        assert_eq!(m(ButtonSize::Pill), (34.0, 12.0, 15.0, 17.0));
    }
}

#[cfg(test)]
mod reach_tests {
    // `use ::gpui` and the built-in `test` for what `#[gpui::test]` expands to.
    use ::gpui;
    use core::prelude::v1::test;
    use std::cell::Cell;

    use super::*;
    use crate::ui::probe::{Probe as _, drawn};

    /// A small calendar button that reaches, 100px in from the corner.
    struct Probe(Rc<Cell<u32>>);

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let hits = self.0.clone();
            div().size_full().flex().items_start().p(px(100.)).child(
                div().flex_none().flex().probe("probe-face").child(
                    Button::new("probe")
                        .icon(IconName::Calendar)
                        .kind(ButtonKind::Ghost)
                        .small()
                        .reach()
                        .on_click(move |_, _, _| hits.set(hits.get() + 1)),
                ),
            )
        }
    }

    /// The 28px button keeps its place and size, and takes clicks 8px
    /// around it (44 across), once each, and none further out.
    #[gpui::test]
    fn a_click_just_outside_a_small_button_still_counts(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::ui::theme::install(Default::default(), Default::default(), cx);
            cx.set_reduce_motion(true);
        });
        let hits = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view({
            let hits = hits.clone();
            move |_, _| Probe(hits)
        });
        cx.run_until_parked();
        let face = drawn(cx, "probe-face").expect("the button is drawn").bounds;
        assert_eq!((face.origin.x, face.origin.y, face.size.width, face.size.height), (px(100.), px(100.), px(28.), px(28.)));
        cx.simulate_click(face.center(), Modifiers::default());
        assert_eq!(hits.get(), 1);
        cx.simulate_click(point(face.origin.x - px(6.), face.origin.y - px(6.)), Modifiers::default());
        assert_eq!(hits.get(), 2);
        cx.simulate_click(point(face.origin.x + px(34.), face.center().y), Modifiers::default());
        assert_eq!(hits.get(), 3);
        cx.simulate_click(point(face.origin.x - px(12.), face.center().y), Modifiers::default());
        assert_eq!(hits.get(), 3);
        // Tabbed to, Enter and Space still press it, once each.
        cx.update(|window, cx| window.focus_next(cx));
        cx.run_until_parked();
        assert!(cx.update(|window, cx| window.focused(cx).is_some()), "the button takes the focus");
        // gpui presses on the key's release.
        for (key, want) in [("enter", 4), ("space", 5)] {
            cx.simulate_keystrokes(key);
            cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse(key).expect("a key") });
            assert_eq!(hits.get(), want, "{key}");
        }
    }
}
