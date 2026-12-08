//! English / Spanish UI text, plus Papiamentu and Dutch (Beta) from a catalog
//! keyed by the English text (`translations.json`).
//!
//! The current language is a process-wide setting, applied from the user's
//! settings on every reload. Call sites keep both strings side by side:
//! `t("Loans", "Préstamos")`, or `tr!("Loan #{id}", "Préstamo #{id}")` for
//! formatted text, so a screen reads naturally in either language.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    Es,
    Pap,
    Nl,
}

impl Lang {
    pub fn key(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Es => "es",
            Lang::Pap => "pap",
            Lang::Nl => "nl",
        }
    }
    pub fn from_key(k: &str) -> Self {
        match k {
            "es" => Lang::Es,
            "pap" => Lang::Pap,
            "nl" => Lang::Nl,
            _ => Lang::En,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Es => "Español",
            Lang::Pap => "Papiamentu (Beta)",
            Lang::Nl => "Nederlands (Beta)",
        }
    }
}

static LANG: AtomicU8 = AtomicU8::new(0);

pub fn set(lang: Lang) {
    LANG.store(lang as u8, Ordering::Relaxed);
}

pub fn get() -> Lang {
    match LANG.load(Ordering::Relaxed) {
        1 => Lang::Es,
        2 => Lang::Pap,
        3 => Lang::Nl,
        _ => Lang::En,
    }
}

pub fn is_es() -> bool {
    get() == Lang::Es
}

/// Pick the string for the current language.
pub fn t(en: &'static str, es: &'static str) -> &'static str {
    match get() {
        Lang::En => en,
        Lang::Es => es,
        lang => from_catalog(lang, en).unwrap_or(if lang == Lang::Pap { es } else { en }),
    }
}

/// The catalog: English text → (Papiamentu, Dutch).
fn catalog() -> &'static HashMap<String, (String, String)> {
    static CATALOG: OnceLock<HashMap<String, (String, String)>> = OnceLock::new();
    CATALOG.get_or_init(|| serde_json::from_str(include_str!("translations.json")).expect("translations.json"))
}

fn from_catalog(lang: Lang, en: &str) -> Option<&'static str> {
    let (pap, nl) = catalog().get(en)?;
    Some(if lang == Lang::Pap { pap } else { nl })
}

/// The Papiamentu or Dutch text of a `tr!`, with the figures of the finished
/// English text carried across by placeholder name.
#[doc(hidden)]
pub fn fill(lang: Lang, template: &str, rendered: &str) -> Option<String> {
    let translated = from_catalog(lang, template)?;
    // Split the template into its fixed parts and placeholders, then find
    // each fixed part in what was rendered: what lies between is the value.
    let mut values: Vec<(&str, &str)> = Vec::new();
    let (mut rest, mut left) = (template, rendered);
    while let Some(open) = rest.find('{') {
        let close = open + rest[open..].find('}')?;
        let fixed = &rest[..open];
        left = left.strip_prefix(fixed)?;
        let name = &rest[open..=close];
        rest = &rest[close + 1..];
        let next = rest.find('{').map_or(rest, |i| &rest[..i]);
        let end = if next.is_empty() { if rest.is_empty() { left.len() } else { 0 } } else { left.find(next)? };
        values.push((name, &left[..end]));
        left = &left[end..];
    }
    let mut out = translated.to_string();
    for (name, value) in values {
        out = out.replace(name, value);
    }
    Some(out)
}

/// `format!` in the current language: `tr!("{n} loans", "{n} préstamos")`.
#[macro_export]
macro_rules! tr {
    ($en:literal, $es:literal $(,)?) => {
        match $crate::i18n::get() {
            $crate::i18n::Lang::Es => format!($es),
            $crate::i18n::Lang::En => format!($en),
            lang => {
                let en = format!($en);
                $crate::i18n::fill(lang, $en, &en).unwrap_or_else(|| if lang == $crate::i18n::Lang::Pap { format!($es) } else { en })
            }
        }
    };
}

/// "1 loan" / "2 loans" in the current language.
pub fn count(n: usize, en_one: &str, en_many: &str, es_one: &str, es_many: &str) -> String {
    let (en, es) = if n == 1 { (en_one, es_one) } else { (en_many, es_many) };
    let word = match get() {
        Lang::En => en,
        Lang::Es => es,
        lang => from_catalog(lang, en).unwrap_or(if lang == Lang::Pap { es } else { en }),
    };
    format!("{n} {word}")
}

