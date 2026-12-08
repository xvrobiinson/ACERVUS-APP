//! The cloud's change history in plain words (the web's
//! `src/lib/history-text.ts`). The cloud keeps each change as field names and
//! stored values ("defaultRate: 100000 → 150000"); this turns one row of
//! `changeLog` (fetched with `data:changes`) into what a person reads: which
//! record it was, then each change by its name in the app, with values written
//! the way the app shows them ("Default interest rate: 10% → 15%"). Settings
//! kept as a group of switches only name the switches that moved. Display
//! text only: nothing here works out money.

use chrono::{Local, TimeZone};
use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::Value;

pub use crate::database::repositories::changes::FieldChange;
use crate::database::repositories::payments::PaidWith;
use crate::domain::installments::FeeMode;
use crate::domain::ledger::{ContractStatus, DisplayStatus};
use crate::domain::loans::{Frequency, Method};
use crate::domain::money::{MoneyFormat, NumberStyle, Rate};
use crate::domain::portfolio::{Account, CapitalKind, EntryKind};
use crate::i18n::{self, Lang, t};
use crate::services::settings::{CURRENCIES, ReceiptFormat, Settings};
use crate::sync::wire::Role;
use crate::tr;
use crate::utils::dates::{DateStyle, parse_iso};

/// One row of the cloud's change log, as Convex returns it.
#[derive(Clone, Debug, PartialEq)]
pub struct CloudChange {
    pub id: String,
    pub entity: String,
    pub entity_id: String,
    pub loan_id: Option<String>,
    pub action: String,
    pub changes: Vec<FieldChange>,
    pub reason: String,
    pub user_id: String,
    pub user_name: String,
    /// Milliseconds since the epoch.
    pub created_at: i64,
}

impl CloudChange {
    /// The document as `data:changes` returns it: `_id`, `entity`,
    /// `entityId`, `loanId`, `action`, `changes[{field, old, new}]`, `reason`,
    /// `userId`, `userName`, `createdAt`. None when it has no entity or
    /// action to read.
    pub fn from_json(v: &Value) -> Option<Self> {
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let entity = v.get("entity")?.as_str()?.to_string();
        let action = v.get("action")?.as_str()?.to_string();
        let changes = v
            .get("changes")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|c| {
                        let part = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
                        Some(FieldChange { field: c.get("field")?.as_str()?.to_string(), old: part("old"), new: part("new") })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(Self {
            id: text("_id"),
            entity,
            entity_id: text("entityId"),
            loan_id: v.get("loanId").and_then(Value::as_str).map(str::to_string),
            action,
            changes,
            reason: text("reason"),
            user_id: text("userId"),
            user_name: text("userName"),
            created_at: v.get("createdAt").and_then(Value::as_f64).map_or(0, |ms| ms as i64),
        })
    }
}

/// Names the history can look up in the books on this device.
pub trait Names {
    fn client(&self, id: &str) -> Option<String>;
    /// A team member's name, from the member record's id.
    fn member(&self, id: &str) -> Option<String>;
    /// The loan's label as the web's `label` ("01" or its reference) and its
    /// client's id.
    fn loan(&self, id: &str) -> Option<(String, String)>;
}

/// One line under a change: `from`/`to` for an edit, `value` otherwise.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub label: String,
    pub value: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
}

impl Line {
    fn value(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self { label: label.into(), value: Some(value.into()), ..Self::default() }
    }
    fn edit(label: impl Into<String>, from: impl Into<String>, to: impl Into<String>) -> Self {
        Self { label: label.into(), from: Some(from.into()), to: Some(to.into()), ..Self::default() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryText {
    /// What the change was about: "Loan 01 · José Martínez", "Settings".
    pub subject: String,
    pub lines: Vec<Line>,
    /// The reason typed in, or the app's own note in the reader's language.
    pub reason: String,
}

/// How the app writes money, days and rates (the business's settings).
#[derive(Clone, Debug)]
pub struct Fmt {
    pub money: MoneyFormat,
    pub date_style: DateStyle,
}

impl Fmt {
    pub fn from_settings(s: &Settings) -> Self {
        Self { money: s.money(), date_style: s.date_style }
    }
    fn money(&self, cents: i64) -> String {
        self.money.format(cents)
    }
    /// A rate as the business writes numbers: "12.5%", or "12,5%" unless
    /// the style is 1,234.56 (the web's `fmt.rate`).
    fn rate(&self, ppm: i64) -> String {
        let label = Rate(ppm).percent_label();
        if self.money.style == NumberStyle::CommaDot { label } else { label.replacen('.', ",", 1) }
    }
    fn day(&self, iso: &str) -> String {
        parse_iso(iso).map_or_else(|| iso.to_string(), |d| self.date_style.format(d))
    }
    /// "Nov 12, 2026, 3:40 PM" in this PC's time zone (the web's medium date
    /// and short time); `raw` when it isn't a moment.
    fn moment(&self, raw: &str) -> String {
        let Some(at) = raw.parse::<i64>().ok().and_then(|ms| Local.timestamp_millis_opt(ms).single()) else {
            return raw.to_string();
        };
        let lang = i18n::get();
        let date = DateStyle::Medium.format_in(at.date_naive(), lang);
        match lang {
            Lang::En => format!("{date}, {}", at.format("%-I:%M %p")),
            _ => format!("{date}, {}", at.format("%H:%M")),
        }
    }
}

/// Kept for the cloud's own bookkeeping.
const HIDDEN: [&str; 1] = ["businessId"];

fn is_money(f: &str) -> bool {
    matches!(f, "amount" | "principal" | "interest" | "fee" | "fee_base" | "received" | "capital")
}
fn is_day(f: &str) -> bool {
    matches!(f, "occurred_on" | "paid_on" | "start_date" | "status_date")
}
fn is_rate(f: &str) -> bool {
    matches!(f, "rate" | "late_fee_rate" | "defaultRate" | "lateFeeRate")
}

/// "receiptAfterLoan" / "late_fee_rate" → "Receipt after loan" / "Late fee rate".
fn words(field: &str) -> String {
    let mut spaced = String::new();
    let mut last: Option<char> = None;
    for c in field.chars() {
        let c = if c == '_' { ' ' } else { c };
        if last.is_some_and(|l| l.is_ascii_lowercase()) && c.is_ascii_uppercase() {
            spaced.push(' ');
        }
        spaced.push(c);
        last = Some(c);
    }
    let lower = spaced.to_lowercase();
    let mut chars = lower.chars();
    chars.next().map(|f| f.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// A JSON object's members in the order they were written.
struct Pairs(Vec<(String, Value)>);

impl<'de> Deserialize<'de> for Pairs {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Members;
        impl<'de> Visitor<'de> for Members {
            type Value = Pairs;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Pairs, A::Error> {
                let mut out = Vec::new();
                while let Some(entry) = m.next_entry::<String, Value>()? {
                    out.push(entry);
                }
                Ok(Pairs(out))
            }
        }
        d.deserialize_map(Members)
    }
}

fn object(v: &str) -> Option<Vec<(String, Value)>> {
    serde_json::from_str::<Pairs>(v).ok().map(|p| p.0)
}

/// An object of only true/false values.
fn switches_of(v: &str) -> Option<Vec<(String, bool)>> {
    object(v)?.into_iter().map(|(k, x)| x.as_bool().map(|b| (k, b))).collect()
}

fn switch(list: &[(String, bool)], key: &str) -> Option<bool> {
    list.iter().find(|(k, _)| k == key).map(|(_, b)| *b)
}

/// `^-?\d+$`, as a number.
fn whole(v: &str) -> Option<i64> {
    let digits = v.strip_prefix('-').unwrap_or(v);
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then(|| v.parse().ok()).flatten()
}

fn is_digits(v: &str) -> bool {
    !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit())
}

fn is_iso_day(v: &str) -> bool {
    let b = v.as_bytes();
    b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
}

fn cut(v: &str) -> String {
    if v.chars().count() > 120 { format!("{}…", v.chars().take(120).collect::<String>()) } else { v.to_string() }
}

fn contract_status_label(key: &str) -> Option<&'static str> {
    Some(match ContractStatus::from_key(key)? {
        ContractStatus::Active => t("Active", "Activo"),
        ContractStatus::PaidOff => DisplayStatus::PaidOff.label(),
        ContractStatus::Defaulted => DisplayStatus::Defaulted.label(),
        ContractStatus::Restructured => DisplayStatus::Restructured.label(),
    })
}

fn role_label(key: &str) -> Option<&'static str> {
    // "viewer": the read-only role before 2026-11-11 (now Accountant).
    if key == "viewer" {
        return Some(t("Viewer", "Solo lectura"));
    }
    Some(match Role::from_key(key)? {
        Role::Owner => t("Owner", "Dueño"),
        Role::Admin => t("Admin", "Administrador"),
        Role::Manager => t("Manager", "Gerente"),
        Role::Accountant => t("Accountant", "Contador"),
        Role::Collector => t("Collector", "Cobrador"),
    })
}

fn entry_kind_label(key: &str) -> Option<&'static str> {
    EntryKind::from_key(key).map(EntryKind::label).or_else(|| CapitalKind::from_key(key).map(CapitalKind::label))
}

