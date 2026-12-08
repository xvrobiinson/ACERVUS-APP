use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::dialog::DialogEntrance;
use gpui_kit::component::{WindowExt as _, h_flex, v_flex};
use gpui_kit::*;

use super::VzApp;
use crate::domain::portfolio::{CapitalKind, EntryKind};
use crate::i18n::t;
use crate::services::Store;
use crate::sync::change::Change;
use crate::tr;
use crate::ui::forms::adjust::AdjustForm;
use crate::ui::forms::capital::CapitalForm;
use crate::ui::forms::client::{ClientForm, OnCreated};
use crate::ui::forms::entry::EntryForm;
use crate::ui::forms::focus_once;
use crate::ui::forms::loan::LoanForm;
use crate::ui::forms::payment::PaymentForm;
use crate::ui::forms::reason::{ReasonForm, ReasonKind};
use crate::ui::theme::{palette, space};

/// Whether anything was typed into a form. Escape or a click outside then
/// asks before the typing is thrown away; the form's own Cancel button and
/// the X close it as before.
#[derive(Clone, Default)]
pub(crate) struct Changed(Rc<Cell<bool>>);

impl Changed {
    /// The form, watched for typing.
    pub(crate) fn watch(&self, form: impl IntoElement) -> Div {
        let typed = self.0.clone();
        div()
            .capture_key_down(move |e: &KeyDownEvent, _, _| {
                if changes_text(&e.keystroke) {
                    typed.set(true);
                }
            })
            .child(form)
    }

    /// [`Self::watch`] for a main form: while its Save holds (P1-7b) the
    /// form takes no clicks or keys, so nothing can open over it before it
    /// closes itself (`hold_then` closes the dialog on top).
    pub(crate) fn watch_held<F: Held + Render>(&self, form: &Entity<F>, cx: &App) -> Div {
        let holding = form.read(cx).holding();
        let still = form.downgrade();
        let body = self.watch(form.clone()).relative().capture_key_down(move |_, _, cx| {
            if still.upgrade().is_some_and(|f| f.read(cx).holding()) {
                cx.stop_propagation();
            }
        });
        if holding { body.child(div().absolute().inset_0().occlude()) } else { body }
    }

    /// The dialog's cancel check: closes at once when nothing was typed.
    pub(crate) fn ask(&self) -> impl Fn(&ClickEvent, &mut Window, &mut App) -> bool + 'static {
        let typed = self.0.clone();
        move |_, window, cx| {
            if !typed.get() {
                return true;
            }
            ask_discard(window, cx);
            false
        }
    }

    /// The same for a main form ([`Held`]): a choice in a picker counts as
    /// typing too (item 6), and while its Save shows "Saved" Escape and
    /// Close wait, since the form closes by itself (P1-7b).
    pub(crate) fn ask_form<F: Held + 'static>(&self, form: &Entity<F>) -> impl Fn(&ClickEvent, &mut Window, &mut App) -> bool + 'static {
        let (typed, form) = (self.0.clone(), form.clone());
        move |_, window, cx| {
            let f = form.read(cx);
            if f.holding() {
                return false;
            }
            if !typed.get() && !f.chose() {
                return true;
            }
            ask_discard(window, cx);
            false
        }
    }
}

/// What a main form's cancel check reads (see [`Changed::ask_form`]).
pub(crate) trait Held {
    /// Its save was kept and the button says so.
    fn holding(&self) -> bool;
    /// Something was chosen in a picker.
    fn chose(&self) -> bool {
        false
    }
}

macro_rules! held_impl {
    ($($t:ty),*) => {$(
        impl Held for $t {
            fn holding(&self) -> bool {
                self.done.is_some()
            }
        }
    )*};
}

held_impl!(ClientForm, CapitalForm, EntryForm, AdjustForm);

impl Held for LoanForm {
    fn holding(&self) -> bool {
        self.done.is_some()
    }
    fn chose(&self) -> bool {
        self.chose
    }
}

impl Held for PaymentForm {
    fn holding(&self) -> bool {
        self.done.is_some()
    }
    fn chose(&self) -> bool {
        self.chose
    }
}

/// A key that edits text: a character, Backspace, Delete, or paste, cut
/// and undo. Moving around (Tab, arrows) and Enter don't count.
fn changes_text(k: &Keystroke) -> bool {
    let m = &k.modifiers;
    if m.control || m.platform || m.alt {
        return matches!(k.key.as_str(), "v" | "x" | "z");
    }
    matches!(k.key.as_str(), "backspace" | "delete")
        || k.key_char.as_ref().is_some_and(|c| !c.is_empty() && !c.chars().any(char::is_control))
}

/// Over a form with typing in it: keep editing, or close both.
fn ask_discard(window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, |dialog, _, cx| {
        let dialog = dialog.entrance(DialogEntrance::FadeSlide);
        let p = crate::ui::theme::palette(cx);
        let size = crate::ui::kit::ButtonSize::Large;
        crate::ui::forms::sheet::frame_open(dialog, t("Discard changes?", "¿Descartar los cambios?"), 440., &p).child(
            v_flex()
                .gap(px(crate::ui::theme::space::L))
                .child(
                    div()
                        .text_color(p.muted)
                        .child(t("What you typed in this form will be lost.", "Lo que escribiste en este formulario se perderá.")),
                )
                .child(
                    h_flex()
                        .justify_end()
                        .gap(px(crate::ui::theme::space::S))
                        .child(
                            crate::ui::kit::Button::new("keep-editing")
                                .size(size)
                                .label(t("Keep editing", "Seguir editando"))
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(crate::ui::kit::Button::new("discard").danger().size(size).label(t("Discard", "Descartar")).on_click(
                            |_, window, cx| {
                                window.close_dialog(cx);
                                window.close_dialog(cx);
                            },
                        )),
                ),
        )
    });
}

/// What a yes or no question does when the person agrees.
pub(crate) type ConfirmAct = Rc<dyn Fn(&mut Window, &mut App)>;

/// A yes or no question in the native redesign: the web's sheet (`Confirm`
/// in kit.tsx) with what it does, Cancel and the action (red when it
/// replaces or removes something). The action runs, then the sheet closes;
/// Enter does the same, as the library's question did.
pub(crate) fn open_confirm(
    window: &mut Window,
    cx: &mut App,
    title: &'static str,
    description: String,
    ok: &'static str,
    danger: bool,
    act: ConfirmAct,
) {
    use crate::ui::forms::sheet;
    use crate::ui::theme::Typeset as _;
    window.open_dialog(cx, move |dialog, _, cx| {
        let p = palette(cx);
        let (act, enter) = (act.clone(), act.clone());
        let go = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            act(window, cx);
            window.close_dialog(cx);
        };
        let footer = if danger { sheet::danger_footer(&p, "confirm-ok", ok, true, go) } else { sheet::footer(&p, ok, true, false, go) };
        sheet::frame(dialog.entrance(DialogEntrance::FadeSlide), title, 480., &p)
            .child(sheet::body(
                v_flex()
                    .gap(px(space::L))
                    .child(div().typeset(crate::ui::theme::text::BODY).text_color(p.muted).child(description.clone()))
                    .child(footer),
                &p,
            ))
            .on_ok(move |_, window, cx| {
                enter(window, cx);
                true
            })
    });
}

