//! Shared drives, slice 7b-B part B1a (card 303): the drive Activity feed is written once per
//! action, through the real router, only for actions that succeeded and only for the drive they
//! touched; it goes with the drive. No edits are ever recorded (James 10 Dec).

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

async fn create(app: &Shared, ip: &str, who: &str, name: &str) -> String {
    let r = post(app, ip, "/api/drives", who, json!({"name": name})).await;
    assert_eq!(r.status, 200, "create {name}: {}", r.json);
    r.json["id"].as_str().unwrap().to_string()
}

async fn set(app: &Shared, ip: &str, id: &str, who: &str, members: Value) -> u16 {
    let version = get(app, ip, &format!("/api/drives/{id}"), who).await.json["version"].clone();
    let body = serde_json::to_vec(&json!({"members": members, "version": version})).unwrap();
    send(app, ip, "PUT", &format!("/api/drives/{id}/members"), who, &[], body).await.status
}

async fn upload(app: &Shared, ip: &str, who: &str, folder: &str, name: &str) -> String {
    let up = send(app, ip, "POST", &format!("/api/files?name={name}&as_is=1&folder={}", enc(folder)), who, &[], b"a,b\n".to_vec()).await;
    assert_eq!(up.status, 201, "upload {name} to {folder}: {}", up.json);
    up.json["id"].as_str().unwrap().to_string()
}

fn enc(s: &str) -> String {
    s.replace('%', "%25").replace('+', "%2B").replace('/', "%2F").replace(' ', "%20")
}

/// The feed as (kind, by, who, role, item, count, item2) without times.
fn feed(app: &Shared, id: &str) -> Vec<String> {
    drive_activity::read(&app.store, id)
        .iter()
        .map(|l| {
            let f = |k: &str| l[k].as_str().map(str::to_string).or_else(|| l[k].as_u64().map(|n| n.to_string())).unwrap_or_default();
            [f("kind"), f("by"), f("who"), f("role"), f("item"), f("count"), f("item2"), f("reason")].join("|").trim_end_matches('|').to_string()
        })
        .collect()
}

async fn wait_job(app: &Shared, ip: &str, who: &str, started: &Got) -> Value {
    let job = started.json["job"].as_str().unwrap_or_else(|| panic!("a job: {}", started.json)).to_string();
    let mut status = Value::Null;
    for _ in 0..300 {
        status = get(app, ip, &format!("/api/files/batch/{job}"), who).await.json;
        if status["state"] != json!("running") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    status
}

#[tokio::test]
async fn each_membership_change_is_one_line_and_a_refused_one_none() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    account(&app, &ip, &boss, "cy").await;
    account(&app, &ip, &boss, "dan").await;
    let id = create(&app, &ip, &ann, "Team").await;
    assert_eq!(feed(&app, &id), vec!["created|ann"]);
    assert_eq!(set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "editor"], ["cy", "viewer"], ["dan", "viewer"]])).await, 200);
    assert_eq!(set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "viewer"], ["dan", "viewer"]])).await, 200);
    // Refused (an Editor/Viewer can't change members): nothing written.
    assert_eq!(set(&app, &ip, &id, &bob, json!([["bob", "manager"]])).await, 403);
    assert_eq!(post(&app, &ip, &format!("/api/drives/{id}/leave"), &bob, json!({})).await.status, 200);
    assert_eq!(send(&app, &ip, "DELETE", "/api/users?username=dan", &boss, &[], vec![]).await.status, 200);
    assert_eq!(
        feed(&app, &id),
        vec![
            "created|ann",
            "added|ann|bob|editor",
            "added|ann|cy|viewer",
            "added|ann|dan|viewer",
            "role|ann|bob|viewer",
            "removed|ann|cy",
            "left|bob",
            "left|dan||||||account",
        ]
    );
    // "Ada added you" lines carry the newcomer's own join time, so a from-your-join filter keeps them.
    let lines = drive_activity::read(&app.store, &id);
    let rec: Value = serde_json::from_slice(&std::fs::read(app.store.full(&format!("+{id}/.drive.json"))).unwrap()).unwrap();
    let since = |u: &str| rec["members"].as_array().unwrap().iter().find(|m| m["u"] == u).map(|m| m["since"].as_i64().unwrap());
    assert_eq!(lines[0]["at_ms"].as_i64(), since("ann"), "created at the maker's since");
    let ns: Vec<u64> = lines.iter().map(|l| l["n"].as_u64().unwrap()).collect();
    assert_eq!(ns, (1..=8).collect::<Vec<u64>>(), "a counter per line");
}

