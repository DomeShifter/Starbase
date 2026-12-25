//! Card 595, part 1A: a Kanban board's own fields and the dates of its cards, on every save.
//!
//! - A save without the header [`HEADER`] comes from a tab (or tool) from before fields: it can't
//!   know what it leaves out, so the stored `fields` and every card's `values` stay.
//! - `made` and `changed` on a card are the server's: its clock, the signed-in person. What a save
//!   says about them is never read. A card from before them has no `made`, and never gets one.
//! - What a public link gives away has neither ([`for_public`]): they name people.
use std::collections::HashMap;

use serde_json::{Map, Value, json};
use starsheets_sync::boardfields::{FIELDS, STAMPS, VALUES, is_empty, same_values};
use starsheets_sync::clash::{KANBAN_CARD_CHECKLIST, KANBAN_CARD_TEXT};

use crate::kanbanbin::{BIN_FIELDS, cards_mut, number, uid};

/// Who saves, when, and whether they know fields.
pub struct Saver<'a> {
    pub now: &'a str,
    pub who: &'a str,
    pub who_id: &'a str,
    pub knows_fields: bool,
}

impl Saver<'_> {
    pub fn stamp(&self) -> Value {
        json!({"at": self.now, "by": self.who, "by_id": self.who_id})
    }
}

/// Where a card is.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place<'a> {
    Column(&'a str),
    Archive,
    Bin,
}

fn text(card: &Value) -> [&Value; 5] {
    let [title, description, label, due] = KANBAN_CARD_TEXT;
    [title, description, label, due, KANBAN_CARD_CHECKLIST].map(|k| card.get(k).unwrap_or(&Value::Null))
}

/// All a person or a newer version put on a card, for "is this really the same?": without its id,
/// its number and what the server writes itself; an empty value is no value.
pub fn whole(card: &Value) -> Value {
    let Some(card) = card.as_object() else { return card.clone() };
    let mut out = card.clone();
    out.retain(|k, _| k != "uid" && k != "number" && !STAMPS.contains(&k.as_str()) && !BIN_FIELDS.contains(&k.as_str()));
    if let Some(values) = out.get_mut(VALUES).and_then(Value::as_object_mut) {
        values.retain(|_, v| !is_empty(v));
    }
    if out.get(VALUES).is_some_and(is_empty) {
        out.remove(VALUES);
    }
    Value::Object(out)
}

fn list<'a>(board: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    board.get(key).and_then(Value::as_array).into_iter().flatten()
}

fn column_name(column: &Value) -> &str {
    column.get("name").and_then(Value::as_str).unwrap_or("")
}

/// Every card in the columns and the archive, in the order of [`cards_mut`].
fn live(board: &Value) -> Vec<(&Value, Place<'_>)> {
    let columns = list(board, "columns").flat_map(|c| list(c, "cards").map(move |card| (card, Place::Column(column_name(c)))));
    columns.chain(list(board, "archive").map(|card| (card, Place::Archive))).collect()
}

fn text_key(card: &Value) -> (Option<u64>, String) {
    (number(card), json!(text(card)).to_string())
}

/// For each card sent, the stored card it is: by its id; without one on either side by number and
/// text (the shared same-card rule); a card from before ids whose text was edited in the save that
/// gives it an id by its number, when only one card on each side can be meant. Each stored card once.
fn matches(stored: &[(&Value, Place)], sent: &[(&Value, Place)]) -> Vec<Option<usize>> {
    let (mut by_uid, mut by_text) = (HashMap::<u64, Vec<usize>>::new(), HashMap::<_, Vec<usize>>::new());
    for (i, (card, _)) in stored.iter().enumerate() {
        if uid(card) != 0 {
            by_uid.entry(uid(card)).or_default().push(i);
        }
        by_text.entry(text_key(card)).or_default().push(i);
    }
    let mut used = vec![false; stored.len()];
    let mut out: Vec<Option<usize>> = Vec::with_capacity(sent.len());
    for (card, place) in sent {
        let id = uid(card);
        let none = Vec::new();
        let same_id = by_uid.get(&id).filter(|_| id != 0);
        let could_be = same_id.or_else(|| by_text.get(&text_key(card))).unwrap_or(&none);
        let allowed = |i: &&usize| !used[**i] && (same_id.is_some() || id == 0 || uid(stored[**i].0) == 0);
        // Two copies of one card: a Bin row that was already there is itself; anything else, also a
        // card on its way to the Bin, is the live one before an old copy in the Bin.
        let likeness = |i: &&usize| {
            let (other, there) = stored[**i];
            let same_delete = *place == Place::Bin && there == Place::Bin && card.get("binned") == other.get("binned");
            (same_delete, there != Place::Bin, same_values(card.get(VALUES), other.get(VALUES)) && text(card) == text(other))
        };
        // The first of equals: `max_by_key` alone takes the last.
        let hit = could_be.iter().filter(allowed).rev().max_by_key(likeness).copied();
        if let Some(i) = hit {
            used[i] = true;
        }
        out.push(hit);
    }
    let mut old: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, (card, _)) in stored.iter().enumerate() {
        if let Some(n) = number(card).filter(|_| !used[i] && uid(card) == 0) {
            old.entry(n).or_default().push(i);
        }
    }
    let mut new: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, (card, _)) in sent.iter().enumerate() {
        if let Some(n) = number(card).filter(|_| out[i].is_none()) {
            new.entry(n).or_default().push(i);
        }
    }
    for (n, sent_at) in new {
        if let ([i], Some([was])) = (sent_at.as_slice(), old.get(&n).map(Vec::as_slice)) {
            out[*i] = Some(*was);
        }
    }
    out
}

