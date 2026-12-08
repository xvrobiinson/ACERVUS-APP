//! Windows 0.17.2: payments whose split was chosen in the web app (Extra to
//! capital, By hand) keep it on this PC. The cloud stores them as mode
//! `custom` plus `splitChoice`. A chosen split is never worked out again: it
//! is kept as recorded, or the change that would alter it is refused (owner
//! decision D1, 2026-12-07, "Keep as recorded").

use serde_json::{Value, json};

use super::*;
use crate::database::repositories::payments::{AllocationMode, SplitChoice};
use crate::domain::loans::{LoanTerms, Method};
use crate::sync::change::Change as CloudChange;
use crate::sync::replica::tests::{extra_to_capital, interest_only_book, loan5_payment, snap};

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

fn today() -> NaiveDate {
    d(2026, 12, 7)
}

/// Linked books holding the cloud's copy of loan 5 with `payments`.
fn store(payments: Value) -> Store {
    let mut s = Store::in_memory();
    s.apply_cloud(&snap(interest_only_book(payments))).unwrap();
    s
}

/// A stored payment's interest, capital and choice.
fn split(s: &Store, id: i64) -> (Cents, Cents, Option<SplitChoice>) {
    let p = s.snapshot().unwrap().payment(id).cloned().unwrap();
    (p.interest, p.principal, p.split_choice)
}

fn capital_left(s: &Store) -> Cents {
    let snap = s.snapshot().unwrap();
    let l = snap.book_loan(5).unwrap();
    crate::domain::ledger::position(&l.facts, &l.payments, today()).principal_outstanding
}

const KEPT: (Cents, Cents, Option<SplitChoice>) = (7_500, 10_000, Some(SplitChoice::ExtraPrincipal));

/// The owner's example: 300 at 25% a month from Oct 30; 175 on Dec 2 applied
/// as Extra to capital is 75 interest and 100 capital (automatic: 150 + 25).
#[test]
fn the_owners_example_keeps_extra_to_capital_on_this_pc() {
    let mut s = store(json!([extra_to_capital()]));
    assert_eq!(split(&s, 20), KEPT);
    assert_eq!(capital_left(&s), 20_000);
    // Recording a payment here works the loan out again: the choice stays.
    let later = s.record_payment(5, 5_000, 0, d(2026, 12, 5), "", today()).unwrap();
    assert_eq!(split(&s, 20), KEPT);
    assert_eq!(split(&s, later), (5_000, 0, None), "75 of interest was still owed");
    assert_eq!(capital_left(&s), 20_000);
}

/// A custom payment without a choice (from a loan that was once paid in
/// installments) splits automatically, as before this version. The stored
/// 75 / 100 is made up to show it is not kept.
#[test]
fn an_old_custom_payment_without_a_choice_still_splits_automatically() {
    let old = loan5_payment(20, "2026-12-02", 17_500, (7_500, 10_000), "custom", None);
    let mut s = store(json!([old]));
    s.record_payment(5, 5_000, 0, d(2026, 12, 5), "", today()).unwrap();
    assert_eq!(split(&s, 20), (15_000, 2_500, None));
}

#[test]
fn only_its_notes_can_change_here() {
    let mut s = store(json!([extra_to_capital()]));
    let on = d(2026, 12, 2);
    s.update_payment(20, 17_500, 0, on, "Recibo 5", "Nota", today()).unwrap();
    let p = s.snapshot().unwrap().payment(20).cloned().unwrap();
    assert_eq!(
        (p.interest, p.principal, p.split_choice, p.mode, p.notes.as_str()),
        (7_500, 10_000, KEPT.2, AllocationMode::Custom, "Recibo 5")
    );

    for (amount, fee, date) in [(18_000, 0, on), (17_500, 500, on), (17_500, 0, d(2026, 12, 3))] {
        let refused = s.update_payment(20, amount, fee, date, "Recibo 5", "Cambio", today()).unwrap_err();
        assert_eq!(refused.to_string(), chosen_split_text(), "points to the web app");
        assert_eq!(s.snapshot().unwrap().payment(20), Some(&p), "nothing changed");
    }
    // It can be deleted, as in the cloud.
    s.delete_payment(20, "Duplicado", today()).unwrap();
    assert_eq!(capital_left(&s), 30_000);
}

/// D1: an earlier payment's change keeps the chosen split while it fits, and
/// is refused, naming the chosen payment, when it no longer does.
#[test]
fn an_earlier_change_keeps_the_chosen_split_or_is_refused() {
    let earlier = loan5_payment(10, "2026-11-30", 7_500, (7_500, 0), "auto", None);
    let by_hand = loan5_payment(20, "2026-12-02", 17_500, (7_500, 10_000), "custom", Some("by_hand"));
    let mut s = store(json!([earlier, by_hand]));
    // Larger, it leaves only 56.25 of interest owed on Dec 2.
    let refused = s.update_payment(10, 15_000, 0, d(2026, 11, 30), "", "Typo", today()).unwrap_err().to_string();
    assert!(refused.contains("175.00") && refused.contains("56.25") && refused.contains("interest"), "{refused}");
    assert_eq!(split(&s, 10), (7_500, 0, None), "nothing saved");
    // Deleted, it leaves the chosen split as recorded.
    s.delete_payment(10, "Duplicado", today()).unwrap();
    assert_eq!(split(&s, 20), (7_500, 10_000, Some(SplitChoice::ByHand)));
    assert_eq!(capital_left(&s), 20_000);
}

