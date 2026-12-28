//! Card 554: a note, a comment and the side panels belong to the sheet and cell they were opened on.
//! Real clicks and keys on the boxes in the order web.rs draws them. `One` is in front, `Two` holds
//! a note on D3 ("precious"), a number rule on B2:B9 and a colour rule; none of that ever changes.
use egui::{Event, Key, Modifiers, PointerButton, Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use gridcraft_engine::Session;
use gridcraft_engine::core::CellRef;
use gridcraft_engine::model::{Comment, Sheet};
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;
use starbase_design::half_written::half_written;

use crate::bottom::Bottom;
use crate::linkcard::{LinkCard, cell_rect};
use crate::messages::Messages;
use crate::notes::{COMMENT_REQUEST, Notes, REQUEST};
use crate::panels::SidePanels;

struct App {
    app: SheetApp,
    bottom: Bottom,
    panels: SidePanels,
    messages: Messages,
    notes: Notes,
    link: LinkCard,
}
type H = Harness<'static, App>;

fn app() -> H {
    let mut s = Session::new();
    for (id, p) in [
        ("file.new", json!({})),
        ("sheet.rename", json!({"sheet": 0, "name": "One"})),
        ("home.insertSheet", json!({"name": "Two"})),
        ("sheet.activate", json!({"sheet": "Two"})),
        ("review.newNote", json!({"cell": "D3", "text": "precious"})),
        ("data.validation", json!({"range": "B2:B9", "type": "decimal", "operator": "greaterThan", "formula1": "77"})),
        ("home.conditionalFormat", json!({"range": "F2:F9", "rule": {"type": "noBlanks", "style": {"fill": "#FF0000"}}})),
        ("selection.set", json!({"range": "D3"})),
        ("sheet.activate", json!({"sheet": "One"})),
        ("insert.link", json!({"cell": "A1", "target": "Two!A1"})),
        ("selection.set", json!({"range": "D3"})),
    ] {
        s.execute(id, p).unwrap_or_else(|e| panic!("{id}: {e}"));
    }
    let mut app = SheetApp::new(s, Services::default());
    app.fonts_ready = true;
    // As the shell does: a click on a link shows its card.
    app.ui.sheets_keys = true;
    let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).with_accessibility_check(false).allow_missing_glyphs().build_ui_state(
        |ui, a: &mut App| {
            let ctx = ui.ctx().clone();
            a.app.logic(&ctx);
            a.bottom.ui(&mut a.app, ui);
            a.panels.intercept(&mut a.app, &ctx);
            a.panels.ui(&mut a.app, ui);
            a.messages.ui(&mut a.app, &ctx);
            a.app.ui(ui);
            a.panels.intercept(&mut a.app, &ctx);
            a.link.ui(&mut a.app, ui);
            a.notes.intercept(&mut a.app, &ctx);
            a.notes.ui(&mut a.app, ui);
        },
        App {
            app,
            bottom: Bottom::default(),
            panels: SidePanels::default(),
            messages: Messages::default(),
            notes: Notes::default(),
            link: LinkCard::default(),
        },
    );
    egui_extras::install_image_loaders(&h.ctx);
    starbase_design::fonts::install_shared_faces(&h.ctx);
    h.run_steps(6);
    h
}

// ---------------------------------------------------------------- what a person does

