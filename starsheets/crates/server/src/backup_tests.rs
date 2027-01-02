use super::*;

#[path = "backup_damage_tests.rs"]
mod damage;

/// A server that has been running for long.
const UP: Duration = Duration::from_secs(86_400);

fn tmp(name: &str) -> PathBuf {
    let d = crate::testapp::temp_folder(&format!("starbase-backup-test-{name}"));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn restore(base: &Path, id: &str, inside: &str, dest: &Path) -> Result<u64, String> {
    restore_skipping(base, id, inside, dest, &|_| None).map(|r| r.0)
}

fn run_one(base: &Path, root: &Path) -> Result<String, String> {
    run_as(base, root, "test")
}

fn run_as(base: &Path, root: &Path, why: &str) -> Result<String, String> {
    start(base)?.run(base, root, why)
}

#[test]
fn keys_are_typed_back_in_any_form() {
    let k = new_key();
    assert_eq!(k.len(), 39);
    assert_eq!(clean_key(&k.to_uppercase().replace('-', " ")), k);
    assert_eq!(clean_key("  my restic password "), "my restic password");
}

#[test]
fn back_up_then_restore_one_persons_folder() {
    let base = tmp("base");
    let root = base.join("files");
    std::fs::create_dir_all(root.join("james/Budget")).unwrap();
    let private = root.join("james").join(crate::mounts::DIRECTORY).join("Photos");
    std::fs::create_dir_all(&private).unwrap();
    std::fs::write(private.join("original.jpg"), b"private fixture").unwrap();
    std::fs::create_dir_all(root.join(".starsheets")).unwrap();
    std::fs::write(root.join("james/Budget/2026.xlsx"), b"spreadsheet bytes").unwrap();
    std::fs::write(root.join("james/half.tmp"), b"half a save").unwrap();
    std::fs::write(root.join(".starsheets/users.json"), b"{}").unwrap();
    std::fs::create_dir_all(root.join(".starsheets/photos-cache/thumbs/ab")).unwrap();
    std::fs::write(root.join(".starsheets/photos-cache/thumbs/ab/ab12-r1-256.jpg"), b"thumbnail").unwrap();
    // Lists of pictures kept aside (card 702) hold faces, and nothing reads them again.
    for aside in ["photos-index-copy.sqlite.unread", "index.sqlite.moved"] {
        std::fs::write(root.join(".starsheets").join(aside), b"an old list").unwrap();
    }
    std::fs::write(root.join(".starsheets-backup.json"), b"{\"key\": \"secret\"}").unwrap();
    let to = base.join("backups");
    let key = new_key();
    assert_eq!(prepare(to.to_str().unwrap(), &key).unwrap(), "made");
    assert_eq!(prepare(to.to_str().unwrap(), &key).unwrap(), "found");
    assert!(prepare(to.to_str().unwrap(), &new_key()).is_err(), "another key must not open it");
    update(&base, |s| {
        s.insert("to".into(), json!(to.to_str().unwrap()));
        s.insert("key".into(), json!(key));
    })
    .unwrap();
    let said = run_one(&base, &root).unwrap();
    assert!(said.starts_with("Backed up 3 files"), "{said}");
    // The file changes after the backup; the backup still has the old one.
    std::fs::write(root.join("james/Budget/2026.xlsx"), b"changed").unwrap();
    update(&base, |s| {
        s.insert("enabled".into(), json!(false));
    })
    .unwrap();
    assert_eq!(start(&base).err().as_deref(), Some(DISABLED));
    assert!(load(&base).get("last").is_some_and(|v| v["ok"] == true));
    let snaps = list(&base).unwrap();
    assert_eq!(snaps.len(), 1);
    let id = snaps[0]["id"].as_str().unwrap();
    let dest = base.join("restored");
    let n = restore(&base, id, "james", &dest).unwrap();
    assert_eq!(n, 1);
    assert_eq!(std::fs::read(dest.join("Budget/2026.xlsx")).unwrap(), b"spreadsheet bytes");
    assert!(!dest.join("half.tmp").exists(), "half-written saves are skipped");
    assert!(!dest.join(crate::mounts::DIRECTORY).exists());
    let all = base.join("everything");
    restore(&base, id, "", &all).unwrap();
    assert!(all.join("james/Budget/2026.xlsx").is_file());
    assert!(!all.join("james").join(crate::mounts::DIRECTORY).exists());
    assert!(!all.join(".starsheets").exists(), "accounts stay out of a folder people can open");
    assert!(!all.join(".starsheets-backup.json").exists(), "the key never goes into a backup");
    assert!(load(&base)["last"]["ok"].as_bool().unwrap());
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn extra_folders_left_out_are_not_in_the_backup_and_the_status_says_so() {
    let base = tmp("extra");
    let root = base.join("files");
    let mounts = root.join("james").join(crate::mounts::DIRECTORY);
    for (dir, file) in [("In", "kept.txt"), ("Out", "skipped.txt")] {
        std::fs::create_dir_all(mounts.join(dir)).unwrap();
        std::fs::write(mounts.join(dir).join(file), b"fixture").unwrap();
    }
    std::fs::create_dir_all(root.join(".starsheets")).unwrap();
    let grants = json!({ "k1": { "in": "james/starbase-mounts/In", "out": "james/starbase-mounts/Out" } });
    std::fs::write(root.join(".starsheets/mounts.json"), grants.to_string()).unwrap();
    // Not real mounts here (local by default: included); the owner left one out.
    std::fs::write(root.join(".starsheets/mount-backup.json"), br#"{"james/starbase-mounts/Out": false}"#).unwrap();
    let to = base.join("backups");
    let key = new_key();
    prepare(to.to_str().unwrap(), &key).unwrap();
    update(&base, |s| {
        s.insert("to".into(), json!(to.to_str().unwrap()));
        s.insert("key".into(), json!(key));
    })
    .unwrap();
    run_one(&base, &root).unwrap();
    let id = list(&base).unwrap()[0]["id"].as_str().unwrap().to_string();
    let repo = open(to.to_str().unwrap(), &key).unwrap().to_indexed().unwrap();
    let (node, _) = top(&repo, &id).unwrap();
    let paths: Vec<String> =
        repo.ls(&node, &LsOptions::default()).unwrap().filter_map(Result::ok).map(|(p, _)| p.to_string_lossy().into_owned()).collect();
    assert!(paths.iter().any(|p| p.ends_with("starbase-mounts/In/kept.txt")), "{paths:?}");
    assert!(!paths.iter().any(|p| p.contains("starbase-mounts/Out")), "{paths:?}");
    let folders = &load(&base)["last"]["folders"];
    assert_eq!(folders, &json!([{ "account": "james", "name": "In", "included": true }, { "account": "james", "name": "Out", "included": false }]));
    std::fs::remove_dir_all(&base).ok();
}

/// A server with two people (james the owner, ann), backed up once. Returns (base, root, key, id).
fn two_people() -> (PathBuf, PathBuf, String, String) {
    let base = tmp("two");
    let root = base.join("files");
    for (who, file, bytes) in [("james", "Budget.xlsx", &b"james's sheet"[..]), ("ann", "Notes.docx", &b"ann's notes"[..])] {
        std::fs::create_dir_all(root.join(who)).unwrap();
        std::fs::write(root.join(who).join(file), bytes).unwrap();
    }
    std::fs::create_dir_all(root.join(".starsheets")).unwrap();
    std::fs::write(root.join(".starsheets/users.json"), b"{}").unwrap();
    let to = base.join("backups");
    let key = new_key();
    prepare(to.to_str().unwrap(), &key).unwrap();
    update(&base, |s| {
        s.insert("to".into(), json!(to.to_str().unwrap()));
        s.insert("key".into(), json!(key));
    })
    .unwrap();
    run_one(&base, &root).unwrap();
    let id = list(&base).unwrap()[0]["id"].as_str().unwrap().to_string();
    (base, root, key, id)
}

/// Whose files, where they go (to the person, when their folder is there), then the copy.
fn restore_as(base: &Path, root: &Path, id: &str, asker: &str, owner: bool, whose: Option<&str>) -> Result<(String, u64), String> {
    let whose = whose_folder(Some(asker), owner, whose)?;
    let theirs = !whose.is_empty() && root.join(&whose).exists();
    let rel = restore_into("2026-11-24 03.00", &whose, theirs, Some(asker), |p| root.join(p).exists());
    let n = restore(base, id, &whose, &root.join(&rel))?;
    Ok((rel, n))
}

#[test]
fn restore_as_the_same_owner() {
    let (base, root, _, id) = two_people();
    let (rel, n) = restore_as(&base, &root, &id, "james", true, None).unwrap();
    assert_eq!((rel.as_str(), n), ("james/Restored from backup 2026-11-24 03.00", 1));
    assert_eq!(std::fs::read(root.join(&rel).join("Budget.xlsx")).unwrap(), b"james's sheet");
    // A second time: a new folder beside the first.
    let (rel2, _) = restore_as(&base, &root, &id, "james", true, None).unwrap();
    assert_eq!(rel2, "james/Restored from backup 2026-11-24 03.00 (2)");
    assert_eq!(people(&base).unwrap(), vec!["ann", "james"]);
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn restore_on_a_new_server_whose_owner_has_another_name() {
    let (old, _, key, id) = two_people();
    // The server is lost; a new one (owner "boss") opens the same backups with the key.
    let base = tmp("new");
    let root = base.join("files");
    std::fs::create_dir_all(root.join("boss")).unwrap();
    let to = old.join("backups");
    assert_eq!(prepare(to.to_str().unwrap(), &key).unwrap(), "found");
    update(&base, |s| {
        s.insert("to".into(), json!(to.to_str().unwrap()));
        s.insert("key".into(), json!(key));
    })
    .unwrap();
    // Their own folder isn't in the backup: a plain answer, not rustic's internal error.
    let e = restore_as(&base, &root, &id, "boss", true, None).unwrap_err();
    assert_eq!(e, "That backup has no files for boss.");
    // james's account is gone: his files come back into boss's folder, named after him.
    let (rel, n) = restore_as(&base, &root, &id, "boss", true, Some("james")).unwrap();
    assert_eq!((rel.as_str(), n), ("boss/Restored from backup 2026-11-24 03.00 (james)", 1));
    assert_eq!(std::fs::read(root.join(&rel).join("Budget.xlsx")).unwrap(), b"james's sheet");
    // Everyone's: one folder each, without the server's own (accounts).
    let (rel, n) = restore_as(&base, &root, &id, "boss", true, Some("")).unwrap();
    assert_eq!((rel.as_str(), n), ("boss/Restored from backup 2026-11-24 03.00 (everyone)", 2));
    assert!(root.join(&rel).join("ann/Notes.docx").is_file());
    assert!(!root.join(&rel).join(".starsheets").exists());
    std::fs::remove_dir_all(&base).ok();
    std::fs::remove_dir_all(&old).ok();
}

#[test]
fn owner_restores_another_persons_folder_beside_it() {
    let (base, root, _, id) = two_people();
    std::fs::write(root.join("ann/Notes.docx"), b"changed since").unwrap();
    let (rel, n) = restore_as(&base, &root, &id, "james", true, Some("ann")).unwrap();
    assert_eq!((rel.as_str(), n), ("ann/Restored from backup 2026-11-24 03.00", 1));
    assert_eq!(std::fs::read(root.join(&rel).join("Notes.docx")).unwrap(), b"ann's notes");
    assert_eq!(std::fs::read(root.join("ann/Notes.docx")).unwrap(), b"changed since", "nothing is overwritten");
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn others_only_restore_their_own() {
    let (base, root, _, id) = two_people();
    assert_eq!(restore_as(&base, &root, &id, "ann", false, Some("james")).unwrap_err(), "You can only restore your own files.");
    assert_eq!(restore_as(&base, &root, &id, "ann", false, Some("")).unwrap_err(), "You can only restore your own files.");
    assert!(!root.join("james").read_dir().unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("Restored")));
    let (rel, _) = restore_as(&base, &root, &id, "ann", false, Some("ann")).unwrap();
    assert_eq!(rel, "ann/Restored from backup 2026-11-24 03.00");
    assert!(whose_folder(Some("james"), true, Some("../etc")).is_err());
    assert!(whose_folder(Some("james"), true, Some(".starsheets")).is_err());
    std::fs::remove_dir_all(&base).ok();
}

/// Prod on 2026-12-03 (card 211): backups off, the folder still named, its old backups deleted.
fn emptied(enabled: bool) -> (PathBuf, PathBuf) {
    let base = tmp("emptied-base");
    let to = tmp("emptied-to");
    update(&base, |s| {
        s.insert("to".into(), json!(to.to_string_lossy()));
        s.insert("key".into(), json!(new_key()));
        s.insert("on".into(), json!(true));
        s.insert("enabled".into(), json!(enabled));
    })
    .unwrap();
    (base, to)
}

#[test]
fn backups_off_with_an_emptied_folder_say_no_error() {
    // While off the panel asks quietly: an emptied folder lists none, never an error.
    let (base, to) = emptied(false);
    assert_eq!(list(&base).unwrap(), Vec::<Value>::new());
    assert_eq!(people(&base).unwrap(), Vec::<String>::new());
    assert_eq!(restore(&base, "abc", "", &base.join("out")).unwrap_err(), no_store(&to.to_string_lossy()));
    assert_eq!(start(&base).err().as_deref(), Some(DISABLED));
}

#[test]
fn an_empty_backup_folder_has_no_backups_in_plain_words() {
    let (base, to) = emptied(true);
    assert_eq!(list(&base).unwrap(), Vec::<Value>::new());
    assert_eq!(people(&base).unwrap(), Vec::<String>::new());
    let said = restore(&base, "abc", "", &base.join("out")).unwrap_err();
    assert_eq!(said, format!("There are no backups in {} yet.", to.to_string_lossy()));
    let root = tmp("emptied-root");
    std::fs::create_dir_all(root.join("ada")).unwrap();
    std::fs::write(root.join("ada/note.txt"), b"hello").unwrap();
    // The nightly run never starts a new store by itself (an unmounted share looks empty).
    let said = run_as(&base, &root, "daily").unwrap_err();
    assert!(said.starts_with(&no_store(&to.to_string_lossy())) && said.contains("Back up now"), "{said}");
    assert!(!is_repository(&to));
    // "Back up now" in the emptied folder starts new backups there with the saved key.
    run_one(&base, &root).unwrap();
    assert!(is_repository(&to));
    assert_eq!(list(&base).unwrap().len(), 1);
}

/// A folder that looks like a backup store but isn't one: rustic's error stays in the log.
#[test]
fn rustics_own_words_never_reach_a_person() {
    let (base, to) = emptied(true);
    std::fs::write(to.join("config"), b"not a config").unwrap();
    std::fs::create_dir(to.join("keys")).unwrap();
    let root = tmp("broken-root");
    let saids = [
        list(&base).unwrap_err(),
        people(&base).unwrap_err(),
        restore(&base, "abc", "", &base.join("out")).unwrap_err(),
        run_one(&base, &root).unwrap_err(),
    ];
    for said in saids {
        let lower = said.to_lowercase();
        for raw in ["rustic", "backtrace", "experienced an error", "please check", "config file"] {
            assert!(!lower.contains(raw), "{said:?} has rustic's words ({raw})");
        }
    }
    // And in the code: no rustic error is passed on as it is.
    let code = include_str!("backup.rs");
    let code = &code[..code.find("#[cfg(test)]").unwrap()];
    for code in [code, include_str!("backup_restore.rs")] {
        assert!(!code.contains("e.to_string())"), "a rustic error is passed through with e.to_string()");
    }
}

#[test]
fn a_folder_with_other_things_is_refused() {
    let d = tmp("busy");
    std::fs::write(d.join("holiday.jpg"), b"x").unwrap();
    assert!(prepare(d.to_str().unwrap(), &new_key()).is_err());
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn due_once_a_day_at_the_hour() {
    let at = |s: &str| s.parse::<jiff::Zoned>().unwrap();
    let mut s = Map::new();
    s.insert("on".into(), json!(true));
    s.insert("to".into(), json!("/backups"));
    s.insert("hour".into(), json!(3));
    assert!(due(&s, &at("2026-11-24T10:00:00+00:00[UTC]"), UP), "legacy settings still run when due");
    s.insert("enabled".into(), json!(false));
    assert!(!due(&s, &at("2026-11-24T10:00:00+00:00[UTC]"), UP), "the master switch stops scheduled runs");
    s.insert("enabled".into(), json!(true));
    s.insert("last_ok".into(), json!("2026-11-24T03:01:00Z"));
    assert!(!due(&s, &at("2026-11-24T10:00:00+00:00[UTC]"), UP));
    assert!(!due(&s, &at("2026-11-24T03:30:00+00:00[UTC]"), UP), "already done this hour");
    assert!(due(&s, &at("2026-11-25T03:00:00+00:00[UTC]"), UP));
    assert!(due(&s, &at("2026-11-26T09:00:00+00:00[UTC]"), UP), "missed one: catch up");
    s.insert("last".into(), json!({ "when": "2026-11-26T08:30:00Z", "ok": false }));
    assert!(!due(&s, &at("2026-11-26T09:00:00+00:00[UTC]"), UP), "failed 30 min ago: wait an hour");
}

/// Card 718: a new backup that is damaged stays in the list. A try each hour added one each time.
#[test]
fn after_a_damaged_new_backup_the_next_is_at_its_hour() {
    let at = |s: &str| s.parse::<jiff::Zoned>().unwrap();
    let mut s = json!({ "on": true, "to": "/backups", "hour": 3, "last_ok": "2026-11-24T03:01:00Z" }).as_object().unwrap().clone();
    s.insert("last".into(), json!({ "when": "2026-11-26T03:02:00Z", "ok": false, "message": "The disk said no." }));
    assert!(due(&s, &at("2026-11-26T09:00:00+00:00[UTC]"), UP), "control: one that failed is tried again");
    s["last"]["message"] = json!(NEW_DAMAGED);
    assert!(!due(&s, &at("2026-11-26T09:00:00+00:00[UTC]"), UP));
    assert!(due(&s, &at("2026-11-27T03:00:00+00:00[UTC]"), UP), "the next night");
    s.remove("last_ok");
    assert!(!due(&s, &at("2026-11-26T09:00:00+00:00[UTC]"), UP), "never a good one");
}

/// Card 704: a run that took the server down with it leaves only its start. A minute after each
/// restart the next one began, and took it down again.
#[test]
fn a_run_cut_off_is_tried_again_after_an_hour() {
    let at = |s: &str| s.parse::<jiff::Zoned>().unwrap();
    let mut s = json!({ "on": true, "to": "/backups", "hour": 3, "last_ok": "2026-11-24T03:01:00Z" }).as_object().unwrap().clone();
    let now = at("2026-11-26T09:00:00+00:00[UTC]");
    assert!(due(&s, &now, UP), "control: a day was missed");
    s.insert("started".into(), json!("2026-11-26T08:30:00Z"));
    assert!(!due(&s, &now, UP));
    assert!(due(&s, &at("2026-11-26T09:31:00+00:00[UTC]"), UP));
}

/// Card 704: the clock ran a year ahead for a while. Backups don't wait for that year.
#[test]
fn times_that_are_still_to_come_hold_up_no_backup() {
    let now = "2026-11-26T09:00:00+00:00[UTC]".parse::<jiff::Zoned>().unwrap();
    let ahead = json!("2027-11-26T03:00:00Z");
    let mut s = json!({ "on": true, "to": "/backups", "hour": 3, "last_ok": ahead }).as_object().unwrap().clone();
    assert!(due(&s, &now, UP), "the last good one");
    s.insert("last_ok".into(), json!("2026-11-24T03:01:00Z"));
    s.insert("last".into(), json!({ "when": ahead, "ok": false }));
    assert!(due(&s, &now, UP), "the last try");
    s.insert("started".into(), ahead);
    assert!(due(&s, &now, UP), "the start of a run cut off");
    // A clock set back by minutes isn't one that ran ahead.
    s.insert("last_ok".into(), json!("2026-11-26T09:10:00Z"));
    s.remove("last");
    s.remove("started");
    assert!(!due(&s, &now, UP));
}

/// Card 704: after a power cut the disk for the backups may come up minutes later than the server.
/// Somebody who has just installed Starbase and sets up backups sees the first one begin.
#[test]
fn only_a_server_with_backups_waits_after_a_start() {
    let now = "2026-11-26T09:00:00+00:00[UTC]".parse::<jiff::Zoned>().unwrap();
    let minutes = |n: u64| Duration::from_secs(n * 60);
    let new = json!({ "on": true, "to": "/backups", "hour": 3, "since": "2026-11-26T08:59:30Z" });
    let with = |key: &str, v: Value| {
        let mut s = new.as_object().unwrap().clone();
        s.insert(key.into(), v);
        s
    };
    for (what, old) in [
        ("a good one", with("last_ok", json!("2026-11-24T03:01:00Z"))),
        ("one that failed", with("last", json!({ "when": "2026-11-24T03:01:00Z", "ok": false }))),
        ("one cut off", with("started", json!("2026-11-24T03:01:00Z"))),
    ] {
        assert!(!due(&old, &now, minutes(4)), "{what}: the disk may not be there yet");
        assert!(due(&old, &now, minutes(5)), "{what}: five minutes are enough");
    }
    assert!(due(new.as_object().unwrap(), &now, minutes(0)), "a new installation: at once");
}

#[test]
fn time_zones_work_without_the_systems_list() {
    // Slim Docker images have no /usr/share/zoneinfo: the built-in copy still knows TZ names.
    let db = jiff::tz::TimeZoneDatabase::bundled();
    let london = db.get("Europe/London").expect("Europe/London from the built-in list");
    assert_eq!(london.iana_name(), Some("Europe/London"));
    let summer = "2026-07-01T12:00:00Z".parse::<jiff::Timestamp>().unwrap().to_zoned(london);
    assert_eq!(summer.hour(), 13, "British Summer Time");
}

// ---- card 212: backup files deleted outside Starbase (cases from the design probe)

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut v = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { v.extend(walk(&p)) } else { v.push(p) }
    }
    v.sort();
    v
}

fn plain(said: &str) -> &str {
    assert!(!said.to_lowercase().contains("rustic"), "rustic's words reached a person: {said}");
    said
}

struct Fx {
    base: PathBuf,
    root: PathBuf,
    to: PathBuf,
    /// The data files the second backup added (f1's pieces and its folder lists).
    b2: Vec<PathBuf>,
}

/// [`three_found`], made by this server itself.
fn three(name: &str) -> Fx {
    let fx = three_found(name);
    let made = times(&fx);
    update(&fx.base, |s| {
        s.insert("made".into(), json!(made));
    })
    .unwrap();
    fx
}

fn times(fx: &Fx) -> Vec<String> {
    list(&fx.base).unwrap().iter().map(|b| b["time"].as_str().unwrap().to_string()).collect()
}

/// Three backups, 3, 2 and 1 days old: f0 in all, f1 from the second, f2 only in the third. The
/// settings don't say who made them, as for a folder this server was connected to.
fn three_found(name: &str) -> Fx {
    let base = tmp(name);
    let root = base.join("files");
    std::fs::create_dir_all(root.join("james")).unwrap();
    let to = base.join("backups");
    let key = new_key();
    prepare(to.to_str().unwrap(), &key).unwrap();
    update(&base, |s| {
        s.insert("to".into(), json!(to.to_str().unwrap()));
        s.insert("key".into(), json!(key));
        s.insert("dev".into(), json!(device(&to)));
    })
    .unwrap();
    let mut b2 = vec![];
    for i in 0..3 {
        std::fs::write(root.join(format!("james/f{i}.bin")), crate::store::random_hex(200_000)).unwrap();
        let before = walk(&to.join("data"));
        let repo = open(to.to_str().unwrap(), &key).unwrap().to_indexed_ids().unwrap();
        let source = PathList::from_iter([root.clone()]).sanitize().unwrap();
        let mut so = SnapshotOptions::default().label("starbase".to_string()).host(HOST.to_string());
        so.time = Some(jiff::Zoned::now().checked_sub(jiff::Span::new().hours(24 * (3 - i))).unwrap());
        repo.backup(&BackupOptions::default().as_path(PathBuf::from(AS_PATH)), &source, so.to_snapshot().unwrap()).unwrap();
        if i == 1 {
            b2 = walk(&to.join("data")).into_iter().filter(|p| !before.contains(p)).collect();
        }
    }
    Fx { base, root, to, b2 }
}

fn ids(fx: &Fx) -> Vec<String> {
    list(&fx.base).unwrap().iter().map(|b| b["id"].as_str().unwrap().to_string()).collect()
}

#[test]
fn a_hand_deleted_backup_leaves_the_list_and_its_space_is_freed_later() {
    let fx = three("c212-one");
    let newest = ids(&fx)[0].clone();
    let file = walk(&fx.to.join("snapshots")).into_iter().find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&newest[..8])));
    std::fs::remove_file(file.unwrap_or_else(|| panic!("no snapshot file for {newest}: {:?}", walk(&fx.to.join("snapshots"))))).unwrap();
    std::fs::remove_file(fx.root.join("james/f2.bin")).unwrap();
    assert_eq!(ids(&fx).len(), 2);
    assert!(plain(&restore(&fx.base, &newest, "james", &fx.base.join("rx")).unwrap_err()).contains("couldn't be read"));
    let week_ago = (jiff::Timestamp::now() - jiff::Span::new().hours(8 * 24)).to_string();
    update(&fx.base, |s| {
        s.insert("pruned".into(), json!(week_ago));
    })
    .unwrap();
    let before = bytes_in(&fx.to);
    plain(&run_one(&fx.base, &fx.root).unwrap());
    assert_ne!(load(&fx.base)["pruned"], json!(week_ago));
    assert!(bytes_in(&fx.to) >= before, "deleted at once");
    free_marked(&fx);
    assert!(bytes_in(&fx.to) + 50_000 < before, "f2's pieces were freed: {before} -> {}", bytes_in(&fx.to));
}

