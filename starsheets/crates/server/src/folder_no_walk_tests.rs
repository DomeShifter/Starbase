//! Card 364: Rename, Move and Delete of a folder take its id from the saved record instead of reading
//! the whole tree. A storage that is away for a moment must cost nobody a share by it, and give
//! nobody one. Through the real routes, looked at by bob.

use serde_json::{Value, json};
use std::time::Duration;

use crate::folder_ident_tests::{World, enc};

async fn ok(w: &World, method: &str, uri: &str, body: Value) -> Value {
    let r = w.ask(&w.ann, method, uri, body).await;
    assert!(r.status < 300, "{method} {uri}: {} {}", r.status, r.json);
    r.json
}

/// Whether bob's list has a folder of this name, read now: a kept list knows nothing of what these
/// tests change on the disk by hand.
async fn bob_has(w: &World, name: &str) -> bool {
    crate::listcache::changed();
    let v = w.ask(&w.bob, "GET", "/api/files", json!(null)).await.json;
    v["folders"].as_array().unwrap().iter().filter_map(Value::as_str).any(|p| p.rsplit('/').next() == Some(name))
}

/// The id on record for `path`, held or not.
fn id_at(w: &World, path: &str) -> String {
    let all = w.app.store.load_json(&w.app.store.meta().join("folders.json"));
    all.iter().find(|(_, p)| *p == path).map(|(id, _)| id.clone()).unwrap_or_default()
}

/// Whether anything is on the list of what is away.
fn held(w: &World) -> bool {
    !w.app.store.load_json(&w.app.store.meta().join("missing.json")).is_empty()
}

/// ann/Nas holds only Old, shared with bob. Returns Old's id.
async fn nas() -> (World, String) {
    let w = World::new().await;
    for (parent, name) in [("ann", "Nas"), ("ann/Nas", "Old")] {
        ok(&w, "POST", &format!("/api/folders?path={}&name={name}", enc(parent)), json!(null)).await;
    }
    let old = enc("ann/Nas/Old");
    ok(&w, "POST", &format!("/api/folders/sharing?path={old}"), json!({"people": {"bob": "edit"}})).await;
    assert!(bob_has(&w, "Old").await, "control: shared with bob");
    let id = id_at(&w, "ann/Nas/Old");
    assert!(!id.is_empty());
    (w, id)
}

/// Each action on ann/Nas/Old: (what it answered, the folder's name now).
async fn act(w: &World, how: &str) -> (Value, &'static str) {
    let p = enc("ann/Nas/Old");
    match how {
        "rename" => (ok(w, "POST", &format!("/api/folders/rename?path={p}&name=New"), json!(null)).await, "New"),
        "move" => (ok(w, "POST", &format!("/api/folders/move?path={p}&to={}", enc("ann")), json!(null)).await, "Old"),
        _ => (ok(w, "DELETE", &format!("/api/folders?path={p}"), json!(null)).await, "Old"),
    }
}

async fn undo(w: &World, how: &str, did: &Value, id: &str) {
    let at = enc(did["path"].as_str().unwrap_or(""));
    let uri = match how {
        "rename" => format!("/api/folders/rename?path={at}&name=Old&exact=1&id={id}"),
        "move" => format!("/api/folders/move?path={at}&to={}&as=Old&id={id}", enc("ann/Nas")),
        _ => format!("/api/bin/restore?name={}", enc(did["bin"].as_str().unwrap())),
    };
    ok(w, "POST", &uri, json!(null)).await;
}

/// What the Bin has on record for the folder this delete put there.
fn binned(w: &World, did: &Value) -> String {
    let all = w.app.store.load_json(&w.app.store.meta().join("bin.json"));
    let item = &all[&format!("ann/{}", did["bin"].as_str().unwrap())];
    assert!(item["folders"].is_object(), "control: its ids are on record: {item}");
    item.to_string()
}

