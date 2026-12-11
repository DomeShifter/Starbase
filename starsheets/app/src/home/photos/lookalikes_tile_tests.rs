//! Card 319 slice 2b-b1: the Look-alikes tiles (stacks, verdicts, Why kept / Why binned, files in
//! folders). Scene A is the server's REAL reply (lookalikes_header_scene_a.json: best.jpg kept;
//! same.jpg in 2 folders, an identical re-save; small.jpg in 3 folders, a smaller picture).
//! Scenes C and D are that reply cut to two versions, with the reason the server sends there.
use super::header_tests::{counts, page, reply};
use egui_kittest::kittest::Queryable;
use serde_json::Value as Json;

/// Two versions only: the best copy and one single-file copy that lost at `check` (`key`).
fn two(g: &mut Json, key: &str, check: u64) {
    counts(g, 2, 2, 1, 1, serde_json::json!({ key: 1 }));
    g["photos"].as_array_mut().unwrap().truncate(2);
    let p = &mut g["photos"][1];
    p["copies"] = serde_json::json!([]);
    p["copies_size"] = 0.into();
    let v = &mut p["version"];
    v["files"].as_array_mut().unwrap().truncate(1);
    v["files_total"] = 1.into();
    v["why"] = serde_json::json!({"args": null, "better_on": null, "key": key});
    for c in v["cells"].as_array_mut().unwrap() {
        if c["check"] == check {
            c["outcome"] = "lost".into();
        }
    }
}

#[test]
fn scene_a_tiles_say_keep_or_bin_with_their_file_counts() {
    let h = page(&reply(|_| {}));
    assert!(h.query_by_label("Keep · 1 file").is_some(), "best copy verdict");
    assert!(h.query_by_label("Bin · 2 files").is_some(), "the identical re-save, 2 files");
    assert!(h.query_by_label("Bin · 3 files").is_some(), "the smaller copy, 3 files");
    assert!(h.query_by_label("Best of 3 versions").is_some());
    assert!(h.query_by_label("2 files in 2 folders").is_some() && h.query_by_label("3 files in 3 folders").is_some());
    assert!(h.query_by_label_contains("Bin this copy (3 files)").is_some(), "the tick says how many files it bins");
    assert!(h.query_by_label_contains("Will be kept").is_none(), "the verdict replaces the old line");
}

#[test]
fn scene_a_stacks_show_how_many_identical_files() {
    let h = page(&reply(|_| {}));
    assert!(h.query_by_label("2 identical files").is_some(), "same.jpg is a stack of 2");
    assert!(h.query_by_label("3 identical files").is_some(), "small.jpg is a stack of 3");
    assert!(h.query_by_label("1 identical files").is_none(), "a single file is no stack");
}

#[test]
fn scene_a_why_sentences_come_from_the_server_reasons() {
    let h = page(&reply(|_| {}));
    assert!(h.query_by_label("Why kept: it is the biggest picture.").is_some(), "won at check 2");
    assert!(h.query_by_label("Why binned: Smaller picture. It is 40 × 30; the best copy is 80 × 60.").is_some());
    assert!(h.query_by_label("Why binned: No difference. Nothing tells it apart from the best copy, which was found first.").is_some());
}

#[test]
fn unticking_a_copy_makes_it_keep_and_says_why() {
    let mut h = page(&reply(|_| {}));
    h.get_by_label_contains("Bin this copy (3 files)").click();
    h.run_steps(3);
    assert!(h.query_by_label("Bin · 3 files").is_none(), "no longer binned");
    assert!(h.query_by_label("Keep · 3 files").is_some(), "the verdict follows the tick");
    assert!(h.query_by_label("Why kept: you unticked Bin this copy.").is_some());
}

#[test]
fn scene_c_camera_original_decides() {
    let h = page(&reply(|g| two(g, "lost.not_camera_original", 4)));
    assert!(h.query_by_label("Keep · 1 file").is_some() && h.query_by_label("Bin · 1 file").is_some());
    assert!(h.query_by_label("Best of 2 versions").is_some());
    assert!(h.query_by_label("Why binned: Not the camera original. Another program saved it again, so some quality may be lost.").is_some());
    assert!(h.query_by_label_contains("identical files").is_none(), "single files are not stacks");
    assert!(h.query_by_label_contains("in 1 folder").is_none(), "no folders line for one file");
}

