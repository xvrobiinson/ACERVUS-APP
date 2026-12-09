//! The sums behind the Overview's six newer cards (Project 02 P2-6b, the
//! web's item 10: `src/lib/due-cards.ts` and `src/lib/office-cards.ts`).
//! Nothing here calculates money: it picks and adds up what the Calendar,
//! each loan's delinquency and payoff, and the recorded payments already
//! hold, for the loans in these books (a collector's hold only their own).

use std::collections::BTreeMap;

use chrono::{Days, NaiveDate};

use super::calendar::{CalendarDay, DueEntry};
use crate::domain::ledger::ContractStatus;
use crate::domain::money::Cents;
use crate::domain::periods::Period;
use crate::domain::portfolio::Book;

/// Due today: what is still unpaid of today's dues, in the Calendar's
/// order, and what is left in all.
pub fn due_rows(today: Option<&CalendarDay>) -> (Vec<DueEntry>, Cents) {
    let rows: Vec<DueEntry> = today.map(|d| d.due.iter().filter(|e| e.left > 0).cloned().collect()).unwrap_or_default();
    let total = rows.iter().map(|e| e.left).sum();
    (rows, total)
}

/// How late a late loan is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Band {
    UpTo30,
    UpTo90,
    Over90,
}

impl Band {
    pub const ALL: [Band; 3] = [Band::UpTo30, Band::UpTo90, Band::Over90];

