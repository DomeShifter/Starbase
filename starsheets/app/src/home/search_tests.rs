//! Card 348 H5: the quick finder still opens, runs a command and closes from its place in `SearchState`.

use super::View;
use super::driver::{Driver, FakeServer};

#[test]
fn kittest_search_palette_opens_runs_a_command_and_escape_closes_it() {
    let s = FakeServer::new();
    let mut d = Driver::drive(&s);
    let open = |d: &mut Driver| {
        assert!(!d.home().finder.palette.is_open(), "closed before Alt+/");
        d.h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::Slash);
        d.frames(3);
        assert!(d.home().finder.palette.is_open(), "Alt+/ opens it");
    };
    open(&mut d);
    d.key(egui::Key::Escape);
    d.frames(2);
    assert!(!d.home().finder.palette.is_open(), "Escape closes it");
    assert!(d.home().view != Some(View::Starred));
    open(&mut d);
    d.type_text("starred");
    d.frames(2);
    d.key(egui::Key::Enter);
    d.frames(2);
    assert!(d.home().view == Some(View::Starred), "Enter runs the command that was typed");
    assert!(!d.home().finder.palette.is_open(), "and closes it");
    assert!(d.home().finder.search.is_empty(), "the words typed there never reach the search box");
}
