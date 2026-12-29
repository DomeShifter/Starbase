use super::*;
use std::net::SocketAddr;
use tower::ServiceExt;

/// Card 305: closing or refreshing a new, untouched file's tab must not delete it, so no app
/// page sends a discard on pagehide (a refresh fires pagehide too), and Drive no longer hands
/// the new tab the `fresh`/`was` it needed for that.
#[test]
fn no_app_page_discards_a_new_file_when_its_tab_closes_or_refreshes() {
    let pages = [
        ("sheets", include_str!("../../../app/index.html")),
        ("docs", include_str!("../../../../stardocs/app/index.html")),
        ("slides", include_str!("../../../../slides/app/index.html")),
    ];
    for (app, html) in pages {
        assert!(!html.contains("/discard"), "{app}: index.html still asks the server to discard the file");
        assert!(!html.contains("pagehide"), "{app}: index.html still acts on pagehide");
    }
    let store = include_str!("../../../app/src/store.rs");
    assert!(!store.contains("&fresh="), "Drive still opens a new file with &fresh=");
}

#[tokio::test]
async fn versioned_dictionary_urls_are_cached_for_good_and_plain_ones_still_work() {
    let dir = std::env::temp_dir().join(format!("sb-spell-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("spell/en-gb")).unwrap();
    std::fs::write(dir.join("spell/en-gb/spelling.dic"), "1\nword\n").unwrap();
    let h = HeaderMap::new();
    let v = serve_site(&dir, "/spell/0123456789abcdef/en-gb/spelling.dic", None, &h).await;
    assert_eq!(v.status(), 200);
    assert_eq!(v.headers()[header::CACHE_CONTROL], "public, max-age=31536000, immutable");
    let plain = serve_site(&dir, "/spell/en-gb/spelling.dic", None, &h).await;
    assert_eq!(plain.status(), 200);
    assert_eq!(plain.headers()[header::CACHE_CONTROL], "no-cache");

    // The pre-compressed copies (precompress.sh makes .br and .gz of each .dic/.aff) are
    // served when the browser accepts them, under the versioned URL too; otherwise plain.
    std::fs::write(dir.join("spell/en-gb/spelling.dic.br"), b"brotlied").unwrap();
    std::fs::write(dir.join("spell/en-gb/spelling.dic.gz"), b"zipped").unwrap();
    let mut ae = HeaderMap::new();
    ae.insert(header::ACCEPT_ENCODING, "gzip, br".parse().unwrap());
    for url in ["/spell/0123456789abcdef/en-gb/spelling.dic", "/spell/en-gb/spelling.dic"] {
        let r = serve_site(&dir, url, None, &ae).await;
        assert_eq!(r.headers()[header::CONTENT_ENCODING], "br", "{url}");
        assert_eq!(r.headers()[header::VARY], "Accept-Encoding");
        assert_eq!(r.headers()[header::CONTENT_LENGTH], "8");
        assert_eq!(axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap().as_ref(), b"brotlied");
        let r = serve_site(&dir, url, None, &h).await;
        assert!(r.headers().get(header::CONTENT_ENCODING).is_none(), "{url}");
        assert_eq!(r.headers()[header::VARY], "Accept-Encoding");
        assert_eq!(axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap().as_ref(), b"1\nword\n");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_redirect_a_header_cant_hold_goes_home_instead_of_panicking() {
    // A line break can't be in a header ("/é" can, as raw bytes; safe_next refuses both).
    let r = see_other("/a\nb", &["a=b".into()]);
    assert_eq!((r.status().as_u16(), &r.headers()[header::LOCATION]), (303, &header::HeaderValue::from_static("/")));
    assert_eq!(r.headers()[header::SET_COOKIE], "a=b");
    assert_eq!(see_other("/docs/?file=1", &[]).headers()[header::LOCATION], "/docs/?file=1");
}

#[test]
fn settings_take_the_new_name_and_the_old_one() {
    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
    }
    let old = env(&[("STARSHEETS_PASSWORD", "old")]);
    assert_eq!(setting_from("STARBASE_PASSWORD", &old).as_deref(), Some("old"), "the old name still works");
    let both = env(&[("STARSHEETS_PASSWORD", "old"), ("STARBASE_PASSWORD", "new")]);
    assert_eq!(setting_from("STARBASE_PASSWORD", &both).as_deref(), Some("new"), "the new name wins");
    assert_eq!(setting_from("STARSHEETS_PASSWORD", &both).as_deref(), Some("new"), "either name asks for the same setting");
    assert_eq!(setting_from("PORT", env(&[("PORT", "1")])).as_deref(), Some("1"), "other names are read as they are");
    assert_eq!(setting_from("STARBASE_AUTH", &both), None);
}

/// pub(crate) for place_tests.rs (card 310: the sign-in-off route).
pub(crate) fn app(auth: bool) -> Shared {
    crate::testapp::TestApp::new().named("main").auth(auth).build()
}

/// A made-up address per call site, so the try limits of one test don't touch another's.
pub(crate) fn address() -> String {
    let r = store::random_hex(3);
    let b = |i: usize| u8::from_str_radix(&r[i..i + 2], 16).unwrap();
    format!("10.{}.{}.{}", b(0), b(2), b(4))
}

/// A made-up username per call, as `address()` is for addresses. The wrong-try limit
/// (`login-user:<name>`) is one table for the whole test process, so a test that COUNTS wrong
/// tries, or asks every route there is, must use a name no other test uses
/// (`try_limit_names_tests.rs` checks that it does).
pub(crate) fn fresh_user(prefix: &str) -> String {
    let name = format!("{prefix}{}", store::random_hex(6));
    FRESH.lock().unwrap_or_else(|e| e.into_inner()).insert(name.clone());
    name
}

/// Every name `fresh_user` gave out.
static FRESH: std::sync::Mutex<std::collections::BTreeSet<String>> = std::sync::Mutex::new(std::collections::BTreeSet::new());

pub(crate) fn is_fresh(name: &str) -> bool {
    FRESH.lock().unwrap_or_else(|e| e.into_inner()).contains(name)
}

pub(crate) struct Got {
    pub(crate) status: u16,
    pub(crate) headers: HeaderMap,
    pub(crate) json: Value,
    pub(crate) bytes: Vec<u8>,
}

pub(crate) async fn send(app: &Shared, ip: &str, method: &str, uri: &str, cookie: &str, extra: &[(&str, &str)], body: Vec<u8>) -> Got {
    let mut b = axum::http::Request::builder().method(method).uri(uri).header(header::HOST, "192.168.1.5:8080");
    if !cookie.is_empty() {
        b = b.header(header::COOKIE, cookie);
    }
    for (k, v) in extra {
        b = b.header(*k, *v);
    }
    let mut req = b.body(Body::from(body)).unwrap();
    req.extensions_mut().insert(axum::extract::ConnectInfo(SocketAddr::new(ip.parse().unwrap(), 50000)));
    let resp = router(app.clone()).oneshot(req).await.unwrap();
    let status = resp.status().as_u16();
    let headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    Got { status, headers, json: serde_json::from_slice(&bytes).unwrap_or(Value::Null), bytes: bytes.to_vec() }
}

pub(crate) async fn post(app: &Shared, ip: &str, uri: &str, cookie: &str, v: Value) -> Got {
    send(app, ip, "POST", uri, cookie, &[], serde_json::to_vec(&v).unwrap()).await
}

pub(crate) fn cookie_of(g: &Got) -> String {
    g.headers.get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).unwrap_or("").split(';').next().unwrap_or("").to_string()
}

/// A server with its owner ("boss"), signed in: (app, address, owner's cookie).
pub(crate) async fn owned() -> (Shared, String, String) {
    owned_as("boss").await
}

/// [`owned`], its owner called `name` (a `fresh_user` for a test that uses up their tries).
pub(crate) async fn owned_as(name: &str) -> (Shared, String, String) {
    let app = app(true);
    let ip = address();
    let code = auth::setup_code(&app.store);
    let g = post(&app, &ip, "/api/setup", "", json!({"code": code, "username": name, "name": "Boss", "password": "bosspassword"})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    (app, ip, cookie_of(&g))
}

/// The code for a fixed 30-second step. A test takes `base` ONCE at its start and builds every code
/// from it, so the clock rolling into the next window mid-test cannot change which step a code is for
/// (the server accepts one step either side, so a code from `base` or `base + 1` stays valid).
fn totp_for(secret: &str, base: u64, ahead: u64) -> String {
    format!("{:06}", twostep::code_at(&twostep::unbase32(secret), base + ahead))
}

#[tokio::test]
async fn the_colour_scheme_is_saved_to_the_account_per_person() {
    let (app, ip, boss) = owned().await;
    for (u, pw) in [("ann", "annpassword"), ("bob", "bobpassword")] {
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": u, "password": pw})).await.status, 200);
    }
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    let bob = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "bob", "password": "bobpassword"})).await);
    assert_eq!(send(&app, &ip, "GET", "/api/info", &ann, &[], vec![]).await.json["appearance"], Value::Null, "nothing picked yet");
    assert_eq!(post(&app, &ip, "/api/me/appearance", &ann, json!({"scheme": "dark"})).await.status, 200);
    assert_eq!(post(&app, &ip, "/api/me/appearance", &ann, json!({"scheme": "purple"})).await.status, 400, "junk refused");
    assert_eq!(post(&app, &ip, "/api/me/appearance", "", json!({"scheme": "light"})).await.status / 100, 4, "signed out refused");
    // A second browser (a new session) gets the same choice; another person does not.
    let ann2 = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    assert_eq!(send(&app, &ip, "GET", "/api/info", &ann2, &[], vec![]).await.json["appearance"], "dark");
    assert_eq!(send(&app, &ip, "GET", "/api/info", &bob, &[], vec![]).await.json["appearance"], Value::Null);
}

#[tokio::test]
async fn settings_follow_the_account_and_only_the_persons_own() {
    let (app, ip, boss) = owned().await;
    for (u, pw) in [("ann", "annpassword"), ("bob", "bobpassword")] {
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": u, "password": pw})).await.status, 200);
    }
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    let bob = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "bob", "password": "bobpassword"})).await);
    let get = |c: String| {
        let (app, ip) = (app.clone(), ip.clone());
        async move { send(&app, &ip, "GET", "/api/me/settings", &c, &[], vec![]).await }
    };
    assert_eq!(get(ann.clone()).await.json["settings"], json!({}), "nothing chosen yet");
    let r = post(&app, &ip, "/api/me/settings", &ann, json!({"changes": {"drive.view": {"v": "grid"}, "compact": {"v": true}}})).await;
    assert_eq!(r.status, 200, "{:?}", r.json);
    assert_eq!(r.json["settings"]["drive.view"]["v"], "grid");
    // A second browser for Ann sees them, at once and in /api/info for the first paint.
    let ann2 = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    assert_eq!(get(ann2.clone()).await.json["settings"]["compact"]["v"], true);
    assert_eq!(send(&app, &ip, "GET", "/api/info", &ann2, &[], vec![]).await.json["settings"]["drive.view"]["v"], "grid");
    // Nobody else does: not Bob, and not the server owner (no route names another person).
    assert_eq!(get(bob.clone()).await.json["settings"], json!({}));
    assert_eq!(get(boss.clone()).await.json["settings"], json!({}));
    let r = post(&app, &ip, "/api/me/settings?username=ann", &bob, json!({"username": "ann", "changes": {"compact": {"v": false}}})).await;
    assert_eq!(r.status, 200);
    assert_eq!(get(ann.clone()).await.json["settings"]["compact"]["v"], true, "Bob's save must not reach Ann's settings");
    assert_eq!(get(bob.clone()).await.json["settings"]["compact"]["v"], false);
    assert_eq!(send(&app, &ip, "GET", "/api/info", &bob, &[], vec![]).await.json["settings"]["drive.view"], Value::Null);
    // A save stamped for someone else (a tab left open across a sign-out) writes nothing.
    let r = post(&app, &ip, "/api/me/settings", &bob, json!({"for": "ann", "changes": {"compact": {"v": true}}})).await;
    assert_eq!(r.status, 409, "{:?}", r.json);
    assert_eq!(r.json["error"], "signed in as someone else");
    assert_eq!(get(bob.clone()).await.json["settings"]["compact"]["v"], false, "Bob's settings untouched");
    assert_eq!(post(&app, &ip, "/api/me/settings", &bob, json!({"for": "bob", "changes": {"compact": {"v": true}}})).await.status, 200);
    assert_eq!(get(bob.clone()).await.json["settings"]["compact"]["v"], true);
    assert_eq!(post(&app, &ip, "/api/me/settings", &bob, json!({"for": "bob", "changes": {"compact": {"v": false}}})).await.status, 200);
    // Signed out, refused names and values, and too much at once.
    assert_eq!(get(String::new()).await.status / 100, 4, "signed out refused");
    assert_eq!(post(&app, &ip, "/api/me/settings", "", json!({"changes": {"compact": {"v": true}}})).await.status / 100, 4);
    assert_eq!(post(&app, &ip, "/api/me/settings", &ann, json!({"changes": {"bank": {"v": "x"}}})).await.status, 400);
    // Sheets' formats: only a real locale and number style (card 142 7a review: 4 crashed typing).
    for (k, ok, bad) in [("locale", 11, 12), ("separators", 3, 4)] {
        let r = post(&app, &ip, "/api/me/settings", &ann, json!({"changes": {"sheets.formats": {"v": {k: ok}}}})).await;
        assert_eq!(r.status, 200, "{k} {ok}: {:?}", r.json);
        for b in [bad, 63, 1u64 << 40] {
            let r = post(&app, &ip, "/api/me/settings", &ann, json!({"changes": {"sheets.formats": {"v": {k: b}}}})).await;
            assert_eq!(r.status, 400, "{k} {b} refused");
        }
        assert_eq!(get(ann.clone()).await.json["settings"]["sheets.formats"]["v"][k], ok, "{k}: the stored value kept");
    }
    assert_eq!(post(&app, &ip, "/api/me/settings", &ann, json!({"changes": {"scheme": {"v": "purple"}}})).await.status, 400);
    assert_eq!(post(&app, &ip, "/api/me/settings", &ann, json!({"scheme": "dark"})).await.status, 400, "no changes object");
    let big = json!({"changes": {"author_name": {"v": "x".repeat(9000)}}});
    assert_eq!(post(&app, &ip, "/api/me/settings", &ann, big).await.status, 413);
    // The colour scheme route saves the same setting.
    assert_eq!(post(&app, &ip, "/api/me/appearance", &ann, json!({"scheme": "dark"})).await.status, 200);
    assert_eq!(get(ann.clone()).await.json["settings"]["scheme"]["v"], "dark");
    // A damaged settings area: GET says so (never an empty answer) and a save is refused.
    let path = app.store.meta().join("people").join("ann.json");
    let mut p: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    p["settings"] = json!("junk");
    std::fs::write(&path, p.to_string()).unwrap();
    assert_eq!(get(ann.clone()).await.status, 503);
    assert_eq!(send(&app, &ip, "GET", "/api/info", &ann, &[], vec![]).await.json["settings"], Value::Null, "unknown, not empty");
    assert_eq!(post(&app, &ip, "/api/me/settings", &ann, json!({"changes": {"compact": {"v": true}}})).await.status, 503);
    assert_eq!(serde_json::from_slice::<Value>(&std::fs::read(&path).unwrap()).unwrap()["settings"], "junk", "left untouched");
}

#[tokio::test]
async fn two_step_sign_in() {
    let (app, ip, boss) = owned().await;
    let base = (store::now() / 30.0) as u64;
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "Ann", "password": "annpassword"})).await.status, 200);
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "bob", "name": "Bob", "password": "bobpassword"})).await.status, 200);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    let start = post(&app, &ip, "/api/me/2fa/start", &ann, json!({})).await;
    assert_eq!(start.status, 200, "{:?}", start.json);
    let secret = start.json["secret"].as_str().unwrap().to_string();
    assert!(start.json["uri"].as_str().unwrap().starts_with("otpauth://totp/Starbase:ann?secret="));
    assert!(start.json["qr"].as_array().unwrap().len() > 20, "a QR code comes with it");
    // Not on until a right code confirms it.
    assert_eq!(post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await.status, 200);
    assert_eq!(post(&app, &ip, "/api/me/2fa/on", &ann, json!({"code": "000000"})).await.status, 400, "wrong code refused");
    let on = post(&app, &ip, "/api/me/2fa/on", &ann, json!({"code": totp_for(&secret, base, 0)})).await;
    assert_eq!(on.status, 200, "{:?}", on.json);
    let backups: Vec<String> = on.json["backup_codes"].as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_string()).collect();
    assert_eq!(backups.len(), 10);
    let users = std::fs::read_to_string(app.store.meta().join("users.json")).unwrap();
    assert!(!users.contains(&backups[0]), "backup codes are stored hashed");
    let login = |code: Option<String>| {
        let body = match code {
            Some(c) => json!({"username": "ann", "password": "annpassword", "code": c}),
            None => json!({"username": "ann", "password": "annpassword"}),
        };
        post(&app, &ip, "/api/login", "", body)
    };
    let g = login(None).await;
    assert_eq!((g.status, g.json["two_step"].as_bool()), (401, Some(true)), "password alone no longer signs in");
    assert!(g.headers.get(header::SET_COOKIE).is_none());
    assert_eq!(login(Some("123456".into())).await.status, 401, "wrong code");
    assert_eq!(login(Some(totp_for(&secret, base, 0))).await.status, 401, "the code used to turn it on is spent");
    let g = login(Some(totp_for(&secret, base, 1))).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(login(Some(totp_for(&secret, base, 1))).await.status, 401, "replay in the same step refused");
    // A backup code works once.
    assert_eq!(login(Some(backups[0].clone())).await.status, 200);
    assert_eq!(login(Some(backups[0].clone())).await.status, 401, "a backup code is used up");
    // Someone without two-step sign-in is unaffected.
    assert_eq!(post(&app, &ip, "/api/login", "", json!({"username": "bob", "password": "bobpassword"})).await.status, 200);
    // Turning off needs a code; the owner can do it for someone who lost their phone.
    assert_eq!(post(&app, &ip, "/api/me/2fa/off", &ann, json!({"code": "111111"})).await.status, 400);
    assert_eq!(post(&app, &ip, "/api/me/2fa/off", &ann, json!({"code": backups[1]})).await.status, 200);
    assert_eq!(login(None).await.status, 200, "off again");
    let ann = cookie_of(&login(None).await);
    let secret = post(&app, &ip, "/api/me/2fa/start", &ann, json!({})).await.json["secret"].as_str().unwrap().to_string();
    assert_eq!(post(&app, &ip, "/api/me/2fa/on", &ann, json!({"code": totp_for(&secret, base, 0)})).await.status, 200);
    assert_eq!(send(&app, &ip, "DELETE", "/api/users/2fa?username=ann", &ann, &[], vec![]).await.status, 403, "only the owner");
    assert_eq!(send(&app, &ip, "DELETE", "/api/users/2fa?username=ann", &boss, &[], vec![]).await.status, 200);
    assert_eq!(login(None).await.status, 200, "the owner turned it off");
}

