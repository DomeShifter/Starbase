//! Card 512: an account's name after the account was removed. What it had goes with it; whatever
//! couldn't go keeps the name from being given out again, and so does what can't be read.

use rusqlite::params;

use super::http::{Got, get, send};
use super::*;
use crate::photos::{decisions_ix, faces, locked};
use crate::{Shared, auth, spaces};

fn store(name: &str, people: &[&str]) -> Store {
    let s = Store { root: tmp(name), keep: 3, spaces: true };
    for u in people {
        auth::add(&s, u, u, &format!("{u}password")).unwrap();
        std::fs::create_dir_all(s.full(u)).unwrap();
    }
    s
}

fn write(path: &Path, holds: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, holds).unwrap();
}

/// Why nobody can be added as `who` (None: they were).
fn refused(s: &Store, who: &str) -> Option<String> {
    let first = auth::check_new(s, who, "New").err();
    let last = auth::add_hashed(s, who, "New", String::new()).err();
    assert_eq!(first, last, "the first look and the last say the same");
    last
}

fn there(s: &Store, who: &str) -> bool {
    auth::users(s).iter().any(|u| u.username == who)
}

/// Each thing an unfinished removal can leave, on its own: the name is refused, and what is left
/// is named. `{` alone is a file that can't be read: unknown is not "nothing there".
#[test]
fn a_removed_name_is_refused_while_anything_of_it_is_left() {
    let s = store("name-each", &["boss", "ann"]);
    s.synced_index().unwrap();
    let meta = s.meta();
    let id = "0123456789abcdef0123456789abcdef";
    let upload = format!("uploads/{id}.json");
    let rows: &[(&str, &str, &str)] = &[
        ("index.json", "{\"x1\": \"eve/diary.txt\"}", "index.json"),
        ("folders.json", "{\"x1\": \"eve/Letters\"}", "folders.json"),
        ("bin.json", "{\"eve/old.txt\": {\"original\": \"eve/old.txt\"}}", "bin.json"),
        ("sessions.json", "{\"h\": {\"user\": \"eve\", \"expires\": 9e12}}", "sessions.json"),
        ("sessions.json", "{", "sessions.json"),
        ("devices.json", "{\"devices\": {\"h\": {\"user\": \"eve\"}}}", "devices.json"),
        ("devices.json", "{", "devices.json"),
        ("sharing.json", "{\"files\": {\"f\": {\"people\": [{\"username\": \"eve\", \"role\": \"view\"}]}}}", "sharing.json"),
        ("sharing.json", "{\"folders\": {\"f\": {\"people\": [{\"username\": \"eve\", \"role\": \"edit\"}]}}}", "sharing.json"),
        ("sharing.json", "{\"notebooks\": {\"f\": {\"people\": [{\"username\": \"eve\", \"role\": \"view\"}]}}}", "sharing.json"),
        ("sharing.json", "{\"notebooks\": {\"f\": {\"people\": [], \"owner\": \"eve\"}}}", "sharing.json"),
        ("sharing.json", "{", "sharing.json"),
        ("people/eve.avatar.jpg", "jpeg", "people/eve.avatar.jpg"),
        ("locked.json", "{\"files\": {\"f\": \"eve\"}}", "locked.json"),
        ("locked.json", "{", "locked.json"),
        ("keep-undo-657665.json", "{\"records\": []}", "keep-undo-657665.json"),
        ("transfers.json", "{\"j\": {\"who\": \"eve\", \"state\": \"copying\"}}", "transfers.json"),
        ("transfers.json", "{\"j\": {\"who\": \"eve\", \"state\": \"closed\", \"ended\": 9000000000}}", "transfers.json"),
        ("transfers.json", "{", "transfers.json"),
        ("batches.json", "{\"j\": {\"who\": \"eve\", \"state\": \"running\"}}", "batches.json"),
        ("batches.json", "{", "batches.json"),
        (&upload, "{\"who\": \"eve\", \"folder\": \"ann\", \"name\": \"a\", \"size\": 1}", "uploads"),
        (&upload, "{", "uploads"),
        ("imports.json", "{\"d\": {\"f\": {\"by\": \"eve\", \"at\": 1}}}", "imports.json"),
        ("albums-616e6e.json", "{\"albums\": [{\"id\": \"a\", \"members\": [[\"eve\", \"editor\"]]}]}", "ann"),
    ];
    for (file, holds, named) in rows {
        let path = meta.join(file);
        let was = std::fs::read(&path).ok();
        write(&path, holds);
        let why = refused(&s, "eve");
        assert!(!there(&s, "eve"), "{file} {holds}: the name was given out");
        assert!(why.as_deref().is_some_and(|w| w.contains(named)), "{file} {holds}: what is left is named: {why:?}");
        // The same with another person's name in it is no reason.
        if holds.len() > 1 && !file.contains("eve") && !file.contains("657665") {
            write(&path, &holds.replace("eve", "zoe"));
            assert_eq!(auth::check_new(&s, "eve", "New"), Ok(()), "{file} {holds}");
        }
        match was {
            Some(was) => std::fs::write(&path, was).unwrap(),
            // One of these that is missing after it was there is a failed read (store.rs, `of_people`).
            None if ["sessions.json", "sharing.json"].contains(file) => write(&path, "{}"),
            None => std::fs::remove_file(&path).unwrap(),
        }
    }
    assert_eq!(refused(&s, "eve"), None);
}

