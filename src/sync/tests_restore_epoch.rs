//! The restore counter on Windows (B3 W11, close-out Q7; the server rule is
//! `convex/lib/restoreEpoch.ts` in the PWA repo). Four calls that make a
//! record without naming one carry the counter of the books the person saw
//! (`seenEpoch`), taken when the change is made and sent as stored. A refusal
//! because the books were restored since is kept for a person; a repeat the
//! cloud answers as replaced by a restore is never shown as synced.

use chrono::NaiveDate;
use serde_json::{Value, json};

use super::change::{COUNTED, Change, Op};
use super::outbox::{self, Outcome, Queued};
use super::replica::tests::{book, snap};
use crate::database::repositories::clients::ClientInput;
use crate::domain::installments::Instruction;
use crate::domain::portfolio::{Account, CapitalKind, EntryKind};
use crate::services::Store;
use crate::services::picture::PhotoChange;

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 3, 10).unwrap()
}

/// The test business's copy with its restore counter (`None`: a server
/// without the counter).
fn copy(epoch: Option<i64>) -> crate::sync::wire::Snapshot {
    copy_of("biz1", epoch)
}

fn copy_of(business: &str, epoch: Option<i64>) -> crate::sync::wire::Snapshot {
    let mut b = book();
    b["business"]["_id"] = json!(business);
    if let Some(n) = epoch {
        // As Convex sends numbers.
        b["business"]["restoreEpoch"] = json!(n as f64);
    }
    snap(b)
}

fn linked(epoch: Option<i64>) -> Store {
    let mut s = Store::in_memory();
    s.apply_cloud(&copy(epoch)).unwrap();
    s
}

fn new_client(name: &str) -> Change {
    Change::NewClient { input: ClientInput { full_name: name.into(), ..Default::default() }, photo: PhotoChange::Keep }
}

fn expense(amount: i64) -> Change {
    Change::NewEntry { kind: EntryKind::Expense, account: Account::Interest, amount, on: today(), description: "Papel".into() }
}

fn saved(s: &mut Store, change: &Change) -> Queued {
    s.save(change, today()).unwrap().1.expect("queued for the cloud")
}

fn seen(q: &Queued) -> &Value {
    &q.op.args["seenEpoch"]
}

fn waiting_seen(s: &Store) -> Vec<Value> {
    s.outbox_waiting().unwrap().iter().map(|q| seen(q).clone()).collect()
}

fn client_names(s: &Store) -> Vec<String> {
    s.snapshot().unwrap().clients.iter().map(|c| c.full_name.clone()).collect()
}

/// Accepted the first time (`duplicate: false`), or a repeat.
fn answer(duplicate: bool, replaced: bool) -> Outcome {
    Outcome::Accepted(json!({ "clientId": "c99", "duplicate": duplicate, "replacedByRestore": replaced }))
}

fn restored() -> Outcome {
    Outcome::Refused(json!({ "code": "stale", "reason": "restored" }))
}

#[test]
fn exactly_the_four_calls_are_counted() {
    assert_eq!(COUNTED, ["clients:create", "money:addEntry", "money:addCapital", "money:adjustBalances"]);
}

#[test]
fn the_four_calls_carry_the_counter_of_the_books_the_person_saw() {
    let mut s = linked(Some(2));
    let on = today();
    let client = saved(&mut s, &new_client("Nuevo"));
    let entry = saved(&mut s, &expense(100));
    let transfer = Change::NewEntry { kind: EntryKind::Transfer, account: Account::Interest, amount: 100, on, description: String::new() };
    let transfer = saved(&mut s, &transfer);
    let capital = saved(&mut s, &Change::NewCapital { kind: CapitalKind::Contribution, amount: 1_000, on, notes: String::new() });
    // Built the same way as the others (the local rules for an adjustment aren't what's tested here).
    let adjust = Change::AdjustBalances { capital: 1, interest: 2, on, reason: "Cuadre".into() }.op(s.conn()).unwrap();
    for (name, args) in [
        ("client", &client.op.args),
        ("expense", &entry.op.args),
        ("transfer", &transfer.op.args),
        ("capital", &capital.op.args),
        ("adjustment", &adjust.args),
    ] {
        assert_eq!(args["seenEpoch"], json!(2), "{name}");
    }
    // Stored with it, as made.
    assert_eq!(waiting_seen(&s), [json!(2), json!(2), json!(2), json!(2)]);
}

