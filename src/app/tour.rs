//! The welcome tour and Help (2026-11-10, the owner's spec; the web's
//! src/ui/tour.tsx and src/screens/help.tsx). The tour is offered once to
//! someone who hasn't finished or skipped it, on the Overview after the
//! splash; finished or skipped it stays away (kept with the account, so the
//! web app knows too), and the account panel and Settings replay it.
//! Leaving the Overview (a keyboard shortcut; the quick look takes the
//! clicks) pauses it behind a "Resume tour" pill.

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::{WindowExt as _, v_flex};
use gpui_kit::*;

use super::{Route, VzApp};
use crate::i18n::t;
use crate::sync::wire::Role;
use crate::ui::kit::{Tour, TourFinish, TourPart, TourStep, TourWelcome};
use crate::ui::theme::{Typeset as _, palette, text};

/// Bumped when the tour gains steps worth showing again (the web's).
const TOUR_VERSION: u32 = 1;

impl VzApp {
    /// The tour for this person's role, from the welcome to the finish.
    fn tour_steps(&self) -> Vec<TourStep> {
        let welcome = TourStep {
            targets: &[],
            title: t("Welcome to Acervus", "Bienvenido a Acervus"),
            text: t(
                "A one-minute tour of the essentials. You can skip it now and replay it any time from your account menu.",
                "Un recorrido de un minuto por lo esencial. Puedes saltarlo ahora y repetirlo cuando quieras desde el menú de tu cuenta.",
            ),
            group: None,
        };
        // The quick look's parts (the web's groups, P1-10a).
        let numbers = Some(t("Your numbers", "Tus cifras"));
        let doing = Some(t("Doing things", "Hacer cosas"));
        let finding = Some(t("Finding things", "Encontrar cosas"));
        let work = Some(t("Your work", "Tu trabajo"));
        let after = Some(t("After you collect", "Después de cobrar"));
        let finish = TourStep {
            targets: &[],
            title: t("You're ready", "Todo listo"),
            text: t(
                "That's the essentials. Start with the first steps on your Overview, and find this tour again in your account menu.",
                "Eso es lo esencial. Empieza con los primeros pasos de tu Resumen, y encuentra este recorrido de nuevo en el menú de tu cuenta.",
            ),
            group: None,
        };
        let search = TourStep {
            targets: &["right"],
            title: t("Search and your account", "Buscar y tu cuenta"),
            text: t(
                "Find anyone by name, phone or loan number. Settings, Help and this tour are in your account menu.",
                "Encuentra a cualquiera por nombre, teléfono o número de préstamo. Ajustes, Ayuda y este recorrido están en el menú de tu cuenta.",
            ),
            group: finding,
        };
        match self.role() {
            Some(Role::Collector) => vec![
                welcome,
                TourStep {
                    targets: &["nav-clients"],
                    title: t("Your clients", "Tus clientes"),
                    text: t(
                        "The people assigned to you, with their loans and what each one owes.",
                        "Las personas asignadas a ti, con sus préstamos y lo que debe cada una.",
                    ),
                    group: work,
                },
                TourStep {
                    targets: &["add"],
                    title: t("Record a payment", "Registrar un pago"),
                    text: t(
                        "Press + whenever a client pays you. Choose the loan, type the amount, done.",
                        "Presiona + cada vez que un cliente te pague. Elige el préstamo, escribe el monto y listo.",
                    ),
                    group: work,
                },
                TourStep {
                    targets: &[],
                    title: t("Pending confirmation", "Pendiente de confirmación"),
                    text: t(
                        "What you collect counts once the office confirms the money reached them. Until then the client's receipt says \u{201c}Pending confirmation\u{201d}.",
                        "Lo que cobras cuenta cuando la oficina confirma que el dinero le llegó. Hasta entonces el recibo del cliente dice \u{201c}Pendiente de confirmación\u{201d}.",
                    ),
                    group: after,
                },
                TourStep {
                    targets: &["nav-payments"],
                    title: t("Receipts and reminders", "Recibos y recordatorios"),
                    text: t(
                        "Send a receipt or a reminder on WhatsApp from any payment or loan.",
                        "Envía un recibo o un recordatorio por WhatsApp desde cualquier pago o préstamo.",
                    ),
                    group: after,
                },
                search,
                finish,
            ],
            Some(Role::Accountant) => vec![
                welcome,
                TourStep {
                    targets: &["figures"],
                    title: t("The business at a glance", "El negocio de un vistazo"),
                    text: t(
                        "What the business has, what is lent out and what is late.",
                        "Lo que tiene el negocio, lo prestado y lo atrasado.",
                    ),
                    group: numbers,
                },
                TourStep {
                    targets: &["nav-portfolio"],
                    title: t("Portfolio", "Portafolio"),
                    text: t(
                        "How the money has grown, month by month, and where it is now.",
                        "Cómo ha crecido el dinero, mes a mes, y dónde está ahora.",
                    ),
                    group: numbers,
                },
                search,
                finish,
            ],
            _ => vec![
                welcome,
                TourStep {
                    targets: &["figures"],
                    title: t("Your business at a glance", "Tu negocio de un vistazo"),
                    text: t(
                        "What you have, what is lent out and what is late. On a computer, point at a figure's name for what it means.",
                        "Lo que tienes, lo prestado y lo atrasado. En una computadora, señala el nombre de una cifra para ver qué significa.",
                    ),
                    group: numbers,
                },
                TourStep {
                    targets: &["today"],
                    title: t("Needs attention today", "Requiere atención hoy"),
                    text: t(
                        "What to deal with today: the late loans, the longest overdue first.",
                        "Lo que hay que atender hoy: los préstamos atrasados, el más atrasado primero.",
                    ),
                    group: numbers,
                },
                TourStep {
                    targets: &["add"],
                    title: t("Add from anywhere", "Agrega desde cualquier lugar"),
                    text: t(
                        "The + button: a client, a loan, a payment, money in or out.",
                        "El botón +: un cliente, un préstamo, un pago, entradas o salidas de dinero.",
                    ),
                    group: doing,
                },
                TourStep {
                    targets: &["nav-clients"],
                    title: t("Clients and loans", "Clientes y préstamos"),
                    text: t(
                        "Each client has their loans; each loan its installments, payments and receipts.",
                        "Cada cliente tiene sus préstamos; cada préstamo sus cuotas, pagos y recibos.",
                    ),
                    group: doing,
                },
                TourStep {
                    targets: &["nav-payments"],
                    title: t("Payments and WhatsApp", "Pagos y WhatsApp"),
                    text: t(
                        "Record a payment in seconds, then send the receipt or a reminder on WhatsApp.",
                        "Registra un pago en segundos y luego envía el recibo o un recordatorio por WhatsApp.",
                    ),
                    group: doing,
                },
                search,
                finish,
            ],
        }
    }

