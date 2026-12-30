//! Card 695: the one-time code for an owner who can't sign in, through the route the sign-in page
//! uses. (The program itself is in tests/way_in.rs, single sign-on in oidc_tests.rs.)

use std::path::PathBuf;

use serde_json::{Value, json};

use super::*;
use crate::tests::{Got, app, cookie_of, owned, owned_as, post, send};
use crate::{Shared, auth, store};

const NEW: &str = "s695-a-new-password";

fn users_file(app: &Shared) -> PathBuf {
    app.store.meta().join("users.json")
}

fn read(file: &PathBuf) -> Value {
    serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
}

/// Changes a JSON file by hand.
fn change(file: &PathBuf, f: impl FnOnce(&mut Value)) {
    let mut v = read(file);
    f(&mut v);
    std::fs::write(file, v.to_string()).unwrap();
}

/// The code as the command prints it.
fn printed(app: &Shared, who: Option<&str>) -> String {
    let said = command(&app.store, who).unwrap();
    said.lines().next().unwrap().rsplit(' ').next().unwrap().to_string()
}

async fn enter(app: &Shared, ip: &str, code: &str) -> Got {
    post(app, ip, "/api/way-in", "", json!({"code": code, "password": NEW})).await
}

async fn login(app: &Shared, ip: &str, who: &str, password: &str) -> Got {
    post(app, ip, "/api/login", "", json!({"username": who, "password": password})).await
}

async fn signed_in(app: &Shared, ip: &str, cookie: &str) -> Value {
    send(app, ip, "GET", "/api/info", cookie, &[], vec![]).await.json["signed_in"].clone()
}

/// What an answer says, without the time it was made.
fn answer(g: &Got) -> (u16, String, Option<String>) {
    (g.status, String::from_utf8(g.bytes.clone()).unwrap(), g.headers.get("set-cookie").map(|v| v.to_str().unwrap().to_string()))
}

#[tokio::test]
async fn a_code_lets_the_owner_in_once() {
    let name = crate::tests::fresh_user("s695a");
    let (app, ip, before) = owned_as(&name).await;
    // Two-step sign-in is on, its phone lost.
    change(&users_file(&app), |v| {
        let u = v["users"][0].as_object_mut().unwrap();
        u.insert("totp".into(), json!("JBSWY3DPEHPK3PXP"));
        u.insert("totp_on".into(), json!(true));
        u.insert("backup".into(), json!(["x"]));
    });
    let accounts = std::fs::read(users_file(&app)).unwrap();
    let code = printed(&app, None);
    assert_eq!(code.len(), 19, "four groups of four: {code}");
    assert_eq!(std::fs::read(users_file(&app)).unwrap(), accounts, "the command leaves the accounts alone");
    let kept = std::fs::read_to_string(path(&app.store)).unwrap();
    assert!(!kept.contains(&devices::clean_code(&code)) && !kept.contains(&code), "only its hash is kept");

    // Too short a password: said, and the code is still good.
    let short = post(&app, &ip, "/api/way-in", "", json!({"code": code, "password": "short"})).await;
    assert_eq!(short.status, 400, "{:?}", short.json);

    // Typed in small letters, with spaces.
    let typed = format!(" {} ", code.to_lowercase().replace('-', " "));
    let got = enter(&app, &ip, &typed).await;
    assert_eq!(got.status, 200, "{:?}", got.json);
    assert_eq!((&got.json["user"]["username"], &got.json["link"], &got.json["note"]), (&json!(name), &Value::Null, &Value::Null));
    assert_eq!(signed_in(&app, &ip, &cookie_of(&got)).await, true);
    assert_eq!(signed_in(&app, &ip, &before).await, false, "every earlier sign-in has ended");
    assert_eq!(login(&app, &ip, &name, "bosspassword").await.status, 401, "the old password is gone");
    let again = login(&app, &ip, &name, NEW).await;
    assert_eq!((again.status, &again.json["ok"]), (200, &json!(true)), "no two-step code asked: {:?}", again.json);
    let u = read(&users_file(&app))["users"][0].clone();
    for k in ["totp", "totp_on", "backup"] {
        assert!(u.get(k).is_none(), "{k} is gone");
    }

    let second = enter(&app, &ip, &code).await;
    assert_eq!((second.status, &second.json["error"]), (401, &json!(WRONG)), "a code works once");
    let log = std::fs::read_to_string(app.store.meta().join("log.txt")).unwrap();
    assert!(log.contains("one-time code"), "the owner can see it happened: {log}");
    assert!(!log.contains(&code) && !log.contains(&devices::clean_code(&code)), "no code in the log");
}

