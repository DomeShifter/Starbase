//! Card 536: two people on one board. What is open follows its own card or column into the newer
//! board, or closes and says so. The newer boards come out of the real merge.

use egui::vec2;
use egui_kittest::{Harness, kittest::Queryable};

use super::kanban_model::{Board, Card, Column, merge::merge};
use super::kanban_open::{CardAt, ColumnAct, ColumnEditor, Ids, Renaming, drop_card, follow_drag, not_listed, own_ids, say};
use super::kanban_save::{CardUndo, Commit, commit_card, place_open_card, undo_card};

fn card(uid: u64, title: &str) -> Card {
    Card { uid, title: title.into(), ..Card::default() }
}

fn board(columns: &[(&str, &[Card])]) -> Board {
    let columns = columns.iter().map(|(name, cards)| Column { name: (*name).into(), cards: cards.to_vec(), ..Column::default() });
    let mut b = Board { columns: columns.collect(), ..Board::default() };
    b.give_column_ids();
    b
}

fn titles(b: &Board) -> Vec<Vec<&str>> {
    b.columns.iter().map(|c| c.cards.iter().map(|k| k.title.as_str()).collect()).collect()
}

fn three() -> Board {
    board(&[("To do", &[card(1, "one"), card(2, "two"), card(3, "three")]), ("Doing", &[card(4, "four")]), ("Done", &[])])
}

/// This tab added a card (so its save was refused); the other person did `theirs`.
fn crossed(base: &Board, theirs: impl FnOnce(&mut Board)) -> Board {
    let (mut mine, mut other) = (base.clone(), base.clone());
    mine.columns[0].cards.push(card(90, "mine"));
    theirs(&mut other);
    merge(base, &mine, &other).board
}

fn rename(b: &Board, at: (usize, usize), text: &str) -> Renaming {
    let mut r = Renaming::new(b, at);
    r.text = text.into();
    r
}

#[test]
fn a_rename_goes_to_its_own_card_after_a_merge() {
    let base = three();
    let mut newer = crossed(&base, |b| drop(b.columns[0].cards.remove(0)));
    let mut r = rename(&base, (0, 1), "two, renamed");
    r.follow(&newer).unwrap();
    assert!(r.is_at((0, 0)), "the box is drawn at the card's new place");
    assert_eq!(r.finish(&mut newer), (true, None));
    assert_eq!(titles(&newer), [vec!["two, renamed", "three", "mine"], vec!["four"], vec![]]);

    // Also into another column.
    let mut newer = crossed(&base, |b| b.move_card((0, 1), (2, 0)));
    let mut r = rename(&base, (0, 1), "two, renamed");
    r.follow(&newer).unwrap();
    assert_eq!(r.finish(&mut newer), (true, None));
    assert_eq!(titles(&newer)[2], ["two, renamed"]);
}

#[test]
fn a_rename_whose_card_has_gone_closes_and_hands_back_the_name() {
    let base = three();
    type Change = fn(&mut Board);
    let ways: [(&str, Change); 3] = [
        ("archived", |b| {
            let c = b.columns[0].cards.remove(1);
            b.archive.push(c);
        }),
        ("deleted", |b| {
            let c = b.columns[0].cards.remove(1);
            b.bin.push(c);
        }),
        ("removed", |b| drop(b.columns[0].cards.remove(1))),
    ];
    for (word, change) in ways {
        let newer = crossed(&base, change);
        let said = rename(&base, (0, 1), "typed").follow(&newer).unwrap_err();
        assert!(said.contains(word) && said.contains("\u{201c}typed\u{201d}"), "{said}");
        // Nothing typed: no name to hand back.
        let said = Renaming::new(&base, (0, 1)).follow(&newer).unwrap_err();
        assert!(said.contains(word) && !said.contains("typed"), "{said}");
    }
}

