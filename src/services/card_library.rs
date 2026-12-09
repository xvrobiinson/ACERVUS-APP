//! "Add a card" (Project 02 P2-6c, pick 9A): which library cards are marked
//! New. A card is new while the person hasn't opened the library since it
//! came (`Block::NEW`); opening it marks every one seen, per person and
//! business. The seen names go with the account in the Overview row
//! (`overview:save`'s `seen`, the web's names) and are kept here as a comma
//! list.

use super::overview_layout::Block;
use super::overview_web::web_name;

/// The most names the account keeps (`overview:save`).
pub const MOST: usize = 40;

/// The seen names kept here.
pub fn parse(text: &str) -> Vec<String> {
    text.split(',').map(str::trim).filter(|k| !k.is_empty()).map(str::to_string).collect()
}

/// The comma list kept here.
pub fn join(seen: &[String]) -> String {
    seen.join(",")
}

/// The library's cards marked New: those among `off` that came since it was
/// last opened.
pub fn fresh(off: &[Block], seen: &[String]) -> Vec<Block> {
    let named = |b: Block| seen.iter().any(|k| web_name(b) == Some(k.as_str()));
    off.iter().copied().filter(|b| Block::NEW.contains(b) && !named(*b)).collect()
}

/// `seen` with every new card's name added, in a stable order: what is kept
/// once the library opens. A name a newer app added stays.
pub fn all_seen(seen: &[String]) -> Vec<String> {
    let mut out = seen.to_vec();
    for name in Block::NEW.into_iter().filter_map(web_name) {
        if !out.iter().any(|k| k == name) {
            out.push(name.to_string());
        }
    }
    out
}

/// Both lists together: what this PC and the account have seen. The
/// account's order first, then names only this PC has, at most `MOST`.
pub fn merged(account: &[String], here: &[String]) -> Vec<String> {
    let mut out = account.to_vec();
    for k in here {
        if !out.contains(k) {
            out.push(k.clone());
        }
    }
    out.truncate(MOST);
    out
}

/// A name the account takes (`overview:save`: 1 to 32 letters or digits);
/// any other is never sent, so it can't hold the cards back.
pub fn sendable(name: &str) -> bool {
    (1..=32).contains(&name.len()) && name.bytes().all(|c| c.is_ascii_alphanumeric())
}

/// Whether the seen names may go up alone: only once the person's cards are
/// settled with the account (`owner` is theirs and nothing waits), since a
/// row made by them alone would read as the default cards.
pub fn may_go_alone(owner: &str, pending: bool, me: &str) -> bool {
    owner == me && !pending
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_list_reads_back() {
        let seen = names(&["due", "late"]);
        assert_eq!(parse(&join(&seen)), seen);
        assert!(parse("").is_empty());
        assert_eq!(parse(" due, ,late "), seen);
    }

    /// Only the newer cards are New, and only until the library is opened.
    #[test]
    fn new_until_the_library_opens() {
        let off = [Block::Growth, Block::DueToday, Block::Cash];
        assert_eq!(fresh(&off, &[]), vec![Block::DueToday, Block::Cash]);
        assert_eq!(fresh(&off, &names(&["due"])), vec![Block::Cash]);
        let opened = all_seen(&names(&["notes"]));
        assert!(fresh(&off, &opened).is_empty());
        // A name a newer app keeps stays, first.
        assert_eq!(opened[0], "notes");
        assert_eq!(opened.len(), 1 + Block::NEW.len());
        // Opening twice adds nothing.
        assert_eq!(all_seen(&opened), opened);
    }

    #[test]
    fn at_most_what_the_account_keeps() {
        let many: Vec<String> = (0..MOST + 5).map(|i| format!("c{i}")).collect();
        let both = merged(&many[..30], &many[20..]);
        assert_eq!(both.len(), MOST);
        assert_eq!(both[..30], many[..30], "the account's first");
        assert_eq!(merged(&both, &many), both, "nothing to send once full");
    }

    #[test]
    fn only_names_the_account_takes_go_up() {
        assert!(sendable("due") && sendable("c24"));
        for bad in ["", "two words", "naïve", &"x".repeat(33)] {
            assert!(!sendable(bad), "{bad}");
        }
    }

    /// A row made by the seen names alone would read as the default cards.
    #[test]
    fn alone_only_once_the_cards_are_settled() {
        assert!(may_go_alone("me", false, "me"));
        assert!(!may_go_alone("me", true, "me"));
        assert!(!may_go_alone("", false, "me"));
        assert!(!may_go_alone("other", false, "me"));
    }

    #[test]
    fn both_copies_count() {
        let both = merged(&names(&["due", "late"]), &names(&["late", "cash"]));
        assert_eq!(both, names(&["due", "late", "cash"]));
        assert_eq!(merged(&[], &names(&["due"])), names(&["due"]));
    }
}
