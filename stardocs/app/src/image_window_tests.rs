//! Card 631: the window Image options, driven as a person does: the menu, clicks and keys.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, reason = "tests")]

use std::sync::Arc;

use egui::{Key, Modifiers};
use egui_kittest::Harness;
use serde_json::{Value, json};
use wordcraft_doc::para::{InlineObject, Wrap};
use wordcraft_engine::cmd::objects::{moves_with_text, selected};
use wordcraft_geom::{Region, Spin};

use crate::shell_tests::{
    PNG, Win, click_containing, click_target, close_menus, is_greyed, keys, menu, remember_toolbar, run, steps, type_text, window,
};

const CM: f32 = 72.0 / 2.54;
/// How many bytes an object takes in its paragraph's text.
const OBJ: usize = 3;
const SUGGESTING: &str = "This is not a suggestion. It changes the document at once.";
const CHANGED: &str = "The document has changed. Look at the page, then choose again.";

/// British; the caret is in an empty document.
fn empty() -> Harness<'static, Win> {
    let mut h = window(1400.0);
    h.state_mut().app.session.system_region = Region::from_tag("en-GB");
    steps(&mut h, 2);
    h
}

/// Inserts something at the caret and selects it.
fn insert(h: &mut Harness<'static, Win>, id: &str, p: Value) {
    run(h, id, p);
    if selected(&h.state().app.session).is_none() {
        let sel = &mut h.state_mut().app.session.sel;
        sel.anchor.off = sel.focus.off - OBJ;
    }
    assert!(selected(&h.state().app.session).is_some(), "selected");
    remember_toolbar(h);
}

/// The caret after what is selected.
fn past(h: &mut Harness<'static, Win>) {
    let sel = &mut h.state_mut().app.session.sel;
    sel.anchor = sel.focus.clone();
    steps(h, 2);
}

/// A selected image of 100 × 50 points; its own size is 3 × 1.5.
fn one() -> Harness<'static, Win> {
    let mut h = empty();
    insert(&mut h, "insert.picture", json!({"data": PNG, "width": 100}));
    h
}

/// The same after `change`, as from a file.
fn from_file(change: impl Fn(&mut InlineObject)) -> Harness<'static, Win> {
    let mut h = one();
    let sel = h.state().app.session.sel.clone();
    let mut doc = h.state().app.session.doc.clone();
    doc.objects_mut(&|_| true, &mut |o| change(o));
    h.state_mut().app.session.set_document(doc);
    h.state_mut().app.session.sel = sel;
    steps(&mut h, 2);
    assert!(selected(&h.state().app.session).is_some());
    remember_toolbar(&mut h);
    h
}

fn open(h: &mut Harness<'static, Win>) {
    menu(h, &["Format", "Image", "Image options"]);
    assert!(shown(h).is_object(), "the window is open");
}

/// What the window shows, `null` when it is closed.
fn shown(h: &mut Harness<'static, Win>) -> Value {
    h.state_mut().state()["dialogs"]["image"].clone()
}

fn pick(h: &mut Harness<'static, Win>, choice: &str) {
    click_target(h, "image:wrap");
    click_target(h, &format!("image:wrap:{choice}"));
}

fn write(h: &mut Harness<'static, Win>, field: &str, text: &str) {
    click_target(h, &format!("image:{field}"));
    keys(h, Modifiers::COMMAND, Key::A);
    type_text(h, text);
}

fn save(h: &mut Harness<'static, Win>) {
    click_target(h, "image:save");
    steps(h, 2);
    let s = shown(h);
    assert!(s.is_null(), "{s}");
}

fn image(h: &Harness<'static, Win>) -> InlineObject {
    selected(&h.state().app.session).expect("the image is selected").1
}

fn size(o: &InlineObject) -> (f32, f32) {
    o.frame().map(|(w, h, _)| (w, h)).unwrap()
}

fn float(o: &InlineObject) -> wordcraft_doc::para::Float {
    o.frame().unwrap().2.clone()
}

fn is_near(a: (f32, f32), b: (f32, f32)) {
    assert!((a.0 - b.0).abs() < 0.1 && (a.1 - b.1).abs() < 0.1, "{a:?} is not {b:?}");
}

fn steps_back(h: &Harness<'static, Win>) -> usize {
    h.state().app.session.undo_depth()
}

