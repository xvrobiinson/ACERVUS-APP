//! The sync worker: one thread with its own Tokio runtime that keeps a
//! Convex connection open for the signed-in user and reports to the app
//! through a channel the UI awaits.
//!
//! It asks `desktop:compat` before reading or sending anything, again after
//! every reconnect and every six hours (C3): an outdated build stops, its
//! waiting changes untouched, and a later "fine" lets it go on. Every Convex
//! call carries a token fetched with the stored session (`auth::token`); the
//! Convex client asks again on each reconnect, and the worker renews it every
//! few minutes so a long connection never runs on an expired one.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use convex::{AuthenticationToken, ConvexClient, ConvexClientBuilder, FunctionResult, Value, WebSocketState};
use futures::StreamExt;
use futures::channel::mpsc as events;
use futures::channel::oneshot;
use serde::de::DeserializeOwned;
use tokio::sync::mpsc;

use super::auth::{self, AuthError, Endpoints};
use super::outbox::{Outcome, Queued};
use super::replica::Download;
use super::vault::{self, Stored};
use super::wire::{self, Membership, Message, Snapshot, TeamMember};

/// How often the Convex token is renewed while connected (Better Auth's
/// tokens last longer than this).
const TOKEN_RENEWAL: Duration = Duration::from_secs(10 * 60);
/// How long to wait before trying again when the cloud can't be reached at
/// start.
const RETRY: Duration = Duration::from_secs(15);
/// After a failed version check, the first wait before asking again; it
/// doubles after each failure in a row, up to `CHECK_RETRY_MAX`.
const CHECK_RETRY: Duration = Duration::from_secs(30);
const CHECK_RETRY_MAX: Duration = Duration::from_secs(5 * 60);
/// A version check with no answer by then counts as failed.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
/// How often the version is asked again while connected (as often as the
/// app looks for a newer version), so a minimum raised later is seen.
const RECHECK: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone, Debug)]
pub struct Config {
    pub endpoints: Endpoints,
    /// This build's version, checked with `desktop:compat`.
    pub client_version: String,
}

/// What the worker reports.
#[derive(Debug)]
pub enum Event {
    /// The cloud can be used (`true`: connected, and it said this build is
    /// fine since it connected), or not (offline, not asked yet, or too old).
    Online(bool),
    /// This build is too old to sync: nothing is read or sent until a later
    /// check says it is fine again (then `Online(true)` follows).
    UpdateRequired { min_version: String },
    /// The session ended; it was forgotten on this PC.
    SignedOut,
    /// The businesses the user belongs to, whenever that list changes.
    Businesses(Vec<Membership>),
    /// The open business's books, whenever anything in them changes.
    Snapshot(Box<Snapshot>),
    /// The cloud says the person no longer belongs to the open business
    /// (removed, or the business deleted); the worker stopped following it.
    Removed(String),
    /// The signed-in person's messages in the open business, newest first.
    Messages(Vec<Message>),
    /// The open business's team as the person sees it (the Team section).
    Team(Vec<TeamMember>),
    /// Something went wrong that the worker keeps going after (logged too).
    Problem(String),
    /// A photo or logo asked for with `Worker::download`.
    Downloaded { file: Download, bytes: Vec<u8> },
}

enum Command {
    Open(String),
    Send {
        /// The business whose books queued the change.
        business: String,
        mutation: &'static str,
        args: serde_json::Value,
        reply: oneshot::Sender<Outcome>,
    },
    Call {
        mutation: &'static str,
        args: serde_json::Value,
        reply: oneshot::Sender<Outcome>,
    },
    /// A query or action, answered once.
    Ask {
        kind: Ask,
        name: &'static str,
        args: serde_json::Value,
        reply: oneshot::Sender<Outcome>,
    },
    Download(Vec<Download>),
    Stop,
}

#[derive(Clone, Copy)]
enum Ask {
    Query,
    Action,
}

