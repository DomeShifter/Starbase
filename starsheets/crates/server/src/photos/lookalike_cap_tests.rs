//! Card 390 slice 4a: the per-request filter of a KEPT Look-alikes answer leaves out a group
//! holding any file the person can no longer open, for any group size. A version's `files` in
//! the answer stops at 200, so the filter must not take its ids from that list alone: a copy past
//! the 200th that becomes unseen must still take its whole group off the page.

use super::http::get;
use super::lookalike_cache::{allowed_now, kept_page};
use super::lookalike_keep::owner;
use super::lookalike_v3_tests::{app_with, pairs, settle_marks};
use super::*;
use crate::Shared;
use serde_json::Value;
use std::collections::HashSet;

const LOOKS: &str = "/api/photos/lookalikes";
const COPIES: usize = 250;

fn user(app: &Shared, who: &str) -> Option<crate::auth::User> {
    let u = crate::auth::users(&app.store).into_iter().find(|u| u.username == who);
    assert!(u.is_some(), "no user {who}");
    u
}

/// Every file id the answer's groups list in a version's `files`.
fn listed(j: &Value) -> HashSet<String> {
    let arr = |v: &Value| v.as_array().cloned().unwrap_or_default();
    arr(&j["groups"])
        .iter()
        .flat_map(|g| arr(&g["photos"]))
        .flat_map(|p| arr(&p["version"]["files"]))
        .filter_map(|f| f["id"].as_str().map(str::to_string))
        .collect()
}

async fn body(r: axum::http::Response<axum::body::Body>) -> Value {
    serde_json::from_slice(&axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap()).unwrap()
}

/// Ben has a.jpg and 250 identical copies of a smaller re-save (one version of 250 files). His
/// kept answer is filtered by his set minus copy no. 230 or so (one the answer's `files` list
/// does not hold): the group is gone, with no id of that copy anywhere in the page.
#[tokio::test]
async fn a_kept_answer_hides_a_lost_copy_past_the_200th() {
    let mut f: Vec<(String, (u32, u32))> = vec![("ben/T/a.jpg".to_string(), (80, 60))];
    f.extend((0..COPIES).map(|i| (format!("ben/T/c{i:03}.jpg"), (72, 54))));
    let fr: Vec<(&str, (u32, u32))> = f.iter().map(|(p, d)| (p.as_str(), *d)).collect();
    let (app, th) = app_with("lk-cap200", &["ada", "ben"], &fr).await;
    pairs(&app, &th, &[("ben/T/a.jpg", "ben/T/c000.jpg", "saved")]);
    let svc = service(&app.store).unwrap();
    super::testkit::settle_async(&svc).await;
    let t = Instant::now();
    let j = loop {
        settle_marks(&app);
        while svc.lookalike_step() {}
        let j = get(&app, LOOKS, Some("ben"), &[]).await.json;
        let done = j["checking"]["done"] == j["checking"]["total"] && j["checking"]["waiting"] == 0;
        if done && !listed(&j).is_empty() {
            break j;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never grouped: {j}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    let ids: HashMap<String, String> = app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let copies: Vec<String> = (0..COPIES).map(|i| ids[&format!("ben/T/c{i:03}.jpg")].clone()).collect();
    let shown = listed(&j);
    // The scene: one version of 250 files, of which the answer lists 200.
    let big = j["groups"][0]["photos"].as_array().cloned().unwrap_or_default().into_iter().find(|p| p["version"]["files_total"] == COPIES);
    assert!(big.is_some(), "a version of {COPIES} files: {}", j["groups"][0]["photos"]);
    assert_eq!(copies.iter().filter(|c| shown.contains(*c)).count(), 200, "the answer lists 200 of the copies");
    let lost = copies.iter().find(|c| !shown.contains(*c)).cloned().unwrap();
    let me = owner(&app.store.root, "ben");
    let all = allowed_now(&app, user(&app, "ben")).await;
    assert!(all.contains(&lost) && copies.iter().all(|c| all.contains(c)), "control: every copy is in ben's set");
    // Positive control: the same kept answer under his whole set shows the group.
    let full = body(kept_page(&me, all.clone()).expect("an answer is kept for ben")).await;
    assert_eq!(full["total"], 1, "control: the group shows under the whole set: {}", full["total"]);
    assert!(!listed(&full).is_empty());
    let mut less = all;
    less.remove(&lost);
    let page = body(kept_page(&me, less).expect("an answer is kept for ben")).await;
    assert_eq!(page["total"], 0, "the group holding the lost copy is left out");
    assert!(page["groups"].as_array().is_some_and(Vec::is_empty), "no group on the page");
    assert!(!page.to_string().contains(&lost), "no id of the lost copy anywhere in the page");
}