/// The accounts were saved and the removal stopped there: the folder still stands.
#[tokio::test]
async fn a_folder_of_a_removed_account_is_never_the_next_ones() {
    let s = store("name-folder", &["boss", "eve"]);
    write(&s.full("eve/diary.txt"), "dear diary");
    auth::remove(&s, "eve").unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    let new = json!({"username": "eve", "name": "Eve", "password": "evepassword"}).to_string();
    let r = send(&app, "POST", "/api/users", Some("boss"), &[], &new).await;
    assert!(r.status == 400 && !there(&app.store, "eve"), "{} {}", r.status, r.json);
    let why = r.json["error"].as_str().unwrap().to_string();
    assert!(why.contains("folder eve"), "{why}");
    // Something there that can't be looked into counts as there.
    std::fs::remove_dir_all(app.store.full("eve")).unwrap();
    std::fs::write(app.store.full("eve"), "").unwrap();
    assert!(refused(&app.store, "eve").is_some());
    std::fs::remove_file(app.store.full("eve")).unwrap();
    // An empty one is only what a late request made again.
    std::fs::create_dir(app.store.full("eve")).unwrap();
    let r = send(&app, "POST", "/api/users", Some("boss"), &[], &new).await;
    assert_eq!((r.status, there(&app.store, "eve")), (200, true), "{}", r.json);
}

/// The sign-ins couldn't be ended: that is said, and nobody gets the name while one is left.
#[test]
fn a_removal_whose_sign_ins_stay_is_said_to_be_unfinished() {
    let s = store("name-signin", &["boss", "eve"]);
    let cookie = auth::new_session(&s, "eve").unwrap();
    assert_eq!(auth::session_user(&s, &cookie).map(|u| u.username).as_deref(), Some("eve"), "control");
    let blocked = s.meta().join("sessions.json.tmp");
    std::fs::create_dir_all(blocked.join("x")).unwrap();
    let r = spaces::remove_account(&s, "eve");
    assert!(!there(&s, "eve"));
    assert!(r.as_ref().is_err_and(|e| e.contains("may not all be put away")), "{r:?}");
    std::fs::remove_dir_all(blocked).unwrap();
    let why = refused(&s, "eve");
    assert!(why.as_deref().is_some_and(|w| w.contains("sessions.json")), "{why:?}");
    assert!(auth::session_user(&s, &cookie).is_none(), "the old cookie is nobody's");
}

