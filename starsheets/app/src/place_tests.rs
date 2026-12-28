//! Card 706: a person's place in the sheet is a place in the table, not an address. When somebody
//! else puts rows or columns in, takes them out or moves them, what is typed next is still in the row
//! and column the person was in: with a cell open and without, live and after a lost connection. Where
//! that can't be told, the address stays and the bar says to look first. In these tests Ben changes the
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

/// What it says when her own row or column was taken out: another one is in its place.
const TAKEN: &str = "Somebody deleted the row or column you were in, and another one took its place. Look where you are before you type.";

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
            let bar = match open {
                true if c.end == Parks => vec![moved("hers")],
                // Her row or column was taken out.
                false if c.here != HERE => vec![TAKEN.to_string()],
                _ => vec![],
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
    fn a_row_above, NONE, [("home.insertRows", rows("2:2"))], Enter, BELOW, HERE, Parks, [Live, Reconnect, Reset];
    fn three_rows_above, NONE, [("home.insertRows", rows("2:4"))], Enter, BELOW, HERE, Parks, [Live, Reconnect];
    fn a_row_right_above_hers, NONE, [("home.insertRows", rows("5:5"))], Enter, BELOW, HERE, Parks, [Live, Reconnect];
    fn a_row_above_taken_out, NONE, [("home.deleteRows", rows("2:2"))], Enter, BELOW, HERE, Parks, [Live, Reconnect, Reset];
    fn a_row_above_and_a_filled_one, NONE, [("home.insertRows", rows("2:2")), ("cell.set", json!({"cell": "A2", "input": "ben"}))], Enter, BELOW, HERE, Parks, [Live, Reconnect];
    fn a_row_above_by_tab, NONE, [("home.insertRows", rows("2:2"))], Tab, RIGHT, HERE, Parks, [Live, Reconnect];
    fn cells_above, NONE, [("home.insertCells", json!({"range": "A2:E2", "shift": "down"}))], Enter, BELOW, HERE, Parks, [Live, Reconnect];
    fn a_column_left_by_tab, NONE, [("home.insertColumns", cols("A:A"))], Tab, RIGHT, HERE, Parks, [Live, Reconnect, Reset];
    fn a_column_left_by_enter, NONE, [("home.insertColumns", cols("A:A"))], Enter, BELOW, HERE, Parks, [Live, Reconnect];
    fn a_column_left_taken_out, [("home.insertColumns", cols("A:A"))], [("home.deleteColumns", cols("A:A"))], Tab, RIGHT, HERE, Parks, [Live, Reconnect];
    fn sorted_the_other_way, NONE, [("data.sort", sorted())], Enter, ("r3", "Price"), HERE, Parks, [Live, Reconnect];
    // The line that took its place is the next one already.
    fn her_row_taken_out, NONE, [("home.deleteRows", rows("5:5"))], Enter, BELOW, BELOW, Parks, [Live];
    fn her_row_taken_out_by_tab, NONE, [("home.deleteRows", rows("5:5"))], Tab, ("r5", "Qty"), BELOW, Parks, [Live];
    fn her_row_and_the_next_taken_out, NONE, [("home.deleteRows", rows("5:5")), ("home.deleteRows", rows("5:5"))], Enter, ("r6", "Price"), ("r6", "Price"), Parks, [Live];
    fn her_row_taken_out_and_one_put_in_above, NONE, [("home.deleteRows", rows("5:5")), ("home.insertRows", rows("2:2"))], Enter, BELOW, BELOW, Parks, [Live];
    fn her_column_taken_out, NONE, [("home.deleteColumns", cols("B:B"))], Tab, RIGHT, RIGHT, Parks, [Live];
    // A whole row goes with her in it; a cell of it, or its filled part, goes without her.
    fn her_row_moved, NONE, [("sheet.moveRows", json!({"rows": "5:5", "before": 14}))], Tab, RIGHT, HERE, Parks, [Live, Reconnect];
    fn a_row_moved_above_hers, NONE, [("sheet.moveRows", json!({"rows": "8:8", "before": 2}))], Enter, BELOW, HERE, Parks, [Live, Reconnect];
    // Her sheet has another number: the cell itself is where it was.
    fn her_sheet_moved, two(), [("sheet.move", json!({"sheet": 0, "to": 1}))], Enter, BELOW, HERE, Enters, [Live, Reconnect, Reset];
    fn a_sheet_before_hers, NONE, [("home.insertSheet", json!({"name": "Two"})), ("sheet.move", json!({"sheet": 1, "to": 0}))], Enter, BELOW, HERE, Enters, [Live, Reconnect, Reset];
    fn her_sheet_moved_and_a_row_above, two(), [("sheet.move", json!({"sheet": 0, "to": 1})), ("home.insertRows", rows("2:2"))], Enter, BELOW, HERE, Parks, [Live, Reconnect];
    fn nothing_moved, NONE, [("cell.set", json!({"cell": "D15", "input": "ben"})), ("home.insertRows", rows("12:12"))], Enter, BELOW, HERE, Enters, [Live, Reconnect, Reset];
    // The open cell can't be told from one in a new row; the selection stays where it was.
    fn a_value_beside_hers, NONE, [("cell.set", json!({"cell": "F5", "input": "ben"}))], Enter, BELOW, HERE, Parks, [Reconnect];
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

/// Ben's Undo comes as a finished state that doesn't say what it did.
#[test]
fn ben_takes_a_row_back() {
    for open in [false, true] {
        let mut room = Room::new(&[]);
        let before = wb(&room.server);
        room.ben(&[("home.insertRows", rows("2:2"))], Live);
        room.click(CellRef { row: 5, col: 1 });
        if open {
            room.keys("hers");
        }
        let change = Change::State { patch: sync::make_patch(&wb(&room.server), &before) };
        sync::apply(&mut room.server, &change).unwrap();
        room.seq += 1;
        room.hears(&change);
        let mut want = cells(&wb(&room.server));
        if open {
            room.key(Key::Enter);
        }
        want.insert(room.key_of(if open { "r5" } else { "r4" }, "Price"), "v2".into());
        room.fills("v2", Key::Enter);
        room.is(&want, &format!("open {open}"));
    }
}

/// All of a selection moves along: Enter goes on inside it.
#[test]
fn two_ranges_move_along() {
    let taken_out = |at| ("home.deleteRows", rows(at));
    for (op, sel, next, by_row) in [
        (("home.insertRows", rows("2:2")), "D4:D5,B6:B8", "r5", true),
        (("home.insertColumns", cols("A:A")), "E3:E4,C5:C7", "r5", true),
        (taken_out("2:2"), "D2:D3,B4:B6", "r5", true),
        // Part of it: only what is known, tells it.
        (taken_out("6:6"), "D3:D4,B5:B6", "r6", false),
        (taken_out("5:5"), "D3:D4,B5:B6", "r5", false),
        (("home.insertRows", rows("6:6")), "D3:D4,B5:B8", "", false),
    ] {
        for hears in [Live, Reconnect] {
            for open in [false, true] {
                if hears == Reconnect && !by_row {
                    continue;
                }
                let what = format!("{op:?}, {hears:?}, open {open}");
                let mut room = Room::new(&[]);
                room.ada.state_mut().run("selection.set", json!({"range": "D3:D4,B5:B7"})).unwrap();
                room.ada.run_steps(2);
                assert_eq!((room.selected().as_str(), room.at().1.as_str()), ("D3:D4,B5:B7", "B5"), "control");
                if open {
                    room.keys("hers");
                }
                room.ben(std::slice::from_ref(&op), hears);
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
        room.gets(Some(&change), |q, s, seq| q.applied(s, seq, true, 99, &change));
        room.frame();
        room.is(&cells(&before), &format!("open {open}"));
        assert_eq!((room.at(), crate::arrived::texts()), (at, bar), "open {open}: her place, and nothing new is said");
    }
}

/// Where her place can't be told, nothing moves and the bar says to look first; once for the place, and
/// once for what was being typed.
#[test]
fn a_place_that_cannot_be_told() {
    let same = |at: &str| ("edit.clearContents", json!({"range": at}));
    for (what, setup, ops) in [
        ("her row is gone", vec![], vec![("home.deleteRows", rows("5:5"))]),
        (
            "her row was changed and a row came above",
            vec![],
            vec![("cell.set", json!({"cell": "D5", "input": "ben"})), ("home.insertRows", rows("2:2"))],
        ),
        (
            "two rows are the same",
            vec![same("A5:E6"), ("cell.set", json!({"cell": "A5", "input": "twin"})), ("cell.set", json!({"cell": "A6", "input": "twin"}))],
            vec![("home.insertRows", rows("2:2"))],
        ),
        ("rows and columns came", vec![], vec![("home.insertRows", rows("2:2")), ("home.insertColumns", cols("A:A"))]),
    ] {
        for open in [false, true] {
            let what = format!("{what}, open {open}");
            let mut room = Room::new(&setup);
            room.click(CellRef { row: 4, col: 1 });
            if open {
                room.keys("hers");
            }
            room.ben(&ops, Reconnect);
            assert_eq!((room.at().1.as_str(), crate::arrived::texts()), ("B5", vec![LOOK.to_string()]), "{what}");
            let before = cells(&wb(&room.server));
            if open {
                room.key(Key::Enter);
                room.sends();
                assert_eq!(crate::arrived::texts(), [LOOK.to_string(), moved("hers")], "{what}");
            }
            room.is(&before, &what);
        }
    }
}

/// The first empty row below a list holds nothing that proves where it went: when rows may have moved
/// while she was away, the bar says to look.
#[test]
fn the_empty_row_below_a_list() {
    for (ops, at, said) in [
        (vec![("home.insertRows", rows("2:2"))], "B11", true),
        (vec![("home.deleteRows", rows("2:2"))], "B11", true),
        (vec![("cell.set", json!({"cell": "A11", "input": "ben"}))], "B11", true),
        (vec![("cell.set", json!({"cell": "D3", "input": "ben"}))], "B11", false),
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

/// Her own new row has no answer yet when Ben puts one in above: his is counted in the server's rows.
#[test]
fn a_row_above_while_her_own_row_is_on_its_way() {
    for open in [false, true] {
        let mut room = Room::new(&[]);
        let first = room.ada_does(&[("home.insertRows", rows("3:3"))]);
        if open {
            room.ada_types("r4", Value);
        } else {
            room.click(CellRef { row: 5, col: 1 });
        }
        room.ben(&[("home.insertRows", rows("2:2"))], Live);
        room.ada_is_answered(&first);
        let mut want = cells(&wb(&room.server));
        if open {
            room.key(Key::Enter);
            room.sends();
        }
        want.insert(room.key_of(if open { "r5" } else { "r4" }, "Price"), "v2".into());
        room.fills("v2", Key::Enter);
        room.is(&want, &format!("open {open}"));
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
    }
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

/// Tick boxes, all off, prove nothing: not in a column that no row moved, not in a row that no column
/// did. The name of her row (or column) tells where it went; without it the bar says to look.
#[test]
fn a_line_of_equal_values_proves_nothing() {
    let down: Vec<_> = [("edit.clearContents", json!({"range": "B1:E10"})), set("B1", "Done")]
        .into_iter()
        .chain((2..=20).map(|r| set(&format!("B{r}"), "FALSE")))
        .collect();
    let across: Vec<_> = [("edit.clearContents", json!({"range": "A1:E10"}))]
        .into_iter()
        .chain(('A'..='H').map(|c| set(&format!("{c}1"), &format!("h{c}"))))
        .chain(('A'..='T').map(|c| set(&format!("{c}5"), "FALSE")))
        .collect();
    for (setup, op, name, now) in [
        (&down, ("home.deleteRows", rows("2:2")), "A4", "B4"),
        (&down, ("home.insertRows", rows("2:2")), "A6", "B6"),
        (&across, ("home.deleteColumns", cols("A:A")), "A1", "A5"),
        (&across, ("home.insertColumns", cols("A:A")), "C1", "C5"),
    ] {
        for renamed in [false, true] {
            for open in [false, true] {
                let mut room = Room::new(setup);
                room.click(CellRef { row: 4, col: 1 });
                if open {
                    room.keys("hers");
                }
                let mut ops = vec![op.clone()];
                ops.extend(renamed.then(|| set(name, "another name")));
                room.ben(&ops, Reconnect);
                let (at, said) = if renamed { ("B5", vec![LOOK.to_string()]) } else { (now, vec![]) };
                assert_eq!((room.at().1.as_str(), crate::arrived::texts()), (at, said), "{op:?}, renamed {renamed}, open {open}");
            }
        }
    }
}

/// The same when Ben takes a line out before hers and puts a new one in behind it, with its box filled:
/// the line of equal values is just as long as before, and hers is still not where it was.
#[test]
fn equal_values_filled_up_again_prove_nothing() {
    let mut down = vec![("edit.clearContents", json!({"range": "B1:E10"}))];
    down.extend((1..=20).map(|r| set(&format!("B{r}"), "FALSE")));
    let mut across = vec![("edit.clearContents", json!({"range": "A1:E10"}))];
    across.extend(('A'..='H').map(|c| set(&format!("{c}1"), &format!("h{c}"))));
    across.extend(('A'..='T').map(|c| set(&format!("{c}5"), "FALSE")));
    for (setup, out, put_in, filled, name, now) in [
        (&down, ("home.deleteRows", rows("2:2")), ("home.insertRows", rows("15:15")), "B15", "A4", "B4"),
        (&across, ("home.deleteColumns", cols("A:A")), ("home.insertColumns", cols("O:O")), "O5", "A1", "A5"),
    ] {
        for renamed in [false, true] {
            let mut room = Room::new(setup);
            room.click(CellRef { row: 4, col: 1 });
            let mut ops = vec![out.clone(), put_in.clone(), set(filled, "FALSE")];
            ops.extend(renamed.then(|| set(name, "another name")));
            room.ben(&ops, Reconnect);
            let (at, said) = if renamed { ("B5", vec![LOOK.to_string()]) } else { (now, vec![]) };
            assert_eq!((room.at().1.as_str(), crate::arrived::texts()), (at, said), "{out:?}, renamed {renamed}");
        }
    }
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

/// Her row is gone, and a new one holds one of the values hers had: that one is not hers.
#[test]
fn a_new_row_with_one_of_her_values_is_not_hers() {
    for open in [false, true] {
        let mut room = Room::new(&[]);
        room.click(CellRef { row: 4, col: 1 });
        if open {
            room.keys("hers");
        }
        room.ben(&[("home.deleteRows", rows("5:5")), set("D15", "Note r4")], Reconnect);
        assert_eq!((room.at().1.as_str(), crate::arrived::texts()), ("B5", vec![LOOK.to_string()]), "open {open}");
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
