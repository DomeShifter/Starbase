//! Card 45: the detailed world map in Places and the Info panel, through the real request
//! dispatcher and the real drawing (no browser, no GPU). The fake server holds each answer until
//! the test gives it.
use super::finemap::Look;
use super::*;
use crate::store::{Done, Store};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct Held {
    calls: RefCell<Vec<(String, Option<Done>)>>,
}

impl Store for Held {
    fn call(&self, _: &egui::Context, _: Method, url: &str, _: Option<Vec<u8>>, done: Done) {
        self.calls.borrow_mut().push((url.to_string(), Some(done)));
    }
    fn open(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn new_file(&self, _: &str, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn pick_files(&self, _: crate::store::GotFile) {}
    fn download(&self, _: &str, _: &[u8]) -> Result<(), String> {
        Ok(())
    }
    fn setting(&self, _: &str) -> Option<String> {
        None
    }
    fn set_setting(&self, _: &str, _: &str) {}
    fn has_photos(&self) -> bool {
        true
    }
}

const SCREEN: egui::Vec2 = egui::vec2(1280.0, 900.0);

struct Rig {
    ctx: egui::Context,
    store: Backend,
    held: Rc<Held>,
    pm: PhotoMode,
    t: f64,
    events: Vec<egui::Event>,
    opened: Vec<String>,
}

fn picture() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(512, 512, image::Rgb([50, 60, 70])).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

impl Rig {
    fn new() -> Rig {
        let held = Rc::new(Held::default());
        Rig { ctx: egui::Context::default(), store: Backend(held.clone()), held, pm: PhotoMode::default(), t: 10.0, events: vec![], opened: vec![] }
    }

    /// A rig whose server has map `v` and one picture at `gps`.
    fn with_map(v: &str, gps: (f64, f64)) -> Rig {
        let mut r = Rig::new();
        r.frame();
        r.answer(
            "api/photos/places",
            200,
            &json!({"photos": [{"id": "p1", "name": "a.jpg", "state": "ready", "width": 3, "height": 2, "gps": {"lat": gps.0, "lon": gps.1}}]}),
        );
        r.answer("api/photos/map", 200, &state(v));
        r.frame();
        r
    }

    fn draw(&mut self, what: impl FnMut(&mut PhotoMode, &mut egui::Ui, &Backend)) {
        self.t += 0.016;
        let input = egui::RawInput {
            time: Some(self.t),
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
            events: std::mem::take(&mut self.events),
            ..Default::default()
        };
        let (pm, store, mut what) = (&mut self.pm, &self.store, what);
        let mut out = self.ctx.run_ui(input, |ui| {
            pm.logic(&ui.ctx().clone(), store, None);
            what(pm, ui, store);
        });
        out.textures_delta.clear();
        for c in &out.platform_output.commands {
            if let egui::OutputCommand::OpenUrl(o) = c {
                self.opened.push(o.url.clone());
            }
        }
    }

    fn frame(&mut self) {
        self.draw(|pm, ui, store| pm.map_ui(ui, store));
    }

    /// Requests not answered yet whose address starts so.
    fn open(&self, start: &str) -> Vec<String> {
        self.held.calls.borrow().iter().filter(|c| c.1.is_some() && c.0.starts_with(start)).map(|c| c.0.clone()).collect()
    }
    fn ever(&self, start: &str) -> usize {
        self.held.calls.borrow().iter().filter(|c| c.0.starts_with(start)).count()
    }

    /// Answers every open request whose address starts so, as the network would: outside a frame.
    fn answer_raw(&self, start: &str, status: u16, body: &[u8]) -> usize {
        let done: Vec<Done> = self.held.calls.borrow_mut().iter_mut().filter(|c| c.0.starts_with(start)).filter_map(|c| c.1.take()).collect();
        let n = done.len();
        done.into_iter().for_each(|d| d(Ok((status, body.to_vec()))));
        n
    }
    fn answer(&self, start: &str, status: u16, v: &Json) -> usize {
        self.answer_raw(start, status, v.to_string().as_bytes())
    }

    /// Answers pictures and names until the view is complete.
    fn load(&mut self, v: &str, names: &Json) {
        let png = picture();
        for _ in 0..3000 {
            for u in self.open(&format!("api/photos/map/{v}/")) {
                if u.ends_with(".names") {
                    self.answer(&u, 200, names)
                } else {
                    self.answer_raw(&u, 200, &png)
                };
            }
            self.frame();
            let seen = self.pm.map.fine.seen;
            if seen.0 > 0 && seen.0 == seen.1 && self.open("api/photos/map/").is_empty() {
                self.frame();
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("the view never filled: {:?}", self.pm.map.fine.seen);
    }

    fn fine(&self) -> Json {
        self.pm.map.test_state()["fine"].clone()
    }
}

fn state(v: &str) -> Json {
    json!({"map": {"version": v, "level": 6, "name": "Cities", "credit": "© OpenStreetMap", "link": "https://www.openstreetmap.org/copyright", "sizes": [512, 640]}})
}

const HERE: (f64, f64) = (52.0, 0.4);

/// 202: the server is busy. The same picture is asked for again, after a moment and not before,
/// and then it shows.
#[test]
fn a_busy_server_is_asked_again_a_little_later() {
    let mut r = Rig::with_map("aa-1", HERE);
    let first = r.open("api/photos/map/aa-1/");
    assert!(!first.is_empty() && first.len() <= 4, "a few at a time: {first:?}");
    let n = r.answer("api/photos/map/aa-1/", 202, &json!({"busy": true}));
    assert_eq!(n, first.len());
    let one = &first[0];
    r.frame();
    assert_eq!(r.ever(one), 1, "not at once");
    r.t += RETRY + 0.1;
    // The others are in the way until they are answered.
    for _ in 0..40 {
        r.answer("api/photos/map/aa-1/", 200, &json!({"names": []}));
        r.frame();
    }
    assert_eq!(r.ever(one), 2, "asked again");
    r.load("aa-1", &json!({"names": []}));
}

/// 409: the map was replaced. The state is asked for once, whatever number of pictures say so;
/// after that only the new map's pictures are asked for.
#[test]
fn a_replaced_map_is_asked_about_once_and_its_old_pictures_go() {
    let mut r = Rig::with_map("aa-1", HERE);
    r.load("aa-1", &json!({"names": []}));
    assert!(r.fine()["bytes"].as_u64() > Some(0));
    r.pm.map.zoom += 1.0;
    r.frame();
    assert!(r.answer("api/photos/map/aa-1/", 409, &json!({"error": "another"})) > 1);
    r.frame();
    r.answer("api/photos/map/aa-1/", 409, &json!({"error": "another"}));
    r.frame();
    let asked = |r: &Rig| r.held.calls.borrow().iter().filter(|c| c.0 == "api/photos/map").count();
    assert_eq!(asked(&r), 2, "once at the start, once now");
    let before = r.ever("api/photos/map/aa-1/");
    r.answer("api/photos/map/aa-1/", 409, &json!({}));
    r.answer("api/photos/map", 200, &state("bb-1"));
    r.frame();
    assert_eq!(r.fine()["version"], "bb-1");
    assert_eq!(r.fine()["bytes"], 0, "the old map's pictures are gone");
    r.load("bb-1", &json!({"names": []}));
    assert!(r.ever("api/photos/map/aa-1/") <= before, "the old map isn't asked any more");
    assert_eq!(asked(&r), 2);
}

/// A server without the map, or from before it: the built-in map, as it was, and no request more.
#[test]
fn without_a_map_file_the_built_in_map_stays() {
    for (status, body) in [(200, json!({"map": null})), (404, json!({"error": "not found"}))] {
        let mut r = Rig::new();
        r.frame();
        r.answer("api/photos/map", status, &body);
        for _ in 0..3 {
            r.t += 100.0;
            r.frame();
        }
        assert_eq!(r.ever("api/photos/map"), 1, "{status}: one question");
        assert!(r.pm.map.fine.info.is_none() && r.pm.map.fine.credit.is_none());
        r.draw(|pm, ui, store| {
            let at = Rect::from_min_size(pos2(10.0, 10.0), vec2(280.0, 160.0));
            pm.mini_map(ui, store, at, at, 52.0, 0.4);
        });
        assert_eq!(r.ever("api/photos/map/"), 0);
    }
    // No answer at all is asked for again later.
    let mut r = Rig::new();
    r.frame();
    r.answer("api/photos/map", 503, &json!({}));
    r.frame();
    assert_eq!(r.ever("api/photos/map"), 1);
    r.t += 31.0;
    r.frame();
    assert_eq!(r.ever("api/photos/map"), 2);
}

/// Tiles an installer chose (`STARBASE_MAP_TILES`) win over the server's own map.
#[test]
fn an_installers_own_tiles_win() {
    let mut r = Rig::new();
    r.frame();
    r.answer("api/photos/places", 200, &json!({"photos": [], "tiles": {"max_z": 19, "attribution": "Theirs"}}));
    r.answer("api/photos/map", 200, &json!({"map": null}));
    r.pm.map.zoom = 8.0;
    r.frame();
    r.pm.map.zoom = 8.0;
    r.frame();
    assert!(r.ever("api/photos/tiles/8/") > 0, "their tiles are asked for");
    assert_eq!(r.ever("api/photos/map/"), 0);
}

/// Names never lie over each other or under a picture, and one our fonts can't write is a dot.
#[test]
fn names_keep_apart_and_an_unknown_script_is_a_dot() {
    let mut r = Rig::with_map("aa-1", HERE);
    let town = |i: usize, name: &str| json!({"name": name, "x": (i * 397) % 4096, "y": (i * 211) % 4096, "kind": 2, "rank": i % 13, "from": 1});
    // Far more than there is room for.
    let mut names: Vec<Json> = (0..1200).map(|i| town(i, &format!("Town number {i}"))).collect();
    names.push(json!({"name": "\u{10A00}\u{10A01}", "x": 1, "y": 1, "kind": 2, "rank": 17, "from": 0}));
    r.load("aa-1", &json!({"names": names}));
    let rects: Vec<Rect> = r.fine()["names"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            assert!(n["name"].as_str().unwrap().starts_with("Town"), "a script we can't write is never boxes: {n}");
            let v: Vec<f32> = n["rect"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as f32).collect();
            Rect::from_min_size(pos2(v[0], v[1]), vec2(v[2], v[3]))
        })
        .collect();
    assert!(rects.len() > 10, "names are written: {}", rects.len());
    for (i, a) in rects.iter().enumerate() {
        assert!(!rects[..i].iter().any(|b| a.intersects(*b)), "two names overlap at {a:?}");
    }
    let stacks: Vec<Rect> = r.pm.map.drawn_rects();
    assert!(!stacks.is_empty(), "the picture is on the map");
    assert!(!stacks.iter().any(|s| rects.iter().any(|a| s.intersects(*a))), "a name under a picture");
}

/// Neighbouring pictures share their edge to the pixel, at any zoom, also across the date line.
#[test]
fn pictures_meet_exactly_and_the_world_goes_round() {
    for (zoom, x, ppp) in [(1.3, 0.0, 1.0), (4.0, 0.999, 1.0), (6.37, 0.0001, 1.5), (11.5, 0.5, 2.0), (17.9, 0.9999, 1.25)] {
        let view = Rect::from_min_size(pos2(200.3, 80.7), vec2(1000.0, 700.0));
        let look = Look { view, centre: [x, 0.4], zoom, ppp, whole_names: false };
        let (z, spots) = look.for_test();
        let rects: std::collections::HashMap<_, _> = spots.iter().copied().collect();
        for ((cx, cy), r) in &spots {
            for v in [r.min.x, r.min.y, r.max.x, r.max.y] {
                let p = v * ppp;
                assert!((p - p.round()).abs() < 0.02, "zoom {zoom}: {v} is between two pixels");
            }
            if let Some(n) = rects.get(&(cx + 1, *cy)) {
                assert_eq!(n.min.x, r.max.x, "zoom {zoom}: a gap");
            }
            if let Some(n) = rects.get(&(*cx, cy + 1)) {
                assert_eq!(n.min.y, r.max.y, "zoom {zoom}: a gap");
            }
        }
        let all = spots.iter().map(|s| s.1).reduce(|a, b| a.union(b)).unwrap();
        assert!(all.min.x <= view.min.x && all.max.x >= view.max.x, "zoom {zoom}: the view is covered: {all:?}");
        let side = spots[0].1.width();
        assert!((360.0..=726.0).contains(&side) || z == 0, "zoom {zoom}: a picture is {side} points wide");
        let right = 256.0 * (zoom - z as f32).exp2();
        assert!((side - right).abs() <= 1.01 / ppp, "zoom {zoom}: a picture is {side} points wide instead of {right}, off from the pins");
    }
}

/// Places and the Info panel open where the installed map has something to show (a rural picture on
/// the map of level 6), and the Info panel shows who made the map.
#[test]
fn the_small_map_and_places_open_at_the_zoom_the_map_has() {
    let mut r = Rig::with_map("aa-1", HERE);
    r.frame();
    assert_eq!(r.pm.map.zoom, 9.0, "one picture: not closer than the map is worth");
    r.draw(|pm, ui, store| {
        let at = Rect::from_min_size(pos2(10.0, 10.0), vec2(280.0, 160.0));
        pm.mini_map(ui, store, at, at, 52.0, 0.4);
    });
    assert!(r.held.calls.borrow().iter().any(|c| c.0.starts_with("api/photos/map/aa-1/6/")), "the small map is at zoom 7");
    let c = r.pm.map.fine.credit.expect("the credit");
    assert!(Rect::from_min_size(pos2(10.0, 10.0), vec2(280.0, 160.0)).contains_rect(c), "{c:?}");
    assert_eq!(r.pm.map.zoom, 9.0, "Places keeps its own view");
    r.pm.places_at(52.0, 0.4);
    assert_eq!(r.pm.map.zoom, 8.0);
}

/// The Info panel's map can't be moved, so a name its edge would cut is left out; those that fit stay.
#[test]
fn the_small_map_leaves_out_names_its_edge_would_cut() {
    let at = Rect::from_min_size(pos2(10.0, 10.0), vec2(280.0, 160.0));
    let mut r = Rig::with_map("aa-1", HERE);
    let names: Vec<Json> = (0..400)
        .map(|i| json!({"name": format!("Town number {i}"), "x": (i % 20) * 205, "y": (i / 20) * 205, "kind": 2, "rank": 5, "from": 1}))
        .collect();
    let mut seen = 0;
    // Pictures next to each other: the names are placed again for each.
    for lon in [0.4, 0.45, 0.5] {
        for _ in 0..80 {
            r.draw(|pm, ui, store| {
                pm.mini_map(ui, store, at, at, 52.0, lon);
            });
            for u in r.open("api/photos/map/aa-1/") {
                if u.ends_with(".names") {
                    r.answer(&u, 200, &json!({"names": names}))
                } else {
                    r.answer_raw(&u, 404, b"")
                };
            }
        }
        for n in r.fine()["names"].as_array().unwrap() {
            let v: Vec<f32> = n["rect"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as f32).collect();
            let rect = Rect::from_min_size(pos2(v[0], v[1]), vec2(v[2], v[3]));
            assert!(at.contains_rect(rect), "cut by the edge at {lon}: {n}");
            seen += 1;
        }
    }
    assert!(seen >= 6, "names that fit are written: {seen}");
}

/// The credit is always there, inside the map, and a click opens the page of OpenStreetMap.
#[test]
fn the_credit_is_a_link() {
    let mut r = Rig::with_map("aa-1", HERE);
    for zoom in [0.0, 5.0, 18.0] {
        r.pm.map.zoom = zoom;
        r.frame();
        let c = r.pm.map.fine.credit.expect("the credit shows at every zoom");
        assert!(Rect::from_min_size(egui::Pos2::ZERO, SCREEN).contains_rect(c), "{c:?}");
    }
    let at = r.pm.map.fine.credit.unwrap().center();
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    for e in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]] {
        r.events = e;
        r.frame();
    }
    assert_eq!(r.opened, ["https://www.openstreetmap.org/copyright"]);
}

/// A long walk over the map keeps the memory within bounds.
#[test]
fn pictures_left_behind_are_freed() {
    let mut r = Rig::with_map("aa-1", HERE);
    let mut most = 0;
    for i in 0..12 {
        r.pm.places_at(52.0, i as f64 * 12.0);
        r.load("aa-1", &json!({"names": []}));
        most = most.max(r.pm.map.fine.bytes);
    }
    assert!(most <= (32 + 16) << 20, "{} MB", most >> 20);
    // The ring around the view is read outside the frames: wait until its last picture is in.
    for n in 0.. {
        let before = r.fine()["asking"].as_u64();
        r.frame();
        if before == Some(0) {
            break;
        }
        assert!(n < 3000, "pictures still on their way: {before:?}");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    // (two go to the graphics card in a frame, and what is too much goes in the next one)
    (0..4).for_each(|_| r.frame());
    // A tab hidden for a while: the map is there at once.
    let held = r.pm.map.fine.bytes;
    r.t += 30.0;
    r.frame();
    assert!(held > 0 && r.pm.map.fine.bytes == held, "{held} {}", r.pm.map.fine.bytes);
    // Another page, and the map not looked at for a while: nothing is kept.
    r.draw(|_, _, _| {});
    assert_eq!(r.pm.map.fine.bytes, held);
    r.t += 30.0;
    r.draw(|_, _, _| {});
    assert_eq!(r.pm.map.fine.bytes, 0);
}

fn asked(r: &Rig) -> usize {
    r.held.calls.borrow().iter().filter(|c| c.0 == "api/photos/map").count()
}

/// The Info panel open over Places: both views write names, and a still picture places them once.
#[test]
fn two_views_at_once_place_their_names_once() {
    let mut r = Rig::with_map("aa-1", HERE);
    r.load("aa-1", &json!({"names": []}));
    let both = |pm: &mut PhotoMode, ui: &mut egui::Ui, store: &Backend| {
        pm.map_ui(ui, store);
        let at = Rect::from_min_size(pos2(10.0, 10.0), vec2(280.0, 160.0));
        pm.mini_map(ui, store, at, at, 52.0, 0.4);
    };
    for _ in 0..3 {
        r.draw(both);
    }
    let before = r.pm.map.fine.placings;
    for _ in 0..10 {
        r.draw(both);
    }
    assert_eq!(r.pm.map.fine.placings, before);
}

/// A view nobody touches: which map the server has is asked again after a minute, and at once when
/// "Map detail" on this page saw it change.
#[test]
fn a_still_view_hears_of_another_map() {
    let mut r = Rig::with_map("aa-1", HERE);
    r.load("aa-1", &json!({"names": []}));
    assert_eq!(asked(&r), 1);
    r.t += 61.0;
    r.frame();
    assert_eq!(asked(&r), 2);
    r.answer("api/photos/map", 200, &state("bb-1"));
    r.frame();
    assert_eq!(r.fine()["version"], "bb-1");
    assert_eq!(asked(&r), 2);
    r.ctx.data_mut(|d| d.insert_temp(egui::Id::unique("map-changes"), 1u64));
    r.frame();
    assert_eq!(asked(&r), 3);
    r.frame();
    assert_eq!(asked(&r), 3, "once");
}

fn with_choice() -> Rig {
    let mut r = Rig::with_map("aa-1", HERE);
    r.t += 61.0;
    r.frame();
    let mut s = state("aa-1");
    s["detail"] = json!({"owner": false, "outside": false});
    r.answer("api/photos/map", 200, &s);
    r.frame();
    r.frame();
    r
}
fn click(r: &mut Rig, at: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    for e in [egui::Event::PointerMoved(at), button(true), button(false)] {
        r.events.push(e);
        r.frame();
    }
    r.frame();
}
fn control(r: &Rig, name: &str) -> Option<Rect> {
    let s = r.pm.map.test_state();
    let c = s["controls"].as_array()?.iter().find(|c| c["name"] == name)?["rect"].clone();
    let n = |i: usize| c[i].as_f64().unwrap() as f32;
    Some(Rect::from_min_size(pos2(n(0), n(1)), vec2(n(2), n(3))))
}

/// The round button opens and closes "Map detail"; Escape closes it; a click or a turn of the wheel
/// on it doesn't reach the map; the open strip goes when it opens.
#[test]
fn map_detail_lies_over_the_map() {
    let plain = Rig::with_map("aa-1", HERE);
    assert!(control(&plain, "map-detail-button").is_none(), "a server from before it has no such button");
    let mut r = with_choice();
    let button = control(&r, "map-detail-button").expect("the button").center();
    let stack = r.pm.map.drawn_rects()[0].center();
    click(&mut r, stack);
    assert_eq!(r.pm.map.test_state()["open"], 1);
    let up = control(&r, "map-detail-button").unwrap().center();
    click(&mut r, up);
    assert!(r.pm.map.test_state()["open"].is_null() && r.pm.map.test_state()["detail"].is_object());
    let panel = control(&r, "map-detail-panel").expect("the panel");
    assert!(!panel.intersects(control(&r, "zoom-in").unwrap()), "beside the buttons");
    let (centre, zoom) = (r.pm.map.test_state()["centre"].clone(), r.pm.map.zoom);
    r.events.push(egui::Event::PointerMoved(panel.center()));
    r.frame();
    r.events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, 90.0),
        modifiers: Default::default(),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
    });
    r.frame();
    click(&mut r, panel.center());
    click(&mut r, panel.center());
    assert_eq!((r.pm.map.test_state()["centre"].clone(), r.pm.map.zoom), (centre, zoom));
    let esc = |pressed| egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
    r.events.push(esc(true));
    r.frame();
    assert!(r.pm.map.test_state()["detail"].is_null(), "Escape closes it");
    r.events.push(esc(false));
    click(&mut r, button);
    assert!(r.pm.map.test_state()["detail"].is_object());
    click(&mut r, button);
    assert!(r.pm.map.test_state()["detail"].is_null());
}

