//! The root view: owns the store and the current snapshot, routes between
//! screens, and hosts the sidebar. Screens render from the snapshot only.

mod account;
mod brand;
mod cloud;
mod demo;
mod derived;
pub(crate) use demo::active as demo_active;
pub use demo::guard_before_open as demo_guard_before_open;
mod dialogs;
pub(crate) use dialogs::{ConfirmAct, open_confirm};
mod drive;
pub use drive::sweep_drive_temp;
mod drive_old;
mod drive_plain;
pub(crate) mod drive_restore;
pub use drive_restore::{forget_restore_copies, sweep_restore_temp};
mod frame;
pub(crate) use frame::TOOLS_ROOM;

pub(crate) use hero::{greeting, short_day};
mod hero;
pub(crate) mod links;
pub(crate) mod motion;
mod overview_cards;
mod prefs;
mod privacy;
mod profile;
mod receipt_window;
pub(crate) use profile::initials_of;
mod search;
mod sticky_note;
pub(crate) mod support;
mod team;
mod tour;
pub(crate) mod update;
mod whatsapp;
pub(crate) use brand::mark;

pub(crate) use cloud::Gate;
pub use cloud::SyncStatus;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use chrono::NaiveDate;
use gpui_kit::component::IndexPath;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::domain::portfolio::{Account, EntryKind};
use crate::i18n::{self, t};
use crate::services::settings::{CURRENCIES, Settings};
use crate::services::{CashShortfall, InsufficientCash, Invalid, Snapshot, Store};
use crate::sync::wire::Need;
use crate::tr;
use crate::ui::forms::loan::Choice;
use crate::ui::theme::{self, Typeset as _, palette, space};
use crate::utils::dates::today;

actions!(
    vz,
    [
        NewPayment,
        NewLoan,
        NewClient,
        NewExpense,
        GoOverview,
        GoClients,
        GoLoans,
        GoPayments,
        GoAnalytics,
        GoSettings,
        GoBack,
        BackupNow,
        FocusSearch,
    ]
);

pub const CONTEXT: &str = "VzApp";

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-p", NewPayment, Some(CONTEXT)),
        KeyBinding::new("ctrl-l", NewLoan, Some(CONTEXT)),
        KeyBinding::new("ctrl-n", NewClient, Some(CONTEXT)),
        KeyBinding::new("ctrl-e", NewExpense, Some(CONTEXT)),
        KeyBinding::new("ctrl-1", GoOverview, Some(CONTEXT)),
        KeyBinding::new("ctrl-2", GoClients, Some(CONTEXT)),
        KeyBinding::new("ctrl-3", GoLoans, Some(CONTEXT)),
        KeyBinding::new("ctrl-4", GoPayments, Some(CONTEXT)),
        KeyBinding::new("ctrl-5", GoAnalytics, Some(CONTEXT)),
        KeyBinding::new("ctrl-6", GoSettings, Some(CONTEXT)),
        KeyBinding::new("alt-left", GoBack, Some(CONTEXT)),
        KeyBinding::new("ctrl-s", BackupNow, Some(CONTEXT)),
        KeyBinding::new("ctrl-f", FocusSearch, Some(CONTEXT)),
    ]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Overview,
    Clients,
    Client(i64),
    Loans,
    Loan(i64),
    Payments,
    /// What falls due when (2026-11-10).
    Calendar,
    Analytics,
    /// The Money page (WD-4).
    Money,
    Settings,
    /// Change history, read from the cloud (Visual Evolution P1-8a).
    History,
}

impl Route {
    pub fn section(self) -> Route {
        match self {
            Route::Client(_) => Route::Clients,
            Route::Loan(_) => Route::Loans,
            r => r,
        }
    }
}

/// Company details edited in Settings besides the name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompanyField {
    Address,
    Phone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LoanFilter {
    #[default]
    Open,
    Attention,
    PaidOff,
    Defaulted,
    All,
}

