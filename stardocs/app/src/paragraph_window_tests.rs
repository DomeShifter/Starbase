//! Card 631: the window Paragraph, driven as a person does: the menu, clicks and keys.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, reason = "tests")]

use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT, Queryable};
use serde_json::{Value, json};
use wordcraft_doc::props::{Align, LineSpacing, ParaProps};
use wordcraft_doc::{Document, Path, StoryRef};
use wordcraft_engine::cmd::para::selected_on_page;
use wordcraft_geom::Region;
use wordcraft_ui_egui::dialogs::Dialog;

use crate::shell_tests::{Win, body_text, click, click_target, is_greyed, keys, menu, run, steps, type_text, window};

const CM: f32 = 72.0 / 2.54;

/// A window with these paragraphs, British; the caret is in the first one.
fn with(paras: &[ParaProps]) -> Harness<'static, Win> {
    let mut doc = Document::from_text(&vec!["Text"; paras.len()].join("\n"));
    for (i, props) in paras.iter().enumerate() {
        doc.para_mut(StoryRef::Body, &Path::top(i)).unwrap().props = props.clone();
    }
    let mut h = window(1400.0);
    h.state_mut().app.session.system_region = Region::from_tag("en-GB");
    h.state_mut().app.session.set_document(doc);
    steps(&mut h, 4);
    h
}

fn all(paras: &[ParaProps]) -> Harness<'static, Win> {
    let mut h = with(paras);
    run(&mut h, "select.all", json!({}));
    h
}

fn open(h: &mut Harness<'static, Win>) {
    menu(h, &["Format", "Line and paragraph spacing", "Paragraph…"]);
    assert!(shown(h).is_object(), "the window is open");
}

/// What the window shows, `null` when it is closed.
fn shown(h: &mut Harness<'static, Win>) -> Value {
    h.state_mut().state()["dialogs"]["paragraph"].clone()
}

/// The pointer rests on a target until its hint shows.
fn hover(h: &mut Harness<'static, Win>, name: &str) {
    let at = crate::shell::targets(&h.ctx)[name].clone();
    let at = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
    for by in [2.0, 0.0] {
        h.input_mut().events.push(egui::Event::PointerMoved(at + egui::vec2(by, 0.0)));
        steps(h, 1);
    }
    steps(h, 90);
}

fn pick(h: &mut Harness<'static, Win>, list: &str, choice: &str) {
    click_target(h, &format!("paragraph:{list}"));
    click_target(h, &format!("paragraph:{list}:{choice}"));
}

fn write(h: &mut Harness<'static, Win>, field: &str, text: &str) {
    click_target(h, &format!("paragraph:{field}"));
    keys(h, Modifiers::COMMAND, Key::A);
    type_text(h, text);
}

fn save(h: &mut Harness<'static, Win>) {
    click_target(h, "paragraph:save");
    steps(h, 2);
    let s = shown(h);
    assert!(s.is_null(), "{s}");
}

fn props(h: &Harness<'static, Win>) -> Vec<ParaProps> {
    let doc = &h.state().app.session.doc;
    doc.para_paths(StoryRef::Body).iter().map(|p| doc.para(StoryRef::Body, p).unwrap().props.clone()).collect()
}

fn plain() -> ParaProps {
    ParaProps::default()
}

#[test]
fn paragraph_window_keeps_exact_spacing() {
    for (spacing, kind) in [(LineSpacing::Exactly(14.0), "Exactly"), (LineSpacing::AtLeast(14.0), "AtLeast")] {
        let old = ParaProps { line_spacing: Some(spacing), ..plain() };
        let mut h = with(std::slice::from_ref(&old));
        open(&mut h);
        let s = shown(&mut h);
        assert_eq!((&s["line"], &s["value"]), (&json!(kind), &json!("14 pt")), "{s}");
        write(&mut h, "before", "6");
        save(&mut h);
        assert_eq!(props(&h), [ParaProps { space_before: Some(6.0), ..old }]);
    }
}

