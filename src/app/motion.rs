//! What the app remembers between frames so motion can answer a change:
//! a badge that counted up, a sync that just finished, a payment just
//! saved, a row just added, a layout just rearranged.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::*;

use super::VzApp;
use crate::ui::kit::SplashPlan;

/// A record the person just added, whose row glows for a moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fresh {
    Payment(i64),
}

#[derive(Default)]
pub(crate) struct Motion {
    /// The sync was sending changes at the last frame.
    pub(crate) sync_was_sending: bool,
    /// "Up to date" shows until then, after sending finished.
    pub(crate) up_to_date_until: Option<Instant>,
    /// The saved check, numbered so each one draws afresh.
    pub(crate) saved: Option<(u32, Instant)>,
    saved_count: u32,
    fresh: Vec<(Fresh, Instant)>,
    /// Blocks slide to their new places until then.
    glide_until: Option<Instant>,
    /// Collected payments the person confirmed or rejected, so their rows
    /// fold away once the cloud has them decided.
    deciding: Vec<Deciding>,
    /// The settings page shown last (its name and depth), and which way the
    /// one shown now slid in.
    settings_page: Option<(String, u8)>,
    settings_dir: i8,
    /// The launch splash, while it shows; `covering` while it hides the
    /// screen, which then arrives as the splash opens.
    pub(crate) splash: Option<SplashRun>,
    pub(crate) covering: bool,
    /// Where the rail's ring is this frame, for the splash's logo to fly to
    /// (set while the rail is laid out; none without a rail).
    pub(crate) rail_mark: Rc<Cell<Option<Bounds<Pixels>>>>,
}

/// A splash playing: when it started, how, and when the app was ready.
pub(crate) struct SplashRun {
    /// Its first frame (the clock starts when it is first drawn, so a slow
    /// first paint doesn't eat into the ring).
    started: Option<Instant>,
    plan: SplashPlan,
    ready: Option<Duration>,
    /// Debug captures: the splash held still at this moment.
    held: Option<Duration>,
}

impl SplashRun {
    fn at(&self) -> Duration {
        self.held.unwrap_or_else(|| self.started.map_or(Duration::ZERO, |s| s.elapsed()))
    }

    /// The splash drawn this frame.
    pub(crate) fn element(&self, rail_mark: &Rc<Cell<Option<Bounds<Pixels>>>>) -> crate::ui::kit::Splash {
        let line = crate::i18n::t("Still loading…", "Todavía cargando…");
        crate::ui::kit::Splash::new(self.plan, self.at(), self.ready, rail_mark.clone(), line)
    }

    /// The splash's logo flies to the rail's ring (the real one waits).
    pub(crate) fn flies(&self) -> bool {
        !self.plan.still()
    }
}

struct Deciding {
    id: String,
    asked: Instant,
    /// When it was first seen decided (its row starts folding then).
    left: Option<Instant>,
}

/// How long a moved block may take to settle.
const GLIDE_WINDOW: Duration = Duration::from_millis(900);
/// How long "Up to date" stays after sending.
pub(crate) const UP_TO_DATE: Duration = Duration::from_secs(2);

impl Motion {
    pub(crate) fn is_fresh(&self, f: Fresh) -> bool {
        self.fresh.iter().any(|(x, at)| *x == f && at.elapsed() < crate::ui::theme::motion::GLOW)
    }

    pub(crate) fn gliding(&self) -> bool {
        self.glide_until.is_some_and(|t| Instant::now() < t)
    }

    /// A collected payment was just confirmed or rejected here.
    pub(crate) fn mark_deciding(&mut self, id: String) {
        self.deciding.push(Deciding { id, asked: Instant::now(), left: None });
    }

    /// The decided payments whose rows fold away now. `waiting` tells which
    /// ones still wait (those keep their row as it is).
    pub(crate) fn folding(&mut self, waiting: impl Fn(&str) -> bool) -> Vec<String> {
        let now = Instant::now();
        for d in &mut self.deciding {
            if d.left.is_none() && !waiting(&d.id) {
                d.left = Some(now);
            }
        }
        // The cloud may take a while to answer; give up after half a minute.
        self.deciding.retain(|d| match d.left {
            Some(at) => now.duration_since(at) < crate::ui::kit::motion::FOLD,
            None => now.duration_since(d.asked) < Duration::from_secs(30),
        });
        self.deciding.iter().filter(|d| d.left.is_some()).map(|d| d.id.clone()).collect()
    }

    /// Which way the settings page `name` (at `depth`: 0 a category, 1 a
    /// page inside it) slides in: 1 deeper, -1 back, 0 a popup just opened.
    pub(crate) fn settings_slide(&mut self, page: Option<(String, u8)>) -> i8 {
        if page != self.settings_page {
            self.settings_dir = match (&self.settings_page, &page) {
                (Some((_, was)), Some((_, now))) => (*now as i8 - *was as i8).signum(),
                _ => 0,
            };
            self.settings_page = page;
        }
        self.settings_dir
    }
}

impl VzApp {
    /// Plays the launch splash over the first screen, until the app is ready.
    pub(crate) fn play_splash(&mut self, cx: &mut Context<Self>) {
        let plan = SplashPlan::new(cx.reduce_motion());
        self.motion.splash = Some(SplashRun { started: None, plan, ready: None, held: None });
        self.motion.covering = true;
        cx.notify();
    }

    /// Debug captures: the splash held at `at`, the app ready at `ready`.
    pub(crate) fn hold_splash(&mut self, at: Duration, ready: Option<Duration>) {
        let plan = SplashPlan::new(false);
        self.motion.splash = Some(SplashRun { started: None, plan, ready, held: Some(at) });
        self.motion.covering = splash_step(plan, at, ready, false).covering;
    }

