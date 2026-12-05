//! Printable receipts: one for each payment and one for a loan when the
//! client receives it. A receipt is a self-contained HTML page laid out on
//! US Letter paper, written to the receipts folder and opened in the default
//! browser, which shows the print dialog. It works offline. The name at the
//! top is the receipt name from Settings, and Settings chooses which client
//! details are printed. Client photos are never printed.
//!
//! Everything on a receipt comes from the same engine as the loan page:
//! installment statuses from the stored per-installment splits, open-loan
//! balances from the ledger. Open (interest-only) loans have no schedule, so
//! their receipts show no due dates at all.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow};
use chrono::NaiveDate;

use super::Snapshot;
use super::receipt_text::{self, RuleSet, Tags};
use super::settings::{CompanyLines, Paper, ReceiptClientFields, ReceiptFormat, ReceiptShow};
use crate::database::repositories::clients::Client;
use crate::database::repositories::payments::Payment;
use crate::domain::installments::{self, Applied, Installment, InstallmentStatus, Instruction, PlanPayment, PlanState};
use crate::domain::ledger::{ContractStatus, LoanFacts, delinquency, owed_at_payment};
use crate::domain::loans::{Frequency, Method};
use crate::domain::money::{Cents, MoneyFormat, Rate, percent_label};
use crate::i18n::{self, t};
use crate::tr;
use crate::utils::dates::DateStyle;

/// Table rows that fit on one Letter page under the rest of a payment
/// receipt, measured by printing receipts in Edge (24 since the shared
/// receipt.css, 2026-12-03); past this the receipt says
/// it continues on the next page. A schedule table costs two more rows (its
/// title and column names).
const PAYMENT_PAGE_ROWS: usize = 24;
/// The same for a loan receipt, which also carries the rules and signatures.
const LOAN_PAGE_ROWS: usize = 20;

/// Client details printed on a receipt: only those ticked in Settings that
/// the client has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientLines {
    pub name: Option<String>,
    pub id_number: Option<String>,
    pub phone: Option<String>,
    pub address: Option<String>,
}

impl ClientLines {
    pub fn new(client: &Client, fields: ReceiptClientFields) -> Self {
        let keep = |on: bool, v: Option<&str>| v.map(str::trim).filter(|v| on && !v.is_empty()).map(str::to_string);
        Self {
            name: keep(fields.name, Some(&client.full_name)),
            id_number: keep(fields.id_number, client.id_number.as_deref()),
            phone: keep(fields.phone, client.phone.as_deref()),
            address: keep(fields.address, client.address.as_deref()),
        }
    }

    /// (label, value) for each detail printed, in order.
    fn rows(&self) -> Vec<(&'static str, &str)> {
        [
            (t("Name", "Nombre"), &self.name),
            (t("ID number", "Identificación"), &self.id_number),
            (t("Phone", "Teléfono"), &self.phone),
            (t("Address", "Dirección"), &self.address),
        ]
        .into_iter()
        .filter_map(|(label, v)| v.as_deref().map(|v| (label, v)))
        .collect()
    }
}

/// What one payment did to one installment, and how it stood right after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallmentLine {
    pub seq: u32,
    pub due: NaiveDate,
    pub applied: Applied,
    /// Still owed on it right after the payment.
    pub remaining: Cents,
    pub paid: bool,
}

/// Where an installment stands right after the payment on the receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Paid,
    PartlyPaid,
    /// Past its due date with something unpaid (partly paid or not).
    Overdue,
    /// Not due yet, nothing paid.
    Pending,
}

/// One installment of the schedule as it stood right after the payment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduleLine {
    pub seq: u32,
    pub due: NaiveDate,
    /// Capital, interest and any late fee.
    pub amount: Cents,
    pub paid: Cents,
    pub remaining: Cents,
    pub standing: Standing,
    /// What the payment on the receipt put on it.
    pub this_payment: Cents,
}

/// How a payment in the history left what it paid for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaymentStanding {
    /// Installment loans: every installment it went to is paid in full.
    /// Open loans: all interest charged by then is paid.
    Settled,
    /// Something it went to still had this much left.
    Partial(Cents),
    /// Nothing was owed after it.
    PaidOff,
    /// Reversed: listed for the record and counted nowhere.
    Void,
}

/// One payment in the loan's history, as it stood right after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryLine {
    pub payment_id: i64,
    pub paid_on: NaiveDate,
    pub amount: Cents,
    pub principal: Cents,
    pub interest: Cents,
    pub fee: Cents,
    /// The payment this receipt is for.
    pub current: bool,
    pub standing: PaymentStanding,
    /// Installment loans: what it did to each installment.
    pub installments: Vec<InstallmentLine>,
    /// Capital still owed right after it.
    pub capital_left: Cents,
}

/// What to pay next right after a payment (the short receipt and its
/// WhatsApp text; the web's `nextAfterPayment`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NextPayment {
    /// None when everything left is already late.
    pub on: Option<NaiveDate>,
    /// All to pay by then to be up to date, the late part included.
    pub amount: Cents,
    pub late: Cents,
    /// An interest-only loan's next interest payment.
    pub interest: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceiptData {
    pub payment_id: i64,
    pub business: String,
    pub company: CompanyLines,
    pub client: ClientLines,
    pub loan_id: i64,
    /// What the loan is called, as printed: its reference, or "#02" before it has one.
    pub loan_label: String,
    pub method: Method,
    /// "10% a month · paid weekly".
    pub rate_line: String,
    pub start_date: NaiveDate,
    pub paid_on: NaiveDate,
    pub amount: Cents,
    pub interest: Cents,
    pub principal: Cents,
    pub fee: Cents,
    pub original_principal: Cents,
    pub principal_before: Cents,
    pub interest_before: Cents,
    pub principal_after: Cents,
    pub interest_after: Cents,
    /// Late fees still unpaid right after the payment.
    pub fees_after: Cents,
    /// Installments due by the payment date still unpaid after it.
    pub overdue_after: Cents,
    /// Installment loans: the next scheduled due date still unpaid, and
    /// what is owed by then. Open loans have none.
    pub next_due: Option<(NaiveDate, Cents)>,
    /// What to pay next; none once the loan is paid off.
    pub next: Option<NextPayment>,
    pub notes: String,
    /// How it was paid; none on older payments.
    pub paid_with: Option<crate::database::repositories::payments::PaidWith>,
    pub reversed: Option<String>,
    /// Installment loans: where this payment went.
    pub installments: Vec<InstallmentLine>,
    /// Installment loans: the whole schedule after this payment.
    pub schedule: Vec<ScheduleLine>,
    /// Installment loans: (paid in full, total installments).
    pub installments_paid: Option<(usize, usize)>,
    /// Installment loans: everything left to pay as scheduled.
    pub left_to_pay: Option<Cents>,
    /// Every payment on the loan up to and including this one, oldest
    /// first; reversed ones are marked void.
    pub history: Vec<HistoryLine>,
}

impl ReceiptData {
    pub fn owed_before(&self) -> Cents {
        self.principal_before + self.interest_before
    }
    pub fn owed_after(&self) -> Cents {
        self.principal_after + self.interest_after + self.fees_after
    }
    /// Everything still to pay after this payment.
    pub fn balance_after(&self) -> Cents {
        self.left_to_pay.unwrap_or_else(|| self.owed_after())
    }
}

fn ledger_key(p: &Payment) -> (NaiveDate, i64) {
    (p.paid_on, p.id)
}

/// What `applied` did to each installment, as `state` stands after it.
fn installment_lines(applied: &[Applied], state: &PlanState, on: NaiveDate) -> Vec<InstallmentLine> {
    applied
        .iter()
        .filter_map(|a| {
            let x = state.installments.iter().find(|x| x.seq == a.seq)?;
            Some(InstallmentLine {
                seq: a.seq,
                due: x.due,
                applied: *a,
                remaining: x.remaining(),
                paid: x.status(on) == InstallmentStatus::Paid,
            })
        })
        .collect()
}

