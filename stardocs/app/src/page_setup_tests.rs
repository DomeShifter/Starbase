//! Card 630: the window Page setup, driven as a person does: the menu, clicks and keys.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, reason = "tests")]

use std::io::Read;

use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT, Queryable};
use serde_json::{Value, json};
use wordcraft_doc::section::{PageVAlign, SectionProps};
use wordcraft_doc::{Document, Path, StoryRef};
use wordcraft_engine::io;
use wordcraft_geom::Region;

use crate::shell_tests::{Win, body_text, click, click_target, keys, run, steps, type_text, window};

const CM: f32 = 72.0 / 2.54;
const REPORT: &[u8] = include_bytes!("testdata/word-sections.docx");

/// A window with `doc` in it, British.
fn with(doc: Document) -> Harness<'static, Win> {
    let mut h = window(1400.0);
    h.state_mut().app.session.system_region = Region::from_tag("en-GB");
    h.state_mut().app.session.set_document(doc);
    steps(&mut h, 4);
    h
}

fn lines(text: &str) -> Harness<'static, Win> {
    let mut doc = Document::from_text(text);
    (doc.last_section.page_w, doc.last_section.page_h) = (595.28, 841.89);
    set_margins(&mut doc.last_section, 2.0 * CM);
    with(doc)
}

/// A Word file with an upright, a wide and an upright part, each with settings of its own.
fn report() -> Harness<'static, Win> {
    with(io::open_bytes("report.docx", REPORT).unwrap())
}

fn set_margins(x: &mut SectionProps, m: f32) {
    (x.margin_top, x.margin_bottom, x.margin_left, x.margin_right) = (m, m, m, m);
}

fn open(h: &mut Harness<'static, Win>) {
    click(h, "File");
    click(h, "Page setup");
    assert!(shown(h).is_object(), "the window is open");
}

/// What the window shows, `null` when it is closed.
fn shown(h: &mut Harness<'static, Win>) -> Value {
    h.state_mut().state()["dialogs"]["pageSetup"].clone()
}

fn pick(h: &mut Harness<'static, Win>, list: &str, choice: &str) {
    click_target(h, &format!("page:{list}"));
    click_target(h, &format!("page:{list}:{choice}"));
}

fn write(h: &mut Harness<'static, Win>, field: &str, text: &str) {
    click_target(h, &format!("page:{field}"));
    keys(h, Modifiers::COMMAND, Key::A);
    type_text(h, text);
}

fn sections(h: &Harness<'static, Win>) -> Vec<SectionProps> {
    h.state().app.session.doc.sections().into_iter().map(|(_, x)| x.clone()).collect()
}

fn select(h: &mut Harness<'static, Win>, a: (u64, u64), b: (u64, u64)) {
    run(h, "select.range", json!({"anchor": {"block": a.0, "off": a.1}, "focus": {"block": b.0, "off": b.1}}));
}

fn undo_depth(h: &Harness<'static, Win>) -> bool {
    h.state().app.session.can_undo()
}

/// The `w:sectPr` elements of the document as it would be saved.
fn saved(doc: &Document) -> Vec<String> {
    let file = io::save_bytes("report.docx", doc).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();
    let mut xml = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    xml.split("<w:sectPr").skip(1).map(|s| s.split("</w:sectPr>").next().unwrap().to_string()).collect()
}

#[test]
fn everything_selected_and_one_margin_changed_keeps_the_wide_pages_wide() {
    let mut h = report();
    run(&mut h, "select.all", json!({}));
    let before = sections(&h);
    open(&mut h);
    assert_eq!(shown(&mut h)["to"], "Whole");
    pick(&mut h, "margins", "Custom");
    write(&mut h, "Left", "4");
    click_target(&mut h, "page:save");
    assert!(shown(&mut h).is_null(), "{}", shown(&mut h));
    let after = sections(&h);
    assert_eq!(after.len(), 3);
    for (old, new) in before.iter().zip(&after) {
        assert!((new.margin_left - 4.0 * CM).abs() < 0.01, "{} was {}", new.margin_left, old.margin_left);
        assert_eq!((new.page_w, new.page_h, new.landscape), (old.page_w, old.page_h, old.landscape));
        assert_eq!((new.margin_top, new.margin_bottom, new.margin_right), (old.margin_top, old.margin_bottom, old.margin_right));
        assert_eq!(
            (&new.headers, &new.footers, new.title_page, new.page_num_start),
            (&old.headers, &old.footers, old.title_page, old.page_num_start)
        );
    }
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(sections(&h), before, "one Undo takes all of it back");
}

