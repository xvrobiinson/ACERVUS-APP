//! The native Money page (a page of its own, as on the
//! web, owner decision WD-4): Acervus-PWA-app src/screens/money.tsx and
//! money-page.css. Cash on hand on a deep green card beside the two
//! accounts, the money actions, All / In / Out, and every movement with its
//! sign. The forms are the app's own.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::next_parts::{card, emerald_button, page_head, soft_button};
use crate::app::{Route, VzApp};
use crate::domain::portfolio::{CapitalKind, EntryKind};
use crate::i18n::t;
use crate::sync::wire::Need;
use crate::tr;
use crate::ui::components::sel;
use crate::ui::kit::Empty;
use crate::ui::theme::{Elevation, elevation, font, palette, tabular};
use crate::ui::web_icon::web_icon;

/// The most movements listed (money.tsx).
const SHOWN: usize = 300;

/// Money in, out, or moved between the accounts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    In,
    Out,
    Moved,
}

struct Move {
    day: chrono::NaiveDate,
    order: i64,
    way: Way,
    title: String,
    sub: String,
    amount: i64,
    /// A cash entry the person may edit.
    entry: Option<(EntryKind, i64)>,
    /// A capital movement the person may edit.
    capital: Option<i64>,
    loan: Option<i64>,
}

/// The sizes of Money's top row for a content width (money-page.css):
/// 1.4fr 1fr 1fr, or under 700 the cash across the row and the two accounts
/// side by side. An amount takes its usual size when it fits its card, else
/// the size that does (Manrope's tabular figures are 0.62em wide, as for the
/// Overview's six), so it never wraps or is cut.
struct TopFit {
    narrow: bool,
    /// The room for the cash amount and for an account's amount.
    cash_room: f32,
    account_room: f32,
}

impl TopFit {
    const GAP: f32 = 14.;
    const NARROW_GAP: f32 = 10.;
    const NARROW_BELOW: f32 = 700.;
    const CASH_PAD: f32 = 20.;

    fn new(width: f32) -> Self {
        let narrow = width < Self::NARROW_BELOW;
        let (cash, account) = if narrow {
            (width, (width - Self::NARROW_GAP) / 2.)
        } else {
            let unit = (width - Self::GAP * 2.) / 3.4;
            (unit * 1.4, unit)
        };
        let pad = if narrow { 14. } else { 18. };
        Self { narrow, cash_room: (cash - Self::CASH_PAD * 2.).max(0.), account_room: (account - pad * 2.).max(0.) }
    }

    fn account_pad(&self) -> f32 {
        if self.narrow { 14. } else { 18. }
    }

    fn fit(room: f32, text: &str, usual: f32) -> f32 {
        (room / (text.chars().count().max(1) as f32 * 0.62)).clamp(12., usual)
    }

    fn cash(&self, text: &str) -> f32 {
        Self::fit(self.cash_room, text, 34.)
    }

    fn account(&self, text: &str) -> f32 {
        Self::fit(self.account_room, text, if self.narrow { 17. } else { 20. })
    }
}

