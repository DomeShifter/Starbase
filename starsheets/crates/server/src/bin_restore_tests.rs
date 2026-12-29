//! Card 586: things put back from other people's Bins, by whoever deleted them there: one by one and as a job,
//! through the real router; the stops inside a chunk step by step.

use super::*;
use crate::folder_ident_tests::enc;
use crate::store::job_test::{BackItem, STOP_AFTER_RENAMES, STOP_BACK_AT};

/// ann, cem and boss each let bob edit a folder with ten pictures of the same names; ann's lies in one whose
/// name bob may not read. ann also shares one picture on its own.
async fn shelves(name: &str) -> World {
    let store = Store { root: crate::testapp::temp_folder(&format!("binback-{name}")), keep: 3, spaces: true };
    for u in ["boss", "ann", "bob", "cem"] {
        auth::add(&store, u, u, &format!("{u}password1")).unwrap();
    }
    let w = World { app: Arc::new(App::for_test(store).build()), ip: "10.8.6.6".into() };
    for (shade, folder) in SHELVES.iter().enumerate() {
        for n in 0..10 {
            w.put(&format!("{folder}/p{n}.jpg"), &picture((shade * 10 + n) as u8 + 1));
        }
    }
    w.put("ann/One/single.jpg", &picture(90));
    w.put("bob/Own/mine.jpg", &picture(91));
    w.scan();
    for folder in SHELVES {
        w.share_folder(folder, &[("bob", Role::Edit)], Role::None);
    }
    w.share(Item::File(&w.id("ann/One/single.jpg")), &[("bob", Role::Edit)], Role::None);
    w
}

const SHELVES: [&str; 3] = ["ann/ZZSECRETup/Trip", "cem/Pics", "boss/Pics"];
const NOT_THERE: &str = "It is no longer in the Bin.";
const ALREADY: &str = "It was already in the Bin.";
const LOST: &str = "You can't put that back any more: you no longer have edit access to where it was.";

impl World {
    /// `who` deletes `ids`: the rows of the answer, which are what an Undo sends back.
    async fn binned(&self, who: &str, ids: &[String]) -> Vec<Value> {
        let g = self.ask(who, "POST", "/api/files/batch", json!({"op": "bin", "ids": ids})).await;
        assert_eq!(g.status, 202, "{}", g.json);
        let v = self.ended(who, g.json["job"].as_str().unwrap()).await;
        assert_eq!((&v["state"], &v["binned"]), (&json!("done"), &json!(ids.len())), "{v}");
        v["results"].as_array().unwrap().clone()
    }
    /// `who` puts `rows` back as a job, to its end. What is kept of it has the places as they may read them.
    async fn put_back(&self, who: &str, rows: &[Value]) -> Value {
        let g = self.ask(who, "POST", "/api/files/batch", json!({"op": "restore", "items": rows})).await;
        assert_eq!(g.status, 202, "{}", g.json);
        let job = g.json["job"].as_str().unwrap();
        let v = self.ended(who, job).await;
        let kept = self.store().load_json(&self.store().meta().join("batches.json"))[job]["results"].clone();
        assert!(kept.is_object() && (who == "ann" || !kept.to_string().contains(SECRET)), "{kept}");
        v
    }
    /// The same job, not started: the test takes its steps.
    fn job_of(&self, who: &str, rows: &[Value]) -> String {
        let f = |r: &Value, k: &str| r[k].as_str().unwrap_or("").to_string();
        let items: Vec<BackItem> = rows
            .iter()
            .map(|r| BackItem { space: f(r, "space"), name: f(r, "bin"), original: f(r, "original"), id: f(r, "id"), job: f(r, "job") })
            .collect();
        self.store().create_restore_of(who, who, &items).unwrap()
    }
    fn step(&self, job: &str) -> bool {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        self.store().batch_step(job).unwrap()
    }
    fn restart(&self) {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        self.store().recover_batches();
    }
    fn bins(&self) -> serde_json::Map<String, Value> {
        self.store().load_json(&self.store().meta().join("bin.json"))
    }
    fn at(&self, id: &str) -> Option<String> {
        self.store().load_index().get(id).cloned()
    }
    /// How often Activity says that `id` was put back, and by whom.
    fn put_back_lines(&self, id: &str) -> Vec<String> {
        let all = crate::activity::list(self.store(), id);
        all["activity"].as_array().unwrap().iter().filter(|e| e["kind"] == "put_back").map(|e| e["by"].as_str().unwrap().to_string()).collect()
    }
    async fn single(&self, who: &str, row: &Value) -> Got {
        let f = |k: &str| enc(row[k].as_str().unwrap_or(""));
        let uri = format!("/api/bin/restore?space={}&name={}&expect={}&id={}&exact=1", f("space"), f("bin"), f("original"), f("id"));
        self.ask(who, "POST", &uri, Value::Null).await
    }
}

fn all_paths() -> Vec<String> {
    SHELVES.iter().flat_map(|f| (0..10).map(move |n| format!("{f}/p{n}.jpg"))).collect()
}

/// Thirty pictures of three people, equal names: each goes to its owner's Bin and one Undo brings all back,
/// with their ids and one line in Activity; a second Undo says they are back and moves nothing.
#[tokio::test]
async fn thirty_of_three_people_go_and_come_back() {
    let w = shelves("thirty").await;
    let paths = all_paths();
    let ids = w.ids(&paths.iter().map(String::as_str).collect::<Vec<_>>());
    let bytes: Vec<_> = paths.iter().map(|p| w.bytes(p)).collect();
    let rows = w.binned("bob", &ids).await;
    assert!(paths.iter().all(|p| !w.store().full(p).exists()));
    for owner in ["ann", "cem", "boss"] {
        assert_eq!(rows.iter().filter(|r| r["space"] == owner).count(), 10, "in {owner}'s Bin");
    }
    assert!(!json!(rows).to_string().contains(SECRET), "{rows:?}");
    let v = w.put_back("bob", &rows).await;
    assert_eq!((&v["state"], &v["restored"], &v["failed"]), (&json!("done"), &json!(30), &json!([])), "{v}");
    assert!(!v.to_string().contains(SECRET), "{v}");
    for ((id, path), was) in ids.iter().zip(&paths).zip(&bytes) {
        assert_eq!(w.at(id).as_ref(), Some(path));
        assert!(w.bytes(path) == *was, "{path}: another picture");
        assert_eq!(w.put_back_lines(id), ["bob"], "{path}");
    }
    assert!(w.bins().is_empty());
    let v = w.put_back("bob", &rows).await;
    assert_eq!((&v["restored"], &v["failed"]), (&json!(30), &json!([])), "{v}");
    assert!(v["results"].as_array().unwrap().iter().all(|r| r["already"] == json!(true)), "{v}");
    assert!(!v.to_string().contains(SECRET), "{v}");
    assert!(ids.iter().zip(&paths).all(|(id, p)| w.at(id).as_ref() == Some(p) && w.put_back_lines(id).len() == 1));
}

