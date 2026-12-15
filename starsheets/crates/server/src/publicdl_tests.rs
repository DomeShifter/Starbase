//! Card 355 S3a2: public link downloads. A revoked token answers like a made-up one, locked /
//! private / Drive-only files are refused on every route, HEAD is GET without a body, the file's
//! bytes are read OUTSIDE the store lock (event-driven, no sleeps), and a file over 50 MB is not
//! shown (413). Through the real router.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use axum::http::header;
use serde_json::{Value, json};

use crate::Shared;
use crate::store::random_hex;
use crate::tests::{Got, owned, post, send};

const VIEWER: (&str, &str) = ("x-starbase-viewer", "1");
/// How long a test waits for an event before it fails with a named panic (never a pass-by-timeout).
const WAIT: Duration = Duration::from_secs(20);

/// A stop the file read reaches (see `hold`): the test learns the read has started and decides
/// when it goes on.
#[derive(Default)]
pub(crate) struct Gate {
    entered: (Mutex<bool>, Condvar),
    release: (Mutex<bool>, Condvar),
}

static GATES: Mutex<Vec<(String, Arc<Gate>)>> = Mutex::new(Vec::new());

/// Called by the file read for `rel` (tests only): waits at the gate registered for that file.
pub(crate) fn hold(rel: &str) {
    let gate = GATES.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(r, _)| r == rel).map(|(_, g)| g.clone());
    let Some(g) = gate else { return };
    *g.entered.0.lock().unwrap() = true;
    g.entered.1.notify_all();
    let (open, cv) = &g.release;
    let (_g, t) = cv.wait_timeout_while(open.lock().unwrap(), WAIT, |o| !*o).unwrap();
    assert!(!t.timed_out(), "TEST GATE: the read was never released");
}

/// The biggest single piece of a file's bytes held in memory at once, per file (see `chunk`).
static CHUNKS: Mutex<Vec<(String, usize, usize)>> = Mutex::new(Vec::new());

/// Called by the file read/stream for `rel` (tests only) with the size of each piece it holds.
pub(crate) fn chunk(rel: &str, n: usize) {
    let mut c = CHUNKS.lock().unwrap_or_else(|e| e.into_inner());
    match c.iter_mut().find(|(r, _, _)| r == rel) {
        Some(e) => {
            e.1 = e.1.max(n);
            e.2 += 1;
        }
        None => c.push((rel.to_string(), n, 1)),
    }
}

/// (largest piece, number of pieces) recorded for `rel`.
fn chunks_of(rel: &str) -> (usize, usize) {
    CHUNKS.lock().unwrap().iter().find(|(r, _, _)| r == rel).map_or((0, 0), |e| (e.1, e.2))
}

fn add_gate(rel: &str) -> Arc<Gate> {
    let g = Arc::new(Gate::default());
    GATES.lock().unwrap().push((rel.to_string(), g.clone()));
    g
}

fn release(g: &Gate) {
    *g.release.0.lock().unwrap() = true;
    g.release.1.notify_all();
}

async fn get(app: &Shared, ip: &str, method: &str, uri: &str, extra: &[(&str, &str)]) -> Got {
    send(app, ip, method, uri, "", extra, vec![]).await
}

async fn upload(app: &Shared, ip: &str, boss: &str, query: &str, bytes: &[u8]) -> String {
    let up = send(app, ip, "POST", &format!("/api/files?{query}&as_is=1"), boss, &[], bytes.to_vec()).await;
    assert_eq!(up.status, 201, "{query}: {:?}", up.json);
    up.json["id"].as_str().unwrap().to_string()
}

async fn link(app: &Shared, ip: &str, boss: &str, id: &str) -> String {
    let g = post(app, ip, &format!("/api/files/{id}/sharing"), boss, json!({ "public": { "on": true } })).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    g.json["public"]["token"].as_str().unwrap().to_string()
}

fn same(a: &Got, b: &Got, what: &str) {
    assert_eq!(a.status, b.status, "{what}: status");
    assert_eq!(a.bytes, b.bytes, "{what}: body");
    for h in [header::CONTENT_TYPE, header::CONTENT_DISPOSITION, header::CONTENT_SECURITY_POLICY, header::CACHE_CONTROL] {
        assert_eq!(a.headers.get(&h), b.headers.get(&h), "{what}: header {h}");
    }
}

const ROUTES: [&str; 5] = ["", "meta", "content", "download", "view"];

