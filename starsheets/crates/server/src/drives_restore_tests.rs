//! Card 407 part 3 (James, 22 Dec): a restore from a backup leaves out every shared drive the
//! person is not in, says how many and names none; a drive's own Manager can bring that drive back.

use super::*;

async fn restore(w: &World, who: &str, body: Value) -> Got {
    w.ask("POST", "/api/backup/restore", who, serde_json::to_vec(&body).unwrap()).await
}

/// Everything below `rel`, as paths in it.
fn below(w: &World, rel: &str) -> Vec<String> {
    let (files, folders) = w.app.store.walk_below(rel, 10_000).unwrap();
    files.into_iter().chain(folders).map(|p| p[rel.len() + 1..].to_string()).collect()
}

fn restored(r: &Got) -> &str {
    assert_eq!(r.status, 200, "{}", r.json);
    r.json["folder"].as_str().unwrap()
}

#[tokio::test]
async fn an_owner_restores_only_the_drives_they_are_in() {
    let w = world().await;
    let copy = format!("Elsewhere/{}", w.plans());
    for dir in [copy.as_str(), "Elsewhere/ann/Box", "ann/+202612"] {
        std::fs::create_dir_all(w.app.store.full(dir)).unwrap();
        std::fs::write(w.app.store.full(dir).join("Copied.csv"), b"a\n").unwrap();
    }
    let id = backed_up(&w, vec![format!("{}/Inside.csv", w.plans())]).await;
    crate::backup::update(&w.app.base, |s| {
        s.remove("damaged");
    })
    .unwrap();
    let everyone = json!({"id": id, "whose": ""});
    let of_drive = json!({"id": id, "whose": format!("+{}", w.drive)});
    let inside = format!("{}/Inside.csv", w.plans());

    owner_in(&w, Some("viewer")).await;
    let r = restore(&w, &w.boss, everyone.clone()).await;
    let got = below(&w, restored(&r));
    assert!(got.contains(&inside) && got.contains(&format!("{copy}/Copied.csv")), "control: in the drive: {got:?}");
    assert_eq!(r.json["drives_left_out"], json!(0), "{}", r.json);

    owner_in(&w, None).await;
    let r = restore(&w, &w.boss, everyone).await;
    w.quiet(&r, "a restore of everyone's files");
    let got = below(&w, restored(&r));
    assert!(w.named(&got.join("\n")).is_none(), "nothing of the drive is on the disk: {got:?}");
    for kept in ["ann/Box/Beach.csv", "ann/+202612/Copied.csv", "Elsewhere/ann/Box/Copied.csv"] {
        assert!(got.contains(&kept.to_string()), "{kept} came back: {got:?}");
    }
    assert_eq!((&r.json["drives_left_out"], &r.json["skipped_count"]), (&json!(1), &json!(0)), "one drive, twice in the backup: {}", r.json);
    // One folder of the backup that holds a copy of the drive.
    let r = restore(&w, &w.boss, json!({"id": id, "whose": "Elsewhere"})).await;
    assert_eq!(r.json["drives_left_out"], json!(1), "{}", r.json);
    let got = below(&w, restored(&r));
    assert!(w.named(&got.join("\n")).is_none() && got.contains(&"ann/Box/Copied.csv".to_string()), "{got:?}");

    // The drive by its id: the answer of a drive that never was, and nothing is written.
    let before = below(&w, &format!("+{}", w.drive));
    let r = restore(&w, &w.boss, of_drive.clone()).await;
    let never = restore(&w, &w.boss, json!({"id": id, "whose": "+0123456789ab"})).await;
    assert_eq!((r.status, &r.bytes), (404, &never.bytes), "{}", r.json);
    let said = "That shared drive isn't available to you. Ask one of its Managers to add you, then restore again.";
    assert_eq!(r.json["error"], json!(said), "what to do instead, and no name");
    // In the drive but not its Manager: may read it, may not write a copy into it.
    for role in ["viewer", "editor"] {
        owner_in(&w, Some(role)).await;
        let r = restore(&w, &w.boss, of_drive.clone()).await;
        assert_eq!(r.status, 403, "{role}: {}", r.json);
        assert!(r.json["error"].as_str().unwrap().contains("Choose \"Everyone's files\""), "{role}: {}", r.json);
        assert!(!boss_gets(&w, "/api/backup/people").await.json.to_string().contains(&w.drive), "{role}: not offered");
    }
    assert_eq!(below(&w, &format!("+{}", w.drive)), before);

    owner_in(&w, Some("manager")).await;
    let people = boss_gets(&w, "/api/backup/people").await.json;
    let row = people.as_array().unwrap().iter().find(|p| p["name"] == of_drive["whose"]).unwrap_or_else(|| panic!("{people}"));
    assert_eq!(row["drive"], json!("Team"), "offered by the drive's own name");
    let r = restore(&w, &w.boss, of_drive).await;
    let at = restored(&r);
    assert!(at.starts_with(&format!("+{}/Restored from backup ", w.drive)), "{at}");
    assert!(below(&w, at).contains(&format!("{SECRET}/Inside.csv")), "it comes back beside what is there now");
}