/// The names, chosen pictures, "not alike" answers and merges one account made in Photos.
#[test]
fn what_a_removed_account_said_about_faces_is_not_the_next_ones() {
    let s = store("name-faces", &["boss", "bob", "eve"]);
    let ph = service(&s).unwrap();
    let sid = "00112233aabbccdd";
    ph.with_db(|ix| -> rusqlite::Result<()> {
        let c = ix.conn();
        c.execute("INSERT INTO people(id, name, created) VALUES(1, '', 0)", [])?;
        c.execute("INSERT INTO person_sid(person, sid) VALUES(1, ?1)", [sid])?;
        for (u, n) in [("eve", "my secret aunt"), ("bob", "Aunt")] {
            c.execute("INSERT INTO person_names(person, user, name) VALUES(1, ?1, ?2)", params![u, n])?;
            c.execute("INSERT INTO lookalike_dismissed(user, a, b) VALUES(?1, 'a', 'b')", [u])?;
            faces::set_setting(ix, &format!("cover:1:{u}"), "7")?;
            decisions_ix::note(c, &format!("name:{u}:{sid}"), json!(n), u)?;
            decisions_ix::note(c, &format!("cover:{u}:{sid}"), json!("m|t|0,0,0,0"), u)?;
            decisions_ix::note(c, &format!("apart:{u}:a:b"), json!(true), u)?;
            let kept = faces::Kept { names: vec![(2, "eve".into(), "her other aunt".into())], ..Default::default() };
            c.execute("INSERT INTO merges(at, user, person, kept) VALUES(1, ?1, 1, ?2)", params![u, serde_json::to_string(&kept).unwrap()])?;
        }
        Ok(())
    })
    .unwrap();
    let left = |u: &str| {
        ph.with_db(|ix| {
            let c = ix.conn();
            let n = |sql: &str| c.query_row(sql, [u], |r| r.get::<_, i64>(0)).unwrap();
            let line = |k: String| decisions_ix::value(c, &k).unwrap() != Value::Null;
            [
                !faces::people(ix, u).unwrap().is_empty(),
                faces::setting(ix, &format!("cover:1:{u}")).is_some(),
                n("SELECT COUNT(*) FROM lookalike_dismissed WHERE user = ?1") > 0,
                n("SELECT COUNT(*) FROM merges WHERE user = ?1") > 0,
                line(format!("name:{u}:{sid}")),
                line(format!("cover:{u}:{sid}")),
                line(format!("apart:{u}:a:b")),
            ]
        })
    };
    assert_eq!((left("eve"), left("bob")), ([true; 7], [true; 7]), "control");
    // While they can't go (the index refuses to be changed), the name is refused.
    ph.with_db(|ix| ix.conn().execute_batch("PRAGMA query_only = ON")).unwrap();
    assert!(spaces::remove_account(&s, "eve").is_err_and(|e| e.contains("may not all be put away")));
    let why = refused(&s, "eve");
    assert!(why.as_deref().is_some_and(|w| w.contains("Photos")), "{why:?}");
    ph.with_db(|ix| ix.conn().execute_batch("PRAGMA query_only = OFF")).unwrap();
    // Bob's own stay; a second person with the same story is removed without trouble.
    assert_eq!(left("bob"), [true; 7]);
    assert!(spaces::remove_account(&s, "bob").is_ok());
    assert_eq!((left("bob"), refused(&s, "bob")), ([false; 7], None));
    // Undoing somebody else's merge brings no name back either.
    let kept: String = ph.with_db(|ix| ix.conn().query_row("SELECT kept FROM merges ORDER BY id LIMIT 1", [], |r| r.get(0))).unwrap();
    assert!(kept.contains("her other aunt"), "control: eve's are still there, as her removal failed");
    drop(ph);
}

