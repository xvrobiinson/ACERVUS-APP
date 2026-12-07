//! The native Client page: the web's client profile
//! (Acervus-PWA-app src/screens/client-page.tsx, client-page.css). A header
//! card with a deep green cover, the big initials and the client's status;
//! four figure cards; their loans beside payments by month; their payments
//! beside the details, the ID photo and the collector. Every action is the
//! app's own (edit, new loan, WhatsApp, receipts, the photo).

use chrono::{Datelike as _, NaiveDate};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::next_parts::{
    Figure, card, count_chip, date_tile, emerald_button, feed_row, figure_rows, head, paid_line, short_month, status_pill, sub_line,
    two_columns,
};
use crate::app::{Route, VzApp};
use crate::domain::ledger::{ContractStatus, DisplayStatus};
use crate::i18n::t;
use crate::sync::wire::Need;
use crate::tr;
use crate::ui::components::sel;
use crate::ui::kit::Empty;
use crate::ui::theme::{Elevation, Palette, elevation, font, palette, tabular};
use crate::ui::web_icon::web_icon;

impl VzApp {
    pub(crate) fn render_client_next(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let Some(client) = self.snap.client(id).cloned() else {
            return self.render_client(id, window, cx);
        };
        let width = self.content_width(window);
        let money = self.settings().money();
        let ds = self.settings().date_style;
        let today = self.today;
        let st = self.client_stats(id);
        let view = self.view();
        let mut loans: Vec<_> = self.snap.book.loans.iter().filter(|l| l.client_id == id).collect();
        loans.sort_by_key(|l| (l.facts.status != ContractStatus::Active, std::cmp::Reverse(l.facts.start_date)));
        let open: Vec<_> = loans.iter().filter(|l| l.facts.status == ContractStatus::Active).collect();
        let late: Vec<_> = loans.iter().filter(|l| l.display_status(today) == DisplayStatus::Overdue).collect();
        let overdue: i64 = late.iter().map(|l| l.delinquency(today).overdue_amount).sum();
        // The next day something falls due, and everything due that day.
        let dues: Vec<(NaiveDate, i64)> = open
            .iter()
            .filter_map(|l| {
                let q = l.delinquency(today);
                q.next_due.map(|d| (d, q.next_due_amount))
            })
            .collect();
        let next = dues.iter().map(|d| d.0).min().map(|day| (day, dues.iter().filter(|d| d.0 == day).map(|d| d.1).sum::<i64>()));
        // Capital owed: the capital still out on every loan but a defaulted
        // one (the web's books.ts; a paid-off loan adds 0).
        let capital_owed: i64 =
            loans.iter().filter(|l| l.facts.status != ContractStatus::Defaulted).map(|l| l.position(today).principal_outstanding).sum();
        let loan_ids: Vec<i64> = loans.iter().map(|l| l.id).collect();
        let pays: Vec<_> = self.snap.payments.iter().rev().filter(|x| loan_ids.contains(&x.loan_id) && !x.is_reversed()).collect();

        // The back link.
        let back = h_flex()
            .id("cl-back")
            .h(px(32.))
            .gap(px(4.))
            .cursor_pointer()
            .text_size(px(13.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.muted)
            .child(web_icon("back", p.muted, 15.))
            .child(t("Clients", "Clientes"))
            .on_click(cx.listener(|this, _, w, cx| this.navigate(Route::Clients, w, cx)));

        // The header card.
        let pg = p.pages();
        let letters: String =
            client.full_name.split_whitespace().take(2).filter_map(|w| w.chars().next()).flat_map(char::to_uppercase).collect();
        let n_open = open.len();
        // Their own number (R6), once the book is numbered, as on the web.
        let line = crate::ui::pick_rows::client_line(self.snap.client_label(id), n_open);
        let since = NaiveDate::parse_from_str(client.created_at.get(..10).unwrap_or_default(), "%Y-%m-%d").ok().map(|d| {
            let d = ds.format(d);
            tr!("Client since {d}", "Cliente desde {d}")
        });
        let (status_bg, status_ink, status_words) = if !late.is_empty() {
            (p.negative_tint, p.negative, t("Late", "Atrasado"))
        } else if n_open > 0 {
            (pg.ok_bg, pg.ok_ink, t("All on time", "Todo al día"))
        } else {
            (p.raised, p.muted, t("No open loans", "Sin préstamos abiertos"))
        };
        let archived = client.is_archived();
        let wa = (!client.is_archived() && client.phone.is_some() && self.can(Need::PaymentsRecord)).then(|| {
            super::next_parts::soft_button(&p, "cl-wa", None, "WhatsApp")
                .on_click(cx.listener(move |this, _, w, cx| this.whatsapp_client(id, None, w, cx)))
                .into_any_element()
        });
        let edit = self.can(Need::Clients).then(|| {
            emerald_button(&p, "cl-edit", Some("settings"), t("Edit client", "Editar cliente"), false)
                .on_click(cx.listener(move |this, _, w, cx| this.open_client_form(Some(id), w, cx)))
                .into_any_element()
        });
        let narrow = width < 760.;
        let (wa, wa_narrow) = if narrow { (None, wa) } else { (wa, None) };
        let (edit, edit_narrow) = if narrow { (None, edit) } else { (edit, None) };
        // Half over the cover (client-page.css `.cl-avatar`: margin-top -44px).
        let face = div()
            .absolute()
            .top(px(92. - 44.))
            .left(px(24.))
            .size(px(88.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .border_4()
            .border_color(p.surface)
            .bg(linear_gradient(180., linear_color_stop(pg.face_from, 0.), linear_color_stop(pg.face_to, 1.)))
            .shadow(elevation(&p, Elevation::Raised))
            .text_size(px(28.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(pg.face_ink)
            .child(letters);
        let meta = h_flex()
            .flex_wrap()
            .gap(px(16.))
            .text_size(px(12.5))
            .text_color(p.muted)
            .children(client.phone.clone().map(|ph| h_flex().gap(px(4.)).child(web_icon("users", p.muted, 14.)).child(sel(ph))))
            .children(since.map(|s| h_flex().gap(px(4.)).child(web_icon("calendar", p.muted, 14.)).child(s)));
        let hero = v_flex()
            .relative()
            .rounded(px(24.))
            .bg(p.surface)
            .border_1()
            .border_color(p.card_edge())
            .shadow(elevation(&p, Elevation::Raised))
            .child(div().h(px(92.)).rounded_t(px(24.)).bg(pg.cover))
            .child(
                h_flex()
                    .items_end()
                    .gap(px(18.))
                    .pl(px(24. + 88. + 18.))
                    .pr(px(24.))
                    .pb(px(20.))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .pt(px(10.))
                            .gap(px(4.))
                            .child(
                                div()
                                    .truncate()
                                    .font_family(font::DISPLAY)
                                    .text_size(px(30.))
                                    .line_height(px(34.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text)
                                    .child(sel(client.full_name.clone())),
                            )
                            .child(div().text_size(px(13.5)).text_color(p.muted).child(line))
                            .child(meta)
                            .when(narrow, |d| {
                                d.child(
                                    h_flex()
                                        .flex_wrap()
                                        .mt(px(8.))
                                        .gap(px(8.))
                                        .child(status_pill(status_bg, status_ink, status_words))
                                        .children(wa_narrow)
                                        .children(edit_narrow),
                                )
                            }),
                    )
                    .when(!narrow, |d| {
                        d.child(
                            h_flex()
                                .flex_none()
                                .gap(px(8.))
                                .child(status_pill(status_bg, status_ink, status_words))
                                .children(wa)
                                .children(edit),
                        )
                    }),
            )
            .child(face);

        // The four figure cards; each opens what it is about, as today.
        let first = pays.last().map(|x| ds.format_short(x.paid_on, today));
        let n_pays = pays.len();
        let figures = vec![
            Figure {
                icon: "wallet",
                label: t("Capital owed", "Capital adeudado").into(),
                amount: money.format(capital_owed),
                color: None,
                lines: vec![(line_open(n_open), None)],
                alarm: false,
            },
            Figure {
                icon: "alert",
                label: t("Overdue", "Atrasado").into(),
                amount: money.format(overdue),
                color: (overdue > 0).then_some(p.negative),
                lines: vec![(
                    match late.len() {
                        0 => t("Nothing late", "Nada atrasado").to_string(),
                        1 => t("1 loan late", "1 préstamo atrasado").to_string(),
                        k => tr!("{k} loans late", "{k} préstamos atrasados"),
                    },
                    None,
                )],
                alarm: overdue > 0,
            },
            Figure {
                icon: "receipt",
                label: t("Paid to date", "Pagado a la fecha").into(),
                amount: if view.history { money.format(st.paid) } else { "—".into() },
                color: None,
                lines: vec![(
                    match first {
                        _ if !view.history => String::new(),
                        Some(f) => tr!("{n_pays} payment(s) since {f}", "{n_pays} pago(s) desde {f}"),
                        None => t("No payments yet", "Aún no hay pagos").to_string(),
                    },
                    None,
                )],
                alarm: false,
            },
            Figure {
                icon: "calendar",
                label: t("Next payment", "Próximo pago").into(),
                amount: next.map(|(_, a)| money.format(a)).unwrap_or_else(|| "—".into()),
                color: None,
                lines: vec![(next.map(|(d, _)| ds.format(d)).unwrap_or_else(|| t("Nothing to pay", "Nada por pagar").to_string()), None)],
                alarm: false,
            },
        ];
        let figures = figure_rows(&p, figures, width, if width >= 900. { 4 } else { 2 });

        // Their loans.
        let loan_rows: Vec<AnyElement> = loans
            .iter()
            .map(|l| {
                let lid = l.id;
                let pos = l.position(today);
                let q = l.delinquency(today);
                let status = l.display_status(today);
                let terms = self.snap.loan(lid).map(|x| x.terms.clone());
                let facts = terms
                    .map(|lt| {
                        let since = ds.format(lt.start_date);
                        let method = lt.method.label();
                        if view.rate {
                            format!("{method} · {} · {}", lt.rate_line(), tr!("since {since}", "desde {since}"))
                        } else {
                            tr!("since {since}", "desde {since}")
                        }
                    })
                    .unwrap_or_default();
                // The loan's reference leads its facts; the tile keeps its short "#03" (the web's).
                // With the amount lent hidden, the title already names the loan by it.
                let reference = self.snap.loan(lid).and_then(|x| x.reference.clone()).filter(|_| view.amount_lent);
                let facts = match reference {
                    Some(r) if facts.is_empty() => r,
                    Some(r) => format!("{r} · {facts}"),
                    None => facts,
                };
                let share = if l.facts.principal > 0 { (pos.principal_paid as f32 / l.facts.principal as f32).clamp(0., 1.) } else { 0. };
                let no = self.snap.loan_no(lid);
                h_flex()
                    .id(("cl-loan", lid as u64))
                    .mx(px(14.))
                    .px(px(16.))
                    .py(px(14.))
                    .gap(px(14.))
                    .rounded(px(16.))
                    .cursor_pointer()
                    .bg(p.raised)
                    .hover(|s| s.bg(p.hover))
                    .child(
                        h_flex()
                            .flex_none()
                            .size(px(40.))
                            .justify_center()
                            .rounded(px(12.))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border)
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child(format!("#{no}")),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .font_features(tabular())
                                    .text_color(p.text)
                                    .child(sel(if view.amount_lent {
                                        let lent = money.format(l.facts.principal);
                                        tr!("{lent} lent", "{lent} prestado")
                                    } else {
                                        let no = self.snap.loan_label(lid);
                                        tr!("Loan {no}", "Préstamo {no}")
                                    })),
                            )
                            .child(div().text_size(px(12.5)).text_color(p.muted).child(sel(facts)))
                            .when(view.amount_lent, |d| {
                                let pct = (share * 100.).round() as i64;
                                d.child(
                                    h_flex()
                                        .gap(px(10.))
                                        .mt(px(4.))
                                        .child(
                                            div()
                                                .w(px(220.))
                                                .max_w(relative(0.6))
                                                .h(px(6.))
                                                .rounded(px(3.))
                                                .bg(p.border)
                                                .child(div().h_full().w(relative(share)).rounded(px(3.)).bg(pg.bar)),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(p.muted)
                                                .child(tr!("{pct}% of capital paid back", "{pct}% del capital devuelto")),
                                        ),
                                )
                            }),
                    )
                    .child(
                        v_flex()
                            .flex_none()
                            .items_end()
                            .gap(px(4.))
                            .child(div().text_size(px(12.)).text_color(p.muted).child(t("To pay it off", "Para saldarlo")))
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .font_features(tabular())
                                    .text_color(p.text)
                                    .child(sel(money.format(pos.payoff()))),
                            )
                            .child(super::status_detail_pill(&p, status, &q, today)),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| this.open_row(Route::Loan(lid), w, cx)))
                    .into_any_element()
            })
            .collect();
        let next_line = next.map(|(d, a)| {
            let (d, a) = (ds.format(d), money.format(a));
            h_flex()
                .mx(px(14.))
                .mt(px(4.))
                .px(px(14.))
                .py(px(10.))
                .gap(px(8.))
                .rounded(px(12.))
                .border_1()
                .border_color(p.border)
                .text_size(px(13.))
                .text_color(p.muted)
                .child(web_icon("calendar", p.muted, 14.))
                .child(t("Next payment", "Próximo pago"))
                .child(div().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(d))
                .child(div().font_features(tabular()).child(sel(format!("· {a}"))))
        });
        let new_loan = (self.can(Need::Loans) && !client.is_archived()).then(|| {
            emerald_button(&p, "cl-new-loan", Some("plus"), t("New loan", "Nuevo préstamo"), true)
                .on_click(cx.listener(move |this, _, w, cx| this.open_loan_form(Some(id), w, cx)))
                .into_any_element()
        });
        let loans_card = card().child(
            v_flex()
                .pb(px(14.))
                .gap(px(6.))
                .child(head(&p, h_flex().gap(px(8.)).child(t("Loans", "Préstamos")).child(count_chip(&p, loans.len())), new_loan))
                .map(|d| {
                    if loan_rows.is_empty() {
                        d.child(Empty::new("loans", t("No loans yet.", "Aún no tiene préstamos.")).into_any_element())
                    } else {
                        d.children(loan_rows)
                    }
                })
                .children(next_line),
        );

        // Payments by month: six months and the next one due.
        // Payment history is hidden from some roles: then no chart either.
        let chart = if view.history { self.client_bars(&p, &pays, next) } else { super::collect::history_hidden() };
        let total = money.format(st.paid);
        let chart_card = card().child(
            v_flex()
                .child(head(
                    &p,
                    t("Payments by month", "Pagos por mes"),
                    view.history.then(|| {
                        div()
                            .text_size(px(13.))
                            .font_features(tabular())
                            .text_color(p.muted)
                            .child(sel(tr!("Total paid: {total}", "Total pagado: {total}")))
                            .into_any_element()
                    }),
                ))
                .child(chart),
        );

        // Their payments.
        let shown: Vec<AnyElement> = pays
            .iter()
            .take(6)
            .map(|x| {
                let (when, i, c) = (ds.format_short(x.paid_on, today), money.format(x.interest), money.format(x.principal));
                let line = if x.fee > 0 && view.late_fees {
                    let f = money.format(x.fee);
                    tr!("{when} · interest {i} · capital {c} · fee {f}", "{when} · interés {i} · capital {c} · cargo {f}")
                } else {
                    tr!("{when} · interest {i} · capital {c}", "{when} · interés {i} · capital {c}")
                };
                let lid = x.loan_id;
                feed_row(&p, ("cl-pay", x.id as u64))
                    .cursor_pointer()
                    .hover(|s| s.bg(p.hover))
                    .child(date_tile(&p, x.paid_on.day(), short_month(x.paid_on.month0())))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(paid_line(&p, t("Paid", "Pagó").into(), format!("+{}", money.format(x.amount))))
                            .child(sub_line(&p, line)),
                    )
                    .children(self.wa_receipt_button(x.id, cx))
                    .child(self.receipt_button(&p, x.id, cx))
                    .on_click(cx.listener(move |this, _, w, cx| this.open_row(Route::Loan(lid), w, cx)))
                    .into_any_element()
            })
            .collect();
        let all_link = (n_pays > 0).then(|| {
            div()
                .id("cl-all-pays")
                .cursor_pointer()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.accent_text)
                .child(tr!("All {n_pays} payments", "Los {n_pays} pagos"))
                .on_click(cx.listener(|this, _, w, cx| this.navigate(Route::Payments, w, cx)))
                .into_any_element()
        });
        let pays_card = card().child(v_flex().child(head(&p, t("Payments", "Pagos"), all_link)).map(|d| {
            if !view.history {
                d.child(super::collect::history_hidden())
            } else if shown.is_empty() {
                d.child(Empty::new("receipt", t("No payments yet.", "Aún no hay pagos.")).into_any_element())
            } else {
                d.child(v_flex().px(px(12.)).pt(px(4.)).pb(px(14.)).gap(px(8.)).children(shown))
            }
        }));

