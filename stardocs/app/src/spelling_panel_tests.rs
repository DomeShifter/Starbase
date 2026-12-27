//! Card 621: Tools › Spelling and grammar in the window: which mistake is shown, what a press does to the
//! text, and what it must never do.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};
use serde_json::{Value, json};
use wordcraft_engine::Selection;

use crate::shell_tests::{Win, body_text, keys, steps, type_text, window};

type H = Harness<'static, Win>;

fn typed(text: &str) -> H {
    let mut h = window(1400.0);
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            keys(&mut h, Modifiers::NONE, Key::Enter);
        }
        type_text(&mut h, line);
    }
    h
}

fn open(text: &str) -> H {
    let mut h = typed(text);
    f7(&mut h);
    h
}

fn f7(h: &mut H) {
    keys(h, Modifiers::NONE, Key::F7);
    steps(h, 4);
}

fn press(h: &mut H, key: Key) {
    keys(h, Modifiers::NONE, key);
    steps(h, 3);
}

fn click(h: &mut H, label: &str) {
    h.get(By::new().label(label)).click();
    steps(h, 5);
}

fn panel(h: &mut H) -> Value {
    h.state_mut().state()["spelling"].clone()
}

fn words(h: &mut H) -> String {
    panel(h)["view"]["words"].as_str().unwrap_or("-").to_string()
}

fn text(h: &mut H) -> String {
    body_text(h).trim().to_string()
}

fn undo(h: &mut H) {
    h.state_mut().app.run("edit.undo", json!({})).unwrap();
    steps(h, 3);
}

#[test]
fn f7_goes_to_the_mistake_and_enter_corrects_it() {
    let mut h = open("See teh cat adn dog.");
    assert_eq!(words(&mut h), "teh", "from the end of the text on to its beginning");
    assert_eq!(panel(&mut h)["view"]["at"], json!([1, 2]));
    assert_eq!(panel(&mut h)["view"]["lang"].as_str().map(|l| &l[..2]), Some("en"));
    press(&mut h, Key::Enter);
    assert_eq!(text(&mut h), "See the cat adn dog.");
    assert_eq!(words(&mut h), "adn", "and on to the next one");
    press(&mut h, Key::Enter);
    assert_eq!(text(&mut h), "See the cat and dog.");
    assert_eq!(panel(&mut h)["view"]["is"], "finished");
    h.get_by_label("All checked");
    undo(&mut h);
    assert_eq!(text(&mut h), "See the cat adn dog.", "one step for each correction");
    undo(&mut h);
    assert_eq!(text(&mut h), "See teh cat adn dog.");
}

/// The right one of several, and only that one.
#[test]
fn a_correction_changes_the_words_shown_and_no_others() {
    let mut h = open("A teh here.\nA teh there.\nA teh again.");
    f7(&mut h);
    assert_eq!(panel(&mut h)["view"]["at"], json!([2, 3]));
    type_text(&mut h, "tea");
    press(&mut h, Key::Enter);
    let all = text(&mut h);
    let lines: Vec<&str> = all.lines().collect();
    assert_eq!(lines, ["A teh here.", "A tea there.", "A teh again."]);
    assert_eq!(panel(&mut h)["view"]["at"], json!([2, 2]));
}

/// Safety rule 1: the text at the cursor changed since the panel was drawn: nothing is replaced.
#[test]
fn a_correction_for_words_that_are_gone_changes_nothing() {
    let mut h = open("The teh cat adn dog.");
    let w = h.state_mut();
    // Between the drawing and the press, the cursor is put on the other mistake (as a script or another
    // person's change would).
    let mut a = w.app.session.sel.anchor.clone();
    a.off = 12;
    let mut b = a.clone();
    b.off = 15;
    w.app.session.sel = Selection { anchor: a, focus: b };
    h.input_mut().events.push(Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    steps(&mut h, 4);
    assert_eq!(text(&mut h), "The teh cat adn dog.");
    assert_eq!(words(&mut h), "adn", "it shows what is there now");
}

/// Safety rules 1 and 6: while somebody types in the page the panel waits, and still shows the word as it
/// was. A click on a suggestion then changes nothing: the word is another one by now.
#[test]
fn a_click_on_a_suggestion_right_after_typing_in_the_word_changes_nothing() {
    let mut h = open("The teh cat.");
    let end = h.state().app.session.sel.ordered().1.clone();
    let row = {
        let at = crate::shell::targets(&h.ctx)["spelling:suggestion0"].clone();
        egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32)
    };
    let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    let page = egui::pos2(300.0, 600.0);
    for pressed in [true, false] {
        h.input_mut().events.extend([Event::PointerMoved(page), button(page, pressed)]);
        steps(&mut h, 1);
    }
    h.state_mut().app.session.sel = Selection::caret(end);
    steps(&mut h, 4);
    assert_eq!((words(&mut h).as_str(), panel(&mut h)["keyboard"].clone()), ("teh", json!(false)));
    h.input_mut().events.extend([Event::Text("x".into()), Event::PointerMoved(row)]);
    // The letter is in the text in the first frame; the panel could read it in the second.
    steps(&mut h, 2);
    assert_eq!((words(&mut h).as_str(), text(&mut h).as_str()), ("teh", "The tehx cat."), "it waits while somebody types");
    h.input_mut().events.push(button(row, true));
    h.input_mut().events.push(button(row, false));
    steps(&mut h, 1);
    assert_eq!(text(&mut h), "The tehx cat.");
    steps(&mut h, 4);
    assert_eq!((words(&mut h).as_str(), text(&mut h).as_str()), ("tehx", "The tehx cat."), "it shows what is there now");
}

