//! Three-way merge of two people's saves to the same board (card #112).
//!
//! `base` is the board this tab last read or saved, `mine` is what this tab has now and `theirs`
//! is the newer board someone else saved. Edits that don't touch the same card are combined; when
//! both people changed the same card, it is merged field by field (card 172): title, label and due
//! date, checklist items, and the description line by line. Only a real clash (both changed the
//! same line or field differently) keeps both, as a note inside the description: no twin cards.

use super::fields::{self, Folded, merged_order};
use super::{Board, Card, Column, same_text, unchanged};
use starsheets_sync::boardfields::{FIELDS, STAMPS};
use starsheets_sync::textmerge::merge_lines;

/// Where a card sits: `Some(column)` or `None` for the archive, then its index.
type Place = (Option<usize>, usize);

pub(in crate::home) struct Merged {
    pub(in crate::home) board: Board,
    /// Titles of cards where both people changed the same line or field: each holds a clash note.
    pub(in crate::home) conflicts: Vec<String>,
    /// What else has to be said: a name of mine that was not used, a field somebody deleted.
    pub(in crate::home) notes: Vec<String>,
    /// Tags both made under one name (card 595): what is open goes along.
    pub(in crate::home) folded: Folded,
}

/// The same card in two boards: by its id when both have one, else (older boards) by content.
fn same_id(a: &Card, b: &Card) -> bool {
    starsheets_sync::clash::same_card(a.uid, b.uid, a.number, b.number, || same_text(a, b))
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

fn same_settings(a: &Column, b: &Column) -> bool {
    (&a.name, a.limit, a.colour, &a.extra) == (&b.name, b.limit, b.colour, &b.extra)
}

/// My changes to one column's settings, each on its own (card 595). What both changed stays as saved,
/// and is said.
fn merge_column(base: &Column, mine: &Column, theirs: &mut Column, notes: &mut Vec<String>) {
    if mine.name != base.name && theirs.name != mine.name {
        if theirs.name == base.name {
            theirs.name.clone_from(&mine.name);
        } else {
            notes.push(format!(
                "Someone else renamed the column \u{201c}{}\u{201d} to \u{201c}{}\u{201d} at the same time as you. Your name \u{201c}{}\u{201d} was not used.",
                base.name, theirs.name, mine.name
            ));
        }
    }
    if theirs.limit == base.limit {
        theirs.limit = mine.limit;
    } else if mine.limit != base.limit && mine.limit != theirs.limit {
        let words = |limit: Option<usize>| limit.map_or("none".to_string(), |n| n.to_string());
        notes.push(format!(
            "Someone else set the limit of the column \u{201c}{}\u{201d} to {} at the same time as you. Your limit {} was not used.",
            theirs.name,
            words(theirs.limit),
            words(mine.limit)
        ));
    }
    if theirs.colour == base.colour {
        theirs.colour = mine.colour;
    } else if mine.colour != base.colour && mine.colour != theirs.colour {
        notes.push(format!(
            "Someone else changed the colour of the column \u{201c}{}\u{201d} at the same time as you. Your colour was not used.",
            theirs.name
        ));
    }
    theirs.extra = fields::merge_keys(&base.extra, &mine.extra, &theirs.extra, fields::keep_theirs);
}

/// My columns on the merged board. One they took away has no place there until something of mine needs it.
struct Columns<'a> {
    mine: &'a Board,
    places: Vec<Option<usize>>,
}

