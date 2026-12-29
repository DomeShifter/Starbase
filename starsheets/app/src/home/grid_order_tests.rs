//! Card 570: in the photo grid the keys act in the order they were pressed, also when several arrive in
//! one drawn frame, and also around a click in that frame. What went to the Bin is read from the requests
//! a small server with a Bin gets; it answers as the real one does.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, vec2};
use serde_json::{Value as Json, json};

use super::driver::{Driver, FakeServer, Reply};
use super::photos::albums::Tab;
use super::pointer_tests::press_copy;
use super::{Item, house};
use crate::pointer_check::mark;
use crate::store::Method;

const ALL: [&str; 4] = ["p1", "p2", "p3", "p4"];

fn file(id: &str) -> Json {
    json!({"changed_by": "bob", "folder": "bob/Judge", "id": id, "modified": 1798131487, "name": format!("{id}.jpg"), "owner": "bob",
        "role": "owner", "shared": false, "size": 5, "starred": true, "version": "18f43f0f933c6e3d-5"})
}

/// p1 is the newest; p1 and p2 are of one day, p3 and p4 of another month each.
fn pic(id: &str) -> Json {
    let taken = match id {
        "p0" => "2024-04-02T10:00:00",
        "p1" => "2024-03-09T12:00:00",
        "p2" => "2024-03-09T11:00:00",
        "p3" => "2024-02-05T11:00:00",
        _ => "2024-01-05T11:00:00",
    };
    json!({"camera": null, "duration": null, "edited": false, "error": null, "folder": "bob/Judge", "gps": null, "height": 200, "id": id,
        "labels": [], "media": "image/jpeg", "modified": 1798131487, "name": format!("{id}.jpg"), "orientation": 1, "pid": 15, "size": 29945,
        "starred": true, "state": "ready", "taken": taken, "th": null, "v": "a1372b2c9a85d6ca", "width": 300})
}

/// The pictures not in the Bin, in the order listed.
type Here = Rc<RefCell<BTreeSet<String>>>;

struct T {
    d: Driver,
    here: Here,
    /// The ids of Select all are kept back until the test lets them go.
    hold: Rc<RefCell<bool>>,
}

fn answer(here: &Here, hold: &Rc<RefCell<bool>>, r: &super::driver::Req) -> Reply {
    let ids: Vec<String> = here.borrow().iter().cloned().collect();
    let rows: Vec<Json> = ids.iter().map(|i| pic(i)).collect();
    let month = |p: &Json| p["taken"].as_str().unwrap()[..7].to_string();
    Reply::Json(
        200,
        if r.query("ids").is_some() {
            if *hold.borrow() {
                return Reply::Hold;
            }
            json!({"all": true, "gen": "1", "ids": ids, "total": ids.len()})
        } else if r.query("months").is_some() {
            let mut months: Vec<Json> = Vec::new();
            for p in &rows {
                match months.last_mut() {
                    Some(m) if m["m"] == month(p) => m["n"] = json!(m["n"].as_u64().unwrap() + 1),
                    _ => months.push(json!({"m": month(p), "n": 1})),
                }
            }
            json!({"all": true, "gen": "1", "months": months, "total": ids.len(), "waiting": 0})
        } else if let Some(m) = r.query("month") {
            json!({"all": true, "gen": "1", "month": m, "photos": rows.iter().filter(|p| month(p) == m).collect::<Vec<_>>()})
        } else {
            json!({"folder": "", "sub": true, "all": true, "full": true, "gen": "1", "role": "view", "enabled": true, "can_enable": false,
                "can_disable": false, "photos": rows, "waiting": 0, "repaired": null, "shared_folders": {}})
        },
    )
}

/// Bob's pictures on the screen: Favourites (a plain grid) or All photos (by months, under days).
fn grid(tab: Tab) -> T {
    grid_of(tab, &ALL)
}

/// [`grid`] with these pictures.
fn grid_of(tab: Tab, all: &[&str]) -> T {
    let here: Here = Rc::new(RefCell::new(all.iter().map(|s| s.to_string()).collect()));
    let hold = Rc::new(RefCell::new(false));
    let s = FakeServer::new();
    let h = here.clone();
    s.on_fn(Method::Get, "api/files", move |_| {
        Reply::Json(
            200,
            json!({
                "admin": false, "extra_folders": [], "folders": ["bob", "bob/Judge"], "moving": {}, "space": "bob",
                "files": h.borrow().iter().map(|i| file(i)).collect::<Vec<_>>(),
                "folder_info": {}, "people": [{"colour": "#C2185B", "name": "Bob", "username": "bob"}],
                "shared": {"files": [], "folders": [], "roles": {}},
            }),
        )
    });
    let (h, k) = (here.clone(), hold.clone());
    s.on_fn(Method::Get, "api/photos", move |r| answer(&h, &k, r));
    s.on(Method::Get, "api/photos/albums", json!({"albums": [], "shared": [], "shared_by_me": []}));
    let h = here.clone();
    s.on_fn(Method::Delete, "api/files/*", move |r| {
        let id = r.path().rsplit('/').next().unwrap().to_string();
        h.borrow_mut().remove(&id);
        Reply::Json(200, json!({"bin": format!("{id}.jpg"), "ok": true, "original": format!("bob/Judge/{id}.jpg"), "space": "bob"}))
    });
    let h = here.clone();
    s.on_fn(Method::Post, "api/bin/restore", move |r| {
        let name = r.query("name").unwrap();
        h.borrow_mut().insert(name.trim_end_matches(".jpg").to_string());
        Reply::Json(200, json!({"ok": true}))
    });
    s.with_photos(true);
    let mut d = Driver::new(&s);
    egui_extras::install_image_loaders(&d.h.ctx);
    d.frames(6);
    let store = d.home().store.clone();
    d.home_mut().photos.set_on(&store, true);
    d.frames(2);
    d.home_mut().photos.go(tab);
    d.frames(6);
    // Their previews are in the grid, so the viewer shows them at once (the small server gives none).
    for id in all {
        let preview = d.h.ctx.load_texture(*id, egui::ColorImage::filled([3, 2], egui::Color32::GRAY), Default::default());
        d.home_mut().photos.tex.insert((id.to_string(), super::photos::SMALL), preview, 0);
    }
    let mut t = T { d, here, hold };
    assert_eq!(t.listed(), all, "the grid shows the pictures");
    t.rest();
    t
}

