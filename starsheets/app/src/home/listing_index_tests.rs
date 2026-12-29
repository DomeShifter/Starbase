//! Card 337 (code review R6, quick win): the Drive listing is indexed once per change, not
//! searched and copied on every frame. Behaviour tests for the lookups the index serves, a
//! counter test (an idle frame builds no index) and a per-frame timing bench (10,000 files).

use std::time::Instant;

use super::*;
use serde_json::json;

/// Ada's account: `big` holds `n` files, and 200 folders (two levels) sit beside it.
fn big_drive(n: usize) -> Home {
    let mut home = Home { accounts: true, space: "ada".into(), view: Some(View::Mine("ada/big".into())), ..Default::default() };
    home.vo.size = 0;
    home.folders.push(FolderRow { path: "ada".into(), role: "owner".into(), ..Default::default() });
    home.folders.push(FolderRow { path: "ada/big".into(), id: "fold-big".into(), role: "owner".into(), ..Default::default() });
    for d in 0..20 {
        home.folders.push(FolderRow { path: format!("ada/d{d:02}"), role: "owner".into(), ..Default::default() });
        for e in 0..9 {
            home.folders.push(FolderRow { path: format!("ada/d{d:02}/e{e}"), role: "owner".into(), ..Default::default() });
        }
    }
    home.files = (0..n)
        .map(|i| FileRow {
            id: format!("id{i}"),
            name: format!("f{i:05}.txt"),
            folder: "ada/big".into(),
            modified: i as i64,
            size: 10,
            role: "owner".into(),
            ..Default::default()
        })
        .collect();
    home.listing_gen += 1;
    home
}

fn harness(home: Home) -> egui_kittest::Harness<'static, Home> {
    let h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        .with_accessibility_check(false)
        .build_ui_state(|ui, home: &mut Home| home.frame_for_test(ui), home);
    crate::fonts::install();
    h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
    crate::theme::install(&h.ctx);
    h
}

/// Per-frame time of the Drive page showing a 10,000-file folder (and of the owner's whole
/// Everyone view), after the first frames settle. Prints the numbers for the PR body; run with
/// `cargo test -p starsheets bench337 -- --ignored --nocapture`.
#[test]
#[ignore = "timing bench: run by hand with --ignored --nocapture"]
fn bench337_frame_time_10k_files() {
    for (label, view) in [("folder of 10,000 files", View::Mine("ada/big".into())), ("Everyone view", View::Everyone(String::new()))] {
        let mut home = big_drive(10_000);
        home.view = Some(view);
        let mut h = harness(home);
        for _ in 0..5 {
            h.step();
        }
        let frames = 30;
        let t = Instant::now();
        for _ in 0..frames {
            h.step();
        }
        let ms = t.elapsed().as_secs_f64() * 1000.0 / f64::from(frames);
        println!("BENCH337 {label}: {ms:.2} ms per frame (avg of {frames}, test profile)");
    }
}

/// The lookups as they were before card 337 (a scan of the whole listing each time).
fn scan_children(h: &Home, path: &str) -> Vec<String> {
    let mut c: Vec<String> =
        h.folders.iter().filter(|f| parent_of(&f.path) == path && f.path != path && !f.path.is_empty()).map(|f| f.path.clone()).collect();
    c.sort_by_key(|p| name_of(p).to_lowercase());
    c
}

fn scan_scope_counts(h: &Home, p: &str) -> (u64, u64) {
    let here = h.files.iter().filter(|f| f.folder == p && h.drive_path(&f.folder)).count() as u64;
    let kids = h.folders.iter().filter(|f| f.path != p && parent_of(&f.path) == p && h.drive_path(&f.path)).count() as u64;
    (here + kids, h.subtree_counts_now().get(p).copied().unwrap_or(0))
}

