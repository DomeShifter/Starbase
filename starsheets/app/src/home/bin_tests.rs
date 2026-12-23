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

/// Card 350: from one Bin row to the next, and where the last row's buttons are with the list at
/// its end (as they were when every row was drawn).
const STEP: f32 = 44.0;
const LAST: f32 = 770.0;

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
fn card446_an_answer_from_an_earlier_visit_is_dropped() {
    let (s, now, mut d) = world();
    now.set(Now::Holds);
    open(&mut d, View::Bin);
    now.set(Now::Answers);
    open(&mut d, View::Recent);
    open(&mut d, View::Bin);
    assert_eq!(rows(&d), MINE);
    let old = json!([row("ada", "Long gone.txt", "ada", 1796900000)]);
    assert_eq!(s.answer_held("api/bin", |_| Reply::Json(200, old.clone())), 1);
    d.frames(4);
    assert_eq!(rows(&d), MINE, "a list asked for earlier never replaces a newer one");
}

/// A Bin on a slow server folder: wishes to read it again wait for the read that is out, so its
/// answer is shown however often the page asks.
#[test]
fn card446_a_slow_bin_is_read_once_at_a_time_and_still_shows() {
    let (s, now, mut d) = world();
    now.set(Now::Holds);
    let before = s.sent(Method::Get, "api/bin").len();
    let reads = |s: &FakeServer| s.sent(Method::Get, "api/bin").len() - before;
    open(&mut d, View::Bin);
    let ctx = d.h.ctx.clone();
    for _ in 0..3 {
        d.home_mut().load_bin(&ctx);
        d.frames(2);
    }
    assert_eq!(reads(&s), 1, "one read out");
    s.answer_held("api/bin", |_| Reply::Json(200, mine()));
    d.frames(3);
    assert_eq!(rows(&d), MINE);
    assert_eq!(reads(&s), 2, "then once more for all the wishes");
    s.answer_held("api/bin", |_| Reply::Json(200, json!([])));
    d.frames(3);
    assert_eq!(rows(&d), [""; 0]);
    assert_eq!(reads(&s), 2);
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
    assert!(d.home().purge.confirm.is_some());
    d.home_mut().go_back();
    d.frames(4);
    assert_eq!(rows(&d), TEAM);
    assert!(d.home().purge.confirm.is_none(), "it asked about my Bin");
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
    // The server compares these with what is in the Bin now, and refuses another file.
    assert_eq!((sent[0].query("expect"), sent[0].query("deleted")), (some("%2Btp01%2FMoney%2FBudget.xlsx"), some("1796921800")));
}

/// Empty bin tells the server what was on show: the newest row's time and a mark of the rows.
#[test]
fn card446_empty_bin_sends_what_was_shown() {
    let mut marks = vec![];
    for (view, drive, newest) in [(View::Bin, None, "1796921719"), (drive_bin(), Some("tp01"), "1796921800")] {
        let (s, _, mut d) = world();
        open(&mut d, view);
        d.click("Empty bin");
        d.frames(3);
        assert!(click_target(&mut d, "bin_purge:ok"));
        let sent = s.sent(Method::Delete, "api/bin");
        assert_eq!(sent.len(), 1);
        let q = |k: &str| sent[0].query(k);
        assert_eq!((q("drive").as_deref(), q("newest").as_deref(), q("name")), (drive, Some(newest), None));
        marks.push(q("shown").expect("a mark of the rows shown"));
    }
    assert_ne!(marks[0], marks[1]);
}

/// She read "2 items"; another file comes in before her Yes: it is asked again, with 3.
#[test]
fn card446_the_question_closes_when_the_list_changes() {
    let (s, _, mut d) = world();
    open(&mut d, View::Bin);
    d.click("Empty bin");
    d.frames(3);
    d.expect_text("2 items will be gone.");
    let ctx = d.h.ctx.clone();
    d.home_mut().load_bin(&ctx);
    d.frames(3);
    d.expect_text("2 items will be gone.");
    let more = json!([row("ada", "New.txt", "ada", 1796921999), mine()[0], mine()[1]]);
    s.on(Method::Get, "api/bin", more);
    d.home_mut().load_bin(&ctx);
    d.frames(3);
    d.expect_no_text("will be gone.");
    assert!(s.sent(Method::Delete, "api/bin").is_empty());
    d.click("Empty bin");
    d.frames(3);
    d.expect_text("3 items will be gone.");
}

