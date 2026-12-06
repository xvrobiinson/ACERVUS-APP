//! Restoring a backup of a cloud business: the backup's books replace the
//! business's in the cloud, for every phone and PC (the Owner only). The
//! safe restore (S6) has two steps. First the cloud works out what the
//! backup would change and the dialog shows it: what leaves, comes back or
//! changes in the money records, which clients leave or come back, and what
//! stays (the team, invitations, settings, logo, each client's collector and
//! ID photo). Then, once the name is typed, the restore sends those changes
//! back unchanged with one operation id: the cloud refuses if the books
//! changed since (the dialog then shows the new changes), and a retry after
//! a lost answer never restores twice. A copy of the books as they are now
//! goes to the backups folder first, and the server keeps one for 2 years
//! (no undo is promised: support may be able to put it back, D1 of
//! 2026-12-03).

use std::path::PathBuf;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::sheet;
use super::{error_banner, value};
use crate::app::VzApp;
use crate::app::drive_restore::DecryptedCopy;
use crate::i18n::{count, t};
use crate::sync::import::{self, Counts};
use crate::sync::outbox::Outcome;
use crate::sync::restore::{Kind, Preview, Side};
use crate::sync::wire::Role;
use crate::tr;
use crate::ui::kit::Button;
use crate::ui::theme::{RADIUS_CONTROL, Typeset as _, palette, space, text};

/// Where the two steps are.
enum Step {
    /// Reading the backup and asking the cloud what it would change.
    Checking,
    /// The cloud didn't say (no connection, suspended, too large…).
    Unchecked,
    /// The changes the Owner sees, and the prepared backup they belong to.
    Ready { args: serde_json::Value, preview: Preview, shown: Vec<Section> },
}

/// One list as the Owner reads it.
struct Section {
    heading: String,
    rows: Vec<String>,
}

pub struct RestoreForm {
    app: WeakEntity<VzApp>,
    source: PathBuf,
    business_id: String,
    name: String,
    /// When the backup was made, as shown and as the cloud's history keeps it.
    made: (String, String),
    now: Counts,
    backup: Counts,
    /// Why this backup can't be restored here, if it can't.
    problem: Option<String>,
    step: Step,
    /// One per restore: a retry sends it again, so it is done once.
    op_id: String,
    pub confirm: Entity<InputState>,
    busy: bool,
    error: Option<String>,
    /// An encrypted Drive copy's books (B3 Q9), deleted with this window.
    _copy: Option<DecryptedCopy>,
    _subs: Vec<Subscription>,
}

/// When `path` was last written, in local time.
fn made_on(path: &std::path::Path) -> Option<chrono::DateTime<chrono::Local>> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok().map(chrono::DateTime::from)
}

/// When a backup was made, as shown and as the cloud's history keeps it.
fn made_shown(d: chrono::DateTime<chrono::Local>) -> (String, String) {
    (d.format("%Y-%m-%d %H:%M").to_string(), d.format("%Y-%m-%d").to_string())
}

/// The heading of one list.
fn heading(kind: Kind, side: Side, n: usize) -> String {
    match (kind, side) {
        (Kind::Payments, Side::Leave) => tr!("Payments that leave ({n})", "Pagos que salen ({n})"),
        (Kind::Payments, Side::Back) => tr!("Payments that come back ({n})", "Pagos que vuelven ({n})"),
        (Kind::Payments, Side::Change) => tr!("Payments that change ({n})", "Pagos que cambian ({n})"),
        (Kind::Loans, Side::Leave) => tr!("Loans that leave ({n})", "Préstamos que salen ({n})"),
        (Kind::Loans, Side::Back) => tr!("Loans that come back ({n})", "Préstamos que vuelven ({n})"),
        (Kind::Loans, Side::Change) => tr!("Loans that change ({n})", "Préstamos que cambian ({n})"),
        (Kind::Capital, Side::Leave) => tr!("Capital records that leave ({n})", "Movimientos de capital que salen ({n})"),
        (Kind::Capital, Side::Back) => tr!("Capital records that come back ({n})", "Movimientos de capital que vuelven ({n})"),
        (Kind::Capital, Side::Change) => tr!("Capital records that change ({n})", "Movimientos de capital que cambian ({n})"),
        (Kind::Entries, Side::Leave) => tr!("Income and expenses that leave ({n})", "Ingresos y gastos que salen ({n})"),
        (Kind::Entries, Side::Back) => tr!("Income and expenses that come back ({n})", "Ingresos y gastos que vuelven ({n})"),
        (Kind::Entries, Side::Change) => tr!("Income and expenses that change ({n})", "Ingresos y gastos que cambian ({n})"),
    }
}

