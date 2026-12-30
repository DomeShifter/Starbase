//! Card 518: signing in while the server's storage is away for a moment. "Nobody can tell now" is an
//! answer of its own (503): never "wrong", never counted as a try, and nobody is signed out for it.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::tests::{Got, address, app, cookie_of, fresh_user, owned_as, post, send};
use crate::{Shared, auth, store, twostep};

const PASSWORD: &str = "s518s-a-password";

/// How often a request is asked with a read that fails: more than the wrong tries a name may have.
const MORE_THAN_THE_TRIES: usize = 13;

fn users_file(app: &Shared) -> PathBuf {
    app.store.meta().join("users.json")
}

fn sessions_file(app: &Shared) -> PathBuf {
    app.store.meta().join("sessions.json")
}

/// Every look at `path` reads the disk, as when the storage goes away between two looks.
fn unkept(path: PathBuf) -> PathBuf {
    store::UNKEPT.lock().unwrap().insert(path.clone());
    path
}

struct Person {
    app: Shared,
    name: String,
    cookie: String,
    secret: String,
    /// The 30-second step the test began in; every code is made from it.
    base: u64,
    backup: Vec<String>,
}

impl Person {
    fn code(&self, ahead: u64) -> String {
        format!("{:06}", twostep::code_at(&twostep::unbase32(&self.secret), self.base + ahead))
    }

    /// Signs in from an address of its own, so only the tries of the name count.
    async fn sign_in(&self, code: &str) -> Got {
        login(&self.app, &self.name, PASSWORD, code).await
    }

    fn users(&self) -> Value {
        Value::Object(self.app.store.load_json(&users_file(&self.app)))
    }
}

async fn login(app: &Shared, name: &str, password: &str, code: &str) -> Got {
    post(app, &address(), "/api/login", "", json!({"username": name, "password": password, "code": code})).await
}

/// An owner with a name of their own, without two-step sign-in.
async fn plain() -> Person {
    let name = fresh_user("s518s");
    let (app, _, cookie) = owned_as(&name).await;
    auth::update_hashed(&app.store, &name, None, None, Some(auth::hash_new(PASSWORD).unwrap())).unwrap();
    Person { app, name, cookie, secret: String::new(), base: (store::now() / 30.0) as u64, backup: vec![] }
}

/// The same with two-step sign-in on.
async fn two_step() -> Person {
    let mut p = plain().await;
    let start = post(&p.app, &address(), "/api/me/2fa/start", &p.cookie, json!({})).await;
    p.secret = start.json["secret"].as_str().expect("a secret").to_string();
    let on = post(&p.app, &address(), "/api/me/2fa/on", &p.cookie, json!({"code": p.code(0)})).await;
    assert_eq!(on.status, 200, "{:?}", on.json);
    p.backup = on.json["backup_codes"].as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_string()).collect();
    p
}

/// An answer that says nobody can tell, and signs nobody in or out.
fn assert_unsure(g: &Got, what: &str) {
    assert_eq!(g.status, 503, "{what}: {:?}", g.json);
    assert!(g.headers.get("set-cookie").is_none(), "{what}: no session given or ended");
    assert!(!g.json["error"].as_str().unwrap_or_default().contains("isn't right"), "{what}: {:?}", g.json);
}

/// The answers of `ask` with each read of `path` failing in turn; the last had no failed read.
async fn answers<F: Future<Output = Got>>(path: &std::path::Path, ask: impl Fn() -> F) -> Vec<Got> {
    let mut got = Vec::new();
    for n in 0..40 {
        store::fail_read_anywhere(path, n);
        got.push(ask().await);
        if !store::end_fail_anywhere(path) {
            return got;
        }
    }
    panic!("the reads never ended");
}

