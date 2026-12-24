//! Three-way merge of two people's saves to the same board (card #112).
//!
//! `base` is the board this tab last read or saved, `mine` is what this tab has now and `theirs`
//! is the newer board someone else saved. Edits that don't touch the same card are combined; when
//! both people changed the same card, it is merged field by field (card 172): title, label and due
//! date, checklist items, and the description line by line. Only a real clash (both changed the
//! same line or field differently) keeps both, as a note inside the description: no twin cards.

use super::{Board, Card, Column, same_card};
use starsheets_sync::textmerge::{merge_lines, merge_seq};

/// Where a card sits: `Some(column)` or `None` for the archive, then its index.
type Place = (Option<usize>, usize);

pub(in crate::home) struct Merged {
    pub(in crate::home) board: Board,
    /// Titles of cards where both people changed the same line or field: each holds a clash note.
    pub(in crate::home) conflicts: Vec<String>,
}

/// The same card in two boards: by its id when both have one, else (older boards) by content.
fn same_id(a: &Card, b: &Card) -> bool {
    starsheets_sync::clash::same_card(a.uid, b.uid, a.number, b.number, || same_card(a, b))
}

fn cards(board: &Board) -> impl Iterator<Item = (Place, &Card)> {
    let columns = board.columns.iter().enumerate().flat_map(|(c, column)| column.cards.iter().enumerate().map(move |(i, card)| ((Some(c), i), card)));
    columns.chain(board.archive.iter().enumerate().map(|(i, card)| ((None, i), card)))
}

fn find(board: &Board, card: &Card) -> Option<Place> {
    cards(board).find(|(_, other)| same_id(other, card)).map(|(place, _)| place)
}

fn list(board: &mut Board, column: Option<usize>) -> &mut Vec<Card> {
    match column {
        Some(c) => &mut board.columns[c].cards,
        None => &mut board.archive,
    }
}

fn get(board: &mut Board, (column, i): Place) -> &mut Card {
    &mut list(board, column)[i]
}

fn remove(board: &mut Board, (column, i): Place) -> Card {
    list(board, column).remove(i)
}

fn insert(board: &mut Board, (column, i): Place, card: Card) {
    let list = list(board, column);
    let i = i.min(list.len());
    list.insert(i, card);
}

fn column_props_equal(a: &Column, b: &Column) -> bool {
    a.name == b.name && a.limit == b.limit && a.colour == b.colour
}

