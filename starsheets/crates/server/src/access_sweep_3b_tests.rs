//! Card 356 S3b: the access table's `own` rows: uploads, jobs, public-token routes and the two
//! websockets. Each is swept by role (owner, editor, commenter, viewer, a stranger, signed out)
//! through the real router (the sockets over a real TCP port), and a stranger gets the same answer
//! (status, body and headers) for a real thing and a made-up one. Tests only: nothing here changes
//! what the server does. A child of `access_sweep_tests` so it uses the same people and helpers.
//!
//! Findings (reported in the PR, pinned below so a fix has to change the test on purpose):
//! - `upload_id_oracle`: a person with no Edit on an upload's folder gets 403 for a REAL upload id
//!   and 404 for a made-up one (the folder gate in gate.rs runs before the starter check in the
//!   store). Upload ids are 128-bit random, so nothing can be guessed; the answer is not uniform.

use std::time::Duration;

use super::*;
use crate::tests::{next_text, read_frame};

/// What the stranger gets for a real upload id today (see the module notes).
const UPLOAD_ID_ORACLE: bool = true;

const SECRET: &str = "ZZSWEEP3BSECRET";

/// Same status, body (ids blanked) and headers (not the date or length): `same_answer`.
fn alike(a: &Got, b: &Got, ids: [&str; 2]) -> bool {
    same_answer(a, b, ids)
}

fn text(g: &Got) -> String {
    String::from_utf8_lossy(&g.bytes).chars().take(120).collect()
}

async fn put_bytes(w: &World, who: &str, method: &str, uri: &str, body: &[u8]) -> Got {
    send(&w.app, &w.ip, method, uri, &w.ck[who], &[], body.to_vec()).await
}

// ---------------------------------------------------------------- uploads