pub struct VzApp {
    pub(crate) store: Store,
    pub(crate) snap: Rc<Snapshot>,
    pub(crate) today: NaiveDate,
    /// Late fees were last brought up to date on this day.
    refreshed_on: NaiveDate,
    /// A Windows file window this app opened and is waiting on, if any.
    pub(crate) file_dialog: Option<&'static str>,
    /// Save PDF is making a receipt's PDF (V2 slice 3).
    pub(crate) receipt_pdf_busy: bool,
    /// The folder the last receipt PDF went to, while the app runs.
    pub(crate) receipt_pdf_dir: Option<std::path::PathBuf>,
    /// The privacy screen's cover and last use (V2 slice 5).
    pub(crate) privacy: Rc<privacy::Privacy>,
    /// Disk facts shown in Settings (backups, folder checks).
    pub(crate) settings_facts: Option<crate::ui::screens::settings::SettingsFacts>,
    /// The Settings category open in a popup, if any.
    pub(crate) settings_panel: Option<crate::ui::screens::settings::SettingsPanel>,
    /// A page inside the open settings popup.
    pub(crate) settings_page: Option<crate::ui::screens::settings::SettingsPage>,
    /// Settings › Team while it is open.
    pub(crate) team_view: Option<Entity<crate::ui::screens::team::TeamView>>,
    /// The Team section (roadmap 58): the open row, teammates' photos.
    pub(crate) crew: team::Crew,
    /// Change history's pages from the cloud.
    pub(crate) changes: crate::ui::screens::history_next::ChangesPage,
    /// Whether Acervus support may see the books (Settings › Business, the Owner).
    pub(crate) support: support::Support,
    pub(crate) route: Route,
    history: Vec<Route>,
    pub(crate) focus: FocusHandle,
    pub(crate) client_search: Entity<InputState>,
    /// The top bar's search box, and whether it is open (`app/search.rs`).
    pub(crate) global_search: Entity<InputState>,
    pub(crate) search_open: bool,
    /// The search result Enter opens (the arrows move it), and the words it
    /// was picked for: new words go back to the first.
    pub(crate) search_at: (String, usize),
    pub(crate) payment_search: Entity<InputState>,
    pub(crate) currency_select: Entity<SelectState<Vec<Choice>>>,
    pub(crate) receipt_name_input: Entity<InputState>,
    pub(crate) company_address_input: Entity<InputState>,
    pub(crate) company_phone_input: Entity<InputState>,
    pub(crate) loan_search: Entity<InputState>,
    /// Column and direction the Clients and Loans tables are sorted by.
    pub(crate) client_sort: crate::ui::kit::Sort<crate::ui::screens::clients::ClientColumn>,
    pub(crate) loan_filter: LoanFilter,
    /// The calendar's month or week, the day it shows, and the day picked
    /// (None: today).
    pub(crate) calendar_view: crate::ui::screens::calendar::CalendarView,
    pub(crate) calendar_anchor: Option<chrono::NaiveDate>,
    pub(crate) calendar_picked: Option<chrono::NaiveDate>,
    /// The page's scroll, the parts of it a card can scroll to, and a part
    /// to scroll to once the page opened by a card is drawn (`links`).
    pub(crate) page_scroll: ScrollHandle,
    pub(crate) anchors: links::Anchors,
    /// A part a card asked for on another page, and how many more frames to
    /// wait for it to be drawn.
    pub(crate) pending_anchor: Option<(&'static str, u8)>,
    /// A loan's schedule list (scrolled to its first late row by a card).
    pub(crate) schedule_scroll: ScrollHandle,
    pub(crate) chart_hover: Option<usize>,
    pub(crate) load_error: Option<String>,
    /// The business logo, decoded once per upload.
    pub(crate) logo: Option<Arc<Image>>,
    /// A client photo someone chose to show, with the client it belongs to.
    /// Hidden again after any change to the data.
    pub(crate) shown_photo: Option<(i64, Arc<Image>)>,
    /// The link to the cloud, while signed in.
    pub(crate) cloud: Option<cloud::Cloud>,
    pub(crate) sign_in: cloud::SignIn,
    /// The books kept on this PC (the database opened at launch); a linked
    /// business has its own.
    local_path: PathBuf,
    /// What motion needs to remember between frames.
    pub(crate) motion: motion::Motion,
    /// Totals and chart points, worked out once per change of the books.
    derived: derived::Derived,
    /// The Overview is being arranged (Customize).
    pub(crate) customizing: bool,
    /// What arranging shows and changes: kept only on Done (P2 pick 5A).
    pub(crate) overview_draft: Option<crate::services::overview_layout::OverviewLayout>,
    /// "Add a card" is open over the arranging page (P2-6c).
    pub(crate) library: Option<crate::ui::screens::card_library::Library>,
    /// The Sticky Notes card's typing box, once it has drawn (P2-7).
    pub(crate) note: Option<sticky_note::NoteBox>,
    /// Counts the notes kept here, so an account answer asked for before
    /// one never replaces it (`app::sticky_note`).
    pub(crate) note_keeps: u64,
    /// Counts the figures picked here, so an account answer asked for before
    /// a pick never undoes it (`app::overview_cards`).
    pub(crate) figure_picks: u64,
    /// The profile panel is open (the face at the rail's foot).
    pub(crate) account_open: bool,
    /// The profile panel's focus while it is open (Escape closes it).
    pub(crate) account_focus: Option<FocusHandle>,
    /// The welcome tour's step while it runs (`app/tour.rs`), whether it was
    /// offered this session, where its targets were drawn, and whether the
    /// account's preferences have answered (so the offer knows).
    pub(crate) tour_at: Option<usize>,
    /// Frames to wait on the Overview before a step whose target isn't
    /// drawn moves on: the places come from the frame before.
    pub(crate) tour_settle: u8,
    /// The tour's last move was Back.
    pub(crate) tour_back: bool,
    pub(crate) tour_offered: bool,
    /// The step shown last and since when, so its line draws in.
    pub(crate) tour_shown: Option<(usize, std::time::Instant)>,
    /// The setup card (Visual Evolution P1-10b, `ui/screens/setup_card.rs`):
    /// brought forward as a must-do; "Do it later" chosen this start; brought
    /// forward once this start already; the business it showed on (for "Your
    /// book is ready"); the ready card showing; the step its line last filled
    /// to and since when; and the isolated demo's stand-in (debug starts).
    pub(crate) setup_must: bool,
    pub(crate) setup_later: bool,
    pub(crate) setup_focused: bool,
    pub(crate) setup_was: Option<String>,
    pub(crate) setup_ready: bool,
    pub(crate) setup_fill: Option<(usize, std::time::Instant)>,
    pub(crate) setup_demo: bool,
    /// The signed-in person's name and photo (`app/profile.rs`).
    pub(crate) profile: profile::Profile,
    pub(crate) tour_targets: crate::ui::kit::TourTargets,
    pub(crate) prefs_known: bool,
    /// Where the colour theme stands with the account (`app/prefs.rs`).
    pub(crate) palette_sync: prefs::PaletteSync,
    /// The Midnight note, decided on the Overview's first view (None until then).
    pub(crate) midnight_note_due: Option<bool>,
    /// Debug start screens only: the "+" button starts open.
    pub(crate) add_open_at_start: bool,
    /// Debug start screens only: Payments opens on To confirm.
    pub(crate) show_confirm_tab: bool,
    /// Messages showing at the bottom of the window.
    toasts: Rc<RefCell<Toasts>>,
    /// The last try at the daily copy in the backups folder.
    local_backup_tried: Option<std::time::Instant>,
    /// A newer version, once the Acervus site says so.
    pub(crate) updates: update::Updates,
    /// The title bar's color and dark mode last asked of Windows (V-1).
    pub(crate) title_tint: Option<(u32, bool)>,
    _subscriptions: Vec<Subscription>,
}

/// Messages showing at the bottom of the window: (number, text, error).
#[derive(Default)]
struct Toasts {
    next: u64,
    shown: Vec<(u64, SharedString, bool, Option<crate::ui::kit::ToastAction>)>,
}

/// The logo as an image the UI can draw, reusing `current` when the bytes
/// are unchanged.
fn logo_image(snap: &Snapshot, current: Option<Arc<Image>>) -> Option<Arc<Image>> {
    let bytes = snap.logo.as_ref()?;
    let fresh = Image::from_bytes(ImageFormat::Png, bytes.to_vec());
    match current {
        Some(img) if img.id() == fresh.id() => Some(img),
        _ => Some(Arc::new(fresh)),
    }
}

fn currency_choices() -> Vec<Choice> {
    CURRENCIES.iter().enumerate().map(|(i, c)| Choice::new(i as i64, format!("{} · {}", c.code, c.name()))).collect()
}

impl VzApp {
    pub fn new(mut store: Store, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let today = today();
        match store.refresh(today) {
            Ok(0) => {}
            Ok(n) => log::info!("recorded {n} late fee changes at startup"),
            Err(e) => log::error!("could not bring late fees up to date: {e:#}"),
        }
        let (snap, load_error) = match store.snapshot() {
            Ok(s) => (s, None),
            Err(e) => {
                log::error!("could not load data: {e:#}");
                (Snapshot::default(), Some(format!("{e:#}")))
            }
        };
        i18n::set(snap.settings.language);
        // "Acervus Finance", or a debug build playing another PC's name.
        window.set_window_title(crate::sync::vault::prefix());
        let client_search = cx.new(|cx| InputState::new(window, cx));
        let global_search =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("Search clients & loans…", "Buscar clientes y préstamos…")));
        let payment_search = cx.new(|cx| InputState::new(window, cx));
        let receipt_name_input = cx.new(|cx| InputState::new(window, cx).default_value(snap.settings.receipt_name.clone()));
        let company_address_input = cx.new(|cx| InputState::new(window, cx).default_value(snap.settings.company_address.clone()));
        let company_phone_input = cx.new(|cx| InputState::new(window, cx).default_value(snap.settings.company_phone.clone()));
        let loan_search = cx.new(|cx| InputState::new(window, cx));
        let selected = CURRENCIES.iter().position(|c| c.code == snap.settings.currency_code).map(IndexPath::new);
        let currency_select = cx.new(|cx| SelectState::new(currency_choices(), selected, window, cx));
        let mut subs = vec![
            cx.subscribe_in(&currency_select, window, |this, _, ev: &SelectEvent<Vec<Choice>>, window, cx| {
                if let SelectEvent::Confirm(Some(i)) = ev {
                    let code = CURRENCIES[*i as usize].code.to_string();
                    this.update_settings(|s| s.currency_code = code, window, cx);
                }
            }),
            cx.subscribe_in(&receipt_name_input, window, |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { .. } | InputEvent::Blur => this.save_receipt_name(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            }),
            cx.subscribe_in(&company_address_input, window, |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { .. } | InputEvent::Blur => this.save_company(CompanyField::Address, window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            }),
            cx.subscribe_in(&company_phone_input, window, |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { .. } | InputEvent::Blur => this.save_company(CompanyField::Phone, window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            }),
            cx.subscribe(&loan_search, |_, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe(&client_search, |_, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    cx.notify();
                }
            }),
            // The top bar's search: results follow the typing; left empty,
            // it folds back into its button.
            cx.subscribe_in(&global_search, window, |this, input, e: &InputEvent, window, cx| match e {
                InputEvent::Change => cx.notify(),
                InputEvent::Blur if input.read(cx).value().trim().is_empty() => this.close_search(window, cx),
                _ => {}
            }),
            cx.subscribe(&payment_search, |_, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let logo = logo_image(&snap, None);
        let local_path = store.path().to_path_buf();
        let sign_in = cloud::SignIn::new(window, cx);
        // Auto follows Windows' light or dark as it changes.
        subs.push(cx.observe_window_appearance(window, |this, _, cx| {
            if this.settings().theme == crate::services::settings::ThemePref::System {
                this.apply_theme(cx);
                cx.notify();
            }
        }));
        subs.push(cx.subscribe_in(&sign_in.email, window, |this, _, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.send_sign_in_code(window, cx);
            }
        }));
        subs.push(cx.subscribe_in(&sign_in.name, window, |this, _, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.send_sign_in_code(window, cx);
            }
        }));
        subs.push(cx.subscribe_in(&sign_in.code, window, |this, _, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.finish_sign_in(window, cx);
            }
        }));
        let mut app = Self {
            store,
            snap: Rc::new(snap),
            today,
            refreshed_on: today,
            file_dialog: None,
            receipt_pdf_busy: false,
            receipt_pdf_dir: None,
            privacy: privacy::Privacy::new(focus.clone(), cx),
            settings_facts: None,
            settings_panel: None,
            settings_page: None,
            route: Route::Overview,
            history: Vec::new(),
            focus,
            client_search,
            global_search,
            search_open: false,
            search_at: (String::new(), 0),
            payment_search,
            currency_select,
            receipt_name_input,
            company_address_input,
            company_phone_input,
            loan_search,
            client_sort: Default::default(),
            loan_filter: LoanFilter::default(),
            calendar_view: Default::default(),
            calendar_anchor: None,
            calendar_picked: None,
            page_scroll: ScrollHandle::new(),
            anchors: Default::default(),
            pending_anchor: None,
            schedule_scroll: ScrollHandle::new(),
            team_view: None,
            crew: Default::default(),
            changes: Default::default(),
            support: Default::default(),
            chart_hover: None,
            load_error,
            logo,
            shown_photo: None,
            cloud: None,
            sign_in,
            local_path,
            motion: Default::default(),
            derived: Default::default(),
            customizing: false,
            overview_draft: None,
            library: None,
            note: None,
            note_keeps: 0,
            figure_picks: 0,
            account_open: false,
            account_focus: None,
            tour_at: None,
            tour_settle: 0,
            tour_back: false,
            tour_offered: false,
            tour_shown: None,
            setup_must: false,
            setup_later: false,
            setup_focused: false,
            setup_was: None,
            setup_ready: false,
            setup_fill: None,
            setup_demo: false,
            profile: Default::default(),
            tour_targets: Default::default(),
            prefs_known: false,
            palette_sync: Default::default(),
            midnight_note_due: None,
            add_open_at_start: false,
            show_confirm_tab: false,
            toasts: Default::default(),
            local_backup_tried: None,
            updates: Default::default(),
            title_tint: None,
            _subscriptions: subs,
        };
        app.apply_language(window, cx);
        // A note still being typed is kept before the window goes.
        let me = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            let _ = me.update(cx, |app, cx| app.keep_typed_note(false, window, cx));
            true
        });
        // Debug demo start (ACERVUS_START=demo): decided here, before any stored
        // sign-in is read; it never reaches resume_cloud.
        // Tests never use the sign-in saved on this PC: it is a real account.
        if demo::active() {
            demo::start(&mut app, window, cx);
        } else if !cfg!(test) {
            demo::guard_old_recipe();
            app.resume_cloud(window, cx);
        }
        // The app needs an account. Tests go without, and so do debug builds
        // on a demo database (screenshots).
        app.sign_in.required = !cfg!(test) && !(cfg!(debug_assertions) && crate::database::uses_custom_db());
        if app.sign_in.required && app.cloud.is_none() {
            app.sign_in.open = true;
            app.sign_in.email.update(cx, |s, cx| s.focus(window, cx));
        }
        // The launch splash, except in tests, for screenshots of a screen
        // opened at launch, and before signing in (it plays once signed
        // in). With Windows' animation effects off it is a short fade.
        let opens_a_screen = cfg!(debug_assertions) && std::env::var_os("ACERVUS_START").is_some();
        if !cfg!(test) && !opens_a_screen && !app.sign_in.open {
            app.play_splash(cx);
        }
        // Debug builds only: ACERVUS_START opens a screen or dialog at
        // launch, so screenshots can be taken without clicking anything.
        if cfg!(debug_assertions)
            && let Ok(start) = std::env::var("ACERVUS_START")
        {
            // Several at once, joined by "+" ("switcher+payments").
            cx.defer_in(window, move |app, window, cx| {
                for start in start.split('+') {
                    match start {
                        "clients" => app.navigate(Route::Clients, window, cx),
                        "loans" => app.navigate(Route::Loans, window, cx),
                        "analytics" => app.navigate(Route::Analytics, window, cx),
                        "settings" => app.navigate(Route::Settings, window, cx),
                        "settings-receipts" => {
                            app.navigate(Route::Settings, window, cx);
                            app.settings_panel = Some(crate::ui::screens::settings::SettingsPanel::Receipts);
                        }
                        "new-record" => app.open_entry_form(EntryKind::Expense, None, window, cx),
                        "new-loan" => app.open_loan_form(None, window, cx),
                        "new-payment" => app.open_payment_form(None, window, cx),
                        "new-income" => app.open_entry_form(EntryKind::Income, None, window, cx),
                        // The other money forms, for click-free captures.
                        "new-client" => app.open_client_form(None, window, cx),
                        "new-capital" => app.open_capital_form(crate::domain::portfolio::CapitalKind::Contribution, window, cx),
                        "withdraw" => app.open_capital_form(crate::domain::portfolio::CapitalKind::Withdrawal, window, cx),
                        "move-money" => app.open_entry_form(EntryKind::Transfer, None, window, cx),
                        "adjust" => app.open_adjust_form(window, cx),
                        // The small windows, for click-free captures.
                        "reason-delete-loan" => app.open_reason_form(crate::ui::forms::reason::ReasonKind::DeleteLoan(1), window, cx),
                        "reason-defaulted" => app.open_reason_form(crate::ui::forms::reason::ReasonKind::MarkDefaulted(1), window, cx),
                        "profile" => app.open_profile(window, cx),
                        "filter-payments" => {
                            app.navigate(Route::Payments, window, cx);
                            app.open_filter(crate::ui::forms::filter::FilterPage::Payments, window, cx);
                        }
                        "reset" => app.open_reset_form(window, cx),
                        "business-details" => app.open_business_details(window, cx),
                        "delete-account" => app.open_delete_account(window, cx),
                        "new-business" => app.open_new_business(window, cx),
                        "archive-client" => app.confirm_archive(1, window, cx),
                        "wording" => {
                            app.open_receipt_text_form(window, cx);
                        }
                        // The question before putting back the built-in wording.
                        "wording-restore" => {
                            let form = app.open_receipt_text_form(window, cx);
                            form.update(cx, |f, cx| f.restore_defaults(window, cx));
                        }
                        "sign-in" | "sign-up" => {
                            app.sign_in.open = true;
                            app.sign_in.required = true;
                            app.sign_in.creating = start == "sign-up";
                        }
                        "payments" => app.navigate(Route::Payments, window, cx),
                        "calendar" => app.navigate(Route::Calendar, window, cx),
                        "history" => app.open_history(window, cx),
                        "money" => app.navigate(Route::Money, window, cx),
                        "tour" => app.start_tour(window, cx),
                        // The setup card over the demo's books (P1-10b; the
                        // loan step stays to do), brought forward, or "Your
                        // book is ready"; only in the isolated demo.
                        "setup" if demo::active() => app.setup_demo = true,
                        "setup-must" if demo::active() => {
                            app.setup_demo = true;
                            app.bring_setup_forward();
                        }
                        "setup-ready" if demo::active() => app.setup_ready = true,
                        // The quick look at one step (P1-10a captures).
                        s if s.strip_prefix("tour-").is_some_and(|n| n.parse::<usize>().is_ok()) => {
                            app.start_tour(window, cx);
                            app.tour_at = s.strip_prefix("tour-").and_then(|n| n.parse().ok());
                        }
                        "help" => app.open_help(window, cx),
                        // The Team section with made-up people (2026-11-11).
                        "team" => app.crew.demo = Some(team::demo_team()),
                        // The same with a collector's row open.
                        "team-open" => {
                            app.crew.demo = Some(team::demo_team());
                            app.crew.open = Some("demo-ana".into());
                        }
                        // The native Team drawer (V-2), closed rows or Ana's open.
                        "team-drawer" | "team-drawer-open" => {
                            app.crew.demo = Some(team::demo_team());
                            if start == "team-drawer-open" {
                                app.crew.open = Some("demo-ana".into());
                            }
                            app.open_team_drawer(window, cx);
                        }
                        "wa-text" => app.open_wa_text_form(window, cx),
                        "settings-business"
                        | "settings-formats"
                        | "settings-data"
                        | "settings-account"
                        | "settings-receipt-look"
                        | "settings-receipt-parts"
                        | "settings-lending"
                        | "settings-whatsapp"
                        | "settings-appearance"
                        | "settings-language"
                        | "settings-about"
                        | "settings-privacy"
                        | "settings-keyboard" => {
                            use crate::ui::screens::settings::{SettingsPage, SettingsPanel};
                            app.navigate(Route::Settings, window, cx);
                            let (panel, page) = match start {
                                "settings-business" => (SettingsPanel::Business, None),
                                "settings-formats" => (SettingsPanel::Formats, None),
                                "settings-data" => (SettingsPanel::Data, None),
                                "settings-account" => (SettingsPanel::Account, None),
                                "settings-receipt-look" => (SettingsPanel::Receipts, Some(SettingsPage::ReceiptLook)),
                                "settings-lending" => (SettingsPanel::Lending, None),
                                "settings-whatsapp" => (SettingsPanel::Receipts, None),
                                "settings-appearance" => (SettingsPanel::Appearance, None),
                                "settings-language" => (SettingsPanel::Language, None),
                                "settings-about" => (SettingsPanel::About, None),
                                "settings-privacy" => (SettingsPanel::Privacy, None),
                                "settings-keyboard" => (SettingsPanel::Keyboard, None),
                                _ => (SettingsPanel::Receipts, Some(SettingsPage::ReceiptParts)),
                            };
                            app.settings_panel = Some(panel);
                            app.settings_page = page;
                        }
                        "customize" => app.start_arranging(cx),
                        // Arranging with "Add a card" open (P2-6c).
                        "library" => {
                            app.start_arranging(cx);
                            app.open_library(window, cx);
                        }
                        // The Sticky Notes card first, with a made-up note (P2-7).
                        "notes" => app.show_note_demo(window, cx),
                        "reports" => app.open_reports(window, cx),
                        // The account menu, and the "+" button's stack, open.
                        "account" => app.open_account(window, cx),
                        "add" => app.add_open_at_start = true,
                        // The business welcome: no business yet with one invitation,
                        // or several businesses to choose from.
                        // The offer to move the books on this PC (the demo database).
                        "move-books" => app.open_move_books(window, cx),
                        "welcome" | "choose" | "switcher" | "drive" | "drive-key" | "drive-enter" | "drive-trash" | "drive-trash-old"
                        | "restore" | "restore-key" | "update" | "bell-demo" | "bell-empty" | "confirm-demo" | "collector-demo"
                        | "accountant-demo" | "history-demo" | "history-skeleton" | "history-offline" | "sync-offline" | "sync-sending"
                        | "sync-review" | "sync-done" | "about-download" | "sync-pending" => {
                            use crate::sync::wire::{Membership, Role};
                            let business = |id: &str, name: &str, role| Membership {
                                business_id: id.into(),
                                name: name.into(),
                                role,
                                timezone: "America/Santo_Domingo".into(),
                            };
                            let (list, invites) = if start == "welcome" {
                                let invite = cloud::PendingInvite {
                                    invite_id: "i1".into(),
                                    business_name: "Préstamos Aurora".into(),
                                    role: Role::Collector,
                                };
                                (vec![], vec![invite])
                            } else {
                                (
                                    vec![
                                        business("b1", "Préstamos Aurora", Role::Admin),
                                        business("b2", "Cobros del Este", Role::Collector),
                                    ],
                                    vec![],
                                )
                            };
                            app.demo_gate(list, invites, window, cx);
                            // The demo database stands in for the first business.
                            if start != "welcome" && start != "choose" {
                                if let Some(c) = &mut app.cloud {
                                    c.linked = Some("b1".into());
                                }
                                if start == "drive" {
                                    app.navigate(Route::Settings, window, cx);
                                }
                                // The recovery key dialog: a new, made-up key; or
                                // asking for the key of copies in Drive (B3 Q9); or
                                // a new key over the business's (5b-4): shown after
                                // Windows Hello, the current one asked for first, or
                                // the one made on another PC asked for.
                                if ["drive-key", "drive-enter", "drive-new", "drive-current", "drive-replace"].contains(&start) {
                                    use crate::ui::forms::drive_key::{Source, Start};
                                    let enter = |from| Start::Enter { key_id: "000000000000".into(), from };
                                    let start = match crate::sync::encrypted::RecoveryCode::generate() {
                                        Ok(code) if start == "drive-key" => Start::New(code),
                                        Ok(code) if start == "drive-new" => Start::Rotate(code),
                                        _ if start == "drive-current" => Start::Current,
                                        _ if start == "drive-replace" => enter(Source::Replace),
                                        _ => enter(Source::Drive),
                                    };
                                    app.open_drive_key("b1".into(), "Préstamos Aurora".into(), start, window, cx);
                                }
                                // Restoring the demo database over itself (give it a
                                // sync_state row for business b1 first).
                                if start == "restore" {
                                    let path = app.store.path().to_path_buf();
                                    app.open_cloud_restore(path, None, window, cx);
                                }
                                // Asking before old plain copies go to Drive's
                                // trash (B3 Q9), with made-up ids.
                                if start == "drive-trash" {
                                    app.open_drive_trash(
                                        vec!["a1".into(), "a2".into(), "a3".into()],
                                        "2026-12-03 09:00".into(),
                                        crate::ui::forms::drive_trash::Kind::Plain,
                                        window,
                                        cx,
                                    );
                                }
                                // The same for copies made with an old
                                // recovery key (B3 Q9 5b-5), more left.
                                if start == "drive-trash-old" {
                                    let kind = crate::ui::forms::drive_trash::Kind::OldKey {
                                        first: "2026-11-02 08:00".into(),
                                        last: "2026-11-20 08:00".into(),
                                        more: true,
                                        key: "000000000000".into(),
                                    };
                                    app.open_drive_trash(vec!["a1".into(), "a2".into()], "2026-12-03 09:00".into(), kind, window, cx);
                                }
                                // Asking for the key of an encrypted Drive copy
                                // this PC doesn't have (B3 Q9).
                                if start == "restore-key" {
                                    app.open_backup_key(PathBuf::new(), "b1".into(), "000000000000".into(), window, cx);
                                }
                                // The "Update available" window, with made-up notes.
                                if start == "update" {
                                    app.updates.available = Some(crate::sync::update::Release {
                                        version: "0.13.1".into(),
                                        sha256: None,
                                        notes_en: vec![
                                            "You now sign in to use the app, with an emailed code or your Google account.".into(),
                                            "Backups: with Google, a copy goes to your Google Drive every day by itself.".into(),
                                            "Messages show at the bottom of the window and never get in the way of a button.".into(),
                                        ],
                                        notes_es: vec![
                                            "Ahora inicias sesión para usar la app, con un código por correo o tu cuenta de Google.".into(),
                                            "Copias de seguridad: con Google, cada día se guarda sola una copia en tu Google Drive.".into(),
                                            "Los mensajes aparecen abajo en la ventana y nunca tapan un botón.".into(),
                                        ],
                                    });
                                    app.open_update(window, cx);
                                }
                                // The sync banner's states and Settings › About
                                // downloading (P1-9a), with made-up changes
                                // waiting in the isolated demo's own books.
                                if start == "sync-pending" && demo::active() {
                                    let loans: Vec<i64> = app.snap.loans.iter().map(|l| l.id).collect();
                                    demo_pending(&mut app.store, &loans, app.today);
                                    app.reload(cx);
                                    // Saved offline: nothing waits in the demo's outbox.
                                    if let Some(c) = &mut app.cloud {
                                        c.online = false;
                                    }
                                }
                                if start.starts_with("sync-") && start != "sync-pending" && demo::active() {
                                    demo_waiting(&mut app.store, start == "sync-review");
                                    if let Some(c) = &mut app.cloud {
                                        c.online = start != "sync-offline";
                                    }
                                }
                                if start == "sync-done" && demo::active() {
                                    let _ = app.store.demo_outbox(Vec::new(), false);
                                    // Held long enough to be seen.
                                    app.motion.up_to_date_until = Some(std::time::Instant::now() + Duration::from_secs(120));
                                }
                                if start == "about-download" {
                                    app.updates.available = Some(crate::sync::update::Release {
                                        version: "0.18.0".into(),
                                        sha256: None,
                                        notes_en: Vec::new(),
                                        notes_es: Vec::new(),
                                    });
                                    app.updates.download = Some(Some(0.42));
                                    app.navigate(Route::Settings, window, cx);
                                    app.settings_panel = Some(crate::ui::screens::settings::SettingsPanel::About);
                                }
                                // The bell's window with made-up messages (or none).
                                if start == "bell-demo" {
                                    if let Some(c) = &mut app.cloud {
                                        c.messages = demo_messages();
                                    }
                                    app.open_messages(window, cx);
                                }
                                if start == "bell-empty" {
                                    app.open_messages(window, cx);
                                }
                                // Made-up collected payments, seen as the office
                                // (on Payments › To confirm), a collector or an
                                // accountant (on the Overview; add +confirm-tab).
                                let seen_as = match start {
                                    "confirm-demo" => Some(Role::Admin),
                                    "collector-demo" => Some(Role::Collector),
                                    "accountant-demo" => Some(Role::Accountant),
                                    "history-demo" | "history-skeleton" | "history-offline" => Some(Role::Admin),
                                    _ => None,
                                };
                                if let Some(role) = seen_as.filter(|_| demo::active()) {
                                    if let Some(c) = &mut app.cloud {
                                        c.show_demo_copy(demo_confirm_snapshot(role));
                                    }
                                    if start == "confirm-demo" {
                                        app.show_confirm_tab = true;
                                        app.navigate(Route::Payments, window, cx);
                                    }
                                    if matches!(start, "history-demo" | "history-skeleton") {
                                        app.open_history_demo(start == "history-skeleton", window, cx);
                                    }
                                    // The page as it is offline.
                                    if start == "history-offline" {
                                        app.open_history(window, cx);
                                    }
                                }
                            }
                        }
                        // The page scrolled to its end (the blocks under the fold).
                        "scroll-end" => app.page_scroll.set_offset(point(px(0.), px(-4000.))),
                        // Payments opened on To confirm.
                        "confirm-tab" => {
                            app.show_confirm_tab = true;
                            app.navigate(Route::Payments, window, cx);
                        }
                        // A form with a message and an error over it.
                        "toasts" => {
                            app.open_entry_form(EntryKind::Expense, None, window, cx);
                            app.notify_success(t("Payment saved", "Pago guardado"), window, cx);
                            app.notify_error(t("Enter your email address", "Escribe tu correo"), window, cx);
                        }
                        "settings-team" => {
                            app.navigate(Route::Settings, window, cx);
                            app.settings_panel = Some(crate::ui::screens::settings::SettingsPanel::Team);
                        }
                        // The bell, once the cloud's messages have had time to arrive.
                        "messages" => cx
                            .spawn_in(window, async move |this, cx| {
                                cx.background_executor().timer(std::time::Duration::from_secs(6)).await;
                                let _ = this.update_in(cx, |app, window, cx| app.open_messages(window, cx));
                            })
                            .detach(),
                        // The Calendar on its week, or with a day picked ("calendar-day-2026-11-20").
                        "calendar-week" => {
                            app.navigate(Route::Calendar, window, cx);
                            app.calendar_view = crate::ui::screens::calendar::CalendarView::Week;
                        }
                        s if s.starts_with("calendar-day-") => {
                            if let Ok(d) = chrono::NaiveDate::parse_from_str(&s[13..], "%Y-%m-%d") {
                                app.navigate(Route::Calendar, window, cx);
                                app.calendar_anchor = Some(d);
                                app.calendar_picked = Some(d);
                            }
                        }
                        // The receipt window on a payment ("receipt-5") or a
                        // loan ("loan-receipt-2"), V2 slice 3.
                        s if s.starts_with("receipt-") => {
                            if let Ok(id) = s[8..].parse() {
                                app.open_receipt(id, window, cx);
                            }
                        }
                        s if s.starts_with("loan-receipt-") => {
                            if let Ok(id) = s[13..].parse() {
                                app.open_loan_receipt(id, window, cx);
                            }
                        }
                        s if s.starts_with("loan-") => {
                            if let Ok(id) = s[5..].parse() {
                                app.navigate(Route::Loan(id), window, cx);
                            }
                        }
                        s if s.starts_with("client-") => {
                            if let Ok(id) = s[7..].parse() {
                                app.navigate(Route::Client(id), window, cx);
                            }
                        }
                        // The payment form on loan <n>, with an amount typed in if
                        // given ("pay-2" or "pay-2-3000").
                        s if s.starts_with("pay-") => {
                            let mut parts = s[4..].split('-');
                            if let Some(Ok(id)) = parts.next().map(str::parse) {
                                let form = app.payment_dialog(Some(id), None, window, cx);
                                if let Some(amount) = parts.next() {
                                    let amount = amount.to_string();
                                    form.update(cx, |f, cx| f.type_amount(amount, window, cx));
                                }
                            }
                        }
                        // The launch splash held still for captures: still
                        // loading at <ms> ("splash-2400"), or opening at <ms>
                        // with the app ready from the start ("splash-open-1800").
                        s if s.starts_with("splash-") => {
                            let (ready, at) = match s[7..].strip_prefix("open-") {
                                Some(at) => (Some(Duration::ZERO), at),
                                None => (None, &s[7..]),
                            };
                            if let Ok(at) = at.parse() {
                                app.hold_splash(Duration::from_millis(at), ready);
                            }
                        }
                        // Search open with words typed ("search-ma").
                        s if s.starts_with("search-") => {
                            app.open_search(window, cx);
                            let words = s[7..].to_string();
                            app.global_search.update(cx, |b, cx| b.set_value(words, window, cx));
                        }
                        // The message after saving a payment.
                        "saved" => app.notify_success(t("Payment saved", "Pago guardado"), window, cx),
                        // The privacy screen's cover (V2 slice 5).
                        "privacy" => app.privacy.cover(window, cx),
                        _ => {}
                    }
                }
            });
        }
        // Left open past midnight: what is overdue and the late fees change
        // with the date, so bring everything up to date when it does.
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_secs(60)).await;
                let alive = this.update_in(cx, |app, window, cx| {
                    if crate::utils::dates::today() != app.today {
                        app.reload(cx);
                    }
                    // Changes that got no answer are tried again.
                    app.pump(window, cx);
                    app.maybe_drive_backup(window, cx);
                    app.maybe_local_backup(cx);
                    app.maybe_check_update(cx);
                    // The Team section: "I'm here" while in front.
                    app.team_beat(window);
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        // The Team section: here when the window comes to the front, gone
        // when it goes to the back.
        cx.observe_window_activation(window, |app, window, cx| {
            if window.is_window_active() {
                app.team_beat(window);
            } else {
                app.team_leave();
                // Minimizing leaves the window too: cover at once.
                app.privacy_tick(window, cx);
            }
        })
        .detach();
        app.start_privacy(window, cx);
        app
    }

    pub fn settings(&self) -> &Settings {
        &self.snap.settings
    }

    /// Shows the saved company details in their fields again (after the app
    /// switches between the books on this PC and a business in the cloud).
    pub(crate) fn reset_setting_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let s = self.snap.settings.clone();
        self.receipt_name_input.update(cx, |i, cx| i.set_value(s.receipt_name.clone(), window, cx));
        self.company_address_input.update(cx, |i, cx| i.set_value(s.company_address.clone(), window, cx));
        self.company_phone_input.update(cx, |i, cx| i.set_value(s.company_phone.clone(), window, cx));
        self.apply_language(window, cx);
    }

    /// Re-labels the persistent controls after a language change.
    fn apply_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        i18n::set(self.snap.settings.language);
        self.client_search.update(cx, |s, cx| {
            s.set_placeholder(t("Search clients by name, phone or email", "Buscar clientes por nombre, teléfono o correo"), window, cx)
        });
        self.payment_search
            .update(cx, |s, cx| s.set_placeholder(t("Search payments by client or note", "Buscar pagos por cliente o nota"), window, cx));
        // The Loans list searches as the web does, and says so.
        let loan_hint = t("Client or loan number", "Cliente o número de préstamo");
        self.loan_search.update(cx, |s, cx| s.set_placeholder(loan_hint, window, cx));
        self.sign_in.email.update(cx, |s, cx| s.set_placeholder(t("you@example.com", "tu@correo.com"), window, cx));
        self.sign_in.code.update(cx, |s, cx| s.set_placeholder(t("6-digit code", "Código de 6 dígitos"), window, cx));
        self.sign_in.name.update(cx, |s, cx| s.set_placeholder(t("Your name", "Tu nombre"), window, cx));
        let selected = CURRENCIES.iter().position(|c| c.code == self.snap.settings.currency_code).map(IndexPath::new);
        self.currency_select.update(cx, |s, cx| {
            s.set_items(currency_choices(), window, cx);
            if let Some(ix) = selected {
                s.set_selected_index(Some(ix), window, cx);
            }
        });
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.today = today();
        if self.refreshed_on != self.today && !self.is_linked() {
            // A new day: installments may have become overdue. (The cloud
            // does this for a linked business.)
            if let Err(e) = self.store.refresh(self.today) {
                log::error!("could not bring late fees up to date: {e:#}");
            }
            self.refreshed_on = self.today;
        }
        match self.store.snapshot() {
            Ok(s) => {
                self.logo = logo_image(&s, self.logo.take());
                self.shown_photo = None;
                self.snap = Rc::new(s);
                self.load_error = None;
            }
            Err(e) => self.load_error = Some(format!("{e:#}")),
        }
        i18n::set(self.snap.settings.language);
        if let Route::Client(id) = self.route
            && self.snap.client(id).is_none()
        {
            self.route = Route::Clients;
        }
        if let Route::Loan(id) = self.route
            && self.snap.loan(id).is_none()
        {
            self.route = Route::Loans;
        }
        cx.notify();
    }

    /// Width available to a screen's content, for layouts that reflow on
    /// narrow windows.
    pub fn content_width(&self, window: &Window) -> f32 {
        frame::content_width(f32::from(window.viewport_size().width))
    }

    /// The active loan the current screen is about, for context-aware
    /// shortcuts: the open loan, or a client's only active loan.
    pub fn context_loan(&self) -> Option<i64> {
        let active = |id: &i64| self.snap.loan(*id).is_some_and(|l| l.status == crate::domain::ledger::ContractStatus::Active);
        match self.route {
            Route::Loan(id) if active(&id) => Some(id),
            Route::Client(cid) => {
                let ids: Vec<i64> = self.snap.loans_for_client(cid).map(|l| l.id).filter(active).collect();
                (ids.len() == 1).then(|| ids[0])
            }
            _ => None,
        }
    }

    /// Opens the record behind a clicked table row. A click that ends a drag
    /// selecting text in the row is left alone so the text can be copied.
    pub fn open_row(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        // The row opens, not a card around it (`kit::Opens`).
        cx.stop_propagation();
        if !gpui_kit::base::TextSelection::selected_text(window, cx).trim().is_empty() {
            return;
        }
        self.navigate(route, window, cx);
    }

    pub fn navigate(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        // Leaving the Overview while arranging asks first when something changed.
        if self.customizing && route != Route::Overview {
            self.leave_arranging(Some(route), window, cx);
            return;
        }
        // Analytics shows the business's totals: admins only.
        let route = if route == Route::Analytics && !self.can(Need::Books) { Route::Overview } else { route };
        // A settings popup belongs to the Settings page; the Team drawer to the page it opened over.
        self.settings_panel = None;
        self.settings_page = None;
        self.crew.drawer = None;
        if route != self.route {
            self.note_route_change(self.route, route, window, cx);
            self.history.push(self.route);
            if self.history.len() > 50 {
                self.history.remove(0);
            }
            self.route = route;
            self.chart_hover = None;
            // A new page: its parts are drawn again, and it starts at the top.
            self.anchors.borrow_mut().clear();
            self.pending_anchor = None;
            self.page_scroll.set_offset(point(px(0.), px(0.)));
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn go_back(&mut self, _: &GoBack, window: &mut Window, cx: &mut Context<Self>) {
        // Back while arranging is Cancel.
        if self.customizing {
            self.leave_arranging(None, window, cx);
            return;
        }
        if let Some(prev) = self.history.pop() {
            self.note_route_change(self.route, prev, window, cx);
            self.route = prev;
            self.crew.drawer = None;
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    /// Message for a failed write, formatted for the user.
    pub fn error_message(&self, e: &anyhow::Error) -> String {
        if let Some(c) = e.downcast_ref::<InsufficientCash>() {
            let amount = self.settings().money().format(c.available);
            return match c.account {
                None => tr!(
                    "Only {amount} is available to lend on that date (capital first, then interest). Add capital in Analytics first.",
                    "Solo hay {amount} disponible para prestar en esa fecha (primero capital, luego interés). Agrega capital en Análisis primero."
                ),
                Some(Account::Capital) => {
                    tr!("Only {amount} of available capital on that date.", "Solo hay {amount} de capital disponible en esa fecha.")
                }
                Some(Account::Interest) => {
                    tr!("Only {amount} of available interest on that date.", "Solo hay {amount} de interés disponible en esa fecha.")
                }
            };
        }
        if let Some(CashShortfall(s)) = e.downcast_ref::<CashShortfall>() {
            let when = self.settings().date_style.format(s.date);
            let balance = self.settings().money().format(s.balance);
            let short = self.settings().money().format(s.balance.abs());
            return match s.account {
                Some(a) => {
                    let account = a.label().to_lowercase();
                    tr!(
                        "This would leave {account} at {balance} on {when}, because that money was already lent, spent or withdrawn. Change or delete that later movement first.",
                        "Esto dejaría el {account} en {balance} el {when}, porque ese dinero ya se prestó, gastó o retiró. Cambia o elimina primero ese movimiento posterior."
                    )
                }
                None => tr!(
                    "There wouldn't be enough money for the loan on {when} ({short} short). Change that loan or add capital first.",
                    "No alcanzaría el dinero para el préstamo del {when} (faltarían {short}). Cambia ese préstamo o agrega capital primero."
                ),
            };
        }
        if let Some(v) = e.downcast_ref::<Invalid>() {
            return v.0.clone();
        }
        log::error!("write failed: {e:#}");
        tr!(
            "Something went wrong and nothing was saved. Try again; if it keeps happening, copy the diagnostics in Settings › Data and backups and send them to us. ({e})",
            "Algo salió mal y no se guardó nada. Inténtalo de nuevo; si sigue pasando, copia el diagnóstico en Ajustes › Datos y copias y envíanoslo. ({e})"
        )
    }

    pub fn notify_success(&self, msg: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
        self.toast(msg.into(), false, window, cx);
    }

    pub fn notify_error(&self, msg: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
        self.toast(msg.into(), true, window, cx);
    }

    /// The messages showing, centered along the bottom of the window.
    fn render_toasts(&self) -> Div {
        let toasts = self.toasts.borrow();
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(space::XL))
            .px(px(space::L))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(space::S))
            .children(toasts.shown.iter().map(|(n, text, error, action)| {
                crate::ui::kit::Toast::new(("toast", *n), text.clone()).error(*error).action(action.clone())
            }))
    }

    /// Shows a message at the bottom of the window for a moment. The same
    /// message again replaces the one showing; at most three show at once.
    fn toast(&self, text: SharedString, error: bool, window: &mut Window, cx: &mut App) {
        self.toast_with(text, error, None, window, cx)
    }

    /// A message with a button (Undo): pressing it runs `run` once and
    /// takes the message away.
    pub fn notify_with_action(
        &self,
        msg: impl Into<SharedString>,
        label: impl Into<SharedString>,
        run: impl Fn(&mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) {
        let list = self.toasts.clone();
        let msg: SharedString = msg.into();
        let key = msg.clone();
        let done = Rc::new(std::cell::Cell::new(false));
        let run: crate::ui::kit::Callback = Rc::new(move |window, cx| {
            if done.replace(true) {
                return;
            }
            list.borrow_mut().shown.retain(|(_, x, ..)| *x != key);
            window.refresh();
            run(window, cx);
        });
        self.toast_with(msg, false, Some((label.into(), run)), window, cx)
    }

    fn toast_with(&self, text: SharedString, error: bool, action: Option<crate::ui::kit::ToastAction>, window: &mut Window, cx: &mut App) {
        let stays = if action.is_some() { crate::ui::kit::Toast::shown_with_action() } else { crate::ui::kit::Toast::shown(error) };
        let n = {
            let mut t = self.toasts.borrow_mut();
            t.next += 1;
            let n = t.next;
            t.shown.retain(|(_, x, ..)| *x != text);
            t.shown.push((n, text, error, action));
            if t.shown.len() > 3 {
                t.shown.remove(0);
            }
            n
        };
        window.refresh();
        let (list, handle) = (self.toasts.clone(), window.window_handle());
        cx.spawn(async move |cx| {
            cx.background_executor().timer(stays).await;
            list.borrow_mut().shown.retain(|(m, ..)| *m != n);
            let _ = handle.update(cx, |_, window, _| window.refresh());
        })
        .detach();
    }

    /// Paints the app in this PC's light, dark or Auto and the colour theme.
    pub(crate) fn apply_theme(&self, cx: &mut App) {
        let s = self.settings();
        theme::apply(s.theme, s.color_theme, cx);
    }

    pub fn update_settings(&mut self, f: impl FnOnce(&mut Settings), window: &mut Window, cx: &mut Context<Self>) {
        let mut s = self.snap.settings.clone();
        let old = s.clone();
        f(&mut s);
        if let Err(e) = self.save_settings(s.clone(), window, cx) {
            let msg = self.error_message(&e);
            self.notify_error(msg, window, cx);
            return;
        }
        // Painted from the new settings: `apply_theme` reads the snapshot,
        // which holds the old ones until `reload` (it painted the choice
        // before, so a pick showed the previous theme).
        if s.theme != old.theme || s.color_theme != old.color_theme {
            theme::apply(s.theme, s.color_theme, cx);
        }
        self.reload(cx);
        if s.language != old.language {
            self.apply_language(window, cx);
        }
    }

    /// Saves settings; a business setting changed on a linked PC also goes to
    /// the cloud. (Theme, charts and the sidebar are this PC's own.)
    pub(crate) fn save_settings(&mut self, s: Settings, window: &mut Window, cx: &mut Context<Self>) -> anyhow::Result<()> {
        if self.is_linked() && crate::sync::change::business_differs(&self.snap.settings, &s) {
            return self.save(crate::sync::change::Change::Settings(Box::new(s)), window, cx).map(|_| ());
        }
        self.store.save_settings(&s)
    }

    /// Saves the name printed on receipts. Empty means the app name.
    pub fn save_receipt_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.receipt_name_input.read(cx).value().trim().to_string();
        if name == self.settings().receipt_name {
            return;
        }
        self.update_settings(|s| s.receipt_name = name.clone(), window, cx);
        if self.settings().receipt_name != name {
            // Refused (too long); show what is saved.
            let current = self.settings().receipt_name.clone();
            self.receipt_name_input.update(cx, |s, cx| s.set_value(current, window, cx));
            return;
        }
        let shown = self.settings().receipt_title();
        self.notify_success(tr!("Receipts will show “{shown}”", "Los recibos mostrarán “{shown}”"), window, cx);
    }

    /// Saves the company address or phone from its field. Empty is allowed:
    /// receipts then leave it out.
    pub fn save_company(&mut self, which: CompanyField, window: &mut Window, cx: &mut Context<Self>) {
        let (input, saved) = match which {
            CompanyField::Address => (&self.company_address_input, self.settings().company_address.clone()),
            CompanyField::Phone => (&self.company_phone_input, self.settings().company_phone.clone()),
        };
        let input = input.clone();
        let value = input.read(cx).value().trim().to_string();
        if value == saved {
            return;
        }
        self.update_settings(
            |s| match which {
                CompanyField::Address => s.company_address = value.clone(),
                CompanyField::Phone => s.company_phone = value.clone(),
            },
            window,
            cx,
        );
        let now = match which {
            CompanyField::Address => self.settings().company_address.clone(),
            CompanyField::Phone => self.settings().company_phone.clone(),
        };
        if now != value {
            // Refused (too long); show what is saved.
            input.update(cx, |s, cx| s.set_value(now, window, cx));
            return;
        }
        let msg = match which {
            CompanyField::Address => t("Company address saved", "Dirección de la empresa guardada"),
            CompanyField::Phone => t("Company phone saved", "Teléfono de la empresa guardado"),
        };
        self.notify_success(msg, window, cx);
    }

    /// Opens a file or folder with Windows, or shows a file in Explorer
    /// (`reveal`). A failure is shown, not only logged.
    pub(crate) fn open_path(&mut self, path: PathBuf, reveal: bool, window: &mut Window, cx: &mut Context<Self>) {
        let rx = if reveal { crate::shell::reveal(&path) } else { crate::shell::open(&path) };
        cx.spawn_in(window, async move |this, cx| {
            if let Err(why) = crate::shell::wait(rx, cx.background_executor().clone()).await {
                let shown = path.display().to_string();
                let _ = this.update_in(cx, |app, window, cx| {
                    app.notify_error(
                        tr!(
                            "Windows couldn't open {shown} ({why}). It is saved there; open it from File Explorer.",
                            "Windows no pudo abrir {shown} ({why}). Está guardado ahí; ábrelo desde el Explorador de archivos."
                        ),
                        window,
                        cx,
                    )
                });
            }
        })
        .detach();
    }

    /// Opens a web page in the person's browser.
    pub(crate) fn browse(&mut self, url: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let rx = crate::shell::browse(url);
        cx.spawn_in(window, async move |this, cx| {
            if let Err(why) = crate::shell::wait(rx, cx.background_executor().clone()).await {
                let _ = this.update_in(cx, |app, window, cx| {
                    app.notify_error(tr!("Windows couldn't open {url} ({why}).", "Windows no pudo abrir {url} ({why})."), window, cx)
                });
            }
        })
        .detach();
    }

    /// Opens the mail app on an email to support, its subject naming the app
    /// and version; with no mail app, copies the address and says so.
    pub(crate) fn email_support(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let subject = format!("{} {} ({}, Windows)", crate::APP_NAME, t("support", "soporte"), env!("CARGO_PKG_VERSION"));
        let rx = crate::shell::mail(crate::SUPPORT_EMAIL, &subject);
        cx.spawn_in(window, async move |this, cx| {
            if crate::shell::wait(rx, cx.background_executor().clone()).await.is_err() {
                let _ = this.update_in(cx, |app, window, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(crate::SUPPORT_EMAIL.to_string()));
                    app.notify_success(
                        t(
                            "No mail app is set up on this PC, so the email address was copied.",
                            "No hay una app de correo en esta PC; se copió el correo.",
                        ),
                        window,
                        cx,
                    )
                });
            }
        })
        .detach();
    }

    // ----- receipts -------------------------------------------------------

    /// Shows a payment's receipt in the receipt window (V2 slice 3).
    pub fn open_receipt(&mut self, payment_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.open_receipt_window(receipt_window::ReceiptKind::Payment(payment_id), window, cx);
    }

    /// Opens the receipt of a collector's payment that waits for an admin
    /// (its cloud id), stamped "Pending confirmation".
    pub fn open_pending_receipt(&mut self, pending_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let lines = self.cloud_copy().and_then(|snap| {
            let p = snap.pending.iter().find(|p| p.id == pending_id)?;
            let loan_id = snap.loans.iter().find(|l| l.id == p.loan_id)?.record_no;
            Some(crate::services::receipt::PendingLines {
                loan_id,
                number: p.record_no,
                paid_on: p.paid_on.0,
                amount: p.amount,
                notes: p.notes.clone(),
                collector: p.collector_name.clone(),
            })
        });
        let Some(lines) = lines else { return };
        self.open_receipt_window(receipt_window::ReceiptKind::Pending(lines), window, cx);
    }

    /// Shows a loan's receipt (what the client received and agreed to) in
    /// the receipt window.
    pub fn open_loan_receipt(&mut self, loan_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.open_receipt_window(receipt_window::ReceiptKind::Loan(loan_id), window, cx);
    }

    // ----- backup ---------------------------------------------------------

    pub fn default_backup_name(&self) -> String {
        format!("{}{}.db", crate::sync::drive::BACKUP_PREFIX, chrono::Local::now().format("%Y-%m-%d-%H%M"))
    }

    // ----- Windows file windows -----------------------------------------
    //
    // Every Open/Save window goes through these so that one that can't open
    // (or opens behind the app) is reported instead of doing nothing.

    /// Starts waiting on a file window for `what`. Returns false, after
    /// telling the user, when another one is already open.
    pub(crate) fn begin_file_dialog(&mut self, what: &'static str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.file_dialog.is_some() {
            log::warn!("file dialog for {what} not opened: one is already open");
            self.notify_error(
                t(
                    "A file window is already open. It may be behind this window: look for it on the taskbar.",
                    "Ya hay una ventana de archivos abierta. Puede estar detrás de esta ventana: búscala en la barra de tareas.",
                ),
                window,
                cx,
            );
            return false;
        }
        log::info!("opening file dialog: {what}");
        self.file_dialog = Some(what);
        true
    }

    /// Ends the wait and returns the chosen path(s), or the reason the window
    /// failed (already logged). `Ok(None)` means it was cancelled.
    pub(crate) fn end_file_dialog<T, E>(&mut self, what: &str, result: Result<anyhow::Result<Option<T>>, E>) -> Result<Option<T>, String> {
        self.file_dialog = None;
        match result {
            Ok(Ok(Some(v))) => Ok(Some(v)),
            Ok(Ok(None)) => {
                log::info!("file dialog for {what} cancelled");
                Ok(None)
            }
            Ok(Err(e)) => {
                log::error!("file dialog for {what} failed: {e:#}");
                Err(format!("{e:#}"))
            }
            Err(_) => {
                log::error!("file dialog for {what} closed without an answer");
                Err(t("the window closed unexpectedly", "la ventana se cerró inesperadamente").to_string())
            }
        }
    }

    /// Shows the Windows Open window for `request` and calls `done` with the
    /// chosen path. A failure is logged and handed to `failed` with the
    /// reason; cancelling calls neither.
    pub(crate) fn pick_path(
        &mut self,
        what: &'static str,
        request: crate::file_picker::Request,
        window: &mut Window,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, PathBuf, &mut Window, &mut Context<Self>) + 'static,
        failed: impl FnOnce(&mut Self, String, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if !self.begin_file_dialog(what, window, cx) {
            return;
        }
        let rx = crate::file_picker::pick(crate::file_picker::owner_of(window), request);
        cx.spawn_in(window, async move |this, cx| {
            let result = crate::file_picker::wait(rx, cx.background_executor().clone()).await;
            let _ = this.update_in(cx, |app, window, cx| match app.end_pick(what, result) {
                Ok(Some(path)) => done(app, path, window, cx),
                Ok(None) => {}
                Err(why) => failed(app, why, window, cx),
            });
        })
        .detach();
    }

    /// `end_file_dialog` for the app's own Open window.
    pub(crate) fn end_pick(&mut self, what: &str, result: crate::file_picker::PickResult) -> Result<Option<PathBuf>, String> {
        self.end_file_dialog(what, Ok::<_, ()>(result.map_err(|e| anyhow::anyhow!(e.0))))
    }

    pub fn backup_now(&mut self, _: &BackupNow, window: &mut Window, cx: &mut Context<Self>) {
        if !self.begin_file_dialog("backup", window, cx) {
            return;
        }
        let dir = self.store.backups_dir();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            log::warn!("could not create the backups folder: {e}");
        }
        let rx = cx.prompt_for_new_path(&dir, Some(&self.default_backup_name()));
        cx.spawn_in(window, async move |this, cx| {
            let result = rx.await;
            let _ = this.update_in(cx, |app, window, cx| match app.end_file_dialog("backup", result) {
                Ok(Some(path)) => app.write_backup(path, window, cx),
                Ok(None) => {}
                Err(why) => {
                    // The Save window couldn't open on this computer: save
                    // the backup where the app keeps them instead.
                    app.backup_to_folder(Some(why), window, cx);
                }
            });
        })
        .detach();
    }

    /// Saves a backup in the app's backups folder without asking where.
    /// `why` explains a Save window that failed.
    pub fn backup_to_folder(&mut self, why: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.store.backups_dir().join(self.default_backup_name());
        if let Some(why) = why {
            let folder = self.store.backups_dir().display().to_string();
            self.notify_error(
                tr!(
                    "The Save window couldn't open ({why}). The backup is being saved in {folder} instead.",
                    "La ventana Guardar no se pudo abrir ({why}). La copia se está guardando en {folder}."
                ),
                window,
                cx,
            );
        }
        self.write_backup(path, window, cx);
    }

    /// The daily copy in the backups folder (the second backup, after
    /// Google Drive): once a day for the business open on this PC, keeping
    /// its newest seven. Called every minute.
    pub(crate) fn maybe_local_backup(&mut self, cx: &mut Context<Self>) {
        /// When the last daily copy of these books was made (RFC 3339).
        const LAST: &str = "auto_backup_at";
        const KEEP: usize = 7;
        if demo::active()
            || self.sign_in.open
            || self.business_gate().is_some()
            || self.local_backup_tried.is_some_and(|t| t.elapsed() < Duration::from_secs(60 * 60))
        {
            return;
        }
        let last = self.store.pref(LAST).ok().flatten().and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok());
        if last.is_some_and(|last| chrono::Local::now().signed_duration_since(last) < chrono::Duration::hours(24)) {
            return;
        }
        self.local_backup_tried = Some(std::time::Instant::now());
        let dir = self.store.backups_dir();
        let books = self.cloud.as_ref().and_then(|c| c.linked.clone()).unwrap_or_else(|| "pc".into());
        let prefix = format!("acervus-daily-{books}-");
        let path = dir.join(format!("{prefix}{}.db", chrono::Local::now().format("%Y-%m-%d-%H%M")));
        let made = std::fs::create_dir_all(&dir).map_err(anyhow::Error::from).and_then(|()| self.store.backup_to(&path));
        match made {
            Ok(()) => {
                let now = chrono::Local::now().to_rfc3339();
                if let Err(e) = self.store.set_pref(LAST, Some(&now)).and_then(|()| self.store.record_backup_time()) {
                    log::warn!("daily backup not recorded: {e:#}");
                }
                let pruned = Store::prune_backups(&dir, &prefix, KEEP);
                log::info!("daily backup written and verified ({pruned} old ones deleted)");
                self.reload(cx);
            }
            Err(e) => log::error!("daily backup failed: {e:#}"),
        }
    }

    pub fn write_backup(&mut self, mut path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        // The Save dialog may drop the suggested extension.
        if path.extension().is_none() {
            path.set_extension("db");
        }
        match self.store.backup_to(&path) {
            Ok(()) => {
                log::info!("backup written and verified");
                if let Err(e) = self.store.record_backup_time() {
                    log::warn!("could not record backup time: {e}");
                }
                let shown = path.display().to_string();
                self.notify_success(tr!("Backup saved and verified: {shown}", "Copia guardada y verificada: {shown}"), window, cx);
                self.reload(cx);
                if self.cloud.is_some() && self.drive_on() {
                    self.drive_backup(false, window, cx);
                }
            }
            Err(e) => {
                log::error!("backup failed: {e:#}");
                let msg = tr!("Backup failed: {e:#}", "La copia falló: {e:#}");
                self.notify_error(msg, window, cx);
            }
        }
    }
}

