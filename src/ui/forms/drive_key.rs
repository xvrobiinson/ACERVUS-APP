//! The recovery key of a business's Google Drive backups (B3 Q9): a new
//! key shown, then two of its groups typed back before backups turn on; the
//! key of copies already in Drive typed in; or, after Windows Hello, the
//! key shown again. The key itself is kept by `VzApp::drive_key_kept`.
//!
//! The key to enter (B3 Q9 5b) is the one the cloud names for the business,
//! and only that one is taken; with none named yet, the one the copies in
//! Drive name, taken only once it opens one of them (`VzApp::check_drive_key`).
//!
//! A new key (5b-4): after Windows Hello, or the current key typed where
//! Hello isn't set up, the new key is shown and two groups typed back like
//! any new key; then `VzApp::rotate_drive_key` sets it with the cloud. A PC
//! whose key the cloud no longer names enters the new one (`Source::Replace`).

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{WindowExt as _, h_flex, v_flex};
use gpui_kit::*;

use super::sheet::{self, field, footer, footer_with};
use super::{field_row, grow_field, panel};
use crate::app::VzApp;
use crate::i18n::t;
use crate::sync::encrypted::{CodeError, RecoveryCode};
use crate::tr;
use crate::ui::kit::Button;
use crate::ui::theme::{Typeset as _, palette, space, tabular, text};

/// What the dialog opens on.
pub enum Start {
    /// A new key, for a business with no copies in Drive yet.
    New(RecoveryCode),
    /// The key of this id is to be entered: the one the cloud names, or the
    /// one the copies already in Drive name.
    Enter { key_id: String, from: Source },
    /// Copies are in Drive, but none could be read: the key they need isn't
    /// known. Straight to the warning before a new key.
    Unreadable,
    /// The key kept on this PC, after Windows Hello.
    Reveal(RecoveryCode),
    /// A new key to replace the business's, after Windows Hello.
    Rotate(RecoveryCode),
    /// A new key to replace the business's, where Windows Hello isn't set
    /// up: the current key is typed first.
    Current,
}

/// Who named the key to enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The cloud: the business's key now. Only it is taken; no new key is
    /// made here (that would replace the business's key).
    Cloud,
    /// The newest copies in Drive, with none named by the cloud yet: taken
    /// only once it opens one of them.
    Drive,
    /// The cloud, naming a new key made on another PC: this PC's key is
    /// replaced (and kept to open older copies).
    Replace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Show,
    Confirm,
    Enter,
    Warn,
    Reveal,
    /// The current key, typed in before a new one is made.
    Current,
}

pub struct DriveKeyForm {
    app: WeakEntity<VzApp>,
    business: String,
    name: String,
    code: Option<RecoveryCode>,
    /// The key id to enter, and who named it.
    key_id: Option<String>,
    from: Option<Source>,
    /// Checking the key entered: with the cloud, or by opening a copy; or
    /// setting a new key with the cloud.
    pub checking: bool,
    /// Making a new key to replace the business's.
    rotating: bool,
    /// The two groups to type back.
    asks: (usize, usize),
    pub step: Step,
    pub first: Entity<InputState>,
    pub second: Entity<InputState>,
    pub typed: Entity<InputState>,
    pub error: Option<String>,
    _subs: Vec<Subscription>,
}

/// Two different groups of the six, from two random bytes, in order.
fn groups_to_ask(random: [u8; 2]) -> (usize, usize) {
    let a = usize::from(random[0]) % 6 + 1;
    let b = (a + usize::from(random[1]) % 5) % 6 + 1;
    (a.min(b), a.max(b))
}

/// Whether `typed` is group `n` of `code`, read like a typed code: any
/// case, spaces and dashes aside, O as 0, I and L as 1.
fn same_group(code: &RecoveryCode, n: usize, typed: &str) -> bool {
    let typed: String = typed
        .chars()
        .filter(|&c| c != '-' && !c.is_whitespace())
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        })
        .collect();
    typed == code.group(n)
}

/// The typed key, if it is one: any case, spaces and dashes aside.
pub(crate) fn typed_code(typed: &str) -> Result<RecoveryCode, &'static str> {
    RecoveryCode::parse(typed).map_err(|e| match e {
        CodeError::Length => t("A recovery key has 30 letters and numbers.", "Una clave de recuperación tiene 30 letras y números."),
        CodeError::Character => {
            t("That has a character a recovery key never has.", "Eso tiene un carácter que una clave de recuperación nunca tiene.")
        }
        CodeError::Check => {
            t("A character is wrong. Check the key and try again.", "Hay un carácter equivocado. Revisa la clave y vuelve a intentarlo.")
        }
    })
}

/// The typed key, if it is one and opens `business`'s copies made with
/// the key `key_id`; else what to tell the Owner.
fn entered_key(typed: &str, business: &str, key_id: &str) -> Result<RecoveryCode, &'static str> {
    let code = typed_code(typed)?;
    if code.key(business).id() != key_id {
        return Err(t("This key doesn't open this business's backups.", "Esta clave no abre las copias de este negocio."));
    }
    Ok(code)
}

/// The file "Save as a file…" offers: named for the business, never for
/// its id.
fn key_file_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).collect();
    let name = name.trim();
    if name.is_empty() { "Acervus recovery key.txt".to_string() } else { format!("Acervus recovery key - {name}.txt") }
}