/// Card 116: one server folder given to ada ("Can change") and bob ("Can view"). Bob may
/// browse, open and download; every change is refused through the real router.
#[tokio::test]
async fn a_can_view_server_folder_refuses_every_change() {
    let (app, ip, boss) = owned().await;
    let mut cookies = HashMap::new();
    for n in ["ada", "bob"] {
        let pw = format!("{n}password");
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": n, "name": n, "password": pw})).await.status, 200);
        cookies.insert(n, cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": n, "password": pw})).await));
    }
    let (ada, bob) = (&cookies["ada"], &cookies["bob"]);
    let root = "ada/starbase-mounts/Shared";
    let pics = format!("{root}/Pics");
    std::fs::create_dir_all(app.store.full(&pics)).unwrap();
    std::fs::create_dir_all(app.store.full(&format!("{root}/Old"))).unwrap();
    let file = format!("{pics}/Note.txt");
    std::fs::write(app.store.full(&file), b"hello").unwrap();
    mounts::fake_mount(&app.store, root);
    mounts::give_folder(&app.store, root, "change", "boss", Some("ada")).unwrap();
    let given = mounts::give_folder(&app.store, root, "view", "boss", Some("bob")).unwrap();
    assert_eq!((given.viewers.clone(), given.access), (vec!["bob".to_string()], "change"));
    let id = app.store.give_id(&file);
    let enc = |s: &str| s.replace('/', "%2F");
    let (f, p, o) = (format!("/api/files/{id}"), enc(&pics), enc(&format!("{root}/Old")));

    // Looking works: the file opens and the folder lists it, marked "view".
    let got = send(&app, &ip, "GET", &f, bob, &[], vec![]).await;
    assert_eq!((got.status, got.bytes.as_slice()), (200, &b"hello"[..]));
    let list = send(&app, &ip, "GET", &format!("/api/files?folder={p}"), bob, &[], vec![]).await;
    assert_eq!(list.status, 200, "{:?}", list.json);
    let row = list.json["files"].as_array().unwrap().iter().find(|x| x["id"] == json!(id)).cloned().expect("bob sees the file");
    assert_eq!(row["role"], json!("view"));

    // Every change is refused, one by one.
    let refused: [(&str, String, Vec<u8>); 9] = [
        ("PUT", f.clone(), b"changed".to_vec()),
        ("POST", format!("{f}/rename?name=Other.txt"), vec![]),
        ("DELETE", f.clone(), vec![]),
        ("POST", format!("{f}/move?folder=bob"), vec![]),
        ("POST", format!("/api/files?folder={p}&name=New.txt"), b"new".to_vec()),
        ("POST", format!("/api/folders?path={}", enc(&format!("{root}/Made"))), vec![]),
        ("POST", format!("/api/folders/rename?path={o}&name=Renamed"), vec![]),
        ("DELETE", format!("/api/folders?path={o}"), vec![]),
        ("POST", format!("/api/folders/move?path={o}&to=bob"), vec![]),
    ];
    for (method, uri, body) in &refused {
        let g = send(&app, &ip, method, uri, bob, &[], body.clone()).await;
        assert_eq!(g.status, 403, "bob {method} {uri}: {:?}", g.json);
    }
    assert_eq!(std::fs::read(app.store.full(&file)).unwrap(), b"hello", "the file is unchanged");
    assert!(app.store.full(&format!("{root}/Old")).is_dir() && !app.store.full(&format!("{root}/Made")).exists());

    // Photos shows the Can view folder's pictures straight away, with no switch offered:
    // bob picks it in Settings > Photos (instead of his whole space), then opens it.
    let only = post(&app, &ip, "/api/library-paths/photos-mode", bob, json!({"mode": "only"})).await;
    assert_eq!((only.status, only.json["photos_mode"].as_str()), (200, Some("only")), "{:?}", only.json);
    let picked = post(&app, &ip, "/api/library-paths/photos", bob, json!({"path": pics})).await;
    assert_eq!(picked.status, 200, "{:?}", picked.json);
    let shown = send(&app, &ip, "GET", &format!("/api/photos?folder={p}"), bob, &[], vec![]).await;
    assert_eq!(shown.status, 200, "{:?}", shown.json);
    assert_eq!((shown.json["enabled"].as_bool(), shown.json["can_enable"].as_bool()), (Some(true), Some(false)), "{}", shown.json);
    let switch = send(&app, &ip, "POST", &format!("/api/photos/enable?folder={p}"), bob, &[], vec![]).await;
    assert_eq!(switch.status, 403, "bob may not turn Photos on himself");

    // Ada ("Can change") still can.
    assert_eq!(send(&app, &ip, "POST", &format!("/api/folders/rename?path={o}&name=Renamed"), ada, &[], vec![]).await.status, 200);
    assert_eq!(send(&app, &ip, "POST", &format!("{f}/rename?name=Ada.txt"), ada, &[], vec![]).await.status, 200);
    // Back to "Can change" for bob: he may now rename it too.
    mounts::give_folder(&app.store, root, "change", "boss", Some("bob")).unwrap();
    assert_eq!(send(&app, &ip, "POST", &format!("{f}/rename?name=Other.txt"), bob, &[], vec![]).await.status, 200);
}

#[tokio::test]
async fn my_dictionary_belongs_to_the_signed_in_account() {
    let (app, ip, boss) = owned().await;
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username":"ada", "name":"Ada", "password":"adapassword"})).await.status, 200);
    let ada = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username":"ada", "password":"adapassword"})).await);
    for (method, uri) in
        [("GET", "/api/words"), ("POST", "/api/words"), ("DELETE", "/api/words/x"), ("POST", "/api/words/import"), ("POST", "/api/words/change")]
    {
        assert_eq!(send(&app, &ip, method, uri, "", &[], vec![]).await.status, 401, "{method} {uri}");
    }
    assert_eq!(post(&app, &ip, "/api/words", &ada, json!({"word": "Kanban"})).await.status, 200);
    assert_eq!(post(&app, &ip, "/api/words", &ada, json!({"word": "kanban"})).await.json["words"], json!(["kanban"]));
    assert_eq!(post(&app, &ip, "/api/words", &ada, json!({"word": "  "})).await.status, 400);
    let imported = post(&app, &ip, "/api/words/import", &ada, json!({"words": ["zed", "Kanban", ""]})).await;
    assert_eq!((imported.json["words"].clone(), imported.json["added"].clone()), (json!(["kanban", "zed"]), json!(1)));
    assert_eq!(send(&app, &ip, "GET", "/api/words", &boss, &[], vec![]).await.json["words"], json!([]));
    assert_eq!(send(&app, &ip, "DELETE", "/api/words/zed", &boss, &[], vec![]).await.status, 200);
    assert_eq!(send(&app, &ip, "GET", "/api/words", &ada, &[], vec![]).await.json["words"], json!(["kanban", "zed"]));
    assert_eq!(send(&app, &ip, "DELETE", "/api/words/zed", &ada, &[], vec![]).await.json["words"], json!(["kanban"]));
}

#[tokio::test]
async fn library_roots_belong_to_the_signed_in_account() {
    let (app, ip, boss) = owned().await;
    let uri = "/api/library-roots";
    let add = post(&app, &ip, "/api/users", &boss, json!({"username":"vic", "name":"Vic", "password":"vicpassword"})).await;
    assert_eq!(add.status, 200);
    let vic = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username":"vic", "password":"vicpassword"})).await);
    std::fs::create_dir_all(app.store.full("vic/Library")).unwrap();
    assert_eq!(send(&app, &ip, "GET", uri, "", &[], vec![]).await.status, 401);
    let put = |value: Value| send(&app, &ip, "PUT", uri, &vic, &[("Content-Type", "application/json")], value.to_string().into_bytes());
    let invalid = put(json!({"my_files": null, "photos": {"folder": "../boss"}})).await;
    assert_eq!(invalid.status, 400);
    std::fs::create_dir_all(app.store.full("vic/Library/Nested")).unwrap();
    std::fs::create_dir_all(app.store.full("vic/starbase-mounts/Private")).unwrap();
    std::os::unix::fs::symlink(app.store.full("boss"), app.store.full("vic/Link")).unwrap();
    let browse = post(&app, &ip, "/api/library-folders", &vic, json!({"my_files": null, "folder": ""})).await;
    assert_eq!(browse.status, 200);
    assert_eq!(browse.json, json!(["Library"]));
    let nested = post(&app, &ip, "/api/library-folders", &vic, json!({"my_files": null, "folder": "Library"})).await;
    assert_eq!(nested.json, json!(["Nested"]));
    for folder in ["../boss", "Link", "starbase-mounts"] {
        let denied = post(&app, &ip, "/api/library-folders", &vic, json!({"my_files": null, "folder": folder})).await;
        assert_eq!(denied.status, 400, "{folder}");
    }
    let selected = put(json!({"my_files": null, "photos": {"folder": "/Library"}})).await;
    assert_eq!(selected.status, 200);
    assert_eq!(selected.json["roots"]["photos"], "vic/Library");
    assert_eq!(send(&app, &ip, "GET", uri, &boss, &[], vec![]).await.json["roots"]["photos"], "boss");
    assert_eq!(put(json!({"my_files": null})).await.status, 400);
    let cleared = put(json!({"my_files": null, "photos": null})).await;
    assert_eq!(cleared.json["roots"]["photos"], "vic");
}

#[tokio::test]
async fn each_account_keeps_its_own_library_paths() {
    let (app, ip, boss) = owned().await;
    for (n, pw) in [("ada", "adapassword"), ("bob", "bobpassword")] {
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": n, "name": n, "password": pw})).await.status, 200);
    }
    let login = |n: &'static str, pw: &'static str| {
        let (app, ip) = (app.clone(), ip.clone());
        async move { cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": n, "password": pw})).await) }
    };
    let (ada, bob) = (login("ada", "adapassword").await, login("bob", "bobpassword").await);
    for d in ["ada/Pics", "ada/Docs", "bob/Pics"] {
        std::fs::create_dir_all(app.store.full(d)).unwrap();
    }
    let h = [("Content-Type", "application/json")];
    let call = |m: &'static str, uri: String, who: String, v: Value| {
        let (app, ip) = (app.clone(), ip.clone());
        async move { send(&app, &ip, m, &uri, &who, &h, v.to_string().into_bytes()).await }
    };
    assert_eq!(send(&app, &ip, "GET", "/api/library-paths", "", &[], vec![]).await.status, 401);
    // Version 2: My files is never listed; Photos looks in all of it.
    let first = call("GET", "/api/library-paths".into(), ada.clone(), json!({})).await;
    assert_eq!((first.json["drive"].as_array().map(Vec::len), first.json["photos"].as_array().map(Vec::len)), (Some(0), Some(0)), "{}", first.json);
    assert_eq!(first.json["photos_mode"], "all");
    // Inside My files: refused with the exact sentence, for Drive and Photos' added list.
    for list in ["drive", "photos"] {
        let r = call("POST", format!("/api/library-paths/{list}"), ada.clone(), json!({"path": "ada/Pics"})).await;
        assert_eq!(
            (r.status, r.json["error"].as_str(), r.json["inside"].as_str()),
            (400, Some("This is already in Folders, inside My files."), Some("me"))
        );
    }
    assert_eq!(call("POST", "/api/library-paths/photos-mode".into(), ada.clone(), json!({"mode": "sometimes"})).await.status, 400);
    let only = call("POST", "/api/library-paths/photos-mode".into(), ada.clone(), json!({"mode": "only"})).await;
    assert_eq!((only.status, only.json["photos_mode"].as_str()), (200, Some("only")));
    std::fs::create_dir_all(app.store.full("ada/Pics/Trip")).unwrap();
    let trip = call("POST", "/api/library-paths/photos-only".into(), ada.clone(), json!({"path": "ada/Pics/Trip"})).await;
    let trip_id = trip.json["entry"]["id"].as_str().unwrap().to_string();
    // A containing folder: 409 listing what it would remove, then confirmed with remove_inside.
    let r = call("POST", "/api/library-paths/photos-only".into(), ada.clone(), json!({"path": "ada/Pics"})).await;
    assert_eq!((r.status, r.json["would_remove"][0]["id"].as_str()), (409, Some(trip_id.as_str())), "{}", r.json);
    // Card 170 dry run: the same answers, nothing written.
    let dry = call("POST", "/api/library-paths/photos-only".into(), ada.clone(), json!({"path": "ada/Pics", "check": true})).await;
    assert_eq!((dry.status, dry.json["would_remove"][0]["id"].as_str()), (409, Some(trip_id.as_str())), "{}", dry.json);
    let dry = call("POST", "/api/library-paths/photos-only".into(), ada.clone(), json!({"path": "ada/Pics/Trip/x", "check": true})).await;
    assert_eq!(dry.status, 400, "{}", dry.json);
    let fine = call("POST", "/api/library-paths/drive".into(), ada.clone(), json!({"path": "bob", "check": true})).await;
    assert_ne!(fine.status, 500);
    let still = call("GET", "/api/library-paths".into(), ada.clone(), json!({})).await;
    assert_eq!(still.json["photos_only"].as_array().map(Vec::len), Some(1), "a check never writes: {}", still.json);
    let added =
        call("POST", "/api/library-paths/photos-only".into(), ada.clone(), json!({"path": "ada/Pics", "label": "Pictures", "remove_inside": true}))
            .await;
    assert_eq!(added.status, 200, "{:?}", added.json);
    assert_eq!((added.json["removed"][0]["id"].as_str(), added.json["removed"][0]["at"].as_u64()), (Some(trip_id.as_str()), Some(0)));
    let id = added.json["entry"]["id"].as_str().unwrap().to_string();
    let r = call("POST", "/api/library-paths/photos-only".into(), ada.clone(), json!({"path": "ada/Pics/Trip"})).await;
    assert_eq!(
        (r.status, r.json["error"].as_str(), r.json["inside"].as_str()),
        (400, Some("This is already in Folders, inside Pictures."), Some(id.as_str()))
    );
    // Someone else's folder, a path with .., My files itself and an unknown list are refused.
    for (list, path) in
        [("photos-only", "bob/Pics"), ("photos-only", "ada/../bob/Pics"), ("photos-only", "ada"), ("drive", "bob/Pics"), ("drive", "../bob")]
    {
        let r = call("POST", format!("/api/library-paths/{list}"), ada.clone(), json!({"path": path})).await;
        assert!(r.status == 400, "{path}: {} {:?}", r.status, r.json);
    }
    assert_eq!(call("POST", "/api/library-paths/nothing".into(), ada.clone(), json!({"path": "ada/Pics"})).await.status, 404);
    // Bob's lists are his own and unchanged.
    let theirs = call("GET", "/api/library-paths".into(), bob.clone(), json!({})).await;
    assert_eq!((theirs.json["photos_mode"].as_str(), theirs.json["photos_only"].as_array().map(Vec::len)), (Some("all"), Some(0)));
    assert_eq!(call("DELETE", format!("/api/library-paths/photos-only/{id}"), bob.clone(), json!({})).await.status, 404);
    let renamed = call("PATCH", format!("/api/library-paths/photos-only/{id}"), ada.clone(), json!({"label": "Holiday"})).await;
    assert_eq!(renamed.json["photos_only"][0]["label"], "Holiday");
    // Undo of the containing add: delete it, put Trip back with its id and place.
    let removed = call("DELETE", format!("/api/library-paths/photos-only/{id}"), ada.clone(), json!({})).await;
    assert_eq!(removed.status, 200);
    assert!(app.store.full("ada/Pics").is_dir());
    let back = call("POST", "/api/library-paths/photos-only".into(), ada.clone(), json!({"path": "ada/Pics/Trip", "id": trip_id, "at": 0})).await;
    assert_eq!(back.json["photos_only"][0]["id"].as_str(), Some(trip_id.as_str()), "{}", back.json);
}

#[tokio::test]
async fn owner_lists_and_switches_extra_folders_in_backups() {
    let (app, ip, boss) = owned().await;
    std::fs::create_dir_all(app.store.full("boss/starbase-mounts/Docs")).unwrap();
    app.store.save_json(&app.store.meta().join("mounts.json"), &json!({ "k1": { "docs": "boss/starbase-mounts/Docs" } })).unwrap();
    let read = send(&app, &ip, "GET", "/api/backup", &boss, &[], vec![]).await;
    let folder = &read.json["folders"][0];
    assert_eq!((folder["account"].as_str(), folder["name"].as_str(), folder["included"].as_bool()), (Some("boss"), Some("Docs"), Some(true)));
    assert_eq!(folder["why"], "local", "not a mount in the test: local by default");

    let member = post(&app, &ip, "/api/users", &boss, json!({ "username": "vic", "name": "Vic", "password": "vicpassword" })).await;
    assert_eq!(member.status, 200);
    let login = post(&app, &ip, "/api/login", "", json!({ "username": "vic", "password": "vicpassword" })).await;
    let member = cookie_of(&login);
    let off = json!({ "path": "boss/starbase-mounts/Docs", "included": false });
    assert_eq!(post(&app, &ip, "/api/backup/folder", &member, off.clone()).await.status, 403);
    assert_eq!(post(&app, &ip, "/api/backup/folder", &boss, json!({ "path": "boss/Other", "included": false })).await.status, 404);
    assert_eq!(post(&app, &ip, "/api/backup/folder", &boss, json!({ "path": "boss/starbase-mounts/Docs" })).await.status, 400);
    let done = post(&app, &ip, "/api/backup/folder", &boss, off).await;
    assert_eq!((done.status, done.json["folder"]["included"].as_bool(), done.json["folder"]["why"].as_str()), (200, Some(false), Some("owner")));
    let read = send(&app, &ip, "GET", "/api/backup", &boss, &[], vec![]).await;
    assert_eq!(read.json["folders"][0]["included"], false);
}

/// Card 133: an extra folder with 50,000 files must not slow the Drive's listing. It is
/// never walked with the rest; it's read one folder at a time, with ids given then.
#[tokio::test]
async fn a_huge_extra_folder_is_listed_lazily_and_the_drive_stays_fast() {
    let (app, ip, boss) = owned().await;
    let enc = |s: &str| s.replace('/', "%2F").replace(' ', "%20");
    let big = "boss/starbase-mounts/Archive";
    for d in 0..50 {
        let dir = app.store.full(&format!("{big}/Set {d:02}"));
        std::fs::create_dir_all(&dir).unwrap();
        for f in 0..1000 {
            std::fs::write(dir.join(format!("rom {d:02}-{f:04}.bin")), b"x").unwrap();
        }
    }
    std::fs::write(app.store.full(&format!("{big}/Read me.txt")), b"hello").unwrap();
    let me = auth::users(&app.store).into_iter().find(|u| u.username == "boss").unwrap();
    let key = mounts::account_key(&app.store, &me).unwrap();
    app.store.save_json(&app.store.meta().join("mounts.json"), &json!({ key: { "archive": big } })).unwrap();
    mounts::fake_mount(&app.store, big);

    // Fast = the 50,000 files are never walked for the root listing (card 185: checked by
    // what was listed and walked, not by a clock a busy build machine trips).
    let in_mounts = |j: &serde_json::Value| {
        j["files"].as_array().unwrap().iter().filter(|f| f["folder"].as_str().unwrap_or("").contains("starbase-mounts")).count()
    };
    let root = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
    assert_eq!(root.status, 200);
    assert_eq!(in_mounts(&root.json), 0, "the extra folder was walked for the root listing");
    assert!(app.store.walk().0.iter().all(|p| !p.contains("starbase-mounts")));
    // A mounted folder that was not added in Settings is not on Drive's list.
    assert_eq!(root.json["extra_folders"], json!([]));
    let added = send(
        &app,
        &ip,
        "POST",
        "/api/library-paths/drive",
        &boss,
        &[("Content-Type", "application/json")],
        serde_json::to_vec(&json!({"path": big})).unwrap(),
    )
    .await;
    assert_eq!(added.status, 200, "{:?}", added.json);
    let root = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
    assert_eq!(root.json["extra_folders"], json!([big]));
    let walked = root.json["files"].as_array().unwrap().iter().filter(|f| f["folder"].as_str().unwrap_or("").contains("starbase-mounts")).count();
    assert_eq!(walked, 0, "the extra folder was walked");
    let (files, folders) = app.store.walk();
    assert!(files.iter().chain(&folders).all(|p| !p.contains("starbase-mounts")));

    // Opening it lists one level, with ids, and the file opens by its id.
    let top = send(&app, &ip, "GET", &format!("/api/files?folder={}", enc(big)), &boss, &[], vec![]).await;
    assert_eq!(top.status, 200, "{:?}", top.json);
    assert_eq!(top.json["files"].as_array().unwrap().len(), 1);
    assert_eq!(top.json["folders"].as_array().unwrap().len(), 51, "50 sets and the folder itself");
    assert!(top.json["folder_info"][big]["id"].as_str().is_some_and(|id| !id.is_empty()));
    let id = top.json["files"][0]["id"].as_str().unwrap().to_string();
    let got = send(&app, &ip, "GET", &format!("/api/files/{id}"), &boss, &[], vec![]).await;
    assert_eq!(got.status, 200);
    let again = send(&app, &ip, "GET", &format!("/api/files?folder={}", enc(big)), &boss, &[], vec![]).await;
    assert_eq!(again.json["files"][0]["id"], json!(id), "ids stay put");
    let inner = send(&app, &ip, "GET", &format!("/api/files?folder={}", enc(&format!("{big}/Set 07"))), &boss, &[], vec![]).await;
    assert_eq!(inner.json["files"].as_array().unwrap().len(), 1000);

    // Search stays inside the folder and is capped.
    let hit = send(&app, &ip, "GET", &format!("/api/files?folder={}&q=rom%2033-0999", enc(big)), &boss, &[], vec![]).await;
    assert_eq!(hit.json["files"].as_array().unwrap().len(), 1, "{:?}", hit.json["capped"]);
    let many = send(&app, &ip, "GET", &format!("/api/files?folder={}&q=rom", enc(big)), &boss, &[], vec![]).await;
    assert_eq!((many.json["files"].as_array().unwrap().len(), many.json["capped"].as_bool()), (store::LAZY_HITS, Some(true)));

    // A zip of a folder inside it holds its files; the whole 50,000 is too many, said plainly.
    let zip = send(&app, &ip, "GET", &format!("/api/zip?folders={}", enc(&format!("{big}/Set 07"))), &boss, &[], vec![]).await;
    assert_eq!(zip.status, 200);
    let names: Vec<String> = {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(&zip.bytes[..])).unwrap();
        (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect()
    };
    assert_eq!(names.iter().filter(|n| n.starts_with("Set 07/rom 07-") && n.ends_with(".bin")).count(), 1000);
    let whole = send(&app, &ip, "GET", &format!("/api/zip?folders={}", enc(big)), &boss, &[], vec![]).await;
    assert_eq!(whole.status, 413);
    assert!(whole.json.to_string().contains("too many for one zip"), "{:?}", whole.json);

    // The root listing stays fast with ids handed out, and the storage count leaves it out.
    let root = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
    assert_eq!(root.status, 200);
    assert_eq!(in_mounts(&root.json), 0, "the extra folder was walked once ids were handed out");
    assert!(app.store.walk().0.iter().all(|p| !p.contains("starbase-mounts")));
    let usage = send(&app, &ip, "GET", "/api/usage?space=boss", &boss, &[], vec![]).await;
    assert!(usage.json["files"].as_u64().unwrap() < 100);

    // Someone it isn't granted to can't read it, nor any made-up folder.
    let vic = post(&app, &ip, "/api/users", &boss, json!({ "username": "vic", "name": "Vic", "password": "vicpassword" })).await;
    assert_eq!(vic.status, 200);
    let login = post(&app, &ip, "/api/login", "", json!({ "username": "vic", "password": "vicpassword" })).await;
    let vic = cookie_of(&login);
    assert_eq!(send(&app, &ip, "GET", &format!("/api/files?folder={}", enc(big)), &vic, &[], vec![]).await.status, 404);
    assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}"), &vic, &[], vec![]).await.status / 100, 4);
    assert_eq!(send(&app, &ip, "GET", &format!("/api/zip?folders={}", enc(big)), &vic, &[], vec![]).await.status, 404);
    assert_eq!(send(&app, &ip, "GET", "/api/files?folder=boss%2FDocs", &boss, &[], vec![]).await.status, 404);
}