/// Everything shown on the receipt, computed from the ledger as it stood
/// right after this payment.
pub fn data(snap: &Snapshot, payment_id: i64) -> Option<ReceiptData> {
    let payment = snap.payment(payment_id)?;
    let loan = snap.loan(payment.loan_id)?;
    let book = snap.book_loan(loan.id)?;
    let client = snap.client(loan.client_id)?;
    let upto = ledger_key(payment);

    // Payments that count, up to and including this one, in ledger order. A
    // reversed payment's own receipt shows it as it was when recorded.
    let mut live: Vec<&Payment> =
        snap.payments_for_loan(loan.id).filter(|p| (!p.is_reversed() || p.id == payment_id) && ledger_key(p) <= upto).collect();
    live.sort_by_key(|p| ledger_key(p));

    let mut d = ReceiptData {
        payment_id,
        business: snap.settings.receipt_title(),
        company: snap.settings.receipt_company_lines(),
        client: ClientLines::new(client, snap.settings.receipt_client),
        loan_id: loan.id,
        loan_label: snap.loan_label(loan.id),
        method: loan.terms.method,
        rate_line: loan.terms.rate_line(),
        start_date: loan.terms.start_date,
        paid_on: payment.paid_on,
        amount: payment.amount,
        interest: payment.interest,
        principal: payment.principal,
        fee: payment.fee,
        original_principal: loan.terms.principal,
        principal_before: 0,
        interest_before: 0,
        principal_after: 0,
        interest_after: 0,
        fees_after: 0,
        overdue_after: 0,
        next_due: None,
        next: None,
        notes: payment.notes.clone(),
        paid_with: payment.paid_with,
        reversed: payment.reversal_reason.clone().filter(|_| payment.is_reversed()),
        installments: Vec::new(),
        schedule: Vec::new(),
        installments_paid: None,
        left_to_pay: None,
        history: Vec::new(),
    };
    let line = |p: &Payment, standing, installments, capital_left| HistoryLine {
        payment_id: p.id,
        paid_on: p.paid_on,
        amount: p.amount,
        principal: p.principal,
        interest: p.interest,
        fee: p.fee,
        current: p.id == payment_id,
        standing,
        installments,
        capital_left,
    };

    if let Some(plan) = &book.plan {
        // Each payment's lines come from the loan as it stood right after it.
        let mut pays = Vec::with_capacity(live.len());
        let mut after = None;
        for p in &live {
            pays.push(PlanPayment { paid_on: p.paid_on, amount: p.amount, instruction: Instruction::Fixed(p.applied.clone()) });
            let state = installments::run(&book.facts, plan, &pays, p.paid_on, NaiveDate::MAX).ok()?;
            let lines = installment_lines(&p.applied, &state, p.paid_on);
            let left: Cents = lines.iter().filter(|x| !x.paid).map(|x| x.remaining).sum();
            let standing = if state.paid_off() {
                PaymentStanding::PaidOff
            } else if left > 0 {
                PaymentStanding::Partial(left)
            } else {
                PaymentStanding::Settled
            };
            d.history.push(line(p, standing, lines, state.principal_outstanding()));
            after = Some(state);
        }
        let state = after?;
        let on = payment.paid_on;
        d.principal_after = state.principal_outstanding();
        d.principal_before = d.principal_after + payment.principal;
        // Owed now: installments due by the payment date (later ones are not due yet).
        let due_now: Vec<_> = state.installments.iter().filter(|x| x.due <= on).collect();
        d.interest_after = due_now.iter().map(|x| x.unpaid_interest()).sum();
        d.fees_after = state.installments.iter().map(|x| x.unpaid_fee()).sum();
        d.overdue_after = due_now.iter().map(|x| x.owed()).sum();
        d.interest_before = d.interest_after + payment.interest;
        d.installments = installment_lines(&payment.applied, &state, on);
        d.schedule = state
            .installments
            .iter()
            .map(|x| ScheduleLine {
                seq: x.seq,
                due: x.due,
                amount: x.total_due(),
                paid: x.paid(),
                remaining: x.remaining(),
                standing: match x.status(on) {
                    InstallmentStatus::Paid => Standing::Paid,
                    InstallmentStatus::Overdue => Standing::Overdue,
                    InstallmentStatus::PartlyPaid => Standing::PartlyPaid,
                    InstallmentStatus::Due | InstallmentStatus::Upcoming => Standing::Pending,
                },
                this_payment: payment.applied.iter().filter(|a| a.seq == x.seq).map(Applied::total).sum(),
            })
            .collect();
        let paid = state.installments.iter().filter(|x| x.remaining() <= 0).count();
        d.installments_paid = Some((paid, state.installments.len()));
        d.left_to_pay = Some(state.installments.iter().map(|x| x.remaining()).sum());
        // The next installment with what is still owed by the payment day;
        // only what fell due before that day is called late (one due that
        // very day isn't late yet).
        let late: Cents = state.installments.iter().filter(|x| x.due < on).map(|x| x.owed()).sum();
        d.next_due = state.installments.iter().find(|x| x.due > on && x.remaining() > 0).map(|x| (x.due, x.remaining() + d.overdue_after));
        d.next = match d.next_due {
            _ if d.left_to_pay.unwrap_or(0) <= 0 => None,
            Some((on, amount)) => Some(NextPayment { on: Some(on), amount, late, interest: false }),
            None if d.overdue_after > 0 => Some(NextPayment { on: None, amount: d.overdue_after, late, interest: false }),
            None => None,
        };
    } else {
        let mut facts = Vec::with_capacity(live.len());
        let mut after = None;
        for p in &live {
            facts.push(p.fact());
            let pos = owed_at_payment(&book.facts, &facts, p.paid_on);
            let standing = if pos.payoff() <= 0 {
                PaymentStanding::PaidOff
            } else if pos.interest_outstanding > 0 {
                PaymentStanding::Partial(pos.interest_outstanding)
            } else {
                PaymentStanding::Settled
            };
            d.history.push(line(p, standing, Vec::new(), pos.principal_outstanding));
            after = Some(pos);
        }
        let after = after?;
        if after.payoff() > 0 {
            // The next interest payment as of this payment.
            let open = LoanFacts { status: ContractStatus::Active, ..book.facts.clone() };
            let q = delinquency(&open, &facts, payment.paid_on);
            d.next = q.next_due.map(|on| NextPayment { on: Some(on), amount: q.next_due_amount, late: q.overdue_amount, interest: true });
        }
        d.principal_before = after.principal_outstanding + payment.principal;
        d.interest_before = after.interest_outstanding + payment.interest;
        d.principal_after = after.principal_outstanding;
        d.interest_after = after.interest_outstanding;
    }

    // Reversed payments are listed where they happened and counted nowhere.
    let voided = snap.payments_for_loan(loan.id).filter(|p| p.is_reversed() && p.id != payment_id && ledger_key(p) <= upto);
    d.history.extend(voided.map(|p| line(p, PaymentStanding::Void, Vec::new(), 0)));
    d.history.sort_by_key(|l| (l.paid_on, l.payment_id));
    Some(d)
}

