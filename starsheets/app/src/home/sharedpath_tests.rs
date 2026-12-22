//! Card 252 part 2: a folder shared with someone reaches the app as a stand-in
//! (`~<id>/Holiday 2026`) instead of the owner's real path. The app opens folder links by id,
//! never shows a `~<id>` to anyone, and never asks the wrong "Change who owns it?" question.

use super::*;
use egui_kittest::{Harness, kittest::Queryable};
use serde_json::json;

const REAL: &str = "ada/Private/Holiday 2026";
const SHOWN: &str = "~f1/Holiday 2026";

/// Ada's own list: her folder, which she shared with bob.
fn ada() -> Home {
    let mut h = Home::default();
    h.take_list(json!({
        "space": "ada", "admin": false,
        "files": [{"id": "a1", "name": "plan.txt", "folder": REAL, "owner": "ada", "modified": 1, "size": 1, "version": "1-1"}],
        "folders": ["ada", "ada/Private", REAL],
        "folder_info": {"ada": {"id": "f0", "owner": "ada"}, "ada/Private": {"id": "f9", "owner": "ada"}, REAL: {"id": "f1", "owner": "ada", "shared": true}},
        "shared": {"folders": [], "files": [], "roles": {}},
        "people": [{"username": "ada", "name": "Ada"}, {"username": "bob", "name": "Bob"}],
    }));
    h
}

/// Bob's list: Ada's folder shared with him (Can edit) under its stand-in, a file shared on its
/// own under `~f7`, and one file of his own.
fn bob() -> Home {
    let sub = format!("{SHOWN}/sub");
    let mut h = Home::default();
    h.take_list(json!({
        "space": "bob", "admin": false,
        "files": [
            {"id": "a1", "name": "plan.txt", "folder": SHOWN, "owner": "ada", "role": "edit", "modified": 1, "size": 1, "version": "1-1"},
            {"id": "a2", "name": "solo.txt", "folder": "~f7", "owner": "ada", "role": "view", "modified": 1, "size": 1, "version": "1-1"},
            {"id": "b1", "name": "mine.txt", "folder": "bob", "owner": "bob", "modified": 1, "size": 1, "version": "1-1"},
        ],
        "folders": ["bob", SHOWN, sub],
        "folder_info": {"bob": {"id": "f5", "owner": "bob"}, SHOWN: {"id": "f1", "owner": "ada", "role": "edit"}, sub: {"id": "f2", "owner": "ada", "role": "edit"}},
        "shared": {"folders": [SHOWN], "files": ["a2"], "roles": {SHOWN: "edit"}},
        "people": [{"username": "ada", "name": "Ada"}, {"username": "bob", "name": "Bob"}],
    }));
    h
}

#[test]
fn a_folder_link_names_the_folder_by_id_and_opens_for_owner_and_recipient() {
    let mut a = ada();
    let link = a.folder_link(REAL);
    assert_eq!(link, SHOWN, "the link carries the folder's id and own name");
    assert!(!link.contains("Private") && !link.contains("ada"), "no folder above it in the link: {link}");
    a.go_folder(&format!("{link}/sub"));
    assert_eq!(a.view, Some(View::Mine(format!("{REAL}/sub"))), "the owner's own folder opens where it is");
    let mut b = bob();
    assert_eq!(b.folder_link(SHOWN), SHOWN, "a stand-in is already its own link");
    b.go_folder(&link);
    assert_eq!(b.view, Some(View::Shared(Some(SHOWN.into()))), "the person it was shared with gets the folder, not Shared with me");
}

#[test]
fn no_stand_in_is_ever_shown_as_a_name() {
    let b = bob();
    let places = b.move_places();
    let shared = places.iter().find(|(p, _)| p == SHOWN).map(|(_, l)| l.clone()).unwrap_or_default();
    assert_eq!(shared, "Holiday 2026 (shared by Ada)");
    assert!(places.iter().all(|(_, l)| !l.contains('~')), "Move to places: {places:?}");
    assert_eq!(b.place(&format!("{SHOWN}/sub")), "Ada's files › Holiday 2026 › sub");
    assert_eq!(b.place("~f7"), "Ada's files", "a file shared on its own: no ~id either");
    assert!(!b.folder_label("~f7").contains('~'));
    assert_eq!(b.person("~f1"), "someone", "a stand-in never reads as a person");
    // Details of the shared file, rendered: Location names Ada, never the stand-in.
    let rows = b.detail_rows(&Item::File("a1".into()), None).expect("details");
    let mut h = Harness::builder().with_size(egui::vec2(600.0, 300.0)).build_ui(move |ui| {
        for (k, v) in &rows.1 {
            ui.label(format!("{k}: {v}"));
        }
    });
    h.run();
    let _ = h.get_by_label("Location: Ada's files › Holiday 2026");
    assert!(h.query_by_label_contains("~f").is_none(), "no ~id on screen");
}

#[test]
fn the_owner_dialog_names_the_real_owner_and_is_not_asked_inside_the_share() {
    let mut b = bob();
    // A move of Ada's file within her shared folder: nobody's ownership changes, so no question.
    let ctx = egui::Context::default();
    b.send_to(&ctx, vec![Item::File("a1".into())], format!("{SHOWN}/sub"), true);
    assert!(b.moving.pending_move.is_none(), "no 'Change who owns it' for a move inside the share");
    // Bob's own file into Ada's folder: asked, naming Ada.
    b.send_to(&ctx, vec![Item::File("b1".into())], SHOWN.into(), true);
    assert_eq!(b.moving.pending_move.as_ref().map(|p| p.owner.as_str()), Some("ada"));
    let mut h = Harness::builder()
        .with_size(egui::vec2(800.0, 500.0))
        .build_ui_state(|ui, home: &mut Home| home.frame_for_test_with(ui, |h, ui| h.pending_move_ui(ui.ctx())), b);
    h.run();
    let _ = h.get_by_label_contains("Move \u{201c}mine.txt\u{201d} into Ada's folder? Ada will own it");
    assert!(h.query_by_label_contains("~f").is_none(), "no ~id in the dialog");
}

/// Card 335 slice L: the owner-dialog harness runs `Home::logic` like the real driver.
#[test]
fn the_owner_dialog_harness_runs_logic() {
    let mut b = bob();
    let ctx = egui::Context::default();
    b.send_to(&ctx, vec![Item::File("b1".into())], SHOWN.into(), true);
    let mut h = Harness::builder()
        .with_size(egui::vec2(800.0, 500.0))
        .build_ui_state(|ui, home: &mut Home| home.frame_for_test_with(ui, |h, ui| h.pending_move_ui(ui.ctx())), b);
    h.run();
    assert!(h.state().booted, "logic ran in the dialog harness");
    let _ = h.get_by_label_contains("Ada will own it");
}
