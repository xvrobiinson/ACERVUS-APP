//! The receipt window (V2 slice 3, owner picks B1–B3 and K1–K4, 2026-12-05):
//! opening a receipt shows what it is, this PC's paper and three buttons,
//! and nothing prints by itself. WhatsApp sends a payment's receipt text
//! (loan and pending receipts have no message yet, K2 A); Save PDF has Edge
//! write a Letter page (K1 A) where the Save window says (K3 A), or opens the
//! print window when Edge can't; Print opens the receipt in the browser's
//! print window, as receipts always did. The app can't draw the page itself,
//! so the window shows its facts (K4 A).

use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::component::{WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::VzApp;
use crate::i18n::t;
use crate::services::receipt::{self, Facts, PendingLines};
use crate::services::settings::Paper;
use crate::sync::wire::Need;
use crate::tr;
use crate::ui::kit::{Button, ButtonSize, Segmented};
use crate::ui::theme::{Typeset as _, palette, space, tabular, text};

/// Which receipt the window shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ReceiptKind {
    Payment(i64),
    Loan(i64),
    /// A collector's payment waiting for an admin.
    Pending(PendingLines),
}

impl ReceiptKind {
    /// The receipt's own paper: a loan receipt is always a Letter page.
    fn on_paper(&self) -> bool {
        !matches!(self, ReceiptKind::Loan(_))
    }
}

