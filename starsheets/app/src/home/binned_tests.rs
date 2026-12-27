//! Card 639: Move to bin in Sheets and in Docs goes to Drive, which says what went to the bin and puts it back
//! with one click. The answers are the real server's.
use std::rc::Rc;

use serde_json::json;
use starbase_design::drive::Binned;

use super::driver::{Driver, FakeServer, Reply};
use crate::store::Method;

fn server(folders: &[&str]) -> Rc<FakeServer> {
    let s = FakeServer::new();
    s.on(
        Method::Get,
        "api/files",
        json!({"admin": false, "extra_folders": [], "folders": folders, "moving": {}, "space": "ada", "files": [],
            "folder_info": {}, "people": [{"colour": "#C2185B", "name": "Ada", "username": "ada"}],
            "shared": {"files": [], "folders": [], "roles": {}}}),
    );
    s.on(Method::Post, "api/bin/restore", json!({"ok": true}));
    s
}

fn plan(original: &str, space: &str) -> Binned {
    Binned { id: "f7".into(), bin: "Plan (2).xlsx".into(), original: original.into(), space: space.into() }
}

fn restores(s: &FakeServer) -> Vec<String> {
    s.sent(Method::Post, "api/bin/restore").into_iter().map(|r| r.url).collect()
}

const SAID: &str = "\u{201c}Plan.xlsx\u{201d} moved to bin";

#[test]
fn drive_says_what_went_to_the_bin_and_one_click_puts_it_back() {
    let s = server(&["ada", "ada/Trips"]);
    s.with_binned(plan("ada/Trips/Plan.xlsx", "ada"));
    let mut d = Driver::drive(&s);
    assert_eq!(d.home().note_text(), Some(SAID));
    assert_eq!(restores(&s), Vec::<String>::new(), "nothing by itself");
    use egui_kittest::kittest::Queryable;
    d.h.get_by_label("Undo").click();
    d.frames(4);
    assert_eq!(restores(&s), ["api/bin/restore?name=Plan%20(2).xlsx&expect=ada%2FTrips%2FPlan.xlsx&exact=1"]);
    d.frames(4);
    assert_eq!(restores(&s).len(), 1);
    assert_ne!(d.home().note_text(), Some(SAID));
}

/// Out of somebody else's Drive the server may refuse to put it back: no Undo to press, and nothing claimed. The
/// places are those the real server names, for a file shared by itself and one in a shared folder.
#[test]
fn a_file_of_somebody_else_has_no_undo() {
    use egui_kittest::kittest::Queryable;
    for place in ["Plan.xlsx", "~c1/Plan.xlsx", "~d1/Trips/Plan.xlsx"] {
        let s = server(&["ada"]);
        s.with_binned(plan(place, "ben"));
        let mut d = Driver::drive(&s);
        assert_eq!(d.home().note_text(), Some(SAID), "{place}");
        assert!(d.h.query_by_label("Undo").is_none(), "{place}");
        d.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        d.frames(4);
        assert_eq!(restores(&s), Vec::<String>::new(), "{place}");
    }
}

/// A server without accounts has one Drive and one Bin.
#[test]
fn without_accounts_it_comes_back() {
    let s = server(&["Trips"]);
    s.with_binned(plan("Trips/Plan.xlsx", ""));
    let mut d = Driver::drive(&s);
    d.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    d.frames(4);
    assert_eq!(restores(&s).len(), 1);
}

/// Sheets goes to Drive's front page: the file's own folder opens, as after Docs. An address that names one wins.
#[test]
fn the_files_folder_is_shown() {
    for (dir, original, space, want) in [
        (None, "ada/Trips/Plan.xlsx", "ada", "ada/Trips"),
        (None, "ada/Plan.xlsx", "ada", "ada"),
        (Some("ada/Work"), "ada/Trips/Plan.xlsx", "ada", "ada/Work"),
        (None, "~x1/Plan.xlsx", "ben", "ada"),
    ] {
        let s = server(&["ada", "ada/Trips", "ada/Work"]);
        if let Some(dir) = dir {
            s.with_start_dir(dir);
        }
        s.with_binned(plan(original, space));
        let d = Driver::drive(&s);
        assert_eq!(d.home().view, Some(super::View::Mine(want.into())), "{original}, {dir:?}");
    }
}

/// The list can be late or fail first; the message waits for it and comes once.
#[test]
fn it_is_said_once_when_the_list_is_there() {
    let s = server(&["ada"]);
    s.with_binned(plan("ada/Plan.xlsx", "ada"));
    s.on_fn(Method::Get, "api/files", |_| Reply::Hold);
    let mut d = Driver::drive(&s);
    assert_eq!(d.home().note_text(), None);
    let list = json!({"folders": ["ada"], "space": "ada", "files": [], "people": []});
    s.answer_held("api/files", |_| Reply::Json(200, list.clone()));
    d.frames(4);
    assert_eq!(d.home().note_text(), Some(SAID));
    d.home_mut().undo.note = None;
    let ctx = d.h.ctx.clone();
    d.home_mut().refresh(&ctx);
    d.frames(4);
    s.answer_held("api/files", |_| Reply::Json(200, list.clone()));
    d.frames(4);
    assert_eq!(d.home().note_text(), None, "not again with the next list");
}

