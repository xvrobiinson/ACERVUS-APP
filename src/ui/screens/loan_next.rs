//! The native Loan page: the web's loan page
//! (Acervus-PWA-app src/screens/loans.tsx `LoanDetail`). Back, the client
//! and the loan's number with its status; Loan receipt, WhatsApp, Edit and
//! Client; what closes it today, then five figures; the installments (or the
//! interest periods) and the payments beside the terms, with Mark as
//! defaulted, Reinstate and Delete loan under them. Record payment comes from
//! the + (owner, 2026-11-27). Every action is the app's own.

use gpui_kit::assets::IconName;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::loans::reinvest_label;
use super::next_parts::{card, head};
use crate::app::links::CardLink;
use crate::app::{Route, VzApp};
use crate::domain::installments::{InstallmentStatus, PlanState};
use crate::domain::ledger::{ContractStatus, DisplayStatus, PeriodState, owed_at_payment, period_states};
use crate::i18n::t;
use crate::sync::wire::Need;
use crate::tr;
use crate::ui::components::{icon, pill_in, sel, status_color};
use crate::ui::forms::reason::ReasonKind;
use crate::ui::kit::Empty;
use crate::ui::theme::{Elevation, Palette, elevation, palette, tabular};
use crate::ui::web_icon::web_icon;

/// The terms column beside the schedule from this content width (`.grid2`).
const SIDE_BY_SIDE: f32 = 1000.;