#[tokio::test]
async fn wrong_expired_and_none_get_the_same_answer() {
    let (app, ip, boss) = owned().await;
    let info = async |cookie: &str| send(&app, &ip, "GET", "/api/info", cookie, &[], vec![]).await.bytes;
    let (quiet_out, quiet_in) = (info("").await, info(&boss).await);
    let none = enter(&app, &ip, "ABCD-EFGH-JKLM-NPQR").await;
    assert_eq!(none.status, 401);
    assert_eq!(enter(&app, &ip, "").await.status, 401, "nothing typed, no code made");

    let code = printed(&app, None);
    assert!(info("").await == quiet_out && info(&boss).await == quiet_in, "nothing says that a code waits");
    let last = if code.ends_with('B') { "C" } else { "B" };
    let near = format!("{}{last}", &code[..code.len() - 1]);
    assert_eq!(answer(&enter(&app, &ip, &near).await), answer(&none), "wrong");
    let file = path(&app.store);
    let until = read(&file)["until"].as_f64().unwrap();
    assert!((store::now() - until + GOOD_FOR).abs() < 120.0, "15 minutes from now");
    // Run out; and more time left than a code ever has (the clock was set back).
    for (why, left) in [("run out", -1.0), ("clock set back", 3.0 * GOOD_FOR)] {
        change(&file, |v| v["until"] = json!(store::now() + left));
        assert_eq!(answer(&enter(&app, &ip, &code).await), answer(&none), "{why}");
    }
    // Damaged.
    let whole = read(&file);
    std::fs::write(&file, "{").unwrap();
    assert_eq!(answer(&enter(&app, &ip, &code).await), answer(&none), "damaged");
    std::fs::write(&file, whole.to_string()).unwrap();
    change(&file, |v| v["until"] = json!(until));
    assert_eq!(login(&app, &ip, "boss", "bosspassword").await.status, 200, "nothing changed so far");
    // A new code takes the place of the earlier one.
    let newer = printed(&app, Some(" Boss "));
    assert_eq!(answer(&enter(&app, &ip, &code).await), answer(&none), "replaced");
    assert_eq!(enter(&app, &ip, &newer).await.status, 200, "positive control");
}

#[tokio::test]
async fn tries_are_limited_per_address() {
    let (app, ip, _) = owned().await;
    let code = printed(&app, None);
    let short = json!({"code": "x", "password": "x"});
    let mut tries = 0;
    while post(&app, &ip, "/api/way-in", "", short.clone()).await.status != 429 {
        tries += 1;
        assert!(tries < 60, "no limit");
    }
    assert!(tries >= 10, "a few mistakes are fine: {tries}");
    let other = crate::accounts_handover_tests::fresh_ip();
    assert_eq!(enter(&app, &other, &code).await.status, 200, "another address has its own tries");
}

