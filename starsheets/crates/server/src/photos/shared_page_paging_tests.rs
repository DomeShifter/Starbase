//! Card 341 (P2-24): the Shared page reads only the index rows its page shows. The old read of
//! the whole index stays here as the reference ([`albums::index_of`]); every page, for every
//! person and page size, must come out identical, and the answer must hold nothing it should not.

use super::albums::{index_for, index_of};
use super::http::{get, send};
use super::shared_page::{build, gather};
use super::*;
use crate::sharing::{self, Item, Role};
use crate::{Shared, auth};
use serde_json::{Value, json};

fn app_of(s: Store, root: std::path::PathBuf) -> Shared {
    Arc::new(crate::App {
        store: s,
        base: root,
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    })
}

struct World {
    app: Shared,
    /// Names that must never show up for bob, whoever asks: ada's Locked, her removed picture and
    /// everything she never shared.
    hidden: Vec<String>,
    /// A shared picture whose index row is not shown in Photos.
    off: String,
}

async fn world() -> World {
    let root = tmp("shared-paging-341");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ada", "Ada"), ("bob", "Bob"), ("cy", "Cy")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let files: Vec<(String, u32)> = [
        "ada/Holiday/h1.jpg",
        "ada/Holiday/h2.jpg",
        "ada/Holiday/h3.jpg",
        "ada/S1.jpg",
        "ada/S2.jpg",
        "ada/S3.jpg",
        "ada/S4.jpg",
        "ada/S5.jpg",
        "ada/Locked1.jpg",
        "ada/Removed1.jpg",
        "ada/Unshared/u1.jpg",
        "ada/Unshared2.jpg",
        "bob/BobShared/b1.jpg",
        "bob/BobShared/b2.jpg",
        "bob/BobSingle.jpg",
        "bob/BobPrivate.jpg",
        "cy/Off/C1.jpg",
    ]
    .iter()
    .enumerate()
    .map(|(i, p)| (p.to_string(), 30 + 2 * i as u32))
    .collect();
    for (p, w) in &files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), jpeg(&halves(*w, 20))).unwrap();
    }
    let idx = s.synced_index().unwrap();
    let folders = s.synced_folders().unwrap();
    let id = |p: &str| idx.iter().find(|(_, f)| *f == p).unwrap_or_else(|| panic!("no file {p}")).0.clone();
    let fid = |p: &str| folders.iter().find(|(_, f)| *f == p).unwrap_or_else(|| panic!("no folder {p}")).0.clone();
    let to = |who: &str| json!({"people": {who: "view"}});
    sharing::update(&s, Item::Folder(&fid("ada/Holiday")), "ada/Holiday", &to("bob"), Role::Owner).unwrap();
    for f in ["S1", "S2", "S3", "S4", "S5", "Locked1", "Removed1"] {
        let p = format!("ada/{f}.jpg");
        sharing::update(&s, Item::File(&id(&p)), &p, &to("bob"), Role::Owner).unwrap();
    }
    // What bob shares: a folder and a single picture, with ada.
    sharing::update(&s, Item::Folder(&fid("bob/BobShared")), "bob/BobShared", &to("ada"), Role::Owner).unwrap();
    sharing::update(&s, Item::File(&id("bob/BobSingle.jpg")), "bob/BobSingle.jpg", &to("ada"), Role::Owner).unwrap();
    sharing::update(&s, Item::File(&id("cy/Off/C1.jpg")), "cy/Off/C1.jpg", &to("bob"), Role::Owner).unwrap();
    let off = id("cy/Off/C1.jpg");
    let (locked, removed) = (id("ada/Locked1.jpg"), id("ada/Removed1.jpg"));
    let hidden = vec![locked.clone(), removed.clone(), id("ada/Unshared/u1.jpg"), id("ada/Unshared2.jpg"), id("bob/BobPrivate.jpg")];
    let app = app_of(s, root);
    for (f, who) in [("ada/Holiday", "ada"), ("ada", "ada"), ("bob", "bob")] {
        let u = format!("/api/photos/enable?folder={f}");
        assert_eq!(send(&app, "POST", &u, Some(who), &[], "").await.status, 200, "{f}");
    }
    let t = Instant::now();
    loop {
        let st = get(&app, "/api/photos/status", Some("boss"), &[]).await;
        if st.json["pictures"]["ready"].as_u64().unwrap_or(0) >= files.len() as u64 - 1 && st.json["pictures"]["pending"].as_u64() == Some(0) {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "never read: {}", st.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // A row in the index for a picture outside every folder Photos is switched on for (cy never
    // switched it on): the "shown in Photos" filter must keep it out of the page's rows, so it is
    // listed with no size and no version, never with a row's.
    {
        let svc = service(&app.store).unwrap();
        assert!(!svc.shows()("cy/Off/C1.jpg"), "setup: cy's folder is not shown in Photos");
        svc.db().found("cy/Off/C1.jpg", 1234, 1, "image/jpeg", true).unwrap();
        let own = decode::Meta { width: 7, height: 9, ..Default::default() };
        svc.db().done("cy/Off/C1.jpg", 1234, 1, "hashcy", &own, "r1", &index::Side::default()).unwrap();
        assert!(svc.row("cy/Off/C1.jpg").is_some(), "setup: the index holds the row");
    }
    // An album of ada's for bob: two shared pictures and one that is Locked afterwards. (A picture
    // put in an album is shown to its members by the album's own rule, so no unshared one here.)
    let pics = [id("ada/Holiday/h1.jpg"), id("ada/S1.jpg"), locked.clone()];
    let g = send(&app, "POST", "/api/photos/albums", Some("ada"), &[], &json!({"name": "Mixed", "files": pics}).to_string()).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let al = g.json["id"].as_str().unwrap().to_string();
    let m = json!({"members": [["bob", "viewer"]]}).to_string();
    assert_eq!(send(&app, "POST", &format!("/api/photos/albums/ada/{al}/members"), Some("ada"), &[], &m).await.status, 200);
    // Locked and removed after they were read: the index still holds their rows.
    assert_eq!(send(&app, "POST", "/api/photos/locked/add", Some("ada"), &[], &json!({"files": [locked]}).to_string()).await.json["changed"], 1);
    {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::remove_file(app.store.full("ada/Removed1.jpg")).unwrap();
        // The id list is not refreshed: the page itself must leave out a file that is gone.
    }
    crate::listcache::changed();
    World { app, hidden, off }
}

fn me_of(app: &Shared, who: &str) -> Option<auth::User> {
    auth::users(&app.store).into_iter().find(|u| u.username == who)
}

/// One page built both ways from the same snapshot: (old whole-index read, new paged read).
async fn both(app: &Shared, who: &str, after: usize, limit: usize) -> (Value, Value) {
    let me = me_of(app, who);
    let g1 = crate::blocking(app, {
        let me = me.clone();
        move |a| gather(a, me, after)
    })
    .await
    .unwrap();
    let g2 = crate::blocking(app, move |a| gather(a, me, after)).await.unwrap();
    let a2 = app.clone();
    let old = crate::lockstat::spawn_blocking(move || build(&a2, g1, after, limit, |svc, _| index_of(svc))).await.unwrap();
    let a2 = app.clone();
    let new = crate::lockstat::spawn_blocking(move || build(&a2, g2, after, limit, |svc, paths| index_for(svc, paths))).await.unwrap();
    (old, new)
}

fn ids(j: &Value) -> Vec<String> {
    j["photos"].as_array().into_iter().flatten().filter_map(|p| p["id"].as_str().map(str::to_string)).collect()
}

#[tokio::test]
async fn every_page_is_the_same_as_the_whole_index_read_and_hides_what_it_must() {
    let w = world().await;
    let mut seen_photos = 0;
    for who in ["bob", "ada", "boss"] {
        let mut whole: Vec<String> = Vec::new();
        for limit in [1usize, 2, 3, 1000] {
            let mut after = 0;
            let mut got: Vec<String> = Vec::new();
            loop {
                let (old, new) = both(&w.app, who, after, limit).await;
                assert_eq!(old, new, "{who} limit {limit} after {after}");
                let h = get(&w.app, &format!("/api/photos/shared?limit={limit}&after={after}"), Some(who), &[]).await;
                assert_eq!(h.status, 200, "{}", h.json);
                // The route swaps a folder's path for a stand-in (card 252); the rest is the same.
                let plain = |j: &Value| {
                    let mut j = j.clone();
                    for f in j["folders"].as_array_mut().into_iter().flatten() {
                        f["folder"] = json!(null);
                    }
                    j
                };
                assert_eq!(plain(&h.json), plain(&new), "{who} limit {limit} after {after}: route vs reference");
                assert!(ids(&new).len() <= limit, "page size: {new}");
                if after > 0 {
                    assert_eq!(new["folders"], json!([]), "folders on the first page only");
                    assert_eq!(new["albums"], json!([]), "albums on the first page only");
                }
                got.extend(ids(&new));
                match new["next"].as_str() {
                    Some(n) => {
                        assert!(!ids(&new).is_empty(), "a cursor with an empty page: {new}");
                        after = n.parse().unwrap();
                    }
                    None => break,
                }
            }
            if limit == 1000 {
                whole = got.clone();
            }
            assert_eq!(got.len(), got.iter().collect::<std::collections::HashSet<_>>().len(), "{who} limit {limit}: a picture twice");
        }
        // Each page size gave the same list in the same order.
        for limit in [1usize, 2, 3] {
            let mut got = Vec::new();
            let mut after = 0;
            loop {
                let (_, new) = both(&w.app, who, after, limit).await;
                got.extend(ids(&new));
                match new["next"].as_str() {
                    Some(n) => after = n.parse().unwrap(),
                    None => break,
                }
            }
            assert_eq!(got, whole, "{who}: limit {limit} lists the same pictures in the same order");
        }
        let (_, first) = both(&w.app, who, 0, 1000).await;
        let text = first.to_string();
        for h in &w.hidden {
            assert!(!text.contains(h.as_str()), "{who} sees {h}: {text}");
        }
        match who {
            "bob" => {
                assert_eq!(whole.len(), 6, "bob: ada's five shared singles and cy's, no Locked, no removed: {first}");
                let c =
                    first["photos"].as_array().unwrap().iter().find(|p| p["id"] == json!(w.off)).unwrap_or_else(|| panic!("cy's picture: {first}"));
                assert_eq!(
                    (&c["w"], &c["h"], &c["v"]),
                    (&json!(null), &json!(null), &json!(null)),
                    "a row not shown in Photos must not be used: {c}"
                );
                assert_eq!(first["folders"].as_array().unwrap().len(), 1, "{first}");
                assert_eq!(first["albums"][0]["count"], json!(2), "album: the two, not the Locked one: {first}");
                seen_photos += whole.len();
            }
            "ada" => {
                assert_eq!(whole.len(), 1, "ada: bob's single, never her own: {first}");
                assert_eq!(first["folders"].as_array().unwrap().len(), 1, "{first}");
                seen_photos += whole.len();
            }
            _ => {
                assert_eq!(whole.len(), 0, "the server owner reaches everything but is shared nothing: {first}");
            }
        }
    }
    assert_eq!(seen_photos, 7);
}

#[tokio::test]
async fn reading_the_shared_page_writes_nothing() {
    let w = world().await;
    let svc = service(&w.app.store).unwrap();
    let state = |svc: &Photos| {
        let mut v: Vec<String> = svc.all_rows().iter().map(|r| format!("{r:?}")).collect();
        v.sort();
        v
    };
    let tree = |app: &Shared| {
        let mut v = Vec::new();
        let mut todo = vec![app.store.root.clone()];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let m = e.metadata().unwrap();
                if m.is_dir() {
                    todo.push(e.path());
                } else {
                    // The index files change when Photos reads; the rows are compared above too.
                    let p = e.path().to_string_lossy().to_string();
                    // (sign-in sessions are the test's own requests, not the page's.)
                    if !p.ends_with("sessions.json") {
                        v.push((p, m.len(), m.modified().unwrap()));
                    }
                }
            }
        }
        v.sort();
        v
    };
    for who in ["bob", "ada"] {
        let _ = get(&w.app, "/api/photos/shared", Some(who), &[]).await;
    }
    let (rows, files) = (state(&svc), tree(&w.app));
    for who in ["bob", "ada", "boss"] {
        for after in [0, 1, 2] {
            assert_eq!(get(&w.app, &format!("/api/photos/shared?limit=2&after={after}"), Some(who), &[]).await.status, 200);
        }
    }
    assert_eq!(state(&svc), rows, "the index changed under a GET");
    assert_eq!(tree(&w.app), files, "a file changed under a GET");
}

