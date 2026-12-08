//! The privacy screen (V2 slice 5): after the minutes without use this PC
//! chose (Settings › Privacy, 2 by default, Off turns it off), and when the
//! window is minimized, a solid cover with the Acervus mark hides the whole
//! window, open forms and popups included. A click or a key brings
//! everything back, and that first key is not passed to a form. Nothing is
//! signed out. It covers the app's own pages only, not the sign-in screen
//! or the welcome, and leaving the window for another app does not cover it
//! (owner pick Z1 A).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::component::v_flex;
use gpui_kit::*;

use super::VzApp;
use crate::i18n::t;
use crate::ui::theme::{Typeset as _, palette, space, text};

/// Above every popup (100), dialog, message (2) and the tour (3).
const COVER_PRIORITY: usize = 1000;

/// The cover's state, shared with the key and mouse watchers, which run
/// outside the app's own updates.
pub(crate) struct Privacy {
    last_use: Cell<Instant>,
    covered: Cell<bool>,
    /// The cover takes the keyboard while it shows, so no form sees the key
    /// that brings the app back; this is where the keyboard was.
    focus: FocusHandle,
    focus_before: RefCell<Option<FocusHandle>>,
    /// The app's own, for when nothing had the keyboard.
    app_focus: FocusHandle,
}

impl Privacy {
    pub(crate) fn new(app_focus: FocusHandle, cx: &mut App) -> Rc<Self> {
        Rc::new(Self {
            last_use: Cell::new(Instant::now()),
            covered: Cell::new(false),
            focus: cx.focus_handle(),
            focus_before: RefCell::new(None),
            app_focus,
        })
    }

    fn note_use(&self) {
        self.last_use.set(Instant::now());
    }

    pub(crate) fn is_covered(&self) -> bool {
        self.covered.get()
    }

    /// Covers the window and takes the keyboard.
    pub(crate) fn cover(&self, window: &mut Window, cx: &mut App) {
        if self.covered.replace(true) {
            return;
        }
        *self.focus_before.borrow_mut() = window.focused(cx);
        window.focus(&self.focus, cx);
    }

    /// Takes the cover away and gives the keyboard back; true when the
    /// cover was showing.
    fn reveal(&self, window: &mut Window, cx: &mut App) -> bool {
        self.note_use();
        if !self.covered.replace(false) {
            return false;
        }
        // Back to where the keyboard was, or to the app when nothing had it
        // (otherwise it would stay with the cover, gone, and the shortcuts
        // with it).
        let before = self.focus_before.borrow_mut().take().unwrap_or_else(|| self.app_focus.clone());
        window.focus(&before, cx);
        true
    }
}

/// Notes each `E` anywhere in the window as use.
fn note_use_on<E: MouseEvent>(state: &Rc<Privacy>, window: &mut Window) {
    let state = state.clone();
    window.on_mouse_event(move |_: &E, phase, _, _| {
        if phase == DispatchPhase::Capture {
            state.note_use();
        }
    });
}

/// True once `minutes` have passed since the last use; never when off (0).
pub(crate) fn idle_too_long(last_use: Instant, now: Instant, minutes: u8) -> bool {
    minutes > 0 && now.saturating_duration_since(last_use) >= Duration::from_secs(u64::from(minutes) * 60)
}

#[cfg(windows)]
fn is_minimized(window: &Window) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::IsIconic;
    crate::file_picker::owner_of(window).is_some_and(|hwnd| unsafe { IsIconic(HWND(hwnd as *mut _)) }.as_bool())
}

#[cfg(not(windows))]
fn is_minimized(_: &Window) -> bool {
    false
}

