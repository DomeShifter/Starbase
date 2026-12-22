//! Card 407 slice 2: the server's OWNER, once out of a shared drive (or never in it), reads none of
//! its folder names either (D7, card 303). Each leak the review of slice 1 proved, through the real
//! route, with the owner IN the drive as the control: there everything reads as before.
//! A child of `drives_names_tests`, so it uses the same people and drive.

use super::*;

#[path = "drives_owner_sweep_tests.rs"]
mod sweep;

// Card 407 part 3: a second copy of the files.
#[path = "drives_copy_tests.rs"]
mod copies;
// Restoring from a backup.
#[path = "drives_restore_tests.rs"]
mod restore;

/// The server's owner in the drive with this role, or out of it.
async fn owner_in(w: &World, role: Option<&str>) {
    let mut list = vec![json!(["ann", "manager"]), json!(["cy", "viewer"]), json!(["eve", "editor"])];
    list.extend(role.map(|r| json!([w.boss_is, r])));
    w.members(Value::Array(list)).await;
}

async fn boss_gets(w: &World, uri: &str) -> Got {
    let r = w.ask("GET", uri, &w.boss, vec![]).await;
    assert_eq!(r.status, 200, "{uri}: {}", r.json);
    r
}

async fn boss_posts(w: &World, uri: &str, body: Value) -> Got {
    w.ask("POST", uri, &w.boss, serde_json::to_vec(&body).unwrap()).await
}

async fn boss_uploads(w: &World, folder: &str, name: &str) -> String {
    let uri = format!("/api/files?name={name}&as_is=1&folder={}", enc(folder));
    let up = send(&w.app, &w.ip, "POST", &uri, &w.boss, &[], b"b,1\n".to_vec()).await;
    up.json["id"].as_str().unwrap_or_else(|| panic!("upload {name}: {}", up.json)).to_string()
}

