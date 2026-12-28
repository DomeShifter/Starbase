//! Card 356: a long job (Bin, Move) and a long copy or move look at the rights of whoever started
//! them again before each part, and before a restart takes them up again. What is stopped stays
//! where it is and says why. Most tests run a job's parts by hand; one goes through the router.

use serde_json::{Map, Value, json};
use std::time::{Duration, Instant};

use super::*;
use crate::store::job_test;
use crate::tests::{Got, cookie_of, owned, post, send};

/// One part of a job.
const PART: usize = 200;
const NOT_YOURS: &str = "There is no such file, or you don't have access to it.";
const ONLY_VIEW: &str = "You can only view that.";

fn enc(s: &str) -> String {
    s.replace('/', "%2F").replace('+', "%2B").replace(' ', "%20")
}

/// ann (whose folders Team, Other and Box these are) and bob.
struct W {
    app: Shared,
    ip: String,
    ann: String,
    bob: String,
}

impl W {
    async fn new() -> W {
        let (app, ip, boss) = owned().await;
        let mut cookies = Vec::new();
        for name in ["ann", "bob"] {
            let made = post(&app, &ip, "/api/users", &boss, json!({"username": name, "name": name, "password": format!("{name}password1")})).await;
            assert_eq!(made.status, 200, "{}", made.json);
            cookies.push(cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": name, "password": format!("{name}password1")})).await));
        }
        let bob = cookies.pop().unwrap();
        let w = W { app, ip, ann: cookies.pop().unwrap(), bob };
        for name in ["Team", "Other", "Box"] {
            let r = w.call("POST", &format!("/api/folders?path=ann&name={name}"), &w.ann).await;
            assert!(r.status < 300, "{}", r.json);
        }
        w
    }
    async fn call(&self, method: &str, uri: &str, who: &str) -> Got {
        send(&self.app, &self.ip, method, uri, who, &[], vec![]).await
    }
    fn store(&self) -> &store::Store {
        &self.app.store
    }
    /// `n` files in `folder`, put there on the disk; their ids in the order of their names.
    fn files(&self, folder: &str, n: usize) -> Vec<String> {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::create_dir_all(self.store().full(folder)).unwrap();
        for i in 0..n {
            std::fs::write(self.store().full(&format!("{folder}/f{i:04}.txt")), b"x").unwrap();
        }
        let mut all: Vec<(String, String)> =
            self.store().synced_index().unwrap().into_iter().filter(|(_, p)| p.starts_with(&format!("{folder}/f"))).map(|(id, p)| (p, id)).collect();
        all.sort();
        assert_eq!(all.len(), n);
        all.into_iter().map(|(_, id)| id).collect()
    }
    /// ann changes who has `folder`: a role, or "remove".
    async fn share(&self, folder: &str, people: Value) {
        let r = post(&self.app, &self.ip, &format!("/api/folders/sharing?path={}", enc(folder)), &self.ann, json!({"people": people})).await;
        assert_eq!(r.status, 200, "{}", r.json);
    }
    /// A shared drive of ann's: its id and its space.
    async fn drive(&self) -> (String, String) {
        let made = post(&self.app, &self.ip, "/api/drives", &self.ann, json!({"name": "Plans"})).await;
        let id = made.json["id"].as_str().unwrap().to_string();
        let space = format!("+{id}");
        for name in ["Team", "Box"] {
            std::fs::create_dir_all(self.store().full(&format!("{space}/{name}"))).unwrap();
        }
        (id, space)
    }
    /// ann sets who is in her drive.
    async fn members(&self, drive: &str, members: Value) {
        let version = self.call("GET", &format!("/api/drives/{drive}"), &self.ann).await.json["version"].clone();
        let body = serde_json::to_vec(&json!({"members": members, "version": version})).unwrap();
        let r = send(&self.app, &self.ip, "PUT", &format!("/api/drives/{drive}/members"), &self.ann, &[], body).await;
        assert_eq!(r.status, 200, "{}", r.json);
    }
    fn bin_job(&self, who: &str, ids: &[String]) -> String {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        self.store().create_batch(who, ids, &Map::new()).unwrap()
    }
    fn move_job(&self, who: &str, ids: &[String], folder: &str) -> String {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let moves = ids.iter().map(|i| (i.clone(), json!({"folder": folder}))).collect();
        self.store().create_move(who, ids, moves, &Map::new()).unwrap()
    }
    /// The next part of job `id`; whether there is more.
    fn part(&self, id: &str) -> bool {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        self.store().batch_step(id).unwrap()
    }
    /// The parts that are left, and the job as it ended.
    fn rest(&self, id: &str) -> Value {
        while self.part(id) {}
        let rec = self.job(id);
        assert_eq!(rec["state"], "done", "{rec}");
        rec
    }
    fn job(&self, id: &str) -> Value {
        self.store().load_batches().remove(id).unwrap()
    }
    /// Changes the job's record, as another version of the server left it.
    fn edit_job(&self, id: &str, change: impl FnOnce(&mut Value)) {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut all = self.store().load_batches();
        change(all.get_mut(id).unwrap());
        let path = self.store().meta().join("batches.json");
        self.store().save_json_unrelated(&path, &Value::Object(all)).unwrap();
        store::forget_kept(&path);
    }
    fn there(&self, path: &str) -> bool {
        self.store().full(path).exists()
    }
    /// How many of `ids` still lie in `folder`.
    fn still_in(&self, folder: &str, ids: &[String]) -> usize {
        let index = self.store().index();
        ids.iter().filter(|i| index.get(*i).is_some_and(|p| store::parent_of(p) == folder && self.there(p))).count()
    }

    /// A copy or move of its own job, stopped after its first file until [`Self::let_go`].
    fn transfer(&self, copy: bool, src: &str, target: &str, who: &str) -> String {
        job_test::pause_next(self.store());
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        match self.store().begin_transfer(copy, src, target, None, who) {
            Ok(store::Reply::Json(v, _)) => v["job"].as_str().unwrap().to_string(),
            Ok(_) => panic!("no job"),
            Err(b) => panic!("{}", b.msg),
        }
    }
    fn transfer_rec(&self, id: &str) -> Value {
        self.store().load_transfers().remove(id).unwrap()
    }
    /// Waits until the job is copying (its first file is there, and it waits).
    async fn copying(&self, id: &str) {
        let t = Instant::now();
        while job_test::progress(id).is_none_or(|(phase, files, _)| phase != "copying" || files == 0) {
            assert!(t.elapsed() < Duration::from_secs(60), "never started copying");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
    async fn ended(&self, id: &str) -> Value {
        let t = Instant::now();
        while job_test::progress(id).is_some() || self.transfer_rec(id)["state"] != "closed" {
            assert!(t.elapsed() < Duration::from_secs(60), "never ended: {}", self.transfer_rec(id));
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        self.transfer_rec(id)
    }
    /// The job goes on; its record once it is over.
    async fn let_go(&self, id: &str) -> Value {
        job_test::resume_job(id);
        self.ended(id).await
    }
    /// Nothing half made is left in `folder`.
    fn clean(&self, folder: &str) {
        let left: Vec<String> = std::fs::read_dir(self.store().full(folder))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(".starbase-") || n.starts_with(".purging-"))
            .collect();
        assert!(left.is_empty(), "left in {folder}: {left:?}");
    }
    /// A copy or move that was still waiting for its turn when the server stopped, then the start.
    fn restart_with(&self, copy: bool, src: &str, target: &str, who: &str) -> String {
        let id = format!("{:012x}", src.len() * 1000 + target.len());
        let rec = json!({
            "kind": if copy { "copy" } else { "move" }, "src": src, "target": target,
            "stage": format!("{}/.starbase-moving-{id}", store::parent_of(target)), "claimed": "", "claim": null,
            "who": who, "started": 1, "state": "copying", "dir": self.store().full(src).is_dir(),
        });
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        self.store().save_transfer(&id, &rec).unwrap();
        self.store().recover_transfers();
        id
    }

    /// A move job of all of `ids` (in `from`, as if on another disk), its first part done: two of
    /// them are being copied and wait there. The job, and those two copies.
    async fn move_across(&self, who: &str, from: &str, ids: &[String], folder: &str) -> (String, Vec<String>) {
        let index = self.store().index();
        self.store().test_across(&ids.iter().map(|i| index[i].clone()).collect::<Vec<_>>());
        job_test::pause_every(self.store());
        assert_eq!(self.still_in(from, ids), ids.len());
        let job = self.move_job(who, ids, folder);
        assert!(self.part(&job));
        let copies: Vec<String> = ids.iter().filter_map(|i| Some(self.job(&job)["results"][i]["transfer"].as_str()?.to_string())).collect();
        assert_eq!(copies.len(), ids.len().min(2));
        for c in &copies {
            self.copying(c).await;
        }
        (job, copies)
    }
    /// The job as its starter's page reads it.
    async fn shown(&self, who: &str, job: &str) -> Value {
        self.call("GET", &format!("/api/files/batch/{job}"), who).await.json
    }
    async fn closed(&self, job: &str) -> Value {
        let t = Instant::now();
        while self.job(job)["state"] == "running" {
            assert!(t.elapsed() < Duration::from_secs(60), "never ended: {}", self.job(job));
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        self.job(job)
    }
}

fn why_each(rec: &Value) -> Vec<String> {
    let mut all: Vec<String> = rec["failed"].as_object().unwrap().values().map(|v| v.as_str().unwrap().to_string()).collect();
    all.dedup();
    all
}
fn n(rec: &Value, key: &str) -> usize {
    rec[key].as_object().unwrap().len()
}

/// Through the router, the job on its own thread: what was done before the change stays done, the
/// rest stays where it is, each with a reason the starter can read.
#[tokio::test]
async fn a_long_bin_job_looks_at_rights_again_before_each_part() {
    let w = W::new().await;
    let ids = w.files("ann/Team", 2 * PART + 50);
    w.share("ann/Team", json!({"bob": "edit"})).await;
    store::pause_jobs_after_chunk(w.store());
    let started = post(&w.app, &w.ip, "/api/files/batch", &w.bob, json!({"op": "bin", "ids": ids})).await;
    assert_eq!(started.status, 202, "{}", started.json);
    let id = started.json["job"].as_str().unwrap().to_string();
    let t = Instant::now();
    while !store::job_is_parked(w.store()) {
        assert!(t.elapsed() < Duration::from_secs(60), "the first part never ended");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    w.share("ann/Team", json!({"bob": "remove"})).await;
    store::release_jobs(w.store());
    let mut status = Value::Null;
    while status["state"].as_str().is_none_or(|s| s == "running") {
        assert!(t.elapsed() < Duration::from_secs(120), "never ended: {status}");
        tokio::time::sleep(Duration::from_millis(10)).await;
        status = w.call("GET", &format!("/api/files/batch/{id}"), &w.bob).await.json;
    }
    assert_eq!((&status["state"], &status["binned"]), (&json!("done"), &json!(PART)), "{status}");
    let failed = status["failed"].as_array().unwrap();
    assert_eq!(failed.len(), PART + 50);
    assert!(failed.iter().all(|f| f["why"] == NOT_YOURS), "{}", failed[0]);
    assert_eq!(w.still_in("ann/Team", &ids), PART + 50, "the rest is where it was");
    let _ = std::fs::remove_dir_all(&w.store().root);
}

/// Only what changed counts: with "can view" the words say so, and rights that stay let it end.
#[tokio::test]
async fn a_bin_job_says_what_the_rights_are_now() {
    let w = W::new().await;
    let ids = w.files("ann/Team", PART + 20);
    w.share("ann/Team", json!({"bob": "edit"})).await;
    let whole = w.bin_job("bob", &ids[..10]);
    assert_eq!(n(&w.rest(&whole), "results"), 10, "nothing changed: all of it");
    let job = w.bin_job("bob", &ids[10..]);
    assert!(w.part(&job));
    w.share("ann/Team", json!({"bob": "view"})).await;
    let rec = w.rest(&job);
    assert_eq!((n(&rec, "results"), n(&rec, "failed")), (PART, 10));
    assert_eq!(why_each(&rec), [ONLY_VIEW]);
    // Whoever runs the server is judged as they are at the start of a job, too.
    let ids = w.files("ann/Other", 4);
    let job = w.bin_job("boss", &ids[..2]);
    assert_eq!(n(&w.rest(&job), "results"), 2, "not shared with them: as before");
    let job = w.bin_job("boss", &ids[2..]);
    w.share("ann/Other", json!({"boss": "view"})).await;
    assert_eq!(why_each(&w.rest(&job)), [ONLY_VIEW]);
    let _ = std::fs::remove_dir_all(&w.store().root);
}

/// A part cut off by a restart: what is in the Bin already counts as done (its Undo needs that),
/// whatever the rights are now; the others stay.
#[tokio::test]
async fn what_a_cut_off_part_had_done_counts_as_done() {
    let w = W::new().await;
    let ids = w.files("ann/Team", 6);
    w.share("ann/Team", json!({"bob": "edit"})).await;
    let job = w.bin_job("bob", &ids);
    // As a stop between two renames leaves it: two of the six are in the Bin, the ids not written yet.
    let index = w.store().load_index();
    job_test::STOP_AFTER_RENAMES.set(true);
    assert!(!w.part(&job));
    job_test::STOP_AFTER_RENAMES.set(false);
    for n in 2..6 {
        let name = format!("f{n:04}.txt");
        std::fs::rename(w.store().full(&format!("ann/.bin/{name}")), w.store().full(&format!("ann/Team/{name}"))).unwrap();
    }
    job_test::write_index(w.store(), &index);
    w.share("ann/Team", json!({"bob": "remove"})).await;
    {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        w.store().recover_batches();
    }
    let t = Instant::now();
    while w.job(&job)["state"] == "running" {
        assert!(t.elapsed() < Duration::from_secs(60), "never ended");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let rec = w.job(&job);
    for id in &ids[..2] {
        assert!(rec["results"][id]["bin"].is_string(), "in the Bin, with its name there: {rec}");
    }
    assert_eq!((n(&rec, "results"), n(&rec, "failed")), (2, 4), "{rec}");
    assert_eq!(w.still_in("ann/Team", &ids), 4);
    let _ = std::fs::remove_dir_all(&w.store().root);
}

#[tokio::test]
async fn a_long_move_looks_at_both_ends_again() {
    let w = W::new().await;
    let ids = w.files("ann/Team", 2 * PART);
    // The folder it goes to.
    w.share("ann/Team", json!({"bob": "edit"})).await;
    w.share("ann/Box", json!({"bob": "edit"})).await;
    let job = w.move_job("bob", &ids, "ann/Box");
    assert!(w.part(&job));
    w.share("ann/Box", json!({"bob": "view"})).await;
    let rec = w.rest(&job);
    assert_eq!((n(&rec, "results"), n(&rec, "failed")), (PART, PART));
    assert_eq!(why_each(&rec), ["You can't add files to that folder."]);
    assert_eq!((w.still_in("ann/Box", &ids), w.still_in("ann/Team", &ids)), (PART, PART));
    assert_eq!(std::fs::read_dir(w.store().full("ann/Box")).unwrap().count(), PART, "no empty names left there");
    // The folder it comes from.
    w.share("ann/Box", json!({"bob": "edit"})).await;
    let left: Vec<String> = ids[PART..].to_vec();
    let job = w.move_job("bob", &left, "ann/Box");
    w.share("ann/Team", json!({"bob": "remove"})).await;
    let rec = w.rest(&job);
    assert_eq!(why_each(&rec), [NOT_YOURS]);
    assert_eq!(w.still_in("ann/Team", &ids), PART);
    // Into one's own files: only the owner of a file may, as when it starts.
    w.share("ann/Team", json!({"bob": "edit"})).await;
    let job = w.move_job("bob", &left[..1], "bob");
    assert_eq!(why_each(&w.rest(&job)), ["Only its owner can move it into someone else's folder."]);
    // And with the rights still there it moves.
    let job = w.move_job("bob", &left, "ann/Box");
    assert_eq!(n(&w.rest(&job), "results"), PART);
    let _ = std::fs::remove_dir_all(&w.store().root);
}

/// Records from before the update carry no account: the name decides. One that names another
/// account than the one with that name now does nothing to what others shared.
#[tokio::test]
async fn a_job_belongs_to_the_account_that_started_it() {
    let w = W::new().await;
    let ids = w.files("ann/Team", 6);
    w.share("ann/Team", json!({"bob": "edit"})).await;
    let old = w.bin_job("bob", &ids[..2]);
    w.edit_job(&old, |r| {
        r.as_object_mut().unwrap().remove("account");
    });
    assert_eq!(n(&w.rest(&old), "results"), 2, "a record from before the update");
    let another = w.bin_job("bob", &ids[2..4]);
    w.edit_job(&another, |r| r["account"] = json!("somebodyelse"));
    assert_eq!(why_each(&w.rest(&another)), ["The account that started this is gone."]);
    let nobody = w.bin_job("carol", &ids[4..]);
    assert_eq!(why_each(&w.rest(&nobody)), ["The account that started this is gone."]);
    assert_eq!(w.still_in("ann/Team", &ids), 4);
    let _ = std::fs::remove_dir_all(&w.store().root);
}

/// Sign-in switched off: there is one person, and everything is theirs, also in a job from before.
#[tokio::test]
async fn without_sign_in_nothing_is_refused() {
    let w = W::new().await;
    let ids = w.files("ann/Team", 4);
    let (named, nameless) = (w.bin_job("bob", &ids[..2]), w.bin_job("", &ids[2..]));
    let off = store::Store { root: w.store().root.clone(), keep: 3, spaces: false };
    let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for job in [&named, &nameless] {
        while off.batch_step(job).unwrap() {}
        assert_eq!(n(&w.job(job), "results"), 2, "{}", w.job(job));
    }
    let _ = std::fs::remove_dir_all(&w.store().root);
}

/// One's own files, moved within one's own files: no look at who shares what is needed.
#[tokio::test]
async fn ones_own_files_cost_no_look() {
    let w = W::new().await;
    let ids = w.files("ann/Team", 2 * PART);
    let (moved, binned) = (w.move_job("ann", &ids, "ann/Box"), w.bin_job("ann", &ids));
    let before = sharing::builds_at(&w.store().root);
    assert_eq!(n(&w.rest(&moved), "results"), 2 * PART);
    assert_eq!(n(&w.rest(&binned), "results"), 2 * PART);
    assert_eq!(sharing::builds_at(&w.store().root), before);
    let _ = std::fs::remove_dir_all(&w.store().root);
}

/// A shared drive: taken out of it, the job stops. A drive that can't be read at the moment is
/// not taken for one the person is not in: the words say to try again.
#[tokio::test]
async fn a_shared_drive_is_asked_again_too() {
    let w = W::new().await;
    let (drive, space) = w.drive().await;
    let members = |m: Value| w.members(&drive, m);
    members(json!([["ann", "manager"], ["bob", "editor"]])).await;
    let ids = w.files(&space, 9);
    assert_eq!(n(&w.rest(&w.bin_job("bob", &ids[..3])), "results"), 3, "an editor may");
    let job = w.bin_job("bob", &ids[3..6]);
    let record = w.store().full(&format!("{space}/.drive.json"));
    let good = std::fs::read(&record).unwrap();
    std::fs::write(&record, b"{").unwrap();
    store::forget_kept(&record);
    sharing::bump_access_gen(&w.store().root);
    let rec = w.rest(&job);
    assert!(n(&rec, "failed") == 3 && why_each(&rec).iter().all(|y| y.ends_with("Try again.")), "{rec}");
    std::fs::write(&record, good).unwrap();
    store::forget_kept(&record);
    sharing::bump_access_gen(&w.store().root);
    let job = w.bin_job("bob", &ids[6..]);
    members(json!([["ann", "manager"]])).await;
    assert_eq!(why_each(&w.rest(&job)), [NOT_YOURS]);
    assert_eq!(w.still_in(&space, &ids), 6);
    let _ = std::fs::remove_dir_all(&w.store().root);
}

/// A long copy: the half-made copy goes, the source stays, and the starter reads why. What a folder
/// is shared with can't be changed while it is being copied; who is in a shared drive can.
#[tokio::test]
async fn a_long_copy_looks_at_rights_again_before_it_lands() {
    let w = W::new().await;
    let (drive, space) = w.drive().await;
    let team = format!("{space}/Team");
    w.files(&team, 5);
    w.members(&drive, json!([["ann", "manager"], ["bob", "viewer"]])).await;
    let id = w.transfer(true, &team, "bob/Team", "bob");
    w.copying(&id).await;
    w.members(&drive, json!([["ann", "manager"]])).await;
    let rec = w.let_go(&id).await;
    assert_eq!((&rec["result"], w.there("bob/Team")), (&json!("failed"), false), "{rec}");
    let shown = w.call("GET", &format!("/api/transfers/{id}"), &w.bob).await.json;
    assert_eq!(rec["message"], "You can no longer open \u{201c}Team\u{201d}, so it wasn't copied. Nothing was changed.");
    assert_eq!(shown["message"], crate::driveview::UNSEEN_WHY, "no name out of a drive they are not in");
    assert!(w.there(&format!("{team}/f0004.txt")));
    w.clean("bob");
    // The name was given to somebody new meanwhile.
    w.members(&drive, json!([["ann", "manager"], ["bob", "viewer"]])).await;
    let id = w.transfer(true, &team, "bob/Team", "bob");
    w.copying(&id).await;
    {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut rec = w.transfer_rec(&id);
        rec["account"] = json!("somebody-before");
        w.store().save_transfer(&id, &rec).unwrap();
    }
    assert_eq!(w.let_go(&id).await["message"], "\u{201c}Team\u{201d} wasn't copied. The account that started this is gone.");
    assert!(!w.there("bob/Team"));
    // With the rights there, it lands.
    let id = w.transfer(true, &team, "bob/Team", "bob");
    w.copying(&id).await;
    assert_eq!(w.let_go(&id).await["result"], "done");
    assert!(w.there("bob/Team/f0004.txt"));
    // A folder of one's own that is being copied: its sharing waits.
    w.files("ann/Team", 5);
    w.share("ann/Team", json!({"bob": "view"})).await;
    let id = w.transfer(true, "ann/Team", "bob/Second", "bob");
    w.copying(&id).await;
    let r = post(&w.app, &w.ip, "/api/folders/sharing?path=ann%2FTeam", &w.ann, json!({"people": {"bob": "remove"}})).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert_eq!(w.let_go(&id).await["result"], "done");
    let _ = std::fs::remove_dir_all(&w.store().root);
}

#[tokio::test]
async fn a_long_move_looks_at_rights_again_before_it_lands() {
    let w = W::new().await;
    let (drive, space) = w.drive().await;
    let (team, bx) = (format!("{space}/Team"), format!("{space}/Box"));
    let (ids, mine) = (w.files(&team, 5), w.files("bob/Mine", 3));
    let go = |src: String| {
        let (w, drive, bx) = (&w, &drive, &bx);
        async move {
            w.members(drive, json!([["ann", "manager"], ["bob", "editor"]])).await;
            let id = w.transfer(false, &src, &format!("{bx}/{}", store::base_of(&src)), "bob");
            w.copying(&id).await;
            id
        }
    };
    let view = json!([["ann", "manager"], ["bob", "viewer"]]);
    let file = format!("{team}/f0001.txt");
    for (src, ends) in [
        (team.as_str(), "so it stayed where it is. Nothing was changed."),
        (file.as_str(), "so it stayed where it is. Nothing was changed."),
        ("bob/Mine", "was going to, so it wasn't moved. Nothing was changed."),
        ("bob/Mine/f0001.txt", "was going to, so it wasn't moved. Nothing was changed."),
    ] {
        let name = format!("\u{201c}{}\u{201d}", store::base_of(src));
        let id = go(src.to_string()).await;
        w.members(&drive, view.clone()).await;
        let rec = w.let_go(&id).await;
        let starts = if src.starts_with("bob/") {
            format!("You can no longer add files to the folder {name} ")
        } else {
            format!("You can no longer move {name}, ")
        };
        assert_eq!(rec["message"], json!(format!("{starts}{ends}")), "{rec}");
        assert_eq!((w.still_in(&team, &ids), w.still_in("bob/Mine", &mine)), (5, 3));
        assert_eq!(std::fs::read_dir(w.store().full(&bx)).unwrap().count(), 0, "nothing half made and no empty name left there");
    }
    // The rights as they were: a file, then the folder.
    for src in [&file, &team] {
        let id = go(src.clone()).await;
        let rec = w.let_go(&id).await;
        assert_eq!(rec["result"], "done", "{rec}");
        assert!(!w.there(src));
    }
    assert!(w.there(&format!("{bx}/f0001.txt")) && w.there(&format!("{bx}/Team/f0004.txt")));
    let _ = std::fs::remove_dir_all(&w.store().root);
}

/// Still waiting for its turn when the server stopped: it starts again only with the rights there.
/// Not known at that moment (a list couldn't be read): it does start, and is asked before it lands.
#[tokio::test]
async fn a_waiting_copy_is_asked_before_a_restart_starts_it() {
    let w = W::new().await;
    w.files("ann/Team", 3);
    let id = w.restart_with(true, "ann/Team", "bob/One", "bob");
    assert!(job_test::progress(&id).is_none(), "not started");
    let rec = w.transfer_rec(&id);
    assert_eq!((&rec["state"], &rec["result"]), (&json!("closed"), &json!("failed")), "{rec}");
    assert_eq!(rec["message"], "You can no longer open \u{201c}Team\u{201d}, so it wasn't copied. Nothing was changed.");
    w.share("ann/Team", json!({"bob": "view"})).await;
    let id = w.restart_with(true, "ann/Team", "bob/Second", "bob");
    assert_eq!(w.ended(&id).await["result"], "done");
    assert!(w.there("bob/Second/f0002.txt"));
    sharing::bump_access_gen(&w.store().root);
    let shares = w.store().meta().join("sharing.json");
    store::forget_kept(&shares);
    store::fail_read_anywhere(&shares, 0);
    let id = w.restart_with(true, "ann/Team", "bob/TheThird", "bob");
    let rec = w.ended(&id).await;
    assert!(store::end_fail_anywhere(&shares), "the list was asked for, and that read failed");
    assert_eq!(rec["result"], "done", "{rec}");
    let _ = std::fs::remove_dir_all(&w.store().root);
}

/// Many files to another disk: "moved" is what landed there. One that was not let land stayed where
/// it is and says why, also when it was the last of them.
#[tokio::test]
async fn a_move_of_many_counts_what_landed() {
    let w = W::new().await;
    let (drive, space) = w.drive().await;
    let (team, bx) = (format!("{space}/Team"), format!("{space}/Box"));
    w.members(&drive, json!([["ann", "manager"], ["bob", "editor"]])).await;
    let ids = w.files(&team, 3);
    let (job, copies) = w.move_across("bob", &team, &ids, &bx).await;
    w.members(&drive, json!([["ann", "manager"], ["bob", "viewer"]])).await;
    for c in &copies {
        assert_eq!(w.let_go(c).await["result"], "failed");
    }
    w.rest(&job);
    let shown = w.shown(&w.bob, &job).await;
    assert_eq!((&shown["moved"], &shown["results"]), (&json!(0), &json!([])), "{shown}");
    let why: Vec<&str> = shown["failed"].as_array().unwrap().iter().map(|f| f["why"].as_str().unwrap()).collect();
    let stayed = |n: usize| format!("You can no longer move \u{201c}f000{n}.txt\u{201d}, so it stayed where it is. Nothing was changed.");
    assert_eq!(why, [stayed(0).as_str(), stayed(1).as_str(), ONLY_VIEW]);
    assert_eq!(w.still_in(&team, &ids), 3);
    assert_eq!(std::fs::read_dir(w.store().full(&bx)).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(&w.store().root);
}

/// The job is over when its last copy is, not when that starts. One that failed was not moved.
#[tokio::test]
async fn a_move_of_many_ends_with_its_last_copy() {
    let w = W::new().await;
    let (drive, space) = w.drive().await;
    let (team, bx) = (format!("{space}/Team"), format!("{space}/Box"));
    w.members(&drive, json!([["ann", "manager"], ["bob", "editor"]])).await;
    let ids = w.files(&team, 2);
    let (job, copies) = w.move_across("bob", &team, &ids, &bx).await;
    assert!(w.part(&job), "both are still being copied");
    assert_eq!(w.shown(&w.bob, &job).await["state"], "running");
    assert_eq!(w.let_go(&copies[0]).await["result"], "done");
    assert!(w.part(&job), "one still is");
    w.members(&drive, json!([["ann", "manager"], ["bob", "viewer"]])).await;
    let words = w.let_go(&copies[1]).await["message"].clone();
    let rec = w.rest(&job);
    assert_eq!((n(&rec, "results"), &rec["failed"]), (1, &json!({ids[1].as_str(): words})), "{rec}");
    assert_eq!((w.still_in(&bx, &ids), w.still_in(&team, &ids)), (1, 1));
    w.files("bob/Kept", 0);
    // Cancel for the whole job: nothing new begins; what is being copied still counts.
    let ids = w.files("bob/More", 3);
    let (job, copies) = w.move_across("bob", "bob/More", &ids, "bob/Kept").await;
    let stop = w.call("POST", &format!("/api/files/batch/{job}/cancel"), &w.bob).await;
    assert_eq!(stop.status, 200, "{}", stop.json);
    assert!(w.part(&job));
    for c in &copies {
        w.let_go(c).await;
    }
    while w.part(&job) {}
    let rec = w.job(&job);
    assert_eq!((&rec["state"], n(&rec, "results"), n(&rec, "failed")), (&json!("cancelled"), 2, 0), "{rec}");
    assert_eq!((w.still_in("bob/Kept", &ids), w.still_in("bob/More", &ids)), (2, 1));
    let _ = std::fs::remove_dir_all(&w.store().root);
}

/// A full disk ends one of them: it is not counted as moved, and says so.
#[tokio::test]
async fn a_move_of_many_onto_a_full_disk_says_what_stayed() {
    let w = W::new().await;
    let ids = w.files("bob/Mine", 2);
    w.files("bob/Kept", 0);
    w.store().test_across(&["bob/Mine/f0000.txt".to_string(), "bob/Mine/f0001.txt".to_string()]);
    job_test::next_job(w.store(), job_test::Knobs { fail_after: Some(0), ..Default::default() });
    let job = w.move_job("bob", &ids, "bob/Kept");
    assert!(w.part(&job));
    for i in &ids {
        w.ended(w.job(&job)["results"][i]["transfer"].as_str().unwrap()).await;
    }
    let rec = w.rest(&job);
    assert_eq!((n(&rec, "results"), n(&rec, "failed")), (1, 1), "{rec}");
    assert!(rec["failed"][&ids[0]].as_str().unwrap().contains("the disk is full"), "{rec}");
    assert_eq!((w.still_in("bob/Kept", &ids), w.still_in("bob/Mine", &ids)), (1, 1));
    let _ = std::fs::remove_dir_all(&w.store().root);
}

/// After a restart: a copy that is not taken up again was not moved. Of a copy whose record is gone
/// (they are kept for a day), the place of the file tells.
#[tokio::test]
async fn a_move_of_many_counts_what_landed_after_a_restart_too() {
    let w = W::new().await;
    let ids = w.files("ann/Team", 2);
    let arrived = w.files("ann/Box", 1);
    let job = w.move_job("bob", &[&ids[..], &arrived[..]].concat(), "ann/Box");
    let refused = w.restart_with(false, "ann/Team/f0000.txt", "ann/Box/g0000.txt", "bob");
    let started =
        |name: &str, copy: &str| json!({"from": format!("ann/Team/{name}"), "path": format!("ann/Box/{name}"), "name": name, "transfer": copy});
    w.edit_job(&job, |r| {
        r["next"] = json!(3);
        r["results"] = json!({
            ids[0].as_str(): started("f0000.txt", &refused), ids[1].as_str(): started("f0001.txt", "gone1"),
            arrived[0].as_str(): {"from": "ann/Other/f0000.txt", "path": "ann/Box/f0000.txt", "name": "f0000.txt", "transfer": "gone2"},
        });
    });
    {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        w.store().recover_batches();
    }
    let rec = w.closed(&job).await;
    assert_eq!((&rec["state"], n(&rec, "results"), n(&rec, "failed")), (&json!("done"), 1, 2), "{rec}");
    assert!(rec["results"][&arrived[0]].is_object());
    assert_eq!(rec["failed"][&ids[0]], w.transfer_rec(&refused)["message"]);
    assert_eq!(rec["failed"][&ids[1]], "It wasn't moved. Nothing was changed.");
    let _ = std::fs::remove_dir_all(&w.store().root);
}

/// Both places taken: the job waits, and does not look at who shares what every time it tries.
#[tokio::test]
async fn a_waiting_move_costs_no_look() {
    let w = W::new().await;
    w.share("ann/Team", json!({"bob": "edit"})).await;
    w.share("ann/Box", json!({"bob": "edit"})).await;
    let ids = w.files("ann/Team", 3);
    let (job, copies) = w.move_across("bob", "ann/Team", &ids, "ann/Box").await;
    let before = sharing::builds_at(&w.store().root);
    for _ in 0..3 {
        assert!(w.part(&job));
    }
    assert_eq!(sharing::builds_at(&w.store().root), before);
    for c in &copies {
        w.let_go(c).await;
    }
    assert!(w.part(&job), "a place is free: the third begins");
    let third = w.job(&job)["results"][&ids[2]]["transfer"].as_str().unwrap().to_string();
    w.copying(&third).await;
    w.let_go(&third).await;
    assert_eq!(n(&w.rest(&job), "results"), 3);
    assert_eq!(w.still_in("ann/Box", &ids), 3);
    let _ = std::fs::remove_dir_all(&w.store().root);
}

/// A job that has to stop (a list couldn't be read) also waits for the copies it began, and counts them.
#[tokio::test]
async fn a_move_of_many_that_stops_still_counts_its_copies() {
    let w = W::new().await;
    let (drive, space) = w.drive().await;
    let (team, bx) = (format!("{space}/Team"), format!("{space}/Box"));
    w.members(&drive, json!([["ann", "manager"], ["bob", "editor"]])).await;
    let ids = w.files(&team, 3);
    let (job, copies) = w.move_across("bob", &team, &ids, &bx).await;
    let index = w.store().meta().join("index.json");
    {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        store::forget_kept(&index);
        store::fail_read_anywhere(&index, 0);
        w.store().recover_batches();
    }
    let t = Instant::now();
    while w.job(&job)["message"].as_str().is_none_or(str::is_empty) {
        assert!(t.elapsed() < Duration::from_secs(60), "never stopped: {}", w.job(&job));
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    store::end_fail_anywhere(&index);
    assert_eq!(w.job(&job)["state"], "running", "two are still being copied");
    assert_eq!(w.let_go(&copies[0]).await["result"], "done");
    w.members(&drive, json!([["ann", "manager"], ["bob", "viewer"]])).await;
    assert_eq!(w.let_go(&copies[1]).await["result"], "failed");
    let rec = w.closed(&job).await;
    assert_eq!((&rec["state"], n(&rec, "results"), n(&rec, "failed")), (&json!("failed"), 1, 1), "{rec}");
    assert!(!rec["message"].as_str().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&w.store().root);
}

impl W {
    /// Job `job` as a stop in the middle of a part leaves it: the first `moved` of `ids` lie in `to`, the
    /// others are still in `from` with their name kept free in `to`, and nothing was saved yet.
    fn cut_off(&self, job: &str, ids: &[String], moved: usize, from: &str, to: &str) {
        let mut pending = Map::new();
        for (i, id) in ids.iter().enumerate() {
            let (a, b) = (format!("{from}/f{i:04}.txt"), format!("{to}/f{i:04}.txt"));
            if i < moved {
                std::fs::rename(self.store().full(&a), self.store().full(&b)).unwrap();
            } else {
                std::fs::write(self.store().full(&b), b"").unwrap();
            }
            pending.insert(id.clone(), json!([a, b]));
        }
        self.edit_job(job, |r| {
            r["chunk"] = json!(true);
            r["pending"] = Value::Object(pending);
        });
    }
    fn restart(&self) {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        self.store().recover_batches();
    }
    /// ann shares file `id` with bob and turns its link on: the link's token.
    async fn share_file(&self, id: &str) -> String {
        let r = post(&self.app, &self.ip, &format!("/api/files/{id}/sharing"), &self.ann, json!({"people": {"bob": "edit"}, "public": {"on": true}}))
            .await;
        assert_eq!(r.status, 200, "{}", r.json);
        r.json["public"]["token"].as_str().unwrap().to_string()
    }
    /// What bob gets for file `id`, and anybody for its link.
    async fn seen(&self, id: &str, token: &str) -> (u16, u16) {
        let link = self.call("GET", &format!("/api/public/{token}"), "").await.status;
        (self.call("GET", &format!("/api/files/{id}"), &self.bob).await.status, link)
    }
    /// Whether the lists of who shares what and of links still name file `id`.
    fn still_listed(&self, id: &str) -> bool {
        ["sharing.json", "publiclinks.json"].iter().any(|f| std::fs::read_to_string(self.store().meta().join(f)).unwrap().contains(id))
    }
    /// How many times the file's Activity says it was moved.
    async fn times_moved(&self, id: &str) -> usize {
        let r = self.call("GET", &format!("/api/files/{id}/activity"), &self.ann).await;
        r.json["activity"].as_array().unwrap_or_else(|| panic!("{}", r.json)).iter().filter(|e| e["kind"] == "moved").count()
    }
}

/// A move of many that a stop cut off ends as any other: what follows a move follows for the files
/// that lay there before the stop too.
#[tokio::test]
async fn a_cut_off_move_of_many_ends_like_any_other() {
    let w = W::new().await;
    let (drive, space) = w.drive().await;
    let ids = w.files("ann/Team", 3);
    let mut tokens = Vec::new();
    for id in &ids {
        tokens.push(w.share_file(id).await);
        assert_eq!(w.seen(id, tokens.last().unwrap()).await, (200, 200));
        assert!(w.still_listed(id));
    }
    let bx = format!("{space}/Box");
    let job = w.move_job("ann", &ids, &bx);
    w.cut_off(&job, &ids, 2, "ann/Team", &bx);
    w.restart();
    let rec = w.closed(&job).await;
    assert_eq!((&rec["state"], n(&rec, "results"), n(&rec, "failed")), (&json!("done"), 3, 0), "{rec}");
    assert_eq!(w.still_in(&bx, &ids), 3);
    for (i, id) in ids.iter().enumerate() {
        let (bob, link) = w.seen(id, &tokens[i]).await;
        assert!(bob != 200 && link != 200, "file {i}: {bob} {link}");
        assert!(!w.still_listed(id), "file {i}: its old sharing is still in the lists");
        assert_eq!(w.times_moved(id).await, 1, "file {i}");
    }
    let feed = w.call("GET", &format!("/api/drives/{drive}/activity"), &w.ann).await.json.to_string();
    assert_eq!(feed.matches("moved_in").count(), 2, "one line for each part: {feed}");
    // Among her own files nothing about them changes.
    let ids = w.files("ann/Other", 2);
    let token = w.share_file(&ids[0]).await;
    let job = w.move_job("ann", &ids, "ann/Box");
    w.cut_off(&job, &ids, 1, "ann/Other", "ann/Box");
    w.restart();
    assert_eq!(n(&w.closed(&job).await, "results"), 2);
    assert_eq!(w.seen(&ids[0], &token).await, (200, 200));
    assert_eq!((w.times_moved(&ids[0]).await, w.times_moved(&ids[1]).await), (1, 1));
    let _ = std::fs::remove_dir_all(&w.store().root);
}

impl W {
    /// A start at which `list` can't be read; it can again right after.
    async fn restart_without(&self, list: &str) {
        let list = self.store().meta().join(list);
        store::forget_kept(&list);
        store::fail_read_anywhere(&list, usize::MAX);
        self.restart();
        store::end_fail_anywhere(&list);
        // Long enough for a job that went on all the same to have done its next part.
        tokio::time::sleep(Duration::from_millis(1000)).await;
    }
    /// The files are looked through, as while the server runs.
    fn walk(&self) {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        self.store().synced_index().unwrap();
    }
    /// The ids the list of files has for `path`.
    fn ids_at(&self, path: &str) -> Vec<String> {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        self.store().load_index().into_iter().filter(|(_, p)| p == path).map(|(id, _)| id).collect()
    }
    /// The job ended: `moved` of its files moved, each other one was left with a reason.
    async fn finished_later(&self, job: &str, moved: usize, left: usize) {
        let rec = self.closed(job).await;
        assert_eq!((&rec["state"], n(&rec, "results"), n(&rec, "failed")), (&json!("done"), moved, left), "{rec}");
        assert_eq!(why_each(&rec), ["The server stopped during this move and could not finish it. Look for this file in both folders."]);
    }
}

/// The list of files, or who shares what, can't be read at two starts: the job stays as it is. The next
/// start finishes what had moved, if anything, moves nothing more and ends the job.
#[tokio::test]
async fn a_cut_off_move_of_many_waits_for_the_next_start_when_a_list_cannot_be_read() {
    for (list, moved) in [("index.json", 0), ("index.json", 1), ("sharing.json", 1)] {
        let w = W::new().await;
        let (_, space) = w.drive().await;
        let ids = w.files("ann/Team", 3);
        let token = w.share_file(&ids[0]).await;
        let bx = format!("{space}/Box");
        let job = w.move_job("ann", &ids, &bx);
        // The third file's part had not begun.
        w.cut_off(&job, &ids[..2], moved, "ann/Team", &bx);
        for _ in 0..2 {
            w.restart_without(list).await;
            let rec = w.job(&job);
            assert_eq!((n(&rec, "pending"), n(&rec, "results")), (2, 0), "{list}: {rec}");
        }
        w.restart();
        w.finished_later(&job, moved, 3 - moved).await;
        let shared = moved == 0;
        assert_eq!((w.seen(&ids[0], &token).await == (200, 200), w.still_listed(&ids[0])), (shared, shared), "{list}");
        assert_eq!((w.times_moved(&ids[0]).await, w.still_in(&bx, &ids), w.still_in("ann/Team", &ids)), (moved, moved, 3 - moved), "{list}");
        let _ = std::fs::remove_dir_all(&w.store().root);
    }
}

/// Between the two starts ann takes the file back and shares it again: that stays.
#[tokio::test]
async fn a_later_start_leaves_a_file_that_was_taken_back() {
    let w = W::new().await;
    let (_, space) = w.drive().await;
    let ids = w.files("ann/Team", 3);
    let bx = format!("{space}/Box");
    let job = w.move_job("ann", &ids, &bx);
    w.cut_off(&job, &ids[..2], 1, "ann/Team", &bx);
    w.restart_without("sharing.json").await;
    let r = w.call("POST", &format!("/api/files/{}/move?folder={}", ids[0], enc("ann/Team")), &w.ann).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let token = w.share_file(&ids[0]).await;
    w.walk();
    w.restart();
    w.finished_later(&job, 0, 3).await;
    assert_eq!(w.still_in("ann/Team", &ids), 3);
    assert_eq!(w.seen(&ids[0], &token).await, (200, 200));
    let _ = std::fs::remove_dir_all(&w.store().root);
}

/// Between the two starts the file goes elsewhere and another one takes its place: neither is touched,
/// whether or not the other one has an id yet.
#[tokio::test]
async fn a_later_start_leaves_another_file_at_the_same_place() {
    for listed in [true, false] {
        let w = W::new().await;
        let (_, space) = w.drive().await;
        let ids = w.files("ann/Team", 3);
        let (bx, at) = (format!("{space}/Box"), format!("{space}/Box/f0000.txt"));
        let job = w.move_job("ann", &ids, &bx);
        w.cut_off(&job, &ids[..2], 1, "ann/Team", &bx);
        w.restart_without("sharing.json").await;
        let r = w.call("POST", &format!("/api/files/{}/move?folder={}", ids[0], enc("ann/Other")), &w.ann).await;
        assert_eq!(r.status, 200, "{}", r.json);
        std::fs::write(w.store().full(&at), b"another").unwrap();
        if listed {
            w.walk();
        }
        let (other, moved) = (w.ids_at(&at), w.times_moved(&ids[0]).await);
        assert!(other.len() == usize::from(listed) && !other.contains(&ids[0]));
        w.restart();
        w.finished_later(&job, 0, 3).await;
        assert_eq!((w.ids_at(&at), w.ids_at("ann/Other/f0000.txt")), (other, vec![ids[0].clone()]));
        assert_eq!(w.times_moved(&ids[0]).await, moved);
        let _ = std::fs::remove_dir_all(&w.store().root);
    }
}

/// A moved file gets its own id back at a later start. If it was given a new one meanwhile, it keeps that,
/// with who may see it, and nothing more is moved, also when the job's record doesn't say that it waited.
#[tokio::test]
async fn a_later_start_never_takes_an_id_away() {
    for (new_id, noted) in [(false, true), (true, true), (true, false)] {
        let w = W::new().await;
        let ids = w.files("ann/Team", 3);
        let mut token = w.share_file(&ids[0]).await;
        let job = w.move_job("ann", &ids, "ann/Box");
        w.cut_off(&job, &ids[..2], 1, "ann/Team", "ann/Box");
        w.restart_without("index.json").await;
        let mut has = vec![ids[0].clone()];
        if new_id {
            w.walk();
            has = w.ids_at("ann/Box/f0000.txt");
            assert!(has.len() == 1 && has[0] != ids[0], "{has:?}");
            token = w.share_file(&has[0]).await;
        }
        if !noted {
            w.edit_job(&job, |r| drop(r.as_object_mut().unwrap().remove("waited")));
        }
        w.restart();
        let moved = usize::from(!new_id);
        w.finished_later(&job, moved, 3 - moved).await;
        assert_eq!(w.ids_at("ann/Box/f0000.txt"), has, "new id: {new_id}, noted: {noted}");
        assert_eq!(w.seen(&has[0], &token).await, (200, 200), "new id: {new_id}, noted: {noted}");
        assert_eq!(w.still_in("ann/Team", &ids), 2);
        let _ = std::fs::remove_dir_all(&w.store().root);
    }
}
