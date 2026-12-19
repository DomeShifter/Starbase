//! Card 319 v3 S6a: ticks, tally and the v3 Keep body from the server's v3 answer. The scenes are
//! design v3's A-D on James's 11 Dec group, built from the server's REAL reply (scene A json):
//! A best.jpg (1 file, version 1 best, Keep), B same.jpg (2 files, Bin: no people tags),
//! C c.jpg (1 file, version 2 best, Keep), D small.jpg (3 files, Bin: smaller picture).
//! Every check is by ids and labels: tally = button = chip sum = the bin ids sent (rule 16).
use super::header_tests::{counts, page, reply};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value as Json, json};

pub(super) const A: &str = "701649ace2b33c52";
pub(super) const B: [&str; 2] = ["489230a41723f9d5", "9bb372045fe9958e"];
pub(super) const C: &str = "c0";
pub(super) const D: [&str; 3] = ["534a8c15db4b8f5e", "c76fe15b71a0f90f", "6e2df35e95e65202"];

/// The server's v3 part (lookalike_route.rs); the version number is in the name (A/B 1, C/D 2).
fn v3(p: &mut Json, default: &str, reason: &str) {
    let version = if ["c.jpg", "small.jpg"].contains(&p["name"].as_str().unwrap_or("")) { 2 } else { 1 };
    p["v3"] = json!({"version": version, "version_best": "", "default": default, "default_reason": reason, "hard": null, "mine": true});
}

/// Design v3 scene A (default): A keep, B bin, C keep, D bin = Keep 2 + Bin 5 = 7 files.
pub(super) fn scene(g: &mut Json) {
    let mut c = g["photos"][0].clone();
    c["id"] = C.into();
    c["name"] = "c.jpg".into();
    c["where"] = "ann/Pics/G".into();
    c["best"] = false.into();
    c["version"]["files"] = json!([{"id": C, "name": "c.jpg", "folder": "ann/Pics/G", "size": 869, "bucket": "keep"}]);
    let photos = g["photos"].as_array_mut().unwrap();
    photos.insert(2, c);
    photos[1]["version"]["why"]["key"] = "lost.no_people_tags".into();
    v3(&mut photos[0], "keep", "best");
    v3(&mut photos[1], "bin", "lesser");
    v3(&mut photos[2], "keep", "best");
    v3(&mut photos[3], "bin", "lesser");
    counts(g, 4, 7, 2, 5, json!({"lost.no_people_tags": 1, "lost.smaller_picture": 1}));
}

fn ids(list: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = list.iter().map(|s| s.to_string()).collect();
    v.sort();
    v
}

/// The v3 Keep body as the page would send it now: (bin, chosen), sorted.
fn sent(h: &egui_kittest::Harness<'static, super::super::PhotoMode>) -> (Vec<String>, Vec<String>) {
    let body = h.state().dups.look.groups[0].v3_keep_body().expect("a v3 Keep body");
    assert!(body.get("keep").is_none() && body["lookalike"]["stamp"].is_string(), "v3 shape: {body}");
    let list = |k: &str| {
        let mut v: Vec<String> = body[k].as_array().unwrap().iter().map(|i| i.as_str().unwrap().to_string()).collect();
        v.sort();
        v
    };
    (list("bin"), list("chosen"))
}

fn tick(h: &mut egui_kittest::Harness<'static, super::super::PhotoMode>, label: &str) {
    h.get_by_label_contains(label).click();
    h.run_steps(3);
}