#[tokio::test]
async fn file_actions_are_one_line_each_and_nothing_outside_the_drive() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let id = create(&app, &ip, &ann, "Team").await;
    assert_eq!(set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "viewer"]])).await, 200);
    let other = create(&app, &ip, &ann, "Other").await;
    let base = feed(&app, &id).len();
    let fid = upload(&app, &ip, &ann, "ann", "Plan.csv").await;
    // Outside any drive: a rename writes to no feed.
    assert_eq!(send(&app, &ip, "POST", &format!("/api/files/{fid}/rename?name=Plan2.csv"), &ann, &[], vec![]).await.status, 200);
    assert_eq!(feed(&app, &id).len(), base, "nothing for a file outside the drive");
    // A refused move (a Viewer moves nothing in): nothing.
    let bobs = upload(&app, &ip, &bob, "bob", "Bob.csv").await;
    let r = send(&app, &ip, "POST", &format!("/api/files/{bobs}/move?folder=%2B{id}"), &bob, &[], vec![]).await;
    assert_ne!(r.status, 200, "a Viewer's move in is refused");
    assert_eq!(feed(&app, &id).len(), base, "nothing for a refused move");
    let mv = |f: String, to: String| {
        let (app, ip, ann) = (app.clone(), ip.clone(), ann.clone());
        async move { send(&app, &ip, "POST", &format!("/api/files/{f}/move?folder={}", enc(&to)), &ann, &[], vec![]).await.status }
    };
    assert_eq!(mv(fid.clone(), format!("+{id}")).await, 200);
    assert_eq!(send(&app, &ip, "POST", &format!("/api/files/{fid}/rename?name=Budget.csv"), &ann, &[], vec![]).await.status, 200);
    assert_eq!(send(&app, &ip, "POST", &format!("/api/folders?path=%2B{id}&name=Box"), &ann, &[], vec![]).await.status / 100, 2);
    assert_eq!(send(&app, &ip, "POST", &format!("/api/folders/rename?path=%2B{id}%2FBox&name=Crate"), &ann, &[], vec![]).await.status, 200);
    // Inside one drive: no line.
    assert_eq!(mv(fid.clone(), format!("+{id}/Crate")).await, 200);
    assert_eq!(mv(fid.clone(), format!("+{id}")).await, 200);
    // Drive to drive: out on one, in on the other.
    assert_eq!(mv(fid.clone(), format!("+{other}")).await, 200);
    assert_eq!(mv(fid.clone(), format!("+{id}")).await, 200);
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/files/{fid}"), &ann, &[], vec![]).await.status, 200);
    let r = post(&app, &ip, &format!("/api/bin/restore?drive={id}&name=Budget.csv"), &ann, json!({})).await;
    assert_eq!(r.status, 200, "restore: {}", r.json);
    assert_eq!(mv(fid.clone(), "ann".into()).await, 200, "the Manager moves it out to her files");
    assert_eq!(
        feed(&app, &id)[base..].to_vec(),
        vec![
            "moved_in|ann|||Plan2.csv",
            "renamed|ann|||Plan2.csv||Budget.csv",
            "renamed|ann|||Box||Crate",
            "moved_out|ann|||Budget.csv",
            "moved_in|ann|||Budget.csv",
            "binned|ann|||Budget.csv",
            "restored|ann|||Budget.csv",
            "moved_out|ann|||Budget.csv",
        ]
    );
    assert_eq!(feed(&app, &other)[1..].to_vec(), vec!["moved_in|ann|||Budget.csv", "moved_out|ann|||Budget.csv"]);
    let text = std::fs::read_to_string(app.store.meta().join("drive-activity").join(format!("{id}.jsonl"))).unwrap();
    assert!(!text.contains('/') && !text.contains("Other"), "no path and no other drive's name: {text}");
}

