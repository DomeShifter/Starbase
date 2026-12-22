//! Card 446: a Bin page only ever shows, restores and deletes the rows of the Bin it names. My Bin
//! and a shared drive's Bin are read one after the other here, against a server whose answers are
//! copied from `GET /api/files`, `/api/drives` and `/api/bin`, in the order they come.

use std::cell::Cell;
use std::rc::Rc;

use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::View;
use super::driver::{Driver, FakeServer, Reply};
use crate::house;
use crate::store::Method;

const EMPTY: &str = "The bin is empty";

/// How the server answers a Bin read now.
#[derive(Clone, Copy, PartialEq)]
enum Now {
    Answers,
    Holds,
    Refuses,
}

/// One Bin row as `GET /api/bin` sends it.
fn row(space: &str, name: &str, folder: &str, deleted: i64) -> Value {
    json!({"cursor": format!("{deleted}:{space}:{name}"), "days_left": 30, "deleted": deleted, "deleted_by": "ada", "folder": false,
        "name": name, "original": format!("{folder}/{name}"), "size": 4, "space": space})
}

/// Ada's own Bin: a Budget of her own and a file only she has.
fn mine() -> Value {
    json!([row("ada", "Budget.xlsx", "ada", 1796921719), row("ada", "Diary.txt", "ada", 1796921700)])
}

/// The Bin of the drive she manages: another Budget, and two files of the team.
fn team() -> Value {
    json!([
        row("+tp01", "Budget.xlsx", "+tp01/Money", 1796921800),
        row("+tp01", "Minutes.txt", "+tp01", 1796921790),
        row("+tp01", "Plan.txt", "+tp01", 1796921780)
    ])
}

/// Ada's Drive with the drive "Team plans" (she is its Manager); `now` sets how Bin reads go.
fn world() -> (Rc<FakeServer>, Rc<Cell<Now>>, Driver) {
    let s = FakeServer::new();
    s.on(
        Method::Get,
        "api/files",
        json!({"admin": true, "extra_folders": [], "files": [],
            "folder_info": {"ada": {"colour": "", "id": "62d0cbcfad5e9b4f", "owner": "ada", "role": "owner", "shared": false, "sharing": null, "starred": false}},
            "folders": ["ada"], "moving": {}, "people": [{"colour": "#188038", "name": "Ada", "username": "ada"}],
            "shared": {"files": [], "folders": [], "roles": {}}, "space": "ada"}),
    );
    s.on(Method::Get, "api/drives", json!({"drives": [{"id": "tp01", "name": "Team plans", "role": "manager", "members": 4}]}));
    let now = Rc::new(Cell::new(Now::Answers));
    let n = now.clone();
    s.on_fn(Method::Get, "api/bin", move |r| match n.get() {
        Now::Answers => Reply::Json(200, bin_of(r.query("drive"))),
        Now::Holds => Reply::Hold,
        Now::Refuses => Reply::Json(500, json!({"error": "The folder can't be read right now."})),
    });
    let d = Driver::drive(&s);
    (s, now, d)
}

fn bin_of(drive: Option<String>) -> Value {
    if drive.is_some() { team() } else { mine() }
}

/// Opens a Bin as its row or button does.
fn open(d: &mut Driver, v: View) {
    d.home_mut().navigate(v);
    let ctx = d.h.ctx.clone();
    d.home_mut().load_bin(&ctx);
    d.frames(4);
}

fn drive_bin() -> View {
    View::DriveBin("tp01".into())
}

/// The names of the rows drawn, from their Restore buttons.
fn rows(d: &Driver) -> Vec<String> {
    let t = house::targets(&d.h.ctx);
    let mut v: Vec<String> = t.as_object().unwrap().keys().filter_map(|k| k.strip_prefix("bin:restore:").map(str::to_string)).collect();
    v.sort();
    v
}

fn click_target(d: &mut Driver, name: &str) -> bool {
    let t = house::targets(&d.h.ctx);
    let Some(c) = t.get(name) else { return false };
    let at = egui::pos2(c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32);
    d.click_at(at);
    d.frames(3);
    true
}

fn empty_bin_off(d: &Driver) -> bool {
    d.h.get_by_label("Empty bin").accesskit_node().is_disabled()
}