#[test]
fn a_word_file_comes_back_the_same_but_for_what_was_touched() {
    let mut h = report();
    let before = saved(&h.state().app.session.doc);
    assert_eq!(before.len(), 3);
    assert!(before[1].contains("landscape") && before[0].contains("titlePg"), "{before:?}");
    open(&mut h);
    pick(&mut h, "margins", "Custom");
    write(&mut h, "Bottom", "3");
    click_target(&mut h, "page:save");
    let file = io::save_bytes("report.docx", &h.state().app.session.doc).unwrap();
    let after = saved(&io::open_bytes("report.docx", &file).unwrap());
    // 3 cm is 1701 twentieths of a point; everything else, attribute by attribute, is as it was.
    let bottom = |s: &str| {
        let (a, rest) = s.split_once("w:bottom=\"").unwrap();
        let (value, b) = rest.split_once('"').unwrap();
        (format!("{a}{b}"), value.to_string())
    };
    for (old, new) in before.iter().zip(&after) {
        assert_eq!(bottom(new).1, "1701");
        assert_ne!(bottom(old).1, "1701");
        assert_eq!(bottom(old).0, bottom(new).0);
    }
}

#[test]
fn values_that_differ_say_mixed_and_stay() {
    let mut h = report();
    let before = sections(&h);
    open(&mut h);
    let s = shown(&mut h);
    assert_eq!((&s["wide"], &s["left"], &s["valign"], &s["pages"]), (&Value::Null, &Value::Null, &Value::Null, &json!(2)));
    assert!(s["paper"].is_array(), "one paper, also when a page lies on its side");
    assert_eq!(s["note"], "Where pages differ, they keep their own settings.");
    assert_eq!(s["save"], false);
    pick(&mut h, "paper", "A5");
    assert_eq!(shown(&mut h)["wide"], Value::Null);
    click_target(&mut h, "page:save");
    let after = sections(&h);
    for (old, new) in before.iter().zip(&after) {
        assert_eq!((new.page_w > new.page_h, new.landscape), (old.page_w > old.page_h, old.landscape));
        assert!((new.page_w.min(new.page_h) - 419.53).abs() < 0.1);
        assert_eq!((new.margin_top, new.margin_left, new.valign), (old.margin_top, old.margin_left, old.valign));
        assert_eq!((&new.headers, new.page_num_start, new.title_page), (&old.headers, old.page_num_start, old.title_page));
    }
}

#[test]
fn cancel_escape_and_a_save_without_a_change_write_nothing() {
    let mut h = report();
    let (before, rev) = (sections(&h), h.state().app.session.rev());
    for way in ["cancel", "escape", "save"] {
        open(&mut h);
        if way == "save" {
            // The choice that is there already, in a file where most choices are mixed.
            pick(&mut h, "paper", "A4");
            click_target(&mut h, "page:save");
            keys(&mut h, Modifiers::NONE, Key::Enter);
            assert!(shown(&mut h).is_object(), "a grey Save does nothing");
            click_target(&mut h, "page:cancel");
        } else {
            click_target(&mut h, "page:landscape");
            pick(&mut h, "margins", "Narrow");
            if way == "cancel" { click_target(&mut h, "page:cancel") } else { keys(&mut h, Modifiers::NONE, Key::Escape) }
        }
        steps(&mut h, 2);
        assert!(shown(&mut h).is_null(), "{way}");
        assert_eq!((sections(&h), h.state().app.session.rev()), (before.clone(), rev), "{way}");
        assert!(!undo_depth(&h), "{way}: nothing to undo");
    }
}

#[test]
fn only_one_choice_is_plain_words_with_a_hint() {
    let mut h = lines("One\nTwo\nThree");
    open(&mut h);
    let targets = crate::shell::targets(&h.ctx);
    assert!(targets.get("page:to:hint").is_some() && targets.get("page:to").is_none());
    assert_eq!(shown(&mut h)["choices"], json!(["Whole document"]));
}

