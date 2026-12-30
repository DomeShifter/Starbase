//! Card 528: somebody else changes the sheet while a cell is being typed in. Whatever they do, Enter
//! writes what was typed into the cell the person was looking at or, when that place moved or is
//! gone, nowhere, and then a message shows the whole text. Nobody else's value changes. Rows and columns
//! are recognised by their names, never by their address. Card 706: the message about a place that may
//! have moved stands in the bar, which takes no keys, and Enter goes on to the next cell.
//!
//! Ada is the real grid with real keys and the native queue of card 401; live.rs itself only exists
//! in the browser, so `Room::hears` does what its `Applied`, `act` and `logic` do.
use std::collections::BTreeMap;
use std::sync::Arc;

use egui_kittest::Harness;
use gridcraft_engine::Session;
use gridcraft_engine::core::CellRef;
use gridcraft_engine::model::Workbook;
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::{Value as Json, json};
use starsheets_sync::queue::{Heard, Queue};
use starsheets_sync::{self as sync, Change, ToServer};

const ROWS: [&str; 9] = ["r1", "r2", "r3", "r4", "r5", "r6", "r7", "r8", "r9"];
const HEADS: [&str; 5] = ["Name", "Price", "Qty", "Note", "More"];

/// What she types.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Draft {
    Value,
    /// "=", a click on the quantity of row r2, "*2".
    Formula,
}
use Draft::{Formula, Value};

#[path = "back_again_tests.rs"]
mod back_again;
#[path = "place_tests.rs"]
mod place;

struct Tab {
    s: Session,
    q: Queue,
}

struct Room {
    server: Session,
    seq: u64,
    ben: Tab,
    ada: Harness<'static, SheetApp>,
    q: Queue,
    /// The boxes she got: Enter closes one. What stands in the bar: `crate::arrived::texts`.
    said: Vec<String>,
    /// The active cell became another one (`opencell::arrived`).
    lost: bool,
}

fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    s
}

fn wb(s: &Session) -> Arc<Workbook> {
    s.active().unwrap().wb.clone()
}

/// The workbook as it goes over the line.
fn copy(s: &Session) -> Arc<Workbook> {
    Arc::new(sync::workbook_from_json(&sync::workbook_json(&wb(s)), None).unwrap())
}

/// Every filled cell of every sheet: (sheet, address) and what was entered in it.
fn cells(w: &Workbook) -> BTreeMap<(String, String), String> {
    w.sheets
        .iter()
        .flat_map(|sh| sh.cells.iter().filter(|(_, c)| c.has_content()).map(|(at, c)| ((sh.name.clone(), at.a1()), c.input_text())))
        .collect()
}

/// The cell in row `row` and column `head` of the sheet that has them; None when either is gone.
fn place(w: &Workbook, row: &str, head: &str) -> Option<(String, CellRef)> {
    w.sheets.iter().find_map(|sh| {
        let find = |t: &str| sh.cells.iter().find(|(_, c)| c.input_text() == t).map(|(at, _)| at);
        let (r, c) = (find(row)?, find(head)?);
        Some((sh.name.clone(), CellRef { row: r.row, col: c.col }))
    })
}

impl Room {
    /// Rows r1..r9 below the headings, each cell named after its row and column ("Price r4").
    /// `setup`: what else is in the file before anybody opens it.
    fn new(setup: &[(&str, Json)]) -> Room {
        let mut server = session();
        let mut set = |cell: String, text: &str| server.execute("cell.set", json!({"cell": cell, "input": text})).map(|_| ()).unwrap();
        for (c, head) in HEADS.iter().enumerate() {
            let col = char::from(b'A' + c as u8);
            set(format!("{col}1"), head);
            for (r, row) in ROWS.iter().enumerate() {
                let text = match c {
                    0 => (*row).to_string(),
                    2 => (100 + r).to_string(),
                    _ => format!("{head} {row}"),
                };
                set(format!("{col}{}", r + 2), &text);
            }
        }
        for (id, p) in setup {
            server.execute(id, p.clone()).unwrap();
        }
        Room::with(server)
    }

    /// Both have the server's file open.
    fn with(server: Session) -> Room {
        crate::arrived::empty();
        let join = |s: &mut Session| {
            let mut q = Queue::default();
            q.welcome(s, 1, copy(&server), &Default::default());
            s.sync_log = Some(Vec::new());
            q
        };
        let mut ben = session();
        let ben_q = join(&mut ben);
        let mut app = SheetApp::new(session(), Services::default());
        app.fonts_ready = true;
        let q = join(&mut app.session);
        let mut dates = crate::datepicker::DatePicker::default();
        let mut ada = Harness::builder().with_size(egui::vec2(1280.0, 800.0)).allow_missing_glyphs().with_accessibility_check(false).build_ui_state(
            move |ui, app: &mut SheetApp| {
                crate::opencell::say(app);
                app.ui(ui);
                dates.ui(app, ui);
            },
            app,
        );
        egui_extras::install_image_loaders(&ada.ctx);
        starbase_design::fonts::install_shared_faces(&ada.ctx);
        ada.run_steps(4);
        Room { server, seq: 1, ben: Tab { s: ben, q: ben_q }, ada, q, said: Vec::new(), lost: false }
    }

    fn click(&mut self, at: CellRef) {
        let pos = crate::linkcard::cell_rect(self.ada.state(), at).expect("on screen").center();
        self.press(pos);
    }

    fn press(&mut self, pos: egui::Pos2) {
        self.ada.event(egui::Event::PointerMoved(pos));
        self.ada.run_steps(1);
        for pressed in [true, false] {
            self.ada.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            self.ada.run_steps(1);
        }
        self.ada.run_steps(2);
    }

    fn keys(&mut self, text: &str) {
        for c in text.chars() {
            self.ada.event(egui::Event::Text(c.to_string()));
            self.ada.run_steps(1);
        }
    }

    /// Ada clicks the price of row `row` and types, without Enter.
    fn ada_types(&mut self, row: &str, draft: Draft) {
        let (sheet, at) = place(&wb(&self.ada.state().session), row, "Price").unwrap();
        self.ada.state_mut().run("sheet.activate", json!({"sheet": sheet})).unwrap();
        self.ada.run_steps(2);
        self.click(at);
        match draft {
            Value => self.keys("hers"),
            Formula => {
                self.keys("=");
                let qty = place(&wb(&self.ada.state().session), "r2", "Qty").unwrap().1;
                self.click(qty);
                self.keys("*2");
            }
        }
        let e = self.ada.state().editor.as_ref().expect("control: the cell is open");
        assert_eq!((e.cell, e.text.as_str()), (at, if draft == Value { "hers" } else { "=C3*2" }), "control");
    }

