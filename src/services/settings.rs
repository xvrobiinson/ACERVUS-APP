use std::collections::HashMap;

pub use super::overview_layout::OverviewLayout;
pub use super::receipt_text::ReceiptText;
use crate::domain::loans::Frequency;
use crate::domain::money::{MoneyFormat, NumberStyle, Rate};
use crate::i18n::{Lang, t};
use crate::utils::dates::DateStyle;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Currency {
    pub code: &'static str,
    pub symbol: &'static str,
    pub name_en: &'static str,
    pub name_es: &'static str,
}

impl Currency {
    pub fn name(&self) -> &'static str {
        t(self.name_en, self.name_es)
    }
}

/// Two-decimal currencies offered as the base currency. Changing it changes
/// display only; amounts are never converted.
pub const CURRENCIES: &[Currency] = &[
    Currency { code: "DOP", symbol: "RD$", name_en: "Dominican peso", name_es: "Peso dominicano" },
    Currency { code: "USD", symbol: "US$", name_en: "US dollar", name_es: "Dólar estadounidense" },
    Currency { code: "EUR", symbol: "€", name_en: "Euro", name_es: "Euro" },
    Currency { code: "MXN", symbol: "MX$", name_en: "Mexican peso", name_es: "Peso mexicano" },
    Currency { code: "COP", symbol: "COL$", name_en: "Colombian peso", name_es: "Peso colombiano" },
    Currency { code: "GBP", symbol: "£", name_en: "Pound sterling", name_es: "Libra esterlina" },
    Currency { code: "CAD", symbol: "CA$", name_en: "Canadian dollar", name_es: "Dólar canadiense" },
    // Curaçao and Sint Maarten; replaced the Netherlands Antillean guilder (ANG).
    Currency { code: "XCG", symbol: "Cg", name_en: "Caribbean guilder", name_es: "Florín del Caribe" },
];

pub fn currency(code: &str) -> Currency {
    CURRENCIES.iter().copied().find(|c| c.code == code).unwrap_or(CURRENCIES[0])
}

/// Receipt name used before this setting existed (the old app name); read as
/// "not set".
const OLD_DEFAULT_NAME: &str = "VZ Finance";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ThemePref {
    #[default]
    Light,
    Dark,
    /// Follows Windows' own light or dark (the web's Auto; native
    /// Settings, 2026-11-27).
    System,
}

impl ThemePref {
    pub fn key(self) -> &'static str {
        match self {
            ThemePref::Light => "light",
            ThemePref::Dark => "dark",
            ThemePref::System => "system",
        }
    }

    /// Light or Dark: Auto becomes what Windows shows.
    pub fn resolved(self, system_dark: bool) -> ThemePref {
        match self {
            ThemePref::System if system_dark => ThemePref::Dark,
            ThemePref::System => ThemePref::Light,
            other => other,
        }
    }
}

/// The colour theme (the web's Appearance Studio, owner 2026-11-30; Visual
/// Evolution Q01): Midnight is Acervus's own and the default, Emerald and
/// Graphite are the person's to pick. It follows the person: kept with their
/// account as `palette` (`app::prefs`), this PC keeping a copy. Light, dark
/// or Auto stays this PC's own (`ThemePref`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ColorTheme {
    #[default]
    Midnight,
    Emerald,
    Graphite,
}

impl ColorTheme {
    pub const ALL: [ColorTheme; 3] = [ColorTheme::Midnight, ColorTheme::Emerald, ColorTheme::Graphite];

    /// The name stored here and sent to the account (the web's `Palette`).
    pub fn key(self) -> &'static str {
        match self {
            ColorTheme::Midnight => "midnight",
            ColorTheme::Emerald => "emerald",
            ColorTheme::Graphite => "graphite",
        }
    }

    /// A stored or sent name; anything else is none.
    pub fn from_key(v: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.key() == v)
    }

    /// Proper names, the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            ColorTheme::Midnight => "Midnight",
            ColorTheme::Emerald => "Emerald",
            ColorTheme::Graphite => "Graphite",
        }
    }
}

/// The one-time note on the Overview when Acervus turns Midnight (the web's
/// D12, `src/lib/midnight-note.ts`): not decided yet, retired for someone new
/// (who never had Emerald), or seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MidnightNote {
    #[default]
    Undecided,
    New,
    Seen,
}

