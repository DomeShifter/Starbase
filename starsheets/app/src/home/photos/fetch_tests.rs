//! Card 346 slice 2: the Albums tab and the "Add photos" picker stop asking for the whole library
//! (`api/photos?all=1&sort=...`, 38.5 MB at 100k pictures). Albums asks for the starred pictures only
//! (`&fav=1`); the picker asks the months, then one month at a time as its grid is scrolled.
//! The fake answers like the real server (same fields, newest first, "No date" never present here).
use super::*;
use crate::store::{Done, Store};
use std::cell::RefCell;
use std::rc::Rc;

/// The timeline month of a taken time ("" = No date, which sorts last).
fn mon(t: &str) -> &str {
    t.get(..7).unwrap_or("")
}

/// A library of `(id, taken, starred)`; records every URL and how many pictures each answer held.
struct Lib {
    pics: RefCell<Vec<(String, String, bool)>>,
    urls: RefCell<Vec<String>>,
    /// Rows served by whole-library answers (no `month=`, `months=`, `ids=` or `fav=`).
    whole_rows: RefCell<usize>,
    /// Month answers kept back (to see that no second month is asked while one is on its way).
    hold: std::cell::Cell<bool>,
    held: RefCell<Vec<(Done, Vec<u8>)>>,
    /// The next this-many month requests fail (the network answer is an error).
    fail_months: std::cell::Cell<u32>,
    /// The next this-many months LIST requests fail (card 346 S3: the server is down).
    fail_list: std::cell::Cell<u32>,
    /// The clock time of every months LIST request.
    list_at: RefCell<Vec<f64>>,
}

impl Lib {
    /// `months` months (2023-12 backwards) of `per` pictures; every 4th picture is starred.
    fn new(months: u32, per: u32) -> Lib {
        let mut pics = Vec::new();
        for k in 0..months {
            let (y, m) = (2023 - (k / 12) as i32, 12 - (k % 12));
            for i in 0..per {
                pics.push((format!("q{y}{m:02}{i:03}"), format!("{y}-{m:02}-15T12:{:02}:{:02}", i / 60, i % 60), i % 4 == 0));
            }
        }
        Lib {
            pics: RefCell::new(pics),
            urls: RefCell::default(),
            whole_rows: RefCell::new(0),
            hold: Default::default(),
            held: Default::default(),
            fail_months: Default::default(),
            fail_list: Default::default(),
            list_at: Default::default(),
        }
    }
    fn sorted(&self) -> Vec<(String, String, bool)> {
        let mut p = self.pics.borrow().clone();
        p.sort_by(|a, b| b.1.cmp(&a.1));
        p
    }
    fn row(p: &(String, String, bool)) -> serde_json::Value {
        serde_json::json!({"id": p.0, "name": format!("{}.jpg", p.0), "folder": "ada", "state": "ready", "taken": p.1, "width": 300, "height": 200,
            "media": "image/jpeg", "v": "t1", "starred": p.2})
    }
    /// Every library URL asked since `from`.
    fn lib_urls(&self, from: usize) -> Vec<String> {
        self.urls.borrow()[from..].iter().filter(|u| u.starts_with("api/photos?all=1")).cloned().collect()
    }
    /// The whole-library asks: `all=1` with none of the narrowing words.
    fn whole_asks(&self, from: usize) -> Vec<String> {
        self.lib_urls(from).into_iter().filter(|u| !["&fav=1", "&months=1", "&month=", "&ids=1", "&since="].iter().any(|w| u.contains(w))).collect()
    }
    fn months_asked(&self, from: usize) -> Vec<String> {
        self.lib_urls(from).iter().filter_map(|u| u.split("&month=").nth(1).map(|r| r.split('&').next().unwrap_or("").to_string())).collect()
    }
}