/// Routes the dialog's Confirm action (Enter) to the form's submit. Returns
/// false so the dialog stays open; the form closes it after a successful save.
fn confirm<F: Submit + 'static>(form: &Entity<F>) -> impl Fn(&ClickEvent, &mut Window, &mut App) -> bool + 'static {
    let form = form.clone();
    move |_, window, cx| {
        form.update(cx, |f, cx| f.submit(window, cx));
        false
    }
}

pub trait Submit: Sized {
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>);
}

macro_rules! submit_impl {
    ($($t:ty),*) => {$(
        impl Submit for $t {
            fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
                <$t>::submit(self, window, cx)
            }
        }
    )*};
}

submit_impl!(
    ClientForm,
    LoanForm,
    PaymentForm,
    CapitalForm,
    ReasonForm,
    EntryForm,
    AdjustForm,
    crate::ui::forms::reset::ResetForm,
    crate::ui::forms::drive_key::DriveKeyForm,
    crate::ui::forms::backup_key::BackupKeyForm,
    crate::ui::forms::drive_trash::DriveTrashForm,
    crate::ui::forms::receipt_text::ReceiptTextForm,
    crate::ui::forms::business::NewBusinessForm,
    crate::ui::forms::business::BusinessDetailsForm,
    crate::ui::forms::ref_letters::RefLettersForm,
    crate::ui::forms::business::DeleteAccountForm,
    crate::ui::forms::business::DeleteBusinessForm,
    crate::ui::forms::move_books::MoveBooksForm,
    crate::ui::forms::restore::RestoreForm,
    crate::ui::forms::update::UpdateForm,
    crate::ui::forms::wa_text::WaTextForm
);

impl VzApp {
    pub fn open_client_form(&mut self, client_id: Option<i64>, window: &mut Window, cx: &mut Context<Self>) {
        self.client_dialog(client_id, None, window, cx);
    }

    /// A new client added from inside another form (the loan form): the
    /// dialog opens on top of it, `on_created` gets the new client's id and
    /// the app stays where it is.
    pub fn open_new_client_for(&mut self, on_created: OnCreated, window: &mut Window, cx: &mut Context<Self>) -> Entity<ClientForm> {
        self.client_dialog(None, Some(on_created), window, cx)
    }

