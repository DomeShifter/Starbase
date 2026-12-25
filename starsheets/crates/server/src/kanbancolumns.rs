//! Card 536: a Kanban board's columns keep their ids (`boardcolumns`), whoever saves. A tab or tool
//! from before them sends columns without; its save is one person's change to exactly the stored board,
//! so which column is which can be told, and the stored ids are put back.
use std::collections::HashSet;

use serde_json::{Value, json};
use starsheets_sync::boardcolumns::{self, ID};

use crate::kanbanbin::{number, uid};

fn columns(board: &Value) -> &[Value] {
    board.get("columns").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn names(columns: &[Value]) -> Vec<(u64, &str)> {
    columns.iter().map(|c| (uid(c), c.get("name").and_then(Value::as_str).unwrap_or(""))).collect()
}

/// The id of every column, as every page reads them.
pub fn ids(board: &Value) -> Vec<u64> {
    boardcolumns::ids(&names(columns(board)), &[])
}

/// What tells that a column holds the same cards: a card may just have been given its id or a title.
fn cards(column: &Value) -> HashSet<String> {
    let cards = column.get("cards").and_then(Value::as_array).into_iter().flatten();
    cards.flat_map(|c| [json!(["id", uid(c)]), json!(["number", number(c)]), json!(["title", c.get("title")])].map(|k| k.to_string())).collect()
}

/// Gives the columns of a save that have no id (or one that can't be right) the id of the stored column
/// they are: the one of that name, else one whose cards it has, else the one in that place. Any other
/// is new. True if something was written; not when every page works out the same from the names.
pub fn keep_ids(old: &Value, sent: &mut Value) -> bool {
    let (was, now) = (columns(old), columns(sent));
    let (stored, sent_names, stored_names) = (ids(old), names(now), names(was));
    let mut out = boardcolumns::own_ids(&sent_names);
    let (was_cards, now_cards): (Vec<_>, Vec<_>) = (was.iter().map(cards).collect(), now.iter().map(cards).collect());
    for rule in ["name", "cards", "place"] {
        for i in 0..now.len() {
            if out[i] != 0 {
                continue;
            }
            let shared = |j: &usize| now_cards[i].intersection(&was_cards[*j]).count();
            let can_be = |j: &usize| {
                !out.contains(&stored[*j])
                    && match rule {
                        "name" => sent_names[i].1 == stored_names[*j].1,
                        "cards" => shared(j) > 0,
                        _ => *j == i,
                    }
            };
            // The first of equals: `max_by_key` alone takes the last.
            if let Some(j) = (0..was.len()).rev().filter(can_be).max_by_key(shared) {
                out[i] = stored[j];
            }
        }
    }
    let known: Vec<(u64, &str)> = out.iter().zip(&sent_names).map(|(id, (_, name))| (*id, *name)).collect();
    let out = boardcolumns::ids(&known, &stored);
    let no_ids = was.iter().chain(now).all(|c| c.get(ID).is_none());
    if now.iter().zip(&out).all(|(c, id)| c.get(ID) == Some(&json!(id))) || (no_ids && out == ids(sent)) {
        return false;
    }
    for (column, id) in sent.get_mut("columns").and_then(Value::as_array_mut).into_iter().flatten().zip(out) {
        if let Some(column) = column.as_object_mut() {
            column.insert(ID.into(), json!(id));
        }
    }
    true
}

/// The id of the column a card (known by its own id) is in, if the file has it.
pub fn of_card(board: &Value, card: u64) -> Option<u64> {
    let holds = |c: &&Value| c.get("cards").and_then(Value::as_array).is_some_and(|cards| cards.iter().any(|k| uid(k) == card));
    columns(board).iter().find(holds).map(uid).filter(|id| card != 0 && *id != 0)
}