impl Store for Lib {
    fn call(&self, ctx: &egui::Context, _: Method, url: &str, _: Option<Vec<u8>>, done: Done) {
        self.urls.borrow_mut().push(url.to_string());
        let all = self.sorted();
        if url.starts_with("api/photos?all=1&months=1") {
            self.list_at.borrow_mut().push(ctx.input(|i| i.time));
            if self.fail_list.get() > 0 {
                self.fail_list.set(self.fail_list.get() - 1);
                done(Err("the file server can't be reached".into()));
                return;
            }
        }
        if url.contains("&month=") && self.fail_months.get() > 0 {
            self.fail_months.set(self.fail_months.get() - 1);
            done(Err("the file server can't be reached".into()));
            return;
        }
        let body = if url == "api/photos/albums" {
            serde_json::json!({"albums": [{"id": "a1", "name": "Holiday", "count": 1, "files": [all[0].0], "cover": {"id": all[0].0, "v": "t1"}}],
                "shared_by_me": [], "shared": []})
        } else if !url.starts_with("api/photos?") {
            return;
        } else if url.starts_with("api/photos?all=1&months=1") {
            let mut months: Vec<(String, u64)> = Vec::new();
            for (_, t, _) in &all {
                match months.last_mut() {
                    Some(m) if m.0 == mon(t) => m.1 += 1,
                    _ => months.push((mon(t).to_string(), 1)),
                }
            }
            let months: Vec<_> = months.iter().map(|(m, n)| serde_json::json!({"m": m, "n": n})).collect();
            serde_json::json!({"all": true, "gen": "1.0.1", "months": months, "total": all.len(), "waiting": 0})
        } else if let Some(rest) = url.strip_prefix("api/photos?all=1&month=") {
            let m = rest.split('&').next().unwrap_or("");
            let rows: Vec<_> = all.iter().filter(|p| mon(&p.1) == m).map(Lib::row).collect();
            serde_json::json!({"all": true, "gen": "1.0.1", "month": m, "photos": rows})
        } else if url.starts_with("api/photos?all=1") {
            let fav = url.contains("&fav=1");
            let rows: Vec<_> = all.iter().filter(|p| !fav || p.2).map(Lib::row).collect();
            if !fav {
                *self.whole_rows.borrow_mut() += rows.len();
            }
            serde_json::json!({"enabled": true, "role": "owner", "photos": rows, "waiting": 0, "gen": "1.0.1", "full": true})
        } else {
            serde_json::json!({"folders": {"ada": all.len()}, "favourites": 0, "total": all.len(), "gen": "1.0.1", "waiting": 0, "shared_folders": {}})
        };
        if self.hold.get() && url.contains("&month=") {
            self.held.borrow_mut().push((done, serde_json::to_vec(&body).unwrap()));
            return;
        }
        done(Ok((200, serde_json::to_vec(&body).unwrap())));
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

struct Rig {
    ctx: egui::Context,
    store: Backend,
    lib: Rc<Lib>,
    pm: PhotoMode,
    t: f64,
    events: Vec<egui::Event>,
    /// Everything painted in the last frame.
    text: String,
}

impl Rig {
    /// Photos open on the Albums tab.
    fn new(lib: Lib) -> Rig {
        let lib = Rc::new(lib);
        let pm = PhotoMode { on: true, newest_first: super::StartsOn(true), ..Default::default() };
        let mut r = Rig { ctx: egui::Context::default(), store: Backend(lib.clone()), lib, pm, t: 10.0, events: Vec::new(), text: String::new() };
        r.pm.go(albums::Tab::Albums);
        r
    }

    fn frame(&mut self) {
        self.t += 0.016;
        let input = egui::RawInput {
            time: Some(self.t),
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 900.0))),
            events: std::mem::take(&mut self.events),
            ..Default::default()
        };
        let (pm, store) = (&mut self.pm, &self.store);
        let mut out = self.ctx.run_ui(input, |ui| {
            let ctx = ui.ctx().clone();
            pm.logic(&ctx, store, Some("ada".into()));
            pm.tab_ui(ui, store, "ada");
            pm.overlays(&ctx, store);
        });
        out.textures_delta.clear();
        fn text_of(s: &egui::Shape, into: &mut String) {
            match s {
                egui::Shape::Text(t) => into.push_str(&format!("{}\n", t.galley.text())),
                egui::Shape::Vec(v) => v.iter().for_each(|s| text_of(s, into)),
                _ => {}
            }
        }
        self.text.clear();
        for c in &out.shapes {
            text_of(&c.shape, &mut self.text);
        }
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame();
        }
    }

    /// Opens the album "Holiday" and its "Add photos" picker; returns how many URLs were asked before.
    fn open_picker(&mut self) -> usize {
        self.frames(6);
        let c = self.pm.alb.albums.first().cloned().expect("the album list arrived");
        self.pm.alb.open = Some(c);
        let from = self.lib.urls.borrow().len();
        self.pm.open_picker(&self.ctx, &self.store);
        from
    }

    fn picker_ids(&self) -> Vec<String> {
        self.pm.pick.picker.as_ref().map(|p| p.pics.iter().map(|x| x.id.clone()).collect()).unwrap_or_default()
    }
}