/// Safety rule 2, over the document: a held Enter corrects one word.
#[test]
fn a_held_enter_corrects_one_word() {
    let mut h = open("The teh cat adn dog wrod.");
    h.input_mut().events.push(Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    steps(&mut h, 1);
    for _ in 0..12 {
        h.input_mut().events.push(Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: true, modifiers: Modifiers::NONE });
        steps(&mut h, 1);
    }
    assert_eq!(text(&mut h), "The the cat adn dog wrod.");
}

/// Safety rule 3: Esc leaves the cursor behind the word with nothing selected.
#[test]
fn after_esc_a_letter_does_not_replace_the_word() {
    let mut h = open("The teh cat.");
    press(&mut h, Key::Escape);
    assert_eq!(panel(&mut h)["open"], false);
    assert!(h.state().app.session.sel.is_collapsed());
    type_text(&mut h, "x");
    assert_eq!(text(&mut h), "The tehx cat.");
}

/// Safety rule 5: typing and Delete while a row has the keyboard leave the text alone.
#[test]
fn keys_on_a_row_never_reach_the_text() {
    let mut h = open("The teh cat.");
    for key in [Key::Delete, Key::Backspace, Key::End, Key::PageDown] {
        press(&mut h, key);
    }
    keys(&mut h, Modifiers::COMMAND, Key::A);
    keys(&mut h, Modifiers::COMMAND, Key::B);
    h.input_mut().events.push(Event::Paste("lost".into()));
    steps(&mut h, 3);
    assert_eq!(text(&mut h), "The teh cat.");
    assert_eq!(words(&mut h), "teh");
    type_text(&mut h, "ten");
    assert_eq!(text(&mut h), "The teh cat.", "letters go into the field");
    assert_eq!(panel(&mut h)["typed"], "ten");
}

#[test]
fn undo_on_a_row_brings_the_word_back_on_the_screen() {
    let mut h = open("The teh cat adn dog.");
    press(&mut h, Key::Enter);
    assert_eq!(words(&mut h), "adn");
    keys(&mut h, Modifiers::COMMAND, Key::Z);
    steps(&mut h, 3);
    assert_eq!(text(&mut h), "The teh cat adn dog.");
    assert_eq!(words(&mut h), "teh");
}

/// Safety rule 6: a click on a marked word shows it, and the keyboard is the page's.
#[test]
fn a_click_on_a_marked_word_shows_it() {
    let mut h = open("The teh cat.\nA wrod here.");
    let s = &h.state().app.session;
    let path = s.doc.para_paths(wordcraft_doc::StoryRef::Body)[1].clone();
    let at = wordcraft_doc::Pos { path, off: 3, ..s.sel.focus.clone() };
    let ctx = h.ctx.clone();
    // The press itself, on the page, and where the page puts the cursor for it.
    let page = egui::pos2(300.0, 600.0);
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerMoved(page));
        h.input_mut().events.push(Event::PointerButton { pos: page, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        steps(&mut h, 1);
    }
    h.state_mut().app.session.sel = Selection::caret(at);
    steps(&mut h, 2);
    assert_eq!(words(&mut h), "wrod");
    assert_eq!(panel(&mut h)["keyboard"], false);
    assert!(ctx.memory(|m| m.focused()).is_some(), "the page has it");
    type_text(&mut h, "x");
    assert!(text(&mut h).contains("A wxrod here."), "{}", text(&mut h));
}

/// Card 495: Bob begins a comment (it has no words yet), and it comes onto this page while a correction is half typed. That
/// is no comment begun here, so the panel stays, with the letters in it; one begun here still shuts it.
#[test]
fn a_colleagues_empty_comment_leaves_the_panel_and_what_is_typed_in_it() {
    let mut h = open("The teh cat.");
    type_text(&mut h, "tea");
    assert_eq!(panel(&mut h)["open"], true);
    let shell = &mut h.state_mut();
    let start = wordcraft_engine::io::save_bytes("a.docx", &shell.app.session.doc).unwrap();
    let mut bob = wordcraft_engine::Session::new(wordcraft_engine::io::open_bytes("a.docx", &start).unwrap());
    (bob.author, bob.random_comment_ids) = ("Bob".into(), true);
    bob.run("select.text", &json!({"text": "cat"})).unwrap();
    bob.run("review.newComment", &json!({"text": ""})).unwrap();
    let newer = wordcraft_engine::io::save_bytes("a.docx", &bob.doc).unwrap();
    let before = shell.app.session.doc.comments.keys().copied().collect();
    crate::comment_merge::take_in(&mut shell.app.session, &start, &newer, &[]).unwrap();
    assert_eq!(shell.app.session.doc.comments.len(), 1, "it came");
    shell.shell.comments_came(&shell.app, &before);
    steps(&mut h, 3);
    assert_eq!(panel(&mut h)["open"], true);
    press(&mut h, Key::Enter);
    assert_eq!(text(&mut h), "The tea cat.", "the letters were still there");
    h.state_mut().app.run("review.newComment", json!({"text": ""})).unwrap();
    steps(&mut h, 3);
    assert_eq!(panel(&mut h)["open"], false, "one begun here shuts it");
}

