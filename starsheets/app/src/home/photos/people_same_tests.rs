//! Card 650: "Is this Sam?" about more faces than the card shows is answered in a window with
//! every face, batch by batch. The whole home screen against a fake server; the faces are drawn
//! here (no real pictures).

use std::cell::Cell;
use std::rc::Rc;

use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::Tab;
use crate::home::Home;
use crate::home::driver::{Driver, FakeServer, Reply, real_fonts};
use crate::house;
use crate::store::{Backend, Method};

/// A made-up portrait: a plain background, hair, a face, eyes and a mouth, in colours by `n`.
fn portrait(n: u32, w: u32, h: u32) -> Vec<u8> {
    let pick = |k: u32, list: &[[u8; 3]]| list[((n * 7 + k * 5) as usize) % list.len()];
    let back = pick(1, &[[118, 150, 171], [165, 180, 140], [196, 170, 140], [140, 132, 168], [120, 165, 155], [180, 140, 140]]);
    let skin = pick(2, &[[241, 205, 175], [224, 178, 140], [188, 136, 98], [141, 96, 66]]);
    let hair = pick(3, &[[60, 42, 32], [30, 28, 30], [150, 104, 58], [120, 118, 118], [110, 52, 30]]);
    let shirt = pick(4, &[[60, 90, 130], [150, 70, 60], [80, 110, 80], [90, 90, 100]]);
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        let (u, v) = ((x as f32 / w as f32 - 0.5) * w as f32 / h as f32, y as f32 / h as f32 - 0.5);
        let oval = |cx: f32, cy: f32, rx: f32, ry: f32| ((u - cx) / rx).powi(2) + ((v - cy) / ry).powi(2) < 1.0;
        let wide = 0.24 + (n % 3) as f32 * 0.015;
        image::Rgb(if oval(-0.09, -0.02, 0.022, 0.03) || oval(0.09, -0.02, 0.022, 0.03) {
            [35, 30, 30]
        } else if oval(0.0, 0.15, 0.08, 0.02 + (n % 4) as f32 * 0.008) {
            [150, 70, 70]
        } else if oval(0.0, 0.03, wide, 0.3) && !(v < -0.17 + (n % 3) as f32 * 0.03) {
            skin
        } else if oval(0.0, -0.05, wide + 0.05, 0.33 + (n % 2) as f32 * 0.05) {
            hair
        } else if oval(0.0, 0.62, 0.42, 0.28) {
            shirt
        } else {
            back
        })
    });
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// Face `n`, in its own picture.
fn face(n: u32) -> Value {
    json!({"face": n, "id": format!("{n:016x}"), "v": "1", "box": [0.38, 0.28, 0.24, 0.46], "grp": 1000})
}

const LAST: u32 = 900;

/// People with a question about `n` faces (1000…) and Sam's own (900…).
fn server(n: u32) -> Rc<FakeServer> {
    let s = FakeServer::new();
    s.on(Method::Get, "api/photos", json!({"enabled": true, "photos": [], "waiting": 0, "months": []}));
    s.on(Method::Get, "api/photos/albums", json!({"albums": []}));
    let more: Vec<Value> = (1001..1000 + n.min(3)).map(face).collect();
    let sam = json!({"id": "p1", "name": "Sam", "count": 214, "face": LAST, "cover": {"id": format!("{LAST:016x}"), "v": "1"}, "box": [0.38, 0.28, 0.24, 0.46]});
    s.on(
        Method::Get,
        "api/photos/people",
        json!({"on": true, "people": [sam], "groups": [], "groups_total": 0, "questions_total": 1, "ignored": [], "notfaces": [],
            "questions": [{"face": 1000, "person": "p1", "name": "Sam", "count": n, "faces": n, "a": face(1000), "b": face(LAST), "more": more}]}),
    );
    s.on(
        Method::Post,
        "api/photos/people/p1/same/open",
        json!({"person": "p1", "name": "Sam", "total": n, "known": (LAST..LAST + 12).map(face).collect::<Vec<_>>(),
            "faces": (1000..1000 + n).map(face).collect::<Vec<_>>()}),
    );
    // As the server: what was shown and ticked is counted, every batch its own merge.
    let merges = Cell::new(6);
    s.on_fn(Method::Post, "api/photos/people/p1/same", move |r| {
        let v: Value = serde_json::from_slice(r.body.as_deref().unwrap()).unwrap();
        let len = |k: &str| v[k].as_array().map_or(0, Vec::len);
        merges.set(merges.get() + 1);
        // A No to the whole card names no list: the server refuses all of its faces.
        let not = if v["yes"] == false { n as usize } else { len("shown") - len("yes") };
        Reply::Json(200, json!({"id": null, "merge": merges.get(), "added": len("yes"), "not": not, "left": 0, "remaining": 0}))
    });
    for m in 7..12 {
        s.on(Method::Post, &format!("api/photos/people/merges/{m}/undo"), json!({"ok": true}));
    }
    let number = |r: &crate::home::driver::Req| {
        let id = r.path().split('/').find(|p| p.len() == 16).unwrap_or("0").to_string();
        u32::from_str_radix(&id, 16).unwrap_or(0)
    };
    s.on_fn(Method::Get, "api/photos/people/face/*", move |r| Reply::Bytes(200, portrait(number(r), 160, 160)));
    s.on_fn(Method::Get, "api/photos/thumb/*", move |r| Reply::Bytes(200, portrait(number(r), 480, 320)));
    s
}

