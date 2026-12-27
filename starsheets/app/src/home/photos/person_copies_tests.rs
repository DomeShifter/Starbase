//! Card 654: each photo once on the Faces tab, on the whole page. The person has six pictures of one face
//! each; `a`, `b` and `c` are copies of one photo, so the tab shows four faces. The server puts the tile of
//! copies last.

use super::*;

const SIX: [Pic; 6] = [("a", &[11]), ("b", &[12]), ("c", &[13]), ("d", &[14]), ("e", &[15]), ("f", &[16])];

/// The Faces tab of [`SIX`].
fn copies() -> (Rc<World>, Driver) {
    let (w, mut d) = page_same("p1", SIX.to_vec(), Vec::new(), vec![vec![11, 12, 13]]);
    press(&mut d, "tab:Faces 4");
    d.frames(4);
    (w, d)
}

fn answers(w: &World, act: &str, changed: usize) {
    w.server.on(Method::Post, &format!("api/photos/people/p1/{act}"), json!({"id": "p1", "changed": changed}));
}

fn right_click(d: &mut Driver, name: &str) {
    let c = house::targets(&d.h.ctx)[name].clone();
    let at = egui::pos2(c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32);
    d.h.event(egui::Event::PointerMoved(at));
    d.h.step();
    for pressed in [true, false] {
        d.h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
        d.h.step();
    }
    d.frames(3);
}

#[test]
fn each_photo_is_there_once_with_the_number_of_its_copies() {
    let (w, mut d) = copies();
    assert_eq!(counts(&d), (6, 4));
    says(&d, "4 different faces in 6 files");
    assert!(on_screen(&d, "face:3") && !on_screen(&d, "face:4"));
    assert!(on_screen(&d, "people:face-copies:3") && !on_screen(&d, "people:face-copies:0"), "only the one with copies has the mark");
    assert!(w.server.requests().iter().filter(|r| r.url.contains("people/p1")).all(|r| r.url.contains("copies=1")), "the page asks for tiles");
    hover(&mut d, "people:face-copies:3");
    assert!(painted(&d, "3 copies"));
}

#[test]
fn the_mark_lists_the_files_and_open_opens_that_one() {
    let (_, mut d) = copies();
    press(&mut d, "people:face-copies:3");
    says(&d, "3 copies of this photo");
    says(&d, "What you decide about this face counts for all of them.");
    for (i, n) in ["a.jpg", "b.jpg", "c.jpg"].iter().enumerate() {
        assert!(on_screen(&d, &format!("people:copy:{i}")));
        says(&d, n);
    }
    assert!(!on_screen(&d, "people:copy:3"));
    assert!(painted(&d, "ada › Trips") && painted(&d, "9 B"));
    assert!(d.home().photos.viewer.is_none() && picked_faces(&d).is_empty(), "the mark opens no picture and ticks nothing");
    press(&mut d, "people:copy-open:1");
    assert_eq!(d.home().photos.viewer.as_ref().map(|v| v.index()), Some(1), "b.jpg");
    assert!(d.home().photos.alb.ppl.copies.is_none());
}

#[test]
fn escape_and_close_end_only_the_window() {
    let (_, mut d) = copies();
    press(&mut d, "people:face-select:0");
    let open = |d: &Driver| d.home().photos.alb.ppl.copies.is_some();
    for way in ["escape", "close"] {
        press(&mut d, "people:face-copies:3");
        assert!(open(&d), "also while choosing");
        assert_eq!(picked_faces(&d).len(), 1);
        if way == "escape" {
            d.key(egui::Key::Escape)
        } else {
            press(&mut d, "people:copies-close")
        }
        d.frames(3);
        assert!(!open(&d), "{way}");
        assert_eq!(picked_faces(&d).len(), 1, "{way}: what was ticked stays");
    }
    d.key(egui::Key::Escape);
    d.frames(3);
    assert!(picked_faces(&d).is_empty());
}

#[test]
fn escape_in_the_window_stays_on_the_faces_to_check() {
    let (w, mut d) = copies();
    w.to_check.set(4);
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    d.home_mut().photos.people_changed(&ctx, &store, Some("p1".into()));
    d.frames(4);
    press(&mut d, "people:to-check");
    d.frames(4);
    press(&mut d, "people:face-copies:3");
    d.key(egui::Key::Escape);
    d.frames(3);
    assert!(d.home().photos.alb.ppl.copies.is_none() && d.home().photos.alb.ppl.pages.check);
}

/// A tick on and off, then `button`: `act` for exactly the copies.
fn a_tick_is_for_all_copies(button: &str, act: &str, words: &str) {
    let (w, mut d) = copies();
    answers(&w, act, 3);
    press(&mut d, "people:face-select:3");
    assert_eq!(picked_faces(&d), [11, 12, 13]);
    says(&d, "1 face selected (3 copies)");
    press(&mut d, "people:face-select:3");
    assert!(picked_faces(&d).is_empty(), "off again, all of them");
    press(&mut d, "people:face-select:3");
    if act == "confirm" {
        press(&mut d, button)
    } else {
        more(&mut d, button)
    }
    d.frames(4);
    assert_eq!(fixed(&w, act), [json!([11, 12, 13])]);
    assert!(painted(&d, words));
}