/// Done when: opening the Albums tab never asks for the whole library; the Favourites card shows
/// the same count and cover as before (the newest starred picture) from the starred-only answer.
#[test]
fn kittest_albums_tab_asks_no_whole_library() {
    let mut r = Rig::new(Lib::new(6, 8));
    r.frames(10);
    assert!(!r.lib.lib_urls(0).iter().all(|u| !u.contains("&fav=1")), "positive control: Favourites was asked: {:?}", r.lib.urls.borrow());
    assert_eq!(r.lib.whole_asks(0), Vec::<String>::new(), "the whole library was asked for");
    assert_eq!(*r.lib.whole_rows.borrow(), 0);
    let all = r.lib.sorted();
    let starred: Vec<_> = all.iter().filter(|p| p.2).collect();
    assert_eq!(r.pm.alb.view_count(albums::Tab::Favourites), Some(starred.len() as u64), "same count as the whole library gave");
    assert_eq!(r.pm.alb.fav.cover.as_ref().map(|c| c.0.clone()), Some(starred[0].0.clone()), "the newest starred picture is the cover");
}

/// Done when: the picker's first requests are the months and the newest month (not the library),
/// and it shows exactly that month's pictures, in the order the whole list gave them.
#[test]
fn kittest_picker_asks_months_not_the_whole_library() {
    let mut r = Rig::new(Lib::new(6, 400));
    let from = r.open_picker();
    r.frames(6);
    let urls = r.lib.lib_urls(from);
    assert!(urls.first().is_some_and(|u| u.starts_with("api/photos?all=1&months=1")), "months first: {urls:?}");
    assert_eq!(r.lib.whole_asks(from), Vec::<String>::new(), "the whole library was asked for");
    assert_eq!(r.lib.months_asked(from), ["2023-12"], "only the newest month, the grid is not scrolled");
    let want: Vec<String> = r.lib.sorted().into_iter().filter(|p| p.1.starts_with("2023-12")).map(|p| p.0).collect();
    assert_eq!(r.picker_ids(), want, "the newest month's pictures, newest first");
    assert!(r.pm.pick.picker.as_ref().is_some_and(|p| !p.loading), "the loading note is gone");
}

/// Done when: scrolling the grid to its end asks the next month, one at a time, and the months
/// together give the whole library's pictures in the whole list's order.
#[test]
fn kittest_picker_scroll_brings_the_next_months_in_order() {
    let mut r = Rig::new(Lib::new(3, 400));
    let from = r.open_picker();
    r.frames(6);
    assert_eq!(r.lib.months_asked(from).len(), 1, "no scroll, no second month");
    for _ in 0..40 {
        r.events.push(egui::Event::PointerMoved(egui::pos2(640.0, 400.0)));
        r.events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -3000.0),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        });
        r.frames(3);
        if r.lib.months_asked(from).len() == 3 {
            break;
        }
    }
    r.frames(4);
    assert_eq!(r.lib.months_asked(from), ["2023-12", "2023-11", "2023-10"], "newest first, each once");
    let want: Vec<String> = r.lib.sorted().into_iter().map(|p| p.0).collect();
    assert_eq!(r.picker_ids(), want, "the same pictures in the same order as the whole list");
}

