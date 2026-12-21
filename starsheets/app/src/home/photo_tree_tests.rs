//! Card 337 step 3 (code review R6): Photos' folder tree is built once per change, not on every
//! frame. A counter test (an idle frame builds no tree), stale-tree tests (a same-count rename
//! and a live update show on the next frame) and a per-frame timing bench (100,000 photos in
//! 2,000 folders).

use std::collections::BTreeMap;
use std::time::Instant;

use super::*;
use serde_json::json;

/// Ada's Photos: My files "ada" with `folders` folders under it, `per` pictures counted in each.
fn photos_account(folders: usize, per: u64) -> Home {
    let mut h = Home { accounts: true, space: "ada".into(), admin: false, ..Default::default() };
    h.folders.push(FolderRow { path: "ada".into(), role: "owner".into(), ..Default::default() });
    let mut counts = BTreeMap::new();
    for i in 0..folders {
        let path = format!("ada/g{:02}/f{i:04}", i % 40);
        h.folders.push(FolderRow { path: path.clone(), role: "owner".into(), ..Default::default() });
        counts.insert(path, per);
    }
    for g in 0..40.min(folders) {
        h.folders.push(FolderRow { path: format!("ada/g{g:02}"), role: "owner".into(), ..Default::default() });
    }
    h.photos.counts = Some(counts);
    h.photos.on = true;
    h.listing_gen += 1;
    h
}

fn menu(home: Home) -> egui_kittest::Harness<'static, Home> {
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .with_accessibility_check(false)
        .build_ui_state(|ui, home: &mut Home| home.frame_for_test_with(ui, |h, ui| h.photo_left_ui(ui, 720.0)), home);
    h.run_steps(3);
    h
}

fn builds(h: &egui_kittest::Harness<'_, Home>) -> usize {
    h.state().memo.borrow().photo_tree_builds
}

/// Card 337 Done when: an idle frame builds no tree.
#[test]
fn kittest_tree337_idle_frames_build_no_tree() {
    let mut h = menu(photos_account(50, 3));
    let built = builds(&h);
    assert!(built >= 1, "the first frames build the tree");
    assert!(h.state().photos.ftree.node("ada/g03/f0003").is_some(), "the tree has the folders");
    h.run_steps(10);
    assert_eq!(builds(&h), built, "idle frames build no tree");
}

/// Card 337 Done when: a folder renamed so the count of folders stays the same shows its new
/// name on the next frame (a listing from the server: new rows, same number).
#[test]
fn kittest_tree337_same_count_rename_shows_next_frame() {
    // The counts already know the new name (they come from another list), so only the folder
    // listing changes: the tree has to follow the listing alone.
    let mut home = photos_account(50, 3);
    home.photos.counts.as_mut().expect("counts").insert("ada/g03/Renamed".into(), 3);
    let mut h = menu(home);
    let built = builds(&h);
    assert_eq!(h.state().photos.ftree.node("ada/g03/f0003").map(|n| n.name.as_str()), Some("f0003"));
    // The same folders, one renamed in place (same count, same position), via the server's listing.
    let mut folders: Vec<String> = h.state().folders.iter().map(|f| f.path.clone()).collect();
    let i = folders.iter().position(|p| p == "ada/g03/f0003").expect("folder");
    folders[i] = "ada/g03/Renamed".into();
    let n = folders.len();
    h.state_mut().take_list(json!({ "space": "ada", "admin": false, "files": [], "folders": folders }));
    assert_eq!(h.state().folders.len(), n, "same count");

    h.run_steps(3);
    let t = &h.state().photos.ftree;
    assert!(t.node("ada/g03/f0003").is_none(), "the old name is gone");
    assert_eq!(t.node("ada/g03/Renamed").map(|n| n.name.as_str()), Some("Renamed"), "the new name is drawn");
    assert_eq!(builds(&h), built + 1, "built once for the change");
}

