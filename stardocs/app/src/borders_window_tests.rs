//! Card 624: the windows Borders and shading and Page border, driven as a person does: the menu,
//! clicks and keys.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};
use serde_json::{Value, json};
use wordcraft_doc::props::{BorderStyle, Borders, Rgb};
use wordcraft_doc::{Path, StoryRef};

use crate::shell_tests::{Win, body_text, click, click_target, keys, run, steps, type_text, window};

fn typed(text: &str) -> Harness<'static, Win> {
    let mut h = window(1400.0);
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            run(&mut h, "text.newParagraph", json!({}));
        }
        type_text(&mut h, line);
    }
    h
}

fn open(h: &mut Harness<'static, Win>) {
    click(h, "Format");
    click(h, "Borders and shading");
    assert!(shown(h).is_object(), "the window is open");
}

/// What the window shows, `null` when it is closed.
fn shown(h: &mut Harness<'static, Win>) -> Value {
    h.state_mut().state()["dialogs"]["borders"].clone()
}

fn borders(h: &Harness<'static, Win>, i: usize) -> Option<Borders> {
    let doc = &h.state().app.session.doc;
    doc.styles.resolve_para(&doc.para(StoryRef::Body, &Path::top(i)).unwrap().props).borders.filter(Borders::any_visible)
}

fn select(h: &mut Harness<'static, Win>, a: (u64, u64), b: (u64, u64)) {
    run(h, "select.range", json!({"anchor": {"block": a.0, "off": a.1}, "focus": {"block": b.0, "off": b.1}}));
}

#[test]
fn a_box_is_two_clicks_and_one_undo() {
    let mut h = typed("Boxed");
    open(&mut h);
    assert_eq!(shown(&mut h)["apply"], false, "nothing to save yet");
    click_target(&mut h, "borders:save");
    assert!(shown(&mut h).is_object(), "a greyed Save does nothing");
    click_target(&mut h, "borders:box");
    assert_eq!(borders(&h, 0), None, "only the preview changed");
    click_target(&mut h, "borders:save");
    assert!(shown(&mut h).is_null());
    assert!(borders(&h, 0).is_some_and(|b| b.top.is_some() && b.right.is_some()));
    run(&mut h, "edit.undo", json!({}));
    assert_eq!((borders(&h, 0), body_text(&mut h).trim()), (None, "Boxed"));
}

#[test]
fn keys_go_to_the_window_and_never_to_the_text() {
    let mut h = typed("Text");
    open(&mut h);
    type_text(&mut h, "x");
    keys(&mut h, Modifiers::NONE, Key::Backspace);
    keys(&mut h, Modifiers::CTRL, Key::B);
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert!(shown(&mut h).is_object(), "Enter with nothing to save");
    click_target(&mut h, "borders:box");
    // The click left the keyboard with the Box button: give it back.
    h.ctx.memory_mut(|m| m.stop_text_input());
    if let Some(id) = h.ctx.memory(|m| m.focused()) {
        h.ctx.memory_mut(|m| m.surrender_focus(id));
    }
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert!(shown(&mut h).is_null() && borders(&h, 0).is_some(), "Enter saves");
    assert_eq!(body_text(&mut h).trim(), "Text");
    type_text(&mut h, "!");
    assert_eq!(body_text(&mut h).trim(), "Text!", "the page has the keyboard again");
}

#[test]
fn escape_closes_a_list_first_and_then_the_window() {
    let mut h = typed("Text");
    open(&mut h);
    click_target(&mut h, "borders:box");
    click_target(&mut h, "borders:line");
    assert!(h.query(By::new().label("Dotted")).is_some(), "the list is open");
    keys(&mut h, Modifiers::NONE, Key::Escape);
    steps(&mut h, 2);
    assert!(h.query(By::new().label("Dotted")).is_none() && shown(&mut h).is_object());
    keys(&mut h, Modifiers::NONE, Key::Escape);
    steps(&mut h, 2);
    assert!(shown(&mut h).is_null());
    assert_eq!(borders(&h, 0), None);
}