#[test]
fn selected_text_gets_pages_of_its_own_and_one_undo_takes_them_back() {
    let mut h = lines("One\nTwo\nThree\nFour");
    let before = h.state().app.session.doc.clone();
    select(&mut h, (1, 1), (2, 2));
    let chosen = h.state().app.session.sel.clone();
    open(&mut h);
    pick(&mut h, "to", "Selected");
    click_target(&mut h, "page:landscape");
    assert_eq!(shown(&mut h)["note"], "Whole paragraphs move to pages of their own.");
    click_target(&mut h, "page:save");
    let wide: Vec<bool> = sections(&h).iter().map(|x| x.page_w > x.page_h).collect();
    assert_eq!(wide, [false, true, false]);
    assert_eq!(h.state().app.session.sel, chosen, "the selection stays");
    assert_eq!(h.state().app.session.doc.body.len(), 4, "no paragraph added");
    run(&mut h, "edit.undo", json!({}));
    assert_eq!((h.state().app.session.doc.sections().len(), &h.state().app.session.doc.body), (1, &before.body));
    assert!(!undo_depth(&h));
}

#[test]
fn a_table_goes_on_a_page_of_its_own() {
    let mut h = lines("Before\n\nAfter");
    select(&mut h, (1, 0), (1, 0));
    run(&mut h, "insert.table", json!({"rows": 2, "cols": 2}));
    open(&mut h);
    assert_eq!(shown(&mut h)["choices"], json!(["Whole document", "This table only"]));
    pick(&mut h, "to", "Table");
    click_target(&mut h, "page:landscape");
    assert_eq!(shown(&mut h)["note"], "The table moves to a page of its own.");
    click_target(&mut h, "page:save");
    let wide: Vec<bool> = sections(&h).iter().map(|x| x.page_w > x.page_h).collect();
    assert_eq!(wide, [false, true, false]);
}

#[test]
fn only_the_pages_with_the_cursor() {
    let mut h = report();
    select(&mut h, (2, 0), (2, 0));
    let before = sections(&h);
    open(&mut h);
    assert_eq!(shown(&mut h)["choices"], json!(["Whole document", "Only page 2"]));
    pick(&mut h, "to", "Pages");
    assert_eq!(shown(&mut h)["wide"], true, "now it shows those pages");
    pick(&mut h, "margins", "Narrow");
    click_target(&mut h, "page:save");
    let after = sections(&h);
    assert_eq!((&after[0], &after[2]), (&before[0], &before[2]));
    assert_eq!((after[1].margin_left, after[1].margin_top, after[1].page_w), (36.0, 36.0, before[1].page_w));
}

#[test]
fn it_says_which_pages_change_that_were_set_differently() {
    let mut h = report();
    open(&mut h);
    click_target(&mut h, "page:portrait");
    assert_eq!(shown(&mut h)["note"], "This also changes 1 page that is set differently.");
    click_target(&mut h, "page:cancel");
    open(&mut h);
    click_target(&mut h, "page:landscape");
    assert_ne!(shown(&mut h)["note"], "This also changes 1 page that is set differently.", "the wide page stays as it is");
}

#[test]
fn enter_saves_what_was_just_typed_and_never_a_wrong_number() {
    let mut h = lines("Text");
    open(&mut h);
    pick(&mut h, "margins", "Custom");
    write(&mut h, "Top", "x");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(shown(&mut h)["note"], "Type a size between 0 and 55.8 cm.");
    write(&mut h, "Top", "1 in");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert!(shown(&mut h).is_null());
    let x = sections(&h).remove(0);
    assert_eq!(x.margin_top, 72.0, "inches can be typed where centimetres are shown");
    assert!((x.margin_left - 2.0 * CM).abs() < 0.01);
    assert_eq!(body_text(&mut h).trim(), "Text", "no key reached the text");
    type_text(&mut h, "!");
    assert!(body_text(&mut h).contains('!'), "the page has the keyboard again");
}

/// Middle where the text is in the middle already is no choice, so it can't move the others' text either.
#[test]
fn choosing_what_is_there_touches_no_other_pages() {
    let mut h = report();
    select(&mut h, (2, 0), (2, 0));
    open(&mut h);
    pick(&mut h, "to", "Pages");
    pick(&mut h, "place", "Middle");
    pick(&mut h, "to", "Whole");
    let s = shown(&mut h);
    assert_eq!((&s["save"], &s["valign"]), (&json!(false), &Value::Null), "{s}");
}