#[test]
fn deleted_pieces_mark_the_damaged_backups_and_restore_brings_back_the_rest() {
    let fx = three("c212-packs");
    for p in &fx.b2 {
        std::fs::remove_file(p).unwrap();
    }
    std::fs::remove_file(fx.root.join("james/f1.bin")).unwrap();
    let was = ids(&fx);
    let said = run_one(&fx.base, &fx.root).unwrap();
    assert!(plain(&said).contains("2 older backups are damaged: files in the backup folder are missing or can't be read"), "{said}");
    let l = list(&fx.base).unwrap();
    assert_eq!(l.len(), 4);
    let marks: Vec<&Value> = l.iter().map(|b| &b["damaged"]).collect();
    assert!(marks[0].is_null() && marks[3].is_null(), "the new and the oldest backup are whole: {marks:?}");
    assert_eq!(marks[2]["unreadable"], true, "the second backup's list of files is gone");
    // Whose files (Settings > Backups) still answers: the unreadable backup is left out, no error.
    assert_eq!(people(&fx.base).unwrap(), vec!["james"]);
    assert_eq!((marks[1]["unreadable"].clone(), marks[1]["files"].clone()), (json!(false), json!(["james/f1.bin"])));
    assert_eq!(ids(&fx)[1..], was, "written over before the pieces could come back");
    let early = restore_skipping(&fx.base, &was[0], "james", &fx.base.join("early"), &|_| None).unwrap();
    assert_eq!((early.0, early.1), (2, vec!["james/f1.bin".to_string()]));
    assert!(plain(&restore(&fx.base, &was[1], "james", &fx.base.join("early2")).unwrap_err()).contains("can't be restored"));
    // Still gone a week later: written over without what was lost. Those marks stay.
    age_marks(&fx, 8, true);
    for _ in 0..2 {
        assert!(!run_one(&fx.base, &fx.root).unwrap().contains("damaged"), "said again");
    }
    let l = list(&fx.base).unwrap();
    assert!(l[1]["id"] != json!(was[0]) && l[2]["id"] != json!(was[1]), "not written over: {l:?}");
    assert_eq!((l[1]["damaged"]["files"].clone(), l[2]["damaged"]["unreadable"].clone()), (json!(["james/f1.bin"]), json!(true)));
    // The third backup: f0 and f2 come back, f1 is named; never a crash.
    let (n, skipped, _) = restore_skipping(&fx.base, l[1]["id"].as_str().unwrap(), "james", &fx.base.join("r3"), &|_| None).unwrap();
    assert_eq!((n, skipped), (2, vec!["james/f1.bin".to_string()]));
    assert!(fx.base.join("r3/f2.bin").is_file() && !fx.base.join("r3/f1.bin").exists());
    assert!(!fx.base.join("r3/f1.bin.repaired").exists(), "never a short copy of a damaged file");
    assert!(plain(&restore(&fx.base, l[2]["id"].as_str().unwrap(), "james", &fx.base.join("r2")).unwrap_err()).contains("can't be restored"));
    // The keep rules work again (no "Tree ID not found" every night).
    update(&fx.base, |s| {
        s.extend(json!({ "keep_daily": 1, "keep_weekly": 0, "keep_monthly": 0 }).as_object().unwrap().clone());
    })
    .unwrap();
    plain(&run_one(&fx.base, &fx.root).unwrap());
    plain(&run_one(&fx.base, &fx.root).unwrap());
}

