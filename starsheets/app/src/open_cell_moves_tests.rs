//! Card 528: somebody else changes the sheet while a cell is being typed in. Whatever they do, Enter
//! writes what was typed into the cell the person was looking at (its row and column, wherever they
//! are now) or, when that place is gone, nowhere, and then the text is shown. Nobody else's value
//! changes. Rows and columns are recognised by their names, never by their address.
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
use starsheets_sync::queue::Queue;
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
    /// The boxes she got: Enter closes one.
    said: Vec<String>,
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
        let mut ada = Harness::builder().with_size(egui::vec2(1280.0, 800.0)).allow_missing_glyphs().with_accessibility_check(false).build_ui_state(
            |ui, app: &mut SheetApp| {
                app.ui(ui);
            },
            app,
        );
        egui_extras::install_image_loaders(&ada.ctx);
        starbase_design::fonts::install_shared_faces(&ada.ctx);
        ada.run_steps(4);
        Room { server, seq: 1, ben: Tab { s: ben, q: ben_q }, ada, q, said: Vec::new() }
    }

    fn click(&mut self, at: CellRef) {
        let pos = crate::linkcard::cell_rect(self.ada.state(), at).expect("on screen").center();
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
        let at = place(&wb(&self.ada.state().session), row, "Price").unwrap().1;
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
        let app = self.ada.state_mut();
        let typing_on = app.editor.as_ref().and_then(|e| app.session.active()?.wb.sheet(e.sheet).map(|sh| sh.name.clone()));
        let heard = self.q.applied(&mut app.session, self.seq, false, 0, change);
        self.after(typing_on, heard.rebuilt);
    }

    fn after(&mut self, typing_on: Option<String>, rebuilt: bool) {
        let app = self.ada.state_mut();
        if rebuilt
            && let (Some(name), Some(d)) = (typing_on, app.session.active())
            && let Some(e) = app.editor.as_mut()
            && e.sheet_in(&d.wb).is_none()
            && let Some(i) = d.wb.sheets.iter().position(|sh| sh.name == name)
        {
            e.sheet = i;
            e.sheet_uid = d.wb.sheets[i].uid.get();
            e.sheet_order = gridcraft_ui_egui::editor::sheet_order(&d.wb);
        }
        app.after_engine();
        self.said.extend(app.message.clone().map(|(_, m)| m));
        self.ada.run_steps(2);
    }

    /// Ada presses Enter; what she did reaches the server.
    fn enter(&mut self) {
        self.ada.key_press(egui::Key::Enter);
        self.ada.run_steps(3);
        assert!(self.ada.state().editor.is_none(), "Enter ended the typing");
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

    /// Enter, then the rule of this file. `row`: the row she was in; `was`: the file before Enter.
    fn enter_and_check(&mut self, what: &str, row: &str, draft: Draft) {
        let before = cells(&wb(&self.server));
        let hers = place(&wb(&self.server), row, "Price").map(|(sheet, at)| (sheet, at.a1()));
        let text = match draft {
            Value => "hers".to_string(),
            Formula => place(&wb(&self.server), "r2", "Qty").map_or("=#REF!*2".to_string(), |(_, at)| format!("={}*2", at.a1())),
        };
        self.enter();
        let after = cells(&wb(&self.server));
        assert_eq!(after, cells(&wb(&self.ada.state().session)), "{what}: her screen and the file are the same");
        let changed: Vec<String> = before
            .keys()
            .chain(after.keys())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .filter(|k| before.get(*k) != after.get(*k))
            .map(|k| format!("{}!{}: {:?} -> {:?}", k.0, k.1, before.get(k).map_or("", |v| v), after.get(k).map_or("", |v| v)))
            .collect();
        self.said.extend(self.ada.state().message.clone().map(|(_, m)| m));
        let said = &self.said;
        let typed = if draft == Value { "hers" } else { "*2" };
        let shown = said.iter().any(|m| m.contains(typed));
        let mut want = before.clone();
        if let Some(hers) = &hers {
            want.insert(hers.clone(), text.clone());
        }
        let ok = (hers.is_some() && after == want) || (after == before && shown);
        let line = format!("TABLE {what} | {draft:?} | her cell is now {hers:?}, should hold {text:?} | changed: {changed:?} | said: {said:?}");
        println!("{} {line}", if ok { "OK  " } else { "BAD " });
        assert!(ok, "{line}");
    }
}