pub struct Worker {
    commands: mpsc::UnboundedSender<Command>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    /// Starts syncing for a remembered session. Events arrive on the
    /// returned receiver until the worker stops.
    pub fn start(config: Config, stored: Stored) -> std::io::Result<(Self, events::UnboundedReceiver<Event>)> {
        let (commands, command_rx) = mpsc::unbounded_channel();
        let (event_tx, event_rx) = events::unbounded();
        let thread = std::thread::Builder::new().name("sync".into()).spawn(move || {
            let runtime = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
                Ok(r) => r,
                Err(e) => {
                    let _ = event_tx.unbounded_send(Event::Problem(e.to_string()));
                    return;
                }
            };
            runtime.block_on(run(config, stored, command_rx, event_tx));
        })?;
        Ok((Self { commands, thread: Some(thread) }, event_rx))
    }

    /// A worker with no thread and no connection, for tests of the app (a
    /// thread would wake the test window from outside): every change it is
    /// given comes back `NotSent`, and no event ever arrives.
    #[cfg(test)]
    pub(crate) fn offline() -> (Self, events::UnboundedReceiver<Event>) {
        let (commands, _) = mpsc::unbounded_channel();
        let (_, event_rx) = events::unbounded();
        (Self { commands, thread: None }, event_rx)
    }

    /// A worker with no thread whose changes the test answers itself, as the
    /// cloud would (`StandIn`).
    #[cfg(test)]
    pub(crate) fn stand_in() -> (Self, StandIn) {
        let (commands, handed) = mpsc::unbounded_channel();
        (Self { commands, thread: None }, StandIn(handed))
    }

    /// Follows one business's books (`Event::Snapshot`).
    pub fn open(&self, business_id: &str) {
        let _ = self.commands.send(Command::Open(business_id.to_string()));
    }

    /// Sends a queued change of `business`'s books. The answer arrives on
    /// the returned channel: `Outcome::NotSent` when offline, when the worker
    /// no longer follows that business, or when it has stopped. A channel
    /// closed without an answer means it may have left (a lost answer).
    pub fn send(&self, business: &str, q: &Queued) -> oneshot::Receiver<Outcome> {
        let (reply, rx) = oneshot::channel();
        let business = business.to_string();
        self.give(Command::Send { business, mutation: q.op.mutation, args: q.op.args.clone(), reply });
        rx
    }

    /// Hands a command to the worker; one it can no longer take (it stopped)
    /// is answered at once: nothing in it was sent.
    fn give(&self, command: Command) {
        if let Err(mpsc::error::SendError(command)) = self.commands.send(command) {
            not_sent(command);
        }
    }

    /// Calls a mutation that isn't a change to the open business's books
    /// (creating or deleting a business), with `args` as given.
    pub fn call(&self, mutation: &'static str, args: serde_json::Value) -> oneshot::Receiver<Outcome> {
        let (reply, rx) = oneshot::channel();
        self.give(Command::Call { mutation, args, reply });
        rx
    }

    /// Reads a query once (the team screen), with `args` as given.
    pub fn query(&self, name: &'static str, args: serde_json::Value) -> oneshot::Receiver<Outcome> {
        let (reply, rx) = oneshot::channel();
        self.give(Command::Ask { kind: Ask::Query, name, args, reply });
        rx
    }

    /// Runs an action (sending an invitation), with `args` as given.
    pub fn action(&self, name: &'static str, args: serde_json::Value) -> oneshot::Receiver<Outcome> {
        let (reply, rx) = oneshot::channel();
        self.give(Command::Ask { kind: Ask::Action, name, args, reply });
        rx
    }

    /// Fetches photos and the logo for the open business
    /// (`Store::cloud_downloads`); each arrives as `Event::Downloaded`.
    pub fn download(&self, files: Vec<Download>) {
        if !files.is_empty() {
            let _ = self.commands.send(Command::Download(files));
        }
    }

    /// Stops the worker and waits for its thread.
    pub fn stop(mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// What a stand-in worker was given, for the test to answer.
#[cfg(test)]
pub(crate) struct StandIn(mpsc::UnboundedReceiver<Command>);

/// A change handed to the cloud by a stand-in worker.
#[cfg(test)]
pub(crate) struct Handed {
    pub business: String,
    pub mutation: &'static str,
    pub args: serde_json::Value,
    pub reply: oneshot::Sender<Outcome>,
}

#[cfg(test)]
impl StandIn {
    /// The next change handed over since the last look, if any. Anything
    /// else the app asked meanwhile (its profile, preferences…) is answered
    /// "not sent".
    pub(crate) fn next(&mut self) -> Option<Handed> {
        loop {
            match self.0.try_recv().ok()? {
                Command::Send { business, mutation, args, reply } => return Some(Handed { business, mutation, args, reply }),
                other => not_sent(other),
            }
        }
    }

    /// The next query or action handed over since the last look, if any;
    /// anything else meanwhile is answered "not sent".
    pub(crate) fn next_ask(&mut self) -> Option<Handed> {
        loop {
            match self.0.try_recv().ok()? {
                Command::Ask { name, args, reply, .. } => return Some(Handed { business: String::new(), mutation: name, args, reply }),
                other => not_sent(other),
            }
        }
    }

    /// The next call (a Move, a restore) handed over since the last look,
    /// if any; anything else meanwhile is answered "not sent".
    pub(crate) fn next_call(&mut self) -> Option<Handed> {
        loop {
            match self.0.try_recv().ok()? {
                Command::Call { mutation, args, reply } => return Some(Handed { business: String::new(), mutation, args, reply }),
                other => not_sent(other),
            }
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Closing the app must not wait for the network: the thread ends on
        // its own once it sees this.
        let _ = self.commands.send(Command::Stop);
    }
}

fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, Value> {
    pairs.iter().map(|(k, v)| (k.to_string(), Value::String(v.to_string()))).collect()
}

/// A function result read into `T`. The error goes in the log, so it says
/// what kind of answer it was, never what it held (S7): a refusal's code, a
/// server error, or a field this version expects and didn't get.
fn read<T: DeserializeOwned>(result: FunctionResult) -> Result<T, String> {
    match result {
        FunctionResult::Value(v) => serde_json::from_value(wire::normalize(serde_json::Value::from(v))).map_err(|e| {
            // serde's other messages can quote the value itself. A missing
            // field names a struct's own field while the wire types have no
            // map of structs (whose keys would be data).
            let e = e.to_string();
            if e.starts_with("missing field `") { e } else { "an answer this version can't read".to_string() }
        }),
        FunctionResult::ErrorMessage(_) => Err("server error".to_string()),
        FunctionResult::ConvexError(e) => Err(super::refusal::code_only(&Outcome::Refused(serde_json::Value::from(e.data)))),
    }
}

/// True for the cloud's answer to someone who isn't a member of the business
/// (removed, or the business deleted): `forbidden` with no `need`. A
/// `forbidden` naming a `need` is a role that may not do one thing.
fn not_member(error: &serde_json::Value) -> bool {
    error["code"] == "forbidden" && error.get("need").is_none()
}

/// What an answer to the open business's books means: new books, the
/// person no longer belonging to it (`Removed`), or a problem to log.
fn books_event(r: FunctionResult, open: Option<&str>) -> Event {
    if let (FunctionResult::ConvexError(e), Some(id)) = (&r, open)
        && not_member(&wire::normalize(serde_json::Value::from(e.data.clone())))
    {
        return Event::Removed(id.to_string());
    }
    match read::<Snapshot>(r) {
        Ok(snap) => Event::Snapshot(Box::new(snap)),
        Err(e) => Event::Problem(format!("books: {e}")),
    }
}

/// JSON as a Convex value. Every number is sent as a float, which is what
/// the cloud's `v.number()` arguments take.
fn to_convex(v: serde_json::Value) -> Value {
    use serde_json::Value as J;
    match v {
        J::Null => Value::Null,
        J::Bool(b) => Value::Boolean(b),
        J::Number(n) => Value::Float64(n.as_f64().unwrap_or(0.0)),
        J::String(s) => Value::String(s),
        J::Array(a) => Value::Array(a.into_iter().map(to_convex).collect()),
        J::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, to_convex(v))).collect()),
    }
}

