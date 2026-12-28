//! Card 303 slice 4 kittests: the Shared drives side-menu part, browsing a drive, its crumbs,
//! the Viewer's greyed New and the drive Bin's buttons by role.

use egui::vec2;
use egui_kittest::kittest::{NodeT, Queryable};

use super::drives::{DRIVE_BIN_MANAGER_ONLY, DRIVE_VIEW_ONLY, DriveInfo};
use super::*;

fn drive(id: &str, name: &str, role: &str, members: u64) -> DriveInfo {
    DriveInfo { id: id.into(), name: name.into(), role: role.into(), members, changed: 0 }
}

/// Me with my own files, a folder Sam shared with me, and three drives (Manager, Viewer, Editor).
fn with_drives() -> Home {
    let mut h = Home { accounts: true, space: "me".into(), ..Default::default() };
    for (p, role) in [
        ("me", "owner"),
        ("sam", "view"),
        ("sam/Holiday", "view"),
        ("+tp01", "owner"),
        ("+tp01/Budgets", "owner"),
        ("+al02", "view"),
        ("+ks03", "edit"),
    ] {
        h.folders.push(FolderRow { path: p.into(), role: role.into(), ..Default::default() });
    }
    h.shared_folders = vec!["sam/Holiday".into()];
    h.drv.drives =
        Some(vec![drive("al02", "Allotment society", "view", 9), drive("ks03", "Kids' school", "edit", 12), drive("tp01", "Team plans", "owner", 4)]);
    h
}

fn menu(home: Home, size: egui::Vec2) -> egui_kittest::Harness<'static, Home> {
    let mut h = egui_kittest::Harness::builder().with_size(size).build_ui_state(
        move |ui, h: &mut Home| {
            h.frame_for_test_with(ui, |h, ui| {
                h.left_ui(ui, size.y - 80.0);
            })
        },
        home,
    );
    h.run_steps(3);
    h
}

fn tops(h: &egui_kittest::Harness<'_, Home>) -> Vec<String> {
    let rows: Vec<String> = serde_json::from_value(h.state().ftree.snapshot()["rows"].clone()).unwrap_or_default();
    rows.iter().filter_map(|id| h.state().ftree.node(id)).filter(|n| n.parent.is_none()).map(|n| n.name.clone()).collect()
}

#[test]
fn kittest_card303_drives_section_sits_below_shared_with_me() {
    let h = menu(with_drives(), vec2(1280.0, 800.0));
    let t = tops(&h);
    let shared = t.iter().position(|n| n == "Shared with me").expect("Shared with me");
    let drives = t.iter().position(|n| n == "Shared drives").expect("Shared drives heading");
    assert_eq!(drives, shared + 1, "Shared drives comes right below Shared with me: {t:?}");
    let nodes = h.state().tree_nodes();
    let names: Vec<&str> =
        nodes.iter().filter(|n| n.parent.as_deref() == Some(crate::foldertree::sources::HEAD_DRIVES)).map(|n| n.name.as_str()).collect();
    assert_eq!(names, ["Allotment society", "Kids' school", "Team plans"], "drives listed by name");
    let team = nodes.iter().find(|n| n.id == "d:+tp01").expect("Team plans row");
    assert_eq!(h.state().ftree.note(team).as_deref(), Some("Manager"), "the role shows on the row");
    assert!(nodes.iter().any(|n| n.id == "d:+tp01/Budgets" && n.parent.as_deref() == Some("d:+tp01")), "folders inside a drive");
}

#[test]
fn kittest_card303_drive_rows_open_the_drive() {
    assert_eq!(sidebar::id_view("d:+tp01/Budgets"), Some(View::Drive("tp01".into(), "+tp01/Budgets".into())));
    assert_eq!(sidebar::id_view("h:drives"), Some(View::Drives));
    assert_eq!(sidebar::view_id(&View::Drive("tp01".into(), "+tp01".into())).as_deref(), Some("d:+tp01"));
}