/// Asks `uri` as the server's owner until `done`.
async fn until(w: &World, uri: &str, done: impl Fn(&Value) -> bool) -> Value {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let r = boss_gets(w, uri).await;
        if done(&r.json) {
            return r.json;
        }
        assert!(std::time::Instant::now() < end, "{uri} never got there: {}", r.json);
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

fn ended(v: &Value) -> bool {
    matches!(v["state"].as_str(), Some("done" | "failed" | "cancelled"))
}

/// A mass Move of the server's owner, run to its end: the job.
async fn boss_moves(w: &World, item: Value) -> String {
    let r = boss_posts(w, "/api/files/batch", json!({"op": "move", "items": [item]})).await;
    let job = r.json["job"].as_str().unwrap_or_else(|| panic!("no job: {}", r.json)).to_string();
    until(w, &format!("/api/files/batch/{job}"), ended).await;
    job
}

/// M1: Photos is on for the drive folder; the owner's Photos status names it to members only.
#[tokio::test]
async fn photos_status_names_no_drive_folder_to_an_owner_outside() {
    let w = world().await;
    let svc = crate::photos::service(&w.app.store).expect("photos");
    svc.enable(&w.plans(), "ann").unwrap();
    svc.enable(&w.boss_is, &w.boss_is).unwrap();
    let watching = format!("inotify, with rescans for some folders (No space left on device about [\"/data/{}\"])", w.plans());
    svc.set_watching(&watching);
    owner_in(&w, Some("viewer")).await;
    let r = boss_gets(&w, "/api/photos/status").await;
    assert!(r.json["folders"].as_array().unwrap().contains(&json!(w.plans())), "control: in the drive: {}", r.json);
    assert_eq!(r.json["watching"], json!(watching), "control: in the drive");
    owner_in(&w, None).await;
    let r = boss_gets(&w, "/api/photos/status").await;
    w.quiet(&r, "Photos status");
    assert_eq!(r.json["folders"], json!([w.boss_is]), "the folders the owner may see stay, nothing blank");
    assert_eq!(r.json["watching"], json!("inotify, with rescans for some folders"));
    // An error about a folder of their own is told whole.
    let gone = format!("inotify, with rescans for some folders (gone about [\"/data/{}\"])", w.boss_is);
    svc.set_watching(&gone);
    let r = boss_gets(&w, "/api/photos/status").await;
    assert_eq!(r.json["watching"], json!(gone));
}

/// M2: what the owner's own jobs and uploads keep, after they were taken out of the drive.
#[tokio::test]
async fn the_owners_old_jobs_stop_naming_the_drive() {
    let w = world().await;
    owner_in(&w, Some("editor")).await;
    let (store, boss) = (&w.app.store, w.boss_is.as_str());
    let (own, named) = (boss_uploads(&w, boss, "Own.csv").await, boss_uploads(&w, boss, &format!("{SECRET}.csv")).await);
    let moved = boss_moves(&w, json!({"id": own, "folder": w.plans()})).await;
    // This one fails, and its reason names the file: "“ZZDRIVEPLANS.csv” has been moved ...".
    let refused = boss_moves(&w, json!({"id": named, "folder": w.plans(), "from": format!("{boss}/Elsewhere.csv")})).await;
    // One that has nothing to do with the drive, failing the same way.
    let plain = boss_uploads(&w, boss, "Plain.csv").await;
    assert!(boss_posts(&w, &format!("/api/folders?path={boss}&name=Mine"), json!({})).await.status < 300);
    let mine = boss_moves(&w, json!({"id": plain, "folder": format!("{boss}/Mine"), "from": format!("{boss}/Elsewhere.csv")})).await;
    // The drive folder itself, moved inside the drive as a transfer that a restart stopped.
    let other = w.ask("POST", &format!("/api/folders?path={}&name=Other", enc(&format!("+{}", w.drive))), &w.ann, vec![]).await;
    assert!(other.status < 300, "{}", other.json);
    let carried = move_as_job(store, &format!("folders/copy?path={}&to=+{}/Other&who={boss}", w.plans(), w.drive));
    let carried_url = format!("/api/transfers/{carried}");
    until(&w, &carried_url, ended).await;
    let mut rec = store.load_transfers()[&carried].clone();
    rec["message"] = json!(format!("The server restarted, so \u{201c}{SECRET}\u{201d} wasn't copied. Nothing was changed."));
    store.save_transfer(&carried, &rec).unwrap();
    let key = format!("{}/Up.csv:100:0~t.1", w.plans());
    let up = boss_posts(&w, &format!("/api/files/uploads?folder={}&name=Up.csv&size=100&key={}", enc(&w.plans()), enc(&key)), json!({})).await;
    let upload = up.json["upload"].as_str().unwrap_or_else(|| panic!("upload: {}", up.json)).to_string();

    let (moved_url, refused_url, mine_url) =
        (format!("/api/files/batch/{moved}"), format!("/api/files/batch/{refused}"), format!("/api/files/batch/{mine}"));
    let urls = [moved_url.as_str(), refused_url.as_str(), "/api/files/batch", carried_url.as_str(), "/api/transfers", "/api/files/uploads"];
    for url in urls {
        assert!(w.named(&boss_gets(&w, url).await.json.to_string()).is_some(), "control: in the drive, {url} names it");
    }
    let mine_before = boss_gets(&w, &mine_url).await.bytes;
    owner_in(&w, None).await;
    for url in urls {
        w.quiet(&boss_gets(&w, url).await, &format!("the owner, taken out of the drive: {url}"));
    }
    // The jobs are still there with how they ended, so the job bar can close them.
    let r = boss_gets(&w, &moved_url).await.json;
    assert_eq!((&r["state"], &r["moved"], &r["results"][0]["id"]), (&json!("done"), &json!(1), &json!(own)), "{r}");
    assert_eq!((&r["results"][0]["name"], &r["results"][0]["undo"]["as"]), (&json!(""), &json!("")), "what lies in the drive is not named: {r}");
    let r = boss_gets(&w, &refused_url).await.json;
    assert_eq!((&r["failed"][0]["id"], r["failed"][0]["why"].as_str().is_some_and(|s| !s.is_empty())), (&json!(named), true), "{r}");
    let r = boss_gets(&w, &carried_url).await.json;
    assert!(r["message"].as_str().is_some_and(|s| !s.is_empty()) && r["name"].as_str().is_some_and(|s| !s.is_empty()), "{r}");
    let r = boss_gets(&w, "/api/files/uploads").await.json;
    assert_eq!((&r["uploads"][0]["upload"], &r["uploads"][0]["name"]), (&json!(upload), &json!("Up.csv")), "{r}");
    let after = boss_gets(&w, &mine_url).await;
    assert!(after.json["failed"][0]["why"].as_str().is_some_and(|s| s.contains("Plain.csv")), "a reason about their own file stays: {}", after.json);
    assert_eq!(after.bytes, mine_before, "a job outside the drive is not touched");
}

/// Backups made for `w`'s server, one of them marked as damaged in `lost`: its id.
pub(super) async fn backed_up(w: &World, lost: Vec<String>) -> String {
    let to = crate::testapp::temp_folder("owner-backup");
    let r = boss_posts(w, "/api/backup", json!({"to": to.to_str().unwrap(), "on": false, "hour": 3})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    // One backup at a time in the whole test process: wait for the slot.
    let end = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while boss_posts(w, "/api/backup/run", json!({})).await.status != 200 {
        assert!(std::time::Instant::now() < end, "never got the backup slot");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let done = until(w, "/api/backup", |v| v["last"].is_object()).await;
    assert_eq!(done["last"]["ok"], json!(true), "{done}");
    let list = boss_gets(w, "/api/backup/list").await.json;
    let (id, time) = (list[0]["id"].as_str().unwrap().to_string(), list[0]["time"].as_str().unwrap().to_string());
    let mark = json!({time: {"files": lost, "unreadable": false}});
    crate::backup::update(&w.app.base, |s| {
        s.insert("damaged".into(), mark);
    })
    .unwrap();
    id
}

/// M3, S1, S2: the lost files of a damaged backup, whose folders the backups hold, and what a
/// restore left out.
#[tokio::test]
async fn backups_name_no_drive_to_an_owner_outside() {
    let w = world().await;
    // More lost files in the drive than the list names, so the filter comes before the cut.
    let mut lost: Vec<String> = (0..60).map(|i| format!("{}/F{i}.csv", w.plans())).collect();
    lost.extend([format!("{}/Inside.csv", w.plans()), "ann/Box/Beach.csv".to_string()]);
    let id = backed_up(&w, lost).await;
    let folders = |v: &Value| -> Vec<String> { v.as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect() };
    let restore = async || boss_posts(&w, "/api/backup/restore", json!({"id": id, "whose": ""})).await;

    owner_in(&w, Some("manager")).await;
    let r = boss_gets(&w, "/api/backup/list").await.json;
    assert_eq!((&r[0]["damaged"]["count"], r[0]["damaged"]["files"].as_array().map(Vec::len)), (&json!(62), Some(50)), "control: {r}");
    assert!(w.named(&r.to_string()).is_some(), "control: in the drive");
    let whose = folders(&boss_gets(&w, "/api/backup/people").await.json);
    assert!(whose.contains(&format!("+{}", w.drive)) && whose.contains(&"ann".to_string()), "control: {whose:?}");
    let r = restore().await;
    assert_eq!((r.status, &r.json["skipped_count"]), (200, &json!(2)), "{}", r.json);
    assert_eq!(r.json["skipped"], json!([format!("{}/Inside.csv", w.plans()), "ann/Box/Beach.csv"]), "control: in the drive");

    owner_in(&w, None).await;
    let r = boss_gets(&w, "/api/backup/list").await;
    w.quiet(&r, "the backups");
    assert_eq!(r.json[0]["damaged"]["files"], json!(["ann/Box/Beach.csv"]), "the other lost files are still named");
    assert_eq!(r.json[0]["damaged"]["count"], json!(62), "how many were lost is still true");
    let r = boss_gets(&w, "/api/backup/people").await;
    w.quiet(&r, "whose folders the backups hold");
    assert_eq!(folders(&r.json), whose.into_iter().filter(|p| !p.starts_with('+')).collect::<Vec<_>>(), "nobody else is missing");
    let r = restore().await;
    w.quiet(&r, "a restore of everyone's files");
    // Part 3: nothing of the drive is restored, so what was lost in it is not part of the count.
    assert_eq!((r.status, &r.json["skipped_count"], &r.json["skipped"]), (200, &json!(1), &json!(["ann/Box/Beach.csv"])), "{}", r.json);
}

/// Review 1: the owner's file list when a second copy of the files lies among the ones in use. What
/// goes is exactly the drive's folders and files in that copy, with no blank left behind; folders
/// people named with a `+` themselves, even one that looks like a drive's, stay as they are.
#[tokio::test]
async fn the_file_list_loses_only_the_drive_in_a_second_copy() {
    let w = world().await;
    let boss = w.boss_is.as_str();
    let mut mine = Vec::new();
    for (space, who) in [(boss, &w.boss), ("ann", &w.ann)] {
        for name in ["+202612", "+Notes"] {
            let r = w.ask("POST", &format!("/api/folders?path={space}&name={}", enc(name)), who, vec![]).await;
            assert!(r.status < 300, "{name}: {}", r.json);
            let at = format!("{space}/{name}");
            let up = send(&w.app, &w.ip, "POST", &format!("/api/files?name=In.csv&as_is=1&folder={}", enc(&at)), who, &[], b"a\n".to_vec()).await;
            assert!(up.status < 300, "{}", up.json);
            mine.push(at);
        }
    }
    let copy = format!("Elsewhere/{}", w.plans());
    for dir in [&copy, "Elsewhere/ann/Box"] {
        std::fs::create_dir_all(w.app.store.full(dir)).unwrap();
        std::fs::write(w.app.store.full(dir).join("Copied.csv"), b"a\n").unwrap();
    }
    crate::listcache::changed();
    let root = &w.app.store.root;
    crate::hidepath::shown_whole::set(root, true, true);
    let before = boss_gets(&w, "/api/files").await.json;
    crate::hidepath::shown_whole::set(root, false, false);
    let after = boss_gets(&w, "/api/files").await;
    w.quiet(&after, "the owner's file list");
    let list = |v: &Value, key: &str| v[key].as_array().unwrap().clone();
    let in_copy = |p: &Value| p.as_str().unwrap().starts_with(&format!("Elsewhere/+{}", w.drive));
    // Before: the two folders and the file in them were named. After: everything but those.
    let gone: Vec<Value> = list(&before, "folders").into_iter().filter(|f| in_copy(f)).collect();
    assert_eq!(gone, [json!(format!("Elsewhere/+{}", w.drive)), json!(copy)], "named before");
    assert_eq!(list(&before, "files").iter().filter(|f| in_copy(&f["folder"])).count(), 1, "its file was listed before");
    let mut want = before.clone();
    want["folders"].as_array_mut().unwrap().retain(|f| !in_copy(f));
    want["files"].as_array_mut().unwrap().retain(|f| !in_copy(&f["folder"]));
    want["folder_info"].as_object_mut().unwrap().retain(|f, _| !in_copy(&json!(f)));
    assert_eq!(after.json, want, "nothing else changes");
    for at in &mine {
        assert!(list(&after.json, "folders").contains(&json!(at)), "{at} stays readable");
        assert!(list(&after.json, "files").iter().any(|f| f["folder"] == json!(at)), "and the file in it");
    }
    // The list is kept for a few seconds: one made while they were in the drive is not given again
    // once they are out, not even with its folder names blanked.
    owner_in(&w, Some("viewer")).await;
    let inside = boss_gets(&w, "/api/files").await.json;
    assert!(list(&inside, "folders").contains(&json!(copy)), "control: in the drive the copy is listed");
    owner_in(&w, None).await;
    assert_eq!(boss_gets(&w, "/api/files").await.json, want, "taken out: the row goes, not only its folder's name");
}

/// The switch these tests turn the hiding off with drops the file list kept from before it. (It did
/// not: with no change on the whole test server between two asks, the second got the first's list,
/// made with the hiding off.) The kept answer here is dated far ahead (`put_ahead`), so neither time
/// nor another test's change drops it: without the switch it is given again, with it never.
#[tokio::test]
async fn switching_the_hiding_drops_the_kept_file_list() {
    let w = world().await;
    let root = &w.app.store.root;
    let key = || crate::listcache::key(root, &w.boss_is, "GET", &["files".to_string()], &Default::default()).unwrap();
    crate::hidepath::shown_whole::set(root, true, true);
    crate::listcache::put_ahead(key(), br#"{"files":[{"name":"Kept.csv"}]}"#.to_vec().into());
    // What other tests' requests do in between, now and then: someone's own mark, then any change.
    crate::listcache::touched(crate::listcache::Touched::Mine("someone-else"));
    crate::listcache::changed();
    let kept = async || boss_gets(&w, "/api/files").await.json["files"][0]["name"] == json!("Kept.csv");
    assert!(kept().await, "control: the kept list is given");
    crate::hidepath::shown_whole::set(root, false, false);
    assert!(!kept().await, "after the switch the list is made anew");
}

/// Review 1: the folders to choose for the files, with a second copy beside the ones in use: the
/// same reply without the drive's folders, which are left out, not left as blanks.
#[tokio::test]
async fn the_storage_folders_lose_only_the_drive_in_a_second_copy() {
    let w = world().await;
    let copy = format!("Elsewhere/{}", w.plans());
    for dir in [&copy, "Elsewhere/ann/Box", "Elsewhere/+Music"] {
        std::fs::create_dir_all(w.app.base.join(dir)).unwrap();
    }
    let root = &w.app.store.root;
    crate::hidepath::shown_whole::set(root, true, true);
    let before = boss_gets(&w, "/api/storage").await.json;
    crate::hidepath::shown_whole::set(root, false, false);
    let after = boss_gets(&w, "/api/storage").await;
    w.quiet(&after, "the folders to choose");
    let top = format!("Elsewhere/+{}", w.drive);
    let folders = |v: &Value| v["folders"].as_array().unwrap().clone();
    assert!(folders(&before).contains(&json!(top)) && folders(&before).contains(&json!(copy)), "control: {before}");
    let mut want = before.clone();
    want["folders"].as_array_mut().unwrap().retain(|f| *f != json!(top) && *f != json!(copy));
    assert_eq!(folders(&after.json).len(), folders(&before).len() - 2, "two fewer, none blank: {}", after.json);
    assert_eq!(after.json, want, "nothing else changes");
    for kept in ["Elsewhere", "Elsewhere/+Music", "Elsewhere/ann/Box"] {
        assert!(folders(&after.json).contains(&json!(kept)), "{kept} can be chosen: {}", after.json);
    }
}

/// Review 1: a server folder that sits inside the drive (set up by hand) is not listed by its bare
/// name, as in the backup settings; the others are.
#[tokio::test]
async fn server_folders_name_none_inside_a_drive() {
    let w = world().await;
    let own = format!("{}/starbase-mounts/Films", w.boss_is);
    for path in [&format!("+{}/starbase-mounts/{SECRET}", w.drive), &own] {
        std::fs::create_dir_all(w.app.store.full(path)).unwrap();
        crate::mounts::fake_mount(&w.app.store, path);
    }
    let all = crate::mounts::server_folders(&w.app.store);
    assert!(all.iter().any(|f| f.name == SECRET), "control: the server knows it");
    let r = boss_gets(&w, "/api/server-folders").await;
    w.quiet(&r, "the server's folders");
    let names: Vec<&Value> = r.json["folders"].as_array().unwrap().iter().map(|f| &f["path"]).collect();
    assert_eq!(names, [&json!(own)], "the others stay");
}

/// S2: a storage move that fails inside the drive, or because the new folder holds one of its name.
#[tokio::test]
async fn a_failed_storage_move_names_no_drive_to_an_owner_outside() {
    let w = world().await;
    let go = async |to: &str| {
        let r = boss_posts(&w, "/api/storage", json!({"folder": to, "mode": "move"})).await;
        assert_eq!(r.status, 400, "{}", r.json);
        r
    };
    // Something that is neither a file nor a folder, in the drive: the copy stops there and says so.
    let odd = w.app.store.full(&format!("+{}/{SECRET}pipe", w.drive));
    let c = std::ffi::CString::new(odd.to_str().unwrap()).unwrap();
    // SAFETY: a valid C string; mkfifo keeps no pointer.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0, "mkfifo");
    std::fs::create_dir_all(w.app.base.join(format!("Taken/+{}", w.drive))).unwrap();
    std::fs::create_dir_all(w.app.base.join("Taken/ann")).unwrap();

    owner_in(&w, Some("viewer")).await;
    let said = go("Elsewhere").await.json["error"].as_str().unwrap().to_string();
    assert!(said.contains(&format!("{SECRET}pipe isn't a file or a folder")), "control: in the drive: {said}");
    let said = go("Taken").await.json["error"].as_str().unwrap().to_string();
    assert!(said.contains(&format!("+{}", w.drive)) && said.contains("ann"), "control: in the drive: {said}");

    owner_in(&w, None).await;
    let r = go("Elsewhere").await;
    w.quiet(&r, "a storage move that failed in the drive");
    let said = r.json["error"].as_str().unwrap();
    assert!(said.contains("isn't a file or a folder") && said.contains("still in the old folder"), "it still says what went wrong: {said}");
    let r = go("Taken").await;
    w.quiet(&r, "a storage move into a folder that holds the drive's name");
    assert!(r.json["error"].as_str().unwrap().contains("ann"), "the other names stay: {}", r.json);
    // The same trouble in someone's own folder keeps its name.
    std::fs::remove_file(&odd).unwrap();
    let c = std::ffi::CString::new(w.app.store.full("ann/Oddpipe").to_str().unwrap()).unwrap();
    // SAFETY: as above.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0, "mkfifo");
    let r = go("Elsewhere").await;
    assert!(r.json["error"].as_str().unwrap().contains("Oddpipe isn't a file or a folder"), "{}", r.json);
}
