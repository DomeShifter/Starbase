//! Card 310 slice 3: the shared Move to… flow, one test per "Done when" line (a)-(d), light and
//! dark, driven like a host: every `Browse` is answered at once from the host's folder list.

use super::folder_browse::Place;
use super::move_file::*;
use super::*;
use egui::{Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

const LOOKS: [&Look; 2] = [&Look::LIGHT, &Look::DARK];

fn no_icon(_: &str, _: Color32) -> Option<egui::Image<'static>> {
    None
}

fn click(h: &mut Harness<'_, impl Sized>, at: Pos2) {
    h.event(egui::Event::PointerMoved(at));
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.step();
    }
}

struct T {
    flow: MoveFlow,
    look: &'static Look,
    /// The host's folder list, or the error loading it.
    folders: Result<Vec<MoveFolder>, String>,
    events: Vec<MoveEvent>,
    targets: Vec<(String, egui::Rect)>,
}

impl T {
    fn answer(&mut self) {
        let current = self.flow.current.clone();
        match &self.folders {
            Ok(list) => self.flow.answer(Ok(list), |_| true, |full| full == current),
            Err(e) => self.flow.answer(Err(e), |_| true, |_| false),
        }
    }
    fn target(&self, name: &str) -> egui::Rect {
        self.targets.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no target {name}: {:?}", self.targets)).1
    }
    fn uses(&self) -> Vec<(String, Option<String>)> {
        self.events.iter().filter_map(|e| if let MoveEvent::Use { to, owner } = e { Some((to.clone(), owner.clone())) } else { None }).collect()
    }
}

fn frame(ctx: &egui::Context, t: &mut T) {
    let (ev, targets) = t.flow.ui(ctx, t.look, true, &no_icon);
    t.targets = targets;
    if ev == Some(MoveEvent::Browse) {
        t.answer();
    }
    t.events.extend(ev);
}

fn folder(path: &str, owner: &str, role: &str) -> MoveFolder {
    MoveFolder { path: path.into(), owner: owner.into(), role: role.into(), shared: false }
}

fn places() -> Vec<Place> {
    vec![Place { id: "ada".into(), label: "My files".into() }, Place { id: "~7/Holiday".into(), label: "Holiday (shared by Ann)".into() }]
}

fn list() -> Vec<MoveFolder> {
    vec![
        folder("ada", "ada", "owner"),
        folder("ada/Work", "ada", "owner"),
        folder("ada/Work/2026", "ada", "owner"),
        folder("ada/Archive", "ada", "owner"),
        // Ann's folder shared with ada: stand-in paths (card 252), owned by ann.
        folder("~7/Holiday", "ann", "editor"),
        folder("~7/Holiday/Day1", "ann", "editor"),
        folder("~7/Holiday/Plans", "ann", "viewer"),
    ]
}

