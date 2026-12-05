//! Loan references on books kept on this PC (V2 slice 4, owner picks R1–R6
//! and W1): clients numbered from 0100, each client's loans from 01, a gap
//! when a loan is deleted, the one-time fill in today's "#01, #02…" order,
//! and nothing given here on a linked book. The cases follow the cloud's
//! (the web's convex/references.test.ts).

use super::numbering::{NEXT_CLIENT, Numbered, number_book};
use super::*;
use crate::database::repositories::settings as stored;
use crate::domain::loans::{Frequency, LoanTerms};
use crate::domain::money::Rate;
use crate::domain::portfolio::CapitalKind;

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

const TODAY: (i32, u32, u32) = (2026, 2, 1);

fn today() -> NaiveDate {
    d(TODAY.0, TODAY.1, TODAY.2)
}

/// A book named "Préstamos Aurora" with capital to lend.
fn aurora(s: &mut Store) {
    stored::set(&s.conn, "business_name", "Préstamos Aurora").unwrap();
    s.add_capital(CapitalKind::Contribution, 5_000_000, d(2026, 1, 1), "", today()).unwrap();
}

fn client(s: &mut Store, name: &str) -> i64 {
    s.create_client(&ClientInput { full_name: name.into(), ..Default::default() }).unwrap()
}

fn lend(s: &mut Store, client_id: i64) -> i64 {
    let terms = LoanTerms::interest_only(100_000, Rate(100_000), Frequency::Monthly, d(2026, 1, 1));
    s.create_loan(client_id, &terms, "", today()).unwrap()
}

fn reference(s: &Store, loan: i64) -> Option<String> {
    loans::get(&s.conn, loan).unwrap().unwrap().reference
}

fn numbers(s: &Store, id: i64) -> (Option<i64>, Option<i64>) {
    let c = clients::get(&s.conn, id).unwrap().unwrap();
    (c.client_number, c.next_loan_number)
}

fn next_client(s: &Store) -> Option<String> {
    stored::all(&s.conn).unwrap().get(NEXT_CLIENT).cloned()
}

#[test]
fn numbers_clients_from_0100_and_each_clients_loans_from_01() {
    let mut s = Store::in_memory();
    aurora(&mut s);
    let marta = client(&mut s, "Marta Quiroga");
    let jose = client(&mut s, "José Ramírez");
    let a = lend(&mut s, marta);
    let b = lend(&mut s, jose);
    let c = lend(&mut s, marta);
    assert_eq!(reference(&s, a).as_deref(), Some("PA-0100-01"));
    assert_eq!(reference(&s, b).as_deref(), Some("PA-0101-01"));
    let l = loans::get(&s.conn, c).unwrap().unwrap();
    assert_eq!((l.loan_number, l.reference.as_deref()), (Some(2), Some("PA-0100-02")));
    assert_eq!(numbers(&s, marta), (Some(100), Some(3)));
    assert_eq!(numbers(&s, jose), (Some(101), Some(2)));
    assert_eq!(next_client(&s).as_deref(), Some("102"));
}

#[test]
fn leaves_a_gap_when_a_loan_is_deleted_and_keeps_references_when_letters_change() {
    let mut s = Store::in_memory();
    aurora(&mut s);
    let marta = client(&mut s, "Marta Quiroga");
    lend(&mut s, marta);
    let second = lend(&mut s, marta);
    let third = lend(&mut s, marta);
    s.delete_loan(second, "Typed twice").unwrap();
    assert_eq!(reference(&s, third).as_deref(), Some("PA-0100-03"));
    let fourth = lend(&mut s, marta);
    assert_eq!(reference(&s, fourth).as_deref(), Some("PA-0100-04"));
    // A new name gives new letters to new loans only.
    stored::set(&s.conn, "business_name", "Aurora Capital").unwrap();
    let fifth = lend(&mut s, marta);
    assert_eq!(reference(&s, fourth).as_deref(), Some("PA-0100-04"));
    assert_eq!(reference(&s, fifth).as_deref(), Some("AC-0100-05"));
}

/// A book from before references: numbers turned off, clients and loans made
/// in an order that differs from their names.
fn old_book(s: &mut Store) -> (i64, i64, [i64; 4]) {
    aurora(s);
    s.conn.execute("DELETE FROM app_settings WHERE key = ?1", [NEXT_CLIENT]).unwrap();
    let marta = client(s, "Marta Quiroga");
    let jose = client(s, "José Ramírez");
    let l1 = lend(s, marta);
    let l2 = lend(s, jose);
    let l3 = lend(s, marta);
    let l4 = lend(s, marta);
    assert_eq!(reference(s, l1), None, "no numbers before the fill");
    (marta, jose, [l1, l2, l3, l4])
}

