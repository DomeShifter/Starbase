//! Card 694: what a removed account leaves goes into the files and the Bin of the owner who removes
//! it, also after a stop in between, and its jobs end with it.

use serde_json::{Value, json};

use crate::failed_read_moves_tests::{W, enc, ok, world};
use crate::tests::{Got, cookie_of, post, send};
use crate::{auth, removal, spaces, starter};

async fn sign_in(w: &W, who: &str) -> String {
    cookie_of(&post(&w.app, &w.ip, "/api/login", "", json!({"username": who, "password": "longpassword"})).await)
}

/// A file of theirs in their Bin: its id and its name there.
async fn binned(w: &W, who: &str, cookie: &str, name: &str) -> (String, String) {
    let r = send(&w.app, &w.ip, "POST", &format!("/api/files?name={name}&as_is=1&folder={who}"), cookie, &[], who.as_bytes().to_vec()).await;
    ok(&r, "upload");
    let id = r.json["id"].as_str().unwrap().to_string();
    ok(&w.call("DELETE", &format!("/api/files/{id}"), cookie).await, "to the Bin");
    let (key, _) = of(w, &id).expect("in the Bin");
    (id, key.split_once('/').unwrap().1.to_string())
}

/// The Bin's record of the file `id`.
fn of(w: &W, id: &str) -> Option<(String, Value)> {
    w.record("bin.json").into_iter().find(|(_, r)| r["files"][""] == *id)
}

fn is(w: &W, path: &str) -> bool {
    w.app.store.full(path).symlink_metadata().is_ok()
}

async fn put_away(w: &W, name: &str, who: &str) -> Got {
    w.call("POST", &format!("/api/users/removal?folder={}", enc(name)), who).await
}

/// What waits at the top without an account, as an owner is told.
async fn waiting(w: &W) -> Value {
    w.call("GET", "/api/users/removal", &w.boss).await.json["folders"].clone()
}

async fn remove(w: &W) -> Got {
    w.call("DELETE", "/api/users?username=ann", &w.boss).await
}

/// Something open in the list of copies and moves.
fn job(w: &W, src: &str, target: &str) {
    let s = &w.app.store;
    let rec = json!({"kind": "copy", "src": src, "target": target, "state": "copying", "who": "bea"});
    crate::lockstat::as_request(|| s.save_json(&s.meta().join("transfers.json"), &json!({"j1": rec})).unwrap());
}

/// The Bin comes along: free names, the picture's .xmp, the old id, and Restore puts it back
/// into the folder their files are in now.
#[tokio::test]
async fn their_bin_comes_into_the_owners_bin() {
    let w = world().await;
    let ann = sign_in(&w, "ann").await;
    let (his, name) = binned(&w, "boss", &w.boss, "old.jpg").await;
    let (hers, same) = binned(&w, "ann", &ann, "old.jpg").await;
    assert_eq!(name, same, "both Bins have one of that name");
    let s = &w.app.store;
    std::fs::create_dir_all(s.full("ann/.bin/.sidecars")).unwrap();
    std::fs::write(s.full(&format!("ann/.bin/.sidecars/{name}.xmp")), "hers").unwrap();
    // Put there by hand: it has no record yet.
    std::fs::write(s.full("ann/.bin/by hand.txt"), "x").unwrap();

    let r = remove(&w).await;
    ok(&r, "removed");
    assert_eq!(r.json["folder"], "boss/Removed – ann");
    assert!(!w.record("bin.json").keys().any(|k| k.starts_with("ann/")), "nothing under the old name");
    assert!(!is(&w, "boss/Removed – ann/.bin/by hand.txt") && is(&w, "boss/.bin/by hand.txt"), "it doesn't stay in the folder");
    let (key, rec) = of(&w, &hers).expect("her file is in a Bin");
    let new = key.strip_prefix("boss/").expect("the owner's");
    assert_eq!((&rec["original"], &rec["bin"]), (&json!("boss/Removed – ann/old.jpg"), &json!("boss/.bin")));
    assert_eq!(std::fs::read(s.full(&format!("boss/.bin/{new}"))).unwrap(), b"ann");
    assert_eq!(std::fs::read(s.full(&format!("boss/.bin/{name}"))).unwrap(), b"boss", "his own is untouched");
    assert_eq!(std::fs::read_to_string(s.full(&format!("boss/.bin/.sidecars/{new}.xmp"))).unwrap(), "hers");
    assert_eq!(of(&w, &his).unwrap().0, format!("boss/{name}"));

    ok(&w.call("POST", &format!("/api/bin/restore?name={}", enc(new)), &w.boss).await, "put back");
    assert_eq!(w.record("index.json").get(&hers), Some(&json!("boss/Removed – ann/old.jpg")), "with its old id");
}

