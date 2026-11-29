//! The day and the greeting the Overview's header card shows (the old
//! clean-look header that lived here gave way to the frame, `app/frame.rs`,
//! at the switch-over).

use crate::i18n::t;

/// Today as the hero shows it: "Friday, 6 November 2026".
fn today_line() -> String {
    use chrono::Datelike as _;
    let d = chrono::Local::now().date_naive();
    let day = [
        t("Monday", "lunes"),
        t("Tuesday", "martes"),
        t("Wednesday", "miércoles"),
        t("Thursday", "jueves"),
        t("Friday", "viernes"),
        t("Saturday", "sábado"),
        t("Sunday", "domingo"),
    ][d.weekday().num_days_from_monday() as usize];
    let month = [
        t("January", "enero"),
        t("February", "febrero"),
        t("March", "marzo"),
        t("April", "abril"),
        t("May", "mayo"),
        t("June", "junio"),
        t("July", "julio"),
        t("August", "agosto"),
        t("September", "septiembre"),
        t("October", "octubre"),
        t("November", "noviembre"),
        t("December", "diciembre"),
    ][d.month0() as usize];
    let s = if crate::i18n::is_es() {
        format!("{day}, {} de {month} de {}", d.day(), d.year())
    } else {
        format!("{day}, {} {month} {}", d.day(), d.year())
    };
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Today without the year, as the Overview's header card says it:
/// "Thursday 26 November" ("jueves 26 de noviembre").
pub(crate) fn short_day() -> String {
    let full = today_line();
    // today_line ends with the year; the card leaves it (and its joiner) out.
    let cut = full.rsplit_once(' ').map(|(head, _)| head).unwrap_or(&full);
    let cut = cut.strip_suffix(" de").unwrap_or(cut);
    cut.replacen(", ", " ", 1)
}

/// The greeting for the time of day.
pub(crate) fn greeting() -> &'static str {
    use chrono::Timelike as _;
    match chrono::Local::now().hour() {
        5..=11 => t("Good morning", "Buenos días"),
        12..=17 => t("Good afternoon", "Buenas tardes"),
        18..=21 => t("Good evening", "Buenas noches"),
        _ => t("Good night", "Buenas noches"),
    }
}