/// The storage was away while somebody looked, and is back; the first thing done after that is the
/// action, before any list. The folder keeps its id and bob his share, also after Undo.
#[tokio::test]
async fn a_folder_back_from_a_storage_that_was_away_keeps_its_share() {
    for how in ["rename", "move", "delete"] {
        let (w, id) = nas().await;
        let away = w.app.store.root.with_extension("away");
        std::fs::rename(w.disk("ann/Nas"), &away).unwrap();
        std::fs::create_dir(w.disk("ann/Nas")).unwrap();
        assert!(!bob_has(&w, "Old").await, "control: it is away");
        assert!(held(&w), "control: its id is held");
        std::fs::remove_dir(w.disk("ann/Nas")).unwrap();
        std::fs::rename(&away, w.disk("ann/Nas")).unwrap();
        let (did, name) = act(&w, how).await;
        if how == "delete" {
            assert!(binned(&w, &did).contains(&id), "the Bin keeps its id for the Undo");
        } else {
            assert_eq!(did["id"], json!(id), "{how}: the same folder: {did}");
            assert!(bob_has(&w, name).await, "{how}: bob still has it");
        }
        undo(&w, how, &did, &id).await;
        assert!(bob_has(&w, "Old").await, "{how}: and after Undo");
        assert_eq!(id_at(&w, "ann/Nas/Old"), id, "{how}");
    }
}

/// While it is away somebody puts another folder in its place on the disk. The action on that one
/// gives bob nothing: the held id and its share are not that folder's.
#[tokio::test]
async fn a_folder_put_in_the_place_of_one_that_is_away_has_not_its_share() {
    for how in ["rename", "move", "delete"] {
        let (w, id) = nas().await;
        std::fs::remove_dir(w.disk("ann/Nas/Old")).unwrap();
        assert!(!bob_has(&w, "Old").await, "control: it is away");
        assert!(held(&w), "control: its id is held");
        // Clearly later than when it was seen missing.
        tokio::time::sleep(Duration::from_millis(60)).await;
        std::fs::create_dir(w.disk("ann/Nas/Old")).unwrap();
        std::fs::write(w.disk("ann/Nas/Old/secret.csv"), b"secret").unwrap();
        let (did, name) = act(&w, how).await;
        let new = did["id"].as_str().unwrap_or("").to_string();
        if how == "delete" {
            assert!(!binned(&w, &did).contains(&id), "the Bin has not that folder's id for it");
        } else {
            assert!(!new.is_empty() && new != id, "{how}: not that folder: {did}");
            assert!(!bob_has(&w, name).await, "{how}: bob was never given it");
        }
        undo(&w, how, &did, &new).await;
        assert!(!bob_has(&w, "Old").await, "{how}: nor after Undo");
    }
}

/// The page asks for the list again after each folder action. That list is read anew, never the one
/// kept from before: the id of a subfolder removed on the disk goes with it, and a subfolder made
/// there again later has a new one.
#[tokio::test]
async fn the_list_after_a_folder_action_brings_ids_of_subfolders_in_line() {
    for (how, now) in [("rename", "ann/Crew"), ("move", "ann/Into/Team")] {
        let w = World::new().await;
        ok(&w, "POST", &format!("/api/folders?path={}&name=Into", enc("ann")), json!(null)).await;
        let was = id_at(&w, "ann/Team/Trip");
        assert!(!was.is_empty(), "control: it has an id");
        let known = |id: &str| w.app.store.load_json(&w.app.store.meta().join("folders.json")).contains_key(id);
        // Kept for ann from here on, with the subfolder in it.
        ok(&w, "GET", "/api/files", json!(null)).await;
        std::fs::remove_dir_all(w.disk("ann/Team/Trip")).unwrap();

        let before = crate::listcache::changes_here();
        let p = enc("ann/Team");
        let uri = match how {
            "rename" => format!("/api/folders/rename?path={p}&name=Crew"),
            _ => format!("/api/folders/move?path={p}&to={}", enc("ann/Into")),
        };
        ok(&w, "POST", &uri, json!(null)).await;
        assert!(crate::listcache::changes_here() > before, "{how}: no list from before it is used again");
        let list = ok(&w, "GET", "/api/files", json!(null)).await;
        let has = |v: &Value, path: &str| v["folders"].as_array().unwrap().iter().any(|p| p == path);
        assert!(has(&list, now) && !has(&list, &format!("{now}/Trip")), "{how}: as it is on the disk: {list}");
        assert!(!known(&was), "{how}: the id went with the subfolder");

        std::fs::create_dir(w.disk(&format!("{now}/Trip"))).unwrap();
        // Made on the disk, so only the next list that is read anew knows it.
        crate::listcache::changed();
        ok(&w, "GET", "/api/files", json!(null)).await;
        let new = id_at(&w, &format!("{now}/Trip"));
        assert!(!new.is_empty() && new != was, "{how}: a new id, not {was}: {new}");
    }
}