#[test]
fn image_window_saves_all_in_one_step() {
    let mut h = one();
    let (before, depth) = (h.state().app.session.doc.clone(), steps_back(&h));
    open(&mut h);
    assert!(h.state().app.dialog.is_none(), "WordCraft's own is never there");
    let s = shown(&mut h);
    assert_eq!((&s["width"], &s["height"], &s["keep"]), (&json!("3.53 cm"), &json!("1.76 cm"), &json!(true)), "{s}");
    assert_eq!((&s["wrap"], &s["alt"], &s["more"], &s["save"]), (&json!("Inline"), &json!(""), &json!(false), &json!(false)), "{s}");
    // The width has the keyboard, its number selected.
    type_text(&mut h, "5");
    assert_eq!(shown(&mut h)["height"], "2.5 cm");
    pick(&mut h, "Square");
    write(&mut h, "alt", "Dós cafés");
    click_target(&mut h, "image:more");
    write(&mut h, "rotation", "30");
    click_target(&mut h, "image:flipH");
    click_target(&mut h, "image:withText");
    assert_eq!(h.state().app.session.doc, before, "nothing before Save");
    save(&mut h);
    let o = image(&h);
    let f = float(&o);
    is_near(size(&o), (5.0 * CM, 2.5 * CM));
    assert_eq!((f.wrap, o.alt_text(), f.spin(), moves_with_text(&f)), (Wrap::Square, "Dós cafés", Spin::new(330.0, true, false), false));
    assert_eq!(steps_back(&h), depth + 1);
    let after = h.state().app.session.doc.clone();
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(h.state().app.session.doc, before, "one Undo takes all back");
    run(&mut h, "edit.redo", json!({}));
    assert_eq!(h.state().app.session.doc, after);
}

#[test]
fn image_window_left_changes_nothing() {
    for way in ["cancel", "close", "escape"] {
        let mut h = one();
        let (before, depth) = (h.state().app.session.doc.clone(), steps_back(&h));
        open(&mut h);
        write(&mut h, "width", "5");
        match way {
            "escape" => keys(&mut h, Modifiers::NONE, Key::Escape),
            _ => click_target(&mut h, &format!("image:{way}")),
        }
        steps(&mut h, 2);
        assert!(shown(&mut h).is_null(), "{way}");
        assert!(h.state().app.session.doc == before && steps_back(&h) == depth, "{way}");
    }
}

/// What can't be done as a whole isn't done at all.
#[test]
fn image_options_that_fail_change_nothing() {
    let mut h = one();
    let before = h.state().app.session.doc.clone();
    let (depth, sel) = (steps_back(&h), h.state().app.session.sel.clone());
    let all = json!({"size": {"width": 30, "height": 30, "lockAspect": false}, "wrap": {"wrap": "square"}, "alt": {}});
    assert!(h.state_mut().app.run("picture.options", all).is_err());
    let s = &h.state().app.session;
    assert!(s.doc == before && s.undo_depth() == depth && s.sel == sel);
    // Nor in another document, another state of it, or at another place.
    let (id, rev) = (s.document_id(), s.rev());
    for p in [json!({"document": id + 1}), json!({"revision": rev + 1}), json!({"at": {"block": 0, "off": 99}})] {
        let mut all = json!({"size": {"width": 30, "height": 30, "lockAspect": false}});
        all.as_object_mut().unwrap().extend(p.as_object().unwrap().clone());
        assert!(h.state_mut().app.run("picture.options", all).is_err(), "{p}");
    }
    assert!(h.state().app.session.doc == before);
}

#[test]
fn image_window_keeps_the_proportions() {
    let mut h = one();
    open(&mut h);
    write(&mut h, "height", "3");
    assert_eq!(shown(&mut h)["width"], "6 cm");
    click_target(&mut h, "image:keep");
    write(&mut h, "width", "4");
    assert_eq!(shown(&mut h)["height"], "3 cm", "alone now");
    // From here on the new proportions are kept.
    click_target(&mut h, "image:keep");
    write(&mut h, "width", "8");
    assert_eq!(shown(&mut h)["height"], "6 cm");
    save(&mut h);
    is_near(size(&image(&h)), (8.0 * CM, 6.0 * CM));
}