/// A month answer nobody asked for (an earlier picker's, or a month out of turn) is dropped.
#[test]
fn kittest_picker_drops_a_month_nobody_asked_for() {
    let mut r = Rig::new(Lib::new(3, 400));
    r.open_picker();
    r.frames(6);
    let before = r.picker_ids();
    assert!(!before.is_empty(), "positive control: the newest month is in");
    let stray = serde_json::json!({"photos": [Lib::row(&("stray".into(), "2020-01-01T00:00:00".into(), false))]});
    r.pm.take_picker_month("2020-01", &stray);
    assert_eq!(r.picker_ids(), before, "the stray month was not added");
}

/// A star click on a picture the starred-only list never held asks for that list again (small),
/// and the Favourites count follows once it answers; un-starring needs no new request.
#[test]
fn kittest_albums_star_of_a_new_picture_asks_the_starred_list_again() {
    let mut r = Rig::new(Lib::new(2, 8));
    r.frames(10);
    let n = r.pm.alb.view_count(albums::Tab::Favourites).unwrap();
    let first = r.lib.sorted().into_iter().find(|p| !p.2).unwrap().0;
    let asks = |r: &Rig| r.lib.urls.borrow().iter().filter(|u| u.contains("&fav=1")).count();
    let before = asks(&r);
    r.lib.pics.borrow_mut().iter_mut().find(|p| p.0 == first).unwrap().2 = true;
    r.pm.alb.starred(&[first], true);
    r.frames(6);
    assert_eq!(asks(&r), before + 1, "the starred list was asked again");
    assert_eq!(r.pm.alb.view_count(albums::Tab::Favourites), Some(n + 1));
    assert_eq!(r.lib.whole_asks(0), Vec::<String>::new(), "and still no whole-library ask");
    let some = r.lib.sorted().into_iter().find(|p| p.2).unwrap().0;
    r.pm.alb.starred(&[some], false);
    r.frames(6);
    assert_eq!(asks(&r), before + 1, "un-starring asks nothing");
    assert_eq!(r.pm.alb.view_count(albums::Tab::Favourites), Some(n));
}

/// While a month's answer is on its way no other month is asked for, however long the grid sits at
/// its end; when the answer comes the next one goes out.
#[test]
fn kittest_picker_asks_one_month_at_a_time() {
    let mut r = Rig::new(Lib::new(3, 5));
    r.frames(6);
    r.lib.hold.set(true);
    let from = r.open_picker();
    r.frames(12);
    assert_eq!(r.lib.held.borrow().len(), 1, "positive control: the newest month is asked and held: {:?}", r.lib.lib_urls(from));
    assert_eq!(r.lib.months_asked(from), ["2023-12"], "no second month while the first is held");
    // The first answer comes; the second month is asked and held in its turn: still no third.
    let (done, body) = r.lib.held.borrow_mut().remove(0);
    done(Ok((200, body)));
    r.frames(12);
    assert_eq!(r.lib.months_asked(from), ["2023-12", "2023-11"], "one more month, and none while it is held");
    assert_eq!(r.lib.held.borrow().len(), 1, "positive control: the second month is held");
    r.lib.hold.set(false);
    let (done, body) = r.lib.held.borrow_mut().remove(0);
    done(Ok((200, body)));
    r.frames(12);
    assert_eq!(r.lib.months_asked(from), ["2023-12", "2023-11", "2023-10"], "the next month follows once it answered (the grid is short)");
}

const EVERY: &str = "Every picture here is in the album already.";

