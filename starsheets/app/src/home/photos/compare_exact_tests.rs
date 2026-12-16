//! Card 319 S11c: the Exact copies "Compare details" pop-up, on the screen (kittest, by label). The
//! pages are shaped like the server's reply (dups_exact_tests.rs `page_at`): one column per copy,
//! the first is the best copy and is kept, the others are ticked to Bin. Read-only: nothing here
//! sends a request.
use super::super::compare_exact::ExactModel;
use super::exact_tests::{H, letters, page, page_at, tick};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;

/// 4 copies in 4 folders, with dates, a camera and one copy that is not mine (Ben's: kept).
fn four() -> H {
    let r = page_at(0, &["Media/Photos/NZ", "Media/Photos/New Zealand", "Shared with you/Holiday", "Downloads"], |i, p| {
        p["modified"] = json!(1_388_836_800_i64 + i as i64 * 86_400 * 40);
        p["taken"] = "2013-12-10T21:59:00".into();
        p["camera"] = "FUJIFILM X10".into();
        if i == 2 {
            p["can_bin"] = false.into();
            p["why_not"] = "Not yours".into();
            p["v3"]["default"] = "hard".into();
            p["v3"]["hard"] = "shared".into();
            p["v3"]["mine"] = false.into();
        }
    });
    page(&r)
}

fn has(h: &H, name: &str) -> bool {
    crate::house::targets(&h.ctx).get(name).is_some()
}

fn open(h: &mut H) {
    h.get_by_label("Compare details").click();
    h.run_steps(4);
}

fn rect(h: &H, name: &str) -> egui::Rect {
    let c = crate::house::targets(&h.ctx).get(name).cloned().unwrap_or_else(|| panic!("{name} was not drawn"));
    let s = crate::house::target_sizes(&h.ctx).get(name).cloned().unwrap();
    let (cx, cy, w, hh) =
        (c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32, s[0].as_f64().unwrap() as f32, s[1].as_f64().unwrap() as f32);
    egui::Rect::from_center_size(egui::pos2(cx, cy), egui::vec2(w, hh))
}

#[test]
fn kittest_exact_group_shows_the_compare_details_link_and_it_opens_the_read_only_popup() {
    let mut h = four();
    assert!(has(&h, "dups:compare:0"), "the link has its name");
    open(&mut h);
    assert!(h.query_by_label("1 \u{b7} Why this one is kept").is_some(), "the pop-up is open (not card 260's picker)");
    assert!(h.query_by_label_contains("What you pick goes into the copy you keep").is_none(), "the old picker is gone");
    assert!(h.query_by_label("Exact copies \u{b7} 4 files in 4 folders").is_some(), "subtitle");
    assert!(h.query_by_label_contains("These 4 files are identical").is_some());
    assert!(h.query_by_label("Why this one is kept: Oldest file.").is_some(), "the server's reason");
    // Close is the only button; no Save/Apply/OK.
    assert!(h.query_by_label("Close").is_some());
    assert!(h.query_by_label("Save").is_none() && h.query_by_label("Apply").is_none() && h.query_by_label("OK").is_none());
    h.get_by_label("Close").click();
    h.run_steps(3);
    assert!(h.query_by_label("1 \u{b7} Why this one is kept").is_none(), "Close closes it");
}

#[test]
fn kittest_exact_popup_boxes_equal_the_card_header_and_follow_the_ticks() {
    let mut h = four();
    // The card header: Keep 2 (best + Ben's shared copy), Bin 2.
    assert!(h.query_by_label("Keep 2 files").is_some() && h.query_by_label("Bin 2 files").is_some(), "the header");
    open(&mut h);
    let (kb, bb) = (rect(&h, "look:cmp:keepbox"), rect(&h, "look:cmp:binbox"));
    assert!(h.query_all_by_label("Keep 2 files").any(|n| kb.contains_rect(n.rect())), "Keep 2 files in the Keep box");
    assert!(h.query_all_by_label("Bin 2 files").any(|n| bb.contains_rect(n.rect())), "Bin 2 files in the Bin box");
    assert!(h.query_by_label_contains("1 file is not yours, so it is kept").is_some(), "Ben's/shared copy is counted");
    // Close, untick IMG_4, open again: the boxes follow the tick.
    h.get_by_label("Close").click();
    h.run_steps(3);
    tick(&mut h, "Bin this copy (1 file): IMG_4.jpg in Downloads");
    open(&mut h);
    let (kb, bb) = (rect(&h, "look:cmp:keepbox"), rect(&h, "look:cmp:binbox"));
    assert!(h.query_all_by_label("Keep 3 files").any(|n| kb.contains_rect(n.rect())));
    assert!(h.query_all_by_label("Bin 1 file").any(|n| bb.contains_rect(n.rect())));
    assert!(h.query_by_label_contains("1 more you chose to keep").is_some());
    // A forced tick on the copy that is not mine never makes it a Bin: it stays in the Keep count.
    h.get_by_label("Close").click();
    h.run_steps(3);
    std::rc::Rc::make_mut(&mut h.state_mut().dups.exact)[0].pics[2].ticked = true;
    h.run_steps(3);
    open(&mut h);
    assert!(h.query_all_by_label("Bin 1 file").count() >= 2 && h.query_all_by_label("Keep 3 files").count() >= 2, "not mine: still kept");
}

