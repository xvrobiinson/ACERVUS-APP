//! Changes saved on this PC that the cloud hasn't accepted yet, sent oldest
//! first (`outbox` table, migration 0007).
//!
//! Outcomes, as in the PWA's outbox:
//! - accepted: the entry is removed; the next copy from the cloud has it.
//! - no connection: it stays and is sent again later. Only the kinds the
//!   cloud records once however often they arrive (`change::OFFLINE`, with
//!   an `opId`) are sent again; any other change whose answer was lost is
//!   put aside for review, so it can never be made twice.
//! - refused by a rule: put aside with the reason, for a person to review.
//!   It no longer counts in the books.
//!
//! A change is marked as sent (`sent_at`, migration 0011) just before it
//! leaves, and every answer written for it clears the mark. A mark still
//! there when nothing is on its way means the answer was lost because the
//! app stopped: `recover` treats it as a lost answer, so a change the cloud
//! can't recognise again is never sent twice after a restart.
//!
//! Nothing is dropped without a person deciding.
//!
//! The restore counter (B3 W11): new clients and cash work carry the counter
//! of the books they were made on (`change::COUNTED`). Refused because a
//! restore replaced those books, they are put aside like any refusal; a
//! person sending one again sends the current counter with the same id. A
//! repeat the cloud answers as replaced by a restore is put aside too, never
//! counted as synced, and can only be removed.

use std::hash::{BuildHasher, Hasher};

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

use super::change::{COUNTED, Change, OFFLINE, Op};
use crate::database::now_timestamp;

/// A change waiting to be sent.
#[derive(Clone, Debug, PartialEq)]
pub struct Queued {
    pub op_id: String,
    pub op: Op,
}

/// A change the cloud refused or that may not have arrived, kept for review.
#[derive(Clone, Debug, PartialEq)]
pub struct Refused {
    pub op_id: String,
    pub op: Op,
    pub at: String,
    /// The cloud's answer (`{ "code": ... }`), or `{ "code": "unknown" }`
    /// when the answer was lost.
    pub error: Value,
}

impl Refused {
    /// Whether a person can send it again: not a change the cloud already
    /// recorded and a restore then removed, which would come back the same.
    pub fn can_send_again(&self) -> bool {
        self.error != replaced_notice()
    }
}

/// Kept in place of a repeat's result when a restore has since replaced the
/// books it was recorded in (`replacedByRestore`), as the PWA does.
pub fn replaced_notice() -> Value {
    serde_json::json!({ "code": "stale", "reason": "replaced" })
}

/// The cloud's answer as the app takes it: a repeat whose first result a
/// restore has since removed (`replacedByRestore`) is not a success. Read
/// before anything else looks at the result (a receipt, Undo, a photo).
pub fn unless_replaced(outcome: Outcome) -> Outcome {
    match outcome {
        Outcome::Accepted(result) if result["replacedByRestore"] == true => Outcome::Refused(replaced_notice()),
        other => other,
    }
}

/// Refused because a restore replaced the books it was made on, or with a
/// counter the cloud never gave: a person sends it again with the current one.
fn restore_refusal(error: &Value) -> bool {
    (error["code"] == "stale" && error["reason"] == "restored") || (error["code"] == "invalid" && error["field"] == "seenEpoch")
}

/// What the cloud answered.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Accepted(Value),
    Refused(Value),
    /// No answer: the connection dropped or the worker stopped while it was
    /// on its way, so the cloud may have it.
    NoAnswer,
    /// Not sent: the worker never sent it (offline, another business open,
    /// or stopped first). It waits, whatever its kind.
    NotSent,
}

/// A new operation id, unique across devices (time plus a random number
/// from the system).
pub fn new_op_id() -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(nanos);
    format!("desktop-{nanos:x}-{:016x}", h.finish())
}

