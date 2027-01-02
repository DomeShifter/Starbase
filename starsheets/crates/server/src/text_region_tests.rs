//! Card 691: what 03/04/2026 in a .csv or .tsv means never changes because a person picks another region, the file gets
//! another owner, or it is copied. Through the routes; ann is not the server's owner.

use serde_json::{Value, json};

use super::*;
use crate::failed_read_moves_tests::{W, enc, ok, world};
use crate::live::tests::{edit, join_as};
use crate::store::job_test::{MOVE_KILL_POINTS, move_as_job, move_killed_at, wait_job};
use crate::tests::{Got, post, send};

const DATES: &[u8] = b"Due,Month\r\n03/04/2026,\r\n";
const APRIL: u64 = 46115;
const MARCH: u64 = 46085;
const UK: u64 = 0;
const US: u64 = 1;
/// What the person reads when the record can't be written.
const SAID: &str = "how the dates in your CSV and TSV files are read";

fn user(w: &W, who: &str) -> auth::User {
    auth::users(&w.app.store).into_iter().find(|u| u.username == who).unwrap()
}

fn cookie(w: &W, who: &str) -> String {
    format!("starsheets_session={}", auth::new_session(&w.app.store, who).unwrap())
}

/// What A2 of the file is, for `who`, who opens it anew.
fn read(w: &W, id: &str, who: &str) -> Value {
    match imports::fetch(&w.app, "elsewhere", Some(&user(w, who)), id, "A2") {
        Ok(v) => v[0][0].as_f64().map_or_else(|| v[0][0].clone(), |day| json!(day as u64)),
        Err(_) => json!("can't be read"),
    }
}

async fn upload(w: &W, who: &str, folder: &str, name: &str) -> String {
    let bytes = if name.ends_with(".tsv") { String::from_utf8_lossy(DATES).replace(',', "\t").into_bytes() } else { DATES.to_vec() };
    let r = send(&w.app, &w.ip, "POST", &format!("/api/files?name={name}&as_is=1&folder={}", enc(folder)), &cookie(w, who), &[], bytes).await;
    ok(&r, "upload");
    r.json["id"].as_str().unwrap().to_string()
}

async fn choose(w: &W, who: &str, locale: u64) -> Got {
    let date = starsheets_sync::region::LOCALES[locale as usize].2;
    let v = json!({"changes": {"sheets.formats": {"v": {"locale": locale, "date": date}}}});
    post(&w.app, &w.ip, "/api/me/settings", &cookie(w, who), v).await
}

fn locale(w: &W, who: &str) -> Value {
    spaces::settings(&w.app.store, &user(w, who)).unwrap().get("sheets.formats").map_or(Value::Null, |f| f["v"]["locale"].clone())
}

fn id_at(w: &W, path: &str) -> String {
    let index = w.app.store.synced_index().unwrap();
    index.iter().find(|(_, p)| *p == path).unwrap_or_else(|| panic!("no {path} in {index:?}")).0.clone()
}

/// ann's world with Trip/d.csv, Trip/In/d.tsv and the Bin's gone.csv: (world, the three ids).
async fn dated() -> (W, [String; 3]) {
    let w = world().await;
    let d = upload(&w, "ann", "ann/Trip", "d.csv").await;
    ok(&w.call("POST", "/api/folders?path=ann%2FTrip&name=In", &cookie(&w, "ann")).await, "folder");
    let t = upload(&w, "ann", "ann/Trip/In", "d.tsv").await;
    let gone = upload(&w, "ann", "ann", "gone.csv").await;
    ok(&w.call("DELETE", &format!("/api/files/{gone}"), &cookie(&w, "ann")).await, "to the Bin");
    (w, [d, t, gone])
}

