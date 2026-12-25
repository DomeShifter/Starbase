//! Card 536, part 2: two people change the columns of one board at once. A column is known by its
//! id, whatever its name and place. Boards are written as the file has them.

use serde_json::{Value, json};

use super::kanban_model::{Board, Card, merge::merge};
use super::kanban_open::{ColumnAct, ColumnEditor, same_column};
use super::kanban_save::{self, CardUndo};

fn card(uid: u64, title: &str) -> Value {
    json!({"uid": uid, "title": title, "number": uid, "description": "", "label": "", "due": "", "checklist": []})
}

fn column(uid: u64, name: &str, cards: &[Value]) -> Value {
    json!({"uid": uid, "name": name, "limit": null, "cards": cards})
}

/// A, B (with card 1) and C.
fn three() -> Value {
    json!({"columns": [column(11, "A", &[]), column(12, "B", &[card(1, "one")]), column(13, "C", &[])], "numbering": true, "last_number": 9, "archive": []})
}

fn with(board: &Value, change: impl Fn(&mut Vec<Value>)) -> Value {
    let mut b = board.clone();
    change(b["columns"].as_array_mut().unwrap());
    b
}

fn read(v: &Value) -> Board {
    serde_json::from_value(v.clone()).unwrap()
}

/// What stands on the board, "id name: cards", and what is said.
fn merged(base: &Value, mine: &Value, theirs: &Value) -> (Vec<String>, String) {
    let m = merge(&read(base), &read(mine), &read(theirs));
    let b = serde_json::to_value(&m.board).unwrap();
    let one = |c: &Value| {
        let cards: Vec<&str> = c["cards"].as_array().unwrap().iter().map(|k| k["title"].as_str().unwrap()).collect();
        format!("{} {}: {}", c["uid"], c["name"].as_str().unwrap(), cards.join(" ")).trim().to_string()
    };
    (b["columns"].as_array().unwrap().iter().map(one).collect(), m.notes.join("|"))
}

#[test]
fn a_typed_name_stays_on_its_own_column_whatever_happened_to_the_others() {
    let base = three();
    let mine = with(&base, |c| c[1]["name"] = json!("Busy"));
    // They took A away and moved C to the front.
    let theirs = with(&base, |c| {
        c.remove(0);
        c.swap(0, 1);
    });
    let want = ["13 C:", "12 Busy: one"];
    assert_eq!(merged(&base, &mine, &theirs), (want.map(String::from).to_vec(), String::new()));
    assert_eq!(merged(&base, &theirs, &mine).0, want, "the other way round");
    // They gave another column the name mine had, and moved it into its place.
    let theirs = with(&base, |c| {
        c[0]["name"] = json!("B");
        c[1]["name"] = json!("Old B");
        c.swap(0, 1);
    });
    let mine = with(&base, |c| c[1]["limit"] = json!(4));
    let m = merge(&read(&base), &read(&mine), &read(&theirs));
    assert_eq!(m.board.columns.iter().map(|c| (c.name.as_str(), c.limit)).collect::<Vec<_>>(), [("Old B", Some(4)), ("B", None), ("C", None)]);
}

#[test]
fn a_card_arrives_in_the_column_it_was_put_in() {
    let base = three();
    let put = |id: usize| with(&base, move |c| c[id]["cards"].as_array_mut().unwrap().push(card(5, "new")));
    let moved = with(&base, |c| {
        c[2]["name"] = json!("Finished");
        let last = c.pop().unwrap();
        c.insert(0, last);
    });
    let want = ["13 Finished: new", "11 A:", "12 B: one"];
    assert_eq!(merged(&base, &put(2), &moved), (want.map(String::from).to_vec(), String::new()));
    assert_eq!(merged(&base, &moved, &put(2)).0, want);
    // A card dragged there, not a new one.
    let dragged = with(&base, |c| {
        let k = c[1]["cards"].as_array_mut().unwrap().remove(0);
        c[2]["cards"] = json!([k]);
    });
    assert_eq!(merged(&base, &dragged, &moved).0, ["13 Finished: one", "11 A:", "12 B:"]);
    // Two columns of one name are still two columns.
    let twins = with(&base, |c| c[2]["name"] = json!("A"));
    let mine = with(&twins, |c| c[2]["cards"] = json!([card(5, "new")]));
    let theirs = with(&twins, |c| drop(c.remove(0)));
    assert_eq!(merged(&twins, &mine, &theirs).0, ["12 B: one", "13 A: new"]);
}

