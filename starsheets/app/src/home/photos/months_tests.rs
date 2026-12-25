//! Card 312 P3 slice 1: All photos by months, against a fake server that answers at once
//! (months, one month, counts, the whole list), with the real timeline drawn by egui.
//! The month counts lay out the whole library, a month loads when it scrolls into view (plus
//! one month ahead), months together hold every picture once (also at a month edge), an add or a
//! delete reaches the month on screen, a selection survives other months arriving, and the view
//! stays put when a month above it arrives.
use super::*;
use crate::store::{Done, Store};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A library by taken date ("YYYY-MM-DDTHH:MM:SS"); answers months, one month, counts and the
/// whole list, newest first. Records every URL.
#[derive(Default)]
struct Lib {
    pics: RefCell<Vec<(String, String)>>,
    stamp: Cell<u32>,
    urls: RefCell<Vec<String>>,
    hold: Cell<bool>,
    held: RefCell<Vec<(Done, Vec<u8>)>>,
    /// The side menu's counts answers kept back (`api/photos?counts=1`), to deliver them out of order.
    hold_counts: Cell<bool>,
    held_counts: RefCell<Vec<(Done, Vec<u8>)>>,
    /// Card 312 P3.3: every preview asked for (picture id, size), in order; answered with a small PNG
    /// unless `hold_thumbs`, when the answer never comes.
    thumbs: RefCell<Vec<(String, u32)>>,
    hold_thumbs: Cell<bool>,
    png: RefCell<Vec<u8>>,
}

