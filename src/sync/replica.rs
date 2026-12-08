//! The linked database as a copy of the cloud's books.
//!
//! A linked business gets its own database file (`path_for`), so the
//! books kept on this PC before linking are never touched. Each snapshot
//! from the cloud replaces that file's records in one transaction: a record's
//! id is its record number in the cloud (unique per table, like the local
//! ids), so screens, receipts and record numbers work as they do today.
//! `remote_ids` maps each row back to its cloud id and version.
//!
//! Kept across snapshots: client photos (until the client has none in the
//! cloud), this PC's own preferences (language, theme, charts, sidebar,
//! backups), the change history and the outbox.

use std::path::PathBuf;

use anyhow::{Context as _, Result, bail};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

use super::wire::{Need, Role, Snapshot};
use crate::database::now_timestamp;

/// Kinds of records with a cloud id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entity {
    Client,
    Loan,
    Payment,
    LateFee,
    Capital,
    Entry,
}

impl Entity {
    fn key(self) -> &'static str {
        match self {
            Entity::Client => "client",
            Entity::Loan => "loan",
            Entity::Payment => "payment",
            Entity::LateFee => "late_fee",
            Entity::Capital => "capital",
            Entity::Entry => "entry",
        }
    }
}

fn role_key(r: Role) -> &'static str {
    r.key()
}

/// The linked business this database follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub business_id: String,
    pub business_name: String,
    pub role: Role,
    /// "Today" in the business's time zone at the last snapshot.
    pub today: chrono::NaiveDate,
}

/// `%LOCALAPPDATA%\VZ Labs\Acervus\cloud\<business id>.db`, next to the local
/// books' `data` folder.
pub fn path_for(business_id: &str) -> Result<PathBuf> {
    if business_id.is_empty() || business_id.len() > 64 || !business_id.chars().all(|c| c.is_ascii_alphanumeric()) {
        bail!("not a business id: {business_id:?}");
    }
    let data = crate::database::default_db_path()?;
    let app = data.parent().and_then(|p| p.parent()).context("no app folder")?;
    Ok(app.join("cloud").join(format!("{business_id}.db")))
}

/// The business this database is linked to, if any.
pub fn link(conn: &Connection) -> Result<Option<Link>> {
    conn.query_row("SELECT business_id, business_name, role, today FROM sync_state WHERE id = 1", [], |r| {
        let role = Role::from_key(r.get_ref(2)?.as_str()?).unwrap_or(Role::Accountant);
        let today: crate::database::repositories::Day = r.get(3)?;
        Ok(Link { business_id: r.get(0)?, business_name: r.get(1)?, role, today: today.0 })
    })
    .optional()
    .map_err(Into::into)
}

/// The business the database file at `path` is linked to, if any, read
/// without changing the file. A file from before cloud sync has no
/// `sync_state` table, so no link; a file that can't be read is an error.
pub fn file_link(path: &std::path::Path) -> Result<Option<Link>> {
    link_if_any(&Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?)
}

/// `link`, for books that may be older than cloud sync (no `sync_state`
/// table: no link).
pub fn link_if_any(conn: &Connection) -> Result<Option<Link>> {
    let table: bool =
        conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'sync_state')", [], |r| r.get(0))?;
    if !table {
        return Ok(None);
    }
    link(conn)
}

/// The cloud id and version of a local record.
pub fn remote(conn: &Connection, entity: Entity, local_id: i64, seq: i64) -> Result<Option<(String, i64)>> {
    conn.query_row(
        "SELECT remote_id, version FROM remote_ids WHERE entity = ?1 AND local_id = ?2 AND seq = ?3",
        params![entity.key(), local_id, seq],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .map_err(Into::into)
}

/// Every record of a kind with its cloud id: (cloud id, local id).
pub fn all(conn: &Connection, entity: Entity) -> Result<Vec<(String, i64)>> {
    let mut q = conn.prepare("SELECT remote_id, local_id FROM remote_ids WHERE entity = ?1 AND seq = 0")?;
    let rows = q.query_map([entity.key()], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect::<rusqlite::Result<_>>().map_err(Into::into)
}

/// The records of `entity` on these books that have no cloud id: made on
/// this PC and not in the cloud's copy yet (P1-9b). Only clients, payments
/// and money entries can wait offline; the others are always empty.
pub fn not_in_cloud(conn: &Connection, entity: Entity) -> Result<std::collections::HashSet<i64>> {
    let table = match entity {
        Entity::Client => "clients",
        Entity::Payment => "payments",
        Entity::Entry => "cash_entries",
        _ => return Ok(Default::default()),
    };
    let mut q =
        conn.prepare(&format!("SELECT id FROM {table} WHERE id NOT IN (SELECT local_id FROM remote_ids WHERE entity = ?1 AND seq = 0)"))?;
    let rows = q.query_map([entity.key()], |r| r.get(0))?;
    rows.collect::<rusqlite::Result<_>>().map_err(Into::into)
}

/// The local id of a cloud record.
pub fn local(conn: &Connection, entity: Entity, remote_id: &str) -> Result<Option<i64>> {
    conn.query_row("SELECT local_id FROM remote_ids WHERE entity = ?1 AND remote_id = ?2", params![entity.key(), remote_id], |r| r.get(0))
        .optional()
        .map_err(Into::into)
}

pub(crate) fn is_interest_only(conn: &Connection, loan_id: i64) -> Result<bool> {
    Ok(conn.query_row("SELECT method = 'interest_only' FROM loans WHERE id = ?1", [loan_id], |r| r.get(0)).optional()?.unwrap_or(false))
}

/// The settings version and business language of the last copy.
fn state_value<T: rusqlite::types::FromSql + Default>(conn: &Connection, column: &str) -> Result<T> {
    Ok(conn.query_row(&format!("SELECT {column} FROM sync_state WHERE id = 1"), [], |r| r.get(0)).optional()?.unwrap_or_default())
}

/// The restore counter of the last copy (B3 W11): what new clients and cash
/// work are made against. None until a copy with the counter arrives.
pub(crate) fn restore_epoch(conn: &Connection) -> Result<Option<i64>> {
    state_value(conn, "restore_epoch")
}

pub(crate) fn settings_version(conn: &Connection) -> Result<i64> {
    state_value(conn, "settings_version")
}

pub(crate) fn cloud_language(conn: &Connection) -> Result<String> {
    state_value(conn, "language")
}

/// A file to fetch from the cloud after a new copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Download {
    /// A client's ID photo (admins only), at the client's `version`.
    Photo { client: String, version: i64 },
    /// The business logo, at its address.
    Logo { url: String },
}

fn file_tag(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn.query_row("SELECT tag FROM cloud_files WHERE key = ?1", [key], |r| r.get(0)).optional()?)
}