#[tokio::test]
async fn each_failed_read_of_a_sign_in_is_unsure() {
    let p = two_step().await;
    let users = unkept(users_file(&p.app));
    // The password only: the code is asked for, or nobody can tell.
    let got = answers(&users, || p.sign_in("")).await;
    let (last, failed) = got.split_last().unwrap();
    assert!(!failed.is_empty());
    for (n, g) in failed.iter().enumerate() {
        assert_unsure(g, &format!("no code, read {n}"));
    }
    assert_eq!((last.status, last.json["two_step"].as_bool()), (401, Some(true)), "{:?}", last.json);
    // With a right code: signed in or nobody can tell, and then the same code still works.
    for code in [p.code(1), p.backup[0].clone()] {
        let before = p.users();
        for n in 0.. {
            p.app.store.save_json(&users, &before).unwrap();
            store::fail_read_anywhere(&users, n);
            let g = p.sign_in(&code).await;
            if !store::end_fail_anywhere(&users) {
                assert!(n >= 3, "{n} reads");
                assert_eq!(g.status, 200, "no failed read: {:?}", g.json);
                break;
            }
            assert_unsure(&g, &format!("a right code, read {n}"));
            assert_eq!(p.sign_in(&code).await.status, 200, "read {n}: the code was not used up");
        }
    }
}

#[tokio::test]
async fn a_lasting_fault_answers_every_name_the_same_and_counts_no_try() {
    let p = two_step().await;
    let users = unkept(users_file(&p.app));
    let nobody = fresh_user("s518snobody");
    let used = p.backup[0].clone();
    assert_eq!(p.sign_in(&used).await.status, 200);
    store::fail_read_anywhere(&users, usize::MAX);
    let right = p.sign_in(&p.code(1)).await;
    assert_unsure(&right, "a right password and code");
    assert!(right.json["error"].as_str().unwrap().contains("Try again"), "{:?}", right.json);
    for _ in 0..MORE_THAN_THE_TRIES {
        for g in [
            p.sign_in("").await,
            p.sign_in(&used).await,
            login(&p.app, &p.name, "not the password", "").await,
            login(&p.app, &nobody, PASSWORD, "").await,
        ] {
            assert_eq!((g.status, &g.bytes, &g.headers), (503, &right.bytes, &right.headers), "the same answer for all");
        }
    }
    store::end_fail_anywhere(&users);
    // No try was counted: wrong is wrong again, and right is right.
    assert_eq!(p.sign_in(&used).await.status, 401, "a used backup code");
    assert_eq!(login(&p.app, &nobody, PASSWORD, "").await.status, 401);
    assert_eq!(p.sign_in(&p.code(1)).await.status, 200);
    let mine = send(&p.app, &address(), "GET", "/api/info", &p.cookie, &[], vec![]).await;
    assert_eq!(mine.json["signed_in"], true, "nobody was signed out");
}

/// The code can be checked, but the sign-in could not be kept: the code stays good.
#[tokio::test]
async fn a_code_is_not_used_up_when_no_sign_in_can_follow() {
    let p = two_step().await;
    let sessions = unkept(sessions_file(&p.app));
    for _ in 0..MORE_THAN_THE_TRIES {
        store::fail_read_anywhere(&sessions, usize::MAX);
        assert_unsure(&p.sign_in(&p.code(1)).await, "a code");
        assert_unsure(&p.sign_in(&p.backup[0]).await, "a backup code");
        store::end_fail_anywhere(&sessions);
    }
    assert_eq!(p.sign_in(&p.code(1)).await.status, 200);
    assert_eq!(p.sign_in(&p.backup[0]).await.status, 200);
}