/// The preview as lists to read, with the business's money and dates.
/// Clients are named: those that leave from the books now, those that come
/// back from the backup's (`backup_names`, by the cloud's numbers).
fn sections(preview: &Preview, app: &VzApp, backup_names: &std::collections::HashMap<i64, String>) -> Vec<Section> {
    use crate::database::repositories::changes::Entity;
    let settings = app.settings();
    let money = settings.money();
    let day =
        |on: &str| chrono::NaiveDate::parse_from_str(on, "%Y-%m-%d").map_or_else(|_| on.to_string(), |d| settings.date_style.format(d));
    let mut out = Vec::new();
    for kind in Kind::ALL {
        let entity = if kind == Kind::Payments { Entity::Payment } else { Entity::Loan };
        for side in Side::ALL {
            let items = preview.items(kind, side);
            if items.is_empty() {
                continue;
            }
            let rows = items
                .iter()
                .map(|i| {
                    let now = format!("{} · {}", day(&i.on), money.format(i.amount));
                    match &i.backup {
                        Some((on, amount)) => {
                            let what =
                                i.fields.iter().map(|f| crate::ui::history::field_label(entity, preview_field(f))).collect::<Vec<_>>();
                            format!("{now} → {} · {} ({})", day(on), money.format(*amount), what.join(", "))
                        }
                        None => now,
                    }
                })
                .collect();
            out.push(Section { heading: heading(kind, side, items.len()), rows });
        }
    }
    let leave: Vec<String> = preview.client_nos(Side::Leave).into_iter().map(|no| app.snap.client_name(no).to_string()).collect();
    if !leave.is_empty() {
        let n = leave.len();
        out.push(Section { heading: tr!("Clients that leave ({n})", "Clientes que salen ({n})"), rows: leave });
    }
    let back: Vec<String> =
        preview.client_nos(Side::Back).into_iter().map(|no| backup_names.get(&no).cloned().unwrap_or_else(|| "—".to_string())).collect();
    if !back.is_empty() {
        let n = back.len();
        out.push(Section { heading: tr!("Clients that come back ({n})", "Clientes que vuelven ({n})"), rows: back });
    }
    out
}

/// The history's name for a field the preview names.
fn preview_field(f: &str) -> &str {
    match f {
        "on" => "occurred_on",
        "loanNo" => "loan",
        "clientNo" => "client",
        other => other,
    }
}

impl RestoreForm {
    pub fn new(
        app: WeakEntity<VzApp>,
        source: PathBuf,
        business_id: String,
        name: String,
        now: Counts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let confirm = cx.new(|cx| InputState::new(window, cx));
        let subs = vec![cx.subscribe_in(&confirm, window, |_, _, ev: &InputEvent, _, cx| {
            if let InputEvent::Change = ev {
                cx.notify()
            }
        })];
        let made = made_on(&source).map_or_else(Default::default, made_shown);
        let problem = Self::problem(&source, &business_id);
        if problem.is_none() {
            cx.defer_in(window, |form, window, cx| form.check(window, cx));
        }
        Self {
            app,
            backup: import::counts(&source),
            source,
            business_id,
            name,
            made,
            now,
            problem,
            step: Step::Checking,
            op_id: crate::sync::outbox::new_op_id(),
            confirm,
            busy: false,
            error: None,
            _copy: None,
            _subs: subs,
        }
    }

    /// The books of an encrypted Drive copy: shown with when the copy was
    /// made (authenticated, unlike a file's date), and deleted with this.
    pub(crate) fn decrypted(mut self, copy: DecryptedCopy) -> Self {
        self.made = made_shown(copy.made().with_timezone(&chrono::Local));
        self._copy = Some(copy);
        self
    }