#[test]
fn no_other_call_carries_the_counter() {
    let mut s = linked(Some(2));
    let pay = Change::NewPayment {
        loan_id: 3,
        amount: 100,
        fee: 0,
        on: NaiveDate::from_ymd_opt(2026, 3, 9).unwrap(),
        notes: String::new(),
        instruction: Some(Instruction::Auto),
        paid_with: None,
    };
    let q = saved(&mut s, &pay);
    assert_eq!(q.op.mutation, "payments:record");
    assert!(q.op.args.get("seenEpoch").is_none(), "payments name their loan, which a restore replaces");
    let archive = Change::ArchiveClient { id: 7, archived: true }.op(s.conn()).unwrap();
    assert!(archive.args.get("seenEpoch").is_none());
}

#[test]
fn without_a_counter_in_the_copy_none_is_sent() {
    // An older server would refuse an argument it doesn't know.
    let mut s = linked(None);
    let q = saved(&mut s, &new_client("Nuevo"));
    assert!(q.op.args.get("seenEpoch").is_none());
    let adjust = Change::AdjustBalances { capital: 1, interest: 2, on: today(), reason: "Cuadre".into() }.op(s.conn()).unwrap();
    assert!(adjust.args.get("seenEpoch").is_none());
}

#[test]
fn a_counter_of_zero_is_sent() {
    let mut s = linked(Some(0));
    assert_eq!(*seen(&saved(&mut s, &new_client("Nuevo"))), json!(0));
}

/// Made offline on the books before a restore; the copy after it arrives
/// before the change is sent, and the app restarts with it still waiting.
#[test]
fn a_waiting_change_keeps_the_counter_it_was_made_with() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("biz1.db");
    let mut s = Store::open(path.clone()).unwrap();
    s.apply_cloud(&copy(Some(0))).unwrap();
    let q = saved(&mut s, &new_client("Nuevo"));
    s.apply_cloud(&copy(Some(1))).unwrap();
    assert_eq!(waiting_seen(&s), [json!(0)], "a newer copy never refreshes it");
    // On its way when the app stopped.
    s.outbox_mark_sent(&q.op_id).unwrap();
    drop(s);
    let mut s = Store::open(path).unwrap();
    assert!(!s.outbox_recover().unwrap());
    let again = s.outbox_waiting().unwrap();
    assert_eq!(again, vec![q.clone()], "same operation id and arguments after a restart");
    // No answer, then not sent: it waits as it was.
    s.outbox_finish(&again[0], &Outcome::NoAnswer).unwrap();
    s.outbox_finish(&again[0], &Outcome::NotSent).unwrap();
    assert_eq!(s.outbox_waiting().unwrap(), vec![q]);
    // A change made after the newer copy carries the newer counter.
    assert_eq!(*seen(&saved(&mut s, &new_client("Otro"))), json!(1));
}

#[test]
fn refused_because_of_a_restore_it_is_kept_and_never_goes_again_by_itself() {
    let mut s = linked(Some(0));
    let q = saved(&mut s, &new_client("Nuevo"));
    s.apply_cloud(&copy(Some(1))).unwrap();
    assert!(client_names(&s).contains(&"Nuevo".to_string()), "shown while it waits");
    s.outbox_mark_sent(&q.op_id).unwrap();
    assert!(s.outbox_finish(&q, &restored()).unwrap());
    let kept = s.outbox_refused().unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!((&kept[0].op_id, &kept[0].op.args), (&q.op_id, &q.op.args), "the change and its counter are kept");
    assert!(kept[0].can_send_again());
    // Never sent again, never redone on the restored books, never refreshed.
    assert!(s.outbox_waiting().unwrap().is_empty());
    assert!(!s.outbox_recover().unwrap());
    s.apply_cloud(&copy(Some(1))).unwrap();
    assert!(!client_names(&s).contains(&"Nuevo".to_string()));
    assert!(s.outbox_waiting().unwrap().is_empty());
    assert_eq!(s.outbox_refused().unwrap()[0].op.args["seenEpoch"], json!(0));
}

