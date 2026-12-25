//! Card 397 slice 1b: what the frame's left list holds (the drawing is tested through Sheets' window).
use super::*;
use crate::settings_catalogue::Group;

fn cfg<'a>(owner: bool, pending: &'a [&'static str]) -> FrameCfg<'a> {
    FrameCfg {
        here: App::Sheets,
        owner,
        on: Where::Web,
        extras: &[Extra { id: "spelling", title: "Spelling", after: "appearance", words: crate::ui::SPELLING_WORDS }],
        pending,
    }
}

#[test]
fn the_list_is_this_app_then_every_app_then_other_apps() {
    let l = entries(&cfg(false, &[]));
    let ids: Vec<_> = l.iter().map(|e| (e.id, e.group)).collect();
    assert_eq!(ids[0], ("sheets.formats", Group::This));
    assert!(ids.contains(&("spelling", Group::Every)));
    assert!(ids.windows(2).all(|w| w[0].1 <= w[1].1), "groups in order: {ids:?}");
    assert_eq!(l.iter().find(|e| e.id == "photos").map(|e| e.group), Some(Group::Other));
}

#[test]
fn owner_only_sections_are_for_the_owner_and_old_ones_have_no_pill() {
    assert!(entries(&cfg(false, &[])).iter().all(|e| e.id != "backups"));
    let owner = entries(&cfg(true, &[]));
    let b = owner.iter().find(|e| e.id == "backups").expect("the owner sees Backups");
    assert_eq!((b.apply, b.old), (None, Some("Backups")), "drawn by the account part: no pill");
    assert_eq!(owner.iter().find(|e| e.id == "sheets.suggest").unwrap().apply, Some(Apply::Instant));
    assert_eq!(owner.iter().find(|e| e.id == "sheets.formats").unwrap().apply, Some(Apply::Save));
}

#[test]
fn a_dot_marks_only_the_section_with_a_waiting_choice() {
    let l = entries(&cfg(false, &["sheets.formats.locale"]));
    let dots: Vec<_> = l.iter().filter(|e| e.dot).map(|e| e.id).collect();
    assert_eq!(dots, ["sheets.formats"]);
}

#[test]
fn the_window_is_tall_in_a_tall_browser_and_never_tiny() {
    assert_eq!(frame_height(2000.0), 660.0);
    assert_eq!(frame_height(800.0), 680.0f32.min(660.0));
    assert_eq!(frame_height(100.0), 360.0);
}

/// Mockup 1's order: a section the catalogue does not hold yet sits after the one it names, and
/// first in "Every app" when that one is not shown (the desktop program has no Appearance).
#[test]
fn s397c_an_extra_section_is_listed_after_the_one_it_names() {
    let ids = |on, group| {
        let c = FrameCfg { on, ..cfg(true, &[]) };
        entries(&c).into_iter().filter(|e| e.group == group).map(|e| e.id).collect::<Vec<_>>()
    };
    assert_eq!(ids(Where::Web, Group::Every), ["appearance", "spelling", "folders", "backups"]);
    assert_eq!(ids(Where::Web, Group::Other), ["photos"]);
    assert_eq!(ids(Where::Desktop, Group::Every), ["spelling"]);
    assert!(ids(Where::Desktop, Group::This).contains(&"sheets.formats"));
}