/// What can't move stays where it is and is named, the rest moves, and the folder waits: an owner
/// is told about it. "Put away" ends it, whether that is mended by then or not: what still can't
/// move goes along inside the folder, hidden, and the answer says which it is and where.
#[tokio::test]
async fn what_cant_move_is_named_and_waits() {
    for mended in [true, false] {
        let w = world().await;
        let ann = sign_in(&w, "ann").await;
        let (stuck, name) = binned(&w, "ann", &ann, "stuck.jpg").await;
        let (free, _) = binned(&w, "ann", &ann, "free.csv").await;
        let s = &w.app.store;
        std::fs::create_dir_all(s.full("ann/.bin/.sidecars")).unwrap();
        std::fs::write(s.full(&format!("ann/.bin/.sidecars/{name}.xmp")), "hers").unwrap();
        std::fs::create_dir_all(s.full("boss/.bin")).unwrap();
        std::fs::write(s.full("boss/.bin/.sidecars"), "in the way").unwrap();
        let stays = format!("boss/Removed – ann/.bin/{name}");
        let r = remove(&w).await;
        assert!(r.status >= 400 && r.json["error"].as_str().is_some_and(|e| e.contains("stuck.jpg")), "named: {} {}", r.status, r.json);
        assert!(is(&w, &format!("ann/.bin/{name}")) && is(&w, "ann/Trip/a.csv"), "it waits where it was");
        assert_eq!(of(&w, &stuck).unwrap().0, format!("ann/{name}"), "with its record");
        assert!(of(&w, &free).unwrap().0.starts_with("boss/"), "the rest moved");
        assert_eq!(waiting(&w).await, json!(["ann"]));
        if mended {
            std::fs::remove_file(s.full("boss/.bin/.sidecars")).unwrap();
        }
        let r = put_away(&w, "ann", &w.boss).await;
        ok(&r, "put away");
        w.landed("boss/Removed – ann/Trip");
        assert_eq!((is(&w, &stays), of(&w, &stuck).is_some()), (!mended, mended), "in the folder, or in the owner's Bin");
        assert_eq!(r.json["stayed"], if mended { json!([]) } else { json!([stays]) }, "and that is said");
        let said = r.json["message"].as_str().unwrap_or_default();
        assert!(r.json.get("albums_message").is_none(), "nothing about albums: {}", r.json);
        assert_eq!(
            said.contains("stuck.jpg") && said.contains("hidden folder .bin in \u{201c}boss/Removed – ann\u{201d}"),
            !mended,
            "in words: {said}"
        );
        if mended {
            assert_eq!(r.json["bin_to"], json!(["boss"]), "who has it now");
        }
        assert_eq!((waiting(&w).await, is(&w, "ann")), (json!([]), false));
        new_ann(&w).await;
    }
}

/// The name is free again, and whoever gets it starts empty.
async fn new_ann(w: &W) {
    ok(&post(&w.app, &w.ip, "/api/users", &w.boss, json!({"username": "ann", "name": "New", "password": "longpassword"})).await, "a new ann");
    assert!(!is(w, "ann/Trip"), "she starts empty");
}

/// A record from an earlier try says where its item goes, but the owner has something of their own
/// there by now: both stay, each with its record.
#[tokio::test]
async fn an_old_try_takes_nothing_of_the_owners() {
    let w = world().await;
    let ann = sign_in(&w, "ann").await;
    let (his, name) = binned(&w, "boss", &w.boss, "old.jpg").await;
    let (hers, _) = binned(&w, "ann", &ann, "old.jpg").await;
    let s = &w.app.store;
    let mut bins = w.record("bin.json");
    bins[&format!("ann/{name}")]["goes_to"] = json!(format!("boss/{name}"));
    crate::lockstat::as_request(|| s.save_json(&s.meta().join("bin.json"), &Value::Object(bins))).unwrap();
    ok(&remove(&w).await, "removed");
    assert_eq!(of(&w, &his).expect("his record").0, format!("boss/{name}"));
    let (key, _) = of(&w, &hers).expect("her record");
    let (space, new) = key.split_once('/').unwrap();
    assert_eq!((space, new != name), ("boss", true), "{key}");
    assert_eq!(std::fs::read(s.full(&format!("boss/.bin/{new}"))).unwrap(), b"ann");
    assert_eq!(std::fs::read(s.full(&format!("boss/.bin/{name}"))).unwrap(), b"boss");
}

/// One of the server's lists couldn't be cleared: her folder is with the owner, and her name is still
/// listed, so that the rest can be done once that list is mended.
#[tokio::test]
async fn a_name_that_is_not_free_yet_is_listed() {
    let w = world().await;
    let path = w.app.store.meta().join("commenting.json");
    std::fs::write(&path, "{\"cut").unwrap();
    crate::store::forget_kept(&path);
    let r = remove(&w).await;
    assert!(r.status >= 400, "{}", r.json);
    w.landed("boss/Removed – ann/Trip");
    assert_eq!(waiting(&w).await, json!(["ann"]));
    assert!(put_away(&w, "ann", &w.boss).await.status >= 400, "not mended yet");
    // Also after a restart.
    crate::lockstat::as_request(|| crate::start::finish_stopped(&w.app.store));
    assert_eq!(waiting(&w).await, json!(["ann"]));
    std::fs::remove_file(&path).unwrap();
    crate::store::forget_kept(&path);
    ok(&put_away(&w, "ann", &w.boss).await, "the rest");
    assert_eq!(waiting(&w).await, json!([]));
    w.landed("boss/Removed – ann/Trip");
    new_ann(&w).await;
}