/// Ada types in the price of r4 (B5), Ben does `id`, Ada presses Enter.
fn while_typing(what: &str, setup: &[(&str, Json)], draft: Draft, ops: &[(&str, Json)]) {
    let mut room = Room::new(setup);
    room.ada_types("r4", draft);
    for (id, p) in ops {
        for change in room.ben_does(id, p.clone()) {
            room.hears(&change);
        }
    }
    room.enter_and_check(what, "r4", draft);
}

/// One test per thing Ben does, for a value and for a formula with a picked reference.
macro_rules! cases {
    ($($name:ident, $draft:expr, $setup:expr, $ops:expr;)*) => {$(
        #[test]
        fn $name() {
            while_typing(stringify!($name), &$setup, $draft, &$ops);
        }
    )*};
}

cases! {
    // Controls: her place stays where it is. Green today.
    control_ben_types_elsewhere, Value, [], [("cell.set", json!({"cell": "D8", "input": "ben"}))];
    control_ben_types_elsewhere_formula, Formula, [], [("cell.set", json!({"cell": "D8", "input": "ben"}))];
    control_row_inserted_below, Value, [], [("home.insertRows", json!({"rows": "8:8"}))];

    // A paste comes as a whole sheet: her place is still there.
    ben_pastes_elsewhere, Value, [], [("edit.copy", json!({"range": "D8"})), ("edit.paste", json!({"at": "D15"}))];
    ben_pastes_over_her_cell, Value, [], [("edit.copy", json!({"range": "D8"})), ("edit.paste", json!({"at": "B5"}))];

    row_inserted_above, Value, [], [("home.insertRows", json!({"rows": "2:2"}))];
    row_inserted_above_formula, Formula, [], [("home.insertRows", json!({"rows": "2:2"}))];
    row_inserted_between_formula, Formula, [], [("home.insertRows", json!({"rows": "4:4"}))];
    row_deleted_above, Value, [], [("home.deleteRows", json!({"rows": "2:2"}))];
    row_deleted_above_formula, Formula, [], [("home.deleteRows", json!({"rows": "2:2"}))];
    row_of_the_reference_deleted, Formula, [], [("home.deleteRows", json!({"rows": "3:3"}))];
    her_row_deleted, Value, [], [("home.deleteRows", json!({"rows": "5:5"}))];
    column_inserted_left, Value, [], [("home.insertColumns", json!({"cols": "A:A"}))];
    column_inserted_left_formula, Formula, [], [("home.insertColumns", json!({"cols": "A:A"}))];
    column_deleted_left, Value, [("home.insertColumns", json!({"cols": "A:A"}))], [("home.deleteColumns", json!({"cols": "A:A"}))];
    her_column_deleted, Value, [], [("home.deleteColumns", json!({"cols": "B:B"}))];
    cells_inserted_above, Value, [], [("home.insertCells", json!({"range": "A2:E2", "shift": "down"}))];
    range_sorted, Value, [], [("data.sort", json!({"range": "A1:E10", "header": true, "keys": [{"column": "A", "order": "desc"}]}))];
    range_sorted_formula, Formula, [], [("data.sort", json!({"range": "A1:E10", "header": true, "keys": [{"column": "A", "order": "desc"}]}))];
    her_row_cut_and_pasted_away, Value, [], [("edit.cut", json!({"range": "A5:E5"})), ("edit.paste", json!({"at": "A15"}))];
    cells_cut_and_pasted_over_hers, Value, [], [("edit.cut", json!({"range": "D8"})), ("edit.paste", json!({"at": "B5"}))];

    sheet_moved, Value, [("home.insertSheet", json!({"name": "Two"})), ("sheet.activate", json!({"sheet": 0}))], [("sheet.move", json!({"sheet": 0, "to": 1}))];
    sheet_renamed, Value, [], [("sheet.rename", json!({"sheet": 0, "name": "Prices"}))];
    sheet_added_before, Value, [], [("home.insertSheet", json!({"name": "Two"})), ("sheet.move", json!({"sheet": 1, "to": 0}))];
    her_sheet_deleted, Value, [("home.insertSheet", json!({"name": "Two"})), ("sheet.activate", json!({"sheet": 0}))], [("home.deleteSheet", json!({"sheet": 0}))];

    merged_and_row_inserted_above, Value, [("home.mergeCells", json!({"range": "B5:B6", "force": true}))], [("home.insertRows", json!({"rows": "2:2"}))];
    merged_and_row_deleted_above, Value, [("home.mergeCells", json!({"range": "B5:B6", "force": true}))], [("home.deleteRows", json!({"rows": "2:2"}))];
    a_merge_above_moves_onto_her_address, Value, [("home.mergeCells", json!({"range": "B3:B4", "force": true}))], [("home.insertRows", json!({"rows": "2:2"}))];
}