const MINE: [&str; 2] = ["Budget.xlsx", "Diary.txt"];
const TEAM: [&str; 3] = ["Budget.xlsx", "Minutes.txt", "Plan.txt"];

#[test]
fn card446_back_and_forward_between_two_bins_never_show_the_other_bins_rows() {
    let (s, now, mut d) = world();
    open(&mut d, View::Bin);
    assert_eq!(rows(&d), MINE);
    open(&mut d, drive_bin());
    assert_eq!(rows(&d), TEAM);
    now.set(Now::Holds);
    let asked = s.sent(Method::Get, "api/bin").len();
    d.home_mut().go_back();
    d.frames(4);
    assert_eq!(rows(&d), [""; 0], "my Bin's page shows no row of the drive's Bin");
    assert!(empty_bin_off(&d), "nothing to empty until my Bin has been read");
    d.expect_no_text(EMPTY);
    let sent = s.sent(Method::Get, "api/bin");
    assert_eq!(sent.len(), asked + 1, "my Bin is read again, once");
    assert_eq!(sent.last().unwrap().query("drive"), None);
    s.answer_held("api/bin", |r| Reply::Json(200, bin_of(r.query("drive"))));
    d.frames(4);
    assert_eq!(rows(&d), MINE);
    assert!(!empty_bin_off(&d));
    d.home_mut().go_forward();
    d.frames(4);
    assert_eq!(rows(&d), [""; 0], "and Forward shows no row of mine under the drive's name");
    assert!(empty_bin_off(&d));
    s.answer_held("api/bin", |r| Reply::Json(200, bin_of(r.query("drive"))));
    d.frames(4);
    assert_eq!(rows(&d), TEAM);
}

/// The worst case: back on the drive's Bin with my own rows on screen, Empty bin, Yes.
#[test]
fn card446_empty_bin_after_back_never_empties_a_bin_that_was_not_shown() {
    let (s, now, mut d) = world();
    open(&mut d, drive_bin());
    open(&mut d, View::Bin);
    now.set(Now::Holds);
    d.home_mut().go_back();
    d.frames(4);
    d.click("Empty bin");
    d.frames(4);
    click_target(&mut d, "bin_purge:ok");
    let sent = s.sent(Method::Delete, "api/bin");
    assert!(sent.is_empty(), "the drive's Bin would be emptied: {sent:?}");
}

#[test]
fn card446_a_late_answer_for_the_other_bin_is_dropped() {
    let (s, now, mut d) = world();
    now.set(Now::Holds);
    open(&mut d, View::Bin);
    now.set(Now::Answers);
    open(&mut d, drive_bin());
    assert_eq!(rows(&d), TEAM);
    assert_eq!(s.answer_held("api/bin", |_| Reply::Json(200, mine())), 1, "my Bin's slow answer lands now");
    d.frames(4);
    assert_eq!(rows(&d), TEAM, "the drive's Bin keeps its own rows");
}

#[test]
fn card446_an_older_answer_for_the_same_bin_is_dropped() {
    let (s, now, mut d) = world();
    now.set(Now::Holds);
    open(&mut d, View::Bin);
    now.set(Now::Answers);
    let ctx = d.h.ctx.clone();
    d.home_mut().load_bin(&ctx);
    d.frames(4);
    assert_eq!(rows(&d), MINE);
    let old = json!([row("ada", "Long gone.txt", "ada", 1796900000)]);
    assert_eq!(s.answer_held("api/bin", |_| Reply::Json(200, old.clone())), 1);
    d.frames(4);
    assert_eq!(rows(&d), MINE, "a list asked for earlier never replaces a newer one");
}

#[test]
fn card446_a_bin_that_cannot_be_read_shows_no_old_rows_and_tries_again() {
    for bad in [Now::Refuses, Now::Answers] {
        let (s, now, mut d) = world();
        open(&mut d, View::Bin);
        now.set(bad);
        if bad == Now::Answers {
            // An answer that isn't a list is no empty Bin either.
            s.on(Method::Get, "api/bin", json!({"odd": true}));
        }
        open(&mut d, drive_bin());
        assert_eq!(rows(&d), [""; 0], "my rows are gone from the drive's page");
        assert!(empty_bin_off(&d));
        d.expect_no_text(EMPTY);
        d.expect_text("Try again");
        s.on_fn(Method::Get, "api/bin", |_| Reply::Hold);
        d.click("Try again");
        d.frames(4);
        d.expect_no_text("Try again");
        s.answer_held("api/bin", |_| Reply::Json(200, team()));
        d.frames(4);
        assert_eq!(rows(&d), TEAM);
    }
}

