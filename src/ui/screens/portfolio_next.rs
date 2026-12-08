//! The native Portfolio page: the web's Portfolio
//! (Acervus-PWA-app src/screens/reports.tsx, portfolio-charts.tsx,
//! portfolio-page.css). The return and five figures in one card, money in
//! and out by month, where the return came from beside loans by status
//! (by what is owed), the ledger to unfold, and the monthly cash flow table.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::next_parts::{card, dash, head, page_head, short_month, two_columns};
use crate::app::VzApp;
use crate::domain::ledger::DisplayStatus;
use crate::domain::money::percent_label;
use crate::i18n::t;
use crate::tr;
use crate::ui::components::sel;
use crate::ui::theme::{Palette, Width, font, palette, tabular};

impl VzApp {
    pub(crate) fn render_portfolio_next(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let width = self.content_width(window);
        let money = self.settings().money();
        let s = self.summary_now();
        let invested = s.net_invested();
        let gain = s.gain();
        let pg = p.pages();
        let actions = self.analytics_actions(Width::of(width), cx);
        let header = page_head(
            &p,
            t("Portfolio", "Portafolio"),
            Some(
                t(
                    "Every figure is computed from your recorded capital, loans and payments.",
                    "Cada cifra se calcula con tu capital, préstamos y pagos registrados.",
                )
                .into(),
            ),
            actions,
        );

        // The return and five figures (`.pg-kpis`).
        let roi = percent_label(gain, invested).unwrap_or_else(|| "—".into());
        let on = money.format(invested);
        let lead = v_flex()
            .gap(px(4.))
            .px(px(20.))
            .py(px(18.))
            .child(
                div().text_size(px(12.5)).text_color(p.muted).child(t("Return on invested capital", "Retorno sobre el capital invertido")),
            )
            .child(
                div()
                    .font_family(font::DISPLAY)
                    .text_size(px(34.))
                    .line_height(px(38.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .font_features(tabular())
                    .text_color(if gain < 0 { p.negative } else { pg.gain })
                    .child(sel(roi)),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(p.muted)
                    .child(sel(tr!("Total, not annualized · on {on} invested", "Total, no anualizado · sobre {on} invertido"))),
            );
        // Five cells beside the lead when wide; else as many a row as keep
        // 170px each. Amounts shrink to fit their cell, never wrap or cut.
        let wide = width >= 1200.;
        let cell_w = if wide { width / 6.6 } else { width / (width / 170.).floor().clamp(1., 5.) };
        let cell = |label: &'static str, v: i64| {
            let amount = money.format(v);
            let fit = ((cell_w - 38.) / (amount.chars().count().max(1) as f32 * 0.62)).clamp(13., 18.);
            v_flex()
                .flex_1()
                .flex_basis(px(0.))
                .min_w(px(if wide { 0. } else { 160. }))
                .gap(px(4.))
                .px(px(18.))
                .py(px(16.))
                .border_l_1()
                .border_color(p.rule)
                .justify_center()
                .child(div().text_size(px(12.5)).text_color(p.muted).child(label))
                .child(
                    div()
                        .whitespace_nowrap()
                        .text_size(px(fit))
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_features(tabular())
                        .text_color(p.text)
                        .child(sel(amount)),
                )
        };
        let cells = vec![
            cell(t("Income received", "Ingresos recibidos"), s.realized_income()),
            cell(t("Outside income", "Ingresos externos"), s.outside_income()),
            cell(t("Expenses", "Gastos"), s.expenses()),
            cell(t("Lent in total", "Prestado en total"), s.principal_disbursed),
            cell(t("Capital repaid", "Capital devuelto"), s.principal_repaid),
        ];
        let kpis = if wide {
            card().child(h_flex().items_stretch().child(div().flex_grow(1.6).flex_basis(px(0.)).min_w_0().child(lead)).children(cells))
        } else {
            card().child(
                v_flex()
                    .child(div().border_b_1().border_color(p.rule).child(lead))
                    .child(h_flex().flex_wrap().items_stretch().children(cells)),
            )
        };

        // Money in and out by month, the last six.
        let flows: Vec<_> = {
            let all = self.snap.book.monthly_cash_flow(self.today);
            let n = all.len();
            all.into_iter().skip(n.saturating_sub(6)).collect()
        };
        let pairs: Vec<(chrono::NaiveDate, i64, i64)> =
            flows.iter().map(|m| (m.month, m.interest_received + m.principal_returned, m.disbursed + m.expenses)).collect();
        let chart = flow_chart(&p, &pairs, &money);
        let swatch = |c: Hsla, words: &'static str| h_flex().gap(px(6.)).child(div().size(px(10.)).rounded(px(3.)).bg(c)).child(words);
        let flow_card = (!pairs.is_empty()).then(|| {
            card().child(
                v_flex()
                    .pb(px(14.))
                    .child(head(&p, t("Money in and out by month", "Dinero que entra y sale por mes"), None))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(px(18.))
                            .px(px(20.))
                            .pb(px(8.))
                            .text_size(px(12.))
                            .text_color(p.muted)
                            .child(swatch(pg.flow_in, t("In: interest and capital back", "Entra: interés y capital devuelto")))
                            .child(swatch(pg.flow_out, t("Out: lent and spent", "Sale: prestado y gastado"))),
                    )
                    .child(div().px(px(20.)).child(chart)),
            )
        });

        // Where the return came from.
        let parts = [
            (t("Interest collected", "Interés cobrado"), s.interest_collected),
            (t("Other income", "Otros ingresos"), s.other_income),
            (t("Late fees", "Cargos por atraso"), s.fees_collected),
            (t("Expenses", "Gastos"), -s.interest_expenses),
        ];
        let rest = gain - parts.iter().map(|x| x.1).sum::<i64>();
        let mut parts: Vec<(&str, i64)> = parts.to_vec();
        if rest != 0 {
            parts.push((t("Other", "Otros"), rest));
        }
        let top = parts.iter().map(|x| x.1.abs()).max().unwrap_or(0).max(1);
        let bars = parts.iter().map(|(label, v)| {
            let w = (v.abs() as f32 / top as f32).max(0.01);
            let text = if *v < 0 { format!("−{}", money.format(v.abs())) } else { money.format(*v) };
            h_flex()
                .gap(px(12.))
                .text_size(px(13.))
                .child(div().w(px(130.)).flex_none().text_color(p.muted).child(*label))
                .child(div().flex_1().min_w_0().child(div().h(px(10.)).w(relative(w)).rounded(px(6.)).bg(if *v < 0 {
                    p.negative
                } else {
                    pg.flow_in
                })))
                .child(div().flex_none().font_features(tabular()).text_color(p.text).child(sel(text)))
        });
        let total = money.format(gain);
        let returns = card().child(
            v_flex()
                .pb(px(18.))
                .child(head(
                    &p,
                    t("Where the return came from", "De dónde vino el rendimiento"),
                    Some(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .font_features(tabular())
                            .text_color(if gain < 0 { p.negative } else { pg.gain })
                            .child(sel(total))
                            .into_any_element(),
                    ),
                ))
                .child(v_flex().px(px(20.)).pt(px(4.)).gap(px(12.)).children(bars)),
        );

        // Loans by status, by what is owed.
        let today = self.today;
        let mut groups: Vec<(&str, Hsla, i64, usize)> = vec![
            (t("On time", "Al día"), p.st_ok, 0, 0),
            (t("Due soon", "Vence pronto"), p.st_soon, 0, 0),
            (t("Late up to 30 days", "Atrasados hasta 30 días"), p.st_late, 0, 0),
            (t("Late over 30 days", "Atrasados más de 30 días"), p.st_later, 0, 0),
            (t("Defaulted", "Incobrables"), p.st_gone, 0, 0),
        ];
        for l in &self.snap.book.loans {
            let k = match l.display_status(today) {
                DisplayStatus::Active | DisplayStatus::Restructured => 0,
                DisplayStatus::DueToday | DisplayStatus::DueSoon => 1,
                DisplayStatus::Overdue if l.delinquency(today).days_overdue > crate::ui::components::LATE_OVER_DAYS => 3,
                DisplayStatus::Overdue => 2,
                DisplayStatus::Defaulted => 4,
                DisplayStatus::PaidOff => continue,
            };
            groups[k].2 += l.position(today).payoff();
            groups[k].3 += 1;
        }
        let owed: i64 = groups.iter().map(|g| g.2).sum();
        let stack = h_flex()
            .h(px(14.))
            .mx(px(20.))
            .mt(px(6.))
            .mb(px(14.))
            .gap(px(2.))
            .rounded(px(8.))
            .overflow_hidden()
            .children(groups.iter().filter(|g| g.2 > 0).map(|g| div().h_full().flex_grow(g.2 as f32).flex_basis(px(0.)).bg(g.1)));
        let legend = groups.iter().map(|(label, c, v, n)| {
            let share = if owed > 0 { format!("{:.0}%", 100. * *v as f32 / owed as f32) } else { "—".into() };
            h_flex()
                .gap(px(10.))
                .text_size(px(13.))
                .child(div().flex_none().size(px(10.)).rounded(px(3.)).bg(*c))
                .child(div().flex_1().min_w_0().text_color(p.text).child(*label))
                .child(
                    div()
                        .flex_none()
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_features(tabular())
                        .text_color(p.text)
                        .child(sel(money.format(*v))),
                )
                .child(div().flex_none().w(px(52.)).text_size(px(12.)).text_color(p.muted).child(if *n == 1 {
                    t("1 loan", "1 préstamo").to_string()
                } else {
                    tr!("{n} loans", "{n} préstamos")
                }))
                .child(div().flex_none().w(px(44.)).flex().justify_end().text_size(px(12.)).text_color(p.muted).child(share))
        });
        let status = card().child(
            v_flex()
                .pb(px(16.))
                .child(head(
                    &p,
                    t("Loans by status", "Préstamos por estado"),
                    Some(
                        div().text_size(px(12.5)).text_color(p.muted).child(t("by what is owed", "por lo que se debe")).into_any_element(),
                    ),
                ))
                .child(stack)
                .child(v_flex().px(px(20.)).gap(px(8.)).children(legend)),
        );
        let two = if two_columns(width) {
            h_flex()
                .items_stretch()
                .gap(px(14.))
                .child(div().flex().flex_col().flex_1().flex_basis(px(0.)).min_w_0().child(returns))
                .child(div().flex().flex_col().flex_1().flex_basis(px(0.)).min_w_0().child(status))
                .into_any_element()
        } else {
            v_flex().gap(px(14.)).child(returns).child(status).into_any_element()
        };

        // The ledger, folded.
        let open = window.use_keyed_state("port-next-ledger", cx, |_, _| false);
        let shown = *open.read(cx);
        let ledger_rows = [
            (t("Capital added", "Capital agregado"), s.contributions, false),
            (t("Capital withdrawn", "Capital retirado"), -s.withdrawals, false),
            (t("Net invested", "Inversión neta"), invested, true),
            (t("Lent in total", "Prestado en total"), -s.principal_disbursed, false),
            (t("Capital repaid", "Capital devuelto"), s.principal_repaid, false),
            (t("Interest collected", "Interés cobrado"), s.interest_collected, false),
            (t("Late fees", "Cargos por atraso"), s.fees_collected, false),
            (t("Other income", "Otros ingresos"), s.outside_income(), false),
            (t("Expenses", "Gastos"), -s.expenses(), false),
            (t("Available capital", "Capital disponible"), s.available_capital, false),
            (t("Available interest", "Interés disponible"), s.available_interest, false),
            (t("Lent out", "Prestado"), s.outstanding_principal, false),
            (t("Receivable", "Por cobrar"), s.interest_receivable + s.fees_receivable, false),
            (t("Portfolio value", "Valor del portafolio"), s.portfolio_value, true),
            (t("Portfolio gain", "Ganancia del portafolio"), gain, true),
        ];
        let ledger = card().child(
            v_flex()
                .child(
                    h_flex()
                        .id("port-ledger-toggle")
                        .px(px(20.))
                        .py(px(14.))
                        .gap(px(8.))
                        .cursor_pointer()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .child(crate::ui::web_icon::web_icon(if shown { "chevron_down" } else { "chevron" }, p.muted, 14.))
                        .child(t("How the portfolio adds up", "Cómo se suma el portafolio"))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            open.update(cx, |o, cx| {
                                *o = !*o;
                                cx.notify();
                            })
                        })),
                )
                .when(shown, |d| {
                    d.child(v_flex().px(px(20.)).pb(px(16.)).children(ledger_rows.iter().map(|(label, v, total)| {
                        h_flex()
                            .justify_between()
                            .py(px(8.))
                            .border_b_1()
                            .border_color(p.rule)
                            .text_size(px(13.5))
                            .child(
                                div()
                                    .text_color(if *total { p.text } else { p.muted })
                                    .when(*total, |d| d.font_weight(FontWeight::BOLD))
                                    .child(*label),
                            )
                            .child(
                                div()
                                    .font_features(tabular())
                                    .text_color(p.text)
                                    .when(*total, |d| d.font_weight(FontWeight::BOLD))
                                    .child(sel(money.format(*v))),
                            )
                    })))
                }),
        );

        // The monthly cash flow, newest first.
        let mut months = self.snap.book.monthly_cash_flow(self.today);
        months.reverse();
        months.truncate(12);
        let cols: [(&str, f32); 11] = [
            (t("Month", "Mes"), 90.),
            (t("Capital in", "Capital entra"), 110.),
            (t("Capital out", "Capital sale"), 110.),
            (t("Lent", "Prestado"), 110.),
            (t("Capital back", "Capital devuelto"), 120.),
            (t("Interest", "Interés"), 110.),
            (t("Fees", "Cargos"), 90.),
            (t("Income", "Ingresos"), 100.),
            (t("Expenses", "Gastos"), 100.),
            (t("Net", "Neto"), 110.),
            (t("Cash at end", "Efectivo al cierre"), 130.),
        ];
        let header_row = h_flex().bg(p.raised).children(cols.iter().enumerate().map(|(i, (l, w))| {
            div()
                .w(px(*w))
                .flex_none()
                .px(px(12.))
                .py(px(10.))
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.muted)
                .when(i > 0, |d| d.flex().justify_end())
                .child(*l)
        }));
        let body = months.iter().map(|m| {
            let vals = [
                m.contributions,
                m.withdrawals,
                m.disbursed,
                m.principal_returned,
                m.interest_received,
                m.fees_received,
                m.income,
                m.expenses,
            ];
            let net = m.net();
            h_flex()
                .border_t_1()
                .border_color(p.rule)
                .text_size(px(13.))
                .font_features(tabular())
                .child(div().w(px(cols[0].1)).flex_none().px(px(12.)).py(px(10.)).text_color(p.text).child(format!(
                    "{} {}",
                    short_month(chrono::Datelike::month0(&m.month)),
                    chrono::Datelike::year(&m.month)
                )))
                .children(vals.iter().enumerate().map(|(i, v)| {
                    div()
                        .w(px(cols[i + 1].1))
                        .flex_none()
                        .px(px(12.))
                        .py(px(10.))
                        .flex()
                        .justify_end()
                        .text_color(p.text)
                        .child(sel(dash(&money, *v)))
                }))
                .child(
                    div()
                        .w(px(cols[9].1))
                        .flex_none()
                        .px(px(12.))
                        .py(px(10.))
                        .flex()
                        .justify_end()
                        .text_color(if net < 0 { p.negative } else { p.text })
                        .child(sel(dash(&money, net))),
                )
                .child(
                    div()
                        .w(px(cols[10].1))
                        .flex_none()
                        .px(px(12.))
                        .py(px(10.))
                        .flex()
                        .justify_end()
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.text)
                        .child(sel(money.format(m.ending_cash))),
                )
        });
        let table = card().child(
            v_flex()
                .child(head(&p, t("Monthly cash flow", "Flujo de efectivo mensual"), None))
                .child(div().id("port-flow-scroll").overflow_x_scroll().pb(px(8.)).child(v_flex().child(header_row).children(body))),
        );

        v_flex().gap(px(14.)).child(header).child(kpis).children(flow_card).child(two).child(ledger).child(table).into_any_element()
    }
}

