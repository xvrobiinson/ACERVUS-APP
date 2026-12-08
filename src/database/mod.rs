//! SQLite storage: connection setup, versioned migrations, backup/restore.

pub mod repositories;

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use rusqlite::{Connection, OpenFlags, params};

/// Ordered, append-only list of migrations. Never edit a shipped migration;
/// add a new one instead.
const MIGRATIONS: &[(i64, &str)] = &[
    (1, include_str!("migrations/0001_init.sql")),
    (2, include_str!("migrations/0002_period_rate_loans.sql")),
    (3, include_str!("migrations/0003_editable_records.sql")),
    (4, include_str!("migrations/0004_installment_loans.sql")),
    (5, include_str!("migrations/0005_client_identity.sql")),
    (6, include_str!("migrations/0006_income_entries.sql")),
    (7, include_str!("migrations/0007_cloud_sync.sql")),
    (8, include_str!("migrations/0008_paid_with.sql")),
    (9, include_str!("migrations/0009_loan_choices.sql")),
    (10, include_str!("migrations/0010_sync_roles.sql")),
    (11, include_str!("migrations/0011_outbox_sent.sql")),
    (12, include_str!("migrations/0012_restore_epoch.sql")),
    (13, include_str!("migrations/0013_split_choice.sql")),
    (14, include_str!("migrations/0014_loan_references.sql")),
];

/// Migrations that rebuild tables and must run with foreign keys disabled.
const REBUILDS: &[i64] = &[2, 4, 6];

pub const SCHEMA_VERSION: i64 = 14;

/// The tables every Acervus database has had since version 1 (backups
/// from older versions are upgraded after they are restored).
const REQUIRED_TABLES: &[&str] = &[
    "schema_migrations",
    "app_settings",
    "clients",
    "loans",
    "payments",
    "payment_allocations",
    "capital_transactions",
    "loan_status_events",
];

/// The app's folder under `%LOCALAPPDATA%` (data, backups, receipts, cloud
/// copies and logs).
const APP_FOLDER: [&str; 2] = ["VZ Labs", "Acervus"];
/// Where the folder was before 0.9.
const LEGACY_FOLDER: &str = "VZFinance";

/// The app's folder inside `base` (`%LOCALAPPDATA%`): `VZ Labs\Acervus`,
/// or the old `VZFinance` while it could not be moved yet, so the data is
/// always found.
pub fn app_folder_in(base: &Path) -> PathBuf {
    let new = APP_FOLDER.iter().fold(base.to_path_buf(), |p, part| p.join(part));
    let old = base.join(LEGACY_FOLDER);
    if !new.exists() && old.exists() { old } else { new }
}

/// `%LOCALAPPDATA%\VZ Labs\Acervus` (see [`app_folder_in`]).
pub fn app_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|base| app_folder_in(&base))
}

/// Moves the pre-0.9 `VZFinance` folder to `VZ Labs\Acervus`, once. Returns
/// whether it moved. When it can't (an older copy of the app still has the
/// files open), the old folder stays in use and the move is tried again at
/// the next start.
pub fn move_legacy_folder(base: &Path) -> Result<bool> {
    let new = APP_FOLDER.iter().fold(base.to_path_buf(), |p, part| p.join(part));
    let old = base.join(LEGACY_FOLDER);
    if new.exists() || !old.exists() {
        return Ok(false);
    }
    if let Some(parent) = new.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("Could not create {}", parent.display()))?;
    }
    std::fs::rename(&old, &new).with_context(|| format!("Could not move {} to {}", old.display(), new.display()))?;
    Ok(true)
}

/// Whether `ACERVUS_DB` points this run at another database (development,
/// demos and tests), so the real app folder must not be touched.
pub fn uses_custom_db() -> bool {
    custom_db().is_some()
}

fn custom_db() -> Option<PathBuf> {
    std::env::var_os("ACERVUS_DB").filter(|p| !p.is_empty()).map(PathBuf::from)
}