/// Ben does `id` and takes it back while she types: the server sends a finished state.
fn while_ben_undoes(what: &str, id: &str, p: Json) {
    let mut room = Room::new(&[]);
    let before = wb(&room.server);
    for c in room.ben_does(id, p) {
        room.hears(&c);
    }
    room.ada_types("r4", Value);
    let change = Change::State { patch: sync::make_patch(&wb(&room.server), &before) };
    sync::apply(&mut room.server, &change).unwrap();
    room.seq += 1;
    room.hears(&change);
    room.enter_and_check(what, "r4", Value);
}

#[test]
fn ben_undoes_his_row() {
    while_ben_undoes("ben_undoes_his_row", "home.insertRows", json!({"rows": "2:2"}));
}

#[test]
fn ben_undoes_something_elsewhere() {
    while_ben_undoes("ben_undoes_something_elsewhere", "cell.set", json!({"cell": "D15", "input": "ben"}));
}

/// Her tab gets the whole file again while she types (`Reset`), a row further down.
#[test]
fn the_whole_file_comes_again_with_a_row_above() {
    let mut room = Room::new(&[]);
    room.ada_types("r4", Value);
    room.ben_does("home.insertRows", json!({"rows": "2:2"}));
    let (seq, whole) = (room.seq, copy(&room.server));
    let app = room.ada.state_mut();
    let typing_on = app.editor.as_ref().and_then(|e| app.session.active()?.wb.sheet(e.sheet).map(|sh| sh.name.clone()));
    let heard = room.q.reset(&mut app.session, seq, whole);
    room.after(typing_on, heard.rebuilt);
    room.enter_and_check("the_whole_file_comes_again_with_a_row_above", "r4", Value);
}

/// Something she did just before is still on its way when Ben's row comes in.
#[test]
fn a_row_above_while_her_last_change_is_on_its_way() {
    let mut room = Room::new(&[]);
    let app = room.ada.state_mut();
    app.session.execute("cell.set", json!({"cell": "E9", "input": "first"})).unwrap();
    let st = app.session.sync_log.replace(Vec::new()).unwrap().remove(0);
    let first = room.q.step(&mut app.session, (st, room.seq), true).send.remove(0);
    room.ada_types("r4", Value);
    let ben = room.ben_does("home.insertRows", json!({"rows": "2:2"}));
    let ToServer::Change { cseq, .. } = &first else { panic!("{first:?}") };
    let cseq = *cseq;
    room.hears(&ben[0]);
    let mine = room.takes(&first);
    let (seq, app) = (room.seq, room.ada.state_mut());
    room.q.applied(&mut app.session, seq, true, cseq, &mine);
    room.enter_and_check("a_row_above_while_her_last_change_is_on_its_way", "r4", Value);
}

/// No cell is open: only the selection stands on r4 when the row comes in above, then she types.
#[test]
fn only_selected_when_a_row_is_inserted_above() {
    let mut room = Room::new(&[]);
    let at = place(&wb(&room.server), "r4", "Price").unwrap().1;
    room.click(at);
    for c in room.ben_does("home.insertRows", json!({"rows": "2:2"})) {
        room.hears(&c);
    }
    room.keys("hers");
    room.enter_and_check("only_selected_when_a_row_is_inserted_above", "r4", Value);
}