/// How long to wait for the cloud's answer to a change.
const ANSWER: Duration = Duration::from_secs(25);

/// The log line for a client's photo the cloud didn't save: the answer's code
/// only, never the reply's body (S7).
fn photo_not_saved(mutation: &str, done: &Outcome) -> String {
    format!("sync: the photo change after {mutation} wasn't saved: {}", super::refusal::code_only(done))
}

/// Sends one change. A photo or logo goes to the cloud's file storage first
/// (`upload` in the arguments); the mutation then names the stored file.
/// Until the mutation itself is sent nothing has changed in the cloud, so a
/// failed upload leaves the change waiting.
async fn send_change(mut client: ConvexClient, mutation: &str, mut args: serde_json::Value) -> Outcome {
    if let Some(file) = args.as_object_mut().and_then(|a| a.remove("upload")) {
        match upload(&mut client, mutation, &args["businessId"], &file).await {
            Ok(storage_id) => args["storageId"] = storage_id.into(),
            Err(o) => return o,
        }
    }
    // A client's photo change goes right after the client is saved.
    let photo = args.as_object_mut().and_then(|a| a.remove("photo"));
    let remove_photo = args.as_object_mut().and_then(|a| a.remove("removePhoto")).is_some();
    let business = args["businessId"].clone();
    // A repeat a restore has since replaced is no success: no photo follows it (B3 W11).
    let outcome = super::outbox::unless_replaced(call(&mut client, mutation, args.clone()).await);
    let Outcome::Accepted(mut result) = outcome else { return outcome };
    if photo.is_some() || remove_photo {
        let client_id = args.get("clientId").or(result.get("clientId")).cloned().unwrap_or_default();
        let done = match photo {
            Some(file) => match upload(&mut client, "clients:setPhoto", &business, &file).await {
                Ok(storage_id) => {
                    let a = serde_json::json!({ "businessId": business, "clientId": client_id, "storageId": storage_id });
                    call(&mut client, "clients:setPhoto", a).await
                }
                Err(o) => o,
            },
            None => call(&mut client, "clients:removePhoto", serde_json::json!({ "businessId": business, "clientId": client_id })).await,
        };
        if !matches!(done, Outcome::Accepted(_)) {
            log::info!("{}", photo_not_saved(mutation, &done));
            // The client is saved; the app says the photo needs doing again.
            result["photoNotSaved"] = true.into();
        }
    }
    Outcome::Accepted(result)
}

async fn upload(
    client: &mut ConvexClient,
    mutation: &str,
    business: &serde_json::Value,
    file: &serde_json::Value,
) -> Result<String, Outcome> {
    use base64::Engine as _;
    let url_from = match mutation {
        "clients:setPhoto" => "clients:photoUploadUrl",
        "settings:setLogo" => "settings:logoUploadUrl",
        "account:setPhoto" => "account:photoUploadUrl",
        _ => return Err(Outcome::Refused(serde_json::json!({ "code": "invalid" }))),
    };
    // The person's own photo belongs to no business.
    let url_args = if url_from == "account:photoUploadUrl" { serde_json::json!({}) } else { serde_json::json!({ "businessId": business }) };
    let url = match call(client, url_from, url_args).await {
        Outcome::Accepted(serde_json::Value::String(url)) => url,
        Outcome::Refused(e) => return Err(Outcome::Refused(e)),
        _ => return Err(Outcome::NotSent),
    };
    let content_type = file["contentType"].as_str().unwrap_or("application/octet-stream").to_string();
    let bytes = base64::engine::general_purpose::STANDARD.decode(file["data"].as_str().unwrap_or_default()).unwrap_or_default();
    let stored = tokio::task::spawn_blocking(move || upload_file(&url, &content_type, &bytes)).await;
    match stored {
        Ok(Ok(id)) => Ok(id),
        Ok(Err(e)) => {
            log::info!("sync: {e}");
            Err(Outcome::NotSent)
        }
        Err(_) => Err(Outcome::NotSent),
    }
}