impl VzApp {
    pub(crate) fn render_money_next(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let s = self.summary_now();
        let money = self.settings().money();
        let ds = self.settings().date_style;
        let header = page_head(
            &p,
            t("Money", "Dinero"),
            Some(t("Cash on hand, both accounts and every movement", "Efectivo disponible, ambas cuentas y cada movimiento").into()),
            Vec::new(),
        );

        // Cash first, then the two accounts (1.4fr 1fr 1fr); under 700 the
        // web's phone layout: cash across the row, the accounts side by side.
        // Amounts never wrap and shrink to fit as a last guard (P1-12a).
        let top_fit = TopFit::new(self.content_width(window));
        let pg = p.pages();
        let layer = || div().absolute().top_0().left_0().size_full().rounded(px(24.));
        let cash = div()
            .relative()
            .when(top_fit.narrow, |d| d.w_full())
            .when(!top_fit.narrow, |d| d.flex_grow(1.4).flex_basis(px(0.)).min_w_0())
            .rounded(px(24.))
            .shadow(elevation(&p, Elevation::Raised))
            .child(layer().bg(linear_gradient(120., linear_color_stop(pg.cash_from, 0.), linear_color_stop(pg.cash_mid, 0.55))))
            .child(layer().bg(linear_gradient(120., linear_color_stop(pg.cash_mid.opacity(0.), 0.55), linear_color_stop(pg.cash_to, 1.))))
            .child(
                v_flex()
                    .relative()
                    .gap(px(6.))
                    .px(px(20.))
                    .py(px(18.))
                    .child(div().text_size(px(13.)).text_color(pg.cash_label).child(t("Cash on hand", "Efectivo disponible")))
                    .child({
                        let amount = money.format(s.available_cash);
                        div()
                            .whitespace_nowrap()
                            .font_family(font::DISPLAY)
                            .text_size(px(top_fit.cash(&amount)))
                            .line_height(px(38.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .font_features(tabular())
                            .text_color(p.fab().ink)
                            .child(sel(amount))
                    }),
            );
        let account = |label: &'static str, v: i64| {
            let amount = money.format(v);
            v_flex()
                .flex_grow(1.)
                .flex_basis(px(0.))
                .min_w_0()
                .gap(px(6.))
                .px(px(top_fit.account_pad()))
                .py(px(if top_fit.narrow { 14. } else { 16. }))
                .rounded(px(24.))
                .bg(p.surface)
                .border_1()
                .border_color(p.card_edge())
                .shadow(elevation(&p, Elevation::Raised))
                .child(div().text_size(px(13.)).text_color(p.muted).child(label))
                .child(
                    div()
                        .whitespace_nowrap()
                        .text_size(px(top_fit.account(&amount)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_features(tabular())
                        .text_color(p.text)
                        .child(sel(amount)),
                )
        };
        let accounts = [
            account(t("Available capital", "Capital disponible"), s.available_capital),
            account(t("Available interest", "Interés disponible"), s.available_interest),
        ];
        let top = if top_fit.narrow {
            v_flex().gap(px(TopFit::NARROW_GAP)).child(cash).child(h_flex().items_stretch().gap(px(TopFit::NARROW_GAP)).children(accounts))
        } else {
            h_flex().items_stretch().gap(px(TopFit::GAP)).child(cash).children(accounts)
        };

        // The actions.
        let mut acts: Vec<AnyElement> = Vec::new();
        if self.can(Need::EntriesRecord) {
            acts.push(
                emerald_button(&p, "mn-expense", Some("plus"), t("Expense", "Gasto"), false)
                    .on_click(cx.listener(|this, _, w, cx| this.open_entry_form(EntryKind::Expense, None, w, cx)))
                    .into_any_element(),
            );
            acts.push(
                emerald_button(&p, "mn-income", Some("plus"), t("Income", "Ingreso"), false)
                    .on_click(cx.listener(|this, _, w, cx| this.open_entry_form(EntryKind::Income, None, w, cx)))
                    .into_any_element(),
            );
        }
        if self.can(Need::Money) {
            acts.push(div().w(px(1.)).h(px(24.)).mx(px(4.)).bg(p.border).into_any_element());
            acts.push(
                soft_button(&p, "mn-add", None, t("Add capital", "Agregar capital"))
                    .on_click(cx.listener(|this, _, w, cx| this.open_capital_form(CapitalKind::Contribution, w, cx)))
                    .into_any_element(),
            );
            acts.push(
                soft_button(&p, "mn-withdraw", None, t("Withdraw", "Retirar"))
                    .on_click(cx.listener(|this, _, w, cx| this.open_capital_form(CapitalKind::Withdrawal, w, cx)))
                    .into_any_element(),
            );
            acts.push(
                soft_button(&p, "mn-move", Some("swap"), t("Move money", "Mover dinero"))
                    .on_click(cx.listener(|this, _, w, cx| this.open_entry_form(EntryKind::Transfer, None, w, cx)))
                    .into_any_element(),
            );
            acts.push(
                soft_button(&p, "mn-adjust", None, t("Adjust balances", "Ajustar saldos"))
                    .on_click(cx.listener(|this, _, w, cx| this.open_entry_form(EntryKind::Adjustment, None, w, cx)))
                    .into_any_element(),
            );
        }

        // All / In / Out.
        let show = window.use_keyed_state("money-next-show", cx, |_, _| 0u8);
        let at = *show.read(cx);
        let pill = |id: &'static str, label: &'static str, v: u8, cx: &mut Context<Self>| {
            let show = show.clone();
            div()
                .id(id)
                .h(px(32.))
                .px(px(14.))
                .flex()
                .items_center()
                .rounded_full()
                .cursor_pointer()
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .map(|d| if at == v { d.bg(p.accent).text_color(p.on_accent) } else { d.text_color(p.muted) })
                .child(label)
                .on_click(cx.listener(move |_, _, _, cx| {
                    show.update(cx, |s, cx| {
                        *s = v;
                        cx.notify();
                    })
                }))
        };
        let tabs = h_flex()
            .flex_none()
            .p(px(3.))
            .gap(px(2.))
            .rounded_full()
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .child(pill("mn-all", t("All", "Todo"), 0, cx))
            .child(pill("mn-in", t("In", "Entradas"), 1, cx))
            .child(pill("mn-out", t("Out", "Salidas"), 2, cx));

        let moves: Vec<Move> = self
            .money_moves()
            .into_iter()
            .filter(|m| match at {
                1 => m.way == Way::In,
                2 => m.way == Way::Out,
                _ => true,
            })
            .take(SHOWN)
            .collect();
        let editable = self.can(Need::Money);
        let pending = self.store.not_in_cloud(crate::sync::replica::Entity::Entry).unwrap_or_default();
        let rows: Vec<AnyElement> = moves
            .into_iter()
            .enumerate()
            .map(|(i, m)| {
                let (bg, ink, glyph) = match m.way {
                    Way::In => (p.positive_tint, p.positive, "arrow_down_right"),
                    Way::Out => (p.negative_tint, p.negative, "arrow_up_right"),
                    Way::Moved => (p.raised, p.muted, "swap"),
                };
                let when = ds.format_short(m.day, self.today);
                let amount = match m.way {
                    Way::In => format!("+{}", money.format(m.amount.abs())),
                    Way::Out => format!("−{}", money.format(m.amount.abs())),
                    Way::Moved => money.format(m.amount.abs()),
                };
                // Not in the cloud's copy yet (P1-9b 2A).
                let waiting = m.entry.is_some_and(|(_, id)| pending.contains(&id));
                let sub = if waiting {
                    format!("{when} · {} · {}", m.sub, t("not synced", "sin sincronizar"))
                } else {
                    format!("{when} · {}", m.sub)
                };
                let (entry, capital, loan) = (m.entry.filter(|_| editable), m.capital.filter(|_| editable), m.loan);
                h_flex()
                    .id(("mn-row", i as u64))
                    .gap(px(12.))
                    .px(px(6.))
                    .py(px(10.))
                    .border_b_1()
                    .border_color(p.rule)
                    .when(entry.is_some() || capital.is_some() || loan.is_some(), |d| d.cursor_pointer().hover(|s| s.bg(p.hover)))
                    .child(h_flex().flex_none().size(px(32.)).justify_center().rounded_full().bg(bg).child(web_icon(glyph, ink, 15.)))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(div().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(sel(m.title)))
                            .child(div().text_size(px(12.5)).text_color(p.muted).child(sel(sub))),
                    )
                    .when(waiting, |d| d.child(self.pending_mark(&p, ("mn-pending", i as u64), cx)))
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::SEMIBOLD)
                            .font_features(tabular())
                            .text_color(match m.way {
                                Way::In => p.positive,
                                Way::Out => p.negative,
                                Way::Moved => p.text,
                            })
                            .child(sel(amount)),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if let Some((kind, id)) = entry {
                            this.open_entry_form(kind, Some(id), w, cx);
                        } else if let Some(id) = capital {
                            this.edit_capital(id, w, cx);
                        } else if let Some(l) = loan {
                            this.open_row(Route::Loan(l), w, cx);
                        }
                    }))
                    .into_any_element()
            })
            .collect();
        let list = if rows.is_empty() {
            Empty::new("wallet", t("No money movements yet.", "Aún no hay movimientos.")).into_any_element()
        } else {
            v_flex().px(px(12.)).pt(px(6.)).pb(px(12.)).children(rows).into_any_element()
        };
        let asof = ds.format(self.today);
        v_flex()
            .gap(px(14.))
            .child(header)
            .child(top)
            .when(!acts.is_empty(), |d| d.child(h_flex().flex_wrap().items_center().gap(px(8.)).children(acts)))
            .child(h_flex().child(tabs))
            .child(card().child(list))
            .child(div().px(px(4.)).text_size(px(12.5)).text_color(p.muted).child(tr!("As of {asof}.", "Al {asof}.")))
            .into_any_element()
    }

    /// Every movement of money, newest first: payments in, loans out, capital
    /// added or withdrawn, expenses, income, transfers and adjustments.
    fn money_moves(&self) -> Vec<Move> {
        let mut out = Vec::new();
        for x in self.snap.payments.iter().filter(|x| !x.is_reversed()) {
            let client = self.snap.loan(x.loan_id).map(|l| l.client_id).unwrap_or(0);
            let no = self.snap.loan_label(x.loan_id);
            out.push(Move {
                day: x.paid_on,
                order: x.id,
                way: Way::In,
                title: self.snap.client_name(client).to_string(),
                sub: tr!("Payment · loan {no}", "Pago · préstamo {no}"),
                amount: x.amount,
                entry: None,
                capital: None,
                loan: Some(x.loan_id),
            });
        }
        for l in &self.snap.loans {
            let no = self.snap.loan_label(l.id);
            out.push(Move {
                day: l.terms.start_date,
                order: l.id,
                way: Way::Out,
                title: self.snap.client_name(l.client_id).to_string(),
                sub: tr!("Loan {no} disbursed", "Préstamo {no} desembolsado"),
                amount: l.terms.principal,
                entry: None,
                capital: None,
                loan: Some(l.id),
            });
        }
        for c in &self.snap.capital {
            let add = c.kind == CapitalKind::Contribution;
            out.push(Move {
                day: c.occurred_on,
                order: c.id,
                way: if add { Way::In } else { Way::Out },
                title: if add { t("Capital added", "Capital agregado").into() } else { t("Capital withdrawn", "Capital retirado").into() },
                sub: if c.notes.is_empty() { t("Capital", "Capital").into() } else { c.notes.clone() },
                amount: c.amount,
                entry: None,
                capital: Some(c.id),
                loan: None,
            });
        }
        for e in &self.snap.entries {
            let way = match e.kind {
                EntryKind::Expense => Way::Out,
                EntryKind::Income => Way::In,
                EntryKind::Transfer => Way::Moved,
                EntryKind::Adjustment if e.amount < 0 => Way::Out,
                EntryKind::Adjustment => Way::In,
            };
            let account = e.account.label();
            out.push(Move {
                day: e.occurred_on,
                order: e.id,
                way,
                title: e.kind.label().to_string(),
                sub: if e.description.is_empty() { account.to_string() } else { format!("{} · {account}", e.description) },
                amount: e.amount,
                entry: Some((e.kind, e.id)),
                capital: None,
                loan: None,
            });
        }
        out.sort_by_key(|m| std::cmp::Reverse((m.day, m.order)));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::TopFit;
    use core::prelude::v1::test;

    /// What an amount at `size` takes, as `fit` reckons it.
    fn takes(text: &str, size: f32) -> f32 {
        text.chars().count() as f32 * 0.62 * size
    }

    #[test]
    fn narrow_follows_the_web() {
        assert!(TopFit::new(600.).narrow);
        assert!(!TopFit::new(700.).narrow);
    }

    #[test]
    fn amounts_fit_their_cards_at_every_width() {
        for width in [520., 600., 699., 700., 760., 900., 1200., 1800.] {
            let f = TopFit::new(width);
            for amount in ["RD$296,400.00", "RD$12,345,678.90", "RD$999,999,999.99"] {
                assert!(takes(amount, f.cash(amount)) <= f.cash_room + 0.5 || f.cash(amount) == 12., "{width} {amount}");
                assert!(takes(amount, f.account(amount)) <= f.account_room + 0.5 || f.account(amount) == 12., "{width} {amount}");
            }
        }
    }

    #[test]
    fn usual_sizes_when_there_is_room() {
        let wide = TopFit::new(1400.);
        assert_eq!(wide.cash("RD$296,400.00"), 34.);
        assert_eq!(wide.account("RD$251,500.00"), 20.);
        let narrow = TopFit::new(600.);
        assert_eq!(narrow.account("RD$251,500.00"), 17.);
    }
}
