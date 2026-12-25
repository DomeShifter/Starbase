//! Card 535: a folder made new in Starbase (New folder, Copy) or put at a free place (Rename, Move)
//! never has the access of an earlier folder at that path, which went outside Starbase (on the disk
//! or over the network share); neither has anything in it. A folder that is only away for a moment
//! keeps its id and so its sharing. Through the real routes, looked at by bob.

use serde_json::{Value, json};

use crate::folder_ident_tests::{LINKED, World, enc, linked, linked_id};
use crate::tests::{Got, send};

impl World {
    async fn ok(&self, who: &str, method: &str, uri: &str, body: Value) -> Got {
        let r = self.ask(who, method, uri, body).await;
        assert!(r.status < 300, "{method} {uri}: {} {}", r.status, r.json);
        r
    }

    /// The names of all bob can see: folders, and files as "file name".
    async fn bob_sees(&self) -> Vec<String> {
        let v = self.ok(&self.bob, "GET", "/api/files", json!(null)).await.json;
        let folders = v["folders"].as_array().unwrap().iter().filter_map(Value::as_str).map(|p| p.rsplit('/').next().unwrap().to_string());
        let files = v["files"].as_array().unwrap().iter().map(|f| format!("file {}", f["name"].as_str().unwrap()));
        let mut all: Vec<String> = folders.chain(files).filter(|n| !["bob", "Team", "Trip", "Other", "file old.csv"].contains(&n.as_str())).collect();
        all.sort();
        all
    }

    async fn upload(&self, folder: &str, name: &str) -> String {
        let r =
            send(&self.app, &self.ip, "POST", &format!("/api/files?name={name}&as_is=1&folder={}", enc(folder)), &self.ann, &[], b"a,b\n".to_vec())
                .await;
        assert_eq!(r.status, 201, "{}", r.json);
        r.json["id"].as_str().unwrap().to_string()
    }

    async fn share_folder(&self, path: &str) {
        self.ok(&self.ann, "POST", &format!("/api/folders/sharing?path={}", enc(path)), json!({"people": {"bob": "edit"}})).await;
    }

    async fn new_folder(&self, parent: &str, name: &str) -> Got {
        self.ok(&self.ann, "POST", &format!("/api/folders?path={}&name={}", enc(parent), enc(name)), json!(null)).await
    }

    /// The id the saved record has for `path`.
    fn id_at(&self, path: &str) -> Vec<String> {
        self.app.store.folder_index().iter().filter(|(_, p)| *p == path).map(|(id, _)| id.clone()).collect()
    }

    async fn people(&self, path: &str) -> Value {
        self.ok(&self.ann, "GET", &format!("/api/folders/sharing?path={}", enc(path)), json!(null)).await.json["people"].clone()
    }
}

/// ann/Box holds Old (with Sub and x.csv) and Stays. Old, Sub and x.csv are each shared with bob. Then
/// Old is removed on the disk. Returns the ids of Old and x.csv.
async fn old_removed_outside() -> (World, String, String) {
    let w = World::new().await;
    for (parent, name) in [("ann", "Box"), ("ann/Box", "Stays"), ("ann/Box", "Old"), ("ann/Box/Old", "Sub")] {
        w.new_folder(parent, name).await;
    }
    let x = w.upload("ann/Box/Old", "x.csv").await;
    w.share_folder("ann/Box/Old").await;
    w.share_folder("ann/Box/Old/Sub").await;
    w.ok(&w.ann, "POST", &format!("/api/files/{x}/sharing"), json!({"people": {"bob": "edit"}})).await;
    assert_eq!(w.bob_sees().await, ["Old", "Sub", "file x.csv"], "control: bob sees what is shared with him");
    let old = w.id_at("ann/Box/Old").pop().unwrap();
    std::fs::remove_dir_all(w.disk("ann/Box/Old")).unwrap();
    (w, old, x)
}

/// Nothing of the folder now at ann/Box/Old reaches bob, by its list, its record or the old ids.
async fn bob_has_nothing(w: &World, how: &str, old: &str, x: &str) {
    assert!(w.disk("ann/Box/Old").is_dir(), "{how}: control: the folder is there");
    for look in ["at once", "after another list"] {
        assert_eq!(w.bob_sees().await, Vec::<String>::new(), "{how}, {look}: bob sees nothing of the new folder");
        w.ok(&w.ann, "GET", "/api/files", json!(null)).await;
    }
    let ids = w.id_at("ann/Box/Old");
    assert!(ids.len() == 1 && ids[0] != old, "{how}: its own id, only that one: {ids:?}, the old one's was {old}");
    for path in ["ann/Box/Old", "ann/Box/Old/Sub"] {
        assert!(!w.people(path).await.to_string().contains("bob"), "{how}: {path} is not shared with bob");
    }
    let r = w.ask(&w.bob, "GET", &format!("/api/files/{x}"), json!(null)).await;
    assert!(r.status >= 400, "{how}: the old file's id opens nothing: {}", r.status);
}