    /// Ada does something; the server has not got it yet.
    fn ada_does(&mut self, ops: &[(&str, Json)]) -> ToServer {
        let app = self.ada.state_mut();
        for (id, p) in ops {
            app.session.execute(id, p.clone()).unwrap_or_else(|e| panic!("{id}: {e}"));
        }
        let mut steps = app.session.sync_log.replace(Vec::new()).unwrap();
        assert_eq!(steps.len(), 1, "control: one change");
        let mut sent = self.q.step(&mut app.session, (steps.remove(0), self.seq), true).send;
        self.ada.run_steps(2);
        sent.remove(0)
    }

    /// The server takes what `ada_does` sent, and answers.
    fn ada_is_answered(&mut self, sent: &ToServer) {
        let ToServer::Change { cseq, .. } = sent else { panic!("{sent:?}") };
        let mine = self.takes(sent);
        self.gets(Some(&mine), |q, s, seq| q.applied(s, seq, true, *cseq, &mine));
        self.frame();
    }

    /// Ben does something; the server has it, and Ada's tab has not heard of it yet.
    fn ben_does(&mut self, id: &str, p: Json) -> Vec<Change> {
        self.ben.s.execute(id, p).unwrap_or_else(|e| panic!("{id}: {e}"));
        let steps = self.ben.s.sync_log.replace(Vec::new()).unwrap();
        let mut out = Vec::new();
        for st in steps {
            let sent = self.ben.q.step(&mut self.ben.s, (st, self.seq), true).send;
            for m in &sent {
                out.push(self.takes(m));
            }
            // Answered: it is done.
            let ToServer::Change { cseq, change, .. } = &sent[0] else { panic!("{sent:?}") };
            self.ben.q.applied(&mut self.ben.s, self.seq, true, *cseq, change);
        }
        out
    }

    /// The server does a tab's change; what the others hear of it.
    fn takes(&mut self, m: &ToServer) -> Change {
        let ToServer::Change { change, .. } = serde_json::from_str(&serde_json::to_string(m).unwrap()).unwrap() else { panic!("{m:?}") };
        sync::apply(&mut self.server, &change).unwrap();
        self.seq += 1;
        change
    }

    /// live.rs: `Applied` with somebody else's change, `act` (the cell goes back on its sheet when
    /// the sheet came whole), then `after_engine`.
    fn hears(&mut self, change: &Change) {
        self.gets(Some(change), |q, s, seq| q.applied(s, seq, false, 0, change));
        self.frame();
    }

    /// The part of `hears` that is done for every message, also when several come in one frame.
    fn gets(&mut self, change: Option<&Change>, message: impl FnOnce(&mut Queue, &mut Session, u64) -> Heard) {
        let app = self.ada.state_mut();
        let shown = wb(&app.session);
        let typing_on = app.editor.as_ref().and_then(|e| shown.sheet(e.sheet_in(&shown)?).map(|sh| sh.name.clone()));
        let heard = message(&mut self.q, &mut app.session, self.seq);
        if heard.rebuilt
            && let (Some(name), Some(d)) = (typing_on, app.session.active())
            && let Some(e) = app.editor.as_mut()
            && e.sheet_in(&d.wb).is_none()
            && let Some(i) = d.wb.sheets.iter().position(|sh| sh.name == name)
        {
            e.sheet = i;
            e.sheet_uid = d.wb.sheets[i].uid.get();
            e.sheet_order = gridcraft_ui_egui::editor::sheet_order(&d.wb);
        }
        self.lost |= crate::opencell::arrived(app, Some(&shown), change, &heard);
    }

    fn frame(&mut self) {
        let app = self.ada.state_mut();
        app.after_engine();
        self.said.extend(app.message.clone().map(|(_, m)| m));
        self.ada.run_steps(2);
    }

    /// Ada types on (`more`: two letters), the last letter in the same frame as Enter; what she did
    /// reaches the server.
    fn enter(&mut self, more: &str) {
        let (first, last) = more.split_at(1);
        self.keys(first);
        assert!(self.ada.state().editor.is_some(), "the cell stays open while she types");
        self.ada.event(egui::Event::Text(last.into()));
        self.ada.key_press(egui::Key::Enter);
        self.ada.run_steps(3);
        let app = self.ada.state();
        let open = app.editor.as_ref().map(|e| (e.sheet, e.sheet_uid, e.cell.a1(), e.text.clone()));
        assert_eq!(open, None, "Enter ended the typing, on {:?}", self.at());
        self.sends();
    }

    /// What she did reaches the server.
    fn sends(&mut self) {
        let app = self.ada.state_mut();
        let steps = app.session.sync_log.replace(Vec::new()).unwrap();
        let mut sent = Vec::new();
        for st in steps {
            sent.extend(self.q.step(&mut app.session, (st, self.seq), true).send);
        }
        for m in &sent {
            self.takes(m);
        }
    }

    /// Enter, then the rule of this file. `row`: the row she was in.
    fn enter_and_check(&mut self, what: &str, row: &str, draft: Draft, end: End) {
        self.enter_more_and_check(what, row, if draft == Value { "hers" } else { "=C3*2" }, "12", end);
    }

    /// The same for any text: `typed`, and `more` typed just before Enter.
    fn enter_more_and_check(&mut self, what: &str, row: &str, typed: &str, more: &str, end: End) {
        let before = cells(&wb(&self.server));
        let hers = place(&wb(&self.server), row, "Price").map(|(sheet, at)| (sheet, at.a1()));
        let text = &format!("{typed}{more}");
        self.enter(more);
        self.said.extend(self.ada.state().message.clone().map(|(_, m)| m));
        let after = cells(&wb(&self.server));
        assert_eq!(after, cells(&wb(&self.ada.state().session)), "{what}: her screen and the file are the same");
        let mut want = before.clone();
        let (mut said, mut bar) = (Vec::new(), Vec::new());
        match end {
            Enters => drop(want.insert(hers.expect("her place"), text.to_string())),
            Parks => bar.push(moved(text)),
            Looks => bar.extend([LOOK.to_string(), moved(text)]),
            Taken => bar.extend([TAKEN.to_string(), moved(text)]),
            Deleted => said.push(format!("The sheet was deleted while you were typing, so this was not entered:\n\n{text}")),
        }
        assert_eq!(after, want, "{what} {text}: the file");
        assert_eq!((&self.said, crate::arrived::texts()), (&said, bar), "{what} {text}: what she is told, in a box and in the bar");
    }

