//! Card 252: ada shares `ada/Private/Holiday 2026` (and one file from `ada/Private`) with bob.
//! Nothing bob can ask for, and nothing a public link shows, names `Private` or starts in ada's
//! own folder; bob still lists, opens and zips it through the stand-in; ada's answers keep the
//! real paths. Through the real router.

use serde_json::{Value, json};

use crate::tests::{Got, cookie_of, owned, post, send};

fn enc(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// The whole answer (body and every header) holds nothing above the shared item.
fn no_leak(r: &Got, what: &str) {
    let mut all = String::from_utf8_lossy(&r.bytes).to_string();
    for (k, v) in &r.headers {
        all.push_str(&format!("\n{k}: {}", String::from_utf8_lossy(v.as_bytes())));
    }
    assert!(!all.contains("Private"), "{what} shows the owner's folder 'Private': {}", &all[..all.len().min(600)]);
    assert!(!all.contains("ada/") && !all.contains("ada%2F"), "{what} shows a path in ada's own folder: {}", &all[..all.len().min(600)]);
}

#[tokio::test]
async fn a_shared_folder_or_file_never_shows_the_owners_folders_above_it() {
    let (app, ip, boss) = owned().await;
    for u in ["ada", "bob"] {
        let r = post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": u, "password": format!("{u}password1")})).await;
        assert_eq!(r.status, 200, "{}", r.json);
    }
    let login = |u: &'static str| {
        let (app, ip) = (app.clone(), ip.clone());
        async move { cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": u, "password": format!("{u}password1")})).await) }
    };
    let (ada, bob) = (login("ada").await, login("bob").await);
    for (at, name) in [("ada", "Private"), ("ada/Private", "Holiday 2026"), ("ada/Private/Holiday 2026", "Day1")] {
        let r = send(&app, &ip, "POST", &format!("/api/folders?path={}&name={}", enc(at), enc(name)), &ada, &[], vec![]).await;
        assert!(r.status < 300, "folder {name}: {}", r.json);
    }
    let upload = |folder: &'static str, name: &'static str| {
        let (app, ip, ada) = (app.clone(), ip.clone(), ada.clone());
        async move {
            let r = send(&app, &ip, "POST", &format!("/api/files?name={name}&as_is=1&folder={}", enc(folder)), &ada, &[], b"a,b\n".to_vec()).await;
            r.json["id"].as_str().unwrap_or_else(|| panic!("upload {name}: {}", r.json)).to_string()
        }
    };
    let beach = upload("ada/Private/Holiday 2026", "Beach.csv").await;
    let day = upload("ada/Private/Holiday 2026/Day1", "Day.csv").await;
    let notes = upload("ada/Private", "Notes.csv").await;
    let g = post(&app, &ip, &format!("/api/folders/sharing?path={}", enc("ada/Private/Holiday 2026")), &ada, json!({"people": {"bob": "view"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let g = post(&app, &ip, &format!("/api/files/{notes}/sharing"), &ada, json!({"people": {"bob": "view"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let g = post(&app, &ip, &format!("/api/files/{beach}/sharing"), &ada, json!({"public": {"on": true, "expires": "2999-01-01"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let token = g.json["public"]["token"].as_str().unwrap().to_string();

    // bob's full list: the shared folder and file are there, under stand-ins.
    let list = send(&app, &ip, "GET", "/api/files", &bob, &[], vec![]).await;
    assert_eq!(list.status, 200);
    no_leak(&list, "Shared with me list");
    let root = list.json["shared"]["folders"][0].as_str().unwrap_or_else(|| panic!("no shared folder: {}", list.json)).to_string();
    assert!(root.starts_with('~') && root.ends_with("/Holiday 2026"), "shared folder shown as {root}");
    assert_eq!(list.json["shared"]["roles"][&root], json!("view"), "{}", list.json["shared"]);
    let ids: Vec<&str> = list.json["files"].as_array().unwrap().iter().filter_map(|f| f["id"].as_str()).collect();
    assert!(ids.contains(&notes.as_str()), "the shared file is listed: {ids:?}");

    // Every row inside the shared folder sits under the stand-in (bob reads shared folders
    // from the full list; `?folder=` is for extra folders, as before).
    let row = |id: &str| list.json["files"].as_array().unwrap().iter().find(|f| f["id"] == json!(id)).cloned().unwrap_or_else(|| panic!("{id} listed"));
    assert_eq!(row(&beach)["folder"], json!(root));
    assert_eq!(row(&day)["folder"], json!(format!("{root}/Day1")));
    assert!(list.json["folders"].as_array().unwrap().iter().any(|f| *f == json!(format!("{root}/Day1"))), "{}", list.json["folders"]);
    assert!(row(&notes)["folder"].as_str().is_some_and(|f| f.starts_with('~') && !f.contains('/')), "{}", row(&notes));
    let mut routes: Vec<(String, String)> = Vec::new();
    for id in [&beach, &day, &notes] {
        for tail in ["", "/versions", "/history", "/activity", "/sharing", "/raw"] {
            routes.push((format!("/api/files/{id}{tail}"), format!("file {tail}")));
        }
    }
    routes.push(("/api/content-search?q=Beach".into(), "search".into()));
    routes.push(("/api/files?q=Beach".into(), "search by name".into()));
    routes.push((format!("/api/zip?folders={}", enc(&root)), "zip of the shared folder".into()));
    routes.push((format!("/api/zip?files={notes}"), "zip of the shared file".into()));
    for (url, what) in &routes {
        let r = send(&app, &ip, "GET", url, &bob, &[], vec![]).await;
        assert!(r.status < 500, "{what}: {} {}", r.status, r.json);
        no_leak(&r, &format!("{what} ({url})"));
    }
    let opened = send(&app, &ip, "GET", &format!("/api/files/{beach}"), &bob, &[], vec![]).await;
    assert_eq!((opened.status, opened.bytes.as_slice()), (200, b"a,b\n".as_slice()), "bob opens Beach.csv");
    let zip = send(&app, &ip, "GET", &format!("/api/zip?folders={}", enc(&root)), &bob, &[], vec![]).await;
    assert_eq!(zip.status, 200, "zip through the stand-in");
    assert!(zip.bytes.windows(9).any(|w| w == b"Beach.csv"), "the zip holds the shared folder's files");
    // A made-up stand-in opens nothing.
    let r = send(&app, &ip, "GET", &format!("/api/zip?folders={}", enc("~nothing/Holiday 2026")), &bob, &[], vec![]).await;
    assert!(!r.bytes.windows(9).any(|w| w == b"Beach.csv"), "made-up stand-in: {}", r.status);

    // A public link, signed out.
    for tail in ["", "/view", "/download"] {
        let r = send(&app, &ip, "GET", &format!("/api/public/{token}{tail}"), "", &[], vec![]).await;
        assert!(r.status < 500, "public{tail}: {}", r.status);
        no_leak(&r, &format!("public link{tail}"));
    }

    // ada's own answers keep the real paths.
    let mine = send(&app, &ip, "GET", "/api/files", &ada, &[], vec![]).await;
    let folders: Vec<&str> = mine.json["folders"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(folders.contains(&"ada/Private/Holiday 2026"), "{folders:?}");
    let f = mine.json["files"].as_array().unwrap().iter().find(|f| f["id"] == json!(beach)).cloned().unwrap();
    assert_eq!(f["folder"], json!("ada/Private/Holiday 2026"));
    let opened = send(&app, &ip, "GET", &format!("/api/files/{beach}"), &ada, &[], vec![]).await;
    assert!(String::from_utf8_lossy(opened.headers["x-folder"].as_bytes()).contains("ada/Private/Holiday 2026"));
}

#[test]
fn stand_ins_go_both_ways_and_leave_other_names_alone() {
    let a = super::Aliases { pairs: vec![("ada/Private/Holiday 2026".into(), "~f1/Holiday 2026".into()), ("ada/Private".into(), "~f2".into())] };
    assert_eq!(a.to_real("~f1/Holiday 2026/Day1").as_deref(), Some("ada/Private/Holiday 2026/Day1"));
    assert_eq!(a.to_real("~f2").as_deref(), Some("ada/Private"));
    assert_eq!(a.to_real("~f1/Holiday 2026x"), None);
    assert_eq!(a.to_real("bob/Mine"), None);
    let out = a.outbound(br#"{"a":"ada/Private/Holiday 2026/Day1","b":"ada/Private","c":"ada/Private/Holiday 2026 old/x","d":"ada"}"#).unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        r#"{"a":"~f1/Holiday 2026/Day1","b":"~f2","c":"~f2/Holiday 2026 old/x","d":"ada"}"#
    );
    let back = a.inbound_json(br#"{"folder":"~f1/Holiday 2026/Day1","name":"~f1 note"}"#).unwrap();
    assert_eq!(String::from_utf8(back).unwrap(), r#"{"folder":"ada/Private/Holiday 2026/Day1","name":"~f1 note"}"#);
    let uri: axum::http::Uri = "/api/zip?folders=%7Ef1%2FHoliday+2026%0A%7Ef2&x=1".parse().unwrap();
    let real = a.inbound_uri(&uri).unwrap();
    let q: Vec<(String, String)> = form_urlencoded::parse(real.query().unwrap().as_bytes()).into_owned().collect();
    assert_eq!(q[0].1, "ada/Private/Holiday 2026\nada/Private");
}