/// Lost pieces whose file is still there: the next backup puts them back, for the older ones too.
#[test]
fn a_backup_puts_lost_pieces_back_from_the_live_files() {
    let fx = three("c703-live");
    let pack = |name: &str| {
        let key = load(&fx.base)["key"].as_str().unwrap().to_string();
        let repo = open(fx.to.to_str().unwrap(), &key).unwrap().to_indexed().unwrap();
        let node = repo.node_from_snapshot_path(&format!("{}:{AS_PATH}/{name}", ids(&fx)[0]), |_| true).unwrap();
        let pack = repo.get_index_entry(&node.content.unwrap()[0]).unwrap().pack.to_hex().to_string();
        fx.to.join("data").join(&pack[..2]).join(&pack)
    };
    std::fs::remove_file(pack("james/f1.bin")).unwrap();
    assert!(run_one(&fx.base, &fx.root).unwrap().contains("2 older backups are damaged"));
    for (n, id) in ids(&fx).iter().enumerate() {
        let to = fx.base.join(format!("r{n}"));
        let (_, skipped, _) = restore_skipping(&fx.base, id, "james", &to, &|_| None).unwrap();
        assert!(skipped.is_empty(), "{n}: {skipped:?}");
        assert!(n == 3 || std::fs::read(to.join("f1.bin")).unwrap() == std::fs::read(fx.root.join("james/f1.bin")).unwrap());
    }
    run_one(&fx.base, &fx.root).unwrap();
    assert!(list(&fx.base).unwrap().iter().all(|b| b["damaged"].is_null()), "still marked");
}

#[test]
fn an_emptied_index_is_mended_and_every_backup_restores() {
    let fx = three("c212-index");
    for p in walk(&fx.to.join("index")) {
        std::fs::remove_file(p).unwrap();
    }
    assert!(!plain(&run_one(&fx.base, &fx.root).unwrap()).contains("damaged"));
    for (k, b) in list(&fx.base).unwrap().iter().enumerate() {
        assert!(b["damaged"].is_null());
        let (_, skipped, _) = restore_skipping(&fx.base, b["id"].as_str().unwrap(), "james", &fx.base.join(format!("r{k}")), &|_| None).unwrap();
        assert!(skipped.is_empty());
    }
}

/// Card 407: the disk's own words name the place on the server; a drive's Manager reads this too.
#[test]
fn a_folder_that_cant_be_made_is_told_without_its_place() {
    let fx = three("c407-dest");
    std::fs::write(fx.base.join("blocker"), b"a file").unwrap();
    let id = list(&fx.base).unwrap()[0]["id"].as_str().unwrap().to_string();
    let said = restore(&fx.base, &id, "james", &fx.base.join("blocker/r")).unwrap_err();
    assert_eq!(said, "The folder for the restored files couldn't be made. The server's log has the details.");
    assert!(restore(&fx.base, &id, "james", &fx.base.join("r")).is_ok(), "control: the same backup in a folder that can be made");
}

#[test]
fn a_deleted_folder_is_never_made_again() {
    let fx = three("c212-gone");
    std::fs::remove_dir_all(&fx.to).unwrap();
    assert!(plain(&run_one(&fx.base, &fx.root).unwrap_err()).contains("isn't there"));
    assert!(plain(&list(&fx.base).unwrap_err()).contains("isn't there"));
    assert!(!fx.to.exists());
}

#[test]
fn an_emptied_folder_starts_again_only_on_the_same_disk() {
    let fx = three("c212-empty");
    let empty = || {
        std::fs::remove_dir_all(&fx.to).unwrap();
        std::fs::create_dir(&fx.to).unwrap();
    };
    empty();
    assert_eq!(list(&fx.base).unwrap().len(), 0);
    let said = run_as(&fx.base, &fx.root, "daily").unwrap();
    assert!(plain(&said).starts_with(EMPTY_STARTED), "{said}");
    assert_eq!(list(&fx.base).unwrap().len(), 1);
    empty();
    update(&fx.base, |s| {
        s.insert("dev".into(), json!(device(&fx.to).unwrap() + 1));
    })
    .unwrap();
    assert!(plain(&run_as(&fx.base, &fx.root, "daily").unwrap_err()).contains("isn't there"));
    assert!(!fx.to.join("config").exists());
    // A person clicking "Back up now" may start again in any empty folder (#482).
    assert!(plain(&run_one(&fx.base, &fx.root).unwrap()).starts_with(EMPTY_STARTED));
}

#[test]
fn deleted_config_or_keys_say_damaged_and_start_again() {
    for part in ["config", "keys"] {
        let fx = three(&format!("c212-{part}"));
        let p = fx.to.join(part);
        if p.is_dir() {
            for k in walk(&p) {
                std::fs::remove_file(k).unwrap();
            }
        } else {
            std::fs::remove_file(p).unwrap();
        }
        assert_eq!(list(&fx.base).unwrap_err(), DAMAGED);
        assert_eq!(run_one(&fx.base, &fx.root).unwrap_err(), DAMAGED);
        let key = load(&fx.base)["key"].as_str().unwrap().to_string();
        assert!(plain(&prepare(fx.to.to_str().unwrap(), &key).unwrap_err()).starts_with(DAMAGED));
        fresh(&fx.base).unwrap();
        assert_eq!(list(&fx.base).unwrap().len(), 0);
        plain(&run_one(&fx.base, &fx.root).unwrap());
        assert_eq!(list(&fx.base).unwrap().len(), 1);
    }
}

#[test]
fn delete_frees_the_space_only_that_backup_held_a_week_later() {
    let fx = three("c212-delete");
    let l = ids(&fx);
    assert!(frees(&fx.base, &l[0]).unwrap() > 50_000, "the newest alone holds f2");
    assert!(frees(&fx.base, &l[2]).unwrap() < 10_000, "the oldest holds nothing of its own");
    {
        let _busy = reserve(&fx.base, BUSY).unwrap();
        assert_eq!(delete(&fx.base, &l[0]).unwrap_err(), BUSY);
    }
    let before = bytes_in(&fx.to);
    delete(&fx.base, &l[0]).unwrap();
    assert!(bytes_in(&fx.to) + 5_000 > before, "deleted at once");
    free_marked(&fx);
    assert!(bytes_in(&fx.to) + 50_000 < before, "{before} -> {}", bytes_in(&fx.to));
    assert_eq!(ids(&fx), l[1..].to_vec());
    assert_eq!(delete(&fx.base, &l[0]).unwrap_err(), "That backup isn't there any more.");
}

#[test]
fn the_folder_note_is_written_kept_and_ignored() {
    let fx = three("c212-readme");
    assert!(fx.to.join(README).is_file());
    std::fs::remove_file(fx.to.join(README)).unwrap();
    plain(&run_one(&fx.base, &fx.root).unwrap());
    assert!(fx.to.join(README).is_file());
    let only = tmp("c212-note");
    std::fs::write(only.join(README), "x").unwrap();
    assert_eq!(found(&only), Found::Empty);
    assert_eq!(prepare(only.to_str().unwrap(), &new_key()).unwrap(), "made");
}

/// Card 407: the backup folder now leads somewhere else than when it was chosen. Only when that is
/// known to be among the files is there no backup; what can't be told is logged and it goes on.
#[test]
fn a_backup_runs_when_nobody_can_tell_where_its_folder_leads() {
    let (base, to) = (tmp("c407-tell"), tmp("c407-tell-to"));
    let to = to.to_str().unwrap();
    let was = json!({"to": to, "is": "/somewhere/else"});
    // No files folder to compare with: it can't be told.
    assert!(among_the_files(to, &base, &base.join("gone")).is_err(), "control: not known");
    assert_eq!(still_outside(&base, to, Some(&was), &base.join("gone")), Ok(()));
    let said = still_outside(&base, to, Some(&was), Path::new(to)).unwrap_err();
    assert!(said.starts_with("That folder lies inside the files Starbase shows."), "control: known to be among them: {said}");
}

/// Where the folder leads is only remembered: a full data disk is no reason for no backup.
#[test]
fn a_backup_runs_when_its_settings_can_not_be_saved() {
    let (base, to) = (tmp("c407-full"), tmp("c407-full-to"));
    let to = to.to_str().unwrap();
    // The settings are written beside themselves first: a folder in that place stops it.
    let block = base.join(".starsheets-backup.json.tmp");
    std::fs::create_dir(&block).unwrap();
    assert!(update(&base, |_| {}).is_err(), "control: nothing can be saved");
    assert_eq!(still_outside(&base, to, None, &base), Ok(()));
    std::fs::remove_dir(&block).unwrap();
    assert_eq!(still_outside(&base, to, None, &base), Ok(()));
    assert_eq!(load(&base).get(OUTSIDE), Some(&outside_now(to)), "control: remembered when it can be");
}

