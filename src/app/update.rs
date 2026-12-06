//! Whether a newer version is out: asked of the Acervus site while signed
//! in and online, or turned away by the cloud as too old, at launch and
//! every few hours (`sync::update`). The account panel shows "Version … is
//! ready" only then, and opens the window with what's new and "Update now".

use std::time::{Duration, Instant};

use gpui_kit::*;

use super::VzApp;
use crate::sync::update::{self, Release};

/// How often to ask again.
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// After a failed look, the wait before the next try.
const RETRY: Duration = Duration::from_secs(30 * 60);

#[derive(Default)]
pub(crate) struct Updates {
    /// A newer version, once found.
    pub(crate) available: Option<Release>,
    asked: Option<(Instant, bool)>,
    asking: bool,
    /// What Settings › About's "Check for updates" found last.
    pub(crate) manual: Option<Manual>,
}

/// The answer to "Check for updates" (Settings › About).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Manual {
    Checking,
    UpToDate,
    /// Signed out or offline: nothing to ask.
    Offline,
    Failed,
}

impl VzApp {
    /// Settings › About's "Check for updates": asks now; a newer version
    /// opens the "Update available" window, otherwise About says why not.
    pub(crate) fn check_update_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.updates.asking {
            return;
        }
        let Some(ep) = self.update_site() else {
            self.updates.manual = Some(Manual::Offline);
            cx.notify();
            return;
        };
        self.updates.asking = true;
        self.updates.manual = Some(Manual::Checking);
        cx.notify();
        let task = cx.background_spawn(async move { update::check(&ep) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.updates.asking = false;
                app.updates.asked = Some((Instant::now(), result.is_ok()));
                match result {
                    Ok(Some(found)) => {
                        app.updates.available = Some(found);
                        app.updates.manual = None;
                        app.open_update(window, cx);
                    }
                    Ok(None) => app.updates.manual = Some(Manual::UpToDate),
                    Err(e) => {
                        log::info!("update check: {e}");
                        app.updates.manual = Some(Manual::Failed);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Where to ask for a newer version, when it can be asked: signed in and
    /// online, or turned away by the cloud as too old. The site isn't the
    /// cloud's sync, and a build too old to sync needs the update most.
    fn update_site(&self) -> Option<crate::sync::auth::Endpoints> {
        // The demo never asks the real cloud.
        self.cloud.as_ref().filter(|c| !super::demo::active() && (c.online || c.update_required.is_some())).map(|c| c.endpoints.clone())
    }

    /// Asks for a newer version when it's time (called every minute and
    /// when the cloud comes online).
    pub(crate) fn maybe_check_update(&mut self, cx: &mut Context<Self>) {
        let due = match self.updates.asked {
            None => true,
            Some((at, ok)) => at.elapsed() >= if ok { EVERY } else { RETRY },
        };
        if self.updates.asking || !due {
            return;
        }
        let Some(ep) = self.update_site() else { return };
        self.updates.asking = true;
        let task = cx.background_spawn(async move { update::check(&ep) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                app.updates.asking = false;
                app.updates.asked = Some((Instant::now(), result.is_ok()));
                match result {
                    Ok(found) => {
                        if found.is_some() && app.updates.available != found {
                            log::info!("a newer version is out: {:?}", found.as_ref().map(|r| &r.version));
                        }
                        app.updates.available = found;
                    }
                    Err(e) => log::info!("update check: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    // The test macro's own name, and GPUI's crate name for `#[gpui::test]`.
    use ::gpui;
    use core::prelude::v1::test;

    use super::*;
    use crate::services::Store;

    fn asking(app: &gpui::Entity<VzApp>, cx: &mut gpui::VisualTestContext) -> bool {
        cx.update(|_, cx| app.read(cx).updates.asking)
    }

    #[gpui::test]
    fn a_build_too_old_to_sync_still_looks_for_its_update(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (app, cx) = crate::ui::forms::test_app(cx, Store::open(dir.path().join("pc.db")).unwrap());
        // Signed in, the cloud out of reach (a closed local port).
        cx.update(|window, cx| {
            app.update(cx, |app, cx| {
                app.demo_gate(Vec::new(), Vec::new(), window, cx);
                app.cloud.as_mut().unwrap().online = false;
            })
        });
        cx.update(|_, cx| app.update(cx, |app, cx| app.maybe_check_update(cx)));
        assert!(!asking(&app, cx), "offline: nothing to ask");
        cx.update(|window, cx| app.update(cx, |app, cx| app.check_update_now(window, cx)));
        assert_eq!(cx.update(|_, cx| app.read(cx).updates.manual), Some(Manual::Offline));

        // The cloud turned this build away: the site is asked all the same.
        cx.update(|_, cx| {
            app.update(cx, |app, cx| {
                app.cloud.as_mut().unwrap().update_required = Some("0.99.0".into());
                app.maybe_check_update(cx);
            })
        });
        assert!(asking(&app, cx), "looks for the newer version it needs");
        cx.run_until_parked();
        // Settings › About's "Check for updates" asks too, instead of "offline".
        cx.update(|window, cx| app.update(cx, |app, cx| app.check_update_now(window, cx)));
        assert_eq!(cx.update(|_, cx| app.read(cx).updates.manual), Some(Manual::Checking));
        cx.run_until_parked();
    }
}