/// The photos and logo this database doesn't have in their latest version.
pub fn downloads(conn: &Connection, snap: &Snapshot) -> Result<Vec<Download>> {
    let mut out = Vec::new();
    if snap.me.role.allows(Need::Clients) {
        for c in snap.clients.iter().filter(|c| c.has_photo) {
            let kept: bool =
                conn.query_row("SELECT EXISTS(SELECT 1 FROM client_photos WHERE client_id = ?1)", [c.record_no], |r| r.get(0))?;
            if !kept || file_tag(conn, &format!("photo:{}", c.id))? != Some(c.version.to_string()) {
                out.push(Download::Photo { client: c.id.clone(), version: c.version });
            }
        }
    }
    if let Some(url) = snap.settings.as_ref().and_then(|s| s.logo_url.clone())
        && file_tag(conn, "logo")?.as_deref() != Some(url.as_str())
    {
        out.push(Download::Logo { url });
    }
    Ok(out)
}

/// Keeps a downloaded file: an ID photo as JPEG encrypted for this Windows
/// user, the logo as the PNG the app prints. A photo for a client that is
/// gone, or that arrives after the user stopped being an admin, is dropped.
pub fn save_download(conn: &Connection, d: &Download, bytes: &[u8]) -> Result<()> {
    use crate::database::repositories::assets;
    use crate::services::picture;
    match d {
        Download::Photo { client, version } => {
            let Some(id) = local(conn, Entity::Client, client)? else { return Ok(()) };
            if link(conn)?.is_none_or(|l| !l.role.allows(Need::Clients)) {
                return Ok(());
            }
            let jpeg = picture::Photo::from_upload(bytes).map_err(|e| anyhow::anyhow!(e.message()))?;
            let sealed = super::vault::protect(jpeg.jpeg()).map_err(anyhow::Error::msg)?;
            conn.execute(
                "INSERT INTO client_photos (client_id, mime, data, updated_at) VALUES (?1, 'image/jpeg', ?2, ?3)
                 ON CONFLICT (client_id) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at",
                params![id, sealed, now_timestamp()],
            )?;
            conn.execute(
                "INSERT INTO cloud_files (key, tag) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET tag = excluded.tag",
                params![format!("photo:{client}"), version.to_string()],
            )?;
        }
        Download::Logo { url } => {
            let png = picture::logo_png(bytes).map_err(|e| anyhow::anyhow!(e.message()))?;
            assets::set(conn, assets::LOGO, "image/png", &png)?;
            conn.execute(
                "INSERT INTO cloud_files (key, tag) VALUES ('logo', ?1) ON CONFLICT (key) DO UPDATE SET tag = excluded.tag",
                [url],
            )?;
        }
    }
    Ok(())
}

/// Deletes every ID photo kept on this PC (signing out, or no longer an
/// admin). They stay in the cloud.
pub fn forget_photos(conn: &Connection) -> Result<()> {
    conn.execute_batch("DELETE FROM client_photos; DELETE FROM cloud_files WHERE key GLOB 'photo:*';")?;
    Ok(())
}

/// A photo as kept in a linked database: encrypted with DPAPI. Photos saved
/// before linking (or in an unlinked database) are plain JPEG or PNG.
pub(crate) fn open_photo(data: Vec<u8>) -> Result<Vec<u8>> {
    let plain = data.starts_with(&[0xFF, 0xD8]) || data.starts_with(b"\x89PNG");
    if plain { Ok(data) } else { super::vault::unprotect(&data).map_err(anyhow::Error::msg) }
}

