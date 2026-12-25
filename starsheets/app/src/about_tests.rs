//! Card 540: Sheets has the one About window and never GridCraft's.
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::json;

use crate::shell::{self, Shell};

type Sheet = Harness<'static, (SheetApp, Shell)>;

fn sheet() -> Sheet {
    let mut session = gridcraft_engine::Session::new();
    session.new_workbook();
    let app = SheetApp::new(session, Services::default());
    let mut h = Harness::builder().with_size(egui::vec2(1280.0, 800.0)).with_accessibility_check(false).build_ui_state(
        |ui, (app, shell): &mut (SheetApp, Shell)| {
            egui_extras::install_image_loaders(ui.ctx());
            app.logic(ui.ctx());
            shell.ui(app, ui);
            app.ui(ui);
            shell::own_about(app, ui.ctx());
        },
        (app, Shell::default()),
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