#[test]
fn kittest_v3_scene_a_defaults_tally_button_chips_and_bin_ids_agree() {
    let h = page(&reply(scene));
    assert!(h.query_by_label("Keep 2 files, bin 5").is_some(), "the button follows the ticks");
    assert!(h.query_by_label("Keep 2 files").is_some() && h.query_by_label("Bin 5 files").is_some() && h.query_by_label("= 7 files").is_some());
    assert!(h.query_by_label("No people tags · 2 files").is_some() && h.query_by_label("Smaller picture · 3 files").is_some(), "chips in files");
    assert!(h.query_by_label("Bin this copy (1 file): best.jpg in A").is_some(), "a box on the best copy too");
    assert!(h.query_by_label("Bin this copy (1 file): c.jpg in G").is_some(), "and on version 2's best");
    let (bin, chosen) = sent(&h);
    assert_eq!(bin, ids(&[B[0], B[1], D[0], D[1], D[2]]), "the bin list is the ticked columns");
    assert!(chosen.is_empty(), "nothing overridden");
}

#[test]
fn kittest_v3_scene_b_unticking_d_sends_d_in_chosen() {
    let mut h = page(&reply(scene));
    tick(&mut h, "Bin this copy (3 files)");
    assert!(h.query_by_label("Keep 5 files, bin 2").is_some());
    assert!(h.query_by_label("Keep 5 files").is_some() && h.query_by_label("Bin 2 files").is_some());
    assert!(h.query_by_label("Smaller picture · 3 files").is_none() && h.query_by_label("No people tags · 2 files").is_some());
    assert!(h.query_by_label("You chose Keep").is_some(), "the override says so");
    let (bin, chosen) = sent(&h);
    assert_eq!(bin, ids(&B), "only B goes");
    assert_eq!(chosen, ids(&D), "D was a default Bin: named in chosen");
}

#[test]
fn kittest_v3_scene_c_ticking_c_greys_a_with_the_hover() {
    let mut h = page(&reply(scene));
    assert!(!h.get_by_label("Bin this copy (1 file): best.jpg in A").accesskit_node().is_disabled(), "C still keeps a file");
    tick(&mut h, "Bin this copy (1 file): c.jpg in G");
    assert!(h.get_by_label("Bin this copy (1 file): best.jpg in A").accesskit_node().is_disabled(), "A is the last kept column");
    assert!(h.query_by_label("Keep 1 file, bin 6").is_some(), "design scene C: 1 + 6 = 7");
    assert!(h.query_by_label("You chose Bin · 1 file").is_some(), "the override is a chip too");
    assert!(h.query_by_label("No people tags · 2 files").is_some() && h.query_by_label("Smaller picture · 3 files").is_some());
    let (bin, chosen) = sent(&h);
    assert_eq!(bin, ids(&[B[0], B[1], C, D[0], D[1], D[2]]));
    assert_eq!(chosen, ids(&[C]), "C was a default Keep: named in chosen");
    // egui shows a tooltip only after `tooltip_delay` with a still pointer; the harness clock
    // moves by step_dt per step, so drop the delay instead of guessing a step count.
    h.ctx.all_styles_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let at = h.get_by_label("Bin this copy (1 file): best.jpg in A").accesskit_node().bounding_box();
    h.get_by_label("Bin this copy (1 file): best.jpg in A").hover();
    h.run_steps(6);
    if h.query_by_label_contains("A group always keeps at least one copy").is_none() {
        eprintln!("DIAG hover box at {at:?} in a 900x700 window");
    }
    assert!(h.query_by_label_contains("A group always keeps at least one copy").is_some(), "the hover says why");
    assert!(!sent(&h).0.contains(&A.to_string()), "A is never sent");
}

/// Design scene D / U2: one of D's files is Ben's. It counts under Keep and is never sent.
#[test]
fn kittest_v3_scene_d_bens_file_is_kept_and_never_sent() {
    let h = page(&reply(|g| {
        scene(g);
        let p = &mut g["photos"][3];
        p["copies"] = json!([D[1]]);
        p["version"]["files"][2]["bucket"] = "stay".into();
    }));
    assert!(h.query_by_label("Bin · 2 of 3 files").is_some(), "partial verdict");
    assert!(h.query_by_label_contains("Bin this copy (2 of 3 files)").is_some());
    assert!(h.query_by_label("1 file is not yours, so it is kept").is_some());
    assert!(h.query_by_label("Keep 3 files, bin 4").is_some() && h.query_by_label("Smaller picture · 2 files").is_some());
    let (bin, _) = sent(&h);
    assert_eq!(bin, ids(&[B[0], B[1], D[0], D[1]]), "never Ben's file");
}