/// A listing with odd cases: names in mixed case, a folder listed twice, the empty path, a
/// folder shared with me (`~id`), someone else's space, and a file id listed twice.
fn odd_listing() -> Home {
    let mut h = Home::default();
    h.take_list(json!({
        "space": "ada", "admin": true,
        "files": [
            {"id": "a1", "name": "one.txt", "folder": "ada", "owner": "ada", "modified": 1, "size": 1, "version": "1-1"},
            {"id": "a2", "name": "Two.txt", "folder": "ada/Beta", "owner": "ada", "modified": 1, "size": 1, "version": "1-1"},
            {"id": "a3", "name": "three.txt", "folder": "ada/Beta/deep", "owner": "ada", "modified": 1, "size": 1, "version": "1-1"},
            {"id": "a2", "name": "dup.txt", "folder": "ada/alpha", "owner": "ada", "modified": 1, "size": 1, "version": "1-1"},
            {"id": "s1", "name": "shared.txt", "folder": "~f9/Trip", "owner": "sam", "role": "view", "modified": 1, "size": 1, "version": "1-1"},
            {"id": "b1", "name": "bob.txt", "folder": "bob/x", "owner": "bob", "modified": 1, "size": 1, "version": "1-1"},
        ],
        "folders": ["ada", "ada/Beta", "ada/alpha", "ada/Beta/deep", "ada/Beta", "ada/gamma", "~f9/Trip", "bob", "bob/x", ""],
        "folder_info": {"ada/Beta": {"id": "fb", "owner": "ada", "colour": ""}, "~f9/Trip": {"id": "f9", "owner": "sam", "role": "view"}},
        "shared": {"folders": ["~f9/Trip"], "files": ["s1"], "roles": {"~f9/Trip": "view"}},
        "people": [{"username": "sam", "name": "Sam"}, {"username": "bob", "name": "Bob"}],
    }));
    h
}

const PATHS: [&str; 12] =
    ["", "ada", "ada/Beta", "ada/beta", "ada/alpha", "ada/Beta/deep", "ada/gamma", "~f9/Trip", "~f9", "bob", "bob/x", "nowhere"];

/// Card 337 Done when: the lookups answer exactly as the scans did (same row, same order).
#[test]
fn index337_lookups_answer_as_the_scans_did() {
    let h = odd_listing();
    for p in PATHS {
        let scan = h.folders.iter().find(|f| f.path == p);
        assert!(
            std::ptr::eq(h.folder(p).map_or(std::ptr::null(), |f| f as *const _), scan.map_or(std::ptr::null(), |f| f as *const _)),
            "folder({p:?})"
        );
        assert_eq!(h.folder_children(p), scan_children(&h, p), "children of {p:?}");
        assert_eq!(h.scope_counts(p), scan_scope_counts(&h, p), "counts of {p:?}");
        assert_eq!(
            h.has_subfolders(p),
            scan_scope_counts(&h, p).0 > h.files.iter().filter(|f| f.folder == p && h.drive_path(&f.folder)).count() as u64,
            "has_subfolders({p:?})"
        );
    }
    assert_eq!(*h.subtree_counts(), h.subtree_counts_now(), "subtree counts");
    assert_eq!(
        h.folder_children("ada"),
        ["ada/alpha", "ada/Beta", "ada/Beta", "ada/gamma"],
        "sorted ignoring case, a twice-listed folder twice as before"
    );
    for id in ["a1", "a2", "a3", "s1", "b1", "zz"] {
        let scan = h.files.iter().find(|f| f.id == id);
        assert_eq!(h.file(id).map(|f| (&f.name, &f.folder)), scan.map(|f| (&f.name, &f.folder)), "file({id})");
    }
    assert_eq!(h.file("a2").map(|f| f.name.as_str()), Some("Two.txt"), "a twice-listed id: the first row, as the scan found");
    assert_eq!(h.folder("ada/Beta").and_then(|f| f.colour), h.folders.iter().find(|f| f.path == "ada/Beta").and_then(|f| f.colour));
}