fn ask(h: &mut H, id: &'static str) {
    h.ctx.data_mut(|m| m.insert_temp(egui::Id::unique(id), true));
    h.run_steps(3);
}
fn typing(h: &mut H, text: &str) {
    for c in text.chars() {
        h.input_mut().events.push(Event::Text(c.to_string()));
        h.step();
    }
    h.run_steps(2);
}
fn click(h: &mut H, pos: Pos2) {
    let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::default() };
    h.input_mut().events.push(Event::PointerMoved(pos));
    h.run_steps(2);
    h.input_mut().events.push(button(true));
    h.run_steps(2);
    h.input_mut().events.push(button(false));
    h.run_steps(4);
}
fn target(h: &H, name: &str) -> Pos2 {
    let v = serde_json::to_value(crate::house::targets(&h.ctx)).unwrap();
    let n = |i: usize| v[name][i].as_f64().unwrap_or_else(|| panic!("no {name} in {v}")) as f32;
    egui::pos2(n(0), n(1))
}
fn tab(h: &mut H, name: &str) {
    let p = target(h, &format!("tab:{name}"));
    click(h, p);
    assert_eq!(front(h), name, "the tab was clicked");
}
fn cell(h: &mut H, at: &str) {
    let p = cell_rect(&h.state().app, CellRef::parse(at).unwrap()).unwrap().center();
    click(h, p);
}
fn button(h: &mut H, label: &str) {
    let p = h.query_all_by_label(label).last().unwrap_or_else(|| panic!("no button {label}")).rect().center();
    click(h, p);
}
fn run(h: &mut H, id: &str, p: serde_json::Value) {
    h.state_mut().app.run(id, p).unwrap_or_else(|e| panic!("{id}: {e}"));
    h.run_steps(4);
}
/// Somebody else does it: no box or selection of this person's moves.
fn other(h: &mut H, id: &str, p: serde_json::Value) {
    h.state_mut().app.session.execute(id, p).unwrap_or_else(|e| panic!("{id}: {e}"));
    h.run_steps(4);
}
fn press(h: &mut H, name: &str) {
    let p = target(h, name);
    click(h, p);
}
fn scroll_away(h: &mut H) {
    let p = cell_rect(&h.state().app, CellRef::parse("G12").unwrap()).unwrap().center();
    h.input_mut().events.push(Event::PointerMoved(p));
    h.step();
    for _ in 0..12 {
        h.input_mut().events.push(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -200.0),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::default(),
            source: egui::MouseWheelSource::Unknown,
        });
        h.run_steps(3);
    }
    h.run_steps(20);
    let app = &h.state().app;
    let seen = cell_rect(app, CellRef::parse("D3").unwrap()).is_some_and(|r| app.grid.cells_rect.unwrap().intersects(r));
    assert!(!seen, "D3 is scrolled out of view");
}

// ---------------------------------------------------------------- what the sheets hold

fn sheet<'a>(h: &'a H, name: &str) -> &'a Sheet {
    h.state().app.session.active().unwrap().wb.sheets.iter().find(|s| s.name == name).unwrap()
}
fn front(h: &H) -> String {
    h.state().app.session.active().unwrap().wb.active().unwrap().name.clone()
}
fn comment<'a>(h: &'a H, name: &str, at: &str) -> Option<&'a Comment> {
    sheet(h, name).comments.get(&CellRef::parse(at).unwrap())
}
fn text(h: &H, name: &str, at: &str) -> Option<String> {
    comment(h, name, at).map(|c| c.text.clone())
}
fn rules(h: &H, name: &str) -> Vec<String> {
    sheet(h, name).validations.iter().map(|v| format!("{} {:?}", v.ranges[0].a1(), v.f1)).collect()
}
fn colours(h: &H, name: &str) -> Vec<String> {
    sheet(h, name).cond_formats.iter().map(|c| format!("{} {:?}", c.ranges[0].a1(), c.rule)).collect()
}
/// Whatever happened, Two is as it was.
fn two_is_untouched(h: &H) {
    let was = app();
    let c = comment(h, "Two", "D3").expect("Two!D3 keeps its note");
    assert_eq!((c.text.as_str(), c.threaded), ("precious", false), "Two!D3 keeps its note");
    assert_eq!(sheet(h, "Two").comments.len(), 1, "nothing else landed on Two");
    assert_eq!(rules(h, "Two"), rules(&was, "Two"), "Two keeps its rule for allowed values");
    assert_eq!(colours(h, "Two"), colours(&was, "Two"), "Two keeps its colour rule");
}
fn says(h: &H, words: &[&str]) {
    assert!(h.query_by_label("Not entered").is_some(), "no box; waiting: {:?}", h.state().app.message);
    for w in words {
        assert!(h.query_all_by_label_contains(w).next().is_some(), "the box says {w:?}");
    }
}

fn close_message(h: &mut H) {
    h.key_press(Key::Enter);
    h.run_steps(4);
}

fn note(text: &str) -> H {
    let mut h = app();
    ask(&mut h, REQUEST);
    typing(&mut h, text);
    h
}
fn remark(text: &str) -> H {
    let mut h = app();
    ask(&mut h, COMMENT_REQUEST);
    typing(&mut h, text);
    h
}
/// The box of a comment shows.
fn box_open(h: &H) -> bool {
    h.query_by_label("Comment").is_some()
}

// ---------------------------------------------------------------- notes

#[test]
fn own_sheet_note_click_on_the_tab() {
    let mut h = note("mine");
    tab(&mut h, "Two");
    cell(&mut h, "A9");
    assert_eq!(text(&h, "One", "D3").as_deref(), Some("mine"));
    two_is_untouched(&h);
}

