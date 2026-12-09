//! The Sticky Notes card's note (Project 02 P2-7, the owner's pick 8A): one
//! plain-text note per person and business, at most 2,000 characters, kept
//! with the account (`notes:mine`/`notes:save`, the PWA's `convex/notes.ts`)
//! and on this PC. Only its author reads it.
//!
//! This PC keeps each person's note apart, under their email (`note:<email>`
//! in that business's books; `note:` on books kept only on this PC), so on a
//! shared PC one person's note never shows for another or goes up as
//! theirs. Like the cards, a change made here waits ("Saved on this PC")
//! until the account takes it; otherwise the account's copy wins, and the
//! last save to reach it wins between devices (P2-0 pick 1A).

use serde_json::{Value, json};

/// The most the account takes: JavaScript's `length`, so UTF-16 units.
pub const MOST: usize = 2000;

/// From this many on, the card says how many are left.
pub const COUNT_FROM: usize = 1800;

/// Where this PC keeps a person's note (`who`: their email; empty on books
/// kept only on this PC).
pub fn key(who: &str) -> String {
    format!("note:{who}")
}

/// Its length as the account counts it.
pub fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Whether the account would take that much.
pub fn fits(text: &str) -> bool {
    length(text) <= MOST
}

/// The text cut back to what the account takes (a character is never split).
pub fn cut(text: &str) -> String {
    let mut used = 0;
    text.chars()
        .take_while(|c| {
            used += c.len_utf16();
            used <= MOST
        })
        .collect()
}

/// The text as it is kept and sent: Windows' line ends made plain, and no
/// control characters but tabs and line breaks (the account refuses them).
pub fn clean(text: &str) -> String {
    text.replace("\r\n", "\n").chars().filter(|c| matches!(c, '\t' | '\n') || !c.is_control()).collect()
}

/// A person's note on this PC.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    pub text: String,
    /// Changed here and not taken by the account yet.
    pub pending: bool,
}

impl Kept {
    /// What this PC holds (nothing kept, or unreadable: no note).
    pub fn parse(stored: Option<&str>) -> Self {
        let Some(v) = stored.and_then(|s| serde_json::from_str::<Value>(s).ok()) else { return Self::default() };
        Self {
            text: v.get("text").and_then(Value::as_str).unwrap_or_default().to_string(),
            pending: v.get("pending").and_then(Value::as_bool).unwrap_or(false),
        }
    }

    pub fn to_text(&self) -> String {
        json!({ "text": self.text, "pending": self.pending }).to_string()
    }
}

/// What to do with the account's answer.
#[derive(Debug, PartialEq, Eq)]
pub enum NoteStep {
    /// Show the account's note (empty: none there).
    Take(String),
    /// Send this PC's: a change made here hasn't reached the account.
    Send,
}

/// `answer`: `notes:mine`'s (null: no note there, or deleted elsewhere).
pub fn step(answer: &Value, here: &Kept) -> NoteStep {
    if here.pending {
        return NoteStep::Send;
    }
    NoteStep::Take(answer.get("text").and_then(Value::as_str).unwrap_or_default().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn each_person_has_their_own_place() {
        assert_eq!(key("me@example.com"), "note:me@example.com");
        assert_eq!(key(""), "note:");
    }

    /// The account counts UTF-16 units: an emoji is two.
    #[test]
    fn the_limit_is_counted_as_the_account_does() {
        assert!(fits(&"a".repeat(MOST)));
        assert!(!fits(&"a".repeat(MOST + 1)));
        assert_eq!(length("ñ"), 1);
        assert_eq!(length("😀"), 2);
        assert!(!fits(&"😀".repeat(MOST / 2 + 1)));
        // Cut back to fit, never in the middle of a character.
        assert_eq!(cut(&"a".repeat(MOST + 5)), "a".repeat(MOST));
        let emoji = format!("a{}", "😀".repeat(MOST / 2));
        assert_eq!(length(&cut(&emoji)), MOST - 1);
        assert_eq!(cut("short"), "short");
    }

    #[test]
    fn only_tabs_and_line_breaks_stay_of_the_control_characters() {
        assert_eq!(clean("one\r\ntwo\tthree\n"), "one\ntwo\tthree\n");
        assert_eq!(clean("a\u{0}b\u{7}c\u{1b}d\u{7f}e\rf"), "abcdef");
        assert_eq!(clean("Café · 50%"), "Café · 50%");
    }

    #[test]
    fn what_this_pc_holds_reads_back() {
        let k = Kept { text: "Call back on Friday\n\"quotes\"".into(), pending: true };
        assert_eq!(Kept::parse(Some(&k.to_text())), k);
        assert_eq!(Kept::parse(None), Kept::default());
        assert_eq!(Kept::parse(Some("not json")), Kept::default());
    }

    /// The account's copy wins unless a change made here waits (then it
    /// goes up); a note deleted elsewhere goes here too.
    #[test]
    fn the_account_wins_unless_a_change_waits() {
        let there = json!({ "text": "From the web", "updatedAt": 1 });
        let kept = Kept { text: "Typed here".into(), pending: false };
        assert_eq!(step(&there, &kept), NoteStep::Take("From the web".into()));
        assert_eq!(step(&Value::Null, &kept), NoteStep::Take(String::new()));
        let waiting = Kept { pending: true, ..kept };
        assert_eq!(step(&there, &waiting), NoteStep::Send);
        assert_eq!(step(&Value::Null, &waiting), NoteStep::Send);
    }
}