#[tokio::test]
async fn a_code_is_for_an_owner_only() {
    let (app, ip, boss) = owned().await;
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "s695cann", "name": "Ann", "password": "annpassword"})).await.status, 200);
    let refused = command(&app.store, Some("s695cann")).unwrap_err();
    assert!(refused.contains("not an owner") && refused.contains("boss"), "{refused}");
    assert!(!path(&app.store).exists(), "refused: no code is made");

    // The file made out to somebody who isn't an owner, or to an account that has gone since.
    let code = printed(&app, None);
    let kept = read(&path(&app.store));
    let ann = auth::account_id(&app.store, "s695cann");
    for (user, id) in [("s695cann", ann.as_str()), ("boss", "another-id"), ("nobody", "x")] {
        change(&path(&app.store), |v| {
            v["user"] = json!(user);
            v["id"] = json!(id);
        });
        assert_eq!(enter(&app, &ip, &code).await.status, 401, "{user} {id}");
    }
    std::fs::write(path(&app.store), kept.to_string()).unwrap();
    // No longer an owner when the code is typed.
    change(&users_file(&app), |v| v["users"][0]["owner"] = json!(false));
    assert_eq!(enter(&app, &ip, &code).await.status, 401);
    assert!(command(&app.store, None).unwrap_err().contains("No account"));

    // Two owners: it asks which.
    change(&users_file(&app), |v| {
        for u in v["users"].as_array_mut().unwrap() {
            u["owner"] = json!(true);
        }
    });
    let which = command(&app.store, None).unwrap_err();
    assert!(which.contains("boss") && which.contains("s695cann"), "{which}");
    let hers = printed(&app, Some("s695cann"));
    assert_eq!(enter(&app, &ip, &hers).await.json["user"]["username"], "s695cann");
    assert_eq!(login(&app, &ip, "boss", "bosspassword").await.status, 200, "the other owner keeps theirs");
}

/// The new password stays, whatever else was asked at that moment.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_new_password_stays() {
    for own_change in [false, true] {
        let (app, ip, boss) = owned().await;
        let code = printed(&app, None);
        let hash = auth::hash_new(NEW).unwrap();
        let turns = crate::ARGON_AT_ONCE.acquire_many(4).await.unwrap();
        let (a, i) = (app.clone(), ip.clone());
        let request = tokio::spawn(async move {
            if own_change {
                post(&a, &i, "/api/me", &boss, json!({"current_password": "bosspassword", "password": "s695-a-third-one"})).await
            } else {
                login(&a, &i, "boss", "bosspassword").await
            }
        });
        tokio::time::sleep(std::time::Duration::from_millis(700)).await;
        super::enter(&app.store, &code, hash.clone()).unwrap();
        drop(turns);
        let got = request.await.unwrap();
        assert_eq!(got.status, if own_change { 400 } else { 401 }, "own change {own_change}: {:?}", got.json);
        assert_eq!(auth::password_now(&app.store, "boss").unwrap(), Some(hash), "own change {own_change}: the new password stays");
    }
}

/// The password is saved, and then the list of sign-ins can't be read or written: the answer says
/// what didn't happen.
#[tokio::test]
async fn sign_ins_that_could_not_be_ended_are_told() {
    let (app, ip, before) = owned().await;
    let code = printed(&app, None);
    let sessions = app.store.meta().join("sessions.json");
    let whole = std::fs::read(&sessions).unwrap();
    // A folder in its place, as root may read and write any file.
    std::fs::remove_file(&sessions).unwrap();
    std::fs::create_dir(&sessions).unwrap();
    let got = enter(&app, &ip, &code).await;
    std::fs::remove_dir(&sessions).unwrap();
    std::fs::write(&sessions, whole).unwrap();
    let said = got.json["error"].as_str().unwrap_or_default();
    assert_eq!(got.status, 500, "{:?}", got.json);
    assert!(said.contains("Your new password is saved") && said.contains("your other devices may not all be signed out"), "{said}");
    assert_eq!(signed_in(&app, &ip, &before).await, true, "it is true: they are still signed in");
    assert_eq!(login(&app, &ip, "boss", NEW).await.status, 200, "and the new password works");
}