/// What that file says.
fn key_file_text(name: &str, code: &RecoveryCode, today: chrono::NaiveDate) -> String {
    let date = today.format("%Y-%m-%d").to_string();
    [
        t("Acervus: the recovery key for Google Drive backups", "Acervus: la clave de recuperación de las copias en Google Drive").to_string(),
        tr!("Business: {name}", "Negocio: {name}"),
        tr!("Saved: {date}", "Guardada: {date}"),
        String::new(),
        code.shown(),
        String::new(),
        t(
            "Keep this file away from the PC that runs Acervus. Without this key, a backup in Google Drive can't be opened on another PC. Acervus can't recover it for you.",
            "Guarda este archivo lejos de la PC que usa Acervus. Sin esta clave, una copia en Google Drive no se puede abrir en otra PC. Acervus no puede recuperarla por ti.",
        )
        .to_string(),
    ]
    .join("\r\n")
}

impl DriveKeyForm {
    pub fn new(app: WeakEntity<VzApp>, business: String, name: String, start: Start, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = |placeholder: &str, window: &mut Window, cx: &mut Context<Self>| {
            let placeholder = placeholder.to_string();
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let first = input("XXXXX", window, cx);
        let second = input("XXXXX", window, cx);
        let typed = input("XXXXX-XXXXX-XXXXX-XXXXX-XXXXX-XXXXX", window, cx);
        let subs = [&first, &second, &typed]
            .into_iter()
            .map(|state| {
                cx.subscribe_in(state, window, |this: &mut Self, _, ev: &InputEvent, _, cx| {
                    if let InputEvent::Change = ev {
                        this.error = None;
                        cx.notify()
                    }
                })
            })
            .collect();
        let rotating = matches!(start, Start::Rotate(_) | Start::Current);
        let (step, code, key_id, from) = match start {
            Start::New(code) | Start::Rotate(code) => (Step::Show, Some(code), None, None),
            Start::Enter { key_id, from } => (Step::Enter, None, Some(key_id), Some(from)),
            Start::Unreadable => (Step::Warn, None, None, None),
            Start::Reveal(code) => (Step::Reveal, Some(code), None, None),
            Start::Current => (Step::Current, None, None, None),
        };
        Self {
            app,
            business,
            name,
            code,
            key_id,
            from,
            checking: false,
            rotating,
            asks: (1, 2),
            step,
            first,
            second,
            typed,
            error: None,
            _subs: subs,
        }
    }

    pub fn title(&self) -> &'static str {
        match self.step {
            Step::Show if self.rotating => t("Your new recovery key", "Tu clave de recuperación nueva"),
            Step::Show => t("Your recovery key", "Tu clave de recuperación"),
            Step::Confirm => t("Check your recovery key", "Comprueba tu clave de recuperación"),
            Step::Enter => t("Enter your recovery key", "Escribe tu clave de recuperación"),
            Step::Warn => t("Make a new recovery key?", "¿Crear una clave de recuperación nueva?"),
            Step::Reveal => t("Recovery key", "Clave de recuperación"),
            Step::Current => t("Make a new recovery key", "Crear una clave de recuperación nueva"),
        }
    }

    /// The input to type in first on this step.
    pub fn first_input(&self) -> Option<&Entity<InputState>> {
        match self.step {
            Step::Confirm => Some(&self.first),
            Step::Enter | Step::Current => Some(&self.typed),
            _ => None,
        }
    }

    fn go(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        self.step = step;
        self.error = None;
        if let Some(input) = self.first_input() {
            input.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    /// "I've saved it": two groups, picked at random each time, to type back.
    fn ask_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut random = [0u8; 2];
        if let Err(e) = crate::sync::vault::random(&mut random) {
            log::error!("no random bytes for the recovery key check: {e}");
            self.error = Some(t("Something went wrong. Try again.", "Algo salió mal. Vuelve a intentarlo.").to_string());
            return cx.notify();
        }
        self.asks = groups_to_ask(random);
        for input in [&self.first, &self.second] {
            input.update(cx, |s, cx| s.set_value(String::new(), window, cx));
        }
        self.go(Step::Confirm, window, cx);
    }

    /// The groups typed back match: the key is kept and backups turn on.
    fn check_groups(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(code) = &self.code else { return };
        let (a, b) = self.asks;
        let typed = |s: &Entity<InputState>| super::value(s, cx);
        if !(same_group(code, a, &typed(&self.first)) && same_group(code, b, &typed(&self.second))) {
            self.error = Some(
                t(
                    "That doesn't match your recovery key. Check it and try again.",
                    "Eso no coincide con tu clave de recuperación. Revísala y vuelve a intentarlo.",
                )
                .to_string(),
            );
            return cx.notify();
        }
        let code = self.code.take().expect("checked above");
        if self.rotating {
            return self.rotate(code, window, cx);
        }
        self.keep(code, window, cx);
    }

    /// The current key, typed where Windows Hello isn't set up: if it is
    /// this PC's, the new key is made and shown.
    fn check_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = match typed_code(&super::value(&self.typed, cx)) {
            Ok(code) => code,
            Err(why) => {
                self.error = Some(why.to_string());
                return cx.notify();
            }
        };
        let business = self.business.clone();
        match self.app.update(cx, |app, _| app.current_drive_key(&business, &code)) {
            Ok(Ok(())) => {
                self.typed.update(cx, |s, cx| s.set_value(String::new(), window, cx));
                self.make_new(window, cx);
            }
            Ok(Err(why)) => {
                self.error = Some(why);
                cx.notify();
            }
            Err(_) => window.close_dialog(cx),
        }
    }