/// Drive's own Back button changes the page while the frame is drawn, before the list is synced.
#[test]
fn card446_not_even_the_first_frame_calls_the_other_bin_empty() {
    let (s, now, mut d) = world();
    open(&mut d, drive_bin());
    open(&mut d, View::Bin);
    now.set(Now::Holds);
    let back = d.h.get_by_label_contains("Back (").rect().center();
    d.h.event(egui::Event::PointerMoved(back));
    d.h.step();
    for pressed in [true, false] {
        let modifiers = egui::Modifiers::NONE;
        d.h.event(egui::Event::PointerButton { pos: back, button: egui::PointerButton::Primary, pressed, modifiers });
        d.h.step();
        d.expect_no_text(EMPTY);
        d.expect_no_text(&house::bin_meta(0));
    }
    assert_eq!(d.home().view, Some(drive_bin()), "the click went back");
    // The list is still my Bin's here: the next frame syncs it.
    assert!(!d.home().bin_ready() && d.home().bin_rows().is_empty());
    d.frames(2);
    s.answer_held("api/bin", |r| Reply::Json(200, bin_of(r.query("drive"))));
    d.frames(3);
    assert_eq!(rows(&d), TEAM);
}

#[test]
fn card446_a_double_click_on_restore_sends_once() {
    let (s, _, mut d) = world();
    open(&mut d, View::Bin);
    s.on_fn(Method::Post, "api/bin/restore", |_| Reply::Hold);
    for _ in 0..2 {
        assert!(click_target(&mut d, "bin:restore:Budget.xlsx"));
    }
    assert!(click_target(&mut d, "bin:restore:Diary.txt"));
    let names: Vec<_> = s.sent(Method::Post, "api/bin/restore").iter().filter_map(|r| r.query("name")).collect();
    assert_eq!(names, ["Budget.xlsx", "Diary.txt"]);
    // Refused: it can be tried again.
    s.answer_held("api/bin/restore", |_| Reply::Json(409, json!({"error": "The folder is gone."})));
    d.frames(3);
    assert!(click_target(&mut d, "bin:restore:Budget.xlsx"));
    assert_eq!(s.sent(Method::Post, "api/bin/restore").len(), 3);
}

#[test]
fn card446_the_question_fits_with_a_very_long_drive_name() {
    let (_, _, mut d) = world();
    for name in ["Plans ".repeat(33), "P".repeat(200)] {
        d.home_mut().drv.drives.as_mut().unwrap()[0].name = name;
        open(&mut d, drive_bin());
        for ask in ["Empty bin", "bin:purge:Plan.txt"] {
            if ask == "Empty bin" {
                d.click(ask);
                d.frames(3);
            } else {
                assert!(click_target(&mut d, ask));
            }
            let t = house::targets(&d.h.ctx);
            for b in ["bin_purge:cancel", "bin_purge:ok"] {
                let (x, y) = (t[b][0].as_f64().unwrap(), t[b][1].as_f64().unwrap());
                assert!((400.0..900.0).contains(&x) && (0.0..790.0).contains(&y), "{ask} {b} at {x},{y}");
            }
            assert!(click_target(&mut d, "bin_purge:cancel"));
        }
    }
}