/// The original size is that of the part that isn't cropped, and the crop stays.
#[test]
fn image_window_gives_the_original_size_of_what_shows() {
    let mut h = one();
    run(&mut h, "picture.crop", json!({"left": 0.5, "width": 50, "height": 100}));
    open(&mut h);
    write(&mut h, "width", "7");
    click_target(&mut h, "image:original");
    let s = shown(&mut h);
    assert_eq!((&s["width"], &s["height"], &s["save"]), (&json!("0.05 cm"), &json!("0.05 cm"), &json!(true)), "{s}");
    save(&mut h);
    let o = image(&h);
    is_near(size(&o), (1.5, 1.5));
    let InlineObject::Image { crop, .. } = o else { panic!() };
    assert_eq!(crop[0], 0.5);
}

/// An image on its side is as wide as one sees it.
#[test]
fn image_window_shows_a_turned_image_as_it_is_seen() {
    let mut h = one();
    run(&mut h, "arrange.rotate", json!({"direction": "right"}));
    open(&mut h);
    let s = shown(&mut h);
    assert_eq!((&s["width"], &s["height"], &s["more"], &s["rotation"]), (&json!("1.76 cm"), &json!("3.53 cm"), &json!(true), &json!("90°")), "{s}");
    write(&mut h, "width", "3");
    assert_eq!(shown(&mut h)["height"], "6 cm");
    save(&mut h);
    is_near(size(&image(&h)), (6.0 * CM, 3.0 * CM));
    assert_eq!(float(&image(&h)).spin(), Spin::new(90.0, false, false));
}

/// A flip in the window is the same as one in the menu, on a turned image too.
#[test]
fn image_window_flips_as_the_menu_does() {
    for (field, direction) in [("flipH", "flipHorizontal"), ("flipV", "flipVertical")] {
        let turned = || from_file(|o| o.float_mut().unwrap().set_spin(Spin::new(30.0, false, false)));
        let mut by_menu = turned();
        run(&mut by_menu, "arrange.rotate", json!({"direction": direction}));
        let mut h = turned();
        open(&mut h);
        click_target(&mut h, &format!("image:{field}"));
        save(&mut h);
        let (a, b) = (float(&image(&h)).spin(), float(&image(&by_menu)).spin());
        assert!((a.deg - b.deg).abs() < 0.01 && (a.flip_h, a.flip_v) == (b.flip_h, b.flip_v), "{a:?} is not {b:?}");
    }
}

#[test]
fn image_window_leaves_a_wrapping_it_has_no_name_for() {
    for wrap in [Wrap::Tight, Wrap::Through] {
        let mut h = from_file(|o| o.float_mut().unwrap().wrap = wrap);
        open(&mut h);
        assert_eq!(shown(&mut h)["wrap"], "Square");
        write(&mut h, "alt", "A cup");
        save(&mut h);
        assert_eq!((float(&image(&h)).wrap, image(&h).alt_text()), (wrap, "A cup"));
    }
}

#[test]
fn image_window_save_waits_for_a_change_that_can_be_read() {
    let mut h = one();
    let (before, depth) = (h.state().app.session.doc.clone(), steps_back(&h));
    open(&mut h);
    // With nothing changed, Enter does nothing.
    keys(&mut h, Modifiers::NONE, Key::Enter);
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert!(shown(&mut h).is_object());
    for words in ["", "wide", "0", "200"] {
        write(&mut h, "width", words);
        if words.is_empty() {
            keys(&mut h, Modifiers::NONE, Key::Backspace);
        }
        let s = shown(&mut h);
        assert_eq!((&s["width"], &s["save"]), (&json!(words), &json!(false)), "{s}");
        assert_eq!(s["note"], "Type a width between 0.04 cm and 141.11 cm.");
    }
    // A width that is fine, but the height would be too small.
    write(&mut h, "width", "0.05");
    let s = shown(&mut h);
    assert!(s["save"] == false && s["note"].as_str().unwrap().contains("height"), "{s}");
    for words in ["3.53", "3.53 cm", "35.3 mm"] {
        write(&mut h, "width", words);
        let s = shown(&mut h);
        assert_eq!((&s["save"], &s["note"]), (&json!(false), &Value::Null), "changed back: {s}");
    }
    click_target(&mut h, "image:more");
    write(&mut h, "rotation", "turned");
    assert_eq!((&shown(&mut h)["save"], &shown(&mut h)["note"]), (&json!(false), &json!("Type a rotation between -360° and 360°.")));
    write(&mut h, "rotation", "360");
    assert_eq!((&shown(&mut h)["save"], &shown(&mut h)["note"]), (&json!(false), &Value::Null));
    write(&mut h, "rotation", "-90");
    assert_eq!(shown(&mut h)["save"], true);
    click_target(&mut h, "image:cancel");
    assert!(h.state().app.session.doc == before && steps_back(&h) == depth);
}

