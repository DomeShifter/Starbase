//! Card 148 step 2e: a Kanban board's Bin list, kept by the server on every save.
//!
//! A board (`.kanban`) holds the cards in its Bin in a top-level `bin` list. Tabs from before the
//! Bin existed read the board without that list and save it back without it; the server puts it
//! back, so no save through `api/files` can lose a binned card. The server also owns each newly
//! binned card's Bin fields: `binned` = server time, `deleted_by` (+ `deleted_by_id`) = the
//! signed-in caller, `from` = where the card was on disk (a column name or "archive"); the
//! browser's clock and names are never believed. A binned card stays exactly as stored; it leaves
//! the Bin only when the save has the same card (same id and content) back on the board. Deleting for good is not a save (step 2f, owner only).
//!
//! Step 2f: one card's Bin ops ([`item_op`]: bin, restore, delete forever), 30 days in the Bin
//! ([`purge_board`], hourly [`purge_boards`]), a `gone` list of cards deleted for good (a stale tab
//! can't bin them again) and the number rule (a number once given is never given again).

use crate::kanbanfields::{Saver, settle, whole};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use starsheets_sync::boardcolumns;
use starsheets_sync::clash::{KANBAN_CARD_CHECKLIST, KANBAN_CARD_TEXT};
use std::collections::HashMap;

/// The fields of a binned card that only the server writes.
pub(crate) const BIN_FIELDS: [&str; 5] = ["binned", "deleted_by", "deleted_by_id", "from", FROM_COLUMN];
/// Card 536: the id of the column a binned card was in; its name (`from`) may be another by the time it is restored.
const FROM_COLUMN: &str = "from_column";

/// The biggest board a save may send (the same cap as a notebook).
pub const MAX_BYTES: usize = crate::notes::MAX as usize;

/// The most cards a board's Bin may hold; a save that would go over it is refused, never trimmed.
pub const MAX_BIN: usize = 5000;

/// Why a board save was refused: the status and a plain reason.
pub type Refused = (u16, &'static str);

/// Tests: reading these boards fails (review T1), so the route's 503 arm is reached.
#[cfg(test)]
pub static FAIL_READ: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn uid(card: &Value) -> u64 {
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
    let item = |i: &Value| i.as_array().is_some_and(|a| a.len() == 2 && a[0].is_boolean() && a[1].is_string());
    let number = o.get("number").is_none_or(|n| n.is_null() || n.is_u64());
    let id = o.get("uid").is_none_or(Value::is_u64);
    // Review N4: the required fields come from the list the app's `Card` is tested against.
    KANBAN_CARD_TEXT.iter().all(|k| o.get(*k).is_some_and(Value::is_string))
        && number
        && id
        && o.get(KANBAN_CARD_CHECKLIST).and_then(Value::as_array).is_some_and(|a| a.iter().all(item))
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

pub(crate) fn number(card: &Value) -> Option<u64> {
    card.get("number").and_then(Value::as_u64)
}

/// Cards that look alike: all that is on each, and its place.
type Places = Vec<(Value, String)>;

/// Cards found by the shared same-card rule (review L5: `starsheets_sync::clash::same_card`, the
/// rule the app's merge uses): ids decide when both cards have one, otherwise number + content.
#[derive(Default)]
struct Cards {
    by_uid: HashMap<u64, Places>,
    by_nc: HashMap<(Option<u64>, String), Places>,
    zero: HashMap<(Option<u64>, String), Places>,
}

impl Cards {
    fn of<'a>(cards: impl IntoIterator<Item = (&'a Value, String)>) -> Self {
        let mut out = Self::default();
        for (card, place) in cards {
            out.add(card, place);
        }
        out
    }

    fn add(&mut self, card: &Value, place: String) {
        let (n, c, all) = (number(card), content(card), whole(card));
        match uid(card) {
            0 => self.zero.entry((n, c.clone())).or_default().push((all.clone(), place.clone())),
            u => self.by_uid.entry(u).or_default().push((all.clone(), place.clone())),
        }
        self.by_nc.entry((n, c)).or_default().push((all, place));
    }

    /// Where the same card sits; `exact` also needs the same content (review M4) and the same values
    /// in the board's own fields (card 595): the text alone can't tell two of those apart.
    fn find<'a>(&'a self, card: &Value, exact: bool) -> Option<&'a String> {
        let (n, c) = (number(card), content(card));
        let all = if exact { whole(card) } else { Value::Null };
        let pick = |v: &Places| v.iter().position(|(other, _)| !exact || *other == all);
        let of = |v: Option<&'a Places>| v.and_then(|v| pick(v).map(|i| &v[i].1));
        match uid(card) {
            0 => of(self.by_nc.get(&(n, c))),
            u => of(self.by_uid.get(&u)).or_else(|| of(self.zero.get(&(n, c)))),
        }
    }
}

/// The most entries the `gone` list keeps (the oldest go first).
const MAX_GONE: usize = 20_000;

/// A card deleted for good, as the `gone` list records it: its id, or (no id) its number + content.
fn gone_key(card: &Value) -> String {
    match uid(card) {
        0 => {
            let d = Sha256::digest(json!([number(card), content(card)]).to_string().as_bytes());
            format!("c{}", d.iter().take(12).map(|b| format!("{b:02x}")).collect::<String>())
        }
        u => format!("u{u}"),
    }
}

/// Review L1: whether this card was deleted for good (same rule as [`Cards::find`]).
fn is_gone(gone: &[String], card: &Value) -> bool {
    let by_content = {
        let mut c = card.clone();
        if let Some(o) = c.as_object_mut() {
            o.remove("uid");
        }
        gone_key(&c)
    };
    // Review L3 (2f): the content key only for cards without an id or with a number, so a new
    // id-less-number card with the same text as a forgotten one is never taken for it.
    let keyed = uid(card) == 0 || number(card).is_some();
    gone.iter().any(|g| (keyed && *g == by_content) || (uid(card) != 0 && *g == gone_key(card)))
}

