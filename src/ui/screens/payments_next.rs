//! The native Payments page: the web's Payments
//! (Acervus-PWA-app src/screens/payments.tsx, payments-days.tsx). The title
//! with the count and total, search, the filter, All payments / To confirm,
//! then one card per day with that day's payments as feed rows, each with
//! the receipt (and WhatsApp) button. Filters, search and confirming are the
//! app's own.

use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::next_parts::{card, feed_row, head, page_head, paid_line, sub_line, tab as next_tab, tabs_pill};
use crate::app::{Route, VzApp};
use crate::i18n::{count, t};
use crate::sync::wire::Need;
use crate::tr;
use crate::ui::components::sel;
use crate::ui::forms::filter::FilterPage;
use crate::ui::kit::Empty;
use crate::ui::theme::{palette, tabular};
use crate::ui::web_icon::web_icon;

impl VzApp {
    pub(crate) fn render_payments_next(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let money = self.settings().money();
        let ds = self.settings().date_style;
        let today = self.today;
        let q = self.payment_search.read(cx).value().to_lowercase().trim().to_string();
        let by = self.settings().payments_filter.clone();
        let recorders = self.payment_recorders();
        let passes = |x: &crate::database::repositories::payments::Payment| {
            by.passes(
                &crate::services::list_filters::PaymentRow {
                    paid_on: x.paid_on,
                    method: x.paid_with.map(|m| m.key()),
                    by: recorders.get(&x.id).map_or("", String::as_str),
                    principal: x.principal,
                    interest: x.interest,
                    fee: x.fee,
                },
                today,
            )
        };
        let mut rows: Vec<_> = self
            .snap
            .payments
            .iter()
            .filter(|x| passes(x))
            .filter(|x| {
                if q.is_empty() {
                    return true;
                }
                let client = self.snap.loan(x.loan_id).map(|l| self.snap.client_name(l.client_id)).unwrap_or_default().to_lowercase();
                client.contains(q.as_str()) || x.notes.to_lowercase().contains(q.as_str()) || self.snap.finds_loan(x.loan_id, &q)
            })
            .collect();
        rows.sort_by_key(|x| std::cmp::Reverse((x.paid_on, x.id)));
        let total: i64 = rows.iter().filter(|x| !x.is_reversed()).map(|x| x.amount).sum();

        // To confirm is for everyone on a cloud business: a collector sees
        // their own payments, an accountant every one; only those who may
        // confirm get the buttons (confirm_card).
        let sees = self.cloud_copy().is_some();
        let waiting = self.waiting_shown();
        let tab = window.use_keyed_state("pay-next-tab", cx, |_, _| false);
        // The Overview's banner (See them, Review) opens this tab.
        if std::mem::take(&mut self.show_confirm_tab) {
            tab.update(cx, |t, _| *t = true);
        }
        let confirming = sees && *tab.read(cx);
        let n = count(rows.len(), "payment", "payments", "pago", "pagos");
        let sub = (!confirming && self.can(Need::Books)).then(|| {
            let total = money.format(total);
            format!("{n} · {total}")
        });
        // Payments are recorded from the + (the web has no button here).
        let header = page_head(&p, t("Payments", "Pagos"), sub, Vec::new());

        // All payments | To confirm, a pill of two.
        let pick = |value: bool| {
            let tab = tab.clone();
            cx.listener(move |_, _: &ClickEvent, _, cx| {
                tab.update(cx, |t, cx| {
                    *t = value;
                    cx.notify();
                })
            })
        };
        let tabs = sees.then(|| {
            tabs_pill(&p)
                .child(next_tab(&p, "pay-tab-all", t("All payments", "Todos los pagos"), None, !confirming).on_click(pick(false)))
                .child(next_tab(&p, "pay-tab-confirm", t("To confirm", "Por confirmar"), Some(waiting), confirming).on_click(pick(true)))
        });
        let tools = h_flex()
            .flex_wrap()
            .gap(px(10.))
            .child(
                div()
                    .w_full()
                    .max_w(px(340.))
                    .child(Input::new(&self.payment_search).prefix(web_icon("search", p.faint, 14.)).cleanable(true)),
            )
            .child(div().flex_none().child(self.filter_button(FilterPage::Payments, cx)))
            .child(div().flex_1())
            .children(tabs);

        let body: Vec<AnyElement> = if confirming {
            vec![self.confirm_card(cx).unwrap_or_else(|| {
                Empty::new("check", t("No payments waiting for confirmation.", "No hay pagos esperando confirmación.")).into_any_element()
            })]
        } else if !self.view().history {
            vec![card().child(super::collect::history_hidden()).into_any_element()]
        } else if rows.is_empty() {
            let words =
                if q.is_empty() { t("No payments yet.", "Aún no hay pagos.") } else { t("No payments match.", "Ningún pago coincide.") };
            vec![card().child(Empty::new("receipt", words).into_any_element()).into_any_element()]
        } else {
            let pending = self.store.not_in_cloud(crate::sync::replica::Entity::Payment).unwrap_or_default();
            // One card per day, newest first.
            let mut days: Vec<(chrono::NaiveDate, Vec<&crate::database::repositories::payments::Payment>)> = Vec::new();
            for x in rows {
                match days.last_mut() {
                    Some((d, v)) if *d == x.paid_on => v.push(x),
                    _ => days.push((x.paid_on, vec![x])),
                }
            }
            days.into_iter()
                .map(|(day, list)| {
                    let k = list.len();
                    let sum = money.format(list.iter().filter(|x| !x.is_reversed()).map(|x| x.amount).sum());
                    let (inflow, _) = p.feed_money();
                    let action = h_flex()
                        .gap(px(4.))
                        .text_size(px(13.))
                        .font_features(tabular())
                        .text_color(p.muted)
                        .child(count(k, "payment", "payments", "pago", "pagos"))
                        .child("·")
                        .child(div().font_weight(FontWeight::BOLD).text_color(inflow).child(sel(format!("+{sum}"))))
                        .into_any_element();
                    let items: Vec<AnyElement> = list
                        .into_iter()
                        .map(|x| {
                            let client = self.snap.loan(x.loan_id).map(|l| l.client_id).unwrap_or(0);
                            let name = self.snap.client_name(client).to_string();
                            let mut parts = vec![{
                                let no = self.snap.loan_label(x.loan_id);
                                tr!("Loan {no}", "Préstamo {no}")
                            }];
                            parts.extend(x.paid_with.map(|m| m.label().to_string()));
                            parts.extend(recorders.get(&x.id).filter(|s| !s.is_empty()).cloned());
                            let lid = x.loan_id;
                            // Not in the cloud's copy yet (P1-9b 2A).
                            let waiting = pending.contains(&x.id);
                            if waiting {
                                parts.push(t("not synced", "sin sincronizar").to_string());
                            }
                            feed_row(&p, ("pay-next", x.id as u64))
                                .cursor_pointer()
                                .hover(|s| s.bg(p.hover))
                                .child(crate::ui::components::avatar(&p, &name, client, 36.))
                                .child(v_flex().flex_1().min_w_0().map(|d| {
                                    if x.is_reversed() {
                                        // Kept on the list for the record, struck through.
                                        let why = x.reversal_reason.clone().unwrap_or_default();
                                        d.child(div().text_size(px(13.5)).text_color(p.muted).line_through().child(sel(tr!(
                                            "{name} paid",
                                            "{name} pagó"
                                        ) + " "
                                            + &money.format(x.amount))))
                                            .child(sub_line(&p, tr!("Reversed: {why}", "Anulado: {why}")))
                                    } else {
                                        d.child(paid_line(&p, tr!("{name} paid", "{name} pagó"), format!("+{}", money.format(x.amount))))
                                            .child(sub_line(&p, parts.join(" · ")))
                                    }
                                }))
                                .when(waiting, |d| d.child(self.pending_mark(&p, ("pay-pending", x.id as u64), cx)))
                                .children(self.wa_receipt_button(x.id, cx))
                                .child(self.receipt_button(&p, x.id, cx))
                                .on_click(cx.listener(move |this, _, w, cx| this.open_row(Route::Loan(lid), w, cx)))
                                .into_any_element()
                        })
                        .collect();
                    card()
                        .child(
                            v_flex()
                                .child(head(&p, ds.format_short(day, today), Some(action)))
                                .child(v_flex().px(px(12.)).pt(px(4.)).pb(px(14.)).gap(px(8.)).children(items)),
                        )
                        .into_any_element()
                })
                .collect()
        };
        v_flex()
            .gap(px(14.))
            .child(header)
            .child(tools)
            .children(self.filter_chips(FilterPage::Payments, cx))
            .children(body)
            .into_any_element()
    }
}
