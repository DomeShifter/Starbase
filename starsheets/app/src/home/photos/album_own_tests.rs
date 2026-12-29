//! Bob's own album "Trip" with four pictures: two of his, one Sam added that he sees only through the album
//! (`guest`), and one of Sam's he may open but not change (`look`). The answers have the real server's shape
//! (server/src/photos/album_owner_tests.rs asks for the same ones).

use std::rc::Rc;

use serde_json::{Value, json};

use super::super::Home;
use super::super::driver::{Driver, FakeServer, Reply, Req};
use super::Act;
use super::albums::Tab;
use crate::store::Method;

const ONLY_ALBUM: &str = "These come from a shared album: you can only look at them";
const TILES: [&str; 4] = ["own1", "guest", "look", "own2"];

fn pic(id: &str, more: Value) -> Value {
    let mut p = json!({"id": id, "name": format!("{id}.jpg"), "folder": "bob", "size": 900, "modified": 1_700_000_000, "state": "ready",
        "media": "image/jpeg", "v": format!("{id}-0011"), "width": 60, "height": 40, "starred": false});
    p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    p
}

fn page() -> Value {
    json!({"id": "a1", "name": "Trip", "role": "owner", "waiting": 0, "note": null, "photos": [
        pic("own1", json!({})),
        pic("guest", json!({"album": "bob/a1", "folder": ""})),
        pic("look", json!({"role": "view", "folder": "sam/Work"})),
        pic("own2", json!({})),
    ]})
}

/// What All photos lists from now on.
fn library(s: &FakeServer, stamp: &str, pics: Vec<Value>) {
    let n = pics.len();
    let months = json!({"enabled": true, "months": [{"m": "2023-11", "n": n}], "waiting": 0, "gen": stamp});
    let all = json!({"enabled": true, "role": "owner", "photos": pics, "waiting": 0, "folders": {"bob": n},
        "favourites": 0, "total": n, "gen": stamp, "shared_folders": {}, "drive_folders": {}});
    s.on_fn(Method::Get, "api/photos", move |r| Reply::Json(200, if r.url.contains("months=1") { months.clone() } else { all.clone() }));
}

/// The Albums page is open; Sam's picture is the album's cover.
fn albums() -> (Rc<FakeServer>, Driver) {
    let s = FakeServer::new();
    s.on(
        Method::Get,
        "api/files",
        json!({"files": [], "folders": ["bob"], "folder_info": {}, "admin": false, "space": "bob",
        "shared": {"roles": {}, "folders": [], "files": []}, "people": [], "moving": {}, "extra_folders": []}),
    );
    library(&s, "1.1.1", vec![pic("own1", json!({}))]);
    s.on(
        Method::Get,
        "api/photos/albums",
        json!({"albums": [{"id": "a1", "name": "Trip", "count": 4, "files": TILES, "at": "bob/a1",
        "cover": {"id": "guest", "v": "guest-0011"}, "cover_album": "bob/a1"}], "shared_by_me": [], "shared": []}),
    );
    s.on(Method::Get, "api/photos/albums/bob/a1", page());
    s.on_fn(Method::Get, "api/photos/thumb/*", |_| Reply::Hold);
    let mut d = Driver::photos(&s);
    d.home_mut().photos.go(Tab::Albums);
    d.frames(6);
    (s, d)
}

fn trip() -> (Rc<FakeServer>, Driver) {
    let (s, mut d) = albums();
    hit(&mut d, "album-card:Trip");
    d.frames(4);
    assert_eq!(d.home().photos.pics.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), TILES);
    (s, d)
}

fn has(d: &Driver, target: &str) -> bool {
    crate::house::targets(&d.h.ctx).get(target).is_some()
}

fn hit(d: &mut Driver, target: &str) {
    let c = crate::house::targets(&d.h.ctx).get(target).unwrap_or_else(|| panic!("no {target}")).clone();
    d.click_at(egui::pos2(c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32));
    d.frames(4);
}

