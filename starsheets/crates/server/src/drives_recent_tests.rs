//! Card 303 slice 7: search, Recent, Starred, activity and notices cover shared drives, plus the
//! slice 6 review's lower findings on `move-preview` (a bounded list, shares of a folder above,
//! the source drive's members). All through the real router.

use serde_json::{Value, json};

use super::*;
use crate::tests::{Got, cookie_of, owned, post, send};

async fn account(app: &Shared, ip: &str, boss: &str, name: &str) -> String {
    let made = post(app, ip, "/api/users", boss, json!({"username": name, "name": name, "password": format!("{name}password1")})).await;
    assert_eq!(made.status, 200, "make {name}: {}", made.json);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": format!("{name}password1")})).await)
}

async fn get(app: &Shared, ip: &str, uri: &str, who: &str) -> Got {
    send(app, ip, "GET", uri, who, &[], vec![]).await
}

fn enc(s: &str) -> String {
    s.replace('%', "%25").replace('+', "%2B").replace('/', "%2F").replace(' ', "%20").replace('\n', "%0A")
}

async fn upload(app: &Shared, ip: &str, who: &str, folder: &str, name: &str, body: &[u8]) -> String {
    let up = send(app, ip, "POST", &format!("/api/files?name={name}&as_is=1&folder={}", enc(folder)), who, &[], body.to_vec()).await;
    assert_eq!(up.status, 201, "upload {name}: {}", up.json);
    up.json["id"].as_str().unwrap().to_string()
}

async fn create(app: &Shared, ip: &str, who: &str, name: &str) -> String {
    let r = post(app, ip, "/api/drives", who, json!({"name": name})).await;
    assert_eq!(r.status, 200, "create {name}: {}", r.json);
    r.json["id"].as_str().unwrap().to_string()
}

async fn set(app: &Shared, ip: &str, id: &str, who: &str, members: Value) {
    let version = get(app, ip, &format!("/api/drives/{id}"), who).await.json["version"].clone();
    let body = serde_json::to_vec(&json!({"members": members, "version": version})).unwrap();
    let put = send(app, ip, "PUT", &format!("/api/drives/{id}/members"), who, &[], body).await;
    assert_eq!(put.status, 200, "members: {}", put.json);
}

async fn preview(app: &Shared, ip: &str, who: &str, drive: &str, from: &[&str]) -> Got {
    get(app, ip, &format!("/api/drives/{drive}/move-preview?from={}", enc(&from.join("\n"))), who).await
}

/// The file's row in this person's full list (where Recent and Starred come from), if any.
async fn row(app: &Shared, ip: &str, who: &str, fid: &str) -> Option<Value> {
    let all = get(app, ip, "/api/files", who).await;
    all.json["files"].as_array().into_iter().flatten().find(|f| f["id"] == fid).cloned()
}

/// ann (Manager) and bob (Editor) in "ZZDRIVE"; dan in nothing. bob opened and starred the file.
async fn team() -> (Shared, String, String, String, String, String, String) {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let dan = account(&app, &ip, &boss, "dan").await;
    let id = create(&app, &ip, &ann, "ZZDRIVE").await;
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "editor"]])).await;
    let fid = upload(&app, &ip, &ann, &format!("+{id}"), "Zebrafile.csv", b"quokka,1\n").await;
    assert_eq!(get(&app, &ip, &format!("/api/files/{fid}"), &bob).await.status, 200, "bob opens it");
    assert_eq!(post(&app, &ip, &format!("/api/files/{fid}/star"), &bob, json!({"on": true})).await.status, 200, "bob stars it");
    (app, ip, ann, bob, dan, id, fid)
}

fn hits(g: &Got) -> usize {
    g.json["hits"].as_array().map_or(usize::MAX, Vec::len)
}

fn leaks(g: &Got, id: &str) -> bool {
    let text = format!("{}{}", g.json, String::from_utf8_lossy(&g.bytes));
    text.contains("ZZDRIVE") || text.contains("Zebrafile") || text.contains(id)
}