#[test]
fn own_sheet_note_scrolled_away_then_the_tab() {
    let mut h = note("mine");
    scroll_away(&mut h);
    assert_eq!(text(&h, "One", "D3"), None, "scrolling alone saves nothing");
    tab(&mut h, "Two");
    assert_eq!(text(&h, "One", "D3").as_deref(), Some("mine"));
    cell(&mut h, "A9");
    two_is_untouched(&h);
    // One step: one Undo takes it off, also from here.
    let _ = h.state_mut().app.run("edit.undo", json!({}));
    h.run_steps(3);
    assert_eq!(text(&h, "One", "D3"), None);
    two_is_untouched(&h);
}

#[test]
fn own_sheet_note_scrolled_away_then_a_click_on_its_sheet() {
    let mut h = note("mine");
    scroll_away(&mut h);
    let p = h.state().app.grid.cells_rect.unwrap().center();
    click(&mut h, p);
    assert_eq!(text(&h, "One", "D3").as_deref(), Some("mine"));
}

/// Without a press: a key, a menu's command, a macro.
#[test]
fn own_sheet_note_switched_without_a_click() {
    for away in [false, true] {
        let mut h = note("mine");
        if away {
            scroll_away(&mut h);
        }
        run(&mut h, "sheet.activate", json!({"sheet": "Two"}));
        assert_eq!(text(&h, "One", "D3").as_deref(), Some("mine"), "saved at once, scrolled away {away}");
        cell(&mut h, "A9");
        two_is_untouched(&h);
    }
}

/// An emptied note deletes its own note, not the one on the sheet in front.
#[test]
fn own_sheet_note_emptied_then_switched() {
    let mut h = app();
    run(&mut h, "review.newNote", json!({"cell": "D3", "text": "old"}));
    ask(&mut h, REQUEST);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    h.key_press(Key::Backspace);
    h.run_steps(2);
    run(&mut h, "sheet.activate", json!({"sheet": "Two"}));
    cell(&mut h, "A9");
    assert_eq!(text(&h, "One", "D3"), None);
    two_is_untouched(&h);
}

/// Asking for a note or comment elsewhere keeps the one still being written.
#[test]
fn own_sheet_note_and_the_next_request() {
    for id in [REQUEST, COMMENT_REQUEST] {
        let mut h = note("mine");
        run(&mut h, "selection.set", json!({"range": "F6"}));
        ask(&mut h, id);
        assert_eq!(text(&h, "One", "D3").as_deref(), Some("mine"), "{id}");
    }
}

#[test]
fn own_sheet_note_whose_sheet_was_deleted() {
    let mut h = note("a long thought");
    run(&mut h, "home.deleteSheet", json!({"sheet": "One"}));
    says(&h, &["\"One\" is no longer there", "your note on D3", "a long thought"]);
    two_is_untouched(&h);
}

/// A note only looked at says nothing when its sheet goes.
#[test]
fn own_sheet_note_unchanged_and_deleted() {
    let mut h = app();
    run(&mut h, "review.newNote", json!({"cell": "D3", "text": "old"}));
    ask(&mut h, REQUEST);
    run(&mut h, "home.deleteSheet", json!({"sheet": "One"}));
    assert!(h.query_by_label("Not entered").is_none());
    two_is_untouched(&h);
}

/// Refused (somebody commented on the cell meanwhile): the box shows the text, with the reason.
#[test]
fn own_sheet_note_refused() {
    let mut h = note("a long thought");
    other(&mut h, "review.newComment", json!({"sheet": "One", "cell": "D3", "text": "Ben's", "author": "Ben"}));
    tab(&mut h, "Two");
    says(&h, &["This cell has a comment", "Your note on D3", "a long thought"]);
    assert_eq!(text(&h, "One", "D3").as_deref(), Some("Ben's"));
    two_is_untouched(&h);
}

/// Shift+F2 while a comment is being written: the note has the place, then the comment is back.
#[test]
fn own_sheet_note_beside_a_comment() {
    let mut h = remark("for One");
    run(&mut h, "selection.set", json!({"range": "F6"}));
    ask(&mut h, REQUEST);
    typing(&mut h, "mine");
    assert!(h.state().app.editor.is_none(), "nothing is typed into the grid");
    cell(&mut h, "A9");
    assert_eq!(text(&h, "One", "F6").as_deref(), Some("mine"));
    button(&mut h, "Comment");
    assert_eq!(text(&h, "One", "D3").as_deref(), Some("for One"));
}