/// `%LOCALAPPDATA%\VZ Labs\Acervus\data\portfolio.db`, or `ACERVUS_DB` when
/// set (used for development and demos so real data is never touched).
pub fn default_db_path() -> Result<PathBuf> {
    if let Some(p) = custom_db() {
        return Ok(p);
    }
    let dir = app_dir().context("Could not locate the local application data folder")?;
    Ok(dir.join("data").join("portfolio.db"))
}

pub fn open(path: &Path) -> Result<Connection> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("Could not create {}", dir.display()))?;
    }
    let mut conn = Connection::open(path).with_context(|| format!("Could not open {}", path.display()))?;
    configure(&conn)?;
    let current = schema_version(&conn)?;
    if current > 0 && current < SCHEMA_VERSION {
        // Keep a copy of the data exactly as it was before the upgrade.
        let dir = path.parent().and_then(Path::parent).unwrap_or(Path::new(".")).join("backups");
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let copy = dir.join(format!("before-upgrade-v{current}-{stamp}.db"));
        backup_to(&conn, &copy).context("Could not save a copy of your data before upgrading it")?;
        log::info!("saved pre-upgrade copy (schema {current})");
    }
    migrate(&mut conn)?;
    Ok(conn)
}

pub fn open_in_memory() -> Result<Connection> {
    let mut conn = Connection::open_in_memory()?;
    configure(&conn)?;
    migrate(&mut conn)?;
    Ok(conn)
}

fn configure(conn: &Connection) -> Result<()> {
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    // WAL keeps readers and the writer from blocking each other and survives
    // crashes well. In-memory databases report "memory" and that is fine.
    let _mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    let fk: i64 = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?;
    if fk != 1 {
        bail!("SQLite foreign key enforcement is unavailable");
    }
    Ok(())
}

pub fn schema_version(conn: &Connection) -> Result<i64> {
    let exists: bool =
        conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_migrations')", [], |r| r.get(0))?;
    if !exists {
        return Ok(0);
    }
    Ok(conn.query_row("SELECT COALESCE(MAX(version), 0) FROM schema_migrations", [], |r| r.get(0))?)
}

pub fn migrate(conn: &mut Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version    INTEGER PRIMARY KEY NOT NULL,
            applied_at TEXT NOT NULL
        ) STRICT;",
    )?;
    let mut current = schema_version(conn)?;
    if current > SCHEMA_VERSION {
        bail!(
            "This database was created by a newer version of Acervus (schema {current}). \
             Update the app to open it; nothing was changed."
        );
    }
    if current == 13 && has_column(conn, "clients", "client_number")? && !has_column(conn, "payments", "split_choice")? {
        repair_pre_release_v2(conn)?;
        current = 14;
    }
    for (version, sql) in MIGRATIONS.iter().filter(|(v, _)| *v > current) {
        let rebuild = REBUILDS.contains(version);
        if rebuild {
            // Required by SQLite's table-rebuild procedure; cannot be changed
            // inside a transaction.
            conn.pragma_update(None, "foreign_keys", "OFF")?;
        }
        let result = (|| -> Result<()> {
            let tx = conn.transaction()?;
            tx.execute_batch(sql).with_context(|| format!("Migration {version} failed"))?;
            if rebuild {
                let broken: i64 = tx.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0))?;
                if broken > 0 {
                    bail!("Migration {version} would leave {broken} broken references; nothing was changed");
                }
            }
            tx.execute("INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)", params![version, now_timestamp()])?;
            tx.commit()?;
            Ok(())
        })();
        if rebuild {
            conn.pragma_update(None, "foreign_keys", "ON")?;
        }
        result?;
        log::info!("applied migration {version}");
    }
    Ok(())
}

/// A pre-release v2 build (V2 slice 4, never published) numbered the loan
/// references 13 before 0.17.2 took 13 for the split choice. Such a file has
/// the references and no split column: it gets the split column and is
/// recorded as 14, so the references never run twice.
fn repair_pre_release_v2(conn: &mut Connection) -> Result<()> {
    let split = MIGRATIONS.iter().find(|(v, _)| *v == 13).map(|(_, sql)| *sql).context("Migration 13 is missing")?;
    let tx = conn.transaction()?;
    tx.execute_batch(split).context("Migration 13 failed on a file from a pre-release build")?;
    tx.execute("INSERT INTO schema_migrations (version, applied_at) VALUES (14, ?1)", [now_timestamp()])?;
    tx.commit()?;
    log::info!("added the split choice to a pre-release file (schema 13 to 14)");
    Ok(())
}

