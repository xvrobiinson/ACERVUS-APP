//! Putting back a waived late fee (the loan page's late fees).

use gpui_kit::*;

use crate::app::VzApp;
use crate::i18n::t;
use crate::sync::change::Change;

impl VzApp {
    pub(crate) fn restore_late_fee(&mut self, loan_id: i64, seq: u32, window: &mut Window, cx: &mut Context<Self>) {
        match self.save(Change::WaiveLateFee { loan_id, seq, waived: false, reason: String::new() }, window, cx) {
            Ok(_) => {
                self.reload(cx);
                self.notify_success(t("Late fee restored", "Cargo por mora restaurado"), window, cx);
            }
            Err(e) => {
                let m = self.error_message(&e);
                self.notify_error(m, window, cx);
            }
        }
    }
}