    /// The new key, checked by the Owner: set with the cloud
    /// (`VzApp::rotate_drive_key`); `rotated` hears how it went.
    fn rotate(&mut self, code: RecoveryCode, window: &mut Window, cx: &mut Context<Self>) {
        if self.checking {
            self.code = Some(code);
            return;
        }
        let copy = RecoveryCode::from_secret(*code.secret());
        self.code = Some(code);
        let form = cx.entity().downgrade();
        let business = self.business.clone();
        match self.app.update(cx, |app, cx| app.rotate_drive_key(&business, copy, form, window, cx)) {
            Ok(Ok(())) => {
                self.checking = true;
                self.error = None;
            }
            Ok(Err(why)) => self.error = Some(why),
            Err(_) => return window.close_dialog(cx),
        }
        cx.notify();
    }

    /// How setting the new key ended: closed when it is in use; else why
    /// not (the key stays shown to try again or to keep).
    pub(crate) fn rotated(&mut self, result: Result<(), String>, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.checking) {
            return;
        }
        match result {
            Ok(()) => {
                self.code = None;
                for input in [&self.first, &self.second, &self.typed] {
                    input.update(cx, |s, cx| s.set_value(String::new(), window, cx));
                }
                return window.close_dialog(cx);
            }
            Err(why) => self.error = Some(why),
        }
        cx.notify();
    }

    fn check_entered(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key_id) = &self.key_id else { return };
        if self.checking {
            return;
        }
        match entered_key(&super::value(&self.typed, cx), &self.business, key_id) {
            Ok(code) => self.check(code, window, cx),
            Err(why) => {
                self.error = Some(why.to_string());
                cx.notify();
            }
        }
    }

    /// The key typed is the one named: checked once more before it is kept
    /// (`VzApp::check_drive_key`).
    fn check(&mut self, code: RecoveryCode, window: &mut Window, cx: &mut Context<Self>) {
        let Some(from) = self.from else { return };
        let copy = RecoveryCode::from_secret(*code.secret());
        let form = cx.entity().downgrade();
        let business = self.business.clone();
        match self.app.update(cx, |app, cx| app.check_drive_key(&business, copy, from, form, window, cx)) {
            Ok(Ok(())) => {
                self.code = Some(code);
                self.checking = true;
                self.error = None;
            }
            Ok(Err(why)) => self.error = Some(why),
            Err(_) => return window.close_dialog(cx),
        }
        cx.notify();
    }

    /// How the check went: kept only on `Ok`; else why not.
    pub(crate) fn checked(&mut self, result: Result<(), String>, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.checking) {
            return;
        }
        let Some(code) = self.code.take() else { return };
        match result {
            Ok(()) => return self.keep(code, window, cx),
            Err(why) => self.error = Some(why),
        }
        cx.notify();
    }

    /// "I don't have it", confirmed: a new key, shown like any new one.
    fn make_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match RecoveryCode::generate() {
            Ok(code) => {
                self.code = Some(code);
                self.go(Step::Show, window, cx);
            }
            Err(e) => {
                log::error!("no recovery key made: {e}");
                self.error = Some(t("Something went wrong. Try again.", "Algo salió mal. Vuelve a intentarlo.").to_string());
                cx.notify();
            }
        }
    }

    fn keep(&mut self, code: RecoveryCode, window: &mut Window, cx: &mut Context<Self>) {
        let business = self.business.clone();
        let replace = self.from == Some(Source::Replace);
        let kept = self.app.update(cx, |app, cx| {
            if replace { app.drive_key_replaced(&business, &code, window, cx) } else { app.drive_key_kept(&business, &code, window, cx) }
        });
        match kept {
            Ok(Ok(())) => {
                // What was typed of the key goes with the dialog.
                for input in [&self.first, &self.second, &self.typed] {
                    input.update(cx, |s, cx| s.set_value(String::new(), window, cx));
                }
                window.close_dialog(cx)
            }
            Ok(Err(why)) => {
                // Asked again from the start next time.
                self.code = Some(code);
                self.error = Some(why);
                cx.notify();
            }
            Err(_) => window.close_dialog(cx),
        }
    }

    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.step {
            Step::Show => self.ask_back(window, cx),
            Step::Confirm => self.check_groups(window, cx),
            Step::Enter => self.check_entered(window, cx),
            Step::Warn => self.make_new(window, cx),
            Step::Reveal => window.close_dialog(cx),
            Step::Current => self.check_current(window, cx),
        }
    }

    fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(code) = &self.code else { return };
        cx.write_to_clipboard(ClipboardItem::new_string(code.shown()));
        let _ = self.app.update(cx, |app, cx| app.notify_success(t("Recovery key copied", "Clave de recuperación copiada"), window, cx));
    }

    fn save_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(code) = &self.code else { return };
        let text = key_file_text(&self.name, code, chrono::Local::now().date_naive());
        let file = key_file_name(&self.name);
        let _ = self.app.update(cx, |app, cx| app.save_drive_key_file(file, text, window, cx));
    }

    /// The key in two lines of three groups, with Copy and Save as a file.
    fn key_panel(&self, cx: &mut Context<Self>) -> Option<Div> {
        let p = palette(cx);
        let code = self.code.as_ref()?;
        let line = |from: usize| (from..from + 3).map(|n| code.group(n)).collect::<Vec<_>>().join("-");
        Some(
            panel(&p)
                .gap(px(space::M))
                .items_center()
                .child(
                    v_flex().items_center().typeset(text::FIGURE).font_features(tabular()).text_color(p.text).child(line(1)).child(line(4)),
                )
                .child(
                    h_flex()
                        .gap(px(space::S))
                        .child(
                            Button::new("key-copy")
                                .small()
                                .icon(IconName::Copy)
                                .label(t("Copy", "Copiar"))
                                .on_click(cx.listener(|this, _, w, cx| this.copy(w, cx))),
                        )
                        .child(
                            Button::new("key-save")
                                .small()
                                .icon(IconName::FileText)
                                .label(t("Save as a file…", "Guardar como archivo…"))
                                .on_click(cx.listener(|this, _, w, cx| this.save_file(w, cx))),
                        ),
                ),
        )
    }
}

