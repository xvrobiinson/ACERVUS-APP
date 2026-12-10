//! The business shown and its product mark: the open business's name, the
//! business list the profile panel shows (the Overview's switcher under the
//! logo is gone since the slim welcome card, 2026-12-09, as on the web), and
//! the mark the sign-in screen shows.

use gpui_kit::*;

use super::VzApp;
use crate::i18n::t;
use crate::ui::kit::{MenuItem, MenuLead};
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
    /// The open business's name (the app's name before one is open).
    pub(crate) fn business_name(&self) -> String {
        let c = self.cloud.as_ref();
        let open_id = c.and_then(|c| c.linked.as_ref());
        c.and_then(|c| c.businesses.as_ref())
            .and_then(|l| l.iter().find(|b| Some(&b.business_id) == open_id))
            .map_or_else(|| crate::APP_NAME.to_string(), |b| b.name.clone())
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