pub(in crate::home) fn merge(base: &Board, mine: &Board, theirs: &Board) -> Merged {
    let mut out = theirs.clone();
    let mut conflicts = Vec::new();

    // Columns: my renames/limits/colours win where they left the column alone; my new columns are added.
    let mut column_map = Vec::with_capacity(mine.columns.len());
    for (i, column) in mine.columns.iter().enumerate() {
        match base.columns.get(i) {
            Some(old) => {
                if !column_props_equal(column, old)
                    && let Some(target) = out.columns.get_mut(i)
                    && column_props_equal(target, old)
                {
                    target.name.clone_from(&column.name);
                    target.limit = column.limit;
                    target.colour = column.colour;
                }
                column_map.push(i.min(out.columns.len().saturating_sub(1)));
            }
            None => {
                out.columns.push(Column { name: column.name.clone(), limit: column.limit, colour: column.colour, cards: Vec::new() });
                column_map.push(out.columns.len() - 1);
            }
        }
    }
    let map = |(column, i): Place| (column.and_then(|c| column_map.get(c).copied()), i);

    // Cards I deleted: gone, unless they changed that card meanwhile.
    for (_, old) in cards(base) {
        if find(mine, old).is_none()
            && let Some(place) = find(&out, old)
            && same_card(get(&mut out, place), old)
        {
            remove(&mut out, place);
        }
    }

    // Cards I added, changed or moved.
    let mine_cards: Vec<(Place, Card)> = cards(mine).map(|(place, card)| (place, card.clone())).collect();
    for (my_place, card) in mine_cards {
        if out.columns.is_empty() && my_place.0.is_some() {
            out.columns.push(Column { name: "To do".into(), limit: None, colour: None, cards: Vec::new() });
        }
        let base_place = find(base, &card);
        let Some(base_place) = base_place else {
            if find(&out, &card).is_none() {
                insert(&mut out, map(my_place), card);
            }
            continue;
        };
        let old = cards(base).find(|(p, _)| *p == base_place).map(|(_, c)| c.clone()).unwrap_or_default();
        let Some(mut place) = find(&out, &card) else {
            if !same_card(&card, &old) {
                // They deleted it, I changed it: keep my version.
                insert(&mut out, map(my_place), card);
            }
            continue;
        };
        if !same_card(&card, &old) {
            let current = get(&mut out, place);
            if same_card(current, &old) {
                let number = current.number;
                *current = card.clone();
                current.number = current.number.or(number);
            } else if !same_card(current, &card) {
                let (merged, clash) = merge_card(&old, &card, current);
                if clash {
                    conflicts.push(merged.title.clone());
                }
                let number = current.number;
                *current = merged;
                current.number = number.or(current.number);
            }
        }
        // My move wins when they left the card where it was.
        if my_place != base_place && place.0 == base_place.0 {
            let moved = remove(&mut out, place);
            place = map(my_place);
            insert(&mut out, place, moved);
        }
    }

    // Card 148 step 2e: merge keeps binned cards. Theirs are already in `out`; mine that they
    // haven't got are added, unless they changed that card meanwhile (it is still on the board,
    // as with a delete). A card back on the board (someone edited it after it was binned) leaves the Bin.
    // Review round 3 (2g): a Bin row the server deleted for good (its `gone` list), or one base
    // had and theirs dropped (deleted forever or purged), is never put back.
    let gone: Vec<u64> = theirs.extra.get("gone").map(crate::home::kanban_bin::gone_ids).unwrap_or_default();
    for card in &mine.bin {
        let forgotten = card.uid != 0 && gone.contains(&card.uid);
        let dropped = base.bin.iter().any(|b| same_id(b, card) && b.binned == card.binned) && !theirs.bin.iter().any(|b| same_id(b, card));
        if !forgotten && !dropped && find(&out, card).is_none() && !out.bin.iter().any(|b| same_id(b, card)) {
            out.bin.push(card.clone());
        }
    }
    let live: Vec<Card> = cards(&out).map(|(_, c)| c.clone()).collect();
    out.bin.retain(|b| !live.iter().any(|c| same_id(c, b)));
    if mine.numbering != base.numbering {
        out.numbering = mine.numbering;
    }
    out.last_number = out.last_number.max(mine.last_number).max(base.last_number);
    // Both people numbered a new card with the same number: the later one gets a fresh number.
    let mut seen = std::collections::HashSet::new();
    for card in out.columns.iter_mut().flat_map(|c| &mut c.cards).chain(&mut out.archive) {
        if let Some(n) = card.number
            && !seen.insert(n)
        {
            card.number = None;
        }
    }
    out.normalize_numbering();
    Merged { board: out, conflicts }
}

/// One field both people may have changed: the changed side wins; when both changed it
/// differently, mine is kept and theirs goes into a note.
fn merge_field(name: &str, base: &str, mine: &str, theirs: &str, notes: &mut Vec<String>) -> String {
    if mine == base || mine == theirs {
        theirs.to_string()
    } else if theirs == base {
        mine.to_string()
    } else {
        notes.push(format!("[Clash] {name}: someone else changed it to \"{theirs}\" at the same time. Yours (\"{mine}\") is kept."));
        mine.to_string()
    }
}

/// Combines two people's edits to one card (card 172): title, label and due date field by field,
/// checklist items lined up by their text (a tick and a rename of another item both stay), the
/// description line by line. Returns the card and whether a real clash wrote a note.
pub(in crate::home) fn merge_card(base: &Card, mine: &Card, theirs: &Card) -> (Card, bool) {
    let mut notes = Vec::new();
    let title = merge_field("Title", &base.title, &mine.title, &theirs.title, &mut notes);
    let label = merge_field("Label", &base.label, &mine.label, &theirs.label, &mut notes);
    let due = merge_field("Due date", &base.due, &mine.due, &theirs.due, &mut notes);
    let checklist = merge_seq(
        &base.checklist,
        &mine.checklist,
        &theirs.checklist,
        &|a, b| a.1 == b.1,
        &|a, b| a == b,
        &mut |b, m, t| (if m.0 == b.0 { t.0 } else { m.0 }, m.1.clone()),
        // Both rewrote the same items: keep their items and any of mine they don't have.
        &mut |t, m, out| {
            out.extend_from_slice(t);
            out.extend(m.iter().filter(|item| !t.contains(item)).cloned());
        },
    );
    let (mut description, clashes) = merge_lines(&base.description, &mine.description, &theirs.description);
    if !notes.is_empty() {
        if !description.is_empty() {
            description.push_str("\n\n");
        }
        description.push_str(&notes.join("\n"));
    }
    let clash = clashes > 0 || !notes.is_empty() || checklist.clashes > 0;
    let uid = if theirs.uid != 0 { theirs.uid } else { mine.uid };
    (Card { uid, title, number: theirs.number.or(mine.number), description, label, due, checklist: checklist.items, ..theirs.clone() }, clash)
}

