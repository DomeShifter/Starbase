//! Card 311 slice A: Notes' own store, every case through the real HTTP router (class 10).

use super::tests::{Got, cookie_of, owned, post, send};
use super::*;
use std::path::PathBuf;

/// A server with boss (owner), ann and bob signed in: (app, ip, boss, ann, bob).
async fn three() -> (Shared, String, String, String, String) {
    let (app, ip, boss) = owned().await;
    for u in ["ann", "bob"] {
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": u, "password": format!("{u}password1")})).await.status, 200);
    }
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword1"})).await);
    let bob = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "bob", "password": "bobpassword1"})).await);
    // Their spaces are made on first use of the Drive.
    for c in [&ann, &bob, &boss] {
        assert_eq!(send(&app, &ip, "GET", "/api/files", c, &[], vec![]).await.status, 200);
    }
    (app, ip, boss, ann, bob)
}

fn dir(app: &Shared, who: &str) -> PathBuf {
    app.store.root.join(who).join(notes::DIR)
}

async fn get(app: &Shared, ip: &str, uri: &str, c: &str) -> Got {
    send(app, ip, "GET", uri, c, &[], vec![]).await
}

async fn put(app: &Shared, ip: &str, id: &str, c: &str, etag: &str, body: &str) -> Got {
    send(app, ip, "PUT", &format!("/api/notes/{id}"), c, &[("if-match", etag)], body.as_bytes().to_vec()).await
}

fn etag(g: &Got) -> String {
    g.headers.get(header::ETAG).and_then(|v| v.to_str().ok()).unwrap_or("").trim_matches('"').to_string()
}

/// Every file below `d` with its bytes (to prove nothing changed).
fn tree(d: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut todo = vec![d.to_path_buf()];
    while let Some(x) = todo.pop() {
        for e in std::fs::read_dir(&x).into_iter().flatten().flatten() {
            let t = e.file_type().unwrap();
            if t.is_dir() {
                todo.push(e.path());
            } else {
                out.push((e.path().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap_or_default()));
            }
        }
    }
    out.sort();
    out
}

fn shift(app: &Shared, who: &str, secs: i64) {
    let d = dir(app, who);
    let mut s = notes::CLOCK_SHIFT.lock().unwrap();
    s.retain(|(x, _)| *x != d);
    s.push((d, secs));
}

