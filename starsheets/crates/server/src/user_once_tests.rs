//! Card 334 slice 2: the server works out who is asking ONCE per request (`Me`, filled by
//! `handle`), not 4-5 times (hide_paths_in, two sign-in checks, accounts(), the routes' `me`).
//! Sign-in rules stay exactly as before: an ended or expired session and a removed account get
//! 401 on their very next request, on every switched route, and nobody sees another person's
//! files through them. Through the real router (rule 13h).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use serde_json::{Value, json};

use crate::resolves;
use crate::tests::{cookie_of, owned, post, send};

/// The hot routes this slice switched: Drive list, Photos list / counts / timeline (months),
/// a Drive thumbnail.
fn routes(file: &str) -> Vec<String> {
    vec![
        "/api/files".into(),
        "/api/photos".into(),
        "/api/photos?counts=1".into(),
        "/api/photos?all=1".into(),
        "/api/photos?all=1&months=1&tz=0".into(),
        format!("/api/files/{file}/thumb"),
    ]
}

async fn account(app: &crate::Shared, ip: &str, boss: &str, name: &str) -> String {
    let made = post(app, ip, "/api/users", boss, json!({"username": name, "name": name, "password": format!("{name}password1")})).await;
    assert_eq!(made.status, 200, "make {name}: {}", made.json);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": format!("{name}password1")})).await)
}

async fn upload(app: &crate::Shared, ip: &str, who: &str, name: &str) -> String {
    let g = send(app, ip, "POST", &format!("/api/files?name={name}"), who, &[], b"secret words".to_vec()).await;
    assert!(g.status < 300, "upload {name}: {} {}", g.status, g.json);
    g.json["id"].as_str().unwrap().to_string()
}

fn names(v: &Value) -> String {
    v.to_string()
}

/// Fail-first: on main a Drive list resolved the person 5 times (hide_paths_in, signed_in twice,
/// accounts(), the route's `me`); now each switched route resolves them exactly once.
#[tokio::test]
async fn each_hot_route_works_out_who_is_asking_once() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let file = upload(&app, &ip, &ann, "Ann.txt").await;
    for route in routes(&file) {
        let before = resolves::of_cookie(&ann);
        let g = send(&app, &ip, "GET", &route, &ann, &[], vec![]).await;
        assert_ne!(g.status, 401, "{route}: signed in: {}", g.json);
        let n = resolves::of_cookie(&ann) - before;
        assert_eq!(n, 1, "{route}: who is asking was worked out {n} times for one request");
    }
}

/// An ended session (signed out) and an expired one both get 401 on every switched route, on
/// the very next request.
#[tokio::test]
async fn an_ended_or_expired_session_gets_401_on_every_switched_route() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let amy = account(&app, &ip, &boss, "amy").await;
    let file = upload(&app, &ip, &ann, "Ann.txt").await;
    for route in routes(&file) {
        assert_ne!(send(&app, &ip, "GET", &route, &ann, &[], vec![]).await.status, 401, "{route}: before");
    }
    // Ann signs out.
    assert_eq!(post(&app, &ip, "/api/logout", &ann, Value::Null).await.status, 200);
    for route in routes(&file) {
        let g = send(&app, &ip, "GET", &route, &ann, &[], vec![]).await;
        assert_eq!(g.status, 401, "{route}: signed out: {}", g.json);
    }
    // Amy's session runs out (its expiry time passes).
    assert_ne!(send(&app, &ip, "GET", "/api/files", &amy, &[], vec![]).await.status, 401);
    let path = app.store.meta().join("sessions.json");
    let mut sessions = app.store.load_json(&path);
    for s in sessions.values_mut() {
        if s["user"] == "amy" {
            s["expires"] = json!(1.0);
        }
    }
    app.store.save_json_unrelated(&path, &Value::Object(sessions)).unwrap();
    for route in routes(&file) {
        let g = send(&app, &ip, "GET", &route, &amy, &[], vec![]).await;
        assert_eq!(g.status, 401, "{route}: expired: {}", g.json);
    }
    // No cookie at all, and a made-up one.
    for who in ["", "starsheets_session=0123456789abcdef"] {
        for route in routes(&file) {
            assert_eq!(send(&app, &ip, "GET", &route, who, &[], vec![]).await.status, 401, "{route}: cookie {who:?}");
        }
    }
}