impl Render for DriveKeyForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let say = |s: String| div().typeset(text::BODY).text_color(p.muted).child(s);
        let error = self.error.clone();
        let name = self.name.clone();
        let body = v_flex().gap(px(space::L));
        let submit = cx.listener(|this, _, w, cx| this.submit(w, cx));
        let away = t(
            "Keep it somewhere safe, away from this PC: on paper, in a password manager or on a USB stick. Without it, a backup can't be opened on another PC. Acervus can't recover it for you.",
            "Guárdala en un lugar seguro, lejos de esta PC: en papel, en un gestor de contraseñas o en una memoria USB. Sin ella, una copia no se puede abrir en otra PC. Acervus no puede recuperarla por ti.",
        );
        let banner = |error: Option<String>| super::error_banner(&p, &error);
        match self.step {
            Step::Show if self.rotating => {
                let fields = body
                .child(say(tr!(
                    "New backups of {name} in Google Drive will be encrypted with this new recovery key. This PC keeps the old key to open older backups. Other PCs pause their Drive backups until the new key is entered there.",
                    "Las copias nuevas de {name} en Google Drive se cifrarán con esta clave de recuperación nueva. Esta PC guarda la clave vieja para abrir las copias anteriores. Las otras PC pausan sus copias en Drive hasta que se escriba ahí la clave nueva."
                )))
                .children(self.key_panel(cx))
                .child(div().typeset(text::BODY).text_color(p.text).child(away))
                .children(banner(error));
                let footer = footer(&p, t("I've saved it", "Ya la guardé"), !self.checking, false, submit);
                sheet::pinned(fields, footer, window)
            }
            Step::Show => {
                let fields = body
                    .child(say(tr!(
                        "The copies of {name} in Google Drive are encrypted with this recovery key.",
                        "Las copias de {name} en Google Drive se cifran con esta clave de recuperación."
                    )))
                    .children(self.key_panel(cx))
                    .child(div().typeset(text::BODY).text_color(p.text).child(away))
                    .children(banner(error));
                let footer = footer(&p, t("I've saved it", "Ya la guardé"), true, false, submit);
                sheet::pinned(fields, footer, window)
            }
            Step::Confirm => {
                let (a, b) = self.asks;
                let fields = body
                    .child(say(tr!(
                        "To check you have it, type group {a} and group {b} of your recovery key.",
                        "Para comprobar que la tienes, escribe el grupo {a} y el grupo {b} de tu clave de recuperación."
                    )))
                    .child(
                        field_row()
                            .child(grow_field(field(
                                &p,
                                &tr!("Group {a}", "Grupo {a}"),
                                sheet::tall(Input::new(&self.first), &p),
                                None,
                                None,
                            )))
                            .child(grow_field(field(
                                &p,
                                &tr!("Group {b}", "Grupo {b}"),
                                sheet::tall(Input::new(&self.second), &p),
                                None,
                                None,
                            ))),
                    )
                    .children(
                        self.checking
                            .then(|| say(t("Setting the new key with the cloud…", "Poniendo la clave nueva con la nube…").to_string())),
                    )
                    .children(banner(error));
                let footer = footer_with(
                    &p,
                    Button::new("key-again").ghost().small().label(t("Show the key again", "Ver la clave de nuevo")).on_click(cx.listener(
                        |this, _, w, cx| {
                            if !this.checking {
                                this.go(Step::Show, w, cx)
                            }
                        },
                    )),
                    if self.rotating { t("Use the new key", "Usar la clave nueva") } else { t("Turn on backups", "Activar las copias") },
                    !self.checking,
                    self.checking,
                    submit,
                );
                sheet::pinned(fields, footer, window)
            }
            Step::Current => {
                let fields = body
                .child(say(
                    t(
                        "Windows Hello isn't set up on this PC. To make a new recovery key, type this business's current one.",
                        "Windows Hello no está configurado en esta PC. Para crear una clave de recuperación nueva, escribe la actual de este negocio.",
                    )
                    .to_string(),
                ))
                .child(field(&p, t("Current recovery key", "Clave de recuperación actual"), sheet::tall(Input::new(&self.typed), &p), None, error));
                let footer = footer(&p, t("Continue", "Continuar"), true, false, submit);
                sheet::pinned(fields, footer, window)
            }
            Step::Enter if self.from != Some(Source::Drive) => {
                let fields = body
                .child(say(
                    if self.from == Some(Source::Replace) {
                        t(
                            "This business's backups in Google Drive use a new recovery key now, made on another PC. Enter it so this PC's backups use it too. This PC keeps its old key to open older backups.",
                            "Las copias de este negocio en Google Drive usan ahora una clave de recuperación nueva, creada en otra PC. Escríbela para que las copias de esta PC también la usen. Esta PC guarda su clave vieja para abrir las copias anteriores.",
                        )
                    } else {
                        t(
                            "This business's backups in Google Drive use a recovery key, set on another PC. Enter it so this PC's backups use it too.",
                            "Las copias de este negocio en Google Drive usan una clave de recuperación, creada en otra PC. Escríbela para que las copias de esta PC también la usen.",
                        )
                    }
                    .to_string(),
                ))
                .child(field(&p, t("Recovery key", "Clave de recuperación"), sheet::tall(Input::new(&self.typed), &p), None, error))
                .children(
                    self.checking
                        .then(|| say(t("Checking this key with the cloud…", "Comprobando esta clave con la nube…").to_string())),
                );
                let footer = footer(&p, t("Continue", "Continuar"), !self.checking, self.checking, submit);
                sheet::pinned(fields, footer, window)
            }
            Step::Enter => {
                let fields = body
                .child(say(
                    t(
                        "This business already has backups in Google Drive, encrypted with a recovery key. Enter that key so new backups use it too.",
                        "Este negocio ya tiene copias en Google Drive, cifradas con una clave de recuperación. Escribe esa clave para que las copias nuevas también la usen.",
                    )
                    .to_string(),
                ))
                .child(field(&p, t("Recovery key", "Clave de recuperación"), sheet::tall(Input::new(&self.typed), &p), None, error))
                .children(self.checking.then(|| {
                    say(t("Opening a backup in Google Drive with this key…", "Abriendo una copia en Google Drive con esta clave…").to_string())
                }));
                let footer = footer_with(
                    &p,
                    Button::new("key-none").ghost().small().label(t("I don't have it", "No la tengo")).on_click(cx.listener(
                        |this, _, w, cx| {
                            if !this.checking {
                                this.go(Step::Warn, w, cx)
                            }
                        },
                    )),
                    t("Continue", "Continuar"),
                    !self.checking,
                    self.checking,
                    submit,
                );
                sheet::pinned(fields, footer, window)
            }
            Step::Warn => {
                // From "I don't have it", or because the copies couldn't be read.
                let (why, back) = if self.key_id.is_some() {
                    (
                        t(
                            "Without the old recovery key, the backups already in Google Drive can't be opened by anyone, on any PC. They stay in Drive. The books themselves are safe in the cloud.",
                            "Sin la clave de recuperación anterior, nadie puede abrir las copias que ya están en Google Drive, en ninguna PC. Se quedan en Drive. Los registros en sí están seguros en la nube.",
                        ),
                        Some(
                            Button::new("key-back")
                                .ghost()
                                .small()
                                .label(t("Back", "Atrás"))
                                .on_click(cx.listener(|this, _, w, cx| this.go(Step::Enter, w, cx))),
                        ),
                    )
                } else {
                    (
                        t(
                            "This business's backups in Google Drive couldn't be read: they may be damaged or made by a newer version of Acervus. The recovery key they need isn't known. They stay in Drive. The books themselves are safe in the cloud.",
                            "Las copias de este negocio en Google Drive no se pudieron leer: pueden estar dañadas o hechas con una versión más nueva de Acervus. No se sabe qué clave de recuperación necesitan. Se quedan en Drive. Los registros en sí están seguros en la nube.",
                        ),
                        None,
                    )
                };
                let fields = body
                    .child(div().typeset(text::BODY).text_color(p.text).child(why))
                    .child(say(t(
                        "A new recovery key is made for new backups.",
                        "Se crea una clave de recuperación nueva para las copias nuevas.",
                    )
                    .to_string()))
                    .children(banner(error));
                let footer = footer_with(&p, div().children(back), t("Make a new key", "Crear una clave nueva"), true, false, submit);
                sheet::pinned(fields, footer, window)
            }
            Step::Reveal => body
                .child(say(tr!(
                    "The recovery key of the copies of {name} in Google Drive.",
                    "La clave de recuperación de las copias de {name} en Google Drive."
                )))
                .children(self.key_panel(cx))
                .child(div().typeset(text::BODY).text_color(p.text).child(away))
                .child(h_flex().justify_end().pt(px(space::S)).child(
                    Button::new("key-done").primary().label(t("Done", "Listo")).on_click(cx.listener(|this, _, w, cx| this.submit(w, cx))),
                )),
        }
    }
}

