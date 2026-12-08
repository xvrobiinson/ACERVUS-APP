//! Change history (Visual Evolution P1-8a, the owner's pick 1A; the web's
//! `src/screens/history.tsx`): every create, edit and deletion in the
//! business, who made it and what changed, in plain words
//! (`ui::history_text`). Read from the cloud 40 at a time (`data:changes`),
//! online only; the change log on this PC lacks who made each change. Opened
//! from the profile panel by everyone but collectors (the cloud refuses them
//! the whole business's history).

use std::collections::HashMap;
use std::time::Instant;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::{Value, json};

use crate::app::{Route, VzApp};
use crate::i18n::t;
use crate::sync::outbox::Outcome;
use crate::sync::replica::Entity;
use crate::ui::components::{Tone, pill, sel};
use crate::ui::history_text::{self, CloudChange, Fmt, Folded, HistoryText, Names};
use crate::ui::kit::{Banner, BannerTone, Button, Empty, Skeleton, SkeletonClock, Wait};
use crate::ui::screens::next_parts::{card, page_head};
use crate::ui::theme::{Palette, Typeset as _, palette, tabular, text};

/// How many changes one page asks for (the web's `initialNumItems`).
const PAGE: usize = 40;

/// The History page's state: what came so far and where the next page starts.
#[derive(Default)]
pub(crate) struct ChangesPage {
    rows: Vec<CloudChange>,
    cursor: Option<String>,
    done: bool,
    loading: bool,
    /// The cloud said no to the last read.
    refused: bool,
    /// The last read got no answer (no connection).
    unreachable: bool,
    /// A read was sent since the page opened (else it reads once online).
    tried: bool,
    clock: SkeletonClock,
    /// Team members' names by member record id (`businesses:members`).
    members: HashMap<String, String>,
    /// The names the rows use, worked out when an answer arrives (not on
    /// every frame).
    names: BookNames,
    /// Counts each fresh start, so an answer to an older one is dropped.
    round: u64,
    /// Made-up changes for screenshots in the isolated demo (debug starts
    /// `history-demo`, `history-skeleton`).
    demo: bool,
}

/// The names the history looks up, from the books on this PC by cloud id.
#[derive(Default)]
struct BookNames {
    clients: HashMap<String, String>,
    loans: HashMap<String, (String, String)>,
    members: HashMap<String, String>,
}

impl Names for BookNames {
    fn client(&self, id: &str) -> Option<String> {
        self.clients.get(id).cloned()
    }
    fn member(&self, id: &str) -> Option<String> {
        self.members.get(id).cloned()
    }
    fn loan(&self, id: &str) -> Option<(String, String)> {
        self.loans.get(id).cloned()
    }
}

