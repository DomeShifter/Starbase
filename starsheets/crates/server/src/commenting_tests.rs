//! commenting.rs through the server's routes: a commenter's save keeps only their comments, no
//! other route lets them change a file, a save much bigger than the document is refused, and
//! their saves share one version for a while.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::io::{Read, Write};
use std::sync::Arc;

use serde_json::{Value, json};

use super::*;

const NS: &str =
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml""#;

fn docx(body: &str, comments: &str) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    let mut parts = vec![
        ("[Content_Types].xml", r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#.to_string()),
        ("_rels/.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_string()),
        ("word/document.xml", format!("<w:document {NS}><w:body>{body}</w:body></w:document>")),
    ];
    if !comments.is_empty() {
        parts.push(("word/comments.xml", format!("<w:comments {NS}>{comments}</w:comments>")));
    }
    for (n, t) in parts {
        z.start_file(n, opts).unwrap();
        z.write_all(t.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    if let Ok(mut f) = z.by_name(name) {
        f.read_to_string(&mut s).unwrap();
    }
    s
}

/// What a page that was opened for commenting says.
const COMMENTING: [(&str, &str); 1] = [("X-Docs-Mode", "comment")];

const PLAIN: &str = "<w:p><w:r><w:t>Hello world</w:t></w:r></w:p>";

/// "world" commented, comment `id` saying `text`.
fn commented(id: u32, text: &str) -> Vec<u8> {
    commented_and(id, text, "")
}

/// [`commented`], with `more` after it in the body.
fn commented_and(id: u32, text: &str, more: &str) -> Vec<u8> {
    let body = format!(
        r#"<w:p><w:r><w:t xml:space="preserve">Hello </w:t></w:r><w:commentRangeStart w:id="{id}"/><w:r><w:t>world</w:t></w:r><w:commentRangeEnd w:id="{id}"/><w:r><w:commentReference w:id="{id}"/></w:r></w:p>{more}"#
    );
    docx(&body, &format!(r#"<w:comment w:id="{id}" w:author="Whoever"><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:comment>"#))
}

struct Got {
    status: u16,
    etag: String,
    json: Value,
    bytes: Vec<u8>,
    cookie: String,
}

async fn send(app: &Shared, method: &str, uri: &str, cookie: &str, if_match: Option<&str>, body: Vec<u8>) -> Got {
    send_ids(app, method, uri, cookie, if_match, "", body).await
}

/// [`send`] with an `X-Comment-Ids` header (when `ids` isn't empty).
async fn send_ids(app: &Shared, method: &str, uri: &str, cookie: &str, if_match: Option<&str>, ids: &str, body: Vec<u8>) -> Got {
    let ids = [("X-Comment-Ids", ids)];
    send_headers(app, method, uri, cookie, if_match, if ids[0].1.is_empty() { &[] } else { &ids }, body).await
}

async fn send_headers(app: &Shared, method: &str, uri: &str, cookie: &str, if_match: Option<&str>, more: &[(&str, &str)], body: Vec<u8>) -> Got {
    use axum::http::header;
    use tower::ServiceExt;
    let mut b = axum::http::Request::builder().method(method).uri(uri).header(header::HOST, "192.168.1.5:8080");
    for (name, value) in more {
        b = b.header(*name, *value);
    }
    if !cookie.is_empty() {
        b = b.header(header::COOKIE, cookie);
    }
    if let Some(v) = if_match {
        b = b.header(header::IF_MATCH, v);
    }
    let mut req = b.body(Body::from(body)).unwrap();
    // Each request from another address: the tests of this file together sign in more often than one may.
    static NEXT: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(1);
    let [a, b] = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed).to_be_bytes();
    req.extensions_mut().insert(axum::extract::ConnectInfo(std::net::SocketAddr::new([10, 9, a, b].into(), 50000)));
    let resp = crate::router(app.clone()).oneshot(req).await.unwrap();
    let status = resp.status().as_u16();
    let h = resp.headers().clone();
    let etag = h.get(header::ETAG).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let cookie = h.get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).unwrap_or("").split(';').next().unwrap_or("").to_string();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap().to_vec();
    Got { status, etag, json: serde_json::from_slice(&bytes).unwrap_or_default(), bytes, cookie }
}

fn js(v: Value) -> Vec<u8> {
    serde_json::to_vec(&v).unwrap()
}

/// A server with boss (owner), ann (commenter on Letter.docx and Sums.xlsx) and vic (viewer):
/// (app, boss, ann, vic, the document's id, the spreadsheet's id).
async fn setup() -> (Shared, String, String, String, String, String) {
    let dir = crate::testapp::temp_folder("starsheets-commenting");
    std::fs::create_dir_all(&dir).unwrap();
    let st = store::Store { root: dir.clone(), keep: 3, spaces: true };
    std::fs::create_dir_all(st.meta()).unwrap();
    let app: Shared = Arc::new(crate::App::for_test(st).build());
    let code = auth::setup_code(&app.store);
    let g =
        send(&app, "POST", "/api/setup", "", None, js(json!({"code": code, "username": "boss", "name": "Boss", "password": "bosspassword"}))).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let boss = g.cookie;
    let mut cookies = Vec::new();
    for (who, name) in [("ann", "Ann Lee"), ("vic", "Vic")] {
        let g = send(&app, "POST", "/api/users", &boss, None, js(json!({"username": who, "name": name, "password": format!("{who}password")}))).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        cookies.push(send(&app, "POST", "/api/login", "", None, js(json!({"username": who, "password": format!("{who}password")}))).await.cookie);
    }
    let id = send(&app, "POST", "/api/files?name=Letter.docx", &boss, None, docx(PLAIN, "")).await.json["id"].as_str().unwrap().to_string();
    let sheet = send(&app, "POST", "/api/files?name=Sums.xlsx", &boss, None, b"sheet".to_vec()).await.json["id"].as_str().unwrap().to_string();
    for f in [&id, &sheet] {
        let g = send(&app, "POST", &format!("/api/files/{f}/sharing"), &boss, None, js(json!({"people": {"ann": "comment", "vic": "view"}}))).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
    }
    (app, boss, cookies[0].clone(), cookies[1].clone(), id, sheet)
}

#[tokio::test]
async fn a_commenters_save_keeps_only_their_comment_and_no_route_changes_the_text() {
    let (app, boss, ann, vic, id, sheet) = setup().await;
    let g = send(&app, "GET", &format!("/api/files/{id}/sharing"), &ann, None, vec![]).await;
    assert_eq!(g.json["you"], "comment");
    let g = send(&app, "GET", &format!("/api/files/{id}"), &ann, None, vec![]).await;
    assert_eq!(g.status, 200, "a commenter reads the document");
    let v1 = g.etag;
    // A comment: kept, with the server's name for its author.
    let g = send(&app, "PUT", &format!("/api/files/{id}"), &ann, Some(&v1), commented(0, "Nice")).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let v2 = g.json["version"].as_str().unwrap().to_string();
    let now = send(&app, "GET", &format!("/api/files/{id}"), &boss, None, vec![]).await.bytes;
    assert!(part(&now, "word/comments.xml").contains(r#"w:author="Ann Lee (ann)""#), "the server's name for her, with her username");
    assert!(part(&now, "word/document.xml").contains("commentRangeStart"));
    // Text added after the comment, and no comment changes: nothing written, and the answer says the text isn't in.
    let sent = commented_and(0, "Nice", "<w:p><w:r><w:t>EVIL</w:t></w:r></w:p>");
    let g = send_headers(&app, "PUT", &format!("/api/files/{id}"), &ann, Some(&v2), &COMMENTING, sent).await;
    assert_eq!((g.status, g.json["version"].as_str()), (200, Some(v2.as_str())), "{:?}", g.json);
    assert_eq!(g.json["left_out"], json!({"text": true, "deleted": [], "changed": [], "resolved": []}));
    // The same comment again: nothing to write.
    let g = send(&app, "PUT", &format!("/api/files/{id}"), &ann, Some(&v2), commented(0, "Nice")).await;
    assert_eq!((g.status, g.json["version"].as_str(), g.json.get("left_out")), (200, Some(v2.as_str()), None), "nothing written");
    // Without the version it was made from, or from an older one.
    assert_eq!(send(&app, "PUT", &format!("/api/files/{id}"), &ann, None, commented(1, "x")).await.status, 409);
    assert_eq!(send(&app, "PUT", &format!("/api/files/{id}"), &ann, Some(&v1), commented(1, "x")).await.status, 409);
    // Far bigger than the document.
    let big = vec![b'x'; now.len() * 4 + 1024 * 1024 + 1];
    assert_eq!(send(&app, "PUT", &format!("/api/files/{id}"), &ann, Some(&v2), big).await.status, 413);
    // Every other route that changes it.
    let refused = [
        ("POST", format!("/api/files/{id}/rename?name=Mine"), vec![]),
        ("DELETE", format!("/api/files/{id}"), vec![]),
        ("POST", format!("/api/files/{id}/versions/current/name?name=X"), vec![]),
        ("POST", format!("/api/files/{id}/versions/x.docx/restore"), vec![]),
        ("POST", format!("/api/files/{id}/move?folder=ann"), vec![]),
        ("PUT", format!("/api/files/{id}/thumb?version={v2}"), b"png".to_vec()),
        ("POST", format!("/api/files/{id}/sharing"), js(json!({"people": {"ann": "edit"}}))),
        ("POST", "/api/files?folder=boss&name=Letter.docx".to_string(), commented(3, "x")),
        ("PUT", format!("/api/files/{sheet}"), b"changed".to_vec()),
    ];
    for (m, uri, body) in refused {
        let g = send(&app, m, &uri, &ann, Some(&v2), body).await;
        assert!(g.status == 403 || g.status == 404, "{m} {uri}: {} {:?}", g.status, g.json);
    }
    // A viewer can't save even a comment.
    assert_eq!(send(&app, "PUT", &format!("/api/files/{id}"), &vic, Some(&v2), commented(1, "x")).await.status, 403);
    assert_eq!(send(&app, "GET", &format!("/api/files/{id}"), &boss, None, vec![]).await.bytes, now, "as the comment left it");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Card 505: Word saves the document in the instant a comment is being saved.
#[tokio::test]
async fn a_comment_never_covers_a_change_from_outside() {
    let (app, _boss, ann, _vic, id, _sheet) = setup().await;
    let v = send(&app, "GET", &format!("/api/files/{id}"), &ann, None, vec![]).await.etag;
    let file = app.store.full(&app.store.path_of(&id).unwrap().unwrap());
    let ran = crate::nothing_lost_tests::theirs_in_the_gap(&file);
    let g = send(&app, "PUT", &format!("/api/files/{id}"), &ann, Some(&v), commented(0, "Nice")).await;
    crate::nothing_lost_tests::assert_theirs_stands(&file, &ran);
    assert_eq!((g.status, g.json["error"].as_str()), (409, Some("changed elsewhere")), "{:?}", g.json);
    let _ = std::fs::remove_dir_all(&app.store.root);
}

async fn versions(app: &Shared, boss: &str, id: &str) -> usize {
    let g = send(app, "GET", &format!("/api/files/{id}/history"), boss, None, vec![]).await;
    g.json["versions"].as_array().map_or(0, Vec::len)
}

#[tokio::test]
async fn a_commenters_saves_share_one_version_for_ten_minutes() {
    let (app, boss, ann, _vic, id, _sheet) = setup().await;
    let mut v = send(&app, "GET", &format!("/api/files/{id}"), &ann, None, vec![]).await.etag;
    for (i, text) in ["one", "two", "three"].iter().enumerate() {
        let g = send(&app, "PUT", &format!("/api/files/{id}"), &ann, Some(&v), commented(i as u32, text)).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        v = g.json["version"].as_str().unwrap().to_string();
    }
    assert_eq!(versions(&app, &boss, &id).await, 1, "one version for the three comment saves: the file before them");
    // Someone else's save in between ends the run.
    let now = send(&app, "GET", &format!("/api/files/{id}"), &boss, None, vec![]).await;
    let g = send(&app, "PUT", &format!("/api/files/{id}"), &boss, Some(&now.etag), now.bytes.clone()).await;
    assert_eq!(g.status, 200);
    let v = g.json["version"].as_str().unwrap().to_string();
    let before = versions(&app, &boss, &id).await;
    let g = send(&app, "PUT", &format!("/api/files/{id}"), &ann, Some(&v), commented(7, "again")).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(versions(&app, &boss, &id).await, before + 1, "the editor's version is kept");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Review of PR #56: new comments get the server's ids (the reply says which, and the program
/// names them in later saves instead of opening the document again), an edited own comment
/// stays theirs, and the record of whose comments are whose goes with the account.
#[tokio::test]
async fn server_ids_edits_stay_yours_and_the_record_goes_with_the_account() {
    let (app, boss, ann, _vic, id, _sheet) = setup().await;
    let v = send(&app, "GET", &format!("/api/files/{id}"), &ann, None, vec![]).await.etag;
    // Sent as comment 7: the server's first id is 0, and the reply says so.
    let g = send(&app, "PUT", &format!("/api/files/{id}"), &ann, Some(&v), commented(7, "Nice")).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(g.json["ids"], json!({"7": 0}));
    assert!(g.json.get("reopen").is_none(), "{:?}", g.json);
    let now = send(&app, "GET", &format!("/api/files/{id}"), &boss, None, vec![]).await;
    let c = part(&now.bytes, "word/comments.xml");
    assert!(c.contains(r#"w:id="0""#) && !c.contains(r#"w:id="7""#), "{c}");
    // Her program still calls it 7 and says so: edited twice, still hers each time.
    let mut v = now.etag;
    for text in ["Nicer", "Nicest"] {
        let g = send_ids(&app, "PUT", &format!("/api/files/{id}"), &ann, Some(&v), "7=0", commented(7, text)).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        assert!(g.json.get("ids").is_none(), "{:?}", g.json);
        v = g.json["version"].as_str().unwrap().to_string();
        let c = part(&send(&app, "GET", &format!("/api/files/{id}"), &boss, None, vec![]).await.bytes, "word/comments.xml");
        assert!(c.contains(&format!(">{text}<")), "{text}: {c}");
    }
    let log = || app.store.load_json(&app.store.meta().join("commenting.json"));
    assert!(log()["owned"][&id].get("ann").is_some());
    // Her account goes: so does the record of her comments.
    let g = send(&app, "DELETE", "/api/users?username=ann", &boss, None, vec![]).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert!(log().get("owned").and_then(|o| o.get(&id)).and_then(|f| f.get("ann")).is_none(), "{:?}", log());
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Review of PR #56 (2nd): a comment's record goes when its file is deleted for good, and a new
/// account named like a removed one can't change the removed one's comment.
#[tokio::test]
async fn a_new_ann_cant_change_the_old_anns_comment_and_the_record_goes_with_the_file() {
    let (app, boss, ann, _vic, id, _sheet) = setup().await;
    let v = send(&app, "GET", &format!("/api/files/{id}"), &ann, None, vec![]).await.etag;
    let g = send(&app, "PUT", &format!("/api/files/{id}"), &ann, Some(&v), commented(0, "Old Ann")).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let log = || app.store.load_json(&app.store.meta().join("commenting.json"));
    assert!(log()["owned"][&id].get("ann").is_some());
    // Ann's account goes; a new "ann" is made and given commenting again.
    assert_eq!(send(&app, "DELETE", "/api/users?username=ann", &boss, None, vec![]).await.status, 200);
    let g = send(&app, "POST", "/api/users", &boss, None, js(json!({"username": "ann", "name": "Ann Two", "password": "annpassword2"}))).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let ann2 = send(&app, "POST", "/api/login", "", None, js(json!({"username": "ann", "password": "annpassword2"}))).await.cookie;
    let g = send(&app, "POST", &format!("/api/files/{id}/sharing"), &boss, None, js(json!({"people": {"ann": "comment"}}))).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let v = send(&app, "GET", &format!("/api/files/{id}"), &ann2, None, vec![]).await.etag;
    let g = send(&app, "PUT", &format!("/api/files/{id}"), &ann2, Some(&v), commented(0, "New Ann")).await;
    assert_eq!(g.status, 403, "not hers, so refused and never answered \"saved\": {:?}", g.json);
    let c = part(&send(&app, "GET", &format!("/api/files/{id}"), &boss, None, vec![]).await.bytes, "word/comments.xml");
    assert!(c.contains(">Old Ann<") && !c.contains("New Ann"), "{c}");
    // A new comment of hers is recorded; the file deleted for good, the record goes.
    let v = send(&app, "GET", &format!("/api/files/{id}"), &ann2, None, vec![]).await.etag;
    let both = docx(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:commentRangeStart w:id="1"/><w:r><w:t>Hello world</w:t></w:r><w:commentRangeEnd w:id="0"/><w:commentRangeEnd w:id="1"/></w:p>"#,
        r#"<w:comment w:id="0" w:author="x"><w:p><w:r><w:t>Old Ann</w:t></w:r></w:p></w:comment><w:comment w:id="1" w:author="x"><w:p><w:r><w:t>Hers</w:t></w:r></w:p></w:comment>"#,
    );
    let g = send(&app, "PUT", &format!("/api/files/{id}"), &ann2, Some(&v), both).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert!(log()["owned"][&id].get("ann").is_some(), "{:?}", log());
    crate::commenting::forget_file(&app.store, &id);
    assert!(log().get("owned").and_then(|o| o.get(&id)).is_none(), "{:?}", log());
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[test]
fn comment_id_headers() {
    assert_eq!(parse_ids(""), Some(std::collections::BTreeMap::new()));
    assert_eq!(parse_ids("7=0, 9=12"), Some([(7, 0), (9, 12)].into_iter().collect()));
    assert_eq!(parse_ids("7=0,7=1"), None, "one id twice");
    assert_eq!(parse_ids("7"), None);
    assert_eq!(parse_ids("-1=2"), None);
}

#[test]
fn format_characters_leave_display_names() {
    assert_eq!(clean_name("Ann\u{202E} Lee\u{200B}"), "Ann Lee");
    assert_eq!(clean_name(" \u{2066}\u{FEFF} "), "");
    assert_eq!(clean_name("Zoë  Ng"), "Zoë Ng");
}

/// Re-review of PR #56: the `X-Comment-Ids` header can't reach someone else's comment. Ann's
/// comment V keeps its text, date and owner whatever Vic (another commenter) names in it; a
/// header past the limit, or naming two comments as one, is refused; an editor's save ignores it.
#[tokio::test]
async fn the_comment_ids_header_cant_touch_anyone_elses_comment() {
    let (app, boss, ann, _vic, id, _sheet) = setup().await;
    let g = send(&app, "POST", &format!("/api/files/{id}/sharing"), &boss, None, js(json!({"people": {"ann": "comment", "vic": "comment"}}))).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let vic = send(&app, "POST", "/api/login", "", None, js(json!({"username": "vic", "password": "vicpassword"}))).await.cookie;
    let v = send(&app, "GET", &format!("/api/files/{id}"), &ann, None, vec![]).await.etag;
    let g = send(&app, "PUT", &format!("/api/files/{id}"), &ann, Some(&v), commented(0, "Ann's V")).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let before = send(&app, "GET", &format!("/api/files/{id}"), &boss, None, vec![]).await;
    let comments_before = part(&before.bytes, "word/comments.xml");
    assert!(comments_before.contains(">Ann's V<"), "{comments_before}");
    let log = || app.store.load_json(&app.store.meta().join("commenting.json"));
    let owned_before = log()["owned"][&id].clone();
    let url = format!("/api/files/{id}");
    // Vic names his comment 5 as V (0), with new text, and leaves V out of the file.
    for body in [commented(5, "HACK"), docx(PLAIN, "")] {
        let g = send_ids(&app, "PUT", &url, &vic, Some(&before.etag), "5=0", body).await;
        assert_eq!(g.status, 403, "not kept, so not answered \"saved\": {:?}", g.json);
    }
    // Two of his ids named as one server id: refused.
    let g = send_ids(&app, "PUT", &url, &vic, Some(&before.etag), "5=9,6=9", commented(5, "HACK")).await;
    assert_eq!(g.status, 403, "{:?}", g.json);
    // More pairs than anyone can own: refused before anything is read.
    let many: Vec<String> = (0..=crate::docx_comments::MAX_OWNED as u32).map(|i| format!("{i}={}", i + 100_000)).collect();
    let g = send_ids(&app, "PUT", &url, &vic, Some(&before.etag), &many.join(","), commented(5, "HACK")).await;
    assert_eq!(g.status, 400, "{:?}", g.json);
    let now = send(&app, "GET", &url, &boss, None, vec![]).await;
    assert_eq!(now.bytes, before.bytes, "V's text and date as they were");
    assert_eq!(log()["owned"][&id], owned_before, "and still Ann's");
    assert!(log()["owned"][&id].get("vic").is_none(), "{:?}", log());
    // An editor's save carrying the header is kept exactly as sent.
    let mine = commented(7, "Boss");
    let g = send_ids(&app, "PUT", &url, &boss, Some(&now.etag), "7=0", mine.clone()).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(send(&app, "GET", &url, &boss, None, vec![]).await.bytes, mine);
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[tokio::test]
async fn a_mention_marks_the_file_for_the_person_named_until_they_open_it() {
    let (app, boss, ann, vic, _id, sheet) = setup().await;
    let g = send(&app, "POST", "/api/users", &boss, None, js(json!({"username": "zed", "name": "Zed", "password": "zedpassword"}))).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    // Ann (a commenter) names Vic (has access), Zed (none), herself and a stranger.
    let g = send(&app, "POST", &format!("/api/files/{sheet}/mentions"), &ann, None, js(json!({"users": ["vic", "zed", "ann", "nobody"]}))).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(g.json["recorded"], json!(["vic"]));
    assert_eq!(g.json["no_access"], json!(["zed"]));
    let listed = |g: &Got| g.json["files"].as_array().unwrap().iter().find(|f| f["id"] == sheet.as_str()).cloned().unwrap();
    let g = send(&app, "GET", "/api/files", &vic, None, vec![]).await;
    assert_eq!(listed(&g)["mentioned_by"], "ann", "{:?}", g.json);
    let g = send(&app, "GET", "/api/files", &ann, None, vec![]).await;
    assert!(listed(&g).get("mentioned_by").is_none());
    // Opening the file clears it.
    assert_eq!(send(&app, "GET", &format!("/api/files/{sheet}"), &vic, None, vec![]).await.status, 200);
    let g = send(&app, "GET", "/api/files", &vic, None, vec![]).await;
    assert!(listed(&g).get("mentioned_by").is_none());
    // A viewer can't record mentions.
    let g = send(&app, "POST", &format!("/api/files/{sheet}/mentions"), &vic, None, js(json!({"users": ["ann"]}))).await;
    assert_eq!(g.status, 403);
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[tokio::test]
async fn several_files_and_a_folder_download_as_one_zip_with_the_same_permissions() {
    let (app, boss, ann, _vic, id, sheet) = setup().await;
    let g = send(&app, "POST", "/api/folders?path=boss&name=Pics", &boss, None, vec![]).await;
    assert!(g.status < 300, "{:?}", g.json);
    let g = send(&app, "POST", "/api/files?name=a.txt&as_is=1&folder=boss/Pics", &boss, None, b"alpha".to_vec()).await;
    assert_eq!(g.status, 201, "{:?}", g.json);
    let g = send(&app, "POST", "/api/files?name=a.txt&as_is=1&folder=boss", &boss, None, b"top".to_vec()).await;
    let top = g.json["id"].as_str().unwrap().to_string();
    let names = |bytes: &[u8]| -> Vec<String> {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).unwrap();
        let mut n: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect();
        n.sort();
        n
    };
    // 2 files + 1 folder: one zip, folder contents under the folder's name.
    let uri = format!("/api/zip?files={id},{sheet}&folders=boss/Pics");
    let g = send(&app, "GET", &uri, &boss, None, vec![]).await;
    assert_eq!(g.status, 200);
    assert_eq!(names(&g.bytes), ["Letter.docx", "Pics/a.txt", "Sums.xlsx"]);
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(g.bytes.clone())).unwrap();
    let mut s = String::new();
    z.by_name("Pics/a.txt").unwrap().read_to_string(&mut s).unwrap();
    assert_eq!(s, "alpha");
    // Two files of one name sit side by side, never overwriting.
    let g = send(&app, "GET", &format!("/api/zip?files={top},{top}"), &boss, None, vec![]).await;
    assert_eq!(names(&g.bytes), ["a (2).txt", "a.txt"]);
    // Others: shared files are fine, a folder that isn't theirs is refused as a whole.
    assert_eq!(send(&app, "GET", &format!("/api/zip?files={id},{sheet}"), &ann, None, vec![]).await.status, 200);
    assert_eq!(send(&app, "GET", &uri, &ann, None, vec![]).await.status, 403);
    assert_eq!(send(&app, "GET", &format!("/api/zip?files={top}"), &ann, None, vec![]).await.status, 403);
    assert_eq!(send(&app, "GET", "/api/zip", &boss, None, vec![]).await.status, 400);
    assert_eq!(send(&app, "GET", "/api/zip?files=nope", &boss, None, vec![]).await.status, 404);
    assert_eq!(send(&app, "GET", "/api/zip?folders=boss/Pics", &ann, None, vec![]).await.status, 403);
}

/// Card 331 B10: Select-all + Download of thousands of photos can't go in a GET address, so the
/// same zip is also asked for by POST (form fields `files` and `folders`, as in the GET). Same
/// permission checks per id; 5,000 ids work; the GET still works for links already out there.
#[tokio::test]
async fn zip_by_post_takes_thousands_of_ids_with_the_same_permissions() {
    let (app, boss, ann, _vic, id, sheet) = setup().await;
    let g = send(&app, "POST", "/api/files?name=a.txt&as_is=1&folder=boss", &boss, None, b"top".to_vec()).await;
    let top = g.json["id"].as_str().unwrap().to_string();
    assert!(send(&app, "POST", "/api/folders?path=boss&name=Pics", &boss, None, vec![]).await.status < 300);
    let count = |bytes: &[u8]| zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).unwrap().len();
    let form = |ids: &[String], folders: &str| {
        let mut f = form_urlencoded::Serializer::new(String::new());
        f.append_pair("files", &ids.join(","));
        f.append_pair("folders", folders);
        f.finish().into_bytes()
    };
    // 5,000 ids (the address of a GET with them would be ~170 KB).
    let many: Vec<String> = std::iter::repeat_n(id.clone(), 5000).collect();
    let g = send(&app, "POST", "/api/zip", &boss, None, form(&many, "")).await;
    assert_eq!(g.status, 200, "{}", String::from_utf8_lossy(&g.bytes[..g.bytes.len().min(200)]));
    assert_eq!(count(&g.bytes), 5000);
    // The same permission check per id: ann may see the shared two, not boss's own file; one
    // such id among 5,000 refuses the whole request, nothing is left out silently.
    assert_eq!(send(&app, "POST", "/api/zip", &ann, None, form(&many, "")).await.status, 200);
    let mut mixed = many.clone();
    mixed[2500] = top.clone();
    assert_eq!(send(&app, "POST", "/api/zip", &ann, None, form(&mixed, "")).await.status, 403);
    assert_eq!(send(&app, "POST", "/api/zip", &boss, None, form(&mixed, "")).await.status, 200);
    mixed[10] = "nope".into();
    assert_eq!(send(&app, "POST", "/api/zip", &boss, None, form(&mixed, "")).await.status, 404);
    // Nothing named is still 400; a folder you can't see is still 403.
    assert_eq!(send(&app, "POST", "/api/zip", &boss, None, form(&[], "")).await.status, 400);
    assert_eq!(send(&app, "POST", "/api/zip", &ann, None, form(std::slice::from_ref(&sheet), "boss/Pics")).await.status, 403);
    // Signed out: refused like any request.
    assert_ne!(send(&app, "POST", "/api/zip", "", None, form(&many, "")).await.status, 200);
    // Links already out there (GET) keep working.
    assert_eq!(send(&app, "GET", &format!("/api/zip?files={id},{sheet}"), &boss, None, vec![]).await.status, 200);
}

/// Card 331 B10 round 2: the browser saves the zip from a hidden frame, so it can't show an error
/// page there. It first asks `POST /api/zip` with `check=1`: the same checks, a plain JSON answer
/// (`{"ok":true}` or `{"error":...}` with the status), and no zip made.
#[tokio::test]
async fn zip_check_answers_before_the_download_starts() {
    let (app, boss, ann, _vic, id, sheet) = setup().await;
    let g = send(&app, "POST", "/api/files?name=a.txt&as_is=1&folder=boss", &boss, None, b"top".to_vec()).await;
    let top = g.json["id"].as_str().unwrap().to_string();
    let form = |ids: &[String]| {
        let mut f = form_urlencoded::Serializer::new(String::new());
        f.append_pair("files", &ids.join(","));
        f.append_pair("check", "1");
        f.finish().into_bytes()
    };
    let many: Vec<String> = std::iter::repeat_n(id.clone(), 5000).collect();
    let g = send(&app, "POST", "/api/zip", &boss, None, form(&many)).await;
    assert_eq!((g.status, g.json["ok"].as_bool()), (200, Some(true)), "a JSON yes, not a zip");
    let g = send(&app, "POST", "/api/zip", &ann, None, form(&[id.clone(), top])).await;
    assert_eq!(g.status, 403);
    assert!(g.json["error"].as_str().is_some_and(|e| !e.is_empty()), "{:?}", g.json);
    let g = send(&app, "POST", "/api/zip", &boss, None, form(&["nope".to_string()])).await;
    assert_eq!(g.status, 404);
    assert!(g.json["error"].is_string());
    assert_eq!(send(&app, "POST", "/api/zip", &boss, None, form(&[])).await.status, 400);
    assert_eq!(send(&app, "POST", "/api/zip", "", None, form(&[sheet])).await.status, 401);
}

/// `bytes` with one more part.
fn with_part(bytes: &[u8], name: &str, text: &str) -> Vec<u8> {
    let mut z = zip::ZipWriter::new_append(std::io::Cursor::new(bytes.to_vec())).unwrap();
    z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
    z.write_all(text.as_bytes()).unwrap();
    z.finish().unwrap().into_inner()
}

/// A comment (`id`, words, its paragraph's id) as the program sends it.
fn said(id: u32, text: &str, pid: &str) -> String {
    format!(r#"<w:comment w:id="{id}" w:author="Whoever"><w:p w14:paraId="{pid}"><w:r><w:t>{text}</w:t></w:r></w:p></w:comment>"#)
}

/// The document with these comments and commentsExtended entries (paragraph id, what it answers, resolved).
fn with_comments(comments: &[String], ext: &[(&str, &str, u8)]) -> Vec<u8> {
    let ext: String = ext
        .iter()
        .map(|(pid, parent, done)| {
            let parent = if parent.is_empty() { String::new() } else { format!(r#" w15:paraIdParent="{parent}""#) };
            format!(r#"<w15:commentEx w15:paraId="{pid}"{parent} w15:done="{done}"/>"#)
        })
        .collect();
    let ext = format!(r#"<w15:commentsEx xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml">{ext}</w15:commentsEx>"#);
    with_part(&docx(PLAIN, &comments.concat()), "word/commentsExtended.xml", &ext)
}

/// Card 482: a writer who was just made a commenter sends the text they typed. It can't be kept, so
/// the answer is never "saved" (the page then keeps it, unsaved, and says so).
#[tokio::test]
async fn text_from_somebody_who_may_only_comment_now_is_never_answered_saved() {
    let (app, boss, ann, _vic, id, _sheet) = setup().await;
    let url = format!("/api/files/{id}");
    let role = async |role: &str| {
        let g = send(&app, "POST", &format!("{url}/sharing"), &boss, None, js(json!({"people": {"ann": role}}))).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
    };
    let typed = || docx(&format!("{PLAIN}<w:p><w:r><w:t>Typed</w:t></w:r></w:p>"), "");
    role("edit").await;
    let v1 = send(&app, "GET", &url, &ann, None, vec![]).await.etag;
    let g = send_headers(&app, "PUT", &url, &ann, Some(&v1), &[("X-Docs-Mode", "edit")], typed()).await;
    assert_eq!(g.status, 200, "a writer's save says how the page was open, and is kept: {:?}", g.json);
    role("comment").await;
    let before = send(&app, "GET", &url, &boss, None, vec![]).await;
    assert_eq!(before.bytes, typed());
    // A page open for commenting, with the text alone: nothing is written, and the answer says so.
    let only_text = json!({"text": true, "deleted": [], "changed": [], "resolved": []});
    let g = send_headers(&app, "PUT", &url, &ann, Some(&before.etag), &COMMENTING, docx(PLAIN, "")).await;
    assert_eq!((g.status, &g.json["version"], &g.json["left_out"]), (200, &json!(before.etag), &only_text), "{:?}", g.json);
    // A page that says it was open for changing: refused whatever is in it (formatting can't be
    // compared), also on an older version, and so is a word nobody knows.
    let bold = docx(&format!("{PLAIN}<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Typed</w:t></w:r></w:p>"), "");
    for (mode, version) in [("edit", &before.etag), ("edit", &v1), ("", &before.etag), ("else", &before.etag)] {
        let g = send_headers(&app, "PUT", &url, &ann, Some(version), &[("X-Docs-Mode", mode)], bold.clone()).await;
        assert_eq!(g.status, 403, "{mode}: {:?}", g.json);
    }
    let now = send(&app, "GET", &url, &boss, None, vec![]).await;
    assert_eq!((&now.bytes, &now.etag), (&before.bytes, &before.etag), "nothing written");
    // With a comment: that is kept, on its words, and the answer says the text isn't in.
    let more = docx(&format!("{PLAIN}<w:p><w:r><w:t>Typed more</w:t></w:r></w:p>"), &said(5, "Nice", "10000001"));
    let g = send_headers(&app, "PUT", &url, &ann, Some(&before.etag), &COMMENTING, more).await;
    assert_eq!((g.status, &g.json["left_out"]), (200, &only_text), "{:?}", g.json);
    let now = send(&app, "GET", &url, &boss, None, vec![]).await;
    assert_eq!(part(&now.bytes, "word/document.xml"), part(&before.bytes, "word/document.xml"), "the server's text, byte for byte");
    assert!(part(&now.bytes, "word/comments.xml").contains(">Nice<"));
    // And by a page open for commenting.
    let two = docx(&format!("{PLAIN}<w:p><w:r><w:t>Typed</w:t></w:r></w:p>"), &[said(5, "Nice", "10000001"), said(6, "Two", "10000002")].concat());
    let mode = [("X-Docs-Mode", "comment"), ("X-Comment-Ids", "5=0")];
    let g = send_headers(&app, "PUT", &url, &ann, Some(&now.etag), &mode, two).await;
    assert_eq!((g.status, g.json.get("left_out")), (200, None), "{:?}", g.json);
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Card 495, second review: a page from before the header, open since its person was a writer, sends what
/// they typed beside a comment and doesn't read `left_out`. It is refused, so that it says "Not saved".
#[tokio::test]
async fn a_page_from_before_the_header_never_loses_what_was_typed() {
    let (app, boss, ann, _vic, id, _sheet) = setup().await;
    let url = format!("/api/files/{id}");
    let (pic, other) = ("<w:p><w:r><w:drawing/></w:r></w:p>", "<w:p><w:r><w:t>Typed</w:t></w:r></w:p>");
    let server = format!("{PLAIN}{pic}{PLAIN}");
    let v = send(&app, "GET", &url, &boss, None, vec![]).await.etag;
    assert_eq!(send(&app, "PUT", &url, &boss, Some(&v), docx(&server, "")).await.status, 200);
    let before = send(&app, "GET", &url, &boss, None, vec![]).await;
    let world = r#"<w:p><w:r><w:t xml:space="preserve">Hello </w:t></w:r><w:commentRangeStart w:id="5"/><w:r><w:t>world</w:t></w:r><w:commentRangeEnd w:id="5"/></w:p>"#;
    let nice = said(5, "Nice", "10000001");
    let bodies = [
        ("typed at the comment", format!("{}{pic}{PLAIN}", world.replace("Hello ", "Hello big "))),
        ("typed above it", format!("{other}{world}{pic}{PLAIN}")),
        ("typed below it", format!("{world}{pic}{PLAIN}{other}")),
        ("a picture put in", format!("{world}{pic}{pic}{PLAIN}")),
        ("a picture beside the words", format!("{}{pic}{PLAIN}", world.replace("</w:p>", "<w:r><w:drawing/></w:r></w:p>"))),
        ("a picture taken out", format!("{world}{PLAIN}")),
        ("a symbol put in", format!(r#"{world}<w:p><w:r><w:sym w:font="Wingdings" w:char="F04A"/></w:r></w:p>{pic}{PLAIN}"#)),
        ("a date put in", format!(r#"{world}<w:p><w:fldSimple w:instr=" DATE "><w:r><w:t>1 May 2020</w:t></w:r></w:fldSimple></w:p>{pic}{PLAIN}"#)),
        ("a picture moved", format!("{pic}{world}{PLAIN}")),
    ];
    for (what, body) in &bodies {
        for comments in [nice.as_str(), ""] {
            let g = send(&app, "PUT", &url, &ann, Some(&before.etag), docx(body, comments)).await;
            assert_eq!(g.status, 403, "{what}: {:?}", g.json);
            let words = "This page is from before an update, or you can only comment now. Copy what you typed, then load the page again.";
            assert_eq!(g.json["error"], words, "{what}");
        }
    }
    let now = send(&app, "GET", &url, &boss, None, vec![]).await;
    assert_eq!((&now.bytes, &now.etag), (&before.bytes, &before.etag), "nothing written");
    // A page open for commenting: its comment is kept. And one from before the header with nothing but a comment.
    let g = send_headers(&app, "PUT", &url, &ann, Some(&before.etag), &COMMENTING, docx(&bodies[3].1, &nice)).await;
    assert_eq!((g.status, g.json.get("left_out")), (200, None), "{:?}", g.json);
    let v = g.json["version"].as_str().unwrap();
    let g = send_ids(&app, "PUT", &url, &ann, Some(v), "5=0", docx(&format!("{world}{pic}{PLAIN}"), &said(5, "Nicer", "10000001"))).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert!(part(&send(&app, "GET", &url, &boss, None, vec![]).await.bytes, "word/comments.xml").contains(">Nicer<"));
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Card 495: a comment without marks in the text was dropped and answered "saved".
#[tokio::test]
async fn a_comment_without_a_place_is_kept_and_stays_yours() {
    let (app, boss, ann, _vic, id, _sheet) = setup().await;
    let url = format!("/api/files/{id}");
    let mut v = send(&app, "GET", &url, &ann, None, vec![]).await.etag;
    for (ids, text) in [("", "Nowhere"), ("7=0", "Nowhere, twice")] {
        let g = send_ids(&app, "PUT", &url, &ann, Some(&v), ids, docx(PLAIN, &said(7, text, "10000001"))).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        assert!(g.json.get("left_out").is_none(), "{:?}", g.json);
        // Named, by her own number for it, when it is new.
        assert_eq!(g.json["no_place"], if ids.is_empty() { json!([7]) } else { Value::Null }, "{:?}", g.json);
        v = g.json["version"].as_str().unwrap().to_string();
        let c = part(&send(&app, "GET", &url, &boss, None, vec![]).await.bytes, "word/comments.xml");
        assert!(c.contains(&format!(">{text}<")) && c.matches("<w:comment ").count() == 1, "{c}");
    }
    let g = send_ids(&app, "PUT", &url, &ann, Some(&v), "7=0", docx(PLAIN, "")).await;
    assert_eq!((g.status, g.json.get("left_out")), (200, None), "and hers to delete: {:?}", g.json);
    let c = part(&send(&app, "GET", &url, &boss, None, vec![]).await.bytes, "word/comments.xml");
    assert!(!c.contains("Nowhere"), "{c}");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Card 495 (walk snags 6 and 28): a change to somebody else's comment was dropped and answered
/// "saved". Alone it is refused; beside comments that are kept, the answer names it.
#[tokio::test]
async fn a_change_to_somebody_elses_comment_is_never_answered_saved() {
    let (app, boss, ann, _vic, id, _sheet) = setup().await;
    let url = format!("/api/files/{id}");
    let three = [said(1, "First", "0000000A"), said(2, "Second", "0000000B"), said(3, "Third", "0000000C")];
    let v = send(&app, "GET", &url, &boss, None, vec![]).await.etag;
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/></Relationships>"#;
    let theirs = with_part(&docx(PLAIN, &three.concat()), "word/_rels/document.xml.rels", rels);
    assert_eq!(send(&app, "PUT", &url, &boss, Some(&v), theirs).await.status, 200);
    let before = send(&app, "GET", &url, &boss, None, vec![]).await;
    // Unchanged, but for how it is written: nothing to save, nothing left out.
    let same = [said(1, "First ", "0000000A"), three[1].clone(), three[2].clone()];
    let g = send(&app, "PUT", &url, &ann, Some(&before.etag), with_comments(&same, &[("0000000A", "", 0)])).await;
    assert_eq!((g.status, g.json.get("left_out")), (200, None), "{:?}", g.json);
    // Each alone: refused, and the words say what.
    let changed = said(2, "EVIL", "0000000B");
    for (comments, done, word) in [
        (vec![three[1].clone(), three[2].clone()], 0, "delete"),
        (vec![three[0].clone(), changed.clone(), three[2].clone()], 0, "change"),
        (three.to_vec(), 1, "resolve"),
    ] {
        let g = send(&app, "PUT", &url, &ann, Some(&before.etag), with_comments(&comments, &[("0000000C", "", done)])).await;
        assert_eq!(g.status, 403, "{word}: {:?}", g.json);
        assert!(g.json["error"].as_str().unwrap().contains(word), "{word}: {:?}", g.json);
    }
    assert_eq!(send(&app, "GET", &url, &boss, None, vec![]).await.bytes, before.bytes, "nothing written");
    // All three beside a new comment of hers: that one is kept, and the answer names the others.
    let sent = with_comments(&[changed, three[2].clone(), said(9, "Mine", "0000000D")], &[("0000000C", "", 1)]);
    let g = send(&app, "PUT", &url, &ann, Some(&before.etag), sent).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(g.json["left_out"], json!({"text": false, "deleted": [1], "changed": [2], "resolved": [3]}));
    let now = send(&app, "GET", &url, &boss, None, vec![]).await;
    let c = part(&now.bytes, "word/comments.xml");
    assert!([">First<", ">Second<", ">Third<", ">Mine<"].iter().all(|t| c.contains(t)) && !c.contains("EVIL"), "{c}");
    // Boss answers hers; she deletes it: it stays for the answer's sake, and she is told, by her own number for it.
    let (mine, pid) = {
        let i = c.find(">Mine<").unwrap();
        let pid = c[..i].rsplit("paraId=\"").next().unwrap()[..8].to_string();
        (g.json["ids"]["9"].as_u64().unwrap(), pid)
    };
    let answered = {
        let with = c.replace("</w:comments>", &format!("{}</w:comments>", said(50, "Answer", "0000000E")));
        let ext = part(&now.bytes, "word/commentsExtended.xml").replace(
            "</w15:commentsEx>",
            &format!(r#"<w15:commentEx w15:paraId="0000000E" w15:paraIdParent="{pid}" w15:done="0"/></w15:commentsEx>"#),
        );
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let mut old = zip::ZipArchive::new(std::io::Cursor::new(&now.bytes)).unwrap();
        for i in 0..old.len() {
            let name = old.by_index(i).unwrap().name().to_string();
            let text = match name.as_str() {
                "word/comments.xml" => with.clone(),
                "word/commentsExtended.xml" => ext.clone(),
                other => part(&now.bytes, other),
            };
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(text.as_bytes()).unwrap();
        }
        z.finish().unwrap().into_inner()
    };
    assert_eq!(send(&app, "PUT", &url, &boss, Some(&now.etag), answered).await.status, 200);
    let v = send(&app, "GET", &url, &boss, None, vec![]).await.etag;
    let rest = |more: &[String]| with_comments(&[&three[..], &[said(50, "Answer", "0000000E")], more].concat(), &[]);
    let named = format!("9={mine}");
    let g = send_ids(&app, "PUT", &url, &ann, Some(&v), &named, rest(&[])).await;
    assert_eq!(g.status, 403, "{:?}", g.json);
    let g = send_ids(&app, "PUT", &url, &ann, Some(&v), &named, rest(&[said(10, "Another", "0000000F")])).await;
    assert_eq!((g.status, &g.json["left_out"]), (200, &json!({"text": false, "deleted": [9], "changed": [], "resolved": []})), "{:?}", g.json);
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Card 495: Docs brings an unlocked date up to today on opening. That is no change by the reader:
/// the comment is kept on its words, and the answer doesn't speak of text. A locked date is text.
#[tokio::test]
async fn a_letter_with_a_date_takes_a_comment_and_says_nothing_of_text() {
    let (app, boss, ann, _vic, id, _sheet) = setup().await;
    let url = format!("/api/files/{id}");
    let letter = |date: &str, lock: &str, name: &str| {
        let field = format!(r#"<w:p><w:fldSimple w:instr=" DATE "{lock}><w:r><w:t>{date}</w:t></w:r></w:fldSimple></w:p>"#);
        format!("{field}<w:p><w:r><w:t xml:space=\"preserve\">Dear </w:t></w:r>{name}</w:p>")
    };
    let name = r#"<w:commentRangeStart w:id="5"/><w:r><w:t>Ann</w:t></w:r><w:commentRangeEnd w:id="5"/>"#;
    let plain = "<w:r><w:t>Ann</w:t></w:r>";
    // Unlocked, also from a page that doesn't say how it was open.
    for (lock, mode) in [("", &[][..]), (r#" w:fldLock="1""#, &COMMENTING[..])] {
        let v = send(&app, "GET", &url, &boss, None, vec![]).await.etag;
        let g = send(&app, "PUT", &url, &boss, Some(&v), docx(&letter("1 May 2020", lock, plain), "")).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        let v = send(&app, "GET", &url, &ann, None, vec![]).await.etag;
        let sent = docx(&letter("23 December 2026", lock, name), &said(5, "Nice", "10000001"));
        let g = send_headers(&app, "PUT", &url, &ann, Some(&v), mode, sent).await;
        assert_eq!((g.status, g.json.get("no_place")), (200, None), "{:?}", g.json);
        assert_eq!(g.json["left_out"]["text"], if lock.is_empty() { Value::Null } else { json!(true) }, "{:?}", g.json);
        let d = part(&send(&app, "GET", &url, &boss, None, vec![]).await.bytes, "word/document.xml");
        assert!(d.contains("1 May 2020") && !d.contains("2026") && d.contains(r#"<w:commentRangeStart w:id="0"/>"#), "{d}");
    }
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// A reply has no marks of its own: beside the comment it answers it has a place, and isn't named.
#[tokio::test]
async fn a_reply_beside_its_parent_is_not_named() {
    let (app, _boss, ann, _vic, id, _sheet) = setup().await;
    let url = format!("/api/files/{id}");
    let v = send(&app, "GET", &url, &ann, None, vec![]).await.etag;
    let g = send(&app, "PUT", &url, &ann, Some(&v), commented(0, "Nice")).await;
    assert_eq!((g.status, g.json.get("no_place")), (200, None), "{:?}", g.json);
    let body = part(&commented(0, "Nice"), "word/document.xml");
    let body = &body[body.find("<w:p>").unwrap()..body.find("</w:body>").unwrap()];
    let ext = r#"<w15:commentsEx xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml"><w15:commentEx w15:paraId="10000002" w15:paraIdParent="10000001" w15:done="0"/></w15:commentsEx>"#;
    let sent = with_part(&docx(body, &[said(0, "Nice", "10000001"), said(1, "Yes", "10000002")].concat()), "word/commentsExtended.xml", ext);
    let g = send(&app, "PUT", &url, &ann, Some(g.json["version"].as_str().unwrap()), sent).await;
    assert_eq!((g.status, g.json.get("no_place")), (200, None), "{:?}", g.json);
    let d = part(&send(&app, "GET", &url, &ann, None, vec![]).await.bytes, "word/document.xml");
    assert_eq!(d.matches("<w:commentRangeStart ").count(), 2, "{d}");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Card 349: every real answer passes the pages' rule (browser_file.rs `is_ours`), for each kind of person.
#[tokio::test]
async fn s349j_every_real_answer_passes_the_pages_rule() {
    let (app, boss, ann, vic, id, sheet) = setup().await;
    let ok = |g: &Got, needs: &[&str]| match g.status {
        200..=299 => needs.iter().all(|k| g.json[*k].is_array() || g.json[*k].as_str().is_some_and(|s| !s.is_empty())),
        403 | 404 => g.json["error"].as_str().is_some_and(|s| !s.is_empty()),
        _ => true,
    };
    let v = send(&app, "GET", &format!("/api/files/{id}"), &boss, None, vec![]).await.etag;
    let g = send(&app, "PUT", &format!("/api/files/{id}"), &boss, Some(&v), commented(0, "one")).await;
    assert!(g.status == 200 && ok(&g, &["version"]), "{:?}", g.json);
    let list = send(&app, "GET", &format!("/api/files/{id}/history"), &boss, None, vec![]).await;
    let old = list.json["versions"][0]["v"].as_str().map(str::to_string).unwrap_or_else(|| panic!("{:?}", list.json));
    let none = "0123456789abcdef";
    let mut seen = std::collections::BTreeSet::new();
    for (who, cookie) in [("boss", &boss), ("ann", &ann), ("vic", &vic), ("nobody", &String::new())] {
        for file in [id.as_str(), sheet.as_str(), none, "%2e%2e", "x"] {
            for (m, path, needs) in [
                ("GET", String::new(), &[][..]),
                ("GET", "/sharing".into(), &["you"]),
                ("GET", "/history".into(), &["versions"]),
                ("GET", "/versions/nothere".into(), &[]),
                ("GET", "/thumb".into(), &[]),
                ("PUT", String::new(), &["version"]),
                ("POST", "/copy".into(), &["id"]),
                ("POST", "/docx?name=N".into(), &["id", "version"]),
                ("POST", "/add-sheets?name=copy.xlsx".into(), &["sheets"]),
                ("POST", "/versions/nothere/restore".into(), &["version"]),
                ("POST", format!("/versions/{old}/restore"), &["version"]),
                ("GET", "/no-such-route".into(), &[]),
            ] {
                let g = send(&app, m, &format!("/api/files/{file}{path}"), cookie, None, vec![]).await;
                seen.insert(g.status);
                assert!(ok(&g, needs), "{who} {m} {file}{path}: {} {:?}", g.status, String::from_utf8_lossy(&g.bytes));
            }
        }
        let g = send(&app, "POST", "/api/files?name=Mine.docx", cookie, None, docx(PLAIN, "")).await;
        assert!(ok(&g, &["id", "version"]), "{who}: {:?}", g.json);
        let g = send(&app, "POST", "/api/new?kind=docx", cookie, None, vec![]).await;
        assert!(ok(&g, &["id"]), "{who}: {} {:?}", g.status, g.json);
        let g = send(&app, "GET", "/api/files", cookie, None, vec![]).await;
        assert!(ok(&g, &["files"]), "{who}: {:?}", g.json);
    }
    assert!([200, 401, 403, 404].iter().all(|c| seen.contains(c)), "{seen:?}");
}

/// A document nested beyond any other takes no comment, as a damaged one doesn't: the save is refused and the
/// file stays as it was, whichever of the two is so.
#[tokio::test]
async fn a_document_nested_beyond_any_other_is_never_written_over() {
    let (app, boss, ann, _vic, id, _sheet) = setup().await;
    let uri = format!("/api/files/{id}");
    let deep = format!("{}{}", "<w:sdt>".repeat(300), "</w:sdt>".repeat(300));
    let before = send(&app, "GET", &uri, &boss, None, vec![]).await;
    let g = send_headers(&app, "PUT", &uri, &ann, Some(&before.etag), &COMMENTING, commented_and(0, "Nice", &deep)).await;
    assert_eq!((g.status, g.json["error"].as_str()), (403, Some("Only your comments can be saved (a part isn't readable XML).")), "{:?}", g.json);
    assert_eq!(send(&app, "GET", &uri, &boss, None, vec![]).await.bytes, before.bytes);

    let theirs = docx(&format!("{PLAIN}{deep}"), "");
    let g = send(&app, "PUT", &uri, &boss, Some(&before.etag), theirs.clone()).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let tag = g.json["version"].as_str().unwrap().to_string();
    let g = send_headers(&app, "PUT", &uri, &ann, Some(&tag), &COMMENTING, commented(0, "Nice")).await;
    assert_eq!((g.status, g.json["error"].as_str()), (403, Some("Only your comments can be saved (a part isn't readable XML).")), "{:?}", g.json);
    let now = send(&app, "GET", &uri, &boss, None, vec![]).await;
    assert!(now.bytes == theirs && now.etag == tag, "as the owner saved it");
    let _ = std::fs::remove_dir_all(&app.store.root);
}