    /// Only an intact backup of this business, made where the whole of it
    /// was (the Owner's or an Admin's PC, under any of its accounts), can
    /// come back (Q17). Books from before the cloud come in by moving them
    /// to a business of their own. This only saves a pointless try: the
    /// backup's link proves nothing, and the cloud checks everything again.
    fn problem(source: &std::path::Path, business_id: &str) -> Option<String> {
        let link = crate::services::Store::inspect_backup(source).and_then(|_| crate::sync::replica::file_link(source));
        let link = match link {
            Ok(link) => link,
            Err(e) => return Some(crate::sync::refusal::unreadable_backup(&e)),
        };
        match link {
            None => Some(crate::sync::refusal::not_linked().into()),
            Some(l) if l.business_id != business_id => {
                let other = l.business_name;
                Some(tr!(
                    "This backup is of another business, {other}. Open that business to restore it.",
                    "Esta copia es de otro negocio, {other}. Abre ese negocio para restaurarla."
                ))
            }
            Some(l) if l.role == Role::Collector => Some(
                t(
                    "This backup comes from a collector's PC, which holds only part of the books. Use a backup made on the Owner's or an Admin's PC.",
                    "Esta copia viene de la PC de un cobrador, que tiene solo parte de los registros. Usa una copia hecha en la PC del dueño o de un administrador.",
                )
                .into(),
            ),
            _ => None,
        }
    }