/// A removed account gets 401 on its next request; a renamed one is seen with its new name on
/// the next request.
#[tokio::test]
async fn a_removed_or_changed_account_counts_on_the_next_request() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let dan = account(&app, &ip, &boss, "dan").await;
    let file = upload(&app, &ip, &dan, "Dan.txt").await;
    assert_eq!(send(&app, &ip, "GET", "/api/info", &ann, &[], vec![]).await.json["user"]["name"], "ann");
    crate::auth::update(&app.store, "ann", Some("Ann Two"), None, None).unwrap();
    assert_eq!(send(&app, &ip, "GET", "/api/info", &ann, &[], vec![]).await.json["user"]["name"], "Ann Two", "renamed on the next request");
    assert_ne!(send(&app, &ip, "GET", "/api/files", &dan, &[], vec![]).await.status, 401);
    assert_eq!(send(&app, &ip, "DELETE", "/api/users?username=dan", &boss, &[], vec![]).await.status, 200, "remove dan");
    for route in routes(&file) {
        let g = send(&app, &ip, "GET", &route, &dan, &[], vec![]).await;
        assert_eq!(g.status, 401, "{route}: removed account: {}", g.json);
    }
}

/// Two people asking in turn never get each other's files through the switched routes.
#[tokio::test]
async fn one_person_never_gets_anothers_files() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let a = upload(&app, &ip, &ann, "AnnSecretPlan.txt").await;
    let b = upload(&app, &ip, &bob, "BobSecretPlan.txt").await;
    for _ in 0..3 {
        let ga = send(&app, &ip, "GET", "/api/files", &ann, &[], vec![]).await;
        let gb = send(&app, &ip, "GET", "/api/files", &bob, &[], vec![]).await;
        assert_eq!((ga.status, gb.status), (200, 200));
        assert!(names(&ga.json).contains("AnnSecretPlan") && !names(&ga.json).contains("BobSecretPlan"), "ann's list: {}", ga.json);
        assert!(names(&gb.json).contains("BobSecretPlan") && !names(&gb.json).contains("AnnSecretPlan"), "bob's list: {}", gb.json);
        for route in ["/api/photos", "/api/photos?counts=1", "/api/photos?all=1", "/api/photos?all=1&months=1&tz=0"] {
            let g = send(&app, &ip, "GET", route, &bob, &[], vec![]).await;
            assert!(!names(&g.json).contains("AnnSecretPlan") && !names(&g.json).contains(&a), "{route}: bob sees ann's: {}", g.json);
        }
        assert_ne!(send(&app, &ip, "GET", &format!("/api/files/{a}/thumb"), &bob, &[], vec![]).await.status, 200, "bob: ann's thumbnail");
        assert_ne!(send(&app, &ip, "GET", &format!("/api/files/{b}/thumb"), &ann, &[], vec![]).await.status, 200, "ann: bob's thumbnail");
    }
}

/// Card 334 measure: Drive list latency, 300 files, one person, 200 requests (printed; the
/// counter test above is the pass/fail line).
#[tokio::test]
async fn measure_drive_list_latency() {
    let (app, ip, boss) = owned().await;
    for i in 0..300 {
        upload(&app, &ip, &boss, &format!("F{i}.txt")).await;
    }
    for _ in 0..10 {
        assert_eq!(send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await.status, 200);
    }
    let before = resolves::of_cookie(&boss);
    let t0 = std::time::Instant::now();
    for _ in 0..200 {
        assert_eq!(send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await.status, 200);
    }
    let per = t0.elapsed() / 200;
    let n = resolves::of_cookie(&boss) - before;
    eprintln!(
        "card334 measure: Drive list, 300 files, 200 requests: {per:?} per request ({:.0} req/s), person worked out {n} times",
        1.0 / per.as_secs_f64()
    );
}