/// One by one: the id says which is meant, a second Undo says it is back, another's id finds nothing.
#[tokio::test]
async fn one_undo_is_about_one_picture() {
    let w = shelves("single").await;
    let ids = w.ids(&["ann/ZZSECRETup/Trip/p0.jpg", "ann/ZZSECRETup/Trip/p1.jpg"]);
    let rows = w.binned("bob", &ids).await;
    let mut wrong = rows[0].clone();
    wrong["id"] = json!(ids[1]);
    let g = w.single("bob", &wrong).await;
    assert_eq!(g.status, 404, "{}", g.json);
    let g = w.single("bob", &rows[0]).await;
    assert_eq!((g.status, &g.json["already"]), (200, &Value::Null), "{}", g.json);
    let g = w.single("bob", &rows[0]).await;
    assert_eq!((g.status, &g.json["already"]), (200, &json!(true)), "{}", g.json);
    assert!(!g.json.to_string().contains(SECRET), "{}", g.json);
    // Who may not open it isn't told that it is back.
    assert_eq!(w.single("cem", &rows[0]).await.status, 404);
    assert_eq!((w.at(&ids[0]).as_deref(), w.at(&ids[1])), (Some("ann/ZZSECRETup/Trip/p0.jpg"), None));
    assert_eq!(w.put_back_lines(&ids[0]), ["bob"]);
}

/// What belongs to a picture is still there after the round trip: who it is shared with, its public link, the
/// album it is in and the name given to a face.
#[tokio::test]
async fn what_belongs_to_a_picture_survives_the_round_trip() {
    let w = shelves("trip").await;
    let path = "ann/ZZSECRETup/Trip/p3.jpg";
    let id = w.id(path);
    w.ok("ann", "POST", "/api/photos/enable?folder=ann/ZZSECRETup/Trip", json!({})).await;
    w.ok("boss", "POST", "/api/photos/faces", json!({"on": true})).await;
    crate::photos::access_people_tests::seed_face(&w.app, path, 0).await;
    let shared = json!({"people": {"cem": "view"}, "public": {"on": true}});
    let token = w.ok("ann", "POST", &format!("/api/files/{id}/sharing"), shared).await["public"]["token"].as_str().unwrap().to_string();
    let album = w.ok("ann", "POST", "/api/photos/albums", json!({"name": "Best", "files": [id]})).await["id"].as_str().unwrap().to_string();
    let of = format!("/api/photos/faces/{id}");
    let people = w.ok("ann", "GET", "/api/photos/people?min=1", Value::Null).await;
    let face = w.ok("ann", "GET", &of, Value::Null).await;
    let person = face["faces"][0]["person"].as_str().or(people["groups"][0]["id"].as_str()).unwrap_or_else(|| panic!("{people} {face}"));
    w.ok("ann", "POST", &format!("/api/photos/people/{person}/name"), json!({"name": "Sam"})).await;
    let (sharing, in_album, link) = (format!("/api/files/{id}/sharing"), format!("/api/photos/albums/{album}"), format!("/api/public/{token}"));
    let look = async || {
        let s = w.ok("ann", "GET", &sharing, Value::Null).await;
        let a = w.ok("ann", "GET", &in_album, Value::Null).await;
        (s["people"].clone(), s["public"].clone(), a.to_string().contains(&id), w.ok("ann", "GET", &of, Value::Null).await)
    };
    let before = look().await;
    assert!(before.2 && before.3.to_string().contains("Sam") && before.0.to_string().contains("cem"), "control: {before:?}");
    assert_eq!(w.ask("cem", "GET", &link, Value::Null).await.status, 200, "control");
    let rows = w.binned("bob", std::slice::from_ref(&id)).await;
    assert_ne!(w.ask("cem", "GET", &link, Value::Null).await.status, 200, "no link to the Bin");
    assert_eq!(w.put_back("bob", &rows).await["restored"], json!(1));
    assert_eq!(look().await, before);
    assert_eq!(w.ask("cem", "GET", &link, Value::Null).await.status, 200, "the same link opens it");
}

/// A picture shared on its own: Edit on the picture is enough, as long as it lasts. The right is looked up when
/// it goes back, also in the middle of a job.
#[tokio::test]
async fn the_right_is_looked_up_when_it_goes_back() {
    let w = shelves("rights").await;
    let single = w.id("ann/One/single.jpg");
    let rows = w.binned("bob", std::slice::from_ref(&single)).await;
    assert_eq!(w.put_back("bob", &rows).await["restored"], json!(1));
    let rows = w.binned("bob", std::slice::from_ref(&single)).await;
    w.share(Item::File(&single), &[("bob", Role::Comment)], Role::None);
    let v = w.put_back("bob", &rows).await;
    assert_eq!((&v["restored"], &v["failed"][0]["why"]), (&json!(0), &json!(LOST)), "{v}");
    assert_eq!(w.single("bob", &rows[0]).await.status, 403);
    assert!(!v.to_string().contains(SECRET) && w.at(&single).is_none());
    // ann's go back, then cem's share ends.
    let ids = w.ids(&["ann/ZZSECRETup/Trip/p0.jpg", "cem/Pics/p0.jpg", "ann/ZZSECRETup/Trip/p1.jpg", "cem/Pics/p1.jpg"]);
    let rows = w.binned("bob", &ids).await;
    let job = w.job_of("bob", &rows);
    assert!(w.step(&job));
    w.share_folder("cem/Pics", &[("bob", Role::View)], Role::None);
    while w.step(&job) {}
    let v = w.status("bob", &job).await;
    assert_eq!((&v["state"], &v["restored"]), (&json!("done"), &json!(2)), "{v}");
    for id in [&ids[1], &ids[3]] {
        let row = rows.iter().find(|r| r["id"] == json!(id)).unwrap();
        let said = v["failed"].as_array().unwrap().iter().find(|f| f["bin"] == row["bin"] && f["space"] == "cem");
        assert_eq!(said.unwrap_or_else(|| panic!("{v}"))["why"], LOST);
        assert!(w.at(id).is_none());
    }
    assert!(w.at(&ids[0]).is_some() && w.at(&ids[2]).is_some());
}