    /// The whole file comes again, as after a lost connection.
    fn joins_again(&mut self) {
        let whole = copy(&self.server);
        self.gets(None, |q, s, seq| q.welcome(s, seq, whole, &Default::default()));
        self.frame();
    }

    /// The selected cell and its sheet, on her screen.
    fn at(&self) -> (String, String) {
        let d = self.ada.state().session.active().unwrap();
        (d.wb.active().unwrap().name.clone(), d.selection.active.a1())
    }
}

/// What the bar says when her place can't be told any more.
const LOOK: &str = "Somebody may have changed the rows or columns, and it can't be told where your place is now. Look where you are before you type.";

/// What it says when her own row or column was taken out: another one is in its place.
const TAKEN: &str = "Somebody deleted the row, column or cells you were in. Look where you are before you type.";

/// What she reads when the place she typed in may have moved.
fn moved(text: &str) -> String {
    format!("Somebody may have changed the rows or columns while you were typing, so this was not entered:\n\n{text}")
}

/// What Enter does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    /// It enters the text in her own cell, and says nothing.
    Enters,
    /// It writes nothing and shows her text in the bar.
    Parks,
    /// The same, after she was told to look where she is.
    Looks,
    /// The same, after she was told that her row or column was deleted.
    Taken,
    /// It writes nothing, and a box shows her text and that the sheet is gone.
    Deleted,
}
use End::{Deleted, Enters, Looks, Parks, Taken};

/// Ada types in the price of r4 (B5), Ben does `id`, Ada presses Enter.
fn while_typing(what: &str, setup: &[(&str, Json)], draft: Draft, ops: &[(&str, Json)], end: End) {
    let mut room = Room::new(setup);
    room.ada_types("r4", draft);
    for (id, p) in ops {
        for change in room.ben_does(id, p.clone()) {
            room.hears(&change);
        }
    }
    room.enter_and_check(what, "r4", draft, end);
}

/// One test per thing Ben does.
macro_rules! cases {
    ($(fn $name:ident, $draft:expr, $setup:expr, $ops:expr, $end:expr;)*) => {$(
        #[test]
        fn $name() {
            while_typing(stringify!($name), &$setup, $draft, &$ops, $end);
        }
    )*};
}

fn rows(at: &str) -> Json {
    json!({"rows": at})
}

fn cols(at: &str) -> Json {
    json!({"cols": at})
}

fn sorted() -> Json {
    json!({"range": "A1:E10", "header": true, "keys": [{"column": "A", "order": "desc"}]})
}