/// 0 means "can't tell": it never matches another 0, also not at the same place with the same title.
#[test]
fn a_card_without_an_id_lets_go_after_a_merge() {
    let base = board(&[("To do", &[card(0, "old"), card(0, "older")]), ("Done", &[])]);
    let mut newer = crossed(&base, |b| b.columns[1].cards.push(card(8, "theirs")));
    assert_eq!(newer.columns[0].cards[0].uid, 0, "the merged board has cards without an id");
    let before = titles(&newer).concat().join(",");
    let said = rename(&base, (0, 0), "typed").follow(&newer).unwrap_err();
    assert!(said.contains("\u{201c}typed\u{201d}"), "{said}");
    follow_drag(&mut CardAt::new(&base, (0, 0)), &newer).unwrap_err();
    assert_eq!(titles(&newer).concat().join(","), before);
    // Also when it is the only card without one: it could be another.
    let one = board(&[("To do", &[card(0, "old")])]);
    follow_drag(&mut CardAt::new(&one, (0, 0)), &one).unwrap_err();
    // Two cards with one id can't be told apart either.
    newer.columns[1].cards.push(card(8, "twin"));
    follow_drag(&mut CardAt::new(&board(&[("x", &[card(8, "theirs")])]), (0, 0)), &newer).unwrap_err();
}

/// One person alone, on a board from before ids: rename and drag work, also when a save gives the
/// card its id meanwhile; a merge after that can find it.
#[test]
fn one_person_alone_notices_nothing() {
    let mut b = board(&[("To do", &[card(0, "old"), card(0, "older")]), ("Done", &[])]);
    assert_eq!(rename(&b, (0, 1), "new name ").finish(&mut b), (true, None));
    assert_eq!(titles(&b)[0], ["old", "new name"]);
    assert_eq!(drop_card(&CardAt::new(&b, (0, 0)), &mut b, (1, 0), false), (true, None));
    assert_eq!(titles(&b), [vec!["new name"], vec!["old"]]);

    let mut r = rename(&b, (0, 0), "again");
    let mut held = CardAt::new(&b, (0, 0));
    b.columns[0].cards[0].uid = 5; // what a save does
    r.learn_id(&b);
    held.learn_id(&b);
    let mut newer = crossed(&b, |b| b.columns[0].cards.insert(0, card(6, "theirs")));
    r.follow(&newer).unwrap();
    follow_drag(&mut held, &newer).unwrap();
    assert_eq!(r.finish(&mut newer), (true, None));
    assert_eq!(titles(&newer)[0], ["theirs", "mine", "again"]);
    // Nothing typed, or everything deleted: nothing changes.
    assert_eq!(Renaming::new(&b, (0, 0)).finish(&mut b), (false, None));
    assert_eq!(rename(&b, (0, 0), "  ").finish(&mut b), (false, None));
}

#[test]
fn a_name_somebody_else_gave_is_not_put_back_unseen() {
    let base = three();
    let theirs = |b: &mut Board| b.columns[0].cards[1].title = "theirs".into();
    let mut newer = crossed(&base, theirs);
    let mut r = Renaming::new(&base, (0, 1));
    r.follow(&newer).unwrap();
    assert_eq!(r.finish(&mut newer), (false, None), "nothing typed: their name stays");
    assert_eq!(newer.columns[0].cards[1].title, "theirs");
    let mut r = rename(&base, (0, 1), "ours");
    r.follow(&newer).unwrap();
    let (changed, said) = r.finish(&mut newer);
    assert!(changed && said.is_some_and(|s| s.contains("theirs") && s.contains("ours")));
    assert_eq!(newer.columns[0].cards[1].title, "ours");
}