/// Sends the file's bytes to a signed upload address; the storage id.
fn upload_file(url: &str, content_type: &str, bytes: &[u8]) -> Result<String, String> {
    // The address is a signed storage address, so errors say the kind only.
    let failed = |e: ureq::Error| auth::request_failure(&e);
    let mut res = auth::agent().post(url).header("Content-Type", content_type).send(bytes).map_err(failed)?;
    if res.status() != 200 {
        return Err(format!("upload: HTTP {}", res.status()));
    }
    let body: serde_json::Value = res.body_mut().read_json().map_err(failed)?;
    body["storageId"].as_str().map(str::to_string).ok_or_else(|| "upload: no storageId".into())
}

/// Fetches a photo (with the user's token, admins only) or the logo.
fn fetch(endpoints: &Endpoints, business: &str, token: Option<&str>, file: &Download) -> Result<Vec<u8>, String> {
    let agent = auth::agent();
    let req = match file {
        Download::Photo { client, .. } => agent
            .get(format!("{}/client-photo", endpoints.site))
            .query("businessId", business)
            .query("clientId", client)
            .header("Authorization", format!("Bearer {}", token.unwrap_or_default())),
        Download::Logo { url } => agent.get(url),
    };
    let failed = |e: ureq::Error| auth::request_failure(&e);
    let mut res = req.call().map_err(failed)?;
    if res.status() != 200 {
        return Err(format!("HTTP {}", res.status()));
    }
    res.body_mut().with_config().limit(8 * 1024 * 1024).read_to_vec().map_err(failed)
}

async fn call(client: &mut ConvexClient, mutation: &str, args: serde_json::Value) -> Outcome {
    let serde_json::Value::Object(args) = args else { return Outcome::Refused(serde_json::json!({ "code": "invalid" })) };
    let args = args.into_iter().map(|(k, v)| (k, to_convex(v))).collect();
    match tokio::time::timeout(ANSWER, client.mutation(mutation, args)).await {
        Ok(Ok(FunctionResult::Value(v))) => Outcome::Accepted(wire::normalize(serde_json::Value::from(v))),
        Ok(Ok(FunctionResult::ConvexError(e))) => Outcome::Refused(wire::normalize(serde_json::Value::from(e.data))),
        Ok(Ok(FunctionResult::ErrorMessage(m))) => Outcome::Refused(serde_json::json!({ "code": "server", "message": m })),
        Ok(Err(e)) => {
            log::info!("sync: {mutation} got no answer: {e}");
            Outcome::NoAnswer
        }
        Err(_) => Outcome::NoAnswer,
    }
}

