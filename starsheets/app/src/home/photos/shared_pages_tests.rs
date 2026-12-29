//! Card 586: Photos' "Shared with me" and "Shared drives" with My files' top bar, for bob, who has one
//! picture of his own. The answers have the real server's shape (photos/shared_all_tests.rs asks for the
//! same ones). Every picture list of these pages is held until the test answers it.

use std::rc::Rc;

use serde_json::{Value, json};

use super::super::Home;
use super::super::driver::{Driver, FakeServer, Reply, Req};
use super::Act;
use super::albums::Tab;
use crate::store::Method;

const TOP: &str = "+0d5e8a41c2b7";
const WITH_ME: &str = "photos:tree:row:h:shared";
const DRIVES: &str = "photos:tree:row:h:drives";

fn pic(id: &str, more: Value) -> Value {
    let mut p = json!({"id": id, "name": format!("{id}.jpg"), "folder": "sam/Trip", "size": 900, "modified": 1_700_000_000, "state": "ready",
        "media": "image/jpeg", "v": "0011223344556677", "width": 60, "height": 40, "starred": false, "role": "view", "owner": "sam", "owner_name": "Sam"});
    p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    p
}

/// `GET api/photos?shared=…`: `a` may be downloaded, `inalbum` is seen through an album alone.
fn listing(ids: &[&str], incomplete: bool) -> Value {
    let photos: Vec<Value> = ids
        .iter()
        .map(|id| pic(id, if id.starts_with("inalbum") { json!({"album": "sam/a1", "album_name": "Party", "folder": ""}) } else { json!({}) }))
        .collect();
    json!({"shared": "with_me", "enabled": true, "can_enable": false, "can_disable": false, "photos": photos, "waiting": 0, "reading": false,
        "incomplete": incomplete, "repaired": null})
}

/// `GET api/photos/shared`: one folder and one album.
fn overview() -> Value {
    json!({"folders": [{"folder": "sam/Trip", "name": "Trip", "owner": "sam", "owner_name": "Sam", "role": "viewer", "count": 3, "cover": null}],
        "albums": [{"id": "a1", "name": "Party", "owner": "sam", "owner_name": "Sam", "count": 1, "role": "viewer"}], "photos": [], "next": null})
}

fn files(shared: &[&str]) -> Value {
    let mut folders = vec!["bob", TOP];
    folders.extend(shared);
    let roles: serde_json::Map<String, Value> = shared.iter().map(|f| (f.to_string(), json!("viewer"))).collect();
    json!({"files": [], "folders": folders, "folder_info": {}, "admin": false, "space": "bob",
        "shared": {"roles": roles, "folders": shared, "files": []}, "people": [], "moving": {}, "extra_folders": []})
}

fn is_page(r: &Req) -> bool {
    r.query("shared").is_some()
}

fn photos_with(drives: Value) -> (Rc<FakeServer>, Driver) {
    let s = FakeServer::new();
    s.on(Method::Get, "api/files", files(&["sam/Trip"]));
    s.on(Method::Get, "api/drives", json!({"drives": drives, "notices": []}));
    s.on_fn(Method::Get, "api/photos", |r| {
        if is_page(r) {
            return Reply::Hold;
        }
        let mut own = pic("own", json!({"folder": "bob", "owner": "bob", "role": "owner"}));
        own["starred"] = json!(true);
        Reply::Json(
            200,
            json!({"enabled": true, "role": "owner", "photos": [own], "waiting": 0, "folders": {"bob": 1}, "favourites": 1, "total": 1, "gen": "1.1.1",
                "shared_folders": {}, "drive_folders": {TOP: 2}}),
        )
    });
    s.on(Method::Get, "api/photos/shared", overview());
    s.on_fn(Method::Get, "api/photos/thumb/*", |_| Reply::Hold);
    let mut d = Driver::photos(&s);
    d.home_mut().photo_nav.tree_open = true;
    d.frames(6);
    (s, d)
}

fn photos() -> (Rc<FakeServer>, Driver) {
    photos_with(json!([{"id": &TOP[1..], "name": "Team", "role": "editor", "members": 3}]))
}

