//! The cloud inside the app: signing in, following a business, and keeping
//! this PC's copy and the cloud in step (docs/DESKTOP-SYNC-PLAN.md in the PWA
//! repo).
//!
//! The app needs an account (since 2026-11-04): signed out, the sign-in
//! screen takes the window. Signed in, the sync worker runs and the app
//! shows a cloud business: the one this PC opened last, or the only one;
//! with none open, the business welcome (create one, accept an invitation,
//! or choose). The open business has its own database file (a copy of the
//! cloud's books) and every save also goes to the cloud. The books kept on
//! this PC itself are never shown; once per sign-in the app offers to move
//! them into a new cloud business (`sync::import`).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use futures::StreamExt as _;
use futures::channel::oneshot;
use gpui_kit::component::input::InputState;
use gpui_kit::*;

use super::VzApp;
use crate::i18n::t;
use crate::services::{Invalid, Store};
use crate::sync::auth::{self, Endpoints};
use crate::sync::change::{Change, Saved};
use crate::sync::outbox::Outcome;
use crate::sync::replica::{self, Entity as Record};
use crate::sync::vault::{self, Stored};
use crate::sync::wire::{Membership, Need, Role, Snapshot};
use crate::sync::worker::{Config, Event, Worker};
use crate::tr;

/// What signing in with Google asks for on top of signing in: nothing. The
/// Drive permission is asked for when the Owner turns Drive backups on (W9).
const SIGN_IN_SCOPES: &[&str] = &[];

/// The business this PC follows, kept in the PC's own books.
const LINKED: &str = "cloud_business";
/// The PC's own books went to the cloud ("done"), or the person said
/// never to ask ("never"); kept in those books.
const MOVED: &str = "moved_to_cloud";

/// Where the cloud is. Debug builds can point at a local copy of the
/// backend for testing (`ACERVUS_SYNC_CLOUD`, `ACERVUS_SYNC_ORIGIN`).
pub(super) fn endpoints() -> Endpoints {
    if let Some(ep) = super::demo::loopback_endpoints() {
        return ep;
    }
    if cfg!(debug_assertions)
        && let (Ok(cloud), Ok(origin)) = (std::env::var("ACERVUS_SYNC_CLOUD"), std::env::var("ACERVUS_SYNC_ORIGIN"))
    {
        return Endpoints::new(&cloud, &origin);
    }
    Endpoints::production()
}

/// The sign-in form in Settings.
pub(crate) struct SignIn {
    pub(crate) email: Entity<InputState>,
    pub(crate) code: Entity<InputState>,
    /// The name for a new account.
    pub(crate) name: Entity<InputState>,
    /// Making a new account (it asks for a name) rather than signing in.
    pub(crate) creating: bool,
    /// The app needs an account: nothing opens without signing in, and the
    /// screen has no way back.
    pub(crate) required: bool,
    /// The code was sent to this address; the form asks for it.
    pub(crate) code_sent_to: Option<String>,
    pub(crate) busy: bool,
    pub(crate) error: Option<String>,
    /// A Google sign-in is waiting for the browser; setting it stops the wait.
    pub(crate) google: Option<Arc<AtomicBool>>,
    /// The sign-in screen is showing.
    pub(crate) open: bool,
}

impl SignIn {
    pub(crate) fn new(window: &mut Window, cx: &mut App) -> Self {
        Self {
            email: cx.new(|cx| InputState::new(window, cx)),
            code: cx.new(|cx| InputState::new(window, cx)),
            name: cx.new(|cx| InputState::new(window, cx)),
            creating: false,
            required: false,
            code_sent_to: None,
            busy: false,
            error: None,
            google: None,
            open: false,
        }
    }
}

/// What to do once the cloud has a new record and its number.
#[derive(Clone, Copy)]
enum Then {
    PaymentReceipt,
    LoanReceipt,
    /// The record's page is open under the number this PC gave it: show it
    /// under the cloud's number instead.
    Reopen(super::Route),
}

impl Then {
    fn record(self) -> Option<Record> {
        use super::Route;
        match self {
            Then::PaymentReceipt => Some(Record::Payment),
            Then::LoanReceipt | Then::Reopen(Route::Loan(_)) => Some(Record::Loan),
            Then::Reopen(Route::Client(_)) => Some(Record::Client),
            Then::Reopen(_) => None,
        }
    }
}

/// A saved change the app waits on: its operation id until the cloud
/// answers, then the record's cloud id until the copy with it arrives.
struct Waiting {
    op: String,
    remote: Option<String>,
    then: Then,
}

/// An invitation sent to the signed-in person's email, not yet accepted.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PendingInvite {
    pub(crate) invite_id: String,
    pub(crate) business_name: String,
    pub(crate) role: Role,
}

/// What covers the app while signed in with no business open on this PC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gate {
    /// The list of businesses hasn't come yet (or the one business is opening).
    Waiting,
    /// No business yet: create one or accept an invitation.
    Welcome,
    /// Several businesses and none chosen on this PC yet.
    Choose,
}

/// Where the cloud's answer to a sent change was recorded, and whether
/// those books changed.
#[derive(Debug, PartialEq, Eq)]
enum Recorded {
    /// In the books open now.
    Here(bool),
    /// In the books of the business that sent it, no longer the open one.
    Elsewhere(bool),
}

/// An answer the cloud gave that couldn't be written to the books that sent
/// the change (their copy couldn't open, or the write failed). Nothing more
/// is sent from those books until it is written, so the change is never sent
/// twice.
struct Unwritten {
    business: String,
    q: crate::sync::outbox::Queued,
    outcome: Outcome,
}

/// A payment the cloud took: the change's operation id, the business whose
/// books sent it, and the payment's cloud id (a collector's: the waiting
/// one's).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Answered {
    op: String,
    business: String,
    id: String,
}

/// What Undo finds for a change.
#[derive(Debug, PartialEq, Eq)]
enum Lookup {
    /// The cloud took it for the business open now: its cloud id.
    Here(String),
    /// Another business took it; undoing it from here would reach the wrong books.
    Elsewhere,
    /// No answer yet.
    NotYet,
}

fn undo_lookup(answered: &[Answered], op: &str, linked: Option<&str>) -> Lookup {
    match answered.iter().rev().find(|a| a.op == op) {
        Some(a) if linked == Some(a.business.as_str()) => Lookup::Here(a.id.clone()),
        Some(_) => Lookup::Elsewhere,
        None => Lookup::NotYet,
    }
}

/// Records `outcome` for `q`, sent from `sent_for`'s books, in those books
/// and nowhere else: `current` when that business is still the open one
/// (`now`), else its own copy (`books_of`). A copy that can't open leaves
/// the change waiting in it, as it was.
fn record_answer(
    current: &mut Store,
    now: Option<&str>,
    sent_for: &str,
    q: &crate::sync::outbox::Queued,
    outcome: &Outcome,
    books_of: impl FnOnce(&str) -> anyhow::Result<Store>,
) -> anyhow::Result<Recorded> {
    if now == Some(sent_for) {
        return current.outbox_finish(q, outcome).map(Recorded::Here);
    }
    // Every answer is written, "not sent" too: it clears the change's mark
    // there, so it isn't taken for lost later.
    books_of(sent_for)?.outbox_finish(q, outcome).map(Recorded::Elsewhere)
}

/// The worker's answer to a sent change. A reply that never came means the
/// worker stopped, maybe with the change already on its way: a lost answer,
/// never "not sent" (only the worker says that, when it didn't send).
fn arrived(answer: Result<Outcome, futures::channel::oneshot::Canceled>) -> Outcome {
    match answer {
        // Turned away for too many at once (W1): a refusal records nothing in
        // the cloud, so it waits with the same id and goes again at the next
        // chance (the minute's retry, a reconnect, the next save), never
        // right away.
        Ok(Outcome::Refused(e)) if e["code"] == "rate_limited" => Outcome::NotSent,
        Ok(outcome) => outcome,
        Err(_) => Outcome::NoAnswer,
    }
}

/// What a new list of businesses means for this PC. A removal is worked
/// out before anything opens, so being removed from the open business never
/// leaves the app on "Getting your businesses…".
#[derive(Debug, Default, PartialEq, Eq)]
struct ListStep {
    /// The open business isn't in the list any more.
    gone: bool,
    /// The business that opens by itself: the only one left.
    open: Option<String>,
    /// No business at all: the welcome asks for invitations.
    invites: bool,
}

/// The businesses in `list` this PC may open: not the ones the cloud said
/// this person no longer belongs to (`refused`).
fn usable<'a>(list: &'a [Membership], refused: &'a [String]) -> impl Iterator<Item = &'a Membership> {
    list.iter().filter(|b| !refused.contains(&b.business_id))
}

/// `linked`: the business open on this PC; `refused`: those the cloud said
/// this person no longer belongs to, which never open by themselves again.
fn list_step(linked: Option<&str>, refused: &[String], list: &[Membership]) -> ListStep {
    // An empty list can also mean the sign-in didn't reach the cloud, so
    // only a list without this business counts.
    let gone = linked.is_some_and(|id| !list.is_empty() && !list.iter().any(|b| b.business_id == id));
    if linked.is_some() && !gone {
        return ListStep::default();
    }
    let mut left = usable(list, refused);
    match (left.next(), left.next()) {
        (Some(b), None) => ListStep { gone, open: Some(b.business_id.clone()), invites: false },
        (None, _) => ListStep { gone, open: None, invites: true },
        _ => ListStep { gone, open: None, invites: false },
    }
}

/// What covers the app with no business open, from the list so far.
fn gate_for(list: Option<&[Membership]>, refused: &[String]) -> Gate {
    let Some(list) = list else { return Gate::Waiting };
    match usable(list, refused).count() {
        0 => Gate::Welcome,
        1 => Gate::Waiting,
        _ => Gate::Choose,
    }
}

/// The signed-in link to the cloud.
pub(crate) struct Cloud {
    pub(crate) endpoints: Endpoints,
    pub(crate) email: String,
    worker: Worker,
    pub(crate) online: bool,
    /// The businesses the person belongs to, once the cloud has said.
    pub(crate) businesses: Option<Vec<Membership>>,
    /// The business this PC follows, if any.
    pub(crate) linked: Option<String>,
    /// Businesses the cloud said this person no longer belongs to: they never
    /// open by themselves again while the list still names them.
    refused: Vec<String>,
    /// The last copy of the linked business's books.
    last: Option<Box<Snapshot>>,
    sending: bool,
    /// The operation id of the change saved last (none when it wasn't sent
    /// to the cloud), for its receipt and page.
    last_op: Option<String>,
    pub(crate) update_required: Option<String>,
    /// Receipts and pages waiting for the cloud's number.
    waiting: Vec<Waiting>,
    /// The bell: this person's messages in the linked business.
    pub(crate) messages: Vec<crate::sync::wire::Message>,
    /// The business's messages have arrived once since it opened: from then
    /// on more unread ones ring the bell (never at launch; P1-8b 5A).
    messages_known: bool,
    /// How many times the bell rang; each ring plays its swing once.
    pub(crate) bell_rings: u32,
    /// When the linked business's copy last came from the cloud (Settings ›
    /// Data's "Last sync", P1-9a 3A).
    pub(crate) synced_at: Option<chrono::DateTime<chrono::Local>>,
    /// The cloud accepted a change for the linked business while changes
    /// waited: only then does the banner say they reached the server.
    pub(crate) accepted_here: bool,
    /// The Team section's list (`team:list`).
    pub(crate) team: Vec<crate::sync::wire::TeamMember>,
    /// Backups to Google Drive.
    pub(crate) drive: super::drive::Drive,
    /// Invitations waiting for this person, once asked (welcome screen).
    pub(crate) invites: Option<Vec<PendingInvite>>,
    /// An invitation being accepted.
    pub(crate) accepting: Option<String>,
    /// Moving this PC's own books to the cloud was offered this sign-in.
    move_offered: bool,
    /// Payments the cloud took lately, for Undo (newest last).
    answered: Vec<Answered>,
    /// Answers not yet written to the books that sent the change.
    unwritten: Vec<Unwritten>,
    _events: Task<()>,
}

impl Cloud {
    /// A made-up copy of the business for debug-start screenshots only (the
    /// starts run in debug builds); this copy is never applied to the books.
    /// Only in the isolated demo mode: never over a real business's books.
    pub(crate) fn show_demo_copy(&mut self, snap: Snapshot) {
        if super::demo::active() {
            self.last = Some(Box::new(snap));
        }
    }
}

/// What the sidebar and Settings show about the link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncStatus {
    /// Signed in, no business chosen on this PC yet.
    NotLinked,
    Synced,
    Sending(usize),
    /// Offline; `n` changes wait to be sent.
    Offline(usize),
    /// Changes the cloud refused or may not have received.
    NeedsReview(usize),
    UpdateRequired,
}

impl SyncStatus {
    /// Changes wait to be sent, going now or kept while offline.
    pub(crate) fn waiting(self) -> bool {
        matches!(self, SyncStatus::Sending(n) | SyncStatus::Offline(n) if n > 0)
    }
}

impl VzApp {
    /// Starts syncing at launch when this PC has a remembered sign-in.
    pub(crate) fn resume_cloud(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ep = endpoints();
        let Some(stored) = vault::load(&ep.cloud) else { return };
        let linked = self.store.pref(LINKED).ok().flatten();
        self.start_cloud(ep, stored, linked, window, cx);
    }

    fn start_cloud(&mut self, ep: Endpoints, stored: Stored, linked: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let config = Config { endpoints: ep.clone(), client_version: crate::sync::CLIENT_VERSION.into() };
        let email = stored.email.clone();
        #[cfg(not(test))]
        let started = Worker::start(config, stored);
        // Tests never reach a cloud, and a sync thread would upset the test window.
        #[cfg(test)]
        let started = {
            let _ = (config, stored);
            std::io::Result::Ok(Worker::offline())
        };
        let (worker, mut rx) = match started {
            Ok(w) => w,
            Err(e) => {
                log::error!("sync could not start: {e}");
                return;
            }
        };
        let events = cx.spawn_in(window, async move |this, cx| {
            while let Some(ev) = rx.next().await {
                if this.update_in(cx, |app, window, cx| app.on_cloud_event(ev, window, cx)).is_err() {
                    break;
                }
            }
        });
        self.cloud = Some(Cloud {
            endpoints: ep,
            email,
            worker,
            online: false,
            businesses: None,
            linked: None,
            refused: Vec::new(),
            last: None,
            sending: false,
            last_op: None,
            update_required: None,
            waiting: Vec::new(),
            messages: Vec::new(),
            messages_known: false,
            bell_rings: 0,
            synced_at: None,
            accepted_here: false,
            team: Vec::new(),
            drive: Default::default(),
            invites: None,
            accepting: None,
            move_offered: false,
            answered: Vec::new(),
            unwritten: Vec::new(),
            _events: events,
        });
        if let Some(id) = linked {
            self.link_business(&id, window, cx);
        }
    }

    /// The last copy of the linked business from the cloud (collectors, the
    /// payments waiting for an admin), once it has arrived.
    pub(crate) fn cloud_copy(&self) -> Option<&Snapshot> {
        self.cloud.as_ref().filter(|c| c.linked.is_some())?.last.as_deref()
    }

    /// The bell's messages, newest first.
    pub(crate) fn messages(&self) -> &[crate::sync::wire::Message] {
        self.cloud.as_ref().filter(|c| c.linked.is_some()).map_or(&[], |c| c.messages.as_slice())
    }

    /// Marks the bell's messages as read (in the cloud too).
    pub(crate) fn read_messages(&mut self) {
        let Some(c) = self.cloud.as_mut() else { return };
        let Some(id) = c.linked.clone() else { return };
        if c.messages.iter().all(|m| m.read_at.is_some()) {
            return;
        }
        drop(c.worker.call("messages:markRead", serde_json::json!({ "businessId": id })));
    }

    /// True when this PC follows a business in the cloud.
    /// What covers the app instead of the books: signed in, but no business
    /// open on this PC. Never the PC's own books (the app needs a business).
    pub(crate) fn business_gate(&self) -> Option<Gate> {
        let c = self.cloud.as_ref()?;
        if c.linked.is_some() || !self.sign_in.required {
            return None;
        }
        Some(gate_for(c.businesses.as_deref(), &c.refused))
    }

    /// The first screen has what it needs (the launch splash opens then): a
    /// business's books on this PC or its first copy from the cloud, or the
    /// business welcome. The list of businesses is the only wait; books kept
    /// on this PC open at once, online or not.
    pub(crate) fn ready_to_show(&self) -> bool {
        if self.business_gate() == Some(Gate::Waiting) {
            return false;
        }
        match self.cloud.as_ref().filter(|c| c.linked.is_some()) {
            Some(c) => c.last.is_some() || self.store.cloud_link().ok().flatten().is_some(),
            None => true,
        }
    }

    /// Debug builds: signed in as a made-up person with these businesses
    /// and invitations, for screenshots of the business welcome. The
    /// sign-in goes nowhere (a closed local port).
    pub(crate) fn demo_gate(
        &mut self,
        businesses: Vec<Membership>,
        invites: Vec<PendingInvite>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ep = Endpoints::new("http://127.0.0.1:9", "http://127.0.0.1:9");
        let stored = Stored { email: "demo@example.com".into(), session: auth::Session::from_stored("demo".into()) };
        self.start_cloud(ep, stored, None, window, cx);
        self.sign_in.required = true;
        if let Some(c) = &mut self.cloud {
            c.online = true;
            c.businesses = Some(businesses);
            c.invites = Some(invites);
        }
    }

