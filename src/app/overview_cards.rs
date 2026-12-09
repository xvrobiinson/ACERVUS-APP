//! The person's Overview cards for the open business, kept with the account
//! per business (`overview:mine`/`overview:save`, the PWA's
//! `convex/overview.ts`, Project 02 P2-1), the same as on the web. This PC
//! keeps a copy in that business's books, for offline; books kept only on
//! this PC keep it there and nothing goes up.
//!
//! The copy here says whose cards it is (`overview_owner`: empty until an
//! account has them) and whether a change made here waits for the account
//! (`overview_pending`, "Saved on this PC"): it goes up on Done, and again
//! whenever the cloud comes back until it's taken. Otherwise the account's
//! copy wins; the last save to reach it wins between devices (P2-0 pick
//! 1A). The first time a person opens a business with nothing there, this
//! PC's layout goes up for it, if it is this PC's own or theirs (pick 7A):
//! on a shared PC another person's cards never go up as someone else's.
//! This isn't the money outbox: nothing here touches the books.

use gpui_kit::*;
use serde_json::{Value, json};

use super::VzApp;
use crate::i18n::t;
use crate::services::overview_web;
use crate::sync::outbox::Outcome;

/// What to do with the account's answer.
#[derive(Debug, PartialEq)]
pub(crate) enum CardsStep {
    /// Show the account's cards (empty: the default).
    Take(String),
    /// Send this PC's: the account has none for this business yet, or this
    /// person's change here hasn't reached it.
    Send,
}

/// The copy here: whose cards they are (empty: this PC's own) and whether a
/// change made here waits for the account.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Here<'a> {
    pub owner: &'a str,
    pub pending: bool,
}

/// `answer`: `overview:mine`'s (null when `me` has nothing there for this
/// business).
pub(crate) fn cards_step(answer: &Value, here: Here, me: &str) -> CardsStep {
    let theirs = !here.owner.is_empty() && here.owner != me;
    if answer.is_null() {
        // Another person's cards stay theirs: this person starts on the default.
        return if theirs { CardsStep::Take(String::new()) } else { CardsStep::Send };
    }
    if here.pending && !theirs {
        return CardsStep::Send;
    }
    CardsStep::Take(answer.get("layout").and_then(Value::as_str).unwrap_or_default().to_string())
}

/// Whether the cloud would refuse this save every time: cards it can't take,
/// or a business the person no longer belongs to. Anything else (too many
/// saves, a sign-in to renew, a failing cloud, a function it doesn't have
/// yet) passes, so the save waits and goes again.
fn refused_for_good(v: &Value) -> bool {
    matches!(v.get("code").and_then(Value::as_str), Some("invalid" | "forbidden"))
}

impl VzApp {
    /// The cloud business open here, if any.
    fn overview_business(&self) -> Option<String> {
        self.cloud.as_ref()?.linked.clone()
    }

    /// Who a change to the cards here belongs to: the signed-in person on a
    /// cloud business; None on this PC's own books, where nothing goes up.
    pub(crate) fn overview_author(&self) -> Option<String> {
        let c = self.cloud.as_ref().filter(|c| c.linked.is_some())?;
        Some(c.email.clone())
    }

    /// This person's change here hasn't reached the account.
    pub(crate) fn overview_waiting(&self) -> bool {
        let s = self.settings();
        s.overview_pending && self.overview_author().as_deref() == Some(s.overview_owner.as_str())
    }