/// Taken away by one, used by the other: it stays, at its place, with what was put in it, and that is said.
#[test]
fn a_column_taken_away_while_somebody_used_it_stays_and_that_is_said() {
    let base = three();
    let without = with(&base, |c| drop(c.remove(0)));
    let new_card = with(&base, |c| c[0]["cards"] = json!([card(5, "new")]));
    let dragged = with(&base, |c| {
        let k = c[1]["cards"].as_array_mut().unwrap().remove(0);
        c[0]["cards"] = json!([k]);
    });
    let named = with(&base, |c| c[0]["name"] = json!("Typed"));
    for (used, first, second) in [(&new_card, "11 A: new", "12 B: one"), (&dragged, "11 A: one", "12 B:"), (&named, "11 Typed:", "12 B: one")] {
        for (mine, theirs, who) in [(used, &without, "Someone else removed"), (&without, used, "You removed")] {
            let (got, said) = merged(&base, mine, theirs);
            assert_eq!(got, [first, second, "13 C:"], "{who}");
            assert!(said.contains(who) && said.contains("stays") && said.matches("stays").count() == 1, "{said}");
        }
    }
    // Nobody used it: it goes, and nothing is said.
    let other = with(&base, |c| c[1]["name"] = json!("Busy"));
    for (mine, theirs) in [(&other, &without), (&without, &other)] {
        assert_eq!(merged(&base, mine, theirs), (vec!["12 Busy: one".into(), "13 C:".into()], String::new()));
    }
    // Each takes away one of the last two empty ones: one stays, and that is said.
    let two = with(&base, |c| drop(c.remove(1)));
    let (a, c) = (with(&two, |c| drop(c.remove(1))), with(&two, |c| drop(c.remove(0))));
    let (got, said) = merged(&two, &a, &c);
    assert_eq!(got.len(), 1);
    assert!(said.contains("last one"), "{said}");
}

#[test]
fn a_setting_both_changed_is_said_and_every_other_one_is_kept() {
    let base = three();
    let mine = with(&base, |c| {
        c[0]["limit"] = json!(3);
        c[1]["colour"] = json!([1, 1, 1]);
        c[2]["limit"] = json!(7);
    });
    let theirs = with(&base, |c| {
        c[0]["limit"] = json!(5);
        c[1]["colour"] = json!([2, 2, 2]);
        c[2]["colour"] = json!([3, 3, 3]);
    });
    let m = merge(&read(&base), &read(&mine), &read(&theirs));
    let c = &m.board.columns;
    assert_eq!((c[0].limit, c[1].colour, c[2].limit, c[2].colour), (Some(5), Some([2, 2, 2]), Some(7), Some([3, 3, 3])));
    let said = m.notes.join("|");
    assert!(said.contains("limit of the column \u{201c}A\u{201d} to 5") && said.contains("Your limit 3 was not used"), "{said}");
    assert!(said.contains("colour of the column \u{201c}B\u{201d}") && m.notes.len() == 2, "{said}");
    assert!(merge(&read(&base), &read(&mine), &read(&mine)).notes.is_empty(), "both the same: nothing to say");
}

#[test]
fn new_columns_stand_where_they_were_put() {
    let base = three();
    // Mine: a new one moved between A and B. Theirs: a new one at the end.
    let mine = with(&base, |c| c.insert(1, column(21, "Mine", &[card(5, "new")])));
    let theirs = with(&base, |c| c.push(column(22, "Theirs", &[])));
    assert_eq!(merged(&base, &mine, &theirs).0, ["11 A:", "21 Mine: new", "12 B: one", "13 C:", "22 Theirs:"]);
    // Both at the end: theirs first, as saved.
    let mine = with(&base, |c| c.extend([column(21, "Mine", &[]), column(23, "Mine too", &[])]));
    assert_eq!(merged(&base, &mine, &theirs).0, ["11 A:", "12 B: one", "13 C:", "22 Theirs:", "21 Mine:", "23 Mine too:"]);
    // Both made one of the same name: one column, with what each filled in.
    let mine = with(&base, |c| {
        c.push(column(21, "Theirs", &[card(5, "new")]));
        c[3]["limit"] = json!(3);
    });
    let m = merge(&read(&base), &read(&mine), &read(&theirs));
    assert_eq!((m.board.columns.len(), m.board.columns[3].limit, m.board.columns[3].cards.len()), (4, Some(3), 1));
    // My new column was saved but the answer was lost, and I have renamed it since.
    let landed = with(&base, |c| c.push(column(21, "Mine", &[])));
    let mine = with(&landed, |c| c[3]["name"] = json!("Renamed"));
    assert_eq!(merged(&base, &mine, &landed), (["11 A:", "12 B: one", "13 C:", "21 Renamed:"].map(String::from).to_vec(), String::new()));
}

