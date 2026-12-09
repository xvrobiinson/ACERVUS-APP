//! The Sticky Notes card's typing box and its note (Project 02 P2-7, the
//! owner's pick 8A; the rules are `services::sticky_note`). The note is kept
//! on this PC 1 second after typing stops, when the box loses focus, before
//! the page or the business changes and when the window closes; on a cloud
//! business it then goes to the account (`notes:save`) and waits as "Saved
//! on this PC" until the account takes it. The account's copy is read while
//! the card is on the Overview (`notes:mine`: when the business opens, the
//! cloud comes back, Done or the Overview opens) and never replaces what is
//! being typed. Books kept only on this PC keep it here and send nothing.
//! This isn't the money outbox: nothing here touches the books.

use std::time::Duration;

use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::*;
use serde_json::{Value, json};

use super::VzApp;
use super::overview_cards::settled;
use crate::i18n::t;
use crate::services::overview_layout::Block;
use crate::services::sticky_note::{self as note, Kept, NoteStep};
use crate::sync::outbox::Outcome;

/// How long typing pauses before the note is kept (pick 8A).
const PAUSE: Duration = Duration::from_secs(1);

/// What the card says under the note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoteHint {
    /// Kept on this PC: books kept only here, or waiting for the account.
    Here,
    /// The account has it.
    Saved,
}

/// The box the note is typed in, for one person in one business.
pub(crate) struct NoteBox {
    /// Whose note ("" on books kept only on this PC) and in which cloud business.
    who: String,
    business: Option<String>,
    pub(crate) input: Entity<TextareaState>,
    /// The note as this PC keeps it.
    kept: Kept,
    /// Typed since it was last kept.
    pub(super) typed: bool,
    /// Counts the changes, so the pause after an older one does nothing.
    changes: u64,
    pub(crate) hint: Option<NoteHint>,
    _sub: Subscription,
}

impl VzApp {
    /// Whose note shows here: the signed-in person on a cloud business, ""
    /// on books kept only on this PC.
    fn note_who(&self) -> String {
        self.overview_author().unwrap_or_default()
    }

    /// The note this PC keeps for the person here.
    pub(crate) fn kept_note(&self) -> Kept {
        match self.store.pref(&note::key(&self.note_who())) {
            Ok(stored) => Kept::parse(stored.as_deref()),
            Err(e) => {
                log::warn!("the note kept on this PC couldn't be read: {e:#}");
                Kept::default()
            }
        }
    }

    fn store_note(&mut self, who: &str, k: &Kept) -> anyhow::Result<()> {
        let value = (!k.text.is_empty() || k.pending).then(|| k.to_text());
        self.store.set_pref(&note::key(who), value.as_deref())
    }

    /// The Sticky Notes card is on this person's Overview.
    fn note_shown(&self) -> bool {
        self.overview_blocks().contains(&Block::Notes) && self.settings().overview_layout.shows(Block::Notes)
    }