impl Lib {
    /// 24 months (2022-01 .. 2023-12), 30 pictures each on the 15th, and a month edge:
    /// one picture at 2023-12-31 23:59:59 and one at 2024-01-01 00:00:00.
    fn new() -> Lib {
        let mut pics = Vec::new();
        for y in [2022, 2023] {
            for m in 1..=12 {
                for i in 0..30 {
                    pics.push((format!("p{y}{m:02}{i:02}"), format!("{y}-{m:02}-15T12:{i:02}:00")));
                }
            }
        }
        pics.push(("edge-dec".into(), "2023-12-31T23:59:59".into()));
        pics.push(("edge-jan".into(), "2024-01-01T00:00:00".into()));
        Lib { pics: RefCell::new(pics), stamp: Cell::new(1), ..Default::default() }
    }
    /// Card 312 P3.3: `months` months of `per` pictures each (2024-01 backwards), newest first.
    fn dense(months: u32, per: u32) -> Lib {
        let mut pics = Vec::new();
        for k in 0..months {
            let (y, m) = (2023 - (k / 12) as i32, 12 - (k % 12));
            for i in 0..per {
                pics.push((format!("d{y}{m:02}{i:04}"), format!("{y}-{m:02}-15T{:02}:{:02}:{:02}", i / 3600, (i / 60) % 60, i % 60)));
            }
        }
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(256, 170, image::Rgba([90, 120, 200, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        Lib { pics: RefCell::new(pics), stamp: Cell::new(1), png: RefCell::new(png), ..Default::default() }
    }
    fn row(id: &str, taken: &str) -> serde_json::Value {
        serde_json::json!({"id": id, "name": format!("{id}.jpg"), "folder": "ada", "state": "ready", "taken": taken, "width": 300, "height": 200, "media": "image/jpeg"})
    }
    fn sorted(&self) -> Vec<(String, String)> {
        let mut p = self.pics.borrow().clone();
        p.sort_by(|a, b| b.1.cmp(&a.1));
        p
    }
    fn months_asked(&self) -> Vec<String> {
        self.urls.borrow().iter().filter_map(|u| u.strip_prefix("api/photos?all=1&month=")).map(|r| r[..7].to_string()).collect()
    }
    /// Card 312 P3.4: the pictures whose id holds the url's `&q=` words (the server's search, in short).
    fn found(&self, url: &str) -> Vec<(String, String)> {
        let q = url.split("&q=").nth(1).map(|q| q.split('&').next().unwrap_or("").to_lowercase()).unwrap_or_default();
        self.sorted().into_iter().filter(|(id, _)| id.to_lowercase().contains(&q)).collect()
    }
    fn full_lists(&self) -> usize {
        self.urls.borrow().iter().filter(|u| u.starts_with("api/photos?all=1&sort")).count()
    }
}

impl Store for Lib {
    fn call(&self, _: &egui::Context, _: Method, url: &str, _: Option<Vec<u8>>, done: Done) {
        if let Some(r) = url.strip_prefix("api/photos/thumb/") {
            let (id, size) = r.split_once('/').unwrap();
            self.thumbs.borrow_mut().push((id.to_string(), size.split('?').next().unwrap().parse().unwrap_or(0)));
            let png = self.png.borrow().clone();
            if !self.hold_thumbs.get() && !png.is_empty() {
                done(Ok((200, png)));
            }
            return;
        }
        if !url.starts_with("api/photos?") {
            return; // pictures, albums, settings: not asked about here
        }
        self.urls.borrow_mut().push(url.to_string());
        let g = format!("1.0.{}", self.stamp.get());
        let all = self.found(url);
        let body = if url.starts_with("api/photos?all=1&ids=1") {
            let ids: Vec<_> = all.iter().map(|(id, _)| id.clone()).collect();
            serde_json::json!({"all": true, "gen": g, "ids": ids, "total": ids.len()})
        } else if url.starts_with("api/photos?all=1&months=1") {
            let mut months: Vec<(String, u64)> = Vec::new();
            for (_, t) in &all {
                match months.last_mut() {
                    Some(m) if m.0 == t[..7] => m.1 += 1,
                    _ => months.push((t[..7].to_string(), 1)),
                }
            }
            let months: Vec<_> = months.iter().map(|(m, n)| serde_json::json!({"m": m, "n": n})).collect();
            serde_json::json!({"all": true, "gen": g, "months": months, "total": all.len(), "waiting": 0})
        } else if let Some(rest) = url.strip_prefix("api/photos?all=1&month=") {
            let m = &rest[..7];
            let rows: Vec<_> = all.iter().filter(|(_, t)| &t[..7] == m).map(|(id, t)| Lib::row(id, t)).collect();
            serde_json::json!({"all": true, "gen": g, "month": m, "photos": rows})
        } else if url.starts_with("api/photos?all=1") {
            let rows: Vec<_> = all.iter().map(|(id, t)| Lib::row(id, t)).collect();
            serde_json::json!({"enabled": true, "role": "owner", "photos": rows, "waiting": 0, "gen": g, "full": true})
        } else {
            serde_json::json!({"folders": {"ada": all.len()}, "favourites": 0, "total": all.len(), "gen": g, "waiting": 0, "shared_folders": {}})
        };
        if self.hold_counts.get() && url.starts_with("api/photos?counts=1") {
            self.held_counts.borrow_mut().push((done, serde_json::to_vec(&body).unwrap()));
            return;
        }
        if self.hold.get() && (url.contains("&month=") || url.contains("&ids=1")) {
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
    /// Input events (keys) the next frame gets.
    events: Vec<egui::Event>,
}

impl Rig {
    /// All photos, newest first, opened on ada's library.
    fn new() -> Rig {
        Rig::with(Lib::new())
    }

    fn with(lib: Lib) -> Rig {
        let lib = Rc::new(lib);
        let pm = PhotoMode { on: true, newest_first: super::StartsOn(true), ..Default::default() };
        Rig { ctx: egui::Context::default(), store: Backend(lib.clone()), lib, pm, t: 10.0, events: Vec::new() }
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
            pm.logic(&ui.ctx().clone(), store, Some("ada".into()));
            // The keys first, as Home does it (card 570).
            pm.keys_first(&ui.ctx().clone(), store);
            // The page's own entry (its empty state comes before the grid).
            pm.folder_ui(ui, store, "ada");
        });
        out.textures_delta.clear();
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame();
        }
    }

    /// Scrolls the timeline to `y` (layout coordinates) and lets the months come in.
    fn scroll_to(&mut self, y: f32) {
        self.pm.dated.scroll_to = Some(y);
        self.frames(6);
    }

    /// Frames that let the decode threads deliver (a few ms between them), `secs` of quiet first.
    fn settle(&mut self, secs: f64, n: usize) {
        self.t += secs;
        for _ in 0..n {
            std::thread::sleep(std::time::Duration::from_millis(3));
            self.frame();
        }
    }

    /// Like `settle`, but waits for the actual result: frames (a few ms apart) until `done` holds,
    /// at most 20 s (a loaded box needs more than a fixed number of frames; a real miss still fails).
    fn settle_until(&mut self, secs: f64, done: impl Fn(&Rig) -> bool) {
        self.t += secs;
        let t0 = std::time::Instant::now();
        while !done(self) && t0.elapsed() < std::time::Duration::from_secs(20) {
            std::thread::sleep(std::time::Duration::from_millis(3));
            self.frame();
        }
    }

    /// Where the view stands (layout y of its top) and the scroll area's height.
    fn view(&self) -> (f32, f32) {
        (self.pm.dated.offset, 800.0)
    }

    /// The month (key) each picture asked for as a preview belongs to, and its layout y.
    fn asked_at(&self) -> Vec<(String, f32)> {
        let pos: HashMap<&str, usize> = self.pm.pics.iter().enumerate().map(|(i, p)| (p.id.as_str(), i)).collect();
        self.lib.thumbs.borrow().iter().filter_map(|(id, _)| pos.get(id.as_str()).map(|i| (id.clone(), self.pm.dated.pic_y[*i]))).collect()
    }

    /// The pictures of the rows at the very top of the timeline.
    fn top_ids(&self, n: usize) -> Vec<String> {
        let d = &self.pm.dated;
        let rows =
            d.items.iter().filter(|it| it.y < 700.0).filter_map(|it| if let timeline::Kind::Row(r) = &it.kind { Some(r.start..r.end) } else { None });
        rows.flatten().take(n).map(|i| self.pm.pics[i].id.clone()).collect()
    }

    fn ids(&self) -> Vec<String> {
        self.pm.pics.iter().map(|p| p.id.clone()).collect()
    }
}

/// The library opens on its month counts, not the whole list: every month is laid out (the
/// slider holds all 25 months and every picture's count), the header counts every picture, and
/// only the months on screen plus one ahead are asked for.
#[test]
fn kittest_months_counts_first_then_only_the_months_in_view() {
    let mut r = Rig::new();
    r.frames(8);
    let urls = r.lib.urls.borrow().clone();
    assert!(urls.first().is_some_and(|u| u.starts_with("api/photos?all=1&months=1")), "months asked first: {urls:?}");
    assert_eq!(r.lib.full_lists(), 0, "the whole list was asked for: {urls:?}");
    assert!(r.pm.months.on, "All photos goes by months");
    let total: usize = r.pm.dated.seg_pics.iter().sum();
    assert_eq!(r.pm.dated.segs.len(), 25, "every month on the slider");
    assert_eq!(total, 722, "the slider's months count every picture");
    assert_eq!(r.pm.months.list.iter().map(|m| m.1).sum::<u64>(), 722, "month counts match the full list");
    let asked = r.lib.months_asked();
    assert!(asked.contains(&"2024-01".to_string()) && asked.contains(&"2023-12".to_string()), "the newest months: {asked:?}");
    assert!(asked.len() <= 4, "only the months in view and one ahead: {asked:?}");
    assert!(r.pm.pics.len() < 200, "{} pictures here before scrolling", r.pm.pics.len());
}

/// Scrolling to a month far down asks for it (it was a grey block) and its pictures arrive.
#[test]
fn kittest_months_a_month_loads_when_it_scrolls_into_view() {
    let mut r = Rig::new();
    r.frames(8);
    assert!(!r.lib.months_asked().contains(&"2022-03".to_string()));
    let seg = r.pm.dated.segs.iter().find(|s| s.year == 2022 && s.month == Some(3)).map(|s| s.l0).expect("March 2022 on the slider");
    r.scroll_to(seg);
    assert!(r.lib.months_asked().contains(&"2022-03".to_string()), "asked on scroll: {:?}", r.lib.months_asked());
    assert!(r.ids().iter().any(|id| id.starts_with("p202203")), "March 2022 pictures arrived");
    assert!(r.lib.months_asked().contains(&"2022-02".to_string()), "and the month after it (one ahead): {:?}", r.lib.months_asked());
}

/// Every month scrolled through: each picture once, none missing, also at the 23:59:59 /
/// 00:00:00 edge between December and January; the months never re-ask the whole list.
#[test]
fn kittest_months_every_picture_once_across_month_edges() {
    let mut r = Rig::new();
    r.frames(8);
    let mut y = 0.0;
    while y < r.pm.dated.total {
        r.scroll_to(y);
        y += 600.0;
    }
    r.frames(4);
    let mut got = r.ids();
    let n = got.len();
    got.sort();
    got.dedup();
    assert_eq!(n, got.len(), "a picture twice");
    let mut want: Vec<String> = r.lib.pics.borrow().iter().map(|p| p.0.clone()).collect();
    want.sort();
    assert_eq!(got, want, "every picture once");
    assert_eq!(r.lib.full_lists(), 0);
    // The edge pictures sit under their own days, in their own months.
    let jan = r.pm.pics.iter().position(|p| p.id == "edge-jan").unwrap();
    let dec = r.pm.pics.iter().position(|p| p.id == "edge-dec").unwrap();
    assert!(jan < dec, "newest first: January before December");
}

/// A picture added to the month on screen and one deleted from it: the next poll moves the
/// stamp, the months and the month on screen are asked again and show both changes.
#[test]
fn kittest_months_live_add_and_delete_reach_the_right_month() {
    let mut r = Rig::new();
    r.frames(8);
    assert!(r.ids().contains(&"p20231200".to_string()));
    {
        let mut p = r.lib.pics.borrow_mut();
        p.retain(|x| x.0 != "p20231200");
        p.push(("new-dec".into(), "2023-12-20T08:00:00".into()));
    }
    r.lib.stamp.set(2);
    r.pm.relist_until = r.t + 100.0;
    r.t += 10.0;
    r.frames(10);
    assert!(r.ids().contains(&"new-dec".to_string()), "the add shows in December");
    assert!(!r.ids().contains(&"p20231200".to_string()), "the delete left December");
    let dec = r.pm.months.list.iter().find(|m| m.0 == "2023-12").map(|m| m.1);
    assert_eq!(dec, Some(31), "December's count");
    assert!(!r.ids().iter().any(|id| id.starts_with("p202201")), "months not on screen stay unasked");
    assert_eq!(r.lib.full_lists(), 0);
}

/// A picture picked in one month stays picked when other months arrive.
#[test]
fn kittest_months_selection_survives_other_months_arriving() {
    let mut r = Rig::new();
    r.frames(8);
    r.pm.alb.selected.insert("p20231205".into());
    let seg = r.pm.dated.segs.iter().find(|s| s.year == 2022 && s.month == Some(6)).map(|s| s.l0).unwrap();
    r.scroll_to(seg);
    assert!(r.ids().iter().any(|id| id.starts_with("p202206")));
    assert!(r.pm.alb.selected.contains("p20231205"), "selection kept");
}

/// A month above the view arriving (its block becomes real rows of another height): the view
/// stays on the same place in the month it showed.
#[test]
fn kittest_months_view_stays_put_when_a_month_above_arrives() {
    let groups = |pics: &[Pic]| timeline::group(pics, 0, (2030, 1, 1));
    let pic = |id: &str, t: &str| Pic { id: id.into(), taken: Some(t.into()), width: 300, height: 200, ..Default::default() };
    let june: Vec<Pic> = (0..5).map(|i| pic(&format!("j{i}"), &format!("2022-06-1{i}T10:00:00"))).collect();
    // December: 12 wide panoramas (3:1), so its real rows are taller than its estimated block.
    let mut both: Vec<Pic> = (0..12).map(|i| pic(&format!("d{i}"), "2023-12-01T10:00:00")).collect();
    both.extend(june.clone());
    let months = |dec_here: bool| vec![("2023-12".to_string(), 12, dec_here), ("2022-06".to_string(), 5, true)];
    let ratios = |dec: usize| [vec![3.0; dec], vec![1.5; 5]].concat();
    let mut before = timeline::build_months(groups(&june), &ratios(0), 1000.0, GAP, &months(false), true);
    let june_top = |d: &timeline::Dated| d.segs.iter().find(|s| s.month == Some(6)).unwrap().l0;
    before.offset = june_top(&before) + 40.0;
    let after = timeline::build_months(groups(&both), &ratios(12), 1000.0, GAP, &months(true), true);
    assert_ne!(june_top(&before), june_top(&after), "December's real height differs from its block");
    assert_eq!(timeline::anchored(&before, &after), Some(june_top(&after) + 40.0), "same place in June");
}

/// REVIEW PROBE (r958): a month re-ask still in flight when a second change re-lists.
#[test]
fn kittest_months_probe_two_quick_changes_keep_the_month_current() {
    let mut r = Rig::new();
    r.frames(8);
    assert!(r.ids().contains(&"p20231200".to_string()));
    r.lib.hold.set(true);
    r.lib.pics.borrow_mut().push(("new-dec1".into(), "2023-12-20T08:00:00".into()));
    r.lib.stamp.set(2);
    r.pm.relist_until = r.t + 1000.0;
    r.t += 10.0;
    r.frames(3);
    r.lib.pics.borrow_mut().push(("new-dec2".into(), "2023-12-21T08:00:00".into()));
    r.lib.stamp.set(3);
    r.t += 10.0;
    r.frames(3);
    r.lib.hold.set(false);
    let held: Vec<_> = r.lib.held.borrow_mut().drain(..).collect();
    let nheld = held.len();
    for (d, b) in held {
        d(Ok((200, b)));
    }
    for _ in 0..5 {
        r.t += 10.0;
        r.frames(5);
    }
    assert!(
        r.ids().contains(&"new-dec2".to_string()) && r.ids().contains(&"new-dec1".to_string()),
        "PROBE: December is stale: {} pictures here",
        r.ids().len()
    );
}

/// REVIEW PROBE (r958): a picture moved to the Locked folder, then another month arrives.
#[test]
fn kittest_months_probe_locked_move_stays_gone() {
    let mut r = Rig::new();
    r.frames(8);
    assert!(r.ids().contains(&"p20231200".to_string()));
    r.lib.pics.borrow_mut().retain(|x| x.0 != "p20231200");
    let (ctx, store) = (r.ctx.clone(), Backend(r.lib.clone()));
    r.pm.moved(&ctx, &store, &["p20231200".to_string()], true);
    assert!(!r.ids().contains(&"p20231200".to_string()), "gone at once");
    let seg = r.pm.dated.segs.iter().find(|s| s.year == 2022 && s.month == Some(3)).map(|s| s.l0).unwrap();
    r.scroll_to(seg);
    assert!(r.ids().iter().any(|id| id.starts_with("p202203")), "March 2022 arrived");
    assert!(!r.ids().contains(&"p20231200".to_string()), "PROBE: the picture moved to Locked is back in All photos");
}

/// Review round 2: a picture binned on the timeline while its month's re-ask is on its way (the
/// server has not done the delete yet, so the answer still holds it) stays gone, also after the
/// server does it and the months are asked again; other months arriving don't bring it back.
#[test]
fn kittest_months_binned_picture_never_comes_back_from_a_month_answer() {
    let mut r = Rig::new();
    r.frames(8);
    assert!(r.ids().contains(&"p20231201".to_string()));
    r.lib.hold.set(true);
    r.lib.stamp.set(2);
    r.pm.relist_until = r.t + 1000.0;
    r.t += 10.0;
    r.frames(3);
    let (ctx, store) = (r.ctx.clone(), r.store.clone());
    r.pm.act(&ctx, &store, Act::Delete, vec!["p20231201".to_string()], None);
    assert!(!r.ids().contains(&"p20231201".to_string()), "gone at once");
    let dec = r.pm.months.list.iter().find(|m| m.0 == "2023-12").map(|m| m.1);
    assert_eq!(dec, Some(30), "December's count drops with it");
    r.lib.hold.set(false);
    let held: Vec<_> = r.lib.held.borrow_mut().drain(..).collect();
    assert!(!held.is_empty(), "December was asked again and is on its way");
    for (d, b) in held {
        d(Ok((200, b)));
    }
    r.frames(3);
    assert!(!r.ids().contains(&"p20231201".to_string()), "the answer asked before the delete doesn't bring it back");
    let seg = r.pm.dated.segs.iter().find(|s| s.year == 2022 && s.month == Some(3)).map(|s| s.l0).unwrap();
    r.scroll_to(seg);
    assert!(r.ids().iter().any(|id| id.starts_with("p202203")), "March 2022 arrived");
    assert!(!r.ids().contains(&"p20231201".to_string()), "another month arriving doesn't bring it back");
    // The server does the delete: the stamp moves, the months are asked again.
    r.lib.pics.borrow_mut().retain(|x| x.0 != "p20231201");
    r.lib.stamp.set(3);
    r.t += 10.0;
    r.frames(6);
    assert!(!r.ids().contains(&"p20231201".to_string()));
    assert!(r.ids().contains(&"p20231200".to_string()), "the rest of December is still here");
}

/// Review round 2: Undo (or a finished bin job) lists again with `fresh`: a picture the months
/// kept out comes back when the server has it again, even though its stamp never moved.
#[test]
fn kittest_months_undo_brings_a_kept_out_picture_back() {
    let mut r = Rig::new();
    r.frames(8);
    r.lib.pics.borrow_mut().retain(|x| x.0 != "p20231200");
    let (ctx, store) = (r.ctx.clone(), r.store.clone());
    r.pm.moved(&ctx, &store, &["p20231200".to_string()], true);
    assert!(!r.ids().contains(&"p20231200".to_string()));
    // Undo: the server has it back (same stamp, as a move in and out can leave it), as undo.rs lists again.
    r.lib.pics.borrow_mut().push(("p20231200".into(), "2023-12-15T12:00:00".into()));
    r.pm.months.fresh = true;
    r.pm.list(&ctx, &store, "ada");
    r.frames(6);
    assert!(r.ids().contains(&"p20231200".to_string()), "the undone picture is back in December");
    assert_eq!(r.ids().iter().filter(|id| *id == "p20231200").count(), 1, "once");
    assert!(r.pm.months.gone.is_empty());
}

// ---------------------------------------------------------------- card 312 P3.3: idle prefetch, far months' textures

/// Everything the grid itself asks for stays within this many screens below the view (the rows
/// drawn plus the screen "ahead"); a preview asked for further down can only be the prefetch.
fn drawn_reach(r: &Rig) -> f32 {
    let (top, h) = r.view();
    top + 3.0 * h + 300.0
}

/// At idle the next month's previews are fetched (the ones below what the grid asks for), a bounded
/// number of them, for the month after the one at the bottom of the view.
#[test]
fn kittest_months_idle_prefetches_the_next_months_previews() {
    let mut r = Rig::with(Lib::dense(6, 300));
    r.frames(10);
    r.settle_until(2.0, |r| {
        let reach = drawn_reach(r);
        let far: Vec<_> = r.asked_at().into_iter().filter(|(_, y)| *y > reach).collect();
        far.len() >= 20 && far.iter().all(|(id, _)| r.pm.tex.has(&(id.clone(), SMALL)))
    });
    let reach = drawn_reach(&r);
    let far: Vec<_> = r.asked_at().into_iter().filter(|(_, y)| *y > reach).collect();
    assert!(
        far.len() >= 20,
        "previews below the screens the grid asks for were fetched at idle: {} of {} asked",
        far.len(),
        r.lib.thumbs.borrow().len()
    );
    assert!(far.len() <= PREFETCH_PICS_FOR_TEST, "bounded per month: {}", far.len());
    let bottom = r.pm.dated.segs.iter().rposition(|s| s.l0 <= r.view().0 + r.view().1).unwrap();
    let next = months::seg_key(&r.pm.dated.segs[bottom + 1]);
    assert!(far.iter().all(|(id, _)| id.starts_with(&format!("d{}", next.replace('-', "")))), "all from the next month {next}: {far:?}");
    for (id, _) in &far {
        assert!(r.pm.tex.has(&(id.clone(), SMALL)), "{id} has its texture");
    }
}
const PREFETCH_PICS_FOR_TEST: usize = months::PREFETCH_PICS;

/// Never while the user scrolls: a view that moves every frame fetches only what the grid draws.
#[test]
fn kittest_months_no_prefetch_while_scrolling() {
    let mut r = Rig::with(Lib::dense(6, 300));
    r.frames(10);
    for i in 0..60 {
        r.pm.dated.scroll_to = Some(100.0 * i as f32);
        r.frame();
        std::thread::sleep(std::time::Duration::from_millis(3));
        // At every frame: nothing asked below what the grid draws (plus one step of lag).
        let reach = drawn_reach(&r) + 100.0;
        let far: Vec<_> = r.asked_at().into_iter().filter(|(_, y)| *y > reach).collect();
        assert!(far.is_empty(), "frame {i}: fetched ahead of the grid while scrolling: {}", far.len());
    }
    let requested = r.lib.thumbs.borrow().len();
    r.settle(2.0, 30);
    assert!(r.lib.thumbs.borrow().len() > requested, "then, at idle, more come");
}

/// Prefetch is bounded by the dispatcher's room: with the grid's own requests unanswered (the box is
/// busy), no extra request is queued for the next month.
#[test]
fn kittest_months_prefetch_waits_for_room() {
    let mut r = Rig::with(Lib::dense(6, 300));
    r.lib.hold_thumbs.set(true);
    r.frames(10);
    r.settle(2.0, 20);
    let reach = drawn_reach(&r);
    let far: Vec<_> = r.asked_at().into_iter().filter(|(_, y)| *y > reach).collect();
    assert!(far.is_empty(), "no prefetch while the box is busy: {}", far.len());
    assert!(r.pm.disp.inflight() + r.pm.disp.queued() <= AT_ONCE + QUEUE_MAX, "bounded");
}

/// A picture moved to Locked or deleted is never fetched by the prefetch, even when its month is here.
#[test]
fn kittest_months_prefetch_never_asks_for_locked_or_removed_pictures() {
    let mut r = Rig::with(Lib::dense(6, 300));
    r.frames(10);
    let bottom = r.pm.dated.segs.iter().rposition(|s| s.l0 <= r.view().0 + r.view().1).unwrap();
    let next = months::seg_key(&r.pm.dated.segs[bottom + 1]);
    assert!(r.pm.months.rows.contains_key(&next), "the next month's rows are here before idle");
    let ids: Vec<String> = r.pm.months.rows[&next].iter().map(|p| p.id.clone()).collect();
    let (ctx, store) = (r.ctx.clone(), r.store.clone());
    r.pm.moved(&ctx, &store, &ids[..3].to_vec(), true);
    r.pm.act(&ctx, &store, Act::Delete, ids[3..6].to_vec(), None);
    // The server has not done either yet: the months are asked again and still hold them.
    r.lib.stamp.set(2);
    r.pm.relist_until = r.t + 1000.0;
    r.settle(0.0, 3);
    r.t += 10.0;
    r.frames(3);
    assert!(r.pm.months.rows.get(&next).is_some_and(|rows| !rows.iter().any(|p| ids[..6].contains(&p.id))), "the month answer was filtered");
    r.settle(2.0, 40);
    let asked: HashSet<String> = r.lib.thumbs.borrow().iter().map(|t| t.0.clone()).collect();
    for id in &ids[..6] {
        assert!(!asked.contains(id), "{id} was fetched after it left the timeline");
    }
    assert!(asked.contains(&ids[6]) || asked.contains(&ids[7]), "the rest of the month is prefetched: {}", asked.len());
}

/// Far months' textures go; scrolled back, the pictures are fetched again and drawn.
#[test]
fn kittest_months_a_dropped_month_reloads_when_scrolled_back() {
    let mut r = Rig::with(Lib::dense(6, 300));
    r.frames(10);
    r.settle_until(1.0, |r| r.top_ids(30).iter().all(|id| r.pm.tex.has(&(id.clone(), SMALL))));
    let top_ids: Vec<String> = r.top_ids(30);
    assert!(top_ids.iter().all(|id| r.pm.tex.has(&(id.clone(), SMALL))), "the newest pictures have textures");
    let last = r.pm.dated.segs.last().unwrap().l0;
    r.pm.dated.scroll_to = Some(last);
    r.settle_until(1.0, |r| top_ids.iter().all(|id| !r.pm.tex.has(&(id.clone(), SMALL))));
    assert!(top_ids.iter().all(|id| !r.pm.tex.has(&(id.clone(), SMALL))), "months far from the view lost their textures");
    let asked_before = r.lib.thumbs.borrow().iter().filter(|t| top_ids.contains(&t.0)).count();
    r.pm.dated.scroll_to = Some(0.0);
    r.settle_until(1.0, |r| top_ids.iter().all(|id| r.pm.tex.has(&(id.clone(), SMALL))));
    assert!(top_ids.iter().all(|id| r.pm.tex.has(&(id.clone(), SMALL))), "scrolled back: every picture is drawn again");
    assert!(r.lib.thumbs.borrow().iter().filter(|t| top_ids.contains(&t.0)).count() > asked_before, "fetched again");
    let tile = r.pm.tile_look(&top_ids[0]);
    assert!(tile.is_some_and(|(look, _)| look == hashtile::Look::Preview), "drawn as the picture: {tile:?}");
}

/// Card 312 P3.3 measure (by hand: `-- --ignored --nocapture kittest_months_peak_texture_memory`): the
/// peak texture memory while scrolling a whole 100,000-picture timeline top to bottom, far months kept
/// (before) and dropped (now). Prints `TEX-PEAK`.
#[test]
#[ignore]
fn kittest_months_peak_texture_memory_100k() {
    let mut peaks = Vec::new();
    for keep_far in [true, false] {
        let mut r = Rig::with(Lib::dense(120, 833));
        r.pm.months.keep_far = keep_far;
        r.frames(10);
        let (mut peak, mut y) = (0usize, 0.0f32);
        while y < r.pm.dated.total {
            r.pm.dated.scroll_to = Some(y);
            r.settle(0.0, 2);
            peak = peak.max(r.pm.tex.total);
            y += 1500.0;
        }
        peaks.push((peak, r.pm.tex.len(), r.pm.dated.total));
    }
    println!(
        "TEX-PEAK 100000 pictures over 120 months, whole timeline scrolled: before (all months kept, budget {} MB) {:.1} MB; now {:.1} MB",
        BUDGET / 1_048_576,
        peaks[0].0 as f64 / 1_048_576.0,
        peaks[1].0 as f64 / 1_048_576.0
    );
    assert!(peaks[1].0 * 2 < peaks[0].0, "far months dropped: {peaks:?}");
}

/// Card 312 P3.4: typing in the search box asks the months again with the words (never the whole list),
/// and clearing it asks the plain months.
#[test]
fn kittest_months_search_asks_its_own_months_never_the_whole_list() {
    let mut r = Rig::new();
    r.frames(8);
    let (ctx, store) = (r.ctx.clone(), r.store.clone());
    r.lib.urls.borrow_mut().clear(); // only what the search asks for
    r.pm.shell_query(&ctx, &store, "p2022");
    r.frames(40);
    let urls = r.lib.urls.borrow().clone();
    assert!(urls.iter().any(|u| u.starts_with("api/photos?all=1&months=1") && u.ends_with("&q=p2022")), "{urls:?}");
    assert_eq!(r.lib.full_lists(), 0, "the whole list was asked for: {urls:?}");
    assert!(r.pm.months.on && r.pm.months.list.iter().all(|m| m.0.starts_with("2022")), "{:?}", r.pm.months.list);
    assert_eq!(r.pm.months.list.iter().map(|m| m.1).sum::<u64>(), 360, "12 months of 30");
    assert!(r.ids().iter().all(|id| id.starts_with("p2022")) && !r.ids().is_empty(), "{:?}", r.ids());
    let asked = r.lib.months_asked();
    assert!(!asked.is_empty() && asked.iter().all(|m| m.starts_with("2022")), "{asked:?}");
    r.pm.shell_query(&ctx, &store, "");
    r.frames(40);
    assert_eq!(r.pm.months.list.iter().map(|m| m.1).sum::<u64>(), 722, "the plain months are back");
    assert_eq!(r.lib.full_lists(), 0);
}

/// Card 312 P3.4: Select all asks for ids (no rows); every picture is selected, those whose month isn't here
/// included, and the bulk actions get all of them.
#[test]
fn kittest_months_select_all_takes_ids_not_rows() {
    let mut r = Rig::new();
    r.frames(8);
    let here = r.ids().len();
    assert!(here < 722, "only the first months are here: {here}");
    r.pm.select_all();
    r.frames(6);
    let urls = r.lib.urls.borrow().clone();
    assert!(urls.iter().any(|u| u.starts_with("api/photos?all=1&ids=1")), "{urls:?}");
    assert_eq!(r.lib.full_lists(), 0, "{urls:?}");
    assert_eq!(r.pm.alb.selected.len(), 722);
    assert_eq!(r.pm.selection().len(), 722, "the action gets every id, loaded or not");
    assert_eq!(r.ids().len(), here, "no rows came with it");
    // Under a search it selects what the search found.
    let (ctx, store) = (r.ctx.clone(), r.store.clone());
    r.pm.shell_query(&ctx, &store, "p2023");
    r.frames(40);
    r.pm.select_all();
    r.frames(6);
    assert_eq!(r.pm.alb.selected.len(), 360, "12 months of 30");
    assert_eq!(r.lib.full_lists(), 0);
}

/// Card 312 P3.4: typing "p2022" key by key asks the server once, after the pause (debounce 250 ms).
#[test]
fn kittest_months_typing_asks_once_after_the_pause() {
    let mut r = Rig::new();
    r.frames(8);
    let (ctx, store) = (r.ctx.clone(), r.store.clone());
    r.lib.urls.borrow_mut().clear();
    for q in ["p", "p2", "p20", "p202", "p2022"] {
        r.pm.shell_query(&ctx, &store, q);
        r.frames(3);
    }
    assert!(r.lib.urls.borrow().iter().all(|u| !u.contains("months=1")), "nothing asked while typing: {:?}", r.lib.urls.borrow());
    r.frames(40);
    let counts: Vec<String> = r.lib.urls.borrow().iter().filter(|u| u.contains("months=1")).cloned().collect();
    assert_eq!(counts.len(), 1, "{counts:?}");
    assert!(counts[0].ends_with("&q=p2022"), "{counts:?}");
}

/// REVIEW PROBE (r1012 e1): month rows of an older search that arrive after a newer search never show.
#[test]
fn kittest_r1012_stale_search_months_never_show() {
    let mut r = Rig::new();
    r.frames(8);
    let (ctx, store) = (r.ctx.clone(), r.store.clone());
    r.lib.hold.set(true);
    r.pm.shell_query(&ctx, &store, "p2022");
    r.frames(40);
    let old: Vec<_> = r.lib.held.borrow_mut().drain(..).collect();
    assert!(!old.is_empty(), "old search asked months");
    r.pm.shell_query(&ctx, &store, "p20220");
    r.frames(40);
    r.lib.hold.set(false);
    let new: Vec<_> = r.lib.held.borrow_mut().drain(..).collect();
    assert!(!new.is_empty(), "new search asked months");
    for (d, b) in new {
        d(Ok((200, b)));
    }
    r.frames(4);
    for (d, b) in old {
        d(Ok((200, b)));
    }
    r.frames(20);
    let ids = r.ids();
    assert!(
        !ids.is_empty() && ids.iter().all(|i| i.starts_with("p20220")),
        "stale rows shown: {:?}",
        ids.iter().filter(|i| !i.starts_with("p20220")).take(5).collect::<Vec<_>>()
    );
    assert!(r.pm.months.list.iter().all(|m| m.0.starts_with("2022-0")), "{:?}", r.pm.months.list);
}

/// REVIEW PROBE (r1012 e2): Select all ids of an older search, arriving after a newer search, select nothing.
#[test]
fn kittest_r1012_stale_select_ids_dropped() {
    let mut r = Rig::new();
    r.frames(8);
    let (ctx, store) = (r.ctx.clone(), r.store.clone());
    r.pm.shell_query(&ctx, &store, "p2022");
    r.frames(40);
    r.lib.hold.set(true);
    r.pm.select_all();
    r.frames(4);
    let held: Vec<_> = r.lib.held.borrow_mut().drain(..).collect();
    assert_eq!(held.len(), 1, "ids asked once");
    r.lib.hold.set(false);
    r.pm.shell_query(&ctx, &store, "p2023");
    r.frames(40);
    for (d, b) in held {
        d(Ok((200, b)));
    }
    r.frames(6);
    let sel = &r.pm.alb.selected;
    assert!(sel.iter().all(|i| i.starts_with("p2023")), "stale ids selected: {}", sel.len());
}

/// REVIEW PROBE (r1012 f): Ctrl+A inside the typing pause selects the OLD search's (here: the whole library's) ids.
#[test]
fn kittest_r1012_select_all_inside_typing_pause() {
    let mut r = Rig::new();
    r.frames(8);
    let (ctx, store) = (r.ctx.clone(), r.store.clone());
    r.pm.shell_query(&ctx, &store, "p2022");
    r.frames(1);
    r.pm.select_all();
    r.frames(2);
    let during = r.pm.alb.selected.len();
    let bulk = r.pm.selection().len();
    r.frames(40);
    let after = r.pm.alb.selected.len();
    println!("R1012F during_pause={during} bulk_ids={bulk} after_pause={after} months_total={}", r.pm.months.list.iter().map(|m| m.1).sum::<u64>());
    assert!(during <= 360, "inside the pause Select all holds {during} ids (bulk action would get {bulk}), search finds 360");
    assert_eq!(after, 360, "after the pause");
}

/// r1012 (card 312 P3.4 round 2): typing, then Ctrl+A within the 250 ms pause selects the NEW search's pictures:
/// the ids are asked with the words in the box, the selection is never wider than what the search finds
/// (frame by frame, so no bulk action in the pause gets the old words' pictures), and it ends equal to them.
#[test]
fn kittest_months_ctrl_a_inside_typing_pause_selects_the_new_search() {
    let mut r = Rig::new();
    r.frames(8);
    let (ctx, store) = (r.ctx.clone(), r.store.clone());
    // An earlier Select all under other words: it must not leak into the new search either.
    r.pm.shell_query(&ctx, &store, "p2023");
    r.frames(40);
    r.pm.select_all();
    r.frames(6);
    assert_eq!(r.pm.alb.selected.len(), 360, "p2023 found 12 months of 30");
    r.lib.urls.borrow_mut().clear();
    r.pm.shell_query(&ctx, &store, "p2022");
    r.frames(2); // ~32 ms: well inside the pause
    r.events.push(egui::Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND });
    let mut widest = 0;
    for _ in 0..40 {
        r.frame();
        let sel = r.pm.selection();
        assert!(
            sel.iter().all(|i| i.starts_with("p2022")),
            "a picture outside the search is selected: {:?}",
            sel.iter().find(|i| !i.starts_with("p2022"))
        );
        widest = widest.max(sel.len());
    }
    let asked: Vec<String> = r.lib.urls.borrow().iter().filter(|u| u.contains("&ids=1")).cloned().collect();
    assert!(!asked.is_empty() && asked.iter().all(|u| u.ends_with("&q=p2022")), "ids asked with the old words: {asked:?}");
    let want: std::collections::BTreeSet<String> = r.lib.found("&q=p2022").into_iter().map(|p| p.0).collect();
    let got: std::collections::BTreeSet<String> = r.pm.alb.selected.iter().cloned().collect();
    assert_eq!(want.len(), 360);
    assert!(widest <= 360, "the selection grew to {widest}");
    assert_eq!(got, want, "Select all = the new search's pictures");
    assert_eq!(r.pm.selection().len(), 360, "the bulk actions get exactly them");
}

fn key_event(key: egui::Key) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }
}