/// Money in and out by month as paired bars on a quiet grid (240 tall, a
/// 64px label gutter, three steps; portfolio-charts.tsx).
fn flow_chart(p: &Palette, months: &[(chrono::NaiveDate, i64, i64)], money: &crate::domain::money::MoneyFormat) -> AnyElement {
    let pg = p.pages();
    let top = months.iter().map(|m| m.1.max(m.2)).max().unwrap_or(0).max(100);
    // A round step (1, 2 or 5 times a power of ten) so three steps cover the top.
    let raw = top as f64 / 3.;
    let pow = 10f64.powf(raw.log10().floor());
    let step = [1., 2., 5., 10.].iter().map(|m| m * pow).find(|s| *s >= raw).unwrap_or(10. * pow).max(100.) as i64;
    let max = step * 3;
    let plot_h = 192.;
    let grid = (0..=3).rev().map(|k| {
        let v = step * k;
        h_flex()
            .h(px(if k == 0 { 0. } else { plot_h / 3. }))
            .items_start()
            .child(
                div()
                    .w(px(60.))
                    .flex_none()
                    .whitespace_nowrap()
                    .mt(px(-7.))
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.muted)
                    .child(compact(money, v)),
            )
            .child(div().flex_1().h(px(1.)).bg(p.rule))
    });
    let columns = months.iter().map(|(month, inflow, outflow)| {
        let bar = |v: i64, c: Hsla| div().w(relative(0.36)).h(px(plot_h * v as f32 / max as f32)).rounded_t(px(5.)).bg(c);
        v_flex()
            .flex_1()
            .items_center()
            .child(
                h_flex()
                    .h(px(plot_h))
                    .w_full()
                    .items_end()
                    .justify_center()
                    .gap(px(4.))
                    .child(bar(*inflow, pg.flow_in))
                    .child(bar(*outflow, pg.flow_out)),
            )
            .child(
                div()
                    .pt(px(8.))
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.muted)
                    .child(short_month(chrono::Datelike::month0(month))),
            )
    });
    div()
        .relative()
        .h(px(240.))
        .pt(px(16.))
        .child(v_flex().absolute().top(px(16.)).left_0().right_0().children(grid))
        .child(h_flex().relative().pl(px(64.)).children(columns))
        .into_any_element()
}

/// A short money label for the chart's axis ("RD$450k").
fn compact(money: &crate::domain::money::MoneyFormat, cents: i64) -> String {
    let units = cents / 100;
    // One decimal where it matters (1.5M, 1.5k), none when whole.
    let short = |v: i64, unit: i64, tag: &str| {
        let tenths = v * 10 / unit;
        if tenths % 10 == 0 {
            format!("{}{}{tag}", money.symbol, tenths / 10)
        } else {
            format!("{}{}.{}{tag}", money.symbol, tenths / 10, tenths % 10)
        }
    };
    if units >= 1_000_000 {
        short(units, 1_000_000, "M")
    } else if units >= 1_000 {
        short(units, 1_000, "k")
    } else if units == 0 {
        format!("{}0", money.symbol)
    } else {
        format!("{}{units}", money.symbol)
    }
}