    /// Step one: reads the backup and asks the cloud what it would change.
    /// Asked again after the books changed, or when the Owner checks again.
    fn check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(today) =
            self.app.read_with(cx, |app, _| app.store.cloud_link().ok().flatten().map_or_else(crate::utils::dates::today, |l| l.today))
        else {
            return;
        };
        self.step = Step::Checking;
        cx.notify();
        let source = self.source.clone();
        let prepared = cx.background_spawn(async move { import::prepare(&source, "UTC", today) });
        let business = self.business_id.clone();
        cx.spawn_in(window, async move |this, cx| {
            let args = match prepared.await {
                Ok(p) => p.args,
                Err(e) => {
                    log::error!("backup not read for the cloud: {e:#}");
                    let _ = this.update(cx, |form, cx| {
                        form.step = Step::Unchecked;
                        form.error = Some(tr!("This backup couldn't be read: {e}", "No se pudo leer esta copia: {e}"));
                        cx.notify();
                    });
                    return;
                }
            };
            let query = crate::sync::restore::preview_args(&business, &args);
            let answer = this
                .update(cx, |form, cx| form.app.read_with(cx, |app, _| app.cloud_query("imports:restorePreview", query)))
                .ok()
                .and_then(Result::ok)
                .flatten();
            let outcome = match answer {
                Some(a) => a.await.unwrap_or(Outcome::NoAnswer),
                None => Outcome::NotSent,
            };
            let _ = this.update(cx, |form, cx| form.checked(outcome, args, cx));
        })
        .detach();
    }

    fn checked(&mut self, outcome: Outcome, args: serde_json::Value, cx: &mut Context<Self>) {
        let preview = match &outcome {
            Outcome::Accepted(v) => Preview::read(v),
            _ => None,
        };
        let Some(preview) = preview else {
            self.step = Step::Unchecked;
            self.error = Some(match &outcome {
                Outcome::Accepted(_) => {
                    log::error!("restore preview of an unknown shape");
                    t(
                        "The cloud's answer couldn't be read, so nothing was restored. Update the app and try again.",
                        "No se pudo leer la respuesta de la nube, así que no se restauró nada. Actualiza la app e inténtalo de nuevo.",
                    )
                    .to_string()
                }
                other => self.app.read_with(cx, |app, _| app.call_failed(other)).unwrap_or_default(),
            });
            return cx.notify();
        };
        if preview.waiting > 0 {
            self.error = Some(crate::sync::refusal::waiting_to_restore());
        }
        let names = import::client_names(&self.source);
        let shown = self.app.read_with(cx, |app, _| sections(&preview, app, &names)).unwrap_or_default();
        self.step = Step::Ready { args, preview, shown };
        cx.notify();
    }

    /// The changes the Owner sees, once the cloud worked them out.
    fn ready(&self) -> Option<(&serde_json::Value, &Preview)> {
        match &self.step {
            Step::Ready { args, preview, .. } if preview.waiting == 0 => Some((args, preview)),
            _ => None,
        }
    }

    fn confirmed(&self, cx: &App) -> bool {
        value(&self.confirm, cx).trim() == self.name
    }

    /// Step two: the restore, with the changes the Owner saw.
    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.problem.is_some() || !self.confirmed(cx) {
            return;
        }
        let Some((args, preview)) = self.ready() else { return };
        let args = crate::sync::restore::restore_args(args, &self.business_id, &self.name, &self.made.1, preview, &self.op_id);
        // First a copy of the books as they are now.
        let ready = self.app.update(cx, |app, _| {
            let dir = app.store.backups_dir();
            let safety = dir.join(format!("before-restore-{}.db", chrono::Local::now().format("%Y%m%d-%H%M%S")));
            std::fs::create_dir_all(&dir).map_err(anyhow::Error::from).and_then(|()| app.store.backup_to(&safety)).map(|()| safety)
        });
        let safety = match ready {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => {
                self.error = Some(tr!(
                    "Nothing was restored: a copy of the books as they are now couldn't be saved first ({e:#}).",
                    "No se restauró nada: no se pudo guardar primero una copia de los registros actuales ({e:#})."
                ));
                return cx.notify();
            }
            Err(_) => return,
        };
        self.busy = true;
        self.error = None;
        cx.notify();
        let answer = self.app.read_with(cx, |app, _| app.cloud_call("imports:restoreBook", args)).ok().flatten();
        cx.spawn_in(window, async move |this, cx| {
            let outcome = match answer {
                Some(a) => a.await.unwrap_or(Outcome::NoAnswer),
                None => Outcome::NotSent,
            };
            let _ = this.update_in(cx, |form, window, cx| form.answered(outcome, safety, window, cx));
        })
        .detach();
    }

    fn answered(&mut self, outcome: Outcome, safety: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = false;
        if matches!(outcome, Outcome::Accepted(_)) {
            window.close_dialog(cx);
            let (date, saved) = (self.made.0.clone(), safety.display().to_string());
            let _ = self.app.update(cx, |app, cx| {
                app.notify_success(
                    tr!(
                        "Restored. Every phone and PC shows the books from {date} at its next sync. The books as they were are saved in {saved}.",
                        "Restaurado. Cada teléfono y PC muestra los registros del {date} en su próxima sincronización. Los registros como estaban se guardaron en {saved}."
                    ),
                    window,
                    cx,
                );
                app.pump(window, cx);
            });
            return;
        }
        self.error = Some(match &outcome {
            Outcome::Refused(e) if e["code"] == "import_mismatch" => {
                log::error!("restore refused, {} figures differ", crate::sync::refusal::differences_count(e));
                t(
                    "The cloud worked out some of this backup's figures differently, so nothing was restored. The business is unchanged.",
                    "La nube calculó algunas cifras de esta copia de otra forma, así que no se restauró nada. El negocio sigue igual.",
                )
                .to_string()
            }
            Outcome::Refused(e) if e["code"] == "import_stale" => t(
                "The day changed while restoring. Nothing was restored; try again.",
                "El día cambió mientras se restauraba. No se restauró nada; inténtalo de nuevo.",
            )
            .to_string(),
            // A lost answer may mean it was restored: the same operation id
            // goes again, so the cloud gives the first result.
            Outcome::NoAnswer => t(
                "The answer was lost, so it isn't known whether the books were restored. Try again: it won't be done twice.",
                "Se perdió la respuesta, así que no se sabe si se restauraron los registros. Inténtalo de nuevo: no se hará dos veces.",
            )
            .to_string(),
            _ => self.app.read_with(cx, |app, _| app.call_failed(&outcome)).unwrap_or_default(),
        });
        // Refusals a fresh look settles: the books changed since the
        // preview, the day changed (the figures are worked out for today), or
        // a collector payment is waiting now. Read the backup and preview
        // again; nothing was restored under this operation id, so it stays.
        let again = |e: &serde_json::Value| {
            (e["code"] == "stale" && e["field"] == "acknowledged")
                || e["code"] == "import_stale"
                || e["reason"] == "collector_payment_waiting"
        };
        if matches!(&outcome, Outcome::Refused(e) if again(e)) {
            // A waiting collector payment is said by the new preview while
            // one still waits, never after they are decided.
            let waiting = matches!(&outcome, Outcome::Refused(e) if e["reason"] == "collector_payment_waiting");
            let error = self.error.take().filter(|_| !waiting);
            self.check(window, cx);
            self.error = error;
        }
        cx.notify();
    }
}