#[test]
fn kittest_card303_viewer_sees_new_greyed_with_its_reason() {
    let mut home = with_drives();
    home.view = Some(View::Drive("al02".into(), "+al02".into()));
    let h = menu(home, vec2(1280.0, 800.0));
    assert!(h.state().view_only(), "a Viewer's drive is view-only");
    assert!(h.state().here().is_none(), "nothing new goes into a Viewer's drive");
    let t = house::targets(&h.ctx);
    assert!(t.get("drive:menu:new:reason").is_some(), "the reason shows under the greyed New");
    let new = h.query_by_label("New").expect("New is drawn, never hidden");
    assert!(new.accesskit_node().is_disabled(), "a Viewer's New is greyed");
    assert!(h.query_by_label(DRIVE_VIEW_ONLY).is_some(), "reason words: {DRIVE_VIEW_ONLY}");
}

#[test]
fn kittest_card303_editor_new_is_live() {
    let mut home = with_drives();
    home.view = Some(View::Drive("ks03".into(), "+ks03".into()));
    let h = menu(home, vec2(1280.0, 800.0));
    assert!(!h.state().view_only());
    assert_eq!(h.state().here().as_deref(), Some("+ks03"));
}

fn bin_page(mut home: Home, id: &str) -> egui_kittest::Harness<'static, Home> {
    home.view = Some(View::DriveBin(id.into()));
    home.seed_bin(vec![BinRow {
        name: "trip.pdf".into(),
        original: format!("+{id}/Trips/trip.pdf"),
        deleted: 0,
        folder: false,
        ..Default::default()
    }]);
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
        |ui, h: &mut Home| {
            h.frame_for_test_with(ui, |h, ui| {
                h.bin_ui(ui);
            })
        },
        home,
    );
    h.run_steps(3);
    h
}

#[test]
fn kittest_card303_editor_bin_restores_but_cannot_delete_for_good() {
    let h = bin_page(with_drives(), "ks03");
    assert!(!h.state().bin_purge_allowed(), "Editor: Delete forever and Empty bin are greyed");
    let t = house::targets(&h.ctx);
    assert!(t.get("bin:restore:trip.pdf").is_some(), "Restore is there");
    assert!(t.get("bin:purge:trip.pdf").is_some(), "Delete forever is drawn, greyed, never hidden");
    assert!(h.query_by_label(DRIVE_BIN_MANAGER_ONLY).is_some(), "the reason shows");
    assert_eq!(h.state().bin_query(), "drive=ks03");
}

#[test]
fn kittest_card303_manager_bin_has_all_three() {
    let h = bin_page(with_drives(), "tp01");
    assert!(h.state().bin_purge_allowed(), "Manager: Delete forever and Empty bin work");
    let t = house::targets(&h.ctx);
    assert!(t.get("bin:restore:trip.pdf").is_some() && t.get("bin:purge:trip.pdf").is_some());
    assert!(h.query_by_label(DRIVE_BIN_MANAGER_ONLY).is_none(), "no reason line for a Manager");
}

#[test]
fn kittest_card303_drawer_640_lists_the_drives() {
    let h = menu(with_drives(), vec2(640.0, 800.0));
    let t = tops(&h);
    assert!(t.iter().any(|n| n == "Shared drives"), "{t:?}");
}

#[test]
fn kittest_card303_crumbs_show_the_drive_name() {
    let mut home = with_drives();
    home.view = Some(View::Drive("tp01".into(), "+tp01/Budgets".into()));
    let words: Vec<String> = home.title().into_iter().map(|p| p.0).collect();
    assert_eq!(words, ["Shared drives", "Team plans", "Budgets"]);
    assert_eq!(home.up_view(), Some(View::Drive("tp01".into(), "+tp01".into())));
    home.view = Some(View::DriveBin("tp01".into()));
    let words: Vec<String> = home.title().into_iter().map(|p| p.0).collect();
    assert_eq!(words, ["Shared drives", "Team plans", "Bin"]);
}