/// What closing the page asks about.
#[test]
fn own_sheet_typed_text_is_known_to_the_page() {
    for (text, asks) in [("", None), ("x", Some("a note"))] {
        let _h = note(text);
        assert_eq!(half_written(), asks, "{text:?}");
    }
    let mut h = remark("x");
    assert_eq!(half_written(), Some("a comment"));
    tab(&mut h, "Two");
    assert_eq!(half_written(), Some("a comment"), "also while it waits");
    drop(h);
    // The description of a protected range: every way out of it ends the asking.
    for out in ["Cancel", "Done", "protect:close"] {
        let mut h = app();
        h.ctx.data_mut(|m| m.insert_temp(egui::Id::unique(crate::protectpanel::REQUEST), 0_i64));
        h.run_steps(6);
        press(&mut h, "protect:desc");
        assert_eq!(half_written(), None, "only opened");
        typing(&mut h, "Totals");
        assert_eq!(half_written(), Some("a description"));
        if out == "protect:close" {
            press(&mut h, out)
        } else {
            button(&mut h, out)
        }
        assert_eq!(half_written(), None, "{out}");
    }
}

// ---------------------------------------------------------------- comments

/// Somebody commented on the cell while the new comment waited: it becomes a reply to theirs.
#[test]
fn own_sheet_new_comment_meets_a_thread() {
    for ask_again in [false, true] {
        let mut h = remark("for One");
        tab(&mut h, "Two");
        other(&mut h, "review.newComment", json!({"sheet": "One", "cell": "D3", "text": "Ben's", "author": "Ben"}));
        tab(&mut h, "One");
        if ask_again {
            ask(&mut h, COMMENT_REQUEST);
        }
        assert!(!box_open(&h), "not a new comment any more");
        button(&mut h, "Reply");
        let c = comment(&h, "One", "D3").unwrap();
        assert_eq!((c.text.as_str(), c.author.as_str()), ("Ben's", "Ben"), "theirs stays");
        assert_eq!(c.replies.iter().map(|r| r.1.as_str()).collect::<Vec<_>>(), ["for One"]);
        two_is_untouched(&h);
    }
}

/// The comment being changed went and another one is in its place, also one with the same words; or
/// it is the same one, changed in another tab.
#[test]
fn own_sheet_edit_meets_another_thread() {
    for (theirs, same) in [("Ben's", false), ("old", false), ("changed there", true)] {
        let mut h = app();
        run(&mut h, "review.newComment", json!({"cell": "D3", "text": "old", "author": crate::localstore::os_user_name()}));
        press(&mut h, "comment:more");
        // Its left end: the menu is wider than the card, and a press outside the card closes it.
        let row = h.query_all_by_label("Edit").last().expect("the menu").rect();
        click(&mut h, row.left_center() + vec2(12.0, 0.0));
        typing(&mut h, "a long thought");
        assert!(h.query_by_label("Save").is_some(), "the comment is being changed");
        // Both arrive at once: the box never sees the cell without a comment.
        if same {
            other(&mut h, "review.newComment", json!({"cell": "D3", "text": theirs}));
        } else {
            h.state_mut().app.session.execute("review.deleteComment", json!({"cell": "D3"})).unwrap();
            other(&mut h, "review.newComment", json!({"cell": "D3", "text": theirs, "author": "Ben"}));
        }
        says(&h, &["your comment on D3", "a long thought"]);
        assert_eq!(text(&h, "One", "D3").as_deref(), Some(theirs));
    }
}

#[test]
fn own_sheet_reply_whose_thread_is_gone() {
    for away in [false, true] {
        let mut h = app();
        run(&mut h, "review.newComment", json!({"cell": "D3", "text": "Right?", "author": "Ann"}));
        ask(&mut h, COMMENT_REQUEST);
        typing(&mut h, "a long thought");
        if away {
            tab(&mut h, "Two");
        }
        other(&mut h, "review.deleteComment", json!({"sheet": "One", "cell": "D3"}));
        if away {
            tab(&mut h, "One");
        }
        says(&h, &["your reply on D3", "a long thought"]);
        close_message(&mut h);
        assert!(h.query_by_label("Not entered").is_none(), "said once");
        two_is_untouched(&h);
    }
}

#[test]
fn own_sheet_comment_click_on_the_tab_and_back() {
    let mut h = remark("for One");
    tab(&mut h, "Two");
    assert!(!box_open(&h), "the box is not on Two");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    h.run_steps(3);
    cell(&mut h, "A9");
    two_is_untouched(&h);
    tab(&mut h, "One");
    assert!(box_open(&h), "the box is there again");
    button(&mut h, "Comment");
    let c = comment(&h, "One", "D3").expect("sent on its own sheet");
    assert_eq!((c.text.as_str(), c.threaded), ("for One", true));
    two_is_untouched(&h);
}

