//! Card 682: undo after somebody moved rows, columns or cells. It puts back only cells that are still the ones its
//! person changed; otherwise it says why not, and nothing in the file changes.
use super::*;

const MOVED: &str = "Can't undo: rows, columns or cells have moved since, so this could change the wrong ones. Undo again to skip this change.";
const REDO_MOVED: &str = "Can't redo: rows, columns or cells have moved since, so this could change the wrong ones. Redo again to skip this change.";

struct Two {
    app: Shared,
    file: String,
    ada: Tab,
    ben: Tab,
}

#[derive(Clone, Copy, PartialEq)]
enum Who {
    Ada,
    Ben,
}
use Who::{Ada, Ben};

impl Two {
    /// A list whose column B holds x in B3 and B4, typed by Ben.
    fn new() -> Two {
        let (app, file, _) = app_named(false, "t.csv");
        let (ada, ben) = (join(&app, &file, "a"), join(&app, &file, "b"));
        let mut two = Two { app, file, ada, ben };
        two.types(Ben, "B3", "x");
        two.types(Ben, "B4", "x");
        two
    }

    /// Does it; both tabs have heard of it afterwards.
    fn does(&mut self, who: Who, id: &str, p: serde_json::Value) {
        let (me, other) = if who == Ada { (&mut self.ada, &mut self.ben) } else { (&mut self.ben, &mut self.ada) };
        assert_eq!(does(&self.app, &self.file, me, id, p), None, "{id}");
        hears(other, me.seq);
    }

    /// Ben does `ids` one after the other, and it goes in as the finished state of the last one: his tab and the server
    /// didn't come to the same by the command.
    fn ben_sends(&mut self, all: &[Did]) {
        let first = self.ben.session.active().unwrap().wb.clone();
        for (id, p) in all {
            self.ben.session.execute(id, p.clone()).unwrap();
        }
        let last = self.ben.session.active().unwrap().wb.clone();
        self.ben_sent(all[all.len() - 1].0, &first, &last);
    }

    fn ben_sent(&mut self, id: &str, first: &gridcraft_engine::model::Workbook, last: &gridcraft_engine::model::Workbook) {
        self.ben.session.sync_log = Some(Vec::new());
        self.ben.cseq += 1;
        let (cseq, base) = (self.ben.cseq, self.ben.seq);
        let change = sync::state_change(id, first, last);
        says(&self.app, &self.file, &self.ben, &ToServer::Change { cseq, base, made: Some(base), change });
        hears(&mut self.ben, base + 1);
        hears(&mut self.ada, base + 1);
    }

    fn types(&mut self, who: Who, cell: &str, text: &str) {
        self.does(who, "cell.set", json!({"cell": cell, "input": text}));
    }

    fn press(&mut self, who: Who, redo: bool) -> Option<String> {
        let (me, other) = if who == Ada { (&mut self.ada, &mut self.ben) } else { (&mut self.ben, &mut self.ada) };
        press(&self.app, &self.file, me, redo);
        let why = answer(me);
        hears(other, me.seq);
        why
    }

    fn undo(&mut self, who: Who) -> Option<String> {
        self.press(who, false)
    }

    fn at(&self, cells: &str) -> String {
        cells.split(' ').map(|c| at(&self.app, &self.file, c)).collect::<Vec<_>>().join("|")
    }

    /// Everything on the first sheet.
    fn all(&self) -> Vec<(String, String)> {
        let wb = self.app.rooms.live_workbook(&self.file).unwrap();
        let mut all: Vec<_> = wb.sheets[0].cells.iter().map(|(c, v)| (c.a1(), format!("{:?} {:?}", v.value, v.formula))).collect();
        all.sort();
        all
    }

    /// Ada's undo is refused with `why`, and nothing changed.
    fn refused(&mut self, why: &str, what: &str) {
        let before = self.all();
        let said = self.undo(Ada);
        assert_eq!(self.all(), before, "{what}: cells changed");
        assert_eq!(said.as_deref(), Some(why), "{what}");
    }
}

fn hears(t: &mut Tab, seq: u64) {
    while t.seq < seq {
        if let ToClient::Applied { seq, client, change, .. } = next(t) {
            if client != t.name {
                sync::apply(&mut t.session, &change).unwrap();
            }
            t.seq = seq;
        }
    }
}