fn page(home: Home) -> egui_kittest::Harness<'static, Home> {
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
        |ui, h: &mut Home| {
            h.frame_for_test_with(ui, |h, ui| {
                h.drives_page_ui(ui);
            })
        },
        home,
    );
    h.run_steps(3);
    h
}

#[test]
fn kittest_card303_drives_page_is_a_table_with_a_new_button() {
    let h = page(with_drives());
    let t = house::targets(&h.ctx);
    assert!(t.get("drive:drives:row:Team plans").is_some() && t.get("drive:drives:new").is_some());
    for n in ["Allotment society", "Kids' school"] {
        assert!(t.get(&format!("drive:drives:row:{n}")).is_some(), "row {n}");
    }
}

#[test]
fn kittest_card303_new_shared_drive_opens_a_named_dialog() {
    let mut home = with_drives();
    home.drv.new_drive = Some("Allotment committee".into());
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
        |ui, h: &mut Home| {
            h.frame_for_test_with(ui, |h, ui| {
                h.new_drive_ui(ui.ctx());
            })
        },
        home,
    );
    h.run_steps(3);
    assert!(h.query_by_label("Create").is_some() && h.query_by_label("Cancel").is_some());
    assert!(h.query_by_label("You'll be its Manager. You can add people next.").is_some());
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert!(h.state().drv.new_drive.is_none(), "Cancel closes the dialog");
}

/// Enter without a name makes nothing, and the box can still be typed in (card 595).
#[test]
fn enter_in_an_empty_new_drive_box_keeps_the_keyboard() {
    let mut home = with_drives();
    home.drv.new_drive = Some(String::new());
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .build_ui_state(|ui, h: &mut Home| h.frame_for_test_with(ui, |h, ui| h.new_drive_ui(ui.ctx())), home);
    h.run_steps(4);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    h.event(egui::Event::Text("Team".into()));
    h.run_steps(3);
    assert_eq!(h.state().drv.new_drive.as_deref(), Some("Team"));
}

/// Data review Low (card 303 round 1): Empty bin in My bin, then a drive's Bin as its Manager:
/// the old dialog must be gone and Yes must never empty the drive's bin.
#[test]
fn kittest_card303_stale_empty_bin_dialog_never_empties_a_drive_bin() {
    use super::driver::{Driver, FakeServer};
    use crate::store::Method;
    let s = FakeServer::new();
    let mut d = Driver::drive(&s);
    d.home_mut().drv.drives = Some(vec![drive("tp01", "Team plans", "owner", 4)]);
    d.home_mut().view = Some(View::Bin);
    d.home_mut().seed_bin(vec![BinRow { name: "a.pdf".into(), original: "a.pdf".into(), deleted: 0, folder: false, ..Default::default() }]);
    d.frames(4);
    d.click("Empty bin");
    d.frames(4);
    d.expect_text("Empty your bin?");
    d.home_mut().view = Some(View::DriveBin("tp01".into()));
    d.frames(6);
    d.expect_no_text("Empty your bin?");
    d.expect_no_text("Empty the bin of");
    assert!(d.home().purge.confirm.is_none(), "the dialog for My bin is closed");
    assert!(s.sent(Method::Delete, "api/bin").is_empty(), "no DELETE was sent for the drive bin");
}

/// The real order: refresh() runs before the first files reply says the server has accounts, so
/// the drives are asked for when that reply arrives (the browser never showed the section).
#[test]
fn kittest_card303_drives_load_once_the_first_files_reply_sets_accounts() {
    use super::driver::{Driver, FakeServer};
    use crate::store::Method;
    let s = FakeServer::new();
    s.on(Method::Get, "api/files", serde_json::json!({"space": "me", "files": [], "folders": []}));
    s.on(Method::Get, "api/drives", serde_json::json!({"drives": [{"id": "tp01", "name": "Team plans", "role": "manager", "members": 4}]}));
    let mut d = Driver::new(&s);
    for _ in 0..4 {
        d.idle("first loads");
    }
    assert!(!s.sent(Method::Get, "api/drives").is_empty(), "the drives request was sent after accounts became true");
    let names: Vec<String> = d.home().drv.drives.iter().flatten().map(|x| x.name.clone()).collect();
    assert_eq!(names, ["Team plans"], "the drives section has its drive");
    assert_eq!(d.home().drv.drives.as_ref().unwrap()[0].role, "owner", "the server's `manager` is read as the app's owner");
}