/// "A backup is running" is said of this server's backups only. (The mark was one for the whole
/// process: in the tests, many servers side by side, one's backup had another's delete refused.)
#[test]
fn a_backup_of_one_server_holds_up_no_other() {
    let (here, there) = (tmp("c407-here"), tmp("c407-there"));
    let run = start(&here).unwrap();
    assert_eq!(delete(&here, "x").unwrap_err(), BUSY, "control: its own waits");
    assert_eq!(start(&here).err().as_deref(), Some("A backup is running already."), "control");
    assert_ne!(delete(&there, "x").unwrap_err(), BUSY);
    let other = start(&there);
    assert!(other.is_ok(), "{:?}", other.err());
    drop(run);
    assert_ne!(delete(&here, "x").unwrap_err(), BUSY, "control: free again");
    assert_eq!(delete(&there, "x").unwrap_err(), BUSY, "the other's is still running");
}

/// Card 379: a backup holds a copy of the photo index: Photos makes it before the files are read.
/// Read from the backup itself, as a restore never gives the settings folder back.
#[tokio::test]
async fn a_backup_carries_a_fresh_copy_of_the_photo_index() {
    let (app, _ip, _boss) = crate::tests::owned().await;
    let _photos = crate::photos::service(&app.store).expect("photos starts");
    let base = tmp("photo-index");
    let to = base.join("backups");
    let key = new_key();
    prepare(to.to_str().unwrap(), &key).unwrap();
    update(&base, |s| {
        s.insert("to".into(), json!(to.to_str().unwrap()));
        s.insert("key".into(), json!(key));
    })
    .unwrap();
    let name = crate::photos::index_copy::META_COPY;
    assert!(!app.store.meta().join(name).exists(), "control: no copy yet");
    run_one(&base, &app.store.root).unwrap();
    let kept = list(&base).unwrap();
    assert_eq!(kept.len(), 1, "{kept:?}");
    let repo = open(to.to_str().unwrap(), &key).unwrap().to_indexed().unwrap();
    let (node, _) = top(&repo, kept[0]["id"].as_str().unwrap()).unwrap();
    let held: Vec<(PathBuf, u64)> = repo.ls(&node, &LsOptions::default()).unwrap().map(|r| r.map(|(p, n)| (p, n.meta.size)).unwrap()).collect();
    assert!(held.iter().any(|(p, _)| p.ends_with(".starsheets/users.json")), "control: the settings folder is in it: {held:?}");
    assert!(held.iter().any(|(p, size)| p.ends_with(name) && *size > 0), "the backup holds no copy of the photo index: {held:?}");
}

// ---- card 703: backups found in the folder stay

/// Keeps only the newest day's backup, so that anything older goes at the next run.
fn keep_one_day(base: &Path) {
    update(base, |s| {
        s.extend(json!({ "keep_daily": 1, "keep_weekly": 0, "keep_monthly": 0 }).as_object().unwrap().clone());
    })
    .unwrap();
}

/// A backup made `hours` from now (before now: a negative number).
fn dated(to: &Path, key: &str, root: &Path, hours: i64) {
    let repo = open(to.to_str().unwrap(), key).unwrap().to_indexed_ids().unwrap();
    let mut so = SnapshotOptions::default().host(HOST.to_string());
    so.time = Some(jiff::Zoned::now().checked_add(jiff::Span::new().hours(hours)).unwrap());
    let source = PathList::from_iter([root.to_path_buf()]).sanitize().unwrap();
    repo.backup(&BackupOptions::default().as_path(PathBuf::from(AS_PATH)), &source, so.to_snapshot().unwrap()).unwrap();
}

