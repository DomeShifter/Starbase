//! Card 704: Drive tells the server's owner that backups have stopped: the words, who is told, when
//! the server is asked, and where the button goes.

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::{Value, json};

use super::driver::{Driver, FakeServer, Reply};
use super::grouping::{TEST_NOW, TEST_ZONE};
use crate::store::Method;

const ROUTE: &str = "api/backup/notice";
/// 27 December 2026, 12:00 in UTC.
const NOW: i64 = 1_798_372_800;
/// 13 December 2026, 23:30 in UTC.
const LAST_GOOD: i64 = 1_797_204_600;
const HOUR: i64 = 3600;

/// The file list of somebody signed in (`owner`: of the server), with one folder shared to view.
fn list(owner: bool) -> Value {
    let info = |id: &str, by: &str, role: &str| json!({"id": id, "owner": by, "role": role, "shared": false, "starred": false});
    json!({"files": [], "folders": ["ada", "~d2/Plans"], "admin": owner, "space": "ada", "moving": {}, "extra_folders": [],
        "folder_info": {"ada": info("a", "ada", "owner"), "~d2/Plans": info("p", "bo", "view")},
        "people": [{"username": "bo", "name": "Bo"}],
        "shared": {"folders": ["~d2/Plans"], "files": [], "roles": {"~d2/Plans": "view"}}})
}

/// A server that answers the question with what the cell holds, at `NOW`, an hour ahead of UTC.
fn server(owner: bool, notice: Value) -> (Rc<FakeServer>, Rc<RefCell<Reply>>) {
    TEST_NOW.set(Some(NOW));
    TEST_ZONE.set(Some(|_| HOUR));
    let s = FakeServer::new();
    s.on(Method::Get, "api/files", list(owner));
    let says = Rc::new(RefCell::new(Reply::Json(200, json!({ "notice": notice }))));
    let now = says.clone();
    s.on_fn(Method::Get, ROUTE, move |_| match &*now.borrow() {
        Reply::Json(status, body) => Reply::Json(*status, body.clone()),
        _ => Reply::Fail("no answer".into()),
    });
    (s, says)
}

fn full() -> Value {
    json!({"last_ok": LAST_GOOD, "never": false, "reason": "The backup disk is full."})
}

fn asked(s: &FakeServer) -> usize {
    s.sent(Method::Get, ROUTE).len()
}

/// The moment is `after` seconds past `NOW`, and Drive is drawn.
fn later(d: &mut Driver, after: i64) {
    TEST_NOW.set(Some(NOW + after));
    d.frames(3);
}

#[test]
fn the_owner_reads_since_when_and_why() {
    let d = Driver::drive(&server(true, full()).0);
    // Half past midnight on the 14th where the person is.
    d.expect_text("Backups stopped. The last good one is from 14 December. The backup disk is full.");
}

#[test]
fn a_date_in_another_year_has_its_year() {
    let mut old = full();
    old["last_ok"] = json!(LAST_GOOD - 365 * 24 * HOUR);
    let d = Driver::drive(&server(true, old).0);
    d.expect_text("The last good one is from 14 December 2025.");
}

#[test]
fn no_good_backup_yet_is_said_so() {
    let d = Driver::drive(&server(true, json!({"last_ok": null, "never": true, "reason": "The backup disk is full."})).0);
    d.expect_text("Backups don\u{2019}t work. There is no good one yet. The backup disk is full.");
}

#[test]
fn an_unknown_date_is_left_out() {
    let d = Driver::drive(&server(true, json!({"last_ok": null, "never": false, "reason": "The settings can't be read."})).0);
    d.expect_text("Backups stopped. The settings can't be read.");
}

/// It may be a big one that works, or one that hangs: the words fit both.
#[test]
fn a_backup_that_goes_on_for_days_is_not_said_to_have_stopped() {
    // 26 December 2026, 23:30 in UTC.
    let since = LAST_GOOD + 13 * 24 * HOUR;
    let d = Driver::drive(&server(true, json!({"last_ok": LAST_GOOD, "never": false, "running": since})).0);
    d.expect_text("The backup that started on 27 December is still running. The last good one is from 14 December.");
    d.expect_no_text("stopped");
    let d = Driver::drive(&server(true, json!({"last_ok": null, "never": true, "running": since})).0);
    d.expect_text("The first backup is still running, since 27 December.");
    d.expect_no_text("work");
    let d = Driver::drive(&server(true, json!({"last_ok": null, "never": false, "running": since})).0);
    d.expect_text("The backup that started on 27 December is still running.");
}

#[test]
fn only_the_owner_is_told_and_asks() {
    let (s, _) = server(false, full());
    let d = Driver::drive(&s);
    d.expect_no_text("Backups");
    assert_eq!(asked(&s), 0);
    let (s, _) = server(true, full());
    let d = Driver::drive(&s);
    d.expect_text("Backups stopped.");
    assert_eq!(asked(&s), 1);
}