impl VzApp {
    /// Opens Change history and reads its first page again.
    pub(crate) fn open_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate(Route::History, window, cx);
        let round = self.changes.round + 1;
        self.changes = ChangesPage { round, ..ChangesPage::default() };
        self.load_members_for_history(window, cx);
        self.load_changes(window, cx);
    }

    /// Made-up changes for screenshots (the isolated demo only); `waiting`
    /// keeps the first page loading so the placeholders show.
    pub(crate) fn open_history_demo(&mut self, waiting: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate(Route::History, window, cx);
        let mut page = ChangesPage { demo: true, done: true, ..ChangesPage::default() };
        if waiting {
            page.loading = true;
            page.clock.start(Instant::now() - std::time::Duration::from_secs(1));
        } else {
            page.rows = demo_changes().iter().filter_map(CloudChange::from_json).collect();
        }
        self.changes = page;
        self.changes.names = self.history_names();
    }

    fn history_online(&self) -> bool {
        self.changes.demo || self.history_business().is_some()
    }

    fn history_business(&self) -> Option<String> {
        self.cloud.as_ref().filter(|c| c.online).and_then(|c| c.linked.clone())
    }

    /// The next 40 changes, or the first.
    pub(crate) fn load_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = &self.changes;
        if page.loading || page.done {
            return;
        }
        let Some(business) = self.history_business() else { return };
        let args = json!({
            "businessId": business,
            "paginationOpts": { "numItems": PAGE, "cursor": page.cursor },
        });
        let Some(answer) = self.cloud_query("data:changes", args) else { return };
        let round = page.round;
        let first = page.rows.is_empty();
        self.changes.loading = true;
        self.changes.tried = true;
        self.changes.refused = false;
        self.changes.unreachable = false;
        if first {
            let now = Instant::now();
            self.changes.clock.start(now);
            self.wake_history(self.changes.clock.wake_in(true, now), window, cx);
        }
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let outcome = answer.await.unwrap_or(Outcome::NoAnswer);
            let _ = this.update_in(cx, |app, window, cx| {
                if app.changes.round != round {
                    return;
                }
                let page = &mut app.changes;
                page.loading = false;
                match outcome {
                    Outcome::Accepted(v) => {
                        let rows = v.get("page").and_then(Value::as_array).cloned().unwrap_or_default();
                        page.rows.extend(rows.iter().filter_map(CloudChange::from_json));
                        page.done = v.get("isDone").and_then(Value::as_bool).unwrap_or(true);
                        page.cursor = v.get("continueCursor").and_then(Value::as_str).map(str::to_string);
                    }
                    Outcome::Refused(_) => page.refused = true,
                    Outcome::NoAnswer | Outcome::NotSent => page.unreachable = true,
                }
                let wake = page.clock.wake_in(false, Instant::now());
                app.changes.names = app.history_names();
                app.wake_history(wake, window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The team's names, for changes to members.
    fn load_members_for_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(business) = self.history_business() else { return };
        let Some(answer) = self.cloud_query("businesses:members", json!({ "businessId": business })) else { return };
        let round = self.changes.round;
        cx.spawn_in(window, async move |this, cx| {
            let outcome = answer.await.unwrap_or(Outcome::NoAnswer);
            let _ = this.update(cx, |app, cx| {
                if let (Outcome::Accepted(v), true) = (outcome, app.changes.round == round) {
                    let people: Vec<crate::ui::screens::team::Member> = serde_json::from_value(v).unwrap_or_default();
                    app.changes.members = people.into_iter().map(|m| (m.id, m.name)).collect();
                    app.changes.names = app.history_names();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Draws the page again when the placeholders may come or go.
    fn wake_history(&self, after: Option<std::time::Duration>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(after) = after else { return };
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(after + std::time::Duration::from_millis(16)).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// Clients and loans by their cloud ids, named as on this PC.
    fn history_names(&self) -> BookNames {
        let ids = |e: Entity| -> HashMap<i64, String> {
            self.store.cloud_ids(e).unwrap_or_default().into_iter().map(|(remote, local)| (local, remote)).collect()
        };
        let (client_ids, loan_ids) = (ids(Entity::Client), ids(Entity::Loan));
        let clients = self.snap.clients.iter().filter_map(|c| Some((client_ids.get(&c.id)?.clone(), c.full_name.clone()))).collect();
        let loans = self
            .snap
            .loans
            .iter()
            .filter_map(|l| {
                let remote = loan_ids.get(&l.id)?.clone();
                let client = client_ids.get(&l.client_id).cloned().unwrap_or_default();
                Some((remote, (self.snap.loan_label(l.id), client)))
            })
            .collect();
        let mut names = BookNames { clients, loans, members: self.changes.members.clone() };
        if self.changes.demo {
            // The made-up changes name the demo's first loan and its client.
            if let Some(l) = self.snap.loans.first() {
                let who = self.snap.clients.iter().find(|c| c.id == l.client_id).map(|c| c.full_name.clone()).unwrap_or_default();
                names.clients.insert("client-demo".into(), who);
                names.loans.insert("loan-h1".into(), (self.snap.loan_label(l.id), "client-demo".into()));
            }
            names.clients.insert("client-h2".into(), "Sofía Méndez".into());
        }
        names
    }

    pub(crate) fn render_history_next(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let online = self.history_online();
        let header = page_head(&p, t("History", "Historial"), None, Vec::new());
        // Opened offline: the first page is read once the app is back online.
        if online && !self.changes.demo && !self.changes.tried {
            cx.defer_in(window, |this, w, cx| {
                // Several frames may queue this before it runs: once only.
                if this.changes.tried {
                    return;
                }
                this.load_members_for_history(w, cx);
                this.load_changes(w, cx);
            });
        }
        let page = &mut self.changes;
        let loading = page.loading && page.rows.is_empty();
        let wait = if online { page.clock.state(loading, Instant::now()) } else { Wait::Content };
        let unreachable = online && page.unreachable;
        let offline = (!online || unreachable).then(|| {
            let banner = Banner::new(BannerTone::Offline, t("The history needs a connection.", "El historial necesita conexión."));
            match unreachable {
                true => banner
                    .action(
                        Button::new("history-retry-offline")
                            .small()
                            .label(t("Try again", "Reintentar"))
                            .on_click(cx.listener(|this, _, w, cx| this.load_changes(w, cx))),
                    )
                    .into_any_element(),
                false => banner.into_any_element(),
            }
        });
        let failed = (online && page.refused).then(|| {
            Banner::new(
                BannerTone::Error,
                t(
                    "The history could not be loaded. Try again in a moment.",
                    "No se pudo cargar el historial. Inténtalo de nuevo en un momento.",
                ),
            )
            .action(
                Button::new("history-retry")
                    .small()
                    .label(t("Try again", "Reintentar"))
                    .on_click(cx.listener(|this, _, w, cx| this.load_changes(w, cx))),
            )
            .into_any_element()
        });
        let body = match wait {
            Wait::Nothing => None,
            Wait::Skeleton => Some(Skeleton::new("history-skeleton", 6).into_any_element()),
            Wait::Content => Some(self.history_list(&p)),
        };
        let more = (online && !self.changes.done && !self.changes.rows.is_empty()).then(|| {
            Button::new("history-more")
                .wide()
                .label(t("Load more", "Cargar más"))
                .loading(self.changes.loading)
                .on_click(cx.listener(|this, _, w, cx| this.load_changes(w, cx)))
                .into_any_element()
        });
        v_flex().gap(px(14.)).child(header).children(offline).children(failed).children(body).children(more).into_any_element()
    }

    fn history_list(&self, p: &Palette) -> AnyElement {
        let page = &self.changes;
        if page.rows.is_empty() {
            if page.loading || page.refused || page.unreachable || !page.tried && !page.demo || !self.history_online() {
                return div().into_any_element();
            }
            return card().child(Empty::new("history", t("No changes yet.", "Aún no hay cambios."))).into_any_element();
        }
        let fmt = Fmt::from_settings(self.settings());
        let names = &page.names;
        let style = self.settings().date_style;
        let rows = history_text::fold_late_fees(&page.rows).into_iter().enumerate().map(|(i, item)| {
            let (c, d, act) = match &item {
                Folded::One(c) => (*c, history_text::describe_change(c, &fmt, names), c.action.as_str()),
                // A folded group of late fees reads as one change.
                Folded::Fees(list) => (list[0], history_text::describe_fee_group(list, &fmt, names), "update"),
            };
            history_row(p, i, c, d, act, style)
        });
        card().child(v_flex().py(px(4.)).children(rows)).into_any_element()
    }
}

/// One change: its pill and subject, when and who, the fields, the reason.
fn history_row(p: &Palette, i: usize, c: &CloudChange, d: HistoryText, act: &str, style: crate::utils::dates::DateStyle) -> Div {
    let (word, tone) = match act {
        "create" => (t("Created", "Creado"), Tone::Positive),
        "delete" => (t("Deleted", "Eliminado"), Tone::Negative),
        _ => (t("Changed", "Cambiado"), Tone::Warning),
    };
    let when = format!("{} · {}", crate::app::support::until_label(c.created_at, style), c.user_name);
    let lines = (!d.lines.is_empty()).then(|| {
        v_flex().pt(px(8.)).gap(px(4.)).children(d.lines.into_iter().map(|l| {
            let value = match (l.from, l.to) {
                (Some(from), Some(to)) => h_flex()
                    .flex_wrap()
                    .items_center()
                    .child(div().text_color(p.muted).line_through().child(from))
                    .child(div().mx(px(6.)).text_color(p.faint).child("→"))
                    .child(div().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(to))
                    .into_any_element(),
                _ => div().text_color(p.text).child(l.value.unwrap_or_default()).into_any_element(),
            };
            h_flex()
                .items_start()
                .gap(px(16.))
                .typeset(text::BODY)
                .font_features(tabular())
                .child(div().flex_none().w(px(170.)).text_color(p.muted).child(l.label))
                .child(div().flex_1().min_w_0().child(value))
        }))
    });
    let reason =
        (!d.reason.is_empty()).then(|| div().pt(px(6.)).typeset(text::BODY).italic().text_color(p.muted).child(format!("“{}”", d.reason)));
    v_flex()
        .px(px(20.))
        .py(px(12.))
        .when(i > 0, |d| d.border_t_1().border_color(p.rule))
        .child(
            h_flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .child(pill(p, word, tone))
                .child(div().typeset(text::LABEL).text_color(p.text).child(sel(d.subject))),
        )
        .child(div().pt(px(2.)).typeset(text::CAPTION).font_features(tabular()).text_color(p.faint).child(sel(when)))
        .children(lines)
        .children(reason)
}

/// A few made-up changes in the cloud's shape, for screenshots.
fn demo_changes() -> Vec<Value> {
    let day = 86_400_000_i64;
    let now = chrono::Utc::now().timestamp_millis();
    let row = |id: &str, entity: &str, action: &str, changes: Value, reason: &str, who: &str, ago: i64| {
        json!({ "_id": id, "entity": entity, "entityId": format!("{entity}-{id}"), "action": action, "changes": changes,
                "reason": reason, "userId": "u1", "userName": who, "createdAt": now - ago })
    };
    vec![
        row(
            "h1",
            "loan",
            "update",
            json!([{ "field": "rate", "old": "100000", "new": "125000" }, { "field": "frequency", "old": "weekly", "new": "biweekly" }]),
            "The client asked for a longer cycle",
            "Alex",
            3_600_000,
        ),
        row(
            "h2",
            "client",
            "create",
            json!([{ "field": "fullName", "old": "", "new": "Sofía Méndez" }, { "field": "phone", "old": "", "new": "809-555-0142" }]),
            "",
            "Alex",
            day / 3,
        ),
        row(
            "h3",
            "entry",
            "create",
            json!([{ "field": "kind", "old": "", "new": "expense" }, { "field": "amount", "old": "", "new": "125000" }, { "field": "notes", "old": "", "new": "Office rent" }]),
            "",
            "Jordan",
            day,
        ),
        {
            let mut r = row(
                "h4",
                "payment",
                "delete",
                json!([{ "field": "amount", "old": "450000", "new": "" }]),
                "Entered twice",
                "Alex",
                day * 2,
            );
            r["loanId"] = json!("loan-h1");
            r
        },
        row("h5", "settings", "update", json!([{ "field": "defaultRate", "old": "100000", "new": "150000" }]), "", "Alex", day * 4),
    ]
}
