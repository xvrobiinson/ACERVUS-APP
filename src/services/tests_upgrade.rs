//! Updating from 0.16.2 (B3 W13): a linked business's books, made by 0.16.x
//! (schema 10), open in this version with every record, every queued change
//! and every refusal as they were. Queued changes keep their operation ids
//! and arguments: none is taken for sent, none gains a restore counter.
//!
//! 0.16.x kept no mark for a change on its way, and "Update now" closes it
//! without waiting. A waiting change the cloud can't recognise when it comes
//! again (a new loan, capital, a balance adjustment: no operation id, no
//! record version) may already be in the cloud, so it is kept for a person,
//! as B1 does for a lost answer. Every other one waits as it was.

use std::collections::BTreeMap;

use serde_json::json;

use super::*;
use crate::database::repositories::clients::ClientInput;
use crate::domain::installments::Instruction;
use crate::domain::portfolio::{Account, EntryKind};
use crate::services::picture::PhotoChange;
use crate::sync::change::{Change as CloudChange, Op};
use crate::sync::outbox::{self, Outcome};
use crate::sync::replica::tests::{book, snap};

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 3, 10).unwrap()
}

/// Every column of every table, as text, by table: what an update must keep.
fn contents(conn: &Connection, columns: &BTreeMap<String, Vec<String>>) -> BTreeMap<String, Vec<String>> {
    columns
        .iter()
        .map(|(table, cols)| {
            let list = cols.iter().map(|c| format!("quote(\"{c}\")")).collect::<Vec<_>>().join(" || '|' || ");
            let mut st = conn.prepare(&format!("SELECT {list} FROM \"{table}\" ORDER BY rowid")).unwrap();
            let rows = st.query_map([], |r| r.get::<_, String>(0)).unwrap().map(Result::unwrap).collect();
            (table.clone(), rows)
        })
        .collect()
}

fn columns(conn: &Connection) -> BTreeMap<String, Vec<String>> {
    let mut st = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name != 'schema_migrations'")
        .unwrap();
    let tables: Vec<String> = st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    tables
        .into_iter()
        .map(|t| {
            let mut st = conn.prepare(&format!("SELECT name FROM pragma_table_info('{t}') ORDER BY cid")).unwrap();
            let cols = st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
            (t, cols)
        })
        .collect()
}

/// Books as 0.16.2 leaves them: a copy from the cloud, with `queue`'s
/// changes on top, in 0.16's schema (10). Returns their figures, read
/// before the columns 0.16 lacks go (this version reads every payment
/// with its chosen split and every loan reference, which 0.16's file has
/// no columns for).
fn made_by_0_16(path: &Path, queue: impl FnOnce(&mut Store)) -> crate::domain::portfolio::Balances {
    let mut s = Store::open(path.to_path_buf()).unwrap();
    s.apply_cloud(&snap(book())).unwrap();
    queue(&mut s);
    let figures = s.snapshot().unwrap().book.balances_on(today());
    // What 0.16.2's schema lacks.
    s.conn()
        .execute_batch(
            "ALTER TABLE sync_state DROP COLUMN restore_epoch;
             ALTER TABLE outbox DROP COLUMN sent_at;
             ALTER TABLE clients DROP COLUMN client_number;
             ALTER TABLE clients DROP COLUMN next_loan_number;
             ALTER TABLE loans DROP COLUMN loan_number;
             ALTER TABLE loans DROP COLUMN \"ref\";
             ALTER TABLE payments DROP COLUMN split_choice;
             DELETE FROM schema_migrations WHERE version > 10;",
        )
        .unwrap();
    assert_eq!(crate::database::schema_version(s.conn()).unwrap(), 10);
    figures
}