#[tokio::test]
async fn a_batch_is_one_line_per_drive() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let id = create(&app, &ip, &ann, "Team").await;
    let mut ids = Vec::new();
    for n in ["A.csv", "B.csv", "C.csv"] {
        ids.push(upload(&app, &ip, &ann, "ann", n).await);
    }
    let base = feed(&app, &id).len();
    let items: Vec<Value> = ids.iter().map(|f| json!({"id": f, "folder": format!("+{id}")})).collect();
    let started = post(&app, &ip, "/api/files/batch", &ann, json!({"op": "move", "items": items})).await;
    let st = wait_job(&app, &ip, &ann, &started).await;
    assert_eq!(st["state"], "done", "{st}");
    let started = post(&app, &ip, "/api/files/batch", &ann, json!({"op": "bin", "ids": ids})).await;
    let st = wait_job(&app, &ip, &ann, &started).await;
    assert_eq!(st["state"], "done", "{st}");
    let r = post(&app, &ip, &format!("/api/bin/batch?drive={id}"), &ann, json!({"op": "restore", "names": ["A.csv", "B.csv", "C.csv"]})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(r.json["results"].as_array().unwrap().iter().all(|x| x["ok"] == json!(true)), "{}", r.json);
    assert_eq!(feed(&app, &id)[base..].to_vec(), vec!["moved_in|ann|||A.csv|3", "binned|ann|||A.csv|3", "restored|ann|||A.csv|3"],);
    // The restore-many job (card 189 slice 3): one line for its chunk too.
    let started = post(&app, &ip, "/api/files/batch", &ann, json!({"op": "bin", "ids": ids})).await;
    wait_job(&app, &ip, &ann, &started).await;
    let items: Vec<(String, String)> = ["A.csv", "B.csv"].iter().map(|n| (n.to_string(), format!("+{id}/{n}"))).collect();
    let job = app.store.create_restore("ann", &format!("+{id}"), &items).unwrap();
    while app.store.batch_step(&job).unwrap() {}
    assert_eq!(feed(&app, &id).last().map(String::as_str), Some("restored|ann|||A.csv|2"));
}

#[tokio::test]
async fn the_feed_goes_with_the_drive_and_orphans_are_purged() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let id = create(&app, &ip, &ann, "Team").await;
    let cut = create(&app, &ip, &ann, "Cut").await;
    let dir = app.store.meta().join("drive-activity");
    assert!(dir.join(format!("{id}.jsonl")).is_file() && dir.join(format!("{cut}.jsonl")).is_file());
    let del = |d: String| {
        let (app, ip, ann) = (app.clone(), ip.clone(), ann.clone());
        async move {
            send(&app, &ip, "DELETE", &format!("/api/drives/{d}"), &ann, &[], serde_json::to_vec(&json!({"confirm": "delete"})).unwrap()).await.status
        }
    };
    assert_eq!(del(id.clone()).await, 200);
    assert!(!dir.join(format!("{id}.jsonl")).exists(), "gone with its drive");
    // A crash between the rename and finish_deletes: the next run finishes it.
    drives::CRASH_AFTER_RENAME.lock().unwrap().insert(app.store.root.clone());
    del(cut.clone()).await;
    drives::CRASH_AFTER_RENAME.lock().unwrap().remove(&app.store.root);
    assert!(dir.join(format!("{cut}.jsonl")).is_file(), "the crash left it");
    // An orphan (no drive, no tombstone) goes; a stray name is left alone.
    std::fs::write(dir.join("abcdef12.jsonl"), "{}\n").unwrap();
    std::fs::write(dir.join("notes.txt"), "x").unwrap();
    drives::finish_deletes(&app.store);
    assert!(!dir.join(format!("{cut}.jsonl")).exists(), "finished after the crash");
    assert!(!dir.join("abcdef12.jsonl").exists(), "the orphan went");
    assert!(dir.join("notes.txt").exists());
}

