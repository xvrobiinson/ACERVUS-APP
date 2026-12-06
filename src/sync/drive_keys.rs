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
//!
//! A new key (5b-4, "rotation") is set only over the key the cloud names
//! now, at the generation it says (compare-and-set): two PCs making a new
//! key at once can't both win. The new key waits on this PC until the
//! cloud names it; an unanswered try is settled at the next backup check.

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
    set_key(business, key_id, 0)
}

/// The arguments setting `key_id` as `business`'s key, over the key at
/// generation `expected` (0: none yet).
pub fn set_key(business: &str, key_id: &str, expected: u64) -> Value {
    json!({ "businessId": business, "keyId": key_id, "expectedGeneration": expected })
}

/// Which answer a new key (5b-4) waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// `ACTIVE`: the key in use now, and its generation.
    Ask,
    /// `SET_ACTIVE`: the new key over that generation.
    Set,
    /// `ACTIVE` again: the cloud must name the new key.
    Confirm,
}

/// What a new key's try does after an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rotation {
    /// The cloud names this PC's key at this generation: set the new one
    /// over it.
    Set(u64),
    /// Set: ask again.
    Confirm,
    /// The cloud names the new key: it is the one in use now.
    Done,
    /// Another key, or none: nothing changes (another PC got there first,
    /// or this PC's key isn't the business's).
    Changed,
    /// Refused, or (asking first) an answer that doesn't read: nothing was
    /// set, nothing changes.
    Refused,
    /// No connection while asking first: nothing was set.
    NoCloud,
    /// The new key may have been set, but the cloud's word didn't come:
    /// it waits on this PC, and the next backup check settles it.
    Unsure,
}

/// What the answer awaited at `turn` means for a new key `next` over this
/// PC's key `mine`.
pub fn rotation(turn: Turn, outcome: &Outcome, mine: &str, next: &str) -> Rotation {
    let named = match outcome {
        Outcome::Accepted(v) => read_active(v),
        _ => None,
    };
    let offline = matches!(outcome, Outcome::NoAnswer | Outcome::NotSent);
    match turn {
        Turn::Ask => match named {
            // An earlier try went through after all.
            Some(Active::Key { key_id, .. }) if key_id == next => Rotation::Done,
            Some(Active::Key { key_id, generation }) if key_id == mine => Rotation::Set(generation),
            Some(_) => Rotation::Changed,
            None if offline => Rotation::NoCloud,
            None => Rotation::Refused,
        },
        Turn::Set if registered(outcome) => Rotation::Confirm,
        // Refused (`stale`: the generation moved): nothing was set.
        Turn::Set if matches!(outcome, Outcome::Refused(_)) => Rotation::Refused,
        // No answer, or one that doesn't read: it may have been set.
        Turn::Set => Rotation::Unsure,
        Turn::Confirm => match named {
            Some(Active::Key { key_id, .. }) if key_id == next => Rotation::Done,
            Some(_) => Rotation::Changed,
            None => Rotation::Unsure,
        },
    }
}

/// What the cloud's answer before a backup means for a new key `next`
/// waiting on this PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pending {
    /// The cloud names it: it is the one in use now.
    InUse,
    /// The cloud names another key, or none: it was never set, or was
    /// replaced since; it is dropped.
    Drop,
    /// No word: it waits.
    Wait,
}

pub fn pending(outcome: &Outcome, next: &str) -> Pending {
    match outcome {
        Outcome::Accepted(v) => match read_active(v) {
            Some(Active::Key { key_id, .. }) if key_id == next => Pending::InUse,
            Some(_) => Pending::Drop,
            None => Pending::Wait,
        },
        _ => Pending::Wait,
    }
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

    const NEXT: &str = "abcdefabcdef";

    /// A new key is set only over this PC's key at the generation the
    /// cloud gives, counts only once the cloud names it, and an unanswered
    /// set waits instead of being dropped.
    #[test]
    fn a_new_key_is_set_over_this_pcs_and_counts_once_named() {
        let ok = |v: Value| Outcome::Accepted(v);
        let names = |k: &str, g: u64| ok(json!({ "keyId": k, "generation": g }));
        let r = |turn, o: &Outcome| rotation(turn, o, MINE, NEXT);
        assert_eq!(r(Turn::Ask, &names(MINE, 4)), Rotation::Set(4));
        assert_eq!(r(Turn::Ask, &names(NEXT, 5)), Rotation::Done, "an earlier try went through");
        assert_eq!(r(Turn::Ask, &names("ffffffffffff", 5)), Rotation::Changed);
        assert_eq!(r(Turn::Ask, &ok(Value::Null)), Rotation::Changed);
        assert_eq!(r(Turn::Ask, &ok(json!({ "keyId": MINE }))), Rotation::Refused);
        assert_eq!(r(Turn::Ask, &Outcome::Refused(json!({ "code": "forbidden" }))), Rotation::Refused);
        assert_eq!(r(Turn::Ask, &Outcome::NoAnswer), Rotation::NoCloud);
        assert_eq!(r(Turn::Ask, &Outcome::NotSent), Rotation::NoCloud);
        assert_eq!(r(Turn::Set, &ok(json!({ "generation": 5 }))), Rotation::Confirm);
        assert_eq!(r(Turn::Set, &Outcome::Refused(json!({ "code": "stale" }))), Rotation::Refused);
        assert_eq!(r(Turn::Set, &Outcome::Refused(json!({ "code": "forbidden" }))), Rotation::Refused);
        for unsure in [Outcome::NoAnswer, Outcome::NotSent, ok(json!({})), ok(json!({ "generation": 0 }))] {
            assert_eq!(r(Turn::Set, &unsure), Rotation::Unsure, "{unsure:?}");
        }
        assert_eq!(r(Turn::Confirm, &names(NEXT, 5)), Rotation::Done);
        assert_eq!(r(Turn::Confirm, &names(MINE, 4)), Rotation::Changed);
        assert_eq!(r(Turn::Confirm, &names("ffffffffffff", 6)), Rotation::Changed);
        assert_eq!(r(Turn::Confirm, &ok(Value::Null)), Rotation::Changed);
        for unsure in [Outcome::NoAnswer, Outcome::Refused(json!({ "code": "forbidden" })), ok(json!({ "keyId": NEXT }))] {
            assert_eq!(r(Turn::Confirm, &unsure), Rotation::Unsure, "{unsure:?}");
        }
        assert_eq!(set_key("b1", NEXT, 4), json!({ "businessId": "b1", "keyId": NEXT, "expectedGeneration": 4 }));
    }

    #[test]
    fn a_waiting_key_is_settled_only_by_the_clouds_word() {
        let names = |k: &str| Outcome::Accepted(json!({ "keyId": k, "generation": 2 }));
        assert_eq!(pending(&names(NEXT), NEXT), Pending::InUse);
        assert_eq!(pending(&names(MINE), NEXT), Pending::Drop);
        assert_eq!(pending(&Outcome::Accepted(Value::Null), NEXT), Pending::Drop);
        for wait in [Outcome::NoAnswer, Outcome::NotSent, Outcome::Refused(json!({})), Outcome::Accepted(json!({ "keyId": NEXT }))] {
            assert_eq!(pending(&wait, NEXT), Pending::Wait, "{wait:?}");
        }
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
