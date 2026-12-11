//! Shared drives, slice 8b (card 303): saving a document and commenting in a drive file, per
//! drive role, through the real router (rule 13h). Viewers read only (no Commenter role in a
//! drive, decision D11); Editors and Managers save, comments included; a person who is not a
//! member, or who was removed, gets the same answer as for a file that does not exist.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::io::{Read, Write};

use serde_json::{Value, json};

use super::*;
use crate::tests::{Got, cookie_of, owned, post, send};

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

/// A .docx whose word "world" carries comment 0 saying `text` (none when `text` is empty).
fn docx(text: &str) -> Vec<u8> {
    let (body, comments) = if text.is_empty() {
        ("<w:p><w:r><w:t>Hello world</w:t></w:r></w:p>".to_string(), String::new())
    } else {
        (
            r#"<w:p><w:r><w:t xml:space="preserve">Hello </w:t></w:r><w:commentRangeStart w:id="0"/><w:r><w:t>world</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>"#.to_string(),
            format!(r#"<w:comments {NS}><w:comment w:id="0" w:author="Whoever"><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:comment></w:comments>"#),
        )
    };
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    let mut parts = vec![
        ("[Content_Types].xml", r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#.to_string()),
        ("_rels/.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_string()),
        ("word/document.xml", format!("<w:document {NS}><w:body>{body}</w:body></w:document>")),
    ];
    if !comments.is_empty() {
        parts.push(("word/comments.xml", comments));
    }
    for (n, t) in parts {
        z.start_file(n, opts).unwrap();
        z.write_all(t.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn comments_of(bytes: &[u8]) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    if let Ok(mut f) = z.by_name("word/comments.xml") {
        f.read_to_string(&mut s).unwrap();
    }
    s
}

async fn account(app: &Shared, ip: &str, boss: &str, name: &str) -> String {
    let made = post(app, ip, "/api/users", boss, json!({"username": name, "name": name, "password": format!("{name}password1")})).await;
    assert_eq!(made.status, 200, "make {name}: {}", made.json);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": format!("{name}password1")})).await)
}

async fn call(app: &Shared, ip: &str, method: &str, uri: &str, who: &str, extra: &[(&str, &str)], body: Vec<u8>) -> Got {
    send(app, ip, method, uri, who, extra, body).await
}

async fn set(app: &Shared, ip: &str, id: &str, who: &str, members: Value) {
    let version = call(app, ip, "GET", &format!("/api/drives/{id}"), who, &[], vec![]).await.json["version"].clone();
    let body = serde_json::to_vec(&json!({"members": members, "version": version})).unwrap();
    let r = call(app, ip, "PUT", &format!("/api/drives/{id}/members"), who, &[], body).await;
    assert_eq!(r.status, 200, "members: {}", r.json);
}

fn etag(g: &Got) -> String {
    g.headers.get("etag").and_then(|v| v.to_str().ok()).unwrap_or("").to_string()
}

/// ann = Manager, bob = Editor, cy = Viewer, dee = signed in but not a member; Letter.docx in the
/// drive (uploaded by ann). (app, ip, boss, [ann, bob, cy, dee], drive id, file id)
async fn setup() -> (Shared, String, String, [String; 4], String, String) {
    let (app, ip, boss) = owned().await;
    let mut who = Vec::new();
    for n in ["ann", "bob", "cy", "dee"] {
        who.push(account(&app, &ip, &boss, n).await);
    }
    let made = post(&app, &ip, "/api/drives", &who[0], json!({"name": "Team"})).await;
    assert_eq!(made.status, 200, "create: {}", made.json);
    let id = made.json["id"].as_str().unwrap().to_string();
    set(&app, &ip, &id, &who[0], json!([["ann", "manager"], ["bob", "editor"], ["cy", "viewer"]])).await;
    let up = call(&app, &ip, "POST", &format!("/api/files?name=Letter.docx&as_is=1&folder=%2B{id}"), &who[0], &[], docx("")).await;
    assert_eq!(up.status, 201, "upload: {}", up.json);
    let file = up.json["id"].as_str().unwrap().to_string();
    let [a, b, c, d]: [String; 4] = who.try_into().unwrap();
    (app, ip, boss, [a, b, c, d], id, file)
}

async fn save(app: &Shared, ip: &str, who: &str, file: &str, body: Vec<u8>) -> Got {
    let now = call(app, ip, "GET", &format!("/api/files/{file}"), who, &[], vec![]).await;
    assert_eq!(now.status, 200, "read before saving");
    let v = etag(&now);
    call(app, ip, "PUT", &format!("/api/files/{file}"), who, &[("if-match", v.as_str())], body).await
}

async fn bytes_of(app: &Shared, ip: &str, who: &str, file: &str) -> Vec<u8> {
    call(app, ip, "GET", &format!("/api/files/{file}"), who, &[], vec![]).await.bytes
}

#[tokio::test]
async fn an_editor_and_a_manager_save_a_document_with_a_new_comment() {
    let (app, ip, _boss, [ann, bob, _cy, _dee], _id, file) = setup().await;
    let g = save(&app, &ip, &bob, &file, docx("From the editor")).await;
    assert_eq!(g.status, 200, "editor save: {}", g.json);
    assert!(comments_of(&bytes_of(&app, &ip, &ann, &file).await).contains("From the editor"), "the comment is in the saved file");
    let g = save(&app, &ip, &ann, &file, docx("From the manager")).await;
    assert_eq!(g.status, 200, "manager save: {}", g.json);
    assert!(comments_of(&bytes_of(&app, &ip, &bob, &file).await).contains("From the manager"));
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[tokio::test]
async fn a_viewer_cannot_save_or_comment_and_the_file_is_unchanged() {
    let (app, ip, _boss, [ann, bob, cy, _dee], _id, file) = setup().await;
    let before = bytes_of(&app, &ip, &ann, &file).await;
    let g = save(&app, &ip, &cy, &file, docx("Sneaky")).await;
    assert_eq!((g.status, g.json["error"].as_str()), (403, Some("You can only view that.")), "{}", g.json);
    // A viewer cannot add a comment marker either (an @mention), where an editor and a manager can.
    let uri = format!("/api/files/{file}/mentions");
    let mention = |who: &str| serde_json::to_vec(&json!({"users": [who]})).unwrap();
    let g = call(&app, &ip, "POST", &uri, &cy, &[], mention("bob")).await;
    assert_eq!((g.status, g.json["error"].as_str()), (403, Some("You can only view that.")), "{}", g.json);
    let g = call(&app, &ip, "POST", &uri, &ann, &[], mention("bob")).await;
    assert_eq!(g.status, 200, "manager: {}", g.json);
    assert_eq!(g.json["recorded"], json!(["bob"]));
    let g = call(&app, &ip, "POST", &uri, &bob, &[], mention("ann")).await;
    assert_eq!(g.status, 200, "editor: {}", g.json);
    assert_eq!(bytes_of(&app, &ip, &ann, &file).await, before, "nothing the viewer sent was kept");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[tokio::test]
async fn a_non_member_gets_the_same_answer_as_for_a_file_that_is_not_there() {
    let (app, ip, boss, [ann, _bob, _cy, dee], id, file) = setup().await;
    let missing = "0123456789abcdef";
    let uri_of = |f: &str, tail: &str| format!("/api/files/{f}{tail}");
    let attempts: [(&str, &str, Vec<u8>); 4] = [
        ("GET", "", vec![]),
        ("PUT", "", docx("Nope")),
        ("POST", "/mentions", serde_json::to_vec(&json!({"users": ["bob"]})).unwrap()),
        ("GET", "/sharing", vec![]),
    ];
    for (name, who) in [("dee", &dee), ("boss", &boss)] {
        for (m, tail, body) in &attempts {
            let real = call(&app, &ip, m, &uri_of(&file, tail), who, &[], body.clone()).await;
            let none = call(&app, &ip, m, &uri_of(missing, tail), who, &[], body.clone()).await;
            assert!(real.status == 403 || real.status == 404, "{name} {m}{tail}: {} {}", real.status, real.json);
            assert_eq!((real.status, &real.json), (none.status, &none.json), "{name} {m}{tail}: a drive file and a missing one answer alike");
        }
    }
    let g = call(&app, &ip, "GET", &format!("/api/drives/{id}"), &dee, &[], vec![]).await;
    let none = call(&app, &ip, "GET", "/api/drives/0123456789abcdef", &dee, &[], vec![]).await;
    assert_eq!((g.status, &g.json), (none.status, &none.json), "the drive itself too");
    assert!(comments_of(&bytes_of(&app, &ip, &ann, &file).await).is_empty(), "nothing was written");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[tokio::test]
async fn a_removed_member_is_refused_on_the_next_request() {
    let (app, ip, _boss, [ann, bob, _cy, _dee], id, file) = setup().await;
    assert_eq!(save(&app, &ip, &bob, &file, docx("Before")).await.status, 200);
    let v = etag(&call(&app, &ip, "GET", &format!("/api/files/{file}"), &bob, &[], vec![]).await);
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["cy", "viewer"]])).await;
    let missing = call(&app, &ip, "GET", "/api/files/0123456789abcdef", &bob, &[], vec![]).await;
    let g = call(&app, &ip, "GET", &format!("/api/files/{file}"), &bob, &[], vec![]).await;
    assert_eq!((g.status, &g.json), (missing.status, &missing.json), "read refused like a missing file");
    let g = call(&app, &ip, "PUT", &format!("/api/files/{file}"), &bob, &[("if-match", v.as_str())], docx("After")).await;
    assert!(g.status == 403 || g.status == 404, "save refused: {} {}", g.status, g.json);
    let g = call(&app, &ip, "POST", &format!("/api/files/{file}/mentions"), &bob, &[], serde_json::to_vec(&json!({"users": ["ann"]})).unwrap()).await;
    assert!(g.status == 403 || g.status == 404, "mention refused: {} {}", g.status, g.json);
    assert!(!comments_of(&bytes_of(&app, &ip, &ann, &file).await).contains("After"));
    let _ = std::fs::remove_dir_all(&app.store.root);
}

// Card 303 follow-up (8b S1): the server owner is not locked out by the "no such file" answer for
// ids missing from their view. Files in their own space and in a drive they are a member of
// answer exactly as for anyone with access; a drive they are not in still answers 404.
#[tokio::test]
async fn the_server_owner_still_gets_200_on_own_files_and_drives_they_are_in() {
    let (app, ip, boss, [ann, _bob, _cy, _dee], _id, theirs) = setup().await;
    let mine = call(&app, &ip, "POST", "/api/files?name=Own.docx&as_is=1", &boss, &[], docx("own")).await;
    assert_eq!(mine.status, 201, "upload: {}", mine.json);
    let own = mine.json["id"].as_str().unwrap().to_string();
    let made = post(&app, &ip, "/api/drives", &boss, json!({"name": "Boss drive"})).await;
    assert_eq!(made.status, 200, "create: {}", made.json);
    let did = made.json["id"].as_str().unwrap().to_string();
    let up = call(&app, &ip, "POST", &format!("/api/files?name=In.docx&as_is=1&folder=%2B{did}"), &boss, &[], docx("in")).await;
    assert_eq!(up.status, 201, "upload into their drive: {}", up.json);
    let inside = up.json["id"].as_str().unwrap().to_string();
    let mention = serde_json::to_vec(&json!({"users": []})).unwrap();
    for (what, f, text) in [("own space", &own, "own"), ("their drive", &inside, "in")] {
        let g = call(&app, &ip, "GET", &format!("/api/files/{f}"), &boss, &[], vec![]).await;
        assert_eq!(g.status, 200, "{what}: read");
        assert_eq!(comments_of(&g.bytes), comments_of(&docx(text)), "{what}: the normal bytes");
        let g = call(&app, &ip, "POST", &format!("/api/files/{f}/mentions"), &boss, &[], mention.clone()).await;
        assert_eq!(g.status, 200, "{what}: mentions {}", g.json);
    }
    let g = call(&app, &ip, "GET", &format!("/api/files/{own}/sharing"), &boss, &[], vec![]).await;
    assert_eq!(g.status, 200, "own file: sharing {}", g.json);
    // Not their drive: the same 404 as a made-up id, and ann (a member) still reads her own.
    for tail in ["", "/sharing", "/mentions"] {
        let (m, body) = if tail == "/mentions" { ("POST", mention.clone()) } else { ("GET", vec![]) };
        let g = call(&app, &ip, m, &format!("/api/files/{theirs}{tail}"), &boss, &[], body.clone()).await;
        let none = call(&app, &ip, m, &format!("/api/files/0123456789abcdef{tail}"), &boss, &[], body).await;
        assert_eq!((g.status, &g.json), (none.status, &none.json), "{tail}: not their drive");
        assert_eq!(g.status, 404, "{tail}");
    }
    assert_eq!(call(&app, &ip, "GET", &format!("/api/files/{theirs}"), &ann, &[], vec![]).await.status, 200);
    let _ = std::fs::remove_dir_all(&app.store.root);
}
