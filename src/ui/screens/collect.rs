//! Collectors on the desktop: who collects from each client, the payments
//! collectors recorded that wait for an admin's confirmation, and the bell.
//! All of it comes from the cloud's copy of the business
//! (`sync::wire::Snapshot`); a business without collectors shows none of it.

use gpui_kit::assets::IconName;
use gpui_kit::component::{WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{Route, VzApp};
use crate::i18n::t;
use crate::sync::change::Change;
use crate::sync::wire::{Message, Need, Pending, Role, Snapshot, View};
use crate::tr;
use crate::ui::components::{Tone, avatar, empty_state, icon, pill, sel, tone_colors};
use crate::ui::forms::reason::ReasonKind;
use crate::ui::kit::{Button, Dropdown, DropdownItem};
use crate::ui::theme::{Palette, RADIUS_CONTROL, Typeset as _, palette, space, tabular, text};

/// A waiting payment with this PC's loan and client numbers. A loan or
/// client deleted since has none: the payment still shows, as the collector
/// recorded it, so it is never lost from view while it waits.
struct Row {
    pending: Pending,
    loan: Option<i64>,
    client: Option<i64>,
}

impl Row {
    /// Only a payment whose loan is still here can be confirmed (the cloud
    /// refuses the others); one without can only be rejected, by a person.
    fn confirmable(&self) -> bool {
        self.loan.is_some()
    }
}

fn rows(snap: &Snapshot, pick: impl Fn(&Pending) -> bool) -> Vec<Row> {
    snap.pending
        .iter()
        .filter(|p| pick(p))
        .map(|p| {
            let loan = snap.loans.iter().find(|l| l.id == p.loan_id).map(|l| l.record_no);
            let client = snap.clients.iter().find(|c| c.id == p.client_id).map(|c| c.record_no);
            Row { pending: p.clone(), loan, client }
        })
        .collect()
}

/// A collector's payments still open in their group: the ids "Confirm
/// all" sends and the total the collector holds. Rows folding away were
/// decided already, so they are neither counted nor confirmed again. A
/// payment whose loan was deleted is counted (the collector still holds the
/// money) but never confirmed (B3: it can only be rejected).
fn still_open(group: &[&Row], folding: &[String]) -> (Vec<String>, i64) {
    let open: Vec<&Row> = group.iter().copied().filter(|r| !folding.contains(&r.pending.id)).collect();
    (confirmable_ids(&open), open.iter().map(|r| r.pending.amount).sum())
}

/// Whether this person gets Confirm, Reject and Confirm all: only those
/// who may confirm, and only online. Collectors and accountants see the
/// payments without them (the cloud refuses them anyway).
fn decides(role: Role, online: bool) -> bool {
    role.allows(Need::PaymentsConfirm) && online
}

/// A collector's latest collected payments, newest first.
fn newest(mut list: Vec<Row>, n: usize) -> Vec<Row> {
    list.sort_by_key(|r| std::cmp::Reverse(r.pending.created_at));
    list.truncate(n);
    list
}

/// What waits and its total, over To confirm.
fn summary_line(p: &Palette, money: &crate::domain::money::MoneyFormat, open: &[&Row]) -> AnyElement {
    let summary = if open.is_empty() {
        t("Nothing waiting.", "Nada pendiente.").to_string()
    } else {
        let (total, n) = (money.format(open.iter().map(|r| r.pending.amount).sum()), open.len());
        tr!("{total} in {n} payment(s)", "{total} en {n} pago(s)")
    };
    div()
        .typeset(text::LABEL)
        .font_weight(FontWeight::NORMAL)
        .font_features(tabular())
        .text_color(p.muted)
        .child(sel(summary))
        .into_any_element()
}

/// The web's info banner (`.banner`): accent tint, its own ink.
fn info_banner(p: &Palette, words: &'static str) -> AnyElement {
    h_flex()
        .items_start()
        .gap(px(10.))
        .px(px(12.))
        .py(px(10.))
        .rounded(px(12.))
        .bg(p.accent_tint)
        .child(div().pt(px(2.)).child(crate::ui::web_icon::web_icon("info", p.accent_text, 15.)))
        .child(div().flex_1().min_w_0().typeset(text::LABEL).font_weight(FontWeight::NORMAL).text_color(p.accent_text).child(words))
        .into_any_element()
}

/// The payments "Confirm all" confirms.
fn confirmable_ids(group: &[&Row]) -> Vec<String> {
    group.iter().filter(|r| r.confirmable()).map(|r| r.pending.id.clone()).collect()
}

impl VzApp {
    /// What this person may see: a collector's switches, or everything.
    pub(crate) fn view(&self) -> View {
        self.cloud_copy().and_then(|s| s.me.view).unwrap_or_default()
    }

    /// Whether the business has collectors (then clients show who collects).
    pub(crate) fn has_collectors(&self) -> bool {
        self.cloud_copy().is_some_and(Snapshot::has_collectors)
    }

    /// Admins see and change who collects from each client.
    pub(crate) fn manages_collectors(&self) -> bool {
        self.has_collectors() && self.can(Need::Clients)
    }

    /// A collector's or admin's name as the lists show it.
    pub(crate) fn collector_label(&self, user: Option<&str>) -> String {
        let nobody = || t("No collector", "Sin cobrador").to_string();
        let (Some(u), Some(s)) = (user, self.cloud_copy()) else { return nobody() };
        if u == s.me.user_id {
            return t("You", "Tú").to_string();
        }
        match s.name_of(u) {
            "" => nobody(),
            name => name.to_string(),
        }
    }

    /// The people who can be given clients: the person here first, then the
    /// others A to Z (the web's `collectorOptions`).
    pub(crate) fn takers(&self) -> Vec<(String, String)> {
        let Some(s) = self.cloud_copy() else { return Vec::new() };
        let mut list: Vec<(String, String)> = s
            .people
            .iter()
            // Anyone who records payments can be given clients.
            .filter(|x| x.active && x.role.is_some_and(|r| r.allows(Need::PaymentsRecord)))
            .map(|x| {
                let role = x.role.map(|r| super::sync::role_label(r).to_lowercase()).unwrap_or_default();
                let label = if x.user_id == s.me.user_id {
                    format!("{} ({role})", t("You", "Tú"))
                } else if x.role != Some(Role::Collector) {
                    format!("{} ({role})", x.name)
                } else {
                    x.name.clone()
                };
                (x.user_id.clone(), label)
            })
            .collect();
        sort_takers(&mut list, &s.me.user_id);
        list
    }

    /// The collector menu's people with how many clients each collects
    /// from: worked out once per screen, then given to every row's menu.
    pub(crate) fn collector_people(&self) -> Vec<(String, String, String)> {
        let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for c in self.cloud_copy().map_or(&[][..], |s| s.clients.as_slice()) {
            if let Some(u) = c.collector_id.as_deref() {
                *counts.entry(u).or_default() += 1;
            }
        }
        self.takers()
            .into_iter()
            .map(|(user, name)| {
                let hint = crate::ui::pick_rows::clients_count(counts.get(user.as_str()).copied().unwrap_or(0));
                (user, name, hint)
            })
            .collect()
    }

    /// Who collects from a client, as a menu that changes it: nobody first,
    /// then `people` (from [`Self::collector_people`]) with their clients
    /// (P1-7a, the web's order).
    pub(crate) fn collector_menu(
        &self,
        id: impl Into<ElementId>,
        client: i64,
        people: &[(String, String, String)],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let current = self.cloud_copy().and_then(|s| s.collector_of(client)).map(str::to_string);
        let nobody = DropdownItem::new(
            t("No collector", "Sin cobrador"),
            cx.listener(move |this, _, w, cx| this.assign_clients(vec![client], None, w, cx)),
        )
        .selected(current.is_none());
        let people = people.iter().map(|(user, name, hint)| {
            let selected = current.as_deref() == Some(user.as_str());
            let user = user.clone();
            DropdownItem::new(name.clone(), cx.listener(move |this, _, w, cx| this.assign_clients(vec![client], Some(user.clone()), w, cx)))
                .hint(hint.clone())
                .selected(selected)
        });
        let items: Vec<DropdownItem> = std::iter::once(nobody).chain(people).collect();
        Dropdown::new(id).small().label(self.collector_label(current.as_deref())).items(items).into_any_element()
    }

    pub(crate) fn assign_clients(&mut self, clients: Vec<i64>, collector: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let who = self.collector_label(collector.as_deref());
        match self.save(Change::AssignClients { clients, collector }, window, cx) {
            Ok(_) => self.notify_success(tr!("Now collected by {who}.", "Ahora lo cobra {who}."), window, cx),
            Err(e) => {
                let msg = self.error_message(&e);
                self.notify_error(msg, window, cx);
            }
        }
        cx.notify();
    }

    fn confirm_pending(&mut self, ids: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let n = ids.len();
        for id in ids {
            self.motion.mark_deciding(id.clone());
            if let Err(e) = self.save(Change::ConfirmPending { pending: id }, window, cx) {
                let msg = self.error_message(&e);
                self.notify_error(msg, window, cx);
                return;
            }
        }
        self.notify_success(
            if n == 1 {
                t("Payment confirmed. It counts from the day it was collected.", "Pago confirmado. Cuenta desde el día en que se cobró.")
                    .to_string()
            } else {
                tr!("{n} payments confirmed.", "{n} pagos confirmados.")
            },
            window,
            cx,
        );
        cx.notify();
    }

    /// The cloud id of a waiting payment, by its receipt number.
    pub(crate) fn waiting_pending_id(&self, number: i64) -> Option<String> {
        self.cloud_copy()?.waiting().find(|p| p.record_no == number).map(|p| p.id.clone())
    }

    /// Payments decided here whose rows fold away now. None when this PC
    /// follows no business.
    fn folding_pending(&mut self) -> Option<Vec<String>> {
        let waiting: Vec<String> = self.cloud_copy()?.waiting().map(|p| p.id.clone()).collect();
        Some(self.motion.folding(|id| waiting.iter().any(|w| w == id)))
    }

    /// A waiting payment's row that rises in as row `i`, or folds away once
    /// it was decided.
    fn pending_row_in(&self, p: &Palette, r: &Row, decide: bool, i: usize, folding: &[String], cx: &mut Context<Self>) -> AnyElement {
        let row = self.pending_row(p, r, decide, i == 0, cx);
        let id = SharedString::from(format!("pending-{}", r.pending.id));
        if folding.contains(&r.pending.id) {
            crate::ui::kit::motion::fold_away(row, id)
        } else {
            crate::ui::kit::motion::row_in(row, id, i, None)
        }
    }

    /// One payment that waits (or was decided), as the web's list row
    /// (`.list-row` in ConfirmScreen, collect.tsx): the client's face, name
    /// and "Loan #n · day", then the amount and Receipt, Reject and Confirm
    /// (or its status). `first` leaves out the rule above it.
    fn pending_row(&self, p: &Palette, r: &Row, decide: bool, first: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let money = self.settings().money();
        let ds = self.settings().date_style;
        let x = &r.pending;
        let name = match r.client {
            Some(c) => self.snap.client_name(c).to_string(),
            None => t("Client deleted", "Cliente eliminado").to_string(),
        };
        let mut sub = vec![
            match r.loan {
                Some(l) => {
                    let id = self.snap.loan_label(l);
                    tr!("Loan {id}", "Préstamo {id}")
                }
                None => t("Loan deleted", "Préstamo eliminado").to_string(),
            },
            ds.format(x.paid_on.0),
        ];
        if x.status == "rejected" {
            sub.push(format!("“{}”", x.reason));
        }
        let id = x.id.clone();
        let own = x.id.clone();
        let number = x.record_no;
        let status = match x.status.as_str() {
            "confirmed" => pill(p, t("Confirmed", "Confirmado"), Tone::Positive),
            "rejected" => pill(p, t("Rejected", "Rechazado"), Tone::Negative),
            _ => pill(p, t("Waiting for confirmation", "Esperando confirmación"), Tone::Warning),
        };
        let waiting = x.status == "waiting";
        let confirmable = r.confirmable();
        h_flex()
            .id(("pending", number as u64))
            .gap(px(12.))
            .px(px(16.))
            .py(px(12.))
            .min_h(px(60.))
            .when(!first, |d| d.border_t_1().border_color(p.rule))
            .child(avatar(p, &name, r.client.unwrap_or(0), 36.))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().typeset(text::READING).font_weight(FontWeight::MEDIUM).text_color(p.text).truncate().child(sel(name)))
                    .child(
                        div()
                            .typeset(text::LABEL)
                            .font_weight(FontWeight::NORMAL)
                            .text_color(p.muted)
                            .truncate()
                            .child(sel(sub.join(" · "))),
                    ),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap(px(10.))
                    .child(
                        div()
                            .typeset(text::READING)
                            .font_weight(FontWeight::SEMIBOLD)
                            .font_features(tabular())
                            .whitespace_nowrap()
                            .text_color(p.text)
                            .child(sel(money.format(x.amount))),
                    )
                    .when(!decide || !waiting, |d| d.child(status))
                    .when(decide && waiting, |d| {
                        let rid = id.clone();
                        d.child(
                            h_flex()
                                .gap(px(6.))
                                // A receipt names the loan, so none without it.
                                .when(confirmable, |d| {
                                    d.child(
                                        Button::new(("pend-receipt", number as u64))
                                            .ghost()
                                            .small()
                                            .icon(IconName::Printer)
                                            .tooltip(t("Receipt (pending confirmation)", "Recibo (pendiente de confirmación)"))
                                            .on_click(cx.listener(move |this, _, w, cx| {
                                                cx.stop_propagation();
                                                this.open_pending_receipt(&rid, w, cx)
                                            })),
                                    )
                                })
                                .child(Button::new(("pend-reject", number as u64)).ghost().small().label(t("Reject", "Rechazar")).on_click(
                                    cx.listener(move |this, _, w, cx| this.open_reason_form(ReasonKind::RejectPending(number), w, cx)),
                                ))
                                // Only a payment whose loan is still here can be confirmed.
                                .when(confirmable, |d| {
                                    d.child(
                                        Button::new(("pend-confirm", number as u64))
                                            .primary()
                                            .small()
                                            .label(t("Confirm", "Confirmar"))
                                            .on_click(cx.listener(move |this, _, w, cx| this.confirm_pending(vec![id.clone()], w, cx))),
                                    )
                                }),
                        )
                    })
                    // A collector's own waiting payment still has its receipt
                    // (none once its loan was deleted).
                    .when(!decide && waiting && confirmable, |d| {
                        let rid = own.clone();
                        d.child(
                            Button::new(("pend-receipt", number as u64))
                                .ghost()
                                .small()
                                .icon(IconName::Printer)
                                .tooltip(t("Receipt (pending confirmation)", "Recibo (pendiente de confirmación)"))
                                .on_click(cx.listener(move |this, _, w, cx| {
                                    cx.stop_propagation();
                                    this.open_pending_receipt(&rid, w, cx)
                                })),
                        )
                    }),
            )
    }

    /// Payments › To confirm in the web's look (ConfirmScreen, embedded):
    /// what waits and its total, the explanation, one card per collector
    /// ("holds" their total, Confirm all), then the ones decided lately. A
    /// collector sees their own collected payments instead.
    pub(crate) fn confirm_card(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use super::next_parts::{card, empty_line, head};
        let folding = self.folding_pending()?;
        let snap = self.cloud_copy()?;
        let p = palette(cx);
        let money = self.settings().money();
        if snap.me.role == Role::Collector {
            return Some(self.my_confirm_view(snap, &p, cx));
        }
        // Just confirmed or rejected: still listed, folding away.
        let mut waiting = rows(snap, |x| x.status == "waiting" || folding.contains(&x.id));
        waiting.sort_by_key(|r| r.pending.created_at);
        let mut decided = rows(snap, |x| x.status != "waiting" && !folding.contains(&x.id));
        decided.sort_by_key(|r| std::cmp::Reverse(r.pending.decided_at.unwrap_or(0)));
        let decide = decides(snap.me.role, self.cloud.as_ref().is_some_and(|c| c.online));
        let open: Vec<&Row> = waiting.iter().filter(|r| r.pending.status == "waiting" && !folding.contains(&r.pending.id)).collect();
        let mut parts: Vec<AnyElement> = vec![
            summary_line(&p, &money, &open),
            info_banner(
                &p,
                // Someone who only looks (an accountant) is not told to confirm.
                if snap.me.role.allows(Need::PaymentsConfirm) {
                    t(
                        "A collector's payment doesn't count until you confirm the money reached you: the balance, overdue and totals stay as they were. Once confirmed it counts from the day it was collected, so the client isn't charged late fees for the wait. Rejected, it is removed and the collector is told why.",
                        "El pago de un cobrador no cuenta hasta que confirmes que el dinero te llegó: el saldo, el atraso y los totales quedan igual. Al confirmarlo cuenta desde el día en que se cobró, así que al cliente no se le cobra mora por la espera. Si lo rechazas, se quita y el cobrador sabe por qué.",
                    )
                } else {
                    t(
                        "A collector's payment doesn't count until the office confirms the money reached it: the balance, overdue and totals stay as they were. Once confirmed it counts from the day it was collected.",
                        "El pago de un cobrador no cuenta hasta que la oficina confirme que el dinero le llegó: el saldo, el atraso y los totales quedan igual. Al confirmarlo cuenta desde el día en que se cobró.",
                    )
                },
            ),
        ];
        if waiting.is_empty() {
            parts.push(
                card()
                    .child(empty_line(
                        &p,
                        "check",
                        t("No payments waiting for confirmation.", "No hay pagos esperando confirmación.").into(),
                    ))
                    .into_any_element(),
            );
        }
        let mut people: Vec<String> = Vec::new();
        for r in &waiting {
            if !people.contains(&r.pending.collected_by) {
                people.push(r.pending.collected_by.clone());
            }
        }
        // B3: a payment whose loan was deleted can only be rejected.
        if decide && waiting.iter().any(|r| !r.confirmable()) {
            parts.push(info_banner(
                &p,
                t(
                    "A payment whose loan was deleted can't be confirmed. Check it with the collector, then reject it with the reason.",
                    "Un pago cuyo préstamo se eliminó no se puede confirmar. Revísalo con el cobrador y luego recházalo con el motivo.",
                ),
            ));
        }
        for (gi, who) in people.iter().enumerate() {
            let group: Vec<&Row> = waiting.iter().filter(|r| &r.pending.collected_by == who).collect();
            let name = group[0].pending.collector_name.clone();
            // Rows folding away are decided already: not counted, not confirmed again.
            let (ids, held) = still_open(&group, &folding);
            let held = money.format(held);
            let many = ids.len();
            let title = h_flex().gap(px(6.)).child(sel(name)).child(
                div()
                    .typeset(text::LABEL)
                    .font_weight(FontWeight::NORMAL)
                    .font_features(tabular())
                    .text_color(p.muted)
                    .child(sel(tr!("· holds {held}", "· tiene {held}"))),
            );
            let all = (decide && many > 1).then(|| {
                Button::new(("pend-all", gi as u64))
                    .primary()
                    .small()
                    .label(tr!("Confirm all {many}", "Confirmar los {many}"))
                    .on_click(cx.listener(move |this, _, w, cx| this.confirm_pending(ids.clone(), w, cx)))
                    .into_any_element()
            });
            let list: Vec<AnyElement> =
                group.into_iter().enumerate().map(|(i, r)| self.pending_row_in(&p, r, decide, i, &folding, cx)).collect();
            parts.push(card().child(head(&p, title, all)).child(v_flex().pb(px(6.)).children(list)).into_any_element());
        }
        parts.extend(self.decided_card(&p, &decided, cx));
        Some(v_flex().gap(px(14.)).children(parts).into_any_element())
    }

    /// A collector's part of Payments › To confirm: their own collected
    /// payments (the cloud sends them no one else's), what still waits for
    /// the office and what it decided lately. No Confirm or Reject: only the
    /// status, and the receipt of one that waits.
    fn my_confirm_view(&self, snap: &Snapshot, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        use super::next_parts::{card, empty_line, head};
        let money = self.settings().money();
        let mut waiting = rows(snap, |x| x.status == "waiting");
        waiting.sort_by_key(|r| r.pending.created_at);
        let mut decided = rows(snap, |x| x.status != "waiting");
        decided.sort_by_key(|r| std::cmp::Reverse(r.pending.decided_at.unwrap_or(0)));
        let open: Vec<&Row> = waiting.iter().collect();
        let list = if waiting.is_empty() {
            empty_line(p, "check", t("No payments waiting for confirmation.", "No hay pagos esperando confirmación.").into())
        } else {
            let items: Vec<AnyElement> =
                waiting.iter().enumerate().map(|(i, r)| self.pending_row(p, r, false, i == 0, cx).into_any_element()).collect();
            v_flex().pb(px(6.)).children(items).into_any_element()
        };
        let mut parts: Vec<AnyElement> = vec![
            summary_line(p, &money, &open),
            info_banner(
                p,
                t(
                    "They count once the office confirms the money reached them; until then the loan's balance doesn't change.",
                    "Cuentan cuando la oficina confirme que el dinero le llegó; mientras tanto el saldo del préstamo no cambia.",
                ),
            ),
            card().child(head(p, t("My collected payments", "Mis cobros"), None)).child(list).into_any_element(),
        ];
        parts.extend(self.decided_card(p, &decided, cx));
        v_flex().gap(px(14.)).children(parts).into_any_element()
    }

    /// "Decided in the last 30 days": the payments confirmed or rejected
    /// lately, with their status (nothing left to decide).
    fn decided_card(&self, p: &Palette, decided: &[Row], cx: &mut Context<Self>) -> Option<AnyElement> {
        use super::next_parts::{card, head};
        if decided.is_empty() {
            return None;
        }
        let items: Vec<AnyElement> =
            decided.iter().enumerate().map(|(i, r)| self.pending_row(p, r, false, i == 0, cx).into_any_element()).collect();
        Some(
            card()
                .child(head(p, t("Decided in the last 30 days", "Decididos en los últimos 30 días"), None))
                .child(v_flex().pb(px(6.)).children(items))
                .into_any_element(),
        )
    }

    /// How many waiting payments the lists show (a payment whose loan or
    /// client was deleted still shows, and counts, until it is rejected).
    pub(crate) fn waiting_shown(&self) -> usize {
        self.cloud_copy().map_or(0, |s| rows(s, |x| x.status == "waiting").len())
    }

    /// Overview › My recent payments (overview.tsx `mineList`): a
    /// collector's latest six collected payments, waiting or decided, each
    /// opening its loan (one whose loan was deleted opens nothing).
    pub(crate) fn mine_card(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        use super::next_parts::{card, empty_line, head};
        let list = self.cloud_copy().map(|s| newest(rows(s, |_| true), 6)).unwrap_or_default();
        let body = if list.is_empty() {
            empty_line(
                p,
                "receipt",
                t(
                    "Payments you collect show here until the office confirms them.",
                    "Los cobros que hagas aparecen aquí hasta que la oficina los confirme.",
                )
                .into(),
            )
        } else {
            let hover = p.hover;
            let items: Vec<AnyElement> = list
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let row = self.pending_row(p, r, false, i == 0, cx);
                    // A payment whose loan was deleted has no page to open.
                    match r.loan {
                        Some(loan) => row
                            .cursor_pointer()
                            .hover(move |d| d.bg(hover))
                            .on_click(cx.listener(move |this, _, w, cx| this.open_row(Route::Loan(loan), w, cx)))
                            .into_any_element(),
                        None => row.into_any_element(),
                    }
                })
                .collect();
            v_flex().pb(px(6.)).children(items).into_any_element()
        };
        card().child(head(p, t("My recent payments", "Mis cobros recientes"), None)).child(body).into_any_element()
    }

    /// The loan page: its collected payments still waiting for an admin.
    pub(crate) fn pending_on_loan(&mut self, loan: i64, cx: &mut Context<Self>) -> Option<AnyElement> {
        let folding = self.folding_pending()?;
        let snap = self.cloud_copy()?;
        let list = rows(snap, |x| x.status == "waiting" || folding.contains(&x.id));
        let list: Vec<Row> = list.into_iter().filter(|r| r.loan == Some(loan)).collect();
        if list.is_empty() {
            return None;
        }
        let p = palette(cx);
        let decide = decides(snap.me.role, self.cloud.as_ref().is_some_and(|c| c.online));
        let items: Vec<_> = list.iter().enumerate().map(|(i, r)| self.pending_row_in(&p, r, decide, i, &folding, cx)).collect();
        Some(
            v_flex()
                .child(caption(
                    &p,
                    t(
                        "Collected, waiting for confirmation: not counted in the balance yet.",
                        "Cobrados, esperando confirmación: aún no cuentan en el saldo.",
                    ),
                ))
                .children(items)
                .into_any_element(),
        )
    }

    /// Overview: payments that wait for someone, with the way to them.
    pub(crate) fn pending_banner(&self, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let snap = self.cloud_copy()?;
        let waiting = rows(snap, |x| x.status == "waiting");
        if waiting.is_empty() {
            return None;
        }
        let money = self.settings().money();
        let sum = money.format(waiting.iter().map(|r| r.pending.amount).sum());
        let n = waiting.len();
        let collector = snap.me.role == Role::Collector;
        let looks = !collector && !snap.me.role.allows(Need::PaymentsConfirm);
        let line = if collector {
            tr!(
                "{n} of your payments, {sum}, wait for the office to confirm them.",
                "{n} de tus cobros, {sum}, esperan que la oficina los confirme."
            )
        } else if looks {
            tr!(
                "{n} collected payment(s), {sum}, wait for the office to confirm them.",
                "{n} pago(s) cobrado(s), {sum}, esperan que la oficina los confirme."
            )
        } else {
            tr!(
                "{n} collected payment(s), {sum}, wait for you to confirm the money reached you.",
                "{n} pago(s) cobrado(s), {sum}, esperan que confirmes que el dinero te llegó."
            )
        };
        let (bg, ink) = tone_colors(p, Tone::Warning);
        Some(
            h_flex()
                .gap(px(space::M))
                .px(px(space::L))
                .py(px(space::M))
                .rounded(px(RADIUS_CONTROL))
                .bg(bg)
                .child(icon(IconName::Wallet, ink, 16.))
                .child(div().flex_1().min_w_0().text_color(ink).font_features(tabular()).child(sel(line)))
                .child(
                    Button::new("pending-review")
                        .small()
                        .label(if collector || looks { t("See them", "Verlos") } else { t("Review", "Revisar") })
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.show_confirm_tab = true;
                            this.navigate(Route::Payments, w, cx)
                        })),
                )
                .into_any_element(),
        )
    }

    pub(crate) fn open_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = cx.entity().downgrade();
        let fresh: Vec<String> = self.messages().iter().filter(|m| m.read_at.is_none()).map(|m| m.id.clone()).collect();
        let view = cx.new(|_| Bell { app, fresh });
        self.read_messages();
        window.open_dialog(cx, move |dialog, _, cx| {
            let p = palette(cx);
            let dialog = dialog.entrance(gpui_kit::component::dialog::DialogEntrance::FadeSlide);
            crate::ui::forms::sheet::frame_open(dialog, t("Messages", "Mensajes"), 560., &p)
                .child(crate::ui::forms::sheet::body(view.clone(), &p))
        });
    }
}

