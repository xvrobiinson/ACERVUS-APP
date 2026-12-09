//! Two Overview blocks of the clean look (2026-11-09, the web's
//! src/screens/overview.tsx): "Needs attention today", up to three numbered
//! lines (late loans, collector payments to confirm, installments due this
//! week), and "Loans by status", one bar and a short list.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::links::CardLink;
use crate::app::{LoanFilter, Route, VzApp};
use crate::domain::ledger::DisplayStatus;
use crate::i18n::t;
use crate::tr;
use crate::ui::components::icon;
use crate::ui::kit::Empty;
use crate::ui::kit::{Button, Card};
use crate::ui::theme::{Palette, Typeset as _, space, tabular, text};

impl VzApp {
    /// The late loans on the Loans screen (Needs attention's "All late loans").
    pub(crate) fn go_late_loans(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let late = crate::services::list_filters::LoansBy { statuses: vec!["late".into(), "later".into()], ..Default::default() };
        self.loan_filter = LoanFilter::Attention;
        self.update_settings(|s| s.loans_filter = late, window, cx);
        self.navigate(Route::Loans, window, cx);
    }

    /// Loans by status: a bar and the count in each state, then how many
    /// are paid off.
    pub(crate) fn status_card(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let today = self.today;
        let (mut ok, mut soon, mut late, mut later, mut gone, mut paid) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
        for l in &self.snap.book.loans {
            match l.display_status(today) {
                DisplayStatus::Active | DisplayStatus::Restructured => ok += 1,
                DisplayStatus::DueToday | DisplayStatus::DueSoon => soon += 1,
                DisplayStatus::Overdue if l.delinquency(today).days_overdue > crate::ui::components::LATE_OVER_DAYS => later += 1,
                DisplayStatus::Overdue => late += 1,
                DisplayStatus::Defaulted => gone += 1,
                DisplayStatus::PaidOff => paid += 1,
            }
        }
        // Each line opens Loans on its filter (2026-11-11).
        let groups = [
            (t("On time", "Al día"), ok, p.st_ok, CardLink::LoanStatus(LoanFilter::Open, "ok")),
            (t("Due soon", "Vence pronto"), soon, p.st_soon, CardLink::LoanStatus(LoanFilter::Attention, "soon")),
            (t("Late up to 30 days", "Atrasados hasta 30 días"), late, p.st_late, CardLink::LoanStatus(LoanFilter::Attention, "late")),
            (t("Late over 30 days", "Atrasados más de 30 días"), later, p.st_later, CardLink::LoanStatus(LoanFilter::Attention, "later")),
            (t("Defaulted", "Incobrables"), gone, p.st_gone, CardLink::Loans(LoanFilter::Defaulted)),
        ];
        let total: usize = groups.iter().map(|g| g.1).sum();
        let all = Button::new("status-all")
            .ghost()
            .small()
            .label(t("All loans", "Préstamos"))
            .on_click(cx.listener(|this, _, w, cx| this.navigate(Route::Loans, w, cx)));
        let body = if total == 0 {
            Empty::new(
                "loans",
                t("Your loans show here by how they are being paid.", "Tus préstamos aparecen aquí según cómo se están pagando."),
            )
            .title(t("No loans yet", "Aún no hay préstamos"))
            .into_any_element()
        } else {
            let bar = crate::ui::kit::motion::fill_in(
                h_flex().h(px(8.)).gap(px(2.)).rounded_full().overflow_hidden().children(
                    groups
                        .iter()
                        .filter(|g| g.1 > 0)
                        .map(|g| div().h_full().min_w(px(3.)).flex_grow(g.1 as f32).flex_basis(px(0.)).bg(g.2)),
                ),
                "status-fill",
            );
            let hover = p.hover;
            let list = v_flex().gap(px(1.)).mx(px(-6.)).typeset(text::BODY).children(groups.iter().enumerate().map(
                |(i, (label, n, color, filter))| {
                    let pct = (*n as f32 / total as f32 * 100.).round() as i64;
                    let open = self.link(*filter, cx);
                    h_flex()
                        .id(("status-line", i as u64))
                        .group("status-line")
                        .gap(px(8.))
                        .px(px(6.))
                        .py(px(4.))
                        .rounded(px(7.))
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .on_click(move |_, w, cx| open(w, cx))
                        .child(div().flex_none().size(px(9.)).rounded(px(3.)).bg(*color))
                        .child(div().flex_1().min_w_0().text_color(p.text).child(*label))
                        .child(div().flex_none().font_features(tabular()).text_color(p.muted).child(format!("{n} · {pct}%")))
                        .child(div().flex_none().opacity(0.).group_hover("status-line", |s| s.opacity(1.)).child(icon(
                            IconName::ArrowUpRight,
                            p.muted,
                            13.,
                        )))
                },
            ));
            v_flex()
                .px(px(space::XL))
                .pb(px(space::XL))
                .pt(px(4.))
                .gap(px(12.))
                .child(bar)
                .child(list)
                .when(paid > 0, |d| {
                    let n = paid;
                    d.child(div().typeset(text::CAPTION).text_color(p.faint).child(if n == 1 {
                        t("1 loan paid off", "1 préstamo saldado").to_string()
                    } else {
                        tr!("{n} loans paid off", "{n} préstamos saldados")
                    }))
                })
                .into_any_element()
        };
        Card::new().flex_1().title(t("Loans by status", "Préstamos por estado")).action(all).child(body).into_any_element()
    }
}