#[test]
fn a_wrong_number_beside_a_good_change_keeps_save_grey() {
    let mut h = lines("Text");
    let before = sections(&h);
    open(&mut h);
    pick(&mut h, "margins", "Custom");
    write(&mut h, "Top", "x");
    click_target(&mut h, "page:landscape");
    let s = shown(&mut h);
    assert_eq!((&s["wide"], &s["save"], &s["note"]), (&json!(true), &json!(false), &json!("Type a size between 0 and 55.8 cm.")));
    click_target(&mut h, "page:save");
    assert!(shown(&mut h).is_object());
    assert_eq!(sections(&h), before);
}

/// The last letter and Enter can arrive in one frame.
#[test]
fn a_number_and_enter_in_one_frame() {
    let mut h = lines("Text");
    open(&mut h);
    pick(&mut h, "margins", "Custom");
    click_target(&mut h, "page:Top");
    keys(&mut h, Modifiers::COMMAND, Key::A);
    let key = |pressed| egui::Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    h.input_mut().events.extend([egui::Event::Text("4".into()), key(true), key(false)]);
    steps(&mut h, 3);
    assert!(shown(&mut h).is_null());
    assert!((sections(&h)[0].margin_top - 4.0 * CM).abs() < 0.01);
}

/// A list took all the width there was and hung out of the window.
#[test]
fn a_list_is_as_wide_as_its_field() {
    let mut h = lines("Text");
    open(&mut h);
    click_target(&mut h, "page:more");
    for (field, name, row) in [("paper", "Paper: ", "Envelope DL"), ("margins", "Margins: ", "Narrow"), ("place", "Text on the page: ", "Middle")] {
        click_target(&mut h, &format!("page:{field}"));
        let over = h.get(By::new().label_contains(name)).rect();
        let under = h.get(By::new().label_contains(row)).rect();
        assert!(under.width() <= over.width() && under.width() > over.width() - 20.0, "{field}: {under:?} under {over:?}");
        keys(&mut h, Modifiers::NONE, Key::Escape);
        steps(&mut h, 2);
    }
}

#[test]
fn enter_and_escape_in_an_open_list_are_the_lists() {
    let mut h = lines("Text");
    let before = sections(&h);
    open(&mut h);
    click_target(&mut h, "page:landscape");
    click_target(&mut h, "page:paper");
    assert!(h.query(By::new().label_contains("Envelope DL")).is_some(), "the list is open");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert!(shown(&mut h).is_object());
    assert_eq!(sections(&h), before);
    if h.query(By::new().label_contains("Envelope DL")).is_none() {
        click_target(&mut h, "page:paper");
    }
    keys(&mut h, Modifiers::NONE, Key::Escape);
    steps(&mut h, 2);
    assert!(shown(&mut h).is_object() && h.query(By::new().label_contains("Envelope DL")).is_none());
    keys(&mut h, Modifiers::NONE, Key::Escape);
    steps(&mut h, 2);
    assert!(shown(&mut h).is_null());
}

#[test]
fn a_size_of_ones_own_turns_with_the_page() {
    let mut h = lines("Text");
    open(&mut h);
    pick(&mut h, "paper", "custom");
    write(&mut h, "Width", "10");
    write(&mut h, "Height", "18");
    assert_eq!(shown(&mut h)["wide"], false);
    click_target(&mut h, "page:landscape");
    click_target(&mut h, "page:save");
    let x = sections(&h).remove(0);
    assert!((x.page_w - 18.0 * CM).abs() < 0.1 && (x.page_h - 10.0 * CM).abs() < 0.1 && x.landscape, "{} {}", x.page_w, x.page_h);
}

#[test]
fn margins_too_large_for_one_of_the_pages_are_refused() {
    let mut h = report();
    let before = sections(&h);
    open(&mut h);
    pick(&mut h, "margins", "Custom");
    // Fits the upright pages and not the wide one.
    write(&mut h, "Top", "18");
    let s = shown(&mut h);
    assert_eq!((&s["note"], &s["save"]), (&json!("The margins are too large for this page."), &json!(false)));
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert!(shown(&mut h).is_object());
    assert_eq!(sections(&h), before);
}

#[test]
fn a_document_that_changed_underneath_asks_for_another_look() {
    let mut h = report();
    open(&mut h);
    pick(&mut h, "margins", "Narrow");
    // Somebody else's change arrives.
    h.state_mut().app.session.run("layout.applyPage", &json!({"target": {"section": 0}, "patch": {"paper": [300, 500]}})).unwrap();
    click_target(&mut h, "page:save");
    let s = shown(&mut h);
    assert_eq!(s["note"], "The document has changed. Look at the page, then choose again.");
    assert_ne!(sections(&h)[0].margin_left, 36.0);
    // Another look: any choice, and Save works again.
    pick(&mut h, "margins", "Narrow");
    click_target(&mut h, "page:save");
    assert!(shown(&mut h).is_null());
    assert_eq!(sections(&h)[0].margin_left, 36.0);
}

