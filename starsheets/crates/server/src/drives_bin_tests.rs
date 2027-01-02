//! Shared drives, slice 3 (card 303): the drive's Bin, leaving and deleting a drive, all through
//! the real router (rule 13h). Invariants: ~/.cache/starbase-briefs/b303s3/invariants.md (in the PR).

use serde_json::{Value, json};

use super::*;
use crate::tests::{Got, cookie_of, owned, post, send};

const DAY: i64 = 86400;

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

async fn set(app: &Shared, ip: &str, id: &str, who: &str, members: Value) {
    let version = get(app, ip, &format!("/api/drives/{id}"), who).await.json["version"].clone();
    let body = serde_json::to_vec(&json!({"members": members, "version": version})).unwrap();
    let r = send(app, ip, "PUT", &format!("/api/drives/{id}/members"), who, &[], body).await;
    assert_eq!(r.status, 200, "members: {}", r.json);
}

async fn upload(app: &Shared, ip: &str, who: &str, folder: &str, name: &str, bytes: &[u8]) -> String {
    let up = send(app, ip, "POST", &format!("/api/files?name={name}&as_is=1&folder={}", enc(folder)), who, &[], bytes.to_vec()).await;
    assert_eq!(up.status, 201, "upload {name} to {folder}: {}", up.json);
    up.json["id"].as_str().unwrap().to_string()
}

fn enc(s: &str) -> String {
    s.replace('%', "%25").replace('+', "%2B").replace('/', "%2F").replace(' ', "%20")
}

async fn bin_file(app: &Shared, ip: &str, who: &str, fid: &str) -> Value {
    let r = send(app, ip, "DELETE", &format!("/api/files/{fid}"), who, &[], vec![]).await;
    assert_eq!(r.status, 200, "bin: {}", r.json);
    r.json
}

async fn leave(app: &Shared, ip: &str, who: &str, id: &str, confirm: bool) -> Got {
    let body = if confirm { json!({"confirm": "delete"}) } else { json!({}) };
    post(app, ip, &format!("/api/drives/{id}/leave"), who, body).await
}

async fn delete(app: &Shared, ip: &str, who: &str, id: &str) -> Got {
    send(app, ip, "DELETE", &format!("/api/drives/{id}"), who, &[], serde_json::to_vec(&json!({"confirm": "delete"})).unwrap()).await
}

fn tombstones(app: &Shared, id: &str) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(&app.store.root)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(&format!("{}{id}-", drives::DELETED_PREFIX)))
        .map(|e| e.path())
        .collect()
}

fn bin_count(app: &Shared, id: &str) -> usize {
    std::fs::read_dir(app.store.full(&format!("+{id}/.bin"))).map_or(0, |d| d.flatten().count())
}

/// ann (Manager), bob (Editor), cy (Viewer) in drive "Team"; dan is in nothing.
async fn team() -> (Shared, String, String, String, String, String, String, String) {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let cy = account(&app, &ip, &boss, "cy").await;
    let dan = account(&app, &ip, &boss, "dan").await;
    let id = create(&app, &ip, &ann, "Team").await;
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "editor"], ["cy", "viewer"]])).await;
    (app, ip, boss, ann, bob, cy, dan, id)
}

// Invariants 1 + 2: who sees and empties a drive's Bin.
#[tokio::test]
async fn only_members_see_the_drive_bin_and_only_a_manager_empties_it() {
    let (app, ip, boss, ann, bob, cy, dan, id) = team().await;
    let fid = upload(&app, &ip, &ann, &format!("+{id}"), "Plan.csv", b"a,1\n").await;
    let binned = bin_file(&app, &ip, &ann, &fid).await;
    let name = binned["bin"].as_str().unwrap().to_string();
    // The Editor sees the Manager's delete (a drive's Bin is shared, not per person).
    let seen = get(&app, &ip, &format!("/api/bin?drive={id}"), &bob).await;
    assert_eq!((seen.status, seen.json.as_array().map(Vec::len)), (200, Some(1)), "{}", seen.json);
    assert_eq!(get(&app, &ip, &format!("/api/bin?space=%2B{id}"), &bob).await.status, 200, "space=+id is the same Bin");
    assert_eq!(get(&app, &ip, &format!("/api/bin?drive={id}"), &cy).await.status, 403, "a Viewer has no Bin");
    let missing = get(&app, &ip, "/api/bin?drive=abcdef0123", &dan).await;
    for who in [&dan, &boss] {
        let r = get(&app, &ip, &format!("/api/bin?drive={id}"), who).await;
        assert_eq!((r.status, &r.json), (missing.status, &missing.json), "a non-member gets the no-such-drive answer");
        assert!(!r.json.to_string().contains("Plan"), "{}", r.json);
    }
    // Editor: no Delete forever, no Empty Bin, by any route.
    let r = send(&app, &ip, "DELETE", &format!("/api/bin?drive={id}"), &bob, &[], vec![]).await;
    assert_eq!(r.status, 403, "Editor empty: {}", r.json);
    let r = send(&app, &ip, "DELETE", &format!("/api/bin?drive={id}&name={}", enc(&name)), &bob, &[], vec![]).await;
    assert_eq!(r.status, 403, "Editor delete one: {}", r.json);
    let r = send(&app, &ip, "DELETE", &format!("/api/bin?drive={id}"), &dan, &[], vec![]).await;
    assert_eq!(r.status, 404, "non-member empty: {}", r.json);
    assert_eq!(bin_count(&app, &id), 1, "nothing deleted");
    // The Manager empties it.
    let shown = bin_rows(&app, &ip, &ann, Some(&id)).await;
    let r = forget(&app, &ip, &ann, &empty(&shown, Some(&id))).await;
    assert_eq!(r.status, 200, "Manager empty: {}", r.json);
    assert_eq!(get(&app, &ip, &format!("/api/bin?drive={id}"), &ann).await.json.as_array().map(Vec::len), Some(0));
}