/// The question was open when the page went to the other Bin, where a file has the same name.
#[test]
fn card446_a_question_opened_in_one_bin_is_gone_in_the_other() {
    let (s, _, mut d) = world();
    open(&mut d, drive_bin());
    open(&mut d, View::Bin);
    assert!(click_target(&mut d, "bin:purge:Budget.xlsx"));
    d.expect_text("Delete forever?");
    d.home_mut().go_back();
    d.frames(4);
    assert_eq!(rows(&d), TEAM);
    d.expect_no_text("Delete forever?");
    d.home_mut().go_forward();
    d.frames(4);
    d.expect_no_text("Delete forever?");
    // Empty bin asked in mine, the drive's list there at once: the question doesn't move with it.
    d.click("Empty bin");
    d.frames(3);
    assert!(d.home().confirm_purge.is_some());
    d.home_mut().go_back();
    d.frames(4);
    assert_eq!(rows(&d), TEAM);
    assert!(d.home().confirm_purge.is_none(), "it asked about my Bin");
    assert!(s.sent(Method::Delete, "api/bin").is_empty());
}

#[test]
fn card446_the_same_name_in_both_bins_goes_to_the_bin_shown() {
    let (s, _, mut d) = world();
    open(&mut d, View::Bin);
    assert!(click_target(&mut d, "bin:restore:Budget.xlsx"));
    open(&mut d, drive_bin());
    assert!(click_target(&mut d, "bin:restore:Budget.xlsx"));
    let sent: Vec<_> = s.sent(Method::Post, "api/bin/restore").iter().map(|r| (r.query("name"), r.query("drive"), r.query("expect"))).collect();
    let some = |t: &str| Some(t.to_string());
    assert_eq!(
        sent,
        [(some("Budget.xlsx"), None, some("ada%2FBudget.xlsx")), (some("Budget.xlsx"), some("tp01"), some("%2Btp01%2FMoney%2FBudget.xlsx"))],
        "Restore names the Bin and where the file was"
    );
    d.frames(4);
    assert!(click_target(&mut d, "bin:purge:Budget.xlsx"));
    assert!(click_target(&mut d, "bin_purge:ok"));
    let sent = s.sent(Method::Delete, "api/bin");
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].query("name"), sent[0].query("drive")), (some("Budget.xlsx"), some("tp01")));
}

#[test]
fn card446_the_bin_is_only_called_empty_once_it_has_been_read() {
    let (s, now, mut d) = world();
    now.set(Now::Holds);
    for v in [View::Bin, drive_bin()] {
        open(&mut d, v);
        d.expect_no_text(EMPTY);
        d.expect_no_text(&house::bin_meta(0));
        s.answer_held("api/bin", |_| Reply::Json(200, json!([])));
        d.frames(4);
        d.expect_text(EMPTY);
        d.expect_text(&house::bin_meta(0));
        assert!(empty_bin_off(&d));
    }
}

#[test]
fn card446_the_question_names_the_bin_the_number_and_the_file() {
    let (_, _, mut d) = world();
    open(&mut d, View::Bin);
    d.click("Empty bin");
    d.frames(3);
    d.expect_text("Empty your bin?");
    d.expect_text("2 items will be gone. This can't be undone.");
    assert!(click_target(&mut d, "bin_purge:cancel"));
    assert!(click_target(&mut d, "bin:purge:Diary.txt"));
    d.expect_text("\u{201c}Diary.txt\u{201d} will be gone from your bin. This can't be undone.");
    assert!(click_target(&mut d, "bin_purge:cancel"));
    open(&mut d, drive_bin());
    d.click("Empty bin");
    d.frames(3);
    d.expect_text("Empty the bin of Team plans?");
    d.expect_text("3 items will be gone. This can't be undone.");
    assert!(click_target(&mut d, "bin_purge:cancel"));
    assert!(click_target(&mut d, "bin:purge:Plan.txt"));
    d.expect_text("\u{201c}Plan.txt\u{201d} will be gone from the bin of Team plans. This can't be undone.");
}

