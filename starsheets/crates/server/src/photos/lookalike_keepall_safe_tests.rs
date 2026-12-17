//! Card 368 S6a (spec M10, D4): Look-alikes "Keep all" has Keep's safety, through the real HTTP
//! route. It runs under the person's Keep lock, only from the newest answer's stamp for the
//! group, and only while every file of the group is still the one the page showed; otherwise
//! 409 "This group changed" (`reload`), no mark written. A Keep all that passes does what it did
//! before (marks only, nothing binned). Every "no mark was written" check reads the marks with
//! the same call that sees them after the Keep all that passes (the positive control).

use super::dups_keep::{KeptBy, kept_by};
use super::http::{Got, send};
use super::lookalike_keep::{self as lk, CHANGED};
use super::lookalike_v3_tests::{app_with, group, meta, pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

const KEEPALL: &str = "/api/photos/lookalikes/keepall";
const KEEP: &str = "/api/photos/duplicates/keep";

/// One group of four look-alikes of ada's (A best, B and D default bins, C a changed copy).
async fn four(what: &str) -> Shared {
    let f = [("ada/T/a.jpg", (80, 60)), ("ada/T/b.jpg", (72, 54)), ("ada/T/c.jpg", (64, 48)), ("ada/T/d.jpg", (56, 42))];
    let (app, th) = app_with(what, &["ada", "ben"], &f).await;
    // Another app rewrites a file in these tests: the index must not catch up on its own.
    super::hold_index_lag(&app.store.root);
    let all = [
        ("ada/T/a.jpg", "ada/T/b.jpg", "saved"),
        ("ada/T/a.jpg", "ada/T/c.jpg", "colours"),
        ("ada/T/a.jpg", "ada/T/d.jpg", "colours"),
        ("ada/T/b.jpg", "ada/T/c.jpg", "colours"),
        ("ada/T/b.jpg", "ada/T/d.jpg", "colours"),
        ("ada/T/c.jpg", "ada/T/d.jpg", "saved"),
    ];
    for p in ["ada/T/a.jpg", "ada/T/b.jpg"] {
        meta(&app, p, Some("2024-05-01T10:00:00"), None, Some("Canon"));
    }
    pairs(&app, &th, &all);
    app
}

fn all_body(g: &Value) -> String {
    json!({"key": g["key"], "stamp": g["stamp"]}).to_string()
}

async fn keep_all(app: &Shared, who: &str, g: &Value) -> Got {
    send(app, "POST", KEEPALL, Some(who), &[], &all_body(g)).await
}

/// ada's Look-alikes "Keep all" marks, all groups (read from the index; an Err fails the test).
fn marks(app: &Shared, user: &str) -> usize {
    service(&app.store).unwrap().with_db(|ix| kept_by(ix, user, KeptBy::Lookalike).expect("marks unreadable")).values().map(|s| s.len()).sum()
}

fn files_n(g: &Value) -> usize {
    let n = g["files_n"].as_u64().unwrap_or(0) as usize;
    assert!(n >= 4, "the group was not found: {g}");
    n
}

fn refused(r: &Got, what: &str) {
    assert_eq!((r.status, r.json["error"].clone(), r.json["reload"].clone()), (409, json!(CHANGED), json!(true)), "{what}: {}", r.json);
}

fn id_of(app: &Shared, path: &str) -> String {
    app.store.synced_index().unwrap().into_iter().find(|(_, p)| p == path).map(|(id, _)| id).expect("no such file")
}

/// The positive control of every "no mark was written" check below: this very page's Keep all
/// passes while nothing has changed, the marks read sees one mark per file, and Undo (`on:
/// false`) takes them out again.
async fn control(app: &Shared, g: &Value) {
    let r = keep_all(app, "ada", g).await;
    assert_eq!((r.status, r.json["binned"].clone()), (200, json!(0)), "{}", r.json);
    assert_eq!(marks(app, "ada"), files_n(g));
    let u = send(app, "POST", KEEPALL, Some("ada"), &[], &json!({"key": g["key"], "on": false}).to_string()).await;
    assert_eq!((u.status, marks(app, "ada")), (200, 0), "{}", u.json);
}

/// Freshness (stamp): tab 1 shows the group; a late date read changes it and tab 2 reloads. Tab
/// 1's Keep all (its stamp is no longer the newest answer's) is refused and marks nothing; tab
/// 2's passes and marks every file.
#[tokio::test]
async fn keep_all_from_a_stale_stamp_after_a_second_tab_reloaded_is_refused() {
    let app = four("lk-ka-stale").await;
    let (old, _) = group(&app, "ada", "a.jpg").await;
    meta(&app, "ada/T/d.jpg", Some("2024-05-01T10:00:00"), None, None);
    let (new, _) = group(&app, "ada", "a.jpg").await;
    assert_ne!(old["stamp"], new["stamp"], "the late read did not change the stamp");
    let r = keep_all(&app, "ada", &old).await;
    refused(&r, "Keep all from the older page");
    assert_eq!(marks(&app, "ada"), 0, "a refused Keep all wrote marks");
    let (shown, _) = group(&app, "ada", "a.jpg").await;
    assert_eq!(shown["stamp"], new["stamp"], "the refused group is not shown again");
    // Positive control: the newest page's Keep all passes, bins nothing, marks every file.
    let r = keep_all(&app, "ada", &new).await;
    assert_eq!((r.status, r.json["binned"].clone()), (200, json!(0)), "{}", r.json);
    assert_eq!(marks(&app, "ada"), files_n(&new));
    assert_eq!(marks(&app, "ben"), 0);
}

/// Freshness (files): another tab's Keep binned a copy after this tab's page was drawn (no
/// reload since, so the stamp is still the newest). Keep all on the page that still shows the
/// binned copy is refused and marks nothing.
#[tokio::test]
async fn keep_all_is_refused_when_a_file_went_since_the_page() {
    let app = four("lk-ka-gone").await;
    let (g, _) = group(&app, "ada", "a.jpg").await;
    control(&app, &g).await;
    let b = id_of(&app, "ada/T/b.jpg");
    let k = send(
        &app,
        "POST",
        KEEP,
        Some("ada"),
        &[],
        &json!({"lookalike": {"key": g["key"], "stamp": g["stamp"]}, "bin": [b], "chosen": []}).to_string(),
    )
    .await;
    assert_eq!(k.status, 200, "the other tab's Keep: {}", k.json);
    assert!(!app.store.full("ada/T/b.jpg").exists(), "the other tab's Keep binned nothing");
    let r = keep_all(&app, "ada", &g).await;
    refused(&r, "Keep all after a copy went to the Bin");
    assert_eq!(marks(&app, "ada"), 0, "a refused Keep all wrote marks");
}

/// Freshness (files): another app rewrote a picture since the page was drawn and the index has
/// not read it yet. Keep all is refused and marks nothing; so is one whose file is gone from the
/// disk altogether.
#[tokio::test]
async fn keep_all_is_refused_when_a_file_changed_since_the_page() {
    let app = four("lk-ka-changed").await;
    let (g, _) = group(&app, "ada", "a.jpg").await;
    control(&app, &g).await;
    // The app's Undo puts the group back with the stamp it had: Keep all again still passes.
    control(&app, &g).await;

    let c = app.store.full("ada/T/c.jpg");
    let mut bytes = std::fs::read(&c).unwrap();
    bytes.extend_from_slice(b"rewritten by another app");
    std::fs::write(&c, bytes).unwrap();
    let r = keep_all(&app, "ada", &g).await;
    refused(&r, "Keep all after a picture was rewritten");
    assert_eq!(marks(&app, "ada"), 0, "a refused Keep all wrote marks");

    std::fs::remove_file(&c).unwrap();
    let r = keep_all(&app, "ada", &g).await;
    refused(&r, "Keep all after a picture was removed");
    assert_eq!(marks(&app, "ada"), 0, "a refused Keep all wrote marks");
}

/// Holds `user`'s Keep lock on its own thread (as a Keep under way does) until `go` is dropped
/// or sent to.
fn hold_keep_lock(app: &Shared, user: &str) -> (std::sync::mpsc::Sender<()>, std::thread::JoinHandle<()>) {
    let owner = lk::owner(&app.store.root, user);
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let (held, is_held) = std::sync::mpsc::channel::<()>();
    let t = std::thread::spawn(move || {
        let lock = lk::keep_lock(&owner);
        let _one = lock.lock().unwrap_or_else(|e| e.into_inner());
        held.send(()).unwrap();
        let _ = wait.recv_timeout(Duration::from_secs(30));
    });
    is_held.recv().unwrap();
    (go, t)
}

fn spawn_keep_all(app: &Shared, who: &'static str, g: &Value) -> tokio::task::JoinHandle<Got> {
    let (app, body) = (app.clone(), all_body(g));
    tokio::spawn(async move { send(&app, "POST", KEEPALL, Some(who), &[], &body).await })
}

/// Lock: while a Keep of the same person is under way (its lock held), Keep all waits: no
/// answer, no mark. The Keep bins a copy meanwhile; once it lets go, Keep all checks the files
/// AFTER it (under the lock) and is refused, so a group is never marked reviewed around a Keep.
/// Another person's Keep all does not wait for ada's lock.
#[tokio::test]
async fn keep_all_and_keep_at_once_never_interleave() {
    let app = four("lk-ka-lock").await;
    let (g, _) = group(&app, "ada", "a.jpg").await;
    control(&app, &g).await;
    let (go, holder) = hold_keep_lock(&app, "ada");
    let waiting = spawn_keep_all(&app, "ada", &g);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!waiting.is_finished(), "Keep all ran while the person's Keep lock was held");
    assert_eq!(marks(&app, "ada"), 0, "Keep all marked the group while the Keep lock was held");
    // ben's requests are not behind ada's lock (his stamp-less Keep all is answered at once).
    let r = keep_all(&app, "ben", &g).await;
    refused(&r, "ben with ada's stamp");
    // What the Keep under way does: a copy leaves the disk.
    std::fs::remove_file(app.store.full("ada/T/b.jpg")).unwrap();
    go.send(()).unwrap();
    holder.join().unwrap();
    let r = waiting.await.unwrap();
    refused(&r, "Keep all that waited for a Keep which binned a copy");
    assert_eq!(marks(&app, "ada"), 0, "a refused Keep all wrote marks");
}

