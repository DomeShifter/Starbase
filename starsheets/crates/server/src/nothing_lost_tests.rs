//! Cards 448, 505 and 447, through the real routes: a file replaced on purpose keeps what was there,
//! a file changed from outside in the instant of a save is not written over, and a server folder
//! that is back is not removed as a missing one.

use super::tests::{Got, cookie_of, owned, post, send};
use super::*;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

type Outside = Box<dyn FnOnce() + Send>;
static IN_THE_GAP: Mutex<Vec<(PathBuf, Outside)>> = Mutex::new(Vec::new());

/// Runs once, when the new bytes of `file` are on the disk beside it and are about to become it:
/// somebody else (Word, the sync) writes just then.
pub(crate) fn in_the_gap(file: &Path, outside: impl FnOnce() + Send + 'static) {
    IN_THE_GAP.lock().unwrap().push((file.to_path_buf(), Box::new(outside)));
}

/// Called by the store in that instant.
pub(crate) fn about_to_replace(file: &Path) {
    let found = {
        let mut waiting = IN_THE_GAP.lock().unwrap();
        waiting.iter().position(|(f, _)| f == file).map(|i| waiting.remove(i).1)
    };
    if let Some(outside) = found {
        outside();
    }
}

const THEIRS: &[u8] = b"written from outside, in the instant of the save";

/// [`THEIRS`] is written over `file` in the gap; the answer says whether that really happened.
pub(crate) fn theirs_in_the_gap(file: &Path) -> Arc<std::sync::atomic::AtomicBool> {
    let ran = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (said, at) = (ran.clone(), file.to_path_buf());
    in_the_gap(file, move || {
        std::fs::write(&at, THEIRS).unwrap();
        said.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    ran
}

pub(crate) fn assert_theirs_stands(file: &Path, ran: &std::sync::atomic::AtomicBool) {
    assert!(ran.load(std::sync::atomic::Ordering::SeqCst), "the outside write never happened: this test saw nothing");
    assert_eq!(std::fs::read(file).unwrap(), THEIRS, "the change from outside is still the file");
    let left: Vec<_> =
        std::fs::read_dir(file.parent().unwrap()).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "tmp")).collect();
    assert!(left.is_empty(), "nothing half-made is left: {left:?}");
}

struct Desk {
    app: Shared,
    ip: String,
    boss: String,
}

impl Desk {
    async fn new() -> Self {
        let (app, ip, boss) = owned().await;
        Self { app, ip, boss }
    }

    async fn make(&self, name: &str, body: &[u8]) -> (String, String) {
        let g = send(&self.app, &self.ip, "POST", &format!("/api/files?as_is=1&name={name}"), &self.boss, &[], body.to_vec()).await;
        assert_eq!(g.status, 201, "{:?}", g.json);
        (g.json["id"].as_str().unwrap().to_string(), version(&g))
    }

    async fn put(&self, who: &str, id: &str, from: &str, body: &[u8]) -> Got {
        send(&self.app, &self.ip, "PUT", &format!("/api/files/{id}"), who, &[("if-match", from)], body.to_vec()).await
    }

    async fn post(&self, uri: &str) -> Got {
        send(&self.app, &self.ip, "POST", uri, &self.boss, &[], vec![]).await
    }

    async fn get(&self, uri: &str) -> Got {
        send(&self.app, &self.ip, "GET", uri, &self.boss, &[], vec![]).await
    }

    fn at(&self, id: &str) -> PathBuf {
        self.app.store.full(&self.app.store.path_of(id).unwrap().unwrap())
    }

    /// The earlier versions, newest first: (name, what is in it).
    async fn kept(&self, id: &str) -> Vec<(String, Vec<u8>)> {
        let g = self.get(&format!("/api/files/{id}/history")).await;
        assert_eq!(g.status, 200);
        let mut out = Vec::new();
        for v in g.json["versions"].as_array().unwrap() {
            let v = v["v"].as_str().unwrap().to_string();
            let bytes = self.get(&format!("/api/files/{id}/versions/{v}")).await.bytes;
            out.push((v, bytes));
        }
        out
    }
}

fn version(g: &Got) -> String {
    g.json["version"].as_str().unwrap_or_default().to_string()
}

fn board(card: &str) -> Vec<u8> {
    json!({"columns": [{"name": "To do", "limit": null, "cards": [
        {"uid": 1, "title": card, "description": "", "label": "", "due": "", "checklist": []}
    ]}]})
    .to_string()
    .into_bytes()
}

// ---- Card 448 ----

