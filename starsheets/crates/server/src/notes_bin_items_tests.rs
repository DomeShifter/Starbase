//! Card 148 step 2a: the server owns each note's Bin fields (`binned` time, `deleted_by`,
//! `from_state`); the browser's clock and names are never believed. Every case through the real
//! HTTP router (class 10).

use super::tests::{Got, cookie_of, owned, post, send};
use super::*;
use std::path::PathBuf;

/// A server with boss (owner), ann and bob signed in: (app, ip, ann, bob).
async fn two() -> (Shared, String, String, String) {
    let (app, ip, boss) = owned().await;
    for u in ["ann", "bob"] {
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": u, "password": format!("{u}password1")})).await.status, 200);
    }
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword1"})).await);
    let bob = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "bob", "password": "bobpassword1"})).await);
    for c in [&ann, &bob] {
        assert_eq!(send(&app, &ip, "GET", "/api/files", c, &[], vec![]).await.status, 200);
    }
    (app, ip, ann, bob)
}

fn dir(app: &Shared, who: &str) -> PathBuf {
    app.store.root.join(who).join(notes::DIR)
}

fn etag(g: &Got) -> String {
    g.headers.get(header::ETAG).and_then(|v| v.to_str().ok()).unwrap_or("").trim_matches('"').to_string()
}

async fn open(app: &Shared, ip: &str, id: &str, c: &str) -> Got {
    send(app, ip, "GET", &format!("/api/notes/{id}"), c, &[], vec![]).await
}

/// Saves `body` from the notebook's current version (as a tab that is up to date does).
async fn save(app: &Shared, ip: &str, id: &str, c: &str, body: &str) -> Got {
    let v = etag(&open(app, ip, id, c).await);
    let g = send(app, ip, "PUT", &format!("/api/notes/{id}"), c, &[("if-match", &v)], body.as_bytes().to_vec()).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    g
}

/// The note `nid` as the server stored it.
async fn note(app: &Shared, ip: &str, id: &str, c: &str, nid: &str) -> Value {
    let b: Value = serde_json::from_slice(&open(app, ip, id, c).await.bytes).unwrap();
    b["notes"].as_array().unwrap().iter().find(|n| n["id"] == json!(nid)).cloned().unwrap_or(Value::Null)
}

fn now_iso() -> String {
    format!("{}Z", photos::routes::iso(store::now() as i64))
}

async fn notebook(app: &Shared, ip: &str, c: &str, name: &str) -> String {
    post(app, ip, "/api/notes", c, json!({"name": name})).await.json["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_binned_note_gets_the_servers_time_and_caller_not_the_browsers() {
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one"},{"id":"b","text":"two","state":"archived"}]}"#).await;
    let before = now_iso();
    // The browser sends its own (wrong) time, someone else's name and a made-up origin.
    let lies = r#""binned":"2020-01-01T00:00:00Z","deleted_by":"mallory","deleted_by_id":"x","from_state":"archived""#;
    let g = save(
        &app,
        &ip,
        &id,
        &ann,
        &format!(r#"{{"format":1,"notes":[{{"id":"a","text":"one","state":"binned",{lies}}},{{"id":"b","text":"two","state":"binned"}}]}}"#),
    )
    .await;
    let after = now_iso();
    let a = note(&app, &ip, &id, &ann, "a").await;
    let t = a["binned"].as_str().unwrap_or("");
    assert!(before.as_str() <= t && t <= after.as_str(), "server time, not the browser's: {a}");
    assert_eq!((a["deleted_by"].as_str(), a["from_state"].as_str()), (Some("ann"), Some("active")), "{a}");
    assert_eq!(a["deleted_by_id"], json!(auth::account_id(&app.store, "ann")), "{a}");
    // An archived note records that it came from the Archive (it will restore there).
    let b = note(&app, &ip, &id, &ann, "b").await;
    assert_eq!((b["from_state"].as_str(), b["deleted_by"].as_str()), (Some("archived"), Some("ann")), "{b}");
    // The tab's next save starts from what the server stored: no false "changed elsewhere".
    assert_eq!(g.json["etag"].as_str().unwrap_or(""), etag(&open(&app, &ip, &id, &ann).await));
}

#[tokio::test]
async fn a_later_save_cannot_change_a_binned_notes_fields() {
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one","state":"archived"}]}"#).await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one","state":"binned"}]}"#).await;
    let first = note(&app, &ip, &id, &ann, "a").await;
    assert!(first["binned"].is_string(), "{first}");
    // Ten days later a tab saves the note still binned but with its own fields, or none at all.
    let d = dir(&app, "ann");
    notes::CLOCK_SHIFT.lock().unwrap().push((d.clone(), 10 * 86_400));
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"edited","state":"binned","binned":"2099-01-01T00:00:00Z","deleted_by":"bob","from_state":"active"}]}"#).await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"edited again","state":"binned"}]}"#).await;
    notes::CLOCK_SHIFT.lock().unwrap().retain(|(x, _)| *x != d);
    let now = note(&app, &ip, &id, &ann, "a").await;
    assert_eq!(now["text"], "edited again", "the edit itself is kept");
    for k in ["binned", "deleted_by", "deleted_by_id", "from_state"] {
        assert_eq!(now[k], first[k], "{k} stays the server's: {now}");
    }
}