#[test]
fn image_window_changes_the_chosen_one_of_two_alike() {
    for chosen in [0, 1] {
        let mut h = one();
        past(&mut h);
        insert(&mut h, "insert.picture", json!({"data": PNG, "width": 100}));
        let sel = &mut h.state_mut().app.session.sel;
        (sel.anchor.off, sel.focus.off) = (chosen * OBJ, (chosen + 1) * OBJ);
        steps(&mut h, 2);
        open(&mut h);
        write(&mut h, "alt", "This one");
        save(&mut h);
        let doc = &h.state().app.session.doc;
        let p = doc.para_at(&h.state().app.session.sel.anchor).unwrap();
        let said: Vec<&str> = p.objects.iter().map(InlineObject::alt_text).collect();
        assert_eq!(said, if chosen == 0 { ["This one", ""] } else { ["", "This one"] });
    }
}

#[test]
fn image_window_says_when_the_image_changed() {
    let mut h = one();
    run(&mut h, "picture.size", json!({"width": 200}));
    open(&mut h);
    write(&mut h, "alt", "Large");
    h.state_mut().app.run("edit.undo", json!({})).unwrap();
    steps(&mut h, 2);
    let s = shown(&mut h);
    assert_eq!((&s["width"], &s["alt"], &s["note"], &s["save"]), (&json!("3.53 cm"), &json!(""), &json!(CHANGED), &json!(false)), "{s}");
    write(&mut h, "alt", "Small");
    save(&mut h);
    is_near(size(&image(&h)), (100.0, 50.0));
    // The image itself goes.
    open(&mut h);
    h.state_mut().app.run("text.delete", json!({})).unwrap();
    steps(&mut h, 2);
    assert!(shown(&mut h).is_null());
    let said = starbase_design::ui::message_bar::current(&h.ctx).expect("the page says why");
    assert_eq!(said.text, CHANGED);
}

/// Sizes outside what can be typed are no fault of the person who writes a description.
#[test]
fn image_window_takes_a_description_for_any_size() {
    for (w, tall) in [(100.0, 0.25), (9000.0, 5000.0)] {
        let mut h = from_file(|o| o.set_size(w, tall));
        open(&mut h);
        assert_eq!((&shown(&mut h)["note"], &shown(&mut h)["save"]), (&Value::Null, &json!(false)));
        write(&mut h, "alt", "A line");
        save(&mut h);
        assert_eq!((size(&image(&h)), image(&h).alt_text()), ((w, tall), "A line"));
    }
}

/// An image that can't be read has no original size; the rest works.
#[test]
fn image_window_opens_for_a_broken_image() {
    let mut h = one();
    let sel = h.state().app.session.sel.clone();
    let mut doc = h.state().app.session.doc.clone();
    for bytes in doc.media.values_mut() {
        *bytes = Arc::new(b"no image".to_vec());
    }
    h.state_mut().app.session.set_document(doc);
    h.state_mut().app.session.sel = sel;
    remember_toolbar(&mut h);
    open(&mut h);
    assert_eq!(shown(&mut h)["original"], Value::Null);
    write(&mut h, "width", "5");
    save(&mut h);
    is_near(size(&image(&h)), (5.0 * CM, 2.5 * CM));
}

#[test]
fn image_window_is_for_one_image() {
    let mut h = one();
    past(&mut h);
    insert(&mut h, "insert.picture", json!({"data": PNG, "width": 100}));
    run(&mut h, "select.objects", json!({"index": 0}));
    run(&mut h, "select.addObject", json!({"index": 1}));
    remember_toolbar(&mut h);
    menu(&mut h, &["Format", "Image"]);
    assert!(is_greyed(&h, "Image options"), "only the first would change");
    close_menus(&mut h);
    h.state_mut().app.run("picture.size", json!({})).ok();
    steps(&mut h, 2);
    assert!(shown(&mut h).is_null());
}

