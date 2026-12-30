//! Card 336 S4a: the session arms (accounts/session.rs) answer through their route-table rows,
//! over the real HTTP router, each with its failure and a positive control.

use super::tests::{Got, cookie_of, owned, post, send};
use super::*;

async fn info(app: &Shared, ip: &str, cookie: &str) -> Got {
    send(app, ip, "GET", "/api/info", cookie, &[], vec![]).await
}

#[tokio::test]
async fn setup_info_login_me_and_logout_answer_through_their_rows() {
    let (app, ip, boss) = owned().await;
    // setup (made the owner in `owned`): a second try is refused and makes nobody.
    let again = post(&app, &ip, "/api/setup", "", json!({"code": "x", "username": "s336two", "name": "Two", "password": "s336twopassword"})).await;
    assert_eq!(again.status, 400, "{:?}", again.json);
    // info: signed out sees no person; signed in sees the owner (positive control for the read).
    let out = info(&app, &ip, "").await;
    assert_eq!((out.status, out.json["signed_in"].clone(), out.json["user"].clone()), (200, json!(false), Value::Null));
    assert_eq!(info(&app, &ip, &boss).await.json["user"]["username"], "boss");
    // login: a wrong password fails and sets no cookie; the right one works. (Another person than
    // "boss": the wrong-try limit is per username across the test process, and
    // too_many_wrong_passwords counts boss's.)
    let made = post(&app, &ip, "/api/users", &boss, json!({"username": "s336sess", "name": "Sess", "password": "s336sesspassword"})).await;
    assert_eq!(made.status, 200, "{:?}", made.json);
    let bad = post(&app, &ip, "/api/login", "", json!({"username": "s336sess", "password": "not-it"})).await;
    assert_eq!(bad.status, 401, "{:?}", bad.json);
    assert_eq!(cookie_of(&bad), "");
    let good = post(&app, &ip, "/api/login", "", json!({"username": "s336sess", "password": "s336sesspassword"})).await;
    assert_eq!(good.status, 200, "{:?}", good.json);
    let cookie = cookie_of(&good);
    assert!(!cookie.is_empty());
    assert_eq!(info(&app, &ip, &cookie).await.json["signed_in"], true);
    // me (POST): signed out is refused; signed in changes the name; an older If-Match is refused.
    assert_eq!(post(&app, &ip, "/api/me", "", json!({"name": "Nope"})).await.status, 401);
    let stale = send(&app, &ip, "POST", "/api/me", &cookie, &[("if-match", "\"old\"")], br#"{"name":"Late"}"#.to_vec()).await;
    assert_eq!(stale.status, 409, "{:?}", stale.json);
    assert_eq!(info(&app, &ip, &cookie).await.json["user"]["name"], "Sess", "the stale save changed nothing");
    assert_eq!(post(&app, &ip, "/api/me", &cookie, json!({"name": "Sess Two"})).await.status, 200);
    assert_eq!(info(&app, &ip, &cookie).await.json["user"]["name"], "Sess Two");
    // logout: the session ends (the same cookie is then signed out).
    let bye = post(&app, &ip, "/api/logout", &cookie, json!({})).await;
    assert_eq!(bye.status, 200, "{:?}", bye.json);
    assert_eq!(info(&app, &ip, &cookie).await.json["signed_in"], false);
}

#[tokio::test]
async fn signup_is_refused_until_it_is_turned_on() {
    let (app, ip, _boss) = owned().await;
    let body = json!({"username": "s336new", "name": "New", "password": "s336newpassword", "code": ""});
    let off = post(&app, &ip, "/api/signup", "", body.clone()).await;
    assert_eq!(off.status, 403, "{:?}", off.json);
    let who = |app: &Shared| auth::users(&app.store).iter().any(|u| u.username == "s336new");
    assert!(!who(&app), "a refused sign-up makes no account");
    // Positive control: with sign-up on, the same request makes the account and signs it in.
    auth::set_signup(&app.store, true, "").unwrap();
    let on = post(&app, &ip, "/api/signup", "", body).await;
    assert_eq!(on.status, 200, "{:?}", on.json);
    assert!(who(&app));
    assert!(!cookie_of(&on).is_empty());
}

/// Card 702: the window for the first account warns only when the server had accounts for sure.
#[tokio::test]
async fn setup_says_when_the_server_had_accounts() {
    let ip = accounts_handover_tests::fresh_ip();
    let new = async |put: &[(&str, &str)], auth: bool| {
        let app = testapp::TestApp::new().named("had-accounts").auth(auth).build();
        std::fs::create_dir_all(app.store.meta().join("people")).unwrap();
        for (file, text) in put {
            std::fs::write(app.store.root.join(file), text).unwrap();
        }
        let got = info(&app, &ip, "").await.json;
        assert_eq!(got["setup"], auth, "{put:?}");
        got["had_accounts"].clone()
    };
    let users = ".starsheets/users.json";
    for new_one in [
        &[][..],
        &[("budget.csv", "a"), (".starsheets/index.json", "{}"), (".starsheets/setup-code", "x")],
        // Used with sign-in off; a first account that was taken back.
        &[(".starsheets/people/local.json", "{}"), (".starsheets/sharing.json", "{}")],
        &[(users, r#"{"users": []}"#)],
    ] {
        assert_eq!(new(new_one, true).await, false, "{new_one:?}");
    }
    for had in [(".starsheets/sessions.json", "{}"), (".starsheets/layout.json", r#"{"layout": "spaces"}"#)] {
        assert_eq!(new(&[had], true).await, true, "{had:?}");
        assert_eq!(new(&[had], false).await, false, "no sign-in, no window: {had:?}");
    }
    for damaged in ["", r#"{"users": [{"#] {
        assert_eq!(new(&[(users, damaged)], false).await, false, "no sign-in, no window: {damaged:?}");
    }
    // With an owner there is nothing to say. When their list goes away under the running server, it
    // can't be read (card 518): that is said, and no first account is asked for.
    let (app, ip, _) = owned().await;
    let before = info(&app, &ip, "").await.json;
    assert_eq!((&before["setup"], &before["had_accounts"]), (&json!(false), &json!(false)));
    std::fs::remove_dir_all(app.store.meta()).unwrap();
    let after = info(&app, &ip, "").await;
    assert_eq!((after.status, &after.json["unread"], &after.json["setup"]), (503, &json!(true), &Value::Null), "{:?}", after.json);
}