/// `POST /api/files` and `POST /api/files/uploads` need Edit on the folder; the pieces of an
/// upload (`/api/files/uploads/{upload}`) belong to the person who started it, as long as they
/// still have Edit there; the list of unfinished uploads is only your own.
#[tokio::test]
async fn access_sweep_uploads() {
    let w = world().await;
    let (folder, fake_folder) = w.fresh("folder", "/api/files").await;
    let f = enc(&folder);
    let ff = enc(&fake_folder);
    let start = |name: &str, key: &str, f: &str| format!("/api/files/uploads?folder={f}&name={name}&size=4&key={key}&as_is=1");
    // By role: owner and editor may start (and put a whole file in one go); the rest are refused.
    let mut ids = BTreeMap::new();
    for (u, rank) in USERS {
        let g = put_bytes(&w, u, "POST", &start(&format!("{u}.csv"), &format!("key-{u}"), &f), b"").await;
        if rank >= 3 {
            assert!(g.status < 300, "{u} starts an upload: {} {}", g.status, text(&g));
            ids.insert(u, g.json["upload"].as_str().expect("upload id").to_string());
        } else {
            assert!(refused(&g), "{u} (below Edit) started an upload: {} {}", g.status, text(&g));
        }
        let g = put_bytes(&w, u, "POST", &format!("/api/files?folder={f}&name=whole-{u}.csv&as_is=1"), b"a,1\n").await;
        assert_eq!(rank >= 3, g.status < 300, "{u}: POST /api/files into the shared folder: {} {}", g.status, text(&g));
    }
    // A stranger can't tell a real folder from a made-up one (neither upload start).
    for u in ["bob", "anon"] {
        for tail in ["/api/files/uploads?name=z.csv&size=4&as_is=1&folder=", "/api/files?name=z.csv&as_is=1&folder="] {
            let (a, b) =
                (put_bytes(&w, u, "POST", &format!("{tail}{f}"), b"a,1\n").await, put_bytes(&w, u, "POST", &format!("{tail}{ff}"), b"a,1\n").await);
            assert!(
                refused(&a) && alike(&a, &b, [&folder, &fake_folder]),
                "{u} {tail}: real {} {} vs made-up {} {}",
                a.status,
                text(&a),
                b.status,
                text(&b)
            );
        }
    }
    let (ann_up, eve_up) = (ids["ann"].clone(), ids["eve"].clone());
    let fake_up = made_up(&ann_up);
    // The list: each person sees their own unfinished uploads only (and a spoofed ?who= changes nothing).
    for (u, want, not) in [("ann", &ann_up, &eve_up), ("eve", &eve_up, &ann_up)] {
        for q in ["", "?who=ann", "?who=eve"] {
            let g = put_bytes(&w, u, "GET", &format!("/api/files/uploads{q}"), b"").await;
            let s = g.json["uploads"].to_string();
            assert!(s.contains(want.as_str()) && !s.contains(not.as_str()), "{u} list{q}: {s}");
        }
    }
    for (u, q) in [("bob", ""), ("bob", "?who=ann"), ("vic", "?who=ann"), ("cam", "?who=eve")] {
        let g = put_bytes(&w, u, "GET", &format!("/api/files/uploads{q}"), b"").await;
        assert!(g.status == 200 && g.json["uploads"] == json!([]), "{u} list{q}: {} {}", g.status, text(&g));
    }
    assert!(refused(&put_bytes(&w, "anon", "GET", "/api/files/uploads", b"").await));
    // Acts on ann's upload by everyone else: refused, same as a made-up id (see the oracle note for
    // people with no Edit on the folder), and never changing it.
    let piece = |id: &str, q: &str| format!("/api/files/uploads/{id}?offset=0{q}");
    for u in ["eve", "vic", "cam", "bob", "anon"] {
        for m in ["GET", "PUT", "DELETE", "PATCH", "POST"] {
            for q in ["", "&who=ann"] {
                let a = put_bytes(&w, u, m, &piece(&ann_up, q), b"abcd").await;
                let b = put_bytes(&w, u, m, &piece(&fake_up, q), b"abcd").await;
                assert!(refused(&a) || a.status == 405, "{u} {m}{q} acted on ann's upload: {} {}", a.status, text(&a));
                let no_edit_folder = ["vic", "cam", "bob"].contains(&u);
                if no_edit_folder && UPLOAD_ID_ORACLE {
                    assert_eq!((a.status, b.status), (403, 404), "{u} {m}{q}: the pinned finding changed: {} {}", text(&a), text(&b));
                } else {
                    assert!(alike(&a, &b, [&ann_up, &fake_up]), "{u} {m}{q}: real {} {} vs made-up {} {}", a.status, text(&a), b.status, text(&b));
                }
            }
        }
    }
    // ann's upload was not touched by any of that, and her own piece works (positive control).
    let got = put_bytes(&w, "ann", "GET", &piece(&ann_up, ""), b"").await;
    assert!(got.status == 200 && got.json["offset"] == json!(0), "ann's upload after the others: {} {}", got.status, text(&got));
    let done = put_bytes(&w, "ann", "PUT", &piece(&ann_up, ""), b"a,1\n").await;
    assert!(done.status < 300, "ann sends her own piece: {} {}", done.status, text(&done));
    // The starter who loses Edit on the folder is stopped on the next piece.
    let un = post(&w.app, &w.ip, &format!("/api/folders/sharing?path={f}"), &w.ck["ann"], json!({"people": {"eve": "remove"}})).await;
    assert_eq!(un.status, 200, "unshare: {}", un.json);
    let g = put_bytes(&w, "eve", "PUT", &piece(&eve_up, ""), b"a,1\n").await;
    assert!(refused(&g), "eve after losing access: {} {}", g.status, text(&g));
}

// ---------------------------------------------------------------- jobs

