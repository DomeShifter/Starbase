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

/// Whether bob's list has a folder of this name.
async fn bob_has(w: &World, name: &str) -> bool {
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
        if how != "delete" {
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
        assert_ne!(did["id"], json!(id), "{how}: not that folder: {did}");
        assert!(!bob_has(&w, name).await, "{how}: bob was never given it");
        let new = did["id"].as_str().unwrap_or("").to_string();
        undo(&w, how, &did, &new).await;
        assert!(!bob_has(&w, "Old").await, "{how}: nor after Undo");
    }
}
