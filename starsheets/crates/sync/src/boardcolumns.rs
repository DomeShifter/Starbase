//! Card 536: how a Kanban board's column is known, by the web app and the server alike: by `uid`, a
//! number like a card's, whatever its name and place. A new column gets a random one. A column from
//! before ids has the one worked out from its name here: every page and the server come to the same
//! number, so two of them giving it at once is no matter. The way it is worked out may never change.

use std::{cmp::Reverse, collections::HashSet};

use serde_json::{Value, json};

/// The column's id in the file.
pub const ID: &str = "uid";

/// The id each column has itself; 0 = none, also for the second of two with one id.
pub fn own_ids(columns: &[(u64, &str)]) -> Vec<u64> {
    let first = |i: usize| !columns[..i].iter().any(|c| c.0 == columns[i].0);
    columns.iter().enumerate().map(|(i, c)| if first(i) { c.0 } else { 0 }).collect()
}

/// An id for every column, given as (id or 0, name). None of `taken` is handed out.
pub fn ids(columns: &[(u64, &str)], taken: &[u64]) -> Vec<u64> {
    let mut out = own_ids(columns);
    for (i, (_, name)) in columns.iter().enumerate() {
        if out[i] == 0 {
            let free = (0..).map(|n| from_name(name, n)).find(|id| !out.contains(id) && !taken.contains(id));
            out[i] = free.unwrap_or_default();
        }
    }
    out
}

/// 52 bits, as a card's id; `n` tells columns of one name apart.
fn from_name(name: &str, n: u64) -> u64 {
    let bytes = name.bytes().chain([0xff]).chain(n.to_le_bytes());
    let hash = bytes.fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    (hash >> 12).max(1)
}

/// The id of every column of a board as the file has it.
pub fn of_board(board: &Value) -> Vec<u64> {
    board.get("columns").map(of_columns).unwrap_or_default()
}

/// The same, of the list of columns.
pub fn of_columns(columns: &Value) -> Vec<u64> {
    ids(&names(columns.as_array().map_or(&[], Vec::as_slice)), &[])
}

/// The id of the column a card (known by its own id) is in.
pub fn of_card(board: &Value, card: u64) -> Option<u64> {
    let holds = |c: &Value| c.get("cards").and_then(Value::as_array).is_some_and(|cards| cards.iter().any(|k| uid(k) == card));
    let at = columns(board).iter().position(holds).filter(|_| card != 0)?;
    of_board(board).get(at).copied()
}

fn uid(of: &Value) -> u64 {
    of.get(ID).and_then(Value::as_u64).unwrap_or(0)
}

fn columns(board: &Value) -> &[Value] {
    board.get("columns").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn names(columns: &[Value]) -> Vec<(u64, &str)> {
    columns.iter().map(|c| (uid(c), c.get("name").and_then(Value::as_str).unwrap_or(""))).collect()
}

/// What tells that a column holds the same cards: a card may just have been given its id or a title.
fn cards(column: &Value) -> HashSet<String> {
    let cards = column.get("cards").and_then(Value::as_array).into_iter().flatten();
    let marks = cards.flat_map(|c| ["uid", "number", "title"].map(|key| (key, c.get(key).unwrap_or(&Value::Null))));
    marks.filter(|(_, v)| !(v.is_null() || **v == json!(0) || **v == json!(""))).map(|(key, v)| format!("{key} {v}")).collect()
}

/// Gives the columns of a save that have no id (or one that can't be right) the id of the stored column
/// they are. A tab or tool from before ids sends them so; its save is one person's change to exactly the
/// stored board. It is the one of that name, else one whose cards it has, else the one in that place. Any
/// other is new. True if something was written; not when every page works out the same from the names.
pub fn keep_ids(old: &Value, sent: &mut Value) -> bool {
    let (was, now) = (columns(old), columns(sent));
    let (stored, sent_names, stored_names) = (of_board(old), names(now), names(was));
    let mut out = own_ids(&sent_names);
    let was_cards: Vec<_> = was.iter().map(cards).collect();
    let shared: Vec<Vec<usize>> = now.iter().map(cards).map(|c| was_cards.iter().map(|w| c.intersection(w).count()).collect()).collect();
    // A column got the name another one had: its cards were in one whose name is gone, and the other's
    // cards are in one with a new name.
    let gone = |j: usize| !sent_names.iter().any(|c| c.1 == stored_names[j].1);
    let new = |i: usize| !stored_names.iter().any(|c| c.1 == sent_names[i].1);
    let passed_on = |i: usize, j: usize| {
        shared[i][j] == 0 && (0..was.len()).any(|k| gone(k) && shared[i][k] > 0) && (0..now.len()).any(|k| new(k) && shared[k][j] > 0)
    };
    for rule in ["name", "cards", "place"] {
        let can_be = |&(i, j): &(usize, usize)| match rule {
            "name" => sent_names[i].1 == stored_names[j].1 && !passed_on(i, j),
            "cards" => shared[i][j] > 0,
            _ => i == j,
        };
        let mut pairs: Vec<_> = (0..now.len()).flat_map(|i| (0..was.len()).map(move |j| (i, j))).filter(can_be).collect();
        // The most cards in common first, else in their order.
        pairs.sort_by_key(|&(i, j)| Reverse(shared[i][j]));
        for (i, j) in pairs {
            if out[i] == 0 && !out.contains(&stored[j]) {
                out[i] = stored[j];
            }
        }
    }
    let known: Vec<(u64, &str)> = out.iter().zip(&sent_names).map(|(id, (_, name))| (*id, *name)).collect();
    let out = ids(&known, &stored);
    let no_ids = was.iter().chain(now).all(|c| c.get(ID).is_none());
    if now.iter().zip(&out).all(|(c, id)| c.get(ID) == Some(&json!(id))) || (no_ids && out == of_board(sent)) {
        return false;
    }
    for (column, id) in sent.get_mut("columns").and_then(Value::as_array_mut).into_iter().flatten().zip(out) {
        if let Some(column) = column.as_object_mut() {
            column.insert(ID.into(), json!(id));
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// These numbers stand in people's boards: another one would make another column of it.
    #[test]
    fn an_old_column_always_gets_the_same_id() {
        assert_eq!(ids(&[(0, "A"), (0, "To do"), (0, "A")], &[]), [2345519043552588, 2295039806177586, 1800520164898391]);
    }

    #[test]
    fn no_two_columns_get_one_id() {
        let a = ids(&[(0, "A")], &[])[0];
        assert_eq!(own_ids(&[(7, "A"), (0, "B"), (7, "C"), (0, "D")]), [7, 0, 0, 0]);
        // Renamed since, and now there is another "A"; or that id is known to be somebody else's.
        for (columns, taken) in [(vec![(0, "A"), (a, "Renamed")], vec![]), (vec![(0, "A"), (7, "B")], vec![a])] {
            let got = ids(&columns, &taken);
            assert!(got[0] != 0 && got[0] != a && got[1] == columns[1].0, "{got:?}");
        }
    }
}