#[test]
fn scene_d_the_folder_breaks_the_tie() {
    let h = page(&reply(|g| two(g, "lost.unsorted_folder", 8)));
    assert!(h.query_by_label("Bin · 1 file").is_some());
    assert!(h.query_by_label("Why binned: In an unsorted folder. The best copy is in a sorted folder.").is_some());
}

#[test]
fn a_server_without_verdicts_shows_none() {
    // Fail closed: no `version` from an older server -> no verdict or why sentence, the old line.
    let h = page(&reply(|g| {
        for p in g["photos"].as_array_mut().unwrap() {
            p.as_object_mut().unwrap().remove("version");
        }
    }));
    assert!(h.query_by_label_contains("Keep · ").is_none() && h.query_by_label_contains("Bin · ").is_none());
    assert!(h.query_by_label_contains("Why kept").is_none() && h.query_by_label_contains("Why binned").is_none());
    assert!(h.query_by_label_contains("identical files").is_none());
}

#[test]
fn an_unknown_reason_or_missing_sizes_is_never_guessed() {
    let h = page(&reply(|g| {
        g["photos"][2]["version"]["why"]["args"] = Json::Null;
        g["photos"][2]["reason"] = "".into();
        g["photos"][1]["version"]["why"]["key"] = "lost.something_new".into();
        g["photos"][1]["reason"] = "".into();
    }));
    assert!(h.query_by_label_contains("Why binned").is_none(), "no sizes, no reason line: no sentence");
    assert!(h.query_by_label("Bin · 3 files").is_some(), "the verdict still shows");
}

#[test]
fn the_lost_value_is_marked_for_amber() {
    let l = {
        let mut l = super::super::lookalikes::Looks { asked: Some(super::ALL.into()), ..Default::default() };
        l.take(super::ALL, &reply(|_| {}));
        l
    };
    assert_eq!(l.groups[0].pics[2].lost_checks, vec![2], "small.jpg lost at picture size");
    assert!(l.groups[0].pics[0].lost_checks.is_empty(), "the best copy lost nowhere");
}

/// Data review r1 M1: small.jpg keeps 1 of its 3 files for someone else (the server's bucket stay,
/// "theirs"): only my picture and my one copy go, and the tile, the tick and Keep agree on 2.
fn one_not_mine(g: &mut Json) {
    let p = &mut g["photos"][2];
    p["copies"] = serde_json::json!(["c76fe15b71a0f90f"]);
    p["version"]["files"][2]["bucket"] = "stay".into();
}

#[test]
fn a_binned_version_counts_only_the_files_keep_sends() {
    let h = page(&reply(one_not_mine));
    // same.jpg is 2 files too: both tiles now say "Bin · 2 files".
    assert_eq!(h.query_all_by_label("Bin · 2 files").count(), 2, "small.jpg: my picture and my copy");
    assert!(h.query_by_label("Bin · 3 files").is_none(), "never the file the server keeps");
    assert_eq!(h.query_all_by_label_contains("Bin this copy (2 files)").count(), 2, "the tick counts the same 2");
    assert!(h.query_by_label("Stays · 1 file (not yours)").is_some(), "the kept file has its own line");
    let g = &h.state().dups.look.groups[0];
    let sent = g.keep_body("").expect("Keep")["others"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| ["534a8c15db4b8f5e", "c76fe15b71a0f90f", "6e2df35e95e65202"].contains(&i.as_str().unwrap()))
        .count();
    assert_eq!(sent, 2, "Keep sends exactly the 2 the tile says");
}