/// Stands in for payment lists a collector's switches hide.
pub(crate) fn history_hidden(p: &Palette) -> AnyElement {
    empty_state(
        p,
        IconName::Receipt,
        t("Payment history is hidden", "El historial de pagos está oculto"),
        t("An admin chose not to show it to your account.", "Un administrador decidió no mostrarlo en tu cuenta."),
        None,
    )
    .into_any_element()
}

fn caption(p: &Palette, s: &str) -> Div {
    div().px(px(space::XL)).py(px(space::S)).typeset(text::CAPTION).text_color(p.muted).child(s.to_string())
}

/// A message's words, in this PC's language.
pub(crate) fn message_text(m: &Message, app: &VzApp) -> String {
    let money = app.settings().money();
    let ds = app.settings().date_style;
    let who = match m.client_names.len() {
        0..=3 => m.client_names.join(", "),
        n => {
            let more = n - 3;
            let first = m.client_names[..3].join(", ");
            tr!("{first} and {more} more", "{first} y {more} más")
        }
    };
    let amount = m.amount.map(|a| money.format(a)).unwrap_or_default();
    let due = m.due_on.map(|d| ds.format(d.0)).unwrap_or_default();
    let from = &m.from_name;
    let reason = m.reason.clone().unwrap_or_default();
    match m.kind.as_str() {
        "due_unassigned" => tr!("{who} pays {amount} on {due} and has no collector.", "{who} paga {amount} el {due} y no tiene cobrador."),
        "assigned" => {
            let n = m.client_names.len();
            if n == 1 {
                tr!("You were given a client: {who}.", "Te asignaron un cliente: {who}.")
            } else {
                tr!("You were given {n} clients: {who}.", "Te asignaron {n} clientes: {who}.")
            }
        }
        "unassigned" => tr!("No longer your clients: {who}.", "Ya no son tus clientes: {who}."),
        "collected" => {
            tr!(
                "{from} collected {amount} from {who}. It counts once you confirm it.",
                "{from} cobró {amount} a {who}. Cuenta cuando lo confirmes."
            )
        }
        "confirmed" => tr!("Your {amount} from {who} was confirmed.", "Se confirmó tu cobro de {amount} a {who}."),
        "rejected" => tr!("Your {amount} from {who} was rejected: “{reason}”", "Se rechazó tu cobro de {amount} a {who}: «{reason}»"),
        _ => String::new(),
    }
}