/// Two Keep alls of one group at once (two tabs): both wait for the lock, then exactly one runs
/// and marks the group; the other finds the group already reviewed and is refused.
#[tokio::test]
async fn two_keep_alls_at_once_only_one_runs() {
    let app = four("lk-ka-two").await;
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let (go, holder) = hold_keep_lock(&app, "ada");
    let (one, two) = (spawn_keep_all(&app, "ada", &g), spawn_keep_all(&app, "ada", &g));
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!one.is_finished() && !two.is_finished(), "a Keep all ran while the person's Keep lock was held");
    assert_eq!(marks(&app, "ada"), 0);
    go.send(()).unwrap();
    holder.join().unwrap();
    let (r1, r2) = (one.await.unwrap(), two.await.unwrap());
    let mut codes = [r1.status, r2.status];
    codes.sort_unstable();
    assert_eq!(codes, [200, 409], "{} / {}", r1.json, r2.json);
    refused(if r1.status == 409 { &r1 } else { &r2 }, "the second Keep all");
    assert_eq!(marks(&app, "ada"), files_n(&g), "one mark per file, written once");
    // Undo still shows the group again, and Keep all on it passes again.
    let u = send(&app, "POST", KEEPALL, Some("ada"), &[], &json!({"key": g["key"], "on": false}).to_string()).await;
    assert_eq!((u.status, marks(&app, "ada")), (200, 0), "{}", u.json);
    let r = keep_all(&app, "ada", &g).await;
    assert_eq!(r.status, 200, "{}", r.json);
}