    /// Asks the account for this person's cards in the open business: when it
    /// opens, whenever the cloud comes back, and after arranging with nothing
    /// to send.
    pub(crate) fn load_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(business) = self.overview_business() else { return };
        let Some(answer) = self.cloud_query("overview:mine", json!({ "businessId": business })) else { return };
        cx.spawn_in(window, async move |this, cx| {
            let Outcome::Accepted(v) = answer.await.unwrap_or(Outcome::NoAnswer) else { return };
            let _ = this.update_in(cx, |app, window, cx| app.take_overview(&business, &v, window, cx));
        })
        .detach();
    }

    fn take_overview(&mut self, business: &str, v: &Value, window: &mut Window, cx: &mut Context<Self>) {
        // Another business opened meanwhile (its own answer comes), or the
        // person is arranging (Done sends theirs or asks again).
        let Some(me) = self.overview_author() else { return };
        if self.overview_business().as_deref() != Some(business) || self.customizing {
            return;
        }
        let s = self.settings();
        let here = Here { owner: &s.overview_owner, pending: s.overview_pending };
        match cards_step(v, here, &me) {
            CardsStep::Send => self.send_overview(false, window, cx),
            CardsStep::Take(text) => {
                if s.overview_pending && s.overview_owner != me {
                    // Arranged offline by someone who signed out before it went up.
                    log::info!("another person's unsent Overview cards were replaced on this PC");
                }
                let layout = overview_web::from_text(&text, &s.overview_layout);
                if layout != s.overview_layout || s.overview_owner != me || s.overview_pending {
                    self.update_settings(
                        |s| {
                            s.overview_layout = layout;
                            s.overview_owner = me;
                            s.overview_pending = false;
                        },
                        window,
                        cx,
                    );
                }
            }
        }
    }

    /// Sends this PC's cards for the open cloud business, as this person's
    /// and waiting until the account takes them. No answer, too many saves or
    /// a failing cloud leave them waiting for the next time; another refusal
    /// stops it (they'd be refused again) and they stay on this PC.
    /// `tell`: say how it went (Done): "Overview saved" once the account has
    /// it, else that it is saved on this PC.
    pub(crate) fn send_overview(&mut self, tell: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(business), Some(me)) = (self.overview_business(), self.overview_author()) else { return };
        if !self.overview_waiting() {
            self.update_settings(
                |s| {
                    s.overview_owner = me.clone();
                    s.overview_pending = true;
                },
                window,
                cx,
            );
        }
        let sent = overview_web::sent_text(&self.settings().overview_layout);
        let Some(answer) = self.cloud_call("overview:save", json!({ "businessId": business, "layout": sent })) else { return };
        cx.spawn_in(window, async move |this, cx| {
            let outcome = answer.await.unwrap_or(Outcome::NoAnswer);
            let _ = this.update_in(cx, |app, window, cx| {
                let done = match &outcome {
                    Outcome::Accepted(_) => {
                        if tell {
                            app.notify_success(t("Overview saved", "Resumen guardado"), window, cx);
                        }
                        true
                    }
                    Outcome::Refused(v) if refused_for_good(v) => {
                        log::warn!("the Overview's cards were refused; they stay on this PC: {}", v.get("code").unwrap_or(&Value::Null));
                        if tell {
                            let words = t(
                                "Your account didn't take this Overview. It stays on this PC.",
                                "Tu cuenta no aceptó este Resumen. Se queda en esta PC.",
                            );
                            app.notify_error(words, window, cx);
                        }
                        true
                    }
                    _ => {
                        log::info!("the Overview's cards wait on this PC");
                        if tell {
                            let words = t(
                                "Saved on this PC. It goes to your account when you're online.",
                                "Guardado en esta PC. Pasará a tu cuenta cuando tengas conexión.",
                            );
                            app.notify_success(words, window, cx);
                        }
                        false
                    }
                };
                // Changed again meanwhile: that change goes up on its own.
                let same = overview_web::sent_text(&app.settings().overview_layout) == sent;
                if done && same && app.overview_business().as_deref() == Some(business.as_str()) && app.overview_waiting() {
                    app.update_settings(|s| s.overview_pending = false, window, cx);
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    const ME: &str = "me@example.com";
    const OWN: Here = Here { owner: "", pending: false };

    fn mine(pending: bool) -> Here<'static> {
        Here { owner: ME, pending }
    }

    fn theirs(pending: bool) -> Here<'static> {
        Here { owner: "other@example.com", pending }
    }

    #[test]
    fn the_account_wins_unless_this_persons_change_waits() {
        let saved = json!({ "layout": "{\"blocks\":[\"recent\"]}", "hero": null, "updatedAt": 1 });
        let take = CardsStep::Take("{\"blocks\":[\"recent\"]}".into());
        assert_eq!(cards_step(&saved, OWN, ME), take);
        assert_eq!(cards_step(&saved, mine(false), ME), take);
        // A row with no cards is the default.
        assert_eq!(cards_step(&json!({ "layout": null, "updatedAt": 1 }), mine(false), ME), CardsStep::Take(String::new()));
        // A change made here that hasn't reached it is newer: it goes up.
        assert_eq!(cards_step(&saved, mine(true), ME), CardsStep::Send);
    }

    #[test]
    fn nothing_there_carries_this_pcs_or_this_persons_cards_over() {
        assert_eq!(cards_step(&Value::Null, OWN, ME), CardsStep::Send);
        assert_eq!(cards_step(&Value::Null, mine(false), ME), CardsStep::Send);
        assert_eq!(cards_step(&Value::Null, mine(true), ME), CardsStep::Send);
    }

    /// A shared PC: another person's cards, sent or not, never go up as this
    /// person's; the account's copy or the default shows instead.
    #[test]
    fn another_persons_cards_never_go_up() {
        for pending in [false, true] {
            assert_eq!(cards_step(&Value::Null, theirs(pending), ME), CardsStep::Take(String::new()));
            let saved = json!({ "layout": "{}", "updatedAt": 1 });
            assert_eq!(cards_step(&saved, theirs(pending), ME), CardsStep::Take("{}".into()));
        }
    }

    #[test]
    fn only_lasting_refusals_stop_the_save() {
        assert!(refused_for_good(&json!({ "code": "invalid", "field": "layout" })));
        assert!(refused_for_good(&json!({ "code": "forbidden" })));
        for passing in [
            json!({ "code": "rate_limited" }),
            json!({ "code": "unauthenticated" }),
            json!({ "code": "server", "message": "Could not find public function" }),
            json!({}),
        ] {
            assert!(!refused_for_good(&passing), "{passing}");
        }
    }
}