fn people(s: &Rc<FakeServer>) -> Driver {
    let mut d = Driver::photos(s);
    d.home_mut().photos.go(Tab::People);
    pictures_in(&mut d);
    d
}

/// Frames until no picture is on its way (they are decoded on other threads).
fn pictures_in(d: &mut Driver) {
    for _ in 0..400 {
        d.frames(2);
        let t = d.home().photos.test_state(true)["textures"].clone();
        if ["asking", "waiting", "queued", "inflight"].iter().all(|k| t[*k] == 0) {
            // Long enough to count as looked at (a frame counts for at most a tenth of a second).
            d.frames(14);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the pictures never came: {}", d.home().photos.test_state(true)["textures"]);
}

fn sheet(d: &Driver) -> Value {
    d.home().photos.alb.ppl.sheets.test_state()
}

fn at(d: &Driver, name: &str) -> egui::Pos2 {
    let t = house::targets(&d.h.ctx);
    let c = t.get(name).unwrap_or_else(|| panic!("no {name} on screen; there are {:?}", t.as_object().unwrap().keys().collect::<Vec<_>>()));
    egui::pos2(c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32)
}

fn press(d: &mut Driver, name: &str) {
    let p = at(d, name);
    d.click_at(p);
    d.frames(3);
}

/// Frames until `n` pictures of the batch are here (one of them never comes), and a second more.
fn pictures_here(d: &mut Driver, n: usize) {
    for _ in 0..400 {
        if sheet(d)["here"] == n {
            d.frames(14);
            return;
        }
        d.frames(1);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("{n} pictures never came: {}", sheet(d));
}

/// The batch scrolled through, down and up again.
fn look_through(d: &mut Driver) {
    pictures_in(d);
    let mut last = String::new();
    for _ in 0..12 {
        let p = at(d, "people:sheet-known") + egui::vec2(0.0, 250.0);
        d.h.event(egui::Event::PointerMoved(p));
        d.h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -150.0),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        });
        d.frames(15);
        let now = sheet(d)["shown"].to_string();
        if now == last {
            break;
        }
        last = now;
    }
}

fn sent(d: &Driver) -> Vec<Value> {
    d.server.sent(Method::Post, "api/photos/people/p1/same").iter().map(|r| serde_json::from_slice(r.body.as_deref().unwrap()).unwrap()).collect()
}

fn enabled(d: &Driver, label: &str) -> bool {
    !d.h.get_by_label(label).accesskit_node().is_disabled()
}

#[test]
fn a_card_that_shows_every_face_has_yes_and_sends_those_faces() {
    let mut d = people(&server(3));
    assert_eq!(d.count_text("Look at all 3"), 0);
    press(&mut d, "people:same-yes");
    assert_eq!(sent(&d), [json!({"shown": [1000, 1001, 1002], "yes": [1000, 1001, 1002]})]);
}

/// The picture of one face is not there yet: Yes would add a face nobody saw.
#[test]
fn yes_waits_until_every_face_of_the_card_is_drawn() {
    let s = server(3);
    s.on_fn(Method::Get, "api/photos/people/face/1002/*", |_| Reply::Hold);
    let mut d = Driver::photos(&s);
    d.home_mut().photos.go(Tab::People);
    for _ in 0..40 {
        d.frames(2);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!enabled(&d, "Yes"));
    assert!(enabled(&d, "No"));
    press(&mut d, "people:same-yes");
    assert_eq!(sent(&d), [] as [Value; 0]);
}

#[test]
fn a_bigger_group_has_no_yes_and_opens_the_window_by_its_button() {
    opens_by("people:same-look");
}

#[test]
fn a_bigger_group_opens_the_window_by_its_faces() {
    opens_by("people:same-faces:0");
}

fn opens_by(door: &str) {
    let mut d = people(&server(32));
    assert_eq!((d.count_text("Yes"), d.count_text("Look at all 32"), d.count_text("No"), d.count_text("Skip")), (0, 1, 1, 1));
    press(&mut d, door);
    look_through(&mut d);
    d.expect_text("Are these all Sam?");
    assert_eq!((sheet(&d)["faces"].clone(), sheet(&d)["shown"].clone()), (json!(32), json!(32)), "{door}");
    assert_eq!(sent(&d), [] as [Value; 0], "looking answers nothing");
}