    /// Starts the tour at its welcome, on the Overview.
    pub(crate) fn start_tour(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.route != Route::Overview {
            self.navigate(Route::Overview, window, cx);
        }
        self.tour_at = Some(0);
        self.tour_settle = 2;
        self.tour_back = false;
        cx.notify();
    }

    /// A new owner's welcome and last card while the setup waits (P1-10b,
    /// the web's `welcomeSetup`/`finishSetup`): the two parts ahead, then
    /// "On to the setup".
    fn tour_setup_cards(&self) -> (Option<TourWelcome>, Option<TourFinish>) {
        if !self.setup_waits() {
            return (None, None);
        }
        let name = self.profile.name.clone();
        let first = name.split_whitespace().next().unwrap_or_default().to_string();
        let business = self.business_name();
        let title = if first.is_empty() {
            t("Welcome to Acervus", "Bienvenido a Acervus").into()
        } else {
            crate::tr!("Welcome, {first}", "Bienvenido, {first}").into()
        };
        let text = if business.is_empty() || business == crate::APP_NAME {
            t("Two parts, about three minutes in all.", "Dos partes, unos tres minutos en total.").into()
        } else {
            crate::tr!(
                "Let's get {business} ready. Two parts, about three minutes in all.",
                "Preparemos {business}. Dos partes, unos tres minutos en total."
            )
            .into()
        };
        let parts = vec![
            TourPart {
                title: t("A quick look", "Un vistazo rápido"),
                note: t("Where things are · 1 minute", "Dónde está cada cosa · 1 minuto"),
                must: false,
            },
            TourPart {
                title: t("Set up your book", "Prepara tu cartera"),
                note: t("Capital, a client and the first loan · 3 steps", "Capital, un cliente y el primer préstamo · 3 pasos"),
                must: true,
            },
        ];
        let welcome = TourWelcome { title, text, parts, skip: t("Skip to the setup", "Ir a la configuración") };
        let finish = TourFinish {
            title: t("Now, set up your book", "Ahora, prepara tu cartera"),
            text: t(
                "Three steps: your starting capital, a client and the first loan. Every figure starts from them.",
                "Tres pasos: tu capital inicial, un cliente y el primer préstamo. Cada cifra parte de ellos.",
            ),
            button: t("On to the setup", "A la configuración"),
        };
        (Some(welcome), Some(finish))
    }

