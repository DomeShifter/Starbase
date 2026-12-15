//! The kept library list and its "only the changes" replies (library.rs, card 188), through the
//! router: a poll's changes merged into the first list equal a fresh full list; old or unknown
//! `since` gets the full list; a share taken away takes the pictures away; folder counts.

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth, sharing};

#[test]
fn the_journal_numbers_changes_and_knows_how_far_back_it_reaches() {
    let j = library::Journal::new();
    assert_eq!(j.since(0), Some(library::Changes { now: 0, rows: vec![], tags: false }));
    for r in [5, 6, 5] {
        j.note_photo(r);
    }
    let c = j.since(0).unwrap();
    assert_eq!((c.now, c.rows.len(), c.tags), (3, 2, false), "a row noted twice is sent once");
    assert_eq!(j.since(2).unwrap().rows, vec![5]);
    assert_eq!(j.since(4), None, "a number from the future (another journal's) gets the full list");
    for r in 0..25_000 {
        j.note_photo(r);
    }
    assert_eq!(j.since(0), None, "older than the ring: the full list");
    assert!(j.since(j.now() - 10).is_some());
    assert_ne!(library::Journal::new().boot(), j.boot(), "a restart is a new boot");
}

fn by_id(list: &Value) -> HashMap<String, Value> {
    list.as_array().unwrap().iter().map(|p| (p["id"].as_str().unwrap().to_string(), p.clone())).collect()
}

/// The client's side: a full reply replaces, changes merge by id.
fn merge(have: &mut HashMap<String, Value>, g: &Got) {
    if g.json["full"] == true {
        *have = by_id(&g.json["photos"]);
        return;
    }
    for id in g.json["removed"].as_array().unwrap() {
        have.remove(id.as_str().unwrap());
    }
    have.extend(by_id(&g.json["changed"]));
}