/// RS: the toast names what moved, and its Undo goes back by this Keep's id with the binned list.
#[test]
fn kittest_v3_keep_toast_names_what_moved_and_undo_sends_the_keep_id() {
    let r = json!({"binned": [{"id": B[0], "bin": "b1"}, {"id": B[1], "bin": "b2"}], "not_binned": [], "keep_id": "k1",
        "say": "Moved to the kept copy: people tags, 1 star."});
    let (text, undo) = super::super::lookalike_v3::kept(&r, 7, A);
    assert_eq!(text, "Kept 5 files. Moved 2 files to the Bin. Moved to the kept copy: people tags, 1 star.");
    assert_eq!(undo, json!({"keep_id": "k1", "binned": r["binned"]}), "the v3 Undo: no `keep`, so the server's own record");
    let mut h = page(&reply(scene));
    h.state_mut().dups.look.kept = Some((text.clone(), Some(undo), 1e9));
    h.run_steps(3);
    assert!(h.query_by_label_contains("Kept 5 files. Moved 2 files to the Bin.").is_some());
    h.get_by_label("Undo").click();
    h.run_steps(3);
    assert!(h.state().dups.look.kept.is_none(), "Undo was sent and the toast closed");
}

/// Rule 6 (PR #955 review S1): a Hard column (D still being read) is never binned: no box, its
/// verdict says Keep, and even a forced tick leaves it out of the bin list, the tally and the button.
#[test]
fn kittest_v3_hard_column_is_never_sent_tallied_or_tickable() {
    let mut h = page(&reply(|g| {
        scene(g);
        g["photos"][3]["v3"]["default"] = "hard".into();
        g["photos"][3]["v3"]["hard"] = "reading".into();
    }));
    assert!(h.query_by_label_contains("): small.jpg").is_none(), "no Bin box on the Hard column");
    assert!(h.query_by_label("Keep · 3 files").is_some(), "the Hard column's verdict is Keep");
    assert!(h.query_by_label("Keep 5 files, bin 2").is_some(), "the button leaves the Hard files out");
    std::rc::Rc::make_mut(&mut h.state_mut().dups.look.groups)[0].pics[3].ticked = true;
    h.run_steps(3);
    assert!(h.query_by_label("Keep 5 files, bin 2").is_some() && h.query_by_label("Bin 2 files").is_some(), "a forced tick changes nothing");
    let (bin, chosen) = sent(&h);
    assert_eq!(bin, ids(&B), "never a Hard file");
    assert!(D.iter().all(|d| !chosen.contains(&d.to_string())), "nor in chosen");
}

/// Rule 7 (PR #955 review L1): "Make this the best copy" on a column that keeps none of my files
/// (D is Ben's) never ticks my last kept column (A) to Bin, so Keep never meets the server's 409.
#[test]
fn kittest_v3_make_best_never_ticks_my_last_kept_copy() {
    let mut h = page(&reply(|g| {
        scene(g);
        let p = &mut g["photos"][3];
        p["can_bin"] = false.into();
        p["copies"] = json!([]);
        p["v3"]["mine"] = false.into();
    }));
    tick(&mut h, "Bin this copy (1 file): c.jpg in G");
    std::rc::Rc::make_mut(&mut h.state_mut().dups.look.groups)[0].make_best(3);
    h.run_steps(3);
    assert!(!h.state().dups.look.groups[0].pics[0].ticked, "A, my last kept copy, stays unticked");
    assert!(!sent(&h).0.contains(&A.to_string()), "A is never sent");
    assert!(h.get_by_label("Bin this copy (1 file): best.jpg in A").accesskit_node().is_disabled(), "and its box is greyed");
}