/// What bob didn't delete reads as a made-up name does; and an account made again under his name is not him.
#[tokio::test]
async fn others_deletes_are_not_told_from_nothing() {
    let w = shelves("others").await;
    let ids = w.ids(&["cem/Pics/p0.jpg", "cem/Pics/p1.jpg"]);
    let cems = w.binned("cem", &ids[..1]).await;
    let bobs = w.binned("bob", &ids[1..]).await;
    let mut theirs = cems[0].clone();
    theirs["space"] = json!("cem");
    let made_up = json!({"space": "cem", "bin": "nothing.jpg", "id": "made-up"});
    let nobody = json!({"space": "nobody", "bin": "nothing.jpg"});
    let v = w.put_back("bob", &[theirs.clone(), made_up, nobody]).await;
    let whys: Vec<&Value> = v["failed"].as_array().unwrap().iter().map(|f| &f["why"]).collect();
    assert_eq!(whys, [NOT_THERE; 3], "{v}");
    assert_eq!(w.single("bob", &theirs).await.status, 404);
    {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut bins = w.bins();
        bins[&format!("cem/{}", bobs[0]["bin"].as_str().unwrap())]["deleted_by_id"] = json!("an account that was removed");
        w.store().save_json(&w.store().meta().join("bin.json"), &Value::Object(bins)).unwrap();
    }
    let v = w.put_back("bob", &bobs).await;
    assert_eq!((&v["restored"], &v["failed"][0]["why"]), (&json!(0), &json!(NOT_THERE)), "{v}");
    // The owner puts back what others deleted there, as before.
    let v = w.put_back("cem", &[bobs[0].clone(), theirs]).await;
    assert_eq!((&v["restored"], &v["failed"]), (&json!(2), &json!([])), "{v}");
    assert!(ids.iter().all(|id| w.at(id).is_some() && w.put_back_lines(id) == ["cem"]));
}

/// A stop at each place inside a chunk: after the next start every picture is in one place, with its id and
/// its bytes, and Activity says it once.
#[tokio::test]
async fn a_stop_anywhere_leaves_each_picture_in_one_place() {
    let w = shelves("stops").await;
    let paths = ["ann/ZZSECRETup/Trip/p0.jpg", "cem/Pics/p0.jpg", "ann/ZZSECRETup/Trip/p1.jpg", "cem/Pics/p1.jpg"];
    let ids = w.ids(&paths);
    let bytes = paths.map(|p| w.bytes(p));
    for (round, step) in [0u8, 1, 2, 3].into_iter().enumerate() {
        let rows = w.binned("bob", &ids).await;
        let job = w.job_of("bob", &rows);
        STOP_BACK_AT.set(Some(step));
        assert!(!w.step(&job), "stopped");
        STOP_BACK_AT.set(None);
        w.restart();
        let v = w.ended("bob", &job).await;
        assert_eq!((&v["restored"], &v["failed"]), (&json!(4), &json!([])), "stop {step}: {v}");
        assert!(!v.to_string().contains(SECRET), "{v}");
        for ((id, path), was) in ids.iter().zip(paths).zip(&bytes) {
            assert_eq!(w.at(id).as_deref(), Some(path), "stop {step}");
            assert!(w.bytes(path) == *was, "stop {step}: {path}");
            assert_eq!(w.put_back_lines(id).len(), round + 1, "stop {step}: {path}");
        }
        assert!(w.bins().is_empty(), "stop {step}");
    }
}

/// Stopped after the moves; before the next start its owner gave the picture another name and put another one
/// at its place. That other one is not taken for the first. In a person's own Bin too.
#[tokio::test]
async fn another_file_at_the_place_never_gets_the_id() {
    for (who, path) in [("bob", "ann/One/single.jpg"), ("bob", "bob/Own/mine.jpg")] {
        let w = shelves("inode").await;
        let id = w.id(path);
        let rows = w.binned(who, std::slice::from_ref(&id)).await;
        let job = w.job_of(who, &rows);
        STOP_BACK_AT.set(Some(1));
        w.step(&job);
        STOP_BACK_AT.set(None);
        let (place, renamed) = (w.store().full(path), w.store().full(path).with_file_name("renamed.jpg"));
        std::fs::rename(&place, &renamed).unwrap();
        w.put(path, &picture(99));
        w.restart();
        let v = w.ended(who, &job).await;
        assert_eq!((&v["restored"], v["failed"].as_array().unwrap().len()), (&json!(0), 1), "{path}: {v}");
        let index = w.scan();
        assert_ne!(index.get(&id).map(String::as_str), Some(path), "{path}: the other picture has its id");
        assert!(w.bytes(path) == picture(99) && renamed.is_file());
        assert!(w.put_back_lines(&id).is_empty());
    }
}

/// The Bin is away at the start after a stop: nothing is decided, and the start after that finishes it.
#[tokio::test]
async fn a_bin_that_is_away_is_waited_for() {
    let w = shelves("away").await;
    let path = "ann/ZZSECRETup/Trip/p0.jpg";
    let id = w.id(path);
    let rows = w.binned("bob", std::slice::from_ref(&id)).await;
    let job = w.job_of("bob", &rows);
    STOP_BACK_AT.set(Some(1));
    w.step(&job);
    STOP_BACK_AT.set(None);
    let (bin, away) = (w.store().full("ann/.bin"), w.store().full("ann/.away"));
    std::fs::rename(&bin, &away).unwrap();
    w.restart();
    assert!(job_test::job_state(w.store(), &job) == json!("running") && w.at(&id).is_none());
    std::fs::rename(&away, &bin).unwrap();
    w.restart();
    assert_eq!(w.ended("bob", &job).await["restored"], json!(1));
    assert_eq!((w.at(&id).as_deref(), w.put_back_lines(&id).len()), (Some(path), 1));
}

/// A shared drive: any Editor puts back what another deleted, a Viewer nothing.
#[tokio::test]
async fn a_drives_editor_puts_back_what_another_deleted() {
    let w = shelves("drive").await;
    let (drive, id) = w.drive_picture().await;
    let mut rows = w.binned("ann", std::slice::from_ref(&id)).await;
    rows[0]["space"] = json!(format!("+{drive}"));
    let v = w.put_back("cem", &rows).await;
    assert_eq!((&v["restored"], v["failed"].as_array().unwrap().len()), (&json!(0), 1), "a Viewer: {v}");
    let v = w.put_back("bob", &rows).await;
    assert_eq!((&v["restored"], &v["failed"]), (&json!(1), &json!([])), "an Editor: {v}");
    assert_eq!(w.put_back_lines(&id), ["bob"]);
}

