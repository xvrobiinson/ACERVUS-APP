//! The Overview's six newer cards (Project 02 P2-6b; the web's item 10,
//! `due-today-card.tsx`, `overdue-card.tsx`, `next-days-card.tsx`,
//! `collected-card.tsx`, `cash-card.tsx`, `top-balances-card.tsx`) and
//! Sticky Notes (P2-7, its note kept by `app::sticky_note`). They start
//! hidden and come from the library. Each of the six opens its section
//! (`overview_next::card_opens`); the loans listed open themselves. The sums
//! are `services::more_cards`; nothing here works money out.

use chrono::Datelike as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::Textarea;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use super::overview_next::{card_head, chip, weekday_short};
use crate::app::VzApp;
use crate::domain::money::Cents;
use crate::i18n::t;
use crate::services::more_cards::{Band, change_vs, collected_this_month, due_rows, overdue_bands, seven_days};
use crate::services::overview_layout::Size;
use crate::tr;
use crate::ui::components::sel;
use crate::ui::kit::{Card, Empty};
use crate::ui::theme::{Palette, Typeset as _, tabular, text};

/// How many loans a list shows: four (Due today) or five (Top balances) at
/// Medium, ten at Large (the plan's table).
fn shown(size: Size, medium: usize) -> usize {
    if size == Size::L { 10 } else { medium }
}

/// "1 loan" / "3 loans" and the like.
fn counted(n: usize, one: &'static str, many: String) -> String {
    if n == 1 { one.to_string() } else { many }
}

/// The card's name, with a count after it when there is one.
fn title(p: &Palette, label: &'static str, count: Option<usize>) -> Div {
    h_flex().gap(px(8.)).child(div().typeset(text::HEADING).text_color(p.text).child(label)).children(count.map(|n| chip(p, n, false)))
}

/// A big amount with a line under it (the web's `.ov-big`); red when it is
/// money behind. It never truncates.
fn big(p: &Palette, amount: String, under: String, behind: bool) -> Div {
    v_flex()
        .px(px(20.))
        .gap(px(4.))
        .child(
            div()
                .typeset(text::DISPLAY)
                .font_features(tabular())
                .whitespace_nowrap()
                .text_color(if behind { p.negative } else { p.text })
                .child(sel(amount)),
        )
        .child(div().typeset(text::CAPTION).text_color(p.muted).child(sel(under)))
}

/// A small line at the card's foot.
fn foot(p: &Palette, words: String) -> Div {
    div().mx(px(20.)).pt(px(10.)).pb(px(16.)).typeset(text::CAPTION).text_color(p.muted).child(sel(words))
}

/// The card around a head and a body, the body's foot kept at the bottom.
fn frame(head: Div, body: impl IntoElement, under: Option<Div>) -> AnyElement {
    Card::new()
        .flex_1()
        .child(v_flex().h_full().child(head).child(body).child(div().flex_1()).children(under).pb(px(4.)))
        .into_any_element()
}

impl VzApp {
    /// Due today: who still pays today and how much, from the Calendar. Small
    /// keeps the total; Medium lists four payments, Large ten.
    pub(super) fn due_today_card(&self, p: &Palette, size: Size, cx: &mut Context<Self>) -> AnyElement {
        let days = self.next_seven_days();
        let (rows, total) = due_rows(days.get(&self.today));
        let head = card_head(p, title(p, t("Due today", "Vence hoy"), (!rows.is_empty()).then_some(rows.len())), None);
        if rows.is_empty() {
            return frame(head, Empty::new("check", t("Nothing falls due today.", "Nada vence hoy.")).into_any_element(), None);
        }
        let money = self.settings().money();
        let figure = big(p, money.format(total), t("still to collect today", "por cobrar hoy").to_string(), false);
        if size == Size::S {
            return frame(head, figure.pb(px(16.)), None);
        }
        let n = shown(size, 4);
        let list = v_flex().px(px(12.)).pt(px(12.)).gap(px(6.)).children(
            rows.iter()
                .take(n)
                .enumerate()
                .map(|(i, e)| self.loan_row(p, ("ov-due", i as u64), e.loan_id, self.snap.loan_label(e.loan_id), e.left, cx)),
        );
        let more = rows.len().saturating_sub(n);
        let under = (more > 0).then(|| {
            foot(
                p,
                counted(
                    more,
                    t("1 more payment due", "1 pago más por cobrar"),
                    tr!("{more} more payments due", "{more} pagos más por cobrar"),
                ),
            )
        });
        frame(head, v_flex().child(figure).child(list), under)
    }

    /// Overdue loans: what is behind in all, and the late loans by how late.
    pub(super) fn overdue_card(&self, p: &Palette) -> AnyElement {
        let late = self.late_loans();
        let (bands, total) = overdue_bands(late.iter().map(|&(_, _, amount, days)| (days, amount)));
        let head = card_head(p, title(p, t("Overdue loans", "Préstamos atrasados"), None), None);
        if total == 0 {
            return frame(head, Empty::new("check", t("Nothing is late today.", "Nada está atrasado hoy.")).into_any_element(), None);
        }
        let money = self.settings().money();
        let lines = bands.iter().map(|b| {
            let name = match b.band {
                Band::UpTo30 => t("1–30 days", "1–30 días"),
                Band::UpTo90 => t("31–90 days", "31–90 días"),
                Band::Over90 => t("Over 90 days", "Más de 90 días"),
            };
            let n = b.loans;
            let ink = if n == 0 { p.muted } else { p.text };
            h_flex()
                .gap(px(10.))
                .py(px(6.))
                .child(v_flex().flex_1().min_w_0().child(div().typeset(text::BODY).text_color(ink).child(name)).child(
                    div().typeset(text::CAPTION).text_color(p.muted).child(counted(
                        n,
                        t("1 loan", "1 préstamo"),
                        tr!("{n} loans", "{n} préstamos"),
                    )),
                ))
                .child(div().flex_none().typeset(text::BODY).font_features(tabular()).text_color(ink).child(sel(money.format(b.amount))))
        });
        let body = v_flex()
            .child(big(p, money.format(total), t("behind in all", "atrasado en total").to_string(), true))
            .child(v_flex().px(px(20.)).pt(px(10.)).pb(px(12.)).children(lines));
        frame(head, body, None)
    }