fn act(d: &mut Driver, act: Act, ids: &[&str]) {
    let ctx = d.h.ctx.clone();
    let Home { photos, store, .. } = d.home_mut();
    photos.act(&ctx, store, act, ids.iter().map(|i| i.to_string()).collect(), None);
    d.frames(3);
}

fn tick(d: &mut Driver, ids: &[&str]) {
    d.home_mut().photos.alb.selected = ids.iter().map(|i| i.to_string()).collect();
    d.frames(3);
}

/// What was sent that changes or fetches something, as path and body.
fn sent(s: &FakeServer) -> Vec<String> {
    s.writes().iter().map(|r| format!("{} {}", r.path(), String::from_utf8_lossy(r.body.as_deref().unwrap_or_default()))).collect()
}

fn note(d: &Driver) -> String {
    d.home().photos.pick.note.clone().map_or(String::new(), |n| n.text)
}

/// The albums picture `id` was asked with, one per thumbnail request ("" is without).
fn asked_with(s: &FakeServer, id: &str) -> Vec<String> {
    let all = s.sent(Method::Get, "api/photos/thumb/*");
    all.iter().filter(|r| r.url.contains(id)).map(|r| r.query("album").unwrap_or_default().replace("%2F", "/")).collect()
}

#[test]
fn kittest_my_album_asks_with_the_album_for_what_only_it_shows_me() {
    let (s, mut d) = albums();
    let cover = asked_with(&s, "guest");
    assert!(!cover.is_empty() && cover.iter().all(|a| a == "bob/a1"), "the cover: {cover:?}");
    hit(&mut d, "album-card:Trip");
    d.frames(4);
    assert_eq!(s.sent(Method::Get, "api/photos/albums/bob/a1").len(), 1, "read where everything in it is listed");
    assert!(s.sent(Method::Get, "api/photos/albums/a1").is_empty());
    assert!(asked_with(&s, "guest").iter().all(|a| a == "bob/a1"));
    for id in ["own1", "look"] {
        let asked = asked_with(&s, id);
        assert!(!asked.is_empty() && asked.iter().all(String::is_empty), "{id}: {asked:?}");
    }
    let pass = |d: &Driver| d.home().photos.album_pass("guest", '?');
    assert!(pass(&d).starts_with("?album=bob"), "{}", pass(&d));
    // Its folder is shared with me later: All photos lists it, and asks for it without the album.
    library(&s, "2.1.1", vec![pic("own1", json!({})), pic("guest", json!({"folder": "sam/Now shared"}))]);
    d.home_mut().photos.go(Tab::Photos);
    d.frames(6);
    assert!(d.home().photos.pics.iter().any(|p| p.id == "guest"), "control");
    assert_eq!(pass(&d), "");
}

/// Read again after a change, and from a note that knows only the album's id.
#[test]
fn kittest_my_album_is_read_again_at_the_same_place() {
    let (s, mut d) = trip();
    let reads = || s.sent(Method::Get, "api/photos/albums/bob/a1").len();
    let before = reads();
    let ctx = d.h.ctx.clone();
    let open = |d: &mut Driver| {
        let Home { photos, store, .. } = d.home_mut();
        photos.open_card(&ctx, store, super::albums::Card { id: "a1".into(), name: "Trip".into(), ..Default::default() });
        d.frames(4);
    };
    open(&mut d);
    assert_eq!(reads(), before + 1);
    let Home { photos, store, .. } = d.home_mut();
    let inbox = photos.library_inbox.clone();
    photos.alb.changed(&ctx, store, &inbox);
    d.frames(4);
    assert_eq!((reads(), d.home().photos.pics.len()), (before + 2, 4));
    assert!(s.sent(Method::Get, "api/photos/albums/a1").is_empty());
}

