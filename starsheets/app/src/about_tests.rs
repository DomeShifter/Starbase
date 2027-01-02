//! Card 540: Sheets has the one About window and never GridCraft's.
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;

use crate::shell::{self, Shell};

pub(crate) type Sheet = Harness<'static, (SheetApp, Shell, crate::input::Router)>;

pub(crate) fn sheet() -> Sheet {
    let mut session = gridcraft_engine::Session::new();
    session.new_workbook();
    let mut app = SheetApp::new(session, Services::default());
    app.ui.sheets_keys = true; // as web.rs
    let mut h = Harness::builder().with_size(egui::vec2(1280.0, 800.0)).with_accessibility_check(false).build_ui_state(
        |ui, (app, shell, keys): &mut (SheetApp, Shell, crate::input::Router)| {
            // As web.rs draws it, with the keys sorted before and after the grid.
            let ctx = ui.ctx().clone();
            egui_extras::install_image_loaders(&ctx);
            let mut raw = egui::RawInput { events: ctx.input_mut(|i| std::mem::take(&mut i.events)), ..Default::default() };
            keys.raw_input(&mut raw);
            ctx.input_mut(|i| i.events = raw.events);
            let focus = ctx.memory(|m| m.focused());
            app.logic(&ctx);
            shell.ui(app, ui);
            keys.before_grid(&ctx, focus);
            keys.cell_again(&ctx, app);
            app.ui(ui);
            keys.after_grid(&ctx);
            shell::own_about(app, &ctx);
            keys.end_frame(&ctx);
        },
        (app, Shell::default(), crate::input::Router::default()),
    );
    h.run_steps(4);
    h
}

#[track_caller]
fn ours_only(h: &mut Sheet) {
    for _ in 0..4 {
        h.step();
        assert!(h.query_by_label_contains("About GridCraft").is_none(), "GridCraft's window was drawn");
    }
    assert!(h.query_by_label(&format!("Version {}", starbase_design::about::VERSION)).is_some());
    assert!(h.state().0.dialog.is_none());
}

#[test]
fn help_about_starbase_opens_our_window() {
    let mut h = sheet();
    h.get_by_label("Help").click();
    h.run_steps(3);
    h.get_by_label_contains("About Starbase").click();
    ours_only(&mut h);
}

/// Alt+/ opens the menu search, but not on top of the window.
#[test]
fn no_menu_search_over_the_window() {
    let mut h = sheet();
    let slash = |h: &mut Sheet| {
        h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::Slash);
        h.run_steps(3);
        starbase_cmdsearch::last_state(&h.ctx).open
    };
    starbase_design::about::open(&h.ctx);
    h.run_steps(2);
    assert!(!slash(&mut h));
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(slash(&mut h), "control: the key opens it once the window has gone");
}

/// Ctrl+Shift+V pastes values into the sheet, but not behind the window.
#[test]
fn nothing_is_pasted_behind_the_window() {
    let mut h = sheet();
    let paste = |h: &mut Sheet| {
        let m = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        h.event_modifiers(egui::Event::Paste("pasted".into()), m);
        h.run_steps(3);
        serde_json::to_string(&*h.state().0.session.active().expect("a workbook").wb).expect("json")
    };
    starbase_design::about::open(&h.ctx);
    h.run_steps(2);
    let behind = paste(&mut h);
    assert!(!behind.contains("pasted"), "{behind}");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    let after = paste(&mut h);
    assert!(after.contains("pasted"), "control: it pastes once the window has gone: {after}");
}

#[test]
fn gridcrafts_about_gives_way_to_ours() {
    let mut h = sheet();
    h.state_mut().0.open_dialog("about", json!({}));
    ours_only(&mut h);
}

#[test]
fn no_menu_names_an_engine() {
    let about: Vec<String> = shell::entries().into_iter().map(|e| e.path).filter(|p| p.contains("About") || p.contains("Craft")).collect();
    assert_eq!(about, ["Help › About Starbase"]);
}

/// Open-source licences has GridCraft's notices as they are now. Red after an engine update: run
/// starsheets/scripts/make-licences.py.
#[test]
fn the_licences_page_has_gridcrafts_notices() {
    let page = include_str!("../licences.html");
    for text in [
        include_str!("../../upstream/gridcraft/NOTICE"),
        include_str!("../../upstream/gridcraft/ATTRIBUTION.md"),
        include_str!("../../NOTICE"),
        include_str!("../../crates/spell/data/en-gb/LICENCE-SCOWL.txt"),
        include_str!("../../crates/design/roboto/OFL.txt"),
    ] {
        let shown = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        assert!(page.contains(&shown), "not on the page: {}", text.lines().next().unwrap_or_default());
    }
    assert!(include_str!("../index.html").contains(r#"rel="copy-file" href="licences.html""#), "the site serves it");
}
