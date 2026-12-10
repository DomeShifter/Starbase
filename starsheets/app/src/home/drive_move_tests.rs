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

/// The server's `GET api/drives/<id>/move-preview` answer for f1 ("me/Hall hire quote.xlsx"): the
/// same field names and rows (`{person, name, path, folder}` / `{link, path, folder}`, `kept`, `count`).
fn sharing(people: &[(&str, &str)], public: bool) -> Json {
    let path = "me/Hall hire quote.xlsx";
    let mut loses: Vec<Json> =
        people.iter().filter(|(u, _)| *u != "ann").map(|(u, n)| json!({"person": u, "name": n, "path": path, "folder": false})).collect();
    if public {
        loses.push(json!({"link": "public", "path": path, "folder": false}));
    }
    let kept: Vec<&str> = people.iter().filter(|(u, _)| *u == "ann").map(|_| "Ann").collect();
    json!({"loses": loses, "count": loses.len(), "kept": kept})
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

fn folder_home() -> Home {
    let mut b = home();
    b.folders.push(FolderRow { path: "me/Events".into(), role: "owner".into(), ..Default::default() });
    b
}

/// The server's preview for the folder "me/Events": two files inside shared with Bob (and Cat), a
/// subfolder the app never opened shared with Dan. Ann is a member, so she is `kept`.
fn events_preview() -> Json {
    let row = |u: &str, n: &str, p: &str, folder: bool| json!({"person": u, "name": n, "path": p, "folder": folder});
    let loses = vec![
        row("bob", "Bob", "me/Events/e1.pdf", false),
        row("bob", "Bob", "me/Events/e2.pdf", false),
        row("cat", "Cat", "me/Events/e2.pdf", false),
        row("dan", "Dan", "me/Events/Never opened", true),
    ];
    json!({"loses": loses, "count": 4, "kept": ["Ann"]})
}

#[test]
fn kittest_card303_folder_move_in_shows_the_servers_list_including_a_never_opened_subfolder() {
    let mut b = folder_home();
    let ctx = egui::Context::default();
    b.send_to(&ctx, vec![Item::Folder("me/Events".into())], "+tp01".into(), true);
    let seq = b.drive_move.as_ref().expect("the move waits for the warning").seq;
    b.drive_move_answer(seq, Ok((None, drive_detail())));
    b.drive_move_answer(seq, Ok((Some(0), events_preview())));
    let mut h = egui_kittest::Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(|ui, h: &mut Home| h.drive_move_ui(ui.ctx()), b);
    h.run_steps(3);
    let _ = h.get_by_label_contains("3 items inside are shared with 3 people");
    let _ = h.get_by_label_contains("Bob and 2 others will lose access");
}

#[test]
fn kittest_card303_folder_move_in_waits_while_the_preview_is_unread_and_drops_when_it_fails() {
    let mut b = folder_home();
    let ctx = egui::Context::default();
    b.send_to(&ctx, vec![Item::Folder("me/Events".into())], "+tp01".into(), true);
    let seq = b.drive_move.as_ref().unwrap().seq;
    b.drive_move_answer(seq, Ok((None, drive_detail())));
    assert!(b.drive_move_ask().is_none(), "no question, so no Move button, until the preview is read");
    b.drive_move_answer(seq, Err(()));
    assert!(b.drive_move.is_none() && b.error.as_deref().is_some_and(|e| e.contains("nothing was moved")), "fail closed: nothing moves");
    assert_eq!(b.undo.waiting.len(), 0);
}

#[test]
fn kittest_card303_a_mixed_selection_is_refused_before_anything_is_sent() {
    let mut b = manager_home();
    let ctx = egui::Context::default();
    let both = vec![Item::File("t1".into()), Item::File("f1".into())];
    b.send_to(&ctx, both.clone(), "me".into(), true);
    assert_eq!(b.error.as_deref(), Some("Move items from a shared drive separately from your other files"));
    assert!(b.drive_move.is_none() && b.pending_move.is_none() && b.undo.waiting.is_empty(), "nothing asked, nothing sent");
    b.error = None;
    b.open_move_to(&ctx, &Item::File("t1".into()), both, true);
    assert!(b.move_to.is_none() && b.error.is_some(), "Move to… refuses too");
}

#[test]
fn kittest_card303_undo_of_a_move_out_asks_before_going_back_in_and_does_nothing_if_unreadable() {
    let mut b = manager_home();
    let ctx = egui::Context::default();
    // The move out of Team plans that is being undone: now in me, was in +tp01.
    b.undo.record("Moved to My files".into(), vec![undo::Step::File { id: "t1".into(), was: "+tp01/Rota.xlsx".into(), now: "me/Rota.xlsx".into() }]);
    b.undo(&ctx);
    let seq = b.drive_move.as_ref().expect("Undo waits for the warning").seq;
    assert!(b.undo.undoing.is_none(), "nothing undone before the answer");
    b.drive_move_answer(seq, Ok((None, drive_detail())));
    b.drive_move_answer(seq, Err(()));
    assert!(b.drive_move.is_none() && b.undo.undoing.is_none(), "unreadable: Undo did nothing");
    assert!(b.error.as_deref().is_some_and(|e| e.contains("Undo did nothing")), "and says why");
}

fn manager_home() -> Home {
    let mut m = home();
    m.files.push(FileRow {
        id: "t1".into(),
        name: "Rota.xlsx".into(),
        folder: "+tp01".into(),
        role: "owner".into(),
        owner: "tp01".into(),
        ..Default::default()
    });
    m
}

#[test]
fn kittest_card303_move_out_warns_with_the_member_count_and_cancel_moves_nothing() {
    let mut b = manager_home();
    b.send_to(&egui::Context::default(), vec![Item::File("t1".into())], "me".into(), true);
    assert!(b.drive_move.is_some(), "nothing moves before the warning");
    assert!(b.pending_move.is_none(), "one question, not two");
    let mut h = egui_kittest::Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(|ui, h: &mut Home| h.drive_move_ui(ui.ctx()), b);
    h.run_steps(3);
    let _ = h.get_by_label_contains("Move \u{201c}Rota.xlsx\u{201d} out of Team plans?");
    let _ = h.get_by_label_contains("Drive members lose access; it becomes yours");
    let _ = h.get_by_label_contains("The 4 members of Team plans will lose access");
    assert_eq!(h.state().undo.waiting.len(), 0);
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert!(h.state().drive_move.is_none());
    assert_eq!(h.state().undo.waiting.len(), 0, "Cancel moved nothing");
}

#[test]
fn kittest_card303_move_out_sends_the_move_on_confirm() {
    let mut b = manager_home();
    b.send_to(&egui::Context::default(), vec![Item::File("t1".into())], "me".into(), true);
    let mut h = egui_kittest::Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(|ui, h: &mut Home| h.drive_move_ui(ui.ctx()), b);
    h.run_steps(3);
    h.get_by_label("Move").click();
    h.run_steps(3);
    assert_eq!(h.state().undo.waiting.len(), 1, "Move sent the move");
}

#[test]
fn kittest_card303_partial_move_says_which_stayed_and_why() {
    let mut b = manager_home();
    let ctx = egui::Context::default();
    let g = b.undo.start("3 items moved to Team plans".into(), 3, true);
    let step = |n: &str| Some(undo::Step::File { id: n.into(), was: format!("me/{n}"), now: format!("+tp01/{n}") });
    let refused = "Only the owner can move it into a drive.".to_string();
    // The server's own order: first ok, then the refusal, then ok.
    b.inbox.borrow_mut().push(Reply::DidMove(g, "A.xlsx".into(), Ok(step("A.xlsx"))));
    b.inbox.borrow_mut().push(Reply::DidMove(g, "B.xlsx".into(), Err(refused.clone())));
    b.inbox.borrow_mut().push(Reply::DidMove(g, "C.xlsx".into(), Ok(step("C.xlsx"))));
    b.logic(&ctx);
    let text = b.undo.note.as_ref().map(|n| n.text.clone()).unwrap_or_default();
    assert_eq!(text, "Moved 2 of 3. Stayed where it was: B.xlsx (Only the owner can move it into a drive)");
    assert_eq!(b.undo.done.len(), 1, "the two that moved can be undone");
    assert!(b.error.is_none(), "one summary, not a toast per refusal");
}

/// The real Move to… path: a Manager moves a drive file out to My files. The drive move-out warning
/// shows; the card-310 "Change who owns it?" question must not (bug seen in the browser).
#[test]
fn kittest_card303_move_to_my_files_from_a_drive_asks_the_drive_warning_not_the_owner_question() {
    let mut b = manager_home();
    let ctx = egui::Context::default();
    b.open_move_to(&ctx, &Item::File("t1".into()), vec![Item::File("t1".into())], true);
    assert!(b.move_to.as_ref().is_some_and(|m| m.flow.owners.is_empty()), "no owner question for a drive item");
    let mut h = egui_kittest::Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(
        |ui, h: &mut Home| {
            h.move_to_ui(ui.ctx());
            h.drive_move_ui(ui.ctx());
        },
        b,
    );
    h.run_steps(3);
    h.get_by_label_contains("My files").click();
    h.run_steps(3);
    h.get_by_label("Move here").click();
    h.run_steps(4);
    assert!(h.query_by_label_contains("Change who owns it?").is_none(), "the owner question is not asked");
    let _ = h.get_by_label_contains("Drive members lose access; it becomes yours");
    assert!(h.state().drive_move.is_some() && h.state().undo.waiting.is_empty(), "the warning waits, nothing moved");
}