/// A month that fails to load leaves the picker able to ask again: the same month is asked once
/// more after a pause (not skipped, not asked every frame), the error is shown, and the grid fills.
#[test]
fn kittest_picker_a_failed_month_is_asked_again() {
    let mut r = Rig::new(Lib::new(3, 5));
    r.frames(6);
    r.lib.fail_months.set(1);
    let from = r.open_picker();
    r.frames(12);
    assert_eq!(r.lib.months_asked(from), ["2023-12"], "asked once, not again every frame");
    assert!(r.pm.error.is_some(), "the error is shown as before");
    assert!(r.pm.pick.picker.as_ref().is_some_and(|p| !p.loading), "no Loading for ever");
    assert!(r.picker_ids().is_empty(), "positive control: nothing arrived");
    r.t += 10.0;
    r.frames(20);
    assert_eq!(r.lib.months_asked(from), ["2023-12", "2023-12", "2023-11", "2023-10"], "the same month again, then the rest");
    let want: Vec<String> = r.lib.sorted().into_iter().map(|p| p.0).collect();
    assert_eq!(r.picker_ids(), want, "the grid filled");
}

/// "Every picture here is in the album already" waits until the last month has loaded.
#[test]
fn kittest_picker_every_picture_note_waits_for_the_last_month() {
    let mut r = Rig::new(Lib::new(3, 1));
    r.frames(6);
    r.lib.hold.set(true);
    let from = r.open_picker();
    // All three pictures are in the album.
    let rows: Vec<_> = r.lib.sorted().iter().map(Lib::row).collect();
    r.pm.pics = PhotoMode::parse_pics(&serde_json::json!({"photos": rows})).into();
    r.frames(6);
    for _ in 0..3 {
        let held: Vec<_> = r.lib.held.borrow_mut().drain(..).collect();
        for (done, body) in held {
            done(Ok((200, body)));
        }
        r.frames(8);
        if r.lib.months_asked(from).len() < 3 || !r.lib.held.borrow().is_empty() {
            assert!(!r.text.contains(EVERY), "months still to load: {:?}", r.lib.months_asked(from));
        }
    }
    let held: Vec<_> = r.lib.held.borrow_mut().drain(..).collect();
    for (done, body) in held {
        done(Ok((200, body)));
    }
    r.frames(8);
    assert_eq!(r.picker_ids().len(), 3, "positive control: every month is in");
    assert!(r.text.contains(EVERY), "the last month loaded: the note shows");
}

/// Pictures without a date are the last "month" (`month=` empty): asked, and shown last.
#[test]
fn kittest_picker_asks_the_no_date_month() {
    let lib = Lib::new(1, 3);
    lib.pics.borrow_mut().push(("undated1".into(), String::new(), false));
    let mut r = Rig::new(lib);
    let from = r.open_picker();
    r.frames(20);
    assert_eq!(r.lib.months_asked(from), ["2023-12", ""], "No date is asked after the dated months");
    assert!(r.lib.lib_urls(from).iter().any(|u| u.starts_with("api/photos?all=1&month=&tz=")), "{:?}", r.lib.lib_urls(from));
    assert_eq!(r.picker_ids().last().map(String::as_str), Some("undated1"), "shown last");
}

/// Card 346 S3 (#1188 review): the months LIST fails: the error shows, "Loading" goes, nothing is
/// asked every frame; after the pause the list is asked again and the grid fills.
#[test]
fn kittest_picker_a_failed_months_list_is_asked_again() {
    let mut r = Rig::new(Lib::new(3, 5));
    r.frames(6);
    r.lib.fail_list.set(1);
    let from = r.open_picker();
    r.frames(12);
    assert_eq!(r.lib.list_at.borrow().len(), 1, "asked once, not again every frame");
    assert!(r.pm.error.is_some(), "the error is shown");
    assert!(r.pm.pick.picker.as_ref().is_some_and(|p| !p.loading && !p.listing && !p.listed), "no Loading for ever, no flag left set");
    assert!(r.lib.months_asked(from).is_empty(), "no month is asked without the list");
    r.t += 3.5;
    r.frames(20);
    assert_eq!(r.lib.list_at.borrow().len(), 2, "the list is asked again after the pause");
    assert_eq!(r.lib.months_asked(from), ["2023-12", "2023-11", "2023-10"]);
    let want: Vec<String> = r.lib.sorted().into_iter().map(|p| p.0).collect();
    assert_eq!(r.picker_ids(), want, "the grid filled");
}