#[tokio::test]
async fn a_new_version_over_a_board_keeps_the_board_that_was_there() {
    let d = Desk::new().await;
    for name in ["Plan.kanban", "Old.notes"] {
        let (id, v1) = d.make(name, &board("first")).await;
        // The app's own saves keep no version each: one per card moved would push the useful ones out.
        let saved = d.put(&d.boss, &id, &v1, &board("typed since")).await;
        assert_eq!(saved.status, 200, "{name}: {:?}", saved.json);
        assert!(d.kept(&id).await.is_empty(), "{name}: an ordinary save keeps none");
        let before = std::fs::read(d.at(&id)).unwrap();

        assert_eq!(d.put(&d.boss, &id, "*", &board("an older copy")).await.status, 200, "{name}");
        let kept = d.kept(&id).await;
        assert_eq!(kept.len(), 1, "{name}: what was there is kept");
        assert_eq!(kept[0].1, before, "{name}");

        // The same upload again (its answer was lost): nothing new to keep.
        assert_eq!(d.put(&d.boss, &id, "*", &board("an older copy")).await.status, 200, "{name}");
        assert_eq!(d.kept(&id).await.len(), 1, "{name}: no second version of the same upload");

        // And it can be put back.
        let back = d.post(&format!("/api/files/{id}/versions/{}/restore", kept[0].0)).await;
        assert_eq!(back.status, 200, "{name}: {:?}", back.json);
        assert_eq!(std::fs::read(d.at(&id)).unwrap(), before, "{name}: the newer cards are back");
    }
}

#[tokio::test]
async fn a_refused_upload_over_a_board_keeps_no_version() {
    let d = Desk::new().await;
    let (id, _) = d.make("Plan.kanban", &board("first")).await;
    let g = d.put(&d.boss, &id, "*", b"not a board").await;
    assert!(g.status >= 400, "{}", g.status);
    assert!(d.kept(&id).await.is_empty());
}

// ---- Card 505 ----

#[tokio::test]
async fn a_change_from_outside_in_the_instant_of_a_save_is_not_written_over() {
    let d = Desk::new().await;
    for name in ["Doc.docx", "Plan.kanban", "Big.bin"] {
        for replace in [false, true] {
            let (id, v1) = d.make(name, &board("first")).await;
            let file = d.at(&id);
            let ran = theirs_in_the_gap(&file);
            let g = d.put(&d.boss, &id, if replace { "*" } else { &v1 }, &board("mine")).await;
            assert_theirs_stands(&file, &ran);
            assert_eq!(g.status, 409, "{name}, replace {replace}: the page is told, and keeps its text: {:?}", g.json);
            assert_eq!(g.json["error"], "changed elsewhere");
            // Saving once more, knowing about it, works.
            if name == "Doc.docx" {
                let now = d.get(&format!("/api/files/{id}")).await;
                assert_eq!(now.bytes, THEIRS);
                assert_eq!(d.put(&d.boss, &id, "*", &board("mine")).await.status, 200);
                assert_eq!(d.kept(&id).await[0].1, THEIRS, "and theirs is an earlier version");
            }
        }
    }
}

#[tokio::test]
async fn putting_a_version_back_never_covers_a_change_from_outside() {
    let d = Desk::new().await;
    let (id, v1) = d.make("Doc.docx", b"one").await;
    assert_eq!(d.put(&d.boss, &id, &v1, b"second").await.status, 200);
    let old = d.kept(&id).await[0].0.clone();
    let file = d.at(&id);
    let ran = theirs_in_the_gap(&file);
    let g = d.post(&format!("/api/files/{id}/versions/{old}/restore")).await;
    assert_theirs_stands(&file, &ran);
    assert_eq!(g.status, 409, "{:?}", g.json);
    // Undisturbed it works.
    assert_eq!(d.post(&format!("/api/files/{id}/versions/{old}/restore")).await.status, 200);
    assert_eq!(std::fs::read(&file).unwrap(), b"one");
}

#[tokio::test]
async fn binning_a_card_never_covers_a_change_from_outside() {
    let d = Desk::new().await;
    let (id, _) = d.make("Plan.kanban", &board("first")).await;
    let file = d.at(&id);
    let ran = theirs_in_the_gap(&file);
    let g = d.post(&format!("/api/files/{id}/kanban/1/bin")).await;
    assert_theirs_stands(&file, &ran);
    assert_eq!(g.status, 409, "{:?}", g.json);
}

/// The hourly emptying of a board's Bin: the same instant.
#[tokio::test]
async fn emptying_old_cards_never_covers_a_change_from_outside() {
    let d = Desk::new().await;
    let old_card = json!({"columns": [], "bin": [
        {"uid": 1, "title": "old", "description": "", "label": "", "due": "", "checklist": [], "binned": "2020-01-01T00:00:00Z", "from": "To do"}
    ]})
    .to_string();
    let (id, _) = d.make("Plan.kanban", old_card.as_bytes()).await;
    let file = d.at(&id);
    // A board written in the last minutes waits for the next pass.
    let hours_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
    let set_old = || std::fs::File::options().write(true).open(&file).unwrap().set_modified(hours_ago).unwrap();
    set_old();
    let ran = theirs_in_the_gap(&file);
    assert_eq!(kanbanbin::purge_boards(&d.app.store, store::now() as i64), 0, "nothing was emptied");
    assert_theirs_stands(&file, &ran);
    // Undisturbed it empties.
    std::fs::write(&file, &old_card).unwrap();
    set_old();
    assert_eq!(kanbanbin::purge_boards(&d.app.store, store::now() as i64), 1);
}