/// A batch job (`/api/files/batch`) and a transfer job (`/api/transfers`) belong to the person who
/// started them: anyone else gets the same 404 as for a made-up job, whatever `?who=` says, and
/// their list does not show it. Each id in a batch is judged by that person's role on the file.
#[tokio::test]
async fn access_sweep_jobs() {
    let w = world().await;
    // The file ids in a batch: vic (View) and eve (Edit) each try to bin ann's shared file.
    for (u, want_binned) in [("vic", 0), ("cam", 0), ("bob", 0), ("eve", 1)] {
        let (id, _) = w.fresh("file", "/api/files/{file}").await;
        let g = post(&w.app, &w.ip, "/api/files/batch", &w.ck[u], json!({"op": "bin", "ids": [id]})).await;
        assert_eq!(g.status, 202, "{u} starts a batch: {} {}", g.status, text(&g));
        let job = g.json["job"].as_str().unwrap().to_string();
        let end = job_end(&w, u, &job).await;
        assert_eq!(end["binned"], json!(want_binned), "{u}: how many of ann's file were binned: {end}");
        assert_eq!(end["failed"].as_array().map(Vec::len), Some(1 - want_binned as usize), "{u}: failures: {end}");
    }
    assert!(refused(&post(&w.app, &w.ip, "/api/files/batch", "", json!({"op": "bin", "ids": ["x"]})).await));

    // ann's own batch job.
    let (mine, _) = w.fresh("file", "/api/files/{file}").await;
    let g = post(&w.app, &w.ip, "/api/files/batch", &w.ck["ann"], json!({"op": "bin", "ids": [mine]})).await;
    assert_eq!(g.status, 202, "{}", g.json);
    let batch = g.json["job"].as_str().unwrap().to_string();
    job_end(&w, "ann", &batch).await;
    // ann's transfer job (planted as a finished record, as the store keeps it).
    w.app
        .store
        .save_transfer(
            "sweep3b-job",
            &json!({"who": "ann", "state": "closed", "result": "done", "kind": "move", "src": "ann/A", "target": "ann/B", "started": 1}),
        )
        .unwrap();
    let transfer = "sweep3b-job".to_string();
    for (kind, real, listing) in [("batch", &batch, "/api/files/batch"), ("transfer", &transfer, "/api/transfers")] {
        let base = if kind == "batch" { "/api/files/batch" } else { "/api/transfers" };
        let fake = made_up(real);
        // Positive controls: ann reads her own job and her list shows it.
        assert_eq!(put_bytes(&w, "ann", "GET", &format!("{base}/{real}"), b"").await.status, 200, "ann's own {kind} job");
        assert!(put_bytes(&w, "ann", "GET", listing, b"").await.json.to_string().contains(real.as_str()), "ann's {kind} list");
        assert_ne!(put_bytes(&w, "ann", "POST", &format!("{base}/{real}/cancel"), b"").await.status, 404, "ann reaches her own {kind} cancel");
        for u in ["eve", "cam", "vic", "bob", "anon"] {
            for q in ["", "?who=ann"] {
                for (m, tail) in [("GET", ""), ("POST", "/cancel"), ("POST", "/there"), ("POST", "")] {
                    if kind == "transfer" && (tail == "/there" || tail.is_empty() && m == "POST") {
                        continue;
                    }
                    let a = put_bytes(&w, u, m, &format!("{base}/{real}{tail}{q}"), b"{}").await;
                    let b = put_bytes(&w, u, m, &format!("{base}/{fake}{tail}{q}"), b"{}").await;
                    assert!(
                        refused(&a) && alike(&a, &b, [real, &fake]),
                        "{u} {kind} {m} {tail}{q}: real {} {} vs made-up {} {}",
                        a.status,
                        text(&a),
                        b.status,
                        text(&b)
                    );
                }
                if u != "anon" {
                    let l = put_bytes(&w, u, "GET", &format!("{listing}{q}"), b"").await;
                    assert!(!l.json.to_string().contains(real.as_str()), "{u} sees ann's {kind} job in their list{q}: {}", text(&l));
                }
            }
        }
        assert_eq!(put_bytes(&w, "ann", "GET", &format!("{base}/{real}"), b"").await.status, 200, "{kind} job still there after the others");
    }
}

