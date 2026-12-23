//! Card 349 slice 2: what a conflicted copy of a file on this computer is called, through the save
//! itself. The browser (server.rs) splits a name the same way; its own table is in
//! `starbase_design::save_rules_tests`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use deckcraft_ui_egui::Services;

use crate::localfile::{Folders, Link, LocalFile, Store as _, temp_dir};
use crate::shell::Drive as _;

/// The name the window goes on with after a save over a file someone else changed.
fn copy_of(name: &str) -> String {
    let dir = temp_dir("copy-name");
    let path = dir.join(name);
    std::fs::write(&path, b"opened").unwrap();
    let mut file = LocalFile::open(path.clone());
    file.read().unwrap();
    std::fs::write(&path, b"someone else's, longer").unwrap();
    let link = Link::new(Box::new(file), Folders { documents: dir.join("home"), data: dir.join("data") });
    let mut services = Services::default();
    link.connect(&mut services);
    services.host_save.as_mut().unwrap()("any.pptx", b"mine", false).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"someone else's, longer", "{name}: theirs is untouched");
    let copy = link.name();
    assert_eq!(std::fs::read(dir.join(&copy)).unwrap(), b"mine", "{name}: ours is in {copy}");
    copy
}

/// The last dot starts the ending, unless the name starts with it; without an ending it is .pptx.
#[test]
fn copy_name_on_this_computer_is_the_same_as_ever() {
    for (name, want) in [
        ("Plan.pptx", "Plan (conflicted copy).pptx"),
        ("Plan", "Plan (conflicted copy).pptx"),
        (".hidden", ".hidden (conflicted copy).pptx"),
        (".hidden.pptx", ".hidden (conflicted copy).pptx"),
        ("Plan.old.pptx", "Plan.old (conflicted copy).pptx"),
        ("Plan v1.2 final", "Plan v1 (conflicted copy).2 final"),
        ("Plan.verylongending", "Plan (conflicted copy).verylongending"),
        ("Plan.a b", "Plan (conflicted copy).a b"),
        ("Plan (conflicted copy).pptx", "Plan (conflicted copy) (conflicted copy).pptx"),
    ] {
        assert_eq!(copy_of(name), want, "{name}");
    }
}
