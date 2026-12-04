//! The safe cloud restore (S6): the cloud first works out what a backup
//! would change (`imports:restorePreview`), the Owner sees it, and the
//! restore (`imports:restoreBook`) sends those changes back unchanged with
//! one operation id. The cloud refuses (`stale`) unless the changes are
//! still the ones the Owner saw, and a repeated operation id returns the
//! first result, so a retry never restores twice.

use serde_json::{Value, json};

/// What the cloud says a restore would change.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    /// Collector payments waiting for confirmation: any refuses the restore.
    pub waiting: u64,
    /// Decided collector payments that leave with their loan or client.
    pub leaving: u64,
    /// The changes as the cloud gave them, sent back unchanged.
    pub changes: Value,
}

/// The money lists, as the cloud names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Payments,
    Loans,
    Capital,
    Entries,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Payments, Kind::Loans, Kind::Capital, Kind::Entries];

    fn key(self) -> &'static str {
        match self {
            Kind::Payments => "payments",
            Kind::Loans => "loans",
            Kind::Capital => "capital",
            Kind::Entries => "entries",
        }
    }
}

/// Which way a record goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// In the books now, not in the backup.
    Leave,
    /// In the backup, not in the books now.
    Back,
    /// In both, different.
    Change,
}

impl Side {
    pub const ALL: [Side; 3] = [Side::Leave, Side::Back, Side::Change];

    fn key(self) -> &'static str {
        match self {
            Side::Leave => "leave",
            Side::Back => "back",
            Side::Change => "change",
        }
    }
}

/// One money record as the Owner sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// Its date ("YYYY-MM-DD", as the cloud gives it) and amount in cents.
    pub on: String,
    pub amount: i64,
    /// A changed record: its date and amount in the backup, and the names
    /// of what differs.
    pub backup: Option<(String, i64)>,
    pub fields: Vec<String>,
}

impl Preview {
    /// The cloud's answer, if it has the shape this build knows. Anything
    /// else is not shown, so never acknowledged.
    pub fn read(v: &Value) -> Option<Self> {
        let changes = &v["changes"];
        let item = |x: &Value| x["on"].is_string() && x["amount"].is_i64();
        let list_ok = |side: Side, list: &Value| {
            list.as_array().is_some_and(|xs| {
                xs.iter().all(|x| match side {
                    Side::Change => {
                        item(&x["now"]) && item(&x["backup"]) && x["fields"].as_array().is_some_and(|f| f.iter().all(Value::is_string))
                    }
                    _ => item(x),
                })
            })
        };
        let lists_ok = Kind::ALL.iter().all(|k| Side::ALL.iter().all(|s| list_ok(*s, &changes[k.key()][s.key()])));
        if !lists_ok || !changes["clients"]["leave"].is_array() || !changes["clients"]["back"].is_array() {
            return None;
        }
        Some(Self { waiting: v["waiting"].as_u64()?, leaving: v["collectorPaymentsLeave"].as_u64()?, changes: changes.clone() })
    }

    /// The records of one list.
    pub fn items(&self, kind: Kind, side: Side) -> Vec<Item> {
        let item = |x: &Value| (x["on"].as_str().unwrap_or_default().to_string(), x["amount"].as_i64().unwrap_or_default());
        self.changes[kind.key()][side.key()]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| match side {
                Side::Change => {
                    let (on, amount) = item(&x["now"]);
                    let fields = x["fields"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect();
                    Item { on, amount, backup: Some(item(&x["backup"])), fields }
                }
                _ => {
                    let (on, amount) = item(x);
                    Item { on, amount, backup: None, fields: Vec::new() }
                }
            })
            .collect()
    }

    /// The numbers of the clients that leave or come back.
    pub fn client_nos(&self, side: Side) -> Vec<i64> {
        self.changes["clients"][side.key()].as_array().into_iter().flatten().filter_map(Value::as_i64).collect()
    }

    /// Nothing leaves, comes back or changes.
    pub fn nothing_changes(&self) -> bool {
        let empty = |v: &Value| v.as_array().is_some_and(Vec::is_empty);
        Kind::ALL.iter().all(|k| Side::ALL.iter().all(|s| empty(&self.changes[k.key()][s.key()])))
            && empty(&self.changes["clients"]["leave"])
            && empty(&self.changes["clients"]["back"])
    }
}

/// `imports:restorePreview`'s arguments: the backup's book, as the restore
/// sends it.
pub fn preview_args(business: &str, prepared: &Value) -> Value {
    json!({ "businessId": business, "book": prepared["book"] })
}