    fn client_dialog(
        &mut self,
        client_id: Option<i64>,
        on_created: Option<OnCreated>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ClientForm> {
        let existing = client_id.and_then(|id| self.snap.client(id).cloned());
        // The photo is read only for the form that edits it.
        let photo = existing.as_ref().filter(|c| c.has_photo).and_then(|c| match self.store.client_photo(c.id) {
            Ok(p) => p,
            Err(e) => {
                log::warn!("client photo not loaded: {e:#}");
                None
            }
        });
        let app = cx.entity().downgrade();
        let photos = self.can(crate::sync::wire::Need::Clients);
        let form = cx.new(|cx| ClientForm::new(app, existing.clone(), photo, on_created, window, cx).photos(photos));
        let title = if existing.is_some() { t("Edit client", "Editar cliente") } else { t("New client", "Nuevo cliente") };
        let first = Cell::new(true);
        let dialog_form = form.clone();
        let changed = Changed::default();
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = dialog.entrance(DialogEntrance::FadeSlide);
            let handle = dialog_form.read(cx).name.focus_handle(cx);
            focus_once(&first, &handle, window, cx);
            let p = palette(cx);
            crate::ui::forms::sheet::frame(dialog, title, 560., &p)
                .child(crate::ui::forms::sheet::body(changed.watch_held(&dialog_form, cx), &p))
                .on_ok(confirm(&dialog_form))
                .on_cancel(changed.ask_form(&dialog_form))
        });
        form
    }

    pub fn open_loan_form(&mut self, client_id: Option<i64>, window: &mut Window, cx: &mut Context<Self>) {
        self.loan_dialog(client_id, None, window, cx);
    }

    pub fn edit_loan(&mut self, loan_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.loan_dialog(None, Some(loan_id), window, cx);
    }

    /// Opens the loan form and returns it.
    pub(crate) fn loan_dialog(
        &mut self,
        client_id: Option<i64>,
        editing: Option<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<LoanForm> {
        let app = cx.entity().downgrade();
        let snap = self.snap.clone();
        let form = cx.new(|cx| LoanForm::new(app, snap, client_id, editing, window, cx));
        let title = match editing {
            Some(id) => {
                let id = self.snap.loan_label(id);
                tr!("Edit loan {id}", "Editar préstamo {id}")
            }
            None => t("New loan", "Nuevo préstamo").to_string(),
        };
        let first = Cell::new(true);
        let dialog_form = form.clone();
        let changed = Changed::default();
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = dialog.entrance(DialogEntrance::FadeSlide);
            let handle = dialog_form.read(cx).first_focus(cx);
            focus_once(&first, &handle, window, cx);
            let p = palette(cx);
            let chose = dialog_form.clone();
            crate::ui::forms::sheet::frame_wide(dialog, title.clone(), 1120., &p)
                .child(crate::ui::forms::sheet::body(changed.watch_held(&dialog_form, cx), &p))
                .on_ok(confirm(&dialog_form))
                .on_cancel(changed.ask_form(&chose))
        });
        form
    }

    pub fn open_payment_form(&mut self, loan_id: Option<i64>, window: &mut Window, cx: &mut Context<Self>) {
        self.payment_dialog(loan_id, None, window, cx);
    }

    pub fn edit_payment(&mut self, payment_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.payment_dialog(None, Some(payment_id), window, cx);
    }

    pub(crate) fn payment_dialog(
        &mut self,
        loan_id: Option<i64>,
        editing: Option<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<PaymentForm> {
        let app = cx.entity().downgrade();
        let snap = self.snap.clone();
        let last = self.store.pref(crate::ui::forms::payment::LAST_PAID_WITH).ok().flatten();
        let last = last.and_then(|k| crate::database::repositories::payments::PaidWith::from_key(&k));
        let form = cx.new(|cx| PaymentForm::new(app, snap, loan_id, editing, last, window, cx));
        let title = match editing {
            Some(_) => t("Edit payment", "Editar pago"),
            None => t("Record payment", "Registrar pago"),
        };
        let first = Cell::new(true);
        let changed = Changed::default();
        let opened = form.clone();
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = dialog.entrance(DialogEntrance::FadeSlide);
            let handle = form.read(cx).first_focus(cx);
            focus_once(&first, &handle, window, cx);
            // The web's sheet look (F1).
            let p = palette(cx);
            let chose = form.clone();
            crate::ui::forms::sheet::frame(dialog, title, 600., &p)
                .child(crate::ui::forms::sheet::body(changed.watch_held(&form, cx), &p))
                .on_ok(confirm(&form))
                .on_cancel(changed.ask_form(&chose))
        });
        opened
    }

    pub fn open_capital_form(&mut self, kind: CapitalKind, window: &mut Window, cx: &mut Context<Self>) {
        self.capital_dialog(kind, None, window, cx)
    }

    /// The capital form over the loan form, starting with what the loan is
    /// short of on its date (2026-11-10, usability item 3).
    pub fn open_capital_for(
        &mut self,
        amount: crate::domain::money::Cents,
        on: chrono::NaiveDate,
        on_saved: crate::ui::kit::Callback,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app = cx.entity().downgrade();
        let snap = self.snap.clone();
        let form = cx
            .new(|cx| CapitalForm::new(app, snap, CapitalKind::Contribution, None, window, cx).prefilled(amount, on, on_saved, window, cx));
        let first = Cell::new(true);
        let changed = Changed::default();
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = dialog.entrance(DialogEntrance::FadeSlide);
            let handle = form.read(cx).amount.focus_handle(cx);
            focus_once(&first, &handle, window, cx);
            let p = palette(cx);
            crate::ui::forms::sheet::frame(dialog, t("Add capital", "Agregar capital"), 520., &p)
                .child(crate::ui::forms::sheet::body(changed.watch_held(&form, cx), &p))
                .on_ok(confirm(&form))
                .on_cancel(changed.ask_form(&form))
        });
    }

    pub fn edit_capital(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.capital_dialog(CapitalKind::Contribution, Some(id), window, cx)
    }

    fn capital_dialog(&mut self, kind: CapitalKind, editing: Option<i64>, window: &mut Window, cx: &mut Context<Self>) {
        let app = cx.entity().downgrade();
        let snap = self.snap.clone();
        let form = cx.new(|cx| CapitalForm::new(app, snap, kind, editing, window, cx));
        let title = match (editing, kind) {
            (Some(_), _) => t("Edit capital entry", "Editar movimiento de capital"),
            (None, CapitalKind::Contribution) => t("Add capital", "Agregar capital"),
            (None, CapitalKind::Withdrawal) => t("Withdraw capital", "Retirar capital"),
        };
        let first = Cell::new(true);
        let changed = Changed::default();
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = dialog.entrance(DialogEntrance::FadeSlide);
            let handle = form.read(cx).amount.focus_handle(cx);
            focus_once(&first, &handle, window, cx);
            let p = palette(cx);
            crate::ui::forms::sheet::frame(dialog, title, 520., &p)
                .child(crate::ui::forms::sheet::body(changed.watch_held(&form, cx), &p))
                .on_ok(confirm(&form))
                .on_cancel(changed.ask_form(&form))
        });
    }

    /// A new expense or transfer, or (with `editing`) any cash entry.
    pub fn open_entry_form(&mut self, kind: EntryKind, editing: Option<i64>, window: &mut Window, cx: &mut Context<Self>) {
        let kind = editing.and_then(|id| self.snap.entry(id)).map_or(kind, |e| e.kind);
        let app = cx.entity().downgrade();
        let snap = self.snap.clone();
        let form = cx.new(|cx| EntryForm::new(app, snap, kind, editing, window, cx));
        let title = EntryForm::title(kind, editing.is_some());
        let first = Cell::new(true);
        let changed = Changed::default();
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = dialog.entrance(DialogEntrance::FadeSlide);
            let handle = form.read(cx).amount.focus_handle(cx);
            focus_once(&first, &handle, window, cx);
            let p = palette(cx);
            crate::ui::forms::sheet::frame(dialog, title, 560., &p)
                .child(crate::ui::forms::sheet::body(changed.watch_held(&form, cx), &p))
                .on_ok(confirm(&form))
                .on_cancel(changed.ask_form(&form))
        });
    }

    pub fn open_adjust_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = cx.entity().downgrade();
        let snap = self.snap.clone();
        let form = cx.new(|cx| AdjustForm::new(app, snap, window, cx));
        let first = Cell::new(true);
        let changed = Changed::default();
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = dialog.entrance(DialogEntrance::FadeSlide);
            let handle = form.read(cx).capital.focus_handle(cx);
            focus_once(&first, &handle, window, cx);
            let p = palette(cx);
            crate::ui::forms::sheet::frame(dialog, t("Adjust balances", "Ajustar saldos"), 600., &p)
                .child(crate::ui::forms::sheet::body(changed.watch_held(&form, cx), &p))
                .on_ok(confirm(&form))
                .on_cancel(changed.ask_form(&form))
        });
    }

    pub fn open_reason_form(&mut self, kind: ReasonKind, window: &mut Window, cx: &mut Context<Self>) {
        let app = cx.entity().downgrade();
        let form = cx.new(|cx| ReasonForm::new(app, kind, window, cx));
        let title = kind.title();
        let first = Cell::new(true);
        let changed = Changed::default();
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = dialog.entrance(DialogEntrance::FadeSlide);
            let handle = form.read(cx).reason.focus_handle(cx);
            focus_once(&first, &handle, window, cx);
            let p = palette(cx);
            crate::ui::forms::sheet::frame(dialog, title, 480., &p)
                .child(crate::ui::forms::sheet::body(changed.watch(form.clone()), &p))
                .on_ok(confirm(&form))
                .on_cancel(changed.ask())
        });
    }

    pub fn confirm_archive(&mut self, client_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.snap.client(client_id).cloned() else { return };
        let archiving = !client.is_archived();
        let app = cx.entity().downgrade();
        let open_loans =
            self.snap.loans_for_client(client_id).filter(|l| l.status == crate::domain::ledger::ContractStatus::Active).count();
        let name = client.full_name.clone();
        let loans = crate::i18n::count(open_loans, "active loan", "active loans", "préstamo activo", "préstamos activos");
        let description = if archiving {
            if open_loans > 0 {
                tr!(
                    "{name} has {loans}. Archiving hides the client from lists and new loans; their loans and payment history are kept and still count in your portfolio.",
                    "{name} tiene {loans}. Archivar oculta al cliente de las listas y de nuevos préstamos; sus préstamos e historial se conservan y siguen contando en tu cartera."
                )
            } else {
                tr!(
                    "{name} will be hidden from lists and new loans. Their history is kept and can be restored at any time.",
                    "{name} quedará oculto de las listas y de nuevos préstamos. Su historial se conserva y puedes restaurarlo cuando quieras."
                )
            }
        } else {
            tr!(
                "{name} will appear in lists again and can receive new loans.",
                "{name} volverá a aparecer en las listas y podrá recibir préstamos."
            )
        };
        // What Archive or Restore does, for either look of the question.
        let act: ConfirmAct = Rc::new(move |window, cx| {
            let _ = app.update(cx, |app, cx| match app.save(Change::ArchiveClient { id: client_id, archived: archiving }, window, cx) {
                Ok(_) => {
                    app.reload(cx);
                    app.notify_success(
                        if archiving { t("Client archived", "Cliente archivado") } else { t("Client restored", "Cliente restaurado") },
                        window,
                        cx,
                    );
                }
                Err(e) => {
                    let m = app.error_message(&e);
                    app.notify_error(m, window, cx);
                }
            });
        });
        let title = if archiving { t("Archive client?", "¿Archivar cliente?") } else { t("Restore client?", "¿Restaurar cliente?") };
        let ok = if archiving { t("Archive", "Archivar") } else { t("Restore", "Restaurar") };
        open_confirm(window, cx, title, description, ok, false, act);
    }

    pub fn reinstate_loan(&mut self, loan_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        match self.save(Change::Reinstate { id: loan_id }, window, cx) {
            Ok(_) => {
                self.reload(cx);
                self.notify_success(t("Loan reinstated.", "Préstamo reactivado."), window, cx);
            }
            Err(e) => {
                let m = self.error_message(&e);
                self.notify_error(m, window, cx);
            }
        }
    }

    // ----- files ----------------------------------------------------------

    /// Picks a picture to use as the business logo. If the Open window can't
    /// open, says so; a picture can also be dragged onto the logo box.
    pub fn choose_logo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let request = crate::file_picker::Request::picture(t("Choose a logo", "Elige un logo"), t("Use as logo", "Usar como logo"));
        self.pick_path(
            "logo",
            request,
            window,
            cx,
            |app, path, window, cx| app.use_logo_file(&path, window, cx),
            |app, why, window, cx| {
                app.notify_error(
                    tr!(
                        "The Open window couldn't open ({why}). Drag the picture onto the logo box in Settings instead.",
                        "La ventana Abrir no se pudo abrir ({why}). Arrastra la imagen al cuadro del logo en Configuración."
                    ),
                    window,
                    cx,
                )
            },
        );
    }

    /// Reads a picture file and saves it as the logo.
    pub fn use_logo_file(&mut self, path: &std::path::Path, window: &mut Window, cx: &mut Context<Self>) {
        let result = std::fs::read(path)
            .map_err(|e| anyhow::Error::from(e).context(tr!("Could not read the file", "No se pudo leer el archivo")))
            .and_then(|bytes| self.save(Change::Logo(Some(bytes)), window, cx));
        match result {
            Ok(_) => {
                log::info!("logo saved");
                self.reload(cx);
                self.notify_success(
                    t("Logo saved. It now appears in the app and on receipts.", "Logo guardado. Ahora aparece en la app y en los recibos."),
                    window,
                    cx,
                );
            }
            Err(e) => {
                log::warn!("logo not saved: {e:#}");
                let m = match e.downcast_ref::<crate::services::Invalid>() {
                    Some(v) => v.0.clone(),
                    None => format!("{e:#}"),
                };
                self.notify_error(m, window, cx);
            }
        }
    }

    pub fn remove_logo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.save(Change::Logo(None), window, cx) {
            Ok(_) => {
                self.reload(cx);
                self.notify_success(t("Logo removed", "Logo eliminado"), window, cx);
            }
            Err(e) => {
                let m = self.error_message(&e);
                self.notify_error(m, window, cx);
            }
        }
    }

    /// Resetting would wipe books the cloud keeps for everyone: on a cloud
    /// business it is refused. Returns true when refused.
    fn refuse_when_linked(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.is_linked() {
            return false;
        }
        self.notify_error(
            t(
                "This business's books are kept in the cloud for everyone. To start over, delete the business in Settings › Cloud sync and create a new one.",
                "Los registros de este negocio se guardan en la nube para todos. Para empezar de nuevo, elimina el negocio en Configuración › Sincronización y crea uno nuevo.",
            ),
            window,
            cx,
        );
        true
    }

    /// Picks a backup to restore: on a cloud business its books replace the
    /// business's for everyone (admins only), elsewhere the open books.
    pub fn choose_restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.refuse_restore(window, cx) {
            return;
        }
        let request = crate::file_picker::Request {
            title: t("Choose a backup to restore", "Elige una copia para restaurar").into(),
            ok_label: t("Restore", "Restaurar").into(),
            pick: crate::file_picker::Pick::File {
                type_name: t("Backups", "Copias de seguridad").into(),
                patterns: vec!["*.db", "*.acvb"],
            },
            start: vec![self.store.backups_dir()],
        };
        self.pick_path(
            "restore",
            request,
            window,
            cx,
            |app, path, window, cx| app.restore_file(path, window, cx),
            |app, why, window, cx| {
                app.notify_error(
                    tr!(
                        "The Open window couldn't open ({why}). Pick one of the backups listed in Settings → Data instead.",
                        "La ventana Abrir no se pudo abrir ({why}). Elige una de las copias listadas en Configuración → Datos."
                    ),
                    window,
                    cx,
                )
            },
        );
    }

    pub(crate) fn confirm_restore(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let info = match Store::inspect_backup(&path) {
            Ok(i) => i,
            Err(e) => {
                self.notify_error(crate::sync::refusal::unreadable_backup(&e), window, cx);
                return;
            }
        };
        // Q17: a cloud business's backup never replaces the PC's own books
        // (the store refuses it again on Restore).
        match crate::sync::replica::file_link(&path) {
            Ok(None) => {}
            Ok(Some(_)) => return self.notify_error(crate::sync::refusal::cloud_backup_here(), window, cx),
            Err(e) => {
                return self.notify_error(crate::sync::refusal::unreadable_backup(&e), window, cx);
            }
        }
        let app = cx.entity().downgrade();
        let (clients, loans, payments) = (info.clients, info.loans, info.payments);
        let dir = self.store.backups_dir().display().to_string();
        let description = tr!(
            "This backup contains {clients} clients, {loans} loans and {payments} payments. Your current data will be replaced; a safety copy is saved first in {dir}.",
            "Esta copia tiene {clients} clientes, {loans} préstamos y {payments} pagos. Tus datos actuales se reemplazarán; antes se guarda una copia de seguridad en {dir}."
        );
        // What Restore does, for either look of the question.
        let act: ConfirmAct = Rc::new(move |window, cx| {
            let _ = app.update(cx, |app, cx| match app.store.restore_from(&path) {
                Ok(safety) => {
                    app.reload(cx);
                    app.apply_theme(cx);
                    let saved = safety.display().to_string();
                    app.notify_success(
                        tr!(
                            "Backup restored. Previous data saved to {saved}",
                            "Copia restaurada. Los datos anteriores se guardaron en {saved}"
                        ),
                        window,
                        cx,
                    );
                }
                Err(e) => app.notify_error(
                    tr!("Restore failed; your data was not changed. {e:#}", "La restauración falló; tus datos no cambiaron. {e:#}"),
                    window,
                    cx,
                ),
            });
        });
        let title = t("Restore this backup?", "¿Restaurar esta copia?");
        open_confirm(window, cx, title, description, t("Restore", "Restaurar"), true, act);
    }

    pub fn choose_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let exports = self.store.exports_dir();
        let request = crate::file_picker::Request {
            title: t("Choose a folder for the CSV files", "Elige una carpeta para los archivos CSV").into(),
            ok_label: t("Export here", "Exportar aquí").into(),
            pick: crate::file_picker::Pick::Folder,
            start: [dirs::document_dir(), dirs::home_dir()].into_iter().flatten().collect(),
        };
        self.pick_path(
            "export",
            request,
            window,
            cx,
            |app, dir, window, cx| app.export_to(dir, window, cx),
            move |app, why, window, cx| {
                let shown = exports.display().to_string();
                app.notify_error(
                    tr!(
                        "The folder window couldn't open ({why}). Exporting to {shown} instead.",
                        "La ventana de carpetas no se pudo abrir ({why}). Se exporta a {shown}."
                    ),
                    window,
                    cx,
                );
                app.export_to(exports, window, cx);
            },
        );
    }

    fn export_to(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        match self.store.export_csv(&dir) {
            Ok(files) => {
                let (n, shown) = (files.len(), dir.display().to_string());
                self.notify_success(tr!("Exported {n} CSV files to {shown}", "Se exportaron {n} archivos CSV a {shown}"), window, cx);
                self.open_path(dir, false, window, cx);
            }
            Err(e) => {
                log::error!("export failed: {e:#}");
                self.notify_error(tr!("Export failed: {e:#}", "La exportación falló: {e:#}"), window, cx)
            }
        }
    }

    /// Settings › WhatsApp messages: the business's own wording.
    pub fn open_wa_text_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = cx.entity().downgrade();
        let settings = self.settings().clone();
        let (business, today) = (self.business_name(), self.today);
        let form = cx.new(|cx| crate::ui::forms::wa_text::WaTextForm::new(app, &settings, &business, today, window, cx));
        let first = Cell::new(true);
        let changed = Changed::default();
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = dialog.entrance(DialogEntrance::FadeSlide);
            let handle = form.read(cx).first().focus_handle(cx);
            focus_once(&first, &handle, window, cx);
            let p = palette(cx);
            crate::ui::forms::sheet::frame(dialog, t("WhatsApp messages", "Mensajes de WhatsApp"), 720., &p)
                .child(crate::ui::forms::sheet::body(changed.watch(form.clone()), &p))
                .on_ok(confirm(&form))
                .on_cancel(changed.ask())
        });
    }

    /// Edits the wording printed on receipts.
    pub fn open_receipt_text_form(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<crate::ui::forms::receipt_text::ReceiptTextForm> {
        let app = cx.entity().downgrade();
        let settings = self.settings().clone();
        let form = cx.new(|cx| crate::ui::forms::receipt_text::ReceiptTextForm::new(app, &settings, window, cx));
        let first = Cell::new(true);
        let changed = Changed::default();
        let opened = form.clone();
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = dialog.entrance(DialogEntrance::FadeSlide);
            let handle = form.read(cx).heading.focus_handle(cx);
            focus_once(&first, &handle, window, cx);
            let p = palette(cx);
            crate::ui::forms::sheet::frame(dialog, t("Receipt wording", "Texto de los recibos"), 720., &p)
                .child(crate::ui::forms::sheet::body(changed.watch(form.clone()), &p))
                .on_ok(confirm(&form))
                .on_cancel(changed.ask())
        });
        opened
    }

    /// Asks for a typed confirmation, saves a copy and deletes every client,
    /// loan, payment and money movement.
    pub fn open_reset_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.refuse_when_linked(window, cx) {
            return;
        }
        let app = cx.entity().downgrade();
        let form = cx.new(|cx| crate::ui::forms::reset::ResetForm::new(app, window, cx));
        let first = Cell::new(true);
        let changed = Changed::default();
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = dialog.entrance(DialogEntrance::FadeSlide);
            let handle = form.read(cx).confirm.focus_handle(cx);
            focus_once(&first, &handle, window, cx);
            let p = palette(cx);
            crate::ui::forms::sheet::frame(dialog, t("Reset all data", "Borrar todos los datos"), 520., &p)
                .child(crate::ui::forms::sheet::body(changed.watch(form.clone()), &p))
                .on_ok(confirm(&form))
                .on_cancel(changed.ask())
        });
    }

    /// The recovery key of a business's Google Drive backups (B3 Q9).
    pub(crate) fn open_drive_key(
        &mut self,
        business: String,
        name: String,
        start: crate::ui::forms::drive_key::Start,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app = cx.entity().downgrade();
        let form = cx.new(|cx| crate::ui::forms::drive_key::DriveKeyForm::new(app, business, name, start, window, cx));
        let first = Cell::new(true);
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = dialog.entrance(DialogEntrance::FadeSlide);
            if let Some(handle) = form.read(cx).first_input().map(|i| i.focus_handle(cx)) {
                focus_once(&first, &handle, window, cx);
            }
            // The sheet look, like every other form (P1-7b, pick 5A).
            let p = palette(cx);
            crate::ui::forms::sheet::frame(dialog, form.read(cx).title(), 520., &p)
                .child(crate::ui::forms::sheet::body(form.clone(), &p))
                .on_ok(confirm(&form))
        });
    }

    /// Asks the Owner before old copies go to Drive's trash: plain ones, or
    /// ones made with an old recovery key.
    pub(crate) fn open_drive_trash(
        &mut self,
        ids: Vec<String>,
        checked: String,
        kind: crate::ui::forms::drive_trash::Kind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::ui::forms::drive_trash::{DriveTrashForm, Kind};
        let title = match kind {
            Kind::Plain => t("Move old copies to Drive's trash?", "¿Mover las copias viejas a la papelera de Drive?"),
            Kind::OldKey { .. } => t(
                "Move copies made with an old key to Drive's trash?",
                "¿Mover a la papelera de Drive las copias hechas con una clave vieja?",
            ),
        };
        let app = cx.entity().downgrade();
        let form = cx.new(|_| DriveTrashForm::new(app, ids, checked, kind));
        window.open_dialog(cx, move |dialog, _, cx| {
            let p = palette(cx);
            crate::ui::forms::sheet::frame(dialog.entrance(DialogEntrance::FadeSlide), title, 520., &p)
                .child(crate::ui::forms::sheet::body(form.clone(), &p))
                .on_ok(confirm(&form))
        });
    }

    /// Asks for the recovery key an encrypted Drive copy was made with.
    pub(crate) fn open_backup_key(&mut self, path: PathBuf, business: String, key_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let app = cx.entity().downgrade();
        let form = cx.new(|cx| crate::ui::forms::backup_key::BackupKeyForm::new(app, path, business, key_id, window, cx));
        let first = Cell::new(true);
        window.open_dialog(cx, move |dialog, window, cx| {
            let handle = form.read(cx).typed.focus_handle(cx);
            focus_once(&first, &handle, window, cx);
            let p = palette(cx);
            let title = t("Enter the recovery key for this backup", "Escribe la clave de recuperación de esta copia");
            crate::ui::forms::sheet::frame(dialog.entrance(DialogEntrance::FadeSlide), title, 520., &p)
                .child(crate::ui::forms::sheet::body(form.clone(), &p))
                .on_ok(confirm(&form))
        });
    }

    /// Changes the name and time zone of the business this PC follows.
    pub fn open_business_details(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, name, zone)) =
            self.cloud_copy().map(|s| (s.business.id.clone(), s.business.name.clone(), s.business.timezone.clone()))
        else {
            return;
        };
        let app = cx.entity().downgrade();
        let form = cx.new(|cx| crate::ui::forms::business::BusinessDetailsForm::new(app, id, name, zone, window, cx));
        let first = Cell::new(true);
        let changed = Changed::default();
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = dialog.entrance(DialogEntrance::FadeSlide);
            let handle = form.read(cx).name.focus_handle(cx);
            focus_once(&first, &handle, window, cx);
            let p = palette(cx);
            crate::ui::forms::sheet::frame(dialog, t("Business name and time zone", "Nombre del negocio y zona horaria"), 520., &p)
                .child(crate::ui::forms::sheet::body(changed.watch(form.clone()), &p))
                .on_ok(confirm(&form))
                .on_cancel(changed.ask())
        });
    }

    /// The letters new loan references start with (Settings › Business): in
    /// the cloud for a synced business, on this PC for a book kept here.
    pub fn open_ref_letters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let business = self.cloud_copy().map(|s| s.business.id.clone());
        if business.is_none() && self.is_linked() {
            return;
        }
        let saved = self.snap.ref_letters.clone();
        let app = cx.entity().downgrade();
        let form = cx.new(|cx| crate::ui::forms::ref_letters::RefLettersForm::new(app, business, saved, window, cx));
        let first = Cell::new(true);
        let changed = Changed::default();
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = dialog.entrance(DialogEntrance::FadeSlide);
            let handle = form.read(cx).letters.focus_handle(cx);
            focus_once(&first, &handle, window, cx);
            let p = palette(cx);
            crate::ui::forms::sheet::frame(dialog, t("Loan references", "Referencias de préstamos"), 520., &p)
                .child(crate::ui::forms::sheet::body(changed.watch(form.clone()), &p))
                .on_ok(confirm(&form))
                .on_cancel(changed.ask())
        });
    }

    /// Saves the letters of a book kept on this PC; the message when refused.
    pub(crate) fn save_ref_letters(&mut self, typed: &str, cx: &mut Context<Self>) -> Result<String, String> {
        let saved = self.store.set_ref_letters(typed).map_err(|e| self.error_message(&e))?;
        self.reload(cx);
        Ok(saved)
    }

    /// Deleting your own account, or cancelling that.
    pub fn open_delete_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = cx.entity().downgrade();
        let form = cx.new(|cx| crate::ui::forms::business::DeleteAccountForm::new(app, window, cx));
        let changed = Changed::default();
        window.open_dialog(cx, move |dialog, _, cx| {
            let dialog = dialog.entrance(DialogEntrance::FadeSlide);
            let p = palette(cx);
            crate::ui::forms::sheet::frame(dialog, t("Delete my account", "Borrar mi cuenta"), 520., &p)
                .child(crate::ui::forms::sheet::body(changed.watch(form.clone()), &p))
                .on_ok(confirm(&form))
                .on_cancel(changed.ask())
        });
    }

    /// Starts a new business in the cloud and shows it on this PC.
    pub fn open_new_business(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = cx.entity().downgrade();
        let form = cx.new(|cx| crate::ui::forms::business::NewBusinessForm::new(app, window, cx));
        let first = Cell::new(true);
        let changed = Changed::default();
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = dialog.entrance(DialogEntrance::FadeSlide);
            let handle = form.read(cx).name.focus_handle(cx);
            focus_once(&first, &handle, window, cx);
            let p = palette(cx);
            crate::ui::forms::sheet::frame(dialog, t("New business", "Nuevo negocio"), 520., &p)
                .child(crate::ui::forms::sheet::body(changed.watch(form.clone()), &p))
                .on_ok(confirm(&form))
                .on_cancel(changed.ask())
        });
    }

    /// Only the Owner restores a cloud business. Returns true when refused.
    fn refuse_restore(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let refused = self.is_linked() && !self.can(crate::sync::wire::Need::Restore);
        if refused {
            self.notify_error(t("Only the Owner can restore a backup.", "Solo el dueño puede restaurar una copia."), window, cx);
        }
        refused
    }

    /// Restores the backup at `path`: on a cloud business for everyone,
    /// elsewhere over the open books. An encrypted Drive copy is opened
    /// first (B3 Q9).
    pub(crate) fn restore_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.refuse_restore(window, cx) {
            return;
        }
        if super::drive_restore::is_encrypted_copy(&path) {
            self.restore_encrypted(path, window, cx)
        } else if self.is_linked() {
            self.open_cloud_restore(path, None, window, cx)
        } else {
            self.confirm_restore(path, window, cx)
        }
    }

    /// Reports: admins and viewers (collectors have none).
    pub(crate) fn can_report(&self) -> bool {
        self.role().is_none_or(|r| r != crate::sync::wire::Role::Collector)
    }

    /// The Reports window (the nav's Reports).
    pub(crate) fn open_reports(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_report() {
            return;
        }
        // Who brought each payment in, by payment number: the collector of a
        // confirmed collector payment, else who recorded it.
        let mut collectors = std::collections::HashMap::new();
        if let Some(snap) = self.cloud_copy() {
            for p in &snap.payments {
                let confirmed = snap.pending.iter().find(|x| x.status == "confirmed" && x.record_no == p.record_no);
                let name = match confirmed {
                    Some(x) if !x.collector_name.is_empty() => x.collector_name.clone(),
                    Some(x) => snap.name_of(&x.collected_by).to_string(),
                    None => snap.name_of(&p.created_by).to_string(),
                };
                collectors.insert(p.record_no, name);
            }
        }
        let app = cx.entity().downgrade();
        let (snap, today) = (self.snap.clone(), self.today);
        let form = cx.new(|cx| crate::ui::forms::reports::ReportsForm::new(app, snap, today, collectors, window, cx));
        window.open_dialog(cx, move |dialog, _, cx| {
            let p = palette(cx);
            crate::ui::forms::sheet::frame_open(dialog.entrance(DialogEntrance::FadeSlide), t("Reports", "Reportes"), 640., &p)
                .child(crate::ui::forms::sheet::body(form.clone(), &p))
        });
    }

    /// Saves a report in the reports folder and opens it: the Letter page
    /// in the browser (its print window makes the PDF) or the workbook.
    pub(crate) fn save_report(
        &mut self,
        report: &crate::services::reports::Report,
        out: crate::ui::forms::reports::Output,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::services::reports;
        use crate::ui::forms::reports::Output;
        let business = self.business_name();
        let ctx = reports::Ctx { snap: &self.snap, today: self.today, collectors: Default::default() };
        let (ext, bytes) = match out {
            Output::Pdf => ("html", reports::html(&ctx, report, &business).into_bytes()),
            Output::Excel => ("xlsx", reports::workbook(report, &business)),
        };
        let dir = self.store.reports_dir();
        let path = dir.join(format!("{}-{}.{ext}", reports::file_safe(&business), report.file));
        match std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, bytes)) {
            Ok(()) => self.open_path(path, false, window, cx),
            Err(e) => {
                let shown = path.display().to_string();
                self.notify_error(tr!("Could not save {shown}: {e}", "No se pudo guardar {shown}: {e}"), window, cx);
            }
        }
    }

    /// The "Update available" window.
    pub(crate) fn open_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(release) = self.updates.available.clone() else { return };
        // A new try starts clean; a download under way keeps its bar.
        if self.updates.download.is_none() {
            self.updates.download_error = None;
        }
        let endpoints = self.cloud.as_ref().map_or_else(crate::sync::auth::Endpoints::production, |c| c.endpoints.clone());
        let app = cx.entity().downgrade();
        let form = cx.new(|cx| crate::ui::forms::update::UpdateForm::new(app, release, endpoints, cx));
        window.open_dialog(cx, move |dialog, _, cx| {
            let p = palette(cx);
            crate::ui::forms::sheet::frame(
                dialog.entrance(DialogEntrance::FadeSlide),
                t("Update available", "Actualización disponible"),
                560.,
                &p,
            )
            .child(crate::ui::forms::sheet::body(form.clone(), &p))
            .on_ok(confirm(&form))
        });
    }

    /// "See the latest release notes": what's new in this version, from the
    /// notes built into the app (`whats-new.json`).
    pub(crate) fn open_release_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (en, es) = crate::sync::update::this_version_notes();
        let notes = crate::sync::update::notes_in_language(&en, &es).to_vec();
        let version = env!("CARGO_PKG_VERSION");
        window.open_dialog(cx, move |dialog, _, cx| {
            let p = palette(cx);
            crate::ui::forms::sheet::frame_open(
                dialog.entrance(DialogEntrance::FadeSlide),
                tr!("What's new in version {version}", "Novedades de la versión {version}"),
                560.,
                &p,
            )
            .child(
                v_flex()
                    .id("release-notes")
                    .max_h(px(520.))
                    .overflow_y_scroll()
                    .gap(px(space::S))
                    .children(crate::ui::forms::update::notes_list(&p, notes.clone())),
            )
        });
    }

    /// Restoring a backup over the cloud business open on this PC; `copy`
    /// when it is an encrypted Drive copy's books, deleted with the window.
    pub(crate) fn open_cloud_restore(
        &mut self,
        path: PathBuf,
        copy: Option<super::drive_restore::DecryptedCopy>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(link) = self.store.cloud_link().ok().flatten() else { return };
        let app = cx.entity().downgrade();
        let now = crate::sync::import::Counts {
            clients: self.snap.clients.len(),
            loans: self.snap.loans.len(),
            payments: self.snap.payments.len(),
        };
        let form = cx.new(|cx| {
            let form = crate::ui::forms::restore::RestoreForm::new(app, path, link.business_id, link.business_name, now, window, cx);
            match copy {
                Some(copy) => form.decrypted(copy),
                None => form,
            }
        });
        let first = Cell::new(true);
        window.open_dialog(cx, move |dialog, window, cx| {
            let handle = form.read(cx).confirm.focus_handle(cx);
            focus_once(&first, &handle, window, cx);
            let p = palette(cx);
            crate::ui::forms::sheet::frame(
                dialog.entrance(DialogEntrance::FadeSlide),
                t("Restore this backup for everyone?", "¿Restaurar esta copia para todos?"),
                580.,
                &p,
            )
            .child(crate::ui::forms::sheet::body(form.clone(), &p))
            .on_ok(confirm(&form))
        });
    }

    /// Offers to move the books kept on this PC into a new cloud business.
    pub fn open_move_books(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = cx.entity().downgrade();
        let source = self.local_path.clone();
        let form = cx.new(|_| crate::ui::forms::move_books::MoveBooksForm::new(app, source));
        window.open_dialog(cx, move |dialog, _, cx| {
            let p = palette(cx);
            crate::ui::forms::sheet::frame(
                dialog.entrance(DialogEntrance::FadeSlide),
                t("Move this PC's books to the cloud?", "¿Mover a la nube los registros de esta PC?"),
                560.,
                &p,
            )
            .child(crate::ui::forms::sheet::body(form.clone(), &p))
            .on_ok(confirm(&form))
        });
    }

    /// Deletes a business for everyone, once its name is typed.
    pub fn open_delete_business(&mut self, business_id: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let app = cx.entity().downgrade();
        let form = cx.new(|cx| crate::ui::forms::business::DeleteBusinessForm::new(app, business_id, name, window, cx));
        let first = Cell::new(true);
        let changed = Changed::default();
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = dialog.entrance(DialogEntrance::FadeSlide);
            let handle = form.read(cx).confirm.focus_handle(cx);
            focus_once(&first, &handle, window, cx);
            let p = palette(cx);
            crate::ui::forms::sheet::frame(dialog, t("Delete this business?", "¿Eliminar este negocio?"), 520., &p)
                .child(crate::ui::forms::sheet::body(changed.watch(form.clone()), &p))
                .on_ok(confirm(&form))
                .on_cancel(changed.ask())
        });
    }
}