#[test]
fn batches_are_saved_one_by_one_and_the_last_can_be_undone() {
    let mut d = people(&server(130));
    press(&mut d, "people:same-look");
    pictures_in(&mut d);
    assert!(sheet(&d)["shown"].as_u64().unwrap() < 60, "the batch must be longer than the window for this test");
    assert!(!enabled(&d, "Add 60 to Sam"), "not before the last row was on screen");
    for i in [0, 1, 2] {
        press(&mut d, &format!("people:sheet-face:{i}"));
    }
    look_through(&mut d);
    press(&mut d, "people:sheet-go");
    let first = sent(&d)[0].clone();
    let ids = |r: std::ops::Range<i64>| r.collect::<Vec<_>>();
    assert_eq!(first, json!({"shown": ids(1000..1060), "yes": ids(1003..1060)}));
    let s = sheet(&d);
    assert_eq!((s["start"].clone(), s["off"].clone()), (json!(60), json!(0)), "the next batch, all ticked");
    d.expect_text("Added 57 to Sam. 3 are not Sam.");
    // Undo in the window: back to that batch, with its ticks.
    press(&mut d, "people:sheet-undo");
    assert_eq!(d.server.sent(Method::Post, "api/photos/people/merges/7/undo").len(), 1);
    let s = sheet(&d);
    assert_eq!((s["start"].clone(), s["off"].clone(), s["last"].clone()), (json!(0), json!(3), Value::Null));
    // To the end: 60, 60, 10; then the window is gone and the bar offers the last batch's Undo.
    for left in [2, 1, 0] {
        look_through(&mut d);
        press(&mut d, "people:sheet-go");
        assert_eq!(sheet(&d).is_null(), left == 0);
    }
    assert_eq!(sent(&d).last().unwrap(), &json!({"shown": ids(1120..1130), "yes": ids(1120..1130)}));
    d.expect_text("Added 10 to Sam.");
    d.expect_text("Undo");
}

#[test]
fn nothing_ticked_says_none_of_these_and_adds_nobody() {
    let mut d = people(&server(5));
    press(&mut d, "people:same-look");
    pictures_in(&mut d);
    for i in 0..5 {
        press(&mut d, &format!("people:sheet-face:{i}"));
    }
    d.expect_text("None of these is Sam");
    press(&mut d, "people:sheet-go");
    assert_eq!(sent(&d), [json!({"shown": [1000, 1001, 1002, 1003, 1004], "yes": []})]);
    d.expect_text("5 are not Sam.");
    press(&mut d, "message-bar:action");
    assert_eq!(d.server.sent(Method::Post, "api/photos/people/merges/7/undo").len(), 1, "it can be undone");
    d.expect_text("Undone");
}

/// A slow save: a second click sends nothing, ticks can't change; a refusal keeps the batch.
#[test]
fn a_save_under_way_is_sent_once_and_a_refusal_keeps_the_ticks() {
    let s = server(5);
    s.on_fn(Method::Post, "api/photos/people/p1/same", |_| Reply::Hold);
    let mut d = people(&s);
    press(&mut d, "people:same-look");
    pictures_in(&mut d);
    press(&mut d, "people:sheet-face:1");
    press(&mut d, "people:sheet-go");
    press(&mut d, "people:sheet-go");
    press(&mut d, "people:sheet-face:2");
    assert_eq!((sent(&d).len(), sheet(&d)["off"].clone()), (1, json!(1)));
    s.answer_held("api/photos/people/p1/same", |_| Reply::Json(400, json!({"error": "Not now."})));
    d.frames(3);
    d.expect_text("Not now.");
    let v = sheet(&d);
    assert_eq!((v["start"].clone(), v["off"].clone(), v["busy"].clone()), (json!(0), json!(1), json!(false)));
}

/// The next batch is on screen with all its pictures; the hand is still on the button. Half a
/// second of looking is not enough, a second is.
#[test]
fn a_second_press_soon_after_add_adds_nothing() {
    let mut d = people(&server(65));
    press(&mut d, "people:same-look");
    look_through(&mut d);
    press(&mut d, "people:sheet-go");
    assert_eq!((sent(&d).len(), sheet(&d)["start"].clone()), (1, json!(60)));
    for _ in 0..400 {
        if sheet(&d)["here"] == 5 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        d.frames(1);
    }
    d.frames(4);
    press(&mut d, "people:sheet-go");
    assert_eq!(sent(&d).len(), 1, "nobody looked at these five");
    d.frames(12);
    press(&mut d, "people:sheet-go");
    assert_eq!(sent(&d).len(), 2);
}

/// Dragged to the end past the middle rows: the button sleeps, and the link leads to each face
/// not seen until it wakes.
#[test]
fn faces_scrolled_past_are_shown_by_the_link() {
    let mut d = people(&server(60));
    d.h.set_size(egui::vec2(700.0, 800.0));
    d.frames(5);
    press(&mut d, "people:same-look");
    pictures_in(&mut d);
    assert_eq!(sheet(&d)["faces"], 60, "the window is open");
    let mut pressed = 0;
    while !enabled(&d, "Add 60 to Sam") {
        assert!(pressed < 12, "the button never woke: {}", sheet(&d));
        press(&mut d, "people:sheet-unseen");
        d.frames(25);
        pressed += 1;
    }
    assert!(pressed > 0, "the batch must be longer than the window for this test");
    assert_eq!(sheet(&d)["shown"], 60);
}