impl MidnightNote {
    pub fn key(self) -> &'static str {
        match self {
            MidnightNote::Undecided => "",
            MidnightNote::New => "new",
            MidnightNote::Seen => "seen",
        }
    }

    /// On the Overview's first view this session: whether to show the note
    /// now, and what to keep. Shown once to someone who used Acervus before
    /// (their tour finished or skipped, `tour_settled`) and still has
    /// Midnight; someone new is marked so, and never sees it.
    pub fn due(self, tour_settled: bool, theme: ColorTheme) -> (bool, Option<MidnightNote>) {
        match self {
            MidnightNote::Undecided if !tour_settled => (false, Some(MidnightNote::New)),
            MidnightNote::Undecided => (theme == ColorTheme::Midnight, None),
            _ => (false, None),
        }
    }

    fn from_key(v: &str) -> Self {
        match v {
            "new" => MidnightNote::New,
            "seen" => MidnightNote::Seen,
            _ => MidnightNote::Undecided,
        }
    }
}

/// A payment receipt: the full schedule and history, or what was paid and
/// the next payment (2026-11-09, each business picks; synced as
/// `receiptFormat`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ReceiptFormat {
    #[default]
    Full,
    Next,
}

impl ReceiptFormat {
    pub const ALL: [ReceiptFormat; 2] = [ReceiptFormat::Full, ReceiptFormat::Next];
    pub fn key(self) -> &'static str {
        match self {
            ReceiptFormat::Full => "full",
            ReceiptFormat::Next => "next",
        }
    }
    pub fn from_key(k: &str) -> Self {
        Self::ALL.into_iter().find(|f| f.key() == k).unwrap_or_default()
    }
    pub fn label(self) -> &'static str {
        match self {
            ReceiptFormat::Full => t("Full schedule", "Calendario completo"),
            ReceiptFormat::Next => t("Next payment", "Próximo pago"),
        }
    }
}

/// The paper this PC prints receipts on: Letter, or a thermal roll (the
/// 2¼", 3⅛" and 4" rolls of counter and Bluetooth printers). This PC's
/// own; rolls always print the short receipt. The web app's twin is
/// `Paper` in src/receipts/receipt.ts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Paper {
    #[default]
    Letter,
    Roll80,
    Roll58,
    Roll112,
}

impl Paper {
    pub const ALL: [Paper; 4] = [Paper::Letter, Paper::Roll80, Paper::Roll58, Paper::Roll112];
    pub fn key(self) -> &'static str {
        match self {
            Paper::Letter => "letter",
            Paper::Roll58 => "58mm",
            Paper::Roll80 => "80mm",
            Paper::Roll112 => "112mm",
        }
    }
    pub fn from_key(k: &str) -> Self {
        Self::ALL.into_iter().find(|p| p.key() == k).unwrap_or_default()
    }
    pub fn label(self) -> &'static str {
        match self {
            Paper::Letter => t("Letter", "Carta"),
            Paper::Roll58 => "58 mm",
            Paper::Roll80 => "80 mm",
            Paper::Roll112 => "112 mm",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ChartRange {
    OneMonth,
    ThreeMonths,
    #[default]
    SixMonths,
    OneYear,
    All,
}

impl ChartRange {
    pub const ALL: [ChartRange; 5] =
        [ChartRange::OneMonth, ChartRange::ThreeMonths, ChartRange::SixMonths, ChartRange::OneYear, ChartRange::All];
    pub fn key(self) -> &'static str {
        match self {
            ChartRange::OneMonth => "1m",
            ChartRange::ThreeMonths => "3m",
            ChartRange::SixMonths => "6m",
            ChartRange::OneYear => "1y",
            ChartRange::All => "all",
        }
    }
    pub fn from_key(k: &str) -> Self {
        Self::ALL.into_iter().find(|r| r.key() == k).unwrap_or_default()
    }
    pub fn label(self) -> &'static str {
        match self {
            ChartRange::OneMonth => t("1M", "1M"),
            ChartRange::ThreeMonths => t("3M", "3M"),
            ChartRange::SixMonths => t("6M", "6M"),
            ChartRange::OneYear => t("1Y", "1A"),
            ChartRange::All => t("All", "Todo"),
        }
    }
    pub fn months(self) -> Option<u32> {
        match self {
            ChartRange::OneMonth => Some(1),
            ChartRange::ThreeMonths => Some(3),
            ChartRange::SixMonths => Some(6),
            ChartRange::OneYear => Some(12),
            ChartRange::All => None,
        }
    }
}

/// Which client details are printed on receipts. Each is printed only
/// when it is ticked and the client has it. Photos are never printed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReceiptClientFields {
    pub name: bool,
    pub id_number: bool,
    pub phone: bool,
    pub address: bool,
}