fn gone_list(board: &Value) -> Vec<String> {
    board.get("gone").and_then(Value::as_array).into_iter().flatten().filter_map(|g| g.as_str().map(str::to_string)).collect()
}

/// Records a card deleted for good and keeps its number counted (review L2).
fn forget_card(board: &mut Map<String, Value>, card: &Value) {
    let whole = Value::Object(board.clone());
    let mut gone = gone_list(&whole);
    // Review M1 (2f): never record an id as gone while a live card with that id is on the board
    // (the N1 state: an edited live copy plus an old Bin copy); that live card must still go to
    // the Bin when it is deleted later.
    let live = uid(card) != 0 && on_board(&whole).iter().any(|(c, _)| uid(c) == uid(card));
    if !live {
        gone.push(gone_key(card));
    }
    if gone.len() > MAX_GONE {
        gone.drain(..gone.len() - MAX_GONE);
    }
    board.insert("gone".into(), json!(gone));
    let last = board.get("last_number").and_then(Value::as_u64).unwrap_or(0);
    if let Some(n) = number(card).filter(|n| *n > last) {
        board.insert("last_number".into(), json!(n));
    }
}

/// The highest number this board has given: its `last_number` and every card's (board and Bin).
fn top_number(board: &Value) -> u64 {
    let last = board.get("last_number").and_then(Value::as_u64).unwrap_or(0);
    let bin = board.get("bin").and_then(Value::as_array).into_iter().flatten();
    on_board(board).into_iter().map(|(c, _)| c).chain(bin).filter_map(number).fold(last, u64::max)
}

/// The bytes to store for a save of a board whose bytes on disk are `old`: `Ok(None)` stores `new`
/// exactly as sent, `Err` refuses the save and nothing is written. Refused: a body over
/// [`MAX_BYTES`]; a body that isn't a board when the stored file is one (it would wipe the Bin);
/// a Bin entry that isn't a card the app can open; a Bin over [`MAX_BIN`] cards.
/// The stored board's bytes before a save: none when there is no file yet; any other read error
/// refuses the save (an unreadable board is never taken as one with an empty Bin).
pub fn read_board(path: &std::path::Path) -> Result<Vec<u8>, Refused> {
    #[cfg(test)]
    let read = if FAIL_READ.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|p| p == path) {
        Err(std::io::Error::other("injected"))
    } else {
        std::fs::read(path)
    };
    #[cfg(not(test))]
    let read = std::fs::read(path);
    match read {
        Ok(b) => Ok(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => {
            eprintln!("kanban: reading {}: {e}", path.display());
            Err((503, "The board couldn't be read, so nothing was saved. Try again."))
        }
    }
}

