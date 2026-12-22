//! Card 407 part 3: an old second copy of the files among the ones in use
//! (`Elsewhere/+<id>/ZZDRIVEPLANS`). The access rule itself says a drive's part of it is nobody's
//! outside the drive, so every route follows: a zip of the folder above, the search in file
//! contents, the file by its id. The rest of the copy, and folders people named with a `+`
//! themselves, stay as they are.

use super::*;
use crate::sharing::{Access, Role};

const NEEDLE: &str = "zebracrossing";

/// The second copy: a file in the drive's part (its folder) and one in ann's part.
fn second_copy(w: &World) -> String {
    let copy = format!("Elsewhere/{}", w.plans());
    for (dir, name) in [(copy.as_str(), "Copied.csv"), ("Elsewhere/ann/Box", "Plain.csv")] {
        std::fs::create_dir_all(w.app.store.full(dir)).unwrap();
        std::fs::write(w.app.store.full(dir).join(name), format!("{NEEDLE},{name}\n")).unwrap();
    }
    crate::listcache::changed();
    copy
}

fn has(bytes: &[u8], what: &str) -> bool {
    bytes.windows(what.len()).any(|x| x == what.as_bytes())
}

#[tokio::test]
async fn a_second_copy_gives_an_outsider_nothing_of_the_drive() {
    let w = world().await;
    let copy = second_copy(&w);
    let zip = "/api/zip?folders=Elsewhere";
    let search = format!("/api/content-search?q={NEEDLE}");
    let sharing = |p: &str| format!("/api/folders/sharing?path={}", enc(p));

    // Control: in the drive, every one of these answers holds the drive's file.
    owner_in(&w, Some("viewer")).await;
    let list = boss_gets(&w, "/api/files").await.json;
    let id_in = |folder: &str| {
        let row = list["files"].as_array().unwrap().iter().find(|f| f["folder"] == json!(folder));
        row.unwrap_or_else(|| panic!("control: {folder} is listed"))["id"].as_str().unwrap().to_string()
    };
    let (secret, plain) = (id_in(&copy), id_in("Elsewhere/ann/Box"));
    assert!(has(&boss_gets(&w, zip).await.bytes, SECRET), "control: the zip names it");
    assert_eq!(boss_gets(&w, &search).await.json["hits"].as_array().unwrap().len(), 2, "control: both are found");
    boss_gets(&w, &format!("/api/files/{secret}")).await;
    boss_gets(&w, &sharing(&copy)).await;

    owner_in(&w, None).await;
    let r = boss_gets(&w, zip).await;
    w.quiet(&r, "a zip of the folder above");
    assert!(has(&r.bytes, "ann/Box/Plain.csv") && !has(&r.bytes, "Copied.csv"), "the rest of the copy is in it, the drive's file is not");
    let hits = boss_gets(&w, &search).await.json;
    let ids: Vec<&Value> = hits["hits"].as_array().unwrap().iter().map(|h| &h["id"]).collect();
    assert_eq!(ids, [&json!(plain)], "{hits}");
    // By its id or its path: as something that was never there.
    for (tail, method) in [("", "GET"), ("/place", "GET"), ("/versions", "GET"), ("/copy", "POST"), ("", "DELETE")] {
        let ask = async |id: &str| w.ask(method, &format!("/api/files/{id}{tail}"), &w.boss, b"{}".to_vec()).await;
        let (r, never) = (ask(&secret).await, ask("0123456789abcdef").await);
        assert_eq!((r.status, r.bytes), (never.status, never.bytes), "{method} {tail}");
        assert_eq!(r.status, 404, "{method} {tail}");
    }
    for uri in [sharing(&copy), format!("/api/zip?folders={}", enc(&copy))] {
        let r = w.ask("GET", &uri, &w.boss, vec![]).await;
        let never = w.ask("GET", &uri.replace(SECRET, "Nothing"), &w.boss, vec![]).await;
        assert_eq!((r.status, &r.bytes), (404, &never.bytes), "{uri}");
    }
    assert!(w.app.store.full(&copy).join("Copied.csv").is_file(), "nothing was binned");
}