#[test]
fn the_feed_keeps_500_lines_and_a_year_and_cuts_names_on_a_character() {
    let root = crate::testapp::temp_folder("drive-activity");
    std::fs::create_dir_all(&root).unwrap();
    let store = Store { root, keep: 3, spaces: true };
    let id = "abc123";
    let now = drives::now_ms();
    drive_activity::note_at(&store, id, now - drive_activity::MAX_AGE_MS - 1, json!({"by": "old", "kind": "left"}));
    for _ in 0..510 {
        drive_activity::note_at(&store, id, now, json!({"by": "ann", "kind": "left"}));
    }
    let all = drive_activity::read(&store, id);
    assert_eq!(all.len(), 500);
    assert!(all.iter().all(|l| l["by"] == "ann"), "the year-old line went");
    assert_eq!(all.last().unwrap()["n"], 511);
    let long: String = "é".repeat(130) + "\u{202E}";
    assert_eq!(drive_activity::clean_item(&format!("\u{200B}{long}")).chars().count(), 120);
    assert_eq!(drive_activity::clean_item("a\u{202E}b\u{2066}c"), "abc");
}

#[test]
fn a_wrong_clock_never_empties_the_feed_and_a_stray_tmp_goes() {
    let root = crate::testapp::temp_folder("drive-activity");
    std::fs::create_dir_all(&root).unwrap();
    let store = Store { root, keep: 3, spaces: true };
    let id = "abc124";
    let now = drives::now_ms();
    for _ in 0..3 {
        drive_activity::note_at(&store, id, now, json!({"by": "ann", "kind": "left"}));
    }
    // One write while the clock is two years ahead: the real lines stay.
    drive_activity::note_at(&store, id, now + 2 * drive_activity::MAX_AGE_MS, json!({"by": "future", "kind": "left"}));
    assert_eq!(drive_activity::read(&store, id).len(), 4, "a wrong-forward clock removed lines");
    // The next write with the right clock keeps them too (age is measured from the older of the two).
    drive_activity::note_at(&store, id, now, json!({"by": "ann", "kind": "left"}));
    assert_eq!(drive_activity::read(&store, id).len(), 5);
    // A stray tmp from a crash goes with the feed, and an orphan tmp goes in the purge.
    let dir = store.meta().join("drive-activity");
    std::fs::write(dir.join(format!("{id}.jsonl.tmp")), "{}\n").unwrap();
    std::fs::write(dir.join("abc125.jsonl.tmp"), "{}\n").unwrap();
    assert_eq!(drive_activity::purge_orphans(&store, &|_| false), 3, "the orphan feed and both tmps");
    drive_activity::note_at(&store, "abc126", now, json!({"by": "ann", "kind": "left"}));
    std::fs::write(dir.join("abc126.jsonl.tmp"), "{}\n").unwrap();
    drive_activity::remove(&store, "abc126");
    assert!(!dir.join("abc126.jsonl").exists() && !dir.join("abc126.jsonl.tmp").exists());
}