fn has(d: &Driver, target: &str) -> bool {
    crate::house::targets(&d.h.ctx).get(target).is_some()
}

fn hit(d: &mut Driver, target: &str) {
    let c = crate::house::targets(&d.h.ctx).get(target).unwrap_or_else(|| panic!("no {target}")).clone();
    d.click_at(egui::pos2(c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32));
    d.frames(4);
}

/// The addresses these pages asked, without the order asked for.
fn asked(s: &FakeServer) -> Vec<String> {
    let all = s.sent(Method::Get, "api/photos");
    all.iter().filter(|r| is_page(r)).map(|r| r.url.replace("&sort=taken", "").replace("&desc=1", "")).collect()
}

/// Answers the page's lists that wait (thumbnails go on waiting).
fn answer_with(s: &FakeServer, d: &mut Driver, reply: impl Fn(&Req) -> Reply) {
    let n = std::cell::Cell::new(0);
    s.answer_held("api/photos", |r| {
        if !is_page(r) {
            return Reply::Hold;
        }
        n.set(n.get() + 1);
        reply(r)
    });
    assert!(n.get() > 0, "a list was waiting");
    d.frames(4);
}

fn answer(s: &FakeServer, d: &mut Driver, v: Value) {
    answer_with(s, d, |_| Reply::Json(200, v.clone()));
}

fn shown(d: &Driver) -> Vec<String> {
    d.home().photos.pics.iter().map(|p| p.id.clone()).collect()
}

fn act(d: &mut Driver, act: Act, ids: &[&str]) {
    let ctx = d.h.ctx.clone();
    let Home { photos, store, .. } = d.home_mut();
    photos.act(&ctx, store, act, ids.iter().map(|i| i.to_string()).collect(), None);
    d.frames(3);
}

/// Shared with me, all pictures in one grid.
fn all_shared(ids: &[&str], incomplete: bool) -> (Rc<FakeServer>, Driver) {
    let (s, mut d) = photos();
    hit(&mut d, WITH_ME);
    answer(&s, &mut d, listing(&["single"], false));
    hit(&mut d, "photos:head:switch");
    answer(&s, &mut d, listing(ids, incomplete));
    (s, d)
}

#[test]
fn kittest_card586_shared_with_me_starts_with_the_overview_and_the_switch_shows_all() {
    let (s, mut d) = photos();
    assert_eq!(asked(&s), Vec::<String>::new(), "control");
    hit(&mut d, WITH_ME);
    assert_eq!(asked(&s), ["api/photos?shared=with_me&single=1"]);
    answer(&s, &mut d, listing(&["single"], false));
    for t in ["FOLDERS", "ALBUMS", "PHOTOS", "1 single photo"] {
        d.expect_text(t);
    }
    assert_eq!((&d.home().head_shown["title"], &d.home().head_shown["switch"]["on"]), (&json!("Shared with me"), &json!(false)));
    hit(&mut d, "photos:head:switch");
    assert_eq!(asked(&s).last().map(String::as_str), Some("api/photos?shared=with_me"));
    answer(&s, &mut d, listing(&["a", "b", "inalbum"], false));
    assert_eq!(shown(&d), ["a", "b", "inalbum"]);
    d.expect_no_text("FOLDERS");
    d.expect_text("3 pictures");
    for t in ["slideshow", "switch", "count"] {
        assert!(has(&d, &format!("photos:head:{t}")), "{t}");
    }
}

/// The choice belongs to the page: the other page and My files keep theirs, also after a reload.
#[test]
fn kittest_card586_each_page_remembers_its_own_switch() {
    let (s, mut d) = all_shared(&["a"], false);
    hit(&mut d, DRIVES);
    assert_eq!(d.home().head_shown["switch"]["on"], json!(false), "Shared drives has its own");
    assert_eq!(asked(&s).len(), 2, "its overview needs no pictures: {:?}", asked(&s));
    assert!(has(&d, "shared:folder:Team"));
    let store = d.home().store.clone();
    assert_eq!(store.setting("tree_scope_photos"), None, "My files' choice is not touched");
    hit(&mut d, WITH_ME);
    assert_eq!(asked(&s).last().map(String::as_str), Some("api/photos?shared=with_me"), "still on");
    d.home_mut().photos.shared = Default::default();
    d.frames(2);
    assert_eq!(d.home().head_shown["switch"]["on"], json!(true), "read from the settings");
}