/// The receipt part switches, as Settings shows them: (key, label).
fn receipt_parts() -> [(&'static str, &'static str); 9] {
    [
        ("loanNumber", t("Loan number", "Número de préstamo")),
        ("amountLent", t("Amount lent", "Monto prestado")),
        ("rate", t("Interest rate", "Tasa de interés")),
        ("cycle", t("Payment cycle", "Frecuencia de pago")),
        ("installments", t("Installments covered", "Cuotas cubiertas")),
        ("split", t("Interest and capital split", "División entre interés y capital")),
        ("lateFees", t("Late fees", "Mora")),
        ("balance", t("Remaining balance", "Saldo pendiente")),
        ("history", t("Payment history", "Historial de pagos")),
    ]
}

/// What a collector can be shown, as the Team page lists it.
fn collector_view_parts() -> [(&'static str, &'static str); 7] {
    [
        ("amountLent", t("Amount lent", "Monto prestado")),
        ("rate", t("Interest rate", "Tasa de interés")),
        ("contact", t("Client phone and address", "Teléfono y dirección del cliente")),
        ("idNumber", t("Client ID number", "Cédula del cliente")),
        ("history", t("Payment history", "Historial de pagos")),
        ("lateFees", t("Late fees", "Mora")),
        ("notes", t("Client notes", "Notas del cliente")),
    ]
}

/// A change's words, with the books it is read against.
struct Reader<'a> {
    c: &'a CloudChange,
    fmt: &'a Fmt,
    names: &'a dyn Names,
}