/// Nothing changes for saves nobody disturbs: one after the other, sent twice, and by two people.
#[tokio::test]
async fn undisturbed_saves_are_neither_refused_nor_doubled() {
    let d = Desk::new().await;
    for u in ["ann", "bob"] {
        assert_eq!(
            post(&d.app, &d.ip, "/api/users", &d.boss, json!({"username": u, "name": u, "password": format!("{u}password1")})).await.status,
            200
        );
    }
    let bob = cookie_of(&post(&d.app, &d.ip, "/api/login", "", json!({"username": "bob", "password": "bobpassword1"})).await);
    for (name, versions) in [("Doc.docx", true), ("Plan.kanban", false)] {
        let (id, mut v) = d.make(name, &board("0")).await;
        let g = post(&d.app, &d.ip, &format!("/api/files/{id}/sharing"), &d.boss, json!({"people": {"bob": "edit"}})).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        for i in 1..=5 {
            let g = d.put(&d.boss, &id, &v, &board(&format!("save number {i}"))).await;
            assert_eq!(g.status, 200, "{name}, save {i}: {:?}", g.json);
            assert_ne!(version(&g), v);
            v = version(&g);
        }
        let kept = d.kept(&id).await.len();
        assert_eq!(kept > 0, versions, "{name}");
        // Bob saves; the first save of boss, sent again after its answer was lost, is refused as before.
        let old = v.clone();
        let g = d.put(&bob, &id, &v, &board("from bob")).await;
        assert_eq!(g.status, 200, "{name}: {:?}", g.json);
        let after_bob = d.kept(&id).await.len();
        assert_eq!(d.put(&d.boss, &id, &old, &board("from boss, late")).await.status, 409, "{name}");
        assert_eq!(d.kept(&id).await.len(), after_bob, "{name}: a refused save keeps no version");
        assert!(String::from_utf8(std::fs::read(d.at(&id)).unwrap()).unwrap().contains("from bob"), "{name}");
        // Having read bob's, boss saves again.
        assert_eq!(d.put(&d.boss, &id, &version(&g), &board("both")).await.status, 200, "{name}");
    }
}

// ---- Card 447 ----

#[tokio::test]
async fn a_folder_that_is_back_is_not_removed_as_a_missing_one() {
    use crate::sharing::{self, Item};
    let d = Desk::new().await;
    let store = &d.app.store;
    let folder = "boss/starbase-mounts/Media";
    std::fs::create_dir_all(store.full(folder)).unwrap();
    assert_eq!(post(&d.app, &d.ip, "/api/users", &d.boss, json!({"username": "ann", "name": "ann", "password": "annpassword1"})).await.status, 200);
    let link = |id: &str| crate::publiclink::describe(store, id)["on"] == true;
    let give = async || {
        let g = post(&d.app, &d.ip, "/api/server-folders", &d.boss, json!({"path": folder, "to": "boss", "access": "change"})).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        g.json["folders"][0].clone()
    };
    let remove = async |body: Value| send(&d.app, &d.ip, "DELETE", "/api/server-folders", &d.boss, &[], body.to_string().into_bytes()).await;
    let share = |name: &str| {
        let path = format!("{folder}/{name}");
        std::fs::write(store.full(&path), b"x").unwrap();
        let id = store.give_id(&path);
        sharing::update(store, Item::File(&id), &path, &json!({"people": {"ann": "view"}}), sharing::Role::Owner).unwrap();
        crate::publiclink::update(store, &id, &json!({"public": {"on": true}})).unwrap();
        id
    };

    // The list was read while the folder was away.
    assert_eq!(give().await["mounted"], false);
    let id = share("a.xlsx");
    let shared = |id: &str| sharing::get(store, Item::File(id)).is_shared();
    assert!(shared(&id) && link(&id));
    // It comes back; the page still says Missing, and Remove is pressed.
    mounts::fake_mount(store, folder);
    let g = remove(json!({"path": folder, "from": "boss", "missing": true})).await;
    assert!(shared(&id) && link(&id), "its shares and links still work");
    assert_eq!(g.status, 409, "{:?}", g.json);
    assert!(g.json["error"].as_str().unwrap().contains("is back"), "{:?}", g.json);
    let now = d.get("/api/server-folders").await.json["folders"][0].clone();
    assert_eq!((now["mounted"].clone(), now["accounts"].clone()), (json!(true), json!(["boss"])), "nobody lost it");

    // Taking somebody off a folder that is there (Share...) works as before.
    assert_eq!(remove(json!({"path": folder, "from": "boss"})).await.status, 200);
    assert!(!shared(&id) && !link(&id));
}

#[tokio::test]
async fn a_folder_that_is_still_missing_can_be_removed() {
    let d = Desk::new().await;
    let folder = "boss/starbase-mounts/Gone";
    std::fs::create_dir_all(d.app.store.full(folder)).unwrap();
    let g = post(&d.app, &d.ip, "/api/server-folders", &d.boss, json!({"path": folder, "to": "boss", "access": "change"})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let body = json!({"path": folder, "from": "boss", "missing": true}).to_string().into_bytes();
    let g = send(&d.app, &d.ip, "DELETE", "/api/server-folders", &d.boss, &[], body).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(g.json["folders"], json!([]));
}