    /// The box for the person and business open here, made the first time
    /// the card draws.
    pub(crate) fn note_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<TextareaState> {
        let (who, business) = (self.note_who(), self.overview_business());
        if let Some(b) = &self.note
            && b.who == who
            && b.business == business
        {
            return b.input.clone();
        }
        // Another person or business without the books changing (the cloud
        // linking these books): what was typed is kept as the box's own.
        self.keep_typed_note(false, window, cx);
        let kept = self.kept_note();
        let words = t("Write a note for yourself. Only you can see it.", "Escribe una nota para ti. Solo tú puedes verla.");
        let input = cx.new(|cx| TextareaState::new(window, cx).rows(6).placeholder(words).default_value(kept.text.clone()));
        let sub = cx.subscribe_in(&input, window, |app: &mut Self, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => app.note_changed(window, cx),
            InputEvent::Blur => app.keep_typed_note(true, window, cx),
            _ => {}
        });
        let hint = kept.pending.then_some(NoteHint::Here);
        self.note = Some(NoteBox { who, business, input: input.clone(), kept, typed: false, changes: 0, hint, _sub: sub });
        input
    }

    /// Typing: the note is kept once it pauses.
    fn note_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = &mut self.note else { return };
        let mut typed = b.input.read(cx).value().to_string();
        // Past what the account takes (a long paste): cut back.
        if !note::fits(&typed) {
            typed = note::cut(&typed);
            let input = b.input.clone();
            input.update(cx, |s, cx| s.set_value(typed.clone(), window, cx));
        }
        let Some(b) = &mut self.note else { return };
        let text = note::clean(&typed);
        b.changes += 1;
        // Typed back to what is kept (or the account's copy just put in): nothing to keep.
        b.typed = text != b.kept.text;
        if !b.typed {
            return;
        }
        b.hint = None;
        let at = b.changes;
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = this.update_in(cx, |app, window, cx| {
                if app.note.as_ref().is_some_and(|b| b.changes == at) {
                    app.keep_typed_note(true, window, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Keeps what was typed on this PC and, on a cloud business, sends it
    /// (`send`: not while the window closes).
    pub(crate) fn keep_typed_note(&mut self, send: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = &self.note else { return };
        if !b.typed {
            return;
        }
        let k = Kept { text: note::clean(&b.input.read(cx).value()), pending: b.business.is_some() };
        let who = b.who.clone();
        if let Err(e) = self.store_note(&who, &k) {
            log::warn!("the note wasn't kept on this PC: {e:#}");
            self.notify_error(t("This note couldn't be saved on this PC.", "Esta nota no se pudo guardar en esta PC."), window, cx);
            return;
        }
        self.note_keeps += 1;
        if let Some(b) = &mut self.note {
            b.typed = false;
            b.kept = k.clone();
            b.hint = Some(NoteHint::Here);
        }
        if k.pending && send {
            self.send_note(window, cx);
        }
        cx.notify();
    }

    /// Sends this person's waiting note for the open cloud business. No
    /// answer, too many saves or a failing cloud leave it waiting for the
    /// next time; a lasting refusal stops it and it stays on this PC.
    fn send_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(business), who, k) = (self.overview_business(), self.note_who(), self.kept_note()) else { return };
        if !k.pending {
            return;
        }
        let Some(answer) = self.cloud_call("notes:save", json!({ "businessId": business, "text": k.text })) else { return };
        cx.spawn_in(window, async move |this, cx| {
            let outcome = answer.await.unwrap_or(Outcome::NoAnswer);
            let _ = this.update(cx, |app, cx| app.note_sent(&business, &who, &k.text, &outcome, cx));
        })
        .detach();
    }

    /// The account's answer to a save of `text`.
    pub(crate) fn note_sent(&mut self, business: &str, who: &str, text: &str, outcome: &Outcome, cx: &mut Context<Self>) {
        if let Outcome::Refused(v) = outcome {
            log::warn!("the note wasn't taken: {}", v.get("code").unwrap_or(&Value::Null));
        }
        if !settled(outcome) {
            log::info!("the note waits on this PC");
            return;
        }
        // Another business or person since, or changed again: that goes up on its own.
        let current = self.kept_note();
        if self.overview_business().as_deref() != Some(business) || self.note_who() != who || current.text != text || !current.pending {
            return;
        }
        let k = Kept { text: text.to_string(), pending: false };
        if let Err(e) = self.store_note(who, &k) {
            log::warn!("the note's sent state wasn't kept: {e:#}");
            return;
        }
        let taken = matches!(outcome, Outcome::Accepted(_));
        if let Some(b) = self.note.as_mut().filter(|b| b.who == who && b.business.as_deref() == Some(business)) {
            b.kept = k;
            // Something newer typed meanwhile isn't saved yet: say nothing.
            if !b.typed {
                b.hint = Some(if taken { NoteHint::Saved } else { NoteHint::Here });
            }
        }
        cx.notify();
    }

    /// Asks the account for this person's note while the card is on their
    /// Overview; a note waiting here goes up instead.
    pub(crate) fn load_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(business) = self.overview_business() else { return };
        if self.kept_note().pending {
            self.send_note(window, cx);
            return;
        }
        if !self.note_shown() {
            return;
        }
        let Some(answer) = self.cloud_query("notes:mine", json!({ "businessId": business })) else { return };
        let (who, keeps) = (self.note_who(), self.note_keeps);
        cx.spawn_in(window, async move |this, cx| {
            let Outcome::Accepted(v) = answer.await.unwrap_or(Outcome::NoAnswer) else { return };
            let _ = this.update_in(cx, |app, window, cx| app.take_note(&business, &who, &v, keeps, window, cx));
        })
        .detach();
    }

    /// The account's note (`notes:mine`'s answer); `keeps`: `note_keeps`
    /// when it was asked for (a note kept since is newer).
    pub(crate) fn take_note(&mut self, business: &str, who: &str, v: &Value, keeps: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.overview_business().as_deref() != Some(business) || self.note_who() != who || keeps != self.note_keeps {
            return;
        }
        let kept = self.kept_note();
        let text = match note::step(v, &kept) {
            NoteStep::Send => return self.send_note(window, cx),
            NoteStep::Take(text) => text,
        };
        // Being typed in: what is typed wins and goes up after its pause.
        let busy = self.note.as_ref().is_some_and(|b| b.typed || b.input.read(cx).focus_handle(cx).is_focused(window));
        if busy || text == kept.text {
            return;
        }
        let k = Kept { text: text.clone(), pending: false };
        if let Err(e) = self.store_note(who, &k) {
            log::warn!("the account's note wasn't kept on this PC: {e:#}");
            return;
        }
        if let Some(b) = self.note.as_mut().filter(|b| b.who == who && b.business.as_deref() == Some(business)) {
            b.kept = k;
            b.hint = None;
            let input = b.input.clone();
            input.update(cx, |s, cx| s.set_value(text, window, cx));
        }
        cx.notify();
    }

    /// Leaving the Overview, a note being typed is kept now; opening it, the
    /// account's note is asked for (`navigate` and Back).
    pub(crate) fn note_route_change(&mut self, from: super::Route, to: super::Route, window: &mut Window, cx: &mut Context<Self>) {
        if from == to {
            return;
        }
        if from == super::Route::Overview {
            self.keep_typed_note(true, window, cx);
        } else if to == super::Route::Overview {
            self.load_note(window, cx);
        }
    }

    /// The line under the note: how many characters are left near the
    /// limit, else whether it is kept here or in the account.
    pub(crate) fn note_foot(&self, cx: &App) -> Option<String> {
        let b = self.note.as_ref()?;
        let used = note::length(&b.input.read(cx).value());
        if used >= note::COUNT_FROM {
            let left = note::MOST.saturating_sub(used);
            return Some(crate::tr!("{left} characters left", "Quedan {left} caracteres"));
        }
        b.hint.map(|h| match h {
            NoteHint::Here => t("Saved on this PC", "Guardado en esta PC").to_string(),
            NoteHint::Saved => t("Saved", "Guardado").to_string(),
        })
    }

    /// Debug start `notes`: the Sticky Notes card first on the Overview with
    /// a made-up note, kept as if typed.
    pub(crate) fn show_note_demo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.update_settings(
            |s| {
                let l = &mut s.overview_layout;
                l.add_card(Block::Notes);
                l.blocks.retain(|b| *b != Block::Notes);
                l.blocks.insert(0, Block::Notes);
            },
            window,
            cx,
        );
        let input = self.note_input(window, cx);
        let words = "Ask about the new rate before Friday.\nBring the signed copies to the office.";
        input.update(cx, |s, cx| s.set_value(words, window, cx));
        if let Some(b) = &mut self.note {
            b.typed = true;
        }
        self.keep_typed_note(false, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use ::gpui;
    use gpui_kit::TestAppContext;

    use super::*;
    use crate::services::Store;

    /// Books kept only on this PC: the note is kept here once typing pauses,
    /// says so and sends nothing; a long paste is cut to what the account
    /// would take.
    #[gpui::test]
    fn a_note_on_this_pcs_books_is_kept_here(cx: &mut TestAppContext) {
        let (app, cx) = crate::ui::forms::test_app(cx, Store::in_memory());
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                let input = a.note_input(window, cx);
                input.update(cx, |s, cx| s.insert("Call the bank", window, cx));
            })
        });
        cx.run_until_parked();
        app.update(cx, |a, _| assert_eq!(a.kept_note(), Kept::default(), "nothing kept while typing goes on"));
        cx.executor().advance_clock(PAUSE);
        cx.run_until_parked();
        app.update(cx, |a, cx| {
            assert_eq!(a.kept_note(), Kept { text: "Call the bank".into(), pending: false });
            assert!(a.store.pref("note:").unwrap().is_some());
            assert_eq!(a.note_foot(cx).as_deref(), Some("Saved on this PC"));
        });
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                let input = a.note_input(window, cx);
                input.update(cx, |s, cx| s.insert("a".repeat(note::MOST), window, cx));
            })
        });
        cx.run_until_parked();
        app.update(cx, |a, cx| {
            let typed = a.note.as_ref().unwrap().input.read(cx).value().to_string();
            assert_eq!(note::length(&typed), note::MOST);
            assert_eq!(a.note_foot(cx).as_deref(), Some("0 characters left"));
        });
        // Leaving the Overview keeps it at once.
        cx.update(|window, cx| app.update(cx, |a, cx| a.navigate(crate::app::Route::Clients, window, cx)));
        app.update(cx, |a, _| assert_eq!(note::length(&a.kept_note().text), note::MOST));
        // So does the box losing focus (as gpui-component's own tests do, the
        // event is sent here: a test window gives no focus to a box).
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                a.navigate(crate::app::Route::Overview, window, cx);
                let input = a.note_input(window, cx);
                input.update(cx, |s, cx| {
                    s.set_value("", window, cx);
                    s.insert("Short note", window, cx);
                });
            })
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            app.update(cx, |a, cx| {
                let input = a.note.as_ref().unwrap().input.clone();
                input.update(cx, |_, cx| cx.emit(InputEvent::Blur));
            })
        });
        cx.run_until_parked();
        app.update(cx, |a, _| assert_eq!(a.kept_note().text, "Short note"));
    }
}