#[test]
fn paragraph_window_keeps_char_indents() {
    let old = ParaProps { indent_left_chars: Some(2.0), indent_first_chars: Some(1.0), ..plain() };
    let mut h = with(std::slice::from_ref(&old));
    let size = selected_on_page(&h.state().app.session)[0].indent_first;
    assert!(size > 5.0);
    open(&mut h);
    let s = shown(&mut h);
    assert_ne!((&s["left"], &s["first"]), (&json!("0 cm"), &json!("None")), "as on the page: {s}");
    write(&mut h, "before", "6");
    save(&mut h);
    assert_eq!(props(&h), [ParaProps { space_before: Some(6.0), ..old }]);
    // A length shows on the page too.
    open(&mut h);
    write(&mut h, "left", "2");
    save(&mut h);
    let now = &selected_on_page(&h.state().app.session)[0];
    assert!((now.indent_left - 2.0 * CM).abs() < 0.01 && now.indent_first == size, "{now:?}");
}

#[test]
fn paragraph_window_keeps_distribute() {
    let old = ParaProps { align: Some(Align::Distribute), ..plain() };
    let mut h = with(std::slice::from_ref(&old));
    open(&mut h);
    assert_eq!(shown(&mut h)["align"], "Distribute");
    write(&mut h, "after", "3");
    save(&mut h);
    assert_eq!(props(&h), [ParaProps { space_after: Some(3.0), ..old }]);
}

#[test]
fn paragraph_window_mixed_stays() {
    let old = [
        ParaProps {
            align: Some(Align::Center),
            indent_left: Some(10.0),
            indent_first: Some(20.0),
            space_before: Some(4.0),
            keep_next: Some(true),
            ..plain()
        },
        ParaProps { space_before_auto: Some(true), indent_first: Some(30.0), line_spacing: Some(LineSpacing::Exactly(20.0)), ..plain() },
    ];
    let mut h = all(&old);
    open(&mut h);
    let s = shown(&mut h);
    assert_eq!((&s["align"], &s["line"], &s["switches"]["keepNext"]), (&Value::Null, &Value::Null, &Value::Null), "{s}");
    assert_eq!((&s["left"], &s["before"], &s["first"], &s["length"]), (&json!(""), &json!(""), &json!("Indented"), &json!("")), "{s}");
    // Emptied, a field says Mixed again.
    write(&mut h, "length", "1");
    write(&mut h, "before", "x");
    assert_eq!(shown(&mut h)["note"], "Type a space between 0 pt and 1584 pt.");
    for field in ["length", "before"] {
        click_target(&mut h, &format!("paragraph:{field}"));
        keys(&mut h, Modifiers::COMMAND, Key::A);
        keys(&mut h, Modifiers::NONE, Key::Backspace);
    }
    let s = shown(&mut h);
    assert_eq!((&s["note"], &s["save"], &s["length"]), (&Value::Null, &json!(false), &json!("")), "{s}");
    write(&mut h, "after", "7");
    save(&mut h);
    let after = |p: &ParaProps| ParaProps { space_after: Some(7.0), ..p.clone() };
    assert_eq!(props(&h), old.each_ref().map(after));
}

#[test]
fn everything_it_shows_is_saved_in_one_step() {
    let mut h = with(&[plain(), plain()]);
    let before = h.state().app.session.doc.clone();
    open(&mut h);
    pick(&mut h, "align", "Justify");
    write(&mut h, "left", "1");
    write(&mut h, "right", "2 mm");
    pick(&mut h, "first", "Indented");
    assert_eq!(shown(&mut h)["length"], "1.27 cm");
    write(&mut h, "length", "0.5");
    write(&mut h, "before", "6");
    write(&mut h, "after", "auto");
    pick(&mut h, "line", "Custom");
    write(&mut h, "value", "1,3");
    click_target(&mut h, "paragraph:contextualSpacing");
    save(&mut h);
    let p = props(&h);
    assert_eq!(p[1], plain(), "the caret's paragraph only");
    let near = |a: Option<f32>, cm: f32| (a.unwrap() - cm * CM).abs() < 0.01;
    assert!(near(p[0].indent_left, 1.0) && near(p[0].indent_right, 0.2) && near(p[0].indent_first, 0.5), "{:?}", p[0]);
    assert_eq!((p[0].align, p[0].space_before, p[0].space_after_auto), (Some(Align::Justify), Some(6.0), Some(true)));
    assert_eq!((p[0].line_spacing, p[0].contextual_spacing), (Some(LineSpacing::Multiple(1.3)), Some(true)));
    // What it shows again is what was typed, and Undo is one step.
    open(&mut h);
    let s = shown(&mut h);
    assert_eq!((&s["value"], &s["after"], &s["save"]), (&json!("1.3"), &json!("Auto"), &json!(false)), "{s}");
    click_target(&mut h, "paragraph:cancel");
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(h.state().app.session.doc.last_section, before.last_section);
    assert_eq!(props(&h), [plain(), plain()]);
    assert!(!h.state().app.session.can_undo());
}