/// Card 337 Done when: an idle frame builds no index; a new listing from the server builds it
/// once and is shown; a rename in place and the search filter still read the live listing.
#[test]
fn kittest_index337_idle_frames_build_nothing_and_a_new_listing_shows() {
    // File cards carry no label of their own (only a moving one does): what the page lists is
    // read from contents(), the rows the grid draws; folders from the drawn tree.
    let ids = |h: &egui_kittest::Harness<'_, Home>| h.state().contents().1.iter().map(|f| f.id.clone()).collect::<Vec<_>>();
    let mut h = harness(big_drive(2_000));
    h.run_steps(4);
    let built = h.state().memo.borrow().index_builds;
    assert!(built >= 1, "the first frames build the index");
    h.run_steps(6);
    assert_eq!(h.state().memo.borrow().index_builds, built, "idle frames build no index");
    assert_eq!(ids(&h).len(), 2_000, "the folder's files are listed");
    assert!(h.state().ftree.node("m:ada/d03").is_some(), "the tree is drawn from the index");
    // A listing from the server (live update): a file goes, one comes, a folder is renamed.
    let mut v = json!({ "space": "ada", "admin": true, "files": [], "folders": ["ada", "ada/big", "ada/Renamed"] });
    v["files"] = json!([
        {"id": "new1", "name": "aaa-new.txt", "folder": "ada/big", "owner": "ada", "modified": 1, "size": 1, "version": "1-1"},
        {"id": "id1", "name": "f00001.txt", "folder": "ada/big", "owner": "ada", "modified": 1, "size": 1, "version": "1-1"},
    ]);
    h.state_mut().take_list(v);
    h.run_steps(3);
    assert_eq!(h.state().memo.borrow().index_builds, built + 1, "a new listing builds the index once");
    assert_eq!(ids(&h), ["new1", "id1"], "the new listing shows, sorted by name; the gone files are gone");
    assert!(h.state().ftree.node("m:ada/Renamed").is_some() && h.state().ftree.node("m:ada/d03").is_none(), "the tree follows the new listing");
    let st = h.state();
    assert!(st.file("id0").is_none() && st.file("new1").is_some(), "file() reads the new listing");
    assert!(st.folder("ada/d00").is_none() && st.folder("ada/Renamed").is_some(), "folder() reads the new listing");
    assert_eq!(st.folder_children("ada"), ["ada/big", "ada/Renamed"]);
}

/// Card 337: sorting and the search filter give the same rows as worked out afresh, and a
/// change made straight to the rows (as tests and drops do) with a new generation is read.
#[test]
fn index337_sort_search_and_in_place_rename_read_the_live_listing() {
    let mut h = big_drive(500);
    let fresh = |h: &Home| {
        let (fo, fi) = h.contents_now();
        (fo.iter().map(|f| f.path.clone()).collect::<Vec<_>>(), fi.iter().map(|f| f.id.clone()).collect::<Vec<_>>())
    };
    let shown = |h: &Home| {
        let (fo, fi) = h.contents();
        (fo.iter().map(|f| f.path.clone()).collect::<Vec<_>>(), fi.iter().map(|f| f.id.clone()).collect::<Vec<_>>())
    };
    assert_eq!(shown(&h), fresh(&h));
    h.sort.descending = !h.sort.descending;
    assert_eq!(shown(&h), fresh(&h), "sorted the other way");
    h.finder.search = "f0001".into();
    assert_eq!(shown(&h), fresh(&h), "search filter");
    assert_eq!(shown(&h).1.len(), 10, "f00010..f00019");
    h.finder.search.clear();
    // Rename in place: the row keeps its slot, the generation moves on.
    let i = h.folders.iter().position(|f| f.path == "ada/d03").unwrap_or_default();
    assert!(h.folder("ada/d03").is_some());
    h.folders[i].path = "ada/zz".into();
    h.listing_gen += 1;
    assert!(h.folder("ada/d03").is_none() && h.folder("ada/zz").is_some(), "the renamed folder is found by its new name");
    assert_eq!(h.folder_children("ada").last().map(String::as_str), Some("ada/zz"));
    // Two lookups in one frame share one index; the rows shown are shared, not copied.
    let a = h.contents();
    let b = h.contents();
    assert!(Rc::ptr_eq(&a.1, &b.1), "contents() hands out the kept rows");
}

/// Card 337 step 2 Done when: an idle frame copies no rows' keys (the order shown is kept with
/// the rows), a new listing rebuilds it once, and the order matches a fresh one.
#[test]
fn kittest_index337_idle_frames_build_no_order() {
    let mut h = harness(big_drive(2_000));
    for _ in 0..3 {
        h.step();
    }
    let built = h.state().memo.borrow().order_builds;
    assert!(built > 0, "the page built its order once");
    for _ in 0..10 {
        h.step();
    }
    assert_eq!(h.state().memo.borrow().order_builds, built, "idle frames build no order");
    let (a, b) = (h.state().order(), h.state().order());
    assert!(Rc::ptr_eq(&a, &b), "two calls share one order");
    let fresh = {
        let (fo, fi) = h.state().contents_now();
        h.state().shown(&fo, &fi).0
    };
    assert_eq!(a.to_vec(), fresh, "same order as a fresh one");
    h.state_mut().sort.descending = !h.state().sort.descending;
    h.step();
    assert_eq!(h.state().memo.borrow().order_builds, built + 1, "a new sort builds it once");
    let (fo, fi) = h.state().contents_now();
    assert_eq!(h.state().order().to_vec(), h.state().shown(&fo, &fi).0);
}