impl RestoreForm {
    /// Asks the cloud again (after no answer, or once the collector
    /// payments are decided).
    fn check_again(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("restore-check")
            .small()
            .label(t("Check again", "Revisar de nuevo"))
            .on_click(cx.listener(|form, _, window, cx| {
                form.error = None;
                form.check(window, cx);
            }))
            .into_any_element()
    }
}

impl Render for RestoreForm {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let name = self.name.clone();
        let date = self.made.0.clone();
        let line = |label: String, c: Counts| {
            let Counts { clients, loans, payments } = c;
            let counted = [
                count(clients, "client", "clients", "cliente", "clientes"),
                count(loans, "loan", "loans", "préstamo", "préstamos"),
                count(payments, "payment", "payments", "pago", "pagos"),
            ];
            h_flex()
                .justify_between()
                .gap(px(space::M))
                .child(div().text_color(p.muted).child(label))
                .child(div().text_color(p.text).child(counted.join(" · ")))
        };
        let compare = v_flex()
            .gap(px(space::XS))
            .p(px(space::M))
            .rounded(px(RADIUS_CONTROL))
            .bg(p.raised)
            .typeset(text::BODY)
            .child(line(t("Now", "Ahora").to_string(), self.now))
            .child(line(tr!("Backup of {date}", "Copia del {date}"), self.backup));
        // What the cloud says would change, once it said.
        let changes = match &self.step {
            _ if self.problem.is_some() => None,
            Step::Checking => Some(
                div()
                    .typeset(text::BODY)
                    .text_color(p.muted)
                    .child(t("Looking at what this restore changes…", "Revisando qué cambia esta restauración…"))
                    .into_any_element(),
            ),
            Step::Unchecked => Some(self.check_again(cx)),
            Step::Ready { preview, .. } if preview.waiting > 0 => Some(self.check_again(cx)),
            Step::Ready { preview, shown, .. } => {
                let mut list = v_flex().gap(px(space::S)).p(px(space::M)).rounded(px(RADIUS_CONTROL)).bg(p.raised).typeset(text::BODY);
                if preview.nothing_changes() {
                    list = list.child(div().text_color(p.text).child(t(
                        "No payment, loan, capital record, income, expense or client changes.",
                        "Ningún pago, préstamo, movimiento de capital, ingreso, gasto ni cliente cambia.",
                    )));
                }
                for s in shown {
                    list = list.child(
                        v_flex()
                            .gap(px(space::XS))
                            .child(div().text_color(p.text).child(s.heading.clone()))
                            .children(s.rows.iter().map(|r| div().text_color(p.muted).child(r.clone()))),
                    );
                }
                let leaving = preview.leaving;
                if leaving > 0 {
                    list = list.child(div().text_color(p.muted).child(tr!(
                        "Collector payments that leave with their loan or client: {leaving}. The cloud keeps them in its copy.",
                        "Cobros que salen con su préstamo o cliente: {leaving}. La nube los guarda en su copia."
                    )));
                }
                // An old backup can list many records: they scroll, and the
                // name and the button stay in view.
                Some(div().id("restore-changes").max_h(px(260.)).overflow_y_scroll().child(list).into_any_element())
            }
        };
        let ready = self.problem.is_none() && self.ready().is_some();
        v_flex()
            .gap(px(space::L))
            .children(error_banner(&p, &self.problem.clone().or_else(|| self.error.clone())))
            .child(div().typeset(text::BODY).text_color(p.text).child(tr!(
                "{name}'s books go back to this backup, on every phone and PC. Everything recorded after it is lost: clients, loans, payments and edits.",
                "Los registros de {name} vuelven a esta copia, en cada teléfono y PC. Todo lo registrado después se pierde: clientes, préstamos, pagos y cambios."
            )))
            .child(compare)
            .children(changes)
            .child(div().typeset(text::BODY).text_color(p.muted).child(t(
                "The team, invitations, settings and logo stay, and each client keeps its collector and ID photo. Client details (name, phone, address, ID number) go back to the backup's. Changes other phones and PCs haven't sent yet will need review afterwards. A copy of the books as they are now is saved in the backups folder first. A copy of your current books is kept on the server for 2 years. Support may be able to put it back if needed.",
                "El equipo, las invitaciones, la configuración y el logo se quedan, y cada cliente conserva su cobrador y su foto. Los datos de los clientes (nombre, teléfono, dirección, identificación) vuelven a los de la copia. Los cambios que otros teléfonos y PCs aún no enviaron se tendrán que revisar después. Primero se guarda en la carpeta de copias una copia de los registros como están ahora. Una copia de tus registros actuales se guarda en el servidor durante 2 años. El soporte podría devolverla si hace falta.",
            )))
            .when(ready, |d| {
                d.child(sheet::field(&p, &tr!("Type “{name}” to confirm", "Escribe “{name}” para confirmar"), sheet::tall(Input::new(&self.confirm), &p), None, None))
            })
            .child(sheet::danger_footer(&p,
                "restore-cloud",
                if self.busy { t("Restoring…", "Restaurando…") } else { t("Restore for everyone", "Restaurar para todos") },
                ready && self.confirmed(cx) && !self.busy,
                cx.listener(|this, _, w, cx| this.submit(w, cx)),
            ))
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    // Here, not beside the form's code: the catalog check reads a file only
    // up to its first test-only part.
    impl RestoreForm {
        pub(crate) fn error_text(&self) -> Option<String> {
            self.problem.clone().or_else(|| self.error.clone())
        }
    }