impl Reader<'_> {
    fn field_of(&self, f: &str) -> Option<&FieldChange> {
        self.c.changes.iter().find(|x| x.field == f)
    }

    fn value_of(&self, f: &str) -> String {
        self.field_of(f).map(|ch| if ch.new.is_empty() { ch.old.clone() } else { ch.new.clone() }).unwrap_or_default()
    }

    fn label(&self, f: &str) -> String {
        let entity = self.c.entity.as_str();
        match f {
            // Words that depend on what changed.
            "amount" if entity == "late_fee" => t("Late fee", "Mora"),
            "amount" => t("Amount", "Monto"),
            "principal" if entity == "loan" => t("Amount lent", "Monto prestado"),
            "principal" => t("Capital", "Capital"),
            "kind" => t("Type", "Tipo"),
            "notes" if entity == "entry" || entity == "capital" => t("Description", "Descripción"),
            "notes" => t("Notes", "Notas"),
            "account" => t("Account", "Cuenta"),
            "address" => t("Address", "Dirección"),
            "allocation" => t("Applied to", "Aplicado a"),
            "history_relinked" => {
                t("History rows linked to the restored records", "Filas del historial unidas a los registros restaurados")
            }
            "photos_kept" => t("ID photos kept", "Fotos de identificación conservadas"),
            "photos_kept_clients" => t("Clients whose photo was kept", "Clientes cuya foto se conservó"),
            "backup_restored" => t("Backup restored, made on", "Copia restaurada, hecha el"),
            "business_name" => t("Business name", "Nombre del negocio"),
            "client" => t("Client", "Cliente"),
            "collector" => t("Collector", "Cobrador"),
            "description" => t("Description", "Descripción"),
            "email" => t("Email", "Correo"),
            "fee" => t("Late fee", "Mora"),
            "fee_base" => t("Overdue amount it was charged on", "Monto vencido sobre el que se cobró"),
            "frequency" => t("Payment cycle", "Frecuencia de pago"),
            "fullName" => t("Name", "Nombre"),
            "idNumber" => t("ID number", "Identificación"),
            "installments" => t("Installments", "Cuotas"),
            "interest" => t("Interest", "Interés"),
            "interest_period" => t("Interest charged", "Interés cobrado"),
            "invited" => t("Invited", "Invitado"),
            "late_fee_rate" => t("Late fee rate", "Tasa de mora"),
            "late_fee_mode" | "lateFeeMode" => t("How late fees are charged", "Cómo se cobra la mora"),
            "reinvest" => t("Interest reinvested", "Interés reinvertido"),
            "defaultReinvest" => t("Interest reinvested on new loans", "Interés reinvertido en préstamos nuevos"),
            "method" => t("Loan type", "Tipo de préstamo"),
            "occurred_on" => t("Date", "Fecha"),
            "paid_on" => t("Paid on", "Pagado el"),
            "paid_with" => t("Paid with", "Forma de pago"),
            "payments" => t("Payments", "Pagos"),
            "phone" => t("Phone", "Teléfono"),
            "rate" => t("Interest rate", "Tasa de interés"),
            "received" => t("Received", "Recibido"),
            "reference" => t("Reference", "Referencia"),
            "reference_prefix" => t("Reference letters", "Letras de las referencias"),
            "references" => t("References", "Referencias"),
            "role" => t("Role", "Rol"),
            "schedule" => t("Payment plan", "Plan de pagos"),
            "schedule_edited" => t("Plan changed by hand", "Plan cambiado a mano"),
            "start_date" => t("Start date", "Fecha de inicio"),
            "status" => t("Status", "Estado"),
            "status_date" => t("Since", "Desde"),
            "timezone" => t("Time zone", "Zona horaria"),
            "waived" => t("Waived", "Perdonada"),
            // Settings.
            "receiptName" => t("Name on receipts", "Nombre en los recibos"),
            "companyAddress" => t("Business address", "Dirección del negocio"),
            "companyPhone" => t("Business phone", "Teléfono del negocio"),
            "currencyCode" => t("Currency", "Moneda"),
            "numberStyle" => t("Number format", "Formato de números"),
            "dateStyle" => t("Date format", "Formato de fechas"),
            "language" => t("Business language", "Idioma del negocio"),
            "defaultRate" => t("Default interest rate", "Tasa de interés predeterminada"),
            "defaultFrequency" => t("Default payment cycle", "Frecuencia de pago predeterminada"),
            "lateFeeRate" => t("Default late fee rate", "Tasa de mora predeterminada"),
            "receiptAfterPayment" => t("Show the receipt after recording a payment", "Mostrar el recibo al registrar un pago"),
            "receiptAfterLoan" => t("Show the receipt after creating a loan", "Mostrar el recibo al crear un préstamo"),
            "receiptFormat" => t("Payment receipt", "Recibo de pago"),
            other => return words(other),
        }
        .to_string()
    }

    /// A stored value written the way the app shows it.
    fn value(&self, f: &str, v: &str) -> String {
        if v.is_empty() {
            return "—".into();
        }
        let int = whole(v);
        if let (true, Some(n)) = (is_money(f), int) {
            return self.fmt.money(n);
        }
        if let (true, Some(n)) = (is_rate(f), int) {
            return self.fmt.rate(n);
        }
        if is_day(f) && is_iso_day(v) {
            return self.fmt.day(v);
        }
        if v == "true" || v == "false" {
            return if v == "true" { t("Yes", "Sí") } else { t("No", "No") }.into();
        }
        let or_raw = |label: Option<&str>| label.map_or_else(|| v.to_string(), str::to_string);
        match f {
            "references" => {
                // The one-time fill's count (convex/migrations.ts), written in English.
                let counts = v.split_once(" clients, ").and_then(|(c, rest)| Some((c, rest.strip_suffix(" loans")?)));
                match counts {
                    Some((clients, loans)) if is_digits(clients) && is_digits(loans) => {
                        tr!("{clients} clients, {loans} loans", "{clients} clientes, {loans} préstamos")
                    }
                    _ => v.to_string(),
                }
            }
            "client" => self.names.client(v).unwrap_or_else(|| t("A client no longer in the books", "Un cliente que ya no está").into()),
            "frequency" | "interest_period" | "defaultFrequency" => or_raw(Frequency::from_key(v).map(Frequency::label)),
            "method" => or_raw(Method::from_key(v).map(Method::label)),
            "late_fee_mode" | "lateFeeMode" => FeeMode::from_key(v).label().into(),
            "reinvest" | "defaultReinvest" => int.map_or_else(|| v.to_string(), |n| format!("{n}%")),
            "paid_with" => or_raw(PaidWith::from_key(v).map(PaidWith::label)),
            "status" => or_raw(contract_status_label(v)),
            "role" => or_raw(role_label(v)),
            "account" => or_raw(Account::from_key(v).map(Account::label)),
            "kind" => or_raw(entry_kind_label(v)),
            "currencyCode" => match CURRENCIES.iter().find(|c| c.code == v) {
                Some(c) => format!("{} ({})", if i18n::is_es() { c.name_es } else { c.name_en }, c.symbol),
                None => v.to_string(),
            },
            "numberStyle" => NumberStyle::from_key(v).label().into(),
            "dateStyle" => DateStyle::from_key(v).format(chrono::NaiveDate::from_ymd_opt(2026, 12, 31).expect("a real day")),
            "receiptFormat" => if v == "next" { ReceiptFormat::Next } else { ReceiptFormat::Full }.label().into(),
            "language" => match v {
                "es" => "Español".into(),
                "en" => "English".into(),
                _ => v.to_string(),
            },
            "schedule" => self.schedule(v),
            "allocation" => self.allocation(v),
            "installments" | "payments" => int.map_or_else(|| v.to_string(), |n| n.to_string()),
            _ => cut(v),
        }
    }

    /// "<installments>|<total of principal and interest>"
    fn schedule(&self, v: &str) -> String {
        let mut parts = v.split('|');
        match (parts.next().and_then(|c| c.parse::<i64>().ok()), parts.next().and_then(|t| t.parse::<i64>().ok())) {
            (Some(n), Some(total)) => {
                let total = self.fmt.money(total);
                tr!("{n} installments · total {total}", "{n} cuotas · total {total}")
            }
            _ => v.to_string(),
        }
    }

    fn allocation(&self, v: &str) -> String {
        let installment = t("Installment", "Cuota");
        if v == "auto" {
            return t("Oldest installment first", "La cuota más antigua primero").into();
        }
        if let Some(seq) = v.strip_prefix("installment ").filter(|s| is_digits(s)) {
            return format!("{installment} {seq}");
        }
        if let Some(list) = v.strip_prefix("spread ") {
            let parts: Vec<String> = list
                .split(',')
                .filter(|p| !p.is_empty())
                .map(|p| {
                    let (seq, amount) = p.split_once(':').unwrap_or((p, ""));
                    let amount = amount.parse().map_or_else(|_| amount.to_string(), |n| self.fmt.money(n));
                    format!("{installment} {seq}: {amount}")
                })
                .collect();
            return parts.join(" · ");
        }
        let custom: Option<Vec<i64>> = v.strip_prefix("custom ").and_then(|p| p.split('/').map(whole).collect());
        match custom.as_deref() {
            Some([capital, interest, fee]) => format!(
                "{} {} · {} {} · {} {}",
                t("Capital", "Capital"),
                self.fmt.money(*capital),
                t("Interest", "Interés"),
                self.fmt.money(*interest),
                t("Late fee", "Mora"),
                self.fmt.money(*fee)
            ),
            _ => v.to_string(),
        }
    }

    /// A group of switches: one line per switch that moved. None when the new
    /// value isn't a group of switches.
    fn switches(&self, f: &str, old: &str, new: &str) -> Option<Vec<Line>> {
        let a = switches_of(old).unwrap_or_default();
        let b = switches_of(new)?;
        let mut parts: Vec<(String, String)> = Vec::new();
        let mut group = "";
        let add = |parts: &mut Vec<(String, String)>, list: &[(&str, &str)]| {
            parts.extend(list.iter().map(|(k, n)| (k.to_string(), n.to_string())));
        };
        match f {
            "receiptShow" => {
                group = t("Receipts", "Recibos");
                add(&mut parts, &receipt_parts());
            }
            "receiptCompany" => {
                group = t("Receipts", "Recibos");
                add(
                    &mut parts,
                    &[
                        ("name", t("Business name", "Nombre del negocio")),
                        ("address", t("Business address", "Dirección del negocio")),
                        ("phone", t("Business phone", "Teléfono del negocio")),
                    ],
                );
            }
            "receiptClient" => {
                group = t("Receipts", "Recibos");
                add(
                    &mut parts,
                    &[
                        ("name", t("Client's name", "Nombre del cliente")),
                        ("idNumber", t("Client's ID number", "Identificación del cliente")),
                        ("phone", t("Client's phone", "Teléfono del cliente")),
                        ("address", t("Client's address", "Dirección del cliente")),
                    ],
                );
            }
            "collector_view" => {
                group = t("What they see", "Lo que ve");
                add(&mut parts, &collector_view_parts());
            }
            _ => {}
        }
        for (k, _) in &b {
            if !parts.iter().any(|(key, _)| key == k) {
                parts.push((k.clone(), words(k)));
            }
        }
        let (shown, hidden) = (t("Shown", "Se muestra"), t("Hidden", "Oculto"));
        let word = |on: bool| if on { shown } else { hidden };
        let mut out = Vec::new();
        for (key, name) in parts {
            // A switch never saved before was on.
            let (was, now) = (switch(&a, &key).unwrap_or(true), switch(&b, &key).unwrap_or(true));
            if was != now {
                let label = if group.is_empty() { name } else { format!("{group} · {name}") };
                out.push(Line::edit(label, word(was), word(now)));
            }
        }
        Some(out)
    }

    /// Whether `ch` is left out of a create or delete: the subject already
    /// says it, or there is nothing to say.
    fn skipped(&self, ch: &FieldChange) -> bool {
        let c = self.c;
        (ch.field == "kind" && (c.entity == "entry" || c.entity == "capital"))
            || (ch.field == "client" && c.entity == "loan" && self.names.loan(&c.entity_id).is_some())
            // A part of a payment that was zero.
            || (c.entity == "payment" && (if ch.new.is_empty() { &ch.old } else { &ch.new }).as_str() == "0")
            // "10% a month" on one line.
            || (ch.field == "interest_period" && self.field_of("rate").is_some())
    }

    /// The line for one field, when it has one of its own kind.
    fn special(&self, ch: &FieldChange) -> Option<Vec<Line>> {
        let c = self.c;
        if ch.field == "receiptText" {
            return Some(wording(&ch.old, &ch.new));
        }
        if c.action != "update" && ch.field == "rate" && self.field_of("interest_period").is_some() {
            let v = if c.action == "delete" { &ch.old } else { &ch.new };
            let per = Frequency::from_key(&self.value_of("interest_period")).map_or("", Frequency::per);
            return Some(vec![Line::value(self.label("rate"), format!("{} {per}", self.value("rate", v)).trim())]);
        }
        match ch.field.as_str() {
            "archived" => {
                let now = if ch.new == "true" {
                    t("Archived", "Archivado")
                } else {
                    t("Back in the active list", "De vuelta en la lista activa")
                };
                Some(vec![Line::value(t("Status", "Estado"), now)])
            }
            // The Owner let Acervus support in, or ended it early (convex/platform.ts).
            "support_access" if !ch.new.is_empty() => {
                Some(vec![Line::value(t("Access given until", "Acceso dado hasta"), self.fmt.moment(&ch.new))])
            }
            "support_access" => {
                let at = self.fmt.moment(&ch.old);
                Some(vec![Line::value(t("Access ended", "Acceso terminado"), tr!("Before its time ({at})", "Antes de su hora ({at})"))])
            }
            // Acervus support opened the books; who did is the row's author.
            "support_opened" => Some(vec![Line::value(t("Opened your books", "Abrió tus libros"), self.fmt.moment(&ch.new))]),
            "photo" | "logo" => {
                let what = if ch.field == "photo" { t("Photo", "Foto") } else { t("Logo", "Logo") };
                let done = if ch.new.is_empty() {
                    t("Removed", "Se quitó")
                } else if ch.old.is_empty() {
                    t("Added", "Se agregó")
                } else {
                    t("Replaced", "Se reemplazó")
                };
                Some(vec![Line::value(what, done)])
            }
            _ => self.switches(&ch.field, &ch.old, &ch.new),
        }
    }

    fn lines(&self) -> Vec<Line> {
        let c = self.c;
        let mut lines = Vec::new();
        for ch in c.changes.iter().filter(|ch| !HIDDEN.contains(&ch.field.as_str())) {
            if c.action != "update" && self.skipped(ch) {
                continue;
            }
            if let Some(special) = self.special(ch) {
                lines.extend(special);
                continue;
            }
            let name = self.label(&ch.field);
            if c.action == "update" {
                lines.push(Line::edit(name, self.value(&ch.field, &ch.old), self.value(&ch.field, &ch.new)));
            } else {
                let v = if c.action == "delete" { &ch.old } else { &ch.new };
                if !v.is_empty() {
                    lines.push(Line::value(name, self.value(&ch.field, v)));
                }
            }
        }
        lines
    }

    fn subject(&self) -> String {
        let c = self.c;
        let mut subject = match c.entity.as_str() {
            "client" => {
                let who = self.names.client(&c.entity_id).unwrap_or_else(|| self.value_of("fullName"));
                let client = t("Client", "Cliente");
                if who.is_empty() { client.to_string() } else { format!("{client} · {who}") }
            }
            "loan" => loan_title(c.loan_id.as_deref().or(Some(&c.entity_id)), self.names),
            "payment" => format!("{} · {}", t("Payment", "Pago"), loan_title(c.loan_id.as_deref(), self.names)),
            "late_fee" => format!(
                "{} · {} {} · {}",
                t("Late fee", "Mora"),
                t("Installment", "Cuota"),
                c.entity_id,
                loan_title(c.loan_id.as_deref(), self.names)
            ),
            "capital" | "entry" => {
                let kind = self.value_of("kind");
                if kind.is_empty() { t("Money", "Dinero") } else { entry_kind_label(&kind).unwrap_or(t("Money", "Dinero")) }.to_string()
            }
            "member" => {
                let who = [self.names.member(&c.entity_id).unwrap_or_default(), self.value_of("email"), self.value_of("invited")]
                    .into_iter()
                    .find(|w| !w.is_empty());
                match who {
                    Some(w) => format!("{} · {w}", t("Team", "Equipo")),
                    None => t("Team", "Equipo").to_string(),
                }
            }
            _ if self.field_of("support_access").is_some() || self.field_of("support_opened").is_some() => {
                t("Acervus support", "Soporte de Acervus").to_string()
            }
            _ => t("Settings", "Ajustes").to_string(),
        };
        if gone(c, self.names) {
            subject.push_str(&format!(" · {}", t("removed", "eliminado")));
        }
        subject
    }
}

