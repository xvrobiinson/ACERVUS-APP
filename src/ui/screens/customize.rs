//! Arranging the Overview (Customize) works on a draft: each block gets a
//! bar to drag it by, arrows to move it, its sizes and Hide, and its own
//! links and buttons are off; hidden blocks wait in a tray at the bottom.
//! The blocks slide to their new places at once, but nothing is kept until
//! Done, which saves on this PC and, on a cloud business, sends the cards
//! to the account. Cancel, Escape, Back or leaving the page ask before
//! discarding changes.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::VzApp;
use crate::i18n::t;
use crate::services::overview_layout::{Block, OverviewLayout};
use crate::sync::wire::Need;
use crate::tr;
use crate::ui::components::icon;
use crate::ui::kit::interact::faded;
use crate::ui::kit::{Button, ButtonSize, Segmented};
use crate::ui::theme::{Elevation, Palette, RADIUS_CARD, RADIUS_CONTROL, Typeset as _, elevation, palette, space, text};

/// A block being dragged.
pub(crate) struct DragBlock(pub Block);

/// What follows the pointer while dragging: the thing's name.
struct DragGhost(SharedString);

impl Render for DragGhost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        h_flex()
            .h(px(32.))
            .px(px(space::M))
            .gap(px(space::S))
            .rounded(px(RADIUS_CONTROL))
            .bg(p.surface)
            .border_1()
            .border_color(p.accent)
            .shadow(elevation(&p, Elevation::Floating))
            .typeset(text::LABEL)
            .text_color(p.text)
            .child(icon(IconName::GripVertical, p.faint, 14.))
            .child(self.0.clone())
    }
}

/// The blocks a role's Overview can show (none: books kept only on this PC,
/// everything but a collector's own payments).
fn blocks_for(role: Option<crate::sync::wire::Role>) -> Vec<Block> {
    let can = |need: Need| role.is_none_or(|r| r.allows(need));
    let (manage, record) = (can(Need::Books), can(Need::PaymentsRecord));
    Block::ALL
        .into_iter()
        .filter(|b| match b {
            // The native redesign follows the web's blocks (WD-2):
            // Loans and capital and Clients instead of Loans by status
            // and Late and due soon.
            Block::Capital => manage,
            Block::Clients => true,
            Block::Status | Block::Attention => false,
            Block::Growth | Block::Money => manage,
            // Sending needs the client's details: admins and collectors.
            Block::Reminders => record,
            // A collector's own collected payments (the web shows it to them only).
            Block::Mine => role == Some(crate::sync::wire::Role::Collector),
            // The office's totals are not a collector's (the web's `allowedBlocks`).
            Block::Collected | Block::Cash | Block::TopBalances => manage,
            _ => true,
        })
        .collect()
}

impl VzApp {
    /// The blocks this person's Overview can show (the business's totals
    /// are for admins).
    pub(crate) fn overview_blocks(&self) -> Vec<Block> {
        blocks_for(self.role())
    }

    /// The layout the Overview shows: the draft while arranging.
    pub(crate) fn shown_layout(&self) -> &OverviewLayout {
        self.overview_draft.as_ref().unwrap_or(&self.settings().overview_layout)
    }

    /// Changes the draft while arranging; the blocks slide to their new
    /// places. Nothing is kept until Done.
    pub(crate) fn edit_layout(&mut self, f: impl FnOnce(&mut OverviewLayout), _window: &mut Window, cx: &mut Context<Self>) {
        if self.overview_draft.is_none() {
            return;
        }
        self.arm_glide();
        if let Some(draft) = &mut self.overview_draft {
            f(draft);
        }
        cx.notify();
    }

    /// The draft differs from what is kept.
    pub(crate) fn draft_changed(&self) -> bool {
        self.overview_draft.as_ref().is_some_and(|d| *d != self.settings().overview_layout)
    }

    /// Arranging starts from what is kept.
    pub(crate) fn start_arranging(&mut self, cx: &mut Context<Self>) {
        self.arm_glide();
        self.overview_draft = Some(self.settings().overview_layout.clone());
        self.customizing = true;
        cx.notify();
    }

    /// Done: the draft is kept here and, on a cloud business, sent to the
    /// account as this person's. With nothing changed, an answer that came
    /// while arranging is asked for again.
    pub(crate) fn finish_arranging(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.overview_draft.clone() else {
            return;
        };
        if !self.draft_changed() {
            self.drop_draft(cx);
            self.load_overview(window, cx);
            return;
        }
        let who = self.overview_author();
        let cloud = who.is_some();
        self.update_settings(
            |s| {
                s.overview_layout = draft.clone();
                if let Some(who) = who {
                    s.overview_owner = who;
                    s.overview_pending = true;
                }
            },
            window,
            cx,
        );
        // A save that didn't take (its error is already shown) keeps the
        // page arranging, so the changes aren't lost.
        if self.settings().overview_layout != draft {
            return;
        }
        self.drop_draft(cx);
        if cloud {
            self.send_overview(true, window, cx);
            // Figures picked while arranging waited for the cards.
            if self.figures_waiting() {
                self.send_figures(window, cx);
            }
        } else {
            self.notify_success(t("Overview saved", "Resumen guardado"), window, cx);
        }
    }