#[test]
fn kittest_card586_shared_drives_shows_the_drives_and_then_their_pictures() {
    let (s, mut d) = photos();
    hit(&mut d, DRIVES);
    d.expect_text("DRIVES");
    d.expect_text("1 drive");
    assert!(has(&d, "shared:folder:Team"));
    hit(&mut d, "photos:head:switch");
    assert_eq!(asked(&s), ["api/photos?shared=drives"]);
    answer(&s, &mut d, listing(&["a", "b"], false));
    assert_eq!(shown(&d), ["a", "b"]);
    d.expect_text("2 pictures");
    hit(&mut d, "photos:head:switch");
    hit(&mut d, "shared:folder:Team");
    assert_eq!((d.home().photo_folder().as_deref(), d.home().photos.alb.tab), (Some(TOP), Tab::Photos), "a card opens its drive");
}

/// Not known yet is not "no drives", and no drives is said.
#[test]
fn kittest_card586_drives_not_known_yet_and_none_at_all() {
    let (_s, mut d) = photos_with(json!([]));
    d.home_mut().photos.go(Tab::Drives);
    d.home_mut().drv.drives = None;
    d.frames(1);
    d.expect_no_text("No shared drives yet");
    d.home_mut().drv.drives = Some(Vec::new());
    d.frames(3);
    d.expect_text("No shared drives yet");
}

/// Nothing listed here becomes mine: the library, Favourites and the numbers beside the rows stay.
#[test]
fn kittest_card586_shared_pictures_never_enter_my_library() {
    let (s, mut d) = photos();
    let mine = |d: &Driver| (d.home().photos.alb.fav.count, d.home().photos.counts.clone());
    // My own library, as its listing brings it.
    d.home_mut().photos.alb.take_library(Vec::new(), true);
    let before = mine(&d);
    assert!(before.1.is_some(), "control: my own numbers are here");
    d.home_mut().photos.shell.scope = super::shell::Scope::All;
    hit(&mut d, WITH_ME);
    hit(&mut d, "photos:head:switch");
    let mut v = listing(&["a", "b"], false);
    v["photos"][0]["starred"] = json!(true);
    v["folders"] = json!({"sam/Trip": 2});
    answer(&s, &mut d, v);
    assert_eq!((shown(&d).len(), mine(&d)), (2, before));
}

/// The bar offers Copy to my files and Download, and a shared album's pictures are left out of it and say so.
#[test]
fn kittest_card586_a_look_only_picture_is_never_downloaded() {
    let (s, mut d) = all_shared(&["a", "b", "inalbum", "inalbum2"], false);
    act(&mut d, Act::SelectAll, &[]);
    let sel = d.home().head_shown["selection"].clone();
    assert_eq!(
        sel,
        json!({"count": 4, "actions": [{"name": "copy-to-mine", "enabled": true}, {"name": "download", "enabled": true}, {"name": "bin", "enabled": false}]})
    );
    d.expect_text("4 selected \u{b7} 2 only to look at");
    assert!(d.home().photos.offers(Act::Download));
    hit(&mut d, "photos:head:sel:download");
    let sent: Vec<String> = s.writes().iter().map(|r| String::from_utf8_lossy(r.body.as_deref().unwrap_or_default()).into_owned()).collect();
    assert_eq!(sent, ["files=a%2Cb&folders=&check=1"]);
    // Only look-only ones ticked: the button is off, the menu has no row, and asked anyway nothing is sent.
    d.home_mut().photos.alb.selected = ["inalbum".to_string(), "inalbum2".to_string()].into_iter().collect();
    d.frames(3);
    assert_eq!(
        d.home().head_shown["selection"]["actions"],
        json!([{"name": "copy-to-mine", "enabled": false}, {"name": "download", "enabled": false}, {"name": "bin", "enabled": false}])
    );
    assert!(!d.home().photos.offers(Act::Download), "the right-click menu");
    act(&mut d, Act::Download, &["inalbum", "inalbum2"]);
    assert_eq!(s.writes().len(), 1, "nothing sent");
    d.expect_text("These come from a shared album: you can only look at them");
}