pub fn keep_bin(old: &[u8], new: &[u8], by: &Saver) -> Result<Option<Vec<u8>>, Refused> {
    let Saver { now, who, who_id, .. } = *by;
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
    let mut sent_bin: Vec<Value> = match sent.remove("bin") {
        None => Vec::new(),
        Some(Value::Array(a)) => a,
        Some(_) => return Err((400, "That board's Bin isn't a list of cards, so it wasn't saved.")),
    };
    if !sent_bin.iter().all(is_card) {
        return Err((400, "That board's Bin has something that isn't a card, so it wasn't saved."));
    }
    let disk: Vec<&Value> = old.get("bin").and_then(Value::as_array).into_iter().flatten().filter(|c| is_card(c)).collect();
    let gone = gone_list(&old);
    // A binned card leaves the Bin only when the save has the SAME card back on the board (the
    // shared same-card rule and the same content): anything else keeps the stored copy.
    let mut sent_board = Value::Object(std::mem::take(&mut sent));
    // Card 536: first, so that a card's column is known by its id.
    let mut changed = boardcolumns::keep_ids(&old, &mut sent_board);
    // Card 595: fields a tab from before them left out, and the cards' own dates.
    changed |= settle(&old, &mut sent_board, &mut sent_bin, by);
    // Review M1 (2g): a save that would hold two live cards with one id is refused (409: the tab
    // fetches the newer board, merges and tries again), since a later merge would overwrite one of
    // them. A board already stored that way is not made worse, so it can still be saved.
    let ids = |b: &Value| {
        let mut n: HashMap<u64, usize> = HashMap::new();
        for (c, _) in on_board(b) {
            if uid(c) != 0 {
                *n.entry(uid(c)).or_default() += 1;
            }
        }
        n
    };
    let had_ids = ids(&old);
    if ids(&sent_board).iter().any(|(u, n)| *n > 1 && *n > had_ids.get(u).copied().unwrap_or(1)) {
        return Err((409, "That board changed since. Reload the board and try again."));
    }
    let live = Cards::of(on_board(&sent_board));
    let was = Cards::of(on_board(&old));
    let Value::Object(board) = sent_board else { unreachable!() };
    sent = board;
    let mut bin: Vec<Value> = Vec::new();
    let mut stored = Cards::default();
    let mut added = 0usize;
    // Ids this save put in the Bin itself (its copy is the newest; M6 adds no second one).
    let mut sent_binned: Vec<u64> = Vec::new();
    for card in &disk {
        stored.add(card, String::new());
        if live.find(card, true).is_none() {
            bin.push((*card).clone());
        }
    }
    // Cards newly binned by this save: the server's time and the caller, never the browser's.
    for mut card in sent_bin.iter().cloned() {
        // Review L1: a card deleted for good (by its owner or after 30 days) can't be put back in
        // the Bin by a tab that still shows it there.
        // Review M1 (2f): a card that is live on the stored board was never deleted for good.
        // Review Medium (2f re-review): when the card is live on the stored board, the Bin copy must
        // be the SAME card (id and content);
        // an edited live card binned next to an old Bin copy of it (the N1 state) keeps its edit.
        // A Bin copy changed by a tab (no live card with that id) still can't rewrite the entry.
        let live_before = was.find(&card, false).is_some();
        if stored.find(&card, true).is_some() || (!live_before && (stored.find(&card, false).is_some() || is_gone(&gone, &card))) {
            continue;
        }
        let from = was.find(&card, false).cloned();
        let from_column = boardcolumns::of_card(&old, uid(&card));
        let Some(obj) = card.as_object_mut() else { continue };
        let mut want: Map<String, Value> = Map::new();
        want.insert("binned".into(), json!(now));
        want.insert("deleted_by".into(), json!(who));
        want.insert("deleted_by_id".into(), json!(who_id));
        if let Some(f) = from.or_else(|| obj.get("from").and_then(Value::as_str).map(str::to_string)) {
            want.insert("from".into(), json!(f));
        }
        if let Some(id) = from_column {
            want.insert(FROM_COLUMN.into(), json!(id));
        }
        for k in BIN_FIELDS {
            match want.remove(k) {
                Some(v) => obj.insert(k.into(), v),
                None => obj.remove(k),
            };
        }
        if uid(&card) != 0 {
            sent_binned.push(uid(&card));
        }
        stored.add(&card, String::new());
        bin.push(card);
        added += 1;
    }
    // Review M6: a card the stored board holds that this save leaves out (not on the board, not
    // sent in the Bin) goes to the Bin with the server's time and the caller; a save never deletes
    // a card for good. A card from before ids still on the board under its number (an edit) stays.
    let live_numbers: Vec<u64> = on_board(&Value::Object(sent.clone())).into_iter().filter_map(|(c, _)| number(c)).collect();
    for (card, place) in on_board(&old) {
        let legacy_edit = uid(card) == 0 && number(card).is_some_and(|n| live_numbers.contains(&n));
        let sent_it = uid(card) != 0 && sent_binned.contains(&uid(card));
        if !is_card(card) || live.find(card, false).is_some() || legacy_edit || sent_it || stored.find(card, true).is_some() {
            continue;
        }
        let mut card = card.clone();
        card["binned"] = json!(now);
        card["deleted_by"] = json!(who);
        card["deleted_by_id"] = json!(who_id);
        card["from"] = json!(place);
        if let Some(id) = boardcolumns::of_card(&old, uid(&card)) {
            card[FROM_COLUMN] = json!(id);
        }
        card["changed"] = by.stamp();
        stored.add(&card, String::new());
        bin.push(card);
        added += 1;
    }
    // Review round 3 (2g): every Bin row without a valid server time (made by a client, from
    // before stamps, or edited by hand) is stamped now, in this same write, so after any saved
    // write no stored Bin row is unstamped and no tab has to read the board back to learn it.
    for card in &mut bin {
        if card.get("binned").and_then(Value::as_str).and_then(crate::notes::stamp_secs).is_none() {
            card["binned"] = json!(now);
        }
    }
    // Review N3: only cards this save adds count against the cap, so a stored Bin already at or
    // over it never blocks a save that adds nothing.
    if added > 0 && bin.len() > MAX_BIN {
        return Err((413, "That board's Bin is full (5,000 cards), so it wasn't saved."));
    }
    // Review L1: the `gone` list is the server's; a save can't drop, change or plant it (2f: a
    // sent list is ignored, and the field is removed when the stored list is empty).
    if gone.is_empty() {
        changed |= sent.remove("gone").is_some();
    } else if sent.get("gone") != Some(&json!(gone)) {
        sent.insert("gone".into(), json!(gone));
        changed = true;
    }
    // Review L2: a number once given (on the board, in the Bin, or deleted for good) is never
    // given again. A new card (an id the board has never held) carrying an old number gets a new
    // one; `last_number` never goes down. Cards from before ids keep theirs (they can't be told
    // apart from an edit).
    let floor = top_number(&old);
    let legacy: Vec<u64> = on_board(&old).into_iter().filter(|(c, _)| uid(c) == 0).filter_map(|(c, _)| number(c)).collect();
    let mut sent_v = Value::Object(std::mem::take(&mut sent));
    // Review L2 (2f): a sent `last_number` (or card number) counts only up to the stored top plus
    // one per card the save holds, and every step saturates, so u64::MAX can't overflow.
    let held = on_board(&sent_v).len() as u64;
    let mut top = floor.max(top_number(&sent_v).min(floor.saturating_add(held)));
    for card in cards_mut(&mut sent_v) {
        let Some(n) = number(card) else { continue };
        let fresh = uid(card) != 0 && was.find(card, false).is_none() && stored.find(card, false).is_none();
        if fresh && n <= floor && !legacy.contains(&n) {
            top = top.saturating_add(1);
            card["number"] = json!(top);
            changed = true;
        }
    }
    let Value::Object(board) = sent_v else { unreachable!() };
    sent = board;
    if sent.get("last_number").and_then(Value::as_u64).unwrap_or(0) != top {
        sent.insert("last_number".into(), json!(top));
        changed = true;
    }
    if !changed && bin == sent_bin && (had || bin.is_empty()) {
        return Ok(None);
    }
    if had || !bin.is_empty() {
        sent.insert("bin".into(), Value::Array(bin));
    }
    serde_json::to_vec(&Value::Object(sent)).map(Some).map_err(|_| (500, "That board couldn't be saved. Try again."))
}

/// Every card on a board (columns, then archive), to change in place.
/// Review round 3 (2g): what a board save answers about the stored Bin, so the tab takes the
/// server's stamps from the save itself (no read back): each row's id, time and who, plus number
/// and title for rows from before ids, and the ids deleted for good.
pub fn stamps(stored: &[u8]) -> Value {
    let board: Value = serde_json::from_slice(stored).unwrap_or(Value::Null);
    let bin: Vec<Value> = board
        .get("bin")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|c| is_card(c))
        .map(|c| {
            let mut s = json!({"uid": uid(c), "binned": c["binned"], "deleted_by": c["deleted_by"]});
            if uid(c) == 0 {
                s["number"] = c["number"].clone();
                s["title"] = c["title"].clone();
            }
            s
        })
        .collect();
    json!({"bin": bin, "gone": gone_list(&board)})
}