#[test]
fn without_its_name_in_the_bin_there_is_no_undo_to_press() {
    use egui_kittest::kittest::Queryable;
    let s = server(&["ada"]);
    s.with_binned(Binned::from_answer("api/files/f7", ""));
    let d = Driver::drive(&s);
    assert_eq!(d.home().note_text(), Some("Moved to bin"));
    assert!(d.h.query_by_label("Undo").is_none());
}

/// "Ada shared ... with you" has the same place, and comes with the same page: it waits until this has gone.
#[test]
fn a_shared_notice_waits_for_the_message() {
    use starbase_design::ui::message_bar;
    let s = server(&["ada"]);
    s.with_binned(plan("~c1/Plan.xlsx", "ben"));
    let mut d = Driver::drive(&s);
    let ctx = d.h.ctx.clone();
    let list = json!({"notices": [{"item": "folder", "key": "d2", "name": "Plans", "by": "Ben", "role": "edit", "at": 1}]});
    d.home_mut().accounts = true;
    d.home_mut().share_notices_arrived(&ctx, Some(starbase_design::ui::share_notice::parse(&list)));
    d.frames(4);
    assert_eq!(d.home().note_text(), Some(SAID));
    assert!(message_bar::current(&ctx).is_none(), "one message at a time");
    d.home_mut().undo.note = None;
    d.frames(4);
    assert_eq!(message_bar::current(&ctx).map(|m| m.text).as_deref(), Some("Ben shared Plans with you"));
    d.home_mut().binned = Some(plan("~c1/Plan.xlsx", "ben"));
    d.home_mut().say_binned(&ctx);
    d.frames(2);
    assert!(message_bar::current(&ctx).is_none(), "also when the notice was there first");
}

/// The same for every message a page draws itself, and for both notices. Waiting doesn't keep the page drawing.
#[test]
fn both_notices_wait_for_any_message_of_the_page() {
    use starbase_design::ui::message_bar;
    let share = json!({"notices": [{"item": "folder", "key": "d2", "name": "Plans", "by": "Ben", "role": "edit", "at": 1}]});
    for failed_move in [true, false] {
        for drive in [true, false] {
            let s = server(&["ada"]);
            let mut d = Driver::drive(&s);
            let ctx = d.h.ctx.clone();
            d.home_mut().accounts = true;
            d.frames(4);
            let mut photos = (!failed_move).then(|| starbase_design::ui::Message::new(ctx.input(|i| i.time), "photos", "Kept", Some("Undo")));
            if failed_move {
                let m = starbase_design::ui::Message::new(ctx.input(|i| i.time), "drive", "Not moved", Some("Try again"));
                d.home_mut().big.message = Some((m, Default::default()));
            }
            // Photos' bars all go through this one call.
            let mut frames = |d: &mut Driver, photos: &mut Option<starbase_design::ui::Message>| {
                for _ in 0..4 {
                    if photos.is_some() {
                        let pass = ctx.cumulative_pass_nr();
                        ctx.data_mut(|m| m.insert_temp(egui::Id::unique("starbase_message_bar_own"), pass));
                    }
                    d.frames(1);
                }
            };
            frames(&mut d, &mut photos);
            let calm = ctx.has_requested_repaint();
            if drive {
                d.home_mut().drive_notice_arrived(&ctx, vec![("d9".into(), "Team".into(), "ben".into())]);
            } else {
                d.home_mut().share_notices_arrived(&ctx, Some(starbase_design::ui::share_notice::parse(&share)));
            }
            frames(&mut d, &mut photos);
            let what = format!("failed move: {failed_move}, drive: {drive}");
            assert!(message_bar::current(&ctx).is_none(), "{what}: it waits");
            assert_eq!(ctx.has_requested_repaint(), calm, "{what}: without drawing all the time");
            d.home_mut().big.message = None;
            photos = None;
            frames(&mut d, &mut photos);
            let said = message_bar::current(&ctx).map(|m| m.text).unwrap_or_default();
            assert!(said.contains(if drive { "Team" } else { "Plans" }), "{what}: {said:?}");
        }
    }
}

/// The page opens with it, and on a slow computer it stands still for seconds meanwhile: that takes nothing off the
/// time to read it.
#[test]
fn a_page_that_stands_still_takes_nothing_off_its_time() {
    let s = server(&["ada"]);
    let mut d = Driver::drive(&s);
    let ctx = d.h.ctx.clone();
    let mut now = ctx.input(|i| i.time);
    d.home_mut().binned = Some(plan("~c1/Plan.xlsx", "ben"));
    d.home_mut().say_binned(&ctx);
    let mut read = 0.0;
    for (n, still) in [0.1, 5.0, 0.2, 3.0].into_iter().chain([0.2; 40]).enumerate() {
        now += still;
        d.h.input_mut().time = Some(now);
        d.h.step();
        if d.home().note_text().is_none() {
            break;
        }
        assert!(n < 40, "not for ever");
        read += if still < 1.0 { still } else { 0.0 };
    }
    assert!((3.2..4.5).contains(&read), "{read} s to read it");
}
