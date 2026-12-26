//! Card 45: "Map detail", its rows for every answer of the server, and its buttons pressed for real.
use super::*;
use crate::store::Done;

const GB: u64 = 1_000_000_000;

fn answer(rows: Json, job: Json, free: u64) -> Json {
    json!({"map": {"version": "aa-1", "level": 6}, "detail": {"owner": true, "outside": false, "rows": rows, "job": job, "free": free, "spare": GB}})
}
fn cities(in_use: bool) -> Json {
    json!({"id": "c", "name": "Cities", "level": 6, "bytes": 19_400_000, "comes_with": true, "in_use": in_use})
}
fn towns() -> Json {
    json!({"id": "t", "name": "Towns", "level": 8, "bytes": 170_509_880, "offer": {"id": "t", "bytes": 170_509_880}})
}
fn villages() -> Json {
    json!({"id": "v", "name": "Villages", "level": 10, "bytes": 1_300_000_000, "offer": {"id": "v", "bytes": 1_300_000_000}})
}
fn job(level: u64, running: bool, why: Json) -> Json {
    json!({"id": if level == 8 { "t" } else { "v" }, "name": "x", "level": level, "bytes": 1_300_000_000, "got": 412_000_000, "running": running, "why": why})
}
fn with(mut row: Json, more: Json) -> Json {
    more.as_object().unwrap().iter().for_each(|(k, v)| row[k] = v.clone());
    row
}
fn buttons(r: &Row) -> Vec<(&str, bool)> {
    r.acts.iter().map(|a| (a.words, a.on)).collect()
}
fn one(state: &Json, i: usize) -> Row {
    row(state, &state["detail"]["rows"][i])
}

#[test]
fn sizes_are_short_and_free_space_is_never_rounded_up() {
    for (b, w) in [
        (412_000_000, "412 MB"),
        (170_509_880, "171 MB"),
        (999_700_000, "1 GB"),
        (GB, "1 GB"),
        (1_300_000_000, "1.3 GB"),
        (212_900_000_000, "212 GB"),
    ] {
        assert_eq!(size_words(b), w);
    }
    assert_eq!(free_words(1_990_000_000), "1.9 GB");
}

#[test]
fn nothing_extra_offers_both_maps() {
    let s = answer(json!([cities(true), towns(), villages()]), Json::Null, 212 * GB);
    assert!(one(&s, 0).in_use && one(&s, 0).acts.is_empty(), "Cities can't be removed");
    assert_eq!(buttons(&one(&s, 1)), [("Download", true)]);
    assert_eq!(buttons(&one(&s, 2)), [("Download", true)]);
    assert_eq!(foot(&s["detail"]), "This server has 212 GB free. Larger maps come from Starbase's own page on github.com. Map data © OpenStreetMap");
    let mut unknown = s.clone();
    unknown["detail"]["free"] = Json::Null;
    assert!(foot(&unknown["detail"]).starts_with("Larger maps"), "free space unknown: not mentioned");
    assert_eq!(buttons(&one(&unknown, 2)), [("Download", true)], "the server checks it again");
}

#[test]
fn a_running_download_can_be_stopped_and_no_other_started() {
    let s = answer(json!([cities(true), towns(), villages()]), job(10, true, Json::Null), 212 * GB);
    let v = one(&s, 2);
    assert_eq!(buttons(&v), [("Stop", true)]);
    let (done, words) = v.progress.unwrap();
    assert!((done - 412.0 / 1300.0).abs() < 1e-4);
    assert_eq!(words, "Downloading: 412 MB of 1.3 GB. It goes on when you leave this page.");
    assert_eq!(buttons(&one(&s, 1)), [("Download", false)]);
}

#[test]
fn a_failed_download_says_why_and_offers_continue_and_discard() {
    let s = answer(json!([cities(true), towns(), villages()]), job(10, false, json!("github.com can't be reached.")), 212 * GB);
    let v = one(&s, 2);
    assert_eq!(buttons(&v), [("Continue", true), ("Discard", true)]);
    assert_eq!(
        v.problem.unwrap(),
        (MessageTone::Problem, "The download stopped: github.com can't be reached. The 412 MB already here is kept.".to_string())
    );
    let s = answer(json!([cities(true), towns(), villages()]), job(10, false, Json::Null), 212 * GB);
    assert_eq!(one(&s, 2).problem.unwrap().1, "The download was stopped. The 412 MB already here is kept.");
    let s = answer(json!([cities(true), towns(), villages()]), with(job(10, false, Json::Null), json!({"old": true})), 212 * GB);
    assert_eq!(buttons(&one(&s, 2)), [("Discard", true)], "of a map not offered any more");
}