pub(crate) fn cards_mut(board: &mut Value) -> Vec<&mut Value> {
    let mut out: Vec<&mut Value> = Vec::new();
    let Some(o) = board.as_object_mut() else { return out };
    let mut columns = None;
    let mut archive = None;
    for (k, v) in o.iter_mut() {
        match k.as_str() {
            "columns" => columns = Some(v),
            "archive" => archive = Some(v),
            _ => {}
        }
    }
    for column in columns.and_then(Value::as_array_mut).into_iter().flatten() {
        out.extend(column.get_mut("cards").and_then(Value::as_array_mut).into_iter().flatten());
    }
    out.extend(archive.and_then(Value::as_array_mut).into_iter().flatten());
    out
}

/// A board's Bin list, made when missing.
fn bin(board: &mut Map<String, Value>) -> &mut Vec<Value> {
    if !board.get("bin").is_some_and(Value::is_array) {
        board.insert("bin".into(), json!([]));
    }
    board.get_mut("bin").and_then(Value::as_array_mut).expect("just made")
}

/// Card 148 step 2f: one card's Bin op on the stored board `old`, by the card's id. Returns the
/// bytes to store (None: nothing changed) and the card as it is now. `seen`: the binned time a
/// queued restore saw (binned again since = a different delete, refused). Forget (delete for good)
/// is only for the board's owner: the caller checks that.
pub fn item_op(old: &[u8], what: &str, id: u64, seen: Option<&str>, by: &Saver) -> Result<(Option<Vec<u8>>, Value), Refused> {
    let Saver { now, who, who_id, .. } = *by;
    const GONE: Refused = (404, "That card was deleted for good.");
    const MISSING: Refused = (404, "That card isn't on this board.");
    const NOT_BINNED: Refused = (409, "That isn't in the Bin any more.");
    let Ok(Value::Object(mut board)) = serde_json::from_slice::<Value>(old) else {
        return Err((503, "The board couldn't be read, so nothing was changed. Try again."));
    };
    let gone = gone_list(&Value::Object(board.clone()));
    // Review Medium (2f re-review): two Bin copies can share an id (an old copy and a later edit);
    // the `binned` time the client names picks which one, else the first.
    let in_bin = board.get("bin").and_then(Value::as_array).and_then(|b| {
        let hit = |c: &Value| id != 0 && uid(c) == id && is_card(c);
        // Review M2 (2g): Delete forever never falls back to another copy than the one named.
        // Review M2b (2g): restore and forget without a binned time pick nothing (409 below);
        // a copy is never picked by its place in the list.
        match seen {
            Some(s) => {
                b.iter().position(|c| hit(c) && c["binned"].as_str() == Some(s)).or_else(|| (what == "bin").then(|| b.iter().position(hit)).flatten())
            }
            None if what == "bin" => b.iter().position(hit),
            None => None,
        }
    });
    let mut v = Value::Object(std::mem::take(&mut board));
    let on = id != 0 && cards_mut(&mut v).iter().any(|c| uid(c) == id);
    let Value::Object(b) = v else { unreachable!() };
    board = b;
    let why_not = |on: bool| {
        if on {
            NOT_BINNED
        } else if id != 0 && gone.contains(&format!("u{id}")) {
            GONE
        } else {
            MISSING
        }
    };
    let out = match what {
        "bin" => {
            if let Some(i) = in_bin {
                // Already in the Bin (another tab, or a queued delete): nothing to do.
                return Ok((None, board["bin"][i].clone()));
            }
            if !on {
                return Err(why_not(false));
            }
            let whole = Value::Object(board);
            let column_id = boardcolumns::of_card(&whole, id);
            let Value::Object(b) = whole else { unreachable!() };
            board = b;
            let mut card = Value::Null;
            let mut from = String::new();
            for column in board.get_mut("columns").and_then(Value::as_array_mut).into_iter().flatten() {
                let name = column.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                if let Some(cards) = column.get_mut("cards").and_then(Value::as_array_mut)
                    && let Some(i) = cards.iter().position(|c| uid(c) == id)
                {
                    card = cards.remove(i);
                    from = name;
                    break;
                }
            }
            if card.is_null()
                && let Some(cards) = board.get_mut("archive").and_then(Value::as_array_mut)
                && let Some(i) = cards.iter().position(|c| uid(c) == id)
            {
                card = cards.remove(i);
                from = "archive".into();
            }
            if !is_card(&card) {
                return Err((409, "That card can't be put in the Bin as it is. Reload the board and try again."));
            }
            if bin(&mut board).len() >= MAX_BIN {
                return Err((413, "That board's Bin is full (5,000 cards)."));
            }
            card["binned"] = json!(now);
            card["deleted_by"] = json!(who);
            card["deleted_by_id"] = json!(who_id);
            card["from"] = json!(from);
            if let Some(column) = column_id {
                card[FROM_COLUMN] = json!(column);
            }
            card["changed"] = by.stamp();
            bin(&mut board).push(card.clone());
            card
        }
        "restore" | "forget" => {
            let named_other = board.get("bin").and_then(Value::as_array).is_some_and(|b| b.iter().any(|c| id != 0 && uid(c) == id && is_card(c)));
            if in_bin.is_none() && named_other {
                return Err((409, "That card was deleted again since. Nothing has been changed."));
            }
            let Some(i) = in_bin else { return Err(why_not(on)) };
            if what == "restore" && seen.is_some_and(|s| board["bin"][i]["binned"].as_str() != Some(s)) {
                return Err((409, "That card was deleted again since. Nothing has been changed."));
            }
            let mut card = bin(&mut board).remove(i);
            if what == "forget" {
                forget_card(&mut board, &card);
                card
            } else {
                let from = card.get("from").and_then(Value::as_str).unwrap_or("").to_string();
                let from_column = card.get(FROM_COLUMN).and_then(Value::as_u64).filter(|id| *id != 0);
                if let Some(o) = card.as_object_mut() {
                    for k in BIN_FIELDS {
                        o.remove(k);
                    }
                    o.insert("changed".into(), by.stamp());
                }
                restore_card(&mut board, card, (&from, from_column), on)
            }
        }
        _ => return Err((404, "not found")),
    };
    if board.get("bin").and_then(Value::as_array).is_some_and(Vec::is_empty) {
        board.remove("bin");
    }
    let bytes = serde_json::to_vec(&Value::Object(board)).map_err(|_| (500, "That board couldn't be saved. Try again."))?;
    if bytes.len() > MAX_BYTES {
        return Err((413, "That board is too big to save (25 MB at most)."));
    }
    Ok((Some(bytes), out))
}