#[tokio::test]
async fn settings_saved_from_older_values_get_409_with_the_current_ones() {
    let (app, ip, boss) = owned().await;
    backup::update(&app.base, |s| {
        s.extend(json!({ "to": "/existing", "key": "fixture", "on": true, "hour": 5 }).as_object().unwrap().clone());
    })
    .unwrap();
    let read = send(&app, &ip, "GET", "/api/backup", &boss, &[], vec![]).await;
    let v1 = read.json["version"].as_str().unwrap().to_string();
    // Laptop A switches backups off with the version it read: fine, and the version moves on.
    let a = send(&app, &ip, "POST", "/api/backup", &boss, &[("if-match", &v1)], serde_json::to_vec(&json!({ "enabled": false })).unwrap()).await;
    assert_eq!(a.status, 200, "{:?}", a.json);
    // Laptop B still holds v1: its save is refused, nothing is overwritten, and it learns what is there now.
    let b = send(
        &app,
        &ip,
        "POST",
        "/api/backup",
        &boss,
        &[("if-match", &v1)],
        serde_json::to_vec(&json!({ "to": "/existing", "on": true, "hour": 9 })).unwrap(),
    )
    .await;
    assert_eq!(b.status, 409, "{:?}", b.json);
    assert_eq!(b.json["error"], "Changed on another device");
    assert_eq!(b.json["current"]["enabled"], false);
    assert_eq!(b.json["current"]["hour"], 5);
    assert_eq!(backup::load(&app.base)["hour"], 5);
    let v2 = b.json["version"].as_str().unwrap().to_string();
    assert_ne!(v1, v2);
    // With the fresh version B's save goes through.
    let ok = send(&app, &ip, "POST", "/api/backup", &boss, &[("if-match", &v2)], serde_json::to_vec(&json!({ "enabled": true })).unwrap()).await;
    assert_eq!(ok.status, 200);

    // The same for the account details (POST api/me).
    let info = send(&app, &ip, "GET", "/api/info", &boss, &[], vec![]).await;
    let u1 = info.json["user"]["version"].as_str().unwrap().to_string();
    let origin = ("origin", "http://192.168.1.5:8080");
    let a = send(&app, &ip, "POST", "/api/me", &boss, &[origin, ("if-match", &u1)], serde_json::to_vec(&json!({ "name": "Boss A" })).unwrap()).await;
    assert_eq!(a.status, 200, "{:?}", a.json);
    let b = send(&app, &ip, "POST", "/api/me", &boss, &[origin, ("if-match", &u1)], serde_json::to_vec(&json!({ "name": "Boss B" })).unwrap()).await;
    assert_eq!(b.status, 409, "{:?}", b.json);
    assert_eq!(b.json["user"]["name"], "Boss A");
    let u2 = b.json["user"]["version"].as_str().unwrap().to_string();
    let ok = send(&app, &ip, "POST", "/api/me", &boss, &[origin, ("if-match", &u2)], serde_json::to_vec(&json!({ "name": "Boss B" })).unwrap()).await;
    assert_eq!(ok.status, 200);
}

#[tokio::test]
async fn only_the_owner_deletes_a_backup_in_plain_words() {
    let (app, ip, boss) = owned().await;
    let to = crate::testapp::temp_folder("starbase-c212-route");
    let key = backup::new_key();
    backup::prepare(to.to_str().unwrap(), &key).unwrap();
    backup::update(&app.base, |s| {
        s.extend(json!({ "to": to.to_str().unwrap(), "key": key }).as_object().unwrap().clone());
    })
    .unwrap();
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({ "username": "dee", "name": "Dee", "password": "deepassword" })).await.status, 200);
    let member = cookie_of(&post(&app, &ip, "/api/login", "", json!({ "username": "dee", "password": "deepassword" })).await);
    let gone = format!("/api/backup/{}", "ab".repeat(32));
    assert_eq!(send(&app, &ip, "DELETE", &gone, &member, &[], vec![]).await.status, 403);
    assert_eq!(post(&app, &ip, "/api/backup/frees", &member, json!({ "id": "x" })).await.status, 403);
    let got = send(&app, &ip, "DELETE", &gone, &boss, &[], vec![]).await;
    assert_eq!((got.status, got.json["error"].as_str()), (400, Some("That backup isn't there any more.")));
    assert!(got.json["current"].is_null(), "busy is never read as changed on another device");
}

#[tokio::test]
async fn backup_master_switch_preserves_configuration_and_guards_runs() {
    let (app, ip, boss) = owned().await;
    backup::update(&app.base, |s| {
        s.extend(json!({ "to": "/existing", "key": "fixture", "on": true, "hour": 5 }).as_object().unwrap().clone());
    })
    .unwrap();
    let read = send(&app, &ip, "GET", "/api/backup", &boss, &[], vec![]).await;
    assert_eq!(read.json["enabled"], true);

    let member = post(&app, &ip, "/api/users", &boss, json!({ "username": "vic", "name": "Vic", "password": "vicpassword" })).await;
    assert_eq!(member.status, 200);
    let login = post(&app, &ip, "/api/login", "", json!({ "username": "vic", "password": "vicpassword" })).await;
    assert_eq!(login.status, 200);
    let member = cookie_of(&login);
    assert_eq!(post(&app, &ip, "/api/backup", &member, json!({ "enabled": false })).await.status, 403);
    assert_eq!(post(&app, &ip, "/api/backup", &boss, json!({ "enabled": null })).await.status, 400);

    let before = backup::load(&app.base);
    let off = post(&app, &ip, "/api/backup", &boss, json!({ "enabled": false })).await;
    assert_eq!((off.status, off.json["enabled"].as_bool()), (200, Some(false)));
    let blocked = post(&app, &ip, "/api/backup/run", &boss, json!({})).await;
    assert_eq!((blocked.status, blocked.json["error"].as_str()), (400, Some(backup::DISABLED)));
    let mut after = backup::load(&app.base);
    assert_eq!(after.remove("enabled"), Some(json!(false)));
    assert_eq!(after, before);

    let on = post(&app, &ip, "/api/backup", &boss, json!({ "enabled": true })).await;
    assert_eq!((on.status, on.json["enabled"].as_bool()), (200, Some(true)));
    let read = send(&app, &ip, "GET", "/api/backup", &boss, &[], vec![]).await;
    assert_eq!(read.json["enabled"], true);
    assert_eq!(read.json["on"], true);
    assert_eq!(read.json["hour"], 5);
}

#[tokio::test]
async fn setup_needs_the_code_and_storage_does_too() {
    let app = app(true);
    let ip = address();
    // Storage while setting up: no folders, nothing moves, without the code.
    std::fs::create_dir_all(app.base.join("Elsewhere")).unwrap();
    let g = send(&app, &ip, "GET", "/api/storage", "", &[], vec![]).await;
    assert_eq!((g.status, g.json["locked"].as_bool(), g.json["folders"].as_array().map(Vec::len)), (200, Some(true), Some(0)));
    let g = post(&app, &ip, "/api/storage", "", json!({"folder": "Elsewhere", "mode": "move"})).await;
    assert_eq!(g.status, 401);
    let code = auth::setup_code(&app.store);
    let g = send(&app, &ip, "GET", &format!("/api/storage?code={code}"), "", &[], vec![]).await;
    assert_eq!(g.json["folders"], json!(["Elsewhere"]), "with the code: the folders");
    // Setup.
    let g =
        post(&app, &ip, "/api/setup", "", json!({"code": "wrong-code-here", "username": "boss", "name": "Boss", "password": "bosspassword"})).await;
    assert_eq!(g.status, 401);
    let long = "x".repeat(auth::MAX_PASSWORD + 1);
    let g = post(&app, &ip, "/api/setup", "", json!({"code": code, "username": "boss", "name": "Boss", "password": long})).await;
    assert_eq!(g.status, 400, "a password over 1 KiB");
    let g = post(&app, &ip, "/api/setup", "", json!({"code": code, "username": "boss", "name": "Boss", "password": "bosspassword"})).await;
    assert_eq!(g.status, 200);
    let set = g.headers.get(header::SET_COOKIE).unwrap().to_str().unwrap().to_string();
    assert!(set.contains("HttpOnly") && !set.contains("Secure"), "plain HTTP on a home network keeps working: {set}");
    // Now only the owner chooses where files are kept.
    assert_eq!(send(&app, &ip, "GET", &format!("/api/storage?code={code}"), "", &[], vec![]).await.status, 403);
    let g = send(&app, &ip, "GET", "/api/storage", &cookie_of(&g), &[], vec![]).await;
    assert_eq!((g.status, g.json.get("locked")), (200, None));
}

#[tokio::test]
async fn too_many_wrong_passwords() {
    let (app, ip0, boss) = owned().await;
    // A name no other test uses: the try limit is one table for the whole test process, and other
    // tests fail logins as "boss" (a 429 in the first loop, seen red in 7 branches).
    let who = fresh_user("tmwp");
    let made = post(&app, &ip0, "/api/users", &boss, json!({"username": who, "name": "Tries", "password": "triespassword"})).await;
    assert_eq!(made.status, 200, "{:?}", made.json);
    // Time stands still for this name too, so a slow machine can't refill a try mid-test.
    guard::LIMITS.freeze_key_part(&who);
    for i in 0..10 {
        let g = post(&app, &address(), "/api/login", "", json!({"username": who, "password": format!("wrong {i}")})).await;
        assert_eq!(g.status, 401, "try {i}: {:?}", g.json);
    }
    let g = post(&app, &address(), "/api/login", "", json!({"username": who, "password": "triespassword"})).await;
    assert_eq!(g.status, 429, "the username is resting, from any address");
    // Unknown usernames answer just like wrong passwords.
    let g = post(&app, &address(), "/api/login", "", json!({"username": fresh_user("nobody"), "password": "triespassword"})).await;
    assert_eq!((g.status, g.json["error"].as_str()), (401, Some("That username or password isn't right.")));
    // One address can't try endlessly either.
    let ip = address();
    // Time stands still for this address, so a slow machine can't refill the bucket mid-test.
    guard::LIMITS.freeze_key_part(&ip);
    let mut statuses = Vec::new();
    let some = fresh_user("someone");
    for i in 0..21 {
        statuses.push(post(&app, &ip, "/api/login", "", json!({"username": format!("{some}{i}"), "password": "whatever1"})).await.status);
    }
    assert!(statuses.iter().take(20).all(|s| *s == 401) && statuses[20] == 429, "{statuses:?}");
}

#[tokio::test]
async fn sign_up_is_limited_per_address() {
    let (app, ip, boss) = owned().await;
    assert_eq!(post(&app, &ip, "/api/signup/settings", &boss, json!({"on": true})).await.status, 200);
    let other = address();
    for i in 0..5 {
        let g = post(&app, &other, "/api/signup", "", json!({"username": format!("new{i}"), "name": "N", "password": "longenough"})).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
    }
    let g = post(&app, &other, "/api/signup", "", json!({"username": "new9", "name": "N", "password": "longenough"})).await;
    assert_eq!(g.status, 429);
}

#[tokio::test]
async fn external_content_is_blocked_in_files_from_outside_until_allowed() {
    let (app, ip, boss) = owned().await;
    let ext = |id: &str| format!("/api/files/{id}/external");
    let made = send(&app, &ip, "POST", "/api/files?name=Mine.xlsx", &boss, &[], b"one".to_vec()).await;
    let mine = made.json["id"].as_str().unwrap().to_string();
    assert_eq!(send(&app, &ip, "GET", &ext(&mine), &boss, &[], vec![]).await.json["allowed"], true, "own file: as before");
    let up = send(&app, &ip, "POST", "/api/files?name=From%20mail.xlsx&as_is=1", &boss, &[], b"two".to_vec()).await;
    let up = up.json["id"].as_str().unwrap().to_string();
    assert_eq!(send(&app, &ip, "GET", &ext(&up), &boss, &[], vec![]).await.json["allowed"], false, "uploaded: blocked");
    let copy = send(&app, &ip, "POST", &format!("/api/files/{mine}/copy"), &boss, &[], vec![]).await;
    let copy = copy.json["id"].as_str().unwrap().to_string();
    assert_eq!(send(&app, &ip, "GET", &ext(&copy), &boss, &[], vec![]).await.json["allowed"], false, "a copy: blocked");
    assert_eq!(post(&app, &ip, &ext(&up), &boss, json!({"allow": true})).await.status, 200);
    assert_eq!(send(&app, &ip, "GET", &ext(&up), &boss, &[], vec![]).await.json["allowed"], true, "remembered");
    assert_eq!(send(&app, &ip, "GET", &ext(&up), "", &[], vec![]).await.status, 401);
}

/// IMPORTRANGE's Allow access: only someone who can edit the destination and can view the
/// source may allow; refusals read the same for a private file as for a missing one.
#[tokio::test]
async fn imports_are_allowed_only_by_someone_who_can_read_the_source() {
    let (app, ip, boss) = owned().await;
    let g = post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "ann", "password": "annpassword"})).await;
    assert_eq!(g.status, 200);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    let make = |name: &'static str| {
        let (app, ip, boss) = (app.clone(), ip.clone(), boss.clone());
        async move {
            let r = send(&app, &ip, "POST", &format!("/api/files?name={name}&as_is=1"), &boss, &[], b"a,b\n1,2\n".to_vec()).await;
            r.json["id"].as_str().unwrap().to_string()
        }
    };
    let (dest, source) = (make("Dest.csv").await, make("Budget.csv").await);
    let url = format!("/api/files/{dest}/imports");
    assert_eq!(send(&app, &ip, "GET", &url, &boss, &[], vec![]).await.json["allowed"], json!([]));
    assert_eq!(post(&app, &ip, &url, &ann, json!({"source": source})).await.status, 403, "ann can't edit the destination");
    assert_eq!(post(&app, &ip, &format!("/api/files/{dest}/sharing"), &boss, json!({"people": {"ann": "edit"}})).await.status, 200);
    let private = post(&app, &ip, &url, &ann, json!({"source": source})).await;
    let missing = post(&app, &ip, &url, &ann, json!({"source": "nosuchfile"})).await;
    assert_eq!((private.status, &private.json), (missing.status, &missing.json), "a private file answers like a missing one");
    assert_eq!(private.status, 404);
    assert_eq!(post(&app, &ip, &url, &boss, json!({"source": dest})).await.status, 404, "not the file itself");
    let link = format!("https://x.example/?file={source}");
    let ok = post(&app, &ip, &url, &boss, json!({"source": link})).await;
    assert_eq!((ok.status, ok.json["source"].as_str()), (200, Some(source.as_str())));
    assert_eq!(send(&app, &ip, "GET", &url, &ann, &[], vec![]).await.json["allowed"], json!([{"source": source, "by": "boss"}]));
    assert_eq!(send(&app, &ip, "GET", &url, "", &[], vec![]).await.status, 401);
}

