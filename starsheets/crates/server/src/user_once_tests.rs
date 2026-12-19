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

pub(crate) async fn account(app: &crate::Shared, ip: &str, boss: &str, name: &str) -> String {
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

// ------------------------------------------------------------------ slice 3

/// A request whose body arrives in two parts: the first part now, the rest only when the
/// returned sender is used (dropping it ends the body). Through the real router.
pub(crate) fn streaming(
    app: &crate::Shared,
    ip: &str,
    method: &str,
    uri: &str,
    cookie: &str,
    length: usize,
    first: Vec<u8>,
) -> (tokio::sync::mpsc::UnboundedSender<Vec<u8>>, tokio::task::JoinHandle<(u16, Value)>) {
    use tower::ServiceExt;
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
    tx.send(first).unwrap();
    let chunks =
        futures_util::stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|c| (Ok::<_, std::io::Error>(axum::body::Bytes::from(c)), rx)) });
    let mut req = axum::http::Request::builder()
        .method(method)
        .uri(uri)
        .header(axum::http::header::HOST, "192.168.1.5:8080")
        .header(axum::http::header::COOKIE, cookie)
        .header(axum::http::header::CONTENT_LENGTH, length)
        .body(axum::body::Body::from_stream(chunks))
        .unwrap();
    req.extensions_mut().insert(axum::extract::ConnectInfo(std::net::SocketAddr::new(ip.parse().unwrap(), 50000)));
    let router = crate::router(app.clone());
    let task = tokio::spawn(async move {
        let resp = router.oneshot(req).await.unwrap();
        let status = resp.status().as_u16();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    });
    (tx, task)
}

