//! The native Calendar: the web's Calendar
//! (Acervus-PWA-app src/screens/calendar.tsx, calendar-day.tsx and
//! calendar-page.css). One card with the arrows, the month or week, Today,
//! Month and Week and the legend over the grid; the picked day's card beside
//! it (under it below 1,000px). Narrow cells show dots instead of amounts.
//! Reads `services::calendar`, as today's screen does.

use chrono::{Datelike, Days, Months, NaiveDate};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::calendar::{CalendarView, month_name};
use super::next_parts::{card, face, head, page_head, short_month, tab, tabs_pill, two_columns};
use crate::app::{Route, VzApp};
use crate::i18n::t;
use crate::services::calendar::{self, CalendarDay, DueState};
use crate::sync::wire::Need;
use crate::tr;
use crate::ui::components::{Tone, pill, sel};
use crate::ui::kit::Empty;
use crate::ui::theme::{Palette, palette, tabular};
use crate::ui::web_icon::web_icon;

/// Below this content width a month's cells show dots, not amounts (the
/// web's 559px container rule).
const DOTS_BELOW: f32 = 560.;

impl VzApp {
    pub(crate) fn render_calendar_next(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let width = self.content_width(window);
        let small = width < DOTS_BELOW;
        let money = self.settings().money();
        let today = self.today;
        let anchor = self.calendar_anchor.unwrap_or(today);
        let picked = self.calendar_picked.unwrap_or(today);
        let view = self.calendar_view;
        let week = view == CalendarView::Week;
        let grid = if week { calendar::week_of(anchor) } else { calendar::month_grid(anchor) };
        let (first, last) = (grid[0], grid[grid.len() - 1]);
        let days = calendar::days(&self.snap, first, last, today);
        let month = (anchor.year(), anchor.month());
        let title = if week {
            format!("{} – {}", day_short(first), day_short(last))
        } else {
            format!("{} {}", month_name(anchor.month()), anchor.year())
        };
        // The period's totals, for the line under the title.
        let in_period = |d: &NaiveDate| week || (d.year(), d.month()) == month;
        let (left, received) = days.iter().filter(|(d, _)| in_period(d)).fold((0, 0), |(l, r), (_, x)| {
            let (_, left, _, paid) = x.totals();
            (l + left, r + paid)
        });
        let summary = {
            let (l, r) = (money.format(left), money.format(received));
            tr!("{l} still to collect · {r} received", "{l} por cobrar · {r} recibido")
        };
        let header = page_head(&p, t("Calendar", "Calendario"), Some(summary), Vec::new());

        // The nav row (`.pg-calnav`).
        let arrow = |id: &'static str, glyph: &'static str, tip: &'static str, dir: i32, cx: &mut Context<Self>| {
            let hover = p.hover;
            h_flex()
                .id(id)
                .flex_none()
                .size(px(34.))
                .justify_center()
                .rounded_full()
                .relative()
                .hover(move |s| s.bg(hover))
                .child(web_icon(glyph, p.text, 18.))
                // A 44px area to click around the 34px circle (P1-8b, 6A).
                .child(
                    crate::ui::kit::interact::reach(SharedString::from(format!("{id}-reach")), 34., 34.)
                        .cursor_pointer()
                        .tooltip(move |w, cx| Tooltip::new(tip).build(w, cx))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.step_calendar(dir);
                            cx.notify();
                        })),
                )
        };
        let hover = p.hover;
        let today_button = h_flex()
            .id("cal-today")
            .flex_none()
            .h(px(34.))
            .px(px(12.))
            .rounded(px(8.))
            .cursor_pointer()
            .bg(p.surface)
            .border_1()
            .border_color(p.text)
            .hover(move |s| s.bg(hover))
            .text_size(px(14.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.text)
            .child(t("Today", "Hoy"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.calendar_anchor = None;
                this.calendar_picked = None;
                cx.notify();
            }));
        let pick_view = |v: CalendarView, label: &str, cx: &mut Context<Self>| {
            tab(&p, if v == CalendarView::Week { "cal-week" } else { "cal-month" }, label, None, view == v).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.calendar_view = v;
                    cx.notify();
                },
            ))
        };
        let legend_dot = |c: Hsla| div().flex_none().size(px(8.)).rounded_full().bg(c);
        let legend = h_flex()
            .gap(px(6.))
            .text_size(px(12.5))
            .text_color(p.muted)
            .when(!small, |d| d.ml_auto())
            .when(small, |d| d.w_full())
            .child(legend_dot(p.negative))
            .child(t("Something late", "Algo atrasado"))
            .child(div().w(px(2.)))
            .child(legend_dot(p.positive))
            .child(t("Received", "Recibido"));
        let nav = h_flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .mb(px(12.))
            .child(arrow("cal-prev", "left", t("Previous", "Anterior"), -1, cx))
            .child(
                div()
                    .mx(px(6.))
                    .text_size(px(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .font_features(tabular())
                    .text_color(p.text)
                    .whitespace_nowrap()
                    .child(title),
            )
            .child(arrow("cal-next", "right", t("Next", "Siguiente"), 1, cx))
            .child(today_button)
            .child(
                tabs_pill(&p).when(!small, |d| d.ml(px(8.))).child(pick_view(CalendarView::Month, t("Month", "Mes"), cx)).child(pick_view(
                    CalendarView::Week,
                    t("Week", "Semana"),
                    cx,
                )),
            )
            .child(legend);

        // The grid (`.pg-grid`).
        let gap = if small { 3. } else { 6. };
        let weekdays = h_flex().gap(px(gap)).children(
            [t("Mon", "Lun"), t("Tue", "Mar"), t("Wed", "Mié"), t("Thu", "Jue"), t("Fri", "Vie"), t("Sat", "Sáb"), t("Sun", "Dom")].map(
                |w| {
                    div()
                        .flex_1()
                        .flex_basis(px(0.))
                        .min_w_0()
                        .px(px(6.))
                        .pt(px(2.))
                        .pb(px(6.))
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.muted)
                        .child(w)
                },
            ),
        );
        let tall = match (week, small) {
            (true, false) => 150.,
            (true, true) => 96.,
            (false, false) => 108.,
            (false, true) => 52.,
        };
        let rows: Vec<AnyElement> = grid
            .chunks(7)
            .map(|seven| {
                h_flex()
                    .gap(px(gap))
                    .children(seven.iter().map(|d| self.calendar_cell(&p, *d, days.get(d), view, month, picked, tall, small, cx)))
                    .into_any_element()
            })
            .collect();
        let grid_card = card().min_w_0().child(
            v_flex()
                .px(px(if small { 10. } else { 18. }))
                .pt(px(if small { 12. } else { 16. }))
                .pb(px(if small { 14. } else { 18. }))
                .child(nav)
                .child(weekdays)
                .child(v_flex().gap(px(gap)).children(rows)),
        );

        let side = self.calendar_day_card(&p, picked, days.get(&picked), cx);
        v_flex()
            .gap(px(14.))
            .child(header)
            .child(if two_columns(width) {
                h_flex()
                    .items_start()
                    .gap(px(14.))
                    .child(div().flex_1().min_w_0().flex().child(grid_card))
                    .child(div().w(px(360.)).flex_none().flex().child(side))
                    .into_any_element()
            } else {
                v_flex().gap(px(14.)).child(grid_card).child(side).into_any_element()
            })
            .into_any_element()
    }

    /// One day's cell (`.pg-cell`): the day, what is still due (struck once
    /// paid, red when late), "+N more", what came in; names in a week; dots
    /// instead of amounts in a narrow month.
    #[allow(clippy::too_many_arguments)]
    fn calendar_cell(
        &self,
        p: &Palette,
        d: NaiveDate,
        x: Option<&CalendarDay>,
        view: CalendarView,
        month: (i32, u32),
        picked: NaiveDate,
        tall: f32,
        small: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let money = self.settings().money();
        let week = view == CalendarView::Week;
        let (due, left, late, paid) = x.map(|x| x.totals()).unwrap_or_default();
        let out = !week && (d.year(), d.month()) != month;
        let is_today = d == self.today;
        let (today_fill, today_ink, today_soft, _) = p.week_today();
        let ink = if is_today { today_ink } else { p.text };
        let soft = |c: Hsla| if is_today { today_soft } else { c };
        let dots = small && !week;
        let count = x.map_or(0, |x| x.due.len());
        let names: Vec<(String, DueState)> = match (week, x) {
            (true, Some(x)) => x
                .due
                .iter()
                .take(4)
                .map(|e| (self.snap.client_name(e.client_id).split_whitespace().next().unwrap_or_default().to_string(), e.state))
                .collect(),
            _ => Vec::new(),
        };
        let more = count.saturating_sub(names.len());
        let line = |s: String| div().max_w_full().truncate().font_features(tabular()).child(s);
        v_flex()
            .id(SharedString::from(format!("cal-{d}")))
            .flex_1()
            .flex_basis(px(0.))
            .min_w_0()
            .h(px(tall))
            .overflow_hidden()
            .gap(px(3.))
            .p(px(if small { 5. } else { 8. }))
            .rounded(px(if small { 9. } else { 14. }))
            .bg(if is_today { today_fill } else { p.raised })
            .when(d == picked, |c| c.border_2().border_color(p.emerald()).p(px(if small { 3. } else { 6. })))
            .when(out, |c| c.opacity(0.45))
            .cursor_pointer()
            .text_size(px(12.))
            .text_color(ink)
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).font_features(tabular()).child(d.day().to_string()))
            .when(due > 0 && !dots, |c| {
                let (color, weight) = if left == 0 {
                    (soft(p.faint), FontWeight::MEDIUM)
                } else if late {
                    (p.negative, FontWeight::BOLD)
                } else {
                    (ink, FontWeight::SEMIBOLD)
                };
                c.child(
                    line(money.format_compact(if left > 0 { left } else { due }))
                        .font_weight(weight)
                        .text_color(color)
                        .when(left == 0, |d| d.line_through()),
                )
            })
            .when(!week && !dots && count > 1, |c| {
                let n = count - 1;
                c.child(line(tr!("+{n} more", "+{n} más")).text_size(px(11.)).text_color(soft(p.muted)))
            })
            .when(paid > 0 && !dots, |c| {
                c.child(
                    line(format!("+{}", money.format_compact(paid)))
                        .text_size(px(11.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.positive),
                )
            })
            .when(dots && (due > 0 || paid > 0), |c| {
                let dot = |col: Hsla| div().size(px(6.)).rounded_full().bg(col);
                c.child(
                    h_flex()
                        .gap(px(4.))
                        .when(due > 0, |r| r.child(dot(if late { p.negative } else { p.text })))
                        .when(paid > 0, |r| r.child(dot(p.positive))),
                )
            })
            .children(names.into_iter().map(|(n, state)| {
                let color = match state {
                    DueState::Late => soft(p.negative),
                    DueState::Paid => soft(p.faint),
                    _ => soft(p.muted),
                };
                line(n).text_size(px(11.5)).text_color(color).when(state == DueState::Paid, |d| d.line_through())
            }))
            .when(week && more > 0, |c| c.child(line(format!("+{more}")).text_size(px(11.5)).text_color(soft(p.faint))))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.calendar_picked = Some(d);
                cx.notify();
            }))
    }

    /// The picked day's card (`.pg-daycard`): what falls due as feed rows,
    /// with Record payment and WhatsApp while something is left, then what
    /// was received.
    fn calendar_day_card(&self, p: &Palette, picked: NaiveDate, day: Option<&CalendarDay>, cx: &mut Context<Self>) -> AnyElement {
        let money = self.settings().money();
        let (due, day_left, _, _) = day.map(|x| x.totals()).unwrap_or_default();
        let to_collect = (due > 0).then(|| {
            let l = money.format(day_left);
            div()
                .flex_none()
                .whitespace_nowrap()
                .text_size(px(13.))
                .font_features(tabular())
                .text_color(p.muted)
                .child(sel(tr!("{l} to collect", "{l} por cobrar")))
                .into_any_element()
        });
        let top = head(p, day_long(picked), to_collect);
        let Some(x) = day else {
            return card()
                .child(top)
                .child(
                    div().pb(px(12.)).child(
                        Empty::new(
                            "calendar",
                            t("Nothing falls due and nothing was received this day.", "Nada vence y no se recibió nada este día.")
                                .to_string(),
                        )
                        .into_any_element(),
                    ),
                )
                .into_any_element();
        };
        let record = self.can(Need::PaymentsRecord);
        let reminders = self.wa_reminders();
        let hover = p.hover;
        let row =
            |id: (&'static str, usize)| h_flex().id(id).items_start().gap(px(12.)).px(px(12.)).py(px(10.)).rounded(px(16.)).bg(p.raised);
        let who = |id: (&'static str, usize), name: String, sub: AnyElement, lid: i64, cx: &mut Context<Self>| {
            v_flex()
                .id(id)
                .min_w_0()
                .gap(px(2.))
                .cursor_pointer()
                .child(div().truncate().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(name))
                .child(sub)
                .on_click(cx.listener(move |this, _, w, cx| this.navigate(Route::Loan(lid), w, cx)))
        };
        let dues: Vec<AnyElement> = x
            .due
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let (lid, cid) = (e.loan_id, e.client_id);
                let name = self.snap.client_name(cid).to_string();
                let (label, tone) = match e.state {
                    DueState::Paid => (t("Paid", "Pagada"), Tone::Positive),
                    DueState::Partly => (t("Partly paid", "Pago parcial"), Tone::Warning),
                    DueState::Late => (t("Late", "Atrasada"), Tone::Negative),
                    DueState::Upcoming => (t("Due", "Vence"), Tone::Neutral),
                };
                let what = {
                    let lid = self.snap.loan_label(lid);
                    if e.interest {
                        tr!("Loan {lid} · interest", "Préstamo {lid} · interés")
                    } else {
                        tr!("Loan {lid} · installment", "Préstamo {lid} · cuota")
                    }
                };
                let sub = h_flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .text_size(px(12.5))
                    .text_color(p.muted)
                    .child(what)
                    .child(pill(p, label, tone))
                    .into_any_element();
                let wa = if e.left > 0 { self.whatsapp_button_among(&reminders, cid, Some(lid), cx) } else { None };
                let acts = (e.left > 0 && (record || wa.is_some())).then(|| {
                    h_flex()
                        .gap(px(6.))
                        .mt(px(6.))
                        .when(record, |d| {
                            d.child(
                                h_flex()
                                    .id(("cal-pay", i))
                                    .size(px(32.))
                                    .justify_center()
                                    .rounded(px(8.))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(hover))
                                    .child(web_icon("receipt", p.text, 16.))
                                    .tooltip(|w, cx| Tooltip::new(t("Record payment", "Registrar pago")).build(w, cx))
                                    .on_click(cx.listener(move |this, _, w, cx| this.open_payment_form(Some(lid), w, cx))),
                            )
                        })
                        .children(wa)
                });
                row(("cal-due", i))
                    .child(face(p, &name))
                    .child(v_flex().flex_1().min_w_0().child(who(("cal-due-who", i), name, sub, lid, cx)).children(acts))
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .font_features(tabular())
                            .text_color(if e.state == DueState::Late { p.negative } else { p.text })
                            .child(sel(money.format(if e.left > 0 { e.left } else { e.amount }))),
                    )
                    .into_any_element()
            })
            .collect();
        let paid: Vec<AnyElement> = x
            .paid
            .iter()
            .enumerate()
            .map(|(i, pe)| {
                let lid = pe.loan_id;
                let name = self.snap.client_name(pe.client_id).to_string();
                let sub = div()
                    .text_size(px(12.5))
                    .text_color(p.muted)
                    .child({
                        let lid = self.snap.loan_label(lid);
                        tr!("Loan {lid}", "Préstamo {lid}")
                    })
                    .into_any_element();
                row(("cal-paid", i))
                    .child(face(p, &name))
                    .child(v_flex().flex_1().min_w_0().child(who(("cal-paid-who", i), name, sub, lid, cx)))
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .font_features(tabular())
                            .text_color(p.positive)
                            .child(sel(format!("+{}", money.format(pe.amount)))),
                    )
                    .into_any_element()
            })
            .collect();
        let any_paid = !paid.is_empty();
        card()
            .child(top)
            .when(!dues.is_empty(), |c| c.child(v_flex().gap(px(8.)).px(px(12.)).pt(px(4.)).pb(px(12.)).children(dues)))
            .when(any_paid, |c| {
                c.child(
                    h_flex()
                        .gap(px(6.))
                        .px(px(16.))
                        .pt(px(8.))
                        .pb(px(4.))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.positive)
                        .child(web_icon("check", p.positive, 14.))
                        .child(t("Received this day", "Recibido este día")),
                )
                .child(v_flex().gap(px(8.)).px(px(12.)).pt(px(4.)).pb(px(12.)).children(paid))
            })
            .into_any_element()
    }

    /// A week or a month back or ahead.
    fn step_calendar(&mut self, dir: i32) {
        let a = self.calendar_anchor.unwrap_or(self.today);
        self.calendar_anchor = Some(stepped(self.calendar_view, a, dir));
    }
}