/// The code's file can't be read (it belongs to another user, say): the page's answer is the usual
/// one, and the server's log says why, once.
#[tokio::test]
async fn a_code_the_server_cannot_read_is_in_the_log_once() {
    let (app, ip, _) = owned().await;
    let none = enter(&app, &ip, "ABCD-EFGH-JKLM-NPQR").await;
    let told = || std::fs::read_to_string(app.store.meta().join("log.txt")).unwrap_or_default().matches("way-in.json can't be read").count();
    assert_eq!(told(), 0, "no code was made: nothing to tell");
    let code = printed(&app, None);
    std::fs::remove_file(path(&app.store)).unwrap();
    std::fs::create_dir(path(&app.store)).unwrap();
    for _ in 0..3 {
        assert_eq!(answer(&enter(&app, &ip, &code).await), answer(&none));
    }
    assert_eq!(told(), 1);
    let log = std::fs::read_to_string(app.store.meta().join("log.txt")).unwrap();
    assert!(!log.contains(&code) && !log.contains(&devices::clean_code(&code)), "no code in the log");
}

#[tokio::test]
async fn accounts_that_cannot_be_read_change_nothing_and_keep_the_code() {
    let (app, ip, _) = owned().await;
    let code = printed(&app, None);
    let whole = std::fs::read(users_file(&app)).unwrap();
    std::fs::write(users_file(&app), "{").unwrap();
    assert!(command(&app.store, None).unwrap_err().contains("damaged"));
    // Can't be read at all: a folder in its place, as root may read any file.
    std::fs::remove_file(users_file(&app)).unwrap();
    std::fs::create_dir(users_file(&app)).unwrap();
    assert!(command(&app.store, None).unwrap_err().contains("Can't read"));
    assert_eq!(enter(&app, &ip, &code).await.status, 503, "not the code's fault");
    std::fs::remove_dir(users_file(&app)).unwrap();
    std::fs::write(users_file(&app), whole).unwrap();
    assert_eq!(enter(&app, &ip, &code).await.status, 200, "the same code, once the accounts can be read");
}

#[tokio::test]
async fn the_command_says_what_is_wrong() {
    let off = app(false);
    assert!(command(&off.store, None).unwrap_err().contains("Sign-in is off"));
    let empty = app(true);
    let said = command(&empty.store, None).unwrap_err();
    assert!(said.contains("no accounts") && said.contains(&empty.store.root.display().to_string()), "where it looked: {said}");

    // Its file can't be put there: said, with nothing left behind.
    let (app, ip, _) = owned().await;
    std::fs::create_dir_all(path(&app.store).join("in the way")).unwrap();
    let said = command(&app.store, None).unwrap_err();
    assert!(said.contains("couldn't be saved") && said.contains("Nothing was changed"), "{said}");
    let left =
        || std::fs::read_dir(app.store.meta()).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().ends_with(".tmp")).count();
    assert_eq!(left(), 0);
    std::fs::remove_dir_all(path(&app.store)).unwrap();

    // SAFETY: geteuid only reads this process's user id.
    let root = unsafe { libc::geteuid() } == 0;
    let meta = app.store.meta();
    if root {
        // Made by root for a server that isn't: the server's user gets the file.
        std::os::unix::fs::chown(&meta, Some(1234), Some(1235)).unwrap();
        printed(&app, None);
        let f = std::fs::metadata(path(&app.store)).unwrap();
        assert_eq!((f.uid(), f.gid(), f.mode() & 0o777), (1234, 1235, 0o600));
    } else {
        // Root may write anywhere, so a read-only folder shows here only.
        use std::os::unix::fs::PermissionsExt as _;
        let mode = |m| std::fs::set_permissions(&meta, std::fs::Permissions::from_mode(m)).unwrap();
        let code = printed(&app, None);
        assert_eq!(std::fs::metadata(path(&app.store)).unwrap().mode() & 0o777, 0o600);
        mode(0o555);
        let (made, used) = (command(&app.store, None), enter(&app, &ip, &code).await);
        mode(0o755);
        assert!(made.unwrap_err().contains("couldn't be saved"));
        assert_eq!(used.status, 500, "a code that can't be used up isn't taken: {:?}", used.json);
        assert_eq!(login(&app, &ip, "boss", "bosspassword").await.status, 200, "nothing changed");
    }
}
