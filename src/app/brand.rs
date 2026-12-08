//! The business shown and its product mark: the hero's business name and
//! the switcher it opens (the sidebar is gone since the hero rollout,
//! 2026-11-06), and the mark the sign-in screen shows.

use gpui_kit::*;

use super::VzApp;
use crate::i18n::t;
use crate::sync::wire::Need;
use crate::ui::kit::{MenuItem, MenuLead, menu_heading};
use crate::ui::theme::Palette;

/// The product mark: the ring and dot on the palette's tile (`kit::Logo`):
/// black in the app, navy on the signed-out screens.
pub(crate) fn mark(p: &Palette) -> crate::ui::kit::Logo {
    mark_at(p, 24.)
}

/// The product mark at another size (the privacy screen's is 56).
pub(crate) fn mark_at(p: &Palette, size: f32) -> crate::ui::kit::Logo {
    let logo = crate::ui::kit::Logo::new(size).colors(p.splash.tile, p.splash.ring);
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

    pub(crate) fn brand_switcher(&self, cx: &mut Context<Self>) -> (SharedString, bool, Option<crate::ui::kit::Overlay>) {
        // The business shown; clicking its name or logo lists the others to
        // switch to, and New business (approved 2026-11-05).
        let list: Vec<(String, String)> = self
            .cloud
            .as_ref()
            .and_then(|c| c.businesses.as_ref())
            .map(|l| l.iter().map(|b| (b.business_id.clone(), b.name.clone())).collect())
            .unwrap_or_default();
        let title = SharedString::from(self.business_name());
        let switchable = !list.is_empty();
        (title, switchable, (self.brand_open && switchable).then(|| self.switcher_sheet(cx)))
    }
}

impl VzApp {
    /// The web's business list (`BusinessItems` in src/ui/account.tsx): each
    /// business with its letters, the role, a check on the open one, then
    /// New business while online. `done` closes the menu it sits in.
    pub(crate) fn business_items(&self, done: fn(&mut VzApp), with_new: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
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
        // The profile panel has its own New business, in its bar.
        if c.online && with_new {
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

    /// The switcher in the web's look (`.biz-panel`): 260 wide,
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
        .children(self.business_items(|this| this.brand_open = false, true, cx))
        .children(settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn the_corner_mark_is_navy_only_while_signed_out() {
        let navy: Hsla = rgb(0x101D35).into();
        let black: Hsla = rgb(0x000000).into();
        assert_eq!(mark(&Palette::signed_out(false)).look().tile, navy);
        assert_eq!(mark(&Palette::light()).look().tile, black);
        assert_eq!(mark(&Palette::dark()).look().tile, black);
    }
}