/// Puts a restored card back where it came from: its column (or the archive); review L3: a column
/// that is gone means the first column, and a board with no columns gets one, so nothing is lost.
/// Review N1: when the board already has a live card with this id (an edit a merge kept while the
/// server kept the binned copy), the same card is just dropped from the Bin; a different one comes
/// back as its own card with a new id (and a new number), never two live cards with one id.
fn restore_card(board: &mut Map<String, Value>, mut card: Value, (from, from_column): (&str, Option<u64>), live_twin: bool) -> Value {
    if live_twin {
        let mut v = Value::Object(std::mem::take(board));
        let twin = cards_mut(&mut v).into_iter().find(|c| uid(c) == uid(&card)).map(|c| c.clone());
        let Value::Object(b) = v else { unreachable!() };
        *board = b;
        if let Some(t) = twin.filter(|t| whole(t) == whole(&card)) {
            return t;
        }
        let fresh = u64::from_str_radix(&crate::store::random_hex(7)[..13], 16).unwrap_or(1).max(1);
        card["uid"] = json!(fresh);
        if number(&card).is_some() {
            let top = top_number(&Value::Object(board.clone())).saturating_add(1);
            card["number"] = json!(top);
            board.insert("last_number".into(), json!(top));
        }
    }
    if from == "archive" {
        if !board.get("archive").is_some_and(Value::is_array) {
            board.insert("archive".into(), json!([]));
        }
        board["archive"].as_array_mut().expect("just made").push(card.clone());
        return card;
    }
    if !board.get("columns").and_then(Value::as_array).is_some_and(|c| !c.is_empty()) {
        board.insert("columns".into(), json!([{"name": "To do", "limit": null, "cards": []}]));
    }
    let by_id = boardcolumns::of_columns(&board["columns"]).iter().position(|id| from_column == Some(*id));
    let columns = board["columns"].as_array_mut().expect("just made");
    let by_name = || columns.iter().position(|c| c.get("name").and_then(Value::as_str) == Some(from) && c.get("cards").is_some_and(Value::is_array));
    let at = by_id.or_else(by_name).unwrap_or(0);
    if !columns[at].get("cards").is_some_and(Value::is_array) {
        columns[at]["cards"] = json!([]);
    }
    columns[at]["cards"].as_array_mut().expect("just made").push(card.clone());
    card
}

/// How long the hourly pass waits after a board was written before it touches it.
const GRACE: i64 = 60;
/// A clock that moved forward more than this since the last pass deletes nothing that pass.
const CLOCK_JUMP: i64 = 2 * 86400;

/// Card 148 step 2f: the cards that have been in this board's Bin for BIN_DAYS (by the server's
/// own `binned` stamp, never the file's date or the browser's) go for good, recorded in `gone`
/// with their numbers kept counted. A stamp that is missing, unreadable or in the future (a clock
/// that was wrong) is stamped `now`: a full 30 days, never shorter. None: nothing to change.
pub fn purge_board(bytes: &[u8], now: i64) -> Option<(Vec<u8>, usize)> {
    let Ok(Value::Object(mut board)) = serde_json::from_slice::<Value>(bytes) else { return None };
    let list = board.get("bin").and_then(Value::as_array)?.clone();
    let too_old = now - crate::store::BIN_DAYS * 86400;
    let stamp = format!("{}Z", crate::clock::iso(now));
    let (mut keep, mut dropped, mut changed) = (Vec::new(), Vec::new(), false);
    for mut card in list {
        match card.get("binned").and_then(Value::as_str).and_then(crate::notes::stamp_secs) {
            Some(t) if t <= now + GRACE => {
                if t >= too_old {
                    keep.push(card)
                } else {
                    dropped.push(card)
                }
            }
            _ => {
                card["binned"] = json!(stamp);
                changed = true;
                keep.push(card);
            }
        }
    }
    if dropped.is_empty() && !changed {
        return None;
    }
    for card in &dropped {
        forget_card(&mut board, card);
    }
    if keep.is_empty() {
        board.remove("bin");
    } else {
        board.insert("bin".into(), Value::Array(keep));
    }
    serde_json::to_vec(&Value::Object(board)).ok().map(|b| (b, dropped.len()))
}