fn lazy_reply(names: &[(&str, &str)]) -> serde_json::Value {
    let files: Vec<_> = names
        .iter()
        .map(|(id, n)| json!({"id": id, "name": n, "folder": "ada/big", "owner": "ada", "role": "owner", "modified": 1, "size": 1, "version": "1-1"}))
        .collect();
    json!({"lazy": "ada/big", "files": files, "folders": []})
}

/// Card 337 round 2: rows replaced with the SAME count (a rename inside a lazily loaded folder)
/// must show on the next frame: only the generation tells the kept rows (and order) they changed.
#[test]
fn kittest_index337_same_count_lazy_rename_shows_next_frame() {
    let mut home = Home { accounts: true, space: "ada".into(), view: Some(View::Mine("ada/big".into())), ..Default::default() };
    home.folders.push(FolderRow { path: "ada/big".into(), role: "owner".into(), ..Default::default() });
    home.take_lazy(lazy_reply(&[("a", "alpha.txt"), ("b", "beta.txt"), ("c", "gamma.txt")]));
    let mut h = harness(home);
    h.step();
    let names = |h: &egui_kittest::Harness<'_, Home>| h.state().contents().1.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&h), ["alpha.txt", "beta.txt", "gamma.txt"]);
    let order = h.state().order();
    // Same count, one renamed (a live update of the folder).
    h.state_mut().take_lazy(lazy_reply(&[("a", "alpha.txt"), ("b", "zeta-renamed.txt"), ("c", "gamma.txt")]));
    h.step();
    assert_eq!(names(&h), ["alpha.txt", "gamma.txt", "zeta-renamed.txt"], "the renamed file shows by its new name");
    assert!(!Rc::ptr_eq(&order, &h.state().order()), "and the order was rebuilt");
    assert!(h.state().file("b").is_some_and(|f| f.name == "zeta-renamed.txt"), "file() reads the new row");
}

/// Card 348 H5: a text search answer that comes after the words in the box changed is dropped, and
/// emptying the box forgets the hits it had.
#[test]
fn search_late_answer_is_dropped_and_an_empty_box_forgets_its_hits() {
    let mut home = big_drive(20);
    let ctx = egui::Context::default();
    let answer = |h: &mut Home, q: &str, id: &str| {
        h.listed_at = gridcraft_ui_egui::monotonic_ms();
        let part = crate::home::search::Part { words: q.into(), ..Default::default() };
        h.inbox.borrow_mut().push(Reply::Found(part, Ok(serde_json::json!({"hits": [{"id": id, "snippet": "hit"}]}))));
        h.logic(&ctx);
    };
    home.finder.search = "zz".into();
    answer(&mut home, "zz", "id3");
    assert_eq!((home.finder.found_for.as_str(), home.finder.found.contains_key("id3")), ("zz", true), "the answer for these words is kept");
    answer(&mut home, "zy", "id7");
    assert_eq!(home.finder.found_for, "zz", "a late answer for other words changes nothing");
    assert!(home.finder.found.contains_key("id3") && !home.finder.found.contains_key("id7"));
    home.asked = "zz".into();
    home.finder.search.clear();
    home.ask_text_matches(&ctx);
    assert!(home.finder.found.is_empty() && home.finder.found_for.is_empty(), "an empty box forgets the hits");
}

/// Same for search hits replaced by the same number of others (a live update of the text search).
#[test]
fn index337_same_count_search_hits_replace_rows() {
    let mut home = big_drive(20);
    home.finder.search = "zz".into();
    let ctx = egui::Context::default();
    let ids = |h: &Home| h.contents().1.iter().map(|f| f.id.clone()).collect::<Vec<_>>();
    for (hit, want) in [("id3", "id3"), ("id7", "id7")] {
        // Not "time to list again" (that would ask the store, whatever the uptime): only the reply.
        home.listed_at = gridcraft_ui_egui::monotonic_ms();
        let part = crate::home::search::Part { words: "zz".into(), ..Default::default() };
        home.inbox.borrow_mut().push(Reply::Found(part, Ok(serde_json::json!({"hits": [{"id": hit, "snippet": "hit"}]}))));
        home.logic(&ctx);
        assert_eq!(ids(&home), [want], "one hit swapped for another keeps the count but shows the new row");
    }
}
