//! Card 704: the owner hears it when backups have stopped (`GET api/backup/notice`), through the
//! route Drive asks. The settings are written here as the server keeps them.
use serde_json::{Value, json};

use crate::tests::{app, cookie_of, owned, post, send};
use crate::{Shared, backup, backup_notice as notice};

fn ago(hours: i64) -> Value {
    json!((jiff::Timestamp::now() - jiff::SignedDuration::from_hours(hours)).to_string())
}

/// Exactly these settings, nothing of what was there.
fn set(app: &Shared, v: &Value) {
    backup::update(&app.base, |s| {
        s.clear();
        s.extend(v.as_object().unwrap().clone());
    })
    .unwrap();
}

/// Set up long ago (`since` is not in it: the version before kept none), the last good backup so
/// many hours old, and the last try, an hour ago, failed.
fn failing(last_ok: i64) -> Value {
    json!({
        "to": "/nowhere/backups", "key": "k", "on": true, "hour": 3, "last_ok": ago(last_ok),
        "last": { "when": ago(1), "ok": false, "message": "The disk said no.", "why": "daily" },
    })
}

/// The notice, null when all is well. The route must be there: no answer is no "all is well".
async fn ask(app: &Shared, ip: &str, cookie: &str) -> Value {
    let r = send(app, ip, "GET", "/api/backup/notice", cookie, &[], vec![]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    r.json.get("notice").expect("an answer with a notice, or null").clone()
}

fn unix(v: &Value) -> i64 {
    v.as_str().unwrap().parse::<jiff::Timestamp>().unwrap().as_second()
}

#[tokio::test]
async fn days_of_failed_backups_reach_the_owner_and_nobody_else() {
    let (app, ip, boss) = owned().await;
    let r = post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "Ann", "password": "annpassword"})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    assert_eq!(ask(&app, &ip, &boss).await, Value::Null, "no backups were ever set up");
    let s = failing(73);
    set(&app, &s);
    assert_eq!(ask(&app, &ip, &boss).await, json!({ "last_ok": unix(&s["last_ok"]), "never": false, "reason": "The disk said no." }));
    let r = send(&app, &ip, "GET", "/api/backup/notice", &ann, &[], vec![]).await;
    assert_eq!(r.status, 403, "{}", r.json);
    assert!(!r.json.to_string().contains("disk"), "{}", r.json);
    set(&app, &failing(71));
    assert_eq!(ask(&app, &ip, &boss).await, Value::Null, "not three days yet");
}

#[tokio::test]
async fn with_sign_in_off_whoever_opens_drive_hears_it() {
    let app = app(false);
    set(&app, &failing(100));
    assert_eq!(ask(&app, &crate::tests::address(), "").await["reason"], "The disk said no.");
}

/// A power cut or a crash during the backup, night after night: no failure is ever written down.
#[tokio::test]
async fn a_backup_cut_off_is_told_and_a_running_one_is_not() {
    // As the server does when it starts: a run can only have begun after that.
    notice::mark_start();
    let (app, ip, boss) = owned().await;
    let mut s = failing(500);
    s["last"] = json!({ "when": s["last_ok"], "ok": true, "message": "Backed up 3 files", "why": "daily" });
    s["started"] = ago(0);
    set(&app, &s);
    // The first backup after a holiday, now running.
    let run = backup::start(&app.base).unwrap();
    assert_eq!(ask(&app, &ip, &boss).await, Value::Null);
    drop(run);
    assert_eq!(ask(&app, &ip, &boss).await["reason"], "The server stopped during the backup.");
    // The next one goes on, and may be cut off as well: the one before it isn't forgotten.
    s["cut"] = ago(20);
    s["started"] = ago(0);
    set(&app, &s);
    let _run = backup::start(&app.base).unwrap();
    assert_eq!(ask(&app, &ip, &boss).await["reason"], "The server stopped during the backup.");
}

/// Good or bad, a backup that comes to its end has its own say.
#[tokio::test]
async fn a_backup_that_ends_takes_the_place_of_one_cut_off() {
    let (app, ip, boss) = owned().await;
    let mut s = failing(100);
    s["last"]["when"] = ago(50);
    s["cut"] = ago(20);
    set(&app, &s);
    assert_eq!(ask(&app, &ip, &boss).await["reason"], "The server stopped during the backup.", "control");
    backup::start(&app.base).unwrap().run(&app.base, &app.store.root, "daily").unwrap_err();
    let n = ask(&app, &ip, &boss).await;
    assert!(n["reason"].as_str().unwrap_or("").contains("isn't there"), "{n}");
    assert_eq!(backup::load(&app.base).get("cut"), None);
}