fn has_column(conn: &Connection, table: &str, column: &str) -> Result<bool> {
    Ok(conn.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)", [table, column], |r| r.get(0))?)
}

pub fn now_timestamp() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Writes a consistent copy of the live database to `dest` using SQLite's
/// online backup API, then verifies the copy.
pub fn backup_to(conn: &Connection, dest: &Path) -> Result<()> {
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = dest.with_extension("partial");
    let _ = std::fs::remove_file(&tmp);
    {
        let mut out = Connection::open(&tmp)?;
        let backup = rusqlite::backup::Backup::new(conn, &mut out)?;
        backup.run_to_completion(256, std::time::Duration::from_millis(0), None)?;
    }
    // A backup file must be a self-contained single file.
    {
        let out = Connection::open(&tmp)?;
        out.pragma_update(None, "journal_mode", "DELETE")?;
    }
    validate_backup(&tmp).context("The backup could not be verified")?;
    std::fs::rename(&tmp, dest).with_context(|| format!("Could not write {}", dest.display()))?;
    Ok(())
}

/// Summary of a validated backup file, shown before a restore.
#[derive(Clone, Debug)]
pub struct BackupInfo {
    pub schema_version: i64,
    pub clients: i64,
    pub loans: i64,
    pub payments: i64,
}

/// Opens `path` read-only and checks that it is an intact Acervus
/// database this version can use.
pub fn validate_backup(path: &Path) -> Result<BackupInfo> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .context("The file is not a readable SQLite database")?;
    let integrity: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0)).context("The file is not a SQLite database")?;
    if integrity != "ok" {
        bail!("The database failed its integrity check: {integrity}");
    }
    for table in REQUIRED_TABLES {
        let exists: bool =
            conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)", [table], |r| r.get(0))?;
        if !exists {
            bail!("This is not an Acervus database (missing table {table})");
        }
    }
    let version = schema_version(&conn)?;
    if version > SCHEMA_VERSION {
        bail!("This backup was made by a newer version of Acervus (schema {version})");
    }
    let fk_problems: i64 = conn.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0))?;
    if fk_problems > 0 {
        bail!("The backup has {fk_problems} broken references");
    }
    let count = |t: &str| -> Result<i64> { Ok(conn.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))?) };
    Ok(BackupInfo { schema_version: version, clients: count("clients")?, loans: count("loans")?, payments: count("payments")? })
}