/// Whether a card went somewhere else. A column whose name is gone and one whose name is new are the
/// same column, renamed: its cards stayed.
fn moved(from: Place, to: Place, old_names: &[&str], new_names: &[&str]) -> bool {
    match (from, to) {
        (Place::Column(a), Place::Column(b)) => a != b && (new_names.contains(&a) || old_names.contains(&b)),
        _ => from != to,
    }
}

/// What the save has to be changed to for one card.
struct Patch {
    values: Option<Value>,
    made: Option<Value>,
    changed: Option<Value>,
}

fn put(card: &mut Map<String, Value>, key: &str, value: Option<Value>) -> bool {
    if card.get(key) == value.as_ref() {
        return false;
    }
    match value {
        Some(v) => card.insert(key.into(), v),
        None => card.remove(key),
    };
    true
}

/// Goes over a save before the Bin's rules do: `old` is the stored board, `sent` the one sent,
/// `sent_bin` its Bin (taken out of it). True if anything in them was changed. Without a stored board
/// (a file just made, uploaded or copied) the dates that came with it stand, as its texts do.
pub fn settle(old: &Value, sent: &mut Value, sent_bin: &mut [Value], by: &Saver) -> bool {
    if !old.is_object() {
        return false;
    }
    let mut touched = false;
    if !by.knows_fields
        && let Some(board) = sent.as_object_mut()
    {
        touched |= put(board, FIELDS, old.get(FIELDS).cloned());
    }
    let patches: Vec<Patch> = {
        let mut stored = live(old);
        stored.extend(list(old, "bin").map(|c| (c, Place::Bin)));
        let mut cards = live(sent);
        cards.extend(sent_bin.iter().map(|c| (c, Place::Bin)));
        let found = matches(&stored, &cards);
        let names = |board| list(board, "columns").map(column_name).collect::<Vec<_>>();
        let (old_names, new_names) = (names(old), names(sent));
        // A card without an id on the stored board that nothing sent can be matched to: one of the "new" cards may
        // be it. Then none of them gets a date that could be wrong.
        let unsure = stored.iter().enumerate().any(|(i, (c, there))| uid(c) == 0 && *there != Place::Bin && !found.contains(&Some(i)));
        cards
            .iter()
            .zip(&found)
            .map(|((card, place), found)| {
                let sent_values = card.get(VALUES).cloned();
                let Some((was, there)) = found.map(|i| stored[i]) else {
                    return Patch { values: sent_values, made: (!unsure).then(|| by.stamp()), changed: Some(by.stamp()) };
                };
                let values = if by.knows_fields { sent_values } else { was.get(VALUES).cloned() };
                let same = text(card) == text(was) && same_values(values.as_ref(), was.get(VALUES)) && !moved(there, *place, &old_names, &new_names);
                let changed = if same { was.get("changed").cloned() } else { Some(by.stamp()) };
                Patch { values, made: was.get("made").cloned(), changed }
            })
            .collect()
    };
    for (card, patch) in cards_mut(sent).into_iter().chain(sent_bin.iter_mut()).zip(patches) {
        let Some(card) = card.as_object_mut() else { continue };
        touched |= put(card, VALUES, patch.values);
        touched |= put(card, "made", patch.made);
        touched |= put(card, "changed", patch.changed);
    }
    touched
}

/// The kinds of fields whose values name nobody. Any other kind (a person, or one from a newer
/// version) stays out of what a public link gives away.
const NAMES_NOBODY: [&str; 7] = ["select", "multi", "text", "number", "date", "link", "tick"];

/// A board as a public link gives it away: without the stamps on its cards and the values of person
/// fields, which name people.
/// Bytes that aren't a board stay as they are.
pub fn for_public(bytes: Vec<u8>) -> Vec<u8> {
    let Ok(mut board) = serde_json::from_slice::<Value>(&bytes) else { return bytes };
    let mut touched = false;
    let nameless = |f: &&Value| f.get("kind").and_then(Value::as_str).is_some_and(|k| NAMES_NOBODY.contains(&k));
    let open: Vec<String> = list(&board, FIELDS).filter(nameless).filter_map(|f| f.get("id")?.as_str().map(str::to_string)).collect();
    let mut clean = |card: &mut Value| {
        if let Some(card) = card.as_object_mut() {
            for key in STAMPS {
                touched |= card.remove(key).is_some();
            }
            if let Some(values) = card.get_mut(VALUES).and_then(Value::as_object_mut) {
                let before = values.len();
                values.retain(|id, _| open.contains(id));
                touched |= values.len() != before;
            }
        }
    };
    cards_mut(&mut board).into_iter().for_each(&mut clean);
    board.get_mut("bin").and_then(Value::as_array_mut).into_iter().flatten().for_each(&mut clean);
    if touched { serde_json::to_vec(&board).unwrap_or(bytes) } else { bytes }
}