#[tokio::test]
async fn first_visit_makes_one_notebook_and_create_is_idempotent() {
    let (app, ip, _boss, ann, _bob) = three().await;
    let g = get(&app, &ip, "/api/notes", &ann).await;
    assert_eq!((g.status, g.json["state"].as_str()), (200, Some("ok")), "{:?}", g.json);
    assert_eq!(g.json["rows"].as_array().unwrap().len(), 1);
    assert_eq!(g.json["rows"][0]["name"], "Notes");
    assert_eq!(get(&app, &ip, "/api/notes", &ann).await.json["rows"].as_array().unwrap().len(), 1, "made once");
    // Create twice with one request id = one notebook; a taken name gets "(2)".
    let a = post(&app, &ip, "/api/notes", &ann, json!({"name": "Notes", "request": "r1"})).await;
    let b = post(&app, &ip, "/api/notes", &ann, json!({"name": "Notes", "request": "r1"})).await;
    assert_eq!((a.status, &a.json["id"], &a.json["name"]), (200, &b.json["id"], &json!("Notes (2)")));
    let rows = get(&app, &ip, "/api/notes", &ann).await.json["rows"].as_array().unwrap().clone();
    assert_eq!(rows.len(), 2);
    // The file carries the id; nothing outside ann's notebook folder was written for it.
    let files: Vec<String> = std::fs::read_dir(dir(&app, "ann")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert!(files.iter().any(|f| f == &format!("Notes (2) – {}.notes", a.json["id"].as_str().unwrap())), "{files:?}");
    // Odd names are cleaned and long ones round-trip.
    let long = "x".repeat(150);
    let c = post(&app, &ip, "/api/notes", &ann, json!({"name": "../a/b:c"})).await;
    assert_eq!(c.json["name"], "..-a-b-c".trim_start_matches('.'));
    let d = post(&app, &ip, "/api/notes", &ann, json!({"name": long})).await;
    assert_eq!(d.json["name"].as_str().unwrap().len(), 150);
    assert!(!app.store.root.join("a").exists());
}

#[tokio::test]
async fn two_tabs_saving_one_gets_409_and_no_write_is_lost() {
    let (app, ip, _boss, ann, _bob) = three().await;
    let id = post(&app, &ip, "/api/notes", &ann, json!({"name": "Work"})).await.json["id"].as_str().unwrap().to_string();
    let g = get(&app, &ip, &format!("/api/notes/{id}"), &ann).await;
    assert_eq!(g.status, 200);
    let v1 = etag(&g);
    let a = put(&app, &ip, &id, &ann, &v1, r#"{"format":1,"notes":[{"id":"a","text":"tab A"}]}"#).await;
    assert_eq!(a.status, 200, "{:?}", a.json);
    let b = put(&app, &ip, &id, &ann, &v1, r#"{"format":1,"notes":[{"id":"b","text":"tab B"}]}"#).await;
    assert_eq!(b.status, 409, "the stale tab is refused");
    assert_eq!(b.json["etag"], a.json["etag"]);
    let now = get(&app, &ip, &format!("/api/notes/{id}"), &ann).await;
    assert!(String::from_utf8_lossy(&now.bytes).contains("tab A"), "A's save kept");
    // B saves again from the new version: both edits end up saved, one after the other.
    let b2 = put(&app, &ip, &id, &ann, &etag(&now), r#"{"format":1,"notes":[{"id":"a","text":"tab A"},{"id":"b","text":"tab B"}]}"#).await;
    assert_eq!(b2.status, 200);
    assert_eq!(send(&app, &ip, "PUT", &format!("/api/notes/{id}"), &ann, &[], b"{}".to_vec()).await.status, 428, "no If-Match");
    assert_eq!(put(&app, &ip, &id, &ann, &etag(&now), "not json").await.status, 409, "stale beats junk");
    let v = get(&app, &ip, &format!("/api/notes/{id}"), &ann).await;
    assert_eq!(put(&app, &ip, &id, &ann, &etag(&v), "not json").await.status, 400);
    // A crash after the temp file is written leaves the old bytes whole, and no temp behind.
    notes::CRASH_BEFORE_RENAME.lock().unwrap().push(dir(&app, "ann"));
    assert_eq!(put(&app, &ip, &id, &ann, &etag(&v), r#"{"format":1,"notes":[]}"#).await.status, 500);
    notes::CRASH_BEFORE_RENAME.lock().unwrap().retain(|d| *d != dir(&app, "ann"));
    assert_eq!(get(&app, &ip, &format!("/api/notes/{id}"), &ann).await.bytes, v.bytes);
    assert_eq!(std::fs::read_dir(dir(&app, "ann").join(".incoming")).unwrap().count(), 0);
}

#[tokio::test]
async fn rename_is_one_index_write_and_refuses_a_taken_name() {
    let (app, ip, _boss, ann, _bob) = three().await;
    let a = post(&app, &ip, "/api/notes", &ann, json!({"name": "Ideas"})).await.json["id"].as_str().unwrap().to_string();
    post(&app, &ip, "/api/notes", &ann, json!({"name": "Shopping"})).await;
    let before: Vec<String> = std::fs::read_dir(dir(&app, "ann")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    let r = post(&app, &ip, &format!("/api/notes/{a}/rename"), &ann, json!({"name": "shopping"})).await;
    assert_eq!((r.status, r.json["error"].as_str()), (409, Some("There's already a notebook called shopping")));
    assert_eq!(post(&app, &ip, &format!("/api/notes/{a}/rename"), &ann, json!({"name": "Plans"})).await.status, 200);
    let after: Vec<String> = std::fs::read_dir(dir(&app, "ann")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(before.iter().filter(|f| f.ends_with(".notes")).count(), after.iter().filter(|f| f.ends_with(".notes")).count());
    assert!(after.iter().any(|f| f == &format!("Ideas – {a}.notes")), "the file keeps its first name");
    let rows = get(&app, &ip, "/api/notes", &ann).await.json["rows"].clone();
    assert!(rows.as_array().unwrap().iter().any(|r| r["id"] == json!(a) && r["name"] == "Plans"));
}

#[tokio::test]
async fn others_get_the_same_404_as_for_nothing_and_the_server_owner_too() {
    let (app, ip, boss, ann, bob) = three().await;
    let id = post(&app, &ip, "/api/notes", &ann, json!({"name": "Private"})).await.json["id"].as_str().unwrap().to_string();
    let before = tree(&dir(&app, "ann"));
    let nothing = get(&app, &ip, "/api/notes/0123456789ab", &bob).await;
    for who in [&bob, &boss] {
        let g = get(&app, &ip, &format!("/api/notes/{id}"), who).await;
        assert_eq!((g.status, &g.json), (404, &nothing.json), "same answer as a notebook that isn't there");
        assert_eq!(put(&app, &ip, &id, who, "x", "{}").await.status, 404);
        assert_eq!(send(&app, &ip, "DELETE", &format!("/api/notes/{id}"), who, &[], vec![]).await.status, 404);
        assert_eq!(post(&app, &ip, &format!("/api/notes/{id}/rename"), who, json!({"name": "Mine"})).await.status, 404);
        assert_eq!(get(&app, &ip, &format!("/api/notes/{id}?space=ann"), who).await.status, 404, "a client space is never used");
        let list = get(&app, &ip, "/api/notes", who).await;
        assert!(!list.json.to_string().contains(&id), "never listed to others");
    }
    for bad in ["/api/notes/..%2Fann", "/api/notes/.bin", "/api/notes/bin/..%2Fx/restore"] {
        assert_eq!(send(&app, &ip, "GET", bad, &bob, &[], vec![]).await.status / 100, 4, "{bad}");
    }
    assert_eq!(tree(&dir(&app, "ann")), before, "nothing of ann's changed");
    assert_eq!(get(&app, &ip, "/api/notes", "").await.status, 401, "signed out");
}

#[tokio::test]
async fn an_unreachable_store_is_503_and_nothing_is_made_over_it() {
    let (app, ip, _boss, ann, bob) = three().await;
    // A corrupt index: unavailable, never an empty list, never a new Notes.
    get(&app, &ip, "/api/notes", &ann).await;
    std::fs::write(dir(&app, "ann").join("notebooks.json"), "{broken").unwrap();
    let before = tree(&dir(&app, "ann"));
    let g = get(&app, &ip, "/api/notes", &ann).await;
    assert_eq!((g.status, g.json["state"].as_str()), (503, Some("unavailable")));
    assert_eq!(post(&app, &ip, "/api/notes", &ann, json!({"name": "New"})).await.status, 503);
    assert_eq!(tree(&dir(&app, "ann")), before, "nothing written");
    // The notebook folder is a link (to bob's space): refused, nothing written through it.
    let bob_space = app.store.root.join("bob");
    let bob_before = tree(&bob_space);
    std::fs::remove_dir_all(dir(&app, "ann")).unwrap();
    std::os::unix::fs::symlink(&bob_space, dir(&app, "ann")).unwrap();
    assert_eq!(get(&app, &ip, "/api/notes", &ann).await.status, 503);
    assert_eq!(post(&app, &ip, "/api/notes", &ann, json!({"name": "x"})).await.status, 503);
    assert_eq!(tree(&bob_space), bob_before);
    // The account folder is gone (an unmounted share): 503, and it isn't made again.
    std::fs::remove_file(dir(&app, "ann")).unwrap();
    std::fs::rename(app.store.root.join("ann"), app.store.root.join("ann-away")).unwrap();
    assert_eq!(get(&app, &ip, "/api/notes", &ann).await.status, 503);
    assert!(!app.store.root.join("ann").exists());
    let _ = bob;
}

#[tokio::test]
async fn delete_goes_to_the_notes_bin_and_restore_uses_the_server_key() {
    let (app, ip, _boss, ann, bob) = three().await;
    let old = post(&app, &ip, "/api/notes", &ann, json!({"name": "Ideas"})).await.json["id"].as_str().unwrap().to_string();
    let d = send(&app, &ip, "DELETE", &format!("/api/notes/{old}"), &ann, &[], vec![]).await;
    assert_eq!((d.status, d.json["bin"].as_str()), (200, Some(old.as_str())));
    let new = post(&app, &ip, "/api/notes", &ann, json!({"name": "Ideas"})).await.json["id"].as_str().unwrap().to_string();
    assert_eq!(get(&app, &ip, &format!("/api/notes/{old}"), &ann).await.status, 404);
    let bin = get(&app, &ip, "/api/notes/bin", &ann).await;
    assert_eq!(bin.json["items"][0]["key"], json!(old));
    assert_eq!(bin.json["items"][0]["days_left"], 30);
    // Not in Drive's Bin: the two bins never see each other.
    let drive_bin = get(&app, &ip, "/api/bin", &ann).await;
    assert!(!drive_bin.json.to_string().contains("Ideas"), "{:?}", drive_bin.json);
    // Bob can't restore or delete ann's Bin items; a name instead of a key is refused.
    assert_eq!(post(&app, &ip, &format!("/api/notes/bin/{old}/restore"), &bob, json!({})).await.status, 404);
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/notes/bin/{old}"), &bob, &[], vec![]).await.status, 404);
    assert_eq!(post(&app, &ip, "/api/notes/bin/Ideas/restore", &ann, json!({})).await.status, 400);
    // Undo by key brings back exactly that one, under "(2)" as the name is taken.
    let r = post(&app, &ip, &format!("/api/notes/bin/{old}/restore"), &ann, json!({})).await;
    assert_eq!((r.status, r.json["id"].as_str(), r.json["name"].as_str()), (200, Some(old.as_str()), Some("Ideas (2)")));
    assert_eq!(get(&app, &ip, &format!("/api/notes/{new}"), &ann).await.status, 200, "the new one untouched");
    // Delete forever, and Empty Bin only with the count that was shown.
    send(&app, &ip, "DELETE", &format!("/api/notes/{old}"), &ann, &[], vec![]).await;
    send(&app, &ip, "DELETE", &format!("/api/notes/{new}"), &ann, &[], vec![]).await;
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/notes/bin/{old}"), &ann, &[], vec![]).await.status, 200);
    assert_eq!(send(&app, &ip, "DELETE", "/api/notes/bin", &ann, &[], vec![]).await.status, 400, "no list of keys, nothing deleted");
    let shown = get(&app, &ip, "/api/notes/bin", &ann).await.json["items"][0]["ticket"].as_str().unwrap().to_string();
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/notes/bin?ids={shown}"), &ann, &[], vec![]).await.status, 200);
    assert_eq!(get(&app, &ip, "/api/notes/bin", &ann).await.json["count"], 0);
}

#[tokio::test]
async fn the_notes_bin_keeps_30_days_by_server_time_and_pauses_on_a_clock_jump() {
    let (app, ip, _boss, ann, _bob) = three().await;
    let keep = post(&app, &ip, "/api/notes", &ann, json!({"name": "Keep"})).await.json["id"].as_str().unwrap().to_string();
    let gone = post(&app, &ip, "/api/notes", &ann, json!({"name": "Gone"})).await.json["id"].as_str().unwrap().to_string();
    send(&app, &ip, "DELETE", &format!("/api/notes/{gone}"), &ann, &[], vec![]).await;
    // Something in the Bin without a record counts from when it is first seen, never its mtime.
    let stray = dir(&app, "ann").join(".bin/0000000000aa.notes");
    std::fs::write(&stray, "{}").unwrap();
    std::fs::File::options().write(true).open(&stray).unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
    assert_eq!(get(&app, &ip, "/api/notes/bin", &ann).await.json["count"], 2);
    let keep_bytes = get(&app, &ip, &format!("/api/notes/{keep}"), &ann).await.bytes;
    // Day 29: a jump of more than 2 days since the last look pauses one pass; then still kept.
    shift(&app, "ann", 29 * 86400);
    let g = get(&app, &ip, "/api/notes/bin", &ann).await;
    assert_eq!((g.json["paused"].as_bool(), g.json["count"].as_u64()), (Some(true), Some(2)));
    let g = get(&app, &ip, "/api/notes/bin", &ann).await;
    assert_eq!((g.json["paused"].as_bool(), g.json["count"].as_u64()), (Some(false), Some(2)), "day 29 kept");
    // Day 30 and a minute: both purged; the live notebook is untouched.
    shift(&app, "ann", 30 * 86400 + 60);
    assert_eq!(get(&app, &ip, "/api/notes/bin", &ann).await.json["count"], 0);
    assert!(!stray.exists());
    assert_eq!(get(&app, &ip, &format!("/api/notes/{keep}"), &ann).await.bytes, keep_bytes);
    notes::CLOCK_SHIFT.lock().unwrap().retain(|(d, _)| *d != dir(&app, "ann"));
}

#[tokio::test]
async fn drive_and_its_walkers_never_see_the_notes_store() {
    let (app, ip, _boss, ann, _bob) = three().await;
    let id = post(&app, &ip, "/api/notes", &ann, json!({"name": "Secret plan"})).await.json["id"].as_str().unwrap().to_string();
    for uri in ["/api/files", "/api/files?folder=ann", "/api/files?q=Secret", "/api/recent"] {
        let g = get(&app, &ip, uri, &ann).await;
        let s = g.json.to_string();
        assert!(!s.contains(".starbase-notes") && !s.contains("Secret plan") && !s.contains(&id), "{uri}: {s}");
    }
    // A Drive folder path into the store is refused.
    assert_eq!(get(&app, &ip, "/api/files?folder=ann/.starbase-notes", &ann).await.status / 100, 4);
    // The uploads sweep never deletes inside it, even a name it would sweep elsewhere.
    let part = dir(&app, "ann").join(format!(".{}.part.tmp", "a".repeat(32)));
    std::fs::write(&part, "x").unwrap();
    std::fs::File::options().write(true).open(&part).unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
    app.store.sweep_orphan_parts();
    assert!(part.exists(), "the sweep skipped the notes store");
    // The change watcher reports nothing for a notebook save.
    assert_eq!(changesource::folder_of(&app.store.root, &dir(&app, "ann").join("x.notes")), None);
}

#[tokio::test]
async fn a_delete_that_stops_after_the_move_is_restored_whole() {
    let (app, ip, _boss, ann, _bob) = three().await;
    let id = post(&app, &ip, "/api/notes", &ann, json!({"name": "Crash"})).await.json["id"].as_str().unwrap().to_string();
    let v = etag(&get(&app, &ip, &format!("/api/notes/{id}"), &ann).await);
    let body = r#"{"format":1,"notes":[{"id":"a","text":"keep me"}]}"#;
    assert_eq!(put(&app, &ip, &id, &ann, &v, body).await.status, 200);
    notes::CRASH_AFTER_BIN_MOVE.lock().unwrap().push(dir(&app, "ann"));
    let d = send(&app, &ip, "DELETE", &format!("/api/notes/{id}"), &ann, &[], vec![]).await;
    notes::CRASH_AFTER_BIN_MOVE.lock().unwrap().retain(|x| *x != dir(&app, "ann"));
    assert_eq!(d.status, 500);
    // Stuck state: the index still holds the id, the file is in the Bin.
    assert_eq!(get(&app, &ip, "/api/notes/bin", &ann).await.json["count"], 1);
    let r = post(&app, &ip, &format!("/api/notes/bin/{id}/restore"), &ann, json!({})).await;
    assert_eq!((r.status, r.json["id"].as_str(), r.json["name"].as_str()), (200, Some(id.as_str()), Some("Crash")), "{:?}", r.json);
    let g = get(&app, &ip, &format!("/api/notes/{id}"), &ann).await;
    assert_eq!(g.status, 200);
    assert_eq!(g.bytes, body.as_bytes(), "bytes are whole");
    assert_eq!(get(&app, &ip, "/api/notes/bin", &ann).await.json["count"], 0);
    // Restoring again finds nothing in the Bin: no second copy.
    assert_eq!(post(&app, &ip, &format!("/api/notes/bin/{id}/restore"), &ann, json!({})).await.status, 404);
}

#[tokio::test]
async fn empty_bin_deletes_only_the_keys_that_were_shown() {
    let (app, ip, _boss, ann, _bob) = three().await;
    let mut ids = Vec::new();
    for n in ["One", "Two"] {
        let id = post(&app, &ip, "/api/notes", &ann, json!({"name": n})).await.json["id"].as_str().unwrap().to_string();
        assert_eq!(send(&app, &ip, "DELETE", &format!("/api/notes/{id}"), &ann, &[], vec![]).await.status, 200);
        ids.push(id);
    }
    // The tab saw only the first; the second was binned since.
    let one =
        get(&app, &ip, "/api/notes/bin", &ann).await.json["items"].as_array().unwrap().iter().find(|i| i["key"] == json!(ids[0])).unwrap()["ticket"]
            .as_str()
            .unwrap()
            .to_string();
    let d = send(&app, &ip, "DELETE", &format!("/api/notes/bin?ids={one}"), &ann, &[], vec![]).await;
    assert_eq!((d.status, d.json["deleted"].as_i64()), (200, Some(1)));
    let bin = get(&app, &ip, "/api/notes/bin", &ann).await;
    assert_eq!((bin.json["count"].as_i64(), bin.json["items"][0]["key"].as_str()), (Some(1), Some(ids[1].as_str())));
    assert_eq!(send(&app, &ip, "DELETE", "/api/notes/bin?ids=../x", &ann, &[], vec![]).await.status, 400);
}

/// Review round 2 (11): the Bin key is the notebook id, so a notebook restored and binned again has the
/// same key. A click made on the first binning (Empty or Delete forever) must not delete the second.
#[tokio::test]
async fn an_old_bin_click_never_deletes_a_rebinned_copy() {
    let (app, ip, _boss, ann, _bob) = three().await;
    let id = post(&app, &ip, "/api/notes", &ann, json!({"name": "Plans"})).await.json["id"].as_str().unwrap().to_string();
    send(&app, &ip, "DELETE", &format!("/api/notes/{id}"), &ann, &[], vec![]).await;
    let first = get(&app, &ip, "/api/notes/bin", &ann).await.json["items"][0]["ticket"].as_str().unwrap().to_string();
    // Restored and binned again (say from another tab) while the confirm was open.
    assert_eq!(post(&app, &ip, &format!("/api/notes/bin/{id}/restore"), &ann, json!({})).await.status, 200);
    send(&app, &ip, "DELETE", &format!("/api/notes/{id}"), &ann, &[], vec![]).await;
    let second = get(&app, &ip, "/api/notes/bin", &ann).await.json["items"][0]["ticket"].as_str().unwrap().to_string();
    assert_ne!(first, second, "each binning has its own ticket");
    let d = send(&app, &ip, "DELETE", &format!("/api/notes/bin?ids={first}"), &ann, &[], vec![]).await;
    assert_eq!((d.status, d.json["deleted"].as_i64()), (200, Some(0)));
    let bid = first.split('.').nth(1).unwrap();
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/notes/bin/{id}?bid={bid}"), &ann, &[], vec![]).await.status, 409);
    assert_eq!(get(&app, &ip, "/api/notes/bin", &ann).await.json["count"], 1, "the newer copy is still there");
    // The newer ticket does delete it.
    let d = send(&app, &ip, "DELETE", &format!("/api/notes/bin?ids={second}"), &ann, &[], vec![]).await;
    assert_eq!(d.json["deleted"].as_i64(), Some(1));
    assert_eq!(get(&app, &ip, "/api/notes/bin", &ann).await.json["count"], 0);
}

#[tokio::test]
async fn a_very_long_name_still_creates() {
    let (app, ip, _boss, ann, _bob) = three().await;
    for name in ["😀".repeat(300), "漢".repeat(300), "a".repeat(400)] {
        let c = post(&app, &ip, "/api/notes", &ann, json!({"name": name})).await;
        assert_eq!(c.status, 200, "{:?}", c.json);
        let id = c.json["id"].as_str().unwrap();
        assert_eq!(get(&app, &ip, &format!("/api/notes/{id}"), &ann).await.status, 200);
    }
}

#[tokio::test]
async fn the_25_mb_cap_saves_just_under_and_refuses_just_over() {
    let (app, ip, _boss, ann, _bob) = three().await;
    let id = post(&app, &ip, "/api/notes", &ann, json!({"name": "Big"})).await.json["id"].as_str().unwrap().to_string();
    let v = etag(&get(&app, &ip, &format!("/api/notes/{id}"), &ann).await);
    let sized = |n: usize| format!(r#"{{"format":1,"pad":"{}"}}"#, "x".repeat(n - 21));
    let under = sized(notes::MAX as usize - 100_000);
    let ok = put(&app, &ip, &id, &ann, &v, &under).await;
    assert_eq!(ok.status, 200, "{:?}", ok.json);
    let v2 = etag(&ok);
    let over = sized(notes::MAX as usize + 1);
    assert_eq!(over.len() as u64, notes::MAX + 1);
    assert_eq!(put(&app, &ip, &id, &ann, &v2, &over).await.status, 413);
    let g = get(&app, &ip, &format!("/api/notes/{id}"), &ann).await;
    assert_eq!((g.bytes == under.as_bytes(), etag(&g)), (true, v2), "bytes unchanged after the refusal");
}

// ---- slice B: sharing, the access check, the hourly purge, account removal ----

fn id_of(g: &Got) -> String {
    g.json["id"].as_str().unwrap().to_string()
}

async fn share(app: &Shared, ip: &str, id: &str, c: &str, body: Value) -> Got {
    send(app, ip, "PUT", &format!("/api/notes/{id}/share"), c, &[], body.to_string().into_bytes()).await
}

fn rows(g: &Got) -> Vec<Value> {
    g.json["rows"].as_array().cloned().unwrap_or_default()
}

#[tokio::test]
async fn sharing_gives_exactly_view_or_edit_and_only_to_named_people() {
    let (app, ip, boss, ann, bob) = three().await;
    let id = id_of(&post(&app, &ip, "/api/notes", &ann, json!({"name": "Plans"})).await);
    // Nobody has it before it is shared; the server owner has no automatic access either.
    for c in [&bob, &boss] {
        assert_eq!(get(&app, &ip, &format!("/api/notes/{id}"), c).await.status, 404);
    }
    assert!(!rows(&get(&app, &ip, "/api/notes", &boss).await).iter().any(|r| r["id"] == json!(id)));
    // No links, no public links, no comment role, no unknown people.
    for bad in [
        json!({"link": "view"}),
        json!({"link": "edit"}),
        json!({"public": {"on": true}}),
        json!({"people": {"bob": "comment"}}),
        json!({"people": {"nobody": "view"}}),
    ] {
        assert_eq!(share(&app, &ip, &id, &ann, bad.clone()).await.status, 400, "{bad}");
    }
    assert_eq!(get(&app, &ip, &format!("/api/notes/{id}"), &bob).await.status, 404, "refused shares gave nothing");
    // Can view: reads, never writes, renames, deletes or shares.
    assert_eq!(share(&app, &ip, &id, &ann, json!({"people": {"bob": "view"}})).await.status, 200);
    let list = get(&app, &ip, "/api/notes", &bob).await;
    let shared: Vec<Value> = rows(&list).into_iter().filter(|r| r["id"] == json!(id)).collect();
    assert_eq!((shared.len(), shared[0]["role"].as_str(), shared[0]["owner"].as_str()), (1, Some("view"), Some("ann")), "{shared:?}");
    let g = get(&app, &ip, &format!("/api/notes/{id}"), &bob).await;
    assert_eq!(g.status, 200);
    let tag = etag(&g);
    assert_eq!(put(&app, &ip, &id, &bob, &tag, r#"{"format":1}"#).await.status, 403);
    assert_eq!(post(&app, &ip, &format!("/api/notes/{id}/rename"), &bob, json!({"name": "X"})).await.status, 403);
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/notes/{id}"), &bob, &[], vec![]).await.status, 403);
    assert_eq!(get(&app, &ip, &format!("/api/notes/{id}/share"), &bob).await.status, 403);
    assert_eq!(share(&app, &ip, &id, &bob, json!({"people": {"boss": "view"}})).await.status, 403);
    // Can edit: saves, but still no rename or delete; the owner's file is the one written.
    assert_eq!(share(&app, &ip, &id, &ann, json!({"people": {"bob": "edit"}})).await.status, 200);
    let body = r#"{"format":1,"by":"bob"}"#;
    assert_eq!(put(&app, &ip, &id, &bob, &tag, body).await.status, 200);
    assert!(String::from_utf8_lossy(&get(&app, &ip, &format!("/api/notes/{id}"), &ann).await.bytes).contains("\"by\":\"bob\""));
    assert!(
        !dir(&app, "bob").read_dir().unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains(&id)),
        "nothing was copied into bob's store"
    );
    assert_eq!(post(&app, &ip, &format!("/api/notes/{id}/rename"), &bob, json!({"name": "X"})).await.status, 403);
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/notes/{id}"), &bob, &[], vec![]).await.status, 403);
    assert_eq!(send(&app, &ip, "DELETE", "/api/notes/bin?ids=aaaaaaaaaaaa", &bob, &[], vec![]).await.status, 200, "his own (empty) Bin only");
    // The server owner still has no access; removing bob ends his access at once.
    assert_eq!(get(&app, &ip, &format!("/api/notes/{id}"), &boss).await.status, 404);
    assert_eq!(share(&app, &ip, &id, &ann, json!({"people": {"bob": "remove"}})).await.status, 200);
    assert_eq!(get(&app, &ip, &format!("/api/notes/{id}"), &bob).await.status, 404);
    assert!(!rows(&get(&app, &ip, "/api/notes", &bob).await).iter().any(|r| r["id"] == json!(id)));
    // Signed out: no notebook route answers.
    assert_eq!(get(&app, &ip, &format!("/api/notes/{id}/share"), "").await.status, 401);
}

#[tokio::test]
async fn a_binned_notebook_pauses_its_shares_and_forgetting_it_ends_them() {
    let (app, ip, _boss, ann, bob) = three().await;
    let id = id_of(&post(&app, &ip, "/api/notes", &ann, json!({"name": "Shared one"})).await);
    share(&app, &ip, &id, &ann, json!({"people": {"bob": "edit"}})).await;
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/notes/{id}"), &ann, &[], vec![]).await.status, 200);
    assert_eq!(get(&app, &ip, &format!("/api/notes/{id}"), &bob).await.status, 404, "in the Bin: paused");
    assert!(!rows(&get(&app, &ip, "/api/notes", &bob).await).iter().any(|r| r["id"] == json!(id)));
    assert_eq!(post(&app, &ip, &format!("/api/notes/bin/{id}/restore"), &ann, json!({})).await.status, 200);
    assert_eq!(get(&app, &ip, &format!("/api/notes/{id}"), &bob).await.status, 200, "restored: the share is back");
    send(&app, &ip, "DELETE", &format!("/api/notes/{id}"), &ann, &[], vec![]).await;
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/notes/bin/{id}"), &ann, &[], vec![]).await.status, 200);
    assert_eq!(sharing::notebooks_for(&app.store, "bob"), vec![], "no record is left behind");
}

#[tokio::test]
async fn the_hourly_job_purges_every_bin_at_30_days_and_ends_the_shares() {
    let (app, ip, _boss, ann, bob) = three().await;
    let keep = id_of(&post(&app, &ip, "/api/notes", &ann, json!({"name": "Keep"})).await);
    let gone = id_of(&post(&app, &ip, "/api/notes", &ann, json!({"name": "Gone"})).await);
    share(&app, &ip, &gone, &ann, json!({"people": {"bob": "view"}})).await;
    let mine = id_of(&post(&app, &ip, "/api/notes", &bob, json!({"name": "Mine"})).await);
    send(&app, &ip, "DELETE", &format!("/api/notes/{gone}"), &ann, &[], vec![]).await;
    send(&app, &ip, "DELETE", &format!("/api/notes/{mine}"), &bob, &[], vec![]).await;
    assert_eq!(get(&app, &ip, "/api/notes/bin", &ann).await.json["count"], 1);
    let keep_bytes = get(&app, &ip, &format!("/api/notes/{keep}"), &ann).await.bytes;
    shift(&app, "ann", 29 * 86400);
    shift(&app, "bob", 29 * 86400);
    assert_eq!(notes::purge_all(&app.store).0, 0, "a clock that jumped pauses one pass");
    assert_eq!(notes::purge_all(&app.store).0, 0, "day 29 kept");
    shift(&app, "ann", 30 * 86400 + 60);
    shift(&app, "bob", 30 * 86400 + 60);
    assert_eq!(notes::purge_all(&app.store).0, 2, "both accounts' Bins");
    assert_eq!(get(&app, &ip, "/api/notes/bin", &ann).await.json["count"], 0);
    assert_eq!(get(&app, &ip, &format!("/api/notes/{keep}"), &ann).await.bytes, keep_bytes, "the live notebook is untouched");
    assert_eq!(sharing::notebooks_for(&app.store, "bob"), vec![]);
    // A store that can't be read is left alone, never emptied.
    std::fs::write(dir(&app, "ann").join(".bin/bin.json"), "not json").unwrap();
    assert_eq!(notes::purge_all(&app.store).0, 0);
    assert_eq!(std::fs::read_to_string(dir(&app, "ann").join(".bin/bin.json")).unwrap(), "not json");
    for w in ["ann", "bob"] {
        notes::CLOCK_SHIFT.lock().unwrap().retain(|(d, _)| *d != dir(&app, w));
    }
}

#[tokio::test]
async fn a_marker_in_an_unshared_notebook_is_in_no_answer_bob_or_the_server_owner_can_get() {
    let (app, ip, boss, ann, bob) = three().await;
    const M: &str = "ZZPRIVATENOTE";
    let secret = id_of(&post(&app, &ip, "/api/notes", &ann, json!({"name": format!("{M} name")})).await);
    let g = get(&app, &ip, &format!("/api/notes/{secret}"), &ann).await;
    let text = format!(r#"{{"format":1,"notes":[{{"id":"n1","text":"{M} body"}}],"by":"{M}"}}"#);
    assert_eq!(put(&app, &ip, &secret, &ann, &etag(&g), &text).await.status, 200);
    send(
        &app,
        &ip,
        "DELETE",
        &format!("/api/notes/{}", id_of(&post(&app, &ip, "/api/notes", &ann, json!({"name": format!("{M} binned")})).await)),
        &ann,
        &[],
        vec![],
    )
    .await;
    // Ann shares a different notebook with bob: that one must not drag the others along.
    let open = id_of(&post(&app, &ip, "/api/notes", &ann, json!({"name": "Open one"})).await);
    share(&app, &ip, &open, &ann, json!({"people": {"bob": "edit"}})).await;
    let mut uris: Vec<(String, &str)> = Vec::new();
    for u in [
        "/api/notes",
        "/api/notes/bin",
        "/api/files",
        "/api/files?folder=ann",
        "/api/files?q=ZZPRIVATE",
        "/api/recent",
        "/api/bin",
        "/api/notes/move",
    ] {
        uris.push((u.to_string(), "GET"));
    }
    for sub in ["", "/share"] {
        uris.push((format!("/api/notes/{secret}{sub}"), "GET"));
        uris.push((format!("/api/notes/{open}{sub}"), "GET"));
    }
    uris.push((format!("/api/notes/bin/{secret}/restore"), "POST"));
    uris.push((format!("/api/notes/{secret}"), "DELETE"));
    uris.push((format!("/api/notes/{secret}/rename"), "POST"));
    uris.push((format!("/api/notes/{secret}/share"), "PUT"));
    uris.push((format!("/api/notes/{secret}"), "PUT"));
    uris.push((format!("/api/notes/bin?ids={secret}"), "DELETE"));
    uris.push(("/api/notes/ZZPRIVATENOTE".to_string(), "GET"));
    // The server owner too (decision 5): his Drive rights reach ann/, Notes must not.
    let mut owner_uris = uris.clone();
    for u in ["/api/files?folder=ann/.starbase-notes", "/api/files?folder=ann", "/api/files?q=ZZPRIVATE", "/api/zip?folders=ann"] {
        owner_uris.push((u.to_string(), "GET"));
    }
    for (who, c, list) in [("bob", &bob, &uris), ("owner", &boss, &owner_uris)] {
        for (uri, m) in list {
            let g = send(&app, &ip, m, uri, c, &[], b"{}".to_vec()).await;
            let all = format!("{:?} {:?} {}", g.headers, String::from_utf8_lossy(&g.bytes), g.json);
            let drive = uri.starts_with("/api/files") || uri.starts_with("/api/zip");
            assert!(!all.contains(M) && !(drive && all.contains(notes::DIR)), "{who} {m} {uri}: {all}");
        }
    }
    // The unshared id and a random id answer the same.
    let a = get(&app, &ip, &format!("/api/notes/{secret}"), &bob).await;
    let b = get(&app, &ip, "/api/notes/ffffffffffff", &bob).await;
    assert_eq!((a.status, a.json), (b.status, b.json));
    // Ann's own view does show it (the marker is really there).
    assert!(get(&app, &ip, "/api/notes", &ann).await.json.to_string().contains(M));
}

#[tokio::test]
async fn removing_an_account_hands_its_notebooks_to_the_owner_and_keeps_shares() {
    let (app, ip, boss, ann, bob) = three().await;
    let a1 = id_of(&post(&app, &ip, "/api/notes", &ann, json!({"name": "Recipes"})).await);
    let g = get(&app, &ip, &format!("/api/notes/{a1}"), &ann).await;
    let text = r#"{"format":1,"notes":[{"id":"n1","text":"soup"}]}"#;
    put(&app, &ip, &a1, &ann, &etag(&g), text).await;
    let a2 = id_of(&post(&app, &ip, "/api/notes", &ann, json!({"name": "Old"})).await);
    send(&app, &ip, "DELETE", &format!("/api/notes/{a2}"), &ann, &[], vec![]).await;
    share(&app, &ip, &a1, &ann, json!({"people": {"bob": "edit"}})).await;
    // A notebook of bob's shared with ann: only ann's access to it goes.
    let b1 = id_of(&post(&app, &ip, "/api/notes", &bob, json!({"name": "Bobs"})).await);
    share(&app, &ip, &b1, &bob, json!({"people": {"ann": "view"}})).await;

    // The hand-over can't finish (the owner's list is damaged): the removal stops, nothing is renamed.
    let owner_dir = dir(&app, "boss");
    send(&app, &ip, "GET", "/api/notes", &boss, &[], vec![]).await;
    let index = owner_dir.join("notebooks.json");
    let good = std::fs::read(&index).unwrap();
    std::fs::write(&index, "garbage").unwrap();
    let r = send(&app, &ip, "DELETE", "/api/users?username=ann", &boss, &[], vec![]).await;
    assert_eq!(r.status, 400, "{:?}", r.json);
    assert!(r.json.to_string().contains("couldn't be handed over") && r.json.to_string().contains("Nothing was changed"), "{:?}", r.json);
    assert!(app.store.root.join("ann").is_dir() && !app.store.root.join("boss/Removed – ann").exists());
    assert!(crate::auth::users(&app.store).iter().any(|u| u.username == "ann"), "the account is still there");
    assert_eq!(get(&app, &ip, &format!("/api/notes/{a1}"), &bob).await.status, 200, "bob's access untouched");
    std::fs::write(&index, good).unwrap();

    let before = tree(&dir(&app, "ann"));
    assert_eq!(send(&app, &ip, "DELETE", "/api/users?username=ann", &boss, &[], vec![]).await.status, 200);
    // The owner now has the notebook, byte for byte, and the one in the Bin with its days left.
    let list = get(&app, &ip, "/api/notes", &boss).await;
    let copy = rows(&list).into_iter().find(|r| r["name"] == json!("Recipes (from ann)")).unwrap_or_else(|| panic!("{:?}", list.json));
    let got = get(&app, &ip, &format!("/api/notes/{}", copy["id"].as_str().unwrap()), &boss).await;
    assert_eq!(String::from_utf8_lossy(&got.bytes), text);
    let bin = get(&app, &ip, "/api/notes/bin", &boss).await;
    assert_eq!(
        (bin.json["count"].as_u64(), bin.json["items"][0]["name"].as_str(), bin.json["items"][0]["days_left"].as_u64()),
        (Some(1), Some("Old (from ann)"), Some(30)),
        "{:?}",
        bin.json
    );
    // Bob's share works and now points at the owner's copy; the owner is never listed as a sharer.
    let again = get(&app, &ip, &format!("/api/notes/{a1}"), &bob).await;
    assert_eq!((again.status, String::from_utf8_lossy(&again.bytes).into_owned()), (200, text.to_string()));
    let row = rows(&get(&app, &ip, "/api/notes", &bob).await).into_iter().find(|r| r["id"] == json!(a1)).unwrap();
    assert_eq!((row["role"].as_str(), row["owner"].as_str()), (Some("edit"), Some("Boss")));
    // Nobody got more: carol-like outsiders still nothing, and no record names ann or points at her.
    assert_eq!(sharing::notebooks_for(&app.store, "ann"), vec![]);
    assert_eq!(sharing::notebook_owner(&app.store, &b1).as_deref(), Some("bob"));
    assert!(!sharing::get(&app.store, sharing::Item::Notebook(&b1)).people.iter().any(|(u, _)| u == "ann"));
    // Her own store went along, untouched, inside the owner's folder.
    let kept = app.store.root.join("boss/Removed – ann").join(notes::DIR);
    assert_eq!(
        tree(&kept).into_iter().map(|(p, b)| (p.replace(kept.to_str().unwrap(), ""), b)).collect::<Vec<_>>(),
        before.into_iter().map(|(p, b)| (p.replace(dir(&app, "ann").to_str().unwrap(), ""), b)).collect::<Vec<_>>()
    );
    // Running the hand-over again makes no second copy.
    notes::hand_over(&app.store, "ann", "Ann", "boss").unwrap();
    assert_eq!(
        rows(&get(&app, &ip, "/api/notes", &boss).await).iter().filter(|r| r["name"].as_str().unwrap_or("").starts_with("Recipes")).count(),
        1
    );
}

/// Ann's notebooks: (ids in creation order, the text saved in the first).
async fn three_notebooks(app: &Shared, ip: &str, ann: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for n in ["One", "Two", "Three"] {
        let id = id_of(&post(app, ip, "/api/notes", ann, json!({"name": n})).await);
        let g = get(app, ip, &format!("/api/notes/{id}"), ann).await;
        put(app, ip, &id, ann, &etag(&g), &format!(r#"{{"format":1,"notes":[{{"id":"n1","text":"{n}"}}]}}"#)).await;
        ids.push(id);
    }
    ids
}

#[tokio::test]
async fn a_hand_over_that_fails_part_way_leaves_everything_as_it_was() {
    let (app, ip, boss, ann, bob) = three().await;
    let ids = three_notebooks(&app, &ip, &ann).await;
    for id in &ids {
        assert_eq!(share(&app, &ip, id, &ann, json!({"people": {"bob": "edit"}})).await.status, 200);
    }
    send(&app, &ip, "GET", "/api/notes", &boss, &[], vec![]).await;
    let (owner_before, ann_before) = (tree(&dir(&app, "boss")), tree(&dir(&app, "ann")));
    let shares_before: Vec<_> = ids.iter().map(|id| sharing::notebook_owner(&app.store, id)).collect();

    // The 2nd of 3 copies fails (B1): the removal is refused and nothing is left half-done.
    notes::FAIL_HAND_OVER_AT.lock().unwrap().push((dir(&app, "ann"), 2));
    let r = send(&app, &ip, "DELETE", "/api/users?username=ann", &boss, &[], vec![]).await;
    notes::FAIL_HAND_OVER_AT.lock().unwrap().retain(|(d, _)| *d != dir(&app, "ann"));
    assert_eq!(r.status, 400, "{:?}", r.json);
    assert!(r.json.to_string().contains("couldn't be handed over"), "{:?}", r.json);
    assert!(crate::auth::users(&app.store).iter().any(|u| u.username == "ann"), "the account is still there");
    assert!(!app.store.root.join("boss/Removed – ann").exists());
    assert_eq!(tree(&dir(&app, "boss")), owner_before, "the owner's Notes and Bin are byte for byte as before");
    assert_eq!(tree(&dir(&app, "ann")), ann_before, "ann's store untouched");
    let list = get(&app, &ip, "/api/notes", &boss).await;
    assert!(!list.json.to_string().contains("(from ann)"), "{:?}", list.json);
    for (i, id) in ids.iter().enumerate() {
        assert_eq!(get(&app, &ip, &format!("/api/notes/{id}"), &boss).await.status, 404, "the owner has none of them");
        assert_eq!(get(&app, &ip, &format!("/api/notes/{id}"), &ann).await.status, 200);
        let b = get(&app, &ip, &format!("/api/notes/{id}"), &bob).await;
        assert_eq!(b.status, 200, "bob still reaches ann's notebook");
        assert_eq!(b.bytes, get(&app, &ip, &format!("/api/notes/{id}"), &ann).await.bytes);
        assert_eq!(sharing::notebook_owner(&app.store, id), shares_before[i]);
        assert_eq!(shares_before[i].as_deref(), Some("ann"));
    }

    // Without the failure it goes through, all three.
    assert_eq!(send(&app, &ip, "DELETE", "/api/users?username=ann", &boss, &[], vec![]).await.status, 200);
    let list = get(&app, &ip, "/api/notes", &boss).await;
    assert_eq!(rows(&list).iter().filter(|r| r["name"].as_str().unwrap_or("").ends_with("(from ann)")).count(), 3, "{:?}", list.json);
}

#[tokio::test]
async fn a_same_id_copy_never_takes_over_or_ends_another_accounts_shares() {
    let (app, ip, boss, ann, bob) = three().await;
    let x = id_of(&post(&app, &ip, "/api/notes", &ann, json!({"name": "Shared"})).await);
    share(&app, &ip, &x, &ann, json!({"people": {"bob": "edit"}})).await;
    // A stale copy under the same id in the owner's store (what a half-done hand-over used to leave).
    send(&app, &ip, "GET", "/api/notes", &boss, &[], vec![]).await;
    let od = dir(&app, "boss");
    std::fs::write(od.join(format!("stale-{x}.notes")), r#"{"format":1,"notes":[]}"#).unwrap();
    let ixp = od.join("notebooks.json");
    let mut ix: Value = serde_json::from_slice(&std::fs::read(&ixp).unwrap()).unwrap();
    ix["notebooks"][&x] = json!({"file": format!("stale-{x}.notes"), "name": "Stale"});
    std::fs::write(&ixp, serde_json::to_vec(&ix).unwrap()).unwrap();
    assert_eq!(get(&app, &ip, &format!("/api/notes/{x}"), &boss).await.status, 200, "his own copy opens");
    // Its sharing is ann's: not shown, not moved.
    let g = get(&app, &ip, &format!("/api/notes/{x}/share"), &boss).await;
    assert_eq!(g.status, 409);
    assert!(!g.json.to_string().contains("bob"), "{:?}", g.json);
    assert_eq!(share(&app, &ip, &x, &boss, json!({"people": {"bob": "view"}})).await.status, 409);
    assert_eq!(sharing::notebook_owner(&app.store, &x).as_deref(), Some("ann"));
    // Binning and emptying his copy leaves ann's share alone.
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/notes/{x}"), &boss, &[], vec![]).await.status, 200);
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/notes/bin?ids={x}"), &boss, &[], vec![]).await.status, 200);
    assert_eq!(sharing::notebook_owner(&app.store, &x).as_deref(), Some("ann"));
    let b = get(&app, &ip, &format!("/api/notes/{x}"), &bob).await;
    assert_eq!(b.status, 200, "bob still reaches ann's notebook");
}

#[tokio::test]
async fn an_owner_with_no_notes_folder_yet_still_receives_a_removed_accounts_notebook() {
    let (app, ip, boss, ann, _bob) = three().await;
    let a1 = id_of(&post(&app, &ip, "/api/notes", &ann, json!({"name": "Recipes"})).await);
    // The owner has never used Notes: no Notes folder (the space itself is there and the store is mounted).
    assert!(!dir(&app, "boss").exists());
    let r = send(&app, &ip, "DELETE", "/api/users?username=ann", &boss, &[], vec![]).await;
    assert_eq!(r.status, 200, "{:?}", r.json);
    assert!(dir(&app, "boss").is_dir(), "the owner's Notes folder was made");
    assert!(!crate::auth::users(&app.store).iter().any(|u| u.username == "ann"));
    let list = get(&app, &ip, "/api/notes", &boss).await;
    assert!(rows(&list).iter().any(|r| r["name"] == json!("Recipes (from ann)")), "{:?}", list.json);
    let _ = a1;
}