impl VzApp {
    /// Watches the keys and the clock (called once from `VzApp::new`).
    pub(crate) fn start_privacy(&self, window: &mut Window, cx: &mut Context<Self>) {
        // Every key in this window, before anything handles it. The one that
        // brings the app back goes no further: no shortcut runs and Windows
        // types no character.
        let state = self.privacy.clone();
        let main = window.window_handle();
        let this = cx.weak_entity();
        cx.intercept_keystrokes(move |_, window, cx| {
            if window.window_handle() != main {
                return;
            }
            if state.reveal(window, cx) {
                cx.stop_propagation();
                let _ = this.update(cx, |_, cx| cx.notify());
            }
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this.update_in(cx, |app, window, cx| app.privacy_tick(window, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Covers the window once it has gone unused long enough, or is
    /// minimized; takes the cover away where it doesn't belong.
    pub(crate) fn privacy_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let minimized = is_minimized(window);
        self.privacy_check(minimized, window, cx);
    }

    fn privacy_check(&mut self, minimized: bool, window: &mut Window, cx: &mut Context<Self>) {
        let minutes = self.snap.settings.privacy_minutes;
        if minutes == 0 || !self.privacy_applies() {
            if self.privacy.is_covered() {
                self.privacy.reveal(window, cx);
                cx.notify();
            }
            return;
        }
        if self.privacy.is_covered() {
            return;
        }
        if minimized || idle_too_long(self.privacy.last_use.get(), Instant::now(), minutes) {
            self.privacy.cover(window, cx);
            cx.notify();
        }
    }

    /// The app's own pages are showing: not the sign-in screen or the welcome.
    fn privacy_applies(&self) -> bool {
        !self.sign_in.open && self.business_gate().is_none()
    }

    /// Notes each mouse move, click and scroll anywhere in the window, so
    /// using a popup counts as use too.
    pub(crate) fn privacy_watcher(&self) -> impl IntoElement {
        let state = self.privacy.clone();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                note_use_on::<MouseMoveEvent>(&state, window);
                note_use_on::<MouseDownEvent>(&state, window);
                note_use_on::<ScrollWheelEvent>(&state, window);
            },
        )
        .absolute()
        .size_0()
    }

    /// The cover while it shows, over everything.
    pub(crate) fn render_privacy(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        (self.privacy.is_covered() && self.privacy_applies())
            .then(|| deferred(self.privacy_cover(cx)).with_priority(COVER_PRIORITY).into_any_element())
    }

    fn privacy_cover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        div()
            .id("privacy-cover")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .bg(p.ground)
            .flex()
            .items_center()
            .justify_center()
            .track_focus(&self.privacy.focus)
            .on_any_mouse_down(cx.listener(|app, _, window, cx| {
                app.privacy.reveal(window, cx);
                cx.stop_propagation();
                cx.notify();
            }))
            .child(
                v_flex()
                    .items_center()
                    .gap(px(space::M))
                    .child(super::brand::mark_at(&p, 56.))
                    .child(
                        div()
                            .pt(px(space::S))
                            .typeset(text::SHEET_TITLE)
                            .text_color(p.text)
                            .child(t("Acervus is hidden", "Acervus está oculto")),
                    )
                    .child(
                        div()
                            .typeset(text::BODY)
                            .text_color(p.muted)
                            .child(t("Click or press a key to continue", "Haz clic o pulsa una tecla para continuar")),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use ::gpui;
    use core::prelude::v1::test;

    use super::*;
    use crate::domain::portfolio::EntryKind;
    use crate::services::Store;
    use crate::ui::forms::test_app;
    use gpui_kit::component::WindowExt as _;

    /// Over an open form, the first key only takes the cover away: it types
    /// nothing, so the untouched form still closes on Escape.
    #[gpui::test]
    fn the_first_key_only_reveals(cx: &mut TestAppContext) {
        let (app, cx) = test_app(cx, Store::in_memory());
        cx.update(|window, cx| app.update(cx, |a, cx| a.open_entry_form(EntryKind::Expense, None, window, cx)));
        cx.run_until_parked();
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                a.privacy.cover(window, cx);
                cx.notify();
            })
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("1");
        assert!(!cx.update(|_, cx| app.read(cx).privacy.is_covered()), "the key revealed");
        assert!(cx.update(|window, cx| window.has_active_dialog(cx)), "the form is still open");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)), "nothing was typed, so the form just closes");
    }

    /// A shortcut pressed while covered only reveals: no form opens.
    #[gpui::test]
    fn a_shortcut_only_reveals(cx: &mut TestAppContext) {
        let (app, cx) = test_app(cx, Store::in_memory());
        cx.update(|_, cx| crate::app::bind_keys(cx));
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                a.privacy.cover(window, cx);
                cx.notify();
            })
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("ctrl-n");
        cx.run_until_parked();
        assert!(!cx.update(|_, cx| app.read(cx).privacy.is_covered()));
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)), "New client did not open");
        // Uncovered, the same shortcut works.
        cx.simulate_keystrokes("ctrl-n");
        cx.run_until_parked();
        assert!(cx.update(|window, cx| window.has_active_dialog(cx)), "New client opens");
    }

    /// Minimizing covers at once, whatever the minutes; not when off.
    #[gpui::test]
    fn minimizing_covers_at_once(cx: &mut TestAppContext) {
        let (app, cx) = test_app(cx, Store::in_memory());
        let minimized = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| app.update(cx, |a, cx| a.privacy_check(true, window, cx)));
            cx.update(|_, cx| app.read(cx).privacy.is_covered())
        };
        cx.update(|window, cx| app.update(cx, |a, cx| a.update_settings(|s| s.privacy_minutes = 0, window, cx)));
        assert!(!minimized(cx), "off");
        cx.update(|window, cx| app.update(cx, |a, cx| a.update_settings(|s| s.privacy_minutes = 10, window, cx)));
        assert!(minimized(cx), "just used, but minimized");
    }

    /// When nothing had the keyboard, it goes back to the app, so the
    /// shortcuts still work after the cover.
    #[gpui::test]
    fn the_keyboard_goes_back_to_the_app(cx: &mut TestAppContext) {
        let (app, cx) = test_app(cx, Store::in_memory());
        cx.update(|_, cx| crate::app::bind_keys(cx));
        cx.update(|window, cx| {
            window.blur(cx);
            app.update(cx, |a, cx| a.privacy.cover(window, cx));
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("x");
        assert!(cx.update(|window, cx| app.read(cx).focus.is_focused(window)));
        cx.simulate_keystrokes("ctrl-n");
        cx.run_until_parked();
        assert!(cx.update(|window, cx| window.has_active_dialog(cx)), "New client opens");
    }

    /// A click anywhere on the cover takes it away.
    #[gpui::test]
    fn a_click_reveals(cx: &mut TestAppContext) {
        let (app, cx) = test_app(cx, Store::in_memory());
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                a.privacy.cover(window, cx);
                cx.notify();
            })
        });
        cx.run_until_parked();
        cx.simulate_click(point(px(40.), px(40.)), Modifiers::none());
        assert!(!cx.update(|_, cx| app.read(cx).privacy.is_covered()));
    }

    /// The clock covers after the chosen minutes, and not when off.
    #[gpui::test]
    fn the_clock_covers_after_the_chosen_minutes(cx: &mut TestAppContext) {
        let (app, cx) = test_app(cx, Store::in_memory());
        let tick = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| app.update(cx, |a, cx| a.privacy_tick(window, cx)));
            cx.update(|_, cx| app.read(cx).privacy.is_covered())
        };
        assert!(!tick(cx), "just used");
        let long_ago = Instant::now().checked_sub(Duration::from_secs(180)).unwrap();
        cx.update(|_, cx| app.read(cx).privacy.last_use.set(long_ago));
        cx.update(|window, cx| app.update(cx, |a, cx| a.update_settings(|s| s.privacy_minutes = 0, window, cx)));
        assert!(!tick(cx), "off never covers");
        cx.update(|window, cx| app.update(cx, |a, cx| a.update_settings(|s| s.privacy_minutes = 2, window, cx)));
        assert!(tick(cx), "three minutes unused with two chosen");
    }

    #[test]
    fn covers_once_the_chosen_minutes_pass_and_never_when_off() {
        let start = Instant::now();
        let after = |secs| start + Duration::from_secs(secs);
        assert!(!idle_too_long(start, after(119), 2));
        assert!(idle_too_long(start, after(120), 2));
        assert!(idle_too_long(start, after(60), 1));
        assert!(!idle_too_long(start, after(599), 10));
        assert!(!idle_too_long(start, after(86_400), 0), "Off never covers");
        // A use noted after the tick's clock reading doesn't count as idle.
        assert!(!idle_too_long(after(5), start, 1));
    }
}
