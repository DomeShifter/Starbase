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

#[tokio::test]
async fn the_rows_and_folder_facts_carry_the_roles_and_marks_the_server_decided() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    ok(&send(&app, &ip, "POST", "/api/folders?path=ann&name=Box", &ann, &[], vec![]).await, "make folder");
    let up = send(&app, &ip, "POST", "/api/files?name=Memo.txt&as_is=1&folder=ann%2FBox", &ann, &[], b"m".to_vec()).await;
    ok(&up, "upload");
    let file = up.json["id"].as_str().unwrap().to_string();
    ok(&post(&app, &ip, &format!("/api/files/{file}/sharing"), &ann, json!({"people": {"bob": "comment"}})).await, "share file");
    ok(&post(&app, &ip, "/api/folders/sharing?path=ann%2FBox", &ann, json!({"people": {"bob": "view"}})).await, "share folder");

    // The words on the wire (not only what they read back as): the file's own sharing says "comment".
    let b = send(&app, &ip, "GET", "/api/files", &bob, &[], vec![]).await;
    ok(&b, "bob lists");
    let row = b.json["files"].as_array().unwrap().iter().find(|f| f["id"] == json!(file)).expect("the shared file is listed for bob");
    assert!(["comment", "view"].contains(&row["role"].as_str().unwrap()), "a role word the app reads: {row}");
    assert_eq!(row["owner"], "ann");
    let shown = b.json["shared"]["folders"][0].as_str().expect("the shared folder is listed for bob").to_string();
    let info = &b.json["folder_info"][&shown];
    assert_eq!(info["role"], "view", "the folder facts carry bob's role word: {info}");
    for key in ["colour", "id", "owner", "role", "shared", "sharing", "starred"] {
        assert!(info.get(key).is_some(), "folder fact {key} is always written: {info}");
    }
    assert_eq!(info["colour"], "", "no colour set = the empty word, as before");

    // Ann's own folder: owner, and a reader of her list reads every fact.
    let a = send(&app, &ip, "GET", "/api/files", &ann, &[], vec![]).await;
    let l = read(&a.json, "ann");
    let mine = l.folder_info.get("ann/Box").expect("her folder's facts");
    assert_eq!((mine.role, mine.owner.as_deref(), mine.shared), (Some(Role::Owner), Some("ann"), Some(true)));
}

#[test]
fn no_access_never_reaches_a_reply_as_more_than_a_viewer() {
    use crate::sharing::Role as Access;
    assert_eq!(crate::wire_role(Access::None), Role::Viewer);
    assert_eq!(
        [Access::View, Access::Comment, Access::Edit, Access::Owner].map(crate::wire_role),
        [Role::Viewer, Role::Commenter, Role::Editor, Role::Owner]
    );
}

/// Card 387: the reply as the wire carries it, byte for byte. Only the values the clock and the
/// random ids make (ids, versions, times) are swapped for fixed words; every key, its order, the
/// spacing and every mark (a star, a colour, the folder facts) must be exactly the stored text.
fn steady(got: &Got, swaps: &[(String, &str)]) -> String {
    let mut text = String::from_utf8(got.bytes.clone()).expect("the reply is text");
    for (from, to) in swaps {
        assert!(text.contains(from.as_str()), "positive control: {to} ({from}) is in the reply: {text}");
        text = text.replace(from.as_str(), to);
    }
    text
}

