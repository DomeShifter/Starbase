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

// ---- what takes days, or a disk of its own: asked of the rule itself

const DAY: i64 = 86_400;

/// The rule's reason, with the server up for `up` days.
fn told(s: &Value, up: i64, busy: bool) -> Value {
    notice::notice(s.as_object().unwrap(), jiff::Timestamp::now(), up * DAY, busy)["reason"].clone()
}

/// A dead share: the run never comes back, so nothing fails and nothing else is tried.
#[test]
fn a_backup_that_never_ends_is_told_after_a_day() {
    let mut s = failing(100);
    s["last"] = json!({ "when": s["last_ok"], "ok": true });
    s["started"] = ago(23);
    assert_eq!(told(&s, 9, true), Value::Null, "a big first backup may take a while");
    s["started"] = ago(25);
    assert_eq!(told(&s, 9, true), "A backup has been running for more than a day.");
    // Begun before the server was: cut off, though the place is taken (a backup being deleted, say).
    assert_eq!(told(&s, 1, true), "The server stopped during the backup.");
}

/// Something else hangs in the backup's place: no try is ever made.
#[test]
fn no_try_at_all_is_told_once_the_server_is_up_for_a_day() {
    let mut s = failing(100);
    s["last"] = json!({ "when": s["last_ok"], "ok": true });
    assert_eq!(told(&s, 0, true), Value::Null, "the server was off: its next backup comes by itself");
    assert_eq!(told(&s, 2, true), "No backup has started for more than a day.");
    s["last_ok"] = ago(71);
    assert_eq!(told(&s, 2, true), Value::Null, "not three days yet");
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
    assert_eq!(notice::reason(&base, vague.clone()), "Starbase can't write in the backup folder.");
    assert_eq!(notice::reason(&base, "It knew why.".into()), "It knew why.");
    std::fs::remove_dir_all(&to).unwrap();
    assert_eq!(notice::reason(&base, vague.clone()), vague, "no folder: nothing to try");
    std::fs::remove_dir_all(&base).ok();
}
