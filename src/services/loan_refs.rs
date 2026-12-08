//! How the app names and finds loans and clients (V2 slice 4c-2, as the web
//! app's `src/state/loan-refs.ts`). A loan is called by its frozen reference
//! ("PA-0128-03"); a loan of a synced business still waiting for the cloud's
//! one-time fill keeps its "#02" until then.

use super::Snapshot;
use crate::domain::references::client_number_text;

/// Fewer characters, or no digit, would match nearly every reference (its letters alone do).
const REF_SEARCH_MIN: usize = 3;

impl Snapshot {
    /// What a loan is called on screen, on receipts and in messages: its
    /// reference, else "#02"; "—" for a loan that is gone.
    pub fn loan_label(&self, id: i64) -> String {
        match self.loan(id).and_then(|l| l.reference.clone()) {
            Some(r) => r,
            None if self.loan_nos.contains_key(&id) => format!("#{}", self.loan_no(id)),
            None => "—".to_string(),
        }
    }

    /// A client's number as shown ("0128"), or none before the numbering.
    pub fn client_label(&self, id: i64) -> Option<String> {
        self.client(id).and_then(|c| c.client_number).map(client_number_text)
    }

    /// Whether what was typed finds this loan (see [`finds_loan`]).
    pub fn finds_loan(&self, id: i64, typed: &str) -> bool {
        finds_loan(&self.loan_no(id), self.loan(id).and_then(|l| l.reference.as_deref()), typed)
    }

    /// Whether what was typed is this client's number (see [`finds_client`]).
    pub fn finds_client(&self, id: i64, typed: &str) -> bool {
        finds_client(self.client(id).and_then(|c| c.client_number), typed)
    }
}

/// Whether what was typed finds a loan: its number for its client ("2",
/// "#02") or part of its reference ("0128-03", "pa-0128").
pub fn finds_loan(no: &str, reference: Option<&str>, typed: &str) -> bool {
    let s = typed.trim().trim_start_matches('#').to_uppercase();
    let digits = !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    if digits && matches!((s.parse::<u64>(), no.parse::<u64>()), (Ok(a), Ok(b)) if a == b) {
        return true;
    }
    reference.is_some_and(|r| s.chars().count() >= REF_SEARCH_MIN && s.chars().any(|c| c.is_ascii_digit()) && r.contains(&s))
}

/// Whether what was typed is a client's number, leading zeros or not.
pub fn finds_client(number: Option<i64>, typed: &str) -> bool {
    let s = typed.trim().trim_start_matches('#');
    let digits = !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    digits && matches!((number, s.parse::<i64>()), (Some(n), Ok(t)) if n == t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_loan_by_its_number_or_a_piece_of_its_reference() {
        let r = Some("PA-0128-03");
        for typed in ["3", "#03", " 03 ", "0128-03", "pa-0128", "128", "8-0"] {
            assert!(finds_loan("03", r, typed), "{typed}");
        }
        // Its letters alone, or too short a piece, would find every loan.
        for typed in ["", "#", "pa", "PA-", "28", "1", "4", "0129"] {
            assert!(!finds_loan("03", r, typed), "{typed}");
        }
        // "1" no longer finds #10 and #11 as it did.
        assert!(!finds_loan("10", None, "1"));
        assert!(finds_loan("10", None, "10"));
    }

    #[test]
    fn finds_a_client_by_their_number_with_or_without_zeros() {
        for typed in ["128", "0128", "#0128", " 128 "] {
            assert!(finds_client(Some(128), typed), "{typed}");
        }
        for typed in ["", "12", "1280", "PA-0128", "abc"] {
            assert!(!finds_client(Some(128), typed), "{typed}");
        }
        assert!(!finds_client(None, "128"));
    }
}
