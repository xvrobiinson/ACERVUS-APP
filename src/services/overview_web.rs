//! The Overview's cards as both apps keep them with the account, per person
//! and business (`overviewPrefs.layout`, the PWA's `convex/overview.ts`):
//! JSON with the cards in order, the hidden ones and each one's size,
//! `{"blocks":["attention","recent"],"hidden":[],"size":{"attention":"m"}}`.
//!
//! This app's Needs attention today is the web's `attention`. Late and due
//! soon and Loans by status have no web card and the figures sit above the
//! cards, so none of the three is in it. Cards this version doesn't know (a
//! newer app's) keep their place, hidden state and size, so a save from here
//! never loses one.

use serde_json::{Map, Value, json};

use super::overview_layout::{Block, DEFAULT_ORDER, OverviewLayout, Size, complete, unseen_hidden};

const MAX_NAMES: usize = 40;

/// Cards from a newer app, as they came.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unknown {
    /// Each with the card before it in the saved order (None: the first).
    pub cards: Vec<(String, Option<String>)>,
    pub hidden: Vec<String>,
    pub size: Vec<(String, Size)>,
}

/// A block's name in the shared format.
pub fn web_name(b: Block) -> Option<&'static str> {
    match b {
        Block::Today => Some("attention"),
        Block::Recent => Some("recent"),
        Block::Mine => Some("mine"),
        Block::Growth => Some("growth"),
        Block::Money => Some("money"),
        Block::Capital => Some("capital"),
        Block::Clients => Some("clients"),
        Block::Reminders => Some("reminders"),
        Block::DueToday => Some("due"),
        Block::Overdue => Some("late"),
        Block::NextDays => Some("week"),
        Block::Collected => Some("coll"),
        Block::Cash => Some("cash"),
        Block::TopBalances => Some("top"),
        Block::Notes => Some("notes"),
        Block::Figures | Block::Attention | Block::Status => None,
    }
}

fn block_named(name: &str) -> Option<Block> {
    Block::ALL.into_iter().find(|b| web_name(*b) == Some(name))
}

/// The layout's cards as JSON.
pub fn to_text(l: &OverviewLayout) -> String {
    let mut order: Vec<String> = l.blocks.iter().filter_map(|b| web_name(*b)).map(String::from).collect();
    for (name, before) in &l.other.cards {
        let at = match before {
            None => 0,
            Some(b) => order.iter().position(|n| n == b).map_or(order.len(), |i| i + 1),
        };
        order.insert(at, name.clone());
    }
    let mut hidden: Vec<String> = l.hidden.iter().filter_map(|b| web_name(*b)).map(String::from).collect();
    hidden.extend(l.other.hidden.iter().cloned());
    let mut size = Map::new();
    for b in Block::ALL {
        if let Some(name) = web_name(b) {
            size.insert(name.into(), l.size_of(b).key().into());
        }
    }
    for (name, s) in &l.other.size {
        size.insert(name.clone(), s.key().into());
    }
    json!({ "blocks": order, "hidden": hidden, "size": size }).to_string()
}

/// What goes to the account: nothing (the default, so a later default
/// reaches it too) when the cards are the default's.
pub fn sent_text(l: &OverviewLayout) -> String {
    if l.same_cards(&OverviewLayout::default()) { String::new() } else { to_text(l) }
}

/// What this PC keeps: `{}` for the default, which reads back as it.
pub fn stored_text(l: &OverviewLayout) -> String {
    if l.same_cards(&OverviewLayout::default()) { "{}".into() } else { to_text(l) }
}

