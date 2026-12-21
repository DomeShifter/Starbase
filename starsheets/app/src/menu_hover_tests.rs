//! Card 396 slice 2: hovering a menu row shows its sentence (File, Edit and View have one for every
//! row). A greyed row shows the same tip, a row with no sentence yet shows none, and a row whose
//! label has `{row}` in it is looked up by the raw label.

use egui_kittest::kittest::{NodeT, Queryable};
use gridcraft_ui_egui::{Services, SheetApp};

use crate::menu_help::describe;
use crate::shell::{Item, MENUS, menu_items};

fn app() -> SheetApp {
    let mut app = SheetApp::new(gridcraft_engine::Session::new(), Services::default());
    app.session.execute("file.new", serde_json::json!({})).unwrap();
    app.fonts_ready = true;
    app
}

/// The items of a menu or of one sub-menu ("Edit", or "Edit" then "Move").
fn items(menu: &str, sub: Option<&str>) -> &'static [Item] {
    let (_, top) = MENUS.iter().find(|(t, _)| *t == menu).unwrap();
    let Some(name) = sub else { return top };
    top.iter()
        .find_map(|i| match i {
            Item::Sub(l, s) if *l == name => Some(*s),
            _ => None,
        })
        .unwrap()
}

/// Draws the rows as the menu does, with the tooltip delay switched off (the harness clock moves
/// by step_dt per step, so a delay would only make the test guess a step count).
fn menu(menu: &str, sub: Option<&str>) -> egui_kittest::Harness<'static, SheetApp> {
    let path = sub.map_or(menu.to_string(), |s| format!("{menu} › {s}"));
    let rows = items(menu, sub);
    let h = egui_kittest::Harness::builder().with_size(egui::vec2(700.0, 900.0)).allow_missing_glyphs().build_ui_state(
        move |ui, app: &mut SheetApp| {
            menu_items(app, ui, rows, &path);
        },
        app(),
    );
    h.ctx.all_styles_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    h
}

/// Every label on screen, for a failure message that says what the screen did show.
fn labels(h: &egui_kittest::Harness<'static, SheetApp>) -> Vec<String> {
    h.query_all_by_role(egui::accesskit::Role::Button).filter_map(|n| n.accesskit_node().label().map(|s| s.to_string())).collect()
}

fn hover(h: &mut egui_kittest::Harness<'static, SheetApp>, row: &str) {
    h.run();
    let found = h.query_all_by_role(egui::accesskit::Role::Button).filter(|n| n.accesskit_node().label().is_some_and(|l| l.contains(row))).count();
    assert_eq!(found, 1, "row {row:?}: buttons on screen: {:?}", labels(h));
    h.get_by_label_contains(row).hover();
    h.run_steps(6);
}

#[test]
fn hovering_an_enabled_row_shows_its_sentence() {
    let mut h = menu("Edit", Some("Move"));
    hover(&mut h, "Row down");
    let s = describe("Edit › Move › Row down").unwrap();
    assert!(h.query_by_label(s).is_some(), "tip {s:?} not shown");
}

#[test]
fn a_greyed_row_shows_the_same_kind_of_tip() {
    let mut h = menu("Edit", Some("Move"));
    // Positive control: with A1 selected "Row up" is greyed and "Row down" is not.
    h.run();
    assert!(h.get_by_label_contains("Row up").accesskit_node().is_disabled(), "{:?}", labels(&h));
    assert!(!h.get_by_label_contains("Row down").accesskit_node().is_disabled());
    hover(&mut h, "Row up");
    let s = describe("Edit › Move › Row up").unwrap();
    assert!(h.query_by_label(s).is_some(), "greyed row: tip {s:?} not shown");
}

#[test]
fn a_row_with_a_row_number_in_its_label_is_found_by_its_raw_label() {
    let mut h = menu("View", Some("Freeze"));
    hover(&mut h, "Up to row 1");
    let s = describe("View › Freeze › Up to row {row}").unwrap();
    assert!(h.query_by_label(s).is_some(), "tip {s:?} not shown");
}

#[test]
fn a_top_level_row_of_the_menu_shows_its_sentence() {
    let mut h = menu("File", None);
    hover(&mut h, "Open");
    assert!(h.query_by_label(describe("File › Open").unwrap()).is_some());
}

#[test]
fn a_row_with_no_sentence_yet_shows_no_tip() {
    // Positive control above: the same harness shows a tip for a row that has one.
    let mut h = menu("Insert", Some("Rows"));
    assert!(describe("Insert › Rows › Insert row above").is_none(), "pick another row: it has a sentence now");
    hover(&mut h, "Insert row above");
    let tips: Vec<String> = ["Insert › Function › SUM", "Edit › Redo"].iter().filter_map(|p| describe(p)).map(str::to_string).collect();
    assert!(tips.iter().all(|t| h.query_by_label(t).is_none()));
    // Nothing but the menu rows is on screen: no tooltip node carries a sentence-sized label.
    assert!(h.query_all_by_role(egui::accesskit::Role::Tooltip).next().is_none(), "a tooltip is shown for a row without a sentence");
}

#[test]
fn every_row_of_file_edit_and_view_has_a_sentence() {
    fn walk(items: &[Item], path: &str, missing: &mut Vec<String>) {
        for i in items {
            match i {
                Item::Cmd(l, ..) | Item::CmdWith(l, ..) if describe(&format!("{path} › {l}")).is_none() => missing.push(format!("{path} › {l}")),
                Item::Sub(l, s) => walk(s, &format!("{path} › {l}"), missing),
                _ => {}
            }
        }
    }
    let mut missing = Vec::new();
    for (t, rows) in MENUS.iter().filter(|(t, _)| ["File", "Edit", "View"].contains(t)) {
        walk(rows, t, &mut missing);
    }
    assert!(missing.is_empty(), "no sentence: {missing:?}");
}

#[test]
fn a_row_in_a_sub_menu_opened_from_the_menu_shows_its_sentence() {
    // The whole Edit menu, as the menu bar draws it: the path of the sub-menu is built on the way down.
    let mut h = menu("Edit", None);
    h.run();
    h.get_by_label_contains("Move").click();
    h.run_steps(4);
    let found = h.query_all_by_role(egui::accesskit::Role::Button).any(|n| n.accesskit_node().label().is_some_and(|l| l.contains("Row down")));
    assert!(found, "the Move sub-menu did not open: {:?}", labels(&h));
    h.get_by_label_contains("Row down").hover();
    h.run_steps(6);
    let s = describe("Edit › Move › Row down").unwrap();
    assert!(h.query_by_label(s).is_some(), "tip {s:?} not shown in the sub-menu");
}