/// The server keeps saying "not yet" for one picture: after a while the others can be answered.
#[test]
fn a_picture_that_never_comes_does_not_keep_the_button_asleep() {
    let s = server(5);
    s.on_fn(Method::Get, "api/photos/people/face/1003/*", |_| Reply::Hold);
    let mut d = people(&s);
    press(&mut d, "people:same-look");
    pictures_here(&mut d, 4);
    d.expect_text("Waiting for 1 picture");
    d.frames(120);
    d.expect_text("1 face can't be shown and will be asked again");
    press(&mut d, "people:sheet-go");
    assert_eq!(sent(&d), [json!({"shown": [1000, 1001, 1002, 1004], "yes": [1000, 1001, 1002, 1004]})]);
}

#[test]
fn untick_all_and_tick_all() {
    let mut d = people(&server(5));
    press(&mut d, "people:same-look");
    pictures_in(&mut d);
    press(&mut d, "people:sheet-all");
    assert_eq!((sheet(&d)["off"].clone(), d.count_text("None of these is Sam"), d.count_text("Tick all")), (json!(5), 1, 1));
    press(&mut d, "people:sheet-all");
    assert_eq!((sheet(&d)["off"].clone(), d.count_text("Add 5 to Sam"), d.count_text("Untick all")), (json!(0), 1, 1));
}

/// The save's answer got lost: nothing is claimed; the same batch goes again and its result counts.
#[test]
fn a_lost_answer_is_not_called_unchanged() {
    let s = server(5);
    s.on_fn(Method::Post, "api/photos/people/p1/same", |_| Reply::Json(502, json!({"error": "No answer."})));
    let mut d = people(&s);
    press(&mut d, "people:same-look");
    pictures_in(&mut d);
    press(&mut d, "people:sheet-go");
    assert_eq!(d.count_text("Nothing was changed"), 0);
    assert!(sheet(&d)["error"].as_str().unwrap().contains("press the button again to see"));
    s.on(Method::Post, "api/photos/people/p1/same", json!({"merge": 7, "added": 5, "not": 0, "left": 0, "remaining": 0}));
    // Nothing can be unticked now: the first press may have added that face already.
    press(&mut d, "people:sheet-face:1");
    press(&mut d, "people:sheet-all");
    assert_eq!(sheet(&d)["off"], 0);
    press(&mut d, "people:sheet-go");
    assert_eq!((sent(&d).len(), sent(&d)[0] == sent(&d)[1]), (2, true));
    d.expect_text("Added 5 to Sam.");
    d.expect_text("Undo");
}

/// Faces that Undo left with Sam are named, in the bar and in the window.
#[test]
fn undo_in_the_window_says_how_many_faces_stayed() {
    let s = server(130);
    s.on(Method::Post, "api/photos/people/merges/7/undo", json!({"person": "p1", "back": 58, "left": 2}));
    let mut d = people(&s);
    press(&mut d, "people:same-look");
    pictures_in(&mut d);
    look_through(&mut d);
    press(&mut d, "people:sheet-go");
    press(&mut d, "people:sheet-undo");
    d.expect_text("2 faces had changed since and were left alone.");
}

#[test]
fn undo_in_the_bar_says_how_many_faces_stayed() {
    let s = server(5);
    s.on(Method::Post, "api/photos/people/merges/7/undo", json!({"person": "p1", "back": 4, "left": 1}));
    let mut d = people(&s);
    press(&mut d, "people:same-look");
    pictures_in(&mut d);
    press(&mut d, "people:sheet-go");
    press(&mut d, "message-bar:action");
    d.expect_text("Undone. 1 face had changed since and was left alone.");
}

#[test]
fn a_no_on_the_card_can_be_undone() {
    let s = server(5);
    s.on(Method::Post, "api/photos/people/p1/same", json!({"merge": 7, "added": 0, "not": 5, "left": 0, "remaining": 0}));
    let mut d = people(&s);
    press(&mut d, "people:same-no");
    d.expect_text("5 are not Sam.");
    press(&mut d, "message-bar:action");
    assert_eq!(d.server.sent(Method::Post, "api/photos/people/merges/7/undo").len(), 1);
}

/// Closed while the save was out: what it did is said at the bottom, with Undo.
#[test]
fn an_answer_after_closing_is_told_and_does_not_touch_the_next_window() {
    let s = server(5);
    s.on_fn(Method::Post, "api/photos/people/p1/same", |_| Reply::Hold);
    let mut d = people(&s);
    press(&mut d, "people:same-look");
    pictures_in(&mut d);
    press(&mut d, "people:sheet-go");
    d.key(egui::Key::Escape);
    d.frames(2);
    assert!(sheet(&d).is_null());
    press(&mut d, "people:same-look");
    s.answer_held("api/photos/people/p1/same", |_| Reply::Json(200, json!({"merge": 7, "added": 5, "not": 0, "left": 0})));
    d.frames(3);
    assert_eq!((sheet(&d)["last"].clone(), sheet(&d)["busy"].clone()), (Value::Null, json!(false)), "the new window is untouched");
    d.expect_text("Added 5 to Sam.");
}