#[tokio::test]
async fn folder_moves_folder_bin_failed_moves_and_concurrent_members() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let cy = account(&app, &ip, &boss, "cy").await;
    let id = create(&app, &ip, &ann, "Team").await;
    assert_eq!(set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "editor"], ["cy", "editor"]])).await, 200);
    let base = feed(&app, &id).len();
    // A single folder moved in, then out.
    assert_eq!(send(&app, &ip, "POST", "/api/folders?path=ann&name=Box", &ann, &[], vec![]).await.status / 100, 2);
    let m = send(&app, &ip, "POST", &format!("/api/folders/move?path=ann%2FBox&to=%2B{id}"), &ann, &[], vec![]).await;
    assert_eq!(m.status, 200, "{}", m.json);
    // A move that fails after the permission check (into itself) records nothing.
    let n = feed(&app, &id).len();
    assert_eq!(
        send(&app, &ip, "POST", "/api/folders?path=%2B{id}%2FBox&name=Sub".replace("{id}", &id).as_str(), &ann, &[], vec![]).await.status / 100,
        2
    );
    let n = n.max(feed(&app, &id).len());
    let bad = send(&app, &ip, "POST", &format!("/api/folders/move?path=%2B{id}%2FBox&to=%2B{id}%2FBox%2FSub"), &ann, &[], vec![]).await;
    assert_ne!(bad.status, 200, "a folder can't go into itself");
    assert_eq!(feed(&app, &id).len(), n, "a move that failed after its permission check wrote a line");
    let out = send(&app, &ip, "POST", &format!("/api/folders/move?path=%2B{id}%2FBox&to=ann"), &ann, &[], vec![]).await;
    assert_eq!(out.status, 200, "{}", out.json);
    // A folder binned inside the drive.
    assert_eq!(send(&app, &ip, "POST", &format!("/api/folders?path=%2B{id}&name=Old"), &ann, &[], vec![]).await.status / 100, 2);
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/folders?path=%2B{id}%2FOld"), &ann, &[], vec![]).await.status, 200);
    assert_eq!(feed(&app, &id)[base..].to_vec(), vec!["moved_in|ann|||Box", "moved_out|ann|||Box", "binned|ann|||Old"]);
    // Two members leaving at the same moment: both lines stay, with different counters.
    let uri = format!("/api/drives/{id}/leave");
    let (a, b) = tokio::join!(post(&app, &ip, &uri, &bob, json!({})), post(&app, &ip, &uri, &cy, json!({})));
    assert_eq!((a.status, b.status), (200, 200));
    let lines = drive_activity::read(&app.store, &id);
    let left: Vec<&str> = lines.iter().filter(|l| l["kind"] == "left").filter_map(|l| l["by"].as_str()).collect();
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(left.contains(&"bob") && left.contains(&"cy"));
    let mut ns: Vec<u64> = lines.iter().map(|l| l["n"].as_u64().unwrap()).collect();
    ns.dedup();
    assert_eq!(ns.len(), lines.len(), "a counter per line");
}

// ---- Part B1b: `GET api/drives/<id>/activity` (members only, from my join on, paged).

async fn named(app: &Shared, ip: &str, boss: &str, user: &str, name: &str) -> String {
    let made = post(app, ip, "/api/users", boss, json!({"username": user, "name": name, "password": format!("{user}password1")})).await;
    assert_eq!(made.status, 200, "make {user}: {}", made.json);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": user, "password": format!("{user}password1")})).await)
}

/// A team drive: Ann (Manager) made it, then (a few ms later) added Bob as Viewer and Cy as Editor.
async fn team() -> (Shared, String, String, String, String, String, String) {
    let (app, ip, boss) = owned().await;
    let ann = named(&app, &ip, &boss, "ann", "Ann Smith").await;
    let bob = named(&app, &ip, &boss, "bob", "Bob Jones").await;
    let cy = named(&app, &ip, &boss, "cy", "Cy Day").await;
    let id = create(&app, &ip, &ann, "Team").await;
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    assert_eq!(set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "viewer"], ["cy", "editor"]])).await, 200);
    (app, ip, boss, ann, bob, cy, id)
}

fn kinds(reply: &Value) -> Vec<String> {
    reply["activity"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| format!("{}|{}|{}", l["kind"].as_str().unwrap(), l["name"].as_str().unwrap(), l["who_name"].as_str().unwrap_or("")))
        .collect()
}