#[test]
fn it_stands_with_the_note_of_a_view_only_folder() {
    let d = Driver::at_folder(&server(true, full()).0, "~d2/Plans");
    d.expect_text("You can view this folder.");
    d.expect_text("Backups stopped.");
}

#[test]
fn open_settings_opens_the_backups_page() {
    let mut d = Driver::drive(&server(true, full()).0);
    d.click("Open Settings");
    let asked_for = d.h.ctx.data(|m| m.get_temp::<String>(egui::Id::unique("starsheets_account_request")));
    assert_eq!(asked_for.as_deref(), Some("backups"));
}

/// With sign-in off Settings has no Backups page to open.
#[test]
fn without_sign_in_the_line_has_no_button() {
    let (s, _) = server(true, full());
    s.on(Method::Get, "api/files", json!({"files": [], "folders": []}));
    let d = Driver::drive(&s);
    d.expect_text("Backups stopped.");
    d.expect_no_text("Open Settings");
}

#[test]
fn it_goes_within_a_minute_of_backups_working_again() {
    let (s, says) = server(true, full());
    let mut d = Driver::drive(&s);
    *says.borrow_mut() = Reply::Json(200, json!({ "notice": null }));
    later(&mut d, 59);
    d.expect_text("Backups stopped.");
    assert_eq!(asked(&s), 1, "not at every frame");
    later(&mut d, 60);
    d.expect_no_text("Backups");
}

#[test]
fn a_failed_question_takes_nothing_away_and_shows_nothing() {
    let (s, says) = server(true, full());
    let mut d = Driver::drive(&s);
    *says.borrow_mut() = Reply::Json(500, json!({"error": "no"}));
    later(&mut d, 60);
    assert_eq!(asked(&s), 2);
    d.expect_text("Backups stopped.");

    let (s, says) = server(true, Value::Null);
    *says.borrow_mut() = Reply::Json(404, json!({"error": "no"}));
    let mut d = Driver::drive(&s);
    later(&mut d, HOUR);
    d.expect_no_text("Backups");
    assert_eq!(asked(&s), 1, "an older server is not asked over and over");
}

/// The server had trouble for a moment: not silent for six hours.
#[test]
fn a_refused_question_is_asked_again_after_five_minutes() {
    let (s, says) = server(true, Value::Null);
    *says.borrow_mut() = Reply::Json(500, json!({"error": "no"}));
    let mut d = Driver::drive(&s);
    later(&mut d, 299);
    assert_eq!(asked(&s), 1, "not at every frame");
    *says.borrow_mut() = Reply::Json(200, json!({ "notice": full() }));
    later(&mut d, 300);
    assert_eq!(asked(&s), 2);
    d.expect_text("Backups stopped.");
}

/// The connection was gone when Drive asked: every read waits for it (`retrying`), and so does this one.
#[test]
fn a_question_that_got_no_answer_is_answered_once_the_connection_is_back() {
    let (s, says) = server(true, Value::Null);
    *says.borrow_mut() = Reply::Fail("no answer".into());
    let mut d = Driver::drive(&s);
    d.expect_no_text("Backups");
    *says.borrow_mut() = Reply::Json(200, json!({ "notice": full() }));
    d.at_time(60.0);
    d.expect_text("Backups stopped.");
}

#[test]
fn a_page_left_open_asks_again_after_six_hours() {
    let (s, says) = server(true, Value::Null);
    let mut d = Driver::drive(&s);
    *says.borrow_mut() = Reply::Json(200, json!({ "notice": full() }));
    later(&mut d, 6 * HOUR - 1);
    assert_eq!(asked(&s), 1);
    later(&mut d, 6 * HOUR);
    assert_eq!(asked(&s), 2);
    d.expect_text("Backups stopped.");
}

/// The computer's clock was set back a day: the next question must not wait for a day.
#[test]
fn a_clock_set_back_does_not_hold_up_the_question() {
    let (s, _) = server(true, Value::Null);
    let mut d = Driver::drive(&s);
    later(&mut d, -24 * HOUR);
    assert_eq!(asked(&s), 2);
}

/// The disk of the server first: it says why files are missing on this very page.
#[test]
fn a_full_disk_stands_above_stopped_backups() {
    use egui_kittest::kittest::Queryable;
    let (s, _) = server(true, full());
    s.on_fn(Method::Get, "api/files", |_| {
        let mut v = list(true);
        v["disk_full"] = json!(true);
        Reply::Json(200, v)
    });
    let d = Driver::drive(&s);
    let place = |words: &str| d.h.query_by_label_contains(words).unwrap_or_else(|| panic!("{words:?} isn't shown")).rect();
    let (disk, backups) = (place(super::items::DISK_FULL), place("Backups stopped. The last good one is from 14 December."));
    assert!(disk.bottom() < backups.top(), "{disk:?} {backups:?}");
}