async fn job_end(w: &World, who: &str, job: &str) -> serde_json::Value {
    let mut status = serde_json::Value::Null;
    for _ in 0..500 {
        status = put_bytes(w, who, "GET", &format!("/api/files/batch/{job}"), b"").await.json;
        if status["state"] != json!("running") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_ne!(status["state"], json!("running"), "the job never ended: {status}");
    status
}

// ---------------------------------------------------------------- public-token routes

/// `/api/public/{token}[/{x}]` needs no account: the token is the whole key. Signed in or not,
/// owner or stranger, the answer is the same; a made-up token is answered as a link turned off;
/// a password link and a View-only link hold back the bytes; nothing on it writes.
#[tokio::test]
async fn access_sweep_public_tokens() {
    let w = world().await;
    let link = |id: String, public: serde_json::Value| {
        let w = &w;
        async move {
            let mut p = json!({"on": true});
            p.as_object_mut().unwrap().extend(public.as_object().unwrap().clone());
            let g = post(&w.app, &w.ip, &format!("/api/files/{id}/sharing"), &w.ck["ann"], json!({"public": p})).await;
            assert_eq!(g.status, 200, "{}", g.json);
            g.json["public"]["token"].as_str().expect("token").to_string()
        }
    };
    let upload = |name: &str| {
        let (w, name) = (&w, name.to_string());
        async move {
            let g = put_bytes(w, "ann", "POST", &format!("/api/files?name={name}&as_is=1&folder=ann"), format!("{SECRET},1\n").as_bytes()).await;
            assert_eq!(g.status, 201, "{}", g.json);
            g.json["id"].as_str().unwrap().to_string()
        }
    };
    let whats = ["", "/view", "/download", "/content", "/nothing", "/x1"];
    let get = |u: &'static str, token: String, what: &'static str| {
        let w = &w;
        async move { put_bytes(w, u, "GET", &format!("/api/public/{token}{what}"), b"").await }
    };
    // A live link: everybody gets the same answer, and the file's bytes come through the download.
    let open_id = upload("open3b.csv").await;
    let token = link(open_id.clone(), json!({})).await;
    for what in whats {
        let first = get("anon", token.clone(), what).await;
        for u in ["bob", "vic", "ann"] {
            let g = get(u, token.clone(), what).await;
            assert!(alike(&first, &g, [&token, &token]), "{u} {what}: {} {} vs signed out {} {}", g.status, text(&g), first.status, text(&first));
        }
    }
    let dl = get("anon", token.clone(), "/download").await;
    assert!(dl.status == 200 && String::from_utf8_lossy(&dl.bytes).contains(SECRET), "positive control: the download: {} {}", dl.status, text(&dl));
    // Writes: nothing on a public path writes, and the file stays as it was.
    for what in ["", "/view", "/download", "/x1"] {
        for m in ["PUT", "DELETE", "PATCH", "POST"] {
            if m == "POST" && what.is_empty() {
                continue; // the password form
            }
            for u in ["anon", "bob", "ann"] {
                let g = put_bytes(&w, u, m, &format!("/api/public/{token}{what}"), b"zzz").await;
                assert!(g.status == 405 || refused(&g), "{u} {m} {what} on a public link: {} {}", g.status, text(&g));
            }
        }
    }
    let raw = put_bytes(&w, "ann", "GET", &format!("/api/files/{open_id}"), b"").await;
    assert_eq!(String::from_utf8_lossy(&raw.bytes), format!("{SECRET},1\n"), "the file after the writes");
    // A made-up token is the same as a link turned off.
    let off_id = upload("off3b.csv").await;
    let off = link(off_id.clone(), json!({})).await;
    let turned = post(&w.app, &w.ip, &format!("/api/files/{off_id}/sharing"), &w.ck["ann"], json!({"public": {"on": false}})).await;
    assert_eq!(turned.status, 200, "{}", turned.json);
    let fake = made_up(&token);
    for what in whats {
        for u in ["anon", "bob"] {
            let (a, b) = (get(u, off.clone(), what).await, get(u, fake.clone(), what).await);
            assert!(
                a.status == 404 && alike(&a, &b, [&off, &fake]),
                "{u} {what}: turned-off {} {} vs made-up {} {}",
                a.status,
                text(&a),
                b.status,
                text(&b)
            );
            assert!(!String::from_utf8_lossy(&a.bytes).contains(SECRET));
        }
    }
    // A link with a password holds the bytes back until it is opened; View only refuses the download.
    let pw = link(upload("pw3b.csv").await, json!({"password": "sweep password 3b"})).await;
    for what in ["", "/view", "/download", "/content"] {
        for u in ["anon", "bob", "ann"] {
            let g = get(u, pw.clone(), what).await;
            assert!(
                !String::from_utf8_lossy(&g.bytes).contains(SECRET),
                "{u} {what}: password link gave the file's bytes: {} {}",
                g.status,
                text(&g)
            );
        }
    }
    let wrong = put_bytes(&w, "anon", "POST", &format!("/api/public/{pw}"), b"pw=wrong").await;
    assert!(!String::from_utf8_lossy(&wrong.bytes).contains(SECRET), "a wrong password: {} {}", wrong.status, text(&wrong));
    let view_only = link(upload("view3b.csv").await, json!({"no_download": true})).await;
    for u in ["anon", "bob"] {
        let g = get(u, view_only.clone(), "/download").await;
        assert!(
            g.status == 403 && !String::from_utf8_lossy(&g.bytes).contains(SECRET),
            "{u}: download of a View-only link: {} {}",
            g.status,
            text(&g)
        );
    }
}

// ---------------------------------------------------------------- websockets

/// Opens a websocket to `path` on a real port: the handshake's first line and head, and the open
/// stream (usable when the first line says 101).
pub(crate) async fn socket(app: &Shared, path: &str, cookie: &str, extra: &str) -> (String, tokio::net::TcpStream) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let served = crate::router(app.clone()).into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, served).await });
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    let ck = if cookie.is_empty() { String::new() } else { format!("Cookie: {cookie}\r\n") };
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n{ck}{extra}\r\n"
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut b = [0u8; 1];
        tokio::time::timeout(Duration::from_secs(10), s.read_exact(&mut b)).await.expect("the handshake answers").expect("read");
        head.push(b[0]);
    }
    (String::from_utf8_lossy(&head).to_string(), s)
}