/// Card 337 Done when: a live update (the picture counts change, no folder does) shows on the
/// next frame; a count of 0 hides the folder (only folders holding pictures show).
#[test]
fn kittest_tree337_live_update_of_counts_shows_next_frame() {
    let mut h = menu(photos_account(50, 3));
    let built = builds(&h);
    assert_eq!(h.state().photos.ftree.node("ada/g03/f0003").and_then(|n| n.count), Some(3));
    let counts = h.state_mut().photos.counts.as_mut().expect("counts");
    counts.insert("ada/g03/f0003".into(), 9);
    counts.insert("ada/g04/f0004".into(), 0);
    h.run_steps(2);
    let t = &h.state().photos.ftree;
    assert_eq!(t.node("ada/g03/f0003").and_then(|n| n.count), Some(9), "the new count is drawn");
    assert!(t.node("ada/g04/f0004").is_none(), "an emptied folder leaves the tree");
    assert_eq!(builds(&h), built + 1);
}

/// Card 337: a folder shared with me arriving in a new listing, a colour set in place and a
/// drive list are all read; with nothing changed the next frames still build nothing.
#[test]
fn kittest_tree337_colour_and_shared_changes_show() {
    let mut h = menu(photos_account(20, 2));
    let built = builds(&h);
    let mut v = json!({ "space": "ada", "admin": false, "files": [], "folders": [] });
    let mut folders: Vec<serde_json::Value> = h.state().folders.iter().map(|f| json!(f.path)).collect();
    folders.push(json!("sam/Trip"));
    v["folders"] = json!(folders);
    v["folder_info"] = json!({ "ada/g01/f0001": { "id": "x", "owner": "ada", "colour": house::hex(house::FOLDER_COLOURS[2].1) } });
    v["shared"] = json!({ "folders": ["sam/Trip"], "files": [], "roles": { "sam/Trip": "view" } });
    h.state_mut().take_list(v);
    h.run_steps(3);
    let want = h.state().folder("ada/g01/f0001").and_then(|f| f.colour);
    assert!(want.is_some(), "the listing carries the colour");
    assert_eq!(h.state().photos.ftree.node("ada/g01/f0001").and_then(|n| n.colour), want, "the colour shows");
    assert!(h.state().photos.ftree.node("h:shared").is_some(), "the Shared with me heading shows");
    let built2 = builds(&h);
    assert!(built2 > built);
    h.run_steps(5);
    assert_eq!(builds(&h), built2, "then idle again");
}

/// Card 337: an added server folder and a share's role changed in place are read next frame.
#[test]
fn kittest_tree337_added_folder_and_share_role_show_next_frame() {
    use crate::foldertree::Access;
    let mut h = menu(photos_account(10, 2));
    let built = builds(&h);
    // Only the added-folder list changes in this step (its count is already known).
    h.state_mut().photos.counts.as_mut().expect("counts").insert("nas".into(), 2);
    h.run_steps(2);
    assert!(h.state().photos.ftree.node("nas").is_none(), "not added yet");
    h.state_mut().photo_extras = vec!["nas".into()];
    h.run_steps(2);
    assert!(h.state().photos.ftree.node("nas").is_some(), "the added folder is drawn");
    let home = h.state_mut();
    home.shared_folders = vec!["sam/Trip".into()];
    home.shared_roles.insert("sam/Trip".into(), "view".into());
    home.photos.shared_counts.insert("sam/Trip".into(), 1);
    h.run_steps(2);
    let t = &h.state().photos.ftree;
    assert_eq!(t.node("s:sam/Trip").map(|n| n.access), Some(Access::CanView));
    assert!(builds(&h) > built);
    h.state_mut().shared_roles.insert("sam/Trip".into(), "edit".into());
    h.run_steps(2);
    assert_eq!(h.state().photos.ftree.node("s:sam/Trip").map(|n| n.access), Some(Access::CanEdit), "the new role is drawn");
}

/// Card 337 round 2: a shared drive added, renamed or given another role (the drive list is
/// replaced, same count) shows on the next frame.
#[test]
fn kittest_tree337_shared_drive_change_shows_next_frame() {
    use super::drives::DriveInfo;
    let drive = |name: &str, role: &str| DriveInfo { id: "d1".into(), name: name.into(), role: role.into(), members: 2, changed: 0 };
    let mut h = menu(photos_account(10, 2));
    h.state_mut().drv.drives = Some(vec![drive("Team", "owner")]);
    h.run_steps(2);
    assert_eq!(h.state().photos.ftree.node("d:+d1").map(|n| n.name.clone()), Some("Team".into()), "an added drive is drawn");
    h.state_mut().drv.drives = Some(vec![drive("Crew", "owner")]);
    h.run_steps(2);
    assert_eq!(h.state().photos.ftree.node("d:+d1").map(|n| n.name.clone()), Some("Crew".into()), "a renamed drive is drawn");
    h.state_mut().drv.drives = Some(vec![drive("Crew", "view")]);
    h.run_steps(2);
    assert_eq!(h.state().photos.ftree.node("d:+d1").and_then(|n| n.owner.clone()), Some("Viewer".into()), "a new role is drawn");
}