// T15: a non-member finds nothing of a drive by search, Recent, Starred or activity.
#[tokio::test]
async fn a_non_member_finds_nothing_by_search_recent_or_activity() {
    let (app, ip, _ann, bob, dan, id, fid) = team().await;
    let r = row(&app, &ip, &bob, &fid).await.expect("bob's Recent has it");
    assert!(r["opened"].is_i64() && r["starred"] == true, "bob's row: {r}");
    assert_eq!(hits(&get(&app, &ip, "/api/content-search?q=quokka", &bob).await), 1, "the search works for a member");

    assert_eq!(hits(&get(&app, &ip, "/api/content-search?q=quokka", &dan).await), 0, "dan's search");
    assert!(row(&app, &ip, &dan, &fid).await.is_none(), "dan's list");
    for uri in [format!("/api/files/{fid}/activity"), format!("/api/files/{fid}"), format!("/api/files/{fid}/place")] {
        let g = get(&app, &ip, &uri, &dan).await;
        assert_ne!(g.status, 200, "{uri}");
        assert!(!leaks(&g, &id), "{uri}: {}", g.json);
    }
    // Opening or starring by id as an outsider writes no row either.
    assert_ne!(post(&app, &ip, &format!("/api/files/{fid}/star"), &dan, json!({"on": true})).await.status, 200);
    let drives = get(&app, &ip, "/api/drives", &dan).await;
    assert!(!leaks(&drives, &id), "dan's drives list and notices: {}", drives.json);
}

// T15: a removed member's Recent and Starred rows, search hits and activity go at once.
#[tokio::test]
async fn a_removed_members_recent_and_starred_rows_are_gone() {
    let (app, ip, ann, bob, _dan, id, fid) = team().await;
    set(&app, &ip, &id, &ann, json!([["ann", "manager"]])).await;
    assert!(row(&app, &ip, &bob, &fid).await.is_none(), "bob's Recent/Starred row is gone");
    assert_eq!(hits(&get(&app, &ip, "/api/content-search?q=quokka", &bob).await), 0, "bob's search");
    let g = get(&app, &ip, &format!("/api/files/{fid}/activity"), &bob).await;
    assert_ne!(g.status, 200, "bob's activity");
    assert!(!leaks(&g, &id), "{}", g.json);
}

// Spec "You were added": a Manager adding someone tells them (in their drives list); the
// notice names only a drive they are still in.
#[tokio::test]
async fn an_added_member_is_told_and_the_notice_goes_with_them() {
    let (app, ip, ann, bob, dan, id, _fid) = team().await;
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "editor"], ["dan", "viewer"]])).await;
    let told = get(&app, &ip, "/api/drives", &dan).await.json["notices"].clone();
    assert_eq!(told.as_array().map(Vec::len), Some(1), "{told}");
    assert_eq!(
        (told[0]["kind"].as_str(), told[0]["drive"].as_str(), told[0]["name"].as_str(), told[0]["by"].as_str()),
        (Some("added"), Some(id.as_str()), Some("ZZDRIVE"), Some("ann"))
    );
    assert_eq!(get(&app, &ip, "/api/drives", &ann).await.json["notices"], json!([]), "the Manager isn't told about themself");
    assert_eq!(get(&app, &ip, "/api/drives", &bob).await.json["notices"].as_array().map(Vec::len), Some(1), "bob was told when added");
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "editor"]])).await;
    let after = get(&app, &ip, "/api/drives", &dan).await;
    assert!(!leaks(&after, &id), "a removed member's notice names nothing: {}", after.json);
}

async fn dismiss(app: &Shared, ip: &str, who: &str, drive: &str) -> u16 {
    let body = serde_json::to_vec(&json!({"drive": drive})).unwrap();
    send(app, ip, "DELETE", "/api/drives/notices", who, &[], body).await.status
}

fn told_drives(g: &Got) -> Vec<String> {
    g.json["notices"].as_array().unwrap().iter().filter_map(|n| n["drive"].as_str().map(str::to_string)).collect()
}

// S7b review: Dismiss clears the one notice that was shown, by its drive id.
#[tokio::test]
async fn dismiss_clears_that_one_notice_on_the_server() {
    let (app, ip, ann, _bob, dan, id, _fid) = team().await;
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "editor"], ["dan", "viewer"]])).await;
    assert_eq!(told_drives(&get(&app, &ip, "/api/drives", &dan).await), vec![id.clone()]);
    assert_eq!(dismiss(&app, &ip, &dan, &id).await, 200);
    assert!(told_drives(&get(&app, &ip, "/api/drives", &dan).await).is_empty(), "cleared");
}

// S7b review: a second notice survives the first one's Open/Dismiss and is shown next.
#[tokio::test]
async fn a_second_notice_survives_the_first_ones_dismiss() {
    let (app, ip, ann, _bob, dan, id, _fid) = team().await;
    let two = create(&app, &ip, &ann, "ZZTWO").await;
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "editor"], ["dan", "viewer"]])).await;
    set(&app, &ip, &two, &ann, json!([["ann", "manager"], ["dan", "viewer"]])).await;
    let mut before = told_drives(&get(&app, &ip, "/api/drives", &dan).await);
    before.sort();
    let mut both = vec![id.clone(), two.clone()];
    both.sort();
    assert_eq!(before, both);
    assert_eq!(dismiss(&app, &ip, &dan, &id).await, 200);
    assert_eq!(told_drives(&get(&app, &ip, "/api/drives", &dan).await), vec![two.clone()], "the other one is still waiting");
}

