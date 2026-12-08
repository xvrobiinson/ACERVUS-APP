//! Loan wording shared by the loan page and forms (the old Loans list and
//! loan page here gave way to `loans_next` and `loan_next` at the switch-over).

use crate::i18n::t;

/// Where a loan's collected interest goes (0.15; the web's `reinvestLabel`).
pub(crate) fn reinvest_label(percent: u8) -> String {
    match percent {
        0 => t("Kept as profit", "Se queda como ganancia").to_string(),
        100 => t("Reinvested into capital", "Se reinvierte en capital").to_string(),
        p => crate::tr!("{p}% reinvested, the rest kept as profit", "{p}% se reinvierte, el resto queda como ganancia"),
    }
}
