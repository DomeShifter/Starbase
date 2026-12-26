//! The list of locked pictures can't be read, or is damaged: nobody can tell which pictures are
//! locked, so no picture is shown and nothing goes over the list. Only a MISSING list means that
//! nothing is locked. Documents and the rest of Starbase work on.

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth, sharing};
use std::path::PathBuf;

const PASSWORD: &str = "longpassword";

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

fn has(g: &Got, what: &str) -> bool {
    String::from_utf8_lossy(&g.bytes).contains(what)
}

struct Set {
    app: Shared,
    owner: String,
    /// The locked picture, one that isn't, and a document beside them.
    a: String,
    b: String,
    doc: String,
    /// The shared album they are in.
    album: String,
    file: PathBuf,
}

/// `owner` (a name no other test uses: who has Locked open is kept by name) shares a folder and an
/// album with bob by name; one picture of both is in Locked.
async fn set(owner: &str) -> Set {
    let s = Store { root: tmp(owner), keep: 3, spaces: true };
    for u in ["boss", owner, "bob"] {
        auth::add(&s, u, u, PASSWORD).unwrap();
    }
    std::fs::create_dir_all(s.full(&format!("{owner}/Trip"))).unwrap();
    for (n, w) in [("ZZa.jpg", 60), ("ZZb.jpg", 50)] {
        std::fs::write(s.full(&format!("{owner}/Trip/{n}")), jpeg(&halves(w, 40))).unwrap();
    }
    std::fs::write(s.full(&format!("{owner}/Trip/Plan.csv")), b"a,b\n").unwrap();
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    let id = |n: &str| ids[&format!("{owner}/Trip/{n}")].clone();
    let (a, b, doc) = (id("ZZa.jpg"), id("ZZb.jpg"), id("Plan.csv"));
    assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={owner}/Trip"), Some(owner), &[], "").await.status, 200);
    let dir = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| *p == format!("{owner}/Trip")).unwrap().0;
    let share = sharing::Share { people: vec![("bob".into(), sharing::Role::View)], link: sharing::Role::None, ..Default::default() };
    sharing::set(&app.store, sharing::Item::Folder(&dir), &share).unwrap();
    let g = post(&app, "/api/photos/albums", owner, json!({"name": "Family", "files": [a, b]})).await;
    let album = format!("/api/photos/albums/{owner}/{}", g.json["id"].as_str().unwrap());
    assert_eq!(post(&app, &format!("{album}/members"), owner, json!({"people": {"bob": "viewer"}})).await.status, 200);
    assert_eq!(post(&app, "/api/photos/locked/add", owner, json!({"files": [a]})).await.json["changed"], 1);
    let file = app.store.meta().join("locked.json");
    let set = Set { app, owner: owner.to_string(), a, b, doc, album, file };
    let t = Instant::now();
    while !has(&get(&set.app, &set.folder(), Some(owner), &[]).await, &set.b) {
        assert!(t.elapsed() < Duration::from_secs(60), "never listed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    set
}

impl Set {
    fn folder(&self) -> String {
        format!("/api/photos?folder={}/Trip", self.owner)
    }

    fn people(&self) -> [&str; 3] {
        [self.owner.as_str(), "bob", "boss"]
    }

    /// Every list of pictures there is.
    fn lists(&self) -> Vec<String> {
        [&self.folder(), &self.album, "/api/photos?all=1", "/api/photos/library", "/api/photos/shared", "/api/photos/albums"]
            .into_iter()
            .chain(["/api/photos/places", "/api/photos/places?all=1", "/api/photos/events", "/api/photos/people", "/api/photos/counts"])
            .chain(["/api/photos/duplicates", "/api/photos/lookalikes"])
            .map(str::to_string)
            .collect()
    }

    /// Readable: b is there for everybody it is shared with, a for nobody.
    async fn as_before(&self, when: &str) {
        for who in [self.owner.as_str(), "bob"] {
            for u in [self.folder(), self.album.clone(), "/api/files".to_string()] {
                let g = get(&self.app, &u, Some(who), &[]).await;
                assert_eq!((g.status, has(&g, &self.b), has(&g, &self.a)), (200, true, false), "{when}: {who} {u}: {}", g.json);
            }
        }
    }

    /// Not known what is locked: no picture for anybody, in any answer; documents as always.
    async fn closed(&self, when: &str) {
        for who in self.people() {
            for u in self.lists() {
                let g = get(&self.app, &u, Some(who), &[]).await;
                assert_eq!(g.status, 503, "{when}: {who} {u}: {}", g.json);
                assert!(!has(&g, &self.a) && !has(&g, "ZZa") && !has(&g, &self.b), "{when}: {who} {u}: {}", g.json);
            }
            for u in [format!("/api/photos/thumb/{}/256", self.a), format!("/api/photos/info/{}", self.a), format!("/api/files/{}/raw", self.a)] {
                let g = get(&self.app, &u, Some(who), &[]).await;
                assert!(g.status >= 400 && !has(&g, "ZZa"), "{when}: {who} {u}: {}", g.status);
            }
            let g = get(&self.app, &format!("/api/zip?folders={}/Trip", self.owner), Some(who), &[]).await;
            assert!(g.status == 503 || who == "boss", "{when}: {who}: a folder's zip without its pictures: {}", g.status);
            assert!(!has(&g, "ZZa"), "{when}: {who} zip");
        }
        for who in [self.owner.as_str(), "bob"] {
            let g = get(&self.app, "/api/files", Some(who), &[]).await;
            assert_eq!((g.status, has(&g, &self.doc)), (200, true), "{when}: {who}: the Drive works on: {}", g.json);
            assert!(!has(&g, &self.a) && !has(&g, "ZZa"), "{when}: {who}: Drive: {}", g.json);
            assert_eq!(get(&self.app, &format!("/api/files/{}", self.doc), Some(who), &[]).await.status, 200, "{when}: {who} opens the document");
        }
    }

    /// Nothing that writes the list gets through, and the file is untouched to the byte.
    async fn no_write(&self, when: &str, bytes: &[u8]) {
        for (act, id) in [("add", &self.b), ("remove", &self.a)] {
            let g = post(&self.app, &format!("/api/photos/locked/{act}"), &self.owner, json!({"files": [id]})).await;
            assert_eq!(g.status, 503, "{when}: {act}: {}", g.json);
        }
        assert_eq!(std::fs::read(&self.file).unwrap(), bytes, "{when}: the list is as it was");
        // Nor is anything else in Photos changed on a view without its pictures: refused, and told why.
        let g = post(&self.app, "/api/photos/albums", &self.owner, json!({"name": "ZZnew", "files": [self.b]})).await;
        assert_eq!(g.status, 503, "{when}: an album made without its picture: {}", g.json);
    }
}

const DAMAGE: [&str; 6] = ["{", "", "[]", r#"{"filez": {}}"#, r#"{"files": []}"#, r#"{"files": {"ID": 7}}"#];

#[tokio::test]
async fn a_damaged_list_of_locked_pictures_shows_no_picture_and_is_never_written_over() {
    let s = set("lkdamaged").await;
    let good = std::fs::read(&s.file).unwrap();
    s.as_before("set-up").await;
    assert_eq!(post(&s.app, "/api/photos/locked/unlock", &s.owner, json!({"password": PASSWORD})).await.status, 200);
    for what in DAMAGE {
        let bad = what.replace("ID", &s.a);
        std::fs::write(&s.file, &bad).unwrap();
        s.closed(&bad).await;
        s.no_write(&bad, bad.as_bytes()).await;
        for u in ["/api/photos/locked", "/api/photos/locked/ids"] {
            assert_eq!(get(&s.app, u, Some(&s.owner), &[]).await.status, 503, "{bad}: {u}: never an empty Locked");
        }
        assert_eq!(post(&s.app, "/api/photos/locked/lock", &s.owner, json!({})).await.status, 200, "{bad}: closing it works");
        std::fs::write(&s.file, &good).unwrap();
        s.as_before(&format!("mended after {bad}")).await;
        assert_eq!(post(&s.app, "/api/photos/locked/unlock", &s.owner, json!({"password": PASSWORD})).await.status, 200);
        assert!(has(&get(&s.app, "/api/photos/locked/ids", Some(&s.owner), &[]).await, &s.a), "still in Locked");
    }
}

#[tokio::test]
async fn an_unreadable_list_of_locked_pictures_shows_no_picture() {
    let s = set("lkunread").await;
    let good = std::fs::read(&s.file).unwrap();
    assert_eq!(post(&s.app, "/api/photos/locked/unlock", &s.owner, json!({"password": PASSWORD})).await.status, 200);
    crate::store::fail_read_anywhere(&s.file, usize::MAX);
    s.closed("unreadable").await;
    s.no_write("unreadable", &good).await;
    crate::store::end_fail_anywhere(&s.file);
    s.as_before("readable again").await;
}

/// The read fails once, at every place in the request in turn: no answer holds the locked picture,
/// and none of 200 leaves out the other one as if it were gone.
#[tokio::test]
async fn one_failed_read_of_the_locked_list_anywhere_in_a_request_shows_nothing_locked() {
    let s = set("lkonce").await;
    let mut fired_in = 0;
    for u in [s.folder(), s.album.clone(), "/api/photos/albums".into(), "/api/photos/shared".into(), "/api/files".into()] {
        for who in [s.owner.as_str(), "bob"] {
            for n in 0..40 {
                // Something saved: nothing kept answers for it.
                sharing::bump_access_gen(&s.app.store.root);
                crate::listcache::changed();
                crate::store::fail_read_anywhere(&s.file, n);
                let g = get(&s.app, &u, Some(who), &[]).await;
                let fired = crate::store::end_fail_anywhere(&s.file);
                assert!(!has(&g, &s.a) && !has(&g, "ZZa"), "read {n}: {who} {u}: {}", g.json);
                assert!([200, 503].contains(&g.status), "read {n}: {who} {u}: {}", g.status);
                if fired && u != "/api/files" {
                    assert_eq!(g.status, 503, "read {n}: {who} {u}: {}", g.json);
                }
                fired_in += usize::from(fired);
                if !fired {
                    break;
                }
                assert!(n < 39, "{u}: more than 40 reads");
            }
        }
    }
    assert!(fired_in >= 10, "the reads really failed: {fired_in}");
    s.as_before("afterwards").await;
}

/// Moving pictures in or out while the list can't be read for a moment never loses one that was in it.
#[tokio::test]
async fn a_failed_read_while_locking_never_saves_a_shorter_list() {
    let s = set("lkwrite").await;
    let ids = || -> Vec<String> {
        let v: Value = serde_json::from_slice(&std::fs::read(&s.file).unwrap()).unwrap();
        v["files"].as_object().unwrap().keys().cloned().collect()
    };
    assert_eq!(post(&s.app, "/api/photos/locked/unlock", &s.owner, json!({"password": PASSWORD})).await.status, 200);
    for act in ["add", "remove"] {
        for n in 0..40 {
            let before = ids();
            assert!(before.contains(&s.a), "{act} {n}: set-up");
            crate::store::fail_read_anywhere(&s.file, n);
            let g = post(&s.app, &format!("/api/photos/locked/{act}"), &s.owner, json!({"files": [s.b]})).await;
            let fired = crate::store::end_fail_anywhere(&s.file);
            assert!(ids().contains(&s.a), "{act}, read {n} failed ({}: {}): the other one is gone", g.status, g.json);
            if g.status != 200 {
                assert_eq!(ids(), before, "{act}, read {n}: refused, so nothing changed");
            }
            if !fired {
                assert!(n > 0, "{act} never reads the list");
                assert_eq!((g.status, ids().contains(&s.b)), (200, act == "add"), "{act}: {}", g.json);
                break;
            }
        }
    }
}

/// No list at all is the normal state of a server on which nobody ever locked a picture.
#[tokio::test]
async fn a_missing_list_means_nothing_is_locked() {
    let s = set("lkmissing").await;
    std::fs::remove_file(&s.file).unwrap();
    sharing::bump_access_gen(&s.app.store.root);
    crate::listcache::changed();
    for u in [s.folder(), s.album.clone(), "/api/files".to_string()] {
        let g = get(&s.app, &u, Some("bob"), &[]).await;
        assert_eq!((g.status, has(&g, &s.a), has(&g, &s.b)), (200, true, true), "{u}: {}", g.json);
    }
    assert_eq!(post(&s.app, "/api/photos/locked/add", &s.owner, json!({"files": [s.b]})).await.json["changed"], 1, "and it can be started");
}

/// A public link to a picture opens nothing while it may be a locked one; a document's works.
#[tokio::test]
async fn a_public_link_to_a_picture_waits_for_the_locked_list() {
    let s = set("lklink").await;
    let link = |id: &str| {
        crate::publiclink::update(&s.app.store, id, &json!({"public": {"on": true}})).unwrap();
        format!("/api/public/{}/download", crate::publiclink::describe(&s.app.store, id)["token"].as_str().unwrap())
    };
    let (locked, pic, doc) = (link(&s.a), link(&s.b), link(&s.doc));
    let ask = async || {
        let mut out = Vec::new();
        for u in [&locked, &pic, &doc] {
            out.push(get(&s.app, u, None, &[]).await.status);
        }
        out
    };
    assert_eq!(ask().await, [404, 200, 200], "set-up");
    std::fs::write(&s.file, "{").unwrap();
    assert_eq!(ask().await, [404, 404, 200], "damaged");
}

/// Without sign-in too, where a list is kept with nobody's name: closed while damaged, whole at
/// the first look after it is mended.
#[tokio::test]
async fn without_sign_in_the_pictures_are_back_as_soon_as_the_list_is_mended() {
    let s = Store { root: tmp("lknoauth"), keep: 3, spaces: false };
    std::fs::create_dir_all(s.full("Trip")).unwrap();
    std::fs::write(s.full("Trip/ZZa.jpg"), jpeg(&halves(60, 40))).unwrap();
    std::fs::write(s.full("Trip/ZZb.jpg"), jpeg(&halves(50, 40))).unwrap();
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app: Shared = Arc::new(crate::App::for_test(s).auth(false).build());
    let file = app.store.meta().join("locked.json");
    let good = json!({"files": {ids["Trip/ZZa.jpg"].clone(): "ann"}}).to_string();
    std::fs::write(&file, &good).unwrap();
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=Trip", None, &[], "").await.status, 200);
    let list = async || get(&app, "/api/photos?all=1", None, &[]).await;
    let t = Instant::now();
    while !has(&list().await, "ZZb") {
        assert!(t.elapsed() < Duration::from_secs(60), "never listed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    std::fs::write(&file, "{").unwrap();
    sharing::bump_access_gen(&app.store.root);
    for n in 0..3 {
        let g = list().await;
        assert_eq!((g.status, has(&g, "ZZa")), (503, false), "look {n}: {}", g.json);
    }
    std::fs::write(&file, &good).unwrap();
    let g = list().await;
    assert_eq!((g.status, has(&g, "ZZb"), has(&g, "ZZa")), (200, true, false), "mended: {}", g.json);
}

/// Who works something out can tell that the view it used lacks pictures, damage included; who may
/// have a document open is still known, so people come in and an ended share still counts.
#[tokio::test]
async fn a_damaged_list_counts_as_a_failed_read_but_not_for_open_documents() {
    use crate::store::failed_reads::count_here;
    let s = set("lkcount").await;
    let bob = auth::users(&s.app.store).into_iter().find(|u| u.username == "bob").unwrap();
    let role = || crate::live::live_role(&s.app, Some(&bob), &s.doc);
    let before = count_here();
    assert!(sharing::Access::new(&s.app.store, true, Some(&bob)).file_paths.contains_key(&s.b), "set-up");
    assert_eq!((count_here(), role()), (before, Some(sharing::Role::View)), "readable: nothing failed");
    std::fs::write(&s.file, "{").unwrap();
    let view = sharing::Access::new(&s.app.store, true, Some(&bob));
    assert!(count_here() > before, "the view tells");
    assert!(view.locks_unknown && !view.file_paths.contains_key(&s.b) && view.file_role("nosuchid") == sharing::Role::None);
    assert_eq!(role(), Some(sharing::Role::View), "the document's role is known");
    let boss = auth::users(&s.app.store).into_iter().find(|u| u.username == "boss").unwrap();
    let view = sharing::Access::new(&s.app.store, true, Some(&boss));
    for id in [s.a.as_str(), "nosuchid"] {
        assert_eq!(view.file_role(id), sharing::Role::None, "not even the server's owner: {id}");
    }
    let dir = s.app.store.synced_folders().unwrap().into_iter().find(|(_, p)| *p == "lkcount/Trip").unwrap().0;
    sharing::set(&s.app.store, sharing::Item::Folder(&dir), &sharing::Share::default()).unwrap();
    assert_eq!(role(), Some(sharing::Role::None), "the share is over");
}
