//! Card 515: addresses are read in one way. An address of the server's own requests is answered
//! only when written as the apps write it; every other spelling of it is refused before routing.
//! Over the real HTTP router; the addresses that must go on working come from the route table.

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::routes::{ROUTES, Seg};
use crate::tests::{Got, cookie_of, owned, post, send};

const REFUSED: &str = "This address is not written the way Starbase reads it.";

/// What the apps leave as it is in a name: JavaScript's `encodeURIComponent`.
const PLAIN: &AsciiSet =
    &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'!').remove(b'~').remove(b'*').remove(b'\'').remove(b'(').remove(b')');

fn enc(name: &str) -> String {
    utf8_percent_encode(name, PLAIN).to_string()
}

fn refused(g: &Got) -> bool {
    g.status == 400 && g.json == json!({ "error": REFUSED })
}

/// `word` with its first letter written as a code.
fn coded(word: &str) -> String {
    format!("%{:02X}{}", word.as_bytes()[0], &word[1..])
}

/// Every odd spelling of `path`: (what is odd, the address).
fn odd_forms(path: &str) -> Vec<(String, String)> {
    let words: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let (first, rest) = (words[0], words[1..].iter().map(|w| format!("/{w}")).collect::<String>());
    let all_coded: String = first.bytes().map(|b| format!("%{b:02x}")).collect();
    let mut out = vec![
        ("double slash in front".to_string(), format!("/{path}")),
        ("three slashes in front".into(), format!("//{path}")),
        ("dot in front".into(), format!("/.{path}")),
        ("coded dot in front".into(), format!("/%2E{path}")),
        ("two dots in front".into(), format!("/..{path}")),
        ("a part and back in front".into(), format!("/x/..{path}")),
        ("a part and back in front, coded".into(), format!("/x/%2e%2e{path}")),
        ("coded slash in front".into(), format!("/%2F{}", &path[1..])),
        ("first letter coded".into(), format!("/{}{rest}", coded(first))),
        ("first word coded".into(), format!("/{all_coded}{rest}")),
        ("double slash and coded letter".into(), format!("//{}{rest}", coded(first))),
    ];
    if first != "api" {
        return out;
    }
    out.push(("double slash at the end".into(), format!("{path}//")));
    out.push(("coded slash after the first word".into(), format!("/{first}%2F{}", words[1..].join("/"))));
    for at in 1..words.len() {
        let (before, after) = (words[..at].join("/"), words[at..].join("/"));
        out.push((format!("double slash before part {at}"), format!("/{before}//{after}")));
        out.push((format!("dot before part {at}"), format!("/{before}/./{after}")));
        out.push((format!("a part and back before part {at}"), format!("/{before}/x/../{after}")));
        out.push((format!("coded dots before part {at}"), format!("/{before}/x/%2E%2e/{after}")));
        let tail: String = words[at + 1..].iter().map(|w| format!("/{w}")).collect();
        out.push((format!("part {at} with a coded letter"), format!("/{before}/{}{tail}", coded(words[at]))));
    }
    if let Some(at) = path.find('-') {
        out.push(("coded hyphen".into(), format!("{}%2D{}", &path[..at], &path[at + 1..])));
    }
    out
}

#[tokio::test]
async fn addresses_in_any_odd_form_are_refused_for_every_prefix() {
    let (app, ip, boss) = owned().await;
    let mut asked = 0;
    let mut wrong = vec![];
    for path in [
        "/api/files",
        "/api/files/abc/thumb",
        "/api/folders",
        "/api/photos/status",
        "/api/public/abc/meta",
        "/api/new",
        "/api/connect",
        "/api/live",
        "/api/folders/live",
        "/api/here",
        "/api/home-start",
        "/api/login",
        "/healthz",
    ] {
        for m in ["GET", "PUT", "POST"] {
            // Positive control: the plain spelling is not refused.
            assert!(!refused(&send(&app, &ip, m, path, &boss, &[], b"{}".to_vec()).await), "{m} {path}");
            for (what, uri) in odd_forms(path) {
                let g = send(&app, &ip, m, &uri, &boss, &[], b"{}".to_vec()).await;
                asked += 1;
                if !refused(&g) {
                    wrong.push(format!("{m} {uri} ({what}): {}", g.status));
                }
            }
        }
    }
    assert!(asked > 500, "only {asked} asked");
    assert!(wrong.is_empty(), "{} of {asked} answered:\n{}", wrong.len(), wrong.join("\n"));
    // The bare first word, and addresses that only begin with it.
    for uri in ["/api", "/api/../docs/", "/api/files/../../x"] {
        assert!(refused(&send(&app, &ip, "GET", uri, &boss, &[], vec![]).await), "{uri}");
    }
}