impl Default for ReceiptClientFields {
    fn default() -> Self {
        Self { name: true, id_number: true, phone: true, address: true }
    }
}

/// Which optional parts of a payment receipt are printed. The business
/// name, the amount paid, the date and the receipt number always are. The
/// loan receipt is the client's agreement and keeps all of its terms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReceiptShow {
    pub loan_number: bool,
    pub amount_lent: bool,
    pub rate: bool,
    pub cycle: bool,
    pub installments: bool,
    pub split: bool,
    pub late_fees: bool,
    pub balance: bool,
    pub history: bool,
}

impl Default for ReceiptShow {
    fn default() -> Self {
        Self::ALL_ON
    }
}

impl ReceiptShow {
    const ALL_ON: Self = Self {
        loan_number: true,
        amount_lent: true,
        rate: true,
        cycle: true,
        installments: true,
        split: true,
        late_fees: true,
        balance: true,
        history: true,
    };

    /// (key on this PC, key in the cloud) for each part, in the order
    /// Settings lists them.
    pub const KEYS: [(&'static str, &'static str); 9] = [
        ("receipt_show_loan_number", "loanNumber"),
        ("receipt_show_amount_lent", "amountLent"),
        ("receipt_show_rate", "rate"),
        ("receipt_show_cycle", "cycle"),
        ("receipt_show_installments", "installments"),
        ("receipt_show_split", "split"),
        ("receipt_show_late_fees", "lateFees"),
        ("receipt_show_balance", "balance"),
        ("receipt_show_history", "history"),
    ];

    /// The parts in `KEYS` order.
    pub fn values(&self) -> [bool; 9] {
        [
            self.loan_number,
            self.amount_lent,
            self.rate,
            self.cycle,
            self.installments,
            self.split,
            self.late_fees,
            self.balance,
            self.history,
        ]
    }

    /// Built from values in `KEYS` order.
    pub fn from_values(v: [bool; 9]) -> Self {
        Self {
            loan_number: v[0],
            amount_lent: v[1],
            rate: v[2],
            cycle: v[3],
            installments: v[4],
            split: v[5],
            late_fees: v[6],
            balance: v[7],
            history: v[8],
        }
    }

    /// A copy with part `i` (in `KEYS` order) set to `on`.
    pub fn with(self, i: usize, on: bool) -> Self {
        let mut v = self.values();
        if let Some(x) = v.get_mut(i) {
            *x = on;
        }
        Self::from_values(v)
    }
}

/// Which company details are printed at the top of receipts. Each is
/// printed only when it is ticked and has a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReceiptCompanyFields {
    pub name: bool,
    pub address: bool,
    pub phone: bool,
}

impl Default for ReceiptCompanyFields {
    fn default() -> Self {
        Self { name: true, address: true, phone: true }
    }
}

/// The privacy screen's choices, in minutes without use; 0 is off (V2 slice 5).
pub const PRIVACY_MINUTES: [u8; 5] = [0, 1, 2, 5, 10];
/// The privacy screen covers after 2 minutes unless this PC chose otherwise.
pub const DEFAULT_PRIVACY_MINUTES: u8 = 2;

/// A saved privacy choice, or the default for a missing or unknown one.
fn privacy_minutes(saved: Option<&str>) -> u8 {
    saved.and_then(|v| v.parse().ok()).filter(|m| PRIVACY_MINUTES.contains(m)).unwrap_or(DEFAULT_PRIVACY_MINUTES)
}