fn mutation_name(name: &str) -> &'static str {
    // Ops are only ever built by `Change::op`; this maps the stored name back
    // to the same static string.
    const ALL: &[&str] = &[
        "clients:create",
        "clients:assign",
        "payments:confirm",
        "payments:reject",
        "clients:update",
        "clients:setArchived",
        "clients:remove",
        "loans:create",
        "loans:update",
        "loans:remove",
        "loans:markDefaulted",
        "loans:reinstate",
        "loans:setLateFeeWaived",
        "payments:record",
        "payments:update",
        "payments:remove",
        "money:addCapital",
        "money:updateCapital",
        "money:removeCapital",
        "money:addEntry",
        "money:adjustBalances",
        "money:updateEntry",
        "money:removeEntry",
        "settings:update",
        "settings:setLogo",
    ];
    ALL.iter().find(|m| **m == name).copied().unwrap_or("unknown")
}

fn read_op(kind: String, args: String) -> rusqlite::Result<Op> {
    Ok(Op { mutation: mutation_name(&kind), args: serde_json::from_str(&args).unwrap_or(Value::Null) })
}

/// Queues `op`. The offline kinds get their `opId` here.
pub fn push(conn: &Connection, mut op: Op) -> Result<Queued> {
    let op_id = new_op_id();
    if op.works_offline() {
        op.args["opId"] = Value::String(op_id.clone());
    }
    conn.execute(
        "INSERT INTO outbox (op_id, kind, args, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![op_id, op.mutation, op.args.to_string(), now_timestamp()],
    )?;
    Ok(Queued { op_id, op })
}

/// Marks `op_id` as on its way, just before it is sent. An error (it is no
/// longer waiting, or the books can't be written) means it must not be sent.
pub fn mark_sent(conn: &Connection, op_id: &str) -> Result<()> {
    let n = conn.execute("UPDATE outbox SET sent_at = ?1 WHERE op_id = ?2 AND refused_at IS NULL", params![now_timestamp(), op_id])?;
    if n == 0 {
        anyhow::bail!("change {op_id} is no longer waiting");
    }
    Ok(())
}

/// The changes still marked as sent, called only while none is on its way:
/// their answers were lost when the app stopped. One the cloud records once
/// (`OFFLINE`, with its `opId`) goes again with the same id; any other may
/// already be in the cloud, so it is put aside for a person, never sent again
/// by itself. Returns whether any was put aside.
pub fn recover(conn: &Connection) -> Result<bool> {
    let mut stmt = conn.prepare("SELECT op_id, kind FROM outbox WHERE sent_at IS NOT NULL AND refused_at IS NULL ORDER BY id")?;
    let lost = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let mut put = false;
    for (op_id, kind) in lost {
        if OFFLINE.contains(&kind.as_str()) {
            unmark(conn, &op_id)?;
        } else {
            log::warn!("change {op_id} ({kind}) was on its way when the app stopped; kept for review");
            put |= put_aside(conn, &op_id, &serde_json::json!({ "code": "unknown" }))?;
        }
    }
    Ok(put)
}

fn unmark(conn: &Connection, op_id: &str) -> Result<()> {
    conn.execute("UPDATE outbox SET sent_at = NULL WHERE op_id = ?1", [op_id])?;
    Ok(())
}