/// Two sheets, hers first.
fn two() -> [(&'static str, Json); 2] {
    [("home.insertSheet", json!({"name": "Two"})), ("sheet.activate", json!({"sheet": 0}))]
}

fn merged(range: &str) -> (&'static str, Json) {
    ("home.mergeCells", json!({"range": range, "force": true}))
}

cases! {
    // Her place stays where it is.
    fn ben_types_elsewhere, Value, [], [("cell.set", json!({"cell": "D8", "input": "ben"}))], Enters;
    fn ben_types_elsewhere_formula, Formula, [], [("cell.set", json!({"cell": "D8", "input": "ben"}))], Enters;
    fn ben_types_in_her_row_and_column, Value, [], [("cell.set", json!({"cell": "D5", "input": "ben"})), ("cell.set", json!({"cell": "B9", "input": "ben"}))], Enters;
    fn row_inserted_below, Value, [], [("home.insertRows", rows("8:8"))], Enters;
    fn column_inserted_right, Value, [], [("home.insertColumns", cols("D:D"))], Enters;
    fn row_inserted_on_another_sheet, Value, two(), [("sheet.activate", json!({"sheet": 1})), ("home.insertRows", rows("2:2"))], Enters;
    fn ben_pastes_elsewhere, Value, [], [("edit.copy", json!({"range": "D8"})), ("edit.paste", json!({"at": "D15"}))], Enters;
    fn ben_pastes_elsewhere_formula, Formula, [], [("edit.copy", json!({"range": "D8"})), ("edit.paste", json!({"at": "D15"}))], Enters;
    fn ben_pastes_in_her_column, Value, [], [("edit.copy", json!({"range": "D8"})), ("edit.paste", json!({"at": "B8"}))], Enters;
    fn ben_pastes_over_her_cell, Value, [], [("edit.copy", json!({"range": "D8"})), ("edit.paste", json!({"at": "B5"}))], Enters;
    fn cells_cut_and_pasted_over_hers, Value, [], [("edit.cut", json!({"range": "D8"})), ("edit.paste", json!({"at": "B5"}))], Enters;
    fn ben_aligns_her_row, Value, [], [("home.alignCenter", json!({"range": "A5:E5"}))], Enters;
    fn ben_filters, Value, [], [("data.filter", json!({"range": "A1:E10"}))], Enters;
    fn sheet_moved, Value, two(), [("sheet.move", json!({"sheet": 0, "to": 1}))], Enters;
    fn sheet_renamed, Value, [], [("sheet.rename", json!({"sheet": 0, "name": "Prices"}))], Enters;
    fn sheet_added_before, Value, [], [("home.insertSheet", json!({"name": "Two"})), ("sheet.move", json!({"sheet": 1, "to": 0}))], Enters;

    fn row_inserted_above, Value, [], [("home.insertRows", rows("2:2"))], Parks;
    fn row_inserted_above_formula, Formula, [], [("home.insertRows", rows("2:2"))], Parks;
    fn row_inserted_between_formula, Formula, [], [("home.insertRows", rows("4:4"))], Parks;
    fn row_inserted_above_with_a_thread_in_the_file, Value, [("review.newComment", json!({"cell": "D9", "text": "hello", "author": "Ed"}))], [("home.insertRows", rows("2:2"))], Parks;
    fn row_deleted_above, Value, [], [("home.deleteRows", rows("2:2"))], Parks;
    fn row_deleted_above_formula, Formula, [], [("home.deleteRows", rows("2:2"))], Parks;
    fn row_of_the_reference_deleted, Formula, [], [("home.deleteRows", rows("3:3"))], Parks;
    fn her_row_deleted, Value, [], [("home.deleteRows", rows("5:5"))], Taken;
    fn column_inserted_left, Value, [], [("home.insertColumns", cols("A:A"))], Parks;
    fn column_inserted_left_formula, Formula, [], [("home.insertColumns", cols("A:A"))], Parks;
    fn column_deleted_left, Value, [("home.insertColumns", cols("A:A"))], [("home.deleteColumns", cols("A:A"))], Parks;
    fn her_column_deleted, Value, [], [("home.deleteColumns", cols("B:B"))], Taken;
    fn cells_inserted_above, Value, [], [("home.insertCells", json!({"range": "A2:E2", "shift": "down"}))], Parks;
    fn range_sorted, Value, [], [("data.sort", sorted())], Looks;
    fn range_sorted_her_column_empty, Value, [("edit.clearContents", json!({"range": "B2:B10"}))], [("data.sort", sorted())], Looks;
    fn range_sorted_formula, Formula, [], [("data.sort", sorted())], Looks;
    fn her_row_cut_and_pasted_away, Value, [], [("edit.cut", json!({"range": "A5:E5"})), ("edit.paste", json!({"at": "A15"}))], Parks;
    fn inserted_and_deleted_again, Value, [], [("home.insertRows", rows("2:2")), ("home.deleteRows", rows("2:2"))], Parks;
    fn merged_and_row_inserted_above, Value, [merged("B5:B6")], [("home.insertRows", rows("2:2"))], Parks;
    fn merged_and_row_deleted_above, Value, [merged("B5:B6")], [("home.deleteRows", rows("2:2"))], Parks;
    fn a_merge_above_moves_onto_her_address, Value, [merged("B3:B4")], [("home.insertRows", rows("2:2"))], Parks;
    fn a_merge_laid_over_her_cell, Value, [("edit.clearContents", json!({"range": "B4:B5"}))], [merged("B4:B5")], Parks;

    fn her_sheet_deleted, Value, two(), [("home.deleteSheet", json!({"sheet": 0}))], Deleted;
    fn her_last_sheet_deleted, Value, [("home.insertSheet", json!({"name": "Two"})), ("sheet.move", json!({"sheet": 0, "to": 1})), ("sheet.activate", json!({"sheet": 1}))], [("home.deleteSheet", json!({"sheet": 1}))], Deleted;
}

/// Only the log of the insert tells it: nothing else in her row or column.
#[test]
fn a_row_above_an_empty_place() {
    let mut room = Room::new(&[("edit.clearContents", json!({"range": "B1:B10"})), ("edit.clearContents", json!({"range": "A4:E5"}))]);
    room.click(CellRef { row: 4, col: 1 });
    room.keys("hers");
    let ben = room.ben_does("home.insertRows", rows("2:2"));
    room.hears(&ben[0]);
    assert!(room.ada.state().session.active().unwrap().edits.is_none(), "the log is off again");
    room.enter_and_check("a_row_above_an_empty_place", "r4", Value, Parks);
}

/// Her row holds nothing else: her column tells it.
#[test]
fn sorted_around_an_empty_row() {
    let mut room = Room::new(&[("edit.clearContents", json!({"range": "A5:E5"}))]);
    room.click(CellRef { row: 4, col: 1 });
    room.keys("hers");
    let ben = room.ben_does("data.sort", json!({"range": "B1:B10", "header": true, "keys": [{"column": "B", "order": "desc"}]}));
    room.hears(&ben[0]);
    room.enter_and_check("sorted_around_an_empty_row", "r4", Value, Looks);
}

/// Ben does `id` and takes it back while she types: the server sends a finished state that doesn't
/// say what made it, as it does with imported values.
fn while_ben_undoes(what: &str, id: &str, p: Json, end: End) {
    let mut room = Room::new(&[("cell.set", json!({"cell": "E5", "input": "=D15"})), ("cell.set", json!({"cell": "D20", "input": "x"}))]);
    let before = wb(&room.server);
    for c in room.ben_does(id, p) {
        room.hears(&c);
    }
    room.ada_types("r4", Value);
    let change = Change::State { patch: sync::make_patch(&wb(&room.server), &before) };
    sync::apply(&mut room.server, &change).unwrap();
    room.seq += 1;
    room.hears(&change);
    room.enter_and_check(what, "r4", Value, end);
}

#[test]
fn ben_undoes_a_row_above() {
    while_ben_undoes("ben_undoes_a_row_above", "home.insertRows", rows("2:2"), Looks);
}

/// The result of a formula in her row changes with it.
#[test]
fn ben_undoes_something_elsewhere() {
    while_ben_undoes("ben_undoes_something_elsewhere", "cell.set", json!({"cell": "D15", "input": "ben"}), Enters);
}

/// As when he types there: her Enter counts.
#[test]
fn ben_undoes_a_value_in_her_cell() {
    while_ben_undoes("ben_undoes_a_value_in_her_cell", "cell.set", json!({"cell": "B5", "input": "ben"}), Enters);
}

#[test]
fn ben_undoes_an_alignment() {
    while_ben_undoes("ben_undoes_an_alignment", "home.alignCenter", json!({"range": "A5:E5"}), Enters);
}

/// Her sheet comes back under its old name: it was not deleted.
#[test]
fn ben_undoes_a_new_name() {
    while_ben_undoes("ben_undoes_a_new_name", "sheet.rename", json!({"sheet": 0, "name": "Prices"}), Enters);
}

/// Her tab gets the whole file again while she types: `Reset`, and `Welcome` after a reconnect.
#[test]
fn the_whole_file_comes_again() {
    for reconnect in [false, true] {
        for (id, p, end) in [
            ("home.insertRows", rows("2:2"), Looks),
            ("cell.set", json!({"cell": "D15", "input": "ben"}), Enters),
            ("home.insertRows", rows("15:15"), Enters),
        ] {
            let mut room = Room::new(&[]);
            room.ada_types("r4", Value);
            room.ben_does(id, p);
            let whole = copy(&room.server);
            room.gets(None, |q, s, seq| if reconnect { q.welcome(s, seq, whole, &Default::default()) } else { q.reset(s, seq, whole) });
            room.frame();
            room.enter_and_check(&format!("whole file, reconnect {reconnect}, {id}"), "r4", Value, end);
        }
    }
}

/// Something she did just before is still on its way when Ben's change comes in.
#[test]
fn while_her_last_change_is_on_its_way() {
    let below = ("home.insertRows", rows("8:8"), Enters);
    for (id, p, end) in [("home.insertRows", rows("2:2"), Parks), below, ("cell.set", json!({"cell": "D15", "input": "ben"}), Enters)] {
        let mut room = Room::new(&[]);
        let first = room.ada_does(&[("cell.set", json!({"cell": "E9", "input": "first"}))]);
        room.ada_types("r4", Value);
        let ben = room.ben_does(id, p);
        room.hears(&ben[0]);
        room.ada_is_answered(&first);
        room.enter_and_check("while_her_last_change_is_on_its_way", "r4", Value, end);
    }
}

/// Her own row change is still on its way, and Ben inserts a row right at hers: the server's
/// rows are not the ones she counts in.
fn while_her_row_is_on_its_way(what: &str, id: &str, p: Json) {
    let mut room = Room::new(&[]);
    let first = room.ada_does(&[(id, p)]);
    room.ada_types("r4", Value);
    let at = place(&wb(&room.server), "r4", "Price").unwrap().1.row + 1;
    let ben = room.ben_does("home.insertRows", rows(&format!("{at}:{at}")));
    room.hears(&ben[0]);
    room.ada_is_answered(&first);
    room.enter_and_check(what, "r4", Value, Looks);
}

#[test]
fn her_own_deleted_row_is_on_its_way() {
    while_her_row_is_on_its_way("her_own_deleted_row_is_on_its_way", "home.deleteRows", rows("3:3"));
}

#[test]
fn her_own_inserted_row_is_on_its_way() {
    while_her_row_is_on_its_way("her_own_inserted_row_is_on_its_way", "home.insertRows", rows("3:3"));
}

/// The whole file comes again meanwhile: her row is put back on it, so her place is the same.
#[test]
fn the_whole_file_while_her_own_row_is_on_its_way() {
    let mut room = Room::new(&[]);
    let first = room.ada_does(&[("home.insertRows", rows("3:3"))]);
    room.ada_types("r4", Value);
    let whole = copy(&room.server);
    room.gets(None, |q, s, seq| q.reset(s, seq, whole));
    room.frame();
    room.ada_is_answered(&first);
    room.enter_and_check("the_whole_file_while_her_own_row_is_on_its_way", "r4", Value, Enters);
}

/// Her copied row, inserted above, goes as whole sheets: it is off her screen as soon as Ben types,
/// until the server answers.
#[test]
fn her_own_inserted_copy_is_off_the_screen() {
    let mut room = Room::new(&[]);
    let sent =
        room.ada_does(&[("edit.copy", json!({"range": "3:3"})), ("selection.set", json!({"range": "2:2"})), ("home.insertCopiedCells", json!({}))]);
    assert!(matches!(&sent, ToServer::Change { change: Change::State { .. }, .. }), "control: whole sheets");
    room.ada_types("r4", Value);
    let was = room.ada.state().editor.as_ref().unwrap().cell;
    assert_ne!(Some(was), place(&wb(&room.server), "r4", "Price").map(|(_, at)| at), "control: it moved r4 on her screen");
    let ben = room.ben_does("cell.set", json!({"cell": "D15", "input": "ben"}));
    room.hears(&ben[0]);
    room.enter_and_check("her_own_inserted_copy_is_off_the_screen", "r4", Value, Looks);
}

/// The message shows what was typed as it was typed, also when it reads like one of GridCraft's messages.
#[test]
fn the_message_keeps_her_words() {
    for typed in ["the protected sheet", "this does not parse"] {
        let mut room = Room::new(&[]);
        room.click(CellRef { row: 4, col: 1 });
        room.keys(typed);
        let ben = room.ben_does("home.insertRows", rows("2:2"));
        room.hears(&ben[0]);
        room.ada.key_press(egui::Key::Enter);
        room.ada.run_steps(3);
        assert_eq!((room.ada.state().message.as_ref(), crate::arrived::texts()), (None, vec![moved(typed)]));
    }
}

// ---- card 706: typing goes on after a cell that may have moved ----

/// Ben changes a value beside hers while her connection is away. When she comes back nothing tells that
/// from a moved row, so what she types is not entered, but each key goes on to its next cell and the
/// value after it lands there: with time in between, and with both in one frame (a slow page). When
/// Ben was first and she opens the cell after it, there is nothing to say.
#[test]
fn typing_goes_on_after_a_cell_that_may_have_moved() {
    use egui::{Key, Modifiers};
    for (key, shift, next) in
        [(Key::Enter, false, "B6"), (Key::Enter, true, "B4"), (Key::Tab, false, "C5"), (Key::Tab, true, "A5"), (Key::ArrowDown, false, "B6")]
    {
        for one_frame in [false, true] {
            for ben_first in [false, true] {
                let what = format!("{key:?}, shift {shift}, one frame {one_frame}, Ben first {ben_first}");
                let mut room = Room::new(&[]);
                room.ben_does("cell.set", json!({"cell": "D5", "input": "ben"}));
                if ben_first {
                    room.joins_again();
                }
                room.ada_types("r4", Value);
                if !ben_first {
                    room.joins_again();
                }
                let mut want = cells(&wb(&room.server));
                let modifiers = if shift { Modifiers::SHIFT } else { Modifiers::NONE };
                let press = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
                // `event` would draw a frame for each of them.
                room.ada.input_mut().events.extend([egui::Event::ModifiersChanged(modifiers), press(true)]);
                if !one_frame {
                    room.ada.run_steps(1);
                }
                room.ada.input_mut().events.push(egui::Event::Text("n".into()));
                room.ada.run_steps(1);
                room.ada.input_mut().events.extend([press(false), egui::Event::ModifiersChanged(Modifiers::NONE)]);
                room.ada.run_steps(1);
                room.keys("ext");
                room.ada.key_press(Key::Enter);
                room.ada.run_steps(3);
                room.sends();
                want.insert(("Sheet1".into(), next.into()), "next".into());
                if ben_first {
                    want.insert(("Sheet1".into(), "B5".into()), "hers".into());
                }
                assert_eq!(cells(&wb(&room.server)), want, "{what}: the file");
                assert_eq!(cells(&wb(&room.ada.state().session)), want, "{what}: her screen");
                let bar = if ben_first { vec![] } else { vec![LOOK.to_string(), moved("hers")] };
                assert_eq!((room.ada.state().message.as_ref(), crate::arrived::texts()), (None, bar), "{what}: what she is told");
            }
        }
    }
}

/// Three connections lost one after another, each with a cell open: every value is named, and the ones
/// between them are in their own cells.
#[test]
fn every_value_that_was_not_entered_is_named() {
    let mut room = Room::new(&[]);
    room.click(CellRef { row: 11, col: 1 });
    let mut want = cells(&wb(&room.server));
    for n in 0..3 {
        room.keys(&format!("lost{n}"));
        let at = format!("E{}", 12 + 2 * n);
        room.ben_does("cell.set", json!({"cell": at, "input": "ben"}));
        want.insert(("Sheet1".into(), at), "ben".into());
        room.joins_again();
        room.ada.key_press(egui::Key::Enter);
        room.ada.run_steps(3);
        room.keys(&format!("kept{n}"));
        room.ada.key_press(egui::Key::Enter);
        room.ada.run_steps(3);
        room.sends();
        want.insert(("Sheet1".into(), format!("B{}", 13 + 2 * n)), format!("kept{n}"));
    }
    assert_eq!(cells(&wb(&room.server)), want, "the file");
    let bar: Vec<_> = (0..3).flat_map(|n| [LOOK.to_string(), moved(&format!("lost{n}"))]).collect();
    assert_eq!((room.ada.state().message.as_ref(), crate::arrived::texts()), (None, bar));
}

/// After her cell may have moved, more happens to her sheet before she presses Enter: another sheet
/// comes in front of it, or it is deleted. What she types next never
/// lands on another sheet.
#[test]
fn her_sheet_moves_or_goes_after_her_cell_may_have_moved() {
    for deleted in [false, true] {
        let mut room = Room::new(&two());
        room.ada_types("r4", Value);
        for ben in room.ben_does("home.insertRows", rows("2:2")) {
            room.hears(&ben);
        }
        let more = if deleted { ("home.deleteSheet", json!({"sheet": 0})) } else { ("sheet.move", json!({"sheet": 0, "to": 1})) };
        for ben in room.ben_does(more.0, more.1) {
            room.hears(&ben);
        }
        room.enter_and_check(more.0, "r4", Value, if deleted { Deleted } else { Parks });
        let at = room.at();
        if deleted {
            assert_eq!(at.0, "Two", "the box takes the keys, so nothing is typed here unseen");
        } else {
            assert_eq!(at, ("Sheet1".into(), "B7".into()), "her own sheet, below her row where it is now");
        }
    }
}

/// The same with the other sheet in view, as when a formula points at it: Enter goes back to her own
/// sheet, which has another place by then.
#[test]
fn enter_goes_back_to_her_own_sheet_after_it_moved() {
    let mut room = Room::new(&two());
    room.ada_types("r4", Value);
    for ben in room.ben_does("home.insertRows", rows("2:2")) {
        room.hears(&ben);
    }
    room.ada.state_mut().session.run("sheet.activate", json!({"sheet": 1})).unwrap();
    for ben in room.ben_does("sheet.move", json!({"sheet": 0, "to": 1})) {
        room.hears(&ben);
    }
    assert_eq!(room.at().0, "Two", "control: the other sheet is in view");
    assert!(room.ada.state_mut().commit_edit(1, 0, false, false));
    room.ada.run_steps(3);
    // Not the cell: GridCraft forgets what was selected on a sheet that moves while another is in view.
    assert_eq!(room.at().0, "Sheet1", "her own sheet");
    assert_eq!(crate::arrived::texts(), [moved("hers")]);
}

/// Why a cell that somebody only filled beside hers still counts as moved. Ada types a name in the first
/// empty row, and while her connection is away Ben either types in that same row, or puts a new row in
/// above it and fills that. The file is the same afterwards, to the last cell; but in the second case her
/// row is one down, and her text would land in Ben's new row. The same for a column.
#[test]
fn a_row_put_in_and_filled_looks_like_a_row_that_was_filled() {
    for (put_in, at, beside) in [(("home.insertRows", rows("11:11")), "B11", "A11"), (("home.insertColumns", cols("F:F")), "F5", "F1")] {
        let mut after = Vec::new();
        for moves in [false, true] {
            let mut room = Room::new(&[]);
            room.click(CellRef::parse(at).unwrap());
            room.keys("hers");
            if moves {
                room.ben_does(put_in.0, put_in.1.clone());
            }
            room.ben_does("cell.set", json!({"cell": beside, "input": "ben"}));
            after.push(cells(&wb(&room.server)));
            room.joins_again();
            room.enter_more_and_check(&format!("{at}, moved {moves}"), "r4", "hers", "12", Looks);
        }
        assert_eq!(after[0], after[1], "{at}: nothing in the file tells them apart");
    }
}

/// Without a lost connection: her own new row has no answer yet, and Ben types something elsewhere. Her
/// cell counts as moved then too (the server's rows are not hers yet); the next value is in its own cell.
#[test]
fn ben_types_elsewhere_while_her_own_row_is_on_its_way() {
    let mut room = Room::new(&[]);
    let first = room.ada_does(&[("home.insertRows", rows("3:3"))]);
    room.ada_types("r4", Value);
    let ben = room.ben_does("cell.set", json!({"cell": "D15", "input": "ben"}));
    room.hears(&ben[0]);
    room.ada_is_answered(&first);
    room.enter_and_check("ben_types_elsewhere_while_her_own_row_is_on_its_way", "r4", Value, Parks);
    assert_eq!(room.at().1, "B7", "she goes on below");
}

/// Several messages in one frame: her sheet has another number when it comes as a whole.
#[test]
fn a_sheet_before_hers_and_a_paste_in_one_frame() {
    let mut room = Room::new(&[]);
    room.ada_types("r4", Value);
    let mut all = room.ben_does("home.insertSheet", json!({"name": "Two"}));
    all.extend(room.ben_does("sheet.move", json!({"sheet": 1, "to": 0})));
    room.ben_does("sheet.activate", json!({"sheet": 1}));
    room.ben_does("edit.copy", json!({"range": "D8"}));
    all.extend(room.ben_does("edit.paste", json!({"at": "D15"})));
    assert_eq!(all.len(), 3);
    for c in &all {
        room.gets(Some(c), |q, s, seq| q.applied(s, seq, false, 0, c));
    }
    room.frame();
    room.enter_and_check("a_sheet_before_hers_and_a_paste_in_one_frame", "r4", Value, Enters);
}

/// Her place moved, and then Ben pastes: the cell doesn't come back to life in the wrong row.
#[test]
fn a_paste_after_her_place_moved() {
    let mut room = Room::new(&[]);
    room.ada_types("r4", Value);
    let mut all = room.ben_does("home.insertRows", rows("2:2"));
    room.ben_does("edit.copy", json!({"range": "D8"}));
    all.extend(room.ben_does("edit.paste", json!({"at": "D15"})));
    for c in &all {
        room.hears(c);
    }
    room.enter_and_check("a_paste_after_her_place_moved", "r4", Value, Parks);
}

/// She has only looked into her cell when Ben deletes its row: Escape leaves her in another row.
#[test]
fn escape_after_her_row_was_deleted() {
    let mut room = Room::new(&[]);
    room.click(CellRef { row: 4, col: 1 });
    room.ada.key_press(egui::Key::F2);
    room.ada.run_steps(2);
    let ben = room.ben_does("home.deleteRows", rows("5:5"));
    room.hears(&ben[0]);
    room.ada.key_press(egui::Key::Escape);
    room.ada.run_steps(3);
    assert!(room.ada.state().editor.is_none() && room.ada.state().message.is_none());
    assert_eq!(crate::arrived::texts(), [TAKEN]);
}

/// F2 and Enter without typing or with everything taken out, or Escape: there is no text to show.
#[test]
fn nothing_typed_nothing_said() {
    for (key, empty) in [(egui::Key::Enter, false), (egui::Key::Enter, true), (egui::Key::Escape, false)] {
        let mut room = Room::new(&[]);
        room.click(CellRef { row: 4, col: 1 });
        room.ada.key_press(egui::Key::F2);
        room.ada.run_steps(2);
        if empty {
            room.ada.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            room.ada.key_press(egui::Key::Delete);
            room.ada.run_steps(2);
        }
        assert_eq!(room.ada.state().editor.as_ref().unwrap().text.is_empty(), empty);
        let ben = room.ben_does("home.insertRows", rows("2:2"));
        room.hears(&ben[0]);
        let before = cells(&wb(&room.ada.state().session));
        room.ada.key_press(key);
        room.ada.run_steps(3);
        assert!(room.ada.state().editor.is_none() && room.ada.state().message.is_none(), "{key:?}");
        assert!(crate::arrived::texts().is_empty(), "{key:?}");
        assert_eq!(cells(&wb(&room.ada.state().session)), before);
    }
}

/// A new version of Starbase loads the page again: the text is kept with why it can't be entered.
#[test]
fn what_is_kept_over_a_reload() {
    let mut room = Room::new(&[]);
    room.ada_types("r4", Value);
    assert_eq!(crate::opencell::lost(room.ada.state()), None);
    let ben = room.ben_does("home.insertRows", rows("2:2"));
    room.hears(&ben[0]);
    assert!(crate::opencell::lost(room.ada.state()).is_some_and(|t| t.ends_with(":\n\nhers")));
}

/// Card 533: Ada types `typed` in the price of r4 (B5), Ben does `ops`, which leave her cell where it
/// is, and Ada types "+1" and Enter.
fn while_pointing(typed: &str, setup: &[(&str, Json)], ops: &[(&str, Json)], end: End) {
    let what = format!("{typed}, {ops:?}");
    let mut room = Room::new(setup);
    room.click(CellRef { row: 4, col: 1 });
    room.keys(typed);
    assert_eq!(room.ada.state().editor.as_ref().map(|e| (e.cell.a1(), e.text.clone())), Some(("B5".into(), typed.into())), "control: {what}");
    for (id, p) in ops {
        for change in room.ben_does(id, p.clone()) {
            room.hears(&change);
        }
    }
    room.enter_more_and_check(&what, "r4", typed, "+1", end);
}

/// One test per thing Ben does, with all the formulas it matters to.
macro_rules! pointing {
    ($(fn $name:ident(), [$($typed:expr),*], $setup:expr, $ops:expr, $end:expr;)*) => {$(
        #[test]
        fn $name() {
            for typed in [$($typed),*] {
                while_pointing(typed, &$setup, &$ops, $end);
            }
        }
    )*};
}

/// Ben inserts row 2 on the sheet "Two".
fn row_on_two() -> [(&'static str, Json); 2] {
    [("sheet.activate", json!({"sheet": 1})), ("home.insertRows", rows("2:2"))]
}

pointing! {
    // What she points to moved, grew, shrank or is gone.
    fn pointing_below_an_inserted_row(), ["=C9", "=$C$9", "=SUM(C6:C9)", "=SUM(C6:C9", "=SUM(9:9)", "+C9", "-C9", "=c9*2"], [], [("home.insertRows", rows("7:7"))], Parks;
    fn pointing_below_a_deleted_row(), ["=C9", "=SUM(C6:C9)"], [], [("home.deleteRows", rows("7:7"))], Parks;
    fn pointing_at_a_deleted_row(), ["=C9", "=SUM(C6:C9)"], [], [("home.deleteRows", rows("9:9"))], Parks;
    fn pointing_right_of_an_inserted_column(), ["=C9", "=SUM(C6:C9)", "=SUM(C:C)"], [], [("home.insertColumns", cols("C:C"))], Parks;
    fn pointing_at_a_deleted_column(), ["=C9", "=D9", "=SUM(C:D)"], [], [("home.deleteColumns", cols("C:C"))], Parks;
    fn pointing_below_inserted_cells(), ["=C9"], [], [("home.insertCells", json!({"range": "C7", "shift": "down"}))], Parks;
    fn pointing_at_another_sheet_with_a_new_row(), ["=Two!A5", "='Two'!A5", "=C9+two!A5"], two(), row_on_two(), Parks;
    fn pointing_at_a_row_that_was_moved(), ["=C7", "=C8"], [], [("sheet.moveRows", json!({"rows": "7:7", "before": 9}))], Parks;
    // Half a text or a sheet's name can't be read yet; what stands before it can.
    fn pointing_before_an_open_quote(), ["=C9&\"no", "=C9&'Tw", "=C9&'Two'"], [], [("home.insertRows", rows("7:7"))], Parks;
    fn pointing_down_to_a_column_that_moved(), ["=SUM(C2:E)", "=SUM($C$2:$E)", "=SUM(E2:C)"], [], [("home.insertColumns", cols("D:D"))], Parks;
    fn pointing_down_to_a_deleted_column(), ["=SUM(C2:E)"], [], [("home.deleteColumns", cols("E:E"))], Parks;
    // A sort says nothing of what it moved.
    fn pointing_into_a_sorted_column(), ["=C9"], [], [("data.sort", json!({"range": "C7:C10", "header": false, "keys": [{"column": "C", "order": "desc"}]}))], Parks;

    // It is where it was.
    fn pointing_above_an_inserted_row(), ["=C9", "=SUM(C6:C9)", "=C9&\"no\"", "=SUM(9:9)"], [], [("home.insertRows", rows("12:12"))], Enters;
    fn pointing_at_a_whole_column_with_a_new_row(), ["=SUM(C:C)", "=LOG10(100)", "=\"C9\""], [], [("home.insertRows", rows("7:7"))], Enters;
    fn pointing_at_a_whole_column_with_a_row_less(), ["=SUM(C:C)"], [], [("home.deleteRows", rows("7:7"))], Enters;
    fn pointing_at_a_whole_row_with_a_column_less(), ["=SUM(9:9)"], [], [("home.deleteColumns", cols("D:D"))], Enters;
    fn pointing_down_a_column_with_a_new_row(), ["=SUM(C2:C)"], [], [("home.insertRows", rows("7:7"))], Enters;
    fn pointing_down_a_column_with_a_row_less(), ["=SUM(C2:C)"], [], [("home.deleteRows", rows("7:7"))], Enters;
    fn pointing_left_of_an_inserted_column(), ["=C9"], [], [("home.insertColumns", cols("D:D"))], Enters;
    fn pointing_here_with_a_new_row_on_another_sheet(), ["=C9"], two(), row_on_two(), Enters;
    fn pointing_at_another_sheet_with_a_new_row_here(), ["=Two!A9"], two(), [("home.insertRows", rows("7:7"))], Enters;
    fn pointing_below_a_row_that_was_moved(), ["=C15"], [], [("sheet.moveRows", json!({"rows": "7:7", "before": 9}))], Enters;
    // No formula, though it reads like an address.
    fn a_word_that_reads_like_an_address(), ["C9", "-don't use C9"], [], [("home.insertRows", rows("7:7"))], Enters;
}

/// She opens a formula with F2 and leaves it as it is: it follows its cells, and she is told nothing.
#[test]
fn a_formula_only_looked_at_follows() {
    let mut room = Room::new(&[("cell.set", json!({"cell": "B5", "input": "=C9"}))]);
    room.click(CellRef { row: 4, col: 1 });
    room.ada.key_press(egui::Key::F2);
    room.ada.run_steps(2);
    assert_eq!(room.ada.state().editor.as_ref().map(|e| e.text.as_str()), Some("=C9"), "control");
    let ben = room.ben_does("home.insertRows", rows("7:7"));
    room.hears(&ben[0]);
    room.ada.key_press(egui::Key::Enter);
    room.ada.run_steps(3);
    room.sends();
    assert!(room.ada.state().editor.is_none() && room.ada.state().message.is_none() && crate::arrived::texts().is_empty());
    for w in [wb(&room.server), wb(&room.ada.state().session)] {
        assert_eq!(cells(&w).get(&("Sheet1".into(), "B5".into())).map(String::as_str), Some("=C10"));
    }
}

/// Card 533: the calendar of B5 is open, Ben does `id`, and Ada clicks where "Today" is or was.
fn with_the_calendar_open(id: &str, p: Json, writes: bool, said: &[&str]) {
    use egui_kittest::kittest::Queryable;
    let any_day = json!({"range": "B5", "type": "date", "operator": "between", "formula1": "1", "formula2": "2958465"});
    let mut room = Room::new(&[("data.validation", any_day)]);
    room.click(CellRef { row: 4, col: 1 });
    room.ada.key_press(egui::Key::F2);
    room.ada.run_steps(3);
    let today = room.ada.get_by_label("Today").rect().center();
    let ben = room.ben_does(id, p);
    room.hears(&ben[0]);
    let open = room.ada.query_by_label("Today").is_some();
    let before = cells(&wb(&room.server));
    room.press(today);
    room.sends();
    let after = cells(&wb(&room.server));
    let changed: Vec<_> = after.iter().filter(|(at, text)| before.get(at) != Some(text)).map(|(at, _)| at.1.as_str()).collect();
    assert_eq!(changed, if writes { vec!["B5"] } else { vec![] }, "{id}: written");
    assert_eq!(before.len(), after.len(), "{id}: nothing emptied");
    assert_eq!(open, writes, "{id}: the calendar was still open");
    assert_eq!(
        (&room.ada.state().message, crate::arrived::texts()),
        (&None, said.iter().map(|t| (*t).to_string()).collect()),
        "{id}: she typed nothing"
    );
}

#[test]
fn a_day_picked_after_a_row_above() {
    with_the_calendar_open("home.insertRows", rows("2:2"), false, &[]);
}

#[test]
fn a_day_picked_after_her_row_is_deleted() {
    with_the_calendar_open("home.deleteRows", rows("5:5"), false, &[TAKEN]);
}

#[test]
fn a_day_picked_after_a_column_left() {
    with_the_calendar_open("home.insertColumns", cols("A:A"), false, &[]);
}

#[test]
fn a_day_picked_after_a_row_below() {
    with_the_calendar_open("home.insertRows", rows("8:8"), true, &[]);
}

/// Card 529: joined again, a value of hers in the same row turns out not to be in the file. Nobody
/// moved anything: the cell she types in stays open. When Ben did move rows, it is parked as ever.
#[test]
fn open_cell_stays_when_her_own_value_beside_it_was_refused() {
    for ben_moves in [false, true] {
        let mut room = Room::new(&[]);
        room.ada_does(&[("cell.set", json!({"cell": "D4", "input": "refused"}))]);
        room.ada_types("r3", Value);
        if ben_moves {
            room.ben_does("home.insertRows", json!({"rows": "2:2"}));
        }
        let now = copy(&room.server);
        let done = sync::taken::Done { upto: 1, unsure_to: 0, refused: vec![(1, "why".into())] };
        room.gets(None, |q, s, seq| q.welcome(s, seq, now, &done));
        room.frame();
        room.enter_and_check("joined again", "r3", Value, if ben_moves { Looks } else { Enters });
    }
}
