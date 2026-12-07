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
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/notes/bin?ids={new}"), &ann, &[], vec![]).await.status, 200);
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
    let d = send(&app, &ip, "DELETE", &format!("/api/notes/bin?ids={}", ids[0]), &ann, &[], vec![]).await;
    assert_eq!((d.status, d.json["deleted"].as_i64()), (200, Some(1)));
    let bin = get(&app, &ip, "/api/notes/bin", &ann).await;
    assert_eq!((bin.json["count"].as_i64(), bin.json["items"][0]["key"].as_str()), (Some(1), Some(ids[1].as_str())));
    assert_eq!(send(&app, &ip, "DELETE", "/api/notes/bin?ids=../x", &ann, &[], vec![]).await.status, 400);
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