    /// Cancel, Escape, Back or leaving the page while arranging: asks
    /// before discarding changes, then goes to `then`, if any.
    pub(crate) fn leave_arranging(&mut self, then: Option<crate::app::Route>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.customizing || gpui_kit::component::WindowExt::has_active_dialog(window, cx) {
            return;
        }
        if !self.draft_changed() {
            self.discard_draft(then, window, cx);
            return;
        }
        let this = cx.entity().downgrade();
        let discard: crate::app::ConfirmAct = Rc::new(move |window, cx| {
            let _ = this.update(cx, |app, cx| {
                if app.customizing {
                    app.discard_draft(then, window, cx);
                }
            });
        });
        crate::app::open_confirm(
            window,
            cx,
            t("Discard your changes?", "¿Descartar tus cambios?"),
            t("Your Overview goes back to how it was.", "Tu Resumen vuelve a como estaba.").to_string(),
            t("Discard", "Descartar"),
            true,
            discard,
        );
    }

    /// Ends arranging without keeping anything, asks the account again for
    /// an answer that waited while arranging, then goes to `then`, if any.
    fn discard_draft(&mut self, then: Option<crate::app::Route>, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_draft(cx);
        self.load_overview(window, cx);
        if let Some(route) = then {
            self.navigate(route, window, cx);
        }
    }

    /// Ends arranging without keeping anything.
    pub(crate) fn drop_draft(&mut self, cx: &mut Context<Self>) {
        self.arm_glide();
        self.overview_draft = None;
        self.customizing = false;
        cx.notify();
    }

    /// The bar over the Overview while arranging it.
    pub(crate) fn customize_bar(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        h_flex()
            .flex_wrap()
            .gap(px(space::M))
            .px(px(space::L))
            .py(px(space::M))
            .rounded(px(RADIUS_CARD))
            .bg(p.accent_tint)
            .text_color(p.accent_text)
            .child(icon(IconName::SlidersHorizontal, p.accent_text, 16.))
            .child(
                div().flex_1().min_w(px(220.)).child(
                    h_flex()
                        .flex_wrap()
                        .gap(px(4.))
                        .child(div().typeset(text::BODY_STRONG).child(t("Arranging your Overview.", "Organizando tu Resumen.")))
                        .child(t(
                            "Drag a card by its bar, or use the buttons on each one. Nothing is kept until Done.",
                            "Arrastra una tarjeta por su barra o usa los botones de cada una. Nada se guarda hasta Listo.",
                        )),
                ),
            )
            .child(
                Button::new("ov-layout-reset")
                    .ghost()
                    .label(t("Restore default", "Restaurar predeterminado"))
                    .tooltip(t("Put the cards back the way the app ships; Done keeps it", "Volver a como viene la app; Listo lo guarda"))
                    .on_click(cx.listener(|this, _, w, cx| this.edit_layout(|l| *l = OverviewLayout::default(), w, cx))),
            )
            .child(
                Button::new("ov-layout-cancel")
                    .label(t("Cancel", "Cancelar"))
                    .on_click(cx.listener(|this, _, w, cx| this.leave_arranging(None, w, cx))),
            )
            .child(
                Button::new("ov-layout-done")
                    .primary()
                    .icon(IconName::Check)
                    .label(t("Done", "Listo"))
                    .on_click(cx.listener(|this, _, w, cx| this.finish_arranging(w, cx))),
            )
            .into_any_element()
    }