/// The server refused (something changed in the Bin): the reason shows and the list is read again.
#[test]
fn card446_a_refusal_says_why_and_reads_the_bin_again() {
    const WHY: &str = "The Bin has changed since you opened it, so nothing was deleted.";
    for button in ["bin:restore:Budget.xlsx", "bin:purge:Budget.xlsx"] {
        let (s, _, mut d) = world();
        open(&mut d, View::Bin);
        s.on_fn(Method::Delete, "api/bin", |_| Reply::Json(409, json!({"error": WHY})));
        s.on_fn(Method::Post, "api/bin/restore", |_| Reply::Json(409, json!({"error": WHY})));
        let reads = s.sent(Method::Get, "api/bin").len();
        s.on(Method::Get, "api/bin", json!([row("ada", "Diary.txt", "ada", 1796921700)]));
        assert!(click_target(&mut d, button));
        click_target(&mut d, "bin_purge:ok");
        d.frames(3);
        d.expect_text(WHY);
        assert_eq!(s.sent(Method::Get, "api/bin").len(), reads + 1, "{button}");
        assert_eq!(rows(&d), ["Diary.txt"], "{button}");
    }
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
        assert!(d.home().purge.confirm.is_none());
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

/// A read that hangs is told, with Try again; its answer still counts if it comes after all.
#[test]
fn card446_a_bin_that_never_answers_says_so() {
    let (s, now, mut d) = world();
    now.set(Now::Holds);
    open(&mut d, View::Bin);
    d.home_mut().age_bin_read(59_000.0);
    d.frames(2);
    d.expect_no_text("Try again");
    d.home_mut().age_bin_read(2_000.0);
    d.frames(2);
    d.expect_text("answer in time.");
    d.expect_no_text(EMPTY);
    s.answer_held("api/bin", |_| Reply::Json(200, mine()));
    d.frames(3);
    assert_eq!(rows(&d), MINE);
}

/// Search on a page, pick a result, then erase the words: the file is no longer on the screen, so
/// Delete must not take it.
#[test]
fn card446_clearing_the_search_lets_go_of_what_is_no_longer_shown() {
    let s = FakeServer::new();
    let file = |id: &str, name: &str, folder: &str| json!({"changed_by": "ada", "folder": folder, "id": id, "modified": 1796921719, "name": name, "owner": "ada", "role": "owner", "shared": false, "size": 4, "starred": false, "version": "18eff2c8a4eef00b-4"});
    s.on(
        Method::Get,
        "api/files",
        json!({"admin": true, "extra_folders": [], "files": [file("f1", "Letter.txt", "ada"), file("f2", "Lecture.txt", "ada/Work")],
            "folder_info": {}, "folders": ["ada", "ada/Work"], "moving": {}, "people": [],
            "shared": {"files": [], "folders": [], "roles": {}}, "space": "ada"}),
    );
    s.on(Method::Get, "api/bin", mine());
    let all = [super::Item::File("f1".into()), super::Item::File("f2".into())];
    for (view, kept) in [(View::Bin, vec![]), (View::Mine("ada".into()), vec![all[0].clone()])] {
        let mut d = Driver::drive(&s);
        open(&mut d, view.clone());
        d.home_mut().finder.search = "le".into();
        d.frames(3);
        d.home_mut().selected = all.to_vec();
        d.frames(3);
        assert_eq!(d.home().selected, all, "both are on the results page");
        d.home_mut().finder.search.clear();
        d.key(egui::Key::Delete);
        d.frames(3);
        let sent: Vec<_> = s.writes().iter().filter(|r| r.method == Method::Delete).map(|r| r.url.clone()).collect();
        assert_eq!(sent.len(), kept.len(), "{view:?}: only what is on the screen goes: {sent:?}");
        assert!(sent.iter().all(|u| u.contains("f1")), "{view:?}: {sent:?}");
    }
}

#[test]
fn card446_a_bin_page_says_once_how_long_things_stay() {
    let (_, _, mut d) = world();
    for v in [View::Bin, drive_bin()] {
        open(&mut d, v.clone());
        assert_eq!(d.h.query_all_by_label_contains("30 days").count(), 1, "{v:?}");
    }
    d.expect_text("Managers and Editors can restore");
}

/// Card 348 H3c: the question goes at the moment the page or the Bin changes, before any frame.
#[test]
fn card348_the_delete_question_closes_at_once_when_the_page_or_the_bin_changes() {
    let (_, _, mut d) = world();
    open(&mut d, View::Bin);
    d.home_mut().open_purge(None);
    assert!(d.home().purge.confirm.is_some());
    d.home_mut().navigate(View::Recent);
    assert!(d.home().purge.confirm.is_none(), "another page");
    open(&mut d, View::Bin);
    d.home_mut().open_purge(None);
    let ctx = d.h.ctx.clone();
    d.home_mut().load_bin(&ctx);
    assert!(d.home().purge.confirm.is_some(), "the same Bin read again leaves it open");
    d.home_mut().view = Some(drive_bin());
    d.home_mut().load_bin(&ctx);
    assert!(d.home().purge.confirm.is_none(), "another Bin");
}

/// Card 350: `n` rows as the server lists them, newest first: "f0000.txt" is the top one.
fn many(n: usize) -> Vec<Value> {
    (0..n).map(|i| row("ada", &format!("f{i:04}.txt"), "ada", 1796921719 - i as i64)).collect()
}

/// My Bin open with `n` rows.
fn long_bin(n: usize) -> (Rc<FakeServer>, Driver) {
    let (s, _, mut d) = world();
    s.on(Method::Get, "api/bin", json!(many(n)));
    s.on(Method::Post, "api/bin/restore", json!({}));
    s.on(Method::Delete, "api/bin", json!({}));
    open(&mut d, View::Bin);
    (s, d)
}

/// Where a named button is (its middle).
fn at(d: &Driver, name: &str) -> egui::Pos2 {
    let t = house::targets(&d.h.ctx);
    let c = t.get(name).unwrap_or_else(|| panic!("{name} is not drawn"));
    egui::pos2(c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32)
}

fn wheel(d: &mut Driver, y: f32) {
    d.h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, y),
        modifiers: Default::default(),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
    });
}

