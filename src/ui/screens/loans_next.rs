//! The native Loans list: the web's Loans
//! (Acervus-PWA-app src/screens/loans.tsx). The title with the count, what
//! is left to collect and the day, then search, Open / Overdue / Closed /
//! All, the filter and New loan, then one table: Loan, Client, Next, Lent,
//! Paid back, To pay it off and Status. Identical to the web (owner,
//! 2026-11-27): its search (client name or loan number), its order (by
//! status, newest first), plain column heads and its one empty line.

use gpui_kit::component::input::Input;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::next_parts::{cell, emerald_button, face, num, page_head, tab, table_card, table_head, table_line, tabs_pill};
use crate::app::{LoanFilter, Route, VzApp};
use crate::domain::ledger::{ContractStatus, Delinquency, DisplayStatus};
use crate::domain::portfolio::LoanBook;
use crate::i18n::{count, t};
use crate::services::loan_refs::finds_loan;
use crate::sync::wire::Need;
use crate::tr;
use crate::ui::components::{pill_in, sel, status_color};
use crate::ui::forms::filter::FilterPage;
use crate::ui::kit::Empty;
use crate::ui::theme::{Palette, palette, tabular};
use crate::ui::web_icon::web_icon;

/// Fits a reference such as "ABCD-0128-03".
const LOAN_W: f32 = 104.;
/// The client's name never gets less (P1-12a: at 1024 wide it got 30px).
const CLIENT_MIN: f32 = 160.;
/// The row's 16px sides and the 16px between its cells.
const ROW_PAD: f32 = 16.;

/// Which of the optional columns fit beside the client's name at this
/// content width: Next, then Lent with Paid back (the web's table sizes its
/// columns; ours are fixed, so they show only with room for them).
fn loan_columns(width: f32) -> (bool, bool) {
    // Loan, Client, To pay it off and Status are always there.
    let base = LOAN_W + CLIENT_MIN + 140. + 120. + ROW_PAD * 2. + ROW_PAD * 3.;
    let next = width >= base + 210. + ROW_PAD;
    let lent = next && width >= base + 210. + 130. + 110. + ROW_PAD * 3.;
    (next, lent)
}
/// Below this the web drops the faces too.
const NARROW: f32 = 480.;

/// The web's four tabs over the app's loan filter. The Overview's
/// "needs attention" links open Overdue, as the web's do; a status line
/// (Due soon, Late…) sets a status chip and opens Open, so the chip has
/// loans to match. Paid off and Defaulted both show as Closed; picking
/// Closed stores Paid off.
#[derive(Clone, Copy, PartialEq)]
enum Show {
    Open,
    Overdue,
    Closed,
    All,
}

impl Show {
    fn of(f: LoanFilter, status_chip: bool) -> Self {
        match f {
            LoanFilter::Open => Show::Open,
            LoanFilter::Attention if status_chip => Show::Open,
            LoanFilter::Attention => Show::Overdue,
            LoanFilter::PaidOff | LoanFilter::Defaulted => Show::Closed,
            LoanFilter::All => Show::All,
        }
    }

    fn filter(self) -> LoanFilter {
        match self {
            Show::Open => LoanFilter::Open,
            Show::Overdue => LoanFilter::Attention,
            Show::Closed => LoanFilter::PaidOff,
            Show::All => LoanFilter::All,
        }
    }

    /// The web's rule (`filter` in loans.tsx).
    fn keeps(self, l: &LoanBook, st: DisplayStatus) -> bool {
        match self {
            Show::Open => l.facts.status == ContractStatus::Active,
            Show::Overdue => st == DisplayStatus::Overdue,
            Show::Closed => l.facts.status != ContractStatus::Active,
            Show::All => true,
        }
    }
}

/// One loan's row, worked out once for search, sorting and drawing.
struct Line<'a> {
    book: &'a LoanBook,
    status: DisplayStatus,
    payoff: i64,
    repaid_ppm: i64,
    next_due: Option<chrono::NaiveDate>,
    q: Delinquency,
}

