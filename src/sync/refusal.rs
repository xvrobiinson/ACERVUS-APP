//! Why the cloud refused a change, as a sentence. The cloud answers with a
//! code and figures (`convex/lib/errors.ts` in the PWA repo); the wording
//! follows the PWA's `src/lib/errors.ts` so both apps say the same thing.

use serde_json::Value;

use crate::i18n::t;
use crate::services::settings::Settings;
use crate::sync::outbox::Outcome;
use crate::tr;

/// A log line's worth of a refusal: the code only. The reply can carry
/// amounts and names, which never go in the log.
pub fn code_only(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Refused(e) => format!("refused: {}", e["code"].as_str().unwrap_or("no code")),
        Outcome::Accepted(_) => "accepted".into(),
        Outcome::NoAnswer => "no answer".into(),
        Outcome::NotSent => "not sent".into(),
    }
}

/// How many figures an `import_mismatch` refusal says differ. The figures
/// themselves are money, so they never go in the log.
pub fn differences_count(e: &Value) -> usize {
    match &e["differences"] {
        Value::Array(a) => a.len(),
        Value::Object(o) => o.len(),
        Value::Null => 0,
        _ => 1,
    }
}

pub fn describe(e: &Value, s: &Settings) -> String {
    let money = |k: &str| s.money().format(e[k].as_i64().unwrap_or(0));
    let day = |k: &str| {
        e[k].as_str()
            .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
            .map(|d| s.date_style.format(d))
            .unwrap_or_default()
    };
    let reason = e["reason"].as_str().unwrap_or_default();
    let text = match e["code"].as_str().unwrap_or_default() {
        "unauthenticated" => t("Your session ended. Sign in again.", "Tu sesión terminó. Inicia sesión de nuevo."),
        "forbidden" => forbidden(),
        "not_found" => t("That record no longer exists.", "Ese registro ya no existe."),
        "invalid" => return invalid(e),
        "conflict" if reason == "restore_suspended" => t(
            "Restoring a backup into a cloud business isn't available yet, so nothing changed.",
            "Todavía no se puede restaurar una copia en un negocio en la nube, así que nada cambió.",
        ),
        "conflict" => t(
            "Someone changed this record while you were editing it. Review the current values and try again.",
            "Alguien cambió este registro mientras lo editabas. Revisa los valores actuales e inténtalo de nuevo.",
        ),
        "stale" if e["field"] == "acknowledged" => t(
            "The books changed after you reviewed this restore, so nothing changed. Review it again.",
            "Los registros cambiaron después de revisar esta restauración, así que nada cambió. Revísala de nuevo.",
        ),
        // The restore counter (Q7): the books were replaced after this was made.
        "stale" if reason == "restored" => restored(),
        // Recorded earlier (same id), then a restore removed it (`outbox::replaced_notice`).
        "stale" if reason == "replaced" => t(
            "This was recorded earlier, but a restore later removed it from the books. The cloud keeps it in its copy from before the restore. Nothing more will be sent.",
            "Esto se registró antes, pero una restauración lo quitó después de los registros. La nube lo guarda en su copia de antes de la restauración. No se enviará nada más.",
        ),
        "stale" => t(
            "The loan changed after this payment was entered (another payment may have been recorded). Review the loan, then send it again or discard it.",
            "El préstamo cambió después de anotar este pago (quizá se registró otro pago). Revisa el préstamo y luego envíalo de nuevo o descártalo.",
        ),
        "insufficient_cash" => {
            let available = money("available");
            return tr!("Only {available} is available on that date.", "Solo hay {available} disponible en esa fecha.");
        }
        "cash_shortfall" => {
            let when = day("date");
            return tr!(
                "This would leave an account below zero on {when}, because the money was already lent, spent or withdrawn.",
                "Esto dejaría una cuenta por debajo de cero el {when}, porque el dinero ya se prestó, gastó o retiró."
            );
        }
        "payment" | "plan" => {
            let (amount, date) = (money("amount"), day("paidOn"));
            // Windows 0.17.2: why a split chosen in the web app doesn't fit.
            if e["code"] == "payment"
                && let Some(why) = chosen_split_problem(&e["error"], s)
            {
                return tr!(
                    "The payment of {amount} on {date} no longer fits: {why}",
                    "El pago de {amount} del {date} ya no cuadra: {why}"
                );
            }
            let when = date;
            return tr!(
                "The payment of {amount} on {when} no longer fits the loan. Review the loan's payments.",
                "El pago de {amount} del {when} ya no cuadra con el préstamo. Revisa los pagos del préstamo."
            );
        }
        "schedule" => t(
            "The installments don't add up to the loan. Review the schedule.",
            "Las cuotas no suman el préstamo. Revisa el plan de pagos.",
        ),
        "loan_closed" => t("This loan is closed", "Este préstamo está cerrado"),
        "sole_admin" => t(
            "You're the only admin of a business. Make someone else an admin or delete the business first.",
            "Eres el único administrador de un negocio. Haz administrador a otra persona o borra el negocio primero.",
        ),
        "last_admin" => t("A business needs at least one admin.", "Un negocio necesita al menos un administrador."),
        "already_member" => t("That person is already a member.", "Esa persona ya es miembro."),
        "already_decided" => t("Someone already confirmed or rejected this payment.", "Alguien ya confirmó o rechazó este pago."),
        "archived_client" => t("This client is archived. Restore the client first.", "Este cliente está archivado. Restáuralo primero."),
        "client_has_loans" => t(
            "This client has loans. Delete the loans, or move them to another client, first.",
            "Este cliente tiene préstamos. Primero elimínalos o pásalos a otro cliente.",
        ),
        "loan_not_active" => {
            t("Only active loans can be marked as defaulted", "Solo los préstamos activos pueden marcarse como incobrables")
        }
        "loan_not_defaulted" => t("Only defaulted loans can be reinstated", "Solo los préstamos incobrables pueden reactivarse"),
        "no_late_fee" => t("There is no late fee on that installment", "Esa cuota no tiene cargo por mora"),
        "nothing_to_adjust" => t("Nothing to adjust: the amounts already match.", "No hay nada que ajustar: los montos ya coinciden."),
        "rate_limited" => t("Too many attempts. Wait a while and try again.", "Demasiados intentos. Espera un rato e inténtalo de nuevo."),
        "unknown" => t(
            "The connection dropped before the cloud answered, so it's not known whether this was saved. Check the books, then send it again or discard it.",
            "La conexión se cortó antes de que la nube respondiera, así que no se sabe si se guardó. Revisa los registros y luego envíalo de nuevo o descártalo.",
        ),
        "server" => {
            let m = e["message"].as_str().unwrap_or_default();
            return tr!("The cloud couldn't save this: {m}", "La nube no pudo guardar esto: {m}");
        }
        _ => t(
            "The cloud refused this for a reason this version doesn't know, so nothing changed. Try again; if it keeps happening, update the app.",
            "La nube rechazó esto por un motivo que esta versión no conoce, así que nada cambió. Inténtalo de nuevo; si sigue pasando, actualiza la app.",
        ),
    };
    text.to_string()
}