impl Focusable for VzApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for VzApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        i18n::set(self.snap.settings.language);
        self.begin_frame();
        self.tick_splash();
        crate::ui::components::begin_selectable_frame();
        crate::ui::kit::motion::note_window(window);
        self.settle_pending_anchor(window, cx);
        let p = palette(cx);
        let mut settings_popup = None;
        let content = match self.route {
            Route::Overview => self.render_overview_next(window, cx),
            Route::Clients => self.render_clients_next(window, cx),
            Route::Client(id) => self.render_client_next(id, window, cx),
            Route::Loans => self.render_loans_next(window, cx),
            Route::Loan(id) => self.render_loan_next(id, window, cx),
            Route::Payments => self.render_payments_next(window, cx),
            Route::Calendar => self.render_calendar_next(window, cx),
            // Not for collectors (the cloud refuses them the whole history).
            Route::History if self.is_linked() && self.role() != Some(crate::sync::wire::Role::Collector) => {
                self.render_history_next(window, cx)
            }
            Route::History => self.render_overview_next(window, cx),
            Route::Analytics if self.can(Need::Books) => self.render_portfolio_next(window, cx),
            Route::Money if self.can(Need::Books) => self.render_money_next(window, cx),
            // Portfolio and Money without the books: the Overview.
            Route::Money | Route::Analytics => self.render_overview_next(window, cx),
            Route::Settings => {
                let (page, popup) = self.render_settings(window, cx);
                settings_popup = popup;
                page
            }
        };
        let banner = self.load_error.clone().map(|e| {
            div().px(px(space::XXL)).py(px(space::M)).child(crate::ui::kit::Banner::new(
                crate::ui::kit::BannerTone::Error,
                crate::ui::components::sel(tr!("Your data could not be loaded: {e}", "No se pudieron cargar tus datos: {e}")),
            ))
        });
        div()
            .id("vz-root")
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            // Shortcuts for what the person's role may do.
            .when(self.can(Need::PaymentsRecord), |d| {
                d.on_action(cx.listener(|this, _: &NewPayment, w, cx| {
                    let loan = this.context_loan();
                    this.open_payment_form(loan, w, cx)
                }))
            })
            .when(self.can(Need::ClientsAdd), |d| d.on_action(cx.listener(|this, _: &NewClient, w, cx| this.open_client_form(None, w, cx))))
            .when(self.can(Need::EntriesRecord), |d| {
                d.on_action(cx.listener(|this, _: &NewExpense, w, cx| this.open_entry_form(EntryKind::Expense, None, w, cx)))
            })
            .when(self.can(Need::Loans), |d| {
                d.on_action(cx.listener(|this, _: &NewLoan, w, cx| {
                    let client = match this.route {
                        Route::Client(id) if this.snap.client(id).is_some_and(|c| !c.is_archived()) => Some(id),
                        _ => None,
                    };
                    this.open_loan_form(client, w, cx)
                }))
            })
            .on_action(cx.listener(Self::go_back))
            // Escape goes back from a page inside a settings popup, then
            // closes the popup.
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape" && this.settings_panel.is_some() {
                    if !this.settings_back(cx) {
                        this.close_settings_panel(cx);
                    }
                    cx.stop_propagation();
                } else if e.keystroke.key == "escape" && this.customizing && !gpui_kit::component::WindowExt::has_active_dialog(w, cx) {
                    // Escape is Cancel while arranging.
                    this.leave_arranging(None, w, cx);
                    cx.stop_propagation();
                } else if e.keystroke.key == "escape"
                    && this.tour_at.is_some()
                    && this.route == Route::Overview
                    && !gpui_kit::component::WindowExt::has_active_dialog(w, cx)
                {
                    // Escape skips the quick look (the web's).
                    this.end_tour(false, w, cx);
                    cx.stop_propagation();
                } else if e.keystroke.key == "escape"
                    && (this.setup_ready || (this.setup_must && this.route == Route::Overview))
                    && !gpui_kit::component::WindowExt::has_active_dialog(w, cx)
                {
                    // Escape is "Do it later" on the setup's must-do, and
                    // closes "Your book is ready".
                    if this.setup_ready {
                        this.setup_ready = false;
                        cx.notify();
                    } else {
                        this.setup_do_later(cx);
                    }
                    cx.stop_propagation();
                }
            }))
            .on_action(cx.listener(Self::backup_now))
            .on_action(cx.listener(|this, _: &GoOverview, w, cx| this.navigate(Route::Overview, w, cx)))
            .on_action(cx.listener(|this, _: &GoClients, w, cx| this.navigate(Route::Clients, w, cx)))
            .on_action(cx.listener(|this, _: &GoLoans, w, cx| this.navigate(Route::Loans, w, cx)))
            .on_action(cx.listener(|this, _: &GoPayments, w, cx| this.navigate(Route::Payments, w, cx)))
            .on_action(cx.listener(|this, _: &GoAnalytics, w, cx| this.navigate(Route::Analytics, w, cx)))
            .on_action(cx.listener(|this, _: &GoSettings, w, cx| this.navigate(Route::Settings, w, cx)))
            .on_action(cx.listener(|this, _: &FocusSearch, w, cx| this.open_search(w, cx)))
            .size_full()
            .flex()
            .flex_row()
            .bg(p.ground)
            .text_color(p.text)
            .typeset(theme::text::BODY)
            .map(|d| {
                // The sign-in screen takes the whole window while open.
                if self.sign_in.open {
                    return d.child(self.render_sign_in(window, cx));
                }
                // Signed in with no business open: the welcome takes the window.
                if let Some(gate) = self.business_gate() {
                    return d.child(self.render_gate(gate, window, cx));
                }
                // The frame: the rail, the page and its tools (the web's shell).
                d.child(self.render_frame(content, banner, window, cx))
            })
            // Over everything, the open settings popup.
            .children(settings_popup)
            // Messages over everything, dialogs included; they take no clicks.
            .children(self.render_tour(window, cx).map(|t| deferred(t).with_priority(3)))
            // The setup's must-do and "Your book is ready" (P1-10b): not
            // deferred, so the forms its steps open come over it.
            .children(self.render_setup_layer(window, cx))
            .child(deferred(self.render_toasts()).with_priority(2))
            // The privacy screen, over everything (V2 slice 5).
            .child(self.privacy_watcher())
            .children(self.render_privacy(cx))
            .children(self.motion.splash.as_ref().map(|r| r.element(&self.motion.rail_mark)))
    }
}