/// A lost server's backups, a new server connected to them with the recovery key, its first backup:
/// the last good one, of the same day, is still there. All through the routes the page uses.
#[tokio::test]
async fn a_new_server_keeps_the_backups_it_finds() {
    let (old, _, key, morning) = two_people();
    let to = old.join("backups");
    // An older one too: the keep rules always keep the oldest of all.
    dated(&to, &key, &old.join("files"), -72);
    let (app, ip, boss) = crate::tests::owned().await;
    let set = json!({ "to": to.to_str().unwrap(), "key": key, "on": false, "hour": 3 });
    let r = crate::tests::post(&app, &ip, "/api/backup", &boss, set).await;
    assert_eq!((r.status, r.json["result"].as_str()), (200, Some("found")), "{}", r.json);
    for n in 2..=3 {
        assert_eq!(crate::tests::post(&app, &ip, "/api/backup/run", &boss, json!({})).await.status, 200);
        while running(&app.base) {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(load(&app.base)["last"]["ok"], true, "{:?}", load(&app.base)["last"]);
        let l = crate::tests::send(&app, &ip, "GET", "/api/backup/list", &boss, &[], vec![]).await.json;
        let kept: Vec<&str> = l.as_array().unwrap().iter().filter_map(|b| b["id"].as_str()).collect();
        assert!(kept.contains(&morning.as_str()), "run {n}: the found backup is gone: {kept:?}");
        // Of its own two of today only the newest stays (unless midnight fell between them).
        assert!(kept.len() == 3 || n == 3, "{kept:?}");
    }
    restore(&app.base, &morning, "james", &app.base.join("back")).unwrap();
    std::fs::remove_dir_all(&old).ok();
}

/// Settings from before `made`: a good backup is no proof that this server made what is there.
#[test]
fn settings_without_the_list_adopt_nothing() {
    let fx = three_found("c703-old");
    let found = ids(&fx);
    update(&fx.base, |s| {
        s.insert("last_ok".into(), json!("2026-12-01T03:00:00Z"));
    })
    .unwrap();
    keep_one_day(&fx.base);
    run_one(&fx.base, &fx.root).unwrap();
    let kept = ids(&fx);
    assert!(found.iter().all(|id| kept.contains(id)), "{found:?} -> {kept:?}");
    assert_eq!(kept.len(), 4);
}

#[test]
fn its_own_old_backups_are_thinned_beside_found_ones() {
    let fx = three_found("c703-own");
    let (id, time) = (ids(&fx), times(&fx));
    update(&fx.base, |s| {
        s.insert("made".into(), json!([time[1]]));
    })
    .unwrap();
    keep_one_day(&fx.base);
    let said = run_one(&fx.base, &fx.root).unwrap();
    assert!(said.contains("; 1 old backup removed"), "{said}");
    let kept = ids(&fx);
    assert_eq!(kept.len(), 3);
    assert_eq!(kept[1..], [id[0].clone(), id[2].clone()]);
}

/// A clock that ran ahead: the new backup looks like the oldest one.
#[test]
fn the_backup_just_made_is_never_thinned() {
    let fx = three("c703-clock");
    let key = load(&fx.base)["key"].as_str().unwrap().to_string();
    dated(&fx.to, &key, &fx.root, 72);
    let ahead = times(&fx);
    update(&fx.base, |s| {
        s.insert("made".into(), json!(ahead));
    })
    .unwrap();
    keep_one_day(&fx.base);
    run_one(&fx.base, &fx.root).unwrap();
    let kept = times(&fx);
    assert_eq!(kept.len(), 2, "{ahead:?} -> {kept:?}");
    assert!(!ahead.contains(&kept[1]), "the new one went: {kept:?}");
}

/// Card 704: a share that only takes new files. The backup is good, so nobody is told that backups
/// have stopped.
#[test]
fn a_backup_is_good_when_old_ones_can_not_be_removed() {
    let fx = three("c704-add-only");
    keep_one_day(&fx.base);
    let key = load(&fx.base)["key"].as_str().unwrap().to_string();
    let add_only = ConfigOptions::default().set_append_only(true);
    open(fx.to.to_str().unwrap(), &key).unwrap().apply_config(&add_only).unwrap();
    let said = run_one(&fx.base, &fx.root);
    assert_eq!(ids(&fx).len(), 4, "control: the new one is there, and no old one could go");
    assert!(said.as_ref().is_ok_and(|m| m.starts_with("Backed up ")), "{said:?}");
    let s = load(&fx.base);
    assert!(s["last"]["ok"] == true && s.contains_key("last_ok"), "{}", s["last"]);
}

/// A full data disk: the list can't be saved, so nothing is thinned; the try is remembered, so the
/// next one isn't a minute later; and once there is room again, both are in the file.
#[test]
fn nothing_is_thinned_when_the_settings_can_not_be_saved() {
    let fx = three("c703-full");
    keep_one_day(&fx.base);
    update(&fx.base, |s| {
        s.insert("on".into(), json!(true));
        s.insert("last_ok".into(), json!("2026-12-01T03:00:00Z"));
    })
    .unwrap();
    assert!(due(&load(&fx.base), &jiff::Zoned::now(), UP), "control: a backup is due");
    let block = fx.base.join(".starsheets-backup.json.tmp");
    std::fs::create_dir(&block).unwrap();
    run_as(&fx.base, &fx.root, "daily").unwrap();
    assert_eq!(ids(&fx).len(), 4, "thinned without the list saved");
    assert!(!due(&load(&fx.base), &jiff::Zoned::now(), UP), "due again a minute later");
    let later = jiff::Zoned::now().checked_add(jiff::Span::new().hours(27)).unwrap();
    assert!(due(&load(&fx.base), &later, UP), "control: due again the next day");
    let on_disk = || serde_json::from_slice::<Value>(&std::fs::read(settings_path(&fx.base)).unwrap()).unwrap();
    assert_eq!(on_disk()["last_ok"], "2026-12-01T03:00:00Z", "control: nothing was saved");
    std::fs::remove_dir(&block).unwrap();
    let unsaved = times(&fx)[0].clone();
    update(&fx.base, |_| {}).unwrap();
    assert!(on_disk()["made"].as_array().unwrap().contains(&json!(unsaved)), "{}", on_disk());
    assert_ne!(on_disk()["last_ok"], "2026-12-01T03:00:00Z");
    // Its own again: the next run thins the four of them.
    run_one(&fx.base, &fx.root).unwrap();
    assert_eq!(ids(&fx).len(), 1);
}

/// Another server on the same folder may be using pieces this one no longer needs: they are only
/// marked, and a backup that turns out to hold them is not taken for a damaged one.
#[test]
fn space_is_freed_later_when_the_folder_holds_others_backups() {
    let fx = three_found("c703-shared");
    let time = times(&fx);
    update(&fx.base, |s| {
        s.insert("made".into(), json!([time[0]]));
    })
    .unwrap();
    keep_one_day(&fx.base);
    let key = load(&fx.base)["key"].as_str().unwrap().to_string();
    // The other server has read what is there, f2 with it, and is still working on its backup.
    let theirs = open(fx.to.to_str().unwrap(), &key).unwrap().to_indexed_ids().unwrap();
    let their_files = tmp("c703-theirs");
    std::fs::create_dir_all(their_files.join("ann")).unwrap();
    std::fs::rename(fx.root.join("james/f2.bin"), their_files.join("ann/f2.bin")).unwrap();
    let packs = packs_on_disk(&fx.to).unwrap();
    assert!(run_one(&fx.base, &fx.root).unwrap().contains("1 old backup removed"));
    assert!(packs.is_subset(&packs_on_disk(&fx.to).unwrap()), "pieces were deleted at once");
    let source = PathList::from_iter([their_files.clone()]).sanitize().unwrap();
    let so = SnapshotOptions::default().host(HOST.to_string());
    let sn = theirs.backup(&BackupOptions::default().as_path(PathBuf::from(AS_PATH)), &source, so.to_snapshot().unwrap()).unwrap();
    // This server's next night finds the pieces in use and takes them back at once.
    for night in 1..=2 {
        let said = run_one(&fx.base, &fx.root).unwrap();
        assert!(!said.contains("damaged"), "night {night}: {said}");
        let l = list(&fx.base).unwrap();
        let there = l.iter().find(|b| b["id"] == json!(sn.id.to_string()));
        assert!(there.is_some_and(|b| b["damaged"].is_null()), "night {night}: their backup was written over or marked: {l:?}");
    }
    let back = fx.base.join("theirs-back");
    let (n, skipped, _) = restore_skipping(&fx.base, &sn.id.to_string(), "ann", &back, &|_| None).unwrap();
    assert_eq!((n, skipped.len()), (1, 0));
    assert_eq!(std::fs::read(back.join("f2.bin")).unwrap(), std::fs::read(their_files.join("ann/f2.bin")).unwrap());
}

/// In any folder, also one whose backups are all this server's own: another server's first backup
/// may be on its way there.
#[test]
fn nothing_is_deleted_for_good_within_a_week() {
    let opts = freeing();
    assert_eq!((opts.instant_delete, opts.keep_marked.get_hours()), (false, 7 * 24));
    for own in [true, false] {
        let fx = if own { three("c703-hand") } else { three_found("c703-hand") };
        let packs = packs_on_disk(&fx.to).unwrap();
        delete(&fx.base, &ids(&fx)[0]).unwrap();
        assert_eq!(ids(&fx).len(), 2);
        assert!(packs.is_subset(&packs_on_disk(&fx.to).unwrap()), "own folder: {own}");
    }
}

/// The file holds the recovery key: what can't be read is never written over, and set-up says so
/// before it locks a folder with a key nobody has seen.
#[tokio::test]
async fn unreadable_settings_are_never_written_over() {
    let (app, ip, boss) = crate::tests::owned().await;
    let to = tmp("c703-bad-to");
    for bad in [&b"{\"key\": \"abcd"[..], b"", b"[]"] {
        std::fs::write(settings_path(&app.base), bad).unwrap();
        for body in [json!({ "to": to.to_str().unwrap(), "on": true, "hour": 3 }), json!({ "enabled": false })] {
            let r = crate::tests::post(&app, &ip, "/api/backup", &boss, body).await;
            assert!(r.status >= 400, "{}", r.json);
            assert!(r.json["error"].as_str().unwrap().starts_with("Starbase can't read its backup settings"), "{}", r.json);
        }
        assert!(start(&app.base).err().unwrap().starts_with("Starbase can't read its backup settings"));
        assert_eq!(std::fs::read(settings_path(&app.base)).unwrap(), bad);
        assert!(!is_repository(&to), "a folder was locked with a key nobody has seen");
    }
    std::fs::remove_file(settings_path(&app.base)).unwrap();
    let r = crate::tests::post(&app, &ip, "/api/backup", &boss, json!({ "to": to.to_str().unwrap(), "on": false })).await;
    assert_eq!(r.status, 200, "control: without that file it can be set up: {}", r.json);
}

#[tokio::test]
async fn a_typed_key_needs_backups_in_the_folder() {
    let (app, ip, boss) = crate::tests::owned().await;
    let to = tmp("c703-unmounted");
    for folder in [to.clone(), to.join("missing")] {
        let r = crate::tests::post(&app, &ip, "/api/backup", &boss, json!({ "to": folder.to_str().unwrap(), "key": new_key(), "on": true })).await;
        assert_eq!((r.status, r.json["error"].as_str()), (400, Some("There are no backups in that folder. Is the right disk mounted?")));
    }
    assert!(!to.join("missing").exists() && !is_repository(&to));
    assert!(load(&app.base).get("to").is_none());
    let r = crate::tests::post(&app, &ip, "/api/backup", &boss, json!({ "to": to.to_str().unwrap(), "on": false })).await;
    assert_eq!(r.status, 200, "control: without a key an empty folder starts new backups: {}", r.json);
}

/// Damage in a folder with others' backups: named in Settings, but no backup there is written over,
/// and this server's own go on.
#[test]
fn a_damaged_backup_found_in_the_folder_is_only_marked() {
    let fx = three_found("c703-damaged");
    let found = ids(&fx);
    update(&fx.base, |s| {
        s.insert("made".into(), json!([]));
    })
    .unwrap();
    keep_one_day(&fx.base);
    let key = load(&fx.base)["key"].as_str().unwrap().to_string();
    let repo = open(fx.to.to_str().unwrap(), &key).unwrap().to_indexed().unwrap();
    let node = repo.node_from_snapshot_path(&format!("{}:{AS_PATH}/james/f2.bin", found[0]), |_| true).unwrap();
    let pack = repo.get_index_entry(&node.content.unwrap()[0]).unwrap().pack.to_hex().to_string();
    std::fs::remove_file(fx.to.join("data").join(&pack[..2]).join(&pack)).unwrap();
    std::fs::remove_file(fx.root.join("james/f2.bin")).unwrap();
    assert!(run_one(&fx.base, &fx.root).unwrap().contains("1 older backup is damaged"));
    let again = run_one(&fx.base, &fx.root).unwrap();
    assert!(!again.contains("damaged"), "said every night: {again}");
    let l = list(&fx.base).unwrap();
    assert_eq!(l.iter().find(|b| b["id"] == json!(found[0])).unwrap()["damaged"]["files"], json!(["james/f2.bin"]), "{l:?}");
    let kept = ids(&fx);
    assert!(found.iter().all(|id| kept.contains(id)), "{found:?} -> {kept:?}");
    assert_eq!(kept.len(), 4, "its own two of today are thinned to one");
}

/// A folder's list deleted outside Starbase, on a day when other pieces wait to be deleted: the
/// next backup stores it again, so the newest backup always restores.
#[test]
fn a_lost_folder_list_is_stored_again_while_pieces_wait() {
    for own in [true, false] {
        let fx = if own { three("c703-list") } else { three_found("c703-list") };
        std::fs::create_dir_all(fx.root.join("james/keep")).unwrap();
        std::fs::write(fx.root.join("james/keep/k.txt"), b"keep me").unwrap();
        keep_one_day(&fx.base);
        for n in 0..3 {
            std::fs::write(fx.root.join("james/note.txt"), format!("night {n}")).unwrap();
            run_one(&fx.base, &fx.root).unwrap();
        }
        let key = load(&fx.base)["key"].as_str().unwrap().to_string();
        let repo = open(fx.to.to_str().unwrap(), &key).unwrap().to_indexed().unwrap();
        let node = repo.node_from_snapshot_path(&format!("{}:{AS_PATH}/james/keep", ids(&fx)[0]), |_| true).unwrap();
        let pack = repo.get_index_entry(&node.subtree.unwrap()).unwrap().pack.to_hex().to_string();
        drop_cache(&repo.config().id.to_hex());
        std::fs::remove_file(fx.to.join("data").join(&pack[..2]).join(&pack)).unwrap();
        for night in 1..=2 {
            std::fs::write(fx.root.join("james/note.txt"), format!("after {night}")).unwrap();
            run_one(&fx.base, &fx.root).unwrap();
            let dest = fx.base.join(format!("r{night}"));
            let back = restore_skipping(&fx.base, &ids(&fx)[0], "james", &dest, &|_| None);
            assert!(back.as_ref().is_ok_and(|b| b.1.is_empty()), "own {own}, night {night}: {back:?}");
            assert!(dest.join("keep/k.txt").is_file(), "own {own}, night {night}");
        }
    }
}

/// Pieces that can't be seen for one run (a share half connected) and are there again after it:
/// every backup restores, and none is still called damaged.
#[test]
fn pieces_away_for_one_run_cost_no_backup() {
    for own in [true, false] {
        for how in ["emptied", "no data folder", "one folder unreadable"] {
            let fx = if own { three("c703-away") } else { three_found("c703-away") };
            // Only the older backups have it, so no new backup brings it back.
            std::fs::remove_file(fx.root.join("james/f0.bin")).unwrap();
            let (data, away, before) = (fx.to.join("data"), fx.base.join("away"), ids(&fx));
            let one = walk(&data)[0].parent().unwrap().to_path_buf();
            let gone = if how == "one folder unreadable" { &one } else { &data };
            std::fs::rename(gone, &away).unwrap();
            match how {
                "emptied" => (0..256).for_each(|i| std::fs::create_dir_all(data.join(format!("{i:02x}"))).unwrap()),
                // Listing a file fails, also for root (a test may run as root: no use taking rights away).
                "one folder unreadable" => std::fs::write(&one, b"").unwrap(),
                _ => {}
            }
            let during = run_one(&fx.base, &fx.root);
            if how != "emptied" {
                assert!(plain(during.as_ref().unwrap_err()).starts_with("Part of the backup folder can't be read"), "{how}: {during:?}");
                assert_eq!(ids(&fx), before, "{how}: something was changed");
                assert!(list(&fx.base).unwrap().iter().all(|b| b["damaged"].is_null()), "{how}: marked");
            }
            if how == "one folder unreadable" {
                std::fs::remove_file(&one).unwrap();
            }
            for p in walk(&away) {
                let to = gone.join(p.strip_prefix(&away).unwrap());
                std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                std::fs::rename(&p, to).unwrap();
            }
            let said = run_one(&fx.base, &fx.root).unwrap();
            assert!(!said.contains("damaged"), "own {own}, {how}: {said}");
            let l = list(&fx.base).unwrap();
            assert!(before.iter().all(|id| l.iter().any(|b| b["id"] == json!(id))), "own {own}, {how}: a backup was written over");
            for (n, b) in l.iter().enumerate() {
                assert!(b["damaged"].is_null(), "own {own}, {how}: still marked: {b}");
                let back = restore_skipping(&fx.base, b["id"].as_str().unwrap(), "james", &fx.base.join(format!("a{n}")), &|_| None);
                assert!(back.as_ref().is_ok_and(|b| b.1.is_empty()), "own {own}, {how}: {back:?}");
            }
        }
    }
}

/// Another server's very first backup is in no list until it is done: this server, whose own
/// backups are all it sees, only marks its pieces.
#[test]
fn a_second_servers_unfinished_first_backup_keeps_its_pieces() {
    let fx = three("c703-first");
    keep_one_day(&fx.base);
    let key = load(&fx.base)["key"].as_str().unwrap().to_string();
    let theirs = tmp("c703-first-theirs");
    std::fs::create_dir_all(theirs.join("ann")).unwrap();
    std::fs::write(theirs.join("ann/big.bin"), crate::store::random_hex(200_000)).unwrap();
    let before = walk(&fx.to.join("snapshots"));
    dated(&fx.to, &key, &theirs, 0);
    let sn = walk(&fx.to.join("snapshots")).into_iter().find(|p| !before.contains(p)).unwrap();
    let id = sn.file_name().unwrap().to_string_lossy().into_owned();
    // Not finished: the pieces are there, the backup itself isn't yet.
    std::fs::rename(&sn, fx.base.join("unfinished")).unwrap();
    let packs = walk(&fx.to.join("data"));
    for _ in 0..2 {
        assert!(run_one(&fx.base, &fx.root).unwrap().contains("removed"), "control: old backups went, so space was freed");
    }
    let now = walk(&fx.to.join("data"));
    assert!(packs.iter().all(|p| now.contains(p)), "pieces were deleted at once");
    std::fs::rename(fx.base.join("unfinished"), &sn).unwrap();
    assert!(!run_one(&fx.base, &fx.root).unwrap().contains("damaged"));
    let back = fx.base.join("ann-back");
    let (n, skipped, _) = restore_skipping(&fx.base, &id, "ann", &back, &|_| None).unwrap();
    assert_eq!((n, skipped.len()), (1, 0));
    assert_eq!(std::fs::read(back.join("big.bin")).unwrap(), std::fs::read(theirs.join("ann/big.bin")).unwrap());
}

/// One folder of pieces that can't be listed (a failing disk) costs a restore the files in it, by
/// name, and no others.
#[test]
fn an_unreadable_folder_of_pieces_doesnt_stop_a_restore() {
    let (fx, one) = loop {
        let fx = three("c703-restore-part");
        let pack = pack_of(&fx, &ids(&fx)[0], "james/f2.bin");
        let one = pack.parent().unwrap().to_path_buf();
        // Now and then another pack's name starts with the same two letters.
        if walk(&fx.to.join("data")).iter().filter(|p| p.starts_with(&one)).count() == 1 {
            break (fx, one);
        }
    };
    let id = ids(&fx)[0].clone();
    std::fs::rename(&one, fx.base.join("away")).unwrap();
    std::fs::write(&one, b"").unwrap();
    let back = fx.base.join("back");
    let (n, skipped, _) = restore_skipping(&fx.base, &id, "james", &back, &|_| None).unwrap();
    assert_eq!((n, skipped), (2, vec!["james/f2.bin".to_string()]));
    assert!(back.join("f0.bin").is_file() && back.join("f1.bin").is_file() && !back.join("f2.bin").exists());
    std::fs::rename(fx.to.join("data"), fx.base.join("data-away")).unwrap();
    let e = restore(&fx.base, &id, "james", &fx.base.join("none")).unwrap_err();
    assert!(plain(&e).starts_with("Part of the backup folder can't be read"), "{e}");
    assert!(!fx.base.join("none").exists());
}

/// The list of one folder is gone: the rest comes back, each file in its own folder, and that
/// folder is named. On the first day, once it is marked, and once the backup was written over.
#[test]
fn a_backup_without_one_folders_list_restores_the_rest() {
    let fx = three("c703-one-list");
    let key = load(&fx.base)["key"].as_str().unwrap().to_string();
    std::fs::create_dir_all(fx.root.join("james/keep")).unwrap();
    std::fs::write(fx.root.join("james/keep/k.txt"), b"keep me").unwrap();
    std::fs::write(fx.root.join("james/z.txt"), b"after it").unwrap();
    let known = times(&fx);
    dated(&fx.to, &key, &fx.root, -240);
    std::fs::write(fx.root.join("james/note.txt"), b"so that the lists above it are in another pack").unwrap();
    std::fs::create_dir_all(fx.root.join("james/more")).unwrap();
    std::fs::write(fx.root.join("james/more/m.txt"), b"a folder that stays").unwrap();
    dated(&fx.to, &key, &fx.root, -216);
    let all = times(&fx);
    let time = all.iter().filter(|t| !known.contains(t)).max().unwrap().clone();
    update(&fx.base, |s| {
        s.insert("made".into(), json!(all));
    })
    .unwrap();
    let now = || list(&fx.base).unwrap().into_iter().find(|b| b["time"] == json!(time)).unwrap();
    let id = || now()["id"].as_str().unwrap().to_string();
    let first = id();
    let pack = pack_of(&fx, &first, "james/keep");
    drop_cache(&open(fx.to.to_str().unwrap(), &key).unwrap().config().id.to_hex());
    std::fs::remove_file(pack).unwrap();
    std::fs::remove_dir_all(fx.root.join("james/keep")).unwrap();
    let check = |when: &str| {
        for (inside, at) in [("james", ""), ("", "james")] {
            let back = fx.base.join(format!("{when}-{at}"));
            let got = restore_skipping(&fx.base, &id(), inside, &back, &|_| None);
            assert_eq!(got, Ok((6, vec!["james/keep (the whole folder)".to_string()], 0)), "{when}");
            let mut there: Vec<String> = walk(&back).iter().map(|p| p.strip_prefix(back.join(at)).unwrap().to_string_lossy().into_owned()).collect();
            there.sort();
            assert_eq!(there, ["f0.bin", "f1.bin", "f2.bin", "more/m.txt", "note.txt", "z.txt"], "{when}");
        }
        // In a shared drive the asker is not in, it is not named.
        let closed = |p: &str| p.starts_with("james/keep").then(|| "+d".to_string());
        assert_eq!(restore_skipping(&fx.base, &id(), "james", &fx.base.join(format!("{when}-closed")), &closed), Ok((6, vec![], 1)), "{when}");
    };
    check("first day");
    run_one(&fx.base, &fx.root).unwrap();
    assert_eq!(now()["damaged"], json!({ "count": 1, "files": ["james/keep"], "unreadable": false }));
    check("marked");
    assert_eq!(id(), first);
    age_marks(&fx, 8, true);
    for _ in 0..2 {
        run_one(&fx.base, &fx.root).unwrap();
        assert_ne!(id(), first, "control: written over");
    }
    check("written over");
}

/// A clean-up that didn't work (a damaged backup stops it) is tried again at the next run.
#[test]
fn a_clean_up_that_failed_is_not_counted() {
    let fx = three_found("c703-again");
    std::fs::remove_file(pack_of(&fx, &ids(&fx)[0], "james/f2.bin")).unwrap();
    std::fs::remove_file(fx.root.join("james/f2.bin")).unwrap();
    let ago = |hours: i64| json!((jiff::Timestamp::now() - jiff::Span::new().hours(hours)).to_string());
    for hours in [8 * 24, 24] {
        update(&fx.base, |s| {
            s.insert("pruned".into(), ago(hours));
        })
        .unwrap();
        // A day after the last one no clean-up is due, but a backup deleted by hand asks for one.
        if hours == 24 {
            delete(&fx.base, &ids(&fx)[3]).unwrap();
        } else {
            run_one(&fx.base, &fx.root).unwrap();
        }
        assert!(clean_up_wanted(&fx), "{hours}");
    }
    delete(
        &fx.base,
        &ids(&fx).iter().find(|id| list(&fx.base).unwrap().iter().any(|b| b["id"] == json!(id) && b["damaged"].is_object())).unwrap().clone(),
    )
    .unwrap();
    assert!(!clean_up_wanted(&fx), "control: without the damaged backup it works");
}

/// `snapshots`, or a backup in it, that can't be read isn't a folder without backups: nothing is
/// marked for deleting, let alone deleted.
#[test]
fn backups_that_cant_be_read_stop_the_clean_up() {
    for how in ["folder unreadable", "folder missing", "one backup unreadable"] {
        let fx = three("c703-snaps");
        let before = ids(&fx);
        clean_up_due(&fx);
        let snaps = fx.to.join("snapshots");
        let gone = if how == "one backup unreadable" { snapshot_file(&fx, &before[0]) } else { snaps };
        let away = fx.base.join("away");
        std::fs::rename(&gone, &away).unwrap();
        // Reading these fails, also for root (a test may run as root: no use taking rights away).
        match how {
            "folder unreadable" => std::fs::write(&gone, b"").unwrap(),
            "one backup unreadable" => std::fs::create_dir(&gone).unwrap(),
            _ => {}
        }
        let during = run_one(&fx.base, &fx.root);
        assert!(plain(during.as_ref().unwrap_err()).starts_with("Part of the backup folder can't be read"), "{how}: {during:?}");
        if gone.is_dir() {
            std::fs::remove_dir(&gone).unwrap();
        } else {
            std::fs::remove_file(&gone).ok();
        }
        std::fs::rename(&away, &gone).unwrap();
        assert_eq!(marked_packs(&fx).len(), 0, "{how}: pieces marked");
        assert_eq!(ids(&fx), before);
        assert_eq!(restore(&fx.base, &before[0], "james", &fx.base.join("r")), Ok(3), "{how}");
    }
}

/// No backups in the folder, though this server made some and their pieces are there: they may come
/// back, so that is no reason to throw every piece away.
#[test]
fn a_clean_up_without_any_backup_is_refused() {
    let fx = three("c703-none");
    let before = ids(&fx);
    let packs = packs_on_disk(&fx.to).unwrap();
    clean_up_due(&fx);
    let files = walk(&fx.to.join("snapshots"));
    for (n, f) in files.iter().enumerate() {
        std::fs::rename(f, fx.base.join(format!("sn{n}"))).unwrap();
    }
    run_one(&fx.base, &fx.root).unwrap();
    assert!(marked_packs(&fx).iter().all(|(id, _)| !packs.contains(id)), "pieces marked");
    for (n, f) in files.iter().enumerate() {
        std::fs::rename(fx.base.join(format!("sn{n}")), f).unwrap();
    }
    assert_eq!(restore(&fx.base, &before[0], "james", &fx.base.join("r")), Ok(3));
    // Deleted by hand in Starbase, down to the last one, their space does become free.
    for id in ids(&fx) {
        delete(&fx.base, &id).unwrap();
    }
    assert!(!clean_up_wanted(&fx));
    assert!(!marked_packs(&fx).is_empty());
    free_marked(&fx);
    assert_eq!(packs_on_disk(&fx.to).unwrap().len(), 0);
}

/// A clean-up marks a second server's pieces before that server has listed what is in them. Once
/// it has, a later mend of the index knows them whichever of the two it reads first.
#[test]
fn a_second_servers_pieces_marked_early_are_known_after_a_mend() {
    let fx = three("c703-bare");
    keep_one_day(&fx.base);
    let key = load(&fx.base)["key"].as_str().unwrap().to_string();
    let theirs = tmp("c703-bare-theirs");
    std::fs::create_dir_all(theirs.join("ann")).unwrap();
    std::fs::write(theirs.join("ann/big.bin"), crate::store::random_hex(200_000)).unwrap();
    let before = [walk(&fx.to.join("snapshots")), walk(&fx.to.join("index"))].concat();
    dated(&fx.to, &key, &theirs, 0);
    let after = [walk(&fx.to.join("snapshots")), walk(&fx.to.join("index"))].concat();
    let new: Vec<PathBuf> = after.into_iter().filter(|p| !before.contains(p)).collect();
    let is_backup = |p: &Path| p.starts_with(fx.to.join("snapshots"));
    for (n, p) in new.iter().enumerate() {
        std::fs::rename(p, fx.base.join(format!("new{n}"))).unwrap();
    }
    run_one(&fx.base, &fx.root).unwrap();
    assert!(marked_packs(&fx).iter().any(|(_, pieces)| *pieces == 0), "control: marked before they were listed");
    let back = |backup: bool| {
        for (n, p) in new.iter().enumerate().filter(|(_, p)| is_backup(p) == backup) {
            std::fs::rename(fx.base.join(format!("new{n}")), p).unwrap();
        }
    };
    back(false);
    // Damage of its own: the index is mended.
    std::fs::remove_file(pack_of(&fx, &ids(&fx)[0], "james/f1.bin")).unwrap();
    run_one(&fx.base, &fx.root).unwrap();
    assert!(marked_packs(&fx).iter().all(|(_, pieces)| *pieces > 0), "still marked without what is in them");
    back(true);
    run_one(&fx.base, &fx.root).unwrap();
    let id = new.iter().find(|p| is_backup(p)).unwrap().file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(restore_skipping(&fx.base, &id, "ann", &fx.base.join("r"), &|_| None), Ok((1, vec![], 0)));
}

/// Found damaged once, then the server was off for a week: the first look after that writes nothing
/// over, and neither does another one that day.
#[test]
fn a_week_without_looking_writes_nothing_over() {
    let fx = three("c703-off");
    std::fs::remove_file(pack_of(&fx, &ids(&fx)[0], "james/f2.bin")).unwrap();
    std::fs::remove_file(fx.root.join("james/f2.bin")).unwrap();
    let first = ids(&fx)[0].clone();
    let time = times(&fx)[0].clone();
    run_one(&fx.base, &fx.root).unwrap();
    age_marks(&fx, 8, false);
    for _ in 0..2 {
        run_one(&fx.base, &fx.root).unwrap();
        assert!(ids(&fx).contains(&first), "written over");
    }
    age_marks(&fx, 8, true);
    run_one(&fx.base, &fx.root).unwrap();
    assert!(!ids(&fx).contains(&first), "control: found again on a second day");
    // What that backup loses next waits as long again.
    let same = || list(&fx.base).unwrap().iter().find(|b| b["time"] == json!(time)).unwrap()["id"].as_str().unwrap().to_string();
    let second = same();
    std::fs::remove_file(pack_of(&fx, &second, "james/f1.bin")).unwrap();
    std::fs::remove_file(fx.root.join("james/f1.bin")).unwrap();
    run_one(&fx.base, &fx.root).unwrap();
    assert_eq!(same(), second, "written over at the first look");
}

/// The server stops between marking a backup and writing it over, or before the old one is gone:
/// when the pieces come back it is whole, and no longer marked.
#[test]
fn a_stop_while_a_backup_is_written_over_costs_nothing() {
    for halfway in [false, true] {
        let fx = three("c703-stop");
        let (pack, away) = (pack_of(&fx, &ids(&fx)[0], "james/f2.bin"), fx.base.join("away"));
        std::fs::rename(&pack, &away).unwrap();
        std::fs::remove_file(fx.root.join("james/f2.bin")).unwrap();
        let first = ids(&fx)[0].clone();
        run_one(&fx.base, &fx.root).unwrap();
        age_marks(&fx, 8, true);
        let (file, copy) = (snapshot_file(&fx, &first), fx.base.join("copy"));
        std::fs::copy(&file, &copy).unwrap();
        let key = load(&fx.base)["key"].as_str().unwrap().to_string();
        if halfway {
            // Stopped here, so the clean-up that comes next in a run didn't start.
            mend(&fx.base, fx.to.to_str().unwrap(), &key).unwrap();
            assert!(!file.exists(), "control: written over");
            std::fs::copy(&copy, &file).unwrap();
            // Until the next look there are two: neither gives a short file without a word.
            let two: Vec<Value> = list(&fx.base).unwrap().into_iter().filter(|b| b["damaged"].is_object()).collect();
            assert_eq!(two.len(), 2);
            for (n, b) in two.iter().enumerate() {
                let got = restore_skipping(&fx.base, b["id"].as_str().unwrap(), "james", &fx.base.join(format!("two{n}")), &|_| None);
                assert_eq!(got, Ok((2, vec!["james/f2.bin".to_string()], 0)));
            }
        } else {
            let (_, over, _) = look(&fx.base, fx.to.to_str().unwrap(), &key).unwrap();
            assert_eq!(
                over.iter().map(|sn| sn.id.to_string()).collect::<Vec<_>>(),
                std::slice::from_ref(&first),
                "control: about to be written over"
            );
        }
        std::fs::rename(&away, &pack).unwrap();
        run_one(&fx.base, &fx.root).unwrap();
        let l = list(&fx.base).unwrap();
        assert!(l.iter().all(|b| b["damaged"].is_null()), "halfway {halfway}: still marked: {l:?}");
        assert_eq!(l.iter().filter(|b| b["id"] == json!(first)).count(), 1);
        assert_eq!(times(&fx).iter().collect::<HashSet<_>>().len(), l.len(), "halfway {halfway}: one twice");
        assert_eq!(restore_skipping(&fx.base, &first, "james", &fx.base.join("r"), &|_| None), Ok((3, vec![], 0)), "halfway {halfway}");
    }
}

/// The check is in the clean-up itself, so whoever asks for one has it.
#[test]
fn a_clean_up_looks_for_every_backup_itself() {
    let fx = three("c703-inside");
    let key = load(&fx.base)["key"].as_str().unwrap().to_string();
    let repo = open(fx.to.to_str().unwrap(), &key).unwrap();
    let (snaps, away) = (fx.to.join("snapshots"), fx.base.join("away"));
    std::fs::rename(&snaps, &away).unwrap();
    std::fs::write(&snaps, b"").unwrap();
    assert_eq!(prune(&fx.base, &fx.to, &repo, true), jiff::Timestamp::UNIX_EPOCH);
    assert!(marked_packs(&fx).is_empty(), "pieces marked");
    std::fs::remove_file(&snaps).unwrap();
    std::fs::rename(&away, &snaps).unwrap();
    assert_ne!(prune(&fx.base, &fx.to, &repo, true), jiff::Timestamp::UNIX_EPOCH, "control");
}

/// The last clean-up is so long ago that the next run starts with one.
fn clean_up_due(fx: &Fx) {
    let ago = (jiff::Timestamp::now() - jiff::Span::new().hours(8 * 24)).to_string();
    update(&fx.base, |s| {
        s.insert("pruned".into(), json!(ago));
    })
    .unwrap();
}

fn clean_up_wanted(fx: &Fx) -> bool {
    let at: jiff::Timestamp = load(&fx.base)["pruned"].as_str().unwrap().parse().unwrap();
    (jiff::Timestamp::now() - at).get_seconds() > 7 * 24 * 3600
}

/// The packs marked for deleting, and how many pieces the mark says are in each.
fn marked_packs(fx: &Fx) -> Vec<(String, usize)> {
    let key = load(&fx.base)["key"].as_str().unwrap().to_string();
    let repo = open(fx.to.to_str().unwrap(), &key).unwrap();
    let files = repo.stream_files::<IndexFile>().unwrap().map(|f| f.unwrap().1);
    files.flat_map(|f| f.packs_to_delete).map(|p| (p.id.to_hex().to_string(), p.blobs.len())).collect()
}

fn snapshot_file(fx: &Fx, id: &str) -> PathBuf {
    walk(&fx.to.join("snapshots")).into_iter().find(|p| p.file_name().unwrap().to_string_lossy().starts_with(id)).unwrap()
}

/// The pack file that holds the first piece of `name` (a file) or its list (a folder) in backup `id`.
fn pack_of(fx: &Fx, id: &str, name: &str) -> PathBuf {
    pack_at(fx, id, name, false)
}

/// [`pack_of`], or the pack with the file's last piece.
fn pack_at(fx: &Fx, id: &str, name: &str, last: bool) -> PathBuf {
    let key = load(&fx.base)["key"].as_str().unwrap().to_string();
    let repo = open(fx.to.to_str().unwrap(), &key).unwrap().to_indexed().unwrap();
    let node = repo.node_from_snapshot_path(&format!("{id}:{AS_PATH}/{name}"), |_| true).unwrap();
    let entry = node.subtree.map_or_else(
        || repo.get_index_entry(if last { node.content.as_ref().unwrap().last().unwrap() } else { &node.content.as_ref().unwrap()[0] }),
        |t| repo.get_index_entry(&t),
    );
    let pack = entry.unwrap().pack.to_hex().to_string();
    fx.to.join("data").join(&pack[..2]).join(&pack)
}

/// rustic's own copy of the lists, which a server in Docker doesn't have.
fn drop_cache(id: &str) {
    let cache = std::env::var("XDG_CACHE_HOME").map(PathBuf::from).or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".cache")));
    std::fs::remove_dir_all(cache.unwrap().join("rustic").join(id)).ok();
}