/// The anchor a week or a month on (the web's `step`: a month from its 1st).
fn stepped(view: CalendarView, a: NaiveDate, dir: i32) -> NaiveDate {
    match view {
        CalendarView::Week if dir > 0 => a + Days::new(7),
        CalendarView::Week => a - Days::new(7),
        CalendarView::Month => {
            let first = a.with_day(1).unwrap_or(a);
            let moved = if dir > 0 { first.checked_add_months(Months::new(1)) } else { first.checked_sub_months(Months::new(1)) };
            moved.unwrap_or(first)
        }
    }
}

/// "Oct 26" ("26 oct"), the web's `dayShort`.
fn day_short(d: NaiveDate) -> String {
    let m = short_month(d.month0());
    if crate::i18n::is_es() { format!("{} {m}", d.day()) } else { format!("{m} {}", d.day()) }
}

/// "Monday, Oct 26" ("lunes, 26 oct"), the day card's title.
fn day_long(d: NaiveDate) -> String {
    let day = [
        t("Monday", "lunes"),
        t("Tuesday", "martes"),
        t("Wednesday", "miércoles"),
        t("Thursday", "jueves"),
        t("Friday", "viernes"),
        t("Saturday", "sábado"),
        t("Sunday", "domingo"),
    ][d.weekday().num_days_from_monday() as usize];
    format!("{day}, {}", day_short(d))
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn day_titles_read_like_the_webs() {
        let d = NaiveDate::from_ymd_opt(2026, 10, 26).unwrap();
        if !crate::i18n::is_es() {
            assert_eq!(day_short(d), "Oct 26");
            assert_eq!(day_long(d), "Monday, Oct 26");
        }
    }

    #[test]
    fn arrows_step_a_week_or_a_month_from_its_first() {
        let d = |y, m, day| NaiveDate::from_ymd_opt(y, m, day).unwrap();
        assert_eq!(stepped(CalendarView::Week, d(2026, 11, 27), 1), d(2026, 12, 4));
        assert_eq!(stepped(CalendarView::Week, d(2026, 11, 2), -1), d(2026, 10, 26));
        assert_eq!(stepped(CalendarView::Month, d(2026, 1, 31), 1), d(2026, 2, 1));
        assert_eq!(stepped(CalendarView::Month, d(2026, 3, 31), -1), d(2026, 2, 1));
        assert_eq!(stepped(CalendarView::Month, d(2026, 12, 15), 1), d(2027, 1, 1));
        // The grid of the stepped month is that month's whole weeks.
        let grid = calendar::month_grid(stepped(CalendarView::Month, d(2026, 10, 31), 1));
        assert_eq!((grid[0], grid[grid.len() - 1]), (d(2026, 10, 26), d(2026, 12, 6)));
    }
}
