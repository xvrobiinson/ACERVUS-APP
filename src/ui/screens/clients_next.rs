//! The native Clients list: the web's Clients
//! (Acervus-PWA-app src/screens/clients.tsx). The title with the count, a
//! search pill, the filter and New client, then one table: Client (face,
//! name, phone), Collector, Loans, Capital owed, Next payment, Status and
//! Last paid. Windows keeps its own: every column sorts, the collector is
//! picked right in the row, and the foot says how many are shown.

use std::collections::HashMap;

use chrono::NaiveDate;
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::clients::{ClientColumn, ClientStats};
use super::next_parts::{cell, emerald_button, face, num, page_head, table_card, table_head, table_line};
use crate::app::{Route, VzApp};
use crate::database::repositories::clients::Client;
use crate::domain::ledger::ContractStatus;
use crate::i18n::{count, t};
use crate::sync::wire::Need;
use crate::tr;
use crate::ui::components::sel;
use crate::ui::forms::filter::FilterPage;
use crate::ui::kit::Empty;
use crate::ui::kit::SortHeader;
use crate::ui::lists::{self, Key};
use crate::ui::theme::palette;
use crate::ui::web_icon::web_icon;

/// Below this content width the web drops its `wide-only` columns.
const WIDE: f32 = 700.;

/// One client's row: the ledger figures plus the web's three extras.
struct Row<'a> {
    client: &'a Client,
    stats: ClientStats,
    /// The capital still out on open loans (the web's "Capital owed").
    capital: i64,
    next_due: Option<NaiveDate>,
    last_paid: Option<NaiveDate>,
}