#[test]
fn enter_in_an_open_list_does_not_save() {
    let mut h = typed("Text");
    open(&mut h);
    click_target(&mut h, "borders:box");
    click_target(&mut h, "borders:width");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert!(shown(&mut h).is_object());
    assert_eq!(borders(&h, 0), None);
}

#[test]
fn line_thickness_and_colours_reach_the_document() {
    let mut h = typed("Text");
    open(&mut h);
    click_target(&mut h, "borders:line");
    assert!(h.query(By::new().label("Dotted")).is_none(), "greyed without a border");
    click_target(&mut h, "borders:box");
    for (list, choice) in [("line", "Dotted"), ("width", "2.25"), ("colour", "Red"), ("background", "Pale yellow")] {
        click_target(&mut h, &format!("borders:{list}"));
        click_target(&mut h, &format!("borders:{list}:{choice}"));
    }
    click_target(&mut h, "borders:save");
    let b = borders(&h, 0).unwrap().left.unwrap();
    assert_eq!((b.style, b.width, b.color, b.space), (BorderStyle::Dotted, 2.25, Some(Rgb(255, 0, 0)), 4.0));
    let p = h.state().app.session.doc.para(StoryRef::Body, &Path::top(0)).unwrap().props.shading;
    assert_eq!(p, Some(Rgb(0xFF, 0xF2, 0xCC)));
}

/// The list was twice as wide as its colours and hung out of the window.
#[test]
fn the_colour_lists_are_as_wide_as_their_colours() {
    let mut h = typed("Text");
    open(&mut h);
    click_target(&mut h, "borders:box");
    for (list, first) in [("colour", "Automatic"), ("background", "None")] {
        click_target(&mut h, &format!("borders:{list}"));
        steps(&mut h, 2);
        let row = h.get(By::new().label("Custom colour")).rect();
        let (left, right) = (h.get(By::new().label("Black")).rect(), h.get(By::new().label("White")).rect());
        assert!(row.left() <= left.left() && row.right() >= right.right(), "{row:?} holds {left:?} to {right:?}");
        assert!(row.width() < right.right() - left.left() + 12.0, "{row:?} is not much wider");
        click_target(&mut h, &format!("borders:{list}:{first}"));
    }
}

#[test]
fn a_custom_colour_is_chosen_in_its_own_window() {
    let mut h = typed("Text");
    open(&mut h);
    click_target(&mut h, "borders:background");
    click_target(&mut h, "borders:background:custom");
    assert_eq!(shown(&mut h)["mixing"], true);
    keys(&mut h, Modifiers::NONE, Key::Escape);
    steps(&mut h, 2);
    let s = shown(&mut h);
    assert_eq!((&s["mixing"], &s["apply"]), (&json!(false), &json!(false)), "Escape closes only the colours");
    click_target(&mut h, "borders:background");
    click_target(&mut h, "borders:background:custom");
    click_target(&mut h, "borders:mix:choose");
    assert!(shown(&mut h)["background"].as_str().unwrap().contains("Rgb"), "{}", shown(&mut h));
}

#[test]
fn the_window_opens_on_the_box_and_on_the_last_choice() {
    let mut h = typed("One\nTwo\nThree\nFour");
    select(&mut h, (0, 0), (2, 5));
    open(&mut h);
    click_target(&mut h, "borders:box");
    click_target(&mut h, "borders:save");
    select(&mut h, (1, 1), (1, 1));
    open(&mut h);
    let s = shown(&mut h);
    assert_eq!((&s["parts"], &s["part"]), (&json!(["All 3 paragraphs", "This paragraph"]), &json!(0)));
    click_target(&mut h, "borders:part:1");
    click_target(&mut h, "borders:none");
    click_target(&mut h, "borders:save");
    assert_eq!([0, 1, 2].map(|i| borders(&h, i).is_some()), [true, false, true]);
    run(&mut h, "edit.undo", json!({}));
    select(&mut h, (1, 1), (1, 1));
    open(&mut h);
    assert_eq!(shown(&mut h)["part"], 1, "as it was last time");
}