/// A message's button: closes the window and opens the page it names. For
/// a client without a collector, the Clients list shows only those.
fn go_from_message(weak: WeakEntity<VzApp>, route: Route) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, window, cx| {
        window.close_dialog(cx);
        let _ = weak.update(cx, |app, cx| {
            if route == Route::Clients {
                app.update_settings(
                    |s| {
                        s.clients_filter =
                            crate::services::list_filters::ClientsBy { collectors: vec!["none".into()], ..Default::default() }
                    },
                    window,
                    cx,
                );
            }
            app.navigate(route, window, cx);
        });
    }
}

/// One message in the web's look (`.list.messages`): its tinted
/// icon, the words at reading size and when, under a rule; new ones tinted.
fn message_row(
    p: &Palette,
    i: usize,
    fresh: bool,
    (bg, ink, glyph): (Hsla, Hsla, &'static str),
    (words, when): (String, String),
    button: Option<AnyElement>,
) -> Div {
    h_flex()
        .items_start()
        .gap(px(12.))
        .px(px(16.))
        .py(px(12.))
        .min_h(px(60.))
        .when(i > 0, |d| d.border_t_1().border_color(p.rule))
        .when(fresh, |d| d.bg(p.accent_tint))
        .child(
            h_flex()
                .flex_none()
                .size(px(30.))
                .rounded(px(9.))
                .bg(bg)
                .justify_center()
                .child(crate::ui::web_icon::web_icon(glyph, ink, 15.)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().typeset(text::READING).text_color(p.text).child(sel(words)))
                .child(div().typeset(text::LABEL).font_weight(FontWeight::NORMAL).text_color(p.muted).child(when))
                .children(button),
        )
}

/// The messages dialog.
pub struct Bell {
    app: WeakEntity<VzApp>,
    /// The ones that were new when it opened stay marked while it's open.
    fresh: Vec<String>,
}

impl Render for Bell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let Some(app) = self.app.upgrade() else { return div().into_any_element() };
        let a = app.read(cx);
        let manage = a.can(Need::PaymentsConfirm);
        let ds = a.settings().date_style;
        let waiting: Vec<String> = a.cloud_copy().map(|s| s.waiting().map(|x| x.id.clone()).collect()).unwrap_or_default();
        let messages = a.messages().to_vec();
        if messages.is_empty() {
            // The web's `Empty`: the bell, faint, over the words.
            return v_flex()
                .items_center()
                .gap(px(8.))
                .px(px(16.))
                .py(px(28.))
                .child(crate::ui::web_icon::web_icon("bell", p.faint, 28.))
                .child(div().typeset(text::BODY).text_color(p.muted).child(t("No messages.", "No hay mensajes.")))
                .into_any_element();
        }
        let items: Vec<AnyElement> = messages
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let words = message_text(m, a);
                let when = chrono::DateTime::from_timestamp_millis(m.created_at)
                    .map(|d| {
                        let d = d.with_timezone(&chrono::Local);
                        format!("{} · {}", ds.format(d.date_naive()), d.format("%H:%M"))
                    })
                    .unwrap_or_default();
                let (tone, web) = match m.kind.as_str() {
                    "due_unassigned" => (Tone::Warning, "clock"),
                    "collected" => (Tone::Accent, "wallet"),
                    "confirmed" => (Tone::Positive, "check"),
                    "rejected" => (Tone::Negative, "close"),
                    _ => (Tone::Accent, "users"),
                };
                let (bg, ink) = tone_colors(&p, tone);
                let action: Option<(&'static str, Route)> = match m.kind.as_str() {
                    "due_unassigned" if manage => Some((t("Assign a collector", "Asignar cobrador"), Route::Clients)),
                    "collected" if manage && m.pending_id.as_ref().is_some_and(|id| waiting.contains(id)) => {
                        Some((t("Review and confirm", "Revisar y confirmar"), Route::Payments))
                    }
                    _ => None,
                };
                let weak = self.app.clone();
                let button = action.map(|(label, route)| {
                    let button = Button::new(("msg-go", i as u64)).size(crate::ui::kit::ButtonSize::Medium).label(label);
                    let button = if route == Route::Clients { button.primary() } else { button };
                    h_flex().pt(px(8.)).child(button.on_click(go_from_message(weak, route))).into_any_element()
                });
                message_row(&p, i, self.fresh.contains(&m.id), (bg, ink, web), (words, when), button).into_any_element()
            })
            .collect();
        v_flex()
            .id("bell-list")
            .max_h(px(520.))
            .overflow_y_scroll()
            .children(crate::ui::kit::motion::rise_rows("bell-in", items))
            .into_any_element()
    }
}

