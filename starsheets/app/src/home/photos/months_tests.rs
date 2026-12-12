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
    fn full_lists(&self) -> usize {
        self.urls.borrow().iter().filter(|u| u.starts_with("api/photos?all=1&sort")).count()
    }
}

impl Store for Lib {
    fn call(&self, _: &egui::Context, _: Method, url: &str, _: Option<Vec<u8>>, done: Done) {
        if !url.starts_with("api/photos?") {
            return; // pictures, albums, settings: not asked about here
        }
        self.urls.borrow_mut().push(url.to_string());
        let g = format!("1.0.{}", self.stamp.get());
        let all = self.sorted();
        let body = if url.starts_with("api/photos?all=1&months=1") {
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
}

impl Rig {
    /// All photos, newest first, opened on ada's library.
    fn new() -> Rig {
        let lib = Rc::new(Lib::new());
        let mut pm = PhotoMode { on: true, newest_first: true, ..Default::default() };
        Rig { ctx: egui::Context::default(), store: Backend(lib.clone()), lib, pm, t: 10.0 }
    }

    fn frame(&mut self) {
        self.t += 0.016;
        let input = egui::RawInput {
            time: Some(self.t),
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 900.0))),
            ..Default::default()
        };
        let (pm, store) = (&mut self.pm, &self.store);
        let mut out = self.ctx.run_ui(input, |ui| {
            pm.logic(&ui.ctx().clone(), store, Some("ada".into()));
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