/// Card 346 S3 (#1188 review): while the server is down the picker waits 3, 6, 12 .. 60 s between
/// tries (fake clock), and starts again at 3 s once a request has worked.
#[test]
fn kittest_picker_retry_backs_off_while_the_server_is_down() {
    let mut r = Rig::new(Lib::new(3, 5));
    r.frames(6);
    r.lib.fail_list.set(8);
    r.open_picker();
    // About 5 minutes of frames, a quarter of a second apart.
    for _ in 0..1300 {
        r.t += 0.234;
        r.frame();
    }
    let at = r.lib.list_at.borrow().clone();
    let gaps: Vec<f64> = at.windows(2).map(|w| w[1] - w[0]).collect();
    let want = [3.0, 6.0, 12.0, 24.0, 48.0, 60.0, 60.0, 60.0];
    assert_eq!(gaps.len(), want.len(), "eight failures, then the list arrived: {gaps:?}");
    for (g, w) in gaps.iter().zip(want) {
        assert!(*g >= w && *g < w + 0.6, "waited {g:.2} s where {w} s was due: {gaps:?}");
    }
    assert!(r.pm.pick.picker.as_ref().is_some_and(|p| p.listed), "the list arrived once the server was back");
    // A later failure waits 3 s again, not 60.
    let from = r.lib.urls.borrow().len();
    r.lib.fail_months.set(1);
    r.pm.pick.picker.as_mut().unwrap().next = 1;
    r.pm.pick.picker.as_mut().unwrap().pics.clear();
    let first = r.lib.months_asked(from).len();
    assert_eq!(first, 0);
    for _ in 0..30 {
        r.t += 0.234;
        r.frame();
    }
    assert!(r.lib.months_asked(from).len() >= 2, "the failed month was asked again within about 3 s: {:?}", r.lib.months_asked(from));
}

/// Card 350: the picker of a library of `n` pictures, all in one month and all here.
fn long_picker(n: u32) -> Rig {
    let mut r = Rig::new(Lib::new(1, n));
    r.open_picker();
    r.frames(12);
    assert_eq!(r.picker_ids().len(), n as usize, "positive control: every picture is in");
    r
}

impl Rig {
    /// The middles of the picker's tiles drawn, by number.
    fn tiles(&self) -> std::collections::BTreeMap<usize, egui::Pos2> {
        let t = crate::house::targets(&self.ctx);
        let of = |v: &serde_json::Value| egui::pos2(v[0].as_f64().unwrap() as f32, v[1].as_f64().unwrap() as f32);
        t.as_object().unwrap().iter().filter_map(|(k, v)| Some((k.strip_prefix("picker:tile:")?.parse().ok()?, of(v)))).collect()
    }
    /// Turns the wheel over the picker by `y` in all and lets it come to rest.
    fn scroll(&mut self, y: f32) {
        self.events.push(egui::Event::PointerMoved(egui::pos2(640.0, 450.0)));
        self.frame();
        self.wheel(y);
        self.frames(40);
    }
    fn wheel(&mut self, y: f32) {
        self.events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, y),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        });
    }
    fn press(&mut self, pos: egui::Pos2, pressed: bool) {
        self.events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        self.frame();
    }
    fn click(&mut self, pos: egui::Pos2) {
        self.events.push(egui::Event::PointerMoved(pos));
        self.frame();
        self.press(pos, true);
        self.press(pos, false);
        self.frames(2);
    }
    fn chosen(&self) -> Vec<String> {
        self.pm.pick.picker.as_ref().unwrap().chosen.clone()
    }
}