impl VzApp {
    pub(crate) fn render_clients_next(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let wide = self.content_width(window) >= WIDE;
        let money = self.settings().money();
        let ds = self.settings().date_style;
        let today = self.today;
        let query = self.client_search.read(cx).value().to_lowercase();
        let by = self.settings().clients_filter.clone();
        let cloud = self.cloud_copy();
        let team = self.manages_collectors();
        let show_collector = team && wide;
        // A collector whose payment history is hidden doesn't see when anyone paid.
        let history = self.view().history;
        let last_paid = if history { self.last_paid_by_client() } else { Default::default() };

        let mut rows: Vec<Row> = self
            .snap
            .clients
            .iter()
            .filter(|c| {
                let loans: Vec<_> = self.snap.book.loans.iter().filter(|l| l.client_id == c.id).map(|l| l.display_status(today)).collect();
                let collector = if team { cloud.and_then(|s| s.collector_of(c.id)) } else { None };
                let by = if team { by.clone() } else { crate::services::list_filters::ClientsBy { collectors: Vec::new(), ..by.clone() } };
                by.passes(crate::services::list_filters::client_status_key(&loans), collector, c.is_archived())
            })
            .filter(|c| {
                let opt = |v: &Option<String>| v.clone().unwrap_or_default();
                lists::matches(&query, &[&c.full_name, &opt(&c.phone), &opt(&c.email), &opt(&c.id_number), &opt(&c.address), &c.notes])
                    || self.snap.finds_client(c.id, &query)
            })
            .map(|c| self.client_row(c, &last_paid))
            .collect();
        lists::sort_rows(&mut rows, self.client_sort, |r, col| match col {
            ClientColumn::Name => Key::text(&r.client.full_name),
            ClientColumn::ActiveLoans => Key::Number(r.stats.total_loans as i64),
            ClientColumn::Owes => Key::Number(r.capital),
            ClientColumn::NextDue => Key::Date(r.next_due),
            ClientColumn::LastPaid if history => Key::Date(r.last_paid),
            ClientColumn::LastPaid => Key::text(&r.client.full_name),
            ClientColumn::Status => Key::Number(super::clients::status_rank(r.client, &r.stats)),
            ClientColumn::Borrowed => Key::Number(r.stats.borrowed),
            ClientColumn::InterestPaid => Key::Number(r.stats.interest_paid),
        });

        let running = rows.iter().filter(|r| r.stats.active_loans > 0).count();
        let sub = {
            let n = count(rows.len(), "client", "clients", "cliente", "clientes");
            tr!("{n} · {running} with loans running", "{n} · {running} con préstamos activos")
        };
        let header = page_head(&p, t("Clients", "Clientes"), Some(sub), Vec::new());
        let new_client = self.can(Need::ClientsAdd).then(|| {
            emerald_button(&p, "cl-next-new", Some("plus"), t("New client", "Nuevo cliente"), true)
                .tooltip(|w, cx| gpui_kit::component::tooltip::Tooltip::new("Ctrl+N").build(w, cx))
                .on_click(cx.listener(|this, _, w, cx| this.open_client_form(None, w, cx)))
        });
        let tools = h_flex()
            .flex_wrap()
            .gap(px(10.))
            .child(
                div()
                    .w_full()
                    .max_w(px(340.))
                    .child(Input::new(&self.client_search).prefix(web_icon("search", p.faint, 14.)).cleanable(true)),
            )
            .child(div().flex_none().child(self.filter_button(FilterPage::Clients, cx)))
            .child(div().flex_1())
            .children(new_client);

        let body = if self.snap.clients.is_empty() {
            // The first client: the old list's welcome, with its button.
            Empty::new(
                "users",
                t(
                    "Add the people you lend to. Each client keeps their loans, payments and notes together.",
                    "Agrega a las personas a quienes prestas. Cada cliente guarda juntos sus préstamos, pagos y notas.",
                ),
            )
            .title(t("No clients yet", "Aún no hay clientes"))
            .action(self.can(Need::ClientsAdd).then(|| {
                emerald_button(&p, "cl-next-first", None, t("Add your first client", "Agrega tu primer cliente"), false)
                    .on_click(cx.listener(|this, _, w, cx| this.open_client_form(None, w, cx)))
                    .into_any_element()
            }))
            .into_any_element()
        } else if rows.is_empty() {
            Empty::new("users", t("No client matches.", "Ningún cliente coincide.")).into_any_element()
        } else {
            let sort = self.client_sort;
            let sorter = |id: &'static str, label: &'static str, col: ClientColumn, cx: &mut Context<Self>| {
                SortHeader::new(id, label, col, sort).on_click(cx.listener(move |this, _, _, cx| {
                    this.client_sort = this.client_sort.toggle(col);
                    cx.notify();
                }))
            };
            let head = table_head(&p)
                .child(div().flex_1().min_w_0().child(sorter("cln-name", t("Client", "Cliente"), ClientColumn::Name, cx)))
                .when(show_collector, |d| d.child(cell(180.).child(crate::ui::components::th(&p, t("Collector", "Cobrador")))))
                .when(wide, |d| {
                    d.child(num(64.).child(sorter("cln-loans", t("Loans", "Préstamos"), ClientColumn::ActiveLoans, cx).right()))
                })
                .child(num(150.).child(sorter("cln-owed", t("Capital owed", "Capital adeudado"), ClientColumn::Owes, cx).right()))
                .when(wide, |d| d.child(cell(120.).child(sorter("cln-next", t("Next payment", "Próximo pago"), ClientColumn::NextDue, cx))))
                .child(cell(130.).child(sorter("cln-status", t("Status", "Estado"), ClientColumn::Status, cx)))
                .when(wide && history, |d| {
                    d.child(num(96.).child(sorter("cln-last", t("Last paid", "Último pago"), ClientColumn::LastPaid, cx).right()))
                });
            let day = |d: Option<NaiveDate>| d.map(|d| ds.format_short(d, today)).unwrap_or_else(|| "—".into());
            let people = if show_collector { self.collector_people() } else { Vec::new() };
            let pending = self.store.not_in_cloud(crate::sync::replica::Entity::Client).unwrap_or_default();
            let items = rows.iter().enumerate().map(|(i, r)| {
                let c = r.client;
                let id = c.id;
                // Not in the cloud's copy yet (P1-9b 2A).
                let waiting = pending.contains(&id);
                // The web shows the phone; Windows keeps the email beside it.
                let contact = if waiting {
                    t("Saved on this PC · not synced yet", "Guardado en esta PC · sin sincronizar").to_string()
                } else {
                    [c.phone.clone(), c.email.clone()].into_iter().flatten().collect::<Vec<_>>().join(" · ")
                };
                let menu = show_collector.then(|| self.collector_menu(("cln-collector", id as u64), id, &people, cx));
                let row = table_line(&p, ("cln-row", id as u64), i == 0)
                    .child(
                        h_flex().flex_1().min_w_0().gap(px(10.)).child(face(&p, &c.full_name)).child(
                            v_flex()
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(if c.is_archived() { p.muted } else { p.text })
                                        .child(sel(c.full_name.clone())),
                                )
                                .when(!contact.is_empty(), |d| {
                                    d.child(div().truncate().text_size(px(12.)).text_color(p.muted).child(sel(contact)))
                                }),
                        ),
                    )
                    .when_some(menu, |d, menu| {
                        // Picking a collector doesn't open the client.
                        d.child(cell(180.).id(("cln-collector-cell", id as u64)).on_click(|_, _, cx| cx.stop_propagation()).child(menu))
                    })
                    .when(wide, |d| d.child(num(64.).child(sel(r.stats.total_loans.to_string()))))
                    .child(num(150.).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(sel(money.format(r.capital))))
                    .when(wide, |d| d.child(cell(120.).whitespace_nowrap().text_color(p.muted).child(sel(day(r.next_due)))))
                    .child(cell(130.).child(if waiting {
                        self.pending_mark(&p, ("cln-pending", id as u64), cx)
                    } else {
                        self.client_status_pill(&p, c, &r.stats).into_any_element()
                    }))
                    .when(wide && history, |d| d.child(num(96.).text_color(p.muted).child(sel(day(r.last_paid)))))
                    .on_click(cx.listener(move |this, _, w, cx| this.open_row(Route::Client(id), w, cx)));
                crate::ui::kit::motion::row_in(row, ("cln-in", id as u64), i, None)
            });
            v_flex()
                .child(head)
                .children(items)
                .child(div().px(px(16.)).py(px(10.)).border_t_1().border_color(p.rule).text_size(px(12.)).text_color(p.faint).child(sel({
                    let n = rows.len();
                    tr!("{n} shown", "{n} en la lista")
                })))
                .into_any_element()
        };
        let table = table_card(&p).child(body);

