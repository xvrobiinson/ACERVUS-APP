//! The "Update available" window: the new version, what's new in plain words
//! (Spanish or English, as the app is shown), and "Update now", which
//! downloads the installer, checks it against the published SHA-256, runs
//! it and closes the app. "Download" gets it in the browser instead.

use futures::StreamExt as _;
use gpui_kit::component::{WindowExt as _, h_flex, v_flex};
use gpui_kit::*;

use super::error_banner;
use super::sheet;
use crate::app::VzApp;
use crate::i18n::t;
use crate::sync::auth::Endpoints;
use crate::sync::update::{self, DownloadError, Release};
use crate::tr;
use crate::ui::kit::Button;
use crate::ui::theme::{Typeset as _, palette, space, text};

pub struct UpdateForm {
    app: WeakEntity<VzApp>,
    release: Release,
    endpoints: Endpoints,
}

/// The download's bar (the update window and Settings › About).
pub fn progress_bar(p: &crate::ui::theme::Palette, done: f32) -> Div {
    div()
        .h(px(4.))
        .w_full()
        .rounded(px(2.))
        .bg(p.neutral_tint)
        .child(div().h_full().rounded(px(2.)).bg(p.accent).w(relative(done.clamp(0.0, 1.0))))
}

/// What the download's button or line says while it runs.
pub fn downloading_label(done: Option<f32>) -> String {
    match done {
        Some(f) => {
            let pct = (f * 100.0).round() as u32;
            tr!("Downloading… {pct}%", "Descargando… {pct}%")
        }
        None => t("Downloading…", "Descargando…").to_string(),
    }
}

/// Release notes as a list, one dot per line (the update window and
/// Settings › About's release notes).
pub fn notes_list(p: &crate::ui::theme::Palette, notes: Vec<String>) -> impl Iterator<Item = Div> + '_ {
    notes.into_iter().map(move |line| {
        h_flex()
            .items_start()
            .gap(px(space::S))
            .child(div().pt(px(9.)).flex_none().child(div().size(px(5.)).rounded_full().bg(p.accent)))
            .child(div().flex_1().min_w_0().typeset(text::BODY).text_color(p.muted).child(line))
    })
}

impl UpdateForm {
    /// Follows the app's download, which may already be under way.
    pub fn new(app: WeakEntity<VzApp>, release: Release, endpoints: Endpoints, cx: &mut Context<Self>) -> Self {
        if let Some(a) = app.upgrade() {
            cx.observe(&a, |_, _, cx| cx.notify()).detach();
        }
        Self { app, release, endpoints }
    }

    /// The download: how far, and why it last stopped.
    fn download(&self, cx: &App) -> (Option<Option<f32>>, Option<String>) {
        self.app.upgrade().map(|a| (a.read(cx).updates.download, a.read(cx).updates.download_error.clone())).unwrap_or_default()
    }