    /// Moves the splash on, once a frame before anything is laid out: notes
    /// when the app is ready, keeps the screen back until the splash opens,
    /// and removes it when it is over.
    pub(crate) fn tick_splash(&mut self) {
        self.motion.rail_mark.set(None);
        let Some(run) = self.motion.splash.as_mut().filter(|r| r.held.is_none()) else {
            return;
        };
        run.started.get_or_insert_with(Instant::now);
        let (plan, at, ready) = (run.plan, run.at(), run.ready);
        // Only asked while waiting: once ready, it stays ready.
        let now = ready.is_none() && self.ready_to_show();
        let step = splash_step(plan, at, ready, now);
        self.motion.covering = step.covering;
        match self.motion.splash.as_mut() {
            Some(_) if step.over => self.motion.splash = None,
            Some(run) => run.ready = step.ready,
            None => {}
        }
    }

    /// Draws the green check in the middle of the window for a moment.
    pub(crate) fn show_saved_check(&mut self, cx: &mut Context<Self>) {
        self.motion.saved_count += 1;
        self.motion.saved = Some((self.motion.saved_count, Instant::now()));
        let shown = self.motion.saved_count;
        self.later(crate::ui::kit::SavedCheck::SHOWN, cx, move |app| {
            if app.motion.saved.is_some_and(|(n, _)| n == shown) {
                app.motion.saved = None;
            }
        });
    }

    /// Makes the row of a record just added glow.
    pub(crate) fn mark_fresh(&mut self, f: Fresh) {
        self.motion.fresh.retain(|(_, at)| at.elapsed() < crate::ui::theme::motion::GLOW);
        self.motion.fresh.push((f, Instant::now()));
    }

    /// The layout is about to change on purpose: let blocks slide.
    pub(crate) fn arm_glide(&mut self) {
        self.motion.glide_until = Some(Instant::now() + GLIDE_WINDOW);
    }

    /// Notes the sync's state; after sending ends with nothing left, shows
    /// "Up to date" for a moment.
    pub(crate) fn note_sync(&mut self, sending: bool, synced: bool, cx: &mut Context<Self>) {
        if self.motion.sync_was_sending && !sending && synced {
            self.motion.up_to_date_until = Some(Instant::now() + UP_TO_DATE);
            self.later(UP_TO_DATE, cx, |_| {});
        }
        self.motion.sync_was_sending = sending;
    }

    /// Runs `f` after `wait`, then redraws.
    pub(crate) fn later(&self, wait: Duration, cx: &mut Context<Self>, f: impl FnOnce(&mut VzApp) + 'static) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |app, cx| {
                f(app);
                cx.notify();
            });
        })
        .detach();
    }
}

/// The splash at `at`: when the app was ready (kept once known), whether it
/// still hides the screen, and whether it is over. `ready_now`: the app is
/// ready this frame. After `SplashPlan::GIVE_UP` it counts as ready, so the
/// splash can never keep the person out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SplashStep {
    pub(crate) ready: Option<Duration>,
    pub(crate) covering: bool,
    pub(crate) over: bool,
}

pub(crate) fn splash_step(plan: SplashPlan, at: Duration, ready: Option<Duration>, ready_now: bool) -> SplashStep {
    let ready = ready.or_else(|| (ready_now || at >= SplashPlan::GIVE_UP).then_some(at));
    let over = ready.is_some_and(|r| at >= plan.ends_at(r));
    SplashStep { ready, covering: !over && ready.is_none_or(|r| at < plan.reveal_at(r)), over }
}

#[cfg(test)]
mod splash_tests {
    use core::prelude::v1::test;

    use super::*;

    const fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn it_covers_until_the_app_is_ready_then_opens_and_ends() {
        let plan = SplashPlan::new(false);
        let waiting = splash_step(plan, ms(5000), None, false);
        assert_eq!(waiting, SplashStep { ready: None, covering: true, over: false });
        // Ready at 5 s: it opens 180 ms later and is gone 1,050 ms after that.
        let ready = splash_step(plan, ms(5000), None, true);
        assert_eq!(ready, SplashStep { ready: Some(ms(5000)), covering: true, over: false });
        assert!(!splash_step(plan, ms(5180), ready.ready, false).covering);
        assert!(!splash_step(plan, ms(6229), ready.ready, false).over);
        assert_eq!(splash_step(plan, ms(6230), ready.ready, false), SplashStep { ready: Some(ms(5000)), covering: false, over: true });
    }

    #[test]
    fn once_ready_it_never_goes_back_to_waiting() {
        let plan = SplashPlan::new(false);
        let step = splash_step(plan, ms(3000), Some(ms(2000)), false);
        assert_eq!(step.ready, Some(ms(2000)), "kept, though the app is not ready this frame");
        assert!(!step.covering);
    }

    #[test]
    fn it_gives_up_waiting_so_nobody_is_kept_out() {
        let plan = SplashPlan::new(false);
        assert!(splash_step(plan, SplashPlan::GIVE_UP - ms(1), None, false).covering);
        let gave_up = splash_step(plan, SplashPlan::GIVE_UP, None, false);
        assert_eq!(gave_up.ready, Some(SplashPlan::GIVE_UP));
        let end = plan.ends_at(SplashPlan::GIVE_UP);
        assert_eq!(splash_step(plan, end, gave_up.ready, false), SplashStep { ready: gave_up.ready, covering: false, over: true });
    }

    #[test]
    fn without_animation_it_is_gone_soon_after_ready() {
        let plan = SplashPlan::new(true);
        let ready = splash_step(plan, ms(0), None, true);
        assert!(ready.covering, "the logo shows for 350 ms");
        assert!(!splash_step(plan, ms(350), ready.ready, false).covering);
        assert!(splash_step(plan, ms(600), ready.ready, false).over);
    }
}