/// Before anything goes: which of the pictures may, and into whose Bins. The answer changes nothing, and of
/// the rest it says only that they are not among them.
#[tokio::test]
async fn the_question_before_says_what_may_go_and_whose_bin() {
    let w = shelves("ask").await;
    w.put("ann/Seen/look.jpg", &picture(92));
    w.put("ann/ZZSECRETup/private.jpg", &picture(93));
    w.scan();
    w.share_folder("ann/Seen", &[("bob", Role::View)], Role::None);
    let may = w.ids(&["ann/ZZSECRETup/Trip/p0.jpg", "ann/ZZSECRETup/Trip/p1.jpg", "cem/Pics/p0.jpg", "bob/Own/mine.jpg"]);
    let mut not = w.ids(&["ann/Seen/look.jpg", "ann/ZZSECRETup/private.jpg", "ann/ZZSECRETup/Trip/p2.jpg"]);
    w.ok("ann", "POST", "/api/photos/locked/add", json!({"files": [not[2]]})).await;
    // Shared on its own: the folder it goes back to isn't shared with bob.
    let single = w.id("ann/One/single.jpg");
    not.push("0123456789abcdef".into());
    let all: Vec<String> = may.iter().chain(&not).chain([&single, &may[0]]).cloned().collect();
    let v = w.ok("bob", "POST", "/api/files/batch", json!({"op": "ask_bin", "ids": all})).await;
    let has = |id: &String| v["may"].get(id).is_some();
    assert!(may.iter().all(has) && !not.iter().any(has), "{v}");
    let whose: Vec<&str> = may.iter().map(|id| v["may"][id].as_str().unwrap()).collect();
    assert_eq!(whose, ["ann", "ann", "cem", "bob"], "{v}");
    assert!(!v.to_string().contains(SECRET) && not.iter().all(|id| !v.to_string().contains(id)), "{v}");
    assert!(w.bins().is_empty() && may.iter().all(|id| w.at(id).is_some()), "asking changed something");
    // What it says may go does go, and all of it comes back.
    let go: Vec<String> = v["may"].as_object().unwrap().keys().cloned().collect();
    let g = w.ask("bob", "POST", "/api/files/batch", json!({"op": "bin", "ids": go, "bins": ["ann", "bob", "cem"]})).await;
    let v = w.ended("bob", g.json["job"].as_str().unwrap()).await;
    assert_eq!((&v["binned"], &v["failed"]), (&json!(go.len()), &json!([])), "{v}");
    let mut rows = v["results"].as_array().unwrap().clone();
    for r in rows.iter_mut().filter(|r| !r["space"].is_string()) {
        r["space"] = json!("bob");
    }
    let v = w.put_back("bob", &rows).await;
    assert_eq!((&v["restored"], &v["failed"]), (&json!(go.len()), &json!([])), "{v}");
    assert!(go.iter().all(|id| w.at(id).is_some()));
}

/// The person said yes to cem's Bin. What isn't in cem's folder any more by then, or can't be brought back, stays.
#[tokio::test]
async fn a_job_keeps_to_the_bins_that_were_said() {
    let w = shelves("said").await;
    let ids = w.ids(&["cem/Pics/p0.jpg", "ann/ZZSECRETup/Trip/p0.jpg", "cem/Pics/p1.jpg"]);
    w.ok("cem", "POST", "/api/photos/locked/add", json!({"files": [ids[2]]})).await;
    let g = w.ask("bob", "POST", "/api/files/batch", json!({"op": "bin", "ids": ids, "bins": ["cem"], "mark": "m1"})).await;
    assert_eq!(g.status, 202, "{}", g.json);
    let v = w.ended("bob", g.json["job"].as_str().unwrap()).await;
    assert_eq!((&v["binned"], v["failed"].as_array().unwrap().len()), (&json!(1), 2), "{v}");
    assert!(v.to_string().contains("moved to another person's folder") && !v.to_string().contains(SECRET), "{v}");
    // The page that got no answer to its start finds the job by its own mark.
    let mine = w.ok("bob", "GET", "/api/files/batch", Value::Null).await;
    assert_eq!((&mine[0]["mark"], mine.as_array().unwrap().len()), (&json!("m1"), 1), "{mine}");
    assert_eq!(w.in_bins_of(&ids[0]), ["cem"]);
    assert!(w.at(&ids[1]).is_some() && w.at(&ids[2]).is_some());
}

/// In a shared drive an Editor may, a Viewer gets none.
#[tokio::test]
async fn the_question_before_in_a_shared_drive() {
    let w = shelves("ask-drive").await;
    let (drive, id) = w.drive_picture().await;
    let ask = json!({"op": "ask_bin", "ids": [id]});
    let v = w.ok("cem", "POST", "/api/files/batch", ask.clone()).await;
    assert_eq!(v, json!({"may": {}}), "a Viewer");
    let v = w.ok("bob", "POST", "/api/files/batch", ask).await;
    assert_eq!(v["may"][&id], json!(format!("+{drive}")), "an Editor: {v}");
}

/// Whoever deletes something while a job is still on its way to it did that themselves: the job doesn't count
/// it and its Undo leaves it. In a person's own Bin and in a shared drive.
#[tokio::test]
async fn what_another_put_in_the_bin_is_not_the_jobs() {
    let w = shelves("meanwhile").await;
    let (drive, pic) = w.drive_picture().await;
    let people = json!([["ann", "manager"], ["bob", "editor"], ["cem", "editor"]]);
    let version = w.ok("ann", "GET", &format!("/api/drives/{drive}"), Value::Null).await["version"].clone();
    w.ok("ann", "PUT", &format!("/api/drives/{drive}/members"), json!({"members": people, "version": version})).await;
    // (whose folder, who starts the job, who deletes one in between)
    for (folder, space, starter, other) in [("cem/Pics", "cem", "bob", "cem"), (&*format!("+{drive}/Pics"), &*format!("+{drive}"), "ann", "cem")] {
        for n in 0..205 {
            std::fs::write(w.store().full(&format!("{folder}/x{n:03}.txt")), format!("{folder} {n}")).unwrap();
        }
        let index = w.scan();
        let mut ids: Vec<(String, String)> = index.into_iter().filter(|(_, p)| p.starts_with(&format!("{folder}/x"))).map(|(i, p)| (p, i)).collect();
        ids.sort();
        let ids: Vec<String> = ids.into_iter().map(|(_, id)| id).collect();
        assert_eq!(ids.len(), 205);
        let job = w.waiting_bin(starter, &ids);
        assert!(w.step(&job), "the first chunk");
        let theirs = &ids[202];
        w.binned(other, std::slice::from_ref(theirs)).await;
        while w.step(&job) {}
        let v = w.status(starter, &job).await;
        assert_eq!((&v["state"], &v["binned"], &v["done"]), (&json!("done"), &json!(204), &json!(205)), "{folder}: {}", v["failed"]);
        assert_eq!(v["failed"], json!([{"id": theirs, "why": ALREADY, "already": true}]), "{folder}");
        assert_eq!(w.binned_lines(theirs), [other], "{folder}");
        let rows = v["results"].as_array().unwrap();
        assert!(rows.len() == 204 && rows.iter().all(|r| r["id"] != json!(theirs)), "{folder}");
        let rows: Vec<Value> = rows.iter().cloned().map(|mut r| (r["space"] = json!(space), r).1).collect();
        assert_eq!(w.put_back(starter, &rows).await["restored"], json!(204), "{folder}");
        assert_eq!((w.at(theirs), w.in_bins_of(theirs)), (None, vec![space.to_string()]), "{folder}: what {other} deleted came back");
    }
    assert!(w.at(&pic).is_some());
}

