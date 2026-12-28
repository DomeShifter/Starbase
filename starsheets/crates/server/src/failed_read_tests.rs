//! Card 514: a read of a records file that fails for a moment (the share away) while somebody
//! changes something never lets the new list go over the old one. Through the real router: the
//! n-th read of the file in the request fails, for EVERY n the request has, so it does not matter
//! which read a route builds its change from.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

use super::*;
use crate::tests::{Got, cookie_of, owned, post, send};

const SAID: &str = "Starbase couldn't read its records a moment ago, so this wasn't saved. Try again.";

fn on_disk(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

/// What `before` holds that `after` no longer does.
fn lost(before: &Value, after: &Value, at: &str, out: &mut Vec<String>) {
    match (before, after) {
        (Value::Object(b), Value::Object(a)) => {
            for (k, v) in b {
                match a.get(k) {
                    Some(now) => lost(v, now, &format!("{at}/{k}"), out),
                    None => out.push(format!("{at}/{k}")),
                }
            }
        }
        (Value::Array(b), Value::Array(a)) => out.extend(b.iter().filter(|v| !a.contains(v)).map(|v| format!("{at}: {v}"))),
        _ if before == after => {}
        _ => out.push(format!("{at}: {before} -> {after}")),
    }
}

/// Runs `act(n)` with the n-th read of `path` failing once, for n = 0, 1, ... until a request
/// has no n-th read. Nothing that was in the file may go; a "done" answer means it is done; after
/// a refusal the next try works. Returns the refusals that gave the plain sentence.
async fn each_read_fails_once(path: PathBuf, act: impl AsyncFn(usize) -> Got, done: impl Fn(usize, &Value) -> bool) -> usize {
    let mut said = 0;
    for n in 0..60 {
        let before = on_disk(&path);
        assert!(!done(n, &before), "set-up: {n} is new");
        crate::store::fail_read_anywhere(&path, n);
        let got = act(n).await;
        let fired = crate::store::end_fail_anywhere(&path);
        let after = on_disk(&path);
        let mut gone = Vec::new();
        lost(&before, &after, "", &mut gone);
        assert!(gone.is_empty(), "read {n} failed ({}: {}): lost {} entries: {gone:?}", got.status, got.json, gone.len());
        if got.status < 300 {
            assert!(done(n, &after), "read {n} failed: answered {} but it was not saved: {}", got.status, got.json);
        } else {
            assert!(fired, "no read failed, yet {}: {}", got.status, got.json);
            said += usize::from(got.json.to_string().contains(SAID));
            if !done(n, &after) {
                let again = act(n).await;
                assert!(again.status < 300 && done(n, &on_disk(&path)), "read {n}: the next try works: {} {}", again.status, again.json);
            }
        }
        if !fired {
            assert!(n > 0, "the request never reads {}", path.display());
            return said;
        }
    }
    panic!("more than 60 reads");
}

/// The server with ann and bea, and `n` files of the owner: (app, address, owner, file ids).
async fn with_files(n: usize) -> (Shared, String, String, Vec<String>) {
    let (app, ip, boss) = owned().await;
    for who in ["ann", "bea"] {
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": who, "name": who, "password": "longpassword"})).await.status, 200);
    }
    let mut ids = Vec::new();
    for i in 0..n {
        let r = send(&app, &ip, "POST", &format!("/api/files?name=F{i}.csv&as_is=1&folder=boss"), &boss, &[], b"a\n".to_vec()).await;
        ids.push(r.json["id"].as_str().unwrap_or_else(|| panic!("upload {i}: {}", r.json)).to_string());
    }
    (app, ip, boss, ids)
}

async fn share(app: &Shared, ip: &str, by: &str, id: &str, body: Value) -> Got {
    post(app, ip, &format!("/api/files/{id}/sharing"), by, body).await
}

#[tokio::test]
async fn a_failed_read_while_sharing_keeps_every_other_share() {
    let (app, ip, boss, ids) = with_files(77).await;
    let (shared, new) = ids.split_at(17);
    for id in shared {
        assert_eq!(share(&app, &ip, &boss, id, json!({"people": {"ann": "view"}})).await.status, 200);
    }
    // The second drawer: the old guard let one of two go.
    assert!(send(&app, &ip, "POST", "/api/folders?path=boss&name=Team", &boss, &[], vec![]).await.status < 300);
    assert_eq!(post(&app, &ip, "/api/folders/sharing?path=boss%2FTeam", &boss, json!({"people": {"ann": "view"}})).await.status, 200);
    let path = app.store.meta().join("sharing.json");
    assert_eq!(on_disk(&path)["files"].as_object().unwrap().len(), 17, "set-up");
    let said = each_read_fails_once(
        path.clone(),
        async |n| share(&app, &ip, &boss, &new[n], json!({"people": {"bea": "view"}})).await,
        |n, all| all["files"][&new[n]]["people"][0]["username"] == "bea",
    )
    .await;
    assert!(said > 0, "the person is told it wasn't saved");
    // Taking a share away: nobody else loses theirs, and the person is still on it or off it as said.
    for n in 0..60 {
        crate::store::fail_read_anywhere(&path, n);
        let id = &shared[n % 17];
        let got = share(&app, &ip, &boss, id, json!({"people": {"ann": "remove"}})).await;
        let fired = crate::store::end_fail_anywhere(&path);
        let all = on_disk(&path);
        let on = all["files"].get(id).is_some();
        assert_eq!(on, got.status >= 300, "read {n}: {} {}", got.status, got.json);
        assert!(shared.iter().filter(|s| *s != id).all(|s| all["files"].get(s).is_some()) && all["folders"].as_object().unwrap().len() == 1);
        assert_eq!(share(&app, &ip, &boss, id, json!({"people": {"ann": "view"}})).await.status, 200, "put back");
        if !fired {
            return;
        }
    }
}

#[tokio::test]
async fn a_failed_read_while_making_an_account_keeps_every_account() {
    let (app, ip, boss, _) = with_files(0).await;
    assert_eq!(post(&app, &ip, "/api/signup/settings", &boss, json!({"on": true, "code": "letmein"})).await.status, 200);
    let has = |n: usize, all: &Value| all["users"].as_array().unwrap().iter().any(|u| u["username"] == format!("p{n}"));
    let said = each_read_fails_once(
        app.store.meta().join("users.json"),
        async |n| post(&app, &ip, "/api/users", &boss, json!({"username": format!("p{n}"), "name": "P", "password": "longpassword"})).await,
        has,
    )
    .await;
    assert!(said > 0, "the person is told it wasn't saved");
    assert_eq!(auth::users(&app.store).iter().filter(|u| u.owner).count(), 1, "nobody became an owner");
}

#[tokio::test]
async fn a_failed_read_while_signing_in_keeps_every_other_sign_in() {
    let (app, ip, boss, _) = with_files(0).await;
    let path = app.store.meta().join("sessions.json");
    let count = |all: &Value| all.as_object().unwrap().len();
    let start = count(&on_disk(&path));
    // Each try adds one sign-in, so the n-th is there once there are n more.
    let said = each_read_fails_once(
        path.clone(),
        async |_| post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "longpassword"})).await,
        |n, all| count(all) > start + n,
    )
    .await;
    assert!(said > 0, "the person is told it wasn't saved");
    assert_eq!(send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await.status, 200, "the owner is still signed in");
    // The first read only looks who is asking: that it fails does not stop the new sign-in.
    crate::store::fail_read_anywhere(&path, 0);
    let got = post(&app, &ip, "/api/login", &boss, json!({"username": "ann", "password": "longpassword"})).await;
    assert!(crate::store::end_fail_anywhere(&path), "set-up: that read came");
    assert_eq!(got.status, 200, "{}", got.json);
}