/// Card 341 timing, run by hand: `cargo test ... shared_page_cost -- --ignored --nocapture`.
/// One page of 200 pictures out of 100,000 rows: the old whole-index read against the paged read
/// (both with the same hash-map build the page does).
#[test]
#[ignore]
fn shared_page_cost_at_100k_rows() {
    let dir = tmp("shared-cost-341");
    let mut ix = index::Index::open(&dir.join("i.sqlite")).unwrap();
    ix.batch(|ix| {
        for i in 0..100_000u32 {
            ix.found(&format!("ada/f{}/p{i}.jpg", i % 500), 1000 + i as u64, i as i64, "image/jpeg", true)?;
        }
        Ok(())
    })
    .unwrap();
    let want: Vec<String> = (0..200u32).map(|i| format!("ada/f{}/p{}.jpg", (i * 7) % 500, i * 7)).collect();
    let want: Vec<&str> = want.iter().map(String::as_str).collect();
    let t = Instant::now();
    let old: HashMap<String, index::Row> =
        ix.in_folder("", true).unwrap().into_iter().filter(|r| !r.path.is_empty()).map(|r| (r.path.clone(), r)).collect();
    let t_old = t.elapsed();
    let t = Instant::now();
    let new: HashMap<String, index::Row> =
        ix.rows_of_paths(&want).unwrap().into_iter().filter(|r| !r.path.is_empty()).map(|r| (r.path.clone(), r)).collect();
    let t_new = t.elapsed();
    assert_eq!(old.len(), 100_000);
    assert_eq!(new.len(), 200, "the paged read finds every page path");
    assert!(want.iter().all(|p| new[*p].size == old[*p].size));
    eprintln!("SHARED PAGE COST 100k rows: old whole-index read {t_old:?}, paged read (200 rows) {t_new:?}");
}