#[test]
fn both_moved_columns_their_order_stays_and_that_is_said() {
    let base = three();
    let (mine, theirs) = (with(&base, |c| c.swap(0, 1)), with(&base, |c| c.swap(1, 2)));
    let (got, said) = merged(&base, &mine, &theirs);
    assert_eq!(got, ["11 A:", "13 C:", "12 B: one"]);
    assert!(said.contains("order"), "{said}");
    assert_eq!(merged(&base, &mine, &mine).1, "", "both the same: nothing to say");
    // Only one of them did.
    for (a, b) in [(&mine, &base), (&base, &mine)] {
        assert_eq!(merged(&base, a, b), (["12 B: one", "11 A:", "13 C:"].map(String::from).to_vec(), String::new()));
    }
}

/// The column window and a card on its way to a column go along with that column, also when it got
/// another name and another place, and another column now has its old name.
#[test]
fn what_is_open_follows_the_column_and_not_its_name() {
    let base = three();
    let newer = with(&base, |c| {
        c[2]["name"] = json!("Finished");
        c[0]["name"] = json!("C");
        c.swap(1, 2);
    });
    let (old, mut now) = (read(&base), read(&newer));
    assert_eq!(same_column(&old, &now, 2), Some(1));
    // Untouched: the window shows their name and doesn't write the old one back.
    let mut w = ColumnEditor::open(&old, 2);
    w.limit = 6;
    w.follow(&now).unwrap();
    assert_eq!((w.index(), w.name.as_str()), (Some(1), "Finished"));
    assert!(w.act(&mut now, ColumnAct::Apply));
    assert_eq!(now.columns.iter().map(|c| (c.name.as_str(), c.limit)).collect::<Vec<_>>(), [("C", None), ("Finished", Some(6)), ("B", None)]);
    // Gone: another column that has its name now isn't taken for it.
    let gone = read(&with(&newer, |c| drop(c.remove(1))));
    assert_eq!(same_column(&old, &gone, 2), None);
    ColumnEditor::open(&old, 2).follow(&gone).unwrap_err();
    // A new column of the same name is: both made it, and the merge made one of the two.
    let again = read(&with(&base, |c| c[2] = column(31, "C", &[])));
    assert_eq!(same_column(&old, &again, 2), Some(2));
}

/// Undo on "Changes saved" of a new card takes it off, unless somebody has worked on it since.
#[test]
fn undo_of_a_new_card_leaves_it_when_somebody_worked_on_it() {
    let b = read(&three());
    let after: Card = b.columns[1].cards[0].clone();
    let undo = || CardUndo { uid: 1, before: None, after: after.clone() };
    let mut touched = b.clone();
    touched.columns[1].cards[0].description = "theirs".into();
    assert!(!kanban_save::undo_card(&mut touched, undo()));
    assert_eq!(touched.columns[1].cards[0].description, "theirs");
    let mut alone = b.clone();
    assert!(kanban_save::undo_card(&mut alone, undo()));
    assert!(alone.columns[1].cards.is_empty());
}

/// Two things done to one column before a save went through, and that save was refused: both count.
#[test]
fn two_actions_on_one_column_in_one_unsaved_stretch() {
    let base = three();
    // They changed something else; or put a card in the very column.
    let elsewhere = with(&base, |c| c[2]["limit"] = json!(2));
    let in_a = with(&base, |c| c[0]["cards"] = json!([card(7, "theirs")]));
    let renamed_and_moved = with(&base, |c| {
        c[0]["name"] = json!("X");
        c.swap(0, 1);
    });
    assert_eq!(merged(&base, &renamed_and_moved, &elsewhere).0, ["12 B: one", "11 X:", "13 C:"]);
    assert_eq!(merged(&base, &renamed_and_moved, &in_a).0, ["12 B: one", "11 X: theirs", "13 C:"]);
    let added_and_moved = with(&base, |c| c.insert(2, column(21, "N", &[])));
    assert_eq!(merged(&base, &added_and_moved, &elsewhere).0, ["11 A:", "12 B: one", "21 N:", "13 C:"]);
}

/// A card binned from a column that has another name now goes back to that column.
#[test]
fn a_card_from_the_bin_finds_its_column_under_another_name() {
    let mut b = with(&three(), |c| {
        c[0]["name"] = json!("B");
        c[1]["name"] = json!("Busy");
    });
    let mut binned = card(5, "back");
    binned["from"] = json!("B");
    binned["from_column"] = json!(12);
    b["bin"] = json!([binned]);
    let mut b = read(&b);
    super::kanban_bin::restore_from_bin(&mut b, 0);
    assert_eq!(b.columns[1].cards.last().map(|c| c.title.as_str()), Some("back"));
    assert!(!serde_json::to_string(&b).unwrap().contains("from_column"), "it is not in the Bin any more");
}

