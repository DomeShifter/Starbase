//! Card 334 slice 3 (#974), written by its data reviewer: real-socket checks of the routes the
//! HTTP oneshot tests can't reach. The two live connections (`/api/live`, `/api/folders/live`)
//! refuse a missing, made-up, ended, expired or removed session; one person never hears another's
//! folder; device approval binds to the approver and refuses bad sessions; the single sign-on
//! routes needed before sign-in stay public.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::net::SocketAddr;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::tests::{SAME, approve, body_of, cookie_of, next_text, owned, poll_device, post, read_frame, send, start_device};
use crate::{Shared, devices, folderlive, router};

/// Opens a WebSocket on `path` over a real socket: (the answer's status line, the stream if 101).
async fn open(app: &Shared, path: &str, cookie: &str) -> (String, Option<tokio::net::TcpStream>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let served = router(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, served).await });
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    let c = if cookie.is_empty() { String::new() } else { format!("Cookie: {cookie}\r\n") };
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://{addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n{c}\r\n"
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut b = [0u8; 1];
        if s.read_exact(&mut b).await.is_err() {
            break;
        }
        head.push(b[0]);
    }
    let line = String::from_utf8_lossy(&head).lines().next().unwrap_or("").to_string();
    let ok = head.starts_with(b"HTTP/1.1 101");
    (line, ok.then_some(s))
}

