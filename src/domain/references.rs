//! Permanent loan references (owner picks R1–R6, 2026-12-01): the business's
//! letters, the client's number and the loan's number for that client, as in
//! "PA-0128-03". Stored once on each record and never worked out again, so a
//! deleted loan leaves a gap instead of renumbering the others. The web app's
//! `shared/references.ts` is the same rule; the tests below use its cases.

/// The oldest client of a business is 0100 (R3).
pub const FIRST_CLIENT_NUMBER: i64 = 100;

const MAX_LETTERS: usize = 4;

/// The letter under an accent ("á" → "a", "Ñ" → "N"), as the web's NFD does
/// for the Latin letters people write. Letters NFD doesn't split (Ł, Ø, Đ)
/// are dropped on both, as any other sign.
fn unaccented(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ą' => 'a',
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ą' => 'A',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ě' | 'ę' => 'e',
        'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ě' | 'Ę' => 'E',
        'ì' | 'í' | 'î' | 'ï' | 'ī' => 'i',
        'Ì' | 'Í' | 'Î' | 'Ï' | 'Ī' => 'I',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ō' | 'ő' => 'o',
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ō' | 'Ő' => 'O',
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => 'u',
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ū' | 'Ů' | 'Ű' => 'U',
        'ñ' | 'ń' | 'ň' => 'n',
        'Ñ' | 'Ń' | 'Ň' => 'N',
        'š' | 'ś' | 'ş' => 's',
        'Š' | 'Ś' | 'Ş' => 'S',
        'ž' | 'ź' | 'ż' => 'z',
        'Ž' | 'Ź' | 'Ż' => 'Z',
        'č' | 'ć' => 'c',
        'Č' | 'Ć' => 'C',
        'ř' => 'r',
        'Ř' => 'R',
        'ğ' => 'g',
        'Ğ' => 'G',
        'ç' => 'c',
        'Ç' => 'C',
        'ý' | 'ÿ' => 'y',
        'Ý' => 'Y',
        _ => c,
    }
}

/// Upper case, accents dropped (Ñ → N).
fn plain(s: &str) -> String {
    s.chars().map(unaccented).flat_map(char::to_uppercase).collect()
}

/// Only A–Z and 0–9.
fn letters_only(s: &str) -> String {
    plain(s).chars().filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit()).collect()
}

/// Letters for a business that has none yet (R1): a short first word written
/// in capitals stays as it is ("VZ Capital" → VZ); otherwise the initials of
/// up to three words, leaving out small connecting words ("Inversiones del
/// Caribe" → IC); one word gives its first three letters ("Finanzas" → FIN).
pub fn prefix_from_name(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).collect();
    let first = words.first().copied().unwrap_or("");
    let first_plain = letters_only(first);
    let n = first_plain.chars().count();
    if first == first.to_uppercase() && (2..=MAX_LETTERS).contains(&n) {
        return first_plain;
    }
    let main: Vec<&str> = words
        .iter()
        .enumerate()
        .filter(|(i, w)| *i == 0 || !(w.chars().count() <= 3 && **w == w.to_lowercase()))
        .map(|(_, w)| *w)
        .collect();
    let letters: String = if main.len() == 1 {
        first_plain.chars().take(3).collect()
    } else {
        main.iter().take(3).filter_map(|w| letters_only(w).chars().next()).collect()
    };
    if letters.is_empty() { "AC".to_string() } else { letters }
}

/// The letters a person typed for their business, or None when they can't be used.
pub fn clean_prefix(input: &str) -> Option<String> {
    let p = plain(input.trim());
    let ok = (1..=MAX_LETTERS).contains(&p.chars().count()) && p.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    ok.then_some(p)
}

/// A client's number as shown: four digits at least ("0128").
pub fn client_number_text(n: i64) -> String {
    format!("{n:04}")
}

/// "PA-0128-03".
pub fn format_ref(prefix: &str, client_number: i64, loan_number: i64) -> String {
    format!("{prefix}-{}-{loan_number:02}", client_number_text(client_number))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_letters_from_the_business_name() {
        assert_eq!(prefix_from_name("Préstamos Aurora"), "PA");
        assert_eq!(prefix_from_name("VZ Capital"), "VZ");
        assert_eq!(prefix_from_name("Ana Préstamos"), "AP");
        assert_eq!(prefix_from_name("Inversiones del Caribe"), "IC");
        assert_eq!(prefix_from_name("Finanzas"), "FIN");
        assert_eq!(prefix_from_name("Ñandú y Compañía Rápida"), "NCR");
        assert_eq!(prefix_from_name("A1 Loans"), "A1");
        assert_eq!(prefix_from_name("Šimon Žák"), "SZ");
        assert_eq!(prefix_from_name("Łódź Kredyt"), "OK");
        assert_eq!(prefix_from_name("  "), "AC");
        assert_eq!(prefix_from_name("!!!"), "AC");
    }

    #[test]
    fn writes_a_reference_as_letters_client_number_and_loan_number() {
        assert_eq!(FIRST_CLIENT_NUMBER, 100);
        assert_eq!(format_ref("PA", 128, 3), "PA-0128-03");
        assert_eq!(format_ref("VZ", 12345, 104), "VZ-12345-104");
        assert_eq!(client_number_text(100), "0100");
    }

    #[test]
    fn accepts_one_to_four_letters_or_digits_as_the_business_letters() {
        assert_eq!(clean_prefix(" pa ").as_deref(), Some("PA"));
        assert_eq!(clean_prefix("Ñá1").as_deref(), Some("NA1"));
        assert_eq!(clean_prefix(""), None);
        assert_eq!(clean_prefix("ABCDE"), None);
        assert_eq!(clean_prefix("P-A"), None);
    }
}