/// One change in plain words.
pub fn describe_change(c: &CloudChange, fmt: &Fmt, names: &dyn Names) -> HistoryText {
    let reader = Reader { c, fmt, names };
    HistoryText { subject: reader.subject(), lines: reader.lines(), reason: reason_text(&c.reason) }
}

/// A client or loan the change is about that is no longer in the books, for
/// instance after a restore. Its history stays and reads as removed. A
/// deletion is already told by its own label.
fn gone(c: &CloudChange, names: &dyn Names) -> bool {
    if c.action == "delete" || c.entity_id.starts_with("desktop:") {
        return false;
    }
    match c.entity.as_str() {
        "client" => names.client(&c.entity_id).is_none(),
        "loan" => names.loan(&c.entity_id).is_none(),
        _ => false,
    }
}

fn loan_title(id: Option<&str>, names: &dyn Names) -> String {
    let loan = t("Loan", "Préstamo");
    let Some((label, client_id)) = id.and_then(|id| names.loan(id)) else { return loan.to_string() };
    match names.client(&client_id) {
        Some(who) if !who.is_empty() => format!("{loan} {label} · {who}"),
        _ => format!("{loan} {label}"),
    }
}

/// A late fee the app worked out again by itself (not one a person waived).
fn automatic_fee(c: &CloudChange) -> bool {
    c.entity == "late_fee" && c.changes.iter().all(|x| x.field == "amount" || x.field == "fee_base")
}