impl VzApp {
    /// Opens the receipt window.
    pub(crate) fn open_receipt_window(&mut self, kind: ReceiptKind, window: &mut Window, cx: &mut Context<Self>) {
        let title = match kind {
            ReceiptKind::Loan(_) => t("Loan receipt", "Recibo del préstamo"),
            _ => t("Payment receipt", "Recibo de pago"),
        };
        let app = cx.entity();
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = dialog.entrance(gpui_kit::component::dialog::DialogEntrance::FadeSlide);
            let p = palette(cx);
            let body = app.update(cx, |app, cx| app.receipt_window(&kind, window, cx));
            crate::ui::forms::sheet::frame_open(dialog, title, 480., &p).child(body)
        });
    }

    fn receipt_facts(&self, kind: &ReceiptKind) -> Option<Facts> {
        match kind {
            ReceiptKind::Payment(id) => receipt::payment_facts(&self.snap, *id),
            ReceiptKind::Loan(id) => receipt::loan_facts(&self.snap, *id),
            ReceiptKind::Pending(lines) => receipt::pending_facts(&self.snap, lines),
        }
    }

    fn receipt_window(&mut self, kind: &ReceiptKind, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let Some(facts) = self.receipt_facts(kind) else {
            return div()
                .typeset(text::BODY)
                .text_color(p.muted)
                .child(t("This receipt is no longer in the books.", "Este recibo ya no está en los libros."))
                .into_any_element();
        };
        let s = &self.snap.settings;
        let line = |label: &str, value: String| {
            h_flex()
                .justify_between()
                .gap(px(space::L))
                .child(div().typeset(text::BODY).text_color(p.muted).child(label.to_string()))
                .child(div().typeset(text::BODY_STRONG).text_color(p.text).font_features(tabular()).child(value))
        };
        let status = match kind {
            ReceiptKind::Pending(_) => Some((t("Pending confirmation", "Pendiente de confirmación"), p.muted)),
            _ if facts.cancelled => Some((t("Cancelled", "Anulado"), p.negative)),
            _ => None,
        };
        let paper = s.receipt_paper;
        let hint = match (kind.on_paper(), paper) {
            (false, _) => t("Loan receipts are Letter pages.", "Los recibos de préstamo son páginas carta."),
            (true, Paper::Letter) => t(
                "Print opens the browser's print window. Save PDF makes a PDF file.",
                "Imprimir abre la ventana de impresión del navegador. Guardar PDF crea un archivo PDF.",
            ),
            (true, _) => t(
                "Rolls print the next payment. Save PDF makes a Letter page.",
                "En rollo sale el próximo pago. Guardar PDF hace una página carta.",
            ),
        };
        let paper_opts: Vec<(Paper, &str)> = Paper::ALL.iter().map(|p| (*p, p.label())).collect();
        v_flex()
            .gap(px(space::L))
            .pt(px(space::M))
            .child(
                v_flex()
                    .gap(px(2.))
                    .child(div().typeset(text::FIGURE).text_color(p.text).font_features(tabular()).child(s.money().format(facts.amount)))
                    .when_some(status, |d, (word, color)| d.child(div().typeset(text::LABEL).text_color(color).child(word))),
            )
            .child(
                v_flex()
                    .gap(px(space::S))
                    .child(line(t("Client", "Cliente"), facts.client.clone()))
                    .child(line(t("Date", "Fecha"), s.date_style.format(facts.on)))
                    .child(line(t("Receipt No.", "Recibo No."), facts.number.clone()))
                    .child(line(t("Loan", "Préstamo"), facts.reference.clone())),
            )
            .when(kind.on_paper(), |d| {
                d.child(
                    v_flex()
                        .gap(px(space::S))
                        .child(div().typeset(text::LABEL).text_color(p.muted).child(t("This PC's paper", "Papel de esta PC")))
                        .child(Segmented::pick("receipt-paper", paper_opts.iter().copied(), paper, cx, |app, v, w, cx| {
                            app.update_settings(|s| s.receipt_paper = v, w, cx)
                        })),
                )
            })
            .child(div().typeset(text::CAPTION).text_color(p.muted).child(hint))
            .child(self.receipt_buttons(kind, cx))
            .into_any_element()
    }

    fn receipt_buttons(&self, kind: &ReceiptKind, cx: &mut Context<Self>) -> Div {
        let whatsapp = match kind {
            ReceiptKind::Payment(id) => self.receipt_on_whatsapp(*id),
            _ => None,
        };
        let (pdf_kind, print_kind) = (kind.clone(), kind.clone());
        h_flex()
            .justify_end()
            .flex_wrap()
            .gap(px(space::S))
            .when_some(whatsapp, |d, id| {
                d.child(
                    Button::new("receipt-wa")
                        .size(ButtonSize::Large)
                        .prefix(img(crate::ui::pictures::whatsapp()).size(px(16.)))
                        .label(t("WhatsApp", "WhatsApp"))
                        .tooltip(t("Send the receipt on WhatsApp", "Enviar el recibo por WhatsApp"))
                        .on_click(cx.listener(move |this, _, w, cx| this.send_receipt(id, w, cx))),
                )
            })
            .child(
                Button::new("receipt-pdf")
                    .size(ButtonSize::Large)
                    .icon(IconName::FileText)
                    .label(t("Save PDF", "Guardar PDF"))
                    .loading(self.receipt_pdf_busy)
                    .on_click(cx.listener(move |this, _, w, cx| this.save_receipt_pdf(pdf_kind.clone(), w, cx))),
            )
            .child(
                Button::new("receipt-print")
                    .primary()
                    .size(ButtonSize::Large)
                    .icon(IconName::Printer)
                    .label(t("Print", "Imprimir"))
                    .on_click(cx.listener(move |this, _, w, cx| this.print_receipt(&print_kind, w, cx))),
            )
    }

    /// The payment whose receipt may go out on WhatsApp: it stands, this
    /// person may record payments and its client has a number.
    fn receipt_on_whatsapp(&self, payment_id: i64) -> Option<i64> {
        let pay = self.snap.payment(payment_id).filter(|p| !p.is_reversed())?;
        let client_id = self.snap.loan(pay.loan_id)?.client_id;
        (self.can(Need::PaymentsRecord) && self.wa_phone(client_id).is_some()).then_some(payment_id)
    }

    /// Writes the receipt on this PC's paper and opens it in the browser,
    /// which shows the print window.
    pub(crate) fn print_receipt(&mut self, kind: &ReceiptKind, window: &mut Window, cx: &mut Context<Self>) {
        let written = match kind {
            ReceiptKind::Payment(id) => self.store.write_receipt(*id),
            ReceiptKind::Loan(id) => self.store.write_loan_receipt(*id),
            ReceiptKind::Pending(lines) => self.store.write_pending_receipt(lines),
        };
        match written {
            Ok(path) => self.open_path(path, false, window, cx),
            Err(e) => self.notify_error(tr!("Could not create the receipt: {e:#}", "No se pudo crear el recibo: {e:#}"), window, cx),
        }
    }

    /// The receipt as a Letter page, whatever this PC prints on.
    fn letter_page(&self, kind: &ReceiptKind) -> Option<String> {
        let mut snap = (*self.snap).clone();
        snap.settings.receipt_paper = Paper::Letter;
        match kind {
            ReceiptKind::Payment(id) => receipt::data(&snap, *id).map(|d| receipt::render(&d, &snap)),
            ReceiptKind::Loan(id) => receipt::loan_data(&snap, *id).map(|d| receipt::render_loan(&d, &snap)),
            ReceiptKind::Pending(lines) => receipt::render_pending(lines, &snap),
        }
    }

    /// Asks where to save the PDF, then has Edge make it.
    fn save_receipt_pdf(&mut self, kind: ReceiptKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.receipt_pdf_busy {
            return;
        }
        let (Some(page), Some(facts)) = (self.letter_page(&kind), self.receipt_facts(&kind)) else { return };
        if !self.begin_file_dialog("receipt PDF", window, cx) {
            return;
        }
        let dir = self.receipt_pdf_dir.clone().or_else(dirs::document_dir).unwrap_or_else(|| self.store.receipts_dir());
        let _ = std::fs::create_dir_all(&dir);
        let rx = cx.prompt_for_new_path(&dir, Some(&format!("{}.pdf", facts.file_name)));
        cx.spawn_in(window, async move |this, cx| {
            let result = rx.await;
            let _ = this.update_in(cx, |app, window, cx| match app.end_file_dialog("receipt PDF", result) {
                Ok(Some(path)) => app.make_receipt_pdf(page, with_pdf_extension(path), facts.file_name, window, cx),
                Ok(None) => {}
                Err(why) => app.pdf_fallback(&page, &facts.file_name, &why, window, cx),
            });
        })
        .detach();
    }

    fn make_receipt_pdf(&mut self, page: String, out: PathBuf, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.receipt_pdf_busy = true;
        self.receipt_pdf_dir = out.parent().map(std::path::Path::to_path_buf);
        cx.notify();
        let (work, profile) = self.store.pdf_folders();
        let job = {
            let (page, out) = (page.clone(), out.clone());
            cx.background_executor().spawn(async move { crate::services::edge_pdf::save(&page, &work, &profile, &out) })
        };
        cx.spawn_in(window, async move |this, cx| {
            let made = job.await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.receipt_pdf_busy = false;
                cx.notify();
                match made {
                    Ok(()) => app.pdf_saved(out, window, cx),
                    Err(e) => {
                        log::warn!("Save PDF through Edge failed: {e:#}");
                        app.pdf_fallback(&page, &name, &format!("{e:#}"), window, cx);
                    }
                }
            });
        })
        .detach();
    }

    fn pdf_saved(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let file = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let app = cx.entity().downgrade();
        self.notify_with_action(
            tr!("Saved {file}", "Se guardó {file}"),
            t("Show in folder", "Mostrar en la carpeta"),
            move |window, cx| {
                let _ = app.update(cx, |app, cx| app.open_path(path.clone(), true, window, cx));
            },
            window,
            cx,
        );
    }

    /// Edge couldn't make the PDF: the Letter page opens in the browser's
    /// print window, where Microsoft Print to PDF saves it.
    fn pdf_fallback(&mut self, page: &str, name: &str, why: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.notify_error(
            tr!(
                "The PDF couldn't be made here ({why}). In the print window, choose “Microsoft Print to PDF”.",
                "No se pudo crear el PDF aquí ({why}). En la ventana de impresión, elige “Microsoft Print to PDF”."
            ),
            window,
            cx,
        );
        let path = self.store.receipts_dir().join(format!("{name}.html"));
        let written = std::fs::create_dir_all(self.store.receipts_dir()).and_then(|()| std::fs::write(&path, page));
        match written {
            Ok(()) => self.open_path(path, false, window, cx),
            Err(e) => log::warn!("could not write the receipt page: {e}"),
        }
    }
}