/// Sends a (masked) watch message and checks the server's "nothing yet" answer.
async fn watch(s: &mut tokio::net::TcpStream, v: Value) {
    let body = serde_json::to_vec(&v).unwrap();
    let mask = [1u8, 2, 3, 4];
    let mut frame = vec![0x81u8, 0x80 | body.len() as u8];
    frame.extend_from_slice(&mask);
    frame.extend(body.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    s.write_all(&frame).await.unwrap();
    let (op, b) = tokio::time::timeout(Duration::from_secs(10), read_frame(s)).await.unwrap().unwrap();
    assert_eq!(op, 1);
    assert_eq!(serde_json::from_slice::<Value>(&b).unwrap(), json!({"live": []}));
}

async fn person(app: &Shared, ip: &str, boss: &str, name: &str) -> String {
    let g =
        send(app, ip, "POST", "/api/users", boss, &[SAME], body_of(json!({"username": name, "name": name, "password": format!("{name}password1")})))
            .await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": format!("{name}password1")})).await)
}

/// Makes every session of `user` run out (its expiry time passes).
fn expire(app: &Shared, user: &str) {
    let path = app.store.meta().join("sessions.json");
    let mut sessions = app.store.load_json(&path);
    for s in sessions.values_mut() {
        if s["user"] == user {
            s["expires"] = json!(1.0);
        }
    }
    app.store.save_json_unrelated(&path, &Value::Object(sessions)).unwrap();
}

#[tokio::test]
async fn live_sockets_refuse_missing_forged_ended_expired_and_removed() {
    let (app, ip, boss) = owned().await;
    let ann = person(&app, &ip, &boss, "ann").await;
    let amy = person(&app, &ip, &boss, "amy").await;
    let dan = person(&app, &ip, &boss, "dan").await;
    let paths = ["/api/live", "/api/folders/live", "/api/here"];
    for p in paths {
        for c in [&ann, &amy, &dan] {
            let (l, s) = open(&app, p, c).await;
            assert!(s.is_some(), "{p}: valid session: {l}");
        }
        for c in ["", "starsheets_session=0123456789abcdef"] {
            let (l, _) = open(&app, p, c).await;
            assert!(l.contains(" 401"), "{p}: cookie {c:?}: {l}");
        }
    }
    assert_eq!(post(&app, &ip, "/api/logout", &ann, Value::Null).await.status, 200);
    expire(&app, "amy");
    assert_eq!(send(&app, &ip, "DELETE", "/api/users?username=dan", &boss, &[SAME], vec![]).await.status, 200);
    for p in paths {
        for (who, c) in [("ended", &ann), ("expired", &amy), ("removed", &dan)] {
            let (l, _) = open(&app, p, c).await;
            assert!(l.contains(" 401"), "{p}: {who}: {l}");
        }
    }
}

#[tokio::test]
async fn folder_live_ann_never_hears_bobs_folder() {
    let (app, ip, boss) = owned().await;
    let ann = person(&app, &ip, &boss, "ann").await;
    let bob = person(&app, &ip, &boss, "bob").await;
    let (_, s) = open(&app, "/api/folders/live", &ann).await;
    let mut a = s.unwrap();
    let (_, s) = open(&app, "/api/folders/live", &bob).await;
    let mut b = s.unwrap();
    watch(&mut a, json!({"watch": [[6, "bob"]]})).await;
    watch(&mut b, json!({"watch": [[5, "bob"]]})).await;
    folderlive::folder_changed(&app.store.root, "bob");
    assert_eq!(next_text(&mut b, Duration::from_secs(5)).await, Some(json!({"changed": [5]})), "bob hears his own folder");
    assert_eq!(next_text(&mut a, Duration::from_millis(500)).await, None, "ann never hears bob's folder");
}

#[tokio::test]
async fn device_approve_binds_to_the_approver_and_refuses_bad_sessions() {
    let (app, ip, boss) = owned().await;
    let ann = person(&app, &ip, &boss, "ann").await;
    let bob = person(&app, &ip, &boss, "bob").await;
    let amy = person(&app, &ip, &boss, "amy").await;
    let dan = person(&app, &ip, &boss, "dan").await;
    // Bob's desktop app starts; Ann approves its code: the token is Ann's, never Bob's.
    let (dc, uc) = start_device(&app, &ip, "Bob laptop").await;
    assert_eq!(approve(&app, &ip, &ann, &[SAME], &uc, true).await.status, 200);
    let g = poll_device(&app, &ip, &dc).await;
    let token = g.json["token"].as_str().unwrap().to_string();
    assert_eq!(devices::user_of(&app.store, &token).as_deref(), Some("ann"));
    // Bob can't re-answer a code Ann already answered.
    assert_ne!(approve(&app, &ip, &bob, &[SAME], &uc, true).await.status, 200);
    // A device token, no cookie, a forged one, ended, expired and removed sessions: 401.
    let (_, uc2) = start_device(&app, &ip, "Other").await;
    let bearer = format!("Bearer {token}");
    assert_eq!(approve(&app, &ip, "", &[SAME, ("authorization", bearer.as_str())], &uc2, true).await.status, 401, "device token");
    for c in ["", "starsheets_session=0123456789abcdef"] {
        assert_eq!(approve(&app, &ip, c, &[SAME], &uc2, true).await.status, 401, "cookie {c:?}");
        assert_eq!(send(&app, &ip, "GET", &format!("/api/devices/code?code={uc2}"), c, &[], vec![]).await.status, 401);
    }
    assert_eq!(post(&app, &ip, "/api/logout", &bob, Value::Null).await.status, 200);
    expire(&app, "amy");
    assert_eq!(send(&app, &ip, "DELETE", "/api/users?username=dan", &boss, &[SAME], vec![]).await.status, 200);
    for (who, c) in [("ended", &bob), ("expired", &amy), ("removed", &dan)] {
        assert_eq!(approve(&app, &ip, c, &[SAME], &uc2, true).await.status, 401, "approve {who}");
        assert_eq!(send(&app, &ip, "GET", &format!("/api/devices/code?code={uc2}"), c, &[], vec![]).await.status, 401, "code {who}");
        assert_eq!(send(&app, &ip, "GET", "/api/devices", c, &[], vec![]).await.status, 401, "list {who}");
        assert_eq!(send(&app, &ip, "DELETE", "/api/devices?id=x", c, &[SAME], vec![]).await.status, 401, "remove {who}");
    }
    // The code is still unanswered.
    assert_eq!(poll_device(&app, &ip, &start_device(&app, &ip, "Fresh").await.0).await.json["status"], "pending");
}

#[tokio::test]
async fn sso_pre_login_routes_stay_public() {
    let (app, ip, _boss) = owned().await;
    // No single sign-on set up: the same 404 for signed out and made-up cookies as on main (no
    // person needed).
    for c in ["", "starsheets_session=0123456789abcdef"] {
        for r in ["/api/oidc/login", "/api/oidc/callback?code=x&state=y"] {
            let g = send(&app, &ip, "GET", r, c, &[], vec![]).await;
            assert_ne!(g.status, 401, "{r} {c:?}: {:?}", g.json);
        }
    }
}