/// The isolated demo's books as a linked business's copy, then a client,
/// a payment and an expense saved here that the copy hasn't got (P1-9b's
/// "Pending" captures).
fn demo_pending(store: &mut crate::services::Store, loans: &[i64], today: chrono::NaiveDate) {
    use crate::database::repositories::clients::ClientInput;
    let made = (|| -> anyhow::Result<()> {
        store.demo_as_replica()?;
        store.create_client(&ClientInput { full_name: "Ana Morales".into(), phone: "809-555-0142".into(), ..Default::default() })?;
        store.add_expense(crate::domain::portfolio::Account::Interest, 150_000, today, "Fuel", today)?;
        if !loans.iter().any(|&l| store.record_payment(l, 50_000, 0, today, "", today).is_ok()) {
            anyhow::bail!("no loan took the payment");
        }
        Ok(())
    })();
    if let Err(e) = made {
        log::warn!("demo pending records not made: {e:#}");
    }
}

/// Two made-up changes waiting in the isolated demo's books (a new client
/// and an expense), the first refused when `refused` (P1-9a captures).
fn demo_waiting(store: &mut crate::services::Store, refused: bool) {
    use crate::sync::change::Op;
    let client = Op { mutation: "clients:create", args: serde_json::json!({ "fullName": "Ana Morales" }) };
    let entry = Op { mutation: "money:addEntry", args: serde_json::json!({ "description": "Fuel", "amount": 150_000 }) };
    if let Err(e) = store.demo_outbox(vec![client, entry], refused) {
        log::warn!("demo changes not made: {e:#}");
    }
}

