//! Card 347 slice 1a: the server's real `GET /api/files` reply (the whole list; a lazy part
//! is the same rows, store.rs `lazy_listing`) reads into the shared reply types (`starbase_api::FilesListing`) the app reads it
//! through, for the owner and for someone a file and a folder are shared with. A field the server
//! renames or drops, or sends as another kind, fails here before it reaches the app.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use serde_json::{Value, json};
use starbase_api::{FilesListing, Role};

use crate::tests::{Got, cookie_of, owned, post, send};

async fn account(app: &crate::Shared, ip: &str, boss: &str, name: &str) -> String {
    let made = post(app, ip, "/api/users", boss, json!({"username": name, "name": name, "password": format!("{name}password1")})).await;
    assert_eq!(made.status, 200, "make {name}: {}", made.json);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": format!("{name}password1")})).await)
}

fn ok(g: &Got, what: &str) {
    assert!(g.status < 300, "{what}: {} {}", g.status, g.json);
}

fn read(v: &Value, who: &str) -> FilesListing {
    serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{who}: the real reply does not read into FilesListing: {e}\n{v}"))
}

#[tokio::test]
async fn the_real_file_list_reads_into_the_shared_reply_types() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    ok(&send(&app, &ip, "POST", "/api/folders?path=ann&name=Box", &ann, &[], vec![]).await, "make folder");
    ok(&send(&app, &ip, "POST", "/api/files?name=In.txt&as_is=1&folder=ann%2FBox", &ann, &[], b"in".to_vec()).await, "upload into folder");
    let top = send(&app, &ip, "POST", "/api/files?name=Sums.txt&as_is=1", &ann, &[], b"x".to_vec()).await;
    ok(&top, "upload");
    let file = top.json["id"].as_str().unwrap().to_string();
    ok(&post(&app, &ip, &format!("/api/files/{file}/sharing"), &ann, json!({"people": {"bob": "view"}})).await, "share file");
    ok(&post(&app, &ip, "/api/folders/sharing?path=ann%2FBox", &ann, json!({"people": {"bob": "edit"}})).await, "share folder");

    // Ann (owner of both): every row reads, with her own role and her sharing of them.
    let a = send(&app, &ip, "GET", "/api/files", &ann, &[], vec![]).await;
    ok(&a, "ann lists");
    let l = read(&a.json, "ann");
    let sums = l.files.iter().find(|f| f.id == file).expect("ann's file is listed (positive control)");
    assert_eq!((sums.name.as_str(), sums.size), ("Sums.txt", 1));
    assert!(!sums.version.is_empty() && sums.modified > 0, "required fields carry values: {sums:?}");
    assert_eq!(sums.role, Some(Role::Owner));
    assert_eq!(sums.owner.as_deref(), Some("ann"));
    assert!(sums.sharing.is_some(), "her sharing of it comes through");
    assert_eq!(l.admin, Some(false), "ann is not the server's owner");
    assert!(l.folders.iter().any(|f| f == "ann/Box"));
    let boxed = l.folder_info.get("ann/Box").expect("the folder's facts");
    assert_eq!(boxed.role, Some(Role::Owner));
    assert!(boxed.id.as_deref().is_some_and(|id| !id.is_empty()));

    // Bob (a viewer of the file, an editor of the folder): the roles he is given read as such.
    let b = send(&app, &ip, "GET", "/api/files", &bob, &[], vec![]).await;
    ok(&b, "bob lists");
    let l = read(&b.json, "bob");
    let seen = l.files.iter().find(|f| f.id == file).expect("the file shared with bob is listed");
    assert_eq!(seen.role, Some(Role::Viewer));
    let inside = l.files.iter().find(|f| f.name == "In.txt").expect("the file in the shared folder");
    assert_eq!(inside.role, Some(Role::Editor));

    // The server's owner (boss): admin.
    let o = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
    ok(&o, "boss lists");
    assert_eq!(read(&o.json, "boss").admin, Some(true));
}