    /// Finished or skipped: kept here and with the account. While the setup
    /// waits, it comes forward next (the web's `close`).
    pub(crate) fn end_tour(&mut self, done: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.tour_at = None;
        if self.setup_waits() {
            self.bring_setup_forward();
        }
        let value = format!("{}:{TOUR_VERSION}", if done { "done" } else { "skipped" });
        self.update_settings(|s| s.tour = value.clone(), window, cx);
        self.send_prefs(None, None, Some(value));
        cx.notify();
    }

    /// The tour over the screen while it runs (or its "Resume tour" pill),
    /// and the first offer.
    pub(crate) fn render_tour(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.tour_targets.next_frame();
        // Offered once: someone signed in who hasn't finished or skipped it,
        // on the Overview once the splash has opened.
        if self.tour_at.is_none()
            && !self.tour_offered
            && self.prefs_known
            && self.settings().tour.is_empty()
            && self.route == Route::Overview
            && !self.motion.covering
        {
            self.tour_offered = true;
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(1400)).await;
                let _ = this.update(cx, |app, cx| {
                    if app.tour_at.is_none() && app.settings().tour.is_empty() {
                        app.tour_at = Some(0);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        let at = self.tour_at?;
        let p = palette(cx);
        if self.route != Route::Overview {
            // Back on the Overview, its marks are read a frame later.
            self.tour_settle = 2;
            return Some(
                div()
                    .absolute()
                    .left(px(24.))
                    .bottom(px(24.))
                    .child(
                        div()
                            .id("tour-resume")
                            .px(px(16.))
                            .py(px(10.))
                            .rounded_full()
                            .bg(p.text)
                            .text_color(p.surface)
                            .typeset(text::LABEL)
                            .cursor_pointer()
                            .occlude()
                            .child(t("Resume tour", "Seguir el recorrido"))
                            .on_click(cx.listener(|this, _, w, cx| this.navigate(Route::Overview, w, cx))),
                    )
                    .into_any_element(),
            );
        }
        // Each frame while it runs, so the ring follows what it points at.
        window.request_animation_frame();
        let settled = self.tour_settle == 0;
        self.tour_settle = self.tour_settle.saturating_sub(1);
        // A new step draws its line again.
        let since = match self.tour_shown {
            Some((shown, when)) if shown == at => when.elapsed(),
            _ => {
                self.tour_shown = Some((at, std::time::Instant::now()));
                Duration::ZERO
            }
        };
        let (welcome, finish_as) = self.tour_setup_cards();
        let me = cx.entity().downgrade();
        let (skip, finish) = (me.clone(), me.clone());
        Some(
            Tour::new(
                Rc::new(self.tour_steps()),
                at,
                self.tour_targets.clone(),
                move |n, _, cx| {
                    let _ = me.update(cx, |app, cx| {
                        // Back: a step with nothing to point at is skipped
                        // backwards too, never bounced forward again.
                        app.tour_back = app.tour_at.is_some_and(|a| n < a);
                        app.tour_at = Some(n);
                        cx.notify();
                    });
                },
                Rc::new(move |w, cx| {
                    let _ = skip.update(cx, |app, cx| app.end_tour(false, w, cx));
                }),
                Rc::new(move |w, cx| {
                    let _ = finish.update(cx, |app, cx| app.end_tour(true, w, cx));
                }),
            )
            .settled(settled)
            .backward(self.tour_back)
            .since(since)
            .welcome_as(welcome)
            .finish_as(finish_as)
            .into_any_element(),
        )
    }

    /// Help: how Acervus works, in plain words (usability item 13), in the
    /// web's look (screens/help.tsx, clean.css `.help-*`): the three loan
    /// types with an example each, the six cards, payments, late fees and
    /// receipts, and words you'll see, each in its own card, in a wide sheet.
    pub(crate) fn open_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::domain::loans::Method;
        use crate::ui::forms::sheet;
        let money = self.settings().money();
        let m = move |c: i64| money.format(c);
        let me = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let p = palette(cx);
            let ten = m(1_000_000);
            let (a, b, c, d) = (m(350_000), m(325_000), m(300_000), m(275_000));
            let (i, pay, next) = (m(100_000), m(600_000), m(50_000));
            let types = [
                (
                    t("Declining balance", "Saldo decreciente"),
                    Method::Declining,
                    crate::tr!(
                        "Example: {ten} at 10% a month in 4 months is {a}, then {b}, {c} and {d}.",
                        "Ejemplo: {ten} al 10% mensual en 4 meses es {a}, luego {b}, {c} y {d}."
                    ),
                ),
                (
                    t("Flat interest", "Interés fijo"),
                    Method::Flat,
                    crate::tr!("Example: {ten} at 10% a month in 4 months is {a} each month.", "Ejemplo: {ten} al 10% mensual en 4 meses es {a} cada mes."),
                ),
                (
                    t("Interest only", "Solo interés"),
                    Method::InterestOnly,
                    crate::tr!(
                        "Example: {ten} at 10% a month is {i} of interest a month; paying {pay} one month leaves the next interest at {next}.",
                        "Ejemplo: {ten} al 10% mensual son {i} de interés al mes; si un mes paga {pay}, el próximo interés queda en {next}."
                    ),
                ),
            ];
            let loan_types = help_card(&p, t("The three loan types", "Los tres tipos de préstamo")).children(types.into_iter().map(|(name, method, example)| {
                help_section(&p, name).child(
                    div()
                        .typeset(text::BODY)
                        .text_color(p.muted)
                        .child(gpui_kit::StyledText::new(format!("{} {}", method.suits(), method.explanation())).with_highlights([(
                            0..method.suits().len(),
                            HighlightStyle { color: Some(p.text), font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() },
                        )])),
                )
                .child(
                    div()
                        .mt(px(6.))
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(10.))
                        .bg(p.hover)
                        .typeset(text::BODY)
                        .font_features(crate::ui::theme::tabular())
                        .text_color(p.text)
                        .child(example),
                )
            }));
            let cards = [
                ("portfolio", t("Total portfolio value", "Valor total de la cartera")),
                ("capital", t("Available capital", "Capital disponible")),
                ("lent", t("Capital lent out", "Capital prestado")),
                ("interest", t("Available interest", "Interés disponible")),
                ("earned", t("Interest earned", "Interés cobrado")),
                ("overdue", t("Overdue amount", "Monto atrasado")),
            ];
            let six = help_card(&p, t("The six cards on the Overview", "Las seis tarjetas del Resumen"))
                .child(help_terms(&p, cards.iter().map(|(k, name)| (*name, crate::ui::screens::overview::six_hint(k))).collect()));
            let payments = help_card(&p, t("Payments, late fees and receipts", "Pagos, mora y recibos"))
                .child(help_section(&p, t("Recording a payment", "Registrar un pago")).child(help_text(&p, t(
                    "A payment goes to the oldest installment first: its late fee, then its interest, then its capital. The form says in plain words what the amount pays before you save, and Undo takes it back for a few seconds after.",
                    "Un pago va primero a la cuota más antigua: su mora, luego su interés y luego su capital. El formulario dice en palabras sencillas qué cubre el monto antes de guardar, y Deshacer lo revierte durante unos segundos después.",
                ))))
                .child(help_section(&p, t("Late fees", "Mora")).child(help_text(&p, t(
                    "On installment loans, the day after a due date the part of that installment still unpaid gets the loan's late fee, once. It can be waived on the loan's page. Interest-only loans have no automatic late fee; you can add a charge to a payment.",
                    "En préstamos a cuotas, el día después de un vencimiento, la parte sin pagar de esa cuota recibe la mora del préstamo, una vez. Se puede perdonar en la página del préstamo. Los préstamos de solo interés no tienen mora automática; puedes agregar un cargo a un pago.",
                ))))
                .child(help_section(&p, t("Receipts", "Recibos")).child(help_text(&p, t(
                    "Each business picks its payment receipt in Settings: the full schedule, or the next payment on one short page. On a receipt printer's roll (58, 80 or 112 mm), chosen in Settings › Receipts, the short one always prints.",
                    "Cada negocio elige su recibo de pago en Ajustes: el calendario completo, o el próximo pago en una página corta. En el rollo de una impresora de recibos (58, 80 o 112 mm), elegido en Ajustes › Recibos, siempre sale el corto.",
                ))))
                .child(help_section(&p, t("WhatsApp", "WhatsApp")).child(help_text(&p, t(
                    "Remind opens WhatsApp with today's reminder written (the day before a due date, on the day, or once late); a receipt button sends the receipt as text. You press Send in WhatsApp, from your own number.",
                    "Recordar abre WhatsApp con el recordatorio de hoy escrito (el día antes del vencimiento, el día, o cuando está atrasado); el botón de recibo envía el recibo como texto. Tú presionas Enviar en WhatsApp, desde tu propio número.",
                ))));
            let words = help_card(&p, t("Words you'll see", "Palabras que verás")).child(help_terms(
                &p,
                vec![
                    (
                        t("Defaulted", "Incobrable"),
                        t(
                            "Marked as unlikely to be paid back: no more interest is charged. Reinstate it to record payments again.",
                            "Marcado como difícil de cobrar: ya no se cobra interés. Reactívalo para volver a registrar pagos.",
                        ),
                    ),
                    (
                        t("Restructured", "Reestructurado"),
                        t(
                            "Its terms were replaced on its status date: no new interest is charged on it after that.",
                            "Sus condiciones se reemplazaron en la fecha de su estado: desde entonces no se cobra interés nuevo.",
                        ),
                    ),
                    (
                        t("Pending confirmation", "Pendiente de confirmación"),
                        t(
                            "A payment a collector took that counts once the office confirms the money reached them.",
                            "Un pago que tomó un cobrador y que cuenta cuando la oficina confirma que el dinero le llegó.",
                        ),
                    ),
                ],
            ));
            let me = me.clone();
            let replay = crate::ui::kit::Button::new("help-tour")
                .primary()
                .size(crate::ui::kit::ButtonSize::Large)
                .label(t("Replay the tour", "Repetir el recorrido"))
                .on_click(move |_, w, cx| {
                    w.close_dialog(cx);
                    let _ = me.update(cx, |app, cx| app.start_tour(w, cx));
                });
            sheet::frame_wide(dialog.entrance(gpui_kit::component::dialog::DialogEntrance::FadeSlide), t("How Acervus works", "Cómo funciona Acervus"), sheet::WIDE, &p)
                .pb(px(16.))
                .child(
                    v_flex()
                        .id("help-body")
                        .max_h(px(620.))
                        .overflow_y_scroll()
                        .pt(px(8.))
                        .gap(px(14.))
                        .child(
                            gpui_kit::component::h_flex()
                                .gap(px(12.))
                                .child(div().flex_1().typeset(text::BODY).text_color(p.muted).child(t("The essentials, in plain words.", "Lo esencial, en palabras sencillas.")))
                                .child(replay),
                        )
                        .child(loan_types)
                        .child(six)
                        .child(payments)
                        .child(words),
                )
        });
    }
}