/// Safety rule 7, and Comments in its place.
#[test]
fn another_document_or_comments_shuts_it() {
    let mut h = open("The teh cat.");
    h.state_mut().app.run("view.commentsPane", json!({"value": true})).unwrap();
    steps(&mut h, 3);
    assert_eq!(panel(&mut h)["open"], false);
    assert_eq!(h.state_mut().state()["commentsPanel"]["open"], true);
    f7(&mut h);
    assert_eq!(panel(&mut h)["open"], true, "it is drawn in the place of Comments");
    press(&mut h, Key::Escape);
    assert_eq!(h.state_mut().state()["commentsPanel"]["open"], true, "Comments is back");
    f7(&mut h);
    h.state_mut().app.session = wordcraft_engine::Session::new(wordcraft_engine::blank_document(&Default::default()));
    steps(&mut h, 3);
    assert_eq!(panel(&mut h)["open"], false);
}

#[test]
fn who_may_not_change_the_document_is_told_so() {
    for (viewing, says) in [(true, crate::spelling_panel::CANT_CHANGE), (false, crate::spelling_panel::ONLY_COMMENT)] {
        let mut h = typed("The teh cat.");
        let view = &mut h.state_mut().app.session.view;
        (view.viewing, view.commenting) = (viewing, !viewing);
        steps(&mut h, 2);
        f7(&mut h);
        assert_eq!(panel(&mut h)["open"], false);
        assert_eq!(
            starbase_design::ui::message_bar::current(&h.ctx).map(|m| m.text).as_deref(),
            Some(says),
            "it is told where Docs shows such things"
        );
        assert!(crate::shell::greyed(&h.state().app, "review.spelling"));
        // The right to change it goes while the panel is open.
        let mut h = open("The teh cat.");
        let view = &mut h.state_mut().app.session.view;
        (view.viewing, view.commenting) = (viewing, !viewing);
        steps(&mut h, 2);
        assert_eq!(panel(&mut h)["open"], false);
        assert_eq!(text(&mut h), "The teh cat.");
    }
}

#[test]
fn a_correction_while_suggesting_is_a_suggestion() {
    let mut h = typed("The teh cat.");
    h.state_mut().app.run("review.trackChanges", json!({"value": true})).unwrap();
    f7(&mut h);
    press(&mut h, Key::Enter);
    let doc = &h.state().app.session.doc;
    let changed = body_text_of(doc);
    assert!(["The theteh cat.", "The tehthe cat."].contains(&changed.as_str()), "the new word beside the old one, struck out: {changed}");
    undo(&mut h);
    assert_eq!(text(&mut h), "The teh cat.");
}

fn body_text_of(doc: &wordcraft_doc::Document) -> String {
    doc.para_paths(wordcraft_doc::StoryRef::Body).iter().filter_map(|p| doc.para(wordcraft_doc::StoryRef::Body, p)).map(|p| p.text.clone()).collect()
}

#[test]
fn ignore_and_add_leave_the_text_as_it_is() {
    let _alone = crate::words::alone_with_the_list();
    for (n, button) in ["Ignore", "Ignore all", "Add to dictionary"].into_iter().enumerate() {
        let word = format!("zqcardsix{}", ["a", "b", "c"][n]);
        let mut h = open(&format!("The {word} cat.\nA {word} dog."));
        assert_eq!(words(&mut h), word);
        click(&mut h, button);
        assert_eq!(text(&mut h).lines().collect::<Vec<_>>(), [format!("The {word} cat."), format!("A {word} dog.")]);
        if button == "Ignore" {
            assert_eq!(panel(&mut h)["view"]["at"], json!([1, 1]), "the other one is still there");
            continue;
        }
        // The page takes an added word over into the account's book, where it waits until it is sent.
        let text = text(&mut h);
        crate::words::step(None, || text.clone());
        assert_eq!(crate::words::info().words.contains(&word), button == "Add to dictionary", "{button}");
        assert_eq!(panel(&mut h)["view"]["is"], "finished", "{button}");
        assert_eq!(panel(&mut h)["view"]["ignored"], u8::from(button == "Ignore all"));
    }
}

#[test]
fn an_empty_document_has_nothing_to_check() {
    let mut h = window(1400.0);
    f7(&mut h);
    h.get_by_label("Nothing to check");
    click(&mut h, "Done");
    assert_eq!(panel(&mut h)["open"], false);
}

/// The old pane stays away, and its AutoCorrect has a row of its own in Tools.
#[test]
fn tools_has_the_autocorrect_window() {
    let mut h = open("The teh cat.");
    assert!(h.query_by_label("Not in Dictionary").is_none() && h.query_by_label("Proofing").is_none());
    press(&mut h, Key::Escape);
    click(&mut h, "Tools");
    click(&mut h, "AutoCorrect…");
    assert!(h.state().app.dialog.is_some());
}

