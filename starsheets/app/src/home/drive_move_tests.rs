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
    h.drv.drives = Some(vec![
        DriveInfo { id: "tp01".into(), name: "Team plans".into(), role: "owner".into(), members: 4, changed: 0 },
        DriveInfo { id: "ks03".into(), name: "Kids' school".into(), role: "edit".into(), members: 12, changed: 0 },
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

/// REAL answers of `GET api/drives/<id>/move-preview`, captured from the server's own route test
/// (crates/server/src/drives_preview_tests.rs; field names exactly as the server writes them, the
/// users there are me/ann/bob/cat/dan, whose display names are their usernames). `ann` is a member
/// of the drive, so she is `kept`. A: "me/Hall hire quote.xlsx" shared with bob and ann + a public
/// link; B: shared with bob only; C: never shared; D: the folder "me/Events".
const PREVIEW_A: &str = r#"{"count":2,"kept":["ann"],"loses":[{"folder":false,"name":"bob","path":"me/Hall hire quote.xlsx","person":"bob"},{"folder":false,"link":"public","path":"me/Hall hire quote.xlsx"}]}"#;
const PREVIEW_B: &str = r#"{"count":1,"kept":["ann"],"loses":[{"folder":false,"name":"bob","path":"me/Hall hire quote.xlsx","person":"bob"}]}"#;
const PREVIEW_C: &str = r#"{"count":0,"kept":[],"loses":[]}"#;
const PREVIEW_D: &str = r#"{"count":4,"kept":["ann"],"loses":[{"folder":false,"name":"bob","path":"me/Events/e1.pdf","person":"bob"},{"folder":false,"name":"bob","path":"me/Events/e2.pdf","person":"bob"},{"folder":false,"name":"cat","path":"me/Events/e2.pdf","person":"cat"},{"folder":true,"name":"dan","path":"me/Events/Never opened","person":"dan"}]}"#;

fn real(body: &str) -> Json {
    serde_json::from_str(body).expect("a real server answer")
}

/// Starts the move of f1 into Team plans and feeds the answers in the order the server sends them
/// (the drive's members first, then the sharing).
fn started(share: Json) -> egui_kittest::Harness<'static, Home> {
    let mut b = home();
    let ctx = egui::Context::default();
    b.send_to(&ctx, vec![Item::File("f1".into())], "+tp01".into(), true);
    let seq = b.moves.drive_move.as_ref().expect("the move waits for the warning").seq;
    b.drive_move_answer(seq, Ok((None, drive_detail())));
    b.drive_move_answer(seq, Ok((Some(0), share)));
    let mut h = egui_kittest::Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(
        |ui, h: &mut Home| {
            h.frame_for_test_with(ui, |h, ui| {
                h.drive_move_ui(ui.ctx());
            })
        },
        b,
    );
    h.run_steps(3);
    h
}

#[test]
fn kittest_card303_move_in_warning_lists_bob_and_the_link() {
    let h = started(real(PREVIEW_A));
    let _ = h.get_by_label_contains("Move \u{201c}Hall hire quote.xlsx\u{201d} into Team plans?");
    let _ = h.get_by_label_contains("bob and anyone with the link will lose access");
    let _ = h.get_by_label_contains("Its sharing ends for good");
    let _ = h.get_by_label_contains("The 4 members of Team plans will have access");
    // Ann is a member: she keeps access, so she is never listed as losing it.
    assert!(h.query_by_label_contains("ann and").is_none() && h.query_by_label_contains("and ann").is_none());
    let _ = h.get_by_label_contains("ann already had it shared with them");
}

#[test]
fn kittest_card303_cancel_moves_nothing_and_move_sends_it() {
    let mut h = started(real(PREVIEW_B));
    assert_eq!(h.state().undo.waiting.len(), 0);
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert!(h.state().moves.drive_move.is_none(), "the question is gone");
    assert_eq!(h.state().undo.waiting.len(), 0, "Cancel sent no move");
    let mut h = started(real(PREVIEW_B));
    h.get_by_label("Move").click();
    h.run_steps(3);
    assert!(h.state().moves.drive_move.is_none());
    assert_eq!(h.state().undo.waiting.len(), 1, "Move sent the move");
}

#[test]
fn kittest_card303_move_in_with_no_shares_is_a_simple_confirm() {
    let h = started(real(PREVIEW_C));
    let _ = h.get_by_label_contains("The 4 members of Team plans will have access");
    assert!(h.query_by_label_contains("will lose access").is_none(), "no loss list");
    assert!(h.query_by_label_contains("ends for good").is_none());
}

#[test]
fn kittest_card303_unreadable_sharing_drops_the_move() {
    let mut b = home();
    let ctx = egui::Context::default();
    b.send_to(&ctx, vec![Item::File("f1".into())], "+tp01".into(), true);
    let seq = b.moves.drive_move.as_ref().unwrap().seq;
    b.drive_move_answer(seq, Ok((None, drive_detail())));
    b.drive_move_answer(seq, Err(None));
    assert!(b.moves.drive_move.is_none() && b.error.is_some(), "fail closed: nothing moves");
}

// 7a review: the server's own words for a refusal it means (400 over 500 items, 409 busy), word for
// word as drives.rs sends them; any other failure keeps "Try again".
#[test]
fn kittest_card303_preview_refusal_shows_the_servers_words() {
    for (status, said, want) in [
        (400, "Too many items to check at once. Move fewer at a time.", "Too many items to check at once. Move fewer at a time."),
        (409, "Couldn't check who has access right now. Try again.", "Couldn't check who has access right now. Try again."),
        (500, "boom", "Couldn't check who has access, so nothing was moved. Try again."),
    ] {
        let mut b = home();
        b.send_to(&egui::Context::default(), vec![Item::File("f1".into())], "+tp01".into(), true);
        let seq = b.moves.drive_move.as_ref().unwrap().seq;
        b.drive_move_answer(seq, Ok((None, drive_detail())));
        b.drive_move_answer(seq, super::drive_move::server_answer(Err((status, said.to_string()))).map(|v| (Some(0), v)));
        assert!(b.moves.drive_move.is_none(), "{status}: nothing moves");
        assert_eq!(b.error.as_deref(), Some(want), "{status}");
    }
}

#[test]
fn kittest_card303_editor_move_out_is_greyed_with_its_reason() {
    let item = Item::File("k1".into());
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 700.0)).build_ui_state(
        move |ui, h: &mut Home| {
            h.frame_for_test_with(ui, |h, ui| {
                h.item_menu(ui, &item);
            })
        },
        home(),
    );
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