#[cfg(test)]
mod tests {
    // The kit's glob import also brings GPUI's `test` macro; keep the
    // built-in one for what `#[gpui::test]` expands to.
    use ::gpui;
    use core::prelude::v1::test;

    use super::*;
    use crate::ui::forms::test_app;

    fn key(s: &str) -> Keystroke {
        Keystroke::parse(s).unwrap()
    }

    #[test]
    fn only_editing_keys_count_as_typing() {
        let mut a = key("a");
        a.key_char = Some("a".into());
        assert!(changes_text(&a));
        assert!(changes_text(&key("backspace")));
        assert!(changes_text(&key("ctrl-v")));
        for k in ["tab", "shift-tab", "enter", "escape", "down", "ctrl-a"] {
            assert!(!changes_text(&key(k)), "{k}");
        }
    }

    /// A form nobody typed in closes on Escape (as on a click outside); one
    /// with typing stays and asks first.
    #[gpui::test]
    fn typing_keeps_a_form_open_until_discarded(cx: &mut TestAppContext) {
        let (app, cx) = test_app(cx, Store::in_memory());
        cx.update(|window, cx| app.update(cx, |a, cx| a.open_entry_form(EntryKind::Expense, None, window, cx)));
        cx.run_until_parked();
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)), "an untouched form just closes");

        cx.update(|window, cx| app.update(cx, |a, cx| a.open_entry_form(EntryKind::Expense, None, window, cx)));
        cx.run_until_parked();
        cx.simulate_keystrokes("1 2");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.update(|window, cx| window.has_active_dialog(cx)), "typing is not thrown away");
        // Discard closes the question and the form.
        cx.update(|window, cx| {
            window.close_dialog(cx);
            window.close_dialog(cx);
        });
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
    }

    /// P1-12a: on short windows (the minimum and 1280 × 800 at 125%), a
    /// sheet's footer stays inside the sheet, for a sheet over another too.
    #[gpui::test]
    fn a_sheet_footer_stays_in_view_on_short_windows(cx: &mut TestAppContext) {
        for h in [560., 608.] {
            let (app, cx) = test_app(cx, Store::in_memory());
            cx.simulate_resize(gpui::size(px(720.), px(h)));
            cx.run_until_parked();
            cx.update(|window, cx| app.update(cx, |a, cx| a.payment_dialog(None, None, window, cx)));
            cx.run_until_parked();
            cx.update(|window, cx| app.update(cx, |a, cx| a.open_entry_form(EntryKind::Expense, None, window, cx)));
            cx.run_until_parked();
            // The newest footer and its sheet (a debug selector keeps the
            // last drawn).
            let foot = cx.debug_bounds("sheet-footer").expect("the footer is drawn");
            let sheet = cx.debug_bounds("dialog-1").expect("the second sheet is drawn");
            assert!(foot.bottom() <= sheet.bottom() + px(0.5), "{h}: footer {foot:?} in sheet {sheet:?}");
            assert!(sheet.bottom() <= px(h), "{h}: {sheet:?}");
            cx.update(|window, cx| window.close_dialog(cx));
            cx.run_until_parked();
            let foot = cx.debug_bounds("sheet-footer").expect("the footer is drawn");
            let sheet = cx.debug_bounds("dialog-0").expect("the sheet is drawn");
            assert!(foot.bottom() <= sheet.bottom() + px(0.5), "{h}: footer {foot:?} in sheet {sheet:?}");
            cx.update(|window, cx| window.close_dialog(cx));
        }
    }

    /// P1-7a: a choice in Record payment's pickers counts as typing, so
    /// Escape then asks before throwing it away (`ask_form`).
    #[gpui::test]
    fn a_payment_choice_keeps_the_form_open_until_discarded(cx: &mut TestAppContext) {
        let (app, cx) = test_app(cx, Store::in_memory());
        let form = cx.update(|window, cx| app.update(cx, |a, cx| a.payment_dialog(None, None, window, cx)));
        cx.run_until_parked();
        let field = cx.debug_bounds("pay-with").expect("the Paid with field is drawn");
        cx.simulate_click(field.center(), Modifiers::default());
        cx.run_until_parked();
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        assert!(cx.update(|_, cx| form.read(cx).chose), "a way to pay was chosen");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.update(|window, cx| window.has_active_dialog(cx)), "the choice is not thrown away");
        cx.update(|window, cx| {
            window.close_dialog(cx);
            window.close_dialog(cx);
        });
    }

    /// P1-7b (U2): a kept save shows on its button for a moment while the
    /// form stays open; Escape waits (no question), then the form closes by
    /// itself and the message follows.
    #[gpui::test]
    fn a_saved_form_holds_then_closes_by_itself(cx: &mut TestAppContext) {
        let (app, cx) = test_app(cx, Store::in_memory());
        cx.update(|window, cx| app.update(cx, |a, cx| a.open_capital_form(CapitalKind::Contribution, window, cx)));
        cx.run_until_parked();
        cx.simulate_keystrokes("5 0 0 enter");
        cx.run_until_parked();
        assert!(cx.update(|window, cx| window.has_active_dialog(cx)), "the button shows Saved first");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        let said = |cx: &mut VisualTestContext| app.read_with(cx, |a, _| a.toasts.borrow().shown.len());
        assert_eq!(said(cx), 0, "the message waits for the form to close");
        cx.executor().advance_clock(crate::ui::kit::Saved::pause(false) + std::time::Duration::from_millis(50));
        cx.run_until_parked();
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)), "closed by itself, with no question left open");
        assert_eq!(said(cx), 1);
    }

    /// Q17: with no cloud business open, a cloud-linked backup is refused
    /// before the restore question; a standalone one gets the question.
    #[gpui::test]
    fn the_pcs_own_books_refuse_a_cloud_backup_before_asking(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let source = Store::open(dir.path().join("source.db")).unwrap();
        let (standalone, linked) = (dir.path().join("standalone.db"), dir.path().join("linked.db"));
        source.backup_to(&standalone).unwrap();
        source.backup_to(&linked).unwrap();
        rusqlite::Connection::open(&linked)
            .unwrap()
            .execute(
                "INSERT INTO sync_state (id, business_id, business_name, timezone, user_id, role, today, applied_at) VALUES (1, 'b1', 'Cobros del Este', 'America/Santo_Domingo', 'u1', 'owner', '2026-11-04', '2026-11-04T12:00:00Z')",
                [],
            )
            .unwrap();
        let (app, cx) = test_app(cx, Store::in_memory());
        cx.update(|window, cx| app.update(cx, |a, cx| a.restore_file(linked.clone(), window, cx)));
        cx.run_until_parked();
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)), "no restore question");
        let said = app.read_with(cx, |a, _| a.toasts.borrow().shown.iter().map(|t| (t.1.to_string(), t.2)).collect::<Vec<_>>());
        assert!(said.iter().any(|(text, error)| *error && text.contains("comes from a cloud business")), "{said:?}");

        cx.update(|window, cx| app.update(cx, |a, cx| a.restore_file(standalone.clone(), window, cx)));
        cx.run_until_parked();
        assert!(cx.update(|window, cx| window.has_active_dialog(cx)), "a standalone backup is asked about");
    }

    /// Escape climbs one level inside a settings popup, then closes it.
    #[gpui::test]
    fn escape_goes_back_then_closes_settings(cx: &mut TestAppContext) {
        use crate::ui::screens::settings::{SettingsPage, SettingsPanel};
        let (app, cx) = test_app(cx, Store::in_memory());
        cx.update(|_, cx| {
            app.update(cx, |a, cx| {
                a.settings_panel = Some(SettingsPanel::Receipts);
                a.settings_page = Some(SettingsPage::ReceiptLook);
                cx.notify();
            })
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("escape");
        let state = |cx: &mut VisualTestContext| cx.update(|_, cx| (app.read(cx).settings_panel, app.read(cx).settings_page));
        assert_eq!(state(cx), (Some(SettingsPanel::Receipts), None), "back to Receipts");
        cx.simulate_keystrokes("escape");
        assert_eq!(state(cx), (None, None), "then closed");
    }
}