/// The changes still to send, oldest first.
pub fn waiting(conn: &Connection) -> Result<Vec<Queued>> {
    let mut stmt = conn.prepare("SELECT op_id, kind, args FROM outbox WHERE refused_at IS NULL ORDER BY id")?;
    let rows = stmt.query_map([], |r| Ok(Queued { op_id: r.get(0)?, op: read_op(r.get(1)?, r.get(2)?)? }))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The changes put aside for review, oldest first.
pub fn refused(conn: &Connection) -> Result<Vec<Refused>> {
    let mut stmt = conn.prepare("SELECT op_id, kind, args, refused_at, error FROM outbox WHERE refused_at IS NOT NULL ORDER BY id")?;
    let rows = stmt.query_map([], |r| {
        Ok(Refused {
            op_id: r.get(0)?,
            op: read_op(r.get(1)?, r.get(2)?)?,
            at: r.get(3)?,
            error: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or(Value::Null),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Records what the cloud answered for `q`. Returns whether the outbox
/// changed (and so the books on screen should be worked out again).
pub fn finish(conn: &Connection, q: &Queued, outcome: &Outcome) -> Result<bool> {
    match outcome {
        Outcome::Accepted(result) if result["replacedByRestore"] == true => put_aside(conn, &q.op_id, &replaced_notice()),
        Outcome::Accepted(result) => {
            conn.execute("DELETE FROM outbox WHERE op_id = ?1", [&q.op_id])?;
            if q.op.mutation == "payments:record" {
                rebase_loan_version(conn, q, result)?;
            }
            Ok(true)
        }
        Outcome::Refused(error) => put_aside(conn, &q.op_id, error),
        Outcome::NoAnswer if !OFFLINE.contains(&q.op.mutation) => put_aside(conn, &q.op_id, &serde_json::json!({ "code": "unknown" })),
        // Waits, to go again with the same id.
        Outcome::NoAnswer | Outcome::NotSent => unmark(conn, &q.op_id).map(|()| false),
    }
}

fn put_aside(conn: &Connection, op_id: &str, error: &Value) -> Result<bool> {
    conn.execute(
        "UPDATE outbox SET refused_at = ?1, error = ?2, sent_at = NULL WHERE op_id = ?3",
        params![now_timestamp(), error.to_string(), op_id],
    )?;
    Ok(true)
}

/// Payments queued on the same loan from the same copy of it saw the loan's
/// version before this one; this payment doesn't make them stale.
fn rebase_loan_version(conn: &Connection, q: &Queued, result: &Value) -> Result<()> {
    let (Some(before), Some(after)) = (result["loanVersionBefore"].as_i64(), result["loanVersionAfter"].as_i64()) else { return Ok(()) };
    for later in waiting(conn)? {
        if later.op.mutation == "payments:record"
            && later.op.args["loanId"] == q.op.args["loanId"]
            && later.op.args["loanVersion"] == before
        {
            let mut args = later.op.args;
            args["loanVersion"] = after.into();
            conn.execute("UPDATE outbox SET args = ?1 WHERE op_id = ?2", params![args.to_string(), later.op_id])?;
        }
    }
    Ok(())
}

/// Sends a refused change again, as it was or with new arguments (same
/// operation id: it was never recorded). Only a person does this. Refused
/// because of a restore, it goes with the counter of the books open now (none
/// while the cloud gives none); after any other refusal, as it was made.
pub fn retry(conn: &Connection, op_id: &str, args: Option<&Value>) -> Result<()> {
    let row: Option<(String, String, String)> = conn
        .query_row("SELECT kind, args, error FROM outbox WHERE op_id = ?1", [op_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?;
    let Some((kind, current, error)) = row else { return Ok(()) };
    let error: Value = serde_json::from_str(&error).unwrap_or(Value::Null);
    // Recorded earlier and removed by a restore: it would only come back the same.
    if error == replaced_notice() {
        anyhow::bail!("change {op_id} was recorded earlier and removed by a restore; it can only be discarded");
    }
    let args = match args {
        Some(a) => a.to_string(),
        None if COUNTED.contains(&kind.as_str()) && restore_refusal(&error) => {
            let mut a: Value = serde_json::from_str(&current)?;
            let Some(o) = a.as_object_mut() else { anyhow::bail!("change {op_id} can't be read") };
            match super::replica::restore_epoch(conn)? {
                Some(epoch) => o.insert("seenEpoch".into(), epoch.into()),
                None => o.remove("seenEpoch"),
            };
            a.to_string()
        }
        None => current,
    };
    conn.execute("UPDATE outbox SET refused_at = NULL, error = '', sent_at = NULL, args = ?1 WHERE op_id = ?2", params![args, op_id])?;
    Ok(())
}

/// Takes back a change not sent yet (a collector's Undo). False when it
/// isn't waiting here any more, or is on its way (the cloud may have it).
pub fn drop_unsent(conn: &Connection, op_id: &str) -> Result<bool> {
    Ok(conn.execute("DELETE FROM outbox WHERE op_id = ?1 AND refused_at IS NULL AND sent_at IS NULL", [op_id])? > 0)
}

/// Removes a refused change for good, after a person decided to.
pub fn discard(conn: &Connection, op_id: &str) -> Result<()> {
    conn.execute("DELETE FROM outbox WHERE op_id = ?1 AND refused_at IS NOT NULL", [op_id])?;
    Ok(())
}

/// The waiting changes that can be shown on top of a copy from the cloud.
pub(crate) fn replayable(conn: &Connection) -> Result<Vec<Change>> {
    let mut out = Vec::new();
    for q in waiting(conn)?.into_iter().filter(|q| q.op.works_offline()) {
        match Change::from_op(conn, &q.op) {
            Ok(c) => out.push(c),
            Err(e) => log::info!("waiting change not shown: {e}"),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn books() -> Connection {
        crate::database::open_in_memory().unwrap()
    }

    fn queue(conn: &Connection, mutation: &'static str) -> Queued {
        push(conn, Op { mutation, args: json!({ "amount": 100 }) }).unwrap()
    }

    fn marked(conn: &Connection, q: &Queued) -> bool {
        conn.query_row("SELECT sent_at IS NOT NULL FROM outbox WHERE op_id = ?1", [&q.op_id], |r| r.get(0)).unwrap()
    }

    fn set_aside(conn: &Connection) -> Vec<(String, Value)> {
        refused(conn).unwrap().into_iter().map(|r| (r.op_id, r.error)).collect()
    }

    #[test]
    fn a_change_is_marked_before_it_leaves() {
        let conn = books();
        let q = queue(&conn, "payments:record");
        assert!(!marked(&conn, &q));
        mark_sent(&conn, &q.op_id).unwrap();
        assert!(marked(&conn, &q));
        assert_eq!(waiting(&conn).unwrap(), vec![q], "still waiting for its answer");
    }

    #[test]
    fn a_change_no_longer_waiting_cant_be_marked() {
        let conn = books();
        let gone = queue(&conn, "payments:record");
        drop_unsent(&conn, &gone.op_id).unwrap();
        assert!(mark_sent(&conn, &gone.op_id).is_err(), "so it isn't sent");
        let aside = queue(&conn, "loans:create");
        finish(&conn, &aside, &Outcome::Refused(json!({ "code": "stale" }))).unwrap();
        assert!(mark_sent(&conn, &aside.op_id).is_err());
    }

    #[test]
    fn after_a_restart_a_change_the_cloud_records_once_goes_again_with_its_first_id() {
        for kind in OFFLINE {
            let conn = books();
            let q = queue(&conn, kind);
            mark_sent(&conn, &q.op_id).unwrap();
            // The app quit before the answer was written.
            assert!(!recover(&conn).unwrap(), "{kind}: nothing put aside");
            assert_eq!(waiting(&conn).unwrap(), vec![q.clone()], "{kind}: same operation id and arguments");
            assert_eq!(waiting(&conn).unwrap()[0].op.args["opId"], q.op_id.as_str());
            assert!(!marked(&conn, &q));
            assert!(set_aside(&conn).is_empty());
        }
    }

    #[test]
    fn after_a_restart_any_other_change_is_never_sent_twice() {
        for kind in ["loans:create", "money:addCapital", "payments:update", "loans:remove", "payments:confirm"] {
            let conn = books();
            let q = queue(&conn, kind);
            mark_sent(&conn, &q.op_id).unwrap();
            assert!(recover(&conn).unwrap(), "{kind}");
            assert!(waiting(&conn).unwrap().is_empty(), "{kind}: never sent again by itself");
            assert_eq!(set_aside(&conn), [(q.op_id.clone(), json!({ "code": "unknown" }))], "{kind}: kept for a person");
            assert!(!marked(&conn, &q));
            assert!(!recover(&conn).unwrap(), "{kind}: once");
        }
    }

    #[test]
    fn recovery_leaves_changes_not_sent_alone() {
        let conn = books();
        let pay = queue(&conn, "payments:record");
        let loan = queue(&conn, "loans:create");
        let aside = queue(&conn, "money:addCapital");
        finish(&conn, &aside, &Outcome::Refused(json!({ "code": "stale" }))).unwrap();
        assert!(!recover(&conn).unwrap());
        assert_eq!(waiting(&conn).unwrap(), vec![pay, loan]);
        assert_eq!(set_aside(&conn), [(aside.op_id, json!({ "code": "stale" }))]);
    }

    #[test]
    fn every_answer_clears_the_mark() {
        let conn = books();
        let sent = |kind| {
            let q = queue(&conn, kind);
            mark_sent(&conn, &q.op_id).unwrap();
            q
        };
        // Never left: waits, unmarked, whatever its kind.
        let loan = sent("loans:create");
        finish(&conn, &loan, &Outcome::NotSent).unwrap();
        assert!(!marked(&conn, &loan));
        // Lost answer to a payment: waits, unmarked, to go again.
        let pay = sent("payments:record");
        finish(&conn, &pay, &Outcome::NoAnswer).unwrap();
        assert!(!marked(&conn, &pay));
        assert_eq!(waiting(&conn).unwrap(), vec![loan.clone(), pay.clone()]);
        // Lost answer to a loan, or a refusal: put aside, unmarked.
        let lost = sent("loans:create");
        finish(&conn, &lost, &Outcome::NoAnswer).unwrap();
        let no = sent("payments:record");
        finish(&conn, &no, &Outcome::Refused(json!({ "code": "stale" }))).unwrap();
        assert!(!marked(&conn, &lost) && !marked(&conn, &no));
        // Accepted: gone.
        let ok = sent("payments:record");
        finish(&conn, &ok, &Outcome::Accepted(json!({ "paymentId": "p1" }))).unwrap();
        assert!(!waiting(&conn).unwrap().iter().any(|q| q.op_id == ok.op_id));
        assert!(!recover(&conn).unwrap(), "nothing left marked");
    }

    #[test]
    fn a_change_a_person_sends_again_isnt_put_aside_again() {
        let conn = books();
        let q = queue(&conn, "loans:create");
        mark_sent(&conn, &q.op_id).unwrap();
        recover(&conn).unwrap();
        // The person checked the books and chose to send it again.
        retry(&conn, &q.op_id, None).unwrap();
        assert!(!marked(&conn, &q));
        assert!(!recover(&conn).unwrap());
        assert_eq!(waiting(&conn).unwrap(), vec![q]);
    }

    #[test]
    fn undo_never_takes_back_a_change_on_its_way() {
        let conn = books();
        let q = queue(&conn, "payments:record");
        mark_sent(&conn, &q.op_id).unwrap();
        assert!(!drop_unsent(&conn, &q.op_id).unwrap(), "the cloud may already have it");
        assert_eq!(waiting(&conn).unwrap(), vec![q.clone()]);
        finish(&conn, &q, &Outcome::NotSent).unwrap();
        assert!(drop_unsent(&conn, &q.op_id).unwrap(), "never left: it can be taken back");
    }

    #[test]
    fn a_payment_sent_again_after_a_restart_is_recorded_once_and_the_next_follows_its_loan() {
        let conn = books();
        let pay =
            |n| push(&conn, Op { mutation: "payments:record", args: json!({ "loanId": "l3", "loanVersion": 5, "amount": n }) }).unwrap();
        let (first, second) = (pay(100), pay(200));
        mark_sent(&conn, &first.op_id).unwrap();
        // The app stopped; the cloud had recorded the first payment.
        recover(&conn).unwrap();
        let again = waiting(&conn).unwrap();
        assert_eq!(again[0], first, "same operation id and arguments");
        // The cloud answers the repeat with the first result.
        let answer = Outcome::Accepted(json!({ "paymentId": "p1", "loanVersionBefore": 5, "loanVersionAfter": 6 }));
        assert!(finish(&conn, &again[0], &answer).unwrap());
        let left = waiting(&conn).unwrap();
        assert_eq!(left.len(), 1, "recorded once");
        assert_eq!((left[0].op_id.as_str(), &left[0].op.args["loanVersion"]), (second.op_id.as_str(), &json!(6)));
    }
}