/// The way round: taking the whole second copy into one's own space, where a `+` folder is one's own.
#[tokio::test]
async fn a_second_copy_that_holds_a_drive_does_not_come_into_ones_own_files() {
    let w = world().await;
    // One folder down: a top folder can't be copied or moved at all.
    std::fs::create_dir_all(w.app.store.full(&format!("Old/Files/{}", w.plans()))).unwrap();
    for act in ["copy", "move"] {
        std::fs::create_dir_all(w.app.store.full(&format!("Old/For {act}"))).unwrap();
    }
    crate::listcache::changed();
    owner_in(&w, None).await;
    boss_gets(&w, "/api/files").await;
    let boss = w.boss_is.as_str();
    for act in ["copy", "move"] {
        let go = async |from: &str| boss_posts(&w, &format!("/api/folders/{act}?path={}&to={boss}", enc(from)), json!({})).await;
        let r = go("Old/Files").await;
        assert_eq!(r.status, 403, "{act}: {}", r.json);
        w.quiet(&r, "the refusal");
        assert!(!w.app.store.full(&format!("{boss}/Files")).exists(), "{act}");
        assert!(go(&format!("Old/For {act}")).await.status < 300, "control: {act} works for a folder without one");
    }
    assert!(w.app.store.full(&format!("Old/Files/{}", w.plans())).is_dir(), "it stays where it was");
}

/// Every question of the access rule, for the owner outside and in, and for a folder in someone's
/// own space that only looks like a drive (also once their account is gone).
#[tokio::test]
async fn the_access_rule_covers_a_second_copy_and_no_ones_own_folder() {
    let w = world().await;
    let copy = second_copy(&w);
    let mine = [format!("{}/+202612", w.boss_is), "ann/+202612".to_string()];
    for dir in &mine {
        std::fs::create_dir_all(w.app.store.full(dir)).unwrap();
        std::fs::write(w.app.store.full(dir).join("In.csv"), b"a\n").unwrap();
    }
    crate::listcache::changed();
    boss_gets(&w, "/api/files").await;
    let view = |who: &str| Access::cached(&w.app.store, true, Some(&w.user(who)), false);
    let sees = |a: &Access, dir: &str| {
        let file = a.file_paths.iter().find(|(_, p)| crate::store::parent_of(p) == dir).map(|(id, _)| id.clone());
        let listed = file.as_ref().is_some_and(|id| a.file_listed(id) && a.file_role(id) == Role::Owner);
        (listed, a.folder_listed(dir), a.folder_role(dir), a.shown_folder(dir) == dir, a.admin_at(dir))
    };
    let (all, none) = ((true, true, Role::Owner, true, true), (false, false, Role::None, false, false));
    assert_eq!(sees(&view(&w.boss_is), &copy), none, "outside the drive");
    for dir in mine.iter().map(String::as_str).chain(["Elsewhere/ann/Box"]) {
        assert_eq!(sees(&view(&w.boss_is), dir), all, "{dir}");
    }
    owner_in(&w, Some("viewer")).await;
    assert_eq!(sees(&view(&w.boss_is), &copy), all, "in the drive: as before");
    // bob, given folders of the second copy by name: still nothing of the drive's part.
    for dir in [copy.as_str(), "Elsewhere/ann/Box"] {
        let r = boss_posts(&w, &format!("/api/folders/sharing?path={}", enc(dir)), json!({"people": {w.bob_is.as_str(): "edit"}})).await;
        assert_eq!(r.status, 200, "{dir}: {}", r.json);
    }
    let bobs = view(&w.bob_is);
    assert_eq!((bobs.folder_role("Elsewhere/ann/Box"), bobs.folder_listed("Elsewhere/ann/Box")), (Role::Edit, true), "control");
    assert_eq!(sees(&bobs, &copy), none, "a share does not reach into a drive");
    owner_in(&w, None).await;

    // ann's account goes, her folder stays where it was (its move to the owner failed, say).
    crate::drives::retire_name(&w.app.store, "ann").unwrap();
    crate::auth::remove(&w.app.store, "ann").unwrap();
    crate::listcache::changed();
    assert_eq!(sees(&view(&w.boss_is), "ann/+202612"), all, "her account is gone, her folder is not");
    let r = boss_gets(&w, "/api/files").await.json;
    assert!(r["folders"].as_array().unwrap().contains(&json!("ann/+202612")), "and it is listed by its name");
}

/// A file that arrives in the second copy after this person's view was made joins it by the same rule.
#[tokio::test]
async fn a_new_file_in_a_second_copy_stays_unseen() {
    let w = world().await;
    let copy = second_copy(&w);
    owner_in(&w, None).await;
    boss_gets(&w, "/api/files").await;
    for dir in [copy.as_str(), "Elsewhere/ann/Box"] {
        std::fs::write(w.app.store.full(dir).join("Later.csv"), format!("{NEEDLE},later\n")).unwrap();
    }
    crate::listcache::changed();
    let r = boss_gets(&w, "/api/files").await;
    w.quiet(&r, "the list with a new file");
    let later = r.json["files"].as_array().unwrap().iter().filter(|f| f["name"] == json!("Later.csv")).count();
    assert_eq!(later, 1, "the one outside the drive's part");
}