/// Company details printed on a receipt (see `Settings::receipt_company_lines`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompanyLines {
    pub name: Option<String>,
    pub address: Option<String>,
    pub phone: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub language: Lang,
    /// The company name printed on receipts. Empty: the app name. The app
    /// itself is always called Acervus Finance.
    pub receipt_name: String,
    /// Optional; printed on receipts when ticked.
    pub company_address: String,
    pub company_phone: String,
    /// Company details printed on every receipt.
    pub receipt_company: ReceiptCompanyFields,
    /// Receipt wording; built-in text unless changed.
    pub receipt_text: ReceiptText,
    pub currency_code: String,
    pub number_style: NumberStyle,
    pub date_style: DateStyle,
    pub default_rate: Rate,
    pub default_frequency: Frequency,
    /// Late fee for new installment loans, charged once on what is unpaid
    /// when an installment becomes overdue.
    pub late_fee_rate: Rate,
    /// Open a printable receipt right after recording a payment.
    pub receipt_after_payment: bool,
    /// Open the printable loan receipt right after creating a loan.
    pub receipt_after_loan: bool,
    /// Client details printed on every receipt.
    pub receipt_client: ReceiptClientFields,
    /// Optional parts of payment receipts.
    pub receipt_show: ReceiptShow,
    /// Payment receipts: the full schedule or the next payment (the business's).
    pub receipt_format: ReceiptFormat,
    /// New loans' way of charging late fees and part of their interest
    /// reinvested (the business's, 0.15).
    pub late_fee_mode: crate::domain::installments::FeeMode,
    pub default_reinvest: u8,
    /// The paper this PC prints receipts on (this PC's own).
    pub receipt_paper: Paper,
    /// The privacy screen's minutes without use before it covers the app
    /// (this PC's own; V2 slice 5): one of [`PRIVACY_MINUTES`], 0 is off.
    pub privacy_minutes: u8,
    pub theme: ThemePref,
    /// The colour theme, this PC's copy of the account's ([`ColorTheme`]).
    pub color_theme: ColorTheme,
    /// Whether the one-time Midnight note was shown here ([`MidnightNote`]).
    pub midnight_note: MidnightNote,
    pub chart_range: ChartRange,
    pub show_interest_line: bool,
    /// What the Overview shows, in what order and how wide, for this
    /// business (a cloud business's also goes with the account,
    /// `app::overview_cards`).
    pub overview_layout: OverviewLayout,
    /// Whose cards those are on a cloud business (their email; empty: this
    /// PC's own, never with an account).
    pub overview_owner: String,
    /// A change made here waits for that person's account: "Saved on this PC".
    pub overview_pending: bool,
    /// The library cards whose New mark someone has seen here, the web's
    /// names (`services::card_library`), and whose they are (their email;
    /// empty: this PC's own books).
    pub overview_seen: String,
    pub seen_owner: String,
    /// Filter by on Payments, Loans and Clients (this PC's own, kept until
    /// cleared; 2026-11-11).
    pub payments_filter: super::list_filters::PaymentsBy,
    pub loans_filter: super::list_filters::LoansBy,
    pub clients_filter: super::list_filters::ClientsBy,
    /// The Team column folded to a strip of faces (this PC's own; 2026-11-11).
    pub team_folded: bool,
    /// The Overview's welcome card in the theme's deep colour instead of
    /// light (this PC's own, as the web keeps it on the device; P1-5).
    pub welcome_colored: bool,
    /// The period Interest earned shows on the Overview (the person's,
    /// kept with their account; this is this PC's copy).
    pub interest_period: crate::domain::periods::Period,
    /// The hero's four figures as the person chose them for this business
    /// (`services::hero_layout`; a cloud business's also goes with the
    /// account, `app::overview_cards`); empty for the defaults.
    pub hero_figures: String,
    /// Whose figures those are on a cloud business (their email; empty: not
    /// with an account yet).
    pub hero_owner: String,
    /// A change to the figures made here waits for that person's account.
    pub hero_pending: bool,
    /// The WhatsApp reminders sent from this PC today
    /// (`whatsapp::Reminder::key`); older days are dropped.
    pub wa_sent: Vec<String>,
    /// The welcome tour finished or skipped, and its version ("done:1"),
    /// this PC's copy of the account's; empty when neither.
    pub tour: String,
    /// Written by the backup command, never by `save_settings`.
    pub last_backup_at: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Lang::En,
            receipt_name: String::new(),
            company_address: String::new(),
            company_phone: String::new(),
            receipt_company: ReceiptCompanyFields::default(),
            receipt_text: ReceiptText::default(),
            currency_code: "DOP".into(),
            number_style: NumberStyle::CommaDot,
            date_style: DateStyle::Medium,
            default_rate: Rate(100_000),
            default_frequency: Frequency::Monthly,
            late_fee_rate: Rate(50_000),
            receipt_after_payment: true,
            receipt_after_loan: true,
            receipt_client: ReceiptClientFields::default(),
            receipt_show: ReceiptShow::default(),
            receipt_format: ReceiptFormat::Full,
            late_fee_mode: crate::domain::installments::FeeMode::Installment,
            default_reinvest: 0,
            receipt_paper: Paper::Letter,
            privacy_minutes: DEFAULT_PRIVACY_MINUTES,
            theme: ThemePref::Light,
            color_theme: ColorTheme::Midnight,
            midnight_note: MidnightNote::Undecided,
            chart_range: ChartRange::SixMonths,
            show_interest_line: true,
            overview_layout: OverviewLayout::default(),
            overview_owner: String::new(),
            overview_pending: false,
            overview_seen: String::new(),
            seen_owner: String::new(),
            payments_filter: Default::default(),
            loans_filter: Default::default(),
            clients_filter: Default::default(),
            team_folded: false,
            welcome_colored: false,
            interest_period: crate::domain::periods::Period::Month,
            hero_figures: String::new(),
            hero_owner: String::new(),
            hero_pending: false,
            wa_sent: Vec::new(),
            tour: String::new(),
            last_backup_at: None,
        }
    }
}