/// Turns the wheel over the list by `y` in all and lets it come to rest.
fn scroll(d: &mut Driver, y: f32) {
    d.h.event(egui::Event::PointerMoved(egui::pos2(700.0, 500.0)));
    d.frames(1);
    wheel(d, y);
    d.frames(40);
}

/// The distance between two rows: every row drawn sits a whole number of them from every other.
fn step_of(d: &Driver) -> f32 {
    let drawn = rows(d);
    let t = house::targets(&d.h.ctx);
    let nr = |n: &str| n[1..5].parse::<usize>().unwrap() as f32;
    let y = |n: &str| t[&format!("bin:restore:{n}")][1].as_f64().unwrap() as f32;
    let step = y(&drawn[1]) - y(&drawn[0]);
    for n in &drawn {
        let want = y(&drawn[0]) + (nr(n) - nr(&drawn[0])) * step;
        assert!((y(n) - want).abs() < 0.1, "{n} is at {} and not {want}", y(n));
    }
    step
}

/// Only the rows on screen are drawn, and the last of 5,000 can be reached, restored and deleted.
/// Empty bin still speaks for the whole list, not for the rows drawn.
#[test]
fn the_bin_draws_only_visible_rows() {
    let (s, mut d) = long_bin(5000);
    let drawn = rows(&d);
    assert_eq!(drawn[0], "f0000.txt");
    assert!(drawn.len() < 100, "{} rows drawn", drawn.len());
    scroll(&mut d, -1e6);
    let drawn = rows(&d);
    assert!(drawn.len() > 10 && drawn.len() < 100, "{} rows drawn at the end", drawn.len());
    assert_eq!(drawn.last().unwrap(), "f4999.txt");
    assert!(click_target(&mut d, "bin:purge:f4999.txt"));
    d.expect_text("\u{201c}f4999.txt\u{201d} will be gone from your bin. This can't be undone.");
    assert!(click_target(&mut d, "bin_purge:ok"));
    let sent = s.sent(Method::Delete, "api/bin");
    assert_eq!((sent.len(), sent[0].query("name").as_deref()), (1, Some("f4999.txt")));
    assert!(click_target(&mut d, "bin:restore:f4999.txt"));
    let sent = s.sent(Method::Post, "api/bin/restore");
    assert_eq!((sent.len(), sent[0].query("name").as_deref()), (1, Some("f4999.txt")));
    d.click("Empty bin");
    d.frames(3);
    d.expect_text("5000 items will be gone.");
    assert!(click_target(&mut d, "bin_purge:ok"));
    let sent = s.sent(Method::Delete, "api/bin");
    let all: Vec<_> = (0..5000).map(|i| (format!("f{i:04}.txt"), format!("ada/f{i:04}.txt"), 1796921719 - i)).collect();
    let mark = starbase_api::bin_mark(all.iter().map(|(n, o, t)| (n.as_str(), o.as_str(), *t)));
    assert_eq!((sent.len(), sent[1].query("shown")), (2, Some(mark.to_string())), "the mark of all 5,000 rows");
}

