//! Card 252: ada shares `ada/Private/Holiday 2026` (and one file from `ada/Private`) with bob.
//! Nothing bob can ask for, and nothing a public link shows, names `Private` or starts in ada's
//! own folder; bob still lists, opens and zips it through the stand-in; ada's answers keep the
//! real paths. Through the real router.

use serde_json::{Value, json};

use crate::tests::{Got, cookie_of, owned, post, send};

thread_local! {
    /// Lookups and searches made by hidepath.rs on this thread (its `step`).
    pub(super) static STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn enc(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// Whether `text` holds a path that starts in ada's own folder. A stand-in is made of random letters and
/// digits and may END in "ada" (`~2bdb31658be8aada/Team`), so the letters count only where a
/// name can start: not right after a letter or digit, unless that belongs to a `%2F`-like code.
fn in_adas_folder(text: &str) -> bool {
    ["ada/", "ada%2F"].iter().any(|mark| {
        text.match_indices(mark).any(|(k, _)| {
            let before = &text.as_bytes()[..k];
            let coded = matches!(before, [.., b'%', a, b] if a.is_ascii_hexdigit() && b.is_ascii_hexdigit());
            coded || !before.last().is_some_and(u8::is_ascii_alphanumeric)
        })
    })
}

#[test]
fn a_stand_in_that_ends_in_ada_is_not_adas_folder() {
    for leak in ["ada/Private", r#"{"folder":"ada/Team"}"#, "x-folder: ada%2FTeam", "?path=%22ada%2FTeam", "/srv/ada/Team", "path%2Fada/Team"] {
        assert!(in_adas_folder(leak), "{leak}");
    }
    for fine in [r#"{"folder":"~2bdb31658be8aada/Team/New"}"#, "~2bdb31658be8aada%2FTeam", "ada", r#"{"by":"ada"}"#] {
        assert!(!in_adas_folder(fine), "{fine}");
    }
}

/// The whole answer (body and every header) holds nothing above the shared item.
fn no_leak(r: &Got, what: &str) {
    let mut all = String::from_utf8_lossy(&r.bytes).to_string();
    for (k, v) in &r.headers {
        all.push_str(&format!("\n{k}: {}", String::from_utf8_lossy(v.as_bytes())));
    }
    assert!(!all.contains("Private"), "{what} shows the owner's folder 'Private': {}", &all[..all.len().min(600)]);
    assert!(!in_adas_folder(&all), "{what} shows a path in ada's own folder: {}", &all[..all.len().min(600)]);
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
    let a = super::Aliases::new(
        vec![("ada/Private/Holiday 2026".into(), "~f1/Holiday 2026".into()), ("ada/Private".into(), "~f2".into())],
        "bob".into(),
        vec!["ada".into()],
        vec![],
        None,
    );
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
    let a = super::Aliases::new(
        vec![("ada/Holiday".into(), "~f1/Holiday".into())],
        "bob".into(),
        vec!["ada".into(), "carol".into()],
        vec!["ada/Loose.csv".into()],
        None,
    );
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
    let a = super::Aliases::new(
        vec![("ada/Private/Holiday 2026".into(), "~f1/Holiday 2026".into()), ("ada/Private".into(), "~f2".into())],
        "bob".into(),
        vec!["ada".into()],
        vec![],
        None,
    );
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
    assert!(name.starts_with('~') && !name.contains("Private") && !in_adas_folder(name), "the name was stored as typed: {row}");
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

/// Card 391: the rewrite as it was before (36dc1379), kept word for word as the yardstick: a
/// byte-by-byte search per share and per account, and the whole lists walked for every path.
/// `steps` counts each of those comparisons.
struct Old<'a> {
    pairs: &'a [(String, String)],
    me: &'a str,
    others: Vec<String>,
    files: Vec<String>,
    reach: Option<&'a crate::sharing::Access>,
    steps: std::cell::Cell<usize>,
}

impl<'a> Old<'a> {
    fn of(a: &'a super::Aliases) -> Old<'a> {
        Old {
            pairs: &a.pairs,
            me: &a.me,
            others: a.others.iter().cloned().collect(),
            files: a.files.iter().cloned().collect(),
            reach: a.reach.as_deref(),
            steps: Default::default(),
        }
    }

    fn step(&self) {
        self.steps.set(self.steps.get() + 1);
    }

    fn find(&self, hay: &[u8], needle: &[u8]) -> Option<usize> {
        self.step();
        if needle.is_empty() || hay.len() < needle.len() {
            return None;
        }
        hay.windows(needle.len()).position(|w| w == needle)
    }

    fn to_shown(&self, s: &str) -> Option<String> {
        self.pairs.iter().find_map(|(real, alias)| {
            self.step();
            if s == real {
                Some(alias.clone())
            } else {
                s.strip_prefix(real.as_str()).and_then(|rest| rest.strip_prefix('/')).map(|rest| format!("{alias}/{rest}"))
            }
        })
    }

    fn is_hidden(&self, s: &str) -> bool {
        if s.starts_with('~') || !s.contains('/') {
            return false;
        }
        let space = crate::store::space_of(s);
        let other = |o: &String| {
            self.step();
            o == space
        };
        if space == self.me || !self.others.iter().any(other) {
            return false;
        }
        !self.reachable(s)
    }

    fn reachable(&self, s: &str) -> bool {
        self.to_shown(s).is_some() || self.files.iter().any(|f| f == s) || self.reach.is_some_and(|a| a.folder_listed(s))
    }

    fn outbound_text(&self, s: &str) -> Option<String> {
        if !self.pairs.iter().any(|(real, _)| s.contains(real.as_str())) && !self.others.iter().any(|o| s.contains(&format!("{o}/"))) {
            return None;
        }
        let mut out = String::with_capacity(s.len());
        let mut changed = false;
        let mut i = 0;
        while i < s.len() {
            let word = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
            let starts_word = !s[..i].chars().next_back().is_some_and(word);
            if let Some((real, alias)) = self
                .pairs
                .iter()
                .find(|(real, _)| starts_word && s[i..].starts_with(real.as_str()) && !s[i + real.len()..].chars().next().is_some_and(word))
            {
                out.push_str(alias);
                i += real.len();
                changed = true;
            } else if starts_word && let Some(len) = self.other_path_at(&s[i..]) {
                let p = &s[i..i + len];
                if self.reachable_in_text(p) {
                    out.push_str(p);
                } else {
                    out.push_str(super::OUTSIDE);
                    changed = true;
                }
                i += len;
            } else {
                let c = s[i..].chars().next().unwrap_or('\0');
                out.push(c);
                i += c.len_utf8().max(1);
            }
        }
        changed.then_some(out)
    }

    fn other_path_at(&self, s: &str) -> Option<usize> {
        let space = self.others.iter().find(|o| s.strip_prefix(o.as_str()).is_some_and(|r| r.starts_with('/')))?;
        let mut end = s.len();
        for stop in ["\"", "'", "`", "\n", "\r", ": ", ". ", ", ", "; ", " ("] {
            // Card 407: looked for after the space's own name (it was the whole of `s`, so a name
            // holding one of these showed the rest of the path, or never ended).
            if let Some(k) = s[space.len()..].find(stop) {
                end = end.min(space.len() + k);
            }
        }
        if end == s.len() && s.ends_with('.') {
            end -= 1;
        }
        Some(end)
    }

    fn reachable_in_text(&self, p: &str) -> bool {
        self.reachable(p) || p.match_indices('/').skip(1).any(|(k, _)| self.reachable(&p[..k]))
    }

    fn outbound(&self, body: &[u8]) -> Option<Vec<u8>> {
        if !self.pairs.iter().any(|(real, _)| self.find(body, super::json_text(real).as_bytes()).is_some())
            && !self.others.iter().any(|o| self.find(body, super::json_text(&format!("{o}/")).as_bytes()).is_some())
        {
            return None;
        }
        let mut v: Value = serde_json::from_slice(body).ok()?;
        self.walk(&mut v, false, false).then(|| serde_json::to_vec(&v).ok()).flatten()
    }

    fn walk(&self, v: &mut Value, path: bool, values: bool) -> bool {
        match v {
            Value::String(s) if path => match self.to_shown(s) {
                Some(n) => {
                    *s = n;
                    true
                }
                None if self.is_hidden(s) => {
                    s.clear();
                    true
                }
                None => false,
            },
            Value::Array(items) => items.iter_mut().fold(false, |ch, x| self.walk(x, path, false) | ch),
            Value::Object(map) => {
                let mut changed = false;
                if map.keys().any(|k| self.to_shown(k).is_some() || self.is_hidden(k)) {
                    let old = std::mem::take(map);
                    for (k, x) in old {
                        if self.is_hidden(&k) {
                            continue;
                        }
                        let k = self.to_shown(&k).unwrap_or(k);
                        map.insert(k, x);
                    }
                    changed = true;
                }
                for (k, x) in map.iter_mut() {
                    if k == "error" || k == "message" {
                        match x {
                            Value::String(s) => {
                                if let Some(n) = self.outbound_text(s) {
                                    *s = n;
                                    changed = true;
                                }
                            }
                            other => changed |= self.walk(other, false, false),
                        }
                    } else {
                        changed |= self.walk(x, values || super::PATH_KEYS.contains(&k.as_str()), super::PATH_MAPS.contains(&k.as_str()));
                    }
                }
                changed
            }
            _ => false,
        }
    }
}

/// A small repeatable random source (the same replies on every run).
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % n as u64) as usize
    }
    fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len())]
    }
}

