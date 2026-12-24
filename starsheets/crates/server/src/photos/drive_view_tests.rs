//! Card 585: a shared drive's pictures in Photos, by folder, for every member (Manager, Editor,
//! Viewer), whether or not they chose their own Photos folders; nothing for anybody else, the
//! server's owner too. Through the real router.

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth};
use serde_json::json;

/// What only the drive's members may read: a folder and the pictures in it carry it.
const MARK: &str = "ZZDRIVE";

/// ada owns the server and is in no drive; bob is Manager and looks for pictures only in one of
/// his folders; dora is Editor and never chose; cem is Viewer and added a server folder of his own.
struct World {
    app: Shared,
    id: String,
}

impl World {
    fn top(&self) -> String {
        format!("+{}", self.id)
    }

    fn url(&self, below: &str, more: &str) -> String {
        format!("/api/photos?folder=%2B{}{below}{more}", self.id)
    }

    async fn set_members(&self, members: Value) {
        let v = get(&self.app, &format!("/api/drives/{}", self.id), Some("bob"), &[]).await.json["version"].clone();
        let r = send(
            &self.app,
            "PUT",
            &format!("/api/drives/{}/members", self.id),
            Some("bob"),
            &[],
            &json!({"members": members, "version": v}).to_string(),
        )
        .await;
        assert_eq!(r.status, 200, "members: {}", r.json);
    }

    fn put(&self, path: &str, picture: Vec<u8>) {
        let full = self.app.store.full(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, picture).unwrap();
        self.app.store.synced_index().unwrap();
        crate::listcache::changed();
    }

    fn svc(&self) -> Arc<Photos> {
        service(&self.app.store).expect("photos")
    }

    async fn settle(&self) {
        testkit::settle_async(&self.svc()).await;
    }
}

async fn world(name: &str) -> World {
    let s = Store { root: tmp(&format!("drive-view-{name}")), keep: 3, spaces: true };
    for u in ["ada", "bob", "dora", "cem"] {
        auth::add(&s, u, u, &format!("{u}password1")).unwrap();
        std::fs::create_dir_all(s.full(&format!("{u}/Pics"))).unwrap();
    }
    std::fs::write(s.full("bob/Pics/own.jpg"), jpeg(&halves(30, 20))).unwrap();
    s.synced_index().unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    for (list, body) in [("photos-mode", json!({"mode": "only"})), ("photos-only", json!({"path": "bob/Pics"}))] {
        let r = send(&app, "POST", &format!("/api/library-paths/{list}"), Some("bob"), &[], &body.to_string()).await;
        assert_eq!(r.status, 200, "bob's choice: {}", r.json);
    }
    let made = send(&app, "POST", "/api/drives", Some("bob"), &[], &json!({"name": format!("{MARK} team")}).to_string()).await;
    assert_eq!(made.status, 200, "{}", made.json);
    let w = World { app, id: made.json["id"].as_str().unwrap().to_string() };
    w.set_members(json!([["bob", "manager"], ["dora", "editor"], ["cem", "viewer"]])).await;
    w.put(&format!("+{}/{MARK}-top.jpg", w.id), jpeg(&halves(60, 40)));
    w.put(&format!("+{}/{MARK}-sub/{MARK}-deep.jpg", w.id), jpeg(&halves(40, 60)));
    // The scan at the server's start is over: what follows is the drive's own first reading.
    w.settle().await;
    w
}

fn names(g: &Got) -> Vec<String> {
    let mut v: Vec<String> = g.json["photos"].as_array().into_iter().flatten().filter_map(|f| f["name"].as_str().map(str::to_string)).collect();
    v.sort();
    v
}

