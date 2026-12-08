//! Debug builds only: a safe start on a made-up database (`ACERVUS_START=demo`).
//!
//! Decided in `VzApp::new` before anything reads a stored sign-in or touches
//! the network (see the incident note of 2026-11-26). Fail closed: unless
//! `ACERVUS_DB` points at a database `seed_demo` marked as synthetic, the
//! process exits. While it is on, the cloud is an unreachable loopback
//! address, the Credential Manager is never read or written, and nothing
//! else (team presence, Drive, updates, the daily backup) runs. Release
//! builds compile only the "off" stubs at the bottom.

#[cfg(debug_assertions)]
mod on {
    use gpui_kit::*;

    use crate::app::VzApp;
    use crate::services::Store;
    use crate::sync::auth::Endpoints;

    const LOOPBACK: &str = "http://127.0.0.1:9";
    const MARKER_KEY: &str = "demo_database";
    const MARKER_VALUE: &str = "synthetic";

    #[cfg(test)]
    thread_local! {
        static FORCED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// Tests only: turns demo mode on or off for this thread.
    #[cfg(test)]
    pub(crate) fn force(on: bool) {
        FORCED.with(|f| f.set(on));
    }

    /// `ACERVUS_START` holds the word `demo`, alone or joined with "+".
    fn parse(start: Option<&str>) -> bool {
        start.is_some_and(|s| s.split('+').any(|w| w == "demo"))
    }

    /// Demo mode is on. Tests never read the environment.
    pub(crate) fn active() -> bool {
        #[cfg(test)]
        return FORCED.with(|f| f.get());
        #[cfg(not(test))]
        parse(std::env::var("ACERVUS_START").ok().as_deref())
    }

    /// The only cloud demo mode may use: nothing listens there.
    pub(crate) fn loopback_endpoints() -> Option<Endpoints> {
        active().then(|| Endpoints::new(LOOPBACK, LOOPBACK))
    }

    /// What the start-up does about the cloud.
    #[derive(Debug, PartialEq, Eq)]
    pub(crate) enum Start {
        Demo,
        Resume,
        Refuse(&'static str),
    }

    /// The cloud an env override points at (both variables, as `endpoints()` needs).
    fn sync_override() -> Option<String> {
        let (cloud, _origin) = (std::env::var("ACERVUS_SYNC_CLOUD").ok()?, std::env::var("ACERVUS_SYNC_ORIGIN").ok()?);
        Some(cloud)
    }

    /// True for http(s) addresses whose host is exactly 127.x, localhost or ::1.
    fn is_loopback(url: &str) -> bool {
        let rest = url.split_once("://").map_or(url, |(_, r)| r);
        let auth = rest.split(['/', '?', '#']).next().unwrap_or("");
        let auth = auth.rsplit('@').next().unwrap_or("");
        let host = match auth.strip_prefix('[') {
            Some(v6) => v6.split(']').next().unwrap_or(""),
            None => auth.split(':').next().unwrap_or(""),
        };
        host == "localhost" || host == "::1" || host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_loopback())
    }

    /// Demo mode on: the demo path. Off with a custom database and the
    /// production cloud: refused (it would use this PC's real sign-in).
    fn decide(demo: bool, custom_db: bool, sync_cloud: Option<&str>) -> Start {
        if demo {
            Start::Demo
        } else if custom_db && !sync_cloud.is_some_and(is_loopback) {
            Start::Refuse("ACERVUS_DB without ACERVUS_START=demo would use this PC's real sign-in; refused")
        } else {
            Start::Resume
        }
    }

    /// The old recipe (a custom database, no demo mode, production cloud) is
    /// refused before any stored sign-in is read: exit code 3.
    pub(crate) fn guard_old_recipe() {
        if let Start::Refuse(why) = decide(active(), crate::database::uses_custom_db(), sync_override().as_deref()) {
            log::error!("{why}");
            eprintln!("{why}");
            std::process::exit(3);
        }
    }

    /// Read-only look at the file, before anything opens or migrates it.
    fn check_file(path: &std::path::Path) -> Result<(), &'static str> {
        use rusqlite::{Connection, OpenFlags, OptionalExtension as _};
        if !path.is_file() {
            return Err("the ACERVUS_DB file does not exist");
        }
        // Immutable and read-only: SQLite touches nothing, not even the WAL index (-shm) next to the file.
        let uri = format!("file:{}?immutable=1", path.display().to_string().replace('\\', "/"));
        let conn = Connection::open_with_flags(uri, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI)
            .map_err(|_| "the ACERVUS_DB file cannot be read")?;
        let value: Option<String> = conn
            .query_row("SELECT value FROM app_settings WHERE key = ?1", [MARKER_KEY], |r| r.get(0))
            .optional()
            .map_err(|_| "the database is not marked synthetic by seed_demo")?;
        match value {
            Some(v) if v == MARKER_VALUE => Ok(()),
            _ => Err("the database is not marked synthetic by seed_demo"),
        }
    }

