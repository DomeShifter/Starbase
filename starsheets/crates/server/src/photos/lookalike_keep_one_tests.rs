//! Card 368 S8-2 (spec P13, D5, E19-E26; James Q1 of 17 Dec: "Only one and only 1 is kept. It
//! must be made clear to the user."; Q6: "No, keep one there"): a filling Keep (`"fill": 2`)
//! that also carries `"one": 1` and the list of identical files the page showed going
//! (`"goes"`) keeps ONE file of each kept stack and bins exactly the files the page said go,
//! after their details and marks reached the one file. Without the flag nothing more is binned.
//! Every test goes through the real HTTP route.

use super::http::{Got, send};
use super::lookalike_fill_tests::{date_of, give, id, share, shown, undo};
use super::lookalike_giver_tests::{OLD, fresh, v3};
use super::lookalike_keep_moves_tests::{KEEP, TIFF, XMP, binned, body, ids_of, prop, set_side, side_of};
use super::lookalike_v3_tests::{app_with, app_with_bytes, meta, pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

/// Every identical file the page shows going, over all copies (`v3.plan.goes`).
fn goes_of(g: &Value) -> Vec<Value> {
    g["photos"].as_array().into_iter().flatten().flat_map(|p| p["v3"]["plan"]["goes"].as_array().cloned().unwrap_or_default()).collect()
}

/// A filling, one-file Keep of group `g`: bin `bin`, the page's arrivals and `goes`.
fn one_body(g: &Value, bin: &[&str], goes: &[Value]) -> String {
    json!({"lookalike": {"key": g["key"], "stamp": g["stamp"]}, "bin": bin, "chosen": [], "fill": 2, "shown": shown(g), "one": 1, "goes": goes})
        .to_string()
}

async fn keep_one(app: &Shared, user: &str, g: &Value, bin: &[&str]) -> Got {
    send(app, "POST", KEEP, Some(user), &[], &one_body(g, bin, &goes_of(g))).await
}

/// ada's stack `x` + `y` (identical) and b.jpg (a re-save, binned by default, holding the date
/// OLD): the stack is the kept copy. Returns the paths by id.
async fn scene(what: &str, x: &str, y: &str) -> (Shared, HashMap<String, String>) {
    let b = "ada/Tb/b.jpg";
    let (app, th) = app_with(what, &["ada"], &[(x, (80, 60)), (y, (80, 60)), (b, (72, 54))]).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(x, b, "saved"), (y, b, "saved")]);
    give(&app, b, OLD);
    let paths = ids_of(&app).into_iter().map(|(p, i)| (i, p)).collect();
    (app, paths)
}

/// The stack's one file and its file that goes, by path, from the page's plan.
fn one_and_other(p: &HashMap<String, Value>, paths: &HashMap<String, String>, g: &Value) -> (String, String) {
    let plan = v3(p, "a.jpg", "plan");
    let one = plan["keeper"].as_str().unwrap_or_else(|| panic!("setup: no one file: {g}")).to_string();
    let goes = plan["goes"].as_array().cloned().unwrap_or_default();
    assert_eq!(goes.len(), 1, "setup: one identical file goes: {g}");
    (paths[&one].clone(), paths[goes[0].as_str().unwrap()].clone())
}

/// M1 (test 1): no `"one"`: every file of the kept stack stays, with the old body and with a
/// filling Keep alike.
#[tokio::test]
async fn old_shape_keep_leaves_every_file_of_a_kept_stack() {
    for (n, filling) in [false, true].into_iter().enumerate() {
        let (x, y) = ("ada/O1/a.jpg", "ada/O2/a.jpg");
        let (app, _) = scene(&format!("lk-one-old{n}"), x, y).await;
        let (g, p) = fresh(&app, "ada", "a.jpg").await;
        let b = id(&p, "b.jpg");
        let r = if filling {
            super::lookalike_fill_tests::keep_fill(&app, "ada", &g, &[&b]).await
        } else {
            send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&b], &[])).await
        };
        assert_eq!((r.status, binned(&r.json)), (200, vec![b]), "filling {filling}: {}", r.json);
        assert!(app.store.full(x).is_file() && app.store.full(y).is_file(), "filling {filling}: both identical files stay");
    }
}

