//! Card 516: a message that arrives by itself takes no keys and is never closed unread. The page is
//! drawn as web.rs draws it: toolbar, tabs, boxes, the grid behind the keyboard rules, the bar.

use egui::{Event, Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use gridcraft_engine::Session;
use gridcraft_engine::core::CellRef;
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;

use crate::arrived::{self, Bar};

const LATE: &str = starsheets_sync::LATE;

struct Page {
    app: SheetApp,
    shell: crate::shell::Shell,
    bottom: crate::bottom::Bottom,
    messages: crate::messages::Messages,
    input: crate::input::Router,
    arrived: Bar,
    /// A text field in a side panel, when shown, and whether a menu of the page is open.
    field: Option<String>,
    menu: bool,
}

type Sheets = Harness<'static, Page>;

fn page() -> Sheets {
    page_sized(1200.0, 800.0)
}

fn page_sized(w: f32, h: f32) -> Sheets {
    arrived::empty();
    let mut session = Session::new();
    session.new_workbook();
    let mut app = SheetApp::new(session, Services::default());
    // As web.rs: StarSheets draws its own title row, toolbar and tabs.
    app.chrome = gridcraft_ui_egui::Chrome { title_bar: false, file_tab: false, ribbon: false, sheet_tabs: false, questions: false };
    let page = Page {
        app,
        shell: Default::default(),
        bottom: Default::default(),
        messages: Default::default(),
        input: Default::default(),
        arrived: Default::default(),
        field: None,
        menu: false,
    };
    let mut h =
        Harness::builder().with_size(vec2(w, h)).with_step_dt(1.0 / 60.0).allow_missing_glyphs().with_accessibility_check(false).build_ui_state(
            |ui, p: &mut Page| {
                let ctx = ui.ctx().clone();
                p.app.logic(&ctx);
                let focus = ctx.memory(|m| m.focused());
                p.shell.ui(&mut p.app, ui);
                p.bottom.ui(&mut p.app, ui);
                if let Some(text) = p.field.as_mut() {
                    egui::Panel::right("test_field").exact_size(200.0).show(ui, |ui| ui.add(egui::TextEdit::singleline(text).hint_text("Field")));
                }
                p.messages.ui(&mut p.app, &ctx);
                p.arrived.before(&p.app, &ctx, p.menu);
                p.input.before_grid(&ctx, focus);
                p.app.ui(ui);
                p.messages.wake(&p.app, &ctx);
                p.input.after_grid(&ctx);
                p.arrived.ui(&p.app, &ctx, None);
                p.input.end_frame(&ctx);
            },
            page,
        );
    h.run_steps(4);
    h
}

fn select(h: &mut Sheets, at: &str) {
    h.state_mut().app.session.execute("selection.set", json!({"range": at})).unwrap();
    h.run_steps(2);
}

fn put(h: &mut Sheets, at: &str, v: &str) {
    h.state_mut().app.session.execute("cell.set", json!({"cell": at, "input": v})).unwrap();
}

fn push(h: &mut Sheets, key: Key, modifiers: Modifiers) {
    h.input_mut().events.push(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
}

fn press(h: &mut Sheets, key: Key) {
    push(h, key, Modifiers::NONE);
    h.step();
    h.input_mut().events.push(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE });
    h.step();
}

/// One letter a frame, as a person types.
fn type_text(h: &mut Sheets, text: &str) {
    for c in text.chars() {
        h.input_mut().events.push(Event::Text(c.to_string()));
        h.step();
    }
}

fn arrives(h: &Sheets, text: &str) {
    arrived::say(&h.state().app, "Change not saved", text.into(), None);
}

fn cell(h: &Sheets, at: &str) -> String {
    h.state().app.session.active().unwrap().wb.active().unwrap().input_text(CellRef::parse(at).unwrap())
}

fn column(h: &Sheets, rows: usize) -> Vec<String> {
    (1..=rows).map(|r| cell(h, &format!("B{r}"))).collect()
}

fn waiting(h: &Sheets) -> u64 {
    arrived::state(&h.state().app)["count"].as_u64().unwrap_or(0)
}

fn foot(h: &Sheets) -> String {
    arrived::state(&h.state().app)["foot"].as_str().unwrap_or_default().to_string()
}

fn spot(h: &Sheets, name: &str) -> Option<egui::Rect> {
    h.ctx.data(|d| d.get_temp::<crate::house::Targets>(egui::Id::NULL)).and_then(|t| t.0.get(name).map(|(_, r)| *r))
}

fn click(h: &mut Sheets, at: egui::Pos2) {
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerMoved(at));
        h.input_mut().events.push(Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        h.step();
    }
}