/// The hourly pass over every board in the Drive (from the file index, never a disk walk). Each
/// board is checked to be a plain file (no links), boards written in the last minute wait for the
/// next pass, and a clock that jumped forward pauses the whole pass. One write per board (temp +
/// rename): a crash leaves the old board whole. Callers hold the store lock. Returns cards deleted.
pub fn purge_boards(store: &crate::store::Store, now: i64) -> usize {
    let record = store.meta().join("kanban-bin.json");
    let last = std::fs::read(&record).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v["clock"].as_i64());
    let _ = std::fs::write(&record, json!({"clock": now}).to_string());
    if last.is_some_and(|l| now - l > CLOCK_JUMP) {
        eprintln!("kanban bin: the clock moved forward more than 2 days; nothing deleted this time");
        return 0;
    }
    let mut total = 0;
    for path in store.index().values().filter(|p| crate::store::is_board(p)) {
        let Some(full) = store.safe_file(path) else { continue };
        let Ok(meta) = std::fs::symlink_metadata(&full) else { continue };
        let written = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
        if !meta.is_file() || written.is_none_or(|w| w > now - GRACE) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&full) else { continue };
        let Some((out, n)) = purge_board(&bytes, now) else { continue };
        match store.write_over(&full, &out, Some(&crate::store::Store::file_version(&meta))) {
            Ok(true) => total += n,
            // Written meanwhile: the next pass looks at it again.
            Ok(false) => {}
            Err(e) => eprintln!("kanban bin: {path}: {e}"),
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2026-12-09T12:00:00Z";
    const BEN: Saver = Saver { now: NOW, who: "ben", who_id: "u2", knows_fields: true };
    const ANN: Saver = Saver { now: NOW, who: "ann", who_id: "u1", knows_fields: true };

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
        keep_bin(&serde_json::to_vec(old).unwrap(), &serde_json::to_vec(new).unwrap(), &BEN)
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
        let forged =
            with(c(1, "a"), json!({"binned": "1999-01-01T00:00:00Z", "deleted_by": "ann", "deleted_by_id": "u1", "from": "Done", "from_column": 5}));
        let new = json!({"columns": [{"name": "Doing", "cards": [c(2, "b")]}], "bin": [forged]});
        let got = keep(old, new);
        let mut want = with(c(1, "a"), json!({"binned": NOW, "deleted_by": "ben", "deleted_by_id": "u2", "from": "Doing", "changed": BEN.stamp()}));
        want["from_column"] = json!(boardcolumns::ids(&[(0, "Doing")], &[])[0]);
        assert_eq!(got["bin"], json!([want]));
        let mut later = got.clone();
        later["bin"][0]["binned"] = json!("2030-01-01T00:00:00Z");
        later["bin"][0]["title"] = json!("swapped");
        let again = keep(got.clone(), later);
        assert_eq!(again["bin"], got["bin"]);
    }

    /// A save that changes nothing about the Bin is stored exactly as sent.
    /// Review round 3 (2g), sequence (b): a Bin row stored without a valid time (from before
    /// stamps, or edited by hand) is stamped by the first save, in the same write, and the save
    /// answer carries the stamps (no read back).
    #[test]
    fn every_save_stamps_every_unstamped_bin_row() {
        let old = json!({"columns": [{"name": "A", "cards": [c(1, "a")]}], "bin": [c(0, "legacy"), with(c(3, "typo"), json!({"binned": "yesterday"})), with(c(4, "ok"), json!({"binned": "2026-12-01T00:00:00Z"}))]});
        let new = json!({"columns": [{"name": "A", "cards": [c(1, "a edited")]}]});
        let got = keep(old, new);
        let times: Vec<&str> = got["bin"].as_array().unwrap().iter().map(|c| c["binned"].as_str().unwrap_or("")).collect();
        assert_eq!(times, [NOW, NOW, "2026-12-01T00:00:00Z"], "no stored Bin row is unstamped after a save");
        let answer = stamps(&serde_json::to_vec(&got).unwrap());
        assert_eq!(answer["bin"][0]["binned"], json!(NOW));
        assert_eq!(answer["bin"][0]["title"], json!("legacy"));
    }

    #[test]
    fn a_save_with_no_bin_change_is_stored_as_sent() {
        let old = json!({"columns": [], "bin": [gone()]});
        let same = serde_json::to_vec(&old).unwrap();
        assert_eq!(keep_bin(&same, &same, &BEN), Ok(None));
        assert_eq!(keep_bin(br#"{"columns":[]}"#, br#"{"columns":[],"bin":[]}"#, &BEN), Ok(None));
        assert_eq!(keep_bin(br#"{"columns":[{"name":"x","cards":[]}]}"#, br#"{"columns":[]}"#, &BEN), Ok(None));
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
            assert_eq!(keep_bin(&old, body, &BEN).map_err(|e| e.0), Err(400), "{}", String::from_utf8_lossy(body));
        }
        assert_eq!(keep_bin(b"", b"[]", &BEN), Ok(None));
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
        assert_eq!(keep_bin(b"", &big, &BEN).map_err(|e| e.0), Err(413));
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
        let saved = keep(old, json!({"columns": [{"name": "A", "limit": null, "cards": [c(99999, "live")]}]}));
        assert_eq!(saved["bin"].as_array().map(Vec::len), Some(MAX_BIN + 1), "review T2: the saved Bin still has every card");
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

    /// Review L5: the server finds "the same card" exactly as the shared rule the app's merge uses.
    #[test]
    fn the_server_matches_cards_by_the_shared_rule() {
        let n = |uid: u64, num: Option<u64>, t: &str| with(c(uid, t), json!({"number": num}));
        let cards =
            [n(0, Some(1), "a"), n(0, Some(2), "a"), n(5, Some(1), "a"), n(5, Some(1), "b"), n(6, Some(1), "a"), n(0, None, "a"), n(7, None, "a")];
        for a in &cards {
            let index = Cards::of([(a, "x".to_string())]);
            for b in &cards {
                let shared = starsheets_sync::clash::same_card(uid(a), uid(b), number(a), number(b), || content(a) == content(b));
                assert_eq!(index.find(b, false).is_some(), shared, "{a} vs {b}");
            }
        }
    }

    /// Review L1 + L2: a card deleted for good can't be binned again by a stale tab, and a new card
    /// carrying an old number gets a new one; last_number never goes down.
    #[test]
    fn a_stale_tab_cannot_rebin_a_forgotten_card_or_reuse_its_number() {
        // Written out as stored after card 2 was binned and then deleted forever by its owner.
        let stored = json!({"columns": [{"name": "A", "limit": null, "cards": [with(c(1, "a"), json!({"number": 1}))]}], "numbering": true, "last_number": 2, "gone": ["u2"]});
        let stale = json!({"columns": [{"name": "A", "limit": null, "cards": [with(c(1, "a"), json!({"number": 1})), with(c(3, "new"), json!({"number": 2}))]}], "numbering": true, "last_number": 1, "bin": [with(c(2, "b"), json!({"number": 2}))]});
        let got = keep(stored, stale);
        assert!(got.get("bin").is_none_or(|b| b == &json!([])), "a forgotten card stays gone: {got}");
        assert_eq!(got["columns"][0]["cards"][1]["number"], 3, "number 2 is never given again");
        assert_eq!(got["last_number"], 3);
        assert_eq!(got["gone"], json!(["u2"]));
    }

    /// 30 days: 31 days old goes (recorded in gone, number still counted), 29 days stays, a stamp in
    /// the future or missing gets a full 30 days from now.
    #[test]
    fn a_card_binned_31_days_ago_goes_and_29_days_stays() {
        let now = 2_000_000_000i64;
        let at = |days: i64| json!(format!("{}Z", crate::clock::iso(now - days * 86400)));
        let board = json!({"columns": [], "last_number": 1, "bin": [
            with(c(1, "old"), json!({"number": 9, "binned": at(31)})), with(c(2, "young"), json!({"binned": at(29)})),
            with(c(3, "future"), json!({"binned": at(-5)})), with(c(4, "none"), json!({}))]});
        let (out, n) = purge_board(&serde_json::to_vec(&board).unwrap(), now).unwrap();
        let got: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(n, 1);
        let titles: Vec<&str> = got["bin"].as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap()).collect();
        assert_eq!(titles, ["young", "future", "none"]);
        assert_eq!((got["gone"].clone(), got["last_number"].clone()), (json!(["u1"]), json!(9)));
        assert_eq!(got["bin"][1]["binned"], at(0));
        assert_eq!(got["bin"][2]["binned"], at(0));
        assert!(purge_board(&out, now).is_none(), "a second pass changes nothing");
    }

    /// Review L3 + N1: a restored card whose column is gone goes to the first column; a restore
    /// when the board already has an edited live copy keeps both, with two different ids.
    #[test]
    fn restore_puts_it_first_when_its_column_is_gone_and_never_makes_two_cards_with_one_id() {
        let binned = with(c(2, "b"), json!({"number": 2, "binned": NOW, "deleted_by": "ann", "from": "Gone"}));
        let board = json!({"columns": [{"name": "First", "limit": null, "cards": []}], "last_number": 2, "bin": [binned.clone()]});
        let (out, card) = item_op(&serde_json::to_vec(&board).unwrap(), "restore", 2, Some(NOW), &ANN).unwrap();
        let got: Value = serde_json::from_slice(&out.unwrap()).unwrap();
        assert_eq!(got["columns"][0]["cards"], json!([card]));
        assert_eq!(card["title"], "b");
        assert!(card.get("binned").is_none() && got.get("bin").is_none());
        let twin = json!({"columns": [{"name": "First", "limit": null, "cards": [with(c(2, "b edited"), json!({"number": 2}))]}], "last_number": 2, "bin": [binned]});
        let (out, card) = item_op(&serde_json::to_vec(&twin).unwrap(), "restore", 2, Some(NOW), &ANN).unwrap();
        let got: Value = serde_json::from_slice(&out.unwrap()).unwrap();
        let live = got["columns"][0]["cards"].as_array().unwrap();
        assert_eq!(live.len(), 2);
        assert_ne!(live[0]["uid"], live[1]["uid"]);
        assert_eq!((card["title"].as_str(), card["number"].as_u64(), got["last_number"].as_u64()), (Some("b"), Some(3), Some(3)));
    }

    /// Review M1 (2f): in the N1 state (an edited live card 5 plus an old Bin copy of 5), deleting
    /// the Bin copy forever must not stop the live card going to the Bin when it is deleted later.
    #[test]
    fn forgetting_an_old_bin_copy_never_loses_the_live_card_with_its_id() {
        let old_copy = with(c(5, "e"), json!({"number": 5, "binned": NOW, "deleted_by": "ann", "deleted_by_id": "u1", "from": "A"}));
        let live = with(c(5, "e edited"), json!({"number": 5}));
        let board = json!({"columns": [{"name": "A", "limit": null, "cards": [live.clone()]}], "last_number": 5, "bin": [old_copy]});
        let (out, _) = item_op(&serde_json::to_vec(&board).unwrap(), "forget", 5, Some(NOW), &ANN).unwrap();
        let stored: Value = serde_json::from_slice(&out.unwrap()).unwrap();
        let save = json!({"columns": [{"name": "A", "limit": null, "cards": []}], "last_number": 5, "bin": [live]});
        let got = keep(stored, save);
        let titles: Vec<&str> = got["bin"].as_array().into_iter().flatten().filter_map(|c| c["title"].as_str()).collect();
        assert_eq!(titles, ["e edited"], "the live card deleted after the forget is in the Bin: {got}");
    }

    /// Review M6 (2g): a save that leaves a card out (not on the board, not in the sent Bin) puts it
    /// in the Bin with the server's time, the caller and its column; never deletes it for good.
    #[test]
    fn a_save_that_leaves_a_card_out_puts_it_in_the_bin() {
        let old = json!({"columns": [{"name": "A", "limit": null, "cards": [c(1, "keep"), c(2, "left out")]}], "archive": [c(3, "old")]});
        let save = json!({"columns": [{"name": "A", "limit": null, "cards": [c(1, "keep")]}]});
        let got = keep(old, save);
        let bin: Vec<(&str, &str, &str, &str)> = got["bin"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| {
                (
                    c["title"].as_str().unwrap_or(""),
                    c["from"].as_str().unwrap_or(""),
                    c["binned"].as_str().unwrap_or(""),
                    c["deleted_by"].as_str().unwrap_or(""),
                )
            })
            .collect();
        assert_eq!(bin, [("left out", "A", NOW, "ben"), ("old", "archive", NOW, "ben")], "left out = in the Bin, never gone: {got}");
    }

    /// Review M6 (2g): a card from before ids edited in place (same number, new text) is not binned.
    #[test]
    fn an_edited_card_from_before_ids_is_not_binned() {
        let card = |t: &str| json!({"title": t, "description": "", "label": "", "due": "", "checklist": [], "number": 4});
        let got = keep(
            json!({"columns": [{"name": "A", "limit": null, "cards": [card("a")]}]}),
            json!({"columns": [{"name": "A", "limit": null, "cards": [card("a edited")]}]}),
        );
        assert!(got.get("bin").is_none_or(|b| b.as_array().is_some_and(Vec::is_empty)), "{got}");
    }

    /// Review Medium (2f re-review): in the N1 state (live card 5 plus an old Bin copy of 5), a tab
    /// that edits card 5 and deletes it sends its newest text in the Bin: that edit is kept.
    #[test]
    fn binning_the_edited_live_card_in_the_n1_state_keeps_the_edit() {
        let old_copy = with(c(5, "e"), json!({"number": 5, "binned": NOW, "deleted_by": "ann", "deleted_by_id": "u1", "from": "A"}));
        let stored = json!({"columns": [{"name": "A", "limit": null, "cards": [with(c(5, "e v2"), json!({"number": 5}))]}], "last_number": 5, "bin": [old_copy.clone()]});
        let save = json!({"columns": [{"name": "A", "limit": null, "cards": []}], "last_number": 5, "bin": [old_copy, with(c(5, "e v3"), json!({"number": 5}))]});
        let got = keep(stored, save);
        let titles: Vec<&str> = got["bin"].as_array().into_iter().flatten().filter_map(|c| c["title"].as_str()).collect();
        assert_eq!(titles, ["e", "e v3"], "the edit is kept, once: {got}");
    }

    /// Review Medium: with two Bin copies of card 5, the `binned` time the client names picks one.
    #[test]
    fn a_restore_picks_the_bin_copy_by_its_binned_time() {
        let a = with(c(5, "e"), json!({"binned": "2026-01-01T00:00:00Z", "deleted_by": "ann", "deleted_by_id": "u1", "from": "A"}));
        let b = with(c(5, "e v3"), json!({"binned": NOW, "deleted_by": "ann", "deleted_by_id": "u1", "from": "A"}));
        let board = json!({"columns": [{"name": "A", "limit": null, "cards": []}], "bin": [a, b]});
        let (_, card) = item_op(&serde_json::to_vec(&board).unwrap(), "restore", 5, Some(NOW), &ANN).unwrap();
        assert_eq!(card["title"], "e v3");
    }

    /// Review L1 (2f): a `gone` list sent by a tab is ignored; with none stored the field goes, and
    /// the card it named still goes to the Bin when deleted.
    #[test]
    fn a_tab_cannot_plant_a_gone_list() {
        let old = json!({"columns": [{"name": "A", "limit": null, "cards": [c(5, "e")]}]});
        let new = json!({"columns": [{"name": "A", "limit": null, "cards": []}], "gone": ["u5"], "bin": [c(5, "e")]});
        let got = keep(old, new);
        assert!(got.get("gone").is_none(), "a sent gone list is not stored: {got}");
        assert_eq!(got["bin"][0]["title"], "e");
    }

    /// Review L2 (2f): a huge sent last_number is capped and numbers never overflow.
    #[test]
    fn a_huge_last_number_is_capped_and_never_overflows() {
        let old =
            json!({"columns": [{"name": "A", "limit": null, "cards": [with(c(1, "a"), json!({"number": 1}))]}], "numbering": true, "last_number": 1});
        let new = json!({"columns": [{"name": "A", "limit": null, "cards": [with(c(1, "a"), json!({"number": 1})), with(c(2, "b"), json!({"number": 2}))]}], "numbering": true, "last_number": u64::MAX});
        let got = keep(old, new);
        assert_eq!(got["last_number"], 3, "capped at the stored top plus the cards held");
        let max = json!({"columns": [{"name": "A", "limit": null, "cards": [with(c(1, "a"), json!({"number": u64::MAX}))]}], "numbering": true, "last_number": u64::MAX});
        let new = json!({"columns": [{"name": "A", "limit": null, "cards": [with(c(1, "a"), json!({"number": u64::MAX})), with(c(2, "b"), json!({"number": 1}))]}], "numbering": true, "last_number": u64::MAX});
        let got = keep(max, new);
        assert_eq!(got["columns"][0]["cards"][1]["number"].as_u64(), Some(u64::MAX));
    }

    /// Review M1 (2g): a save that holds two live cards with one id is refused with a 409 (the tab
    /// merges and retries); a board already stored that way can still be saved.
    #[test]
    fn a_save_with_two_live_cards_sharing_an_id_is_refused() {
        let stored = json!({"columns": [{"name": "A", "limit": null, "cards": [c(5, "e v2")]}]});
        let save = json!({"columns": [{"name": "A", "limit": null, "cards": [c(5, "e v2"), c(5, "e")]}]});
        assert_eq!(
            run(&stored, &save).map(|_| ()),
            Err((409, "That board changed since. Reload the board and try again.")),
            "two live cards with id 5"
        );
        let twice = json!({"columns": [{"name": "A", "limit": null, "cards": [c(5, "a"), c(5, "b")]}]});
        assert!(run(&twice, &twice).is_ok(), "a board stored with the twins is not made worse");
    }

    /// Review M2 (2g): Delete forever with a binned time that matches no Bin copy answers 409 and
    /// deletes nothing (never the first copy instead).
    #[test]
    fn forget_with_a_stale_binned_time_deletes_nothing() {
        let t2 = with(c(5, "e v3"), json!({"binned": NOW, "deleted_by": "ben", "deleted_by_id": "u2", "from": "A"}));
        let board = json!({"columns": [{"name": "A", "limit": null, "cards": []}], "bin": [t2]});
        let got = item_op(&serde_json::to_vec(&board).unwrap(), "forget", 5, Some("2026-01-01T00:00:00Z"), &ANN);
        assert_eq!(got.map(|_| ()), Err((409, "That card was deleted again since. Nothing has been changed.")), "stale forget must delete nothing");
    }
}