/// What is pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
enum P {
    K(Key),
    /// With Ctrl.
    C(Key),
    /// A click on a picture, on its tick circle, on its star, or with the right button.
    Click(&'static str),
    Tick(&'static str),
    Star(&'static str),
    Right(&'static str),
}
use P::{C, Click, K, Right, Star, Tick};

fn button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }
}

impl T {
    fn listed(&mut self) -> Vec<String> {
        self.d.home().photos.pics.iter().map(|p| p.id.clone()).collect()
    }
    fn ticked(&self) -> Vec<String> {
        let mut v: Vec<String> = self.d.home().photos.alb.selected.iter().cloned().collect();
        v.sort();
        v
    }
    /// What was asked of the Bin, in order: "bin p1", "back p1".
    fn asked(&self) -> Vec<String> {
        let writes = self.d.server.writes();
        let of = |r: &super::driver::Req| match (r.method, r.path()) {
            (Method::Delete, p) => Some(format!("bin {}", p.rsplit('/').next().unwrap())),
            (Method::Post, "api/bin/restore") => Some(format!("back {}", r.query("name").unwrap().trim_end_matches(".jpg"))),
            (Method::Post, p) if p.ends_with("/star") => Some(format!("star {}", p.split('/').nth(2).unwrap())),
            (Method::Post, p) if p.ends_with("/copy") => Some(format!("copy {}", p.split('/').nth(2).unwrap())),
            _ => None,
        };
        writes.iter().filter_map(of).collect()
    }
    /// The picture opened, None: the grid.
    fn open(&self) -> Option<String> {
        let pm = &self.d.home().photos;
        pm.viewer.as_ref().and_then(|v| pm.pics.get(v.index())).map(|p| p.id.clone())
    }
    fn copied(&self) -> Vec<Item> {
        self.d.home().clipboard.clone().map(|c| c.0).unwrap_or_default()
    }
    /// The place of picture `id` on the screen now.
    fn tile(&self, id: &str) -> egui::Rect {
        let pm = &self.d.home().photos;
        let i = pm.pics.iter().position(|p| p.id == id).unwrap_or_else(|| panic!("{id} is listed"));
        let t = house::targets(&self.d.h.ctx)[&format!("photos:tile:{i}")].clone();
        let n = |k: usize| t[k].as_f64().expect("the picture is drawn") as f32;
        let (c, h) = (egui::pos2(n(0), n(1)), pm.tile_look(id).expect("drawn").1);
        assert!((h.center() - c).length() < 1.0, "{id} is where it says");
        h
    }
    fn events(&self, p: P) -> Vec<Event> {
        let key = |key, modifiers| [true, false].map(|pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }).to_vec();
        let click = |at: Pos2, b| vec![Event::PointerMoved(at), button(at, b, true), button(at, b, false)];
        match p {
            K(k) => key(k, Modifiers::NONE),
            C(k) => key(k, Modifiers::COMMAND),
            Click(id) => click(self.tile(id).center(), PointerButton::Primary),
            Tick(id) => click(self.tile(id).left_top() + vec2(16.0, 16.0), PointerButton::Primary),
            Star(id) => click(self.tile(id).left_bottom() + vec2(18.0, -18.0), PointerButton::Primary),
            Right(id) => click(self.tile(id).center(), PointerButton::Secondary),
        }
    }
    fn send(&mut self, e: Vec<Event>) {
        for e in e {
            self.d.h.event(e);
        }
    }
    /// The pointer away from everything, the page quiet, no double-click with what comes next.
    fn rest(&mut self) {
        self.send(vec![Event::PointerMoved(egui::pos2(900.0, 780.0))]);
        self.d.frames(40);
    }
    /// All in one drawn frame, or each in its own with time in between.
    fn press(&mut self, all: &[P], one_frame: bool) {
        if one_frame {
            let e: Vec<Event> = all.iter().flat_map(|p| self.events(*p)).collect();
            self.send_together(e);
        } else {
            for p in all {
                let e = self.events(*p);
                self.send_together(e);
                self.d.frames(4);
            }
        }
        self.d.frames(8);
    }
    /// `event` of the harness gives a click a frame of its own: these go in together.
    fn send_together(&mut self, e: Vec<Event>) {
        self.d.h.input_mut().events.extend(e);
        self.d.h.step();
    }
}

/// A home screen of its own for each case (a second one in the same thread starts without its fonts).
fn alone(f: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::spawn(f).join() {
        std::panic::resume_unwind(e);
    }
}

/// p1 ticked, then `all`: `asked` of the server, `ticked` left; the same in one frame and in several.
fn check(all: &'static [P], asked: &'static [&'static str], ticked: &'static [&'static str]) {
    for one_frame in [false, true] {
        alone(move || {
            let mut t = grid(Tab::Favourites);
            t.press(&[Tick("p1")], false);
            assert_eq!(t.ticked(), ["p1"], "the start: p1 is ticked");
            t.rest();
            t.press(all, one_frame);
            let what = format!("p1 ticked, {all:?}, one frame: {one_frame}");
            assert_eq!(t.asked(), asked, "{what}");
            assert_eq!(t.ticked(), ticked, "{what}: what is ticked afterwards");
        });
    }
}

const DEL: P = K(Key::Delete);
const ESC: P = K(Key::Escape);
const CTRL_A: P = C(Key::A);
const CTRL_Z: P = C(Key::Z);

#[test]
fn kittest_card570_delete_then_ctrl_a_bins_only_what_was_ticked() {
    check(&[DEL, CTRL_A], &["bin p1"], &["p2", "p3", "p4"]);
}

#[test]
fn kittest_card570_ctrl_a_then_delete_bins_all_and_undo_brings_all_back() {
    check(&[CTRL_A, DEL], &["bin p1", "bin p2", "bin p3", "bin p4"], &[]);
    check(&[CTRL_A, DEL, CTRL_Z], &["bin p1", "bin p2", "bin p3", "bin p4", "back p4", "back p3", "back p2", "back p1"], &[]);
}

#[test]
fn kittest_card570_delete_then_escape_still_deletes_and_escape_first_does_not() {
    check(&[DEL, ESC], &["bin p1"], &[]);
    check(&[ESC, DEL], &[], &[]);
    check(&[CTRL_A, ESC, DEL], &[], &[]);
    check(&[ESC, CTRL_A], &[], &["p1", "p2", "p3", "p4"]);
}

#[test]
fn kittest_card570_undo_brings_back_exactly_what_delete_took() {
    check(&[DEL, CTRL_Z], &["bin p1", "back p1"], &[]);
    check(&[DEL, CTRL_A, CTRL_Z], &["bin p1", "back p1"], &["p2", "p3", "p4"]);
    // Nothing to undo yet: Ctrl+Z first is not kept for the Delete after it.
    check(&[CTRL_Z, DEL], &["bin p1"], &[]);
}

#[test]
fn kittest_card570_copy_takes_what_was_ticked_when_it_was_pressed() {
    for (all, copied) in [
        (&[C(Key::C), CTRL_A][..], &["p1"][..]),
        (&[CTRL_A, C(Key::C)], &ALL),
        (&[C(Key::C), DEL], &["p1"]),
        (&[C(Key::C), ESC], &["p1"]),
        (&[ESC, C(Key::C)], &[]),
        (&[DEL, C(Key::C)], &[]),
    ] {
        for one_frame in [false, true] {
            alone(move || {
                let mut t = grid(Tab::Favourites);
                t.press(&[Tick("p1")], false);
                t.rest();
                t.press(all, one_frame);
                assert_eq!(t.copied(), copied.iter().map(|i| Item::File(i.to_string())).collect::<Vec<_>>(), "{all:?}, one frame: {one_frame}");
            });
        }
    }
    check(&[C(Key::C), C(Key::V)], &["copy p1"], &["p1"]);
    check(&[C(Key::V), C(Key::C)], &[], &["p1"]);
    check(&[C(Key::X), DEL], &["bin p1"], &[]);
}

/// Card 578 in the photo grid: with an error's words marked, Ctrl+C and Ctrl+X are for the words; the ticked
/// picture is neither copied nor unticked, also when Delete comes in the same frame. Without marked words Ctrl+C
/// copies the picture, as always.
#[test]
fn kittest_card570_marked_words_are_copied_and_the_ticked_picture_is_not() {
    const WORDS: &str = "The server said 500";
    for (key, marked) in [(Key::C, true), (Key::X, true), (Key::C, false)] {
        alone(move || {
            let mut t = grid(Tab::Favourites);
            t.press(&[Tick("p1")], false);
            t.rest();
            t.d.home_mut().error = Some(WORDS.into());
            t.d.frames(4);
            if marked {
                mark(&mut t.d.h, WORDS);
            }
            assert_eq!(t.ticked(), ["p1"], "{key:?}, marked: {marked}: p1 is still ticked");
            let words = press_copy(&mut t.d.h, key);
            assert_eq!(words.as_deref(), marked.then_some(WORDS), "{key:?}, marked: {marked}: the words");
            let picture = if marked { vec![] } else { vec![Item::File("p1".into())] };
            assert_eq!(t.copied(), picture, "{key:?}, marked: {marked}: the picture");
            let mut e = t.events(C(key));
            e.extend(t.events(DEL));
            t.send_together(e);
            t.d.frames(8);
            let what = format!("{key:?}, marked: {marked}: Delete behind it is the picture's");
            assert_eq!((t.asked(), t.copied()), (vec!["bin p1".to_string()], picture), "{what}");
        });
    }
}

/// With the focus on p1 Space is one more click on it, and an arrow takes the focus to the next picture.
#[test]
fn kittest_card570_space_and_arrows_keep_their_place() {
    const SPACE: P = K(Key::Space);
    const RIGHT: P = K(Key::ArrowRight);
    type Case = (&'static [P], &'static [&'static str], &'static [&'static str]);
    const CASES: [Case; 9] = [
        (&[DEL, SPACE], &["bin p1"], &[]),
        (&[SPACE, DEL], &[], &[]),
        (&[SPACE, CTRL_A, DEL], &["bin p1", "bin p2", "bin p3", "bin p4"], &[]),
        (&[CTRL_A, SPACE], &[], &["p2", "p3", "p4"]),
        (&[RIGHT, DEL], &["bin p1"], &[]),
        (&[DEL, RIGHT], &["bin p1"], &[]),
        (&[RIGHT, SPACE], &[], &["p1", "p2"]),
        (&[RIGHT, SPACE, DEL], &["bin p1", "bin p2"], &[]),
        (&[SPACE, RIGHT, DEL], &[], &[]),
    ];
    for (all, asked, ticked) in CASES {
        for one_frame in [false, true] {
            alone(move || {
                let mut t = grid(Tab::Favourites);
                let e = t.events(Tick("p1"));
                t.send_together(e);
                let id = t.d.h.ctx.interaction_snapshot(|s| s.clicked).expect("p1 was clicked");
                t.rest();
                t.d.h.ctx.memory_mut(|m| m.request_focus(id));
                t.d.frames(2);
                assert_eq!((t.ticked(), t.d.h.ctx.memory(|m| m.focused())), (vec!["p1".to_string()], Some(id)), "the start");
                t.press(all, one_frame);
                let what = format!("{all:?}, one frame: {one_frame}");
                assert_eq!(
                    (t.asked(), t.ticked()),
                    (asked.iter().map(|s| s.to_string()).collect(), ticked.iter().map(|s| s.to_string()).collect()),
                    "{what}"
                );
            });
        }
    }
}

#[test]
fn kittest_card570_a_key_before_a_click_acts_before_it() {
    // The click ticked p3 first, and p3 went too.
    check(&[DEL, Tick("p3")], &["bin p1"], &["p3"]);
    check(&[ESC, Tick("p3")], &[], &["p3"]);
    check(&[CTRL_A, Tick("p3")], &[], &["p1", "p2", "p4"]);
    check(&[DEL, Right("p3")], &["bin p1"], &["p3"]);
    check(&[C(Key::Z), Tick("p3")], &[], &["p1", "p3"]);
}

#[test]
fn kittest_card570_a_key_after_a_click_acts_after_it() {
    check(&[Tick("p3"), DEL], &["bin p1", "bin p3"], &[]);
    check(&[Click("p3"), DEL], &["bin p1", "bin p3"], &[]);
    check(&[Tick("p1"), DEL], &[], &[]);
    check(&[Tick("p3"), ESC], &[], &[]);
    check(&[Tick("p3"), CTRL_A], &[], &["p1", "p2", "p3", "p4"]);
    check(&[Right("p3"), DEL], &["bin p3"], &[]);
    check(&[Right("p3"), ESC], &[], &["p3"]);
    check(&[Tick("p3"), DEL, CTRL_Z], &["bin p1", "bin p3", "back p3", "back p1"], &[]);
    check(&[DEL, Tick("p3"), DEL], &["bin p1", "bin p3"], &[]);
    check(&[DEL, Tick("p3"), ESC, CTRL_A], &["bin p1"], &["p2", "p3", "p4"]);
}

/// The pictures move up when one goes: the click still counts where the picture was when it was clicked.
#[test]
fn kittest_card570_delete_then_a_click_opens_or_stars_the_picture_clicked() {
    for one_frame in [false, true] {
        alone(move || {
            let mut t = grid(Tab::Favourites);
            t.press(&[Tick("p1")], false);
            t.rest();
            t.press(&[DEL, Click("p3")], one_frame);
            assert_eq!((t.asked(), t.open().as_deref()), (vec!["bin p1".to_string()], Some("p3")), "one frame: {one_frame}");
        });
        alone(move || {
            let mut t = grid(Tab::Favourites);
            t.press(&[Tick("p1")], false);
            t.rest();
            t.press(&[DEL, Star("p3")], one_frame);
            assert_eq!((t.asked(), t.open()), (vec!["bin p1".to_string(), "star p3".to_string()], None), "one frame: {one_frame}");
        });
    }
}

/// Nothing ticked: a key pressed before the click that opens a picture was not for that picture.
#[test]
fn kittest_card570_keys_before_the_click_that_opens_a_picture_are_not_for_it() {
    for key in [Key::Delete, Key::R, Key::F, Key::L, Key::E, Key::Escape, Key::ArrowRight, Key::Space] {
        alone(move || {
            let mut t = grid(Tab::Favourites);
            t.press(&[K(key), Click("p3")], true);
            assert_eq!(t.open().as_deref(), Some("p3"), "{key:?}, then the click: p3 is open");
            assert_eq!(t.d.server.writes().len(), 0, "{key:?}: nothing was done to it");
            let pm = &t.d.home().photos;
            assert!(!pm.pick_busy() && pm.editor.is_none(), "{key:?}: no window over it");
            assert!(pm.viewer.as_ref().is_some_and(|v| !v.playing), "{key:?}: no slideshow");
        });
    }
    // The control: pressed after the click it is for the picture opened.
    alone(|| {
        let mut t = grid(Tab::Favourites);
        t.press(&[Click("p3"), DEL], true);
        assert_eq!(t.asked(), ["bin p3"]);
    });
}

/// Every two of these, in one frame and in two: the same comes out.
#[test]
fn kittest_card570_every_two_keys_give_the_same_in_one_frame_as_in_two() {
    let keys = [DEL, ESC, CTRL_A, CTRL_Z, C(Key::C), C(Key::X), C(Key::V), K(Key::ArrowRight), K(Key::Space)];
    let run = |a: P, b: P, one_frame: bool| {
        std::thread::spawn(move || {
            let mut t = grid(Tab::Favourites);
            t.press(&[Tick("p1")], false);
            t.rest();
            t.press(&[a, b], one_frame);
            format!("{:?} ticked {:?} copied {:?} open {:?}", t.asked(), t.ticked(), t.copied(), t.open())
        })
        .join()
        .unwrap_or_else(|e| std::panic::resume_unwind(e))
    };
    let mut wrong = Vec::new();
    let mut seen = BTreeSet::new();
    for a in keys {
        for b in keys {
            let (two, one) = (run(a, b, false), run(a, b, true));
            seen.insert(two.clone());
            if one != two {
                wrong.push(format!("{a:?}, {b:?}: in one frame {one}, in two {two}"));
            }
        }
    }
    assert!(seen.len() > 8, "the pairs do different things: {seen:?}");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Delete typed in the search box and a click on a picture, in one frame: the box had the key.
#[test]
fn kittest_card570_a_key_typed_in_the_search_box_is_not_for_the_grid() {
    for key in [DEL, ESC, CTRL_A, C(Key::C), CTRL_Z] {
        for click in [true, false] {
            alone(move || {
                let mut t = grid(Tab::Favourites);
                t.press(&[Tick("p1")], false);
                t.rest();
                let c = house::targets(&t.d.h.ctx)["photo-search"].clone();
                let at = egui::pos2(c[0].as_f64().expect("the box") as f32, c[1].as_f64().expect("the box") as f32);
                t.send_together(vec![Event::PointerMoved(at), button(at, PointerButton::Primary, true), button(at, PointerButton::Primary, false)]);
                t.d.frames(4);
                assert!(t.d.h.ctx.text_edit_focused(), "the caret is in the search box");
                let what = format!("{key:?}, with a click: {click}");
                if click {
                    t.press(&[key, Tick("p3")], true);
                    assert_eq!(t.ticked(), ["p1", "p3"], "{what}");
                } else {
                    t.press(&[key], true);
                    assert_eq!(t.ticked(), ["p1"], "{what}");
                }
                assert_eq!((t.asked(), t.copied()), (Vec::new(), Vec::new()), "{what}");
            });
        }
    }
}

/// What was cut in Drive moves with the first Paste, once, and a copy made after that Paste stays.
#[test]
fn kittest_card570_paste_takes_what_was_cut_or_copied_before_it() {
    for one_frame in [false, true] {
        alone(move || {
            let mut t = grid(Tab::Favourites);
            t.press(&[Tick("p1")], false);
            t.rest();
            t.d.home_mut().clipboard = Some((vec![Item::File("p4".into())], true));
            let before = t.d.server.writes().len();
            t.press(&[C(Key::V), C(Key::C)], one_frame);
            let sent: Vec<String> = t.d.server.writes()[before..].iter().map(|r| r.url.clone()).collect();
            assert!(sent.len() == 1 && sent[0].contains("p4") && !sent[0].contains("copy"), "p4 is moved: {sent:?}");
            assert_eq!(t.copied(), [Item::File("p1".into())], "one frame: {one_frame}");
        });
        alone(move || {
            let mut t = grid(Tab::Favourites);
            t.d.home_mut().clipboard = Some((vec![Item::File("p4".into())], true));
            let before = t.d.server.writes().len();
            t.press(&[C(Key::V), C(Key::V)], one_frame);
            assert_eq!((t.d.server.writes().len() - before, t.copied()), (1, Vec::new()), "cut moves once, one frame: {one_frame}");
        });
    }
}

/// By months Ctrl+A waits for the server. Whoever ticks something else meanwhile changed their mind.
#[test]
fn kittest_card570_a_late_select_all_changes_nothing_after_another_choice() {
    let late = |choose: fn(&mut T), ticked: &'static [&'static str]| {
        alone(move || {
            let mut t = grid(Tab::Photos);
            assert!(t.d.home().photos.months.on, "All photos by months");
            *t.hold.borrow_mut() = true;
            t.press(&[CTRL_A], true);
            assert_eq!(t.ticked(), Vec::<String>::new(), "still waiting");
            choose(&mut t);
            t.d.frames(4);
            assert_eq!(t.ticked(), ticked);
            let ids = json!({"all": true, "gen": "1", "ids": ALL, "total": 4});
            assert_eq!(t.d.server.answer_held("api/photos", |_| Reply::Json(200, ids.clone())), 1, "Select all was asked");
            t.d.frames(4);
            assert_eq!(t.ticked(), ticked, "the late answer changes nothing");
        });
    };
    late(|t| t.press(&[Tick("p2")], true), &["p2"]);
    late(|t| t.press(&[Right("p2")], true), &["p2"]);
    late(
        |t| {
            let c = house::targets(&t.d.h.ctx)["photos:day:0"].clone();
            let at = egui::pos2(c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32);
            t.send_together(vec![Event::PointerMoved(at), button(at, PointerButton::Primary, true), button(at, PointerButton::Primary, false)]);
        },
        &["p1", "p2"],
    );
    // The control: nobody chose anything, the answer ticks all.
    alone(|| {
        let mut t = grid(Tab::Photos);
        t.press(&[CTRL_A], true);
        assert_eq!(t.ticked(), ALL);
    });
}

/// The same with the menu open: "Move to bin" takes the picture it was opened on.
#[test]
fn kittest_card570_a_late_select_all_does_not_reach_an_open_menu() {
    let mut t = grid(Tab::Photos);
    *t.hold.borrow_mut() = true;
    t.press(&[CTRL_A], true);
    t.press(&[Right("p2")], true);
    let ids = json!({"all": true, "gen": "1", "ids": ALL, "total": 4});
    assert_eq!(t.d.server.answer_held("api/photos", |_| Reply::Json(200, ids.clone())), 1);
    t.d.frames(4);
    t.d.click_last("Move to bin");
    t.d.frames(4);
    assert_eq!(t.asked(), ["bin p2"]);
}

/// The button goes down on p2's circle, a new picture comes in before it, the button comes up.
#[test]
fn kittest_card570_a_picture_coming_in_during_a_click_moves_no_click_to_its_neighbour() {
    let mut t = grid(Tab::Favourites);
    let at = t.tile("p2").left_top() + vec2(16.0, 16.0);
    t.send_together(vec![Event::PointerMoved(at)]);
    t.send_together(vec![button(at, PointerButton::Primary, true)]);
    t.here.borrow_mut().insert("p0".into());
    let (ctx, store) = (t.d.h.ctx.clone(), t.d.home().store.clone());
    t.d.home_mut().photos.list(&ctx, &store, "bob");
    // A frame of the test is a quarter of a second, and a press of over 0.8 s is no click.
    t.d.frames(1);
    assert_eq!(t.listed(), ["p0", "p1", "p2", "p3", "p4"], "the new one is there");
    t.send_together(vec![button(at, PointerButton::Primary, false)]);
    t.d.frames(4);
    assert_eq!((t.ticked(), t.open()), (vec!["p2".to_string()], None));
}

/// A named place on the screen (house::target).
fn spot(t: &T, name: &str) -> Pos2 {
    let c = house::targets(&t.d.h.ctx)[name].clone();
    egui::pos2(c[0].as_f64().unwrap_or_else(|| panic!("{name} is drawn")) as f32, c[1].as_f64().expect("a place") as f32)
}

fn click_on(at: Pos2) -> Vec<Event> {
    vec![Event::PointerMoved(at), button(at, PointerButton::Primary, true), button(at, PointerButton::Primary, false)]
}

/// Under days: the day whose circle was clicked is ticked, not the one that took its place.
#[test]
fn kittest_card570_delete_then_a_days_circle_ticks_that_day() {
    let mut t = grid(Tab::Photos);
    t.press(&[Tick("p1"), Tick("p2")], false);
    assert_eq!(t.ticked(), ["p1", "p2"]);
    t.rest();
    let day = spot(&t, "photos:day:1");
    let mut e = t.events(DEL);
    e.extend(click_on(day));
    t.send_together(e);
    t.d.frames(6);
    assert_eq!((t.asked(), t.ticked()), (vec!["bin p1".to_string(), "bin p2".to_string()], vec!["p3".to_string()]));
}

/// The Slideshow button starts with the first picture: R and Delete pressed before the click are not for it.
#[test]
fn kittest_card570_keys_before_the_slideshow_button_are_not_for_its_first_picture() {
    let mut t = grid(Tab::Photos);
    let at = spot(&t, "photos:head:slideshow");
    let mut e = t.events(DEL);
    e.extend(t.events(K(Key::R)));
    e.extend(click_on(at));
    t.send_together(e);
    t.d.frames(2);
    assert_eq!(t.open().as_deref(), Some("p1"), "the slideshow is on");
    assert_eq!(t.d.server.writes().len(), 0);
}

/// Delete and a click that goes to another page: what was ticked still goes, and no key acts on the grid from there.
#[test]
fn kittest_card570_delete_then_a_click_on_another_page() {
    let mut t = grid(Tab::Favourites);
    t.press(&[Tick("p1")], false);
    t.rest();
    let at = spot(&t, "photos:menu:view:albums");
    let mut e = t.events(DEL);
    e.extend(click_on(at));
    e.extend(t.events(CTRL_A));
    e.extend(t.events(DEL));
    t.send_together(e);
    t.d.frames(6);
    assert!(t.d.home().photos.alb.tab == Tab::Albums, "Albums is open");
    assert_eq!((t.asked(), t.ticked()), (vec!["bin p1".to_string()], Vec::new()));
    t.press(&[CTRL_A, DEL], false);
    assert_eq!((t.asked(), t.ticked()), (vec!["bin p1".to_string()], Vec::new()), "Albums has no grid");
    t.press(&[CTRL_Z], false);
    assert_eq!(t.asked(), ["bin p1", "back p1"], "Ctrl+Z is for the whole app");
}

/// A page without the grid that still has pictures and ticks behind it (as a person's Faces tab has): the keys
/// take nothing that is not on the screen.
#[test]
fn kittest_card570_ticks_that_are_not_on_the_screen_are_out_of_reach() {
    let mut t = grid(Tab::Favourites);
    t.press(&[Tick("p1")], false);
    t.rest();
    t.d.home_mut().photos.alb.tab = Tab::Albums;
    t.d.frames(3);
    assert_eq!((t.ticked(), t.listed().len()), (vec!["p1".to_string()], 4), "the ticks and pictures are still there");
    t.press(&[C(Key::C), DEL, CTRL_A], true);
    assert_eq!((t.asked(), t.ticked(), t.copied()), (Vec::new(), vec!["p1".to_string()], Vec::new()));
}

/// Escape closes the menu that is open; the ticks stay. The next one is for them.
#[test]
fn kittest_card570_escape_closes_an_open_menu_before_it_clears_the_ticks() {
    let mut t = grid(Tab::Favourites);
    t.press(&[Tick("p1")], false);
    t.press(&[Right("p1")], true);
    assert!(egui::Popup::is_any_open(&t.d.h.ctx), "the menu is open");
    t.press(&[ESC], true);
    assert!(!egui::Popup::is_any_open(&t.d.h.ctx), "Escape closed the menu");
    assert_eq!(t.ticked(), ["p1"]);
    t.press(&[ESC], true);
    assert_eq!(t.ticked(), Vec::<String>::new());
}

/// A key held down: one Delete and one Undo a press.
#[test]
fn kittest_card570_a_held_key_undoes_once() {
    let mut t = grid(Tab::Favourites);
    for id in ["p1", "p2"] {
        t.press(&[Tick(id), DEL], false);
        t.rest();
    }
    let held = |repeat| Event::Key { key: Key::Z, physical_key: None, pressed: true, repeat, modifiers: Modifiers::COMMAND };
    t.send_together(vec![held(false)]);
    t.d.frames(4);
    for _ in 0..3 {
        t.send_together(vec![held(true)]);
        t.d.frames(4);
    }
    assert_eq!(t.asked(), ["bin p1", "bin p2", "back p2"]);
}

/// The Share window opens with a click: a Delete behind that click is not for the pictures under it.
#[test]
fn kittest_card570_a_key_after_the_click_that_opens_a_window_stays_off_the_grid() {
    let mut t = grid(Tab::Favourites);
    t.press(&[Tick("p1")], false);
    t.press(&[Right("p1")], true);
    let menu = house::targets(&t.d.h.ctx)["menu:area"].clone();
    assert!(menu[0].is_number(), "the menu is drawn");
    use egui_kittest::kittest::Queryable;
    let at = t.d.h.get_by_label("Move to Locked folder…").rect().center();
    t.send_together(vec![Event::PointerMoved(at)]);
    let mut e = vec![button(at, PointerButton::Primary, true), button(at, PointerButton::Primary, false)];
    e.extend(t.events(DEL));
    t.send_together(e);
    t.d.frames(4);
    t.d.expect_text("Move to Locked folder?");
    assert_eq!((t.asked(), t.ticked()), (Vec::new(), vec!["p1".to_string()]));
}

/// Alt+/ and Ctrl+/ open the command search: what is pressed after them is for its box, not for the pictures behind it.
#[test]
fn kittest_card570_keys_after_the_one_that_opens_the_command_search_are_for_its_box() {
    for open in [Modifiers::ALT, Modifiers::COMMAND] {
        for one_frame in [false, true] {
            alone(move || {
                let mut t = grid(Tab::Favourites);
                t.press(&[Tick("p1")], false);
                t.rest();
                let slash = |pressed| Event::Key { key: Key::Slash, physical_key: None, pressed, repeat: false, modifiers: open };
                let mut e = vec![slash(true), slash(false)];
                if !one_frame {
                    t.send_together(std::mem::take(&mut e));
                    t.d.frames(4);
                }
                e.extend([CTRL_A, DEL, CTRL_Z].iter().flat_map(|p| t.events(*p)));
                t.send_together(e);
                t.d.frames(8);
                let what = format!("{open:?}, one frame: {one_frame}");
                assert!(t.d.home().finder.palette.is_open(), "{what}: the search is open");
                assert_eq!((t.asked(), t.ticked()), (Vec::new(), vec!["p1".to_string()]), "{what}");
            });
        }
    }
}

/// Paste goes into the folder that was open when it was pressed; the clipboard's answer comes a moment later.
#[test]
fn kittest_card570_paste_goes_into_the_folder_it_was_pressed_in() {
    let mut t = grid(Tab::Photos);
    t.d.home_mut().clipboard = Some((vec![Item::File("p4".into())], false));
    let before = t.d.server.writes().len();
    let e = t.events(C(Key::V));
    t.send_together(e);
    assert_eq!(t.d.server.writes().len(), before, "the clipboard has not answered yet");
    let ctx = t.d.h.ctx.clone();
    t.d.home_mut().photo_filter_folder(&ctx, "bob/Judge", false);
    assert_eq!(t.d.home().photo_folder().as_deref(), Some("bob/Judge"), "another folder is open");
    t.d.frames(4);
    let sent: Vec<String> = t.d.server.writes()[before..].iter().map(|r| r.url.clone()).collect();
    assert_eq!(sent, ["api/files/p4/copy?folder=bob"]);
}

/// Double-click opens a picture while others are ticked: Delete there is for that picture, the ticks stay behind it.
#[test]
fn kittest_card570_keys_over_an_open_picture_leave_the_ticks_behind_it_alone() {
    let mut t = grid(Tab::Favourites);
    t.press(&[Tick("p1")], false);
    t.rest();
    t.d.home_mut().photos.viewer = Some(super::viewer::Viewer::new(2, 4));
    t.d.frames(4);
    assert_eq!(t.open().as_deref(), Some("p3"), "p3 is open over the ticked p1");
    t.press(&[DEL], true);
    assert_eq!(t.asked(), ["bin p3"]);
    assert!(t.d.home().photos.pics.iter().any(|p| p.id == "p1"), "p1 is still listed");
}

/// Many pictures go to the Bin as one job. Ctrl+Z while it runs is for that Delete, not for the one before it.
#[test]
fn kittest_card539_photos_undo_during_a_big_delete_waits_for_it() {
    let ids: Vec<String> = (10..40).map(|n| format!("p{n}")).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let mut t = grid_of(Tab::Favourites, &ids);
    let s = t.d.server.clone();
    s.on(Method::Post, "api/files/batch", json!({"job": "j1"}));
    s.on_fn(Method::Get, "api/files/batch/j1", |_| Reply::Hold);
    t.press(&[Tick("p10"), DEL], false);
    t.rest();
    assert_eq!(t.asked(), ["bin p10"]);
    t.press(&[CTRL_A, DEL, CTRL_Z], true);
    t.d.frames(8);
    let sent = |t: &T| -> Vec<String> {
        let w = t.d.server.writes();
        w.iter()
            .filter(|r| r.path() == "api/files/batch")
            .map(|r| serde_json::from_slice::<Json>(r.body.as_deref().unwrap_or(b"{}")).unwrap()["op"].as_str().unwrap_or("").to_string())
            .collect()
    };
    assert_eq!(sent(&t), ["bin"], "the job is on its way");
    assert_eq!(t.asked(), ["bin p10"], "the earlier picture stays in the Bin");
    let results: Vec<Json> =
        ids[1..].iter().map(|i| json!({"id": i, "bin": format!("{i}.jpg"), "original": format!("bob/Judge/{i}.jpg"), "space": "bob"})).collect();
    let done = json!({"job": "j1", "op": "bin", "state": "done", "total": 29, "done": 29, "results": results, "failed": []});
    assert_eq!(s.answer_held("api/files/batch/j1", |_| Reply::Json(200, done.clone())), 1);
    t.d.frames(8);
    assert_eq!((sent(&t), t.asked()), (vec!["bin".to_string(), "restore".to_string()], vec!["bin p10".to_string()]), "then exactly those come back");
}

/// p1 and p2 went to the Bin a moment ago and stay there; `act` sends requests to `path` that are not answered
/// yet, and Ctrl+Z comes at once. `n` requests that are all `undone` follow once they are answered.
fn early(path: &'static str, answered: Json, act: impl FnOnce(&mut T), n: usize, undone: impl Fn(&super::driver::Req) -> bool) {
    let mut t = grid(Tab::Favourites);
    let hold = Rc::new(RefCell::new(true));
    let (h, a) = (hold.clone(), answered.clone());
    t.d.server.on_fn(Method::Post, path, move |_| if *h.borrow() { Reply::Hold } else { Reply::Json(200, a.clone()) });
    t.press(&[Tick("p1"), DEL], false);
    t.rest();
    act(&mut t);
    t.d.frames(1);
    let sent = t.d.server.writes().len();
    t.press(&[CTRL_Z], true);
    assert!(sent > 1, "the action is on its way");
    assert_eq!(t.d.server.writes().len(), sent, "Undo waits; the picture binned before stays there: {:?}", t.asked());
    *hold.borrow_mut() = false;
    assert!(t.d.server.answer_held("api/", |_| Reply::Json(200, answered.clone())) > 0);
    t.d.frames(8);
    let more: Vec<_> = t.d.server.writes().split_off(sent);
    assert!(
        more.len() == n && more.iter().all(undone),
        "then exactly that is undone, all of it: {:?}",
        more.iter().map(|r| &r.url).collect::<Vec<_>>()
    );
    assert!(!t.asked().iter().any(|a| a.starts_with("back")), "{:?}", t.asked());
}

#[test]
fn kittest_card539_photos_undo_of_a_star_waits_until_every_star_is_answered() {
    let star = |t: &mut T| t.d.home_mut().photos.out.push(super::photos::Out::Star(vec!["p2".into(), "p3".into(), "p4".into()], String::new()));
    early("api/files/*", json!({"ok": true}), star, 3, |r| r.path().ends_with("/star") && r.body.as_deref() == Some(b"{\"on\":true}"));
}

#[test]
fn kittest_card539_photos_undo_of_a_turn_waits_until_every_picture_is_turned() {
    let turn = |t: &mut T| {
        let (ctx, store) = (t.d.h.ctx.clone(), t.d.home().store.clone());
        t.d.home_mut().photos.rotate(&ctx, &store, vec!["p2".into(), "p3".into()], true);
    };
    early("api/photos/rotate/*", json!({"etag": "e1"}), turn, 2, |r| {
        r.path().starts_with("api/photos/rotate/") && r.body.as_deref() == Some(b"{\"dir\":\"right\"}")
    });
}

#[test]
fn kittest_card539_photos_undo_of_add_to_album_waits_for_the_albums_answer() {
    let add = |t: &mut T| {
        let (ctx, store) = (t.d.h.ctx.clone(), t.d.home().store.clone());
        let album = super::photos::albums::Card { id: "a1".into(), name: "Trip".into(), ..Default::default() };
        t.d.home_mut().photos.add_to(&ctx, &store, &album, vec!["p2".into(), "p3".into()]);
    };
    early("api/photos/albums/*", json!({"added": 2, "ids": ["p2", "p3"]}), add, 1, |r| r.path() == "api/photos/albums/a1/remove");
}

/// The server took one of the two out (the other had gone before): Undo is for that one, and says it is an Undo.
#[test]
fn kittest_photos_undo_of_remove_from_album_asks_for_what_the_server_took_out() {
    let remove = |t: &mut T| {
        let (ctx, store) = (t.d.h.ctx.clone(), t.d.home().store.clone());
        let photos = &mut t.d.home_mut().photos;
        photos.alb.tab = Tab::Albums;
        photos.alb.open = Some(super::photos::albums::Card { id: "a1".into(), name: "Trip".into(), ..Default::default() });
        photos.act(&ctx, &store, super::photos::Act::Remove, vec!["p2".into(), "p3".into()], None);
        photos.alb.open = None;
        photos.alb.tab = Tab::Favourites;
    };
    early("api/photos/albums/*", json!({"id": "a1", "ids": ["p2"]}), remove, 1, |r| {
        let body = r.body.as_deref().and_then(|b| serde_json::from_slice::<Json>(b).ok());
        r.path() == "api/photos/albums/a1/add" && body == Some(json!({"files": ["p2"], "undo": true}))
    });
}

/// Adds p2 to the album bob shares.
fn add_to_bobs(t: &mut T) {
    let (ctx, store) = (t.d.h.ctx.clone(), t.d.home().store.clone());
    let album = super::photos::albums::Card { id: "a1".into(), name: "Trip".into(), owner: "bob".into(), ..Default::default() };
    t.d.home_mut().photos.add_to(&ctx, &store, &album, vec!["p2".into()]);
}

/// Undo after adding to somebody else's album goes to that album.
#[test]
fn kittest_photos_undo_of_adding_to_anothers_album_goes_to_that_album() {
    let answer = json!({"id": "a1", "name": "Trip", "added": 1, "ids": ["p2"], "note": null});
    early("api/photos/albums/*", answer, add_to_bobs, 1, |r| r.path() == "api/photos/albums/bob/a1/remove");
}

/// And so does "Open album" in the note.
#[test]
fn kittest_photos_open_album_after_adding_to_anothers_album_opens_that_album() {
    let mut t = grid(Tab::Favourites);
    t.d.server.on(Method::Post, "api/photos/albums/*", json!({"id": "a1", "name": "Trip", "added": 1, "ids": ["p2"], "note": null}));
    add_to_bobs(&mut t);
    t.d.frames(4);
    let album = t.d.home().photos.pick.note.clone().and_then(|n| n.album).expect("a note with its album");
    assert_eq!((album.key().as_str(), album.name.as_str()), ("bob/a1", "Trip"));
}

/// What the server says about the added pictures stands in the note, which then stays longer.
#[test]
fn kittest_photos_adding_to_an_album_shows_what_the_server_says_about_the_pictures() {
    let mut t = grid(Tab::Favourites);
    let mut said = |note: serde_json::Value| {
        t.d.server.on(Method::Post, "api/photos/albums/*", json!({"id": "a1", "name": "Trip", "added": 1, "ids": ["p2"], "note": note}));
        let (ctx, store) = (t.d.h.ctx.clone(), t.d.home().store.clone());
        let album = super::photos::albums::Card { id: "a1".into(), name: "Trip".into(), ..Default::default() };
        t.d.home_mut().photos.add_to(&ctx, &store, &album, vec!["p2".into()]);
        t.d.frames(4);
        let n = t.d.home().photos.pick.note.clone().expect("a note");
        assert!(n.undo.is_some());
        (n.text.clone(), n.left(&ctx))
    };
    let (plain, short) = said(json!(null));
    let (told, long) = said(json!("Only some people see it."));
    assert_eq!((plain.as_str(), told.as_str()), ("Added 1 to Trip", "Added 1 to Trip. Only some people see it."));
    assert!(long > short + 6.0, "{short} and {long}");
}

/// The note of an earlier action must not stand there with its Undo while a delete is on its way.
#[test]
fn kittest_card539_photos_a_delete_takes_the_older_note_away() {
    let mut t = grid(Tab::Favourites);
    t.d.server.on(Method::Post, "api/files/p2/star", json!({"ok": true}));
    t.d.home_mut().photos.out.push(super::photos::Out::Star(vec!["p2".into()], String::new()));
    t.d.frames(4);
    assert!(t.d.home().photos.pick.note.is_some(), "the star's note is up");
    t.d.server.on_fn(Method::Delete, "api/files/p1", |_| Reply::Hold);
    t.d.home_mut().photos.out.push(super::photos::Out::Delete(vec!["p1".into()], 1, 0));
    t.d.frames(2);
    assert!(t.d.home().photos.pick.note.is_none());
}

// ---- From the independent review.

fn click_target(t: &mut T, name: &str) {
    let all = house::targets(&t.d.h.ctx);
    let c = all.get(name).unwrap_or_else(|| panic!("no {name}: {:?}", all)).clone();
    t.d.click_at(egui::pos2(c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32));
    t.d.frames(4);
}

/// Pictures are turned (it takes a moment); meanwhile one is starred. Then the note says "Rotated left  Undo".
#[test]
fn kittest_card539_photos_undo_in_the_note_about_a_turn_undoes_the_turn() {
    let mut t = grid(Tab::Favourites);
    let hold = Rc::new(RefCell::new(true));
    let h = hold.clone();
    t.d.server.on_fn(Method::Post, "api/photos/rotate/*", move |_| if *h.borrow() { Reply::Hold } else { Reply::Json(200, json!({"etag": "e1"})) });
    t.d.server.on(Method::Post, "api/files/*", json!({"ok": true}));
    let (ctx, store) = (t.d.h.ctx.clone(), t.d.home().store.clone());
    t.d.home_mut().photos.rotate(&ctx, &store, vec!["p2".into(), "p3".into()], true);
    t.d.frames(2);
    t.d.home_mut().photos.out.push(super::photos::Out::Star(vec!["p4".into()], String::new()));
    t.d.frames(4);
    *hold.borrow_mut() = false;
    assert_eq!(t.d.server.answer_held("api/photos/rotate", |_| Reply::Json(200, json!({"etag": "e1"}))), 2);
    t.d.frames(4);
    assert_eq!(t.d.home().photos.pick.note.as_ref().map(|n| (n.text.clone(), n.undo.is_some())), Some(("Rotated left".to_string(), true)));
    let before = t.d.server.writes().len();
    click_target(&mut t, "message:undo");
    let sent: Vec<String> = t.d.server.writes().split_off(before).iter().map(|r| r.path().to_string()).collect();
    assert!(sent.len() == 2 && sent.iter().all(|p| p.starts_with("api/photos/rotate/")), "Undo beside \"Rotated left\" sent {sent:?}");
}

/// p1 is a favourite already, p2 is not. Star both, Undo: p1 stays a favourite.
#[test]
fn kittest_card539_photos_undo_of_a_star_leaves_the_ones_that_were_starred_before() {
    let mut t = grid(Tab::Photos);
    t.d.server.on(Method::Post, "api/files/*", json!({"ok": true}));
    for p in t.d.home_mut().photos.pics.iter_mut().filter(|p| p.id == "p2") {
        p.starred = false;
    }
    t.d.home_mut().photos.out.push(super::photos::Out::Star(vec!["p1".into(), "p2".into()], String::new()));
    t.d.frames(4);
    let before = t.d.server.writes().len();
    t.press(&[CTRL_Z], true);
    let off: Vec<String> = t.d.server.writes().split_off(before).iter().map(|r| r.path().to_string()).collect();
    assert_eq!(off, ["api/files/p2/star"], "only what this action starred");
}

/// "Remove from album" is still on its way when Ctrl+Z comes: the "put back" must not overtake it.
#[test]
fn kittest_card539_photos_undo_of_remove_from_album_waits_for_the_answer() {
    let mut t = grid(Tab::Favourites);
    t.d.server.on_fn(Method::Post, "api/photos/albums/*", |_| Reply::Hold);
    let (ctx, store) = (t.d.h.ctx.clone(), t.d.home().store.clone());
    let album = super::photos::albums::Card { id: "a1".into(), name: "Trip".into(), ..Default::default() };
    t.d.home_mut().photos.alb.tab = Tab::Albums;
    t.d.home_mut().photos.alb.open = Some(album);
    t.d.home_mut().photos.act(&ctx, &store, super::photos::Act::Remove, vec!["p2".into()], None);
    t.d.frames(2);
    t.d.home_mut().photos.alb.open = None;
    t.d.home_mut().photos.alb.tab = Tab::Favourites;
    t.press(&[CTRL_Z], true);
    let sent: Vec<String> = t.d.server.writes().iter().map(|r| r.path().to_string()).collect();
    assert_eq!(sent, ["api/photos/albums/a1/remove"], "nothing may be sent before the first is answered");
}

/// The bar of a big delete in Photos has Cancel, then Undo; the note about a star must not lie over it.
#[test]
fn kittest_card539_photos_note_does_not_cover_the_job_bar() {
    let ids: Vec<String> = (10..40).map(|n| format!("p{n}")).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let mut t = grid_of(Tab::Favourites, &ids);
    t.d.server.on(Method::Post, "api/files/batch", json!({"job": "j1"}));
    t.d.server.on_fn(Method::Get, "api/files/batch/j1", |_| Reply::Hold);
    t.d.server.on(Method::Post, "api/files/*", json!({"ok": true}));
    t.press(&[CTRL_A, DEL], false);
    t.d.home_mut().photos.out.push(super::photos::Out::Star(vec!["p10".into()], String::new()));
    t.d.frames(4);
    assert!(house::targets(&t.d.h.ctx).get("message-bar").is_some(), "the note is up");
    let drawn = |id: &str| t.d.h.ctx.memory(|m| m.area_rect(egui::Id::unique(id))).unwrap_or_else(|| panic!("{id} isn't drawn"));
    let (note, bar) = (drawn("starbase_message_bar"), drawn("starbase_job_bar"));
    // Compared by height: whether they meet sideways depends on how wide the window is.
    assert!(note.bottom() <= bar.top(), "the note {note:?} lies over the bar {bar:?}");
}

/// A turn, adding to an album or taking out of one whose answer is lost: Ctrl+Z says so, and is not for the star before it.
/// One page for each: a second one in the same test draws a picture before its fonts are there.
fn answer_lost(what: &str) {
    let mut t = grid(Tab::Favourites);
    t.d.server.on(Method::Post, "api/files/*", json!({"ok": true}));
    t.d.server.on_fn(Method::Post, "api/photos/*", |_| Reply::Fail("connection lost".into()));
    t.d.home_mut().photos.out.push(super::photos::Out::Star(vec!["p4".into()], String::new()));
    t.d.frames(4);
    let (ctx, store) = (t.d.h.ctx.clone(), t.d.home().store.clone());
    let album = super::photos::albums::Card { id: "a1".into(), name: "Trip".into(), ..Default::default() };
    let photos = &mut t.d.home_mut().photos;
    match what {
        "turn" => photos.rotate(&ctx, &store, vec!["p2".into()], true),
        "add" => photos.add_to(&ctx, &store, &album, vec!["p2".into()]),
        _ => {
            photos.alb.tab = Tab::Albums;
            photos.alb.open = Some(album);
            photos.act(&ctx, &store, super::photos::Act::Remove, vec!["p2".into()], None);
            photos.alb.open = None;
            photos.alb.tab = Tab::Favourites;
        }
    }
    t.d.frames(4);
    let before = t.d.server.writes().len();
    t.press(&[CTRL_Z], true);
    let sent: Vec<String> = t.d.server.writes().split_off(before).iter().map(|r| r.path().to_string()).collect();
    assert!(sent.is_empty(), "{what}: sent {sent:?}");
    let note = t.d.home().note_text().map(str::to_string);
    assert!(note.as_ref().is_some_and(|n| n.starts_with("That can't be undone from here. It isn't known how that ended")), "{what}: {note:?}");
}

#[test]
fn kittest_card539_photos_ctrl_z_after_a_turn_whose_answer_is_lost_says_so() {
    answer_lost("turn");
}

#[test]
fn kittest_card539_photos_ctrl_z_after_adding_to_an_album_whose_answer_is_lost_says_so() {
    answer_lost("add");
}

#[test]
fn kittest_card539_photos_ctrl_z_after_taking_out_of_an_album_whose_answer_is_lost_says_so() {
    answer_lost("remove");
}

/// Card 570: Delete in an opened picture and Undo, by the key or by the button on the note, over the real requests: the
/// picture that came back is open again.
#[test]
fn kittest_card570_undo_in_the_viewer_opens_the_picture_that_came_back() {
    for by_button in [false, true] {
        for tab in [Tab::Favourites, Tab::Photos] {
            alone(move || {
                let mut t = grid(tab);
                t.d.home_mut().photos.viewer = Some(super::viewer::Viewer::new(1, 4));
                t.d.frames(4);
                let (was, what) = (t.open().expect("open"), format!("the button: {by_button}"));
                t.press(&[DEL], true);
                assert_eq!(t.asked(), [format!("bin {was}")], "{what}");
                assert!(t.open().is_some_and(|o| o != was), "{what}: the next one is open");
                if by_button {
                    let at = house::targets(&t.d.h.ctx)["message:undo"].clone();
                    let at = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
                    t.send_together([true, false].map(|down| button(at, PointerButton::Primary, down)).to_vec());
                } else {
                    t.press(&[CTRL_Z], true);
                }
                t.rest();
                assert_eq!(t.asked().last(), Some(&format!("back {was}")), "{what}");
                assert_eq!(t.open(), Some(was), "{what}");
            });
        }
    }
}

/// Bob's pictures with p1 binned in the viewer, p2 open, and putting back answered only when the test says so.
fn binned_p1() -> T {
    let mut t = grid(Tab::Photos);
    t.d.server.on(Method::Post, "api/files/*", json!({"ok": true}));
    t.d.server.on_fn(Method::Post, "api/bin/restore", |_| Reply::Hold);
    t.d.home_mut().photos.viewer = Some(super::viewer::Viewer::new(0, 4));
    t.d.frames(4);
    t.press(&[DEL], true);
    t.d.frames(6);
    assert_eq!((t.asked(), t.open().as_deref()), (vec!["bin p1".to_string()], Some("p2")));
    t
}

impl T {
    /// The server puts p1 back, or refuses; the list with p1 in it comes either way (somebody else put it back then).
    fn answer_back(&mut self, refused: bool) {
        self.here.borrow_mut().insert("p1".into());
        let answer = if refused { json!({"error": "It isn't in the Bin any more."}) } else { json!({"ok": true}) };
        assert_eq!(self.d.server.answer_held("api/bin/restore", |_| Reply::Json(if refused { 409 } else { 200 }, answer.clone())), 1);
        self.d.frames(4);
        let (ctx, store) = (self.d.h.ctx.clone(), self.d.home().store.clone());
        let folder = self.d.home().photos.folder.clone().unwrap_or_default();
        self.d.home_mut().photos.list(&ctx, &store, &folder);
        self.rest();
        assert!(self.listed().contains(&"p1".to_string()), "p1 is listed again");
    }
}

/// Undo of something else never moves the viewer: p1 is still being put back when an arrow, a star and Undo of the star come.
#[test]
fn kittest_card570_undo_of_a_star_does_not_open_the_picture_put_back_before() {
    let mut t = binned_p1();
    t.press(&[CTRL_Z], true);
    t.press(&[K(Key::ArrowRight)], true);
    t.press(&[K(Key::F)], true);
    t.press(&[CTRL_Z], true);
    assert_eq!(t.open().as_deref(), Some("p3"));
    t.answer_back(false);
    assert_eq!(t.asked(), ["bin p1", "back p1", "star p3", "star p3"], "both Undos were done");
    assert_eq!(t.open().as_deref(), Some("p3"), "the picture with the star stays open");
}

/// An Undo the server refused is over: the picture coming back some other way later moves nothing.
#[test]
fn kittest_card570_a_refused_undo_moves_nothing_later() {
    let mut t = binned_p1();
    t.press(&[CTRL_Z], true);
    t.answer_back(true);
    assert_eq!(t.open().as_deref(), Some("p2"));
}

/// The Undo button beside the message, clicked while p2 is in the editor: p2 is still the open one when the editor closes.
#[test]
fn kittest_card570_undo_clicked_in_the_editor_moves_nothing_afterwards() {
    let mut t = binned_p1();
    t.press(&[K(Key::E)], true);
    assert!(t.d.home().photos.editor.is_some(), "the editor is open");
    let at = house::targets(&t.d.h.ctx)["message:undo"].clone();
    let at = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
    t.send_together([true, false].map(|down| button(at, PointerButton::Primary, down)).to_vec());
    t.d.frames(4);
    assert_eq!(t.asked(), ["bin p1", "back p1"], "the click was an Undo");
    t.d.home_mut().photos.editor = None;
    t.d.frames(2);
    t.answer_back(false);
    assert_eq!(t.open().as_deref(), Some("p2"));
}

/// Card 349: a page before the server answers a turn with a yes or a no: nothing is called turned, no Undo.
#[test]
fn s349j_a_turn_answered_by_a_page_is_not_called_done() {
    let html = "<html>Sign in</html>";
    // The last one: a gateway that answers in JSON, without the etag the server always sends with a turn.
    for (code, body) in [(200, html), (201, html), (403, html), (404, html), (200, r#"{"login":"needed"}"#)] {
        // One home screen a thread: a second one in the same starts in the dark look Photos left, before its fonts.
        std::thread::spawn(move || {
            let mut t = grid(Tab::Favourites);
            egui_extras::install_image_loaders(&t.d.h.ctx);
            t.d.frames(1);
            t.d.server.on_fn(Method::Post, "api/photos/rotate/*", move |_| Reply::Bytes(code, body.as_bytes().to_vec()));
            let (ctx, store) = (t.d.h.ctx.clone(), t.d.home().store.clone());
            t.d.home_mut().photos.rotate(&ctx, &store, vec!["p2".into()], true);
            t.d.frames(4);
            assert!(t.d.home().photos.pick.note.is_none(), "{code} {body}: no note with Undo");
            let e = t.d.home().photos.error.clone().unwrap_or_default();
            assert!(e.starts_with("Couldn't turn the picture: something other than Starbase"), "{code} {body}: {e}");
        })
        .join()
        .unwrap();
    }
}

/// Card 349: the turn was real, its Undo is answered by a page: it must not say Undone.
#[test]
fn s349j_the_undo_of_a_turn_answered_by_a_page_is_not_called_done() {
    let mut t = grid(Tab::Favourites);
    let page = Rc::new(RefCell::new(false));
    let p = page.clone();
    t.d.server.on_fn(Method::Post, "api/photos/rotate/*", move |_| {
        if *p.borrow() { Reply::Bytes(200, b"<html>Sign in</html>".to_vec()) } else { Reply::Json(200, json!({"etag": "e1"})) }
    });
    let (ctx, store) = (t.d.h.ctx.clone(), t.d.home().store.clone());
    t.d.home_mut().photos.rotate(&ctx, &store, vec!["p2".into()], true);
    t.d.frames(4);
    *page.borrow_mut() = true;
    click_target(&mut t, "message:undo");
    let said = t.d.home().undo.note.as_ref().map(|n| n.text.clone()).unwrap_or_default();
    assert!(!said.starts_with("Undone"), "it says {said:?}, and nothing was turned back");
}