/// Card #73: every other way a source changes reaches the open file importing it: a new copy
/// uploaded, a version restored, the allower's share removed (needsAccess) and given back,
/// the source binned (notFound).
/// Someone who may only view a folder (and the file in it) cannot rename it or move it to the bin.
#[tokio::test]
async fn a_viewer_cannot_rename_or_bin() {
    let (app, ip, boss) = owned().await;
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "vic", "name": "vic", "password": "vicpassword"})).await.status, 200);
    let vic = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "vic", "password": "vicpassword"})).await);
    let me = auth::users(&app.store).into_iter().find(|u| u.owner).unwrap().username;
    let team = format!("{me}/Team");
    let enc = |s: &str| form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
    assert!(send(&app, &ip, "POST", &format!("/api/folders?path={}&name=Team", enc(&me)), &boss, &[], vec![]).await.status < 300);
    let r = send(&app, &ip, "POST", &format!("/api/files?name=Plan.csv&as_is=1&folder={}", enc(&team)), &boss, &[], b"a\n".to_vec()).await;
    let id = r.json["id"].as_str().unwrap().to_string();
    let g = post(&app, &ip, &format!("/api/folders/sharing?path={}", enc(&team)), &boss, json!({"people": {"vic": "view"}})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let refused = |s: u16| s == 403 || s == 404;
    let r = send(&app, &ip, "POST", &format!("/api/folders/rename?path={}&name=Mine", enc(&team)), &vic, &[], vec![]).await;
    assert!(refused(r.status), "folder rename: {}", r.status);
    let r = send(&app, &ip, "DELETE", &format!("/api/folders?path={}", enc(&team)), &vic, &[], vec![]).await;
    assert!(refused(r.status), "folder bin: {}", r.status);
    let r = send(&app, &ip, "POST", &format!("/api/files/{id}/rename?name=Mine.csv"), &vic, &[], vec![]).await;
    assert!(refused(r.status), "file rename: {}", r.status);
    let r = send(&app, &ip, "DELETE", &format!("/api/files/{id}"), &vic, &[], vec![]).await;
    assert!(refused(r.status), "file bin: {}", r.status);
    // Still there, unchanged.
    let l = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
    assert!(l.json["files"].as_array().unwrap().iter().any(|f| f["id"] == id.as_str() && f["name"] == "Plan.csv"));
    assert_eq!(l.json["folder_info"][&team]["role"], "owner");
    let l = send(&app, &ip, "GET", "/api/files", &vic, &[], vec![]).await;
    // Card 252: vic sees the shared folder under its stand-in, never the owner's path.
    let shown = l.json["shared"]["folders"][0].as_str().unwrap_or_default().to_string();
    assert!(shown.starts_with('~') && shown.ends_with("/Team"), "{shown}");
    assert_eq!(l.json["folder_info"][&shown]["role"], "view", "{:?}", l.json["folder_info"]);
}

/// Card 639: File › Rename and Move to bin are grey in Sheets for who may only view or comment; a request made
/// without the menu is refused here. An editor of only the file takes their own delete back while they have Edit
/// on it (card 586), nobody else's, and deletes nothing for good.
#[tokio::test]
async fn only_an_editor_of_a_shared_spreadsheet_renames_or_bins_it() {
    let (app, ip, boss) = owned().await;
    let mut cookies = Vec::new();
    for name in ["vic", "com", "eve"] {
        let pw = format!("{name}password");
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": name, "name": name, "password": pw})).await.status, 200);
        cookies.push(cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": name, "password": pw})).await));
    }
    let r = send(&app, &ip, "POST", "/api/files?name=Plan.xlsx&as_is=1", &boss, &[], b"one".to_vec()).await;
    let id = r.json["id"].as_str().unwrap().to_string();
    let to = json!({"people": {"vic": "view", "com": "comment", "eve": "edit"}});
    assert_eq!(post(&app, &ip, &format!("/api/files/{id}/sharing"), &boss, to).await.status, 200);
    let (rename, file) = (format!("/api/files/{id}/rename?name=Mine.xlsx"), format!("/api/files/{id}"));
    for (who, cookie) in ["viewer", "commenter"].iter().zip(&cookies) {
        assert_eq!(send(&app, &ip, "POST", &rename, cookie, &[], vec![]).await.status, 403, "{who} renames");
        assert_eq!(send(&app, &ip, "DELETE", &file, cookie, &[], vec![]).await.status, 403, "{who} bins");
    }
    let named = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
    assert!(named.json["files"].as_array().unwrap().iter().any(|f| f["id"] == id.as_str() && f["name"] == "Plan.xlsx"), "{:?}", named.json["files"]);
    let gone = send(&app, &ip, "DELETE", &file, &cookies[2], &[], vec![]).await;
    assert_eq!(gone.status, 200, "control: an editor may");
    let enc = |s: &str| form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
    let of = |k: &str| enc(gone.json[k].as_str().unwrap());
    let undo = format!("/api/bin/restore?name={}&expect={}&exact=1&space={}", of("bin"), of("original"), of("space"));
    let r = send(&app, &ip, "POST", &undo, &cookies[0], &[], vec![]).await;
    assert!([403, 404].contains(&r.status), "not by the viewer: {}", r.status);
    let forget = format!("/api/bin?name={}&space={}", of("bin"), of("space"));
    assert_eq!(send(&app, &ip, "DELETE", &forget, &cookies[2], &[], vec![]).await.status, 403, "not for good");
    // The answer names whose Bin it is: Drive offers an Undo only for a person's own (home/undo.rs).
    assert_ne!(gone.json["space"], "eve");
    assert_eq!(send(&app, &ip, "POST", &undo, &cookies[2], &[], vec![]).await.status, 200, "her own delete");
    // Deleted by the boss: not hers to put back.
    assert_eq!(send(&app, &ip, "DELETE", &file, &boss, &[], vec![]).await.status, 200);
    assert_eq!(send(&app, &ip, "POST", &undo, &cookies[2], &[], vec![]).await.status, 404);
    let own = format!("/api/bin/restore?name={}", of("bin"));
    assert_eq!(send(&app, &ip, "POST", &own, &boss, &[], vec![]).await.status, 200);
    // Hers again, and her Edit ended meanwhile.
    assert_eq!(send(&app, &ip, "DELETE", &file, &cookies[2], &[], vec![]).await.status, 200);
    let id = crate::sharing::Item::File(&id);
    crate::sharing::set(&app.store, id, &crate::sharing::Share::default()).unwrap();
    assert_eq!(send(&app, &ip, "POST", &undo, &cookies[2], &[], vec![]).await.status, 403);
}

/// Card #124 (A1): a Kanban board is saved as a whole-file PUT. Someone who may only view the
/// board (shared directly, or through its folder) is refused, with or without the current
/// version, and the board is unchanged; an editor's save of the same kind goes through.
#[tokio::test]
async fn a_viewer_cannot_save_a_kanban_board() {
    let (app, ip, boss) = owned().await;
    let mut cookies = Vec::new();
    for name in ["vic", "val", "eve"] {
        let pw = format!("{name}password");
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": name, "name": name, "password": pw})).await.status, 200);
        cookies.push(cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": name, "password": pw})).await));
    }
    let (vic, val, eve) = (cookies[0].clone(), cookies[1].clone(), cookies[2].clone());
    let me = auth::users(&app.store).into_iter().find(|u| u.owner).unwrap().username;
    let team = format!("{me}/Team");
    let enc = |s: &str| form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
    assert!(send(&app, &ip, "POST", &format!("/api/folders?path={}&name=Team", enc(&me)), &boss, &[], vec![]).await.status < 300);
    let board = br#"{"columns":[{"name":"To do","cards":[{"title":"Keep me"}]}]}"#.to_vec();
    let up = |name: &str, folder: Option<&str>| {
        let url = match folder {
            Some(f) => format!("/api/files?name={name}&as_is=1&folder={}", enc(f)),
            None => format!("/api/files?name={name}&as_is=1"),
        };
        let (app, ip, boss, board) = (app.clone(), ip.clone(), boss.clone(), board.clone());
        async move {
            let r = send(&app, &ip, "POST", &url, &boss, &[], board).await;
            assert!(r.status < 300, "upload {url}: {} {:?}", r.status, r.json);
            r.json["id"].as_str().unwrap().to_string()
        }
    };
    let direct = up("Plan.kanban", None).await;
    let in_team = up("Team.kanban", Some(&team)).await;
    let g = post(&app, &ip, &format!("/api/files/{direct}/sharing"), &boss, json!({"people": {"vic": "view", "eve": "edit"}})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let g = post(&app, &ip, &format!("/api/folders/sharing?path={}", enc(&team)), &boss, json!({"people": {"val": "view"}})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);

    let changed = br#"{"columns":[]}"#.to_vec();
    let refused = |s: u16| s == 403 || s == 404;
    for (who, cookie, id) in [("vic", &vic, &direct), ("val", &val, &in_team)] {
        // The viewer can open the board and read its version (the ETag, unquoted), as the Kanban app does.
        let got = send(&app, &ip, "GET", &format!("/api/files/{id}"), cookie, &[], vec![]).await;
        assert_eq!(got.status, 200, "{who} opens the board");
        assert_eq!(got.bytes, board, "{who} reads the board");
        let etag = got.headers.get(header::ETAG).and_then(|v| v.to_str().ok()).expect("an ETag").trim_matches('"').to_string();
        for if_match in [etag.as_str(), "*"] {
            let r = send(&app, &ip, "PUT", &format!("/api/files/{id}"), cookie, &[("if-match", if_match)], changed.clone()).await;
            assert!(refused(r.status), "{who} save with if-match {if_match}: {}", r.status);
        }
        let r = send(&app, &ip, "PUT", &format!("/api/files/{id}"), cookie, &[], changed.clone()).await;
        assert!(refused(r.status), "{who} save without if-match: {}", r.status);
        // Unchanged for the owner.
        let after = send(&app, &ip, "GET", &format!("/api/files/{id}"), &boss, &[], vec![]).await;
        assert_eq!(after.bytes, board, "{who}'s refused save left the board as it was");
    }

    // An editor's identical save goes through, so the refusal above is about the role.
    let got = send(&app, &ip, "GET", &format!("/api/files/{direct}"), &eve, &[], vec![]).await;
    let etag = got.headers.get(header::ETAG).and_then(|v| v.to_str().ok()).expect("an ETag").trim_matches('"').to_string();
    let r = send(&app, &ip, "PUT", &format!("/api/files/{direct}"), &eve, &[("if-match", &etag)], changed.clone()).await;
    assert_eq!(r.status, 200, "editor save: {:?}", r.json);
    let after = send(&app, &ip, "GET", &format!("/api/files/{direct}"), &boss, &[], vec![]).await;
    assert_eq!(after.bytes, changed, "the editor's save landed");
}

#[tokio::test]
async fn importrange_follows_uploads_restores_sharing_and_the_bin() {
    use crate::live::tests::{Tab, edit, join_as, take_applied};
    use gridcraft_engine::core::{CellRef, Value as Cell};
    let (app, ip, boss) = owned().await;
    let g = post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "ann", "password": "annpassword"})).await;
    assert_eq!(g.status, 200);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    let mut ids = Vec::new();
    for (name, body) in [("Dest.csv", &b"x\n"[..]), ("Budget.csv", &b"1,2\n3,4\n"[..])] {
        let r = send(&app, &ip, "POST", &format!("/api/files?name={name}&as_is=1"), &boss, &[], body.to_vec()).await;
        ids.push(r.json["id"].as_str().unwrap().to_string());
    }
    let (dest, source) = (ids[0].clone(), ids[1].clone());
    let share = |id: &str, people: Value| {
        let (app, ip, boss, url) = (app.clone(), ip.clone(), boss.clone(), format!("/api/files/{id}/sharing"));
        async move { assert_eq!(post(&app, &ip, &url, &boss, json!({ "people": people })).await.status, 200) }
    };
    // Ann may edit the destination and view the source; she allows the pair.
    share(&dest, json!({"ann": "edit"})).await;
    share(&source, json!({"ann": "view"})).await;
    assert_eq!(post(&app, &ip, &format!("/api/files/{dest}/imports"), &ann, json!({"source": source})).await.status, 200);
    let ann_user = auth::users(&app.store).into_iter().find(|u| u.username == "ann");
    let mut d = join_as(&app, &dest, "c1", "tab-d", ann_user, true);
    let at = |t: &Tab| t.session.active().unwrap().wb.sheets[0].value(CellRef::parse("D1").unwrap());
    let error = |t: &mut Tab| {
        let list = t.session.execute("imports.list", json!({})).unwrap();
        list["imports"][0]["error"].as_str().unwrap_or_default().to_string()
    };
    edit(&app, &dest, &mut d, "cell.set", json!({"cell": "D1", "input": format!("=IMPORTRANGE(\"{source}\",\"A1:B2\")")}));
    take_applied(&mut d);
    take_applied(&mut d);
    assert_eq!(at(&d), Cell::number(1.0));

    // A new copy uploaded over the source (nobody has it open): read again from disk.
    let put = send(&app, &ip, "PUT", &format!("/api/files/{source}"), &boss, &[("if-match", "*")], b"7,2\n3,4\n".to_vec()).await;
    assert_eq!(put.status, 200);
    take_applied(&mut d);
    assert_eq!(at(&d), Cell::number(7.0), "upload");

    // The earlier version restored.
    let h = send(&app, &ip, "GET", &format!("/api/files/{source}/history"), &boss, &[], vec![]).await;
    let v = h.json["versions"][0]["v"].as_str().expect("a kept version").to_string();
    let r = send(
        &app,
        &ip,
        "POST",
        &format!("/api/files/{source}/versions/{}/restore", form_urlencoded::byte_serialize(v.as_bytes()).collect::<String>()),
        &boss,
        &[],
        vec![],
    )
    .await;
    assert_eq!(r.status, 200, "{:?}", r.json);
    take_applied(&mut d);
    assert_eq!(at(&d), Cell::number(1.0), "restore");

    // Ann, who allowed it, can no longer read the source: needsAccess at once; shared
    // again: the value comes back.
    share(&source, json!({"ann": "remove"})).await;
    take_applied(&mut d);
    assert_eq!(error(&mut d), "needsAccess");
    share(&source, json!({"ann": "view"})).await;
    take_applied(&mut d);
    assert_eq!((at(&d), error(&mut d)), (Cell::number(1.0), String::new()));

    // The source binned: notFound.
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/files/{source}"), &boss, &[], vec![]).await.status, 200);
    take_applied(&mut d);
    assert_eq!(error(&mut d), "notFound");
}