/// James Q1 (tests 2, 6, 12, 17): the stack keeps its one file (the plan's keeper, which is the
/// receiver: D5); the identical file the page showed going goes to the Bin in the same Keep,
/// after the date reached the one file; Undo brings it back to its folder with its own details
/// file, and takes the date off the one file again.
#[tokio::test]
async fn q1_a_kept_stack_keeps_one_file_and_bins_the_identical_ones() {
    let (app, paths) = scene("lk-one-keep", "ada/K1/a.jpg", "ada/K2/a.jpg").await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let (one, other) = one_and_other(&p, &paths, &g);
    assert_eq!(p["a.jpg"]["v3"]["receiver"], v3(&p, "a.jpg", "plan")["keeper"], "D5: the receiver is the one file: {g}");
    let other_side = side_of(&app, &other);
    let b = id(&p, "b.jpg");
    let r = keep_one(&app, "ada", &g, &[&b]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let mut got = binned(&r.json);
    got.sort();
    let mut want = vec![b.clone(), id_of_path(&paths, &other)];
    want.sort();
    assert_eq!(got, want, "P7: exactly the ticked copy and the file the page showed going: {}", r.json);
    assert!(app.store.full(&one).is_file(), "the one file stays");
    assert!(!app.store.full(&other).exists(), "the identical file went to the Bin");
    assert_eq!(date_of(&app, &one).as_deref(), Some(OLD), "the date reached the one file");
    let u = undo(&app, "ada", &r.json).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert!(app.store.full(&other).is_file(), "Undo: the identical file is back in its folder");
    assert_eq!(side_of(&app, &other), other_side, "Undo: with its own details file");
    assert_eq!(date_of(&app, &one), None, "Undo takes the date off the one file again");
}

fn id_of_path(paths: &HashMap<String, String>, path: &str) -> String {
    paths.iter().find(|(_, p)| *p == path).map(|(i, _)| i.clone()).unwrap_or_default()
}

/// Three identical files: ada's two and Ben's; b.jpg is ada's re-save holding the date. Ben's
/// lies in a server folder that ada has too (card 548); ada's folders are
/// shared with Ben by name, so they are only in his Shared with me (card 345 S4, James 19 Dec).
async fn with_ben(what: &str) -> (Shared, HashMap<String, String>) {
    let (a1, a2, bn, b) = ("ada/A1/a.jpg", "ada/A2/a.jpg", "ben/starbase-mounts/B/a.jpg", "ada/Tb/b.jpg");
    let (app, th) = app_with(what, &["ada", "ben"], &[(a1, (80, 60)), (a2, (80, 60)), (bn, (80, 60)), (b, (72, 54))]).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(a1, b, "saved"), (a2, b, "saved"), (bn, b, "saved")]);
    for (folder, with) in [("ada/A1", "ben"), ("ada/A2", "ben"), ("ada/Tb", "ben")] {
        share(&app, folder, with, true);
    }
    give(&app, b, OLD);
    let ids = ids_of(&app);
    (app, ids)
}