pub(crate) async fn send_text(s: &mut tokio::net::TcpStream, body: &[u8]) {
    use tokio::io::AsyncWriteExt;
    let mask = [1u8, 2, 3, 4];
    let mut frame = vec![0x81u8];
    if body.len() < 126 {
        frame.push(0x80 | body.len() as u8);
    } else {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(body.len() as u16).to_be_bytes());
    }
    frame.extend_from_slice(&mask);
    frame.extend(body.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    s.write_all(&frame).await.unwrap();
}

/// A handshake head without the values that differ per connection.
fn head_shape(head: &str) -> Vec<String> {
    head.lines()
        .filter(|l| !l.to_lowercase().starts_with("date:") && !l.to_lowercase().starts_with("sec-websocket-accept"))
        .map(str::to_string)
        .collect()
}

/// `GET /api/live` (a spreadsheet room) and `GET /api/folders/live` (folder watches) need a signed-in
/// person and a same-origin page; the file or folder asked for is judged per message, and a
/// stranger gets the same answer for a real one and a made-up one. (`/api/here`'s messages: here_tests.rs.)
#[tokio::test]
async fn access_sweep_websockets() {
    let w = world().await;
    let (file, fake_file) = w.fresh("file", "/api/files/{file}").await;
    for path in ["/api/live", "/api/folders/live", "/api/here"] {
        // Signed out, or with a made-up session: refused at the handshake, the same both ways.
        let (a, _) = socket(&w.app, path, "", "").await;
        let (b, _) = socket(&w.app, path, "x=nonsense", "").await;
        assert!(a.starts_with("HTTP/1.1 401") && head_shape(&a) == head_shape(&b), "{path}: signed out {a:?} vs nonsense {b:?}");
        // Another site's page can't open it with a signed-in person's cookie.
        let (c, _) = socket(&w.app, path, &w.ck["ann"], "Origin: https://evil.example\r\n").await;
        assert!(c.starts_with("HTTP/1.1 403"), "{path}: cross-site {c:?}");
        // A signed-in person is let in (positive control).
        let (d, _) = socket(&w.app, path, &w.ck["bob"], "").await;
        assert!(d.starts_with("HTTP/1.1 101"), "{path}: bob {d:?}");
    }
    // The room: vic (viewer) joins; bob (stranger) is told "no access", the same for a made-up id.
    let hello = |f: &str| {
        serde_json::to_vec(&starsheets_sync::ToServer::Hello {
            file: f.to_string(),
            build: "test".into(),
            client: "t1".into(),
            protocol: starsheets_sync::PROTOCOL,
            have: None,
            page: None,
            last: None,
        })
        .unwrap()
    };
    let first = |who: &'static str, f: String| {
        let w = &w;
        let hello = hello(&f);
        async move {
            let (head, mut s) = socket(&w.app, "/api/live", &w.ck[who], "").await;
            assert!(head.starts_with("HTTP/1.1 101"), "{who}: {head:?}");
            send_text(&mut s, &hello).await;
            tokio::time::timeout(Duration::from_secs(10), read_frame(&mut s)).await.expect("an answer").expect("a frame")
        }
    };
    let (vic, bob, bob_fake) = (first("vic", file.clone()).await, first("bob", file.clone()).await, first("bob", fake_file.clone()).await);
    assert_eq!(bob, bob_fake, "bob: a real file and a made-up one are answered differently");
    assert!(String::from_utf8_lossy(&bob.1).to_lowercase().contains("access"), "bob is told no access: {}", String::from_utf8_lossy(&bob.1));
    assert_ne!(vic, bob, "vic (a viewer) is let in, unlike bob");
    // Folder watches: a change in a shared folder reaches vic and not bob; a made-up folder is `live: []` for all.
    let (folder, fake_folder) = w.fresh("folder", "/api/folders").await;
    let watch = |who: &'static str, n: u64, p: String| {
        let w = &w;
        async move {
            let (head, mut s) = socket(&w.app, "/api/folders/live", &w.ck[who], "").await;
            assert!(head.starts_with("HTTP/1.1 101"), "{who}: {head:?}");
            send_text(&mut s, json!({"watch": [[n, p]]}).to_string().as_bytes()).await;
            let (op, b) = tokio::time::timeout(Duration::from_secs(10), read_frame(&mut s)).await.expect("an answer").expect("a frame");
            assert_eq!(op, 1);
            (s, String::from_utf8_lossy(&b).to_string())
        }
    };
    let (mut vic_s, vic_first) = watch("vic", 7, folder.clone()).await;
    let (mut bob_s, bob_first) = watch("bob", 8, folder.clone()).await;
    let (mut bob_fake_s, bob_fake_first) = watch("bob", 9, fake_folder.clone()).await;
    assert_eq!(
        (vic_first.as_str(), bob_first.as_str(), bob_fake_first.as_str()),
        (r#"{"live":[]}"#, r#"{"live":[]}"#, r#"{"live":[]}"#),
        "the first answers"
    );
    crate::folderlive::folder_changed(&w.app.store.root, &folder);
    assert_eq!(next_text(&mut vic_s, Duration::from_secs(5)).await, Some(json!({"changed": [7]})), "a viewer of the folder hears it");
    assert_eq!(next_text(&mut bob_s, Duration::from_millis(500)).await, None, "a stranger hears nothing of a real folder");
    crate::folderlive::folder_changed(&w.app.store.root, &fake_folder);
    assert_eq!(next_text(&mut bob_fake_s, Duration::from_millis(500)).await, None, "nor of a made-up one");
}

