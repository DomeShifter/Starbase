//! Card 706: a person's place in the sheet is a place in the table, not an address. When somebody
//! else puts rows or columns in, takes them out or moves them, what is typed next is still in the row
//! and column the person was in: with a cell open and without. Where only the sheet before and after are
//! known (a lost connection, a sort) nothing moves, and the bar says to look first unless it is certain that
//! nothing moved there. In these tests Ben changes the
//! sheet and Ada types on; rows and columns are found by their names.
use super::*;
use egui::Key;

/// How Ada hears of what Ben did.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hears {
    Live,
    /// Her connection was away meanwhile.
    Reconnect,
    /// The server sends the whole file.
    Reset,
}
use Hears::{Live, Reconnect, Reset};

impl Room {
    fn ben(&mut self, ops: &[(&str, Json)], hears: Hears) {
        for (id, p) in ops {
            for change in self.ben_does(id, p.clone()) {
                if hears == Live {
                    self.hears(&change);
                }
            }
        }
        match hears {
            Live => {}
            Reconnect => self.joins_again(),
            Reset => {
                let whole = copy(&self.server);
                self.gets(None, |q, s, seq| q.reset(s, seq, whole));
                self.frame();
            }
        }
    }

    fn key(&mut self, key: Key) {
        self.ada.key_press(key);
        self.ada.run_steps(3);
    }

    /// Ada types `text` in the selected cell and presses `key`.
    fn fills(&mut self, text: &str, key: Key) {
        self.keys(text);
        let at = self.at();
        self.key(key);
        assert!(self.ada.state().editor.is_none(), "{text}: entered");
        let (app, hers) = (self.ada.state(), cells(&wb(&self.ada.state().session)));
        assert_eq!(hers.get(&at).map(String::as_str), Some(text), "{at:?} on her screen");
        self.sends_and_hears();
    }

    /// What she did goes out, and the server answers before anything else comes.
    fn sends_and_hears(&mut self) {
        let steps = self.ada.state_mut().session.sync_log.replace(Vec::new()).unwrap();
        for st in steps {
            for m in self.q.step(&mut self.ada.state_mut().session, (st, self.seq), true).send {
                self.ada_is_answered(&m);
            }
        }
    }

    /// The file and her screen are `want`, and nothing else.
    fn is(&self, want: &BTreeMap<(String, String), String>, what: &str) {
        assert_eq!(&cells(&wb(&self.server)), want, "{what}: the file");
        assert_eq!(&cells(&wb(&self.ada.state().session)), want, "{what}: her screen");
    }

    /// Where row `row` and column `head` are in the file.
    fn key_of(&self, row: &str, head: &str) -> (String, String) {
        let (sheet, at) = place(&wb(&self.server), row, head).unwrap_or_else(|| panic!("{row} {head}"));
        (sheet, at.a1())
    }

    fn selected(&self) -> String {
        self.ada.state().session.active().unwrap().selection.a1()
    }
}