/// How long the count takes in a very long document. It prints what a frame costs at most.
#[test]
fn a_very_long_document_is_counted_in_slices() {
    let mut h = window(1400.0);
    let line = "Quite ordinary words fill this paragraph so that a long report has something to read in it, and one of them is wrnog.\n";
    h.state_mut().app.run("text.insert", json!({"text": line.repeat(3000), "paragraphs": true})).unwrap();
    f7(&mut h);
    let started = std::time::Instant::now();
    let mut frames = 0;
    while panel(&mut h)["view"]["at"].is_null() {
        steps(&mut h, 1);
        frames += 1;
        assert!(frames < 5000, "{}", panel(&mut h));
    }
    println!("COUNT 3000 paragraphs: {frames} frames, {:?}, longest slice {} ms", started.elapsed(), panel(&mut h)["countMs"]);
    assert_eq!(panel(&mut h)["view"]["at"][1], 3000);
}

/// Card 540's Print covers the document, and the panel with it: a key pressed there is not the panel's, and
/// nothing out of sight is changed or decided.
#[test]
fn while_print_is_open_no_key_reaches_the_panel_behind_it() {
    let mut h = open("See teh cat adn dog.");
    let before = panel(&mut h);
    assert_eq!((words(&mut h).as_str(), before["keyboard"].clone()), ("teh", json!(true)));
    keys(&mut h, Modifiers::COMMAND, Key::P);
    steps(&mut h, 3);
    assert!(h.state().app.ui.backstage, "Print is open");
    type_text(&mut h, "own");
    press(&mut h, Key::Enter);
    press(&mut h, Key::F7);
    assert!(h.state().app.ui.backstage, "still in Print");
    press(&mut h, Key::Escape);
    assert!(!h.state().app.ui.backstage, "Esc leaves Print, not the panel");
    steps(&mut h, 3);
    assert_eq!(text(&mut h), "See teh cat adn dog.");
    let after = panel(&mut h);
    assert_eq!((&after["open"], &after["typed"], &after["view"]), (&json!(true), &before["typed"], &before["view"]));
    // And it goes on as before.
    f7(&mut h);
    assert_eq!(panel(&mut h)["open"], json!(true));
    assert_eq!(text(&mut h), "See teh cat adn dog.");
}

/// F7 pressed at the beginning of a document, and the search for its only mistake, at the end, held up as in
/// a very long one.
fn searching() -> H {
    let mut h = to_search();
    f7(&mut h);
    assert_eq!(panel(&mut h)["view"]["is"], "checking");
    h
}

fn to_search() -> H {
    let mut h = window(1400.0);
    h.state_mut().app.run("text.insert", json!({"text": "All is well here.\nAnd here.\nThe last wrod.", "paragraphs": true})).unwrap();
    h.state_mut().app.run("caret.docStart", json!({})).unwrap();
    steps(&mut h, 3);
    crate::spelling_panel::hold_search(true);
    h
}

/// Lets the search go on to its end.
fn searched(h: &mut H) {
    assert_eq!(panel(h)["view"]["is"], "checking", "it was still under way");
    crate::spelling_panel::hold_search(false);
    for _ in 0..50 {
        steps(h, 3);
        if panel(h)["view"]["is"] != "checking" {
            return;
        }
    }
    panic!("still checking: {}", panel(h));
}

#[test]
fn a_slow_search_ends_at_the_mistake_with_the_keyboard() {
    let mut h = searching();
    searched(&mut h);
    let p = panel(&mut h);
    assert_eq!((words(&mut h).as_str(), &p["keyboard"]), ("wrod", &json!(true)));
}

/// The find box, opened and typed in while the search goes on: it keeps the keyboard, and the selection
/// stays where it was.
#[test]
fn a_slow_search_leaves_the_keyboard_to_the_find_box_opened_meanwhile() {
    let mut h = searching();
    let sel = h.state().app.session.sel.clone();
    keys(&mut h, Modifiers::COMMAND, Key::F);
    steps(&mut h, 3);
    type_text(&mut h, "zeb");
    searched(&mut h);
    type_text(&mut h, "ra");
    assert_eq!(h.state().app.session.find.query, "zebra", "all of it went into the box");
    let p = panel(&mut h);
    assert_eq!((&p["keyboard"], &p["typed"]), (&json!(false), &json!("")));
    assert_eq!(p["view"], json!({"is": "elsewhere", "left": 1}), "the panel says there is one");
    assert_eq!(h.state().app.session.sel, sel);
    assert!(text(&mut h).ends_with("The last wrod."));
    // Its button goes there.
    click(&mut h, "Continue");
    assert_eq!(words(&mut h), "wrod");
}

/// The same with a window over the document.
#[test]
fn a_slow_search_leaves_the_keyboard_to_a_window_opened_meanwhile() {
    let mut h = searching();
    let sel = h.state().app.session.sel.clone();
    click(&mut h, "Tools");
    click(&mut h, "AutoCorrect…");
    assert!(h.state().app.dialog.is_some());
    let had = h.ctx.memory(|m| m.focused());
    searched(&mut h);
    assert_eq!(panel(&mut h)["keyboard"], false);
    assert_eq!(h.ctx.memory(|m| m.focused()), had);
    assert_eq!(h.state().app.session.sel, sel, "what the window is about is still what is selected");
}

/// A press of the mouse where `label` is: unlike `click`, it takes the keyboard along, as a person's does.
fn tap(h: &mut H, label: &str) {
    let at = h.get(By::new().label(label)).rect().center();
    tap_at(h, at);
}

