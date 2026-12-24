//! Card 548 (James, 24 Dec: "Just show my photos."): every library screen of the server's owner
//! holds only the owner's own pictures. Other people's stay where they are: under Everyone's
//! files, in the shared folder, in the drive. Through the routes, in the world of the one-rule
//! test (ada owns the server, bob and cara are members; cara's `Pics` is shared with nobody).

use super::*;
use crate::mounts;

/// Every picture `who`'s own pages list, by name of the page.
async fn everywhere(w: &World, who: &str) -> Vec<(&'static str, BTreeSet<String>)> {
    let s = screens(w, who).await;
    vec![("All photos", s.all_photos), ("Moments", s.moments), ("Places", s.places), ("People", s.people), ("Duplicates", s.duplicates)]
}

#[tokio::test]
async fn the_owners_library_screens_hold_only_the_owners_own_pictures() {
    let w = world("own-548").await;
    let own: BTreeSet<String> = five("ada/Pics").into_iter().collect();
    for (page, pics) in everywhere(&w, "ada").await {
        assert!(!pics.is_empty(), "control: {page} has ada's pictures");
        assert!(pics.is_subset(&own), "{page} holds somebody else's pictures: {pics:?}");
    }
    let s = screens(&w, "ada").await;
    assert_eq!((s.all_photos, s.total, s.lookalikes), (own.clone(), 5, contents(&own).len() as u64));
    let counts = ok(&w.app, "/api/photos?counts=1", "ada").await;
    assert_eq!(counts["folders"], json!({"ada/Pics": 5}), "the side menu's numbers");
    // The members' own libraries are as before.
    for who in ["bob", "cara"] {
        assert_eq!(screens(&w, who).await.all_photos, five(&format!("{who}/Pics")).into_iter().collect(), "{who}");
    }
    let _ = std::fs::remove_dir_all(&w.root);
}

/// Nobody loses a view: what left All photos opens under Everyone's files as before, a folder
/// shared by name opens for its viewer, and somebody without a share gets nothing.
#[tokio::test]
async fn others_pictures_still_open_where_they_live() {
    let w = world("own-548-open").await;
    let listed = |v: &Value| w.paths_in(&v["photos"]);
    for (who, folder) in [("ada", "bob/Pics"), ("ada", "cara/Pics"), ("bob", "ada/Pics"), ("cara", "ada/ForCara")] {
        let id = &w.ids[&format!("{folder}/u1.jpg")];
        // Another account's folder may go by a stand-in name: the picture says which it is.
        let folder_seen = ok(&w.app, "/api/files", who).await["files"].as_array().unwrap().iter().find(|f| f["id"] == json!(id)).cloned();
        let folder_seen = folder_seen.unwrap_or_else(|| panic!("{who} has {folder} in Drive"))["folder"].as_str().unwrap().to_string();
        let g = ok(&w.app, &format!("/api/photos?folder={}", folder_seen.replace('~', "%7E")), who).await;
        assert_eq!(listed(&g), five(folder).into_iter().collect(), "{who} opens {folder}: {g}");
        assert_eq!(get(&w.app, &format!("/api/photos/thumb/{id}/256"), Some(who), &[]).await.status, 200, "{who}: a tile of {folder}");
    }
    let strange = get(&w.app, "/api/photos?folder=cara/Pics", Some("bob"), &[]).await;
    assert!(strange.status == 403 || strange.status == 404, "bob has no share there: {} {}", strange.status, strange.json);
    let _ = std::fs::remove_dir_all(&w.root);
}

/// A store with three accounts and one picture at each of `paths`; ada owns the server.
fn store(what: &str, paths: &[&str]) -> Store {
    let s = Store { root: tmp(what), keep: 3, spaces: true };
    for u in ["ada", "bob", "cara"] {
        auth::add(&s, u, u, &format!("{u}password")).unwrap();
    }
    for (i, p) in paths.iter().enumerate() {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), jpeg(&halves(40 + i as u32 * 6, 30))).unwrap();
    }
    s
}

