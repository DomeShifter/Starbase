//! Three-way merge of two people's saves to the same board (card #112).
//!
//! `base` is the board this tab last read or saved, `mine` is what this tab has now and `theirs`
//! is the newer board someone else saved. Edits that don't touch the same card are combined; when
//! both people changed the same card differently, theirs stays and a copy of mine is kept next to
//! it, so nobody's work disappears.

use super::{Board, Card, Column, same_card};

/// Where a card sits: `Some(column)` or `None` for the archive, then its index.
type Place = (Option<usize>, usize);

pub(super) struct Merged {
    pub(super) board: Board,
    /// Titles of cards both people changed: each now has a "(your copy)" twin.
    pub(super) conflicts: Vec<String>,
}

/// The same card in two boards: by its id when both have one, else (older boards) by content.
fn same_id(a: &Card, b: &Card) -> bool {
    if a.uid != 0 && b.uid != 0 { a.uid == b.uid } else { a.number == b.number && same_card(a, b) }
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

pub(super) fn merge(base: &Board, mine: &Board, theirs: &Board, new_uid: &mut dyn FnMut() -> u64) -> Merged {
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
                conflicts.push(card.title.clone());
                let copy = Card { uid: new_uid(), number: None, title: format!("{} (your copy)", card.title), ..card.clone() };
                insert(&mut out, (place.0, place.1 + 1), copy);
            }
        }
        // My move wins when they left the card where it was.
        if my_place != base_place && place.0 == base_place.0 {
            let moved = remove(&mut out, place);
            place = map(my_place);
            insert(&mut out, place, moved);
        }
    }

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

/// Where an open card panel `(from, index, to)` belongs once `new` replaces `old`: the same card
/// found again, or (when it vanished) a new card, so the typed text is never dropped.
/// `None` only when the new board has no columns at all.
pub(super) fn relocate(old: &Board, new: &Board, (from, index, to): (usize, Option<usize>, usize)) -> Option<(usize, Option<usize>, usize)> {
    let last = new.columns.len().checked_sub(1)?;
    let clamp = |c: usize| c.min(last);
    let found = index.and_then(|i| old.columns.get(from)?.cards.get(i)).and_then(|card| find(new, card));
    Some(match found {
        Some((Some(column), i)) => (column, Some(i), clamp(to)),
        _ => (clamp(from), None, clamp(to)),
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

    fn uid() -> impl FnMut() -> u64 {
        let mut n = 1000;
        move || {
            n += 1;
            n
        }
    }

    #[test]
    fn both_add_cards_keeps_both() {
        let base = board(&[&[card(1, "a")], &[]]);
        let mine = board(&[&[card(1, "a"), card(2, "mine")], &[]]);
        let theirs = board(&[&[card(1, "a")], &[card(3, "theirs")]]);
        let m = merge(&base, &mine, &theirs, &mut uid());
        assert_eq!(titles(&m.board), [vec!["a", "mine"], vec!["theirs"]]);
        assert!(m.conflicts.is_empty());
    }

    #[test]
    fn edits_to_different_cards_combine() {
        let base = board(&[&[card(1, "a"), card(2, "b")]]);
        let mine = board(&[&[card(1, "a2"), card(2, "b")]]);
        let theirs = board(&[&[card(1, "a"), card(2, "b2")]]);
        let m = merge(&base, &mine, &theirs, &mut uid());
        assert_eq!(titles(&m.board), [vec!["a2", "b2"]]);
    }

    #[test]
    fn move_and_edit_combine() {
        let base = board(&[&[card(1, "a")], &[]]);
        let mine = board(&[&[], &[card(1, "a")]]);
        let theirs = board(&[&[card(1, "a edited")], &[]]);
        let m = merge(&base, &mine, &theirs, &mut uid());
        assert_eq!(titles(&m.board), [vec![], vec!["a edited"]]);
    }

    #[test]
    fn same_card_conflict_keeps_both_and_reports() {
        let base = board(&[&[card(1, "a")]]);
        let mine = board(&[&[card(1, "mine")]]);
        let theirs = board(&[&[card(1, "theirs")]]);
        let m = merge(&base, &mine, &theirs, &mut uid());
        assert_eq!(titles(&m.board), [vec!["theirs", "mine (your copy)"]]);
        assert_eq!(m.conflicts, ["mine"]);
        assert_ne!(m.board.columns[0].cards[1].uid, 1);
    }

    #[test]
    fn my_delete_applies_but_not_over_their_edit() {
        let base = board(&[&[card(1, "a"), card(2, "b")]]);
        let mine = board(&[&[]]);
        let theirs = board(&[&[card(1, "a"), card(2, "b edited")]]);
        let m = merge(&base, &mine, &theirs, &mut uid());
        assert_eq!(titles(&m.board), [vec!["b edited"]]);
    }

    #[test]
    fn their_delete_kept_unless_i_edited() {
        let base = board(&[&[card(1, "a"), card(2, "b")]]);
        let mine = board(&[&[card(1, "a"), card(2, "b mine")]]);
        let theirs = board(&[&[]]);
        let m = merge(&base, &mine, &theirs, &mut uid());
        assert_eq!(titles(&m.board), [vec!["b mine"]]);
    }

    #[test]
    fn legacy_cards_without_ids_match_by_content() {
        let base = board(&[&[card(0, "a")]]);
        let mine = board(&[&[card(0, "a"), card(5, "new")]]);
        let theirs = board(&[&[card(0, "a"), card(0, "x")]]);
        let m = merge(&base, &mine, &theirs, &mut uid());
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
        let m = merge(&base, &mine, &theirs, &mut uid());
        let numbers: std::collections::HashSet<_> = cards(&m.board).filter_map(|(_, c)| c.number).collect();
        assert_eq!(numbers.len(), 3);
        assert_eq!(m.board.archive.len(), 1);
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
        let m = merge(&base, &mine, &theirs, &mut uid());
        assert_eq!(m.board.columns[0].name, "Renamed");
        assert_eq!(titles(&m.board), [vec!["t"], vec!["n"]]);
    }
}
