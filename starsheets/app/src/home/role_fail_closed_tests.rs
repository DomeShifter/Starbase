//! Card 347 slice 2: a role word the app does not understand never gives more than a viewer's
//! rights. Replies are the server's real shape (`GET /api/files`); the server still judges every
//! request, the app only hides what would be refused.

use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};
use starbase_design::Role;

use super::driver::{Driver, FakeServer};
use crate::store::Method;

/// Bob's list: his own file (no role word: the caller's own item), one shared with him under
/// `role`. Folder facts carry the same word for the shared folder.
fn reply(role: Value) -> Value {
    json!({"admin": false, "extra_folders": [], "files": [
        {"changed_by": "bob", "folder": "bob", "id": "b1", "modified": 1796921719, "name": "Mine.txt", "owner": "bob", "shared": false, "size": 4, "starred": false, "version": "18eff2c8a4eef00b-4"},
        {"folder": "bob", "id": "s1", "modified": 1796921719, "name": "Theirs.txt", "owner": "ann", "role": role, "shared": true, "size": 4, "starred": false, "version": "18eff2c8a69a2fe3-4"}
    ], "folder_info": {"bob": {"colour": "", "id": "62d0cbcfad5e9b4f", "owner": "bob", "role": "owner", "shared": false, "sharing": null, "starred": false}},
    "folders": ["bob"], "moving": {}, "people": [{"colour": "#188038", "name": "bob", "username": "bob"}],
    "shared": {"files": ["s1"], "folders": [], "roles": {}}, "space": "bob"})
}

fn open_menu(role: Value, name: &str) -> Driver {
    let s = FakeServer::new();
    s.on(Method::Get, "api/files", reply(role));
    let mut d = Driver::drive(&s);
    d.home_mut().go_folder("bob");
    d.frames(4);
    let c = crate::house::targets(&d.h.ctx)[&format!("item:{name}")].clone();
    let at = egui::pos2(c[0].as_f64().expect("x") as f32, c[1].as_f64().expect("y") as f32);
    d.h.event(egui::Event::PointerMoved(at));
    d.frames(2);
    for pressed in [true, false] {
        d.h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
        d.frames(3);
    }
    d
}

fn live(d: &Driver, label: &str) -> bool {
    assert!(d.home().menu_rects.iter().any(|(l, _)| l == label), "the menu has {label}: {:?}", d.home().menu_rects);
    !d.h.get_all_by_label_contains(label).last().expect("the menu row").accesskit_node().is_disabled()
}

const CHANGES: [&str; 4] = ["Rename", "Cut", "Move to bin", "Share\u{2026}"];

#[test]
fn a_row_with_a_role_word_the_app_does_not_know_offers_no_edit_share_or_delete() {
    // Positive control, same menu code: the caller's own file offers every change.
    let own = open_menu(json!("view"), "Mine.txt");
    for l in CHANGES {
        assert!(live(&own, l), "your own file: {l} is live");
    }
    // A known viewer, an unknown word, and a role of the wrong kind all look the same.
    for role in [json!("view"), json!("superuser"), json!("EDIT"), json!(7), json!({"x": 1}), json!(true)] {
        let d = open_menu(role.clone(), "Theirs.txt");
        for l in CHANGES {
            assert!(!live(&d, l), "role {role}: {l} must be greyed");
        }
    }
}

#[test]
fn a_known_editor_row_still_offers_edit_actions() {
    let d = open_menu(json!("edit"), "Theirs.txt");
    for l in ["Rename", "Cut", "Move to bin"] {
        assert!(live(&d, l), "an editor: {l} is live (so the viewer test above can tell)");
    }
}

#[test]
fn every_untyped_gate_reads_an_unknown_word_as_a_viewer() {
    for w in ["superuser", "OWNER", "own er", "0", "null", "none"] {
        assert!(!super::may_edit(w), "{w}: no edit");
        assert!(!starbase_design::ui::move_file::may_change(w), "{w}: no move target");
        assert!(!starbase_design::share_rule::can_share(w), "{w}: no share");
        assert_eq!(Role::from_you(Some(w)), Role::Viewer, "{w}");
        assert_eq!(Role::or_viewer(Some(w)), Role::Viewer, "{w}");
    }
    // The documented meanings of "no word".
    assert!(super::may_edit(""), "an item of your own space carries no word");
    assert_eq!(Role::from_you(None), Role::Owner);
    assert_eq!(Role::or_viewer(None), Role::Viewer, "a share or album reply with no word: viewer");
}
