//! Card 316 step 2: "Shared with me" is a heading in the side menu that opens its own page
//! (FOLDERS and FILES, an item count, loading / empty / unavailable / list). Drive's old
//! "Shared with me" view row is gone; every old way in lands on the page.

use super::driver::{Driver, FakeServer, Reply};
use super::sidebar::key_drive_view;
use super::*;
use egui_kittest::{Harness, kittest::Queryable};
use serde_json::json;

/// Bob: his own space, one folder Sam shared with him and one file Ada shared on its own.
fn bob() -> Home {
    let mut h = Home::default();
    h.take_list(json!({
        "space": "bob", "admin": false,
        "files": [
            {"id": "b9", "name": "Budget.csv", "folder": "~f7", "owner": "ada", "role": "edit", "modified": 1, "size": 1, "version": "1-1"},
            {"id": "b1", "name": "mine.txt", "folder": "bob", "owner": "bob", "modified": 1, "size": 1, "version": "1-1"},
        ],
        "folders": ["bob", "sam/Reports"],
        "folder_info": {"bob": {"id": "f5", "owner": "bob"}, "sam/Reports": {"id": "f1", "owner": "sam", "role": "view"}},
        "shared": {"folders": ["sam/Reports"], "files": ["b9"], "roles": {"sam/Reports": "view"}},
        "people": [{"username": "sam", "name": "Sam"}, {"username": "bob", "name": "Bob"}],
    }));
    h
}

/// The whole Drive screen at desktop size.
fn screen(home: Home) -> Harness<'static, Home> {
    let mut h = Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
        |ui, h: &mut Home| {
            ui.ctx().set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
            h.frame_for_test(ui)
        },
        home,
    );
    h.run_steps(4);
    h
}

fn click(h: &mut Harness<'_, Home>, target: &str) {
    let c = house::targets(&h.ctx).get(target).unwrap_or_else(|| panic!("missing target {target}")).clone();
    let at = egui::pos2(c[0].as_f64().expect("x") as f32, c[1].as_f64().expect("y") as f32);
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(3);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        h.run_steps(3);
    }
}

fn y(h: &Harness<'_, Home>, label: &str) -> f32 {
    h.get_by_label(label).rect().center().y
}

/// The heading opens the page (heading highlighted), Drive has no view row of that name, and the
/// page lists FOLDERS and FILES.
#[test]
fn kittest_card316_s2_heading_opens_the_page_and_the_view_row_is_gone() {
    let mut h = screen(bob());
    assert!(h.state().drive_views().iter().all(|v| v.0 != "shared"), "no Shared with me view row below the line");
    click(&mut h, "drive:tree:row:h:shared");
    h.run_steps(4);
    assert_eq!(h.state().view, Some(View::Shared(None)));
    assert_eq!(h.state().ftree.selected.as_deref(), Some("h:shared"), "the heading is highlighted");
    let _ = h.get_by_label("FOLDERS");
    let _ = h.get_by_label("FILES");
    let ty = |k: &str| house::targets(&h.ctx).get(k).unwrap_or_else(|| panic!("missing {k}"))[1].as_f64().unwrap();
    assert!(ty("item:Reports") > y(&h, "FOLDERS") as f64 && ty("item:Reports") < y(&h, "FILES") as f64, "Reports sits under FOLDERS");
    assert!(ty("item:Budget.csv") > y(&h, "FILES") as f64, "Budget.csv sits under FILES");
    assert!(y(&h, "FILES") > y(&h, "FOLDERS"));
}