/// On main this stopped the page: the held card's number was past the end of the shorter column.
#[test]
fn a_held_card_is_dropped_as_itself_or_not_at_all() {
    let base = three();
    let mut newer = crossed(&base, |b| drop(b.columns[0].cards.drain(..2)));
    let mut held = CardAt::new(&base, (0, 2));
    follow_drag(&mut held, &newer).unwrap();
    assert_eq!(drop_card(&held, &mut newer, (2, 0), false), (true, None));
    assert_eq!(titles(&newer), [vec!["mine"], vec!["four"], vec!["three"]]);

    // Even where nobody looked it up again, the card at its old place is not taken for it.
    let mut own = three();
    let held = CardAt::new(&own, (0, 1));
    own.columns[0].cards.remove(0);
    assert_eq!(drop_card(&held, &mut own, (2, 0), false), (true, None));
    assert_eq!(titles(&own), [vec!["three"], vec!["four"], vec!["two"]]);

    let mut held = CardAt::new(&base, (1, 0));
    let mut newer = crossed(&base, |b| drop(b.columns[1].cards.remove(0)));
    let said = follow_drag(&mut held, &newer).unwrap_err();
    assert!(said.contains("removed"), "{said}");
    let (moved, said) = drop_card(&held, &mut newer, (2, 0), false);
    assert!(!moved && said.is_some());
    assert_eq!(titles(&newer), [vec!["one", "two", "three", "mine"], vec![], vec![]]);
}

#[test]
fn a_drop_on_a_board_nobody_has_seen_yet_moves_nothing() {
    let mut b = three();
    let (moved, said) = drop_card(&CardAt::new(&b, (0, 0)), &mut b, (2, 0), true);
    assert!(!moved && said.is_some_and(|s| s.contains("stayed where it was")));
    assert_eq!(titles(&b), titles(&three()));
}

/// On main this stopped the page: the window drew `columns[i]` of a column that had gone.
#[test]
fn the_column_window_follows_its_column_or_closes() {
    let base = three();
    let without = |i: usize| crossed(&base, move |b| drop(b.columns.remove(i)));
    // Another column went: the window goes along with its own.
    let mut newer = without(1);
    let mut w = ColumnEditor::open(&base, 2);
    w.name = "Finished".into();
    w.follow(&newer).unwrap();
    assert_eq!(w.index(), Some(1));
    assert!(w.act(&mut newer, ColumnAct::Apply));
    assert_eq!(newer.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["To do", "Finished"]);
    // Its own went: closed, the typed name is handed back.
    let mut w = ColumnEditor::open(&base, 2);
    w.name = "Finished".into();
    let said = w.follow(&without(2)).unwrap_err();
    assert!(said.contains("\u{201c}Done\u{201d}") && said.contains("\u{201c}Finished\u{201d}"), "{said}");
    // Two columns of one name: each is still itself.
    let twins = board(&[("A", &[]), ("A", &[]), ("B", &[])]);
    let mut fewer = twins.clone();
    fewer.columns.remove(1);
    ColumnEditor::open(&twins, 1).follow(&fewer).unwrap_err();
    fewer = twins.clone();
    fewer.columns.remove(0);
    let mut w = ColumnEditor::open(&twins, 1);
    w.follow(&fewer).unwrap();
    assert_eq!(w.index(), Some(0));
    // A new column has no place yet.
    let mut w = ColumnEditor::default();
    w.name = "New".into();
    let mut newer = without(2);
    w.follow(&newer).unwrap();
    assert!(w.act(&mut newer, ColumnAct::Apply));
    assert_eq!(newer.columns.last().unwrap().name, "New");
}

#[test]
fn the_column_window_never_acts_past_the_end_or_on_cards() {
    let mut b = three();
    let gone = ColumnEditor::open(&b, 2);
    b.columns.truncate(2);
    for act in [ColumnAct::Apply, ColumnAct::MoveTo(1), ColumnAct::MoveTo(3), ColumnAct::Remove] {
        assert!(!gone.act(&mut b, act), "{act:?}");
    }
    let full = ColumnEditor::open(&b, 1);
    assert!(!full.may_remove(&b) && !full.act(&mut b, ColumnAct::Remove), "somebody put a card in it");
    assert_eq!(titles(&b), titles(&three())[..2]);
    assert!(full.act(&mut b, ColumnAct::MoveTo(0)));
    assert_eq!(b.columns[0].name, "Doing");
}

#[test]
fn untouched_column_settings_take_what_somebody_else_set() {
    let base = three();
    let mut newer = crossed(&base, |b| (b.columns[1].limit, b.columns[1].colour) = (Some(5), Some([1, 2, 3])));
    let mut w = ColumnEditor::open(&base, 1);
    w.colour = Some([9, 9, 9]);
    w.follow(&newer).unwrap();
    assert!(w.act(&mut newer, ColumnAct::Apply));
    assert_eq!((newer.columns[1].limit, newer.columns[1].colour), (Some(5), Some([9, 9, 9])));
}

