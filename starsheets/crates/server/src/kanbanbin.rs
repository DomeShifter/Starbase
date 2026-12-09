//! Card 148 step 2e: a Kanban board's Bin list, kept by the server on every save.
//!
//! A board (`.kanban`) holds the cards in its Bin in a top-level `bin` list. Tabs from before the
//! Bin existed read the board without that list and save it back without it; the server puts it
//! back, so no save through `api/files` can lose a binned card. The server also owns each newly
//! binned card's Bin fields: `binned` = server time, `deleted_by` (+ `deleted_by_id`) = the
//! signed-in caller, `from` = where the card was on disk (a column name or "archive"); the
//! browser's clock and names are never believed. A binned card stays exactly as stored; it leaves
//! the Bin only when the save has it back on the board (someone edited it after it was binned:
//! nothing is lost). Deleting for good is not a save (step 2f, owner only).

use serde_json::{Map, Value, json};

/// The fields of a binned card that only the server writes.
const BIN_FIELDS: [&str; 4] = ["binned", "deleted_by", "deleted_by_id", "from"];

fn uid(card: &Value) -> u64 {
    card.get("uid").and_then(Value::as_u64).unwrap_or(0)
}

/// The same card: by its id when it has one, else (boards from before ids) by identical content.
fn same(a: &Value, b: &Value) -> bool {
    match (uid(a), uid(b)) {
        (0, 0) => a == b,
        (x, y) => x == y,
    }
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

/// The bytes to store for a save of a board whose bytes on disk are `old`, or `None` to store
/// `new` exactly as sent (nothing to keep or stamp, or not a board this can read).
pub fn keep_bin(old: &[u8], new: &[u8], now: &str, who: &str, who_id: &str) -> Option<Vec<u8>> {
    let Ok(Value::Object(mut sent)) = serde_json::from_slice::<Value>(new) else { return None };
    let old: Value = serde_json::from_slice(old).unwrap_or(Value::Null);
    let disk: Vec<Value> = old.get("bin").and_then(Value::as_array).cloned().unwrap_or_default();
    let sent_board = Value::Object(sent.clone());
    let live: Vec<&Value> = on_board(&sent_board).into_iter().map(|(c, _)| c).collect();
    let was = on_board(&old);
    let mut bin: Vec<Value> = Vec::new();
    // Binned cards on disk stay exactly as stored, unless the save has them back on the board.
    for card in &disk {
        if !live.iter().any(|c| same(c, card)) {
            bin.push(card.clone());
        }
    }
    // Cards newly binned by this save: the server's time and the caller, never the browser's.
    for card in sent.get("bin").and_then(Value::as_array).into_iter().flatten() {
        if disk.iter().any(|d| same(d, card)) {
            continue;
        }
        let mut card = card.clone();
        if let Some(obj) = card.as_object_mut() {
            let from = was.iter().find(|(c, _)| same(c, &Value::Object(obj.clone()))).map(|(_, place)| place.clone());
            let mut want: Map<String, Value> = Map::new();
            want.insert("binned".into(), json!(now));
            want.insert("deleted_by".into(), json!(who));
            want.insert("deleted_by_id".into(), json!(who_id));
            match from.or_else(|| obj.get("from").and_then(Value::as_str).map(str::to_string)) {
                Some(f) => want.insert("from".into(), json!(f)),
                None => None,
            };
            for k in BIN_FIELDS {
                match want.remove(k) {
                    Some(v) => obj.insert(k.into(), v),
                    None => obj.remove(k),
                };
            }
        }
        bin.push(card);
    }
    let bin = Value::Array(bin);
    let unchanged = match sent.get("bin") {
        Some(b) => *b == bin,
        None => bin.as_array().is_some_and(Vec::is_empty),
    };
    if unchanged {
        return None;
    }
    sent.insert("bin".into(), bin);
    serde_json::to_vec(&Value::Object(sent)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2026-12-09T12:00:00Z";

    fn keep(old: Value, new: Value) -> Value {
        let new_bytes = serde_json::to_vec(&new).unwrap();
        match keep_bin(&serde_json::to_vec(&old).unwrap(), &new_bytes, NOW, "ben", "u2") {
            Some(b) => serde_json::from_slice(&b).unwrap(),
            None => new,
        }
    }

    /// A save from a tab that doesn't know the Bin (no `bin` list) keeps the Bin on disk.
    #[test]
    fn an_old_tab_save_keeps_the_boards_bin() {
        let gone = json!({"uid": 9, "title": "gone", "binned": "2026-12-01T00:00:00Z", "deleted_by": "ann", "deleted_by_id": "u1", "from": "To do"});
        let old = json!({"columns": [{"name": "To do", "cards": [{"uid": 1, "title": "a"}]}], "bin": [gone.clone()]});
        let new = json!({"columns": [{"name": "To do", "cards": [{"uid": 1, "title": "a edited"}]}]});
        let got = keep(old, new);
        assert_eq!(got["bin"], json!([gone]));
        assert_eq!(got["columns"][0]["cards"][0]["title"], "a edited");
    }

    /// A newly binned card gets the server's time, the caller and where it was on disk; the
    /// browser's values are not believed. Later saves can't change it.
    #[test]
    fn a_card_binned_gets_server_time() {
        let old = json!({"columns": [{"name": "Doing", "cards": [{"uid": 1, "title": "a"}, {"uid": 2, "title": "b"}]}]});
        let forged = json!({"uid": 1, "title": "a", "binned": "1999-01-01T00:00:00Z", "deleted_by": "ann", "deleted_by_id": "u1", "from": "Done"});
        let new = json!({"columns": [{"name": "Doing", "cards": [{"uid": 2, "title": "b"}]}], "bin": [forged]});
        let got = keep(old, new);
        assert_eq!(got["bin"], json!([{"uid": 1, "title": "a", "binned": NOW, "deleted_by": "ben", "deleted_by_id": "u2", "from": "Doing"}]));
        // A later save that sends other Bin fields (or other text) for it: the stored card stays.
        let mut later = got.clone();
        later["bin"][0]["binned"] = json!("2030-01-01T00:00:00Z");
        later["bin"][0]["title"] = json!("swapped");
        let again = keep(got.clone(), later);
        assert_eq!(again["bin"], got["bin"]);
    }

    /// A save that changes nothing about the Bin is stored exactly as sent.
    #[test]
    fn a_save_with_no_bin_change_is_stored_as_sent() {
        let old = json!({"columns": [], "bin": [{"uid": 3, "title": "c", "binned": NOW}]});
        let same = serde_json::to_vec(&old).unwrap();
        assert!(keep_bin(&same, &same, NOW, "ben", "u2").is_none());
        let plain = br#"{"columns":[]}"#;
        assert!(keep_bin(br#"{"columns":[{"name":"x","cards":[]}]}"#, plain, NOW, "ben", "u2").is_none());
        assert!(keep_bin(b"", b"not json", NOW, "ben", "u2").is_none());
    }

    /// A binned card back on the board (edited after it was binned) leaves the Bin: it is kept on
    /// the board, nothing is lost. Legacy cards without an id are matched by identical content.
    #[test]
    fn a_card_back_on_the_board_leaves_the_bin() {
        let old = json!({"columns": [{"name": "A", "cards": []}], "bin": [{"uid": 4, "title": "d", "binned": NOW}, {"title": "old", "binned": NOW}]});
        let new = json!({"columns": [{"name": "A", "cards": [{"uid": 4, "title": "d edited"}]}]});
        let got = keep(old, new);
        assert_eq!(got["bin"], json!([{"title": "old", "binned": NOW}]));
    }
}