#[tokio::test]
async fn nothing_is_read_before_sign_in() {
    let (app, ip, boss) = owned().await;
    let big = vec![b'x'; 2 * 1024 * 1024];
    // Signed out: refused before the body is read, whatever its size.
    assert_eq!(send(&app, &ip, "PUT", "/api/files/abc", "", &[], big.clone()).await.status, 401);
    // Small requests: at most 1 MiB.
    assert_eq!(send(&app, &ip, "POST", "/api/login", "", &[], big.clone()).await.status, 413);
    assert_eq!(send(&app, &ip, "POST", "/api/folders?name=A", &boss, &[], big.clone()).await.status, 413);
    // A file: big is fine once signed in.
    let g = send(&app, &ip, "POST", "/api/files?name=Big.csv", &boss, &[], big).await;
    assert_eq!(g.status, 201, "{:?}", g.json);
    // Downloads are attachments; every answer has the safety headers.
    let g = send(&app, &ip, "GET", &format!("/api/files/{}", g.json["id"].as_str().unwrap()), &boss, &[], vec![]).await;
    assert_eq!(g.headers.get(header::CONTENT_DISPOSITION).unwrap(), "attachment");
    assert_eq!(g.headers.get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
    assert_eq!(g.headers.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(), "nosniff");
    assert!(g.headers.get(header::CONTENT_SECURITY_POLICY).unwrap().to_str().unwrap().contains("frame-ancestors 'none'"));
    assert_eq!(g.headers.get(header::REFERRER_POLICY).unwrap(), "same-origin");
}

#[tokio::test]
async fn public_links_expire_hide_download_and_take_a_password() {
    let (app, ip, boss) = owned().await;
    let id =
        send(&app, &ip, "POST", "/api/files?name=Pic.png&as_is=1", &boss, &[], b"PNGDATA".to_vec()).await.json["id"].as_str().unwrap().to_string();
    let sh = format!("/api/files/{id}/sharing");
    let g = post(&app, &ip, &sh, &boss, json!({"public": {"on": true, "expires": "2999-01-01", "no_download": true}})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(g.json["public"]["expires"], "2999-01-01");
    let t = g.json["public"]["token"].as_str().unwrap().to_string();
    let page = send(&app, &ip, "GET", &format!("/api/public/{t}"), "", &[], vec![]).await;
    assert_eq!(page.status, 200, "signed out");
    let html = String::from_utf8_lossy(&page.bytes).to_string();
    assert!(html.contains("/view") && !html.contains("Download"), "view only: no download button");
    assert_eq!(send(&app, &ip, "GET", &format!("/api/public/{t}/download"), "", &[], vec![]).await.status, 403);
    assert_eq!(send(&app, &ip, "GET", &format!("/api/public/{t}/view"), "", &[], vec![]).await.bytes, b"PNGDATA");
    // A public link shows no version history (card 151): not through its own pages, and not
    // through the file's history routes signed out.
    for url in [
        format!("/api/public/{t}/history"),
        format!("/api/public/{t}/versions"),
        format!("/api/files/{id}/history"),
        format!("/api/files/{id}/versions"),
    ] {
        let g = send(&app, &ip, "GET", &url, "", &[], vec![]).await;
        assert!(g.status >= 400 && g.json.get("versions").is_none(), "{url}: {} {:?}", g.status, g.json);
    }
    // Download allowed again.
    post(&app, &ip, &sh, &boss, json!({"public": {"on": true, "no_download": false}})).await;
    assert_eq!(send(&app, &ip, "GET", &format!("/api/public/{t}/download"), "", &[], vec![]).await.bytes, b"PNGDATA");
    // Password.
    post(&app, &ip, &sh, &boss, json!({"public": {"on": true, "password": "opensesame"}})).await;
    let dl = format!("/api/public/{t}/download");
    let get = |uri: String, cookie: String| {
        let (app, ip) = (app.clone(), ip.clone());
        async move { send(&app, &ip, "GET", &uri, &cookie, &[], vec![]).await }
    };
    assert_eq!(get(dl.clone(), String::new()).await.status, 200, "asks for the password");
    assert!(!get(dl.clone(), String::new()).await.bytes.starts_with(b"PNGDATA"));
    // The password goes in a form POST, never in the address.
    let unlock = |pw: &str| {
        let (app, ip, uri, body) = (app.clone(), ip.clone(), format!("/api/public/{t}"), format!("pw={pw}").into_bytes());
        async move { send(&app, &ip, "POST", &uri, "", &[("content-type", "application/x-www-form-urlencoded")], body).await }
    };
    let bad = unlock("nope").await;
    assert_eq!(bad.status, 401);
    assert!(bad.headers.get(header::SET_COOKIE).is_none());
    assert!(!get(format!("{dl}?pw=opensesame"), String::new()).await.bytes.starts_with(b"PNGDATA"), "?pw= no longer works");
    let ok = unlock("opensesame").await;
    assert_eq!(ok.status, 303);
    let set = ok.headers.get(header::SET_COOKIE).unwrap().to_str().unwrap().to_string();
    assert!(set.contains("HttpOnly") && set.contains(&format!("Path=/api/public/{t}")), "{set}");
    let cookie = set.split(';').next().unwrap().to_string();
    assert_eq!(get(dl.clone(), cookie.clone()).await.bytes, b"PNGDATA");
    assert!(!get(dl.clone(), "pl_x=1".into()).await.bytes.starts_with(b"PNGDATA"), "a made-up cookie is not a key");
    // Expired.
    post(&app, &ip, &sh, &boss, json!({"public": {"on": true, "expires": "2001-02-03"}})).await;
    let g = get(format!("/api/public/{t}"), cookie.clone()).await;
    assert_eq!(g.status, 410);
    assert!(String::from_utf8_lossy(&g.bytes).contains("This link has expired"));
    // Bad date refused; off removes it.
    assert_eq!(post(&app, &ip, &sh, &boss, json!({"public": {"on": true, "expires": "soon"}})).await.status, 400);
    let g = post(&app, &ip, &sh, &boss, json!({"public": {"on": false}})).await;
    assert_eq!(g.json["public"]["on"], false);
    assert_eq!(send(&app, &ip, "GET", &format!("/api/public/{t}"), "", &[], vec![]).await.status, 404);
}

#[tokio::test]
async fn other_sites_cant_send_requests() {
    let (app, ip, boss) = owned().await;
    let evil = [("origin", "https://evil.example")];
    let same = [("origin", "http://192.168.1.5:8080")];
    assert_eq!(send(&app, &ip, "POST", "/api/folders?name=A", &boss, &evil, vec![]).await.status, 403);
    assert_eq!(send(&app, &ip, "GET", "/api/live", &boss, &evil, vec![]).await.status, 403, "the live WebSocket");
    assert_eq!(send(&app, &ip, "POST", "/api/folders?name=A", &boss, &same, vec![]).await.status, 201);
    // StarDocs: a plain same-origin PUT of the file's bytes, no special headers.
    let g = send(&app, &ip, "POST", "/api/files?name=Doc.docx", &boss, &same, b"one".to_vec()).await;
    let id = g.json["id"].as_str().unwrap().to_string();
    let put = [("origin", "http://192.168.1.5:8080"), ("content-type", "application/octet-stream"), ("if-match", "*")];
    assert_eq!(send(&app, &ip, "PUT", &format!("/api/files/{id}"), &boss, &put, b"two".to_vec()).await.status, 200);
}

/// Saving over an existing file must say which version it was made from: no header or an empty
/// one is 428, `*` replaces on purpose, a stale version is 409, the current one is 200.
#[tokio::test]
async fn put_needs_if_match() {
    let (app, ip, boss) = owned().await;
    let g = send(&app, &ip, "POST", "/api/files?name=Doc.docx", &boss, &[], b"one".to_vec()).await;
    assert_eq!(g.status, 201);
    let id = g.json["id"].as_str().unwrap().to_string();
    let v1 = g.json["version"].as_str().unwrap().to_string();
    let uri = format!("/api/files/{id}");
    macro_rules! put {
        ($h:expr, $b:expr) => {
            send(&app, &ip, "PUT", &uri, &boss, &$h, $b.to_vec())
        };
    }
    assert_eq!(put!([], b"x").await.status, 428, "absent");
    let r = put!([("if-match", "")], b"x").await;
    assert_eq!(r.status, 428, "empty");
    assert!(r.json["error"].as_str().unwrap().contains("If-Match"));
    let get = send(&app, &ip, "GET", &uri, &boss, &[], vec![]).await;
    assert_eq!(get.bytes, b"one", "refused saves changed nothing");
    assert_eq!(put!([("if-match", "0-0")], b"x").await.status, 409, "mismatch");
    let h = [("if-match", v1.as_str())];
    let ok = put!(h, b"two").await;
    assert_eq!(ok.status, 200, "match");
    assert_ne!(ok.json["version"].as_str().unwrap(), v1);
    assert_eq!(put!(h, b"three").await.status, 409, "the old version is now stale");
    assert_eq!(put!([("if-match", "*")], b"three").await.status, 200, "explicit overwrite");
}

/// New from a template (every template): a copy "<name> (copy).<ext>" in the folder asked
/// for, holding the template's file; again → "(copy) (2)"; the templates themselves are
/// unchanged; someone without edit access to the folder can't; an unknown key is a 404.
#[tokio::test]
async fn new_from_template_copies_into_the_folder() {
    let (app, ip, boss) = owned().await;
    let g = post(&app, &ip, "/api/users", &boss, json!({"username": "vic", "name": "vic", "password": "vicpassword"})).await;
    assert_eq!(g.status, 200);
    let vic = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "vic", "password": "vicpassword"})).await);
    let folder = send(&app, &ip, "POST", "/api/folders?name=Work", &boss, &[], vec![]).await.json["path"].as_str().unwrap().to_string();
    let before: Vec<Vec<u8>> = starbase_templates::ALL.iter().map(|t| starbase_templates::bytes(t.key).unwrap().to_vec()).collect();
    for t in starbase_templates::ALL {
        let url = format!("/api/templates/{}?folder={folder}", t.key);
        let g = send(&app, &ip, "POST", &url, &boss, &[], vec![]).await;
        assert_eq!(g.status, 201, "{}: {:?}", t.key, g.json);
        assert_eq!(g.json["name"], format!("{} (copy).{}", t.name, t.kind.ext()), "{}", t.key);
        assert_eq!(g.json["folder"], folder.as_str(), "{}", t.key);
        let id = g.json["id"].as_str().unwrap().to_string();
        let got = send(&app, &ip, "GET", &format!("/api/files/{id}"), &boss, &[], vec![]).await;
        assert_eq!(got.status, 200, "{}", t.key);
        assert_eq!(got.bytes, starbase_templates::bytes(t.key).unwrap(), "{}: the copy is the template", t.key);
        let again = send(&app, &ip, "POST", &url, &boss, &[], vec![]).await;
        assert_eq!(again.json["name"], format!("{} (copy) (2).{}", t.name, t.kind.ext()), "{}", t.key);
        assert_eq!(send(&app, &ip, "POST", &url, &vic, &[], vec![]).await.status, 403, "{}: not vic's folder", t.key);
    }
    let after: Vec<Vec<u8>> = starbase_templates::ALL.iter().map(|t| starbase_templates::bytes(t.key).unwrap().to_vec()).collect();
    assert_eq!(before, after, "the templates are unchanged");
    // Card 305: a new file stays even when its tab is closed or refreshed untouched (James,
    // card 293 Q2). The old close beacon (POST /discard with the version it was made with)
    // must no longer remove it, nor put it in the bin.
    let enc = |s: &str| form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
    let g = send(&app, &ip, "POST", &format!("/api/templates/monthly-budget?folder={folder}"), &boss, &[], vec![]).await;
    let (id, name, ver) = (g.json["id"].as_str().unwrap(), g.json["name"].as_str().unwrap(), g.json["version"].as_str().unwrap());
    let d = format!("/api/files/{id}/discard?version={}&name={}", enc(ver), enc(name));
    let r = send(&app, &ip, "POST", &d, &boss, &[], vec![]).await;
    assert_ne!(r.json["discarded"], true, "the discard route is gone: {}", r.status);
    assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}"), &boss, &[], vec![]).await.status, 200, "the untouched new file is still there");
    assert_eq!(send(&app, &ip, "GET", "/api/bin", &boss, &[], vec![]).await.json.as_array().map_or(0, Vec::len), 0, "and not in the bin");
    // The Drive opened without `dir` (no folder known yet): the copy goes to the person's
    // own top folder, never to a folder with an empty name.
    for url in ["/api/templates/monthly-budget", "/api/templates/monthly-budget?folder="] {
        let g = send(&app, &ip, "POST", url, &boss, &[], vec![]).await;
        assert_eq!(g.status, 201, "{url}: {:?}", g.json);
        assert_eq!(g.json["folder"], "boss", "{url}: into the top folder");
        assert_eq!(send(&app, &ip, "POST", url, &vic, &[], vec![]).await.json["folder"], "vic", "{url}: vic's own top folder");
    }
    assert_eq!(send(&app, &ip, "POST", "/api/templates/nope", &boss, &[], vec![]).await.status, 404);
    assert_eq!(send(&app, &ip, "GET", "/api/templates/cv", &boss, &[], vec![]).await.status, 404);
}

/// Details > Activity: what happened to a file, newest first; a sharee (a viewer, not the
/// owner) reads it, a person with no access gets a 403.
#[tokio::test]
async fn file_activity_for_a_sharee_and_not_a_stranger() {
    let (app, ip, boss) = owned().await;
    for who in ["ann", "vic"] {
        let g = post(&app, &ip, "/api/users", &boss, json!({"username": who, "name": who, "password": format!("{who}password")})).await;
        assert_eq!(g.status, 200);
    }
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    let vic = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "vic", "password": "vicpassword"})).await);
    let id = send(&app, &ip, "POST", "/api/files?name=Letter.docx", &boss, &[], b"one".to_vec()).await.json["id"].as_str().unwrap().to_string();
    let url = format!("/api/files/{id}/activity");
    assert_eq!(send(&app, &ip, "GET", &url, &ann, &[], vec![]).await.status, 403, "no access yet");
    assert_eq!(send(&app, &ip, "GET", &url, &vic, &[], vec![]).await.status, 403, "a stranger sees nothing");
    assert_eq!(post(&app, &ip, &format!("/api/files/{id}/sharing"), &boss, json!({"people": {"ann": "view"}, "link": "view"})).await.status, 200);
    assert_eq!(send(&app, &ip, "POST", &format!("/api/files/{id}/rename?name=Memo"), &boss, &[], vec![]).await.status, 200);
    assert_eq!(send(&app, &ip, "PUT", &format!("/api/files/{id}"), &boss, &[("if-match", "*")], b"two".to_vec()).await.status, 200);
    let g = send(&app, &ip, "GET", &url, &ann, &[], vec![]).await;
    assert_eq!(g.status, 200, "a view-only sharee may read it: {:?}", g.json);
    let kinds: Vec<&str> = g.json["activity"].as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["edited", "renamed", "link", "shared", "created"], "newest first");
    assert_eq!(g.json["activity"][0]["by"], "boss");
    assert_eq!(g.json["activity"][3]["detail"], "ann (can view)");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// The file list and storage total are kept a few seconds per person (listcache.rs), but a
/// change (upload, rename, move, share, delete, a save) shows at once, and nobody is ever
/// given another person's answer.
#[tokio::test]
async fn list_cache_never_stale_never_shared() {
    let (app, ip, boss) = owned().await;
    for who in ["ann", "vic"] {
        let g = post(&app, &ip, "/api/users", &boss, json!({"username": who, "name": who, "password": format!("{who}password")})).await;
        assert_eq!(g.status, 200);
    }
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    let vic = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "vic", "password": "vicpassword"})).await);
    let names = |g: &Got| -> Vec<String> { g.json["files"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap().to_string()).collect() };
    let list = |who: String| {
        let (app, ip) = (app.clone(), ip.clone());
        async move { send(&app, &ip, "GET", "/api/files", &who, &[], vec![]).await }
    };
    let used = |who: String| {
        let (app, ip) = (app.clone(), ip.clone());
        async move { send(&app, &ip, "GET", "/api/usage", &who, &[], vec![]).await.json["files"].as_u64().unwrap() }
    };
    // Warm the cache for everyone, twice (the second is a hit).
    for who in [&boss, &ann, &vic] {
        list(who.clone()).await;
        assert!(names(&list(who.clone()).await).is_empty());
    }
    // Upload: shows at once for the uploader, and only for them.
    let id = send(&app, &ip, "POST", "/api/files?name=Mine.xlsx", &ann, &[], b"one".to_vec()).await.json["id"].as_str().unwrap().to_string();
    assert_eq!(names(&list(ann.clone()).await), ["Mine.xlsx"]);
    assert!(names(&list(vic.clone()).await).is_empty(), "another person's file never shows");
    assert_eq!(used(ann.clone()).await, 1);
    assert_eq!(used(ann.clone()).await, 1);
    assert_eq!(used(vic.clone()).await, 0);
    // Rename.
    assert_eq!(send(&app, &ip, "POST", &format!("/api/files/{id}/rename?name=Yours"), &ann, &[], vec![]).await.status, 200);
    assert_eq!(names(&list(ann.clone()).await), ["Yours.xlsx"]);
    // Share, then unshare: the other person's list changes at once.
    assert_eq!(post(&app, &ip, &format!("/api/files/{id}/sharing"), &ann, json!({"people": {"vic": "view"}})).await.status, 200);
    assert_eq!(names(&list(vic.clone()).await), ["Yours.xlsx"]);
    assert_eq!(post(&app, &ip, &format!("/api/files/{id}/sharing"), &ann, json!({"people": {"vic": "remove"}})).await.status, 200);
    assert!(names(&list(vic.clone()).await).is_empty(), "unsharing shows at once");
    // Save (size changes).
    let before = list(ann.clone()).await.json["files"][0]["size"].as_u64().unwrap();
    assert_eq!(send(&app, &ip, "PUT", &format!("/api/files/{id}"), &ann, &[("if-match", "*")], b"longer bytes".to_vec()).await.status, 200);
    assert_ne!(list(ann.clone()).await.json["files"][0]["size"].as_u64().unwrap(), before);
    // Move into a new folder.
    let made = send(&app, &ip, "POST", "/api/folders?name=Box&path=ann", &ann, &[], vec![]).await;
    assert!(made.status < 300, "{:?}", made.json);
    assert_eq!(send(&app, &ip, "POST", &format!("/api/files/{id}/move?folder=ann/Box"), &ann, &[], vec![]).await.status, 200);
    assert_eq!(list(ann.clone()).await.json["files"][0]["folder"], "ann/Box");
    // Delete.
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/files/{id}"), &ann, &[], vec![]).await.status, 200);
    assert!(names(&list(ann.clone()).await).is_empty());
    assert_eq!(used(ann.clone()).await, 0);
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Docs' version history: a document's saves become versions with who saved them; editors
/// see, name and restore them (a restore is a new version); viewers see the list and preview
/// versions but can't name or restore (card 151); signed-out callers see nothing.
#[tokio::test]
async fn document_version_history() {
    let (app, ip, boss) = owned().await;
    for who in ["ann", "vic"] {
        let g = post(&app, &ip, "/api/users", &boss, json!({"username": who, "name": who, "password": format!("{who}password")})).await;
        assert_eq!(g.status, 200);
    }
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    let vic = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "vic", "password": "vicpassword"})).await);
    let id = send(&app, &ip, "POST", "/api/files?name=Letter.docx", &boss, &[], b"one".to_vec()).await.json["id"].as_str().unwrap().to_string();
    let g = post(&app, &ip, &format!("/api/files/{id}/sharing"), &boss, json!({"people": {"ann": "edit", "vic": "view"}})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(send(&app, &ip, "PUT", &format!("/api/files/{id}"), &ann, &[("if-match", "*")], b"two".to_vec()).await.status, 200);
    let h = send(&app, &ip, "GET", &format!("/api/files/{id}/history"), &ann, &[], vec![]).await;
    assert_eq!(h.status, 200);
    assert_eq!(h.json["current"]["author"], "ann", "who saved the file as it is now");
    assert!(h.json["current"]["colour"].as_str().is_some_and(|c| c.starts_with('#')), "the author's account colour comes with it");
    assert_eq!((h.json["can_restore"].as_bool(), h.json["more"].as_bool()), (Some(true), Some(false)));
    let vs = h.json["versions"].as_array().unwrap().clone();
    assert_eq!(vs.len(), 1, "a .docx save keeps the earlier version: {vs:?}");
    assert_eq!(vs[0]["author"], "boss");
    let v = vs[0]["v"].as_str().unwrap().to_string();
    assert!(v.ends_with(".docx"), "{v}");
    // Viewers see the history and preview versions, told they can't restore; a request can't
    // claim otherwise. Signed out (public links have their own pages) sees nothing.
    for url in [format!("/api/files/{id}/history"), format!("/api/files/{id}/versions"), format!("/api/files/{id}/versions/{v}")] {
        assert_eq!(send(&app, &ip, "GET", &url, &vic, &[], vec![]).await.status, 200, "{url}");
        assert!(send(&app, &ip, "GET", &url, "", &[], vec![]).await.status >= 400, "signed out: {url}");
    }
    let h = send(&app, &ip, "GET", &format!("/api/files/{id}/history?can_restore=1"), &vic, &[], vec![]).await;
    assert_eq!(h.json["can_restore"], false, "{:?}", h.json);
    assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}/versions/{v}"), &vic, &[], vec![]).await.bytes, b"one");
    assert_eq!(send(&app, &ip, "POST", &format!("/api/files/{id}/versions/{v}/restore"), &vic, &[], vec![]).await.status, 403);
    assert_eq!(send(&app, &ip, "POST", &format!("/api/files/{id}/versions/current/name?name=X"), &vic, &[], vec![]).await.status, 403);
    // Name the current version; the next save carries the name to the version it becomes.
    let g = send(&app, &ip, "POST", &format!("/api/files/{id}/versions/current/name?name=Final%20draft"), &ann, &[], vec![]).await;
    assert_eq!(g.status, 200);
    // Restore the first version: a new version, nothing deleted, and the restorer is its author.
    let g = send(&app, &ip, "POST", &format!("/api/files/{id}/versions/{v}/restore"), &boss, &[], vec![]).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}"), &boss, &[], vec![]).await.bytes, b"one");
    let h = send(&app, &ip, "GET", &format!("/api/files/{id}/history"), &boss, &[], vec![]).await;
    assert_eq!(h.json["current"]["author"], "boss");
    assert!(h.json["current"]["restored_from"].is_i64(), "{:?}", h.json);
    let vs = h.json["versions"].as_array().unwrap();
    assert_eq!(vs.len(), 2, "{vs:?}");
    assert_eq!((vs[0]["author"].as_str(), vs[0]["name"].as_str()), (Some("ann"), Some("Final draft")));
    assert_eq!(vs[0]["auto"], "before-restore", "the restore keeps a Before restore version");
    assert_eq!(vs[1]["auto"], "", "{vs:?}");
    assert_eq!(vs[1]["summary"], "", "not a real .docx: no summary, tolerated");
    let named = vs[0]["v"].as_str().unwrap().to_string();
    assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}/versions/{named}"), &ann, &[], vec![]).await.bytes, b"two");
    // Undo = restore the Before restore version.
    let g = send(&app, &ip, "POST", &format!("/api/files/{id}/versions/{named}/restore"), &boss, &[], vec![]).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}"), &boss, &[], vec![]).await.bytes, b"two");
    // Paging: one at a time, oldest last; `before` an unknown version is a 404.
    let h = send(&app, &ip, "GET", &format!("/api/files/{id}/history?limit=1"), &boss, &[], vec![]).await;
    let first = h.json["versions"][0]["v"].as_str().unwrap().to_string();
    assert_eq!((h.json["versions"].as_array().unwrap().len(), h.json["more"].as_bool()), (1, Some(true)));
    let mut seen = vec![first.clone()];
    let mut before = first;
    loop {
        let h = send(&app, &ip, "GET", &format!("/api/files/{id}/history?limit=1&before={before}"), &boss, &[], vec![]).await;
        assert_eq!(h.status, 200, "{:?}", h.json);
        before = h.json["versions"][0]["v"].as_str().unwrap().to_string();
        seen.push(before.clone());
        if h.json["more"] == false {
            break;
        }
    }
    let full = send(&app, &ip, "GET", &format!("/api/files/{id}/history"), &boss, &[], vec![]).await;
    let all: Vec<String> = full.json["versions"].as_array().unwrap().iter().map(|e| e["v"].as_str().unwrap().to_string()).collect();
    assert_eq!(seen, all, "pages add up to the whole list");
    assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}/history?before=nope"), &boss, &[], vec![]).await.status, 404);
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Drive "Manage versions" for any file: a new revision put over xlsx, pptx, a photo or a text
/// file keeps the old one; an editor restores it; a viewer may look but not restore, a stranger gets 403.
#[tokio::test]
async fn any_file_keeps_versions() {
    let (app, ip, boss) = owned().await;
    for who in ["ann", "vic", "eve"] {
        let g = post(&app, &ip, "/api/users", &boss, json!({"username": who, "name": who, "password": format!("{who}password")})).await;
        assert_eq!(g.status, 200);
    }
    let mut cookies = Vec::new();
    for who in ["ann", "vic", "eve"] {
        cookies.push(cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": who, "password": format!("{who}password")})).await));
    }
    let (ann, vic, eve) = (cookies[0].clone(), cookies[1].clone(), cookies[2].clone());
    for name in ["a.xlsx", "deck.pptx", "pic.png", "notes.txt"] {
        let id = send(&app, &ip, "POST", &format!("/api/files?name={name}&as_is=1"), &boss, &[], b"one".to_vec()).await.json["id"]
            .as_str()
            .unwrap()
            .to_string();
        let g = post(&app, &ip, &format!("/api/files/{id}/sharing"), &boss, json!({"people": {"ann": "edit", "vic": "view"}})).await;
        assert_eq!(g.status, 200, "{name}");
        assert_eq!(send(&app, &ip, "PUT", &format!("/api/files/{id}"), &ann, &[("if-match", "*")], b"two".to_vec()).await.status, 200);
        let h = send(&app, &ip, "GET", &format!("/api/files/{id}/history"), &ann, &[], vec![]).await;
        let vs = h.json["versions"].as_array().unwrap().clone();
        assert_eq!(vs.len(), 1, "{name}: {vs:?}");
        assert_eq!((vs[0]["author"].as_str(), vs[0]["size"].as_u64()), (Some("boss"), Some(3)), "{name}");
        let v = vs[0]["v"].as_str().unwrap().to_string();
        for (who, cookie) in [("viewer", &vic), ("stranger", &eve)] {
            for url in [format!("/api/files/{id}/history"), format!("/api/files/{id}/versions"), format!("/api/files/{id}/versions/{v}")] {
                let want = if who == "viewer" { 200 } else { 403 };
                assert_eq!(send(&app, &ip, "GET", &url, cookie, &[], vec![]).await.status, want, "{name} {who} {url}");
            }
            assert_eq!(
                send(&app, &ip, "POST", &format!("/api/files/{id}/versions/{v}/restore"), cookie, &[], vec![]).await.status,
                403,
                "{name} {who}"
            );
        }
        assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}/versions/{v}"), &ann, &[], vec![]).await.bytes, b"one");
        let g = send(&app, &ip, "POST", &format!("/api/files/{id}/versions/{v}/restore"), &ann, &[], vec![]).await;
        assert_eq!(g.status, 200, "{name}: {:?}", g.json);
        assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}"), &boss, &[], vec![]).await.bytes, b"one");
        let h = send(&app, &ip, "GET", &format!("/api/files/{id}/history"), &ann, &[], vec![]).await;
        assert_eq!(h.json["versions"].as_array().unwrap().len(), 2, "{name}: the restore keeps the version it replaced");
    }
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[tokio::test]
async fn removing_someone_moves_their_folder_to_the_owner() {
    let (app, ip, boss) = owned().await;
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "Ann", "password": "annpassword"})).await.status, 200);
    std::fs::write(app.store.full("ann/Notes.csv"), "a,b").unwrap();
    let g = send(&app, &ip, "DELETE", "/api/users?username=ann", &boss, &[], vec![]).await;
    assert_eq!((g.status, g.json["folder"].as_str()), (200, Some("boss/Removed – ann")));
    assert!(app.store.full("boss/Removed – ann/Notes.csv").is_file());
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "Ann 2", "password": "annpassword"})).await.status, 200);
    let g = post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await;
    let files = send(&app, &ip, "GET", "/api/files", &cookie_of(&g), &[], vec![]).await;
    assert_eq!(files.json["files"], json!([]), "the new ann starts empty");
}