fn main_page(mut home: Home, view: View) -> egui_kittest::Harness<'static, Home> {
    home.view = Some(view);
    if home.bin_view() {
        home.seed_bin(vec![BinRow {
            name: "trip.pdf".into(),
            original: "+ks03/Trips/trip.pdf".into(),
            deleted: 0,
            folder: false,
            ..Default::default()
        }]);
    }
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
        |ui, h: &mut Home| {
            h.frame_for_test_with(ui, |h, ui| {
                h.main_ui(ui);
            })
        },
        home,
    );
    h.run_steps(4);
    h
}

/// A drive's page is not a personal folder: no owner line, no Share, a Members button, and the
/// role bar says what I am. (A Viewer's folder used to read "owner (removed account)" + Share.)
#[test]
fn kittest_card303_drive_page_has_members_not_share_or_owner() {
    for (id, role_line) in [("al02", "You're a Viewer"), ("ks03", "You're an Editor"), ("tp01", "You're a Manager")] {
        let h = main_page(with_drives(), View::Drive(id.into(), format!("+{id}")));
        assert!(h.query_by_label("Share").is_none(), "{id}: a drive page has no Share");
        assert!(house::targets(&h.ctx).get("drive:share").is_none(), "{id}: no Share pill drawn");
        assert!(h.query_by_label_contains("owner").is_none(), "{id}: no owner line");
        assert!(h.query_by_label_contains("can share").is_none(), "{id}: no line about who can share");
        assert!(h.query_by_label("Members").is_some(), "{id}: Members button");
        assert!(h.query_by_label(role_line).is_some(), "{id}: role bar says {role_line}");
    }
}

/// An Editor's Empty bin (top of the page) is drawn greyed with its reason; a Manager's is live.
#[test]
fn kittest_card303_editor_empty_bin_is_disabled_with_its_reason() {
    let h = main_page(with_drives(), View::DriveBin("ks03".into()));
    let empty = h.get_by_label("Empty bin");
    assert!(empty.accesskit_node().is_disabled(), "an Editor's Empty bin is greyed");
    assert_eq!(h.state().head_shown["action_reason"], DRIVE_BIN_MANAGER_ONLY, "its reason is on the button");
    assert_eq!(DRIVE_BIN_MANAGER_ONLY, "Only a Manager can delete forever");
    assert!(h.query_by_label(DRIVE_BIN_MANAGER_ONLY).is_some(), "the reason shows on the page");
    let m = main_page(with_drives(), View::DriveBin("tp01".into()));
    assert!(!m.get_by_label("Empty bin").accesskit_node().is_disabled(), "a Manager's Empty bin is live");
}