#[tokio::test]
async fn picking_another_region_leaves_every_date_as_it_was() {
    let (w, [d, t, gone]) = dated().await;
    assert_eq!((read(&w, &d, "ann"), read(&w, &t, "ann")), (json!(APRIL), json!(APRIL)));
    for pick in [US, UK, US, 11] {
        ok(&choose(&w, "ann", pick).await, "the choice");
        assert_eq!(locale(&w, "ann"), pick);
        assert_eq!((read(&w, &d, "ann"), read(&w, &t, "ann")), (json!(APRIL), json!(APRIL)), "after {pick}");
    }
    ok(&w.call("POST", "/api/bin/restore?name=gone.csv", &cookie(&w, "ann")).await, "back from the Bin");
    assert_eq!(read(&w, &gone, "ann"), APRIL, "what was in the Bin meanwhile");
    // A file that comes later is read with the region of now.
    ok(&choose(&w, "ann", US).await, "the choice");
    let new = upload(&w, "ann", "ann", "new.csv").await;
    assert_eq!(read(&w, &new, "ann"), MARCH);
    // Somebody else's choice is nothing to ann's files.
    ok(&choose(&w, "bea", US).await, "bea's choice");
    assert_eq!((read(&w, &d, "ann"), read(&w, &new, "ann")), (json!(APRIL), json!(MARCH)));
}

/// In the room: the formula, and a new date typed in a file that was there before.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_file_keeps_its_dates_when_it_is_read_again() {
    let (w, [d, ..]) = dated().await;
    let full = w.app.store.full("ann/Trip/d.csv");
    ok(&choose(&w, "ann", US).await, "the choice");
    let mut tab = join_as(&w.app, &d, "a", "a", Some(user(&w, "ann")), true);
    edit(&w.app, &d, &mut tab, "cell.set", json!({"cell": "B2", "input": "=MONTH(A2)"}));
    live::tests::wait_until(|| std::fs::read(&full).unwrap() != DATES);
    assert_eq!(std::fs::read_to_string(&full).unwrap(), "Due,Month\r\n03/04/2026,4\r\n");
}

#[tokio::test]
async fn a_choice_that_cant_be_noted_is_refused_whole() {
    let (w, [d, ..]) = dated().await;
    w.block("regions.json");
    let got = choose(&w, "ann", US).await;
    assert_eq!(got.status, 503, "{}", got.json);
    let why = got.json["error"].as_str().unwrap();
    assert!(why.contains(SAID) && !why.contains(".json"), "{why}");
    assert_eq!((locale(&w, "ann"), read(&w, &d, "ann")), (Value::Null, json!(APRIL)));
    // Any other choice is saved all the same.
    let other = json!({"changes": {"scheme": {"v": "dark"}, "sheets.formats": {"v": {"locale": UK, "time": "h:mm"}}}});
    ok(&post(&w.app, &w.ip, "/api/me/settings", &cookie(&w, "ann"), other).await, "no other dates");
    w.unblock("regions.json");
    ok(&choose(&w, "ann", US).await, "the next try");
    assert_eq!((locale(&w, "ann"), read(&w, &d, "ann")), (json!(US), json!(APRIL)));
    // A record that can't be read is no guess: nothing opens, nothing is written over it.
    let record = w.app.store.meta().join("regions.json");
    let good = std::fs::read(&record).unwrap();
    for bad in [&b"{\"x"[..], b"", b"[]"] {
        std::fs::write(&record, bad).unwrap();
        crate::store::forget_kept(&record);
        assert_eq!(read(&w, &d, "ann"), "can't be read");
        assert_eq!(choose(&w, "ann", UK).await.status, 503);
        assert_eq!(std::fs::read(&record).unwrap(), bad);
    }
    std::fs::write(&record, good).unwrap();
    crate::store::forget_kept(&record);
    assert_eq!((locale(&w, "ann"), read(&w, &d, "ann")), (json!(US), json!(APRIL)));
}