fn tap_at(h: &mut H, at: egui::Pos2) {
    h.hover_at(at);
    h.drag_at(at);
    h.drop_at(at);
    steps(h, 5);
}

/// Format › the window of Borders and shading, or of Page border.
fn border_window(h: &mut H, page: bool) {
    tap(h, "Format");
    tap(h, if page { "Page border" } else { "Borders and shading" });
    assert_eq!(borders(h)["page"], page, "the window is open");
}

fn borders(h: &mut H) -> Value {
    h.state_mut().state()["dialogs"]["borders"].clone()
}

/// Cards 621 and 624 meet: one Esc closes the window, the next the panel, and in between the keyboard is on the
/// panel again, not on the page, where a letter would replace the marked word.
#[test]
fn a_border_window_over_the_panel_gives_the_keyboard_back_to_it() {
    for page in [false, true] {
        let mut h = open("See teh cat.");
        let sel = h.state().app.session.sel.clone();
        border_window(&mut h, page);
        type_text(&mut h, "x");
        press(&mut h, Key::Escape);
        assert!(borders(&mut h).is_null(), "Esc closes the window");
        let p = panel(&mut h);
        assert_eq!((&p["open"], &p["keyboard"], &p["view"]["words"], &p["typed"]), (&json!(true), &json!(true), &json!("teh"), &json!("teh")));
        assert_eq!(h.state().app.session.sel, sel);
        type_text(&mut h, "tea");
        assert_eq!((panel(&mut h)["typed"].clone(), text(&mut h)), (json!("tea"), "See teh cat.".into()));
        press(&mut h, Key::Escape);
        press(&mut h, Key::Escape);
        assert_eq!(panel(&mut h)["open"], false);
        assert_eq!(text(&mut h), "See teh cat.");
    }
}

/// The person was typing on the page beside the panel: that is where the keyboard goes back to.
#[test]
fn a_border_window_gives_the_keyboard_back_to_the_page_when_that_had_it() {
    let mut h = open("See teh cat.");
    tap_at(&mut h, egui::pos2(500.0, 700.0));
    assert_eq!(panel(&mut h)["keyboard"], false);
    h.state_mut().app.run("caret.docEnd", json!({})).unwrap();
    steps(&mut h, 3);
    border_window(&mut h, false);
    press(&mut h, Key::Escape);
    assert!(borders(&mut h).is_null());
    let p = panel(&mut h);
    assert_eq!((&p["open"], &p["keyboard"]), (&json!(true), &json!(false)));
    type_text(&mut h, "!");
    assert_eq!(text(&mut h), "See teh cat.!");
}

/// A window that comes without a click, as from the search in the menus: the panel had the keyboard until then,
/// and gets none of the window's keys.
#[test]
fn a_border_window_without_a_click_gets_the_keys_of_the_panel() {
    let mut h = open("See teh cat.");
    let w = h.state_mut();
    w.shell.borders.open(&mut w.app, false);
    steps(&mut h, 3);
    type_text(&mut h, "x");
    press(&mut h, Key::F7);
    press(&mut h, Key::Escape);
    let p = panel(&mut h);
    assert!(borders(&mut h).is_null(), "Esc closes the window");
    assert_eq!((&p["open"], &p["keyboard"], &p["typed"]), (&json!(true), &json!(true), &json!("teh")));
    assert_eq!(text(&mut h), "See teh cat.");
}

/// Save changes the paragraph under the panel: the mistake is still the one shown, and can be corrected.
#[test]
fn a_border_saved_over_the_panel_leaves_the_mistake_where_it_was() {
    let mut h = open("See teh cat.");
    border_window(&mut h, false);
    crate::shell_tests::click_target(&mut h, "borders:box");
    crate::shell_tests::click_target(&mut h, "borders:save");
    steps(&mut h, 5);
    assert!(borders(&mut h).is_null());
    assert_eq!((words(&mut h).as_str(), panel(&mut h)["keyboard"].clone()), ("teh", json!(true)));
    press(&mut h, Key::Enter);
    assert_eq!(text(&mut h), "See the cat.");
    undo(&mut h);
    assert_eq!(text(&mut h), "See teh cat.", "the border is a step of its own");
}

/// The other way round: F7 doesn't open the panel behind the window, nor move what the window is about.
#[test]
fn f7_does_nothing_behind_a_border_window() {
    for page in [false, true] {
        let mut h = typed("See teh cat.");
        let sel = h.state().app.session.sel.clone();
        border_window(&mut h, page);
        f7(&mut h);
        // Also with the keyboard on something in the window.
        crate::shell_tests::click_target(&mut h, "borders:box");
        f7(&mut h);
        assert_eq!((&panel(&mut h)["open"], &borders(&mut h)["page"]), (&json!(false), &json!(page)));
        assert_eq!(h.state().app.session.sel, sel);
        press(&mut h, Key::Escape);
        assert!(borders(&mut h).is_null());
        f7(&mut h);
        assert_eq!(words(&mut h), "teh");
        press(&mut h, Key::Escape);
        assert_eq!(panel(&mut h)["open"], false);
    }
}