/// No key and no command changes, bins, copies or pastes anything here.
#[test]
fn kittest_card586_nothing_here_changes_a_picture() {
    let (s, mut d) = all_shared(&["a", "b"], false);
    act(&mut d, Act::SelectAll, &[]);
    d.key(egui::Key::Delete);
    for key in [egui::Key::X, egui::Key::C, egui::Key::V] {
        d.h.key_press_modifiers(egui::Modifiers::COMMAND, key);
        d.frames(2);
    }
    // Move to bin is there for what I may change (photo_bin_tests.rs): none of these.
    act(&mut d, Act::Delete, &["a"]);
    d.home_mut().photos.alb.selected = ["a".to_string()].into();
    assert!(!d.home().photos.offers(Act::Delete));
    for a in [Act::Copy, Act::Favourite, Act::Share, Act::RotateLeft, Act::AddTo, Act::Lock] {
        assert!(!d.home().photos.may(a), "{a:?}");
        act(&mut d, a, &["a"]);
    }
    assert_eq!((s.writes().len(), shown(&d).len()), (0, 2));
    assert!(d.home().clipboard.is_none());
}

/// Ticks don't go along to the other page or through the switch.
#[test]
fn kittest_card586_ticks_stay_behind() {
    let (s, mut d) = all_shared(&["a", "b"], false);
    act(&mut d, Act::SelectAll, &[]);
    assert_eq!(d.home().photos.alb.selected.len(), 2, "control");
    d.home_mut().photos.go(Tab::Drives);
    d.frames(3);
    assert_eq!(d.home().photos.alb.selected.len(), 0, "another page");
    hit(&mut d, WITH_ME);
    answer(&s, &mut d, listing(&["a", "b"], false));
    act(&mut d, Act::SelectAll, &[]);
    let store = d.home().store.clone();
    d.home_mut().photos.set_page_all(&store, super::sharedpage::Page::WithMe, false);
    d.frames(3);
    assert_eq!(d.home().photos.alb.selected.len(), 0, "the switch");
}

/// The answer of the page left behind comes late: it is not the open page's.
#[test]
fn kittest_card586_a_late_answer_of_the_other_page_changes_nothing() {
    let (s, mut d) = photos();
    hit(&mut d, WITH_ME);
    hit(&mut d, "photos:head:switch");
    hit(&mut d, DRIVES);
    hit(&mut d, "photos:head:switch");
    let of = |r: &Req| Reply::Json(200, listing(if r.query("shared").as_deref() == Some("drives") { &["drive"] } else { &["late"] }, false));
    let asks = |r: &Req, page: &str| if r.query("shared").as_deref() == Some(page) { of(r) } else { Reply::Hold };
    answer_with(&s, &mut d, |r| asks(r, "drives"));
    answer_with(&s, &mut d, |r| asks(r, "with_me"));
    assert_eq!(shown(&d), ["drive"]);
}

/// Something couldn't be read: the rest shows with one quiet line and Retry, never "nothing is shared",
/// and a ticked picture that is missing from the answer stays ticked.
#[test]
fn kittest_card586_an_incomplete_answer_says_so_and_keeps_the_ticks() {
    const LINE: &str = "Some shared pictures may be missing right now.";
    let (s, mut d) = all_shared(&["a", "b", "inalbum"], false);
    d.expect_no_text(LINE);
    act(&mut d, Act::SelectAll, &[]);
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    d.home_mut().photos.page_again(&ctx, &store);
    answer(&s, &mut d, listing(&["a"], true));
    d.expect_text(LINE);
    assert_eq!(d.home().photos.alb.selected.len(), 3, "still ticked");
    assert_eq!(d.home().head_shown["selection"]["actions"][0]["enabled"], json!(true));
    d.expect_text("3 selected \u{b7} 1 only to look at");
    hit(&mut d, "shared:retry");
    answer(&s, &mut d, listing(&["a"], false));
    d.expect_no_text(LINE);
    assert_eq!((shown(&d), d.home().photos.alb.selected.len()), (vec!["a".to_string()], 1), "a whole answer: what is gone is gone");
}

