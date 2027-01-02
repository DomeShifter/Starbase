//! Card 148 step 2a: the server owns each note's Bin fields (`binned` time, `deleted_by`,
//! `from_state`); the browser's clock and names are never believed. Every case through the real
//! HTTP router (class 10).

use super::tests::{Got, cookie_of, owned, post, send};
use super::*;
use std::path::PathBuf;

/// A server with boss (owner), ann and bob signed in: (app, ip, ann, bob).
pub(super) async fn two() -> (Shared, String, String, String) {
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

pub(super) fn dir(app: &Shared, who: &str) -> PathBuf {
    app.store.root.join(who).join(notes::DIR)
}

fn etag(g: &Got) -> String {
    g.headers.get(header::ETAG).and_then(|v| v.to_str().ok()).unwrap_or("").trim_matches('"').to_string()
}

pub(super) async fn open(app: &Shared, ip: &str, id: &str, c: &str) -> Got {
    send(app, ip, "GET", &format!("/api/notes/{id}"), c, &[], vec![]).await
}

/// Saves `body` from the notebook's current version (as a tab that is up to date does).
pub(super) async fn save(app: &Shared, ip: &str, id: &str, c: &str, body: &str) -> Got {
    let v = etag(&open(app, ip, id, c).await);
    let g = send(app, ip, "PUT", &format!("/api/notes/{id}"), c, &[("if-match", &v)], body.as_bytes().to_vec()).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    g
}

/// The note `nid` as the server stored it.
pub(super) async fn note(app: &Shared, ip: &str, id: &str, c: &str, nid: &str) -> Value {
    let b: Value = serde_json::from_slice(&open(app, ip, id, c).await.bytes).unwrap();
    b["notes"].as_array().unwrap().iter().find(|n| n["id"] == json!(nid)).cloned().unwrap_or(Value::Null)
}

fn now_iso() -> String {
    format!("{}Z", photos::routes::iso(store::now() as i64))
}

pub(super) async fn notebook(app: &Shared, ip: &str, c: &str, name: &str) -> String {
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
    // L2 (2c): a binned note is frozen in saves, its text too (who/when can't move to other text).
    assert_eq!(now["text"], "one", "a binned note's text can't be changed by a save");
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
async fn a_save_cannot_unbin_a_note() {
    // Card 148 step 2d (review L5): the app restores through the `restore` item op now, so a save
    // that shows a binned note active (an old tab, or a stale copy) leaves it in the Bin, fields and all.
    let (app, ip, ann, bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one","state":"archived"}]}"#).await;
    assert_eq!(op(&app, &ip, &id, "a", "bin", &ann).await.status, 200);
    let binned = note(&app, &ip, &id, &ann, "a").await;
    assert!(binned["binned"].is_string() && binned["from_state"] == "archived", "{binned}");
    let unbin = serde_json::to_string(&json!({"format": 1, "notes": [{"id": "a", "text": "one", "state": "active"}]})).unwrap();
    save(&app, &ip, &id, &ann, &unbin).await;
    assert_eq!(note(&app, &ip, &id, &ann, "a").await, binned, "the owner's save can't un-bin it");
    // Nor can an editor's.
    give(&app, &ip, &id, &ann, "edit").await;
    save(&app, &ip, &id, &bob, &unbin).await;
    assert_eq!(note(&app, &ip, &id, &ann, "a").await, binned, "an editor's save can't un-bin it");
    // The item op still restores it, to where it came from.
    let g = op(&app, &ip, &id, "a", "restore", &bob).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let back = note(&app, &ip, &id, &ann, "a").await;
    assert_eq!(back["state"], "archived", "{back}");
    for k in ["binned", "deleted_by", "deleted_by_id", "from_state"] {
        assert!(back.get(k).is_none(), "{k} cleared on restore: {back}");
    }
}

#[tokio::test]
async fn an_item_op_names_the_version_it_started_from() {
    // Card 148 step 2d: the app takes the op's new version only when the op started from the
    // version it holds; otherwise its next save still gets 409 (someone else saved meanwhile).
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    let s = save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one"}]}"#).await;
    let held = s.json["etag"].as_str().unwrap().to_string();
    let g = op(&app, &ip, &id, "a", "bin", &ann).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(g.json["was"].as_str(), Some(held.as_str()), "{:?}", g.json);
    assert_eq!(g.json["etag"].as_str().unwrap(), etag(&open(&app, &ip, &id, &ann).await));
    // Already binned: nothing written, was == etag.
    let again = op(&app, &ip, &id, "a", "bin", &ann).await;
    assert_eq!(again.json["was"], again.json["etag"], "{:?}", again.json);
}

// ---- Card 148 step 2c: note item ops, and saves can't delete or change binned notes ----

/// Shares notebook `id` (Ann's) with bob as `role`.
pub(super) async fn give(app: &Shared, ip: &str, id: &str, ann: &str, role: &str) {
    let s = send(app, ip, "PUT", &format!("/api/notes/{id}/share"), ann, &[], json!({"people": {"bob": role}}).to_string().into_bytes()).await;
    assert_eq!(s.status, 200, "{:?}", s.json);
}

pub(super) async fn op(app: &Shared, ip: &str, id: &str, nid: &str, what: &str, c: &str) -> Got {
    send(app, ip, "POST", &format!("/api/notes/{id}/items/{nid}/{what}"), c, &[], vec![]).await
}

#[tokio::test]
async fn an_editor_save_that_leaves_a_note_out_bins_it_and_the_owner_restores_it() {
    let (app, ip, ann, bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Shared").await;
    save(
        &app,
        &ip,
        &id,
        &ann,
        r#"{"format":1,"notes":[{"id":"x","text":"keep me","state":"archived"},{"id":"y","text":"other"},{"id":"z","text":"old","state":"binned"}]}"#,
    )
    .await;
    give(&app, &ip, &id, &ann, "edit").await;
    let before = now_iso();
    // Bob's tab saves a notebook with only y: x (archived) and z (already binned) are left out.
    save(&app, &ip, &id, &bob, r#"{"format":1,"notes":[{"id":"y","text":"other"}]}"#).await;
    let x = note(&app, &ip, &id, &ann, "x").await;
    assert_eq!((x["text"].as_str(), x["state"].as_str()), (Some("keep me"), Some("binned")), "left out = moved to the Bin, never removed: {x}");
    assert_eq!((x["deleted_by"].as_str(), x["from_state"].as_str()), (Some("bob"), Some("archived")), "{x}");
    assert!(x["binned"].as_str().is_some_and(|t| t >= before.as_str()), "server time: {x}");
    let z = note(&app, &ip, &id, &ann, "z").await;
    assert_eq!(
        (z["text"].as_str(), z["state"].as_str()),
        (Some("old"), Some("binned")),
        "an editor can't delete a binned note for good by leaving it out: {z}"
    );
    assert_eq!(z["deleted_by"], "ann", "{z}");
    // The owner restores x: back to the Archive, Bin fields gone.
    let r = op(&app, &ip, &id, "x", "restore", &ann).await;
    assert_eq!(r.status, 200, "{:?}", r.json);
    let x = note(&app, &ip, &id, &ann, "x").await;
    assert_eq!((x["text"].as_str(), x["state"].as_str()), (Some("keep me"), Some("archived")), "{x}");
    assert!(x.get("binned").is_none() && x.get("deleted_by").is_none(), "{x}");
}

#[tokio::test]
async fn a_save_cannot_change_a_binned_notes_text_or_fields() {
    let (app, ip, ann, bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Shared").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"secret","state":"binned"}]}"#).await;
    let first = note(&app, &ip, &id, &ann, "a").await;
    give(&app, &ip, &id, &ann, "edit").await;
    save(
        &app,
        &ip,
        &id,
        &bob,
        r#"{"format":1,"notes":[{"id":"a","text":"swapped","state":"binned","binned":"2099-01-01T00:00:00Z","deleted_by":"bob","title":"t"}]}"#,
    )
    .await;
    assert_eq!(note(&app, &ip, &id, &ann, "a").await, first, "a binned note is frozen in saves");
}

#[tokio::test]
async fn item_ops_change_only_that_note_stamp_the_caller_and_bump_the_version() {
    let (app, ip, ann, bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Shared").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one"},{"id":"b","text":"two","color":"red"}]}"#).await;
    give(&app, &ip, &id, &ann, "edit").await;
    let v0 = etag(&open(&app, &ip, &id, &ann).await);
    let b0 = note(&app, &ip, &id, &ann, "b").await;
    let before = now_iso();
    let g = op(&app, &ip, &id, "a", "bin", &bob).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let v1 = etag(&open(&app, &ip, &id, &ann).await);
    assert_ne!(v0, v1, "the file version bumps");
    assert_eq!(g.json["etag"].as_str(), Some(v1.as_str()), "{:?}", g.json);
    let a = note(&app, &ip, &id, &ann, "a").await;
    assert_eq!((a["state"].as_str(), a["deleted_by"].as_str(), a["from_state"].as_str()), (Some("binned"), Some("bob"), Some("active")), "{a}");
    assert_eq!(a["deleted_by_id"], json!(auth::account_id(&app.store, "bob")), "{a}");
    assert!(a["binned"].as_str().is_some_and(|t| t >= before.as_str()), "{a}");
    assert_eq!(note(&app, &ip, &id, &ann, "b").await, b0, "only that note changes");
    // The editor may restore (he has Edit now); then it is active again.
    assert_eq!(op(&app, &ip, &id, "a", "restore", &bob).await.status, 200);
    assert_eq!(note(&app, &ip, &id, &ann, "a").await["state"], "active");
}

#[tokio::test]
async fn an_archived_note_restores_archived() {
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one","state":"archived"}]}"#).await;
    assert_eq!(op(&app, &ip, &id, "a", "bin", &ann).await.status, 200);
    assert_eq!(note(&app, &ip, &id, &ann, "a").await["from_state"], "archived");
    assert_eq!(op(&app, &ip, &id, "a", "restore", &ann).await.status, 200);
    assert_eq!(note(&app, &ip, &id, &ann, "a").await["state"], "archived");
}

#[tokio::test]
async fn a_restore_queued_before_a_second_delete_does_not_undo_it() {
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one"}]}"#).await;
    assert_eq!(op(&app, &ip, &id, "a", "bin", &ann).await.status, 200);
    let seen = note(&app, &ip, &id, &ann, "a").await["binned"].as_str().unwrap().to_string();
    // Another tab restores it and, a minute later, deletes it again; this tab's queued restore still names the first delete.
    assert_eq!(op(&app, &ip, &id, "a", "restore", &ann).await.status, 200);
    let d = dir(&app, "ann");
    notes::CLOCK_SHIFT.lock().unwrap().push((d.clone(), 60));
    assert_eq!(op(&app, &ip, &id, "a", "bin", &ann).await.status, 200);
    notes::CLOCK_SHIFT.lock().unwrap().retain(|(x, _)| *x != d);
    let again = note(&app, &ip, &id, &ann, "a").await["binned"].as_str().unwrap().to_string();
    assert_ne!(again, seen);
    let late = send(&app, &ip, "POST", &format!("/api/notes/{id}/items/a/restore?binned={}", seen.replace(':', "%3A")), &ann, &[], vec![]).await;
    assert_eq!(late.status, 409, "{:?}", late.json);
    assert_eq!(late.json["note"]["state"], "binned");
    assert_eq!(note(&app, &ip, &id, &ann, "a").await["state"], "binned");
    // A restore naming the current delete brings it back.
    let now = send(&app, &ip, "POST", &format!("/api/notes/{id}/items/a/restore?binned={}", again.replace(':', "%3A")), &ann, &[], vec![]).await;
    assert_eq!(now.status, 200, "{:?}", now.json);
}

/// Card 700: "Delete forever" is about the delete that the page showed, not a later one of the same note.
#[tokio::test]
async fn delete_forever_does_not_reach_a_later_delete_of_the_same_note() {
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one"}]}"#).await;
    assert_eq!(op(&app, &ip, &id, "a", "bin", &ann).await.status, 200);
    let seen = note(&app, &ip, &id, &ann, "a").await["binned"].as_str().unwrap().to_string();
    // Another tab restores it, writes in it and deletes it again a minute later.
    assert_eq!(op(&app, &ip, &id, "a", "restore", &ann).await.status, 200);
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one and more"}]}"#).await;
    let d = dir(&app, "ann");
    notes::CLOCK_SHIFT.lock().unwrap().push((d.clone(), 60));
    assert_eq!(op(&app, &ip, &id, "a", "bin", &ann).await.status, 200);
    notes::CLOCK_SHIFT.lock().unwrap().retain(|(x, _)| *x != d);
    let stored = note(&app, &ip, &id, &ann, "a").await;
    let again = stored["binned"].as_str().unwrap().to_string();
    assert_ne!(again, seen);
    let forget = |t: String| format!("/api/notes/{id}/items/a/forget?binned={}", t.replace(':', "%3A"));
    let late = send(&app, &ip, "POST", &forget(seen), &ann, &[], vec![]).await;
    assert_eq!(late.status, 409, "{:?}", late.json);
    assert_eq!(late.json["note"], stored, "the page gets the note back");
    assert_eq!(note(&app, &ip, &id, &ann, "a").await, stored, "nothing written");
    let now = send(&app, &ip, "POST", &forget(again), &ann, &[], vec![]).await;
    assert_eq!(now.status, 200, "{:?}", now.json);
    assert_eq!(note(&app, &ip, &id, &ann, "a").await, Value::Null, "gone for good");
}

#[tokio::test]
async fn two_tabs_restore_the_same_note_once() {
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one","state":"binned"}]}"#).await;
    assert_eq!(op(&app, &ip, &id, "a", "restore", &ann).await.status, 200);
    let second = op(&app, &ip, &id, "a", "restore", &ann).await;
    assert_eq!(second.status, 409, "{:?}", second.json);
    assert_eq!(second.json["error"], "That isn't in the Bin any more.");
}

#[tokio::test]
async fn an_editor_cannot_forget_a_note_and_the_owner_can() {
    let (app, ip, ann, bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Shared").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one","state":"binned"},{"id":"b","text":"two"}]}"#).await;
    give(&app, &ip, &id, &ann, "edit").await;
    let v = etag(&open(&app, &ip, &id, &ann).await);
    let g = op(&app, &ip, &id, "a", "forget", &bob).await;
    assert_eq!(g.status, 403, "{:?}", g.json);
    assert_eq!(etag(&open(&app, &ip, &id, &ann).await), v, "nothing written");
    // Only a binned note can be deleted for good.
    assert_eq!(op(&app, &ip, &id, "b", "forget", &ann).await.status, 409);
    assert_eq!(op(&app, &ip, &id, "a", "forget", &ann).await.status, 200);
    assert_eq!(note(&app, &ip, &id, &ann, "a").await, Value::Null, "gone for good");
    let again = op(&app, &ip, &id, "a", "restore", &ann).await;
    assert_eq!((again.status, again.json["error"].as_str()), (404, Some("That note was deleted for good.")));
}

#[tokio::test]
async fn a_viewer_gets_403_on_every_item_op() {
    let (app, ip, ann, bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Shared").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one"},{"id":"b","text":"two","state":"binned"}]}"#).await;
    give(&app, &ip, &id, &ann, "view").await;
    let v = etag(&open(&app, &ip, &id, &ann).await);
    for (nid, what) in [("a", "bin"), ("b", "restore"), ("b", "forget")] {
        let g = op(&app, &ip, &id, nid, what, &bob).await;
        assert_eq!(g.status, 403, "{what}: {:?}", g.json);
    }
    assert_eq!(etag(&open(&app, &ip, &id, &ann).await), v, "nothing written");
}