/// The button goes down on one card (or column), a newer board comes in, the button comes up: the
/// click belongs to the card it went down on, or to nobody. Never to the one that stands there now.
#[test]
fn a_click_does_not_move_over_to_another_card_or_column() {
    struct Page {
        board: Board,
        swaps: u32,
        hit: Vec<String>,
    }
    fn click(before: Board, after: Board, name: &str) -> Vec<String> {
        let mut h = Harness::builder().with_size(vec2(300.0, 600.0)).build_ui_state(
            |ui, p: &mut Page| {
                let ids = Ids::new(ui.scope_id(), &p.board, p.swaps);
                for (c, column) in p.board.columns.iter().enumerate() {
                    ui.push_id(c, |ui| {
                        if own_ids(ui, ids.column(column, c), |ui| ui.button(&column.name).clicked()) {
                            p.hit.push(column.name.clone());
                        }
                        for (i, card) in column.cards.iter().enumerate() {
                            if own_ids(ui, ids.card(card, (c, i)), |ui| ui.button(&card.title).clicked()) {
                                p.hit.push(card.title.clone());
                            }
                        }
                    });
                }
            },
            Page { board: before, swaps: 0, hit: Vec::new() },
        );
        h.run();
        let pos = h.get_by_label(name).rect().center();
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        h.event(egui::Event::PointerMoved(pos));
        h.event(button(true));
        h.step();
        h.state_mut().board = after;
        h.state_mut().swaps += 1;
        h.event(button(false));
        h.step();
        h.step();
        h.state().hit.clone()
    }
    let without = |mut b: Board, i: usize| {
        b.columns[0].cards.remove(i);
        b
    };
    assert_eq!(click(three(), three(), "two"), ["two"], "the control: a plain click arrives");
    assert_eq!(click(three(), without(three(), 0), "two"), ["two"], "the click follows its card");
    assert_eq!(click(three(), without(three(), 1), "two"), [""; 0], "its card has gone");
    let mut fewer = three();
    fewer.columns.remove(0);
    assert_eq!(click(three(), fewer.clone(), "Doing"), ["Doing"], "the click follows its column");
    assert_eq!(click(three(), fewer, "To do"), [""; 0]);
    let old = || board(&[("To do", &[card(0, "a"), card(0, "b")])]);
    assert_eq!(click(old(), without(old(), 0), "a"), [""; 0], "no id: the click goes nowhere");
    let twins = || board(&[("A", &[card(7, "a"), card(7, "b")]), ("A", &[])]);
    assert_eq!(click(twins(), without(twins(), 0), "a"), [""; 0], "one id twice is no id");
}

#[test]
fn an_unread_note_stays_when_another_comes() {
    let mut note = None;
    for line in ["first", "second", "first"] {
        say(&mut note, line.into());
    }
    assert_eq!(note.as_deref(), Some("first\nsecond"));
}

/// The card window: (from, place, to) as opened, the newer board, then its next save.
fn saved_after(base: &Board, mut newer: Board, at: (usize, Option<usize>, usize)) -> (Board, Option<String>) {
    let open = at.1.map_or(card(0, "new"), |i| base.columns[at.0].cards[i].clone());
    let placed = place_open_card(Some(base), &newer, (at.0, at.1, at.2, open.clone()), at.1.map(|_| &open));
    commit_card(&mut newer, &mut placed.editor.unwrap());
    (newer, placed.lost_column)
}