/// E19 (test 4), both ways round: ada's Keep bins her own identical file only; Ben's file stays
/// byte-identical. ada's files never reach Ben's Look-alikes (shared with him by name), so no
/// Keep of his can name them.
#[tokio::test]
async fn q1_bens_file_in_the_stack_stays_and_ben_as_caller_never_bins_adas_file() {
    let (a1, a2, bn) = ("ada/A1/a.jpg", "ada/A2/a.jpg", "ben/starbase-mounts/B/a.jpg");
    let (app, ids) = with_ben("lk-one2-ben").await;
    let bens = std::fs::read(app.store.full(bn)).unwrap();
    let b = "ada/Tb/b.jpg";
    // Positive control: the same read as ada holds all four files.
    assert_eq!(super::lookalike_giver_tests::held(&app, "ada", &[a1, a2, bn, b]).await.len(), 4, "control: ada's read");
    assert_eq!(super::lookalike_giver_tests::held(&app, "ben", &[a1, a2, b]).await, Vec::<String>::new(), "ada's files in Ben's Look-alikes");
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(goes_of(&g), vec![json!(ids[a2])], "setup: {g}");
    let r = keep_one(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(binned(&r.json).contains(&ids[a2]) && !app.store.full(a2).exists(), "ada's identical file goes: {}", r.json);
    assert!(app.store.full(a1).is_file(), "the one file stays");
    assert_eq!(std::fs::read(app.store.full(bn)).unwrap(), bens, "Ben's file is byte-identical");
    assert!(!app.store.full(&format!("{bn}.xmp")).exists(), "Ben's file is never written");
}

/// Lead (S8-2 review): an identical file with Starbase edits stays, on the page AND in Keep, so
/// the group can still be kept. Control: before the edit it was the file going.
#[tokio::test]
async fn q1_an_edited_identical_file_stays_and_page_and_keep_agree() {
    let (app, paths) = scene("lk-one-edited", "ada/E1/a.jpg", "ada/E2/a.jpg").await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let (one, other) = one_and_other(&p, &paths, &g);
    super::lookalike_keep_moves_tests::edits_side(&app, &other, 20);
    // The index has read the edit (as r887d_p2): an edit it has not read refuses any Keep (r887c).
    service(&app.store).unwrap().with_db(|ix| {
        assert_eq!(ix.conn().execute("UPDATE photos SET edits = 'probe' WHERE path = ?1", [&other]).unwrap(), 1, "setup");
    });
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let word = p["a.jpg"]["version"]["files"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|f| f["id"] == json!(id_of_path(&paths, &other)))
        .map(|f| f["stack"].clone());
    assert_eq!((word, goes_of(&g)), (Some(json!("stays")), vec![]), "the page: the edited file stays: {g}");
    // An edited file in the group makes b.jpg "kept by default": ticked on purpose here.
    let b = id(&p, "b.jpg");
    let mut v: Value = serde_json::from_str(&one_body(&g, &[&b], &goes_of(&g))).unwrap();
    v["chosen"] = json!([b]);
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &v.to_string()).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![b]), "Keep agrees: {}", r.json);
    assert!(app.store.full(&other).is_file() && app.store.full(&one).is_file());
}