/// The other lines give way, so that the first one doesn't stand in the margin.
#[test]
fn a_hanging_first_line_has_room_to_hang_in() {
    let mut h = with(&[plain()]);
    open(&mut h);
    pick(&mut h, "first", "Hanging");
    write(&mut h, "length", "2");
    assert_eq!(shown(&mut h)["left"], "2 cm");
    pick(&mut h, "first", "None");
    let s = shown(&mut h);
    assert_eq!((&s["left"], &s["save"]), (&json!("0 cm"), &json!(false)), "and back: {s}");
    pick(&mut h, "first", "Hanging");
    save(&mut h);
    assert_eq!((props(&h)[0].indent_left, props(&h)[0].indent_first), (Some(36.0), Some(-36.0)));
    // One that hangs already gives way to a longer length, not to a shorter one, and a left indent of one's own wins.
    let mut h = with(&[ParaProps { indent_left: Some(20.0), indent_first: Some(-20.0), ..plain() }]);
    open(&mut h);
    write(&mut h, "length", "2");
    assert_eq!(shown(&mut h)["left"], "2 cm");
    write(&mut h, "length", "0.5");
    assert_eq!(shown(&mut h)["left"], "0.71 cm");
    write(&mut h, "length", "2");
    write(&mut h, "left", "0.3");
    save(&mut h);
    assert!((props(&h)[0].indent_left.unwrap() - 0.3 * CM).abs() < 0.01);
    // From right to left the first line hangs at the right.
    let mut h = with(&[ParaProps { bidi: Some(true), ..plain() }]);
    open(&mut h);
    pick(&mut h, "first", "Hanging");
    let s = shown(&mut h);
    assert_eq!((&s["left"], &s["right"]), (&json!("0 cm"), &json!("1.27 cm")), "{s}");
    save(&mut h);
    assert_eq!(props(&h)[0].indent_left, Some(36.0), "its start");
}

/// Each of the paragraphs moves in only as far as its own first line needs.
#[test]
fn a_hanging_first_line_has_room_in_every_paragraph() {
    let bidi = Some(true);
    let mut h = all(&[plain(), ParaProps { indent_left: Some(72.0), ..plain() }, ParaProps { bidi, ..plain() }]);
    open(&mut h);
    pick(&mut h, "first", "Hanging");
    let s = shown(&mut h);
    assert_eq!((&s["left"], &s["right"], &s["length"]), (&json!(""), &json!(""), &json!("1.27 cm")), "{s}");
    save(&mut h);
    let now: Vec<_> = props(&h).iter().map(|p| (p.indent_left, p.indent_first, p.indent_right)).collect();
    assert_eq!(now, [(Some(36.0), Some(-36.0), None), (Some(72.0), Some(-36.0), None), (Some(36.0), Some(-36.0), None)]);
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(props(&h)[0], plain(), "one step");
}

/// Hanging paragraphs too: only one whose first line would go further out moves in.
#[test]
fn a_longer_hanging_line_has_room_and_a_shorter_one_moves_nothing() {
    let hangs = |left: f32, by: f32| ParaProps { indent_left: Some(left), indent_first: Some(-by), ..plain() };
    // The first one stands in the margin already, at the length that is chosen.
    let old = [hangs(0.0, 36.0), hangs(20.0, 20.0), plain(), hangs(36.0, 36.0), hangs(10.0, 50.0)];
    let mut h = all(&old);
    open(&mut h);
    pick(&mut h, "first", "Hanging");
    let s = shown(&mut h);
    assert_eq!((&s["left"], &s["length"]), (&json!(""), &json!("1.27 cm")), "{s}");
    save(&mut h);
    let now: Vec<_> = props(&h).iter().map(|p| (p.indent_left.unwrap(), p.indent_first.unwrap())).collect();
    assert_eq!(now, [(0.0, -36.0), (36.0, -36.0), (36.0, -36.0), (36.0, -36.0), (10.0, -36.0)]);
    assert_eq!(selected_on_page(&h.state().app.session).len(), old.len(), "still selected");
    run(&mut h, "edit.undo", json!({}));
    assert_eq!((props(&h).as_slice(), h.state().app.session.can_undo()), (&old[..], false), "one step");
    // Shorter: the indents stay, also where the line stands in the margin.
    let mut h = all(&[hangs(36.0, 36.0), hangs(5.0, 36.0)]);
    open(&mut h);
    write(&mut h, "length", "0.5");
    save(&mut h);
    assert_eq!(props(&h).iter().map(|p| p.indent_left).collect::<Vec<_>>(), [Some(36.0), Some(5.0)]);
}

