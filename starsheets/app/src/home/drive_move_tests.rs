//! Card 303 slice 6 kittests: the warning before a move INTO a shared drive, and Move out
//! greyed for an Editor. The server answers below are copies of the real JSON
//! (`GET api/drives/<id>`, `GET api/files/<id>/sharing`): same field names and words.

use egui::vec2;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;

use super::drives::DriveInfo;
use super::*;

fn home() -> Home {
    let mut h = Home { accounts: true, space: "me".into(), ..Default::default() };
    for (p, role) in [("me", "owner"), ("+tp01", "owner"), ("+ks03", "edit")] {
        h.folders.push(FolderRow { path: p.into(), role: role.into(), ..Default::default() });
    }
    h.files.push(FileRow {
        id: "f1".into(),
        name: "Hall hire quote.xlsx".into(),
        folder: "me".into(),
        role: "owner".into(),
        owner: "me".into(),
        ..Default::default()
    });
    h.files.push(FileRow { id: "k1".into(), name: "Uniform list.docx".into(), folder: "+ks03".into(), role: "edit".into(), ..Default::default() });
    h.drives = Some(vec![
        DriveInfo { id: "tp01".into(), name: "Team plans".into(), role: "owner".into(), members: 4 },
        DriveInfo { id: "ks03".into(), name: "Kids' school".into(), role: "edit".into(), members: 12 },
    ]);
    h
}

fn drive_detail() -> Json {
    json!({"id": "tp01", "name": "Team plans", "role": "owner", "version": 3, "members": [
        {"username": "me", "name": "James", "role": "manager"},
        {"username": "ann", "name": "Ann", "role": "manager"},
        {"username": "sam", "name": "Sam", "role": "viewer"},
        {"username": "cy", "name": "Cy", "role": "editor"}]})
}

fn sharing(people: &[(&str, &str)], public: bool) -> Json {
    let mut v = vec![json!({"username": "me", "name": "James", "colour": "#5F6368", "role": "owner"})];
    v.extend(people.iter().map(|(u, n)| json!({"username": u, "name": n, "colour": "#5F6368", "role": "edit", "since": 1})));
    json!({"people": v, "link": "none", "link_since": null, "keep_location": false, "you": "owner", "folder": false,
           "public": if public { json!({"on": true, "token": "tok", "expires": "", "since": 1, "no_download": false, "has_password": false}) } else { json!({"on": false}) }})
}

/// Starts the move of f1 into Team plans and feeds the answers in the order the server sends them
/// (the drive's members first, then the sharing).
fn started(share: Json) -> egui_kittest::Harness<'static, Home> {
    let mut b = home();
    let ctx = egui::Context::default();
    b.send_to(&ctx, vec![Item::File("f1".into())], "+tp01".into(), true);
    let seq = b.drive_move.as_ref().expect("the move waits for the warning").seq;
    b.drive_move_answer(seq, Ok((None, drive_detail())));
    b.drive_move_answer(seq, Ok((Some(0), share)));
    let mut h = egui_kittest::Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(|ui, h: &mut Home| h.drive_move_ui(ui.ctx()), b);
    h.run_steps(3);
    h
}

#[test]
fn kittest_card303_move_in_warning_lists_bob_and_the_link() {
    let h = started(sharing(&[("bob", "Bob"), ("ann", "Ann")], true));
    let _ = h.get_by_label_contains("Move \u{201c}Hall hire quote.xlsx\u{201d} into Team plans?");
    let _ = h.get_by_label_contains("Bob and anyone with the link will lose access");
    let _ = h.get_by_label_contains("Its sharing ends for good");
    let _ = h.get_by_label_contains("The 4 members of Team plans will have access");
    // Ann is a member: she keeps access, so she is never listed as losing it.
    assert!(h.query_by_label_contains("Ann and").is_none() && h.query_by_label_contains("and Ann").is_none());
    let _ = h.get_by_label_contains("Ann already had it shared with them");
}

#[test]
fn kittest_card303_cancel_moves_nothing_and_move_sends_it() {
    let mut h = started(sharing(&[("bob", "Bob")], false));
    assert_eq!(h.state().undo.waiting.len(), 0);
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert!(h.state().drive_move.is_none(), "the question is gone");
    assert_eq!(h.state().undo.waiting.len(), 0, "Cancel sent no move");
    let mut h = started(sharing(&[("bob", "Bob")], false));
    h.get_by_label("Move").click();
    h.run_steps(3);
    assert!(h.state().drive_move.is_none());
    assert_eq!(h.state().undo.waiting.len(), 1, "Move sent the move");
}

#[test]
fn kittest_card303_move_in_with_no_shares_is_a_simple_confirm() {
    let h = started(sharing(&[], false));
    let _ = h.get_by_label_contains("The 4 members of Team plans will have access");
    assert!(h.query_by_label_contains("will lose access").is_none(), "no loss list");
    assert!(h.query_by_label_contains("ends for good").is_none());
}

#[test]
fn kittest_card303_unreadable_sharing_drops_the_move() {
    let mut b = home();
    let ctx = egui::Context::default();
    b.send_to(&ctx, vec![Item::File("f1".into())], "+tp01".into(), true);
    let seq = b.drive_move.as_ref().unwrap().seq;
    b.drive_move_answer(seq, Ok((None, drive_detail())));
    b.drive_move_answer(seq, Err(()));
    assert!(b.drive_move.is_none() && b.error.is_some(), "fail closed: nothing moves");
}

#[test]
fn kittest_card303_editor_move_out_is_greyed_with_its_reason() {
    let item = Item::File("k1".into());
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 700.0)).build_ui_state(move |ui, h: &mut Home| h.item_menu(ui, &item), home());
    h.run_steps(3);
    let _ = h.get_by_label_contains("Move out of the drive");
    let _ = h.get_by_label("Only a Manager can move files out of this drive");
    assert!(h.get_by_label_contains("Move out of the drive").accesskit_node().is_disabled(), "greyed");
    // Cut and paste or a drag out is refused too, and nothing is sent.
    let mut b = home();
    b.send_to(&egui::Context::default(), vec![Item::File("k1".into())], "me".into(), true);
    assert_eq!(b.error.as_deref(), Some("Only a Manager can move files out of this drive"));
    assert_eq!(b.undo.waiting.len(), 0);
    // A Manager of the drive is not greyed.
    let mut m = home();
    m.files.push(FileRow { id: "t1".into(), name: "x.csv".into(), folder: "+tp01".into(), role: "owner".into(), ..Default::default() });
    assert_eq!(m.move_out_reason(&[Item::File("t1".into())]), None);
    // The Editor's Move to… only offers its own drive.
    assert_eq!(b.move_places_for(&[Item::File("k1".into())]), vec![("+ks03".to_string(), "Kids' school".to_string())]);
}
