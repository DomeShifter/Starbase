//! Card 516: a message that arrives by itself takes no keys and is never closed unread. The page is
//! drawn as web.rs draws it: toolbar, tabs, boxes, the grid behind the keyboard rules, the bar.

use egui::{Event, Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use gridcraft_engine::Session;
use gridcraft_engine::core::CellRef;
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;
use starbase_design::half_written::WindowField;

use crate::arrived::{self, Bar};

const LATE: &str = starsheets_sync::LATE;
const MARKER: egui::Color32 = egui::Color32::from_rgb(1, 2, 3);

struct Page {
    app: SheetApp,
    shell: crate::shell::Shell,
    bottom: crate::bottom::Bottom,
    messages: crate::messages::Messages,
    input: crate::input::Router,
    arrived: Bar,
    /// A text field in a side panel, when shown.
    field: Option<String>,
    /// Another person's cell, painted as live.rs `draw` does.
    marker: Option<egui::Rect>,
    /// Two of the cards and dialogs that are drawn over the bar.
    notes: crate::notes::Notes,
    find: crate::findreplace::FindReplace,
    /// Two boxes in a dialog, when shown.
    dialog: Option<[String; 2]>,
    /// The file is not open: the page that says so, in place of the cells (as web.rs).
    absent: Option<crate::notopen::Absent>,
    /// A print that waits for a font (as web.rs).
    waits: (crate::pdf_wait::PdfWait, crate::pdf_wait::WebFonts),
    /// The print screen (as web.rs), and the file's id on the server.
    print: crate::print::Print,
    file: Option<String>,
    spell: crate::spelling::Suggest,
    edit_menu: crate::editmenu::EditMenu,
    protect: crate::protectpanel::ProtectPanel,
}

type Sheets = Harness<'static, Page>;

fn page() -> Sheets {
    page_sized(1200.0, 800.0)
}

fn page_sized(w: f32, h: f32) -> Sheets {
    arrived::empty();
    // As web.rs. The font is one for the whole test program: without this it was the one of whichever
    // test came before, and with it every width and height here.
    crate::fonts::install();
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
        marker: None,
        notes: Default::default(),
        find: Default::default(),
        dialog: None,
        absent: None,
        waits: Default::default(),
        print: Default::default(),
        file: None,
        spell: Default::default(),
        edit_menu: Default::default(),
        protect: Default::default(),
    };
    let mut h =
        Harness::builder().with_size(vec2(w, h)).with_step_dt(1.0 / 60.0).allow_missing_glyphs().with_accessibility_check(false).build_ui_state(
            |ui, p: &mut Page| {
                let ctx = ui.ctx().clone();
                let mut events = ctx.input_mut(|i| std::mem::take(&mut i.events));
                p.print.keep_from_the_sheet(&mut events);
                ctx.input_mut(|i| i.events = events);
                let (wait, fonts) = p.waits.clone();
                wait.tick(&mut p.app, &fonts, &ctx);
                p.app.logic(&ctx);
                p.print.come(&mut p.app, &ctx, p.file.clone());
                if p.print.is_open() {
                    p.print.ui(&mut p.app, &ctx, false, p.file.clone(), &fonts);
                    p.messages.ui(&mut p.app, &ctx);
                    p.arrived.ui(&mut p.app, &ctx, Some(ctx.content_rect()));
                    return;
                }
                let focus = ctx.memory(|m| m.focused());
                p.shell.ui(&mut p.app, ui);
                let focus = p.find.ui(&mut p.app, ui, focus);
                p.bottom.ui(&mut p.app, ui);
                if let Some(text) = p.field.as_mut() {
                    egui::Panel::right("test_field").exact_size(200.0).show(ui, |ui| ui.add(egui::TextEdit::singleline(text).hint_text("Field")));
                }
                crate::opencell::say(&mut p.app);
                p.messages.ui(&mut p.app, &ctx);
                p.spell.before(&ctx);
                p.edit_menu.before(&mut p.app, &ctx);
                p.input.before_grid(&ctx, focus);
                match &mut p.absent {
                    Some(absent) => drop(absent.ui(ui)),
                    None => p.app.ui(ui),
                }
                p.messages.wake(&p.app, &ctx);
                p.input.after_grid(&ctx);
                p.find.after_page(&mut p.app, &ctx);
                if let Some(at) = p.marker {
                    ctx.layer_painter(crate::linkcard::over_cells()).rect_filled(at, 0.0, MARKER);
                }
                p.notes.intercept(&mut p.app, &ctx);
                p.notes.ui(&mut p.app, ui);
                p.find.intercept(&mut p.app);
                if let Some([one, two]) = &mut p.dialog {
                    crate::house::dialog(&ctx, "test_dialog", 460.0, "Two boxes", None, |ui| {
                        crate::house::text_box(ui, "one", &mut WindowField(one), "");
                        crate::house::text_box(ui, "two", &mut WindowField(two), "");
                        ui.add_space(270.0);
                    });
                }
                p.protect.warning_ui(&mut p.app, &ctx);
                p.spell.ui(&mut p.app, &ctx);
                p.edit_menu.ui(&mut p.app, &ctx);
                p.arrived.ui(&mut p.app, &ctx, None);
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
    // Read: a press just as it comes in was meant for the message before it.
    h.run_steps(60);
    close(&mut h);
    type_text(&mut h, "ef");
    assert_eq!(h.state().field.as_deref(), Some("abcdef"), "after a click on Close too");
    press(&mut h, Key::Escape);
    assert_eq!(waiting(&h), 1, "Escape closes no message");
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
fn escape_never_closes_it() {
    let mut h = page();
    select(&mut h, "B1");
    arrives(&h, LATE);
    arrives(&h, "Another one.");
    h.run_steps(2);
    press(&mut h, Key::Escape);
    assert_eq!(waiting(&h), 2, "with nothing open");
    type_text(&mut h, "ab");
    press(&mut h, Key::Escape);
    assert_eq!((cell(&h, "B1").as_str(), h.state().app.editor.is_none(), waiting(&h)), ("", true, 2), "an open cell is cancelled, as always");
    push(&mut h, Key::Escape, Modifiers::NONE);
    for _ in 0..5 {
        h.input_mut().events.push(Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: true, modifiers: Modifiers::NONE });
        h.step();
    }
    assert_eq!(waiting(&h), 2, "nor held down");
}

// ---- a long text ----

/// As long as the server's refusal gets after work without a connection: 20 cells of 60 letters.
fn longest() -> String {
    let cells: Vec<String> = (1..=20).map(|i| format!("B{i} (\u{201c}{}\u{201d})", "word ".repeat(12))).collect();
    format!("{LATE} To type again: {}, and 7 more cells.", cells.join(", "))
}

#[test]
fn close_is_on_screen_however_long_the_text_is() {
    // In a column under the bar, above, near and below the middle.
    for at in ["E2", "E9", "E10", "E14"] {
        let mut h = page_sized(1200.0, 600.0);
        select(&mut h, at);
        arrives(&h, "Another one.");
        arrived::say(&h.state().app, "Change not saved", longest(), None);
        type_text(&mut h, "ty");
        h.run_steps(2);
        let (bar, button) = (spot(&h, "arrived").expect("the bar"), spot(&h, "arrived:close").expect("its Close"));
        let cells = h.state().app.grid.cells_rect.unwrap();
        assert!(cells.contains_rect(bar) && bar.contains_rect(button), "{at}: {button:?} in {bar:?} in the cells {cells:?}");
        let open = crate::linkcard::cell_rect(&h.state().app, CellRef::parse(at).unwrap()).unwrap();
        assert!(cells.contains_rect(open) && !open.intersects(bar), "{at}: {bar:?} is over the open cell {open:?}");
        // The rest of it is reached with the wheel, and the sheet under it stays where it is.
        let words = |h: &Sheets| h.get_by_label(&longest()).rect();
        assert!(words(&h).bottom() > button.bottom(), "{at}: control, it doesn't fit: {:?}", words(&h));
        let (top, sheet) = (words(&h).top(), h.state().app.view().scroll);
        h.input_mut().events.push(Event::PointerMoved(bar.center()));
        h.step();
        for _ in 0..60 {
            h.input_mut().events.push(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -40.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: Modifiers::NONE,
            });
            h.step();
        }
        h.run_steps(30);
        assert!(words(&h).bottom() <= button.top() + 1.0, "{at}: the last words {:?} are above Close {button:?}", words(&h));
        assert_eq!(h.state().app.view().scroll, sheet, "{at}: the sheet did not scroll");
        assert_eq!(spot(&h, "arrived"), Some(bar), "{at}: nor did the bar move");
        type_text(&mut h, "ping");
        assert_eq!(h.state().app.editor.as_ref().map(|e| e.text.as_str()), Some("typing"), "{at}: typing went on");
        // The same words about another cell start at their first line.
        arrived::empty();
        arrived::say(&h.state().app, "Change not saved", longest(), Some("D4".into()));
        arrived::say(&h.state().app, "Change not saved", longest(), Some("D3".into()));
        h.run_steps(2);
        close(&mut h);
        h.run_steps(3);
        assert!(foot(&h).starts_with("D4"), "{at}: Close still works: {}", foot(&h));
        assert_eq!(words(&h).top(), top, "{at}: read from its first line");
    }
}

#[test]
fn dragging_the_scroll_bar_leaves_the_open_cell_open() {
    let mut h = page_sized(1200.0, 600.0);
    select(&mut h, "B2");
    arrives(&h, &longest());
    type_text(&mut h, "ab");
    h.run_steps(2);
    let bar = spot(&h, "arrived").expect("the bar");
    let words = |h: &Sheets| h.get_by_label(&longest()).rect();
    // The handle, at the right end of the words' place, down and off the bar, and let go there.
    let (from, to) = (egui::pos2(bar.right() - 25.0, words(&h).top() + 8.0), egui::pos2(bar.right() + 60.0, bar.bottom() - 5.0));
    let top = words(&h).top();
    let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.input_mut().events.extend([Event::PointerMoved(from), button(from, true)]);
    h.step();
    for i in 1..=10 {
        h.input_mut().events.push(Event::PointerMoved(from + (to - from) * (i as f32 / 10.0)));
        h.step();
    }
    h.input_mut().events.push(button(to, false));
    h.run_steps(2);
    assert!(words(&h).top() < top - 20.0, "control: it scrolled, {top} {:?}", words(&h));
    type_text(&mut h, "cd");
    press(&mut h, Key::Enter);
    assert_eq!(column(&h, 3), ["", "abcd", ""], "typing went on in the open cell");
}

// ---- cards and dialogs over the bar ----

/// The text fields under the toolbar and left of the side panel, top to bottom: where they are and what they hold.
fn fields(h: &Sheets) -> Vec<(egui::Rect, String)> {
    let mut all: Vec<_> = [egui::accesskit::Role::TextInput, egui::accesskit::Role::MultilineTextInput]
        .into_iter()
        .flat_map(|r| h.query_all_by_role(r).map(|n| (n.rect(), n.accesskit_node().value().unwrap_or_default().to_string())).collect::<Vec<_>>())
        .filter(|(r, _)| r.top() > 100.0 && r.left() > 300.0 && r.right() < 1000.0)
        .collect();
    all.sort_by(|a, b| a.0.top().total_cmp(&b.0.top()));
    all
}

/// A cell with a long comment, selected: its card shows, over the bar if `with` one. And the place of
/// its Reply field, then only the part that is over the bar.
fn with_comment(at: &str, with: bool) -> (Sheets, egui::Rect) {
    let mut h = page();
    put(&mut h, at, "kept");
    select(&mut h, at);
    let text = "Is this the figure from the March report, or the one Anna sent last week? The two differ by a few hundred and I would like \
                to know which one we show to the board on Friday. If it is the old one, please say where it comes from.";
    h.state_mut().app.run("review.newComment", json!({"cell": at, "text": text, "author": "Ben"})).unwrap();
    if with {
        arrives(&h, LATE);
    }
    h.run_steps(4);
    let mut reply = fields(&h).last().expect("the card has a Reply field").0;
    if with {
        let bar = spot(&h, "arrived").unwrap();
        assert!(reply.intersect(bar).height() > 4.0, "{at}: control, Reply {reply:?} is over the bar {bar:?}");
        reply = reply.intersect(bar);
    }
    (h, reply)
}

#[test]
fn a_reply_in_a_comment_card_over_the_bar_stays_in_the_card() {
    for (at, with) in [("E12", true), ("E13", true), ("E14", true), ("E13", false)] {
        let (mut h, reply) = with_comment(at, with);
        click(&mut h, reply.center());
        h.run_steps(2);
        type_text(&mut h, "thanks");
        h.run_steps(2);
        assert_eq!(h.state().app.editor.as_ref().map(|e| e.text.clone()), None, "{at}, bar {with}: no cell was opened");
        assert_eq!(fields(&h).last().map(|f| f.1.as_str()), Some("thanks"), "{at}, bar {with}: it is in the Reply field");
        assert_eq!((cell(&h, at).as_str(), waiting(&h)), ("kept", with as u64), "{at}");
    }
}

#[test]
fn both_fields_of_a_dialog_over_the_bar_can_be_typed_in() {
    for with in [true, false] {
        let mut h = page_sized(1200.0, 600.0);
        select(&mut h, "E14");
        if with {
            arrives(&h, LATE);
        }
        h.run_steps(3);
        h.state_mut().dialog = Some(Default::default());
        h.run_steps(3);
        let first = fields(&h)[0].0.center();
        click(&mut h, first);
        type_text(&mut h, "old");
        let second = fields(&h)[1].0.center();
        if with {
            assert!(spot(&h, "arrived").unwrap().contains(second), "control, the second field {second:?} is over the bar");
        }
        click(&mut h, second);
        h.run_steps(2);
        type_text(&mut h, "new");
        h.run_steps(2);
        let held: Vec<String> = fields(&h).into_iter().map(|f| f.1).collect();
        assert_eq!(held, ["old", "new"], "bar {with}");
    }
}

/// The button goes down at `from` and comes up at `to`.
fn drag(h: &mut Sheets, from: egui::Pos2, to: egui::Pos2) {
    let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.input_mut().events.extend([Event::PointerMoved(from), button(from, true)]);
    h.step();
    for i in 1..=5 {
        h.input_mut().events.push(Event::PointerMoved(from + (to - from) * (i as f32 / 5.0)));
        h.step();
    }
    h.input_mut().events.push(button(to, false));
    h.run_steps(3);
}

/// Pressed on one and let go on the other: the keyboard goes by where the button went down.
#[test]
fn a_drag_between_a_card_and_the_bar() {
    let (mut h, reply) = with_comment("E13", true);
    let bar = spot(&h, "arrived").unwrap();
    let on_bar = egui::pos2(bar.left() + 6.0, bar.center().y);
    assert!(!reply.expand(20.0).contains(on_bar), "control: beside the card, {bar:?} {reply:?}");
    drag(&mut h, reply.center(), on_bar);
    type_text(&mut h, "thanks");
    h.run_steps(2);
    assert_eq!(fields(&h).last().map(|f| f.1.as_str()), Some("thanks"), "from the field to the bar: the field has it");
    assert!(h.state().app.editor.is_none());

    // And the other way: a field in the side panel has the keyboard, and keeps it.
    let (mut h, _) = with_comment("E13", true);
    h.state_mut().field = Some(String::new());
    h.run_steps(3);
    let field = h.get_all_by_role(egui::accesskit::Role::TextInput).map(|n| n.rect()).find(|r| r.left() >= 1000.0 && r.top() > 100.0);
    click(&mut h, field.expect("the field in the side panel").center());
    h.run_steps(2);
    let (bar, card) = (spot(&h, "arrived").unwrap(), fields(&h).last().map(|f| f.0));
    let to = card.map_or(bar.center_top() - vec2(0.0, 40.0), |r| r.center());
    drag(&mut h, egui::pos2(bar.left() + 6.0, bar.center().y), to);
    type_text(&mut h, "ab");
    assert_eq!(h.state().field.as_deref(), Some("ab"), "from the bar to the card: nothing was clicked");
}

// ---- a press on the bar is no press elsewhere ----

/// What she is in the middle of when a message arrives.
const DOING: [&str; 12] = [
    "nothing",
    "a note",
    "an empty comment",
    "a comment",
    "an empty reply",
    "a comment card",
    "an open cell",
    "a misspelt word",
    "the formula bar",
    "the Name Box",
    "a tab's name",
    "the file's name",
];

/// B3 holds "kept"; she is doing `what`, and a message has arrived.
fn doing(what: &str) -> Sheets {
    let mut h = page();
    put(&mut h, "B3", "kept");
    select(&mut h, "B3");
    let on_thread = ["an empty reply", "a comment card"].contains(&what);
    if on_thread {
        h.state_mut().app.run("review.newComment", json!({"cell": "B3", "text": "Is this right?", "author": "Ben"})).unwrap();
        h.run_steps(3);
    }
    let mut typed = "ab";
    match what {
        "a note" => {
            h.ctx.data_mut(|d| d.insert_temp(egui::Id::unique(crate::notes::REQUEST), true));
        }
        "a comment" => h.state_mut().app.open_dialog("comment", json!({})),
        "an empty comment" | "an empty reply" => {
            h.state_mut().app.open_dialog("comment", json!({}));
            typed = "";
        }
        "a misspelt word" => {
            crate::spelling::ensure_loaded();
            typed = "helo wrld";
        }
        "the formula bar" => click(&mut h, egui::pos2(600.0, 139.0)),
        "the Name Box" => click(&mut h, egui::pos2(60.0, 139.0)),
        "a tab's name" => push(&mut h, Key::Num1, Modifiers::ALT),
        "the file's name" => {
            let name = h.state().app.session.active().unwrap().display_title();
            let at = h.get_all_by_label(&name).map(|n| n.rect().center()).next().expect("the name in the header");
            click(&mut h, at);
        }
        "an open cell" => {}
        _ => typed = "",
    }
    h.run_steps(4);
    type_text(&mut h, typed);
    let text = [egui::accesskit::Role::TextInput, egui::accesskit::Role::MultilineTextInput]
        .into_iter()
        .any(|r| h.query_all_by_role(r).any(|n| n.accesskit_node().is_focused() && n.accesskit_node().value().unwrap_or_default().ends_with(typed)));
    assert_eq!(text, !["nothing", "a comment card"].contains(&what), "{what}: control, a text field has the keyboard and {typed:?}");
    let in_cell = ["an open cell", "a misspelt word", "the formula bar"].contains(&what);
    assert_eq!(h.state().app.editor.is_some(), in_cell, "{what}: control, a cell is open");
    arrives(&h, LATE);
    h.run_steps(4);
    h
}

/// All that a press on the bar could change: the text fields, the open cell, menus and cards, the
/// keyboard's place, the selection and the sheet.
fn all_of_it(h: &Sheets) -> String {
    // What the fields hold, not where they lie: two pages made one after the other were once seen with
    // the toolbar a few pixels apart (24 Dec, busy machine), before anything was pressed.
    let fields: Vec<_> = [egui::accesskit::Role::TextInput, egui::accesskit::Role::MultilineTextInput]
        .into_iter()
        .flat_map(|r| h.query_all_by_role(r).map(|n| n.accesskit_node().value().unwrap_or_default().to_string()).collect::<Vec<_>>())
        .collect();
    let app = &h.state().app;
    let open = app.editor.as_ref().map(|e| (e.text.clone(), e.caret, e.anchor));
    let shown = |t: &str| h.output().shapes.iter().any(|c| find(&c.shape, &|s| matches!(s, egui::Shape::Text(x) if x.galley.job.text.contains(t))));
    let menus = ["Ignore", "Paste", "Is this right?"].map(shown);
    let doc = app.session.active().unwrap();
    let (tab, name, at) = (doc.wb.active().unwrap().name.clone(), doc.display_title(), doc.selection.active.a1());
    // Its size, not its id (that has the workbook's own number in it) and not its place (the few pixels
    // above moved it too: 25 Dec, busy machine).
    let focus = h.ctx.memory(|m| m.focused()).map(|id| h.ctx.read_response(id).map(|r| r.rect.size().round()));
    format!(
        "fields {fields:?}, open cell {open:?}, Name Box {:?}, menus and cards {menus:?}, keyboard {focus:?}, tab {tab}, file {name}, at {at}, B3 {:?}, B4 {:?}",
        app.name_box,
        cell(h, "B3"),
        cell(h, "B4")
    )
}

/// Whatever she is doing goes on after a press on the bar as if there had been none.
#[test]
fn a_press_on_the_bar_changes_nothing_else() {
    let mut wrong = vec![];
    for what in DOING {
        for press_on in ["Close", "the words", "the words, right button"] {
            let (mut without, mut with) = (doing(what), None);
            for h in [&mut without, with.insert(doing(what))] {
                h.run_steps(1);
            }
            let with = with.as_mut().unwrap();
            let bar = spot(with, "arrived").expect("the bar");
            let at = if press_on == "Close" { spot(with, "arrived:close").unwrap().center() } else { bar.left_center() + vec2(40.0, 0.0) };
            assert_eq!(with.ctx.layer_id_at(at), Some(starbase_design::ui::message_bar::notice_layer()), "{what}: control, the bar is on top there");
            assert_eq!(all_of_it(&without), all_of_it(with), "{what}: control, the same before the press");
            let button = if press_on.ends_with("right button") { egui::PointerButton::Secondary } else { egui::PointerButton::Primary };
            for pressed in [true, false] {
                with.input_mut().events.push(Event::PointerMoved(at));
                with.input_mut().events.push(Event::PointerButton { pos: at, button, pressed, modifiers: Modifiers::NONE });
                with.step();
                without.step();
            }
            assert_eq!(waiting(with), (press_on != "Close") as u64, "{what}: control, {press_on} was pressed");
            for then in ["", "zz", "Enter"] {
                for h in [&mut without, &mut *with] {
                    match then {
                        "Enter" => press(h, Key::Enter),
                        t => type_text(h, t),
                    }
                    h.run_steps(4);
                }
                let (a, b) = (all_of_it(&without), all_of_it(with));
                if a != b {
                    wrong.push(format!("{what}, {press_on}, then {then:?}: WITHOUT {a} WITH {b}"));
                    break;
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} differ: {}", wrong.len(), wrong.join(" ## "));
}

#[test]
fn close_while_a_note_is_written_leaves_the_keyboard_in_the_note() {
    let mut h = doing("a note");
    close(&mut h);
    h.run_steps(3);
    type_text(&mut h, "cd");
    press(&mut h, Key::Enter);
    type_text(&mut h, "ef");
    h.run_steps(2);
    let note: Vec<_> =
        h.query_all_by_role(egui::accesskit::Role::MultilineTextInput).map(|n| n.accesskit_node().value().unwrap_or_default().to_string()).collect();
    assert!(note.contains(&"abcd\nef".to_string()), "{note:?}");
    assert_eq!((cell(&h, "B3").as_str(), h.state().app.editor.is_none(), waiting(&h)), ("kept", true, 0));
    // A press beside both still saves it, as before.
    click(&mut h, egui::pos2(900.0, 500.0));
    h.run_steps(2);
    let saved = h.state().app.session.active().unwrap().wb.active().unwrap().comments.get(&CellRef::parse("B3").unwrap()).map(|n| n.text.clone());
    assert_eq!(saved.as_deref(), Some("abcd\nef"));
}

/// Only a press on the bar is nobody's click elsewhere: a pointer that merely rests on it changes nothing.
#[test]
fn a_tab_is_renamed_as_ever_while_the_pointer_rests_on_the_bar() {
    for rests in ["before Alt+1", "while typing"] {
        let mut h = page();
        put(&mut h, "B3", "kept");
        select(&mut h, "B3");
        arrives(&h, LATE);
        h.run_steps(3);
        let bar = spot(&h, "arrived").expect("the bar");
        if rests == "before Alt+1" {
            h.input_mut().events.push(Event::PointerMoved(bar.center()));
            h.run_steps(2);
        }
        push(&mut h, Key::Num1, Modifiers::ALT);
        h.run_steps(4);
        type_text(&mut h, "Budget");
        h.input_mut().events.push(Event::PointerMoved(bar.center()));
        h.run_steps(3);
        press(&mut h, Key::Tab);
        h.run_steps(3);
        let name = h.state().app.session.active().unwrap().wb.active().unwrap().name.clone();
        assert_eq!((name.as_str(), cell(&h, "B3").as_str(), waiting(&h)), ("Budget", "kept", 1), "the pointer rests {rests}");
    }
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

/// Card 706: the cell being typed in may have lost its place, so its Enter writes nothing. The message
/// with the whole text waits in the bar and takes no keys: the values typed after it are in their own
/// cells. Copy text puts the words, and only those, on the clipboard. (Card 528 had a box here, which
/// swallowed the next value and was closed by its Enter.)
#[test]
fn a_text_that_could_not_be_entered_waits_in_the_bar() {
    let mut h = page();
    select(&mut h, "B1");
    type_text(&mut h, "ab");
    h.state_mut().app.editor.as_mut().unwrap().sheet_uid = 0;
    type_text(&mut h, "cd");
    press(&mut h, Key::Enter);
    type_text(&mut h, "second");
    press(&mut h, Key::Enter);
    type_text(&mut h, "third");
    press(&mut h, Key::Enter);
    let text = "Somebody may have changed the rows or columns while you were typing, so this was not entered:\n\nabcd";
    assert_eq!((column(&h, 4), waiting(&h)), (["", "second", "third", ""].map(String::from).to_vec(), 1));
    assert!(h.query_by_label("Not entered").is_some() && h.query_by_label(text).is_some(), "the bar has the whole text");
    assert!(foot(&h).starts_with("B1 "), "and where it was: {}", foot(&h));
    assert!(arrived::unread_changes(), "leaving the page asks first");
    assert!(!crate::shell::settle_for_bin(&mut h.state_mut().app), "nor does the file go to the bin");
    h.state_mut().app.message = None;
    type_text(&mut h, "open");
    let at = spot(&h, "arrived:copy").expect("a button that copies the words").center();
    let mut copied = Vec::new();
    for pressed in [true, false] {
        h.input_mut().events.extend([
            Event::PointerMoved(at),
            Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE },
        ]);
        h.step();
        copied.extend(h.output().platform_output.commands.iter().filter_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        }));
    }
    assert_eq!(copied, ["abcd"]);
    type_text(&mut h, "ed");
    press(&mut h, Key::Enter);
    assert_eq!((cell(&h, "B4").as_str(), waiting(&h)), ("opened", 1), "the open cell stayed open, and so did the message");
    close(&mut h);
    assert!(!arrived::unread_changes(), "closed");
}

/// Only a message about one text that was not entered has something to copy.
#[test]
fn other_messages_have_no_copy_button() {
    let mut h = page();
    arrives(&h, LATE);
    h.run_steps(2);
    assert!(spot(&h, "arrived:close").is_some() && spot(&h, "arrived:copy").is_none());
}

/// Her sheet was deleted: another one is in view, so a box takes the keys. In the bar it would let the
/// next value land on that other sheet unseen.
#[test]
fn a_text_whose_sheet_was_deleted_stays_a_box() {
    let mut h = page();
    select(&mut h, "B1");
    type_text(&mut h, "ab");
    h.state_mut().app.editor.as_mut().unwrap().sheet_uid = u64::MAX;
    arrives(&h, LATE);
    press(&mut h, Key::Enter);
    h.run_steps(3);
    let text = "The sheet was deleted while you were typing, so this was not entered:\n\nab";
    assert!(h.query_by_label(text).is_some(), "the box has the whole text");
    type_text(&mut h, "next");
    assert_eq!((column(&h, 3), waiting(&h)), (vec![String::new(); 3], 1));
    press(&mut h, Key::Enter);
    h.run_steps(3);
    assert!(h.query_by_label(text).is_none(), "Enter closed the box");
    assert_eq!(waiting(&h), 1, "and not the message under it");
}

/// A cell that lost its place with nothing typed in it says nothing; no case takes another box away.
#[test]
fn a_dropped_cell_leaves_the_box_that_waits() {
    let mut h = page();
    let app = &mut h.state_mut().app;
    for (typed, bar) in [("", 0), ("x", 1)] {
        app.begin_edit(Some(typed.into()), false);
        app.editor.as_mut().unwrap().sheet_uid = 0;
        app.dropped_draft = app.editor.take();
        app.message = Some(("No access".into(), "You no longer have access.".into()));
        crate::opencell::say(app);
        assert_eq!(app.message.as_ref().map(|(t, _)| t.as_str()), Some("No access"), "typed {typed:?}");
        assert_eq!(arrived::texts().len(), bar, "typed {typed:?}");
        assert!(app.dropped_draft.is_none());
    }
}

/// Card 682: the spreadsheet became view only (its file can't be opened, or the sharing changed) while she was typing.
#[test]
fn a_cell_being_typed_in_when_it_becomes_view_only_leaves_its_words_in_the_bar() {
    let mut h = page();
    select(&mut h, "B2");
    type_text(&mut h, "half a wo");
    let app = &mut h.state_mut().app;
    app.session.read_only = true;
    crate::opencell::view_only(app);
    let text = "This spreadsheet became view only while you were typing, so this was not entered:\n\nhalf a wo";
    assert_eq!(arrived::texts(), [text]);
    press(&mut h, Key::Enter);
    h.run_steps(3);
    assert!(h.state().app.editor.is_none() && h.state().app.message.is_none(), "nothing more is said");
    assert!(foot(&h).starts_with("B2 \u{00B7} "), "{}", foot(&h));
    // Nothing typed: nothing said.
    let app = &mut h.state_mut().app;
    app.session.read_only = false;
    app.begin_edit(None, false);
    crate::opencell::view_only(app);
    assert!(app.editor.is_none());
    assert_eq!(arrived::texts().len(), 1);
}

// ---- several, and (e) ones that are over ----

#[test]
fn several_messages_wait_for_each_other_the_newest_first() {
    let mut h = page();
    arrives(&h, "Something else.");
    arrived::say(&h.state().app, "Change not saved", LATE.into(), Some("D4".into()));
    arrived::say(&h.state().app, "Change not saved", LATE.into(), Some("D3".into()));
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

/// Card 706: a second value that was not entered is seen without closing the first message. A press on
/// Close just as it comes in was meant for the first, and closes neither.
#[test]
fn a_second_refused_value_is_seen_at_once() {
    let mut h = page();
    let refused = |h: &Sheets, typed: &str| arrived::say(&h.state().app, crate::messages::NOT_ENTERED, format!("Not entered:\n\n{typed}"), None);
    refused(&h, "one");
    h.run_steps(60);
    refused(&h, "two");
    h.run_steps(2);
    assert!(h.query_by_label("Not entered:\n\ntwo").is_some() && foot(&h).ends_with("1 of 2"), "{}", foot(&h));
    close(&mut h);
    assert_eq!(waiting(&h), 2, "she read the first one");
    h.run_steps(60);
    close(&mut h);
    h.run_steps(2);
    assert!(waiting(&h) == 1 && h.query_by_label("Not entered:\n\none").is_some(), "the first waits still");
    // The first one again: it is the news now.
    refused(&h, "two");
    refused(&h, "one");
    h.run_steps(2);
    assert!(h.query_by_label("Not entered:\n\none").is_some() && foot(&h).starts_with("2 times"), "{}", foot(&h));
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

fn find(s: &egui::Shape, hit: &dyn Fn(&egui::Shape) -> bool) -> bool {
    hit(s) || matches!(s, egui::Shape::Vec(v) if v.iter().any(|s| find(s, hit)))
}

/// Another person's cell under the bar: painted over the sheet, and under the bar.
#[test]
fn the_bar_is_painted_over_other_peoples_cells() {
    let mut h = page();
    put(&mut h, "B1", "sheet text");
    arrives(&h, LATE);
    h.run_steps(2);
    let bar = spot(&h, "arrived").expect("the bar");
    h.state_mut().marker = Some(egui::Rect::from_center_size(bar.center(), vec2(64.0, 20.0)));
    h.run_steps(2);
    let at = |what: &str, hit: &dyn Fn(&egui::Shape) -> bool| {
        h.output().shapes.iter().position(|c| find(&c.shape, hit)).unwrap_or_else(|| panic!("{what} is painted"))
    };
    let words = |s: &egui::Shape, t: &str| matches!(s, egui::Shape::Text(x) if x.galley.job.text == t);
    let sheet = at("the sheet", &|s| words(s, "sheet text"));
    let marker = at("the marker", &|s| matches!(s, egui::Shape::Rect(r) if r.fill == MARKER));
    let text = at("the bar", &|s| words(s, LATE));
    assert!(sheet < marker, "the marker {marker} is over the sheet {sheet}");
    assert!(marker < text, "the bar {text} is over the marker {marker}");
}

/// Smart Fill's grey preview, each value in its own cell: over the sheet, and under the bar.
#[test]
fn the_bar_is_painted_over_the_smart_fill_preview() {
    let mut h = page();
    for (i, name) in ["Ada Lovelace", "Alan Turing", "Grace Hopper", "Edsger Dijkstra", "Mary Shelley"].into_iter().enumerate() {
        put(&mut h, &format!("A{}", i + 1), name);
    }
    put(&mut h, "B1", "Ada");
    put(&mut h, "B2", "Alan");
    select(&mut h, "B3");
    arrives(&h, LATE);
    h.run_steps(3);
    let at = |what: &str, text: &str| {
        let words = |s: &egui::Shape| matches!(s, egui::Shape::Text(x) if x.galley.job.text == text);
        h.output().shapes.iter().position(|c| find(&c.shape, &words)).unwrap_or_else(|| panic!("{what} is painted"))
    };
    // The first one painted: the card names it too, over everything.
    let (sheet, preview, bar) = (at("the sheet", "Mary Shelley"), at("the preview", "Mary"), at("the bar", LATE));
    assert!(sheet < preview, "the preview {preview} is over the sheet {sheet}");
    assert!(preview < bar, "the bar {bar} is over the preview {preview}");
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

/// The titles of the boxes a source file opens, as written there.
fn boxes(source: &str) -> Vec<String> {
    let title = |p: &str| p.trim_start().strip_prefix("Some((")?.split(".into()").next().map(|t| t.trim().trim_matches('"').to_string());
    source.split("app.message =").skip(1).map(|p| title(p).unwrap_or("?".into())).collect()
}

/// live.rs and files.rs run only in a browser, so their source is read. Can't find this file (card 640), Moved to the bin
/// and No access stop the work, and "Saved as a copy" must be read before this page can load again: they
/// stay boxes until the next slice of card 516. "Not entered" is No access with changes that were still waiting (card
/// 580), and what was typed before the page was loaded again; what was typed in a cell that lost its place while the
/// page was open waits in the bar (card 706).
#[test]
fn what_arrives_by_itself_is_never_a_box() {
    let control = "app.message = Some((title.into(), text)); app.message = Some((\"A\".into(), t)); app.message = other;";
    assert_eq!(boxes(control), ["title", "A", "?"], "control: all are found");
    let live = ["Can't find this file", "Moved to the bin", "No access", "crate::messages::NOT_ENTERED", "crate::messages::NOT_ENTERED"];
    assert_eq!(boxes(include_str!("live.rs")), live);
    assert_eq!(boxes(include_str!("files.rs")), ["Version history", "Move to bin", "Saved as a copy"]);
}

/// A note scrolled out of view is saved by any press but one on the bar (card 554).
#[test]
fn a_note_scrolled_away_and_the_bar() {
    let mut h = doing("a note");
    let cells = h.state().app.grid.cells_rect.unwrap();
    let place = |h: &Sheets| crate::linkcard::cell_rect(&h.state().app, CellRef::parse("B3").unwrap()).filter(|r| cells.intersects(*r));
    h.input_mut().events.push(Event::PointerMoved(cells.center()));
    h.step();
    for _ in 0..12 {
        h.input_mut().events.push(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -200.0),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Unknown,
        });
        h.run_steps(3);
    }
    h.run_steps(20);
    assert_eq!(place(&h), None, "control: B3 is scrolled out of view");
    let note = |h: &Sheets| {
        h.state().app.session.active().unwrap().wb.active().unwrap().comments.get(&CellRef::parse("B3").unwrap()).map(|n| n.text.clone())
    };
    let words = spot(&h, "arrived").expect("the bar").left_center() + vec2(40.0, 0.0);
    click(&mut h, words);
    assert_eq!(note(&h), None, "a press on the bar is no press elsewhere");
    click(&mut h, cells.center());
    assert_eq!(note(&h).as_deref(), Some("ab"), "a press on the cells is");
}

/// Card 529: thirty values typed on a lost connection and refused one by one: one message, that
/// names them all. Another reason, or one read and closed before, makes a message of its own.
#[test]
fn refused_values_make_one_growing_list() {
    let h = page();
    let app = &h.state().app;
    for n in 1..=30 {
        arrived::refused(app, "Rows moved.", format!("Rows moved.\nNot put in: B{n} (\u{201c}v{n}\u{201d})"), Some(format!("B{n}")));
    }
    assert_eq!(waiting(&h), 1);
    let text = arrived::state(app)["text"].as_str().unwrap().to_string();
    assert!((1..=30).all(|n| text.contains(&format!("\nNot put in: B{n} (\u{201c}v{n}\u{201d})"))), "{text}");
    assert_eq!(text.matches("Rows moved.").count(), 1);
    arrived::refused(app, "Another reason.", "Another reason.\nNot put in: C1 (\u{201c}x\u{201d})".into(), None);
    arrived::refused(app, "Rows moved.", "Rows moved.".into(), Some("D4".into()));
    assert_eq!(waiting(&h), 3);
}

/// Until its message is closed, a refused value is only there: leaving the page asks first.
#[test]
fn a_refused_value_not_read_yet_holds_the_page() {
    let h = page();
    let app = &h.state().app;
    arrived::say(app, "Starbase Sheets", "Undone.".into(), None);
    arrived::not_saved(app, "the disk is full");
    assert!(!arrived::unread_changes());
    arrived::say(app, starsheets_sync::queue::CHECK_LAST, "We can't tell.".into(), None);
    assert!(arrived::unread_changes());
    arrived::empty();
    assert!(!arrived::unread_changes());
    arrived::refused(app, "Rows moved.", "Rows moved.\nNot put in: B1 (\u{201c}v\u{201d})".into(), None);
    assert!(arrived::unread_changes());
}

/// Card 679: a change was refused before Move to bin is chosen. Its words are only in the message, so the file stays
/// until that one is closed, also when an older message is in front of it.
#[test]
fn move_to_bin_waits_until_a_refused_change_is_read() {
    let mut h = page();
    arrives(&h, LATE);
    arrived::refused(&h.state().app, "Locked.", "Locked.\nNot put in: B2 (\u{201c}v\u{201d})".into(), None);
    h.step();
    for left in [1, 0] {
        assert!(!crate::shell::settle_for_bin(&mut h.state_mut().app), "{left} more after this one");
        let (_, said) = h.state_mut().app.message.take().expect("it says why");
        assert!(said.starts_with("Not moved to the bin: a change you typed was not saved."), "{said}");
        h.step();
        close(&mut h);
        // A second click straight after would count as a double-click, which closes only one.
        h.run_steps(60);
        assert_eq!(waiting(&h), left);
    }
    assert!(!arrived::unread_changes(), "closed");
    assert!(crate::shell::settle_for_bin(&mut h.state_mut().app));
}

/// The Find bar on the same page (card 645).
#[path = "findstrip_tests.rs"]
mod find_strip;

/// Ctrl+P on the same page (card 648).
#[path = "print_key_tests.rs"]
mod print_key;

/// The print screen on the same page (card 648).
#[path = "print_tests.rs"]
mod print_screen;

/// Menus, buttons and headers while a cell is open, on the same page (card 674).
#[path = "open_cell_commands_tests.rs"]
mod open_cell_commands;