/// Whose top folder: accounts whose names end or start alike, a drive, top folders with odd
/// names, bob himself and things that are nobody's.
const SPACES: &[&str] = &["ada", "da", "xada", "ada-2", "carol", "+d1", "Te\"am", "Zoë b", "back\\slash", "bob", "image", "~f9", ""];
const PARTS: &[&str] = &["Private", "Private2", "Private old", "Holiday 2026", "Day\"1", "Été", "a\\b", "x.csv", "ada", "tab\there"];

fn random_path(d: &mut Dice) -> String {
    let mut p = d.pick(SPACES).to_string();
    for _ in 0..d.below(4) {
        p.push('/');
        p.push_str(d.pick(PARTS));
    }
    p
}

fn random_value(d: &mut Dice, depth: usize) -> Value {
    let words = |d: &mut Dice| {
        let (a, b) = (random_path(d), random_path(d));
        let (x, y) = (d.pick(&["", "Couldn't move ", "'", "x", "(", "see "]), d.pick(&[": ", " to ", "'", ". ", "2", ", "]));
        format!("{x}{a}{y}{b}{}", d.pick(&["", ".", ": disk full"]))
    };
    match d.below(if depth == 0 { 4 } else { 8 }) {
        0 | 1 => json!(random_path(d)),
        2 => json!(words(d)),
        3 => json!(d.below(9)),
        4 => Value::Array((0..d.below(4)).map(|_| random_value(d, depth - 1)).collect()),
        _ => {
            let mut m = serde_json::Map::new();
            for _ in 0..d.below(5) {
                let key = match d.below(4) {
                    0 => random_path(d),
                    1 => d.pick(super::PATH_KEYS).to_string(),
                    _ => d.pick(&["error", "message", "moving", "name", "roles", "text"]).to_string(),
                };
                m.insert(key, random_value(d, depth - 1));
            }
            Value::Object(m)
        }
    }
}

fn random_aliases(d: &mut Dice) -> super::Aliases {
    let theirs = |d: &mut Dice| std::iter::repeat_with(|| random_path(d)).find(|p| !p.starts_with(['~', '/']) && !p.is_empty()).unwrap();
    let mut reals: Vec<String> = (0..d.below(5)).map(|_| theirs(d)).collect();
    reals.sort_by(|x, y| y.len().cmp(&x.len()).then_with(|| x.cmp(y)));
    // A path listed twice stays: the first stand-in wins.
    let pairs: Vec<(String, String)> =
        reals.into_iter().enumerate().map(|(i, r)| (r.clone(), format!("~s{i}/{}", r.rsplit('/').next().unwrap()))).collect();
    // Some shared spaces are left out of `others` (a caller that names no accounts).
    let others: Vec<String> =
        SPACES.iter().filter(|s| !matches!(**s, "bob" | "image" | "~f9" | "") && d.below(3) > 0).map(|s| s.to_string()).collect();
    let files: Vec<String> = (0..d.below(3)).map(|_| theirs(d)).collect();
    super::Aliases::new(pairs, "bob".into(), others, files, None)
}