/// Somebody else moved the open card: the window's next save leaves it there. A column chosen in the
/// window still counts, and is found by its name.
#[test]
fn an_open_card_stays_in_the_column_somebody_else_moved_it_to() {
    let base = three();
    let moved = || crossed(&base, |b| b.move_card((0, 1), (2, 0)));
    let (b, lost) = saved_after(&base, moved(), (0, Some(1), 0));
    assert_eq!((titles(&b), lost), (vec![vec!["one", "three", "mine"], vec!["four"], vec!["two"]], None));
    let (b, lost) = saved_after(&base, moved(), (0, Some(1), 1));
    assert_eq!((titles(&b), lost), (vec![vec!["one", "three", "mine"], vec!["four", "two"], vec![]], None), "her own choice counts");
    // The chosen column has another number now.
    let (b, lost) = saved_after(&base, crossed(&base, |b| b.columns.swap(1, 2)), (0, Some(1), 2));
    assert_eq!((titles(&b)[1].clone(), lost), (vec!["two"], None));
    // It has gone: the card stays in its own column, and the name is told.
    let (b, lost) = saved_after(&base, crossed(&base, |b| drop(b.columns.remove(1))), (0, Some(1), 1));
    assert_eq!((titles(&b), lost.as_deref()), (vec![vec!["one", "two", "three", "mine"], vec![]], Some("Doing")));
}

#[test]
fn a_new_card_goes_to_the_column_it_was_started_in() {
    let base = three();
    let (b, lost) = saved_after(&base, crossed(&base, |b| drop(b.columns.remove(1))), (2, None, 2));
    assert_eq!((titles(&b), lost), (vec![vec!["one", "two", "three", "mine"], vec!["new"]], None));
    let (b, lost) = saved_after(&base, crossed(&base, |b| b.columns.swap(1, 2)), (2, None, 2));
    assert_eq!((titles(&b)[1].clone(), lost), (vec!["new"], None));
    // Renamed in its place, or two columns with one name and nothing changed: still the same column.
    let (b, lost) = saved_after(&base, crossed(&base, |b| b.columns[2].name = "Finished".into()), (2, None, 2));
    assert_eq!((titles(&b)[2].clone(), lost), (vec!["new"], None));
    let twins = board(&[("A", &[]), ("A", &[])]);
    let (b, lost) = saved_after(&twins, crossed(&twins, |b| b.columns[0].limit = Some(3)), (1, None, 1));
    assert_eq!((titles(&b)[1].clone(), lost), (vec!["new"], None));
    // Gone: the text is kept in a column that is there, and the name is told.
    let (b, lost) = saved_after(&base, crossed(&base, |b| drop(b.columns.remove(2))), (2, None, 2));
    assert_eq!((titles(&b)[1].clone(), lost.as_deref()), (vec!["four", "new"], Some("Done")));
}

/// A card from before ids gets one when the board is saved. The open window must not take it off
/// again: the next save would give another, and to everybody else that is another card.
#[test]
fn an_open_card_from_before_ids_keeps_the_id_a_save_gave_it() {
    let mut b = board(&[("To do", &[card(0, "old")])]);
    let before = b.columns[0].cards[0].clone();
    let mut window = (0, Some(0), 0, before.clone());
    window.3.title = "first".into();
    assert_eq!(commit_card(&mut b, &mut window), Commit::Saved);
    b.columns[0].cards[0].uid = 5; // what a save does
    window.3.title = "second".into();
    assert_eq!(commit_card(&mut b, &mut window), Commit::Saved);
    assert_eq!((b.columns[0].cards[0].uid, window.3.uid), (5, 5));
    assert!(undo_card(&mut b, CardUndo { uid: 5, before: Some(before), after: window.3 }));
    assert_eq!((b.columns[0].cards[0].uid, b.columns[0].cards[0].title.as_str()), (5, "old"));
}

/// Card 647: a list that could not be read says nothing about the board.
#[test]
fn only_a_list_that_was_read_says_that_a_board_is_not_there() {
    use starbase_design::ui::not_open::Why;
    assert_eq!(not_listed(false, None), Some(Why::NotHere));
    assert_eq!(not_listed(false, Some("disk full")), Some(Why::Trouble("disk full".into())));
    assert_eq!(not_listed(false, Some("")), Some(Why::Trouble("you're signed out".into())));
    for failed in [None, Some("disk full")] {
        assert_eq!(not_listed(true, failed), None, "the list is being read once more: that answer decides");
    }
}