// ---- Card 319 S6b: "Make this the best copy" inside its version (rule 12) + "Keep all" (rule 10).

/// Scene A with each version's best named (A for version 1, C for version 2) and what each copy
/// has recorded: C has a place that D lacks, so making D the best moves C's place onto D.
pub(super) fn scene6b(g: &mut Json) {
    scene(g);
    let photos = g["photos"].as_array_mut().unwrap();
    for (k, best) in [(0, A), (1, A), (2, C), (3, C)] {
        photos[k]["v3"]["version_best"] = best.into();
    }
    for (k, place) in [(0, false), (1, false), (2, true), (3, false)] {
        photos[k]["v3"]["has"] = json!({"date": false, "place": place, "camera": false});
    }
}

/// A server that records every request (method, url, body) and answers 200 `{}`.
#[derive(Default)]
struct Rec {
    calls: std::cell::RefCell<Vec<(String, Json)>>,
    /// The answers to the next Keep-all calls (front first); none = 200 `{}`.
    keepall: std::cell::RefCell<std::collections::VecDeque<(u16, Json)>>,
}

impl crate::store::Store for Rec {
    fn call(&self, _: &egui::Context, _: crate::store::Method, url: &str, body: Option<Vec<u8>>, done: crate::store::Done) {
        let b = body.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Json::Null);
        self.calls.borrow_mut().push((url.to_string(), b));
        let (st, v) = if url.ends_with("keepall") { self.keepall.borrow_mut().pop_front() } else { None }.unwrap_or((200, json!({})));
        done(Ok((st, v.to_string().into_bytes())));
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
}

/// `page`, but every request goes to `rec` (dups::tests::harness with another store).
fn page_rec(r: &Json, rec: std::rc::Rc<Rec>) -> egui_kittest::Harness<'static, super::super::PhotoMode> {
    let mut p = super::tests::base(1);
    p.dups.look.take(super::ALL, r);
    let store = crate::store::Backend(rec);
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .with_accessibility_check(false)
        .build_ui_state(move |ui, p: &mut super::super::PhotoMode| p.dups_ui(ui, &store, ""), p);
    crate::fonts::install();
    h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
    crate::theme::install(&h.ctx);
    h.run_steps(3);
    h
}

/// Rule 12: D becomes version 2's best. The badge, the Keep and the Bin move inside version 2
/// only (C, the old best, is binned: "You chose another copy"); C's place now moves to D (the
/// reasons are worked out again); version 1 (A kept, B binned) is exactly as it was.
#[test]
fn kittest_v3_s6b_make_best_stays_inside_its_version() {
    let mut h = page(&reply(scene6b));
    assert!(h.query_by_label_contains("Make this the best copy: c.jpg").is_none(), "not offered on a version's best");
    assert!(h.query_by_label_contains("Make this the best copy: best.jpg").is_none());
    assert!(h.query_by_label_contains("Make this the best copy: same.jpg").is_some());
    let before: Vec<(bool, bool)> = h.state().dups.look.groups[0].pics[..2].iter().map(|p| (p.ticked, p.best)).collect();
    h.get_by_label_contains("Make this the best copy: small.jpg").click();
    h.run_steps(3);
    let (bin, chosen) = sent(&h);
    assert_eq!(bin, ids(&[B[0], B[1], C]), "C, version 2's old best, is binned; D is kept");
    assert_eq!(chosen, ids(&[C, D[0], D[1], D[2]]), "both moved away from their defaults");
    assert!(h.query_by_label("Keep 4 files, bin 3").is_some(), "A (1) + D (3) kept");
    assert!(h.query_by_label("You chose another copy").is_some() && h.query_by_label("You chose another copy · 1 file").is_some());
    assert!(h.query_by_label("Its place moves to").is_some(), "C's place now moves to the new best");
    assert!(h.query_by_label_contains("Make this the best copy: small.jpg").is_none(), "D is now its version's best");
    assert!(h.query_by_label_contains("Make this the best copy: c.jpg").is_some(), "and C may be made best again");
    let after: Vec<(bool, bool)> = h.state().dups.look.groups[0].pics[..2].iter().map(|p| (p.ticked, p.best)).collect();
    assert_eq!(before, after, "version 1 never changes");
    assert!(h.query_by_label_contains("Make this the best copy: best.jpg").is_none(), "A is still version 1's best");
}