impl Columns<'_> {
    /// Where my card at `place` goes. A column they took away while I put a card in it comes back: any
    /// other column would be one nobody chose.
    fn place(&mut self, out: &mut Board, (column, i): Place, notes: &mut Vec<String>) -> Place {
        let Some(c) = column else { return (None, i) };
        let to = self.places[c].unwrap_or_else(|| self.bring_back(out, c, notes));
        (Some(to), i)
    }

    fn bring_back(&mut self, out: &mut Board, c: usize, notes: &mut Vec<String>) -> usize {
        let column = &self.mine.columns[c];
        notes.push(format!("Someone else removed the column \u{201c}{}\u{201d} while you changed it or put a card in it, so it stays.", column.name));
        self.add(out, c)
    }

    fn add(&mut self, out: &mut Board, c: usize) -> usize {
        out.columns.push(Column { cards: Vec::new(), ..self.mine.columns[c].clone() });
        self.places[c] = Some(out.columns.len() - 1);
        out.columns.len() - 1
    }
}

pub(in crate::home) fn merge(base: &Board, mine: &Board, theirs: &Board) -> Merged {
    let mut out = theirs.clone();
    let mut conflicts = Vec::new();
    let mut notes = Vec::new();

    // The board's own fields first: a card's values are read with both people's tags at hand.
    let (merged_fields, folded) = fields::merge_fields(base.extra.get(FIELDS), mine.extra.get(FIELDS), theirs.extra.get(FIELDS), &mut notes);
    out.extra = fields::merge_keys(&base.extra, &mine.extra, &theirs.extra, fields::keep_theirs);
    match merged_fields {
        Some(list) => out.extra.insert(FIELDS.into(), list),
        None => out.extra.remove(FIELDS),
    };
    let all_fields = fields::fields(&out).to_vec();

    // Columns, by their id (card 536): my settings go to the same column of theirs; my new ones are added.
    let mine_to_base: Vec<Option<usize>> = mine.columns.iter().map(|c| base.column(c.uid)).collect();
    let base_to_out: Vec<Option<usize>> = base.columns.iter().map(|c| theirs.column(c.uid)).collect();
    let mut columns = Columns { mine, places: vec![None; mine.columns.len()] };
    for (c, column) in mine.columns.iter().enumerate() {
        let was = mine_to_base[c].map(|b| &base.columns[b]);
        // Both made one of the same name: one column.
        let twin = |i: &usize| {
            let other = &theirs.columns[*i];
            other.name == column.name && base.column(other.uid).is_none() && mine.column(other.uid).is_none() && !columns.places.contains(&Some(*i))
        };
        let there = theirs.column(column.uid).or_else(|| (0..theirs.columns.len()).find(twin).filter(|_| was.is_none()));
        columns.places[c] = there;
        match (there, was) {
            (Some(to), _) => {
                // New on both sides (also my own save whose answer was lost): what I filled in counts.
                let new = Column { name: theirs.columns[to].name.clone(), ..Column::default() };
                merge_column(was.unwrap_or(&new), column, &mut out.columns[to], &mut notes);
            }
            (None, None) => {
                columns.add(&mut out, c);
            }
            (None, Some(was)) if !same_settings(was, column) => {
                columns.bring_back(&mut out, c, &mut notes);
            }
            (None, Some(_)) => {}
        }
    }
    // The same place, seen from the board both started from.
    let in_base = |(column, i): Place| (column.map(|c| mine_to_base.get(c).copied().flatten()), i);
    let left_there =
        |now: Option<usize>, was: Option<usize>| now == was.and_then(|b| base_to_out.get(b).copied().flatten()) && now.is_some() == was.is_some();

    // Cards I deleted: gone, unless they changed that card meanwhile.
    for (_, old) in cards(base) {
        if find(mine, old).is_none()
            && let Some(place) = find(&out, old)
            && unchanged(get(&mut out, place), old)
        {
            remove(&mut out, place);
        }
    }

    // Cards I added, changed or moved.
    let mine_cards: Vec<(Place, Card)> = cards(mine)
        .map(|(place, card)| {
            let mut card = card.clone();
            folded.apply(&mut card);
            (place, card)
        })
        .collect();
    for (my_place, card) in mine_cards {
        let base_place = find(base, &card);
        // New on both sides: my own save whose answer was lost, or both took it out of the Bin.
        let was = cards(base).find(|(p, _)| Some(*p) == base_place).map(|(_, c)| c);
        let old = was.or_else(|| base.bin.iter().find(|c| same_id(c, &card))).cloned().unwrap_or_default();
        if !all_fields.is_empty() {
            fields::say_deleted(&old, &card, fields::fields(base), &all_fields, &mut notes);
        }
        let Some(mut place) = find(&out, &card) else {
            if base_place.is_none() || !unchanged(&card, &old) {
                // New, or they deleted it and I changed it: keep my version.
                let place = columns.place(&mut out, my_place, &mut notes);
                insert(&mut out, place, card);
            }
            continue;
        };
        if !unchanged(&card, &old) {
            let current = get(&mut out, place);
            if unchanged(current, &old) {
                let was = std::mem::replace(current, card.clone());
                current.number = current.number.or(was.number);
                // The server's stamps are never mine to say.
                current.extra.retain(|k, _| !STAMPS.contains(&k.as_str()));
                current.extra.extend(was.extra.into_iter().filter(|(k, _)| STAMPS.contains(&k.as_str())));
            } else if !unchanged(current, &card) {
                let (merged, clash) = merge_card(&old, &card, current, &all_fields);
                if clash {
                    conflicts.push(merged.title.clone());
                }
                let number = current.number;
                *current = merged;
                current.number = number.or(current.number);
            }
        }
        // My move wins when they left the card where it was.
        if let Some(base_place) = base_place
            && in_base(my_place) != (base_place.0.map(Some), base_place.1)
            && left_there(place.0, base_place.0)
        {
            let moved = remove(&mut out, place);
            place = columns.place(&mut out, my_place, &mut notes);
            insert(&mut out, place, moved);
        }
    }

    // My order, if they left theirs. A column only I have stands before the one it stands before here.
    let ids = |board: &Board| board.columns.iter().map(|c| c.uid).collect::<Vec<_>>();
    let (was, my, their) = (ids(base), ids(mine), ids(theirs));
    let mut order = merged_order(&was, &my, &their, &ids(&out));
    for (c, to) in columns.places.iter().enumerate().rev() {
        let next = columns.places[c + 1..].iter().flatten().next();
        if let (Some(to), Some(next)) = (to.filter(|to| *to >= theirs.columns.len()), next) {
            order.retain(|i| *i != to);
            let at = order.iter().position(|i| i == next).unwrap_or(order.len());
            order.insert(at, to);
        }
    }
    let in_all = |of: &[u64]| of.iter().copied().filter(|id| was.contains(id) && my.contains(id) && their.contains(id)).collect::<Vec<_>>();
    let (was_order, my_order, their_order) = (in_all(&was), in_all(&my), in_all(&their));
    if my_order != was_order && their_order != was_order && my_order != their_order {
        notes.push("Someone else moved columns at the same time as you. Their order was kept.".into());
    }
    // A column I took away goes too, if it is empty by now and as it was. A board always keeps a column.
    let goes = |c: &Column| c.cards.is_empty() && base.column(c.uid).is_some_and(|b| same_settings(&base.columns[b], c));
    let mine_gone = |c: &Column| base.column(c.uid).is_some() && mine.column(c.uid).is_none();
    let some_stay = out.columns.iter().any(|c| !(mine_gone(c) && goes(c)));
    for column in out.columns.iter().filter(|c| mine_gone(c)) {
        if !goes(column) {
            notes.push(format!(
                "You removed the column \u{201c}{}\u{201d} while someone else changed it or put a card in it, so it stays.",
                column.name
            ));
        } else if !some_stay {
            notes.push(format!("You removed the column \u{201c}{}\u{201d}, but it is the last one, so it stays.", column.name));
        }
    }
    let all = std::mem::take(&mut out.columns);
    out.columns = order.into_iter().filter_map(|i| all.get(i)).filter(|c| !some_stay || !(mine_gone(c) && goes(c))).cloned().collect();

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
            let mut card = card.clone();
            folded.apply(&mut card);
            out.bin.push(card);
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
    Merged { board: out, conflicts, notes, folded }
}

