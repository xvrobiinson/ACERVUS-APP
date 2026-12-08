use gpui_kit::assets::IconName;
use gpui_kit::*;

use crate::app::VzApp;
use crate::domain::portfolio::{CapitalKind, EntryKind};
use crate::i18n::t;
use crate::sync::wire::Need;
use crate::ui::kit::{Button, Dropdown, DropdownItem};
use crate::ui::theme::Width;

impl VzApp {
    /// Page actions. Wide windows show all three; narrower ones fold the
    /// secondary ones into a "More" menu so the primary never wraps.
    pub(crate) fn analytics_actions(&self, w: Width, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if !self.can(Need::Money) {
            // Collectors still add expenses and income.
            return self
                .can(Need::EntriesRecord)
                .then(|| {
                    Button::new("an-expense")
                        .icon(IconName::ReceiptText)
                        .label(t("New record", "Nuevo registro"))
                        .on_click(cx.listener(|this, _, w, cx| this.open_entry_form(EntryKind::Expense, None, w, cx)))
                        .into_any_element()
                })
                .into_iter()
                .collect();
        }
        let add = Button::new("an-add")
            .primary()
            .icon(IconName::Plus)
            .label(t("Add capital", "Agregar capital"))
            .on_click(cx.listener(|this, _, w, cx| this.open_capital_form(CapitalKind::Contribution, w, cx)))
            .into_any_element();
        let expense = cx.listener(|this, _, w, cx| this.open_entry_form(EntryKind::Expense, None, w, cx));
        let withdraw = cx.listener(|this, _, w, cx| this.open_capital_form(CapitalKind::Withdrawal, w, cx));
        if w >= Width::Wide {
            return vec![
                Button::new("an-expense")
                    .icon(IconName::ReceiptText)
                    .label(t("New record", "Nuevo registro"))
                    .on_click(expense)
                    .into_any_element(),
                Button::new("an-withdraw").label(t("Withdraw capital", "Retirar capital")).on_click(withdraw).into_any_element(),
                add,
            ];
        }
        let more = Dropdown::new("an-more")
            .icon(IconName::Ellipsis)
            .tooltip(t("More actions", "Más acciones"))
            .align_end()
            .item(DropdownItem::new(t("New record", "Nuevo registro"), expense).icon(IconName::ReceiptText))
            .item(DropdownItem::new(t("Withdraw capital", "Retirar capital"), withdraw).icon(IconName::Landmark));
        vec![more.into_any_element(), add]
    }
}