/// The same for one whose removal went well, asked through the pages.
#[tokio::test]
async fn a_new_account_with_a_removed_name_sees_no_face_name_of_the_old_one() {
    let s = store("name-faces-new", &["boss", "bob", "eve"]);
    let ph = service(&s).unwrap();
    ph.with_db(|ix| -> rusqlite::Result<()> {
        let c = ix.conn();
        c.execute("INSERT INTO people(id, name, created) VALUES(1, '', 0)", [])?;
        c.execute("INSERT INTO person_names(person, user, name) VALUES(1, 'eve', 'my secret aunt')", [])?;
        let kept = faces::Kept {
            names: vec![(2, "eve".into(), "her other aunt".into()), (2, "bob".into(), "Jo".into())],
            others: Some(vec![(1, "eve".into()), (1, "bob".into())]),
            ..Default::default()
        };
        c.execute("INSERT INTO merges(at, user, person, kept) VALUES(1, 'bob', 1, ?1)", [serde_json::to_string(&kept).unwrap()])?;
        Ok(())
    })
    .unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    let r = send(&app, "DELETE", "/api/users?username=eve", Some("boss"), &[], "").await;
    assert_eq!(r.status, 200, "{}", r.json);
    let new = json!({"username": "eve", "name": "Eve", "password": "evepassword2"}).to_string();
    assert_eq!(send(&app, "POST", "/api/users", Some("boss"), &[], &new).await.status, 200);
    assert_eq!(ph.with_db(|ix| faces::people(ix, "eve")).unwrap(), HashMap::new());
    let kept: String = ph.with_db(|ix| ix.conn().query_row("SELECT kept FROM merges", [], |r| r.get(0))).unwrap();
    assert!(!kept.contains("her other aunt") && kept.contains("Jo"), "bob's Undo brings back his own names only: {kept}");
    let kept: faces::Kept = serde_json::from_str(&kept).unwrap();
    assert_eq!(kept.others, Some(vec![(1, "bob".into())]), "nor does the record say that eve named anybody");
}

/// The index lies in a cache folder and can be gone while the decision lines are there: they are
/// read before anything is said about a name, for a new index would bring the names back.
#[test]
fn a_missing_photo_index_is_not_nothing_when_its_lines_are_there() {
    let s = store("name-faces-lines", &["boss"]);
    assert_eq!(refused(&s, "eve"), None);
    assert!(crate::photos::running(&s).is_none(), "control: no index and no lines, nothing is started");
    write(&s.meta().join(crate::photos::decisions_move::FILE), "");
    assert_eq!(refused(&s, "ann"), None);
    assert!(crate::photos::running(&s).is_some(), "the lines were read");
}