/// The line in the card's text that keeps the other person's version.
pub(super) fn clash_line(name: &str, mine: &str, theirs: &str) -> String {
    format!("[Clash] {name}: someone else changed it to \"{theirs}\" at the same time. Yours (\"{mine}\") is kept.")
}

/// One field both people may have changed: the changed side wins; when both changed it
/// differently, mine is kept and theirs goes into a note.
fn merge_field(name: &str, base: &str, mine: &str, theirs: &str, notes: &mut Vec<String>) -> String {
    if mine == base || mine == theirs {
        theirs.to_string()
    } else if theirs == base {
        mine.to_string()
    } else {
        notes.push(clash_line(name, mine, theirs));
        mine.to_string()
    }
}

/// Combines two people's edits to one card (card 172): title, label and due date field by field,
/// checklist items lined up by their text (a tick and a rename of another item both stay), the
/// description line by line, the board's own fields one by one (card 595; `fields` = the board's).
/// Returns the card and whether a real clash wrote a note.
pub(in crate::home) fn merge_card(base: &Card, mine: &Card, theirs: &Card, fields: &[serde_json::Value]) -> (Card, bool) {
    let mut notes = Vec::new();
    let title = merge_field("Title", &base.title, &mine.title, &theirs.title, &mut notes);
    let label = merge_field("Label", &base.label, &mine.label, &theirs.label, &mut notes);
    let due = merge_field("Due date", &base.due, &mine.due, &theirs.due, &mut notes);
    let extra = fields::merge_extra(base, mine, theirs, fields, &mut notes);
    let (checklist, checklist_clash) = fields::merge_checklist(&base.checklist, &mine.checklist, &theirs.checklist);
    let (mut description, clashes) = merge_lines(&base.description, &mine.description, &theirs.description);
    if !notes.is_empty() {
        if !description.is_empty() {
            description.push_str("\n\n");
        }
        description.push_str(&notes.join("\n"));
    }
    let clash = clashes > 0 || !notes.is_empty() || checklist_clash;
    let uid = if theirs.uid != 0 { theirs.uid } else { mine.uid };
    (Card { uid, title, number: theirs.number.or(mine.number), description, label, due, checklist, extra, ..theirs.clone() }, clash)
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
            b.columns.push(Column { name: format!("C{i}"), cards: cards.to_vec(), ..Column::default() });
        }
        b.give_column_ids();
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

    /// Card 700: both tick an item, and one of them adds an equal one: it is still there on the card.
    #[test]
    fn kanban_an_equal_checklist_item_added_beside_a_ticked_one_stays() {
        let card = |ticks: &[bool]| Card {
            uid: 1,
            title: "Shop".into(),
            checklist: ticks.iter().map(|on| (*on, "milk".into())).collect(),
            ..Card::default()
        };
        let (open, added, ticked) = (card(&[false]), card(&[true, false]), card(&[true]));
        for (mine, theirs) in [(&added, &ticked), (&ticked, &added)] {
            let m = merge(&board(&[&[open.clone()]]), &board(&[&[mine.clone()]]), &board(&[&[theirs.clone()]]));
            assert_eq!(m.board.columns[0].cards[0].checklist, added.checklist);
        }
    }

    /// Card 172: both edit different description lines: both kept, no note.
    #[test]
    fn different_description_lines_combine() {
        let open = Card { uid: 1, title: "T".into(), description: "one\ntwo\nthree".into(), ..Card::default() };
        let ada = Card { description: "ONE\ntwo\nthree".into(), label: "red".into(), ..open.clone() };
        let ben = Card { description: "one\ntwo\nTHREE".into(), due: "2026-12-24".into(), ..open.clone() };
        let (card, clash) = merge_card(&open, &ada, &ben, &[]);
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