#[tokio::test]
async fn a_viewer_reads_the_activity_newest_first_with_display_names() {
    let (app, ip, _boss, ann, bob, _cy, id) = team().await;
    let r = get(&app, &ip, &format!("/api/drives/{id}/activity"), &bob).await;
    assert_eq!(r.status, 200, "a Viewer reads it: {}", r.json);
    assert_eq!(kinds(&r.json), vec!["added|Ann Smith|Cy Day", "added|Ann Smith|Bob Jones"]);
    assert_eq!(r.json["activity"][0]["by"], json!("ann"));
    assert_eq!(r.json["activity"][0]["role"], json!("editor"));
    assert_eq!(r.json["more"], json!(false));
    let mine = get(&app, &ip, &format!("/api/drives/{id}/activity"), &ann).await;
    assert_eq!(mine.status, 200);
    assert_eq!(kinds(&mine.json).last().map(String::as_str), Some("created|Ann Smith|"), "the maker sees the drive made");
}

#[tokio::test]
async fn non_members_removed_members_and_the_owner_get_the_drive_404() {
    let (app, ip, boss, ann, _bob, cy, id) = team().await;
    let dan = named(&app, &ip, &boss, "dan", "Dan").await;
    let unknown = get(&app, &ip, "/api/drives/abcdef0123/activity", &dan).await;
    assert_eq!(unknown.status, 404);
    for (who, what) in [(&dan, "a non-member"), (&boss, "the server owner who isn't a member")] {
        let r = get(&app, &ip, &format!("/api/drives/{id}/activity"), who).await;
        assert_eq!((r.status, &r.bytes), (404, &unknown.bytes), "{what} gets the unknown drive's answer");
    }
    assert_eq!(get(&app, &ip, &format!("/api/drives/{id}/activity"), &cy).await.status, 200, "a member reads it");
    assert_eq!(set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "viewer"]])).await, 200);
    let r = get(&app, &ip, &format!("/api/drives/{id}/activity"), &cy).await;
    assert_eq!((r.status, &r.bytes), (404, &unknown.bytes), "a removed member gets the unknown drive's answer");
}

#[tokio::test]
async fn history_starts_at_my_own_join() {
    let (app, ip, _boss, ann, bob, _cy, id) = team().await;
    // Before Bob joined: a line he must never see, however it got there.
    let rec: Value = serde_json::from_slice(&std::fs::read(app.store.full(&format!("+{id}/.drive.json"))).unwrap()).unwrap();
    let since = rec["members"].as_array().unwrap().iter().find(|m| m["u"] == "bob").unwrap()["since"].as_i64().unwrap();
    drive_activity::note_at(&app.store, &id, since - 1, json!({"by": "ann", "kind": "renamed", "item": "Old.csv", "item2": "Secret.csv"}));
    let r = get(&app, &ip, &format!("/api/drives/{id}/activity"), &bob).await;
    assert_eq!(kinds(&r.json), vec!["added|Ann Smith|Cy Day", "added|Ann Smith|Bob Jones"], "nothing from before Bob joined");
    assert!(!String::from_utf8_lossy(&r.bytes).contains("Secret"));
    let older = get(&app, &ip, &format!("/api/drives/{id}/activity?before=1000"), &bob).await;
    assert_eq!(older.status, 200);
    assert_eq!(older.json["more"], json!(false), "`before` never hints at lines from before the join");
    assert!(!String::from_utf8_lossy(&older.bytes).contains("Secret"));
    let all = get(&app, &ip, &format!("/api/drives/{id}/activity"), &ann).await;
    assert_eq!(all.json["activity"].as_array().unwrap().len(), 4, "Ann joined first and sees all four");
}

