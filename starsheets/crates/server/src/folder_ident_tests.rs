//! Card 535: Delete, Rename, Move and Copy of a folder act on the folder the person chose. The
//! page sends that folder's id (from the file list it showed) with the path; when another folder
//! has taken the path since, the server refuses, names the folder and changes nothing. Everything
//! goes through the real routes, as the second person (bob, Can edit).

use serde_json::{Value, json};

use crate::Shared;
use crate::tests::{Got, cookie_of, owned, post, send};

pub(crate) fn enc(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

pub(crate) struct World {
    pub(crate) app: Shared,
    pub(crate) ip: String,
    pub(crate) ann: String,
    pub(crate) bob: String,
}

/// The four actions on the folder at `path`, each with where things go when it needs that.
fn actions(path: &str, to: &str) -> [(&'static str, String); 4] {
    let (p, to) = (enc(path), enc(to));
    [
        ("DELETE", format!("/api/folders?path={p}")),
        ("POST", format!("/api/folders/rename?path={p}&name=Bobs")),
        ("POST", format!("/api/folders/move?path={p}&to={to}")),
        ("POST", format!("/api/folders/copy?path={p}&to={to}")),
    ]
}

impl World {
    /// ann/Team (shared with bob, Can edit) holds Trip (with old.csv) and Other.
    pub(crate) async fn new() -> World {
        let (app, ip, boss) = owned().await;
        let mut who = Vec::new();
        for name in ["ann", "bob"] {
            let pw = format!("{name}{name}pass");
            let r = post(&app, &ip, "/api/users", &boss, json!({"username": name, "name": name, "password": pw})).await;
            assert_eq!(r.status, 200, "add {name}: {}", r.json);
            who.push(cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": name, "password": pw})).await));
        }
        let (bob, ann) = (who.pop().unwrap(), who.pop().unwrap());
        let w = World { app, ip, ann, bob };
        for (parent, name) in [("ann", "Team"), ("ann/Team", "Trip"), ("ann/Team", "Other")] {
            let r = w.ask(&w.ann, "POST", &format!("/api/folders?path={}&name={name}", enc(parent)), json!(null)).await;
            assert_eq!(r.status, 201, "{}", r.json);
        }
        std::fs::write(w.disk("ann/Team/Trip/old.csv"), b"old").unwrap();
        let share = json!({"people": {"bob": "edit"}});
        let r = w.ask(&w.ann, "POST", &format!("/api/folders/sharing?path={}", enc("ann/Team")), share).await;
        assert_eq!(r.status, 200, "{}", r.json);
        w
    }

    pub(crate) async fn ask(&self, who: &str, method: &str, uri: &str, body: Value) -> Got {
        send(&self.app, &self.ip, method, uri, who, &[], serde_json::to_vec(&body).unwrap()).await
    }

    pub(crate) fn disk(&self, path: &str) -> std::path::PathBuf {
        self.app.store.full(path)
    }

    /// The folder ending in `tail` in this person's own list: (path, id).
    async fn listed(&self, who: &str, tail: &str) -> (String, String) {
        let v = self.ask(who, "GET", "/api/files", json!(null)).await.json;
        let path = v["folders"].as_array().unwrap().iter().filter_map(Value::as_str).find(|p| p.ends_with(tail));
        let path = path.unwrap_or_else(|| panic!("{tail} is not listed: {v}")).to_string();
        let id = v["folder_info"][&path]["id"].as_str().unwrap_or("").to_string();
        assert!(!id.is_empty(), "{path} has no id: {v}");
        (path, id)
    }

    /// Ann renames Trip and makes another folder with the old name.
    async fn another_takes_the_name(&self) {
        let r = self.ask(&self.ann, "POST", &format!("/api/folders/rename?path={}&name=Mine", enc("ann/Team/Trip")), json!(null)).await;
        assert_eq!(r.status, 200, "{}", r.json);
        let r = self.ask(&self.ann, "POST", &format!("/api/folders?path={}&name=Trip", enc("ann/Team")), json!(null)).await;
        assert_eq!(r.status, 201, "{}", r.json);
        std::fs::write(self.disk("ann/Team/Trip/new.csv"), b"new").unwrap();
    }

    /// What lies in ann/Team, two levels deep.
    fn tree(&self) -> Vec<String> {
        let names = |p: &std::path::Path| -> Vec<String> {
            let all = std::fs::read_dir(p).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned());
            all.filter(|n| !n.starts_with('.')).collect()
        };
        let top = self.disk("ann/Team");
        let mut out: Vec<String> = names(&top)
            .into_iter()
            .flat_map(|n| names(&top.join(&n)).into_iter().map(|x| format!("{n}/{x}")).chain([n.clone()]).collect::<Vec<_>>())
            .collect();
        out.sort();
        out
    }
}

#[tokio::test]
async fn every_folder_action_refuses_another_folder_with_the_chosen_ones_name() {
    let w = World::new().await;
    let (path, chosen) = w.listed(&w.bob, "/Trip").await;
    let (other, _) = w.listed(&w.bob, "/Other").await;
    w.another_takes_the_name().await;
    let before = w.tree();
    assert_eq!(before, ["Mine", "Mine/old.csv", "Other", "Trip", "Trip/new.csv"]);
    for (method, url) in actions(&path, &other) {
        let r = w.ask(&w.bob, method, &format!("{url}&id={chosen}"), json!(null)).await;
        assert_eq!(r.status, 409, "{method} {url}: {}", r.json);
        assert!(r.json["error"].as_str().unwrap_or("").contains("\u{201c}Trip\u{201d}"), "{method} {url} names the folder: {}", r.json);
        assert!(!String::from_utf8_lossy(&r.bytes).contains("ann/"), "no path of ann's in the answer: {}", r.json);
        assert_eq!(w.tree(), before, "{method} {url}: nothing changed");
    }
}

#[tokio::test]
async fn every_folder_action_works_with_the_right_id_and_from_an_older_tab_without_one() {
    for with_id in [true, false] {
        for k in 0..4 {
            let w = World::new().await;
            let (path, id) = w.listed(&w.bob, "/Trip").await;
            let (other, _) = w.listed(&w.bob, "/Other").await;
            let (method, url) = actions(&path, &other)[k].clone();
            let url = if with_id { format!("{url}&id={id}") } else { url };
            let r = w.ask(&w.bob, method, &url, json!(null)).await;
            assert_eq!(r.status, 200, "{method} {url}: {}", r.json);
            let want: &[&str] = match k {
                0 => &["Other"],
                1 => &["Bobs", "Bobs/old.csv", "Other"],
                2 => &["Other", "Other/Trip"],
                _ => &["Other", "Other/Trip", "Trip", "Trip/old.csv"],
            };
            assert_eq!(w.tree(), want, "{method} {url}");
        }
    }
}

/// The records of the ids can't be read: an action that names an id does nothing.
#[tokio::test]
async fn an_unreadable_id_record_refuses_every_folder_action() {
    let w = World::new().await;
    let (path, id) = w.listed(&w.bob, "/Trip").await;
    let (other, _) = w.listed(&w.bob, "/Other").await;
    let before = w.tree();
    let record = w.app.store.meta().join("folders.json");
    for (method, url) in actions(&path, &other) {
        crate::store::forget_kept(&record);
        crate::store::fail_read_anywhere(&record, 0);
        let r = w.ask(&w.bob, method, &format!("{url}&id={id}"), json!(null)).await;
        assert!(crate::store::end_fail_anywhere(&record), "control: the read did fail");
        assert!(r.status >= 400, "{method} {url}: {} {}", r.status, r.json);
        assert_eq!(w.tree(), before, "{method} {url}: nothing changed");
    }
}

/// The page can act on a folder it has just made before the next list comes: the answer has its id.
#[tokio::test]
async fn a_new_folder_answers_with_the_id_the_list_gives_it() {
    let w = World::new().await;
    let r = w.ask(&w.ann, "POST", &format!("/api/folders?path={}&name=Fresh", enc("ann")), json!(null)).await;
    let (_, id) = w.listed(&w.ann, "ann/Fresh").await;
    assert_eq!(r.json["id"], json!(id), "{}", r.json);
}

/// A list made just before another folder took the name still gives the id of the folder it shows.
#[tokio::test]
async fn a_list_gives_the_ids_of_the_folders_it_shows() {
    let w = World::new().await;
    let me = crate::auth::users(&w.app.store).into_iter().find(|u| u.username == "ann").unwrap();
    let list = json!({"files": [], "folders": ["ann/Team/Trip"], "folder_ids": {"ann/Team/Trip": "idofthelist"}});
    let p = ["files".to_string()];
    let Ok(crate::store::Reply::Json(v, _)) = crate::after_files(&w.app, &me, "GET", &p, Ok(crate::store::Reply::Json(list, 200))) else {
        panic!("a list")
    };
    assert_eq!(v["folder_info"]["ann/Team/Trip"]["id"], "idofthelist", "{v}");
}

pub(crate) const LINKED: &str = "boss/starbase-mounts/Archive";

/// A server folder linked in Settings (read one level at a time, never walked) with Set and Keep,
/// whose ids are `set` and `keep`: (the app, the address, the owner's cookie).
pub(crate) async fn linked(set: &str, keep: &str) -> (Shared, String, String) {
    let (app, ip, boss) = owned().await;
    for d in ["Set", "Keep"] {
        std::fs::create_dir_all(app.store.full(&format!("{LINKED}/{d}"))).unwrap();
    }
    let me = crate::auth::users(&app.store).into_iter().find(|u| u.username == "boss").unwrap();
    let key = crate::mounts::account_key(&app.store, &me).unwrap();
    app.store.save_json(&app.store.meta().join("mounts.json"), &json!({ key: { "archive": LINKED } })).unwrap();
    crate::mounts::fake_mount(&app.store, LINKED);
    let body = json!({"path": LINKED}).to_string().into_bytes();
    let r = send(&app, &ip, "POST", "/api/library-paths/drive", &boss, &[("Content-Type", "application/json")], body).await;
    assert_eq!(r.status, 200, "{}", r.json);
    put_ids(&app, &[(set, "Set"), (keep, "Keep")]);
    (app, ip, boss)
}

/// Adds these ids for folders in the linked folder to the record.
fn put_ids(app: &Shared, ids: &[(&str, &str)]) {
    let record = app.store.meta().join("folders.json");
    let mut all = app.store.load_json(&record);
    for (id, name) in ids {
        all.insert((*id).into(), json!(format!("{LINKED}/{name}")));
    }
    app.store.save_json(&record, &Value::Object(all)).unwrap();
    crate::store::forget_kept(&record);
}

/// The id the linked folder's listing gives for `name`.
pub(crate) async fn linked_id(app: &Shared, ip: &str, boss: &str, name: &str) -> String {
    let list = send(app, ip, "GET", &format!("/api/files?folder={}", enc(LINKED)), boss, &[], vec![]).await.json;
    list["folder_info"][format!("{LINKED}/{name}")]["id"].as_str().unwrap_or("").to_string()
}

/// A folder there that went outside Starbase leaves its id in the record. Where two ids have one
/// path, the id the list gives works: else that folder could never be changed again.
#[tokio::test]
async fn a_linked_folder_with_an_old_id_left_at_its_path_can_still_be_changed() {
    for left in ["00left", "zzleft"] {
        for k in 0..4 {
            let (app, ip, boss) = linked("set1", "keep1").await;
            put_ids(&app, &[(left, "Set")]);
            let id = linked_id(&app, &ip, &boss, "Set").await;
            assert!(["set1", left].contains(&id.as_str()), "control: one of the two: {id}");
            let (method, url) = actions(&format!("{LINKED}/Set"), &format!("{LINKED}/Keep"))[k].clone();
            let r = send(&app, &ip, method, &format!("{url}&id={id}"), &boss, &[], vec![]).await;
            assert_eq!(r.status, 200, "{left}: {method} {url} with the listed id {id}: {}", r.json);
        }
    }
}

/// Set goes outside Starbase and Keep is renamed to Set: the old Set's id is not Keep's, and Undo
/// of the rename still finds Keep.
#[tokio::test]
async fn a_folder_renamed_to_a_gone_ones_name_keeps_only_its_own_id() {
    for (set, keep) in [("00set", "zzkeep"), ("zzset", "00keep")] {
        let (app, ip, boss) = linked(set, keep).await;
        std::fs::remove_dir(app.store.full(&format!("{LINKED}/Set"))).unwrap();
        let ask = async |method: &str, uri: &str| send(&app, &ip, method, uri, &boss, &[], vec![]).await;
        let r = ask("POST", &format!("/api/folders/rename?path={}&name=Set&id={keep}", enc(&format!("{LINKED}/Keep")))).await;
        assert_eq!((r.status, &r.json["id"]), (200, &json!(keep)), "{}", r.json);
        assert_eq!(linked_id(&app, &ip, &boss, "Set").await, keep);
        let now = enc(&format!("{LINKED}/Set"));
        let r = ask("DELETE", &format!("/api/folders?path={now}&id={set}")).await;
        assert_eq!(r.status, 409, "the gone folder's id: {}", r.json);
        assert!(app.store.full(&format!("{LINKED}/Set")).is_dir(), "nothing went");
        let r = ask("POST", &format!("/api/folders/rename?path={now}&name=Keep&exact=1&id={keep}")).await;
        assert_eq!(r.status, 200, "Undo: {}", r.json);
    }
}

/// Inside a server folder linked in Settings (read one level at a time, never walked) the id the
/// listing gives works for every action, and so does none; another folder's id is refused.
#[tokio::test]
async fn folders_inside_a_linked_server_folder_keep_working() {
    for k in 0..4 {
        let (app, ip, boss) = owned().await;
        let top = "boss/starbase-mounts/Archive";
        for d in ["Set", "Keep"] {
            std::fs::create_dir_all(app.store.full(&format!("{top}/{d}"))).unwrap();
        }
        let me = crate::auth::users(&app.store).into_iter().find(|u| u.username == "boss").unwrap();
        let key = crate::mounts::account_key(&app.store, &me).unwrap();
        app.store.save_json(&app.store.meta().join("mounts.json"), &json!({ key: { "archive": top } })).unwrap();
        crate::mounts::fake_mount(&app.store, top);
        let ask = async |method: &str, uri: &str| send(&app, &ip, method, uri, &boss, &[], vec![]).await;
        let r = send(
            &app,
            &ip,
            "POST",
            "/api/library-paths/drive",
            &boss,
            &[("Content-Type", "application/json")],
            json!({"path": top}).to_string().into_bytes(),
        )
        .await;
        assert_eq!(r.status, 200, "{}", r.json);
        let list = ask("GET", &format!("/api/files?folder={}", enc(top))).await.json;
        let id = |name: &str| list["folder_info"][format!("{top}/{name}")]["id"].as_str().unwrap_or("").to_string();
        assert!(!id("Set").is_empty() && !id("Keep").is_empty(), "the very first listing gives the ids: {list}");
        let (method, url) = actions(&format!("{top}/Set"), &format!("{top}/Keep"))[k].clone();
        let r = ask(method, &format!("{url}&id={}", id("Keep"))).await;
        assert_eq!(r.status, 409, "{method} {url} with another folder's id: {}", r.json);
        let r = ask(method, &format!("{url}&id={}", id("Set"))).await;
        assert_eq!(r.status, 200, "{method} {url}: {}", r.json);
    }
}

/// Card 471: who has a folder is asked and changed with its id too. Another folder with the chosen
/// one's name keeps its people, and the page is not shown them as the chosen folder's.
#[tokio::test]
async fn sharing_refuses_another_folder_with_the_chosen_ones_name() {
    let w = World::new().await;
    let (path, chosen) = w.listed(&w.ann, "/Trip").await;
    w.another_takes_the_name().await;
    let url = format!("/api/folders/sharing?path={}", enc(&path));
    let r = w.ask(&w.ann, "POST", &url, json!({"people": {"bob": "view"}, "link": "view"})).await;
    assert_eq!(r.status, 200, "an older tab sends no id: {}", r.json);
    let stop = json!({"people": {}, "everyone": "remove", "link": "none", "public": {"on": false}});
    for (method, body) in [("POST", &stop), ("GET", &Value::Null)] {
        let r = w.ask(&w.ann, method, &format!("{url}&id={chosen}"), body.clone()).await;
        assert_eq!(r.status, 409, "{method}: {}", r.json);
        assert!(r.json["error"].as_str().unwrap_or("").contains("\u{201c}Trip\u{201d}"), "{method} names the folder: {}", r.json);
    }
    let (_, id) = w.listed(&w.ann, "/Trip").await;
    let right = format!("{url}&id={id}");
    let r = w.ask(&w.ann, "GET", &right, json!(null)).await;
    assert_eq!((r.status, &r.json["link"]), (200, &json!("view")), "nothing changed: {}", r.json);
    // Control: with its own id it stops.
    assert_eq!(w.ask(&w.ann, "POST", &right, stop).await.status, 200);
    assert_eq!(w.ask(&w.ann, "GET", &right, json!(null)).await.json["link"], "none");
    // Someone who can't see the folder is told nothing by the id.
    let r = w.ask(&w.bob, "GET", &format!("/api/folders/sharing?path=ann%2FNowhere&id={chosen}"), json!(null)).await;
    assert_eq!(r.status, 404, "{}", r.json);
}

/// Card 616: a linked folder's listing gives the folders' own dates too.
#[tokio::test]
async fn a_linked_folders_listing_gives_the_folders_own_dates() {
    let (app, ip, boss) = linked("set1", "keep1").await;
    crate::store::file_list_tests::date_folder(&app.store.full(&format!("{LINKED}/Set")), 1_600_000_003);
    let list = send(&app, &ip, "GET", &format!("/api/files?folder={}", enc(LINKED)), &boss, &[], vec![]).await;
    assert_eq!(list.json["folder_info"][format!("{LINKED}/Set")]["modified"], 1_600_000_003, "{}", list.json);
    assert!(list.json.get("folder_dates").is_none());
}
