//! A copy of a folder has no locked picture in it, whoever copies, at once or as a job; a move
//! takes every file along and keeps it locked.

use super::http::{Got, get, send};
use super::*;
use crate::store::job_test::{pause_next, resume_job};
use crate::{Shared, auth, sharing};
use std::collections::BTreeSet;
use std::path::Path;

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

struct Set {
    app: Shared,
    owner: String,
    ids: HashMap<String, String>,
}

const LOCKED: &str = "ZZa.jpg";

/// `owner`'s folder Trip (ZZa.jpg with edits, ZZb.jpg with edits, Plan.csv, and `more` small files), shared
/// with bob as "Can view"; ZZa.jpg is in Locked if `lock`. Both have an empty folder Mine.
async fn set(owner: &str, more: usize, lock: bool) -> Set {
    let s = Store { root: tmp(owner), keep: 3, spaces: true };
    for u in ["boss", owner, "bob"] {
        auth::add(&s, u, u, "longpassword").unwrap();
        std::fs::create_dir_all(s.full(&format!("{u}/Mine"))).unwrap();
    }
    let trip = s.full(&format!("{owner}/Trip"));
    std::fs::create_dir_all(&trip).unwrap();
    for (n, w) in [(LOCKED, 60), ("ZZb.jpg", 50)] {
        std::fs::write(trip.join(n), jpeg(&halves(w, 40))).unwrap();
        std::fs::write(trip.join(format!("{n}.xmp")), format!("edits of {n}")).unwrap();
    }
    std::fs::write(trip.join("Plan.csv"), b"a,b\n").unwrap();
    for i in 0..more {
        std::fs::write(trip.join(format!("f{i}.txt")), b"x").unwrap();
    }
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    let dir = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| *p == format!("{owner}/Trip")).unwrap().0;
    let share = sharing::Share { people: vec![("bob".into(), sharing::Role::View)], link: sharing::Role::None, ..Default::default() };
    sharing::set(&app.store, sharing::Item::Folder(&dir), &share).unwrap();
    let set = Set { app, owner: owner.to_string(), ids };
    if lock {
        set.lock(LOCKED).await;
    }
    set
}

fn names(dir: &Path) -> BTreeSet<String> {
    std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.ends_with(".txt")).collect()
}

const ALL: [&str; 5] = ["Plan.csv", "ZZa.jpg", "ZZa.jpg.xmp", "ZZb.jpg", "ZZb.jpg.xmp"];
const WITHOUT: [&str; 3] = ["Plan.csv", "ZZb.jpg", "ZZb.jpg.xmp"];

impl Set {
    async fn lock(&self, name: &str) {
        let id = &self.ids[&format!("{}/Trip/{name}", self.owner)];
        assert_eq!(post(&self.app, "/api/photos/locked/add", &self.owner, json!({"files": [id]})).await.json["changed"], 1);
    }

    /// `who` copies Trip into their folder Mine; the answer.
    async fn start(&self, who: &str) -> Value {
        let g = post(&self.app, &format!("/api/folders/copy?path={}/Trip&to={who}/Mine", self.owner), who, json!({})).await;
        assert_eq!(g.status, 200, "{who}: {}", g.json);
        g.json
    }