/// Card 303 data review round 3: a file inside a drive is never shared one by one, by any route
/// (right-click, details panel, selection bar), even for a Manager. A file in my own space still is.
#[test]
fn kittest_card303_no_share_route_offers_share_for_a_drive_file() {
    let mk = || {
        let mut home = with_drives();
        home.files.push(FileRow {
            id: "fdrive".into(),
            name: "plan.csv".into(),
            folder: "+tp01/Budgets".into(),
            role: "owner".into(),
            ..Default::default()
        });
        home.files.push(FileRow { id: "fmine".into(), name: "mine.csv".into(), folder: "me".into(), role: "owner".into(), ..Default::default() });
        home
    };
    let mut home = mk();
    let drive_file = Item::File("fdrive".into());
    let mine = Item::File("fmine".into());
    // The one rule (the details panel reads it).
    assert!(!home.may_share_item(&drive_file), "details panel: no Share for a drive file");
    assert!(home.may_share_item(&mine), "own file keeps Share");
    // Selection bar.
    let share_on = |h: &Home| h.sel_rules().into_iter().find(|(a, _, _)| matches!(a, items::SelAct::Share)).is_some_and(|(_, on, _)| on);
    home.selected = vec![drive_file.clone()];
    assert!(!share_on(&home), "selection bar: Share off for a drive file");
    home.selected = vec![mine.clone()];
    assert!(share_on(&home), "selection bar: Share on for own file");
    // Right-click menu.
    for (item, expect) in [(drive_file, false), (mine, true)] {
        let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 600.0)).build_ui_state(
            move |ui, h: &mut Home| {
                h.frame_for_test_with(ui, |h, ui| {
                    h.item_menu(ui, &item);
                })
            },
            mk(),
        );
        h.run_steps(3);
        assert_eq!(h.query_by_label("Share…").is_some(), expect, "right-click Share present = {expect}");
    }
}

// ---- Card 303 slice 5: members window, leave / delete, Last changed, Share in the bar ----

fn asked_of(d: &DriveInfo) -> super::drives::AskedOf {
    super::drives::AskedOf { id: d.id.clone(), name: d.name.clone(), members_no: 0 }
}

/// The server's real answers (words copied from crates/server/src/drives.rs).
fn detail_json() -> Json {
    serde_json::json!({"id": "tp01", "name": "Team plans", "role": "manager", "version": 3, "members": [
        {"username": "me", "name": "Me", "role": "manager"},
        {"username": "ann", "name": "Ann Price", "role": "manager"},
        {"username": "bob", "name": "Bob Turner", "role": "editor"}]})
}

fn users_json() -> Json {
    serde_json::json!([{"username": "me", "name": "Me", "colour": "#112233"}, {"username": "ann", "name": "Ann Price", "colour": "#445566"},
        {"username": "bob", "name": "Bob Turner", "colour": "#778899"}, {"username": "cat", "name": "Cat", "colour": "#aabbcc"}])
}

fn open_members(role: &str) -> egui_kittest::Harness<'static, Home> {
    let mut home = with_drives();
    let d = home.drv.drives.as_ref().unwrap().iter().find(|d| d.role == role).cloned().unwrap();
    let ctx = egui::Context::default();
    home.open_drive_members(&ctx, &d);
    let is_manager = matches!(role, "owner");
    // The first opening of the window is number 1.
    home.take_drive_detail(
        1,
        if is_manager {
            detail_json()
        } else {
            serde_json::json!({"role": "viewer", "members": [{"username": "ann", "name": "Ann Price", "role": "manager"}]})
        },
    );
    home.take_drive_users(1, users_json());
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
        |ui, h: &mut Home| {
            h.frame_for_test_with(ui, |h, ui| {
                h.drive_members_ui_for_test(ui.ctx());
            })
        },
        home,
    );
    h.run_steps(4);
    h
}

#[test]
fn kittest_card303_a_manager_sees_the_member_list_with_roles() {
    let h = open_members("owner");
    let any = |t: &str| h.query_all_by_label_contains(t).next().is_some();
    assert!(any("Team plans"), "window named after the drive");
    assert!(any("Ann Price") && any("Bob Turner"), "members listed");
    assert!(any("Manager") && any("Editor"), "roles in words");
}

#[test]
fn kittest_card303_a_viewer_reads_the_list_and_cannot_change_it() {
    let h = open_members("view");
    assert!(h.query_by_label("Only a Manager can add people, change roles or remove members.").is_some());
    assert!(h.query_by_label("Ann Price").is_some());
    assert!(h.query_by_label("Done").is_none(), "no Done: nothing to save");
}