#[test]
fn books_from_0_16_keep_every_record_and_queued_change() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data").join("biz1.db");
    // Two changes waiting to be sent, one waiting behind them, one refused.
    let figures_before = made_by_0_16(&path, |s| {
        let client =
            CloudChange::NewClient { input: ClientInput { full_name: "Nuevo".into(), ..Default::default() }, photo: PhotoChange::Keep };
        let payment = CloudChange::NewPayment {
            loan_id: 3,
            amount: 10_000,
            fee: 0,
            on: today(),
            notes: String::new(),
            instruction: Some(Instruction::Auto),
            paid_with: None,
        };
        let expense = CloudChange::NewEntry {
            kind: EntryKind::Expense,
            account: Account::Interest,
            amount: 500,
            on: today(),
            description: "Papel".into(),
        };
        let archive = CloudChange::ArchiveClient { id: 7, archived: true };
        for change in [&client, &payment, &expense, &archive] {
            s.save(change, today()).unwrap();
        }
        let refused = s.outbox_waiting().unwrap().remove(2);
        s.outbox_finish(&refused, &Outcome::Refused(json!({ "code": "insufficient_cash", "available": 0 }))).unwrap();
    });
    let old = Connection::open(&path).unwrap();
    let before_columns = columns(&old);
    assert_eq!(before_columns["outbox"], ["id", "op_id", "kind", "args", "created_at", "refused_at", "error"], "the outbox as 0.16 has it");
    let before = contents(&old, &before_columns);
    for table in ["clients", "loans", "payments", "capital_transactions", "cash_entries", "outbox", "sync_state"] {
        assert!(!before[table].is_empty(), "{table} has rows to keep");
    }
    let waiting_before = Store { conn: old, path: path.clone() }.outbox_waiting().unwrap();
    assert_eq!(waiting_before.len(), 3);

    // This version opens them.
    let mut s = Store::open(path).unwrap();
    assert_eq!(crate::database::schema_version(s.conn()).unwrap(), crate::database::SCHEMA_VERSION);
    assert_eq!(contents(s.conn(), &before_columns), before, "every record, queued change and refusal, column by column");
    assert_eq!(s.snapshot().unwrap().book.balances_on(today()), figures_before, "the figures are the same");
    let waiting = s.outbox_waiting().unwrap();
    assert_eq!(waiting, waiting_before, "same operation ids and arguments");
    assert!(waiting.iter().all(|q| q.op.args.get("seenEpoch").is_none()), "queued by 0.16.x: no counter");
    assert!(!s.outbox_recover().unwrap(), "none is taken for sent");
    assert_eq!(s.outbox_refused().unwrap().len(), 1, "the refusal stays for a person");

    // The first copy after the update brings the counter: queued changes
    // stay as they were; new ones carry it.
    let mut b = book();
    b["business"]["restoreEpoch"] = json!(0.0);
    s.apply_cloud(&snap(b)).unwrap();
    assert_eq!(s.outbox_waiting().unwrap(), waiting_before);
    let (_, q) = s
        .save(
            &CloudChange::NewClient { input: ClientInput { full_name: "Otro".into(), ..Default::default() }, photo: PhotoChange::Keep },
            today(),
        )
        .unwrap();
    assert_eq!(q.unwrap().op.args["seenEpoch"], json!(0));
}

#[test]
fn a_change_the_cloud_cant_recognise_again_is_kept_for_review_after_updating_from_0_16() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data").join("biz1.db");
    let queue = |s: &Store, mutation: &'static str, args: serde_json::Value| outbox::push(s.conn(), Op { mutation, args }).unwrap();
    let mut made = Vec::new();
    made_by_0_16(&path, |s| {
        made = vec![
            // The cloud recognises these when they come again: they wait.
            queue(s, "clients:create", json!({ "fullName": "Nuevo" })),
            queue(s, "loans:markDefaulted", json!({ "loanId": "l3", "expectedVersion": 5, "on": "2026-03-10", "note": "" })),
            queue(s, "money:addEntry", json!({ "kind": "transfer", "account": "interest", "amount": 100 })),
            // These it can't: kept for a person.
            queue(s, "loans:create", json!({ "clientId": "c7", "addCapital": 5_000 })),
            queue(s, "money:addCapital", json!({ "kind": "contribution", "amount": 5_000 })),
            queue(s, "money:adjustBalances", json!({ "capital": 1, "interest": 2 })),
        ];
        // Refused already: keeps its own reason.
        let refused = queue(s, "loans:create", json!({ "clientId": "c9" }));
        outbox::finish(s.conn(), &refused, &Outcome::Refused(json!({ "code": "insufficient_cash", "available": 0 }))).unwrap();
        made.push(refused);
    });

    let mut s = Store::open(path.clone()).unwrap();
    assert_eq!(s.outbox_waiting().unwrap(), made[..3], "same ids and arguments, still waiting");
    let kept: Vec<_> = s.outbox_refused().unwrap().into_iter().map(|r| (r.op_id, r.op.args, r.error)).collect();
    let unknown = json!({ "code": "unknown" });
    let expected: Vec<_> = made[3..6]
        .iter()
        .map(|q| (q.op_id.clone(), q.op.args.clone(), unknown.clone()))
        .chain([(made[6].op_id.clone(), made[6].op.args.clone(), json!({ "code": "insufficient_cash", "available": 0 }))])
        .collect();
    assert_eq!(kept, expected, "kept for review with their ids and arguments");
    let unmarked: i64 = s.conn().query_row("SELECT COUNT(*) FROM outbox WHERE sent_at IS NOT NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(unmarked, 0);
    assert!(!s.outbox_recover().unwrap());

    // A person sends one again: as it was, same operation id.
    s.outbox_retry(&made[3].op_id, None).unwrap();
    assert_eq!(s.outbox_waiting().unwrap().last(), Some(&made[3]));

    // Once only: books this version made keep their unsent changes waiting.
    let later = queue(&s, "money:addCapital", json!({ "kind": "withdrawal", "amount": 1 }));
    drop(s);
    let s = Store::open(path).unwrap();
    assert_eq!(s.outbox_waiting().unwrap().last(), Some(&later));
    assert_eq!(s.outbox_refused().unwrap().len(), 3);
}