#[test]
fn a_person_sending_it_again_sends_the_current_counter_with_the_same_id() {
    for refusal in [restored(), Outcome::Refused(json!({ "code": "invalid", "field": "seenEpoch" }))] {
        let mut s = linked(Some(0));
        let q = saved(&mut s, &expense(100));
        s.apply_cloud(&copy(Some(3))).unwrap();
        s.outbox_finish(&q, &refusal).unwrap();
        s.outbox_retry(&q.op_id, None).unwrap();
        let again = s.outbox_waiting().unwrap();
        assert_eq!(again.len(), 1);
        assert_eq!((&again[0].op_id, &again[0].op.args["opId"]), (&q.op_id, &json!(q.op_id)), "applied at most once");
        assert_eq!(*seen(&again[0]), json!(3), "{refusal:?}");
        let mut rest = again[0].op.args.clone();
        rest["seenEpoch"] = json!(0);
        assert_eq!(rest, q.op.args, "nothing else changes");
    }
}

#[test]
fn sending_again_after_any_other_refusal_keeps_the_stored_counter() {
    for refusal in [json!({ "code": "unknown" }), json!({ "code": "insufficient_cash", "available": 0 }), json!({ "code": "stale" })] {
        let mut s = linked(Some(0));
        let q = saved(&mut s, &expense(100));
        s.apply_cloud(&copy(Some(3))).unwrap();
        s.outbox_finish(&q, &Outcome::Refused(refusal.clone())).unwrap();
        s.outbox_retry(&q.op_id, None).unwrap();
        assert_eq!(waiting_seen(&s), [json!(0)], "{refusal}");
    }
}

#[test]
fn sending_again_once_the_server_gives_no_counter_sends_none() {
    let mut s = linked(Some(0));
    let q = saved(&mut s, &new_client("Nuevo"));
    s.outbox_finish(&q, &restored()).unwrap();
    s.apply_cloud(&copy(None)).unwrap();
    s.outbox_retry(&q.op_id, None).unwrap();
    assert!(s.outbox_waiting().unwrap()[0].op.args.get("seenEpoch").is_none());
}

#[test]
fn a_repeat_the_cloud_says_a_restore_replaced_is_kept_for_a_person_not_synced() {
    let mut s = linked(Some(1));
    let q = saved(&mut s, &new_client("Nuevo"));
    s.outbox_mark_sent(&q.op_id).unwrap();
    assert!(s.outbox_finish(&q, &answer(true, true)).unwrap());
    assert!(s.outbox_waiting().unwrap().is_empty(), "nothing more to send");
    let kept = s.outbox_refused().unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].error, outbox::replaced_notice());
    assert!(!kept[0].can_send_again(), "sending it again would only repeat the same answer");
    assert!(s.outbox_retry(&q.op_id, None).is_err(), "not even by a stray call");
    assert!(s.outbox_waiting().unwrap().is_empty() && s.outbox_refused().unwrap().len() == 1);
    assert!(!s.outbox_recover().unwrap());
    // A person removes it.
    s.outbox_discard(&q.op_id).unwrap();
    assert!(s.outbox_refused().unwrap().is_empty());
}

#[test]
fn a_repeat_not_replaced_is_synced_as_before() {
    for duplicate in [false, true] {
        let mut s = linked(Some(1));
        let q = saved(&mut s, &new_client("Nuevo"));
        assert!(s.outbox_finish(&q, &answer(duplicate, false)).unwrap());
        assert!(s.outbox_waiting().unwrap().is_empty() && s.outbox_refused().unwrap().is_empty());
    }
}