/// The panel opens before the server has answered, small; with the answer it grows until every row is
/// on it, and shrinks again (seen in the browser on 26 Dec: it stayed small and hid all the rows).
#[test]
fn map_detail_grows_with_what_it_shows() {
    let mut r = with_choice();
    let button = control(&r, "map-detail-button").expect("the button").center();
    click(&mut r, button);
    let small = control(&r, "map-detail-panel").expect("the panel");
    let mut s = state("aa-1");
    let offer = |id: &str, name: &str, level: u64| json!({"id": id, "name": name, "level": level, "bytes": 170_509_880, "offer": {"id": id, "bytes": 170_509_880}});
    let cities = json!({"id": "c", "name": "Cities", "level": 6, "bytes": 19_400_000, "comes_with": true, "in_use": true});
    s["detail"] = json!({"owner": true, "outside": false, "rows": [cities, offer("t", "Towns", 8), offer("v", "Villages", 10)], "job": null, "free": 212_000_000_000u64, "spare": 1_000_000_000});
    assert!(r.answer("api/photos/map", 200, &s) > 0, "it asked");
    (0..4).for_each(|_| r.frame());
    let panel = control(&r, "map-detail-panel").unwrap();
    assert!(panel.height() > small.height() + 100.0, "{small:?} then {panel:?}");
    let mut last = None;
    r.draw(|pm, ui, store| {
        pm.map_ui(ui, store);
        last = house::target_rect(ui.ctx(), "places:map-detail:villages:download");
    });
    let last = last.expect("the last row's button");
    assert!(panel.contains_rect(last), "{last:?} in {panel:?}");
    assert!(Rect::from_min_size(egui::Pos2::ZERO, SCREEN).contains_rect(panel), "{panel:?}");
}