#[test]
fn own_sheet_comment_keyboard_switch() {
    let mut h = remark("for One");
    cell(&mut h, "J12");
    h.key_press_modifiers(Modifiers::COMMAND, Key::PageDown);
    h.run_steps(4);
    assert_eq!(front(&h), "Two", "Ctrl+PageDown goes to Two");
    assert!(!box_open(&h));
    h.key_press_modifiers(Modifiers::COMMAND, Key::PageUp);
    h.run_steps(4);
    button(&mut h, "Comment");
    assert_eq!(text(&h, "One", "D3").as_deref(), Some("for One"));
    two_is_untouched(&h);
}

#[test]
fn own_sheet_comment_switch_by_a_link() {
    let mut h = remark("for One");
    cell(&mut h, "A1");
    h.run_steps(10);
    let p = h.query_all_by_label("Go to").next().expect("the link's card").rect().center();
    click(&mut h, p);
    assert_eq!(front(&h), "Two", "the link leads to Two");
    assert!(!box_open(&h));
    two_is_untouched(&h);
    tab(&mut h, "One");
    button(&mut h, "Comment");
    assert_eq!(text(&h, "One", "D3").as_deref(), Some("for One"));
}

/// A comment started on Two does not push out the one waiting on One.
#[test]
fn own_sheet_comment_one_on_each_sheet() {
    let mut h = remark("for One");
    tab(&mut h, "Two");
    run(&mut h, "selection.set", json!({"range": "F6"}));
    ask(&mut h, COMMENT_REQUEST);
    typing(&mut h, "for Two");
    button(&mut h, "Comment");
    assert_eq!(text(&h, "Two", "F6").as_deref(), Some("for Two"));
    assert_eq!(text(&h, "Two", "D3").as_deref(), Some("precious"));
    tab(&mut h, "One");
    button(&mut h, "Comment");
    assert_eq!(text(&h, "One", "D3").as_deref(), Some("for One"));
}

/// A reply waits for its thread, although Two has none on that cell.
#[test]
fn own_sheet_reply_waits_for_its_thread() {
    let mut h = app();
    run(&mut h, "review.newComment", json!({"cell": "D3", "text": "Right?", "author": "Ann"}));
    ask(&mut h, COMMENT_REQUEST);
    typing(&mut h, "Yes");
    tab(&mut h, "Two");
    tab(&mut h, "One");
    button(&mut h, "Reply");
    assert_eq!(comment(&h, "One", "D3").unwrap().replies.iter().map(|r| r.1.as_str()).collect::<Vec<_>>(), ["Yes"]);
    two_is_untouched(&h);
}

/// What stands in one of the fields.
fn field(h: &H, text: &str) -> bool {
    h.query_all_by_value(text).next().is_some()
}
fn replies(h: &H, at: &str) -> Vec<String> {
    comment(h, "One", at).unwrap().replies.iter().map(|r| r.1.clone()).collect()
}
/// A reply typed to Ann's thread on One!D3.
fn reply() -> H {
    let mut h = app();
    run(&mut h, "review.newComment", json!({"cell": "D3", "text": "Right?", "author": "Ann", "date": "2026-12-20T09:12:00Z"}));
    ask(&mut h, COMMENT_REQUEST);
    typing(&mut h, "a long thought");
    h
}

/// The Resolve tick is not Cancel: what was typed stays, and can be sent.
#[test]
fn own_sheet_reply_and_the_resolve_tick() {
    let mut h = reply();
    press(&mut h, "comment:resolve");
    assert!(comment(&h, "One", "D3").unwrap().resolved);
    assert!(field(&h, "a long thought"), "the reply is still there");
    button(&mut h, "Reply");
    assert_eq!(replies(&h, "D3"), ["a long thought"]);
}

/// Resolved by somebody else: the thread stays open while a reply is being typed, also after they
/// open it again.
#[test]
fn own_sheet_reply_while_somebody_resolves() {
    for again in [false, true] {
        let mut h = reply();
        tab(&mut h, "Two");
        other(&mut h, "review.resolveComment", json!({"sheet": "One", "cell": "D3", "resolved": true}));
        tab(&mut h, "One");
        assert!(field(&h, "a long thought"), "the reply is still there");
        if again {
            other(&mut h, "review.resolveComment", json!({"cell": "D3", "resolved": false}));
        }
        button(&mut h, "Reply");
        assert_eq!(replies(&h, "D3"), ["a long thought"]);
        two_is_untouched(&h);
    }
}