fn close(h: &mut Sheets) {
    let at = spot(h, "arrived:close").expect("the bar has a Close").center();
    click(h, at);
}

// ---- (a) while typing ----

#[test]
fn a_message_in_the_middle_of_a_word_takes_nothing() {
    let mut h = page();
    select(&mut h, "B1");
    type_text(&mut h, "first");
    press(&mut h, Key::Enter);
    type_text(&mut h, "sec");
    arrives(&h, LATE);
    type_text(&mut h, "ond");
    press(&mut h, Key::Enter);
    type_text(&mut h, "third");
    press(&mut h, Key::Enter);
    assert_eq!(column(&h, 4), ["first", "second", "third", ""], "every value in its own cell");
    assert_eq!(waiting(&h), 1, "and the message still waits to be read");
    assert!(h.query_by_label(LATE).is_some(), "on screen");
}

#[test]
fn a_message_in_the_frame_of_an_enter_takes_nothing() {
    let mut h = page();
    select(&mut h, "B1");
    for (i, v) in ["one", "two", "three", "four"].into_iter().enumerate() {
        type_text(&mut h, v);
        if i % 2 == 0 {
            arrives(&h, &format!("{LATE} ({i})"));
        }
        press(&mut h, Key::Enter);
    }
    assert_eq!(column(&h, 5), ["one", "two", "three", "four", ""]);
    assert_eq!(waiting(&h), 2, "neither was closed by an Enter");
}

#[test]
fn an_enter_between_two_values_goes_to_the_sheet() {
    let mut h = page();
    select(&mut h, "B1");
    arrives(&h, LATE);
    h.run_steps(120);
    press(&mut h, Key::Enter);
    type_text(&mut h, "x");
    press(&mut h, Key::Enter);
    assert_eq!(column(&h, 3), ["", "x", ""], "the first Enter moved down");
    assert_eq!(waiting(&h), 1);
}

#[test]
fn a_text_field_keeps_its_keys() {
    let mut h = page();
    h.state_mut().field = Some(String::new());
    h.run_steps(2);
    let field = h.get_all_by_role(egui::accesskit::Role::TextInput).map(|n| n.rect()).find(|r| r.left() >= 1000.0 && r.top() > 100.0);
    let at = field.expect("the field in the side panel").center();
    click(&mut h, at);
    type_text(&mut h, "ab");
    arrives(&h, LATE);
    type_text(&mut h, "cd");
    assert_eq!(h.state().field.as_deref(), Some("abcd"));
    arrives(&h, "Another one.");
    h.run_steps(2);
    close(&mut h);
    type_text(&mut h, "ef");
    assert_eq!(h.state().field.as_deref(), Some("abcdef"), "after a click on Close too");
    press(&mut h, Key::Escape);
    assert_eq!(waiting(&h), 1, "Escape was the field's");
}

// ---- closing it ----

#[test]
fn close_leaves_the_open_cell_open() {
    let mut h = page();
    select(&mut h, "B1");
    type_text(&mut h, "ab");
    arrives(&h, LATE);
    h.run_steps(2);
    close(&mut h);
    assert_eq!(waiting(&h), 0, "closed");
    assert_eq!(h.state().app.editor.as_ref().map(|e| e.text.clone()).as_deref(), Some("ab"), "the cell is still open");
    h.run_steps(2);
    type_text(&mut h, "cd");
    press(&mut h, Key::Enter);
    assert_eq!(column(&h, 2), ["abcd", ""]);
}