#[tokio::test]
async fn a_failed_read_while_making_a_public_link_keeps_every_other_link() {
    let (app, ip, boss, ids) = with_files(65).await;
    let on = json!({"public": {"on": true}});
    for id in &ids[..5] {
        assert_eq!(share(&app, &ip, &boss, id, on.clone()).await.status, 200);
    }
    let said = each_read_fails_once(
        app.store.meta().join("publiclinks.json"),
        async |n| share(&app, &ip, &boss, &ids[5 + n], on.clone()).await,
        |n, all| all.as_object().unwrap().values().any(|v| v["file"] == ids[5 + n]),
    )
    .await;
    assert!(said > 0, "the person is told it wasn't saved");
}

#[tokio::test]
async fn a_failed_read_while_binning_keeps_every_other_bin_record() {
    let (app, ip, boss, ids) = with_files(65).await;
    for id in &ids[..5] {
        assert!(send(&app, &ip, "DELETE", &format!("/api/files/{id}"), &boss, &[], vec![]).await.status < 300);
    }
    each_read_fails_once(
        app.store.meta().join("bin.json"),
        async |n| send(&app, &ip, "DELETE", &format!("/api/files/{}", ids[5 + n]), &boss, &[], vec![]).await,
        |n, all| all.as_object().unwrap().values().any(|v| v["files"][""] == ids[5 + n]),
    )
    .await;
}