/// Data review r1 M2 (James 10 Dec: only "saved" pairs may be ticked): a cropped copy of mine that
/// the server leaves (bucket stay, stay.changed) has no tick box, says Stays and is never sent.
#[test]
fn a_cropped_copy_of_mine_has_no_tick_box_and_stays() {
    let h = page(&reply(|g| {
        let p = &mut g["photos"][2];
        p["ticked"] = false.into();
        p["why_not"] = "Left: a changed copy, not saved again".into();
        let v = &mut p["version"];
        v["bucket"] = "stay".into();
        v["stay"] = "stay.changed".into();
        v["kind"] = "changed".into();
        v["change"] = "cropped".into();
        for f in v["files"].as_array_mut().unwrap() {
            f["bucket"] = "stay".into();
        }
    }));
    assert!(h.query_by_label_contains("Bin this copy (3 files)").is_none(), "no tick box on the cropped copy");
    assert!(h.query_by_label("Stays · 3 files").is_some(), "its verdict is Stays");
    assert!(h.query_by_label_contains("Bin this copy (2 files)").is_some(), "the saved-again copy keeps its box");
    let g = &h.state().dups.look.groups[0];
    assert!(!super::super::lookalikes::binnable(&g.pics[2]), "the one rule says no");
    assert!(!g.bin_ids().contains(&"534a8c15db4b8f5e".to_string()), "Keep never sends it");
}

/// Data review r2 S2: scene A as a burst: the two other versions are separate photos taken a
/// moment apart (the server's bucket keep, kind moment, nothing ticked, why_not set).
fn burst(g: &mut Json) {
    g["kind_id"] = "moment".into();
    counts(g, 3, 6, 6, 0, serde_json::json!({}));
    for i in [1, 2] {
        let p = &mut g["photos"][i];
        p["ticked"] = false.into();
        p["why_not"] = "Left: a separate photo, taken a moment apart".into();
        p["version"]["bucket"] = "keep".into();
        p["version"]["kind"] = "moment".into();
        for f in p["version"]["files"].as_array_mut().unwrap() {
            f["bucket"] = "keep".into();
        }
    }
}

#[test]
fn a_burst_photo_has_a_tick_that_starts_off_and_bins_only_when_chosen() {
    let mut h = page(&reply(burst));
    assert_eq!(h.query_all_by_label_contains("Bin this photo (").count(), 2, "both frames can be ticked");
    assert!(h.query_by_label("Bin · 3 files").is_none() && h.query_by_label("Bin · 2 files").is_none(), "nothing starts binned");
    assert!(h.state().dups.look.groups[0].bin_ids().is_empty(), "never auto-ticked");
    h.get_by_label_contains("Bin this photo (3 files)").click();
    h.run_steps(3);
    assert!(h.query_by_label("Bin · 3 files").is_some(), "the verdict follows the tick");
    let g = &h.state().dups.look.groups[0];
    assert_eq!(g.bin_ids().len(), 3);
    let body = g.keep_body("").expect("Keep");
    assert_eq!(body["chosen"].as_array().map(Vec::len), Some(3), "named in chosen, so the server bins it: {body}");
    assert!(h.query_by_label("Bin 3 files").is_some() && h.query_by_label("Keep 3 files").is_some(), "header follows");
}

/// Data review r2 S3: untick and re-tick small.jpg (the group is no longer as sent): the header's
/// Bin is the files Keep sends and Stay holds the file that was never mine to bin.
#[test]
fn header_counts_follow_the_ticks_when_a_file_stays() {
    // The server counts that file as Stay (stay_n 1), as its real reply does.
    let mut h = page(&reply(|g| {
        one_not_mine(g);
        g["stay_n"] = 1.into();
        g["bin_n"] = 4.into(); // keep 1 + bin 4 + stay 1 = 6 files
    }));
    h.query_all_by_label_contains("Bin this copy (2 files)").last().unwrap().click(); // small.jpg, the second tile
    h.run_steps(3);
    assert!(h.query_by_label("Bin 2 files").is_some(), "same.jpg: picture + copy only: {:?}", h.state().dups.look.groups[0].tally());
    h.query_all_by_label_contains("Bin this copy (2 files)").last().unwrap().click();
    h.run_steps(3);
    let g = &h.state().dups.look.groups[0];
    assert_eq!(g.bin_ids().len(), 4, "both tiles ticked again");
    assert_eq!(g.tally(), Some((1, 4, 1)), "keep 1, bin 4, stay 1 (the file that is not mine)");
    assert!(h.query_by_label("Bin 4 files").is_some() && h.query_by_label("Stay 1 file").is_some() && h.query_by_label("Keep 1 file").is_some());
}