/// Card 391: the one-pass rewrite gives byte for byte what the old one gave, "nothing changed"
/// (None) included: random shares, drives, siblings, odd names, paths as keys, the server's own
/// words, and bodies that are cut short or spell a letter as a JSON escape.
#[test]
fn outbound_matches_the_old_rewrite() {
    let mut d = Dice(391);
    let (mut swapped, mut same) = (0, 0);
    for round in 0..20_000 {
        let a = random_aliases(&mut d);
        let old = Old::of(&a);
        let mut body = serde_json::to_vec(&random_value(&mut d, 3)).unwrap();
        match d.below(12) {
            0 => body.truncate(d.below(body.len() + 1)),
            1 => body = String::from_utf8(body).unwrap().replacen("ada", "\\u0061da", 1).into_bytes(),
            _ => {}
        }
        let named = a.pairs.iter().any(|(real, _)| old.find(&body, super::json_text(real).as_bytes()).is_some())
            || a.others.iter().any(|o| old.find(&body, super::json_text(&format!("{o}/")).as_bytes()).is_some());
        assert_eq!(
            a.names_any(&body, super::json_text),
            named,
            "round {round}: the first search on {} with {:?}, others {:?}",
            String::from_utf8_lossy(&body),
            a.pairs,
            a.others
        );
        let (want, got) = (old.outbound(&body), a.outbound(&body));
        assert_eq!(
            got.as_deref().map(String::from_utf8_lossy),
            want.as_deref().map(String::from_utf8_lossy),
            "round {round}: {} with {:?}, others {:?}, files {:?}",
            String::from_utf8_lossy(&body),
            a.pairs,
            a.others,
            a.files
        );
        if want.is_some() {
            swapped += 1
        } else {
            same += 1
        }
        let text = format!("{}{}", d.pick(&["", "Moved ", "x"]), random_path(&mut d));
        assert_eq!(a.outbound_text(&text), old.outbound_text(&text), "round {round}: text {text:?} with {:?}, others {:?}", a.pairs, a.others);
        let p = random_path(&mut d);
        assert_eq!(a.to_shown(&p), old.to_shown(&p), "round {round}: {p:?} with {:?}", a.pairs);
        assert_eq!(a.is_hidden(&p), old.is_hidden(&p), "round {round}: {p:?} with {:?}, others {:?}", a.pairs, a.others);
    }
    assert!(swapped > 2_000 && same > 2_000, "both kinds of reply were compared: {swapped} changed, {same} unchanged");
    // An empty real path is never "found", as before.
    let a = super::Aliases::new(vec![(String::new(), "~x".into())], "bob".into(), vec![], vec![], None);
    assert!(!a.names_any(b"abc", super::json_text) && Old::of(&a).find(b"abc", b"").is_none());
}

/// Card 391: the same with bob's real view of the server (a folder and a file shared with him, a
/// shared drive he is in and one he is not in).
#[tokio::test]
async fn outbound_matches_the_old_rewrite_for_a_real_member() {
    let (app, ip, boss) = owned().await;
    for u in ["ada", "bob"] {
        let r = post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": u, "password": format!("{u}password1")})).await;
        assert_eq!(r.status, 200, "{}", r.json);
    }
    let ada = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ada", "password": "adapassword1"})).await);
    for (at, name) in [("ada", "Private"), ("ada/Private", "Holiday 2026")] {
        let r = send(&app, &ip, "POST", &format!("/api/folders?path={}&name={}", enc(at), enc(name)), &ada, &[], vec![]).await;
        assert!(r.status < 300, "folder {name}: {}", r.json);
    }
    let r = send(&app, &ip, "POST", "/api/files?name=Notes.csv&as_is=1&folder=ada%2FPrivate", &ada, &[], b"a\n".to_vec()).await;
    let notes = r.json["id"].as_str().unwrap_or_else(|| panic!("upload: {}", r.json)).to_string();
    for url in [format!("/api/folders/sharing?path={}", enc("ada/Private/Holiday 2026")), format!("/api/files/{notes}/sharing")] {
        let g = post(&app, &ip, &url, &ada, json!({"people": {"bob": "view"}})).await;
        assert_eq!(g.status, 200, "{}", g.json);
    }
    let mut drives = Vec::new();
    for (name, members) in [("In", json!([["ada", "manager"], ["bob", "viewer"]])), ("Out", json!([["ada", "manager"]]))] {
        let id = post(&app, &ip, "/api/drives", &ada, json!({"name": name})).await.json["id"].as_str().unwrap().to_string();
        let version = send(&app, &ip, "GET", &format!("/api/drives/{id}"), &ada, &[], vec![]).await.json["version"].clone();
        let body = serde_json::to_vec(&json!({"members": members, "version": version})).unwrap();
        let r = send(&app, &ip, "PUT", &format!("/api/drives/{id}/members"), &ada, &[], body).await;
        assert_eq!(r.status, 200, "{}", r.json);
        let r = send(&app, &ip, "POST", &format!("/api/folders?path=%2B{id}&name=Plans"), &ada, &[], vec![]).await;
        assert!(r.status < 300, "folder in drive {name}: {}", r.json);
        drives.push(format!("+{id}"));
    }
    let bob = crate::auth::users(&app.store).into_iter().find(|u| u.username == "bob").unwrap();
    let a = super::Aliases::for_user(&app.store, &bob).expect("bob is not the server's owner");
    let body = serde_json::to_vec(&json!({
        "folders": ["ada/Taxes/2026", "ada/Private/Holiday 2026/Day", "ada/Private/Notes.csv", "bob/Mine", format!("{}/Plans", drives[0]), format!("{}/Plans", drives[1])],
        "roles": {"ada/Private": "edit", "ada/Private/Holiday 2026": "view", format!("{}/Plans", drives[0]): "view", format!("{}/Plans", drives[1]): "view"},
        "error": format!("Couldn't move ada/Private/Holiday 2026/x to {}/Plans: disk full", drives[1]),
    }))
    .unwrap();
    let got = a.outbound(&body).expect("ada's paths are swapped");
    assert_eq!(String::from_utf8_lossy(&got), String::from_utf8_lossy(&Old::of(&a).outbound(&body).unwrap()));
    let v: Value = serde_json::from_slice(&got).unwrap();
    let shown = v["folders"].as_array().unwrap();
    assert_eq!((&shown[0], &shown[3], &shown[4]), (&json!(""), &json!("bob/Mine"), &json!(format!("{}/Plans", drives[0]))), "{v}");
    assert!(shown[1].as_str().is_some_and(|s| s.starts_with('~') && s.ends_with("/Holiday 2026/Day")), "{v}");
    // Card 407: the drive bob is not in: no folder name, no key, no words.
    assert_eq!(shown[5], json!(""), "{v}");
    let out = format!("{}/Plans", drives[1]);
    assert!(!String::from_utf8_lossy(&got).contains(&out), "{v}");
    assert_eq!(v["roles"][format!("{}/Plans", drives[0])], json!("view"), "the drive he is in keeps its key: {v}");
    assert!(v["error"].as_str().is_some_and(|e| e.ends_with(&format!(" to {}: disk full", super::OUTSIDE))), "{v}");
}

