//! Tests: somebody else's picture in my Photos library. Since card 548 (James, 24 Dec: "Just show my
//! photos.") the server's owner no longer has every account's pictures there; the one way left is a
//! server folder that lies in another account's space (`ben/starbase-mounts/T`) and is given to me.

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use serde_json::json;

use super::http::send;
use super::service;
use crate::Shared;

/// The server's owner.
fn boss(app: &Shared) -> String {
    crate::auth::users(&app.store).into_iter().find(|u| u.owner).expect("an owner").username
}

/// The pictures of `paths` that lie in a server folder: each such folder is given to the account it
/// lies in and to `viewer` (both "change"), and Photos reads it. The files are there already.
pub(super) async fn hand_out(app: &Shared, viewer: Option<&str>, paths: &[String]) {
    let inside: Vec<String> = paths.iter().filter(|p| crate::mounts::private_path(p)).cloned().collect();
    let dirs: BTreeSet<String> = inside.iter().map(|p| p.split('/').take(3).collect::<Vec<_>>().join("/")).collect();
    if dirs.is_empty() {
        return;
    }
    {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        app.store.give_extra_ids(&inside).unwrap();
    }
    let svc = service(&app.store).unwrap();
    for dir in &dirs {
        let home = crate::store::space_of(dir);
        crate::mounts::fake_mount(&app.store, dir);
        // Given first: a picture that is in nobody's Photos is not read.
        give(app, dir, home, "change").await;
        if let Some(v) = viewer.filter(|v| *v != home) {
            give(app, dir, v, "change").await;
        }
        svc.enable(dir, home).unwrap();
        let t = svc.request_scan(dir, true, true);
        assert!(svc.wait_scan(t, Duration::from_secs(60)), "scan of {dir}");
    }
    super::testkit::settle_async(&svc).await;
}

/// Copies the pictures `from` (and their details files) into the server folder `dir`, given only to
/// the account it lies in, and waits until Photos has read them: path to file id. Reading them
/// again drops the look-alike pairs of these pictures: a test writes its own pairs afterwards.
pub(super) async fn copies_in(app: &Shared, dir: &str, from: &[&str]) -> HashMap<String, String> {
    let paths: Vec<String> = from.iter().map(|p| format!("{dir}/{}", p.rsplit('/').next().unwrap())).collect();
    std::fs::create_dir_all(app.store.full(dir)).unwrap();
    for (from, to) in from.iter().zip(&paths) {
        std::fs::copy(app.store.full(from), app.store.full(to)).unwrap();
        let details = app.store.full(&format!("{from}.xmp"));
        if details.is_file() {
            std::fs::copy(details, app.store.full(&format!("{to}.xmp"))).unwrap();
        }
    }
    hand_out(app, None, &paths).await;
    // The id `hand_out` gave each of them. (`give_id` would write a SECOND id for the same path; which
    // of the two a view uses then differs from one read to the next.)
    let index = app.store.index();
    let ids: HashMap<String, String> = index.iter().filter(|(_, p)| paths.contains(p)).map(|(id, p)| (p.clone(), id.clone())).collect();
    assert_eq!(index.values().filter(|p| paths.contains(p)).count(), paths.len(), "one id for each copy");
    assert_eq!(ids.len(), paths.len(), "every copy has an id");
    ids
}

/// The server's owner gives `dir` to `to` ("view" or "change"), who adds it to their Photos.
pub(super) async fn give(app: &Shared, dir: &str, to: &str, access: &str) {
    let owner = boss(app);
    let r = send(app, "POST", "/api/server-folders", Some(&owner), &[], &json!({"path": dir, "access": access, "to": to}).to_string()).await;
    assert_eq!(r.status, 200, "give {dir} to {to}: {}", r.json);
    let r = send(app, "POST", "/api/library-paths/photos", Some(to), &[], &json!({"path": dir}).to_string()).await;
    // Given a second time: the folder is still in their list.
    assert!(r.status < 300 || r.json["error"] == "This folder is already in Folders.", "{to} adds {dir} to Photos: {} {}", r.status, r.json);
}

/// The server's owner takes `dir` back from `from`.
pub(super) async fn take(app: &Shared, dir: &str, from: &str) {
    let owner = boss(app);
    let r = send(app, "DELETE", "/api/server-folders", Some(&owner), &[], &json!({"path": dir, "from": from}).to_string()).await;
    assert_eq!(r.status, 200, "take {dir} from {from}: {}", r.json);
}
