//! Card 319 S12 (tests only): four guards of the v3 Keep that had no test of their own, each with
//! a replace-style mutant in the PR notes. L1: a copy in read-only storage is refused with a 403
//! (nothing binned). L2: verify_v3's own "is it mine" check. A: the NOT_MINE answer itself (later
//! checks would still protect another person's copy, so the answer is asserted, not only the
//! file). D: a stale etag on the Keep path is a 409 and bins nothing.

use super::dups_keep_tests::indexed;
use super::dups_tests::app_of;
use super::http::{get, send};
use super::lookalike_keep::{self as lk, V3Env};
use super::lookalike_keep_moves_tests::{KEEP, binned, body, ids_of};
use super::lookalike_v3_tests::{app_with, group, pairs};
use super::*;
use crate::auth;
use serde_json::{Value, json};

fn there(app: &crate::Shared, path: &str) -> bool {
    app.store.full(path).is_file()
}

/// ada's four-file group (A best, B a re-save, C and D other versions), every pair known.
async fn four(what: &str, dir_b: &str) -> (crate::Shared, HashMap<String, String>) {
    let b = format!("{dir_b}/b.jpg");
    let f = [("ada/T/a.jpg", (80, 60)), (b.as_str(), (72, 54)), ("ada/T/c.jpg", (64, 48)), ("ada/T/d.jpg", (56, 42))];
    let (app, th) = app_with(what, &["ada"], &f).await;
    super::hold_index_lag(&app.store.root);
    let (a, c, d) = ("ada/T/a.jpg", "ada/T/c.jpg", "ada/T/d.jpg");
    pairs(&app, &th, &[(a, &b, "saved"), (a, c, "colours"), (a, d, "colours"), (&b, c, "colours"), (&b, d, "colours"), (c, d, "saved")]);
    let ids = ids_of(&app);
    (app, ids)
}

/// L1: the copy to bin sits in read-only storage. Control: the same Keep with that copy writable
/// bins it (so the 403 is the read-only answer, not a broken setup).
#[tokio::test]
async fn s12_l1_keep_refuses_a_copy_in_read_only_storage_with_403() {
    let ro = "ada/RO319L1";
    let (app, ids) = four("lk-s12-l1", ro).await;
    let b = format!("{ro}/b.jpg");
    let (g, _) = group(&app, "ada", "a.jpg").await;
    super::edits::set_read_only(ro);
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&ids[&b]], &[])).await;
    assert_eq!(r.status, 403, "{}", r.json);
    assert!(r.json["error"].as_str().unwrap_or("").contains("You can only view b.jpg"), "{}", r.json);
    assert!(there(&app, &b), "a refused Keep bins nothing");
    // Positive control: the same Keep on a writable copy (D) goes through.
    // A fresh page read (read-only storage changes who can receive details), as the app does.
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&ids["ada/T/d.jpg"]], &[])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![ids["ada/T/d.jpg"].clone()]), "{}", r.json);
}

/// L2: verify_v3 alone (no route, no later checks): a ticked file that is not mine is skipped
/// with NOT_MINE and is not in the bin list; my own ticked file is.
#[tokio::test]
async fn s12_l2_verify_v3_alone_skips_a_file_that_is_not_mine() {
    let (app, ids) = four("lk-s12-l2", "ada/T").await;
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let user = lk::owner(&app.store.root, "ada");
    let snap = lk::group_of(&user, g["stamp"].as_str().unwrap()).expect("the answer's group");
    let (b, d) = (ids["ada/T/b.jpg"].clone(), ids["ada/T/d.jpg"].clone());
    let find = |p: &str| snap.files.iter().find(|f| f.path == p).cloned();
    let now = |p: &str| find(p).map(|f| (f.size, f.mtime_ns));
    let side = |p: &str| find(p).and_then(|f| f.side);
    let marks = |_: &[&str]| Some(snap.marks.clone());
    let moment = |_: &str, _: &[&str]| false;
    let run = |mine: &dyn Fn(&str) -> bool| {
        let env = V3Env { now: &now, side: &side, mine, moment_pair: &moment, marks: &marks };
        lk::verify_v3(&user, &serde_json::from_str::<Value>(&body(&g, &[&b, &d], &[])).unwrap(), &env)
    };
    // Control: everything is mine, both go.
    let Ok(ok) = run(&|_| true) else { panic!("all mine: passes") };
    let mut got: Vec<&str> = ok.bin.iter().map(|f| f.id.as_str()).collect();
    got.sort();
    let mut want = vec![b.as_str(), d.as_str()];
    want.sort();
    assert_eq!(got, want, "control: both own copies are binned");
    // B is not mine: only D goes, B is skipped with the NOT_MINE words.
    let Ok(ok) = run(&|p| p != "ada/T/b.jpg") else { panic!("passes with b skipped") };
    assert_eq!(ok.bin.iter().map(|f| f.id.clone()).collect::<Vec<_>>(), vec![d.clone()], "a file that is not mine is not in the bin list");
    assert!(ok.skipped.contains(&json!({"id": b, "why": lk::NOT_MINE})), "{:?}", ok.skipped);
}