/// Save doesn't scroll, also where only some of the paragraphs move in.
#[test]
fn saving_paragraphs_that_differ_keeps_the_view() {
    let mut old = vec![plain(); 150];
    old[0] = ParaProps { indent_left: Some(0.0), indent_first: Some(-36.0), ..plain() };
    let mut h = all(&old);
    open(&mut h);
    pick(&mut h, "first", "Hanging");
    let view = h.state().app.canvas.scroll_offset;
    save(&mut h);
    steps(&mut h, 10);
    let left: Vec<_> = props(&h).iter().map(|p| p.indent_left.unwrap()).collect();
    assert_eq!((left[0], left[1], left[149]), (0.0, 36.0, 36.0));
    assert_eq!(h.state().app.canvas.scroll_offset, view);
}

#[test]
fn an_exact_line_starts_with_room_for_the_text() {
    let mut h = with(&[plain()]);
    run(&mut h, "select.all", json!({}));
    run(&mut h, "format.size", json!({"size": 20}));
    open(&mut h);
    pick(&mut h, "line", "Exactly");
    assert_eq!(shown(&mut h)["value"], "24 pt");
    pick(&mut h, "line", "AtLeast");
    assert_eq!(shown(&mut h)["value"], "24 pt", "another rule keeps the number");
    write(&mut h, "value", "30");
    pick(&mut h, "line", "Custom");
    assert_eq!(shown(&mut h)["value"], "1", "lines, not points");
    write(&mut h, "value", "0");
    assert_eq!(shown(&mut h)["note"], "Type a number of lines between 0.06 and 132.");
    pick(&mut h, "line", "Double");
    save(&mut h);
    assert_eq!(props(&h)[0].line_spacing, Some(LineSpacing::Multiple(2.0)));
}

#[test]
fn direction_turns_the_paragraph_and_nothing_else() {
    let old = ParaProps { indent_left: Some(36.0), ..plain() };
    let mut h = with(std::slice::from_ref(&old));
    open(&mut h);
    click_target(&mut h, "paragraph:more");
    pick(&mut h, "direction", "true");
    let s = shown(&mut h);
    assert_eq!((&s["align"], &s["left"], &s["right"]), (&json!("Right"), &json!("0 cm"), &json!("1.27 cm")), "as the menu does: {s}");
    save(&mut h);
    assert_eq!(props(&h), [ParaProps { bidi: Some(true), ..old }]);
}

#[test]
fn the_switches_under_more_save_their_own_field() {
    let keys_of = ["keepNext", "keepLines", "pageBreakBefore", "widowControl", "mirrorIndents", "suppressHyphens", "suppressLineNumbers"];
    let mut h = with(&[plain()]);
    open(&mut h);
    assert!(crate::shell::targets(&h.ctx).get("paragraph:keepNext").is_none(), "folded");
    click_target(&mut h, "paragraph:more");
    let was = shown(&mut h)["switches"].clone();
    assert!(crate::shell::targets(&h.ctx).get("paragraph:kinsoku").is_none(), "no East Asian text");
    for key in keys_of {
        click_target(&mut h, &format!("paragraph:{key}"));
    }
    let s = shown(&mut h);
    let changed = s["patch"]["props"].as_object().unwrap();
    assert_eq!(changed.len(), keys_of.len(), "{changed:?}");
    for key in keys_of {
        assert_eq!(changed[key], json!(!was[key].as_bool().unwrap()), "{key}");
    }
    save(&mut h);
    open(&mut h);
    for key in keys_of {
        assert_eq!(shown(&mut h)["switches"][key], changed[key], "{key}");
    }
}