#[test]
fn image_window_closes_when_the_document_is_only_for_viewing() {
    let mut h = one();
    open(&mut h);
    h.state_mut().app.session.view.viewing = true;
    steps(&mut h, 2);
    assert!(shown(&mut h).is_null());
}

#[test]
fn image_window_works_in_a_cell_and_a_header() {
    for (place, p) in [("insert.table", json!({"rows": 2, "cols": 2})), ("insert.editHeader", json!({}))] {
        let mut h = empty();
        run(&mut h, place, p);
        insert(&mut h, "insert.picture", json!({"data": PNG, "width": 100}));
        let at = h.state().app.session.sel.clone();
        open(&mut h);
        write(&mut h, "width", "2");
        keys(&mut h, Modifiers::NONE, Key::Enter);
        steps(&mut h, 2);
        assert!(shown(&mut h).is_null(), "{place}");
        is_near(size(&image(&h)), (2.0 * CM, CM));
        assert_eq!(h.state().app.session.sel, at);
    }
}

#[test]
fn a_shape_keeps_the_window_it_has() {
    let mut h = empty();
    insert(&mut h, "insert.shape", json!({"kind": "ellipse", "width": 80, "height": 40}));
    menu(&mut h, &["Format", "Image", "Image options"]);
    assert!(shown(&mut h).is_null());
    assert_eq!(h.state().app.dialog.as_ref().map(|d| d.name()), Some("pictureSize"));
}

#[test]
fn image_window_says_that_it_is_no_suggestion() {
    let mut h = one();
    h.state_mut().app.session.doc.settings.track_changes = true;
    open(&mut h);
    assert_eq!(shown(&mut h)["note"], SUGGESTING);
    write(&mut h, "width", "5");
    save(&mut h);
    is_near(size(&image(&h)), (5.0 * CM, 2.5 * CM));
}

/// The image is still chosen, and the page has the keyboard: Delete takes the image out.
#[test]
fn after_the_image_window_the_page_has_the_keyboard() {
    for end in [Key::Enter, Key::Escape] {
        let mut h = one();
        open(&mut h);
        type_text(&mut h, "5");
        keys(&mut h, Modifiers::NONE, end);
        steps(&mut h, 3);
        assert!(shown(&mut h).is_null());
        image(&h);
        keys(&mut h, Modifiers::NONE, Key::Delete);
        steps(&mut h, 2);
        let s = &h.state().app.session;
        assert!(s.doc.para_at(&s.sel.focus).unwrap().objects.is_empty(), "{end:?}");
    }
}

/// Enter saves from the description too; line breaks that are pasted become spaces.
#[test]
fn a_description_is_one_line() {
    let mut h = one();
    open(&mut h);
    click_target(&mut h, "image:alt");
    h.input_mut().events.push(egui::Event::Paste("A cup\nof tea".into()));
    steps(&mut h, 3);
    assert_eq!(shown(&mut h)["alt"], "A cup of tea");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    steps(&mut h, 2);
    assert!(shown(&mut h).is_null());
    assert_eq!(image(&h).alt_text(), "A cup of tea");
    // Only decoration: the words stay for when it isn't any more.
    open(&mut h);
    click_target(&mut h, "image:more");
    click_target(&mut h, "image:decorative");
    save(&mut h);
    assert!(image(&h).is_decorative() && image(&h).alt_text() == "A cup of tea");
    open(&mut h);
    let s = shown(&mut h);
    assert_eq!((&s["more"], &s["decorative"]), (&json!(true), &json!(true)), "{s}");
    click_target(&mut h, "image:decorative");
    write(&mut h, "alt", &"a".repeat(10_001));
    let s = shown(&mut h);
    assert_eq!((&s["note"], &s["save"]), (&json!("Type at most 10,000 characters."), &json!(false)));
}

#[test]
fn image_options_open_from_the_right_click_and_the_toolbar() {
    let mut h = one();
    h.state_mut().app.canvas.context_menu_from_keys = true;
    steps(&mut h, 3);
    // The toolbar's button has the same name: the entry is the one that isn't there.
    crate::shell_tests::entry(&h, "Image options").click();
    steps(&mut h, 3);
    assert!(shown(&mut h).is_object() && h.state().app.dialog.is_none());
    click_target(&mut h, "image:cancel");
    click_containing(&mut h, "Image options");
    assert!(shown(&mut h).is_object() && h.state().app.dialog.is_none());
}