#[tokio::test]
async fn the_route_reply_with_marks_is_byte_equal() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    ok(&send(&app, &ip, "POST", "/api/folders?path=ann&name=Box", &ann, &[], vec![]).await, "make folder");
    let up = send(&app, &ip, "POST", "/api/files?name=Sums.txt&as_is=1", &ann, &[], b"x".to_vec()).await;
    ok(&up, "upload");
    let file = up.json["id"].as_str().unwrap().to_string();
    ok(&post(&app, &ip, &format!("/api/files/{file}/star"), &ann, json!({"on": true})).await, "star the file");
    ok(&post(&app, &ip, "/api/folders/star?path=ann%2FBox", &ann, json!({"on": true})).await, "star the folder");
    ok(&post(&app, &ip, "/api/folders/colour?path=ann%2FBox", &ann, json!({"colour": "#0000ff"})).await, "colour the folder");

    let got = send(&app, &ip, "GET", "/api/files", &ann, &[], vec![]).await;
    ok(&got, "ann lists");
    let row = &got.json["files"][0];
    let folder_id = got.json["folder_info"]["ann/Box"]["id"].as_str().expect("the folder's id").to_string();
    let home_id = got.json["folder_info"]["ann"]["id"].as_str().expect("her home folder's id").to_string();
    let mut swaps = vec![
        (format!("\"id\":\"{home_id}\""), "\"id\":\"HOME\""),
        (format!("\"id\":\"{file}\""), "\"id\":\"FILE\""),
        (format!("\"id\":\"{folder_id}\""), "\"id\":\"FOLDER\""),
        (format!("\"version\":{}", row["version"]), "\"version\":\"V\""),
    ];
    // The file's date and the two folders' own (often the same second).
    let info = &got.json["folder_info"];
    let dates = [&row["modified"], &info["ann"]["modified"], &info["ann/Box"]["modified"]].map(|d| d.as_i64().expect("a date"));
    for d in std::collections::BTreeSet::from(dates) {
        swaps.push((format!("\"modified\":{d}"), "\"modified\":0"));
    }
    let text = steady(&got, &swaps);
    assert_eq!(text, EXPECTED_LISTING, "the whole reply, as stored");
    // The shared reply type still reads these very bytes (the app's side of the same text).
    let l: FilesListing = serde_json::from_slice(&got.bytes).unwrap();
    assert!(l.files[0].starred == Some(true) && l.folder_info["ann/Box"].colour.as_deref() == Some("#0000FF"));
}

/// The stored reply (ids, version and time swapped for fixed words by `steady`).
const EXPECTED_LISTING: &str = r##"{"admin":false,"extra_folders":[],"files":[{"changed_by":"ann","folder":"ann","id":"FILE","modified":0,"name":"Sums.txt","owner":"ann","role":"owner","shared":false,"size":1,"starred":true,"version":"V"}],"folder_info":{"ann":{"colour":"","id":"HOME","modified":0,"owner":"ann","role":"owner","shared":false,"sharing":null,"starred":false},"ann/Box":{"colour":"#0000FF","id":"FOLDER","modified":0,"owner":"ann","role":"owner","shared":false,"sharing":null,"starred":true}},"folders":["ann","ann/Box"],"moving":{},"people":[{"colour":"#C2185B","name":"Boss","username":"boss"},{"colour":"#188038","name":"ann","username":"ann"}],"shared":{"files":[],"folders":[],"roles":{}},"space":"ann"}"##;

/// Card 616: the list gives each folder's own date, to a person only for the folders they are given.
#[tokio::test]
async fn a_folders_own_date_comes_only_with_a_folder_the_person_is_given() {
    use crate::store::file_list_tests::date_folder;
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    ok(&send(&app, &ip, "POST", "/api/folders?path=ann&name=Private", &ann, &[], vec![]).await, "make folder");
    ok(&send(&app, &ip, "POST", "/api/folders?path=ann%2FPrivate&name=Box", &ann, &[], vec![]).await, "make folder in it");
    ok(&post(&app, &ip, "/api/folders/sharing?path=ann%2FPrivate%2FBox", &ann, json!({"people": {"bob": "view"}})).await, "share the inner one");
    let (outer, inner) = (1_600_000_001, 1_600_000_002);
    date_folder(&app.store.full("ann/Private/Box"), inner);
    date_folder(&app.store.full("ann/Private"), outer);
    crate::listcache::changed();

    let a = send(&app, &ip, "GET", "/api/files", &ann, &[], vec![]).await;
    ok(&a, "ann lists");
    assert_eq!(a.json["folder_info"]["ann/Private"]["modified"], outer);
    assert_eq!(a.json["folder_info"]["ann/Private/Box"]["modified"], inner);

    let b = send(&app, &ip, "GET", "/api/files", &bob, &[], vec![]).await;
    ok(&b, "bob lists");
    let text = String::from_utf8(b.bytes.clone()).unwrap();
    assert!(text.contains(&inner.to_string()), "control: the folder he is given has its date: {text}");
    assert!(!text.contains(&outer.to_string()), "the folder above it is not his to know: {text}");
    assert!(!text.contains("folder_dates"), "the server's own list of dates never leaves it: {text}");
}
