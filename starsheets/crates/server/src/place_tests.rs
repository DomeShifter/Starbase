//! Card 310 slice 1: `GET api/files/<id>/place` through the real router. Ann keeps
//! `ann/Work` and shares `ann/Private/Holiday 2026` with bob (can edit), and one file from
//! `ann/Private` with bob on its own (can view). Bob's answers never name `Private` or ann's own
//! folder; the server's owner sees "Ann's files".

use serde_json::{Value, json};

use crate::Shared;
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
    assert!(!all.contains("Private"), "{what} shows the owner's folder 'Private': {all}");
    assert!(!all.contains("ann/") && !all.contains("ann%2F"), "{what} shows a path in ann's own folder: {all}");
}

fn labels(r: &Got) -> Vec<String> {
    r.json["crumbs"]
        .as_array()
        .unwrap_or_else(|| panic!("no crumbs: {} {}", r.status, r.json))
        .iter()
        .map(|c| c["label"].as_str().unwrap().to_string())
        .collect()
}

async fn place(app: &Shared, ip: &str, id: &str, cookie: &str) -> Got {
    send(app, ip, "GET", &format!("/api/files/{id}/place"), cookie, &[], vec![]).await
}

/// Ann, bob, eve and the server's owner (boss), with ann's folders and files, the
/// `Holiday 2026` folder shared with bob (edit) and `Notes.csv` with bob (view).
struct World {
    app: Shared,
    ip: String,
    boss: String,
    ann: String,
    bob: String,
    eve: String,
    work: String,
    beach: String,
    day: String,
    notes: String,
}