#[tokio::test]
async fn addresses_in_odd_form_are_refused_when_signed_in() {
    let (app, ip, boss) = owned().await;
    let mut who = vec![];
    for u in ["s531ann", "s531ben"] {
        let made = post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": u, "password": "s531password"})).await;
        assert_eq!(made.status, 200, "{}", made.json);
        who.push(cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": u, "password": "s531password"})).await));
    }
    let (ann, ben) = (&who[0], &who[1]);
    let up = send(&app, &ip, "POST", "/api/files?name=One.csv&as_is=1", ann, &[], b"one".to_vec()).await;
    let id = up.json["id"].as_str().unwrap_or_else(|| panic!("{}", up.json)).to_string();
    let g = post(&app, &ip, &format!("/api/files/{id}/sharing"), ann, json!({"people": {"s531ben": "edit"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let path = format!("/api/files/{id}");
    for (what, uri) in odd_forms(&path).into_iter().chain(odd_forms("/api/files")) {
        for m in ["PUT", "GET"] {
            let g = send(&app, &ip, m, &uri, ben, &[("if-match", "*")], b"two".to_vec()).await;
            assert!(refused(&g), "{m} {uri} ({what}): {} {}", g.status, g.json);
        }
    }
    assert_eq!(send(&app, &ip, "GET", &path, ben, &[], vec![]).await.bytes, b"one", "the file is unchanged");
    // Positive control: written the plain way, both work.
    let g = send(&app, &ip, "PUT", &path, ben, &[("if-match", "*")], b"two".to_vec()).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(send(&app, &ip, "GET", &path, ben, &[], vec![]).await.bytes, b"two");
}

/// Names as people and the server make them, each sent as one part of an address.
const NAMES: &[&str] = &[
    "a1b2",
    "My file (2).xlsx",
    "Family/2026",
    "50% off",
    "~f1",
    "\u{fc}n\u{ef}-\u{1f600}",
    "a.b-c_d",
    "..x",
    ".bin",
    "it's!*",
    "a+b&c=d?e#f",
    "%41",
];

#[tokio::test]
async fn addresses_the_apps_send_still_work_for_every_route() {
    let (app, ip, _) = owned().await;
    let mut asked = 0;
    for r in ROUTES {
        let methods: &[&str] = if r.methods.is_empty() { &["GET", "POST"] } else { r.methods };
        let named = r.path.iter().any(|s| !matches!(s, Seg::Lit(_)));
        for name in if named { NAMES } else { &NAMES[..1] } {
            let parts: Vec<String> = r.path.iter().map(|s| if let Seg::Lit(w) = s { w.to_string() } else { enc(name) }).collect();
            let plain = format!("/api/{}", parts.join("/"));
            for uri in [plain.clone(), format!("{plain}?folder={}&q=%61//..", enc("a/b"))] {
                for m in methods {
                    // Signed out: the door comes before sign-in, so nothing further is needed.
                    let g = send(&app, &ip, m, &uri, "", &[], b"{}".to_vec()).await;
                    assert!(!refused(&g), "{m} {uri}");
                    asked += 1;
                }
            }
        }
    }
    assert!(asked > 1000, "only {asked} asked");
    // A closing slash is read as before.
    assert!(!refused(&send(&app, &ip, "GET", "/api/avatar/", "", &[], vec![]).await));
}

#[tokio::test]
async fn addresses_of_the_pages_still_work() {
    let dir = crate::testapp::temp_folder("s531a-site");
    std::fs::create_dir_all(dir.join("docs")).unwrap();
    std::fs::write(dir.join("index.html"), "home").unwrap();
    std::fs::write(dir.join("docs/index.html"), "docs").unwrap();
    let app = crate::testapp::TestApp::new().site(dir).build();
    for (uri, body) in
        [("/", "home"), ("/?app=drive&folder=a%2Fb", "home"), ("/docs/?file=a", "docs"), ("//docs/", "docs"), ("/apis", "home"), ("/healthz", "ok")]
    {
        let g = send(&app, "10.5.3.1", "GET", uri, "", &[], vec![]).await;
        assert_eq!((g.status, g.bytes.as_slice()), (200, body.as_bytes()), "{uri}");
    }
}

/// The same over a real connection, where the server's own reader takes the address apart.
#[tokio::test]
async fn addresses_in_odd_form_are_refused_over_a_real_connection() {
    let (app, _, _) = owned().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    let served = crate::router(app).into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, served).await });
    for (target, code) in [
        ("/api/info", "200"),
        ("//api/info", "400"),
        ("/%61pi/info", "400"),
        ("/api/%32fa", "400"),
        ("/./api/info", "400"),
        ("http://localhost//api/info", "400"),
        ("http://localhost/api/info", "200"),
    ] {
        let mut s = tokio::net::TcpStream::connect(at).await.unwrap();
        s.write_all(format!("GET {target} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
        let mut got = String::new();
        s.read_to_string(&mut got).await.unwrap();
        assert_eq!(got.split(' ').nth(1), Some(code), "{target}: {got}");
    }
}