#[test]
fn own_sheet_new_comment_meets_a_resolved_thread() {
    let mut h = remark("for One");
    tab(&mut h, "Two");
    other(&mut h, "review.newComment", json!({"sheet": "One", "cell": "D3", "text": "Ben's", "author": "Ben"}));
    other(&mut h, "review.resolveComment", json!({"sheet": "One", "cell": "D3", "resolved": true}));
    tab(&mut h, "One");
    assert!(field(&h, "for One"), "what was typed shows");
    button(&mut h, "Reply");
    assert_eq!((text(&h, "One", "D3").as_deref(), replies(&h, "D3")), (Some("Ben's"), vec!["for One".to_string()]));
}

/// A row inserted above puts another thread on the cell, by another person or an older one by Ann:
/// the reply goes where its own thread went (card 580; it used to be handed back).
#[test]
fn own_sheet_reply_and_another_thread_on_its_cell() {
    for (author, date) in [("Ben", "2026-12-20T09:12:00Z"), ("Ann", "2026-12-19T09:12:00Z")] {
        let mut h = reply();
        other(&mut h, "review.newComment", json!({"cell": "D2", "text": "theirs", "author": author, "date": date}));
        other(&mut h, "home.insertRows", json!({"rows": "2:2"}));
        assert_eq!(text(&h, "One", "D3").as_deref(), Some("theirs"), "control: the other thread is on D3 now");
        assert!(replies(&h, "D3").is_empty() && replies(&h, "D4").is_empty(), "control: not sent yet");
        button(&mut h, "Reply");
        assert!(replies(&h, "D3").is_empty(), "nothing for the other thread");
        assert_eq!(replies(&h, "D4"), ["a long thought"]);
    }
}

/// Ann changes her own words: still the same thread.
#[test]
fn own_sheet_reply_to_a_comment_that_was_edited() {
    let mut h = reply();
    other(&mut h, "review.newComment", json!({"cell": "D3", "text": "Right now?"}));
    button(&mut h, "Reply");
    assert_eq!(replies(&h, "D3"), ["a long thought"]);
}

/// May only comment, and somebody put a note on the cell: refused, and what was typed stays.
#[test]
fn own_sheet_comment_refused() {
    let mut h = remark("a long thought");
    h.state_mut().app.session.execute("review.newNote", json!({"cell": "D3", "text": "theirs"})).unwrap();
    let s = &mut h.state_mut().app.session;
    (s.read_only, s.comment_only) = (true, true);
    button(&mut h, "Comment");
    h.run_steps(2);
    assert!(h.query_all_by_label_contains("This cell has a note").next().is_some(), "it says why");
    press(&mut h, "Close");
    assert_eq!(comment(&h, "One", "D3").map(|c| (c.text.as_str(), c.threaded)), Some(("theirs", false)));
    assert!(box_open(&h) && field(&h, "a long thought"), "the box is still there with its text");
}

/// The right to edit is taken away while a comment waits or is being typed.
#[test]
fn own_sheet_comment_and_the_right_to_edit_goes() {
    for away in [false, true] {
        let mut h = remark("a long thought");
        if away {
            tab(&mut h, "Two");
        }
        h.state_mut().app.session.read_only = true;
        h.run_steps(4);
        says(&h, &["your comment on D3", "a long thought"]);
        assert!(half_written().is_none(), "closing the page asks nothing more");
    }
}

/// While the file is being moved nobody may write: the box waits and is there again.
#[test]
fn own_sheet_comment_while_the_file_is_moved() {
    let mut h = remark("a long thought");
    for on in [true, false] {
        h.state_mut().notes.moving = on;
        h.state_mut().app.session.read_only = on;
        h.run_steps(4);
        assert!(h.query_by_label("Not entered").is_none() && half_written().is_some(), "moving {on}");
    }
    button(&mut h, "Comment");
    assert_eq!(text(&h, "One", "D3").as_deref(), Some("a long thought"));
}

/// An empty box does not come back.
#[test]
fn own_sheet_comment_empty_box_goes() {
    let mut h = remark("");
    run(&mut h, "sheet.activate", json!({"sheet": "Two"}));
    run(&mut h, "sheet.activate", json!({"sheet": "One"}));
    assert!(!box_open(&h));
}

#[test]
fn own_sheet_comments_whose_sheet_was_deleted() {
    let mut h = remark("a long thought");
    cell(&mut h, "J12");
    ask(&mut h, COMMENT_REQUEST);
    typing(&mut h, "and another");
    tab(&mut h, "Two");
    run(&mut h, "home.deleteSheet", json!({"sheet": "One"}));
    says(&h, &["\"One\" is no longer there", "your comment on D3", "a long thought", "your comment on J12", "and another"]);
    close_message(&mut h);
    assert!(h.query_by_label("Not entered").is_none(), "said once");
    two_is_untouched(&h);
}