/// `f`'s answer, or a failed test when it takes over 5 seconds (a loop that never ends).
fn in_time<T: Send + 'static>(what: &str, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(f()));
    rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap_or_else(|e| panic!("{what}: {e}"))
}

/// Card 407: a top folder whose name starts with (or holds) a quote or another mark that ends a
/// path in the server's words. The rewrite ends, and hides the whole path, not the first piece.
#[test]
fn a_top_folder_named_with_a_quote_is_hidden_and_the_rewrite_ends() {
    for top in ["'old", "\"old", "`old", "o'neil", "a, b", "a: b", "x (1)"] {
        let a = super::Aliases::new(vec![], "bob".into(), vec![top.to_string()], vec![], None);
        // First without the loop: a length of 0 would go round for ever, filling the memory.
        assert_ne!(a.other_path_at(&format!("{top}/Secret/x")), Some(0), "{top}: a path of no length");
        let text = format!("Couldn't move {top}/Secret/x: disk full");
        let got = in_time(top, move || a.outbound_text(&text));
        assert_eq!(got.as_deref(), Some("Couldn't move a folder outside the share: disk full"), "{top}");
    }
}

/// Card 407: an empty shared path (a damaged record) is no path: the rewrite ends.
#[test]
fn an_empty_shared_path_does_not_stop_the_rewrite() {
    let a = super::Aliases::new(vec![(String::new(), "~x".into())], "bob".into(), vec!["ada".into()], vec![], None);
    let got = in_time("an empty path", move || a.outbound_text("see ada/Taxes: gone"));
    assert_eq!(got.as_deref(), Some("see a folder outside the share: gone"));
}

/// Card 407: a shared drive the folder list doesn't hold (new, deleted, its disk away) is hidden
/// by its name alone; anything that only looks a little like one is left as it is.
#[test]
fn a_drive_missing_from_the_folder_list_is_still_hidden() {
    let a = super::Aliases::new(vec![], "bob".into(), vec![], vec![], None);
    let folder = |path: &str| a.outbound(json!({"n": 1, "folder": path}).to_string().as_bytes()).map(|b| String::from_utf8(b).unwrap());
    let longest = "0123456789abcdef0123456789abcdef";
    for path in ["+abc123/Plans".to_string(), "+abc123/Plans/Sub".into(), format!("+{longest}/Plans")] {
        assert_eq!(folder(&path).as_deref(), Some(r#"{"folder":"","n":1}"#), "{path}");
        assert_eq!(a.outbound_text(&format!("Moved to {path}: ok")).as_deref(), Some("Moved to a folder outside the share: ok"), "{path}");
    }
    for path in ["+abc1/Plans".to_string(), "+Team/Plans".into(), "abc123/Plans".into(), "bob/+abc123".into(), format!("+{longest}0/Plans")] {
        assert_eq!(folder(&path), None, "{path}");
    }
}

/// Card 407: a drive's folder in a second copy of the files (`Elsewhere/+<id>/Plans`) is hidden
/// too, as a value and as a key, for the server's owner and for everyone else; the same piece inside
/// a person's own space, or in something shared with them, is a folder they can open: it stays.
#[tokio::test]
async fn a_drive_deeper_in_a_path_is_hidden_too() {
    let (app, _, _) = owned().await;
    let boss = crate::auth::users(&app.store).into_iter().find(|u| u.owner).unwrap();
    let pairs = vec![("ada/Given".to_string(), "~f1/Given".to_string())];
    let bob = super::Aliases::new(pairs, "bob".into(), vec!["ada".into()], vec![], None);
    let shown = |a: &super::Aliases, path: &str| -> Value {
        let body = json!({"folder": path, "roles": {path: "view"}}).to_string();
        a.outbound(body.as_bytes()).map_or_else(|| serde_json::from_str(&body).unwrap(), |b| serde_json::from_slice(&b).unwrap())
    };
    let owner = super::Aliases::for_person(&app.store, &boss);
    for a in [&owner, &bob] {
        for path in ["Elsewhere/+abc123/Plans", "Old/Copy/+abc123/Plans/Sub"] {
            assert_eq!(shown(a, path), json!({"folder": "", "roles": {}}), "{}: {path}", a.me);
        }
        for path in [format!("{}/Back/+abc123/Plans", a.me), "Elsewhere/+Music/x".into(), "Elsewhere/+abc1/x".into()] {
            assert_eq!(shown(a, &path), json!({"folder": path, "roles": {path.as_str(): "view"}}), "{}: {path}", a.me);
        }
    }
    let kept = "~f1/Given/+abc123/x";
    assert_eq!(shown(&bob, "ada/Given/+abc123/x"), json!({"folder": kept, "roles": {kept: "view"}}), "shared with bob");
}

/// Card 407: a folder ann named `+202612` looks like a drive's, but lies in an account's own space:
/// the server's owner, who sees everyone's files, still reads it and what is in it. The same name
/// under a folder that is nobody's space (a second copy of the files) is hidden.
#[tokio::test]
async fn a_folder_in_someones_space_that_looks_like_a_drive_stays_for_the_owner() {
    let (app, ip, boss) = owned().await;
    let r = post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "ann", "password": "annpassword1"})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let owner = crate::auth::users(&app.store).into_iter().find(|u| u.owner).unwrap();
    let a = super::Aliases::for_person(&app.store, &owner);
    let reply = |path: &str| json!({"folder": path, "roles": {path: "view"}}).to_string();
    assert!(a.outbound(reply("ann/+202612/Trip").as_bytes()).is_none(), "ann's own folder is sent as it is");
    let hidden = a.outbound(reply("Elsewhere/+202612/Trip").as_bytes()).expect("control: rewritten");
    assert_eq!(serde_json::from_slice::<Value>(&hidden).unwrap(), json!({"folder": "", "roles": {}}));
}