const LATER: &str = "It was deleted again after that.";

impl World {
    /// `who` deletes the file `id` as a job: the row an Undo sends back, which names that job.
    async fn binned_as_job(&self, who: &str, id: &str, space: &str) -> Value {
        let g = self.ask(who, "POST", "/api/files/batch", json!({"op": "bin", "ids": [id]})).await;
        let v = self.ended(who, g.json["job"].as_str().unwrap()).await;
        assert_eq!(v["binned"], json!(1), "{v}");
        let mut row = v["results"][0].clone();
        (row["job"], row["space"]) = (v["job"].clone(), json!(space));
        row
    }
    /// Changes a list of the server's on the disk.
    fn rewrite(&self, list: &str, change: impl FnOnce(&mut serde_json::Map<String, Value>)) {
        let path = self.store().meta().join(list);
        let mut all = self.store().load_json(&path);
        change(&mut all);
        self.store().save_json(&path, &Value::Object(all)).unwrap();
        store::forget_kept(&path);
    }
}

/// Put back and deleted again under the same name, by somebody else in a shared drive or by the same person in a second
/// tab: the Undo of the first delete leaves the later one alone, for good. The later one's own Undo brings it back, and
/// so does a page from before, which sends no job.
#[tokio::test]
async fn an_undo_leaves_a_later_delete() {
    let w = shelves("later").await;
    let (drive, pic) = w.drive_picture().await;
    let people = json!([["ann", "manager"], ["bob", "editor"], ["cem", "editor"]]);
    let version = w.ok("ann", "GET", &format!("/api/drives/{drive}"), Value::Null).await["version"].clone();
    w.ok("ann", "PUT", &format!("/api/drives/{drive}/members"), json!({"members": people, "version": version})).await;
    let (team, cems, own) = (format!("+{drive}"), w.id("cem/Pics/p0.jpg"), w.id("bob/Own/mine.jpg"));
    // (the file, whose Bin, who undoes, who puts it back and deletes it again)
    for (id, space, first, second) in [(&pic, &*team, "ann", "cem"), (&cems, "cem", "bob", "bob"), (&own, "bob", "bob", "bob")] {
        let old = w.binned_as_job(first, id, space).await;
        assert_eq!(w.put_back(second, std::slice::from_ref(&old)).await["restored"], json!(1), "{space}: its own job's");
        let new = w.binned_as_job(second, id, space).await;
        assert_eq!((&new["bin"], new["job"] != old["job"]), (&old["bin"], true), "control: the same name");
        let v = w.put_back(first, std::slice::from_ref(&old)).await;
        assert_eq!((&v["state"], &v["restored"], &v["failed"][0]["why"]), (&json!("done"), &json!(0), &json!(LATER)), "{space}: {v}");
        assert!(v["failed"][0]["again"].is_null() && w.at(id).is_none(), "{space}: {v}");
        assert_eq!(w.put_back(second, std::slice::from_ref(&new)).await["restored"], json!(1), "{space}");
        // Deleted by itself, not in a job: that is a later delete too.
        w.ok(second, "DELETE", &format!("/api/files/{id}"), Value::Null).await;
        // Not in the very second in which that job ended: the Bin's list counts in seconds.
        let bin = format!("{space}/{}", old["bin"].as_str().unwrap());
        w.rewrite("bin.json", |all| all[&bin]["deleted"] = json!(all[&bin]["deleted"].as_i64().unwrap() + 5));
        let v = w.put_back(first, std::slice::from_ref(&old)).await;
        assert_eq!((&v["restored"], &v["failed"][0]["why"]), (&json!(0), &json!(LATER)), "{space}: {v}");
        let mut before = old.clone();
        before.as_object_mut().unwrap().remove("job");
        assert_eq!(w.put_back(first, &[before]).await["restored"], json!(1), "{space}: a page from before");
        assert!(w.at(id).is_some(), "{space}");
        // It is back: an Undo that names the first job says so where the file is known, and moves nothing.
        assert!(w.put_back(first, &[old]).await["failed"].to_string().find(LATER).is_none() && w.at(id).is_some(), "{space}");
    }
}

/// A server from before wrote no job into the Bin's list: the time says whether that delete was the job's.
#[tokio::test]
async fn a_bin_record_without_a_job_is_told_by_its_time() {
    let w = shelves("no-job").await;
    let id = w.id("cem/Pics/p0.jpg");
    for (deleted, job_known, back) in [("while it ran", true, true), ("before", true, false), ("after", true, false), ("while it ran", false, false)]
    {
        let row = w.binned_as_job("bob", &id, "cem").await;
        let (job, bin) = (row["job"].as_str().unwrap(), format!("cem/{}", row["bin"].as_str().unwrap()));
        let mut ended = 0;
        w.rewrite("batches.json", |all| {
            ended = all[job]["ended"].as_i64().unwrap() - 60;
            (all[job]["started"], all[job]["ended"]) = (json!(ended - 10), json!(ended));
        });
        w.rewrite("bin.json", |all| {
            assert!(all[&bin].as_object_mut().unwrap().remove("job").is_some(), "control");
            all[&bin]["deleted"] = json!(match deleted {
                "before" => ended - 11,
                "after" => ended + 1,
                _ => ended - 5,
            });
        });
        // An ended job's record goes after a day.
        if !job_known {
            w.rewrite("batches.json", |all| drop(all.remove(job)));
        }
        let v = w.put_back("bob", std::slice::from_ref(&row)).await;
        assert_eq!((&v["restored"], w.at(&id).is_some()), (&json!(usize::from(back)), back), "{deleted}, {job_known}: {v}");
        if !back {
            assert_eq!(v["failed"][0]["why"], json!(LATER), "{deleted}, {job_known}");
            let mut any = row.clone();
            any.as_object_mut().unwrap().remove("job");
            assert_eq!(w.put_back("bob", &[any]).await["restored"], json!(1));
        }
    }
}