#[cfg(test)]
mod tests {
    use ::gpui;
    use core::prelude::v1::test;

    use super::*;
    use crate::services::Store;
    use crate::sync::vault;
    use crate::ui::forms::test_app;

    #[test]
    fn two_different_groups_are_asked_for_and_every_pair_can_come_up() {
        let mut seen = std::collections::BTreeSet::new();
        for a in 0..=255u8 {
            for b in 0..=255u8 {
                let (x, y) = groups_to_ask([a, b]);
                assert!((1..=6).contains(&x) && (1..=6).contains(&y) && x < y, "{a} {b}: {x} {y}");
                seen.insert((x, y));
            }
        }
        assert_eq!(seen.len(), 15, "all 15 pairs");
    }

    #[test]
    fn a_group_is_read_like_a_typed_code() {
        let code = RecoveryCode::from_secret([9; 16]);
        let g = code.group(2);
        assert!(same_group(&code, 2, &g));
        assert!(same_group(&code, 2, &format!("  {}  ", g.to_lowercase())));
        assert!(!same_group(&code, 3, &g) || code.group(3) == g);
        assert!(!same_group(&code, 2, ""));
        assert!(!same_group(&code, 2, &g[..4]));
        assert!(!same_group(&code, 2, &format!("{g}X")));
    }