/// The Save window's path with ".pdf" at its end.
fn with_pdf_extension(path: PathBuf) -> PathBuf {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
        return path;
    }
    let mut name = path.into_os_string();
    name.push(".pdf");
    name.into()
}

#[cfg(test)]
mod tests {
    use ::gpui;
    use core::prelude::v1::test;

    use super::*;
    use crate::database::repositories::clients::ClientInput;
    use crate::domain::loans::{Frequency, LoanTerms};
    use crate::domain::money::Rate;
    use crate::domain::portfolio::CapitalKind;
    use crate::services::Store;
    use crate::ui::forms::test_app;

    /// The window opens on a payment, a loan and a payment no longer there,
    /// and opening it prints nothing (no file is written).
    #[gpui::test]
    fn the_receipt_window_opens_without_printing(cx: &mut TestAppContext) {
        let day = chrono::NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
        let mut store = Store::in_memory();
        let cid = store
            .create_client(&ClientInput { full_name: "Marta Quiroga".into(), phone: "809-555-0101".into(), ..Default::default() })
            .unwrap();
        store.add_capital(CapitalKind::Contribution, 2_000_000, day, "", day).unwrap();
        let terms = LoanTerms::interest_only(100_000, Rate(100_000), Frequency::Monthly, day);
        let lid = store.create_loan(cid, &terms, "", day).unwrap();
        let pid = store.record_payment(lid, 10_000, 0, day, "", day).unwrap();
        let receipts = store.receipts_dir();
        let (app, cx) = test_app(cx, store);
        for kind in [ReceiptKind::Payment(pid), ReceiptKind::Loan(lid), ReceiptKind::Payment(pid + 99)] {
            cx.update(|window, cx| app.update(cx, |a, cx| a.open_receipt_window(kind, window, cx)));
            cx.run_until_parked();
            assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
            cx.update(|window, cx| window.close_dialog(cx));
        }
        assert!(!receipts.exists() || std::fs::read_dir(&receipts).unwrap().next().is_none(), "nothing was written");
    }

    #[test]
    fn a_saved_pdf_always_ends_in_pdf() {
        assert_eq!(
            with_pdf_extension(PathBuf::from(r"C:\Docs\Recibo 000024 · PA-0100-01.pdf")),
            PathBuf::from(r"C:\Docs\Recibo 000024 · PA-0100-01.pdf")
        );
        assert_eq!(with_pdf_extension(PathBuf::from(r"C:\Docs\Recibo 000024")), PathBuf::from(r"C:\Docs\Recibo 000024.pdf"));
        assert_eq!(with_pdf_extension(PathBuf::from(r"C:\Docs\a.b")), PathBuf::from(r"C:\Docs\a.b.pdf"));
    }

    #[test]
    fn only_a_loan_receipt_has_no_paper_choice() {
        assert!(ReceiptKind::Payment(1).on_paper());
        assert!(!ReceiptKind::Loan(1).on_paper());
    }
}