/// Card 578: a member's name can be copied, the role beside it shows the arrow.
#[test]
fn s578_a_members_name_can_be_copied() {
    use crate::pointer_check::over;
    let mut h = open_members("view");
    starbase_design::ui::arrow_over_words(&h.ctx);
    h.run_steps(2);
    assert_eq!(over(&mut h, "Ann Price"), egui::CursorIcon::Text);
    assert_eq!(over(&mut h, "Manager"), egui::CursorIcon::Default);
}

/// Leave: the last Manager of a drive with files is refused in the server's words; of an empty
/// drive the clear warning shows and Enter never confirms; a plain leave goes after a click.
#[test]
fn kittest_card303_leave_flows() {
    let mut home = with_drives();
    let d = home.drv.drives.as_ref().unwrap().iter().find(|d| d.id == "tp01").cloned().unwrap();
    home.drv.drive_ask = Some(super::drives::DriveAsk::new(&d, super::drives::Step::Leave));
    let ctx = egui::Context::default();
    home.take_drive_answer(
        &ctx,
        super::drives::Step::Leave,
        &asked_of(&d),
        409,
        &serde_json::json!({"error": "You're the only Manager and the drive still holds files. Make someone else a Manager first."}),
    );
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
        |ui, h: &mut Home| {
            h.frame_for_test_with(ui, |h, ui| {
                h.drive_ask_ui_for_test(ui.ctx());
            })
        },
        home,
    );
    h.run_steps(3);
    assert!(h.query_by_label_contains("only Manager and the drive still holds files").is_some());
    assert!(h.query_by_label("Leave and delete drive").is_none() && h.query_by_label("Leave").is_none(), "refused: only Close");
    // The empty drive: the second warning.
    let mut home = with_drives();
    home.drv.drive_ask = Some(super::drives::DriveAsk::new(&d, super::drives::Step::Leave));
    home.take_drive_answer(
        &ctx,
        super::drives::Step::Leave,
        &asked_of(&d),
        409,
        &serde_json::json!({"error": "You're the last Manager. Leaving deletes this empty shared drive.", "confirm": "delete"}),
    );
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
        |ui, h: &mut Home| {
            h.frame_for_test_with(ui, |h, ui| {
                h.drive_ask_ui_for_test(ui.ctx());
            })
        },
        home,
    );
    h.run_steps(3);
    assert!(h.query_by_label("Leave and delete drive").is_some(), "clear warning with its own button");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(h.state().drv.drive_ask.as_ref().is_some_and(|a| !a.is_waiting()), "Enter never confirms");
}

#[test]
fn kittest_card303_drives_table_has_a_last_changed_column() {
    let mut home = with_drives();
    home.drv.drives.as_mut().unwrap()[0].changed = 1_700_000_000;
    let h = main_page(home, View::Drives);
    assert!(crate::house::targets(&h.ctx).get(format!("drive:drives:col:{}", super::drives::LAST_CHANGED)).is_some(), "the column heading");
}

#[test]
fn kittest_card303_selection_bar_has_no_share_for_a_drive_file() {
    let mut home = with_drives();
    home.files.push(FileRow { id: "f1".into(), name: "plan.xlsx".into(), folder: "+tp01".into(), role: "owner".into(), ..Default::default() });
    home.selected = vec![Item::File("f1".into())];
    let h = main_page(home, View::Drive("tp01".into(), "+tp01".into()));
    assert!(h.query_by_label("Download").is_some(), "the bar is there");
    assert!(h.query_by_label("Share").is_none(), "no Share at all for a drive file");
}

#[test]
fn kittest_card303_selection_state_lists_no_share_for_a_drive_file() {
    let mut home = with_drives();
    home.files.push(FileRow { id: "f1".into(), name: "plan.xlsx".into(), folder: "+tp01".into(), role: "owner".into(), ..Default::default() });
    home.selected = vec![Item::File("f1".into())];
    let h = main_page(home, View::Drive("tp01".into(), "+tp01".into()));
    let acts = h.state().head_shown["selection"]["actions"].as_array().expect("the selection actions").clone();
    assert!(!acts.is_empty(), "the other actions are listed");
    assert!(acts.iter().all(|a| a["name"] != "share"), "the state the scripts read has no Share either: {acts:?}");
}