#[tokio::test]
async fn the_activity_comes_in_pages_of_50_by_line_number() {
    let (app, ip, _boss, ann, _bob, _cy, id) = team().await;
    // 60 lines in one millisecond: pages go by `n`, never by time.
    let now = drives::now_ms();
    for _ in 0..60 {
        drive_activity::note_at(&app.store, &id, now, json!({"by": "ann", "kind": "binned", "item": "Plan.csv"}));
    }
    let first = get(&app, &ip, &format!("/api/drives/{id}/activity"), &ann).await;
    let ns = |r: &Got| r.json["activity"].as_array().unwrap().iter().map(|l| l["n"].as_u64().unwrap()).collect::<Vec<u64>>();
    assert_eq!(ns(&first), (14..=63).rev().collect::<Vec<u64>>(), "the newest 50");
    assert_eq!(first.json["more"], json!(true));
    let next = get(&app, &ip, &format!("/api/drives/{id}/activity?before=14"), &ann).await;
    assert_eq!(ns(&next), (1..=13).rev().collect::<Vec<u64>>(), "the rest, none twice");
    assert_eq!(next.json["more"], json!(false));
    assert_eq!(get(&app, &ip, &format!("/api/drives/{id}/activity?before=x"), &ann).await.status, 400, "a bad place is refused");
}

#[tokio::test]
async fn no_path_and_no_former_members_display_name() {
    let (app, ip, _boss, ann, bob, _cy, id) = team().await;
    // A line holding a path (never written so, but never shown so either) and an unknown kind.
    drive_activity::note_at(&app.store, &id, drives::now_ms(), json!({"by": "ann", "kind": "binned", "item": "ann/Private/Plan.csv"}));
    drive_activity::note_at(&app.store, &id, drives::now_ms(), json!({"by": "ann", "kind": "edited", "item": "Plan.csv"}));
    assert_eq!(set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "viewer"]])).await, 200);
    let r = get(&app, &ip, &format!("/api/drives/{id}/activity"), &bob).await;
    assert_eq!(r.status, 200);
    let text = String::from_utf8_lossy(&r.bytes).to_string();
    assert_eq!(kinds(&r.json)[0], "removed|Ann Smith|cy", "a former member stays their username");
    assert_eq!(r.json["activity"][1]["item"], json!("Plan.csv"), "the name only, never its path");
    assert!(!text.contains('/') && !text.contains("Cy Day") && !text.contains("edited"), "no path, no former member's name, no unknown kind: {text}");
}

#[tokio::test]
async fn a_removed_then_re_added_member_sees_only_the_newest_join() {
    let (app, ip, _boss, ann, _bob, cy, id) = team().await;
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    assert_eq!(set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "viewer"]])).await, 200);
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    assert_eq!(set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "viewer"], ["cy", "viewer"]])).await, 200);
    let r = get(&app, &ip, &format!("/api/drives/{id}/activity"), &cy).await;
    assert_eq!(r.status, 200);
    assert_eq!(kinds(&r.json), vec!["added|Ann Smith|Cy Day"], "only the line from the newest join");
    assert_eq!(r.json["activity"][0]["role"], json!("viewer"));
    assert_eq!(r.json["more"], json!(false));
}