#[tokio::test]
async fn a_new_folder_never_has_the_access_of_the_one_removed_outside() {
    let (w, old, x) = old_removed_outside().await;
    let made = w.new_folder("ann/Box", "Old").await;
    assert_eq!(made.json["path"], "ann/Box/Old");
    assert_ne!(made.json["id"], json!(old), "the answer has the new folder's own id");
    w.new_folder("ann/Box/Old", "Sub").await;
    w.upload("ann/Box/Old", "x.csv").await;
    bob_has_nothing(&w, "New folder", &old, &x).await;
}

/// Put in over the network share after New folder: found by the next list, not by an upload.
#[tokio::test]
async fn what_is_put_into_a_new_folder_outside_starbase_is_not_shared_either() {
    let (w, old, x) = old_removed_outside().await;
    w.new_folder("ann/Box", "Old").await;
    std::fs::create_dir(w.disk("ann/Box/Old/Sub")).unwrap();
    std::fs::write(w.disk("ann/Box/Old/x.csv"), b"secret").unwrap();
    bob_has_nothing(&w, "New folder, filled outside", &old, &x).await;
}

/// A copy (at once, or as a job), a move and a rename to the gone folder's place: bob was never given
/// those folders.
#[tokio::test]
async fn a_folder_copied_moved_or_renamed_to_that_place_has_not_its_access() {
    for how in ["copy", "copy as a job", "move", "rename"] {
        let (w, old, x) = old_removed_outside().await;
        let from = if how == "rename" { "ann/Box/Mine" } else { "ann/Src/Old" };
        std::fs::create_dir_all(w.disk(from).join("Sub")).unwrap();
        std::fs::write(w.disk(from).join("x.csv"), b"secret").unwrap();
        for n in 0..if how == "copy as a job" { 210 } else { 0 } {
            std::fs::write(w.disk(from).join(format!("n{n}.txt")), b"n").unwrap();
        }
        let (p, to) = (enc(from), enc("ann/Box"));
        let uri = match how {
            "rename" => format!("/api/folders/rename?path={p}&name=Old"),
            "move" => format!("/api/folders/move?path={p}&to={to}"),
            _ => format!("/api/folders/copy?path={p}&to={to}"),
        };
        let r = w.ok(&w.ann, "POST", &uri, json!(null)).await;
        assert_eq!(r.json["path"], "ann/Box/Old", "{how}");
        assert_eq!(r.json["job"].is_string(), how == "copy as a job", "control: {how}: {}", r.json);
        for _ in 0..500 {
            let open = w.app.store.load_transfers().values().any(|t| t["state"] != "closed");
            if !open {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        bob_has_nothing(&w, how, &old, &x).await;
    }
}

/// Inside a server folder linked in Settings nothing is ever walked, so the old id stays for good.
#[tokio::test]
async fn a_new_folder_in_a_linked_folder_gets_its_own_id() {
    let (app, ip, boss) = linked("set1", "keep1").await;
    let ask = async |method: &str, uri: &str| send(&app, &ip, method, uri, &boss, &[], vec![]).await;
    std::fs::remove_dir(app.store.full(&format!("{LINKED}/Set"))).unwrap();
    let r = ask("POST", &format!("/api/folders?path={}&name=Set", enc(LINKED))).await;
    assert_eq!(r.status, 201, "{}", r.json);
    assert_ne!(r.json["id"], "set1", "not the gone folder's id");
    assert_eq!(json!(linked_id(&app, &ip, &boss, "Set").await), r.json["id"], "the list gives the same");
    assert!(!app.store.folder_index().contains_key("set1"), "the old id is nowhere");
    assert_eq!(linked_id(&app, &ip, &boss, "Keep").await, "keep1", "the folder beside it keeps its own");
}

// ------------------------------------------------------- only away: the id and the sharing stay

/// A storage inside ann's folder is not mounted for a while (its place lists empty): with lists and new
/// folders elsewhere meanwhile, Old is shared with bob again when it is back, under the same id.
#[tokio::test]
async fn a_folder_on_a_storage_that_is_away_keeps_its_id_and_sharing() {
    let w = World::new().await;
    w.new_folder("ann", "Nas").await;
    w.new_folder("ann/Nas", "Old").await;
    w.share_folder("ann/Nas/Old").await;
    let old = w.id_at("ann/Nas/Old");
    let away = w.app.store.root.with_extension("away");
    std::fs::rename(w.disk("ann/Nas"), &away).unwrap();
    std::fs::create_dir(w.disk("ann/Nas")).unwrap();
    assert_eq!(w.bob_sees().await, Vec::<String>::new(), "control: it is away");
    w.new_folder("ann", "Old").await;
    w.new_folder("ann/Team", "Old").await;
    std::fs::remove_dir(w.disk("ann/Nas")).unwrap();
    std::fs::rename(&away, w.disk("ann/Nas")).unwrap();
    w.ok(&w.ann, "GET", "/api/files", json!(null)).await;
    assert_eq!(w.id_at("ann/Nas/Old"), old, "the same id");
    assert!(w.people("ann/Nas/Old").await.to_string().contains("bob"), "still shared with bob");
    assert!(!w.people("ann/Old").await.to_string().contains("bob"), "the new one of that name elsewhere is not");
}

/// While it is away somebody makes a folder with its name in its place: the new folder has not the
/// access of the one that is away.
#[tokio::test]
async fn a_new_folder_in_the_place_of_one_that_is_away_is_not_shared() {
    for listed in [false, true] {
        let w = World::new().await;
        w.new_folder("ann", "Nas").await;
        w.new_folder("ann/Nas", "Old").await;
        w.share_folder("ann/Nas/Old").await;
        let old = w.id_at("ann/Nas/Old");
        std::fs::remove_dir(w.disk("ann/Nas/Old")).unwrap();
        if listed {
            w.ok(&w.ann, "GET", "/api/files", json!(null)).await;
        }
        w.new_folder("ann/Nas", "Old").await;
        assert_ne!(w.id_at("ann/Nas/Old"), old, "listed {listed}");
        assert_eq!(w.bob_sees().await, Vec::<String>::new(), "listed {listed}");
    }
}

/// A linked folder whose storage is not mounted: New folder there is refused, and the ids stay.
#[tokio::test]
async fn no_new_folder_in_a_linked_folder_that_is_away() {
    let (app, ip, boss) = linked("set1", "keep1").await;
    let ask = async |method: &str, uri: &str| send(&app, &ip, method, uri, &boss, &[], vec![]).await;
    let away = app.store.root.with_extension("away");
    std::fs::rename(app.store.full(LINKED), &away).unwrap();
    std::fs::create_dir(app.store.full(LINKED)).unwrap();
    crate::mounts::fake_unmount(&app.store, LINKED);
    let r = ask("POST", &format!("/api/folders?path={}&name=Set", enc(LINKED))).await;
    assert!(r.status >= 400, "refused: {} {}", r.status, r.json);
    assert!(!app.store.full(&format!("{LINKED}/Set")).exists(), "nothing was made in the empty place");
    std::fs::remove_dir(app.store.full(LINKED)).unwrap();
    std::fs::rename(&away, app.store.full(LINKED)).unwrap();
    crate::mounts::fake_mount(&app.store, LINKED);
    assert_eq!(linked_id(&app, &ip, &boss, "Set").await, "set1");
}

/// Renamed outside Starbase and back before anything looked: still the same folder. And a folder that is
/// there gives way to nobody: New folder takes the next free name, its neighbours keep their ids.
#[tokio::test]
async fn a_new_folder_takes_nothing_from_folders_that_are_there() {
    let w = World::new().await;
    for name in ["Old", "Older", "Old (3)"] {
        w.new_folder("ann", name).await;
    }
    w.new_folder("ann/Old", "Sub").await;
    w.share_folder("ann/Old").await;
    let before = w.app.store.folder_index();
    std::fs::rename(w.disk("ann/Old"), w.disk("ann/Else")).unwrap();
    std::fs::rename(w.disk("ann/Else"), w.disk("ann/Old")).unwrap();
    let r = w.new_folder("ann", "Old").await;
    assert_eq!(r.json["path"], "ann/Old (2)");
    // A free place whose name is how the others begin.
    assert_eq!(w.new_folder("ann", "Ol").await.json["path"], "ann/Ol");
    let after = w.app.store.folder_index();
    assert!(before.iter().all(|(id, p)| after.get(id) == Some(p)), "all as before: {before:?} {after:?}");
    assert_eq!(w.bob_sees().await, ["Old", "Sub"], "Old is still shared with bob, the new one is not");
}

/// The id record can't be read: no folder is made that could get another one's access later.
#[tokio::test]
async fn an_unreadable_id_record_makes_no_folder() {
    let (w, old, _) = old_removed_outside().await;
    let record = w.app.store.meta().join("folders.json");
    crate::store::forget_kept(&record);
    crate::store::fail_read_anywhere(&record, 0);
    let r = w.ask(&w.ann, "POST", &format!("/api/folders?path={}&name=Old", enc("ann/Box")), json!(null)).await;
    assert!(crate::store::end_fail_anywhere(&record), "control: the read did fail");
    assert!(r.status >= 400, "{}", r.json);
    assert!(!w.disk("ann/Box/Old").exists(), "nothing was made");
    assert_eq!(w.id_at("ann/Box/Old"), [old], "and nothing forgotten");
}

/// A storage is away for a moment, New folder is used in its empty place, no list in between; then it is
/// back. The new folder may have been filled and shared meanwhile, so the ids stay given up: nobody
/// reaches anything by the earlier sharing, and the log says which ids they were.
#[tokio::test]
async fn back_after_a_new_folder_took_its_place_is_not_shared_and_is_logged() {
    let w = World::new().await;
    w.new_folder("ann", "Nas").await;
    w.new_folder("ann/Nas", "Old").await;
    let x = w.upload("ann/Nas/Old", "x.csv").await;
    w.share_folder("ann/Nas/Old").await;
    let old = w.id_at("ann/Nas/Old").pop().unwrap();
    let away = w.app.store.root.with_extension("away");
    std::fs::rename(w.disk("ann/Nas"), &away).unwrap();
    std::fs::create_dir(w.disk("ann/Nas")).unwrap();
    w.new_folder("ann/Nas", "Old").await;
    std::fs::remove_dir_all(w.disk("ann/Nas")).unwrap();
    std::fs::rename(&away, w.disk("ann/Nas")).unwrap();
    assert_eq!(w.bob_sees().await, Vec::<String>::new());
    assert!(!w.id_at("ann/Nas/Old").contains(&old));
    let log = std::fs::read_to_string(w.app.store.meta().join("log.txt")).unwrap_or_default();
    let line = log.lines().find(|l| l.contains("ann/Nas/Old")).unwrap_or_default();
    assert!(line.contains(&old) && line.contains(&x), "{log}");
}

// ------------------------------------------------------- files

/// Every way a file comes to ann/Box/x.<ext>, where a file shared with bob was removed on the disk: it is
/// a file of its own there, and bob, who was never given it, reaches nothing.
#[tokio::test]
async fn a_file_at_a_removed_files_place_has_not_its_access() {
    for how in ["upload", "copy", "move", "rename", "many moved", "first save as docx"] {
        let w = World::new().await;
        for name in ["Box", "Src"] {
            w.new_folder("ann", name).await;
        }
        let name = if how.ends_with("docx") { "x.docx" } else { "x.csv" };
        let place = format!("ann/Box/{name}");
        let x = w.upload("ann/Box", name).await;
        w.ok(&w.ann, "POST", &format!("/api/files/{x}/sharing"), json!({"people": {"bob": "edit"}})).await;
        let from = match how {
            "rename" => w.upload("ann/Box", "y.csv").await,
            "first save as docx" => w.upload("ann/Src", "x.doc").await,
            _ => w.upload("ann/Src", name).await,
        };
        assert_eq!(w.bob_sees().await, [format!("file {name}")], "control: {how}");
        std::fs::remove_file(w.disk(&place)).unwrap();
        let to = enc("ann/Box");
        match how {
            "upload" => {
                assert_ne!(w.upload("ann/Box", name).await, x, "{how}: the answer has its own id");
            }
            "rename" => {
                w.ok(&w.ann, "POST", &format!("/api/files/{from}/rename?name=x.csv"), json!(null)).await;
            }
            "many moved" => {
                w.ok(&w.ann, "POST", "/api/files/batch", json!({"op": "move", "folder": "ann/Box", "ids": [from]})).await;
                for _ in 0..500 {
                    if w.app.store.load_batches().values().all(|b| b["state"] != "running") {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            }
            "first save as docx" => {
                let uri = format!("/api/files/{from}/docx?folder={to}&name=x.docx");
                let r = send(&w.app, &w.ip, "POST", &uri, &w.ann, &[], b"PK\x03\x04 body".to_vec()).await;
                assert_eq!(r.status, 201, "{}", r.json);
            }
            _ => {
                w.ok(&w.ann, "POST", &format!("/api/files/{from}/{how}?folder={to}"), json!(null)).await;
            }
        }
        assert!(std::fs::metadata(w.disk(&place)).is_ok_and(|m| m.len() > 0), "control: {how}: it is there");
        for look in ["at once", "after another list"] {
            assert_eq!(w.bob_sees().await, Vec::<String>::new(), "{how}, {look}");
            w.ok(&w.ann, "GET", "/api/files", json!(null)).await;
        }
        let r = w.ask(&w.bob, "GET", &format!("/api/files/{x}"), json!(null)).await;
        assert!(r.status >= 400, "{how}: the old file's id opens nothing: {}", r.status);
        let at: Vec<String> = w.app.store.index().iter().filter(|(_, p)| **p == place).map(|(id, _)| id.clone()).collect();
        assert!(at.len() == 1 && at[0] != x, "{how}: one id, its own: {at:?}");
        if how.contains("move") || how == "rename" {
            assert_eq!(at[0], from, "{how}: the id it had");
        }
    }
}

/// Upload new version and a save, over a file that is there: the same file, with its versions and people.
#[tokio::test]
async fn a_file_that_is_there_keeps_its_id_versions_and_people() {
    let w = World::new().await;
    w.new_folder("ann", "Box").await;
    let x = w.upload("ann/Box", "x.csv").await;
    w.ok(&w.ann, "POST", &format!("/api/files/{x}/sharing"), json!({"people": {"bob": "edit"}})).await;
    let mut version = String::from("*");
    for (n, body) in ["new version", "a save"].into_iter().enumerate() {
        let r = send(&w.app, &w.ip, "PUT", &format!("/api/files/{x}"), &w.ann, &[("if-match", version.as_str())], body.into()).await;
        assert!(r.status < 300, "{body}: {} {}", r.status, r.json);
        version = r.json["version"].as_str().unwrap().to_string();
        assert_eq!(std::fs::read(w.disk("ann/Box/x.csv")).unwrap(), body.as_bytes(), "control: {body}");
        assert_eq!(w.app.store.index().get(&x).map(String::as_str), Some("ann/Box/x.csv"), "{body}: the same id");
        assert_eq!(w.bob_sees().await, ["file x.csv"], "{body}: still shared");
        let kept = w.ok(&w.ann, "GET", &format!("/api/files/{x}/versions"), json!(null)).await.json;
        assert_eq!(kept.as_array().map(Vec::len), Some(n + 1), "{body}: {kept}");
    }
    // An upload beside it takes the next name and nothing from it.
    let other = w.upload("ann/Box", "x.csv").await;
    assert_eq!(w.app.store.index().get(&other).map(String::as_str), Some("ann/Box/x (2).csv"));
    assert_eq!(w.bob_sees().await, ["file x.csv"]);
    let log = std::fs::read_to_string(w.app.store.meta().join("log.txt")).unwrap_or_default();
    assert!(!log.contains("given up"), "{log}");
}

// ------------------------------------------------------- the Bin

/// A folder is put back from the Bin to where a later one stood that was removed on the disk. A file in it
/// that had no id yet has not the access of the later one's file.
#[tokio::test]
async fn what_is_put_back_has_not_the_access_of_what_stood_there_later() {
    let w = World::new().await;
    w.new_folder("ann", "Box").await;
    w.new_folder("ann/Box", "Old").await;
    let own = w.upload("ann/Box/Old", "own.csv").await;
    std::fs::write(w.disk("ann/Box/Old/x.csv"), b"secret").unwrap(); // outside Starbase, no list since
    let binned = w.ok(&w.ann, "DELETE", &format!("/api/folders?path={}", enc("ann/Box/Old")), json!(null)).await.json;
    w.new_folder("ann/Box", "Old").await;
    let x = w.upload("ann/Box/Old", "x.csv").await;
    w.ok(&w.ann, "POST", &format!("/api/files/{x}/sharing"), json!({"people": {"bob": "edit"}})).await;
    assert_eq!(w.bob_sees().await, ["file x.csv"], "control");
    std::fs::remove_dir_all(w.disk("ann/Box/Old")).unwrap();
    let name = binned["bin"].as_str().or(binned["name"].as_str()).unwrap_or("Old");
    w.ok(&w.ann, "POST", &format!("/api/bin/restore?name={}", enc(name)), json!(null)).await;
    assert_eq!(std::fs::read(w.disk("ann/Box/Old/x.csv")).unwrap(), b"secret", "control: put back");
    let r = w.ask(&w.bob, "GET", &format!("/api/files/{x}"), json!(null)).await;
    assert!(r.status >= 400, "the later file's id opens nothing: {}", r.status);
    assert_eq!(w.bob_sees().await, Vec::<String>::new());
    assert_eq!(w.app.store.index().get(&own).map(String::as_str), Some("ann/Box/Old/own.csv"), "its own id is back");
}