#[test]
fn kittest_card303_leave_warning_with_no_other_members_does_not_say_zero_others() {
    let mut home = with_drives();
    let solo = drive("so01", "Solo plans", "owner", 1);
    home.drv.drive_ask = Some(super::drives::DriveAsk::new(&solo, super::drives::Step::Leave));
    let ctx = egui::Context::default();
    home.take_drive_answer(
        &ctx,
        super::drives::Step::Leave,
        &asked_of(&solo),
        409,
        &serde_json::json!({"error": "Leaving deletes this empty shared drive.", "confirm": "delete"}),
    );
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
        |ui, h: &mut Home| {
            h.frame_for_test_with(ui, |h, ui| {
                h.drive_ask_ui_for_test(ui.ctx());
            })
        },
        home,
    );
    h.run_steps(3);
    assert!(h.query_by_label_contains("is empty, so leaving deletes it. This can't be undone here.").is_some(), "plain warning");
    assert!(h.query_by_label_contains("0 other").is_none(), "never '0 other members'");
}

/// Cut + "Paste into folder" into a drive folder: nothing moves at once. Since card 303 step 6
/// the drive's own question (who gains and who loses access, from the server's move-preview)
/// replaces the personal "Change who owns it?" one: the drive owns what is in it either way.
#[test]
fn kittest_card303_paste_into_a_drive_folder_asks_the_drive_question() {
    let mut home = with_drives();
    home.files.push(FileRow { id: "m1".into(), name: "mine.txt".into(), folder: "me".into(), owner: "me".into(), ..Default::default() });
    let ctx = egui::Context::default();
    home.set_clipboard(&ctx, vec![Item::File("m1".into())], true);
    home.paste_into(&ctx, "+tp01/Budgets".into());
    assert!(home.moves.pending_move.is_none(), "the personal owner question is not asked for a drive");
    assert!(home.moves.drive_move.is_some(), "the drive move waits for the server's answers");
    assert!(home.clipboard.is_none(), "a cut clipboard is spent");
}

// ---- Card 303 slice 7b-B part B2: a drive's Activity window ----

/// A real `GET api/drives/<id>/activity` answer (field names as the server sends them), newest first.
fn activity_json(now_ms: i64) -> serde_json::Value {
    serde_json::json!({"activity": [
        {"n": 3, "at": now_ms - 120_000, "kind": "moved_in", "by": "ada", "name": "Ada Lovell", "item": "Budget"},
        {"n": 2, "at": now_ms - 3_600_000, "kind": "added", "by": "ada", "name": "Ada Lovell", "who": "bob", "who_name": "Bob Turner", "role": "viewer"},
        {"n": 1, "at": now_ms - 7_200_000, "kind": "created", "by": "ada", "name": "Ada Lovell"},
        {"n": 0, "at": now_ms - 7_300_000, "kind": "edited", "by": "ada", "name": "Ada Lovell"}
    ], "more": true})
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

/// Bob (a Viewer of Family) with the Activity window open on Family, before any answer.
fn bob_activity() -> Home {
    let mut h = Home { accounts: true, space: "bob".into(), ..Default::default() };
    h.folders.push(FolderRow { path: "+fa01".into(), role: "view".into(), ..Default::default() });
    h.drv.drives = Some(vec![drive("fa01", "Family", "view", 3)]);
    h.drv.drive_activity = Some(super::drives::DriveActivity { id: "fa01".into(), name: "Family".into(), ..Default::default() });
    h
}

fn activity_window(home: Home) -> egui_kittest::Harness<'static, Home> {
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
        |ui, h: &mut Home| {
            h.frame_for_test_with(ui, |h, ui| {
                h.drive_activity_ui_for_test(ui.ctx());
            })
        },
        home,
    );
    h.run_steps(4);
    h
}