/// Cut off before the last good one, or before the backups were sent to another folder: over and done.
#[test]
fn a_backup_cut_off_long_ago_says_nothing_about_now() {
    let mut s = failing(100);
    s["last"] = json!({ "when": s["last_ok"], "ok": true });
    s["started"] = ago(1);
    s["cut"] = ago(99);
    assert_eq!(told(&s, 0, true), "The server stopped during the backup.", "control");
    s["cut"] = ago(101);
    assert_eq!(told(&s, 0, true), Value::Null, "before the last good one");
    s["cut"] = ago(99);
    s["since"] = ago(98);
    assert_eq!(told(&s, 0, true), Value::Null, "before another folder was chosen");
}

#[tokio::test]
async fn backups_switched_off_are_silent_and_on_again_start_counting_anew() {
    let (app, ip, boss) = owned().await;
    for switch in ["on", "enabled"] {
        let mut s = failing(2000);
        s["last"]["when"] = ago(1999);
        s[switch] = json!(false);
        set(&app, &s);
        assert_eq!(ask(&app, &ip, &boss).await, Value::Null, "{switch} is off");
        let body = if switch == "on" { json!({ "to": s["to"], "on": true, "hour": 3 }) } else { json!({ "enabled": true }) };
        let r = post(&app, &ip, "/api/backup", &boss, body).await;
        assert_eq!(r.status, 200, "{}", r.json);
        assert_eq!(ask(&app, &ip, &boss).await, Value::Null, "{switch} was turned on a moment ago");
    }
    // Another hour chosen is no new start.
    set(&app, &failing(2000));
    let r = post(&app, &ip, "/api/backup", &boss, json!({ "to": "/nowhere/backups", "on": true, "hour": 5 })).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(ask(&app, &ip, &boss).await["reason"], "The disk said no.");
}

#[tokio::test]
async fn settings_that_cant_be_read_are_told_at_once() {
    let (app, ip, boss) = owned().await;
    std::fs::write(backup::settings_path(&app.base), b"{\"key\": \"abcd").unwrap();
    let n = ask(&app, &ip, &boss).await;
    assert!(n["reason"].as_str().unwrap().starts_with("Starbase can't read its backup settings"), "{n}");
    assert_eq!((&n["last_ok"], &n["never"]), (&Value::Null, &json!(false)), "nobody knows if there is a good one");
}

/// A full data disk: how the last try went is only in memory.
#[tokio::test]
async fn a_failed_try_that_couldnt_be_saved_is_told() {
    let (app, ip, boss) = owned().await;
    let mut s = failing(100);
    s["last"] = json!({ "when": s["last_ok"], "ok": true, "message": "Backed up 3 files", "why": "daily" });
    set(&app, &s);
    assert_eq!(ask(&app, &ip, &boss).await, Value::Null, "control: no try failed yet");
    std::fs::create_dir(app.base.join(".starsheets-backup.json.tmp")).unwrap();
    assert!(backup::update(&app.base, |_| {}).is_err(), "control: nothing can be saved");
    backup::start(&app.base).unwrap().run(&app.base, &app.store.root, "daily").unwrap_err();
    let n = ask(&app, &ip, &boss).await;
    assert!(n["reason"].as_str().unwrap_or("").contains("isn't there"), "{n}");
}

/// Another folder was chosen, and the full data disk couldn't keep that: nothing starts anew.
#[tokio::test]
async fn a_choice_that_couldnt_be_saved_silences_nothing() {
    let (app, ip, boss) = owned().await;
    set(&app, &failing(100));
    let other = crate::testapp::temp_folder("starbase-other-backups");
    std::fs::create_dir(app.base.join(".starsheets-backup.json.tmp")).unwrap();
    let r = post(&app, &ip, "/api/backup", &boss, json!({ "to": other.to_str().unwrap(), "on": true, "hour": 3 })).await;
    assert_eq!(r.status, 500, "control: {}", r.json);
    assert_eq!(ask(&app, &ip, &boss).await["reason"], "The disk said no.");
    std::fs::remove_dir_all(&other).ok();
}

