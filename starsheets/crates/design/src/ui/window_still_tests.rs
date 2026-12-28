//! A window stands still from the first frame somebody sees (card 630): one that settles in steps
//! moves its buttons away from under the pointer.

use super::people_picker::{Access, PeoplePicker, PickPerson};
use super::share_dialog::{Kind, ShareDialog, SharePerson};
use super::*;
use crate::Role;
use egui::vec2;
use egui_kittest::Harness;

fn no_icon(_: &str, _: Color32) -> Option<egui::Image<'static>> {
    None
}

/// Where the last button of a window is, frame after frame. The first frame only measures, unseen.
fn frames(mut draw: impl FnMut(&egui::Context) -> Rect + 'static) -> Vec<Rect> {
    let mut h =
        Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(move |ui, at: &mut Vec<Rect>| at.push(draw(&ui.ctx().clone())), Vec::new());
    h.run_steps(12);
    h.state()[1..].to_vec()
}

fn stands_still(name: &str, at: &[Rect]) {
    assert!(at.len() >= 10 && at[0].is_positive(), "{name}: drawn");
    // A point or two is rounding, and no click misses by it.
    assert!(at.iter().all(|r| (r.min - at[0].min).length() < 2.5), "{name} moves: {:?}", at.iter().map(|r| r.min).collect::<Vec<_>>());
}

fn named(targets: &[(String, Rect)], name: &str) -> Rect {
    targets.iter().find(|t| t.0 == name).expect("drawn").1
}

#[test]
fn a_scrolling_part_with_buttons_below_it() {
    stands_still(
        "window",
        &frames(|ctx| {
            let shown = pick_dialog(ctx, &Look::DARK, "t:still", 400.0, "Title", "", |ui| {
                dialog_scroll(ui, window_scroll("t:still", 600.0), |ui| ui.add_space(420.0));
                dialog_footer(ui, &Look::DARK, &["Cancel", "Save"], true)[1].rect
            });
            shown.inner
        }),
    );
}

#[test]
fn keyboard_shortcuts() {
    let row = |i: usize| Shortcut { name: format!("Do {i}"), keys: vec!["Ctrl".into(), "K".into()] };
    let groups: Vec<ShortcutGroup> = (0..6).map(|g| ShortcutGroup { title: format!("Group {g}"), rows: (0..8).map(row).collect() }).collect();
    let mut window = ShortcutsWindow::default();
    window.open = true;
    stands_still("shortcuts", &frames(move |ctx| named(&window.ui(ctx, &Look::DARK, || groups.clone(), &no_icon).targets, "shortcuts:close")));
}

#[test]
fn sharing() {
    let p = |i: usize, role| SharePerson { username: format!("u{i}"), name: format!("Person {i}"), colour: String::new(), role, you: i == 0 };
    let mut d = ShareDialog::new(Kind::Doc, "Budget");
    let with = (0..9).map(|i| p(i, Some(if i == 0 { Role::Owner } else { Role::Viewer }))).collect();
    d.load(with, (0..9).map(|i| p(i, None)).collect(), None, Role::Owner);
    stands_still("share", &frames(move |ctx| *d.show(ctx, &Look::DARK, "t:share").buttons.last().expect("drawn")));
}

#[test]
fn choosing_people() {
    for many in [3, 12] {
        let people = (0..many)
            .map(|i| PickPerson { username: format!("u{i}"), name: format!("Person {i}"), colour: String::new(), you: false, owner: false })
            .collect();
        let mut d = PeoplePicker::new("Who", "Line", people, [("u1".to_string(), Access::Change)].into());
        stands_still("people", &frames(move |ctx| *d.show(ctx, &Look::DARK, "t:people").buttons.last().expect("drawn")));
    }
}

#[test]
fn choosing_a_folder() {
    let rows: Vec<PickRow> = (0..9).map(|i| PickRow { name: format!("Folder {i}"), current: false, blocked: None, picked: false }).collect();
    let mut search = String::new();
    stands_still(
        "folders",
        &frames(move |ctx| {
            let view = PickView {
                title: "Move",
                now_in: "My files",
                here: "My files",
                can_back: false,
                rows: &rows,
                loading: false,
                main: "Move here",
                main_on: true,
                new_folder: true,
                error: None,
                note: None,
            };
            named(&folder_picker(ctx, &Look::DARK, &mut search, &view, &no_icon).targets, "picker:main")
        }),
    );
}
