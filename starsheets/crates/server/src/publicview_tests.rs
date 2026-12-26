//! Card 355 S3a: a public link opens the app's read-only viewer. The viewer's server side through
//! the real routes: the token reaches only its own file, a link turned off/expired/binned/given a
//! new password stops at the very next request, the token is never logged, the app page gets a
//! strict CSP, nothing on a public path writes, `content` needs the viewer's header, View only
//! refuses the download, and wrong passwords per link are limited.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use axum::http::header;
use serde_json::{Value, json};

use crate::Shared;
use crate::store::random_hex;
use crate::tests::{Got, post, send};

const VIEWER: (&str, &str) = ("x-starbase-viewer", "1");
/// A public .pptx link gives the file when View only is off (spec Q2, waiting on James).
const SLIDES_DOWNLOAD: bool = true;

/// A web-app folder with the three apps' pages (as the Starbase image has them).
fn site() -> std::path::PathBuf {
    let site = crate::testapp::temp_folder("starsheets-pvsite");
    for dir in ["", "docs", "slides"] {
        std::fs::create_dir_all(site.join(dir)).unwrap();
        std::fs::write(site.join(dir).join("index.html"), format!("app {dir}")).unwrap();
    }
    site
}

/// A server (with the web apps unless `with_site` is false) and its signed-in owner.
async fn server(with_site: bool) -> (Shared, String, String) {
    let mut t = crate::testapp::TestApp::new().named("publicview");
    if with_site {
        t = t.site(site());
    }
    let app = t.build();
    let ip = format!("10.55.{}.{}", u8::from_str_radix(&random_hex(1), 16).unwrap(), u8::from_str_radix(&random_hex(1), 16).unwrap());
    let code = crate::auth::setup_code(&app.store);
    let g = post(&app, &ip, "/api/setup", "", json!({"code": code, "username": "boss", "name": "Boss", "password": "bosspassword"})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let boss = crate::tests::cookie_of(&g);
    (app, ip, boss)
}

/// Uploads `name` with `bytes` and turns its public link on with `public`: (file id, token).
async fn linked(app: &Shared, ip: &str, boss: &str, name: &str, bytes: &[u8], public: Value) -> (String, String) {
    let up = send(app, ip, "POST", &format!("/api/files?name={name}&as_is=1"), boss, &[], bytes.to_vec()).await;
    assert_eq!(up.status, 201, "{name}: {:?}", up.json);
    let id = up.json["id"].as_str().unwrap().to_string();
    let token = set_link(app, ip, boss, &id, public).await;
    (id, token)
}

async fn set_link(app: &Shared, ip: &str, boss: &str, id: &str, public: Value) -> String {
    let mut p = json!({ "on": true });
    p.as_object_mut().unwrap().extend(public.as_object().unwrap().clone());
    let g = post(app, ip, &format!("/api/files/{id}/sharing"), boss, json!({ "public": p })).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    g.json["public"]["token"].as_str().unwrap_or_default().to_string()
}

async fn get(app: &Shared, ip: &str, uri: &str, cookie: &str, extra: &[(&str, &str)]) -> Got {
    send(app, ip, "GET", uri, cookie, extra, vec![]).await
}

fn hdr(g: &Got, name: header::HeaderName) -> String {
    g.headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("").to_string()
}

/// A JSON refusal with this code (the viewer reads JSON, never the HTML page).
fn json_error(g: &Got, code: u16, what: &str) {
    assert_eq!(g.status, code, "{what}: {:?}", String::from_utf8_lossy(&g.bytes));
    assert_eq!(hdr(g, header::CONTENT_TYPE), "application/json", "{what}");
    assert!(g.json["error"].as_str().is_some_and(|e| !e.is_empty()), "{what}: {:?}", g.json);
}

async fn unlock(app: &Shared, ip: &str, token: &str, pw: &str) -> Got {
    let form = [("content-type", "application/x-www-form-urlencoded")];
    send(app, ip, "POST", &format!("/api/public/{token}"), "", &form, format!("pw={pw}").into_bytes()).await
}

/// T1: A's token never returns B's bytes, whatever is added to the address or headers.
#[tokio::test]
async fn publicview_a_token_reaches_only_its_own_file() {
    let (app, ip, boss) = server(true).await;
    let (_a, ta) = linked(&app, &ip, &boss, "A.xlsx", b"AAAA-sheet", json!({})).await;
    let (b, tb) = linked(&app, &ip, &boss, "B.xlsx", b"BBBB-secret", json!({})).await;
    // Positive control: B's own link does give B's bytes, so the read below can see them.
    assert_eq!(get(&app, &ip, &format!("/api/public/{tb}/content"), "", &[VIEWER]).await.bytes, b"BBBB-secret");
    assert_eq!(get(&app, &ip, &format!("/api/public/{ta}/content"), "", &[VIEWER]).await.bytes, b"AAAA-sheet");
    for uri in [
        format!("/api/public/{ta}/content?file={b}"),
        format!("/api/public/{ta}/content/{b}"),
        format!("/api/public/{ta}/meta/../{b}"),
        format!("/api/public/{ta}/content%2F{b}"),
        format!("/api/public/{ta}/download?file={b}"),
        format!("/api/public/{ta}/download/{b}"),
        format!("/api/public/{b}/content"),
        format!("/api/public/{b}"),
    ] {
        for extra in [vec![VIEWER], vec![VIEWER, ("x-file", b.as_str())]] {
            let g = get(&app, &ip, &uri, "", &extra).await;
            assert!(!String::from_utf8_lossy(&g.bytes).contains("BBBB"), "{uri}: B's bytes");
            // Card 515: an address with `..` in it is refused at the door.
            let no = if uri.contains("/../") { 400 } else { 404 };
            assert!(g.status == no || g.bytes == b"AAAA-sheet", "{uri}: {} {:?}", g.status, String::from_utf8_lossy(&g.bytes));
        }
    }
    // A third sub-path does not exist.
    for what in ["secrets", "versions", "history", "comments", "people"] {
        assert_eq!(get(&app, &ip, &format!("/api/public/{ta}/{what}"), "", &[VIEWER]).await.status, 404, "{what}");
    }
}

/// T2 + 4a: off, expired, binned, new password: the very next meta/content/download stops, and the
/// viewer's routes say so in JSON.
#[tokio::test]
async fn publicview_off_expired_binned_or_new_password_stop_at_once() {
    let (app, ip, boss) = server(true).await;
    let (id, t) = linked(&app, &ip, &boss, "Plan.docx", b"DOCX-BYTES", json!({})).await;
    let content = |t: &str| format!("/api/public/{t}/content");
    assert_eq!(get(&app, &ip, &format!("/api/public/{t}/meta"), "", &[]).await.status, 200, "works first");
    assert_eq!(get(&app, &ip, &content(&t), "", &[VIEWER]).await.bytes, b"DOCX-BYTES");
    // Off.
    assert_eq!(post(&app, &ip, &format!("/api/files/{id}/sharing"), &boss, json!({"public": {"on": false}})).await.status, 200);
    json_error(&get(&app, &ip, &format!("/api/public/{t}/meta"), "", &[]).await, 404, "off meta");
    json_error(&get(&app, &ip, &content(&t), "", &[VIEWER]).await, 404, "off content");
    assert_eq!(get(&app, &ip, &format!("/api/public/{t}/download"), "", &[]).await.status, 404, "off download");
    // Expired.
    let t = set_link(&app, &ip, &boss, &id, json!({})).await;
    assert_eq!(get(&app, &ip, &format!("/api/public/{t}/meta"), "", &[]).await.status, 200, "on again");
    set_link(&app, &ip, &boss, &id, json!({"expires": "2001-02-03"})).await;
    json_error(&get(&app, &ip, &format!("/api/public/{t}/meta"), "", &[]).await, 410, "expired meta");
    json_error(&get(&app, &ip, &content(&t), "", &[VIEWER]).await, 410, "expired content");
    assert_eq!(get(&app, &ip, &format!("/api/public/{t}/download"), "", &[]).await.status, 410, "expired download");
    // A password: no cookie = 401 JSON; unlocked = works; a new password ends the old cookie.
    set_link(&app, &ip, &boss, &id, json!({"expires": "", "password": "first-password"})).await;
    json_error(&get(&app, &ip, &format!("/api/public/{t}/meta"), "", &[]).await, 401, "password meta");
    json_error(&get(&app, &ip, &content(&t), "", &[VIEWER]).await, 401, "password content");
    let ok = unlock(&app, &ip, &t, "first-password").await;
    assert_eq!(ok.status, 303);
    let cookie = crate::tests::cookie_of(&ok);
    assert_eq!(get(&app, &ip, &content(&t), &cookie, &[VIEWER]).await.bytes, b"DOCX-BYTES", "unlocked");
    set_link(&app, &ip, &boss, &id, json!({"password": "second-password"})).await;
    json_error(&get(&app, &ip, &format!("/api/public/{t}/meta"), &cookie, &[]).await, 401, "new password meta");
    json_error(&get(&app, &ip, &content(&t), &cookie, &[VIEWER]).await, 401, "new password content");
    // Binned.
    set_link(&app, &ip, &boss, &id, json!({"password": ""})).await;
    assert_eq!(get(&app, &ip, &content(&t), "", &[VIEWER]).await.bytes, b"DOCX-BYTES", "open again");
    assert!(send(&app, &ip, "DELETE", &format!("/api/files/{id}"), &boss, &[], vec![]).await.status < 300);
    let g = get(&app, &ip, &content(&t), "", &[VIEWER]).await;
    assert_ne!(g.bytes, b"DOCX-BYTES", "binned file still served");
    json_error(&g, 404, "binned content");
    json_error(&get(&app, &ip, &format!("/api/public/{t}/meta"), "", &[]).await, 404, "binned meta");
}

/// A password checked while the owner changes it: the old password never unlocks (unlock_finish
/// re-checks under the lock; a late "right" for the old hash is refused).
#[tokio::test]
async fn publicview_password_changed_during_the_check_is_refused() {
    let (app, ip, boss) = server(true).await;
    let (id, t) = linked(&app, &ip, &boss, "Talk.pptx", b"PPTX", json!({"password": "old-password"})).await;
    let crate::publiclink::Unlock::Check(hash) = crate::publiclink::unlock_start(&app.store, &t) else { panic!("no check") };
    assert!(crate::auth::verify("old-password", Some(&hash)));
    set_link(&app, &ip, &boss, &id, json!({"password": "new-password"})).await;
    let r = crate::publiclink::unlock_finish(&app.store, &t, &hash, true);
    assert!(r.set_cookie.is_none() && r.code == 401, "old password unlocked a changed link: {}", r.code);
    // Positive control: the same call with the current hash does unlock.
    let crate::publiclink::Unlock::Check(now) = crate::publiclink::unlock_start(&app.store, &t) else { panic!("no check") };
    assert!(crate::publiclink::unlock_finish(&app.store, &t, &now, true).set_cookie.is_some());
    // Turned off during the check: nothing unlocked.
    post(&app, &ip, &format!("/api/files/{id}/sharing"), &boss, json!({"public": {"on": false}})).await;
    let r = crate::publiclink::unlock_finish(&app.store, &t, &now, true);
    assert!(r.set_cookie.is_none() && r.code == 404, "{}", r.code);
}

/// T3: the server's request log never holds the token.
#[tokio::test]
async fn publicview_no_token_in_the_log() {
    let (app, ip, boss) = server(true).await;
    let (_, t) = linked(&app, &ip, &boss, "Log.xlsx", b"LOGBYTES", json!({})).await;
    for (what, extra) in [("", vec![]), ("meta", vec![]), ("content", vec![VIEWER]), ("download", vec![])] {
        let g = get(&app, &ip, &format!("/api/public/{t}/{what}"), "", &extra).await;
        assert!(g.status < 400, "{what}: {}", g.status);
    }
    let lines = crate::lockstat::TEST_LINES.lock().unwrap().clone();
    assert!(lines.iter().any(|l| l.starts_with("req GET /api/public ")), "positive control: the public requests were logged");
    assert!(lines.iter().all(|l| !l.contains(&t)), "a log line holds the token");
}

/// T4: the link opens the app's viewer with the token only after `#`; that page has the strict
/// CSP, the editor's page does not; without the web app, today's page.
#[tokio::test]
async fn publicview_the_link_opens_the_app_with_the_token_after_the_hash() {
    let (app, ip, boss) = server(true).await;
    for (name, to) in [("Plan.docx", "/docs/"), ("Sums.xlsx", "/"), ("Talk.pptx", "/slides/")] {
        let (_, t) = linked(&app, &ip, &boss, name, b"BYTES", json!({"no_download": true})).await;
        let g = get(&app, &ip, &format!("/api/public/{t}"), "", &[]).await;
        assert_eq!(g.status, 303, "{name}");
        let loc = hdr(&g, header::LOCATION);
        assert_eq!(loc, format!("{to}?view=public#pl={t}"), "{name}");
        assert!(!loc.split('#').next().unwrap().contains(&t), "{name}: token before the #");
        assert_eq!(hdr(&g, header::CACHE_CONTROL), "no-store");
        assert_eq!(hdr(&g, header::REFERRER_POLICY), "same-origin");
        // The app page it goes to.
        let page = get(&app, &ip, &format!("{to}?view=public"), "", &[]).await;
        assert_eq!(page.status, 200, "{to}");
        let csp = hdr(&page, header::CONTENT_SECURITY_POLICY);
        for part in [
            "connect-src 'self'",
            "img-src 'self' data: blob:",
            "frame-src 'none'",
            "form-action 'none'",
            "frame-ancestors 'none'",
            "base-uri 'self'",
        ] {
            assert!(csp.contains(part), "{to}: {part} missing from {csp}");
        }
        assert_eq!(hdr(&page, header::REFERRER_POLICY), "same-origin");
        // The editor's own page is unchanged.
        let editor = get(&app, &ip, to, "", &[]).await;
        assert_eq!(editor.status, 200);
        assert!(!hdr(&editor, header::CONTENT_SECURITY_POLICY).contains("connect-src"), "{to}: the editor got the viewer's CSP");
    }
    // A server without the web app: today's page, no redirect.
    let (app, ip, boss) = server(false).await;
    let (_, t) = linked(&app, &ip, &boss, "Plan.docx", b"BYTES", json!({})).await;
    let g = get(&app, &ip, &format!("/api/public/{t}"), "", &[]).await;
    assert_eq!(g.status, 200);
    assert!(hdr(&g, header::LOCATION).is_empty() && String::from_utf8_lossy(&g.bytes).contains("Download"));
}

/// T5: nothing on a public path writes; a signed-in owner's cookie changes no answer; `meta` has
/// exactly name, app, download.
#[tokio::test]
async fn publicview_no_writes_and_a_session_changes_nothing() {
    let (app, ip, boss) = server(true).await;
    let (id, t) = linked(&app, &ip, &boss, "Sums.xlsx", b"ORIGINAL", json!({})).await;
    let links_before = std::fs::read(app.store.meta().join("publiclinks.json")).unwrap();
    for method in ["POST", "PUT", "DELETE", "PATCH"] {
        for what in ["meta", "content", "download", "view", "x"] {
            let g = send(&app, &ip, method, &format!("/api/public/{t}/{what}"), "", &[VIEWER], b"CHANGED".to_vec()).await;
            assert_eq!(g.status, 405, "{method} {what}");
        }
        if method != "POST" {
            assert_eq!(send(&app, &ip, method, &format!("/api/public/{t}"), "", &[], b"CHANGED".to_vec()).await.status, 405, "{method}");
        }
    }
    assert_eq!(get(&app, &ip, &format!("/api/files/{id}"), &boss, &[]).await.bytes, b"ORIGINAL", "the file changed");
    assert_eq!(std::fs::read(app.store.meta().join("publiclinks.json")).unwrap(), links_before, "the link changed");
    // Signed out and signed in as the owner: the same answers, no cookie set.
    for (what, extra) in [("", vec![]), ("meta", vec![]), ("content", vec![VIEWER]), ("content", vec![]), ("download", vec![]), ("y", vec![])] {
        let uri = format!("/api/public/{t}/{what}");
        let (out, owner) = (get(&app, &ip, &uri, "", &extra).await, get(&app, &ip, &uri, &boss, &extra).await);
        assert_eq!((out.status, &out.bytes), (owner.status, &owner.bytes), "{what}");
        for h in [header::CONTENT_TYPE, header::LOCATION, header::CONTENT_DISPOSITION] {
            assert_eq!(hdr(&out, h.clone()), hdr(&owner, h), "{what}");
        }
        assert!(owner.headers.get(header::SET_COOKIE).is_none(), "{what}: a cookie set");
        assert!(!String::from_utf8_lossy(&owner.bytes).contains(boss.split('=').nth(1).unwrap_or("-")), "{what}: session echoed");
    }
    let meta = get(&app, &ip, &format!("/api/public/{t}/meta"), "", &[]).await;
    let mut keys: Vec<&str> = meta.json.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["app", "download", "name"], "{:?}", meta.json);
    assert_eq!(meta.json, json!({"name": "Sums.xlsx", "app": "sheets", "download": true}));
    assert!(!meta.bytes.windows(id.len()).any(|w| w == id.as_bytes()), "file id in meta");
}