    /// A block while arranging: a dashed frame with a bar on top to drag it
    /// by, arrows, its sizes and Hide. Another block dropped on it takes its
    /// place.
    pub(crate) fn block_frame(&self, p: &Palette, b: Block, content: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let layout = self.shown_layout();
        let allowed = self.overview_blocks();
        let shown: Vec<Block> = layout.blocks.iter().copied().filter(|x| allowed.contains(x) && layout.shows(*x)).collect();
        let at = shown.iter().position(|x| *x == b).unwrap_or(0);
        let label = b.label();
        let key = b.key();
        let size = layout.size_of(b);
        let (up_allowed, down_allowed) = (allowed.clone(), allowed.clone());
        let mini = |id: (&'static str, &'static str), icon_name: IconName, tip: String| {
            Button::new(SharedString::from(format!("{}-{}", id.0, id.1))).ghost().size(ButtonSize::Mini).icon(icon_name).tooltip(tip)
        };
        let accent = p.accent;
        let bar = h_flex()
            .id(SharedString::from(format!("ov-bar-{key}")))
            .gap(px(4.))
            .h(px(32.))
            .pl(px(space::S))
            .pr(px(4.))
            .rounded(px(RADIUS_CONTROL))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .cursor_grab()
            .on_drag(DragBlock(b), move |_, _, _, cx| cx.new(|_| DragGhost(label.into())))
            .child(icon(IconName::GripVertical, p.faint, 14.))
            .child(div().flex_1().min_w_0().truncate().typeset(text::LABEL).text_color(p.text).child(label))
            .child(
                mini(("ov-up", key), IconName::ArrowUp, tr!("Move {label} up", "Subir {label}"))
                    .disabled(at == 0)
                    .on_click(cx.listener(move |this, _, w, cx| this.edit_layout(|l| l.nudge(b, -1, &up_allowed), w, cx))),
            )
            .child(
                mini(("ov-down", key), IconName::ArrowDown, tr!("Move {label} down", "Bajar {label}"))
                    .disabled(at + 1 >= shown.len())
                    .on_click(cx.listener(move |this, _, w, cx| this.edit_layout(|l| l.nudge(b, 1, &down_allowed), w, cx))),
            )
            .when(b.sizable(), |d| {
                d.child(
                    Segmented::pick(
                        SharedString::from(format!("ov-size-{key}")),
                        b.sizes().iter().map(|s| (*s, s.label())),
                        size,
                        cx,
                        move |this, size, w, cx| this.edit_layout(|l| l.set_size(b, size), w, cx),
                    )
                    .cell_width(64.),
                )
            })
            .child(
                mini(("ov-hide", key), IconName::EyeOff, tr!("Hide {label}", "Ocultar {label}"))
                    .on_click(cx.listener(move |this, _, w, cx| this.edit_layout(|l| l.set_shown(b, false), w, cx))),
            );
        div()
            .id(SharedString::from(format!("ov-frame-{key}")))
            .flex()
            .flex_col()
            .flex_1()
            .gap(px(space::S))
            .p(px(space::S))
            .rounded(px(RADIUS_CARD + space::S))
            .border_1()
            .border_dashed()
            .border_color(faded(accent, 0.55))
            .drag_over::<DragBlock>(move |s, _, _, _| s.border_color(accent).bg(faded(accent, 0.06)))
            .on_drop(cx.listener(move |this, d: &DragBlock, w, cx| {
                let moved = d.0;
                this.edit_layout(|l| l.drop_onto(moved, b), w, cx);
            }))
            .child(bar)
            .child(content)
            .into_any_element()
    }