        // The side column: the collector, the details and the ID photo.
        let collector =
            self.manages_collectors().then(|| {
                card().child(
                    v_flex()
                        .pb(px(16.))
                        .child(head(&p, t("Collector", "Cobrador"), None))
                        .child(div().px(px(20.)).child(self.collector_menu("cl-next-collector", id, &self.collector_people(), cx))),
                )
            });
        let details = self.client_details(&p, &client, cx);
        let side = v_flex().gap(px(16.)).children(collector).children(details);

        let two = two_columns(width);
        let row = |a: AnyElement, b: AnyElement| -> AnyElement {
            if two {
                h_flex()
                    .items_stretch()
                    .gap(px(16.))
                    .child(div().flex().flex_col().flex_grow(1.55).flex_basis(px(0.)).min_w_0().child(a))
                    .child(div().flex().flex_col().flex_grow(1.).flex_basis(px(0.)).min_w_0().child(b))
                    .into_any_element()
            } else {
                v_flex().gap(px(16.)).child(a).child(b).into_any_element()
            }
        };
        // The web's notice on an archived client's page (P1-8b).
        let archived = archived.then(|| {
            crate::ui::kit::Banner::new(crate::ui::kit::BannerTone::Offline, t("Archived client.", "Cliente archivado.")).glyph("alert")
        });
        v_flex()
            .gap(px(16.))
            .child(back)
            .children(archived)
            .child(hero)
            .child(figures)
            .child(row(loans_card.into_any_element(), chart_card.into_any_element()))
            .child(row(pays_card.into_any_element(), side.into_any_element()))
            .into_any_element()
    }

    /// The client's payments by month (client-page.css `.cb-row`): six
    /// months to this one, plus the next month something falls due in.
    fn client_bars(
        &self,
        p: &Palette,
        pays: &[&crate::database::repositories::payments::Payment],
        next: Option<(NaiveDate, i64)>,
    ) -> AnyElement {
        let money = self.settings().money();
        let pg = p.pages();
        let today = self.today;
        let month = |d: NaiveDate| (d.year(), d.month0());
        let mut months: Vec<(i32, u32)> =
            (0..6).rev().map(|k| month(today.checked_sub_months(chrono::Months::new(k)).unwrap_or(today))).collect();
        let due = next.filter(|(d, _)| month(*d) > month(today)).map(|(d, a)| (month(d), a));
        if let Some((m, _)) = due {
            months.push(m);
        }
        let paid: Vec<i64> = months.iter().map(|m| pays.iter().filter(|x| month(x.paid_on) == *m).map(|x| x.amount).sum()).collect();
        let top = paid.iter().copied().max().unwrap_or(0).max(due.map(|d| d.1).unwrap_or(0));
        // The tallest bar reaches 84%; a small amount still shows (4%).
        let share = |v: i64| if v <= 0 || top <= 0 { 0. } else { (0.84 * v as f32 / top as f32).max(0.04) };
        let now = month(today);
        let bars = months.iter().zip(paid.iter()).map(|(m, v)| {
            let future = Some(*m) == due.map(|d| d.0);
            let current = *m == now;
            let h = if future { share(due.map(|d| d.1).unwrap_or(0)) } else { share(*v) };
            let track = div()
                .relative()
                .w(px(26.))
                .h(px(130.))
                .rounded(px(13.))
                .when(!future, |d| d.bg(p.raised))
                .when(future, |d| d.border_1().border_color(p.border));
            let fill = div().absolute().bottom_0().left_0().w_full().h(relative(h)).rounded(px(13.)).map(|d| {
                if future {
                    d.border_1().border_color(pg.bar_due)
                } else if current {
                    d.bg(pg.bar)
                } else {
                    d.bg(pg.bar_past)
                }
            });
            let label = (current && *v > 0).then(|| {
                div().absolute().bottom(relative(h + 0.05)).left(px(-40.)).w(px(106.)).flex().justify_center().child(
                    div()
                        .px(px(8.))
                        .py(px(3.))
                        .rounded_full()
                        .bg(p.text)
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_features(tabular())
                        .text_color(p.surface)
                        .child(money.format(*v)),
                )
            });
            v_flex()
                .flex_1()
                .items_center()
                .gap(px(8.))
                .child(track.child(fill).children(label))
                .child(div().text_size(px(12.)).text_color(p.muted).child(short_month(m.1)))
        });
        h_flex().justify_between().gap(px(8.)).px(px(22.)).pt(px(26.)).pb(px(18.)).children(bars).into_any_element()
    }
}

fn line_open(n: usize) -> String {
    if n == 1 { t("on 1 open loan", "en 1 préstamo abierto").to_string() } else { tr!("on {n} open loans", "en {n} préstamos abiertos") }
}