#[test]
fn a_tick_and_yes_are_for_all_copies() {
    a_tick_is_for_all_copies("people:confirm-selected", "confirm", "Confirmed 1 face (3 copies) as Ann.");
}

#[test]
fn a_tick_and_not_a_face_are_for_all_copies() {
    a_tick_is_for_all_copies("people:notface-selected", "notface", "Marked 1 face (3 copies) as not a face.");
}

#[test]
fn a_tick_and_hide_are_for_all_copies() {
    a_tick_is_for_all_copies("people:hide-selected", "ignore", "Hid 1 face (3 copies).");
}

#[test]
fn not_ann_asks_about_all_copies_and_undo_brings_them_back_in_one() {
    let (w, mut d) = copies();
    answers(&w, "remove", 3);
    w.server.on(Method::Post, "api/photos/people/undo", json!({"back": 3, "left": 0, "yes": 0}));
    press(&mut d, "people:face-select:3");
    press(&mut d, "people:remove-selected");
    says(&d, "Take 1 face out of Ann's page?");
    says(&d, "This counts for all 3 copies of the photo.");
    says(&d, "Remove 1 face");
    // Before the server answered, the numbers follow: one face less.
    w.hold.set(true);
    press(&mut d, "people:remove-yes");
    assert_eq!(fixed(&w, "remove"), [json!([11, 12, 13])]);
    assert_eq!(counts(&d).1, 3);
    assert!(painted(&d, "Removed 1 face (3 copies) from Ann."));
    let sent = body(&w.server.sent(Method::Post, "api/photos/people/p1/remove")[0])["send"].clone();
    d.click("Undo");
    d.frames(4);
    let undo = w.server.sent(Method::Post, "api/photos/people/undo");
    assert_eq!(undo.iter().map(|r| body(r)["sends"].clone()).collect::<Vec<_>>(), [json!([sent])]);
}

fn a_right_click_is_about_all_copies(at: &str) {
    let (w, mut d) = copies();
    answers(&w, "notface", 3);
    right_click(&mut d, at);
    assert!(d.home().photos.alb.ppl.copies.is_none(), "the menu, not the window");
    press(&mut d, "people:ctx-notface");
    assert_eq!(fixed(&w, "notface"), [json!([11, 12, 13])]);
}

#[test]
fn a_right_click_on_the_face_is_about_all_copies() {
    a_right_click_is_about_all_copies("face:3");
}

#[test]
fn a_right_click_on_the_mark_is_about_all_copies() {
    a_right_click_is_about_all_copies("people:face-copies:3");
}

#[test]
fn a_part_the_server_left_alone_is_counted_in_faces() {
    let (w, mut d) = copies();
    w.server.on(Method::Post, "api/photos/people/p1/confirm", json!({"id": "p1", "changed": 2, "left": 1}));
    press(&mut d, "people:face-select:3");
    press(&mut d, "people:confirm-selected");
    d.frames(4);
    assert!(painted(&d, "Confirmed 2 faces as Ann. 1 had changed meanwhile and was left alone."));
}

#[test]
fn a_copy_that_joins_after_the_tick_is_not_answered() {
    let (w, mut d) = copies();
    answers(&w, "confirm", 3);
    press(&mut d, "people:face-select:3");
    // `d` turns out to be a copy as well, and the page is read again.
    *w.same.borrow_mut() = vec![vec![11, 12, 13, 14]];
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    d.home_mut().photos.people_changed(&ctx, &store, Some("p1".into()));
    d.frames(6);
    assert_eq!(counts(&d).1, 3);
    says(&d, "1 face selected (3 copies)");
    press(&mut d, "people:confirm-selected");
    assert_eq!(fixed(&w, "confirm"), [json!([11, 12, 13])]);
}

#[test]
fn the_window_follows_the_page_and_never_goes_along_to_bobs() {
    let (w, mut d) = page_same("p1", SIX.to_vec(), BOB.to_vec(), vec![vec![11, 12, 13]]);
    press(&mut d, "tab:Faces 4");
    d.frames(4);
    press(&mut d, "people:face-copies:3");
    // One copy went to the bin elsewhere.
    w.binned.borrow_mut().insert("b".into());
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    d.home_mut().photos.people_changed(&ctx, &store, Some("p1".into()));
    d.frames(6);
    says(&d, "2 copies of this photo");
    d.home_mut().photos.people_open(&ctx, &store, bobs_card());
    assert!(d.home().photos.alb.ppl.copies.is_none(), "at once, before Bob's page has come");
    d.frames(6);
    assert!(d.home().photos.alb.ppl.copies.is_none());
}

#[test]
fn a_person_without_copies_looks_as_before() {
    let (_, mut d) = page_of("p1");
    press(&mut d, "tab:Faces 5");
    d.frames(4);
    says(&d, "5 faces in 4 pictures");
    assert!((0..5).all(|i| on_screen(&d, &format!("face:{i}")) && !on_screen(&d, &format!("people:face-copies:{i}"))));
    press(&mut d, "people:face-select:0");
    says(&d, "1 face selected");
}