impl Settings {
    /// Takes this PC's look from another business's copy (`swap_store`):
    /// light, dark or Auto, the colour theme, the Midnight note and the
    /// welcome card's look.
    pub fn carry_look(&mut self, from: &Settings) {
        self.theme = from.theme;
        self.color_theme = from.color_theme;
        self.midnight_note = from.midnight_note;
        self.welcome_colored = from.welcome_colored;
    }

    pub fn from_map(m: &HashMap<String, String>) -> Self {
        let d = Settings::default();
        let get = |k: &str| m.get(k).map(String::as_str);
        let flag = |k: &str, default: bool| get(k).map(|v| v == "1").unwrap_or(default);
        Settings {
            language: get("language").map(Lang::from_key).unwrap_or(d.language),
            // Stored under its original key so older backups keep it.
            receipt_name: get("business_name").map(str::trim).filter(|s| *s != OLD_DEFAULT_NAME).unwrap_or_default().to_string(),
            company_address: get("company_address").unwrap_or_default().trim().to_string(),
            company_phone: get("company_phone").unwrap_or_default().trim().to_string(),
            receipt_company: ReceiptCompanyFields {
                name: flag("receipt_company_name", d.receipt_company.name),
                address: flag("receipt_company_address", d.receipt_company.address),
                phone: flag("receipt_company_phone", d.receipt_company.phone),
            },
            receipt_text: ReceiptText::from_map(|k| get(k).map(str::to_string)),
            currency_code: get("currency").map(|c| currency(c).code.to_string()).unwrap_or(d.currency_code),
            number_style: get("number_style").map(NumberStyle::from_key).unwrap_or(d.number_style),
            date_style: get("date_style").map(DateStyle::from_key).unwrap_or(d.date_style),
            default_rate: get("default_rate")
                .and_then(|v| v.parse().ok())
                .map(Rate)
                .filter(|r| r.0 >= 0 && r.0 <= 1_000_000)
                .unwrap_or(d.default_rate),
            default_frequency: get("default_frequency").and_then(Frequency::from_key).unwrap_or(d.default_frequency),
            late_fee_rate: get("late_fee_rate")
                .and_then(|v| v.parse().ok())
                .map(Rate)
                .filter(|r| r.0 >= 0 && r.0 <= 1_000_000)
                .unwrap_or(d.late_fee_rate),
            receipt_after_payment: flag("receipt_after_payment", d.receipt_after_payment),
            receipt_after_loan: flag("receipt_after_loan", d.receipt_after_loan),
            receipt_client: ReceiptClientFields {
                name: flag("receipt_client_name", d.receipt_client.name),
                id_number: flag("receipt_client_id_number", d.receipt_client.id_number),
                phone: flag("receipt_client_phone", d.receipt_client.phone),
                address: flag("receipt_client_address", d.receipt_client.address),
            },
            receipt_show: ReceiptShow::from_values(ReceiptShow::KEYS.map(|(key, _)| flag(key, true))),
            receipt_format: get("receipt_format").map(ReceiptFormat::from_key).unwrap_or_default(),
            late_fee_mode: get("late_fee_mode").map(crate::domain::installments::FeeMode::from_key).unwrap_or_default(),
            default_reinvest: get("default_reinvest").and_then(|v| v.parse::<u8>().ok()).unwrap_or(0).min(100),
            receipt_paper: get("receipt_paper").map(Paper::from_key).unwrap_or_default(),
            privacy_minutes: privacy_minutes(get("privacy_minutes")),
            theme: match get("theme") {
                Some("dark") => ThemePref::Dark,
                Some("system") => ThemePref::System,
                _ => ThemePref::Light,
            },
            // Nothing saved yet (every PC before Visual Evolution) is Midnight, the default.
            color_theme: get("palette").and_then(ColorTheme::from_key).unwrap_or_default(),
            midnight_note: get("midnight_note").map(MidnightNote::from_key).unwrap_or_default(),
            chart_range: get("chart_range").map(ChartRange::from_key).unwrap_or(d.chart_range),
            show_interest_line: flag("show_interest_line", d.show_interest_line),
            // Nothing kept in the shared format yet: the older line, carried over once (P2 pick 7A).
            overview_layout: match get("overview_cards").filter(|c| !c.is_empty()) {
                Some(cards) => super::overview_web::from_text(cards, &OverviewLayout::carried(get("overview_layout2"))),
                None => OverviewLayout::carried(get("overview_layout2")),
            },
            overview_owner: get("overview_owner").unwrap_or_default().to_string(),
            overview_pending: flag("overview_pending", false),
            overview_seen: get("overview_seen").unwrap_or_default().to_string(),
            seen_owner: get("seen_owner").unwrap_or_default().to_string(),
            payments_filter: super::list_filters::from_setting(get("filters_payments").unwrap_or_default()),
            loans_filter: super::list_filters::from_setting(get("filters_loans").unwrap_or_default()),
            clients_filter: super::list_filters::from_setting(get("filters_clients").unwrap_or_default()),
            team_folded: flag("team_folded", d.team_folded),
            welcome_colored: flag("welcome_colored", d.welcome_colored),
            interest_period: get("interest_period").map(crate::domain::periods::Period::from_key).unwrap_or_default(),
            hero_figures: get("hero_figures").unwrap_or_default().to_string(),
            hero_owner: get("hero_owner").unwrap_or_default().to_string(),
            hero_pending: flag("hero_pending", false),
            wa_sent: get("wa_sent").map(|v| v.split(',').filter(|x| !x.is_empty()).map(str::to_string).collect()).unwrap_or_default(),
            tour: get("tour").unwrap_or_default().to_string(),
            last_backup_at: get("last_backup_at").map(str::to_string),
        }
    }