#[test]
fn too_little_space_turns_the_button_off_and_says_how_much() {
    let s = answer(json!([cities(true), towns(), villages()]), Json::Null, 1_900_000_000);
    assert_eq!(buttons(&one(&s, 1)), [("Download", true)], "Towns fits");
    let v = one(&s, 2);
    assert_eq!(buttons(&v), [("Download", false)]);
    assert_eq!(
        v.problem.unwrap(),
        (MessageTone::Warning, "Not enough space. It needs 1.3 GB and 1 GB must stay free; this server has 1.9 GB free.".to_string())
    );
    // What is here already doesn't have to fit again.
    let s = answer(json!([cities(true), towns(), villages()]), job(10, false, Json::Null), 1_900_000_000);
    assert_eq!(buttons(&one(&s, 2)), [("Continue", true), ("Discard", true)]);
}

#[test]
fn an_installed_map_can_be_removed_updated_and_holds_the_smaller_one() {
    let here = json!({"here": true, "in_use": true, "offer": null});
    let s = answer(json!([cities(false), with(towns(), json!({"included_in": "Villages"})), with(villages(), here)]), Json::Null, 212 * GB);
    assert_eq!(buttons(&one(&s, 2)), [("Remove", true)]);
    let t = one(&s, 1);
    assert!(t.acts.is_empty() && t.sentence == "Included in Villages.");
    assert!(one(&s, 0).sentence.contains("Comes with Starbase"));
    assert!(foot(&s["detail"]).contains("Only one larger map is kept"));
    let newer = json!({"here": true, "in_use": true, "offer": {"id": "n", "bytes": 1_400_000_000}});
    let s = answer(json!([cities(false), towns(), with(villages(), newer)]), Json::Null, 212 * GB);
    let v = one(&s, 2);
    assert_eq!(buttons(&v), [("Update", true), ("Remove", true)]);
    assert_eq!((v.acts[0].id.as_str(), v.acts[1].id.as_str()), ("n", "v"), "each button names its own file");
    assert!(v.sentence.ends_with("A newer map is there: 1.4 GB."));
}

#[test]
fn a_faulty_map_and_a_full_disk_are_explained() {
    let bad = json!({"here": true, "in_use": false, "fault": "it was made for another version of Starbase"});
    let s = answer(json!([cities(true), with(towns(), bad)]), Json::Null, 212 * GB);
    let t = one(&s, 1);
    assert_eq!(t.problem.unwrap().1, "This map can't be used: it was made for another version of Starbase.");
    assert!(t.acts.iter().any(|a| a.words == "Remove"));
    let s = answer(json!([cities(true), with(towns(), json!({"said": "The download stopped: this server's disk is full."}))]), Json::Null, 212 * GB);
    assert_eq!(one(&s, 1).problem.unwrap().0, MessageTone::Problem);
}

/// The words follow what is really here: the map that is left, and a map from outside.
#[test]
fn the_words_say_which_map_is_left() {
    let here = |used: bool| with(towns(), json!({"here": true, "in_use": used, "offer": null}));
    let d = |rows: Json| answer(rows, Json::Null, 212 * GB)["detail"].clone();
    assert_eq!(left_after(&d(json!([cities(false), here(true), villages()])), "t"), "The map goes back to Cities.");
    // A server without the map that comes with Starbase shows the app's own.
    assert_eq!(left_after(&d(json!([here(true), villages()])), "t"), "The map goes back to countries and the largest cities.");
    // One that can't be used was never shown.
    assert_eq!(left_after(&d(json!([cities(true), here(false), villages()])), "t"), "The map shown in Places stays the same.");

    let outside = |rows: Json| {
        let mut s = answer(rows, Json::Null, 212 * GB);
        s["detail"]["outside"] = json!(true);
        outside_words(&s)
    };
    let none = |r: Json| with(r, json!({"offer": null}));
    assert!(outside(json!([cities(false), none(towns()), none(villages())])).contains("nothing to choose"));
    let words = outside(json!([cities(false), here(false), none(villages())]));
    assert!(words.contains("taken away below") && !words.contains("nothing to choose"), "{words}");
}