/// Frees space as the server does once the waiting time is over.
fn free_marked(fx: &Fx) {
    let key = load(&fx.base)["key"].as_str().unwrap().to_string();
    let repo = open(fx.to.to_str().unwrap(), &key).unwrap();
    let mut opts = freeing();
    opts.keep_marked = jiff::Span::new().hours(0);
    repo.prune(&opts, repo.prune_plan(&opts).unwrap()).unwrap();
}

/// The damage was found this many days earlier than it was, and `again` yesterday or not at all.
fn age_marks(fx: &Fx, days: i64, again: bool) {
    let ago = |days: i64| (jiff::Timestamp::now() - jiff::Span::new().hours(days * 24)).to_string();
    update(&fx.base, |s| {
        for m in s["damaged"].as_object_mut().unwrap().values_mut().filter(|m| !m["since"].is_null()) {
            m["since"] = json!(ago(days));
            m["again"] = if again { json!(&ago(1)[..10]) } else { Value::Null };
        }
    })
    .unwrap();
}

fn bytes_in(dir: &Path) -> u64 {
    walk(dir).iter().map(|p| p.metadata().unwrap().len()).sum()
}

/// The id now of the backup made at `time` (writing it over gives it another one).
fn id_at(fx: &Fx, time: &str) -> String {
    list(&fx.base).unwrap().iter().find(|b| b["time"] == json!(time)).unwrap()["id"].as_str().unwrap().to_string()
}