/// Reads the account's cards (empty or unreadable: the default), with
/// `keep`'s figures, which aren't part of them.
pub fn from_text(text: &str, keep: &OverviewLayout) -> OverviewLayout {
    let mut l = OverviewLayout { figures: keep.figures.clone(), hidden_figures: keep.hidden_figures.clone(), ..Default::default() };
    let Ok(Value::Object(raw)) = serde_json::from_str::<Value>(text) else { return l };
    // The cloud takes at most 40 names in each list: the cards this app knows
    // always fit, then as many of a newer app's as there is room for.
    let room = MAX_NAMES - Block::ALL.into_iter().filter(|b| web_name(*b).is_some()).count();
    let list = |k: &str| raw.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>());
    let mut named: Vec<Block> = Vec::new();
    if let Some(names) = list("blocks") {
        let mut known = vec![Block::Figures];
        let mut before: Option<String> = None;
        for name in names {
            match block_named(name) {
                Some(b) if known.contains(&b) => continue,
                Some(b) => known.push(b),
                None if l.other.cards.len() >= room || l.other.cards.iter().any(|(n, _)| n == name) => continue,
                None => l.other.cards.push((name.to_string(), before.clone())),
            }
            before = Some(name.to_string());
        }
        named.clone_from(&known);
        l.blocks = complete(known, &DEFAULT_ORDER);
    }
    // A saved list of hidden cards replaces the default's (the web's
    // `parseLayout`); the newer cards it never named stay hidden.
    if list("hidden").is_some() {
        l.hidden.clear();
    }
    for name in list("hidden").unwrap_or_default() {
        match block_named(name) {
            Some(b) if !l.hidden.contains(&b) => l.hidden.push(b),
            None if l.other.hidden.len() < room && !l.other.hidden.iter().any(|n| n == name) => l.other.hidden.push(name.to_string()),
            _ => {}
        }
    }
    l.hidden = unseen_hidden(std::mem::take(&mut l.hidden), &named);
    if let Some(Value::Object(sizes)) = raw.get("size") {
        for (name, s) in sizes {
            let Some(s) = s.as_str().and_then(Size::from_key) else { continue };
            match block_named(name) {
                // A size the card doesn't take leaves its usual one.
                Some(b) => l.set_size(b, s),
                None if l.other.size.len() < room => l.other.size.push((name.clone(), s)),
                None => {}
            }
        }
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use Block::*;

    #[test]
    fn the_names_are_the_webs() {
        // This app's "today" block is the web's "attention" card.
        let l = from_text(r#"{"blocks":["attention","recent"],"hidden":["growth"],"size":{"recent":"l"}}"#, &OverviewLayout::default());
        assert_eq!(l.blocks[..3], [Figures, Today, Recent]);
        assert_eq!(l.hidden, [vec![Growth], Block::NEW.to_vec()].concat());
        assert_eq!(l.size_of(Recent), Size::L);
        let back: Value = serde_json::from_str(&to_text(&l)).unwrap();
        assert_eq!(back["blocks"][0], "attention");
        assert_eq!(back["size"]["recent"], "l");
        // The blocks with no web card never go up.
        let text = to_text(&OverviewLayout::default());
        assert!(!text.contains("figures") && !text.contains("status") && !text.contains("today"));
    }

    #[test]
    fn a_newer_apps_cards_keep_their_place() {
        let saved = r#"{"blocks":["goals","attention","tasks","recent","goals"],"hidden":["loose"],"size":{"tasks":"l","goals":"s","attention":"l"}}"#;
        let l = from_text(saved, &OverviewLayout::default());
        assert_eq!(l.other.cards, vec![("goals".to_string(), None), ("tasks".to_string(), Some("attention".to_string()))]);
        // Moved and saved here, they come back where they were, next to the same cards.
        let mut moved = l.clone();
        moved.drop_onto(Recent, Today);
        let back = from_text(&to_text(&moved), &OverviewLayout::default());
        assert_eq!(back, moved);
        let v: Value = serde_json::from_str(&to_text(&moved)).unwrap();
        assert_eq!(v["blocks"].as_array().unwrap()[..4], [json!("goals"), json!("recent"), json!("attention"), json!("tasks")]);
        assert!(v["hidden"].as_array().unwrap().contains(&json!("loose")));
        assert_eq!(v["size"]["tasks"], json!("l"));
    }

    #[test]
    fn odd_text_reads_as_the_default_and_the_default_isnt_sent() {
        let d = OverviewLayout::default();
        for text in ["", "{}", "null", "[1]", "{not json", r#"{"blocks":7,"size":{"recent":"xl","capital":"l"}}"#] {
            assert!(from_text(text, &d).same_cards(&d), "{text}");
        }
        assert_eq!(sent_text(&d), "");
        assert_eq!(stored_text(&d), "{}");
        let mut l = d.clone();
        l.set_shown(Money, false);
        assert_eq!(from_text(&sent_text(&l), &d), l);
        assert_eq!(from_text(&stored_text(&l), &d), l);
        // The figures stay this PC's.
        let mut keep = d.clone();
        keep.set_figure_shown(crate::services::overview_layout::Figure::Overdue, false);
        assert_eq!(from_text("", &keep).hidden_figures, keep.hidden_figures);
    }

    #[test]
    fn what_goes_up_passes_the_clouds_checks() {
        // convex/overview.ts: only blocks, hidden and size; plain names, at most 40, no repeats; s, m or l.
        let mut l = from_text(r#"{"blocks":["due","due","week"],"hidden":["due","due"]}"#, &OverviewLayout::default());
        l.set_shown(Growth, false);
        let v: Value = serde_json::from_str(&to_text(&l)).unwrap();
        let o = v.as_object().unwrap();
        assert!(o.keys().all(|k| ["blocks", "hidden", "size"].contains(&k.as_str())));
        for k in ["blocks", "hidden"] {
            let names: Vec<&str> = o[k].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
            let mut distinct = names.clone();
            distinct.dedup();
            distinct.sort();
            distinct.dedup();
            assert_eq!(distinct.len(), names.len(), "{k}");
            assert!(names.len() <= 40 && names.iter().all(|n| (1..=32).contains(&n.len()) && n.chars().all(|c| c.is_ascii_alphanumeric())));
        }
        assert!(o["size"].as_object().unwrap().values().all(|s| ["s", "m", "l"].contains(&s.as_str().unwrap())));
        assert!(to_text(&l).len() <= 8192);
    }

    /// A newer app with far more cards: what goes up still fits the cloud's
    /// 40 names, the cards this app knows first.
    #[test]
    fn too_many_cards_still_fit() {
        let many: Vec<String> = (0..45).map(|i| format!("card{i}")).collect();
        let sizes: Map<String, Value> = many.iter().map(|n| (n.clone(), json!("m"))).collect();
        let saved = json!({ "blocks": many, "hidden": many, "size": sizes }).to_string();
        let l = from_text(&saved, &OverviewLayout::default());
        let v: Value = serde_json::from_str(&to_text(&l)).unwrap();
        for k in ["blocks", "hidden"] {
            assert!(v[k].as_array().unwrap().len() <= 40, "{k}");
        }
        assert_eq!(v["blocks"].as_array().unwrap().len(), 40);
        assert!(v["blocks"].as_array().unwrap().contains(&json!("attention")));
        assert!(v["size"].as_object().unwrap().len() <= 40);
        // The kept ones stay in their order.
        assert_eq!(v["blocks"][0], "card0");
        assert_eq!(v["blocks"][24], "card24");
    }

    /// The web's newer cards: shown where its layout shows them, and still
    /// hidden when a layout saved before them never named them (`parseLayout`).
    #[test]
    fn the_newer_cards_follow_the_web() {
        let l = from_text(r#"{"blocks":["due","attention","coll"],"hidden":["coll"],"size":{"due":"s"}}"#, &OverviewLayout::default());
        assert!(l.shows(DueToday) && !l.shows(Collected) && !l.shows(TopBalances));
        assert_eq!((l.blocks[1], l.size_of(DueToday)), (DueToday, Size::S));
        let older = from_text(r#"{"blocks":["attention","recent"],"hidden":[]}"#, &OverviewLayout::default());
        assert!(Block::NEW.iter().all(|b| !older.shows(*b)));
        let back: Value = serde_json::from_str(&to_text(&l)).unwrap();
        assert_eq!(back["blocks"][0], "due");
        assert_eq!(back["size"]["top"], "m");
    }
}
