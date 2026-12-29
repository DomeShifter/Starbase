//! Card 586: `POST api/files/batch {"op": "copy"}`: pictures others shared, copied into one's own
//! files. What may be copied, what a copy is, and what is said about the rest. Through the real
//! router; the job's inside (stops, races step by step) is in store/batch_copy_tests.rs.

use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;
use crate::sharing::{self, Item, Role};
use crate::store::{Store, job_test};
use crate::tests::Got;

/// Things put back from other people's Bins, in the same kind of world.
#[path = "bin_restore_tests.rs"]
mod back;

/// In the names of what bob may not read about.
const SECRET: &str = "ZZSECRET";

struct World {
    app: Shared,
    ip: String,
}

fn picture(shade: u8) -> Vec<u8> {
    let img = image::RgbImage::from_fn(40 + shade as u32, 30, |x, y| image::Rgb([shade, (x * 5) as u8, (y * 7) as u8]));
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(img).write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
    out.into_inner()
}

impl World {
    fn store(&self) -> &Store {
        &self.app.store
    }
    fn put(&self, path: &str, bytes: &[u8]) {
        let f = self.store().full(path);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, bytes).unwrap();
    }
    fn bytes(&self, path: &str) -> Vec<u8> {
        std::fs::read(self.store().full(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
    }
    fn id(&self, path: &str) -> String {
        self.scan().into_iter().find(|(_, p)| p == path).unwrap_or_else(|| panic!("no {path}")).0
    }
    /// A look at the disk, under the store lock as the server takes it: Photos looks in the background too.
    fn scan(&self) -> std::collections::BTreeMap<String, String> {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        self.store().synced_index().unwrap().into_iter().collect()
    }
    fn ids(&self, paths: &[&str]) -> Vec<String> {
        paths.iter().map(|p| self.id(p)).collect()
    }
    fn share(&self, item: Item, people: &[(&str, Role)], link: Role) {
        let people = people.iter().map(|(u, r)| (u.to_string(), *r)).collect();
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        sharing::set(self.store(), item, &sharing::Share { people, link, ..Default::default() }).unwrap();
    }
    fn share_folder(&self, path: &str, people: &[(&str, Role)], link: Role) {
        let folders = {
            let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
            self.store().synced_folders().unwrap()
        };
        let id = folders.into_iter().find(|(_, p)| p == path).unwrap().0;
        self.share(Item::Folder(&id), people, link);
    }
    async fn ask(&self, who: &str, method: &str, uri: &str, body: Value) -> Got {
        let cookie = format!("{}={}", crate::COOKIE, auth::new_session(self.store(), who).unwrap());
        let body = if body.is_null() { vec![] } else { serde_json::to_vec(&body).unwrap() };
        crate::tests::send(&self.app, &self.ip, method, uri, &cookie, &[("origin", "http://192.168.1.5:8080")], body).await
    }
    async fn ok(&self, who: &str, method: &str, uri: &str, body: Value) -> Value {
        let g = self.ask(who, method, uri, body).await;
        assert!((200..300).contains(&g.status), "{who} {method} {uri}: {} {}", g.status, g.json);
        g.json
    }
    async fn copy(&self, who: &str, folder: &str, ids: &[String]) -> Got {
        self.ask(who, "POST", "/api/files/batch", json!({"op": "copy", "folder": folder, "ids": ids})).await
    }
    async fn started(&self, who: &str, folder: &str, ids: &[String]) -> String {
        let g = self.copy(who, folder, ids).await;
        assert_eq!((g.status, &g.json["total"]), (202, &json!(ids.len())), "{}", g.json);
        g.json["job"].as_str().unwrap().to_string()
    }
    async fn status(&self, who: &str, job: &str) -> Value {
        self.ok(who, "GET", &format!("/api/files/batch/{job}"), Value::Null).await
    }
    async fn ended(&self, who: &str, job: &str) -> Value {
        let t = Instant::now();
        loop {
            let v = self.status(who, job).await;
            if v["state"] != json!("running") {
                return v;
            }
            assert!(t.elapsed() < Duration::from_secs(60), "never ended: {v} {}", job_test::jobs_report());
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
    /// Copies `ids` for bob into bob/Copies, to the end.
    async fn copied(&self, ids: &[String]) -> Value {
        let job = self.started("bob", "bob/Copies", ids).await;
        self.ended("bob", &job).await
    }
    /// Starts the same, stopped after the first file is copied, before anything has its name.
    async fn held(&self, ids: &[String]) -> String {
        job_test::pause_next(self.store());
        let job = self.started("bob", "bob/Copies", ids).await;
        self.one_copied(&job).await;
        job
    }
    /// Until the first file of the paused `job` is copied. Only then can it be let go: before its thread
    /// has begun there is nothing to let go, and it would wait for ever.
    async fn one_copied(&self, job: &str) {
        let t = Instant::now();
        while job_test::progress(job).is_none_or(|p| p.1 == 0) {
            assert!(t.elapsed() < Duration::from_secs(60), "nothing was copied: {}", job_test::jobs_report());
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
    /// What lies in `folder` on the disk, hidden names too.
    fn on_disk(&self, folder: &str) -> Vec<String> {
        let mut v: Vec<String> =
            std::fs::read_dir(self.store().full(folder)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    }
    /// No half file anywhere in bob's space.
    fn no_stage(&self) {
        let left: Vec<String> = self.on_disk("bob").into_iter().filter(|n| n.starts_with(".starbase-moving")).collect();
        assert!(left.is_empty(), "half files stayed: {left:?}");
    }
}

/// boss owns the server; ann shares; bob copies; cem has nothing from anybody.
async fn world(name: &str) -> World {
    let store = Store { root: crate::testapp::temp_folder(&format!("photocopy-{name}")), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob"), ("cem", "Cem")] {
        auth::add(&store, u, n, &format!("{u}password1")).unwrap();
    }
    let w = World { app: Arc::new(App::for_test(store).build()), ip: "10.8.6.5".into() };
    for (n, path) in
        ["ann/Trip/a.jpg", "ann/Trip/b.jpg", "ann/Trip/ZZSECRETlocked.jpg", "ann/One/single.jpg", "ann/ZZSECRETup/private.jpg"].iter().enumerate()
    {
        w.put(path, &picture(n as u8 + 1));
    }
    w.put("ann/Albums/in_album.jpg", &picture(20));
    w.put("ann/Link/by_link.jpg", &picture(21));
    w.put("bob/Copies/keep.txt", b"keep");
    w.scan();
    w.share_folder("ann/Trip", &[("bob", Role::View)], Role::None);
    w.share_folder("ann/Link", &[], Role::View);
    w.share(Item::File(&w.id("ann/One/single.jpg")), &[("bob", Role::View)], Role::None);
    for (who, folder) in [("ann", "ann/Trip"), ("ann", "ann/Albums"), ("bob", "bob/Copies")] {
        w.ok(who, "POST", &format!("/api/photos/enable?folder={folder}"), json!({})).await;
    }
    let locked = json!({"files": [w.id("ann/Trip/ZZSECRETlocked.jpg")]});
    assert_eq!(w.ok("ann", "POST", "/api/photos/locked/add", locked).await["changed"], 1);
    w
}

fn why<'a>(v: &'a Value, id: &str) -> &'a str {
    let rows = v["failed"].as_array().unwrap();
    rows.iter().find(|r| r["id"] == id).unwrap_or_else(|| panic!("{id} isn't refused: {v}"))["why"].as_str().unwrap()
}

fn copy_ids(v: &Value) -> Vec<String> {
    v["results"].as_array().unwrap().iter().map(|r| r["new_id"].as_str().unwrap().to_string()).collect()
}

/// A copy is bob's: his ids, his folder, in his library at once, with the bytes and the edits; and
/// nothing about the picture it came from is any different.
#[tokio::test]
async fn copies_are_bobs_own_and_the_originals_stay_as_they_were() {
    let w = world("own").await;
    w.put("ann/Trip/film.mp4", b"not really a film");
    w.put("ann/Trip/phone.heic", b"nor a picture");
    w.put("ann/Trip/a.jpg.xmp", b"<x:xmpmeta>edits</x:xmpmeta>");
    let team = w.ok("ann", "POST", "/api/drives", json!({"name": "Team"})).await["id"].as_str().unwrap().to_string();
    w.put(&format!("+{team}/team.jpg"), &picture(30));
    w.scan();
    let version = w.ok("ann", "GET", &format!("/api/drives/{team}"), Value::Null).await["version"].clone();
    let members = json!({"members": [["ann", "manager"], ["bob", "viewer"]], "version": version});
    w.ok("ann", "PUT", &format!("/api/drives/{team}/members"), members).await;
    let team = format!("+{team}/team.jpg");
    let from = ["ann/Trip/a.jpg", "ann/Trip/b.jpg", "ann/Trip/film.mp4", "ann/Trip/phone.heic", "ann/One/single.jpg", team.as_str()];
    let ids = w.ids(&from);
    let look = |p: &str| {
        let m = std::fs::metadata(w.store().full(p)).unwrap();
        (m.modified().unwrap(), m.len(), m.is_file().then(|| w.bytes(p)))
    };
    let all = || -> Vec<_> { from.iter().chain(&["ann/Trip", "ann/One", "ann/Trip/a.jpg.xmp"]).map(|p| look(p)).collect() };
    let shares = std::fs::read(w.store().meta().join("sharing.json")).unwrap();
    let before = all();

    let v = w.copied(&ids).await;
    assert_eq!((&v["op"], &v["state"], &v["copied"], &v["done"]), (&json!("copy"), &json!("done"), &json!(6), &json!(6)), "{v}");
    // Never taken for a job that has an Undo.
    assert_eq!([&v["binned"], &v["moved"], &v["restored"], &v["to_show"]], [&json!(0), &json!(0), &json!(0), &json!(false)], "{v}");
    assert!(all() == before, "an original, its edits or its folder's date changed");
    assert_eq!(w.ids(&from), ids);
    assert_eq!(std::fs::read(w.store().meta().join("sharing.json")).unwrap(), shares, "who shares what changed");
    let new = copy_ids(&v);
    assert!(new.iter().all(|n| !ids.contains(n)), "a copy has an original's id");
    for p in from {
        let to = format!("bob/Copies/{}", p.rsplit('/').next().unwrap());
        assert_eq!(look(&to), look(p), "{to}: bytes and date");
        assert!(new.contains(&w.id(&to)), "{to}");
    }
    assert_eq!(w.bytes("bob/Copies/a.jpg.xmp"), w.bytes("ann/Trip/a.jpg.xmp"));
    w.no_stage();
    // In his library without waiting for a scan, the video and the phone's picture too.
    let all = w.ok("bob", "GET", "/api/photos?all=1", Value::Null).await;
    let listed: Vec<&str> = all["photos"].as_array().unwrap().iter().filter_map(|p| p["id"].as_str()).collect();
    assert!(new.iter().all(|n| listed.contains(&n.as_str())), "{all}");
    // Nobody who had the original has the copy.
    for who in ["ann", "cem"] {
        assert_ne!(w.ask(who, "GET", &format!("/api/files/{}", new[0]), Value::Null).await.status, 200, "{who}");
    }
}

/// Everything bob may not copy: each says so, the rest is copied, and no answer names one of them.
#[tokio::test]
async fn what_bob_may_not_have_is_refused_one_by_one() {
    let w = world("refused").await;
    w.put("bob/Mine/own.jpg", &picture(40));
    w.put("bob/Mine/hidden.jpg", &picture(41));
    w.scan();
    w.ok("bob", "POST", "/api/photos/enable?folder=bob/Mine", json!({})).await;
    assert_eq!(w.ok("bob", "POST", "/api/photos/locked/add", json!({"files": [w.id("bob/Mine/hidden.jpg")]})).await["changed"], 1);
    let album = w.ok("ann", "POST", "/api/photos/albums", json!({"name": "Best", "files": [w.id("ann/Albums/in_album.jpg")]})).await;
    let album = album["id"].as_str().unwrap();
    w.ok("ann", "POST", &format!("/api/photos/albums/ann/{album}/members"), json!({"members": [["bob", "editor"]]})).await;
    let (own, hidden, good) = (w.id("bob/Mine/own.jpg"), w.id("bob/Mine/hidden.jpg"), w.id("ann/Trip/a.jpg"));
    let mut not = w.ids(&["ann/Albums/in_album.jpg", "ann/Link/by_link.jpg", "ann/Trip/ZZSECRETlocked.jpg", "ann/ZZSECRETup/private.jpg"]);
    not.push("made-up".into());
    let ids: Vec<String> = [&not[..], &[own.clone(), hidden.clone(), good]].concat();
    let v = w.copied(&ids).await;
    assert_eq!([&v["copied"], &v["done"], &v["locked_left"], &v["to_show"]], [&json!(1), &json!(8), &json!(1), &json!(true)], "{v}");
    // The same words for a locked, a private and a made-up one: they tell nothing.
    let words: Vec<&str> = not.iter().map(|i| why(&v, i)).collect();
    assert!(words.iter().all(|x| *x == words[4]) && words[4].contains("can't copy this one"), "{words:?}");
    assert!(why(&v, &own).contains("already yours"), "{v}");
    assert!(!v.to_string().contains(&hidden) && !v.to_string().contains(SECRET), "{v}");
    assert_eq!(w.on_disk("bob/Copies"), ["a.jpg", "keep.txt"]);
    // Owning the server is no right to a copy, and neither is a signed-in account.
    for who in ["boss", "cem"] {
        w.put(&format!("{who}/In/x.txt"), b"x");
        w.scan();
        let ids = w.ids(&["ann/ZZSECRETup/private.jpg", "ann/Trip/a.jpg", "ann/Link/by_link.jpg"]);
        let job = w.started(who, &format!("{who}/In"), &ids).await;
        let v = w.ended(who, &job).await;
        assert_eq!((&v["copied"], v["failed"].as_array().unwrap().len()), (&json!(0), 3), "{who}: {v}");
        assert!(!v.to_string().contains(SECRET), "{v}");
    }
}

/// Only a folder in one's own files; and whichever else it is, or isn't, the words are the same.
#[tokio::test]
async fn the_copies_go_to_a_folder_of_ones_own_only() {
    let w = world("target").await;
    let team = w.ok("bob", "POST", "/api/drives", json!({"name": "Team"})).await["id"].as_str().unwrap().to_string();
    w.put("cem/For/x.txt", b"x");
    w.scan();
    w.share_folder("cem/For", &[("bob", Role::Edit)], Role::None);
    let ids = w.ids(&["ann/Trip/a.jpg"]);
    let mut said = std::collections::BTreeSet::new();
    for to in [format!("+{team}"), "cem/For".into(), "ann/Trip".into(), "cem/Nowhere".into(), "bob/starbase-mounts/disk".into(), String::new()] {
        let g = w.copy("bob", &to, &ids).await;
        assert_eq!(g.status, 403, "{to}: {}", g.json);
        said.insert(g.json["error"].as_str().unwrap().to_string());
    }
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said.first().unwrap().contains("your own files"), "{said:?}");
    assert_eq!(w.copy("bob", "bob/Nowhere", &ids).await.status, 404);
    assert_eq!(w.copy("bob", "bob/Copies", &[]).await.status, 400);
    // A folder of his own that he shares is his own; so is the top.
    w.share_folder("bob/Copies", &[("cem", Role::View)], Role::None);
    for to in ["bob/Copies", "bob"] {
        let job = w.started("bob", to, &ids).await;
        assert_eq!(w.ended("bob", &job).await["copied"], 1, "{to}");
        assert_eq!(w.bytes(&format!("{to}/a.jpg")), w.bytes("ann/Trip/a.jpg"));
    }
}

/// While the first picture is being copied ann renames the second one and puts a private picture at
/// its old name: that one's bytes are never bob's.
#[tokio::test]
async fn a_picture_put_at_the_old_name_is_not_what_was_shared() {
    let w = world("swap").await;
    for (first, second) in [("ann/Trip/a.jpg", "ann/Trip/b.jpg"), ("ann/Trip/a.jpg", "ann/One/single.jpg")] {
        w.put("bob/Copies/x.txt", b"x");
        let ids = w.ids(&[first, second]);
        let (good, private) = (w.bytes(second), picture(90));
        let job = w.held(&ids).await;
        let new = second.replace(".jpg", "-new.jpg");
        w.ok("ann", "POST", &format!("/api/files/{}/rename?name={}", ids[1], new.rsplit('/').next().unwrap()), Value::Null).await;
        w.put(second, &private);
        job_test::resume_job(&job);
        let v = w.ended("bob", &job).await;
        assert_eq!(v["state"], "done", "{v}");
        for n in w.on_disk("bob/Copies") {
            assert!(w.bytes(&format!("bob/Copies/{n}")) != private, "{second}: the private picture is bob's as {n}: {v}");
        }
        let r = v["results"].as_array().unwrap().iter().find(|r| r["id"] == json!(ids[1])).unwrap_or_else(|| panic!("{second}: {v}"));
        assert_eq!(w.bytes(&format!("bob/Copies/{}", r["name"].as_str().unwrap())), good, "{second}");
        w.no_stage();
        w.scan();
    }
}

/// Taken back or locked while it is being copied: no copy.
#[tokio::test]
async fn what_is_taken_back_during_the_copy_is_not_copied() {
    let w = world("ended").await;
    let ids = w.ids(&["ann/Trip/a.jpg", "ann/Trip/b.jpg", "ann/One/single.jpg"]);
    let job = w.held(&ids).await;
    assert_eq!(w.ok("ann", "POST", "/api/photos/locked/add", json!({"files": [ids[0]]})).await["changed"], 1);
    w.share(Item::File(&ids[2]), &[], Role::None);
    job_test::resume_job(&job);
    let v = w.ended("bob", &job).await;
    assert_eq!(v["copied"], 1, "{v}");
    assert_eq!(why(&v, &ids[0]), why(&v, &ids[2]));
    assert_eq!(w.on_disk("bob/Copies"), ["b.jpg", "keep.txt"]);
    w.no_stage();
}

/// The same bytes are in the folder already: not copied, and asked about, also after a while and with
/// both names; answered once. Another picture of the same name gets a new one.
#[tokio::test]
async fn what_is_there_already_is_asked_and_nothing_is_overwritten() {
    let w = world("there").await;
    w.put("bob/Copies/mine.jpg", &w.bytes("ann/Trip/a.jpg"));
    w.put("bob/Copies/b.jpg", b"another picture");
    let ids = w.ids(&["ann/Trip/a.jpg", "ann/Trip/b.jpg"]);
    let job = w.started("bob", "bob/Copies", &ids).await;
    let v = w.ended("bob", &job).await;
    let there = json!([{"id": ids[0], "name": "a.jpg", "there_name": "mine.jpg"}]);
    assert_eq!([&v["copied"], &v["done"], &v["there_n"], &v["to_show"]], [&json!(1), &json!(2), &json!(1), &json!(true)], "{v}");
    assert_eq!(v["there"], there);
    assert_eq!(v["results"][0]["name"], "b (2).jpg", "{v}");
    assert_eq!(w.bytes("bob/Copies/b.jpg"), b"another picture");
    // Long after it ended the question is still there, also in the list a page asks for when it opens.
    {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        job_test::slim_job(w.store(), &job);
    }
    let v = w.status("bob", &job).await;
    assert_eq!([&v["there"], &v["copied"], &v["done"], &v["to_show"]], [&there, &json!(1), &json!(2), &json!(true)], "{v}");
    let list = w.ok("bob", "GET", "/api/files/batch", Value::Null).await;
    assert!(list.to_string().contains("mine.jpg") && list.to_string().contains("\"to_show\":true"), "{list}");
    // Not cem's to answer: as a job that was never there.
    let answer = format!("/api/files/batch/{job}/there");
    let cem = w.ask("cem", "POST", &answer, json!({"again": true})).await;
    let made_up = w.ask("cem", "POST", "/api/files/batch/0123456789abcdef/there", json!({"again": true})).await;
    assert_eq!((cem.status, &cem.json), (404, &made_up.json));
    assert_eq!(w.ask("bob", "POST", &answer, json!({})).await.status, 400);
    let more = w.ok("bob", "POST", &answer, json!({"again": true})).await;
    let v = w.ended("bob", more["job"].as_str().unwrap()).await;
    assert_eq!((&v["copied"], &v["there_n"]), (&json!(1), &json!(0)), "{v}");
    assert_eq!(w.on_disk("bob/Copies"), ["a.jpg", "b (2).jpg", "b.jpg", "keep.txt", "mine.jpg"]);
    let v = w.status("bob", &job).await;
    assert_eq!([&v["there"], &v["there_n"], &v["to_show"]], [&json!([]), &json!(1), &json!(false)], "{v}");
    assert_eq!(w.ask("bob", "POST", &answer, json!({"again": true})).await.status, 409);
    // Nor is a no after it (another tab) told that something was skipped.
    assert_eq!(w.ask("bob", "POST", &answer, json!({"again": false})).await.status, 409);
    assert_eq!(w.on_disk("bob/Copies").len(), 5);
}

/// A no says how many were skipped, once; after it nothing can be copied anyway.
#[tokio::test]
async fn a_no_is_said_once_and_tells_how_many() {
    let w = world("no").await;
    w.put("bob/Copies/mine.jpg", &w.bytes("ann/Trip/a.jpg"));
    let job = w.started("bob", "bob/Copies", &w.ids(&["ann/Trip/a.jpg", "ann/Trip/b.jpg"])).await;
    w.ended("bob", &job).await;
    let answer = format!("/api/files/batch/{job}/there");
    assert_eq!(w.ok("bob", "POST", &answer, json!({"again": false})).await["skipped"], 1);
    for again in [false, true] {
        assert_eq!(w.ask("bob", "POST", &answer, json!({"again": again})).await.status, 409, "{again}");
    }
    assert_eq!(w.on_disk("bob/Copies"), ["b.jpg", "keep.txt", "mine.jpg"]);
}

/// Bob's own locked picture in the folder is the same as one he copies: nobody says so, and it is
/// copied. Two that are the same as each other: one copy, the second is there then.
#[tokio::test]
async fn a_locked_twin_is_not_mentioned() {
    let w = world("twin").await;
    w.put("bob/Copies/ZZSECRETtwin.jpg", &w.bytes("ann/Trip/a.jpg"));
    w.put("ann/Trip/c.jpg", &w.bytes("ann/Trip/b.jpg"));
    w.scan();
    assert_eq!(w.ok("bob", "POST", "/api/photos/locked/add", json!({"files": [w.id("bob/Copies/ZZSECRETtwin.jpg")]})).await["changed"], 1);
    let ids = w.ids(&["ann/Trip/a.jpg", "ann/Trip/b.jpg", "ann/Trip/c.jpg"]);
    let v = w.copied(&ids).await;
    assert_eq!((&v["copied"], &v["there"]), (&json!(2), &json!([{"id": ids[2], "name": "c.jpg", "there_name": "b.jpg"}])), "{v}");
    assert!(!v.to_string().contains(SECRET), "{v}");
    assert_eq!(w.on_disk("bob/Copies"), ["ZZSECRETtwin.jpg", "a.jpg", "b.jpg", "keep.txt"]);
}

/// The same asked for twice at once: the second waits, and finds all of it there.
#[tokio::test]
async fn two_equal_jobs_make_one_copy_each() {
    let w = world("twice").await;
    let ids = w.ids(&["ann/Trip/a.jpg", "ann/Trip/b.jpg"]);
    let first = w.held(&ids).await;
    let second = w.started("bob", "bob/Copies", &ids).await;
    job_test::resume_job(&first);
    assert_eq!(w.ended("bob", &first).await["copied"], 2);
    let v = w.ended("bob", &second).await;
    assert_eq!((&v["copied"], &v["there_n"]), (&json!(0), &json!(2)), "{v}");
    assert_eq!(w.on_disk("bob/Copies"), ["a.jpg", "b.jpg", "keep.txt"]);
}

/// Cancel in the middle of a file: no half file, nothing asked.
#[tokio::test]
async fn cancel_leaves_no_half_file_and_no_question() {
    let w = world("cancel").await;
    w.put("bob/Copies/same.jpg", &w.bytes("ann/One/single.jpg"));
    w.scan();
    let ids = w.ids(&["ann/One/single.jpg", "ann/Trip/a.jpg", "ann/Trip/b.jpg"]);
    let job = w.held(&ids).await;
    assert_eq!(w.status("bob", &job).await["state"], "running");
    assert_eq!(w.ask("bob", "POST", &format!("/api/files/batch/{job}/there"), json!({"again": true})).await.status, 409);
    w.ok("bob", "POST", &format!("/api/files/batch/{job}/cancel"), json!({})).await;
    let v = w.ended("bob", &job).await;
    assert_eq!((&v["state"], &v["there"], &v["to_show"]), (&json!("cancelled"), &json!([]), &json!(false)), "{v}");
    assert_eq!(w.on_disk("bob/Copies"), ["keep.txt", "same.jpg"]);
    w.no_stage();
}

/// The folder gets another name while pictures are copied and another one is at the old name: the
/// copies go to the folder that was chosen.
#[tokio::test]
async fn the_copies_follow_the_folder_that_was_chosen() {
    let w = world("moved").await;
    let ids = w.ids(&["ann/Trip/a.jpg", "ann/Trip/b.jpg"]);
    let job = w.held(&ids).await;
    w.ok("bob", "POST", "/api/folders/rename?path=bob/Copies&name=Kept", Value::Null).await;
    w.put("bob/Copies/other.txt", b"another folder");
    w.scan();
    job_test::resume_job(&job);
    let v = w.ended("bob", &job).await;
    assert_eq!(v["copied"], 2, "{v}");
    assert_eq!(w.on_disk("bob/Kept"), ["a.jpg", "b.jpg", "keep.txt"]);
    assert_eq!(w.on_disk("bob/Copies"), ["other.txt"]);
    w.no_stage();
}

/// No room: nothing is copied, and the answer has what it needs and what is free as numbers. A disk
/// that is full in the middle leaves no half file.
#[tokio::test]
async fn a_full_disk_is_said_with_numbers() {
    let w = world("full").await;
    let ids = w.ids(&["ann/Trip/a.jpg", "ann/Trip/b.jpg"]);
    let needed = (w.bytes("ann/Trip/a.jpg").len() + w.bytes("ann/Trip/b.jpg").len()) as u64;
    job_test::next_job(w.store(), job_test::Knobs { free: Some((1 << 30) + 100), ..Default::default() });
    let v = w.copied(&ids).await;
    assert_eq!([&v["state"], &v["needed"], &v["to_show"]], [&json!("failed"), &json!(needed), &json!(true)], "{v}");
    // What other tests' jobs still have to write is taken off, so not always all of the 100.
    assert!(v["free"].as_u64().is_some_and(|n| n <= 100), "{v}");
    assert!(v["message"].as_str().unwrap().contains("enough space"), "{v}");
    assert_eq!(w.on_disk("bob/Copies"), ["keep.txt"]);
    job_test::next_job(w.store(), job_test::Knobs { fail_after: Some(needed - 10), ..Default::default() });
    let v = w.copied(&ids).await;
    assert_eq!((&v["state"], v["message"].as_str().unwrap().contains("full")), (&json!("failed"), true), "{v}");
    assert_eq!(w.on_disk("bob/Copies"), ["keep.txt"]);
    w.no_stage();
}

/// A shared drive's list of members that can't be read is not "no access": at whichever read it
/// happens, the picture is copied or the job stops and says that it doesn't know.
#[tokio::test]
async fn a_drive_that_cant_be_read_is_not_no_access() {
    let w = world("drive").await;
    let team = w.ok("bob", "POST", "/api/drives", json!({"name": "Team"})).await["id"].as_str().unwrap().to_string();
    w.put(&format!("+{team}/team.jpg"), &picture(30));
    let ids = w.ids(&[&format!("+{team}/team.jpg")]);
    let record = w.store().full(&format!("+{team}/.drive.json"));
    let mut stopped = 0;
    for ok in 0..12 {
        let _ = std::fs::remove_file(w.store().full("bob/Copies/team.jpg"));
        w.scan();
        let job = w.held(&ids).await;
        crate::store::fail_read_anywhere(&record, ok);
        job_test::resume_job(&job);
        let mut state = Value::Null;
        let t = Instant::now();
        while state != json!("done") && state != json!("failed") {
            assert!(t.elapsed() < Duration::from_secs(60), "never ended");
            tokio::time::sleep(Duration::from_millis(5)).await;
            state = job_test::job_state(w.store(), &job);
        }
        let came = crate::store::end_fail_anywhere(&record);
        crate::store::failed_in_kept(&record);
        let v = w.status("bob", &job).await;
        assert_eq!(v["failed"], json!([]), "read {ok} (came: {came}): {v}");
        if state == json!("failed") {
            stopped += 1;
            assert!(v["message"].as_str().unwrap().contains("couldn't read who shares"), "read {ok}: {v}");
            assert!(!w.store().full("bob/Copies/team.jpg").exists());
        } else {
            assert_eq!(v["copied"], 1, "read {ok}: {v}");
        }
        w.no_stage();
    }
    assert!(stopped > 0, "no read of the record made the job stop: the test tests nothing");
}

/// The person who shares gave a face a name: the one who copies never reads it, and it is still
/// theirs when the copy went to the Bin and came back.
#[tokio::test]
async fn the_names_people_gave_to_faces_stay_with_them() {
    let w = world("faces").await;
    w.ok("boss", "POST", "/api/photos/faces", json!({"on": true})).await;
    crate::photos::access_people_tests::seed_face(&w.app, "ann/Trip/a.jpg", 0).await;
    let anns = |v: &Value| -> Vec<Value> {
        v["people"].as_array().into_iter().flatten().chain(v["groups"].as_array().into_iter().flatten()).cloned().collect()
    };
    let people = w.ok("ann", "GET", "/api/photos/people?min=1", Value::Null).await;
    let of = format!("/api/photos/faces/{}", w.id("ann/Trip/a.jpg"));
    let face = w.ok("ann", "GET", &of, Value::Null).await;
    let person = face["faces"][0]["person"].as_str().or(anns(&people).first().and_then(|p| p["id"].as_str())).map(str::to_string);
    let person = person.unwrap_or_else(|| panic!("no person: {people} {face}"));
    w.ok("ann", "POST", &format!("/api/photos/people/{person}/name"), json!({"name": "ZZSECRETname"})).await;
    let before = w.ok("ann", "GET", &of, Value::Null).await;
    assert!(before.to_string().contains("ZZSECRETname"), "control: {before}");
    let v = w.copied(&w.ids(&["ann/Trip/a.jpg"])).await;
    let new = copy_ids(&v)[0].clone();
    for uri in [format!("/api/photos/faces/{new}"), "/api/photos/people".into(), "/api/photos?all=1".into(), "/api/files".into()] {
        let g = w.ask("bob", "GET", &uri, Value::Null).await;
        assert!(!g.json.to_string().contains(SECRET), "{uri}: {}", g.json);
    }
    let bin = w.ok("bob", "DELETE", &format!("/api/files/{new}"), Value::Null).await;
    assert_eq!(w.ok("ann", "GET", &of, Value::Null).await, before, "after the copy went to the Bin: {bin}");
    let list = w.ok("bob", "GET", "/api/bin", Value::Null).await;
    let name = list["items"][0]["name"].as_str().or(list[0]["name"].as_str()).unwrap_or_else(|| panic!("{list}")).to_string();
    w.ok("bob", "POST", &format!("/api/bin/restore?name={}", crate::folder_ident_tests::enc(&name)), json!({})).await;
    assert_eq!(w.bytes("bob/Copies/a.jpg"), w.bytes("ann/Trip/a.jpg"));
    assert_eq!(w.ok("ann", "GET", &of, Value::Null).await, before, "after it came back");
}

/// "Copy again" is judged when it is said, not when the question came up: what is no longer shared by
/// then, or locked, isn't copied.
#[tokio::test]
async fn copy_again_is_judged_at_that_moment() {
    let w = world("again").await;
    let from = ["ann/Trip/a.jpg", "ann/Trip/b.jpg", "ann/One/single.jpg"];
    for p in from {
        w.put(&format!("bob/Copies/{}", p.rsplit('/').next().unwrap()), &w.bytes(p));
    }
    let ids = w.ids(&from);
    let job = w.started("bob", "bob/Copies", &ids).await;
    assert_eq!(w.ended("bob", &job).await["there_n"], 3);
    assert_eq!(w.ok("ann", "POST", "/api/photos/locked/add", json!({"files": [ids[0]]})).await["changed"], 1);
    w.share(Item::File(&ids[2]), &[], Role::None);
    let more = w.ok("bob", "POST", &format!("/api/files/batch/{job}/there"), json!({"again": true})).await;
    let v = w.ended("bob", more["job"].as_str().unwrap()).await;
    assert_eq!(v["copied"], 1, "{v}");
    assert_eq!(why(&v, &ids[0]), why(&v, &ids[2]));
    assert_eq!(w.on_disk("bob/Copies"), ["a.jpg", "b (2).jpg", "b.jpg", "keep.txt", "single.jpg"]);
}

/// A copy job whose thread is gone (its end couldn't be saved) holds up nobody's next copy, says that it
/// stopped, and can be cancelled.
#[tokio::test]
async fn a_dead_job_holds_up_no_other() {
    let w = world("dead").await;
    let ids = w.ids(&["ann/Trip/a.jpg", "ann/Trip/b.jpg"]);
    let dead = {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        job_test::planted(w.store(), &ids[1..])
    };
    let v = w.copied(&ids[..1]).await;
    assert_eq!((&v["state"], &v["copied"]), (&json!("done"), &json!(1)), "{v}");
    let v = w.status("bob", &dead).await;
    assert!(v["state"] == "failed" && v["message"].as_str().unwrap().contains("It stopped"), "{v}");
    assert_eq!([&v["to_show"], &v["can_cancel"]], [&json!(true), &json!(true)], "{v}");
    w.ok("bob", "POST", &format!("/api/files/batch/{dead}/cancel"), json!({})).await;
    let v = w.status("bob", &dead).await;
    assert_eq!([&v["state"], &v["to_show"], &v["can_cancel"]], [&json!("cancelled"), &json!(false), &Value::Null], "{v}");
    assert_eq!(w.on_disk("bob/Copies"), ["a.jpg", "keep.txt"]);
}

/// testdata/copy-answers.json is what the page's tests answer with (app/src/home/photo_copy_tests.rs): word for
/// word what this server says, or the page is tested against something that doesn't exist.
#[tokio::test]
async fn the_pages_pretend_server_says_what_this_one_says() {
    let w = world("answers").await;
    w.put("bob/Copies/mine.jpg", &w.bytes("ann/Trip/a.jpg"));
    let ids = w.ids(&["ann/Trip/a.jpg", "ann/Trip/b.jpg", "ann/ZZSECRETup/private.jpg", "ann/One/single.jpg"]);
    let at = |job: &str, what: &str| format!("/api/files/batch/{job}{what}");
    let reply = |g: Got| json!([g.status, g.json]);
    let (mut status, mut replies) = (json!({}), json!({}));

    job_test::pause_next(w.store());
    replies["started"] = reply(w.copy("bob", "bob/Copies", &ids[..2]).await);
    let asked = replies["started"][1]["job"].as_str().unwrap().to_string();
    w.one_copied(&asked).await;
    status["running"] = w.status("bob", &asked).await;
    replies["answer_running"] = reply(w.ask("bob", "POST", &at(&asked, "/there"), json!({"again": false})).await);
    job_test::resume_job(&asked);
    status["asked"] = w.ended("bob", &asked).await;
    replies["cancel_late"] = reply(w.ask("bob", "POST", &at(&asked, "/cancel"), json!({})).await);
    replies["skipped"] = reply(w.ask("bob", "POST", &at(&asked, "/there"), json!({"again": false})).await);
    replies["answer_twice"] = reply(w.ask("bob", "POST", &at(&asked, "/there"), json!({"again": true})).await);
    status["answered"] = w.status("bob", &asked).await;

    let second = w.started("bob", "bob/Copies", &ids[..1]).await;
    w.ended("bob", &second).await;
    replies["again"] = reply(w.ask("bob", "POST", &at(&second, "/there"), json!({"again": true})).await);
    let more = replies["again"][1]["job"].as_str().unwrap().to_string();
    w.ended("bob", &more).await;
    // The same after a yes as after a no.
    let v = w.status("bob", &second).await;
    assert_eq!([&v["there"], &v["there_n"], &v["to_show"]], [&json!([]), &json!(1), &json!(false)], "{v}");

    let plain = w.started("bob", "bob/Copies", &ids[3..]).await;
    status["ended"] = w.ended("bob", &plain).await;
    let refused = w.started("bob", "bob/Copies", &ids[2..3]).await;
    status["refused"] = w.ended("bob", &refused).await;
    w.ok("bob", "POST", &at(&refused, "/there"), json!({"again": false})).await;
    status["refused_seen"] = w.status("bob", &refused).await;
    let dead = {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        job_test::planted(w.store(), &ids[1..2])
    };
    status["stopped"] = w.status("bob", &dead).await;
    replies["cancel"] = reply(w.ask("bob", "POST", &at(&dead, "/cancel"), json!({})).await);
    status["cancelled"] = w.status("bob", &dead).await;
    replies["unknown"] = reply(w.ask("bob", "GET", &at("0123456789abcdef", ""), Value::Null).await);

    // What is another one each time gets a fixed name.
    for v in status.as_object_mut().unwrap().values_mut() {
        v["started"] = json!(5);
        v["results"].as_array_mut().unwrap().iter_mut().for_each(|r| r["new_id"] = json!("new"));
    }
    let mut got = json!({"status": status, "replies": replies}).to_string();
    for (id, name) in
        ids.iter().zip(["a", "b", "x", "single"]).chain([(&asked, "job"), (&plain, "job"), (&refused, "job"), (&dead, "job"), (&more, "job2")])
    {
        got = got.replace(&format!("\"{id}\""), &format!("\"{name}\""));
    }
    let got: Value = serde_json::from_str(&got).unwrap();
    let kept: Value = serde_json::from_str(include_str!("testdata/copy-answers.json")).unwrap();
    assert!(got == kept, "the server says something else now; put this in testdata/copy-answers.json and run the page's tests: {got}");
}

/// A damaged record of somebody else's drive says nothing about pictures that aren't in it.
#[tokio::test]
async fn another_drives_damaged_record_stops_no_copy() {
    let w = world("damaged").await;
    let other = w.ok("cem", "POST", "/api/drives", json!({"name": "Other"})).await["id"].as_str().unwrap().to_string();
    w.put(&format!("+{other}/in.jpg"), &picture(50));
    w.put("bob/own.jpg", &picture(51));
    w.scan();
    let ids = w.ids(&["ann/Trip/a.jpg", "bob/own.jpg", "ann/ZZSECRETup/private.jpg"]);
    let inside = w.id(&format!("+{other}/in.jpg"));
    std::fs::write(w.store().full(&format!("+{other}/.drive.json")), b"{\"format\": 1,").unwrap();
    let v = w.copied(&ids).await;
    assert_eq!((&v["state"], &v["copied"], v["failed"].as_array().unwrap().len()), (&json!("done"), &json!(1), 2), "{v}");
    // About one that is in it nobody knows.
    let v = w.copied(&[inside]).await;
    assert!(v["state"] == "failed" && v["message"].as_str().unwrap().contains("couldn't read who shares"), "{v}");
}

/// Under "all of My files" the copies are in the library at once, also in a folder Photos had not looked
/// at yet.
#[tokio::test]
async fn copies_show_in_photos_in_a_folder_it_never_looked_at() {
    let w = world("newfolder").await;
    w.put("bob/Fresh/x.txt", b"x");
    w.scan();
    let job = w.started("bob", "bob/Fresh", &w.ids(&["ann/Trip/a.jpg"])).await;
    let v = w.ended("bob", &job).await;
    assert_eq!((&v["copied"], &v["in_photos"]), (&json!(1), &json!(true)), "{v}");
    let all = w.ok("bob", "GET", "/api/photos?all=1", Value::Null).await;
    assert!(all.to_string().contains(&copy_ids(&v)[0]), "{all}");
}

/// A page that opens later learns where the copies went, also after the folder got another name.
#[tokio::test]
async fn the_status_names_the_folder_as_it_is_now() {
    let w = world("folder-now").await;
    let v = w.copied(&w.ids(&["ann/Trip/a.jpg"])).await;
    assert_eq!((&v["copied"], &v["folder"]), (&json!(1), &json!("bob/Copies")), "{v}");
    let job = v["job"].as_str().unwrap();
    w.ok("bob", "POST", "/api/folders/rename?path=bob/Copies&name=Holiday", Value::Null).await;
    assert_eq!(w.status("bob", job).await["folder"], "bob/Holiday");
    let list = w.ok("bob", "GET", "/api/files/batch", Value::Null).await;
    assert_eq!(list[0]["folder"], "bob/Holiday", "{list}");
}

/// Two big moves or copies between disks hold both copy places: the person reads that the copy waits,
/// not "0 of 1" for as long as they take.
#[tokio::test]
async fn a_copy_behind_two_transfers_says_that_it_waits() {
    let w = world("queue").await;
    let ahead: Vec<String> = ["Albums", "Link"]
        .iter()
        .map(|name| {
            job_test::pause_next(w.store());
            let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
            match w.store().begin_transfer(true, &format!("ann/{name}"), &format!("ann/{name} copy"), None, "ann") {
                Ok(store::Reply::Json(v, _)) => v["job"].as_str().unwrap().to_string(),
                Ok(_) => panic!("no job"),
                Err(b) => panic!("{}", b.msg),
            }
        })
        .collect();
    for job in &ahead {
        w.one_copied(job).await;
    }
    let job = w.started("bob", "bob/Copies", &w.ids(&["ann/One/single.jpg"])).await;
    let t = Instant::now();
    while job_test::progress(&job).is_none() {
        assert!(t.elapsed() < Duration::from_secs(60), "never asked for a place: {}", job_test::jobs_report());
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let v = w.status("bob", &job).await;
    assert_eq!((&v["state"], &v["waiting"], &v["done"]), (&json!("running"), &json!(true), &json!(0)), "{v}");
    ahead.iter().for_each(|j| job_test::resume_job(j));
    let v = w.ended("bob", &job).await;
    assert_eq!((&v["copied"], &v["waiting"]), (&json!(1), &json!(false)), "{v}");
}
