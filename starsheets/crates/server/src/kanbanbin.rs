//! Card 148 step 2e: a Kanban board's Bin list, kept by the server on every save.
//!
//! A board (`.kanban`) holds the cards in its Bin in a top-level `bin` list. Tabs from before the
//! Bin existed read the board without that list and save it back without it; the server puts it
//! back, so no save through `api/files` can lose a binned card. The server also owns each newly
//! binned card's Bin fields: `binned` = server time, `deleted_by` (+ `deleted_by_id`) = the
//! signed-in caller, `from` = where the card was on disk (a column name or "archive"); the
//! browser's clock and names are never believed. A binned card stays exactly as stored; it leaves
//! the Bin only when the save has the same card (same id and content) back on the board. Deleting for good is not a save (step 2f, owner only).

use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

/// The fields of a binned card that only the server writes.
const BIN_FIELDS: [&str; 4] = ["binned", "deleted_by", "deleted_by_id", "from"];

/// The biggest board a save may send (the same cap as a notebook).
pub const MAX_BYTES: usize = crate::notes::MAX as usize;

/// The most cards a board's Bin may hold; a save that would go over it is refused, never trimmed.
pub const MAX_BIN: usize = 5000;

/// Why a board save was refused: the status and a plain reason.
pub type Refused = (u16, &'static str);

fn uid(card: &Value) -> u64 {
    card.get("uid").and_then(Value::as_u64).unwrap_or(0)
}

/// A card's content (what the app shows), as one string to compare cards by.
fn content(card: &Value) -> String {
    let f = |k: &str| card.get(k).cloned().unwrap_or(Value::Null);
    json!([f("title"), f("description"), f("label"), f("due"), f("checklist")]).to_string()
}

/// One card as the app needs it: text fields and a checklist of [done, text] pairs. Anything
/// else can't be opened by the app, so it never goes into a Bin.
fn is_card(card: &Value) -> bool {
    let Some(o) = card.as_object() else { return false };
    let text = |k: &str| o.get(k).is_some_and(Value::is_string);
    let item = |i: &Value| i.as_array().is_some_and(|a| a.len() == 2 && a[0].is_boolean() && a[1].is_string());
    let number = o.get("number").is_none_or(|n| n.is_null() || n.is_u64());
    let id = o.get("uid").is_none_or(Value::is_u64);
    text("title")
        && text("description")
        && text("label")
        && text("due")
        && number
        && id
        && o.get("checklist").and_then(Value::as_array).is_some_and(|a| a.iter().all(item))
}

/// Every card on the board (columns and archive) with where it sits: a column name or "archive".
fn on_board(board: &Value) -> Vec<(&Value, String)> {
    let mut out = Vec::new();
    for column in board.get("columns").and_then(Value::as_array).into_iter().flatten() {
        let name = column.get("name").and_then(Value::as_str).unwrap_or("").to_string();
        for card in column.get("cards").and_then(Value::as_array).into_iter().flatten() {
            out.push((card, name.clone()));
        }
    }
    for card in board.get("archive").and_then(Value::as_array).into_iter().flatten() {
        out.push((card, "archive".to_string()));
    }
    out
}

/// The key two boards match a card by: its id, or (boards from before ids) its content.
fn key(card: &Value) -> (u64, String) {
    match uid(card) {
        0 => (0, content(card)),
        n => (n, String::new()),
    }
}

/// The bytes to store for a save of a board whose bytes on disk are `old`: `Ok(None)` stores `new`
/// exactly as sent, `Err` refuses the save and nothing is written. Refused: a body over
/// [`MAX_BYTES`]; a body that isn't a board when the stored file is one (it would wipe the Bin);
/// a Bin entry that isn't a card the app can open; a Bin over [`MAX_BIN`] cards.
/// The stored board's bytes before a save: none when there is no file yet; any other read error
/// refuses the save (an unreadable board is never taken as one with an empty Bin).
pub fn read_board(path: &std::path::Path) -> Result<Vec<u8>, Refused> {
    match std::fs::read(path) {
        Ok(b) => Ok(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => {
            eprintln!("kanban: reading {}: {e}", path.display());
            Err((503, "The board couldn't be read, so nothing was saved. Try again."))
        }
    }
}

pub fn keep_bin(old: &[u8], new: &[u8], now: &str, who: &str, who_id: &str) -> Result<Option<Vec<u8>>, Refused> {
    if new.len() > MAX_BYTES {
        return Err((413, "That board is too big to save (25 MB at most)."));
    }
    let old: Value = serde_json::from_slice(old).unwrap_or(Value::Null);
    let Ok(Value::Object(mut sent)) = serde_json::from_slice::<Value>(new) else {
        if old.is_object() {
            return Err((400, "That isn't a Kanban board, so it wasn't saved. Reload the board and try again."));
        }
        return Ok(None);
    };
    let had = sent.contains_key("bin");
    let sent_bin: Vec<Value> = match sent.remove("bin") {
        None => Vec::new(),
        Some(Value::Array(a)) => a,
        Some(_) => return Err((400, "That board's Bin isn't a list of cards, so it wasn't saved.")),
    };
    if !sent_bin.iter().all(is_card) {
        return Err((400, "That board's Bin has something that isn't a card, so it wasn't saved."));
    }
    let disk: Vec<&Value> = old.get("bin").and_then(Value::as_array).into_iter().flatten().filter(|c| is_card(c)).collect();
    // A binned card leaves the Bin only when the save has the SAME card back on the board (same
    // id and same content): anything else keeps the stored copy, so nothing binned is lost.
    let sent_board = Value::Object(std::mem::take(&mut sent));
    let live: HashSet<(u64, String)> = on_board(&sent_board).into_iter().map(|(c, _)| (uid(c), content(c))).collect();
    let was: HashMap<(u64, String), String> = on_board(&old).into_iter().map(|(c, place)| (key(c), place)).collect();
    let Value::Object(board) = sent_board else { unreachable!() };
    sent = board;
    let mut bin: Vec<Value> = Vec::new();
    let mut stored: HashSet<(u64, String)> = HashSet::new();
    let mut added = 0usize;
    for card in &disk {
        stored.insert(key(card));
        if !live.contains(&(uid(card), content(card))) {
            bin.push((*card).clone());
        }
    }
    // Cards newly binned by this save: the server's time and the caller, never the browser's.
    for mut card in sent_bin.iter().cloned() {
        if stored.contains(&key(&card)) {
            continue;
        }
        let from = was.get(&key(&card)).cloned();
        let Some(obj) = card.as_object_mut() else { continue };
        let mut want: Map<String, Value> = Map::new();
        want.insert("binned".into(), json!(now));
        want.insert("deleted_by".into(), json!(who));
        want.insert("deleted_by_id".into(), json!(who_id));
        if let Some(f) = from.or_else(|| obj.get("from").and_then(Value::as_str).map(str::to_string)) {
            want.insert("from".into(), json!(f));
        }
        for k in BIN_FIELDS {
            match want.remove(k) {
                Some(v) => obj.insert(k.into(), v),
                None => obj.remove(k),
            };
        }
        stored.insert(key(&card));
        bin.push(card);
        added += 1;
    }
    // Review N3: only cards this save adds count against the cap, so a stored Bin already at or
    // over it never blocks a save that adds nothing.
    if added > 0 && bin.len() > MAX_BIN {
        return Err((413, "That board's Bin is full (5,000 cards), so it wasn't saved."));
    }
    if bin == sent_bin && (had || bin.is_empty()) {
        return Ok(None);
    }
    if had || !bin.is_empty() {
        sent.insert("bin".into(), Value::Array(bin));
    }
    serde_json::to_vec(&Value::Object(sent)).map(Some).map_err(|_| (500, "That board couldn't be saved. Try again."))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2026-12-09T12:00:00Z";

    fn c(uid: u64, title: &str) -> Value {
        json!({"uid": uid, "title": title, "description": "", "label": "", "due": "", "checklist": []})
    }

    fn with(mut card: Value, extra: Value) -> Value {
        for (k, v) in extra.as_object().unwrap() {
            card[k] = v.clone();
        }
        card
    }

    fn run(old: &Value, new: &Value) -> Result<Option<Vec<u8>>, Refused> {
        keep_bin(&serde_json::to_vec(old).unwrap(), &serde_json::to_vec(new).unwrap(), NOW, "ben", "u2")
    }

    fn keep(old: Value, new: Value) -> Value {
        match run(&old, &new).expect("saved") {
            Some(b) => serde_json::from_slice(&b).unwrap(),
            None => new,
        }
    }

    fn gone() -> Value {
        with(c(9, "gone"), json!({"binned": "2026-12-01T00:00:00Z", "deleted_by": "ann", "deleted_by_id": "u1", "from": "To do"}))
    }

    /// A save from a tab that doesn't know the Bin (no `bin` list) keeps the Bin on disk.
    #[test]
    fn an_old_tab_save_keeps_the_boards_bin() {
        let old = json!({"columns": [{"name": "To do", "cards": [c(1, "a")]}], "bin": [gone()]});
        let new = json!({"columns": [{"name": "To do", "cards": [c(1, "a edited")]}]});
        let got = keep(old, new);
        assert_eq!(got["bin"], json!([gone()]));
        assert_eq!(got["columns"][0]["cards"][0]["title"], "a edited");
    }

    /// A newly binned card gets the server's time, the caller and where it was on disk; the
    /// browser's values are not believed. Later saves can't change it.
    #[test]
    fn a_card_binned_gets_server_time() {
        let old = json!({"columns": [{"name": "Doing", "cards": [c(1, "a"), c(2, "b")]}]});
        let forged = with(c(1, "a"), json!({"binned": "1999-01-01T00:00:00Z", "deleted_by": "ann", "deleted_by_id": "u1", "from": "Done"}));
        let new = json!({"columns": [{"name": "Doing", "cards": [c(2, "b")]}], "bin": [forged]});
        let got = keep(old, new);
        let want = with(c(1, "a"), json!({"binned": NOW, "deleted_by": "ben", "deleted_by_id": "u2", "from": "Doing"}));
        assert_eq!(got["bin"], json!([want]));
        let mut later = got.clone();
        later["bin"][0]["binned"] = json!("2030-01-01T00:00:00Z");
        later["bin"][0]["title"] = json!("swapped");
        let again = keep(got.clone(), later);
        assert_eq!(again["bin"], got["bin"]);
    }

    /// A save that changes nothing about the Bin is stored exactly as sent.
    #[test]
    fn a_save_with_no_bin_change_is_stored_as_sent() {
        let old = json!({"columns": [], "bin": [gone()]});
        let same = serde_json::to_vec(&old).unwrap();
        assert_eq!(keep_bin(&same, &same, NOW, "ben", "u2"), Ok(None));
        assert_eq!(keep_bin(br#"{"columns":[]}"#, br#"{"columns":[],"bin":[]}"#, NOW, "ben", "u2"), Ok(None));
        assert_eq!(keep_bin(br#"{"columns":[{"name":"x","cards":[]}]}"#, br#"{"columns":[]}"#, NOW, "ben", "u2"), Ok(None));
    }

    /// The same card (same id and content) back on the board leaves the Bin; legacy cards without
    /// an id are matched by content.
    #[test]
    fn the_same_card_back_on_the_board_leaves_the_bin() {
        let old = json!({"columns": [{"name": "A", "cards": []}], "bin": [with(c(4, "d"), json!({"binned": NOW})), with(c(0, "old"), json!({"binned": NOW}))]});
        let new = json!({"columns": [{"name": "A", "cards": [c(4, "d"), c(0, "old")]}]});
        let got = keep(old, new);
        assert!(got.get("bin").is_none_or(|b| b == &json!([])), "{got}");
    }

    /// Review M4: a card on the board with a binned card's id but other content (a crafted or
    /// buggy save) doesn't take the binned copy out of the Bin.
    #[test]
    fn another_card_with_a_binned_cards_id_leaves_the_binned_copy() {
        let binned = with(c(9, "Supplier contract notes"), json!({"binned": NOW, "deleted_by": "ann"}));
        let old = json!({"columns": [{"name": "A", "cards": []}], "bin": [binned.clone()]});
        let new = json!({"columns": [{"name": "A", "cards": [c(9, "x")]}]});
        assert_eq!(keep(old, new)["bin"], json!([binned]));
    }

    /// Review M1: a body that isn't a board can't replace a stored board (and wipe its Bin); the
    /// first save of a new or empty file is stored as sent.
    #[test]
    fn a_save_that_isnt_a_board_is_refused() {
        let old = serde_json::to_vec(&json!({"columns": [], "bin": [gone()]})).unwrap();
        for body in [&b"[]"[..], &b"null"[..], &b"{\"columns\":["[..], &b"not json"[..]] {
            assert_eq!(keep_bin(&old, body, NOW, "ben", "u2").map_err(|e| e.0), Err(400), "{}", String::from_utf8_lossy(body));
        }
        assert_eq!(keep_bin(b"", b"[]", NOW, "ben", "u2"), Ok(None));
    }

    /// Review M3: a Bin entry the app couldn't open (not an object, or missing a card field) is
    /// refused; one already stored that way is dropped, never put back.
    #[test]
    fn a_bin_entry_that_isnt_a_card_is_refused() {
        let old = json!({"columns": []});
        for bad in [json!(1), json!({"uid": 5}), json!("x"), with(c(5, "a"), json!({"checklist": [[1, "x"]]}))] {
            let new = json!({"columns": [], "bin": [bad]});
            assert_eq!(run(&old, &new).map_err(|e| e.0), Err(400), "{new}");
        }
        assert_eq!(run(&old, &json!({"columns": [], "bin": {}})).map_err(|e| e.0), Err(400));
        let stored = json!({"columns": [], "bin": [1, {"uid": 5}, gone()]});
        assert_eq!(keep(stored, json!({"columns": []}))["bin"], json!([gone()]));
    }

    /// Review M5: an oversized body and a Bin over the cap are refused, never trimmed.
    #[test]
    fn a_too_big_board_or_bin_is_refused() {
        let big = vec![b' '; MAX_BYTES + 1];
        assert_eq!(keep_bin(b"", &big, NOW, "ben", "u2").map_err(|e| e.0), Err(413));
        let full: Vec<Value> = (1..=MAX_BIN as u64).map(|n| with(c(n, "x"), json!({"binned": NOW}))).collect();
        let old = json!({"columns": [], "bin": full});
        assert!(run(&old, &json!({"columns": []})).is_ok());
        let one_more = json!({"columns": [], "bin": [c(MAX_BIN as u64 + 1, "y")]});
        assert_eq!(run(&old, &one_more).map_err(|e| e.0), Err(413));
    }

    /// Review N3: a stored Bin over the cap never blocks a save that adds nothing to it.
    #[test]
    fn a_stored_bin_over_the_cap_still_lets_a_save_through() {
        let over: Vec<Value> = (1..=MAX_BIN as u64 + 1).map(|n| with(c(n, "x"), json!({"binned": NOW}))).collect();
        let old = json!({"columns": [], "bin": over});
        assert!(run(&old, &json!({"columns": [{"name": "A", "limit": null, "cards": [c(99999, "live")]}]})).is_ok());
    }

    /// Review M2: a stored board that can't be read refuses the save; no file yet is no Bin.
    #[test]
    fn an_unreadable_board_refuses_the_save() {
        let dir = std::env::temp_dir().join(format!("kanbanbin-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(read_board(&dir).map_err(|e| e.0), Err(503), "a folder where the board should be");
        assert_eq!(read_board(&dir.join("missing.kanban")), Ok(Vec::new()));
        std::fs::remove_dir_all(&dir).ok();
    }
}