/// Ada is in the price of r4, Ben does `ops`. `open`: she was typing there, so `key` comes first. What
/// she types next, "v2", is in `next` when a cell was open and in `here` when none was.
struct Case {
    setup: Vec<(&'static str, Json)>,
    ops: Vec<(&'static str, Json)>,
    key: Key,
    next: (&'static str, &'static str),
    here: (&'static str, &'static str),
    /// What the open cell does.
    end: End,
}

fn goes_on(what: &str, c: &Case, hears: &[Hears]) {
    for &hears in hears {
        for open in [false, true] {
            let what = format!("{what}, {hears:?}, open {open}");
            let mut room = Room::new(&c.setup);
            if open {
                room.ada_types("r4", Value);
            } else {
                room.click(CellRef { row: 4, col: if c.setup.iter().any(|(id, _)| *id == "home.insertColumns") { 2 } else { 1 } });
            }
            room.ben(&c.ops, hears);
            assert_eq!(room.lost, c.here != HERE, "{what}: a word half composed is dropped only when the cell is another one");
            let mut want = cells(&wb(&room.server));
            if open {
                room.key(c.key);
                room.sends();
                if c.end == Enters {
                    want.insert(room.key_of("r4", "Price"), "hers".into());
                }
            }
            let (row, head) = if open { c.next } else { c.here };
            want.insert(room.key_of(row, head), "v2".into());
            room.fills("v2", Key::Enter);
            room.is(&want, &what);
            // Her row or column was taken out.
            let taken = (c.here != HERE).then(|| TAKEN.to_string());
            let bar = match open {
                true if c.end == Parks => taken.into_iter().chain([moved("hers")]).collect(),
                _ => taken.into_iter().collect::<Vec<_>>(),
            };
            assert_eq!((room.ada.state().message.as_ref(), crate::arrived::texts()), (None, bar), "{what}: what she is told");
        }
    }
}

macro_rules! goes_on {
    ($(fn $name:ident, $setup:expr, $ops:expr, $key:ident, $next:expr, $here:expr, $end:expr, $hears:expr;)*) => {$(
        #[test]
        fn $name() {
            let case = Case { setup: $setup.to_vec(), ops: $ops.to_vec(), key: Key::$key, next: $next, here: $here, end: $end };
            goes_on(stringify!($name), &case, &$hears);
        }
    )*};
}

const NONE: [(&str, Json); 0] = [];
const HERE: (&str, &str) = ("r4", "Price");
const BELOW: (&str, &str) = ("r5", "Price");
const RIGHT: (&str, &str) = ("r4", "Qty");

goes_on! {
    fn a_row_above, NONE, [("home.insertRows", rows("2:2"))], Enter, BELOW, HERE, Parks, [Live];
    fn three_rows_above, NONE, [("home.insertRows", rows("2:4"))], Enter, BELOW, HERE, Parks, [Live];
    fn a_row_right_above_hers, NONE, [("home.insertRows", rows("5:5"))], Enter, BELOW, HERE, Parks, [Live];
    fn a_row_above_taken_out, NONE, [("home.deleteRows", rows("2:2"))], Enter, BELOW, HERE, Parks, [Live];
    fn a_row_above_and_a_filled_one, NONE, [("home.insertRows", rows("2:2")), ("cell.set", json!({"cell": "A2", "input": "ben"}))], Enter, BELOW, HERE, Parks, [Live];
    fn a_row_above_by_tab, NONE, [("home.insertRows", rows("2:2"))], Tab, RIGHT, HERE, Parks, [Live];
    fn cells_above, NONE, [("home.insertCells", json!({"range": "A2:E2", "shift": "down"}))], Enter, BELOW, HERE, Parks, [Live];
    fn a_column_left_by_tab, NONE, [("home.insertColumns", cols("A:A"))], Tab, RIGHT, HERE, Parks, [Live];
    fn a_column_left_by_enter, NONE, [("home.insertColumns", cols("A:A"))], Enter, BELOW, HERE, Parks, [Live];
    fn a_column_left_taken_out, [("home.insertColumns", cols("A:A"))], [("home.deleteColumns", cols("A:A"))], Tab, RIGHT, HERE, Parks, [Live];
    // The line that took its place is the next one already.
    fn her_row_taken_out, NONE, [("home.deleteRows", rows("5:5"))], Enter, BELOW, BELOW, Parks, [Live];
    fn her_row_taken_out_by_tab, NONE, [("home.deleteRows", rows("5:5"))], Tab, ("r5", "Qty"), BELOW, Parks, [Live];
    fn her_row_and_the_next_taken_out, NONE, [("home.deleteRows", rows("5:5")), ("home.deleteRows", rows("5:5"))], Enter, ("r6", "Price"), ("r6", "Price"), Parks, [Live];
    fn her_row_taken_out_and_one_put_in_above, NONE, [("home.deleteRows", rows("5:5")), ("home.insertRows", rows("2:2"))], Enter, BELOW, BELOW, Parks, [Live];
    fn her_column_taken_out, NONE, [("home.deleteColumns", cols("B:B"))], Tab, RIGHT, RIGHT, Parks, [Live];
    // A whole row goes with her in it; a cell of it, or its filled part, goes without her.
    fn her_row_moved, NONE, [("sheet.moveRows", json!({"rows": "5:5", "before": 14}))], Tab, RIGHT, HERE, Parks, [Live];
    fn a_row_moved_above_hers, NONE, [("sheet.moveRows", json!({"rows": "8:8", "before": 2}))], Enter, BELOW, HERE, Parks, [Live];
    // Her sheet has another number: the cell itself is where it was.
    fn her_sheet_moved, two(), [("sheet.move", json!({"sheet": 0, "to": 1}))], Enter, BELOW, HERE, Enters, [Live, Reconnect, Reset];
    fn a_sheet_before_hers, NONE, [("home.insertSheet", json!({"name": "Two"})), ("sheet.move", json!({"sheet": 1, "to": 0}))], Enter, BELOW, HERE, Enters, [Live, Reconnect, Reset];
    fn her_sheet_moved_and_a_row_above, two(), [("sheet.move", json!({"sheet": 0, "to": 1})), ("home.insertRows", rows("2:2"))], Enter, BELOW, HERE, Parks, [Live];
    fn nothing_moved, NONE, [("cell.set", json!({"cell": "D15", "input": "ben"})), ("home.insertRows", rows("12:12"))], Enter, BELOW, HERE, Enters, [Live, Reconnect, Reset];
    fn ben_types_in_hers, NONE, [("cell.set", json!({"cell": "B5", "input": "ben"}))], Enter, BELOW, HERE, Enters, [Live, Reconnect, Reset];
    // Her row still holds what it held.
    fn a_value_beside_hers, NONE, [("cell.set", json!({"cell": "F5", "input": "ben"}))], Enter, BELOW, HERE, Enters, [Live, Reconnect, Reset];
}

/// Shift+Enter from a row that was taken out goes to the one above it.
#[test]
fn back_up_from_a_row_taken_out() {
    let mut room = Room::new(&[]);
    room.ada_types("r4", Value);
    room.ben(&[("home.deleteRows", rows("5:5"))], Live);
    let mut want = cells(&wb(&room.server));
    want.insert(room.key_of("r3", "Price"), "v2".into());
    room.ada.key_press_modifiers(egui::Modifiers::SHIFT, Key::Enter);
    room.ada.run_steps(3);
    room.fills("v2", Key::Enter);
    room.is(&want, "one up");
}

/// Changes the file back to `before` and returns that as the server sends it: a finished state.
fn taken_back(room: &mut Room, before: &Workbook) -> Change {
    let change = Change::State { patch: sync::make_patch(&wb(&room.server), before) };
    sync::apply(&mut room.server, &change).unwrap();
    room.seq += 1;
    change
}

/// Ben's Undo from a server that doesn't say yet what it did.
#[test]
fn ben_takes_a_row_back_and_nobody_says_so() {
    for open in [false, true] {
        let mut room = Room::new(&[]);
        let before = wb(&room.server);
        room.ben(&[("home.insertRows", rows("2:2"))], Live);
        room.click(CellRef { row: 5, col: 1 });
        if open {
            room.keys("hers");
        }
        let change = taken_back(&mut room, &before);
        room.hears(&change);
        let mut said = vec![LOOK.to_string()];
        if open {
            room.key(Key::Enter);
            room.sends();
            said.push(moved("hers"));
        }
        room.is(&cells(&before), &format!("open {open}"));
        assert_eq!((room.at().1.as_str(), crate::arrived::texts()), (if open { "B7" } else { "B6" }, said), "open {open}");
    }
}

impl Room {
    /// The file and the messages that the real server sent (its test `undo_answers_are_the_ones_the_page_is_tested_with`
    /// keeps them true); Ada is the connection "ada".
    fn recorded(what: &str) -> (Room, Vec<Json>) {
        let all: Json = serde_json::from_str(include_str!("../../crates/sync/src/undo_answers.json")).unwrap();
        let mut server = session();
        let start = serde_json::value::to_raw_value(&all["start"]).unwrap();
        sync::set_workbook(&mut server, sync::workbook_from_json(&start, None).unwrap());
        (Room::with(server), all["said"][what].as_array().unwrap_or_else(|| panic!("{what}")).clone())
    }

    /// live.rs: `Applied` as it came over the line.
    fn is_sent(&mut self, message: &Json) {
        let sync::ToClient::Applied { client, cseq, change, undo, .. } = serde_json::from_str(message.as_str().unwrap()).unwrap() else {
            panic!("{message}")
        };
        sync::apply(&mut self.server, &change).unwrap();
        self.seq += 1;
        self.gets(Some(&change), |q, s, seq| q.applied(s, seq, client == "ada", cseq, &change).undid(undo.as_ref(), "ada"));
        self.frame();
    }
}

/// Her own Ctrl+Z after a value in the first empty row below the list: she knows what she did.
#[test]
fn her_own_undo_below_the_list_says_nothing() {
    let (mut room, said) = Room::recorded("her own value");
    room.click(CellRef { row: 6, col: 0 });
    room.keys("x");
    room.key(Key::Enter);
    let app = room.ada.state_mut();
    for st in app.session.sync_log.replace(Vec::new()).unwrap() {
        room.q.step(&mut app.session, (st, room.seq), true);
    }
    for (n, message) in said.iter().enumerate() {
        room.is_sent(message);
        let x = cells(&wb(&room.ada.state().session)).contains_key(&("t".to_string(), "A7".to_string()));
        assert_eq!((x, room.at().1.as_str(), crate::arrived::texts()), (n % 2 == 0, "A8", vec![]), "message {n}");
    }
}

/// Ben does something, takes it back, does it again and takes that back. A value moves nothing, also for
/// who is below the list; a row takes her along each time. Only a sort says to look.
#[test]
fn what_ben_takes_back() {
    let below = CellRef { row: 7, col: 0 };
    let n5 = CellRef { row: 4, col: 0 };
    for (what, from, there) in [
        ("a value of somebody else", below, "A8"),
        ("a value of somebody else", n5, "A5"),
        ("a row put in", below, "A9"),
        ("a row put in", n5, "A6"),
        ("a row taken out", below, "A7"),
        ("a row taken out", n5, "A4"),
        ("a sort", below, "A8"),
        ("a sort", n5, "A5"),
    ] {
        let (mut room, said) = Room::recorded(what);
        room.click(from);
        for (n, message) in said.iter().enumerate() {
            room.is_sent(message);
            let at = if n % 2 == 0 { there.to_string() } else { from.a1() };
            assert_eq!(room.at().1, at, "{what}, {from:?}, message {n}");
        }
        let told = crate::arrived::texts();
        assert!(told.iter().all(|t| t == LOOK) && told.is_empty() == (what != "a sort"), "{what}, {from:?}: {told:?}");
    }
}

/// The same with a cell open: only a value leaves it where it was.
#[test]
fn what_ben_takes_back_while_she_types() {
    for (what, enters) in [("a value of somebody else", true), ("a row put in", false), ("a sort", false)] {
        let (mut room, said) = Room::recorded(what);
        room.is_sent(&said[0]);
        room.click(CellRef { row: 8, col: 0 });
        room.keys("hers");
        room.is_sent(&said[1]);
        room.key(Key::Enter);
        room.sends();
        let there = cells(&wb(&room.server)).values().any(|t| t == "hers");
        let bar = match what {
            "a sort" => vec![LOOK.to_string(), moved("hers")],
            _ if enters => vec![],
            _ => vec![moved("hers")],
        };
        assert_eq!((there, crate::arrived::texts()), (enters, bar), "{what}");
    }
}

/// Ben drags the only value to another cell and takes that back while she is on it: the value goes, her place
/// does not, and she is told when the server doesn't say what was undone.
#[test]
fn a_drag_taken_back() {
    for known in [false, true] {
        let mut room = Room::new(&[("edit.clearContents", json!({"range": "A1:E10"})), set("A5", "10")]);
        let before = wb(&room.server);
        room.ben(&[("range.move", json!({"range": "A5", "to": "A9"}))], Live);
        room.click(CellRef { row: 8, col: 0 });
        let change = taken_back(&mut room, &before);
        let cell = |row| gridcraft_engine::core::RangeRef::cell(CellRef { row, col: 0 });
        let edit = gridcraft_engine::formula::adjust::Edit::Move { from: cell(4), to_row: 8, to_col: 0 };
        let undid = sync::Undid::new("ben", true, &[("Sheet1".into(), edit)], false);
        room.gets(Some(&change), |q, s, seq| q.applied(s, seq, false, 0, &change).undid(known.then_some(&undid), "ada"));
        room.frame();
        let said = if known { vec![] } else { vec![LOOK.to_string()] };
        assert_eq!((room.at().1.as_str(), crate::arrived::texts()), ("A9", said), "known {known}");
    }
}

/// Card 710: a word half composed for a cell is entered nowhere else. Ben drags her cell away, drops another on it,
/// deletes her sheet; or something beside her.
#[test]
fn a_word_half_composed_stays_in_its_cell() {
    let drag = |from: &str, to: &str| ("range.move", json!({"range": from, "to": to, "overwrite": true}));
    let cut = |from: &str, to: &str| vec![("edit.cut", json!({"range": from})), ("edit.paste", json!({"at": to}))];
    for (what, ops, lost) in [
        ("her cell dragged away", vec![drag("B5", "F9")], true),
        ("another dropped on hers", vec![drag("A7", "B5")], true),
        ("another cell dragged", vec![drag("A7", "F9")], false),
        ("her cell cut and pasted", cut("B5", "F9"), true),
        ("another cut and pasted", cut("A7", "F9"), false),
        ("another pasted over hers", cut("A7", "B5"), false),
        ("a value typed over hers", vec![("cell.set", json!({"cell": "B5", "input": "x"}))], false),
        ("her row deleted", vec![("home.deleteRows", rows("5:5"))], true),
        ("her sheet deleted", vec![("home.insertSheet", json!({"name": "Two"})), ("home.deleteSheet", json!({"sheet": 0}))], true),
        ("another sheet deleted", vec![("home.insertSheet", json!({"name": "Two"})), ("home.deleteSheet", json!({"sheet": 1}))], false),
        (
            "a row on another sheet deleted",
            vec![("home.insertSheet", json!({"name": "Two"})), ("sheet.activate", json!({"sheet": 1})), ("home.deleteRows", rows("5:5"))],
            false,
        ),
    ] {
        let mut room = Room::new(&[]);
        room.click(CellRef { row: 4, col: 1 });
        room.ben(&ops, Live);
        assert_eq!(room.lost, lost, "{what}");
    }
}

/// All of a selection moves along: Enter goes on inside it.
#[test]
fn two_ranges_move_along() {
    let taken_out = |at| ("home.deleteRows", rows(at));
    for (op, sel, next) in [
        (("home.insertRows", rows("2:2")), "D4:D5,B6:B8", "r5"),
        (("home.insertColumns", cols("A:A")), "E3:E4,C5:C7", "r5"),
        (taken_out("2:2"), "D2:D3,B4:B6", "r5"),
        (taken_out("6:6"), "D3:D4,B5:B6", "r6"),
        (taken_out("5:5"), "D3:D4,B5:B6", "r5"),
        (("home.insertRows", rows("6:6")), "D3:D4,B5:B8", ""),
    ] {
        for open in [false, true] {
            let what = format!("{op:?}, open {open}");
            let mut room = Room::new(&[]);
            room.ada.state_mut().run("selection.set", json!({"range": "D3:D4,B5:B7"})).unwrap();
            room.ada.run_steps(2);
            assert_eq!((room.selected().as_str(), room.at().1.as_str()), ("D3:D4,B5:B7", "B5"), "control");
            if open {
                room.keys("hers");
            }
            room.ben(std::slice::from_ref(&op), Live);
            assert_eq!(room.selected(), sel, "{what}");
            if next.is_empty() {
                continue;
            }
            let gone = place(&wb(&room.server), "r4", "Price").is_none();
            let mut want = cells(&wb(&room.server));
            if open {
                room.key(Key::Enter);
                if op == taken_out("6:6") {
                    // Below hers: her cell stayed open.
                    want.insert(room.key_of("r4", "Price"), "hers".into());
                }
            }
            want.insert(room.key_of(if open || gone { next } else { "r4" }, "Price"), "v2".into());
            room.fills("v2", Key::Enter);
            room.is(&want, &what);
            assert_eq!(room.selected(), sel, "{what}: still selected");
        }
    }
}

/// A selected column stays a whole column, the last cell of a selection stays the last one.
#[test]
fn whole_columns_and_the_last_row() {
    for (sel, op, now, at) in [
        ("B:B", ("home.insertColumns", cols("A:A")), "C:C", "C1"),
        ("B:B", ("home.insertRows", rows("5:5")), "B:B", "B1"),
        ("B:C", ("home.deleteColumns", cols("C:C")), "B:B", "B1"),
        ("5:5", ("home.insertRows", rows("2:2")), "6:6", "A6"),
        ("5:5", ("home.deleteRows", rows("5:5")), "5:5", "A5"),
    ] {
        let mut room = Room::new(&[]);
        room.ada.state_mut().run("selection.set", json!({"range": sel})).unwrap();
        room.ben(std::slice::from_ref(&op), Live);
        assert_eq!((room.selected().as_str(), room.at().1.as_str()), (now, at), "{sel}, {op:?}");
    }
}

/// Tab along a row, then Enter: back to the column she began in, also when that moved.
#[test]
fn a_row_filled_with_tab_goes_back_to_its_first_column() {
    for (op, row) in [
        (("home.insertRows", rows("2:2")), "r5"),
        (("home.insertColumns", cols("A:A")), "r5"),
        (("home.deleteRows", rows("5:5")), "r5"),
        (("home.insertColumns", cols("C:C")), "r5"),
    ] {
        for open in [false, true] {
            let what = format!("{op:?}, open {open}");
            let mut room = Room::new(&[]);
            room.click(CellRef { row: 4, col: 1 });
            room.fills("pp", Key::Tab);
            room.fills("qq", Key::Tab);
            if open {
                room.keys("hers");
            }
            room.ben(std::slice::from_ref(&op), Live);
            let gone = place(&wb(&room.server), "r4", "Price").is_none();
            let mut want = cells(&wb(&room.server));
            if open {
                room.key(Key::Enter);
            } else {
                // Her row taken out: she fills the one that took its place, and goes on below it.
                want.insert(room.key_of(if gone { "r5" } else { "r4" }, "Note"), "nn".into());
                room.fills("nn", Key::Enter);
            }
            want.insert(room.key_of(if gone && !open { "r6" } else { row }, "Price"), "v2".into());
            room.fills("v2", Key::Enter);
            room.is(&want, &what);
        }
    }
}

/// Her Undo afterwards takes back what she typed, where she typed it, and her place stays.
#[test]
fn undo_takes_back_the_value_in_her_row() {
    for open in [false, true] {
        let mut room = Room::new(&[]);
        if open {
            room.ada_types("r4", Value);
        } else {
            room.click(CellRef { row: 4, col: 1 });
        }
        room.ben(&[("home.insertRows", rows("2:2"))], Live);
        if open {
            room.key(Key::Enter);
        }
        let before = wb(&room.server);
        // Her value goes out and is answered.
        room.keys("v2");
        room.key(Key::Enter);
        room.sends_and_hears();
        let (after, at, bar) = (wb(&room.server), room.at(), crate::arrived::texts());
        assert_ne!(cells(&before), cells(&after), "control");
        // Undo is the server's: it answers with the state after it.
        let undone = sync::undo_cells(&before, &after, &after).unwrap();
        let change = Change::State { patch: sync::make_patch(&after, &undone) };
        sync::apply(&mut room.server, &change).unwrap();
        room.seq += 1;
        room.gets(Some(&change), |q, s, seq| q.applied(s, seq, false, 0, &change).undid(Some(&sync::Undid::new("ada", false, &[], false)), "ada"));
        room.frame();
        room.is(&cells(&before), &format!("open {open}"));
        assert_eq!((room.at(), crate::arrived::texts()), (at, bar), "open {open}: her place, and nothing new is said");
    }
}

/// Without known edits nothing moves, wherever her row may be now: the bar says to look, once for the
/// place and once for what was being typed.
#[test]
fn nothing_moves_without_known_edits() {
    let clear = |at: &str| ("edit.clearContents", json!({"range": at}));
    let boxes = |all: &[&str]| -> Vec<(&'static str, Json)> { [clear("A1:E10")].into_iter().chain(all.iter().map(|at| set(at, "FALSE"))).collect() };
    let (above, left) = (("home.insertRows", rows("2:2")), ("home.insertColumns", cols("A:A")));
    let named = |at: [&str; 2]| vec![clear("A5:E6"), set(at[0], "twin"), set(at[1], "twin")];
    for (what, at, setup, ops) in [
        ("a row above", "B5", vec![], vec![above.clone()]),
        ("a row above taken out", "B5", vec![], vec![("home.deleteRows", rows("2:2"))]),
        ("a column left", "B5", vec![], vec![left.clone()]),
        ("a column left taken out", "B5", vec![], vec![("home.deleteColumns", cols("A:A"))]),
        ("rows and columns came", "B5", vec![], vec![above.clone(), left.clone()]),
        ("sorted", "B5", vec![], vec![("data.sort", sorted())]),
        ("her row was moved", "B5", vec![], vec![("sheet.moveRows", json!({"rows": "5:5", "before": 14}))]),
        ("her row is gone", "B5", vec![], vec![("home.deleteRows", rows("5:5"))]),
        ("a new row holds one of her values", "B5", vec![], vec![("home.deleteRows", rows("5:5")), set("D15", "Note r4")]),
        ("her row was changed and a row came above", "B5", vec![], vec![set("D5", "ben"), above.clone()]),
        // Rows and columns that the sheet has twice.
        ("two rows are the same", "B5", named(["A5", "A6"]), vec![above.clone()]),
        ("the row above is the same", "B6", named(["A5", "A6"]), vec![above.clone()]),
        ("a column of tick boxes", "B5", boxes(&["B2", "B3", "B4", "B5", "B6", "B7"]), vec![("home.deleteRows", rows("2:2"))]),
        ("a row of tick boxes", "B5", boxes(&["A5", "B5", "C5", "D5"]), vec![("home.deleteColumns", cols("A:A"))]),
        // Her cell is empty, and values further along her column or row stand where they stood.
        ("an empty price, sorted", "B5", vec![clear("B2:B10"), set("B6", "100")], vec![("data.sort", sorted())]),
        (
            "an empty price, another column",
            "B5",
            vec![clear("B5:E5"), set("F5", "100")],
            vec![("home.deleteColumns", cols("B:B")), ("home.insertColumns", cols("E:E"))],
        ),
        // Her row holds only what stands left of the new column: the heading alone tells.
        ("an empty cell, a column between", "C5", vec![clear("B5:E5")], vec![("home.insertColumns", cols("B:B"))]),
        // The one value she was on, now in another cell.
        ("a value gone elsewhere", "A5", vec![clear("A1:E10"), set("A5", "10")], vec![set("A5", "11"), set("A9", "10")]),
    ] {
        for hears in if what == "an empty price, sorted" { vec![Live, Reconnect, Reset] } else { vec![Reconnect, Reset] } {
            stays_and_looks(what, at, &setup, &ops, hears);
        }
    }
}

/// Ada is at `at`, Ben does `ops`: she stays there, is told to look, and nothing she was typing is entered.
fn stays_and_looks(what: &str, at: &str, setup: &[(&str, Json)], ops: &[(&str, Json)], hears: Hears) {
    for open in [false, true] {
        let what = format!("{what}, {hears:?}, open {open}");
        let mut room = Room::new(setup);
        room.click(CellRef::parse(at).unwrap());
        if open {
            room.keys("hers");
        }
        room.ben(ops, hears);
        assert_eq!((room.at().1.as_str(), crate::arrived::texts()), (at, vec![LOOK.to_string()]), "{what}");
        assert!(room.lost, "{what}: what she was composing goes nowhere");
        let before = cells(&wb(&room.server));
        if open {
            room.key(Key::Enter);
            room.sends();
            assert_eq!(crate::arrived::texts(), [LOOK.to_string(), moved("hers")], "{what}");
        }
        room.is(&before, &what);
    }
}

/// Only the cells of her column moved: the rest of her row and her heading stand.
#[test]
fn only_her_column_sorted() {
    for hears in [Live, Reconnect, Reset] {
        stays_and_looks("sorted", "B5", &[], &[("data.sort", only_her_column())], hears);
    }
}

#[test]
fn cells_put_in_above_in_her_column() {
    for hears in [Reconnect, Reset] {
        stays_and_looks("above", "B5", &[], &[("home.insertCells", json!({"range": "B2", "shift": "down"}))], hears);
    }
}

/// Her value went into the cell beside it, which was empty.
#[test]
fn cells_put_in_in_her_row() {
    for hears in [Reconnect, Reset] {
        let setup = [("edit.clearContents", json!({"range": "C5:E5"}))];
        stays_and_looks("beside", "B5", &setup, &[("home.insertCells", json!({"range": "B5", "shift": "right"}))], hears);
    }
}

/// A list with its rows numbered; a row comes in above and Ben puts the numbers right.
#[test]
fn rows_numbered_again() {
    let numbers = |last: u32| (2..=last).map(|row| ("cell.set", json!({"cell": format!("A{row}"), "input": (row - 1).to_string()})));
    let setup: Vec<_> = [("edit.clearContents", json!({"range": "C1:E10"}))].into_iter().chain(numbers(10)).collect();
    let ops: Vec<_> = [("home.insertRows", rows("2:2"))].into_iter().chain(numbers(11)).collect();
    for hears in [Reconnect, Reset] {
        stays_and_looks("numbered", "B5", &setup, &ops, hears);
    }
}

/// A list of clients behind links, with a number before each and "Paid" still empty.
fn clients() -> Vec<(&'static str, Json)> {
    let link = |row: u32| format!("=HYPERLINK(\"https://example.org/{row}\",\"Client {}\")", (b'A' + (row * 3 % 10) as u8) as char);
    let heads = [("edit.clearContents", json!({"range": "A1:E10"})), set("A1", "No."), set("B1", "Client"), set("C1", "Paid")];
    heads.into_iter().chain((2..=10).flat_map(|row| [set(&format!("A{row}"), &(row - 1).to_string()), set(&format!("B{row}"), &link(row))])).collect()
}

/// Another client stands in her row now. That is a formula, so no value of her row tells it.
#[test]
fn only_a_column_of_formulas_sorted() {
    for hears in [Live, Reconnect, Reset] {
        stays_and_looks("clients sorted", "C5", &clients(), &[("data.sort", only_her_column())], hears);
    }
}

#[test]
fn a_row_above_clients_numbered_again() {
    let numbers = (2..=11).map(|row| set(&format!("A{row}"), &(row - 1).to_string()));
    let ops: Vec<_> = [("home.insertRows", rows("2:2"))].into_iter().chain(numbers).collect();
    for hears in [Reconnect, Reset] {
        stays_and_looks("clients numbered", "C5", &clients(), &ops, hears);
    }
}

/// Control: Ben fills a cell of her row that was empty. She goes on typing.
#[test]
fn an_empty_cell_beside_clients_filled() {
    for hears in [Live, Reconnect, Reset] {
        let mut room = Room::new(&clients());
        room.click(CellRef::parse("C5").unwrap());
        room.keys("hers");
        room.ben(&[set("D5", "ben")], hears);
        let mut want = cells(&wb(&room.server));
        room.key(Key::Enter);
        room.sends();
        want.insert(("Sheet1".into(), "C5".into()), "hers".into());
        room.is(&want, &format!("{hears:?}"));
        assert!(crate::arrived::texts().is_empty(), "{hears:?}");
    }
}

fn only_her_column() -> Json {
    json!({"range": "B1:B10", "header": true, "keys": [{"column": "B", "order": "desc"}]})
}

/// A formula she is typing names cells by their address. Without known edits it can't be told that those are
/// still the same cells once anything entered on their sheet is another now.
#[test]
fn a_formula_after_a_lost_connection() {
    let on = |sheet: usize| ("sheet.activate", json!({"sheet": sheet}));
    let setup = || two().into_iter().chain([on(1), set("A5", "five"), on(0)]).collect::<Vec<_>>();
    let (here, there) = (vec![("home.insertRows", rows("6:6"))], vec![on(1), ("home.insertRows", rows("2:2"))]);
    let looks = vec![("home.alignCenter", json!({"range": "A5:E9"}))];
    for (typed, ops, enters) in [
        ("=B9*2", &here, false),
        ("=2*SUM(B6:B9)", &here, false),
        ("=B9*2", &there, true),
        ("=B9*2", &looks, true),
        ("=2*3", &here, true),
        ("=Two!A5", &there, false),
        ("=two!A5", &there, false),
        ("=Two!A5", &here, true),
    ] {
        for hears in [Reconnect, Reset] {
            let what = format!("{typed}, {ops:?}, {hears:?}");
            let mut room = Room::new(&setup());
            room.click(CellRef { row: 2, col: 1 });
            room.keys(typed);
            room.ben(ops, hears);
            let mut want = cells(&wb(&room.server));
            room.key(Key::Enter);
            room.sends();
            if enters {
                want.insert(room.key_of("r2", "Price"), typed.into());
            }
            room.is(&want, &what);
            assert_eq!(crate::arrived::texts(), if enters { vec![] } else { vec![moved(typed)] }, "{what}");
        }
    }
}

/// The first empty row below a list holds nothing that tells it from another: when anything on the sheet was
/// filled or changed while she was away, the bar says to look.
#[test]
fn the_empty_row_below_a_list() {
    for (ops, at, said) in [
        (vec![("home.insertRows", rows("2:2"))], "B11", true),
        (vec![("home.deleteRows", rows("2:2"))], "B11", true),
        (vec![("cell.set", json!({"cell": "A11", "input": "ben"}))], "B11", true),
        (vec![("cell.set", json!({"cell": "D3", "input": "ben"}))], "B11", true),
        (vec![("home.alignCenter", json!({"range": "A5:E5"}))], "B11", false),
    ] {
        let mut room = Room::new(&[]);
        room.click(CellRef { row: 10, col: 1 });
        room.ben(&ops, Reconnect);
        assert_eq!((room.at().1.as_str(), crate::arrived::texts().len()), (at, usize::from(said)), "{ops:?}");
    }
}

/// Somebody who can only look is not told where to type.
#[test]
fn a_viewer_is_told_nothing() {
    let mut room = Room::new(&[]);
    room.click(CellRef { row: 4, col: 1 });
    room.ada.state_mut().session.read_only = true;
    room.ben(&[("home.deleteRows", rows("5:5"))], Reconnect);
    assert_eq!(crate::arrived::texts(), Vec::<String>::new());
}

/// Her own new row has no answer yet when Ben puts one in above: his is counted in the server's rows, not hers.
#[test]
fn a_row_above_while_her_own_row_is_on_its_way() {
    for open in [false, true] {
        let mut room = Room::new(&[]);
        let first = room.ada_does(&[("home.insertRows", rows("3:3"))]);
        room.click(CellRef { row: 5, col: 1 });
        if open {
            room.keys("hers");
        }
        room.ben(&[("home.insertRows", rows("2:2"))], Live);
        assert_eq!((room.at().1.as_str(), crate::arrived::texts()), ("B6", vec![LOOK.to_string()]), "open {open}");
        room.ada_is_answered(&first);
        let before = cells(&wb(&room.server));
        if open {
            room.key(Key::Enter);
            room.sends();
            assert_eq!(crate::arrived::texts(), [LOOK.to_string(), moved("hers")]);
        }
        room.is(&before, &format!("open {open}"));
    }
}

/// She is on a sheet of her own that the server has not answered yet; Ben types elsewhere.
#[test]
fn her_own_new_sheet_stays_in_view() {
    for reconnect in [false, true] {
        let mut room = Room::new(&[]);
        room.ada_does(&[("home.insertSheet", json!({"name": "Mine"}))]);
        assert_eq!(room.at().0, "Mine", "control");
        let ben = room.ben_does("cell.set", json!({"cell": "D15", "input": "ben"}));
        if reconnect {
            room.joins_again();
        } else {
            room.hears(&ben[0]);
        }
        assert_eq!(room.at().0, "Mine", "reconnect {reconnect}");
    }
}

/// Both fill the list for a while: Ben puts rows in above, Ada types on. Every value is in her row.
#[test]
fn both_fill_the_list() {
    let mut room = Room::new(&[]);
    room.click(CellRef { row: 1, col: 1 });
    let mut lost = Vec::new();
    let mut mine = Vec::new();
    for (n, row) in ROWS.iter().enumerate() {
        let text = format!("v{n}");
        let open = n % 3 == 1;
        if open {
            room.keys(&text);
        }
        if n % 2 == 1 {
            room.ben(&[("home.insertRows", rows("2:2"))], Live);
            room.ben(&[("cell.set", json!({"cell": "A2", "input": format!("ben{n}")}))], Live);
        }
        if open {
            room.key(Key::Enter);
            room.sends_and_hears();
        } else {
            room.fills(&text, Key::Enter);
        }
        if open && n % 2 == 1 {
            lost.push(moved(&text));
        } else {
            mine.push((*row, text));
        }
    }
    let file = cells(&wb(&room.server));
    assert_eq!(cells(&wb(&room.ada.state().session)), file, "her screen");
    for row in ROWS {
        let want = mine.iter().find(|(r, _)| *r == row).map_or(format!("Price {row}"), |(_, t)| t.clone());
        assert_eq!(file[&room.key_of(row, "Price")], want, "{row}");
    }
    assert!(!lost.is_empty(), "control");
    assert_eq!(crate::arrived::texts(), lost);
}

/// The line under the message names the cell where it is now, and its sheet when that isn't in view.
#[test]
fn the_message_names_the_place_as_it_is_now() {
    for other in [false, true] {
        let mut room = Room::new(&two());
        room.ada_types("r4", Value);
        room.ben(&[("home.insertRows", rows("2:2"))], Live);
        if other {
            room.ada.state_mut().session.run("sheet.activate", json!({"sheet": 1})).unwrap();
            // Without a step: the other sheet stays in view.
            assert!(room.ada.state_mut().commit_edit(0, 0, false, false));
            room.ada.run_steps(3);
        } else {
            room.key(Key::Enter);
        }
        let foot = crate::arrived::state(room.ada.state())["foot"].as_str().unwrap().to_string();
        let place = if other { "B6 on Sheet1 \u{00B7} " } else { "B6 \u{00B7} " };
        assert!(foot.starts_with(place), "{foot}");
    }
}

/// Her place on a sheet she looked at before is remembered: it goes along too.
#[test]
fn her_place_on_another_sheet_moves_along() {
    let mut room = Room::new(&two());
    let shows = |room: &mut Room, sheet: usize| room.ada.state_mut().session.run("sheet.activate", json!({"sheet": sheet})).unwrap();
    room.click(CellRef { row: 4, col: 1 });
    shows(&mut room, 1);
    room.ben(&[("home.insertRows", rows("2:2"))], Live);
    assert_eq!(room.at().0, "Two", "control");
    shows(&mut room, 0);
    assert_eq!(room.at(), ("Sheet1".to_string(), "B6".to_string()));
}

/// Ben merged cells over hers: what she types next is in the merged cell, not hidden under it.
#[test]
fn a_cell_that_was_merged_away() {
    for hears in [Live, Reconnect] {
        let mut room = Room::new(&[("edit.clearContents", json!({"range": "B5:C5"}))]);
        room.click(CellRef { row: 4, col: 1 });
        room.ben(&[merged("A5:C5")], hears);
        assert_eq!((room.at().1.as_str(), crate::arrived::texts().len()), ("A5", 0), "{hears:?}");
        assert!(room.lost, "{hears:?}: a word half composed for B5 isn't for A5");
        // A merge that begins at her cell, or beside it, leaves her where she was.
        for (clear, over) in [("C5:D5", "B5:D5"), ("C5:D5", "C5:D5")] {
            let mut room = Room::new(&[("edit.clearContents", json!({"range": clear}))]);
            room.click(CellRef { row: 4, col: 1 });
            room.ben(&[merged(over)], hears);
            assert_eq!((room.at().1.as_str(), room.lost), ("B5", false), "{hears:?} {over}");
        }
    }
}

/// Card 710: the server refuses something of hers while she composes a word. Her rows go back under it, so it is for no
/// cell any more; a value refused elsewhere takes nothing from her.
#[test]
fn a_word_half_composed_and_a_change_of_hers_refused() {
    let under = |room: &Room| cells(&wb(&room.ada.state().session)).get(&room.at()).cloned();
    for (id, p, lost) in
        [("home.insertRows", rows("2:2"), true), ("home.deleteColumns", cols("A:A"), true), ("cell.set", json!({"cell": "D9", "input": "x"}), false)]
    {
        let mut room = Room::new(&[]);
        let sent = room.ada_does(&[(id, p)]);
        let ToServer::Change { cseq, .. } = &sent else { panic!("{sent:?}") };
        room.click(CellRef { row: 5, col: 1 });
        let was = under(&room);
        let (heard, undone) = room.q.rejected(&mut room.ada.state_mut().session, *cseq).expect("it waits");
        assert!(heard.rebuilt, "{id}: control");
        room.frame();
        assert_eq!((room.at().1.as_str(), under(&room) != was), ("B6", lost), "{id}: control: the same address, and what is there now");
        assert_eq!(crate::opencell::refused(&undone), lost, "{id}");
    }
}

/// What the page could not enter stands in the bar, whole; not over another file than the one it was for.
#[test]
fn a_word_composed_for_a_cell_that_is_gone_is_in_the_bar() {
    let room = Room::new(&[]);
    let app = room.ada.state();
    let uid = app.session.active().unwrap().uid;
    crate::opencell::composed(app, &format!("{} 3", uid + 1), "elsewhere");
    crate::opencell::composed(app, "", "nowhere");
    assert_eq!(crate::arrived::texts(), Vec::<String>::new());
    crate::opencell::composed(app, &format!("{uid} 3"), "\u{65e5}\u{672c}");
    let text = "Your cell changed or something came over it while you were typing, so this was not entered:\n\n\u{65e5}\u{672c}";
    assert_eq!(crate::arrived::texts(), [text]);
}

/// Ben takes her cell, or the filled part of her row, somewhere else. What she types next is for the
/// row she is in: her place stays.
#[test]
fn cells_taken_away_go_without_her() {
    let cut = |range: &str, at: &str| vec![("edit.cut", json!({"range": range})), ("edit.paste", json!({"at": at}))];
    for ops in [
        cut("B5", "D20"),
        cut("A5:E5", "A20"),
        vec![("range.move", json!({"range": "B5", "to": "D20"}))],
        vec![("range.move", json!({"range": "A5:E5", "to": "A20"}))],
    ] {
        let mut room = Room::new(&[]);
        room.click(CellRef { row: 4, col: 1 });
        room.ben(&ops, Live);
        assert_eq!((room.at().1.as_str(), crate::arrived::texts()), ("B5", vec![]), "{ops:?}");
        room.fills("v2", Key::Enter);
        assert_eq!(cells(&wb(&room.server))[&("Sheet1".to_string(), "B5".to_string())], "v2", "{ops:?}");
    }
}

/// One change that puts in many rows, from the bottom up: they are followed in that order.
#[test]
fn many_rows_in_one_change() {
    let mut room = Room::new(&[]);
    room.click(CellRef { row: 4, col: 1 });
    let change = room.ben_does("data.subtotal", json!({"range": "A1:E10", "groupBy": "A", "function": "sum", "columns": ["C"]}));
    assert_eq!(change.len(), 1, "control: one message");
    room.hears(&change[0]);
    let want = room.key_of("r4", "Price");
    assert_ne!(want.1, "B5", "control");
    assert_eq!(room.at(), want);
}

fn set(cell: &str, input: &str) -> (&'static str, Json) {
    ("cell.set", json!({"cell": cell, "input": input}))
}

/// A known move of a whole row takes her along; one of some cells in it doesn't.
#[test]
fn only_a_whole_row_takes_her_along() {
    use gridcraft_engine::core::{MAX_COLS, RangeRef};
    use gridcraft_engine::formula::adjust::Edit;
    let room = Room::new(&[]);
    let sheet = wb(&room.server).sheets[0].clone();
    let hers = gridcraft_engine::Selection::at(CellRef { row: 4, col: 1 });
    for (last, row) in [(MAX_COLS - 1, 13), (4, 4), (1, 4)] {
        let from = RangeRef::new(CellRef { row: 4, col: 0 }, CellRef { row: 4, col: last });
        let edits = vec![(sheet.name.clone(), Edit::Move { from, to_row: 13, to_col: 0 })];
        let heard = Heard { changed: true, edits, ..Heard::default() };
        let step = crate::place::Step::new(&sheet, &sheet, None, &heard);
        let (to, _) = step.moved(&hers, (false, false)).unwrap();
        assert_eq!(to.active, CellRef { row, col: 1 }, "up to column {last}");
    }
}

/// Ben deletes the sheet she is on, with no cell open: a box says so and takes her keys, and then she
/// is where she was on the other sheet, not at the old address there.
#[test]
fn her_sheet_deleted_with_no_cell_open() {
    for hears in [Live, Reconnect, Reset] {
        for last in [false, true] {
            let what = format!("{hears:?}, last {last}");
            let mut room = Room::new(&two());
            let (hers, other) = if last { (1, 0) } else { (0, 1) };
            for (sheet, at) in [(other, CellRef { row: 2, col: 2 }), (hers, CellRef { row: 4, col: 1 })] {
                room.ada.state_mut().run("sheet.activate", json!({"sheet": sheet})).unwrap();
                room.ada.run_steps(2);
                room.click(at);
            }
            let name = if last { "Sheet1" } else { "Two" };
            room.ben(&[("home.deleteSheet", json!({"sheet": hers}))], hears);
            let said = format!("Somebody deleted the sheet you were on. You are on \u{201C}{name}\u{201D} now.");
            assert_eq!(room.ada.state().message, Some(("The sheet was deleted".to_string(), said)), "{what}");
            assert_eq!(room.at(), (name.to_string(), "C3".to_string()), "{what}");
            let before = cells(&wb(&room.server));
            room.keys("v2");
            room.sends();
            room.is(&before, &what);
            room.key(Key::Enter);
            assert_eq!(room.ada.state().message, None, "{what}: closed");
            room.fills("v2", Key::Enter);
            assert_eq!(cells(&wb(&room.server))[&(name.to_string(), "C3".to_string())], "v2", "{what}");
        }
    }
}

/// A fill being dragged and a cell's list belong to the place as it was: they end when it moves.
#[test]
fn a_drag_and_a_list_end_when_her_place_moves() {
    use gridcraft_ui_egui::grid::Drag;
    for (op, ends) in [(("home.insertRows", rows("2:2")), true), (("home.insertRows", rows("12:12")), false)] {
        let mut room = Room::new(&[]);
        room.click(CellRef { row: 4, col: 1 });
        let change = room.ben_does(op.0, op.1).remove(0);
        let at = room.ada.state().session.active().unwrap().selection.current();
        let drag = Drag::Fill { target: Some(at), menu: false };
        let grid = &mut room.ada.state_mut().grid;
        (grid.drag, grid.list_picker, grid.fill_menu) = (drag.clone(), Some(at.start), Some((at, at, egui::Pos2::ZERO)));
        room.gets(Some(&change), |q, s, seq| q.applied(s, seq, false, 0, &change));
        let grid = &room.ada.state().grid;
        let now = (grid.drag.clone(), grid.list_picker, grid.fill_menu.is_some());
        assert_eq!(now, if ends { (Drag::None, None, false) } else { (drag, Some(at.start), true) });
    }
}