/// Rule 12 "allowed even if the old best was the last kept column" and rule 7 still holds: with
/// version 2 binned, A (version 1's best) is my last kept copy; making B the best keeps B, so A
/// may go. Making Ben's D version 2's best never bins C when C is my last kept copy.
#[test]
fn kittest_v3_s6b_last_kept_guard_still_holds() {
    let mut h = page(&reply(scene6b));
    tick(&mut h, "Bin this copy (1 file): c.jpg in G");
    assert!(h.get_by_label("Bin this copy (1 file): best.jpg in A").accesskit_node().is_disabled(), "A is the last kept column");
    h.get_by_label_contains("Make this the best copy: same.jpg").click();
    h.run_steps(3);
    let (bin, _) = sent(&h);
    assert!(bin.contains(&A.to_string()) && !bin.contains(&B[0].to_string()), "B kept, so A may go: {bin:?}");
    // Ben's D: C is the only copy of mine left unticked when version 1 is all binned.
    let mut h = page(&reply(|g| {
        scene6b(g);
        let p = &mut g["photos"][3];
        p["can_bin"] = false.into();
        p["copies"] = json!([]);
        p["v3"]["mine"] = false.into();
    }));
    {
        let grp = &mut std::rc::Rc::make_mut(&mut h.state_mut().dups.look.groups)[0];
        grp.pics[0].ticked = true;
        grp.pics[1].ticked = true;
    }
    h.run_steps(3);
    h.get_by_label_contains("Make this the best copy: small.jpg").click();
    h.run_steps(3);
    assert!(!h.state().dups.look.groups[0].pics[2].ticked, "C, my last kept copy, stays unticked");
    assert!(!sent(&h).0.contains(&C.to_string()), "C is never sent");
}

/// Rule 10: nothing ticked -> "Keep all 7 files" calls the Keep-all route with the group and its
/// stamp only (NO bin ids), the group hides; Undo sends `on: false` and shows it again.
#[test]
fn kittest_v3_s6b_keep_all_sends_no_bin_ids_hides_and_undo_shows() {
    let rec = std::rc::Rc::new(Rec::default());
    let mut h = page_rec(&reply(scene6b), rec.clone());
    tick(&mut h, "Bin this copy (2 files)");
    tick(&mut h, "Bin this copy (3 files)");
    let key = h.state().dups.look.groups[0].key.clone();
    let stamp = h.state().dups.look.groups[0].stamp.clone();
    assert!(!stamp.is_empty());
    assert!(!h.get_by_label("Keep all 7 files").accesskit_node().is_disabled(), "Keep all is a real button");
    h.get_by_label("Keep all 7 files").click();
    h.run_steps(3);
    let calls = rec.calls.borrow().clone();
    let keep: Vec<&(String, Json)> = calls.iter().filter(|(u, _)| u.contains("photos/duplicates/keep") || u.contains("keepall")).collect();
    assert_eq!(keep.len(), 1, "one call: {calls:?}");
    assert_eq!(keep[0].0, "api/photos/lookalikes/keepall");
    assert_eq!(keep[0].1, json!({"key": key, "stamp": stamp, "on": true}), "no bin ids, no chosen");
    assert!(h.state().dups.look.groups.is_empty(), "the group hides");
    assert!(h.query_by_label("Keep all 7 files").is_none());
    assert!(h.query_by_label_contains("Marked as reviewed. It shows again if a new copy appears.").is_some());
    h.get_by_label("Undo").click();
    h.run_steps(3);
    let calls = rec.calls.borrow().clone();
    assert_eq!(calls.last().unwrap(), &("api/photos/lookalikes/keepall".to_string(), json!({"key": key, "on": false})), "Undo: {calls:?}");
    assert_eq!(h.state().dups.look.groups.len(), 1, "Undo shows it again");
    assert!(h.query_by_label("Keep all 7 files").is_some());
}