/// Made-up messages for the bell's window in screenshots (debug starts).
fn demo_messages() -> Vec<crate::sync::wire::Message> {
    use crate::sync::wire::{Day, Message};
    let now = chrono::Local::now().timestamp_millis();
    let hour = 3_600_000;
    let msg = |id: &str, kind: &str, who: &[&str], amount: Option<i64>, ago: i64, read: bool| Message {
        id: id.into(),
        kind: kind.into(),
        client_names: who.iter().map(|w| w.to_string()).collect(),
        from_name: "Ana Martis".into(),
        amount,
        due_on: Some(Day(chrono::Local::now().date_naive() + chrono::Days::new(2))),
        reason: (kind == "rejected").then(|| "The amount doesn't match the receipt".into()),
        pending_id: None,
        created_at: now - ago * hour,
        read_at: read.then_some(now),
    };
    vec![
        msg("m1", "due_unassigned", &["Daniel Okafor"], Some(300_000), 1, false),
        msg("m2", "collected", &["Grace Lindqvist"], Some(147_000), 3, false),
        msg("m3", "confirmed", &["Samuel Mensah"], Some(420_000), 26, true),
        msg("m4", "rejected", &["Tomás Herrera"], Some(150_000), 30, true),
        msg("m5", "assigned", &["Priya Raman", "Marta Quiroga"], None, 50, true),
    ]
}

