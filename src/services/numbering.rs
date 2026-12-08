//! Loan references on books kept only on this PC (V2 slice 4, owner pick
//! W1): numbered here with the cloud's rule (the web's
//! `convex/lib/references.ts`), in the transaction that saves the record. A
//! linked book never numbers its own records: the cloud gives the numbers
//! and its copy brings them (`sync::replica`), so it has no counter here.
//!
//! The letters are the business's own if it has set them, else they come
//! from its name when each loan is made; a reference, once given, never
//! changes.

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

use crate::database::repositories::settings;
use crate::domain::references::{FIRST_CLIENT_NUMBER, clean_prefix, format_ref, prefix_from_name};
use crate::i18n::t;

/// The number the next new client gets; missing until the book is numbered.
pub const NEXT_CLIENT: &str = "next_client_number";
/// The letters a business set for its references.
pub const REF_PREFIX: &str = "ref_prefix";

fn setting(c: &Connection, key: &str) -> Result<Option<String>> {
    Ok(c.query_row("SELECT value FROM app_settings WHERE key = ?1", [key], |r| r.get(0)).optional()?)
}

/// Above any real book, as in the cloud: a typo can't use up the numbers.
pub const LAST_NUMBER: i64 = 999_999;

/// The number the next new client gets, or none while this book has no
/// numbering (a linked book, or one older records still wait for). A value
/// edited by hand outside 1–999,999 counts as none, so the book still opens
/// and moves to the cloud; the fill then starts the numbering again.
pub fn next_client_number(c: &Connection) -> Result<Option<i64>> {
    Ok(setting(c, NEXT_CLIENT)?.and_then(|v| v.trim().parse().ok()).filter(|n| (1..=LAST_NUMBER).contains(n)))
}

/// The letters of the references this book gives now.
pub fn letters(c: &Connection) -> Result<String> {
    if let Some(p) = setting(c, REF_PREFIX)?.as_deref().and_then(clean_prefix) {
        return Ok(p);
    }
    let name = setting(c, "business_name")?.unwrap_or_default();
    Ok(prefix_from_name(&name))
}

/// Sets the letters of new loan references on a book kept only on this PC
/// (owner pick W2): loans already made keep theirs. A linked book changes
/// them in the cloud (`businesses:setRefPrefix`). Returns the letters saved.
pub fn set_letters(c: &Connection, typed: &str) -> Result<String> {
    if linked(c)? {
        return super::invalid(t("Change the letters while connected to the cloud", "Cambia las letras con conexión a la nube"));
    }
    let Some(letters) = clean_prefix(typed) else {
        return super::invalid(t("Use 1 to 4 letters or numbers.", "Usa de 1 a 4 letras o números."));
    };
    settings::set(c, REF_PREFIX, &letters)?;
    Ok(letters)
}

/// Whether the book has a cloud link row. Books older than cloud sync have no
/// `sync_state` table: not linked. A row that can't be read still counts, so
/// such books are never numbered here and still open (B3 refuses to move them).
fn linked(c: &Connection) -> Result<bool> {
    let table: bool =
        c.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'sync_state')", [], |r| r.get(0))?;
    Ok(table && c.query_row("SELECT EXISTS(SELECT 1 FROM sync_state WHERE id = 1)", [], |r| r.get(0))?)
}

/// Gives a new client the next number, if the book is numbered.
pub fn number_new_client(c: &Connection, client_id: i64) -> Result<Option<i64>> {
    let Some(next) = next_client_number(c)? else { return Ok(None) };
    c.execute("UPDATE clients SET client_number = ?1, next_loan_number = 1 WHERE id = ?2", params![next, client_id])?;
    settings::set(c, NEXT_CLIENT, &(next + 1).to_string())?;
    Ok(Some(next))
}

