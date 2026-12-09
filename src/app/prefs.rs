//! The person's own choices that follow them to every device, the same as
//! the web app (convex/prefs.ts): the period Interest earned shows and the
//! tour. This PC keeps a copy in its settings, for offline; online, the
//! account's copy wins, and a copy made here before the account had one goes
//! up. The hero's four figures are kept per business since Project 02 (pick
//! 3A, `app::overview_cards`): the account's older copy is only read, as
//! the start for a business that has none here. The colour theme follows the web's own rules
//! (`src/lib/palette-account.ts`, `PaletteSync`); light, dark or Auto stays
//! this PC's.

use gpui_kit::*;
use serde_json::{Value, json};

use super::VzApp;
use crate::domain::periods::Period;
use crate::services::hero_layout::{self, Layout};
use crate::services::settings::{ColorTheme, MidnightNote};
use crate::sync::outbox::Outcome;

/// The colour theme and the account (the web's `palette-sync.tsx`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PaletteSync {
    /// The account answered once this session.
    pub settled: bool,
    /// The person picked a theme here before that first answer.
    pub picked_early: bool,
    /// A theme sent up that the account hasn't echoed or settled yet.
    pub sent: Option<ColorTheme>,
}

/// What to do with the account's theme: take it here, or send this PC's up.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct PaletteStep {
    pub apply: Option<ColorTheme>,
    pub send: Option<ColorTheme>,
}

impl PaletteSync {
    /// The account's answer (`saved`: its `palette`, if any) with `here` this
    /// PC's theme. The first answer wins unless this PC has the newer choice
    /// (picked before it came) or a choice the account never had (not the
    /// default); later answers are ignored until the account echoes what was
    /// sent, then a different theme came from another device.
    pub fn answer(&mut self, saved: Option<&str>, here: ColorTheme) -> PaletteStep {
        let theme = saved.and_then(ColorTheme::from_key);
        if !self.settled {
            self.settled = true;
            if let Some(t) = theme.filter(|_| !self.picked_early) {
                return PaletteStep { apply: (t != here).then_some(t), send: None };
            }
            if theme != Some(here) && (self.picked_early || here != ColorTheme::Midnight) {
                self.sent = Some(here);
                return PaletteStep { apply: None, send: Some(here) };
            }
            return PaletteStep::default();
        }
        if let Some(sent) = self.sent {
            if theme == Some(sent) {
                self.sent = None;
            }
            return PaletteStep::default();
        }
        PaletteStep { apply: theme.filter(|t| *t != here), send: None }
    }

    /// A theme picked here: sent once the account has answered, else kept for
    /// the first answer to carry up. Returns whether to send it now.
    pub fn picked(&mut self, t: ColorTheme) -> bool {
        if self.settled {
            self.sent = Some(t);
            true
        } else {
            self.picked_early = true;
            false
        }
    }
}

impl VzApp {
    /// Reads the choices kept with the account (once the cloud can answer).
    pub(crate) fn load_prefs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(answer) = self.cloud_query("prefs:mine", json!({})) else { return };
        cx.spawn_in(window, async move |this, cx| {
            let Outcome::Accepted(v) = answer.await.unwrap_or(Outcome::NoAnswer) else { return };
            let _ = this.update_in(cx, |app, window, cx| app.take_prefs(&v, window, cx));
        })
        .detach();
    }

    /// The account's copy replaces this PC's; with none there yet, this
    /// PC's goes up. The figures only start from the account's.
    pub(super) fn take_prefs(&mut self, v: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let mut s = self.snap.settings.clone();
        let (mut period_up, mut tour_up) = (None, None);
        match v.get("tour").and_then(Value::as_str) {
            Some(t) => s.tour = t.to_string(),
            None if !s.tour.is_empty() => tour_up = Some(s.tour.clone()),
            None => {}
        }
        self.prefs_known = true;
        let figures = starting_figures(&s.hero_figures, v);
        let started = figures.is_some();
        if let Some(h) = figures {
            s.hero_figures = h;
            // This person's own: they may go up for this business.
            if let Some(me) = self.overview_author() {
                s.hero_owner = me;
                s.hero_pending = false;
            }
        }
        match v.get("interestPeriod").and_then(Value::as_str) {
            Some(p) => s.interest_period = Period::from_key(p),
            None => period_up = Some(s.interest_period),
        }
        if period_up.is_some() || tour_up.is_some() {
            self.send_prefs(period_up, tour_up);
        }
        let step = self.palette_sync.answer(v.get("palette").and_then(Value::as_str), s.color_theme);
        if let Some(t) = step.apply {
            s.color_theme = t;
        }
        if let Some(t) = step.send {
            self.send_palette(t, cx);
        }
        if s != self.snap.settings {
            // This PC's own settings: kept here, never sent as the business's.
            if let Err(e) = self.store.save_settings(&s) {
                log::warn!("the account's Overview choices weren't kept here: {e:#}");
                return;
            }
            let repaint = s.color_theme != self.snap.settings.color_theme;
            self.reload(cx);
            if repaint {
                self.apply_theme(cx);
            }
        }
        // The business's row may have none yet: these go up for it.
        if started {
            self.load_overview(window, cx);
        }
    }

    /// Sends the colour theme up; once the cloud settles it, later answers
    /// count again (a refusal leaves this PC's theme as it is). Unlike the
    /// web, which holds a live answer, the account's newer theme comes with
    /// the next answer (the next time the cloud connects).
    fn send_palette(&self, t: ColorTheme, cx: &mut Context<Self>) {
        let Some(answer) = self.cloud_call("prefs:save", json!({ "palette": t.key() })) else { return };
        cx.spawn(async move |this, cx| {
            let _ = answer.await;
            let _ = this.update(cx, |app, _| {
                if app.palette_sync.sent == Some(t) {
                    app.palette_sync.sent = None;
                }
            });
        })
        .detach();
    }

    /// The colour theme picked in Settings › Appearance: shown at once, kept
    /// here, sent to the account; it also retires the Midnight note.
    pub(crate) fn set_color_theme(&mut self, t: ColorTheme, window: &mut Window, cx: &mut Context<Self>) {
        self.update_settings(
            |s| {
                s.color_theme = t;
                s.midnight_note = MidnightNote::Seen;
            },
            window,
            cx,
        );
        if self.palette_sync.picked(t) {
            self.send_palette(t, cx);
        }
    }

    /// Sends a change to the account. Offline it isn't sent; this PC keeps
    /// it and the next change online carries it up.
    pub(crate) fn send_prefs(&self, period: Option<Period>, tour: Option<String>) {
        let mut args = serde_json::Map::new();
        if let Some(p) = period {
            args.insert("interestPeriod".into(), p.key().into());
        }
        if let Some(t) = tour {
            args.insert("tour".into(), t.into());
        }
        // The answer isn't needed: a refusal leaves this PC's copy as it is.
        drop(self.cloud_call("prefs:save", Value::Object(args)));
    }

    /// The hero's figures as this person sees them (their role decides what
    /// they may pick).
    pub(crate) fn hero_layout(&self) -> Layout {
        hero_layout::parse(&self.settings().hero_figures, self.role())
    }

    /// Kept for this business at once; on a cloud business it also goes to
    /// the account as this person's (`send_figures`).
    pub(crate) fn set_hero_layout(&mut self, layout: Layout, window: &mut Window, cx: &mut Context<Self>) {
        let text = hero_layout::to_text(&layout);
        self.figure_picks += 1;
        self.update_settings(|s| s.hero_figures = text, window, cx);
        self.send_figures(window, cx);
    }

    pub(crate) fn set_interest_period(&mut self, period: Period, window: &mut Window, cx: &mut Context<Self>) {
        self.update_settings(|s| s.interest_period = period, window, cx);
        self.send_prefs(Some(period), None);
    }
}