/// A slow search under way when a border window opens is dropped, and Continue takes it up again.
#[test]
fn a_slow_search_is_dropped_for_a_border_window() {
    for page in [false, true] {
        let mut h = searching();
        let sel = h.state().app.session.sel.clone();
        border_window(&mut h, page);
        searched(&mut h);
        assert_eq!(borders(&mut h)["page"], page);
        assert_eq!(h.state().app.session.sel, sel, "what the window is about is still what is selected");
        assert_eq!(panel(&mut h)["view"], json!({"is": "elsewhere", "left": 1}));
        press(&mut h, Key::Escape);
        assert!(borders(&mut h).is_null());
        assert_eq!(panel(&mut h)["open"], true);
        tap(&mut h, "Continue");
        assert_eq!(words(&mut h), "wrod");
    }
}

/// A menu opened while the search goes on: it isn't pulled to the mistake behind the menu, and Enter corrects
/// nothing there. File, a list of the toolbar, and the page's right-click menu.
#[test]
fn a_slow_search_is_dropped_for_an_open_menu() {
    for menu in ["File", "a list of the toolbar", "right-click"] {
        let mut h = searching();
        let (sel, before) = (h.state().app.session.sel.clone(), text(&mut h));
        match menu {
            "File" => tap(&mut h, "File"),
            "right-click" => {
                h.state_mut().app.canvas.context_menu_from_keys = true;
                steps(&mut h, 4);
            }
            _ => {
                crate::shell_tests::click_target(&mut h, "toolbar:font");
                steps(&mut h, 3);
            }
        }
        assert!(egui::Popup::is_any_open(&h.ctx) || h.state().app.canvas.context_menu_open, "{menu}: it is open");
        searched(&mut h);
        assert_eq!((words(&mut h).as_str(), &h.state().app.session.sel), ("-", &sel), "{menu}: the search was dropped");
        assert_eq!(panel(&mut h)["keyboard"], false, "{menu}");
        press(&mut h, Key::Enter);
        assert_eq!(text(&mut h), before, "{menu}: Enter corrected nothing");
    }
}

/// The menu the search was asked from doesn't stop it.
#[test]
fn a_slow_search_asked_from_a_menu_goes_on() {
    let mut h = to_search();
    tap(&mut h, "Tools");
    // The button in the toolbar has the same name; the menu's row is below it.
    let rows = h.query_all(By::new().label("Spelling and grammar")).map(|n| n.rect().center());
    let row = rows.max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
    tap_at(&mut h, row);
    searched(&mut h);
    assert_eq!(words(&mut h), "wrod");
}

// Where cards 621, 626 and 631 meet: Special characters and this panel take each other's place, and Word count
// is a window of Docs' own.

fn picker(h: &H) -> &starbase_design::ui::character_picker::Picker {
    &h.state().shell.characters.picker
}

/// What is typed goes to the search of Special characters, and nowhere else.
fn characters_have_it(h: &mut H, way: &str) {
    assert_eq!((picker(h).is_open(), picker(h).has_keyboard()), (true, true), "{way}: Special characters is open");
    assert_eq!(panel(h)["open"], false, "{way}: and it alone");
}

/// A row of the open menu, also one that shows its keys.
fn tap_row(h: &mut H, label: &str) {
    let at = crate::shell_tests::entry(h, label).rect().center();
    tap_at(h, at);
}

/// Insert › Special characters, with the mouse.
fn characters(h: &mut H) {
    tap(h, "Insert");
    tap(h, "Special characters");
}

fn f7_event(repeat: bool) -> Event {
    Event::Key { key: Key::F7, physical_key: None, pressed: true, repeat, modifiers: Modifiers::NONE }
}

/// The row in Tools, the button in the toolbar (the same name, above it) and F7.
fn spelling_by(h: &mut H, way: &str) {
    if way == "F7" {
        return f7(h);
    }
    if way == "menu" {
        tap(h, "Tools");
    }
    let all = h.query_all(By::new().label("Spelling and grammar")).map(|n| n.rect().center());
    let at = all.max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
    tap_at(h, at);
}

#[test]
fn special_characters_takes_the_place_of_the_panel() {
    for typed in ["", "tea"] {
        let mut h = open("See teh cat.");
        if !typed.is_empty() {
            type_text(&mut h, typed);
            assert_eq!(panel(&mut h)["typed"], json!(typed));
        }
        characters(&mut h);
        characters_have_it(&mut h, typed);
        type_text(&mut h, "check mark");
        assert_eq!(picker(&h).query(), "check mark", "the search got it all");
        assert_eq!(text(&mut h), "See teh cat.");
        let sign = picker(&h).marked(starbase_design::ui::character_picker::special_characters()).unwrap();
        press(&mut h, Key::Enter);
        type_text(&mut h, "!");
        assert_eq!(text(&mut h), format!("See teh{sign}! cat."), "behind the word that was shown, which stays");
        // Opened again it begins afresh: the half-typed correction went, as when Comments comes.
        f7(&mut h);
        assert_ne!(panel(&mut h)["typed"], json!("tea"));
    }
}