/// A click on the toolbar gives the page the keyboard, and the window opens in that same frame: the width has the
/// keyboard all the same, and Tab goes on from there.
#[test]
fn image_options_from_the_toolbar_have_the_keyboard() {
    for round in 0..2 {
        let mut h = one();
        crate::shell_tests::click_target(&mut h, "toolbar:picture.size");
        // The button's own hint comes meanwhile.
        steps(&mut h, 20 * round);
        assert!(shown(&mut h).is_object());
        type_text(&mut h, "5");
        assert_eq!(shown(&mut h)["width"], "5", "round {round}");
        keys(&mut h, Modifiers::NONE, Key::Tab);
        keys(&mut h, Modifiers::COMMAND, Key::A);
        type_text(&mut h, "3");
        assert_eq!(shown(&mut h)["height"], "3", "round {round}");
    }
}

/// Title and buttons stay in a low window, and nothing moves while it opens.
#[test]
fn image_window_fits_a_low_screen_and_stands_still() {
    let mut h = one();
    h.set_size(egui::vec2(1200.0, 600.0));
    steps(&mut h, 4);
    remember_toolbar(&mut h);
    h.state_mut().app.run("picture.size", json!({})).unwrap();
    let mut at = Vec::new();
    for _ in 0..12 {
        steps(&mut h, 1);
        let all = crate::shell::targets(&h.ctx);
        if all.get("image:save").is_some() {
            at.push(["save", "window", "width", "height", "keep", "original", "wrap", "alt", "more"].map(|n| (n, all[format!("image:{n}")].clone())));
        }
    }
    // The first frame only measures the window, unseen.
    assert!(at.len() > 6 && at[1..].iter().all(|y| *y == at[1]), "{:?}", &at[..3]);
    h.set_size(egui::vec2(1200.0, 800.0));
    steps(&mut h, 4);
    let right_end = |h: &Harness<'static, Win>| crate::shell::targets(&h.ctx)["image:keep"][0].clone();
    let closed = right_end(&h);
    click_target(&mut h, "image:more");
    steps(&mut h, 4);
    assert_eq!(right_end(&h), closed, "a scroll bar at 800 high");
    h.set_size(egui::vec2(1200.0, 600.0));
    steps(&mut h, 4);
    let all = crate::shell::targets(&h.ctx);
    for name in ["image:save", "image:cancel", "image:close"] {
        let y = all[name][1].as_f64().unwrap();
        assert!((10.0..590.0).contains(&y), "{name} at {y}");
    }
}

/// Repeat does all of it again on another image.
#[test]
fn image_options_can_be_repeated() {
    let mut h = one();
    past(&mut h);
    insert(&mut h, "insert.picture", json!({"data": PNG, "width": 100}));
    open(&mut h);
    write(&mut h, "width", "5");
    write(&mut h, "alt", "Both");
    save(&mut h);
    run(&mut h, "select.objects", json!({"index": 0}));
    run(&mut h, "edit.repeat", json!({}));
    let o = image(&h);
    is_near(size(&o), (5.0 * CM, 2.5 * CM));
    assert_eq!(o.alt_text(), "Both");
}

/// Reset takes the crop off and leaves what shows as large as it was: nothing gets squeezed.
#[test]
fn reset_image_keeps_the_proportions() {
    for float in [false, true] {
        let mut h = one();
        if float {
            run(&mut h, "arrange.wrap", json!({"wrap": "square"}));
        }
        run(&mut h, "picture.crop", json!({"left": 0.25, "right": 0.25, "width": 50, "height": 50}));
        let (before, depth) = (h.state().app.session.doc.clone(), steps_back(&h));
        remember_toolbar(&mut h);
        menu(&mut h, &["Format", "Image", "Reset image"]);
        let o = image(&h);
        is_near(size(&o), (100.0, 50.0));
        let InlineObject::Image { crop, .. } = &o else { panic!() };
        assert_eq!(*crop, [0.0; 4]);
        assert_eq!(steps_back(&h), depth + 1);
        run(&mut h, "edit.undo", json!({}));
        assert_eq!(h.state().app.session.doc, before, "one step");
        // Without a crop the size is the person's own and stays.
        run(&mut h, "picture.crop", json!({"width": 80, "height": 20}));
        run(&mut h, "picture.reset", json!({}));
        is_near(size(&image(&h)), (80.0, 20.0));
    }
}