/// The storage is away for one read while a file in a shared drive is renamed: the rename goes on,
/// and what the drive's activity said before is still there.
#[tokio::test]
async fn a_drives_activity_stays_when_the_storage_is_away_for_a_moment() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let id = create(&app, &ip, &ann, "Team").await;
    let file = upload(&app, &ip, &ann, &format!("+{id}"), "Plan.csv").await;
    assert_eq!(send(&app, &ip, "POST", &format!("/api/files/{file}/rename?name=One"), &ann, &[], vec![]).await.status, 200);
    let before = feed(&app, &id);
    assert!(before.len() >= 2, "{before:?}");
    let log = app.store.meta().join("drive-activity").join(format!("{id}.jsonl"));
    crate::store::fail_read_anywhere(&log, 0);
    let renamed = send(&app, &ip, "POST", &format!("/api/files/{file}/rename?name=Two"), &ann, &[], vec![]).await;
    assert!(crate::store::end_fail_anywhere(&log), "the read came and failed");
    assert_eq!(renamed.status, 200, "the rename itself goes on: {:?}", renamed.json);
    assert_eq!(feed(&app, &id), before, "the old lines stay");
    assert_eq!(send(&app, &ip, "POST", &format!("/api/files/{file}/rename?name=Three"), &ann, &[], vec![]).await.status, 200);
    let after = feed(&app, &id);
    assert_eq!((after.len(), &after[..before.len()]), (before.len() + 1, &before[..]));
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// One bad byte in the middle and a last line that was cut off: the rest is read, a new line is
/// added with the next number, and the damaged ones stay in the file as they are.
#[test]
fn a_damaged_line_in_a_drives_feed_stops_nothing() {
    let root = crate::testapp::temp_folder("drive-activity");
    std::fs::create_dir_all(&root).unwrap();
    let store = Store { root, keep: 3, spaces: true };
    let (id, now) = ("abc125", drives::now_ms());
    for _ in 0..3 {
        drive_activity::note_at(&store, id, now, json!({"by": "ann", "kind": "left"}));
    }
    let log = store.meta().join("drive-activity").join(format!("{id}.jsonl"));
    let mut bytes = std::fs::read(&log).unwrap();
    let second = bytes.iter().position(|b| *b == b'\n').unwrap() + 1;
    bytes[second + 3] = 0xff;
    bytes.truncate(bytes.len() - 5);
    std::fs::write(&log, &bytes).unwrap();
    assert_eq!(drive_activity::read(&store, id).len(), 1);
    drive_activity::note_at(&store, id, now, json!({"by": "bob", "kind": "left"}));
    let by: Vec<Value> = drive_activity::read(&store, id).iter().map(|l| json!([l["n"], l["by"]])).collect();
    assert_eq!(by, [json!([1, "ann"]), json!([2, "bob"])]);
    let after = std::fs::read(&log).unwrap();
    assert!(after.starts_with(&bytes), "the old lines are as they were");
    let names: Vec<_> = std::fs::read_dir(log.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names.len(), 1, "nothing is left beside it: {names:?}");
    let _ = std::fs::remove_dir_all(&store.root);
}

/// While a feed is written, the new copy beside it has the drive's name: one left by a stop goes with the drive.
#[test]
fn a_new_copy_of_a_feed_has_its_drives_name() {
    let root = crate::testapp::temp_folder("drive-activity");
    std::fs::create_dir_all(&root).unwrap();
    let store = Store { root, keep: 3, spaces: true };
    let (id, now) = ("abc127", drives::now_ms());
    drive_activity::note_at(&store, id, now, json!({"by": "ann", "kind": "left"}));
    let dir = store.meta().join("drive-activity");
    let log = dir.join(format!("{id}.jsonl"));
    // What a stop just then would leave.
    let left = store.root.join("left");
    std::fs::create_dir_all(&left).unwrap();
    let (from, to) = (dir.clone(), left.clone());
    crate::nothing_lost_tests::in_the_gap(&log, move || {
        for e in std::fs::read_dir(from).unwrap().flatten() {
            std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    });
    drive_activity::note_at(&store, id, now, json!({"by": "bob", "kind": "left"}));
    assert_eq!(drive_activity::read(&store, id).len(), 2);
    for e in std::fs::read_dir(&left).unwrap().flatten() {
        std::fs::copy(e.path(), dir.join(e.file_name())).unwrap();
    }
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "the feed and the copy");
    drive_activity::remove(&store, id);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "both went with the drive");
    let _ = std::fs::remove_dir_all(&store.root);
}

/// A job that goes on after a stop asks again for its line. While the feed can't be read nobody knows whether it
/// is there, so none is added.
#[test]
fn a_jobs_line_is_never_there_twice() {
    let root = crate::testapp::temp_folder("drive-activity");
    std::fs::create_dir_all(&root).unwrap();
    let store = Store { root, keep: 3, spaces: true };
    let paths = ["+abc128/Plan.csv".to_string()];
    let again = || drive_activity::note_items_once(&store, "ann", "restored", &paths, "job1");
    again();
    let log = store.meta().join("drive-activity").join("abc128.jsonl");
    crate::store::fail_read_anywhere(&log, 0);
    again();
    assert!(crate::store::end_fail_anywhere(&log), "the read came and failed");
    again();
    assert_eq!(drive_activity::read(&store, "abc128").len(), 1);
    let _ = std::fs::remove_dir_all(&store.root);
}