/// A: through the route, ada ticks Ben's copy and her own: the reply names Ben's copy with the
/// NOT_MINE words (the later checks would keep the file anyway, so the ANSWER is what is asserted).
#[tokio::test]
async fn s12_a_not_mine_answer_names_the_file_and_why() {
    let f = [("ben/starbase-mounts/T/a.jpg", (80, 60)), ("ada/M/b.jpg", (64, 48)), ("ada/M/c.jpg", (56, 42))];
    let (app, th) = app_with("lk-s12-a", &["ada", "ben"], &f).await;
    super::hold_index_lag(&app.store.root);
    pairs(
        &app,
        &th,
        &[
            ("ben/starbase-mounts/T/a.jpg", "ada/M/b.jpg", "saved"),
            ("ben/starbase-mounts/T/a.jpg", "ada/M/c.jpg", "saved"),
            ("ada/M/b.jpg", "ada/M/c.jpg", "saved"),
        ],
    );
    let ids = ids_of(&app);
    let (g, _) = group(&app, "ada", "b.jpg").await;
    let (ben, c) = (ids["ben/starbase-mounts/T/a.jpg"].clone(), ids["ada/M/c.jpg"].clone());
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&ben, &c], &[&ben])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![c]), "{}", r.json);
    assert!(
        r.json["skipped"].as_array().is_some_and(|s| s.contains(&json!({"id": ben, "why": lk::NOT_MINE}))),
        "Ben's copy is named with the NOT_MINE words: {}",
        r.json
    );
    assert!(there(&app, "ben/starbase-mounts/T/a.jpg"));
}

/// D: Keep on an Exact group with an etag the kept copy's sidecar no longer has is a 409 and bins
/// nothing. Control: the current etag (from the preview) goes through.
#[tokio::test]
async fn s12_d_a_stale_etag_gives_409_on_the_keep_path() {
    let root = tmp("lk-s12-d");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let pa = jpeg(&halves(60, 40));
    let files = ["ann/A/g.jpg", "ann/B/g.jpg"];
    for p in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), &pa).unwrap();
    }
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app = app_of(root.clone(), s);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann", Some("ann"), &[], "").await.status, 200);
    indexed(&app, &files).await;
    let (keep, other) = (&ids["ann/A/g.jpg"], &ids["ann/B/g.jpg"]);
    let pv = send(&app, "POST", "/api/photos/duplicates/preview", Some("ann"), &[], &json!({"keep": keep, "others": [other]}).to_string()).await;
    assert_eq!(pv.status, 200, "{}", pv.json);
    let etag = pv.json["etag"].as_str().expect("the preview gives the etag").to_string();
    let stale = send(
        &app,
        "POST",
        "/api/photos/duplicates/keep",
        Some("ann"),
        &[],
        &json!({"keep": keep, "others": [other], "exact": true, "etag": "not-the-current-etag"}).to_string(),
    )
    .await;
    assert_eq!(stale.status, 409, "{}", stale.json);
    assert!(root.join("ann/B/g.jpg").exists(), "a stale etag bins nothing");
    let _ = get(&app, "/api/photos/duplicates", Some("ann"), &[]).await;
    let ok = send(
        &app,
        "POST",
        "/api/photos/duplicates/keep",
        Some("ann"),
        &[],
        &json!({"keep": keep, "others": [other], "exact": true, "etag": etag}).to_string(),
    )
    .await;
    assert_eq!(ok.status, 200, "control: the current etag goes through: {}", ok.json);
    assert!(!root.join("ann/B/g.jpg").exists());
}