/// Replaces the live database with a validated backup. A safety copy of the
/// current data is written first and its path returned.
pub fn restore_from(conn: &mut Connection, source: &Path, safety_dir: &Path) -> Result<PathBuf> {
    validate_backup(source)?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let safety = safety_dir.join(format!("before-restore-{stamp}.db"));
    backup_to(conn, &safety).context("Could not save a safety copy of the current data")?;
    conn.restore(rusqlite::MAIN_DB, source, None::<fn(rusqlite::backup::Progress)>).context("Restore failed; your data was not changed")?;
    configure(conn)?;
    migrate(conn)?;
    Ok(safety)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_folder_moves_once_with_everything_in_it() {
        let base = tempfile::tempdir().unwrap();
        let old = base.path().join("VZFinance");
        std::fs::create_dir_all(old.join("data")).unwrap();
        std::fs::write(old.join("data").join("portfolio.db"), b"book").unwrap();
        // Before the move the old folder is the one in use.
        assert_eq!(app_folder_in(base.path()), old);

        assert!(move_legacy_folder(base.path()).unwrap());
        let new = base.path().join("VZ Labs").join("Acervus");
        assert_eq!(app_folder_in(base.path()), new);
        assert_eq!(std::fs::read(new.join("data").join("portfolio.db")).unwrap(), b"book");
        assert!(!old.exists());
        // Nothing left to move.
        assert!(!move_legacy_folder(base.path()).unwrap());
    }

    #[test]
    fn an_existing_new_folder_is_never_overwritten() {
        let base = tempfile::tempdir().unwrap();
        let (old, new) = (base.path().join("VZFinance"), base.path().join("VZ Labs").join("Acervus"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join("keep"), b"new").unwrap();
        assert!(!move_legacy_folder(base.path()).unwrap());
        assert_eq!(std::fs::read(new.join("keep")).unwrap(), b"new");
        assert!(old.exists());
        assert_eq!(app_folder_in(base.path()), new);
    }

    #[test]
    fn a_fresh_install_uses_the_new_folder() {
        let base = tempfile::tempdir().unwrap();
        assert!(!move_legacy_folder(base.path()).unwrap());
        assert_eq!(app_folder_in(base.path()), base.path().join("VZ Labs").join("Acervus"));
    }

    #[test]
    fn migrates_fresh_and_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.db");
        let conn = open(&path).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        drop(conn);
        let conn = open(&path).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        let mode: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    fn refuses_newer_schema() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO schema_migrations VALUES (99, 'x')", []).unwrap();
        let err = migrate(&mut conn).unwrap_err();
        assert!(err.to_string().contains("newer version"));
    }

    #[test]
    fn constraints_reject_bad_rows() {
        let conn = open_in_memory().unwrap();
        assert!(conn.execute("INSERT INTO clients (full_name, created_at) VALUES ('  ', 'x')", []).is_err());
        conn.execute("INSERT INTO clients (full_name, created_at) VALUES ('Ana Ruiz', 'x')", []).unwrap();
        let insert = |client: i64, rate: i64, freq: &str, method: &str, installments: Option<i64>| {
            conn.execute(
                "INSERT INTO loans (client_id, principal, period_rate, interest_period, frequency, method, installments, start_date, created_at)
                 VALUES (?1, 100000, ?2, 'monthly', ?3, ?4, ?5, '2026-01-01', 'x')",
                params![client, rate, freq, method, installments],
            )
        };
        assert!(insert(1, 100_000, "monthly", "interest_only", None).is_ok());
        assert!(insert(1, 100_000, "weekly", "declining", Some(5)).is_ok());
        assert!(insert(1, 2_000_000, "monthly", "interest_only", None).is_err(), "rate above 100%");
        assert!(insert(1, 100_000, "yearly", "interest_only", None).is_err(), "unknown frequency");
        assert!(insert(1, 100_000, "monthly", "declining", None).is_err(), "installment loans need a count");
        assert!(insert(1, 100_000, "monthly", "interest_only", Some(5)).is_err(), "interest-only loans have no count");
        assert!(insert(42, 100_000, "monthly", "interest_only", None).is_err(), "foreign keys are enforced");
        // One late fee per installment.
        conn.execute("INSERT INTO late_fees VALUES (1, 1, '2026-02-02', 100, 50000, 5, NULL, '', 'x', 'x')", []).unwrap();
        assert!(conn.execute("INSERT INTO late_fees VALUES (1, 1, '2026-02-02', 100, 50000, 5, NULL, '', 'x', 'x')", []).is_err());
    }

    #[test]
    fn upgrades_a_version_5_database_keeping_every_cash_entry() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY NOT NULL, applied_at TEXT NOT NULL) STRICT;")
            .unwrap();
        for (v, sql) in &MIGRATIONS[..5] {
            conn.execute_batch(sql).unwrap();
            conn.execute("INSERT INTO schema_migrations VALUES (?1, 'x')", [v]).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO cash_entries (kind, account, amount, occurred_on, description, created_at) VALUES
               ('expense', 'interest', 5000, '2026-02-01', 'Repair', 'x'),
               ('transfer', 'interest', 7000, '2026-02-02', '', 'x'),
               ('adjustment', 'capital', -300, '2026-02-03', 'Count', 'x');",
        )
        .unwrap();
        assert!(conn.execute("INSERT INTO cash_entries (kind, account, amount, occurred_on, created_at) VALUES ('income', 'interest', 1, '2026-02-04', 'x')", []).is_err());
        migrate(&mut conn).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        let rows: Vec<(i64, String, String, i64, String)> = conn
            .prepare("SELECT id, kind, account, amount, description FROM cash_entries ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            rows,
            vec![
                (1, "expense".into(), "interest".into(), 5000, "Repair".into()),
                (2, "transfer".into(), "interest".into(), 7000, String::new()),
                (3, "adjustment".into(), "capital".into(), -300, "Count".into()),
            ]
        );
        // Income is now allowed; nonsense still isn't.
        conn.execute("INSERT INTO cash_entries (kind, account, amount, occurred_on, description, created_at) VALUES ('income', 'interest', 100, '2026-02-04', 'Rent', 'x')", []).unwrap();
        assert!(conn.execute("INSERT INTO cash_entries (kind, account, amount, occurred_on, created_at) VALUES ('gift', 'interest', 1, '2026-02-04', 'x')", []).is_err());
        assert!(conn.execute("INSERT INTO cash_entries (kind, account, amount, occurred_on, created_at) VALUES ('income', 'interest', -1, '2026-02-04', 'x')", []).is_err());
    }

    #[test]
    fn upgrades_a_version_3_database_with_loans_and_payments() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY NOT NULL, applied_at TEXT NOT NULL) STRICT;")
            .unwrap();
        for (v, sql) in &MIGRATIONS[..3] {
            conn.execute_batch(sql).unwrap();
            conn.execute("INSERT INTO schema_migrations VALUES (?1, 'x')", [v]).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO clients (full_name, created_at) VALUES ('Ana Ruiz', 'x');
             INSERT INTO loans (client_id, principal, period_rate, frequency, start_date, created_at)
               VALUES (1, 100000, 100000, 'biweekly', '2026-01-01', 'x');
             INSERT INTO payments (loan_id, paid_on, amount, created_at) VALUES (1, '2026-01-16', 10000, 'x');
             INSERT INTO payment_allocations (payment_id, principal, interest, fee) VALUES (1, 0, 10000, 0);
             INSERT INTO change_log (entity, entity_id, action, created_at) VALUES ('loan', 1, 'update', 'x');",
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        let row: (String, String, String, Option<i64>) = conn
            .query_row("SELECT interest_period, frequency, method, installments FROM loans WHERE id = 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .unwrap();
        assert_eq!(row, ("biweekly".into(), "biweekly".into(), "interest_only".into(), None));
        let mode: String = conn.query_row("SELECT allocation_mode FROM payments WHERE id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(mode, "auto");
        let changes: i64 = conn.query_row("SELECT COUNT(*) FROM change_log", [], |r| r.get(0)).unwrap();
        assert_eq!(changes, 1);
        let broken: i64 = conn.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).unwrap();
        assert_eq!(broken, 0);
    }

    #[test]
    fn upgrades_a_version_4_database_and_keeps_every_client_and_payment() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY NOT NULL, applied_at TEXT NOT NULL) STRICT;")
            .unwrap();
        for (v, sql) in &MIGRATIONS[..4] {
            conn.execute_batch(sql).unwrap();
            conn.execute("INSERT INTO schema_migrations VALUES (?1, 'x')", [v]).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO clients (full_name, phone, created_at) VALUES ('Ana Ruiz', '809', 'x');
             INSERT INTO loans (client_id, principal, period_rate, interest_period, frequency, method, start_date, created_at)
               VALUES (1, 100000, 100000, 'monthly', 'monthly', 'interest_only', '2026-01-01', 'x');
             INSERT INTO payments (loan_id, paid_on, amount, created_at) VALUES (1, '2026-02-01', 10000, 'x');
             INSERT INTO payment_allocations (payment_id, principal, interest, fee) VALUES (1, 0, 10000, 0);",
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        let c = repositories::clients::get(&conn, 1).unwrap().unwrap();
        assert_eq!(
            (c.full_name.as_str(), c.phone.as_deref(), c.id_number, c.address, c.has_photo),
            ("Ana Ruiz", Some("809"), None, None, false)
        );
        let paid: i64 = conn.query_row("SELECT SUM(amount) FROM payments WHERE loan_id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(paid, 10000);
        assert!(conn.execute("UPDATE clients SET id_number = ?1 WHERE id = 1", [&"9".repeat(41)]).is_err(), "ID numbers are limited");
    }

    #[test]
    fn upgrades_a_version_1_database_and_keeps_a_copy() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        std::fs::create_dir_all(&data).unwrap();
        let path = data.join("portfolio.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY NOT NULL, applied_at TEXT NOT NULL) STRICT;")
                .unwrap();
            conn.execute_batch(MIGRATIONS[0].1).unwrap();
            conn.execute_batch(
                "INSERT INTO schema_migrations VALUES (1, 'x');
                 INSERT INTO clients (full_name, created_at) VALUES ('Ana Ruiz', 'x');
                 INSERT INTO loans (client_id, principal, annual_rate, method, frequency, term_count, start_date, maturity_date, created_at)
                   VALUES (1, 100000, 1200000, 'interest_only', 'monthly', 6, '2026-01-01', '2026-07-01', 'x');
                 INSERT INTO loan_schedules (loan_id, seq, due_date, principal, interest) VALUES (1, 1, '2026-02-01', 0, 10000);
                 INSERT INTO payments (loan_id, paid_on, amount, created_at) VALUES (1, '2026-02-01', 10000, 'x');
                 INSERT INTO payment_allocations (payment_id, principal, interest, fee) VALUES (1, 0, 10000, 0);",
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        let (rate, freq): (i64, String) =
            conn.query_row("SELECT period_rate, frequency FROM loans WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((rate, freq.as_str()), (100_000, "monthly"));
        let payments: i64 = conn.query_row("SELECT COUNT(*) FROM payments WHERE loan_id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(payments, 1);
        let fk: i64 = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0)).unwrap();
        assert_eq!(fk, 1);
        let copies: Vec<_> = std::fs::read_dir(dir.path().join("backups")).unwrap().collect();
        assert_eq!(copies.len(), 1);
    }

    #[test]
    fn backup_and_restore_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = open(&dir.path().join("live.db")).unwrap();
        conn.execute("INSERT INTO clients (full_name, created_at) VALUES ('Ana Ruiz', 'x')", []).unwrap();
        let backup = dir.path().join("backup.db");
        backup_to(&conn, &backup).unwrap();
        let info = validate_backup(&backup).unwrap();
        assert_eq!(info.clients, 1);

        conn.execute("INSERT INTO clients (full_name, created_at) VALUES ('Later Client', 'x')", []).unwrap();
        let safety = restore_from(&mut conn, &backup, dir.path()).unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM clients", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        assert_eq!(validate_backup(&safety).unwrap().clients, 2);
    }

    #[test]
    fn upgrades_a_version_9_database_so_every_role_can_be_stored() {
        use crate::sync::{replica, wire::Role};
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY NOT NULL, applied_at TEXT NOT NULL) STRICT;")
            .unwrap();
        for (v, sql) in &MIGRATIONS[..9] {
            conn.execute_batch(sql).unwrap();
            conn.execute("INSERT INTO schema_migrations VALUES (?1, 'x')", [v]).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO sync_state (id, business_id, business_name, timezone, user_id, role, today, settings_version, language, applied_at)
               VALUES (1, 'biz1', 'Uno', 'America/Santo_Domingo', 'u1', 'viewer', '2026-03-10', 7, 'en', '2026-03-10T10:00:00Z');
             INSERT INTO clients (id, full_name, created_at) VALUES (7, 'Juan', 'x');
             INSERT INTO remote_ids (entity, local_id, seq, remote_id, version) VALUES ('client', 7, 0, 'c7', 2);",
        )
        .unwrap();
        let state = |conn: &Connection| -> String {
            conn.query_row(
                "SELECT id || '|' || business_id || '|' || business_name || '|' || timezone || '|' || user_id || '|' || role || '|' || today
                        || '|' || settings_version || '|' || language || '|' || applied_at FROM sync_state",
                [],
                |r| r.get(0),
            )
            .unwrap()
        };
        let before = state(&conn);
        migrate(&mut conn).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        assert_eq!(SCHEMA_VERSION, 14);
        assert_eq!(state(&conn), before);
        let remote: (String, i64) = conn
            .query_row("SELECT remote_id, version FROM remote_ids WHERE entity = 'client' AND local_id = 7", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(remote, ("c7".into(), 2));
        assert_eq!(repositories::clients::get(&conn, 7).unwrap().unwrap().full_name, "Juan");
        assert_eq!(replica::link(&conn).unwrap().unwrap().role, Role::Accountant);

        let mut owner = replica::tests::book();
        owner["me"]["role"] = serde_json::json!("owner");
        replica::apply(&mut conn, &replica::tests::snap(owner)).unwrap();
        assert_eq!(replica::link(&conn).unwrap().unwrap().role, Role::Owner);
        assert!(conn.execute("UPDATE sync_state SET role = 'boss'", []).is_err(), "unknown roles are still refused");
    }

    #[test]
    fn upgrades_a_version_10_database_with_its_records_not_numbered_yet() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY NOT NULL, applied_at TEXT NOT NULL) STRICT;")
            .unwrap();
        for (v, sql) in &MIGRATIONS[..10] {
            conn.execute_batch(sql).unwrap();
            conn.execute("INSERT INTO schema_migrations VALUES (?1, 'x')", [v]).unwrap();
        }
        conn.execute("INSERT INTO clients (id, full_name, created_at) VALUES (7, 'Juan', 'x')", []).unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        let c = repositories::clients::get(&conn, 7).unwrap().unwrap();
        assert_eq!((c.full_name.as_str(), c.client_number, c.next_loan_number), ("Juan", None, None));
        assert!(conn.execute("UPDATE clients SET client_number = 0", []).is_err(), "numbers start at 1");
    }

    /// A database at `upto` as the published builds leave it.
    fn made_up_to(upto: usize) -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY NOT NULL, applied_at TEXT NOT NULL) STRICT;")
            .unwrap();
        for (v, sql) in &MIGRATIONS[..upto] {
            conn.execute_batch(sql).unwrap();
            conn.execute("INSERT INTO schema_migrations VALUES (?1, 'x')", [v]).unwrap();
        }
        conn
    }

    fn versions(conn: &Connection) -> Vec<i64> {
        let mut st = conn.prepare("SELECT version FROM schema_migrations WHERE version > 11 ORDER BY version").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    }

    /// 0.17.1 (12) and 0.17.2 (13, the split choice) both reach 14 with the
    /// split choice and the loan references, each run once.
    #[test]
    fn books_from_0_17_1_and_0_17_2_get_both_new_columns() {
        assert_eq!(MIGRATIONS.iter().map(|(v, _)| *v).collect::<Vec<_>>(), (1..=SCHEMA_VERSION).collect::<Vec<_>>());
        for upto in [12, 13] {
            let mut conn = made_up_to(upto);
            conn.execute("INSERT INTO clients (id, full_name, created_at) VALUES (7, 'Juan', 'x')", []).unwrap();
            migrate(&mut conn).unwrap();
            assert_eq!(versions(&conn), [12, 13, 14], "from {upto}");
            assert!(has_column(&conn, "payments", "split_choice").unwrap() && has_column(&conn, "loans", "ref").unwrap());
            assert_eq!(repositories::clients::get(&conn, 7).unwrap().unwrap().full_name, "Juan");
            migrate(&mut conn).unwrap();
            assert_eq!(versions(&conn), [12, 13, 14], "a second start changes nothing");
        }
    }

    /// A file a pre-release v2 build left at 13 with the loan references
    /// (before 0.17.2 took 13) gets the split choice and keeps its numbers.
    #[test]
    fn a_pre_release_file_numbered_13_gets_the_split_choice() {
        let mut conn = made_up_to(12);
        let refs = MIGRATIONS.iter().find(|(v, _)| *v == 14).unwrap().1;
        conn.execute_batch(refs).unwrap();
        conn.execute("INSERT INTO schema_migrations VALUES (13, 'x')", []).unwrap();
        conn.execute("INSERT INTO clients (id, full_name, created_at, client_number) VALUES (7, 'Juan', 'x', 128)", []).unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(versions(&conn), [12, 13, 14]);
        assert!(has_column(&conn, "payments", "split_choice").unwrap());
        assert_eq!(repositories::clients::get(&conn, 7).unwrap().unwrap().client_number, Some(128));
        migrate(&mut conn).unwrap();
        assert_eq!(versions(&conn), [12, 13, 14]);
    }

    #[test]
    fn rejects_foreign_files() {
        let dir = tempfile::tempdir().unwrap();
        let junk = dir.path().join("junk.db");
        std::fs::write(&junk, b"not a database at all, just text").unwrap();
        assert!(validate_backup(&junk).is_err());
        let other = dir.path().join("other.db");
        Connection::open(&other).unwrap().execute_batch("CREATE TABLE t (x)").unwrap();
        assert!(validate_backup(&other).unwrap_err().to_string().contains("not an Acervus database"));
    }

    #[test]
    fn upgrades_a_version_10_database_keeping_every_queued_change() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY NOT NULL, applied_at TEXT NOT NULL) STRICT;")
            .unwrap();
        for (v, sql) in &MIGRATIONS[..10] {
            conn.execute_batch(sql).unwrap();
            conn.execute("INSERT INTO schema_migrations VALUES (?1, 'x')", [v]).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO outbox (op_id, kind, args, created_at) VALUES ('desktop-1', 'payments:record', '{\"opId\":\"desktop-1\"}', 't1');
             INSERT INTO outbox (op_id, kind, args, created_at, refused_at, error) VALUES ('desktop-2', 'loans:create', '{}', 't2', 't3', '{\"code\":\"stale\"}');",
        )
        .unwrap();
        let rows = |conn: &Connection| -> Vec<String> {
            let mut st = conn.prepare("SELECT id || '|' || op_id || '|' || kind || '|' || args || '|' || created_at || '|' || ifnull(refused_at, '-') || '|' || error FROM outbox ORDER BY id").unwrap();
            st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
        };
        let before = rows(&conn);
        migrate(&mut conn).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        assert_eq!(rows(&conn), before, "ids, arguments, refusals unchanged");
        let marked: i64 = conn.query_row("SELECT COUNT(*) FROM outbox WHERE sent_at IS NOT NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(marked, 0, "none is taken for sent");
    }

    /// B3 W11: books from 0.16.x keep their link and every queued change, and
    /// have no restore counter until a copy with one arrives.
    #[test]
    fn upgrades_a_version_11_database_with_no_restore_counter_yet() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY NOT NULL, applied_at TEXT NOT NULL) STRICT;")
            .unwrap();
        for (v, sql) in &MIGRATIONS[..11] {
            conn.execute_batch(sql).unwrap();
            conn.execute("INSERT INTO schema_migrations VALUES (?1, 'x')", [v]).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO sync_state (id, business_id, business_name, timezone, user_id, role, today, settings_version, language, applied_at)
               VALUES (1, 'biz1', 'Uno', 'America/Santo_Domingo', 'u1', 'owner', '2026-03-10', 7, 'en', '2026-03-10T10:00:00Z');
             INSERT INTO outbox (op_id, kind, args, created_at, sent_at) VALUES ('desktop-1', 'clients:create', '{\"opId\":\"desktop-1\"}', 't1', 't2');",
        )
        .unwrap();
        let rows = |conn: &Connection| -> Vec<String> {
            let mut st = conn
                .prepare(
                    "SELECT business_id || '|' || role || '|' || settings_version || '|' || applied_at FROM sync_state
                     UNION ALL SELECT op_id || '|' || kind || '|' || args || '|' || sent_at FROM outbox",
                )
                .unwrap();
            st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
        };
        let before = rows(&conn);
        migrate(&mut conn).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        assert_eq!(rows(&conn), before, "link and queued changes unchanged");
        assert_eq!(crate::sync::replica::restore_epoch(&conn).unwrap(), None, "no counter is sent until the cloud gives one");
        assert!(conn.execute("UPDATE sync_state SET restore_epoch = -1", []).is_err(), "never negative");
    }
}