#[test]
fn kittest_card303_folder_move_in_shows_the_servers_list_including_a_never_opened_subfolder() {
    let mut b = folder_home();
    let ctx = egui::Context::default();
    b.send_to(&ctx, vec![Item::Folder("me/Events".into())], "+tp01".into(), true);
    let seq = b.moves.drive_move.as_ref().expect("the move waits for the warning").seq;
    b.drive_move_answer(seq, Ok((None, drive_detail())));
    b.drive_move_answer(seq, Ok((Some(0), real(PREVIEW_D))));
    let mut h = egui_kittest::Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(
        |ui, h: &mut Home| {
            h.frame_for_test_with(ui, |h, ui| {
                h.drive_move_ui(ui.ctx());
            })
        },
        b,
    );
    h.run_steps(3);
    let _ = h.get_by_label_contains("3 items inside are shared with 3 people");
    let _ = h.get_by_label_contains("bob and 2 others will lose access");
}

#[test]
fn kittest_card303_folder_move_in_waits_while_the_preview_is_unread_and_drops_when_it_fails() {
    let mut b = folder_home();
    let ctx = egui::Context::default();
    b.send_to(&ctx, vec![Item::Folder("me/Events".into())], "+tp01".into(), true);
    let seq = b.moves.drive_move.as_ref().unwrap().seq;
    b.drive_move_answer(seq, Ok((None, drive_detail())));
    assert!(b.drive_move_ask().is_none(), "no question, so no Move button, until the preview is read");
    b.drive_move_answer(seq, Err(None));
    assert!(b.moves.drive_move.is_none() && b.error.as_deref().is_some_and(|e| e.contains("nothing was moved")), "fail closed: nothing moves");
    assert_eq!(b.undo.waiting.len(), 0);
}

