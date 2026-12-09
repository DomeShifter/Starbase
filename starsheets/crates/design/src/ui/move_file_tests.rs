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
    let (ev, targets) = t.flow.ui(ctx, t.look, false, &no_icon);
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
    vec![
        Place { id: "ada".into(), label: "My files".into() },
        Place { id: "~7/Holiday".into(), label: "Holiday (shared by Ann)".into() },
    ]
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

/// (a) It opens at the file's folder with "Now in: My files › Work".
#[test]
fn opens_at_the_files_folder() {
    for look in LOOKS {
        let h = harness(look, "ada/Work", &["ada"], Ok(list()));
        assert!(h.query_by_label("Now in: My files \u{203a} Work").is_some(), "Now in line");
        assert!(h.query_by_label("Move \u{201c}Budget\u{201d}").is_some(), "title");
        let t = h.state();
        assert_eq!((t.flow.pick.place_id(), t.flow.pick.at().as_str()), ("ada", "Work"), "looking at the file's folder");
        assert!(h.query_by_label("2026").is_some(), "Work's folder 2026 is listed");
        assert!(h.query_by_label("Archive").is_none(), "a folder beside Work is not");
        // In the folder it is in now, Move here is off.
        assert_eq!(t.flow.pick.here_blocked.as_deref(), Some(ALREADY_HERE));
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
        assert_eq!(h.state().uses(), vec![("ada/Work".to_string(), Some("ada".to_string()))], "different owner: asks first");
    }
    assert!(owner_question("\u{201c}Budget\u{201d}", "Ann").starts_with("Move \u{201c}Budget\u{201d} into Ann's folder?"));
}

/// (d) A folder-load error shows "Couldn't load folders" with Move off; Try again asks again.
#[test]
fn load_error_shows_and_move_is_off() {
    for look in LOOKS {
        let mut h = harness(look, "ada/Work", &["ada"], Err("offline".into()));
        assert!(h.query_by_label(LOAD_FAILED).is_some(), "the error shows");
        assert!(h.query_by_label("No folders in here.").is_none(), "never an empty list");
        assert!(!h.state().flow.pick.main_on() || h.state().flow.error.is_some());
        let main = h.state().target("drive:move:main");
        click(&mut h, main.center());
        assert!(h.state().uses().is_empty(), "Move is off: {:?}", h.state().events);
        // Try again, now that the list loads.
        h.state_mut().folders = Ok(list());
        let again = h.state().target("drive:move:retry");
        click(&mut h, again.center());
        h.run();
        assert!(h.query_by_label(LOAD_FAILED).is_none(), "the error is gone");
        assert!(h.query_by_label("2026").is_some(), "the folders show");
    }
}