impl VzApp {
    pub(crate) fn render_loans_next(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let (wide, roomy) = loan_columns(self.content_width(window));
        let money = self.settings().money();
        let ds = self.settings().date_style;
        let today = self.today;
        let view = self.view();
        let show = Show::of(self.loan_filter, !self.settings().loans_filter.statuses.is_empty());
        let team = self.manages_collectors();
        let cloud = self.cloud_copy();
        let by = if team {
            self.settings().loans_filter.clone()
        } else {
            crate::services::list_filters::LoansBy { collectors: Vec::new(), ..self.settings().loans_filter.clone() }
        };
        let statuses: Vec<_> = self.snap.book.loans.iter().map(|l| (l, l.display_status(today), l.delinquency(today))).collect();
        let overdue = statuses.iter().filter(|(_, st, _)| *st == DisplayStatus::Overdue).count();

        let needle = self.loan_search.read(cx).value().trim().to_lowercase();
        let mut lines: Vec<Line> = statuses
            .iter()
            .filter(|(l, st, _)| show.keeps(l, *st))
            .filter(|(l, st, q)| {
                let days = if *st == DisplayStatus::Overdue { q.days_overdue } else { 0 };
                let collector = if team { cloud.and_then(|c| c.collector_of(l.client_id)) } else { None };
                let method = self.snap.loan(l.id).map_or("", |x| x.terms.method.key());
                by.passes(
                    &crate::services::list_filters::LoanRow {
                        status: crate::services::list_filters::loan_status_key(*st, days),
                        collector,
                        method,
                        frequency: l.facts.frequency.key(),
                        start: l.facts.start_date,
                    },
                    today,
                )
            })
            .map(|(l, st, q)| {
                let pos = l.position(today);
                Line {
                    book: l,
                    status: *st,
                    payoff: pos.payoff(),
                    repaid_ppm: if l.facts.principal > 0 { pos.principal_paid * 1_000_000 / l.facts.principal } else { 0 },
                    next_due: if l.facts.status == ContractStatus::Active { q.next_due } else { None },
                    q: q.clone(),
                }
            })
            .filter(|x| {
                let reference = self.snap.loan(x.book.id).and_then(|l| l.reference.as_deref());
                web_search(&needle, self.snap.client_name(x.book.client_id), &self.snap.loan_no(x.book.id), reference)
            })
            .collect();
        // The web's order (DISPLAY_ORDER, then the newest loan first); the
        // status enum is declared in that order.
        lines.sort_by(|a, b| a.status.cmp(&b.status).then_with(|| b.book.id.cmp(&a.book.id)));
        let lent_shown = view.amount_lent && roomy;
        let narrow = self.content_width(window) < NARROW;

        let sub = {
            let n = count(lines.len(), "loan", "loans", "préstamo", "préstamos");
            let owed = money.format(lines.iter().map(|x| x.payoff).sum());
            let day = ds.format(today);
            tr!("{n} · {owed} to collect · figures as of {day}", "{n} · {owed} por cobrar · cifras al {day}")
        };
        let header = page_head(&p, t("Loans", "Préstamos"), Some(sub), Vec::new());
        let new_loan = self.can(Need::Loans).then(|| {
            emerald_button(&p, "ln-next-new", Some("plus"), t("New loan", "Nuevo préstamo"), true)
                .on_click(cx.listener(|this, _, w, cx| this.open_loan_form(None, w, cx)))
        });
        let pick = |s: Show| {
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.loan_filter = s.filter();
                cx.notify();
            })
        };
        let tabs = tabs_pill(&p)
            .child(tab(&p, "ln-show-open", t("Open", "Abiertos"), None, show == Show::Open).on_click(pick(Show::Open)))
            .child(tab(&p, "ln-show-late", t("Overdue", "Atrasados"), Some(overdue), show == Show::Overdue).on_click(pick(Show::Overdue)))
            .child(tab(&p, "ln-show-closed", t("Closed", "Cerrados"), None, show == Show::Closed).on_click(pick(Show::Closed)))
            .child(tab(&p, "ln-show-all", t("All", "Todos"), None, show == Show::All).on_click(pick(Show::All)));
        let tools = h_flex()
            .flex_wrap()
            .gap(px(10.))
            .child(search_pill(&p, Input::new(&self.loan_search).appearance(false)))
            .child(tabs)
            .child(self.filter_pill(&p, FilterPage::Loans, cx))
            .child(div().flex_1())
            .children(new_loan);

        let body = if lines.is_empty() {
            Empty::new("loans", t("No loans here.", "No hay préstamos aquí.")).into_any_element()
        } else {
            let head = table_head(&p)
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.muted)
                .child(cell(LOAN_W).child(t("Loan", "Préstamo")))
                .child(div().flex_1().min_w_0().child(t("Client", "Cliente")))
                .when(wide, |d| d.child(cell(210.).child(t("Next", "Próximo"))))
                .when(wide && lent_shown, |d| {
                    d.child(num(130.).child(t("Lent", "Prestado"))).child(cell(110.).child(t("Paid back", "Devuelto")))
                })
                .child(num(140.).child(t("To pay it off", "Para saldarlo")))
                .child(cell(120.).child(t("Status", "Estado")));
            let items = lines.iter().enumerate().map(|(i, x)| {
                let l = x.book;
                let lid = l.id;
                let q = &x.q;
                let name = self.snap.client_name(l.client_id).to_string();
                let late_ink = status_color(&p, DisplayStatus::Overdue, Some(q.days_overdue));
                let next = if x.status == DisplayStatus::Overdue {
                    let (d, amt) = (q.days_overdue, money.format(q.overdue_amount));
                    (tr!("{d} days late · {amt}", "{d} días de atraso · {amt}"), late_ink)
                } else if let Some(d) = x.next_due {
                    (format!("{} · {}", ds.format_short(d, today), money.format(q.next_due_amount)), p.muted)
                } else {
                    let method = self.snap.loan(lid).map_or("", |x| x.terms.method.short_label());
                    (format!("{method} · {}", ds.format(l.facts.start_date)), p.muted)
                };
                let back = x.repaid_ppm.clamp(0, 1_000_000) as f32 / 1_000_000.;
                let row = table_line(&p, ("lnn-row", lid as u64), i == 0)
                    .child(cell(LOAN_W).text_color(p.muted).font_features(tabular()).child(sel(self.snap.loan_label(lid))))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(10.))
                            .when(!narrow, |d| d.child(face(&p, &name)))
                            .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).text_color(p.text).child(sel(name))),
                    )
                    .when(wide, |d| {
                        d.child(cell(210.).whitespace_nowrap().font_features(tabular()).text_color(next.1).child(sel(next.0.clone())))
                    })
                    .when(wide && lent_shown, |d| {
                        d.child(num(130.).child(sel(money.format(l.facts.principal)))).child(cell(110.).child(paid_back(&p, lid, back)))
                    })
                    .child(num(140.).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(sel(money.format(x.payoff))))
                    .child(cell(120.).child(status_word(&p, lid, x.status, q.days_overdue)))
                    .on_click(cx.listener(move |this, _, w, cx| this.open_row(Route::Loan(lid), w, cx)));
                crate::ui::kit::motion::row_in(row, ("lnn-in", lid as u64), i, None)
            });
            v_flex().child(head).children(items).into_any_element()
        };

        v_flex()
            .gap(px(14.))
            .child(header)
            .child(tools)
            .children(self.filter_chips(FilterPage::Loans, cx))
            .child(table_card(&p).child(body))
            .into_any_element()
    }
}