#[test]
fn a_loan_with_a_chosen_split_stays_interest_only() {
    let mut s = store(json!([extra_to_capital()]));
    let loan = s.snapshot().unwrap().loan(5).cloned().unwrap();
    let terms = LoanTerms { method: Method::Declining, installments: Some(2), ..loan.terms.clone() };
    let refused = s.update_loan(5, loan.client_id, &terms, None, &loan.notes, "Cuotas", today()).unwrap_err().to_string();
    assert!(refused.contains("175.00") && refused.contains("only an interest-only loan can keep"), "{refused}");
    assert_eq!(s.snapshot().unwrap().loan(5).unwrap().terms, loan.terms, "nothing saved");
    assert_eq!(split(&s, 20), KEPT);
}

/// A change waiting to be sent is shown on top of each new copy: the choice
/// stays through that replay too.
#[test]
fn a_new_cloud_copy_with_a_waiting_payment_keeps_the_choice() {
    let mut s = store(json!([extra_to_capital()]));
    let pay = CloudChange::NewPayment {
        loan_id: 5,
        amount: 5_000,
        fee: 0,
        on: d(2026, 12, 5),
        notes: String::new(),
        instruction: None,
        paid_with: None,
    };
    let (_, queued) = s.save(&pay, today()).unwrap();
    assert!(queued.is_some(), "waiting to be sent");
    s.apply_cloud(&snap(interest_only_book(json!([extra_to_capital()])))).unwrap();
    assert_eq!(s.snapshot().unwrap().payments.len(), 2, "the waiting payment is shown");
    assert_eq!(split(&s, 20), KEPT);
    assert_eq!(capital_left(&s), 20_000);
}

#[test]
fn the_payment_form_shows_the_stored_split_and_locks_what_it_depends_on() {
    let s = store(json!([extra_to_capital()]));
    let snap = s.snapshot().unwrap();
    let on = d(2026, 12, 2);
    let a = preview_payment(&snap, 5, Some(20), 17_500, 0, on, today()).unwrap().unwrap();
    assert_eq!((a.interest, a.principal, a.principal_after), (7_500, 10_000, 20_000), "not 150 + 25");

    let p = snap.payment(20).unwrap();
    assert!(!split_locked(p, 17_500, 0, on));
    for (amount, fee, date) in [(18_000, 0, on), (17_500, 500, on), (17_500, 0, d(2026, 12, 3))] {
        assert!(split_locked(p, amount, fee, date), "{amount} {fee} {date}");
    }
    let plain = Payment { split_choice: None, ..p.clone() };
    assert!(!split_locked(&plain, 18_000, 0, on), "a payment without a choice changes freely");
    // A new payment's preview is as before.
    let a = preview_payment(&snap, 5, None, 5_000, 0, d(2026, 12, 5), today()).unwrap().unwrap();
    assert_eq!((a.interest, a.principal), (5_000, 0));
}

/// Books from 0.17.0 and 0.17.1 (schema 12) keep every payment, none with a
/// choice. The new column takes only the cloud's two choices, and only on a
/// custom payment.
#[test]
fn books_from_0_17_upgrade_with_every_payment_and_no_choice() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data").join("biz1.db");
    let rows = |c: &Connection| -> Vec<String> {
        let mut st = c
            .prepare(
                "SELECT p.id || '|' || p.amount || '|' || p.allocation_mode || '|' || a.principal || '|' || a.interest || '|' || a.fee
                 FROM payments p JOIN payment_allocations a ON a.payment_id = p.id ORDER BY p.id",
            )
            .unwrap();
        st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    };
    let before = {
        let mut s = Store::open(path.clone()).unwrap();
        let earlier = loan5_payment(10, "2026-11-30", 7_500, (7_500, 0), "auto", None);
        let old = loan5_payment(11, "2026-12-01", 2_000, (2_000, 0), "custom", None);
        s.apply_cloud(&snap(interest_only_book(json!([earlier, old])))).unwrap();
        // What 0.17.1's schema lacks.
        s.conn()
            .execute_batch(
                "ALTER TABLE payments DROP COLUMN split_choice;
                 ALTER TABLE clients DROP COLUMN client_number;
                 ALTER TABLE clients DROP COLUMN next_loan_number;
                 ALTER TABLE loans DROP COLUMN loan_number;
                 ALTER TABLE loans DROP COLUMN \"ref\";
                 DELETE FROM schema_migrations WHERE version > 12;",
            )
            .unwrap();
        assert_eq!(crate::database::schema_version(s.conn()).unwrap(), 12);
        rows(s.conn())
    };
    let s = Store::open(path).unwrap();
    let c = s.conn();
    assert_eq!(crate::database::schema_version(c).unwrap(), crate::database::SCHEMA_VERSION);
    assert_eq!(rows(c), before, "every payment as it was");
    let chosen: i64 = c.query_row("SELECT COUNT(*) FROM payments WHERE split_choice IS NOT NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(chosen, 0, "no payment gets a choice");

    let set = |sql: &str| c.execute(sql, []).map(|_| ()).map_err(|e| e.to_string());
    assert!(set("UPDATE payments SET split_choice = 'half' WHERE id = 11").is_err(), "unknown choice");
    assert!(set("UPDATE payments SET split_choice = 'by_hand' WHERE id = 10").is_err(), "an automatic payment");
    assert_eq!(set("UPDATE payments SET split_choice = 'by_hand' WHERE id = 11"), Ok(()));
    assert_eq!(set("UPDATE payments SET split_choice = 'extra_principal' WHERE id = 11"), Ok(()));
    assert!(set("UPDATE payments SET allocation_mode = 'auto' WHERE id = 11").is_err(), "a choice stays on a custom payment");
}
