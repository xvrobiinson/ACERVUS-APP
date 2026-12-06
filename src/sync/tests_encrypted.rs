//! B3 Q9 slice 1: the encryption core for Google Drive copies. The recovery
//! code, the HKDF key and key id were worked out independently (Python's
//! `hmac`, from the design), and the two crates are checked against their
//! published vectors (RFC 5869, the GCM specification's test cases), so a
//! wrong wiring fails here and not on an Owner's restore.

use chrono::TimeZone;

use super::*;

const SECRET: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
/// `SECRET` as a recovery code (Python: the 128 bits, 2 zero bits, then the
/// CRC-20 with x^20 + x^3 + 1, in Crockford base32).
const CODE: &str = "000G4-0R40M-30E20-9185G-R38E1-WC8H2";
const ALPHABET: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

fn made() -> Made {
    Made { at: chrono::Utc.with_ymd_and_hms(2026, 12, 2, 14, 30, 0).unwrap(), app: "0.17.0".into(), schema: 12 }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

/// A copy with its header changed by `edit`, the length field rewritten to
/// match: what someone editing the file in Drive could make.
fn reframe(file: &[u8], edit: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
    let len = u16::from_le_bytes([file[8], file[9]]) as usize;
    let mut header: serde_json::Value = serde_json::from_slice(&file[10..10 + len]).unwrap();
    edit(&mut header);
    let header = serde_json::to_vec(&header).unwrap();
    let mut out = file[..8].to_vec();
    out.extend_from_slice(&(header.len() as u16).to_le_bytes());
    out.extend_from_slice(&header);
    out.extend_from_slice(&file[10 + len..]);
    out
}

#[test]
fn the_two_crates_match_their_published_vectors() {
    use aes_gcm::aead::{Aead, KeyInit, Payload};
    // RFC 5869, test case 1.
    let hk = hkdf::Hkdf::<sha2::Sha256>::new(Some(&unhex("000102030405060708090a0b0c")), &[0x0b; 22]);
    let mut okm = [0u8; 42];
    hk.expand(&unhex("f0f1f2f3f4f5f6f7f8f9"), &mut okm).unwrap();
    assert_eq!(hex(&okm), "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865");
    // The GCM specification's test cases 13 and 14 (AES-256, zero key and nonce).
    let gcm = aes_gcm::Aes256Gcm::new_from_slice(&[0; 32]).unwrap();
    let nonce = aes_gcm::Nonce::from_slice(&[0; 12]);
    assert_eq!(hex(&gcm.encrypt(nonce, Payload { msg: &[], aad: &[] }).unwrap()), "530f8afbc74536b9a963b4f1c4cb738b");
    assert_eq!(
        hex(&gcm.encrypt(nonce, Payload { msg: &[0; 16], aad: &[] }).unwrap()),
        "cea7403d4d606b6e074ec5d3baf39d18d0d1c8a799996bf0265b98b5d48ab919"
    );
}

#[test]
fn a_recovery_code_is_six_groups_of_five_ending_in_its_check() {
    let code = RecoveryCode::from_secret(SECRET);
    assert_eq!(code.shown(), CODE);
    assert_eq!(RecoveryCode::parse(CODE).unwrap().secret(), &SECRET);
    assert_eq!((1..=6).map(|n| code.group(n)).collect::<Vec<_>>().join("-"), CODE);
}

#[test]
fn a_code_is_read_in_lower_case_without_dashes_and_with_look_alike_letters() {
    let spaced = CODE.replace('-', " ");
    let bare = CODE.replace('-', "");
    let lower = CODE.to_lowercase();
    // Crockford: O reads as 0, and I and L as 1.
    let look_alike = CODE.replace('0', "O").replacen('1', "I", 1).replacen('1', "l", 1);
    for typed in [spaced.as_str(), bare.as_str(), lower.as_str(), look_alike.as_str(), &format!("  {CODE}\n")] {
        assert_eq!(RecoveryCode::parse(typed).unwrap().secret(), &SECRET, "{typed}");
    }
}

#[test]
fn the_check_catches_every_wrong_character_and_every_two_neighbours_swapped() {
    let mut codes = vec![RecoveryCode::from_secret(SECRET), RecoveryCode::from_secret([0xff; 16]), RecoveryCode::from_secret([0; 16])];
    codes.extend((0..3).map(|_| RecoveryCode::generate().unwrap()));
    for code in codes {
        let typed: Vec<char> = code.shown().replace('-', "").chars().collect();
        assert_eq!(typed.len(), 30);
        for i in 0..30 {
            for c in ALPHABET.chars().filter(|&c| c != typed[i]) {
                let mut wrong = typed.clone();
                wrong[i] = c;
                let wrong: String = wrong.into_iter().collect();
                assert_eq!(RecoveryCode::parse(&wrong).err(), Some(CodeError::Check), "{wrong}");
            }
            if i < 29 && typed[i] != typed[i + 1] {
                let mut swapped = typed.clone();
                swapped.swap(i, i + 1);
                let swapped: String = swapped.into_iter().collect();
                assert_eq!(RecoveryCode::parse(&swapped).err(), Some(CodeError::Check), "{swapped}");
            }
        }
    }
}

#[test]
fn a_code_of_another_length_or_with_other_characters_is_refused() {
    assert_eq!(RecoveryCode::parse("").err(), Some(CodeError::Length));
    assert_eq!(RecoveryCode::parse(&CODE[..CODE.len() - 1]).err(), Some(CodeError::Length));
    assert_eq!(RecoveryCode::parse(&format!("{CODE}0")).err(), Some(CodeError::Length));
    assert_eq!(RecoveryCode::parse(&CODE.replacen('G', "U", 1)).err(), Some(CodeError::Character));
    assert_eq!(RecoveryCode::parse(&CODE.replacen('G', "*", 1)).err(), Some(CodeError::Character));
}

#[test]
fn every_new_code_comes_from_the_os_and_differs() {
    let (a, b) = (RecoveryCode::generate().unwrap(), RecoveryCode::generate().unwrap());
    assert_ne!(a.secret(), b.secret());
    assert_eq!(RecoveryCode::parse(&a.shown()).unwrap().secret(), a.secret());
}

#[test]
fn the_key_and_its_id_are_made_for_one_business() {
    let code = RecoveryCode::from_secret(SECRET);
    let a = code.key("biz_A");
    // Python: HKDF-SHA256(secret, "acervus drive backup", "v1|biz_A" / "id|v1|biz_A").
    assert_eq!(hex(a.bytes()), "e2f7c52f67d32e14ee398628bb4b34262f7b4516e1d108e12b2cd4436f53028b");
    assert_eq!(a.id(), "b1057916e615");
    let b = code.key("biz_B");
    assert_eq!(hex(b.bytes()), "6ba0fb75b15985709649218282a83d2530706d40f3cedc8a98e810124c44325f");
    assert_ne!(a.id(), b.id());
}

#[test]
fn a_copy_opens_with_its_key_and_gives_back_the_same_bytes() {
    let key = RecoveryCode::from_secret(SECRET).key("biz_A");
    let books: Vec<u8> = b"SQLite format 3\0Maria Lopez 0809-555-0101 ".iter().copied().cycle().take(100_000).collect();
    for plain in [Vec::new(), books] {
        let copy = encrypt(&key, "biz_A", &plain, &made()).unwrap();
        assert!(copy.bytes().starts_with(MAGIC));
        assert!(!copy.bytes().windows(11).any(|w| w == b"Maria Lopez"), "nothing readable leaves");
        let h = copy.header();
        assert_eq!((h.v, h.alg.as_str(), h.key_id.as_str(), h.business.as_str()), (1, "A256GCM", "b1057916e615", "biz_A"));
        assert_eq!((h.made.as_str(), h.app.as_str(), h.schema), ("2026-12-02T14:30:00Z", "0.17.0", 12));
        assert_eq!(decrypt(&key, "biz_A", copy.bytes()).unwrap(), plain);
    }
}

#[test]
fn each_copy_has_its_own_nonce() {
    let key = RecoveryCode::from_secret(SECRET).key("biz_A");
    let nonces: std::collections::BTreeSet<String> =
        (0..20).map(|_| encrypt(&key, "biz_A", b"same books", &made()).unwrap().header().nonce.clone()).collect();
    assert_eq!(nonces.len(), 20);
}

/// The file format, byte for byte for a fixed nonce: a later version must
/// still open what this one wrote.
#[test]
fn the_file_format_is_pinned() {
    let key = RecoveryCode::from_secret(SECRET).key("biz_A");
    let file = seal(&key, "biz_A", b"books", &made(), [7; 12], MAX_PLAIN).unwrap();
    let header = r#"{"v":1,"alg":"A256GCM","keyId":"b1057916e615","business":"biz_A","made":"2026-12-02T14:30:00Z","app":"0.17.0","schema":12,"nonce":"BwcHBwcHBwcHBwcH"}"#;
    assert_eq!(&file.bytes()[..8], b"ACVRBK01");
    assert_eq!(u16::from_le_bytes([file.bytes()[8], file.bytes()[9]]) as usize, header.len());
    assert_eq!(&file.bytes()[10..10 + header.len()], header.as_bytes());
    assert_eq!(file.bytes().len(), 10 + header.len() + 5 + 16);
    assert_eq!(hex(&file.bytes()[10 + header.len()..]), PINNED_BODY);
}

/// The ciphertext and tag of "books" in `the_file_format_is_pinned`, worked
/// out with Node's `crypto` (OpenSSL) from the key above, the nonce and the
/// magic, length and header as associated data.
const PINNED_BODY: &str = "466996d3283794453102e9764cf97d60355cfe1ae7";

#[test]
fn any_changed_byte_or_missing_end_is_refused() {
    let key = RecoveryCode::from_secret(SECRET).key("biz_A");
    for plain in [&b""[..], &[42u8; 64][..]] {
        let file = encrypt(&key, "biz_A", plain, &made()).unwrap().bytes().to_vec();
        for i in 0..file.len() {
            for bit in [0x01, 0x80] {
                let mut bad = file.clone();
                bad[i] ^= bit;
                assert!(decrypt(&key, "biz_A", &bad).is_err(), "byte {i} changed");
            }
        }
        for len in 0..file.len() {
            assert!(decrypt(&key, "biz_A", &file[..len]).is_err(), "cut at {len}");
        }
        let mut longer = file.clone();
        longer.push(0);
        assert!(decrypt(&key, "biz_A", &longer).is_err());
    }
}

#[test]
fn a_copy_of_another_business_is_refused_before_anything_is_decrypted() {
    let code = RecoveryCode::from_secret(SECRET);
    let file = encrypt(&code.key("biz_A"), "biz_A", b"books of A", &made()).unwrap().bytes().to_vec();
    assert_eq!(decrypt(&code.key("biz_B"), "biz_B", &file).err(), Some(OpenError::OtherBusiness));
    assert_eq!(decrypt(&code.key("biz_A"), "biz_B", &file).err(), Some(OpenError::OtherBusiness));
    // Relabelled as B's in Drive: B's key is not the one named in it...
    let relabelled = reframe(&file, |h| h["business"] = "biz_B".into());
    assert_eq!(decrypt(&code.key("biz_B"), "biz_B", &relabelled).err(), Some(OpenError::WrongKey));
    // ...and with A's key it fails on the authenticated header, never opens.
    assert_eq!(decrypt(&code.key("biz_A"), "biz_B", &relabelled).err(), Some(OpenError::Damaged));
}

#[test]
fn every_header_field_is_authenticated() {
    let key = RecoveryCode::from_secret(SECRET).key("biz_A");
    let file = encrypt(&key, "biz_A", b"books", &made()).unwrap().bytes().to_vec();
    let edits: [(&str, serde_json::Value); 4] =
        [("made", "2020-01-01T00:00:00Z".into()), ("app", "9.9.9".into()), ("schema", 1.into()), ("nonce", "AAAAAAAAAAAAAAAA".into())];
    for (field, value) in edits {
        let bad = reframe(&file, |h| h[field] = value);
        assert_eq!(decrypt(&key, "biz_A", &bad).err(), Some(OpenError::Damaged), "{field}");
    }
}

#[test]
fn a_code_for_another_key_says_it_doesnt_open_this_copy() {
    let file = encrypt(&RecoveryCode::from_secret(SECRET).key("biz_A"), "biz_A", b"books", &made()).unwrap().bytes().to_vec();
    let other = RecoveryCode::from_secret([9; 16]).key("biz_A");
    assert_eq!(decrypt(&other, "biz_A", &file).err(), Some(OpenError::WrongKey));
}

#[test]
fn the_header_is_read_from_the_first_4_kb() {
    let key = RecoveryCode::from_secret(SECRET).key("biz_A");
    let file = encrypt(&key, "biz_A", &[1u8; 50_000], &made()).unwrap().bytes().to_vec();
    let h = read_header(&file[..4096]).unwrap();
    assert_eq!((h.key_id.as_str(), h.business.as_str(), h.made.as_str()), ("b1057916e615", "biz_A", "2026-12-02T14:30:00Z"));
    assert_eq!(read_header(b"SQLite format 3\0").err(), Some(OpenError::NotABackup));
    assert_eq!(read_header(b"").err(), Some(OpenError::NotABackup));
}

#[test]
fn a_newer_or_unknown_format_is_refused_by_name() {
    let key = RecoveryCode::from_secret(SECRET).key("biz_A");
    let file = encrypt(&key, "biz_A", b"books", &made()).unwrap().bytes().to_vec();
    assert_eq!(decrypt(&key, "biz_A", &reframe(&file, |h| h["v"] = 2.into())).err(), Some(OpenError::Newer));
    assert_eq!(decrypt(&key, "biz_A", &reframe(&file, |h| h["alg"] = "none".into())).err(), Some(OpenError::NotABackup));
    let long = reframe(&file, |h| h["pad"] = "x".repeat(5000).into());
    assert_eq!(read_header(&long).err(), Some(OpenError::NotABackup), "a header past the first 4 KB");
}

#[test]
fn books_over_512_mb_are_refused_both_ways() {
    assert!(!too_large(MAX_PLAIN));
    assert!(too_large(MAX_PLAIN + 1));
    // The same checks with a small limit, so no test needs 512 MB.
    let key = RecoveryCode::from_secret(SECRET).key("biz_A");
    assert!(seal(&key, "biz_A", &[1; 100], &made(), [7; 12], 100).is_ok());
    assert_eq!(seal(&key, "biz_A", &[1; 101], &made(), [7; 12], 100).err(), Some(SealError::TooLarge));
    let file = encrypt(&key, "biz_A", &[1; 101], &made()).unwrap();
    assert_eq!(open(&key, "biz_A", file.bytes(), 101).unwrap(), vec![1; 101]);
    assert_eq!(open(&key, "biz_A", file.bytes(), 100).err(), Some(OpenError::TooLarge));
}

#[test]
fn a_code_with_its_spare_bits_set_or_other_letters_is_refused() {
    // The 2 spare bits set, with a check that matches them: still refused.
    let mut bits: Vec<bool> = SECRET.iter().flat_map(|b| (0..8).rev().map(move |i| (b >> i) & 1 == 1)).collect();
    bits.extend([true, true]);
    let crc = crc20(&bits);
    bits.extend((0..20).rev().map(|i| (crc >> i) & 1 == 1));
    let typed: String = bits.chunks(5).map(|c| char::from(CROCKFORD[c.iter().fold(0usize, |a, &b| (a << 1) | usize::from(b))])).collect();
    assert_eq!(RecoveryCode::parse(&typed).err(), Some(CodeError::Check));
    assert_eq!(RecoveryCode::parse(&CODE.replacen('G', "Ğ", 1)).err(), Some(CodeError::Character));
    assert_eq!(RecoveryCode::parse(&"0".repeat(10_000)).err(), Some(CodeError::Length));
}

#[test]
fn a_header_with_a_bad_nonce_or_version_is_not_a_backup() {
    let key = RecoveryCode::from_secret(SECRET).key("biz_A");
    let file = encrypt(&key, "biz_A", b"books", &made()).unwrap().bytes().to_vec();
    let edits: [(&str, serde_json::Value); 5] =
        [("nonce", "not base64!".into()), ("nonce", "AAAA".into()), ("v", "1".into()), ("v", serde_json::Value::Null), ("v", 0.into())];
    for (field, value) in edits {
        let shown = value.to_string();
        let bad = reframe(&file, |h| h[field] = value);
        assert_eq!(decrypt(&key, "biz_A", &bad).err(), Some(OpenError::NotABackup), "{field} = {shown}");
    }
}

#[test]
fn a_business_id_with_a_bar_still_gets_its_own_key() {
    let code = RecoveryCode::from_secret(SECRET);
    let ids = ["a|b", "a", "b", "v1|a", "id|v1|a"].map(|b| code.key(b).id());
    assert_eq!(ids.iter().collect::<std::collections::BTreeSet<_>>().len(), ids.len());
    let file = encrypt(&code.key("a|b"), "a|b", b"books", &made()).unwrap();
    assert_eq!(decrypt(&code.key("a|b"), "a|b", file.bytes()).unwrap(), b"books");
}

#[test]
fn nothing_secret_shows_when_printed() {
    let code = RecoveryCode::from_secret(SECRET);
    let key = code.key("biz_A");
    for shown in [format!("{code:?}"), format!("{key:?}")] {
        assert!(!shown.contains("000G4") && !shown.contains("e2f7c52f") && !shown.contains("[0, 1, 2"), "{shown}");
    }
}