/// Settings of the version before, with no good backup yet: the days count from the first try.
#[tokio::test]
async fn a_first_backup_that_never_works_is_told_after_three_days() {
    let (app, ip, boss) = owned().await;
    set(&app, &json!({ "to": "/nowhere/backups", "key": "k", "on": true, "hour": 3 }));
    backup::start(&app.base).unwrap().run(&app.base, &app.store.root, "daily").unwrap_err();
    assert_eq!(ask(&app, &ip, &boss).await, Value::Null, "it only began");
    let mut s = Value::Object(backup::load(&app.base));
    assert!(s["since"].is_string(), "{s}");
    s["since"] = ago(73);
    set(&app, &s);
    let n = ask(&app, &ip, &boss).await;
    assert_eq!((&n["last_ok"], &n["never"]), (&Value::Null, &json!(true)), "{n}");
    assert!(n["reason"].as_str().unwrap().contains("isn't there"), "{n}");
}

/// Drive's button opens the backup settings: they tell the same, and a cut-off backup from the start.
#[tokio::test]
async fn the_settings_say_that_backups_stopped_or_one_was_cut_off() {
    let (app, ip, boss) = owned().await;
    let page = async || {
        let r = send(&app, &ip, "GET", "/api/backup", &boss, &[], vec![]).await;
        assert_eq!(r.status, 200, "{}", r.json);
        (r.json.get("notice").cloned(), r.json.get("cut_off").cloned())
    };
    set(&app, &failing(73));
    let told = ask(&app, &ip, &boss).await;
    assert_eq!(told["reason"], "The disk said no.", "control");
    assert_eq!(page().await, (Some(told), Some(json!(false))));
    let mut s = failing(20);
    s["last"] = json!({ "when": s["last_ok"], "ok": true, "message": "Backed up 3 files", "why": "daily" });
    set(&app, &s);
    assert_eq!(page().await, (Some(Value::Null), Some(json!(false))), "all is well");
    s["started"] = ago(2);
    set(&app, &s);
    assert_eq!(page().await, (Some(Value::Null), Some(json!(true))), "cut off two hours ago");
}

/// The settings are read while a backup comes to its end or begins: in what was read it is still open.
#[test]
fn a_backup_that_ends_while_the_settings_are_read_is_not_one_cut_off() {
    let now = std::cell::Cell::new(None);
    let read = |before, after| {
        now.set(before);
        backup::beside(|| now.get(), || now.set(after)).1
    };
    assert_eq!(read(None, None), None);
    assert_eq!(read(Some(true), Some(true)), Some(true));
    assert_eq!(read(None, Some(true)), Some(true), "it begins");
    assert_eq!(read(Some(true), None), Some(true), "it ends");
    assert_eq!(read(Some(true), Some(false)), Some(true), "it ends, and an old one is deleted");
}

/// The settings page warns of the last backup, not of one from before the settings of now.
#[test]
fn a_backup_cut_off_counts_for_the_settings_it_was_made_with() {
    let cut = |s: &Value| notice::cut_off(s.as_object().unwrap(), jiff::Timestamp::now(), false);
    let mut s = failing(20);
    s["last"] = json!({ "when": s["last_ok"], "ok": true });
    s["started"] = ago(5);
    assert!(cut(&s), "control");
    s["since"] = ago(4);
    assert!(!cut(&s), "another folder was chosen after it");
    s["since"] = ago(6);
    assert!(cut(&s), "and before it");
    for switch in ["on", "enabled"] {
        s[switch] = json!(false);
        assert!(!cut(&s), "{switch} is off: no backup comes to end the warning");
        s[switch] = json!(true);
    }
}

/// Written by the two releases before this one, killed while they made their second backup (only the
/// key is another one).
const BY_RELEASES: [(&str, &str); 2] =
    [("0.5.0", include_str!("testdata/backup-settings-0.5.0.json")), ("0.6.0", include_str!("testdata/backup-settings-0.6.0.json"))];
const THEIR_KEY: &str = "0123-4567-89ab-cdef-0123-4567-89ab-cdef";