/// The change arrives in the very frame of the last digit and Enter: nobody has seen it yet.
#[test]
fn a_change_underneath_in_the_frame_of_enter_waits_too() {
    let mut h = report();
    open(&mut h);
    pick(&mut h, "margins", "Custom");
    click_target(&mut h, "page:Top");
    keys(&mut h, Modifiers::COMMAND, Key::A);
    h.state_mut().app.session.run("layout.applyPage", &json!({"target": {"section": 0}, "patch": {"paper": [300, 500]}})).unwrap();
    let before = sections(&h);
    let key = |pressed| egui::Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    h.input_mut().events.extend([egui::Event::Text("4".into()), key(true), key(false)]);
    steps(&mut h, 3);
    assert!(shown(&mut h).is_object());
    assert_eq!(sections(&h), before);
}

#[test]
fn another_document_closes_the_window() {
    let mut h = report();
    open(&mut h);
    click_target(&mut h, "page:landscape");
    h.state_mut().app.session.set_document(Document::from_text("Another"));
    steps(&mut h, 3);
    assert!(shown(&mut h).is_null());
    assert!(!sections(&h)[0].landscape);
}

#[test]
fn suggesting_says_it_is_no_suggestion_and_makes_none() {
    let mut h = lines("Text");
    h.state_mut().app.session.doc.settings.track_changes = true;
    open(&mut h);
    click_target(&mut h, "page:landscape");
    assert_eq!(shown(&mut h)["note"], "This is not a suggestion. It changes the document at once.");
    click_target(&mut h, "page:save");
    let x = sections(&h).remove(0);
    assert!(x.landscape && x.fmt_change.is_none());
    run(&mut h, "review.rejectAll", json!({}));
    assert!(sections(&h)[0].landscape);
}

#[test]
fn viewers_and_commenters_cannot_open_it() {
    for commenting in [false, true] {
        let mut h = lines("Text");
        if commenting {
            h.state_mut().app.session.view.commenting = true
        } else {
            h.state_mut().app.session.view.viewing = true
        }
        steps(&mut h, 2);
        click(&mut h, "File");
        assert!(h.query_all(By::new().label("Page setup")).any(|n| n.accesskit_node().is_disabled()), "the row is grey");
        click(&mut h, "Page setup");
        assert!(shown(&mut h).is_null());
        // WordCraft's own way to it.
        h.state_mut().app.run("ui.dialog", json!({"name": "pageSetup"})).ok();
        steps(&mut h, 3);
        assert!(shown(&mut h).is_null() && h.state().app.dialog.is_none());
    }
}

#[test]
fn wordcrafts_own_window_is_ours() {
    let mut h = lines("Text");
    h.state_mut().app.run("ui.dialog", json!({"name": "pageSetup"})).unwrap();
    steps(&mut h, 3);
    assert!(shown(&mut h).is_object() && h.state().app.dialog.is_none());
}

#[test]
fn more_is_open_when_the_file_uses_it() {
    let mut h = lines("Text");
    open(&mut h);
    assert_eq!(shown(&mut h)["more"], false);
    click_target(&mut h, "page:more");
    click_target(&mut h, "page:mirror");
    pick(&mut h, "place", "Middle");
    assert!(crate::shell::targets(&h.ctx).get("page:Gutter").is_none(), "no room for binding in this file");
    click_target(&mut h, "page:save");
    assert!(h.state().app.session.doc.settings.mirror_margins);
    assert_eq!(sections(&h)[0].valign, PageVAlign::Center);
    open(&mut h);
    assert_eq!(shown(&mut h)["more"], true);
    run(&mut h, "edit.undo", json!({}));
    assert!(!h.state().app.session.doc.settings.mirror_margins, "both in one Undo");
    assert_eq!(sections(&h)[0].valign, PageVAlign::Top);
}