    #[test]
    fn an_entered_key_is_taken_only_when_it_opens_this_business_copies() {
        let code = RecoveryCode::from_secret([5; 16]);
        let key_id = code.key("biz_A").id();
        let typed = code.shown().to_lowercase().replace('-', " ");
        assert_eq!(entered_key(&typed, "biz_A", &key_id).unwrap().secret(), code.secret());
        // The right key for another business, or another key: refused.
        assert!(entered_key(&code.shown(), "biz_B", &key_id).unwrap_err().contains("doesn't open"));
        let other = RecoveryCode::from_secret([6; 16]).shown();
        assert!(entered_key(&other, "biz_A", &key_id).unwrap_err().contains("doesn't open"));
        // Typos are caught before any key is tried.
        assert!(entered_key(&code.shown()[..20], "biz_A", &key_id).unwrap_err().contains("30"));
        assert!(entered_key(&code.shown().replacen(|c: char| c.is_ascii_alphanumeric(), "U", 1), "biz_A", &key_id).is_err());
        let mut swapped: Vec<char> = code.shown().chars().collect();
        let i = swapped.iter().position(|c| c.is_ascii_alphanumeric()).unwrap();
        swapped[i] = if swapped[i] == '0' { '1' } else { '0' };
        assert!(entered_key(&swapped.into_iter().collect::<String>(), "biz_A", &key_id).unwrap_err().contains("wrong"));
    }

    #[test]
    fn the_saved_file_names_the_business_and_holds_the_key() {
        let code = RecoveryCode::from_secret([5; 16]);
        assert_eq!(key_file_name("Préstamos Valdez"), "Acervus recovery key - Préstamos Valdez.txt");
        assert_eq!(key_file_name("A/B:C*?"), "Acervus recovery key - ABC.txt");
        assert_eq!(key_file_name("../.."), "Acervus recovery key.txt");
        let text = key_file_text("Préstamos Valdez", &code, chrono::NaiveDate::from_ymd_opt(2026, 12, 2).unwrap());
        assert!(text.contains(&code.shown()) && text.contains("Préstamos Valdez") && text.contains("2026-12-02"));
    }

