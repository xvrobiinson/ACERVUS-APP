//! Which recovery key a business's Google Drive backups use now, kept by
//! the cloud (B3 Q9 5b, the PWA's `convex/driveKeys.ts`; the owner's
//! decision of 2026-12-03). The cloud keeps only the key's id (12 hex
//! characters, `BackupKey::id`) and a generation, never the code or the
//! key, and answers the business's Owner only.
//!
//! Before every upload the app asks; a copy goes up only when the cloud
//! names this PC's key. With no key named yet, this PC's is registered as
//! the first (the owner's choice A, 2026-12-03). Anything else pauses the
//! uploads: never a guess, and never a Drive file's word for it.

use serde_json::{Value, json};

use crate::sync::outbox::Outcome;

/// The query: `{ businessId }` → `{ keyId, generation } | null`.
pub const ACTIVE: &str = "driveKeys:active";
/// The mutation: `{ businessId, keyId, expectedGeneration }` →
/// `{ generation }`; refused as `stale` if the generation moved.
pub const SET_ACTIVE: &str = "driveKeys:setActive";

/// The cloud's answer to `ACTIVE`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Active {
    /// No key registered for the business yet.
    NoneYet,
    Key {
        key_id: String,
        generation: u64,
    },
}

/// What a backup does after asking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The cloud names this PC's key.
    Upload,
    /// No key yet: register this PC's as the first, then upload.
    Register,
    /// Registered: ask again, and upload only if the cloud now names this
    /// PC's key (never on the registration's word alone).
    Confirm,
    /// Another key is in use now: this PC's uploads pause.
    OtherKey,
    /// No connection: tried again later.
    Offline,
    /// Refused, or an answer that doesn't read: paused, tried again later.
    Unchecked,
}

/// True for a key id as `BackupKey::id` makes them.
pub fn is_key_id(id: &str) -> bool {
    id.len() == 12 && id.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

/// Reads `ACTIVE`'s answer; `None` if it isn't one.
pub fn read_active(v: &Value) -> Option<Active> {
    if v.is_null() {
        return Some(Active::NoneYet);
    }
    let key_id = v.get("keyId")?.as_str()?;
    let generation = v.get("generation")?.as_u64()?;
    (is_key_id(key_id) && generation >= 1).then(|| Active::Key { key_id: key_id.to_string(), generation })
}

/// What `ACTIVE`'s outcome means for an upload with the key `mine`.
pub fn verdict(outcome: &Outcome, mine: &str) -> Verdict {
    match outcome {
        Outcome::Accepted(v) => match read_active(v) {
            Some(Active::NoneYet) => Verdict::Register,
            Some(Active::Key { key_id, .. }) if key_id == mine => Verdict::Upload,
            Some(Active::Key { .. }) => Verdict::OtherKey,
            None => Verdict::Unchecked,
        },
        Outcome::NoAnswer | Outcome::NotSent => Verdict::Offline,
        Outcome::Refused(_) => Verdict::Unchecked,
    }
}

/// Which answer is awaited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// `ACTIVE`, before the upload.
    Check,
    /// `SET_ACTIVE`, registering this PC's key as the first.
    Register,
    /// `ACTIVE` again, after registering.
    Confirm,
}

/// What the outcome awaited at `step` means for an upload with the key
/// `mine`. Registering happens once: after it, "no key yet" doesn't read.
pub fn after(step: Step, outcome: &Outcome, mine: &str) -> Verdict {
    match step {
        Step::Check => verdict(outcome, mine),
        Step::Register if registered(outcome) => Verdict::Confirm,
        // `stale` (another PC registered first), refused or no answer:
        // nothing goes; the next try asks again.
        Step::Register if matches!(outcome, Outcome::NoAnswer | Outcome::NotSent) => Verdict::Offline,
        Step::Register => Verdict::Unchecked,
        Step::Confirm => match verdict(outcome, mine) {
            Verdict::Register => Verdict::Unchecked,
            v => v,
        },
    }
}

/// The arguments registering `key_id` as `business`'s first key.
pub fn first_key(business: &str, key_id: &str) -> Value {
    json!({ "businessId": business, "keyId": key_id, "expectedGeneration": 0 })
}