/// The first click lands on what the pointer is on: nothing moves after the window is seen.
#[test]
fn the_window_stands_still_from_the_first_time_it_is_seen() {
    for mut h in [report(), lines("Text")] {
        click(&mut h, "File");
        h.get(By::new().label("Page setup")).click();
        let mut at = Vec::new();
        for _ in 0..12 {
            steps(&mut h, 1);
            let all = crate::shell::targets(&h.ctx);
            if let Some(y) = all.get("page:save").and_then(|r| r[1].as_f64()) {
                at.push((y, all["page:portrait"][1].as_f64().unwrap()));
            }
        }
        // The first frame only measures the window, unseen.
        assert!(at.len() > 6 && at[1..].iter().all(|y| *y == at[1]), "{at:?}");
    }
}

#[test]
fn a_low_window_keeps_both_buttons() {
    for width in [1200.0, 1280.0] {
        let mut h = report();
        h.set_size(egui::vec2(width, 500.0));
        steps(&mut h, 4);
        open(&mut h);
        click_target(&mut h, "page:margins");
        click_target(&mut h, "page:margins:Custom");
        steps(&mut h, 4);
        let all = crate::shell::targets(&h.ctx);
        for name in ["page:cancel", "page:save"] {
            let y = all[name][1].as_f64().unwrap();
            assert!((100.0..=500.0 - 18.0 - 24.0).contains(&y), "{name} at {y}, {width} wide");
        }
        click_target(&mut h, "page:cancel");
        assert!(shown(&mut h).is_null());
    }
}

// ----- Units and paper -----

#[test]
fn paper_and_units_follow_the_accounts_english() {
    let set = |browser: &str, account: &str| {
        let mut r = Region::from_tag(browser);
        crate::account_region::set(&mut r, account);
        (r.paper().0, r.units().suffix(), r.decimal())
    };
    assert_eq!(set("en-US", "en-GB"), ("A4", " cm", '.'));
    assert_eq!(set("", "en-GB"), ("A4", " cm", '.'));
    assert_eq!(set("en-GB", "en-US"), ("Letter", "\"", '.'));
    assert_eq!(set("en-ZA", "en-GB"), ("A4", " cm", ','), "its comma stays");
    assert_eq!(set("de-DE", "en-US"), ("A4", " cm", ','), "a German browser is as it was");
}

/// The account's answer comes late: "1.00" typed in inches must not become centimetres.
#[test]
fn an_answer_that_arrives_late_waits_for_the_window() {
    let mut h = window(1400.0);
    open(&mut h);
    pick(&mut h, "margins", "Custom");
    click_target(&mut h, "page:Left");
    h.state_mut().shell.region.want("en-GB");
    steps(&mut h, 3);
    write(&mut h, "Left", "1.5");
    click_target(&mut h, "page:save");
    assert_eq!(sections(&h)[0].margin_left, 108.0);
    steps(&mut h, 2);
    assert_eq!(h.state().app.session.units().suffix(), " cm", "after the window");
}

#[test]
fn the_persons_own_region_wins() {
    let mut h = window(1400.0);
    h.state_mut().app.session.prefs.region = Some("en-US".into());
    h.state_mut().shell.region.want("en-GB");
    steps(&mut h, 2);
    assert_eq!(h.state().app.session.units().suffix(), "\"");
}

#[test]
fn a_new_page_has_2_cm_on_a4_and_an_inch_on_letter() {
    for (tag, margin) in [("en-GB", 2.0 * CM), ("en-US", 72.0)] {
        let mut doc = wordcraft_engine::blank_document(&Region::from_tag(tag));
        crate::shell::docs_look(&mut doc);
        assert_eq!((doc.last_section.margin_left, doc.last_section.margin_top), (margin, margin), "{tag}");
    }
}

/// A header's own window choice: the pages it is on, never a selection.
#[test]
fn in_a_header_there_is_no_selected_text() {
    let mut h = report();
    run(&mut h, "insert.header", json!({}));
    assert_ne!(h.state().app.session.sel.focus.story, StoryRef::Body);
    open(&mut h);
    let choices = shown(&mut h)["choices"].clone();
    assert_eq!(choices.as_array().unwrap().len(), 2, "{choices}");
    assert!(h.state().app.session.doc.para(StoryRef::Body, &Path::top(0)).is_some());
}

/// The ready margins go from small to large, by names of our own.
#[test]
fn the_widest_ready_margin_is_called_wide() {
    let mut h = lines("Text");
    open(&mut h);
    pick(&mut h, "margins", "Wide");
    click_target(&mut h, "page:save");
    assert!((sections(&h)[0].margin_top - 72.0).abs() < 0.01);
}