/// The person here first, then the others A to Z by name, case ignored.
fn sort_takers(list: &mut [(String, String)], me: &str) {
    list.sort_by(|(a, x), (b, y)| (a != me).cmp(&(b != me)).then_with(|| x.to_lowercase().cmp(&y.to_lowercase())));
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn the_person_here_comes_first_then_the_others_a_to_z() {
        let mut list: Vec<(String, String)> = [("u3", "bruno"), ("me", "You (owner)"), ("u1", "Carla"), ("u2", "Ana")]
            .iter()
            .map(|(u, n)| (u.to_string(), n.to_string()))
            .collect();
        sort_takers(&mut list, "me");
        let order: Vec<&str> = list.iter().map(|(u, _)| u.as_str()).collect();
        assert_eq!(order, ["me", "u2", "u3", "u1"]);
    }

    fn row(id: &str, amount: i64) -> Row {
        let pending: Pending = serde_json::from_value(serde_json::json!({
            "_id": id, "loanId": "l1", "clientId": "c1", "recordNo": 1, "paidOn": "2026-11-01", "amount": amount, "notes": "",
            "collectedBy": "u1", "collectorName": "Ana", "status": "waiting", "reason": "", "createdAt": 0
        }))
        .unwrap();
        Row { pending, loan: Some(1), client: Some(1) }
    }

    #[test]
    fn only_those_who_may_confirm_get_the_buttons_and_only_online() {
        for (role, yes) in
            [(Role::Owner, true), (Role::Admin, true), (Role::Manager, true), (Role::Accountant, false), (Role::Collector, false)]
        {
            assert_eq!(decides(role, true), yes, "{role:?}");
            assert!(!decides(role, false), "{role:?} offline");
        }
    }

    #[test]
    fn my_recent_payments_are_the_newest_six() {
        let list: Vec<Row> = (0..8)
            .map(|i| {
                let mut r = row(&format!("p{i}"), 100);
                r.pending.created_at = [5, 1, 7, 3, 8, 2, 6, 4][i];
                r
            })
            .collect();
        let ids: Vec<String> = newest(list, 6).into_iter().map(|r| r.pending.id).collect();
        assert_eq!(ids, ["p4", "p2", "p6", "p0", "p7", "p3"]);
        assert!(newest(Vec::new(), 6).is_empty());
    }

    #[test]
    fn confirm_all_leaves_out_payments_folding_away() {
        let (a, b, c) = (row("p1", 100), row("p2", 250), row("p3", 50));
        let group = [&a, &b, &c];
        let (ids, held) = still_open(&group, &["p2".to_string()]);
        assert_eq!(ids, ["p1", "p3"]);
        assert_eq!(held, 150);
        let (ids, held) = still_open(&group, &[]);
        assert_eq!((ids.len(), held), (3, 400));
    }

    #[test]
    fn confirm_all_counts_but_never_confirms_a_payment_whose_loan_was_deleted() {
        let (a, mut b) = (row("p1", 100), row("p2", 250));
        b.loan = None;
        let (ids, held) = still_open(&[&a, &b], &[]);
        assert_eq!(ids, ["p1"]);
        assert_eq!(held, 350, "the collector still holds it");
    }

    use crate::sync::replica::tests::{book, snap};

    /// The test book with two payments a collector recorded: one on loan l3,
    /// one on a loan that was deleted since (`loan`), from client `client`.
    fn with_waiting(loan: &str, client: &str) -> Snapshot {
        let mut v = book();
        let pending = |id: &str, loan: &str, client: &str, no: f64, amount: f64| {
            serde_json::json!({
                "_id": id, "loanId": loan, "clientId": client, "recordNo": no, "paidOn": "2026-03-09",
                "amount": amount, "notes": "", "collectedBy": "u2", "collectorName": "Luis",
                "status": "waiting", "reason": "", "createdAt": 1773000000000.0
            })
        };
        v["pending"] = serde_json::json!([pending("pp1", "l3", "c7", 21.0, 5000.0), pending("pp2", loan, client, 22.0, 7000.0)]);
        snap(v)
    }

    fn waiting_rows(s: &Snapshot) -> Vec<Row> {
        rows(s, |p| p.status == "waiting")
    }

    #[test]
    fn a_waiting_payment_whose_loan_was_deleted_is_still_listed() {
        let s = with_waiting("l_gone", "c7");
        let list = waiting_rows(&s);
        assert_eq!(list.len(), 2, "never hidden while it waits");
        let gone = list.iter().find(|r| r.pending.id == "pp2").unwrap();
        assert_eq!(gone.loan, None);
        assert_eq!(gone.client, Some(7), "its client is still named");
        // Shown as the collector recorded it.
        assert_eq!((gone.pending.amount, gone.pending.collected_by.as_str(), gone.pending.record_no), (7000, "u2", 22));
        assert_eq!(gone.pending.collector_name, "Luis");
    }

    #[test]
    fn a_payment_whose_client_was_deleted_too_is_still_listed() {
        let s = with_waiting("l_gone", "c_gone");
        let gone = waiting_rows(&s).into_iter().find(|r| r.pending.id == "pp2").unwrap();
        assert_eq!((gone.loan, gone.client), (None, None));
    }

    #[test]
    fn only_payments_whose_loan_is_here_can_be_confirmed() {
        let s = with_waiting("l_gone", "c7");
        let list = waiting_rows(&s);
        let group: Vec<&Row> = list.iter().collect();
        assert_eq!(confirmable_ids(&group), ["pp1"], "Confirm all leaves out the one without a loan");
        assert!(list.iter().find(|r| r.pending.id == "pp1").unwrap().confirmable());
        assert!(!list.iter().find(|r| r.pending.id == "pp2").unwrap().confirmable(), "it can only be rejected");
    }

    #[test]
    fn the_list_counts_the_same_payments_as_the_overview() {
        let s = with_waiting("l_gone", "c_gone");
        let list = waiting_rows(&s);
        assert_eq!(list.len(), s.waiting().count());
        assert_eq!(list.iter().map(|r| r.pending.amount).sum::<i64>(), s.waiting().map(|p| p.amount).sum::<i64>());
    }
}