/// The old ways in land on the same page, and the old names still find the heading row.
#[test]
fn kittest_card316_s2_every_old_way_in_lands_on_the_page() {
    let mut h = screen(bob());
    let t = house::targets(&h.ctx);
    let heading = t["drive:tree:row:h:shared"].clone();
    for name in ["Shared with me", "drive:shared", "drive:menu:view:shared"] {
        assert_eq!(t.get(name), Some(&heading), "{name} is the heading row");
    }
    h.state_mut().navigate(View::Recent);
    let ctx = h.ctx.clone();
    h.state_mut().run_command(&ctx, "go.shared");
    assert_eq!(h.state().view, Some(View::Shared(None)), "go.shared");
    h.state_mut().navigate(View::Recent);
    click(&mut h, "Shared with me");
    assert_eq!(h.state().view, Some(View::Shared(None)), "the old target name");
    assert_eq!(key_drive_view("shared"), Some(View::Shared(None)), "old view key still lands");
    // A Drive with no space of its own starts on it.
    let mut only = Home::default();
    only.take_list(json!({
        "space": "bob", "admin": false, "my_files_library": null, "files": [], "folders": ["sam/Reports"],
        "shared": {"folders": ["sam/Reports"], "files": [], "roles": {"sam/Reports": "view"}},
    }));
    assert_eq!(only.view, Some(View::Shared(None)), "start without My files");
    let mut h = screen(bob());
    h.state_mut().navigate(View::Shared(None));
    h.run_steps(3);
    let crumbs = h.state().title();
    assert_eq!(crumbs.last().map(|c| c.0.as_str()), Some("Shared with me"));
}

/// The heading's count is the page's: one folder + one file = 2.
#[test]
fn kittest_card316_s2_heading_count_is_the_page_count() {
    let h = screen(bob());
    assert_eq!(h.state().tree_nodes().iter().find(|n| n.id == "h:shared").and_then(|n| n.count), Some(2));
}

/// The desktop's re-list is due on the very next frame. The clock counts from the start of the
/// process and a list never asked for counts as asked at 0, so without this a test gets the
/// re-list only when the test run is older than [`RELIST_MS`] (a slow machine).
fn relist_due(h: &mut Home) {
    h.listed_at = gridcraft_ui_egui::monotonic_ms() - RELIST_MS - 1.0;
}

/// Empty, loading and unavailable each say so on this page, also while the list is read again.
#[test]
fn kittest_card316_s2_empty_loading_and_unavailable_states() {
    let mut empty = Home::default();
    // The page's states are set by hand, so the first frame's boot (a fresh list request that
    // would replace them) is marked done: before card 335 H logic never ran here at all.
    empty.booted = true;
    empty.take_list(json!({
        "space": "bob", "admin": false, "files": [], "folders": ["bob"],
        "folder_info": {"bob": {"id": "f5", "owner": "bob"}},
        "shared": {"folders": [], "files": [], "roles": {}},
    }));
    empty.navigate(View::Shared(None));
    relist_due(&mut empty);
    let h = screen(empty);
    assert!(h.state().list_flight.out, "the list is being read again");
    let _ = h.get_by_label("Nothing is shared with you yet");

    let mut loading = Home::default();
    loading.booted = true;
    loading.accounts = true;
    loading.space = "bob".into();
    loading.navigate(View::Shared(None));
    loading.loading = true;
    relist_due(&mut loading);
    let h = screen(loading);
    let _ = h.get_by_label_contains("what\u{2019}s shared with you\u{2026}");

    let mut failed = Home::default();
    failed.booted = true;
    failed.accounts = true;
    failed.space = "bob".into();
    failed.navigate(View::Shared(None));
    failed.load_failed = Some("offline".into());
    relist_due(&mut failed);
    let h = screen(failed);
    let _ = h.get_by_label("Couldn\u{2019}t load what\u{2019}s shared with you");
}

/// A store that answers the list the way a real server does: the same empty "shared" list, or a
/// failure, and counts how often the list was asked for.
struct ListFake {
    fail: bool,
    lists: std::cell::Cell<usize>,
}