    /// Once per sign-in: offers to move books kept only on this PC into a
    /// new cloud business, unless they were moved, the person said never,
    /// or they are linked to a cloud business already (Q15).
    fn offer_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = &mut self.cloud else { return };
        if c.move_offered || !self.sign_in.required {
            return;
        }
        c.move_offered = true;
        let answered = self.local_books().ok().and_then(|s| s.pref(MOVED).ok().flatten()).is_some();
        let unlinked = matches!(crate::sync::replica::file_link(&self.local_path), Ok(None));
        if !answered && unlinked && crate::sync::import::has_records(&self.local_path) {
            self.open_move_books(window, cx);
        }
    }

    /// The books on this PC are a cloud business now: it opens, the books
    /// here are marked as moved, and their ID photos and logo follow.
    pub(crate) fn books_moved(
        &mut self,
        business: &str,
        client_ids: &serde_json::Value,
        moved: crate::sync::import::Prepared,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use base64::Engine as _;
        if let Err(e) = self.local_books().and_then(|mut s| s.set_pref(MOVED, Some("done"))) {
            log::warn!("moved books not marked: {e:#}");
        }
        self.link_business(business, window, cx);
        self.notify_success(
            t("Your books are in the cloud now, as a new business.", "Tus registros ya están en la nube, como un negocio nuevo."),
            window,
            cx,
        );
        let file = |mime: &str, bytes: &[u8]| serde_json::json!({ "contentType": mime, "data": base64::engine::general_purpose::STANDARD.encode(bytes) });
        let mut sent = Vec::new();
        for (no, mime, bytes) in &moved.photos {
            let Some(id) = client_ids.get(no.to_string()).and_then(|v| v.as_str()) else { continue };
            let args = serde_json::json!({ "businessId": business, "clientId": id, "upload": file(mime, bytes) });
            sent.extend(self.cloud_call("clients:setPhoto", args));
        }
        if let Some((mime, bytes)) = &moved.logo {
            sent.extend(self.cloud_call("settings:setLogo", serde_json::json!({ "businessId": business, "upload": file(mime, bytes) })));
        }
        cx.spawn(async move |_, _| {
            for answer in sent {
                let outcome = answer.await.unwrap_or(Outcome::NoAnswer);
                if !matches!(outcome, Outcome::Accepted(_)) {
                    log::warn!("a moved photo or logo wasn't sent: {}", crate::sync::refusal::code_only(&outcome));
                }
            }
        })
        .detach();
    }

    /// Never offer to move this PC's books again.
    pub(crate) fn never_move_books(&mut self) {
        if let Err(e) = self.local_books().and_then(|mut s| s.set_pref(MOVED, Some("never"))) {
            log::warn!("\"never move\" not kept: {e:#}");
        }
    }

    /// Asks the cloud for invitations sent to this person's email.
    pub(crate) fn load_invites(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(answer) = self.cloud_query("invites:pending", serde_json::json!({})) else { return };
        cx.spawn_in(window, async move |this, cx| {
            let outcome = answer.await.unwrap_or(Outcome::NoAnswer);
            let _ = this.update(cx, |app, cx| {
                if let (Outcome::Accepted(v), Some(c)) = (outcome, &mut app.cloud) {
                    c.invites = Some(serde_json::from_value(v).unwrap_or_default());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Accepts an invitation and opens its business on this PC.
    pub(crate) fn accept_invite(&mut self, invite_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(answer) = self.cloud_call("invites:acceptPending", serde_json::json!({ "inviteId": invite_id })) else { return };
        if let Some(c) = &mut self.cloud {
            c.accepting = Some(invite_id);
        }
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let outcome = answer.await.unwrap_or(Outcome::NoAnswer);
            let _ = this.update_in(cx, |app, window, cx| {
                if let Some(c) = &mut app.cloud {
                    c.accepting = None;
                }
                match &outcome {
                    Outcome::Accepted(id) => {
                        let id = id.as_str().unwrap_or_default().to_string();
                        app.link_business(&id, window, cx);
                    }
                    _ => {
                        let why = app.call_failed(&outcome);
                        app.notify_error(why, window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn is_linked(&self) -> bool {
        self.cloud.as_ref().is_some_and(|c| c.linked.is_some())
    }

    /// The person's role in the business this PC follows; `None` on this
    /// PC's own books, where everything is allowed.
    pub(crate) fn role(&self) -> Option<Role> {
        let c = self.cloud.as_ref().filter(|c| c.linked.is_some())?;
        match &c.last {
            Some(snap) => Some(snap.me.role),
            // Before the first copy arrives: the role kept with the books, else
            // the role that sees least (no business totals, Portfolio or
            // Reports) until the cloud says otherwise.
            None => Some(self.store.cloud_link().ok().flatten().map_or(Role::Collector, |l| l.role)),
        }
    }

    /// Whether the person may make changes that need `need`. Screens hide
    /// what it doesn't allow (the cloud refuses it anyway).
    pub(crate) fn can(&self, need: Need) -> bool {
        self.role().is_none_or(|r| r.allows(need))
    }

    /// The sync status as the database has it now (see `sync_status`).
    pub(crate) fn read_sync_status(&self) -> Option<SyncStatus> {
        let c = self.cloud.as_ref()?;
        if c.update_required.is_some() {
            return Some(SyncStatus::UpdateRequired);
        }
        if c.linked.is_none() {
            return Some(SyncStatus::NotLinked);
        }
        let refused = self.store.outbox_refused().map(|r| r.len()).unwrap_or(0);
        if refused > 0 {
            return Some(SyncStatus::NeedsReview(refused));
        }
        let waiting = self.store.outbox_waiting().map(|w| w.len()).unwrap_or(0);
        Some(match (c.online, waiting) {
            (false, n) => SyncStatus::Offline(n),
            (true, 0) => SyncStatus::Synced,
            (true, n) => SyncStatus::Sending(n),
        })
    }

    // ----- signing in -----------------------------------------------------

    pub(crate) fn send_sign_in_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sign_in.creating && self.sign_in.name.read(cx).value().trim().is_empty() {
            self.sign_in.error = Some(t("Enter your name", "Escribe tu nombre").into());
            cx.notify();
            return;
        }
        let email = self.sign_in.email.read(cx).value().trim().to_string();
        if !email.contains('@') {
            self.sign_in.error = Some(t("Enter your email address", "Escribe tu correo").into());
            cx.notify();
            return;
        }
        self.sign_in.busy = true;
        self.sign_in.error = None;
        cx.notify();
        let ep = endpoints();
        let sending = email.clone();
        let task = cx.background_spawn(async move { auth::send_code(&ep, &sending) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.sign_in.busy = false;
                match result {
                    Ok(()) => {
                        app.sign_in.code_sent_to = Some(email);
                        app.sign_in.code.update(cx, |s, cx| {
                            s.set_value("", window, cx);
                            s.focus(window, cx);
                        });
                    }
                    Err(e) => app.sign_in.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn finish_sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(email) = self.sign_in.code_sent_to.clone() else { return };
        let code: String = self.sign_in.code.read(cx).value().chars().filter(char::is_ascii_digit).collect();
        if code.len() != 6 {
            self.sign_in.error = Some(t("Enter the 6-digit code from the email", "Escribe el código de 6 dígitos del correo").into());
            cx.notify();
            return;
        }
        self.sign_in.busy = true;
        self.sign_in.error = None;
        cx.notify();
        let ep = endpoints();
        let (e2, ep2) = (email.clone(), ep.clone());
        let name = self.sign_in.creating.then(|| self.sign_in.name.read(cx).value().trim().to_string());
        let task = cx.background_spawn(async move { auth::sign_in(&ep2, &e2, &code, name.as_deref()) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.sign_in.busy = false;
                match result {
                    Ok(session) => {
                        let stored = Stored { email, session };
                        if let Err(e) = vault::save(&ep.cloud, &stored) {
                            log::warn!("sign-in not remembered: {e}");
                        }
                        app.sign_in.code_sent_to = None;
                        let linked = app.store.pref(LINKED).ok().flatten();
                        app.start_cloud(ep, stored, linked, window, cx);
                        app.signed_in(window, cx);
                    }
                    Err(e) => app.sign_in.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Signs in with Google in the person's browser; the app waits until the
    /// browser comes back (or the person cancels).
    pub(crate) fn sign_in_with_google(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sign_in.google.is_some() {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.sign_in.google = Some(stop.clone());
        self.sign_in.error = None;
        cx.notify();
        let ep = endpoints();
        let dark = crate::ui::theme::palette(cx).dark;
        cx.spawn_in(window, async move |this, cx| {
            let (tx, rx) = futures::channel::oneshot::channel();
            let (ep2, stop2) = (ep.clone(), stop.clone());
            // The wait can take minutes, so it gets its own thread rather than
            // one of the app's shared ones.
            let spawned = std::thread::Builder::new().name("google-sign-in".into()).spawn(move || {
                let result = auth::start_google(&ep2, SIGN_IN_SCOPES).and_then(|g| {
                    let opened = crate::shell::browse(&g.url).recv().unwrap_or_else(|_| Err("stopped".into()));
                    if let Err(why) = opened {
                        log::warn!("browser not opened: {why}");
                        return Err(auth::AuthError::Refused(t("The browser could not be opened", "No se pudo abrir el navegador").into()));
                    }
                    auth::finish_google(&ep2, g, &stop2, dark).and_then(|done| match done {
                        auth::GoogleDone::SignedIn(email, session) => Ok((email, session)),
                        auth::GoogleDone::Linked => Err(auth::AuthError::GoogleNotFinished),
                    })
                });
                let _ = tx.send(result);
            });
            let result = match spawned {
                Ok(_) => rx.await.unwrap_or(Err(auth::AuthError::GoogleNotFinished)),
                Err(e) => Err(auth::AuthError::Refused(e.to_string())),
            };
            let _ = this.update_in(cx, |app, window, cx| {
                // Cancelled: this attempt's result no longer matters.
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                // Back from the browser: the app comes to the front.
                window.activate_window();
                app.sign_in.google = None;
                match result {
                    Ok((email, session)) => {
                        let stored = Stored { email, session };
                        if let Err(e) = vault::save(&ep.cloud, &stored) {
                            log::warn!("sign-in not remembered: {e}");
                        }
                        app.sign_in.code_sent_to = None;
                        let linked = app.store.pref(LINKED).ok().flatten();
                        app.start_cloud(ep, stored, linked, window, cx);
                        app.signed_in(window, cx);
                    }
                    Err(e) => app.sign_in.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Stops waiting for a Google sign-in.
    pub(crate) fn cancel_google(&mut self, cx: &mut Context<Self>) {
        if let Some(stop) = self.sign_in.google.take() {
            stop.store(true, Ordering::Relaxed);
        }
        cx.notify();
    }

    /// Shows the sign-in screen.
    pub(crate) fn open_sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.cloud.is_some() {
            return;
        }
        self.sign_in.open = true;
        self.sign_in.error = None;
        self.sign_in.email.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    /// Leaves the sign-in screen; a Google sign-in still waiting is stopped.
    pub(crate) fn close_sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sign_in.required {
            return;
        }
        self.cancel_google(cx);
        self.sign_in.open = false;
        self.sign_in.busy = false;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// After signing in: the launch splash, then the business this PC
    /// followed before (or the welcome while there's none yet).
    fn signed_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sign_in.open = false;
        self.sign_in.creating = false;
        self.navigate(super::Route::Overview, window, cx);
        self.play_splash(cx);
        window.focus(&self.focus, cx);
    }

    /// Switches between signing in and making a new account.
    pub(crate) fn set_creating(&mut self, creating: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.sign_in.creating = creating;
        self.sign_in.code_sent_to = None;
        self.sign_in.error = None;
        let field = if creating { &self.sign_in.name } else { &self.sign_in.email };
        field.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    /// Back to the email step (wrong address, or no code arrived).
    pub(crate) fn restart_sign_in(&mut self, cx: &mut Context<Self>) {
        self.sign_in.code_sent_to = None;
        self.sign_in.error = None;
        cx.notify();
    }

    /// Signs out on this PC: the session and the ID photos kept here are
    /// deleted, and the app goes back to the books kept on this PC. Changes
    /// not yet sent stay in the linked copy for next time.
    pub(crate) fn sign_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cloud) = self.cloud.take() else { return };
        // Nothing of the team stays open for the next person.
        self.crew.drawer = None;
        self.crew.open = None;
        // The next person's account answers afresh (the web remounts its sync).
        self.palette_sync = Default::default();
        self.midnight_note_due = None;
        if let Some(stored) = vault::load(&cloud.endpoints.cloud) {
            let ep = cloud.endpoints.clone();
            cx.background_spawn(async move { auth::sign_out(&ep, &stored.session) }).detach();
        }
        vault::forget(&cloud.endpoints.cloud);
        if cloud.linked.is_some() {
            if let Err(e) = self.store.forget_cloud_photos() {
                log::error!("photos not deleted on sign-out: {e:#}");
            }
            self.use_local_books(false, window, cx);
        }
        if self.sign_in.required {
            // Straight back to the sign-in screen.
            self.sign_in.open = true;
            self.sign_in.code_sent_to = None;
            self.sign_in.error = None;
            self.sign_in.email.update(cx, |s, cx| s.focus(window, cx));
        } else {
            self.notify_success(t("Signed out on this PC", "Sesión cerrada en esta PC"), window, cx);
        }
        cx.notify();
    }

    // ----- choosing a business ---------------------------------------------

    /// Switches this PC to a business's copy of the books.
    pub(crate) fn link_business(&mut self, business_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Another business has another team.
        self.crew.drawer = None;
        self.crew.open = None;
        let opened = replica::path_for(business_id).and_then(Store::open);
        let store = match opened {
            Ok(s) => s,
            Err(e) => {
                let msg = tr!("Couldn't open this business's copy: {e:#}", "No se pudo abrir la copia de este negocio: {e:#}");
                self.notify_error(msg, window, cx);
                return;
            }
        };
        if let Err(e) = self.local_books().and_then(|mut s| s.set_pref(LINKED, Some(business_id))) {
            log::warn!("linked business not remembered: {e:#}");
        }
        self.swap_store(store, window, cx);
        if let Some(c) = &mut self.cloud {
            c.refused.retain(|r| r != business_id);
            c.linked = Some(business_id.to_string());
            c.last = None;
            c.messages.clear();
            c.messages_known = false;
            c.bell_rings = 0;
            c.synced_at = None;
            c.accepted_here = false;
            c.team.clear();
            c.worker.open(business_id);
        }
        self.pump(window, cx);
        // Offline, it asks when the cloud comes back.
        self.load_overview(window, cx);
    }

    /// Sends a call about businesses themselves (creating or deleting one);
    /// None when not signed in.
    pub(crate) fn cloud_call(&self, mutation: &'static str, args: serde_json::Value) -> Option<oneshot::Receiver<Outcome>> {
        self.cloud.as_ref().map(|c| c.worker.call(mutation, args))
    }

    /// Reads a query once; None when not signed in.
    pub(crate) fn cloud_query(&self, name: &'static str, args: serde_json::Value) -> Option<oneshot::Receiver<Outcome>> {
        self.cloud.as_ref().map(|c| c.worker.query(name, args))
    }

    /// Runs an action; None when not signed in.
    pub(crate) fn cloud_action(&self, name: &'static str, args: serde_json::Value) -> Option<oneshot::Receiver<Outcome>> {
        self.cloud.as_ref().map(|c| c.worker.action(name, args))
    }

    /// What the person needs to know when a call about businesses failed.
    pub(crate) fn call_failed(&self, outcome: &Outcome) -> String {
        match outcome {
            Outcome::Refused(e) => crate::sync::refusal::describe(e, self.settings()),
            _ => t(
                "No connection to the cloud. Try again when you're online.",
                "No hay conexión con la nube. Inténtalo de nuevo cuando estés en línea.",
            )
            .to_string(),
        }
    }

    /// After a business was deleted from this PC: back to the books kept
    /// here if it was the one shown.
    pub(crate) fn business_deleted(&mut self, business_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.cloud.as_ref().is_some_and(|c| c.linked.as_deref() == Some(business_id)) {
            self.use_local_books(true, window, cx);
        }
        if let Some(c) = &mut self.cloud
            && let Some(list) = &mut c.businesses
        {
            list.retain(|b| b.business_id != business_id);
        }
        self.notify_success(t("Business deleted", "Negocio eliminado"), window, cx);
    }

    /// The time zone for a new business: the open one's, else the first
    /// the person belongs to.
    pub(crate) fn new_business_timezone(&self) -> String {
        let c = self.cloud.as_ref();
        c.and_then(|c| c.last.as_ref().map(|s| s.business.timezone.clone()))
            .or_else(|| c.and_then(|c| c.businesses.as_ref()?.first().map(|b| b.timezone.clone())))
            .unwrap_or_else(|| "America/Santo_Domingo".into())
    }

    /// Stops following the cloud on this PC and shows the books kept here.
    /// `forget`: also stop opening the business at the next launch.
    pub(crate) fn use_local_books(&mut self, forget: bool, window: &mut Window, cx: &mut Context<Self>) {
        // Even when the books here can't open, this PC stops following the
        // business: nothing more is sent for it, and its waiting changes
        // stay in its own books.
        if let Some(c) = &mut self.cloud {
            c.linked = None;
            c.last = None;
            c.messages.clear();
            c.messages_known = false;
            c.bell_rings = 0;
            c.synced_at = None;
            c.accepted_here = false;
            c.team.clear();
        }
        let mut local = match self.local_books() {
            Ok(s) => s,
            Err(e) => {
                let msg = tr!("Couldn't open the books on this PC: {e:#}", "No se pudieron abrir los registros de esta PC: {e:#}");
                self.notify_error(msg, window, cx);
                return;
            }
        };
        if forget && let Err(e) = local.set_pref(LINKED, None) {
            log::warn!("linked business not forgotten: {e:#}");
        }
        self.swap_store(local, window, cx);
    }

    /// The books kept on this PC (the database the app opened at launch).
    fn local_books(&self) -> anyhow::Result<Store> {
        Store::open(self.local_path.clone())
    }

    fn swap_store(&mut self, store: Store, window: &mut Window, cx: &mut Context<Self>) {
        let look = self.settings().clone();
        // A note being typed belongs to the books that were open.
        self.keep_typed_note(true, window, cx);
        self.note = None;
        self.store = store;
        // Arranging belonged to the books that were open, Add a card too.
        self.close_library(window, cx);
        self.overview_draft = None;
        self.customizing = false;
        self.history.clear();
        self.route = super::Route::Overview;
        self.reload(cx);
        self.carry_look(&look, cx);
        self.reset_setting_inputs(window, cx);
        self.apply_theme(cx);
    }

    /// The look is this PC's (and the colour theme the person's), not a
    /// business's: every business's copy keeps its own settings, so the one
    /// just opened takes light, dark or Auto, the colour theme and the
    /// Midnight note from the one before.
    fn carry_look(&mut self, from: &crate::services::settings::Settings, cx: &mut Context<Self>) {
        let mut s = self.snap.settings.clone();
        s.carry_look(from);
        if s == self.snap.settings {
            return;
        }
        // This PC's own settings: kept here, never sent as the business's.
        match self.store.save_settings(&s) {
            Ok(()) => self.reload(cx),
            Err(e) => log::warn!("the look wasn't kept for this business's copy: {e:#}"),
        }
    }

    // ----- saving -----------------------------------------------------------

    /// Saves a change: here at once and, when this PC follows a business,
    /// for the cloud too. Offline, only the changes the cloud takes later can
    /// be saved (new clients, payments, expenses and income).
    pub(crate) fn save(&mut self, change: Change, window: &mut Window, cx: &mut Context<Self>) -> anyhow::Result<Saved> {
        if let Some(c) = &self.cloud
            && c.linked.is_some()
        {
            if c.update_required.is_some() {
                return Err(Invalid(
                    t("Update the app to save changes to the cloud.", "Actualiza la app para guardar cambios en la nube.").into(),
                )
                .into());
            }
            if !c.online && !change.works_offline() {
                return Err(Invalid(
                    t(
                        "This change needs a connection to the cloud. New clients, payments, expenses and income can be saved offline.",
                        "Este cambio necesita conexión con la nube. Sin conexión puedes guardar clientes nuevos, pagos, gastos e ingresos.",
                    )
                    .into(),
                )
                .into());
            }
        }
        if !self.can(change.need()) {
            return Err(Invalid(crate::sync::refusal::forbidden().into()).into());
        }
        let (saved, queued) = self.store.save(&change, self.today)?;
        if let Some(c) = &mut self.cloud {
            c.last_op = queued.as_ref().map(|q| q.op_id.clone());
        }
        if queued.is_some() {
            self.pump(window, cx);
        }
        Ok(saved)
    }

    /// The operation id of the change saved last, when it went to the cloud.
    pub(crate) fn last_op(&self) -> Option<String> {
        self.cloud.as_ref().and_then(|c| c.last_op.clone())
    }

    /// Undo for a payment just saved (2026-11-10; the web does the same),
    /// found by the change's operation id, never by this PC's number for it
    /// (the cloud's copy can renumber payments). Not sent yet, it leaves this
    /// PC. Sent, an admin's is deleted by its cloud id; a collector's is taken
    /// back while it waits, within 10 minutes (`payments:withdraw`).
    pub(crate) fn undo_payment(&mut self, op: String, local: Option<i64>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = &self.cloud else { return };
        let (sending, business, has_copy) = (c.sending, c.linked.clone(), c.last.is_some());
        let answer = match undo_lookup(&c.answered, &op, business.as_deref()) {
            Lookup::Here(id) => Some(id),
            Lookup::NotYet => None,
            Lookup::Elsewhere => {
                self.notify_error(
                    t(
                        "This payment was recorded in another business. Open that business to undo it.",
                        "Este pago se registró en otro negocio. Abre ese negocio para deshacerlo.",
                    ),
                    window,
                    cx,
                );
                return;
            }
        };
        let reason = t("Undone right after recording it", "Deshecho justo después de registrarlo").to_string();
        // Not on its way right now, so it can't reach the cloud after this.
        if answer.is_none() && !sending {
            match self.store.outbox_drop_unsent(&op) {
                Ok(true) => {
                    if let Some(c) = &mut self.cloud {
                        c.waiting.retain(|w| w.op != op);
                    }
                    if has_copy {
                        // The cloud's copy, without the change.
                        self.apply_last(window, cx);
                    } else if let Some(id) = local
                        && let Err(e) = self.store.delete_payment(id, &reason, self.today)
                    {
                        log::warn!("undo: payment not removed here: {}", crate::services::error_kind(&e));
                    }
                    self.reload(cx);
                    self.notify_success(t("Payment undone", "Pago deshecho"), window, cx);
                    return;
                }
                Ok(false) => {}
                Err(e) => log::warn!("undo: outbox not read: {e:#}"),
            }
            if let Some(r) = self.store.outbox_refused().ok().and_then(|r| r.into_iter().find(|x| x.op_id == op)) {
                // Recorded earlier and removed by a restore (B3 W11): said as it is.
                let why = if r.can_send_again() {
                    t(
                        "The cloud didn't accept this payment, so there is nothing to undo. Review it from your account menu.",
                        "La nube no aceptó este pago, así que no hay nada que deshacer. Revísalo desde el menú de tu cuenta.",
                    )
                    .to_string()
                } else {
                    crate::sync::refusal::describe(&r.error, self.settings())
                };
                self.notify_error(why, window, cx);
                return;
            }
        }
        let (Some(remote), Some(business)) = (answer, business) else {
            self.notify_error(
                t(
                    "It's on its way to the cloud. Try Undo again in a moment.",
                    "Va camino a la nube. Prueba Deshacer de nuevo en un momento.",
                ),
                window,
                cx,
            );
            return;
        };
        if self.role() != Some(Role::Collector) {
            let Some(id) = self.store.cloud_local_id(Record::Payment, &remote).ok().flatten() else {
                self.notify_error(t("This payment isn't on this PC any more.", "Este pago ya no está en esta PC."), window, cx);
                return;
            };
            match self.save(Change::DeletePayment { id, reason }, window, cx) {
                Ok(_) => {
                    self.reload(cx);
                    self.notify_success(t("Payment undone", "Pago deshecho"), window, cx);
                }
                Err(e) => {
                    let m = self.error_message(&e);
                    self.notify_error(m, window, cx);
                }
            }
            return;
        }
        let Some(answer) = self.cloud_call("payments:withdraw", serde_json::json!({ "businessId": business, "pendingId": remote })) else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let outcome = answer.await.unwrap_or(Outcome::NotSent);
            let _ = this.update_in(cx, |app, window, cx| match outcome {
                Outcome::Accepted(_) => app.notify_success(t("Payment undone", "Pago deshecho"), window, cx),
                other => {
                    let why = app.call_failed(&other);
                    app.notify_error(why, window, cx);
                }
            });
        })
        .detach();
    }

    /// Opens a new payment's receipt: at once on this PC's own books, or once
    /// the cloud has the payment and its number.
    pub(crate) fn payment_receipt_after_save(&mut self, payment_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.receipt_after_save(payment_id, Then::PaymentReceipt, window, cx);
    }

    pub(crate) fn loan_receipt_after_save(&mut self, loan_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.receipt_after_save(loan_id, Then::LoanReceipt, window, cx);
    }

    fn receipt_after_save(&mut self, local_id: i64, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        if !self.wait_for_cloud(then) {
            self.then(then, local_id, window, cx);
            return;
        }
        if self.cloud.as_ref().is_some_and(|c| !c.online) {
            self.notify_success(
                t("The receipt will open once this reaches the cloud.", "El recibo se abrirá cuando esto llegue a la nube."),
                window,
                cx,
            );
        }
    }

    /// Opens the page of a record just saved. On a linked PC the record has
    /// this PC's number until the cloud accepts it; the page then follows it
    /// to the cloud's number (or goes back to the list if it's refused).
    pub(crate) fn open_saved(&mut self, route: super::Route, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate(route, window, cx);
        self.wait_for_cloud(Then::Reopen(route));
    }

    /// Waits for the cloud's answer to the change saved last, when it went to
    /// the cloud. False when there is nothing to wait for.
    fn wait_for_cloud(&mut self, then: Then) -> bool {
        let Some(c) = self.cloud.as_mut().filter(|c| c.linked.is_some()) else { return false };
        let Some(op) = c.last_op.clone() else { return false };
        c.waiting.push(Waiting { op, remote: None, then });
        true
    }

    fn then(&mut self, then: Then, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        use super::Route;
        match then {
            Then::PaymentReceipt => self.open_receipt(id, window, cx),
            Then::LoanReceipt => self.open_loan_receipt(id, window, cx),
            Then::Reopen(old) => {
                let new = match old {
                    Route::Loan(_) => Route::Loan(id),
                    Route::Client(_) => Route::Client(id),
                    other => other,
                };
                self.replace_route(old, new);
            }
        }
    }

    /// Points the page and the back history at `new` where they showed `old`.
    fn replace_route(&mut self, old: super::Route, new: super::Route) {
        if self.route == old {
            self.route = new;
        }
        for r in self.history.iter_mut().filter(|r| **r == old) {
            *r = new;
        }
    }

    // ----- the worker's reports ---------------------------------------------

    fn on_cloud_event(&mut self, ev: Event, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = &mut self.cloud else { return };
        match ev {
            Event::Online(on) => {
                c.online = on;
                if on {
                    // The worker says online only once the cloud took this
                    // build on this connection: an "Update needed" is over.
                    c.update_required = None;
                    self.pump(window, cx);
                    // Whether Drive backups are on depends on the Google
                    // connection: ask as soon as the cloud can answer.
                    self.maybe_drive_backup(window, cx);
                    self.maybe_check_update(cx);
                    self.load_prefs(window, cx);
                    self.load_overview(window, cx);
                    self.load_profile(window, cx);
                }
            }
            Event::UpdateRequired { min_version } => c.update_required = Some(min_version),
            Event::SignedOut => {
                self.notify_error(
                    t(
                        "You were signed out. Sign in again to keep syncing.",
                        "Se cerró tu sesión. Inicia sesión de nuevo para seguir sincronizando.",
                    ),
                    window,
                    cx,
                );
                self.sign_out(window, cx);
            }
            Event::Businesses(list) => {
                let step = list_step(c.linked.as_deref(), &c.refused, &list);
                c.refused.retain(|r| list.iter().any(|b| &b.business_id == r));
                c.businesses = Some(list);
                if step.gone {
                    self.lost_business(window, cx);
                }
                self.follow_list(&step, window, cx);
                self.offer_move(window, cx);
            }
            Event::Removed(id) => {
                if c.linked.as_deref() != Some(id.as_str()) {
                    return;
                }
                let list = c.businesses.clone().unwrap_or_default();
                c.refused.push(id);
                let step = list_step(None, &c.refused, &list);
                self.lost_business(window, cx);
                self.follow_list(&step, window, cx);
            }
            Event::Snapshot(snap) => {
                if c.linked.as_deref() != Some(snap.business.id.as_str()) {
                    return;
                }
                c.last = Some(snap);
                c.synced_at = Some(chrono::Local::now());
                self.apply_last(window, cx);
                let Some(c) = &self.cloud else { return };
                if let Some(snap) = &c.last {
                    match self.store.cloud_downloads(snap) {
                        Ok(files) => c.worker.download(files),
                        Err(e) => log::error!("downloads not listed: {e:#}"),
                    }
                }
            }
            Event::Messages(list) => {
                if rings(c.messages_known, &c.messages, &list) {
                    c.bell_rings += 1;
                }
                c.messages_known = true;
                c.messages = list;
            }
            Event::Team(list) => c.team = list,
            Event::Downloaded { file, bytes } => {
                if c.linked.is_some() {
                    match self.store.save_download(&file, &bytes) {
                        Ok(()) => self.reload(cx),
                        Err(e) => log::warn!("download not kept: {e:#}"),
                    }
                }
            }
            Event::Problem(p) => log::warn!("sync: {p}"),
        }
        cx.notify();
    }

    /// The open business was deleted, or the person was removed from it.
    fn lost_business(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.notify_error(
            t(
                "The business shown on this PC was deleted, or you were removed from it.",
                "El negocio que se veía en esta PC se eliminó, o te quitaron de él.",
            ),
            window,
            cx,
        );
        self.use_local_books(true, window, cx);
    }

    /// With no business open: the only one left opens by itself; with none,
    /// the welcome asks for invitations.
    fn follow_list(&mut self, step: &ListStep, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = &step.open {
            self.link_business(id, window, cx);
        } else if step.invites {
            self.load_invites(window, cx);
        }
    }

    /// Applies the last copy from the cloud (with the changes still waiting
    /// on top) and opens receipts whose records have arrived.
    fn apply_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(snap) = self.cloud.as_ref().and_then(|c| c.last.clone()) else { return };
        if let Err(e) = self.store.apply_cloud(&snap) {
            // Its kind only: the text can name the business and record numbers (S7).
            log::error!("cloud copy not applied: {}", crate::services::error_kind(&e));
            let msg = tr!(
                "The latest books from the cloud couldn't be shown: {e:#}",
                "No se pudieron mostrar los registros más recientes de la nube: {e:#}"
            );
            self.notify_error(msg, window, cx);
            return;
        }
        self.reload(cx);
        let Some(c) = &mut self.cloud else { return };
        let mut ready = Vec::new();
        let mut pending = Vec::new();
        for w in std::mem::take(&mut c.waiting) {
            // A collector's payment: its receipt says it waits for the office.
            if matches!(w.then, Then::PaymentReceipt)
                && let Some(r) = w.remote.as_deref()
                && snap.pending.iter().any(|p| p.id == r)
            {
                pending.push(r.to_string());
                continue;
            }
            let local = w.remote.as_deref().zip(w.then.record()).and_then(|(r, e)| self.store.cloud_local_id(e, r).ok().flatten());
            match local {
                Some(id) => ready.push((w.then, id)),
                None => c.waiting.push(w),
            }
        }
        for (then, id) in ready {
            self.then(then, id, window, cx);
        }
        for id in pending {
            self.open_pending_receipt(&id, window, cx);
        }
    }

    /// Sends the oldest waiting change, then the next, until none wait or the
    /// connection is gone.
    pub(crate) fn pump(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = &mut self.cloud else { return };
        if c.sending || !c.online || c.linked.is_none() || c.update_required.is_some() {
            return;
        }
        let Some(business) = c.linked.clone() else { return };
        // An answer not yet written to these books comes first: until it is,
        // nothing more is sent from them, so no change goes twice.
        if !self.settle_unwritten(&business) {
            return;
        }
        // Nothing is on its way, so a change still marked as sent lost its
        // answer when the app stopped (B1): sent again only when the cloud
        // records it once, otherwise kept for a person.
        match self.store.outbox_recover() {
            Ok(put_aside) => {
                if put_aside {
                    cx.notify();
                }
            }
            Err(e) => {
                log::error!("changes on their way when the app stopped weren't checked: {e:#}");
                return;
            }
        }
        let Some(q) = self.store.outbox_waiting().ok().and_then(|w| w.into_iter().next()) else { return };
        // Marked in its own books before it leaves.
        if let Err(e) = self.store.outbox_mark_sent(&q.op_id) {
            log::error!("change {} ({}) not sent: {e:#}", q.op_id, q.op.mutation);
            return;
        }
        let Some(c) = &mut self.cloud else { return };
        c.sending = true;
        let answer = c.worker.send(&business, &q);
        cx.spawn_in(window, async move |this, cx| {
            let outcome = arrived(answer.await);
            let _ = this.update_in(cx, |app, window, cx| {
                app.answer_arrived(&business, &q, outcome, |id| replica::path_for(id).and_then(Store::open), window, cx);
            });
        })
        .detach();
    }

    /// Writes the answers kept for `business` to its books, open now.
    /// True when none is left.
    fn settle_unwritten(&mut self, business: &str) -> bool {
        let Some(c) = &mut self.cloud else { return true };
        let (mine, others): (Vec<_>, Vec<_>) = std::mem::take(&mut c.unwritten).into_iter().partition(|u| u.business == business);
        c.unwritten = others;
        let mut left = Vec::new();
        for u in mine {
            match self.store.outbox_finish(&u.q, &u.outcome) {
                Ok(_) => log::info!("answer to {} ({}) written", u.q.op_id, u.q.op.mutation),
                Err(e) => {
                    log::error!("answer to {} ({}) still not written: {e:#}", u.q.op_id, u.q.op.mutation);
                    left.push(u);
                }
            }
        }
        let settled = left.is_empty();
        if let Some(c) = &mut self.cloud {
            c.unwritten.extend(left);
        }
        settled
    }

    /// The cloud's answer to `q`, sent from `business`'s books: written to
    /// those books only (`books_of` opens them when another business is open
    /// now), then the receipts, Undo and messages that wait on it.
    fn answer_arrived(
        &mut self,
        business: &str,
        q: &crate::sync::outbox::Queued,
        outcome: Outcome,
        books_of: impl FnOnce(&str) -> anyhow::Result<Store>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = self.cloud.as_mut().and_then(|c| {
            c.sending = false;
            c.linked.clone()
        });
        let here = now.as_deref() == Some(business);
        let changed = match record_answer(&mut self.store, now.as_deref(), business, q, &outcome, books_of) {
            Ok(Recorded::Here(changed) | Recorded::Elsewhere(changed)) => changed,
            Err(e) => {
                // Kept until it can be written; the change stays in its books.
                log::error!("answer to {} ({}) not written yet: {e:#}", q.op_id, q.op.mutation);
                if let Some(c) = &mut self.cloud {
                    c.unwritten.push(Unwritten { business: business.to_string(), q: q.clone(), outcome });
                }
                // The open business's own changes go on.
                if !here {
                    self.pump(window, cx);
                }
                return;
            }
        };
        match &outcome {
            Outcome::Accepted(result) => {
                if here && let Some(c) = &mut self.cloud {
                    c.accepted_here = true;
                }
                if here && result["photoNotSaved"] == true {
                    self.notify_error(
                        t(
                            "The client was saved, but the photo wasn't. Add it again.",
                            "El cliente se guardó, pero la foto no. Agrégala de nuevo.",
                        ),
                        window,
                        cx,
                    );
                }
                // A collector's payment comes back as a pending one.
                let remote = ["paymentId", "pendingId", "loanId", "clientId"]
                    .iter()
                    .find_map(|k| result[*k].as_str())
                    .or(result.as_str())
                    .map(str::to_string);
                if let Some(c) = &mut self.cloud {
                    if here {
                        for w in c.waiting.iter_mut().filter(|w| w.op == q.op_id) {
                            w.remote = remote.clone();
                        }
                    } else {
                        // Its receipt or page belonged to the books no longer open.
                        c.waiting.retain(|w| w.op != q.op_id);
                    }
                    if let Some(id) = result["paymentId"].as_str().or(result["pendingId"].as_str()) {
                        c.answered.push(Answered { op: q.op_id.clone(), business: business.to_string(), id: id.to_string() });
                        let extra = c.answered.len().saturating_sub(20);
                        c.answered.drain(..extra);
                    }
                }
            }
            Outcome::Refused(e) => {
                let why = crate::sync::refusal::describe(e, self.settings());
                let gone: Vec<Then> = self.cloud.as_mut().map_or(Vec::new(), |c| {
                    let (gone, keep) = std::mem::take(&mut c.waiting).into_iter().partition(|w| w.op == q.op_id);
                    c.waiting = keep;
                    gone.into_iter().map(|w: Waiting| w.then).collect()
                });
                if here {
                    // Recorded earlier and removed by a restore (B3 W11): said as it is, not as a refusal.
                    let why = if *e == crate::sync::outbox::replaced_notice() {
                        why
                    } else {
                        tr!("The cloud didn't accept a change: {why}", "La nube no aceptó un cambio: {why}")
                    };
                    self.notify_error(why, window, cx);
                    // A page showing the refused record goes back to its list.
                    for then in gone {
                        if let Then::Reopen(route) = then {
                            self.replace_route(route, route.section());
                        }
                    }
                } else if *e == crate::sync::outbox::replaced_notice() {
                    log::warn!("change {} ({}) replaced by a restore, kept in the books that sent it", q.op_id, q.op.mutation);
                    self.notify_error(
                        tr!(
                            "About a change made in another business, kept with that business's books: {why}",
                            "Sobre un cambio hecho en otro negocio, guardado con los registros de ese negocio: {why}"
                        ),
                        window,
                        cx,
                    );
                } else {
                    self.refused_elsewhere(q, why, window, cx);
                }
            }
            // A lost answer to a change that can't be sent twice: put aside
            // in the books that sent it.
            Outcome::NoAnswer if !here && changed => {
                if let Some(c) = &mut self.cloud {
                    c.waiting.retain(|w| w.op != q.op_id);
                }
                let why = crate::sync::refusal::describe(&serde_json::json!({ "code": "unknown" }), self.settings());
                self.refused_elsewhere(q, why, window, cx);
            }
            Outcome::NoAnswer | Outcome::NotSent => {}
        }
        if !here {
            // The open business's own changes go next.
            self.pump(window, cx);
            return cx.notify();
        }
        if changed {
            self.apply_last(window, cx);
        }
        // Keep going while the cloud answers; a lost answer waits for
        // the next connection (or the next minute).
        if matches!(outcome, Outcome::Accepted(_) | Outcome::Refused(_)) || (changed && matches!(outcome, Outcome::NoAnswer)) {
            self.pump(window, cx);
        }
        cx.notify();
    }

    /// A change from books no longer open was set aside there for review.
    fn refused_elsewhere(&mut self, q: &crate::sync::outbox::Queued, why: String, window: &mut Window, cx: &mut Context<Self>) {
        log::warn!("change {} ({}) set aside in the books that sent it", q.op_id, q.op.mutation);
        self.notify_error(
            tr!(
                "The cloud didn't accept a change made in another business. It's kept with that business's books for review: {why}",
                "La nube no aceptó un cambio hecho en otro negocio. Se guarda con los registros de ese negocio para revisarlo: {why}"
            ),
            window,
            cx,
        );
    }

    /// Sends a change the cloud refused again (after the person checked it).
    pub(crate) fn retry_refused(&mut self, op_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(e) = self.store.outbox_retry(op_id, None) {
            self.notify_error(format!("{e:#}"), window, cx);
            return;
        }
        self.apply_last(window, cx);
        self.pump(window, cx);
    }

    /// Discard asks first (the web's, P1-9a 3A): a refused payment or client
    /// would otherwise be gone at one click.
    pub(crate) fn ask_discard(&mut self, op_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (app, op_id) = (cx.entity().downgrade(), op_id.to_string());
        let act: super::dialogs::ConfirmAct = std::rc::Rc::new(move |window, cx| {
            let _ = app.update(cx, |app, cx| app.discard_refused(&op_id, window, cx));
        });
        super::dialogs::open_confirm(
            window,
            cx,
            t("Discard this change?", "¿Descartar este cambio?"),
            t("It will not be sent to the server, and it can't be brought back.", "No se enviará al servidor y no se podrá recuperar.")
                .to_string(),
            t("Discard", "Descartar"),
            true,
            act,
        );
    }

    /// Drops a refused change for good.
    pub(crate) fn discard_refused(&mut self, op_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(e) = self.store.outbox_discard(op_id) {
            self.notify_error(format!("{e:#}"), window, cx);
            return;
        }
        cx.notify();
    }
}

/// Whether a new list of messages rings the bell: more unread than before,
/// once the business's messages have arrived at least once (never at launch
/// or right after switching business).
fn rings(known: bool, before: &[crate::sync::wire::Message], now: &[crate::sync::wire::Message]) -> bool {
    let unread = |l: &[crate::sync::wire::Message]| l.iter().filter(|m| m.read_at.is_none()).count();
    known && unread(now) > unread(before)
}

#[cfg(test)]
mod tests {
    // The test macro's own name, and GPUI's crate name for `#[gpui::test]`.
    use ::gpui;
    use core::prelude::v1::test;

    #[test]
    fn more_unread_messages_ring_the_bell_but_not_the_first_list() {
        let m = |read: bool| crate::sync::wire::Message {
            id: String::new(),
            kind: "collected".into(),
            client_names: Vec::new(),
            from_name: String::new(),
            amount: None,
            due_on: None,
            reason: None,
            pending_id: None,
            created_at: 0,
            read_at: read.then_some(1),
        };
        assert!(!super::rings(false, &[], &[m(false), m(false)]), "the first list never rings");
        assert!(super::rings(true, &[m(false)], &[m(false), m(false)]));
        assert!(!super::rings(true, &[m(false), m(false)], &[m(true), m(false)]), "fewer unread is quiet");
        assert!(!super::rings(true, &[m(false)], &[m(false), m(true)]), "a read one arriving is quiet");
    }

    use super::*;
    use crate::sync::change::Op;
    use crate::sync::outbox::{self, Queued};
    use crate::sync::worker::{Handed, StandIn};

    fn member(id: &str) -> Membership {
        Membership { business_id: id.into(), name: format!("Business {id}"), role: Role::Owner, timezone: "America/Santo_Domingo".into() }
    }

    fn list(ids: &[&str]) -> Vec<Membership> {
        ids.iter().map(|id| member(id)).collect()
    }

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn removed_from_the_open_business_with_one_other_opens_that_one() {
        // The stuck "Getting your businesses" screen (B3 assessment, T4).
        let step = list_step(Some("b1"), &[], &list(&["b2"]));
        assert_eq!(step, ListStep { gone: true, open: Some("b2".into()), invites: false });
    }

    #[test]
    fn removed_with_several_others_asks_which() {
        let step = list_step(Some("b1"), &[], &list(&["b2", "b3"]));
        assert_eq!(step, ListStep { gone: true, open: None, invites: false });
        assert_eq!(gate_for(Some(&list(&["b2", "b3"])), &[]), Gate::Choose);
    }

    #[test]
    fn an_empty_list_alone_never_unlinks() {
        // It can mean the sign-in didn't reach the cloud.
        assert_eq!(list_step(Some("b1"), &[], &[]), ListStep::default());
    }

    #[test]
    fn still_a_member_nothing_changes() {
        assert_eq!(list_step(Some("b1"), &[], &list(&["b1", "b2"])), ListStep::default());
        assert_eq!(list_step(Some("b1"), &[], &list(&["b1"])), ListStep::default());
    }

    #[test]
    fn nothing_open_yet() {
        assert_eq!(list_step(None, &[], &list(&["b1"])).open.as_deref(), Some("b1"));
        assert_eq!(list_step(None, &[], &[]), ListStep { gone: false, open: None, invites: true });
        assert_eq!(list_step(None, &[], &list(&["b1", "b2"])), ListStep::default());
        assert_eq!(gate_for(None, &[]), Gate::Waiting, "the list hasn't come yet");
        assert_eq!(gate_for(Some(&[]), &[]), Gate::Welcome);
        assert_eq!(gate_for(Some(&list(&["b1"])), &[]), Gate::Waiting, "it opens by itself");
    }

    #[test]
    fn a_business_the_cloud_refused_never_opens_by_itself() {
        // The list can still name it for a moment after the removal.
        let refused = ids(&["b1"]);
        assert_eq!(list_step(None, &refused, &list(&["b1", "b2"])).open.as_deref(), Some("b2"));
        assert_eq!(list_step(None, &refused, &[]), ListStep { gone: false, open: None, invites: true });
    }

    #[test]
    fn a_list_naming_only_refused_businesses_shows_the_welcome_not_the_wait() {
        // Waiting here would never end if the list kept naming it.
        let refused = ids(&["b1"]);
        assert_eq!(list_step(None, &refused, &list(&["b1"])), ListStep { gone: false, open: None, invites: true });
        assert_eq!(gate_for(Some(&list(&["b1"])), &refused), Gate::Welcome);
    }

    #[test]
    fn two_refused_businesses_never_bounce() {
        // b1 refused, then b2 refused while the list still names both.
        let refused = ids(&["b1", "b2"]);
        assert_eq!(list_step(None, &refused, &list(&["b1", "b2"])), ListStep { gone: false, open: None, invites: true });
        assert_eq!(list_step(None, &refused, &list(&["b1", "b2", "b3"])).open.as_deref(), Some("b3"));
        assert_eq!(gate_for(Some(&list(&["b1", "b2", "b3", "b4"])), &refused), Gate::Choose);
    }

    // ----- answers to changes sent from another business's books ----------

    /// A business's own books in `dir`, with one payment waiting to be sent.
    fn books_with_a_payment(dir: &std::path::Path, business: &str) -> (std::path::PathBuf, Queued) {
        let path = dir.join(format!("{business}.db"));
        drop(Store::open(path.clone()).unwrap());
        let conn = rusqlite::Connection::open(&path).unwrap();
        let op = Op { mutation: "payments:record", args: serde_json::json!({ "loanId": "l1", "amount": 100, "loanVersion": 1 }) };
        let q = outbox::push(&conn, op).unwrap();
        (path, q)
    }

    fn waiting(path: &std::path::Path) -> Vec<String> {
        Store::open(path.to_path_buf()).unwrap().outbox_waiting().unwrap().into_iter().map(|q| q.op_id).collect()
    }

    fn set_aside(path: &std::path::Path) -> Vec<String> {
        Store::open(path.to_path_buf()).unwrap().outbox_refused().unwrap().into_iter().map(|r| r.op_id).collect()
    }

    #[test]
    fn an_answer_goes_to_the_books_that_sent_it_after_a_switch() {
        let dir = tempfile::tempdir().unwrap();
        let (a, sent) = books_with_a_payment(dir.path(), "a");
        let (b, other) = books_with_a_payment(dir.path(), "b");
        let mut open_now = Store::open(b.clone()).unwrap();
        let accepted = Outcome::Accepted(serde_json::json!({ "paymentId": "p1" }));
        let opened = |id: &str| Store::open(dir.path().join(format!("{id}.db")));
        let r = record_answer(&mut open_now, Some("b"), "a", &sent, &accepted, opened).unwrap();
        assert_eq!(r, Recorded::Elsewhere(true));
        assert!(waiting(&a).is_empty(), "accepted in the books that sent it");
        assert_eq!(waiting(&b), [other.op_id], "the open business's change is untouched");
        assert!(set_aside(&b).is_empty());
    }

    #[test]
    fn a_refusal_after_a_removal_is_kept_in_the_books_that_sent_it() {
        let dir = tempfile::tempdir().unwrap();
        let (a, sent) = books_with_a_payment(dir.path(), "a");
        let (b, other) = books_with_a_payment(dir.path(), "b");
        let mut open_now = Store::open(b.clone()).unwrap();
        let refused = Outcome::Refused(serde_json::json!({ "code": "forbidden" }));
        let opened = |id: &str| Store::open(dir.path().join(format!("{id}.db")));
        // Removed: nothing is open now.
        assert_eq!(record_answer(&mut open_now, None, "a", &sent, &refused, opened).unwrap(), Recorded::Elsewhere(true));
        assert_eq!(set_aside(&a), std::slice::from_ref(&sent.op_id), "kept for a person to review, never dropped");
        assert_eq!(waiting(&b), [other.op_id]);
        assert!(set_aside(&b).is_empty());
    }

    #[test]
    fn a_lost_answer_leaves_the_payment_waiting_in_its_own_books() {
        let dir = tempfile::tempdir().unwrap();
        let (a, sent) = books_with_a_payment(dir.path(), "a");
        let (b, _) = books_with_a_payment(dir.path(), "b");
        let mut open_now = Store::open(b).unwrap();
        let opened = |id: &str| Store::open(dir.path().join(format!("{id}.db")));
        record_answer(&mut open_now, Some("b"), "a", &sent, &Outcome::NoAnswer, opened).unwrap();
        // Sent again later with the same operation id, so the cloud records it once.
        assert_eq!(waiting(&a), [sent.op_id]);
    }

    #[test]
    fn books_that_cannot_open_keep_the_change_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let (a, sent) = books_with_a_payment(dir.path(), "a");
        let (b, other) = books_with_a_payment(dir.path(), "b");
        let mut open_now = Store::open(b.clone()).unwrap();
        let accepted = Outcome::Accepted(serde_json::json!({ "paymentId": "p1" }));
        let r = record_answer(&mut open_now, Some("b"), "a", &sent, &accepted, |_| anyhow::bail!("locked"));
        assert!(r.is_err());
        assert_eq!(waiting(&a), [sent.op_id], "still waiting in its own books");
        assert_eq!(waiting(&b), [other.op_id], "never recorded in the open business");
    }

    #[test]
    fn the_same_business_records_in_the_open_books() {
        let dir = tempfile::tempdir().unwrap();
        let (a, sent) = books_with_a_payment(dir.path(), "a");
        let mut open_now = Store::open(a.clone()).unwrap();
        let accepted = Outcome::Accepted(serde_json::json!({ "paymentId": "p1" }));
        let r = record_answer(&mut open_now, Some("a"), "a", &sent, &accepted, |_| anyhow::bail!("not needed")).unwrap();
        assert_eq!(r, Recorded::Here(true));
        assert!(waiting(&a).is_empty());
    }

    // ----- the removal in a test window -------------------------------------

    /// The app on books in `dir`, signed in as a made-up person (the sync
    /// goes nowhere) with these businesses, following `linked`.
    fn signed_in<'a>(
        cx: &'a mut gpui::TestAppContext,
        dir: &std::path::Path,
        businesses: &[&str],
        linked: &str,
    ) -> (gpui::Entity<VzApp>, &'a mut gpui::VisualTestContext) {
        let (app, cx) = crate::ui::forms::test_app(cx, Store::open(dir.join("pc.db")).unwrap());
        cx.update(|window, cx| {
            app.update(cx, |app, cx| {
                app.demo_gate(list(businesses), Vec::new(), window, cx);
                app.cloud.as_mut().unwrap().linked = Some(linked.into());
            })
        });
        (app, cx)
    }

    fn removed(app: &gpui::Entity<VzApp>, cx: &mut gpui::VisualTestContext, id: &str) {
        cx.update(|window, cx| app.update(cx, |app, cx| app.on_cloud_event(Event::Removed(id.into()), window, cx)));
    }

    #[gpui::test]
    fn a_removal_unlinks_the_open_business_and_never_reopens_it(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (app, cx) = signed_in(cx, dir.path(), &["b1", "b2", "b3"], "b1");
        removed(&app, cx, "b1");
        let (linked, refused, gate) = cx.update(|_, cx| {
            let a = app.read(cx);
            let c = a.cloud.as_ref().unwrap();
            (c.linked.clone(), c.refused.clone(), a.business_gate())
        });
        assert_eq!(linked, None, "nothing more is sent for it");
        assert_eq!(refused, ["b1"]);
        assert_eq!(gate, Some(Gate::Choose), "b2 and b3 to choose from");
        // The list still naming it changes nothing.
        cx.update(|window, cx| app.update(cx, |app, cx| app.on_cloud_event(Event::Businesses(list(&["b1", "b2", "b3"])), window, cx)));
        assert_eq!(cx.update(|_, cx| app.read(cx).cloud.as_ref().unwrap().linked.clone()), None);
        // Once the list drops it, it is forgotten.
        cx.update(|window, cx| app.update(cx, |app, cx| app.on_cloud_event(Event::Businesses(list(&["b2", "b3"])), window, cx)));
        assert!(cx.update(|_, cx| app.read(cx).cloud.as_ref().unwrap().refused.is_empty()));
    }

    /// Done on a cloud business keeps the cards as this person's, waiting
    /// for the account; switching away while arranging drops the draft.
    #[gpui::test]
    fn arranging_on_a_cloud_business(cx: &mut gpui::TestAppContext) {
        use crate::services::overview_layout::Block;
        let dir = tempfile::tempdir().unwrap();
        let (app, cx) = signed_in(cx, dir.path(), &["b1", "b2"], "b1");
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                a.start_arranging(cx);
                a.edit_layout(|l| l.set_shown(Block::Growth, false), window, cx);
                a.finish_arranging(window, cx);
            })
        });
        cx.run_until_parked();
        app.update(cx, |a, _| {
            let s = a.settings();
            assert!(!s.overview_layout.shows(Block::Growth));
            assert_eq!(s.overview_owner, "demo@example.com");
            assert!(s.overview_pending, "the sync goes nowhere, so it still waits");
            assert!(a.overview_waiting());
            assert!(!a.customizing && a.overview_draft.is_none());
        });
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                a.start_arranging(cx);
                a.edit_layout(|l| l.set_shown(Block::Money, false), window, cx);
            })
        });
        removed(&app, cx, "b1");
        app.update(cx, |a, _| assert!(!a.customizing && a.overview_draft.is_none()));
    }

    /// The made-up person `signed_in` signs in as.
    const ME: &str = "demo@example.com";

    /// New in Add a card is per person and business: what the account has
    /// seen counts here, another person's seen cards here don't, and
    /// opening the library marks them seen as this person's.
    #[gpui::test]
    fn the_library_news_follow_the_person(cx: &mut gpui::TestAppContext) {
        use crate::services::overview_layout::Block;
        let dir = tempfile::tempdir().unwrap();
        let (app, cx) = signed_in(cx, dir.path(), &["b1"], "b1");
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                a.update_settings(
                    |s| {
                        s.overview_seen = "due,late,week,coll,cash,top".into();
                        s.seen_owner = "other@example.com".into();
                    },
                    window,
                    cx,
                );
                // This person's role decides which new cards they may have.
                let theirs = Block::NEW.iter().filter(|b| a.overview_blocks().contains(b)).count();
                assert!(theirs >= 3);
                assert_eq!(a.library_news(), theirs, "another person's seen cards don't count");
                let row = serde_json::json!({ "layout": null, "seen": ["due", "goals"], "updatedAt": 1 });
                a.take_overview("b1", &row, a.figure_picks, window, cx);
                assert_eq!(a.seen_here(), ["due", "goals"]);
                assert_eq!(a.settings().seen_owner, ME);
                assert_eq!(a.library_news(), theirs - 1);
                a.start_arranging(cx);
                a.open_library(window, cx);
                assert_eq!(a.library_news(), 0);
                assert_eq!(a.seen_here()[..2], ["due", "goals"], "a newer app's name stays");
                // An answer that hasn't got them yet doesn't take them back.
                a.take_overview("b1", &row, a.figure_picks, window, cx);
                assert_eq!(a.library_news(), 0);
                assert!(a.library.is_some());
            })
        });
        // Leaving the business ends arranging and closes Add a card.
        removed(&app, cx, "b1");
        app.update(cx, |a, _| assert!(a.library.is_none() && !a.customizing));
    }

    /// Sticky Notes on a cloud business: the note is this person's, waits as
    /// "Saved on this PC" until the account takes it, and the account's copy
    /// shows unless a change waits or the note is being typed; another
    /// person's note on this PC never shows. Leaving the business drops the
    /// box.
    #[gpui::test]
    fn the_note_is_the_persons_and_waits_for_the_account(cx: &mut gpui::TestAppContext) {
        use crate::services::sticky_note::Kept;
        use crate::sync::outbox::Outcome;
        use serde_json::{Value, json};
        let dir = tempfile::tempdir().unwrap();
        let (app, cx) = signed_in(cx, dir.path(), &["b1"], "b1");
        let theirs = Kept { text: "Theirs".into(), pending: true };
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                a.store.set_pref("note:other@example.com", Some(&theirs.to_text())).unwrap();
                let input = a.note_input(window, cx);
                assert_eq!(input.read(cx).value().to_string(), "", "another person's note doesn't show");
                input.update(cx, |s, cx| s.insert("Mine", window, cx));
            })
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                a.keep_typed_note(true, window, cx);
                assert_eq!(a.kept_note(), Kept { text: "Mine".into(), pending: true });
                assert_eq!(a.note_foot(cx).as_deref(), Some("Saved on this PC"));
                // The account's copy doesn't replace a change that waits.
                a.take_note("b1", ME, &json!({ "text": "From the web", "updatedAt": 1 }), a.note_keeps, window, cx);
                assert_eq!(a.kept_note().text, "Mine");
                // An answer for older text, another person or another business
                // changes nothing; the account taking it does.
                a.note_sent("b1", ME, "Older", &Outcome::Accepted(Value::Null), cx);
                a.note_sent("b1", "other@example.com", "Mine", &Outcome::Accepted(Value::Null), cx);
                a.note_sent("b2", ME, "Mine", &Outcome::Accepted(Value::Null), cx);
                assert!(a.kept_note().pending);
                a.note_sent("b1", ME, "Mine", &Outcome::NoAnswer, cx);
                assert!(a.kept_note().pending, "no answer: it waits");
                a.note_sent("b1", ME, "Mine", &Outcome::Accepted(Value::Null), cx);
                assert_eq!(a.kept_note(), Kept { text: "Mine".into(), pending: false });
                assert_eq!(a.note_foot(cx).as_deref(), Some("Saved"));
                // Typed on another device: it shows here.
                a.take_note("b1", ME, &json!({ "text": "From the web", "updatedAt": 2 }), a.note_keeps, window, cx);
                assert_eq!(a.kept_note().text, "From the web");
                assert_eq!(a.note.as_ref().unwrap().input.read(cx).value().to_string(), "From the web");
                // An answer asked for before a note was kept here is older.
                let asked = a.note_keeps;
                a.note.as_mut().unwrap().typed = true;
                a.keep_typed_note(false, window, cx);
                a.take_note("b1", ME, &json!({ "text": "Stale", "updatedAt": 0 }), asked, window, cx);
                assert_eq!(a.kept_note().text, "From the web", "the stale answer is dropped");
                a.note_sent("b1", ME, "From the web", &Outcome::Accepted(Value::Null), cx);
                // Deleted elsewhere.
                a.take_note("b1", ME, &Value::Null, a.note_keeps, window, cx);
                assert_eq!(a.kept_note(), Kept::default());
                // An answer for someone else or another business is not this note's.
                a.take_note("b1", "other@example.com", &json!({ "text": "X", "updatedAt": 3 }), a.note_keeps, window, cx);
                a.take_note("b2", ME, &json!({ "text": "X", "updatedAt": 3 }), a.note_keeps, window, cx);
                assert_eq!(a.kept_note(), Kept::default());
                let stored = a.store.pref("note:other@example.com").unwrap();
                assert_eq!(Kept::parse(stored.as_deref()), theirs, "theirs stays as it was");
                let input = a.note.as_ref().unwrap().input.clone();
                input.update(cx, |s, cx| s.insert("Typing", window, cx));
            })
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                // Being typed: what is typed wins.
                a.take_note("b1", ME, &json!({ "text": "Elsewhere", "updatedAt": 4 }), a.note_keeps, window, cx);
                assert_eq!(a.note.as_ref().unwrap().input.read(cx).value().to_string(), "Typing");
            })
        });
        // Leaving the business keeps what was typed, as this person's and
        // waiting for the account, and drops the box.
        removed(&app, cx, "b1");
        app.update(cx, |a, _| {
            assert!(a.note.is_none());
            let kept = Kept::parse(a.store.pref(&format!("note:{ME}")).unwrap().as_deref());
            assert_eq!(kept, Kept { text: "Typing".into(), pending: true });
        });
    }

    /// The four figures are kept per business: a pick waits as this
    /// person's until the account takes it; otherwise the business's row
    /// wins, unless the answer was asked for before a pick.
    #[gpui::test]
    fn the_figures_go_with_the_business(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (app, cx) = signed_in(cx, dir.path(), &["b1"], "b1");
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                // Before the cards are settled with the account, a pick only waits.
                let picked = a.hero_layout();
                a.set_hero_layout(picked, window, cx);
                let s = a.settings();
                assert!(!s.hero_figures.is_empty());
                assert_eq!((s.hero_owner.as_str(), s.hero_pending), (ME, true));
                assert!(s.overview_owner.is_empty(), "the figures didn't settle the cards");
                assert!(a.figures_waiting() && a.overview_waiting());
                // The first answer: nothing there, so the cards go up, then the figures.
                let picks = a.figure_picks;
                a.take_overview("b1", &serde_json::Value::Null, picks, window, cx);
                assert_eq!(a.settings().overview_owner, ME);
                assert!(a.figures_waiting(), "still waiting: the sync goes nowhere");
                // Waiting: the account's copy doesn't replace it.
                let row = serde_json::json!({ "layout": null, "hero": "[]", "updatedAt": 1 });
                a.take_overview("b1", &row, picks, window, cx);
                assert_ne!(a.settings().hero_figures, "[]");
                // Once taken, the business's row wins...
                a.update_settings(|s| s.hero_pending = false, window, cx);
                a.take_overview("b1", &row, picks, window, cx);
                assert_eq!(a.settings().hero_figures, "[]");
                // ...but not an answer asked for before a pick.
                let picked = a.hero_layout();
                a.set_hero_layout(picked, window, cx);
                let mine = a.settings().hero_figures.clone();
                a.update_settings(|s| s.hero_pending = false, window, cx);
                a.take_overview("b1", &row, picks, window, cx);
                assert_eq!(a.settings().hero_figures, mine);
            })
        });
    }

    /// A shared PC: another person's figures make way, and this person
    /// starts from their account's, which then go up for the business.
    #[gpui::test]
    fn another_persons_figures_make_way(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (app, cx) = signed_in(cx, dir.path(), &["b1"], "b1");
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                a.update_settings(
                    |s| {
                        s.overview_owner = ME.into();
                        s.hero_figures = "[\"theirs\"]".into();
                        s.hero_owner = "other@example.com".into();
                        s.hero_pending = true;
                    },
                    window,
                    cx,
                );
                let picks = a.figure_picks;
                a.take_overview("b1", &serde_json::Value::Null, picks, window, cx);
                let s = a.settings();
                assert_eq!((s.hero_figures.as_str(), s.hero_owner.as_str(), s.hero_pending), ("", ME, false));
                // The account's older copy starts this business's.
                a.take_prefs(&serde_json::json!({ "hero": "[]" }), window, cx);
                assert_eq!((a.settings().hero_figures.as_str(), a.settings().hero_owner.as_str()), ("[]", ME));
                a.take_overview("b1", &serde_json::Value::Null, picks, window, cx);
                assert!(a.figures_waiting(), "they go up as this person's");
            })
        });
    }

    #[gpui::test]
    fn a_removal_of_another_business_is_ignored(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (app, cx) = signed_in(cx, dir.path(), &["b1", "b2"], "b2");
        removed(&app, cx, "b1");
        let (linked, refused) = cx.update(|_, cx| {
            let c = app.read(cx).cloud.as_ref().unwrap();
            (c.linked.clone(), c.refused.clone())
        });
        assert_eq!(linked.as_deref(), Some("b2"));
        assert!(refused.is_empty());
    }

    #[gpui::test]
    fn books_here_that_cannot_open_still_stop_the_sync(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (app, cx) = signed_in(cx, dir.path(), &["b1", "b2", "b3"], "b1");
        // The PC's own books: a folder where the file should be.
        let broken = dir.path().join("broken.db");
        std::fs::create_dir_all(&broken).unwrap();
        cx.update(|_, cx| app.update(cx, |app, _| app.local_path = broken.clone()));
        removed(&app, cx, "b1");
        let (linked, sending) = cx.update(|_, cx| {
            let c = app.read(cx).cloud.as_ref().unwrap();
            (c.linked.clone(), c.sending)
        });
        assert_eq!(linked, None, "no longer followed, so nothing is sent or backed up for it");
        assert!(!sending);
        // Nothing retries by itself: the pump has no business to send for.
        cx.update(|window, cx| app.update(cx, |app, cx| app.pump(window, cx)));
        assert!(!cx.update(|_, cx| app.read(cx).cloud.as_ref().unwrap().sending));
    }

    // ----- the answer's bookkeeping in a test window -------------------------

    /// Signed in with business "b" open on the PC's books in `dir`, and a
    /// receipt waiting on `op`.
    fn waiting_on<'a>(
        cx: &'a mut gpui::TestAppContext,
        dir: &std::path::Path,
        op: &str,
    ) -> (gpui::Entity<VzApp>, &'a mut gpui::VisualTestContext) {
        let (app, cx) = signed_in(cx, dir, &["a", "b"], "b");
        cx.update(|_, cx| {
            app.update(cx, |app, _| {
                app.cloud.as_mut().unwrap().waiting.push(Waiting { op: op.into(), remote: None, then: Then::PaymentReceipt })
            })
        });
        (app, cx)
    }

    fn answer(
        app: &gpui::Entity<VzApp>,
        cx: &mut gpui::VisualTestContext,
        q: &Queued,
        outcome: Outcome,
        books_of: impl FnOnce(&str) -> anyhow::Result<Store> + 'static,
    ) {
        cx.update(|window, cx| app.update(cx, |app, cx| app.answer_arrived("a", q, outcome, books_of, window, cx)));
    }

    #[gpui::test]
    fn an_answer_for_books_no_longer_open_settles_its_receipt_and_undo(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (a, sent) = books_with_a_payment(dir.path(), "a");
        let (app, cx) = waiting_on(cx, dir.path(), &sent.op_id);
        let path = a.clone();
        answer(&app, cx, &sent, Outcome::Accepted(serde_json::json!({ "paymentId": "p1" })), move |_| Store::open(path));
        assert!(waiting(&a).is_empty(), "recorded in the books that sent it");
        let (receipts, undo, open_now) = cx.update(|_, cx| {
            let a = app.read(cx);
            let c = a.cloud.as_ref().unwrap();
            (c.waiting.len(), c.answered.clone(), a.store.outbox_waiting().unwrap().len())
        });
        assert_eq!(receipts, 0, "its receipt doesn't wait forever");
        let kept = Answered { op: sent.op_id.clone(), business: "a".into(), id: "p1".into() };
        assert_eq!(undo, [kept], "Undo finds it later, with the business that recorded it");
        assert_eq!(open_now, 0, "nothing written to the open business");
    }

    #[gpui::test]
    fn a_refusal_for_books_no_longer_open_is_set_aside_there(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (a, sent) = books_with_a_payment(dir.path(), "a");
        let (app, cx) = waiting_on(cx, dir.path(), &sent.op_id);
        let path = a.clone();
        answer(&app, cx, &sent, Outcome::Refused(serde_json::json!({ "code": "stale" })), move |_| Store::open(path));
        assert_eq!(set_aside(&a), std::slice::from_ref(&sent.op_id));
        assert_eq!(cx.update(|_, cx| app.read(cx).cloud.as_ref().unwrap().waiting.len()), 0);
        assert!(cx.update(|_, cx| app.read(cx).store.outbox_refused().unwrap().is_empty()));
    }

    #[gpui::test]
    fn an_answer_that_cannot_be_written_is_kept_and_written_before_anything_else_is_sent(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (a, sent) = books_with_a_payment(dir.path(), "a");
        let (app, cx) = waiting_on(cx, dir.path(), &sent.op_id);
        // A loan isn't one of the kinds the cloud records once, so sending it
        // again would make a second loan.
        let loan = Queued { op_id: sent.op_id.clone(), op: Op { mutation: "loans:create", args: sent.op.args.clone() } };
        answer(&app, cx, &loan, Outcome::Accepted(serde_json::json!({ "loanId": "l9" })), |_| anyhow::bail!("locked"));
        assert_eq!(waiting(&a), std::slice::from_ref(&sent.op_id), "untouched in its own books");
        assert_eq!(cx.update(|_, cx| app.read(cx).cloud.as_ref().unwrap().unwritten.len()), 1);
        // Back on that business: the answer is written first, so it is never sent again.
        let settled = cx.update(|_, cx| {
            app.update(cx, |app, _| {
                app.store = Store::open(a.clone()).unwrap();
                app.cloud.as_mut().unwrap().linked = Some("a".into());
                app.settle_unwritten("a")
            })
        });
        assert!(settled);
        assert!(waiting(&a).is_empty(), "accepted, so not waiting to be sent");
        assert!(cx.update(|_, cx| app.read(cx).cloud.as_ref().unwrap().unwritten.is_empty()));
    }

    #[gpui::test]
    fn a_kept_answer_for_another_business_never_holds_this_one(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (_, sent) = books_with_a_payment(dir.path(), "a");
        let (app, cx) = waiting_on(cx, dir.path(), &sent.op_id);
        answer(&app, cx, &sent, Outcome::Accepted(serde_json::json!({ "paymentId": "p1" })), |_| anyhow::bail!("locked"));
        // "b" is open: its own changes may go.
        assert!(cx.update(|_, cx| app.update(cx, |app, _| app.settle_unwritten("b"))));
        assert_eq!(cx.update(|_, cx| app.read(cx).cloud.as_ref().unwrap().unwritten.len()), 1, "still kept for \"a\"");
    }

    // ----- Undo after switching businesses ------------------------------------

    #[test]
    fn undo_finds_a_payment_only_in_the_business_that_recorded_it() {
        let answered = [
            Answered { op: "op1".into(), business: "a".into(), id: "p1".into() },
            Answered { op: "op2".into(), business: "b".into(), id: "p2".into() },
        ];
        assert_eq!(undo_lookup(&answered, "op2", Some("b")), Lookup::Here("p2".into()));
        // A's payment, with B open now: never sent to B's cloud books.
        assert_eq!(undo_lookup(&answered, "op1", Some("b")), Lookup::Elsewhere);
        assert_eq!(undo_lookup(&answered, "op1", None), Lookup::Elsewhere);
        assert_eq!(undo_lookup(&answered, "op9", Some("b")), Lookup::NotYet);
    }

    // ----- B1: a change marked as sent survives a restart -------------------

    fn marked(store: &Store, op_id: &str) -> bool {
        store.conn().query_row("SELECT sent_at IS NOT NULL FROM outbox WHERE op_id = ?1", [op_id], |r| r.get(0)).unwrap()
    }

    #[test]
    fn a_not_sent_answer_for_another_business_clears_its_mark_there() {
        let dir = tempfile::tempdir().unwrap();
        let (a, sent) = books_with_a_payment(dir.path(), "a");
        let (b, _) = books_with_a_payment(dir.path(), "b");
        Store::open(a.clone()).unwrap().outbox_mark_sent(&sent.op_id).unwrap();
        let mut open_now = Store::open(b).unwrap();
        let opened = |id: &str| Store::open(dir.path().join(format!("{id}.db")));
        record_answer(&mut open_now, Some("b"), "a", &sent, &Outcome::NotSent, opened).unwrap();
        assert!(!marked(&Store::open(a.clone()).unwrap(), &sent.op_id), "it never left, so it isn't taken for lost");
        assert_eq!(waiting(&a), [sent.op_id]);
    }

    #[test]
    fn a_reply_that_never_came_is_taken_as_lost_not_as_never_sent() {
        assert_eq!(arrived(Err(futures::channel::oneshot::Canceled)), Outcome::NoAnswer);
        assert_eq!(arrived(Ok(Outcome::NotSent)), Outcome::NotSent);
    }

    /// Signed in with business "b" open on the books in `dir`, with these
    /// changes queued there.
    fn queued_in_b<'a>(
        cx: &'a mut gpui::TestAppContext,
        dir: &std::path::Path,
        kinds: &[&'static str],
    ) -> (gpui::Entity<VzApp>, &'a mut gpui::VisualTestContext, Vec<Queued>) {
        let (app, cx) = signed_in(cx, dir, &["b"], "b");
        let queued = cx.update(|_, cx| {
            let a = app.read(cx);
            kinds
                .iter()
                .map(|k| outbox::push(a.store.conn(), Op { mutation: k, args: serde_json::json!({ "amount": 100 }) }).unwrap())
                .collect()
        });
        (app, cx, queued)
    }

    #[gpui::test]
    fn a_change_is_marked_in_its_books_before_it_is_sent(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (app, cx, queued) = queued_in_b(cx, dir.path(), &["loans:create"]);
        cx.update(|window, cx| app.update(cx, |app, cx| app.pump(window, cx)));
        assert!(cx.update(|_, cx| marked(&app.read(cx).store, &queued[0].op_id)), "marked before the worker has it");
        // This worker never sends: the answer says so, and the mark goes.
        cx.run_until_parked();
        let (still_marked, waiting) = cx.update(|_, cx| {
            let a = app.read(cx);
            (marked(&a.store, &queued[0].op_id), a.store.outbox_waiting().unwrap())
        });
        assert!(!still_marked);
        assert_eq!(waiting, queued);
    }

    #[gpui::test]
    fn after_a_restart_a_loan_is_kept_for_review_and_a_payment_goes_again(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (app, cx, queued) = queued_in_b(cx, dir.path(), &["loans:create", "payments:record"]);
        let (loan, pay) = (queued[0].clone(), queued[1].clone());
        // Both were on their way when the app last stopped.
        cx.update(|_, cx| {
            let a = app.read(cx);
            a.store.conn().execute("UPDATE outbox SET sent_at = 'x'", []).unwrap();
        });
        cx.update(|window, cx| app.update(cx, |app, cx| app.pump(window, cx)));
        let (refused, waiting, pay_marked) = cx.update(|_, cx| {
            let a = app.read(cx);
            (a.store.outbox_refused().unwrap(), a.store.outbox_waiting().unwrap(), marked(&a.store, &pay.op_id))
        });
        assert_eq!(refused.len(), 1);
        assert_eq!((refused[0].op_id.as_str(), &refused[0].error), (loan.op_id.as_str(), &serde_json::json!({ "code": "unknown" })));
        assert_eq!(waiting, vec![pay.clone()], "the payment goes again, with its first operation id");
        assert!(pay_marked, "and is marked again as it leaves");
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| app.read(cx).store.outbox_waiting().unwrap()), vec![pay]);
    }

    #[gpui::test]
    fn a_change_that_cant_be_marked_is_not_sent(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (app, cx, queued) = queued_in_b(cx, dir.path(), &["loans:create"]);
        // The books can be read but not written.
        cx.update(|_, cx| app.read(cx).store.conn().execute_batch("PRAGMA query_only = ON;").unwrap());
        cx.update(|window, cx| app.update(cx, |app, cx| app.pump(window, cx)));
        assert!(!cx.update(|_, cx| app.read(cx).cloud.as_ref().unwrap().sending), "nothing handed to the worker");
        cx.update(|_, cx| app.read(cx).store.conn().execute_batch("PRAGMA query_only = OFF;").unwrap());
        let (still_marked, waiting) = cx.update(|_, cx| {
            let a = app.read(cx);
            (marked(&a.store, &queued[0].op_id), a.store.outbox_waiting().unwrap())
        });
        assert!(!still_marked);
        assert_eq!(waiting, queued, "it waits as it was");
    }

    // ----- W1: "too many at once" keeps the change waiting -------------------

    #[test]
    fn too_many_at_once_is_taken_as_not_sent_and_other_refusals_stay_refusals() {
        let busy = Outcome::Refused(serde_json::json!({ "code": "rate_limited" }));
        assert_eq!(arrived(Ok(busy)), Outcome::NotSent, "the cloud recorded nothing");
        let stale = Outcome::Refused(serde_json::json!({ "code": "stale" }));
        assert_eq!(arrived(Ok(stale.clone())), stale, "still put aside for a person");
    }

    #[gpui::test]
    fn a_change_turned_away_for_too_many_at_once_waits_and_goes_again_later(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        // A loan (recorded again if it arrived twice) and a payment.
        let (app, cx, queued) = queued_in_b(cx, dir.path(), &["loans:create", "payments:record"]);
        for q in &queued {
            // On its way, then the cloud says "too many at once".
            cx.update(|window, cx| {
                app.update(cx, |app, cx| {
                    app.store.outbox_mark_sent(&q.op_id).unwrap();
                    app.cloud.as_mut().unwrap().sending = true;
                    let busy = arrived(Ok(Outcome::Refused(serde_json::json!({ "code": "rate_limited" }))));
                    app.answer_arrived("b", q, busy, |_| anyhow::bail!("not needed"), window, cx);
                })
            });
            let (sending, marked_now, waiting, refused) = cx.update(|_, cx| {
                let a = app.read(cx);
                (
                    a.cloud.as_ref().unwrap().sending,
                    marked(&a.store, &q.op_id),
                    a.store.outbox_waiting().unwrap(),
                    a.store.outbox_refused().unwrap(),
                )
            });
            assert!(!sending, "{}: not sent again at once", q.op.mutation);
            assert!(!marked_now, "{}: not taken for lost", q.op.mutation);
            assert!(refused.is_empty(), "{}: not put aside", q.op.mutation);
            assert_eq!(waiting, queued, "{}: waits with the same id and arguments", q.op.mutation);
        }
        // The next chance sends the oldest again.
        cx.update(|window, cx| app.update(cx, |app, cx| app.pump(window, cx)));
        assert!(cx.update(|_, cx| marked(&app.read(cx).store, &queued[0].op_id)));
        cx.run_until_parked();
        // Accepted then: recorded once, gone from the queue.
        cx.update(|window, cx| {
            app.update(cx, |app, cx| {
                app.store.outbox_mark_sent(&queued[0].op_id).unwrap();
                app.cloud.as_mut().unwrap().sending = true;
                let ok = Outcome::Accepted(serde_json::json!({ "loanId": "l9" }));
                app.answer_arrived("b", &queued[0], ok, |_| anyhow::bail!("not needed"), window, cx);
            })
        });
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| app.read(cx).store.outbox_waiting().unwrap()), vec![queued[1].clone()]);
        // Any other refusal is still put aside for a person.
        cx.update(|window, cx| {
            app.update(cx, |app, cx| {
                app.store.outbox_mark_sent(&queued[1].op_id).unwrap();
                app.cloud.as_mut().unwrap().sending = true;
                let stale = arrived(Ok(Outcome::Refused(serde_json::json!({ "code": "stale" }))));
                app.answer_arrived("b", &queued[1], stale, |_| anyhow::bail!("not needed"), window, cx);
            })
        });
        let refused = cx.update(|_, cx| app.read(cx).store.outbox_refused().unwrap());
        assert_eq!(refused.iter().map(|r| r.op_id.as_str()).collect::<Vec<_>>(), [queued[1].op_id.as_str()]);
    }

    // ----- C3: an outdated build stops sending; a later "fine" resumes -------

    fn told(app: &gpui::Entity<VzApp>, cx: &mut gpui::VisualTestContext, ev: Event) {
        cx.update(|window, cx| app.update(cx, |app, cx| app.on_cloud_event(ev, window, cx)));
    }

    #[gpui::test]
    fn while_this_build_is_too_old_nothing_is_sent_and_the_queue_is_untouched(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (app, cx, queued) = queued_in_b(cx, dir.path(), &["loans:create", "payments:record"]);
        told(&app, cx, Event::UpdateRequired { min_version: "0.17.0".into() });
        cx.update(|window, cx| app.update(cx, |app, cx| app.pump(window, cx)));
        let (sending, status, any_marked, waiting, refused) = cx.update(|_, cx| {
            let a = app.read(cx);
            (
                a.cloud.as_ref().unwrap().sending,
                a.sync_status(),
                queued.iter().any(|q| marked(&a.store, &q.op_id)),
                a.store.outbox_waiting().unwrap(),
                a.store.outbox_refused().unwrap(),
            )
        });
        assert!(!sending, "nothing handed to the worker");
        assert!(!any_marked, "nothing on its way");
        assert_eq!(status, Some(SyncStatus::UpdateRequired));
        assert_eq!(waiting, queued, "every change waits as it was");
        assert!(refused.is_empty(), "none put aside");
    }

    #[gpui::test]
    fn a_fine_answer_after_too_old_lifts_the_notice_and_sends_again(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (app, cx, queued) = queued_in_b(cx, dir.path(), &["payments:record"]);
        told(&app, cx, Event::UpdateRequired { min_version: "0.17.0".into() });
        told(&app, cx, Event::Online(false));
        // The worker asked again (a reconnect or the six-hour check) and the
        // cloud now takes this build: it reports itself online.
        told(&app, cx, Event::Online(true));
        let (notice, sent) = cx.update(|_, cx| {
            let a = app.read(cx);
            (a.cloud.as_ref().unwrap().update_required.clone(), marked(&a.store, &queued[0].op_id))
        });
        assert_eq!(notice, None, "the notice is lifted");
        assert!(sent, "the oldest change went at once");
        // This worker never sends: it waits with the same id.
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| app.read(cx).store.outbox_waiting().unwrap()), queued);
    }

    // ----- All four together: C8, B1, W1 and C3 ------------------------------

    /// The cloud, as far as this test needs it: it records each change it
    /// gets, except a repeat of an `opId` it already has, which it answers
    /// with the first result (`priorOperation`).
    #[derive(Default)]
    struct FakeCloud {
        recorded: Vec<(&'static str, serde_json::Value)>,
        first: std::collections::HashMap<String, serde_json::Value>,
    }

    impl FakeCloud {
        fn take(&mut self, h: &Handed) -> Outcome {
            let op_id = h.args["opId"].as_str().map(str::to_string);
            if let Some(first) = op_id.as_ref().and_then(|id| self.first.get(id)) {
                return Outcome::Accepted(first.clone());
            }
            self.recorded.push((h.mutation, h.args.clone()));
            let n = self.recorded.len();
            let result = match h.mutation {
                "payments:record" => serde_json::json!({ "paymentId": format!("p{n}") }),
                _ => serde_json::json!({ "loanId": format!("l{n}") }),
            };
            if let Some(id) = op_id {
                self.first.insert(id, result.clone());
            }
            Outcome::Accepted(result)
        }

        fn count(&self, mutation: &str) -> usize {
            self.recorded.iter().filter(|(m, _)| *m == mutation).count()
        }
    }

    /// Signed in to "biz1" on linked books in `dir`, its worker a stand-in.
    fn linked_app<'a>(
        cx: &'a mut gpui::TestAppContext,
        dir: &std::path::Path,
    ) -> (gpui::Entity<VzApp>, &'a mut gpui::VisualTestContext, StandIn) {
        let (app, cx) = signed_in(cx, dir, &["biz1"], "biz1");
        let handed = cx.update(|_, cx| {
            app.update(cx, |app, _| {
                app.store.apply_cloud(&crate::sync::replica::tests::snap(crate::sync::replica::tests::book())).unwrap();
                let (worker, handed) = Worker::stand_in();
                app.cloud.as_mut().unwrap().worker = worker;
                handed
            })
        });
        (app, cx, handed)
    }

    /// The app stops and starts again on the same books: the worker, every
    /// answer still on its way and everything kept in memory are gone.
    fn restart(app: &gpui::Entity<VzApp>, cx: &mut gpui::VisualTestContext, dir: &std::path::Path) -> StandIn {
        cx.update(|window, cx| {
            app.update(cx, |app, cx| {
                app.cloud = None;
                app.store = Store::open(dir.join("pc.db")).unwrap();
                app.demo_gate(list(&["biz1"]), Vec::new(), window, cx);
                let c = app.cloud.as_mut().unwrap();
                c.linked = Some("biz1".into());
                let (worker, handed) = Worker::stand_in();
                c.worker = worker;
                handed
            })
        })
    }

    fn save_change(app: &gpui::Entity<VzApp>, cx: &mut gpui::VisualTestContext, change: Change) {
        cx.update(|window, cx| app.update(cx, |app, cx| app.save(change, window, cx).map(|_| ()))).unwrap();
    }

    fn a_payment() -> Change {
        let on = chrono::NaiveDate::from_ymd_opt(2026, 3, 9).unwrap();
        Change::NewPayment {
            loan_id: 3,
            amount: 100,
            fee: 0,
            on,
            notes: String::new(),
            instruction: Some(crate::domain::installments::Instruction::Auto),
            paid_with: None,
        }
    }

    fn a_loan(client_id: i64) -> Change {
        use crate::domain::loans::{Frequency, LoanTerms, Method};
        use crate::domain::money::Rate;
        let on = chrono::NaiveDate::from_ymd_opt(2026, 3, 10).unwrap();
        let terms = LoanTerms {
            principal: 1_000_000,
            rate: Rate(100_000),
            interest_period: Frequency::Monthly,
            frequency: Frequency::Monthly,
            start_date: on,
            method: Method::Declining,
            installments: Some(5),
            late_fee_rate: Rate(50_000),
        };
        let choices = crate::sync::change::LoanChoices { add_capital: 1_000_000, ..Default::default() };
        Change::NewLoan { client_id, terms, schedule: None, notes: String::new(), choices }
    }

    fn counts(app: &gpui::Entity<VzApp>, cx: &mut gpui::VisualTestContext) -> (usize, usize) {
        cx.update(|_, cx| {
            let snap = app.read(cx).store.snapshot().unwrap();
            (snap.loans.len(), snap.payments.len())
        })
    }

    /// One change through all four: saved here with its queue entry in one
    /// write (C8); marked, sent and turned away for too many at once (W1);
    /// the connection lost and back, sent again only once the cloud took
    /// this build (C3); taken by the cloud, but the app stops before the
    /// answer is written (B1). Returns the books after the restart, the
    /// stand-in worker there, and what was first handed over.
    fn through_all_four<'a>(
        cx: &'a mut gpui::TestAppContext,
        dir: &std::path::Path,
        cloud: &mut FakeCloud,
        change: impl FnOnce(&Store) -> Change,
    ) -> (gpui::Entity<VzApp>, &'a mut gpui::VisualTestContext, StandIn, Queued) {
        let (app, cx, mut handed) = linked_app(cx, dir);
        let before = counts(&app, cx);
        let change = cx.update(|_, cx| change(&app.read(cx).store));
        save_change(&app, cx, change);
        // C8: kept here and queued, together.
        let queued = cx.update(|_, cx| app.read(cx).store.outbox_waiting().unwrap());
        assert_eq!(queued.len(), 1);
        let q = queued[0].clone();
        let after = counts(&app, cx);
        assert_eq!(after.0 + after.1, before.0 + before.1 + 1, "saved here once");

        // B1: marked before it leaves.
        let first = handed.next().expect("sent at once");
        assert_eq!((first.business.as_str(), first.mutation), ("biz1", q.op.mutation));
        assert!(cx.update(|_, cx| marked(&app.read(cx).store, &q.op_id)));
        // W1: too many at once. Nothing recorded; it waits as it was.
        first.reply.send(Outcome::Refused(serde_json::json!({ "code": "rate_limited" }))).unwrap();
        cx.run_until_parked();
        let (still_marked, waiting, refused) = cx.update(|_, cx| {
            let a = app.read(cx);
            (marked(&a.store, &q.op_id), a.store.outbox_waiting().unwrap(), a.store.outbox_refused().unwrap())
        });
        assert!(!still_marked && refused.is_empty());
        assert_eq!(waiting, vec![q.clone()]);
        assert!(handed.next().is_none(), "not sent again at once");

        // C3: the cloud says this build is too old: nothing goes, even online.
        told(&app, cx, Event::UpdateRequired { min_version: "0.99.0".into() });
        cx.update(|window, cx| app.update(cx, |app, cx| app.pump(window, cx)));
        assert!(handed.next().is_none(), "nothing sent while too old");
        // The connection drops; back, the worker reports online only once
        // the cloud took this build again, which lifts the notice.
        told(&app, cx, Event::Online(false));
        cx.update(|window, cx| app.update(cx, |app, cx| app.pump(window, cx)));
        assert!(handed.next().is_none(), "nothing sent while offline");
        told(&app, cx, Event::Online(true));
        assert_eq!(cx.update(|_, cx| app.read(cx).cloud.as_ref().unwrap().update_required.clone()), None);
        let again = handed.next().expect("sent again once back");
        assert_eq!(again.args, first.args, "the same change, with the same operation id");
        // The cloud records it, but the app stops before the answer is written.
        let _ = cloud.take(&again);
        std::mem::forget(again.reply);
        assert!(cx.update(|_, cx| marked(&app.read(cx).store, &q.op_id)), "still marked on disk");

        let handed = restart(&app, cx, dir);
        assert_eq!(counts(&app, cx), after, "the books kept it");
        (app, cx, handed, q)
    }

    #[gpui::test]
    fn all_four_together_a_payment_ends_recorded_once_under_its_first_operation_id(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut cloud = FakeCloud::default();
        let (app, cx, mut handed, q) = through_all_four(cx, dir.path(), &mut cloud, |_| a_payment());
        assert_eq!(cloud.count("payments:record"), 1);
        // After the restart it goes again, with its first operation id.
        cx.update(|window, cx| app.update(cx, |app, cx| app.pump(window, cx)));
        let resent = handed.next().expect("sent again after the restart");
        assert_eq!(resent.args["opId"].as_str(), Some(q.op_id.as_str()));
        let answer = cloud.take(&resent);
        resent.reply.send(answer).unwrap();
        cx.run_until_parked();
        let (waiting, refused) = cx.update(|_, cx| {
            let a = app.read(cx);
            (a.store.outbox_waiting().unwrap(), a.store.outbox_refused().unwrap())
        });
        assert_eq!(cloud.count("payments:record"), 1, "recorded once in the cloud");
        assert!(waiting.is_empty() && refused.is_empty(), "done, nothing left to review");
        assert!(handed.next().is_none(), "and never sent again");
    }

    #[gpui::test]
    fn all_four_together_a_loan_is_never_sent_twice_and_is_kept_for_review(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut cloud = FakeCloud::default();
        let client = |s: &Store| a_loan(s.snapshot().unwrap().clients[0].id);
        let (app, cx, mut handed, q) = through_all_four(cx, dir.path(), &mut cloud, client);
        assert_eq!(cloud.count("loans:create"), 1);
        // After the restart it is not sent again: the cloud may have it.
        cx.update(|window, cx| app.update(cx, |app, cx| app.pump(window, cx)));
        cx.run_until_parked();
        assert!(handed.next().is_none(), "never sent again by itself");
        let (waiting, refused) = cx.update(|_, cx| {
            let a = app.read(cx);
            (a.store.outbox_waiting().unwrap(), a.store.outbox_refused().unwrap())
        });
        assert!(waiting.is_empty());
        assert_eq!(refused.len(), 1);
        assert_eq!((refused[0].op_id.as_str(), &refused[0].error), (q.op_id.as_str(), &serde_json::json!({ "code": "unknown" })));
        assert_eq!(cloud.count("loans:create"), 1, "recorded once in the cloud");
    }

    // ----- W7 (Q15): Move -------------------------------------------------

    /// Books with one capital entry at `path`, linked to `link` if given.
    fn books_at(path: &std::path::Path, link: Option<&str>) {
        let mut s = Store::open(path.to_path_buf()).unwrap();
        s.add_capital(
            crate::domain::portfolio::CapitalKind::Contribution,
            500_000,
            crate::utils::dates::today(),
            "",
            crate::utils::dates::today(),
        )
        .unwrap();
        drop(s);
        if let Some(business) = link {
            rusqlite::Connection::open(path)
                .unwrap()
                .execute(
                    "INSERT INTO sync_state (id, business_id, business_name, timezone, user_id, role, today, applied_at) VALUES (1, ?1, 'Cobros del Este', 'America/Santo_Domingo', 'u1', 'owner', '2026-11-04', '2026-11-04T12:00:00Z')",
                    [business],
                )
                .unwrap();
        }
    }

    /// Signed in to "biz1", its worker a stand-in, with the Move form open
    /// on the books at `source` and Move pressed.
    fn moving<'a>(
        cx: &'a mut gpui::TestAppContext,
        dir: &std::path::Path,
        source: &std::path::Path,
    ) -> (gpui::Entity<VzApp>, &'a mut gpui::VisualTestContext, StandIn, gpui::Entity<crate::ui::forms::move_books::MoveBooksForm>) {
        let (app, cx) = signed_in(cx, dir, &["biz1"], "biz1");
        let (handed, form) = cx.update(|window, cx| {
            let (worker, handed) = Worker::stand_in();
            app.update(cx, |app, _| app.cloud.as_mut().unwrap().worker = worker);
            let weak = app.downgrade();
            let source = source.to_path_buf();
            let form = cx.new(|_| crate::ui::forms::move_books::MoveBooksForm::new(weak, source));
            form.update(cx, |f, cx| f.submit(window, cx));
            (handed, form)
        });
        cx.run_until_parked();
        (app, cx, handed, form)
    }

    /// What the form says, whether the books here were marked as moved, and
    /// the business open.
    fn after_move(
        app: &gpui::Entity<VzApp>,
        form: &gpui::Entity<crate::ui::forms::move_books::MoveBooksForm>,
        cx: &mut gpui::VisualTestContext,
    ) -> (Option<String>, bool, Option<String>) {
        cx.update(|_, cx| {
            let a = app.read(cx);
            let moved = a.local_books().unwrap().pref(MOVED).unwrap();
            (form.read(cx).error_text(), moved.is_some(), a.cloud.as_ref().unwrap().linked.clone())
        })
    }

    /// Books kept only on this PC, also ones older than cloud sync, say they
    /// belong to no business (`bookBusinessId: null`), so the cloud can tell
    /// them from a build that says nothing. When the cloud refuses (another
    /// business's books), nothing changes here.
    #[gpui::test]
    fn a_move_says_its_books_belong_to_no_business_and_a_refusal_changes_nothing(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("books.db");
        books_at(&source, None);
        let before = std::fs::read(&source).unwrap();
        let (app, cx, mut handed, form) = moving(cx, dir.path(), &source);
        let call = handed.next_call().expect("the Move is sent");
        assert_eq!(call.mutation, "imports:desktopBook");
        assert_eq!(call.args.get("bookBusinessId"), Some(&serde_json::Value::Null));
        assert_eq!(call.args["bookFormat"], 2);
        let _ = call
            .reply
            .send(Outcome::Refused(serde_json::json!({ "code": "invalid", "field": "bookBusinessId", "reason": "other_business" })));
        cx.run_until_parked();
        let (said, moved, linked) = after_move(&app, &form, cx);
        assert!(said.as_deref().is_some_and(|s| s.contains("another cloud business")), "{said:?}");
        assert!(!moved, "not marked as moved");
        assert_eq!(linked.as_deref(), Some("biz1"), "no other business opened");
        assert_eq!(std::fs::read(&source).unwrap(), before, "the books here are untouched");
    }

    #[gpui::test]
    fn books_older_than_cloud_sync_say_they_belong_to_no_business(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("old.db");
        books_at(&source, None);
        rusqlite::Connection::open(&source).unwrap().execute_batch("DROP TABLE sync_state").unwrap();
        let (_, _, mut handed, _) = moving(cx, dir.path(), &source);
        let call = handed.next_call().expect("the Move is sent");
        assert_eq!(call.args.get("bookBusinessId"), Some(&serde_json::Value::Null));
    }

    /// Q15: books already linked to a cloud business are never moved into a
    /// new one; nothing is sent and the books are untouched.
    #[gpui::test]
    fn books_already_linked_to_a_business_are_never_moved(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("linked.db");
        books_at(&source, Some("b9"));
        let before = std::fs::read(&source).unwrap();
        let (app, cx, mut handed, form) = moving(cx, dir.path(), &source);
        assert!(handed.next_call().is_none(), "nothing sent");
        let (said, moved, linked) = after_move(&app, &form, cx);
        assert!(said.as_deref().is_some_and(|s| s.contains("already linked")), "{said:?}");
        assert!(!moved);
        assert_eq!(linked.as_deref(), Some("biz1"));
        assert!(!cx.update(|_, cx| form.read(cx).is_busy()));
        assert_eq!(std::fs::read(&source).unwrap(), before);
    }

    /// A link that can't be read stops the Move before anything is sent,
    /// and the offer isn't made: never moved as if it belonged to no one.
    #[gpui::test]
    fn books_whose_link_cant_be_read_are_never_moved(cx: &mut gpui::TestAppContext) {
        use gpui_kit::component::WindowExt as _;
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("pc.db");
        books_at(&source, Some("b9"));
        // Damaged on disk: the file's own check would refuse it.
        let damage = rusqlite::Connection::open(&source).unwrap();
        damage.execute_batch("PRAGMA ignore_check_constraints = ON; UPDATE sync_state SET today = 'someday';").unwrap();
        drop(damage);
        assert!(crate::sync::replica::file_link(&source).is_err());
        let before = std::fs::read(&source).unwrap();
        let (app, cx, mut handed, form) = moving(cx, dir.path(), &source);
        assert!(handed.next_call().is_none(), "nothing sent");
        let (said, moved, _) = after_move(&app, &form, cx);
        assert!(said.is_some());
        assert!(!moved);
        assert_eq!(std::fs::read(&source).unwrap(), before);
        cx.update(|window, cx| {
            window.close_dialog(cx);
            app.update(cx, |app, cx| {
                app.cloud.as_mut().unwrap().move_offered = false;
                app.offer_move(window, cx);
            })
        });
        cx.run_until_parked();
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)), "no offer");
    }

    // ----- W8 (S6): the two-step restore ----------------------------------

    /// Signed in to "biz1" as its Owner, its worker a stand-in, with the
    /// restore form open on a backup of these books. The books are in
    /// `dir/data`, so the safety copies go to `dir/backups`, never outside.
    fn restoring<'a>(
        cx: &'a mut gpui::TestAppContext,
        dir: &std::path::Path,
    ) -> (gpui::Entity<VzApp>, &'a mut gpui::VisualTestContext, StandIn, gpui::Entity<crate::ui::forms::restore::RestoreForm>) {
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let (app, cx, handed) = linked_app(cx, &data);
        let backup = dir.join("backup.db");
        let form = cx.update(|window, cx| {
            app.read(cx).store.backup_to(&backup).unwrap();
            let weak = app.downgrade();
            cx.new(|cx| {
                crate::ui::forms::restore::RestoreForm::new(
                    weak,
                    backup,
                    "biz1".into(),
                    "Préstamos Uno".into(),
                    crate::sync::import::Counts::default(),
                    window,
                    cx,
                )
            })
        });
        cx.run_until_parked();
        (app, cx, handed, form)
    }

    /// The preview the cloud is asked for, answered with `answer`.
    fn previewed(handed: &mut StandIn, cx: &mut gpui::VisualTestContext, answer: Outcome) -> serde_json::Value {
        let ask = handed.next_ask().expect("the preview is asked for");
        assert_eq!(ask.mutation, "imports:restorePreview");
        let args = ask.args.clone();
        let _ = ask.reply.send(answer);
        cx.run_until_parked();
        args
    }

    /// The name typed and Restore pressed.
    fn press_restore(form: &gpui::Entity<crate::ui::forms::restore::RestoreForm>, cx: &mut gpui::VisualTestContext) {
        cx.update(|window, cx| {
            let input = form.read(cx).confirm.clone();
            input.update(cx, |s, cx| s.set_value("Préstamos Uno", window, cx));
            form.update(cx, |f, cx| f.submit(window, cx));
        });
        cx.run_until_parked();
    }

    fn form_says(form: &gpui::Entity<crate::ui::forms::restore::RestoreForm>, cx: &mut gpui::VisualTestContext) -> String {
        cx.update(|_, cx| form.read(cx).error_text()).unwrap_or_default()
    }

    /// S6: the cloud works out the changes first; the restore sends them
    /// back unchanged with the backup's business and an operation id.
    #[gpui::test]
    fn a_restore_is_previewed_then_sent_with_what_the_owner_saw(cx: &mut gpui::TestAppContext) {
        use crate::sync::restore::tests::answer;
        let dir = tempfile::tempdir().unwrap();
        let (app, cx, mut handed, form) = restoring(cx, dir.path());
        let args = previewed(&mut handed, cx, Outcome::Accepted(answer(0)));
        assert_eq!(args["businessId"], "biz1");
        assert!(args["book"]["loans"].is_array());
        press_restore(&form, cx);
        let call = handed.next_call().expect("the restore is sent");
        assert_eq!(call.mutation, "imports:restoreBook");
        assert_eq!(call.args["acknowledged"], answer(0)["changes"]);
        assert_eq!(call.args["book"], args["book"], "the same backup as previewed");
        assert_eq!((call.args["bookBusinessId"].as_str(), call.args["bookFormat"].as_i64()), (Some("biz1"), Some(2)));
        assert_eq!(call.args["confirmName"], "Préstamos Uno");
        assert!(call.args["opId"].as_str().is_some_and(|id| !id.is_empty()));
        let _ = call.reply.send(Outcome::Accepted(serde_json::json!({ "copyId": "c1", "duplicate": false })));
        cx.run_until_parked();
        let said = app.read_with(cx, |a, _| a.toasts.borrow().shown.iter().map(|t| t.1.to_string()).collect::<Vec<_>>());
        assert!(said.iter().any(|t| t.starts_with("Restored.")), "{said:?}");
        let copies = std::fs::read_dir(dir.path().join("backups")).unwrap().count();
        assert_eq!(copies, 1, "a copy of the books as they were, first");
    }

    /// A lost answer may mean it was restored: trying again sends the same
    /// operation id, so the cloud returns the first result instead of
    /// restoring twice.
    #[gpui::test]
    fn a_lost_answer_is_tried_again_with_the_same_operation_id(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (_, cx, mut handed, form) = restoring(cx, dir.path());
        previewed(&mut handed, cx, Outcome::Accepted(crate::sync::restore::tests::answer(0)));
        press_restore(&form, cx);
        let first = handed.next_call().expect("sent");
        let op_id = first.args["opId"].clone();
        drop(first);
        cx.run_until_parked();
        assert!(form_says(&form, cx).contains("won't be done twice"), "{}", form_says(&form, cx));
        press_restore(&form, cx);
        let again = handed.next_call().expect("sent again");
        assert_eq!(again.args["opId"], op_id);
        assert!(handed.next_ask().is_none(), "not previewed again");
    }

    /// The books changed after the preview: the cloud refuses (`stale`),
    /// the form previews again, and the next restore acknowledges the new
    /// changes.
    #[gpui::test]
    fn books_changed_since_the_preview_are_previewed_again(cx: &mut gpui::TestAppContext) {
        use crate::sync::restore::tests::answer;
        let dir = tempfile::tempdir().unwrap();
        let (_, cx, mut handed, form) = restoring(cx, dir.path());
        previewed(&mut handed, cx, Outcome::Accepted(answer(0)));
        press_restore(&form, cx);
        let first = handed.next_call().expect("sent");
        let op_id = first.args["opId"].clone();
        let _ = first.reply.send(Outcome::Refused(serde_json::json!({ "code": "stale", "field": "acknowledged" })));
        cx.run_until_parked();
        assert!(form_says(&form, cx).contains("changed after you reviewed"), "{}", form_says(&form, cx));
        let mut newer = answer(0);
        newer["changes"]["clients"]["back"] = serde_json::json!([11]);
        previewed(&mut handed, cx, Outcome::Accepted(newer.clone()));
        press_restore(&form, cx);
        let again = handed.next_call().expect("sent again");
        assert_eq!(again.args["acknowledged"], newer["changes"]);
        assert_eq!(again.args["opId"], op_id, "nothing was restored under it");
    }

    /// Refused for something a fresh look settles: the backup is read again
    /// (for today's date) and previewed again, and the next restore goes
    /// with the same operation id (nothing was restored under it).
    /// `says` while it looks again; after a clean look the message stays
    /// only if `kept`.
    fn refused_then_previewed_again(cx: &mut gpui::TestAppContext, refusal: serde_json::Value, says: &str, kept: bool) {
        use crate::sync::restore::tests::answer;
        let dir = tempfile::tempdir().unwrap();
        let (_, cx, mut handed, form) = restoring(cx, dir.path());
        previewed(&mut handed, cx, Outcome::Accepted(answer(0)));
        press_restore(&form, cx);
        let first = handed.next_call().expect("sent");
        let op_id = first.args["opId"].clone();
        let _ = first.reply.send(Outcome::Refused(refusal));
        cx.run_until_parked();
        if kept {
            assert!(form_says(&form, cx).contains(says), "{}", form_says(&form, cx));
        }
        previewed(&mut handed, cx, Outcome::Accepted(answer(0)));
        assert_eq!(form_says(&form, cx).contains(says), kept, "{}", form_says(&form, cx));
        press_restore(&form, cx);
        assert_eq!(handed.next_call().expect("sent again").args["opId"], op_id);
    }

    #[gpui::test]
    fn a_restore_refused_because_the_day_changed_reads_the_backup_again(cx: &mut gpui::TestAppContext) {
        refused_then_previewed_again(cx, serde_json::json!({ "code": "import_stale" }), "The day changed", true);
    }

    #[gpui::test]
    fn a_restore_refused_for_a_waiting_collector_payment_looks_again(cx: &mut gpui::TestAppContext) {
        let refusal = serde_json::json!({ "code": "invalid", "field": "book", "reason": "collector_payment_waiting" });
        // The preview says it again while one still waits; this one found none.
        refused_then_previewed_again(cx, refusal, "waiting for confirmation", false);
    }

    /// Collector payments waiting: the Owner is told to decide them first,
    /// and nothing is sent.
    #[gpui::test]
    fn waiting_collector_payments_stop_the_restore_before_sending(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (_, cx, mut handed, form) = restoring(cx, dir.path());
        previewed(&mut handed, cx, Outcome::Accepted(crate::sync::restore::tests::answer(2)));
        assert!(form_says(&form, cx).contains("waiting for confirmation"), "{}", form_says(&form, cx));
        press_restore(&form, cx);
        assert!(handed.next_call().is_none());
    }

    /// While restores are suspended the preview says so and nothing can be
    /// sent.
    #[gpui::test]
    fn a_suspended_restore_says_so_and_sends_nothing(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (_, cx, mut handed, form) = restoring(cx, dir.path());
        previewed(&mut handed, cx, Outcome::Refused(serde_json::json!({ "code": "conflict", "reason": "restore_suspended" })));
        assert!(form_says(&form, cx).contains("isn't available yet"), "{}", form_says(&form, cx));
        press_restore(&form, cx);
        assert!(handed.next_call().is_none());
    }

    #[gpui::test]
    fn a_preview_of_an_unknown_shape_is_never_acknowledged(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (_, cx, mut handed, form) = restoring(cx, dir.path());
        previewed(&mut handed, cx, Outcome::Accepted(serde_json::json!({ "waiting": 0 })));
        assert!(!form_says(&form, cx).is_empty());
        press_restore(&form, cx);
        assert!(handed.next_call().is_none());
    }

    /// The answer is lost (the connection dropped): nothing is marked as
    /// moved, no business opens, and Move can be tried again.
    #[gpui::test]
    fn a_move_whose_answer_is_lost_changes_nothing(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("books.db");
        books_at(&source, None);
        let (app, cx, mut handed, form) = moving(cx, dir.path(), &source);
        drop(handed.next_call().expect("the Move is sent"));
        cx.run_until_parked();
        let (said, moved, linked) = after_move(&app, &form, cx);
        assert!(said.is_some());
        assert!(!moved);
        assert_eq!(linked.as_deref(), Some("biz1"));
        assert!(!cx.update(|_, cx| form.read(cx).is_busy()), "it can be tried again");
    }

    /// The offer to move this PC's books is made only for books linked to no
    /// business.
    #[gpui::test]
    fn the_move_offer_is_made_only_for_books_linked_to_no_business(cx: &mut gpui::TestAppContext) {
        use gpui_kit::component::WindowExt as _;
        for (link, offered) in [(None, true), (Some("b9"), false)] {
            let dir = tempfile::tempdir().unwrap();
            books_at(&dir.path().join("pc.db"), link);
            let (app, cx) = signed_in(cx, dir.path(), &["biz1"], "biz1");
            cx.update(|window, cx| {
                window.close_dialog(cx);
                app.update(cx, |app, cx| {
                    app.cloud.as_mut().unwrap().move_offered = false;
                    app.offer_move(window, cx);
                })
            });
            cx.run_until_parked();
            assert_eq!(cx.update(|window, cx| window.has_active_dialog(cx)), offered, "{link:?}");
        }
    }

    // W9 (U1): Drive backups hold the whole books, so they are the Owner's,
    // and only once the Owner turns them on.

    /// Linked to biz1 as `role`, with the Google connection's Drive
    /// permission as `connected` and these books' choice as `chosen`.
    fn drive_app<'a>(
        cx: &'a mut gpui::TestAppContext,
        dir: &std::path::Path,
        role: &str,
        connected: Option<bool>,
        chosen: Option<&str>,
    ) -> (gpui::Entity<VzApp>, &'a mut gpui::VisualTestContext) {
        let (app, cx, _) = linked_app(cx, dir);
        cx.update(|_, cx| {
            app.update(cx, |app, _| {
                let mut b = replica::tests::book();
                b["me"]["role"] = serde_json::json!(role);
                app.store.apply_cloud(&replica::tests::snap(b)).unwrap();
                app.store.set_pref("drive_backups", chosen).unwrap();
                app.cloud.as_mut().unwrap().drive.connected = connected;
            })
        });
        (app, cx)
    }

    /// B3 Q9 slice 5a: the count of old plain copies in Drive is the
    /// Owner's only; others never see it or the button.
    #[gpui::test]
    fn only_the_owner_sees_old_plain_copies(cx: &mut gpui::TestAppContext) {
        for (role, seen) in [("owner", 4), ("admin", 0), ("collector", 0)] {
            let dir = tempfile::tempdir().unwrap();
            let (app, cx) = drive_app(cx, dir.path(), role, Some(true), Some("on"));
            let plain = cx.update(|_, cx| {
                app.update(cx, |app, _| {
                    app.store.set_pref("drive_plain", Some("4")).unwrap();
                    app.drive_plain()
                })
            });
            assert_eq!(plain, seen, "{role}");
        }
    }

    // ----- B3 Q9: restoring an encrypted Drive copy --------------------------

    use gpui_kit::component::WindowExt as _;

    /// Signed in to "biz1" as its Owner (`linked_app`), copies decrypted into
    /// `dir/temp`, and an encrypted copy of these books, as `business`'s
    /// with `code`, at `dir/copy.acvb`.
    fn with_copy<'a>(
        cx: &'a mut gpui::TestAppContext,
        dir: &std::path::Path,
        business: &str,
        code: &crate::sync::encrypted::RecoveryCode,
    ) -> (gpui::Entity<VzApp>, &'a mut gpui::VisualTestContext, StandIn, std::path::PathBuf) {
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let (app, cx, handed) = linked_app(cx, &data);
        cx.update(|_, cx| {
            app.update(cx, |app, _| {
                let mut b = replica::tests::book();
                b["me"]["role"] = serde_json::json!("owner");
                app.store.apply_cloud(&replica::tests::snap(b)).unwrap();
            })
        });
        crate::app::drive_restore::tests::decrypt_into(&dir.join("temp"));
        let plain = dir.join("plain.db");
        cx.update(|_, cx| app.read(cx).store.backup_to(&plain).unwrap());
        let copy = dir.join("copy.acvb");
        crate::app::drive_restore::tests::copy_at(&copy, business, code, &std::fs::read(&plain).unwrap());
        (app, cx, handed, copy)
    }

    /// How many decrypted copies are in the test's temp folder.
    fn decrypted_here(dir: &std::path::Path) -> usize {
        std::fs::read_dir(dir.join("temp")).map(|d| d.count()).unwrap_or(0)
    }

    /// Restore, with the file at `path` picked.
    fn pick_to_restore(app: &gpui::Entity<VzApp>, cx: &mut gpui::VisualTestContext, path: &std::path::Path) {
        cx.update(|window, cx| app.update(cx, |a, cx| a.restore_file(path.to_path_buf(), window, cx)));
        cx.run_until_parked();
    }

    /// The restore's preview, once asked for (the Owner's support notice
    /// asks the cloud too), answered with no changes.
    fn restore_previewed(handed: &mut StandIn, cx: &mut gpui::VisualTestContext) -> serde_json::Value {
        loop {
            let ask = handed.next_ask().expect("the preview is asked for");
            if ask.mutation == "imports:restorePreview" {
                let args = ask.args.clone();
                let _ = ask.reply.send(Outcome::Accepted(crate::sync::restore::tests::answer(0)));
                cx.run_until_parked();
                return args;
            }
        }
    }

    /// Whether the restore's preview was asked for.
    fn restore_asked(handed: &mut StandIn) -> bool {
        std::iter::from_fn(|| handed.next_ask()).any(|a| a.mutation == "imports:restorePreview")
    }

    fn toasts(app: &gpui::Entity<VzApp>, cx: &mut gpui::VisualTestContext) -> Vec<String> {
        app.read_with(cx, |a, _| a.toasts.borrow().shown.iter().map(|t| t.1.to_string()).collect())
    }

    /// With this PC's key, a copy opens straight into the two-step restore
    /// (S6) of the business open here; its decrypted books go when the
    /// window closes.
    #[gpui::test]
    fn an_encrypted_copy_opens_with_this_pcs_key_for_the_two_step_restore(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let code = crate::sync::encrypted::RecoveryCode::generate().unwrap();
        crate::sync::vault::save_drive_code("biz1", &code).unwrap();
        let (app, cx, mut handed, copy) = with_copy(cx, dir.path(), "biz1", &code);
        pick_to_restore(&app, cx, &copy);
        let args = restore_previewed(&mut handed, cx);
        assert_eq!(args["businessId"], "biz1");
        assert!(args["book"]["loans"].as_array().is_some_and(|l| !l.is_empty()), "the copy's books");
        assert_eq!(decrypted_here(dir.path()), 1);
        cx.update(|window, cx| window.close_dialog(cx));
        cx.run_until_parked();
        assert_eq!(decrypted_here(dir.path()), 0, "deleted with the window");
    }

    /// The date sent and shown is the one inside the copy (authenticated),
    /// never the file's (a download's date).
    #[gpui::test]
    fn a_decrypted_copy_restores_with_the_date_it_was_made(cx: &mut gpui::TestAppContext) {
        use crate::app::drive_restore::{Opened, open_copy};
        let dir = tempfile::tempdir().unwrap();
        let code = crate::sync::encrypted::RecoveryCode::generate().unwrap();
        let (app, cx, mut handed, copy) = with_copy(cx, dir.path(), "biz1", &code);
        let Ok(Opened::Plain(opened)) = open_copy(&copy, "biz1", std::slice::from_ref(&code), &dir.path().join("temp")) else {
            panic!("opened")
        };
        let made = opened.made().with_timezone(&chrono::Local).format("%Y-%m-%d").to_string();
        let form = cx.update(|window, cx| {
            let (weak, path) = (app.downgrade(), opened.path().to_path_buf());
            cx.new(|cx| {
                crate::ui::forms::restore::RestoreForm::new(
                    weak,
                    path,
                    "biz1".into(),
                    "Préstamos Uno".into(),
                    crate::sync::import::Counts::default(),
                    window,
                    cx,
                )
                .decrypted(opened)
            })
        });
        cx.run_until_parked();
        restore_previewed(&mut handed, cx);
        press_restore(&form, cx);
        let call = handed.next_call().expect("the restore is sent");
        assert_eq!(call.args["backupDate"], made.as_str());
        assert_ne!(made, chrono::Local::now().format("%Y-%m-%d").to_string());
    }

    /// Made with a key this PC doesn't have: the key is asked for, checked
    /// against the copy before anything is decrypted, and opens that copy
    /// only: it is never kept (the owner's call, 2026-12-03).
    #[gpui::test]
    fn a_key_this_pc_lacks_is_asked_for_checked_and_opens_that_copy_only(cx: &mut gpui::TestAppContext) {
        use crate::sync::encrypted::RecoveryCode;
        let dir = tempfile::tempdir().unwrap();
        let code = RecoveryCode::generate().unwrap();
        let (app, cx, mut handed, copy) = with_copy(cx, dir.path(), "biz1", &code);
        // Drive backups on but waiting for a key (B3 Q9's pause).
        cx.update(|_, cx| app.update(cx, |a, _| a.store.set_pref("drive_backups", Some("on")).unwrap()));
        pick_to_restore(&app, cx, &copy);
        assert!(cx.update(|window, cx| window.has_active_dialog(cx)), "the key is asked for");
        assert!(!restore_asked(&mut handed));
        assert_eq!(decrypted_here(dir.path()), 0);
        let key_id = code.key("biz1").id();
        let form = cx.update(|window, cx| {
            let weak = app.downgrade();
            let path = copy.clone();
            cx.new(|cx| crate::ui::forms::backup_key::BackupKeyForm::new(weak, path, "biz1".into(), key_id, window, cx))
        });
        let typed = |text: String, cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| {
                let input = form.read(cx).typed.clone();
                input.update(cx, |s, cx| s.set_value(text, window, cx));
                form.update(cx, |f, cx| f.submit(window, cx));
            });
            cx.run_until_parked();
        };
        typed(RecoveryCode::generate().unwrap().shown(), cx);
        assert!(form.read_with(cx, |f, _| f.error.clone()).is_some_and(|e| e.contains("doesn't open this backup")));
        assert!(!restore_asked(&mut handed), "a wrong key opens nothing");
        assert_eq!(decrypted_here(dir.path()), 0);
        assert!(crate::sync::vault::drive_code("biz1").is_none());
        typed(code.shown(), cx);
        restore_previewed(&mut handed, cx);
        assert!(crate::sync::vault::drive_code("biz1").is_none(), "never kept");
        assert!(cx.update(|_, cx| !app.read(cx).drive_on()), "Drive backups stay as they were");
    }

    /// Another key kept here is never touched by one typed for a restore.
    #[gpui::test]
    fn a_key_typed_for_a_restore_never_replaces_another_kept_here(cx: &mut gpui::TestAppContext) {
        use crate::sync::encrypted::RecoveryCode;
        let dir = tempfile::tempdir().unwrap();
        let (code, kept) = (RecoveryCode::generate().unwrap(), RecoveryCode::generate().unwrap());
        crate::sync::vault::save_drive_code("biz1", &kept).unwrap();
        let (app, cx, mut handed, copy) = with_copy(cx, dir.path(), "biz1", &code);
        pick_to_restore(&app, cx, &copy);
        assert!(!restore_asked(&mut handed), "this PC's key doesn't open it");
        cx.update(|window, cx| {
            window.close_dialog(cx);
            let typed = RecoveryCode::from_secret(*code.secret());
            app.update(cx, |a, cx| a.open_encrypted(copy.clone(), "biz1".into(), vec![typed], true, window, cx));
        });
        cx.run_until_parked();
        restore_previewed(&mut handed, cx);
        assert_eq!(crate::sync::vault::drive_code("biz1").map(|c| *c.secret()), Some(*kept.secret()));
    }

    /// Only the Owner restores: an Admin's pick opens nothing, and a copy
    /// still being read when the person stops being the Owner goes no
    /// further (its decrypted books are deleted).
    #[gpui::test]
    fn only_the_owner_opens_an_encrypted_copy(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let code = crate::sync::encrypted::RecoveryCode::generate().unwrap();
        crate::sync::vault::save_drive_code("biz1", &code).unwrap();
        let (app, cx, mut handed, copy) = with_copy(cx, dir.path(), "biz1", &code);
        let as_role = |role: &str, app: &mut VzApp| {
            let mut b = replica::tests::book();
            b["me"]["role"] = serde_json::json!(role);
            app.store.apply_cloud(&replica::tests::snap(b)).unwrap();
            app.cloud.as_mut().unwrap().last = None;
        };
        cx.update(|_, cx| app.update(cx, |a, _| as_role("admin", a)));
        pick_to_restore(&app, cx, &copy);
        assert!(toasts(&app, cx).iter().any(|t| t.contains("Only the Owner")), "{:?}", toasts(&app, cx));
        cx.update(|window, cx| {
            app.update(cx, |a, cx| {
                as_role("owner", a);
                a.restore_file(copy.clone(), window, cx);
                as_role("admin", a);
            })
        });
        cx.run_until_parked();
        assert!(!restore_asked(&mut handed), "nothing asked of the cloud");
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
        assert_eq!(decrypted_here(dir.path()), 0);
    }

    /// Another business's copy, even with its key here, and a changed copy
    /// never open: nothing is decrypted or asked of the cloud.
    #[gpui::test]
    fn a_copy_of_another_business_or_a_changed_copy_never_opens(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let code = crate::sync::encrypted::RecoveryCode::generate().unwrap();
        crate::sync::vault::save_drive_code("biz1", &code).unwrap();
        crate::sync::vault::save_drive_code("biz2", &code).unwrap();
        let (app, cx, mut handed, copy) = with_copy(cx, dir.path(), "biz2", &code);
        pick_to_restore(&app, cx, &copy);
        assert!(toasts(&app, cx).iter().any(|t| t.contains("another business")), "{:?}", toasts(&app, cx));
        let plain = dir.path().join("plain.db");
        crate::app::drive_restore::tests::copy_at(&copy, "biz1", &code, &std::fs::read(&plain).unwrap());
        let mut changed = std::fs::read(&copy).unwrap();
        let last = changed.len() - 1;
        changed[last] ^= 1;
        std::fs::write(&copy, changed).unwrap();
        pick_to_restore(&app, cx, &copy);
        assert!(toasts(&app, cx).iter().any(|t| t.contains("changed or damaged")), "{:?}", toasts(&app, cx));
        assert!(!restore_asked(&mut handed), "nothing asked of the cloud");
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
        assert_eq!(decrypted_here(dir.path()), 0);
    }

    /// The role, whether backups go to Drive, and whether the Drive card
    /// says they no longer start by themselves.
    fn drive_state(app: &gpui::Entity<VzApp>, cx: &mut gpui::VisualTestContext) -> (Option<Role>, bool, bool) {
        cx.update(|_, cx| {
            let a = app.read(cx);
            (a.role(), a.drive_on(), a.drive_was_automatic())
        })
    }

    /// The test books' business (`replica::tests::book`) with a recovery
    /// code kept on this PC (tests keep it in memory, never in Windows).
    fn with_drive_code() {
        crate::sync::vault::save_drive_code("biz1", &crate::sync::encrypted::RecoveryCode::from_secret([7; 16])).unwrap();
    }

    #[gpui::test]
    fn drive_backups_wait_for_the_owner_to_turn_them_on(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        with_drive_code();
        // On by themselves before: Google connected, never chosen.
        let (app, cx) = drive_app(cx, dir.path(), "owner", Some(true), None);
        assert_eq!(drive_state(&app, cx), (Some(Role::Owner), false, true));
        for (chosen, on) in [(Some("on"), true), (Some("off"), false)] {
            cx.update(|_, cx| app.update(cx, |app, _| app.store.set_pref("drive_backups", chosen).unwrap()));
            assert_eq!(drive_state(&app, cx), (Some(Role::Owner), on, false), "{chosen:?}");
        }
        // Never connected and never chosen: off, with nothing to explain.
        cx.update(|_, cx| {
            app.update(cx, |app, _| {
                app.store.set_pref("drive_backups", None).unwrap();
                app.cloud.as_mut().unwrap().drive.connected = Some(false);
            })
        });
        assert_eq!(drive_state(&app, cx), (Some(Role::Owner), false, false));
    }

    /// B3 Q9: Drive backups that were on before encryption pause until the
    /// Owner sets up a recovery key; no copy goes up without one, and the
    /// Owner reads why on the Drive card. Others can't back up at all.
    #[gpui::test]
    fn drive_backups_that_were_on_pause_until_a_recovery_key_is_set_up(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (app, cx) = drive_app(cx, dir.path(), "owner", Some(true), Some("on"));
        let state = |app: &gpui::Entity<VzApp>, cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| {
                let a = app.read(cx);
                (a.drive_on(), a.drive_needs_key(), a.drive_notice().is_some())
            })
        };
        assert_eq!(state(&app, cx), (false, true, true), "paused, and the Owner is told");
        // Not only on the Drive card: the account panel and its ring say so too.
        let notice = cx.update(|_, cx| app.read(cx).drive_notice().unwrap().to_string());
        let (sev, lines) = cx.update(|_, cx| app.read(cx).status_lines());
        assert_eq!((sev, lines.contains(&notice)), (3, true), "the ring turns red with the notice");
        cx.update(|window, cx| app.update(cx, |app, cx| app.drive_backup(false, window, cx)));
        let (uploading, error) = cx.update(|_, cx| {
            let d = &app.read(cx).cloud.as_ref().unwrap().drive;
            (d.uploading, d.error.is_some())
        });
        assert_eq!((uploading, error), (false, true), "nothing goes up without a key");
        with_drive_code();
        cx.update(|_, cx| app.read(cx).drive_code_changed());
        assert_eq!(state(&app, cx), (true, false, false), "with the key on this PC, backups go");
        let lines = cx.update(|_, cx| app.read(cx).status_lines().1);
        assert!(!lines.contains(&notice), "the notice goes once the key is here");
        for role in ["admin", "manager", "accountant", "collector"] {
            let dir = tempfile::tempdir().unwrap();
            let (app, cx) = drive_app(cx, dir.path(), role, Some(true), Some("on"));
            assert_eq!(state(&app, cx), (false, false, false), "{role}");
            let lines = cx.update(|_, cx| app.read(cx).status_lines().1);
            assert!(!lines.contains(&notice), "{role}: only the Owner is told");
        }
    }

    /// What goes to Drive is the books, encrypted for this business: it opens
    /// with the business's key into the same books, and no plain copy is
    /// left in the temp folder.
    #[gpui::test]
    fn a_drive_copy_is_the_books_encrypted_and_no_plain_copy_stays(cx: &mut gpui::TestAppContext) {
        use crate::sync::encrypted::{RecoveryCode, decrypt};
        let dir = tempfile::tempdir().unwrap();
        let (app, cx) = drive_app(cx, dir.path(), "owner", Some(true), Some("on"));
        let temp = dir.path().join("acervus-drive-test.db");
        let key = RecoveryCode::from_secret([7; 16]).key("biz1");
        let clients = |c: &rusqlite::Connection| c.query_row("SELECT COUNT(*) FROM clients", [], |r| r.get::<_, i64>(0)).unwrap();
        let before = cx.update(|_, cx| {
            let a = app.read(cx);
            a.store.backup_to(&temp).unwrap();
            clients(a.store.conn())
        });
        let copy = crate::app::drive::encrypt_file(&temp, &key, "biz1").unwrap();
        assert!(!temp.exists(), "the plain copy is deleted");
        assert_eq!(copy.header().business, "biz1");
        let plain = decrypt(&key, "biz1", copy.bytes()).unwrap();
        assert!(plain.starts_with(b"SQLite format 3\0"));
        let opened = dir.path().join("opened.db");
        std::fs::write(&opened, &plain).unwrap();
        assert_eq!(clients(&rusqlite::Connection::open(&opened).unwrap()), before);
        assert!(before > 0);
    }

    #[gpui::test]
    fn only_the_owner_backs_up_to_drive(cx: &mut gpui::TestAppContext) {
        let roles = [("admin", Role::Admin), ("manager", Role::Manager), ("accountant", Role::Accountant), ("collector", Role::Collector)];
        for (role, read) in roles {
            let dir = tempfile::tempdir().unwrap();
            // Turned on on this PC before, with Google connected.
            let (app, cx) = drive_app(cx, dir.path(), role, Some(true), Some("on"));
            assert_eq!(drive_state(&app, cx), (Some(read), false, false), "{role}");
        }
    }

    #[gpui::test]
    fn only_the_owner_can_turn_drive_backups_on(cx: &mut gpui::TestAppContext) {
        // With the recovery key on this PC (without it, see
        // `turning_on_without_a_recovery_key_leaves_backups_off`).
        with_drive_code();
        for (role, turned_on) in [("owner", true), ("admin", false), ("collector", false)] {
            let dir = tempfile::tempdir().unwrap();
            let (app, cx) = drive_app(cx, dir.path(), role, Some(true), Some("off"));
            cx.update(|window, cx| {
                app.update(cx, |app, cx| {
                    // Stops before the upload itself: there is no Google here.
                    app.cloud.as_mut().unwrap().drive.uploading = true;
                    app.turn_on_drive(window, cx);
                })
            });
            let chosen = cx.update(|_, cx| app.read(cx).store.pref("drive_backups").unwrap());
            assert_eq!(chosen.as_deref(), Some(if turned_on { "on" } else { "off" }), "{role}");
        }
    }

    // ----- B3 Q9 5b: the cloud names the Drive key ---------------------------

    /// Signed in to "biz1" as its Owner with Google connected, Drive backups
    /// `chosen`, and the stand-in cloud to answer.
    fn owner_with_cloud<'a>(
        cx: &'a mut gpui::TestAppContext,
        dir: &std::path::Path,
        chosen: &str,
    ) -> (gpui::Entity<VzApp>, &'a mut gpui::VisualTestContext, StandIn) {
        let (app, cx, handed) = linked_app(cx, dir);
        cx.update(|_, cx| {
            app.update(cx, |app, _| {
                let mut b = replica::tests::book();
                b["me"]["role"] = serde_json::json!("owner");
                app.store.apply_cloud(&replica::tests::snap(b)).unwrap();
                app.store.set_pref("drive_backups", Some(chosen)).unwrap();
                app.cloud.as_mut().unwrap().drive.connected = Some(true);
            })
        });
        (app, cx, handed)
    }

    fn drive_error_now(app: &gpui::Entity<VzApp>, cx: &mut gpui::VisualTestContext) -> (bool, Option<String>) {
        cx.update(|_, cx| {
            let c = app.read(cx).cloud.as_ref().unwrap();
            (c.drive.uploading, c.drive.error.clone())
        })
    }

    /// Back up now with no key named yet: this PC's key is registered at
    /// generation 0, the cloud is asked again, and only its naming this
    /// PC's key lets the copy go (here it stops before Google). Naming
    /// another key then pauses Drive uploads instead.
    #[gpui::test]
    fn the_first_key_is_registered_then_confirmed_before_a_copy_goes(cx: &mut gpui::TestAppContext) {
        with_drive_code();
        let mine = crate::sync::encrypted::RecoveryCode::from_secret([7; 16]).key("biz1").id();
        for (confirmed, paused) in [(mine.clone(), false), ("ffffffffffff".to_string(), true)] {
            let dir = tempfile::tempdir().unwrap();
            let (app, cx, mut handed) = owner_with_cloud(cx, dir.path(), "on");
            cx.update(|window, cx| app.update(cx, |app, cx| app.drive_backup(false, window, cx)));
            let ask = handed.next_ask().expect("the key is asked about first");
            assert_eq!((ask.mutation, ask.args.clone()), ("driveKeys:active", serde_json::json!({ "businessId": "biz1" })));
            ask.reply.send(Outcome::Accepted(serde_json::Value::Null)).unwrap();
            cx.run_until_parked();
            let call = handed.next_call().expect("this PC's key is registered");
            assert_eq!(call.mutation, "driveKeys:setActive");
            assert_eq!(call.args, serde_json::json!({ "businessId": "biz1", "keyId": mine, "expectedGeneration": 0 }));
            call.reply.send(Outcome::Accepted(serde_json::json!({ "generation": 1 }))).unwrap();
            cx.run_until_parked();
            let again = handed.next_ask().expect("asked again after registering");
            assert_eq!(again.mutation, "driveKeys:active");
            again.reply.send(Outcome::Accepted(serde_json::json!({ "keyId": confirmed, "generation": 1 }))).unwrap();
            cx.run_until_parked();
            let (uploading, error) = drive_error_now(&app, cx);
            assert!(!uploading);
            assert_eq!(error.is_some_and(|e| e.contains("another recovery key")), paused, "{confirmed}");
            assert!(handed.next_call().is_none(), "never registered twice");
        }
    }

    /// Turning Drive backups on with no key on this PC: the cloud is asked
    /// first. A key it names is asked for; none named looks in Drive; no
    /// answer or a refusal sets nothing up and says why.
    #[gpui::test]
    fn turning_on_asks_the_cloud_which_key_first(cx: &mut gpui::TestAppContext) {
        let named = serde_json::json!({ "keyId": "0a1b2c3d4e5f", "generation": 2 });
        for (answer, asked, said) in [
            (Some(Outcome::Accepted(named)), true, None),
            // Looks in Drive (no Google here: nothing more).
            (Some(Outcome::Accepted(serde_json::Value::Null)), false, None),
            (Some(Outcome::Refused(serde_json::json!({ "code": "forbidden" }))), false, Some("couldn't confirm")),
            (Some(Outcome::Accepted(serde_json::json!({ "keyId": "x" }))), false, Some("couldn't confirm")),
            (None, false, Some("connection")),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let (app, cx, mut handed) = owner_with_cloud(cx, dir.path(), "off");
            cx.update(|window, cx| app.update(cx, |app, cx| app.turn_on_drive(window, cx)));
            let ask = handed.next_ask().expect("the cloud is asked first");
            assert_eq!(ask.mutation, "driveKeys:active");
            match answer.clone() {
                Some(outcome) => ask.reply.send(outcome).unwrap(),
                None => drop(ask.reply),
            }
            cx.run_until_parked();
            assert_eq!(cx.update(|window, cx| window.has_active_dialog(cx)), asked, "{answer:?}");
            let (_, error) = drive_error_now(&app, cx);
            match said {
                Some(words) => assert!(error.as_deref().is_some_and(|e| e.to_lowercase().contains(words)), "{error:?}"),
                None => assert_eq!(error, None, "{answer:?}"),
            }
            assert!(crate::sync::vault::drive_code("biz1").is_none(), "nothing kept");
            assert!(!cx.update(|_, cx| app.read(cx).drive_on()));
            cx.update(|window, cx| window.close_dialog(cx));
        }
    }

    /// The key the cloud named, typed in: the cloud is asked again, and the
    /// key is kept only if it still names it (another PC may have made a
    /// new one while the dialog was open). Only the Owner, for the business
    /// open, gets that far.
    #[gpui::test]
    fn a_key_the_cloud_names_is_asked_again_before_it_is_kept(cx: &mut gpui::TestAppContext) {
        use crate::sync::encrypted::RecoveryCode;
        use crate::ui::forms::drive_key::{DriveKeyForm, Source, Start};
        let code = RecoveryCode::from_secret([6; 16]);
        let mine = code.key("biz1").id();
        for (now, kept) in [(mine.clone(), true), ("ffffffffffff".to_string(), false)] {
            let dir = tempfile::tempdir().unwrap();
            let (app, cx, mut handed) = owner_with_cloud(cx, dir.path(), "off");
            let form = cx.update(|window, cx| {
                let weak = app.downgrade();
                let start = Start::Enter { key_id: mine.clone(), from: Source::Cloud };
                cx.new(|cx| DriveKeyForm::new(weak, "biz1".into(), "Cobros del Este".into(), start, window, cx))
            });
            cx.update(|window, cx| {
                let typed = form.read(cx).typed.clone();
                typed.update(cx, |s, cx| s.set_value(code.shown(), window, cx));
                form.update(cx, |f, cx| f.submit(window, cx));
            });
            let ask = handed.next_ask().expect("asked again");
            assert_eq!((ask.mutation, ask.args.clone()), ("driveKeys:active", serde_json::json!({ "businessId": "biz1" })));
            assert!(crate::sync::vault::drive_code("biz1").is_none());
            ask.reply.send(Outcome::Accepted(serde_json::json!({ "keyId": now, "generation": 2 }))).unwrap();
            cx.run_until_parked();
            assert_eq!(crate::sync::vault::drive_code("biz1").is_some(), kept, "{now}");
            let error = cx.update(|_, cx| form.read(cx).error.clone());
            assert_eq!(error.is_some_and(|e| e.contains("changed meanwhile")), !kept);
            crate::sync::vault::forget_drive_code("biz1");
        }
        // Not the Owner: refused before anything is asked.
        let dir = tempfile::tempdir().unwrap();
        let (app, cx, mut handed) = drive_app_with(cx, dir.path(), "admin");
        let refused = cx.update(|window, cx| {
            let form = cx.new(|cx| {
                DriveKeyForm::new(
                    app.downgrade(),
                    "biz1".into(),
                    "x".into(),
                    Start::Enter { key_id: mine.clone(), from: Source::Cloud },
                    window,
                    cx,
                )
            });
            app.update(cx, |app, cx| {
                app.check_drive_key("biz1", RecoveryCode::from_secret([6; 16]), Source::Cloud, form.downgrade(), window, cx)
            })
        });
        assert!(refused.unwrap_err().contains("Owner"));
        assert!(handed.next_ask().is_none());
    }

    // ----- B3 Q9 5b-4: a new recovery key ----------------------------------

    /// The next `driveKeys:active` question; others meanwhile (the support
    /// access check) go unanswered.
    fn key_ask(handed: &mut StandIn) -> Option<crate::sync::worker::Handed> {
        std::iter::from_fn(|| handed.next_ask()).find(|h| h.mutation == "driveKeys:active")
    }

    /// Starts a new key `new` over this PC's, as the form does once the
    /// Owner typed two groups back; the form waits for the answer.
    fn rotate(
        app: &gpui::Entity<VzApp>,
        cx: &mut gpui::VisualTestContext,
        new: &crate::sync::encrypted::RecoveryCode,
    ) -> gpui::Entity<crate::ui::forms::drive_key::DriveKeyForm> {
        use crate::sync::encrypted::RecoveryCode;
        use crate::ui::forms::drive_key::{DriveKeyForm, Start};
        cx.update(|window, cx| {
            let start = Start::Rotate(RecoveryCode::from_secret(*new.secret()));
            let form = cx.new(|cx| DriveKeyForm::new(app.downgrade(), "biz1".into(), "Cobros del Este".into(), start, window, cx));
            form.update(cx, |f, _| f.checking = true);
            let copy = RecoveryCode::from_secret(*new.secret());
            app.update(cx, |app, cx| app.rotate_drive_key("biz1", copy, form.downgrade(), window, cx)).expect("started");
            form
        })
    }

    /// This PC's key in use, the new one waiting, and the old ones.
    type Kept = (Option<[u8; 16]>, Option<[u8; 16]>, Vec<[u8; 16]>);

    fn secrets() -> Kept {
        use crate::sync::vault;
        (
            vault::drive_code("biz1").map(|c| *c.secret()),
            vault::next_drive_code("biz1").map(|c| *c.secret()),
            vault::old_drive_codes("biz1").unwrap().iter().map(|c| *c.secret()).collect(),
        )
    }

    /// A new key: the cloud must name this PC's key, the new one is set over
    /// that generation and kept only once the cloud names it. This PC keeps
    /// the old key for older copies before the cloud hears of the new one;
    /// a refusal (`stale`: another PC first) or another key named changes
    /// nothing, and the new key doesn't wait.
    #[gpui::test]
    fn a_new_key_is_set_over_this_pcs_and_the_old_one_kept(cx: &mut gpui::TestAppContext) {
        use crate::sync::encrypted::RecoveryCode;
        let (old, new) = (RecoveryCode::from_secret([7; 16]), RecoveryCode::from_secret([8; 16]));
        let (mine, next) = (old.key("biz1").id(), new.key("biz1").id());
        let names = |k: &str, g: u64| Outcome::Accepted(serde_json::json!({ "keyId": k, "generation": g }));
        // (what the cloud names first, the answer to setting it, in use?,
        // said, the old keys after: a new key the cloud may have heard of
        // goes with them, never lost)
        let other = "ffffffffffff";
        let cases = [
            (names(&mine, 3), Some(Outcome::Accepted(serde_json::json!({ "generation": 4 }))), true, "", vec![[7; 16]]),
            (names(&mine, 3), Some(Outcome::Refused(serde_json::json!({ "code": "stale" }))), false, "didn't take", vec![[7; 16], [8; 16]]),
            (names(other, 5), None, false, "Another PC", vec![[7; 16]]),
            (Outcome::NoAnswer, None, false, "connection", vec![[7; 16]]),
        ];
        for (first, set, in_use, said, olds) in cases {
            crate::sync::vault::save_drive_code("biz1", &old).unwrap();
            let dir = tempfile::tempdir().unwrap();
            let (app, cx, mut handed) = owner_with_cloud(cx, dir.path(), "on");
            let form = rotate(&app, cx, &new);
            assert_eq!(secrets(), (Some([7; 16]), Some([8; 16]), vec![[7; 16]]), "both kept before the cloud hears");
            assert!(cx.update(|_, cx| app.read(cx).cloud.as_ref().unwrap().drive.rotating));
            let ask = key_ask(&mut handed).expect("the key in use is asked first");
            assert_eq!(ask.mutation, "driveKeys:active");
            ask.reply.send(first.clone()).unwrap();
            cx.run_until_parked();
            if let Some(set) = set {
                let call = handed.next_call().expect("set over the generation named");
                assert_eq!(call.mutation, "driveKeys:setActive");
                assert_eq!(call.args, serde_json::json!({ "businessId": "biz1", "keyId": next, "expectedGeneration": 3 }));
                call.reply.send(set).unwrap();
                cx.run_until_parked();
            }
            if in_use {
                let again = key_ask(&mut handed).expect("asked again");
                assert_eq!(again.mutation, "driveKeys:active");
                again.reply.send(names(&next, 4)).unwrap();
                cx.run_until_parked();
                assert_eq!(secrets(), (Some([8; 16]), None, vec![[7; 16]]), "the new key in use, the old one kept");
                let backup = key_ask(&mut handed).expect("a backup with the new key");
                assert_eq!(backup.mutation, "driveKeys:active");
                assert!(cx.update(|window, cx| !window.has_active_dialog(cx)));
            } else {
                assert!(handed.next_call().is_none(), "{first:?}");
                assert_eq!(secrets(), (Some([7; 16]), None, olds), "{first:?}");
                let error = cx.update(|_, cx| form.read(cx).error.clone());
                assert!(error.as_deref().is_some_and(|e| e.contains(said)), "{error:?}");
            }
            assert!(!cx.update(|_, cx| app.read(cx).cloud.as_ref().unwrap().drive.rotating));
            for forget in [
                crate::sync::vault::forget_drive_code,
                crate::sync::vault::forget_next_drive_code,
                crate::sync::vault::forget_old_drive_codes,
            ] {
                forget("biz1");
            }
        }
    }

    /// No answer to setting the new key: it may have been set, so it waits
    /// on this PC, and the next backup check settles it by the cloud's word
    /// alone: named, it is this PC's key; another named, it is dropped.
    #[gpui::test]
    fn an_unanswered_new_key_waits_and_the_next_check_settles_it(cx: &mut gpui::TestAppContext) {
        use crate::sync::encrypted::RecoveryCode;
        let (old, new) = (RecoveryCode::from_secret([7; 16]), RecoveryCode::from_secret([8; 16]));
        let (mine, next) = (old.key("biz1").id(), new.key("biz1").id());
        let names = |k: &str| Outcome::Accepted(serde_json::json!({ "keyId": k, "generation": 4 }));
        for (named, in_use) in [(next.clone(), true), (mine.clone(), false)] {
            crate::sync::vault::save_drive_code("biz1", &old).unwrap();
            let dir = tempfile::tempdir().unwrap();
            let (app, cx, mut handed) = owner_with_cloud(cx, dir.path(), "on");
            let form = rotate(&app, cx, &new);
            key_ask(&mut handed).unwrap().reply.send(names(&mine)).unwrap();
            cx.run_until_parked();
            drop(handed.next_call().expect("set").reply);
            cx.run_until_parked();
            assert_eq!(secrets(), (Some([7; 16]), Some([8; 16]), vec![[7; 16]]), "waits");
            let error = cx.update(|_, cx| form.read(cx).error.clone());
            assert!(error.as_deref().is_some_and(|e| e.contains("hasn't confirmed")), "{error:?}");
            // Another new key meanwhile: refused while this one waits.
            cx.update(|window, cx| {
                let f = cx.new(|cx| {
                    crate::ui::forms::drive_key::DriveKeyForm::new(
                        app.downgrade(),
                        "biz1".into(),
                        "x".into(),
                        crate::ui::forms::drive_key::Start::Current,
                        window,
                        cx,
                    )
                });
                let refused =
                    app.update(cx, |app, cx| app.rotate_drive_key("biz1", RecoveryCode::from_secret([9; 16]), f.downgrade(), window, cx));
                assert!(refused.unwrap_err().contains("still waiting"));
                app.update(cx, |app, cx| app.drive_backup(false, window, cx));
            });
            let check = key_ask(&mut handed).expect("the backup check");
            check.reply.send(names(&named)).unwrap();
            cx.run_until_parked();
            if in_use {
                assert_eq!(secrets(), (Some([8; 16]), None, vec![[7; 16]]), "settled: the new key");
                let again = key_ask(&mut handed).expect("checked again with the new key");
                assert_eq!(again.mutation, "driveKeys:active");
            } else {
                assert_eq!(secrets(), (Some([7; 16]), None, vec![[7; 16], [8; 16]]), "settled: not in use, kept with the old keys");
                let (_, error) = drive_error_now(&app, cx);
                assert_eq!(error, None, "the copy goes with this PC's key (no Google here)");
            }
            for forget in [
                crate::sync::vault::forget_drive_code,
                crate::sync::vault::forget_next_drive_code,
                crate::sync::vault::forget_old_drive_codes,
            ] {
                forget("biz1");
            }
        }
    }

    /// A new key the cloud may have heard of is never lost: a retry after
    /// no answer, refused because the first set landed meanwhile, keeps it
    /// with the old keys. The Owner's role changing mid-way stops it with
    /// the key still waiting; a full list of old keys refuses a new one
    /// before anything changes.
    #[gpui::test]
    fn a_new_key_is_never_lost_on_a_retry_a_role_change_or_a_full_list(cx: &mut gpui::TestAppContext) {
        use crate::sync::encrypted::RecoveryCode;
        let (old, new) = (RecoveryCode::from_secret([7; 16]), RecoveryCode::from_secret([8; 16]));
        let mine = old.key("biz1").id();
        let names = |k: &str| Outcome::Accepted(serde_json::json!({ "keyId": k, "generation": 3 }));
        // A retry, refused `stale`: the first try's set landed late.
        crate::sync::vault::save_drive_code("biz1", &old).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (app, cx, mut handed) = owner_with_cloud(cx, dir.path(), "on");
        rotate(&app, cx, &new);
        key_ask(&mut handed).unwrap().reply.send(names(&mine)).unwrap();
        cx.run_until_parked();
        drop(handed.next_call().expect("set").reply);
        cx.run_until_parked();
        let form = rotate(&app, cx, &new);
        key_ask(&mut handed).unwrap().reply.send(names(&mine)).unwrap();
        cx.run_until_parked();
        handed.next_call().expect("set again").reply.send(Outcome::Refused(serde_json::json!({ "code": "stale" }))).unwrap();
        cx.run_until_parked();
        assert!(cx.update(|_, cx| form.read(cx).error.clone()).is_some_and(|e| e.contains("didn't take")));
        assert_eq!(secrets(), (Some([7; 16]), None, vec![[7; 16], [8; 16]]), "kept with the old keys");
        for forget in
            [crate::sync::vault::forget_drive_code, crate::sync::vault::forget_next_drive_code, crate::sync::vault::forget_old_drive_codes]
        {
            forget("biz1");
        }
        // No longer the Owner while the cloud answers: stopped, the new key
        // still waiting for the next check.
        let dir = tempfile::tempdir().unwrap();
        let fresh = RecoveryCode::from_secret([9; 16]);
        crate::sync::vault::save_drive_code("biz1", &old).unwrap();
        let (app, cx, mut handed) = owner_with_cloud(cx, dir.path(), "on");
        let form = rotate(&app, cx, &fresh);
        cx.update(|_, cx| {
            app.update(cx, |app, _| {
                let mut b = replica::tests::book();
                b["me"]["role"] = serde_json::json!("admin");
                app.store.apply_cloud(&replica::tests::snap(b)).unwrap();
            })
        });
        key_ask(&mut handed).unwrap().reply.send(names(&mine)).unwrap();
        cx.run_until_parked();
        assert!(handed.next_call().is_none(), "nothing set");
        assert!(cx.update(|_, cx| form.read(cx).error.clone()).is_some_and(|e| e.contains("changed meanwhile")));
        assert_eq!(secrets().1, Some([9; 16]), "still waiting");
        for forget in
            [crate::sync::vault::forget_drive_code, crate::sync::vault::forget_next_drive_code, crate::sync::vault::forget_old_drive_codes]
        {
            forget("biz1");
        }
        // 100 old keys kept: refused before anything changes.
        let dir = tempfile::tempdir().unwrap();
        crate::sync::vault::save_drive_code("biz1", &old).unwrap();
        for n in 0..crate::sync::vault::OLD_MAX as u8 {
            let mut secret = [1u8; 16];
            secret[0] = n;
            crate::sync::vault::keep_old_drive_code("biz1", &RecoveryCode::from_secret(secret)).unwrap();
        }
        let (app, cx, mut handed) = owner_with_cloud(cx, dir.path(), "on");
        let refused = cx.update(|window, cx| {
            let f = cx.new(|cx| {
                crate::ui::forms::drive_key::DriveKeyForm::new(
                    app.downgrade(),
                    "biz1".into(),
                    "x".into(),
                    crate::ui::forms::drive_key::Start::Current,
                    window,
                    cx,
                )
            });
            app.update(cx, |app, cx| app.rotate_drive_key("biz1", RecoveryCode::from_secret([8; 16]), f.downgrade(), window, cx))
        });
        assert!(refused.unwrap_err().contains("100 old"));
        let (kept, waiting, olds) = secrets();
        assert_eq!((kept, waiting, olds.len()), (Some([7; 16]), None, crate::sync::vault::OLD_MAX));
        assert!(key_ask(&mut handed).is_none(), "the cloud isn't asked");
    }

    /// Another PC made a new key: this PC's uploads pause and the card
    /// offers to enter it. The key the cloud names, typed in and named
    /// again, replaces this PC's, which is kept for older copies; backups
    /// go on with it.
    #[gpui::test]
    fn a_paused_pc_takes_the_new_key_and_keeps_its_old_one(cx: &mut gpui::TestAppContext) {
        use crate::sync::encrypted::RecoveryCode;
        use crate::ui::forms::drive_key::{DriveKeyForm, Source, Start};
        let (old, new) = (RecoveryCode::from_secret([7; 16]), RecoveryCode::from_secret([8; 16]));
        let next = new.key("biz1").id();
        let names = |k: &str| Outcome::Accepted(serde_json::json!({ "keyId": k, "generation": 4 }));
        crate::sync::vault::save_drive_code("biz1", &old).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (app, cx, mut handed) = owner_with_cloud(cx, dir.path(), "on");
        cx.update(|window, cx| app.update(cx, |app, cx| app.drive_backup(false, window, cx)));
        key_ask(&mut handed).unwrap().reply.send(names(&next)).unwrap();
        cx.run_until_parked();
        assert!(cx.update(|_, cx| app.read(cx).drive_other_key()), "paused, and the card offers the new key");
        // "Enter the new recovery key": the cloud is asked which.
        cx.update(|window, cx| app.update(cx, |app, cx| app.set_up_drive_key(window, cx)));
        key_ask(&mut handed).unwrap().reply.send(names(&next)).unwrap();
        cx.run_until_parked();
        assert!(cx.update(|window, cx| window.has_active_dialog(cx)), "the new key is asked for");
        cx.update(|window, cx| window.close_dialog(cx));
        let form = cx.update(|window, cx| {
            let start = Start::Enter { key_id: next.clone(), from: Source::Replace };
            let form = cx.new(|cx| DriveKeyForm::new(app.downgrade(), "biz1".into(), "Cobros del Este".into(), start, window, cx));
            let typed = form.read(cx).typed.clone();
            typed.update(cx, |s, cx| s.set_value(new.shown(), window, cx));
            form.update(cx, |f, cx| f.submit(window, cx));
            form
        });
        let ask = key_ask(&mut handed).expect("named again before it is kept");
        assert_eq!(secrets(), (Some([7; 16]), None, vec![]), "nothing yet");
        ask.reply.send(names(&next)).unwrap();
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| form.read(cx).error.clone()), None);
        assert_eq!(secrets(), (Some([8; 16]), None, vec![[7; 16]]), "the new key in use, the old one kept");
        assert!(!cx.update(|_, cx| app.read(cx).drive_other_key()));
        let backup = key_ask(&mut handed).expect("a backup with the new key");
        assert_eq!(backup.mutation, "driveKeys:active");
    }

    /// Windows Hello's answer before a new key: confirmed, the new key is
    /// shown; not set up, the current key is asked for; cancelled or
    /// refused, nothing opens.
    #[gpui::test]
    fn a_new_key_needs_windows_hello_or_the_current_key(cx: &mut gpui::TestAppContext) {
        use crate::sync::vault::Confirmed;
        crate::sync::vault::save_drive_code("biz1", &crate::sync::encrypted::RecoveryCode::from_secret([7; 16])).unwrap();
        for (answer, opens) in [(Confirmed::Yes, true), (Confirmed::NotSetUp, true), (Confirmed::Cancelled, false), (Confirmed::No, false)]
        {
            let dir = tempfile::tempdir().unwrap();
            let (app, cx, _handed) = owner_with_cloud(cx, dir.path(), "on");
            cx.update(|window, cx| {
                app.update(cx, |app, cx| app.rotation_confirmed("biz1".into(), "Cobros del Este".into(), answer.clone(), window, cx))
            });
            assert_eq!(cx.update(|window, cx| window.has_active_dialog(cx)), opens, "{answer:?}");
        }
        // Backups off, or not the Owner: nothing, whatever Hello said.
        for (role, chosen) in [("owner", "off"), ("admin", "on")] {
            let dir = tempfile::tempdir().unwrap();
            let (app, cx, _handed) = owner_with_cloud(cx, dir.path(), chosen);
            if role == "admin" {
                cx.update(|_, cx| {
                    app.update(cx, |app, _| {
                        let mut b = replica::tests::book();
                        b["me"]["role"] = serde_json::json!("admin");
                        app.store.apply_cloud(&replica::tests::snap(b)).unwrap();
                    })
                });
            }
            cx.update(|window, cx| app.update(cx, |app, cx| app.rotation_confirmed("biz1".into(), "x".into(), Confirmed::Yes, window, cx)));
            assert!(!cx.update(|window, cx| window.has_active_dialog(cx)), "{role} {chosen}");
        }
    }

    // ----- B3 Q9 5b-5: copies made with an old key ------------------------

    /// "Copies made with an old key…" is offered only where this PC keeps an
    /// old key other than the one in use. Looking first asks the cloud,
    /// which must name this PC's key: another key, no answer or a refusal
    /// offers nothing, opens nothing and changes no key. Not the Owner, or
    /// backups off: the cloud isn't even asked.
    #[gpui::test]
    fn old_key_copies_are_looked_for_only_once_the_cloud_names_this_pcs_key(cx: &mut gpui::TestAppContext) {
        use crate::sync::encrypted::RecoveryCode;
        use crate::sync::vault;
        let (old, now) = (RecoveryCode::from_secret([7; 16]), RecoveryCode::from_secret([8; 16]));
        let names = |k: &str| Outcome::Accepted(serde_json::json!({ "keyId": k, "generation": 4 }));
        vault::save_drive_code("biz1", &now).unwrap();
        // Only the key in use among the old ones (a retry kept it): nothing.
        vault::keep_old_drive_code("biz1", &now).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (app, cx, _handed) = owner_with_cloud(cx, dir.path(), "on");
        assert!(!cx.update(|_, cx| app.read(cx).drive_old_keys_here()));
        vault::keep_old_drive_code("biz1", &old).unwrap();
        cx.update(|_, cx| app.read(cx).drive_code_changed());
        assert!(cx.update(|_, cx| app.read(cx).drive_old_keys_here()));
        let trashing = |app: &gpui::Entity<VzApp>, cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| app.read(cx).cloud.as_ref().unwrap().drive.trashing)
        };
        let cases = [
            (names("ffffffffffff"), "isn't the one"),
            (Outcome::Accepted(serde_json::Value::Null), "couldn't confirm"),
            (Outcome::Refused(serde_json::json!({ "code": "forbidden" })), "couldn't confirm"),
            (Outcome::NoAnswer, "connection"),
        ];
        for (answer, said) in cases {
            let dir = tempfile::tempdir().unwrap();
            let (app, cx, mut handed) = owner_with_cloud(cx, dir.path(), "on");
            cx.update(|window, cx| app.update(cx, |app, cx| app.review_old_copies(window, cx)));
            assert!(trashing(&app, cx), "busy while the cloud answers");
            let ask = key_ask(&mut handed).expect("the cloud is asked first");
            assert_eq!(ask.args, serde_json::json!({ "businessId": "biz1" }));
            ask.reply.send(answer).unwrap();
            cx.run_until_parked();
            assert!(!trashing(&app, cx), "{said}");
            assert!(toasts(&app, cx).iter().any(|t| t.contains(said)), "{said}: {:?}", toasts(&app, cx));
            assert!(!cx.update(|window, cx| window.has_active_dialog(cx)), "{said}");
        }
        for (role, chosen) in [("owner", "off"), ("admin", "on")] {
            let dir = tempfile::tempdir().unwrap();
            let (app, cx, mut handed) = owner_with_cloud(cx, dir.path(), chosen);
            cx.update(|_, cx| {
                app.update(cx, |app, _| {
                    let mut b = replica::tests::book();
                    b["me"]["role"] = serde_json::json!(role);
                    app.store.apply_cloud(&replica::tests::snap(b)).unwrap();
                })
            });
            cx.update(|window, cx| app.update(cx, |app, cx| app.review_old_copies(window, cx)));
            assert!(key_ask(&mut handed).is_none(), "{role} {chosen}: the cloud isn't asked");
            assert!(!trashing(&app, cx), "{role} {chosen}");
        }
        assert_eq!(secrets(), (Some([8; 16]), None, vec![[8; 16], [7; 16]]), "no key changed");
        vault::forget_drive_code("biz1");
        vault::forget_old_drive_codes("biz1");
    }

    /// The key changing while the cloud answers (a new key entered here)
    /// stops the look: nothing offered, nothing said, not left busy. Moving
    /// needs the key the copies were proven against still in use here,
    /// else the cloud isn't asked; and the cloud still naming it, else
    /// nothing moves.
    #[gpui::test]
    fn old_key_copies_move_only_with_the_reviewed_key_still_in_use(cx: &mut gpui::TestAppContext) {
        use crate::sync::encrypted::RecoveryCode;
        use crate::sync::vault;
        let (old, now, newer) =
            (RecoveryCode::from_secret([7; 16]), RecoveryCode::from_secret([8; 16]), RecoveryCode::from_secret([9; 16]));
        let mine = now.key("biz1").id();
        let names = |k: &str| Outcome::Accepted(serde_json::json!({ "keyId": k, "generation": 4 }));
        let trashing = |app: &gpui::Entity<VzApp>, cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| app.read(cx).cloud.as_ref().unwrap().drive.trashing)
        };
        vault::save_drive_code("biz1", &now).unwrap();
        vault::keep_old_drive_code("biz1", &old).unwrap();
        // Looking: the key changes before the cloud answers.
        let dir = tempfile::tempdir().unwrap();
        let (app, cx, mut handed) = owner_with_cloud(cx, dir.path(), "on");
        cx.update(|window, cx| app.update(cx, |app, cx| app.review_old_copies(window, cx)));
        let ask = key_ask(&mut handed).expect("asked");
        vault::save_drive_code("biz1", &newer).unwrap();
        cx.update(|_, cx| app.read(cx).drive_code_changed());
        ask.reply.send(names(&mine)).unwrap();
        cx.run_until_parked();
        assert!(!trashing(&app, cx));
        assert!(toasts(&app, cx).is_empty(), "{:?}", toasts(&app, cx));
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
        // Moving with another key in use than the reviewed one: refused
        // before the cloud is asked.
        cx.update(|window, cx| app.update(cx, |app, cx| app.trash_old_copies(vec!["a1".into()], mine.clone(), window, cx)));
        assert!(key_ask(&mut handed).is_none(), "the cloud isn't asked");
        assert!(toasts(&app, cx).iter().any(|t| t.contains("changed meanwhile")), "{:?}", toasts(&app, cx));
        // Moving with the reviewed key, but the cloud names another now:
        // nothing moves.
        vault::save_drive_code("biz1", &now).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (app, cx, mut handed) = owner_with_cloud(cx, dir.path(), "on");
        cx.update(|window, cx| app.update(cx, |app, cx| app.trash_old_copies(vec!["a1".into()], mine.clone(), window, cx)));
        assert!(trashing(&app, cx), "busy while the cloud answers");
        key_ask(&mut handed).expect("asked before moving").reply.send(names("ffffffffffff")).unwrap();
        cx.run_until_parked();
        assert!(!trashing(&app, cx));
        assert!(toasts(&app, cx).iter().any(|t| t.contains("isn't the one")), "{:?}", toasts(&app, cx));
        assert_eq!(secrets(), (Some([8; 16]), None, vec![[7; 16]]), "no key changed");
        vault::forget_drive_code("biz1");
        vault::forget_old_drive_codes("biz1");
    }

    /// `linked_app` with `role`, keeping the stand-in cloud.
    fn drive_app_with<'a>(
        cx: &'a mut gpui::TestAppContext,
        dir: &std::path::Path,
        role: &str,
    ) -> (gpui::Entity<VzApp>, &'a mut gpui::VisualTestContext, StandIn) {
        let (app, cx, handed) = linked_app(cx, dir);
        cx.update(|_, cx| {
            app.update(cx, |app, _| {
                let mut b = replica::tests::book();
                b["me"]["role"] = serde_json::json!(role);
                app.store.apply_cloud(&replica::tests::snap(b)).unwrap();
            })
        });
        (app, cx, handed)
    }

    /// Signing in with Google asks for nothing on top of signing in; the
    /// Drive permission is asked for when the Owner turns Drive backups on.
    #[test]
    fn google_sign_in_asks_for_no_drive_permission() {
        assert!(!SIGN_IN_SCOPES.contains(&crate::sync::drive::SCOPE));
        assert!(SIGN_IN_SCOPES.is_empty());
    }
}
