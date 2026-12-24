//! Card 345 (R4) slice 1: the conformance test of the one "which pictures can I see" rule
//! ([`crate::photos::visible::Visible`]). For each person (the server owner, a viewer, someone
//! with a folder switched on only for a share) the set behind every library screen, read through
//! its HTTP route, must equal [`Visible::library`]. A screen that does not yet is pinned as it is
//! today, with an `#[ignore]` twin naming the divergence (cards/345-ar.md) that its slice turns on.
//!
//! The world: ada (owner), bob and cara each have Photos on for their own `Pics`. ada shares
//! `ada/Pics` with bob by name, and `ada/ForCara` (outside her Photos) with cara, so it is switched
//! on only for that share (card 292). Every folder holds `u1..u3.jpg` and an exact pair `d1.jpg` =
//! `d2.jpg`, all at one time and place (one moment each); contents differ between folders. Every content has one face.
//!
//! No timing assertions; waits are bounded loops for the background reader.

use super::http::{Got, get, send};
use super::*;
use crate::photos::faces::{self, Found};
use crate::photos::visible::Visible;
use crate::sharing::Access;
use crate::{Shared, auth};
use std::collections::BTreeSet;

const FOLDERS: [&str; 4] = ["ada/Pics", "bob/Pics", "cara/Pics", "ada/ForCara"];
const WHO: [&str; 3] = ["ada", "bob", "cara"];
const OFF: &str = "ada/Off/o.jpg";
/// Slice 2: cara's folder Photos is on for that her library leaves out (divergence 4).
const LOST: &str = "cara/Lost/l.jpg";
/// Slice 2: the one picture cara shares with bob by name (the file only, divergence 2).
const SHARED_ONE: &str = "cara/Pics/u1.jpg";

struct World {
    app: Shared,
    svc: Arc<Photos>,
    root: std::path::PathBuf,
    /// path -> file id
    ids: HashMap<String, String>,
}

impl World {
    fn user(&self, who: &str) -> auth::User {
        auth::users(&self.app.store).into_iter().find(|u| u.username == who).unwrap_or_else(|| panic!("no user {who}"))
    }
    fn access(&self, who: &str) -> Access {
        Access::new(&self.app.store, true, Some(&self.user(who)))
    }
    fn path_of(&self, id: &str) -> String {
        self.ids.iter().find(|(_, i)| i.as_str() == id).map(|(p, _)| p.clone()).unwrap_or_else(|| panic!("no id {id}"))
    }
    /// The rule's library, as paths.
    fn library(&self, who: &str) -> BTreeSet<String> {
        Visible::library(&self.app, &self.access(who), &self.svc).into_iter().map(|s| s.1).collect()
    }
    /// The paths of every known file id that appears anywhere under `v`.
    fn paths_in(&self, v: &Value) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        walk(v, &mut |s| {
            if self.ids.values().any(|i| i == s) {
                out.insert(self.path_of(s));
            }
        });
        out
    }
}

fn walk(v: &Value, f: &mut impl FnMut(&str)) {
    match v {
        Value::String(s) => f(s),
        Value::Array(a) => a.iter().for_each(|x| walk(x, f)),
        Value::Object(o) => o.values().for_each(|x| walk(x, f)),
        _ => {}
    }
}

/// One content per picture: an exact pair `d1`/`d2` stands for one content `d`.
fn contents(paths: &BTreeSet<String>) -> BTreeSet<String> {
    paths.iter().map(|p| p.replace("/d1.jpg", "/d.jpg").replace("/d2.jpg", "/d.jpg")).collect()
}

fn pairs(paths: &BTreeSet<String>) -> BTreeSet<String> {
    paths.iter().filter(|p| p.ends_with("/d1.jpg") || p.ends_with("/d2.jpg")).cloned().collect()
}

fn set(paths: &[&str]) -> BTreeSet<String> {
    paths.iter().map(|p| p.to_string()).collect()
}

/// A folder's five pictures (Moments needs at least `events::MIN_PICS` in one moment).
fn five(folder: &str) -> Vec<String> {
    ["u1.jpg", "u2.jpg", "u3.jpg", "d1.jpg", "d2.jpg"].iter().map(|n| format!("{folder}/{n}")).collect()
}

async fn ok(app: &Shared, uri: &str, who: &str) -> Value {
    let g: Got = get(app, uri, Some(who), &[]).await;
    assert_eq!(g.status, 200, "{who} {uri}: {}", g.json);
    g.json
}