/// A public link made on the copy by someone in the drive opens nothing: a visitor is in no drive.
#[tokio::test]
async fn a_public_link_opens_no_drive_file_in_a_second_copy() {
    let w = world().await;
    let copy = second_copy(&w);
    owner_in(&w, Some("viewer")).await;
    let list = boss_gets(&w, "/api/files").await.json;
    for (folder, opens) in [("Elsewhere/ann/Box", true), (copy.as_str(), false)] {
        let row = list["files"].as_array().unwrap().iter().find(|f| f["folder"] == json!(folder)).unwrap();
        let id = row["id"].as_str().unwrap();
        let made = boss_posts(&w, &format!("/api/files/{id}/sharing"), json!({"public": {"on": true}})).await;
        let token = made.json["public"]["token"].as_str().unwrap_or_else(|| panic!("{}", made.json)).to_string();
        let r = w.ask("GET", &format!("/api/public/{token}/download"), "", vec![]).await;
        assert_eq!(r.status == 200, opens, "{folder}: {} {}", r.status, r.json);
    }
}

/// The other doors of the rule, asked straight: Photos, a file by its id wherever the id came from,
/// and a file that joins a view already made.
#[tokio::test]
async fn every_door_of_the_access_rule_knows_a_second_copy() {
    let w = world().await;
    let copy = second_copy(&w);
    boss_gets(&w, "/api/files").await;
    let store = &w.app.store;
    let boss = w.user(&w.boss_is);
    let (secret, plain) = (format!("{copy}/Copied.csv"), "Elsewhere/ann/Box/Plain.csv".to_string());
    let id_of = |path: &str| store.index().iter().find(|(_, p)| *p == path).unwrap_or_else(|| panic!("no id for {path}")).0.clone();
    let doors = |path: &str| {
        let (id, mut a) = (id_of(path), Access::new(store, true, Some(&boss)));
        a.admit_new(store, "feed0123feed0123", &format!("{path}.new"));
        [
            ("Photos may show it", a.photo_allowed(store, path)),
            ("in the Photos library", a.photo_in_library(store, path)),
            ("its path by its id", Access::path_for(store, true, Some(&boss), &id).is_some()),
            ("its id in a request", !crate::sharing::unseen_drive_file(store, Some(&boss), &id)),
            ("a new one beside it", a.file_paths.contains_key("feed0123feed0123")),
        ]
    };
    for (role, open) in [(Some("viewer"), true), (None, false)] {
        owner_in(&w, role).await;
        for (path, want) in [(&secret, open), (&plain, true)] {
            for (door, got) in doors(path) {
                assert_eq!(got, want, "{door}: {path}, the owner is {role:?}");
            }
        }
    }
    // The router looks closer at a request only when an id in it may lie in a drive.
    let asks = |path: &str| crate::sharing::names_a_drive_file(store, &["files".into(), id_of(path)], &Default::default());
    assert!(asks(&secret) && !asks(&plain));
}

/// A picture in the copy, in an album its owner shared: members outside the drive don't get it.
#[tokio::test]
async fn an_album_shows_no_picture_of_a_drive_in_a_second_copy_to_an_outsider() {
    let w = world().await;
    let copy = second_copy(&w);
    for dir in [copy.as_str(), "Elsewhere/ann/Box"] {
        std::fs::write(w.app.store.full(dir).join("Pic.jpg"), b"\xff\xd8\xff\xd9").unwrap();
    }
    crate::listcache::changed();
    // Photos reads the folder now (a test server has no file watcher).
    crate::photos::service(&w.app.store).expect("photos").enable("Elsewhere", &w.boss_is).unwrap();
    // Control: bob in the drive too.
    w.members(json!([["ann", "manager"], [w.boss_is, "viewer"], [w.bob_is, "viewer"]])).await;
    boss_gets(&w, "/api/files").await;
    let id_of = |dir: &str| w.app.store.index().iter().find(|(_, p)| **p == format!("{dir}/Pic.jpg")).unwrap().0.clone();
    let (secret, plain) = (id_of(&copy), id_of("Elsewhere/ann/Box"));
    let made = boss_posts(&w, "/api/photos/albums", json!({"name": "Mine"})).await;
    let al = made.json["id"].as_str().unwrap_or_else(|| panic!("{}", made.json)).to_string();
    let mut all = crate::photos::albums::load_for(&w.app, &w.boss_is);
    all[0]["files"] = json!([secret, plain]);
    all[0]["members"] = json!([[w.bob_is, "viewer"]]);
    assert!(crate::photos::albums::save_for(&w.app, &w.boss_is, all).is_ok());
    let album = format!("/api/photos/albums/{}/{al}", w.boss_is);
    let shown = async || {
        let r = w.ask("GET", &album, &w.bob, vec![]).await;
        assert_eq!(r.status, 200, "{}", r.json);
        let has = |id: &str| r.json["photos"].as_array().unwrap().iter().any(|p| p["id"] == json!(id));
        ((has(&plain), has(&secret)), r)
    };
    // An album shows a picture once Photos has read it, a moment after it was asked to.
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let (got, r) = shown().await;
        if got == (true, true) {
            break;
        }
        assert!(std::time::Instant::now() < end, "control: bob, in the drive, gets both pictures: {}", r.json);
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    owner_in(&w, Some("viewer")).await;
    let (got, r) = shown().await;
    assert_eq!(got, (true, false), "bob, taken out of the drive: {}", r.json);
    w.quiet(&r, "the album");
}