    fn of(days: i64) -> Band {
        if days <= 30 {
            Band::UpTo30
        } else if days <= 90 {
            Band::UpTo90
        } else {
            Band::Over90
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BandTotal {
    pub band: Band,
    pub loans: usize,
    pub amount: Cents,
}

/// Overdue loans: the late loans (days overdue, amount behind) by how late,
/// 1–30, 31–90 and over 90 days, each with how many and how much; all three
/// always, so the card keeps its shape.
pub fn overdue_bands(late: impl IntoIterator<Item = (i64, Cents)>) -> ([BandTotal; 3], Cents) {
    let mut bands = Band::ALL.map(|band| BandTotal { band, loans: 0, amount: 0 });
    for (days, amount) in late {
        if let Some(b) = bands.iter_mut().find(|b| b.band == Band::of(days)) {
            b.loans += 1;
            b.amount += amount;
        }
    }
    let total = bands.iter().map(|b| b.amount).sum();
    (bands, total)
}

/// Next 7 days: today and the six after it, each with what is still unpaid
/// of its dues, the total, and the busiest day (the earlier of two as busy;
/// none when nothing falls due).
pub fn seven_days(days: &BTreeMap<NaiveDate, CalendarDay>, today: NaiveDate) -> (Vec<(NaiveDate, Cents)>, Cents, Option<NaiveDate>) {
    let week: Vec<(NaiveDate, Cents)> =
        (0..7).map(|i| today + Days::new(i)).map(|d| (d, days.get(&d).map_or(0, |c| c.due.iter().map(|e| e.left).sum()))).collect();
    let total: Cents = week.iter().map(|x| x.1).sum();
    let busiest = week.iter().fold(week[0], |best, x| if x.1 > best.1 { *x } else { best });
    (week, total, (total > 0).then_some(busiest.0))
}

/// What was collected in a run of days: how many payments and how much
/// (capital, interest and fees).
fn collected_in(book: &Book, from: NaiveDate, to: NaiveDate) -> (usize, Cents) {
    let paid = book.loans.iter().flat_map(|l| &l.payments).filter(|p| from <= p.paid_on && p.paid_on <= to);
    paid.fold((0, 0), |(n, sum), p| (n + 1, sum + p.total()))
}

/// Collected this month: every payment dated this month up to today, and
/// the amount over the same stretch of last month (as Interest earned
/// compares, `Period::spans`).
pub fn collected_this_month(book: &Book, today: NaiveDate) -> ((usize, Cents), Cents) {
    let Some((now, before)) = Period::Month.spans(today) else { return ((0, 0), 0) };
    (collected_in(book, now.from, now.to), collected_in(book, before.from, before.to).1)
}

/// How this month compares: "+12.3%" or "−4.0%" of last month's same days;
/// none when nothing came in then.
pub fn change_vs(now: Cents, before: Cents) -> Option<String> {
    if before <= 0 {
        return None;
    }
    let change = crate::domain::money::percent_label(now - before, before)?;
    Some(if now > before { format!("+{change}") } else { change })
}

/// Top balances: the active loans with the most still to pay them off,
/// largest first, as (loan, client, payoff); the Loans list's "To pay it
/// off".
pub fn top_balances(book: &Book, today: NaiveDate, limit: usize) -> Vec<(i64, i64, Cents)> {
    let mut owed: Vec<(i64, i64, Cents)> = book
        .loans
        .iter()
        .filter(|l| l.facts.status == ContractStatus::Active)
        .map(|l| (l.id, l.client_id, l.position(today).payoff()))
        .filter(|x| x.2 > 0)
        .collect();
    // Stable: equal balances keep the books' order.
    owed.sort_by_key(|x| std::cmp::Reverse(x.2));
    owed.truncate(limit);
    owed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ledger::{LoanFacts, PaymentFact};
    use crate::domain::loans::{Frequency, PeriodRate};
    use crate::domain::money::Rate;
    use crate::domain::portfolio::LoanBook;
    use crate::services::calendar::DueState;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn due(loan: i64, left: Cents) -> DueEntry {
        DueEntry { loan_id: loan, client_id: loan * 10, amount: 500, left, state: DueState::Upcoming, interest: false }
    }

    #[test]
    fn due_today_keeps_what_is_still_unpaid() {
        let day = CalendarDay { due: vec![due(1, 500), due(2, 0), due(3, 120)], paid: vec![] };
        let (rows, total) = due_rows(Some(&day));
        assert_eq!(rows.iter().map(|e| e.loan_id).collect::<Vec<_>>(), vec![1, 3]);
        assert_eq!(total, 620);
        assert_eq!(due_rows(None), (vec![], 0));
    }

    #[test]
    fn overdue_loans_fall_in_three_bands() {
        let (bands, total) = overdue_bands([(1, 100), (30, 200), (31, 300), (90, 400), (91, 500)]);
        assert_eq!(bands.map(|b| (b.loans, b.amount)), [(2, 300), (2, 700), (1, 500)]);
        assert_eq!(total, 1500);
        let (none, zero) = overdue_bands([]);
        assert_eq!((none.map(|b| b.loans), zero), ([0, 0, 0], 0));
    }

    #[test]
    fn the_week_names_its_busiest_day() {
        let today = d("2026-12-09");
        let mut days = BTreeMap::new();
        days.insert(today + Days::new(2), CalendarDay { due: vec![due(1, 300)], paid: vec![] });
        days.insert(today + Days::new(5), CalendarDay { due: vec![due(2, 300)], paid: vec![] });
        days.insert(today + Days::new(9), CalendarDay { due: vec![due(3, 900)], paid: vec![] });
        let (week, total, busiest) = seven_days(&days, today);
        assert_eq!(week.len(), 7);
        assert_eq!((week[0].0, week[6].0), (today, today + Days::new(6)));
        assert_eq!(total, 600, "the ninth day is past the week");
        assert_eq!(busiest, Some(today + Days::new(2)), "the earlier of two as busy");
        assert_eq!(seven_days(&BTreeMap::new(), today).2, None);
    }

    fn loan(id: i64, principal: Cents, status: ContractStatus, paid: &[(&str, Cents)]) -> LoanBook {
        LoanBook {
            id,
            client_id: id * 10,
            facts: LoanFacts {
                principal,
                rate: PeriodRate::new(Rate(100_000), Frequency::Monthly, Frequency::Monthly),
                frequency: Frequency::Monthly,
                start_date: d("2026-09-01"),
                status,
                closed_on: None,
            },
            payments: paid.iter().map(|(on, x)| PaymentFact { paid_on: d(on), principal: *x, interest: 0, fee: 0 }).collect(),
            plan: None,
            reinvest: Vec::new(),
        }
    }

    fn book(loans: Vec<LoanBook>) -> Book {
        Book { loans, capital: Vec::new(), entries: Vec::new() }
    }

    /// This month up to today against the same days of last month.
    #[test]
    fn collected_compares_with_the_same_days_last_month() {
        let b = book(vec![
            loan(1, 100_000, ContractStatus::Active, &[("2026-12-01", 1_000), ("2026-12-09", 2_000), ("2026-12-10", 9_000)]),
            loan(2, 100_000, ContractStatus::PaidOff, &[("2026-11-05", 4_000), ("2026-11-20", 7_000)]),
        ]);
        assert_eq!(collected_this_month(&b, d("2026-12-09")), ((2, 3_000), 4_000));
    }

    #[test]
    fn the_change_says_its_sign() {
        assert_eq!(change_vs(12_000, 10_000).as_deref(), Some("+20.0%"));
        assert_eq!(change_vs(9_500, 10_000).as_deref(), Some("\u{2212}5.0%"));
        assert_eq!(change_vs(10_000, 10_000).as_deref(), Some("0.0%"));
        assert_eq!(change_vs(5_000, 0), None);
    }

    /// Active loans only, largest first, as many as asked.
    #[test]
    fn top_balances_are_the_largest_active_ones() {
        let today = d("2026-09-01");
        let b = book(vec![
            loan(1, 50_000, ContractStatus::Active, &[]),
            loan(2, 90_000, ContractStatus::Active, &[]),
            loan(3, 99_000, ContractStatus::Defaulted, &[]),
            loan(4, 70_000, ContractStatus::Active, &[]),
        ]);
        let top = top_balances(&b, today, 2);
        assert_eq!(top.iter().map(|x| x.0).collect::<Vec<_>>(), vec![2, 4]);
        assert_eq!(top[0], (2, 20, b.loans[1].position(today).payoff()));
    }
}