/// T6: ten wrong passwords, then 429 for that link only (the right one waits too).
#[tokio::test]
async fn publicview_wrong_passwords_are_limited_per_link() {
    let (app, ip, boss) = server(true).await;
    let (_, x) = linked(&app, &ip, &boss, "X.docx", b"X", json!({"password": "right-x-pass"})).await;
    let (_, y) = linked(&app, &ip, &boss, "Y.docx", b"Y", json!({"password": "right-y-pass"})).await;
    for i in 0..10 {
        assert_eq!(unlock(&app, &ip, &x, "wrong").await.status, 401, "try {i}");
    }
    assert_eq!(unlock(&app, &ip, &x, "wrong").await.status, 429, "11th wrong");
    let right = unlock(&app, &ip, &x, "right-x-pass").await;
    assert_eq!(right.status, 429, "the right one waits too");
    assert!(right.headers.get(header::SET_COOKIE).is_none());
    // Another link is not touched.
    assert_eq!(unlock(&app, &ip, &y, "wrong").await.status, 401);
    assert_eq!(unlock(&app, &ip, &y, "right-y-pass").await.status, 303);
}

/// T7/T8: `content` only with the viewer's header and never as an attachment; View only refuses
/// the download for all three kinds; otherwise the download is the file (.pptx too).
#[tokio::test]
async fn publicview_content_needs_the_header_and_download_follows_view_only() {
    let (app, ip, boss) = server(true).await;
    for (name, bytes) in [("V.xlsx", b"VX".as_slice()), ("V.docx", b"VD"), ("V.pptx", b"VP")] {
        let (id, t) = linked(&app, &ip, &boss, name, bytes, json!({"no_download": true})).await;
        let url = format!("/api/public/{t}/content");
        json_error(&get(&app, &ip, &url, "", &[]).await, 403, "no header");
        json_error(&get(&app, &ip, &url, "", &[("x-starbase-viewer", "0")]).await, 403, "header not 1");
        let g = get(&app, &ip, &url, "", &[VIEWER]).await;
        assert_eq!((g.status, g.bytes.as_slice()), (200, bytes), "{name}");
        assert!(g.headers.get(header::CONTENT_DISPOSITION).is_none(), "{name}: content is an attachment");
        assert_eq!(hdr(&g, header::CACHE_CONTROL), "no-store");
        assert_eq!(get(&app, &ip, &format!("/api/public/{t}/meta"), "", &[]).await.json["download"], false);
        let dl = get(&app, &ip, &format!("/api/public/{t}/download"), "", &[]).await;
        assert_eq!(dl.status, 403, "{name}: view only download");
        assert_ne!(dl.bytes, bytes);
        // View only off.
        set_link(&app, &ip, &boss, &id, json!({"no_download": false})).await;
        let may = SLIDES_DOWNLOAD || !name.ends_with(".pptx");
        assert_eq!(get(&app, &ip, &format!("/api/public/{t}/meta"), "", &[]).await.json["download"], may, "{name}");
        let dl = get(&app, &ip, &format!("/api/public/{t}/download"), "", &[]).await;
        if may {
            assert_eq!((dl.status, dl.bytes.as_slice()), (200, bytes), "{name}");
            assert!(hdr(&dl, header::CONTENT_DISPOSITION).starts_with("attachment"), "{name}");
        } else {
            assert_eq!(dl.status, 403, "{name}: a presentation is never handed out");
            assert_ne!(dl.bytes, bytes);
        }
    }
}

