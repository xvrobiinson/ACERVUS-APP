//! The business shown and its product mark: the hero's business name and
//! the switcher it opens (the sidebar is gone since the hero rollout,
//! 2026-11-06), and the mark the sign-in screen shows.

use gpui_kit::assets::IconName;
use gpui_kit::component::h_flex;
use gpui_kit::*;

use super::VzApp;
use crate::i18n::t;
use crate::sync::wire::Need;
use crate::ui::components::icon;
use crate::ui::kit::{MenuItem, MenuLead, menu_heading};
use crate::ui::theme::{Palette, RADIUS_CONTROL, Typeset as _, space, text};

/// The product mark: the ring and dot on the palette's tile (`kit::Logo`):
/// black in the app, Deep Emerald on the signed-out screens.
pub(crate) fn mark(p: &Palette) -> crate::ui::kit::Logo {
    let logo = crate::ui::kit::Logo::new(24.).colors(p.splash.tile, p.splash.ring);
    match p.splash.tile_line {
        Some(edge) => logo.edge(edge),
        None => logo,
    }
}

impl VzApp {
    /// The business shown and its switcher: its name, whether there are
    /// businesses to switch to, and (while open) the menu listing them with
    /// New business. Used by the hero's business name.
    /// The open business's name (the app's name before one is open).
    pub(crate) fn business_name(&self) -> String {
        let c = self.cloud.as_ref();
        let open_id = c.and_then(|c| c.linked.as_ref());
        c.and_then(|c| c.businesses.as_ref())
            .and_then(|l| l.iter().find(|b| Some(&b.business_id) == open_id))
            .map_or_else(|| crate::APP_NAME.to_string(), |b| b.name.clone())
    }

    pub(crate) fn brand_switcher(&self, p: &Palette, cx: &mut Context<Self>) -> (SharedString, bool, Option<crate::ui::kit::Overlay>) {
        // The business shown; clicking its name or logo lists the others to
        // switch to, and New business (approved 2026-11-05).
        let open_id = self.cloud.as_ref().and_then(|c| c.linked.clone());
        let list: Vec<(String, String)> = self
            .cloud
            .as_ref()
            .and_then(|c| c.businesses.as_ref())
            .map(|l| l.iter().map(|b| (b.business_id.clone(), b.name.clone())).collect())
            .unwrap_or_default();
        let online = self.cloud.as_ref().is_some_and(|c| c.online);
        let title = SharedString::from(self.business_name());
        let switchable = !list.is_empty();
        if p.preview {
            return (title, switchable, (self.brand_open && switchable).then(|| self.switcher_sheet(cx)));
        }
        let biz_menu = (self.brand_open && switchable).then(|| {
            let row = |id: ElementId, label: String, mark: Option<IconName>, on: bool| {
                h_flex()
                    .id(id)
                    .h(px(30.))
                    .px(px(space::S))
                    .gap(px(space::S))
                    .rounded(px(RADIUS_CONTROL - 2.))
                    .cursor_pointer()
                    .hover(|d| d.bg(p.hover))
                    .typeset(text::LABEL)
                    .text_color(p.text)
                    .children(mark.map(|m| icon(m, p.muted, 15.)))
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .children(on.then(|| icon(IconName::Check, p.accent_text, 14.)))
            };
            let mut rows: Vec<AnyElement> = list
                .iter()
                .enumerate()
                .map(|(i, (id, name))| {
                    let (id, on) = (id.clone(), Some(id) == open_id.as_ref());
                    row(("biz-row", i as u64).into(), name.clone(), None, on)
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.brand_open = false;
                            if !on {
                                this.link_business(&id, w, cx);
                            }
                            cx.notify();
                        }))
                        .into_any_element()
                })
                .collect();
            if online {
                rows.push(
                    row("biz-new".into(), t("New business", "Nuevo negocio").into(), Some(IconName::Plus), false)
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.brand_open = false;
                            this.open_new_business(w, cx);
                        }))
                        .into_any_element(),
                );
            }
            let close = cx.entity().downgrade();
            crate::ui::kit::Overlay::new("biz-menu", move |_, cx| {
                let _ = close.update(cx, |this, cx| {
                    this.brand_open = false;
                    cx.notify();
                });
            })
            .min_width(220.)
            .child(
                div()
                    .px(px(space::S))
                    .pt(px(4.))
                    .pb(px(2.))
                    .typeset(text::MICRO)
                    .text_color(p.faint)
                    .child(t("Switch business", "Cambiar de negocio").to_uppercase()),
            )
            .children(rows)
        });
        (title, switchable, biz_menu)
    }
}

impl VzApp {
    /// The web's business list (`BusinessItems` in src/ui/account.tsx): each
    /// business with its letters, the role, a check on the open one, then
    /// New business while online. `done` closes the menu it sits in.
    pub(crate) fn business_items(&self, done: fn(&mut VzApp), cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(c) = &self.cloud else { return Vec::new() };
        let open = c.linked.clone();
        let mut items: Vec<AnyElement> = c
            .businesses
            .iter()
            .flatten()
            .enumerate()
            .map(|(i, b)| {
                let id = b.business_id.clone();
                let on = open.as_deref() == Some(id.as_str());
                MenuItem::new(("biz-item", i as u64), MenuLead::Letters(super::initials_of(&b.name, &b.name)), b.name.clone())
                    .line(crate::ui::screens::role_label(b.role))
                    .mark(on)
                    .on_click(cx.listener(move |this, _, w, cx| {
                        done(this);
                        if !on {
                            this.link_business(&id, w, cx);
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        if c.online {
            items.push(
                MenuItem::new("biz-item-new", MenuLead::Icon("plus"), t("New business", "Nuevo negocio"))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        done(this);
                        this.open_new_business(w, cx);
                    }))
                    .into_any_element(),
            );
        }
        items
    }

    /// The switcher in the web's look (`.biz-panel`, preview): 260 wide,
    /// "Switch business", the list, and Business settings for those who may
    /// change them while online.
    fn switcher_sheet(&self, cx: &mut Context<Self>) -> crate::ui::kit::Overlay {
        let online = self.cloud.as_ref().is_some_and(|c| c.online);
        let settings = (self.can(Need::Settings) && online).then(|| {
            MenuItem::new("biz-settings", MenuLead::Icon("settings"), t("Business settings", "Ajustes del negocio")).on_click(cx.listener(
                |this, _, w, cx| {
                    this.brand_open = false;
                    this.navigate(super::Route::Settings, w, cx);
                    this.settings_panel = Some(crate::ui::screens::settings::SettingsPanel::Business);
                    cx.notify();
                },
            ))
        });
        let close = cx.entity().downgrade();
        crate::ui::kit::Overlay::new("biz-menu", move |_, cx| {
            let _ = close.update(cx, |this, cx| {
                this.brand_open = false;
                cx.notify();
            });
        })
        .look(260., 14., 6.)
        .child(menu_heading(t("Switch business", "Cambiar de negocio"), cx))
        .children(self.business_items(|this| this.brand_open = false, cx))
        .children(settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn the_corner_mark_is_deep_emerald_only_while_signed_out() {
        let emerald: Hsla = rgb(0x0F3329).into();
        let black: Hsla = rgb(0x000000).into();
        assert_eq!(mark(&Palette::signed_out(false)).look().tile, emerald);
        assert_eq!(mark(&Palette::light()).look().tile, black);
        assert_eq!(mark(&Palette::dark()).look().tile, black);
    }
}