/// Card 337 round 2: the list of folders shared with me alone changes (same count, no role).
#[test]
fn kittest_tree337_shared_folder_list_alone_shows_next_frame() {
    let mut h = menu(photos_account(10, 2));
    h.state_mut().photos.shared_counts.extend([("sam/Trip".to_string(), 1), ("sam/Trip2".to_string(), 1)]);
    h.state_mut().shared_folders = vec!["sam/Trip".into()];
    h.run_steps(2);
    assert!(h.state().photos.ftree.node("s:sam/Trip").is_some());
    h.state_mut().shared_folders = vec!["sam/Trip2".into()];
    h.run_steps(2);
    let t = &h.state().photos.ftree;
    assert!(t.node("s:sam/Trip").is_none() && t.node("s:sam/Trip2").is_some(), "the new list is drawn");
    // Only the shared folders' picture counts change (a live update).
    assert_eq!(t.node("s:sam/Trip2").and_then(|n| n.count), Some(1));
    h.state_mut().photos.shared_counts.insert("sam/Trip2".into(), 7);
    h.run_steps(2);
    assert_eq!(h.state().photos.ftree.node("s:sam/Trip2").and_then(|n| n.count), Some(7), "the new shared count is drawn");
}

/// Card 337 round 2: the owner flag and the library folder, changed alone, show next frame.
#[test]
fn kittest_tree337_admin_and_library_show_next_frame() {
    use crate::foldertree::Kind;
    let mut home = photos_account(10, 2);
    home.folders.push(FolderRow { path: "sam".into(), role: "viewer".into(), ..Default::default() });
    home.folders.push(FolderRow { path: "sam/Pics".into(), role: "viewer".into(), ..Default::default() });
    home.photos.counts.as_mut().expect("counts").insert("sam/Pics".into(), 1);
    let mut h = menu(home);
    let everyone = |h: &egui_kittest::Harness<'_, Home>| h.state().photos.ftree.nodes.iter().any(|n| n.kind == Kind::Everyone);
    assert!(!everyone(&h));
    h.state_mut().admin = true;
    h.run_steps(2);
    assert!(everyone(&h), "the owner's Everyone rows appear");
    assert!(h.state().photos.ftree.node("ada/g02/f0002").is_some());
    h.state_mut().photo_library = Some(Some("ada/g01".into()));
    h.run_steps(2);
    assert!(h.state().photos.ftree.node("ada/g02/f0002").is_none(), "only the library folder's tree shows");
}

/// Per-frame time of Photos' left column with 100,000 pictures counted in 2,000 folders. Prints
/// the numbers for the PR body; run with `cargo test -p starsheets bench337 -- --ignored --nocapture`.
#[test]
#[ignore = "timing bench: run by hand with --ignored --nocapture"]
fn bench337_photos_tree_100k_photos_2k_folders() {
    let mut h = menu(photos_account(2_000, 50));
    for _ in 0..5 {
        h.step();
    }
    let frames = 30;
    let t = Instant::now();
    for _ in 0..frames {
        h.step();
    }
    let ms = t.elapsed().as_secs_f64() * 1000.0 / f64::from(frames);
    println!("BENCH337 photos tree, 100k photos in 2k folders: {ms:.2} ms per frame (avg of {frames}, test profile), builds {}", builds(&h));
}

/// Card 335 slice L: the Photos menu harness runs `Home::logic` like the real driver (a harness
/// that drew `photo_left_ui` alone never booted the screen).
#[test]
fn kittest_tree335l_menu_harness_runs_logic() {
    let h = menu(photos_account(5, 1));
    assert!(h.state().booted, "logic ran in the menu harness");
}