/// Waits until the server has worked out who sent the streaming request (its `Me` is fixed).
pub(crate) async fn until_resolved(cookie: &str, before: usize) {
    for _ in 0..500 {
        if resolves::of_cookie(cookie) > before {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the server never worked out who sent the request");
}

pub(crate) fn png() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(200, 200, image::Rgba([0, 160, 0, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// Fail-first (review of #963): a user deleted while their avatar upload body streams gets
/// refused, and no picture is written.
#[tokio::test]
async fn a_user_deleted_while_the_upload_body_streams_gets_refused_and_nothing_is_written() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let pic = png();
    let kept = app.store.meta().join("people").join("ann.avatar.jpg");
    let half = pic.len() / 2;
    let before = resolves::of_cookie(&ann);
    let (tx, task) = streaming(&app, &ip, "POST", "/api/avatar", &ann, pic.len(), pic[..half].to_vec());
    until_resolved(&ann, before).await;
    assert_eq!(send(&app, &ip, "DELETE", "/api/users?username=ann", &boss, &[], vec![]).await.status, 200, "remove ann");
    tx.send(pic[half..].to_vec()).unwrap();
    drop(tx);
    let (status, json) = task.await.unwrap();
    assert_eq!(status, 401, "a removed account's avatar upload: {json}");
    assert!(!kept.exists(), "no picture is written for a removed account");
}

/// The same for a Drive upload (re-judged after the body since before this card; kept so).
#[tokio::test]
async fn a_user_deleted_while_a_file_upload_streams_gets_refused_and_nothing_is_written() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let data = vec![b'x'; 64 * 1024];
    let before = resolves::of_cookie(&ann);
    let (tx, task) = streaming(&app, &ip, "POST", "/api/files?name=Late.txt", &ann, data.len(), data[..1024].to_vec());
    until_resolved(&ann, before).await;
    assert_eq!(send(&app, &ip, "DELETE", "/api/users?username=ann", &boss, &[], vec![]).await.status, 200, "remove ann");
    tx.send(data[1024..].to_vec()).unwrap();
    drop(tx);
    let (status, json) = task.await.unwrap();
    assert_eq!(status, 401, "a removed account's upload: {json}");
    assert!(!app.store.root.join("ann").join("Late.txt").exists(), "no file is written for a removed account");
}

/// Fail-first (review of #963): a small write (a new note) whose session ends while its body
/// arrives is refused, and no note is written.
#[tokio::test]
async fn a_session_ended_while_a_small_write_streams_gets_refused_and_nothing_is_written() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let notes = app.store.root.join("ann").join(crate::notes::DIR);
    assert!(!notes.exists(), "no notes yet");
    let body = serde_json::to_vec(&json!({"name": "Late", "request": "r-late"})).unwrap();
    let before = resolves::of_cookie(&ann);
    let (tx, task) = streaming(&app, &ip, "POST", "/api/notes", &ann, body.len(), body[..5].to_vec());
    until_resolved(&ann, before).await;
    // Ann signs out in another tab while the note is still arriving.
    assert_eq!(post(&app, &ip, "/api/logout", &ann, Value::Null).await.status, 200);
    tx.send(body[5..].to_vec()).unwrap();
    drop(tx);
    let (status, json) = task.await.unwrap();
    assert_eq!(status, 401, "a signed-out session's note: {json}");
    assert!(!notes.exists(), "no note is written for an ended session");
}

/// Fail-first: the device and single sign-on routes now use the request's person, worked out
/// once (on main: twice, `handle` and the route itself).
#[tokio::test]
async fn device_and_sso_routes_work_out_who_is_asking_once() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    for route in ["/api/devices", "/api/devices/code?code=ABCD-EFGH", "/api/oidc/login"] {
        let before = resolves::of_cookie(&ann);
        let g = send(&app, &ip, "GET", route, &ann, &[], vec![]).await;
        assert_ne!(g.status, 401, "{route}: signed in: {}", g.json);
        let n = resolves::of_cookie(&ann) - before;
        assert_eq!(n, 1, "{route}: who is asking was worked out {n} times for one request");
    }
}

/// The switched device routes keep their sign-in rules: no, made-up, ended or removed sessions
/// get 401; a desktop app's own token may list devices but never reach the browser-only
/// connect-page routes; each person lists only their own devices.
#[tokio::test]
async fn device_routes_keep_their_sign_in_rules() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    crate::devices::new_token(&app.store, "ann", "AnnLaptop", false).unwrap();
    let bob_token = crate::devices::new_token(&app.store, "bob", "BobLaptop", false).unwrap();
    let bearer = format!("Bearer {bob_token}");
    let by_token = [("authorization", bearer.as_str())];
    // Each person sees only their own.
    let a = send(&app, &ip, "GET", "/api/devices", &ann, &[], vec![]).await;
    assert_eq!(a.status, 200, "{}", a.json);
    assert!(names(&a.json).contains("AnnLaptop") && !names(&a.json).contains("BobLaptop"), "ann's devices: {}", a.json);
    assert_eq!(send(&app, &ip, "GET", "/api/devices?username=ann", &bob, &[], vec![]).await.status, 403, "bob asks for ann's");
    // A device token lists its person's devices but can't use the connect page's routes.
    let t = send(&app, &ip, "GET", "/api/devices", "", &by_token, vec![]).await;
    assert_eq!(t.status, 200, "{}", t.json);
    assert!(names(&t.json).contains("BobLaptop") && !names(&t.json).contains("AnnLaptop"), "bob's devices: {}", t.json);
    assert_eq!(send(&app, &ip, "GET", "/api/devices/code?code=ABCD-EFGH", "", &by_token, vec![]).await.status, 401);
    // No cookie, a made-up one, an ended session, a removed account.
    for who in ["", "starsheets_session=0123456789abcdef"] {
        assert_eq!(send(&app, &ip, "GET", "/api/devices", who, &[], vec![]).await.status, 401, "cookie {who:?}");
    }
    assert_eq!(post(&app, &ip, "/api/logout", &ann, Value::Null).await.status, 200);
    assert_eq!(send(&app, &ip, "GET", "/api/devices", &ann, &[], vec![]).await.status, 401, "signed out");
    assert_eq!(send(&app, &ip, "DELETE", "/api/users?username=bob", &boss, &[], vec![]).await.status, 200, "remove bob");
    assert_eq!(send(&app, &ip, "GET", "/api/devices", &bob, &[], vec![]).await.status, 401, "removed account");
    assert_eq!(send(&app, &ip, "GET", "/api/devices", "", &by_token, vec![]).await.status, 401, "removed account's device");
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