/// Whether `SET_ACTIVE`'s outcome registered the key: a generation came
/// back. Anything else (`stale`: another PC registered first; refused;
/// no answer) uploads nothing; the next try asks again.
pub fn registered(outcome: &Outcome) -> bool {
    matches!(outcome, Outcome::Accepted(v) if v.get("generation").and_then(Value::as_u64).is_some_and(|g| g >= 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINE: &str = "0a1b2c3d4e5f";

    #[test]
    fn only_the_cloud_naming_this_pcs_key_lets_a_copy_go() {
        let said = |v: Value| verdict(&Outcome::Accepted(v), MINE);
        assert_eq!(said(json!({ "keyId": MINE, "generation": 3 })), Verdict::Upload);
        assert_eq!(said(Value::Null), Verdict::Register);
        assert_eq!(said(json!({ "keyId": "ffffffffffff", "generation": 3 })), Verdict::OtherKey);
        // Answers that don't read never let a copy go.
        for odd in [
            json!({}),
            json!({ "keyId": MINE }),
            json!({ "keyId": MINE, "generation": 0 }),
            json!({ "keyId": MINE, "generation": -1 }),
            json!({ "keyId": MINE, "generation": "3" }),
            json!({ "keyId": MINE.to_uppercase(), "generation": 3 }),
            json!({ "keyId": format!("{MINE}0"), "generation": 3 }),
            json!({ "keyId": "", "generation": 3 }),
            json!([MINE]),
            json!(MINE),
        ] {
            assert_eq!(said(odd.clone()), Verdict::Unchecked, "{odd}");
        }
        assert_eq!(verdict(&Outcome::Refused(json!({ "code": "forbidden" })), MINE), Verdict::Unchecked);
        assert_eq!(verdict(&Outcome::NoAnswer, MINE), Verdict::Offline);
        assert_eq!(verdict(&Outcome::NotSent, MINE), Verdict::Offline);
    }

    /// Registering is confirmed by asking again; only the cloud naming this
    /// PC's key then lets a copy go, and it is never registered twice.
    #[test]
    fn a_registration_is_confirmed_before_any_copy_goes() {
        let ok = |v: Value| Outcome::Accepted(v);
        assert_eq!(after(Step::Check, &ok(Value::Null), MINE), Verdict::Register);
        assert_eq!(after(Step::Check, &ok(json!({ "keyId": MINE, "generation": 1 })), MINE), Verdict::Upload);
        assert_eq!(after(Step::Register, &ok(json!({ "generation": 1 })), MINE), Verdict::Confirm);
        assert_eq!(after(Step::Register, &Outcome::Refused(json!({ "code": "stale" })), MINE), Verdict::Unchecked);
        assert_eq!(after(Step::Register, &Outcome::Refused(json!({ "code": "forbidden" })), MINE), Verdict::Unchecked);
        assert_eq!(after(Step::Register, &ok(json!({})), MINE), Verdict::Unchecked);
        assert_eq!(after(Step::Register, &Outcome::NoAnswer, MINE), Verdict::Offline);
        assert_eq!(after(Step::Register, &Outcome::NotSent, MINE), Verdict::Offline);
        assert_eq!(after(Step::Confirm, &ok(json!({ "keyId": MINE, "generation": 1 })), MINE), Verdict::Upload);
        assert_eq!(after(Step::Confirm, &ok(json!({ "keyId": "ffffffffffff", "generation": 1 })), MINE), Verdict::OtherKey);
        assert_eq!(after(Step::Confirm, &ok(Value::Null), MINE), Verdict::Unchecked);
        assert_eq!(after(Step::Confirm, &Outcome::NotSent, MINE), Verdict::Offline);
    }

    #[test]
    fn the_first_key_is_registered_at_generation_zero_and_only_a_generation_counts() {
        assert_eq!(first_key("b1", MINE), json!({ "businessId": "b1", "keyId": MINE, "expectedGeneration": 0 }));
        assert!(registered(&Outcome::Accepted(json!({ "generation": 1 }))));
        for no in [
            Outcome::Accepted(json!({ "generation": 0 })),
            Outcome::Accepted(json!({})),
            Outcome::Accepted(Value::Null),
            Outcome::Refused(json!({ "code": "stale" })),
            Outcome::NoAnswer,
            Outcome::NotSent,
        ] {
            assert!(!registered(&no));
        }
    }
}