/// The last look of a sign-in is at the account as it is then.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_last_look_is_at_the_account_as_it_is_then() {
    let p = plain().await;
    let start = post(&p.app, &address(), "/api/me/2fa/start", &p.cookie, json!({})).await;
    let secret = start.json["secret"].as_str().unwrap().to_string();
    let turns = crate::ARGON_AT_ONCE.acquire_many(4).await.unwrap();
    let (a, name) = (p.app.clone(), p.name.clone());
    let request = tokio::spawn(async move { login(&a, &name, PASSWORD, "").await });
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    let code = format!("{:06}", twostep::code_at(&twostep::unbase32(&secret), p.base));
    assert_eq!(post(&p.app, &address(), "/api/me/2fa/on", &p.cookie, json!({"code": code})).await.status, 200);
    drop(turns);
    let g = request.await.unwrap();
    assert_eq!((g.status, g.json["two_step"].as_bool()), (401, Some(true)), "{:?}", g.json);
    assert!(g.headers.get("set-cookie").is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_sign_ins_at_once_with_one_code_give_one_session() {
    let p = two_step().await;
    for code in [p.code(1), p.backup[0].clone()] {
        let ask = || {
            let (a, name, code) = (p.app.clone(), p.name.clone(), code.clone());
            tokio::spawn(async move { login(&a, &name, PASSWORD, &code).await.status })
        };
        let (one, two) = (ask(), ask());
        let mut got = [one.await.unwrap(), two.await.unwrap()];
        got.sort();
        assert_eq!(got, [200, 401]);
    }
}

/// The first page and the setup, while the accounts can't be read.
#[tokio::test]
async fn an_unread_account_list_is_unsure() {
    let p = plain().await;
    let users = unkept(users_file(&p.app));
    let info = answers(&users, || send(&p.app, "10.1.2.3", "GET", "/api/info", "", &[], vec![])).await;
    let (last, failed) = info.split_last().unwrap();
    assert_eq!((last.status, &last.json["setup"]), (200, &json!(false)));
    assert!(!failed.is_empty());
    failed.iter().for_each(|g| assert_unsure(g, "info"));
    let code = auth::setup_code(&p.app.store);
    let set_up = || async {
        post(&p.app, &address(), "/api/setup", "", json!({"code": code, "username": "s518sother", "name": "O", "password": PASSWORD})).await
    };
    let got = answers(&users, set_up).await;
    let (last, failed) = got.split_last().unwrap();
    assert_eq!(last.status, 400, "it has an owner");
    assert!(!failed.is_empty());
    failed.iter().for_each(|g| assert_unsure(g, "setup"));
    assert_eq!(auth::users(&p.app.store).len(), 1);
    // A server without accounts is still set up.
    let new = app(true);
    assert_eq!(send(&new, "10.1.2.3", "GET", "/api/info", "", &[], vec![]).await.json["setup"], true);
}

/// The answers of a signed-in person's request (a right one) with each read of the accounts failing
/// in turn, from the same start each time. The reads that work out who is asking may answer "please
/// sign in"; no failed read may answer that something was wrong. The last had no failed read.
async fn signed_in_answers(p: &Person, method: &str, uri: &str, body: Value) -> Vec<Got> {
    let (users, sessions) = (unkept(users_file(&p.app)), sessions_file(&p.app));
    let (accounts, signed_in) = (p.users(), Value::Object(p.app.store.load_json(&sessions)));
    let mut got = Vec::new();
    for n in 0..40 {
        p.app.store.save_json(&users, &accounts).unwrap();
        p.app.store.save_json(&sessions, &signed_in).unwrap();
        store::fail_read_anywhere(&users, n);
        got.push(send(&p.app, &address(), method, uri, &p.cookie, &[], serde_json::to_vec(&body).unwrap()).await);
        if !store::end_fail_anywhere(&users) {
            unsure_at(&got);
            return got;
        }
        let g = &got[n];
        let who = g.status == 401 && g.json["error"].as_str().is_some_and(|e| e.contains("sign in") || e.contains("signed-in"));
        // Card 514: a password that was saved is said to be, and what is still to do.
        let saved = g.json["error"].as_str().is_some_and(|e| e.starts_with("The new password is saved, but"));
        assert!(who || saved || [200, 503].contains(&g.status), "{uri}, read {n}: {} {:?}", g.status, g.json);
    }
    panic!("the reads never ended");
}

/// The last read whose failure was answered with "nobody can tell": one the route itself made.
fn unsure_at(got: &[Got]) -> usize {
    let n = got.iter().rposition(|g| g.status == 503).expect("an unsure answer");
    assert_unsure(&got[n], "the route's own read");
    n
}

#[tokio::test]
async fn changing_two_step_sign_in_is_unsure_when_the_accounts_are_unread() {
    let p = plain().await;
    let start = signed_in_answers(&p, "POST", "/api/me/2fa/start", json!({})).await;
    let secret = start.last().unwrap().json["secret"].as_str().unwrap().to_string();
    let p = Person { secret, ..p };
    let on = signed_in_answers(&p, "POST", "/api/me/2fa/on", json!({"code": p.code(0)})).await;
    assert_eq!(on.last().unwrap().status, 200, "{:?}", on.last().unwrap().json);
    let backup = on.last().unwrap().json["backup_codes"][0].as_str().unwrap().to_string();
    // A wrong code more often than there are tries, unread each time: none is counted. The read is
    // the one before the save, which a wrong code doesn't come to.
    let users = users_file(&p.app);
    let read = unsure_at(&on) - 1;
    for _ in 0..MORE_THAN_THE_TRIES {
        store::fail_read_anywhere(&users, read);
        assert_unsure(&post_owned(&p, "/api/me/2fa/off", json!({"code": "000000"})).await, "off");
        assert!(store::end_fail_anywhere(&users), "the read came");
    }
    let off = signed_in_answers(&p, "POST", "/api/me/2fa/off", json!({"code": backup})).await;
    assert_eq!(off.last().unwrap().status, 200, "{:?}", off.last().unwrap().json);
    assert_eq!(p.sign_in("").await.status, 200, "off");
}

#[tokio::test]
async fn a_password_change_and_the_people_list_are_unsure_when_unread() {
    let p = plain().await;
    let change = json!({"current_password": PASSWORD, "password": "s518s-another-one"});
    let changed = signed_in_answers(&p, "POST", "/api/me", change).await;
    assert_eq!(changed.last().unwrap().status, 200, "{:?}", changed.last().unwrap().json);
    let p = Person { cookie: cookie_of(&login(&p.app, &p.name, "s518s-another-one", "").await), ..p };
    let got = signed_in_answers(&p, "GET", "/api/users", Value::Null).await;
    let list = &got.last().unwrap().json;
    assert_eq!(list[0]["password"], true);
    for g in got.iter().filter(|g| g.status == 200) {
        assert_eq!(&g.json, list, "the whole list or none");
    }
}

#[tokio::test]
async fn the_locked_folder_stays_closed_and_counts_no_try_when_unread() {
    let p = plain().await;
    let unlock = |password: &'static str| post_owned(&p, "/api/photos/locked/unlock", json!({"password": password}));
    let got = signed_in_answers(&p, "POST", "/api/photos/locked/unlock", json!({"password": PASSWORD})).await;
    assert_eq!(got.last().unwrap().status, 200);
    assert_eq!(post_owned(&p, "/api/photos/locked/lock", json!({})).await.status, 200);
    let (users, read) = (users_file(&p.app), unsure_at(&got));
    for _ in 0..MORE_THAN_THE_TRIES {
        store::fail_read_anywhere(&users, read);
        assert_unsure(&unlock(PASSWORD).await, "Locked");
        assert!(store::end_fail_anywhere(&users), "the read came");
    }
    assert_eq!(send(&p.app, &address(), "GET", "/api/photos/locked", &p.cookie, &[], vec![]).await.json["unlocked"], false);
    assert_eq!(unlock("not the password").await.status, 401);
    assert_eq!(unlock(PASSWORD).await.status, 200);
}

async fn post_owned(p: &Person, uri: &str, body: Value) -> Got {
    post(&p.app, &address(), uri, &p.cookie, body).await
}

/// The accounts file was away and is just being put back: found, and still empty.
#[tokio::test]
async fn an_accounts_file_that_is_being_put_back_is_not_an_empty_one() {
    let p = plain().await;
    let users = users_file(&p.app);
    let away = || {
        let whole = std::fs::read(&users).unwrap();
        std::fs::remove_file(&users).unwrap();
        store::put_back_during_read(&users, whole);
    };
    away();
    let g = p.sign_in("").await;
    assert!(store::was_put_back(&users), "the read came");
    assert_unsure(&g, "signing in");
    assert_eq!(p.sign_in("").await.status, 200, "it is back");
    // A change is not built on an empty list either.
    away();
    assert!(p.app.store.try_load_json(&users).is_err());
    assert_eq!(p.app.store.try_load_json(&users).unwrap()["users"].as_array().unwrap().len(), 1);
}

/// A settings file while it is put back: empty, then half there.
fn in_parts(whole: &[u8]) -> [&[u8]; 2] {
    [&whole[..0], &whole[..whole.len() / 2]]
}

/// The accounts file is put back slowly, and every look finds it as it is then.
#[tokio::test]
async fn an_accounts_file_that_is_put_back_in_parts_is_waited_for() {
    let p = two_step().await;
    let users = users_file(&p.app);
    let code = auth::setup_code(&p.app.store);
    let whole = std::fs::read(&users).unwrap();
    for part in in_parts(&whole) {
        std::fs::write(&users, part).unwrap();
        for _ in 0..MORE_THAN_THE_TRIES {
            assert_unsure(&p.sign_in("").await, "a right password");
            assert_unsure(&login(&p.app, &p.name, "not the password", "").await, "a wrong one");
        }
        let info = send(&p.app, "10.1.2.3", "GET", "/api/info", "", &[], vec![]).await;
        assert_unsure(&info, "info");
        assert_eq!(info.json["setup"], Value::Null);
        let body = json!({"code": code, "username": "s518sother", "name": "O", "password": PASSWORD});
        assert_unsure(&post(&p.app, &address(), "/api/setup", "", body).await, "setup");
        // Nothing is saved over it.
        assert!(auth::update_hashed(&p.app.store, &p.name, Some("Another"), None, None).is_err());
        assert!(p.app.store.save_json(&users, &json!({"users": []})).is_err());
        assert_eq!(std::fs::read(&users).unwrap(), part);
        // It is whole again: all goes on, without a restart.
        std::fs::write(&users, &whole).unwrap();
        let g = p.sign_in("").await;
        assert_eq!((g.status, g.json["two_step"].as_bool()), (401, Some(true)), "no try was counted: {:?}", g.json);
        let mine = send(&p.app, &address(), "GET", "/api/info", &p.cookie, &[], vec![]).await;
        assert_eq!((mine.status, &mine.json["signed_in"]), (200, &json!(true)));
        auth::update_hashed(&p.app.store, &p.name, Some("Another"), None, None).unwrap();
        std::fs::write(&users, &whole).unwrap();
    }
    assert_eq!(p.sign_in(&p.code(1)).await.status, 200);
}

/// The same for the shares.
#[tokio::test]
async fn a_list_of_shares_that_is_put_back_in_parts_is_waited_for() {
    let p = plain().await;
    let s = &p.app.store;
    let shares = s.meta().join("sharing.json");
    s.save_json(&shares, &json!({"a": {"owner": p.name}, "b": {"owner": p.name}})).unwrap();
    let whole = std::fs::read(&shares).unwrap();
    for part in in_parts(&whole) {
        std::fs::write(&shares, part).unwrap();
        assert!(s.try_load_json(&shares).is_err());
        assert!(s.save_json(&shares, &json!({"c": {}})).is_err());
        assert_eq!(std::fs::read(&shares).unwrap(), part);
        std::fs::write(&shares, &whole).unwrap();
        assert_eq!(s.try_load_json(&shares).unwrap().len(), 2);
        s.save_json(&shares, &Value::Object(s.load_json(&shares))).unwrap();
    }
}

/// A damaged list of sign-ins heals at the next sign-in.
#[tokio::test]
async fn a_damaged_list_of_sign_ins_heals_at_the_next_one() {
    let p = plain().await;
    let sessions = sessions_file(&p.app);
    let whole = std::fs::read(&sessions).unwrap();
    for part in in_parts(&whole) {
        std::fs::write(&sessions, part).unwrap();
        let cookie = cookie_of(&p.sign_in("").await);
        let mine = send(&p.app, &address(), "GET", "/api/info", &cookie, &[], vec![]).await;
        assert_eq!(mine.json["signed_in"], true, "{:?}", mine.json);
    }
}

/// What a crash, a full disk or a slip by hand can leave of an accounts file.
fn damaged_accounts(whole: &[u8]) -> [&[u8]; 6] {
    [&whole[..0], b"\n", &whole[..whole.len() / 2], b"[]", br#"{"users": 5}"#, br#"{"users": ["boss"]}"#]
}

/// The server starts while its accounts file is damaged: that is said, and it is waited for.
#[tokio::test]
async fn after_a_restart_a_damaged_accounts_file_is_waited_for() {
    let p = plain().await;
    let (s, users) = (&p.app.store, users_file(&p.app));
    let said = crate::way_in::command(s, None).unwrap();
    let way_in_code = said.lines().next().unwrap().rsplit(' ').next().unwrap();
    let whole = std::fs::read(&users).unwrap();
    let code_file = s.meta().join("setup-code");
    for bad in damaged_accounts(&whole) {
        let what = String::from_utf8_lossy(bad).into_owned();
        let _ = std::fs::remove_file(&code_file);
        std::fs::write(&users, bad).unwrap();
        store::as_after_a_restart(&users);
        let (text, none) = crate::start::accounts_said(s);
        assert!(!none && text.contains(users.to_str().unwrap()) && text.contains("good copy"), "{what}: {text}");
        assert!(!text.contains("setup code") && !code_file.exists(), "{what}: {text}");
        let info = send(&p.app, "10.1.2.3", "GET", "/api/info", "", &[], vec![]).await;
        assert_unsure(&info, &what);
        assert_eq!(info.json["setup"], Value::Null, "{what}");
        let body = json!({"code": auth::setup_code(s), "username": "s518sother", "name": "O", "password": PASSWORD});
        assert_unsure(&post(&p.app, &address(), "/api/setup", "", body).await, &what);
        assert_unsure(&p.sign_in("").await, &what);
        assert!(crate::way_in::command(s, None).unwrap_err().contains("damaged"), "{what}");
        let way_in = post(&p.app, &address(), "/api/way-in", "", json!({"code": way_in_code, "password": PASSWORD})).await;
        assert_unsure(&way_in, &what);
        // Each as the first thing after the start.
        store::as_after_a_restart(&users);
        assert!(auth::set_signup(s, true, "").is_err(), "{what}");
        store::as_after_a_restart(&users);
        assert!(auth::add(s, "s518sother", "O", PASSWORD).is_err(), "{what}");
        assert_eq!(std::fs::read(&users).unwrap(), bad, "{what}: nothing is saved over it");
        // The good copy is back: all goes on, without another start.
        std::fs::write(&users, &whole).unwrap();
        assert_eq!(p.sign_in("").await.status, 200, "{what}");
    }
    let way_in = post(&p.app, &address(), "/api/way-in", "", json!({"code": way_in_code, "password": PASSWORD})).await;
    assert_eq!(way_in.status, 200, "the same code: {:?}", way_in.json);
}

/// The same for the shares.
#[tokio::test]
async fn after_a_restart_a_damaged_list_of_shares_is_waited_for() {
    use crate::sharing::{self, Item, Role, Share};
    let p = plain().await;
    let s = &p.app.store;
    let shares = s.meta().join("sharing.json");
    let one = Share { people: vec![("ann".to_string(), Role::View)], ..Default::default() };
    // None yet: the first share makes the list.
    sharing::set(s, Item::File("a"), &one).unwrap();
    let whole = std::fs::read(&shares).unwrap();
    for bad in in_parts(&whole) {
        std::fs::write(&shares, bad).unwrap();
        store::as_after_a_restart(&shares);
        assert!(sharing::set(s, Item::File("b"), &one).is_err());
        assert!(s.try_load_json(&shares).is_err());
        assert_eq!(std::fs::read(&shares).unwrap(), bad, "nothing is saved over it");
        std::fs::write(&shares, &whole).unwrap();
        assert_eq!(sharing::get(s, Item::File("a")).people.len(), 1);
    }
}

/// The first account while one read of the accounts fails, each in turn: "try again", or it is made.
#[tokio::test]
async fn a_setup_whose_accounts_cant_be_read_says_try_again() {
    for n in 0..40 {
        let app = app(true);
        let users = unkept(users_file(&app));
        let code = auth::setup_code(&app.store);
        store::fail_read_anywhere(&users, n);
        let g = post(&app, &address(), "/api/setup", "", json!({"code": code, "username": "s518snew", "name": "N", "password": PASSWORD})).await;
        let failed = store::end_fail_anywhere(&users);
        if g.status != 200 {
            assert!(failed, "{:?}", g.json);
            assert_unsure(&g, &format!("read {n}"));
        }
        if !failed {
            assert!(n > 2);
            return;
        }
    }
    panic!("the reads never ended");
}

/// When the sign-in can't be saved after a right code, the answer says whether the code still works.
#[tokio::test]
async fn a_code_that_was_used_up_is_said_to_be() {
    let p = two_step().await;
    let sessions = unkept(sessions_file(&p.app));
    let mut used_up = 0;
    for (n, code) in p.backup.iter().enumerate() {
        store::fail_read_anywhere(&sessions, n);
        let g = p.sign_in(code).await;
        if !store::end_fail_anywhere(&sessions) {
            assert_eq!(g.status, 200, "no failed read: {:?}", g.json);
            assert!(used_up > 0);
            return;
        }
        assert_unsure(&g, &format!("read {n}"));
        assert_eq!(g.json["unread"], true, "read {n}");
        let next = g.json["error"].as_str().unwrap().contains("next code");
        assert_eq!(p.sign_in(code).await.status, if next { 401 } else { 200 }, "read {n}: {:?}", g.json);
        used_up += usize::from(next);
    }
    panic!("the reads never ended");
}

/// Without sign-in the page for the storage asks nothing of the accounts.
#[tokio::test]
async fn the_storage_page_without_sign_in_needs_no_accounts() {
    let app = app(false);
    let users = unkept(users_file(&app));
    store::fail_read_anywhere(&users, usize::MAX);
    let g = send(&app, "10.1.2.3", "GET", "/api/storage", "", &[], vec![]).await;
    store::end_fail_anywhere(&users);
    assert_eq!(g.status, 200, "{:?}", g.json);
}

/// What the log says about the accounts at the start.
#[tokio::test]
async fn the_start_says_when_the_accounts_cant_be_read() {
    let said = |app: &Shared| crate::start::accounts_said(&app.store);
    let new = app(true);
    let (text, none) = said(&new);
    assert!(none && text.starts_with("No accounts yet.") && text.contains(&auth::setup_code(&new.store)), "{text}");
    let p = plain().await;
    assert_eq!(said(&p.app), ("Sign-in is on (1 accounts).".to_string(), false));
    let users = unkept(users_file(&p.app));
    store::fail_read_anywhere(&users, 0);
    let (text, none) = said(&p.app);
    assert!(store::end_fail_anywhere(&users));
    assert!(!none && text.contains("can't be read right now"), "{text}");
    assert!(!text.contains("0 accounts") && !text.contains("setup code"), "{text}");
}
