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
    assert_eq!(restores(&s), ["api/bin/restore?name=Plan%20(2).xlsx&expect=ada%2FTrips%2FPlan.xlsx&exact=1&space=ada"]);
    d.frames(4);
    assert_eq!(restores(&s).len(), 1);
    assert_ne!(d.home().note_text(), Some(SAID));
}

/// Shared by itself: the server would refuse, so there is no Undo to press.
#[test]
fn a_file_shared_by_itself_has_no_undo() {
    let s = server(&["ada"]);
    s.with_binned(plan("~f7/Plan.xlsx", "ben"));
    let mut d = Driver::drive(&s);
    assert!(d.home().note_text().is_some_and(|t| t.ends_with("Only they can put it back.")), "{:?}", d.home().note_text());
    d.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    d.frames(4);
    assert_eq!(restores(&s), Vec::<String>::new());
}

/// An editor's file goes to its owner's Bin; the server lets who binned it take it back, when asked for that Bin.
#[test]
fn a_file_of_somebody_else_comes_back_from_their_bin() {
    let s = server(&["ada"]);
    s.with_binned(plan("~x1/Trips/Plan.xlsx", "ben"));
    let mut d = Driver::drive(&s);
    assert_eq!(d.home().note_text(), Some(SAID));
    d.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    d.frames(4);
    let asked = restores(&s);
    assert!(asked.len() == 1 && asked[0].ends_with("&space=ben"), "{asked:?}");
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
