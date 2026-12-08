//! The demo business keeps a generic name. Guards the synthetic content only: the demo database
//! generator (examples/), the debug start fixtures (src/app/mod.rs), the services' test data
//! (src/services/, where the receipt and WhatsApp tests live) and the integration tests (tests/).
//! It forbids the old demo business name, not the surname in general: real code may use any name.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("read {}: {e}", dir.display())).flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The synthetic demo and fixture files this guard covers.
fn demo_and_fixture_files() -> Vec<PathBuf> {
    let mut files = vec![root().join("src/app/mod.rs")];
    for dir in ["examples", "src/services", "tests"] {
        rust_files(&root().join(dir), &mut files);
    }
    files
}

#[test]
fn the_old_demo_business_name_does_not_come_back() {
    // Built from pieces so this file never contains it; with and without the accent.
    let surname = ["Val", "dez"].concat();
    let old = [format!("Préstamos {surname}"), format!("Prestamos {surname}")];
    let files = demo_and_fixture_files();
    assert!(files.len() > 3, "the guard found too few files: {files:?}");
    // An unreadable file fails the test rather than being skipped.
    let found: Vec<String> = files
        .iter()
        .filter(|f| {
            let text = fs::read_to_string(f).unwrap_or_else(|e| panic!("read {}: {e}", f.display()));
            old.iter().any(|name| text.contains(name.as_str()))
        })
        .map(|f| f.display().to_string())
        .collect();
    assert!(found.is_empty(), "the old demo business name is back in: {found:?}");
}

#[test]
fn demo_keeps_a_business_name() {
    let seed = fs::read_to_string(root().join("examples/seed_demo.rs")).expect("seed_demo.rs");
    assert!(seed.contains("Préstamos Aurora"));
}