/// The id of the file at `path`, as the server's list has it.
fn id_at(w: &World, path: &str) -> String {
    w.app.store.index().iter().find(|(_, p)| *p == path).unwrap_or_else(|| panic!("no id for {path}")).0.clone()
}

/// A sheet of the second copy that is OPEN when its reader is taken out of the drive: told and
/// closed at once, as a sheet in the drive itself. One beside the drive's part stays open.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_open_sheet_of_a_second_copy_closes_for_an_owner_taken_out_of_the_drive() {
    let w = world().await;
    let copy = second_copy(&w);
    owner_in(&w, Some("editor")).await;
    boss_gets(&w, "/api/files").await;
    let boss = w.user(&w.boss_is);
    let role = |id: &str| {
        let _g = w.app.lock.lock().unwrap_or_else(|e| e.into_inner());
        crate::live::live_role(&w.app, Some(&boss), id)
    };
    let (secret, plain) = (id_at(&w, &format!("{copy}/Copied.csv")), id_at(&w, "Elsewhere/ann/Box/Plain.csv"));
    let join = |id: &str| crate::live::tests::join_as(&w.app, id, "boss", id, Some(boss.clone()), true);
    let (mut gone, mut stays) = (join(&secret), join(&plain));
    assert_eq!((role(&secret), role(&plain)), (Role::Owner, Role::Owner), "control: in the drive both are open");
    owner_in(&w, None).await;
    // A change the tab sends next: refused with the connection's end, never taken.
    let input = json!({"cell": "A1", "input": "x"});
    crate::live::tests::edit(&w.app, &secret, &mut gone, "cell.set", input.clone());
    let m = crate::live::tests::next(&mut gone);
    assert!(matches!(m, starsheets_sync::ToClient::NoAccess { .. }), "outside the drive: {m:?}");
    crate::live::tests::edit(&w.app, &plain, &mut stays, "cell.set", input);
    let m = crate::live::tests::next(&mut stays);
    assert!(!matches!(m, starsheets_sync::ToClient::NoAccess { .. }), "the one beside it stays open: {m:?}");
    assert_eq!((role(&secret), role(&plain)), (Role::None, Role::Owner), "asked again");
}