#[test]
fn kittest_card303_a_mixed_selection_is_refused_before_anything_is_sent() {
    let mut b = manager_home();
    let ctx = egui::Context::default();
    let both = vec![Item::File("t1".into()), Item::File("f1".into())];
    b.send_to(&ctx, both.clone(), "me".into(), true);
    assert_eq!(b.error.as_deref(), Some("Move items from a shared drive separately from your other files"));
    assert!(b.moves.drive_move.is_none() && b.moves.pending_move.is_none() && b.undo.waiting.is_empty(), "nothing asked, nothing sent");
    b.error = None;
    b.open_move_to(&ctx, &Item::File("t1".into()), both, true);
    assert!(b.moves.move_to.is_none() && b.error.is_some(), "Move to… refuses too");
}

#[test]
fn kittest_card303_undo_of_a_move_out_asks_before_going_back_in_and_does_nothing_if_unreadable() {
    let mut b = manager_home();
    let ctx = egui::Context::default();
    // The move out of Team plans that is being undone: now in me, was in +tp01.
    b.undo.record("Moved to My files".into(), vec![undo::Step::File { id: "t1".into(), was: "+tp01/Rota.xlsx".into(), now: "me/Rota.xlsx".into() }]);
    b.undo(&ctx);
    let seq = b.moves.drive_move.as_ref().expect("Undo waits for the warning").seq;
    assert!(b.undo.undoing.is_none(), "nothing undone before the answer");
    b.drive_move_answer(seq, Ok((None, drive_detail())));
    b.drive_move_answer(seq, Err(None));
    assert!(b.moves.drive_move.is_none() && b.undo.undoing.is_none(), "unreadable: Undo did nothing");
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
    assert!(b.moves.drive_move.is_some(), "nothing moves before the warning");
    assert!(b.moves.pending_move.is_none(), "one question, not two");
    let mut h = egui_kittest::Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(
        |ui, h: &mut Home| {
            h.frame_for_test_with(ui, |h, ui| {
                h.drive_move_ui(ui.ctx());
            })
        },
        b,
    );
    h.run_steps(3);
    let _ = h.get_by_label_contains("Move \u{201c}Rota.xlsx\u{201d} out of Team plans?");
    let _ = h.get_by_label_contains("Drive members lose access; it becomes yours");
    let _ = h.get_by_label_contains("The 4 members of Team plans will lose access");
    assert_eq!(h.state().undo.waiting.len(), 0);
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert!(h.state().moves.drive_move.is_none());
    assert_eq!(h.state().undo.waiting.len(), 0, "Cancel moved nothing");
}