/// The mouse button goes down on Save, someone else's change arrives, the button comes up.
#[test]
fn a_change_by_someone_else_waits_for_another_look() {
    let mut h = typed("One");
    open(&mut h);
    click_target(&mut h, "borders:box");
    let at = crate::shell::targets(&h.ctx)["borders:save"].clone();
    let at = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
    h.hover_at(at);
    h.drag_at(at);
    steps(&mut h, 2);
    h.state_mut().app.session.run("para.shading", &json!({ "color": "#FF0000" })).unwrap();
    h.drop_at(at);
    steps(&mut h, 3);
    assert!(shown(&mut h).is_object() && borders(&h, 0).is_none(), "not saved unseen");
    assert!(h.query(By::new().label_contains("The text has changed")).is_some());
    click_target(&mut h, "borders:save");
    let p = h.state().app.session.doc.para(StoryRef::Body, &Path::top(0)).unwrap().props.clone();
    assert!(p.shading.is_some() && p.borders.is_some(), "both changes are there");
}

/// Another document comes under the open window, its cursor in the same kind of empty line.
#[test]
fn another_document_closes_the_window() {
    for (page, key) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut h = typed("One\n");
        click(&mut h, "Format");
        click(&mut h, if page { "Page border" } else { "Borders and shading" });
        click_target(&mut h, "borders:box");
        let at = crate::shell::targets(&h.ctx)["borders:save"].clone();
        let at = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
        if !key {
            h.hover_at(at);
            h.drag_at(at);
            steps(&mut h, 2);
        }
        h.state_mut().app.session.set_document(wordcraft_doc::Document::from_text("\nSomebody else's text"));
        let before = h.state().app.session.doc.clone();
        // The click on Save, or the Enter that means Save, ends on the other document.
        if key {
            h.key_press(Key::Enter);
        } else {
            h.drop_at(at);
        }
        steps(&mut h, 3);
        assert!(shown(&mut h).is_null(), "closed (page border {page}, Enter {key})");
        let doc = &h.state().app.session.doc;
        assert_eq!(doc.plain_text(StoryRef::Body), before.plain_text(StoryRef::Body), "page border {page}, Enter {key}");
        assert!(borders(&h, 0).is_none() && borders(&h, 1).is_none());
        assert!(doc.sections().iter().all(|(_, s)| s.page_borders.is_none()));
    }
}

#[test]
fn a_box_round_all_the_words_inside_a_border_is_named_in_the_note() {
    let mut h = typed("Take this home");
    open(&mut h);
    click_target(&mut h, "borders:box");
    click_target(&mut h, "borders:save");
    select(&mut h, (0, 0), (0, 14));
    run(&mut h, "format.border", json!({}));
    open(&mut h);
    click_target(&mut h, "borders:colour");
    click_target(&mut h, "borders:colour:Red");
    assert_eq!(shown(&mut h)["note"], "The box around “Take this home” stays.");
    click_target(&mut h, "borders:note:action");
    click_target(&mut h, "borders:save");
    let words = |h: &Harness<'static, Win>| {
        h.state().app.session.doc.para(StoryRef::Body, &Path::top(0)).unwrap().run_ranges().any(|(_, c)| c.border.is_some())
    };
    assert!(borders(&h, 0).is_some() && !words(&h));
}

