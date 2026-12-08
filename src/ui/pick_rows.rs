//! The rows of the loan, installment and client pickers (Visual Evolution
//! P1-7a, the owner's pick 1A, 2026-12-07; the web's `src/lib/pick-rows.ts`,
//! item 6): two lines each, the name on top with any amount on the right,
//! and under it the reference or number with the status in words. Only how
//! each choice reads changes; the same facts as before, nothing about any loan.

use chrono::NaiveDate;

use crate::domain::ledger::Delinquency;
use crate::domain::money::Cents;
use crate::i18n::t;
use crate::tr;
use crate::ui::kit::{PickRow, PickTone};

/// How amounts and days read in this business.
pub struct Words<'a> {
    pub money: &'a dyn Fn(Cents) -> String,
    pub day: &'a dyn Fn(NaiveDate) -> String,
}

fn late(days: i64) -> (String, PickTone) {
    let words = if days == 1 { t("1 day late", "1 día de atraso").to_string() } else { tr!("{days} days late", "{days} días de atraso") };
    (words, PickTone::Late)
}

/// Due today or already due (amber), or, for a day still to come, `later`.
fn due_status(due: NaiveDate, today: NaiveDate, w: &Words, later: impl FnOnce(NaiveDate) -> String) -> (String, PickTone) {
    if due == today {
        return (t("Due today", "Vence hoy").to_string(), PickTone::Today);
    }
    if due < today {
        let day = (w.day)(due);
        return (tr!("Due {day}", "Vence {day}"), PickTone::Today);
    }
    (later(due), PickTone::Plain)
}

/// A loan in Record payment: its client, what pays it off, its reference and
/// how it stands.
pub fn loan_row(client: &str, reference: &str, payoff: Cents, d: &Delinquency, today: NaiveDate, w: &Words) -> PickRow {
    let status = if d.overdue_amount > 0 {
        Some(late(d.days_overdue.max(1)))
    } else {
        d.next_due.map(|next| {
            due_status(next, today, w, |next| {
                let day = (w.day)(next);
                tr!("Next {day}", "Próximo {day}")
            })
        })
    };
    PickRow::new(client.to_string()).amount((w.money)(payoff)).detail(reference.to_string()).status(status)
}

/// An open installment: its number and due day, what it still owes, and
/// whether it is late.
pub fn installment_row(seq: u32, due: NaiveDate, owes: Cents, today: NaiveDate, w: &Words) -> PickRow {
    let status = if due < today {
        late((today - due).num_days())
    } else {
        due_status(due, today, w, |_| t("Not due yet", "Aún no vence").to_string())
    };
    PickRow::new(format!("#{seq} · {}", (w.day)(due))).amount((w.money)(owes)).status(Some(status))
}

/// A client's number and open loans, as on the client's page.
pub fn client_line(number: Option<String>, open: usize) -> String {
    match (number, open) {
        (Some(no), 1) => tr!("Client #{no} · 1 open loan", "Cliente #{no} · 1 préstamo abierto"),
        (Some(no), n) => tr!("Client #{no} · {n} open loans", "Cliente #{no} · {n} préstamos abiertos"),
        (None, 1) => t("1 open loan", "1 préstamo abierto").to_string(),
        (None, n_open) => tr!("{n_open} open loans", "{n_open} préstamos abiertos"),
    }
}

/// A client in New loan: the name, then their number and open loans. The
/// web falls back to the record number; a client here has a number once the
/// book is numbered (always on a cloud business), else only the open loans
/// show.
pub fn client_row(name: &str, number: Option<String>, open: usize) -> PickRow {
    PickRow::new(name.to_string()).detail(client_line(number, open))
}

/// How many clients a person collects from.
pub fn clients_count(n: usize) -> String {
    if n == 1 { t("1 client", "1 cliente").to_string() } else { tr!("{n} clients", "{n} clientes") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn words<T>(f: impl FnOnce(&Words) -> T) -> T {
        let money = |c: Cents| format!("${}.{:02}", c / 100, c % 100);
        let day = |x: NaiveDate| x.format("%b %-d").to_string();
        f(&Words { money: &money, day: &day })
    }

    #[test]
    fn the_loan_rows_say_how_each_loan_stands() {
        let today = d("2026-12-07");
        let behind = Delinquency { overdue_amount: 500, days_overdue: 29, ..Default::default() };
        let row = words(|w| loan_row("Daniel Okafor", "PA-0101-01", 945_000, &behind, today, w));
        assert_eq!(row.title.as_ref(), "Daniel Okafor");
        assert_eq!(row.amount.as_deref(), Some("$9450.00"));
        assert_eq!(row.detail.as_deref(), Some("PA-0101-01"));
        assert_eq!(row.status, Some(("29 days late".into(), PickTone::Late)));

        let one = Delinquency { overdue_amount: 1, days_overdue: 0, ..Default::default() };
        let row = words(|w| loan_row("A", "PA-1", 1, &one, today, w));
        assert_eq!(row.status, Some(("1 day late".into(), PickTone::Late)), "never 0 days late");

        let due = Delinquency { next_due: Some(today), ..Default::default() };
        assert_eq!(words(|w| loan_row("A", "PA-1", 1, &due, today, w)).status, Some(("Due today".into(), PickTone::Today)));
        let next = Delinquency { next_due: Some(d("2026-12-12")), ..Default::default() };
        assert_eq!(words(|w| loan_row("A", "PA-1", 1, &next, today, w)).status, Some(("Next Dec 12".into(), PickTone::Plain)));
        let none = Delinquency::default();
        assert_eq!(words(|w| loan_row("A", "PA-1", 1, &none, today, w)).status, None, "a loan with nothing due says nothing");
    }

    #[test]
    fn the_installment_rows_count_the_days_late() {
        let today = d("2026-12-07");
        let row = words(|w| installment_row(3, d("2026-12-04"), 140_000, today, w));
        assert_eq!(row.title.as_ref(), "#3 · Dec 4");
        assert_eq!(row.amount.as_deref(), Some("$1400.00"));
        assert_eq!(row.status, Some(("3 days late".into(), PickTone::Late)));
        let row = words(|w| installment_row(4, today, 1, today, w));
        assert_eq!(row.status, Some(("Due today".into(), PickTone::Today)));
        let row = words(|w| installment_row(5, d("2026-12-14"), 1, today, w));
        assert_eq!(row.status, Some(("Not due yet".into(), PickTone::Plain)));
    }

    #[test]
    fn the_client_rows_give_the_number_and_open_loans() {
        assert_eq!(client_row("Grace", Some("0104".into()), 2).detail.as_deref(), Some("Client #0104 · 2 open loans"));
        assert_eq!(client_row("Grace", Some("0104".into()), 1).detail.as_deref(), Some("Client #0104 · 1 open loan"));
        assert_eq!(client_row("Grace", None, 0).detail.as_deref(), Some("0 open loans"));
        assert_eq!(clients_count(1), "1 client");
        assert_eq!(clients_count(4), "4 clients");
    }
}