/// The web's paid-back bar (`.paid-back`): a 64px bar and the percent,
/// what it means on hover.
fn paid_back(p: &Palette, id: i64, ratio: f32) -> Stateful<Div> {
    let pct = (ratio * 100.).round() as i64;
    h_flex()
        .id(("lnn-back", id as u64))
        .tooltip(move |w, cx| Tooltip::new(tr!("{pct}% of the capital paid back", "{pct}% del capital devuelto")).build(w, cx))
        .gap(px(8.))
        .text_size(px(12.))
        .text_color(p.muted)
        .font_features(tabular())
        .child(div().w(px(64.)).child(crate::ui::components::filling_bar(
            p,
            ("lnn-bar", id as u64),
            ratio,
            p.pages().paid_back,
            std::time::Duration::ZERO,
        )))
        .child(format!("{pct}%"))
}

/// The status in its colour, what it means on hover (the web's `StatusPill`).
fn status_word(p: &Palette, id: i64, s: DisplayStatus, days: i64) -> Stateful<Div> {
    div()
        .id(("lnn-status", id as u64))
        .tooltip(move |w, cx| Tooltip::new(s.hint()).build(w, cx))
        .child(pill_in(s.label(), status_color(p, s, Some(days))))
}

/// The web's search pill (`.filter-pill`): 36 tall, round, the glass inside.
fn search_pill(p: &Palette, input: Input) -> Div {
    h_flex()
        .flex_1()
        .min_w(px(220.))
        .max_w(px(340.))
        .h(px(36.))
        .px(px(14.))
        .gap(px(8.))
        .rounded_full()
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .child(web_icon("search", p.faint, 15.))
        .child(div().flex_1().min_w_0().ml(px(-8.)).text_size(px(13.)).child(input))
}