/// The app's own inbox step for the Keep-all answers (what `PhotoMode::logic` does each frame).
fn drain(h: &mut egui_kittest::Harness<'static, super::super::PhotoMode>) {
    let got = std::mem::take(&mut *h.state().library_inbox.lock().unwrap());
    let now = h.ctx.input(|i| i.time);
    for g in got {
        if let super::super::Got::LookKeepAll(key, on, st, v) = g {
            h.state_mut().dups.look.keep_all_done(&key, on, st, &v, now);
        }
    }
    h.run_steps(3);
}

/// PR #960 review M1: the server refuses "Keep all" (409, stale stamp): the group shows again at
/// once with a plain message, and no "Marked as reviewed" bar is left.
#[test]
fn kittest_v3_s6b_refused_keep_all_shows_the_group_again() {
    for (st, v, text) in [
        (409, json!({"error": "This group changed.", "reload": true}), "This group changed. Reload to see it again. Nothing was binned."),
        (500, json!({"error": "server error"}), "Couldn't mark this group as reviewed. Nothing changed."),
    ] {
        let rec = std::rc::Rc::new(Rec::default());
        rec.keepall.borrow_mut().push_back((st, v));
        let mut h = page_rec(&reply(scene6b), rec.clone());
        tick(&mut h, "Bin this copy (2 files)");
        tick(&mut h, "Bin this copy (3 files)");
        h.get_by_label("Keep all 7 files").click();
        h.run_steps(3);
        drain(&mut h);
        assert_eq!(h.state().dups.look.groups.len(), 1, "a refused Keep all shows the group again ({st})");
        assert!(h.query_by_label("Keep all 7 files").is_some());
        assert!(h.query_by_label_contains(text).is_some(), "the message says why ({st})");
        assert!(h.query_by_label_contains("Marked as reviewed").is_none() && h.state().dups.look.keep_all.is_none(), "no Undo bar left");
    }
}

/// PR #960 review S1: the server refuses the Undo of "Keep all": the group stays hidden (the
/// server still hides it) and the message says so.
#[test]
fn kittest_v3_s6b_refused_undo_keeps_the_group_hidden() {
    let rec = std::rc::Rc::new(Rec::default());
    let mut h = page_rec(&reply(scene6b), rec.clone());
    tick(&mut h, "Bin this copy (2 files)");
    tick(&mut h, "Bin this copy (3 files)");
    h.get_by_label("Keep all 7 files").click();
    h.run_steps(3);
    drain(&mut h);
    assert!(h.state().dups.look.groups.is_empty());
    rec.keepall.borrow_mut().push_back((500, json!({"error": "server error"})));
    h.get_by_label("Undo").click();
    h.run_steps(3);
    drain(&mut h);
    assert!(h.state().dups.look.groups.is_empty(), "a refused Undo leaves the group hidden");
    assert!(h.query_by_label("Keep all 7 files").is_none());
    assert!(h.query_by_label_contains("Couldn't show this group again. It stays hidden.").is_some());
}

/// PR #960 review S2: with a copy ticked the button is Keep (bin ids sent), never Keep all.
#[test]
fn kittest_v3_s6b_keep_with_a_tick_never_calls_keep_all() {
    let rec = std::rc::Rc::new(Rec::default());
    let mut h = page_rec(&reply(scene6b), rec.clone());
    h.get_by_label("Keep 2 files, bin 5").click();
    h.run_steps(3);
    let calls = rec.calls.borrow().clone();
    assert!(calls.iter().all(|(u, _)| !u.ends_with("keepall")), "{calls:?}");
    let keep = calls.iter().find(|(u, _)| u == "api/photos/duplicates/keep").expect("the Keep call");
    assert_eq!(keep.1["bin"].as_array().map(Vec::len), Some(5), "the bin ids: {}", keep.1);
}

