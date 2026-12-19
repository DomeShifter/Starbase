//! Card 336 S3: module routes found through the route table keep every stage of `handle`
//! (sign-in first, then the body limit), through the real HTTP router.

use super::tests::{Got, cookie_of, owned, post, send};
use super::*;

async fn get(app: &Shared, ip: &str, uri: &str, c: &str) -> Got {
    send(app, ip, "GET", uri, c, &[], vec![]).await
}

fn etag(g: &Got) -> String {
    g.headers.get(header::ETAG).and_then(|v| v.to_str().ok()).unwrap_or("").trim_matches('"').to_string()
}

/// A notes file body of exactly `n` bytes.
fn sized(n: usize) -> String {
    format!(r#"{{"format":1,"pad":"{}"}}"#, "x".repeat(n - 21))
}

/// The server with ann signed in and her Drive space made: (app, ip, ann).
async fn with_ann() -> (Shared, String, String) {
    let (app, ip, boss) = owned().await;
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "s336ann", "name": "Ann", "password": "s336annpassword"})).await.status, 200);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "s336ann", "password": "s336annpassword"})).await);
    assert_eq!(get(&app, &ip, "/api/files", &ann).await.status, 200);
    (app, ip, ann)
}

#[tokio::test]
async fn a_signed_out_notes_put_bigger_than_small_is_refused_and_writes_nothing() {
    let (app, ip, ann) = with_ann().await;
    let id = post(&app, &ip, "/api/notes", &ann, json!({"name": "Big"})).await.json["id"].as_str().unwrap().to_string();
    let uri = format!("/api/notes/{id}");
    let v = etag(&get(&app, &ip, &uri, &ann).await);
    let before = get(&app, &ip, &uri, &ann).await.bytes;
    let big = sized(SMALL_BYTES as usize + 10);

    // Signed out: refused at sign-in, before the body is read, and the note is as it was.
    let out = send(&app, &ip, "PUT", &uri, "", &[("if-match", &v)], big.as_bytes().to_vec()).await;
    assert_eq!(out.status, 401, "{:?}", out.json);
    let bad = send(&app, &ip, "PUT", &uri, "garbage", &[("if-match", &v)], big.as_bytes().to_vec()).await;
    assert_eq!(bad.status, 401, "{:?}", bad.json);
    assert_eq!(get(&app, &ip, &uri, &ann).await.bytes, before, "nothing written by the refused saves");

    // Positive control: the same save signed in does change what the same read sees.
    let ok = send(&app, &ip, "PUT", &uri, &ann, &[("if-match", &v)], big.as_bytes().to_vec()).await;
    assert_eq!(ok.status, 200, "{:?}", ok.json);
    assert_eq!(get(&app, &ip, &uri, &ann).await.bytes, big.as_bytes(), "the signed-in save is kept");
}

#[tokio::test]
async fn a_notes_post_keeps_the_small_body_limit() {
    let (app, ip, ann) = with_ann().await;
    let rows = |g: Got| g.json["rows"].as_array().map_or(0, Vec::len);
    let start = rows(get(&app, &ip, "/api/notes", &ann).await);
    let mut over = serde_json::to_vec(&json!({"name": "x".repeat(SMALL_BYTES as usize)})).unwrap();
    over.truncate(SMALL_BYTES as usize + 1);
    assert_eq!(send(&app, &ip, "POST", "/api/notes", &ann, &[], over).await.status, 413);
    assert_eq!(rows(get(&app, &ip, "/api/notes", &ann).await), start, "no notebook made by the refused body");
    // Positive control: a small body makes one.
    assert_eq!(post(&app, &ip, "/api/notes", &ann, json!({"name": "Small"})).await.status, 200);
    assert_eq!(rows(get(&app, &ip, "/api/notes", &ann).await), start + 1);
}

/// #1270 review: `PUT files/uploads/thumb` is a thumbnail save (small body), not an upload piece.
#[tokio::test]
async fn put_files_uploads_thumb_gets_the_small_body_limit() {
    let (app, ip, ann) = with_ann().await;
    let uri = "/api/files/uploads/thumb";
    let over = vec![b'x'; SMALL_BYTES as usize + 1];
    assert_eq!(send(&app, &ip, "PUT", uri, &ann, &[], over.clone()).await.status, 413);
    // Positive control: a small body gets past the limit to the thumbnail handler (no such file).
    let small = send(&app, &ip, "PUT", uri, &ann, &[], vec![b'x'; 10]).await;
    assert!(small.status != 413 && small.status >= 400, "{} {:?}", small.status, small.json);
    // Signed out: refused at sign-in, whatever the size.
    assert_eq!(send(&app, &ip, "PUT", uri, "", &[], over).await.status, 401);
}

/// Backup answers `backup` and `backup/<word>` only; a longer path has no row and answers as a
/// route that does not exist, as before the table.
#[tokio::test]
async fn a_backup_path_too_long_answers_as_no_route() {
    let (app, ip, boss) = owned().await;
    let none = get(&app, &ip, "/api/s336-nothing/a/b", &boss).await;
    let long = get(&app, &ip, "/api/backup/a/b", &boss).await;
    assert_eq!((long.status, &long.json), (none.status, &none.json));
    assert!(none.status >= 400, "{}", none.status);
    // Positive control: `backup` itself is answered by the backup handler.
    let b = get(&app, &ip, "/api/backup", &boss).await;
    assert_eq!(b.status, 200, "{:?}", b.json);
    assert_ne!(b.json, none.json);
}
