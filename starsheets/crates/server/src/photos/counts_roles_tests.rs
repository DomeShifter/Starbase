//! Card 312 (counts follow-up): the counts poll answers from the kept numbers (a tally per person and
//! generation) and may NEVER be stale or another person's. One library, three roles: the owner (lena), a
//! viewer of her Trip folder (bob) and a stranger (cara). After every kind of write (add, delete, move,
//! star, lock, unlock, share given, share taken away) ONE poll per person, with no waiting, equals what
//! that person may see. Through the router.

use super::http::{get, send};
use super::testkit::settle_async;
use super::*;
use crate::{Shared, auth, sharing};
use std::collections::BTreeMap;

async fn poll(app: &Shared, who: &str) -> Value {
    let c = get(app, "/api/photos?counts=1", Some(who), &[]).await;
    assert_eq!(c.status, 200, "{}", c.json);
    c.json
}

/// (folder → rows, favourites, total) of one poll, as plain numbers.
fn nums(c: &Value) -> (BTreeMap<String, u64>, u64, u64) {
    let f = c["folders"].as_object().unwrap().iter().filter(|(_, v)| v.as_u64() != Some(0)).map(|(k, v)| (name_of(k), v.as_u64().unwrap())).collect();
    (f, c["favourites"].as_u64().unwrap(), c["total"].as_u64().unwrap())
}

/// A folder shared with me is keyed by an opaque owner mark (`~xxxx/Trip`): compare it as `shared/Trip`.
fn name_of(k: &str) -> String {
    if k.starts_with('~') { format!("shared/{}", k.rsplit('/').next().unwrap_or(k)) } else { k.to_string() }
}

fn want(folders: &[(&str, u64)], fav: u64, total: u64) -> (BTreeMap<String, u64>, u64, u64) {
    (folders.iter().map(|(k, v)| (k.to_string(), *v)).collect(), fav, total)
}

fn ids(app: &Shared) -> HashMap<String, String> {
    app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect()
}

async fn expect(app: &Shared, svc: &Photos, step: &str, lena: (BTreeMap<String, u64>, u64, u64), bob: (BTreeMap<String, u64>, u64, u64)) {
    settle_async(svc).await;
    // Exactly one poll each, no waiting loop: a stale answer is a failure.
    assert_eq!(nums(&poll(app, "lena").await), lena, "{step}: the owner");
    assert_eq!(nums(&poll(app, "bob").await), bob, "{step}: the viewer");
    assert_eq!(nums(&poll(app, "cara").await), want(&[], 0, 0), "{step}: the stranger sees nothing");
}

fn put(s: &Store, p: &str, w: u32) {
    let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
    std::fs::write(s.full(p), jpeg(&halves(w, 20))).unwrap();
}

async fn share(app: &Shared, folder: &str, who: &str, on: bool) {
    let id = app.store.synced_folders().unwrap().iter().find(|(_, f)| *f == folder).unwrap().0.clone();
    // Other people already on the folder are kept.
    let mut people: Vec<(String, sharing::Role)> = vec![];
    if folder == "lena/Trip" && who != "bob" {
        people.push(("bob".into(), sharing::Role::View));
    }
    if on {
        people.push((who.into(), sharing::Role::View));
    }
    sharing::set(&app.store, sharing::Item::Folder(&id), &sharing::Share { people, link: sharing::Role::None, ..Default::default() }).unwrap();
}