/// Stopped after a folder went back: the note of where a removed person's folder is follows it at the next start,
/// also for a job of a server that wrote down only names.
#[tokio::test]
async fn after_a_stop_the_note_follows_the_folder_back() {
    for old_server in [false, true] {
        let w = shelves("note").await;
        let note = w.store().meta().join("unfinished-removals.json");
        let write = |at: &str| {
            w.store().save_json(&note, &json!({"zed": at})).unwrap();
            store::forget_kept(&note);
        };
        let noted = || w.store().load_json(&note)["zed"].clone();
        write("boss/Pics");
        w.ok("boss", "DELETE", "/api/folders?path=boss%2FPics", Value::Null).await;
        assert_eq!(noted(), "boss/.bin/Pics", "control");
        let job = w.job_of("boss", &[json!({"space": "boss", "bin": "Pics", "original": "boss/Pics"})]);
        STOP_BACK_AT.set(Some(1));
        w.step(&job);
        STOP_BACK_AT.set(None);
        // As a stop between the move and the note leaves it.
        write("boss/.bin/Pics");
        if old_server {
            let path = w.store().meta().join("batches.json");
            let mut all = w.store().load_json(&path);
            assert!(all[&job].as_object_mut().unwrap().remove("moving").is_some(), "control");
            w.store().save_json(&path, &Value::Object(all)).unwrap();
            store::forget_kept(&path);
        }
        w.restart();
        assert_eq!(w.ended("boss", &job).await["restored"], json!(1));
        assert!(w.store().full("boss/Pics/p0.jpg").is_file());
        assert_eq!(noted(), "boss/Pics", "old server: {old_server}");
    }
}

/// The Bin's list has two records of one file, whichever comes first: a job that was cut off finds its own.
#[tokio::test]
async fn of_two_records_of_a_file_the_jobs_own_counts() {
    let w = shelves("two").await;
    let ids = w.ids(&["cem/Pics/p0.jpg", "cem/Pics/p1.jpg"]);
    let job = w.waiting_bin("bob", &ids);
    STOP_AFTER_RENAMES.set(true);
    w.step(&job);
    STOP_AFTER_RENAMES.set(false);
    let mut bins = w.bins();
    for (name, id) in ["cem/a.jpg", "cem/z.jpg"].iter().zip(&ids) {
        let mut stale = bins.values().find(|r| r["files"][""] == json!(id)).unwrap().clone();
        stale["job"] = json!("an older job");
        bins.insert(name.to_string(), stale);
    }
    let path = w.store().meta().join("bin.json");
    w.store().save_json(&path, &Value::Object(bins)).unwrap();
    store::forget_kept(&path);
    w.restart();
    let v = w.ended("bob", &job).await;
    assert_eq!((&v["binned"], &v["failed"]), (&json!(2), &json!([])), "{v}");
    assert!(v["results"].as_array().unwrap().iter().all(|r| ["p0.jpg", "p1.jpg"].contains(&r["bin"].as_str().unwrap())), "{v}");
}

/// Somebody else had deleted it, and who may bring it back can't be read at that moment: the job says that, and not
/// that the picture is gone.
#[tokio::test]
async fn rights_that_cant_be_read_are_not_a_missing_picture() {
    let w = shelves("unread").await;
    let (drive, _) = w.drive_picture().await;
    let paths: Vec<String> = (0..12).map(|n| format!("+{drive}/Pics/n{n}.jpg")).collect();
    paths.iter().zip(100..).for_each(|(p, shade)| w.put(p, &picture(shade)));
    w.scan();
    let record = w.store().full(&format!("+{drive}/.drive.json"));
    let mut unread = 0;
    for (ok, path) in paths.iter().enumerate() {
        let id = w.id(path);
        let job = w.waiting_bin("bob", std::slice::from_ref(&id));
        w.binned("ann", std::slice::from_ref(&id)).await;
        store::fail_read_anywhere(&record, ok);
        while w.step(&job) {}
        store::end_fail_anywhere(&record);
        store::failed_in_kept(&record);
        let why = w.kept(&job).await["failed"][&id].as_str().unwrap_or("").to_string();
        assert!(why == ALREADY || why.contains("couldn't read who shares"), "read {ok}: {why}");
        unread += usize::from(why != ALREADY);
    }
    assert!(unread > 0, "no read of the record failed: the test tests nothing");
}

/// Cut off after the renames: what the job itself had put in the Bin counts and comes back with its Undo; what the
/// same person deleted from another tab, and what somebody else did, is told apart by the Bin's own record.
#[tokio::test]
async fn a_job_cut_off_after_the_renames_knows_its_own() {
    let w = shelves("own-chunk").await;
    let ids = w.ids(&["cem/Pics/p0.jpg", "cem/Pics/p1.jpg", "cem/Pics/p2.jpg", "cem/Pics/p3.jpg", "ann/ZZSECRETup/Trip/p0.jpg"]);
    let job = w.waiting_bin("bob", &ids);
    w.binned("bob", &ids[2..3]).await;
    w.binned("cem", &ids[3..4]).await;
    STOP_AFTER_RENAMES.set(true);
    w.step(&job);
    STOP_AFTER_RENAMES.set(false);
    assert!([0, 1, 4].iter().all(|n| w.at(&ids[*n]).is_none()), "control: moved");
    w.restart();
    let v = w.ended("bob", &job).await;
    assert_eq!((&v["state"], &v["binned"]), (&json!("done"), &json!(3)), "{v}");
    let already = |id: &String| json!({"id": id, "why": ALREADY, "already": true});
    assert_eq!(v["failed"], json!([already(&ids[2]), already(&ids[3])]), "{v}");
    let by = [["bob"], ["bob"], ["bob"], ["cem"], ["bob"]];
    assert!(ids.iter().zip(by).all(|(id, by)| w.binned_lines(id) == by), "one line each");
    let v = w.put_back("bob", v["results"].as_array().unwrap()).await;
    assert_eq!((&v["restored"], &v["failed"]), (&json!(3), &json!([])), "{v}");
    assert!([2, 3].iter().all(|n| w.at(&ids[*n]).is_none()) && [0, 1, 4].iter().all(|n| w.at(&ids[*n]).is_some()));
}