/// A row of the history: one change, or a run of the app's own late fee
/// updates on one loan.
#[derive(Clone, Debug, PartialEq)]
pub enum Folded<'a> {
    One(&'a CloudChange),
    Fees(Vec<&'a CloudChange>),
}

impl<'a> Folded<'a> {
    fn first(&self) -> &'a CloudChange {
        match self {
            Folded::One(c) => c,
            Folded::Fees(list) => list[0],
        }
    }
}

/// The history with the app's own late fee updates folded: a run of them on
/// one loan by one change becomes one group, instead of a row per installment.
pub fn fold_late_fees(list: &[CloudChange]) -> Vec<Folded<'_>> {
    let mut out: Vec<Folded<'_>> = Vec::new();
    for c in list {
        if automatic_fee(c)
            && let Some(last) = out.last_mut()
            && automatic_fee(last.first())
            && last.first().loan_id == c.loan_id
            && last.first().user_id == c.user_id
        {
            match last {
                Folded::Fees(group) => group.push(c),
                Folded::One(first) => {
                    let first = *first;
                    *last = Folded::Fees(vec![first, c]);
                }
            }
            continue;
        }
        out.push(Folded::One(c));
    }
    out
}

/// "1–3, 5": installment numbers, runs shortened.
fn runs(mut n: Vec<i64>) -> String {
    n.sort_unstable();
    n.dedup();
    let mut parts = Vec::new();
    let mut i = 0;
    while i < n.len() {
        let mut j = i;
        while j + 1 < n.len() && n[j + 1] == n[j] + 1 {
            j += 1;
        }
        parts.push(if j > i { format!("{}–{}", n[i], n[j]) } else { n[i].to_string() });
        i = j + 1;
    }
    parts.join(", ")
}

/// A folded run of late fee updates: what was charged, worked out again or
/// dropped, by installment, with the totals.
pub fn describe_fee_group(list: &[&CloudChange], fmt: &Fmt, names: &dyn Names) -> HistoryText {
    let amount = |c: &CloudChange, new: bool| -> i64 {
        c.changes.iter().find(|x| x.field == "amount").and_then(|x| if new { &x.new } else { &x.old }.parse().ok()).unwrap_or(0)
    };
    let seq_of = |c: &CloudChange| c.entity_id.parse::<i64>().unwrap_or(0);
    let which = |n: &[i64]| match n {
        [one] => format!("{} {one}", t("Installment", "Cuota")),
        _ => format!("{} {}", t("Installments", "Cuotas"), runs(n.to_vec())),
    };
    // Per installment (newest first in `list`): from what it was before the
    // oldest change to what the newest one left.
    let (mut added, mut changed, mut dropped) = (Vec::new(), Vec::new(), Vec::new());
    let (mut added_new, mut changed_old, mut changed_new, mut dropped_old) = (0, 0, 0, 0);
    let mut seqs: Vec<i64> = list.iter().map(|c| seq_of(c)).collect();
    seqs.sort_unstable();
    seqs.dedup();
    for seq in seqs {
        let of: Vec<&&CloudChange> = list.iter().filter(|c| seq_of(c) == seq).collect();
        let (newest, oldest) = (of[0], of[of.len() - 1]);
        if newest.action == "delete" {
            if oldest.action == "create" {
                continue; // charged and dropped again: nothing left to say
            }
            dropped.push(seq);
            dropped_old += amount(oldest, false);
        } else if oldest.action == "create" {
            added.push(seq);
            added_new += amount(newest, true);
        } else {
            changed.push(seq);
            changed_old += amount(oldest, false);
            changed_new += amount(newest, true);
        }
    }
    let mut lines = Vec::new();
    if !added.is_empty() {
        lines.push(Line::value(format!("{} · {}", t("Charged", "Cobrada"), which(&added)), fmt.money(added_new)));
    }
    if !changed.is_empty() {
        lines.push(Line::edit(
            format!("{} · {}", t("Recalculated", "Recalculada"), which(&changed)),
            fmt.money(changed_old),
            fmt.money(changed_new),
        ));
    }
    if !dropped.is_empty() {
        lines.push(Line::edit(
            format!("{} · {}", t("No longer overdue", "Ya no está vencida"), which(&dropped)),
            fmt.money(dropped_old),
            fmt.money(0),
        ));
    }
    HistoryText {
        subject: format!("{} · {}", t("Late fees", "Moras"), loan_title(list.first().and_then(|c| c.loan_id.as_deref()), names)),
        lines,
        reason: t(
            "Worked out again after a change to the loan or its payments",
            "Recalculadas después de un cambio en el préstamo o sus pagos",
        )
        .into(),
    }
}

/// Receipt wording: which text changed. Stored as "=<text>" under the keys of
/// the receipt wording; a missing key is the built-in text.
fn wording(old: &str, new: &str) -> Vec<Line> {
    let map = |v: &str| -> Vec<(String, String)> {
        object(v).unwrap_or_default().into_iter().filter_map(|(k, x)| x.as_str().map(|s| (k, s.to_string()))).collect()
    };
    let (a, b) = (map(old), map(new));
    let get = |list: &[(String, String)], k: &str| list.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
    let built_in = t("Built-in text", "Texto predeterminado");
    let text = |k: &str| match k {
        "receipt_rules_heading" => t("Heading of “How payments work”", "Título de “Cómo funcionan los pagos”"),
        "receipt_payment_footer" => t("Closing line of payment receipts", "Línea final del recibo de pago"),
        "receipt_client_sign" => t("Under the client's signature", "Bajo la firma del cliente"),
        "receipt_lender_sign" => t("Under the lender's signature", "Bajo la firma del prestamista"),
        "receipt_loan_footer" => t("Closing line of loan receipts", "Línea final del recibo de préstamo"),
        _ => t("Receipt wording", "Texto de los recibos"),
    };
    let rule = |k: &str| match k {
        "receipt_rules_declining" => Some(t("Declining", "Decreciente")),
        "receipt_rules_flat" => Some(t("Flat", "Fijo")),
        "receipt_rules_interest_only" => Some(t("Interest only", "Solo interés")),
        _ => None,
    };
    let shown = |v: Option<String>| match v {
        Some(v) if !v.is_empty() => {
            let v = v.strip_prefix('=').unwrap_or(&v);
            if v.is_empty() { "—".to_string() } else { v.to_string() }
        }
        _ => built_in.to_string(),
    };
    let mut keys: Vec<&String> = Vec::new();
    for (k, _) in a.iter().chain(b.iter()) {
        if !keys.contains(&k) {
            keys.push(k);
        }
    }
    let mut out = Vec::new();
    for k in keys {
        let (was, now) = (get(&a, k), get(&b, k));
        if was == now {
            continue;
        }
        match rule(k) {
            Some(name) => {
                let label = format!("{} · {name}", t("“How payments work” lines", "Líneas de “Cómo funcionan los pagos”"));
                let done = if now.is_none() {
                    t("Back to the built-in lines", "De vuelta al texto predeterminado")
                } else {
                    t("Edited", "Editadas")
                };
                out.push(Line::value(label, done));
            }
            None => out.push(Line::edit(text(k), cut(&shown(was)), cut(&shown(now)))),
        }
    }
    out
}