#[test]
fn kittest_card586_empty_and_incomplete_is_not_nothing_shared() {
    let (s, mut d) = all_shared(&[], true);
    d.expect_no_text("No pictures are shared with you yet");
    d.expect_text("Nothing to show right now");
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    d.home_mut().photos.page_again(&ctx, &store);
    answer(&s, &mut d, listing(&[], false));
    d.expect_text("No pictures are shared with you yet");
}

/// Refused (503 is asked again by itself; here an error): said, with a way to try again, never "nothing".
#[test]
fn kittest_card586_a_failed_list_is_said() {
    let (s, mut d) = photos();
    hit(&mut d, WITH_ME);
    hit(&mut d, "photos:head:switch");
    d.expect_no_text("No pictures are shared with you yet");
    answer_with(&s, &mut d, |_| Reply::Json(500, json!({"error": "server error"})));
    d.expect_text("Couldn\u{2019}t load what\u{2019}s shared with you");
    hit(&mut d, "page:error:retry");
    answer(&s, &mut d, listing(&["a"], false));
    assert_eq!(shown(&d), ["a"]);
    d.expect_no_text("Couldn\u{2019}t load what\u{2019}s shared with you");
}

/// Access ended, or something new was shared, while the page is open: it is asked again by itself.
#[test]
fn kittest_card586_a_share_that_ends_is_asked_again() {
    let (s, mut d) = all_shared(&["a", "b"], false);
    let n = asked(&s).len();
    d.frames(5);
    assert_eq!(asked(&s).len(), n, "control: nothing changed, nothing asked");
    d.home_mut().shared_folders.clear();
    d.home_mut().shared_roles.clear();
    d.frames(3);
    assert_eq!(asked(&s).len(), n + 1);
    answer(&s, &mut d, listing(&[], false));
    d.expect_text("No pictures are shared with you yet");
}

/// Back and forward go through the pages like through folders.
#[test]
fn kittest_card586_back_and_forward() {
    let (_s, mut d) = photos();
    let start = d.home().photo_folder();
    hit(&mut d, WITH_ME);
    hit(&mut d, DRIVES);
    hit(&mut d, "photos:head:back");
    assert_eq!(d.home().photos.alb.tab, Tab::Shared);
    hit(&mut d, "photos:head:back");
    assert_eq!((d.home().photos.alb.tab, d.home().photo_folder()), (Tab::Photos, start));
    hit(&mut d, "photos:head:forward");
    assert_eq!(d.home().photos.alb.tab, Tab::Shared);
    hit(&mut d, "photos:head:forward");
    assert_eq!(d.home().photos.alb.tab, Tab::Drives);
    assert_eq!(d.home().photos.ftree.selected.as_deref(), Some("h:drives"));
}

/// The Type filter and the order are the bar's own: hiding all is "no matches", never "nothing shared".
#[test]
fn kittest_card586_type_and_order_work_here() {
    let (s, mut d) = all_shared(&["a", "b"], false);
    d.home_mut().photos.shell.types[1] = true;
    d.home_mut().photos.refilter();
    d.frames(3);
    d.expect_text("No matches");
    d.expect_no_text("No pictures are shared with you yet");
    d.home_mut().photos.shell.types = Default::default();
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    d.home_mut().photos.set_newest(&ctx, &store, "bob", false);
    let last = s.sent(Method::Get, "api/photos").into_iter().rfind(is_page).unwrap();
    assert_eq!((last.query("shared").as_deref(), last.query("desc")), (Some("with_me"), None), "{}", last.url);
}

const MISSING: &str = "Some shared pictures may be missing right now.";