/// The engine's reason (`error` of a `payment` refusal) when it is about a
/// split chosen in the web app; none for the reasons this version always knew.
fn chosen_split_problem(error: &Value, s: &Settings) -> Option<String> {
    use crate::domain::installments::Part;
    use crate::domain::ledger::PaymentError;
    let cents = |k: &str| error[k].as_i64().unwrap_or(0);
    let e = match error["code"].as_str()? {
        "split_mismatch" => PaymentError::SplitMismatch { allocated: cents("allocated"), amount: cents("amount") },
        "exceeds_part" => {
            let part = match error["part"].as_str()? {
                "interest" => Part::Interest,
                "principal" => Part::Principal,
                _ => Part::Fee,
            };
            PaymentError::ExceedsPart { part, owed: cents("owed") }
        }
        "chosen_split_method" => PaymentError::ChosenSplitMethod,
        "extra_too_large" => {
            let most = s.money().format(cents("most"));
            return Some(tr!(
                "Extra to capital can take at most {most} on this date. To pay the loan off, use Automatic.",
                "El abono a capital admite como máximo {most} en esta fecha. Para saldar el préstamo, usa Automático."
            ));
        }
        _ => return None,
    };
    Some(crate::services::chosen_split_problem(&e, &s.money()))
}

/// A change the person's role doesn't allow.
pub fn forbidden() -> &'static str {
    t("Your role doesn't allow this. Ask an admin.", "Tu rol no permite esto. Pídeselo a un administrador.")
}

/// The cloud's `not_linked`, also said before a restore is sent.
pub fn not_linked() -> &'static str {
    t(
        "This backup isn't linked to a cloud business, so it can't replace these books. Nothing changed.",
        "Esta copia no está vinculada a un negocio en la nube, así que no puede reemplazar estos registros. Nada cambió.",
    )
}