/// Five paragraphs, more than the preview draws, each with a box round all its words.
#[test]
fn a_side_keeps_every_box_round_words_and_counts_them() {
    let mut h = typed("One\nTwo\nThree\nFour\nFive");
    for (i, n) in (0..).zip([3, 3, 5, 4, 4]) {
        select(&mut h, (i, 0), (i, n));
        run(&mut h, "format.border", json!({}));
    }
    select(&mut h, (0, 0), (4, 4));
    open(&mut h);
    click_target(&mut h, "borders:top");
    assert_eq!(shown(&mut h)["note"], "5 boxes around words stay.");
    click_target(&mut h, "borders:top");
    click_target(&mut h, "borders:top");
    assert_eq!(shown(&mut h)["note"], "5 boxes around words stay.", "off and on again");
    click_target(&mut h, "borders:note:action");
    assert_eq!(shown(&mut h)["note"], "5 boxes around words will be removed.");
    click_target(&mut h, "borders:note:action");
    click_target(&mut h, "borders:save");
    for i in 0..5usize {
        assert_eq!(borders(&h, i).map(|b| [b.top, b.bottom, b.left, b.right].map(|b| b.is_some())), Some([true, false, false, false]));
        let doc = &h.state().app.session.doc;
        assert!(doc.para(StoryRef::Body, &Path::top(i)).unwrap().run_ranges().all(|(_, c)| c.border.is_some()));
    }
}

/// The paragraph's only side goes: the box round its words is what is left, and the note says so.
#[test]
fn the_note_stands_when_the_last_side_goes() {
    let mut h = typed("Take this home");
    select(&mut h, (0, 0), (0, 14));
    run(&mut h, "format.border", json!({}));
    run(&mut h, crate::borders::APPLY, json!({ "patch": { "sides": [true, null, null, null] } }));
    let words = |h: &Harness<'static, Win>| {
        h.state().app.session.doc.para(StoryRef::Body, &Path::top(0)).unwrap().run_ranges().all(|(_, c)| c.border.is_some())
    };
    assert!(borders(&h, 0).is_some_and(|b| b.top.is_some() && b.left.is_none()) && words(&h));
    open(&mut h);
    click_target(&mut h, "borders:top");
    assert_eq!(shown(&mut h)["note"], "The box around “Take this home” stays.");
    click_target(&mut h, "borders:note:action");
    assert_eq!(shown(&mut h)["note"], "The box around “Take this home” will be removed.");
    click_target(&mut h, "borders:note:action");
    click_target(&mut h, "borders:save");
    assert!(borders(&h, 0).is_none() && words(&h));
}

#[test]
fn a_styles_background_is_named_under_none() {
    let line = "This paragraph's style has a background. None makes it white.";
    for (style, words) in [(false, false), (true, false), (true, true)] {
        let mut h = typed("Some code");
        let doc = &mut h.state_mut().app.session.doc;
        std::sync::Arc::make_mut(&mut doc.styles).get_mut("Quote").unwrap().para.shading = Some(Rgb(230, 230, 230));
        doc.para_mut(StoryRef::Body, &Path::top(0)).unwrap().props.style = style.then(|| "Quote".into());
        select(&mut h, (0, 0), (0, if words { 4 } else { 0 }));
        open(&mut h);
        assert_eq!(h.query(By::new().label(line)).is_some(), style && !words, "style {style}, words {words}");
    }
}

/// A style's colour behind the words can't be taken off here, so Remove all doesn't offer it.
#[test]
fn remove_all_is_not_offered_for_what_a_style_shades() {
    let mut h = typed("Some code");
    let doc = &mut h.state_mut().app.session.doc;
    std::sync::Arc::make_mut(&mut doc.styles).get_mut("Quote").unwrap().chr.shading = Some(Rgb(230, 230, 230));
    doc.para_mut(StoryRef::Body, &Path::top(0)).unwrap().props.style = Some("Quote".into());
    select(&mut h, (0, 0), (0, 4));
    open(&mut h);
    assert!(h.query(By::new().label("Remove all")).is_none());
}