/// A revoked token and a made-up one answer byte for byte the same, on every route.
#[tokio::test]
async fn publicdl_a_revoked_token_answers_like_a_made_up_one() {
    let (app, ip, boss) = owned().await;
    let id = upload(&app, &ip, &boss, "name=Plan.docx", b"PLAN-BYTES").await;
    let token = link(&app, &ip, &boss, &id).await;
    assert_eq!(get(&app, &ip, "GET", &format!("/api/public/{token}/meta"), &[]).await.status, 200, "works before");
    assert_eq!(get(&app, &ip, "GET", &format!("/api/public/{token}/content"), &[VIEWER]).await.bytes, b"PLAN-BYTES");
    assert_eq!(post(&app, &ip, &format!("/api/files/{id}/sharing"), &boss, json!({"public": {"on": false}})).await.status, 200);
    let made_up = random_hex(16);
    assert_ne!(made_up, token);
    for what in ROUTES {
        for extra in [vec![], vec![VIEWER]] {
            let r = get(&app, &ip, "GET", &format!("/api/public/{token}/{what}"), &extra).await;
            let m = get(&app, &ip, "GET", &format!("/api/public/{made_up}/{what}"), &extra).await;
            assert_eq!(r.status, 404, "revoked /{what}");
            same(&r, &m, &format!("revoked vs made-up /{what} (viewer header: {})", !extra.is_empty()));
        }
    }
}

/// Locked, private (linked-folder) and Drive-only files are refused through meta, content and
/// download, and no byte of them (or their name) comes out.
#[tokio::test]
async fn publicdl_locked_private_and_drive_files_are_refused() {
    let (app, ip, boss) = owned().await;
    let check = |app: Shared, ip: String, token: String, secret: &'static str| async move {
        for (what, extra) in [("meta", vec![]), ("content", vec![VIEWER]), ("download", vec![]), ("", vec![])] {
            let g = get(&app, &ip, "GET", &format!("/api/public/{token}/{what}"), &extra).await;
            assert_eq!(g.status, 404, "{secret} /{what}: {}", String::from_utf8_lossy(&g.bytes));
            let text = String::from_utf8_lossy(&g.bytes);
            assert!(!text.contains(secret) && !text.contains("ZZNAME"), "{secret} /{what} leaks: {text}");
        }
    };
    // Locked: works first, then the file is locked.
    let id = upload(&app, &ip, &boss, "name=ZZNAME-locked.docx", b"ZZLOCKED-BYTES").await;
    let token = link(&app, &ip, &boss, &id).await;
    assert_eq!(get(&app, &ip, "GET", &format!("/api/public/{token}/content"), &[VIEWER]).await.bytes, b"ZZLOCKED-BYTES", "positive control");
    // (Locked takes pictures through its route; the store's own record is what the link checks.)
    app.store.save_json(&app.store.meta().join("locked.json"), &json!({"files": {id.clone(): "boss"}})).unwrap();
    assert!(crate::photos::locked::is_locked(&app.store, &id));
    check(app.clone(), ip.clone(), token, "ZZLOCKED-BYTES").await;
    // Private: a file in the account's linked-folder directory.
    let folder = format!("boss/{}/Library", crate::mounts::DIRECTORY);
    std::fs::create_dir_all(app.store.full(&folder)).unwrap();
    let path = crate::store::join(&folder, "ZZNAME-private.docx");
    std::fs::write(app.store.full(&path), b"ZZPRIVATE-BYTES").unwrap();
    let pid = app.store.give_id(&path);
    crate::publiclink::update(&app.store, &pid, &json!({"public": {"on": true}})).unwrap();
    let token = crate::publiclink::describe(&app.store, &pid)["token"].as_str().unwrap().to_string();
    check(app.clone(), ip.clone(), token, "ZZPRIVATE-BYTES").await;
    // Drive-only: a file inside a shared drive.
    let d = post(&app, &ip, "/api/drives", &boss, json!({"name": "ZZ drive"})).await;
    assert_eq!(d.status, 200, "drive: {:?}", d.json);
    let did = d.json["id"].as_str().unwrap().to_string();
    let fid = upload(&app, &ip, &boss, &format!("name=ZZNAME-drive.docx&folder=%2B{did}"), b"ZZDRIVE-BYTES").await;
    crate::publiclink::update(&app.store, &fid, &json!({"public": {"on": true}})).unwrap();
    let token = crate::publiclink::describe(&app.store, &fid)["token"].as_str().unwrap().to_string();
    check(app.clone(), ip.clone(), token, "ZZDRIVE-BYTES").await;
}