#[test]
fn numbers_an_older_book_once_in_todays_order_when_it_opens() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data").join("portfolio.db");
    let (marta, jose, [l1, l2, l3, l4]) = {
        let mut s = Store::open(path.clone()).unwrap();
        old_book(&mut s)
    };
    let s = Store::open(path.clone()).unwrap();
    let snap = s.snapshot().unwrap();
    let today_nos: Vec<String> = [l1, l3, l4, l2].iter().map(|id| snap.loan_no(*id)).collect();
    assert_eq!(today_nos, ["01", "02", "03", "01"]);
    let refs: Vec<_> = [l1, l3, l4, l2].iter().map(|id| reference(&s, *id).unwrap()).collect();
    assert_eq!(refs, ["PA-0100-01", "PA-0100-02", "PA-0100-03", "PA-0101-01"]);
    assert_eq!(numbers(&s, marta), (Some(100), Some(4)));
    assert_eq!(numbers(&s, jose), (Some(101), Some(2)));
    assert_eq!(next_client(&s).as_deref(), Some("102"));

    // Opening it again changes nothing, and new records carry on from there.
    let state = |s: &Store| (stored::all(&s.conn).unwrap(), loans::list(&s.conn).unwrap(), clients::list(&s.conn).unwrap());
    let before = state(&s);
    drop(s);
    let mut s = Store::open(path).unwrap();
    assert_eq!(state(&s), before);
    let elena = client(&mut s, "Elena Castro");
    assert_eq!(numbers(&s, elena), (Some(102), Some(1)));
}

#[test]
fn numbers_around_the_numbers_a_book_already_has() {
    let mut s = Store::in_memory();
    let (marta, jose, [l1, l2, l3, l4]) = old_book(&mut s);
    s.conn.execute("UPDATE clients SET client_number = 105, next_loan_number = 3 WHERE id = ?1", [marta]).unwrap();
    s.conn.execute("UPDATE loans SET loan_number = 1, ref = 'PA-0105-01' WHERE id = ?1", [l1]).unwrap();
    s.conn.execute("UPDATE loans SET loan_number = 2, ref = 'OLD-0105-02' WHERE id = ?1", [l4]).unwrap();
    assert_eq!(number_book(&s.conn).unwrap(), Numbered { clients: 1, loans: 2 });
    let refs: Vec<_> = [l1, l4, l3, l2].iter().map(|id| reference(&s, *id).unwrap()).collect();
    assert_eq!(refs, ["PA-0105-01", "OLD-0105-02", "PA-0105-03", "PA-0106-01"]);
    assert_eq!(numbers(&s, jose).0, Some(106));
    assert_eq!(next_client(&s).as_deref(), Some("107"));
    assert_eq!(number_book(&s.conn).unwrap(), Numbered::default());
}

#[test]
fn never_gives_a_reference_a_loan_already_has_even_one_moved_from_another_client() {
    let mut s = Store::in_memory();
    let (marta, _, [l1, l2, ..]) = old_book(&mut s);
    // Loan l1 once belonged to the client who becomes 0101 and kept its reference.
    s.conn.execute("UPDATE clients SET client_number = 100, next_loan_number = 10 WHERE id = ?1", [marta]).unwrap();
    s.conn.execute("UPDATE loans SET loan_number = 9, ref = 'PA-0101-01' WHERE id = ?1", [l1]).unwrap();
    number_book(&s.conn).unwrap();
    assert_eq!(reference(&s, l2).as_deref(), Some("PA-0101-02"));
}

#[test]
fn a_restored_older_backup_is_numbered_too() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Store::open(dir.path().join("data").join("portfolio.db")).unwrap();
    let (_, _, [l1, ..]) = old_book(&mut s);
    let backup = dir.path().join("old.db");
    database::backup_to(&s.conn, &backup).unwrap();
    s.restore_from(&backup).unwrap();
    assert_eq!(reference(&s, l1).as_deref(), Some("PA-0100-01"));
}

#[test]
fn a_counter_edited_by_hand_out_of_range_starts_over_instead_of_failing() {
    for odd in ["0", "-3", "1000000", "x"] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data").join("portfolio.db");
        let marta = {
            let mut s = Store::open(path.clone()).unwrap();
            let (marta, _, _) = old_book(&mut s);
            stored::set(&s.conn, NEXT_CLIENT, odd).unwrap();
            marta
        };
        let s = Store::open(path).expect(odd);
        assert_eq!(numbers(&s, marta), (Some(100), Some(4)), "{odd}");
        assert_eq!(next_client(&s).as_deref(), Some("102"), "{odd}");
    }
}