// Invariant 3: the drive Bin's 30 days and the clock guard.
#[tokio::test]
async fn a_drive_bin_item_goes_after_30_days_and_a_clock_jump_pauses_it() {
    let (app, ip, _boss, ann, _bob, _cy, _dan, id) = team().await;
    let fid = upload(&app, &ip, &ann, &format!("+{id}"), "Old.csv", b"a,1\n").await;
    bin_file(&app, &ip, &ann, &fid).await;
    let t0 = store::now() as i64;
    assert!(app.store.purge_bins(t0).first);
    // A jump of 31 days at once: paused, nothing deleted.
    let jumped = app.store.purge_bins(t0 + 31 * DAY);
    assert!(jumped.paused, "{}", jumped.summary());
    assert_eq!(bin_count(&app, &id), 1, "a clock jump never purges");
    app.store.resume_purge().unwrap();
    // Day by day (no jump): kept at 29 days, gone after 31.
    let (app2, ip2, _b, ann2, _bo, _c, _d, id2) = team().await;
    let fid = upload(&app2, &ip2, &ann2, &format!("+{id2}"), "Old.csv", b"a,1\n").await;
    bin_file(&app2, &ip2, &ann2, &fid).await;
    let t0 = store::now() as i64;
    app2.store.purge_bins(t0);
    for d in 1..=29 {
        assert!(!app2.store.purge_bins(t0 + d * DAY).paused);
    }
    assert_eq!(bin_count(&app2, &id2), 1, "kept at 29 days");
    app2.store.purge_bins(t0 + 30 * DAY);
    app2.store.purge_bins(t0 + 31 * DAY);
    assert_eq!(bin_count(&app2, &id2), 0, "gone after 31 days");
    let _ = ip;
}