#[test]
fn a_double_click_on_close_leaves_the_next_message() {
    let mut h = page();
    for i in 0..3 {
        arrives(&h, &format!("{LATE} ({i})"));
    }
    h.run_steps(2);
    close(&mut h);
    close(&mut h);
    assert_eq!(waiting(&h), 2, "one click's worth");
    h.run_steps(60);
    close(&mut h);
    assert_eq!(waiting(&h), 1, "a click later closes the next");
}

#[test]
fn enter_and_space_after_a_click_on_close_do_not_press_it_again() {
    let mut h = page();
    select(&mut h, "B1");
    arrives(&h, LATE);
    arrives(&h, "Another one.");
    h.run_steps(2);
    close(&mut h);
    press(&mut h, Key::Enter);
    h.input_mut().events.push(Event::Text(" ".into()));
    press(&mut h, Key::Space);
    assert_eq!(waiting(&h), 1);
}

#[test]
fn escape_closes_it_only_when_nothing_else_wants_the_key() {
    let mut h = page();
    select(&mut h, "B1");
    arrives(&h, LATE);
    // An open cell is cancelled first.
    type_text(&mut h, "ab");
    press(&mut h, Key::Escape);
    assert_eq!((cell(&h, "B1").as_str(), h.state().app.editor.is_none(), waiting(&h)), ("", true, 1));
    // So is a copy that waits to be pasted.
    put(&mut h, "B1", "v");
    h.state_mut().app.session.execute("edit.copy", json!({})).unwrap();
    assert!(h.state().app.session.clipboard.is_some(), "copied");
    press(&mut h, Key::Escape);
    assert_eq!((h.state().app.session.clipboard.is_none(), waiting(&h)), (true, 1));
    // And a menu.
    h.state_mut().menu = true;
    press(&mut h, Key::Escape);
    assert_eq!(waiting(&h), 1);
    h.state_mut().menu = false;
    press(&mut h, Key::Escape);
    assert_eq!(waiting(&h), 0, "then the message");
}

#[test]
fn escape_is_the_sheets_while_it_has_something_open() {
    let mut h = page();
    arrives(&h, LATE);
    h.run_steps(2);
    let kept = |h: &mut Sheets, what: &str, open: fn(&mut SheetApp)| {
        let ctx = h.ctx.clone();
        let mut bar = Bar::default();
        open(&mut h.state_mut().app);
        bar.before(&h.state().app, &ctx, false);
        assert!(!bar.escape, "{what}");
        let app = &mut h.state_mut().app;
        (app.editor, app.dialog, app.selected_object, app.session.format_painter) = (None, None, None, None);
        (app.grid.filter_menu, app.grid.list_picker) = (None, None);
        bar.before(app, &ctx, false);
        assert!(bar.escape, "control: free again after {what}");
    };
    kept(&mut h, "an open cell", |a| a.begin_edit(Some("x".into()), false));
    kept(&mut h, "a dialog", |a| a.open_dialog("macros", json!({})));
    kept(&mut h, "a chosen picture", |a| a.selected_object = Some(gridcraft_engine::model::ObjRef::new(gridcraft_engine::model::ObjKind::Image, 1)));
    kept(&mut h, "the paint roller", |a| drop(a.session.execute("edit.formatPainter", json!({})).unwrap()));
    kept(&mut h, "a filter's menu", |a| a.grid.filter_menu = Some((0, 0, egui::pos2(300.0, 300.0))));
    kept(&mut h, "a cell's list", |a| a.grid.list_picker = Some(CellRef::parse("B1").unwrap()));
}

// ---- the boxes that stay ----