/// A week-old loss says nothing about pieces that went missing today: they may be back tomorrow.
#[test]
fn a_newer_loss_starts_the_week_again() {
    for older in [false, true] {
        let fx = three("c703-newer");
        let (first, time) = (ids(&fx)[0].clone(), times(&fx)[0].clone());
        if older {
            std::fs::remove_file(pack_of(&fx, &first, "james/f2.bin")).unwrap();
            std::fs::remove_file(fx.root.join("james/f2.bin")).unwrap();
        }
        run_one(&fx.base, &fx.root).unwrap();
        if older {
            age_marks(&fx, 8, true);
        }
        // f1's pieces are away for this one run only.
        let (pack, away) = (pack_of(&fx, &first, "james/f1.bin"), fx.base.join("away"));
        std::fs::remove_file(fx.root.join("james/f1.bin")).unwrap();
        std::fs::rename(&pack, &away).unwrap();
        run_one(&fx.base, &fx.root).unwrap();
        assert_eq!(id_at(&fx, &time), first, "older {older}: written over on the first day of a loss");
        age_marks(&fx, 8, true);
        std::fs::rename(&away, &pack).unwrap();
        run_one(&fx.base, &fx.root).unwrap();
        assert_eq!(id_at(&fx, &time), first, "older {older}: written over although pieces came back");
        let got = restore_skipping(&fx.base, &first, "james", &fx.base.join("r"), &|_| None);
        assert_eq!(got, Ok(if older { (2, vec!["james/f2.bin".to_string()], 0) } else { (3, vec![], 0) }), "older {older}");
        if older {
            age_marks(&fx, 8, true);
            run_one(&fx.base, &fx.root).unwrap();
            assert_ne!(id_at(&fx, &time), first, "control: the same loss for a week");
        }
    }
}

/// More pieces of a file that is damaged already are a newer loss too, though its name is the same.
#[test]
fn more_lost_pieces_of_the_same_file_start_the_week_again() {
    let fx = three("c703-pieces");
    let key = load(&fx.base)["key"].as_str().unwrap().to_string();
    let big = fx.root.join("james/big.bin");
    // A piece is 8 MB at most, so the first ones are in the first backup's packs, the last in the second's.
    let start = crate::store::random_hex(4_600_000);
    std::fs::write(&big, &start).unwrap();
    dated(&fx.to, &key, &fx.root, 0);
    std::fs::write(&big, start + &crate::store::random_hex(400_000)).unwrap();
    dated(&fx.to, &key, &fx.root, 0);
    let made = times(&fx);
    update(&fx.base, |s| {
        s.insert("made".into(), json!(made));
    })
    .unwrap();
    std::fs::remove_file(&big).unwrap();
    let (id, time) = (ids(&fx)[0].clone(), made[0].clone());
    let (start, end) = (pack_at(&fx, &id, "james/big.bin", false), pack_at(&fx, &id, "james/big.bin", true));
    assert_ne!(start, end, "control: in two packs");
    std::fs::remove_file(&end).unwrap();
    mend(&fx.base, fx.to.to_str().unwrap(), &key).unwrap();
    age_marks(&fx, 8, true);
    std::fs::rename(&start, fx.base.join("away")).unwrap();
    mend(&fx.base, fx.to.to_str().unwrap(), &key).unwrap();
    assert_eq!(id_at(&fx, &time), id, "written over on the first day of a loss");
    age_marks(&fx, 8, true);
    mend(&fx.base, fx.to.to_str().unwrap(), &key).unwrap();
    assert_ne!(id_at(&fx, &time), id, "control: the same loss for a week");
}

/// Pieces that wait to be deleted keep waiting while damage stays as it is, also when a backup lost
/// its whole list: their space does become free.
#[test]
fn waiting_pieces_keep_waiting_after_a_backup_was_written_over() {
    for how in ["nothing", "a file", "the top list"] {
        let fx = three("c703-space");
        let key = load(&fx.base)["key"].as_str().unwrap().to_string();
        let to = fx.to.to_str().unwrap().to_string();
        let (first, time) = (ids(&fx)[0].clone(), times(&fx)[0].clone());
        match how {
            "a file" => {
                std::fs::remove_file(pack_of(&fx, &first, "james/f2.bin")).unwrap();
                std::fs::remove_file(fx.root.join("james/f2.bin")).unwrap();
            }
            "the top list" => {
                let repo = open(&to, &key).unwrap().to_indexed().unwrap();
                let sn = repo.get_all_snapshots().unwrap().into_iter().find(|s| s.id.to_string() == first).unwrap();
                let pack = repo.get_index_entry(&sn.tree).unwrap().pack.to_hex().to_string();
                drop_cache(&repo.config().id.to_hex());
                std::fs::remove_file(fx.to.join("data").join(&pack[..2]).join(&pack)).unwrap();
            }
            _ => {}
        }
        for night in 0..3 {
            std::fs::write(fx.root.join("james/note.txt"), format!("n{night}")).unwrap();
            run_one(&fx.base, &fx.root).unwrap();
            if load(&fx.base).get("damaged").is_some_and(Value::is_object) {
                age_marks(&fx, 8, true);
            }
        }
        assert_eq!(id_at(&fx, &time) == first, how == "nothing", "{how}: control: written over");
        delete(&fx.base, ids(&fx).last().unwrap()).unwrap();
        assert!(!clean_up_wanted(&fx), "{how}: the clean-up failed");
        let waiting = marked_packs(&fx);
        assert!(!waiting.is_empty(), "{how}: control: pieces wait");
        for look in 0..2 {
            mend(&fx.base, &to, &key).unwrap();
            assert_eq!(marked_packs(&fx).len(), waiting.len(), "{how}, look {look}: the waiting started again");
        }
        free_marked(&fx);
        let left = packs_on_disk(&fx.to).unwrap();
        assert!(waiting.iter().all(|(pack, _)| !left.contains(pack)), "{how}: no space freed");
        let marked = list(&fx.base).unwrap().into_iter().find(|b| b["time"] == json!(time)).unwrap()["damaged"].is_object();
        assert_eq!(marked, how != "nothing", "{how}: its lasting mark");
    }
}

/// The index is written anew only at a new loss: while that goes on nothing can be restored, which
/// takes long on a big share and would be so every night.
#[test]
fn damage_known_already_leaves_the_index_alone() {
    let fx = three("c703-known");
    let key = load(&fx.base)["key"].as_str().unwrap().to_string();
    let index = || walk(&fx.to.join("index")).into_iter().collect::<BTreeSet<_>>();
    let look = || {
        let before = index();
        mend(&fx.base, fx.to.to_str().unwrap(), &key).unwrap();
        index() == before
    };
    let first = ids(&fx)[0].clone();
    std::fs::remove_file(pack_of(&fx, &first, "james/f2.bin")).unwrap();
    assert!(!look(), "control: a new loss");
    assert!(look(), "written anew for the same loss");
    std::fs::remove_file(pack_of(&fx, &first, "james/f1.bin")).unwrap();
    assert!(!look(), "control: another loss");
    assert!(look(), "written anew for the same loss");
}