#[test]
fn the_answer_is_read_as_replaced_before_anything_takes_it_for_a_success() {
    // Clients, entries and payments (both of its answers) can come back replaced.
    for result in [
        json!({ "clientId": "c1", "duplicate": true, "replacedByRestore": true }),
        json!({ "entryId": "e1", "duplicate": true, "replacedByRestore": true }),
        json!({ "paymentId": "p1", "duplicate": true, "replacedByRestore": true, "loanVersionBefore": 5, "loanVersionAfter": 6 }),
        json!({ "pendingId": "w1", "duplicate": true, "replacedByRestore": true }),
    ] {
        assert_eq!(outbox::unless_replaced(Outcome::Accepted(result.clone())), Outcome::Refused(outbox::replaced_notice()), "{result}");
    }
    for other in [
        answer(false, false),
        answer(true, false),
        Outcome::Accepted(json!({ "paymentId": "p1" })),
        Outcome::Accepted(json!("url")),
        restored(),
        Outcome::NoAnswer,
        Outcome::NotSent,
    ] {
        assert_eq!(outbox::unless_replaced(other.clone()), other);
    }
}

#[test]
fn a_replaced_payment_never_moves_the_next_payments_loan_version() {
    let conn = crate::database::open_in_memory().unwrap();
    let pay = |n| {
        outbox::push(&conn, Op { mutation: "payments:record", args: json!({ "loanId": "l3", "loanVersion": 5, "amount": n }) }).unwrap()
    };
    let (first, _second) = (pay(100), pay(200));
    let replaced =
        json!({ "paymentId": "p1", "duplicate": true, "replacedByRestore": true, "loanVersionBefore": 5, "loanVersionAfter": 6 });
    outbox::finish(&conn, &first, &Outcome::Accepted(replaced)).unwrap();
    let left = outbox::waiting(&conn).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].op.args["loanVersion"], json!(5), "the loan it named is gone with the restore");
    assert_eq!(outbox::refused(&conn).unwrap()[0].op_id, first.op_id);
}

#[test]
fn each_business_keeps_its_own_counter() {
    let dir = tempfile::tempdir().unwrap();
    let mut one = Store::open(dir.path().join("biz1.db")).unwrap();
    let mut two = Store::open(dir.path().join("biz2.db")).unwrap();
    one.apply_cloud(&copy_of("biz1", Some(3))).unwrap();
    two.apply_cloud(&copy_of("biz2", Some(0))).unwrap();
    assert_eq!(*seen(&saved(&mut one, &new_client("Uno"))), json!(3));
    assert_eq!(*seen(&saved(&mut two, &new_client("Dos"))), json!(0));
    // Another business's copy is refused, and its counter isn't taken.
    assert!(one.apply_cloud(&copy_of("biz2", Some(9))).is_err());
    assert_eq!(*seen(&saved(&mut one, &new_client("Uno bis"))), json!(3));
    // A person sending again takes the counter of these books only.
    let q = saved(&mut two, &new_client("Dos bis"));
    two.outbox_finish(&q, &restored()).unwrap();
    two.outbox_retry(&q.op_id, None).unwrap();
    assert_eq!(*seen(two.outbox_waiting().unwrap().last().unwrap()), json!(0));
}

#[test]
fn the_reasons_say_what_happened() {
    use crate::services::settings::Settings;
    let s = Settings::default();
    let describe = |e: Value| crate::sync::refusal::describe(&e, &s);
    let restored = describe(json!({ "code": "stale", "reason": "restored" }));
    let replaced = describe(outbox::replaced_notice());
    // A counter the server never gave is sent again by a person, like a restore's.
    assert_eq!(describe(json!({ "code": "invalid", "field": "seenEpoch" })), restored);
    // Its own words: neither a restore's refusal, a stale payment's nor an unknown one's.
    for other in [restored, describe(json!({ "code": "stale" })), describe(json!({ "code": "something_new" }))] {
        assert_ne!(replaced, other);
    }
}