/// The record is written and the choice is not (a stop in between): the same dates, and the next try works.
#[tokio::test]
async fn a_stop_between_the_record_and_the_choice_changes_nothing() {
    let (w, [d, ..]) = dated().await;
    ok(&post(&w.app, &w.ip, "/api/me/settings", &cookie(&w, "ann"), json!({"changes": {"scheme": {"v": "dark"}}})).await, "set-up");
    w.block("people/ann.json");
    assert_eq!(choose(&w, "ann", US).await.status, 503);
    assert!(w.record("regions.json").contains_key(&d), "the record came first");
    assert_eq!((locale(&w, "ann"), read(&w, &d, "ann")), (Value::Null, json!(APRIL)));
    w.unblock("people/ann.json");
    ok(&choose(&w, "ann", US).await, "the next try");
    assert_eq!(read(&w, &d, "ann"), APRIL);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_choices_at_once_leave_the_dates() {
    let (w, [d, t, _]) = dated().await;
    for _ in 0..10 {
        let new = upload(&w, "ann", "ann", "n.csv").await;
        let before = read(&w, &new, "ann");
        let (a, b) = tokio::join!(choose(&w, "ann", US), choose(&w, "ann", UK));
        ok(&a, "one");
        ok(&b, "the other");
        assert_eq!((read(&w, &d, "ann"), read(&w, &t, "ann")), (json!(APRIL), json!(APRIL)));
        assert_eq!(read(&w, &new, "ann"), before);
    }
}

/// Every way to copy: bea, who reads dates the other way, gets the dates of the file she copied.
#[tokio::test]
async fn a_copy_has_the_dates_of_its_source() {
    let (w, [d, ..]) = dated().await;
    ok(&choose(&w, "bea", US).await, "bea's region");
    ok(&choose(&w, "ann", UK).await, "ann's region");
    let (ann, bea) = (cookie(&w, "ann"), cookie(&w, "bea"));
    let old = |w: &W| (w.picture(), w.record("regions.json"));
    // A viewer's copy into her own files, before and after ann has another region.
    for round in 0..2 {
        let one = format!("/api/files/{d}/copy?folder=bea");
        let before = old(&w);
        w.block("regions.json");
        let got = w.call("POST", &one, &bea).await;
        assert!(got.status >= 500 && !got.json.to_string().contains(".json"), "{} {}", got.status, got.json);
        w.unblock("regions.json");
        assert!(old(&w) == before, "a copy that failed left something: {:?}", w.picture().0.keys());
        let r = w.call("POST", &one, &bea).await;
        ok(&r, "the copy");
        let id = r.json["id"].as_str().unwrap();
        assert_eq!(read(&w, id, "bea"), APRIL, "round {round}");
        // A copy of the copy.
        let r = w.call("POST", &format!("/api/files/{id}/copy"), &bea).await;
        assert_eq!(read(&w, r.json["id"].as_str().unwrap(), "bea"), APRIL);

        let all = format!("/api/folders/copy?path=ann%2FTrip&to={}", "bea");
        let before = old(&w);
        w.block("regions.json");
        let got = w.call("POST", &all, &bea).await;
        assert!(got.status >= 500 && !got.json.to_string().contains(".json"), "{} {}", got.status, got.json);
        w.unblock("regions.json");
        assert!(old(&w) == before, "a folder copy that failed left something: {:?}", w.picture().0.keys());
        let r = w.call("POST", &all, &bea).await;
        ok(&r, "the folder copy");
        let to = r.json["path"].as_str().unwrap();
        for name in ["d.csv", "In/d.tsv"] {
            assert_eq!(read(&w, &id_at(&w, &format!("{to}/{name}")), "bea"), APRIL, "round {round}: {name}");
        }
        ok(&choose(&w, "ann", US).await, "ann's other region");
    }
    let r = w.call("POST", &format!("/api/files/{d}/copy"), &ann).await;
    assert_eq!(read(&w, r.json["id"].as_str().unwrap(), "ann"), APRIL, "her own copy");
}

/// The same for what goes as a job (a big folder, another disk), a copy and a move.
#[tokio::test]
async fn a_long_copy_or_move_has_the_dates_of_its_source() {
    let (w, [d, t, _]) = dated().await;
    ok(&choose(&w, "bea", US).await, "bea's region");
    let s = &w.app.store;
    for what in ["copy", "move"] {
        let url = format!("folders/{what}?path=ann/Trip&to=bea");
        let before = (w.picture().0, w.record("regions.json"));
        w.block("regions.json");
        let job = move_as_job(s, &url);
        let end = wait_job(s, &job);
        assert!(end["state"] == "failed" && !end.to_string().contains(".json"), "{end}");
        w.unblock("regions.json");
        assert!((w.picture().0, w.record("regions.json")) == before, "a {what} that failed left something");
        let job = move_as_job(s, &url);
        let end = wait_job(s, &job);
        assert_eq!(end["state"], "done", "{end}");
        let to = if what == "copy" { "bea/Trip" } else { "bea/Trip (1)" };
        let to = if s.full(to).is_dir() { to.to_string() } else { w.record("index.json")[&d].as_str().unwrap().replace("/d.csv", "") };
        for name in ["d.csv", "In/d.tsv"] {
            assert_eq!(read(&w, &id_at(&w, &format!("{to}/{name}")), "bea"), APRIL, "{what}: {to}/{name}");
        }
    }
    assert!(w.record("index.json")[&t].as_str().unwrap().starts_with("bea/"), "moved with its id");
}

/// The server stops at any point of such a job: after the restart it is done or undone, with the same dates.
#[tokio::test]
async fn a_job_cut_off_at_any_point_changes_no_date() {
    let copies = [(0, None, false), (1, None, false), (1, Some(0), true), (2, None, true)];
    for (what, point) in MOVE_KILL_POINTS.map(|p| ("move", p)).into_iter().chain(copies.map(|p| ("copy", p))) {
        let (w, [d, t, _]) = dated().await;
        ok(&choose(&w, "bea", US).await, "bea's region");
        move_killed_at(&w.app.store, &format!("folders/{what}?path=ann/Trip&to=bea"), point);
        let there = w.app.store.full("bea/Trip").is_dir();
        assert_eq!(there, point.2, "{what} {point:?}");
        if there {
            for name in ["d.csv", "In/d.tsv"] {
                assert_eq!(read(&w, &id_at(&w, &format!("bea/Trip/{name}")), "bea"), APRIL, "{what} {point:?}: {name}");
            }
        }
        if !there && what == "copy" {
            assert!(w.record("regions.json").is_empty(), "{point:?}: notes of files that never came");
        }
        if !(there && what == "move") {
            assert_eq!((read(&w, &d, "ann"), read(&w, &t, "ann")), (json!(APRIL), json!(APRIL)), "{what} {point:?}: ann's");
        }
    }
}

/// Into a shared drive, which has no region of its own, and out of it again.
#[tokio::test]
async fn another_owner_changes_no_date() {
    let (w, [d, t, _]) = dated().await;
    let ann = cookie(&w, "ann");
    ok(&choose(&w, "ann", US).await, "ann's region");
    let new = upload(&w, "ann", "ann", "us.csv").await;
    let inside = upload(&w, "ann", "ann/A", "in.csv").await;
    let made = post(&w.app, &w.ip, "/api/drives", &ann, json!({"name": "Team"})).await;
    let drive = format!("%2B{}", made.json["id"].as_str().unwrap());
    let before = w.picture();
    w.block("regions.json");
    for call in [format!("/api/files/{new}/move?folder={drive}"), format!("/api/folders/move?path=ann%2FA&to={drive}")] {
        let got = w.call("POST", &call, &ann).await;
        assert!(got.status >= 500, "{call}: {} {}", got.status, got.json);
        assert!(w.picture() == before, "{call} was refused, but something changed");
    }
    w.unblock("regions.json");
    for (id, call) in [(&new, format!("/api/files/{new}/move?folder={drive}")), (&inside, format!("/api/folders/move?path=ann%2FA&to={drive}"))] {
        ok(&w.call("POST", &call, &ann).await, "into the drive");
        assert_eq!(read(&w, id, "ann"), MARCH, "{call}");
    }
    // A file of the drive comes to ann, who reads the other way.
    let theirs = upload(&w, "ann", &format!("+{}", made.json["id"].as_str().unwrap()), "drive.csv").await;
    assert_eq!(read(&w, &theirs, "ann"), APRIL);
    ok(&w.call("POST", &format!("/api/files/{theirs}/move?folder=ann"), &ann).await, "out of the drive");
    assert_eq!((read(&w, &theirs, "ann"), read(&w, &d, "ann"), read(&w, &t, "ann")), (json!(APRIL), json!(APRIL), json!(APRIL)));
}

#[tokio::test]
async fn the_files_of_a_removed_account_keep_their_dates() {
    let w = world().await;
    ok(&choose(&w, "ann", US).await, "ann's region");
    let d = upload(&w, "ann", "ann", "d.csv").await;
    let gone = upload(&w, "ann", "ann", "gone.csv").await;
    ok(&w.call("DELETE", &format!("/api/files/{gone}"), &cookie(&w, "ann")).await, "to the Bin");
    let before = w.picture();
    w.block("regions.json");
    let got = w.call("DELETE", "/api/users?username=ann", &w.boss).await;
    assert!(got.status >= 500 && !got.json.to_string().contains(".json"), "{} {}", got.status, got.json);
    assert!(w.picture() == before, "refused, but something changed");
    w.unblock("regions.json");
    ok(&w.call("DELETE", "/api/users?username=ann", &w.boss).await, "the removal");
    assert_eq!(read(&w, &d, "boss"), MARCH);
    let bin = w.record("bin.json");
    let (name, _) = bin.iter().find(|(_, r)| r.to_string().contains(&gone)).unwrap_or_else(|| panic!("{bin:?}"));
    ok(&w.call("POST", &format!("/api/bin/restore?name={}", enc(name.split_once('/').unwrap().1)), &w.boss).await, "back from the Bin");
    assert_eq!(read(&w, &gone, "boss"), MARCH);
}

/// An earlier version and new contents are the same file: the region it has stays.
#[tokio::test]
async fn new_contents_and_an_earlier_version_are_read_as_the_file_is() {
    let (w, [d, ..]) = dated().await;
    let ann = cookie(&w, "ann");
    ok(&choose(&w, "ann", US).await, "the choice");
    ok(
        &send(&w.app, &w.ip, "PUT", &format!("/api/files/{d}"), &ann, &[("If-Match", "*")], b"Due,Month\r\n04/04/2026,\r\n".to_vec()).await,
        "new contents",
    );
    assert_eq!(read(&w, &d, "ann"), APRIL + 1);
    let all = w.call("GET", &format!("/api/files/{d}/versions"), &ann).await;
    let first = all.json.as_array().unwrap().last().unwrap()["v"].clone();
    let first = first.as_str().map_or_else(|| first.to_string(), str::to_string);
    ok(&w.call("POST", &format!("/api/files/{d}/versions/{first}/restore"), &ann).await, "the earlier version");
    assert_eq!(read(&w, &d, "ann"), APRIL);
}

/// Folders as the version before left them: no record, and reading makes none. What goes for good leaves none.
#[tokio::test]
async fn older_folders_open_as_they_did_and_nothing_stays_behind() {
    let w = world().await;
    ok(&choose(&w, "ann", US).await, "her region, before there was a record");
    let d = upload(&w, "ann", "ann", "d.csv").await;
    let record = w.app.store.meta().join("regions.json");
    let _ = std::fs::remove_file(&record);
    crate::store::forget_kept(&record);
    assert_eq!(read(&w, &d, "ann"), MARCH);
    assert!(!record.exists(), "reading writes nothing");
    ok(&choose(&w, "ann", UK).await, "the choice");
    assert_eq!(read(&w, &d, "ann"), MARCH);
    ok(&w.call("DELETE", &format!("/api/files/{d}"), &cookie(&w, "ann")).await, "to the Bin");
    assert!(w.record("regions.json").contains_key(&d));
    ok(&w.call("DELETE", "/api/bin?name=d.csv", &cookie(&w, "ann")).await, "for good");
    assert!(!w.record("regions.json").contains_key(&d), "its record went with it");
}