fn harness(look: &'static Look, here: &str, owners: &[&str], folders: Result<Vec<MoveFolder>, String>) -> Harness<'static, T> {
    let mut flow = MoveFlow::new("\u{201c}Budget\u{201d}", true, "drive:move", places(), here);
    flow.owners = owners.iter().map(|o| o.to_string()).collect();
    let mut t = T { flow, look, folders, events: Vec::new(), targets: Vec::new() };
    t.answer();
    let mut h = Harness::builder().with_size(vec2(1000.0, 800.0)).build_ui_state(|ui, t: &mut T| frame(&ui.ctx().clone(), t), t);
    h.run();
    h
}

/// (a) It opens one level above the file's folder, which is a greyed row "Current location";
/// "Now in:" names the file's own folder (the mockup).
#[test]
fn opens_with_the_current_location_row() {
    for look in LOOKS {
        let mut h = harness(look, "ada/Work/2026", &["ada"], Ok(list()));
        assert!(h.query_by_label("Now in: My files \u{203a} Work \u{203a} 2026").is_some(), "Now in line");
        assert!(h.query_by_label("Move \u{201c}Budget\u{201d}").is_some(), "title");
        let t = h.state();
        assert_eq!((t.flow.pick.place_id(), t.flow.pick.at().as_str()), ("ada", "Work"), "looking at the folder above");
        assert!(h.query_by_label("2026").is_some(), "the file's folder is listed");
        assert!(h.query_by_label("Current location").is_some(), "marked Current location");
        assert!(h.query_by_label("Archive").is_none(), "a folder beside Work is not");
        let rows = t.flow.rows();
        assert_eq!(rows.iter().filter(|r| r.current).map(|r| r.name.as_str()).collect::<Vec<_>>(), ["2026"], "only it is current");
        // Work itself is a fine place to move to; inside the current folder Move here is off.
        assert_eq!(t.flow.pick.here_blocked, None);
        let row = t.target("drive:move:row:2026");
        click(&mut h, row.center());
        h.run();
        assert_eq!(h.state().flow.pick.here_blocked.as_deref(), Some(ALREADY_HERE));
    }
}

/// "+ New folder" makes a folder inside the folder shown, picks it, and Move here moves into it.
#[test]
fn new_folder_is_made_picked_and_move_here_goes_into_it() {
    for look in LOOKS {
        let mut h = harness(look, "ada/Work/2026", &["ada"], Ok(list()));
        assert!(h.query_by_label("New folder").is_none(), "not there yet");
        let nf = h.state().target("drive:move:new-folder");
        click(&mut h, nf.center());
        assert_eq!(h.state().events.last(), Some(&MoveEvent::NewFolder { parent: "ada/Work".into() }), "asks the host to make it in Work");
        // The host makes it and answers the next list; the flow picks it.
        let t = h.state_mut();
        t.folders.as_mut().unwrap().push(folder("ada/Work/New folder", "ada", "owner"));
        t.flow.select_when_listed("ada/Work/New folder".into());
        t.answer();
        h.run();
        assert!(h.query_by_label("New folder").is_some(), "the new folder is listed");
        assert_eq!(h.state().flow.selected.as_deref(), Some("ada/Work/New folder"));
        assert!(h.state().flow.rows().iter().any(|r| r.name == "New folder" && r.picked), "its row is picked");
        let main = h.state().target("drive:move:main");
        click(&mut h, main.center());
        assert_eq!(h.state().uses(), vec![("ada/Work/New folder".to_string(), None)], "Move here goes into the new folder");
    }
}

/// "+ New folder" is not offered in a folder you can only view, nor when the list failed.
#[test]
fn new_folder_is_not_offered_where_it_cannot_work() {
    for look in LOOKS {
        let h = harness(look, "ada/Work/2026", &["ada"], Err("offline".into()));
        assert!(h.query_by_label("+ New folder").is_none(), "no New folder after a load error");
        let mut h = harness(look, "~7/Holiday", &["ann"], Ok(list()));
        assert!(h.query_by_label("+ New folder").is_some(), "offered in a folder you can change");
        let row = h.state().target("drive:move:row:Plans");
        click(&mut h, row.center());
        h.run();
        assert!(h.query_by_label("+ New folder").is_none(), "not inside a view-only folder");
    }
}

/// (b) A view-only folder row is greyed with "You can only view this folder".
#[test]
fn view_only_folder_is_greyed_with_the_reason() {
    for look in LOOKS {
        let mut h = harness(look, "~7/Holiday", &["ann"], Ok(list()));
        assert!(h.query_by_label("Plans").is_some(), "the view-only folder is still listed");
        assert!(h.query_by_label(VIEW_ONLY).is_some(), "its reason shows on the row");
        let rows = h.state().flow.rows();
        let plans = rows.iter().find(|r| r.name == "Plans").unwrap();
        let day1 = rows.iter().find(|r| r.name == "Day1").unwrap();
        assert_eq!(plans.blocked.as_deref(), Some(VIEW_ONLY));
        assert_eq!(day1.blocked, None, "a folder you can change is not greyed");
        // Inside it, Move here stays off.
        let row = h.state().target("drive:move:row:Plans");
        click(&mut h, row.center());
        h.run();
        assert_eq!(h.state().flow.pick.at(), "Plans");
        let main = h.state().target("drive:move:main");
        click(&mut h, main.center());
        assert!(h.state().uses().is_empty(), "no move into a view-only folder: {:?}", h.state().events);
    }
}

/// (c) Stand-in folders of the same owner give no "Change who owns it?"; a different owner does.
#[test]
fn owner_question_only_for_a_real_owner_change() {
    for look in LOOKS {
        // Ann's file inside Ann's share, moved into Day1 (also Ann's): the stand-in "~7" is not an owner.
        let mut h = harness(look, "~7/Holiday", &["ann"], Ok(list()));
        let row = h.state().target("drive:move:row:Day1");
        click(&mut h, row.center());
        h.run();
        let main = h.state().target("drive:move:main");
        click(&mut h, main.center());
        assert_eq!(h.state().uses(), vec![("~7/Holiday/Day1".to_string(), None)], "same owner: no question");

        // The same file moved into ada's own folder: ada would own it.
        let mut h = harness(look, "~7/Holiday", &["ann"], Ok(list()));
        let back = h.state().target("drive:move:back");
        click(&mut h, back.center());
        h.run();
        assert_eq!(h.state().flow.pick.place_id(), "ada", "back from the top of the share goes to My files");
        let row = h.state().target("drive:move:row:Work");
        click(&mut h, row.center());
        h.run();
        let main = h.state().target("drive:move:main");
        click(&mut h, main.center());
        assert!(h.state().uses().is_empty(), "different owner: nothing is sent before the question is answered");
        h.run();
        let q = "Move \u{201c}Budget\u{201d} into ada's folder?";
        assert!(h.query_by_label_contains(OWNER_TITLE).is_some() && h.query_by_label_contains(q).is_some(), "asks Change who owns it?");
        assert_eq!(h.state().flow.owner_asked().as_deref().map(|t| t.starts_with(q)), Some(true), "the hook reads it");
        let yes = h.state().target("drive:move:owner:move");
        click(&mut h, yes.center());
        assert_eq!(h.state().uses(), vec![("ada/Work".to_string(), Some("ada".to_string()))], "Move: sent, with the new owner");
    }
    assert!(owner_question("\u{201c}Budget\u{201d}", "Ann").starts_with("Move \u{201c}Budget\u{201d} into Ann's folder?"));
}

/// Card 310 (data review of slice 4): the owner question lives in the flow, so no app can skip
/// it. A folder owned by someone else asks; Cancel moves nothing and closes; nothing is sent
/// until Move.
#[test]
fn another_owners_folder_asks_and_cancel_moves_nothing() {
    for look in LOOKS {
        // ada's Budget in ada/Work/2026, moved into Ann's shared "Holiday".
        let mut h = harness(look, "ada/Work/2026", &["ada"], Ok(list()));
        // It opens at Work; Back goes to My files, which lists the other places.
        let back = h.state().target("drive:move:back");
        click(&mut h, back.center());
        h.run();
        let row = h.state().target("drive:move:row:Holiday (shared by Ann)");
        click(&mut h, row.center());
        h.run();
        assert_eq!(h.state().flow.pick.place_id(), "~7/Holiday");
        let main = h.state().target("drive:move:main");
        click(&mut h, main.center());
        h.run();
        assert!(h.state().uses().is_empty(), "no move before the answer");
        assert!(
            h.query_by_label_contains("Move \u{201c}Budget\u{201d} into ann's folder? ann will own it").is_some(),
            "the question names the owner"
        );
        let no = h.state().target("drive:move:owner:cancel");
        click(&mut h, no.center());
        h.run();
        assert!(h.state().uses().is_empty(), "Cancel moves nothing");
        assert_eq!(h.state().events.last(), Some(&MoveEvent::Cancel), "Cancel closes the flow");
        assert!(h.state().flow.owner_asked().is_none(), "the question is gone");
    }
}

/// (d) A folder-load error shows "Couldn't load folders", never an empty list.
#[test]
fn load_error_shows_the_message_never_an_empty_list() {
    for look in LOOKS {
        let h = harness(look, "ada/Work/2026", &["ada"], Err("offline".into()));
        assert!(h.query_by_label(LOAD_FAILED).is_some(), "the error shows");
        assert!(h.query_by_label("No folders in here.").is_none(), "never an empty list");
    }
}

/// (d) While the list failed, the flow itself says Move is off (its own guard) and a click on it does nothing.
#[test]
fn load_error_flow_guard_is_set() {
    for look in LOOKS {
        let h = harness(look, "ada/Work/2026", &["ada"], Err("offline".into()));
        assert_eq!(h.state().flow.error.as_deref(), Some(LOAD_FAILED), "the flow's error is set");
    }
}

/// (d) The button guard: Move here sends nothing while the list failed.
#[test]
fn load_error_move_here_sends_nothing() {
    for look in LOOKS {
        let mut h = harness(look, "ada/Work/2026", &["ada"], Err("offline".into()));
        let main = h.state().target("drive:move:main");
        click(&mut h, main.center());
        assert!(h.state().uses().is_empty(), "Move is off: {:?}", h.state().events);
    }
}

/// (d) Try again asks again and shows the folders once they load.
#[test]
fn load_error_try_again_loads() {
    for look in LOOKS {
        let mut h = harness(look, "ada/Work/2026", &["ada"], Err("offline".into()));
        h.state_mut().folders = Ok(list());
        let again = h.state().target("drive:move:retry");
        click(&mut h, again.center());
        h.run();
        assert!(h.query_by_label(LOAD_FAILED).is_none(), "the error is gone");
        assert!(h.query_by_label("2026").is_some(), "the folders show");
    }
}

/// Make "New folder" inside Work and pick it, like the host does.
fn with_new_folder(h: &mut Harness<'static, T>) {
    let nf = h.state().target("drive:move:new-folder");
    click(h, nf.center());
    let t = h.state_mut();
    t.folders.as_mut().unwrap().push(folder("ada/Work/New folder", "ada", "owner"));
    t.flow.select_when_listed("ada/Work/New folder".into());
    t.answer();
    h.run();
    assert_eq!(h.state().flow.selected.as_deref(), Some("ada/Work/New folder"), "picked");
}

/// L2: a search that hides the picked folder clears the pick (Move here must not go where it cannot be seen).
#[test]
fn search_hiding_the_picked_folder_clears_the_pick() {
    for look in LOOKS {
        let mut h = harness(look, "ada/Work/2026", &["ada"], Ok(list()));
        with_new_folder(&mut h);
        h.state_mut().flow.search = "2026".into();
        h.run();
        assert_eq!(h.state().flow.selected, None, "hidden by the search, so not picked");
        let main = h.state().target("drive:move:main");
        click(&mut h, main.center());
        assert_eq!(h.state().uses(), vec![("ada/Work".to_string(), None)], "Move here goes where it is looking, not into the hidden folder");
    }
}

/// L2: a refresh that no longer has the picked folder clears the pick.
#[test]
fn refresh_dropping_the_picked_folder_clears_the_pick() {
    for look in LOOKS {
        let mut h = harness(look, "ada/Work/2026", &["ada"], Ok(list()));
        with_new_folder(&mut h);
        let t = h.state_mut();
        t.folders.as_mut().unwrap().retain(|f| f.path != "ada/Work/New folder");
        t.answer();
        h.run();
        assert_eq!(h.state().flow.selected, None, "the folder is gone, so not picked");
    }
}

/// L1: a picked row that a refresh greys (now view-only) is not picked, and Move here refuses it.
#[test]
fn greyed_picked_row_is_refused() {
    for look in LOOKS {
        let mut h = harness(look, "ada/Work/2026", &["ada"], Ok(list()));
        with_new_folder(&mut h);
        let t = h.state_mut();
        for f in t.folders.as_mut().unwrap().iter_mut().filter(|f| f.path == "ada/Work/New folder") {
            f.role = "viewer".into();
        }
        t.answer();
        h.run();
        assert_eq!(h.state().flow.selected, None, "a view-only folder is not picked");
        assert!(h.state().uses().is_empty());
    }
}

/// Slice 4: with unsaved edits Move reads "Saving first…" and sends nothing.
#[test]
fn saving_first_turns_move_off() {
    for look in LOOKS {
        let mut h = harness(look, "ada/Work/2026", &["ada"], Ok(list()));
        h.state_mut().flow.saving = true;
        h.run();
        assert!(h.query_by_label(SAVING_FIRST).is_some(), "the button says why");
        assert!(h.query_by_label("Move here").is_none());
        let main = h.state().target("drive:move:main");
        click(&mut h, main.center());
        assert!(h.state().uses().is_empty(), "nothing is sent while saving: {:?}", h.state().events);
    }
}
