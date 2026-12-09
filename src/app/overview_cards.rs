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
//! The four figures above the cards go the same way, in the same row
//! (`hero`, pick 3A; `hero_owner`, `hero_pending`), except that a business
//! with no figures there starts from this PC's if they are known to be this
//! person's, else from the account's (`prefs:mine`, which no longer gets
//! them from here). They go up only once the cards are settled, and an
//! answer asked for before a pick never undoes it (`figure_picks`).
//! The library cards the person has seen (`seen`, "New" in Add a card)
//! go in the same row: with the cards on Done, or alone once the cards are
//! settled; both copies count (`card_library::merged`).
//! This isn't the money outbox: nothing here touches the books.

use gpui_kit::*;
use serde_json::{Value, json};

use super::VzApp;
use crate::i18n::t;
use crate::services::{card_library, overview_web};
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

/// The same for the four figures (`local`: this PC's for this business).
/// Unlike the cards, a row with none isn't the default: nothing was chosen
/// for this business yet, so this PC's go up if they are known to be this
/// person's. Figures with no owner (an older build kept whoever's account
/// copy came last) aren't: this person starts from their account's.
pub(crate) fn figures_step(answer: &Value, here: Here, local: &str, me: &str) -> CardsStep {
    let theirs = !here.owner.is_empty() && here.owner != me;
    match answer.get("hero").and_then(Value::as_str) {
        None if here.owner != me || local.is_empty() => CardsStep::Take(String::new()),
        None => CardsStep::Send,
        Some(_) if here.pending && !theirs => CardsStep::Send,
        Some(h) => CardsStep::Take(h.to_string()),
    }
}

/// Whether a save is over: taken, or refused for good.
pub(super) fn settled(outcome: &Outcome) -> bool {
    match outcome {
        Outcome::Accepted(_) => true,
        Outcome::Refused(v) => refused_for_good(v),
        _ => false,
    }
}

/// Whether the cloud would refuse this save every time: cards or figures it
/// can't take, or a business the person no longer belongs to. Anything else (too many
/// saves, a sign-in to renew, a failing cloud, a function it doesn't have
/// yet) passes, so the save waits and goes again.
fn refused_for_good(v: &Value) -> bool {
    matches!(v.get("code").and_then(Value::as_str), Some("invalid" | "forbidden"))
}

impl VzApp {
    /// The cloud business open here, if any.
    pub(super) fn overview_business(&self) -> Option<String> {
        self.cloud.as_ref()?.linked.clone()
    }

    /// Who a change to the cards here belongs to: the signed-in person on a
    /// cloud business; None on this PC's own books, where nothing goes up.
    pub(crate) fn overview_author(&self) -> Option<String> {
        let c = self.cloud.as_ref().filter(|c| c.linked.is_some())?;
        Some(c.email.clone())
    }

    /// This person's change to the cards here hasn't reached the account.
    pub(crate) fn cards_waiting(&self) -> bool {
        let s = self.settings();
        s.overview_pending && self.overview_author().as_deref() == Some(s.overview_owner.as_str())
    }

    /// This person's change to the figures here hasn't reached the account.
    pub(crate) fn figures_waiting(&self) -> bool {
        let s = self.settings();
        s.hero_pending && self.overview_author().as_deref() == Some(s.hero_owner.as_str())
    }

    /// Something of this person's Overview waits on this PC.
    pub(crate) fn overview_waiting(&self) -> bool {
        self.cards_waiting() || self.figures_waiting()
    }