/// Gives a new loan its number for its client and its reference, if the book
/// is numbered. The client's counter moves on, so a deleted loan's number is
/// never given again.
pub fn number_new_loan(c: &Connection, loan_id: i64, client_id: i64) -> Result<()> {
    if next_client_number(c)?.is_none() {
        return Ok(());
    }
    let (number, next): (Option<i64>, Option<i64>) =
        c.query_row("SELECT client_number, next_loan_number FROM clients WHERE id = ?1", [client_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    // Every client of a numbered book has a number; this only guards an odd row.
    let client_number = match number {
        Some(n) => n,
        None => number_new_client(c, client_id)?.unwrap_or(FIRST_CLIENT_NUMBER),
    };
    let loan_number = next.unwrap_or(1);
    let reference = format_ref(&letters(c)?, client_number, loan_number);
    c.execute(
        "UPDATE clients SET client_number = ?1, next_loan_number = ?2 WHERE id = ?3",
        params![client_number, loan_number + 1, client_id],
    )?;
    c.execute("UPDATE loans SET loan_number = ?1, ref = ?2 WHERE id = ?3", params![loan_number, reference, loan_id])?;
    Ok(())
}

/// What the one-time fill numbered.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Numbered {
    pub clients: usize,
    pub loans: usize,
}

/// Numbers every client and loan of a book kept on this PC that has no number
/// yet, oldest first (the order "#01, #02…" shows today, so each loan keeps
/// its number), and starts the book's numbering. Records with numbers keep
/// them. Safe to run again: the second run numbers nothing. A linked book is
/// left alone. Call inside a transaction.
pub fn number_book(c: &Connection) -> Result<Numbered> {
    if linked(c)? {
        return Ok(Numbered::default());
    }
    let letters = letters(c)?;
    let clients: Vec<(i64, Option<i64>, Option<i64>)> = c
        .prepare("SELECT id, client_number, next_loan_number FROM clients ORDER BY id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let loans: Vec<(i64, i64, Option<i64>, Option<String>)> = c
        .prepare("SELECT id, client_id, loan_number, ref FROM loans ORDER BY id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;

    let start = next_client_number(c)?.unwrap_or(FIRST_CLIENT_NUMBER);
    let mut next = clients.iter().filter_map(|(_, n, _)| *n).fold(start, |a, n| a.max(n + 1));
    // The loan counter each client's numbered loans call for, so no number is given twice.
    let mut after = std::collections::HashMap::new();
    for (_, client, number, _) in &loans {
        if let Some(n) = number {
            let a = after.entry(*client).or_insert(1);
            *a = (*a).max(n + 1);
        }
    }
    let mut done = Numbered::default();
    let mut plan = std::collections::HashMap::new();
    for (id, number, counter) in &clients {
        let number = number.unwrap_or_else(|| {
            done.clients += 1;
            next += 1;
            next - 1
        });
        plan.insert(*id, (number, counter.unwrap_or(1).max(after.get(id).copied().unwrap_or(1))));
    }
    // A loan moved to another client keeps its reference, so a new one skips any in use.
    let mut used: std::collections::HashSet<String> = loans.iter().filter_map(|l| l.3.clone()).collect();
    for (id, client, number, _) in &loans {
        if number.is_some() {
            continue;
        }
        let Some((client_number, counter)) = plan.get_mut(client) else { continue };
        let mut n = *counter;
        while used.contains(&format_ref(&letters, *client_number, n)) {
            n += 1;
        }
        *counter = n + 1;
        let reference = format_ref(&letters, *client_number, n);
        c.execute("UPDATE loans SET loan_number = ?1, ref = ?2 WHERE id = ?3", params![n, reference, id])?;
        used.insert(reference);
        done.loans += 1;
    }
    for (id, number, counter) in &clients {
        let (n, k) = plan[id];
        if *number != Some(n) || *counter != Some(k) {
            c.execute("UPDATE clients SET client_number = ?1, next_loan_number = ?2 WHERE id = ?3", params![n, k, id])?;
        }
    }
    if next_client_number(c)? != Some(next) {
        settings::set(c, NEXT_CLIENT, &next.to_string())?;
    }
    Ok(done)
}
