//! `POST api/new` through the real router (card 293, spec tests 25-29).

use serde_json::{Value, json};

use crate::tests::{Got, cookie_of, owned, post, send};
use crate::{Shared, auth};

fn enc(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

#[allow(clippy::too_many_arguments)]
async fn new(app: &Shared, ip: &str, who: &str, kind: &str, name: &str, folder: &str, template: &str, token: &str) -> Got {
    let mut uri = format!("/api/new?kind={kind}&name={}&token={token}", enc(name));
    if !folder.is_empty() {
        uri.push_str(&format!("&folder={}", enc(folder)));
    }
    if !template.is_empty() {
        uri.push_str(&format!("&template={template}"));
    }
    send(app, ip, "POST", &uri, who, &[], vec![]).await
}

fn owner(app: &Shared) -> String {
    auth::users(&app.store).into_iter().find(|u| u.owner).unwrap().username
}

/// The names in a folder's listing.
async fn names(app: &Shared, ip: &str, who: &str, folder: &str) -> Vec<String> {
    let l = send(app, ip, "GET", "/api/files", who, &[], vec![]).await;
    assert_eq!(l.status, 200, "{}", l.json);
    let list = l.json.get("files").cloned().unwrap_or(l.json);
    let here = |f: &&Value| f["folder"].as_str() == Some(folder);
    list.as_array().unwrap().iter().filter(here).filter_map(|f| f["name"].as_str().map(str::to_string)).collect()
}

async fn bytes_of(app: &Shared, ip: &str, who: &str, id: &str) -> Vec<u8> {
    let r = send(app, ip, "GET", &format!("/api/files/{id}"), who, &[], vec![]).await;
    assert_eq!(r.status, 200);
    r.bytes
}

async fn user(app: &Shared, ip: &str, boss: &str, name: &str) -> String {
    let pw = format!("{name}password");
    assert_eq!(post(app, ip, "/api/users", boss, json!({"username": name, "name": name, "password": pw})).await.status, 200);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": pw})).await)
}

/// Test 25 + 28 + 29: each kind × Blank makes a file with its ending in the folder, holding the
/// server's blank; it shows in the listing at once and is not marked "from outside".
#[tokio::test]
async fn each_kind_makes_a_blank_file_in_the_folder() {
    let (app, ip, boss) = owned().await;
    let home = owner(&app);
    let kinds = [("doc", "docx"), ("sheet", "xlsx"), ("slides", "pptx"), ("board", "kanban")];
    for (i, (kind, ext)) in kinds.into_iter().enumerate() {
        let g = new(&app, &ip, &boss, kind, "  Garden jobs ", &home, "", &format!("t{i}")).await;
        assert_eq!(g.status, 201, "{kind}: {}", g.json);
        let name = format!("Garden jobs.{ext}");
        assert_eq!((g.json["name"].as_str(), g.json["folder"].as_str()), (Some(name.as_str()), Some(home.as_str())), "{kind}");
        assert!(g.json["version"].as_str().is_some_and(|v| !v.is_empty()), "{kind}: {}", g.json);
        let id = g.json["id"].as_str().unwrap().to_string();
        let want: &[u8] = match kind {
            "doc" => starbase_templates::blank(starbase_templates::Kind::Document),
            "sheet" => starbase_templates::blank(starbase_templates::Kind::Spreadsheet),
            "slides" => starbase_templates::blank(starbase_templates::Kind::Presentation),
            "board" => starbase_templates::BLANK_BOARD.as_bytes(),
            _ => starbase_templates::BLANK_NOTEBOOK.as_bytes(),
        };
        assert_eq!(bytes_of(&app, &ip, &boss, &id).await, want, "{kind}");
        assert!(names(&app, &ip, &boss, &home).await.contains(&name), "{kind}: listed at once");
        let ext_state = send(&app, &ip, "GET", &format!("/api/files/{id}/external"), &boss, &[], vec![]).await;
        assert_eq!(ext_state.json["allowed"], true, "{kind}: the server's own content, not from outside");
    }
    // No folder: My files (the person's own folder).
    let g = new(&app, &ip, &boss, "doc", "Loose", "", "", "t9").await;
    assert_eq!((g.status, g.json["folder"].as_str()), (201, Some(home.as_str())), "{}", g.json);
}

/// Test 26: the same token twice makes one file and gives the same reply (also when both
/// arrive at once); a new token on the same name makes "(2)".
#[tokio::test]
async fn the_same_token_twice_makes_one_file() {
    let (app, ip, boss) = owned().await;
    let home = owner(&app);
    let a = new(&app, &ip, &boss, "sheet", "Budget", &home, "", "aaaa").await;
    let b = new(&app, &ip, &boss, "sheet", "Budget", &home, "", "aaaa").await;
    assert_eq!((a.status, b.status), (201, 201));
    assert_eq!(a.json, b.json, "identical replies");
    let (c, d) = tokio::join!(new(&app, &ip, &boss, "doc", "Twin", &home, "", "bbbb"), new(&app, &ip, &boss, "doc", "Twin", &home, "", "bbbb"));
    assert_eq!((c.status, d.status, &c.json), (201, 201, &d.json), "pressed twice at once");
    let e = new(&app, &ip, &boss, "sheet", "Budget", &home, "", "cccc").await;
    assert_eq!((e.status, e.json["name"].as_str()), (201, Some("Budget (2).xlsx")), "{}", e.json);
    let listed = names(&app, &ip, &boss, &home).await;
    let count = |n: &str| listed.iter().filter(|x| x.as_str() == n).count();
    assert_eq!((count("Budget.xlsx"), count("Budget (2).xlsx"), count("Twin.docx"), count("Twin (2).docx")), (1, 1, 1, 0), "{listed:?}");
    // Tokens are per person: another person's same token makes their own file.
    let ann = user(&app, &ip, &boss, "ann").await;
    let f = new(&app, &ip, &ann, "sheet", "Budget", "", "", "aaaa").await;
    assert_eq!((f.status, f.json["folder"].as_str()), (201, Some("ann")), "{}", f.json);
    assert_ne!(f.json["id"], a.json["id"]);
}

/// Test 27: names the popup would not send, an unknown kind or template, no token: refused,
/// nothing made; signed out: 401.
#[tokio::test]
async fn bad_asks_are_refused() {
    let (app, ip, boss) = owned().await;
    let home = owner(&app);
    let long = "x".repeat(201);
    for (kind, name, template, token, code, words) in [
        ("doc", "   ", "", "t1", 400, Some("Type a name")),
        ("doc", "a/b", "", "t2", 400, Some("A name can't contain / or \\")),
        ("doc", "a\\b", "", "t3", 400, Some("A name can't contain / or \\")),
        ("doc", "bell\u{7}", "", "t4", 400, Some("A name can't contain / or \\")),
        ("doc", long.as_str(), "", "t5", 400, Some("That name is too long (200 characters at most)")),
        ("pdf", "Plan", "", "t6", 400, None),
        ("doc", "Plan", "", "", 400, None),
        ("sheet", "Plan", "cv", "t7", 404, None),
        ("doc", "Plan", "nope", "t8", 404, None),
        ("board", "Plan", "cv", "t9", 404, None),
    ] {
        let g = new(&app, &ip, &boss, kind, name, &home, template, token).await;
        assert_eq!(g.status, code, "{kind} {name:?} {template}: {}", g.json);
        if let Some(w) = words {
            assert_eq!(g.json["error"].as_str(), Some(w));
        }
    }
    let good = new(&app, &ip, &boss, "doc", "Plan", &home, "", "t10").await.status;
    assert_eq!(good, 201, "the 200-character rule counts characters, a good name passes");
    let long = new(&app, &ip, &boss, "doc", &"a".repeat(200), &home, "", "t11").await.status;
    assert_eq!(long, 201, "200 characters is allowed");
    let wide = new(&app, &ip, &boss, "doc", &"é".repeat(200), &home, "", "t13").await;
    assert_eq!((wide.status, wide.json["error"].as_str()), (400, Some("That name is too long (200 characters at most)")), "too long for the disk");
    assert_eq!(names(&app, &ip, &boss, &home).await.len(), 2, "only the two good ones were made");
    assert_eq!(new(&app, &ip, "", "doc", "Plan", &home, "", "t12").await.status, 401);
}

/// Test 27: a view-only folder answers 403 with the popup's words; another person's folder is
/// refused; nothing is made in either.
#[tokio::test]
async fn a_folder_you_may_not_change_is_refused() {
    let (app, ip, boss) = owned().await;
    let home = owner(&app);
    let team = format!("{home}/Team plans");
    assert!(send(&app, &ip, "POST", &format!("/api/folders?path={}&name={}", enc(&home), enc("Team plans")), &boss, &[], vec![]).await.status < 300);
    let vic = user(&app, &ip, &boss, "vic").await;
    let g = post(&app, &ip, &format!("/api/folders/sharing?path={}", enc(&team)), &boss, json!({"people": {"vic": "view"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let g = new(&app, &ip, &vic, "doc", "Mine", &team, "", "v1").await;
    assert_eq!((g.status, g.json["error"].as_str()), (403, Some("You can only view “Team plans”.")), "{}", g.json);
    // A retry with the same token is tried again (a refusal is not remembered), and refused again.
    assert_eq!(new(&app, &ip, &vic, "doc", "Mine", &team, "", "v1").await.status, 403);
    let g = new(&app, &ip, &vic, "board", "Mine", &home, "", "v2").await;
    assert!(g.status == 403 || g.status == 404, "the owner's own folder: {} {}", g.status, g.json);
    let listed: Vec<String> = [names(&app, &ip, &boss, &team).await, names(&app, &ip, &boss, &home).await].concat();
    assert!(!listed.iter().any(|n| n.starts_with("Mine")), "{listed:?}");
}

/// Test 25: a template is copied under the new name (the template itself stays as it is); a
/// clash is numbered like any other.
#[tokio::test]
async fn a_template_is_copied_with_the_new_name() {
    let (app, ip, boss) = owned().await;
    let home = owner(&app);
    for (kind, key, ext) in [("doc", "cv", "docx"), ("sheet", "monthly-budget", "xlsx"), ("slides", "plain-deck", "pptx")] {
        let g = new(&app, &ip, &boss, kind, "My one", &home, key, &format!("k-{key}")).await;
        assert_eq!((g.status, g.json["name"].as_str()), (201, Some(format!("My one.{ext}").as_str())), "{key}: {}", g.json);
        let id = g.json["id"].as_str().unwrap();
        assert_eq!(bytes_of(&app, &ip, &boss, id).await, starbase_templates::bytes(key).unwrap(), "{key}");
    }
    let again = new(&app, &ip, &boss, "doc", "My one", &home, "cv", "k-again").await;
    assert_eq!(again.json["name"].as_str(), Some("My one (2).docx"), "{}", again.json);
    let v: Value = again.json;
    assert!(v["id"].as_str().is_some());
}

/// Card 311: `api/new?kind=notes` makes the notebook in Notes' own store (never a Drive file), and the same token twice makes one.
#[tokio::test]
async fn a_new_notebook_is_made_in_notes_not_in_drive() {
    let (app, ip, boss) = owned().await;
    let home = owner(&app);
    let a = new(&app, &ip, &boss, "notes", "Garden", &home, "", "n1").await;
    assert_eq!(a.status, 201, "{}", a.json);
    let id = a.json["id"].as_str().unwrap().to_string();
    let b = new(&app, &ip, &boss, "notes", "Garden", &home, "", "n1").await;
    assert_eq!(b.json["id"], a.json["id"], "same token, one notebook");
    assert!(!names(&app, &ip, &boss, &home).await.iter().any(|n| n.ends_with(".notes")), "nothing in Drive");
    let rows = send(&app, &ip, "GET", "/api/notes", &boss, &[], vec![]).await.json["rows"].clone();
    assert!(rows.as_array().unwrap().iter().any(|r| r["id"] == id.as_str() && r["name"] == "Garden"), "{rows}");
    assert_eq!(new(&app, &ip, &boss, "notes", "a/b", &home, "", "n2").await.status, 400);
}

/// Card 293 S7 review fix 1: a name of "." or ".." gets the kind's default name, never a file
/// called just "docx" (the store trims leading dots).
#[tokio::test]
async fn a_name_of_only_dots_gets_the_default_name() {
    let (app, ip, boss) = owned().await;
    let home = owner(&app);
    for (i, (kind, name, want)) in [
        ("doc", ".", "Untitled document.docx"),
        ("doc", "..", "Untitled document.docx"),
        ("sheet", " . . ", "Untitled spreadsheet.xlsx"),
        ("board", "...", "Untitled board.kanban"),
    ]
    .into_iter()
    .enumerate()
    {
        let g = new(&app, &ip, &boss, kind, name, &home, "", &format!("dots{i}")).await;
        assert_eq!(g.status, 201, "{name:?}: {}", g.json);
        let got = g.json["name"].as_str().unwrap().to_string();
        assert!(got.starts_with(want.rsplit_once('.').unwrap().0), "{name:?} made {got:?}");
        assert!(got.rsplit_once('.').is_some_and(|(_, e)| e == want.rsplit_once('.').unwrap().1), "{name:?} keeps its ending: {got:?}");
    }
}

/// Card 340 slice 1: the route answers every name exactly as the shared table does (words, and
/// the ending of each kind), so the server cannot drift from the popup or this computer's files.
#[tokio::test]
async fn the_route_follows_the_shared_naming_table() {
    use starbase_templates::names;
    let (app, ip, boss) = owned().await;
    let home = owner(&app);
    let long = "x".repeat(names::MAX_NAME + 1);
    let accents = "é".repeat(names::MAX_BYTES / 2 + 1);
    for (i, name) in ["", "a/b", "a\\b", long.as_str(), accents.as_str()].into_iter().enumerate() {
        let want = names::problem(name).expect("a refused name");
        let g = new(&app, &ip, &boss, "doc", name, &home, "", &format!("bad{i}")).await;
        assert_eq!((g.status, g.json["error"].as_str()), (400, Some(want)), "{name:.20?}");
    }
    let edge = "x".repeat(names::MAX_NAME);
    assert_eq!(new(&app, &ip, &boss, "doc", &edge, &home, "", "edge").await.status, 201, "200 characters fit");
    for (i, kind) in ["doc", "sheet", "slides", "board"].into_iter().enumerate() {
        let g = new(&app, &ip, &boss, kind, "Parity", &home, "", &format!("par{i}")).await;
        let want = format!("Parity{}", names::ending(kind).unwrap());
        assert_eq!(g.json["name"].as_str(), Some(want.as_str()), "{kind}");
    }
}