/// r1012 round 2 (card 312 P3.4): Ctrl+A then Escape inside the typing pause: the pending Select all is cancelled,
/// so once the pause ends nothing is selected and no ids were asked for.
#[test]
fn kittest_months_escape_in_typing_pause_cancels_select_all() {
    let mut r = Rig::new();
    r.frames(8);
    let (ctx, store) = (r.ctx.clone(), r.store.clone());
    r.pm.shell_query(&ctx, &store, "p2022");
    r.frames(2); // well inside the 250 ms pause
    r.events.push(egui::Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND });
    r.frames(1);
    assert!(r.pm.months.ids_wanted, "Ctrl+A in the pause is waiting for the months");
    r.lib.urls.borrow_mut().clear();
    r.events.push(key_event(egui::Key::Escape));
    r.frames(1);
    assert!(!r.pm.months.ids_wanted, "Escape cancelled the pending Select all");
    r.frames(40); // the pause ends, the months come in
    assert_eq!(r.pm.alb.selected.len(), 0, "after the pause nothing is selected");
    let asked = r.lib.urls.borrow().iter().filter(|u| u.contains("&ids=1")).count();
    assert_eq!(asked, 0, "no ids were asked for");
}

/// Every other way of clearing the selection cancels a pending Select all too, and an ids reply that is
/// already on its way is thrown away.
#[test]
fn kittest_months_clearing_the_selection_cancels_select_all() {
    let mut r = Rig::new();
    r.frames(8);
    let (ctx, store) = (r.ctx.clone(), r.store.clone());
    r.pm.shell_query(&ctx, &store, "p2022");
    r.frames(40);
    // Clicking the empty background / any clear_selection call, before the ask goes out.
    r.pm.months.ids_wanted = true;
    r.pm.clear_selection();
    assert!(!r.pm.months.ids_wanted);
    // A reply already asked for: Select all, then cleared before the answer is taken.
    r.pm.select_all();
    r.frames(1);
    assert!(r.pm.months.ids_asked.is_some(), "the ids were asked for");
    r.pm.clear_selection();
    r.frames(10);
    assert_eq!(r.pm.alb.selected.len(), 0, "the late reply is dropped");
    // The reply handler on its own: an unasked reply selects nothing.
    let q = r.pm.months.q.clone();
    let req = r.pm.list_request;
    r.pm.take_select_ids(req, q, Some(serde_json::json!({"ids": ["p2022-1"]})));
    assert_eq!(r.pm.alb.selected.len(), 0, "a reply nobody is waiting for selects nothing");
}

