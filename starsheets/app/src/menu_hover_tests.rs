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
fn a_row_with_no_sentence_shows_no_tip() {
    // The same rows drawn as a menu the table does not know: its own menu's rows show a tip.
    let rows = items("Insert", Some("Rows"));
    for (path, tips) in [("Insert › Rows", 1), ("Nowhere", 0)] {
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(700.0, 900.0)).allow_missing_glyphs().build_ui_state(
            move |ui, app: &mut SheetApp| {
                menu_items(app, ui, rows, path);
                crate::house::style_tooltips(ui.ctx());
            },
            app(),
        );
        h.ctx.all_styles_mut(|s| {
            s.interaction.tooltip_delay = 0.0;
            s.interaction.show_tooltips_only_when_still = false;
        });
        hover(&mut h, "Insert row above");
        assert_eq!(tip_boxes(&h).len(), tips, "{path}");
    }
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

// ---- Where the tip opens (review of #1393, MUST 1; mockup 396-2): beside the menus, level with the
// row, never over a row. Read from what is painted, after the app's own tooltip restyle.

/// The gap between the menu's painted edge and the tip's painted edge (the mockup's 6 px).
const GAP: f32 = 6.0;

/// The real menu bar title `title` at `x` on a `size` screen, opened by a click.
fn bar(title: &'static str, x: f32, size: egui::Vec2) -> egui_kittest::Harness<'static, SheetApp> {
    let rows = items(title, None);
    let mut h = egui_kittest::Harness::builder().with_size(size).allow_missing_glyphs().build_ui_state(
        move |ui, app: &mut SheetApp| {
            let look = crate::theme::look();
            ui.horizontal(|ui| {
                ui.add_space(x);
                starbase_design::header::menu_title(ui, look, title, None, |ui| menu_items(app, ui, rows, title));
            });
            crate::house::style_tooltips(ui.ctx());
        },
        app(),
    );
    h.ctx.all_styles_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    h.run();
    h.get_by_label(title).click();
    h.run_steps(6);
    h
}

/// Every opaque box painted: (rect, fill).
fn boxes(h: &egui_kittest::Harness<'static, SheetApp>) -> Vec<(egui::Rect, egui::Color32)> {
    fn walk(s: &egui::Shape, out: &mut Vec<(egui::Rect, egui::Color32)>) {
        match s {
            egui::Shape::Rect(r) if r.fill.a() == 255 => out.push((r.rect, r.fill)),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|c| walk(&c.shape, &mut out));
    out
}

/// The tips painted.
fn tip_boxes(h: &egui_kittest::Harness<'static, SheetApp>) -> Vec<egui::Rect> {
    boxes(h).iter().filter(|(_, f)| *f == crate::house::TIP_BG).map(|(r, _)| *r).collect()
}

/// Which side of the menus the tip is on.
#[derive(Debug, PartialEq)]
enum Side {
    Right,
    Left,
}

/// Hovers `row` and checks its tip against the painted menus: `menus` of them open, the tip 6 px
/// beside all of them, level with the row, over no row, and inside the window. Returns the side.
fn tip_side(h: &mut egui_kittest::Harness<'static, SheetApp>, path: &str, row: &str, menus: usize) -> Side {
    hover(h, row);
    let s = describe(path).unwrap();
    assert!(h.query_by_label(s).is_some(), "{path}: tip not shown");
    let all = boxes(h);
    let tips: Vec<egui::Rect> = all.iter().filter(|(_, f)| *f == crate::house::TIP_BG).map(|(r, _)| *r).collect();
    assert_eq!(tips.len(), 1, "{path}: one tip painted, got {tips:?}");
    let tip = tips[0];
    // A menu is 220 or 320 px of rows in its frame; a row's highlight is only 32 px tall.
    let frames: Vec<egui::Rect> =
        all.iter().filter(|(r, f)| *f != crate::house::TIP_BG && (200.0..360.0).contains(&r.width()) && r.height() > 40.0).map(|(r, _)| *r).collect();
    assert_eq!(frames.len(), menus, "{path}: menus painted {frames:?}");
    let open = frames.iter().skip(1).fold(frames[0], |a, b| a.union(*b));
    let rows: Vec<(String, egui::Rect)> = h
        .query_all_by_role(egui::accesskit::Role::Button)
        .filter(|n| n.rect().width() > 200.0)
        .map(|n| (n.accesskit_node().label().map(|l| l.to_string()).unwrap_or_default(), n.rect()))
        .collect();
    assert!(rows.len() > 3, "{path}: only {} rows compared", rows.len());
    for (name, r) in &rows {
        assert!(!r.intersects(tip), "{path}: the tip {tip:?} covers the row {name:?} {r:?}");
    }
    let on = h.get_by_label_contains(row).rect();
    assert!(tip.top() >= on.top() - 1.0 && tip.top() <= on.center().y, "{path}: tip {tip:?} not level with its row {on:?}");
    let screen = h.ctx.content_rect();
    assert!(screen.contains_rect(tip), "{path}: tip {tip:?} outside the window {screen:?}");
    let (right, left) = (tip.left() - open.right(), open.left() - tip.right());
    let side = if right >= 0.0 { Side::Right } else { Side::Left };
    let gap = right.max(left);
    assert!((gap - GAP).abs() <= 1.0, "{path}: {gap} px from the menus {open:?} to the tip {tip:?}");
    side
}

const WIDE: egui::Vec2 = egui::vec2(1200.0, 800.0);

#[test]
fn the_tip_of_the_first_and_the_last_row_is_right_of_the_menu() {
    let mut h = bar("Edit", 60.0, WIDE);
    assert_eq!(tip_side(&mut h, "Edit › Undo", "Undo", 1), Side::Right);
    assert_eq!(tip_side(&mut h, "Edit › Find and replace", "Find and replace", 1), Side::Right);
}

#[test]
fn the_tip_of_a_greyed_row_in_a_sub_menu_is_right_of_the_sub_menu() {
    let mut h = bar("Edit", 60.0, WIDE);
    hover(&mut h, "Move");
    assert_eq!(tip_side(&mut h, "Edit › Move › Row up", "Row up", 2), Side::Right);
    assert_eq!(tip_side(&mut h, "Edit › Move › Column right", "Column right", 2), Side::Right);
}

#[test]
fn near_the_right_edge_the_tip_is_left_of_the_menu() {
    // The menu itself fits (it would line up with the title's right end otherwise), a tip does not.
    let mut h = bar("View", 700.0, WIDE);
    assert_eq!(tip_side(&mut h, "View › Protected ranges", "Protected ranges", 1), Side::Left);
    assert_eq!(tip_side(&mut h, "View › Full screen", "Full screen", 1), Side::Left);
}

#[test]
fn with_no_room_right_of_a_sub_menu_the_tip_is_left_of_both_menus() {
    // The sub-menu opens to the right of its menu and ends near the window's edge.
    let mut h = bar("View", 600.0, WIDE);
    hover(&mut h, "Freeze");
    assert_eq!(tip_side(&mut h, "View › Freeze › Up to row {row}", "Up to row 1", 2), Side::Left);
}

#[test]
fn a_sub_menu_opened_to_the_left_keeps_its_tip_off_both_menus() {
    let mut h = bar("View", 800.0, WIDE);
    hover(&mut h, "Freeze");
    let (sub, menu) = (h.get_by_label_contains("Up to row 1").rect(), h.get_by_label_contains("Protected ranges").rect());
    assert!(sub.right() < menu.left(), "the sub-menu {sub:?} did not open to the left of its menu {menu:?}");
    assert_eq!(tip_side(&mut h, "View › Freeze › Up to row {row}", "Up to row 1", 2), Side::Left);
}

#[test]
fn a_row_at_the_bottom_edge_of_the_window_keeps_its_whole_tip_in_the_window() {
    let (path, row) = ("Data › Split text to columns", "Split text to columns");
    let mut h = bar("Data", 60.0, WIDE);
    assert_eq!(tip_side(&mut h, path, row, 1), Side::Right);
    let (tip, bottom) = (tip_boxes(&h)[0], h.get_by_label_contains(row).rect().bottom());
    // The same menu in a window that ends 8 px under its last row, where the tip has no room below.
    let height = bottom + 8.0;
    assert!(tip.bottom() > height, "the tip {tip:?} would fit anyway (window {height}): pick a longer sentence");
    let mut h = bar("Data", 60.0, egui::vec2(WIDE.x, height));
    hover(&mut h, row);
    let (tips, screen, on) = (tip_boxes(&h), h.ctx.content_rect(), h.get_by_label_contains(row).rect());
    assert_eq!(tips.len(), 1, "one tip: {tips:?}");
    assert!(screen.contains_rect(tips[0]), "tip {:?} outside the window {screen:?}", tips[0]);
    assert!(tips[0].left() > on.right(), "tip {:?} over the menu's rows {on:?}", tips[0]);
    assert!(tips[0].y_range().intersects(on.y_range()), "tip {:?} not beside its row {on:?}", tips[0]);
}

#[test]
fn with_no_room_on_either_side_no_tip_covers_the_menu() {
    let row = "Find and replace";
    // Positive control: the same menu and row in a wide window.
    let mut h = bar("Edit", 60.0, WIDE);
    hover(&mut h, row);
    assert_eq!(tip_boxes(&h).len(), 1);
    let mut h = bar("Edit", 60.0, egui::vec2(420.0, 800.0));
    hover(&mut h, row);
    let (on, screen) = (h.get_by_label_contains(row).rect(), h.ctx.content_rect());
    assert!(on.left() < 120.0 && screen.right() - on.right() < 120.0, "there is room beside {on:?} in {screen:?}");
    assert_eq!(tip_boxes(&h), []);
    assert!(h.query_by_label(describe("Edit › Find and replace").unwrap()).is_none());
}

#[test]
fn the_sentences_say_what_a_download_holds_and_what_goes() {
    for f in ["PDF document (.pdf)", "Web page (.html)", "Comma-separated values (.csv)"] {
        let s = describe(&format!("File › Download › {f}")).unwrap();
        assert!(s.contains("only the open sheet"), "{f} holds one sheet, the sentence says {s:?}");
    }
    let s = describe("Edit › Paste special › Formula only").unwrap();
    assert!(s.contains("typed values"), "typed values are pasted too: {s:?}");
    let s = describe("View › Show the menus").unwrap();
    assert!(s.contains("file name") && s.contains("Share"), "the whole title row goes: {s:?}");
}