type Did = (&'static str, serde_json::Value);

/// Every way in which Ben's x comes to stand where Ada put hers.
#[test]
fn undo_never_takes_a_colleagues_cell_that_moved_there() {
    let ways: [(&str, Vec<Did>); 5] = [
        ("a row above", vec![("home.insertRows", json!({"rows": "2:2"}))]),
        ("three rows above, one deleted", vec![("home.insertRows", json!({"rows": "1:3"})), ("home.deleteRows", json!({"rows": "1:1"}))]),
        ("cells above", vec![("home.insertCells", json!({"range": "B2", "shift": "down"}))]),
        ("cut and pasted", vec![("edit.cut", json!({"range": "B3:B5"})), ("edit.paste", json!({"at": "B4"}))]),
        ("rows moved", vec![("sheet.moveRows", json!({"rows": "5:5", "before": 2}))]),
    ];
    for (what, did) in ways {
        let mut two = Two::new();
        two.types(Ada, "D1", "early");
        two.types(Ada, "B5", "x");
        for (id, p) in did {
            if id == "edit.cut" {
                two.ben.session.execute(id, p).unwrap();
                two.ben.session.sync_log = Some(Vec::new());
            } else {
                two.does(Ben, id, p);
            }
        }
        two.refused(MOVED, what);
    }
}

#[test]
fn undo_of_an_emptied_or_a_deleted_cell_never_fills_another() {
    let mut two = Two::new();
    two.does(Ada, "edit.clearContents", json!({"range": "B4"}));
    two.does(Ben, "home.insertRows", json!({"rows": "4:4"}));
    two.refused(MOVED, "emptied, then a row above");

    let mut two = Two::new();
    two.types(Ada, "B2", "x");
    two.does(Ben, "home.deleteRows", json!({"rows": "2:2"}));
    two.refused(MOVED, "its row deleted, the next one came up");
}

#[test]
fn redo_never_fills_another_cell_either() {
    let mut two = Two::new();
    two.types(Ada, "B5", "x");
    assert_eq!(two.undo(Ada), None);
    two.does(Ben, "home.insertRows", json!({"rows": "5:5"}));
    let before = two.all();
    let said = two.press(Ada, true);
    assert_eq!(two.all(), before);
    assert_eq!(said.as_deref(), Some(REDO_MOVED));
}

/// The first refusal keeps the step; pressed again at once, the undo goes on to the step before it.
#[test]
fn a_refused_step_does_not_hold_up_the_one_before() {
    let mut two = Two::new();
    two.types(Ada, "A1", "early");
    two.types(Ada, "B5", "x");
    two.does(Ben, "home.insertRows", json!({"rows": "3:3"}));
    two.refused(MOVED, "first");
    assert_eq!(two.undo(Ada), None);
    assert_eq!(two.at("A1 B4 B5 B6"), "a|x|x|x");
    assert_eq!(two.undo(Ada).as_deref(), Some(sync::NOTHING_TO_UNDO));
}

/// Two steps that can't be undone: each is said before it goes.
#[test]
fn every_refused_step_is_said_once_before_it_goes() {
    let mut two = Two::new();
    two.types(Ada, "A1", "early");
    two.types(Ada, "B5", "x");
    two.types(Ada, "B6", "x");
    two.does(Ben, "home.insertRows", json!({"rows": "3:3"}));
    two.refused(MOVED, "B6");
    two.refused(MOVED, "B5");
    assert_eq!(two.undo(Ada), None);
    assert_eq!(two.at("A1"), "a");
}

/// Ada's rows, deleted with Ben's typing after it: once he has taken that back, she can have them again.
#[test]
fn a_refused_step_can_be_undone_when_the_reason_is_gone() {
    let mut two = Two::new();
    two.types(Ada, "D1", "early");
    two.does(Ada, "home.deleteRows", json!({"rows": "2:3"}));
    two.types(Ben, "D2", "ben");
    let why = two.undo(Ada);
    assert!(why.is_some_and(|w| w.starts_with("Can't undo")));
    assert_eq!(two.undo(Ben), None);
    assert_eq!(two.undo(Ada), None);
    assert_eq!(two.at("A2 B2 B3 B4 D1 D2"), "1|2|x|x|early|");
}

/// Not straight after it: she did something else in between, so the next refusal is a first one again.
#[test]
fn a_refused_step_goes_only_at_a_press_straight_after() {
    let mut two = Two::new();
    two.types(Ada, "A1", "early");
    two.types(Ada, "B5", "x");
    two.does(Ben, "home.insertRows", json!({"rows": "3:3"}));
    two.refused(MOVED, "first");
    two.types(Ada, "D1", "more");
    assert_eq!(two.undo(Ada), None);
    two.refused(MOVED, "after typing");
    assert_eq!(two.press(Ada, true), None);
    assert_eq!(two.at("A1 D1"), "early|more");
    assert_eq!(two.undo(Ada), None);
    two.refused(MOVED, "after a redo");
    assert_eq!(two.at("A1"), "early");
}

/// The same for a redo.
#[test]
fn a_refused_redo_stays_for_one_press_too() {
    let mut two = Two::new();
    two.types(Ada, "B5", "x");
    two.types(Ada, "A1", "late");
    for _ in 0..2 {
        assert_eq!(two.undo(Ada), None);
    }
    two.does(Ben, "home.insertRows", json!({"rows": "4:4"}));
    assert_eq!(two.press(Ada, true).as_deref(), Some(REDO_MOVED));
    assert_eq!(two.undo(Ben), None);
    assert_eq!(two.press(Ada, true), None);
    assert_eq!(two.at("B3 B4 B5"), "x|x|x");
    assert_eq!(two.undo(Ada), None);
    two.does(Ben, "home.insertRows", json!({"rows": "4:4"}));
    assert_eq!(two.press(Ada, true).as_deref(), Some(REDO_MOVED));
    assert_eq!(two.press(Ada, true), None);
    assert_eq!(two.at("A1 B4 B5 B6"), "late||x|");
}

/// Sent as a finished state there is no log of what moved. Column B is full, so no cell of it was left empty.
#[test]
fn rows_moved_by_a_finished_state_count() {
    let ways: [(&str, serde_json::Value); 4] = [
        ("sheet.moveRows", json!({"rows": "5:5", "before": 2})),
        ("home.insertRows", json!({"rows": "4:4"})),
        ("home.deleteRows", json!({"rows": "1:1"})),
        ("data.sort", json!({"range": "A3:B6", "header": false, "keys": [{"column": "A", "order": "desc"}]})),
    ];
    for (id, p) in ways {
        let mut two = Two::new();
        for (row, name) in ["one", "two", "three", "four"].iter().enumerate() {
            two.types(Ben, &format!("A{}", row + 3), name);
        }
        two.types(Ben, "B6", "x");
        two.types(Ada, "B5", "x");
        two.ben_sends(&[(id, p)]);
        two.refused(MOVED, id);
    }
}

/// Sorted by a column of RAND(), which is a shuffle, Ada's tick is in another row; one stands in hers again.
#[test]
fn a_shuffle_counts() {
    let mut two = Two::new();
    for row in 1..=6 {
        two.types(Ben, &format!("A{row}"), &format!("name {row}"));
        two.types(Ben, &format!("B{row}"), if row % 2 == 0 { "TRUE" } else { "FALSE" });
        two.types(Ben, &format!("C{row}"), "=RAND()");
    }
    two.types(Ada, "B5", "TRUE");
    let sort = ("data.sort", json!({"range": "A1:C6", "header": false, "keys": [{"column": "C", "order": "asc"}]}));
    // As often as it takes in a copy, then the same from the start.
    let shuffled = |wb: &gridcraft_engine::model::Workbook| {
        let at = |c: &str| wb.sheets[0].value(gridcraft_engine::core::CellRef::parse(c).unwrap()).to_text().unwrap();
        at("A5") != "name 5" && at("B5") == "TRUE"
    };
    let first = two.ben.session.active().unwrap().wb.clone();
    let mut tries = 0;
    while !shuffled(&two.ben.session.active().unwrap().wb) {
        two.ben.session.execute(sort.0, sort.1.clone()).unwrap();
        tries += 1;
        assert!(tries < 500, "never shuffled");
    }
    let last = two.ben.session.active().unwrap().wb.clone();
    two.ben_sent(sort.0, &first, &last);
    two.refused(MOVED, "shuffled");
}

/// Cells merged or split somewhere else leave hers where it is.
#[test]
fn a_merge_counts_only_for_the_cells_it_covers() {
    for (range, covers) in [("D7:E8", false), ("C5:D5", false), ("A4:B5", true)] {
        for split in [false, true] {
            let mut two = Two::new();
            if split {
                two.does(Ben, "home.mergeCells", json!({"range": range}));
            }
            // A cell under a merge has no place of its own: she types in the first one.
            let (cell, held) = if covers { ("A4", "") } else { ("B5", "") };
            two.types(Ada, cell, "x");
            two.does(Ben, if split { "home.unmergeCells" } else { "home.mergeCells" }, json!({"range": range}));
            if covers {
                two.refused(MOVED, range);
            } else {
                assert_eq!(two.undo(Ada), None, "{range} {split}");
                assert_eq!(two.at(cell), held, "{range} {split}");
            }
        }
    }
}

/// What didn't move her cell is no reason to refuse.
#[test]
fn undo_still_works_when_her_cell_did_not_move() {
    let others: [(&str, Vec<Did>); 8] = [
        ("a row below", vec![("home.insertRows", json!({"rows": "6:6"}))]),
        ("a column to the right", vec![("home.insertColumns", json!({"cols": "C"}))]),
        ("a new sheet", vec![("home.insertSheet", json!({"name": "Two"}))]),
        ("AutoSum", vec![("formulas.autoSum", json!({"range": "A3"}))]),
        ("a name", vec![("formulas.defineName", json!({"name": "Total", "refersTo": "=A1"}))]),
        ("a row on another sheet", vec![("home.insertSheet", json!({"name": "Two"})), ("home.insertRows", json!({"rows": "1:1", "sheet": "Two"}))]),
        ("cut and pasted elsewhere", vec![("edit.cut", json!({"range": "D8"})), ("edit.paste", json!({"at": "D9"}))]),
        ("a sort of other columns", vec![("data.sort", json!({"range": "D7:D9", "header": false, "keys": [{"column": "D", "order": "desc"}]}))]),
    ];
    for (what, did) in others {
        let mut two = Two::new();
        for (cell, text) in [("D7", "1"), ("D8", "3"), ("D9", "2")] {
            two.types(Ben, cell, text);
        }
        two.types(Ada, "B5", "x");
        for (id, p) in did {
            if id == "edit.cut" {
                two.ben.session.execute(id, p).unwrap();
                two.ben.session.sync_log = Some(Vec::new());
            } else {
                two.does(Ben, id, p);
            }
        }
        assert_eq!(two.undo(Ada), None, "{what}");
        assert_eq!(two.at("B3 B4 B5"), "x|x|", "{what}");
        assert_eq!(two.press(Ada, true), None, "{what}");
        assert_eq!(two.at("B3 B4 B5"), "x|x|x", "{what}");
    }
}

/// Cut from beside her cell, or from above it: what stands there belongs elsewhere now.
#[test]
fn a_cut_beside_her_cell_is_a_move() {
    for from in ["D5", "B3"] {
        let mut two = Two::new();
        two.types(Ben, "D5", "1");
        two.types(Ada, "B5", "x");
        two.ben.session.execute("edit.cut", json!({"range": from})).unwrap();
        two.ben.session.sync_log = Some(Vec::new());
        two.does(Ben, "edit.paste", json!({"at": "D9"}));
        two.refused(MOVED, from);
    }
}

/// Moved there and back: her own row, undone first; and Ben's, which he undid.
#[test]
fn a_move_that_was_undone_does_not_count() {
    for mover in [Ada, Ben] {
        for between in [false, true] {
            let mut two = Two::new();
            two.types(Ada, "B5", "x");
            two.does(mover, "home.insertRows", json!({"rows": "2:2"}));
            if between {
                // In a row and a column that the new row didn't touch.
                two.types(if mover == Ada { Ben } else { Ada }, "D1", "between");
            }
            assert_eq!(two.undo(mover), None);
            if between && mover == Ben {
                assert_eq!(two.undo(Ada), None);
                assert_eq!(two.at("D1"), "");
            }
            assert_eq!(two.at("B3 B4 B5 B6"), "x|x|x|");
            assert_eq!(two.undo(Ada), None);
            assert_eq!(two.at("B3 B4 B5 B6"), "x|x||");
        }
    }
}

/// The plan's second way in: her AutoSum moved nothing, so undoing it by address doesn't either.
#[test]
fn undoing_a_sum_does_not_hold_up_the_step_before() {
    let mut two = Two::new();
    two.types(Ada, "A3", "4");
    two.does(Ada, "formulas.autoSum", json!({"range": "A4"}));
    two.types(Ben, "D1", "ben");
    assert_eq!(two.undo(Ada), None);
    assert_eq!(two.undo(Ada), None);
    assert_eq!(two.at("A3 A4 D1"), "||ben");
}

/// She moved them herself, and somebody typed beside a row as it stood then: it would end beside another row.
#[test]
fn undoing_a_sort_or_a_row_leaves_no_note_beside_the_wrong_row() {
    let hers: [(&str, serde_json::Value); 2] = [
        ("data.sort", json!({"range": "D7:D9", "header": false, "keys": [{"column": "D", "order": "desc"}]})),
        ("home.insertRows", json!({"rows": "7:7"})),
    ];
    for (id, p) in hers {
        let mut two = Two::new();
        for (cell, text) in [("D7", "1"), ("D8", "3"), ("D9", "2")] {
            two.types(Ben, cell, text);
        }
        two.does(Ada, id, p.clone());
        two.types(Ben, "E8", "note");
        two.refused(MOVED, id);

        // Far from it there is nothing against it.
        let mut two = Two::new();
        for (cell, text) in [("D7", "1"), ("D8", "3"), ("D9", "2")] {
            two.types(Ben, cell, text);
        }
        two.does(Ada, id, p);
        two.types(Ben, "E1", "note");
        assert_eq!(two.undo(Ada), None, "{id}");
        assert_eq!(two.at("D7 D8 D9 E1"), "1|3|2|note", "{id}");
    }
}

/// The same words in her cell, but written there by Ben: they are his.
#[test]
fn what_a_colleague_wrote_again_is_theirs() {
    let mut two = Two::new();
    two.types(Ada, "B5", "x");
    two.types(Ben, "B5", "");
    two.types(Ben, "B5", "x");
    two.refused(sync::UNDO_CHANGED, "written again");
}