/// A new password signs out everywhere: when the sign-ins can't be read, nothing is changed and
/// the person is told, never "done" with the other sign-ins still open.
#[tokio::test]
async fn a_failed_read_while_setting_a_password_never_leaves_old_sign_ins_open_unsaid() {
    let (app, ip, boss, _) = with_files(0).await;
    let path = app.store.meta().join("sessions.json");
    let anns = |all: &Value| all.as_object().unwrap().values().filter(|s| s["user"] == "ann").count();
    let mut told = 0;
    for n in 0..60 {
        let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "longpassword"})).await);
        assert!(!ann.is_empty() && anns(&on_disk(&path)) > 0, "set-up: ann is signed in");
        crate::store::fail_read_anywhere(&path, n);
        let got = post(&app, &ip, "/api/users/password", &boss, json!({"username": "ann", "password": "longpassword"})).await;
        let fired = crate::store::end_fail_anywhere(&path);
        if got.status < 300 {
            assert_eq!(anns(&on_disk(&path)), 0, "read {n} failed: said done with ann still signed in");
        } else {
            assert!(fired, "{}: {}", got.status, got.json);
            told += 1;
        }
        if !fired {
            assert!(told > 0);
            return;
        }
    }
}

fn store() -> crate::store::Store {
    let s = crate::store::Store { root: crate::testapp::temp_folder("starsheets-failed-read"), keep: 3, spaces: true };
    std::fs::create_dir_all(s.meta()).unwrap();
    s
}

fn add(s: &crate::store::Store, path: &Path, key: &str) -> std::io::Result<()> {
    let mut all = s.load_json(path);
    all.insert(key.into(), json!(1));
    s.save_json(path, &Value::Object(all))
}

/// The rule itself, for a request and for background work.
#[test]
fn after_a_failed_read_that_request_writes_nothing_over_the_file() {
    use crate::lockstat::as_request;
    let s = store();
    let path = s.meta().join("things.json");
    // First use: a missing file is really empty.
    as_request(|| add(&s, &path, "a")).unwrap();
    as_request(|| add(&s, &path, "b")).unwrap();
    let both = std::fs::read(&path).unwrap();
    let fail = || crate::store::fail_next_read(&path);

    as_request(|| {
        fail();
        let was = Value::Object(s.load_json(&path));
        assert_eq!(s.load_json(&path).len(), 2, "a later good read of the same request");
        let e = s.save_json(&path, &was).unwrap_err();
        assert_eq!(e.to_string(), SAID);
        assert!(s.save_json(&path, &was).is_err(), "nor a second write from the same request");
    });
    assert_eq!(std::fs::read(&path).unwrap(), both);
    // Somebody who only looks never holds up another person's write.
    as_request(|| {
        fail();
        assert!(s.load_json(&path).is_empty());
    });
    as_request(|| add(&s, &path, "c")).unwrap();

    // Background work (no request): refused as long as the store lock is held, then it works.
    {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        fail();
        assert!(add(&s, &path, "d").is_err());
        assert!(s.save_json(&path, &json!({"d": 1})).is_err(), "the same map written again");
    }
    add(&s, &path, "d").unwrap();
    // Without the lock: refused once, never for ever.
    fail();
    assert!(add(&s, &path, "e").is_err());
    add(&s, &path, "e").unwrap();
    assert_eq!(s.load_json(&path).keys().collect::<Vec<_>>(), ["a", "b", "c", "d", "e"]);
}

/// The accounts are read from a kept copy first and from the file again by the save: when only the
/// first of the two fails, the save has an empty list in hand and a good file in front of it.
#[test]
fn a_failed_read_of_the_kept_accounts_is_never_saved_back() {
    use crate::lockstat::as_request;
    let s = store();
    let ann = json!({"username": "ann", "owner": true}).as_object().cloned().unwrap();
    as_request(|| auth::save(&s, std::slice::from_ref(&ann))).unwrap();
    let add_bea = || {
        let mut all = auth::load(&s);
        all.push(json!({"username": "bea"}).as_object().cloned().unwrap());
        auth::save(&s, &all)
    };
    crate::store::fail_next_read(&s.meta().join("users.json"));
    assert_eq!(as_request(add_bea).unwrap_err().to_string(), SAID);
    assert_eq!(auth::load(&s), [ann], "ann is still there");
    as_request(add_bea).unwrap();
    assert_eq!(auth::load(&s).len(), 2);
}