async fn app_with(s: Store, on: &[(&str, &str)]) -> Shared {
    s.synced_index().unwrap();
    let accounts = !auth::users(&s).is_empty();
    let app: Shared = Arc::new(crate::App::for_test(s).auth(accounts).build());
    let svc = service(&app.store).unwrap();
    for (folder, who) in on {
        svc.enable(folder, who).unwrap();
        let t = svc.request_scan(folder, true, true);
        assert!(svc.wait_scan(t, Duration::from_secs(60)), "scan of {folder}");
    }
    super::super::testkit::settle_async(&svc).await;
    app
}

/// The names in All photos.
async fn all(app: &Shared, who: Option<&str>) -> BTreeSet<String> {
    let g = get(app, "/api/photos?all=1", who, &[]).await;
    assert_eq!(g.status, 200, "{who:?}: {}", g.json);
    g.json["photos"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect()
}

/// A server folder given to ada counts as hers in either role, also one that lies in bob's space;
/// bob's other pictures, beside it, don't.
#[tokio::test]
async fn a_server_folder_given_to_me_in_anothers_space_stays_mine() {
    for view in [false, true] {
        let given = "bob/starbase-mounts/Disk";
        let s = store(&format!("own-548-given-{view}"), &["ada/Pics/mine.jpg", "bob/Pics/bobs.jpg", "bob/starbase-mounts/Disk/given.jpg"]);
        let user = |n: &str| auth::users(&s).into_iter().find(|u| u.username == n).unwrap();
        let key = |n: &str| mounts::account_key(&s, &user(n)).unwrap();
        let table = json!({ (key("ada").as_str()): { "disk": given }, (key("bob").as_str()): { "disk": given } });
        std::fs::write(s.meta().join("mounts.json"), table.to_string()).unwrap();
        if view {
            std::fs::write(s.meta().join("mount-access.json"), json!({ given: "view" }).to_string()).unwrap();
        }
        mounts::fake_mount(&s, given);
        mounts::add_path(&s, &user("ada"), mounts::Kind::Photos, given, "").unwrap();
        {
            let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
            s.give_extra_ids(&[format!("{given}/given.jpg")]).unwrap();
        }
        let app = app_with(s, &[("ada", "ada"), ("bob", "bob"), (given, "bob")]).await;
        assert_eq!(all(&app, Some("ada")).await, set(&["given.jpg", "mine.jpg"]), "view only: {view}");
    }
}

/// A folder at the top that is no account's is nobody else's and stays; a new account with that
/// name takes it out at once (no kept answer), and a removed account's folder is moved into the
/// owner's own space ("Removed – cara"), so its pictures are the owner's then.
#[tokio::test]
async fn a_folder_of_no_account_stays_and_accounts_coming_and_going_count_at_once() {
    let app = app_with(
        store("own-548-accounts", &["ada/Pics/mine.jpg", "Scans/old.jpg", "dan/dans.jpg", "cara/Pics/caras.jpg"]),
        &[("ada", "ada"), ("Scans", "ada"), ("dan", "ada"), ("cara", "cara")],
    )
    .await;
    assert_eq!(all(&app, Some("ada")).await, set(&["dans.jpg", "mine.jpg", "old.jpg"]));
    auth::add(&app.store, "dan", "Dan", "danpassword").unwrap();
    assert_eq!(all(&app, Some("ada")).await, set(&["mine.jpg", "old.jpg"]), "dan has an account now");
    let r = send(&app, "DELETE", "/api/users?username=cara", Some("ada"), &[], "").await;
    assert_eq!(r.status, 200, "{}", r.json);
    let svc = service(&app.store).unwrap();
    let t = svc.request_scan("ada", true, true);
    assert!(svc.wait_scan(t, Duration::from_secs(60)));
    super::super::testkit::settle_async(&svc).await;
    assert_eq!(all(&app, Some("ada")).await, set(&["caras.jpg", "mine.jpg", "old.jpg"]), "the removed account's folder is ada's now");
}

/// While the list of removed accounts can't be read, a top folder may be one of theirs: it is not
/// counted as the owner's, whose own pictures stay. Readable again: back.
#[tokio::test]
async fn an_unreadable_account_record_makes_nothing_mine() {
    let app =
        app_with(store("own-548-unread", &["ada/Pics/mine.jpg", "Scans/old.jpg", "bob/b.jpg"]), &[("ada", "ada"), ("Scans", "ada"), ("bob", "bob")])
            .await;
    assert_eq!(all(&app, Some("ada")).await, set(&["mine.jpg", "old.jpg"]), "control");
    let record = app.store.meta().join("retired.json");
    // Written by hand, so what was kept (30 s at most) is put away as a request would.
    std::fs::write(&record, "{ broken").unwrap();
    mounts::expire_files_stamp(&app.store);
    crate::sharing::bump_access_gen(&app.store.root);
    assert_eq!(all(&app, Some("ada")).await, set(&["mine.jpg"]));
    std::fs::write(&record, "{}").unwrap();
    mounts::expire_files_stamp(&app.store);
    crate::sharing::bump_access_gen(&app.store.root);
    assert_eq!(all(&app, Some("ada")).await, set(&["mine.jpg", "old.jpg"]));
}

/// Sign-in off, or one shared folder for everybody: there is no "somebody else", all of it shows.
#[tokio::test]
async fn without_accounts_or_without_spaces_everything_shows_as_before() {
    let paths = ["ada/Pics/mine.jpg", "bob/Pics/bobs.jpg"];
    let mut s = store("own-548-shared", &paths);
    s.spaces = false;
    let app = app_with(s, &[("", "ada")]).await;
    assert_eq!(all(&app, Some("ada")).await, set(&["bobs.jpg", "mine.jpg"]), "one folder for everybody");
    for (what, spaces) in [("own-548-off", false), ("own-548-off-spaces", true)] {
        let s = Store { root: tmp(what), keep: 3, spaces };
        for p in paths {
            std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
            std::fs::write(s.full(p), jpeg(&halves(44, 30))).unwrap();
        }
        let app = app_with(s, &[("", "")]).await;
        assert_eq!(all(&app, None).await, set(&["bobs.jpg", "mine.jpg"]), "sign-in off, a folder for each person: {spaces}");
    }
}

/// Names and decisions are kept: a name the owner gave a face that is only in somebody else's
/// picture stays stored through a scan (the picture only left the library, the file is there).
#[tokio::test]
async fn nothing_stored_is_dropped_because_a_picture_left_the_library() {
    let w = world("own-548-kept").await;
    // cara names the face in one of her pictures; ada named the same person when it was hers to see.
    let entry = ok(&w.app, "/api/photos/people", "cara").await["groups"][0]["id"].as_str().expect("a face entry").to_string();
    let named = send(&w.app, "POST", &format!("/api/photos/people/{entry}/name"), Some("cara"), &[], &json!({"name": "Sally"}).to_string()).await;
    assert_eq!(named.status, 200, "{}", named.json);
    let person = named.json["id"].as_str().unwrap()[1..].to_string();
    w.svc.db().conn().execute("INSERT INTO person_names(person, user, name) VALUES (?1, 'ada', 'Aunt Sal')", [&person]).unwrap();
    let stored = |w: &World| -> Vec<Vec<String>> {
        let ix = w.svc.db();
        ["path || thumb FROM photos", "id || thumb || ifnull(person, '-') FROM faces", "person || user || name FROM person_names"]
            .iter()
            .map(|what| {
                let mut q = ix.conn().prepare(&format!("SELECT {what} ORDER BY 1")).unwrap();
                q.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
            })
            .collect()
    };
    let before = stored(&w);
    assert!(before[0].iter().any(|p| p.starts_with("cara/Pics/")) && before[2].len() == 2, "control: {before:?}");
    assert_eq!(ok(&w.app, "/api/photos/people", "ada").await["people"], json!([]), "the person is in no picture of ada's");
    let _ = everywhere(&w, "ada").await;
    let t = w.svc.request_scan("", true, true);
    assert!(w.svc.wait_scan(t, Duration::from_secs(60)));
    crate::photos::testkit::settle_async(&w.svc).await;
    assert_eq!(stored(&w), before, "every picture, face and name is still there");
    let _ = std::fs::remove_dir_all(&w.root);
}