/// Another message is open: the text waits for its turn. A message handed over meanwhile would be
/// thrown away by the next command (`SheetApp::run` clears it).
#[test]
fn own_sheet_lost_text_waits_for_the_message_before_it() {
    let mut h = remark("a long thought");
    h.state_mut().app.message = Some(("First".into(), "one".into()));
    h.run_steps(2);
    run(&mut h, "home.deleteSheet", json!({"sheet": "One"}));
    run(&mut h, "cell.set", json!({"cell": "K1", "input": "x"}));
    close_message(&mut h);
    says(&h, &["a long thought"]);
}

/// Somebody's change or an undo brings the sheet back as a new one: same name, new uid.
#[test]
fn own_sheet_that_comes_again_as_a_new_one() {
    let again = |h: &mut H| {
        let d = h.state_mut().app.session.active_mut().unwrap();
        let mut wb = starsheets_sync::workbook_from_json(&starsheets_sync::workbook_json(&d.wb), None).unwrap();
        wb.set_active_sheet(d.wb.active_sheet());
        assert_ne!(wb.sheets[0].uid.get(), d.wb.sheets[0].uid.get());
        d.wb = std::sync::Arc::new(wb);
        h.run_steps(3);
    };
    let mut h = remark("for ");
    again(&mut h);
    typing(&mut h, "One");
    tab(&mut h, "Two");
    again(&mut h);
    assert!(h.query_by_label("Not entered").is_none());
    tab(&mut h, "One");
    button(&mut h, "Comment");
    assert_eq!(text(&h, "One", "D3").as_deref(), Some("for One"), "typing went on in the same box");
    two_is_untouched(&h);
}

/// Renamed while the box waits: still the same sheet.
#[test]
fn own_sheet_renamed_meanwhile() {
    let mut h = remark("for One");
    tab(&mut h, "Two");
    run(&mut h, "sheet.rename", json!({"sheet": 0, "name": "Uno"}));
    run(&mut h, "sheet.activate", json!({"sheet": "Uno"}));
    button(&mut h, "Comment");
    assert_eq!(text(&h, "Uno", "D3").as_deref(), Some("for One"));
}

// ---------------------------------------------------------------- side panels

/// The panel for allowed values open on a new drop-down for B2:B9 of One, with "Yes" typed.
fn dropdown() -> H {
    let mut h = app();
    run(&mut h, "selection.set", json!({"range": "B2:B9"}));
    ask(&mut h, crate::dvpanel::DROPDOWN_REQUEST);
    let p = target(&h, "dv:item:0");
    click(&mut h, p);
    typing(&mut h, "Yes");
    h
}
fn title(h: &H, t: &str) -> bool {
    h.query_by_label(t).is_some()
}

#[test]
fn own_sheet_allowed_values_panel() {
    for by_key in [false, true] {
        let mut h = dropdown();
        let one = rules(&h, "One");
        assert!(one.len() == 1 && one[0].contains("Yes"), "applied while typing: {one:?}");
        if by_key {
            run(&mut h, "sheet.activate", json!({"sheet": "Two"}));
        } else {
            tab(&mut h, "Two");
        }
        typing(&mut h, "x");
        assert!(!title(&h, "Data validation rules"), "the panel is not on Two");
        assert_eq!(rules(&h, "One"), one, "what was applied stays");
        two_is_untouched(&h);
        tab(&mut h, "One");
        press(&mut h, "dv:item:0");
        h.key_press(Key::End);
        typing(&mut h, "terday");
        assert!(rules(&h, "One")[0].contains("Yesterday"), "it goes on where it was: {:?}", rules(&h, "One"));
        two_is_untouched(&h);
    }
}

/// A rule that can't be applied yet is only in the panel.
#[test]
fn own_sheet_a_half_made_rule_waits() {
    let mut h = dropdown();
    press(&mut h, "dv:range");
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    typing(&mut h, "half");
    tab(&mut h, "Two");
    tab(&mut h, "One");
    assert!(h.query_all_by_value("half").next().is_some(), "the range as it was typed");
    two_is_untouched(&h);
}

/// It does not push out a named range that is being filled in: that is finished first.
#[test]
fn own_sheet_a_waiting_panel_and_a_named_range() {
    let mut h = dropdown();
    tab(&mut h, "Two");
    h.state_mut().app.open_dialog("defineName", json!({}));
    h.run_steps(4);
    tab(&mut h, "One");
    assert!(title(&h, "Named ranges") && !title(&h, "Data validation rules"));
    press(&mut h, "names:close");
    assert!(!title(&h, "Named ranges") && title(&h, "Data validation rules"));
}

