//! The Calendar's view and month names (the page itself is `calendar_next`
//! since the switch-over).

use crate::i18n::t;

/// Month or week.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum CalendarView {
    #[default]
    Month,
    Week,
}

pub(crate) fn month_name(m: u32) -> &'static str {
    match m {
        1 => t("January", "Enero"),
        2 => t("February", "Febrero"),
        3 => t("March", "Marzo"),
        4 => t("April", "Abril"),
        5 => t("May", "Mayo"),
        6 => t("June", "Junio"),
        7 => t("July", "Julio"),
        8 => t("August", "Agosto"),
        9 => t("September", "Septiembre"),
        10 => t("October", "Octubre"),
        11 => t("November", "Noviembre"),
        _ => t("December", "Diciembre"),
    }
}