#[test]
fn east_asian_settings_show_where_they_mean_something() {
    let mut h = with(&[plain(), plain()]);
    h.state_mut().app.session.doc.para_mut(StoryRef::Body, &Path::top(1)).unwrap().text = "漢字".into();
    open(&mut h);
    click_target(&mut h, "paragraph:more");
    // Under what fits in the window: the wheel, or the test's own hand on it.
    assert_eq!(shown(&mut h)["asian"], true);
    click_target(&mut h, "paragraph:cancel");
    // One that is off its default shows too, and WordCraft's own way in unfolds More.
    let mut h = with(&[ParaProps { word_wrap: Some(false), ..plain() }]);
    open(&mut h);
    let s = shown(&mut h);
    assert_eq!((&s["asian"], &s["more"]), (&json!(true), &json!(false)), "{s}");
    click_target(&mut h, "paragraph:cancel");
    let mut h = with(&[plain()]);
    h.state_mut().app.run("ui.dialog", json!({"name": "asianTypography"})).unwrap();
    steps(&mut h, 3);
    let s = shown(&mut h);
    assert_eq!((&s["asian"], &s["more"]), (&json!(true), &json!(true)), "{s}");
    assert!(h.state().app.dialog.is_none());
}

#[test]
fn a_list_item_and_text_in_a_table_show_what_the_page_has() {
    let mut h = with(&[plain()]);
    run(&mut h, "para.bullets", json!({}));
    open(&mut h);
    let s = shown(&mut h);
    let on_page = selected_on_page(&h.state().app.session)[0].clone();
    assert!(on_page.indent_left > 1.0 && on_page.indent_first < -1.0, "{on_page:?}");
    assert_eq!(s["first"], "Hanging");
    assert_ne!((&s["left"], &s["length"]), (&json!("0 cm"), &json!("0 cm")));
    let list = props(&h);
    write(&mut h, "before", "6");
    save(&mut h);
    assert_eq!(props(&h), [ParaProps { space_before: Some(6.0), ..list[0].clone() }], "its indents stay the list's");
}

#[test]
fn cancel_escape_the_cross_and_what_is_there_already_write_nothing() {
    let old = [ParaProps { indent_left: Some(36.0), space_before: Some(6.0), ..plain() }];
    let mut h = with(&old);
    let rev = h.state().app.session.rev();
    for way in ["cancel", "close", "escape", "same"] {
        open(&mut h);
        if way == "same" {
            for (field, other, own) in [("left", "3", "1.27"), ("before", "auto", "6 pt")] {
                write(&mut h, field, other);
                assert_eq!(shown(&mut h)["save"], true);
                write(&mut h, field, own);
            }
            pick(&mut h, "align", "Right");
            pick(&mut h, "align", "Left");
            let s = shown(&mut h);
            assert_eq!(s["save"], false, "{s}");
            keys(&mut h, Modifiers::NONE, Key::Enter);
            assert!(shown(&mut h).is_object(), "a grey Save does nothing");
            click_target(&mut h, "paragraph:cancel");
        } else {
            click_target(&mut h, "paragraph:contextualSpacing");
            assert_eq!(shown(&mut h)["save"], true);
            if way == "escape" { keys(&mut h, Modifiers::NONE, Key::Escape) } else { click_target(&mut h, &format!("paragraph:{way}")) }
        }
        steps(&mut h, 2);
        assert!(shown(&mut h).is_null(), "{way}");
        assert_eq!((props(&h).as_slice(), h.state().app.session.rev()), (&old[..], rev), "{way}");
        assert!(!h.state().app.session.can_undo(), "{way}: nothing to undo");
    }
}

#[test]
fn tab_stops_wait_for_what_is_unsaved() {
    let mut h = with(&[plain()]);
    open(&mut h);
    click_target(&mut h, "paragraph:contextualSpacing");
    click_target(&mut h, "paragraph:tabs");
    assert!(shown(&mut h).is_object() && h.state().app.dialog.is_none(), "grey");
    hover(&mut h, "paragraph:tabs");
    assert!(h.query_by_label("Save or cancel first").is_some(), "and it says why");
    click_target(&mut h, "paragraph:contextualSpacing");
    click_target(&mut h, "paragraph:tabs");
    assert!(shown(&mut h).is_null());
    assert!(matches!(h.state().app.dialog, Some(Dialog::Tabs { .. })));
    type_text(&mut h, "9");
    assert_eq!(body_text(&mut h).trim(), "Text", "the page doesn't take what is typed there");
}