// S6 review: the preview asks about a bounded number of paths.
#[tokio::test]
async fn a_preview_of_too_many_paths_is_refused() {
    let (app, ip, ann, _bob, _dan, id, _fid) = team().await;
    upload(&app, &ip, &ann, "ann", "Mine.csv", b"a\n").await;
    let max = crate::drives::MAX_PREVIEW_PATHS;
    let ok = vec!["ann/Mine.csv"; max];
    assert_eq!(preview(&app, &ip, &ann, &id, &ok).await.status, 200, "the limit itself is fine");
    let over = vec!["ann/Mine.csv"; max + 1];
    let r = preview(&app, &ip, &ann, &id, &over).await;
    assert_eq!(r.status, 400, "{}", r.json);
}

// S6 review: someone who sees a file only through a share of the folder above it loses it when
// the file moves into a drive; the preview names them (and the real move does take it away).
#[tokio::test]
async fn a_preview_names_who_sees_it_through_a_folder_above() {
    let (app, ip, ann, _bob, dan, id, _fid) = team().await;
    assert_eq!(send(&app, &ip, "POST", "/api/folders?path=ann&name=Box", &ann, &[], vec![]).await.status / 100, 2);
    let f = upload(&app, &ip, &ann, "ann/Box", "Plan.csv", b"a\n").await;
    assert_eq!(post(&app, &ip, "/api/folders/sharing?path=ann%2FBox", &ann, json!({"people": {"dan": "view", "bob": "view"}})).await.status, 200);
    assert_eq!(get(&app, &ip, &format!("/api/files/{f}"), &dan).await.status, 200, "dan sees it before");
    let r = preview(&app, &ip, &ann, &id, &["ann/Box/Plan.csv"]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let people: Vec<&str> = r.json["loses"].as_array().unwrap().iter().filter_map(|l| l["person"].as_str()).collect();
    assert_eq!(people, ["dan"], "bob is a member and keeps it: {}", r.json);
    assert_eq!(r.json["loses"][0]["via"], json!("ann/Box"));
    assert_eq!(r.json["loses"][0]["path"], json!("ann/Box/Plan.csv"));
    let m = send(&app, &ip, "POST", &format!("/api/files/{f}/move?folder=%2B{id}"), &ann, &[], vec![]).await;
    assert_eq!(m.status / 100, 2, "{}", m.json);
    assert_ne!(get(&app, &ip, &format!("/api/files/{f}"), &dan).await.status, 200, "dan lost it, as the preview said");
}

// S6 review: drive to drive, the source drive's members who aren't in the target lose it; the
// preview names them (never the mover) and an unreadable source drive gives no preview at all.
#[tokio::test]
async fn a_drive_to_drive_preview_names_the_source_drives_members() {
    let (app, ip, ann, bob, _dan, id, fid) = team().await;
    let other = create(&app, &ip, &ann, "Other").await;
    set(&app, &ip, &other, &ann, json!([["ann", "manager"], ["dan", "editor"]])).await;
    let from = format!("+{id}/Zebrafile.csv");
    let r = preview(&app, &ip, &ann, &other, &[&from]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let people: Vec<&str> = r.json["loses"].as_array().unwrap().iter().filter_map(|l| l["person"].as_str()).collect();
    assert_eq!(people, ["bob"], "{}", r.json);
    assert_eq!(r.json["loses"][0]["drive"], json!(true));
    let m = send(&app, &ip, "POST", &format!("/api/files/{fid}/move?folder=%2B{other}"), &ann, &[], vec![]).await;
    assert_eq!(m.status / 100, 2, "{}", m.json);
    assert_ne!(get(&app, &ip, &format!("/api/files/{fid}"), &bob).await.status, 200, "bob lost it, as the preview said");
    // An unreadable source drive record: no preview (fail closed).
    let back = format!("+{other}/Zebrafile.csv");
    let third = create(&app, &ip, &ann, "Third").await;
    std::fs::write(app.store.full(&format!("+{other}/.drive.json")), b"{broken").unwrap();
    assert_ne!(preview(&app, &ip, &ann, &third, &[&back]).await.status, 200, "an unreadable source drive is never guessed");
}