#[test]
fn a_box_and_the_bar_at_once() {
    let mut h = page();
    select(&mut h, "B1");
    arrives(&h, LATE);
    h.state_mut().app.message = Some(("No access".into(), "You no longer have access.".into()));
    h.run_steps(3);
    assert!(h.query_by_label("You no longer have access.").is_some());
    type_text(&mut h, "x");
    assert_eq!(cell(&h, "B1"), "", "the box stops the keys, as before");
    press(&mut h, Key::Escape);
    h.run_steps(3);
    assert!(h.query_by_label("You no longer have access.").is_none(), "Escape closed the box");
    assert_eq!(waiting(&h), 1, "and not the message under it");
    h.state_mut().app.message = Some(("No access".into(), "You no longer have access.".into()));
    h.step();
    press(&mut h, Key::Enter);
    h.run_steps(3);
    assert!(h.query_by_label("You no longer have access.").is_none());
    assert_eq!(waiting(&h), 1);
}

// ---- several, and (e) ones that are over ----

#[test]
fn several_messages_wait_for_each_other() {
    let mut h = page();
    arrived::say(&h.state().app, "Change not saved", LATE.into(), Some("D3".into()));
    arrived::say(&h.state().app, "Change not saved", LATE.into(), Some("D4".into()));
    arrives(&h, "Something else.");
    h.run_steps(2);
    assert!(foot(&h).starts_with("D3 \u{00B7} ") && foot(&h).ends_with(" \u{00B7} 1 of 3"), "{}", foot(&h));
    let time = foot(&h).split(" \u{00B7} ").nth(1).unwrap().to_string();
    assert!(time.len() == 5 && time.as_bytes()[2] == b':', "{time}");
    assert!(h.query_by_label(&foot(&h)).is_some(), "the line is on screen");
    close(&mut h);
    h.run_steps(60);
    assert!(foot(&h).starts_with("D4") && foot(&h).ends_with("1 of 2"), "{}", foot(&h));
    close(&mut h);
    h.run_steps(60);
    assert!(h.query_by_label("Something else.").is_some());
    assert!(!foot(&h).contains(" of "), "{}", foot(&h));
    close(&mut h);
    h.run_steps(2);
    assert!(h.query_by_label("Close").is_none(), "the bar is gone");
}

#[test]
fn the_same_message_again_is_counted() {
    let h = page();
    for _ in 0..3 {
        arrives(&h, LATE);
    }
    assert_eq!(waiting(&h), 1);
    assert!(foot(&h).starts_with("3 times, last at "), "{}", foot(&h));
}

#[test]
fn couldnt_save_goes_when_saving_works() {
    let mut h = page();
    arrived::not_saved(&h.state().app, "the disk is full");
    arrives(&h, LATE);
    arrived::not_saved(&h.state().app, "the folder is read-only");
    h.run_steps(2);
    assert!(h.query_by_label("Couldn't save: the folder is read-only").is_some(), "the newest reason");
    assert_eq!(waiting(&h), 2);
    arrived::save_works(&h.state().app);
    h.run_steps(2);
    assert_eq!(waiting(&h), 1);
    assert!(h.query_by_label(LATE).is_some(), "the refusal stays");
}

#[test]
fn a_message_about_another_spreadsheet_says_which() {
    let mut h = page();
    h.state_mut().app.session.active_mut().unwrap().title = "Budget".into();
    arrived::not_saved(&h.state().app, "the disk is full");
    assert!(!foot(&h).contains("Budget"));
    h.state_mut().app.session.new_workbook();
    arrived::save_works(&h.state().app);
    assert_eq!(waiting(&h), 1, "saving this one says nothing about that one");
    assert!(foot(&h).starts_with("Budget \u{00B7} "), "{}", foot(&h));
}