/// The list belongs to no rule: it stays and shows the rules of the sheet in front.
#[test]
fn own_sheet_the_list_of_rules_stays() {
    let mut h = dropdown();
    let p = target(&h, "dv:done");
    click(&mut h, p);
    tab(&mut h, "Two");
    assert!(title(&h, "Data validation rules"));
    two_is_untouched(&h);
}

#[test]
fn own_sheet_allowed_values_panel_whose_sheet_was_deleted() {
    let mut h = dropdown();
    run(&mut h, "home.deleteSheet", json!({"sheet": "One"}));
    typing(&mut h, "x");
    assert!(!title(&h, "Data validation rules"));
    two_is_untouched(&h);
}

/// Deleted while the panel waits: it goes too, also when a new sheet gets the name.
#[test]
fn own_sheet_a_waiting_panel_whose_sheet_was_deleted() {
    let mut h = dropdown();
    tab(&mut h, "Two");
    run(&mut h, "home.deleteSheet", json!({"sheet": "One"}));
    run(&mut h, "home.insertSheet", json!({"name": "One"}));
    run(&mut h, "sheet.activate", json!({"sheet": "One"}));
    assert!(!title(&h, "Data validation rules"));
    two_is_untouched(&h);
}

fn colour_rule() -> H {
    let mut h = app();
    try_colours(&mut h);
    assert_eq!(colours(&h, "One").len(), 1, "the trial rule is on One");
    h
}
fn try_colours(h: &mut H) {
    run(h, "selection.set", json!({"range": "B2:B9"}));
    let a = h.state_mut();
    a.panels.cf.open(&a.app);
    h.run_steps(4);
}

#[test]
fn own_sheet_colour_rule_panel() {
    for gone in [false, true] {
        let mut h = colour_rule();
        let one = colours(&h, "One");
        if gone {
            run(&mut h, "home.deleteSheet", json!({"sheet": "One"}));
        } else {
            tab(&mut h, "Two");
            assert_eq!(colours(&h, "One"), one, "still on trial");
        }
        assert!(!title(&h, "Conditional format rules"), "the panel is not on Two");
        two_is_untouched(&h);
        if !gone {
            tab(&mut h, "One");
            press(&mut h, "cf:close");
            assert!(colours(&h, "One").is_empty(), "closing takes the trial off");
            two_is_untouched(&h);
        }
    }
}

/// The same panel used on Two meanwhile: each keeps its own rule.
#[test]
fn own_sheet_colour_rule_panel_on_both_sheets() {
    let mut h = colour_rule();
    let one = colours(&h, "One");
    tab(&mut h, "Two");
    try_colours(&mut h);
    assert!(title(&h, "Conditional format rules"));
    press(&mut h, "cf:close");
    assert_eq!(colours(&h, "One"), one);
    two_is_untouched(&h);
    tab(&mut h, "One");
    button(&mut h, "Cancel");
    assert!(colours(&h, "One").is_empty());
    two_is_untouched(&h);
}

#[test]
fn own_sheet_chart_panel() {
    let mut h = app();
    for (at, v) in [("H1", "x"), ("I1", "y"), ("H2", "a"), ("I2", "1"), ("H3", "b"), ("I3", "2")] {
        run(&mut h, "cell.set", json!({"cell": at, "input": v}));
    }
    run(&mut h, "insert.chart", json!({"range": "H1:I3"}));
    let id = sheet(&h, "One").charts[0].id;
    h.state_mut().panels.chart.chart = Some(id);
    h.run_steps(4);
    assert!(title(&h, "Chart editor"));
    tab(&mut h, "Two");
    assert!(!title(&h, "Chart editor"), "the panel is not on Two");
    tab(&mut h, "One");
    assert!(title(&h, "Chart editor"), "it is there again");
}

#[test]
fn own_sheet_alternating_colours_panel() {
    let mut h = app();
    run(&mut h, "selection.set", json!({"range": "B2:C9"}));
    ask(&mut h, crate::altcolours::REQUEST);
    assert!(title(&h, "Alternating colours"));
    let one = colours(&h, "One");
    assert!(!one.is_empty());
    tab(&mut h, "Two");
    assert!(!title(&h, "Alternating colours"), "the panel is not on Two");
    assert_eq!(colours(&h, "One"), one);
    two_is_untouched(&h);
    tab(&mut h, "One");
    assert!(title(&h, "Alternating colours"), "it is there again");
}

#[path = "note_and_comment_tests.rs"]
mod note_and_comment;