/// Asked for without a click, so with the keyboard still in the panel's field: a character goes in the text, not
/// in the field that has gone.
#[test]
fn a_character_after_the_panels_field_goes_in_the_text() {
    let mut h = open("See teh cat.");
    type_text(&mut h, "tea");
    let w = h.state_mut();
    w.shell.row(&mut w.app, crate::characters::COMMAND, json!({}));
    steps(&mut h, 4);
    characters_have_it(&mut h, "from the field");
    type_text(&mut h, "check mark");
    press(&mut h, Key::Enter);
    let after = text(&mut h);
    assert!(after.starts_with("See teh") && after.ends_with(" cat.") && after.chars().count() == 13, "{after}");
}

#[test]
fn the_panel_takes_the_place_of_special_characters() {
    for way in ["menu", "button", "F7"] {
        for in_page in [false, true] {
            let mut h = typed("See teh cat.");
            characters(&mut h);
            type_text(&mut h, "ti");
            if in_page {
                // On the page, not on the characters over it.
                let over = picker(&h).rect().unwrap().expand(20.0);
                let mut free = [840.0, 700.0, 560.0, 420.0].into_iter().flat_map(|y| [500.0, 700.0].map(|x| egui::pos2(x, y)));
                let at = free.find(|p| !over.contains(*p)).unwrap();
                tap_at(&mut h, at);
                assert!(picker(&h).is_open() && !picker(&h).has_keyboard());
            }
            spelling_by(&mut h, way);
            let p = panel(&mut h);
            assert!(!picker(&h).is_open(), "{way}, {in_page}: one panel at a time");
            assert_eq!((words(&mut h).as_str(), &p["keyboard"]), ("teh", &json!(true)), "{way}, {in_page}");
            type_text(&mut h, "tea");
            assert_eq!((panel(&mut h)["typed"].clone(), text(&mut h)), (json!("tea"), "See teh cat.".into()), "{way}, {in_page}");
            press(&mut h, Key::Enter);
            assert_eq!(text(&mut h), "See tea cat.");
        }
    }
}

/// Letters around F7 in one frame: the one before was the search's, the one after is nobody's. A held F7 is one
/// press.
#[test]
fn letters_around_f7_in_special_characters_never_reach_the_text() {
    let mut h = typed("See teh cat adn dog.");
    characters(&mut h);
    h.input_mut().events.extend([Event::Text("a".into()), f7_event(false), Event::Text("b".into()), f7_event(true)]);
    steps(&mut h, 1);
    h.input_mut().events.extend([f7_event(true), Event::Text("c".into())]);
    steps(&mut h, 6);
    assert_eq!((text(&mut h).as_str(), words(&mut h).as_str()), ("See teh cat adn dog.", "teh"));
    assert!(!picker(&h).is_open());
    // Enter picks a character, which goes in the text; the F7 behind it opens the panel.
    let mut h = typed("Teh cat ");
    characters(&mut h);
    type_text(&mut h, "check mark");
    let enter = Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
    h.input_mut().events.extend([enter, f7_event(false), Event::Text("b".into())]);
    steps(&mut h, 6);
    assert_eq!((words(&mut h).as_str(), panel(&mut h)["keyboard"].clone(), picker(&h).is_open()), ("Teh", json!(true), false));
    assert!(!text(&mut h).contains('b'));
}

/// A search that takes long: until it is there the letters are the panel's, not the page's.
#[test]
fn a_slow_search_after_special_characters_leaves_the_page_no_letters() {
    for way in ["menu", "button", "F7"] {
        let mut h = to_search();
        let before = text(&mut h);
        characters(&mut h);
        spelling_by(&mut h, way);
        assert_eq!((panel(&mut h)["view"]["is"].clone(), picker(&h).is_open()), (json!("checking"), false), "{way}");
        type_text(&mut h, "x");
        assert_eq!(text(&mut h), before, "{way}");
        searched(&mut h);
        assert_eq!((words(&mut h).as_str(), &panel(&mut h)["keyboard"]), ("wrod", &json!(true)), "{way}");
        assert_eq!(text(&mut h), before, "{way}");
    }
}

/// Word count over the panel, as the border windows: its keys are its own, F7 does nothing behind it, and the
/// keyboard goes back to where it was.
#[test]
fn word_count_over_the_panel_gives_the_keyboard_back_to_it() {
    for (in_page, close) in [(false, Key::Escape), (false, Key::Enter), (true, Key::Escape)] {
        let mut h = open("See teh cat.");
        if in_page {
            tap_at(&mut h, egui::pos2(500.0, 700.0));
            h.state_mut().app.run("caret.docEnd", json!({})).unwrap();
            steps(&mut h, 3);
        }
        let sel = h.state().app.session.sel.clone();
        tap(&mut h, "Tools");
        tap_row(&mut h, "Word count");
        let open = |h: &mut H| h.state_mut().state()["dialogs"]["wordCount"].clone();
        assert_eq!(open(&mut h), true);
        type_text(&mut h, "x");
        f7(&mut h);
        assert_eq!((open(&mut h), text(&mut h), &h.state().app.session.sel), (json!(true), "See teh cat.".into(), &sel));
        press(&mut h, close);
        assert_eq!((open(&mut h), panel(&mut h)["open"].clone()), (json!(false), json!(true)), "{close:?} closes the window alone");
        assert_eq!((text(&mut h).as_str(), panel(&mut h)["keyboard"].clone()), ("See teh cat.", json!(!in_page)));
        type_text(&mut h, "tea");
        let (want, field) = if in_page { ("See teh cat.tea", "") } else { ("See teh cat.", "tea") };
        assert_eq!(text(&mut h), want);
        if !in_page {
            assert_eq!(panel(&mut h)["typed"], json!(field));
        }
    }
}