/// Card 407: a folder whose own name holds a mark that ends a path in a sentence is hidden whole,
/// and the sentence goes on after it.
#[tokio::test]
async fn a_folder_named_with_a_comma_is_hidden_whole_in_a_sentence() {
    let (app, ip, boss) = owned().await;
    for u in ["ada", "bob"] {
        let r = post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": u, "password": format!("{u}password1")})).await;
        assert_eq!(r.status, 200, "{}", r.json);
    }
    let ada = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ada", "password": "adapassword1"})).await);
    let id = post(&app, &ip, "/api/drives", &ada, json!({"name": "Team"})).await.json["id"].as_str().unwrap().to_string();
    let user = |n: &str| crate::auth::users(&app.store).into_iter().find(|u| u.username == n).unwrap();
    let owner = crate::auth::users(&app.store).into_iter().find(|u| u.owner).unwrap();
    for name in ["Plans, SECRET", "Plans (SECRET)", "Plans. SECRET", "Plans; SECRET", "Plan's SECRET", "Plans"] {
        for top in [format!("+{id}"), "ada".to_string()] {
            let r = send(&app, &ip, "POST", &format!("/api/folders?path={}&name={}", enc(&top), enc(name)), &ada, &[], vec![]).await;
            assert!(r.status < 300, "{name}: {}", r.json);
            for tail in ["", "/x.csv"] {
                let text = format!("Couldn't move {top}/{name}{tail}: disk full, sorry");
                let want = format!("Couldn't move {}: disk full, sorry", super::OUTSIDE);
                let shown = |u: &crate::auth::User| super::shown_text(&app.store, Some(u), &text);
                assert_eq!(shown(&user("ada")), text, "ada reads her own");
                assert_eq!(shown(&user("bob")), want, "bob: {text}");
                // The server's owner sees every folder but a drive's.
                assert_eq!(shown(&owner), if top == "ada" { text.clone() } else { want }, "the owner: {text}");
            }
        }
    }
    // `ada/Plans` alone is shared with bob: its neighbours' names still end where they end.
    let r = post(&app, &ip, "/api/folders/sharing?path=ada%2FPlans", &ada, json!({"people": {"bob": "view"}})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let reads = |text: &str| super::shown_text(&app.store, Some(&user("bob")), text);
    assert_eq!(reads("see ada/Plans, SECRET/x.csv: gone"), format!("see {}: gone", super::OUTSIDE));
    let own = reads("see ada/Plans, or ask");
    assert!(own.starts_with("see ~") && own.ends_with("/Plans, or ask"), "the shared one reads as before: {own}");
}

/// Card 407: the names to look for are top folder names, each once, and never a drive the person
/// is in (so their long lists are not taken apart for nothing).
#[tokio::test]
async fn the_names_to_look_for_are_few() {
    let (app, ip, boss) = owned().await;
    let r = post(&app, &ip, "/api/users", &boss, json!({"username": "ada", "name": "ada", "password": "adapassword1"})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let ada = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ada", "password": "adapassword1"})).await);
    let mut drives = Vec::new();
    for who in [&ada, &boss] {
        let id = post(&app, &ip, "/api/drives", who, json!({"name": "Team"})).await.json["id"].as_str().unwrap().to_string();
        for n in 0..5 {
            let r = send(&app, &ip, "POST", &format!("/api/folders?path=%2B{id}&name=F{n}"), who, &[], vec![]).await;
            assert!(r.status < 300, "{}", r.json);
        }
        drives.push(format!("+{id}"));
    }
    assert!(app.store.folder_index().len() >= 10, "many folders");
    let me = crate::auth::users(&app.store).into_iter().find(|u| u.username == "ada").unwrap();
    let a = super::Aliases::for_user(&app.store, &me).unwrap();
    let mut names: Vec<&str> = a.others.iter().map(String::as_str).collect();
    names.sort_unstable();
    let mut want = vec![drives[1].as_str(), "boss"];
    want.sort_unstable();
    assert_eq!(names, want, "the drive she is in ({}) is not looked for", drives[0]);
    let finds = |drive: &str| a.names_any(json!({"folder": format!("{drive}/F1")}).to_string().as_bytes(), super::json_text);
    assert!(finds(&drives[1]) && !finds(&drives[0]), "a reply that names only her own drive is sent as it came, without a rewrite");
}

/// Card 407: who is NOT blanked. Each person's own reply about places they may see comes back
/// untouched: a drive's Manager, Editor and Viewer, a server folder given to someone; the server's
/// owner has no rewrite at all. The same places are blanked for someone who has none of them.
#[tokio::test]
async fn people_who_may_see_a_place_read_it_as_before() {
    let (app, ip, boss) = owned().await;
    for u in ["ada", "bob", "cy", "dan"] {
        let r = post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": u, "password": format!("{u}password1")})).await;
        assert_eq!(r.status, 200, "{}", r.json);
    }
    let ada = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ada", "password": "adapassword1"})).await);
    let id = post(&app, &ip, "/api/drives", &ada, json!({"name": "Team"})).await.json["id"].as_str().unwrap().to_string();
    let version = send(&app, &ip, "GET", &format!("/api/drives/{id}"), &ada, &[], vec![]).await.json["version"].clone();
    let body = serde_json::to_vec(&json!({"members": [["ada", "manager"], ["bob", "editor"], ["cy", "viewer"]], "version": version})).unwrap();
    let r = send(&app, &ip, "PUT", &format!("/api/drives/{id}/members"), &ada, &[], body).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let r = send(&app, &ip, "POST", &format!("/api/folders?path=%2B{id}&name=Plans"), &ada, &[], vec![]).await;
    assert!(r.status < 300, "{}", r.json);
    let user = |n: &str| crate::auth::users(&app.store).into_iter().find(|u| u.username == n).unwrap();
    // A top folder that belongs to no account (one that was removed), with a folder in it.
    std::fs::create_dir_all(app.store.full("oldperson/Secret")).unwrap();
    // A server folder given to cy.
    let given = "cy/starbase-mounts/Given";
    std::fs::create_dir_all(app.store.full(&format!("{given}/Films"))).unwrap();
    let key = crate::mounts::account_key(&app.store, &user("cy")).unwrap();
    app.store.save_json(&app.store.meta().join("mounts.json"), &json!({ key: { "gg": given } })).unwrap();
    crate::mounts::fake_mount(&app.store, given);
    let _ = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
    assert!(app.store.folder_index().values().any(|p| p == "oldperson/Secret"), "the folder is listed on the server");

    let reply = |path: &str| {
        let body = json!({"folders": [path], "roles": {path: "view"}, "moving": {path: path}, "error": format!("Couldn't open {path}: busy")});
        serde_json::to_vec(&body).unwrap()
    };
    let rewrite = |who: &str, path: &str| super::Aliases::for_user(&app.store, &user(who)).expect(who).outbound(&reply(path));
    let (plans, films) = (format!("+{id}/Plans"), format!("{given}/Films"));
    for (who, path) in [("ada", &plans), ("bob", &plans), ("cy", &plans), ("cy", &films)] {
        assert_eq!(rewrite(who, path), None, "{who} reads {path} as before");
    }
    assert!(super::Aliases::for_user(&app.store, &user("boss")).is_none(), "the server's owner has no rewrite");
    for (who, path) in [("dan", plans.as_str()), ("dan", &films), ("ada", "oldperson/Secret"), ("dan", "oldperson/Secret")] {
        let got = rewrite(who, path).unwrap_or_else(|| panic!("{who} is shown {path}"));
        let want = json!({"folders": [""], "roles": {}, "moving": {}, "error": format!("Couldn't open {}: busy", super::OUTSIDE)});
        assert_eq!(serde_json::from_slice::<Value>(&got).unwrap(), want, "{who}: {path}");
    }
}

/// Card 391: a hundred times the accounts and shares, the same reply: the same number of lookups.
/// The old rewrite, counted the same way on the same replies, is the control: its count multiplies.
#[test]
fn more_accounts_do_not_multiply_the_scan() {
    let count = |accounts: usize, body: &Value| {
        let mut pairs = vec![("ada/Private/Holiday 2026".to_string(), "~f1/Holiday 2026".to_string())];
        pairs.extend((0..accounts).map(|n| (format!("user{n:05}/Shared"), format!("~g{n}/Shared"))));
        let others = std::iter::once("ada".to_string()).chain((0..accounts).map(|n| format!("user{n:05}")));
        let a = super::Aliases::new(pairs, "bob".into(), others, vec![], None);
        let body = serde_json::to_vec(body).unwrap();
        STEPS.with(|n| n.set(0));
        let got = a.outbound(&body);
        let new = STEPS.with(|n| n.get());
        let old = Old::of(&a);
        assert_eq!(got, old.outbound(&body));
        (new, old.steps.get())
    };
    let rows =
        |folder: &str| json!({"files": (0..200).map(|n| json!({"id": n, "folder": format!("{folder}/Day{n}"), "name": "x/y"})).collect::<Vec<_>>()});
    // Someone else's paths (search and walk), and only bob's own (the search alone).
    for folder in ["ada/Private/Holiday 2026", "ada/Taxes", "bob/Mine"] {
        let ((few, old_few), (many, old_many)) = (count(10, &rows(folder)), count(1_000, &rows(folder)));
        assert!(few > 0, "{folder}: the counter counts");
        assert_eq!(few, many, "{folder}: lookups with 10 and with 1000 more accounts");
        assert!(old_many > 20 * old_few, "{folder}: control: the old rewrite went from {old_few} to {old_many}");
    }
}

/// Card 407 slice 2: the server's owner's replies pass the last step too. Only a drive they are not
/// in is looked for, so a long list costs one pass for a `+`; nothing else in it is touched.
#[tokio::test]
async fn the_owners_replies_hide_only_drives_they_are_not_in() {
    let (app, _, _) = crate::tests::owned().await;
    let boss = crate::auth::users(&app.store).into_iter().find(|u| u.owner).unwrap();
    let a = super::Aliases::for_person(&app.store, &boss);
    let rows: Vec<Value> = (0..5000).map(|i| json!({"folder": format!("ann/Year/Month {i}"), "name": "1+1/2 +abc/"})).collect();
    let list = json!({"files": rows}).to_string();
    STEPS.with(|n| n.set(0));
    assert!(a.outbound(list.as_bytes()).is_none(), "nothing to hide: the reply is sent as it came");
    assert!(STEPS.with(|n| n.get()) < 10, "no search by name: {}", STEPS.with(|n| n.get()));
    let reply = json!({"folder": "+0123456789abcdef/Plans", "own": {"folder": "ann/Private"}, "name": "+0123456789abcdef/Plans",
        "error": "no such folder +0123456789abcdef/Plans, see ann/Private"});
    let out: Value = serde_json::from_slice(&a.outbound(reply.to_string().as_bytes()).expect("rewritten")).unwrap();
    let want = json!({"folder": "", "own": {"folder": "ann/Private"}, "name": "+0123456789abcdef/Plans",
        "error": format!("no such folder {}, see ann/Private", super::OUTSIDE)});
    assert_eq!(out, want, "paths and the server's own words; a person's own text is never touched");
}

/// Card 349 slice 2: what Docs and Slides are told about places when they save and keep a copy. The
/// answers here are the ones their own tests are built on (save_rules_tests.rs and the apps' tests).
#[tokio::test]
async fn copy_place_is_what_the_server_says_after_every_save() {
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
    for (at, name) in [("ada", "Private"), ("ada/Private", "Team"), ("ada/Private/Team", "Later")] {
        let r = send(&app, &ip, "POST", &format!("/api/folders?path={}&name={}", enc(at), enc(name)), &ada, &[], vec![]).await;
        assert!(r.status < 300, "folder {name}: {}", r.json);
    }
    let make = async |who: &str, folder: &str, name: &str| {
        send(&app, &ip, "POST", &format!("/api/files?name={}&as_is=1&folder={}", enc(name), enc(folder)), who, &[], b"a,b\n".to_vec()).await
    };
    let place = |r: &Got| serde_json::from_str::<String>(r.headers["x-folder"].to_str().unwrap()).unwrap();
    // One save by bob, over the version he has: the answer.
    let save = async |id: &str| {
        let seen = send(&app, &ip, "GET", &format!("/api/files/{id}"), &bob, &[], vec![]).await;
        let version = seen.headers["etag"].to_str().unwrap().to_string();
        let r = send(&app, &ip, "PUT", &format!("/api/files/{id}"), &bob, &[("if-match", version.as_str())], b"c,d\n".to_vec()).await;
        assert_eq!(r.status, 200, "{}", r.json);
        no_leak(&r, "a save's answer");
        (place(&seen), r.json["folder"].as_str().unwrap().to_string())
    };

    // A file shared on its own: bob is told a stand-in without a name, which takes no copy of his (403);
    // a copy without a folder is in his own files.
    let alone = make(&ada, "ada/Private", "Alone.csv").await.json["id"].as_str().unwrap().to_string();
    let g = post(&app, &ip, &format!("/api/files/{alone}/sharing"), &ada, json!({"people": {"bob": "edit"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let (opened, saved) = save(&alone).await;
    assert!(opened.starts_with('~') && !opened.contains('/'), "{opened}");
    assert_eq!(saved, opened);
    assert_eq!(make(&bob, &opened, "Alone (conflicted copy).csv").await.status, 403);
    let copy = make(&bob, "", "Alone (conflicted copy).csv").await;
    assert_eq!((copy.status, &copy.json["folder"], &copy.json["name"]), (201, &json!("bob"), &json!("Alone (conflicted copy).csv")));

    // A folder he may change: the copy goes beside the file, and after ada moves the file a save says
    // where it is now, without a new id.
    let team = make(&ada, "ada/Private/Team", "Plan.csv").await.json["id"].as_str().unwrap().to_string();
    let share = |role: &'static str| post(&app, &ip, "/api/folders/sharing?path=ada%2FPrivate%2FTeam", &ada, json!({"people": {"bob": role}}));
    assert_eq!(share("edit").await.status, 200);
    let (opened, saved) = save(&team).await;
    assert!(opened.starts_with('~') && opened.ends_with("/Team"), "{opened}");
    assert_eq!(saved, opened);
    let r = send(&app, &ip, "POST", &format!("/api/files/{team}/move?folder={}", enc("ada/Private/Team/Later")), &ada, &[], vec![]).await;
    assert!(r.status < 300, "{}", r.json);
    let (_, now) = save(&team).await;
    assert_eq!(now, format!("{opened}/Later"), "the folder it is in now");
    let copy = make(&bob, &now, "Plan (conflicted copy).csv").await;
    assert_eq!((copy.status, &copy.json["folder"]), (201, &json!(now)));

    // A folder he may only view refuses the copy (403); his own files take it.
    assert_eq!(share("view").await.status, 200);
    assert_eq!(make(&bob, &now, "Plan (conflicted copy).csv").await.status, 403);
    assert_eq!(make(&bob, "", "Plan (conflicted copy).csv").await.json["folder"], json!("bob"));
}

/// Card 349 slice 2: a save refused because someone else changed the file says where the file is now,
/// so the copy goes beside it, also when it was moved since this page last heard; and it tells
/// someone who was given only the file nothing about its folder.
#[tokio::test]
async fn copy_place_of_a_refused_save_is_where_the_file_is_now() {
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
    let call = async |who: &str, method: &str, uri: String, body: &[u8]| send(&app, &ip, method, &uri, who, &[], body.to_vec()).await;
    for (at, name) in [("ada", "Private"), ("ada/Private", "Team"), ("ada/Private/Team", "Old"), ("ada/Private/Team", "New")] {
        let r = call(&ada, "POST", format!("/api/folders?path={}&name={}", enc(at), enc(name)), b"").await;
        assert!(r.status < 300, "folder {name}: {}", r.json);
    }
    let copy_into = async |folder: &str| {
        call(&bob, "POST", format!("/api/files?name={}&as_is=1&folder={}", enc("Plan (conflicted copy).csv"), enc(folder)), b"bob\n").await
    };
    // ada changes the file (after `moved`); bob's save is still on the version he opened: its answer.
    let stale_save = async |id: &str, moved: Option<&str>| {
        let seen = call(&bob, "GET", format!("/api/files/{id}"), b"").await;
        let opened = seen.headers["etag"].to_str().unwrap().to_string();
        if let Some(to) = moved {
            let r = call(&ada, "POST", format!("/api/files/{id}/move?folder={}", enc(to)), b"").await;
            assert!(r.status < 300, "{}", r.json);
        }
        let now = call(&ada, "GET", format!("/api/files/{id}"), b"").await.headers["etag"].to_str().unwrap().to_string();
        let r = send(&app, &ip, "PUT", &format!("/api/files/{id}"), &ada, &[("if-match", now.as_str())], b"ada, longer\n".to_vec()).await;
        assert_eq!(r.status, 200, "{}", r.json);
        let r = send(&app, &ip, "PUT", &format!("/api/files/{id}"), &bob, &[("if-match", opened.as_str())], b"bob\n".to_vec()).await;
        assert_eq!((r.status, &r.json["error"]), (409, &json!("changed elsewhere")), "{}", r.json);
        no_leak(&r, "a refused save's answer");
        assert_eq!(call(&ada, "GET", format!("/api/files/{id}"), b"").await.bytes, b"ada, longer\n", "ada's version stays");
        let folder: String = serde_json::from_str(seen.headers["x-folder"].to_str().unwrap()).unwrap();
        (folder, r.json["folder"].clone())
    };
    let make = async |folder: &str, name: &str| {
        let r = call(&ada, "POST", format!("/api/files?name={name}&as_is=1&folder={}", enc(folder)), b"first\n").await;
        r.json["id"].as_str().unwrap().to_string()
    };

    // Given only the file: a stand-in without a name, whatever ada does with it, which takes no copy.
    let alone = make("ada/Private", "Alone.csv").await;
    let g = post(&app, &ip, &format!("/api/files/{alone}/sharing"), &ada, json!({"people": {"bob": "edit"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    for moved in [None, Some("ada/Private/Team/New")] {
        let (_, now) = stale_save(&alone, moved).await;
        let now = now.as_str().unwrap_or_else(|| panic!("no folder in the answer, {moved:?}"));
        assert!(now.starts_with('~') && !now.contains('/'), "{now}");
        assert_eq!(copy_into(now).await.status, 403, "{now}");
    }

    // A folder he may change: moved by ada since he opened it.
    let plan = make("ada/Private/Team/Old", "Plan.csv").await;
    let g = post(&app, &ip, "/api/folders/sharing?path=ada%2FPrivate%2FTeam", &ada, json!({"people": {"bob": "edit"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let (old, now) = stale_save(&plan, Some("ada/Private/Team/New")).await;
    assert!(old.starts_with('~') && old.ends_with("/Team/Old"), "{old}");
    assert_eq!(now, json!(old.replace("/Old", "/New")), "where the file is now");
    let copy = copy_into(now.as_str().unwrap()).await;
    assert_eq!((copy.status, &copy.json["folder"]), (201, &now), "{}", copy.json);

    // The folder is gone when the copy is made: 404 (the apps then ask for his own files).
    let r = call(&ada, "DELETE", format!("/api/folders?path={}", enc("ada/Private/Team/Old")), b"").await;
    assert!(r.status < 300, "{} {}", r.status, r.json);
    let gone = copy_into(&old).await;
    assert_eq!(gone.status, 404, "{}", gone.json);
    no_leak(&gone, "a copy into a folder that is gone");
    assert_eq!(copy_into("").await.json["folder"], json!("bob"));
}

/// Card 349 slice 3: Docs and Slides put the copy of unsaved work where a Restore says the file is, also
/// when it was moved since the page last heard; no folder of the owner's is named.
#[tokio::test]
async fn copy_place_after_a_restore_is_where_the_file_is_now() {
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
    let call = async |who: &str, method: &str, uri: String, body: &[u8]| send(&app, &ip, method, &uri, who, &[], body.to_vec()).await;
    for (at, name) in [("ada", "Private"), ("ada/Private", "Team"), ("ada/Private/Team", "Old"), ("ada/Private/Team", "New")] {
        let r = call(&ada, "POST", format!("/api/folders?path={}&name={}", enc(at), enc(name)), b"").await;
        assert!(r.status < 300, "folder {name}: {}", r.json);
    }
    let r = call(&ada, "POST", format!("/api/files?name=Plan.csv&as_is=1&folder={}", enc("ada/Private/Team/Old")), b"first\n").await;
    let id = r.json["id"].as_str().unwrap().to_string();
    let g = post(&app, &ip, "/api/folders/sharing?path=ada%2FPrivate%2FTeam", &ada, json!({"people": {"bob": "edit"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);

    let seen = call(&bob, "GET", format!("/api/files/{id}"), b"").await;
    let old: String = serde_json::from_str(seen.headers["x-folder"].to_str().unwrap()).unwrap();
    assert!(old.starts_with('~') && old.ends_with("/Team/Old"), "{old}");
    let opened = seen.headers["etag"].to_str().unwrap().to_string();
    let r = send(&app, &ip, "PUT", &format!("/api/files/{id}"), &bob, &[("if-match", opened.as_str())], b"second, longer\n".to_vec()).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let r = call(&ada, "POST", format!("/api/files/{id}/move?folder={}", enc("ada/Private/Team/New")), b"").await;
    assert!(r.status < 300, "{}", r.json);

    let list = call(&bob, "GET", format!("/api/files/{id}/versions"), b"").await;
    let first = list.json[0]["v"].as_str().unwrap_or_else(|| panic!("no version: {}", list.json)).to_string();
    let r = call(&bob, "POST", format!("/api/files/{id}/versions/{first}/restore"), b"").await;
    assert_eq!(r.status, 200, "{}", r.json);
    no_leak(&r, "a Restore's answer");
    assert_eq!(call(&ada, "GET", format!("/api/files/{id}"), b"").await.bytes, b"first\n", "it was restored");
    let now = r.json["folder"].as_str().unwrap_or_else(|| panic!("no folder: {}", r.json));
    assert_eq!(now, old.replace("/Old", "/New"), "where the file is now");
    let copy = call(&bob, "POST", format!("/api/files?name={}&as_is=1&folder={}", enc("Plan (conflicted copy).csv"), enc(now)), b"bob\n").await;
    assert_eq!((copy.status, &copy.json["folder"]), (201, &r.json["folder"]), "{}", copy.json);
}