const MONTHS_EN: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MONTHS_PAP: [&str; 12] =
    ["yanüari", "febrüari", "mart", "aprel", "mei", "yüni", "yüli", "ougùstùs", "sèptèmber", "òktober", "novèmber", "desèmber"];
const MONTHS_NL: [&str; 12] =
    ["januari", "februari", "maart", "april", "mei", "juni", "juli", "augustus", "september", "oktober", "november", "december"];
const MONTHS_ES: [&str; 12] =
    ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
const WEEKDAYS_EN: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];
const WEEKDAYS_ES: [&str; 7] = ["Do", "Lu", "Ma", "Mi", "Ju", "Vi", "Sá"];

/// Full month name, 1-based.
pub fn month_name(m: u32) -> &'static str {
    let i = (m.clamp(1, 12) - 1) as usize;
    match get() {
        Lang::En => MONTHS_EN[i],
        Lang::Es => MONTHS_ES[i],
        Lang::Pap => MONTHS_PAP[i],
        Lang::Nl => MONTHS_NL[i],
    }
}

/// Three-letter month: "Oct" / "oct".
pub fn month_short(m: u32) -> String {
    month_name(m).chars().take(3).collect()
}

/// Weekday abbreviations starting on Sunday.
pub fn weekdays() -> [&'static str; 7] {
    if is_es() { WEEKDAYS_ES } else { WEEKDAYS_EN }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_language() {
        set(Lang::Es);
        assert_eq!(t("Loans", "Préstamos"), "Préstamos");
        let n = 3;
        assert_eq!(tr!("{n} loans", "{n} préstamos"), "3 préstamos");
        assert_eq!(month_short(10), "oct");
        set(Lang::En);
        assert_eq!(month_short(10), "Oct");
        assert_eq!(count(1, "loan", "loans", "préstamo", "préstamos"), "1 loan");
    }

    #[test]
    fn figures_carry_across_into_the_catalog_text() {
        assert_eq!(
            fill(Lang::Pap, "Partly paid · {left} left", "Partly paid · $5.00 left").as_deref(),
            Some("Pagá parsialmente · falta $5.00")
        );
        assert_eq!(fill(Lang::Nl, "{a} of {b}", "$1 of $2").as_deref(), Some("$1 van $2"));
        assert_eq!(fill(Lang::Nl, "Not in the catalog {a}", "Not in the catalog 1"), None);
    }

    #[test]
    fn languages_survive_being_saved() {
        for lang in [Lang::En, Lang::Es, Lang::Pap, Lang::Nl] {
            assert_eq!(Lang::from_key(lang.key()), lang);
        }
    }

    #[test]
    fn every_catalog_entry_keeps_its_placeholders() {
        let names = |s: &str| {
            let mut found: Vec<String> = s.split('{').skip(1).filter_map(|p| p.split_once('}').map(|(n, _)| n.to_string())).collect();
            found.sort();
            found
        };
        for (en, (pap, nl)) in catalog() {
            assert_eq!(names(en), names(pap), "Papiamentu: {en}");
            assert_eq!(names(en), names(nl), "Dutch: {en}");
        }
    }

    /// Every text written as `t("…", …)`, `tr!("…", …)` or `count(n, …)` is in
    /// the catalog, also when it starts on the next line, and none is empty in
    /// English or Spanish, so Papiamentu and Dutch never fall back without
    /// anyone noticing.
    #[test]
    fn the_catalog_covers_the_apps_text() {
        fn walk(dir: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, files);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && !path.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s == "tests" || s.starts_with("tests_"))
                {
                    // Test modules kept in their own files (`tests.rs`, `tests_….rs`) aren't the app.
                    files.push(path);
                }
            }
        }
        let mut files = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
        let (mut missing, mut empty) = (Vec::new(), Vec::new());
        for path in files {
            let source = std::fs::read_to_string(&path).unwrap();
            for (en, es) in texts_in(app_part(&source)) {
                if en.trim().is_empty() || es.trim().is_empty() {
                    empty.push(en.clone());
                }
                if !catalog().contains_key(&en) {
                    missing.push(en);
                }
            }
        }
        assert!(empty.is_empty(), "an English or Spanish text is empty: {empty:#?}");
        missing.sort();
        missing.dedup();
        let new: Vec<&String> = missing.iter().filter(|en| !NOT_YET_TRANSLATED.contains(&en.as_str())).collect();
        assert!(new.is_empty(), "not in translations.json: {new:#?}");
        // The list only shrinks: a text translated since leaves it.
        let done: Vec<&&str> = NOT_YET_TRANSLATED.iter().filter(|en| !missing.iter().any(|m| m == *en)).collect();
        assert!(done.is_empty(), "translated or gone now, take it off NOT_YET_TRANSLATED: {done:#?}");
    }

    /// Texts found without Papiamentu and Dutch when the scan learned to read
    /// texts that start on the next line (2026-12-02): older than B3, kept
    /// for their own translation round. Nothing may be added here; each one
    /// leaves once translated.
    const NOT_YET_TRANSLATED: &[&str] = &[
        "A one-minute tour of the essentials. You can skip it now and replay it any time from your account menu.",
        "A payment goes to the oldest installment first: its late fee, then its interest, then its capital. The form says in plain words what the amount pays before you save, and Undo takes it back for a few seconds after.",
        "All of it is already late. Please pay it as soon as you can.",
        "An installment not fully paid by its due date is charged a late fee of {late_fee} {late_fee_how}.",
        "Capital {capital} · Interest {interest} · Late fee {fee}",
        "Each business picks its payment receipt in Settings: the full schedule, or the next payment on one short page. On a receipt printer's roll (58, 80 or 112 mm), chosen in Settings › Receipts, the short one always prints.",
        "Each client has their loans; each loan its installments, payments and receipts.",
        "Every installment and the whole payment history. Also the receipt sent on WhatsApp.",
        "Example: {ten} at 10% a month in 4 months is {a}, then {b}, {c} and {d}.",
        "Example: {ten} at 10% a month is {i} of interest a month; paying {pay} one month leaves the next interest at {next}.",
        "Find anyone by name, phone or loan number. Settings, Help and this tour are in your account menu.",
        "For open-ended loans: the client pays interest and repays the capital when they can.",
        "Hi {client}, a friendly reminder that your installment of {amount} on loan #{loan} is due tomorrow, {date}.",
        "Hi {client}, loan #{loan} has {amount} past due since {date}. Please get in touch with us to bring it up to date.",
        "Hi {client}, your installment of {amount} on loan #{loan} is due today, {date}.",
        "How the money has grown, month by month, and where it is now.",
        "Includes {late} that is already late. Please pay it as soon as you can.",
        "Letter, or the roll of a receipt printer. Rolls always print the next payment; loan receipts stay on Letter.",
        "Nothing matches \"{q}\". Try a name, a phone number or a loan number.",
        "On installment loans, the day after a due date the part of that installment still unpaid gets the loan's late fee, once. It can be waived on the loan's page. Interest-only loans have no automatic late fee; you can add a charge to a payment.",
        "Point at the i beside each card's name on the Overview for what it means.",
        "Press + whenever a client pays you. Choose the loan, type the amount, done.",
        "Record a payment in seconds, then send the receipt or a reminder on WhatsApp.",
        "Remind opens WhatsApp with today's reminder written (the day before a due date, on the day, or once late); a receipt button sends the receipt as text. You press Send in WhatsApp, from your own number.",
        "Send a receipt or a reminder on WhatsApp from any payment or loan.",
        "Something went wrong and nothing was saved. Try again; if it keeps happening, copy the diagnostics in Settings › Data and backups and send them to us. ({e})",
        "Suits most loans: payments get smaller as the capital comes down.",
        "That's the essentials. Start with the first steps on your Overview, and find this tour again in your account menu.",
        "The + button: a client, a loan, a payment, money in or out.",
        "The people assigned to you, with their loans and what each one owes.",
        "The same payment every time, easy for the client to remember.",
        "What the business has, what is lent out and what is late. Point at the i on a card for what it means.",
        "What to deal with today: late loans, payments to confirm and what falls due this week.",
        "What was paid and what to pay next, on one short page. Also the receipt sent on WhatsApp.",
        "What you collect counts once the office confirms the money reached them. Until then the client's receipt says “Pending confirmation”.",
        "What you have, what is lent out and what is late. Point at the i on any card for what it means.",
        "Worked out again after a change to the loan or its payments",
        "{who} pays about {each} {often} for {span}, {all} in all, the first on {when}.",
        "{who} pays {each} {often} for {span}, {all} in all, the first on {when}.",
        "{who} pays {i} of interest {often}, the first on {first}, and repays the capital whenever they can. Paying more than the interest lowers the next interest.",
        "{who} pays {n} installments {often}, from {a} to {b}, {all} in all, the first on {when}.",
    ];

    /// Every text the catalog is asked for, as (English, Spanish): the first
    /// two literals of `t(…)` and `tr!(…)`, and both pairs of `count(n, …)`,
    /// also when they start on the next line.
    fn texts_in(source: &str) -> Vec<(String, String)> {
        let mut found = Vec::new();
        for (opener, pairs) in [("t(", 1), ("tr!(", 1), ("count(", 2)] {
            for (at, _) in source.match_indices(opener) {
                // `fmt(`, `items.count(` and the like are other calls.
                if source[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
                    continue;
                }
                let mut rest = &source[at + opener.len()..];
                if pairs == 2 {
                    // `count`'s first argument is the number.
                    let Some(comma) = top_level_comma(rest) else { continue };
                    rest = &rest[comma + 1..];
                }
                let Some(texts) = literals(rest, 2 * pairs) else { continue };
                match texts.as_slice() {
                    [en, es] => found.push((en.clone(), es.clone())),
                    [en_one, en_many, es_one, es_many] => {
                        found.push((en_one.clone(), es_one.clone()));
                        found.push((en_many.clone(), es_many.clone()));
                    }
                    _ => {}
                }
            }
        }
        found
    }

    /// Where the first argument ends: its comma outside any brackets or
    /// string.
    fn top_level_comma(s: &str) -> Option<usize> {
        let (mut depth, mut i) = (0i32, 0);
        while let Some(c) = s[i..].chars().next() {
            match c {
                '"' => {
                    i += literal(&s[i..])?.1;
                    continue;
                }
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' if depth == 0 => return None,
                ')' | ']' | '}' => depth -= 1,
                ',' if depth == 0 => return Some(i),
                _ => {}
            }
            i += c.len_utf8();
        }
        None
    }

    /// `n` string literals separated by commas at the start of `s`, or None
    /// when the arguments aren't all plain literals.
    fn literals(mut s: &str, n: usize) -> Option<Vec<String>> {
        let mut out = Vec::new();
        for i in 0..n {
            s = s.trim_start();
            if i > 0 {
                s = s.strip_prefix(',')?.trim_start();
            }
            let (text, used) = literal(s)?;
            out.push(text);
            s = &s[used..];
        }
        Some(out)
    }

    /// The value of the string literal at the start of `s`, and its length in
    /// the source. Only plain `"…"` literals are read: a raw string, a byte
    /// string or `concat!` isn't, so a call written that way isn't checked.
    fn literal(s: &str) -> Option<(String, usize)> {
        let mut chars = s.char_indices().peekable();
        if chars.next()?.1 != '"' {
            return None;
        }
        let mut text = String::new();
        while let Some((i, c)) = chars.next() {
            match c {
                '"' => return Some((text, i + 1)),
                '\\' => match chars.next()?.1 {
                    'n' => text.push('\n'),
                    't' => text.push('\t'),
                    'r' => text.push('\r'),
                    '0' => text.push('\0'),
                    '\\' => text.push('\\'),
                    '"' => text.push('"'),
                    '\'' => text.push('\''),
                    // A line continuation: the line break and the next
                    // line's leading spaces are left out.
                    '\n' | '\r' => {
                        while chars.peek().is_some_and(|(_, c)| c.is_whitespace()) {
                            chars.next();
                        }
                    }
                    'u' => {
                        let mut hex = String::new();
                        chars.next().filter(|(_, c)| *c == '{')?;
                        for (_, c) in chars.by_ref() {
                            if c == '}' {
                                break;
                            }
                            hex.push(c);
                        }
                        text.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                    }
                    _ => return None,
                },
                c => text.push(c),
            }
        }
        None
    }

    /// The part of a file the app is built from: everything before its
    /// test module (`#[cfg(test)]`, then `mod … {`), which comes last. A
    /// test-only helper or a `mod tests_…;` kept in its own file is read on.
    fn app_part(source: &str) -> &str {
        for (at, attribute) in source.match_indices("#[cfg(test)]") {
            let mut rest = source[at + attribute.len()..].trim_start();
            // Other attributes on the same item.
            while rest.starts_with("#[") {
                let Some(end) = rest.find(']') else { break };
                rest = rest[end + 1..].trim_start();
            }
            for visibility in ["pub(crate) ", "pub(super) ", "pub "] {
                rest = rest.strip_prefix(visibility).unwrap_or(rest);
            }
            let Some(name) = rest.strip_prefix("mod ") else { continue };
            let after = name.trim_start().trim_start_matches(|c: char| c.is_alphanumeric() || c == '_');
            if after.trim_start().starts_with('{') {
                return &source[..at];
            }
        }
        source
    }

    fn english(source: &str) -> Vec<String> {
        let mut found: Vec<String> = texts_in(source).into_iter().map(|(en, _)| en).collect();
        found.sort();
        found
    }

    #[test]
    fn the_scan_finds_texts_that_start_on_the_next_line() {
        let source = r#"
            let a = t("Loans", "Préstamos");
            let b = t(
                "A text too long for one line.",
                "Un texto demasiado largo para una línea.",
            );
            let c = tr!(
                "{n} collector payments wait.",
                "{n} cobros esperan."
            );
            let d = crate::i18n::count(n, "loan", "loans", "préstamo", "préstamos");
            let e = sel(count(
                st.active_loans,
                "active loan",
                "active loans",
                "préstamo activo",
                "préstamos activos",
            ));
        "#;
        assert_eq!(
            english(source),
            ["A text too long for one line.", "Loans", "active loan", "active loans", "loan", "loans", "{n} collector payments wait."]
        );
    }

    #[test]
    fn the_scan_reads_escapes_and_leaves_other_calls_alone() {
        let source = r#"
            t("Say \"yes\"", "Di \"sí\"");
            t("Two\nlines", "Dos\nlíneas");
            t("Joined \
               here", "Unido aquí");
            format("not a text", 1); fmt(x, "no"); items.count(); s.split(", "); t(name, other);
            count(n, one, many, uno, muchos); count(
            count(label(", "), "row", "rows", "fila", "filas");
            fn t(en: &'static str, es: &'static str) {}
        "#;
        assert_eq!(english(source), ["Joined here", "Say \"yes\"", "Two\nlines", "row", "rows"]);
        let spanish: Vec<String> = texts_in(source).into_iter().map(|(_, es)| es).collect();
        assert!(spanish.contains(&"Di \"sí\"".to_string()) && spanish.contains(&"Unido aquí".to_string()), "{spanish:?}");
    }

    /// A test-only helper in the middle of a file, or a test module kept in
    /// its own file, doesn't hide the texts after it; a test module's own
    /// texts aren't the app's.
    #[test]
    fn the_scan_reads_past_test_only_items() {
        let source = r#"
            t("Before", "Antes");
            #[cfg(test)]
            pub(crate) fn error_text(&self) -> Option<String> { None }
            t("After a helper", "Tras una ayuda");
            #[cfg(test)]
            impl StandIn {
                fn next(&mut self) {}
            }
            t("After an impl", "Tras un impl");
            #[cfg(test)]
            mod tests_clients;
            t("After a module file", "Tras un archivo");
            #[cfg(test)]
            pub(crate) mod tests {
                t("Test only", "Solo prueba");
            }
        "#;
        assert_eq!(english(app_part(source)), ["After a helper", "After a module file", "After an impl", "Before"]);
        // The test module is the file's last item: whatever follows it is cut too.
        let attributes = "t(\"Kept\", \"Queda\");\n#[cfg(test)]\n#[allow(dead_code)]\nmod tests {\n t(\"Gone\", \"Fuera\");\n}\nt(\"After the tests\", \"Tras las pruebas\");\n";
        assert_eq!(english(app_part(attributes)), ["Kept"]);
    }

    #[test]
    fn every_text_has_all_four_languages() {
        for (en, (pap, nl)) in catalog() {
            assert!(!en.trim().is_empty() && !pap.trim().is_empty() && !nl.trim().is_empty(), "empty in translations.json: {en:?}");
        }
        // The Spanish is read too, so an empty one is seen.
        assert_eq!(texts_in(r#"t("Loans", "Préstamos")"#), [("Loans".to_string(), "Préstamos".to_string())]);
        assert_eq!(texts_in(r#"t("Loans", "")"#), [("Loans".to_string(), String::new())]);
    }
}