#[test]
fn a_loan_is_called_by_its_reference_and_by_its_number_until_it_has_one() {
    let mut s = Store::in_memory();
    let (marta, _, [l1, _, l3, _]) = old_book(&mut s);
    let snap = s.snapshot().unwrap();
    assert_eq!((snap.loan_label(l1), snap.loan_label(l3)), ("#01".to_string(), "#02".to_string()));
    assert_eq!(snap.client_label(marta), None);
    assert_eq!(snap.loan_label(9_999), "—");

    number_book(&s.conn).unwrap();
    let snap = s.snapshot().unwrap();
    assert_eq!(snap.loan_label(l3), "PA-0100-02");
    assert_eq!(snap.client_label(marta).as_deref(), Some("0100"));
    assert!(snap.finds_loan(l3, "0100-02") && snap.finds_loan(l3, "2") && !snap.finds_loan(l3, "1"));
    assert!(snap.finds_client(marta, "100") && !snap.finds_client(marta, "101"));
}

#[test]
fn letters_set_on_this_pc_go_on_new_loans_only() {
    let mut s = Store::in_memory();
    aurora(&mut s);
    let marta = client(&mut s, "Marta Quiroga");
    let first = lend(&mut s, marta);
    assert_eq!(s.snapshot().unwrap().ref_letters, "PA");
    assert_eq!(s.set_ref_letters(" vz ").unwrap(), "VZ");
    let second = lend(&mut s, marta);
    assert_eq!(reference(&s, first).as_deref(), Some("PA-0100-01"));
    assert_eq!(reference(&s, second).as_deref(), Some("VZ-0100-02"));
    assert_eq!(s.snapshot().unwrap().ref_letters, "VZ");
    for bad in ["", "ABCDE", "P-A"] {
        assert!(s.set_ref_letters(bad).is_err(), "{bad}");
    }
    assert_eq!(s.snapshot().unwrap().ref_letters, "VZ");
}

#[test]
fn a_linked_book_changes_its_letters_in_the_cloud_only() {
    let mut s = Store::in_memory();
    crate::sync::replica::apply(&mut s.conn, &crate::sync::replica::tests::snap(crate::sync::replica::tests::book())).unwrap();
    assert!(s.set_ref_letters("VZ").is_err());
}

#[test]
fn a_linked_book_takes_its_numbers_from_the_cloud_only() {
    let mut s = Store::in_memory();
    crate::sync::replica::apply(&mut s.conn, &crate::sync::replica::tests::snap(crate::sync::replica::tests::book())).unwrap();
    assert_eq!(number_book(&s.conn).unwrap(), Numbered::default());
    assert_eq!(numbers(&s, 7), (None, None));
    assert_eq!(next_client(&s), None);
    // A client made offline waits for the cloud's number.
    let rosa = s.conn.execute("INSERT INTO clients (full_name, created_at) VALUES ('Rosa', 'x')", []).map(|_| s.conn.last_insert_rowid());
    assert_eq!(super::numbering::number_new_client(&s.conn, rosa.unwrap()).unwrap(), None);
}

#[test]
fn the_csv_export_carries_client_numbers_and_references_in_the_last_columns() {
    let mut s = Store::in_memory();
    aurora(&mut s);
    let marta = client(&mut s, "Marta Quiroga");
    let loan = lend(&mut s, marta);
    s.record_payment(loan, 10_000, 0, d(2026, 1, 15), "", today()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let files = s.export_csv(dir.path()).unwrap();
    let read = |name: &str| {
        let path =
            files.iter().find(|p| p.file_name().unwrap().to_string_lossy().starts_with(&format!("acervus-finance-{name}-"))).unwrap();
        std::fs::read_to_string(path).unwrap()
    };
    let lines = |name: &str| read(name).lines().map(str::to_string).collect::<Vec<_>>();
    let clients = lines("clients");
    assert!(clients[0].ends_with(",archived_at,client_number"), "{}", clients[0]);
    assert!(clients[1].ends_with(",0100"), "{}", clients[1]);
    let loans = lines("loans");
    assert!(loans[0].ends_with(",notes,loan_number,reference"), "{}", loans[0]);
    assert!(loans[1].ends_with(",1,PA-0100-01"), "{}", loans[1]);
    let payments = lines("payments");
    assert!(payments[0].ends_with(",reversal_reason,loan_reference"), "{}", payments[0]);
    assert!(payments[1].ends_with(",PA-0100-01"), "{}", payments[1]);
}

#[test]
fn messages_saved_with_hash_loan_print_the_reference_once() {
    use super::receipt_text::fill_wa;
    let tags = [("loan", "PA-0128-03".to_string())];
    assert_eq!(fill_wa("loan #{loan} or {loan}", &tags), "loan PA-0128-03 or PA-0128-03");
    let tags = [("loan", "#02".to_string())];
    assert_eq!(fill_wa("loan #{loan}", &tags), "loan #02");
}