#[test]
fn the_whole_photo_opens_and_one_escape_goes_one_step_back() {
    let mut d = people(&server(5));
    press(&mut d, "people:same-look");
    pictures_in(&mut d);
    press(&mut d, "people:sheet-photo:2");
    assert_eq!((sheet(&d)["photo"].clone(), sheet(&d)["off"].clone()), (json!(1002), json!(0)), "looking does not untick");
    press(&mut d, "people:sheet-flip");
    d.expect_text("Not ticked: this is not Sam");
    d.key(egui::Key::Escape);
    d.frames(2);
    assert_eq!((sheet(&d)["photo"].clone(), sheet(&d)["off"].clone()), (Value::Null, json!(1)));
    d.key(egui::Key::Escape);
    d.frames(2);
    assert!(sheet(&d).is_null());
}

/// The whole photo comes while the mouse button is down on "Untick": the click still counts.
#[test]
fn a_photo_that_comes_during_the_click_does_not_eat_it() {
    let s = server(5);
    let photo = format!("api/photos/thumb/{:016x}", 1004);
    s.on_fn(Method::Get, &format!("{photo}/*"), |_| Reply::Hold);
    let mut d = people(&s);
    press(&mut d, "people:same-look");
    pictures_here(&mut d, 5);
    press(&mut d, "people:sheet-photo:4");
    d.frames(10);
    d.expect_text("Getting the photo…");
    let pos = at(&d, "people:sheet-flip");
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    // However many frames the picture takes here: it isn't a long press.
    d.h.ctx.options_mut(|o| o.input_options.max_click_duration = f64::MAX);
    d.h.event(egui::Event::PointerMoved(pos));
    d.h.step();
    d.h.event(button(true));
    d.h.step();
    assert!(s.answer_held(&photo, |_| Reply::Bytes(200, portrait(4, 480, 320))) > 0);
    for _ in 0..400 {
        if d.count_text("Getting the photo…") == 0 {
            break;
        }
        d.h.step();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    d.expect_no_text("Getting the photo…");
    d.h.event(button(false));
    d.h.step();
    d.frames(2);
    assert_eq!(sheet(&d)["off"], 1, "unticked");
}

/// A face whose picture the server can't give is not answered: it stays a question.
#[test]
fn a_face_without_a_picture_is_not_sent() {
    let s = server(5);
    let gone = format!("{:016x}", 1003);
    s.on_fn(Method::Get, "api/photos/people/face/1003/*", |_| Reply::Json(404, json!({"error": "gone"})));
    s.on_fn(Method::Get, &format!("api/photos/thumb/{gone}/*"), |_| Reply::Json(404, json!({"error": "gone"})));
    let mut d = people(&s);
    press(&mut d, "people:same-look");
    pictures_in(&mut d);
    let on_screen = house::targets(&d.h.ctx);
    assert!(on_screen.get("people:sheet-face:3").is_none() && on_screen.get("people:sheet-face:4").is_some(), "no tick to click");
    d.expect_text("1 face can't be shown and will be asked again");
    press(&mut d, "people:sheet-go");
    assert_eq!(sent(&d), [json!({"shown": [1000, 1001, 1002, 1004], "yes": [1000, 1001, 1002, 1004]})]);
}

/// Faces unticked in the second batch, then Undo of the first, Add again: the second batch still
/// has them unticked, and Add leaves them out.
#[test]
fn faces_unticked_in_the_next_batch_stay_unticked_through_an_undo() {
    let mut d = people(&server(65));
    press(&mut d, "people:same-look");
    look_through(&mut d);
    press(&mut d, "people:sheet-go");
    pictures_in(&mut d);
    for i in [1, 3] {
        press(&mut d, &format!("people:sheet-face:{i}"));
    }
    press(&mut d, "people:sheet-undo");
    assert_eq!((sheet(&d)["start"].clone(), sheet(&d)["off"].clone()), (json!(0), json!(0)));
    look_through(&mut d);
    press(&mut d, "people:sheet-go");
    assert_eq!((sheet(&d)["start"].clone(), sheet(&d)["off"].clone()), (json!(60), json!(2)), "still unticked");
    look_through(&mut d);
    press(&mut d, "people:sheet-go");
    assert_eq!(sent(&d).last().unwrap(), &json!({"shown": [1060, 1061, 1062, 1063, 1064], "yes": [1060, 1062, 1064]}));
}

/// "Untick all" and "Tick all" are about the batch on screen, not about the others.
#[test]
fn tick_all_leaves_the_other_batches_alone() {
    let mut d = people(&server(65));
    press(&mut d, "people:same-look");
    look_through(&mut d);
    press(&mut d, "people:sheet-go");
    pictures_in(&mut d);
    press(&mut d, "people:sheet-face:1");
    press(&mut d, "people:sheet-undo");
    d.frames(10); // the window grows back to its full height
    press(&mut d, "people:sheet-all");
    assert_eq!(sheet(&d)["off"], 60);
    press(&mut d, "people:sheet-all");
    assert_eq!(sheet(&d)["off"], 0);
    look_through(&mut d);
    press(&mut d, "people:sheet-go");
    assert_eq!((sheet(&d)["start"].clone(), sheet(&d)["off"].clone()), (json!(60), json!(1)));
}

/// Back at a batch after Undo, and on to the next one again: each has to be looked at again.
#[test]
fn a_batch_you_come_back_to_must_be_looked_at_again() {
    let mut d = people(&server(65));
    press(&mut d, "people:same-look");
    look_through(&mut d);
    press(&mut d, "people:sheet-go");
    pictures_in(&mut d);
    assert_eq!(sheet(&d)["shown"], 5);
    press(&mut d, "people:sheet-undo");
    assert_eq!((sheet(&d)["start"].clone(), sheet(&d)["shown"].clone()), (json!(0), json!(0)));
    press(&mut d, "people:sheet-go");
    assert_eq!(sent(&d).len(), 1, "not before a second look");
    look_through(&mut d);
    press(&mut d, "people:sheet-go");
    assert_eq!((sheet(&d)["start"].clone(), sheet(&d)["shown"].clone()), (json!(60), json!(0)));
    press(&mut d, "people:sheet-go");
    assert_eq!(sent(&d).len(), 2);
}

/// The second batch's answer got lost; Undo of the first works, so the second was never saved:
/// the ticks can be changed again.
#[test]
fn an_undo_after_a_lost_answer_frees_the_ticks() {
    let s = server(65);
    let mut d = people(&s);
    press(&mut d, "people:same-look");
    look_through(&mut d);
    press(&mut d, "people:sheet-go");
    s.on_fn(Method::Post, "api/photos/people/p1/same", |_| Reply::Json(502, json!({"error": "No answer."})));
    pictures_in(&mut d);
    press(&mut d, "people:sheet-go");
    press(&mut d, "people:sheet-face:1");
    assert_eq!(sheet(&d)["off"], 0, "they stand still while it isn't known");
    let said = d.count_text("The ticks can't change until you press the button again");
    press(&mut d, "people:sheet-undo");
    assert_eq!(sheet(&d)["start"], 0);
    pictures_in(&mut d);
    press(&mut d, "people:sheet-face:1");
    assert_eq!(sheet(&d)["off"], 1, "free again");
    assert_eq!(said, 1, "and the window said why");
}

/// Three questions with a Yes each (faces 1000, 2000 and 3000, all maybe Sam).
fn three_cards() -> Rc<FakeServer> {
    let s = server(1);
    let sam = json!({"id": "p1", "name": "Sam", "count": 214, "face": LAST, "cover": {"id": format!("{LAST:016x}"), "v": "1"}, "box": [0.38, 0.28, 0.24, 0.46]});
    let q = |n: u32| {
        let mut a = face(n);
        a["grp"] = json!(n);
        json!({"face": n, "person": "p1", "name": "Sam", "count": 1, "faces": 1, "a": a, "b": face(LAST), "more": []})
    };
    s.on(
        Method::Get,
        "api/photos/people",
        json!({"on": true, "people": [sam], "groups": [], "groups_total": 0, "questions_total": 3, "ignored": [], "notfaces": [], "questions": [q(1000), q(2000), q(3000)]}),
    );
    s
}

/// Two quick clicks on Yes (or No): the next card slides under the pointer, and the second click
/// must not answer it. After a second it can be answered.
#[test]
fn two_quick_clicks_on_yes_answer_one_question() {
    one_answer_at_a_time("yes");
}

#[test]
fn two_quick_clicks_on_no_answer_one_question() {
    one_answer_at_a_time("no");
}

fn one_answer_at_a_time(word: &str) {
    let mut d = people(&three_cards());
    let at = at(&d, &format!("people:same-{word}"));
    d.click_at(at);
    d.click_at(at);
    d.frames(3);
    assert_eq!(sent(&d).len(), 1, "{word}: one question answered");
    d.frames(14);
    d.click_at(at);
    d.frames(3);
    assert_eq!(sent(&d).len(), 2, "{word}: a second later the next one can be");
}

/// A click that closes the window with all faces must not answer the card behind it either.
#[test]
fn a_card_behind_the_window_sleeps_a_second_after_it_closes() {
    let mut d = people(&three_cards());
    let q = d.home().photos.alb.ppl.questions[1].clone();
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    d.home_mut().photos.sheet_open(&ctx, &store, &q);
    d.frames(14);
    d.key(egui::Key::Escape);
    d.frames(2);
    assert!(sheet(&d).is_null());
    let at = at(&d, "people:same-yes");
    d.click_at(at);
    d.frames(1);
    assert_eq!(sent(&d).len(), 0);
    d.frames(14);
    d.click_at(at);
    assert_eq!(sent(&d).len(), 1);
}

/// A face unticked and Add pressed within one drawn frame: the face is left out.
#[test]
fn an_untick_and_add_in_one_frame_leaves_the_face_out() {
    let mut d = people(&server(5));
    press(&mut d, "people:same-look");
    pictures_in(&mut d);
    let go = at(&d, "people:sheet-go");
    let button = |pressed| egui::Event::PointerButton { pos: go, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    d.h.event(egui::Event::PointerMoved(go));
    d.h.step();
    d.h.event(button(true));
    d.h.step();
    d.h.get_by_label("Face 2").focus();
    d.h.step();
    // Both in one frame (`event` would draw one between them).
    let space = egui::Event::Key { key: egui::Key::Space, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    d.h.input_mut().events.extend([space, button(false)]);
    d.h.step();
    d.frames(3);
    assert_eq!(sent(&d), [json!({"shown": [1000, 1001, 1002, 1003, 1004], "yes": [1000, 1002, 1003, 1004]})]);
}

#[test]
fn closing_while_it_is_not_known_says_so() {
    let s = server(5);
    s.on_fn(Method::Post, "api/photos/people/p1/same", |_| Reply::Json(502, json!({"error": "No answer."})));
    let mut d = people(&s);
    press(&mut d, "people:same-look");
    pictures_in(&mut d);
    press(&mut d, "people:sheet-go");
    press(&mut d, "people:sheet-close");
    assert!(sheet(&d).is_null());
    d.expect_text("It isn't known whether the last faces were saved.");
}

/// The Undo's answer got lost: the line doesn't go on saying "Added". Pressed again, the server
/// says it was undone already, and that counts as undone.
#[test]
fn a_lost_undo_is_not_called_added() {
    let s = server(65);
    let mut d = people(&s);
    press(&mut d, "people:same-look");
    look_through(&mut d);
    press(&mut d, "people:sheet-go");
    s.on(Method::Post, "api/photos/people/merges/7/undo", json!({"ok": true}));
    s.on_fn(Method::Post, "api/photos/people/merges/7/undo", |_| Reply::Json(502, json!({"error": "No answer."})));
    press(&mut d, "people:sheet-undo");
    assert_eq!(sheet(&d)["last"], "The last faces may be undone already.");
    s.on_fn(Method::Post, "api/photos/people/merges/7/undo", |_| Reply::Json(409, json!({"error": "Can't undo: it was undone already."})));
    press(&mut d, "people:sheet-undo");
    assert_eq!((sheet(&d)["start"].clone(), sheet(&d)["last"].clone(), sheet(&d)["error"].clone()), (json!(0), Value::Null, Value::Null));
}

/// The Undo's answer got lost, then the next batch's too. "It was undone already" is about the
/// first batch and says nothing of the second, which may be saved: its ticks stand still.
#[test]
fn an_undo_done_before_a_lost_save_does_not_free_the_ticks() {
    let s = server(65);
    let mut d = people(&s);
    press(&mut d, "people:same-look");
    look_through(&mut d);
    press(&mut d, "people:sheet-go");
    s.on_fn(Method::Post, "api/photos/people/merges/7/undo", |_| Reply::Json(502, json!({"error": "No answer."})));
    press(&mut d, "people:sheet-undo");
    s.on_fn(Method::Post, "api/photos/people/p1/same", |_| Reply::Json(502, json!({"error": "No answer."})));
    pictures_in(&mut d);
    press(&mut d, "people:sheet-go");
    assert_eq!((sent(&d).len(), sheet(&d)["unsure"].clone()), (2, json!(true)));
    s.on_fn(Method::Post, "api/photos/people/merges/7/undo", |_| Reply::Json(409, json!({"error": "Can't undo: it was undone already."})));
    press(&mut d, "people:sheet-undo");
    assert_eq!(d.server.sent(Method::Post, "api/photos/people/merges/7/undo").len(), 2);
    assert_eq!((sheet(&d)["unsure"].clone(), sheet(&d)["start"].clone()), (json!(true), json!(60)), "it still isn't known");
    press(&mut d, "people:sheet-face:1");
    assert_eq!(sheet(&d)["off"], 0);
}

/// Sent with four of five faces (a picture was missing), no answer; meanwhile the fifth picture
/// came. Pressing again sends the same four: the fifth was never part of it and stays a question.
#[test]
fn pressing_again_sends_the_same_faces() {
    let s = server(5);
    s.on_fn(Method::Get, "api/photos/people/face/1003/*", |_| Reply::Hold);
    s.on_fn(Method::Post, "api/photos/people/p1/same", |_| Reply::Json(502, json!({"error": "No answer."})));
    let mut d = people(&s);
    press(&mut d, "people:same-look");
    pictures_here(&mut d, 4);
    d.frames(120);
    press(&mut d, "people:sheet-go");
    assert_eq!(sent(&d).len(), 1);
    s.answer_held("api/photos/people/face/1003", |_| Reply::Bytes(200, portrait(1003, 160, 160)));
    pictures_in(&mut d);
    assert_eq!(sheet(&d)["shown"], 5, "the fifth is there now");
    press(&mut d, "people:sheet-go");
    assert_eq!(sent(&d).len(), 2);
    assert_eq!(sent(&d)[1], sent(&d)[0]);
}

/// The faces could not be had: the window doesn't stay on "Getting the faces…".
#[test]
fn a_failed_opening_closes_the_window_and_says_why() {
    let s = server(5);
    s.on_fn(Method::Post, "api/photos/people/p1/same/open", |_| Reply::Json(500, json!({"error": "couldn't read the faces"})));
    let mut d = people(&s);
    press(&mut d, "people:same-look");
    assert!(sheet(&d).is_null());
    d.expect_text("couldn't read the faces");
}

/// The face's own picture can't be had: the blurred cut-out from the photo is not enough for Yes.
#[test]
fn yes_does_not_wake_on_a_stand_in() {
    let s = server(3);
    s.on_fn(Method::Get, "api/photos/people/face/1002/*", |_| Reply::Json(404, json!({"error": "gone"})));
    let d = people(&s);
    assert!(!enabled(&d, "Yes"));
    assert!(enabled(&d, "No"));
}

#[test]
fn the_card_says_what_the_server_did_when_some_were_left_alone() {
    let s = server(3);
    s.on(Method::Post, "api/photos/people/p1/same", json!({"merge": 7, "added": 2, "not": 0, "left": 1, "remaining": 0}));
    let mut d = people(&s);
    press(&mut d, "people:same-yes");
    d.expect_text("Added 2 to Sam. 1 was left alone: it was answered meanwhile.");
}

/// The group grew past three meanwhile: the question is not taken as answered, the list is read
/// again and has "Look at all".
#[test]
fn a_group_that_grew_is_asked_again() {
    let s = server(3);
    s.on_fn(Method::Post, "api/photos/people/p1/same", |_| Reply::Json(409, json!({"error": "There are 5 faces in this group."})));
    let mut d = people(&s);
    let reads = d.server.sent(Method::Get, "api/photos/people").len();
    press(&mut d, "people:same-yes");
    d.expect_text("There are 5 faces in this group.");
    assert_eq!(d.count_text("No"), 1, "still asked");
    assert!(d.server.sent(Method::Get, "api/photos/people").len() > reads, "the list was read again");
}

#[test]
fn the_hint_follows_untick_all() {
    let mut d = people(&server(5));
    press(&mut d, "people:same-look");
    pictures_in(&mut d);
    d.expect_text("Click a face to untick it: it is kept as not Sam. The least alike come first.");
    press(&mut d, "people:sheet-all");
    d.expect_text("Click a face to tick it: the others are kept as not Sam. The least alike come first.");
}

/// Pictures of the card and the window for a person to look at, in
/// `~/.cache/starbase-shots/s650a/`, wide and narrow (Photos is always dark).
#[test]
fn window_pictures_for_the_look() {
    for (w, h) in [(1440.0, 900.0), (640.0, 900.0)] {
        for (part, n, frames) in
            [("card", 3, 200), ("faces", 266, 200), ("photo", 32, 200), ("last", 266, 260), ("none", 266, 200), ("gone", 8, 200), ("unsure", 32, 200)]
        {
            let s = server(n);
            if part == "gone" {
                s.on_fn(Method::Get, "api/photos/people/face/1003/*", |_| Reply::Json(404, json!({"error": "gone"})));
                s.on_fn(Method::Get, &format!("api/photos/thumb/{:016x}/*", 1003), |_| Reply::Json(404, json!({"error": "gone"})));
            }
            s.with_photos(true);
            let ctx = egui::Context::default();
            real_fonts(&ctx);
            egui_extras::install_image_loaders(&ctx);
            let mut home = Home::with_store(Backend(s.clone()));
            let mut k = 0;
            let shot = starbase_design::shot::render(&ctx, egui::vec2(w, h), frames, |ui| {
                k += 1;
                let store = home.store.clone();
                if k == 8 {
                    home.photos.set_on(&store, true);
                    home.photos.go(Tab::People);
                }
                if k == 30 && part != "card" {
                    let q = home.photos.alb.ppl.questions[0].clone();
                    home.photos.sheet_open(ui.ctx(), &store, &q);
                }
                if k > 40 && part != "card" {
                    let s = home.photos.alb.ppl.sheets.sheet.as_mut().expect("the window is open");
                    match part {
                        "faces" if k == 60 => s.off.extend([1001, 1004, 1009]),
                        "none" if k == 60 => s.off.extend(1000..1060),
                        "unsure" if k == 180 => s.unsure_for_test(),
                        "photo" if k == 60 => s.photo = s.faces.as_ref().map(|f| f[1].clone()),
                        // As after four saved batches.
                        "last" if k == 60 => {
                            s.go_to(240);
                            s.saved_for_test("Added 57 to Sam. 3 are not Sam.");
                        }
                        _ => {}
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(8));
                home.frame_for_test(ui);
            });
            crate::theme::set_photo_dark(false);
            let first = &shot.rgba[..4];
            assert!(shot.rgba.chunks(4).filter(|p| *p != first).count() > 2000, "{part} is blank");
            let Some(cache) = std::env::var_os("HOME") else { continue };
            let dir = std::path::Path::new(&cache).join(".cache/starbase-shots/s650a");
            if std::fs::create_dir_all(&dir).is_err() {
                continue;
            }
            image::save_buffer(dir.join(format!("{part}-{w}.png")), &shot.rgba, shot.width, shot.height, image::ColorType::Rgba8).unwrap();
        }
    }
}