impl VzApp {
    pub(crate) fn render_loan_next(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let (Some(loan), Some(book)) = (self.snap.loan(id).cloned(), self.snap.book_loan(id).cloned()) else {
            return Empty::new("loans", t("This loan no longer exists.", "Este préstamo ya no existe.")).into_any_element();
        };
        let width = self.content_width(window);
        let money = self.settings().money();
        let ds = self.settings().date_style;
        let today = self.today;
        let view = self.view();
        let pos = book.position(today);
        let plan = book.plan_state(today);
        let owed = match &plan {
            Some(s) => s.position(),
            None => owed_at_payment(&book.facts, &book.payments, today),
        };
        let q = book.delinquency(today);
        let status = book.display_status(today);
        let active = loan.status == ContractStatus::Active;
        let client = loan.client_id;
        let name = self.snap.client_name(client).to_string();
        let admin = self.can(Need::Loans);

        // Back, "<client> · #01" and the status (`.topbar`).
        let back = h_flex()
            .id("ln-back")
            .flex_none()
            .size(px(36.))
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .hover(|s| s.bg(p.hover))
            .child(web_icon("back", p.text, 18.))
            .tooltip(|w, cx| Tooltip::new(t("Back", "Atrás")).build(w, cx))
            .on_click(cx.listener(|this, _, w, cx| this.navigate(Route::Loans, w, cx)));
        let top = h_flex()
            .items_center()
            .gap(px(8.))
            .child(back)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(26.))
                    .line_height(px(36.))
                    .text_color(p.text)
                    .child(sel(format!("{name} · {}", self.snap.loan_label(id)))),
            )
            .child(
                div()
                    .id("ln-status")
                    .flex_none()
                    .tooltip(move |w, cx| Tooltip::new(status.hint()).build(w, cx))
                    .child(pill_in(status.label(), status_color(&p, status, Some(q.days_overdue)))),
            )
            // The frame's search, Team and bell sit here.
            .child(div().flex_none().w(px(crate::app::TOOLS_ROOM)));
        let note = matches!(status, DisplayStatus::Defaulted | DisplayStatus::Restructured)
            .then(|| div().text_size(px(12.5)).text_color(p.muted).child(status.hint()));

        // Loan receipt, WhatsApp, Edit, Client (`.actions`).
        let actions = h_flex()
            .flex_wrap()
            .gap(px(8.))
            .child(
                outline_button(&p, "ln-receipt", Some(IconName::Printer), t("Loan receipt", "Recibo del préstamo"))
                    .on_click(cx.listener(move |this, _, w, cx| this.open_loan_receipt(id, w, cx))),
            )
            .children(self.whatsapp_button(client, Some(id), cx))
            .when(admin, |d| {
                d.child(
                    outline_button(&p, "ln-edit", Some(IconName::Pencil), t("Edit", "Editar"))
                        .on_click(cx.listener(move |this, _, w, cx| this.edit_loan(id, w, cx))),
                )
            })
            .child(
                h_flex()
                    .id("ln-client")
                    .h(px(44.))
                    .px(px(14.))
                    .rounded(px(10.))
                    .cursor_pointer()
                    .hover(|s| s.bg(p.hover))
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text)
                    .child(t("Client", "Cliente"))
                    .on_click(cx.listener(move |this, _, w, cx| this.navigate(Route::Client(client), w, cx))),
            );

        // What closes it today: Record payment with that amount, or the schedule.
        let can_pay = active && self.can(Need::PaymentsRecord);
        let pay_now = if can_pay { self.link(CardLink::Pay(id, owed.payoff()), cx) } else { self.link(CardLink::Schedule(None), cx) };
        let lead = stat_box(&p, "ln-lead", pay_now)
            .child(label(&p, t("Owed now to close it", "Adeuda ahora para saldarlo")))
            .child(
                div()
                    .text_size(px(36.))
                    .line_height(px(44.))
                    .font_features(tabular())
                    .text_color(p.text)
                    .child(sel(money.format(owed.payoff()))),
            )
            .when_some(q.next_due.filter(|_| active), |d, due| {
                let (day, amount) = (ds.format(due), money.format(q.next_due_amount));
                d.child(caption(&p, tr!("Next: {day} · {amount}", "Próximo: {day} · {amount}")))
            });

        let late_row = match &plan {
            Some(s) => s.installments.iter().position(|x| x.status(today) == InstallmentStatus::Overdue),
            None => period_states(&pos, today).iter().rev().position(|(_, s, _)| *s == PeriodState::Overdue),
        };
        let figure = |key: &'static str, words: &str, value: i64, red: bool, sub: Option<String>, to: CardLink, cx: &mut Context<Self>| {
            stat_box(&p, key, self.link(to, cx))
                .flex_1()
                .flex_basis(px(0.))
                .min_w(px(200.))
                .child(label(&p, words))
                .child(
                    div()
                        .text_size(px(20.))
                        .line_height(px(28.))
                        .font_features(tabular())
                        .whitespace_nowrap()
                        .text_color(if red && value > 0 { p.negative } else { p.text })
                        .child(sel(money.format(value))),
                )
                .children(sub.map(|s| caption(&p, s)))
                .into_any_element()
        };
        let mut figures = vec![
            figure(
                "ln-capital",
                t("Capital owed", "Capital adeudado"),
                owed.principal_outstanding,
                false,
                None,
                CardLink::Schedule(None),
                cx,
            ),
            figure(
                "ln-interest",
                t("Interest owed", "Interés pendiente"),
                owed.interest_outstanding,
                false,
                None,
                CardLink::Schedule(None),
                cx,
            ),
        ];
        if view.late_fees {
            figures.push(figure(
                "ln-fees",
                t("Late fees owed", "Mora pendiente"),
                owed.fees_outstanding,
                true,
                None,
                CardLink::Schedule(None),
                cx,
            ));
        }
        let days = q.days_overdue;
        figures.push(figure(
            "ln-overdue",
            t("Overdue", "Atrasado"),
            q.overdue_amount,
            true,
            q.overdue_since.map(|_| tr!("{days} days", "{days} días")),
            CardLink::Schedule(late_row),
            cx,
        ));
        let (ip, cp) = (money.format(pos.interest_paid), money.format(pos.principal_paid));
        figures.push(figure(
            "ln-paid",
            t("Paid so far", "Pagado hasta ahora"),
            pos.paid_total,
            false,
            Some(tr!("interest {ip} · capital {cp}", "interés {ip} · capital {cp}")),
            CardLink::Section(None, "payments"),
            cx,
        ));
        // Three a row (two below 700), the last row keeping the same widths.
        let per_row = if width >= 700. { 3 } else { 2 };
        let mut rows = Vec::new();
        let mut it = figures.into_iter().peekable();
        while it.peek().is_some() {
            let mut row: Vec<AnyElement> = it.by_ref().take(per_row).collect();
            while row.len() < per_row {
                // The same padding and edge as a box, so every box keeps one width.
                row.push(
                    div()
                        .flex_1()
                        .flex_basis(px(0.))
                        .min_w(px(200.))
                        .px(px(20.))
                        .border_1()
                        .border_color(gpui_kit::transparent_black())
                        .into_any_element(),
                );
            }
            rows.push(h_flex().items_stretch().gap(px(18.)).children(row));
        }

        let schedule = match &plan {
            Some(state) => self.next_installments(&p, &loan, state, admin, cx),
            None => self.next_periods(&p, &pos),
        };
        let payments = self.next_loan_payments(&p, id, cx);
        let terms = self.next_terms(&p, &loan, &plan);
        let manage = h_flex()
            .flex_wrap()
            .gap(px(8.))
            .when(admin && active, |d| {
                d.child(
                    outline_button(&p, "ln-default", None, t("Mark as defaulted", "Marcar incobrable"))
                        .on_click(cx.listener(move |this, _, w, cx| this.open_reason_form(ReasonKind::MarkDefaulted(id), w, cx))),
                )
            })
            .when(admin && loan.status == ContractStatus::Defaulted, |d| {
                d.child(
                    outline_button(&p, "ln-reinstate", None, t("Reinstate", "Reactivar"))
                        .on_click(cx.listener(move |this, _, w, cx| this.reinstate_loan(id, w, cx))),
                )
            })
            .when(admin && self.can(Need::LoansDelete), |d| {
                let red = p.negative;
                d.child(
                    h_flex()
                        .id("ln-delete")
                        .h(px(44.))
                        .px(px(14.))
                        .gap(px(6.))
                        .rounded(px(10.))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.negative_tint))
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(red)
                        .child(icon(IconName::Trash, red, 15.))
                        .child(t("Delete loan", "Eliminar préstamo"))
                        .on_click(cx.listener(move |this, _, w, cx| this.open_reason_form(ReasonKind::DeleteLoan(id), w, cx))),
                )
            });
        let left = v_flex().gap(px(18.)).child(self.anchor("schedule", schedule)).child(self.anchor("payments", payments));
        let right = v_flex().gap(px(16.)).child(terms).child(manage);
        let body = if width >= SIDE_BY_SIDE {
            h_flex()
                .items_start()
                .gap(px(18.))
                .child(left.flex_grow(2.).flex_basis(px(0.)).min_w_0())
                .child(right.flex_grow(1.).flex_basis(px(0.)).min_w(px(300.)))
                .into_any_element()
        } else {
            v_flex().gap(px(18.)).child(left).child(right).into_any_element()
        };
        // The changes made to this loan (Windows keeps them on the page).
        let changes: Vec<_> = self.snap.changes.iter().filter(|c| c.loan_id == Some(id)).collect();
        let history = (!changes.is_empty()).then(|| self.history_card(&p, &changes, 30));

        v_flex()
            .gap(px(14.))
            .child(top)
            .children(note)
            .child(actions)
            .child(lead)
            .child(v_flex().gap(px(18.)).children(rows))
            .child(body)
            .children(history)
            .into_any_element()
    }

    /// The installments (`.data` table): #, due, amount, what is left, the
    /// status and, where shown, the late fee with Waive or Restore.
    fn next_installments(
        &self,
        p: &Palette,
        loan: &crate::database::repositories::loans::Loan,
        state: &PlanState,
        admin: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let money = self.settings().money();
        let ds = self.settings().date_style;
        let today = self.today;
        let fees = self.view().late_fees;
        let loan_id = loan.id;
        let records: Vec<_> = self.snap.late_fees.iter().filter(|f| f.loan_id == loan_id).collect();
        let assessed: Vec<u32> = records.iter().map(|f| f.seq).collect();
        let row = |cells: Div| cells.h(px(40.)).px(px(16.)).gap(px(12.)).items_center().font_features(tabular());
        let rows = state.installments.iter().map(|x| {
            let st = x.status(today);
            let seq = x.seq;
            let left = x.remaining();
            let (word, ink) = match st {
                InstallmentStatus::Paid => (st.label(), p.positive),
                InstallmentStatus::Overdue => (st.label(), p.negative),
                InstallmentStatus::PartlyPaid => (st.label(), p.warning),
                _ => (st.label(), p.muted),
            };
            let fee_cell = x.fee_assessed_on.is_some().then(|| {
                let waived = x.fee_waived;
                let action = (admin && assessed.contains(&seq)).then(|| {
                    let b = h_flex()
                        .id(("ln-fee", seq as u64))
                        .h(px(26.))
                        .px(px(8.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.hover))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text)
                        .child(if waived { t("Restore", "Restaurar") } else { t("Waive", "Perdonar") });
                    if waived {
                        b.on_click(cx.listener(move |this, _, w, cx| this.restore_late_fee(loan_id, seq, w, cx)))
                    } else {
                        b.on_click(cx.listener(move |this, _, w, cx| this.open_reason_form(ReasonKind::WaiveFee(loan_id, seq), w, cx)))
                    }
                });
                // On hover: when it was charged, on what, and why it was waived.
                let detail = records.iter().find(|f| f.seq == seq).map(|f| {
                    let (when, rate, base) = (ds.format(f.assessed_on), f.rate.percent_label(), money.format(f.base_amount));
                    let line = tr!("{when} · {rate} of {base} unpaid", "{when} · {rate} de {base} pendiente");
                    if f.is_waived() && !f.waive_reason.is_empty() { format!("{line} · {}", f.waive_reason) } else { line }
                });
                h_flex()
                    .justify_end()
                    .gap(px(4.))
                    .child(
                        div()
                            .id(("ln-fee-amount", seq as u64))
                            .when_some(detail, |d, line| d.tooltip(move |w, cx| Tooltip::new(line.clone()).build(w, cx)))
                            .text_color(if waived { p.faint } else { p.text })
                            .when(waived, |d| d.line_through())
                            .child(sel(money.format(if waived { x.fee_assessed } else { x.fee }))),
                    )
                    .children(action)
            });
            row(h_flex())
                .border_t_1()
                .border_color(p.rule)
                .when(st == InstallmentStatus::Paid, |d| d.text_color(p.muted))
                .child(div().w(px(28.)).flex_none().child(sel(seq.to_string())))
                .child(div().w(px(90.)).flex_none().child(sel(ds.format_short(x.due, today))))
                .child(div().flex_1().min_w_0().text_right().whitespace_nowrap().child(sel(money.format(x.total_due()))))
                .child(div().flex_1().min_w_0().text_right().whitespace_nowrap().child(sel(if left > 0 {
                    money.format(left)
                } else {
                    "—".into()
                })))
                .child(div().w(px(100.)).flex_none().child(pill_in(word, ink)))
                .when(fees, |d| d.child(div().w(px(160.)).flex_none().children(fee_cell)))
        });
        let heads = row(h_flex())
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.muted)
            .child(div().w(px(28.)).flex_none().child("#"))
            .child(div().w(px(90.)).flex_none().child(t("Due", "Vence")))
            .child(div().flex_1().text_right().child(t("Amount", "Monto")))
            .child(div().flex_1().text_right().child(t("Left", "Falta")))
            .child(div().w(px(100.)).flex_none().child(t("Status", "Estado")))
            .when(fees, |d| d.child(div().w(px(160.)).flex_none().text_right().child(t("Late fee", "Mora"))));
        let hand = loan.schedule_edited.then(|| pill_in(t("Set by hand", "Fijado a mano"), p.accent_text).into_any_element());
        card()
            .child(
                v_flex().pb(px(6.)).child(head(p, t("Installments", "Cuotas"), hand)).child(
                    // Narrow windows scroll it sideways (`.table-wrap`).
                    div().id("installments-wide").overflow_x_scroll().child(
                        v_flex().min_w(px(if fees { 680. } else { 520. })).child(heads).child(
                            div()
                                .id("installments-scroll")
                                .max_h(px(480.))
                                .overflow_y_scroll()
                                .track_scroll(&self.schedule_scroll)
                                .children(rows),
                        ),
                    ),
                ),
            )
            .into_any_element()
    }

    /// An interest-only loan's periods, newest first: due (late ones say
    /// so), the capital it was charged on, the interest and what was paid.
    fn next_periods(&self, p: &Palette, pos: &crate::domain::ledger::Position) -> AnyElement {
        let money = self.settings().money();
        let ds = self.settings().date_style;
        let today = self.today;
        let row = |cells: Div| cells.h(px(40.)).px(px(16.)).gap(px(12.)).items_center().font_features(tabular());
        let states = period_states(pos, today);
        let rows = states.iter().rev().map(|(period, state, paid)| {
            row(h_flex())
                .border_t_1()
                .border_color(p.rule)
                .when(*state == PeriodState::Paid, |d| d.text_color(p.muted))
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(8.))
                        .child(sel(ds.format_short(period.due, today)))
                        .when(*state == PeriodState::Overdue, |d| d.child(pill_in(t("Overdue", "Atrasado"), p.negative))),
                )
                .child(div().w(px(140.)).flex_none().text_right().child(sel(money.format(period.balance))))
                .child(div().w(px(120.)).flex_none().text_right().child(sel(money.format(period.interest))))
                .child(div().w(px(120.)).flex_none().text_right().child(sel(money.format(*paid))))
        });
        let heads = row(h_flex())
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.muted)
            .child(div().flex_1().child(t("Due", "Vence")))
            .child(div().w(px(140.)).flex_none().text_right().child(t("On capital", "Sobre capital")))
            .child(div().w(px(120.)).flex_none().text_right().child(t("Interest", "Interés")))
            .child(div().w(px(120.)).flex_none().text_right().child(t("Paid", "Pagado")));
        card()
            .child(
                v_flex()
                    .pb(px(6.))
                    .child(head(p, t("Interest periods", "Períodos de interés"), None))
                    .child(div().px(px(20.)).pb(px(10.)).text_size(px(12.5)).text_color(p.muted).child(t(
                        "Interest is charged once a period on the capital still owed. Payments cover the oldest period first.",
                        "El interés se cobra una vez por período sobre el capital que se debe. Los pagos cubren primero el período más antiguo.",
                    )))
                    .when(states.is_empty(), |d| d.child(Empty::new("calendar", t("No interest charged yet.", "Aún no se ha cobrado interés.")).into_any_element()))
                    .when(!states.is_empty(), |d| {
                        d.child(div().id("periods-wide").overflow_x_scroll().child(v_flex().min_w(px(560.)).child(heads).child(
                            div().id("periods-scroll").max_h(px(480.)).overflow_y_scroll().track_scroll(&self.schedule_scroll).children(rows),
                        )))
                    }),
            )
            .into_any_element()
    }

    /// The loan's payments, newest first (`.list`): the amount and day, the
    /// split, and the receipt, WhatsApp, edit and delete buttons. Collectors'
    /// payments waiting to be confirmed come first.
    fn next_loan_payments(&mut self, p: &Palette, id: i64, cx: &mut Context<Self>) -> AnyElement {
        let money = self.settings().money();
        let ds = self.settings().date_style;
        let view = self.view();
        let edits = self.can(Need::PaymentsEdit);
        let payments: Vec<_> = if view.history { self.snap.payments_for_loan(id).cloned().collect() } else { Vec::new() };
        let waiting = self.pending_on_loan(id, cx);
        let rows: Vec<AnyElement> = payments
            .iter()
            .rev()
            .map(|x| {
                let pid = x.id;
                let reversed = x.is_reversed();
                let mut split = Vec::new();
                if x.fee > 0 && view.late_fees {
                    let f = money.format(x.fee);
                    split.push(tr!("fees {f}", "mora {f}"));
                }
                let (i, c) = (money.format(x.interest), money.format(x.principal));
                split.push(tr!("interest {i}", "interés {i}"));
                split.push(tr!("capital {c}", "capital {c}"));
                let sub = if reversed {
                    let why = x.reversal_reason.clone().unwrap_or_default();
                    tr!("Reversed: {why}", "Anulado: {why}")
                } else {
                    split.join(" · ")
                };
                let icon_button = |key: &'static str, glyph: IconName, tip: &'static str| {
                    h_flex()
                        .id((key, pid as u64))
                        .size(px(32.))
                        .justify_center()
                        .rounded(px(8.))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.hover))
                        .child(icon(glyph, p.text, 16.))
                        .tooltip(move |w, cx| Tooltip::new(tip).build(w, cx))
                };
                h_flex()
                    .px(px(16.))
                    .py(px(12.))
                    .gap(px(8.))
                    .border_t_1()
                    .border_color(p.rule)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(
                                h_flex()
                                    .gap(px(4.))
                                    .font_features(tabular())
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(if reversed { p.muted } else { p.text })
                                            .when(reversed, |d| d.line_through())
                                            .child(sel(money.format(x.amount))),
                                    )
                                    .child(div().text_size(px(13.)).text_color(p.muted).child(sel(format!("· {}", ds.format(x.paid_on))))),
                            )
                            .child(div().text_size(px(12.5)).font_features(tabular()).text_color(p.muted).child(sel(sub))),
                    )
                    .child(
                        icon_button("ln-pay-receipt", IconName::Printer, t("Receipt", "Recibo"))
                            .on_click(cx.listener(move |this, _, w, cx| this.open_receipt(pid, w, cx))),
                    )
                    .children(self.wa_receipt_button(pid, cx))
                    .when(edits && !reversed, |d| {
                        d.child(
                            icon_button("ln-pay-edit", IconName::Pencil, t("Edit", "Editar"))
                                .on_click(cx.listener(move |this, _, w, cx| this.edit_payment(pid, w, cx))),
                        )
                    })
                    .when(edits, |d| {
                        d.child(
                            icon_button("ln-pay-delete", IconName::Trash, t("Delete", "Eliminar"))
                                .on_click(cx.listener(move |this, _, w, cx| this.open_reason_form(ReasonKind::DeletePayment(pid), w, cx))),
                        )
                    })
                    .into_any_element()
            })
            .collect();
        let empty = rows.is_empty() && waiting.is_none();
        card()
            .child(
                v_flex()
                    .pb(px(6.))
                    .child(head(p, t("Payments", "Pagos"), None))
                    .children(waiting)
                    .children(rows)
                    // Hidden history says so; it never claims there are none.
                    .when(!view.history, |d| d.child(super::collect::history_hidden()))
                    .when(view.history && empty, |d| {
                        d.child(Empty::new("receipt", t("No payments yet.", "Aún no hay pagos.")).into_any_element())
                    }),
            )
            .into_any_element()
    }

    /// The loan's terms (`.kv`): amount lent, type, rate, how often, the
    /// installments and late fee, where its interest goes, the day and status.
    fn next_terms(&self, p: &Palette, loan: &crate::database::repositories::loans::Loan, plan: &Option<PlanState>) -> AnyElement {
        let money = self.settings().money();
        let ds = self.settings().date_style;
        let view = self.view();
        let terms = &loan.terms;
        let mut lines: Vec<(&str, String)> = Vec::new();
        if view.amount_lent {
            lines.push((t("Amount lent", "Monto prestado"), money.format(terms.principal)));
        }
        lines.push((t("Type", "Tipo"), terms.method.short_label().to_string()));
        if view.rate {
            lines.push((t("Rate", "Tasa"), terms.rate_line()));
        }
        lines.push((t("Payments", "Pagos"), terms.frequency.label().to_string()));
        if plan.is_some() {
            lines.push((t("Installments", "Cuotas"), loan.schedule.len().to_string()));
            if view.late_fees && terms.late_fee_rate.0 > 0 {
                lines.push((
                    t("Late fee", "Mora"),
                    format!("{} · {}", terms.late_fee_rate.percent_label(), loan.late_fee_mode.label().to_lowercase()),
                ));
            }
        }
        if self.can(Need::Books) {
            let pct = loan.reinvest.iter().rfind(|c| c.from <= self.today).map_or(0, |c| c.percent);
            lines.push((t("Interest", "Interés"), reinvest_label(pct)));
        }
        lines.push((t("Loan date", "Fecha"), ds.format(terms.start_date)));
        let state = contract_label(loan.status);
        lines.push((
            t("Status", "Estado"),
            match loan.status_date.filter(|_| loan.status != ContractStatus::Active) {
                Some(d) => format!("{state} · {}", ds.format_short(d, self.today)),
                None => state.to_string(),
            },
        ));
        card()
            .child(
                v_flex()
                    .pb(px(16.))
                    .child(head(p, t("Terms", "Condiciones"), None))
                    .child(v_flex().px(px(20.)).gap(px(6.)).children(lines.into_iter().map(|(k, v)| {
                        h_flex()
                            .justify_between()
                            .gap(px(12.))
                            .text_size(px(14.))
                            .child(div().text_color(p.muted).child(k))
                            .child(div().text_right().font_features(tabular()).text_color(p.text).child(sel(v)))
                    })))
                    .when(!loan.notes.is_empty(), |d| {
                        d.child(div().px(px(20.)).pt(px(10.)).text_size(px(12.5)).text_color(p.text).child(sel(loan.notes.clone())))
                    }),
            )
            .into_any_element()
    }
}