#[test]
fn kittest_exact_popup_without_a_saved_date_says_nothing_about_one_and_a_big_group_is_a_table() {
    let mut h = page(&page_at(0, &["A", "B"], |_, _| {}));
    open(&mut h);
    assert_eq!(h.query_all_by_label_contains("saved ").count(), 0, "no saved date, no 'saved 1 Jan 1970'");
    // 41 copies in one folder: a list of 41 rows would be too long, so it is the folder table.
    let many = vec!["A"; 41];
    let mut h = page(&page_at(0, &many, |_, _| {}));
    open(&mut h);
    assert!(has(&h, "look:cmp:folder:A") && !has(&h, "look:cmp:xfile:0"));
}

#[test]
fn kittest_exact_popup_lists_every_file_with_folder_name_size_saved_and_keep_or_bin() {
    let mut h = four();
    open(&mut h);
    let words: Vec<(&str, &str)> = vec![("Keep", ""), ("Bin", ""), ("Keep", "Shared with you, so it is kept"), ("Bin", "")];
    for (k, (word, why)) in words.iter().enumerate() {
        let row = rect(&h, &format!("look:cmp:xfile:{k}"));
        let inside = |label: &str| h.query_all_by_label(label).any(|n| row.contains_rect(n.rect()));
        assert!(inside(word), "row {k} says {word}");
        assert!(inside(&format!("IMG_{}.jpg", k + 1)), "row {k} has its name");
        assert!(inside(["Media/Photos/NZ", "Media/Photos/New Zealand", "Shared with you/Holiday", "Downloads"][k]), "row {k} has its folder");
        assert!(h.query_all_by_label_contains("saved ").any(|n| row.contains_rect(n.rect())), "row {k} has its saved date");
        if !why.is_empty() {
            assert!(inside(why), "row {k}: why it is kept");
        }
    }
    assert!(h.query_by_label("saved 4 Jan 2014").is_some(), "the saved date is the file's own");
    assert!(h.query_by_label_contains("4 files in 4 folders. Keep or Bin follows the tick").is_some());
}

#[test]
fn kittest_exact_popup_with_six_or_more_folders_is_a_folder_table() {
    let mut h = page(&page_at(0, &letters(7).iter().map(String::as_str).collect::<Vec<_>>(), |_, _| {}));
    open(&mut h);
    assert!(h.query_by_label_contains("7 files in 7 folders. Keep or Bin follows").is_some());
    assert!(h.query_by_label("Show the other 2 folders").is_some(), "top 5 folders, then the rest");
    assert!(has(&h, "look:cmp:folder:FA"));
    assert!(!has(&h, "look:cmp:xfile:0"), "no per-file list");
    h.get_by_label("Show the other 2 folders").click();
    h.run_steps(3);
    assert!(has(&h, "look:cmp:folder:FG"), "every folder after the click");
    assert!(h.query_by_label("All 7 folders").is_some());
    // Five folders or fewer stay a file list.
    let mut h = page(&page_at(0, &letters(5).iter().map(String::as_str).collect::<Vec<_>>(), |_, _| {}));
    open(&mut h);
    assert!(has(&h, "look:cmp:xfile:4"));
}

#[test]
fn kittest_exact_popup_details_of_the_kept_copy() {
    let mut h = four();
    open(&mut h);
    assert!(h.query_by_label("Tue 10 Dec 2013, 21:59").is_some(), "date taken");
    assert!(h.query_by_label("FUJIFILM X10").is_some());
    assert_eq!(h.query_all_by_label("the same on every copy").count(), 2, "date and camera");
    assert!(h.query_by_label("Not recorded in any file").is_some(), "place: no copy has one");
    // A copy that has a camera next to one that has none: the kept copy's own value is shown, with no 'same' claim.
    let mut h = page(&page_at(0, &["A", "B"], |i, p| {
        if i == 1 {
            p["camera"] = "FUJIFILM X10".into();
        }
    }));
    open(&mut h);
    assert!(h.query_by_label("Not recorded in this file").is_some(), "the kept copy has no camera, another does");
}

#[test]
fn kittest_exact_popup_not_on_the_v3_answer_has_no_model_and_no_link() {
    // The older server's page keeps card 260's flow: no link of the new pop-up, no model.
    let mut r = page_at(0, &["A", "B"], |_, p| {
        p["v3"] = serde_json::Value::Null;
    });
    r["groups"][0]["stamp"] = "".into();
    let h = page(&r);
    assert!(ExactModel::build(&h.state().dups.exact[0]).is_none(), "fail closed");
    assert!(!has(&h, "dups:compare:0"), "no link without the v3 answer");
}