#[test]
fn a_box_round_words_can_be_taken_off_in_the_note() {
    let mut h = typed("Here is a boxed word");
    select(&mut h, (0, 10), (0, 15));
    run(&mut h, "format.border", json!({}));
    select(&mut h, (0, 1), (0, 1));
    open(&mut h);
    click_target(&mut h, "borders:box");
    assert_eq!(shown(&mut h)["note"], "The box around “boxed” stays.");
    click_target(&mut h, "borders:note:action");
    assert_eq!(shown(&mut h)["note"], "The box around “boxed” will be removed.");
    click_target(&mut h, "borders:save");
    let doc = &h.state().app.session.doc;
    assert!(doc.para(StoryRef::Body, &Path::top(0)).unwrap().run_ranges().all(|(_, c)| c.border.is_none()));
}

#[test]
fn remove_all_shows_only_when_there_is_something() {
    let mut h = typed("One");
    open(&mut h);
    assert!(h.query(By::new().label("Remove all")).is_none());
    click_target(&mut h, "borders:box");
    click_target(&mut h, "borders:remove-all");
    assert_eq!(shown(&mut h)["apply"], false, "back to what is there");
}

#[test]
fn wordcrafts_own_window_never_opens() {
    for (id, params, page) in
        [("ui.dialog", json!({ "name": "borders" }), false), ("para.borders", json!({}), false), ("design.pageBorders", json!({}), true)]
    {
        let mut h = typed("One");
        let _ = h.state_mut().app.run(id, params);
        steps(&mut h, 3);
        assert!(h.state().app.dialog.is_none(), "{id}");
        assert_eq!(shown(&mut h)["page"], page, "{id}");
    }
}

#[test]
fn a_viewer_has_the_menu_greyed() {
    let mut h = typed("One");
    run(&mut h, "view.viewing", json!({ "value": true }));
    for id in ["stardocs.borders", "stardocs.pageBorder"] {
        assert!(crate::shell::greyed(&h.state().app, id), "{id}");
    }
}

#[test]
fn the_page_border_goes_to_this_section_or_all() {
    let mut h = typed("One");
    run(&mut h, "layout.break", json!({ "kind": "nextPage" }));
    type_text(&mut h, "Two");
    let boxes = |h: &Harness<'static, Win>| h.state().app.session.doc.sections().iter().map(|(_, s)| s.page_borders.is_some()).collect::<Vec<_>>();
    click(&mut h, "Format");
    click(&mut h, "Page border");
    let s = shown(&mut h);
    assert_eq!((&s["parts"], &s["part"]), (&json!(["Whole document", "This section, page 2"]), &json!(0)));
    click_target(&mut h, "borders:part:1");
    click_target(&mut h, "borders:box");
    click_target(&mut h, "borders:save");
    assert_eq!(boxes(&h), [false, true]);
    click(&mut h, "Format");
    click(&mut h, "Page border");
    assert_eq!(shown(&mut h)["part"], 1, "the sections differ: all of them must be asked for");
}

/// 1280 x 800 is the smallest window we draw for: all of it must be on the screen.
#[test]
fn the_window_fits_a_small_screen() {
    let mut h = typed("One\nTwo\nThree\nFour");
    select(&mut h, (0, 0), (2, 5));
    run(&mut h, crate::borders::APPLY, json!({ "patch": { "all": true } }));
    select(&mut h, (1, 1), (1, 1));
    // The line about a style's background is there too.
    let styles = &mut h.state_mut().app.session.doc.styles;
    std::sync::Arc::make_mut(styles).get_mut("Normal").unwrap().para.shading = Some(Rgb(230, 230, 230));
    h.set_size(egui::vec2(1280.0, 640.0));
    steps(&mut h, 3);
    open(&mut h);
    assert!(crate::shell::targets(&h.ctx).get("borders:style-background").is_some());
    steps(&mut h, 4);
    let at = crate::shell::targets(&h.ctx);
    let y = at["borders:save"][1].as_f64().unwrap();
    assert!((0.0..=640.0 - 16.0).contains(&y), "Save is at {y}");
}