    pub fn to_pairs(&self) -> Vec<(&'static str, String)> {
        let b = |v: bool| if v { "1" } else { "0" }.to_string();
        let mut pairs = vec![
            ("language", self.language.key().into()),
            ("business_name", self.receipt_name.trim().to_string()),
            ("company_address", self.company_address.trim().to_string()),
            ("company_phone", self.company_phone.trim().to_string()),
            ("receipt_company_name", b(self.receipt_company.name)),
            ("receipt_company_address", b(self.receipt_company.address)),
            ("receipt_company_phone", b(self.receipt_company.phone)),
            ("currency", self.currency_code.clone()),
            ("number_style", self.number_style.key().into()),
            ("date_style", self.date_style.key().into()),
            ("default_rate", self.default_rate.0.to_string()),
            ("default_frequency", self.default_frequency.key().into()),
            ("late_fee_rate", self.late_fee_rate.0.to_string()),
            ("receipt_after_payment", b(self.receipt_after_payment)),
            ("receipt_after_loan", b(self.receipt_after_loan)),
            ("receipt_client_name", b(self.receipt_client.name)),
            ("receipt_client_id_number", b(self.receipt_client.id_number)),
            ("receipt_client_phone", b(self.receipt_client.phone)),
            ("receipt_client_address", b(self.receipt_client.address)),
            ("receipt_format", self.receipt_format.key().into()),
            ("late_fee_mode", self.late_fee_mode.key().into()),
            ("default_reinvest", self.default_reinvest.to_string()),
            ("receipt_paper", self.receipt_paper.key().into()),
            ("privacy_minutes", self.privacy_minutes.to_string()),
            ("theme", self.theme.key().into()),
            ("palette", self.color_theme.key().into()),
            ("midnight_note", self.midnight_note.key().into()),
            ("chart_range", self.chart_range.key().into()),
            ("show_interest_line", b(self.show_interest_line)),
            // "2": the clean look's blocks (2026-11-09) start everyone on its arrangement.
            ("overview_layout2", self.overview_layout.key()),
            ("overview_cards", super::overview_web::stored_text(&self.overview_layout)),
            ("overview_owner", self.overview_owner.clone()),
            ("overview_pending", b(self.overview_pending)),
            ("overview_seen", self.overview_seen.clone()),
            ("seen_owner", self.seen_owner.clone()),
            ("filters_payments", super::list_filters::to_setting(&self.payments_filter)),
            ("filters_loans", super::list_filters::to_setting(&self.loans_filter)),
            ("filters_clients", super::list_filters::to_setting(&self.clients_filter)),
            ("team_folded", b(self.team_folded)),
            ("welcome_colored", b(self.welcome_colored)),
            ("interest_period", self.interest_period.key().into()),
            ("hero_figures", self.hero_figures.clone()),
            ("hero_owner", self.hero_owner.clone()),
            ("hero_pending", b(self.hero_pending)),
            ("wa_sent", self.wa_sent.join(",")),
            ("tour", self.tour.clone()),
        ];
        pairs.extend(ReceiptShow::KEYS.iter().zip(self.receipt_show.values()).map(|((key, _), on)| (*key, b(on))));
        pairs.extend(self.receipt_text.to_pairs());
        pairs
    }