/// A route that hands the store's error on answers "try again" (503), without file names.
#[test]
fn the_answer_is_the_plain_sentence() {
    let bad: crate::store::Bad = crate::store::failed_reads::not_saved().into();
    assert_eq!((bad.code, bad.msg.as_str()), (503, SAID));
}

/// Files with a journal beside them: a line is still added, and a file refused as damaged stays
/// as it is until it is mended.
#[test]
fn a_failed_read_leaves_journaled_and_damaged_files_as_they_were() {
    use crate::lockstat::as_request;
    let s = store();
    let path = s.meta().join("things.json");
    as_request(|| add(&s, &path, "a")).unwrap();
    s.append_json(&path, "b", &json!(1)).unwrap();
    as_request(|| {
        crate::store::fail_next_read(&path);
        assert!(s.load_json(&path).is_empty());
        s.append_json(&path, "c", &json!(1)).unwrap();
    });
    as_request(|| add(&s, &path, "d")).unwrap();
    assert_eq!(s.load_json(&path).len(), 4);
    let good = std::fs::read(&path).unwrap();
    s.append_json(&path, "e", &json!(1)).unwrap();
    std::fs::write(&path, b"").unwrap();
    for _ in 0..2 {
        assert!(as_request(|| add(&s, &path, "x")).is_err(), "damaged: refused every time");
    }
    std::fs::write(&path, good).unwrap();
    as_request(|| add(&s, &path, "f")).unwrap();
    assert_eq!(s.load_json(&path).len(), 6);
}

/// Card 690: nor is a version deleted by it: without the names the file as it came from outside, and any a
/// person named, would be an ordinary old version of the same day as the next one.
#[test]
fn a_failed_read_deletes_no_named_version() {
    use crate::lockstat::as_request;
    let s = store();
    let file = s.root.join("A.csv");
    let folder = s.meta().join("versions").join("f1");
    let held = || {
        let mut all: Vec<Vec<u8>> = std::fs::read_dir(&folder)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "csv"))
            .map(|e| std::fs::read(e.path()).unwrap())
            .collect();
        all.sort();
        all
    };
    for text in [b"came\n", b"mine\n"] {
        std::fs::write(&file, text).unwrap();
        s.keep_version("f1", &file).unwrap();
        s.note_wrote("f1", &file, b"last\n");
    }
    std::fs::write(&file, b"last\n").unwrap();
    // Both of one day, more than a week ago.
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(9 * 86_400);
    for e in std::fs::read_dir(&folder).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "csv")) {
        std::fs::File::options().write(true).open(e.path()).unwrap().set_modified(then).unwrap();
    }
    assert_eq!(held(), [b"came\n", b"mine\n"]);
    crate::store::fail_next_read(&folder.join("versions.json"));
    assert!(as_request(|| s.keep_version("f1", &file)).is_err());
    assert_eq!(held(), [b"came\n", b"mine\n"], "the names could not be read, so nothing was cleared away");
    as_request(|| s.keep_version("f1", &file)).unwrap();
    assert!(held().contains(&b"came\n".to_vec()));
}

/// The version list and the albums go through the same place.
#[test]
fn a_failed_read_keeps_version_names() {
    use crate::lockstat::as_request;
    let s = store();
    let file = s.root.join("A.csv");
    std::fs::write(&file, b"1\n").unwrap();
    s.keep_version("f1", &file).unwrap();
    let meta = s.meta().join("versions").join("f1").join("versions.json");
    let mut m = s.load_json(&meta);
    let first = m.keys().find(|k| k.ends_with(".csv")).cloned().unwrap();
    m[&first]["name"] = json!("Mine");
    s.save_json(&meta, &Value::Object(m)).unwrap();
    std::fs::write(&file, b"2\n").unwrap();
    crate::store::fail_next_read(&meta);
    assert!(as_request(|| s.keep_version("f1", &file)).is_err());
    assert_eq!(on_disk(&meta)[&first]["name"], "Mine");
    as_request(|| s.keep_version("f1", &file)).unwrap();
    assert_eq!(on_disk(&meta)[&first]["name"], "Mine");
}