// ---------------------------------------------------------------- Locked

/// `POST /api/photos/locked/add` takes ids in its body: only the owner of a picture can lock it, and for
/// everybody else a real picture and a made-up one are answered alike.
#[tokio::test]
async fn access_sweep_locked_takes_only_my_own() {
    let w = world().await;
    let (real, fake) = w.fresh("file", "/api/photos/locked/add").await;
    let add = |who: &'static str, id: &str| {
        let (w, body) = (&w, json!({"files": [id]}).to_string());
        async move { put_bytes(w, who, "POST", "/api/photos/locked/add", body.as_bytes()).await }
    };
    for who in ["eve", "cam", "vic", "bob", "anon"] {
        let (a, b) = (add(who, &real).await, add(who, &fake).await);
        assert!(alike(&a, &b, [&real, &fake]), "{who}: {} {} vs {} {}", a.status, text(&a), b.status, text(&b));
        assert!(refused(&a) || a.json["changed"] == 0, "{who}: {} {}", a.status, text(&a));
        assert_eq!(who == "anon", a.status == 401, "{who}: {} {}", a.status, text(&a));
    }
    assert_eq!(w.go("vic", "GET", &format!("/api/files/{real}")).await.status, 200, "still where it was");
    let mine = add("ann", &real).await;
    assert_eq!((mine.status, mine.json["changed"].clone()), (200, json!(1)), "ann locks her own: {}", text(&mine));
}