type Call = (Method, String, Option<Json>, Option<Done>);

#[derive(Default)]
struct Net(RefCell<Vec<Call>>);
impl crate::store::Store for Net {
    fn call(&self, _: &egui::Context, m: Method, url: &str, body: Option<Vec<u8>>, done: Done) {
        self.0.borrow_mut().push((m, url.into(), body.map(|b| serde_json::from_slice(&b).unwrap()), Some(done)));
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

struct Page {
    ctx: egui::Context,
    net: Rc<Net>,
    d: MapDetail,
    t: f64,
    width: f32,
    /// Where the last frame drew each control. Only the frame itself knows.
    seen: std::collections::BTreeMap<String, egui::Rect>,
}
impl Page {
    fn new(width: f32, state: &Json) -> Page {
        let mut p = Page { ctx: egui::Context::default(), net: Rc::default(), d: MapDetail::default(), t: 10.0, width, seen: Default::default() };
        p.frame(vec![]);
        p.reply(200, state);
        p.frame(vec![]);
        p.frame(vec![]);
        p
    }
    fn frame(&mut self, events: Vec<egui::Event>) {
        self.t += 0.02;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(self.width, 900.0));
        let input = egui::RawInput { time: Some(self.t), screen_rect: Some(screen), events, ..Default::default() };
        let (d, store) = (&mut self.d, Backend(self.net.clone()));
        let seen = &mut self.seen;
        let mut out = self.ctx.run_ui(input, |ui| {
            d.ui(ui, &store, "m");
            let maps = ["towns", "villages", "cities"];
            let parts = ["download", "stop", "continue", "discard", "remove", "update", "in-use", "progress", "problem"];
            let names = maps.iter().flat_map(|m| parts.iter().map(move |p| format!("m:{m}:{p}"))).chain([
                "m".to_string(),
                "m:remove-map:ok".into(),
                "m:remove-map:cancel".into(),
            ]);
            *seen = names.filter_map(|n| house::target_rect(ui.ctx(), &n).map(|r| (n, r))).collect();
        });
        out.textures_delta.clear();
    }
    /// Answers every open request.
    fn reply(&self, status: u16, v: &Json) -> usize {
        let open: Vec<Done> = self.net.0.borrow_mut().iter_mut().filter_map(|c| c.3.take()).collect();
        let n = open.len();
        open.into_iter().for_each(|d| d(Ok((status, v.to_string().into_bytes()))));
        n
    }
    fn press(&mut self, target: &str) {
        let at = self.seen.get(target).unwrap_or_else(|| panic!("no {target}")).center();
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![egui::Event::PointerMoved(at)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
        self.frame(vec![]);
    }
    fn posts(&self) -> Vec<(String, Json)> {
        self.net.0.borrow().iter().filter(|c| c.0 == Method::Post).map(|c| (c.1.clone(), c.2.clone().unwrap())).collect()
    }
    fn gets(&self) -> usize {
        self.net.0.borrow().iter().filter(|c| c.0 == Method::Get).count()
    }
}

/// Download is sent once, with the id of the file shown; nothing can be pressed until the server
/// answered; then the state is asked for again and followed while the download runs.
#[test]
fn a_press_sends_the_files_own_id_once() {
    let s = answer(json!([cities(true), towns(), villages()]), Json::Null, 212 * GB);
    let mut p = Page::new(640.0, &s);
    p.press("m:villages:download");
    p.press("m:towns:download");
    assert_eq!(p.posts(), [("api/photos/map/download".to_string(), json!({"id": "v"}))]);
    let before = p.gets();
    p.reply(200, &json!({}));
    p.frame(vec![]);
    assert_eq!(p.gets(), before + 1);
    p.reply(200, &answer(json!([cities(true), towns(), villages()]), job(10, true, Json::Null), 212 * GB));
    p.frame(vec![]);
    assert!(p.seen.contains_key("m:villages:progress"));
    p.t += RUNNING;
    p.frame(vec![]);
    assert_eq!(p.gets(), before + 2, "followed");
}

/// Removing asks first; Cancel sends nothing. An answer "no" is shown.
#[test]
fn removing_asks_first_and_a_refusal_is_shown() {
    let here = json!({"here": true, "in_use": true, "offer": null});
    let mut p = Page::new(640.0, &answer(json!([cities(false), towns(), with(villages(), here)]), Json::Null, 212 * GB));
    p.press("m:villages:remove");
    assert!(p.d.asks() && p.posts().is_empty());
    p.press("m:remove-map:cancel");
    assert!(!p.d.asks() && p.posts().is_empty());
    p.press("m:villages:remove");
    p.press("m:remove-map:ok");
    assert_eq!(p.posts(), [("api/photos/map/remove".to_string(), json!({"id": "v"}))]);
    p.reply(409, &json!({"error": "This map isn't here any more."}));
    p.frame(vec![]);
    assert_eq!(p.d.said.as_deref(), Some("This map isn't here any more."));
}

/// An answer that was on its way before a button was pressed doesn't bring the old state back.
#[test]
fn a_late_answer_is_left_out() {
    let s = answer(json!([cities(true), towns(), villages()]), Json::Null, 212 * GB);
    let mut p = Page::new(640.0, &s);
    p.t += QUIET;
    p.frame(vec![]);
    let late = p.net.0.borrow_mut().last_mut().unwrap().3.take().unwrap();
    p.press("m:villages:download");
    p.reply(200, &json!({}));
    p.frame(vec![]);
    p.reply(200, &answer(json!([cities(true), towns(), villages()]), job(10, true, Json::Null), 212 * GB));
    p.frame(vec![]);
    late(Ok((200, s.to_string().into_bytes())));
    p.frame(vec![]);
    assert_eq!(p.d.state.as_ref().unwrap()["detail"]["job"]["running"], true);
}

/// Every button lies inside the page, also on a phone, and none over another.
#[test]
fn every_button_has_room_also_on_a_phone() {
    let newer = json!({"here": true, "in_use": true, "offer": {"id": "n", "bytes": 1_400_000_000}});
    let installed = answer(json!([cities(false), towns(), with(villages(), newer)]), Json::Null, 212 * GB);
    let failed = answer(json!([cities(true), towns(), villages()]), job(10, false, json!("github.com can't be reached.")), 212 * GB);
    for width in [260.0, 366.0, 640.0] {
        for (s, names) in [(&installed, ["in-use", "update", "remove"].as_slice()), (&failed, ["continue", "discard"].as_slice())] {
            let p = Page::new(width, s);
            let all: Vec<egui::Rect> = names.iter().map(|n| p.seen[&format!("m:villages:{n}")]).collect();
            for (i, r) in all.iter().enumerate() {
                assert!(r.left() >= 0.0 && r.right() <= width, "{width}: {} at {r:?}", names[i]);
                assert!(!all[..i].iter().any(|o| o.intersects(*r)), "{width}: {} lies over another", names[i]);
            }
        }
    }
}

/// Somebody who isn't the owner: what is in use, no sizes, no buttons, nothing about the server.
#[test]
fn others_see_what_is_in_use_and_nothing_to_press() {
    let s = json!({"map": {"version": "aa-1", "level": 6}, "detail": {"owner": false, "outside": false}});
    let p = Page::new(640.0, &s);
    assert!(p.seen.contains_key("m"));
    assert!(!p.seen.contains_key("m:towns:download"));
    assert!(for_others(Some(6)).contains("can add towns and villages"));
    assert!(!for_others(Some(10)).contains("add"));
}

/// The map changed: Places hears of it at once; the first answer is no change.
#[test]
fn a_change_of_the_map_is_told_to_the_page() {
    let s = answer(json!([cities(true)]), Json::Null, GB);
    let mut p = Page::new(640.0, &s);
    assert_eq!(changes(&p.ctx), 0);
    p.t += QUIET;
    p.frame(vec![]);
    p.reply(200, &with(s, json!({"map": {"version": "bb-1", "level": 8}})));
    p.frame(vec![]);
    assert_eq!(changes(&p.ctx), 1);
}