/// HEAD answers as GET does (status and headers) and carries no body.
#[tokio::test]
async fn publicdl_head_is_get_without_a_body() {
    let (app, ip, boss) = owned().await;
    let id = upload(&app, &ip, &boss, "name=Head.docx", b"HEAD-BYTES").await;
    let token = link(&app, &ip, &boss, &id).await;
    let gone = random_hex(16);
    for t in [token.as_str(), gone.as_str()] {
        for what in ROUTES {
            for extra in [vec![], vec![VIEWER]] {
                let uri = format!("/api/public/{t}/{what}");
                let g = get(&app, &ip, "GET", &uri, &extra).await;
                let h = get(&app, &ip, "HEAD", &uri, &extra).await;
                assert!(!g.bytes.is_empty(), "GET {uri} has a body");
                assert!(h.bytes.is_empty(), "HEAD {uri} carries a body: {} bytes", h.bytes.len());
                assert_eq!(g.status, h.status, "HEAD {uri} status");
                for name in [header::CONTENT_TYPE, header::CONTENT_DISPOSITION, header::CONTENT_SECURITY_POLICY] {
                    assert_eq!(g.headers.get(&name), h.headers.get(&name), "HEAD {uri} header {name}");
                }
            }
        }
    }
    assert_eq!(get(&app, &ip, "GET", &format!("/api/public/{token}/content"), &[VIEWER]).await.bytes, b"HEAD-BYTES");
}

/// The store lock is free while a public file's bytes are read: with the read stopped at its gate
/// the test takes the store lock (in another thread) and must get it. Content and download.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn publicdl_the_store_lock_is_not_held_while_bytes_stream() {
    let (app, ip, boss) = owned().await;
    for what in ["content", "download"] {
        let name = format!("Hold-{what}-{}.docx", random_hex(4));
        let id = upload(&app, &ip, &boss, &format!("name={name}"), b"HOLD-BYTES").await;
        let token = link(&app, &ip, &boss, &id).await;
        let rel = app.store.path_of(&id).unwrap().unwrap();
        let gate = add_gate(&rel);
        let (a2, ip2, uri) = (app.clone(), ip.clone(), format!("/api/public/{token}/{what}"));
        let req = tokio::spawn(async move { get(&a2, &ip2, "GET", &uri, &[VIEWER]).await });
        // Wait for the read to reach its gate.
        let g2 = gate.clone();
        let reached = tokio::task::spawn_blocking(move || {
            let (m, cv) = &g2.entered;
            !cv.wait_timeout_while(m.lock().unwrap(), WAIT, |e| !*e).unwrap().1.timed_out()
        })
        .await
        .unwrap();
        if !reached {
            release(&gate);
            panic!("TEST TIMEOUT: the public {what} read never started");
        }
        // The store lock must be free now.
        let (tx, rx) = std::sync::mpsc::channel();
        let lock = app.lock;
        std::thread::spawn(move || {
            let _g = lock.lock().unwrap_or_else(|e| e.into_inner());
            let _ = tx.send(());
        });
        let got = tokio::task::spawn_blocking(move || rx.recv_timeout(WAIT).is_ok()).await.unwrap();
        release(&gate);
        assert!(got, "STORE LOCK HELD while the public {what} bytes are read");
        let g = req.await.unwrap();
        assert_eq!(g.status, 200, "{what}");
        assert_eq!(g.bytes, b"HOLD-BYTES", "{what}");
    }
}

/// 50 MB: a file over it is not shown (413, the app says it is too big); at the limit it is.
#[tokio::test]
async fn publicdl_a_file_over_50_mb_is_not_shown() {
    const MAX: u64 = 50 * 1024 * 1024;
    let (app, ip, boss) = owned().await;
    let id = upload(&app, &ip, &boss, "name=Big.xlsx", b"BIG").await;
    let token = link(&app, &ip, &boss, &id).await;
    let rel = app.store.path_of(&id).unwrap().unwrap();
    let full = app.store.root.join(&rel);
    let grow = |n: u64| std::fs::OpenOptions::new().write(true).open(&full).unwrap().set_len(n).unwrap();
    let content = format!("/api/public/{token}/content");
    grow(MAX);
    let at = get(&app, &ip, "GET", &content, &[VIEWER]).await;
    assert_eq!((at.status, at.bytes.len() as u64), (200, MAX), "exactly 50 MB is shown");
    grow(MAX + 1);
    let over = get(&app, &ip, "GET", &content, &[VIEWER]).await;
    assert_eq!(over.status, 413, "{:?}", String::from_utf8_lossy(&over.bytes[..over.bytes.len().min(200)]));
    assert_eq!(over.json, json!({ "error": "This file is too big to show here." }));
    assert!(over.bytes.len() < 200, "no file bytes in the refusal");
    // meta still names the file and offers the download, which is not the preview.
    let meta = get(&app, &ip, "GET", &format!("/api/public/{token}/meta"), &[]).await;
    assert_eq!((meta.status, meta.json["download"].clone()), (200, Value::Bool(true)));
    let dl = get(&app, &ip, "GET", &format!("/api/public/{token}/download"), &[]).await;
    assert_eq!((dl.status, dl.bytes.len() as u64), (200, MAX + 1), "download is not the preview");
}