/// E22 (test 7): the rating of the identical file that goes moves to the one file.
#[tokio::test]
async fn q1_the_rating_of_a_file_that_goes_moves_to_the_one_file() {
    let (app, paths) = scene("lk-one-rating", "ada/R1/a.jpg", "ada/R2/a.jpg").await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let (one, other) = one_and_other(&p, &paths, &g);
    set_side(&app, &other, &[(XMP, "xmp", "Rating", "4")]);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let r = keep_one(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(!app.store.full(&other).exists(), "{}", r.json);
    assert_eq!(prop(&app, &one, XMP, "Rating").as_deref(), Some("4"), "the rating reached the one file");
}

/// E24 + class 7 (test 8): an identical file that is not the same bytes any more (the index's
/// proof), or that vanished, refuses the whole Keep: nothing binned, nothing written.
#[tokio::test]
async fn q1_a_file_with_other_bytes_or_vanished_refuses_the_whole_keep() {
    for (n, vanish) in [false, true].into_iter().enumerate() {
        let (app, paths) = scene(&format!("lk-one-bytes{n}"), "ada/B1/a.jpg", "ada/B2/a.jpg").await;
        let (g, p) = fresh(&app, "ada", "a.jpg").await;
        let (one, other) = one_and_other(&p, &paths, &g);
        if vanish {
            std::fs::remove_file(app.store.full(&other)).unwrap();
        } else {
            service(&app.store).unwrap().with_db(|ix| {
                let k = ix.conn().execute("UPDATE photos SET hash = 'f00d' WHERE path = ?1", [&other]).unwrap();
                assert_eq!(k, 1, "setup");
            });
        }
        let r = keep_one(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
        assert_eq!(r.status, 409, "vanish {vanish}: {}", r.json);
        assert!(app.store.full("ada/Tb/b.jpg").is_file(), "vanish {vanish}: nothing binned");
        assert_eq!(side_of(&app, &one), None, "vanish {vanish}: nothing written");
        assert_eq!(app.store.full(&other).is_file(), !vanish, "vanish {vanish}");
    }
}

/// D5 (test 10): the app's list of files going must be the server's, or nothing happens; the
/// flag without a filling Keep, or with any other value, is refused too.
#[tokio::test]
async fn q1_the_shown_list_must_match_or_it_is_refused() {
    let (app, paths) = scene("lk-one-list", "ada/L1/a.jpg", "ada/L2/a.jpg").await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let (one, other) = one_and_other(&p, &paths, &g);
    let b = id(&p, "b.jpg");
    let mut bad = vec![one_body(&g, &[&b], &[]), one_body(&g, &[&b], &[json!(id_of_path(&paths, &one))])];
    let mut v: Value = serde_json::from_str(&one_body(&g, &[&b], &goes_of(&g))).unwrap();
    v.as_object_mut().unwrap().remove("fill");
    bad.push(v.to_string());
    v["fill"] = json!(2);
    v["one"] = json!(2);
    bad.push(v.to_string());
    for s in bad {
        let r = send(&app, "POST", KEEP, Some("ada"), &[], &s).await;
        assert_eq!(r.status, 409, "{s}: {}", r.json);
        assert!(app.store.full(&other).is_file() && app.store.full("ada/Tb/b.jpg").is_file(), "nothing binned: {s}");
        assert_eq!(side_of(&app, &one), None, "nothing written: {s}");
    }
    let r = keep_one(&app, "ada", &g, &[&b]).await;
    assert_eq!(r.status, 200, "control: the page's own list: {}", r.json);
    assert!(!app.store.full(&other).exists());
}

/// Failure (test 11): the one file's details file can't be written: no file is binned.
#[tokio::test]
async fn q1_a_failed_write_bins_no_file() {
    let (app, paths) = scene("lk-one-fail", "ada/F1/a.jpg", "ada/F2/a.jpg").await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let (one, other) = one_and_other(&p, &paths, &g);
    keep_merge::fail_write(&app.store.full(&one).to_string_lossy());
    let r = keep_one(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert!(app.store.full(&other).is_file() && app.store.full("ada/Tb/b.jpg").is_file(), "nothing binned");
    assert_eq!(side_of(&app, &one), None);
}

/// Q6 (test 13; James: "No, keep one there"): a stack he kept on purpose in Exact copies keeps
/// one file like any other.
#[tokio::test]
async fn q6_a_stack_kept_on_purpose_in_exact_copies_still_keeps_one_file() {
    let (app, paths) = scene("lk-one-q6", "ada/Q1/a.jpg", "ada/Q2/a.jpg").await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let (_, other) = one_and_other(&p, &paths, &g);
    let files: Vec<String> =
        p["a.jpg"]["version"]["files"].as_array().into_iter().flatten().filter_map(|f| f["id"].as_str().map(str::to_string)).collect();
    service(&app.store).unwrap().with_db(|ix| dups_keep::write_kept(ix, "ada", dups_keep::KeptBy::Exact, "q6-key", &files, true).unwrap());
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(goes_of(&g).len(), 1, "setup: still one file going: {g}");
    let r = keep_one(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(!app.store.full(&other).exists(), "{}", r.json);
}

/// E25 (test 9, Keep's side): Keep never bins two names of one disk entry. A page made before z
/// became a second name of x's entry (then both went) is refused once they are one entry: Keep
/// reads the disk entries itself, and nothing is binned. With a fresh page whose one file is x,
/// its second name z stays and only w goes.
#[tokio::test]
async fn q1_keep_never_bins_two_names_for_one_disk_entry() {
    let (x, z, w, b) = ("ada/H1/a.jpg", "ada/H2/a.jpg", "ada/H3/a.jpg", "ada/Tb/b.jpg");
    let (app, th) = app_with("lk-one-names-keep", &["ada"], &[(x, (80, 60)), (z, (80, 60)), (w, (80, 60)), (b, (72, 54))]).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(x, b, "saved"), (z, b, "saved"), (w, b, "saved")]);
    give(&app, b, OLD);
    let ids = ids_of(&app);
    let star = super::lookalike_stack_one_tests::star;
    star(&app, "ada", &ids[w]).await;
    // z's row holds x's time, as z will on disk once it is a second name of x's entry: the page's
    // size and time of every file then still match the disk, so only Keep's own read of the disk
    // entries can see that x and z became one entry.
    service(&app.store).unwrap().with_db(|ix| {
        let sql = "UPDATE photos SET mtime_ns = (SELECT mtime_ns FROM photos WHERE path = ?2) WHERE path = ?1";
        assert_eq!(ix.conn().execute(sql, [z, x]).unwrap(), 1, "setup");
    });
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let mut goes = goes_of(&g);
    goes.sort_by_key(|v| v.to_string());
    let mut want = vec![json!(ids[x]), json!(ids[z])];
    want.sort_by_key(|v| v.to_string());
    assert_eq!(goes, want, "setup: x and z go while they are two files: {g}");
    std::fs::remove_file(app.store.full(z)).unwrap();
    std::fs::hard_link(app.store.full(x), app.store.full(z)).unwrap();
    let entry = |path: &str| super::super::lookalike_route::disk_entry(&app.store, path);
    assert!(entry(x).is_some() && entry(x) == entry(z), "setup: z is a second name of x's entry");
    let r = keep_one(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!(r.status, 409, "the old page's list, now two names of one entry: {}", r.json);
    assert!([x, z, w, b].iter().all(|f| app.store.full(f).is_file()), "nothing binned: {}", r.json);
    let r = send(&app, "POST", &format!("/api/files/{}/star", ids[w]), Some("ada"), &[], r#"{"on":false}"#).await;
    assert_eq!(r.status, 200, "setup: unstar w");
    star(&app, "ada", &ids[x]).await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(goes_of(&g), vec![json!(ids[w])], "setup: only w goes: {g}");
    let r = keep_one(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(!app.store.full(w).exists(), "control: w went: {}", r.json);
    assert!(app.store.full(x).is_file() && app.store.full(z).is_file(), "both names of the one file stay: {}", r.json);
    assert!(!binned(&r.json).contains(&ids[z]) && !binned(&r.json).contains(&ids[x]), "{}", r.json);
}

/// 3c (test 15): once the stack keeps one file, its Exact copies group is gone; Undo brings it
/// back with both files. Control: the group is there before the Keep.
#[tokio::test]
async fn q1_the_exact_copies_group_is_gone_after_and_back_after_undo() {
    let exact_of = super::lookalike_fill_exact_tests::exact_of;
    let (app, paths) = scene("lk-one-exact", "ada/X1/a.jpg", "ada/X2/a.jpg").await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let (one, other) = one_and_other(&p, &paths, &g);
    let (one_id, other_id) = (id_of_path(&paths, &one), id_of_path(&paths, &other));
    let count = |g: &Value| g["photos"].as_array().map_or(0, Vec::len);
    let before = exact_of(&app, &one_id).await.unwrap_or_else(|| panic!("control: the stack is an Exact copies group"));
    let has = |g: &Value, id: &str| g["photos"].as_array().into_iter().flatten().any(|p| p["id"] == id);
    assert!(count(&before) == 2 && has(&before, &other_id), "control: both files: {before}");
    let r = keep_one(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(exact_of(&app, &one_id).await, None, "after Keep: one file, no Exact copies group");
    let u = undo(&app, "ada", &r.json).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert!(app.store.full(&other).is_file(), "setup: Undo brought the file back");
    let after = exact_of(&app, &one_id).await.unwrap_or_else(|| panic!("after Undo: the Exact copies group is back"));
    assert_eq!(count(&after), 2, "after Undo: both files again: {after}");
}

/// #1245 review MUST: with `"fill": 2` Keep reads the disk entries, so whether an identical file
/// goes decides which copy's camera the one file gets, and the page and Keep agree. Stack: x (the
/// one file, a date in its picture, no camera), z (read-only: stays; camera Z) and y (goes: an
/// earlier date and camera Y beside it). y going makes its date the date's copy, so its camera
/// is the one copied; had y stayed, z's (first by path) would be.
#[tokio::test]
async fn q1_with_fill_a_file_that_goes_decides_the_camera_and_page_and_keep_agree() {
    let (x, z, y, b) = ("ada/C1/a.jpg", "ada/C2ro/a.jpg", "ada/C3/a.jpg", "ada/Tb/b.jpg");
    // A date taken and no camera in the picture (`exif_block` would write one).
    let at = "2019:06:03 10:00:00";
    let pic = super::super::copy_marks_tests::with_exif(&jpeg(&halves(80, 60)), None, at, at, false);
    let files = [(x, pic.clone()), (z, pic.clone()), (y, pic.clone()), (b, jpeg(&halves(72, 54)))];
    let (app, th) = app_with_bytes("lk-one-camera", &["ada"], &files, None).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(x, b, "saved"), (z, b, "saved"), (y, b, "saved")]);
    super::edits::set_read_only("ada/C2ro");
    meta(&app, x, Some("2019-06-03T10:00:00"), None, None);
    set_side(&app, y, &[(TIFF, "tiff", "Make", "Ycam"), (TIFF, "tiff", "Model", "Y1")]);
    give(&app, y, OLD);
    meta(&app, y, Some(OLD), None, Some("Ycam"));
    set_side(&app, z, &[(TIFF, "tiff", "Make", "Zcam"), (TIFF, "tiff", "Model", "Z1")]);
    meta(&app, z, Some("2019-06-03T10:00:00"), None, Some("Zcam"));
    // The index holds the whole camera too, as the reader would have left it.
    service(&app.store).unwrap().with_db(|ix| {
        for (path, model) in [(y, "Y1"), (z, "Z1")] {
            assert_eq!(ix.conn().execute("UPDATE photos SET model = ?2 WHERE path = ?1", [path, model]).unwrap(), 1, "setup");
        }
    });
    let ids = ids_of(&app);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let plan = v3(&p, "a.jpg", "plan");
    assert_eq!((plan["keeper"].clone(), plan["goes"].clone()), (json!(ids[x]), json!([ids[y]])), "setup: {g}");
    let cam: Vec<Value> = plan["added"].as_array().into_iter().flatten().filter(|a| a["field"] == "camera").map(|a| a["file"].clone()).collect();
    assert_eq!(cam, vec![json!(ids[y])], "the page: the camera of the file that goes: {plan}");
    let r = keep_one(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(prop(&app, x, TIFF, "Model").as_deref(), Some("Y1"), "Keep: the same camera as the page");
    assert!(!app.store.full(y).exists() && app.store.full(z).is_file(), "y went, z stayed");
}

/// E26 (test 16): a stack of many identical files goes whole: every file but the one file is
/// in the Bin after one Keep and back after one Undo.
#[tokio::test]
#[ignore = "slow: 400 pictures"]
async fn q1_four_hundred_identical_files_go_whole_or_not_at_all() {
    let names: Vec<String> = (0..400).map(|i| format!("ada/N{i:03}/a.jpg")).collect();
    let b = "ada/Tb/b.jpg";
    let mut files: Vec<(&str, (u32, u32))> = names.iter().map(|n| (n.as_str(), (80, 60))).collect();
    files.push((b, (72, 54)));
    let (app, th) = app_with("lk-one-400", &["ada"], &files).await;
    super::hold_index_lag(&app.store.root);
    let list: Vec<(&str, &str, &str)> = names.iter().map(|n| (n.as_str(), b, "saved")).collect();
    pairs(&app, &th, &list);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(goes_of(&g).len(), 399, "setup");
    let r = keep_one(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!((r.status, binned(&r.json).len()), (200, 400), "{}", r.json["not_binned"]);
    assert_eq!(names.iter().filter(|n| app.store.full(n).is_file()).count(), 1);
    let u = undo(&app, "ada", &r.json).await;
    assert_eq!(u.status, 200);
    assert_eq!(names.iter().filter(|n| app.store.full(n).is_file()).count(), 400);
}