/// Card 368 SH: after "Make this the best copy" the app works the moves out from what a binned
/// column GIVES (any file of its stack) against what the new best's receiver file HAS, as the
/// server and Keep do. C's place sits on a file of its stack that is not its receiver (`has`
/// false, `gives` true): it still moves to D. And D's own stack records a place on another file
/// than its receiver (`has` false, `gives` true): C's place still arrives on D's receiver.
#[test]
fn kittest_v3_make_best_moves_what_a_stack_gives_onto_what_the_receiver_lacks() {
    let place =
        |has: bool, gives: bool| (json!({"date": false, "place": has, "camera": false}), json!({"date": false, "place": gives, "camera": false}));
    for (name, c, d) in [("giver", place(false, true), place(false, false)), ("receiver", place(true, true), place(false, true))] {
        let mut h = page(&reply(|g| {
            scene6b(g);
            for (k, (has, gives)) in [(2, &c), (3, &d)] {
                g["photos"][k]["v3"]["has"] = has.clone();
                g["photos"][k]["v3"]["gives"] = gives.clone();
            }
        }));
        h.get_by_label_contains("Make this the best copy: small.jpg").click();
        h.run_steps(3);
        assert!(h.query_by_label("Its place moves to").is_some(), "{name}: C's place moves to the new best");
    }
    // The control: nothing to give, or the receiver has it already, says nothing moves.
    for (name, c, d) in [("nothing given", place(false, false), place(false, false)), ("has it", place(true, true), place(true, true))] {
        let mut h = page(&reply(|g| {
            scene6b(g);
            for (k, (has, gives)) in [(2, &c), (3, &d)] {
                g["photos"][k]["v3"]["has"] = has.clone();
                g["photos"][k]["v3"]["gives"] = gives.clone();
            }
        }));
        h.get_by_label_contains("Make this the best copy: small.jpg").click();
        h.run_steps(3);
        assert!(h.query_by_label("Its place moves to").is_none(), "{name}: nothing moves");
    }
}

/// Card 368 S5a: the tile words (registered here, so dups.rs is as on main).
#[path = "lookalike_tile_words_tests.rs"]
mod tile_words_tests;

#[test]
fn s12_version_runs_name_each_stretch_of_one_version_and_a_split_one_continues() {
    // James's group: A, B version 1; C, D version 2.
    let g = super::super::compare_model::tests::scene();
    let run = |l: &str, version: i64, first: usize, last: usize, continued: bool| super::super::lookalike_v3::VersionRun {
        label: l.to_string(),
        version,
        first,
        last,
        continued,
    };
    let runs = g.version_runs(&[0, 1, 2, 3]);
    assert_eq!(runs.len(), 2);
    // (the server numbers this scene's versions 1 and 2; the page shows them one higher)
    assert!(runs[0].label.starts_with("Version 2 \u{b7} ") && runs[1].label.starts_with("Version 3 \u{b7} "), "{runs:?}");
    assert_eq!(runs[0], run(&runs[0].label, 1, 0, 1, false));
    assert_eq!(runs[1], run(&runs[1].label, 2, 2, 3, false));
    // Version 1 split by version 2 (A, C, B, D): four runs, the second of each continues.
    let split = g.version_runs(&[0, 2, 1, 3]);
    assert_eq!(
        split.iter().map(|r| (r.version, r.first, r.last, r.continued)).collect::<Vec<_>>(),
        vec![(1, 0, 0, false), (2, 1, 1, false), (1, 2, 2, true), (2, 3, 3, true)]
    );
    assert_eq!(split[2].label, runs[0].label, "a continued run keeps the whole label (the page shortens it)");
    assert!(!split[2].label.contains("continued"));
}