/// Word count over Special characters: that goes, as for any window, and no letter is lost on the way.
#[test]
fn word_count_closes_special_characters() {
    let mut h = typed("One");
    characters(&mut h);
    tap(&mut h, "Tools");
    tap_row(&mut h, "Word count");
    assert_eq!((h.state_mut().state()["dialogs"]["wordCount"].clone(), picker(&h).is_open()), (json!(true), false));
    press(&mut h, Key::Escape);
    steps(&mut h, 3);
    type_text(&mut h, " two");
    assert_eq!(text(&mut h), "One two");
}

/// Page setup (card 630) over the panel, as the border windows: its keys are its own, F7 does nothing behind it,
/// one Esc closes it alone, and the keyboard goes back to where it was.
#[test]
fn page_setup_over_the_panel_gives_the_keyboard_back_to_it() {
    for in_page in [false, true] {
        let mut h = open("See teh cat.");
        if in_page {
            tap_at(&mut h, egui::pos2(500.0, 700.0));
            h.state_mut().app.run("caret.docEnd", json!({})).unwrap();
            steps(&mut h, 3);
        }
        let sel = h.state().app.session.sel.clone();
        tap(&mut h, "File");
        tap(&mut h, "Page setup");
        assert!(h.state().shell.page_setup.is_open());
        type_text(&mut h, "x");
        f7(&mut h);
        assert_eq!((h.state().shell.page_setup.is_open(), text(&mut h), &h.state().app.session.sel), (true, "See teh cat.".into(), &sel));
        press(&mut h, Key::Escape);
        assert!(!h.state().shell.page_setup.is_open());
        let p = panel(&mut h);
        assert_eq!((&p["open"], &p["keyboard"]), (&json!(true), &json!(!in_page)), "{in_page}: Esc closes the window alone");
        type_text(&mut h, "tea");
        assert_eq!(text(&mut h), if in_page { "See teh cat.tea" } else { "See teh cat." });
    }
}

/// Page setup over Special characters: that goes, as for any window. And a slow search isn't shown behind it.
#[test]
fn page_setup_closes_special_characters_and_drops_a_slow_search() {
    let mut h = typed("One");
    characters(&mut h);
    tap(&mut h, "File");
    tap(&mut h, "Page setup");
    assert_eq!((h.state().shell.page_setup.is_open(), picker(&h).is_open()), (true, false));
    press(&mut h, Key::Escape);
    steps(&mut h, 3);
    type_text(&mut h, " two");
    assert_eq!(text(&mut h), "One two");

    let mut h = searching();
    let sel = h.state().app.session.sel.clone();
    tap(&mut h, "File");
    tap(&mut h, "Page setup");
    searched(&mut h);
    assert_eq!((h.state().shell.page_setup.is_open(), &h.state().app.session.sel), (true, &sel));
}

/// The other windows (here the list of shortcuts, with no box typed in, as Share is): F7 does nothing behind them
/// either, and the keyboard comes back to the panel.
#[test]
fn f7_does_nothing_behind_any_window_over_the_panel() {
    let mut h = open("See teh cat.");
    type_text(&mut h, "te");
    keys(&mut h, Modifiers::COMMAND, Key::Slash);
    steps(&mut h, 2);
    let shortcuts = |h: &mut H| h.state_mut().state()["dialogs"]["shortcuts"].clone();
    assert_eq!(shortcuts(&mut h), true);
    h.ctx.memory_mut(|m| m.focused().map(|id| m.surrender_focus(id)));
    f7(&mut h);
    type_text(&mut h, "x");
    let p = panel(&mut h);
    assert_eq!((&p["keyboard"], &p["typed"]), (&json!(false), &json!("te")), "the panel behind it got nothing");
    press(&mut h, Key::Escape);
    let p = panel(&mut h);
    assert_eq!((shortcuts(&mut h), &p["open"], &p["keyboard"]), (json!(false), &json!(true), &json!(true)), "Esc closes the window alone");
    type_text(&mut h, "a");
    assert_eq!((panel(&mut h)["open"].clone(), text(&mut h)), (json!(true), "See teh cat.".into()));
}

/// Superscript and subscript have keys of Docs' own: typed in a box, or on a row of the panel, they leave the
/// document alone.
#[test]
fn superscript_keys_in_a_box_leave_the_document_alone() {
    for place in ["the page", "a row", "the field", "the characters", "Find"] {
        let mut h = typed("See teh cat.");
        h.state_mut().app.run("select.text", json!({"text": "teh"})).unwrap();
        steps(&mut h, 3);
        match place {
            "a row" => f7(&mut h),
            "the field" => {
                f7(&mut h);
                type_text(&mut h, "tea");
            }
            "the characters" => characters(&mut h),
            "Find" => {
                keys(&mut h, Modifiers::COMMAND, Key::F);
                steps(&mut h, 3);
            }
            _ => {}
        }
        for key in [Key::Period, Key::Comma] {
            let rev = h.state().app.session.rev();
            keys(&mut h, Modifiers::COMMAND, key);
            assert_eq!(h.state().app.session.rev() != rev, place == "the page", "{place}: {key:?}");
        }
    }
}