/// The folder came, the rest waits: wherever the owner puts the folder meanwhile, the note of it follows, and
/// a rename that can't be noted is refused with everything as it was.
#[tokio::test]
async fn the_note_follows_the_folder() {
    let w = world().await;
    let path = w.app.store.meta().join("commenting.json");
    std::fs::write(&path, "{\"cut").unwrap();
    crate::store::forget_kept(&path);
    assert!(remove(&w).await.status >= 400);
    let noted = |at: &str| {
        let is = w.record("unfinished-removals.json")["ann"].clone();
        assert_eq!(is, at);
        w.landed(&format!("{at}/Trip"));
    };
    noted("boss/Removed – ann");
    let go = async |call: &str| w.call("POST", &format!("/api/{call}"), &w.boss).await;
    for name in ["Kept", "Other"] {
        ok(&go(&format!("folders?path=boss&name={name}")).await, "a folder");
    }
    let before = w.picture();
    w.block("unfinished-removals.json");
    assert!(go(&format!("folders/rename?path={}&name=Old", enc("boss/Removed – ann"))).await.status >= 400);
    w.unblock("unfinished-removals.json");
    assert!(before == w.picture(), "as it was");
    noted("boss/Removed – ann");
    ok(&go(&format!("folders/rename?path={}&name=Old", enc("boss/Removed – ann"))).await, "a rename");
    noted("boss/Old");
    ok(&go("folders/move?path=boss%2FOld&to=boss%2FKept").await, "a move");
    noted("boss/Kept/Old");
    ok(&go("folders/rename?path=boss%2FKept&name=Safe").await, "the folder around it");
    noted("boss/Safe/Old");
    ok(&go("folders/move?path=boss%2FSafe%2FOld&to=boss").await, "back");
    noted("boss/Old");
    // From the Bin: under its own name, under another one, and with many others.
    for (round, taken) in [false, true, true].into_iter().enumerate() {
        let at = w.record("unfinished-removals.json")["ann"].as_str().unwrap().to_string();
        ok(&w.call("DELETE", &format!("/api/folders?path={}", enc(&at)), &w.boss).await, "to the Bin");
        let key = w.record("bin.json").iter().find(|(_, rec)| rec["original"] == *at).unwrap().0.clone();
        let name = key.strip_prefix("boss/").unwrap();
        assert_eq!(w.record("unfinished-removals.json")["ann"], format!("boss/.bin/{name}"));
        if taken {
            ok(&go(&format!("folders?path=boss&name={}", at.strip_prefix("boss/").unwrap().replace(' ', "%20"))).await, "another one there");
        }
        if round < 2 {
            ok(&go(&format!("bin/restore?name={}", enc(name))).await, "put back");
        } else {
            let job = post(&w.app, &w.ip, "/api/files/batch", &w.boss, json!({"op": "restore", "items": [name]})).await;
            let uri = format!("/api/files/batch/{}", job.json["job"].as_str().unwrap());
            for _ in 0..500 {
                if w.call("GET", &uri, &w.boss).await.json["state"] != "running" {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }
        let now = w.record("folders.json").values().find(|p| p.as_str().is_some_and(|p| p.ends_with("/Trip"))).unwrap().clone();
        let now = now.as_str().unwrap().strip_suffix("/Trip").unwrap().to_string();
        assert_eq!(now != at, taken, "round {round}: {at} is at {now}");
        noted(&now);
    }
    // A damaged note stops nobody's rename.
    let note = w.app.store.meta().join("unfinished-removals.json");
    std::fs::write(&note, "{\"cut").unwrap();
    crate::store::forget_kept(&note);
    ok(&go("folders/rename?path=boss%2FOther&name=New").await, "a rename");
    assert_eq!(std::fs::read(&note).unwrap(), b"{\"cut", "kept as it is");
}

/// The server stops after each step in turn. Pressing again (Remove while the account is there,
/// then "put away") ends it the same way each time: every file once, with its id, its share and its
/// older version, nothing under the old name, and a new account of that name starts empty.
#[tokio::test]
async fn a_stop_after_any_step_loses_nothing() {
    let mut stops = 0;
    for step in 1.. {
        assert!(step < 40);
        let w = world().await;
        let ann = sign_in(&w, "ann").await;
        let (id, name) = binned(&w, "ann", &ann, "old.jpg").await;
        let s = &w.app.store;
        std::fs::create_dir_all(s.full("ann/.bin/.sidecars")).unwrap();
        std::fs::write(s.full(&format!("ann/.bin/.sidecars/{name}.xmp")), "hers").unwrap();
        for text in [b"b\n", b"a\n"] {
            let save = send(&w.app, &w.ip, "PUT", &format!("/api/files/{}", w.file), &ann, &[("if-match", "*")], text.to_vec()).await;
            ok(&save, "another version");
        }
        let versions = async |who: &str| {
            let list = w.call("GET", &format!("/api/files/{}/versions", w.file), who).await.json;
            list.as_array().into_iter().flatten().map(|v| v["v"].clone()).collect::<Vec<_>>()
        };
        let had = versions(&ann).await;
        assert_eq!(had.len(), 2, "{had:?}");
        let ask = removal::Ask { by: "boss", id: None, end_links: false };
        let stopped = crate::store::stopped_at(step, || {
            crate::lockstat::as_request(|| spaces::remove(s, "ann", &ask)).expect("removed");
        });
        // The server starts again, then its first walk brings the lists in line with the disk.
        crate::lockstat::as_request(|| crate::start::finish_stopped(s));
        crate::lockstat::as_request(|| s.synced_index().and_then(|_| s.synced_folders())).unwrap();
        if crate::lockstat::as_request(|| auth::users(s).iter().any(|u| u.username == "ann")) {
            ok(&remove(&w).await, "again");
        }
        for name in waiting(&w).await.as_array().expect("a list").clone() {
            ok(&put_away(&w, name.as_str().unwrap(), &w.boss).await, "put away");
        }
        assert!(!is(&w, "ann"), "step {step}: nothing waits");
        assert_eq!(std::fs::read(s.full("boss/Removed – ann/Trip/a.csv")).unwrap(), b"a\n", "step {step}");
        w.landed("boss/Removed – ann/Trip");
        assert_eq!(versions(&w.boss).await, had, "step {step}: its versions");
        ok(&w.call("GET", "/api/bin?space=boss", &w.boss).await, "the Bin");
        let (key, _) = of(&w, &id).unwrap_or_else(|| panic!("step {step}: the Bin's record is lost"));
        let new = key.strip_prefix("boss/").unwrap_or_else(|| panic!("step {step}: {key}"));
        assert_eq!(std::fs::read(s.full(&format!("boss/.bin/{new}"))).unwrap(), b"ann", "step {step}");
        assert!(is(&w, &format!("boss/.bin/.sidecars/{new}.xmp")), "step {step}: its .xmp");
        assert_eq!(w.record("bin.json").values().filter(|r| r["files"][""] == *id).count(), 1, "step {step}: once");
        new_ann(&w).await;
        if !stopped {
            break;
        }
        stops += 1;
    }
    assert!(stops >= 5, "only {stops} steps");
}

/// The lists can't be saved: the folder and both lists are as they were, and the next try works.
#[tokio::test]
async fn a_list_that_cant_be_saved_puts_the_folder_back() {
    for file in ["index.json", "folders.json"] {
        let w = world().await;
        let s = &w.app.store;
        crate::lockstat::as_request(|| s.synced_index().and_then(|_| s.synced_folders())).unwrap();
        let before = (w.record("index.json"), w.record("folders.json"));
        w.block(file);
        let r = remove(&w).await;
        w.unblock(file);
        assert!(r.status >= 400, "{file}: {}", r.json);
        assert!(is(&w, "ann/Trip/a.csv") && !is(&w, "boss/Removed – ann"), "{file}: the folder is back");
        assert_eq!((w.record("index.json"), w.record("folders.json")), before, "{file}: so are the lists");
        ok(&put_away(&w, "ann", &w.boss).await, "the next try");
        assert_eq!(w.record("index.json").get(&w.file), Some(&json!("boss/Removed – ann/Trip/a.csv")), "with its id");
    }
}

/// While something is copied or moved out of or into their folder, nobody is removed.
#[tokio::test]
async fn a_running_copy_or_move_is_waited_for() {
    let w = world().await;
    for (src, target) in [("ann/Trip", "bea/Trip"), ("bea/x", "ann/x")] {
        job(&w, src, target);
        let before = w.picture();
        let r = remove(&w).await;
        assert!(r.status == 409 && r.json["error"].as_str().is_some_and(|e| e.contains("copied or moved")), "{} {}", r.status, r.json);
        assert!(before == w.picture(), "nothing changed");
    }
    // A damaged list is an error.
    let path = w.app.store.meta().join("transfers.json");
    std::fs::write(&path, "{\"cut").unwrap();
    crate::store::forget_kept(&path);
    let r = remove(&w).await;
    assert!(r.status == 400 && r.json["error"].as_str().is_some_and(|e| e.contains("transfers.json")), "{} {}", r.status, r.json);
    assert!(is(&w, "ann/Trip/a.csv"), "she is still there");
    std::fs::remove_file(&path).unwrap();
    crate::store::forget_kept(&path);
    job(&w, "bea/x", "boss/x");
    ok(&remove(&w).await, "somebody else's doesn't matter");
}

/// A job belongs to the account that started it, by its id, and ends with it.
#[tokio::test]
async fn a_job_ends_with_the_account() {
    let w = world().await;
    let s = &w.app.store;
    let rec = crate::lockstat::as_request(|| json!({"who": "ann", "account": auth::account_id(s, "ann")}));
    let may = |rec: &Value| {
        crate::lockstat::as_request(|| {
            let who = starter::Starter::of(s, rec);
            (who.may_bin("x", "ann/x.csv").is_ok(), who.may_move("x", "ann/x.csv", "ann/A").is_ok())
        })
    };
    assert_eq!(may(&rec), (true, true));
    assert_eq!(may(&json!({"who": "ann", "account": "another"})), (false, false), "a new account of that name");
    ok(&remove(&w).await, "removed");
    assert_eq!(may(&rec), (false, false));
}

/// A request belongs to the account that sent it, by its id: after the removal it is asked to sign in.
#[tokio::test]
async fn a_request_ends_with_the_account() {
    let w = world().await;
    let me = crate::lockstat::as_request(|| auth::users(&w.app.store).into_iter().find(|u| u.username == "ann")).unwrap();
    let late = async || {
        let p = ["files".to_string()];
        crate::gate::gate(&w.app, "GET", &p, Default::default(), Some(me.clone()), b"").await.map(drop).map_err(|r| r.status().as_u16())
    };
    assert_eq!(late().await, Ok(()));
    ok(&remove(&w).await, "removed");
    assert_eq!(late().await, Err(401));
    assert!(!is(&w, "ann"), "no folder");
    // Accounts are told apart by when they were made, to the second, or by their id.
    ok(&post(&w.app, &w.ip, "/api/users", &w.boss, json!({"username": "ann", "name": "New", "password": "longpassword"})).await, "a new ann");
    assert_eq!(late().await, Err(401));
}

/// "Put away" is for owners, and only for a folder that was somebody's and has no account now.
#[tokio::test]
async fn only_a_folder_without_an_account_is_put_away() {
    let w = world().await;
    let ann = sign_in(&w, "ann").await;
    let drive = post(&w.app, &w.ip, "/api/drives", &ann, json!({"name": "Team"})).await;
    let drive = format!("+{}", drive.json["id"].as_str().unwrap());
    let s = &w.app.store;
    // Somebody's from an older version, and two that never were.
    std::fs::create_dir_all(s.full("old/Trip")).unwrap();
    std::fs::write(s.full("old/Trip/b.csv"), "b").unwrap();
    std::fs::create_dir_all(s.full("empty")).unwrap();
    std::fs::create_dir_all(s.full("lost+found/x")).unwrap();
    crate::lockstat::as_request(|| s.synced_index().unwrap());
    assert_eq!(waiting(&w).await, json!(["old"]));
    let before = w.picture();
    for name in ["ann", "boss", &drive, ".starsheets", "empty", "lost+found", "nobody", "", "..", "old/Trip", "ann/../old"] {
        let r = put_away(&w, name, &w.boss).await;
        assert!((400..500).contains(&r.status) && r.json["error"].is_string(), "{name:?}: {} {}", r.status, r.json);
    }
    assert_eq!(put_away(&w, "old", &ann).await.status, 403, "a member");
    assert_eq!(w.call("GET", "/api/users/removal", &ann).await.status, 403, "a member");
    assert!(before == w.picture(), "nothing changed");
    let r = put_away(&w, "old", &w.boss).await;
    ok(&r, "put away");
    assert_eq!((&r.json["folder"], is(&w, "boss/Removed – old/Trip/b.csv")), (&json!("boss/Removed – old"), true));
    let after = w.picture();
    assert_eq!(put_away(&w, "old", &w.boss).await.status, 404, "there is nothing left to do");
    assert!(after == w.picture(), "twice is safe");
}

/// One drive that can't be read is named; what is known is still told, and the removal works and
/// says that it went on without that drive.
#[tokio::test]
async fn a_damaged_drive_is_named_and_stops_nothing() {
    let w = world().await;
    let ann = sign_in(&w, "ann").await;
    let mut ids = Vec::new();
    for name in ["Team", "Other"] {
        ids.push(post(&w.app, &w.ip, "/api/drives", &ann, json!({ "name": name })).await.json["id"].as_str().unwrap().to_string());
    }
    let folder = format!("+{}", ids[1]);
    std::fs::write(w.app.store.full(&folder).join(".drive.json"), "{\"cut").unwrap();
    let said = w.call("GET", "/api/users/removal?username=ann", &w.boss).await;
    assert_eq!((said.status, &said.json["drives"], &said.json["drives_unread"]), (200, &json!(1), &json!([folder])), "{}", said.json);
    ok(&remove(&w).await, "removed");
    let log = std::fs::read_to_string(w.app.store.meta().join("log.txt")).unwrap();
    assert!(log.lines().any(|l| l.contains("ann") && l.contains(&folder)), "{log}");
    let feed = crate::drive_activity::read(&w.app.store, &ids[1]);
    assert!(feed.iter().any(|l| l["by"] == "ann" && l["reason"] == "account"), "{feed:?}");
}

/// What can't leave the Bin stays deleted for everybody after "put away", stopped after any step, and
/// the name is free.
#[tokio::test]
async fn what_stays_in_a_bin_stays_deleted() {
    // Also when it is asked for again without a start in between.
    for (step, start) in (1..).flat_map(|step| [(step, true), (step, false)]) {
        let w = world().await;
        let ann = sign_in(&w, "ann").await;
        let bea = sign_in(&w, "bea").await;
        let s = &w.app.store;
        let r = send(&w.app, &w.ip, "POST", "/api/files?name=stuck.jpg&as_is=1&folder=ann", &ann, &[], b"ann".to_vec()).await;
        let stuck = r.json["id"].as_str().unwrap().to_string();
        let to = json!({"people": {"bea": "view"}, "public": {"on": true}});
        ok(&post(&w.app, &w.ip, &format!("/api/files/{stuck}/sharing"), &ann, to).await, "shared");
        let token = crate::publiclink::describe(s, &stuck)["token"].as_str().unwrap().to_string();
        let opens = async || {
            let hers = w.call("GET", &format!("/api/files/{stuck}"), &bea).await.status;
            (hers, w.call("GET", &format!("/api/public/{token}"), "").await.status)
        };
        assert_eq!(opens().await, (200, 200), "both open it");
        ok(&w.call("DELETE", &format!("/api/files/{stuck}"), &ann).await, "to the Bin");
        let name = of(&w, &stuck).unwrap().0.split_once('/').unwrap().1.to_string();
        std::fs::create_dir_all(s.full("ann/.bin/.sidecars")).unwrap();
        std::fs::write(s.full(&format!("ann/.bin/.sidecars/{name}.xmp")), "hers").unwrap();
        std::fs::create_dir_all(s.full("boss/.bin")).unwrap();
        std::fs::write(s.full("boss/.bin/.sidecars"), "in the way").unwrap();
        assert!(remove(&w).await.status >= 400);
        let stopped = crate::store::stopped_at(step, || {
            crate::lockstat::as_request(|| spaces::retire_to(s, "ann", "boss", true)).expect("put away");
        });
        let moved = is(&w, "boss/Removed – ann") && w.record("unfinished-removals.json").contains_key("ann");
        if start {
            crate::lockstat::as_request(|| crate::start::finish_stopped(s));
            let log = std::fs::read_to_string(s.meta().join("log.txt")).unwrap_or_default();
            assert_eq!(log.contains("couldn't be moved out of their Bin"), moved, "step {step}: the start says it: {log}");
        } else {
            let away = crate::lockstat::as_request(|| spaces::retire_to(s, "ann", "boss", true)).expect("again");
            assert_eq!(away.stayed.is_empty(), away.folder.is_none(), "step {step}: it says that something stayed");
        }
        crate::lockstat::as_request(|| s.synced_index().and_then(|_| s.synced_folders())).unwrap();
        let closed = |now: (u16, u16)| now.0 >= 400 && now.1 >= 400;
        assert!(closed(opens().await), "step {step}: nobody opens it");
        if waiting(&w).await != json!([]) {
            ok(&put_away(&w, "ann", &w.boss).await, "again");
        }
        crate::lockstat::as_request(|| crate::start::finish_stopped(s));
        crate::lockstat::as_request(|| s.synced_index().and_then(|_| s.synced_folders())).unwrap();
        assert!(closed(opens().await), "step {step}: nor after another start");
        w.landed("boss/Removed – ann/Trip");
        let stays = format!("boss/Removed – ann/.bin/{name}");
        assert_eq!(std::fs::read(s.full(&stays)).unwrap_or_default(), b"ann", "step {step}");
        assert!(w.record("index.json").get(&stuck).is_none() && of(&w, &stuck).is_none(), "step {step}: in no list");
        new_ann(&w).await;
        if !stopped {
            assert!(step > 3, "it was stopped: {step}");
            break;
        }
    }
}

/// A move of many files that a stop cut off waits in the same folder: the start brings the lists in
/// line first, so that the move finds the file at its new place and lets it be.
#[tokio::test]
async fn a_cut_off_move_in_the_folder_changes_nothing() {
    for step in 1.. {
        let w = world().await;
        let s = &w.app.store;
        std::fs::create_dir_all(s.full("boss/Box")).unwrap();
        let mut pending = serde_json::Map::new();
        pending.insert(w.file.clone(), json!(["ann/Trip/a.csv", "boss/Box/a.csv"]));
        let rec = json!({
            "op": "move", "who": "boss", "state": "running", "created": crate::store::now() as i64, "ids": [w.file], "next": 0, "chunk": true,
            "pending": pending, "moves": {}, "results": {}, "failed": {}, "refused": {}
        });
        crate::lockstat::as_request(|| s.save_json(&s.meta().join("batches.json"), &json!({ "b1": rec }))).unwrap();
        let ask = removal::Ask { by: "boss", id: None, end_links: false };
        let stopped = crate::store::stopped_at(step, || {
            crate::lockstat::as_request(|| spaces::remove(s, "ann", &ask)).expect("removed");
        });
        assert!(stopped, "it never stopped between the folder and the lists");
        if is(&w, "ann") || w.record("index.json").get(&w.file) != Some(&json!("ann/Trip/a.csv")) {
            continue;
        }
        // The empty file that kept the name, not walked yet: only the order keeps the id from going to it.
        std::fs::write(s.full("boss/Box/a.csv"), "").unwrap();
        assert!(w.record("unfinished-removals.json").contains_key("ann") && w.record("batches.json").contains_key("b1"), "both records");
        crate::lockstat::as_request(|| crate::start::finish_stopped(s));
        crate::lockstat::as_request(|| s.synced_index().and_then(|_| s.synced_folders())).unwrap();
        w.landed("boss/Removed – ann/Trip");
        let job = &w.record("batches.json")["b1"];
        assert!(job["results"].as_object().is_none_or(|r| r.is_empty()) && job["pending"].is_null(), "nothing moved: {job}");
        assert_eq!(waiting(&w).await, json!([]));
        break;
    }
}

/// A picture from their Locked that is in their Bin has a neutral name in the owner's Bin, and stays
/// locked when it is put back.
#[tokio::test]
async fn a_locked_picture_gets_a_neutral_name() {
    let w = world().await;
    let ann = sign_in(&w, "ann").await;
    let r = send(&w.app, &w.ip, "POST", "/api/files?name=private.jpg&as_is=1&folder=ann%2FTrip", &ann, &[], b"ann".to_vec()).await;
    let id = r.json["id"].as_str().unwrap().to_string();
    // Deleted from Locked: in the Bin, and still on that list.
    ok(&w.call("DELETE", &format!("/api/files/{id}"), &ann).await, "to the Bin");
    let s = &w.app.store;
    crate::lockstat::as_request(|| s.save_json(&s.meta().join("locked.json"), &json!({"files": {id.clone(): "ann"}}))).unwrap();
    let (_, open) = binned(&w, "ann", &ann, "open.jpg").await;
    ok(&remove(&w).await, "removed");
    let rows = w.call("GET", "/api/bin", &w.boss).await.json;
    assert!(rows.to_string().contains("A locked picture.jpg") && rows.to_string().contains(&open), "{rows}");
    assert!(!rows.to_string().contains("private"), "{rows}");
    let (key, rec) = of(&w, &id).unwrap();
    assert_eq!((key.as_str(), &rec["original"]), ("boss/A locked picture.jpg", &json!("boss/Removed – ann/Trip/A locked picture.jpg")));
    ok(&w.call("POST", &format!("/api/bin/restore?name={}", enc("A locked picture.jpg")), &w.boss).await, "put back");
    assert_eq!(w.record("index.json").get(&id), Some(&rec["original"]));
    assert!(w.call("GET", &format!("/api/files/{id}"), &w.boss).await.status >= 400, "and still locked");
}

/// Pictures of ann's that are in her Bin and on the Locked list, with their name as content.
async fn locked_and_binned(w: &W, ann: &str, names: [&str; 2]) -> Vec<String> {
    let (s, mut ids) = (&w.app.store, Vec::new());
    for name in names {
        let up = format!("/api/files?name={name}&as_is=1&folder=ann");
        let r = send(&w.app, &w.ip, "POST", &up, ann, &[], name.as_bytes().to_vec()).await;
        ids.push(r.json["id"].as_str().unwrap().to_string());
        ok(&w.call("DELETE", &format!("/api/files/{}", ids[ids.len() - 1]), ann).await, "to the Bin");
    }
    let list: serde_json::Map<String, Value> = ids.iter().map(|id| (id.clone(), json!("ann"))).collect();
    crate::lockstat::as_request(|| s.save_json(&s.meta().join("locked.json"), &json!({"files": list}))).unwrap();
    ids
}

/// Two at once, one with an .xmp, stopped after any step: two neutral names, the .xmp beside its
/// own picture, and both still locked once they are put back.
#[tokio::test]
async fn two_locked_pictures_come_whole() {
    for step in 1.. {
        let w = world().await;
        let ann = sign_in(&w, "ann").await;
        let ids = locked_and_binned(&w, &ann, ["private1.jpg", "private2.jpg"]).await;
        let s = &w.app.store;
        std::fs::create_dir_all(s.full("ann/.bin/.sidecars")).unwrap();
        std::fs::write(s.full("ann/.bin/.sidecars/private2.jpg.xmp"), "of 2").unwrap();
        let ask = removal::Ask { by: "boss", id: None, end_links: false };
        let stopped = crate::store::stopped_at(step, || {
            crate::lockstat::as_request(|| spaces::remove(s, "ann", &ask)).expect("removed");
        });
        crate::lockstat::as_request(|| crate::start::finish_stopped(s));
        crate::lockstat::as_request(|| s.synced_index().and_then(|_| s.synced_folders())).unwrap();
        if crate::lockstat::as_request(|| auth::users(s).iter().any(|u| u.username == "ann")) {
            ok(&remove(&w).await, "again");
        }
        if waiting(&w).await != json!([]) {
            ok(&put_away(&w, "ann", &w.boss).await, "put away");
        }
        let keys: Vec<String> = ids.iter().map(|id| of(&w, id).unwrap_or_else(|| panic!("step {step}: no record")).0).collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(sorted, ["boss/A locked picture (2).jpg", "boss/A locked picture.jpg"], "step {step}");
        for (n, key) in keys.iter().enumerate() {
            let name = key.strip_prefix("boss/").unwrap();
            assert_eq!(std::fs::read_to_string(s.full(&format!("boss/.bin/{name}"))).unwrap(), format!("private{}.jpg", n + 1), "step {step}");
            assert_eq!(is(&w, &format!("boss/.bin/.sidecars/{name}.xmp")), n == 1, "step {step}: the .xmp of {name}");
            ok(&w.call("POST", &format!("/api/bin/restore?name={}", enc(name)), &w.boss).await, "put back");
        }
        for (n, id) in ids.iter().enumerate() {
            let at = w.record("index.json")[id].as_str().unwrap().to_string();
            assert_eq!(std::fs::read_to_string(s.full(&at)).unwrap(), format!("private{}.jpg", n + 1), "step {step}: {at}");
            assert_eq!(std::fs::read_to_string(s.full(&format!("{at}.xmp"))).ok().as_deref(), (n == 1).then_some("of 2"), "step {step}: {at}");
            assert!(w.call("GET", &format!("/api/files/{id}"), &w.boss).await.status >= 400, "step {step}: locked");
        }
        if !stopped {
            assert!(step > 5, "it was stopped: {step}");
            break;
        }
    }
}

/// Those that can't leave the Bin are counted: in the removal's answer, in that of "put away" and
/// in the log.
#[tokio::test]
async fn locked_pictures_that_stay_are_counted() {
    let w = world().await;
    let ann = sign_in(&w, "ann").await;
    locked_and_binned(&w, &ann, ["private1.jpg", "private2.jpg"]).await;
    binned(&w, "ann", &ann, "open.jpg").await;
    let s = &w.app.store;
    std::fs::create_dir_all(s.full("ann/.bin/.sidecars")).unwrap();
    for name in ["private1.jpg", "private2.jpg", "open.jpg"] {
        std::fs::write(s.full(&format!("ann/.bin/.sidecars/{name}.xmp")), "x").unwrap();
    }
    std::fs::create_dir_all(s.full("boss/.bin")).unwrap();
    std::fs::write(s.full("boss/.bin/.sidecars"), "in the way").unwrap();
    let r = remove(&w).await;
    let away = put_away(&w, "ann", &w.boss).await;
    ok(&away, "put away");
    let log = std::fs::read_to_string(s.meta().join("log.txt")).unwrap();
    for told in [&r.json["error"], &away.json["message"], &away.json["stayed"], &json!(log)] {
        let told = told.to_string();
        assert!(told.contains("open.jpg") && told.contains("2 locked pictures") && !told.contains("private"), "{told}");
    }
}

/// The .xmp can't move, and by then the picture can't go back: it is in the owner's Bin, so its record
/// is there too. It isn't named as something that stayed, and a locked one is still locked when put back.
#[tokio::test]
async fn what_cant_go_back_keeps_its_new_record() {
    let w = world().await;
    let ann = sign_in(&w, "ann").await;
    let ids = locked_and_binned(&w, &ann, ["private1.jpg", "private2.jpg"]).await;
    let s = &w.app.store;
    std::fs::create_dir_all(s.full("ann/.bin/.sidecars")).unwrap();
    std::fs::write(s.full("ann/.bin/.sidecars/private1.jpg.xmp"), "x").unwrap();
    std::fs::create_dir_all(s.full("boss/.bin")).unwrap();
    std::fs::write(s.full("boss/.bin/.sidecars"), "in the way").unwrap();
    let ask = removal::Ask { by: "boss", id: None, end_links: false };
    crate::store::bin_handover::NO_WAY_BACK.set(true);
    let done = crate::lockstat::as_request(|| spaces::remove(s, "ann", &ask));
    crate::store::bin_handover::NO_WAY_BACK.set(false);
    assert_eq!(done.unwrap().folder.as_deref(), Some("boss/Removed – ann"));
    std::fs::remove_file(s.full("boss/.bin/.sidecars")).unwrap();
    for id in ids {
        let (key, _) = of(&w, &id).expect("its record");
        let name = key.strip_prefix("boss/").expect("with the owner");
        assert!(is(&w, &format!("boss/.bin/{name}")), "beside what it is of");
        ok(&w.call("POST", &format!("/api/bin/restore?name={}", enc(name)), &w.boss).await, "put back");
        assert!(w.call("GET", &format!("/api/files/{id}"), &w.boss).await.status >= 400, "still locked");
    }
}