/// Data review r2 S4: "Make this the best copy" on same.jpg: it becomes the best, the old best is
/// ticked (keep bucket + the server's best: the one "keep" path in binnable) and the counts follow.
#[test]
fn make_this_the_best_copy_swaps_the_best_and_the_counts_follow() {
    let mut h = page(&reply(|_| {}));
    h.get_by_label("Make this the best copy: same.jpg in B").click();
    h.run_steps(3);
    let g = &h.state().dups.look.groups[0];
    assert!(g.pics[1].best && !g.pics[0].best && g.pics[0].ticked, "badge moved, old best ticked");
    assert_eq!(g.tally(), Some((2, 4, 0)), "keep same.jpg (2 files), bin best.jpg + small.jpg (1 + 3)");
    assert!(h.query_by_label("Bin · 1 file").is_some(), "best.jpg is now binned");
    assert!(h.query_by_label("Keep · 2 files").is_some(), "same.jpg is now kept");
    assert!(h.query_by_label("Keep best, bin 4 files").is_some() && h.query_by_label("Bin 4 files").is_some());
    let body = h.state().dups.look.groups[0].keep_body("").expect("Keep");
    assert_eq!(body["others"].as_array().map(Vec::len), Some(4), "Keep sends the same 4: {body}");
    // Card 319 follow-up: WHICH files, not just how many (ids from the server's real reply).
    assert_eq!(body["keep"], "489230a41723f9d5", "same.jpg is kept: {body}");
    let mut sent: Vec<&str> = body["others"].as_array().unwrap().iter().filter_map(Json::as_str).collect();
    sent.sort_unstable();
    assert_eq!(
        sent,
        ["534a8c15db4b8f5e", "6e2df35e95e65202", "701649ace2b33c52", "c76fe15b71a0f90f"],
        "best.jpg, small.jpg and small.jpg's two exact copies; never same.jpg's copy 9bb372045fe9958e: {body}"
    );
    assert!(h.query_by_label("Make this the best copy: same.jpg in B").is_none(), "it is the best now");
}

/// Scene E: eight versions (the best + seven copies of the REAL second photo, 2 files each).
fn eight() -> Json {
    reply(|g| super::header_tests::shaped(g, &[1, 2, 2, 2, 2, 2, 2, 2], serde_json::json!({ "lost.no_difference": 7 })))
}

#[test]
fn scene_e_big_group_shows_fitted_tiles_then_show_all() {
    let mut h = page(&eight());
    assert!(h.query_by_label("Show all 8 versions").is_some(), "button under the fitted tiles");
    let shown = h.query_all_by_label_contains("Bin this copy").count();
    assert!(shown >= 1 && shown < 7, "only the tiles that fit: {shown}");
    let others = format!("Showing {} of 8 versions · the other {}: No difference · {}", shown + 1, 7 - shown, 7 - shown);
    assert!(h.query_by_label(&others).is_some(), "the line names the reasons of the rest");
    // The header still counts every version: 1 + 14 = 15 files, 14 binned.
    assert!(h.query_by_label("Keep best, bin 14 files").is_some());
    h.get_by_label("Show all 8 versions").click();
    h.set_size(egui::vec2(900.0, 3000.0));
    h.run_steps(4);
    assert_eq!(h.query_all_by_label_contains("Bin this copy").count(), 7, "every version has its tile");
    assert!(h.query_by_label_contains(" · the other ").is_none());
    assert!(h.query_by_label("Keep best, bin 14 files").is_some(), "header count unchanged");
    h.get_by_label("Show fewer versions").click();
    h.run_steps(3);
    assert!(h.query_by_label("Show all 8 versions").is_some());
}

#[test]
fn a_hidden_version_is_still_binned_by_keep_and_the_best_copy_always_shows() {
    let l = {
        let mut l = super::super::lookalikes::Looks { asked: Some(super::ALL.into()), ..Default::default() };
        l.take(super::ALL, &eight());
        l
    };
    let g = &l.groups[0];
    let shown = g.shown(3, false);
    assert_eq!(shown, vec![0, 1, 2]);
    assert_eq!(g.bin_ids().len(), 14, "hidden versions still counted by the ONE shared count");
    assert!(g.others_line(&g.shown(8, false)).is_none(), "nothing hidden, no line");
    // Best copy not among the first three: it takes the last place, never hidden.
    let mut m = g.clone();
    m.make_best(6);
    assert!(m.shown(3, false).contains(&6));
}