/// A Help card (`.card` in a sheet): an edge, 16px corners, its title.
fn help_card(p: &crate::ui::theme::Palette, title: &str) -> Div {
    v_flex()
        .gap(px(16.))
        .px(px(20.))
        .pt(px(16.))
        .pb(px(18.))
        .rounded(px(16.))
        .border_1()
        .border_color(p.border)
        .child(div().typeset(text::HEADING).text_color(p.text).child(title.to_string()))
}

/// One part of a card (`.help-list section`): its 15px heading.
fn help_section(p: &crate::ui::theme::Palette, title: &str) -> Div {
    v_flex()
        .gap(px(4.))
        .child(div().text_size(px(15.)).line_height(px(22.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(title.to_string()))
}

/// A section's words, muted at the web's 14/21.
fn help_text(p: &crate::ui::theme::Palette, words: &str) -> Div {
    div().text_size(px(14.)).line_height(px(21.)).text_color(p.muted).child(words.to_string())
}

/// Terms and what they mean in two columns (`.help-terms`).
fn help_terms(p: &crate::ui::theme::Palette, terms: Vec<(&str, &str)>) -> Div {
    div().grid().grid_cols(2).gap_x(px(16.)).gap_y(px(12.)).children(terms.into_iter().map(|(term, means)| {
        v_flex()
            .min_w_0()
            .child(
                div().text_size(px(14.)).line_height(px(22.)).font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(term.to_string()),
            )
            .child(div().text_size(px(13.5)).line_height(px(20.)).text_color(p.muted).child(means.to_string()))
    }))
}