    /// Demo mode, before the store is opened: the file must already exist
    /// and carry the marker. Exits with code 2 otherwise, creating nothing.
    pub fn guard_before_open(path: &std::path::Path) {
        if !active() {
            return;
        }
        let ok = if crate::database::uses_custom_db() { check_file(path) } else { Err("ACERVUS_DB is not set") };
        if let Err(why) = ok {
            log::error!("ACERVUS_START=demo refused: {why}");
            eprintln!("ACERVUS_START=demo refused: {why}");
            std::process::exit(2);
        }
    }

    /// Why this run may not be a demo, or `Ok` when it is a marked,
    /// custom database.
    fn check(custom_db: bool, store: &Store) -> Result<(), &'static str> {
        if !custom_db {
            return Err("ACERVUS_DB is not set");
        }
        match store.pref(MARKER_KEY) {
            Ok(Some(v)) if v == MARKER_VALUE => Ok(()),
            _ => Err("the database is not marked synthetic by seed_demo"),
        }
    }

    /// The demo start: verifies, then signs in as the made-up person on the
    /// loopback cloud with one made-up business open. Exits when unsafe.
    pub(crate) fn start(app: &mut VzApp, window: &mut Window, cx: &mut Context<VzApp>) {
        if let Err(why) = check(crate::database::uses_custom_db(), &app.store) {
            log::error!("ACERVUS_START=demo refused: {why}");
            eprintln!("ACERVUS_START=demo refused: {why}");
            std::process::exit(2);
        }
        use crate::sync::wire::{Membership, Role};
        let business = Membership {
            business_id: "b1".into(),
            name: "Préstamos Aurora".into(),
            role: Role::Admin,
            timezone: "America/Santo_Domingo".into(),
        };
        app.demo_gate(vec![business], vec![], window, cx);
        if let Some(c) = &mut app.cloud {
            c.linked = Some("b1".into());
        }
    }

    #[cfg(test)]
    mod tests {
        use core::prelude::v1::test;

        use super::*;
        use crate::sync::vault;

        #[test]
        fn the_word_demo_turns_it_on() {
            assert!(parse(Some("demo")));
            assert!(parse(Some("demo+settings")));
            assert!(parse(Some("settings+demo")));
            assert!(!parse(None));
            assert!(!parse(Some("")));
            assert!(!parse(Some("settings")));
            assert!(!parse(Some("demonstration")));
            assert!(!parse(Some("switcher+demo-x")));
        }

        #[test]
        fn it_refuses_without_a_custom_database() {
            let mut store = Store::in_memory();
            store.set_pref(MARKER_KEY, Some(MARKER_VALUE)).unwrap();
            assert!(check(false, &store).is_err());
        }

        #[test]
        fn it_refuses_a_database_without_the_marker() {
            let mut store = Store::in_memory();
            assert!(check(true, &store).is_err());
            store.set_pref(MARKER_KEY, Some("real")).unwrap();
            assert!(check(true, &store).is_err());
        }

        #[test]
        fn it_allows_a_marked_custom_database() {
            let mut store = Store::in_memory();
            store.set_pref(MARKER_KEY, Some(MARKER_VALUE)).unwrap();
            assert!(check(true, &store).is_ok());
        }

        #[test]
        fn seed_demo_writes_the_marker() {
            let seed = include_str!("../../examples/seed_demo.rs");
            assert!(seed.contains(&format!("set_pref(\"{MARKER_KEY}\", Some(\"{MARKER_VALUE}\"))")));
        }

        #[test]
        fn demo_mode_uses_only_loopback_and_never_the_vault() {
            force(true);
            let ep = crate::app::cloud::endpoints();
            assert_eq!(ep.cloud, LOOPBACK);
            assert_eq!(ep.origin, LOOPBACK);
            assert!(vault::load(&ep.cloud).is_none());
            let stored = vault::Stored { email: "a@b.c".into(), session: crate::sync::auth::Session::from_stored("x".into()) };
            assert!(vault::save(&ep.cloud, &stored).is_err());
            vault::forget(&ep.cloud);
            force(false);
        }

        #[test]
        fn decide_covers_the_old_recipe() {
            let refused = |s: Start| matches!(s, Start::Refuse(_));
            assert_eq!(decide(true, true, None), Start::Demo);
            assert_eq!(decide(true, false, None), Start::Demo);
            assert!(refused(decide(false, true, None)));
            assert!(refused(decide(false, true, Some("https://proper-pony-55.convex.cloud"))));
            assert!(refused(decide(false, true, Some("http://127.0.0.1.evil.com:3210"))));
            assert_eq!(decide(false, true, Some("http://127.0.0.1:3210")), Start::Resume);
            assert_eq!(decide(false, true, Some("http://localhost:3210/")), Start::Resume);
            assert_eq!(decide(false, true, Some("http://[::1]:3210")), Start::Resume);
            assert_eq!(decide(false, false, None), Start::Resume);
        }

        fn scratch(name: &str) -> std::path::PathBuf {
            let dir = std::env::temp_dir().join(format!("acervus-demo-test-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            dir.join("t.db")
        }

        fn db_with(path: &std::path::Path, marker: Option<&str>) {
            let c = rusqlite::Connection::open(path).unwrap();
            c.execute_batch("CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)").unwrap();
            if let Some(m) = marker {
                c.execute("INSERT INTO app_settings VALUES ('demo_database', ?1)", [m]).unwrap();
            }
        }

        #[test]
        fn the_pre_check_never_creates_a_missing_file() {
            let p = scratch("missing");
            assert!(check_file(&p).is_err());
            assert!(!p.exists());
        }

        #[test]
        fn the_pre_check_refuses_an_unmarked_database_and_leaves_it_alone() {
            let p = scratch("unmarked");
            db_with(&p, None);
            let (bytes, mtime) = (std::fs::read(&p).unwrap(), std::fs::metadata(&p).unwrap().modified().unwrap());
            assert!(check_file(&p).is_err());
            assert_eq!(std::fs::read(&p).unwrap(), bytes);
            assert_eq!(std::fs::metadata(&p).unwrap().modified().unwrap(), mtime);
            let p = scratch("wrong");
            db_with(&p, Some("real"));
            assert!(check_file(&p).is_err());
        }

        #[test]
        fn the_pre_check_allows_a_marked_database() {
            let p = scratch("marked");
            db_with(&p, Some(MARKER_VALUE));
            assert!(check_file(&p).is_ok());
        }

        #[test]
        fn with_demo_off_nothing_changes() {
            force(false);
            assert!(!active());
            assert!(loopback_endpoints().is_none());
            if std::env::var_os("ACERVUS_SYNC_CLOUD").is_none() {
                assert_eq!(crate::app::cloud::endpoints(), Endpoints::production());
            }
        }
    }
}

#[cfg(debug_assertions)]
pub use on::guard_before_open;
#[cfg(debug_assertions)]
pub(crate) use on::*;

#[cfg(not(debug_assertions))]
mod off {
    use gpui_kit::*;

    use crate::app::VzApp;
    use crate::sync::auth::Endpoints;

    pub(crate) fn active() -> bool {
        false
    }

    pub(crate) fn loopback_endpoints() -> Option<Endpoints> {
        None
    }

    pub(crate) fn start(_: &mut VzApp, _: &mut Window, _: &mut Context<VzApp>) {}

    pub(crate) fn guard_old_recipe() {}

    pub fn guard_before_open(_: &std::path::Path) {}
}

#[cfg(not(debug_assertions))]
pub use off::guard_before_open;
#[cfg(not(debug_assertions))]
pub(crate) use off::*;