#[test]
fn kittest_exact_card_and_popup_stay_inside_the_screen() {
    // S10's card-width test (L3): with the old `.min(seen)`/`.min(room)` gone, the card is still never
    // wider than the screen and the Keep button and the link are inside it; the pop-up fits too.
    let long: Vec<String> = (0..9).map(|i| if i == 4 { "x".repeat(300) } else { format!("Pictures/Holidays/2019/Very long folder {i}") }).collect();
    let r = page_at(0, &long.iter().map(String::as_str).collect::<Vec<_>>(), |_, _| {});
    for w in [1280.0_f32, 960.0, 420.0] {
        let mut h = page(&r);
        h.set_size(egui::vec2(w, 4000.0));
        h.run_steps(4);
        for name in ["dups:keep:0", "dups:compare:0"] {
            assert!(rect(&h, name).right() <= w + 0.5, "{w} px: {name} ends at {}", rect(&h, name).right());
        }
        open(&mut h);
        assert!(rect(&h, "look:cmp").right() <= w + 0.5, "{w} px: the pop-up is inside the screen");
        assert!(h.query_by_label("Show the other 4 folders").is_some(), "{w}: nine folders are a table");
    }
}

#[test]
fn kittest_exact_popup_folder_table_starts_at_exactly_six_folders() {
    let names = |n: usize| letters(n);
    let mut h = page(&page_at(0, &names(6).iter().map(String::as_str).collect::<Vec<_>>(), |_, _| {}));
    open(&mut h);
    assert!(has(&h, "look:cmp:folder:FA") && !has(&h, "look:cmp:xfile:0"), "6 folders: the folder table, no per-file list");
    let mut h = page(&page_at(0, &names(5).iter().map(String::as_str).collect::<Vec<_>>(), |_, _| {}));
    open(&mut h);
    assert!(has(&h, "look:cmp:xfile:4") && !has(&h, "look:cmp:folder:FA"), "5 folders: the file list, no folder table");
}

#[test]
fn kittest_exact_popup_lists_exactly_forty_files_and_forty_one_is_the_folder_table() {
    let mut h = page(&page_at(0, &["A"; 40], |_, _| {}));
    open(&mut h);
    assert!(has(&h, "look:cmp:xfile:39") && !has(&h, "look:cmp:folder:A"), "40 files: every file is listed");
    let mut h = page(&page_at(0, &["A"; 41], |_, _| {}));
    open(&mut h);
    assert!(has(&h, "look:cmp:folder:A") && !has(&h, "look:cmp:xfile:0"), "41 files: the folder table");
}

#[test]
fn kittest_exact_popup_close_is_its_only_button() {
    let mut h = four();
    open(&mut h);
    // The dialog's own action buttons (the card behind the dim layer has its own, e.g. "Keep all").
    let words = ["Close", "Save", "Apply", "OK", "Cancel", "Done"];
    let buttons: Vec<String> = h
        .query_all_by_role(egui::accesskit::Role::Button)
        .filter_map(|n| n.accesskit_node().label())
        .filter(|l| words.contains(&l.as_str()))
        .collect();
    assert_eq!(buttons, vec!["Close".to_string()], "action buttons in the pop-up: {buttons:?}");
    // The control: the card behind it has its own buttons, so the role query does see buttons.
    assert!(h.query_all_by_role(egui::accesskit::Role::Button).count() > 1);
}

#[test]
fn kittest_exact_popup_on_a_non_v3_answer_the_old_screen_still_opens() {
    // An older server's page (no v3 part): Compare details is card 260's picker, with its own words.
    let mut r = page_at(0, &["A", "B"], |_, p| {
        p["v3"] = serde_json::Value::Null;
    });
    r["groups"][0]["stamp"] = "".into();
    let mut h = page(&r);
    let pv = json!({
        "copies": [
            {"id": "e0", "folder": "A", "d": {"taken": "2019-06-01T14:03:00"}},
            {"id": "e1", "folder": "B", "d": {"taken": "2019-06-01T14:03:00", "caption": "Bikes"}}
        ],
        "new": {"taken": "2019-06-01T14:03:00", "caption": "Bikes"},
        "added": [{"field": "caption", "from": "B", "replaced": false, "count": 1}],
        "say": "Added caption", "etag": "t1", "writable": true
    });
    std::rc::Rc::make_mut(&mut h.state_mut().dups.exact)[0].preview = Some(crate::home::photos::keepdetails::Preview::parse(&pv));
    h.state_mut().dups.look.compare = Some((0, Default::default()));
    h.state_mut().dups.look.compare_exact = true;
    h.run_steps(4);
    assert!(h.query_by_label_contains("What you pick goes into the copy you keep").is_some(), "the old picker opened");
    assert!(h.query_by_label("1 \u{b7} Why this one is kept").is_none(), "not the new pop-up");
}