#[tokio::test]
async fn counts_follow_every_write_and_each_role_sees_only_its_own() {
    let root = tmp("counts-roles");
    super::watcher_for(&root);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("lena", "Lena"), ("bob", "Bob"), ("cara", "Cara")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    put(&s, "lena/Trip/p1.jpg", 40);
    put(&s, "lena/Trip/p2.jpg", 30);
    put(&s, "lena/Other/o1.jpg", 20);
    {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::write(s.full("lena/Trip/p2.cr2"), b"raw").unwrap();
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
    for f in ["lena/Trip", "lena/Other"] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={f}"), Some("lena"), &[], "").await.status, 200);
    }
    let svc = service(&app.store).unwrap();
    share(&app, "lena/Trip", "bob", true).await;
    // Start: the RAW stacked on p2.jpg is one row.
    expect(&app, &svc, "start", want(&[("lena/Trip", 2), ("lena/Other", 1)], 0, 3), want(&[("shared/Trip", 2)], 0, 0)).await;

    // add
    put(&app.store, "lena/Trip/p3.jpg", 25);
    app.store.synced_index().unwrap();
    expect(&app, &svc, "add", want(&[("lena/Trip", 3), ("lena/Other", 1)], 0, 4), want(&[("shared/Trip", 3)], 0, 0)).await;
    let p3 = ids(&app)["lena/Trip/p3.jpg"].clone();

    // lock hides it from everybody, then unlock brings it back
    let body = json!({"files": [p3]}).to_string();
    assert_eq!(send(&app, "POST", "/api/photos/locked/add", Some("lena"), &[], &body).await.status, 200);
    expect(&app, &svc, "lock", want(&[("lena/Trip", 2), ("lena/Other", 1)], 0, 3), want(&[("shared/Trip", 2)], 0, 0)).await;
    let pw = json!({"password": "lenapassword"}).to_string();
    assert_eq!(send(&app, "POST", "/api/photos/locked/unlock", Some("lena"), &[], &pw).await.status, 200);
    assert_eq!(send(&app, "POST", "/api/photos/locked/remove", Some("lena"), &[], &body).await.status, 200);
    expect(&app, &svc, "unlock", want(&[("lena/Trip", 3), ("lena/Other", 1)], 0, 4), want(&[("shared/Trip", 3)], 0, 0)).await;

    // delete (to the bin)
    assert_eq!(send(&app, "DELETE", &format!("/api/files/{p3}"), Some("lena"), &[], "").await.status, 200);
    expect(&app, &svc, "delete", want(&[("lena/Trip", 2), ("lena/Other", 1)], 0, 3), want(&[("shared/Trip", 2)], 0, 0)).await;

    // move p1 from Trip to Other (the viewer loses it, the owner keeps it)
    let p1 = ids(&app)["lena/Trip/p1.jpg"].clone();
    let g = send(&app, "POST", &format!("/api/files/{p1}/move?folder=lena%2FOther"), Some("lena"), &[], "").await;
    assert_eq!(g.status, 200, "{}", g.json);
    expect(&app, &svc, "move", want(&[("lena/Trip", 1), ("lena/Other", 2)], 0, 3), want(&[("shared/Trip", 1)], 0, 0)).await;

    // star: only the owner's favourites change
    let o1 = ids(&app)["lena/Other/o1.jpg"].clone();
    let g = send(&app, "POST", &format!("/api/files/{o1}/star"), Some("lena"), &[], r#"{"on":true}"#).await;
    assert_eq!(g.status, 200, "{}", g.json);
    expect(&app, &svc, "star", want(&[("lena/Trip", 1), ("lena/Other", 2)], 1, 3), want(&[("shared/Trip", 1)], 0, 0)).await;

    // share given to the stranger, then taken away; the viewer's share taken away
    share(&app, "lena/Other", "cara", true).await;
    settle_async(&svc).await;
    assert_eq!(nums(&poll(&app, "cara").await), want(&[("shared/Other", 2)], 0, 0), "share given: the new viewer");
    assert_eq!(nums(&poll(&app, "bob").await), want(&[("shared/Trip", 1)], 0, 0), "share given to cara changes nothing for bob");
    share(&app, "lena/Other", "cara", false).await;
    settle_async(&svc).await;
    assert_eq!(nums(&poll(&app, "cara").await), want(&[], 0, 0), "share taken away");
    share(&app, "lena/Trip", "bob", false).await;
    expect(&app, &svc, "viewer share taken away", want(&[("lena/Trip", 1), ("lena/Other", 2)], 1, 3), want(&[], 0, 0)).await;
    // The unlock is process-wide state by username (5 minutes): leave Locked shut, as it was found, so no other
    // test in this run sees a picture the owner opened here (#1027: locked_tests got a thumbnail it must refuse).
    assert_eq!(send(&app, "POST", "/api/photos/locked/lock", Some("lena"), &[], "").await.status, 200);
    assert!(!crate::photos::locked::is_open("lena", false), "Locked is shut again when the test ends");
    svc.stop();
    let _ = std::fs::remove_dir_all(&root);
}