    /// The company details to print at the top of receipts: ticked and not
    /// empty, in order (name, address, phone). The name is always the
    /// receipt name, or the app name when that is empty.
    pub fn receipt_company_lines(&self) -> CompanyLines {
        let keep = |on: bool, v: &str| Some(v.trim()).filter(|v| on && !v.is_empty()).map(str::to_string);
        CompanyLines {
            name: self.receipt_company.name.then(|| self.receipt_title()),
            address: keep(self.receipt_company.address, &self.company_address),
            phone: keep(self.receipt_company.phone, &self.company_phone),
        }
    }

    /// The name printed on receipts.
    pub fn receipt_title(&self) -> String {
        let name = self.receipt_name.trim();
        if name.is_empty() { crate::APP_NAME.to_string() } else { name.to_string() }
    }

    pub fn money(&self) -> MoneyFormat {
        MoneyFormat { symbol: currency(&self.currency_code).symbol.to_string(), style: self.number_style }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    fn stored(theme: &str) -> ThemePref {
        Settings::from_map(&HashMap::from([("theme".to_string(), theme.to_string())])).theme
    }

    #[test]
    fn auto_is_stored_and_read_back_and_anything_else_reads_as_light() {
        for pref in [ThemePref::Light, ThemePref::Dark, ThemePref::System] {
            let saved = Settings { theme: pref, ..Settings::default() }.to_pairs();
            let value = saved.iter().find(|(k, _)| *k == "theme").map(|(_, v)| v.clone()).unwrap_or_default();
            assert_eq!(stored(&value), pref);
        }
        assert_eq!(stored("sepia"), ThemePref::Light);
        assert_eq!(Settings::from_map(&HashMap::new()).theme, ThemePref::Light);
    }

    /// The colour theme and the Midnight note are saved for this PC and read
    /// back; nothing saved, or a name not offered, is Midnight, undecided.
    #[test]
    fn the_colour_theme_is_saved_and_starts_at_midnight() {
        for theme in ColorTheme::ALL {
            let pairs = Settings { color_theme: theme, ..Settings::default() }.to_pairs();
            let map: HashMap<String, String> = pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
            assert_eq!(Settings::from_map(&map).color_theme, theme);
        }
        let read = |k: &str, v: &str| Settings::from_map(&HashMap::from([(k.to_string(), v.to_string())]));
        assert_eq!(read("palette", "sepia").color_theme, ColorTheme::Midnight);
        assert_eq!(Settings::from_map(&HashMap::new()).color_theme, ColorTheme::Midnight);
        for note in [MidnightNote::Undecided, MidnightNote::New, MidnightNote::Seen] {
            assert_eq!(read("midnight_note", note.key()).midnight_note, note);
        }
        assert_eq!(read("midnight_note", "later").midnight_note, MidnightNote::Undecided);
        // The web's names, sent to the account as they are.
        assert_eq!(ColorTheme::ALL.map(ColorTheme::key), ["midnight", "emerald", "graphite"]);
        assert_eq!(ColorTheme::from_key("emerald"), Some(ColorTheme::Emerald));
    }

    #[test]
    fn a_business_copy_takes_this_pcs_look_and_nothing_else() {
        let from = Settings {
            theme: ThemePref::Dark,
            color_theme: ColorTheme::Graphite,
            midnight_note: MidnightNote::Seen,
            welcome_colored: true,
            receipt_name: "A".into(),
            tour: "done:1".into(),
            ..Settings::default()
        };
        let mut s = Settings { receipt_name: "B".into(), ..Settings::default() };
        s.carry_look(&from);
        assert_eq!((s.theme, s.color_theme, s.midnight_note), (ThemePref::Dark, ColorTheme::Graphite, MidnightNote::Seen));
        assert!(s.welcome_colored);
        assert_eq!((s.receipt_name.as_str(), s.tour.as_str()), ("B", ""));
    }

    // The web's midnight-note.test.ts rules.
    #[test]
    fn the_midnight_note_is_for_people_who_had_emerald_and_shows_once() {
        use ColorTheme::*;
        // Someone new (tour not settled) is marked and never sees it.
        assert_eq!(MidnightNote::Undecided.due(false, Midnight), (false, Some(MidnightNote::New)));
        // Someone who used Acervus before sees it while on Midnight only.
        assert_eq!(MidnightNote::Undecided.due(true, Midnight), (true, None));
        assert_eq!(MidnightNote::Undecided.due(true, Emerald), (false, None));
        // Decided once: never again.
        for n in [MidnightNote::New, MidnightNote::Seen] {
            assert_eq!(n.due(true, Midnight), (false, None));
        }
    }

    /// The welcome card's look (Visual Evolution P1-5) is saved for this PC
    /// and read back; nothing saved is the light card.
    #[test]
    fn the_welcome_card_is_saved_for_this_pc_and_starts_light() {
        for on in [true, false] {
            let saved = Settings { welcome_colored: on, ..Settings::default() }.to_pairs();
            let map: HashMap<String, String> = saved.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
            assert_eq!(Settings::from_map(&map).welcome_colored, on);
        }
        assert!(!Settings::from_map(&HashMap::new()).welcome_colored);
    }

    #[test]
    fn auto_becomes_what_windows_shows() {
        assert_eq!(ThemePref::System.resolved(true), ThemePref::Dark);
        assert_eq!(ThemePref::System.resolved(false), ThemePref::Light);
        assert_eq!(ThemePref::Light.resolved(true), ThemePref::Light);
        assert_eq!(ThemePref::Dark.resolved(false), ThemePref::Dark);
    }

    /// The privacy screen's minutes (V2 slice 5): each choice is saved and
    /// read back; nothing saved, or a value not offered, reads as 2.
    #[test]
    fn the_privacy_screen_is_saved_for_this_pc_and_starts_at_two_minutes() {
        for m in PRIVACY_MINUTES {
            let saved = Settings { privacy_minutes: m, ..Settings::default() }.to_pairs();
            let map: HashMap<String, String> = saved.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
            assert_eq!(Settings::from_map(&map).privacy_minutes, m);
        }
        assert_eq!(Settings::default().privacy_minutes, 2);
        assert_eq!(Settings::from_map(&HashMap::new()).privacy_minutes, 2);
        for odd in ["3", "-1", "300", "two"] {
            let map = HashMap::from([("privacy_minutes".to_string(), odd.to_string())]);
            assert_eq!(Settings::from_map(&map).privacy_minutes, 2, "{odd}");
        }
    }

    /// The Overview's cards are kept in the shared format with who arranged
    /// them; a PC that has only the older line carries it over once.
    #[test]
    fn the_overview_cards_are_kept_and_carried_over() {
        use crate::services::overview_layout::{Block, Size};
        let map = |pairs: Vec<(&str, String)>| -> HashMap<String, String> { pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect() };
        let mut s = Settings::default();
        s.overview_layout.set_size(Block::Recent, Size::L);
        s.overview_owner = "someone@example.com".into();
        s.overview_pending = true;
        s.hero_figures = "[]".into();
        s.hero_owner = "someone@example.com".into();
        s.hero_pending = true;
        s.overview_seen = "due,late".into();
        s.seen_owner = "someone@example.com".into();
        let back = Settings::from_map(&map(s.to_pairs()));
        assert_eq!(
            (back.overview_layout, back.overview_owner, back.overview_pending),
            (s.overview_layout.clone(), s.overview_owner.clone(), true)
        );
        assert_eq!((back.hero_figures, back.hero_owner, back.hero_pending), ("[]".into(), s.hero_owner.clone(), true));
        assert_eq!((back.overview_seen, back.seen_owner), ("due,late".into(), s.seen_owner.clone()));
        // Only the older line: arranged, it is kept; as shipped, the new default.
        let old = "blocks=figures,recent,growth;hidden=money";
        let carried = Settings::from_map(&map(vec![("overview_layout2", old.into())])).overview_layout;
        assert_eq!(carried, OverviewLayout::from_key(old));
        let shipped = Settings::from_map(&map(vec![("overview_layout2", String::new())])).overview_layout;
        assert_eq!(shipped, OverviewLayout::default());
        // Once kept in the shared format, the older line is only its figures' source.
        let both = map(vec![("overview_cards", "{}".into()), ("overview_layout2", old.into())]);
        assert!(Settings::from_map(&both).overview_layout.same_cards(&OverviewLayout::default()));
    }
}