async fn world(what: &str) -> World {
    let root = tmp(what);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    // The first account is the server's owner.
    for (u, n) in [("ada", "Ada"), ("bob", "Bob"), ("cara", "Cara")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let gps = Some(((51, 30, 0), 'N', (0, 7, 0), 'W'));
    for (i, f) in FOLDERS.iter().enumerate() {
        let w = 40 + i as u32 * 8;
        // One time and place for all: each person's library is one moment.
        let pic = |h: u32| with_exif(&jpeg(&halves(w, h)), &exif_block(1, "2024:07:14 18:30:05", gps));
        let d = pic(50);
        for (n, b) in [("u1.jpg", &pic(30)), ("u2.jpg", &pic(34)), ("u3.jpg", &pic(38)), ("d1.jpg", &d), ("d2.jpg", &d)] {
            let p = format!("{f}/{n}");
            std::fs::create_dir_all(s.full(&p).parent().unwrap()).unwrap();
            std::fs::write(s.full(&p), b).unwrap();
        }
    }
    // A picture of ada's in a folder Photos is off for (card 275: Photos does not show it).
    std::fs::create_dir_all(s.full(OFF).parent().unwrap()).unwrap();
    std::fs::write(s.full(OFF), jpeg(&halves(90, 30))).unwrap();
    std::fs::create_dir_all(s.full(LOST).parent().unwrap()).unwrap();
    std::fs::write(s.full(LOST), jpeg(&halves(92, 30))).unwrap();
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let _ = s.synced_folders().unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    for who in WHO {
        let g = send(&app, "POST", &format!("/api/photos/enable?folder={who}/Pics"), Some(who), &[], "").await;
        assert_eq!(g.status, 200, "{who}: {}", g.json);
    }
    // Shared through the route the app uses (it switches ada/ForCara on for cara's share).
    for (path, who) in [("ada%2FPics", "bob"), ("ada%2FForCara", "cara")] {
        let body = json!({"people": {who: "view"}}).to_string();
        let r = send(&app, "POST", &format!("/api/folders/sharing?path={path}"), Some("ada"), &[], &body).await;
        assert!(r.status < 300, "share {path}: {} {}", r.status, r.json);
    }
    // Slice 2 (divergences 2 and 4): one picture of cara's shared with bob by name (only the
    // file, not its folder), a shared drive with a Photos folder, and a folder cara switched on
    // that her library then left out ("Only these folders"): on, but outside every library.
    let one = &ids[SHARED_ONE];
    let r = send(&app, "POST", &format!("/api/files/{one}/sharing"), Some("cara"), &[], &json!({"people": {"bob": "view"}}).to_string()).await;
    assert_eq!(r.status, 200, "share one picture: {}", r.json);
    let d = send(&app, "POST", "/api/drives", Some("ada"), &[], &json!({"name": "Team"}).to_string()).await;
    assert!(d.status < 300, "drive: {} {}", d.status, d.json);
    let drive_pic = format!("+{}/Pics/t.jpg", d.json["id"].as_str().expect("a drive id"));
    std::fs::create_dir_all(app.store.full(&drive_pic).parent().unwrap()).unwrap();
    std::fs::write(app.store.full(&drive_pic), jpeg(&halves(94, 30))).unwrap();
    let _ = send(&app, "POST", &format!("/api/photos/enable?folder=%2B{}", &drive_pic[1..drive_pic.len() - 6]), Some("ada"), &[], "").await;
    let g = send(&app, "POST", &format!("/api/photos/enable?folder={}", &LOST[..9]), Some("cara"), &[], "").await;
    assert_eq!(g.status, 200, "cara/Lost on: {}", g.json);
    // Read cara/Lost BEFORE "Only these folders" hides it: the reader leaves a picture no library
    // shows Pending (17 Dec: read or not depended on which came first, so the owner's Look-alikes
    // count did too). Test stores have no watcher (mod.rs `watcher_for`): ask for the scan.
    let svc = service(&app.store).unwrap();
    let ready = |p: &str| svc.row(p).is_some_and(|r| r.state == State::Ready);
    let t = Instant::now();
    while !ready(LOST) {
        let ticket = svc.request_scan(&LOST[..9], false, true);
        svc.wait_scan(ticket, Duration::from_secs(10));
        super::testkit::settle_async(&svc).await;
        assert!(t.elapsed() < Duration::from_secs(90), "cara/Lost never read: {:?}", svc.row(LOST).map(|r| r.state));
    }
    let g = send(&app, "POST", "/api/library-paths/photos-mode", Some("cara"), &[], &json!({"mode": "only"}).to_string()).await;
    assert_eq!(g.status, 200, "cara: only these folders: {}", g.json);
    let g = send(&app, "POST", "/api/library-paths/photos-only", Some("cara"), &[], &json!({"path": "cara/Pics"}).to_string()).await;
    assert_eq!(g.status, 200, "cara picks cara/Pics: {}", g.json);
    let ids: HashMap<String, String> = app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    assert!(ids.contains_key(&drive_pic), "the drive picture has an id");
    // Positive controls of the setup: Photos is on for cara/Lost but it shows it in no library,
    // and it was read (the owner's Look-alikes counts it, pinned in the conformance test).
    assert!(svc.covers(LOST) && !svc.shows()(LOST), "cara/Lost: on, outside every library");
    // Every picture read (ada/ForCara too, for cara), and its thumbnail known.
    let all: Vec<String> = FOLDERS.iter().flat_map(|f| five(f)).collect();
    let t = Instant::now();
    loop {
        super::testkit::settle_async(&svc).await;
        let thumbs: HashSet<String> = svc.with_db(faces::thumb_paths).unwrap_or_default().into_iter().map(|(_, p)| p).collect();
        if all.iter().all(|p| ready(p) && thumbs.contains(p)) && ready(LOST) {
            break;
        }
        let late: Vec<&String> = all.iter().filter(|p| !ready(p) || !thumbs.contains(*p)).collect();
        assert!(t.elapsed() < Duration::from_secs(90), "never read: {late:?}, cara/Lost: {:?}", svc.row(LOST).map(|r| r.state));
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // One face per content, nothing alike, never grouped: each is its own People entry.
    let model = svc.face_model().to_string();
    let mut thumbs: Vec<String> = svc.with_db(faces::thumb_paths).unwrap().into_iter().map(|(t, _)| t).collect();
    thumbs.sort();
    thumbs.dedup();
    for (i, th) in thumbs.iter().enumerate() {
        let a = i as f32 * 0.7;
        let e = vec![a.cos(), a.sin(), 0.0, 0.0];
        let f = Found { x: 0.1, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: e };
        svc.with_db(|ix| faces::keep(ix, th, &model, &[f])).unwrap();
    }
    World { app, svc, root, ids }
}

/// What each screen counts for `who`, as paths (Look-alikes: how many contents it checks).
struct Screens {
    all_photos: BTreeSet<String>,
    total: u64,
    moments: BTreeSet<String>,
    places: BTreeSet<String>,
    people: BTreeSet<String>,
    duplicates: BTreeSet<String>,
    lookalikes: u64,
}

async fn screens(w: &World, who: &str) -> Screens {
    let app = &w.app;
    let all = ok(app, "/api/photos?all=1", who).await;
    let total = ok(app, "/api/photos?counts=1", who).await["total"].as_u64().expect("a total");
    // Moments lists each moment with a cover: every picture is read from each opened moment.
    let mut moments = BTreeSet::new();
    for ev in ok(app, "/api/photos/events", who).await["events"].as_array().cloned().unwrap_or_default() {
        let id = ev["id"].as_str().expect("a moment id").to_string();
        let one = ok(app, &format!("/api/photos/events?event={}", id.replace(' ', "%20")), who).await;
        moments.extend(w.paths_in(&one["photos"]));
    }
    let places = w.paths_in(&ok(app, "/api/photos/places?all=1", who).await["photos"]);
    let people = ok(app, "/api/photos/people", who).await;
    // Duplicates: bounded wait for the exact-copy groups (read after the pictures).
    let t = Instant::now();
    let dups = loop {
        let d = ok(app, "/api/photos/duplicates", who).await;
        let n = d["total"].as_u64().unwrap_or(0);
        if n as usize == pairs(&w.library(who)).len() / 2 || t.elapsed() > Duration::from_secs(30) {
            break d;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    let looks = looks_ready(app, who).await;
    Screens {
        all_photos: w.paths_in(&all["photos"]),
        total,
        moments,
        places,
        people: w.paths_in(&json!([people["groups"], people["people"]])),
        duplicates: w.paths_in(&dups["groups"]),
        lookalikes: looks["checking"]["total"].as_u64().unwrap_or_else(|| panic!("{who}: no checking total: {looks}")),
    }
}

/// Look-alikes for `who`, asked until it is on (bounded wait for the background reader).
async fn looks_ready(app: &Shared, who: &str) -> Value {
    let t = Instant::now();
    loop {
        let l = ok(app, "/api/photos/lookalikes", who).await;
        if l["enabled"] == true || t.elapsed() > Duration::from_secs(30) {
            return l;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// The screens that already agree with the rule, for every person.
fn agree(who: &str, lib: &BTreeSet<String>, s: &Screens) {
    assert_eq!(&s.all_photos, lib, "{who}: All photos");
    assert_eq!(s.total, lib.len() as u64, "{who}: All photos total");
    assert_eq!(&s.moments, lib, "{who}: Moments");
    // Every picture is placed and each person may know the place of their own library (slice 2b:
    // a picture shared by name, view only and placeless, is in no library any more).
    assert_eq!(&s.places, lib, "{who}: Places");
    // People lists one picture per content (its cover).
    assert_eq!(contents(&s.people), contents(lib), "{who}: People");
}

#[tokio::test]
async fn each_screen_counts_the_same_library_for_owner_viewer_and_share_only() {
    let w = world("visible-s1").await;
    // Positive controls: the rule's set is what card 292 / 316 decided, never empty.
    let ada = w.library("ada");
    assert!(five("ada/Pics").iter().all(|p| ada.contains(p)), "the owner's own pictures: {ada:?}");
    assert!(!ada.iter().any(|p| p.starts_with("ada/ForCara/")), "switched on only for a share: in nobody's library: {ada:?}");
    assert!(!ada.contains(OFF), "Photos is off for its folder: not shown, not in the library");
    // Divergence 2, closed by slice 2b (James 18 Dec: shared by name = only in Shared with me):
    // neither ONE FILE shared with bob by name nor a FOLDER shared by name (ada/Pics) is his.
    let bob: BTreeSet<String> = five("bob/Pics").into_iter().collect();
    assert_eq!(w.library("bob"), bob, "the viewer: his own only, never a file or folder shared with him by name");
    assert_eq!(w.library("cara"), five("cara/Pics").into_iter().collect(), "share-only: her own, never ada/ForCara");
    for who in WHO {
        let lib = w.library(who);
        let s = screens(&w, who).await;
        agree(who, &lib, &s);
        // Slice 4 (divergences 1 and 4 closed): Duplicates and Look-alikes count the library too.
        // Never ada's folder shared with bob by name (James 18 Dec: only in Shared with me), and
        // never cara/Lost, on for Photos but outside every library, in the owner's count.
        assert_eq!(s.duplicates, pairs(&lib), "{who}: Duplicates");
        assert_eq!(s.lookalikes, contents(&lib).len() as u64, "{who}: Look-alikes");
    }
    let _ = std::fs::remove_dir_all(&w.root);
}

/// Divergence 3 (slice 2, lead decision 17 Dec: the per-FILE check): a picture that became a
/// link, or was deleted, since the file list was taken is in no library and on no screen, while
/// the index still has both (the reader is held). All photos showed them until slice 2.
#[tokio::test]
async fn a_symlinked_or_vanished_picture_is_in_no_screen() {
    let w = world("visible-s2-link").await;
    // Two more of ada's pictures in her one moment (it keeps its 5 after two go), read and known.
    let gps = Some(((51, 30, 0), 'N', (0, 7, 0), 'W'));
    let (link, gone) = ("ada/Pics/x1.jpg", "ada/Pics/x2.jpg");
    for (p, h) in [(link, 42), (gone, 46)] {
        std::fs::write(w.app.store.full(p), with_exif(&jpeg(&halves(96, h)), &exif_block(1, "2024:07:14 18:30:05", gps))).unwrap();
    }
    let ids: HashMap<String, String> = w.app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let w = World { ids, ..w };
    let t = Instant::now();
    while ![link, gone].iter().all(|p| w.svc.row(p).is_some_and(|r| r.state == State::Ready)) {
        // A test store's Photos runs without the file watcher (photos/mod.rs `watcher_for`): ask
        // for the scan of ada/Pics that the watcher would have asked for.
        let ticket = w.svc.request_scan("ada/Pics", false, true);
        w.svc.wait_scan(ticket, Duration::from_secs(10));
        super::testkit::settle_async(&w.svc).await;
        assert!(t.elapsed() < Duration::from_secs(90), "x1/x2 never read");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // Positive control: the same rule counts both while they are plain files.
    let before = w.library("ada");
    assert!(before.contains(link) && before.contains(gone), "both in ada's library first: {before:?}");
    // From now on the reader leaves the disk change unread: the index keeps both rows.
    hold_index_lag(&w.app.store.root);
    std::fs::remove_file(w.app.store.full(link)).unwrap();
    std::os::unix::fs::symlink("u1.jpg", w.app.store.full(link)).unwrap();
    std::fs::remove_file(w.app.store.full(gone)).unwrap();
    assert!(w.svc.row(link).is_some() && w.svc.row(gone).is_some(), "the index still has both");
    // The file watcher's report of both (its reader is held, so the test makes the report the
    // Photos service makes): the kept listing of ada/Pics is read again.
    w.app.store.forget_listing(link);
    w.app.store.forget_listing(gone);
    let acc = w.access("ada");
    assert!(acc.file_paths.values().any(|p| p == link) && acc.file_paths.values().any(|p| p == gone), "the file list still has both");
    let lib = w.library("ada");
    assert!(!lib.contains(link) && !lib.contains(gone), "a link or a deleted picture is not visible: {lib:?}");
    assert_eq!(lib.len(), before.len() - 2, "nothing else left the library");
    assert!(Visible::openable(&w.app, &acc, &w.ids[link]).is_none() && Visible::openable(&w.app, &acc, &w.ids[gone]).is_none(), "neither opens");
    let s = screens(&w, "ada").await;
    agree("ada", &lib, &s);
    let _ = std::fs::remove_dir_all(&w.root);
}

/// Every picture People may use for `who` (its kept view, `people::visible`), as paths.
fn people_set(w: &World, who: &str) -> BTreeSet<String> {
    super::people::visible(&w.app, &w.svc, &Some(w.user(who))).into_values().flatten().map(|s| s.1).collect()
}

/// Card 345 slice 3: People's pictures ARE the library (every picture here has a face), for the
/// owner, a viewer and someone with a folder on only for a share, and they stay the library
/// across a change on disk the file watcher has not reported yet (both keep the folder's listing)
/// and after it reports it (both drop the picture at once, People's remembered answer too).
#[tokio::test]
async fn people_is_the_library_before_and_after_a_change_on_disk() {
    let w = world("visible-s3-people").await;
    for who in WHO {
        let lib = w.library(who);
        assert!(!lib.is_empty(), "{who}: a library to compare");
        assert_eq!(people_set(&w, who), lib, "{who}: People's pictures are the library");
        assert_eq!(people_set(&w, who), lib, "{who}: and again, from People's remembered answer");
    }
    // No reader or scan changes anything from here on; ada's answers are remembered and kept.
    hold_index_lag(&w.app.store.root);
    let before = w.library("ada");
    assert_eq!(people_set(&w, "ada"), before);
    let (link, gone) = ("ada/Pics/u2.jpg", "ada/Pics/u3.jpg");
    std::fs::remove_file(w.app.store.full(link)).unwrap();
    std::os::unix::fs::symlink("u1.jpg", w.app.store.full(link)).unwrap();
    std::fs::remove_file(w.app.store.full(gone)).unwrap();
    // An unrelated change (a share anywhere): People works its answer out again.
    crate::listcache::changed();
    // Not reported yet: the library still lists both from the kept listing; People agrees.
    let lib = w.library("ada");
    assert_eq!(lib, before, "unreported: the kept listing still has both");
    assert_eq!(people_set(&w, "ada"), lib, "unreported: People is the library");
    // The watcher's report of both: they leave the library and People on the next request.
    w.app.store.forget_listing(link);
    w.app.store.forget_listing(gone);
    let lib = w.library("ada");
    assert!(!lib.contains(link) && !lib.contains(gone) && lib.len() == before.len() - 2, "reported: both gone, nothing else: {lib:?}");
    assert_eq!(people_set(&w, "ada"), lib, "reported: People is the library on the next request");
    let people = ok(&w.app, "/api/photos/people", "ada").await;
    assert_eq!(contents(&w.paths_in(&json!([people["groups"], people["people"]]))), contents(&lib), "the People screen too");
    let _ = std::fs::remove_dir_all(&w.root);
}

/// Card 345 S2 speed (photo folders sit on a network share): each folder's listing is kept, so a
/// second request reads no folder. Read again: a folder the file watcher reports (only that one),
/// one whose snapshot gained a name since (an upload: only that folder), all after a full rescan
/// or once 10 minutes passed; a listing read while a report came in is not kept, and a
/// folder that can't be read shows none of its pictures and is not kept (data review #1200).
#[tokio::test]
async fn a_second_listing_reads_no_folder_until_a_change_is_reported() {
    let w = world("visible-s2-kept").await;
    super::testkit::settle_async(&w.svc).await;
    // LISTED counts this thread's listings only: background readers never move it.
    let listed = || crate::store::tests::LISTED.with(|n| n.get());
    let ada: BTreeSet<String> = five("ada/Pics").into_iter().collect();
    // The first listing after a change reads (positive control), then the cache serves.
    w.app.store.forget_listing("ada");
    let n0 = listed();
    let first = w.library("ada");
    // ada owns the server: her library holds bob's and cara's pictures too (as at :254, which
    // checks hers by containment only); ada/Pics is the folder this test follows.
    assert!(ada.is_subset(&first), "ada's library holds ada/Pics: {first:?}");
    let n = listed();
    assert!(n > n0, "the first listing reads ada/Pics");
    assert_eq!(w.library("ada"), first, "the same library");
    assert_eq!(listed(), n, "a second listing reads no folder");
    // The watcher's report, through the Photos service (`settle`): its folder only is read again.
    w.svc.dirty.lock().unwrap().insert(w.app.store.full("ada/Pics/u2.jpg"));
    w.svc.settle();
    assert_eq!(w.library("ada"), first);
    assert_eq!(listed(), n + 1, "a watcher report: only ada/Pics is read again");
    // No reader or scan changes anything from here on.
    hold_index_lag(&w.app.store.root);
    // A report that comes in WHILE a folder is read: that listing is used once, not kept.
    w.app.store.forget_listing("ada/Pics");
    crate::store::tests::REPORT_DURING_LISTING.with(|r| *r.borrow_mut() = Some("ada/Pics/u3.jpg".into()));
    let n = listed();
    assert_eq!(w.library("ada"), first);
    assert_eq!(w.library("ada"), first);
    assert_eq!(listed(), n + 2, "a listing read across a report is read again next time");
    // An upload in ada/Pics (a new id there): ada/Pics is read again, no other folder.
    std::fs::write(w.app.store.full("ada/Pics/new.jpg"), jpeg(&halves(98, 30))).unwrap();
    let _ = w.app.store.synced_index().unwrap();
    let n = listed();
    let grown = w.library("ada");
    assert!(grown.contains("ada/Pics/new.jpg"), "the upload is visible at once: {grown:?}");
    assert_eq!(listed(), n + 1, "an upload in ada/Pics re-reads ada/Pics only, never bob/Pics");
    assert_eq!(w.library("ada"), grown);
    assert_eq!(listed(), n + 1, "then nothing again");
    // Max age: a kept listing is read again after 10 minutes (a wrong "missing" heals itself).
    crate::store::tests::LISTING_SKEW_SECS.with(|s| s.set(9 * 60));
    assert_eq!(w.library("ada"), grown);
    assert_eq!(listed(), n + 1, "9 minutes: still kept");
    crate::store::tests::LISTING_SKEW_SECS.with(|s| s.set(11 * 60));
    assert_eq!(w.library("ada"), grown);
    let m = listed();
    assert!(m > n + 1, "11 minutes: read again");
    crate::store::tests::LISTING_SKEW_SECS.with(|s| s.set(0));
    // A full rescan drops every kept listing.
    let _ = w.library("ada");
    let m = listed();
    w.svc.full_scan();
    assert_eq!(w.library("ada"), grown);
    assert!(listed() > m, "after a full rescan the folders are read again");
    // A folder that can't be read: none of its pictures, and the failure is not kept.
    w.app.store.forget_listing("ada/Pics");
    crate::store::tests::READ_DIR_FAILS.with(|f| f.borrow_mut().push("ada/Pics".into()));
    let failed = w.library("ada");
    crate::store::tests::READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
    let others: BTreeSet<String> = grown.iter().filter(|p| !p.starts_with("ada/Pics/")).cloned().collect();
    assert_eq!(failed, others, "unreadable: nothing of ada/Pics is visible, every other folder still is");
    assert_eq!(w.library("ada"), grown, "read again next time, all back");
    let _ = std::fs::remove_dir_all(&w.root);
}

/// Duplicates for `who` as paths, asked until it equals `want` (the exact-copy groups are read
/// after the pictures) or 30 s pass; the last answer is returned either way.
async fn dups_until(w: &World, who: &str, want: &BTreeSet<String>) -> BTreeSet<String> {
    let t = Instant::now();
    loop {
        let got = w.paths_in(&ok(&w.app, "/api/photos/duplicates", who).await["groups"]);
        if &got == want || t.elapsed() > Duration::from_secs(30) {
            return got;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Card 345 slice 4: Duplicates and Look-alikes follow the library across a change on disk the
/// watcher has not reported yet (both keep the folder's listing) and after it reports it (the
/// copy leaves Duplicates at once, so it can never be proposed as "goes"), and every People,
/// Duplicates and Look-alikes request of one account keeps ONE remembered answer (vis_cache.rs).
#[tokio::test]
async fn duplicates_and_lookalikes_follow_the_library_after_a_watcher_report_with_one_answer_per_account() {
    let w = world("visible-s4-dups").await;
    let under = w.app.store.root.display().to_string();
    let lib = w.library("ada");
    let want = pairs(&lib);
    assert!(want.contains("ada/Pics/d2.jpg"), "positive control: ada's pair is listed: {want:?}");
    assert_eq!(dups_until(&w, "ada", &want).await, want, "ada: Duplicates is the library");
    // No reader or scan changes anything from here on: the index keeps the row.
    hold_index_lag(&w.app.store.root);
    let link = "ada/Pics/d2.jpg";
    std::fs::remove_file(w.app.store.full(link)).unwrap();
    std::os::unix::fs::symlink("d1.jpg", w.app.store.full(link)).unwrap();
    crate::listcache::changed();
    assert_eq!(w.library("ada"), lib, "unreported: the kept listing still has it");
    assert_eq!(dups_until(&w, "ada", &want).await, want, "unreported: Duplicates is the library");
    // The watcher's report: the link leaves the library, and the pair (one copy left) Duplicates.
    w.app.store.forget_listing(link);
    let lib = w.library("ada");
    assert!(!lib.contains(link) && lib.contains("ada/Pics/d1.jpg"), "reported: the link left the library only: {lib:?}");
    let want: BTreeSet<String> = pairs(&lib).into_iter().filter(|p| !p.starts_with("ada/Pics/")).collect();
    // ONE request, never `dups_until`: the report moved only the listing epoch (no visibility
    // count), and the kept answer's 30 s TTL (vis_cache.rs) equals the polling limit, so polling
    // would wait out a stale answer and hide a key that ignores the epoch. The index is held and
    // the groups were read above, so the next request is exact.
    let got = w.paths_in(&ok(&w.app, "/api/photos/duplicates", "ada").await["groups"]);
    assert_eq!(got, want, "reported: the pair left Duplicates on the very next request");
    // More reports, each screen asked after each: one remembered answer for ada, never one each.
    for _ in 0..4 {
        w.app.store.forget_listing("ada");
        let _ = ok(&w.app, "/api/photos/people", "ada").await;
        assert_eq!(dups_until(&w, "ada", &want).await, want);
        // Look-alikes asks the same remembered answer (its page filter, lookalike_cache.rs).
        let _ = ok(&w.app, "/api/photos/lookalikes", "ada").await;
    }
    assert_eq!(super::vis_cache::entries_under(&under), 1, "one remembered answer for the one account that asked");
    let _ = std::fs::remove_dir_all(&w.root);
}

/// Card 345 S4: a kept Look-alikes answer (nothing indexed changed, so it is not worked out
/// again) loses, on the next page, a stack holding a picture that left the library: here a copy
/// that became a link, once the watcher reports it. Never shown, so never proposed as "goes".
#[tokio::test]
async fn a_kept_lookalikes_answer_drops_a_stack_whose_picture_left_the_library() {
    let (app, _) = super::lookalike_cache_tests::two("visible-s4-kept-looks").await;
    let me = super::lookalike_keep::owner(&app.store.root, "ben");
    let first = ok(&app, "/api/photos/lookalikes", "ben").await;
    // Positive control: Ben's pair is a stack.
    assert_eq!(super::lookalike_cache_tests::names(&first, false), ["a.jpg", "b.jpg"], "{first}");
    hold_index_lag(&app.store.root);
    let link = "ben/T/b.jpg";
    std::fs::remove_file(app.store.full(link)).unwrap();
    std::os::unix::fs::symlink("a.jpg", app.store.full(link)).unwrap();
    // Unreported: the kept listing still has b.jpg, so the stack stays.
    let j = ok(&app, "/api/photos/lookalikes", "ben").await;
    assert_eq!(super::lookalike_cache_tests::names(&j, false), ["a.jpg", "b.jpg"], "unreported: {j}");
    let n = super::lookalike_cache::computes(&me);
    // The watcher's report: the kept answer is served (not worked out again) without the stack.
    app.store.forget_listing(link);
    let j = ok(&app, "/api/photos/lookalikes", "ben").await;
    assert_eq!(super::lookalike_cache::computes(&me), n, "served from the kept answer (the page filter is what is tested)");
    assert!(super::lookalike_cache_tests::names(&j, true).is_empty(), "reported: the stack with the link is gone: {j}");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// All photos, Moments, Places and People for `who`, as paths, read through their routes.
async fn library_screens(w: &World, who: &str) -> Vec<(&'static str, BTreeSet<String>)> {
    let app = &w.app;
    let mut moments = BTreeSet::new();
    for ev in ok(app, "/api/photos/events", who).await["events"].as_array().cloned().unwrap_or_default() {
        let id = ev["id"].as_str().expect("a moment id").to_string();
        moments.extend(w.paths_in(&ok(app, &format!("/api/photos/events?event={}", id.replace(' ', "%20")), who).await["photos"]));
    }
    let people = ok(app, "/api/photos/people", who).await;
    vec![
        ("All photos", w.paths_in(&ok(app, "/api/photos?all=1", who).await["photos"])),
        ("Moments", moments),
        ("Places", w.paths_in(&ok(app, "/api/photos/places?all=1", who).await["photos"])),
        ("People", w.paths_in(&json!([people["groups"], people["people"]]))),
    ]
}

/// Divergence 2, closed by slice 2b (James 18 Dec): a picture shared with me BY NAME (the file
/// itself, or its folder) shows only in Shared with me, never in my library screens, for the
/// owner, a viewer with a folder and a file shared by name, someone with a share-only folder and
/// someone whose only pictures are one file shared by name. It still opens.
#[tokio::test]
async fn a_picture_shared_by_name_shows_only_in_shared_with_me() {
    let w = world("visible-s2b").await;
    // dan: no Photos folder of his own; cara shares the one picture with him too.
    auth::add(&w.app.store, "dan", "Dan", "danpassword").unwrap();
    let one = w.ids[SHARED_ONE].clone();
    // The #1223 data review: the server's owner too, for one file AND for a folder shared with
    // her by name (bob's Pics), on Duplicates and Look-alikes as everywhere.
    let body = json!({"people": {"bob": "view", "dan": "view", "ada": "view"}}).to_string();
    let r = send(&w.app, "POST", &format!("/api/files/{one}/sharing"), Some("cara"), &[], &body).await;
    assert_eq!(r.status, 200, "share one picture with bob, dan and ada: {}", r.json);
    let r = send(&w.app, "POST", "/api/folders/sharing?path=bob%2FPics", Some("bob"), &[], &json!({"people": {"ada": "view"}}).to_string()).await;
    assert!(r.status < 300, "bob shares his Pics with ada: {} {}", r.status, r.json);
    for who in ["ada", "bob", "cara", "dan"] {
        let acc = w.access(who);
        let me_space = |p: &str| crate::store::space_of(p) == who;
        let named: BTreeSet<String> = acc
            .file_paths
            .iter()
            .filter(|(id, p)| !me_space(p) && (acc.shared_with_me_by_name(p) || acc.given_file_role(id) > crate::sharing::Role::None))
            .map(|(_, p)| p.clone())
            .collect();
        // Positive controls: the shares are really there for those they name.
        match who {
            "bob" => assert!(named.contains(SHARED_ONE) && five("ada/Pics").iter().all(|p| named.contains(p)), "bob: {named:?}"),
            "dan" => assert_eq!(named, set(&[SHARED_ONE]), "dan: the one picture"),
            "ada" => assert!(named.contains(SHARED_ONE) && five("bob/Pics").iter().all(|p| named.contains(p)), "ada: {named:?}"),
            "cara" => assert!(five("ada/ForCara").iter().all(|p| named.contains(p)), "cara: {named:?}"),
            _ => {}
        }
        let lib = w.library(who);
        assert!(lib.is_disjoint(&named), "{who}: the library holds a picture shared by name: {:?}", lib.intersection(&named).collect::<Vec<_>>());
        // Positive control of the reads: everyone but dan has their own pictures on each screen.
        assert_eq!(lib.is_empty(), who == "dan", "{who}: library {lib:?}");
        for (screen, got) in library_screens(&w, who).await {
            let want = if screen == "People" { contents(&lib) } else { lib.clone() };
            let got = if screen == "People" { contents(&got) } else { got };
            assert_eq!(got, want, "{who}: {screen} is the library");
            assert!(got.is_disjoint(&named), "{who}: {screen} shows a picture shared by name");
        }
        // Slice 4: Duplicates and Look-alikes too (bob: ada's shared folder holds an exact pair).
        let dups = dups_until(&w, who, &pairs(&lib)).await;
        assert_eq!(dups, pairs(&lib), "{who}: Duplicates is the library");
        assert!(dups.is_disjoint(&named), "{who}: Duplicates shows a picture shared by name");
        // dan has no Photos folder: one answer, never "enabled".
        let l = if who == "dan" { ok(&w.app, "/api/photos/lookalikes", who).await } else { looks_ready(&w.app, who).await };
        let looks = w.paths_in(&l["groups"]);
        assert!(looks.is_subset(&lib) && looks.is_disjoint(&named), "{who}: Look-alikes outside the library: {looks:?}");
        if who != "dan" {
            let n = l["checking"]["total"].as_u64().unwrap_or_else(|| panic!("{who}: no checking total: {l}"));
            assert_eq!(n, contents(&lib).len() as u64, "{who}: Look-alikes checks the library only");
        }
    }
    for who in ["bob", "dan"] {
        // Shared with me still lists it, and it still opens (Info and the file itself).
        let shared = w.paths_in(&ok(&w.app, "/api/photos/shared", who).await["photos"]);
        assert!(shared.contains(SHARED_ONE), "{who}: Shared with me lists it: {shared:?}");
        assert!(Visible::openable(&w.app, &w.access(who), &one).is_some(), "{who}: it is openable");
        let _ = ok(&w.app, &format!("/api/photos/info/{one}"), who).await;
        let g = get(&w.app, &format!("/api/files/{one}"), Some(who), &[]).await;
        assert_eq!(g.status, 200, "{who}: the picture opens");
    }
    let _ = std::fs::remove_dir_all(&w.root);
}

#[tokio::test]
async fn openable_is_wider_than_library_only_by_shared_by_name_and_albums() {
    let w = world("visible-s1-open").await;
    let share_only = w.svc.share_only();
    let shows = w.svc.shows();
    for who in WHO {
        let acc = w.access(who);
        let lib = w.library(who);
        let open: BTreeSet<String> = acc.file_paths.keys().filter_map(|id| Visible::openable(&w.app, &acc, id)).map(|s| s.1).collect();
        assert!(lib.is_subset(&open), "{who}: every library picture opens: {lib:?} vs {open:?}");
        let extra: BTreeSet<String> = open.difference(&lib).cloned().collect();
        for p in &extra {
            // Shared by name: its folder, or the file itself (slice 2b).
            let file_named = w.ids.get(p).is_some_and(|id| acc.given_file_role(id) > crate::sharing::Role::None);
            assert!(
                // Card 548 (James, 24 Dec: "Just show my photos."): the server's owner opens every
                // account's pictures, and her library holds her own.
                acc.shared_with_me_by_name(p)
                    || file_named
                    || share_only(p)
                    || !shows(p)
                    || acc.in_drive(p)
                    || (who == "ada" && !p.starts_with("ada/")),
                "{who}: {p} opens but is neither shared by name, share-only, outside what Photos shows, in a drive nor another account's"
            );
        }
        // Positive controls: the difference is really there for each role (slice 2 adds the
        // drive picture and cara/Lost, which may or may not open: only their reason is checked).
        let extra: BTreeSet<String> = extra.into_iter().filter(|p| !p.starts_with('+') && p != LOST).collect();
        let want: BTreeSet<String> = match who {
            // Slice 2b: the file cara shared with bob by name opens but is not his library.
            "bob" => five("ada/Pics").into_iter().chain([SHARED_ONE.to_string()]).collect(),
            "cara" => five("ada/ForCara").into_iter().collect(),
            // The owner: her folder on only for cara's share, and her picture Photos is off for.
            // Card 548: and what is bob's and cara's.
            _ => ["ada/ForCara", "bob/Pics", "cara/Pics"].iter().flat_map(|f| five(f)).chain([OFF.to_string()]).collect(),
        };
        assert_eq!(extra, want, "{who}: openable minus library");
    }
    // Albums open what is openable: bob's album holds ada's picture shared with him by name, and
    // opens it, while his All photos leaves it out.
    let shared = w.ids["ada/Pics/u1.jpg"].clone();
    let g = send(&w.app, "POST", "/api/photos/albums", Some("bob"), &[], &json!({"name": "Trip"}).to_string()).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let url = format!("/api/photos/albums/{}", g.json["id"].as_str().unwrap());
    let g = send(&w.app, "POST", &format!("{url}/add"), Some("bob"), &[], &json!({"files": [shared]}).to_string()).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(w.paths_in(&ok(&w.app, &url, "bob").await["photos"]), set(&["ada/Pics/u1.jpg"]), "the album opens it");
    assert!(!w.paths_in(&ok(&w.app, "/api/photos?all=1", "bob").await["photos"]).contains("ada/Pics/u1.jpg"), "All photos leaves it out");
    let _ = std::fs::remove_dir_all(&w.root);
}

#[path = "own_library_tests.rs"]
mod own_library;