/// Someone who is not the server's owner: a Manager may list when backups were made and bring back
/// their own drive, nothing else; nobody else gets anything.
#[tokio::test]
async fn a_drives_own_manager_restores_that_drive_and_nothing_else() {
    let w = world().await;
    let id = backed_up(&w, vec!["ann/Box/Beach.csv".to_string()]).await;
    let of_drive = json!({"id": id, "whose": format!("+{}", w.drive)});
    std::fs::remove_file(w.app.store.full(&format!("{}/Inside.csv", w.plans()))).unwrap();

    for (name, who) in [("bob", &w.bob), ("cy", &w.cy), ("eve", &w.eve)] {
        let r = restore(&w, who, of_drive.clone()).await;
        assert_eq!(r.status, 403, "{name}: {}", r.json);
        assert_eq!(w.ask("GET", "/api/backup/list", who, vec![]).await.status, 403, "{name}");
    }
    let r = w.ask("GET", "/api/backup/list", &w.ann, vec![]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let keys: Vec<&String> = r.json[0].as_object().unwrap().keys().collect();
    assert_eq!(keys, ["id", "label", "time"], "when, and nothing about other people's files");
    for body in [
        json!({"id": id}),
        json!({"id": id, "whose": ""}),
        json!({"id": id, "whose": "ann"}),
        json!({"id": id, "whose": w.boss_is}),
        json!({"id": id, "whose": "+0123456789ab"}),
    ] {
        let r = restore(&w, &w.ann, body.clone()).await;
        assert_eq!(r.status, 403, "{body}: {}", r.json);
    }
    // Everything else about backups, also when the request names the drive they manage: that opens
    // the restore of that drive and nothing more.
    let one = format!("/{id}");
    for (method, what) in [
        ("GET", ""),
        ("GET", "/key"),
        ("GET", "/people"),
        ("POST", ""),
        ("POST", "/run"),
        ("POST", "/fresh"),
        ("POST", "/folder"),
        ("POST", "/frees"),
        ("DELETE", one.as_str()),
    ] {
        for body in [json!({}), of_drive.clone()] {
            let r = w.ask(method, &format!("/api/backup{what}"), &w.ann, serde_json::to_vec(&body).unwrap()).await;
            assert_eq!(r.status, 403, "{method} {what} {body}: {}", r.json);
        }
    }
    let r = restore(&w, &w.ann, of_drive.clone()).await;
    let at = restored(&r);
    assert!(at.starts_with(&format!("+{}/Restored from backup ", w.drive)), "{at}");
    assert!(below(&w, at).contains(&format!("{SECRET}/Inside.csv")), "the file that was lost is back");
    // No longer its Manager: refused again.
    w.members(json!([["ann", "manager"], ["eve", "manager"]])).await;
    assert_eq!(restore(&w, &w.eve, of_drive.clone()).await.status, 200, "control: eve manages it now");
    w.members(json!([["ann", "manager"], ["eve", "editor"]])).await;
    assert_eq!(restore(&w, &w.eve, of_drive).await.status, 403);
}

/// The Managers' accounts are gone: the drive goes on to who is left, in the end to the server's
/// owner (card 303, Q1), and with it the right to restore it. A drive whose record can't be read is
/// nobody's: left out.
#[tokio::test]
async fn a_drive_nobody_is_left_in_can_be_restored_by_the_servers_owner() {
    let w = world().await;
    let id = backed_up(&w, vec![]).await;
    let of_drive = json!({"id": id, "whose": format!("+{}", w.drive)});
    w.members(json!([["ann", "manager"]])).await;
    assert_eq!(restore(&w, &w.boss, of_drive.clone()).await.status, 404, "control: while ann has it");
    crate::drives::retire_name(&w.app.store, "ann", "boss").unwrap();
    let r = restore(&w, &w.boss, of_drive.clone()).await;
    assert!(below(&w, restored(&r)).contains(&format!("{SECRET}/Inside.csv")));
    std::fs::write(w.app.store.full(&format!("+{}/.drive.json", w.drive)), b"{").unwrap();
    assert_eq!(restore(&w, &w.boss, of_drive).await.status, 404, "its record can't be read");
    let r = restore(&w, &w.boss, json!({"id": id, "whose": ""})).await;
    assert!(w.named(&below(&w, restored(&r)).join("\n")).is_none());
    assert_eq!(r.json["drives_left_out"], json!(1), "{}", r.json);
}

/// `POST /api/backup` with this folder.
async fn backup_to(w: &World, to: &std::path::Path) -> Got {
    boss_posts(w, "/api/backup", json!({"to": to.to_str().unwrap(), "on": false, "hour": 3})).await
}

/// "Back up now", to its end: ok, and what it said.
async fn backed_up_now(w: &World) -> (bool, String) {
    let before = boss_gets(w, "/api/backup").await.json["last"]["when"].clone();
    let r = boss_posts(w, "/api/backup/run", json!({})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let v = until(w, "/api/backup", |v| v["running"] == json!(false) && v["last"].is_object() && v["last"]["when"] != before).await;
    (v["last"]["ok"] == json!(true), v["last"]["message"].as_str().unwrap().to_string())
}

/// The way round: backups in a folder the owner sees in the app, downloaded there and opened at home
/// with the recovery key. A new backup folder must lie outside the files, however it is named.
#[tokio::test]
async fn a_new_backup_folder_can_not_lie_among_the_files() {
    let w = world().await;
    let root = w.app.store.root.clone();
    let boss = root.join(&w.boss_is);
    let away = crate::testapp::temp_folder("c407-away");
    std::fs::create_dir_all(boss.join("Empty")).unwrap();
    std::fs::create_dir_all(away.join("real")).unwrap();
    std::os::unix::fs::symlink(&boss, away.join("link")).unwrap();
    std::os::unix::fs::symlink(away.join("nowhere"), away.join("dangling")).unwrap();
    // Out of the folder to the top of the disk, and down again.
    let up = std::path::PathBuf::from(format!("{}/{}{}/Dots", away.join("real").display(), "../".repeat(40), root.display()));
    for to in [boss.join("New"), boss.join("Empty"), root.join("Top"), away.join("link/New"), away.join("link"), up, away.join("dangling")] {
        let r = backup_to(&w, &to).await;
        assert_eq!(r.status, 400, "{}: {}", to.display(), r.json);
        let said = r.json["error"].as_str().unwrap();
        assert!(said.contains("inside the files Starbase shows") || said.contains("can't tell"), "{}: {said}", to.display());
        assert_eq!(boss_gets(&w, "/api/backup").await.json["set_up"], json!(false), "{}: nothing is kept", to.display());
    }
    assert!(!boss.join("New").exists() && std::fs::read_dir(boss.join("Empty")).unwrap().next().is_none(), "nothing was made there");
    for to in [away.join("real"), away.join("new")] {
        let r = backup_to(&w, &to).await;
        assert_eq!(r.status, 200, "control: outside: {}", r.json);
    }
    let v = boss_gets(&w, "/api/backup").await.json;
    assert_eq!((&v["set_up"], &v["among_files"]), (&json!(true), &json!(null)), "{v}");
}

/// A slip in the path gets the answer it always had, not one about where the files are.
#[tokio::test]
async fn a_mistyped_backup_folder_is_told_what_is_wrong_with_it() {
    let w = world().await;
    let away = crate::testapp::temp_folder("c407-typed");
    let none = away.join("none/New");
    for (to, said) in [
        ("backups", "Give the whole path of the folder, starting with /."),
        (none.to_str().unwrap(), "That folder doesn't exist, and neither does the one it would go in."),
    ] {
        let r = backup_to(&w, std::path::Path::new(to)).await;
        assert_eq!((r.status, &r.json["error"]), (400, &json!(said)), "{to}");
    }
}

/// Files kept in a folder of the data folder, backups beside them: refused too, in words that fit.
#[test]
fn a_backup_folder_in_the_data_folder_beside_the_files_is_told_so() {
    let base = crate::testapp::temp_folder("c407-beside");
    let root = base.join("files");
    std::fs::create_dir_all(root.join("ann")).unwrap();
    let said = |to: &std::path::Path| crate::backup::refuse_among_the_files(to.to_str().unwrap(), &base, &root).unwrap_err();
    assert!(said(&root.join("ann/B")).starts_with("That folder lies inside the files Starbase shows."), "{}", said(&root.join("ann/B")));
    assert!(said(&base.join("B")).starts_with("That folder lies inside Starbase's data folder."), "{}", said(&base.join("B")));
}

/// The backup folder was outside when it was chosen; later a folder that holds it is linked in for
/// someone. No backups at all would be worse: they go on, and Settings says it.
#[tokio::test]
async fn backups_go_on_when_a_folder_that_holds_them_is_linked_in_later() {
    let w = world().await;
    let away = std::fs::canonicalize(crate::testapp::temp_folder("c407-later")).unwrap();
    assert_eq!(backup_to(&w, &away.join("B")).await.status, 200);
    let (ok, said) = backed_up_now(&w).await;
    assert!(ok, "control: {said}");
    assert_eq!(boss_gets(&w, "/api/backup").await.json["among_files"], json!(null), "control: outside");
    let link = std::fs::canonicalize(&w.app.store.root).unwrap().join(format!("{}/starbase-mounts/Nas", w.boss_is));
    std::fs::create_dir_all(&link).unwrap();
    crate::mounts::fake_mount_of(&away.join("B"), "8:77", "/vol/B", "ext4");
    crate::mounts::fake_mount_of(&link, "8:77", "/vol", "ext4");
    assert_eq!(boss_gets(&w, "/api/backup").await.json["among_files"], json!("files"), "said in Settings");
    let (ok, said) = backed_up_now(&w).await;
    assert!(ok, "{said}");
}

/// A link swapped in after the folder was chosen: the backup itself looks again.
#[tokio::test]
async fn a_backup_folder_swapped_for_one_among_the_files_gets_no_backup() {
    let w = world().await;
    let away = crate::testapp::temp_folder("c407-swap");
    let inside = w.app.store.full(&format!("{}/Inside", w.boss_is));
    std::fs::create_dir_all(away.join("real")).unwrap();
    std::fs::create_dir_all(&inside).unwrap();
    let link = away.join("link");
    std::os::unix::fs::symlink(away.join("real"), &link).unwrap();
    assert_eq!(backup_to(&w, &link).await.status, 200, "a link to a folder outside is fine");
    let (ok, said) = backed_up_now(&w).await;
    assert!(ok, "control: {said}");
    std::fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink(&inside, &link).unwrap();
    let (ok, said) = backed_up_now(&w).await;
    assert!(!ok && said.contains("inside the files Starbase shows"), "{said}");
    assert!(std::fs::read_dir(&inside).unwrap().next().is_none(), "nothing was written there");
}

/// A folder among the files that was chosen before this was refused: backups go on, and it is said.
#[tokio::test]
async fn an_older_backup_folder_among_the_files_keeps_working_and_is_named() {
    let w = world().await;
    let to = w.app.store.full(&format!("{}/Old backups", w.boss_is));
    std::fs::create_dir_all(&to).unwrap();
    let key = crate::backup::new_key();
    crate::backup::prepare(to.to_str().unwrap(), &key).unwrap();
    crate::backup::update(&w.app.base, |s| {
        s.extend(json!({"to": to.to_str().unwrap(), "key": key, "on": false}).as_object().unwrap().clone());
    })
    .unwrap();
    assert_eq!(boss_gets(&w, "/api/backup").await.json["among_files"], json!("files"));
    let (ok, said) = backed_up_now(&w).await;
    assert!(ok, "{said}");
    assert_eq!(backup_to(&w, &to).await.status, 200, "saving the other choices still works");
}

/// The hidden settings folder of an old second copy (accounts, versions) stays in the backup.
#[tokio::test]
async fn a_restore_leaves_the_hidden_settings_of_a_second_copy() {
    let w = world().await;
    for dir in ["Elsewhere/.starsheets", "Elsewhere/ann/Box", "Elsewhere/Deep/.starsheets/people"] {
        std::fs::create_dir_all(w.app.store.full(dir)).unwrap();
        std::fs::write(w.app.store.full(dir).join("In.json"), b"{}").unwrap();
    }
    let id = backed_up(&w, vec![]).await;
    for (whose, at) in [("", "Elsewhere/"), ("Elsewhere", "")] {
        let r = restore(&w, &w.boss, json!({"id": id, "whose": whose})).await;
        let has = |p: &str| w.app.store.full(&format!("{}/{at}{p}", restored(&r))).exists();
        assert!(has("ann/Box/In.json") && has("Deep"), "control: the rest came back ({whose:?})");
        assert!(!has(".starsheets") && !has("Deep/.starsheets"), "{whose:?}");
    }
}

/// Card 379 B4: backups that can't be read say where they are kept to the server's owner only.
#[tokio::test]
async fn a_drives_manager_is_not_told_where_the_backups_are() {
    let w = world().await;
    crate::backup::update(&w.app.base, |s| {
        s.extend(json!({"to": "/not-there/of-the-server", "key": "fixture"}).as_object().unwrap().clone());
    })
    .unwrap();
    let body = json!({"id": "x", "whose": format!("+{}", w.drive)});
    let r = w.ask("GET", "/api/backup/list", &w.boss, vec![]).await;
    assert!(r.status == 400 && r.json["error"].as_str().unwrap().contains("/not-there"), "control: the owner is told: {}", r.json);
    for r in [w.ask("GET", "/api/backup/list", &w.ann, vec![]).await, restore(&w, &w.ann, body).await] {
        let said = "The backups can't be read right now. The server's owner can see why.";
        assert_eq!((r.status, r.json["error"].as_str()), (400, Some(said)), "{}", r.json);
    }
}

// Into whose files one person's go.
#[path = "restored_to_tests.rs"]
mod restored_to;

/// Card 704: what the page gets when one piece of a backup is damaged: every other file, and the
/// name of the one that is left out.
#[tokio::test]
async fn a_damaged_file_is_named_and_the_others_come_back() {
    let w = world().await;
    for i in 0..5 {
        std::fs::write(w.app.store.full(&format!("ann/Box/Shore{i}.csv")), crate::store::random_hex(300)).unwrap();
    }
    let id = backed_up(&w, vec![]).await;
    crate::backup::tests::damage(&w.app.base, &id, "ann/Box/Shore3.csv", false);
    let r = restore(&w, &w.boss, json!({"id": id, "whose": "ann", "give": "ann"})).await;
    let at = restored(&r).to_string();
    assert_eq!((&r.json["skipped"], &r.json["skipped_count"]), (&json!(["ann/Box/Shore3.csv"]), &json!(1)), "{}", r.json);
    for i in [0, 1, 2, 4] {
        let read = |p: String| std::fs::read(w.app.store.full(&p)).unwrap_or_default();
        assert!(read(format!("{at}/Box/Shore{i}.csv")) == read(format!("ann/Box/Shore{i}.csv")), "Shore{i} came back whole");
    }
    assert!(!w.app.store.full(&format!("{at}/Box/Shore3.csv")).exists());
    assert_eq!((&r.json["skipped_list"], hidden(&w, "ann")), (&json!("Not restored.txt"), 0), "{}", r.json);
}

/// The hidden folders restores are filling in `space`.
fn hidden(w: &World, space: &str) -> usize {
    let all = std::fs::read_dir(w.app.store.full(space)).unwrap();
    all.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(".starbase-restoring-")).count()
}

/// Card 704: the page names ten; the file in the restored folder names every one.
#[tokio::test]
async fn more_damaged_files_than_the_page_names_are_all_in_a_file() {
    let w = world().await;
    let names: Vec<String> = (0..12).map(|i| format!("ann/Box/Shore{i:02}.csv")).collect();
    for name in &names {
        std::fs::write(w.app.store.full(name), crate::store::random_hex(300)).unwrap();
    }
    let id = backed_up(&w, vec![]).await;
    for name in &names {
        crate::backup::tests::damage(&w.app.base, &id, name, false);
    }
    let r = restore(&w, &w.boss, json!({"id": id, "whose": "ann", "give": "ann"})).await;
    let at = restored(&r).to_string();
    assert_eq!((&r.json["skipped"], &r.json["skipped_count"]), (&json!(names[..10]), &json!(12)), "{}", r.json);
    let list = std::fs::read_to_string(w.app.store.full(&format!("{at}/{}", r.json["skipped_list"].as_str().unwrap()))).unwrap();
    assert_eq!(list.lines().collect::<Vec<_>>(), names);
}

/// Card 704: until everything is in it, nobody can come at the restored folder, so nobody's work in
/// it is written over; work in it afterwards stays.
#[tokio::test]
async fn a_restored_folder_is_nowhere_until_everything_is_in_it() {
    let w = world().await;
    std::fs::write(w.app.store.full("ann/Box/Shore.csv"), "the backup's words").unwrap();
    let id = backed_up(&w, vec![]).await;
    let target = "ann/Restored";
    let before = below(&w, "ann");
    let landing = w.app.store.landing(target, "ann").unwrap();
    let (asked, most) = (std::cell::Cell::new(0), std::cell::Cell::new(0));
    let look = |_: &str| {
        asked.set(asked.get() + 1);
        let there = landing.dir.join("Box/Shore.csv").exists();
        most.set(most.get() + usize::from(there));
        assert!(!w.app.store.full(target).exists() && below(&w, "ann") == before, "seen too early");
        None
    };
    crate::backup::restore_telling(&w.app.base, &id, "ann", &landing.dir, &look, &Default::default()).unwrap();
    assert!(asked.get() > 0 && most.get() > 0, "control: looked while the file was there: {} {}", asked.get(), most.get());
    let stage = format!("ann/{}", landing.dir.file_name().unwrap().to_string_lossy());
    let path = |p: &str| form_urlencoded::byte_serialize(p.as_bytes()).collect::<String>();
    for at in [stage.clone(), format!("{stage}/Box")] {
        let r = w.ask("GET", &format!("/api/files?folder={}", path(&at)), &w.ann, vec![]).await;
        assert!(!r.json.to_string().contains("Shore"), "{at}: {}", r.json);
    }
    // Meanwhile somebody takes the name: the next free one.
    std::fs::create_dir(w.app.store.full(target)).unwrap();
    assert!(w.app.store.transfers_touch("ann"), "ann isn't removed meanwhile");
    let at = landing.land().unwrap();
    assert!(at != target && at.starts_with(target), "{at}");
    assert!(!w.app.store.transfers_touch("ann") && hidden(&w, "ann") == 0);
    let file = w.app.store.full(&format!("{at}/Box/Shore.csv"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "the backup's words");
    std::fs::write(&file, "typed in the restored file").unwrap();
    w.app.store.recover_transfers();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "typed in the restored file");
}

/// Card 704: a restore that fails, or whose server stops, leaves nothing.
#[tokio::test]
async fn a_restore_that_ends_half_way_leaves_nothing() {
    let w = world().await;
    let begun = || {
        let landing = w.app.store.landing("ann/Restored", "ann").unwrap();
        std::fs::create_dir(&landing.dir).unwrap();
        std::fs::write(landing.dir.join("Half.csv"), b"a").unwrap();
        assert!(hidden(&w, "ann") == 1 && w.app.store.transfers_touch("ann"), "control");
        landing
    };
    let gone = || hidden(&w, "ann") == 0 && !w.app.store.full("ann/Restored").exists() && !w.app.store.transfers_touch("ann");
    drop(begun());
    assert!(gone(), "it failed");
    // Stopped: nothing of the restore runs any more.
    std::mem::forget(begun());
    w.app.store.recover_transfers();
    assert!(gone(), "the server started again");
}

/// Card 704: the server starts while the disk with somebody's files is away: what is left of the
/// restore goes at a later start, and nobody waits for it.
#[tokio::test]
async fn remains_on_a_disk_that_is_away_go_at_a_later_start() {
    let w = world().await;
    let store = &w.app.store;
    let (place, away) = (store.full("ann"), store.full("ann-away"));
    for empty_folder in [false, true] {
        let landing = store.landing("ann/Restored", "ann").unwrap();
        std::fs::create_dir(&landing.dir).unwrap();
        std::fs::write(landing.dir.join("Half.csv"), b"a").unwrap();
        std::mem::forget(landing);
        std::fs::rename(&place, &away).unwrap();
        if empty_folder {
            std::fs::create_dir(&place).unwrap();
        }
        for _ in 0..2 {
            store.recover_transfers();
            let left = store.load_transfers().values().filter(|r| r["left"] == true).count();
            assert!(left == 1 && !store.transfers_touch("ann"), "{empty_folder}: {left}");
        }
        if empty_folder {
            std::fs::remove_dir(&place).unwrap();
        }
        std::fs::rename(&away, &place).unwrap();
        assert_eq!(hidden(&w, "ann"), 1, "control");
        store.recover_transfers();
        assert!(hidden(&w, "ann") == 0 && !store.load_transfers().values().any(|r| r["left"] == true), "{empty_folder}");
    }
}

/// Card 704: a damaged list of a folder: the folder is named, here and in the file, and the rest
/// comes back.
#[tokio::test]
async fn a_folder_whose_list_is_damaged_is_named_and_the_rest_comes_back() {
    let w = world().await;
    std::fs::create_dir_all(w.app.store.full("ann/Box/Deep")).unwrap();
    for name in ["ann/Box/Shore.csv", "ann/Box/Deep/Sea.csv"] {
        std::fs::write(w.app.store.full(name), crate::store::random_hex(300)).unwrap();
    }
    let id = backed_up(&w, vec![]).await;
    crate::backup::tests::damage(&w.app.base, &id, "ann/Box/Deep", false);
    let r = restore(&w, &w.boss, json!({"id": id, "whose": "ann", "give": "ann"})).await;
    let at = restored(&r).to_string();
    let read = |p: String| std::fs::read_to_string(w.app.store.full(&p)).unwrap_or_default();
    assert_eq!(read(format!("{at}/Box/Shore.csv")), read("ann/Box/Shore.csv".into()));
    let named = r.json["skipped"][0].as_str().unwrap_or("");
    assert!(named.starts_with("ann/Box/Deep") && r.json["skipped_count"] == 1, "{}", r.json);
    assert_eq!(read(format!("{at}/Not restored.txt")), format!("{named}\n"));
}

/// Card 704: while a restore runs, who asked for it sees how far it is. Nobody else sees that there
/// is one.
#[tokio::test]
async fn how_far_a_restore_is_is_told_to_who_asked_for_it() {
    let w = world().await;
    let id = backed_up(&w, vec![]).await;
    let asks = async |who: &str| {
        let r = w.ask("GET", "/api/backup/restoring", who, vec![]).await;
        assert_eq!(r.status, 200, "{}", r.json);
        r.json
    };
    assert_eq!(asks(&w.ann).await, Value::Null, "no restore");
    {
        let told = crate::backup::tell(&w.app.base, "ann");
        let dest = w.app.base.join("far");
        let (n, _, _) = crate::backup::restore_telling(&w.app.base, &id, "ann", &dest, &|_| None, &told.progress).unwrap();
        let far = asks(&w.ann).await;
        assert!(n > 0 && far["files"] == json!(n) && far["all_files"] == json!(n), "{far}");
        assert!(far["size"].is_string() && far["size"] == far["all_size"], "{far}");
        for other in [&w.bob, &w.boss] {
            assert_eq!(asks(other).await, Value::Null, "somebody else's");
        }
    }
    assert_eq!(asks(&w.ann).await, Value::Null, "it has ended");
    assert!(w.ask("GET", "/api/backup/restoring", "", vec![]).await.status >= 400, "not signed in");
}