#[test]
fn the_cells_a_refusal_undid() {
    let mut h = page();
    let wb = |h: &Sheets| h.state().app.session.active().unwrap().wb.clone();
    put(&mut h, "A1", "1");
    put(&mut h, "F9", "=A1+1");
    let before = wb(&h);
    let since = |h: &Sheets| arrived::cells_changed(&before, &wb(h));
    assert_eq!(since(&h), None);
    put(&mut h, "D3", "x");
    assert_eq!(since(&h).as_deref(), Some("D3"));
    put(&mut h, "D4", "x");
    assert_eq!(since(&h).as_deref(), Some("D3:D4"));
    put(&mut h, "F7", "x");
    assert_eq!(since(&h).as_deref(), Some("D3 and 2 more cells"));
    for at in ["D3", "D4", "F7"] {
        put(&mut h, at, "");
    }
    put(&mut h, "A1", "2");
    assert_eq!(since(&h).as_deref(), Some("A1"), "not the formula that follows it");
}

// ---- (f) where it is ----

#[test]
fn it_covers_neither_the_tabs_nor_the_cell_in_use() {
    let long = [LATE; 4].join(" ");
    for (w, at) in [(1200.0, "B2"), (1200.0, "E22"), (1200.0, "F10"), (1200.0, "F14"), (1920.0, "H22"), (700.0, "C20")] {
        let mut h = page_sized(w, 800.0);
        select(&mut h, at);
        arrives(&h, &long);
        type_text(&mut h, "typing");
        h.run_steps(2);
        let bar = spot(&h, "arrived").expect("the bar");
        let cells = h.state().app.grid.cells_rect.unwrap();
        assert!(cells.contains_rect(bar), "{w} {at}: {bar:?} is inside the cells {cells:?}");
        let tab = h.get_all_by_label("Sheet1").map(|n| n.rect()).max_by(|a, b| a.top().total_cmp(&b.top())).unwrap();
        assert!(tab.top() > cells.bottom() - 1.0 && !tab.intersects(bar), "{w} {at}: {bar:?} is over the tab {tab:?}");
        assert!(h.state().app.editor.is_some());
        let open = crate::linkcard::cell_rect(&h.state().app, CellRef::parse(at).unwrap()).unwrap();
        assert!(cells.intersects(open), "{w} {at}: control, the cell {open:?} is on screen {cells:?}");
        assert!(!open.intersects(bar), "{w} {at}: {bar:?} is over the open cell {open:?}");
        let before = bar;
        type_text(&mut h, " and more words than fit in it");
        assert_eq!(spot(&h, "arrived"), Some(before), "{w} {at}: it stays put while typing");
    }
}

#[test]
fn a_click_beside_the_bar_selects_the_cell_there() {
    let mut h = page();
    select(&mut h, "B1");
    arrives(&h, LATE);
    h.run_steps(2);
    let at = crate::linkcard::cell_rect(&h.state().app, CellRef::parse("C5").unwrap()).unwrap().center();
    click(&mut h, at);
    h.run_steps(2);
    assert_eq!(h.state().app.session.active().unwrap().selection.active.a1(), "C5");
    assert_eq!(waiting(&h), 1);
}

// ---- nobody shows an arrived message as a box ----

/// The titles of the boxes a source file opens.
fn boxes(source: &str) -> Vec<String> {
    let parts = source.split("app.message =").skip(1);
    parts.map(|p| p.split('"').nth(1).filter(|_| p.trim_start().starts_with("Some((")).unwrap_or("?").to_string()).collect()
}

/// live.rs and files.rs run only in a browser, so their source is read. Moved to the bin and No
/// access stop the work, and "Saved as a copy" must be read before this page can load again: they
/// stay boxes until the next slice of card 516.
#[test]
fn what_arrives_by_itself_is_never_a_box() {
    assert_eq!(boxes("app.message = Some((title.into(), text)); app.message = Some((\"A\".into(), t));"), ["?", "A"], "control: both are found");
    assert_eq!(boxes(include_str!("live.rs")), ["Moved to the bin", "No access"]);
    assert_eq!(boxes(include_str!("files.rs")), ["Version history", "Move to bin", "Saved as a copy"]);
}