/// `imports:restoreBook`'s arguments: the prepared backup (book, figures,
/// format and business link), the typed name, the backup's date, the
/// previewed changes unchanged, and the operation id.
pub fn restore_args(prepared: &Value, business: &str, name: &str, backup_date: &str, preview: &Preview, op_id: &str) -> Value {
    let mut args = prepared.clone();
    args["businessId"] = json!(business);
    args["confirmName"] = json!(name);
    args["backupDate"] = json!(backup_date);
    args["acknowledged"] = preview.changes.clone();
    args["opId"] = json!(op_id);
    args
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const LISTS: &str = r#"{ "leave": [], "back": [], "change": [] }"#;

    /// A preview where payment #12 leaves, capital #4 comes back, loan #3
    /// changes its rate and one client leaves.
    pub(crate) fn answer(waiting: u64) -> Value {
        let empty: Value = serde_json::from_str(LISTS).unwrap();
        let mut changes = json!({
            "payments": empty.clone(), "loans": empty.clone(), "capital": empty.clone(), "entries": empty,
            "clients": { "leave": [9], "back": [] },
        });
        changes["payments"]["leave"] =
            json!([{ "no": 12, "on": "2026-03-01", "amount": 150_000, "loanNo": 3, "principal": 100_000, "interest": 50_000, "fee": 0 }]);
        changes["capital"]["back"] = json!([{ "no": 4, "on": "2026-02-01", "amount": 900_000, "kind": "contribution" }]);
        changes["loans"]["change"] = json!([{
            "now": { "no": 3, "on": "2026-01-01", "amount": 1_000_000, "clientNo": 7, "kind": "declining", "terms": { "rate": "100000" } },
            "backup": { "no": 3, "on": "2026-01-01", "amount": 1_000_000, "clientNo": 7, "kind": "declining", "terms": { "rate": "80000" } },
            "fields": ["rate"],
        }]);
        json!({ "waiting": waiting, "changes": changes, "collectorPaymentsLeave": 1 })
    }

    #[test]
    fn the_preview_reads_what_leaves_comes_back_and_changes() {
        let p = Preview::read(&answer(0)).unwrap();
        assert_eq!((p.waiting, p.leaving), (0, 1));
        assert_eq!(p.items(Kind::Payments, Side::Leave), [Item { on: "2026-03-01".into(), amount: 150_000, backup: None, fields: vec![] }]);
        assert_eq!(p.items(Kind::Capital, Side::Back)[0].amount, 900_000);
        let changed = &p.items(Kind::Loans, Side::Change)[0];
        assert_eq!((changed.backup.clone(), changed.fields.clone()), (Some(("2026-01-01".into(), 1_000_000)), vec!["rate".to_string()]));
        assert_eq!((p.client_nos(Side::Leave), p.client_nos(Side::Back)), (vec![9], vec![]));
        assert!(!p.nothing_changes());
        assert!(p.items(Kind::Entries, Side::Leave).is_empty());
    }

    #[test]
    fn an_answer_of_another_shape_is_never_shown() {
        assert!(Preview::read(&json!({})).is_none());
        let mut a = answer(0);
        a["changes"]["loans"] = json!({ "leave": [] });
        assert!(Preview::read(&a).is_none(), "a list missing");
        let mut a = answer(0);
        a["waiting"] = json!("none");
        assert!(Preview::read(&a).is_none());
        let mut a = answer(0);
        a["changes"]["clients"] = json!({ "leave": [] });
        assert!(Preview::read(&a).is_none());
        let mut a = answer(0);
        a["changes"]["payments"]["leave"][0]["amount"] = json!("150000");
        assert!(Preview::read(&a).is_none(), "an amount that isn't a number");
        let mut a = answer(0);
        a["changes"]["loans"]["change"][0]["backup"] = json!({ "no": 3 });
        assert!(Preview::read(&a).is_none(), "a change without its backup side");
    }

    #[test]
    fn nothing_to_change_when_every_list_is_empty() {
        let mut a = answer(0);
        for k in Kind::ALL {
            a["changes"][k.key()] = serde_json::from_str(LISTS).unwrap();
        }
        a["changes"]["clients"] = json!({ "leave": [], "back": [] });
        assert!(Preview::read(&a).unwrap().nothing_changes());
    }

    #[test]
    fn the_restore_sends_back_exactly_what_was_previewed() {
        let prepared = json!({ "book": { "loans": [] }, "expected": { "asOf": "2026-03-10" }, "bookFormat": 2, "bookBusinessId": "biz1" });
        let preview = Preview::read(&answer(0)).unwrap();
        assert_eq!(preview_args("biz1", &prepared), json!({ "businessId": "biz1", "book": { "loans": [] } }));
        let args = restore_args(&prepared, "biz1", "Préstamos Uno", "2026-03-09", &preview, "desktop-1");
        assert_eq!(args["acknowledged"], answer(0)["changes"], "unchanged");
        assert_eq!(args["opId"], "desktop-1");
        assert_eq!(args["bookBusinessId"], "biz1");
        assert_eq!(args["bookFormat"], 2);
        assert_eq!(args["expected"], prepared["expected"]);
        assert_eq!(
            (args["businessId"].as_str(), args["confirmName"].as_str(), args["backupDate"].as_str()),
            (Some("biz1"), Some("Préstamos Uno"), Some("2026-03-09"))
        );
    }
}