/// Where an open card panel `(from, index, to)` belongs once `new` replaces `old`: the same card
/// found again, or (when it vanished) a new card, so the typed text is never dropped.
/// `None` only when the new board has no columns at all.
/// Card 536: a card whose column wasn't changed in the panel goes where it is now; a chosen column is
/// found again as that column, not by its number (else the next save moves the card there).
pub(in crate::home) fn relocate(old: &Board, new: &Board, (from, index, to): (usize, Option<usize>, usize)) -> Option<(usize, Option<usize>, usize)> {
    let last = new.columns.len().checked_sub(1)?;
    let clamp = |c: usize| c.min(last);
    let found = index.and_then(|i| old.columns.get(from)?.cards.get(i)).and_then(|card| find(new, card));
    let chosen = crate::home::kanban_open::same_column(old, new, to);
    Some(match found {
        Some((Some(column), i)) if to == from => (column, Some(i), column),
        Some((Some(column), i)) => (column, Some(i), chosen.unwrap_or(column)),
        _ => (clamp(from), None, chosen.unwrap_or(clamp(to))),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(uid: u64, title: &str) -> Card {
        Card { uid, title: title.into(), ..Card::default() }
    }

    fn board(columns: &[&[Card]]) -> Board {
        let mut b = Board::default();
        b.columns.truncate(0);
        for (i, cards) in columns.iter().enumerate() {
            b.columns.push(Column { name: format!("C{i}"), limit: None, colour: None, cards: cards.to_vec() });
        }
        b
    }

    fn titles(b: &Board) -> Vec<Vec<String>> {
        b.columns.iter().map(|c| c.cards.iter().map(|c| c.title.clone()).collect()).collect()
    }

    #[test]
    fn both_add_cards_keeps_both() {
        let base = board(&[&[card(1, "a")], &[]]);
        let mine = board(&[&[card(1, "a"), card(2, "mine")], &[]]);
        let theirs = board(&[&[card(1, "a")], &[card(3, "theirs")]]);
        let m = merge(&base, &mine, &theirs);
        assert_eq!(titles(&m.board), [vec!["a", "mine"], vec!["theirs"]]);
        assert!(m.conflicts.is_empty());
    }

    #[test]
    fn edits_to_different_cards_combine() {
        let base = board(&[&[card(1, "a"), card(2, "b")]]);
        let mine = board(&[&[card(1, "a2"), card(2, "b")]]);
        let theirs = board(&[&[card(1, "a"), card(2, "b2")]]);
        let m = merge(&base, &mine, &theirs);
        assert_eq!(titles(&m.board), [vec!["a2", "b2"]]);
    }

    #[test]
    fn move_and_edit_combine() {
        let base = board(&[&[card(1, "a")], &[]]);
        let mine = board(&[&[], &[card(1, "a")]]);
        let theirs = board(&[&[card(1, "a edited")], &[]]);
        let m = merge(&base, &mine, &theirs);
        assert_eq!(titles(&m.board), [vec![], vec!["a edited"]]);
    }

    #[test]
    fn same_card_clash_is_a_note_not_a_twin() {
        let base = board(&[&[card(1, "a")]]);
        let mine = board(&[&[card(1, "mine")]]);
        let theirs = board(&[&[card(1, "theirs")]]);
        let m = merge(&base, &mine, &theirs);
        assert_eq!(titles(&m.board), [vec!["mine"]], "no (your copy) twin");
        assert_eq!(m.conflicts, ["mine"]);
        let description = &m.board.columns[0].cards[0].description;
        assert!(description.starts_with("[Clash] Title") && description.contains("\"theirs\""), "{description}");
    }

    /// Card 172: Ben ticks a checklist item while Ada edits the title: both kept, no clash.
    #[test]
    fn tick_and_title_edit_both_kept() {
        let open = Card { uid: 1, title: "Plan".into(), checklist: vec![(false, "Book room".into()), (false, "Invite".into())], ..Card::default() };
        let ada = Card { title: "Plan trip".into(), ..open.clone() };
        let mut ben = open.clone();
        ben.checklist[1].0 = true;
        let m = merge(&board(&[&[open]]), &board(&[&[ada]]), &board(&[&[ben]]));
        let card = &m.board.columns[0].cards[0];
        assert_eq!((card.title.as_str(), card.checklist[1].0, card.checklist[0].0), ("Plan trip", true, false));
        assert!(m.conflicts.is_empty() && card.description.is_empty());
        assert_eq!(m.board.columns[0].cards.len(), 1);
    }

    /// Card 172: both edit different description lines: both kept, no note.
    #[test]
    fn different_description_lines_combine() {
        let open = Card { uid: 1, title: "T".into(), description: "one\ntwo\nthree".into(), ..Card::default() };
        let ada = Card { description: "ONE\ntwo\nthree".into(), label: "red".into(), ..open.clone() };
        let ben = Card { description: "one\ntwo\nTHREE".into(), due: "2026-12-24".into(), ..open.clone() };
        let (card, clash) = merge_card(&open, &ada, &ben);
        assert!(!clash);
        assert_eq!((card.description.as_str(), card.label.as_str(), card.due.as_str()), ("ONE\ntwo\nTHREE", "red", "2026-12-24"));
    }

    /// Card 172: same description line: one card, both texts inside a clash note.
    #[test]
    fn same_description_line_writes_note() {
        let open = Card { uid: 1, title: "T".into(), description: "keep\nline".into(), ..Card::default() };
        let ada = Card { description: "keep\nAda's line".into(), ..open.clone() };
        let ben = Card { description: "keep\nBen's line".into(), ..open.clone() };
        let m = merge(&board(&[&[open]]), &board(&[&[ada]]), &board(&[&[ben]]));
        assert_eq!(m.board.columns[0].cards.len(), 1, "no twin");
        let text = &m.board.columns[0].cards[0].description;
        assert!(text.starts_with("keep\n[Clash]") && text.contains("Ada's line") && text.contains("Ben's line"), "{text}");
        assert_eq!(m.conflicts, ["T"]);
    }

    #[test]
    fn my_delete_applies_but_not_over_their_edit() {
        let base = board(&[&[card(1, "a"), card(2, "b")]]);
        let mine = board(&[&[]]);
        let theirs = board(&[&[card(1, "a"), card(2, "b edited")]]);
        let m = merge(&base, &mine, &theirs);
        assert_eq!(titles(&m.board), [vec!["b edited"]]);
    }

    #[test]
    fn their_delete_kept_unless_i_edited() {
        let base = board(&[&[card(1, "a"), card(2, "b")]]);
        let mine = board(&[&[card(1, "a"), card(2, "b mine")]]);
        let theirs = board(&[&[]]);
        let m = merge(&base, &mine, &theirs);
        assert_eq!(titles(&m.board), [vec!["b mine"]]);
    }

    #[test]
    fn legacy_cards_without_ids_match_by_content() {
        let base = board(&[&[card(0, "a")]]);
        let mine = board(&[&[card(0, "a"), card(5, "new")]]);
        let theirs = board(&[&[card(0, "a"), card(0, "x")]]);
        let m = merge(&base, &mine, &theirs);
        assert_eq!(titles(&m.board), [vec!["a", "new", "x"]]);
    }

    #[test]
    fn archive_and_duplicate_numbers() {
        let mut base = board(&[&[card(1, "a")]]);
        base.numbering = true;
        base.columns[0].cards[0].number = Some(1);
        base.last_number = 1;
        let mut mine = board(&[&[card(1, "a"), Card { number: Some(2), ..card(2, "m") }]]);
        mine.numbering = true;
        mine.columns[0].cards[0].number = Some(1);
        mine.last_number = 2;
        let mut theirs = board(&[&[Card { number: Some(2), ..card(3, "t") }]]);
        theirs.numbering = true;
        theirs.archive.push(Card { number: Some(1), ..card(1, "a") });
        theirs.last_number = 2;
        let m = merge(&base, &mine, &theirs);
        let numbers: std::collections::HashSet<_> = cards(&m.board).filter_map(|(_, c)| c.number).collect();
        assert_eq!(numbers.len(), 3);
        assert_eq!(m.board.archive.len(), 1);
    }

    /// Card 148 step 2e: a card I binned while they edited another one is in the Bin after the
    /// merge, their own binned card stays there too, and nothing is lost.
    #[test]
    fn a_merge_keeps_both_peoples_binned_cards() {
        let base = board(&[&[card(1, "a"), card(2, "b"), card(3, "c")]]);
        let mut mine = board(&[&[card(2, "b"), card(3, "c")]]);
        mine.bin.push(Card { binned: Some("2026-12-09T10:00:00Z".into()), ..card(1, "a") });
        let mut theirs = board(&[&[card(1, "a"), card(2, "b edited")]]);
        theirs.bin.push(card(3, "c"));
        let m = merge(&base, &mine, &theirs);
        assert_eq!(titles(&m.board), [vec!["b edited"]]);
        let mut binned: Vec<&str> = m.board.bin.iter().map(|c| c.title.as_str()).collect();
        binned.sort();
        assert_eq!(binned, ["a", "c"]);
        // A card they changed meanwhile stays on the board, not in the Bin.
        let theirs2 = board(&[&[card(1, "a edited"), card(2, "b"), card(3, "c")]]);
        let m = merge(&base, &mine, &theirs2);
        assert!(m.board.bin.is_empty());
        // Their edit beats my delete: all three cards stay on the board (none lost). The order is
        // the merge's existing rule (main): my delete shifted b and c up, which counts as my move.
        let mut live = titles(&m.board).concat();
        live.sort();
        assert_eq!(live, ["a edited", "b", "c"]);
    }

    #[test]
    fn reload_keeps_open_editor() {
        let old = board(&[&[card(1, "a"), card(2, "b")], &[]]);
        // Someone added a card above "b" and deleted "a".
        let new = board(&[&[card(3, "t"), card(2, "b")], &[]]);
        assert_eq!(relocate(&old, &new, (0, Some(1), 1)), Some((0, Some(1), 1)));
        // The edited card is gone: the panel stays open as a new card.
        assert_eq!(relocate(&old, &new, (0, Some(0), 0)), Some((0, None, 0)));
        // An unsaved new card stays a new card, columns clamped to the new board.
        let small = board(&[&[]]);
        assert_eq!(relocate(&old, &small, (1, None, 1)), Some((0, None, 0)));
    }

    #[test]
    fn column_rename_and_new_column() {
        let base = board(&[&[]]);
        let mut mine = board(&[&[], &[card(1, "n")]]);
        mine.columns[0].name = "Renamed".into();
        let theirs = board(&[&[card(2, "t")]]);
        let m = merge(&base, &mine, &theirs);
        assert_eq!(m.board.columns[0].name, "Renamed");
        assert_eq!(titles(&m.board), [vec!["t"], vec!["n"]]);
    }

    /// Review round 3 (2g), sequence (a): a stale tab deletes X after the owner deleted X forever
    /// elsewhere (X in theirs' `gone`); the merge never puts X back in this tab's Bin. A Bin row
    /// base had and theirs dropped (deleted forever, or purged) stays out too.
    #[test]
    fn merge_never_puts_back_a_bin_row_deleted_forever() {
        let base = board(&[&[card(9, "X"), card(1, "a")]]);
        let mut mine = board(&[&[card(1, "a")]]);
        mine.bin.push(card(9, "X"));
        let mut theirs = board(&[&[card(1, "a")]]);
        theirs.extra.insert("gone".into(), serde_json::json!(["u9"]));
        let m = merge(&base, &mine, &theirs);
        assert!(m.board.bin.iter().all(|c| c.uid != 9), "a card deleted forever elsewhere must not come back into the Bin");

        let mut base = board(&[&[card(1, "a")]]);
        base.bin.push(Card { binned: Some("2026-11-01T00:00:00Z".into()), ..card(0, "old") });
        let mine = base.clone();
        let theirs = board(&[&[card(1, "a")]]);
        assert!(merge(&base, &mine, &theirs).board.bin.is_empty(), "a Bin row theirs dropped is not put back");
    }
}