/// Locked pictures of a removed account: hidden from everybody as before, and no later account of
/// that name lists or unlocks them. (A name no other test uses: who has Locked open is kept by name.)
#[tokio::test]
async fn locked_pictures_of_a_removed_account_stay_hidden_from_everybody() {
    let s = store("name-locked", &["boss", "lkeve"]);
    write(&s.full("lkeve/a.jpg"), "a picture");
    let id = s.synced_index().unwrap().into_iter().find(|(_, p)| p == "lkeve/a.jpg").unwrap().0;
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    let post = async |uri: &str, who: &str, b: Value| -> Got { send(&app, "POST", uri, Some(who), &[], &b.to_string()).await };
    assert_eq!(post("/api/photos/locked/add", "lkeve", json!({"files": [id]})).await.json["changed"], 1);
    assert_eq!(post("/api/photos/locked/unlock", "lkeve", json!({"password": "lkevepassword"})).await.status, 200);
    let hidden = |who: &str| locked::hidden_for(&app.store, Some(who), true).unwrap().contains(&id);
    assert_eq!((hidden("boss"), hidden("lkeve")), (true, false), "control: open for its owner only");
    let r = send(&app, "DELETE", "/api/users?username=lkeve", Some("boss"), &[], "").await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(app.store.full("boss/Removed – lkeve/a.jpg").is_file());
    let boss_sees = async || get(&app, "/api/files", Some("boss"), &[]).await.json.to_string().contains(id.as_str());
    assert!(hidden("boss") && !boss_sees().await, "for the server's owner as before");
    let r = post("/api/users", "boss", json!({"username": "lkeve", "name": "New", "password": "lkevepassword"})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(hidden("lkeve"), "the old one had it open; the new one has not");
    let mut theirs = get(&app, "/api/photos/locked", Some("lkeve"), &[]).await;
    assert_eq!((theirs.status, theirs.json["unlocked"].take()), (200, json!(false)), "Locked asks the new one for the password first");
    assert_eq!(post("/api/photos/locked/unlock", "lkeve", json!({"password": "lkevepassword"})).await.status, 200);
    let ids = get(&app, "/api/photos/locked/ids", Some("lkeve"), &[]).await;
    assert_eq!(ids.json["ids"], json!([]), "none of the old one's");
    assert!(hidden("lkeve") && hidden("boss"));
    assert_eq!(post("/api/photos/locked/remove", "lkeve", json!({"files": [id]})).await.json["changed"], 0);
    assert!(hidden("boss"));
}

/// Finished jobs go with the account (a list of them shows file names); one still going keeps the
/// name until it has ended.
#[test]
fn jobs_of_a_removed_account_are_not_the_next_ones() {
    let s = store("name-jobs", &["boss", "eve", "bob"]);
    let meta = s.meta();
    let of = |state: &str| {
        let end = crate::store::now() as i64;
        json!({"e": {"who": "eve", "state": state, "ended": end}, "b": {"who": "bob", "state": "closed", "ended": end}}).to_string()
    };
    write(&meta.join("transfers.json"), &of("closed"));
    write(&meta.join("batches.json"), &of("done"));
    write(&meta.join("imports.json"), "{\"d\": {\"f\": {\"by\": \"eve\", \"at\": 1}, \"g\": {\"by\": \"bob\", \"at\": 1}}}");
    write(&meta.join("keep-undo-657665.json"), "{\"records\": []}");
    assert!(spaces::remove_account(&s, "eve").is_ok());
    let who = |all: serde_json::Map<String, Value>| all.values().map(|r| r["who"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!((who(s.load_transfers()), who(s.load_batches())), (vec!["bob".to_string()], vec!["bob".to_string()]));
    assert_eq!(crate::imports::allows(&s, "d"), [("g".to_string(), "bob".to_string())]);
    assert!(!meta.join("keep-undo-657665.json").exists());
    assert_eq!(refused(&s, "eve"), None);
    write(&meta.join("transfers.json"), &of("copying"));
    assert!(spaces::remove_account(&s, "eve").is_ok());
    assert_eq!(s.load_transfers().len(), 2, "a job still going keeps its record");
    assert!(refused(&s, "eve").is_some());
}

/// `people/bob.words.json` is bob's own dictionary and would be the settings of "bob.words".
#[test]
fn two_accounts_never_share_a_file() {
    let s = store("name-words", &["boss", "bob"]);
    let why = refused(&s, "bob.words");
    assert!(why.is_some() && !there(&s, "bob.words"), "a new name ending in .words");
    let sso = auth::add_linked(&s, "ann.words", "Ann", "iss", "1", false).unwrap();
    assert!(!sso.username.ends_with(".words"), "single sign-on takes another: {}", sso.username);
    let empty = Store { root: tmp("name-words-first"), keep: 3, spaces: true };
    assert!(auth::add_hashed(&empty, "ann.words", "Ann", String::new()).is_err(), "nor the first account");
    // Accounts from before: they keep working, and the other half of their name is not given out.
    let users = s.meta().join("users.json");
    let mut all = s.load_json(&users);
    for u in ["zoe.words", "bob.words"] {
        all["users"].as_array_mut().unwrap().push(json!({"username": u, "name": "Zoe", "hash": "h", "id": u}));
    }
    s.save_json(&users, &Value::Object(all)).unwrap();
    assert!(auth::login_hash(&s, "zoe.words").unwrap().is_some() && auth::update_hashed(&s, "zoe.words", Some("Z"), None, None).is_ok());
    write(&s.meta().join("people/zoe.words.json"), "{\"starred\": [\"f:x\"]}");
    let why = refused(&s, "zoe").expect("zoe's dictionary would be zoe.words' settings");
    assert!(!why.contains(".json"), "a living person's file is never named to be taken away: {why}");
    // One of two that share a file is removed: the file is the other one's too.
    write(&s.meta().join("people/bob.words.json"), "{\"words\": [\"solstice\"]}");
    assert!(spaces::remove_account(&s, "bob.words").is_ok());
    assert!(crate::words::list(&s, "bob").unwrap().keys().eq(["solstice"]));
}

/// Looking for a free name ends at the first list that can't be read: every name would be refused.
#[test]
fn a_search_for_a_free_name_stops_when_the_lists_cant_be_read() {
    let s = store("name-search", &["boss"]);
    let path = s.meta().join("commenting.json");
    std::fs::write(&path, "{").unwrap();
    let before = crate::store::parses_of(&path);
    assert!(auth::add_linked(&s, "eve", "Eve", "iss", "1", false).is_err());
    let n = crate::store::parses_of(&path) - before;
    assert!((1..=8).contains(&n), "read {n} times");
}