/// Shares the owner made on the second copy while in the drive (by name, and for anyone with the
/// link) tell someone outside it nothing: not the list, not the notices, not Photos.
#[tokio::test]
async fn a_share_on_a_drives_part_of_a_second_copy_names_it_to_no_outsider() {
    let w = world().await;
    let copy = second_copy(&w);
    owner_in(&w, Some("viewer")).await;
    boss_gets(&w, "/api/files").await;
    for (dir, body) in [
        (copy.as_str(), json!({"people": {w.bob_is.as_str(): "edit"}, "link": "view"})),
        ("Elsewhere/ann/Box", json!({"people": {w.bob_is.as_str(): "edit"}})),
    ] {
        let r = boss_posts(&w, &format!("/api/folders/sharing?path={}", enc(dir)), body).await;
        assert_eq!(r.status, 200, "{dir}: {}", r.json);
    }
    let bob = w.user(&w.bob_is);
    let roots = || {
        let a = Access::new(&w.app.store, true, Some(&bob));
        (a.shared_roots().0, a.reachable_roots().0)
    };
    let asks = ["/api/files", "/api/share-notices", "/api/photos/shared"];
    let bob_gets = async |uri: &str| {
        let r = w.ask("GET", uri, &w.bob, vec![]).await;
        assert_eq!(r.status, 200, "{uri}: {}", r.json);
        r
    };
    let outside = vec!["Elsewhere/ann/Box".to_string(), "ann/Box".to_string()];
    assert_eq!(roots(), (outside.clone(), outside), "what is shared with bob");
    for uri in asks {
        w.quiet(&bob_gets(uri).await, uri);
    }
    let told = bob_gets("/api/share-notices").await.json;
    assert_eq!(told["notices"].as_array().unwrap().len(), 2, "ann/Box and the copy's Box: {told}");

    // Control: in the drive, bob gets the share like any other.
    w.members(json!([["ann", "manager"], [w.bob_is, "viewer"]])).await;
    let (shared, reached) = roots();
    assert!(shared.contains(&copy) && reached.contains(&copy), "control: {shared:?} {reached:?}");
    assert!(w.named(&bob_gets("/api/share-notices").await.json.to_string()).is_some(), "control: and is told of it");
}

/// A job of the owner's own, run in the second copy while they were in the drive.
#[tokio::test]
async fn the_owners_old_jobs_in_a_second_copy_stop_naming_the_drive() {
    let w = world().await;
    let copy = second_copy(&w);
    let file = format!("{SECRET}.csv");
    std::fs::write(w.app.store.full(&copy).join(&file), b"a,1\n").unwrap();
    crate::listcache::changed();
    owner_in(&w, Some("viewer")).await;
    boss_gets(&w, "/api/files").await;
    let to = format!("Elsewhere/+{}", w.drive);
    let job = boss_moves(&w, json!({"id": id_at(&w, &format!("{copy}/{file}")), "folder": to})).await;
    let url = format!("/api/files/batch/{job}");
    let r = boss_gets(&w, &url).await;
    assert!(r.json["moved"] == json!(1) && w.named(&r.json.to_string()).is_some(), "control: in the drive: {}", r.json);
    owner_in(&w, None).await;
    w.quiet(&boss_gets(&w, &url).await, "the owner's own job");
}

/// What the rule costs a list of 20,000 files, in ordinary folders and in a folder of ann's whose
/// name looks like a drive's: asked for every file and folder of the view, and the read of whose
/// spaces there are, beside the whole view and the whole reply. Prints; run by hand.
#[tokio::test]
#[ignore = "a measurement"]
async fn bench_the_rule_on_20000_files() {
    for lookalike in [false, true] {
        let w = world().await;
        let top = if lookalike { "ann/+202612".to_string() } else { format!("{}/Years", w.boss_is) };
        for i in 0..20_000 {
            let dir = w.app.store.full(&format!("{top}/Year {}/Month {}", i % 20, i % 240));
            if i < 240 {
                std::fs::create_dir_all(&dir).unwrap();
            }
            std::fs::write(dir.join(format!("Picture {i}.txt")), b"x").unwrap();
        }
        crate::listcache::changed();
        let list = boss_gets(&w, "/api/files").await.json;
        let shown = list["files"].as_array().unwrap().iter().filter(|f| f["folder"].as_str().is_some_and(|f| f.starts_with(&top))).count();
        assert_eq!(shown, 20_000, "every one with its folder");
        let user = w.user(&w.boss_is);
        let mut ms: [Vec<f64>; 4] = Default::default();
        let took = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1000.0;
        for _ in 0..30 {
            let t = std::time::Instant::now();
            let a = Access::new(&w.app.store, true, Some(&user));
            ms[0].push(took(t));
            let t = std::time::Instant::now();
            let hidden = a.file_paths.values().chain(a.folder_ids.keys()).filter(|p| a.unseen_drive(p).is_some()).count();
            ms[1].push(took(t));
            assert!(hidden > 0, "the drive's own folder");
            let t = std::time::Instant::now();
            assert!(crate::driveview::homes(&w.app.store).contains("ann"));
            ms[2].push(took(t));
            crate::listcache::changed();
            let t = std::time::Instant::now();
            boss_gets(&w, "/api/files").await;
            ms[3].push(took(t));
        }
        for (what, mut all) in ["whole view", "the rule on every path", "whose spaces", "GET /api/files"].into_iter().zip(ms) {
            all.sort_by(f64::total_cmp);
            eprintln!("BENCH {top} {what}: {:.3} ms ({:.3}-{:.3}) N={}", all[15], all[7], all[22], all.len());
        }
    }
}