/// Asks as the page does until the answer no longer says that something waits.
async fn until_quiet(w: &World, url: &str, who: &str) -> Got {
    let t = Instant::now();
    loop {
        let g = get(&w.app, url, Some(who), &[]).await;
        assert_eq!((g.status, g.json["enabled"].clone()), (200, json!(true)), "{who}: {}", g.json);
        if g.json["waiting"] == json!(0) {
            return g;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "{who} waits for ever: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The first member to open a drive, in each role: no red line, no "Turn on", and while the drive
/// is being read the list says so, so the page asks again and gets the pictures. Not one `settle`
/// after the opening: that would hide a list that ends in "No photos yet".
#[tokio::test]
async fn the_first_opening_by_each_role_ends_in_the_pictures() {
    for who in ["bob", "dora", "cem"] {
        let w = world(&format!("first-{who}")).await;
        assert!(!w.svc().covers(&w.top()), "a drive nobody opened in Photos is not read");
        let root = w.app.store.root.clone();
        super::tests::pause_scans(&root);
        for look in ["first", "second"] {
            let g = get(&w.app, &w.url("", "&sub=1"), Some(who), &[]).await;
            assert_eq!(g.status, 200, "{who}, {look} look: {}", g.json);
            assert_eq!(names(&g), Vec::<String>::new(), "{who}: the scan stands still");
            let busy = g.json["waiting"].as_u64().unwrap() >= 1;
            assert_eq!((&g.json["enabled"], busy, &g.json["reading"]), (&json!(true), true, &json!(true)), "{who}, {look} look: {}", g.json);
            assert_eq!((&g.json["can_enable"], &g.json["can_disable"]), (&json!(false), &json!(false)), "{who}: no switch in a drive");
        }
        super::tests::resume_scans(&root);
        let g = until_quiet(&w, &w.url("", "&sub=1"), who).await;
        assert_eq!(names(&g), [format!("{MARK}-deep.jpg"), format!("{MARK}-top.jpg")], "{who}: {}", g.json);
        assert_eq!(g.json["reading"], json!(false), "{who}");
        // This folder only, and the folder inside.
        assert_eq!(names(&until_quiet(&w, &w.url("", ""), who).await), [format!("{MARK}-top.jpg")], "{who}");
        assert_eq!(names(&until_quiet(&w, &w.url(&format!("/{MARK}-sub"), ""), who).await), [format!("{MARK}-deep.jpg")], "{who}");
        // The grid's picture, the bigger one and the one the open picture shows.
        let p = &g.json["photos"][0];
        for size in [256, 1024, 2560] {
            let url = format!("/api/photos/thumb/{}/{size}?v={}", p["id"].as_str().unwrap(), p["v"].as_str().unwrap());
            let t = Instant::now();
            loop {
                let r = get(&w.app, &url, Some(who), &[]).await;
                if r.status == 200 {
                    assert!(r.bytes.len() > 100, "{who} {size}");
                    break;
                }
                assert!(matches!(r.status, 202 | 503) && t.elapsed() < Duration::from_secs(60), "{who} {size}: {} {}", r.status, r.json);
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

/// Opened first at a folder inside: the whole drive is switched on, as a share's switch (nobody's
/// own), and it says it is busy although that folder's own pictures are known already.
#[tokio::test]
async fn a_folder_inside_switches_the_whole_drive_on() {
    let w = world("inside").await;
    let sub = format!("{}/{MARK}-sub", w.top());
    // Only the folder inside is on, as a Viewer's opening left it before card 585.
    w.svc().enable(&sub, index::SHARE_ON).unwrap();
    w.settle().await;
    super::tests::pause_scans(&w.app.store.root);
    for _ in 0..2 {
        let g = get(&w.app, &w.url("", "&sub=1"), Some("cem"), &[]).await;
        assert_eq!(names(&g), [format!("{MARK}-deep.jpg")], "control: known already");
        assert_eq!(g.json["reading"], json!(true), "the rest is still being read: {}", g.json);
    }
    super::tests::resume_scans(&w.app.store.root);
    assert_eq!(until_quiet(&w, &w.url("", "&sub=1"), "cem").await.json["photos"].as_array().unwrap().len(), 2);

    let w = world("inside2").await;
    until_quiet(&w, &w.url(&format!("/{MARK}-sub"), ""), "dora").await;
    let svc = w.svc();
    assert!(svc.covers(&w.top()) && !svc.covers_own(&w.top()), "the drive's top is on, for nobody in particular");
}

/// Put in by hand (not through Starbase), a picture has no id until the drive is walked: the first
/// answer can't show it yet, so it says busy even when the scan is over by then.
#[tokio::test]
async fn a_picture_put_in_by_hand_shows_too() {
    let w = world("by-hand").await;
    std::fs::write(w.app.store.full(&format!("{}/{MARK}-hand.jpg", w.top())), jpeg(&halves(50, 50))).unwrap();
    // The scan of the whole drive ends before the one this request waits for: the scanner is busy
    // elsewhere, and a look at the top folder alone stands in the queue already.
    let (svc, root) = (w.svc(), w.app.store.root.clone());
    let queue = || svc.scans.lock().unwrap().order.len();
    super::tests::pause_scans(&root);
    svc.request_scan("bob/Pics", true, true);
    while queue() > 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    svc.request_scan(&w.top(), false, true);
    let url = w.url("", "");
    let (g, ()) = tokio::join!(get(&w.app, &url, Some("cem"), &[]), async {
        while queue() < 2 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        super::tests::resume_scans(&root);
    });
    assert_eq!((g.status, &g.json["reading"]), (200, &json!(true)), "{}", g.json);
    assert_eq!(names(&until_quiet(&w, &w.url("", ""), "cem").await), [format!("{MARK}-hand.jpg"), format!("{MARK}-top.jpg")]);
}

/// After a restart in the middle of the first reading nobody remembers it was the first; the
/// drive has no pictures yet and a scan runs: still "busy". An empty drive ends in "nothing".
#[tokio::test]
async fn a_drive_without_pictures_is_busy_only_while_a_scan_runs() {
    let w = world("restart").await;
    until_quiet(&w, &w.url("", "&sub=1"), "bob").await;
    for f in [format!("{MARK}-top.jpg"), format!("{MARK}-sub/{MARK}-deep.jpg")] {
        std::fs::remove_file(w.app.store.full(&format!("{}/{f}", w.top()))).unwrap();
    }
    w.svc().scan(&[(w.top(), true)]);
    w.settle().await;
    let g = get(&w.app, &w.url("", "&sub=1"), Some("bob"), &[]).await;
    assert_eq!((names(&g).len(), &g.json["reading"], &g.json["waiting"]), (0, &json!(false), &json!(0)), "an empty drive: {}", g.json);
    w.svc().scanning.store(true, Ordering::SeqCst);
    let g = get(&w.app, &w.url("", "&sub=1"), Some("bob"), &[]).await;
    assert_eq!((&g.json["reading"], &g.json["waiting"]), (&json!(true), &json!(1)), "{}", g.json);
    // An own folder says what it always said.
    let own = get(&w.app, "/api/photos?folder=dora/Pics&sub=1", Some("dora"), &[]).await;
    assert_eq!((own.status, &own.json["reading"]), (200, &json!(false)), "{}", own.json);
    w.svc().scanning.store(false, Ordering::SeqCst);
}

/// The switch can't be written: the answer is an error, not an empty drive, and the next opening
/// works (nothing is left standing on "busy" or "on").
#[tokio::test]
async fn a_failed_switching_on_says_so_and_the_next_try_works() {
    let w = world("fails").await;
    let sql = |s: &str| w.svc().db().conn().execute_batch(s).unwrap();
    sql("ALTER TABLE folders RENAME TO folders_away");
    let g = get(&w.app, &w.url("", "&sub=1"), Some("dora"), &[]).await;
    sql("ALTER TABLE folders_away RENAME TO folders");
    assert_eq!(g.status, 503, "{}", g.json);
    assert!(g.json["error"].is_string() && !w.svc().covers(&w.top()));
    assert!(!w.svc().first_look(&w.top()), "no scan was asked for: nothing is being read");
    assert_eq!(names(&until_quiet(&w, &w.url("", "&sub=1"), "dora").await).len(), 2);
}

/// Nobody can switch Photos on or off for a drive: it is on for its members.
#[tokio::test]
async fn a_drive_has_no_photos_switch() {
    let w = world("switch").await;
    until_quiet(&w, &w.url("", ""), "bob").await;
    for act in ["enable", "disable"] {
        let r = send(&w.app, "POST", &format!("/api/photos/{act}?folder=%2B{}", w.id), Some("bob"), &[], "").await;
        assert_eq!(r.status, 403, "{act}: {}", r.json);
    }
    assert!(w.svc().covers(&w.top()), "still on");
    let own = send(&w.app, "POST", "/api/photos/enable?folder=dora/Pics", Some("dora"), &[], "").await;
    assert_eq!(own.status, 200, "control: an own folder has one: {}", own.json);
}

/// Who is not in the drive, the server's owner first of all, reads no name, number or picture of
/// it; a real drive answers like a made-up one. A member taken out reads nothing more.
#[tokio::test]
async fn nobody_else_learns_anything_of_a_drive() {
    let w = world("outside").await;
    w.settle().await;
    let before = get(&w.app, "/api/photos/status", Some("ada"), &[]).await.json;
    let list = until_quiet(&w, &w.url("", "&sub=1"), "cem").await;
    assert!(String::from_utf8_lossy(&list.bytes).contains(MARK), "control: a member reads the mark");
    w.settle().await;
    w.svc().full_scan();
    let pic = list.json["photos"][0]["id"].as_str().unwrap().to_string();
    let v = list.json["photos"][0]["v"].as_str().unwrap().to_string();

    for below in ["", &format!("/{MARK}-sub")] {
        let real = get(&w.app, &w.url(below, "&sub=1"), Some("ada"), &[]).await;
        let made_up = get(&w.app, "/api/photos?folder=%2Babcdef012345&sub=1", Some("ada"), &[]).await;
        assert_eq!((real.status, &real.bytes), (403, &made_up.bytes), "{below}: {}", real.json);
    }
    // The rule itself too, not only the role each route asks for first.
    for (who, sees) in [("ada", false), ("cem", true)] {
        let user = auth::users(&w.app.store).into_iter().find(|u| u.username == who).unwrap();
        let acc = crate::sharing::Access::new(&w.app.store, true, Some(&user));
        assert_eq!(acc.photo_allowed(&w.app.store, &format!("{}/{MARK}-top.jpg", w.top())), sees, "{who}");
    }
    let thumb = format!("/api/photos/thumb/{pic}/256?v={v}");
    // A picture's id answers exactly like a made-up one.
    let as_made_up = async |who: &str| {
        let real = get(&w.app, &thumb, Some(who), &[]).await;
        let made_up = get(&w.app, &thumb.replace(&pic, "0123456789abcdef"), Some(who), &[]).await;
        assert!(matches!(real.status, 403 | 404), "{who}: {} {}", real.status, real.json);
        assert_eq!((real.status, &real.bytes), (made_up.status, &made_up.bytes), "{who}: {} / {}", real.json, made_up.json);
    };
    as_made_up("ada").await;
    for url in [
        "/api/photos?all=1",
        "/api/photos?all=1&ids=1",
        "/api/photos?all=1&months=1",
        "/api/photos?counts=1",
        "/api/photos/status",
        "/api/photos/shared",
        "/api/photos/duplicates",
        "/api/photos/lookalikes",
        "/api/photos/people",
        "/api/photos/albums",
        "/api/photos/background",
        "/api/photos/scan",
        "/api/drives",
    ] {
        let g = get(&w.app, url, Some("ada"), &[]).await;
        let said = String::from_utf8_lossy(&g.bytes).to_string();
        assert!(!said.contains(MARK) && !said.contains(&w.id) && !said.contains(&pic), "{url}: {said}");
    }
    let after = get(&w.app, "/api/photos/status", Some("ada"), &[]).await.json;
    assert_eq!(after["pictures"], before["pictures"], "the owner's totals don't move with a drive");
    assert_eq!(after["last_rescan"]["files"], json!(1), "bob's one picture, not the drive's: {after}");
    // Nor do the pictures still to be read: one of the drive's is not counted, bob's own is.
    for (which, pending) in [("path LIKE '+%'", 0), ("path = 'bob/Pics/own.jpg'", 1)] {
        let set = |state: u8, only: &str| w.svc().db().conn().execute(&format!("UPDATE photos SET state = {state} WHERE {only}"), []).unwrap();
        assert!(set(0, which) >= 1, "control: {which}");
        let said = w.svc().status()["pictures"].clone();
        set(1, which);
        assert_eq!((&said["pending"], &said["hidden"]), (&json!(pending), &json!(0)), "{which}: {said}");
    }

    // Its members see it only in the drive itself.
    for who in ["bob", "dora", "cem"] {
        let g = get(&w.app, "/api/photos?all=1", Some(who), &[]).await;
        assert!(g.status == 200 && !String::from_utf8_lossy(&g.bytes).contains(MARK), "{who}: {}", g.json);
    }
    // cem is taken out while the drive is open.
    assert_eq!(get(&w.app, &thumb, Some("cem"), &[]).await.status, 200, "control");
    w.set_members(json!([["bob", "manager"], ["dora", "editor"]])).await;
    let g = get(&w.app, &w.url("", "&sub=1"), Some("cem"), &[]).await;
    assert_eq!(g.status, 403, "{}", g.json);
    assert!(!String::from_utf8_lossy(&g.bytes).contains(MARK));
    as_made_up("cem").await;
}
