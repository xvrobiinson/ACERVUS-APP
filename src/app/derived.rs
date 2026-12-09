//! Figures worked out from the books, kept until the books or the date
//! change. Screens redraw on every animation frame and every mouse move
//! over a chart; without this each redraw would work out the totals and the
//! whole growth history again.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use std::collections::BTreeMap;

use chrono::NaiveDate;

use super::{SyncStatus, VzApp};
use crate::domain::portfolio::{HistoryPoint, Summary};
use crate::services::calendar::CalendarDay;
use crate::services::settings::ChartRange;

#[derive(Default)]
pub(crate) struct Derived {
    /// Which books and day these were worked out for.
    key: Cell<Option<(usize, NaiveDate)>>,
    summary: RefCell<Option<Rc<Summary>>>,
    history: RefCell<Vec<(ChartRange, Rc<Vec<HistoryPoint>>)>>,
    /// The sync status, read once per frame (it asks the database).
    sync: Cell<Option<Option<SyncStatus>>>,
    /// The Overview's lists, worked out once per
    /// books and day, not on every animation frame.
    late: RefCell<Option<Rc<Vec<LateLoan>>>>,
    week: RefCell<Option<Rc<Vec<DueSoon>>>>,
    next_due: RefCell<Option<Option<(NaiveDate, i64, crate::domain::money::Cents)>>>,
    /// The Calendar's next seven days, today first (Due today, Next 7 days).
    seven: RefCell<Option<Rc<BTreeMap<NaiveDate, CalendarDay>>>>,
    /// The largest balances to pay off (Top balances), up to ten.
    top: RefCell<Option<Rc<Vec<Owed>>>>,
}

/// What falls due soon: (day, amount, client).
pub(crate) type DueSoon = (NaiveDate, crate::domain::money::Cents, i64);

/// A loan still owed: (loan, client, what pays it off).
pub(crate) type Owed = (i64, i64, crate::domain::money::Cents);

/// A late loan: (loan, client, overdue amount, days overdue).
pub(crate) type LateLoan = (i64, i64, crate::domain::money::Cents, i64);

impl VzApp {
    /// Forgets what was worked out when the books or the day changed.
    fn derived_fresh(&self) -> &Derived {
        let key = (Rc::as_ptr(&self.snap) as usize, self.today);
        let d = &self.derived;
        if d.key.get() != Some(key) {
            d.key.set(Some(key));
            d.summary.borrow_mut().take();
            d.history.borrow_mut().clear();
            d.late.borrow_mut().take();
            d.week.borrow_mut().take();
            d.next_due.borrow_mut().take();
            d.seven.borrow_mut().take();
            d.top.borrow_mut().take();
        }
        d
    }

    /// Late loans, oldest first.
    pub(crate) fn late_loans(&self) -> Rc<Vec<LateLoan>> {
        use crate::domain::ledger::DisplayStatus;
        let d = self.derived_fresh();
        d.late
            .borrow_mut()
            .get_or_insert_with(|| {
                let today = self.today;
                let mut late: Vec<LateLoan> = self
                    .snap
                    .book
                    .loans
                    .iter()
                    .filter(|l| l.display_status(today) == DisplayStatus::Overdue)
                    .map(|l| {
                        let q = l.delinquency(today);
                        (l.id, l.client_id, q.overdue_amount, q.days_overdue)
                    })
                    .collect();
                late.sort_by_key(|x| std::cmp::Reverse(x.3));
                Rc::new(late)
            })
            .clone()
    }

    /// What falls due in the next 7 days on loans still taking payments,
    /// soonest first: (day, amount, client).
    pub(crate) fn due_this_week(&self) -> Rc<Vec<DueSoon>> {
        use crate::domain::ledger::DisplayStatus;
        let d = self.derived_fresh();
        d.week
            .borrow_mut()
            .get_or_insert_with(|| {
                let today = self.today;
                let end = today + chrono::Days::new(7);
                let mut week = Vec::new();
                for l in &self.snap.book.loans {
                    let q = l.delinquency(today);
                    if matches!(l.display_status(today), DisplayStatus::Active | DisplayStatus::DueToday | DisplayStatus::DueSoon)
                        && let Some(day) = q.next_due.filter(|x| *x >= today && *x <= end)
                    {
                        week.push((day, q.next_due_amount, l.client_id));
                    }
                }
                week.sort();
                Rc::new(week)
            })
            .clone()
    }

    /// The Calendar's days from today to six days on.
    pub(crate) fn next_seven_days(&self) -> Rc<BTreeMap<NaiveDate, CalendarDay>> {
        let d = self.derived_fresh();
        d.seven
            .borrow_mut()
            .get_or_insert_with(|| {
                let today = self.today;
                Rc::new(crate::services::calendar::days(&self.snap, today, today + chrono::Days::new(6), today))
            })
            .clone()
    }

    /// The active loans with the most still to pay them off, up to ten:
    /// (loan, client, payoff).
    pub(crate) fn top_balances(&self) -> Rc<Vec<Owed>> {
        let d = self.derived_fresh();
        d.top
            .borrow_mut()
            .get_or_insert_with(|| Rc::new(crate::services::more_cards::top_balances(&self.snap.book, self.today, 10)))
            .clone()
    }

    /// The first day in the next 120 with something still unpaid: (day,
    /// client, what is left).
    pub(crate) fn next_due(&self) -> Option<(NaiveDate, i64, crate::domain::money::Cents)> {
        use crate::services::calendar::{DueState, days};
        let d = self.derived_fresh();
        *d.next_due.borrow_mut().get_or_insert_with(|| {
            let today = self.today;
            days(&self.snap, today, today + chrono::Days::new(120), today)
                .iter()
                .find_map(|(day, c)| c.due.iter().find(|e| e.state != DueState::Paid && e.left > 0).map(|e| (*day, e.client_id, e.left)))
        })
    }

    /// Today's totals.
    pub(crate) fn summary_now(&self) -> Rc<Summary> {
        let d = self.derived_fresh();
        d.summary.borrow_mut().get_or_insert_with(|| Rc::new(self.snap.book.summary(self.today))).clone()
    }

    /// The growth chart's points for a range.
    pub(crate) fn chart_points(&self, range: ChartRange) -> Rc<Vec<HistoryPoint>> {
        let d = self.derived_fresh();
        if let Some((_, pts)) = d.history.borrow().iter().find(|(r, _)| *r == range) {
            return pts.clone();
        }
        let pts = Rc::new(match self.snap.book.first_activity() {
            None => Vec::new(),
            Some(first) => {
                let from = match range.months() {
                    Some(m) => self.today.checked_sub_months(chrono::Months::new(m)).unwrap_or(self.today).max(first),
                    None => first,
                };
                self.snap.book.history(from.min(self.today), self.today)
            }
        });
        d.history.borrow_mut().push((range, pts.clone()));
        pts
    }

    /// The sync status for this frame.
    pub(crate) fn sync_status(&self) -> Option<SyncStatus> {
        if let Some(s) = self.derived.sync.get() {
            return s;
        }
        let s = self.read_sync_status();
        self.derived.sync.set(Some(s));
        s
    }

    /// A new frame: the sync status is read again.
    pub(crate) fn begin_frame(&self) {
        self.derived.sync.set(None);
    }
}