// Invariant 10: A's Undo puts back A's item, never B's of the same name; nothing is overwritten.
#[tokio::test]
async fn same_name_undo_in_a_drive_never_overwrites() {
    let (app, ip, _boss, ann, bob, _cy, _dan, id) = team().await;
    let top = format!("+{id}");
    let a = upload(&app, &ip, &ann, &top, "Plan.csv", b"ann\n").await;
    let a_bin = bin_file(&app, &ip, &ann, &a).await["bin"].as_str().unwrap().to_string();
    let b = upload(&app, &ip, &bob, &top, "Plan.csv", b"bob\n").await;
    let b_bin = bin_file(&app, &ip, &bob, &b).await["bin"].as_str().unwrap().to_string();
    assert_ne!(a_bin, b_bin, "the server names each Bin item apart");
    let undo = |who: &str, name: &str| {
        let (app, ip, who, name) = (app.clone(), ip.clone(), who.to_string(), name.to_string());
        let uri = format!("/api/bin/restore?drive={id}&name={}&expect={}&exact=1", enc(&name), enc(&format!("{top}/Plan.csv")));
        async move { send(&app, &ip, "POST", &uri, &who, &[], vec![]).await }
    };
    assert_eq!(undo(&ann, &a_bin).await.status, 200);
    assert_eq!(std::fs::read(app.store.full(&format!("{top}/Plan.csv"))).unwrap(), b"ann\n", "A's own item came back");
    // B's Undo: the place is taken, so the exact Undo is refused, and A's file is untouched.
    let r = undo(&bob, &b_bin).await;
    assert_ne!(r.status, 200, "{}", r.json);
    assert_eq!(std::fs::read(app.store.full(&format!("{top}/Plan.csv"))).unwrap(), b"ann\n");
    // Put back from the Bin page instead: a new name.
    let r = post(&app, &ip, &format!("/api/bin/restore?drive={id}&name={}", enc(&b_bin)), &bob, json!({})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let names: Vec<String> = std::fs::read_dir(app.store.full(&top))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    assert_eq!(names.len(), 2, "both files, neither overwritten: {names:?}");
    assert_eq!(std::fs::read(app.store.full(&format!("{top}/Plan.csv"))).unwrap(), b"ann\n");
}

// Invariant 6: a folder that can't be read is never "empty".
#[tokio::test]
async fn an_unreadable_drive_folder_is_never_empty() {
    let (app, ip, _boss, ann, bob, _cy, _dan, id) = team().await;
    let bin = app.store.full(&format!("+{id}/.bin"));
    let _ = std::fs::remove_dir_all(&bin);
    // A `.bin` that isn't a readable folder (as a broken NAS share shows it).
    std::fs::write(&bin, b"").unwrap();
    assert_eq!(drives::emptiness(&app.store, &id), drives::Emptiness::Unreachable, "unreadable Bin is not empty");
    let r = delete(&app, &ip, &ann, &id).await;
    assert_eq!(r.status, 503, "delete: {}", r.json);
    assert!(r.json["error"].as_str().unwrap_or("").contains("can't be reached"), "{}", r.json);
    assert_eq!(leave(&app, &ip, &bob, &id, false).await.status, 503, "leave");
    assert_eq!(leave(&app, &ip, &ann, &id, true).await.status, 503, "last Manager leave");
    assert!(tombstones(&app, &id).is_empty() && app.store.full(&format!("+{id}")).is_dir(), "nothing deleted");
}

// Invariants 5 + 7: unfinished uploads and transfers count; a hidden file counts.
#[tokio::test]
async fn uploads_transfers_and_hidden_files_keep_a_drive() {
    let (app, ip, _boss, ann, bob, _cy, _dan, id) = team().await;
    // A hidden file alone: not empty.
    std::fs::write(app.store.full(&format!("+{id}/.x")), b"x").unwrap();
    let r = delete(&app, &ip, &ann, &id).await;
    assert_eq!(r.status, 409, "hidden .x: {}", r.json);
    std::fs::remove_file(app.store.full(&format!("+{id}/.x"))).unwrap();
    // An upload in pieces into the drive: leave and delete refused.
    let start = format!("/api/files/uploads?folder={}&name=u.bin&size=4&key=k", enc(&format!("+{id}")));
    let r = send(&app, &ip, "POST", &start, &bob, &[], vec![]).await;
    assert_eq!(r.status, 200, "upload start: {}", r.json);
    assert_eq!(leave(&app, &ip, &bob, &id, false).await.status, 409, "leave during upload");
    assert_eq!(delete(&app, &ip, &ann, &id).await.status, 409, "delete during upload");
    let up = r.json["upload"].as_str().unwrap().to_string();
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/files/uploads/{up}"), &bob, &[], vec![]).await.status / 100, 2);
    // A transfer job into the drive.
    app.store.save_transfer("t303", &json!({"kind": "move", "state": "copying", "src": "ann/Big", "target": format!("+{id}/Big")})).unwrap();
    assert_eq!(delete(&app, &ip, &ann, &id).await.status, 409, "delete during a transfer");
    app.store.save_transfer("t303", &json!({"kind": "move", "state": "closed", "src": "ann/Big", "target": format!("+{id}/Big")})).unwrap();
    assert_eq!(leave(&app, &ip, &bob, &id, false).await.status, 200, "bob leaves once nothing runs");
    assert_eq!(get(&app, &ip, &format!("/api/drives/{id}"), &bob).await.status, 404, "bob is out");
    assert_eq!(delete(&app, &ip, &ann, &id).await.status, 200, "now empty");
}

// Invariants 11 + 12: the leave and delete rules.
#[tokio::test]
async fn leave_and_delete_follow_the_manager_rules() {
    let (app, ip, _boss, ann, bob, cy, _dan, id) = team().await;
    let fid = upload(&app, &ip, &bob, &format!("+{id}"), "Plan.csv", b"a\n").await;
    assert_eq!(delete(&app, &ip, &bob, &id).await.status, 403, "an Editor can't delete");
    assert_eq!(delete(&app, &ip, &ann, &id).await.status, 409, "not empty");
    let r = leave(&app, &ip, &ann, &id, true).await;
    assert_eq!(r.status, 409, "the last Manager with files: {}", r.json);
    assert!(r.json["confirm"].is_null(), "no delete offered while it holds files");
    assert_eq!(leave(&app, &ip, &cy, &id, false).await.status, 200, "a Viewer leaves");
    // Binned is not empty (Q2): the Bin must be emptied too.
    bin_file(&app, &ip, &bob, &fid).await;
    assert_eq!(delete(&app, &ip, &ann, &id).await.status, 409, "Bin not empty");
    let shown = bin_rows(&app, &ip, &ann, Some(&id)).await;
    assert_eq!(forget(&app, &ip, &ann, &empty(&shown, Some(&id))).await.status, 200);
    assert_eq!(leave(&app, &ip, &bob, &id, false).await.status, 200);
    // Empty, last Manager: a confirm first, then leaving deletes it.
    let r = leave(&app, &ip, &ann, &id, false).await;
    assert_eq!((r.status, r.json["confirm"].as_str()), (409, Some("delete")), "{}", r.json);
    assert!(app.store.full(&format!("+{id}")).is_dir(), "nothing deleted before the confirm");
    assert_eq!(leave(&app, &ip, &ann, &id, true).await.status, 200);
    assert!(!app.store.full(&format!("+{id}")).exists());
    assert_eq!(tombstones(&app, &id).len(), 1, "kept as a tombstone");
    assert_eq!(get(&app, &ip, &format!("/api/drives/{id}"), &ann).await.status, 404);
}

// "Empty Bin" answers once the items are set aside; the deleting itself goes on after that. The
// drive is empty from that answer on, and what was deleted for good isn't kept with the drive.
#[tokio::test]
async fn a_bin_still_being_emptied_is_empty() {
    let (app, ip, _boss, ann, bob, cy, _dan, id) = team().await;
    // As an emptied Bin is while its deleting has not finished (or was cut off).
    let aside = app.store.full(&format!("+{id}/.bin/.purging-0-abcdef"));
    std::fs::create_dir_all(&aside).unwrap();
    std::fs::write(aside.join("Plan.csv"), b"a\n").unwrap();
    // Anything else hidden in there still counts.
    let other = app.store.full(&format!("+{id}/.bin/.x"));
    std::fs::write(&other, b"x").unwrap();
    assert_eq!(drives::emptiness(&app.store, &id), drives::Emptiness::HasFiles, "a hidden file counts");
    std::fs::remove_file(&other).unwrap();
    assert_eq!(drives::emptiness(&app.store, &id), drives::Emptiness::Empty);
    for who in [&bob, &cy] {
        assert_eq!(leave(&app, &ip, who, &id, false).await.status, 200);
    }
    let r = leave(&app, &ip, &ann, &id, false).await;
    assert_eq!((r.status, r.json["confirm"].as_str()), (409, Some("delete")), "{}", r.json);
    assert!(aside.join("Plan.csv").exists(), "nothing took it away meanwhile: the order this test is about");
    assert_eq!(leave(&app, &ip, &ann, &id, true).await.status, 200);
    let kept = tombstones(&app, &id);
    assert_eq!(kept.len(), 1);
    let left = kept[0].join(".bin/.purging-0-abcdef");
    for _ in 0..3000 {
        if !left.exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(!left.exists(), "deleted for good, not kept for 30 days");
    assert!(kept[0].join(drives::RECORD).exists(), "the drive itself is kept");
}

// Invariants 4 + 8: the tombstone, a crash mid-delete, the 30-day purge.
#[tokio::test]
async fn a_deleted_drive_is_kept_30_days_and_a_cut_delete_is_finished() {
    let (app, ip, _boss, ann, _bob, _cy, _dan, id) = team().await;
    // A stale Bin record of the drive (its item long gone).
    let path = app.store.meta().join("bin.json");
    let mut bins = app.store.load_json(&path);
    bins.insert(format!("+{id}/Gone"), json!({"original": format!("+{id}/Gone"), "deleted": 1}));
    app.store.save_json(&path, &Value::Object(bins)).unwrap();
    drives::CRASH_AFTER_RENAME.lock().unwrap().insert(app.store.root.clone());
    assert_eq!(delete(&app, &ip, &ann, &id).await.status, 500, "the crash");
    drives::CRASH_AFTER_RENAME.lock().unwrap().remove(&app.store.root);
    assert_eq!(tombstones(&app, &id).len(), 1);
    assert!(app.store.load_json(&path).contains_key(&format!("+{id}/Gone")), "cut before the records went");
    // The next start finishes it.
    assert_eq!(drives::finish_deletes(&app.store), 1);
    assert!(!app.store.load_json(&path).keys().any(|k| k.starts_with(&format!("+{id}/"))));
    // Purge: by the date in its name, same clock guard.
    let t0 = store::now() as i64;
    app.store.purge_bins(t0);
    assert!(app.store.purge_bins(t0 + 31 * DAY).paused, "a jump pauses");
    assert_eq!(tombstones(&app, &id).len(), 1, "never purged on a jump");
    app.store.resume_purge().unwrap();
    // Resumed at the real time: day by day from there (no jump).
    for d in 0..=31 {
        app.store.purge_bins(t0 + d * DAY);
    }
    assert!(tombstones(&app, &id).is_empty(), "purged once resumed, 31 days on");
    // Directly: 29 days kept, 31 gone.
    let (app2, ip2, _b, ann2, _bo, _c, _d, id2) = team().await;
    assert_eq!(delete(&app2, &ip2, &ann2, &id2).await.status, 200);
    let t = store::now() as i64;
    assert!(drives::purge_deleted(&app2.store, t + 29 * DAY).is_empty());
    assert_eq!(tombstones(&app2, &id2).len(), 1, "kept at 29 days");
    drives::purge_deleted(&app2.store, t + 31 * DAY);
    assert!(tombstones(&app2, &id2).is_empty(), "purged after 31 days");
}

// Invariant 9 (Q1): a drive left with nobody falls to the server owner, who is told.
#[tokio::test]
async fn the_server_owner_is_told_when_a_drive_falls_to_them() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let id = create(&app, &ip, &ann, "Team").await;
    let other = create(&app, &ip, &ann, "Kept").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    set(&app, &ip, &other, &ann, json!([["ann", "manager"], ["bob", "viewer"]])).await;
    assert_eq!(send(&app, &ip, "DELETE", "/api/users?username=ann", &boss, &[], vec![]).await.status, 200);
    let mine = get(&app, &ip, "/api/drives", &boss).await;
    let told: Vec<&str> = mine.json["notices"].as_array().unwrap().iter().filter_map(|n| n["drive"].as_str()).collect();
    assert_eq!(told, vec![id.as_str()], "told about Team only (bob took over Kept): {}", mine.json);
    assert_eq!(get(&app, &ip, &format!("/api/drives/{other}"), &bob).await.json["role"], "manager", "the longest-standing member");
    // bob was only added to Kept (slice 7 notice); he is not told about a drive falling to the owner.
    let bobs = get(&app, &ip, "/api/drives", &bob).await;
    assert!(bobs.json["notices"].as_array().unwrap().iter().all(|n| n["kind"] == "added" && n["drive"] == other.as_str()), "{}", bobs.json);
    // The Open/Dismiss buttons clear only the "added" notice they showed: the owner's "this drive is
    // yours now" note (no kind, not shown by the app yet) is never cleared by them.
    let body = serde_json::to_vec(&json!({"drive": id})).unwrap();
    assert_eq!(send(&app, &ip, "DELETE", "/api/drives/notices", &boss, &[], body).await.status, 200);
    let still = get(&app, &ip, "/api/drives", &boss).await;
    assert_eq!(still.json["notices"].as_array().map(Vec::len), Some(1), "an unshown kind is never cleared: {}", still.json);
    assert_eq!(send(&app, &ip, "DELETE", "/api/drives/notices", &boss, &[], vec![]).await.status, 400, "no id, nothing cleared");
}

/// The Bin as its page gets it: (name, original, deleted) per row, newest first.
async fn bin_rows(app: &Shared, ip: &str, who: &str, drive: Option<&str>) -> Vec<(String, String, i64)> {
    let r = get(app, ip, &format!("/api/bin{}", drive.map(|d| format!("?drive={d}")).unwrap_or_default()), who).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let s = |v: &Value| v.as_str().unwrap().to_string();
    r.json.as_array().unwrap().iter().map(|x| (s(&x["name"]), s(&x["original"]), x["deleted"].as_i64().unwrap())).collect()
}

async fn forget(app: &Shared, ip: &str, who: &str, query: &str) -> Got {
    send(app, ip, "DELETE", &format!("/api/bin?{query}"), who, &[], vec![]).await
}

// Card 446: the page says which file it means (where it was, when it was deleted); another file
// under that name is never deleted for it.
#[tokio::test]
async fn card446_delete_forever_refuses_another_file_of_the_same_name() {
    let (app, ip, _boss, ann, _bob, _cy, _dan, id) = team().await;
    for folder in ["ann".to_string(), format!("+{id}")] {
        let fid = upload(&app, &ip, &ann, &folder, "Budget.csv", b"a,1\n").await;
        bin_file(&app, &ip, &ann, &fid).await;
    }
    let mine = bin_rows(&app, &ip, &ann, None).await;
    let team = bin_rows(&app, &ip, &ann, Some(&id)).await;
    assert_eq!((mine.len(), team.len()), (1, 1));
    let (name, from, at) = &team[0];
    let one = |from: &str, at: String| format!("drive={id}&name={}&expect={}&deleted={at}", enc(name), enc(from));
    for (bad, code) in [(one(&mine[0].1, at.to_string()), 409), (one(from, (at + 1).to_string()), 409), (one(from, "soon".into()), 400)] {
        let r = forget(&app, &ip, &ann, &bad).await;
        assert_eq!(r.status, code, "{bad}: {}", r.json);
        assert_eq!(bin_rows(&app, &ip, &ann, Some(&id)).await, team, "{bad}: the drive's file stays");
        assert_eq!(bin_rows(&app, &ip, &ann, None).await, mine, "{bad}: and mine");
    }
    let r = forget(&app, &ip, &ann, &one(from, at.to_string())).await;
    assert_eq!(r.status, 200, "the file the page showed goes: {}", r.json);
    assert!(bin_rows(&app, &ip, &ann, Some(&id)).await.is_empty());
    assert_eq!(bin_rows(&app, &ip, &ann, None).await, mine);
    // An old page that says no more than the name still works.
    assert_eq!(forget(&app, &ip, &ann, &format!("name={}", enc(&mine[0].0))).await.status, 200);
}

#[tokio::test]
async fn card446_a_delete_that_deletes_nothing_is_no_ok() {
    let (app, ip, _boss, ann, _bob, _cy, _dan, _id) = team().await;
    let fid = upload(&app, &ip, &ann, "ann", "Once.csv", b"a,1\n").await;
    bin_file(&app, &ip, &ann, &fid).await;
    assert_eq!(forget(&app, &ip, &ann, "name=Never.csv").await.status, 404);
    assert_eq!(forget(&app, &ip, &ann, "name=Once.csv").await.status, 200);
    assert_eq!(forget(&app, &ip, &ann, "name=Once.csv").await.status, 404, "it is gone already");
}

/// The query Empty bin sends for the rows its page showed, made by the app's own code.
fn empty(rows: &[(String, String, i64)], drive: Option<&str>) -> String {
    let mark = starbase_api::bin_mark(rows.iter().map(|(n, o, d)| (n.as_str(), o.as_str(), *d)));
    let newest = rows.iter().map(|r| r.2).max().unwrap_or(0);
    format!("newest={newest}&shown={mark}{}", drive.map(|d| format!("&drive={d}")).unwrap_or_default())
}

// Card 446: Empty bin deletes what the page showed, never what came in after.
#[tokio::test]
async fn card446_empty_bin_leaves_what_the_page_did_not_show() {
    let (app, ip, _boss, ann, bob, _cy, _dan, id) = team().await;
    let folder = format!("+{id}");
    for n in ["One.csv", "Two.csv"] {
        let fid = upload(&app, &ip, &ann, &folder, n, b"a,1\n").await;
        bin_file(&app, &ip, &ann, &fid).await;
    }
    let shown = bin_rows(&app, &ip, &ann, Some(&id)).await;
    let newest = shown[0].2;
    // Bob bins a file while the page is open: in the same second its time alone doesn't tell.
    let fid = upload(&app, &ip, &bob, &folder, "Late.csv", b"a,1\n").await;
    bin_file(&app, &ip, &bob, &fid).await;
    let change = |f: &dyn Fn(&mut Value)| {
        let path = app.store.root.join(".starsheets/bin.json");
        let mut v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        f(&mut v);
        std::fs::write(&path, v.to_string()).unwrap();
    };
    let key = |n: &str| format!("+{id}/{n}");
    change(&|v| v[key("Late.csv")]["deleted"] = json!(newest));
    let all = bin_rows(&app, &ip, &ann, Some(&id)).await;
    assert_eq!(all.len(), 3);
    let r = forget(&app, &ip, &ann, &empty(&shown, Some(&id))).await;
    assert_eq!(r.status, 409, "three where the page showed two: {}", r.json);
    // One goes and another comes: the number is right, the files are not.
    let swapped: Vec<_> = [("Gone.csv".to_string(), format!("+{id}/Gone.csv"), newest)].into_iter().chain(all[1..].iter().cloned()).collect();
    assert_eq!(forget(&app, &ip, &ann, &empty(&swapped, Some(&id))).await.status, 409, "same number, other files");
    assert_eq!(forget(&app, &ip, &ann, &format!("drive={id}&newest=x&shown=1")).await.status, 400);
    assert_eq!(bin_rows(&app, &ip, &ann, Some(&id)).await, all, "nothing deleted");
    change(&|v| v[key("Late.csv")]["deleted"] = json!(newest + 1));
    let r = forget(&app, &ip, &ann, &empty(&shown, Some(&id))).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let left = bin_rows(&app, &ip, &ann, Some(&id)).await;
    assert_eq!(left.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["Late.csv"], "Bob's file stays");
    assert_eq!(forget(&app, &ip, &ann, &empty(&left, Some(&id))).await.status, 200);
    assert!(bin_rows(&app, &ip, &ann, Some(&id)).await.is_empty());
}

// Card 446: a page from before the update can stand on the wrong Bin and says nothing of what it
// showed: in a shared drive it deletes nothing. My own Bin works as before.
#[tokio::test]
async fn card446_an_old_page_deletes_nothing_for_good_in_a_shared_drive() {
    let (app, ip, _boss, ann, _bob, _cy, _dan, id) = team().await;
    for folder in ["ann".to_string(), format!("+{id}")] {
        let fid = upload(&app, &ip, &ann, &folder, "Budget.csv", b"a,1\n").await;
        bin_file(&app, &ip, &ann, &fid).await;
    }
    let team = bin_rows(&app, &ip, &ann, Some(&id)).await;
    let (name, from, at) = (&team[0].0, enc(&team[0].1), team[0].2);
    for q in [
        String::new(),
        format!("&newest={at}"),
        "&shown=1".into(),
        format!("&name={name}"),
        format!("&name={name}&expect={from}"),
        format!("&name={name}&deleted={at}"),
    ] {
        for drive in [format!("drive={id}"), format!("space=%2B{id}")] {
            let r = forget(&app, &ip, &ann, &format!("{drive}{q}")).await;
            assert_eq!(r.status, 409, "{drive}{q}: {}", r.json);
            assert!(r.json["error"].as_str().unwrap().contains("Reload this page"), "{}", r.json);
        }
    }
    assert_eq!(bin_rows(&app, &ip, &ann, Some(&id)).await, team);
    assert_eq!(forget(&app, &ip, &ann, "").await.status, 200);
    assert!(bin_rows(&app, &ip, &ann, None).await.is_empty(), "control: mine is emptied");
    assert_eq!(bin_rows(&app, &ip, &ann, Some(&id)).await, team);
}

/// Uploads the picture `name` with an .xmp beside it and puts it in the Bin; its name there.
async fn bin_picture(app: &Shared, ip: &str, who: &str, folder: &str, name: &str) -> String {
    let fid = upload(app, ip, who, folder, name, name.as_bytes()).await;
    upload(app, ip, who, folder, &format!("{name}.xmp"), format!("edits of {name}").as_bytes()).await;
    let binned = bin_file(app, ip, who, &fid).await["bin"].as_str().unwrap().to_string();
    assert!(!app.store.full(&format!("{folder}/{name}.xmp")).exists(), "the .xmp went along");
    assert!(app.store.full(&format!("{folder}/.bin/.sidecars/{binned}.xmp")).exists(), "into the Bin");
    binned
}

// What is deleted for good takes its .xmp with it; the .xmp of a picture still in the Bin stays,
// counts and comes back with it. In a shared drive and in a person's own Bin.
#[tokio::test]
async fn a_picture_deleted_for_good_takes_its_xmp_along() {
    let (app, ip, _boss, ann, bob, _cy, _dan, id) = team().await;
    for (folder, drive) in [("ann".to_string(), None), (format!("+{id}"), Some(id.as_str()))] {
        let gone = bin_picture(&app, &ip, &ann, &folder, "gone.jpg").await;
        let kept = bin_picture(&app, &ip, &ann, &folder, "kept.jpg").await;
        let side = app.store.full(&format!("{folder}/.bin/.sidecars"));
        let of = drive.map(|d| format!("drive={d}&")).unwrap_or_default();
        // Delete forever: that one only.
        let rows = bin_rows(&app, &ip, &ann, drive).await;
        let (name, from, at) = rows.iter().find(|r| r.0 == gone).unwrap();
        let r = forget(&app, &ip, &ann, &format!("{of}name={}&expect={}&deleted={at}", enc(name), enc(from))).await;
        assert_eq!(r.status, 200, "{folder}: {}", r.json);
        assert!(!side.join(format!("{gone}.xmp")).exists(), "{folder}: its .xmp goes with it");
        assert!(side.join(format!("{kept}.xmp")).exists(), "{folder}: the other's stays");
        if drive.is_some() {
            assert_eq!(delete(&app, &ip, &ann, &id).await.status, 409, "a picture is still in the Bin");
        }
        // Put back: with its .xmp.
        let back = format!("/api/bin/restore?{of}name={}&expect={}&exact=1", enc(&kept), enc(&format!("{folder}/kept.jpg")));
        let r = send(&app, &ip, "POST", &back, &ann, &[], vec![]).await;
        assert_eq!(r.status, 200, "{folder}: {}", r.json);
        let xmp = std::fs::read(app.store.full(&format!("{folder}/kept.jpg.xmp"))).unwrap();
        assert_eq!(xmp, b"edits of kept.jpg", "{folder}");
        // Empty Bin: nothing of either picture is left.
        bin_picture(&app, &ip, &ann, &folder, "one.jpg").await;
        bin_picture(&app, &ip, &ann, &folder, "two.jpg").await;
        let shown = bin_rows(&app, &ip, &ann, drive).await;
        assert_eq!(shown.len(), 2, "{folder}: {shown:?}");
        assert_eq!(forget(&app, &ip, &ann, &empty(&shown, drive)).await.status, 200, "{folder}");
        assert!(!side.exists(), "{folder}: no .xmp and no folder for them");
        assert!(app.store.full(&format!("{folder}/kept.jpg.xmp")).exists(), "{folder}: outside the Bin nothing went");
    }
    // The drive's last picture, .xmp and all: now it can be left and deleted.
    std::fs::remove_file(app.store.full(&format!("+{id}/kept.jpg"))).unwrap();
    std::fs::remove_file(app.store.full(&format!("+{id}/kept.jpg.xmp"))).unwrap();
    assert_eq!(leave(&app, &ip, &bob, &id, false).await.status, 200);
    let r = delete(&app, &ip, &ann, &id).await;
    assert_eq!(r.status, 200, "{}", r.json);
}

// A drive from before: an empty `.sidecars`, or an .xmp left there without its picture, keeps
// nobody in the drive. What may still be somebody's does.
#[tokio::test]
async fn an_empty_xmp_folder_in_the_bin_is_nothing() {
    let (app, ip, _boss, ann, _bob, _cy, _dan, id) = team().await;
    let bin = app.store.full(&format!("+{id}/.bin"));
    let side = bin.join(".sidecars");
    std::fs::create_dir_all(&side).unwrap();
    assert_eq!(drives::emptiness(&app.store, &id), drives::Emptiness::Empty, "an empty folder");
    std::fs::write(side.join("a.jpg.xmp"), b"x").unwrap();
    assert_eq!(drives::emptiness(&app.store, &id), drives::Emptiness::Empty, "its picture is gone for good");
    std::fs::write(bin.join("a.jpg"), b"a").unwrap();
    assert_eq!(delete(&app, &ip, &ann, &id).await.status, 409, "its picture is in the Bin");
    std::fs::remove_file(bin.join("a.jpg")).unwrap();
    std::fs::write(side.join("notes.txt"), b"x").unwrap();
    assert_eq!(delete(&app, &ip, &ann, &id).await.status, 409, "not an .xmp: somebody's file");
    std::fs::remove_file(side.join("notes.txt")).unwrap();
    assert_eq!(delete(&app, &ip, &ann, &id).await.status, 200);
    let kept = tombstones(&app, &id);
    assert!(kept[0].join(".bin/.sidecars/a.jpg.xmp").exists(), "kept with the drive for its 30 days");
}

// A Delete forever cut off (server stopped) after the picture went and before its .xmp did: the
// hourly job takes the .xmp, and no other.
#[tokio::test]
async fn a_cut_off_delete_forever_takes_the_xmp_later() {
    let (app, ip, _boss, ann, _bob, _cy, _dan, id) = team().await;
    let folder = format!("+{id}");
    let gone = bin_picture(&app, &ip, &ann, &folder, "gone.jpg").await;
    let kept = bin_picture(&app, &ip, &ann, &folder, "kept.jpg").await;
    let path = app.store.meta().join("bin.json");
    let mut bins = app.store.load_json(&path);
    bins[&format!("{folder}/{gone}")]["forgetting"] = json!("old");
    app.store.save_json(&path, &Value::Object(bins)).unwrap();
    std::fs::remove_file(app.store.full(&format!("{folder}/.bin/{gone}"))).unwrap();
    let t0 = store::now() as i64;
    app.store.purge_bins(t0);
    app.store.purge_bins(t0 + 3600);
    let side = app.store.full(&format!("{folder}/.bin/.sidecars"));
    assert!(!side.join(format!("{gone}.xmp")).exists(), "finished");
    assert!(side.join(format!("{kept}.xmp")).exists(), "the other picture can still be put back");
}

// An .xmp a Bin from before kept without its picture: a new picture of the same name, binned
// without one, comes back without those edits.
#[tokio::test]
async fn a_left_over_xmp_never_joins_another_picture() {
    let (app, ip, _boss, ann, _bob, _cy, _dan, id) = team().await;
    let folder = format!("+{id}");
    let side = app.store.full(&format!("{folder}/.bin/.sidecars"));
    std::fs::create_dir_all(&side).unwrap();
    std::fs::write(side.join("p.jpg.xmp"), b"edits of another").unwrap();
    let fid = upload(&app, &ip, &ann, &folder, "p.jpg", b"p").await;
    let binned = bin_file(&app, &ip, &ann, &fid).await["bin"].as_str().unwrap().to_string();
    let back = format!("/api/bin/restore?drive={id}&name={}&expect={}&exact=1", enc(&binned), enc(&format!("{folder}/p.jpg")));
    let r = send(&app, &ip, "POST", &back, &ann, &[], vec![]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(std::fs::read(app.store.full(&format!("{folder}/p.jpg"))).unwrap(), b"p");
    assert!(!app.store.full(&format!("{folder}/p.jpg.xmp")).exists(), "not its edits");
    assert!(side.join("p.jpg.xmp").exists(), "nothing deleted");
}