    /// Asks the account for this person's cards in the open business: when it
    /// opens, whenever the cloud comes back, and after arranging with nothing
    /// to send.
    pub(crate) fn load_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The Sticky Notes card's note comes the same times (`app::sticky_note`).
        self.load_note(window, cx);
        let Some(business) = self.overview_business() else { return };
        let Some(answer) = self.cloud_query("overview:mine", json!({ "businessId": business })) else { return };
        let picks = self.figure_picks;
        cx.spawn_in(window, async move |this, cx| {
            let Outcome::Accepted(v) = answer.await.unwrap_or(Outcome::NoAnswer) else { return };
            let _ = this.update_in(cx, |app, window, cx| app.take_overview(&business, &v, picks, window, cx));
        })
        .detach();
    }

    /// `picks`: `figure_picks` when the answer was asked for.
    pub(super) fn take_overview(&mut self, business: &str, v: &Value, picks: u64, window: &mut Window, cx: &mut Context<Self>) {
        // Another business opened meanwhile: its own answer comes.
        let Some(me) = self.overview_author() else { return };
        if self.overview_business().as_deref() != Some(business) {
            return;
        }
        // The account's seen names first, so cards sent now carry them.
        let seen_news = self.take_seen(v, &me, window, cx);
        // Arranging: Done sends the cards or asks again.
        if !self.customizing {
            self.take_cards(v, &me, window, cx);
        }
        // The figures go only once this person's cards here are settled with
        // the account: a row made by the figures alone reads as the default
        // cards (cards the account refused for good stay settled: it won't
        // take them anyway). A pick made since this was asked for is newer.
        if self.settings().overview_owner == me {
            self.take_figures(v, &me, picks == self.figure_picks, window, cx);
        }
        if seen_news {
            self.send_seen(window, cx);
        }
    }

    /// The library cards this person has seen here (another person's
    /// count for nothing).
    pub(crate) fn seen_here(&self) -> Vec<String> {
        let s = self.settings();
        let me = self.overview_author().unwrap_or_default();
        if s.seen_owner == me { card_library::parse(&s.overview_seen) } else { Vec::new() }
    }

    /// Opening the library (only while arranging): every new card is seen,
    /// kept here; it goes up with the cards on Done, else at the next answer
    /// (`take_seen`).
    pub(crate) fn mark_library_seen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let here = self.seen_here();
        let all = card_library::all_seen(&here);
        if all != here || self.settings().seen_owner != self.overview_author().unwrap_or_default() {
            self.keep_seen(&all, window, cx);
        }
    }

    fn keep_seen(&mut self, seen: &[String], window: &mut Window, cx: &mut Context<Self>) {
        let (text, owner) = (card_library::join(seen), self.overview_author().unwrap_or_default());
        self.update_settings(
            |s| {
                s.overview_seen = text;
                s.seen_owner = owner;
            },
            window,
            cx,
        );
    }

    /// The account's seen names and this PC's together, kept here; true
    /// when the account lacks some (`send_seen` sends them once the cards
    /// are settled).
    fn take_seen(&mut self, v: &Value, me: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let account: Vec<String> = v
            .get("seen")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default();
        let here = self.seen_here();
        let both = card_library::merged(&account, &here);
        if both != here || self.settings().seen_owner != me {
            self.keep_seen(&both, window, cx);
        }
        both != account
    }

    /// The seen names to send: this person's on a cloud business, those the
    /// account takes, at most its cap.
    pub(crate) fn seen_to_send(&self) -> Option<Vec<String>> {
        self.overview_author()?;
        let seen: Vec<String> = self.seen_here().into_iter().filter(|k| card_library::sendable(k)).take(card_library::MOST).collect();
        (!seen.is_empty()).then_some(seen)
    }

    /// Sends the seen names alone; only once this person's cards are
    /// settled with the account (else they go with the cards).
    fn send_seen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(business), Some(me), Some(seen)) = (self.overview_business(), self.overview_author(), self.seen_to_send()) else {
            return;
        };
        let s = self.settings();
        if !card_library::may_go_alone(&s.overview_owner, s.overview_pending, &me) {
            return;
        }
        let Some(answer) = self.cloud_call("overview:save", json!({ "businessId": business, "seen": seen })) else { return };
        cx.spawn_in(window, async move |_, _| {
            if let Outcome::Refused(v) = answer.await.unwrap_or(Outcome::NoAnswer) {
                log::warn!("the library's seen cards weren't taken: {}", v.get("code").unwrap_or(&Value::Null));
            }
        })
        .detach();
    }

    fn take_cards(&mut self, v: &Value, me: &str, window: &mut Window, cx: &mut Context<Self>) {
        let me = me.to_string();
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
                            s.overview_owner = me.clone();
                            s.overview_pending = false;
                        },
                        window,
                        cx,
                    );
                }
            }
        }
    }

    /// `fresh`: no figures were picked here since the answer was asked for.
    fn take_figures(&mut self, v: &Value, me: &str, fresh: bool, window: &mut Window, cx: &mut Context<Self>) {
        let s = self.settings();
        let here = Here { owner: &s.hero_owner, pending: s.hero_pending };
        match figures_step(v, here, &s.hero_figures, me) {
            CardsStep::Send => self.send_figures(window, cx),
            // Older than the pick: the pick stays (and goes up, if it waits).
            CardsStep::Take(_) if !fresh => {
                if self.figures_waiting() {
                    self.send_figures(window, cx);
                }
            }
            CardsStep::Take(text) => {
                if text != s.hero_figures || s.hero_owner != me || s.hero_pending {
                    self.update_settings(
                        |s| {
                            s.hero_figures = text;
                            s.hero_owner = me.to_string();
                            s.hero_pending = false;
                        },
                        window,
                        cx,
                    );
                }
                // Nothing chosen for this business: this person starts from
                // their account's, if it has some (`take_prefs`).
                if self.settings().hero_figures.is_empty() {
                    self.load_prefs(window, cx);
                }
            }
        }
    }

    /// Sends this PC's four figures for the open cloud business, as this
    /// person's, the same way as the cards (no message: they save at once).
    /// Until this person's cards here are settled with the account they only
    /// wait: the next answer sends them.
    pub(crate) fn send_figures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(business), Some(me)) = (self.overview_business(), self.overview_author()) else { return };
        if !self.figures_waiting() {
            self.update_settings(
                |s| {
                    s.hero_owner = me.clone();
                    s.hero_pending = true;
                },
                window,
                cx,
            );
        }
        if self.settings().overview_owner != me {
            return;
        }
        let sent = self.settings().hero_figures.clone();
        let Some(answer) = self.cloud_call("overview:save", json!({ "businessId": business, "hero": sent })) else { return };
        cx.spawn_in(window, async move |this, cx| {
            let outcome = answer.await.unwrap_or(Outcome::NoAnswer);
            let _ = this.update_in(cx, |app, window, cx| {
                if let Outcome::Refused(v) = &outcome {
                    log::warn!("the Overview's figures weren't taken: {}", v.get("code").unwrap_or(&Value::Null));
                }
                // Changed again meanwhile: that change goes up on its own.
                let same = app.settings().hero_figures == sent;
                if settled(&outcome) && same && app.overview_business().as_deref() == Some(business.as_str()) && app.figures_waiting() {
                    app.update_settings(|s| s.hero_pending = false, window, cx);
                }
            });
        })
        .detach();
    }

    /// Sends this PC's cards for the open cloud business, as this person's
    /// and waiting until the account takes them. No answer, too many saves or
    /// a failing cloud leave them waiting for the next time; another refusal
    /// stops it (they'd be refused again) and they stay on this PC.
    /// `tell`: say how it went (Done): "Overview saved" once the account has
    /// it, else that it is saved on this PC.
    pub(crate) fn send_overview(&mut self, tell: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(business), Some(me)) = (self.overview_business(), self.overview_author()) else { return };
        if !self.cards_waiting() {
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
        let mut args = json!({ "businessId": business, "layout": sent });
        if let Some(seen) = self.seen_to_send() {
            args["seen"] = json!(seen);
        }
        let Some(answer) = self.cloud_call("overview:save", args) else { return };
        cx.spawn_in(window, async move |this, cx| {
            let outcome = answer.await.unwrap_or(Outcome::NoAnswer);
            let _ = this.update_in(cx, |app, window, cx| {
                match &outcome {
                    Outcome::Accepted(_) => {
                        if tell {
                            app.notify_success(t("Overview saved", "Resumen guardado"), window, cx);
                        }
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
                    }
                }
                // Changed again meanwhile: that change goes up on its own.
                let same = overview_web::sent_text(&app.settings().overview_layout) == sent;
                if settled(&outcome) && same && app.overview_business().as_deref() == Some(business.as_str()) && app.cards_waiting() {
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

    /// The figures: the account's for this business win unless this
    /// person's change waits; with none there, this PC's go up if they are
    /// this person's.
    #[test]
    fn the_figures_follow_the_business_row() {
        let row = json!({ "layout": null, "hero": "[1]", "updatedAt": 1 });
        assert_eq!(figures_step(&row, mine(false), "[2]", ME), CardsStep::Take("[1]".into()));
        assert_eq!(figures_step(&row, OWN, "[2]", ME), CardsStep::Take("[1]".into()));
        assert_eq!(figures_step(&row, mine(true), "[2]", ME), CardsStep::Send);
        assert_eq!(figures_step(&row, theirs(true), "[2]", ME), CardsStep::Take("[1]".into()));
        // Nothing chosen for this business yet: a row without figures, or no
        // row. Only figures known to be this person's go up; figures with no
        // owner (an older build's) make way for the account's.
        for none in [Value::Null, json!({ "layout": "{}", "hero": null, "updatedAt": 1 })] {
            assert_eq!(figures_step(&none, mine(false), "[2]", ME), CardsStep::Send);
            assert_eq!(figures_step(&none, mine(true), "[2]", ME), CardsStep::Send);
            assert_eq!(figures_step(&none, OWN, "[2]", ME), CardsStep::Take(String::new()));
            assert_eq!(figures_step(&none, OWN, "", ME), CardsStep::Take(String::new()));
            assert_eq!(figures_step(&none, theirs(false), "[2]", ME), CardsStep::Take(String::new()));
        }
    }

    #[test]
    fn a_save_is_over_when_taken_or_refused_for_good() {
        assert!(settled(&Outcome::Accepted(Value::Null)));
        assert!(settled(&Outcome::Refused(json!({ "code": "forbidden" }))));
        assert!(!settled(&Outcome::Refused(json!({ "code": "rate_limited" }))));
        assert!(!settled(&Outcome::NoAnswer));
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