/// The overview: albums that couldn't be read are never "nothing is shared", and Retry asks for them again.
#[test]
fn kittest_card586_the_overview_without_someones_albums_says_so() {
    let (s, mut d) = photos();
    s.on(Method::Get, "api/photos/shared", json!({"folders": [], "albums": [], "photos": [], "next": null, "incomplete": true}));
    hit(&mut d, WITH_ME);
    answer(&s, &mut d, listing(&[], false));
    d.expect_no_text("Nothing is shared with you yet");
    d.expect_text("Nothing to show right now");
    d.expect_text(MISSING);
    // Part of it: what there is, and the line.
    let mut v = overview();
    v["albums"] = json!([]);
    v["incomplete"] = json!(true);
    s.on(Method::Get, "api/photos/shared", v);
    hit(&mut d, "empty:Retry");
    answer(&s, &mut d, listing(&[], false));
    assert!(has(&d, "shared:folder:Trip"));
    d.expect_text(MISSING);
    // The grid of all pictures has a mark of its own.
    hit(&mut d, "photos:head:switch");
    answer(&s, &mut d, listing(&["a"], false));
    d.expect_no_text(MISSING);
    hit(&mut d, "photos:head:switch");
    answer(&s, &mut d, listing(&[], false));
    d.expect_text(MISSING);
    s.on(Method::Get, "api/photos/shared", overview());
    hit(&mut d, "shared:retry");
    answer(&s, &mut d, listing(&[], false));
    d.expect_no_text(MISSING);
    d.expect_text("ALBUMS");
}

/// Nothing was shared; something changed, and asking again fails: it isn't known any more that there is nothing.
#[test]
fn kittest_card586_nothing_shared_is_not_said_when_asking_again_failed() {
    let (s, mut d) = photos();
    s.on(Method::Get, "api/photos/shared", json!({"folders": [], "albums": [], "photos": [], "next": null, "incomplete": false}));
    hit(&mut d, WITH_ME);
    answer(&s, &mut d, listing(&[], false));
    d.expect_text("Nothing is shared with you yet");
    s.on_fn(Method::Get, "api/photos/shared", |_| Reply::Json(500, json!({"error": "server error"})));
    let (ctx, store) = (d.h.ctx.clone(), d.home().store.clone());
    d.home_mut().photos.page_again(&ctx, &store);
    answer(&s, &mut d, listing(&[], false));
    d.expect_no_text("Nothing is shared with you yet");
    d.expect_text("Nothing to show right now");
}

/// The drives: one that couldn't be read is said, also when it was the only one; Retry asks again.
#[test]
fn kittest_card586_a_drive_that_cant_be_read_is_said_on_the_overview() {
    let (s, mut d) = photos();
    let team = json!({"id": &TOP[1..], "name": "Team", "role": "editor", "members": 3});
    s.on(Method::Get, "api/drives", json!({"drives": [], "notices": [], "incomplete": true}));
    hit(&mut d, DRIVES);
    d.expect_no_text("No shared drives yet");
    d.expect_text("Nothing to show right now");
    d.expect_no_text("0 drives");
    d.expect_text(MISSING);
    s.on(Method::Get, "api/drives", json!({"drives": [team], "notices": [], "incomplete": true}));
    hit(&mut d, "empty:Retry");
    assert!(has(&d, "shared:folder:Team"));
    d.expect_text(MISSING);
    s.on(Method::Get, "api/drives", json!({"drives": [team], "notices": [], "incomplete": false}));
    hit(&mut d, "shared:retry");
    assert!(has(&d, "shared:folder:Team"));
    d.expect_no_text(MISSING);
}

/// No answer about the drives at all: said, with Retry, not a page that loads for ever.
#[test]
fn kittest_card586_drives_that_cant_be_asked_are_said() {
    let (s, mut d) = photos();
    s.on_fn(Method::Get, "api/drives", |_| Reply::Json(500, json!({"error": "server error"})));
    hit(&mut d, DRIVES);
    d.expect_no_text("No shared drives yet");
    d.expect_text("Nothing to show right now");
    s.on(Method::Get, "api/drives", json!({"drives": [], "notices": [], "incomplete": false}));
    hit(&mut d, "empty:Retry");
    d.expect_text("No shared drives yet");
}
