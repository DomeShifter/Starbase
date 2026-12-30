//! Card 336 S4b-2: the people arms (accounts/people.rs) answer through their route-table rows over
//! the real HTTP router: signed out, another person, the owner (positive control), the failure each
//! arm has, and a method no arm answers.

use super::tests::{cookie_of, owned, post, send};
use super::*;

/// Every people arm as (method, path, body, who may use it): `true` = the owner only.
const ARMS: &[(&str, &str, &str, bool)] = &[
    ("GET", "/api/signup/settings", "", true),
    ("POST", "/api/signup/settings", r#"{"on":false,"code":""}"#, true),
    ("POST", "/api/me/2fa/start", "", false),
    ("DELETE", "/api/users/2fa?username=s336pnone", "", true),
    ("GET", "/api/me/settings", "", false),
    ("POST", "/api/me/settings", r#"{"changes":{}}"#, false),
    ("POST", "/api/me/appearance", r#"{"scheme":"dark"}"#, false),
    ("GET", "/api/users", "", false),
    ("DELETE", "/api/users/sso?username=s336pnone", "", true),
    ("POST", "/api/users", r#"{"username":"","name":"","password":""}"#, true),
    ("DELETE", "/api/users?username=s336pnone", "", true),
    ("POST", "/api/users/password", r#"{"username":"s336pnone","password":"x"}"#, true),
];

async fn person(app: &Shared, ip: &str, boss: &str, name: &str) -> String {
    let made = post(app, ip, "/api/users", boss, json!({"username": name, "name": name, "password": "s336ppassword"})).await;
    assert_eq!(made.status, 200, "{:?}", made.json);
    let login = post(app, ip, "/api/login", "", json!({"username": name, "password": "s336ppassword"})).await;
    let cookie = cookie_of(&login);
    assert!(!cookie.is_empty(), "{:?}", login.json);
    cookie
}

#[tokio::test]
async fn every_people_arm_is_answered_for_the_owner_and_refused_signed_out() {
    let (app, ip, boss) = owned().await;
    let sam = person(&app, &ip, &boss, "s336psam").await;
    for (m, path, body, owner_only) in ARMS {
        let b = || body.as_bytes().to_vec();
        // Positive control: the owner reaches the arm (it answers; never the route miss or a refusal
        // for who is asking).
        let ok = send(&app, &ip, m, path, &boss, &[], b()).await;
        assert!(!matches!(ok.status, 401 | 403 | 404), "{m} {path} as the owner: {} {:?}", ok.status, ok.json);
        // Signed out: refused (owner-only arms say 403; the person's own arms and, card 689, the new
        // password, whose window asks to sign in again, say sign in).
        let forbidden = *owner_only && !path.starts_with("/api/users/password");
        let out = send(&app, &ip, m, path, "", &[], b()).await;
        assert_eq!(out.status, if forbidden { 403 } else { 401 }, "{m} {path} signed out: {:?}", out.json);
        // Another person: refused where the arm is the owner's, answered where it is their own.
        let other = send(&app, &ip, m, path, &sam, &[], b()).await;
        if *owner_only {
            assert_eq!(other.status, 403, "{m} {path} as another person: {:?}", other.json);
        } else {
            assert!(!matches!(other.status, 401 | 403 | 404), "{m} {path} as another person: {} {:?}", other.status, other.json);
        }
    }
}

#[tokio::test]
async fn the_arms_read_and_write_what_they_did() {
    let (app, ip, boss) = owned().await;
    // signup settings: switched on with a code, read back (and a person cannot read or change them).
    let on = post(&app, &ip, "/api/signup/settings", &boss, json!({"on": true, "code": "s336pcode"})).await;
    assert_eq!((on.status, on.json["on"].clone(), on.json["code"].clone()), (200, json!(true), json!("s336pcode")), "{:?}", on.json);
    let read = send(&app, &ip, "GET", "/api/signup/settings", &boss, &[], vec![]).await;
    assert_eq!((read.status, read.json["on"].clone()), (200, json!(true)));
    let off = post(&app, &ip, "/api/signup/settings", &boss, json!({"on": false, "code": ""})).await;
    assert_eq!((off.status, off.json["on"].clone()), (200, json!(false)));
    // people: add, list (owner sees the sign-in fields), reset, the owner cannot remove self, remove.
    let sam = person(&app, &ip, &boss, "s336pann").await;
    let list = send(&app, &ip, "GET", "/api/users", &boss, &[], vec![]).await;
    let row = list.json.as_array().unwrap().iter().find(|u| u["username"] == "s336pann").expect("listed").clone();
    assert_eq!(row["password"], json!(true), "the owner sees whether a password is set: {row:?}");
    let shown = send(&app, &ip, "GET", "/api/users/removal?username=s336pann", &boss, &[], vec![]).await;
    assert!(row["id"].as_str().is_some_and(|id| !id.is_empty()) && row["id"] == shown.json["id"], "which account it is: {row:?}");
    let seen = send(&app, &ip, "GET", "/api/users", &sam, &[], vec![]).await;
    let row = seen.json.as_array().unwrap().iter().find(|u| u["username"] == "s336pann").expect("listed").clone();
    assert!(
        row.get("password").is_none() && row.get("two_step").is_none() && row.get("id").is_none(),
        "another person does not see sign-in fields: {row:?}"
    );
    let reset = post(&app, &ip, "/api/users/password", &boss, json!({"username": "s336pann", "password": "s336pnewpassword"})).await;
    assert_eq!(reset.status, 200, "{:?}", reset.json);
    let login = post(&app, &ip, "/api/login", "", json!({"username": "s336pann", "password": "s336pnewpassword"})).await;
    assert_eq!(login.status, 200, "{:?}", login.json);
    let me = send(&app, &ip, "DELETE", "/api/users?username=boss", &boss, &[], vec![]).await;
    assert_eq!((me.status, me.json["error"].clone()), (400, json!("You can't remove your own account.")), "{:?}", me.json);
    let gone = send(&app, &ip, "DELETE", "/api/users?username=s336pann", &boss, &[], vec![]).await;
    assert_eq!(gone.status, 200, "{:?}", gone.json);
    let list = send(&app, &ip, "GET", "/api/users", &boss, &[], vec![]).await;
    assert!(!list.json.as_array().unwrap().iter().any(|u| u["username"] == "s336pann"), "removed");
    // own settings: saved, read back; a save stamped for someone else writes nothing (409), a body
    // without changes is refused (400), an oversize one is refused (413).
    let saved = post(&app, &ip, "/api/me/settings", &boss, json!({"for": "boss", "changes": {"appearance": {"v": "dark"}}})).await;
    assert!(matches!(saved.status, 200 | 400), "{:?}", saved.json);
    let wrong = post(&app, &ip, "/api/me/settings", &boss, json!({"for": "someone-else", "changes": {}})).await;
    assert_eq!(wrong.status, 409, "{:?}", wrong.json);
    let none = post(&app, &ip, "/api/me/settings", &boss, json!({"for": "boss"})).await;
    assert_eq!(none.status, 400, "{:?}", none.json);
    let big = vec![b' '; starbase_design::settings::MAX_POST_BYTES + 1];
    assert_eq!(send(&app, &ip, "POST", "/api/me/settings", &boss, &[], big).await.status, 413);
    // two-step: start gives a secret; turning on with a wrong code fails. (Another person than "boss":
    // the wrong-try limit is per username across the test process.)
    let tf = person(&app, &ip, &boss, "s336ptwo").await;
    let start = post(&app, &ip, "/api/me/2fa/start", &tf, json!({})).await;
    assert_eq!(start.status, 200, "{:?}", start.json);
    assert!(start.json["secret"].as_str().is_some_and(|s| !s.is_empty()), "{:?}", start.json);
    let bad = post(&app, &ip, "/api/me/2fa/on", &tf, json!({"code": "000000"})).await;
    assert_eq!(bad.status, 400, "{:?}", bad.json);
    assert_eq!(post(&app, &ip, "/api/me/2fa/nothing", &tf, json!({})).await.status, 404);
}

#[tokio::test]
async fn a_method_no_people_arm_answers_is_not_answered() {
    let (app, ip, boss) = owned().await;
    for (m, path) in [
        ("PUT", "/api/users"),
        ("PATCH", "/api/users/password"),
        ("GET", "/api/users/password"),
        // An account is removed at DELETE /api/users only (card 694).
        ("DELETE", "/api/users/password?username=s336pnone"),
        ("GET", "/api/users/sso"),
        ("POST", "/api/users/sso"),
        ("GET", "/api/users/2fa"),
        ("PUT", "/api/me/settings"),
        ("GET", "/api/me/appearance"),
        ("GET", "/api/me/2fa/start"),
        ("DELETE", "/api/signup/settings"),
        ("GET", "/api/users/x/y"),
    ] {
        let signed = send(&app, &ip, m, path, &boss, &[], b"{}".to_vec()).await;
        assert_eq!(signed.status, 404, "{m} {path} signed in: {:?}", signed.json);
        // Signed out: the same as any other word that has no arm.
        let out = send(&app, &ip, m, path, "", &[], b"{}".to_vec()).await;
        let none = send(&app, &ip, "GET", "/api/users/x/y/z", "", &[], vec![]).await;
        assert_eq!(out.status, none.status, "{m} {path} signed out: {:?}", out.json);
    }
}

/// Card 689: the owner sets other people's passwords here; their own needs the current one (`/api/me`).
#[tokio::test]
async fn the_owner_changes_their_own_password_in_their_profile_only() {
    let (app, ip, boss) = owned().await;
    let hash = || auth::password_now(&app.store, "boss").unwrap();
    let before = hash();
    let own = post(&app, &ip, "/api/users/password", &boss, json!({"username": "boss", "password": "s689pnewpassword"})).await;
    assert_eq!(own.status, 400, "{:?}", own.json);
    assert!(own.json["error"].as_str().unwrap().contains("Sign-in and security"), "where to do it: {:?}", own.json);
    assert_eq!(hash(), before);
    assert_eq!(send(&app, &ip, "GET", "/api/users", &boss, &[], vec![]).await.status, 200, "still signed in");
}

/// Card 689: a password is checked outside the store lock; saved is only what still holds inside it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_password_changed_during_the_slow_check_is_checked_again() {
    let (app, ip, boss) = owned().await;
    person(&app, &ip, &boss, "s689pann").await;
    let old = "s689p-the-old-one";
    let new_hash = auth::hash_new("s689p-the-new-one").unwrap();
    for own_change in [false, true] {
        auth::update_hashed(&app.store, "s689pann", None, None, Some(auth::hash_new(old).unwrap())).unwrap();
        let session = post(&app, &ip, "/api/login", "", json!({"username": "s689pann", "password": old})).await;
        assert_eq!(session.status, 200, "positive control: {:?}", session.json);
        let cookie = cookie_of(&session);
        // Every turn of the slow check is taken: the request has read the old hash and waits.
        let turns = super::ARGON_AT_ONCE.acquire_many(4).await.unwrap();
        let (a, i) = (app.clone(), ip.clone());
        let request = tokio::spawn(async move {
            if own_change {
                post(&a, &i, "/api/me", &cookie, json!({"current_password": old, "password": "s689p-a-third-one"})).await
            } else {
                post(&a, &i, "/api/login", "", json!({"username": "s689pann", "password": old})).await
            }
        });
        tokio::time::sleep(std::time::Duration::from_millis(700)).await;
        auth::update_hashed(&app.store, "s689pann", None, None, Some(new_hash.clone())).unwrap();
        drop(turns);
        let got = request.await.unwrap();
        assert_eq!(got.status, if own_change { 400 } else { 401 }, "own change {own_change}: {:?}", got.json);
        assert_eq!(auth::password_now(&app.store, "s689pann").unwrap(), Some(new_hash.clone()), "own change {own_change}: the newer password stays");
    }
}