    /// The last status of `who`'s job.
    async fn end(&self, who: &str, job: &str) -> Value {
        let t = Instant::now();
        loop {
            let v = get(&self.app, &format!("/api/transfers/{job}"), Some(who), &[]).await.json;
            if matches!(v["state"].as_str(), Some("done" | "failed" | "cancelled")) {
                return v;
            }
            assert!(t.elapsed() < Duration::from_secs(120), "never ended: {v}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn made(&self, who: &str) -> BTreeSet<String> {
        names(&self.app.store.full(&format!("{who}/Mine/Trip")))
    }

    fn source_is_whole(&self) {
        assert_eq!(names(&self.app.store.full(&format!("{}/Trip", self.owner))), BTreeSet::from(ALL.map(String::from)), "the source");
    }
}

#[tokio::test]
async fn a_copied_folder_has_no_locked_picture() {
    for (owner, more) in [("lkcsmall", 0), ("lkcbig", 210)] {
        let s = set(owner, more, true).await;
        for who in ["bob", owner] {
            let mut v = s.start(who).await;
            assert_eq!(v["job"].is_string(), more > 0, "control: a big one is a job: {v}");
            if let Some(job) = v["job"].as_str() {
                v = s.end(who, job).await;
                assert_eq!(v["state"], "done", "{v}");
                assert_eq!(v["files"], json!(more + 3), "{who}: as many as there are to see: {v}");
            }
            assert_eq!(s.made(who), BTreeSet::from(WITHOUT.map(String::from)), "{owner}: {who}");
            assert_eq!(v.get("locked_left"), (who == owner).then(|| json!(1)).as_ref(), "{owner}: only the owner is told: {v}");
            let list = get(&s.app, "/api/files", Some(who), &[]).await;
            assert!(!String::from_utf8_lossy(&list.bytes).contains("ZZa"), "{owner}: {who}: neither in the list, nor its edits");
        }
        s.source_is_whole();
    }
}

/// While nobody can tell what is locked, a folder with pictures is not copied at all and the person is told
/// why; one with documents only is.
#[tokio::test]
async fn a_folder_with_pictures_is_not_copied_while_the_locked_list_is_damaged() {
    for (owner, more) in [("lkcdsmall", 0), ("lkcdbig", 210)] {
        let s = set(owner, more, true).await;
        let file = s.app.store.meta().join("locked.json");
        let mine = |who: &str| names(&s.app.store.full(&format!("{who}/Mine")));
        for who in ["bob", owner] {
            let good = std::fs::read(&file).unwrap();
            // The big one: damaged once it is under way.
            if more > 0 {
                pause_next(&s.app.store);
                let job = s.start(who).await["job"].as_str().unwrap().to_string();
                std::fs::write(&file, "{").unwrap();
                resume_job(&job);
                let v = s.end(who, &job).await;
                assert_eq!((v["state"].as_str(), v["message"].as_str()), (Some("failed"), Some(locked::UNKNOWN_NOW)), "{who}: {v}");
                assert_eq!(v.get("locked_left"), None, "{who}: nothing is said of what nobody knows: {v}");
            } else {
                std::fs::write(&file, "{").unwrap();
                let g = post(&s.app, &format!("/api/folders/copy?path={owner}/Trip&to={who}/Mine"), who, json!({})).await;
                assert_eq!((g.status, g.json["error"].as_str()), (503, Some(locked::UNKNOWN_NOW)), "{who}: {}", g.json);
            }
            assert_eq!(mine(who), BTreeSet::new(), "{owner}: {who}: nothing is left of it");
            assert_eq!(std::fs::read(&file).unwrap(), b"{", "the list is as it was");
            std::fs::write(&file, good).unwrap();
            // Read again: the same copy works, under the name it had.
            let v = s.start(who).await;
            if let Some(job) = v["job"].as_str() {
                assert_eq!(s.end(who, job).await["state"], "done");
            }
            assert_eq!(s.made(who), BTreeSet::from(WITHOUT.map(String::from)), "{owner}: {who}");
        }
        s.source_is_whole();
    }
}

/// Locked while the job copies: whether it was copied by then or not, it isn't in the copy.
#[tokio::test]
async fn a_picture_locked_during_a_big_copy_is_not_in_it() {
    let s = set("lkchalf", 210, false).await;
    pause_next(&s.app.store);
    let job = s.start("bob").await["job"].as_str().unwrap().to_string();
    s.lock(LOCKED).await;
    resume_job(&job);
    let v = s.end("bob", &job).await;
    assert_eq!((v["state"].as_str(), v["files"].as_u64(), v.get("locked_left")), (Some("done"), Some(213), None), "{v}");
    assert_eq!(s.made("bob"), BTreeSet::from(WITHOUT.map(String::from)));
    s.source_is_whole();
}

/// Moved by its owner, on one disk and into a shared drive: every file is there and the locked one stays so.
#[tokio::test]
async fn a_moved_folder_keeps_its_locked_picture_and_the_lock() {
    let s = set("lkcmove", 0, true).await;
    let owner = s.owner.as_str();
    let a = &s.ids[&format!("{owner}/Trip/{LOCKED}")];
    let list = std::fs::read(s.app.store.meta().join("locked.json")).unwrap();
    let made = post(&s.app, "/api/drives", owner, json!({"name": "Team"})).await;
    let drive = made.json["id"].as_str().unwrap_or_else(|| panic!("{}", made.json)).to_string();
    for (from, to) in [("Trip".to_string(), format!("{owner}/Mine")), ("Mine/Trip".to_string(), format!("%2B{drive}"))] {
        let g = post(&s.app, &format!("/api/folders/move?path={owner}/{from}&to={to}"), owner, json!({})).await;
        assert_eq!(g.status, 200, "{to}: {}", g.json);
        let new = format!("{}/Trip", to.replace("%2B", "+"));
        assert_eq!(names(&s.app.store.full(&new)), BTreeSet::from(ALL.map(String::from)), "{new}: nothing left out");
        assert_eq!(s.app.store.synced_index().unwrap().get(a), Some(&format!("{new}/{LOCKED}")), "its id went along");
        assert_eq!(std::fs::read(s.app.store.meta().join("locked.json")).unwrap(), list, "{new}: the list is as it was");
        for who in [owner, "bob"] {
            let list = String::from_utf8_lossy(&get(&s.app, "/api/files", Some(who), &[]).await.bytes).into_owned();
            assert!(!list.contains(&format!("\"{LOCKED}\"")), "{new}: {who}: the picture is in no list");
            assert!(who != owner || list.contains("\"ZZb.jpg\""), "control: the other one is");
        }
    }
}