impl crate::store::Store for ListFake {
    fn call(&self, _: &egui::Context, method: Method, url: &str, _: Option<Vec<u8>>, done: crate::store::Done) {
        if method == Method::Get && url == "api/files" {
            self.lists.set(self.lists.get() + 1);
            if self.fail {
                return done(Err("offline".into()));
            }
            let body = json!({
                "space": "bob", "admin": false, "files": [], "folders": ["bob"],
                "folder_info": {"bob": {"id": "f5", "owner": "bob"}},
                "shared": {"folders": [], "files": [], "roles": {}},
            });
            return done(Ok((200, body.to_string().into_bytes())));
        }
        done(Ok((200, b"{}".to_vec())));
    }
    fn open(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn open_here(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn new_file(&self, _: &str, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn pick_files(&self, _: crate::store::GotFile) {}
    fn download(&self, _: &str, _: &[u8]) -> Result<(), String> {
        Ok(())
    }
    fn setting(&self, _: &str) -> Option<String> {
        None
    }
    fn set_setting(&self, _: &str, _: &str) {}
}

/// Card 335 I (from #1178's review): the "Shared with me" page's empty and failed states are still
/// there after the screen lists again by itself, which `logic` does once the interval has passed.
#[test]
fn kittest_card335_i_shared_page_empty_and_failed_states_survive_a_relist() {
    for (fail, words) in [(false, "Nothing is shared with you yet"), (true, "Couldn\u{2019}t load what\u{2019}s shared with you")] {
        let fake = Rc::new(ListFake { fail, lists: Default::default() });
        let mut h = Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .build_ui_state(|ui, h: &mut Home| h.frame_for_test(ui), Home::with_store(Backend(fake.clone())));
        h.run_steps(6);
        h.state_mut().navigate(View::Shared(None));
        h.run_steps(4);
        let _ = h.get_by_label(words);
        let before = fake.lists.get();
        h.state_mut().listed_at = gridcraft_ui_egui::monotonic_ms() - RELIST_MS - 1.0;
        h.run_steps(6);
        assert!(fake.lists.get() > before, "fail={fail}: the screen listed again (was {before}, now {})", fake.lists.get());
        let _ = h.get_by_label(words);
    }
}

const NOTHING_SHARED: &str = "Nothing is shared with you yet";

fn empty_list() -> Json {
    json!({
        "space": "bob", "admin": false, "files": [], "folders": ["bob", "bob/Empty"],
        "folder_info": {"bob": {"id": "f5", "owner": "bob"}, "bob/Empty": {"id": "f6", "owner": "bob"}},
        "shared": {"folders": [], "files": [], "roles": {}},
    })
}

/// Bob's Drive with nothing in it, its list read once; every later read stays out.
fn drive_with_the_next_read_out() -> (Rc<FakeServer>, Driver) {
    let s = FakeServer::new();
    s.on(Method::Get, "api/files", empty_list());
    let d = Driver::drive(&s);
    s.on_fn(Method::Get, "api/files", |_| Reply::Hold);
    (s, d)
}

fn read_again(d: &mut Driver) {
    let ctx = d.h.ctx.clone();
    d.home_mut().refresh(&ctx);
    d.frames(3);
    assert!(d.home().loading && d.home().list_flight.out, "a read is out");
}

/// A page known to be empty keeps saying so while the list is read again (after an upload, a move,
/// Refresh, or the desktop's own re-list): it used to turn into "Loading" until the answer came.
#[test]
fn a_known_empty_page_keeps_its_words_while_the_list_is_read_again() {
    let (s, mut d) = drive_with_the_next_read_out();
    for (view, words) in [
        (View::Shared(None), NOTHING_SHARED),
        (View::Recent, "No recent files"),
        (View::Mine("bob/Empty".into()), "This folder is empty"),
        (View::Sharing, "You aren't sharing anything right now"),
    ] {
        d.home_mut().navigate(view);
        d.frames(3);
        d.expect_text(words);
        read_again(&mut d);
        d.expect_text(words);
        d.expect_no_text("Loading");
        s.answer_held("api/files", |_| Reply::Json(200, empty_list()));
        d.frames(3);
        assert!(!d.home().loading, "the read landed");
        d.expect_text(words);
    }
}

/// A folder the list does not have yet (just made, or opened by a link) is not called missing while
/// a read that may bring it is out.
#[test]
fn a_folder_not_in_the_list_yet_says_loading_while_the_list_is_read_again() {
    let (s, mut d) = drive_with_the_next_read_out();
    read_again(&mut d);
    d.home_mut().navigate(View::Mine("bob/New".into()));
    d.frames(3);
    d.expect_text("Loading your files");
    d.expect_no_text("exist or was moved");
    s.answer_held("api/files", |_| Reply::Json(200, empty_list()));
    d.frames(3);
    d.expect_text("exist or was moved");
}

/// The first read, and Try again after a failed read, still say Loading: nothing is known then.
#[test]
fn the_first_read_and_try_again_say_loading() {
    let s = FakeServer::new();
    s.on_fn(Method::Get, "api/files", |_| Reply::Hold);
    let mut d = Driver::drive(&s);
    d.home_mut().navigate(View::Shared(None));
    d.frames(3);
    d.expect_text("Loading what\u{2019}s shared with you");
    d.expect_no_text(NOTHING_SHARED);
    s.answer_held("api/files", |_| Reply::Json(200, empty_list()));
    d.frames(3);
    d.expect_text(NOTHING_SHARED);
    // The next read fails: the error page; its Try again reads with "Loading" on screen.
    read_again(&mut d);
    s.answer_held("api/files", |_| Reply::Json(200, json!({"files": [{"id": "x"}], "folders": []})));
    d.frames(3);
    d.expect_text("Couldn\u{2019}t load what\u{2019}s shared with you");
    d.click("Try again");
    d.frames(3);
    d.expect_text("Loading what\u{2019}s shared with you");
    d.expect_no_text(NOTHING_SHARED);
}

/// The top of a shared drive just joined, and of a folder just shared with me, is not in the list
/// yet when it is opened from its notice: it says Loading, not "This folder is empty" with Upload.
/// Once listed (as the server does: a drive's top is a folder row `+<id>`) and empty, it says so
/// and keeps saying so while the list is read again.
#[test]
fn a_drive_or_shared_folder_not_in_the_list_yet_says_loading() {
    let listed = || {
        let mut v = empty_list();
        v["folders"] = json!(["bob", "bob/Empty", "+d3608b3f", "~f7"]);
        v["folder_info"]["+d3608b3f"] = json!({"id": "f8", "owner": "+d3608b3f", "role": "edit"});
        v["folder_info"]["~f7"] = json!({"id": "f7", "owner": "ada", "role": "view"});
        v["shared"] = json!({"folders": ["~f7"], "files": [], "roles": {"~f7": "view"}});
        v
    };
    for view in [View::Drive("d3608b3f".into(), "+d3608b3f".into()), View::Shared(Some("~f7".into()))] {
        let (s, mut d) = drive_with_the_next_read_out();
        read_again(&mut d);
        d.home_mut().navigate(view);
        d.frames(3);
        d.expect_text("Loading your files");
        d.expect_no_text("This folder is empty");
        s.answer_held("api/files", |_| Reply::Json(200, listed()));
        d.frames(3);
        d.expect_text("This folder is empty");
        read_again(&mut d);
        d.expect_text("This folder is empty");
        d.expect_no_text("Loading");
    }
}

/// Try again pressed while a quiet read (someone else's change) is out waits for that answer: it
/// says Loading, not that nothing is there.
#[test]
fn try_again_while_a_quiet_read_is_out_says_loading() {
    let s = FakeServer::new();
    s.on(Method::Get, "api/files", json!({"files": [{"id": "x"}], "folders": []}));
    let mut d = Driver::drive(&s);
    d.home_mut().navigate(View::Shared(None));
    d.frames(3);
    d.expect_text("Couldn\u{2019}t load what\u{2019}s shared with you");
    s.on_fn(Method::Get, "api/files", |_| Reply::Hold);
    let ctx = d.h.ctx.clone();
    d.home_mut().relist_quiet(&ctx);
    d.frames(2); // the wish goes out with the next frame
    assert!(d.home().list_flight.out && !d.home().loading, "a quiet read is out");
    d.click("Try again");
    d.frames(3);
    d.expect_text("Loading what\u{2019}s shared with you");
    d.expect_no_text(NOTHING_SHARED);
}