/// A stop while a backup was written over left two copies: deleting one by hand leaves the other
/// its mark.
#[test]
fn deleting_one_of_two_copies_keeps_the_mark() {
    let fx = three("c703-copies");
    let (first, time) = (ids(&fx)[0].clone(), times(&fx)[0].clone());
    std::fs::remove_file(pack_of(&fx, &first, "james/f2.bin")).unwrap();
    std::fs::remove_file(fx.root.join("james/f2.bin")).unwrap();
    run_one(&fx.base, &fx.root).unwrap();
    age_marks(&fx, 8, true);
    let (file, copy) = (snapshot_file(&fx, &first), fx.base.join("copy"));
    std::fs::copy(&file, &copy).unwrap();
    let key = load(&fx.base)["key"].as_str().unwrap().to_string();
    mend(&fx.base, fx.to.to_str().unwrap(), &key).unwrap();
    std::fs::copy(&copy, &file).unwrap();
    delete(&fx.base, &first).unwrap();
    let left = id_at(&fx, &time);
    assert_ne!(left, first, "control: the new copy is left");
    let got = restore_skipping(&fx.base, &left, "james", &fx.base.join("r"), &|_| None);
    assert_eq!(got, Ok((2, vec!["james/f2.bin".to_string()], 0)));
}

/// Card 704: night after night cut off, and each night's backup keeps the one before it in mind.
#[test]
fn a_backup_that_begins_remembers_the_one_cut_off() {
    let at = |t: &str| t.parse::<jiff::Timestamp>().unwrap();
    let mut s = Map::new();
    begin(&mut s, at("2026-12-20T03:00:00Z"));
    assert_eq!(s.get("cut"), None, "nothing came before it");
    begin(&mut s, at("2026-12-21T03:00:00Z"));
    begin(&mut s, at("2026-12-22T03:00:00Z"));
    assert_eq!((&s["started"], &s["cut"]), (&json!("2026-12-22T03:00:00Z"), &json!("2026-12-21T03:00:00Z")));
}

/// Card 704: else it would look as if the server had stopped.
#[test]
fn a_backup_that_panics_has_failed() {
    let e = caught(|| panic!("in a test")).unwrap_err();
    assert!(e.starts_with(DIDNT_WORK), "{e}");
    assert_eq!(caught(|| Ok("done".into())), Ok("done".to_string()));
}

/// One byte of a file's first (or `last`) piece is changed in the pack that holds it, as on a disk
/// that goes bad. The other pieces in that pack stay as they were.
pub(crate) fn damage(base: &Path, id: &str, name: &str, last: bool) -> PathBuf {
    let s = load(base);
    let (to, key) = (s["to"].as_str().unwrap(), s["key"].as_str().unwrap());
    let repo = open(to, key).unwrap().to_indexed().unwrap();
    let node = repo.node_from_snapshot_path(&format!("{id}:{AS_PATH}/{name}"), |_| true).unwrap();
    // A folder has its list instead.
    let entry = match node.subtree {
        Some(list) => repo.get_index_entry(&list).unwrap(),
        None => {
            let pieces = node.content.unwrap();
            repo.get_index_entry(if last { pieces.last().unwrap() } else { &pieces[0] }).unwrap()
        }
    };
    let pack = entry.pack.to_hex().to_string();
    let pack = Path::new(to).join("data").join(&pack[..2]).join(&pack);
    let mut bytes = std::fs::read(&pack).unwrap();
    bytes[entry.location.offset as usize + entry.location.length as usize / 2] ^= 1;
    std::fs::write(&pack, bytes).unwrap();
    pack
}

/// What lies in a restored folder: every file's path in it and its contents.
fn contents(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    walk(dir).into_iter().map(|p| (p.strip_prefix(dir).unwrap().to_string_lossy().into_owned(), std::fs::read(&p).unwrap())).collect()
}

/// [`three`], and a backup of thirty small files of ann's whose pieces lie in one pack: its id.
fn many_small(name: &str) -> (Fx, String) {
    let fx = three(name);
    std::fs::create_dir_all(fx.root.join("ann/Box")).unwrap();
    for i in 0..30 {
        std::fs::write(fx.root.join(format!("ann/Box/n{i:02}.txt")), crate::store::random_hex(700)).unwrap();
    }
    run_one(&fx.base, &fx.root).unwrap();
    let id = ids(&fx)[0].clone();
    let pack = pack_of(&fx, &id, "ann/Box/n00.txt");
    assert!((1..30).all(|i| pack_of(&fx, &id, &format!("ann/Box/n{i:02}.txt")) == pack), "control: one pack holds them all");
    (fx, id)
}

/// Card 704: a damaged piece costs the file it is in, not its neighbours in the same pack.
#[test]
fn one_damaged_piece_leaves_out_only_its_own_file() {
    let (fx, id) = many_small("c704-one-piece");
    damage(&fx.base, &id, "ann/Box/n07.txt", false);
    let back = fx.base.join("back");
    let got = restore_skipping(&fx.base, &id, "ann", &back, &|_| None);
    assert_eq!(got, Ok((29, vec!["ann/Box/n07.txt".to_string()], 0)));
    let mut want = contents(&fx.root.join("ann"));
    want.remove("Box/n07.txt").unwrap();
    assert!(contents(&back) == want, "the others, each with its own contents: {:?}", contents(&back).keys());
}

/// Card 704: a big file whose last piece is damaged isn't left there cut off.
#[test]
fn a_damaged_last_piece_leaves_no_half_file() {
    let fx = three("c704-last-piece");
    // A piece is 8 MB at most.
    std::fs::write(fx.root.join("james/big.bin"), crate::store::random_hex(4_600_000)).unwrap();
    run_one(&fx.base, &fx.root).unwrap();
    let id = ids(&fx)[0].clone();
    damage(&fx.base, &id, "james/big.bin", true);
    let back = fx.base.join("back");
    let got = restore_skipping(&fx.base, &id, "james", &back, &|_| None);
    assert_eq!(got, Ok((3, vec!["james/big.bin".to_string()], 0)));
    let mut want = contents(&fx.root.join("james"));
    want.remove("big.bin").unwrap();
    assert!(contents(&back) == want, "{:?}", contents(&back).keys());
}

/// Card 704: a pack that can't be read is damage (its files are named); a backup folder that is
/// gone is not: it may come back, so it is said and no file is called lost.
#[test]
fn a_backup_folder_that_goes_away_is_not_a_damaged_backup() {
    let (fx, id) = many_small("c704-away");
    let pack = pack_of(&fx, &id, "james/f1.bin");
    let whole = std::fs::read(&pack).unwrap();
    std::fs::write(&pack, b"").unwrap();
    let got = restore_skipping(&fx.base, &id, "james", &fx.base.join("cut"), &|_| None);
    assert_eq!(got, Ok((2, vec!["james/f1.bin".to_string()], 0)), "a pack cut down to nothing");
    std::fs::write(&pack, whole).unwrap();
    let away = fx.base.join("unplugged");
    let back = fx.base.join("back");
    // Asked for each file: at the first one the disk is pulled out.
    let pull = |_: &str| {
        std::fs::rename(&fx.to, &away).ok();
        None
    };
    let e = restore_skipping(&fx.base, &id, "james", &back, &pull).unwrap_err();
    assert!(plain(&e).starts_with("The backup folder can't be reached any more. Is its disk or share connected?"), "{e}");
    assert!(e.ends_with(" Nothing was restored."), "{e}");
    let want = contents(&fx.root.join("james"));
    for (name, bytes) in contents(&back) {
        assert!(want.get(&name) == Some(&bytes), "{name} has other contents than the file");
    }
}

/// Card 704: the disk is pulled out in the middle: every file that is there by then is whole. 300
/// files, every fiftieth of several pieces; one pass over them asks for 301 names.
#[test]
fn files_done_before_the_backup_folder_goes_are_whole() {
    let fx = three("c704-away-late");
    std::fs::create_dir_all(fx.root.join("ann/Box")).unwrap();
    for i in 0..300 {
        let n = if i % 50 == 0 { 4_600_000 } else { 700 };
        std::fs::write(fx.root.join(format!("ann/Box/n{i:03}.txt")), crate::store::random_hex(n)).unwrap();
    }
    run_one(&fx.base, &fx.root).unwrap();
    let id = ids(&fx)[0].clone();
    let (away, back) = (fx.base.join("unplugged"), fx.base.join("back"));
    let calls = std::cell::Cell::new(0);
    // The first pass counts. In the second at least 200 files were handed out by then, of which 64
    // may wait and 8 be under way.
    let pull = |_: &str| {
        calls.set(calls.get() + 1);
        if calls.get() == 301 + 202 {
            std::fs::rename(&fx.to, &away).unwrap();
        }
        None
    };
    let e = restore_skipping(&fx.base, &id, "ann", &back, &pull).unwrap_err();
    assert!(e.starts_with("The backup folder can't be reached any more."), "{e}");
    let (want, got) = (contents(&fx.root.join("ann")), contents(&back));
    assert!(got.len() >= 100 && got.len() < 300, "control: in the middle: {} files", got.len());
    for (name, bytes) in got {
        assert!(want.get(&name) == Some(&bytes), "{name} isn't whole");
    }
}

/// Files a test wants the disk to be full for.
pub(super) static FULL: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

/// Card 704: a full disk is said as that, not as a damaged backup.
#[test]
fn no_room_for_the_restored_files_is_said_as_that() {
    let (fx, id) = many_small("c704-full");
    let back = fx.base.join("back");
    FULL.lock().unwrap().insert(back.join("Box/n11.txt"));
    let e = restore_skipping(&fx.base, &id, "ann", &back, &|_| None).expect_err("the disk is full");
    assert_eq!(e, "There is no room left on the disk for the restored files. Nothing was restored.");
    let want = contents(&fx.root.join("ann"));
    for (name, bytes) in contents(&back) {
        assert!(name != "Box/n11.txt" && want.get(&name) == Some(&bytes), "{name} is there and not whole");
    }
}

/// Card 704: the file with the names never takes the place of one of the person's own, and a full
/// disk leaves no half of it.
#[test]
fn the_list_of_what_is_left_out_takes_a_free_name_or_none() {
    let base = tmp("c704-list");
    let names = ["ann/a".to_string(), "ann/b".to_string()];
    std::fs::write(base.join("Not restored.txt"), "mine").unwrap();
    assert_eq!(write_left_out(&base, &names).as_deref(), Some("Not restored (2).txt"));
    FULL.lock().unwrap().insert(base.join("Not restored (3).txt"));
    assert_eq!(write_left_out(&base, &names), None);
    let want = [("Not restored (2).txt", "ann/a\nann/b\n"), ("Not restored.txt", "mine")];
    assert_eq!(contents(&base), BTreeMap::from(want.map(|(n, c)| (n.to_string(), c.as_bytes().to_vec()))));
}

/// Card 704: a second name of a file (a hard link) whose piece is damaged is left out with it.
#[cfg(unix)]
#[test]
fn a_second_name_of_a_damaged_file_is_left_out_too() {
    let fx = three("c704-links");
    std::fs::create_dir_all(fx.root.join("ann")).unwrap();
    for name in ["bad", "good"] {
        std::fs::write(fx.root.join(format!("ann/{name}.txt")), crate::store::random_hex(700)).unwrap();
        std::fs::hard_link(fx.root.join(format!("ann/{name}.txt")), fx.root.join(format!("ann/{name}2.txt"))).unwrap();
    }
    run_one(&fx.base, &fx.root).unwrap();
    let id = ids(&fx)[0].clone();
    damage(&fx.base, &id, "ann/bad.txt", false);
    let back = fx.base.join("back");
    let (_, skipped, _) = restore_skipping(&fx.base, &id, "ann", &back, &|_| None).unwrap();
    assert_eq!(skipped, ["ann/bad.txt", "ann/bad2.txt"]);
    let mut want = contents(&fx.root.join("ann"));
    want.retain(|name, _| name.starts_with("good"));
    assert!(want.len() == 2 && contents(&back) == want, "{:?}", contents(&back).keys());
}

/// Card 704: dates come back as they were, also for files that were copied before rustic ran.
#[test]
fn restored_files_keep_their_dates() {
    let (fx, id) = many_small("c704-dates");
    let back = fx.base.join("back");
    assert_eq!(restore_skipping(&fx.base, &id, "ann", &back, &|_| None), Ok((30, vec![], 0)));
    for i in 0..30 {
        let date = |root: &Path| std::fs::metadata(root.join(format!("Box/n{i:02}.txt"))).unwrap().modified().unwrap();
        assert_eq!(date(&back), date(&fx.root.join("ann")), "n{i:02}");
    }
}
