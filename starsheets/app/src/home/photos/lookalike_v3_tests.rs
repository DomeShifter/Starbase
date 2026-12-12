//! Card 319 v3 S6a: ticks, tally and the v3 Keep body from the server's v3 answer. The scenes are
//! design v3's A-D on James's 11 Dec group, built from the server's REAL reply (scene A json):
//! A best.jpg (1 file, version 1 best, Keep), B same.jpg (2 files, Bin: no people tags),
//! C c.jpg (1 file, version 2 best, Keep), D small.jpg (3 files, Bin: smaller picture).
//! Every check is by ids and labels: tally = button = chip sum = the bin ids sent (rule 16).
use super::header_tests::{counts, page, reply};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value as Json, json};

const A: &str = "701649ace2b33c52";
const B: [&str; 2] = ["489230a41723f9d5", "9bb372045fe9958e"];
const C: &str = "c0";
const D: [&str; 3] = ["534a8c15db4b8f5e", "c76fe15b71a0f90f", "6e2df35e95e65202"];

/// The server's v3 part (lookalike_route.rs); the version number is in the name (A/B 1, C/D 2).
fn v3(p: &mut Json, default: &str, reason: &str) {
    let version = if ["c.jpg", "small.jpg"].contains(&p["name"].as_str().unwrap_or("")) { 2 } else { 1 };
    p["v3"] = json!({"version": version, "version_best": "", "default": default, "default_reason": reason, "hard": null, "mine": true});
}

/// Design v3 scene A (default): A keep, B bin, C keep, D bin = Keep 2 + Bin 5 = 7 files.
fn scene(g: &mut Json) {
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