/// T9: other kinds of file answer as before: no redirect, no viewer routes.
#[tokio::test]
async fn publicview_other_kinds_are_unchanged() {
    let (app, ip, boss) = server(true).await;
    for (name, bytes) in [("Data.csv", b"a,b".as_slice()), ("Pic.png", b"PNGDATA")] {
        let (_, t) = linked(&app, &ip, &boss, name, bytes, json!({})).await;
        let g = get(&app, &ip, &format!("/api/public/{t}"), "", &[]).await;
        assert_eq!(g.status, 200, "{name}");
        assert!(hdr(&g, header::LOCATION).is_empty() && String::from_utf8_lossy(&g.bytes).contains("/view"), "{name}");
        assert_eq!(get(&app, &ip, &format!("/api/public/{t}/view"), "", &[]).await.bytes, bytes, "{name}");
        json_error(&get(&app, &ip, &format!("/api/public/{t}/meta"), "", &[]).await, 404, name);
        json_error(&get(&app, &ip, &format!("/api/public/{t}/content"), "", &[VIEWER]).await, 404, name);
    }
}

/// Card 640: who saved the file last is for people signed in who may open it, never for a public page.
#[tokio::test(flavor = "multi_thread")]
async fn publicview_never_says_who_saved_the_file() {
    let (app, ip, boss) = server(true).await;
    let (id, token) = linked(&app, &ip, &boss, "Plan.docx", b"PK-plan", json!({})).await;
    let own = get(&app, &ip, &format!("/api/files/{id}"), &boss, &[]).await;
    assert!(own.headers.get("x-last-save").is_some_and(|v| v.to_str().unwrap().contains("Boss")), "control: the owner is told");
    for path in [
        format!("/api/public/{token}"),
        format!("/api/public/{token}/meta"),
        format!("/api/public/{token}/content"),
        format!("/api/public/{token}/download"),
        format!("/api/files/{id}"),
    ] {
        // Also with the owner's own cookie beside it: the page is the public one all the same.
        for cookie in ["", boss.as_str()] {
            if !cookie.is_empty() && path.starts_with("/api/files") {
                continue;
            }
            let g = get(&app, &ip, &path, cookie, &[VIEWER]).await;
            assert!(g.headers.get("x-last-save").is_none(), "{path}");
            for name in ["Boss", "boss", "last_save"] {
                assert!(!String::from_utf8_lossy(&g.bytes).contains(name), "{path} names {name}");
            }
        }
    }
    assert_eq!(get(&app, &ip, &format!("/api/public/{token}/content"), "", &[VIEWER]).await.status, 200, "control: the page is there");
}