/// What a client agreed to when taking a loan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoanReceipt {
    pub loan_id: i64,
    /// What the loan is called, as printed: its reference, or "#02" before it has one.
    pub loan_label: String,
    pub business: String,
    pub company: CompanyLines,
    pub client: ClientLines,
    pub start_date: NaiveDate,
    pub principal: Cents,
    pub method: Method,
    pub rate_line: String,
    /// "10% a month = 2.3333% a week (7 of 30 days)" when they differ.
    pub conversion: Option<String>,
    pub frequency: Frequency,
    pub late_fee_rate: Rate,
    /// Its way of charging late fees (0.15).
    pub late_fee_mode: crate::domain::installments::FeeMode,
    /// Interest each period while the capital is unchanged (interest only).
    pub interest_per_period: Cents,
    /// Interest only: the interest after half the capital is repaid, for
    /// the worked example.
    pub interest_after_half: Cents,
    /// Installment loans: the full schedule. Open loans have none.
    pub schedule: Vec<Installment>,
    pub schedule_edited: bool,
    pub notes: String,
}

impl LoanReceipt {
    pub fn total_interest(&self) -> Cents {
        self.schedule.iter().map(|x| x.interest).sum()
    }
}

pub fn loan_data(snap: &Snapshot, loan_id: i64) -> Option<LoanReceipt> {
    let loan = snap.loan(loan_id)?;
    let client = snap.client(loan.client_id)?;
    let terms = &loan.terms;
    Some(LoanReceipt {
        loan_id,
        loan_label: snap.loan_label(loan_id),
        business: snap.settings.receipt_title(),
        company: snap.settings.receipt_company_lines(),
        client: ClientLines::new(client, snap.settings.receipt_client),
        start_date: terms.start_date,
        principal: terms.principal,
        method: terms.method,
        rate_line: terms.rate_line(),
        conversion: terms.period_rate().conversion_note(),
        frequency: terms.frequency,
        late_fee_rate: terms.late_fee_rate,
        late_fee_mode: loan.late_fee_mode,
        interest_per_period: terms.interest_per_period(),
        interest_after_half: terms.period_rate().interest(terms.principal - terms.principal / 2),
        schedule: if terms.method.has_installments() { loan.schedule.clone() } else { Vec::new() },
        schedule_edited: loan.schedule_edited,
        notes: loan.notes.clone(),
    })
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The business logo as an inline image, or nothing.
fn logo_html(snap: &Snapshot) -> String {
    snap.logo
        .as_ref()
        .map(|png| {
            use base64::Engine as _;
            let b64 = base64::engine::general_purpose::STANDARD.encode(png);
            format!("<img class=\"logo\" src=\"data:image/png;base64,{b64}\" alt=\"\">")
        })
        .unwrap_or_default()
}

/// Styles shared by every receipt, byte for byte the web app's
/// (src/receipts/receipt.css there; both repositories check the same hash).
const RECEIPT_CSS: &str = include_str!("receipt.css");

/// Manrope, built into every receipt so every device draws the same letters
/// (owner pick P2, 2026-12-01; the web's receipt-font.ts holds the same file).
const RECEIPT_FONT: &[u8] = include_bytes!("../../assets/fonts/Manrope-latin.woff2");

/// The receipt's `@font-face`, the same line the web app writes.
fn font_face() -> &'static str {
    static FACE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        use base64::Engine as _;
        let b64 = base64::engine::general_purpose::STANDARD.encode(RECEIPT_FONT);
        format!(
            "@font-face {{ font-family: \"Acervus Receipt\"; src: url(\"data:font/woff2;base64,{b64}\") format(\"woff2\"); font-weight: 200 800; }}\n"
        )
    });
    &FACE
}

/// Each roll's class in receipt.css (its width and printing margins).
fn roll_class(paper: Paper) -> Option<&'static str> {
    match paper {
        Paper::Letter => None,
        Paper::Roll58 => Some("r58"),
        Paper::Roll80 => Some("r80"),
        Paper::Roll112 => Some("r112"),
    }
}

/// What makes a page open the print window when the browser shows it. Save
/// PDF (V2 slice 3) leaves it out: Edge prints the page itself.
const AUTO_PRINT: &str =
    "<script>window.addEventListener('load', function () { setTimeout(function () { window.print(); }, 250); });</script>";

/// The page without its own print window, for Save PDF.
pub fn without_auto_print(page: &str) -> String {
    page.replace(AUTO_PRINT, "")
}

/// A complete receipt page around `body`, which prints itself when opened.
/// Every printed page carries the receipt's name and its page number.
fn page(title: &str, body: &str) -> String {
    page_with(title, "", body)
}

/// `page` with an extra class on the sheet, for a receipt's own layout.
fn page_with(title: &str, class: &str, body: &str) -> String {
    page_on(title, class, body, Paper::Letter)
}