/// StarDocs sends a picture of a document; the home screen gets it back until the file changes.
#[tokio::test]
async fn documents_picture_round_trip() {
    let app = app(false);
    std::fs::write(app.store.root.join("Letter.docx"), b"doc").unwrap();
    let id = app.store.synced_index().unwrap().keys().next().unwrap().clone();
    let full = app.store.full("Letter.docx");
    let v = app.store.version_of(&full).unwrap();
    let ip = address();
    let url = format!("/api/files/{id}/thumb");
    assert_eq!(send(&app, &ip, "GET", &url, "", &[], vec![]).await.status, 404, "no picture yet");
    let pic = tiny_skia::Pixmap::new(thumbs::WIDTH, thumbs::HEIGHT).unwrap().encode_png().unwrap();
    assert_eq!(send(&app, &ip, "PUT", &format!("{url}?version=0-0"), "", &[], pic.clone()).await.status, 409);
    let g = send(&app, &ip, "PUT", &format!("{url}?version={v}"), "", &[], pic.clone()).await;
    assert_eq!((g.status, g.json), (200, json!({"ok": true})));
    let g = send(&app, &ip, "GET", &url, "", &[], vec![]).await;
    assert_eq!((g.status, &g.bytes), (200, &pic));
    let etag = g.headers[header::ETAG].to_str().unwrap().to_string();
    assert_eq!(send(&app, &ip, "GET", &url, "", &[("if-none-match", &etag)], vec![]).await.status, 304);
    // Saved again (StarDocs hasn't sent the new picture yet): the old one stays until it does
    // (card 266), and is not mistaken for the new one (a different etag).
    std::fs::write(&full, b"a longer document").unwrap();
    let g = send(&app, &ip, "GET", &url, "", &[], vec![]).await;
    assert_eq!((g.status, &g.bytes), (200, &pic));
    let v2 = app.store.version_of(&full).unwrap();
    let newer = tiny_skia::Pixmap::new(thumbs::WIDTH, thumbs::HEIGHT / 2).unwrap().encode_png().unwrap();
    let g = send(&app, &ip, "PUT", &format!("{url}?version={v2}"), "", &[], newer).await;
    assert_eq!(g.status, 200);
    let g = send(&app, &ip, "GET", &url, "", &[], vec![]).await;
    assert_ne!(g.bytes, pic, "the new picture replaces the old one");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Card 638: Drive repaints the light and the dark picture together, so `exact=1` gives only the
/// asked look of exactly the asked version, never what stands in for it otherwise.
#[tokio::test]
async fn an_exact_picture_is_never_another_version_or_look() {
    let app = app(false);
    std::fs::write(app.store.root.join("Letter.docx"), b"doc").unwrap();
    let id = app.store.synced_index().unwrap().keys().next().unwrap().clone();
    let full = app.store.full("Letter.docx");
    let ip = address();
    let url = format!("/api/files/{id}/thumb");
    let pic = |h: u32| tiny_skia::Pixmap::new(thumbs::WIDTH, h).unwrap().encode_png().unwrap();
    let get = async |q: String| {
        let g = send(&app, &ip, "GET", &format!("{url}?{q}"), "", &[], vec![]).await;
        (g.status == 200).then_some(g.bytes)
    };
    let put = async |q: String, png: Vec<u8>| send(&app, &ip, "PUT", &format!("{url}?{q}"), "", &[], png).await.status;
    let v = app.store.version_of(&full).unwrap();
    let (light, dark) = (pic(40), pic(41));
    assert_eq!(put(format!("version={v}"), light.clone()).await, 200);
    assert_eq!(get(format!("exact=1&version={v}")).await, Some(light.clone()));
    assert_eq!(get(format!("exact=1&version={v}&dark=1")).await, None, "the light one doesn't stand in for the dark one");
    assert_eq!(get("dark=1".into()).await, Some(light.clone()), "as it does for everybody else");
    assert_eq!(put(format!("version={v}&dark=1"), dark.clone()).await, 200);
    assert_eq!(get(format!("exact=1&version={v}&dark=1")).await, Some(dark.clone()));
    assert_eq!((get("exact=1".into()).await, get("exact=1&version=0-0".into()).await), (None, None));
    // Saved: the light picture of the new version is there, the dark one is still the old version's.
    std::fs::write(&full, b"a longer document").unwrap();
    let v2 = app.store.version_of(&full).unwrap();
    let light2 = pic(42);
    assert_eq!(put(format!("version={v2}"), light2.clone()).await, 200);
    assert_eq!(get(format!("exact=1&version={v2}")).await, Some(light2.clone()));
    assert_eq!(get(format!("exact=1&version={v2}&dark=1")).await, None);
    for look in ["", "&dark=1"] {
        assert_eq!(get(format!("exact=1&version={v}{look}")).await, None, "a list read before the save: the old version is gone");
    }
    assert_eq!(get("dark=1".into()).await, Some(light2), "without exact this version's light one stands in, as before");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Card 235: the server draws a Kanban board's picture (columns and card titles), new for
/// each saved version, as it does a spreadsheet's.
#[tokio::test]
async fn boards_get_a_drawn_picture() {
    let app = app(false);
    let full = app.store.full("Plan.kanban");
    std::fs::write(
        &full,
        br#"{"columns":[{"name":"To do","limit":null,"colour":[26,115,232],"cards":[{"title":"Write","description":"","label":""}]}]}"#,
    )
    .unwrap();
    let id = app.store.synced_index().unwrap().keys().next().unwrap().clone();
    let ip = address();
    let url = format!("/api/files/{id}/thumb");
    let g = send(&app, &ip, "GET", &url, "", &[], vec![]).await;
    assert_eq!((g.status, &g.bytes[1..4]), (200, &b"PNG"[..]), "a board's picture");
    assert_eq!(thumbs::png_size(&g.bytes), Ok((thumbs::WIDTH, thumbs::HEIGHT)));
    std::fs::write(&full, br#"{"columns":[{"name":"Done","limit":null,"cards":[]},{"name":"Later","limit":null,"cards":[]}]}"#).unwrap();
    let g2 = send(&app, &ip, "GET", &url, "", &[], vec![]).await;
    assert_eq!(g2.status, 200);
    assert_ne!(g2.bytes, g.bytes, "a new picture for the new version");
    std::fs::write(&full, b"not json").unwrap();
    assert_eq!(send(&app, &ip, "GET", &url, "", &[], vec![]).await.status, 404, "a broken board shows the icon");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[tokio::test]
async fn a_second_app_in_a_folder_of_the_site() {
    // The Starbase image: StarSheets at the top of SITE, StarDocs in SITE/docs.
    let site = crate::testapp::temp_folder("starsheets-site");
    std::fs::create_dir_all(site.join("docs")).unwrap();
    std::fs::write(site.join("index.html"), b"sheets").unwrap();
    std::fs::write(site.join("docs/index.html"), b"docs").unwrap();
    std::fs::write(site.join("docs/app-0123456789abcdef_bg.wasm"), b"\0asm").unwrap();
    std::fs::write(site.join("docs/app-0123456789abcdef_bg.wasm.gz"), b"zipped").unwrap();
    let none = HeaderMap::new();
    let body = |r: Response<Body>| async move { axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap().to_vec() };

    let r = serve_site(&site, "/docs", Some("file=1"), &none).await;
    assert_eq!(r.status(), 308);
    assert_eq!(r.headers()[header::LOCATION], "docs/?file=1");
    assert_eq!(body(serve_site(&site, "/docs/", None, &none).await).await, b"docs");
    assert_eq!(body(serve_site(&site, "/", None, &none).await).await, b"sheets");

    let mut gzip = HeaderMap::new();
    gzip.insert(header::ACCEPT_ENCODING, "gzip, br".parse().unwrap());
    let r = serve_site(&site, "/docs/app-0123456789abcdef_bg.wasm", None, &gzip).await;
    assert_eq!(r.headers()[header::CONTENT_TYPE], "application/wasm");
    assert_eq!(r.headers()[header::CONTENT_ENCODING], "gzip");
    assert!(r.headers()[header::CACHE_CONTROL].to_str().unwrap().contains("immutable"));
    assert_eq!(body(r).await, b"zipped");

    // Brotli is preferred when offered and present; gzip-only clients still get gzip.
    std::fs::write(site.join("docs/app-0123456789abcdef_bg.wasm.br"), b"brotlied").unwrap();
    let r = serve_site(&site, "/docs/app-0123456789abcdef_bg.wasm", None, &gzip).await;
    assert_eq!(r.headers()[header::CONTENT_ENCODING], "br");
    assert_eq!(r.headers()[header::VARY], "Accept-Encoding");
    assert_eq!(r.headers()[header::CONTENT_LENGTH], "8");
    assert_eq!(body(r).await, b"brotlied");
    let mut only_gzip = HeaderMap::new();
    only_gzip.insert(header::ACCEPT_ENCODING, "gzip, br;q=0".parse().unwrap());
    let r = serve_site(&site, "/docs/app-0123456789abcdef_bg.wasm", None, &only_gzip).await;
    assert_eq!(r.headers()[header::CONTENT_ENCODING], "gzip");
    let r = serve_site(&site, "/docs/app-0123456789abcdef_bg.wasm", None, &none).await;
    assert!(r.headers().get(header::CONTENT_ENCODING).is_none());
    assert_eq!(body(r).await, b"\0asm");

    // Fonts: right type, compressed when offered, revalidated by ETag (no hash in the name).
    std::fs::write(site.join("Font-Regular.ttf"), b"ttfdata").unwrap();
    std::fs::write(site.join("Font-Regular.ttf.br"), b"ttfbr").unwrap();
    let r = serve_site(&site, "/Font-Regular.ttf", None, &gzip).await;
    assert_eq!(r.headers()[header::CONTENT_TYPE], "font/ttf");
    assert_eq!(r.headers()[header::CONTENT_ENCODING], "br");
    let tag = r.headers()[header::ETAG].to_str().unwrap().to_string();
    assert_eq!(r.headers()[header::CACHE_CONTROL], "no-cache");
    let mut again = gzip.clone();
    again.insert(header::IF_NONE_MATCH, tag.parse().unwrap());
    assert_eq!(serve_site(&site, "/Font-Regular.ttf", None, &again).await.status(), 304);
    let _ = std::fs::remove_dir_all(&site);
}

// ------------------------------------------------------------ desktop apps (devices.rs)

pub(crate) const SAME: (&str, &str) = ("origin", "http://192.168.1.5:8080");
const EVIL: (&str, &str) = ("origin", "https://evil.example");

/// A desktop app asking to connect: (device_code, user_code).
pub(crate) async fn start_device(app: &Shared, ip: &str, name: &str) -> (String, String) {
    let g = post(app, ip, "/api/devices/start", "", json!({ "name": name })).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let uc = g.json["user_code"].as_str().unwrap().to_string();
    assert_eq!(g.json["verify_url"], "http://192.168.1.5:8080/api/connect", "never with the code in it");
    (g.json["device_code"].as_str().unwrap().to_string(), uc)
}

pub(crate) async fn approve(app: &Shared, ip: &str, cookie: &str, extra: &[(&str, &str)], code: &str, allow: bool) -> Got {
    send(app, ip, "POST", "/api/devices/approve", cookie, extra, serde_json::to_vec(&json!({ "code": code, "allow": allow })).unwrap()).await
}

pub(crate) async fn poll_device(app: &Shared, ip: &str, dc: &str) -> Got {
    post(app, ip, "/api/devices/poll", "", json!({ "device_code": dc })).await
}

/// A device token for the account signed in with `cookie`, through the whole flow.
async fn device_token(app: &Shared, ip: &str, cookie: &str, name: &str) -> String {
    let (dc, uc) = start_device(app, ip, name).await;
    assert_eq!(approve(app, ip, cookie, &[SAME], &uc, true).await.status, 200);
    let g = poll_device(app, ip, &dc).await;
    assert_eq!(g.json["status"], "ok", "{:?}", g.json);
    g.json["token"].as_str().unwrap().to_string()
}

fn bearer(t: &str) -> String {
    format!("Bearer {t}")
}

pub(crate) fn body_of(v: Value) -> Vec<u8> {
    serde_json::to_vec(&v).unwrap()
}

#[tokio::test]
async fn desktop_sign_in_needs_the_person_in_their_browser() {
    let (app, ip, boss) = owned().await;
    let (dc, uc) = start_device(&app, &ip, "Work laptop").await;
    assert_eq!(uc.len(), 9, "ABCD-EFGH");
    assert_eq!(poll_device(&app, &ip, &dc).await.json["status"], "pending");
    // The connect page's questions need a browser session.
    let ask = format!("/api/devices/code?code={uc}");
    assert_eq!(send(&app, &ip, "GET", &ask, "", &[], vec![]).await.status, 401);
    let g = send(&app, &ip, "GET", &ask, &boss, &[], vec![]).await;
    assert_eq!((g.status, g.json["name"].as_str()), (200, Some("Work laptop")));
    // Where it came from, so a request someone else started stands out.
    assert_eq!((g.json["from"].as_str(), g.json["same_place"].as_bool()), (Some(ip.as_str()), Some(true)));
    let elsewhere = send(&app, &address(), "GET", &ask, &boss, &[], vec![]).await;
    assert_eq!(elsewhere.json["same_place"], false);
    // Approving: signed in, from this site's own page (CSRF: another site, or no Origin, is refused).
    assert_eq!(approve(&app, &ip, "", &[SAME], &uc, true).await.status, 401, "signed in");
    assert_eq!(approve(&app, &ip, &boss, &[EVIL], &uc, true).await.status, 403, "another site");
    assert_eq!(approve(&app, &ip, &boss, &[], &uc, true).await.status, 403, "no Origin");
    assert_eq!(poll_device(&app, &ip, &dc).await.json["status"], "pending", "none of those counted");
    // A device token can't approve another device (only the person, in their browser).
    let other = device_token(&app, &ip, &boss, "Other").await;
    let other = bearer(&other);
    assert_eq!(approve(&app, &ip, "", &[SAME, ("authorization", &other)], &uc, true).await.status, 401);
    assert_eq!(approve(&app, &ip, &boss, &[SAME, ("authorization", &other)], &uc, true).await.status, 401, "with a token, the cookie isn't read");
    assert_eq!(approve(&app, &ip, &boss, &[SAME], &uc.to_lowercase(), true).await.status, 200, "typed in lower case");
    assert_eq!(approve(&app, &ip, &boss, &[SAME], &uc, true).await.status, 404, "a code is used once");
    let g = poll_device(&app, &ip, &dc).await;
    assert_eq!(g.json["status"], "ok");
    assert_eq!(g.json["user"]["username"], "boss");
    let token = g.json["token"].as_str().unwrap().to_string();
    assert_eq!(poll_device(&app, &ip, &dc).await.json["status"], "unknown", "the token is handed out once");
    // The token signs the app in on the API (no Origin: not a browser).
    let auth = bearer(&token);
    assert_eq!(send(&app, &ip, "GET", "/api/files", "", &[("authorization", &auth)], vec![]).await.status, 200);
    let g = send(&app, &ip, "POST", "/api/folders?name=Desk", "", &[("authorization", &auth)], vec![]).await;
    assert_eq!(g.status, 201, "{:?}", g.json);
    // Never in the log, nor in the server's own files.
    let log = std::fs::read_to_string(app.store.meta().join("log.txt")).unwrap_or_default();
    assert!(log.contains("allowed a desktop app") && !log.contains(&token));
    for f in std::fs::read_dir(app.store.meta()).unwrap() {
        let text = std::fs::read_to_string(f.unwrap().path()).unwrap_or_default();
        assert!(!text.contains(&token[devices::PREFIX.len()..]));
    }
    // A new password between "Allow" and the app collecting the token: it never works.
    let (dc, uc) = start_device(&app, &ip, "Slow app").await;
    assert_eq!(approve(&app, &ip, &boss, &[SAME], &uc, true).await.status, 200);
    let g =
        send(&app, &ip, "POST", "/api/me", &boss, &[SAME], body_of(json!({"current_password": "bosspassword", "password": "bossnewpassword"}))).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let boss = cookie_of(&g);
    let g = poll_device(&app, &ip, &dc).await;
    assert_eq!((g.status, g.json["status"].as_str(), g.json.get("token")), (403, Some("denied"), None));
    // A proxy's own Basic password (browsers resend it by themselves) changes nothing: the
    // cookie still signs in, and another site is still refused.
    let basic = ("authorization", "Basic dXNlcjpwYXNz");
    assert_eq!(send(&app, &ip, "GET", "/api/files", &boss, &[basic], vec![]).await.status, 200);
    assert_eq!(send(&app, &ip, "POST", "/api/folders?name=Z", "", &[EVIL, basic], vec![]).await.status, 403);
    // Not allowed.
    let (dc, uc) = start_device(&app, &ip, "Stranger").await;
    assert_eq!(approve(&app, &ip, &boss, &[SAME], &uc, false).await.status, 200);
    assert_eq!(poll_device(&app, &ip, &dc).await.json["status"], "denied");
    assert_eq!(send(&app, &ip, "GET", "/api/devices/code?code=XXXX-XXXX", &boss, &[], vec![]).await.status, 404);
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[tokio::test]
async fn device_tokens_get_their_account_rights_and_no_more() {
    let (app, ip, boss) = owned().await;
    let g =
        send(&app, &ip, "POST", "/api/users", &boss, &[SAME], body_of(json!({"username": "ann", "name": "Ann", "password": "annpassword"}))).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    let token = device_token(&app, &ip, &ann, "Ann's laptop").await;
    let auth = bearer(&token);
    let me = send(&app, &ip, "GET", "/api/info", "", &[("authorization", &auth)], vec![]).await;
    assert_eq!(me.json["user"]["username"], "ann");
    // Owner-only: no.
    let eve = body_of(json!({"username": "eve", "name": "Eve", "password": "evepassword"}));
    assert_eq!(send(&app, &ip, "POST", "/api/users", "", &[("authorization", &auth)], eve.clone()).await.status, 403);
    assert_eq!(send(&app, &ip, "GET", "/api/devices?username=boss", "", &[("authorization", &auth)], vec![]).await.status, 403);
    // Cross-site: a token without cookies is the app's own (nothing ambient for another site
    // to borrow); with the browser's cookies too, another site is refused, and the cookie
    // never adds anything: a wrong token with the owner's cookie is simply signed out.
    assert_eq!(send(&app, &ip, "POST", "/api/folders?name=X", "", &[EVIL, ("authorization", &auth)], vec![]).await.status, 201);
    assert_eq!(send(&app, &ip, "POST", "/api/folders?name=Y", &boss, &[EVIL, ("authorization", &auth)], vec![]).await.status, 403);
    assert_eq!(send(&app, &ip, "GET", "/api/files", &boss, &[("authorization", "Bearer sbd_wrong")], vec![]).await.status, 401);
    let g = send(&app, &ip, "POST", "/api/users", &boss, &[SAME, ("authorization", &auth)], eve).await;
    assert_eq!(g.status, 403, "Ann's token with the owner's cookie is still Ann");
    // Your devices, and the owner in People.
    let g = send(&app, &ip, "GET", "/api/devices", "", &[("authorization", &auth)], vec![]).await;
    assert_eq!(g.json.as_array().unwrap().len(), 1);
    assert_eq!(g.json[0]["current"], true);
    assert_eq!(g.json[0]["name"], "Ann's laptop");
    let g = send(&app, &ip, "GET", "/api/devices?username=ann", &boss, &[], vec![]).await;
    let id = g.json[0]["id"].as_str().unwrap().to_string();
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/devices?username=ann&id={id}"), &boss, &[SAME], vec![]).await.status, 200);
    assert_eq!(send(&app, &ip, "GET", "/api/files", "", &[("authorization", &auth)], vec![]).await.status, 401, "removed: stops at once");
    // The app disconnecting itself; a new password removes every device.
    let t2 = bearer(&device_token(&app, &ip, &ann, "Desk").await);
    assert_eq!(send(&app, &ip, "DELETE", "/api/devices?id=this", "", &[("authorization", &t2)], vec![]).await.status, 200);
    assert_eq!(send(&app, &ip, "GET", "/api/files", "", &[("authorization", &t2)], vec![]).await.status, 401);
    let t3 = bearer(&device_token(&app, &ip, &ann, "Desk").await);
    let g =
        send(&app, &ip, "POST", "/api/me", &ann, &[SAME], body_of(json!({"current_password": "annpassword", "password": "a new password"}))).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(send(&app, &ip, "GET", "/api/files", "", &[("authorization", &t3)], vec![]).await.status, 401);
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Reads one WebSocket frame from the server: (opcode, payload).
pub(crate) async fn read_frame(s: &mut tokio::net::TcpStream) -> Option<(u8, Vec<u8>)> {
    use tokio::io::AsyncReadExt;
    let mut h = [0u8; 2];
    s.read_exact(&mut h).await.ok()?;
    let len = match h[1] & 0x7f {
        126 => {
            let mut l = [0u8; 2];
            s.read_exact(&mut l).await.ok()?;
            u16::from_be_bytes(l) as usize
        }
        127 => {
            let mut l = [0u8; 8];
            s.read_exact(&mut l).await.ok()?;
            u64::from_be_bytes(l) as usize
        }
        n => n as usize,
    };
    let mut body = vec![0u8; len];
    s.read_exact(&mut body).await.ok()?;
    Some((h[0] & 0x0f, body))
}

/// Opens `/api/folders/live` over a real socket with a device token and sends `watch`.
async fn folder_socket(app: &Shared, token: &str, watch: Value) -> tokio::net::TcpStream {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let served = router(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, served).await });
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    let req = format!(
        "GET /api/folders/live HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\nAuthorization: Bearer {token}\r\n\r\n"
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut b = [0u8; 1];
        s.read_exact(&mut b).await.unwrap();
        head.push(b[0]);
    }
    assert!(head.starts_with(b"HTTP/1.1 101"), "{}", String::from_utf8_lossy(&head));
    let body = serde_json::to_vec(&watch).unwrap();
    assert!(body.len() < 126);
    let mask = [1u8, 2, 3, 4];
    let mut frame = vec![0x81u8, 0x80 | body.len() as u8];
    frame.extend_from_slice(&mask);
    frame.extend(body.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    s.write_all(&frame).await.unwrap();
    // The answer to the watch list: which of them are live (none here: no change source).
    let (op, b) = tokio::time::timeout(Duration::from_secs(10), read_frame(&mut s)).await.unwrap().unwrap();
    assert_eq!(op, 1);
    assert_eq!(serde_json::from_slice::<Value>(&b).unwrap(), json!({"live": []}));
    s
}

/// The next text message within `wait`, if any.
pub(crate) async fn next_text(s: &mut tokio::net::TcpStream, wait: Duration) -> Option<Value> {
    loop {
        let (op, b) = tokio::time::timeout(wait, read_frame(s)).await.ok()??;
        if op == 1 {
            return serde_json::from_slice(&b).ok();
        }
    }
}

/// Card 296: a change in folder X reaches a tab watching X, with only the tab's own number
/// (never a path); not a tab watching Y, and never someone who can't see X. Sharing X lets
/// them hear it; the share ending stops it again.
#[tokio::test]
async fn folder_changes_reach_only_tabs_that_watch_and_may_see_the_folder() {
    let (app, ip, boss) = owned().await;
    for name in ["X", "Y"] {
        assert_eq!(send(&app, &ip, "POST", &format!("/api/folders?name={name}"), &boss, &[SAME], vec![]).await.status, 201);
    }
    let g =
        send(&app, &ip, "POST", "/api/users", &boss, &[SAME], body_of(json!({"username": "ann", "name": "Ann", "password": "annpassword"}))).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    let boss_token = device_token(&app, &ip, &boss, "Boss laptop").await;
    let ann_token = device_token(&app, &ip, &ann, "Ann laptop").await;
    let mut on_x = folder_socket(&app, &boss_token, json!({"watch": [[7, "boss/X"]]})).await;
    let mut on_y = folder_socket(&app, &boss_token, json!({"watch": [[8, "boss/Y"]]})).await;
    let mut stranger = folder_socket(&app, &ann_token, json!({"watch": [[9, "boss/X"]]})).await;
    let started = std::time::Instant::now();
    folderlive::folder_changed(&app.store.root, "boss/X");
    let got = next_text(&mut on_x, Duration::from_secs(5)).await;
    assert_eq!(got, Some(json!({"changed": [7]})), "the tab showing X hears it, by its own number only");
    assert!(started.elapsed() < Duration::from_secs(1), "within a second");
    assert_eq!(next_text(&mut on_y, Duration::from_millis(400)).await, None, "the tab showing Y hears nothing");
    assert_eq!(next_text(&mut stranger, Duration::from_millis(400)).await, None, "someone who can't see X hears nothing");
    // A change in Y reaches only the Y tab.
    folderlive::folder_changed(&app.store.root, "boss/Y");
    assert_eq!(next_text(&mut on_y, Duration::from_secs(5)).await, Some(json!({"changed": [8]})));
    assert_eq!(next_text(&mut on_x, Duration::from_millis(400)).await, None);
    // Another server's store with the same folder name: nobody here hears it.
    folderlive::folder_changed(std::path::Path::new("/elsewhere"), "boss/X");
    assert_eq!(next_text(&mut on_x, Duration::from_millis(400)).await, None);
    // Paths that try to leave the store are never watched.
    assert_eq!(folderlive::parse_watch(&json!({"watch": [[1, "../etc"], [2, "boss/X"]]})), Some(vec![(2, "boss/X".to_string())]));
    // The rule itself, through the store's sharing: Ann may not see boss/X until it is shared.
    assert!(!folderlive::can_see(&app.store, true, auth::check(&app.store, "ann", "annpassword").as_ref(), "boss/X"));
    assert!(folderlive::can_see(&app.store, true, auth::check(&app.store, "ann", "annpassword").as_ref(), "ann"));
}

/// A removed device's open live connection ends at once (over a real socket).
#[tokio::test]
async fn removing_a_device_ends_its_live_connection() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (app, ip, boss) = owned().await;
    let token = device_token(&app, &ip, &boss, "Laptop").await;
    let g = send(&app, &ip, "POST", "/api/files?name=t.csv", &boss, &[SAME], b"a,b\n1,2\n".to_vec()).await;
    let file = g.json["id"].as_str().unwrap().to_string();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let served = router(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, served).await });
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    let req = format!(
        "GET /api/live HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\nAuthorization: Bearer {token}\r\n\r\n"
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut b = [0u8; 1];
        s.read_exact(&mut b).await.unwrap();
        head.push(b[0]);
    }
    assert!(head.starts_with(b"HTTP/1.1 101"), "{}", String::from_utf8_lossy(&head));
    // One masked text frame: the hello.
    let hello = serde_json::to_vec(&starsheets_sync::ToServer::Hello {
        file,
        build: "test".into(),
        client: "t1".into(),
        protocol: starsheets_sync::PROTOCOL,
        have: None,
        page: None,
        last: None,
    })
    .unwrap();
    let mut frame = vec![0x81u8];
    if hello.len() < 126 {
        frame.push(0x80 | hello.len() as u8);
    } else {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(hello.len() as u16).to_be_bytes());
    }
    let mask = [1u8, 2, 3, 4];
    frame.extend_from_slice(&mask);
    frame.extend(hello.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    s.write_all(&frame).await.unwrap();
    // The welcome: the app is in.
    let (op, _) = tokio::time::timeout(Duration::from_secs(10), read_frame(&mut s)).await.unwrap().unwrap();
    assert!(op == 1 || op == 2, "a message");
    // The owner removes the device in the browser.
    let g = send(&app, &ip, "GET", "/api/devices", &boss, &[], vec![]).await;
    let id = g.json[0]["id"].as_str().unwrap().to_string();
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/devices?id={id}"), &boss, &[SAME], vec![]).await.status, 200);
    let mut told = false;
    loop {
        match tokio::time::timeout(Duration::from_secs(10), read_frame(&mut s)).await.expect("the connection ends at once") {
            Some((1, body)) if String::from_utf8_lossy(&body).contains("disconnected from your account") => told = true,
            Some((8, _)) | None => break,
            Some(_) => {}
        }
    }
    assert!(told, "the app is told why");
    // And it can't connect again.
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    s.write_all(req.as_bytes()).await.unwrap();
    let mut head = [0u8; 12];
    s.read_exact(&mut head).await.unwrap();
    assert_eq!(&head, b"HTTP/1.1 401");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[tokio::test]
async fn the_connect_page_is_served() {
    let (app, ip, _) = owned().await;
    let g = send(&app, &ip, "GET", "/api/connect?code=ABCD-EFGH", "", &[], vec![]).await;
    assert_eq!(g.status, 200);
    let page = String::from_utf8_lossy(&g.bytes);
    assert!(page.contains("Connect an app") && page.contains("devices/approve"));
    assert_eq!(g.headers[header::X_FRAME_OPTIONS], "DENY", "never inside another site's frame");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// The any-file Drive: every type is uploaded, listed, downloaded, previewed, renamed and
/// moved; previews never run a file as a page; no way out of the store.
#[tokio::test]
async fn any_file_drive() {
    let (app, ip, boss) = owned().await;
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "Ann", "password": "annpassword"})).await.status, 200);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    let png = b"\x89PNG\r\n\x1a\nfake picture".to_vec();
    let up = |name: &str| format!("/api/files?name={name}&as_is=1");
    let g = send(&app, &ip, "POST", &up("photo.png"), &boss, &[], png.clone()).await;
    assert_eq!((g.status, g.json["name"].as_str(), g.json["folder"].as_str()), (201, Some("photo.png"), Some("boss")));
    // Phone uploads (?skip_dup=1): the same bytes in the same folder are reported, not saved twice.
    let dup = send(&app, &ip, "POST", &format!("{}&skip_dup=1", up("again.png")), &boss, &[], png.clone()).await;
    assert_eq!((dup.status, dup.json["duplicate"].as_bool(), dup.json["name"].as_str()), (200, Some(true), Some("photo.png")));
    assert!(dup.json["id"].is_null());
    let other = send(&app, &ip, "POST", &format!("{}&skip_dup=1", up("other.png")), &boss, &[], b"different".to_vec()).await;
    assert_eq!(other.status, 201);
    let photo = g.json["id"].as_str().unwrap().to_string();
    // Without as_is a name that isn't a spreadsheet still becomes one (the apps' own saves).
    assert_eq!(send(&app, &ip, "POST", "/api/files?name=notes.txt", &boss, &[], b"x".to_vec()).await.json["name"], "notes.txt.xlsx");
    let id_of = |g: &Got| g.json["id"].as_str().unwrap().to_string();
    let html = id_of(&send(&app, &ip, "POST", &up("page.html"), &boss, &[], b"<script>alert(1)</script>".to_vec()).await);
    let svg = id_of(&send(&app, &ip, "POST", &up("pic.svg"), &boss, &[], b"<svg onload=alert(1)/>".to_vec()).await);
    let txt = id_of(&send(&app, &ip, "POST", &up("read%20me.md"), &boss, &[], b"# Hi <script>x</script>".to_vec()).await);
    let pdf = id_of(&send(&app, &ip, "POST", &up("paper.pdf"), &boss, &[], b"%PDF-1.4 fake".to_vec()).await);
    let exe = id_of(&send(&app, &ip, "POST", &up("tool.exe"), &boss, &[], b"MZ".to_vec()).await);
    let listed = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await.json;
    let names: Vec<&str> = listed["files"].as_array().unwrap().iter().filter_map(|f| f["name"].as_str()).collect();
    for n in ["photo.png", "page.html", "pic.svg", "read me.md", "paper.pdf", "tool.exe", "notes.txt.xlsx"] {
        assert!(names.contains(&n), "{n} listed: {names:?}");
    }
    // Download: the bytes, as an attachment, never sniffed.
    let g = send(&app, &ip, "GET", &format!("/api/files/{photo}"), &boss, &[], vec![]).await;
    assert_eq!((g.status, &g.bytes), (200, &png));
    assert!(g.headers[header::CONTENT_DISPOSITION].to_str().unwrap().starts_with("attachment"));
    assert_eq!(g.headers[header::CONTENT_TYPE], "application/octet-stream");
    assert_eq!(g.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    // The preview page: sandboxed, no script, the picture from raw.
    let g = send(&app, &ip, "GET", &format!("/api/files/{photo}/preview"), &boss, &[], vec![]).await;
    let page = String::from_utf8_lossy(&g.bytes).to_string();
    let csp = g.headers[header::CONTENT_SECURITY_POLICY].to_str().unwrap().to_string();
    assert_eq!(g.status, 200);
    assert!(csp.starts_with("sandbox") && csp.contains("default-src 'none'") && !csp.contains("allow-scripts"), "{csp}");
    assert!(page.contains("<img src=\"raw?v=") && !page.contains("<script"), "{page}");
    // Raw: the exact type, inline, sandboxed; byte ranges.
    let g = send(&app, &ip, "GET", &format!("/api/files/{photo}/raw"), &boss, &[], vec![]).await;
    assert_eq!((g.status, g.headers[header::CONTENT_TYPE].to_str().unwrap()), (200, "image/png"));
    assert!(g.headers[header::CONTENT_DISPOSITION].to_str().unwrap().starts_with("inline"));
    assert!(g.headers[header::CONTENT_SECURITY_POLICY].to_str().unwrap().starts_with("sandbox"));
    let g = send(&app, &ip, "GET", &format!("/api/files/{photo}/raw"), &boss, &[("range", "bytes=1-3")], vec![]).await;
    assert_eq!((g.status, g.bytes.as_slice()), (206, &png[1..4]));
    assert_eq!(g.headers[header::CONTENT_RANGE], format!("bytes 1-3/{}", png.len()).as_str());
    let g = send(&app, &ip, "GET", &format!("/api/files/{photo}/raw"), &boss, &[("range", "bytes=999-")], vec![]).await;
    assert_eq!(g.status, 416);
    // A video (Photos plays it from raw): its own type, and byte ranges so it can seek.
    let clip = b"\0\0\0\x18ftypmp42 fake clip bytes".to_vec();
    let clip_id = id_of(&send(&app, &ip, "POST", &up("clip.mp4"), &boss, &[], clip.clone()).await);
    let g = send(&app, &ip, "GET", &format!("/api/files/{clip_id}/raw"), &boss, &[("range", "bytes=4-9")], vec![]).await;
    assert_eq!((g.status, g.bytes.as_slice()), (206, &clip[4..10]));
    assert_eq!(g.headers[header::CONTENT_TYPE], "video/mp4");
    assert_eq!(g.headers[header::CONTENT_RANGE], format!("bytes 4-9/{}", clip.len()).as_str());
    // HTML, SVG, text and unknown types are never served to be shown as they are.
    for id in [&html, &svg, &exe, &txt] {
        assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{id}/raw"), &boss, &[], vec![]).await.status, 415, "raw {id}");
    }
    for id in [&html, &svg] {
        let g = send(&app, &ip, "GET", &format!("/api/files/{id}/preview"), &boss, &[], vec![]).await;
        let page = String::from_utf8_lossy(&g.bytes).to_string();
        assert!(page.contains("data-kind=\"none\"") && !page.contains("alert(1)"), "{page}");
    }
    // Text is shown escaped.
    let page = String::from_utf8_lossy(&send(&app, &ip, "GET", &format!("/api/files/{txt}/preview"), &boss, &[], vec![]).await.bytes).to_string();
    assert!(page.contains("&lt;script&gt;x&lt;/script&gt;") && !page.contains("<script>"), "{page}");
    // A PDF is shown by the browser's viewer (no sandbox: it would block it), never sniffed.
    let g = send(&app, &ip, "GET", &format!("/api/files/{pdf}/preview"), &boss, &[], vec![]).await;
    assert_eq!((g.status, g.headers[header::CONTENT_TYPE].to_str().unwrap()), (200, "application/pdf"));
    assert_eq!(g.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    // Someone without access gets nothing.
    for url in [format!("/api/files/{photo}"), format!("/api/files/{photo}/preview"), format!("/api/files/{photo}/raw")] {
        assert_eq!(send(&app, &ip, "GET", &url, &ann, &[], vec![]).await.status, 403, "{url}");
    }
    assert_eq!(g.headers[header::CACHE_CONTROL], "no-store", "never cached: access can be taken away");
    // Replacing it keeps the old content as a version (restorable); renaming keeps its type; moving too.
    assert_eq!(send(&app, &ip, "PUT", &format!("/api/files/{photo}"), &boss, &[("if-match", "*")], b"new".to_vec()).await.status, 200);
    let vs = send(&app, &ip, "GET", &format!("/api/files/{photo}/versions"), &boss, &[], vec![]).await.json;
    assert_eq!(vs.as_array().map(Vec::len), Some(1), "{vs}");
    let v = vs[0]["v"].as_str().unwrap();
    assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{photo}/versions/{v}"), &boss, &[], vec![]).await.bytes, png);
    assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{photo}"), &boss, &[], vec![]).await.bytes, b"new");
    let g = send(&app, &ip, "POST", &format!("/api/files/{photo}/rename?name=Holiday"), &boss, &[], vec![]).await;
    assert_eq!(g.json["name"], "Holiday.png");
    let g = send(&app, &ip, "POST", &format!("/api/files/{photo}/rename?name=Trip.PNG"), &boss, &[], vec![]).await;
    assert_eq!(g.json["name"], "Trip.png");
    assert_eq!(send(&app, &ip, "POST", "/api/folders?path=boss&name=Pics", &boss, &[], vec![]).await.status, 201);
    let g = send(&app, &ip, "POST", &format!("/api/files/{photo}/move?folder=boss/Pics"), &boss, &[], vec![]).await;
    assert_eq!(g.json["name"], "Trip.png");
    assert!(app.store.full("boss/Pics/Trip.png").is_file());
    // Delete goes to the bin.
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/files/{exe}"), &boss, &[], vec![]).await.status, 200);
    // No way out: names and folders can't climb; links out of the store are neither listed nor read.
    let g = send(&app, &ip, "POST", &up("..%2F..%2Fescape.txt"), &boss, &[], b"x".to_vec()).await;
    assert_eq!((g.status, g.json["folder"].as_str()), (201, Some("boss")));
    assert!(!g.json["name"].as_str().unwrap().contains('/'));
    assert_eq!(send(&app, &ip, "POST", &format!("{}&folder=..%2Fx", up("a.txt")), &boss, &[], vec![]).await.status, 400);
    // A file outside the store (the path itself is a file, inside a folder of its own).
    let outside = crate::testapp::temp_folder("starsheets-outside").join("secret.txt");
    std::fs::write(&outside, b"secret").unwrap();
    std::os::unix::fs::symlink(&outside, app.store.full("boss/link.txt")).unwrap();
    // Links are never followed, even inside the store: not to StarSheets' own data, not into
    // someone else's folder.
    std::os::unix::fs::symlink(app.store.full("boss/read me.md"), app.store.full("boss/inside.md")).unwrap();
    std::os::unix::fs::symlink(app.store.meta().join("users.json"), app.store.full("boss/users.json")).unwrap();
    std::os::unix::fs::symlink(app.store.full("boss/Pics/Trip.png"), app.store.full("ann/boss-photo.png")).unwrap();
    std::os::unix::fs::symlink(app.store.full("boss/Pics"), app.store.full("ann/boss-pics")).unwrap();
    let names = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await.json.to_string();
    for n in ["link.txt", "inside.md", "users.json", "boss-photo.png", "boss-pics"] {
        assert!(!names.contains(n), "{n} listed: {names}");
    }
    let anns = send(&app, &ip, "GET", "/api/files", &ann, &[], vec![]).await.json.to_string();
    assert!(!anns.contains("boss-photo") && !anns.contains("Trip.png") && !anns.contains("boss-pics"), "{anns}");
    // Nothing can be put through a linked folder either.
    assert_eq!(send(&app, &ip, "POST", "/api/files?name=x.txt&as_is=1&folder=ann/boss-pics", &ann, &[], b"x".to_vec()).await.status, 404);
    assert!(!app.store.full("boss/Pics/x.txt").exists());
    // A listed file swapped for a link to StarSheets' own data afterwards isn't read.
    let md = std::fs::read(app.store.full("boss/read me.md")).unwrap();
    std::fs::remove_file(app.store.full("boss/read me.md")).unwrap();
    std::os::unix::fs::symlink(app.store.meta().join("users.json"), app.store.full("boss/read me.md")).unwrap();
    for url in [format!("/api/files/{txt}"), format!("/api/files/{txt}/preview"), format!("/api/files/{txt}/raw")] {
        let g = send(&app, &ip, "GET", &url, &boss, &[], vec![]).await;
        assert!(g.status == 404 && !String::from_utf8_lossy(&g.bytes).contains("hash"), "{url}: {}", g.status);
    }
    std::fs::remove_file(app.store.full("boss/read me.md")).unwrap();
    std::fs::write(app.store.full("boss/read me.md"), md).unwrap();
    // A listed file swapped for a link out of the store afterwards isn't read either.
    std::fs::remove_file(app.store.full("boss/read me.md")).unwrap();
    std::os::unix::fs::symlink(&outside, app.store.full("boss/read me.md")).unwrap();
    for url in [format!("/api/files/{txt}"), format!("/api/files/{txt}/preview")] {
        let g = send(&app, &ip, "GET", &url, &boss, &[], vec![]).await;
        assert!(g.status == 404 && !String::from_utf8_lossy(&g.bytes).contains("secret"), "{url}: {}", g.status);
    }
    let _ = std::fs::remove_file(&outside);
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Card 193 S1 (review 1): an upload in pieces is checked like an upload: none into a folder
/// the person can't edit, and no piece added to someone else's upload.
#[tokio::test]
async fn uploads_in_pieces_need_edit_rights_on_the_folder() {
    let (app, ip, boss) = owned().await;
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "ann", "password": "annpassword"})).await.status, 200);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    let start = |folder: &str| format!("/api/files/uploads?folder={folder}&name=u.bin&size=4&key=k");
    let r = send(&app, &ip, "POST", &start("boss"), &ann, &[], vec![]).await;
    assert_eq!(r.status, 403, "{}", r.json);
    let r = send(&app, &ip, "POST", &start("boss"), &boss, &[], vec![]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let up = r.json["upload"].as_str().unwrap().to_string();
    let r = send(&app, &ip, "PUT", &format!("/api/files/uploads/{up}?offset=0"), &ann, &[], b"abcd".to_vec()).await;
    assert_eq!(r.status, 403, "{}", r.json);
    assert!(!std::fs::read_dir(app.store.full("boss")).unwrap().flatten().any(|e| e.file_name() == "u.bin"));
    let r = send(&app, &ip, "POST", &start("ann"), &ann, &[], vec![]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let mine = r.json["upload"].as_str().unwrap().to_string();
    let r = send(&app, &ip, "PUT", &format!("/api/files/uploads/{mine}?offset=0"), &ann, &[], b"abcd".to_vec()).await;
    assert_eq!(r.status, 201, "{}", r.json);
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Card 314: through the real router, the list of unfinished uploads leaves out a part another
/// tab is still sending; Cancel from that tab is refused.
#[tokio::test]
async fn the_waiting_list_hides_another_tabs_live_upload() {
    let (app, ip, boss) = owned().await;
    let r = send(&app, &ip, "POST", "/api/files/uploads?folder=boss&name=h.bin&size=4&key=k&tab=A", &boss, &[], vec![]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let up = r.json["upload"].as_str().unwrap().to_string();
    let r = send(&app, &ip, "PUT", &format!("/api/files/uploads/{up}?offset=0&tab=A"), &boss, &[], b"ab".to_vec()).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let n = |tab: &str| {
        let app = app.clone();
        let (ip, boss, uri) = (ip.clone(), boss.clone(), format!("/api/files/uploads?tab={tab}"));
        async move { send(&app, &ip, "GET", &uri, &boss, &[], vec![]).await.json["uploads"].as_array().unwrap().len() }
    };
    assert_eq!(n("B").await, 0);
    assert_eq!(n("A").await, 1);
    let r = send(&app, &ip, "DELETE", &format!("/api/files/uploads/{up}?tab=B"), &boss, &[], vec![]).await;
    assert_ne!(r.status, 200, "{}", r.json);
    assert_eq!(n("A").await, 1);
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Card 189: many files to the Bin as one job, through the real router as a non-owner. Ann's
/// Card 189: a big Bin job runs in chunks with the store lock let go in between, so other
/// requests (here: the file list) still answer quickly while it runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn other_requests_answer_quickly_during_a_big_bin_job() {
    let (app, ip, boss) = owned().await;
    let mut ids = Vec::new();
    for i in 0..1500 {
        let r = send(&app, &ip, "POST", &format!("/api/files?name=b{i:04}.txt&as_is=1"), &boss, &[], b"b".to_vec()).await;
        ids.push(r.json["id"].as_str().unwrap().to_string());
    }
    // The job parks after its first chunk, store lock let go (a test hook in spawn_batch), so
    // the check below does not depend on how fast the machine runs the job.
    store::pause_jobs_after_chunk(&app.store);
    // Every request runs on a plain thread with its own runtime and this thread waits on a
    // channel with a deadline: a request stuck on the store lock (a job holding it) blocks
    // that thread only, never this deadline. The job is released before any assertion so the
    // stuck thread can end and no job stays parked.
    let (tx, rx) = std::sync::mpsc::channel();
    let (a, i, b) = (app.clone(), ip.clone(), boss.clone());
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let started = post(&a, &i, "/api/files/batch?refused=%7B%7D", &b, json!({"op": "bin", "ids": ids})).await;
            let job = started.json["job"].as_str().unwrap_or("").to_string();
            let _ = tx.send((started.status, job.clone(), None));
            // Wait for the event (parked), not for a time.
            while !store::job_is_parked(&a.store) {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            // Parked and part-way: a file list must be ANSWERED now.
            let list = send(&a, &i, "GET", "/api/files", &b, &[], vec![]).await;
            let status = send(&a, &i, "GET", &format!("/api/files/batch/{job}"), &b, &[], vec![]).await.json;
            let _ = tx.send((list.status, job, Some(status)));
        });
    });
    let wait = |what: &str| {
        let got = rx.recv_timeout(std::time::Duration::from_secs(60));
        if got.is_err() {
            store::release_jobs(&app.store);
        }
        got.unwrap_or_else(|_| panic!("no answer in 60 s ({what}): the job holds the store lock between chunks"))
    };
    let (st, job, _) = wait("starting the job");
    assert_eq!(st, 202);
    let (st, _, status) = wait("file list while the job is parked");
    store::release_jobs(&app.store);
    let (list_status, status) = (st, status.unwrap());
    assert_eq!(list_status, 200);
    assert_eq!(status["state"], json!("running"), "{status}");
    // Released: the job runs to its end.
    for _ in 0..12000 {
        let status = send(&app, &ip, "GET", &format!("/api/files/batch/{job}"), &boss, &[], vec![]).await.json;
        if status["state"] != json!("running") {
            assert_eq!(status["state"], json!("done"), "{status}");
            let _ = std::fs::remove_dir_all(&app.store.root);
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("the job never finished after release");
}

/// Card 177: when a big move job ends, everyone's kept file list is dropped. The owner (who
/// sees every account's files) lists while ann's move job runs and again the moment it is
/// done: the second list shows the new place, not the old one kept for a few seconds.
#[tokio::test]
async fn a_move_job_ending_drops_everyones_kept_file_list() {
    let (app, ip, boss) = owned().await;
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "ann", "password": "annpassword"})).await.status, 200);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    let mut ids = Vec::new();
    for i in 0..1500 {
        let r = send(&app, &ip, "POST", &format!("/api/files?name=m{i:04}.txt&as_is=1"), &ann, &[], b"m".to_vec()).await;
        ids.push(r.json["id"].as_str().unwrap().to_string());
    }
    let made = send(&app, &ip, "POST", "/api/folders?name=Box&path=ann", &ann, &[], vec![]).await;
    assert!(made.status < 300, "{}", made.json);
    let in_box = |g: &Got| g.json["files"].as_array().unwrap().iter().filter(|f| f["folder"] == "ann/Box").count();
    assert_eq!(in_box(&send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await), 0);
    let started = post(&app, &ip, "/api/files/batch?refused=%7B%7D", &ann, json!({"op": "move", "ids": ids, "folder": "ann/Box"})).await;
    assert_eq!(started.status, 202, "{}", started.json);
    let job = started.json["job"].as_str().unwrap().to_string();
    let mut last = Value::Null;
    for _ in 0..3000 {
        // The owner keeps listing: each answer is kept for a few seconds.
        send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
        last = send(&app, &ip, "GET", &format!("/api/files/batch/{job}"), &ann, &[], vec![]).await.json;
        if last["state"] != json!("running") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    assert_eq!(last["state"], json!("done"), "{last}");
    let after = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
    assert_eq!(in_box(&after), 1500, "the owner's list shows the new place at once");
}