/// The first start after an update reads these.
#[tokio::test]
async fn settings_the_releases_wrote_are_read_and_kept() {
    let (app, ip, boss) = owned().await;
    for (release, text) in BY_RELEASES {
        let written: Value = serde_json::from_str(text).unwrap();
        let mut ended = written.clone();
        ended.as_object_mut().unwrap().remove("started").expect("killed during a backup");
        for (s, text, cut) in [(&written, text.to_string(), true), (&ended, serde_json::to_string_pretty(&ended).unwrap(), false)] {
            std::fs::write(backup::settings_path(&app.base), text).unwrap();
            let r = send(&app, &ip, "GET", "/api/backup", &boss, &[], vec![]).await.json;
            assert_eq!((&r["set_up"], &r["on"], &r["to"], &r["hour"]), (&json!(true), &json!(true), &json!("/backups"), &json!(3)), "{release}: {r}");
            assert_eq!((&r["last"], &r["last_ok"]), (&s["last"], &s["last_ok"]), "{release}");
            assert_eq!(r["cut_off"], json!(cut), "{release}: {r}");
            let key = send(&app, &ip, "GET", "/api/backup/key", &boss, &[], vec![]).await.json;
            assert_eq!(key["key"], THEIR_KEY, "{release}");
            // Four days on, with no backup since.
            let good = s["last_ok"].as_str().unwrap().parse::<jiff::Timestamp>().unwrap();
            let later = good + jiff::SignedDuration::from_hours(4 * 24);
            let n = notice::notice(s.as_object().unwrap(), later, 0, false);
            let told = json!({ "last_ok": good.as_second(), "never": false, "reason": "The server stopped during the backup." });
            assert_eq!(n, if cut { told } else { Value::Null }, "{release}");
            backup::update(&app.base, |_| {}).unwrap();
            assert_eq!(&Value::Object(backup::load(&app.base)), s, "{release}: nothing is lost when they are saved again");
        }
    }
}

/// A disk fault or a copy that stopped halfway. Wherever it ends: it is told at once, it is nobody's
/// first set-up, nothing writes over it, and the whole file put back is as it was.
#[tokio::test]
async fn a_settings_file_cut_off_in_the_middle_is_told_and_kept() {
    let (app, ip, boss) = owned().await;
    let at = backup::settings_path(&app.base);
    let whole = BY_RELEASES[1].1.trim_end();
    for end in 0..whole.len() {
        std::fs::write(&at, &whole[..end]).unwrap();
        assert!(backup::settings_or_why(&app.base).is_err(), "cut off after {end} bytes");
    }
    for end in [0, whole.find("0123").unwrap() + 7, whole.len() / 2, whole.len() - 1] {
        std::fs::write(&at, &whole[..end]).unwrap();
        let r = send(&app, &ip, "GET", "/api/backup", &boss, &[], vec![]).await.json;
        assert!(r["notice"]["reason"].as_str().unwrap_or("").starts_with("Starbase can't read its backup settings"), "{end}: {r}");
        assert_eq!(r["cut_off"], json!(false), "{end}: nobody knows how the last backup went");
        for (path, body) in [
            ("/api/backup", json!({ "to": app.base.join("new").to_str().unwrap(), "on": true, "hour": 3 })),
            ("/api/backup", json!({ "enabled": false })),
            ("/api/backup/run", json!({})),
        ] {
            let r = post(&app, &ip, path, &boss, body).await;
            assert!(r.status >= 400, "{end}: {path}: {}", r.json);
        }
        assert_eq!(std::fs::read(&at).unwrap(), &whole.as_bytes()[..end], "{end}: written over");
    }
    std::fs::write(&at, whole).unwrap();
    let key = send(&app, &ip, "GET", "/api/backup/key", &boss, &[], vec![]).await.json;
    assert_eq!(key["key"], THEIR_KEY);
    assert_eq!(ask(&app, &ip, &boss).await, Value::Null);
}

// ---- what takes days, or a disk of its own: asked of the rule itself

const DAY: i64 = 86_400;

/// The rule's reason, with the server up for `up` days. `busy`: a backup it began goes on.
fn told(s: &Value, up: i64, busy: bool) -> Value {
    notice::notice(s.as_object().unwrap(), jiff::Timestamp::now(), up * DAY, busy)["reason"].clone()
}

/// A big first backup, or a dead share: the server can't tell which, so it says only that it goes on.
#[test]
fn a_backup_that_goes_on_for_days_is_told_as_that() {
    let mut s = failing(100);
    s["last"] = json!({ "when": s["last_ok"], "ok": true });
    s["started"] = ago(23);
    assert_eq!(told(&s, 9, true), Value::Null, "not a day yet");
    s["started"] = ago(25);
    let whole = |s: &Value, up: i64| notice::notice(s.as_object().unwrap(), jiff::Timestamp::now(), up * DAY, true);
    let goes_on = json!({ "last_ok": unix(&s["last_ok"]), "never": false, "running": unix(&s["started"]) });
    assert_eq!(whole(&s, 9), goes_on);
    assert_eq!(whole(&s, 0), goes_on, "the computer slept: its uptime stood still meanwhile");
    s["cut"] = ago(30);
    assert_eq!(whole(&s, 9), goes_on, "this one lasts, whatever became of the one before");
    assert_eq!(told(&s, 9, false), "The server stopped during the backup.", "it isn't running at all");
    let first = json!({ "to": "/nowhere/backups", "on": true, "since": ago(100), "started": s["started"] });
    assert_eq!(whole(&first, 9), json!({ "last_ok": null, "never": true, "running": unix(&s["started"]) }));
}