    /// A backup file whose copy belongs to `business` with `role`, made
    /// under `user` (none: books from before the cloud).
    fn backup(dir: &std::path::Path, business: Option<(&str, &str, &str)>) -> PathBuf {
        let path = dir.join(format!("{}.db", business.map_or_else(|| "pc".to_string(), |b| format!("{}-{}", b.0, b.2))));
        drop(crate::services::Store::open(path.clone()).unwrap());
        if let Some((id, role, user)) = business {
            let c = rusqlite::Connection::open(&path).unwrap();
            c.execute(
                "INSERT INTO sync_state (id, business_id, business_name, timezone, user_id, role, today, applied_at) VALUES (1, ?1, 'Cobros del Este', 'America/Santo_Domingo', ?3, ?2, '2026-11-04', '2026-11-04T12:00:00Z')",
                rusqlite::params![id, role, user],
            )
            .unwrap();
        }
        path
    }

    #[test]
    fn only_a_whole_backup_of_this_business_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(RestoreForm::problem(&backup(dir.path(), Some(("b1", "admin", "u1"))), "b1"), None);
        let other = RestoreForm::problem(&backup(dir.path(), Some(("b2", "admin", "u1"))), "b1").unwrap();
        assert!(other.contains("Cobros del Este"), "{other}");
        assert!(
            RestoreForm::problem(&backup(dir.path(), Some(("b3", "collector", "u1"))), "b3").is_some(),
            "a collector's part of the books"
        );
        let junk = dir.path().join("junk.db");
        std::fs::write(&junk, b"not a database").unwrap();
        assert!(RestoreForm::problem(&junk, "b1").is_some());
    }

    /// Q17 (the owner, 2026-12-02): a backup of this business made under
    /// another of its accounts (an Admin's PC) may come back; the cloud's
    /// own checks decide, the backup's link proves nothing.
    #[test]
    fn a_backup_of_this_business_made_under_another_account_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(RestoreForm::problem(&backup(dir.path(), Some(("b1", "admin", "u2"))), "b1"), None);
        assert_eq!(RestoreForm::problem(&backup(dir.path(), Some(("b1", "owner", "u3"))), "b1"), None);
    }

    /// The cloud refuses a backup with no link (`not_linked`), so the form
    /// says so before anything is sent: books from before the cloud come in
    /// by moving them to a business of their own.
    #[test]
    fn a_backup_without_a_cloud_link_is_refused_before_sending() {
        let dir = tempfile::tempdir().unwrap();
        let unlinked = RestoreForm::problem(&backup(dir.path(), None), "b1").expect("refused");
        assert!(unlinked.contains("isn't linked to a cloud business"), "{unlinked}");
        // A backup from before cloud sync has no link table at all.
        let old = backup(dir.path(), None);
        rusqlite::Connection::open(&old).unwrap().execute_batch("DROP TABLE sync_state").unwrap();
        let older = RestoreForm::problem(&old, "b1").expect("refused");
        assert!(older.contains("isn't linked to a cloud business"), "{older}");
    }
}
