//! Card 397 slice 1c (carried from the 1b review): the account part's Backups wiring. When the
//! owner's Backups window ends (its own Save or Close), the account part tells Sheets' part: with a
//! Sheets choice waiting it gets its window back; with nothing waiting its parked draft is dropped.
use super::*;
use starbase_design::settings_catalogue::{Apply, Val, with_state};

use crate::settings::{APP_TAB, DROP_PARKED};

/// Runs the account part's settings window once, with Backups just ended (the dialog is no longer
/// Settings, the Backups tab is the one it was on) and `waiting` Sheets choices pending; returns
/// (Sheets handed its window back, the parked draft is told to go).
fn backups_ends(waiting: bool) -> (bool, bool) {
    ME.with(|m| *m.borrow_mut() = Some(Me { username: "ada".into(), owner: true, ..Me::default() }));
    let mut acc = Account::default();
    acc.settings_tab = 3;
    acc.backup = Some(json!({ "set_up": false }));
    acc.dialog = Dialog::None;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
        |ui, (acc, handed, dropped): &mut (Account, bool, bool)| {
            let ctx = ui.ctx().clone();
            if waiting {
                with_state(&ctx, |s| {
                    s.choose("sheets.formats.locale", Apply::Save, Val::Text("changed".into()));
                });
            }
            acc.settings_ui(&ctx);
            *handed |= starbase_design::ui::take_settings_request(&ctx, &[APP_TAB]).is_some();
            *dropped |= ctx.data_mut(|m| m.remove_temp::<bool>(egui::Id::unique(DROP_PARKED))).is_some();
        },
        (acc, false, false),
    );
    h.run_steps(2);
    let (_, handed, dropped) = h.state();
    (*handed, *dropped)
}

#[test]
fn s397c_backups_ending_with_a_sheets_choice_waiting_hands_sheets_its_window_back() {
    assert_eq!(backups_ends(true), (true, false), "(handed back, draft dropped)");
}

#[test]
fn s397c_backups_ending_with_nothing_waiting_drops_the_parked_draft() {
    assert_eq!(backups_ends(false), (false, true), "(handed back, draft dropped)");
}