        v_flex()
            .gap(px(14.))
            .child(header)
            .child(tools)
            .children(self.filter_chips(FilterPage::Clients, cx))
            .child(table)
            .into_any_element()
    }

    /// The ledger figures for one client, plus capital owed, the next day
    /// a payment falls due on an open loan and the last day they paid.
    fn client_row<'a>(&self, client: &'a Client, last_paid: &HashMap<i64, NaiveDate>) -> Row<'a> {
        let today = self.today;
        let (mut capital, mut next_due) = (0, None::<NaiveDate>);
        for l in self.snap.book.loans.iter().filter(|l| l.client_id == client.id) {
            // The web's rule: every loan but a defaulted one (a paid-off one adds 0).
            if l.facts.status != ContractStatus::Defaulted {
                capital += l.position(today).principal_outstanding;
            }
            if l.facts.status == ContractStatus::Active
                && let Some(d) = l.delinquency(today).next_due
            {
                next_due = Some(next_due.map_or(d, |n| n.min(d)));
            }
        }
        Row { client, stats: self.client_stats(client.id), capital, next_due, last_paid: last_paid.get(&client.id).copied() }
    }

    /// The last day each client paid, in one pass over the payments. A
    /// reversed payment was never paid.
    fn last_paid_by_client(&self) -> HashMap<i64, NaiveDate> {
        let owner: HashMap<i64, i64> = self.snap.book.loans.iter().map(|l| (l.id, l.client_id)).collect();
        let mut last: HashMap<i64, NaiveDate> = HashMap::new();
        for x in self.snap.payments.iter().filter(|x| !x.is_reversed()) {
            if let Some(&client) = owner.get(&x.loan_id) {
                let d = last.entry(client).or_insert(x.paid_on);
                *d = (*d).max(x.paid_on);
            }
        }
        last
    }
}
