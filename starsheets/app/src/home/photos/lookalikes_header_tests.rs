//! Card 319 slice 2a: the Look-alikes group header (counts, tally, why-lost chips) and the stamp
//! Keep always sends. Scene A is the REAL reply of the server (captured from its own route test:
//! 6 files, 3 versions; B+C identical re-save, D/E/F identical smaller copies).
use super::super::PhotoMode;
use super::ALL;
use super::tests::{base, harness};
use egui_kittest::kittest::Queryable;
use serde_json::Value as Json;

const SCENE_A: &str = include_str!("lookalikes_header_scene_a.json");

pub(super) fn reply(edit: impl FnOnce(&mut Json)) -> Json {
    let mut groups: Json = serde_json::from_str(SCENE_A).unwrap();
    edit(&mut groups[0]);
    serde_json::json!({"enabled": true, "ai_tags": "on", "offset": 0, "total": 1, "free": 4350, "groups": groups})
}

pub(super) fn page(r: &Json) -> egui_kittest::Harness<'static, PhotoMode> {
    let mut p = base(1);
    p.dups.look.take(ALL, r);
    let mut h = harness(p);
    h.run_steps(3);
    h
}

fn looks(r: &Json) -> super::super::lookalikes::Looks {
    let mut l = super::super::lookalikes::Looks { asked: Some(ALL.into()), ..Default::default() };
    l.take(ALL, r);
    l
}

pub(super) fn counts(g: &mut Json, versions: u64, files: u64, keep: u64, bin: u64, lost: Json) {
    g["versions_n"] = versions.into();
    g["files_n"] = files.into();
    g["keep_n"] = keep.into();
    g["bin_n"] = bin.into();
    g["stay_n"] = 0.into();
    g["lost_counts"] = lost;
}

/// Re-shape scene A's group to `files_per_version` (the first is the best copy): the other
/// versions are copies of the REAL second photo, each with its exact copies, and the server's
/// counts follow (keep 1, bin the rest), so the reply stays one the server could send.
pub(super) fn shaped(g: &mut Json, files_per_version: &[usize], lost: Json) {
    let tmpl = g["photos"][1].clone();
    let mut photos = vec![g["photos"][0].clone()];
    for (i, n) in files_per_version.iter().enumerate().skip(1) {
        let mut p = tmpl.clone();
        p["id"] = format!("v{i}").into();
        p["copies"] = (1..*n).map(|c| Json::from(format!("v{i}c{c}"))).collect();
        photos.push(p);
    }
    g["photos"] = photos.into();
    let files: usize = files_per_version.iter().sum();
    counts(g, files_per_version.len() as u64, files as u64, 1, files as u64 - 1, lost);
}

/// The number the header, the Keep button and the Keep request agree on.
fn assert_bin_agrees(r: &Json, bin: usize) {
    let h = page(r);
    let l = looks(r);
    let n = l.groups[0].bin_ids().len();
    assert_eq!(n, bin, "files reaching the Bin");
    let body = l.groups[0].keep_body("").expect("Keep body");
    assert_eq!(body["others"].as_array().map(Vec::len), Some(bin), "Keep sends {body}");
    let w = super::super::lookalikes::files_word;
    assert!(h.query_by_label(&format!("Keep best, bin {}", w(bin as u64))).is_some(), "Keep button says {bin}");
    assert!(h.query_by_label(&format!("Bin {}", w(bin as u64))).is_some(), "header tally says {bin}");
}

#[test]
fn header_bin_count_is_what_keep_sends_when_the_server_count_is_wrong() {
    // The server says 1 file to bin (keep 5), but two versions are ticked (3 files): the header follows
    // the files Keep sends, never the stale number.
    let r = reply(|g| {
        g["bin_n"] = 1.into();
        g["keep_n"] = 5.into();
    });
    let h = page(&r);
    assert!(h.query_by_label("Keep best, bin 5 files").is_some());
    assert!(h.query_by_label("Bin 5 files").is_some(), "header follows the ticks");
    assert!(h.query_by_label("Bin 1 file").is_none());
    assert!(h.query_by_label("Keep 1 file").is_some() && h.query_by_label("Keep 5 files").is_none(), "keep = files - bin - stay");
}

#[test]
fn scene_a_bin_agrees() {
    assert_bin_agrees(&reply(|_| {}), 5);
}

#[test]
fn scene_c_d_e_bin_agrees() {
    assert_bin_agrees(&reply(|g| shaped(g, &[1, 1], serde_json::json!({"lost.not_camera_original": 1}))), 1);
    assert_bin_agrees(&reply(|g| shaped(g, &[1, 1], serde_json::json!({"lost.unsorted_folder": 1}))), 1);
    let mut many = vec![1usize; 30];
    many[1] = 2971;
    assert_bin_agrees(&reply(|g| shaped(g, &many, serde_json::json!({"lost.smaller_picture": 29}))), 2999);
}