/// A restore preview found collector payments waiting (S6).
pub fn waiting_to_restore() -> String {
    waiting(&serde_json::json!({ "field": "book" }))
}

/// Books linked to a cloud business offered for a Move (Q15).
pub fn already_linked() -> &'static str {
    t(
        "These books are already linked to a cloud business, so they can't be moved again. Nothing was sent.",
        "Estos registros ya están vinculados a un negocio en la nube, así que no se pueden mover de nuevo. No se envió nada.",
    )
}

/// A backup file that can't be read or checked.
pub fn unreadable_backup(e: &anyhow::Error) -> String {
    crate::tr!("This file can't be restored: {e:#}", "Este archivo no se puede restaurar: {e:#}")
}

/// A backup from a cloud business offered for the PC's own books (Q17).
pub fn cloud_backup_here() -> &'static str {
    t(
        "This backup comes from a cloud business, so it can't replace the books on this PC. Nothing changed.",
        "Esta copia viene de un negocio en la nube, así que no puede reemplazar los registros de esta PC. Nada cambió.",
    )
}

/// The books were restored after this was made (`stale`, `restored`).
fn restored() -> &'static str {
    t(
        "The books were restored after this was entered. Check it against the restored books, then send it again or discard it.",
        "Los registros se restauraron después de anotar esto. Revísalo con los registros restaurados y luego envíalo de nuevo o descártalo.",
    )
}

fn invalid(e: &Value) -> String {
    // A restore counter the cloud never gave: sent again by a person, like a restore's refusal.
    if e["field"] == "seenEpoch" {
        return restored().to_string();
    }
    let text = match e["reason"].as_str().unwrap_or_default() {
        "required" => t("Fill in the required fields", "Completa los campos obligatorios"),
        "too_long" => t("That text is too long", "El texto es muy largo"),
        "one_line" => t("Write it on one line", "Escríbelo en una sola línea"),
        "future" => t("The date can't be in the future", "La fecha no puede ser futura"),
        "date" => t("Enter a valid date", "Escribe una fecha válida"),
        "email" => t("Enter a valid email address, or leave it empty", "Escribe un correo válido o déjalo vacío"),
        "phone" => t("Phone numbers may contain digits, spaces and + - ( )", "El teléfono solo puede tener números, espacios y + - ( )"),
        "positive" => t("Enter an amount greater than zero", "Escribe un monto mayor que cero"),
        "fee_too_large" => t("The fee is larger than the payment", "El cargo es mayor que el pago"),
        "automatic_late_fees" => {
            t("Late fees on installment loans are charged automatically", "En préstamos por cuotas los cargos por mora se calculan solos")
        }
        "before_start" => t("The date is before the loan started", "La fecha es anterior al inicio del préstamo"),
        "before_last_payment" => t("The date is before the latest payment", "La fecha es anterior al último pago"),
        "photo" => t("Use a JPEG, PNG or WebP picture under 4 MB", "Usa una foto JPEG, PNG o WebP de menos de 4 MB"),
        // `name` is the restore's (`confirmName`).
        "confirm_name" | "name" => t("Type the business name exactly as shown", "Escribe el nombre del negocio tal como aparece"),
        "logo" => t("Use a PNG, JPEG or WebP picture under 1 MB", "Usa una imagen PNG, JPEG o WebP de menos de 1 MB"),
        "collector_payment_waiting" => return waiting(e),
        // Windows 0.17.2: splits chosen in the web app (Extra to capital, By hand).
        "chosen_split" => crate::services::chosen_split_text(),
        "choices_off" => t(
            "This way of applying payments is turned off for now, so nothing changed.",
            "Esta forma de aplicar pagos está desactivada por ahora, así que nada cambió.",
        ),
        "collector_auto" => {
            t("Collectors record interest-only payments as Automatic", "Los cobradores registran los pagos de solo interés en automático")
        }
        "split_choice_mode" => t(
            "A payment's chosen split can't be read. Nothing was sent; contact Acervus support.",
            "No se puede leer el reparto elegido de un pago. No se envió nada; contacta al soporte de Acervus.",
        ),
        "too_large" => match e["operation"].as_str() {
            // A Move or a restore that wouldn't fit in one cloud step.
            Some("move") => t(
                "These books are too large to move to the cloud in one step, so nothing was moved. Contact Acervus support.",
                "Estos registros son demasiado grandes para pasarlos a la nube en un solo paso, así que no se pasó nada. Contacta al soporte de Acervus.",
            ),
            // A restore, the undo right after it, or reading the books for it.
            Some(_) => t(
                "This backup is too large to restore in one step, so nothing changed. Contact Acervus support.",
                "Esta copia es demasiado grande para restaurarla en un solo paso, así que nada cambió. Contacta al soporte de Acervus.",
            ),
            None => t("That value is too large", "Ese valor es demasiado grande"),
        },
        "update_required" => t(
            "This version of the app is too old for this. Update the app and try again.",
            "Esta versión de la app es muy vieja para esto. Actualiza la app e inténtalo de nuevo.",
        ),
        "not_linked" => not_linked(),
        "other_business" => t(
            "These books are linked to another cloud business, so nothing changed.",
            "Estos registros están vinculados a otro negocio en la nube, así que nada cambió.",
        ),
        _ => t("Check the values and try again", "Revisa los valores e inténtalo de nuevo"),
    };
    text.to_string()
}