/// own files go; the owner's private file in the same list fails alone; only ann sees the job.
#[tokio::test]
async fn a_batch_bins_what_it_may_and_refuses_the_rest_alone() {
    let (app, ip, boss) = owned().await;
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "ann", "password": "annpassword"})).await.status, 200);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    let mut mine = Vec::new();
    for i in 0..3 {
        let r = send(&app, &ip, "POST", &format!("/api/files?name=a{i}.txt&as_is=1"), &ann, &[], format!("a{i}").into_bytes()).await;
        mine.push(r.json["id"].as_str().unwrap().to_string());
    }
    let r = send(&app, &ip, "POST", "/api/files?name=secret.txt&as_is=1", &boss, &[], b"s".to_vec()).await;
    let secret = r.json["id"].as_str().unwrap().to_string();
    let mut ids = mine.clone();
    ids.push(secret.clone());
    // `refused` from the caller is never trusted: the gate sets it.
    let started = post(&app, &ip, "/api/files/batch?refused=%7B%7D", &ann, json!({"op": "bin", "ids": ids})).await;
    assert_eq!(started.status, 202, "{}", started.json);
    let job = started.json["job"].as_str().unwrap().to_string();
    let mut status = Value::Null;
    for _ in 0..300 {
        status = send(&app, &ip, "GET", &format!("/api/files/batch/{job}"), &ann, &[], vec![]).await.json;
        if status["state"] != json!("running") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!((status["state"].clone(), status["binned"].clone()), (json!("done"), json!(3)), "{status}");
    assert_eq!(status["failed"][0]["id"], json!(secret));
    assert_eq!(send(&app, &ip, "GET", &format!("/api/files/batch/{job}"), &boss, &[], vec![]).await.status, 404, "only ann's");
    assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{secret}"), &boss, &[], vec![]).await.status, 200, "still there");
    assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{}", mine[0]), &ann, &[], vec![]).await.status / 100, 4, "in the Bin: gone for ann");
    let bin = send(&app, &ip, "GET", "/api/bin", &ann, &[], vec![]).await;
    assert_eq!(bin.json.as_array().map_or(bin.json["items"].as_array().map_or(0, Vec::len), Vec::len), 3, "{}", bin.json);
    // Activity: binning by batch writes what binning one by one (DELETE) writes, per file.
    let mut single = Vec::new();
    for i in 0..3 {
        let r = send(&app, &ip, "POST", &format!("/api/files?name=b{i}.txt&as_is=1"), &ann, &[], format!("b{i}").into_bytes()).await;
        let id = r.json["id"].as_str().unwrap().to_string();
        assert_eq!(send(&app, &ip, "DELETE", &format!("/api/files/{id}"), &ann, &[], vec![]).await.status, 200);
        single.push(id);
    }
    let what = |id: &str| -> Vec<(Value, Value, Value)> {
        let all = activity::list(&app.store, id);
        all["activity"].as_array().unwrap().iter().map(|e| (e["kind"].clone(), e["by"].clone(), e["detail"].clone())).collect()
    };
    for (b, o) in mine.iter().zip(&single) {
        assert_eq!(what(b), what(o), "batch {b} vs one by one {o}");
        assert!(what(b).iter().any(|(k, _, _)| k == "trashed"), "{:?}", what(b));
    }
    let _ = std::fs::remove_dir_all(&app.store.root);
}