/// Deleted before the job was asked for: through the real request, which refuses it, or in a job that was waiting.
#[tokio::test]
async fn what_was_in_the_bin_before_the_job_stays_out_of_it() {
    let w = shelves("before").await;
    let ids = w.ids(&["cem/Pics/p0.jpg", "cem/Pics/p1.jpg", "bob/Own/mine.jpg"]);
    w.binned("cem", &ids[..1]).await;
    w.binned("bob", &ids[2..]).await;
    let g = w.ask("bob", "POST", "/api/files/batch", json!({"op": "bin", "ids": ids})).await;
    let v = w.ended("bob", g.json["job"].as_str().unwrap()).await;
    assert_eq!((&v["binned"], v["failed"].as_array().unwrap().len()), (&json!(1), 2), "{v}");
    assert_eq!(v["results"].as_array().unwrap().iter().map(|r| &r["id"]).collect::<Vec<_>>(), [&json!(ids[1])], "{v}");
    // Who may not bring it back any more isn't told that it is in the Bin.
    let ids = w.ids(&["cem/Pics/p2.jpg", "cem/Pics/p3.jpg"]);
    let job = w.waiting_bin("bob", &ids);
    w.binned("cem", &ids).await;
    w.share_folder("cem/Pics", &[("bob", Role::None)], Role::None);
    while w.step(&job) {}
    let v = w.status("bob", &job).await;
    assert_eq!((&v["binned"], v["failed"].as_array().unwrap().len()), (&json!(0), 2), "{v}");
    assert!(v["failed"].as_array().unwrap().iter().all(|f| f["why"] == "It is no longer there." && f["already"].is_null()), "{v}");
}

/// The Bin can't be looked into while an Undo runs. What couldn't go back for that reason only is marked, so that
/// the page can ask again; a no that stays a no isn't.
#[tokio::test]
async fn what_failed_for_the_moment_is_marked_and_goes_back_later() {
    let w = shelves("again").await;
    let ids = w.ids(&["ann/ZZSECRETup/Trip/p0.jpg", "cem/Pics/p0.jpg", "ann/ZZSECRETup/Trip/p1.jpg"]);
    let mut rows = w.binned("bob", &ids).await;
    rows.push(json!({"space": "cem", "bin": "nothing.jpg", "id": "made-up"}));
    let bin = w.store().full("ann/.bin");
    store::UNLISTABLE.lock().unwrap().insert(bin.clone());
    let v = w.put_back("bob", &rows).await;
    store::UNLISTABLE.lock().unwrap().remove(&bin);
    assert_eq!((&v["state"], &v["restored"]), (&json!("done"), &json!(1)), "{v}");
    let failed = v["failed"].as_array().unwrap();
    let again: Vec<Value> =
        rows.iter().filter(|r| failed.iter().any(|f| f["again"] == true && f["bin"] == r["bin"] && f["space"] == r["space"])).cloned().collect();
    assert_eq!((failed.len(), again.iter().map(|r| &r["id"]).collect::<Vec<_>>()), (3, vec![&json!(ids[0]), &json!(ids[2])]), "{v}");
    assert_eq!(v["summary"], Value::Null, "{v}");
    // Read long after its end, it has no marks left, and says so: what failed is still named, with its reason.
    let job = v["job"].as_str().unwrap();
    store::job_test::slim_job(w.store(), job);
    let late = w.ok("bob", "GET", &format!("/api/files/batch/{job}"), Value::Null).await;
    assert_eq!((&late["summary"], &late["restored"]), (&json!(true), &json!(1)), "{late}");
    let plain = |v: &Value| {
        let mut rows: Vec<String> = v["failed"].as_array().unwrap().iter().map(|f| format!("{} {} {}", f["space"], f["bin"], f["why"])).collect();
        rows.sort();
        rows
    };
    assert_eq!(plain(&late), plain(&v));
    assert!(late["failed"].as_array().unwrap().iter().all(|f| f["again"].is_null()), "{late}");
    let v = w.put_back("bob", &again).await;
    assert_eq!((&v["restored"], &v["failed"]), (&json!(2), &json!([])), "{v}");
    assert!(ids.iter().all(|id| w.at(id).is_some() && w.put_back_lines(id) == ["bob"]));
}