#[test]
fn tick_and_best_copy_words() {
    let h = page(&reply(|_| {}));
    assert!(h.query_all_by_label_contains("Bin this copy (2 files)").next().is_some(), "{{picture + 1 exact copy}}");
    assert!(h.query_all_by_label_contains("Bin this copy (3 files)").next().is_some());
    assert!(h.query_all_by_label_contains("Make this the best copy").next().is_some());
    let h = page(&reply(|g| g["kind_id"] = "moment".into()));
    assert!(h.query_all_by_label_contains("Bin this photo (2 files)").next().is_some(), "moment groups say photo");
}

#[test]
fn scene_a_header_shows_versions_files_tally_and_reasons() {
    let h = page(&reply(|_| {}));
    assert!(h.query_by_label("Look-alike copies").is_some(), "neutral title when the copies differ");
    assert!(h.query_by_label("3 versions").is_some(), "versions chip");
    assert!(h.query_by_label("6 files").is_some(), "files chip");
    assert!(h.query_by_label("Keep best, bin 5 files").is_some(), "Keep says how many files");
    assert!(h.query_by_label("Keep 1 file").is_some() && h.query_by_label("Bin 5 files").is_some() && h.query_by_label("= 6 files").is_some());
    assert!(h.query_by_label("Goes to the Bin. You can restore it.").is_some());
    assert!(h.query_by_label("Why the others lost:").is_some());
    assert!(h.query_by_label("No difference · 1 version").is_some(), "real reason: the identical re-save");
    assert!(h.query_by_label("Smaller picture · 1 version").is_some(), "real reason: the smaller copies");
}

#[test]
fn scene_c_two_files_one_camera_original_reason() {
    let h = page(&reply(|g| shaped(g, &[1, 1], serde_json::json!({"lost.not_camera_original": 1}))));
    assert!(h.query_by_label("2 versions").is_some() && h.query_by_label("2 files").is_some());
    assert!(h.query_by_label("Keep 1 file").is_some() && h.query_by_label("Bin 1 file").is_some() && h.query_by_label("= 2 files").is_some());
    assert!(h.query_by_label("Not the camera original · 1 version").is_some());
}

#[test]
fn scene_d_two_files_tie_broken_by_the_folder() {
    let h = page(&reply(|g| shaped(g, &[1, 1], serde_json::json!({"lost.unsorted_folder": 1}))));
    assert!(h.query_by_label("In an unsorted folder · 1 version").is_some());
    assert!(h.query_by_label("Bin 1 file").is_some() && h.query_by_label("= 2 files").is_some());
}

#[test]
fn scene_e_thousands_get_commas() {
    let mut many = vec![1usize; 30];
    many[1] = 2971;
    let h = page(&reply(|g| shaped(g, &many, serde_json::json!({"lost.smaller_picture": 29, "lost.no_difference": 1}))));
    assert!(h.query_by_label("30 versions").is_some() && h.query_by_label("3,000 files").is_some());
    assert!(h.query_by_label("Bin 2,999 files").is_some() && h.query_by_label("= 3,000 files").is_some());
    assert!(h.query_by_label("Smaller picture · 29 versions").is_some());
}

#[test]
fn no_counts_when_keep_bin_stay_do_not_add_up() {
    // The server says 6 files but 1 + 5 + 1: the header shows no tally rather than a guess.
    let h = page(&reply(|g| g["stay_n"] = 1.into()));
    assert!(h.query_by_label("Goes to the Bin. You can restore it.").is_none(), "no tally row");
    assert!(h.query_by_label("= 6 files").is_none() && h.query_by_label("6 files").is_none());
    assert!(h.query_by_label("3 versions").is_none(), "no counts chips either");
}

#[test]
fn keep_request_carries_the_lookalike_key_and_stamp() {
    let l = looks(&reply(|_| {}));
    let body = l.groups[0].keep_body("").expect("a stamped group can Keep");
    assert_eq!(body["lookalike"]["stamp"], "03a7481ca7af53cd", "{body}");
    assert_eq!(body["lookalike"]["key"], l.groups[0].key.as_str());
    assert_eq!(body["others"].as_array().map(Vec::len), Some(5), "{body}");
}

#[test]
fn a_group_with_no_stamp_sends_no_keep() {
    let l = looks(&reply(|g| {
        g.as_object_mut().unwrap().remove("stamp");
    }));
    assert!(l.groups[0].stamp.is_empty());
    assert!(l.groups[0].keep_body("").is_none(), "no stamp, no Keep");
}