fn rows(h: &egui_kittest::Harness<'_, Home>) -> Vec<String> {
    serde_json::from_value(h.state().drives_state()["activity"]["rows"].clone()).unwrap_or_default()
}

#[test]
fn kittest_card303_activity_is_in_the_drive_menu_for_every_role() {
    for id in ["al02", "ks03", "tp01"] {
        let mut h = main_page(with_drives(), View::Drive(id.into(), format!("+{id}")));
        h.get_by_label("More").click();
        h.run_steps(3);
        assert!(h.query_by_label("Activity").is_some(), "{id}: Activity in the More menu");
        h.get_by_label("Activity").click();
        h.run_steps(3);
        let st = h.state().drives_state();
        assert_eq!(st["activity"]["id"], id, "{id}: Activity opened on this drive");
        assert_eq!(st["activity"]["waiting"], true, "{id}: the first page is asked for");
    }
}

#[test]
fn kittest_card303_a_viewer_reads_the_drive_activity_in_plain_words() {
    let mut h = activity_window(bob_activity());
    assert!(h.query_by_label("Activity in Family").is_some(), "window named after the drive");
    h.state_mut().take_drive_activity("fa01", false, 200, &activity_json(now_ms()));
    h.run_steps(3);
    let r = rows(&h);
    assert_eq!(
        r,
        ["Ada Lovell moved Budget into Family · 2 min ago", "Ada Lovell added you to Family · 1 h ago", "Ada Lovell created Family · 2 h ago"],
        "newest first, me as 'you', an unknown kind left out"
    );
    let t = house::targets(&h.ctx);
    assert!(t.get("drive:activity:row:2").is_some() && t.get("drive:activity:row:3").is_none(), "three rows drawn");
    assert!(h.query_by_label("Show older").is_some(), "older lines wait behind Show older");
}

#[test]
fn kittest_card303_activity_older_page_adds_below_and_ends_show_older() {
    let mut home = bob_activity();
    let now = now_ms();
    home.take_drive_activity("fa01", false, 200, &activity_json(now));
    let older = serde_json::json!({"activity": [
        {"n": 0, "at": now - 90_000_000, "kind": "renamed", "by": "bob", "name": "Bob Turner", "item": "Plans", "item2": "Trips"}
    ], "more": false});
    home.take_drive_activity("fa01", true, 200, &older);
    let h = activity_window(home);
    assert_eq!(rows(&h).last().map(String::as_str), Some("You renamed Plans to Trips · yesterday"));
    assert_eq!(rows(&h).len(), 4);
    assert!(h.query_by_label("Show older").is_none(), "no more to show");
}

#[test]
fn kittest_card303_activity_empty_and_not_available() {
    let mut home = bob_activity();
    home.take_drive_activity("fa01", false, 200, &serde_json::json!({"activity": [], "more": false}));
    let h = activity_window(home);
    assert!(h.query_by_label(super::drives::ACTIVITY_EMPTY).is_some(), "empty words");

    let mut home = bob_activity();
    home.take_drive_activity("fa01", false, 404, &serde_json::json!({"error": "That shared drive isn't available."}));
    let h = activity_window(home);
    assert!(h.query_by_label(super::drives::ACTIVITY_GONE).is_some(), "404 words");
    assert!(rows(&h).is_empty() && h.state().drives_state()["activity"]["gone"] == true);
}

#[test]
fn kittest_card303_activity_failed_answer_keeps_rows() {
    let mut home = bob_activity();
    home.take_drive_activity("fa01", false, 200, &activity_json(now_ms()));
    home.take_drive_activity("fa01", true, 500, &serde_json::json!({"error": "Something went wrong."}));
    home.take_drive_activity("zz99", false, 404, &serde_json::json!({}));
    let h = activity_window(home);
    assert_eq!(rows(&h).len(), 3, "a failed or other drive's answer changes nothing");
    assert_eq!(h.state().drives_state()["activity"]["gone"], false);
}