/// The part before and after the last `sep` that leaves both non-empty; the
/// first part has no line break (the web's `(.+); … (.+)`).
fn split_last<'a>(text: &'a str, sep: &str) -> Option<(&'a str, &'a str)> {
    text.rmatch_indices(sep)
        .map(|(i, _)| (&text[..i], &text[i + sep.len()..]))
        .find(|(a, b)| !a.is_empty() && !b.is_empty() && !a.contains('\n'))
}

/// The app's own notes in the reader's language; a typed reason as it is.
fn reason_text(r: &str) -> String {
    let fixed = match r {
        "Recalculated after a change" => Some(t("Recalculated after a change", "Recalculada después de un cambio")),
        "No longer overdue after a change" => Some(t("No longer overdue after a change", "Ya no está vencida después de un cambio")),
        "Recorded offline" => Some(t("Recorded offline", "Registrado sin conexión")),
        "Recorded offline; confirmed after the loan changed" => Some(t(
            "Recorded offline; confirmed after the loan changed",
            "Registrado sin conexión; confirmado después de que el préstamo cambió",
        )),
        "Invitation" => Some(t("Invitation", "Invitación")),
        "Invitation revoked" => Some(t("Invitation revoked", "Invitación cancelada")),
        "Accepted an invitation" => Some(t("Accepted an invitation", "Aceptó una invitación")),
        "Created the business" => Some(t("Created the business", "Creó el negocio")),
        "Reinstated" => Some(t("Back to active", "De vuelta a activo")),
        "Imported from the desktop app" => Some(t("Imported from the desktop app", "Importado de la app de escritorio")),
        "Loan references added" => Some(t("Loan references added", "Referencias de préstamos agregadas")),
        _ => None,
    };
    if let Some(text) = fixed {
        return text.into();
    }
    let Some(rest) = r.strip_prefix("Collected by ") else { return r.into() };
    if let Some((who, by)) = split_last(rest, "; confirmed by ").filter(|(_, by)| !by.contains('\n')) {
        return tr!("Collected by {who}; confirmed by {by}", "Cobrado por {who}; confirmado por {by}");
    }
    if let Some((who, why)) = split_last(rest, "; rejected: ") {
        return tr!("Collected by {who}; rejected: {why}", "Cobrado por {who}; rechazado: {why}");
    }
    r.into()
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;
    use std::sync::Mutex;

    use super::*;

    /// The language is process-wide: tests that change it take turns.
    static LANGUAGE: Mutex<()> = Mutex::new(());

    struct Books;

    impl Names for Books {
        fn client(&self, id: &str) -> Option<String> {
            (id == "c1").then(|| "María Rodríguez".to_string())
        }
        fn member(&self, id: &str) -> Option<String> {
            (id == "m1").then(|| "Ana Pérez".to_string())
        }
        fn loan(&self, id: &str) -> Option<(String, String)> {
            (id == "l1").then(|| ("PA-0128-02".to_string(), "c1".to_string()))
        }
    }

    fn fmt() -> Fmt {
        Fmt { money: MoneyFormat { symbol: "RD$".into(), style: NumberStyle::CommaDot }, date_style: DateStyle::Medium }
    }

    fn field(field: &str, old: &str, new: &str) -> FieldChange {
        FieldChange { field: field.into(), old: old.into(), new: new.into() }
    }

    fn change(entity: &str, entity_id: &str, action: &str, changes: Vec<FieldChange>) -> CloudChange {
        CloudChange {
            id: String::new(),
            entity: entity.into(),
            entity_id: entity_id.into(),
            loan_id: None,
            action: action.into(),
            changes,
            reason: String::new(),
            user_id: "u1".into(),
            user_name: String::new(),
            created_at: 0,
        }
    }

    fn settings_change(changes: Vec<FieldChange>) -> CloudChange {
        change("settings", "s", "update", changes)
    }

    fn describe(c: &CloudChange) -> HistoryText {
        describe_change(c, &fmt(), &Books)
    }

    fn english() -> std::sync::MutexGuard<'static, ()> {
        let guard = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        i18n::set(Lang::En);
        guard
    }

    fn line(label: &str, from: &str, to: &str) -> Line {
        Line::edit(label, from, to)
    }

    #[test]
    fn writes_rates_with_the_businesss_decimal_comma() {
        let _en = english();
        let comma = Fmt { money: MoneyFormat { symbol: "RD$".into(), style: NumberStyle::DotComma }, date_style: DateStyle::Medium };
        let d = describe_change(&settings_change(vec![field("defaultRate", "100000", "125000")]), &comma, &Books);
        assert_eq!(d.lines, [line("Default interest rate", "10%", "12,5%")]);
        assert_eq!(describe(&settings_change(vec![field("defaultRate", "100000", "125000")])).lines[0].to.as_deref(), Some("12.5%"));
    }

    #[test]
    fn reads_a_client_or_loan_the_restore_removed_as_removed_without_failing() {
        let _en = english();
        let client = describe(&change("client", "gone", "update", vec![field("fullName", "A", "Ana")]));
        assert_eq!(client.subject, "Client · Ana · removed");
        let loan = describe(&change("loan", "gone", "update", vec![]));
        assert_eq!(loan.subject, "Loan · removed");
        let kept = describe(&change("client", "c1", "update", vec![]));
        assert_eq!(kept.subject, "Client · María Rodríguez");
        let deleted = describe(&change("client", "gone", "delete", vec![]));
        assert_eq!(deleted.subject, "Client");
    }

    #[test]
    fn lists_the_id_photos_a_restore_kept() {
        let _en = english();
        let d = describe(&settings_change(vec![
            field("backup_restored", "", "2026-11-01"),
            field("photos_kept", "", "1"),
            field("photos_kept_clients", "", "#9"),
        ]));
        let labels: Vec<&str> = d.lines.iter().map(|l| l.label.as_str()).collect();
        assert_eq!(labels, ["Backup restored, made on", "ID photos kept", "Clients whose photo was kept"]);
    }

    #[test]
    fn says_when_the_owner_let_acervus_support_in_and_when_they_ended_it() {
        let _en = english();
        let until = 1_794_512_400_000_i64; // an instant; the zone is this PC's
        let at = fmt().moment(&until.to_string());
        assert!(at.contains("2026"), "{at}");
        let given = describe(&settings_change(vec![field("support_access", "", &until.to_string())]));
        assert_eq!(given.subject, "Acervus support");
        assert_eq!(given.lines, [Line::value("Access given until", at.clone())]);
        let ended = describe(&settings_change(vec![field("support_access", &until.to_string(), "")]));
        assert_eq!(ended.lines, [Line::value("Access ended", format!("Before its time ({at})"))]);
    }

    #[test]
    fn says_each_time_acervus_support_opened_the_books() {
        let _en = english();
        let when = 1_794_512_700_000_i64;
        let at = fmt().moment(&when.to_string());
        let opened = describe(&settings_change(vec![field("support_opened", "", &when.to_string())]));
        assert_eq!(opened.subject, "Acervus support");
        assert_eq!(opened.lines, [Line::value("Opened your books", at)]);
    }

    #[test]
    fn writes_a_moment_the_way_the_web_does() {
        let _en = english();
        let ms = Local.with_ymd_and_hms(2026, 11, 12, 15, 40, 0).unwrap().timestamp_millis();
        assert_eq!(fmt().moment(&ms.to_string()), "Nov 12, 2026, 3:40 PM");
        assert_eq!(fmt().moment("soon"), "soon");
    }

    #[test]
    fn names_only_the_receipt_parts_that_moved() {
        let _en = english();
        let all = r#"{"loanNumber":true,"amountLent":true,"rate":true,"cycle":true,"installments":true,"split":true,"lateFees":true,"balance":true,"history":true}"#;
        let next = all.replace(r#""balance":true"#, r#""balance":false"#);
        let d = describe(&settings_change(vec![field("receiptShow", all, &next)]));
        assert_eq!(d.subject, "Settings");
        assert_eq!(d.lines, [line("Receipts · Remaining balance", "Shown", "Hidden")]);
    }

    #[test]
    fn a_switch_never_saved_before_was_on_and_unknown_ones_get_words() {
        let _en = english();
        let d = describe(&settings_change(vec![
            field("collector_view", "", r#"{"rate":false,"newThing":false}"#),
            field("receiptCompany", r#"{"phone":false}"#, r#"{"phone":true}"#),
        ]));
        assert_eq!(
            d.lines,
            [
                line("What they see · Interest rate", "Shown", "Hidden"),
                line("What they see · New thing", "Shown", "Hidden"),
                line("Receipts · Business phone", "Hidden", "Shown"),
            ]
        );
    }

    #[test]
    fn writes_rates_money_choices_and_the_loans_name_the_way_the_app_does() {
        let _en = english();
        let mut c = change(
            "loan",
            "l1",
            "update",
            vec![field("rate", "100000", "125000"), field("frequency", "weekly", "biweekly"), field("schedule", "8|1186664", "8|1500000")],
        );
        c.loan_id = Some("l1".into());
        c.reason = "Client asked".into();
        let d = describe(&c);
        assert_eq!(d.subject, "Loan PA-0128-02 · María Rodríguez");
        assert_eq!(
            d.lines,
            [
                line("Interest rate", "10%", "12.5%"),
                line("Payment cycle", "Weekly", "Every 15 days"),
                line("Payment plan", "8 installments · total RD$11,866.64", "8 installments · total RD$15,000.00"),
            ]
        );
        assert_eq!(d.reason, "Client asked");
    }

    #[test]
    fn names_references_their_letters_and_the_one_time_fill_in_the_readers_language() {
        let guard = english();
        let loan = describe(&change("loan", "l1", "create", vec![field("reference", "", "PA-0128-02")]));
        assert!(loan.lines.contains(&Line::value("Reference", "PA-0128-02")));
        let letters = settings_change(vec![field("reference_prefix", "PA", "AUR")]);
        assert_eq!(describe(&letters).lines, [line("Reference letters", "PA", "AUR")]);
        let mut fill = settings_change(vec![field("reference_prefix", "", "PA"), field("references", "", "8 clients, 10 loans")]);
        fill.reason = "Loan references added".into();
        let english_read = describe(&fill);
        assert_eq!(english_read.reason, "Loan references added");
        assert!(english_read.lines.contains(&line("References", "—", "8 clients, 10 loans")));
        i18n::set(Lang::Es);
        let (letters_es, fill_es) = (describe(&letters), describe(&fill));
        i18n::set(Lang::En);
        drop(guard);
        assert_eq!(letters_es.lines, [line("Letras de las referencias", "PA", "AUR")]);
        assert!(fill_es.lines.contains(&line("Referencias", "—", "8 clientes, 10 préstamos")));
        assert_eq!(fill_es.reason, "Referencias de préstamos agregadas");
    }

    #[test]
    fn keeps_a_new_loan_short_and_a_member_named() {
        let _en = english();
        let loan = describe(&change(
            "loan",
            "l1",
            "create",
            vec![
                field("client", "", "c1"),
                field("principal", "", "2500000"),
                field("rate", "", "100000"),
                field("interest_period", "", "monthly"),
            ],
        ));
        assert_eq!(loan.lines, [Line::value("Amount lent", "RD$25,000.00"), Line::value("Interest rate", "10% a month")]);
        let member = describe(&change("member", "m1", "update", vec![field("role", "collector", "viewer")]));
        assert_eq!(member.subject, "Team · Ana Pérez");
        assert_eq!(member.lines, [line("Role", "Collector", "Viewer")]);
    }

    #[test]
    fn says_which_receipt_text_changed() {
        let _en = english();
        let d = describe(&settings_change(vec![field("receiptText", "{}", r#"{"receipt_rules_heading":"=How your payments work"}"#)]));
        assert_eq!(d.lines, [line("Heading of “How payments work”", "Built-in text", "How your payments work")]);
    }

    #[test]
    fn folds_the_apps_own_late_fee_updates_on_a_loan_into_one() {
        let _en = english();
        let fee = |seq: i64, action: &str, old: &str, new: &str| {
            let mut c = change("late_fee", &seq.to_string(), action, vec![field("amount", old, new)]);
            c.loan_id = Some("l1".into());
            c
        };
        let mut waived = change("late_fee", "9", "update", vec![field("waived", "false", "true")]);
        waived.loan_id = Some("l1".into());
        let list = vec![
            fee(4, "delete", "7417", ""),
            fee(5, "delete", "7417", ""),
            fee(1, "update", "7417", "9375"),
            waived,
            fee(2, "update", "7417", "9375"),
        ];
        let folded = fold_late_fees(&list);
        let sizes: Vec<usize> = folded.iter().map(|x| if let Folded::Fees(g) = x { g.len() } else { 1 }).collect();
        assert_eq!(sizes, [3, 1, 1]);
        let Folded::Fees(group) = &folded[0] else { panic!("the first is a group") };
        let d = describe_fee_group(group, &fmt(), &Books);
        assert_eq!(d.subject, "Late fees · Loan PA-0128-02 · María Rodríguez");
        assert_eq!(
            d.lines,
            [
                line("Recalculated · Installment 1", "RD$74.17", "RD$93.75"),
                line("No longer overdue · Installments 4–5", "RD$148.34", "RD$0.00")
            ]
        );
        // The same installment worked out twice: first value to last, not added up.
        let (a, b, c) = (fee(3, "update", "200", "550"), fee(3, "update", "725", "200"), fee(2, "delete", "375", ""));
        let twice = describe_fee_group(&[&a, &b, &c], &fmt(), &Books);
        assert_eq!(
            twice.lines,
            [line("Recalculated · Installment 3", "RD$7.25", "RD$5.50"), line("No longer overdue · Installment 2", "RD$3.75", "RD$0.00")]
        );
    }

    #[test]
    fn a_fee_charged_then_dropped_says_nothing_and_a_new_one_is_charged() {
        let _en = english();
        let fee =
            |seq: i64, action: &str, old: &str, new: &str| change("late_fee", &seq.to_string(), action, vec![field("amount", old, new)]);
        let (dropped, charged, other) = (fee(1, "delete", "500", ""), fee(1, "create", "", "500"), fee(2, "create", "", "300"));
        let d = describe_fee_group(&[&dropped, &charged, &other], &fmt(), &Books);
        assert_eq!(d.lines, [Line::value("Charged · Installment 2", "RD$3.00")]);
    }

    #[test]
    fn writes_the_values_the_web_writes() {
        let _en = english();
        let d = describe(&settings_change(vec![
            field("defaultRate", "100000", "150000"),
            field("currencyCode", "DOP", "USD"),
            field("numberStyle", "comma_dot", "dot_comma"),
            field("dateStyle", "medium", "dmy"),
            field("receiptFormat", "full", "next"),
            field("language", "en", "es"),
            field("lateFeeMode", "installment", "monthly"),
            field("defaultReinvest", "0", "50"),
            field("receiptAfterLoan", "false", "true"),
            field("businessId", "", "b1"),
        ]));
        assert_eq!(
            d.lines,
            [
                line("Default interest rate", "10%", "15%"),
                line("Currency", "Dominican peso (RD$)", "US dollar (US$)"),
                line("Number format", "1,234.56", "1.234,56"),
                line("Date format", "Dec 31, 2026", "31/12/2026"),
                line("Payment receipt", "Full schedule", "Next payment"),
                line("Business language", "English", "Español"),
                line("How late fees are charged", "Once on the late installment", "Each month it stays late"),
                line("Interest reinvested on new loans", "0%", "50%"),
                line("Show the receipt after creating a loan", "No", "Yes"),
            ]
        );
    }

    #[test]
    fn writes_allocations_choices_and_statuses() {
        let _en = english();
        let loan = change(
            "payment",
            "p1",
            "update",
            vec![
                field("allocation", "auto", "spread 1:1000,2:2500"),
                field("allocation", "installment 3", "custom 100/200/300"),
                field("paid_with", "cash", "transfer"),
                field("status", "active", "defaulted"),
                field("account", "capital", "interest"),
                field("kind", "expense", "contribution"),
                field("method", "flat", "interest_only"),
                field("paid_on", "2026-10-05", "2026-10-06"),
            ],
        );
        let d = describe(&loan);
        assert_eq!(d.subject, "Payment · Loan");
        assert_eq!(
            d.lines,
            [
                line("Applied to", "Oldest installment first", "Installment 1: RD$10.00 · Installment 2: RD$25.00"),
                line("Applied to", "Installment 3", "Capital RD$1.00 · Interest RD$2.00 · Late fee RD$3.00"),
                line("Paid with", "Cash", "Transfer"),
                line("Status", "Active", "Defaulted"),
                line("Account", "Available capital", "Available interest"),
                line("Type", "Expense", "Capital added"),
                line("Loan type", "Installments · flat interest", "Interest only · no fixed term"),
                line("Paid on", "Oct 5, 2026", "Oct 6, 2026"),
            ]
        );
    }

    #[test]
    fn money_records_name_their_kind_and_skip_zero_payment_parts() {
        let _en = english();
        let entry = describe(&change(
            "entry",
            "e1",
            "create",
            vec![field("kind", "", "expense"), field("amount", "", "5000"), field("notes", "", "Paper")],
        ));
        assert_eq!(entry.subject, "Expense");
        assert_eq!(entry.lines, [Line::value("Amount", "RD$50.00"), Line::value("Description", "Paper")]);
        let capital = describe(&change("capital", "k1", "create", vec![field("kind", "", "withdrawal")]));
        assert_eq!(capital.subject, "Capital withdrawn");
        assert_eq!(describe(&change("entry", "e2", "create", vec![])).subject, "Money");
        let payment = describe(&change("payment", "p1", "create", vec![field("principal", "", "0"), field("interest", "", "400")]));
        assert_eq!(payment.lines, [Line::value("Interest", "RD$4.00")]);
    }

    #[test]
    fn archives_photos_and_hidden_fields() {
        let _en = english();
        let d = describe(&change(
            "client",
            "c1",
            "update",
            vec![
                field("archived", "false", "true"),
                field("photo", "", "x"),
                field("photo", "x", ""),
                field("logo", "a", "b"),
                field("businessId", "a", "b"),
            ],
        ));
        assert_eq!(
            d.lines,
            [
                Line::value("Status", "Archived"),
                Line::value("Photo", "Added"),
                Line::value("Photo", "Removed"),
                Line::value("Logo", "Replaced"),
            ]
        );
    }

    #[test]
    fn the_apps_own_notes_read_in_the_readers_language() {
        let guard = english();
        assert_eq!(reason_text("Reinstated"), "Back to active");
        assert_eq!(reason_text("Collected by Ana; confirmed by Luis"), "Collected by Ana; confirmed by Luis");
        assert_eq!(reason_text("Collected by Ana; rejected: wrong; amount"), "Collected by Ana; rejected: wrong; amount");
        assert_eq!(reason_text("Because"), "Because");
        i18n::set(Lang::Es);
        let (confirmed, rejected) = (reason_text("Collected by Ana; confirmed by Luis"), reason_text("Collected by Ana; rejected: mal"));
        i18n::set(Lang::En);
        drop(guard);
        assert_eq!(confirmed, "Cobrado por Ana; confirmado por Luis");
        assert_eq!(rejected, "Cobrado por Ana; rechazado: mal");
    }

    #[test]
    fn reads_a_convex_document() {
        let doc = serde_json::json!({
            "_id": "x1", "entity": "late_fee", "entityId": "3", "loanId": "l1", "action": "update",
            "changes": [{"field": "amount", "old": "1", "new": "2"}], "reason": "r",
            "userId": "u1", "userName": "Ana", "createdAt": 1794512400000.0
        });
        let c = CloudChange::from_json(&doc).expect("a change");
        assert_eq!((c.id.as_str(), c.entity.as_str(), c.loan_id.as_deref(), c.user_name.as_str()), ("x1", "late_fee", Some("l1"), "Ana"));
        assert_eq!(c.changes, [field("amount", "1", "2")]);
        assert_eq!(c.created_at, 1_794_512_400_000);
        assert!(CloudChange::from_json(&serde_json::json!({"entity": "loan"})).is_none());
    }

    #[test]
    fn runs_shorten_consecutive_installments() {
        assert_eq!(runs(vec![5, 1, 2, 3, 3]), "1–3, 5");
    }
}