/// A page on `paper`: Letter pages carry the name and page numbers; a
/// thermal roll is one column at its head's width, black only.
fn page_on(title: &str, class: &str, body: &str, paper: Paper) -> String {
    let lang = i18n::get().key();
    let print = esc(t("Print", "Imprimir"));
    let (page_word, of) = (t("Page", "Página"), t("of", "de"));
    // CSS strings can't hold a raw double quote.
    let footer = esc(title).replace('"', "'");
    let roll = roll_class(paper);
    let sheet = ["sheet", class]
        .into_iter()
        .chain(roll.map(|r| ["roll", r]).into_iter().flatten())
        .filter(|c| !c.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        r#"<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
{font}{page_rule}
{RECEIPT_CSS}</style>
</head>
<body>
<div class="{sheet}">
{body}
</div>
<div class="actions"><button onclick="window.print()">{print}</button></div>
{auto_print}
</body>
</html>
"#,
        title = esc(title),
        auto_print = AUTO_PRINT,
        font = font_face(),
        page_rule = match roll {
            Some(_) => "@page { margin: 0; }".to_string(),
            None => format!(
                r#"@page {{ size: letter; margin: 0.5in;
    @bottom-left {{ content: "{footer}"; font: 7.5pt "Acervus Receipt", Arial, sans-serif; color: #5f6570; }}
    @bottom-right {{ content: "{page_word} " counter(page) " {of} " counter(pages); font: 7.5pt "Acervus Receipt", Arial, sans-serif; color: #5f6570; }}
  }}"#
            ),
        },
    )
}

fn row(label: &str, value: String, class: &str) -> String {
    format!("<tr class=\"{class}\"><td>{}</td><td class=\"num\">{value}</td></tr>", esc(label))
}

/// A check mark, drawn rather than the character, which comes from whatever
/// font a device has. The web app draws the same one.
const CHECK: &str = r#"<svg class="check" viewBox="0 0 12 12" aria-hidden="true"><path d="M2.2 6.4l2.4 2.4 5.2-5.6" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;

fn status(class: &str, text: &str, check: bool) -> String {
    let mark = if check { format!("{CHECK} ") } else { String::new() };
    format!("<span class=\"st {class}\">{mark}{}</span>", esc(text))
}

/// The header: logo, the company details ticked in Settings, what the
/// document is and its number. A detail that is off or empty leaves no gap.
fn header(snap: &Snapshot, company: &CompanyLines, kind: &str, number: &str, date_label: &str, date: &str) -> String {
    let name = company.name.as_deref().map(|n| format!("<h1>{}</h1>", esc(n))).unwrap_or_default();
    // The address may wrap on a roll; a phone number never breaks.
    let address = company.address.as_deref().map(|a| format!("<span>{}</span>", esc(a)));
    let phone = company.phone.as_deref().map(|p| format!("<span class=\"tel\">{}</span>", esc(p)));
    let contact: Vec<String> = [address, phone].into_iter().flatten().collect();
    let contact = if contact.is_empty() { String::new() } else { format!("<p class=\"contact\">{}</p>", contact.join(" · ")) };
    format!(
        r#"<div class="top">
  <div class="brand">{logo}<div>{name}{contact}<p class="kind">{kind} · {no} {number}</p></div></div>
  <div class="doc"><span class="muted">{date_label}</span><b>{date}</b></div>
</div>"#,
        logo = logo_html(snap),
        kind = esc(kind),
        no = esc(t("No.", "No.")),
        date_label = esc(date_label),
        date = esc(date),
    )
}

/// The client block, or nothing when no detail is printed.
fn client_block(c: &ClientLines) -> String {
    let rows = c.rows();
    if rows.is_empty() {
        return String::new();
    }
    let rows: String = rows.iter().map(|(label, v)| format!("<tr><td>{}</td><td>{}</td></tr>", esc(label), esc(v))).collect();
    format!("<div class=\"block\"><p class=\"label\">{}</p><table class=\"kv left\">{rows}</table></div>", esc(t("Client", "Cliente")))
}

/// The loan's details; `show` leaves out the parts switched off in
/// Settings (the loan date is always printed).
fn loan_block(loan_label: &str, method: Method, rate_line: &str, principal: String, start: String, show: ReceiptShow) -> String {
    let rows = [
        show.loan_number.then(|| row(t("Loan", "Préstamo"), esc(loan_label), "")),
        show.cycle.then(|| row(t("Type", "Tipo"), esc(method.short_label()), "")),
        show.rate.then(|| row(t("Interest rate", "Tasa de interés"), esc(rate_line), "")),
        show.amount_lent.then(|| row(t("Amount lent", "Monto prestado"), principal, "")),
        Some(row(t("Loan date", "Fecha del préstamo"), start, "")),
    ]
    .into_iter()
    .flatten()
    .collect::<String>();
    format!("<div class=\"block\"><p class=\"label\">{}</p><table class=\"kv\">{rows}</table></div>", esc(t("Loan", "Préstamo")))
}

/// Says the receipt runs onto another page (`message`) when its `rows`
/// are more than `fit`, rather than leaving anything out.
fn overflow_note(rows: usize, fit: usize, message: &str) -> String {
    if rows <= fit {
        return String::new();
    }
    format!("<p class=\"note\">{}</p>", esc(message))
}

fn standing_html(s: Standing, paid: Cents) -> String {
    match s {
        Standing::Paid => status("ok", t("Paid", "Pagada"), true),
        Standing::PartlyPaid => status("part", t("Partly paid", "Pago parcial"), false),
        Standing::Overdue if paid > 0 => status("late", t("Overdue · partly paid", "Atrasada · pago parcial"), false),
        Standing::Overdue => status("late", t("Overdue", "Atrasada"), false),
        Standing::Pending => status("pend", t("Pending", "Pendiente"), false),
    }
}

/// The installment schedule as it stands after the payment.
fn schedule_table(d: &ReceiptData, m: &dyn Fn(Cents) -> String, ds: DateStyle) -> String {
    let rows: String = d
        .schedule
        .iter()
        .map(|x| {
            let this = if x.this_payment > 0 { m(x.this_payment) } else { String::new() };
            format!(
                "<tr class=\"{cls}\"><td>{seq}</td><td>{due}</td><td class=\"num\">{amount}</td><td class=\"num\">{this}</td><td class=\"num\">{paid}</td><td class=\"num\">{left}</td><td>{st}</td></tr>",
                cls = if x.this_payment > 0 { "this" } else { "" },
                seq = x.seq,
                due = esc(&ds.format(x.due)),
                amount = m(x.amount),
                paid = m(x.paid),
                left = if x.remaining > 0 { m(x.remaining) } else { "—".into() },
                st = standing_html(x.standing, x.paid),
            )
        })
        .collect();
    let (paid, total) = d.installments_paid.unwrap_or_default();
    format!(
        r#"<div class="block"><h2>{title} <span class="muted">· {progress}</span></h2>
<table class="grid sched"><colgroup><col class="c-seq"><col class="c-due"><col><col><col><col><col class="c-st"></colgroup><thead><tr><th>#</th><th>{due}</th><th class="num">{amount}</th><th class="num">{this}</th><th class="num">{paid_h}</th><th class="num">{left}</th><th>{status}</th></tr></thead><tbody>{rows}</tbody></table></div>"#,
        title = esc(t("Installments", "Cuotas")),
        progress = esc(&tr!("{paid} of {total} paid in full", "{paid} de {total} pagadas por completo")),
        due = esc(t("Due date", "Vence")),
        amount = esc(t("Amount", "Monto")),
        this = esc(t("This payment", "Este pago")),
        paid_h = esc(t("Paid", "Pagado")),
        left = esc(t("Left", "Falta")),
        status = esc(t("Status", "Estado")),
    )
}

/// Every payment on the loan up to this one, oldest first.
fn history_table(d: &ReceiptData, m: &dyn Fn(Cents) -> String, ds: DateStyle) -> String {
    let installment_loan = d.method.has_installments();
    let rows: String = d
        .history
        .iter()
        .map(|h| {
            let applied = if h.standing == PaymentStanding::Void {
                esc(t("Reversed", "Revertido"))
            } else if installment_loan {
                h.installments
                    .iter()
                    .map(|x| {
                        if x.paid {
                            format!("#{} {CHECK}", x.seq)
                        } else {
                            let left = m(x.remaining);
                            format!("#{} ({})", x.seq, esc(&tr!("{left} left", "faltan {left}")))
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("<br>")
            } else {
                let parts = [(t("Fee", "Cargo"), h.fee), (t("Interest", "Interés"), h.interest), (t("Capital", "Capital"), h.principal)];
                parts.iter().filter(|(_, v)| *v > 0).map(|(l, v)| format!("{} {}", esc(l), m(*v))).collect::<Vec<_>>().join("<br>")
            };
            let st = match h.standing {
                PaymentStanding::PaidOff => status("ok", t("Loan paid off", "Préstamo saldado"), true),
                PaymentStanding::Settled if installment_loan => status("ok", t("Settled", "Saldado"), true),
                PaymentStanding::Settled => status("ok", t("Interest paid to date", "Interés al día"), true),
                PaymentStanding::Partial(left) => {
                    let left = m(left);
                    let text = if installment_loan {
                        tr!("Partly paid · {left} left", "Pago parcial · faltan {left}")
                    } else {
                        tr!("Partly paid · {left} interest left", "Pago parcial · faltan {left} de interés")
                    };
                    status("part", &text, false)
                }
                PaymentStanding::Void => status("void", t("Void · not counted", "Anulado · no cuenta"), false),
            };
            let cls = match (h.current, h.standing) {
                (true, _) => "this",
                (_, PaymentStanding::Void) => "void",
                _ => "",
            };
            let tag = if h.current { format!("<span class=\"tag\">{}</span>", esc(t("This receipt", "Este recibo"))) } else { String::new() };
            let left = if h.standing == PaymentStanding::Void { String::new() } else { m(h.capital_left) };
            format!(
                "<tr class=\"{cls}\"><td>{date}{tag}</td><td class=\"num amt\">{amount}</td><td>{applied}</td><td class=\"num\">{left}</td><td>{st}</td></tr>",
                date = esc(&ds.format(h.paid_on)),
                amount = m(h.amount),
            )
        })
        .collect();
    let counted = d.history.iter().filter(|h| h.standing != PaymentStanding::Void).count();
    let n = i18n::count(counted, "payment", "payments", "pago", "pagos");
    format!(
        r#"<div class="block"><h2>{title} <span class="muted">· {sub}</span></h2>
<table class="grid hist"><colgroup><col class="c-date"><col class="c-amt"><col><col class="c-left"><col class="c-st"></colgroup><thead><tr><th>{date}</th><th class="num">{amount}</th><th>{applied}</th><th class="num">{capital}</th><th>{status}</th></tr></thead><tbody>{rows}</tbody></table></div>"#,
        title = esc(t("Payment history", "Historial de pagos")),
        sub = esc(&tr!("{n}, oldest first", "{n}, del más antiguo al más reciente")),
        date = esc(t("Date", "Fecha")),
        amount = esc(t("Amount", "Monto")),
        applied = esc(if installment_loan { t("Installments", "Cuotas") } else { t("Applied to", "Aplicado a") }),
        capital = esc(t("Capital left", "Capital restante")),
        status = esc(t("Status", "Estado")),
    )
}

/// The payment receipt as a complete HTML document in the current language.
pub fn render(d: &ReceiptData, snap: &Snapshot) -> String {
    let money = snap.settings.money();
    let ds = snap.settings.date_style;
    let m = |c: Cents| esc(&money.format(c));
    let number = format!("{:06}", d.payment_id);
    let installment_loan = d.method.has_installments();
    // The optional parts the business chose to print (Settings › Receipts).
    let show = snap.settings.receipt_show;
    let paper = snap.settings.receipt_paper;
    if snap.settings.receipt_format == ReceiptFormat::Next || roll_class(paper).is_some() {
        return render_next(d, snap, paper);
    }

    let mut paid = vec![row(t("Amount paid", "Monto pagado"), m(d.amount), "total")];
    if let Some(w) = d.paid_with {
        paid.push(row(t("Paid with", "Forma de pago"), esc(w.label()), "sub"));
    }
    if d.fee > 0 && show.late_fees {
        paid.push(row(if installment_loan { t("Late fees", "Cargos por mora") } else { t("Fee", "Cargo") }, m(d.fee), "sub"));
    }
    if show.split {
        paid.push(row(t("Interest", "Interés"), m(d.interest), "sub"));
        paid.push(row(t("Capital", "Abono a capital"), m(d.principal), "sub"));
    }

    let mut bal = vec![
        row(t("Capital before this payment", "Capital antes de este pago"), m(d.principal_before), ""),
        row(t("Capital remaining", "Capital pendiente"), m(d.principal_after), ""),
    ];
    if d.interest_after > 0 {
        bal.push(row(t("Interest pending", "Interés pendiente"), m(d.interest_after), ""));
    }
    if d.fees_after > 0 && show.late_fees {
        bal.push(row(t("Late fees pending", "Cargos por mora pendientes"), format!("<span class=\"neg\">{}</span>", m(d.fees_after)), ""));
    }
    if d.overdue_after > 0 && installment_loan {
        bal.push(row(t("Due and unpaid now", "Vencido sin pagar"), format!("<span class=\"neg\">{}</span>", m(d.overdue_after)), ""));
    }
    bal.push(match d.left_to_pay {
        Some(left) => row(t("Total left to pay", "Total por pagar"), m(left), "total"),
        None => row(t("Total owed now", "Total adeudado"), m(d.owed_after()), "total"),
    });
    let repaid = percent_label(d.original_principal - d.principal_after, d.original_principal).unwrap_or_else(|| "0.0%".into());
    let status_line = if d.balance_after() <= 0 {
        format!(
            "<p class=\"note done\">{CHECK} {}</p>",
            esc(t("This loan is fully paid. Thank you!", "Este préstamo quedó saldado. ¡Gracias!"))
        )
    } else {
        let next = d
            .next_due
            .filter(|_| show.installments)
            .map(|(date, amount)| {
                let (date, amount) = (ds.format(date), money.format(amount));
                tr!(" Next installment: {date} · {amount}.", " Próxima cuota: {date} · {amount}.")
            })
            .unwrap_or_default();
        let line = if show.balance {
            tr!("{repaid} of the capital repaid.{next}", "{repaid} del capital pagado.{next}")
        } else {
            next.trim().to_string()
        };
        if line.is_empty() { String::new() } else { format!("<p class=\"note\">{}</p>", esc(&line)) }
    };

    let void = d
        .reversed
        .as_ref()
        .map(|r| format!("<div class=\"void\">{}<span>{}</span></div>", esc(t("VOID", "ANULADO")), esc(r)))
        .unwrap_or_default();
    let notes = if d.notes.trim().is_empty() {
        String::new()
    } else {
        format!("<p class=\"muted\">{} {}</p>", esc(t("Note:", "Nota:")), esc(&d.notes))
    };
    let schedule = if installment_loan && show.installments { schedule_table(d, &m, ds) } else { String::new() };
    let schedule_rows = if d.schedule.is_empty() || schedule.is_empty() { 0 } else { d.schedule.len() + 2 };
    let history_rows = if show.history { d.history.iter().map(|h| h.installments.len().max(1)).sum::<usize>() } else { 0 };
    // A contact line and a closing line longer than the built-in one take
    // room on the page too.
    let footer = snap.settings.receipt_text.payment_footer();
    // The "Paid with" line counts as one row (it sits in the summary).
    let extra = contact_rows(&d.company) + text_rows(&footer).saturating_sub(1) + usize::from(d.paid_with.is_some());
    let rows = schedule_rows + history_rows + extra;
    let title = tr!("Receipt {number}", "Recibo {number}");
    let body = format!(
        r#"{void}
{header}
<div class="cols">{client}{loan}</div>
<div class="cols">
  <div class="block"><p class="label">{paid_l}</p><table class="kv">{paid}</table></div>
  {balance}
</div>
{status_line}
{overflow}
{schedule}
{history}
{notes}
<div class="end"><span>{thanks}</span><span>{reference}</span></div>"#,
        header = header(
            snap,
            &d.company,
            t("Payment receipt", "Recibo de pago"),
            &number,
            t("Date paid", "Fecha de pago"),
            &ds.format(d.paid_on)
        ),
        client = client_block(&d.client),
        loan = loan_block(&d.loan_label, d.method, &d.rate_line, m(d.original_principal), esc(&ds.format(d.start_date)), show),
        paid_l = esc(t("This payment", "Este pago")),
        paid = paid.join(""),
        balance = if show.balance {
            format!(
                "<div class=\"block\"><p class=\"label\">{}</p><table class=\"kv\">{}</table></div>",
                esc(t("Balance after this payment", "Saldo después de este pago")),
                bal.join("")
            )
        } else {
            String::new()
        },
        overflow = overflow_note(
            rows,
            PAYMENT_PAGE_ROWS,
            t(
                "This loan has a long history, so the receipt continues on the next page. Every payment is listed.",
                "Este préstamo tiene un historial largo, así que el recibo continúa en la página siguiente. Aparecen todos los pagos.",
            ),
        ),
        history = if show.history { history_table(d, &m, ds) } else { String::new() },
        thanks = esc(&company_tags(d.business.clone(), &d.company).fill(&snap.settings.receipt_text.payment_footer())),
        reference = {
            let receipt = format!("{} {number}", esc(t("Receipt", "Recibo")));
            if show.loan_number { format!("{} {} · {receipt}", esc(t("Loan", "Préstamo")), esc(&d.loan_label)) } else { receipt }
        },
    );
    page(&title, &body)
}

/// The short payment receipt: what was paid and what to pay next, always
/// one short page; the receipt on thermal rolls. The same figures as the
/// full one (the web's `nextPaymentReceipt`).
fn render_next(d: &ReceiptData, snap: &Snapshot, paper: Paper) -> String {
    let money = snap.settings.money();
    let ds = snap.settings.date_style;
    let m = |c: Cents| esc(&money.format(c));
    let number = format!("{:06}", d.payment_id);
    let installment_loan = d.method.has_installments();
    let show = snap.settings.receipt_show;

    let mut split = Vec::new();
    if let Some(w) = d.paid_with {
        split.push(row(t("Paid with", "Forma de pago"), esc(w.label()), "sub"));
    }
    if d.fee > 0 && show.late_fees {
        split.push(row(if installment_loan { t("Late fees", "Cargos por mora") } else { t("Fee", "Cargo") }, m(d.fee), "sub"));
    }
    if show.split {
        split.push(row(t("Interest", "Interés"), m(d.interest), "sub"));
        split.push(row(t("Capital", "Abono a capital"), m(d.principal), "sub"));
    }
    let loan_rows = [
        show.loan_number.then(|| row(t("Loan", "Préstamo"), esc(&d.loan_label), "")),
        Some(row(t("Loan date", "Fecha del préstamo"), esc(&ds.format(d.start_date)), "")),
    ]
    .into_iter()
    .flatten()
    .collect::<String>();

    let next = if d.balance_after() <= 0 {
        format!(
            "<p class=\"note done\">{CHECK} {}</p>",
            esc(t("This loan is fully paid. Thank you!", "Este préstamo quedó saldado. ¡Gracias!"))
        )
    } else if let Some(n) = d.next {
        let label = if n.interest {
            t("Your next interest payment", "Su próximo pago de interés")
        } else {
            t("Your next payment", "Su próximo pago")
        };
        let when = match n.on {
            Some(on) => {
                let on = ds.format(on);
                tr!("By {on}", "A más tardar el {on}")
            }
            None => t("Due now", "Vence ahora").to_string(),
        };
        let late = match (n.late, n.on) {
            (0, _) => String::new(),
            (late, Some(_)) => {
                let late = money.format(late);
                format!(
                    "<p class=\"late\">{}</p>",
                    esc(&tr!(
                        "Includes {late} that is already late. Please pay it as soon as you can.",
                        "Incluye {late} que ya está atrasado. Por favor páguelo lo antes posible."
                    ))
                )
            }
            (_, None) => format!(
                "<p class=\"late\">{}</p>",
                esc(t(
                    "All of it is already late. Please pay it as soon as you can.",
                    "Todo ya está atrasado. Por favor páguelo lo antes posible."
                ))
            ),
        };
        format!(
            "<div class=\"next\"><p class=\"label\">{}</p><div class=\"next-row\"><span class=\"when\">{}</span><span class=\"amt\">{}</span></div>{late}</div>",
            esc(label),
            esc(&when),
            m(n.amount)
        )
    } else {
        String::new()
    };

    let facts = if show.balance && d.balance_after() > 0 {
        let mut f = vec![(t("Still owed in total", "Total pendiente").to_string(), money.format(d.balance_after()))];
        if let Some((paid, total)) = d.installments_paid {
            f.push((
                t("Installments paid in full", "Cuotas pagadas por completo").to_string(),
                tr!("{paid} of {total}", "{paid} de {total}"),
            ));
        }
        let repaid = percent_label(d.original_principal - d.principal_after, d.original_principal).unwrap_or_else(|| "0.0%".into());
        f.push((t("Capital repaid", "Capital pagado").to_string(), repaid));
        format!(
            "<div class=\"facts\">{}</div>",
            f.iter().map(|(l, v)| format!("<span>{} <b>{}</b></span>", esc(l), esc(v))).collect::<String>()
        )
    } else {
        String::new()
    };

    let void = d
        .reversed
        .as_ref()
        .map(|r| format!("<div class=\"void\">{}<span>{}</span></div>", esc(t("VOID", "ANULADO")), esc(r)))
        .unwrap_or_default();
    let notes = if d.notes.trim().is_empty() {
        String::new()
    } else {
        format!("<p class=\"muted\">{} {}</p>", esc(t("Note:", "Nota:")), esc(&d.notes))
    };
    let title = tr!("Receipt {number}", "Recibo {number}");
    let body = format!(
        r#"{void}
{header}
<div class="cols">{client}<div class="block"><p class="label">{loan_l}</p><table class="kv">{loan_rows}</table></div></div>
<div class="block"><p class="label">{paid_l}</p>
<div class="paid-big"><span>{amount_l}</span><span class="amt">{amount}</span></div>
{split}</div>
{next}
{facts}
{notes}
<div class="end"><span>{thanks}</span><span>{reference}</span></div>"#,
        header = header(
            snap,
            &d.company,
            t("Payment receipt", "Recibo de pago"),
            &number,
            t("Date paid", "Fecha de pago"),
            &ds.format(d.paid_on)
        ),
        client = client_block(&d.client),
        loan_l = esc(t("Loan", "Préstamo")),
        paid_l = esc(t("This payment", "Este pago")),
        amount_l = esc(t("Amount paid", "Monto pagado")),
        amount = m(d.amount),
        split = if split.is_empty() { String::new() } else { format!("<table class=\"kv\">{}</table>", split.join("")) },
        thanks = esc(&company_tags(d.business.clone(), &d.company).fill(&snap.settings.receipt_text.payment_footer())),
        reference = {
            let receipt = format!("{} {number}", esc(t("Receipt", "Recibo")));
            if show.loan_number { format!("{} {} · {receipt}", esc(t("Loan", "Préstamo")), esc(&d.loan_label)) } else { receipt }
        },
    );
    page_on(&title, "short", &body, paper)
}

/// The loan receipt: the terms the client agreed to, the schedule of an
/// installment loan, how payments work and space for both signatures.
pub fn render_loan(d: &LoanReceipt, snap: &Snapshot) -> String {
    let money: MoneyFormat = snap.settings.money();
    let ds = snap.settings.date_style;
    let m = |c: Cents| esc(&money.format(c));
    // The loan's reference (or the client's own loan number without its "#"),
    // never the business's count of loans.
    let number = d.loan_label.trim_start_matches('#').to_string();
    let installment_loan = d.method.has_installments();

    // The same switches as payment receipts (Settings › Receipts).
    let show = snap.settings.receipt_show;
    let schedule_shown = installment_loan && show.installments;
    let mut terms = Vec::new();
    if show.amount_lent {
        terms.push(row(t("Amount lent", "Monto prestado"), m(d.principal), "total"));
    }
    if show.cycle {
        terms.push(row(t("Loan type", "Tipo de préstamo"), esc(d.method.short_label()), ""));
    }
    if show.rate {
        terms.push(row(t("Interest rate", "Tasa de interés"), esc(&d.rate_line), ""));
    }
    if show.cycle {
        terms.push(row(t("Payments", "Pagos"), esc(d.frequency.label()), ""));
    }
    let schedule_html: String = if installment_loan {
        let total_interest = d.total_interest();
        if show.installments {
            terms.push(row(t("Installments", "Cuotas"), d.schedule.len().to_string(), ""));
        }
        if show.rate {
            terms.push(row(t("Total interest", "Interés total"), m(total_interest), ""));
        }
        if d.late_fee_rate.0 > 0 && show.late_fees {
            terms.push(row(t("Late fee", "Cargo por mora"), esc(&d.late_fee_rate.percent_label()), ""));
        }
        if show.amount_lent && show.rate {
            terms.push(row(t("Total to repay", "Total a pagar"), m(d.principal + total_interest), "total"));
        }
        let mut left = d.principal;
        let rows: String = d
            .schedule
            .iter()
            .map(|x| {
                left -= x.principal;
                format!(
                    "<tr><td>{}</td><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\"><b>{}</b></td><td class=\"num\">{}</td></tr>",
                    x.seq,
                    esc(&ds.format(x.due)),
                    m(x.principal),
                    m(x.interest),
                    m(x.total()),
                    m(left)
                )
            })
            .collect();
        let schedule_html = format!(
            "<div class=\"block\"><h2>{}</h2><table class=\"grid plan\"><colgroup><col class=\"c-seq\"><col class=\"c-due\"><col><col><col><col></colgroup><thead><tr><th>#</th><th>{}</th><th class=\"num\">{}</th><th class=\"num\">{}</th><th class=\"num\">{}</th><th class=\"num\">{}</th></tr></thead><tbody>{rows}</tbody></table></div>",
            esc(t("Payment schedule", "Calendario de pagos")),
            esc(t("Due date", "Vence")),
            esc(t("Capital", "Capital")),
            esc(t("Interest", "Interés")),
            esc(t("Payment", "Cuota")),
            esc(t("Capital left", "Restante")),
        );
        if show.installments { schedule_html } else { String::new() }
    } else {
        // An open loan has no schedule: no due dates are printed.
        if show.rate {
            terms.push(row(t("Interest per payment", "Interés por pago"), m(d.interest_per_period), ""));
        }
        String::new()
    };

    // How payments work: the lines for this loan type from Settings (the
    // built-in wording unless changed), with this loan's figures filled in.
    let text = &snap.settings.receipt_text;
    let plain = |c: Cents| money.format(c);
    let half = d.principal / 2;
    let tags = Tags {
        amount: plain(d.principal),
        interest: plain(d.interest_per_period),
        late_fee: d.late_fee_rate.percent_label(),
        late_fee_how: super::receipt_text::fee_how(d.late_fee_mode).to_string(),
        conversion: d.conversion.clone().unwrap_or_default(),
        example_payment: plain(d.interest_per_period + half),
        example_capital: plain(half),
        next_interest: plain(d.interest_after_half),
        ..company_tags(d.business.clone(), &d.company)
    };
    let late_fee = installment_loan && d.late_fee_rate.0 > 0 && show.late_fees;
    let edited = installment_loan && d.schedule_edited;
    // Those lines quote the amount and the interest, so they go when either is hidden.
    let rules = if show.amount_lent && show.rate {
        receipt_text::lines_for(&text.rules(RuleSet::of(d.method)), &tags, d.conversion.is_some(), late_fee, edited)
    } else {
        Vec::new()
    };
    let heading = tags.fill(&text.heading());
    let rules_html = if rules.is_empty() {
        String::new()
    } else {
        let items: String = rules.iter().map(|r| format!("<li>{}</li>", esc(r))).collect();
        let h = if heading.trim().is_empty() { String::new() } else { format!("<h2>{}</h2>", esc(&heading)) };
        format!("<div class=\"rules\">{h}<ul>{items}</ul></div>")
    };
    let notes = if d.notes.trim().is_empty() {
        String::new()
    } else {
        format!("<p class=\"muted\">{} {}</p>", esc(t("Notes:", "Notas:")), esc(&d.notes))
    };
    let title = tr!("Loan receipt {number}", "Recibo de préstamo {number}");
    // The client's name appears only where Settings allows it.
    let (amount, date) = (m(d.principal), esc(&ds.format(d.start_date)));
    let caption = tags.fill(&text.client_sign());
    let (received, client_sign) = match &d.client.name {
        Some(name) => {
            let sign = if caption.trim().is_empty() { name.clone() } else { format!("{caption}: {name}") };
            let name = esc(name);
            let line = if show.amount_lent {
                tr!("{name} received {amount} on {date}.", "{name} recibió {amount} el {date}.")
            } else {
                tr!("{name} received this loan on {date}.", "{name} recibió este préstamo el {date}.")
            };
            (line, esc(&sign))
        }
        None if show.amount_lent => {
            (tr!("The client received {amount} on {date}.", "El cliente recibió {amount} el {date}."), esc(&caption))
        }
        None => (tr!("The client received this loan on {date}.", "El cliente recibió este préstamo el {date}."), esc(&caption)),
    };
    let closing = tags.fill(&text.loan_footer());
    let closing = if closing.trim().is_empty() { String::new() } else { format!("<p class=\"closing\">{}</p>", esc(&closing)) };

    // Whether the receipt runs past one page (measured in Edge, see
    // `LOAN_TEXT_PT`): the schedule, the wording and the optional lines.
    let mut used = rules_pt(&rules) + paragraph_pt(&d.notes) + paragraph_pt(&closing);
    if contact_rows(&d.company) > 0 {
        used += LINE_PT;
    }
    if schedule_shown {
        used += SCHEDULE_HEAD_PT + SCHEDULE_ROW_PT * d.schedule.len() as f32;
    }
    let overflow = if schedule_shown && d.schedule.len() > LOAN_PAGE_ROWS {
        overflow_note(
            d.schedule.len(),
            LOAN_PAGE_ROWS,
            t(
                "The schedule continues on the next page; the signatures are at the end.",
                "El calendario continúa en la página siguiente; las firmas están al final.",
            ),
        )
    } else if used > LOAN_TEXT_PT {
        format!(
            "<p class=\"note\">{}</p>",
            esc(t(
                "This receipt continues on the next page; the signatures are at the end.",
                "Este recibo continúa en la página siguiente; las firmas están al final.",
            ))
        )
    } else {
        String::new()
    };
    let body = format!(
        r#"<div class="body">
{header}
<div class="cols">{client}<div class="block"><p class="label">{terms_l}</p><table class="kv">{terms}</table></div></div>
<p class="received">{received}</p>
{overflow}
{schedule_html}
{rules_html}
{notes}
</div>
<div class="foot"><div class="sign"><div>{client_sign}</div><div>{lender_sign}</div></div>{closing}</div>"#,
        header = header(
            snap,
            &d.company,
            t("Loan receipt", "Recibo de préstamo"),
            &number,
            t("Loan date", "Fecha del préstamo"),
            &ds.format(d.start_date)
        ),
        client = client_block(&d.client),
        terms_l = esc(&{
            let id = &d.loan_label;
            if show.loan_number { tr!("Loan {id}", "Préstamo {id}") } else { t("Loan", "Préstamo").to_string() }
        }),
        terms = terms.join(""),
        lender_sign = esc(&tags.fill(&text.lender_sign())),
    );
    page_with(&title, "loan", &body)
}

/// The values of the `{company}` tag: the company name when receipts print
/// it, otherwise a plain word for the lender.
fn company_tags(business: String, company: &CompanyLines) -> Tags {
    Tags { company: if company.name.is_some() { business } else { t("the lender", "el prestamista").to_string() }, ..Default::default() }
}

/// Lines a piece of text takes on the printed page, roughly: about 130
/// characters fit across a Letter page at receipt sizes.
fn text_rows(s: &str) -> usize {
    s.trim().chars().count().div_ceil(130)
}

/// Points of a loan receipt's Letter page left for the schedule, the "How
/// payments work" list, notes and optional lines once the header, terms,
/// "received" line and signatures are placed. Measured by printing loan
/// receipts with 10 to 20 custom lines of 130 to 500 characters in Edge:
/// without a schedule 445 pt fit and 486 pt spilled; a loan with 6 and with
/// 8 installments fit 242 pt and spilled 324 pt of lines.
const LOAN_TEXT_PT: f32 = 460.0;
/// An installment loan's schedule title, column names and extra terms.
const SCHEDULE_HEAD_PT: f32 = 76.0;
const SCHEDULE_ROW_PT: f32 = 13.7;
/// One printed line of 8.5–9.5 pt text.
const LINE_PT: f32 = 12.0;

/// Points the "How payments work" list takes: rows of about 140 characters
/// at 7.5 pt, the space between items and the heading.
fn rules_pt(lines: &[String]) -> f32 {
    if lines.is_empty() {
        return 0.0;
    }
    14.0 + lines.iter().map(|l| l.chars().count().div_ceil(140).max(1) as f32 * 10.1 + 2.0).sum::<f32>()
}

/// Points a paragraph takes (notes, a closing line), or none when empty.
fn paragraph_pt(s: &str) -> f32 {
    match text_rows(s) {
        0 => 0.0,
        rows => 10.0 + rows as f32 * LINE_PT,
    }
}

/// The header's contact line, when there is one.
fn contact_rows(c: &CompanyLines) -> usize {
    usize::from(c.address.is_some() || c.phone.is_some())
}

/// A payment a collector recorded that waits for an admin: what the client
/// is handed meanwhile.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingLines {
    pub loan_id: i64,
    /// Receipt number; the confirmed payment keeps it.
    pub number: i64,
    pub paid_on: NaiveDate,
    pub amount: Cents,
    pub notes: String,
    pub collector: String,
}

/// The receipt for a payment waiting for confirmation: the amount and date,
/// stamped as pending, without balances (it doesn't count yet; the
/// confirmed receipt, with the same number, shows them).
pub fn render_pending(p: &PendingLines, snap: &Snapshot) -> Option<String> {
    let loan = snap.loan(p.loan_id)?;
    let client = snap.client(loan.client_id)?;
    let money = snap.settings.money();
    let ds = snap.settings.date_style;
    let show = snap.settings.receipt_show;
    let company = snap.settings.receipt_company_lines();
    let lender = company_tags(snap.settings.receipt_title(), &company).company;
    let number = format!("{:06}", p.number);
    let collector = &p.collector;
    let paid = [
        row(t("Amount received", "Monto recibido"), esc(&money.format(p.amount)), "total"),
        row(t("Received by", "Recibido por"), esc(&tr!("{collector}, collector", "{collector}, cobrador")), ""),
    ]
    .join("");
    let notes = if p.notes.trim().is_empty() {
        String::new()
    } else {
        format!("<p class=\"muted\">{} {}</p>", esc(t("Note:", "Nota:")), esc(&p.notes))
    };
    let title = tr!("Receipt {number} (pending)", "Recibo {number} (pendiente)");
    let body = format!(
        r#"{header}
<p class="stamp">{stamp}</p>
<div class="cols">{client}{loan}</div>
<div class="cols"><div class="block"><p class="label">{paid_l}</p><table class="kv">{paid}</table></div></div>
<p class="note">{why}</p>
{notes}
<div class="signs"><span>{client_l}</span><span>{collector_l}</span></div>
<div class="end"><span>{lender}</span><span>{reference}</span></div>"#,
        header =
            header(snap, &company, t("Payment receipt", "Recibo de pago"), &number, t("Date paid", "Fecha de pago"), &ds.format(p.paid_on)),
        stamp = esc(t("Pending confirmation", "Pendiente de confirmación")),
        client = client_block(&ClientLines::new(client, snap.settings.receipt_client)),
        loan = loan_block(
            &snap.loan_label(loan.id),
            loan.terms.method,
            &loan.terms.rate_line(),
            esc(&money.format(loan.terms.principal)),
            esc(&ds.format(loan.terms.start_date)),
            show
        ),
        paid_l = esc(t("This payment", "Este pago")),
        why = esc(&tr!(
            "{lender} applies this payment to the loan once it is confirmed, counted from the date above. The new balance is on the confirmed receipt, with the same number.",
            "{lender} aplica este pago al préstamo cuando lo confirme, contado desde la fecha de arriba. El nuevo saldo aparece en el recibo confirmado, con el mismo número."
        )),
        client_l = esc(t("Client", "Cliente")),
        collector_l = esc(t("Collector", "Cobrador")),
        lender = esc(&lender),
        reference = {
            let receipt = format!("{} {number}", esc(t("Receipt", "Recibo")));
            if show.loan_number {
                format!("{} {} · {receipt}", esc(t("Loan", "Préstamo")), esc(&snap.loan_label(loan.id)))
            } else {
                receipt
            }
        },
    );
    Some(page_on(&title, "", &body, snap.settings.receipt_paper))
}

/// Writes the receipt for a payment waiting for confirmation.
pub fn write_pending(snap: &Snapshot, p: &PendingLines, dir: &Path) -> Result<PathBuf> {
    let html = render_pending(p, snap).ok_or_else(|| anyhow!("loan {} not found", p.loan_id))?;
    save(dir, &format!("receipt-{:06}-pending.html", p.number), &html)
}

/// Writes the receipt for `payment_id` into `dir` and returns its path.
pub fn write(snap: &Snapshot, payment_id: i64, dir: &Path) -> Result<PathBuf> {
    let d = data(snap, payment_id).ok_or_else(|| anyhow!("payment {payment_id} not found"))?;
    save(dir, &format!("receipt-{payment_id:06}.html"), &render(&d, snap))
}

/// Writes the loan receipt for `loan_id` into `dir` and returns its path.
pub fn write_loan(snap: &Snapshot, loan_id: i64, dir: &Path) -> Result<PathBuf> {
    let d = loan_data(snap, loan_id).ok_or_else(|| anyhow!("loan {loan_id} not found"))?;
    save(dir, &format!("loan-{loan_id:06}.html"), &render_loan(&d, snap))
}

fn save(dir: &Path, name: &str, html: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(dir).with_context(|| format!("Could not create {}", dir.display()))?;
    let path = dir.join(name);
    std::fs::write(&path, html).with_context(|| format!("Could not write {}", path.display()))?;
    Ok(path)
}

/// What the app's receipt window says about a receipt (V2 slice 3), and the
/// name Save PDF offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    pub client: String,
    pub amount: Cents,
    pub on: NaiveDate,
    /// The number printed on it: "000024", or the reference on a loan receipt.
    pub number: String,
    /// The loan's reference, or "#02" before it has one.
    pub reference: String,
    /// The PDF's file name without ".pdf", as the web names it.
    pub file_name: String,
    /// A cancelled payment's receipt.
    pub cancelled: bool,
}

/// The facts of a payment's receipt.
pub fn payment_facts(snap: &Snapshot, payment_id: i64) -> Option<Facts> {
    let pay = snap.payment(payment_id)?;
    let loan = snap.loan(pay.loan_id)?;
    let number = format!("{payment_id:06}");
    let title = tr!("Receipt {number}", "Recibo {number}");
    Some(facts(snap, loan.client_id, loan.id, pay.amount, pay.paid_on, number, &title, pay.is_reversed()))
}

/// The facts of a loan's receipt (its agreement).
pub fn loan_facts(snap: &Snapshot, loan_id: i64) -> Option<Facts> {
    let loan = snap.loan(loan_id)?;
    let number = snap.loan_label(loan_id).trim_start_matches('#').to_string();
    let title = tr!("Loan receipt {number}", "Recibo de préstamo {number}");
    Some(facts(snap, loan.client_id, loan_id, loan.terms.principal, loan.terms.start_date, number, &title, false))
}

/// The facts of a collector's payment waiting for an admin.
pub fn pending_facts(snap: &Snapshot, p: &PendingLines) -> Option<Facts> {
    let loan = snap.loan(p.loan_id)?;
    let number = format!("{:06}", p.number);
    let title = tr!("Receipt {number} (pending)", "Recibo {number} (pendiente)");
    Some(facts(snap, loan.client_id, loan.id, p.amount, p.paid_on, number, &title, false))
}

#[allow(clippy::too_many_arguments)]
fn facts(
    snap: &Snapshot,
    client_id: i64,
    loan_id: i64,
    amount: Cents,
    on: NaiveDate,
    number: String,
    title: &str,
    cancelled: bool,
) -> Facts {
    let reference = snap.loan_label(loan_id);
    Facts {
        client: snap.client(client_id).map(|c| c.full_name.clone()).unwrap_or_default(),
        amount,
        on,
        number,
        file_name: pdf_name(title, &reference),
        reference,
        cancelled,
    }
}

/// The receipt's title with the loan's reference when it doesn't already
/// hold it ("Recibo 000024 · PA-0100-01"), safe as a Windows file name.
pub fn pdf_name(title: &str, reference: &str) -> String {
    let name = if reference.is_empty() || reference == "—" || title.contains(reference) {
        title.to_string()
    } else {
        format!("{title} · {reference}")
    };
    let safe: String = name.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '-' } else { c }).collect();
    safe.trim_end_matches(['.', ' ']).trim().to_string()
}