/// Milliseconds since 1970 as the local timestamp text.
fn stamp(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn opt(s: &str) -> Option<&str> {
    let t = s.trim();
    (!t.is_empty()).then_some(t)
}

/// Receipt wording keys, which the cloud keeps as written here.
const WORDING: &str = "key GLOB 'receipt_rules_*' OR key GLOB 'receipt_wa_*' OR key IN ('receipt_client_sign', 'receipt_lender_sign', 'receipt_payment_footer', 'receipt_loan_footer')";

/// Replaces the books in `conn` with `snap`. All or nothing: if any record
/// doesn't fit, the previous copy stays as it was. A database linked to a
/// different business is refused.
pub fn apply(conn: &mut Connection, snap: &Snapshot) -> Result<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(l) = link(&tx)?
        && l.business_id != snap.business.id
    {
        bail!("this database follows another business ({})", l.business_name);
    }
    let linked: i64 = tx.query_row("SELECT COUNT(*) FROM sync_state", [], |r| r.get(0))?;
    if linked == 0 {
        let records: i64 = tx.query_row(
            "SELECT (SELECT COUNT(*) FROM clients) + (SELECT COUNT(*) FROM capital_transactions) + (SELECT COUNT(*) FROM cash_entries)",
            [],
            |r| r.get(0),
        )?;
        if records > 0 {
            bail!("this database has its own books; a linked business needs a database of its own");
        }
    }

    // Payments go before loans (they restrict deleting a loan); loans take
    // their schedules, late fees and status events with them. Clients stay,
    // so their photos do, unless the cloud no longer has them.
    tx.execute_batch(
        "DELETE FROM payments;
         DELETE FROM loans;
         DELETE FROM capital_transactions;
         DELETE FROM cash_entries;
         DELETE FROM remote_ids;",
    )?;
    let keep: Vec<i64> = snap.clients.iter().map(|c| c.record_no).collect();
    let keep = serde_json::to_string(&keep)?;
    tx.execute("DELETE FROM clients WHERE id NOT IN (SELECT value FROM json_each(?1))", [&keep])?;
    let photoless: Vec<i64> = snap.clients.iter().filter(|c| !c.has_photo).map(|c| c.record_no).collect();
    tx.execute("DELETE FROM client_photos WHERE client_id IN (SELECT value FROM json_each(?1))", [serde_json::to_string(&photoless)?])?;
    if !snap.me.role.allows(Need::Clients) {
        // ID photos stay only on the PCs of those who handle clients.
        forget_photos(&tx)?;
    }
    if snap.settings.as_ref().is_none_or(|s| s.logo_url.is_none()) {
        crate::database::repositories::assets::remove(&tx, crate::database::repositories::assets::LOGO)?;
        tx.execute("DELETE FROM cloud_files WHERE key = 'logo'", [])?;
    }

    let mut remote = tx.prepare("INSERT INTO remote_ids (entity, local_id, seq, remote_id, version) VALUES (?1, ?2, ?3, ?4, ?5)")?;
    let mut local = std::collections::HashMap::new();

    for c in &snap.clients {
        // A number comes with its counter, both from 1; anything else is left
        // empty rather than failing the whole copy.
        let numbers = c.client_number.zip(c.next_loan_number).filter(|(n, k)| *n > 0 && *k > 0);
        tx.execute(
            "INSERT INTO clients (id, full_name, phone, email, notes, created_at, archived_at, id_number, address,
                                  client_number, next_loan_number)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT (id) DO UPDATE SET full_name = excluded.full_name, phone = excluded.phone, email = excluded.email,
                 notes = excluded.notes, created_at = excluded.created_at, archived_at = excluded.archived_at,
                 id_number = excluded.id_number, address = excluded.address,
                 client_number = excluded.client_number, next_loan_number = excluded.next_loan_number",
            params![
                c.record_no,
                c.full_name,
                opt(&c.phone),
                opt(&c.email),
                c.notes,
                stamp(c.created_at),
                c.archived_at.map(stamp),
                opt(&c.id_number),
                opt(&c.address),
                numbers.map(|n| n.0),
                numbers.map(|n| n.1)
            ],
        )
        .with_context(|| format!("client {}", c.record_no))?;
        remote.execute(params![Entity::Client.key(), c.record_no, 0, c.id, c.version])?;
        local.insert(c.id.as_str(), c.record_no);
    }
    let client_no = |id: &str| local.get(id).copied().with_context(|| format!("unknown client {id}"));

    let mut loan_nos = std::collections::HashMap::new();
    for l in &snap.loans {
        let reference = l.loan_number.zip(l.reference.as_deref()).filter(|(n, r)| *n > 0 && !r.trim().is_empty());
        tx.execute(
            "INSERT INTO loans (id, client_id, principal, period_rate, interest_period, frequency, method, installments,
                                schedule_edited, late_fee_rate, start_date, status, status_date, notes, created_at,
                                late_fee_mode, reinvest, loan_number, ref)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
            params![
                l.record_no,
                client_no(&l.client_id)?,
                l.principal,
                l.rate,
                l.interest_period,
                l.frequency,
                l.method,
                l.installments,
                l.schedule_edited,
                l.late_fee_rate,
                l.start_date.0.to_string(),
                l.status,
                l.status_date.map(|d| d.0.to_string()),
                l.notes,
                stamp(l.created_at),
                crate::domain::installments::FeeMode::from_key(l.late_fee_mode.as_deref().unwrap_or_default()).key(),
                crate::database::repositories::loans::encode_reinvest(
                    &l.reinvest
                        .iter()
                        .map(|c| crate::domain::portfolio::Reinvest { from: c.from.0, percent: c.percent.clamp(0, 100) as u8 })
                        .collect::<Vec<_>>()
                ),
                reference.as_ref().map(|r| r.0),
                reference.map(|r| r.1),
            ],
        )
        .with_context(|| format!("loan {}", l.record_no))?;
        for x in &l.schedule {
            tx.execute(
                "INSERT INTO loan_installments (loan_id, seq, due_date, principal, interest) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![l.record_no, x.seq, x.due.0.to_string(), x.principal, x.interest],
            )?;
        }
        remote.execute(params![Entity::Loan.key(), l.record_no, 0, l.id, l.version])?;
        loan_nos.insert(l.id.as_str(), l.record_no);
    }
    let loan_no = |id: &str| loan_nos.get(id).copied().with_context(|| format!("unknown loan {id}"));

    for e in &snap.status_events {
        tx.execute(
            "INSERT INTO loan_status_events (loan_id, status, occurred_on, note, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![loan_no(&e.loan_id)?, e.status, e.occurred_on.0.to_string(), e.note, stamp(e.created_at)],
        )?;
    }

    for p in &snap.payments {
        tx.execute(
            "INSERT INTO payments (id, loan_id, paid_on, amount, notes, created_at, allocation_mode, target_seq, paid_with, split_choice)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                p.record_no,
                loan_no(&p.loan_id)?,
                p.paid_on.0.to_string(),
                p.amount,
                p.notes,
                stamp(p.created_at),
                p.mode,
                p.target_seq,
                p.paid_with.as_deref().and_then(crate::database::repositories::payments::PaidWith::from_key).map(|w| w.key()),
                // As sent: the database takes only a known choice on a custom
                // payment, so anything else refuses the whole copy rather than
                // splitting a chosen payment automatically.
                p.split_choice
            ],
        )
        .with_context(|| format!("payment {}", p.record_no))?;
        tx.execute(
            "INSERT INTO payment_allocations (payment_id, principal, interest, fee) VALUES (?1, ?2, ?3, ?4)",
            params![p.record_no, p.principal, p.interest, p.fee],
        )
        .with_context(|| format!("payment {}", p.record_no))?;
        for t in p.targets.iter().flatten() {
            tx.execute("INSERT INTO payment_targets (payment_id, seq, amount) VALUES (?1, ?2, ?3)", params![p.record_no, t.seq, t.amount])?;
        }
        for a in &p.applied {
            tx.execute(
                "INSERT INTO installment_allocations (payment_id, seq, principal, interest, late_fee) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![p.record_no, a.seq, a.principal, a.interest, a.fee],
            )?;
        }
        remote.execute(params![Entity::Payment.key(), p.record_no, 0, p.id, p.version])?;
    }

    for f in &snap.late_fees {
        let no = loan_no(&f.loan_id)?;
        tx.execute(
            "INSERT INTO late_fees (loan_id, seq, assessed_on, base_amount, rate, amount, waived_at, waive_reason, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                no,
                f.seq,
                f.assessed_on.0.to_string(),
                f.base_amount,
                f.rate,
                f.amount,
                f.waived_at.map(stamp),
                f.waive_reason,
                stamp(f.created_at),
                stamp(f.updated_at)
            ],
        )
        .with_context(|| format!("late fee {no}/{}", f.seq))?;
        remote.execute(params![Entity::LateFee.key(), no, f.seq, f.id, 0])?;
    }

    for c in &snap.capital {
        tx.execute(
            "INSERT INTO capital_transactions (id, kind, amount, occurred_on, notes, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![c.record_no, c.kind, c.amount, c.occurred_on.0.to_string(), c.notes, stamp(c.created_at)],
        )
        .with_context(|| format!("capital {}", c.record_no))?;
        remote.execute(params![Entity::Capital.key(), c.record_no, 0, c.id, c.version])?;
    }

    for e in &snap.entries {
        tx.execute(
            "INSERT INTO cash_entries (id, kind, account, amount, occurred_on, description, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![e.record_no, e.kind, e.account, e.amount, e.occurred_on.0.to_string(), e.description, stamp(e.created_at)],
        )
        .with_context(|| format!("entry {}", e.record_no))?;
        remote.execute(params![Entity::Entry.key(), e.record_no, 0, e.id, e.version])?;
    }
    drop(remote);

    if let Some(s) = &snap.settings {
        let b = |v: bool| if v { "1" } else { "0" };
        let pairs = [
            ("business_name", s.receipt_name.as_str()),
            ("company_address", &s.company_address),
            ("company_phone", &s.company_phone),
            ("receipt_company_name", b(s.receipt_company.name)),
            ("receipt_company_address", b(s.receipt_company.address)),
            ("receipt_company_phone", b(s.receipt_company.phone)),
            ("receipt_client_name", b(s.receipt_client.name)),
            ("receipt_client_id_number", b(s.receipt_client.id_number)),
            ("receipt_client_phone", b(s.receipt_client.phone)),
            ("receipt_client_address", b(s.receipt_client.address)),
            ("currency", &s.currency_code),
            ("number_style", &s.number_style),
            ("date_style", &s.date_style),
            ("default_rate", &s.default_rate.to_string()),
            ("default_frequency", &s.default_frequency),
            ("late_fee_rate", &s.late_fee_rate.to_string()),
            ("receipt_after_payment", b(s.receipt_after_payment)),
            ("receipt_after_loan", b(s.receipt_after_loan)),
            ("receipt_format", s.receipt_format.as_deref().unwrap_or("full")),
            ("late_fee_mode", s.late_fee_mode.as_deref().unwrap_or("installment")),
            ("default_reinvest", &s.default_reinvest.unwrap_or(0).clamp(0, 100).to_string()),
        ];
        for (k, v) in pairs {
            crate::database::repositories::settings::set(&tx, k, v)?;
        }
        for (key, cloud) in crate::services::settings::ReceiptShow::KEYS {
            crate::database::repositories::settings::set(&tx, key, b(s.receipt_show.get(cloud).copied().unwrap_or(true)))?;
        }
        tx.execute(&format!("DELETE FROM app_settings WHERE {WORDING}"), [])?;
        for (k, v) in &s.receipt_text {
            let wording: bool = tx.query_row(&format!("SELECT {WORDING} FROM (SELECT ?1 AS key)"), [k], |r| r.get(0))?;
            if wording {
                crate::database::repositories::settings::set(&tx, k, v)?;
            }
        }
    }

    // References come only from the cloud: its letters, and no counter here
    // (a linked book never numbers its own records).
    match &snap.business.ref_prefix {
        Some(p) => crate::database::repositories::settings::set(&tx, "ref_prefix", p)?,
        None => {
            tx.execute("DELETE FROM app_settings WHERE key = 'ref_prefix'", [])?;
        }
    }
    tx.execute("DELETE FROM app_settings WHERE key = 'next_client_number'", [])?;

    tx.execute(
        "INSERT INTO sync_state (id, business_id, business_name, timezone, user_id, role, today, settings_version, language, applied_at, restore_epoch)
         VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT (id) DO UPDATE SET business_name = excluded.business_name, timezone = excluded.timezone,
             user_id = excluded.user_id, role = excluded.role, today = excluded.today,
             settings_version = excluded.settings_version, language = excluded.language, applied_at = excluded.applied_at,
             restore_epoch = excluded.restore_epoch",
        params![
            snap.business.id,
            snap.business.name,
            snap.business.timezone,
            snap.me.user_id,
            role_key(snap.me.role),
            snap.today,
            snap.settings.as_ref().map_or(0, |s| s.version),
            snap.settings.as_ref().map_or("es", |s| s.language.as_str()),
            now_timestamp(),
            // A copy without the counter clears it: that server wouldn't know `seenEpoch` (B3 W11).
            snap.business.restore_epoch
        ],
    )?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::database::repositories::{clients, loans, settings};
    use crate::services::Store;
    use serde_json::{Value, json};

    /// A small book as `data.snapshot` sends it (numbers as floats).
    pub(crate) fn book() -> Value {
        json!({
            "business": { "_id": "biz1", "name": "Préstamos Uno", "timezone": "America/Santo_Domingo" },
            "me": { "userId": "u1", "role": "admin", "name": "Ana" },
            "today": "2026-03-10",
            "settings": {
                "receiptName": "Préstamos Uno", "companyAddress": "Calle 1", "companyPhone": "809",
                "receiptCompany": { "name": true, "address": true, "phone": false },
                "receiptClient": { "name": true, "idNumber": false, "phone": true, "address": true },
                "receiptText": { "receipt_payment_footer": "=Gracias", "not_wording": "x" },
                "currencyCode": "DOP", "numberStyle": "comma_dot", "dateStyle": "medium", "language": "es",
                "defaultRate": 100000.0, "defaultFrequency": "monthly", "lateFeeRate": 50000.0,
                "receiptAfterPayment": true, "receiptAfterLoan": false, "logoUrl": null, "version": 4.0
            },
            "clients": [
                { "_id": "c7", "recordNo": 7.0, "fullName": "Juan Pérez", "phone": "809-555", "email": "", "idNumber": "001",
                  "address": "", "notes": "", "hasPhoto": true, "createdAt": 1767225600000.0, "version": 2.0 },
                { "_id": "c9", "recordNo": 9.0, "fullName": "Rosa", "phone": "", "email": "", "idNumber": "",
                  "address": "", "notes": "", "archivedAt": 1767312000000.0, "hasPhoto": false, "createdAt": 1767225600000.0, "version": 1.0 }
            ],
            "loans": [{
                "_id": "l3", "recordNo": 3.0, "clientId": "c7", "principal": 100000.0, "rate": 100000.0,
                "interestPeriod": "monthly", "frequency": "monthly", "method": "declining", "installments": 2.0,
                "scheduleEdited": false, "lateFeeRate": 50000.0, "startDate": "2026-01-01", "status": "active",
                "statusDate": null, "notes": "", "createdAt": 1767225600000.0, "version": 5.0,
                "schedule": [
                    { "seq": 1.0, "due": "2026-02-01", "principal": 50000.0, "interest": 10000.0 },
                    { "seq": 2.0, "due": "2026-03-01", "principal": 50000.0, "interest": 5000.0 }
                ]
            }],
            "payments": [{
                "_id": "p12", "loanId": "l3", "recordNo": 12.0, "paidOn": "2026-02-01", "amount": 60000.0, "notes": "",
                "mode": "auto", "principal": 50000.0, "interest": 10000.0, "fee": 0.0,
                "applied": [{ "seq": 1.0, "principal": 50000.0, "interest": 10000.0, "fee": 0.0 }],
                "createdAt": 1769904000000.0, "version": 1.0
            }],
            "lateFees": [{
                "_id": "f1", "loanId": "l3", "seq": 2.0, "assessedOn": "2026-03-02", "baseAmount": 55000.0,
                "rate": 50000.0, "amount": 2750.0, "waiveReason": "", "createdAt": 1772409600000.0, "updatedAt": 1772409600000.0
            }],
            "capital": [{ "_id": "k2", "recordNo": 2.0, "kind": "contribution", "amount": 500000.0, "occurredOn": "2026-01-01",
                          "notes": "", "createdAt": 1767225600000.0, "version": 1.0 }],
            "entries": [{ "_id": "e4", "recordNo": 4.0, "kind": "expense", "account": "interest", "amount": 1500.0,
                          "occurredOn": "2026-02-15", "description": "Gasolina", "createdAt": 1771113600000.0, "version": 1.0 }],
            "statusEvents": [{ "loanId": "l3", "status": "active", "occurredOn": "2026-01-01", "note": "", "createdAt": 1767225600000.0 }],
            "people": []
        })
    }

    pub(crate) fn snap(v: Value) -> Snapshot {
        serde_json::from_value(super::super::wire::normalize(v)).unwrap()
    }

    /// The owner's example as the cloud sends it (2026-12-07): loan 5, 300
    /// at 25% a month, interest only, from Oct 30, with `payments` on it.
    pub(crate) fn interest_only_book(payments: Value) -> Value {
        let mut b = book();
        b["today"] = json!("2026-12-07");
        b["loans"] = json!([{
            "_id": "l5", "recordNo": 5.0, "clientId": "c7", "principal": 30000.0, "rate": 250000.0,
            "interestPeriod": "monthly", "frequency": "monthly", "method": "interest_only", "installments": null,
            "scheduleEdited": false, "lateFeeRate": 50000.0, "startDate": "2026-10-30", "status": "active",
            "statusDate": null, "notes": "", "createdAt": 1793318400000.0, "version": 1.0, "schedule": []
        }]);
        b["payments"] = payments;
        b["lateFees"] = json!([]);
        // No expense from interest earned before this loan.
        b["entries"] = json!([]);
        b["statusEvents"] =
            json!([{ "loanId": "l5", "status": "active", "occurredOn": "2026-10-30", "note": "", "createdAt": 1793318400000.0 }]);
        b
    }

    /// A payment on loan 5 as the cloud stores it: `mode` and, for a split
    /// chosen in the web app, its `splitChoice`.
    pub(crate) fn loan5_payment(
        no: i64,
        on: &str,
        amount: i64,
        (interest, principal): (i64, i64),
        mode: &str,
        choice: Option<&str>,
    ) -> Value {
        let mut p = json!({
            "_id": format!("p{no}"), "loanId": "l5", "recordNo": no, "paidOn": on, "amount": amount, "notes": "",
            "mode": mode, "principal": principal, "interest": interest, "fee": 0, "applied": [], "createdAt": 1796083200000.0, "version": 1
        });
        if let Some(c) = choice {
            p["splitChoice"] = json!(c);
        }
        p
    }

    /// The owner's example: 175 on Dec 2 applied as Extra to capital, 75
    /// interest and 100 capital (automatic would be 150 + 25).
    pub(crate) fn extra_to_capital() -> Value {
        loan5_payment(20, "2026-12-02", 17_500, (7_500, 10_000), "custom", Some("extra_principal"))
    }

    #[test]
    fn a_chosen_split_arrives_and_an_unknown_one_changes_nothing() {
        let mut conn = crate::database::open_in_memory().unwrap();
        let auto = loan5_payment(10, "2026-11-30", 7_500, (7_500, 0), "auto", None);
        apply(&mut conn, &snap(interest_only_book(json!([auto, extra_to_capital()])))).unwrap();
        fn stored(conn: &Connection, no: i64) -> (String, Option<String>) {
            conn.query_row("SELECT allocation_mode, split_choice FROM payments WHERE id = ?1", [no], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
        }
        assert_eq!(stored(&conn, 10), ("auto".into(), None));
        assert_eq!(stored(&conn, 20), ("custom".into(), Some("extra_principal".into())));

        // A choice this version doesn't know is never taken for automatic: the
        // whole copy is refused and the previous one stays.
        let unknown = loan5_payment(20, "2026-12-02", 17_500, (7_500, 10_000), "custom", Some("half_and_half"));
        assert!(apply(&mut conn, &snap(interest_only_book(json!([unknown])))).is_err());
        assert_eq!(stored(&conn, 20), ("custom".into(), Some("extra_principal".into())));
        // Nor is a choice on a payment that isn't custom (the cloud's `split_choice_mode`).
        let not_custom = loan5_payment(20, "2026-12-02", 17_500, (7_500, 10_000), "auto", Some("by_hand"));
        assert!(apply(&mut conn, &snap(interest_only_book(json!([not_custom])))).is_err());
        assert_eq!(count(&conn, "payments"), 2);
    }

    fn count(conn: &Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn books_arrive_with_record_numbers_as_ids() {
        let mut conn = crate::database::open_in_memory().unwrap();
        apply(&mut conn, &snap(book())).unwrap();
        // Applying the same copy again changes nothing.
        apply(&mut conn, &snap(book())).unwrap();

        let ids =
            |sql: &str| conn.prepare(sql).unwrap().query_map([], |r| r.get::<_, i64>(0)).unwrap().map(Result::unwrap).collect::<Vec<_>>();
        assert_eq!(ids("SELECT id FROM clients ORDER BY id"), [7, 9]);
        assert_eq!(ids("SELECT id FROM loans"), [3]);
        assert_eq!(ids("SELECT id FROM payments"), [12]);
        assert_eq!(ids("SELECT id FROM capital_transactions"), [2]);
        assert_eq!(ids("SELECT id FROM cash_entries"), [4]);
        for (table, n) in
            [("loan_installments", 2), ("loan_status_events", 1), ("late_fees", 1), ("installment_allocations", 1), ("remote_ids", 7)]
        {
            assert_eq!(count(&conn, table), n, "{table}");
        }
        assert_eq!(remote(&conn, Entity::Loan, 3, 0).unwrap(), Some(("l3".into(), 5)));
        assert_eq!(remote(&conn, Entity::LateFee, 3, 2).unwrap(), Some(("f1".into(), 0)));

        let c = clients::get(&conn, 9).unwrap().unwrap();
        assert!(c.is_archived());
        assert_eq!(c.phone, None);
        let l = link(&conn).unwrap().unwrap();
        assert_eq!((l.business_id.as_str(), l.role, l.today.to_string()), ("biz1", Role::Admin, "2026-03-10".into()));
        let s = settings::all(&conn).unwrap();
        assert_eq!((s["business_name"].as_str(), s["receipt_company_phone"].as_str()), ("Préstamos Uno", "0"));
        assert_eq!(s.get("receipt_payment_footer").map(String::as_str), Some("=Gracias"));
        assert!(!s.contains_key("not_wording"));
    }

    #[test]
    fn references_arrive_with_the_books_and_are_never_given_here() {
        let mut conn = crate::database::open_in_memory().unwrap();
        settings::set(&conn, "next_client_number", "100").unwrap();
        let mut b = book();
        b["business"]["refPrefix"] = json!("PU");
        b["clients"][0]["clientNumber"] = json!(100.0);
        b["clients"][0]["nextLoanNumber"] = json!(2.0);
        b["loans"][0]["loanNumber"] = json!(1.0);
        b["loans"][0]["ref"] = json!("PU-0100-01");
        apply(&mut conn, &snap(b)).unwrap();
        let c = clients::get(&conn, 7).unwrap().unwrap();
        assert_eq!((c.client_number, c.next_loan_number), (Some(100), Some(2)));
        assert_eq!(clients::get(&conn, 9).unwrap().unwrap().client_number, None);
        let l = loans::get(&conn, 3).unwrap().unwrap();
        assert_eq!((l.loan_number, l.reference.as_deref()), (Some(1), Some("PU-0100-01")));
        let s = settings::all(&conn).unwrap();
        assert_eq!(s.get("ref_prefix").map(String::as_str), Some("PU"));
        assert!(!s.contains_key("next_client_number"), "a linked book takes its numbers from the cloud");

        // A cloud before its one-time fill sends none, and nothing stays behind.
        apply(&mut conn, &snap(book())).unwrap();
        assert_eq!(loans::get(&conn, 3).unwrap().unwrap().reference, None);
        assert_eq!(clients::get(&conn, 7).unwrap().unwrap().client_number, None);
        assert!(!settings::all(&conn).unwrap().contains_key("ref_prefix"));
    }

    #[test]
    fn odd_numbers_from_the_cloud_are_left_empty_instead_of_failing_the_copy() {
        let mut conn = crate::database::open_in_memory().unwrap();
        let mut b = book();
        b["clients"][0]["clientNumber"] = json!(0.0);
        b["clients"][0]["nextLoanNumber"] = json!(2.0);
        b["clients"][1]["clientNumber"] = json!(101.0);
        b["loans"][0]["loanNumber"] = json!(-1.0);
        b["loans"][0]["ref"] = json!("PU-0100-01");
        apply(&mut conn, &snap(b)).unwrap();
        assert_eq!(clients::get(&conn, 7).unwrap().unwrap().client_number, None);
        let rosa = clients::get(&conn, 9).unwrap().unwrap();
        assert_eq!((rosa.client_number, rosa.next_loan_number), (None, None), "a number without its counter");
        let l = loans::get(&conn, 3).unwrap().unwrap();
        assert_eq!((l.loan_number, l.reference), (None, None));
    }

    #[test]
    fn the_engine_reads_the_copy() {
        let mut store = Store::in_memory();
        store.apply_cloud(&snap(book())).unwrap();
        let today = chrono::NaiveDate::from_ymd_opt(2026, 3, 10).unwrap();
        let s = store.snapshot().unwrap();
        let sum = s.book.summary(today);
        assert_eq!(sum.contributions, 500000);
        assert_eq!(sum.principal_repaid, 50000);
        assert_eq!(sum.interest_collected, 10000);
        assert_eq!(sum.interest_expenses, 1500);
        assert_eq!(sum.outstanding_principal, 50000);
        assert_eq!(sum.overdue_loans, 1);
        // The cloud already assessed the late fee; checking again adds none.
        assert_eq!(store.refresh(today).unwrap(), 0);
        assert_eq!(store.cloud_link().unwrap().map(|l| l.business_name), Some("Préstamos Uno".into()));
    }

    #[test]
    fn photos_and_this_pcs_preferences_stay() {
        let mut conn = crate::database::open_in_memory().unwrap();
        apply(&mut conn, &snap(book())).unwrap();
        clients::set_photo(&conn, 7, b"jpeg7").unwrap();
        clients::set_photo(&conn, 9, b"jpeg9").unwrap();
        settings::set(&conn, "theme", "dark").unwrap();
        settings::set(&conn, "receipt_loan_footer", "old wording").unwrap();

        let mut next = book();
        next["clients"][0]["fullName"] = json!("Juan P. Pérez");
        next["settings"]["receiptText"] = json!({});
        apply(&mut conn, &snap(next)).unwrap();
        assert_eq!(clients::get(&conn, 7).unwrap().unwrap().full_name, "Juan P. Pérez");
        assert_eq!(clients::photo(&conn, 7).unwrap().as_deref(), Some(&b"jpeg7"[..]));
        assert_eq!(clients::photo(&conn, 9).unwrap(), None, "the cloud has no photo for client 9");
        let s = settings::all(&conn).unwrap();
        assert_eq!(s.get("theme").map(String::as_str), Some("dark"));
        assert!(!s.contains_key("receipt_loan_footer") && !s.contains_key("receipt_payment_footer"));

        // A client deleted in the cloud goes, with its photo.
        let mut next = book();
        next["clients"].as_array_mut().unwrap().remove(1);
        apply(&mut conn, &snap(next)).unwrap();
        assert_eq!(count(&conn, "clients"), 1);
    }

    #[test]
    fn a_copy_that_doesnt_fit_changes_nothing() {
        let mut conn = crate::database::open_in_memory().unwrap();
        apply(&mut conn, &snap(book())).unwrap();
        let mut bad = book();
        bad["capital"][0]["amount"] = json!(700000.0);
        bad["payments"][0]["interest"] = json!(9000.0); // no longer adds up to the payment
        let err = apply(&mut conn, &snap(bad)).unwrap_err();
        assert!(format!("{err:#}").contains("payment 12"), "{err:#}");
        let amount: i64 = conn.query_row("SELECT amount FROM capital_transactions", [], |r| r.get(0)).unwrap();
        assert_eq!((amount, count(&conn, "payments")), (500000, 1));
    }

    #[test]
    fn only_its_own_business_and_never_local_books() {
        let mut conn = crate::database::open_in_memory().unwrap();
        apply(&mut conn, &snap(book())).unwrap();
        let mut other = book();
        other["business"]["_id"] = json!("biz2");
        assert!(apply(&mut conn, &snap(other)).is_err());

        let mut local = crate::database::open_in_memory().unwrap();
        local.execute("INSERT INTO clients (full_name, notes, created_at) VALUES ('Mine', '', 'x')", []).unwrap();
        assert!(apply(&mut local, &snap(book())).is_err());
        assert_eq!(count(&local, "loans"), 0);
    }

    #[test]
    fn linked_files_live_in_the_cloud_folder() {
        let p = path_for("k57abc123").unwrap();
        assert!(p.ends_with("cloud/k57abc123.db"), "{}", p.display());
        assert!(path_for("../x").is_err() && path_for("").is_err());
    }

    #[test]
    fn admins_keep_id_photos_encrypted_and_others_none() {
        let mut store = Store::in_memory();
        let mut b = book();
        b["settings"]["logoUrl"] = json!("https://files.example/logo1");
        let s = snap(b.clone());
        store.apply_cloud(&s).unwrap();
        let want = store.cloud_downloads(&s).unwrap();
        let photo = Download::Photo { client: "c7".into(), version: 2 };
        let logo = Download::Logo { url: "https://files.example/logo1".into() };
        assert_eq!(want, [photo.clone(), logo.clone()]);

        let picture = crate::services::picture::tests::png(40, 30);
        store.save_download(&photo, &picture).unwrap();
        store.save_download(&logo, &picture).unwrap();
        assert!(store.cloud_downloads(&s).unwrap().is_empty(), "nothing new to fetch");
        let kept = clients::photo(store.conn(), 7).unwrap().unwrap();
        assert!(!kept.starts_with(&[0xFF, 0xD8]), "kept encrypted");
        assert!(store.client_photo(7).unwrap().unwrap().starts_with(&[0xFF, 0xD8]), "shown as JPEG");
        assert!(store.snapshot().unwrap().logo.is_some());

        // A new version of the client (the photo changed) is fetched again.
        b["clients"][0]["version"] = json!(3.0);
        let s = snap(b.clone());
        store.apply_cloud(&s).unwrap();
        assert_eq!(store.cloud_downloads(&s).unwrap(), [Download::Photo { client: "c7".into(), version: 3 }]);

        // No longer an admin: the photos go and none are fetched; the logo stays.
        b["me"]["role"] = json!("collector");
        let s = snap(b.clone());
        store.apply_cloud(&s).unwrap();
        assert_eq!(store.client_photo(7).unwrap(), None);
        assert!(store.cloud_downloads(&s).unwrap().is_empty());
        store.save_download(&photo, &picture).unwrap();
        assert_eq!(store.client_photo(7).unwrap(), None, "a late download isn't kept");

        // The logo removed in the cloud goes here too.
        b["settings"]["logoUrl"] = json!(null);
        store.apply_cloud(&snap(b)).unwrap();
        assert!(store.snapshot().unwrap().logo.is_none());
    }

    #[test]
    fn signing_out_forgets_the_photos() {
        let mut store = Store::in_memory();
        let s = snap(book());
        store.apply_cloud(&s).unwrap();
        store.save_download(&Download::Photo { client: "c7".into(), version: 2 }, &crate::services::picture::tests::png(20, 20)).unwrap();
        store.forget_cloud_photos().unwrap();
        assert_eq!(store.client_photo(7).unwrap(), None);
        assert_eq!(store.cloud_downloads(&s).unwrap().len(), 1);
    }

    #[test]
    fn only_records_saved_here_since_the_copy_are_not_in_the_cloud() {
        let mut conn = crate::database::open_in_memory().unwrap();
        apply(&mut conn, &snap(book())).unwrap();
        for e in [Entity::Client, Entity::Payment, Entity::Entry] {
            assert!(not_in_cloud(&conn, e).unwrap().is_empty(), "{}", e.key());
        }
        // A client saved on this PC and not yet in the cloud's copy.
        let new = clients::insert(&conn, &clients::ClientInput { full_name: "Nuevo".into(), ..Default::default() }).unwrap();
        assert_eq!(not_in_cloud(&conn, Entity::Client).unwrap(), [new].into());
        assert!(not_in_cloud(&conn, Entity::Payment).unwrap().is_empty());
        // The next copy has it, so the mark goes.
        let mut b = book();
        b["clients"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "_id": "c-new", "recordNo": new as f64, "fullName": "Nuevo", "phone": "", "email": "", "idNumber": "",
            "address": "", "notes": "", "hasPhoto": false, "createdAt": 1767225600000.0, "version": 1.0 }));
        apply(&mut conn, &snap(b)).unwrap();
        assert!(not_in_cloud(&conn, Entity::Client).unwrap().is_empty());
    }

    #[test]
    fn books_kept_only_on_this_pc_have_nothing_pending() {
        let mut s = Store::in_memory();
        s.create_client(&clients::ClientInput { full_name: "Nuevo".into(), ..Default::default() }).unwrap();
        assert!(s.not_in_cloud(Entity::Client).unwrap().is_empty());
    }

    #[test]
    fn payments_and_entries_saved_here_are_found_in_their_own_tables() {
        let mut conn = crate::database::open_in_memory().unwrap();
        apply(&mut conn, &snap(book())).unwrap();
        conn.execute("DELETE FROM remote_ids WHERE entity IN ('payment', 'entry')", []).unwrap();
        assert_eq!(not_in_cloud(&conn, Entity::Payment).unwrap(), [12].into());
        assert_eq!(not_in_cloud(&conn, Entity::Entry).unwrap(), [4].into());
        assert!(not_in_cloud(&conn, Entity::Client).unwrap().is_empty());
        // Late fees, loans and capital are never asked about.
        assert!(not_in_cloud(&conn, Entity::Loan).unwrap().is_empty());
    }

    fn book_as(role: &str) -> Snapshot {
        let mut b = book();
        b["me"]["role"] = json!(role);
        snap(b)
    }

    #[test]
    fn every_role_can_be_stored_and_read_back() {
        for role in Role::ALL {
            let mut conn = crate::database::open_in_memory().unwrap();
            apply(&mut conn, &book_as(role.key())).unwrap_or_else(|e| panic!("{}: {e:#}", role.key()));
            assert_eq!(link(&conn).unwrap().unwrap().role, role, "{}", role.key());
        }
    }

    #[test]
    fn a_copy_that_says_viewer_reads_as_accountant() {
        let mut conn = crate::database::open_in_memory().unwrap();
        apply(&mut conn, &book_as("viewer")).unwrap();
        assert_eq!(link(&conn).unwrap().unwrap().role, Role::Accountant);
    }
}
