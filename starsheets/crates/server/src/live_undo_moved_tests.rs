//! Card 682: undo after somebody moved rows, columns or cells. It puts back only cells that are still the ones its
//! person changed; otherwise it says why not, and nothing in the file changes.
use super::*;

const MOVED: &str = "Can't undo: rows, columns or cells have moved since, so this could change the wrong ones.";
const REDO_MOVED: &str = "Can't redo: rows, columns or cells have moved since, so this could change the wrong ones.";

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

/// A refusal is said once; the next undo reaches the step before it.
#[test]
fn a_refused_step_does_not_hold_up_the_one_before() {
    let mut two = Two::new();
    two.types(Ada, "A1", "early");
    two.types(Ada, "B5", "x");
    two.does(Ben, "home.insertRows", json!({"rows": "3:3"}));
    two.refused(MOVED, "first");
    assert_eq!(two.undo(Ada), None);
    assert_eq!(two.at("A1 B4 B5 B6"), "a|x|x|x");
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