/// Only the tiles on screen are drawn, and the last of 5,000 can be reached, chosen and taken off
/// again. One that is in the album already can't be chosen, there too.
#[test]
fn add_photos_draws_only_visible_tiles() {
    let mut r = long_picker(5000);
    let ids = r.picker_ids();
    let n = r.tiles().len();
    assert!(n >= 16, "{n} tiles drawn");
    assert!(n < 100, "{n} tiles drawn");
    assert!(r.pm.last_wanted.contains_key(&(ids[119].clone(), SMALL)), "the first 120 are asked for at once, as before");
    r.scroll(-1e6);
    let t = r.tiles();
    assert!(t.len() >= 16 && t.len() < 100, "{} tiles drawn at the end", t.len());
    assert!(r.pm.last_wanted.contains_key(&(ids[4999].clone(), SMALL)), "the last one's picture is asked for");
    r.click(t[&4999]);
    assert_eq!(r.chosen(), [ids[4999].clone()]);
    assert!(r.text.contains("1 picture chosen"));
    r.click(t[&4998]);
    assert_eq!(r.chosen(), [ids[4999].clone(), ids[4998].clone()]);
    r.click(t[&4999]);
    assert_eq!(r.chosen(), [ids[4998].clone()]);
    let row = Lib::row(r.lib.sorted().last().unwrap());
    r.pm.pics = PhotoMode::parse_pics(&serde_json::json!({"photos": [row]})).into();
    r.click(t[&4999]);
    assert_eq!(r.chosen(), [ids[4998].clone()], "already in the album");
}

/// The grid is as tall as before and every tile is where it was: four in a row, 108 points apart.
#[test]
fn card350_the_pickers_tiles_are_where_they_were() {
    let mut first = None;
    for n in [1, 4, 5, 14, 400, 5000] {
        let mut r = long_picker(n);
        let grid = |t: &std::collections::BTreeMap<usize, egui::Pos2>, zero: egui::Pos2| {
            for (i, p) in t {
                let want = zero + egui::vec2((i % 4) as f32 * 108.0, (i / 4) as f32 * 108.0);
                assert!((*p - want).length() < 0.1, "tile {i} of {n} is at {p:?} and not {want:?}");
            }
        };
        let t = r.tiles();
        grid(&t, t[&0]);
        if n < 14 {
            continue; // The dialog is lower: all of it fits.
        }
        let top = *first.get_or_insert(t[&0]);
        assert_eq!(t[&0], top, "{n}");
        if n > 400 {
            r.scroll(-50.0 * 108.0);
            grid(&r.tiles(), top - egui::vec2(0.0, 50.0 * 108.0));
        }
        r.scroll(-1e6);
        // The view is 420 high: the last row ends at its foot.
        let rows = n.div_ceil(4) as f32;
        grid(&r.tiles(), top - egui::vec2(0.0, (rows * 108.0 - 4.0 - 420.0).max(0.0)));
        assert!(r.tiles().contains_key(&(n as usize - 1)));
        r.scroll(1e6);
        assert_eq!(r.tiles()[&0], top);
    }
}

/// The button is pressed on one tile and the grid moves before it is let go: the tile that was
/// pressed is chosen, never the one that is under the pointer now.
#[test]
fn card350_a_press_counts_for_the_tile_that_was_pressed() {
    for moved in [false, true] {
        let mut r = long_picker(400);
        r.scroll(-20.0 * 108.0);
        let p = r.tiles()[&85];
        r.events.push(egui::Event::PointerMoved(p));
        r.frames(2);
        r.press(p, true);
        if moved {
            r.wheel(-2.0 * 108.0);
        }
        r.frames(30);
        let under = if moved { 93 } else { 85 };
        assert!((r.tiles()[&under] - p).length() < 0.1, "tile {under} is under the pointer");
        r.press(p, false);
        r.frames(2);
        assert_eq!(r.chosen(), [r.picker_ids()[85].clone()], "moved: {moved}");
    }
}

/// Not a check: time per frame of the picker with 5,000 pictures (run by hand, before and after).
#[test]
#[ignore = "a measurement"]
fn card350_measure_the_picker() {
    let mut r = long_picker(5000);
    let mut ms: Vec<f64> = (0..60)
        .map(|_| {
            let t = std::time::Instant::now();
            r.frame();
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    println!("MEASURE picker tiles={} median={:.3} q1={:.3} q3={:.3} ms", r.tiles().len(), ms[30], ms[15], ms[45]);
}