async fn world() -> World {
    let (app, ip, boss) = owned().await;
    for (u, name) in [("ann", "Ann"), ("bob", "Bob"), ("eve", "Eve")] {
        let r = post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": name, "password": format!("{u}password1")})).await;
        assert_eq!(r.status, 200, "{}", r.json);
    }
    let login = |u: &'static str| {
        let (app, ip) = (app.clone(), ip.clone());
        async move { cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": u, "password": format!("{u}password1")})).await) }
    };
    let (ann, bob, eve) = (login("ann").await, login("bob").await, login("eve").await);
    for (at, name) in [("ann", "Work"), ("ann", "Private"), ("ann/Private", "Holiday 2026"), ("ann/Private/Holiday 2026", "Day1")] {
        let r = send(&app, &ip, "POST", &format!("/api/folders?path={}&name={}", enc(at), enc(name)), &ann, &[], vec![]).await;
        assert!(r.status < 300, "folder {name}: {}", r.json);
    }
    let upload = |folder: &'static str, name: &'static str| {
        let (app, ip, ann) = (app.clone(), ip.clone(), ann.clone());
        async move {
            let r = send(&app, &ip, "POST", &format!("/api/files?name={name}&as_is=1&folder={}", enc(folder)), &ann, &[], b"a,b\n".to_vec()).await;
            r.json["id"].as_str().unwrap_or_else(|| panic!("upload {name}: {}", r.json)).to_string()
        }
    };
    let work = upload("ann/Work", "Budget.csv").await;
    let beach = upload("ann/Private/Holiday 2026", "Beach.csv").await;
    let day = upload("ann/Private/Holiday 2026/Day1", "Day.csv").await;
    let notes = upload("ann/Private", "Notes.csv").await;
    let g =
        post(&app, &ip, &format!("/api/folders/sharing?path={}", enc("ann/Private/Holiday 2026")), &ann, json!({"people": {"bob": "edit"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let g = post(&app, &ip, &format!("/api/files/{notes}/sharing"), &ann, json!({"people": {"bob": "view"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    World { app, ip, boss, ann, bob, eve, work, beach, day, notes }
}

#[tokio::test]
async fn place_says_where_a_file_is_in_the_askers_own_words() {
    let World { app, ip, boss, ann, bob, eve, work, beach, day, notes } = world().await;

    // The owner: their own words and real folders.
    let r = place(&app, &ip, &work, &ann).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(labels(&r), ["My files", "Work"]);
    assert_eq!(r.json["text"], json!("My files › Work"));
    assert_eq!(r.json["crumbs"][1]["folder"], json!("ann/Work"));
    assert_eq!(r.json["can_move"], json!(true));
    assert!(r.json.get("why_not").is_none(), "{}", r.json);
    let r = place(&app, &ip, &day, &ann).await;
    assert_eq!(labels(&r), ["My files", "Private", "Holiday 2026", "Day1"]);

    // Bob, through the shared folder: starts at the share, never names what is above it.
    let r = place(&app, &ip, &beach, &bob).await;
    assert_eq!(r.status, 200, "{}", r.json);
    no_leak(&r, "bob's place of Beach.csv");
    assert_eq!(labels(&r), ["Shared with me", "Holiday 2026"]);
    assert_eq!(r.json["text"], json!("Shared with me › Holiday 2026"));
    assert_eq!(r.json["crumbs"][0]["folder"], Value::Null);
    let stand_in = r.json["crumbs"][1]["folder"].as_str().unwrap().to_string();
    assert!(stand_in.starts_with('~') && stand_in.ends_with("/Holiday 2026"), "the shared folder goes out as its stand-in: {stand_in}");
    assert_eq!(r.json["can_move"], json!(true), "bob can edit the shared folder");
    // The stand-in is the same one Drive's list shows bob, so the Move dialog can open there.
    let list = send(&app, &ip, "GET", "/api/files", &bob, &[], vec![]).await;
    assert_eq!(list.json["shared"]["folders"][0], json!(stand_in), "{}", list.json["shared"]);
    let r = place(&app, &ip, &day, &bob).await;
    no_leak(&r, "bob's place of Day.csv");
    assert_eq!(labels(&r), ["Shared with me", "Holiday 2026", "Day1"]);
    assert_eq!(r.json["crumbs"][2]["folder"], json!(format!("{stand_in}/Day1")));

    // A file shared with bob on its own: just "Shared with me"; view-only, so no move.
    let r = place(&app, &ip, &notes, &bob).await;
    assert_eq!(r.status, 200, "{}", r.json);
    no_leak(&r, "bob's place of the lone shared file");
    assert_eq!(labels(&r), ["Shared with me"]);
    assert_eq!(r.json["can_move"], json!(false), "a viewer can't move it");
    assert_eq!(r.json["why_not"], json!(crate::place::VIEW_ONLY));

    // The server's owner sees Ann's files by name; their own as My files.
    let r = place(&app, &ip, &work, &boss).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(labels(&r), ["Ann's files", "Work"]);
    assert_eq!(r.json["crumbs"][0]["folder"], json!("ann"));
    assert_eq!(r.json["owner"], json!("ann"));
    let made = send(&app, &ip, "POST", "/api/files?name=Mine.csv&as_is=1", &boss, &[], b"x\n".to_vec()).await;
    let mine = made.json["id"].as_str().unwrap_or_else(|| panic!("{}", made.json)).to_string();
    assert_eq!(labels(&place(&app, &ip, &mine, &boss).await), ["My files"]);

    // Someone with no share learns nothing, not even that the file exists.
    // Her answer for ann's real file is the same, status and body, as for a made-up id.
    let r = place(&app, &ip, &work, &eve).await;
    assert!(r.status == 403 || r.status == 404, "eve: {} {}", r.status, r.json);
    no_leak(&r, "eve's refused place");
    let made_up: String = work.chars().map(|c| if c == '0' { '1' } else { '0' }).collect();
    let none = place(&app, &ip, &made_up, &eve).await;
    assert_eq!((r.status, &r.bytes), (none.status, &none.bytes), "eve can tell a real file from a made-up id");
    // A path for an id is a bad request; a stand-in (of ann's folder, or made up) is no file.
    for bad in ["..", "%2E%2E", "a.b"] {
        let r = place(&app, &ip, bad, &bob).await;
        assert_eq!(r.status, 400, "{bad}: {} {}", r.status, r.json);
    }
    let token = stand_in.split('/').next().unwrap().to_string();
    for foreign in [token.as_str(), "~nothing"] {
        let r = place(&app, &ip, &enc(foreign), &bob).await;
        assert!(r.status == 403 || r.status == 404, "{foreign}: {} {}", r.status, r.json);
        no_leak(&r, "a stand-in asked as a file");
        let r = place(&app, &ip, &enc(foreign), &eve).await;
        assert!(r.status == 403 || r.status == 404, "eve {foreign}: {} {}", r.status, r.json);
    }
}

/// Review M1 + L2: while ann moves `ann/Private` (a big move, as across disks), bob's place and
/// his sharing changes in `Holiday 2026` say the folder is busy without naming `Private`; ann,
/// in her own space, still gets the store's own words.
#[tokio::test]
async fn a_move_above_a_share_is_never_named_to_the_share() {
    use crate::store::job_test::{move_as_job, pause_next, resume_job, wait_job, wait_job_copying};
    let World { app, ip, ann, bob, beach, .. } = world().await;
    let list = send(&app, &ip, "GET", "/api/files", &bob, &[], vec![]).await;
    let stand_in = list.json["shared"]["folders"][0].as_str().unwrap_or_else(|| panic!("{}", list.json)).to_string();
    pause_next(&app.store);
    let job = move_as_job(&app.store, "folders/move?path=ann/Private&to=ann/Work");
    wait_job_copying(&app.store, &job);
    crate::listcache::changed();

    let r = place(&app, &ip, &beach, &bob).await;
    assert_eq!(r.status, 200, "{}", r.json);
    no_leak(&r, "bob's place while Private moves");
    assert_eq!(r.json["can_move"], json!(false), "{}", r.json);
    assert_eq!(r.json["why_not"], json!(crate::place::MOVING), "M1: bob's why_not while a folder above his share moves");

    let file = post(&app, &ip, &format!("/api/files/{beach}/sharing"), &bob, json!({"people": {"eve": "view"}})).await;
    assert_eq!(file.status, 409, "{}", file.json);
    no_leak(&file, "bob's refused file share");
    assert_eq!(file.json["error"], json!(crate::place::MOVING), "L2: the file sharing 409 for bob");
    let folder = post(&app, &ip, &format!("/api/folders/sharing?path={}", enc(&stand_in)), &bob, json!({"people": {"eve": "view"}})).await;
    assert_eq!(folder.status, 409, "{}", folder.json);
    no_leak(&folder, "bob's refused folder share");
    assert_eq!(folder.json["error"], json!(crate::place::MOVING), "L2: the folder sharing 409 for bob");

    // Ann's own space: the store's words, naming her own folder.
    let own = post(&app, &ip, &format!("/api/files/{beach}/sharing"), &ann, json!({"people": {"eve": "view"}})).await;
    assert_eq!(own.status, 409, "{}", own.json);
    assert!(own.json["error"].as_str().unwrap_or("").contains("Private"), "{}", own.json);
    let mine = place(&app, &ip, &beach, &ann).await;
    assert_eq!(mine.json["why_not"], json!(crate::place::MOVING), "{}", mine.json);
    resume_job(&job);
    wait_job(&app.store, &job);
}

/// Review L4 + L6: a server folder given to ada (change) and bob (view) is named as Drive lists
/// it; bob can't move from it.
#[tokio::test]
async fn place_in_a_given_server_folder() {
    let (app, ip, boss) = owned().await;
    let mut cookies = std::collections::HashMap::new();
    for n in ["ada", "bob"] {
        let pw = format!("{n}password");
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": n, "name": n, "password": pw})).await.status, 200);
        cookies.insert(n, cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": n, "password": pw})).await));
    }
    let root = "ada/starbase-mounts/Shared Stuff";
    let pics = format!("{root}/Pics");
    std::fs::create_dir_all(app.store.full(&pics)).unwrap();
    let file = format!("{pics}/Note.txt");
    std::fs::write(app.store.full(&file), b"hello").unwrap();
    crate::mounts::fake_mount(&app.store, root);
    crate::mounts::give_folder(&app.store, root, "change", "boss", Some("ada")).unwrap();
    crate::mounts::give_folder(&app.store, root, "view", "boss", Some("bob")).unwrap();
    let id = app.store.give_id(&file);
    // Drive lists it by its mounts::choices key, not the folder's own name ("Shared Stuff").
    let key = |who: &str| {
        let user = crate::auth::users(&app.store).into_iter().find(|u| u.username == who).unwrap();
        crate::mounts::choices(&app.store, &user).into_iter().find(|(_, p)| p.as_str() == root).map(|(k, _)| k).unwrap()
    };
    let (ada_key, bob_key) = (key("ada"), key("bob"));
    assert_ne!(ada_key, "Shared Stuff", "the test needs a key that differs from the folder's name");

    let r = place(&app, &ip, &id, &cookies["ada"]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(labels(&r), [ada_key.as_str(), "Pics"], "L6: ada's label");
    assert_eq!(r.json["can_move"], json!(true), "{}", r.json);
    let r = place(&app, &ip, &id, &cookies["bob"]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(labels(&r), [bob_key.as_str(), "Pics"], "L6: bob's label");
    assert_eq!(r.json["can_move"], json!(false), "a Can view server folder: {}", r.json);
    assert_eq!(r.json["why_not"], json!(crate::place::VIEW_ONLY));
}

/// Review L4: with sign-in off there is one space and nobody to hide anything from.
#[tokio::test]
async fn place_with_sign_in_off() {
    let app = crate::tests::app(false);
    let ip = "10.31.0.7".to_string();
    let r = send(&app, &ip, "POST", "/api/folders?path=&name=Work", "", &[], vec![]).await;
    assert!(r.status < 300, "{} {}", r.status, r.json);
    let up = send(&app, &ip, "POST", "/api/files?name=A.csv&as_is=1&folder=Work", "", &[], b"a\n".to_vec()).await;
    let id = up.json["id"].as_str().unwrap_or_else(|| panic!("{} {}", up.status, up.json)).to_string();
    let r = place(&app, &ip, &id, "").await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(labels(&r), ["My files", "Work"]);
    assert_eq!(r.json["can_move"], json!(true), "{}", r.json);
}

/// Review L4: inside a folder ann shared with the server's owner (card 265) the owner is like
/// anyone shared with: "Shared with me", never "Ann's files", and a viewer can't move.
#[tokio::test]
async fn the_owner_inside_a_share_sees_shared_with_me() {
    let World { app, ip, boss, ann, beach, .. } = world().await;
    let g = post(
        &app,
        &ip,
        &format!("/api/folders/sharing?path={}", enc("ann/Private/Holiday 2026")),
        &ann,
        json!({"people": {"bob": "edit", "boss": "view"}}),
    )
    .await;
    assert_eq!(g.status, 200, "{}", g.json);
    let r = place(&app, &ip, &beach, &boss).await;
    assert_eq!(r.status, 200, "{}", r.json);
    // The server owner gets real paths everywhere (no stand-ins, hidepath.rs), so no_leak does not apply;
    // what matters is the wording: "Shared with me", never "Ann's files", and no folder link on the heading.
    assert_eq!(labels(&r), ["Shared with me", "Holiday 2026"]);
    assert_eq!(r.json["crumbs"][0]["folder"], json!(null), "{}", r.json);
    assert_eq!(r.json["can_move"], json!(false), "{}", r.json);
}