/// The page is as tall as before and every row is where it was: top, middle, end, short lists.
#[test]
fn card350_the_bins_rows_are_where_they_were() {
    let (_, d) = long_bin(2);
    let top = at(&d, "bin:restore:f0000.txt").y;
    let step = step_of(&d);
    assert_eq!(step, STEP);
    for n in [200, 5000] {
        let (_, mut d) = long_bin(n);
        assert_eq!(at(&d, "bin:restore:f0000.txt").y, top);
        assert_eq!(step_of(&d), step);
        scroll(&mut d, -(100.0 * step));
        assert!((at(&d, "bin:restore:f0100.txt").y - top).abs() < 0.1, "100 rows down");
        assert_eq!(step_of(&d), step);
        scroll(&mut d, -1e6);
        let last = at(&d, &format!("bin:restore:f{:04}.txt", n - 1)).y;
        assert!((last - LAST).abs() < 0.1, "the last of {n} is at {last}");
        assert_eq!(step_of(&d), step);
        scroll(&mut d, 1e6);
        assert_eq!(at(&d, "bin:restore:f0000.txt").y, top);
    }
}

/// A row restored in the middle: the next one takes its place, the page doesn't jump. Restored at
/// the end: the list ends one row earlier.
#[test]
fn card350_the_bin_stays_where_it_is_after_a_restore() {
    let (s, mut d) = long_bin(300);
    scroll(&mut d, -(100.0 * STEP));
    let mut left = many(300);
    for (gone, next) in [(105, "f0106.txt"), (298, "f0298.txt")] {
        if gone == 298 {
            scroll(&mut d, -1e6);
        }
        let name = left[gone]["name"].as_str().unwrap().to_string();
        let y = at(&d, &format!("bin:restore:{name}")).y;
        left.remove(gone);
        s.on(Method::Get, "api/bin", json!(left));
        assert!(click_target(&mut d, &format!("bin:restore:{name}")));
        d.frames(6);
        assert!(!rows(&d).contains(&name), "{name} is gone");
        assert!((at(&d, &format!("bin:restore:{next}")).y - y).abs() < 0.1, "{next} is where {name} was");
    }
}

/// The button is pressed on one row and the list moves before it is let go: the question is about
/// the row that was pressed, never the one that is under the pointer now.
#[test]
fn card350_a_press_counts_for_the_row_that_was_pressed() {
    for moved in [false, true] {
        let (_, mut d) = long_bin(300);
        scroll(&mut d, -(100.0 * STEP));
        d.h.ctx.options_mut(|o| o.input_options.max_click_duration = 60.0);
        let p = at(&d, "bin:purge:f0105.txt");
        d.h.event(egui::Event::PointerMoved(p));
        d.frames(2);
        let mut button = |d: &mut Driver, pressed| {
            d.h.event(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            d.frames(1);
        };
        button(&mut d, true);
        if moved {
            wheel(&mut d, -5.0 * STEP);
        }
        d.frames(30);
        let under = if moved { "bin:purge:f0110.txt" } else { "bin:purge:f0105.txt" };
        assert!((at(&d, under).y - p.y).abs() < 0.1, "{under} is under the pointer");
        button(&mut d, false);
        d.frames(2);
        assert_eq!(d.home().purge_state(), Some("f0105.txt"), "moved: {moved}");
    }
}

/// Not a check: time per frame of a Bin with 5,000 rows (run by hand, before and after a change).
#[test]
#[ignore = "a measurement"]
fn card350_measure_the_bin() {
    let (_, mut d) = long_bin(5000);
    let mut ms: Vec<f64> = (0..60)
        .map(|_| {
            let t = std::time::Instant::now();
            d.frames(1);
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    println!("MEASURE bin rows={} median={:.3} q1={:.3} q3={:.3} ms", rows(&d).len(), ms[30], ms[15], ms[45]);
}