/// The loan freeze: collector payments wait for confirmation, named by their
/// receipt numbers (the web's `waitingText`). A restore is held for the whole
/// book, not for one loan.
fn waiting(e: &Value) -> String {
    let nos: Vec<i64> = e["receiptNos"].as_array().map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
    let list = nos.iter().map(|n| format!("#{n}")).collect::<Vec<_>>().join(", ");
    let n = nos.len();
    if e["field"] == "book" {
        if n == 0 {
            return t(
                "Collector payments are waiting for confirmation. Confirm or reject them first, then restore.",
                "Hay cobros esperando confirmación. Confírmalos o recházalos primero y luego restaura.",
            )
            .to_string();
        }
        return tr!(
            "Collector payments are waiting for confirmation (receipt(s) {list}). Confirm or reject them first, then restore.",
            "Hay cobros esperando confirmación (recibo(s) {list}). Confírmalos o recházalos primero y luego restaura."
        );
    }
    match n {
        0 => t(
            "A collector payment on this loan is waiting for confirmation. Confirm or reject it first.",
            "Un cobro de este préstamo espera confirmación. Confírmalo o recházalo primero.",
        )
        .to_string(),
        1 => tr!(
            "A collector payment on this loan is waiting for confirmation (receipt {list}). Confirm or reject it first.",
            "Un cobro de este préstamo espera confirmación (recibo {list}). Confírmalo o recházalo primero."
        ),
        _ => tr!(
            "{n} collector payments on this loan are waiting for confirmation (receipts {list}). Confirm or reject them first.",
            "{n} cobros de este préstamo esperan confirmación (recibos {list}). Confírmalos o recházalos primero."
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_log_line_for_a_refusal_has_the_code_and_no_figures() {
        let e = json!({ "code": "insufficient_cash", "available": 123456, "name": "Maria Lopez" });
        assert_eq!(code_only(&Outcome::Refused(e)), "refused: insufficient_cash");
        assert_eq!(code_only(&Outcome::NoAnswer), "no answer");
    }

    #[test]
    fn differences_are_counted_never_shown() {
        let two = json!({ "code": "import_mismatch", "differences": [{ "field": "cash", "ours": 100 }, { "field": "x" }] });
        assert_eq!(differences_count(&two), 2);
        assert_eq!(differences_count(&json!({ "differences": { "cash": 1 } })), 1);
        assert_eq!(differences_count(&json!({ "code": "import_mismatch" })), 0);
    }

    #[test]
    fn codes_become_sentences() {
        let s = Settings::default();
        let conflict = describe(&json!({ "code": "conflict" }), &s);
        assert_ne!(conflict, describe(&json!({ "code": "invalid", "reason": "future" }), &s));
        assert!(describe(&json!({ "code": "insufficient_cash", "available": 150000 }), &s).contains("1,500.00"));
        assert!(describe(&json!({ "code": "server", "message": "boom" }), &s).ends_with("boom"));
        assert_eq!(describe(&json!({ "code": "something_new" }), &s), describe(&json!({}), &s));
    }

    // ----- W4: the contract's refusals and the loan freeze --------------------

    fn says(e: serde_json::Value) -> String {
        describe(&e, &Settings::default())
    }

    #[test]
    fn the_loan_freeze_names_the_collector_payments_that_wait() {
        let waiting = |nos: serde_json::Value| says(json!({ "code": "invalid", "reason": "collector_payment_waiting", "receiptNos": nos }));
        let check = says(json!({ "code": "invalid" }));
        let (none, one, two) = (waiting(json!([])), waiting(json!([12])), waiting(json!([12, 15])));
        for text in [&none, &one, &two] {
            assert_ne!(text, &check, "not \"check the values\"");
        }
        assert!(one.contains("#12"), "{one}");
        assert!(two.contains("#12, #15") && two.starts_with("2 "), "{two}");
        assert_eq!(waiting(json!(["x", 12, 1.5])), one, "only whole receipt numbers are named");
        assert_eq!(says(json!({ "code": "invalid", "reason": "collector_payment_waiting" })), none);
        // A restore is refused for the whole book, not for one loan.
        let book = says(json!({ "code": "invalid", "field": "book", "reason": "collector_payment_waiting", "receiptNos": [12] }));
        assert!(book.contains("#12") && book != one, "{book}");
    }

    #[test]
    fn too_large_says_what_couldnt_be_done_in_one_step() {
        let large =
            |op: &str| says(json!({ "code": "invalid", "field": "book", "reason": "too_large", "operation": op, "limit": "codeTime" }));
        let check = says(json!({ "code": "invalid" }));
        let (moving, restoring) = (large("move"), large("restore"));
        assert!(moving != check && restoring != check && moving != restoring);
        assert_eq!(large("undo"), restoring, "the undo right after a restore is part of it");
        assert_eq!(large("read"), restoring);
        assert_ne!(says(json!({ "code": "invalid", "reason": "too_large" })), check, "a value too large");
    }

    /// Windows 0.17.2: the cloud's refusals about splits chosen in the web app.
    #[test]
    fn payment_choices_have_their_own_sentences() {
        let check = says(json!({ "code": "invalid" }));
        let unknown = says(json!({ "code": "something_new" }));
        let generic = says(json!({ "code": "payment", "amount": 17500, "paidOn": "2026-12-02" }));
        let invalid = |reason: &str| says(json!({ "code": "invalid", "field": "instruction", "reason": reason }));
        let payment =
            |error: serde_json::Value| says(json!({ "code": "payment", "amount": 17500, "paidOn": "2026-12-02", "error": error }));
        let texts = [
            invalid("chosen_split"),
            invalid("choices_off"),
            invalid("collector_auto"),
            says(json!({ "code": "invalid", "field": "payment", "reason": "split_choice_mode" })),
            payment(json!({ "code": "split_mismatch", "allocated": 18000, "amount": 17500 })),
            payment(json!({ "code": "exceeds_part", "part": "interest", "owed": 5625 })),
            payment(json!({ "code": "extra_too_large", "most": 25000 })),
            payment(json!({ "code": "chosen_split_method" })),
        ];
        for text in &texts {
            assert!(text != &check && text != &unknown && text != &generic, "{text}");
        }
        let distinct: std::collections::HashSet<&String> = texts.iter().collect();
        assert_eq!(distinct.len(), texts.len(), "{texts:#?}");
        assert_eq!(texts[0], crate::services::chosen_split_text(), "the same words as this PC's own refusal");
        assert!(texts[4].contains("180.00") && texts[4].contains("175.00"), "{}", texts[4]);
        assert!(texts[5].contains("56.25") && texts[5].contains("interest"), "{}", texts[5]);
        assert!(texts[6].contains("250.00"), "{}", texts[6]);
        assert!(texts[7].contains("175.00"), "names the payment: {}", texts[7]);
        // A payment refusal for any other reason keeps its sentence.
        assert_eq!(payment(json!({ "code": "overpayment", "payoff": 100 })), generic);
    }

    #[test]
    fn each_restore_refusal_has_its_own_sentence() {
        let texts = [
            says(json!({ "code": "conflict", "reason": "restore_suspended" })),
            says(json!({ "code": "invalid", "field": "bookBusinessId", "reason": "not_linked" })),
            says(json!({ "code": "invalid", "field": "bookBusinessId", "reason": "other_business" })),
            says(json!({ "code": "stale", "field": "acknowledged" })),
            says(json!({ "code": "stale", "reason": "restored" })),
            says(json!({ "code": "invalid", "reason": "update_required" })),
            // Known codes alone keep their sentences.
            says(json!({ "code": "conflict" })),
            says(json!({ "code": "stale" })),
            says(json!({ "code": "invalid" })),
        ];
        let distinct: std::collections::HashSet<&String> = texts.iter().collect();
        assert_eq!(distinct.len(), texts.len(), "{texts:#?}");
        assert_eq!(
            says(json!({ "code": "invalid", "field": "confirmName", "reason": "name" })),
            says(json!({ "code": "invalid", "reason": "confirm_name" })),
            "the typed business name"
        );
    }
}