    /// Hidden blocks, each a button that brings it back.
    pub(crate) fn hidden_tray(&self, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let layout = self.shown_layout();
        let hidden: Vec<Block> = self.overview_blocks().into_iter().filter(|b| !layout.shows(*b)).collect();
        if hidden.is_empty() {
            return None;
        }
        Some(
            h_flex()
                .flex_wrap()
                .gap(px(space::S))
                .p(px(space::M))
                .rounded(px(RADIUS_CARD))
                .border_1()
                .border_dashed()
                .border_color(p.control)
                .text_color(p.muted)
                .child(icon(IconName::EyeOff, p.faint, 14.))
                .child(t("Hidden from your Overview:", "Ocultos en tu Resumen:"))
                .children(hidden.into_iter().map(|b| {
                    Button::new(SharedString::from(format!("ov-show-{}", b.key())))
                        .small()
                        .icon(IconName::Plus)
                        .label(b.label())
                        .on_click(cx.listener(move |this, _, w, cx| this.edit_layout(|l| l.set_shown(b, true), w, cx)))
                }))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use ::gpui;
    use gpui_kit::TestAppContext;

    use crate::services::Store;
    use crate::services::overview_layout::{Block, OverviewLayout};

    /// Who may have which card (the web's `allowedBlocks`): the six newer
    /// cards' first three are everyone's, the office's three need the books.
    #[test]
    fn the_office_cards_need_the_books() {
        use crate::sync::wire::Role;
        let office = [Block::Collected, Block::Cash, Block::TopBalances];
        let everyone = [Block::DueToday, Block::Overdue, Block::NextDays];
        for role in [None, Some(Role::Owner), Some(Role::Admin), Some(Role::Manager), Some(Role::Accountant), Some(Role::Collector)] {
            let shown = super::blocks_for(role);
            assert!(everyone.iter().all(|b| shown.contains(b)), "{role:?}");
            assert_eq!(office.iter().all(|b| shown.contains(b)), role != Some(Role::Collector), "{role:?}");
            assert_eq!(shown.contains(&Block::Mine), role == Some(Role::Collector), "{role:?}");
        }
    }

    fn saved(a: &crate::app::VzApp) -> OverviewLayout {
        a.store.snapshot().unwrap().settings.overview_layout
    }

    /// Changes show at once on the draft and are kept only on Done; Restore
    /// default changes the draft too.
    #[gpui::test]
    fn arranging_keeps_changes_only_on_done(cx: &mut TestAppContext) {
        let (app, cx) = crate::ui::forms::test_app(cx, Store::in_memory());
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                a.start_arranging(cx);
                a.edit_layout(|l| l.set_shown(Block::Money, false), window, cx);
                a.edit_layout(|l| l.drop_onto(Block::Recent, Block::Today), window, cx);
                assert!(!a.shown_layout().shows(Block::Money));
                assert!(saved(a).shows(Block::Money));
                a.finish_arranging(window, cx);
            })
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                let kept = saved(a);
                assert!(!kept.shows(Block::Money));
                assert_eq!(kept.blocks[1], Block::Recent);
                assert!(!a.customizing && a.overview_draft.is_none());
                // Books kept only on this PC: nothing waits to go to an account.
                assert!(!a.settings().overview_pending && a.settings().overview_owner.is_empty());
                a.start_arranging(cx);
                a.edit_layout(|l| *l = OverviewLayout::default(), window, cx);
                assert_eq!(*a.shown_layout(), OverviewLayout::default());
                assert_eq!(saved(a), kept);
                a.finish_arranging(window, cx);
            })
        });
        cx.run_until_parked();
        app.update(cx, |a, _| assert_eq!(a.settings().overview_layout, OverviewLayout::default()));
    }

    /// Cancel with changes asks first and keeps nothing; with none it just
    /// ends. Leaving the page goes through the same question.
    #[gpui::test]
    fn cancel_asks_only_when_something_changed(cx: &mut TestAppContext) {
        use gpui_kit::component::WindowExt as _;
        let (app, cx) = crate::ui::forms::test_app(cx, Store::in_memory());
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                a.start_arranging(cx);
                a.leave_arranging(None, window, cx);
                assert!(!a.customizing);
                a.start_arranging(cx);
                a.edit_layout(|l| l.set_shown(Block::Growth, false), window, cx);
                a.navigate(crate::app::Route::Clients, window, cx);
                assert!(a.customizing && a.route == crate::app::Route::Overview);
            });
            assert!(window.has_active_dialog(cx));
        });
        // Discard: nothing kept, and the page it was going to opens.
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        app.update(cx, |a, _| {
            assert!(!a.customizing && a.overview_draft.is_none());
            assert!(saved(a).shows(Block::Growth));
            assert_eq!(a.route, crate::app::Route::Clients);
        });
    }

    /// Leaving with nothing changed goes at once; closing the question
    /// keeps the draft and the page.
    #[gpui::test]
    fn leaving_keeps_the_draft_until_discarded(cx: &mut TestAppContext) {
        use gpui_kit::component::WindowExt as _;
        let (app, cx) = crate::ui::forms::test_app(cx, Store::in_memory());
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                a.start_arranging(cx);
                a.navigate(crate::app::Route::Clients, window, cx);
                assert!(!a.customizing && a.route == crate::app::Route::Clients);
                a.navigate(crate::app::Route::Overview, window, cx);
                a.start_arranging(cx);
                a.edit_layout(|l| l.set_shown(Block::Growth, false), window, cx);
                a.leave_arranging(None, window, cx);
                // A second Cancel while it asks doesn't ask twice.
                a.leave_arranging(None, window, cx);
            });
            assert!(window.has_active_dialog(cx));
        });
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        app.update(cx, |a, _| {
            assert!(a.customizing && a.route == crate::app::Route::Overview);
            assert!(!a.shown_layout().shows(Block::Growth));
            assert!(saved(a).shows(Block::Growth));
        });
    }

    /// Restore default then Cancel keeps what was saved.
    #[gpui::test]
    fn restore_default_then_cancel_keeps_the_saved_cards(cx: &mut TestAppContext) {
        let (app, cx) = crate::ui::forms::test_app(cx, Store::in_memory());
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                a.start_arranging(cx);
                a.edit_layout(|l| l.set_shown(Block::Money, false), window, cx);
                a.finish_arranging(window, cx);
                a.start_arranging(cx);
                a.edit_layout(|l| *l = OverviewLayout::default(), window, cx);
                a.leave_arranging(None, window, cx);
            })
        });
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        app.update(cx, |a, _| {
            assert!(!a.customizing);
            assert!(!saved(a).shows(Block::Money));
            assert!(!a.settings().overview_layout.shows(Block::Money));
        });
    }
}