#[tokio::test]
async fn a_note_binned_before_the_upgrade_gets_a_full_30_days() {
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Old").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[]}"#).await;
    // A notebook written before this change: a binned note with only the browser's dates.
    let f = std::fs::read_dir(dir(&app, "ann")).unwrap().flatten().map(|e| e.path()).find(|p| p.to_string_lossy().contains(&id)).unwrap();
    std::fs::write(
        &f,
        r#"{"format":1,"notes":[{"id":"old","text":"x","state":"binned","modified":"2025-01-01T00:00:00.000Z"},{"id":"k","text":"keep"}]}"#,
    )
    .unwrap();
    let before = now_iso();
    save(
        &app,
        &ip,
        &id,
        &ann,
        r#"{"format":1,"notes":[{"id":"old","text":"x","state":"binned","modified":"2025-01-01T00:00:00.000Z"},{"id":"k","text":"kept"}]}"#,
    )
    .await;
    let old = note(&app, &ip, &id, &ann, "old").await;
    let t = old["binned"].as_str().unwrap_or("");
    assert!(before.as_str() <= t, "counted from now, not from its old date: {old}");
    assert_eq!(old["from_state"], "active", "{old}");
    assert!(old.get("deleted_by").is_none(), "nobody is named when the server doesn't know who: {old}");
}

#[tokio::test]
async fn an_editor_binning_in_a_shared_notebook_is_recorded_as_the_editor() {
    let (app, ip, ann, bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Shared").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one"}]}"#).await;
    let s = send(&app, &ip, "PUT", &format!("/api/notes/{id}/share"), &ann, &[], json!({"people": {"bob": "edit"}}).to_string().into_bytes()).await;
    assert_eq!(s.status, 200, "{:?}", s.json);
    save(&app, &ip, &id, &bob, r#"{"format":1,"notes":[{"id":"a","text":"one","state":"binned","deleted_by":"ann"}]}"#).await;
    let a = note(&app, &ip, &id, &ann, "a").await;
    assert_eq!(a["deleted_by"], "bob", "{a}");
    assert_eq!(a["deleted_by_id"], json!(auth::account_id(&app.store, "bob")), "{a}");
}

#[tokio::test]
async fn a_save_with_no_bin_change_is_stored_byte_for_byte() {
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    let body = "{ \"notes\": [ {\"text\":\"z\", \"id\":\"a\"} ],\n  \"format\": 1 }";
    save(&app, &ip, &id, &ann, body).await;
    assert_eq!(open(&app, &ip, &id, &ann).await.bytes, body.as_bytes(), "untouched when no Bin field changes");
    // Binning stamps once; sending the stored file back unchanged is again stored as sent.
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"z","state":"binned"}]}"#).await;
    let stored = open(&app, &ip, &id, &ann).await.bytes;
    save(&app, &ip, &id, &ann, std::str::from_utf8(&stored).unwrap()).await;
    assert_eq!(open(&app, &ip, &id, &ann).await.bytes, stored);
}

#[tokio::test]
async fn restoring_by_save_clears_the_bin_fields() {
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one","state":"binned"}]}"#).await;
    let binned = note(&app, &ip, &id, &ann, "a").await;
    assert!(binned["binned"].is_string() && binned["deleted_by"] == "ann", "{binned}");
    save(&app, &ip, &id, &ann, &serde_json::to_string(&json!({"format": 1, "notes": [{"id": "a", "text": "one", "state": "active", "binned": binned["binned"], "deleted_by": "ann", "from_state": "active"}]})).unwrap()).await;
    let back = note(&app, &ip, &id, &ann, "a").await;
    for k in ["binned", "deleted_by", "deleted_by_id", "from_state"] {
        assert!(back.get(k).is_none(), "{k} cleared on restore: {back}");
    }
}