async fn poll(app: &Shared, who: &str, stamp: &str) -> Got {
    let g = get(app, &format!("/api/photos?all=1&since={stamp}"), Some(who), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    g
}

/// A picture gone for real: its file and its row, together under the store lock. A row removed
/// alone is put back by the next scan (Photos' own background scanner runs through the whole
/// test, and a starved machine lets it come late), which made the counts below flake.
fn gone(app: &Shared, svc: &Photos, path: &str) {
    let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::fs::remove_file(app.store.full(path)).unwrap();
    svc.with_db(|ix| ix.remove(path).unwrap());
}

#[tokio::test]
async fn a_poll_sends_only_the_changes_and_merges_to_the_full_list() {
    let root = tmp("library-since");
    super::watcher_for(&root);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ada", "Ada"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    for (p, w) in [("ada/Pics/a.jpg", 40), ("ada/Pics/b.jpg", 30), ("ada/Pics/Old/c.jpg", 20)] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), jpeg(&halves(w, 20))).unwrap();
    }
    s.synced_index().unwrap();
    let app: Shared = Arc::new(crate::App {
        store: s,
        base: root.clone(),
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ada/Pics", Some("ada"), &[], "").await.status, 200);
    let t = Instant::now();
    let first = loop {
        let g = get(&app, "/api/photos?all=1", Some("ada"), &[]).await;
        if g.json["photos"].as_array().map(Vec::len) == Some(3)
            && g.json["waiting"] == 0
            && g.json["photos"].as_array().unwrap().iter().all(|p| p["state"] == "ready")
        {
            break g;
        }
        assert!(t.elapsed() < Duration::from_secs(20), "not read: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(first.json["full"], true);
    let mut have: HashMap<String, Value> = by_id(&first.json["photos"]);
    let mut stamp: String;
    assert!(first.json["gen"].is_string());

    // Index changes (a picture's labels, a row gone): only those, and the merge equals a fresh list.
    let svc = service(&app.store).unwrap();
    let id_of = |name: &str| have.values().find(|p| p["name"] == name).unwrap()["id"].as_str().unwrap().to_string();
    let (a, b) = (id_of("a.jpg"), id_of("b.jpg"));
    let base = get(&app, "/api/photos?all=1", Some("ada"), &[]).await;
    have = by_id(&base.json["photos"]);
    stamp = base.json["gen"].as_str().unwrap().to_string();
    svc.with_db(|ix| ix.conn().execute("UPDATE photos SET labels = 'beach' WHERE path = 'ada/Pics/a.jpg'", []).unwrap());
    let g = poll(&app, "ada", &stamp).await;
    assert_eq!(g.json["full"], false, "{}", g.json);
    let changed: Vec<&str> = g.json["changed"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect();
    assert_eq!(changed, vec![a.as_str()], "{}", g.json);
    assert_eq!(g.json["changed"][0]["labels"], json!(["beach"]));
    merge(&mut have, &g);
    stamp = g.json["gen"].as_str().unwrap().to_string();
    gone(&app, &svc, "ada/Pics/b.jpg");
    let g = poll(&app, "ada", &stamp).await;
    if g.json["full"] == false {
        assert_eq!(g.json["removed"], json!([b]), "{}", g.json);
    }
    merge(&mut have, &g);
    let fresh = get(&app, "/api/photos?all=1", Some("ada"), &[]).await;
    assert_eq!(have, by_id(&fresh.json["photos"]), "merged == full");

    // A star (and anything else): whatever the reply, the merge equals a fresh full list.
    stamp = fresh.json["gen"].as_str().unwrap().to_string();
    assert_eq!(send(&app, "POST", &format!("/api/files/{a}/star"), Some("ada"), &[], r#"{"on":true}"#).await.status, 200);
    let g = poll(&app, "ada", &stamp).await;
    merge(&mut have, &g);
    assert_eq!(have[&a]["starred"], true, "{}", g.json);
    assert_eq!(have, by_id(&get(&app, "/api/photos?all=1", Some("ada"), &[]).await.json["photos"]), "merged == full after a star");

    // Unknown, damaged or future numbers: the full list.
    for bad in ["nonsense", "1.2", "0.0.0", &format!("{stamp}9")] {
        let g = poll(&app, "ada", bad).await;
        assert_eq!((g.json["full"].as_bool(), g.json["photos"].as_array().map(Vec::len)), (Some(true), Some(2)), "{bad}: {}", g.json);
    }

    // Folder counts for the tree, from the kept list.
    let c = get(&app, "/api/photos?counts=1", Some("ada"), &[]).await;
    assert_eq!(
        (c.json["folders"].clone(), c.json["favourites"].clone(), c.json["total"].clone()),
        (json!({"ada/Pics": 1, "ada/Pics/Old": 1}), json!(1), json!(2)),
        "{}",
        c.json
    );
    assert_eq!(get(&app, "/api/photos?counts=1", None, &[]).await.status, 401, "signed in only");

    // Privacy: Bob sees nothing; shared, he sees it; the share taken away, his next poll drops it.
    let g = get(&app, "/api/photos?all=1", Some("bob"), &[]).await;
    assert_eq!(g.json["photos"].as_array().map(Vec::len), Some(0), "{}", g.json);
    assert_eq!(get(&app, "/api/photos?counts=1", Some("bob"), &[]).await.json["total"], 0);
    let folder_id = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| p == "ada/Pics").unwrap().0;
    let share = |people: Vec<(String, sharing::Role)>| sharing::Share { people, link: sharing::Role::None, ..Default::default() };
    sharing::set(&app.store, sharing::Item::Folder(&folder_id), &share(vec![("bob".into(), sharing::Role::View)])).unwrap();
    let g = get(&app, "/api/photos?all=1", Some("bob"), &[]).await;
    // Card 292 (James, card 316): shared pictures stay out of All photos (their folder shows them).
    assert_eq!(g.json["photos"].as_array().map(Vec::len), Some(0), "{}", g.json);
    let mut bobs = by_id(&g.json["photos"]);
    sharing::set(&app.store, sharing::Item::Folder(&folder_id), &share(vec![])).unwrap();
    let g = poll(&app, "bob", g.json["gen"].as_str().unwrap()).await;
    merge(&mut bobs, &g);
    assert!(bobs.is_empty(), "the share taken away: gone on the next poll: {}", g.json);
    assert!(library::kept_size().0 >= 2, "one kept list per person");

    // A kept list thrown away (idle or over the size cap) and a row deleted before the next
    // poll: the rebuilt list can't say what left, so the old stamp gets the full list.
    let base = get(&app, "/api/photos?all=1", Some("ada"), &[]).await;
    let mut have = by_id(&base.json["photos"]);
    let stamp = base.json["gen"].as_str().unwrap().to_string();
    library::drop_kept();
    gone(&app, &svc, "ada/Pics/Old/c.jpg");
    let g = poll(&app, "ada", &stamp).await;
    assert_eq!(g.json["full"], true, "an evicted list can't send removals: {}", g.json);
    merge(&mut have, &g);
    assert_eq!(have, by_id(&get(&app, "/api/photos?all=1", Some("ada"), &[]).await.json["photos"]), "merged == full after eviction");

    // A freed rowid taken by another picture between polls: the old one is under `removed`.
    std::fs::write(app.store.full("ada/Pics/z.jpg"), jpeg(&halves(10, 20))).unwrap();
    // Under the store lock like every other writer of the index: the scanner and the photo worker
    // rewrite it too, and an unlocked call lost the race for its temp file ("No such file or
    // directory", 2 runs in 50 under load).
    {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        app.store.synced_index().unwrap();
    }
    let t = Instant::now();
    loop {
        let g = get(&app, "/api/photos?all=1", Some("ada"), &[]).await;
        if g.json["photos"].as_array().unwrap().iter().any(|p| p["name"] == "z.jpg") {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(20), "z.jpg not listed: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // The background reader fills z.jpg's size/date after the row is listed: let it finish
    // (and the queue go quiet) so the base list is the settled one, not a half-read row.
    assert!(svc.wait_for("ada/Pics/z.jpg", Duration::from_secs(20)), "z.jpg read");
    super::testkit::settle_async(&svc).await;
    let base = get(&app, "/api/photos?all=1", Some("ada"), &[]).await;
    let mut have = by_id(&base.json["photos"]);
    let stamp = base.json["gen"].as_str().unwrap().to_string();
    let a_id = have.values().find(|p| p["name"] == "a.jpg").unwrap()["id"].as_str().unwrap().to_string();
    let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::fs::remove_file(app.store.full("ada/Pics/a.jpg")).unwrap();
    svc.with_db(|ix| {
        let c = ix.conn();
        let rowid: i64 = c.query_row("SELECT id FROM photos WHERE path = 'ada/Pics/a.jpg'", [], |r| r.get(0)).unwrap();
        c.execute("DELETE FROM photos WHERE id = ?1", [rowid]).unwrap();
        c.execute("UPDATE photos SET id = ?1 WHERE path = 'ada/Pics/z.jpg'", [rowid]).unwrap();
    });
    drop(_g);
    let g = poll(&app, "ada", &stamp).await;
    if g.json["full"] == false {
        assert!(g.json["removed"].as_array().unwrap().iter().any(|r| r == a_id.as_str()), "the old picture is removed: {}", g.json);
    }
    merge(&mut have, &g);
    assert!(!have.contains_key(&a_id), "a.jpg is gone from the merged list");
    assert_eq!(have, by_id(&get(&app, "/api/photos?all=1", Some("ada"), &[]).await.json["photos"]), "merged == full after rowid reuse");
    svc.stop();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_share_change_outside_the_router_moves_the_list_count() {
    let root = tmp("library-share-count");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    let share = sharing::Share { people: vec![("bob".into(), sharing::Role::View)], link: sharing::Role::None, ..Default::default() };
    let before = library::perm_key(&s);
    sharing::set(&s, sharing::Item::Folder("f1"), &share).unwrap();
    let mid = library::perm_key(&s);
    assert!(mid > before, "set bumps");
    sharing::forget_person(&s, "bob").unwrap();
    assert!(library::perm_key(&s) > mid, "forget_person bumps");
}