/// The last digit and Enter can arrive in one frame, and what follows is for the page.
#[test]
fn a_number_enter_and_a_letter_in_one_frame() {
    let mut h = with(&[plain()]);
    open(&mut h);
    click_target(&mut h, "paragraph:before");
    keys(&mut h, Modifiers::COMMAND, Key::A);
    let key = |pressed| egui::Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    h.input_mut().events.extend([egui::Event::Text("3".into()), key(true), key(false)]);
    steps(&mut h, 3);
    assert!(shown(&mut h).is_null());
    assert_eq!((props(&h)[0].space_before, body_text(&mut h).trim()), (Some(3.0), "Text"));
    type_text(&mut h, "!");
    assert!(body_text(&mut h).contains('!'), "the page has the keyboard again");
}

#[test]
fn typing_without_a_field_stays_out_of_the_page() {
    let mut h = with(&[plain()]);
    open(&mut h);
    type_text(&mut h, "abc");
    keys(&mut h, Modifiers::NONE, Key::Backspace);
    keys(&mut h, Modifiers::COMMAND, Key::B);
    click_target(&mut h, "paragraph:cancel");
    steps(&mut h, 3);
    assert_eq!(body_text(&mut h).trim(), "Text");
    assert!(!h.state().app.session.can_undo());
}

#[test]
fn a_document_that_changed_underneath_asks_for_another_look() {
    let mut h = with(&[plain()]);
    open(&mut h);
    write(&mut h, "before", "6");
    // Somebody else's change arrives.
    h.state_mut().app.session.run("para.set", &json!({"props": {"keepNext": true}})).unwrap();
    click_target(&mut h, "paragraph:save");
    assert_eq!(shown(&mut h)["note"], "The document has changed. Look at the page, then choose again.");
    assert_eq!(props(&h)[0].space_before, None);
    write(&mut h, "before", "7");
    save(&mut h);
    assert_eq!((props(&h)[0].space_before, props(&h)[0].keep_next), (Some(7.0), Some(true)));
    // Another document: these choices were made for the one before.
    open(&mut h);
    h.state_mut().app.session.set_document(Document::from_text("Another"));
    steps(&mut h, 3);
    assert!(shown(&mut h).is_null());
}

#[test]
fn viewers_and_commenters_cannot_open_it() {
    for commenting in [false, true] {
        let mut h = with(&[plain()]);
        let view = &mut h.state_mut().app.session.view;
        *(if commenting { &mut view.commenting } else { &mut view.viewing }) = true;
        steps(&mut h, 2);
        click(&mut h, "Format");
        let grey = |n: egui_kittest::Node<'_>| n.accesskit_node().is_disabled();
        if !h.query_all(By::new().label_contains("Line and paragraph spacing")).any(grey) {
            click(&mut h, "Line and paragraph spacing");
            assert!(is_greyed(&h, "Paragraph…"));
        }
        // WordCraft's own way to it.
        h.state_mut().app.run("ui.dialog", json!({"name": "paragraph"})).ok();
        steps(&mut h, 3);
        assert!(shown(&mut h).is_null() && h.state().app.dialog.is_none());
    }
}

#[test]
fn a_low_window_keeps_its_buttons_and_stands_still() {
    let mut h = with(&[plain()]);
    h.set_size(egui::vec2(1200.0, 600.0));
    steps(&mut h, 4);
    h.state_mut().app.run("ui.dialog", json!({"name": "asianTypography"})).unwrap();
    let mut at = Vec::new();
    for _ in 0..12 {
        steps(&mut h, 1);
        at.extend(crate::shell::targets(&h.ctx).get("paragraph:save").and_then(|r| r[1].as_f64()));
    }
    // The first frame only measures the window, unseen.
    assert!(at.len() > 6 && at[1..].iter().all(|y| *y == at[1]), "{at:?}");
    for name in ["save", "cancel", "tabs"] {
        let at = crate::shell::targets(&h.ctx)[format!("paragraph:{name}").as_str()].clone();
        assert!(at[1].as_f64().unwrap() < 590.0, "{name}: {at}");
    }
    click_target(&mut h, "paragraph:contextualSpacing");
    save(&mut h);
    assert_eq!(props(&h)[0].contextual_spacing, Some(true));
}

#[test]
fn a_suggestion_can_be_taken_back() {
    let mut h = with(&[plain()]);
    h.state_mut().app.session.doc.settings.track_changes = true;
    open(&mut h);
    write(&mut h, "before", "6");
    save(&mut h);
    assert_eq!(props(&h)[0].space_before, Some(6.0));
    run(&mut h, "review.rejectAll", json!({}));
    assert_eq!(props(&h), [plain()]);
}