    /// The notes in the language the app is shown in.
    fn notes(&self) -> &[String] {
        update::notes_in_language(&self.release.notes_en, &self.release.notes_es)
    }

    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = self.app.clone();
        // One download at a time, wherever the window was opened from.
        let started = app
            .update(cx, |a, cx| {
                if a.updates.download.is_some() {
                    return false;
                }
                a.updates.download = Some(None);
                a.updates.download_error = None;
                cx.notify();
                true
            })
            .unwrap_or(false);
        if !started {
            return;
        }
        let (ep, release) = (self.endpoints.clone(), self.release.clone());
        let dir = std::env::temp_dir().join("acervus-update");
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<Option<f32>>();
        let task = cx.background_spawn(async move {
            update::download(&ep, &release, &dir, |done, total| {
                let _ = tx.unbounded_send(total.filter(|t| *t > 0).map(|t| done as f32 / t as f32));
            })
        });
        cx.spawn_in(window, async move |this, cx| {
            // The bar follows the download until it ends, window open or not.
            let follow = async {
                while let Some(p) = rx.next().await {
                    if app
                        .update(cx, |a, cx| {
                            a.updates.download = Some(p);
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            };
            let (result, ()) = futures::join!(task, follow);
            let installer = match result {
                Ok(path) => path,
                Err(e) => {
                    let why = match e {
                        DownloadError::Mismatch => t(
                            "The download didn't match the published version, so it wasn't run. Try again, or use Download.",
                            "La descarga no coincidía con la versión publicada, así que no se abrió. Inténtalo de nuevo o usa Descargar.",
                        )
                        .to_string(),
                        DownloadError::NoChecksum => t(
                            "This version can't be checked yet, so it isn't installed from here. Use Download.",
                            "Esta versión aún no se puede verificar, así que no se instala desde aquí. Usa Descargar.",
                        )
                        .to_string(),
                        DownloadError::Failed(e) => tr!("The download failed: {e}", "La descarga falló: {e}"),
                    };
                    let _ = app.update(cx, |a, cx| {
                        a.updates.download = None;
                        a.updates.download_error = Some(why);
                        cx.notify();
                    });
                    return;
                }
            };
            // The installer runs on its own; the app closes so it can be replaced.
            let opened =
                cx.background_spawn(async move { crate::shell::open(&installer).recv().unwrap_or_else(|_| Err("stopped".into())) }).await;
            // The app closes for the installer only from the update window, as
            // before: closed, a form may be open with unsaved work, so the
            // person closes the app themselves (P1-9a review).
            let window_open = this.upgrade().is_some();
            let _ = app.update_in(cx, |a, window, cx| match opened {
                Ok(()) if window_open => cx.quit(),
                Ok(()) => {
                    a.updates.download = None;
                    a.notify_success(
                        t(
                            "The installer is open. Close Acervus to finish the update.",
                            "El instalador está abierto. Cierra Acervus para terminar la actualización.",
                        ),
                        window,
                        cx,
                    );
                    cx.notify();
                }
                Err(e) => {
                    a.updates.download = None;
                    a.updates.download_error = Some(tr!("The installer couldn't be opened: {e}", "No se pudo abrir el instalador: {e}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Gets the installer in the browser instead.
    fn download_in_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = format!("{}/download/windows", self.endpoints.origin);
        let _ = crate::shell::browse(&url);
        window.close_dialog(cx);
        let _ = self.app.update(cx, |app, cx| {
            app.notify_success(
                t(
                    "The download starts in your browser. Close the app, then open the file it downloads.",
                    "La descarga empieza en tu navegador. Cierra la app y luego abre el archivo que descarga.",
                ),
                window,
                cx,
            )
        });
    }
}

impl Render for UpdateForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let (new, current) = (self.release.version.clone(), env!("CARGO_PKG_VERSION"));
        let notes = self.notes().to_vec();
        let (progress, error) = self.download(cx);
        let busy = progress.is_some();
        let label = match progress {
            Some(done) => downloading_label(done),
            None => t("Update now", "Actualizar ahora").to_string(),
        };
        let bar = progress.flatten().map(|f| progress_bar(&p, f));
        let download = sheet::beside_field(Button::new("update-download"), &p)
            .ghost()
            .label(t("Download", "Descargar"))
            .disabled(busy)
            .on_click(cx.listener(|f, _, w, cx| f.download_in_browser(w, cx)));
        sheet::pinned(
            v_flex()
                .gap(px(space::L))
                .children(error_banner(&p, &error))
                .child(
                    div()
                        .typeset(text::BODY)
                        .text_color(p.text)
                        .child(tr!("Version {new} is ready. You have {current}.", "La versión {new} está lista. Tienes la {current}.")),
                )
                .child(
                    v_flex()
                        .gap(px(space::S))
                        .child(div().typeset(text::HEADING).text_color(p.text).child(t("What's new", "Novedades")))
                        .children(notes_list(&p, notes)),
                )
                .children(bar)
                .child(div().typeset(text::CAPTION).text_color(p.faint).child(t(
                    "The app closes while the new version installs. Your data stays as it is.",
                    "La app se cierra mientras se instala la versión nueva. Tus datos se quedan como están.",
                ))),
            sheet::footer_with(&p, download, &label, !busy, busy, cx.listener(|f, _, w, cx| f.submit(w, cx))),
            window,
        )
    }
}