    /// The app over books linked to business `b1`, with this person its
    /// Owner (or `role`).
    fn owner_app<'a>(cx: &'a mut TestAppContext, role: &str) -> (Entity<VzApp>, &'a mut VisualTestContext, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("b1.db");
        drop(Store::open(path.clone()).unwrap());
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute(
                "INSERT INTO sync_state (id, business_id, business_name, timezone, user_id, role, today, applied_at) VALUES (1, 'b1', 'Cobros del Este', 'America/Santo_Domingo', 'u1', ?1, '2026-11-04', '2026-11-04T12:00:00Z')",
                [role],
            )
            .unwrap();
        let (app, cx) = test_app(cx, Store::open(path.clone()).unwrap());
        cx.update(|window, cx| {
            app.update(cx, |app, cx| {
                app.demo_gate(Vec::new(), Vec::new(), window, cx);
                app.cloud.as_mut().unwrap().linked = Some("b1".into());
            })
        });
        (app, cx, dir)
    }

    fn form(app: &Entity<VzApp>, cx: &mut VisualTestContext, start: Start) -> Entity<DriveKeyForm> {
        cx.update(|window, cx| {
            let weak = app.downgrade();
            cx.new(|cx| DriveKeyForm::new(weak, "b1".into(), "Cobros del Este".into(), start, window, cx))
        })
    }

    fn type_in(cx: &mut VisualTestContext, form: &Entity<DriveKeyForm>, pick: fn(&DriveKeyForm) -> &Entity<InputState>, text: &str) {
        cx.update(|window, cx| {
            let input = pick(form.read(cx)).clone();
            input.update(cx, |s, cx| s.set_value(text.to_string(), window, cx))
        });
    }

    fn submit(cx: &mut VisualTestContext, form: &Entity<DriveKeyForm>) {
        cx.update(|window, cx| form.update(cx, |f, cx| f.submit(window, cx)));
    }

    fn backups_on(app: &Entity<VzApp>, cx: &mut VisualTestContext) -> bool {
        cx.update(|_, cx| app.read(cx).drive_on())
    }

    /// A new key: nothing is kept until two groups are typed back right;
    /// then the PC keeps it and backups turn on.
    #[gpui::test]
    fn a_new_key_is_kept_only_after_two_groups_are_typed_back(cx: &mut TestAppContext) {
        let (app, cx, _dir) = owner_app(cx, "owner");
        let code = RecoveryCode::from_secret([8; 16]);
        let groups: Vec<String> = (1..=6).map(|n| code.group(n)).collect();
        let f = form(&app, cx, Start::New(code));
        assert_eq!(cx.update(|_, cx| f.read(cx).step), Step::Show);
        submit(cx, &f);
        assert_eq!(cx.update(|_, cx| f.read(cx).step), Step::Confirm);
        let (a, b) = cx.update(|_, cx| f.read(cx).asks);
        // Wrong: one group right, the other one of the code's other groups.
        let wrong = groups[if b == 6 { 0 } else { b }].clone();
        type_in(cx, &f, |f| &f.first, &groups[a - 1]);
        type_in(cx, &f, |f| &f.second, &wrong);
        submit(cx, &f);
        assert!(cx.update(|_, cx| f.read(cx).error.is_some()));
        assert!(vault::drive_code("b1").is_none(), "nothing kept");
        assert!(!backups_on(&app, cx));
        // Right.
        type_in(cx, &f, |f| &f.second, &groups[b - 1].to_lowercase());
        submit(cx, &f);
        assert_eq!(vault::drive_code("b1").map(|c| *c.secret()), Some([8; 16]));
        assert!(backups_on(&app, cx), "backups turn on");
    }

    /// The cloud names the business's key: only that key is taken, and
    /// only once the cloud, asked again, still names it (the whole round
    /// with the cloud: `a_key_the_cloud_names_is_asked_again_before_it_is_kept`).
    #[gpui::test]
    fn the_key_the_cloud_names_is_the_only_one_taken(cx: &mut TestAppContext) {
        let (app, cx, _dir) = owner_app(cx, "owner");
        let code = RecoveryCode::from_secret([4; 16]);
        let f = form(&app, cx, Start::Enter { key_id: code.key("b1").id(), from: Source::Cloud });
        type_in(cx, &f, |f| &f.typed, &RecoveryCode::from_secret([3; 16]).shown());
        submit(cx, &f);
        assert!(cx.update(|_, cx| f.read(cx).error.is_some()));
        assert!(!cx.update(|_, cx| f.read(cx).checking), "a wrong key isn't even asked about");
        type_in(cx, &f, |f| &f.typed, &code.shown());
        submit(cx, &f);
        assert!(cx.update(|_, cx| f.read(cx).checking), "asked again first");
        assert!(vault::drive_code("b1").is_none());
        // A second Continue while it waits does nothing more.
        submit(cx, &f);
        assert!(vault::drive_code("b1").is_none());
        cx.update(|window, cx| f.update(cx, |f, cx| f.checked(Ok(()), window, cx)));
        assert_eq!(vault::drive_code("b1").map(|c| *c.secret()), Some([4; 16]));
        assert!(backups_on(&app, cx));
    }

    /// B3 Q9 5b-4, where Windows Hello isn't set up: the current key is
    /// typed first; then the new key is shown and two of its groups typed
    /// back, and only then is it set with the cloud (the round with the
    /// cloud: `a_new_key_is_set_over_this_pcs_and_the_old_one_kept`). A
    /// failed try leaves the new key shown to try again.
    #[gpui::test]
    fn a_new_key_is_set_only_after_the_current_one_and_two_groups(cx: &mut TestAppContext) {
        let (app, cx, _dir) = owner_app(cx, "owner");
        let current = RecoveryCode::from_secret([2; 16]);
        vault::save_drive_code("b1", &current).unwrap();
        let f = form(&app, cx, Start::Current);
        assert_eq!(cx.update(|_, cx| f.read(cx).step), Step::Current);
        type_in(cx, &f, |f| &f.typed, &RecoveryCode::from_secret([3; 16]).shown());
        submit(cx, &f);
        let error = cx.update(|_, cx| f.read(cx).error.clone());
        assert!(error.is_some_and(|e| e.contains("isn't this business's current")));
        assert_eq!(cx.update(|_, cx| f.read(cx).step), Step::Current);
        type_in(cx, &f, |f| &f.typed, &current.shown());
        submit(cx, &f);
        let (step, new, typed) = cx.update(|_, cx| {
            let f = f.read(cx);
            (f.step, f.code.as_ref().map(|c| *c.secret()), crate::ui::forms::value(&f.typed, cx))
        });
        assert_eq!(step, Step::Show);
        assert!(typed.is_empty(), "the current key typed goes");
        let new = new.expect("a new key shown");
        assert_ne!(new, [2; 16]);
        submit(cx, &f);
        let code = RecoveryCode::from_secret(new);
        let (a, b) = cx.update(|_, cx| f.read(cx).asks);
        type_in(cx, &f, |f| &f.first, &code.group(a));
        type_in(cx, &f, |f| &f.second, &code.group(b));
        submit(cx, &f);
        assert!(cx.update(|_, cx| f.read(cx).checking), "set with the cloud");
        assert_eq!(vault::next_drive_code("b1").map(|c| *c.secret()), Some(new), "kept before the cloud hears");
        assert_eq!(vault::old_drive_codes("b1").unwrap().iter().map(|c| *c.secret()).collect::<Vec<_>>(), vec![[2; 16]]);
        assert_eq!(vault::drive_code("b1").map(|c| *c.secret()), Some([2; 16]), "not in use yet");
        // A second press while it waits does nothing more.
        submit(cx, &f);
        assert!(cx.update(|_, cx| f.read(cx).checking));
        cx.update(|window, cx| f.update(cx, |f, cx| f.rotated(Err("refused".into()), window, cx)));
        let (checking, error, shown) = cx.update(|_, cx| {
            let f = f.read(cx);
            (f.checking, f.error.clone(), f.code.as_ref().map(|c| *c.secret()))
        });
        assert_eq!((checking, error.as_deref(), shown), (false, Some("refused"), Some(new)));
        // An answer nobody waits for does nothing.
        cx.update(|window, cx| f.update(cx, |f, cx| f.rotated(Ok(()), window, cx)));
        assert_eq!(cx.update(|_, cx| f.read(cx).code.as_ref().map(|c| *c.secret())), Some(new));
    }

    /// B3 Q9 5b, the owner's choice A: with no key named by the cloud, a
    /// key matching the copies' header is kept only once a copy in Drive
    /// opened with it; not opening, no connection, or an answer nobody
    /// waits for keep nothing.
    #[gpui::test]
    fn a_key_named_only_by_drive_is_kept_once_it_opens_a_copy(cx: &mut TestAppContext) {
        use crate::sync::drive::DriveError;
        let (app, cx, _dir) = owner_app(cx, "owner");
        let code = RecoveryCode::from_secret([5; 16]);
        let f = form(&app, cx, Start::Enter { key_id: code.key("b1").id(), from: Source::Drive });
        // The right key, but Drive can't be reached here (no session in
        // tests): nothing kept, and it says why.
        type_in(cx, &f, |f| &f.typed, &code.shown());
        submit(cx, &f);
        assert_eq!(cx.update(|_, cx| f.read(cx).error.clone()), Some(DriveError::Offline.to_string()));
        assert!(!cx.update(|_, cx| f.read(cx).checking));
        assert!(vault::drive_code("b1").is_none());
        // How opening a copy went, as `check_drive_key` reports it.
        let answer = |cx: &mut VisualTestContext, result: Result<(), String>| {
            cx.update(|window, cx| {
                f.update(cx, |f, cx| {
                    f.code = Some(RecoveryCode::from_secret([5; 16]));
                    f.checking = true;
                    f.checked(result, window, cx)
                })
            })
        };
        answer(cx, Err("doesn't open".into()));
        assert_eq!(cx.update(|_, cx| f.read(cx).error.clone()).as_deref(), Some("doesn't open"));
        assert!(!cx.update(|_, cx| f.read(cx).checking));
        assert!(vault::drive_code("b1").is_none());
        // An answer nobody waits for (not checking): nothing.
        cx.update(|window, cx| f.update(cx, |f, cx| f.checked(Ok(()), window, cx)));
        assert!(vault::drive_code("b1").is_none());
        // A copy opened: kept, and backups turn on.
        answer(cx, Ok(()));
        assert_eq!(vault::drive_code("b1").map(|c| *c.secret()), Some([5; 16]));
        assert!(backups_on(&app, cx));
    }

    /// "I don't have it": after the warning, a new key, then the same check.
    #[gpui::test]
    fn without_the_old_key_a_new_one_is_made_after_a_warning(cx: &mut TestAppContext) {
        let (app, cx, _dir) = owner_app(cx, "owner");
        let f = form(&app, cx, Start::Enter { key_id: "000000000000".into(), from: Source::Drive });
        cx.update(|window, cx| f.update(cx, |f, cx| f.go(Step::Warn, window, cx)));
        assert!(cx.update(|_, cx| f.read(cx).code.is_none()), "nothing made before the warning is accepted");
        submit(cx, &f);
        assert_eq!(cx.update(|_, cx| f.read(cx).step), Step::Show);
        assert!(cx.update(|_, cx| f.read(cx).code.is_some()));
        assert!(vault::drive_code("b1").is_none(), "kept only after the check");
    }

    /// Copies in Drive that couldn't be read: the warning first, then a new key.
    #[gpui::test]
    fn unreadable_copies_warn_before_a_new_key(cx: &mut TestAppContext) {
        let (app, cx, _dir) = owner_app(cx, "owner");
        let f = form(&app, cx, Start::Unreadable);
        assert_eq!(cx.update(|_, cx| f.read(cx).step), Step::Warn);
        assert!(cx.update(|_, cx| f.read(cx).code.is_none()));
        submit(cx, &f);
        assert_eq!(cx.update(|_, cx| f.read(cx).step), Step::Show);
        assert!(vault::drive_code("b1").is_none());
    }

    /// Another key kept on this PC is never replaced: it may be the only
    /// copy of the key older backups need.
    #[gpui::test]
    fn another_key_kept_here_is_never_replaced(cx: &mut TestAppContext) {
        let (app, cx, _dir) = owner_app(cx, "owner");
        vault::save_drive_code("b1", &RecoveryCode::from_secret([1; 16])).unwrap();
        let other = RecoveryCode::from_secret([2; 16]);
        assert!(cx.update(|window, cx| app.update(cx, |a, cx| a.drive_key_kept("b1", &other, window, cx))).is_err());
        assert_eq!(vault::drive_code("b1").map(|c| *c.secret()), Some([1; 16]));
        // The same key again is fine.
        let same = RecoveryCode::from_secret([1; 16]);
        assert!(cx.update(|window, cx| app.update(cx, |a, cx| a.drive_key_kept("b1", &same, window, cx))).is_ok());
    }

    /// Someone else than the Owner: nothing is kept and nothing turns on.
    #[gpui::test]
    fn only_the_owner_keeps_a_key(cx: &mut TestAppContext) {
        let (app, cx, _dir) = owner_app(cx, "admin");
        let code = RecoveryCode::from_secret([2; 16]);
        assert!(cx.update(|window, cx| app.update(cx, |a, cx| a.drive_key_kept("b1", &code, window, cx))).is_err());
        assert!(vault::drive_code("b1").is_none());
        assert!(!backups_on(&app, cx));
    }

    /// Another business open since the dialog opened: nothing is kept.
    #[gpui::test]
    fn a_key_is_kept_only_for_the_business_open_now(cx: &mut TestAppContext) {
        let (app, cx, _dir) = owner_app(cx, "owner");
        let code = RecoveryCode::from_secret([2; 16]);
        assert!(cx.update(|window, cx| app.update(cx, |a, cx| a.drive_key_kept("b2", &code, window, cx))).is_err());
        assert!(vault::drive_code("b2").is_none() && vault::drive_code("b1").is_none());
        assert!(!backups_on(&app, cx));
    }
}