async fn ask(mut client: ConvexClient, kind: Ask, name: &str, args: serde_json::Value) -> Outcome {
    let serde_json::Value::Object(args) = args else { return Outcome::Refused(serde_json::json!({ "code": "invalid" })) };
    let args: BTreeMap<String, Value> = args.into_iter().map(|(k, v)| (k, to_convex(v))).collect();
    let answer = match kind {
        Ask::Query => tokio::time::timeout(ANSWER, client.query(name, args)).await,
        Ask::Action => tokio::time::timeout(ANSWER, client.action(name, args)).await,
    };
    match answer {
        Ok(Ok(FunctionResult::Value(v))) => Outcome::Accepted(wire::normalize(serde_json::Value::from(v))),
        Ok(Ok(FunctionResult::ConvexError(e))) => Outcome::Refused(wire::normalize(serde_json::Value::from(e.data))),
        Ok(Ok(FunctionResult::ErrorMessage(m))) => Outcome::Refused(serde_json::json!({ "code": "server", "message": m })),
        _ => Outcome::NoAnswer,
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Compat {
    ok: bool,
    min_version: String,
}

/// What the worker does after an answer to `desktop:compat`.
#[derive(Debug, PartialEq)]
enum Verdict {
    /// Nothing to tell the app.
    Quiet,
    /// The app is told this build must be updated (`Event::UpdateRequired`).
    TellTooOld(String),
    /// The check failed: ask again after this wait.
    RetryIn(Duration),
}

/// Whether this build may sync (C3). Asked after every connection and every
/// six hours; until the cloud says "fine" on the current connection,
/// nothing is read or sent.
#[derive(Debug, Default)]
struct VersionCheck {
    connected: bool,
    /// The cloud said this build is fine since the connection came up.
    fine: bool,
    /// The minimum the app was told about, until a "fine" lifts it.
    told: Option<String>,
    /// Failed checks in a row.
    failures: u32,
}

impl VersionCheck {
    /// The connection went up or down. Returns whether to ask now (it just
    /// came up): until the answer, nothing goes through.
    fn connection(&mut self, connected: bool) -> bool {
        let back = connected && !self.connected;
        self.connected = connected;
        if !connected || back {
            self.fine = false;
        }
        back
    }

    fn answer(&mut self, answer: Result<Compat, String>) -> Verdict {
        match answer {
            Ok(c) if c.ok => {
                self.failures = 0;
                self.fine = self.connected;
                self.told = None;
                Verdict::Quiet
            }
            Ok(c) => {
                self.failures = 0;
                self.fine = false;
                if self.told.as_deref() == Some(c.min_version.as_str()) {
                    return Verdict::Quiet;
                }
                self.told = Some(c.min_version.clone());
                Verdict::TellTooOld(c.min_version)
            }
            // Nothing learned: what was known stands, and it asks again.
            Err(_) => Verdict::RetryIn(self.failed()),
        }
    }

    /// One more failure in a row; returns the wait before trying again.
    fn failed(&mut self) -> Duration {
        let wait = CHECK_RETRY.saturating_mul(1u32 << self.failures.min(8)).min(CHECK_RETRY_MAX);
        self.failures += 1;
        wait
    }

    fn may_sync(&self) -> bool {
        self.connected && self.fine
    }
}

/// Asks `desktop:compat` without holding up the worker, unless already
/// asking; the answer arrives on `answers`.
fn ask_version(asking: &mut bool, client: &ConvexClient, version: &str, answers: &mpsc::UnboundedSender<Result<Compat, String>>) {
    if *asking {
        return;
    }
    *asking = true;
    let (mut client, version, answers) = (client.clone(), version.to_string(), answers.clone());
    tokio::spawn(async move {
        let asked = client.query("desktop:compat", args(&[("clientVersion", &version)]));
        let answer = match tokio::time::timeout(CHECK_TIMEOUT, asked).await {
            Ok(got) => got.map_err(|e| e.to_string()).and_then(read::<Compat>),
            Err(_) => Err("no answer in time".to_string()),
        };
        let _ = answers.send(answer);
    });
}

/// One business followed: its books, and its messages and team when those
/// could be followed too.
type Following = (convex::QuerySubscription, Option<convex::QuerySubscription>, Option<convex::QuerySubscription>);

async fn follow(client: &mut ConvexClient, id: &str) -> Result<Following, String> {
    let books = client.subscribe("data:snapshot", args(&[("businessId", id)])).await.map_err(|e| e.to_string())?;
    let bell = client.subscribe("messages:mine", args(&[("businessId", id)])).await.ok();
    let team = client.subscribe("team:list", args(&[("businessId", id)])).await.ok();
    Ok((books, bell, team))
}

/// Keeps a report until the version is confirmed: only the newest of each
/// kind, so waiting never piles up copies of the books.
fn hold(held: &mut Vec<Event>, event: Event) {
    held.retain(|e| std::mem::discriminant(e) != std::mem::discriminant(&event));
    held.push(event);
}

/// Fetches Convex tokens with the session, renewing the stored session when
/// the server slides it forward and reporting a session that has ended.
/// The Convex token last fetched, for the photo endpoint.
type Token = Arc<Mutex<Option<String>>>;

fn token_fetcher(
    endpoints: Endpoints,
    stored: Arc<Mutex<Stored>>,
    latest: Token,
    out: events::UnboundedSender<Event>,
) -> convex::AuthTokenFetcher {
    Box::new(move |_force| {
        let (endpoints, stored, latest, out) = (endpoints.clone(), stored.clone(), latest.clone(), out.clone());
        Box::pin(async move {
            let session = stored.lock().unwrap().session.clone();
            let ep = endpoints.clone();
            let got = tokio::task::spawn_blocking(move || auth::token(&ep, &session)).await?;
            match got {
                Ok((token, renewed)) => {
                    if let Some(session) = renewed {
                        let mut s = stored.lock().unwrap();
                        s.session = s.session.merged(&session);
                        if let Err(e) = vault::save(&endpoints.cloud, &s) {
                            log::warn!("renewed session not saved: {e}");
                        }
                    }
                    *latest.lock().unwrap() = Some(token.clone());
                    Ok(AuthenticationToken::User(token))
                }
                Err(AuthError::SignedOut) => {
                    vault::forget(&endpoints.cloud);
                    let _ = out.unbounded_send(Event::SignedOut);
                    Err(anyhow::anyhow!("signed out"))
                }
                Err(e) => Err(anyhow::anyhow!(e.to_string())),
            }
        })
    })
}

async fn connect(config: &Config, out: &events::UnboundedSender<Event>) -> Option<(ConvexClient, mpsc::Receiver<WebSocketState>)> {
    let (state_tx, state_rx) = mpsc::channel(16);
    match ConvexClientBuilder::new(&config.endpoints.cloud).with_on_state_change(state_tx).build().await {
        Ok(client) => Some((client, state_rx)),
        Err(e) => {
            log::info!("sync: can't reach the cloud: {e}");
            let _ = out.unbounded_send(Event::Online(false));
            None
        }
    }
}

/// Answers a command that was never carried out: a change in it never left.
/// (A reply dropped without an answer means it may have left: the app takes
/// that as a lost answer.)
fn not_sent(command: Command) {
    match command {
        Command::Send { reply, .. } | Command::Call { reply, .. } | Command::Ask { reply, .. } => {
            let _ = reply.send(Outcome::NotSent);
        }
        Command::Open(_) | Command::Download(_) | Command::Stop => {}
    }
}

async fn run(config: Config, stored: Stored, mut commands: mpsc::UnboundedReceiver<Command>, out: events::UnboundedSender<Event>) {
    let send = |e: Event| {
        let _ = out.unbounded_send(e);
    };
    // The business to follow can be chosen before the cloud is reached.
    let mut wanted: Option<String> = None;
    let (mut client, mut states) = loop {
        if let Some(c) = connect(&config, &out).await {
            break c;
        }
        tokio::select! {
            _ = tokio::time::sleep(RETRY) => {}
            cmd = commands.recv() => match cmd {
                None | Some(Command::Stop) => return,
                Some(Command::Open(id)) => wanted = Some(id),
                // Nothing can be sent yet.
                Some(other) => not_sent(other),
            },
        }
    };

    let stored = Arc::new(Mutex::new(stored));
    let latest: Token = Arc::default();
    let fetcher = || token_fetcher(config.endpoints.clone(), stored.clone(), latest.clone(), out.clone());
    // The session is used only once the cloud has said this build is fine.
    let mut signed_in = false;

    let mut version = VersionCheck::default();
    let (answers_tx, mut answers) = mpsc::unbounded_channel();
    let mut asking = false;
    version.connection(true);
    ask_version(&mut asking, &client, &config.client_version, &answers_tx);
    let mut retry: Option<tokio::time::Instant> = None;
    let mut recheck = tokio::time::interval(RECHECK);
    recheck.tick().await;

    let mut businesses: Option<convex::QuerySubscription> = None;
    let mut books: Option<convex::QuerySubscription> = None;
    let mut bell: Option<convex::QuerySubscription> = None;
    let mut team: Option<convex::QuerySubscription> = None;
    let mut open: Option<String> = None;
    // What the subscriptions report while the version isn't confirmed on
    // this connection; handed on once it is, dropped if too old.
    let mut held: Vec<Event> = Vec::new();
    // What `Event::Online` last said.
    let mut told_online = false;
    let mut renewal = tokio::time::interval(TOKEN_RENEWAL);
    renewal.tick().await;

    loop {
        tokio::select! {
            Some(s) = states.recv() => {
                if version.connection(matches!(s, WebSocketState::Connected)) {
                    ask_version(&mut asking, &client, &config.client_version, &answers_tx);
                }
            },
            Some(answer) = answers.recv() => {
                asking = false;
                match version.answer(answer) {
                    Verdict::Quiet => {}
                    Verdict::TellTooOld(min_version) => send(Event::UpdateRequired { min_version }),
                    Verdict::RetryIn(wait) => retry = Some(tokio::time::Instant::now() + wait),
                }
                if version.told.is_some() {
                    // Too old: nothing more is read; the business chosen last
                    // is followed again once it is fine.
                    let was_open = open.take();
                    wanted = wanted.or(was_open);
                    (businesses, books, bell, team) = (None, None, None, None);
                    held.clear();
                } else if version.may_sync() {
                    if businesses.is_none() {
                        if !signed_in {
                            client.set_auth_callback(Some(fetcher())).await;
                            signed_in = true;
                            renewal.reset();
                        }
                        match client.subscribe("businesses:mine", BTreeMap::new()).await {
                            Ok(sub) => businesses = Some(sub),
                            // Asked again after a wait, the version too.
                            Err(e) => {
                                send(Event::Problem(format!("businesses: {e}")));
                                retry = Some(tokio::time::Instant::now() + version.failed());
                            }
                        }
                    }
                    // A business chosen while waiting is followed now.
                    if businesses.is_some()
                        && let Some(id) = wanted.take()
                    {
                        match follow(&mut client, &id).await {
                            Ok((b, m, t)) => (books, bell, team, open) = (Some(b), m, t, Some(id)),
                            Err(e) => send(Event::Problem(format!("books: {e}"))),
                        }
                    }
                }
            },
            _ = async { match retry { Some(at) => tokio::time::sleep_until(at).await, None => std::future::pending().await } } => {
                retry = None;
                ask_version(&mut asking, &client, &config.client_version, &answers_tx);
            },
            _ = recheck.tick() => if version.connected {
                ask_version(&mut asking, &client, &config.client_version, &answers_tx);
            },
            Some(r) = async { match businesses.as_mut() { Some(b) => b.next().await, None => std::future::pending().await } } => {
                hold(&mut held, match read::<Vec<Membership>>(r) {
                    Ok(list) => Event::Businesses(list),
                    Err(e) => Event::Problem(format!("businesses: {e}")),
                });
            },
            Some(r) = async { match books.as_mut() { Some(b) => b.next().await, None => std::future::pending().await } } => {
                let event = books_event(r, open.as_deref());
                if matches!(event, Event::Removed(_)) {
                    (books, bell, team, open) = (None, None, None, None);
                }
                hold(&mut held, event);
            },
            Some(r) = async { match bell.as_mut() { Some(b) => b.next().await, None => std::future::pending().await } } => {
                hold(&mut held, match read::<Vec<Message>>(r) {
                    Ok(list) => Event::Messages(list),
                    Err(e) => Event::Problem(format!("messages: {e}")),
                });
            },
            Some(r) = async { match team.as_mut() { Some(b) => b.next().await, None => std::future::pending().await } } => {
                hold(&mut held, match read::<Vec<TeamMember>>(r) {
                    Ok(list) => Event::Team(list),
                    Err(e) => Event::Problem(format!("team: {e}")),
                });
            },
            _ = renewal.tick() => if signed_in { client.set_auth_callback(Some(fetcher())).await },
            cmd = commands.recv() => match cmd {
                // Not read before the version is confirmed on this
                // connection: followed once it is.
                Some(Command::Open(id)) if !version.may_sync() || businesses.is_none() => wanted = Some(id),
                Some(Command::Open(id)) => match follow(&mut client, &id).await {
                    Ok((b, m, t)) => (books, bell, team, open) = (Some(b), m, t, Some(id)),
                    Err(e) => send(Event::Problem(format!("books: {e}"))),
                },
                // Nothing is sent, asked or fetched until the version is
                // confirmed on this connection; a change simply waits.
                Some(other @ (Command::Send { .. } | Command::Call { .. } | Command::Ask { .. } | Command::Download(_))) if !told_online => {
                    not_sent(other)
                }
                Some(Command::Send { business, mutation, mut args, reply }) => match &open {
                    // Only to the business whose books queued it.
                    Some(id) if *id == business => {
                        args["businessId"] = id.clone().into();
                        let client = client.clone();
                        tokio::spawn(async move { let _ = reply.send(send_change(client, mutation, args).await); });
                    }
                    _ => { let _ = reply.send(Outcome::NotSent); }
                },
                Some(Command::Call { mutation, args, reply }) => {
                    let client = client.clone();
                    tokio::spawn(async move { let _ = reply.send(send_change(client, mutation, args).await); });
                },
                Some(Command::Ask { kind, name, args, reply }) => {
                    let client = client.clone();
                    tokio::spawn(async move { let _ = reply.send(ask(client, kind, name, args).await); });
                },
                Some(Command::Download(files)) => if let Some(business) = open.clone() {
                    for file in files {
                        let (endpoints, business, out) = (config.endpoints.clone(), business.clone(), out.clone());
                        let token = latest.lock().unwrap().clone();
                        tokio::task::spawn_blocking(move || {
                            let event = match fetch(&endpoints, &business, token.as_deref(), &file) {
                                Ok(bytes) => Event::Downloaded { file, bytes },
                                Err(e) => Event::Problem(format!("download: {e}")),
                            };
                            let _ = out.unbounded_send(event);
                        });
                    }
                },
                Some(Command::Stop) | None => return,
            },
        }
        // Online only when connected, the version confirmed on this
        // connection and the businesses followed.
        let online = version.may_sync() && businesses.is_some();
        if online {
            for event in held.drain(..) {
                send(event);
            }
        }
        if online != told_online {
            told_online = online;
            send(Event::Online(online));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // An address with no scheme: ureq refuses it before any network call and its own text repeats it.
    const SECRET_URL: &str = "/storage/SECRETKEY?token=SECRETTOKEN";

    /// S7: a client's photo the cloud didn't save is logged by the answer's
    /// code only, never the reply's body (names, figures).
    #[test]
    fn a_photo_not_saved_is_logged_without_the_clouds_reply() {
        let reply =
            Outcome::Refused(serde_json::json!({ "code": "invalid", "reason": "photo", "name": "Maria Lopez", "available": 123456 }));
        assert_eq!(photo_not_saved("clients:create", &reply), "sync: the photo change after clients:create wasn't saved: refused: invalid");
        assert_eq!(
            photo_not_saved("clients:update", &Outcome::NoAnswer),
            "sync: the photo change after clients:update wasn't saved: no answer"
        );
    }

    /// S7: what the cloud's live updates (books, businesses, messages, team)
    /// answer goes in the log by its kind or code, never its contents.
    #[test]
    fn an_answer_that_cant_be_read_is_logged_without_its_contents() {
        use serde_json::json;
        #[derive(Debug, serde::Deserialize)]
        #[allow(dead_code)]
        struct Owed {
            total: i64,
        }
        let value = |v: serde_json::Value| FunctionResult::Value(to_convex(v));
        let refused = refusal(json!({ "code": "invalid", "name": "Maria Lopez", "available": 123456 }));
        assert_eq!(read::<Owed>(refused).unwrap_err(), "refused: invalid");
        let thrown = FunctionResult::ErrorMessage("Uncaught Error: Maria Lopez owes 123456".into());
        assert_eq!(read::<Owed>(thrown).unwrap_err(), "server error");
        let wrong = read::<Owed>(value(json!({ "total": "Maria Lopez" }))).unwrap_err();
        assert_eq!(wrong, "an answer this version can't read");
        // A missing field names only this version's own field.
        assert_eq!(read::<Owed>(value(json!({ "name": "Maria Lopez" }))).unwrap_err(), "missing field `total`");
        assert_eq!(read::<Owed>(value(json!({ "total": 5.0 }))).unwrap().total, 5);
    }

    fn a_change() -> Queued {
        let op = super::super::change::Op { mutation: "loans:create", args: serde_json::json!({ "principal": 100 }) };
        Queued { op_id: "desktop-1".into(), op }
    }

    #[test]
    fn a_change_given_to_a_stopped_worker_comes_back_not_sent() {
        let (worker, _) = Worker::offline();
        let answer = futures::executor::block_on(worker.send("b1", &a_change()));
        assert_eq!(answer, Ok(Outcome::NotSent), "it never left, so it simply waits");
    }

    #[test]
    fn a_change_before_the_connection_comes_back_not_sent() {
        let (reply, answer) = oneshot::channel();
        not_sent(Command::Send { business: "b1".into(), mutation: "loans:create", args: serde_json::json!({}), reply });
        assert_eq!(futures::executor::block_on(answer), Ok(Outcome::NotSent));
        let (reply, answer) = oneshot::channel();
        not_sent(Command::Call { mutation: "businesses:create", args: serde_json::json!({}), reply });
        assert_eq!(futures::executor::block_on(answer), Ok(Outcome::NotSent));
    }

    #[test]
    fn a_failed_download_never_repeats_the_address() {
        let endpoints = Endpoints::new("https://x.convex.cloud", "https://app.example.com");
        let e = fetch(&endpoints, "b1", None, &Download::Logo { url: SECRET_URL.into() }).unwrap_err();
        assert!(!e.contains("SECRET"), "{e}");
    }

    #[test]
    fn only_a_refusal_without_a_need_means_not_a_member() {
        use serde_json::json;
        assert!(not_member(&json!({ "code": "forbidden" })));
        assert!(!not_member(&json!({ "code": "forbidden", "need": "read" })), "a role, not a removal");
        assert!(!not_member(&json!({ "code": "unauthenticated" })), "the sign-in, not the membership");
        assert!(!not_member(&json!({ "code": "invalid" })));
        assert!(!not_member(&json!(null)));
    }

    fn refusal(data: serde_json::Value) -> FunctionResult {
        let data = to_convex(data);
        FunctionResult::ConvexError(convex::ConvexError { message: String::new(), data })
    }

    #[test]
    fn the_open_business_refusing_a_non_member_is_a_removal() {
        use serde_json::json;
        let removed = books_event(refusal(json!({ "code": "forbidden" })), Some("b1"));
        assert!(matches!(removed, Event::Removed(ref id) if id == "b1"), "{removed:?}");
        for other in [json!({ "code": "forbidden", "need": "read" }), json!({ "code": "unauthenticated" })] {
            let e = books_event(refusal(other.clone()), Some("b1"));
            assert!(matches!(e, Event::Problem(_)), "{other}: {e:?}");
        }
        let nothing_open = books_event(refusal(json!({ "code": "forbidden" })), None);
        assert!(matches!(nothing_open, Event::Problem(_)), "{nothing_open:?}");
        assert!(matches!(books_event(FunctionResult::ErrorMessage("x".into()), Some("b1")), Event::Problem(_)));
    }

    #[test]
    fn a_failed_upload_never_repeats_the_address() {
        let e = upload_file(SECRET_URL, "image/png", &[1, 2, 3]).unwrap_err();
        assert!(!e.contains("SECRET"), "{e}");
    }

    // ----- C3: whether this build may sync -----------------------------------

    fn fine() -> Result<Compat, String> {
        Ok(Compat { ok: true, min_version: "0.16.0".into() })
    }

    fn too_old(min: &str) -> Result<Compat, String> {
        Ok(Compat { ok: false, min_version: min.into() })
    }

    fn unreachable() -> Result<Compat, String> {
        Err("connection lost".into())
    }

    fn connected() -> VersionCheck {
        let mut v = VersionCheck::default();
        assert!(v.connection(true), "the first connection asks");
        v
    }

    fn wait(v: Verdict) -> u64 {
        match v {
            Verdict::RetryIn(d) => d.as_secs(),
            other => panic!("expected a retry, got {other:?}"),
        }
    }

    #[test]
    fn nothing_syncs_until_the_cloud_says_this_build_is_fine() {
        let mut v = connected();
        assert!(!v.may_sync(), "not asked yet");
        assert_eq!(v.answer(fine()), Verdict::Quiet);
        assert!(v.may_sync());
    }

    #[test]
    fn too_old_stops_syncing_tells_once_and_a_later_fine_lifts_it() {
        let mut v = connected();
        assert_eq!(v.answer(too_old("0.17.0")), Verdict::TellTooOld("0.17.0".into()));
        assert!(!v.may_sync());
        assert_eq!(v.answer(too_old("0.17.0")), Verdict::Quiet, "already told");
        assert_eq!(v.answer(too_old("0.18.0")), Verdict::TellTooOld("0.18.0".into()), "a new minimum is told");
        assert_eq!(v.answer(fine()), Verdict::Quiet);
        assert!(v.may_sync(), "lifted");
        assert_eq!(v.answer(too_old("0.18.0")), Verdict::TellTooOld("0.18.0".into()), "raised again later: told again");
        assert!(!v.may_sync());
    }

    #[test]
    fn a_reconnect_asks_again_and_holds_everything_until_answered() {
        let mut v = connected();
        v.answer(fine());
        assert!(!v.connection(true), "still connected: nothing to ask");
        assert!(!v.connection(false));
        assert!(!v.may_sync(), "offline");
        assert!(v.connection(true), "back: asks again");
        assert!(!v.may_sync(), "held until the answer");
        v.answer(fine());
        assert!(v.may_sync());
    }

    #[test]
    fn an_answer_that_arrives_offline_doesnt_open_the_way() {
        let mut v = connected();
        v.connection(false);
        v.answer(fine());
        assert!(!v.may_sync());
        assert!(v.connection(true));
        assert!(!v.may_sync(), "asked again on the new connection");
    }

    #[test]
    fn a_failed_check_retries_with_a_growing_wait_and_changes_nothing() {
        let mut v = connected();
        let waits: Vec<u64> = (0..7).map(|_| wait(v.answer(unreachable()))).collect();
        assert_eq!(waits, [30, 60, 120, 240, 300, 300, 300], "doubling, at most five minutes");
        assert!(!v.may_sync(), "never answered");
        // Fine, then the six-hour check fails: syncing goes on, the wait starts over.
        v.answer(fine());
        assert_eq!(wait(v.answer(unreachable())), 30);
        assert!(v.may_sync());
        // Too old, then a failure: still stopped, and not told again.
        v.answer(too_old("0.17.0"));
        assert_eq!(wait(v.answer(unreachable())), 30);
        assert!(!v.may_sync());
        assert_eq!(v.answer(too_old("0.17.0")), Verdict::Quiet);
    }

    #[test]
    fn while_waiting_only_the_newest_report_of_each_kind_is_kept() {
        let mut held = Vec::new();
        hold(&mut held, Event::Removed("b1".into()));
        hold(&mut held, Event::Problem("first".into()));
        hold(&mut held, Event::Messages(Vec::new()));
        hold(&mut held, Event::Problem("second".into()));
        assert_eq!(held.len(), 3, "{held:?}");
        assert!(matches!(&held[0], Event::Removed(id) if id == "b1"));
        assert!(matches!(&held[1], Event::Messages(_)));
        assert!(matches!(&held[2], Event::Problem(p) if p == "second"));
    }
}