/// Card 312 counts follow-up: two counts requests are on their way (the newer asked after another change); the
/// OLDER answer arrives last. The side menu keeps the newer numbers: a late stale reply is dropped.
#[test]
fn kittest_late_stale_counts_reply_is_dropped() {
    let mut r = Rig::new();
    r.frames(8);
    let (ctx, store) = (r.ctx.clone(), r.store.clone());
    let folder = r.pm.folder.clone().unwrap_or_default();
    r.lib.hold_counts.set(true);
    r.pm.list(&ctx, &store, &folder);
    r.frames(3);
    r.lib.pics.borrow_mut().push(("p20231202".to_string(), "2023-12-02T10:00:00".to_string()));
    r.lib.stamp.set(3);
    r.pm.list(&ctx, &store, &folder);
    r.frames(3);
    r.lib.hold_counts.set(false);
    let mut held: Vec<_> = r.lib.held_counts.borrow_mut().drain(..).collect();
    assert!(held.len() >= 2, "two counts requests on their way: {}", held.len());
    let n_of = |b: &[u8]| serde_json::from_slice::<Json>(b).unwrap()["folders"]["ada"].as_u64().unwrap();
    let (old, new) = (n_of(&held[0].1), n_of(&held.last().unwrap().1));
    assert!(new > old, "the newer answer holds one more picture ({old} then {new})");
    // The newer first, then the older (late).
    held.reverse();
    for (d, b) in held {
        d(Ok((200, b)));
    }
    r.frames(4);
    assert_eq!(r.pm.counts.as_ref().and_then(|c| c.get("ada")).copied(), Some(new), "the late stale reply did not overwrite the newer numbers");
}