/// A contract status in words (the web's `contractStatusLabel`).
fn contract_label(s: ContractStatus) -> &'static str {
    match s {
        ContractStatus::Active => t("Active", "Activo"),
        ContractStatus::PaidOff => t("Paid off", "Saldado"),
        ContractStatus::Defaulted => t("Defaulted", "Incobrable"),
        ContractStatus::Restructured => t("Restructured", "Reestructurado"),
    }
}

/// The web's outline button (`.btn`): 44 tall, 10px corners, a hairline.
fn outline_button(p: &Palette, id: &'static str, glyph: Option<IconName>, words: &str) -> Stateful<Div> {
    let hover = p.hover;
    h_flex()
        .id(id)
        .flex_none()
        .h(px(44.))
        .px(px(16.))
        .gap(px(8.))
        .rounded(px(10.))
        .cursor_pointer()
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .hover(move |s| s.bg(hover))
        .text_size(px(14.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.text)
        .children(glyph.map(|g| icon(g, p.text, 16.)))
        .child(words.to_string())
}

/// A clickable figure box (`.stat`): white, 24px corners, the card shadow.
fn stat_box(p: &Palette, id: &'static str, go: crate::ui::kit::Callback) -> Stateful<Div> {
    let hover = p.card_edge();
    v_flex()
        .id(id)
        .gap(px(4.))
        .px(px(20.))
        .py(px(18.))
        .rounded(px(24.))
        .bg(p.surface)
        .border_1()
        .border_color(p.card_edge())
        .shadow(elevation(p, Elevation::Raised))
        .cursor_pointer()
        .hover(move |s| s.border_color(hover))
        .on_click(move |_, w, cx| go(w, cx))
}

fn label(p: &Palette, words: &str) -> Div {
    div().text_size(px(12.5)).text_color(p.muted).child(words.to_string())
}

fn caption(p: &Palette, words: String) -> Div {
    div().text_size(px(12.)).font_features(tabular()).text_color(p.muted).child(sel(words))
}