/// A made-up copy of the business from the cloud for Payments › To confirm
/// in screenshots (debug starts confirm-demo, collector-demo,
/// accountant-demo): two collectors' waiting payments on the demo
/// database's clients and loans, and two decided ones, as `role` gets them
/// (a collector only their own, as the cloud sends them).
fn demo_confirm_snapshot(role: crate::sync::wire::Role) -> crate::sync::wire::Snapshot {
    use crate::sync::wire::Role;
    let today = chrono::Local::now().date_naive();
    let day = |ago: u64| (today - chrono::Days::new(ago)).format("%Y-%m-%d").to_string();
    let now = chrono::Local::now().timestamp_millis();
    let client = |no: i64, name: &str| {
        serde_json::json!({ "_id": format!("c{no}"), "recordNo": no, "fullName": name, "phone": "", "email": "", "idNumber": "", "address": "", "notes": "",
            "archivedAt": null, "hasPhoto": false, "createdAt": now, "version": 1 })
    };
    let loan = |no: i64, client: i64| {
        serde_json::json!({ "_id": format!("l{no}"), "recordNo": no, "clientId": format!("c{client}"), "principal": 1_000_000, "rate": 100_000,
            "interestPeriod": "monthly", "frequency": "monthly", "method": "declining", "installments": 4, "scheduleEdited": false, "schedule": [],
            "lateFeeRate": 0, "startDate": day(60), "status": "active", "statusDate": null, "notes": "", "createdAt": now, "version": 1 })
    };
    let pending = |id: &str, no: i64, (l, c): (i64, i64), amount: i64, who: (&str, &str), status: &str, ago: u64| {
        serde_json::json!({ "_id": id, "loanId": format!("l{l}"), "clientId": format!("c{c}"), "recordNo": no, "paidOn": day(ago), "amount": amount,
            "notes": "", "collectedBy": who.0, "collectorName": who.1, "status": status,
            "reason": if status == "rejected" { "The amount doesn't match the receipt" } else { "" },
            "createdAt": now - ago as i64 * 3_600_000, "decidedAt": if status == "waiting" { serde_json::Value::Null } else { serde_json::json!(now - 1_800_000) } })
    };
    let (ana, ramon) = (("u-ana", "Ana Martis"), ("u-ramon", "Ramon Pieters"));
    let pending = vec![
        pending("p1", 901, (2, 2), 300_000, ana, "waiting", 1),
        pending("p2", 902, (5, 5), 147_000, ana, "waiting", 0),
        pending("p3", 903, (3, 3), 250_000, ramon, "waiting", 2),
        pending("p4", 904, (1, 1), 420_000, ana, "confirmed", 3),
        pending("p5", 905, (3, 3), 150_000, ramon, "rejected", 4),
        pending("p6", 906, (1, 1), 95_000, ana, "rejected", 5),
    ];
    let (me, name, key) = match role {
        Role::Collector => (ana.0, ana.1, "collector"),
        Role::Accountant => ("u-demo", "Demo", "accountant"),
        _ => ("u-demo", "Demo", "admin"),
    };
    let pending: Vec<_> = pending.into_iter().filter(|x| role != Role::Collector || x["collectedBy"] == me).collect();
    serde_json::from_value(serde_json::json!({
        "business": { "_id": "b1", "name": "Préstamos Aurora", "timezone": "America/Santo_Domingo" },
        "me": { "userId": me, "role": key, "name": name },
        "today": day(0), "settings": null,
        "clients": [client(1, "Marta Quiroga"), client(2, "Daniel Okafor"), client(3, "Priya Raman"), client(5, "Grace Lindqvist")],
        "loans": [loan(1, 1), loan(2, 2), loan(3, 3), loan(5, 5)],
        "payments": [], "lateFees": [], "capital": [], "entries": [], "statusEvents": [],
        "pending": pending,
        "people": [
            { "userId": "u-demo", "name": "Demo", "role": "admin" },
            { "userId": "u-ana", "name": "Ana Martis", "role": "collector" },
            { "userId": "u-ramon", "name": "Ramon Pieters", "role": "collector" },
        ],
    }))
    .expect("the demo copy matches the cloud's shape")
}

#[cfg(test)]
mod demo_copy_tests {
    use core::prelude::v1::test;

    use crate::sync::wire::Role;

    #[test]
    fn the_made_up_copy_for_screenshots_reads_as_the_clouds() {
        let snap = super::demo_confirm_snapshot(Role::Admin);
        assert_eq!(snap.waiting().count(), 3);
        assert_eq!(snap.pending.len(), 6);
        assert!(snap.has_collectors());
        // A collector gets only their own, as from the cloud.
        let own = super::demo_confirm_snapshot(Role::Collector);
        assert_eq!(own.me.role, Role::Collector);
        assert!(own.pending.iter().all(|p| p.collected_by == own.me.user_id));
        assert_eq!((own.pending.len(), own.waiting().count()), (4, 2));
        assert_eq!(super::demo_confirm_snapshot(Role::Accountant).me.role, Role::Accountant);
    }
}