/// The web's search: the client's name, the loan's number typed in full
/// ("2", "02" or "#02") or part of its reference (`findsLoan`).
fn web_search(needle: &str, client: &str, loan_no: &str, reference: Option<&str>) -> bool {
    needle.is_empty() || client.to_lowercase().contains(needle) || finds_loan(loan_no, reference, needle)
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn columns_show_only_with_room_for_the_client() {
        // The minimum window, 1280 × 800 at 125%, 1080p at 150%, 1366, 1080p.
        assert_eq!(loan_columns(600.), (false, false));
        assert_eq!(loan_columns(904.), (true, false));
        assert_eq!(loan_columns(1160.), (true, true));
        // Whatever shows, the client keeps at least its minimum.
        for w in (500..2000).step_by(10) {
            let w = w as f32;
            let (next, lent) = loan_columns(w);
            let fixed = LOAN_W
                + 140.
                + 120.
                + ROW_PAD * 5.
                + if next { 210. + ROW_PAD } else { 0. }
                + if lent { 130. + 110. + ROW_PAD * 2. } else { 0. };
            assert!(w - fixed >= CLIENT_MIN || (!next && !lent), "{w}");
        }
    }

    #[test]
    fn the_tabs_follow_the_web_and_the_overview_links() {
        assert!(Show::of(LoanFilter::Open, false) == Show::Open);
        // "Needs attention" opens Overdue; a status line with its chip opens Open.
        assert!(Show::of(LoanFilter::Attention, false) == Show::Overdue);
        assert!(Show::of(LoanFilter::Attention, true) == Show::Open);
        assert!(Show::of(LoanFilter::PaidOff, false) == Show::Closed);
        assert!(Show::of(LoanFilter::Defaulted, false) == Show::Closed);
        assert!(Show::of(LoanFilter::All, false) == Show::All);
        for s in [Show::Open, Show::Overdue, Show::Closed, Show::All] {
            assert!(Show::of(s.filter(), false) == s);
        }
    }

    #[test]
    fn search_is_the_webs_client_name_or_loan_number() {
        let r = Some("PA-0128-02");
        assert!(web_search("", "Alex Rivera", "01", None));
        assert!(web_search("alex", "Alex Rivera", "01", None));
        assert!(web_search("2", "Alex Rivera", "02", None));
        assert!(web_search("#02", "Alex Rivera", "02", None));
        assert!(!web_search("20", "Alex Rivera", "02", None));
        assert!(!web_search("#", "Alex Rivera", "02", None));
        assert!(!web_search("20000", "Alex Rivera", "02", None));
        // Too long to be a number never matches a loan without one.
        assert!(!web_search("123456789012345678901234", "Alex Rivera", "—", None));
        // Its reference, or a piece of it with a digit (V2 slice 4c-2).
        assert!(web_search("pa-0128-02", "Alex Rivera", "02", r));
        assert!(web_search("0128", "Alex Rivera", "02", r));
        assert!(!web_search("pa", "Alex Rivera", "02", r));
    }
}