/// The side menu's Bin row is my Bin: its number never comes from a drive's Bin.
#[test]
fn card446_the_side_menus_count_is_my_bins() {
    let (_, _, mut d) = world();
    let count = |d: &Driver| d.home().drive_views().into_iter().find(|v| v.0 == "bin").expect("the Bin row").3;
    open(&mut d, drive_bin());
    assert_eq!(count(&d), None, "my Bin has not been read yet");
    open(&mut d, View::Bin);
    assert_eq!(count(&d), Some(2));
    open(&mut d, drive_bin());
    assert_eq!(count(&d), Some(2));
}

/// Whatever asks (a button, a key, a question still open): a row that is not on show in the Bin
/// the page names is never sent.
#[test]
fn card446_a_row_of_another_bin_is_never_sent() {
    let (s, _, mut d) = world();
    open(&mut d, View::Bin);
    let (budget, diary) = (d.home().bin_rows()[0].clone(), d.home().bin_rows()[1].clone());
    let ctx = d.h.ctx.clone();
    // The page changed in this very frame: the list is still my Bin's.
    d.home_mut().navigate(drive_bin());
    d.home_mut().restore_from_bin(&ctx, &diary);
    d.frames(4);
    assert_eq!(rows(&d), TEAM);
    for row in [&budget, &diary] {
        d.home_mut().restore_from_bin(&ctx, row);
        d.home_mut().open_purge(Some(row.clone()));
        d.frames(3);
        d.expect_no_text("Delete forever?");
        assert!(d.home().confirm_purge.is_none());
    }
    assert!(s.sent(Method::Post, "api/bin/restore").is_empty(), "the drive's own Budget is another file");
    // Control: the drive's own row is sent.
    let own = d.home().bin_rows()[0].clone();
    d.home_mut().restore_from_bin(&ctx, &own);
    assert_eq!(s.sent(Method::Post, "api/bin/restore").len(), 1);
}

/// A question open while my role in the drive changes, or while someone empties the Bin.
#[test]
fn card446_an_open_question_goes_when_it_no_longer_fits() {
    let (s, _, mut d) = world();
    open(&mut d, drive_bin());
    d.click("Empty bin");
    d.frames(3);
    d.expect_text("Empty the bin of Team plans?");
    d.home_mut().drv.drives.as_mut().unwrap()[0].role = "edit".into();
    d.frames(3);
    d.expect_no_text("Empty the bin of");
    d.home_mut().drv.drives.as_mut().unwrap()[0].role = "owner".into();
    d.frames(3);
    d.click("Empty bin");
    d.frames(3);
    s.on(Method::Get, "api/bin", json!([]));
    let ctx = d.h.ctx.clone();
    d.home_mut().load_bin(&ctx);
    d.frames(4);
    d.expect_no_text("Empty the bin of");
    assert!(s.sent(Method::Delete, "api/bin").is_empty());
}

#[test]
fn card446_reading_the_same_bin_again_and_failing_keeps_its_rows_and_says_why() {
    let (_, now, mut d) = world();
    open(&mut d, View::Bin);
    now.set(Now::Refuses);
    let ctx = d.h.ctx.clone();
    d.home_mut().load_bin(&ctx);
    d.frames(4);
    assert_eq!(rows(&d), MINE);
    d.expect_text("The folder can't be read right now.");
    d.expect_no_text("Couldn\u{2019}t load this bin");
}

/// From the Bin to a folder and Back: things may have changed there since, so it is read again.
#[test]
fn card446_coming_back_to_the_same_bin_reads_it_again() {
    let (s, now, mut d) = world();
    open(&mut d, View::Bin);
    d.home_mut().navigate(View::Recent);
    d.frames(3);
    now.set(Now::Holds);
    d.home_mut().selected = vec![super::Item::File("f1".into())];
    d.home_mut().view = Some(View::Bin);
    d.frames(3);
    assert_eq!(rows(&d), [""; 0]);
    assert!(d.home().selected.is_empty(), "nothing picked elsewhere stays picked in the Bin");
    s.answer_held("api/bin", |_| Reply::Json(200, json!([row("ada", "New.txt", "ada", 1796921999)])));
    d.frames(3);
    assert_eq!(rows(&d), ["New.txt"]);
    assert_eq!(d.home().bin_state()["names"], json!(["New.txt"]));
}
