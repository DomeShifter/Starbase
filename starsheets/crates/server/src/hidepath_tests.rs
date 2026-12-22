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
    let g =
        post(&app, &ip, &format!("/api/folders/sharing?path={}", enc("ada/Private/Holiday 2026")), &ada, json!({"people": {"bob": "view"}})).await;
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
    let row =
        |id: &str| list.json["files"].as_array().unwrap().iter().find(|f| f["id"] == json!(id)).cloned().unwrap_or_else(|| panic!("{id} listed"));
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
    let a = super::Aliases {
        pairs: vec![("ada/Private/Holiday 2026".into(), "~f1/Holiday 2026".into()), ("ada/Private".into(), "~f2".into())],
        me: "bob".into(),
        others: vec!["ada".into()],
        files: vec![],
        reach: None,
    };
    assert_eq!(a.to_real("~f1/Holiday 2026/Day1").as_deref(), Some("ada/Private/Holiday 2026/Day1"));
    assert_eq!(a.to_real("~f2").as_deref(), Some("ada/Private"));
    assert_eq!(a.to_real("~f1/Holiday 2026x"), None);
    assert_eq!(a.to_real("bob/Mine"), None);
    let out = a
        .outbound(br#"{"folder":"ada/Private/Holiday 2026/Day1","path":"ada/Private","dir":"ada/Private/Holiday 2026 old/x","owner":"ada"}"#)
        .unwrap();
    let out: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(out, json!({"folder":"~f1/Holiday 2026/Day1","path":"~f2","dir":"~f2/Holiday 2026 old/x","owner":"ada"}));
    let back = a.inbound_json(br#"{"folder":"~f1/Holiday 2026/Day1","name":"~f1 note"}"#).unwrap();
    assert_eq!(String::from_utf8(back).unwrap(), r#"{"folder":"ada/Private/Holiday 2026/Day1","name":"~f1 note"}"#);
    let uri: axum::http::Uri = "/api/zip?folders=%7Ef1%2FHoliday+2026%0A%7Ef2&x=1".parse().unwrap();
    let real = a.inbound_uri(&uri).unwrap();
    let q: Vec<(String, String)> = form_urlencoded::parse(real.query().unwrap().as_bytes()).into_owned().collect();
    assert_eq!(q[0].1, "ada/Private/Holiday 2026\nada/Private");
    // Review round 4: only path parameters and path fields are swapped back; a stand-in typed
    // as a name, a search, a comment or any other text stays exactly as typed.
    let uri: axum::http::Uri = "/api/files/x/rename?name=%7Ef1%2FHoliday+2026&q=%7Ef2&expect=%7Ef2%2FB".parse().unwrap();
    let real = a.inbound_uri(&uri).unwrap();
    let q: Vec<(String, String)> = form_urlencoded::parse(real.query().unwrap().as_bytes()).into_owned().collect();
    assert_eq!(q, vec![("name".into(), "~f1/Holiday 2026".into()), ("q".into(), "~f2".into()), ("expect".into(), "ada/Private/B".into())]);
    assert!(a.inbound_uri(&"/api/files/x/rename?name=%7Ef1%2FHoliday+2026".parse().unwrap()).is_none(), "a name alone is never swapped");
    assert!(a.inbound_uri(&"/api/files/x/versions/%7Ef2/restore".parse().unwrap()).is_none(), "address pieces are ids and names");
    let body = br#"{"text":"~f1/Holiday 2026","comment":"~f2","name":"~f1/Holiday 2026/x","items":[{"original":"~f2/A","bin":"~f2"}]}"#;
    let back: Value = serde_json::from_slice(&a.inbound_json(body).unwrap()).unwrap();
    assert_eq!(
        back,
        json!({"text":"~f1/Holiday 2026","comment":"~f2","name":"~f1/Holiday 2026/x","items":[{"original":"ada/Private/A","bin":"~f2"}]})
    );
    assert!(a.inbound_json(br#"{"text":"~f1/Holiday 2026"}"#).is_none(), "free text alone: the body is passed on as it came");
    // A delete's answer and the Bin job's results: `original` is a path field.
    let out: Value =
        serde_json::from_slice(&a.outbound(br#"{"bin":"B.csv","original":"ada/Private/Holiday 2026/B.csv","space":"ada"}"#).unwrap()).unwrap();
    assert_eq!(out["original"], json!("~f1/Holiday 2026/B.csv"));
    // A transfer's `message` is the server's own words.
    let out: Value = serde_json::from_slice(&a.outbound(br#"{"message":"ada/Private/Holiday 2026/x: disk full"}"#).unwrap()).unwrap();
    assert_eq!(out["message"], json!("~f1/Holiday 2026/x: disk full"));
    // Low 5: only a whole path is swapped in prose.
    assert_eq!(a.outbound_text("xada/Private and xada/Private2"), None);
    // Round 5 (allow-list): a whole path is swapped; a near miss in ada's space is not shown.
    assert_eq!(a.outbound_text("ada/Private2: locked").as_deref(), Some("a folder outside the share: locked"));
}

/// Card 252 review round 5: an ALLOW-LIST. A share at the top of ada's space has no folder
/// above it to hide, so a deny-list hid nothing: every path in ada's space that no stand-in
/// covers is blanked as a field, dropped as a key and worded in the server's text; bob's own
/// paths, bare account names and things that aren't anyone's path stay as they are.
#[test]
fn only_reachable_paths_are_shown_for_a_share_at_the_top_of_a_space() {
    let a = super::Aliases {
        pairs: vec![("ada/Holiday".into(), "~f1/Holiday".into())],
        me: "bob".into(),
        others: vec!["ada".into(), "carol".into()],
        files: vec!["ada/Loose.csv".into()],
        reach: None,
    };
    let body = json!({
        "moving": {"ada/Holiday/V": "ada/Taxes/Archive", "ada/Holiday/W": "ada/Holiday/X", "ada/Holiday/Y": "ada/Holiday"},
        "folders": ["ada/Taxes", "carol/Notes", "bob/Mine", "ada", "image/png", "ada/Loose.csv"],
        "roles": {"ada/Taxes": "edit", "ada/Holiday/Day": "view", "bob/Mine": "owner"},
        "to": "ada/Taxes",
        "error": "Couldn't move ada/Holiday/V to ada/Taxes/Archive: disk full",
        "message": "Moved to ada/Taxes. Done",
    });
    let out: Value = serde_json::from_slice(&a.outbound(&serde_json::to_vec(&body).unwrap()).unwrap()).unwrap();
    assert_eq!(out["moving"], json!({"~f1/Holiday/V": "", "~f1/Holiday/W": "~f1/Holiday/X", "~f1/Holiday/Y": "~f1/Holiday"}));
    assert_eq!(out["folders"], json!(["", "", "bob/Mine", "ada", "image/png", "ada/Loose.csv"]));
    assert_eq!(out["roles"], json!({"~f1/Holiday/Day": "view", "bob/Mine": "owner"}));
    assert_eq!(out["to"], json!(""));
    assert_eq!(out["error"], json!("Couldn't move ~f1/Holiday/V to a folder outside the share: disk full"));
    assert_eq!(out["message"], json!("Moved to a folder outside the share. Done"));
    assert_eq!(a.shown_path("ada/Taxes").as_deref(), Some(""));
    assert_eq!(a.shown_path("ada/Holiday/Day").as_deref(), Some("~f1/Holiday/Day"));
    assert_eq!(a.shown_path("bob/Mine"), None);
    // A body naming only ada's other folders is still read (the cheap test looks for "ada/").
    let out: Value = serde_json::from_slice(&a.outbound(br#"{"path":"ada/Taxes/x"}"#).unwrap()).unwrap();
    assert_eq!(out["path"], json!(""));
    assert_eq!(a.outbound_text("ada/Taxes/Archive").as_deref(), Some("a folder outside the share"));
    assert_eq!(a.outbound_text("'ada/Holiday/x' and 'ada/Taxes'").as_deref(), Some("'~f1/Holiday/x' and 'a folder outside the share'"));
}

/// Card 252: a "Can edit" recipient works in the shared folder only through the stand-ins they
/// were shown (upload, new folder, rename, move inside the share, zip); every write lands at the
/// real place in ada's folder, and no answer names it. Live rooms word "moved" for each person.
/// A folder reached only by its link is hidden the same way; ada's own answers keep real paths.
#[tokio::test]
async fn an_editor_works_in_a_shared_folder_through_its_stand_in() {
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
    for (at, name) in [("ada", "Private"), ("ada/Private", "Holiday 2026"), ("ada/Private/Holiday 2026", "Day1"), ("ada/Private", "Linked")] {
        let r = send(&app, &ip, "POST", &format!("/api/folders?path={}&name={}", enc(at), enc(name)), &ada, &[], vec![]).await;
        assert!(r.status < 300, "folder {name}: {}", r.json);
    }
    let g =
        post(&app, &ip, &format!("/api/folders/sharing?path={}", enc("ada/Private/Holiday 2026")), &ada, json!({"people": {"bob": "edit"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let list = send(&app, &ip, "GET", "/api/files", &bob, &[], vec![]).await;
    let root = list.json["shared"]["folders"][0].as_str().unwrap_or_else(|| panic!("no shared folder: {}", list.json)).to_string();
    assert!(root.starts_with('~') && root.ends_with("/Holiday 2026"), "{root}");
    // The shared folder's own name is the last piece (what the breadcrumb shows).
    assert_eq!(root.rsplit('/').next(), Some("Holiday 2026"));

    let ok = |r: &Got, what: &str| {
        assert!(r.status < 300, "{what}: {} {}", r.status, r.json);
        no_leak(r, what);
    };
    let day = format!("{root}/Day1");
    let up = send(&app, &ip, "POST", &format!("/api/files?name=Up.csv&as_is=1&folder={}", enc(&day)), &bob, &[], b"x,y\n".to_vec()).await;
    ok(&up, "upload into the share");
    let id = up.json["id"].as_str().unwrap().to_string();
    ok(&send(&app, &ip, "POST", &format!("/api/folders?path={}&name=Made", enc(&root)), &bob, &[], vec![]).await, "new folder");
    ok(&send(&app, &ip, "POST", &format!("/api/files/{id}/rename?name=Renamed.csv"), &bob, &[], vec![]).await, "rename file");
    let made = format!("{root}/Made");
    ok(&send(&app, &ip, "POST", &format!("/api/files/{id}/move?folder={}", enc(&made)), &bob, &[], vec![]).await, "move file inside the share");
    ok(&send(&app, &ip, "POST", &format!("/api/folders/rename?path={}&name=Made2", enc(&made)), &bob, &[], vec![]).await, "rename folder");
    let made2 = format!("{root}/Made2");
    ok(&send(&app, &ip, "POST", &format!("/api/folders/move?path={}&to={}", enc(&made2), enc(&day)), &bob, &[], vec![]).await, "move folder");
    let opened = send(&app, &ip, "GET", &format!("/api/files/{id}"), &bob, &[], vec![]).await;
    ok(&opened, "open the file");
    assert_eq!(opened.bytes, b"x,y\n");
    let x = opened.headers.get("x-folder").map(|v| v.to_str().unwrap().to_string()).unwrap_or_default();
    assert_eq!(x, serde_json::to_string(&format!("{day}/Made2")).unwrap(), "X-Folder is the stand-in");
    let zip = send(&app, &ip, "GET", &format!("/api/zip?folders={}", enc(&day)), &bob, &[], vec![]).await;
    ok(&zip, "zip of a subfolder");
    assert!(zip.bytes.windows(11).any(|w| w == b"Renamed.csv"), "the zip holds the moved file");
    let list = send(&app, &ip, "GET", "/api/files", &bob, &[], vec![]).await;
    ok(&list, "list after the changes");
    let row = list.json["files"].as_array().unwrap().iter().find(|f| f["id"] == json!(id)).cloned().unwrap();
    assert_eq!(row["folder"], json!(format!("{day}/Made2")), "{row}");

    // ada: every write landed at the real place, and she is shown real paths (unchanged).
    let mine = send(&app, &ip, "GET", "/api/files", &ada, &[], vec![]).await;
    let row = mine.json["files"].as_array().unwrap().iter().find(|f| f["id"] == json!(id)).cloned().unwrap();
    assert_eq!(row["folder"], json!("ada/Private/Holiday 2026/Day1/Made2"), "{row}");
    assert_eq!(row["name"], json!("Renamed.csv"), "{row}");
    assert!(!mine.bytes.windows(1).any(|w| w == b"~"), "ada's own list has no stand-ins");

    // Live rooms: "moved" names the stand-in for bob, the real folder for ada, nothing for a
    // folder outside what bob can reach.
    let users = crate::auth::users(&app.store);
    let user = |n: &str| users.iter().find(|u| u.username == n).cloned().unwrap();
    let real = "ada/Private/Holiday 2026/Day1/Made2";
    assert_eq!(crate::hidepath::shown_folder(&app.store, Some(&user("bob")), real), format!("{day}/Made2"));
    assert_eq!(crate::hidepath::shown_folder(&app.store, Some(&user("ada")), real), real);
    assert_eq!(crate::hidepath::shown_folder(&app.store, Some(&user("bob")), "ada/Private"), "");
    let t = crate::hidepath::shown_text(&app.store, Some(&user("bob")), &format!("Couldn't save: {real}/Renamed.csv is locked"));
    assert!(!t.contains("Private") && t.contains(&day), "{t}");

    // A folder reached only by its link: hidden the same way.
    let g = post(&app, &ip, &format!("/api/folders/sharing?path={}", enc("ada/Private/Linked")), &ada, json!({"link": "view"})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let r = send(&app, &ip, "POST", &format!("/api/files?name=L.csv&as_is=1&folder={}", enc("ada/Private/Linked")), &ada, &[], b"l\n".to_vec()).await;
    let lid = r.json["id"].as_str().unwrap().to_string();
    let opened = send(&app, &ip, "GET", &format!("/api/files/{lid}"), &bob, &[], vec![]).await;
    assert_eq!(opened.status, 200, "bob opens the linked folder's file");
    no_leak(&opened, "a file in a folder reached by its link");
    let x = opened.headers.get("x-folder").map(|v| v.to_str().unwrap().to_string()).unwrap_or_default();
    assert!(x.contains("~") && x.ends_with("/Linked\""), "{x}");
    let opened = send(&app, &ip, "GET", &format!("/api/files/{lid}"), &ada, &[], vec![]).await;
    assert_eq!(opened.headers.get("x-folder").unwrap().to_str().unwrap(), "\"ada/Private/Linked\"");
}

/// Card 252 review (A): answers are changed only in path FIELDS (whole value or leading path),
/// map keys that are paths, and the server's own error text; people's own text (comments,
/// search snippets, names) is never rewritten, so it can't be saved back changed. Prose swaps
/// work whatever follows the path ('.', ' ', ':', "'").
#[test]
fn only_path_fields_are_swapped_and_prose_swaps_at_any_boundary() {
    let a = super::Aliases {
        pairs: vec![("ada/Private/Holiday 2026".into(), "~f1/Holiday 2026".into()), ("ada/Private".into(), "~f2".into())],
        me: "bob".into(),
        others: vec!["ada".into()],
        files: vec![],
        reach: None,
    };
    let body = json!({
        "files": [{"id": "x", "folder": "ada/Private/Holiday 2026/Day1", "name": "ada/Private/Holiday 2026 plan.csv"}],
        "folders": ["ada/Private/Holiday 2026", "bob/Mine", {"path": "ada/Private/Holiday 2026/Day1"}],
        "shared": {"folders": ["ada/Private/Holiday 2026"], "roles": {"ada/Private/Holiday 2026": "view"}},
        "move": {"from": "ada/Private/Holiday 2026/A", "to": "ada/Private/Holiday 2026/B", "into": "ada/Private/Holiday 2026", "parent": "ada/Private"},
        "comments": [{"text": "see ada/Private/Holiday 2026/Day1 and ada/Private/Holiday 2026."}],
        "hits": [{"snippet": "…ada/Private/Holiday 2026…", "folder": "ada/Private/Holiday 2026"}],
        "error": "Couldn't move it to ada/Private/Holiday 2026. Try again",
    });
    let out: Value = serde_json::from_slice(&a.outbound(&serde_json::to_vec(&body).unwrap()).unwrap()).unwrap();
    assert_eq!(out["files"][0]["folder"], json!("~f1/Holiday 2026/Day1"));
    assert_eq!(out["files"][0]["name"], body["files"][0]["name"], "a name is the person's own text");
    assert_eq!(out["folders"], json!(["~f1/Holiday 2026", "bob/Mine", {"path": "~f1/Holiday 2026/Day1"}]));
    assert_eq!(out["shared"], json!({"folders": ["~f1/Holiday 2026"], "roles": {"~f1/Holiday 2026": "view"}}));
    assert_eq!(out["move"], json!({"from": "~f1/Holiday 2026/A", "to": "~f1/Holiday 2026/B", "into": "~f1/Holiday 2026", "parent": "~f2"}));
    assert_eq!(out["comments"], body["comments"], "comments are never rewritten");
    assert_eq!(out["hits"][0]["snippet"], body["hits"][0]["snippet"], "search snippets are never rewritten");
    assert_eq!(out["error"], json!("Couldn't move it to ~f1/Holiday 2026. Try again"));
    // Nothing to swap: no new body at all.
    assert!(a.outbound(br#"{"folder":"bob/Mine","text":"hello"}"#).is_none());
    assert!(a.outbound(b"not json ada/Private").is_none(), "a body that is not JSON is left alone");
    for (tail, want) in
        [(".", "~f1/Holiday 2026."), (" is full", "~f1/Holiday 2026 is full"), (": locked", "~f1/Holiday 2026: locked"), ("'", "~f1/Holiday 2026'")]
    {
        assert_eq!(a.outbound_text(&format!("ada/Private/Holiday 2026{tail}")).as_deref(), Some(want), "prose followed by {tail:?}");
    }
    assert_eq!(a.outbound_text("'ada/Private'").as_deref(), Some("'~f2'"));
    assert_eq!(a.outbound_text("nothing here"), None);
}

/// Card 252 review (C): a "moved" entry in a file's activity whose folder bob can't see (ada
/// moved it to ada/Private/Archive and back) shows "a folder you can't see", never the path;
/// the move back into the share shows the stand-in; ada still sees her real folders.
/// (B) An answer is never sent unhidden: a request whose body can't be read gets an error.
#[tokio::test]
async fn activity_hides_folders_the_viewer_cant_see_and_the_layer_fails_closed() {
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
    for (at, name) in [("ada", "Private"), ("ada/Private", "Holiday 2026"), ("ada/Private", "Archive")] {
        let r = send(&app, &ip, "POST", &format!("/api/folders?path={}&name={}", enc(at), enc(name)), &ada, &[], vec![]).await;
        assert!(r.status < 300, "folder {name}: {}", r.json);
    }
    let share = "ada/Private/Holiday 2026";
    let r = send(&app, &ip, "POST", &format!("/api/files?name=Beach.csv&as_is=1&folder={}", enc(share)), &ada, &[], b"a\n".to_vec()).await;
    let id = r.json["id"].as_str().unwrap_or_else(|| panic!("upload: {}", r.json)).to_string();
    let g = post(&app, &ip, &format!("/api/folders/sharing?path={}", enc(share)), &ada, json!({"people": {"bob": "view"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    for to in ["ada/Private/Archive", share] {
        let r = send(&app, &ip, "POST", &format!("/api/files/{id}/move?folder={}", enc(to)), &ada, &[], vec![]).await;
        assert!(r.status < 300, "move to {to}: {} {}", r.status, r.json);
    }
    let seen = send(&app, &ip, "GET", &format!("/api/files/{id}/activity"), &bob, &[], vec![]).await;
    assert_eq!(seen.status, 200, "{}", seen.json);
    no_leak(&seen, "bob's activity");
    let details: Vec<String> = seen.json["activity"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == json!("moved"))
        .map(|e| e["detail"].as_str().unwrap_or("").to_string())
        .collect();
    assert!(details.iter().any(|d| d == "a folder you can't see"), "{details:?}");
    assert!(details.iter().any(|d| d.starts_with('~') && d.ends_with("/Holiday 2026")), "{details:?}");
    let mine = send(&app, &ip, "GET", &format!("/api/files/{id}/activity"), &ada, &[], vec![]).await;
    assert!(String::from_utf8_lossy(&mine.bytes).contains("ada/Private/Archive"), "ada sees her own folders: {}", mine.json);

    // (B) A body that can't be read (longer than it says, past the limit): an error answer,
    // never bob's list with ada's real paths in it.
    let big = vec![b' '; 5 << 20];
    let r = send(&app, &ip, "GET", "/api/files", &bob, &[("content-type", "application/json"), ("content-length", "10")], big).await;
    assert!(r.status >= 400, "unreadable body: {} {}", r.status, String::from_utf8_lossy(&r.bytes[..r.bytes.len().min(300)]));
    no_leak(&r, "an unreadable request");
}

/// Card 252 review round 4, through the real router: bob ("Can edit") bins a file, a folder and
/// a batch in ada's shared folder and no answer (or the Bin job's status) names her folders; a
/// name typed as the stand-in is stored as typed, never as ada's real path.
#[tokio::test]
async fn an_editor_bins_and_names_things_without_learning_the_owners_path() {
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
    let g =
        post(&app, &ip, &format!("/api/folders/sharing?path={}", enc("ada/Private/Holiday 2026")), &ada, json!({"people": {"bob": "edit"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let list = send(&app, &ip, "GET", "/api/files", &bob, &[], vec![]).await;
    let root = list.json["shared"]["folders"][0].as_str().unwrap_or_else(|| panic!("no shared folder: {}", list.json)).to_string();
    assert!(root.starts_with('~'), "{root}");
    let ok = |r: &Got, what: &str| {
        assert!(r.status < 300, "{what}: {} {}", r.status, r.json);
        no_leak(r, what);
    };
    let mut ids = Vec::new();
    for n in ["Beach.csv", "B2.csv", "B3.csv", "Named.csv"] {
        let up = send(&app, &ip, "POST", &format!("/api/files?name={n}&as_is=1&folder={}", enc(&root)), &bob, &[], b"x\n".to_vec()).await;
        ok(&up, "upload");
        ids.push(up.json["id"].as_str().unwrap().to_string());
    }

    // One file.
    let del = send(&app, &ip, "DELETE", &format!("/api/files/{}", ids[0]), &bob, &[], vec![]).await;
    ok(&del, "bin one file");
    assert_eq!(del.json["original"], json!(format!("{root}/Beach.csv")), "{}", del.json);
    // One folder.
    let del = send(&app, &ip, "DELETE", &format!("/api/folders?path={}", enc(&format!("{root}/Day1"))), &bob, &[], vec![]).await;
    ok(&del, "bin one folder");
    assert_eq!(del.json["original"], json!(format!("{root}/Day1")), "{}", del.json);
    // A batch: the job's status and results.
    let started = post(&app, &ip, "/api/files/batch?refused=%7B%7D", &bob, json!({"op": "bin", "ids": [ids[1], ids[2]]})).await;
    ok(&started, "start a Bin job");
    let job = started.json["job"].as_str().unwrap_or_else(|| panic!("no job: {}", started.json)).to_string();
    let mut status = json!(null);
    for _ in 0..400 {
        let st = send(&app, &ip, "GET", &format!("/api/files/batch/{job}"), &bob, &[], vec![]).await;
        ok(&st, "the Bin job's status");
        status = st.json.clone();
        if status["state"] != json!("running") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(status["state"], json!("done"), "{status}");
    assert!(status.to_string().contains(&format!("{root}/B2.csv")), "the results name the stand-in: {status}");

    // A name typed as the stand-in is the person's own text: kept as typed, never ada's path.
    let r = send(&app, &ip, "POST", &format!("/api/files/{}/rename?name={}", ids[3], enc(&root)), &bob, &[], vec![]).await;
    ok(&r, "rename to the stand-in text");
    let r = send(&app, &ip, "POST", &format!("/api/folders?path={}&name={}", enc(&root), enc(&root)), &bob, &[], vec![]).await;
    no_leak(&r, "new folder named the stand-in text");
    let mine = send(&app, &ip, "GET", "/api/files", &ada, &[], vec![]).await;
    let row = mine.json["files"].as_array().unwrap().iter().find(|f| f["id"] == json!(ids[3])).cloned().unwrap();
    let name = row["name"].as_str().unwrap();
    // The stand-in's own hex may contain the letters "ada" by chance (seen 10 Dec: ~…dd0ada954-…): look for ada's PATH, not the letters.
    assert!(name.starts_with('~') && !name.contains("Private") && !name.contains("ada/"), "the name was stored as typed: {row}");
    let folders = mine.json.to_string();
    assert!(!folders.contains("ada-Private"), "no folder or file is named after ada's real path: {folders}");
    let act = send(&app, &ip, "GET", &format!("/api/files/{}/activity", ids[3]), &ada, &[], vec![]).await;
    assert!(!act.json.to_string().contains("ada-Private"), "the activity keeps the typed name: {}", act.json);
    let act = send(&app, &ip, "GET", &format!("/api/files/{}/activity", ids[3]), &bob, &[], vec![]).await;
    no_leak(&act, "the renamed file's activity");
}

/// Card 252 round 5: ONE sweep over every route a recipient uses on a share, instead of one
/// test per field found leaking. The owners keep their shares under a folder named
/// `ZZPRIVATEPARENT` (and a linked folder under one); no answer bob gets (body or header) may
/// carry that name, whatever the route, including a big move to a folder outside the share.
#[tokio::test]
async fn sweep_no_route_bob_uses_shows_the_owners_private_parent() {
    use crate::store::job_test::{move_as_job, pause_next, resume_job, wait_job};
    const SECRET: &str = "ZZPRIVATEPARENT";
    // Round 5 (allow-list): a folder BESIDE the secret one, and a destination outside a share
    // made at the top of ada's space. Neither is above any share, so only an allow-list hides them.
    const SIBLING: &str = "ZZSIBLINGMARK";
    const TOPDEST: &str = "ZZTOPDEST";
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
    let share = "ada/ZZPRIVATEPARENT/Holiday 2026";
    let top = "ada/Top Share";
    for (at, name) in [
        ("ada", SECRET),
        ("ada", SIBLING),
        ("ada", TOPDEST),
        ("ada", "Top Share"),
        ("ada/ZZPRIVATEPARENT", "Holiday 2026"),
        ("ada/ZZPRIVATEPARENT", "Archive"),
        (share, "Day1"),
        (share, "Videos"),
        (share, "Videos2"),
        (share, "Videos3"),
        (top, "T"),
    ] {
        let r = send(&app, &ip, "POST", &format!("/api/folders?path={}&name={}", enc(at), enc(name)), &ada, &[], vec![]).await;
        assert!(r.status < 300, "folder {name}: {}", r.json);
    }
    for (folder, name) in [
        (share.to_string(), "Beach.csv"),
        (format!("{share}/Videos"), "V1.csv"),
        (format!("{share}/Videos"), "V2.csv"),
        (format!("{share}/Videos2"), "W1.csv"),
        (format!("{share}/Videos3"), "X1.csv"),
        (format!("{top}/T"), "T1.csv"),
    ] {
        let r = send(&app, &ip, "POST", &format!("/api/files?name={name}&as_is=1&folder={}", enc(&folder)), &ada, &[], b"a,b\n".to_vec()).await;
        assert!(r.status < 300, "upload {name}: {}", r.json);
    }
    for s in [share, top] {
        let g = post(&app, &ip, &format!("/api/folders/sharing?path={}", enc(s)), &ada, json!({"people": {"bob": "edit"}})).await;
        assert_eq!(g.status, 200, "{}", g.json);
    }
    // A linked folder (card 246, listed lazily) of the server's owner, with a folder in it shared.
    let linked = "boss/starbase-mounts/ZZPRIVATEPARENT";
    let photos = format!("{linked}/Photos");
    std::fs::create_dir_all(app.store.full(&photos)).unwrap();
    std::fs::write(app.store.full(&format!("{photos}/Pic.txt")), b"pic").unwrap();
    let me = crate::auth::users(&app.store).into_iter().find(|u| u.username == "boss").unwrap();
    let key = crate::mounts::account_key(&app.store, &me).unwrap();
    app.store.save_json(&app.store.meta().join("mounts.json"), &json!({ key: { "zz": linked } })).unwrap();
    crate::mounts::fake_mount(&app.store, linked);
    let _ = send(&app, &ip, "GET", &format!("/api/files?folder={}", enc(linked)), &boss, &[], vec![]).await;
    let g = post(&app, &ip, &format!("/api/folders/sharing?path={}", enc(&photos)), &boss, json!({"people": {"bob": "edit"}})).await;
    assert_eq!(g.status, 200, "share inside the linked folder: {}", g.json);

    let mut seen = 0;
    let mut hit = async |method: &str, url: &str, body: Vec<u8>| -> Got {
        let r = send(&app, &ip, method, url, &bob, &[], body).await;
        let mut all = String::from_utf8_lossy(&r.bytes).to_string();
        for (k, v) in &r.headers {
            all.push_str(&format!("\n{k}: {}", String::from_utf8_lossy(v.as_bytes())));
        }
        for mark in [SECRET, SIBLING, TOPDEST, "\"ada/", "ada%2F"] {
            assert!(!all.contains(mark), "{method} {url} ({}) shows {mark}: {}", r.status, &all[..all.len().min(800)]);
        }
        seen += 1;
        r
    };
    let list = hit("GET", "/api/files", vec![]).await;
    let roots: Vec<String> = list.json["shared"]["folders"].as_array().unwrap().iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
    let root = roots.iter().find(|r| r.ends_with("/Holiday 2026")).unwrap_or_else(|| panic!("{}", list.json)).clone();
    let pics = roots.iter().find(|r| r.ends_with("/Photos")).unwrap_or_else(|| panic!("{}", list.json)).clone();
    let top_root = roots.iter().find(|r| r.ends_with("/Top Share")).unwrap_or_else(|| panic!("{}", list.json)).clone();

    // Big moves by ada out of a share while bob lists: into a folder inside the secret one,
    // into the secret folder itself, into a SIBLING folder (not above the share), and out of a
    // share at the top of her space. Bob sees each move, never where it goes.
    // The store takes its query raw (not percent-decoded), as transfer_tests.rs passes it.
    for (from, shown, to) in [
        (format!("{share}/Videos"), format!("{root}/Videos"), "ada/ZZPRIVATEPARENT/Archive".to_string()),
        (format!("{share}/Videos2"), format!("{root}/Videos2"), "ada/ZZPRIVATEPARENT".to_string()),
        (format!("{share}/Videos3"), format!("{root}/Videos3"), format!("ada/{SIBLING}")),
        (format!("{top}/T"), format!("{top_root}/T"), format!("ada/{TOPDEST}")),
    ] {
        pause_next(&app.store);
        let job = move_as_job(&app.store, &format!("folders/move?path={from}&to={to}"));
        crate::store::job_test::wait_job_copying(&app.store, &job);
        // Started straight on the store, so the HTTP layer's list-cache bump (main.rs,
        // may_change -> listcache::changed) never ran: without it bob's next list is his cached
        // pre-move reply.
        crate::listcache::changed();
        let r = hit("GET", "/api/files", vec![]).await;
        let moving = r.json["moving"].as_object().unwrap_or_else(|| panic!("no moving: {}", r.json));
        assert_eq!(moving.get(&shown), Some(&json!("")), "the move of {shown} shows, its destination doesn't: {}", r.json["moving"]);
        // A folder in someone's own space is never listed with ?folder= (only linked/extra
        // folders are, main.rs "no such folder"): the Drive reads it from the full list above.
        hit("GET", &format!("/api/files?folder={}", enc(&root)), vec![]).await;
        hit("GET", &format!("/api/transfers/{job}"), vec![]).await;
        resume_job(&job);
        wait_job(&app.store, &job);
    }
    // Same as above: the job ended on the store, not through the HTTP layer.
    crate::listcache::changed();
    let r = hit("GET", "/api/files", vec![]).await;
    assert!(r.json["moving"].as_object().is_none_or(|m| m.is_empty()), "every move ended: {}", r.json["moving"]);

    // The linked folder's share, listed lazily: `lazy` is the stand-in bob asked for, and the
    // rows carry it too (the app's take_lazy matches the two).
    let lz = hit("GET", &format!("/api/files?folder={}", enc(&pics)), vec![]).await;
    assert_eq!(lz.json["lazy"], json!(pics), "{}", lz.json);
    assert!(lz.json["files"].as_array().unwrap().iter().any(|f| f["folder"] == json!(pics)), "{}", lz.json);
    hit("GET", &format!("/api/files?folder={}&q=Pic", enc(&pics)), vec![]).await;

    // Every other route bob uses on the share.
    let up = hit("POST", &format!("/api/files?name=Up.csv&as_is=1&folder={}", enc(&root)), b"x,y\n".to_vec()).await;
    let id = up.json["id"].as_str().unwrap_or_else(|| panic!("upload: {}", up.json)).to_string();
    let day = format!("{root}/Day1");
    // Card 340 S2d: a .rtf's first Save in Docs, beside it and into a picked folder: the answer
    // names the folder as bob is shown it.
    let up = hit("POST", &format!("/api/files?name=Up.rtf&as_is=1&folder={}", enc(&root)), b"{\\rtf1 a}".to_vec()).await;
    let rtf = up.json["id"].as_str().unwrap_or_else(|| panic!("upload: {}", up.json)).to_string();
    for (query, at) in [(String::new(), &root), (format!("?folder={}", enc(&day)), &day)] {
        let r = hit("POST", &format!("/api/files/{rtf}/docx{query}"), b"PK\x03\x04 docx".to_vec()).await;
        assert_eq!((r.status, &r.json["folder"]), (201, &json!(at)), "{}", r.json);
    }
    for (m, url) in [
        ("GET", format!("/api/files?folder={}", enc(&day))),
        ("GET", format!("/api/files?folder={}&q=Beach", enc(&root))),
        ("GET", "/api/content-search?q=Beach".to_string()),
        ("GET", format!("/api/find-path?path={}", enc(&format!("{root}/Beach.csv")))),
        ("POST", format!("/api/files/{id}/star")),
        ("GET", format!("/api/files/{id}")),
        ("GET", format!("/api/files/{id}/activity")),
        ("GET", format!("/api/files/{id}/versions")),
        ("GET", format!("/api/files/{id}/sharing")),
        ("POST", format!("/api/files/{id}/rename?name=Up2.csv")),
        ("POST", format!("/api/files/{id}/copy?folder={}", enc(&day))),
        ("POST", format!("/api/files/{id}/move?folder={}", enc(&day))),
        ("GET", format!("/api/zip?folders={}", enc(&root))),
        ("POST", format!("/api/new?kind=sheet&name=Fresh&token=sweep252&folder={}", enc(&root))),
        ("POST", format!("/api/folders?path={}&name=Made", enc(&root))),
        ("POST", format!("/api/folders/rename?path={}&name=Made2", enc(&format!("{root}/Made")))),
        ("POST", format!("/api/folders/copy?path={}&to={}", enc(&format!("{root}/Made2")), enc(&day))),
        ("POST", format!("/api/folders/move?path={}&to={}", enc(&format!("{root}/Made2")), enc(&day))),
        ("GET", format!("/api/folders/sharing?path={}", enc(&root))),
        ("GET", format!("/api/photos?folder={}", enc(&root))),
        // Photos' Shared with me page (card 316 slice 3).
        ("GET", "/api/photos/shared".to_string()),
        ("GET", "/api/files".to_string()),
    ] {
        hit(m, &url, vec![]).await;
    }
    let mv =
        hit("POST", "/api/files/batch?refused=%7B%7D", serde_json::to_vec(&json!({"op": "move", "items": [{"id": id, "folder": root}]})).unwrap())
            .await;
    let started = hit("POST", "/api/files/batch?refused=%7B%7D", serde_json::to_vec(&json!({"op": "bin", "ids": [id]})).unwrap()).await;
    for job in [&mv, &started].iter().filter_map(|r| r.json["job"].as_str().map(str::to_string)).collect::<Vec<_>>() {
        for _ in 0..400 {
            let st = hit("GET", &format!("/api/files/batch/{job}"), vec![]).await;
            if st.json["state"] != json!("running") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }
    let del = hit("DELETE", &format!("/api/folders?path={}", enc(&day)), vec![]).await;
    for url in ["/api/bin".to_string(), "/api/bin?space=ada".to_string()] {
        hit("GET", &url, vec![]).await;
    }
    if let (Some(bin), Some(original)) = (del.json["bin"].as_str(), del.json["original"].as_str()) {
        hit("POST", &format!("/api/bin/restore?name={}&expect={}&exact=1", enc(bin), enc(original)), vec![]).await;
    }
    hit("GET", "/api/files", vec![]).await;
    // Every unconditional call above (48: lists, 4 moves x 3, the list after them, lazy, upload,
    // the .rtf and its two first saves, the 22-route table, two batches, delete, two bins, the last list); batch polls and the
    // restore come on top.
    assert!(seen >= 48, "the sweep asked {seen} routes");
}