#[test]
fn kittest_my_album_a_picture_only_it_shows_me_is_there_to_look_at() {
    let (s, mut d) = trip();
    let offered = |d: &Driver| -> Vec<Act> {
        let all = [
            Act::Open,
            Act::Info,
            Act::Remove,
            Act::AddTo,
            Act::Favourite,
            Act::Download,
            Act::Copy,
            Act::Share,
            Act::RotateLeft,
            Act::RotateRight,
            Act::Delete,
        ];
        all.into_iter().filter(|a| d.home().photos.offers(*a)).collect()
    };
    tick(&mut d, &["guest"]);
    assert_eq!(offered(&d), [Act::Open, Act::Info, Act::Remove]);
    d.expect_text("1 selected \u{b7} only to look at");
    for gone in ["add-to-album", "favourite", "download", "move-to-bin"] {
        assert!(!has(&d, &format!("photos:sel:{gone}")), "{gone}");
    }
    // Asked anyway (a key): it is said, and nothing goes out.
    for a in [Act::AddTo, Act::Favourite, Act::Download, Act::Copy, Act::Share, Act::RotateLeft, Act::Delete] {
        d.home_mut().photos.pick.note = None;
        act(&mut d, a, &["guest"]);
        assert_eq!(note(&d), ONLY_ALBUM, "{a:?}");
    }
    tick(&mut d, &["guest"]);
    d.key(egui::Key::Delete);
    d.frames(3);
    assert_eq!((sent(&s), d.home().photos.pics.len()), (Vec::new(), 4));
    // One I may view: everything but turning it and the Bin.
    tick(&mut d, &["look"]);
    let some = offered(&d);
    assert!(some.contains(&Act::Download) && some.contains(&Act::Favourite) && some.contains(&Act::Remove), "{some:?}");
    assert!(![Act::Delete, Act::RotateLeft, Act::RotateRight].iter().any(|a| some.contains(a)), "{some:?}");
    act(&mut d, Act::Delete, &["look"]);
    assert_eq!((note(&d).as_str(), sent(&s).len()), ("You can only look at these", 0));
    // Taking it out of my album is always mine to do.
    act(&mut d, Act::Remove, &["guest"]);
    assert_eq!(sent(&s), [r#"api/photos/albums/a1/remove {"files":["guest"]}"#]);
}

#[test]
fn kittest_my_album_a_mixed_choice_does_the_rest_and_says_so() {
    let (s, mut d) = trip();
    tick(&mut d, &TILES);
    d.expect_text("4 selected \u{b7} 1 only to look at");
    assert!(has(&d, "photos:sel:download") && has(&d, "photos:sel:move-to-bin"));
    act(&mut d, Act::Download, &TILES);
    assert_eq!(sent(&s), ["api/zip files=own1%2Clook%2Cown2&folders=&check=1"]);
    assert_eq!(note(&d), "Downloading 3 pictures. 1 left out: from a shared album, only to look at");
    act(&mut d, Act::Copy, &TILES);
    assert_eq!(note(&d), "Copied 3 pictures. 1 left out: from a shared album, only to look at");
    act(&mut d, Act::RotateRight, &TILES);
    let turned: Vec<String> = s.sent(Method::Post, "api/photos/rotate/*").iter().map(|r| r.path().to_string()).collect();
    assert_eq!(turned, ["api/photos/rotate/own1", "api/photos/rotate/own2"]);
    s.on(Method::Delete, "api/files/*", json!({"bin": "b1", "original": "bob/one.jpg"}));
    tick(&mut d, &TILES);
    d.key(egui::Key::Delete);
    d.frames(3);
    assert_eq!(d.home().photos.pics.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["guest", "look"]);
    let binned = sent(&s).split_off(3).join(" ");
    let said = d.home().undo.note.as_ref().map(|n| n.text.clone());
    assert_eq!(said.as_deref(), Some("2 pictures moved to the Bin. 2 left out: only to look at"));
    assert!(binned.contains("own1") && binned.contains("own2") && !binned.contains("guest") && !binned.contains("look"), "{binned}");
}

/// Each action's own number: a star leaves out one, the Bin above two.
#[test]
fn kittest_my_album_a_star_on_a_mixed_choice_says_what_it_left_out() {
    let (_s, mut d) = trip();
    act(&mut d, Act::Favourite, &TILES);
    assert_eq!(note(&d), "3 pictures added to Starred. 1 left out: from a shared album, only to look at");
}

/// The album's own ⋮ › Download all.
#[test]
fn kittest_my_album_download_all_leaves_them_out() {
    let (s, mut d) = trip();
    let ctx = d.h.ctx.clone();
    let Home { photos, store, .. } = d.home_mut();
    photos.download_album(&ctx, store);
    d.frames(3);
    assert_eq!(sent(&s), ["api/zip files=own1%2Clook%2Cown2&folders=&check=1"]);
    assert_eq!(note(&d), "Downloading 3 pictures. 1 left out: from a shared album, only to look at");
}

/// The star on a square: mine gets one.
#[test]
fn kittest_my_album_a_star_on_a_picture_of_mine() {
    let (s, mut d) = trip();
    hit(&mut d, "photos:tile-star:0");
    assert_eq!(sent(&s), [r#"api/files/own1/star {"on":true}"#]);
    assert!(d.home().photos.viewer.is_none());
}

/// A click at the same place on Sam's opens the picture, as anywhere on the square.
#[test]
fn kittest_my_album_no_star_on_a_picture_only_it_shows_me() {
    let (s, mut d) = trip();
    hit(&mut d, "photos:tile-star:1");
    assert_eq!(sent(&s), Vec::<String>::new());
    assert!(d.home().photos.viewer.is_some());
}

/// The open picture: its bar, its menu, and the keys behind both. `rows`: which of `MORE`
/// are offered. (One picture for each test: a second page in the same one starts without its fonts.)
fn open_picture(id: &str, may: bool, rows: &[&str]) {
    let (s, mut d) = trip();
    act(&mut d, Act::Open, &[id]);
    assert_eq!((has(&d, "viewer:edit"), has(&d, "viewer:bin")), (may, may), "{id}");
    hit(&mut d, "viewer:more");
    let shown: Vec<&str> = MORE.into_iter().filter(|m| has(&d, &format!("viewer:more:{m}"))).collect();
    assert_eq!(shown, rows, "{id}");
    hit(&mut d, "viewer:more");
    d.key(egui::Key::E);
    d.frames(3);
    assert_eq!(d.home().photos.editor.is_some(), may, "{id}: the E key");
    if !may {
        for key in [egui::Key::R, egui::Key::Delete] {
            d.key(key);
            d.frames(3);
        }
        assert_eq!((sent(&s), d.home().photos.pics.len()), (Vec::new(), 4), "{id}");
    }
}

/// The album's page with one more picture, `p`, first on it.
fn trip_with(p: Value) -> (Rc<FakeServer>, Driver) {
    let (s, mut d) = albums();
    let mut v = page();
    v["photos"].as_array_mut().unwrap().insert(0, p);
    s.on(Method::Get, "api/photos/albums/bob/a1", v);
    hit(&mut d, "album-card:Trip");
    d.frames(4);
    assert_eq!(d.home().photos.pics.len(), 5);
    (s, d)
}

/// One I may open that is outside the folders my Photos show: asked at the album, and mine in every other way.
#[test]
fn kittest_my_album_a_picture_outside_my_photos_folders_is_whole() {
    let (s, mut d) = trip_with(pic("far", json!({"ask": "bob/a1", "folder": "bob/Elsewhere"})));
    let asked = asked_with(&s, "far");
    assert!(!asked.is_empty() && asked.iter().all(|a| a == "bob/a1"), "{asked:?}");
    tick(&mut d, &["far"]);
    d.expect_text("1 selected");
    for a in [Act::AddTo, Act::Favourite, Act::Download, Act::Copy, Act::Share, Act::RotateLeft, Act::Delete, Act::Remove] {
        assert!(d.home().photos.offers(a), "{a:?}");
    }
    // Zoomed right in: the file itself, not a smaller copy.
    let ctx = d.h.ctx.clone();
    let Home { photos, store, .. } = d.home_mut();
    photos.want_id(&ctx, store, "far", Some("far-0011"), super::ORIGINAL);
    d.frames(2);
    assert_eq!(s.sent(Method::Get, "api/files/far/raw").len(), 1);
    act(&mut d, Act::Open, &["far"]);
    d.home_mut().photos.viewer.as_mut().expect("open").info = true;
    d.frames(3);
    assert!(has(&d, "viewer:edit") && has(&d, "viewer:bin"));
    let info: Vec<_> = s.sent(Method::Get, "api/photos/info/*").iter().map(|r| r.path().to_string()).collect();
    assert_eq!(info, ["api/photos/info/far"]);
    d.expect_text("Faces are shown only for the folders in your Photos.");
}

/// A film only the album shows me: its card says so, and offers nothing that would fail.
#[test]
fn kittest_my_album_a_video_only_it_shows_me_says_why_it_does_not_play() {
    let (_s, mut d) = trip_with(pic("film", json!({"media": "video/mp4", "album": "bob/a1", "folder": "", "duration": 9.0})));
    act(&mut d, Act::Open, &["film"]);
    d.expect_text("This video is from a shared album. Only the person it belongs to can let you play it.");
    assert!(!has(&d, "cant_play_download"));
}

/// The film is open in the viewer, the browser can't play it and the server's own copy is at `state`. Not `mine`: in
/// somebody else's album.
fn cant_play(more: Value, mine: bool, state: super::super::video::Prep) -> Driver {
    let mut p = json!({"media": "video/mp4", "duration": 90.0});
    p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let (_s, mut d) = trip_with(pic("film", p));
    if !mine {
        d.home_mut().photos.alb.open.as_mut().unwrap().owner = "sam".into();
    }
    act(&mut d, Act::Open, &["film"]);
    let v = d.home_mut().photos.viewer.as_mut().unwrap();
    v.cant_play = Some("film".into());
    let mut prep = super::super::video::Preparer::new("film");
    prep.state = state;
    v.prep = Some(prep);
    d.frames(3);
    d
}

/// Too long to prepare: Download is offered to whoever may download it.
fn too_long(more: Value, download: bool) {
    let d = cant_play(more, download, super::super::video::Prep::TooBig);
    assert!(has(&d, "playable_too_big"));
    assert_eq!(has(&d, "cant_play_download"), download);
}

#[test]
fn kittest_my_album_a_video_too_long_to_prepare_can_be_downloaded() {
    too_long(json!({"role": "view"}), true);
}

#[test]
fn kittest_my_album_a_video_too_long_to_prepare_has_no_download_for_a_member() {
    too_long(json!({}), false);
}

#[test]
fn kittest_my_album_a_video_that_did_not_play_says_so_to_a_member() {
    let d = cant_play(json!({}), false, super::super::video::Prep::Failed);
    d.expect_text("This video is from a shared album, and it can't be played from there.");
    assert!(!has(&d, "cant_play_download"));
}

/// Share on a choice makes an album first: what it couldn't take is said beside the window.
#[test]
fn kittest_my_album_sharing_says_what_the_new_album_left_out() {
    let (_s, mut d) = trip();
    let ctx = d.h.ctx.clone();
    let Home { photos, store, .. } = d.home_mut();
    photos.share_new(&ctx, store, &json!({"id": "a9", "name": "New", "left": "1 picture wasn't added: it is gone."}));
    assert_eq!(note(&d), "1 picture wasn't added: it is gone.");
}

/// How many pictures a request names.
fn named(r: &Req) -> usize {
    let b: Value = r.body.as_deref().and_then(|b| serde_json::from_slice(b).ok()).unwrap_or_default();
    b["files"].as_array().map_or(0, Vec::len)
}

/// `n` pictures go to the album "Trip" through `send`; each request `i` is answered by `answer(i, pictures)`.
/// Returns how many pictures each request named, and where it went.
fn adding(n: usize, answer: impl Fn(usize, usize) -> Reply + 'static, send: impl Fn(&mut Driver, Vec<String>)) -> (Driver, Vec<(String, usize)>) {
    let (s, mut d) = albums();
    let answer = Rc::new(answer);
    let seen = Rc::new(std::cell::Cell::new(0));
    for path in ["api/photos/albums", "api/photos/albums/bob/a1/add", "api/photos/albums/a1/add"] {
        let (answer, seen) = (answer.clone(), seen.clone());
        s.on_fn(Method::Post, path, move |r| {
            seen.set(seen.get() + 1);
            answer(seen.get(), named(r))
        });
    }
    send(&mut d, (0..n).map(|i| format!("p{i}")).collect());
    d.frames(8);
    let went = s.writes().into_iter().filter(|r| r.path().contains("photos/albums")).map(|r| (r.path().to_string(), named(&r)));
    let went = went.collect();
    (d, went)
}

fn to_trip(d: &mut Driver, ids: Vec<String>) {
    let ctx = d.h.ctx.clone();
    let Home { photos, store, .. } = d.home_mut();
    let trip = photos.alb.albums[0].clone();
    photos.add_to(&ctx, store, &trip, ids);
}

fn went_in(n: usize) -> Value {
    json!({"id": "a1", "name": "Trip", "count": n, "added": n, "there": 0, "ids": ["p0"], "left": null, "left_by": {}, "note": null})
}

/// More than one request may name: it goes in pieces, and the answers are told as one.
#[test]
fn kittest_my_album_adding_more_than_one_request_holds_says_it_all() {
    let full = |n: usize| json!({"id": "a1", "name": "Trip", "count": 20_000, "added": 0, "there": 1, "ids": [], "left": "x", "left_by": {"full": n - 1}, "note": null});
    let (mut d, went) = adding(45_000, move |i, n| Reply::Json(200, if i == 1 { went_in(n) } else { full(n) }), to_trip);
    assert_eq!(went.iter().map(|w| w.1).collect::<Vec<_>>(), [20_000, 20_000, 5_000]);
    d.expect_text("20000 added to Trip, 2 were already there");
    d.expect_text("24998 pictures weren't added: an album holds at most 20,000 pictures, and this one is full.");
}

#[test]
fn kittest_my_album_adding_that_stops_halfway_says_what_did_not_go_in() {
    let (mut d, went) =
        adding(45_000, |i, n| if i == 1 { Reply::Json(200, went_in(n)) } else { Reply::Json(403, json!({"error": "Not now."})) }, to_trip);
    assert_eq!(went.len(), 2);
    d.expect_text("Added 20000 to Trip");
    d.expect_text("The last 25000 weren't added: Not now.");
}

#[test]
fn kittest_my_album_adding_without_an_answer_says_it_is_not_known() {
    let (mut d, _) = adding(20_001, |i, n| if i == 1 { Reply::Json(200, went_in(n)) } else { Reply::Fail("offline".into()) }, to_trip);
    d.expect_text("There was no answer about the last 1: some of them may be in the album.");
}

/// A new album is made by the first piece; the rest is added to that one.
#[test]
fn kittest_my_album_a_new_album_takes_the_rest_too() {
    let (mut d, went) = adding(
        20_001,
        |_, n| Reply::Json(200, went_in(n)),
        |d, ids| {
            let ctx = d.h.ctx.clone();
            let Home { photos, store, .. } = d.home_mut();
            photos.new_album(&ctx, store, "Trip", ids);
        },
    );
    assert_eq!(went, [("api/photos/albums".to_string(), 20_000), ("api/photos/albums/a1/add".to_string(), 1)]);
    d.expect_text("Added 20001 to Trip");
}

const MORE: [&str; 7] = ["rotate-left", "rotate-right", "add-to-album", "show-in-folder", "remove-from-album", "open-with", "slideshow"];

#[test]
fn kittest_my_album_an_open_picture_of_mine_offers_everything() {
    open_picture("own1", true, &MORE);
}

#[test]
fn kittest_my_album_an_open_picture_i_may_view_is_not_changed() {
    open_picture("look", false, &MORE[2..]);
}

#[test]
fn kittest_my_album_the_open_picture_offers_what_it_allows() {
    open_picture("guest", false, &["remove-from-album", "slideshow"]);
}