/// Writes `json` over notebook `id`'s file on disk (a file made by hand or by an old version).
fn put_file(app: &Shared, id: &str, json: &str) {
    let d = dir(app, "ann");
    let ix: Value = serde_json::from_slice(&std::fs::read(d.join("notebooks.json")).unwrap()).unwrap();
    let file = ix["notebooks"][id]["file"].as_str().unwrap().to_string();
    std::fs::write(d.join(file), json).unwrap();
}

/// Card 148 L6: two notes in the stored file share an id. A save that names only the first (the app's
/// copy of the second has its repaired id) never drops the second: it goes to the Bin, text kept.
#[tokio::test]
async fn l6_a_duplicate_id_note_is_never_dropped_by_a_save() {
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one"}]}"#).await;
    put_file(&app, &id, r#"{"format":1,"notes":[{"id":"a","text":"one"},{"id":"a","text":"two"},{"text":"three"}]}"#);
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one, edited"}]}"#).await;
    let b: Value = serde_json::from_slice(&open(&app, &ip, &id, &ann).await.bytes).unwrap();
    let texts: Vec<(&str, &str, &str)> = b["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["id"].as_str().unwrap_or(""), n["text"].as_str().unwrap_or(""), n["state"].as_str().unwrap_or("active")))
        .collect();
    assert_eq!(texts, vec![("a", "one, edited", "active"), ("fixed-1", "two", "binned"), ("fixed-2", "three", "binned")], "{b}");
}

/// Card 148 L6: the app calls the second duplicate `fixed-1` (the same shared rule); a Bin op on that
/// id reaches it (it used to answer 404 "deleted for good", and the app then dropped the note).
#[tokio::test]
async fn l6_a_bin_op_reaches_the_duplicate_by_its_repaired_id() {
    let (app, ip, ann, _bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one"}]}"#).await;
    let t = now_iso();
    put_file(
        &app,
        &id,
        &format!(
            r#"{{"format":1,"notes":[{{"id":"a","text":"one"}},{{"id":"a","text":"two","state":"binned","binned":"{t}","deleted_by":"ann","from_state":"active"}}]}}"#
        ),
    );
    let g = op(&app, &ip, &id, "fixed-1", "restore", &ann).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let two = note(&app, &ip, &id, &ann, "fixed-1").await;
    assert_eq!((two["text"].as_str(), two["state"].as_str()), (Some("two"), Some("active")), "{two}");
    assert_eq!(note(&app, &ip, &id, &ann, "a").await["text"], "one");
}

/// Card 700: a page asks whether its notebook changed. The notebook comes only if it did, and one that lies there as it
/// was read last isn't read again.
#[tokio::test]
async fn a_notebook_asked_for_since_its_own_version_is_an_empty_answer() {
    let (app, ip, ann, bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    let one = r#"{"format":1,"notes":[{"id":"a","text":"one"}]}"#;
    let two = r#"{"format":1,"notes":[{"id":"a","text":"two"}]}"#;
    save(&app, &ip, &id, &ann, one).await;
    let v = etag(&open(&app, &ip, &id, &ann).await);
    let since = async |v: &str, who: &str| send(&app, &ip, "GET", &format!("/api/notes/{id}?since={v}"), who, &[], vec![]).await;
    let g = since(&v, &ann).await;
    assert_eq!((g.status, g.bytes.len(), etag(&g)), (200, 0, v.clone()));
    // Any other version, or none: all of it.
    for old in ["", "00"] {
        let g = since(old, &ann).await;
        assert_eq!((g.status, etag(&g)), (200, v.clone()));
        assert!(!g.bytes.is_empty());
    }
    // Changed at once, with the same length: never missed.
    let g = save(&app, &ip, &id, &ann, two).await;
    let new = g.json["etag"].as_str().unwrap().to_string();
    let g = since(&v, &ann).await;
    assert_eq!(etag(&g), new);
    assert!(String::from_utf8_lossy(&g.bytes).contains("two"));
    // Read, and then not again: other bytes under the same time and length aren't noticed.
    let ix: Value = serde_json::from_slice(&std::fs::read(dir(&app, "ann").join("notebooks.json")).unwrap()).unwrap();
    let path = dir(&app, "ann").join(ix["notebooks"][&id]["file"].as_str().unwrap());
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    let lies = |bytes: &[u8]| {
        std::fs::write(&path, bytes).unwrap();
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(old).unwrap();
    };
    let bytes = std::fs::read(&path).unwrap();
    lies(&bytes);
    assert!(since(&new, &ann).await.bytes.is_empty());
    lies(&vec![b' '; bytes.len()]);
    assert!(since(&new, &ann).await.bytes.is_empty(), "not read again");
    lies(&bytes[1..]);
    assert!(!since(&new, &ann).await.bytes.is_empty(), "another length is read");
    // Who may not see it isn't told either.
    assert_eq!(since(&new, &bob).await.status, 404);
}

/// Card 680: "not here" says whether it is the note that is gone for good. A notebook in the Notebook Bin, one that isn't shared
/// with the caller and one that isn't there at all say nothing of the kind: the page then keeps what was asked for.
#[tokio::test]
async fn notes_keep_words_a_404_says_whether_the_note_or_its_notebook_is_gone() {
    let (app, ip, ann, bob) = two().await;
    let id = notebook(&app, &ip, &ann, "Work").await;
    save(&app, &ip, &id, &ann, r#"{"format":1,"notes":[{"id":"a","text":"one","state":"binned"}]}"#).await;
    let empty = notebook(&app, &ip, &ann, "No list").await;
    put_file(&app, &empty, r#"{"format":1}"#);
    for what in ["bin", "restore", "forget"] {
        for (book, nid) in [(&id, "never"), (&empty, "a")] {
            let g = op(&app, &ip, book, nid, what, &ann).await;
            assert_eq!((g.status, g.json["gone"].as_str()), (404, Some("note")), "{what} {nid}: {:?}", g.json);
        }
        for (book, who) in [(id.as_str(), &bob), ("nowhere", &ann)] {
            let g = op(&app, &ip, book, "a", what, who).await;
            assert!(g.status == 404 && g.json.get("gone").is_none() && g.json["error"].is_string(), "{what}: {:?}", g.json);
        }
    }
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/notes/{id}"), &ann, &[], vec![]).await.status, 200);
    for what in ["bin", "restore", "forget"] {
        let g = op(&app, &ip, &id, "a", what, &ann).await;
        assert!(g.status == 404 && g.json.get("gone").is_none(), "{what}, notebook in the Bin: {:?}", g.json);
    }
    // Its file is missing from its folder: that says nothing about its notes either.
    let d = dir(&app, "ann");
    let ix: Value = serde_json::from_slice(&std::fs::read(d.join("notebooks.json")).unwrap()).unwrap();
    std::fs::remove_file(d.join(ix["notebooks"][&empty]["file"].as_str().unwrap())).unwrap();
    for what in ["bin", "restore", "forget"] {
        let g = op(&app, &ip, &empty, "a", what, &ann).await;
        assert!(g.status == 404 && g.json.get("gone").is_none(), "{what}, no file: {:?}", g.json);
    }
}