/// The account's figures (`prefs:mine`'s `hero`), as the start for a
/// business with none chosen here yet; never over a choice made here.
fn starting_figures(here: &str, account: &Value) -> Option<String> {
    let h = account.get("hero").and_then(Value::as_str)?;
    (here.is_empty() && !h.is_empty()).then(|| h.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ColorTheme::{Emerald, Graphite, Midnight};
    use core::prelude::v1::test;

    fn first(saved: Option<&str>, here: ColorTheme, picked_early: bool) -> PaletteStep {
        PaletteSync { picked_early, ..Default::default() }.answer(saved, here)
    }

    fn step(apply: Option<ColorTheme>, send: Option<ColorTheme>) -> PaletteStep {
        PaletteStep { apply, send }
    }

    // The web's palette-account.test.ts, case for case.
    #[test]
    fn the_first_answer_follows_the_webs_rules() {
        // The account's theme wins on a PC that shows another.
        assert_eq!(first(Some("graphite"), Midnight, false), step(Some(Graphite), None));
        assert_eq!(first(Some("emerald"), Emerald, false), step(None, None));
        // A PC's own choice goes up when the account has none, but not the default.
        assert_eq!(first(None, Emerald, false), step(None, Some(Emerald)));
        assert_eq!(first(None, Midnight, false), step(None, None));
        // A theme picked before the account answered stays and goes up.
        assert_eq!(first(Some("emerald"), Graphite, true), step(None, Some(Graphite)));
        assert_eq!(first(None, Midnight, true), step(None, Some(Midnight)));
        // Anything that is not a theme is ignored.
        assert_eq!(first(Some("sapphire"), Midnight, false), step(None, None));
    }

    #[test]
    fn later_answers_wait_for_the_echo_then_follow_other_devices() {
        let mut s = PaletteSync { settled: true, ..Default::default() };
        // A change made on another device.
        assert_eq!(s.answer(Some("emerald"), Midnight), step(Some(Emerald), None));
        assert_eq!(s.answer(Some("midnight"), Midnight), step(None, None));
        assert_eq!(s.answer(Some("sapphire"), Midnight), step(None, None));
        // A pick here is sent; older answers are ignored until the account echoes it.
        assert!(s.picked(Graphite));
        assert_eq!(s.answer(Some("emerald"), Graphite), step(None, None));
        assert_eq!(s.answer(Some("graphite"), Graphite), step(None, None));
        assert_eq!(s.sent, None);
        assert_eq!(s.answer(Some("emerald"), Graphite), step(Some(Emerald), None));
    }

    #[test]
    fn a_pick_before_the_first_answer_waits_for_it() {
        let mut s = PaletteSync::default();
        assert!(!s.picked(Emerald));
        assert!(s.picked_early);
        // The first answer then carries it up and waits for its echo.
        assert_eq!(s.answer(Some("midnight"), Emerald), step(None, Some(Emerald)));
        assert_eq!(s.sent, Some(Emerald));
        assert!(s.settled);
    }

    /// The account's figures only start a business with none chosen here.
    #[test]
    fn the_accounts_figures_only_fill_an_empty_choice() {
        let account = json!({ "hero": "[1]" });
        assert_eq!(starting_figures("", &account), Some("[1]".into()));
        assert_eq!(starting_figures("[2]", &account), None);
        assert_eq!(starting_figures("", &json!({})), None);
        assert_eq!(starting_figures("", &json!({ "hero": "" })), None);
    }
}