/// Something else hangs in the backup's place: no try is ever made.
#[test]
fn no_try_at_all_is_told_once_the_server_is_up_for_a_day() {
    let mut s = failing(100);
    s["last"] = json!({ "when": s["last_ok"], "ok": true });
    assert_eq!(told(&s, 0, false), Value::Null, "the server was off: its next backup comes by itself");
    assert_eq!(told(&s, 2, false), "No backup has started for more than a day.");
    s["last_ok"] = ago(71);
    assert_eq!(told(&s, 2, false), Value::Null, "not three days yet");
}

/// The clock ran a year ahead for a while: its times say nothing, and no date is shown.
#[test]
fn a_last_good_backup_still_to_come_is_no_good_backup() {
    let mut s = failing(-9000);
    s["since"] = ago(9000);
    let n = notice::notice(s.as_object().unwrap(), jiff::Timestamp::now(), 0, false);
    assert_eq!(n, json!({ "last_ok": null, "never": false, "reason": "The disk said no." }));
}

#[test]
fn a_failed_backup_says_if_the_disk_is_full_or_locked() {
    use std::io::{Error, ErrorKind};
    let no = |k: ErrorKind| Err(Error::from(k));
    assert_eq!(notice::cause(Some(1 << 40), &Ok(())), None);
    assert_eq!(notice::cause(None, &Ok(())), None, "the room can't be told");
    assert_eq!(notice::cause(Some(1000), &Ok(())), Some("The backup disk is full."));
    assert_eq!(notice::cause(Some(1 << 40), &no(ErrorKind::QuotaExceeded)), Some("The backup disk is full."));
    assert_eq!(notice::cause(Some(1 << 40), &no(ErrorKind::ReadOnlyFilesystem)), Some("Starbase can't write in the backup folder."));
    assert_eq!(notice::cause(Some(1 << 40), &no(ErrorKind::PermissionDenied)), Some("Starbase can't write in the backup folder."));
    assert_eq!(notice::cause(None, &no(ErrorKind::AlreadyExists)), None, "an earlier try is in the way: nothing was tried");
    assert_eq!(notice::cause(Some(1000), &no(ErrorKind::AlreadyExists)), Some("The backup disk is full."));

    let base = crate::testapp::temp_folder("starbase-backup-notice");
    let to = base.join("backups");
    std::fs::create_dir_all(&to).unwrap();
    backup::update(&base, |s| {
        s.insert("to".into(), json!(to.to_str().unwrap()));
    })
    .unwrap();
    let vague = format!("{} The server's log has the details.", backup::DIDNT_WORK);
    assert!(notice::try_to_write(&to).is_ok(), "control");
    assert_eq!(std::fs::read_dir(&to).unwrap().count(), 0, "the try leaves nothing behind");
    // A folder in the place of the file it tries with.
    std::fs::create_dir(to.join(".starbase-write-test")).unwrap();
    assert_eq!(notice::reason(&base, vague.clone()), vague, "that tells nothing");
    assert_eq!(notice::reason(&base, "It knew why.".into()), "It knew why.");
    std::fs::remove_dir_all(&to).unwrap();
    assert_eq!(notice::reason(&base, vague.clone()), vague, "no folder: nothing to try");
    std::fs::remove_dir_all(&base).ok();
}

/// The backup folder may be one that others write in: a link there leads to no other file.
#[cfg(unix)]
#[test]
fn the_try_to_write_follows_no_link() {
    let dir = crate::testapp::temp_folder("starbase-backup-link");
    std::fs::write(dir.join("kept.txt"), b"kept").unwrap();
    std::os::unix::fs::symlink(dir.join("kept.txt"), dir.join(".starbase-write-test")).unwrap();
    assert!(notice::try_to_write(&dir).is_ok(), "the link is only in the way");
    assert_eq!(std::fs::read(dir.join("kept.txt")).unwrap(), b"kept");
    std::fs::remove_dir_all(&dir).ok();
}