/// A board from before ids, read by two pages, one of which saves first (now the file has the ids): nobody's
/// column looks changed or new. The window says whose name it was when both typed one.
#[test]
fn two_pages_give_an_old_board_the_same_ids() {
    let old = with(&three(), |c| c.iter_mut().for_each(|c| drop(c.as_object_mut().unwrap().remove("uid"))));
    let page = |v: &Value| Board::from_file(&serde_json::to_vec(v).unwrap()).unwrap();
    let base = page(&old);
    let (mut mine, mut theirs) = (page(&old), page(&old));
    assert!(mine.columns.iter().all(|c| c.uid != 0));
    mine.columns.remove(2);
    mine.columns[0].name = "Mine".into();
    theirs.columns[1].name = "Theirs".into();
    let m = merge(&base, &mine, &page(&serde_json::to_value(&theirs).unwrap()));
    assert_eq!(m.board.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Mine", "Theirs"]);
    assert!(m.notes.is_empty(), "{:?}", m.notes);

    let mut w = ColumnEditor::open(&base, 1);
    w.name = "Typed".into();
    let said = w.follow(&theirs).unwrap().unwrap();
    assert!(said.contains("\u{201c}Theirs\u{201d}") && w.name == "Typed", "{said}");
    assert_eq!(w.follow(&theirs), Ok(None), "said once");
}

/// A board as every page reads it.
fn opened(columns: &[Value]) -> Board {
    let board = json!({"columns": columns, "numbering": false, "last_number": 0, "archive": []});
    Board::from_file(&serde_json::to_vec(&board).unwrap()).unwrap()
}

fn said(uid: u64, description: &str) -> Value {
    json!({"uid": uid, "title": "Buy", "number": null, "description": description, "label": "", "due": "", "checklist": []})
}

/// The first save of a new card arrived, its answer got lost, and I typed on.
#[test]
fn lost_answer_new_card_keeps_later_typing() {
    let base = opened(&[column(11, "A", &[])]);
    let landed = opened(&[column(11, "A", &[said(5, "first")])]);
    let mine = opened(&[column(11, "A", &[said(5, "first and much more")])]);
    let m = merge(&base, &mine, &landed);
    assert!(serde_json::to_string(&m.board).unwrap().contains("much more"), "later typing dropped; notes {:?} conflicts {:?}", m.notes, m.conflicts);
}

/// The same with a column renamed twice: the server's board is my own save, with its dates on it, so the
/// second name is a change to that. With somebody else's work in it too it is not.
#[test]
fn lost_answer_second_rename_is_kept() {
    let base = opened(&[column(11, "A", &[card(1, "one")])]);
    let sent = opened(&[column(11, "Busy", &[card(1, "one, better")])]);
    let mine = opened(&[column(11, "Busier", &[card(1, "one, better")])]);
    let mut stamped = card(1, "one, better");
    stamped["changed"] = json!({"at": "2026-12-25T10:00:00Z", "by": "ada", "by_id": "x"});
    let landed = opened(&[column(11, "Busy", &[stamped])]);
    let mut lost = kanban_save::Unanswered::default();
    lost.sent(&sent);
    let m = merge(&lost.base(base.clone(), &landed), &mine, &landed);
    assert_eq!((m.board.columns[0].name.as_str(), m.notes), ("Busier", vec![]));
    let mut more = landed;
    more.columns[0].limit = Some(3);
    assert_eq!(lost.base(base.clone(), &more).columns[0].name, "A");
    lost.clear();
    assert_eq!(lost.base(base, &sent).columns[0].name, "A", "answered since");
}

/// Both take one card out of the Bin; I also write on it.
#[test]
fn restored_by_both_keeps_my_typing() {
    let mut base = opened(&[column(11, "A", &[])]);
    base.bin = vec![serde_json::from_value(said(5, "first")).unwrap()];
    let theirs = opened(&[column(11, "A", &[said(5, "first")])]);
    let mine = opened(&[column(11, "A", &[said(5, "first and much more")])]);
    let m = merge(&base, &mine, &theirs);
    assert!(serde_json::to_string(&m.board).unwrap().contains("much more"), "typing dropped; notes {:?}", m.notes);
    assert!(m.conflicts.is_empty(), "only I changed it");
}

/// Its settings are open on a column both made: the window goes along to the one that stays.
#[test]
fn column_window_open_on_a_column_both_made() {
    let base = opened(&[column(11, "A", &[])]);
    let mine = opened(&[column(11, "A", &[]), column(21, "X", &[])]);
    let theirs = opened(&[column(11, "A", &[]), column(22, "X", &[])]);
    let mut w = ColumnEditor::open(&mine, 1);
    w.limit = 7;
    let m = merge(&base, &mine, &theirs);
    assert_eq!(w.follow(&m.board), Ok(None));
}