/// In a shared drive: a folder made there and one put in on the disk just now. Each keeps its one id
/// through the action and its Undo.
#[tokio::test]
async fn a_folder_in_a_shared_drive() {
    let w = World::new().await;
    let drive = ok(&w, "POST", "/api/drives", json!({"name": "Plans"})).await["id"].as_str().unwrap().to_string();
    let top = format!("+{drive}");
    ok(&w, "POST", &format!("/api/folders?path={}&name=Made", enc(&top)), json!(null)).await;
    ok(&w, "POST", &format!("/api/folders?path={}&name=Into", enc(&top)), json!(null)).await;
    let version = ok(&w, "GET", &format!("/api/drives/{drive}"), json!(null)).await["version"].clone();
    let members = json!({"members": [["ann", "manager"], ["bob", "editor"]], "version": version});
    ok(&w, "PUT", &format!("/api/drives/{drive}/members"), members).await;
    for name in ["Made", "Hand"] {
        let at = format!("{top}/{name}");
        if name == "Hand" {
            std::fs::create_dir(w.disk(&at)).unwrap();
        }
        std::fs::write(w.disk(&at).join("a.csv"), b"a").unwrap();
        let was = id_at(&w, &at);
        assert_eq!(was.is_empty(), name == "Hand", "control: only the one made in Starbase has an id");
        let did = ok(&w, "POST", &format!("/api/folders/rename?path={}&name=New", enc(&at)), json!(null)).await;
        let id = did["id"].as_str().unwrap().to_string();
        assert!(!id.is_empty() && (was.is_empty() || was == id), "{name}: {did}");
        assert_eq!(id_at(&w, &format!("{top}/New")), id, "{name}: renamed");
        ok(&w, "POST", &format!("/api/folders/rename?path={}&name={name}&exact=1&id={id}", enc(&format!("{top}/New"))), json!(null)).await;
        let uri = format!("/api/folders/move?path={}&to={}&id={id}", enc(&at), enc(&format!("{top}/Into")));
        ok(&w, "POST", &uri, json!(null)).await;
        assert_eq!(id_at(&w, &format!("{top}/Into/{name}")), id, "{name}: moved");
        let uri = format!("/api/folders/move?path={}&to={}&as={name}&id={id}", enc(&format!("{top}/Into/{name}")), enc(&top));
        ok(&w, "POST", &uri, json!(null)).await;
        let did = ok(&w, "DELETE", &format!("/api/folders?path={}&id={id}", enc(&at)), json!(null)).await;
        assert!(!w.disk(&at).exists(), "{name}: in the Bin");
        let uri = format!("/api/bin/restore?drive={drive}&name={}", enc(did["bin"].as_str().unwrap()));
        ok(&w, "POST", &uri, json!(null)).await;
        assert!(w.disk(&at).join("a.csv").is_file(), "{name}: back");
        ok(&w, "GET", "/api/files", json!(null)).await;
        assert_eq!(id_at(&w, &at), id, "{name}: the same id after all of it, and a list");
        assert!(bob_has(&w, name).await, "{name}: a member sees it");
    }
}