    /// Next 7 days: one bar a day for what is still to collect, today's in
    /// the accent, and the total with the busiest day.
    pub(super) fn next_days_card(&self, p: &Palette) -> AnyElement {
        let days = self.next_seven_days();
        let (week, total, busiest) = seven_days(&days, self.today);
        let head = card_head(p, title(p, t("Next 7 days", "Próximos 7 días"), None), None);
        let top = week.iter().map(|x| x.1).max().unwrap_or(0).max(1);
        let bars = h_flex().px(px(20.)).pt(px(6.)).gap(px(8.)).items_end().children(week.iter().enumerate().map(|(i, &(day, left))| {
            let share = (left as f32 / top as f32).max(0.03);
            let color = if i == 0 { p.accent } else { p.border };
            v_flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(px(6.))
                .child(v_flex().h(px(96.)).w_full().justify_end().child(div().w_full().h(relative(share)).rounded(px(6.)).bg(color)))
                .child(div().typeset(text::CAPTION).text_color(if i == 0 { p.text } else { p.muted }).child(weekday_short(day.weekday())))
        }));
        let money = self.settings().money();
        let words = if total == 0 {
            t("Nothing falls due in the next 7 days.", "Nada vence en los próximos 7 días.").to_string()
        } else {
            let total = money.format(total);
            let mut s = tr!("{total} due in the next 7 days", "{total} por cobrar en los próximos 7 días");
            if let Some(day) = busiest.map(|d| crate::services::calendar::weekday_name(d.weekday())) {
                s += &tr!(" · most on {day}", " · la mayor parte el {day}");
            }
            s
        };
        frame(head, bars, Some(foot(p, words)))
    }

    /// Collected this month: every payment dated this month, how many, and
    /// against the same days of last month.
    pub(super) fn collected_card(&self, p: &Palette) -> AnyElement {
        let ((n, amount), before) = collected_this_month(&self.snap.book, self.today);
        let head = card_head(p, title(p, t("Collected this month", "Cobrado este mes"), None), None);
        let mut under = counted(n, t("1 payment", "1 pago"), tr!("{n} payments", "{n} pagos"));
        if let Some(change) = change_vs(amount, before) {
            under += &format!(" · {change} {}", t("vs last month", "vs el mes pasado"));
        }
        frame(head, big(p, self.settings().money().format(amount), under, false).pb(px(16.)), None)
    }

    /// Cash on hand: what the business can lend now, its two accounts
    /// together, and each of them.
    pub(super) fn cash_card(&self, p: &Palette) -> AnyElement {
        let s = self.summary_now();
        let money = self.settings().money();
        let (capital, interest) = (money.format(s.available_capital), money.format(s.available_interest));
        let head = card_head(p, title(p, t("Cash on hand", "Efectivo disponible"), None), None);
        let under = tr!("{capital} capital · {interest} interest", "{capital} capital · {interest} interés");
        frame(head, big(p, money.format(s.available_cash), under, false).pb(px(16.)), None)
    }

    /// Top balances: the active loans with the most still to pay them off,
    /// five at Medium, ten at Large.
    pub(super) fn top_balances_card(&self, p: &Palette, size: Size, cx: &mut Context<Self>) -> AnyElement {
        let top = self.top_balances();
        let head = card_head(p, title(p, t("Top balances", "Saldos más altos"), None), None);
        if top.is_empty() {
            return frame(
                head,
                Empty::new("check", t("No loan is owed right now.", "Ningún préstamo tiene saldo ahora.")).into_any_element(),
                None,
            );
        }
        let list = v_flex().px(px(12.)).pt(px(2.)).gap(px(6.)).children(top.iter().take(shown(size, 5)).map(
            |&(loan, _, payoff): &(i64, i64, Cents)| {
                self.loan_row(p, ("ov-top", loan as u64), loan, self.snap.loan_label(loan), payoff, cx)
            },
        ));
        frame(head, list, Some(foot(p, t("What it takes to pay each one off", "Lo que falta para saldar cada uno").to_string())))
    }

    /// Sticky Notes (P2-7): the person's own note, typed in the card (no
    /// frame of its own), with the line under it once there is something to
    /// say.
    pub(super) fn notes_card(&mut self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let input = self.note_input(window, cx);
        let label = t("Sticky Notes", "Notas adhesivas");
        let head = card_head(p, title(p, label, None), None);
        let body = div().px(px(12.)).child(Textarea::new(&input).large().appearance(false).aria_label(label));
        frame(head, body, self.note_foot(cx).map(|w| foot(p, w)))
    }
}
