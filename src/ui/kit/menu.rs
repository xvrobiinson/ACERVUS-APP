//! A menu's rows, the web's `.menu-item` (src/styles.css): a 30px tile with
//! an icon or letters, a title with a line under it, and a check on the one
//! in use. The account menu, the business switcher and search's results use
//! it in the native redesign (preview).

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ui::theme::{RADIUS_CONTROL, Typeset as _, palette, text};
use crate::ui::web_icon::web_icon;

/// What the tile shows.
pub enum MenuLead {
    /// One of the web's icons (`web_icon`).
    Icon(&'static str),
    /// A name's letters, or "#" for a loan.
    Letters(String),
}

type Pick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct MenuItem {
    id: ElementId,
    lead: MenuLead,
    title: SharedString,
    sub: Option<SharedString>,
    mark: bool,
    selected: bool,
    on_click: Option<Pick>,
}

impl MenuItem {
    pub fn new(id: impl Into<ElementId>, lead: MenuLead, title: impl Into<SharedString>) -> Self {
        Self { id: id.into(), lead, title: title.into(), sub: None, mark: false, selected: false, on_click: None }
    }

    /// The smaller line under the title.
    pub fn line(mut self, sub: impl Into<SharedString>) -> Self {
        self.sub = Some(sub.into());
        self
    }

    /// A check at the end: the one in use (the open business).
    pub fn mark(mut self, on: bool) -> Self {
        self.mark = on;
        self
    }

    /// Lit as if under the pointer (the result Enter opens).
    pub fn selected(mut self, on: bool) -> Self {
        self.selected = on;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }
}

impl RenderOnce for MenuItem {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let group = SharedString::from(format!("menu-item-{:?}", self.id));
        let (tint, ink) = (p.accent_tint, p.accent_text);
        let tile = h_flex()
            .flex_none()
            .size(px(30.))
            .rounded(px(8.))
            .justify_center()
            .bg(p.hover)
            .text_color(p.muted)
            .group_hover(group.clone(), move |s| s.bg(tint).text_color(ink))
            .child(match self.lead {
                MenuLead::Icon(name) => {
                    web_icon(name, p.muted, 16.).group_hover(group.clone(), move |s| s.text_color(ink)).into_any_element()
                }
                MenuLead::Letters(l) => div().typeset(text::MICRO).font_weight(FontWeight::BOLD).child(l).into_any_element(),
            });
        h_flex()
            .id(self.id)
            .group(group)
            .w_full()
            .gap(px(11.))
            .p(px(8.))
            .rounded(px(RADIUS_CONTROL))
            .cursor_pointer()
            .when(self.selected, |d| d.bg(p.hover))
            .hover(|d| d.bg(p.hover))
            .child(tile)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().typeset(text::BODY_STRONG).text_color(p.text).truncate().child(self.title))
                    .children(self.sub.map(|s| div().typeset(text::CAPTION).text_color(p.muted).truncate().child(s))),
            )
            .when(self.mark, |d| d.child(web_icon("check", p.accent_text, 16.)))
            .when_some(self.on_click, |d, f| d.on_click(f))
    }
}

/// A group's small heading over its rows ("Business", "Clients").
pub fn menu_heading(label: &str, cx: &App) -> Div {
    let p = palette(cx);
    div()
        .mx(px(8.))
        .mt(px(6.))
        .mb(px(4.))
        .typeset(text::MICRO)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.faint)
        .child(label.to_uppercase())
}