#[test]
fn kittest_card303_move_out_sends_the_move_on_confirm() {
    let mut b = manager_home();
    b.send_to(&egui::Context::default(), vec![Item::File("t1".into())], "me".into(), true);
    let mut h = egui_kittest::Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(
        |ui, h: &mut Home| {
            h.frame_for_test_with(ui, |h, ui| {
                h.drive_move_ui(ui.ctx());
            })
        },
        b,
    );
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
    assert!(b.moves.move_to.as_ref().is_some_and(|m| m.flow.owners.is_empty()), "no owner question for a drive item");
    let mut h = egui_kittest::Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(
        |ui, h: &mut Home| {
            h.frame_for_test_with(ui, |h, ui| {
                h.move_to_ui(ui.ctx());
                h.drive_move_ui(ui.ctx());
            })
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
    assert!(h.state().moves.drive_move.is_some() && h.state().undo.waiting.is_empty(), "the warning waits, nothing moved");
}

// ---- Round 3: search results, and a drive list that is not loaded (or not up to date) ----

/// A REAL reply of `GET api/files?q=te` for a member of the drive "Team" (captured from the server's
/// route test `a_search_lists_a_drive_file_with_the_drive_path_as_its_folder`; the drive file's
/// folder is the drive path "+d3608b3f", and the server's own admin also sees that folder row).
const SEARCH_REPLY: &str = r##"{"admin":false,"extra_folders":[],"files":[{"changed_by":"ann","folder":"+d3608b3f","id":"cc0105d6670a73db","modified":1796921719,"name":"team-two.txt","owner":"+d3608b3f","role":"owner","shared":false,"size":4,"starred":false,"version":"18eff2c8a4eef00b-4"},{"changed_by":"ann","folder":"ann","id":"6f5e355e8ed3c6ff","modified":1796921719,"name":"quote-shared.txt","owner":"ann","role":"owner","shared":false,"size":4,"starred":false,"version":"18eff2c8a69a2fe3-4"}],"folder_info":{"+d3608b3f":{"colour":"","id":"fa9d82bf56a6716b","owner":"+d3608b3f","role":"owner","shared":false,"sharing":null,"starred":false},"ann":{"colour":"","id":"62d0cbcfad5e9b4f","owner":"ann","role":"owner","shared":false,"sharing":null,"starred":false}},"folders":["+d3608b3f","ann"],"moving":{},"people":[{"colour":"#C2185B","name":"Boss","username":"boss"},{"colour":"#188038","name":"ann","username":"ann"}],"shared":{"files":[],"folders":[],"roles":{}},"space":"ann"}"##;
const DRIVES_REPLY: &str = r#"{"drives":[{"id":"d3608b3f","members":3,"name":"Team","role":"manager"}],"notices":[]}"#;

/// The page after that search, read the way the app reads a listing. `loaded`: the drive list too.
fn searched(loaded: bool) -> Home {
    let mut h = Home { accounts: true, space: "ann".into(), ..Default::default() };
    let (files, folders) = parse_rows(&real(SEARCH_REPLY)).expect("the real reply reads");
    h.files = files;
    h.folders = folders;
    h.finder.search = "te".into();
    if loaded {
        h.drv.drives = Some(drives::parse_drives(&real(DRIVES_REPLY)));
    }
    h
}

fn both() -> Vec<Item> {
    vec![Item::File("cc0105d6670a73db".into()), Item::File("6f5e355e8ed3c6ff".into())]
}

#[test]
fn kittest_card303_search_results_a_mixed_selection_is_refused_with_or_without_the_drive_list() {
    for loaded in [true, false] {
        let mut b = searched(loaded);
        let ctx = egui::Context::default();
        assert!(b.mixed_drive_selection(&both()), "mixed (drive list loaded: {loaded})");
        b.send_to(&ctx, both(), "ann".into(), true);
        assert_eq!(b.error.as_deref(), Some(super::drive_move::MIXED_DRIVE_MOVE), "send_to refuses (loaded: {loaded})");
        b.error = None;
        b.open_move_to(&ctx, &both()[0].clone(), both(), true);
        assert_eq!(b.error.as_deref(), Some(super::drive_move::MIXED_DRIVE_MOVE), "Move to... refuses (loaded: {loaded})");
        assert!(b.moves.move_to.is_none() && b.moves.drive_move.is_none(), "nothing opened or sent");
    }
}

#[test]
fn kittest_card303_search_results_a_drive_file_is_never_shared_one_by_one() {
    for loaded in [true, false] {
        let mut b = searched(loaded);
        let drive_file = Item::File("cc0105d6670a73db".into());
        assert!(!b.may_share_item(&drive_file), "no Share for the drive file (loaded: {loaded})");
        assert!(b.may_share_item(&Item::File("6f5e355e8ed3c6ff".into())), "own file keeps Share");
        // The drive file first, or second: either way the bar has no Share.
        for order in [both(), both().into_iter().rev().collect()] {
            b.selected = order;
            assert!(
                !b.sel_rules().iter().any(|(a, _, _)| matches!(a, items::SelAct::Share)),
                "no Share button with a drive file ticked (loaded: {loaded})"
            );
        }
        b.selected = vec![Item::File("6f5e355e8ed3c6ff".into())];
        assert!(b.sel_rules().iter().any(|(a, on, _)| matches!(a, items::SelAct::Share) && *on), "own file alone keeps Share (loaded: {loaded})");
    }
}

#[test]
fn kittest_card303_a_drive_the_list_does_not_know_is_a_drive_with_no_known_manager() {
    let b = searched(false);
    let drive_file = vec![Item::File("cc0105d6670a73db".into())];
    assert_eq!(b.move_out_reason(&drive_file), Some(starbase_design::ui::drive_move::MOVE_OUT_MANAGER_ONLY), "move out greyed");
    assert!(b.leaves_drive_unallowed(&drive_file, "ann"), "a move out is not allowed");
    assert!(!b.leaves_drive_unallowed(&drive_file, "+d3608b3f"), "inside the same drive is fine");
    // Known drive, Manager: allowed.
    let b = searched(true);
    assert_eq!(b.move_out_reason(&drive_file), None);
    assert!(!b.leaves_drive_unallowed(&drive_file, "ann"));
}

#[test]
fn kittest_card303_move_to_for_an_unknown_drive_says_a_shared_drive_never_the_raw_id() {
    // The server's admin sees the drive's top folder in the listing too: it is no person's "files".
    let mut b = searched(false);
    b.admin = true;
    let ctx = egui::Context::default();
    let one = vec![Item::File("cc0105d6670a73db".into())];
    b.open_move_to(&ctx, &one[0].clone(), one, true);
    let flow = &b.moves.move_to.as_ref().expect("the picker opens").flow;
    assert!(flow.now_in.contains("a shared drive"), "Now in: {}", flow.now_in);
    assert!(!flow.now_in.contains("d3608b3f"), "never the raw id: {}", flow.now_in);
    let places = b.move_places();
    assert!(places.iter().all(|(_, label)| !label.contains("d3608b3f")), "no \"+id's files\" place: {places:?}");
    // Known: the drive's own name.
    let mut b = searched(true);
    b.admin = true;
    let one = vec![Item::File("cc0105d6670a73db".into())];
    b.open_move_to(&ctx, &one[0].clone(), one, true);
    assert!(b.moves.move_to.as_ref().unwrap().flow.now_in.contains("Team"), "Now in: {}", b.moves.move_to.as_ref().unwrap().flow.now_in);
}

// S7b: the "added you" notice, a copy of the server's real `api/drives` reply (drives_recent_tests.rs
// an_added_member_is_told_and_the_notice_goes_with_them), shows once as a two-button toast.
#[test]
fn kittest_card303_added_notice_is_a_toast_with_open_and_dismiss() {
    let reply = r#"{"drives":[{"id":"d3608b3f","members":3,"name":"Family","role":"viewer"}],"notices":[{"kind":"added","drive":"d3608b3f","name":"Family","by":"ann","at":1765400000000}]}"#;
    let mut b = home();
    let ctx = egui::Context::default();
    b.drive_notice_arrived(&ctx, drives::parse_notices(&real(reply)));
    let m = starbase_design::ui::message_bar::current(&ctx).expect("a toast");
    assert!(m.text.ends_with("added you to the shared drive Family"), "{}", m.text);
    assert_eq!((m.action.as_deref(), m.second.as_deref()), (Some("Open"), Some("Dismiss")));
    assert_eq!(b.drv.drive_notice.as_ref().map(|n| n.0.as_str()), Some("d3608b3f"));
    // A later drives reload (any change reloads it) doesn't say it again this visit.
    starbase_design::ui::message_bar::clear(&ctx, drives::NOTICE_OWNER);
    b.drive_notice_arrived(&ctx, drives::parse_notices(&real(reply)));
    assert!(starbase_design::ui::message_bar::current(&ctx).is_none(), "told once");
    assert!(b.drv.drive_notice_queue.is_empty(), "told once: nothing is waiting to be shown again");
    assert!(drives::parse_notices(&real(r#"{"drives":[],"notices":[]}"#)).is_empty());
}

// S7b review: several notices are shown one after another; Open and Dismiss close only the one
// shown, and a kind the app does not show yet is never queued (so never cleared).
#[test]
fn kittest_card303_notices_show_one_after_another_and_dismiss_clears_only_the_shown_one() {
    let reply = r#"{"drives":[],"notices":[{"kind":"added","drive":"d1","name":"Family","by":"ann","at":1},{"kind":"added","drive":"d2","name":"Work","by":"ann","at":2},{"drive":"d3","name":"Mine now","at":3}]}"#;
    let list = drives::parse_notices(&real(reply));
    assert_eq!(list.iter().map(|n| n.0.as_str()).collect::<Vec<_>>(), ["d1", "d2"], "the kind-less notice is never taken");
    let mut b = home();
    let ctx = egui::Context::default();
    b.drive_notice_arrived(&ctx, list);
    let text = |ctx: &egui::Context| starbase_design::ui::message_bar::current(ctx).map(|m| m.text);
    assert!(text(&ctx).unwrap().ends_with("Family"));
    assert_eq!(b.drv.drive_notice_queue.len(), 1, "Work waits");
    b.drive_notice_closed(&ctx, false);
    assert!(text(&ctx).unwrap().ends_with("Work"), "Dismiss shows the next one");
    assert_eq!(b.drv.drive_notice.as_ref().map(|n| n.0.as_str()), Some("d2"));
    b.drive_notice_closed(&ctx, false);
    assert!(b.drv.drive_notice.is_none() && b.drv.drive_notice_queue.is_empty());
}

// ---- Card 303 slice 7b: the grey "in <drive>" line on Search, Recent and Starred rows ----

#[test]
fn kittest_card303_search_recent_starred_rows_say_in_the_drive() {
    let drive_file = || FileRow { id: "cc0105d6670a73db".into(), ..Default::default() };
    let mut b = searched(true);
    let (own, drv) = (b.file("6f5e355e8ed3c6ff").cloned().unwrap(), b.file("cc0105d6670a73db").cloned().unwrap());
    assert_eq!(b.drive_row_line(&drv).as_deref(), Some("in Team"), "search: the drive file names its drive");
    assert_eq!(b.drive_row_line(&own), None, "search: my own file has no drive line");
    assert_eq!(b.card_sub_text(&drv), "in Team", "the card shows the same line");
    // Recent and Starred, no search text.
    b.finder.search.clear();
    for v in [View::Recent, View::Starred] {
        b.view = Some(v);
        assert_eq!(b.drive_row_line(&drv).as_deref(), Some("in Team"));
        assert_eq!(b.drive_row_line(&own), None);
    }
    // Inside the drive's own page the folder is already named: no line.
    b.view = Some(View::Drive("d3608b3f".into(), "+d3608b3f".into()));
    assert_eq!(b.drive_row_line(&drv), None, "no line on the drive's own page");
    // The drive list not loaded: a generic name, never the raw id.
    let mut b = searched(false);
    assert_eq!(b.drive_row_line(&drv).as_deref(), Some("in a shared drive"));
    b.finder.search.clear();
    assert!(b.drive_row_line(&drive_file()).is_none(), "My files view: nothing");
}

// S7b: a drive file's menu in Search/Recent/Starred has "Show in <drive>" (and no Share); it opens the folder.
#[test]
fn kittest_card303_drive_file_menu_has_show_in_the_drive() {
    let menu = |b: Home, id: &str| {
        let item = Item::File(id.into());
        let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 700.0)).build_ui_state(
            move |ui, h: &mut Home| {
                h.frame_for_test_with(ui, |h, ui| {
                    h.item_menu(ui, &item);
                })
            },
            b,
        );
        h.run_steps(3);
        (h.query_by_label_contains("Show in Team").is_some(), h.query_by_label("Share…").is_some())
    };
    assert_eq!(menu(searched(true), "cc0105d6670a73db"), (true, false), "drive file: Show in Team, no Share");
    assert_eq!(menu(searched(true), "6f5e355e8ed3c6ff"), (false, true), "own file: Share, no Show in");
    let mut b = searched(true);
    assert_eq!(b.show_in_drive_target(&Item::File("cc0105d6670a73db".into())), Some(("d3608b3f".to_string(), "+d3608b3f".to_string())));
    b.finder.search.clear();
    assert_eq!(b.show_in_drive_target(&Item::File("cc0105d6670a73db".into())), None, "not in a listing");
    b.view = Some(View::Starred);
    assert!(b.show_in_drive_target(&Item::File("cc0105d6670a73db".into())).is_some());
}

// Card 348 H1c (review of #1394): when the bar times out on a notice, it is not shown again this
// visit, and the next waiting one takes its place.
#[test]
fn kittest_card348_a_notice_the_bar_timed_out_on_is_not_shown_again_and_the_next_one_shows() {
    let reply = r#"{"drives":[],"notices":[{"kind":"added","drive":"d1","name":"Family","by":"ann","at":1},{"kind":"added","drive":"d2","name":"Work","by":"ann","at":2}]}"#;
    let mut b = home();
    let ctx = egui::Context::default();
    b.drive_notice_arrived(&ctx, drives::parse_notices(&real(reply)));
    let text = |ctx: &egui::Context| starbase_design::ui::message_bar::current(ctx).map(|m| m.text);
    assert!(text(&ctx).unwrap().ends_with("Family"), "the first notice shows");
    assert_eq!(b.drv.drive_notice_queue.len(), 1, "Work waits");
    // The bar times out: nothing is on show any more, and no button was clicked.
    starbase_design::ui::message_bar::clear(&ctx, drives::NOTICE_OWNER);
    assert!(text(&ctx).is_none());
    b.drive_notice_ui(&ctx);
    assert!(text(&ctx).unwrap().ends_with("Work"), "the next notice shows after the time-out");
    assert_eq!(b.drv.drive_notice.as_ref().map(|n| n.0.as_str()), Some("d2"));
    assert!(b.drv.drive_notice_queue.is_empty());
    // The timed-out one is not queued again by a later reload of the drives.
    b.drive_notice_arrived(&ctx, drives::parse_notices(&real(reply)));
    assert!(b.drv.drive_notice_queue.is_empty(), "Family is not shown again this visit");
    assert_eq!(b.drv.drive_notice.as_ref().map(|n| n.0.as_str()), Some("d2"));
}

// Card 348 H1c: the drive answers reach the screen's memory through the inbox, in the order they
// arrive, and a failed one leaves the box open with the server's words (then a retry can work).
#[test]
fn kittest_card348_drive_answers_in_the_inbox_set_the_drives_and_a_refusal_reopens_the_box() {
    let reply = r#"{"drives":[{"id":"d3608b3f","members":3,"name":"Family","role":"viewer"}],"notices":[]}"#;
    let mut b = home();
    let ctx = egui::Context::default();
    let said = |b: &Home, r: drives::Reply| b.inbox.borrow_mut().push(Reply::Drive(r));
    said(&b, drives::Reply::List(Some(drives::parse_drives(&real(reply))), Vec::new(), false));
    b.logic(&ctx);
    assert_eq!(b.drv.drives.as_ref().map(|d| d.iter().map(|d| d.name.as_str()).collect::<Vec<_>>()), Some(vec!["Family"]));
    // The server refuses a new drive: the box opens again with its words.
    said(&b, drives::Reply::Made(Err("A drive with that name already exists.".into())));
    b.logic(&ctx);
    assert_eq!(b.drv.new_drive.as_deref(), Some(""));
    assert_eq!(b.drv.new_drive_err.as_deref(), Some("A drive with that name already exists."));
    // A failed reload (no answer) shows no drives section instead of a stale one.
    said(&b, drives::Reply::List(None, Vec::new(), true));
    b.logic(&ctx);
    assert!(b.drv.drives.is_none());
}