/// The file is opened under the store lock: if it is renamed away and another file takes its
/// place after the plan is made and before the bytes are read, the visitor gets the ORIGINAL
/// file or a refusal, never the new one. Content, download, view and the slide viewer.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn publicdl_a_file_swapped_after_the_plan_is_never_served() {
    let (app, ip, boss) = owned().await;
    let cases = [("docx", "content", "/content"), ("docx", "download", "/download"), ("txt", "view", "/view"), ("pptx", "deck", "/media/0")];
    for (ext, label, route) in cases {
        let name = format!("Swap-{label}-{}.{ext}", random_hex(4));
        let id = upload(&app, &ip, &boss, &format!("name={name}"), b"ORIGINAL-BYTES").await;
        let token = link(&app, &ip, &boss, &id).await;
        let rel = app.store.path_of(&id).unwrap().unwrap();
        let gate = add_gate(&rel);
        let (a2, ip2, uri) = (app.clone(), ip.clone(), format!("/api/public/{token}{route}"));
        let req = tokio::spawn(async move { get(&a2, &ip2, "GET", &uri, &[VIEWER]).await });
        let g2 = gate.clone();
        let reached = tokio::task::spawn_blocking(move || {
            let (m, cv) = &g2.entered;
            !cv.wait_timeout_while(m.lock().unwrap(), WAIT, |e| !*e).unwrap().1.timed_out()
        })
        .await
        .unwrap();
        if !reached {
            release(&gate);
            panic!("TEST TIMEOUT: the public {label} read never started");
        }
        // Swap: the original moves away, another file takes its path.
        let full = app.store.root.join(&rel);
        std::fs::rename(&full, full.with_extension("orig")).unwrap();
        std::fs::write(&full, b"SWAPPED-BYTES").unwrap();
        release(&gate);
        let g = req.await.unwrap();
        let text = String::from_utf8_lossy(&g.bytes).to_string();
        assert!(!text.contains("SWAPPED-BYTES"), "{label}: the swapped file was served: {text}");
        if g.status == 200 && label != "deck" {
            assert_eq!(g.bytes, b"ORIGINAL-BYTES", "{label}: neither the original nor a refusal");
        }
        assert_ne!(g.status, 500, "{label}: {text}");
    }
}

/// Downloads stream: a 64 MB (sparse) file arrives whole, with its Content-Length, and no more
/// than a small piece of it is ever held in memory at once (office and plain files).
#[tokio::test]
async fn publicdl_a_big_download_streams_in_small_pieces() {
    const SIZE: u64 = 64 * 1024 * 1024;
    let (app, ip, boss) = owned().await;
    for name in ["Big.xlsx", "Big.bin"] {
        let id = upload(&app, &ip, &boss, &format!("name={name}"), b"BIG").await;
        let token = link(&app, &ip, &boss, &id).await;
        let rel = app.store.path_of(&id).unwrap().unwrap();
        std::fs::OpenOptions::new().write(true).open(app.store.root.join(&rel)).unwrap().set_len(SIZE).unwrap();
        let dl = get(&app, &ip, "GET", &format!("/api/public/{token}/download"), &[]).await;
        assert_eq!((dl.status, dl.bytes.len() as u64), (200, SIZE), "{name}");
        assert_eq!(dl.headers.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()), Some(SIZE.to_string().as_str()), "{name}: content-length");
        assert!(dl.headers.get(header::CONTENT_DISPOSITION).is_some_and(|v| v.to_str().unwrap().starts_with("attachment")), "{name}");
        let (biggest, pieces) = chunks_of(&rel);
        assert!(biggest <= 1024 * 1024, "{name}: {biggest} bytes held in memory in one piece");
        assert!(pieces >= 64, "{name}: only {pieces} pieces: not streamed");
    }
}

/// The slide viewer over 50 MB answers 413 (like content/view), not 415.
#[tokio::test]
async fn publicdl_the_slide_viewer_over_50_mb_answers_413() {
    const MAX: u64 = 50 * 1024 * 1024;
    let (app, ip, boss) = owned().await;
    let id = upload(&app, &ip, &boss, "name=Deck.pptx", b"DECK").await;
    let token = link(&app, &ip, &boss, &id).await;
    let rel = app.store.path_of(&id).unwrap().unwrap();
    std::fs::OpenOptions::new().write(true).open(app.store.root.join(&rel)).unwrap().set_len(MAX + 1).unwrap();
    for what in ["", "media/0"] {
        let g = get(&app, &ip, "GET", &format!("/api/public/{token}/{what}"), &[]).await;
        assert_eq!(g.status, 413, "/{what}: {}", String::from_utf8_lossy(&g.bytes[..g.bytes.len().min(200)]));
        assert!(String::from_utf8_lossy(&g.bytes).contains("This file is too big to show here."), "/{what}");
    }
}