impl World {
    /// A shared drive of ann's with one picture; bob edits, cem looks.
    async fn drive_picture(&self) -> (String, String) {
        let drive = self.ok("ann", "POST", "/api/drives", json!({"name": "Team"})).await["id"].as_str().unwrap().to_string();
        let version = self.ok("ann", "GET", &format!("/api/drives/{drive}"), Value::Null).await["version"].clone();
        let members = json!([["ann", "manager"], ["bob", "editor"], ["cem", "viewer"]]);
        self.ok("ann", "PUT", &format!("/api/drives/{drive}/members"), json!({"members": members, "version": version})).await;
        let folder = format!("+{drive}/Pics");
        self.put(&format!("{folder}/d.jpg"), &picture(80));
        let id = self.id(&format!("{folder}/d.jpg"));
        (drive, id)
    }
    /// How often Activity says that `id` went to the Bin, and by whom.
    fn binned_lines(&self, id: &str) -> Vec<String> {
        let all = crate::activity::list(self.store(), id);
        all["activity"].as_array().unwrap().iter().filter(|e| e["kind"] == "trashed").map(|e| e["by"].as_str().unwrap().to_string()).collect()
    }
    /// The job runs to its end, whoever still may ask about it: what is kept of it.
    async fn kept(&self, job: &str) -> Value {
        for _ in 0..1000 {
            let rec = self.store().load_json(&self.store().meta().join("batches.json"))[job].clone();
            if rec["state"] != json!("running") {
                return rec;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("{job} never ended")
    }
    /// Whose Bin has the file `id`, once for every record of it whose item is there.
    fn in_bins_of(&self, id: &str) -> Vec<String> {
        let there = |k: &str| k.split_once('/').is_some_and(|(sp, n)| self.store().full(&format!("{sp}/.bin/{n}")).is_file());
        self.bins().iter().filter(|(k, r)| r["files"][""] == id && there(k)).map(|(k, _)| k.split_once('/').unwrap().0.to_string()).collect()
    }
    fn waiting_bin(&self, who: &str, ids: &[String]) -> String {
        self.store().create_batch(who, ids, &serde_json::Map::new()).unwrap()
    }
}

const GONE: &str = "The account that started this is gone.";

/// Whoever put things back and moved things to the Bin is removed in the middle: what had gone back is whole, the
/// rest stays where it is, and an account made again under the name gets none of it.
#[tokio::test]
async fn the_person_of_a_job_is_removed() {
    let w = shelves("person-gone").await;
    let paths = ["ann/ZZSECRETup/Trip/p0.jpg", "cem/Pics/p0.jpg", "ann/ZZSECRETup/Trip/p1.jpg", "bob/Own/mine.jpg"];
    let ids = w.ids(&paths);
    let next = w.ids(&["ann/ZZSECRETup/Trip/p2.jpg", "cem/Pics/p2.jpg"]);
    let mut rows = w.binned("bob", &ids).await;
    for r in &mut rows {
        r["space"] = if r["space"].is_string() { r["space"].take() } else { json!("bob") };
    }
    let (back, bin) = (w.job_of("bob", &rows), w.waiting_bin("bob", &next));
    STOP_BACK_AT.set(Some(1));
    w.step(&back);
    STOP_BACK_AT.set(None);
    assert!(w.at(&ids[0]).is_none(), "control: moved, not written down");
    w.ok("boss", "DELETE", "/api/users?username=bob", Value::Null).await;
    let rec = w.kept(&back).await;
    assert_eq!((&rec["state"], &rec["message"]), (&json!("failed"), &json!(GONE)), "{rec}");
    while w.step(&bin) {}
    let rec = w.kept(&bin).await;
    assert!(rec["results"] == json!({}) && rec.to_string().contains(GONE), "{rec}");
    let same = |when: &str| {
        for n in [0, 2] {
            assert_eq!((w.at(&ids[n]).as_deref(), w.in_bins_of(&ids[n]).len()), (Some(paths[n]), 0), "{when}");
            assert_eq!(w.put_back_lines(&ids[n]), ["bob"], "{when}");
        }
        assert_eq!((w.at(&ids[1]), w.in_bins_of(&ids[1])), (None, vec!["cem".to_string()]), "{when}");
        assert_eq!((w.at(&ids[3]), w.in_bins_of(&ids[3])), (None, vec!["boss".to_string()]), "{when}");
        assert!(next.iter().all(|id| w.at(id).is_some() && w.in_bins_of(id).is_empty()), "{when}");
    };
    same("removed");
    w.restart();
    crate::kept_by_name::forget(w.store(), "bob", false).unwrap();
    auth::add(w.store(), "bob", "bob", "bobpassword1").unwrap();
    let v = w.put_back("bob", &rows).await;
    assert_eq!((&v["restored"], v["failed"].as_array().unwrap().len()), (&json!(0), 4), "{v}");
    same("another bob");
}

/// Whoever's Bin holds the pictures is removed: what was half back is finished first, or nobody is removed; what
/// waits stays in the Bin it went along to, and an equal name in the Bin of another cem is not taken for it.
#[tokio::test]
async fn the_owner_of_the_bin_is_removed() {
    let w = shelves("owner-gone").await;
    let ids = w.ids(&["cem/Pics/p0.jpg", "cem/Pics/p1.jpg", "ann/ZZSECRETup/Trip/p0.jpg"]);
    let (waits, goes) = (w.id("cem/Pics/p3.jpg"), w.id("cem/Pics/p4.jpg"));
    let rows = w.binned("bob", &ids).await;
    let later = w.binned("bob", std::slice::from_ref(&waits)).await;
    let (half, waiting, bin) = (w.job_of("bob", &rows), w.job_of("bob", &later), w.waiting_bin("bob", std::slice::from_ref(&goes)));
    STOP_BACK_AT.set(Some(1));
    w.step(&half);
    STOP_BACK_AT.set(None);
    let (there, away) = (w.store().full("cem/.bin"), w.store().full("cem/.away"));
    std::fs::rename(&there, &away).unwrap();
    let g = w.ask("boss", "DELETE", "/api/users?username=cem", Value::Null).await;
    assert_eq!((g.status, &g.json["error"]), (409, &json!(crate::removal::HALF_BACK)), "{}", g.json);
    assert!(auth::users(w.store()).iter().any(|u| u.username == "cem"));
    std::fs::rename(&away, &there).unwrap();
    let folder = w.ok("boss", "DELETE", "/api/users?username=cem", Value::Null).await["folder"].as_str().unwrap().to_string();
    let v = w.ended("bob", &half).await;
    assert_eq!((&v["restored"], &v["failed"]), (&json!(3), &json!([])), "{v}");
    let places = [format!("{folder}/Pics/p0.jpg"), format!("{folder}/Pics/p1.jpg"), "ann/ZZSECRETup/Trip/p0.jpg".to_string()];
    for ((id, place), shade) in ids.iter().zip(&places).zip([11, 12, 1]) {
        assert_eq!((w.at(id).as_ref(), w.in_bins_of(id).len()), (Some(place), 0));
        assert!(w.bytes(place) == picture(shade), "{place}");
        assert_eq!(w.put_back_lines(id), ["bob"], "{place}");
    }
    // Another cem, whose Bin has something of the same name.
    crate::kept_by_name::forget(w.store(), "cem", false).unwrap();
    auth::add(w.store(), "cem", "cem", "cempassword1").unwrap();
    w.put("cem/Pics/p3.jpg", &picture(95));
    w.scan();
    let new = w.id("cem/Pics/p3.jpg");
    let theirs = w.binned("cem", std::slice::from_ref(&new)).await;
    assert_eq!(theirs[0]["bin"], later[0]["bin"], "control: the same name");
    while w.step(&waiting) {}
    let v = w.status("bob", &waiting).await;
    assert_eq!((&v["restored"], &v["failed"][0]["why"]), (&json!(0), &json!(NOT_THERE)), "{v}");
    assert_eq!((w.at(&waits), w.in_bins_of(&waits)), (None, vec!["boss".to_string()]));
    assert_eq!((w.at(&new), w.in_bins_of(&new)), (None, vec!["cem".to_string()]));
    // What was still to go to the Bin goes to the Bin of whoever has it now, and comes back from there.
    while w.step(&bin) {}
    let v = w.status("bob", &bin).await;
    assert_eq!((&v["binned"], w.in_bins_of(&goes)), (&json!(1), vec!["boss".to_string()]), "{v}");
    let v = w.put_back("bob", v["results"].as_array().unwrap()).await;
    assert_eq!((&v["restored"], w.at(&goes)), (&json!(1), Some(format!("{folder}/Pics/p4.jpg"))), "{v}");
}
