//! Card 639: Sheets' File, Edit, View, Insert and Format are the shared menus (`starbase_design::menus`), with
//! keys that work and rows that are grey where the header's name and Share button are.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use egui::{Event, Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;
use starbase_design::menus::{self, Seen};

use crate::about_tests::{Sheet, sheet};
use crate::shell::{self, Item, MENUS, SaveState, SaveStatus};

/// Shared rows Sheets hasn't got: menu, row, and why.
const MISSING: &[(&str, &str, &str)] = &[
    ("Edit", menus::PASTE_PLAIN.name, "Paste special › Values only has its key"),
    ("View", menus::SHOW_RULER.name, "a sheet has no ruler"),
    ("View", menus::ZOOM_IN.name, "the Zoom sub-menu has percentages"),
    ("View", menus::ZOOM_OUT.name, "the Zoom sub-menu has percentages"),
    ("Insert", menus::TABLE.name, "Format › Convert to table does something else"),
    ("Insert", menus::SPECIAL_CHARACTERS.name, "not built for cells"),
    ("Format", menus::ALIGN.name, "Alignment has Top, Middle and Bottom too"),
    ("Format", menus::LINE_SPACING.name, "a cell has no paragraphs"),
    ("Format", menus::LISTS.name, "a cell has no lists"),
    ("Format › Text", menus::SUPERSCRIPT.name, "not built for cells"),
    ("Format › Text", menus::SUBSCRIPT.name, "not built for cells"),
    ("Format › Align and indent", menus::JUSTIFIED.name, "not built for cells"),
    ("Format › Align and indent", menus::INDENT_MORE.name, "not in Sheets' menu"),
    ("Format › Align and indent", menus::INDENT_LESS.name, "not in Sheets' menu"),
];

/// Every menu and sub-menu, by its path.
fn all_menus() -> Vec<(String, &'static [Item])> {
    fn add(path: String, items: &'static [Item], out: &mut Vec<(String, &'static [Item])>) {
        out.push((path.clone(), items));
        for i in items {
            if let Item::Sub(name, inner) = i {
                add(format!("{path} › {name}"), inner, out);
            }
        }
    }
    let mut out = Vec::new();
    for (menu, items) in MENUS {
        add((*menu).to_string(), items, &mut out);
    }
    out
}

/// The name the shared list has for a menu of Sheets.
fn shared_path(path: &str) -> &str {
    if path == "Format › Alignment" { "Format › Align and indent" } else { path }
}

/// The rows of a menu as the shared check reads them, while the menus show.
fn seen(ctx: &egui::Context, path: &str, items: &'static [Item]) -> Vec<Seen<'static>> {
    items
        .iter()
        .map(|i| match i {
            Item::Cmd(name, id, keys) | Item::CmdWith(name, id, keys, _) => match shell::ticked(ctx, id) {
                Some(_) => Seen::Tick { name, keys },
                None => Seen::Row { name, icon: shell::row_icon(path, name), keys },
            },
            Item::Sub(name, _) => Seen::Sub { name, icon: shell::row_icon(path, name) },
            Item::Sep => Seen::Line,
        })
        .collect()
}

#[test]
fn the_menus_are_the_shared_ones() {
    let h = sheet();
    let mut bad = Vec::new();
    for (path, items) in all_menus() {
        let shared = shared_path(&path);
        let missing: Vec<&str> = MISSING.iter().filter(|(m, ..)| *m == shared).map(|(_, n, _)| *n).collect();
        bad.extend(menus::check("Sheets", shared, &seen(&h.ctx, &path, items), &missing));
    }
    assert_eq!(bad, Vec::<String>::new());
    // Sheets has no lists, so not that sub-menu either.
    for (path, _) in menus::ALL.iter().filter(|(p, _)| *p != "Format › Bullets and numbering") {
        assert!(all_menus().iter().any(|(p, _)| shared_path(p) == *path), "Sheets has no menu {path}");
    }
}

#[test]
fn every_icon_of_a_menu_has_a_file() {
    let h = sheet();
    let mut bad = Vec::new();
    for (path, items) in all_menus() {
        for row in seen(&h.ctx, &path, items) {
            if let Seen::Row { name, icon: Some(icon), .. } | Seen::Sub { name, icon: Some(icon) } = row
                && !crate::icons::has(icon)
            {
                bad.push(format!("{path} › {name}: {icon}"));
            }
        }
    }
    assert_eq!(bad, Vec::<String>::new());
    assert!(crate::icons::has("check"), "the tick");
}

/// Every row as it was before the menus became the shared ones: row, command, its settings, keys.
#[rustfmt::skip]
const BEFORE: &[(&str, &str, &str, &str)] = &[
    ("File › New spreadsheet", "panel:new", "{}", ""),
    ("File › Open", "panel:open", "{}", "Ctrl+O"),
    ("File › Import", "file.open", "{}", ""),
    ("File › Make a copy", "panel:copy", "{}", ""),
    ("File › Download › Microsoft Excel (.xlsx)", "file.saveAs", "{}", "All sheets"),
    ("File › Download › PDF (.pdf)", "file.exportPdf", "{}", "This sheet"),
    ("File › Download › Web page (.html)", "file.exportHtml", "{}", "This sheet"),
    ("File › Download › Comma-separated values (.csv)", "file.exportCsv", "{}", "This sheet"),
    ("File › Move to bin", "panel:bin", "{}", ""),
    ("File › Version history", "panel:versions", "{}", ""),
    ("File › Details", "panel:details", "{}", ""),
    ("File › Settings", "panel:settings", "{}", ""),
    ("File › Print", "file.print", "{}", "Ctrl+P"),
    ("Edit › Undo", "edit.undo", "{}", "Ctrl+Z"),
    ("Edit › Redo", "edit.redo", "{}", "Ctrl+Y"),
    ("Edit › Cut", "edit.cut", "{}", "Ctrl+X"),
    ("Edit › Copy", "edit.copy", "{}", "Ctrl+C"),
    ("Edit › Paste", "edit.paste", "{}", "Ctrl+V"),
    ("Edit › Paste special › Values only", "edit.pasteSpecial", r#"{"what":"values"}"#, "Ctrl+Shift+V"),
    ("Edit › Paste special › Format only", "edit.pasteSpecial", r#"{"what":"formats"}"#, ""),
    ("Edit › Paste special › Formula only", "edit.pasteSpecial", r#"{"what":"formulas"}"#, ""),
    ("Edit › Paste special › Data validation only", "edit.pasteSpecial", r#"{"what":"validation"}"#, ""),
    ("Edit › Paste special › Transposed", "edit.pasteSpecial", r#"{"what":"all","transpose":true}"#, ""),
    ("Edit › Paste special › Column widths only", "edit.pasteSpecial", r#"{"what":"columnWidths"}"#, ""),
    ("Edit › Paste special › All except borders", "edit.pasteSpecial", r#"{"what":"allExceptBorders"}"#, ""),
    ("Edit › Move › Row up", "panel:moveRowUp", "{}", ""),
    ("Edit › Move › Row down", "panel:moveRowDown", "{}", ""),
    ("Edit › Move › Column left", "panel:moveColumnLeft", "{}", ""),
    ("Edit › Move › Column right", "panel:moveColumnRight", "{}", ""),
    ("Edit › Delete › Values", "edit.clearContents", "{}", "Delete"),
    ("Edit › Delete › Row", "home.deleteRows", "{}", ""),
    ("Edit › Delete › Column", "home.deleteColumns", "{}", ""),
    ("Edit › Delete › Cells and shift", "home.deleteCells", "{}", ""),
    ("Edit › Find and replace", "ui:find", "{}", "Ctrl+H"),
    ("View › Show › Gridlines", "view.gridlines", "{}", ""),
    ("View › Show › Formula bar", "view.formulaBar", "{}", ""),
    ("View › Show › Formulas", "formulas.showFormulas", "{}", "Ctrl+~"),
    ("View › Freeze › No rows", "panel:freeze", r#"{"rows":0}"#, ""),
    ("View › Freeze › 1 row", "panel:freeze", r#"{"rows":1}"#, ""),
    ("View › Freeze › 2 rows", "panel:freeze", r#"{"rows":2}"#, ""),
    ("View › Freeze › Up to row {row}", "panel:freeze", r#"{"rows":"current"}"#, ""),
    ("View › Freeze › No columns", "panel:freeze", r#"{"cols":0}"#, ""),
    ("View › Freeze › 1 column", "panel:freeze", r#"{"cols":1}"#, ""),
    ("View › Freeze › 2 columns", "panel:freeze", r#"{"cols":2}"#, ""),
    ("View › Freeze › Up to column {col}", "panel:freeze", r#"{"cols":"current"}"#, ""),
    ("View › Group › Group", "data.group", "{}", "Alt+Shift+→"),
    ("View › Group › Ungroup", "data.ungroup", "{}", "Alt+Shift+←"),
    ("View › Protected ranges", "panel:protect", "{}", ""),
    ("View › Hidden sheets › Show all hidden sheets", "panel:unhideSheets", "{}", ""),
    ("View › Zoom › 50%", "view.zoom", r#"{"percent":50}"#, ""),
    ("View › Zoom › 75%", "view.zoom", r#"{"percent":75}"#, ""),
    ("View › Zoom › 90%", "view.zoom", r#"{"percent":90}"#, ""),
    ("View › Zoom › 100%", "view.zoom", r#"{"percent":100}"#, ""),
    ("View › Zoom › 125%", "view.zoom", r#"{"percent":125}"#, ""),
    ("View › Zoom › 150%", "view.zoom", r#"{"percent":150}"#, ""),
    ("View › Zoom › 200%", "view.zoom", r#"{"percent":200}"#, ""),
    ("View › Show the menus", "panel:compact", "{}", "Ctrl+Shift+F"),
    ("View › Full screen", "panel:fullscreen", "{}", "F11"),
    ("Insert › Cells › Insert cells", "home.insertCells", "{}", ""),
    ("Insert › Rows › Insert row above", "home.insertRows", "{}", "Ctrl+Alt+="),
    ("Insert › Rows › Insert row below", "panel:insertBelow", "{}", ""),
    ("Insert › Columns › Insert column left", "home.insertColumns", "{}", "Ctrl+Alt+="),
    ("Insert › Columns › Insert column right", "panel:insertRight", "{}", ""),
    ("Insert › Sheet", "home.insertSheet", "{}", "Shift+F11"),
    ("Insert › Chart", "panel:chart", "{}", ""),
    ("Insert › Pivot table", "insert.pivotTable", "{}", ""),
    ("Insert › Sparkline", "panel:sparkline", "{}", ""),
    ("Insert › Image › Insert image in cell", "panel:imageInCell", "{}", ""),
    ("Insert › Image › Insert image over cells", "panel:imageOverCells", "{}", ""),
    ("Insert › Function › SUM", "formulas.autoSum", r#"{"function":"SUM"}"#, ""),
    ("Insert › Function › AVERAGE", "formulas.autoSum", r#"{"function":"AVERAGE"}"#, ""),
    ("Insert › Function › COUNT", "formulas.autoSum", r#"{"function":"COUNT"}"#, ""),
    ("Insert › Function › MAX", "formulas.autoSum", r#"{"function":"MAX"}"#, ""),
    ("Insert › Function › MIN", "formulas.autoSum", r#"{"function":"MIN"}"#, ""),
    ("Insert › Function › All functions…", "formulas.insertFunction", "{}", ""),
    ("Insert › Link", "insert.link", "{}", "Ctrl+K"),
    ("Insert › Tick box", "insert.checkbox", "{}", ""),
    ("Insert › Drop-down", "panel:dropdown", "{}", ""),
    ("Insert › Comment", "panel:comment", "{}", "Ctrl+Alt+M"),
    ("Insert › Note", "panel:note", "{}", "Shift+F2"),
    ("Format › Number › Automatic", "home.numberFormat", r#"{"format":"General"}"#, ""),
    ("Format › Number › Plain text", "home.numberFormat", r#"{"format":"Text"}"#, ""),
    ("Format › Number › Number", "home.numberFormat", r##"{"code":"#,##0.00"}"##, "1,000.12"),
    ("Format › Number › Percent", "home.numberFormat", r#"{"code":"0.00%"}"#, "10.12%"),
    ("Format › Number › Scientific", "home.numberFormat", r#"{"code":"0.00E+00"}"#, "1.01E+03"),
    ("Format › Number › Accounting", "home.numberFormat", r#"{"format":"Accounting"}"#, "£ (1,000.12)"),
    ("Format › Number › Financial", "home.numberFormat", r##"{"code":"#,##0.00;(#,##0.00)"}"##, "(1,000.12)"),
    ("Format › Number › Currency", "home.numberFormat", r#"{"code":"£#,##0.00"}"#, "£1,000.12"),
    ("Format › Number › Currency rounded", "home.numberFormat", r#"{"code":"£#,##0"}"#, "£1,000"),
    ("Format › Number › Date", "home.numberFormat", r#"{"code":"@date"}"#, "26/09/2008"),
    ("Format › Number › Time", "home.numberFormat", r#"{"code":"@time"}"#, "15:59:00"),
    ("Format › Number › Date time", "home.numberFormat", r#"{"code":"@datetime"}"#, "26/09/2008 15:59:00"),
    ("Format › Number › Duration", "home.numberFormat", r#"{"code":"[h]:mm:ss"}"#, "24:01:00"),
    ("Format › Number › Custom currency", "panel:customcurrency", "{}", ""),
    ("Format › Number › Custom date and time", "panel:customdate", "{}", ""),
    ("Format › Number › Custom number format", "panel:customnumber", "{}", ""),
    ("Format › Text › Bold", "home.bold", "{}", "Ctrl+B"),
    ("Format › Text › Italic", "home.italic", "{}", "Ctrl+I"),
    ("Format › Text › Underline", "home.underline", "{}", "Ctrl+U"),
    ("Format › Text › Strikethrough", "home.strikethrough", "{}", "Alt+Shift+5"),
    ("Format › Alignment › Left", "home.alignLeft", r#"{"on":true}"#, "Ctrl+Shift+L"),
    ("Format › Alignment › Centre", "home.alignCenter", r#"{"on":true}"#, "Ctrl+Shift+E"),
    ("Format › Alignment › Right", "home.alignRight", r#"{"on":true}"#, "Ctrl+Shift+R"),
    ("Format › Alignment › Top", "home.alignTop", "{}", ""),
    ("Format › Alignment › Middle", "home.alignMiddle", "{}", ""),
    ("Format › Alignment › Bottom", "home.alignBottom", "{}", ""),
    ("Format › Wrapping › Overflow", "home.wrapText", r#"{"on":false}"#, ""),
    ("Format › Wrapping › Wrap", "home.wrapText", r#"{"on":true}"#, ""),
    ("Format › Wrapping › Clip", "home.wrapText", r#"{"on":false,"clip":true}"#, ""),
    ("Format › Rotation › None", "home.orientation", r#"{"angle":0}"#, ""),
    ("Format › Rotation › Tilt up", "home.orientation", r#"{"angle":45}"#, ""),
    ("Format › Rotation › Tilt down", "home.orientation", r#"{"angle":-45}"#, ""),
    ("Format › Rotation › Stack vertically", "home.orientation", r#"{"angle":"vertical"}"#, ""),
    ("Format › Rotation › Rotate up", "home.orientation", r#"{"angle":90}"#, ""),
    ("Format › Rotation › Rotate down", "home.orientation", r#"{"angle":-90}"#, ""),
    ("Format › Font size › 6", "home.fontSize", r#"{"size":6}"#, ""),
    ("Format › Font size › 8", "home.fontSize", r#"{"size":8}"#, ""),
    ("Format › Font size › 9", "home.fontSize", r#"{"size":9}"#, ""),
    ("Format › Font size › 10", "home.fontSize", r#"{"size":10}"#, ""),
    ("Format › Font size › 11", "home.fontSize", r#"{"size":11}"#, ""),
    ("Format › Font size › 12", "home.fontSize", r#"{"size":12}"#, ""),
    ("Format › Font size › 14", "home.fontSize", r#"{"size":14}"#, ""),
    ("Format › Font size › 18", "home.fontSize", r#"{"size":18}"#, ""),
    ("Format › Font size › 24", "home.fontSize", r#"{"size":24}"#, ""),
    ("Format › Font size › 36", "home.fontSize", r#"{"size":36}"#, ""),
    ("Format › Merge cells › Merge all", "home.mergeCells", "{}", ""),
    ("Format › Merge cells › Merge vertically", "home.mergeDown", "{}", ""),
    ("Format › Merge cells › Merge horizontally", "home.mergeAcross", "{}", ""),
    ("Format › Merge cells › Unmerge", "home.unmergeCells", "{}", ""),
    ("Format › Convert to table", "insert.table", "{}", "Ctrl+Alt+T"),
    ("Format › Conditional formatting", "ui:manageRules", "{}", ""),
    ("Format › Alternating colours", "panel:alternatingColours", "{}", ""),
    ("Format › Clear formatting", "edit.clearFormats", "{}", "Ctrl+\\"),
    ("Data › Sort sheet › Sort sheet by column {col} (A to Z)", "panel:sortSheet", r#"{"desc":false}"#, ""),
    ("Data › Sort sheet › Sort sheet by column {col} (Z to A)", "panel:sortSheet", r#"{"desc":true}"#, ""),
    ("Data › Sort range › Sort range by column {col} (A to Z)", "data.sortAscending", "{}", ""),
    ("Data › Sort range › Sort range by column {col} (Z to A)", "data.sortDescending", "{}", ""),
    ("Data › Sort range › Advanced range sorting options", "data.sort", "{}", ""),
    ("Data › Create a filter", "data.filter", "{}", ""),
    ("Data › Filter views › Create new filter view", "panel:filterViewNew", "{}", ""),
    ("Data › Filter views › Save as filter view", "panel:filterViewSave", "{}", ""),
    ("Data › Add a slicer", "insert.slicer", "{}", ""),
    ("Data › Refresh pivot tables", "data.refreshAll", "{}", ""),
    ("Data › Protect sheets and ranges", "panel:protect", "{}", ""),
    ("Data › Named ranges", "ui:nameManager", "{}", ""),
    ("Data › Randomise range", "panel:randomise", "{}", ""),
    ("Data › Data validation", "ui:dataValidation", "{}", ""),
    ("Data › Data clean-up › Remove duplicates", "data.removeDuplicates", "{}", ""),
    ("Data › Data clean-up › Trim whitespace", "panel:trimWhitespace", "{}", ""),
    ("Data › Split text to columns", "data.textToColumns", "{}", ""),
    ("Tools › Spelling › Spell check", "review.spelling", "{}", ""),
    ("Tools › Suggestion controls › Smart Fill", "panel:smartFill", "{}", "Ctrl+Alt+Y"),
    ("Tools › Suggestion controls › Turn off Smart Fill suggestions", "panel:smartFillToggle", "{}", ""),
    ("Tools › Calculation controls › Calculate now", "formulas.calculateNow", "{}", ""),
    ("Tools › Accessibility", "review.checkAccessibility", "{}", ""),
    ("Help › Search the menus", "panel:searchMenus", "{}", "Alt+/"),
    ("Help › Keyboard shortcuts", "panel:shortcuts", "{}", "Ctrl+/"),
    ("Help › Function list", "formulas.insertFunction", "{}", ""),
    ("Help › About Starbase", "panel:about", "{}", ""),
];

/// What changed on purpose.
const RENAMED: [(&str, &str); 1] = [("File › Download › PDF (.pdf)", "File › Download › PDF document (.pdf)")];
const NEW_KEYS: [(&str, &str); 1] = [("File › Version history", "Ctrl+Alt+Shift+H")];
const NEW: [(&str, &str, &str, &str); 3] =
    [("File › Share", "panel:share", "{}", ""), ("File › Rename", "panel:rename", "{}", ""), ("Edit › Select all", "edit.selectAll", "{}", "Ctrl+A")];

#[test]
fn each_row_still_runs_its_own_command() {
    let mut want: Vec<[String; 4]> = BEFORE
        .iter()
        .chain(&NEW)
        .map(|(row, id, params, keys)| {
            let row = RENAMED.iter().find(|(old, _)| old == row).map_or(*row, |(_, new)| *new);
            let keys = NEW_KEYS.iter().find(|(r, _)| *r == row).map_or(*keys, |(_, k)| *k);
            [row, id, params, keys].map(str::to_string)
        })
        .collect();
    want.sort();
    let mut now: Vec<[String; 4]> =
        shell::entries().iter().map(|e| [e.path.clone(), e.id.to_string(), e.params.to_string(), e.keys.to_string()]).collect();
    now.sort();
    assert_eq!(now, want);
}

// ---- Who may do what

/// What only somebody who may change the file can do.
const FOR_EDITORS: [&str; 3] = ["panel:rename", "panel:bin", "panel:share"];

fn status(h: &Sheet, state: SaveState) {
    shell::set_save_status(&h.ctx, Some(SaveStatus::new(state, "")));
}

/// As on a server, with a file that can be shared.
fn on_server(state: SaveState) -> Sheet {
    let mut h = sheet();
    h.ctx.data_mut(|m| m.insert_temp(egui::Id::unique(shell::CAN_SHARE), true));
    status(&h, state);
    h.run_steps(2);
    h
}

fn greyed(h: &Sheet) -> Vec<&'static str> {
    let on = |id| shell::entry_enabled(&h.state().0, &h.ctx, id);
    shell::entry_ids().into_iter().filter(|id| !on(id)).collect()
}

#[test]
fn a_viewer_cannot_share_rename_or_bin_and_keeps_every_other_row() {
    let editor = greyed(&on_server(SaveState::Saved));
    let mut viewer = greyed(&on_server(SaveState::ViewOnly));
    assert!(FOR_EDITORS.iter().all(|id| !editor.contains(id)), "{editor:?}");
    assert!(FOR_EDITORS.iter().all(|id| viewer.contains(id)), "{viewer:?}");
    viewer.retain(|id| !FOR_EDITORS.contains(id));
    assert_eq!(viewer, editor);
}

/// While its live link is coming up the sheet takes no typing yet; it is still the owner's.
#[test]
fn an_owner_whose_file_is_still_coming_keeps_the_rows() {
    for state in [SaveState::Connecting, SaveState::Offline] {
        let mut h = on_server(state);
        h.state_mut().0.session.read_only = true;
        h.run_steps(2);
        assert!(shell::entry_enabled(&h.state().0, &h.ctx, "panel:rename"), "{state:?}");
        assert!(shell::entry_enabled(&h.state().0, &h.ctx, "panel:bin"), "{state:?}");
    }
}

/// A save that waits or failed takes neither from the owner.
#[test]
fn rename_and_move_to_bin_are_grey_only_when_they_cannot_work() {
    let all = [
        (SaveState::Saved, true),
        (SaveState::Saving, true),
        (SaveState::Opening, false),
        (SaveState::Connecting, true),
        (SaveState::Offline, true),
        (SaveState::SignedOut, true),
        (SaveState::Problem, true),
        (SaveState::Gone, false),
        (SaveState::ViewOnly, false),
    ];
    for (state, can) in all {
        let h = on_server(state);
        for id in ["panel:rename", "panel:bin"] {
            assert_eq!(shell::entry_enabled(&h.state().0, &h.ctx, id), can, "{state:?} {id}");
        }
        let share = can || state == SaveState::Opening; // its own rule: CAN_SHARE
        assert_eq!(shell::entry_enabled(&h.state().0, &h.ctx, "panel:share"), share, "{state:?} Share");
    }
}

#[test]
fn the_grey_rows_of_a_file_that_is_gone_say_why() {
    for (state, why) in [(SaveState::Saved, false), (SaveState::Gone, true)] {
        for name in ["Share", "Rename", "Move to bin"] {
            let mut h = on_server(state);
            open_menu(&mut h, "File");
            let at = row(&h, name).rect().center();
            h.event(Event::PointerMoved(at));
            h.run_steps(60);
            assert_eq!(h.query_by_label_contains("Not now: this file can't be found").is_some(), why, "{state:?} {name}");
        }
    }
}

#[test]
fn share_is_grey_while_the_file_cannot_be_shared() {
    let h = on_server(SaveState::Saved);
    h.ctx.data_mut(|m| m.insert_temp(egui::Id::unique(shell::CAN_SHARE), false));
    assert!(!shell::entry_enabled(&h.state().0, &h.ctx, "panel:share"));
    assert!(!shell::entry_enabled(&sheet().state().0, &sheet().ctx, "panel:share"), "without a server");
}

#[test]
fn the_grey_rows_are_drawn_grey_and_the_search_does_not_run_them() {
    for (state, grey) in [(SaveState::Saved, false), (SaveState::ViewOnly, true)] {
        let mut h = on_server(state);
        open_menu(&mut h, "File");
        for name in ["Share", "Rename", "Move to bin"] {
            assert_eq!(row(&h, name).accesskit_node().is_disabled(), grey, "{name}, {state:?}");
        }
        assert!(!row(&h, "Version history").accesskit_node().is_disabled());
        let commands = crate::shortcuts::Help::commands(&h.state().0, &h.ctx);
        for (e, c) in shell::entries().iter().zip(&commands).filter(|(e, _)| FOR_EDITORS.contains(&e.id)) {
            assert_eq!(!c.enabled, grey, "{}, {state:?}", e.path);
        }
    }
}

#[test]
fn share_does_what_the_button_does() {
    let mut h = on_server(SaveState::Saved);
    choose(&mut h, "File", "Share");
    assert!(h.ctx.data(|m| m.get_temp::<()>(egui::Id::unique(shell::SHARE_REQUEST))).is_some());
    assert_eq!(asked(&h), None);
}

// ---- Rename

/// What shows `words` where the test hook has `target`.
fn at<'a>(h: &'a Sheet, target: &str, words: &'a str) -> egui_kittest::Node<'a> {
    let targets = crate::house::targets(&h.ctx);
    let at = targets.get(target).unwrap_or_else(|| panic!("no {target}"));
    let at = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
    h.query_all_by_label_contains(words).find(|n| (n.rect().center() - at).length() < 2.0).unwrap_or_else(|| panic!("{words} isn't on the screen"))
}

fn row<'a>(h: &'a Sheet, name: &'a str) -> egui_kittest::Node<'a> {
    at(h, name, name)
}

fn open_menu(h: &mut Sheet, menu: &str) {
    at(h, &format!("menu:{menu}"), menu).click();
    h.run_steps(4);
}

fn choose(h: &mut Sheet, menu: &str, name: &str) {
    open_menu(h, menu);
    row(h, name).click();
    h.run_steps(5);
}

fn press(h: &mut Sheet, keys: &str) {
    h.input_mut().events.extend(menus::press(keys).unwrap_or_else(|| panic!("no such key: {keys}")));
    h.run_steps(4);
}

fn type_text(h: &mut Sheet, t: &str) {
    h.event(Event::Text(t.into()));
    h.run_steps(2);
}

fn title(h: &Sheet) -> String {
    shell::header_name(&h.state().0)
}

fn book(h: &Sheet) -> String {
    serde_json::to_string(&*h.state().0.session.active().unwrap().wb).unwrap()
}

/// By the menu, and with the menus hidden by the search: the name is on the screen, all of it picked.
#[test]
fn rename_opens_the_name_with_all_of_it_selected() {
    for hidden in [false, true] {
        let mut h = on_server(SaveState::Saved);
        let (before, old) = (book(&h), title(&h));
        if hidden {
            press(&mut h, menus::SHOW_MENUS.keys);
            assert!(h.state().1.compact, "control: hidden");
            press(&mut h, menus::SEARCH.keys);
            type_text(&mut h, "rename");
            press(&mut h, "Enter");
            h.run_steps(4);
        } else {
            choose(&mut h, "File", "Rename");
        }
        assert!(!h.state().1.compact, "the menus show, hidden before: {hidden}");
        assert_eq!(h.state().1.renaming(), Some(old.as_str()), "hidden before: {hidden}");
        type_text(&mut h, "Budget");
        press(&mut h, "Enter");
        assert_eq!((title(&h).as_str(), h.state().1.renaming()), ("Budget", None), "hidden before: {hidden}");
        assert_eq!(book(&h), before, "nothing of it went in a cell");
    }
}

#[test]
fn an_escaped_rename_changes_nothing_and_does_not_come_back() {
    let mut h = on_server(SaveState::Saved);
    let old = title(&h);
    choose(&mut h, "File", "Rename");
    assert_eq!(h.state().1.renaming(), Some(old.as_str()));
    type_text(&mut h, "x");
    press(&mut h, "Escape");
    assert_eq!((title(&h), h.state().1.renaming()), (old, None));
    for _ in 0..2 {
        press(&mut h, menus::SHOW_MENUS.keys);
        assert_eq!(h.state().1.renaming(), None);
    }
}

/// An empty spreadsheet stands for a file that is still coming: its name must never become the file's.
#[test]
fn nothing_is_renamed_while_the_file_is_still_coming() {
    for click in [false, true] {
        let mut h = on_server(SaveState::Opening);
        let old = title(&h);
        if click {
            let at = h.get_all_by_label(&old).next().unwrap().rect().center();
            for pressed in [true, false] {
                h.event(Event::PointerMoved(at));
                h.event(Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
                h.step();
            }
        } else {
            let ctx = h.ctx.clone();
            shell::run_entry(&mut h.state_mut().0, &ctx, "panel:rename");
        }
        h.run_steps(3);
        assert_eq!(h.state().1.renaming(), None, "click: {click}");
    }
}

#[test]
fn a_name_being_typed_goes_with_its_document() {
    let mut h = on_server(SaveState::Saved);
    choose(&mut h, "File", "Rename");
    type_text(&mut h, "Budget");
    assert_eq!(h.state().1.renaming(), Some("Budget"), "control");
    h.state_mut().0.session.new_workbook();
    let new = title(&h);
    h.run_steps(3);
    press(&mut h, "Enter");
    assert_eq!((title(&h), h.state().1.renaming()), (new, None));
}

/// Asked while the file became view only: nothing opens, then or when it can be changed again.
#[test]
fn a_viewers_rename_is_dropped() {
    let mut h = on_server(SaveState::ViewOnly);
    let ctx = h.ctx.clone();
    shell::run_entry(&mut h.state_mut().0, &ctx, "panel:rename");
    h.run_steps(3);
    assert_eq!(h.state().1.renaming(), None);
    status(&h, SaveState::Saved);
    h.run_steps(3);
    assert_eq!(h.state().1.renaming(), None);
}

// ---- Version history's key

const HISTORY: &str = "Ctrl+Alt+Shift+H";

/// What the page is asked to do with the file, taken as files.rs takes it.
fn asked(h: &Sheet) -> Option<String> {
    h.ctx.data_mut(|m| m.remove_temp::<String>(egui::Id::unique("starsheets_files_request")))
}

#[test]
fn the_history_key_does_what_its_row_does() {
    for state in [SaveState::Saved, SaveState::ViewOnly] {
        let (mut by_key, mut by_row) = (on_server(state), on_server(state));
        let before = book(&by_key);
        press(&mut by_key, HISTORY);
        choose(&mut by_row, "File", "Version history");
        assert_eq!((asked(&by_key).as_deref(), asked(&by_row).as_deref()), (Some("versions"), Some("versions")), "{state:?}");
        assert!(by_key.state().0.dialog.is_none(), "not Find and replace, which has Ctrl+H");
        assert_eq!(book(&by_key), before);
    }
}

/// Sheets' own keys: what each asks for.
fn did(h: &Sheet) -> (Option<String>, bool, bool) {
    let comment = h.ctx.data_mut(|m| m.remove_temp::<bool>(egui::Id::unique(crate::notes::COMMENT_REQUEST))).is_some();
    (asked(h), comment, h.state().1.compact)
}

#[test]
fn sheets_own_keys_do_nothing_over_a_window_nor_after_it() {
    type Open = fn(&mut Sheet);
    let windows: [(&str, Open); 4] = [
        ("Insert function", |h| h.state_mut().0.open_dialog("insertFunction", json!({}))),
        ("About", |h| starbase_design::about::open(&h.ctx)),
        ("Keyboard shortcuts", |h| press(h, menus::SHORTCUTS.keys)),
        ("Search the menus", |h| press(h, menus::SEARCH.keys)),
    ];
    for (name, open) in windows {
        for (keys, want) in
            [(HISTORY, (Some("versions".to_string()), false, false)), ("Ctrl+Alt+M", (None, true, false)), ("Ctrl+Shift+F", (None, false, true))]
        {
            let mut h = on_server(SaveState::Saved);
            open(&mut h);
            h.run_steps(3);
            press(&mut h, keys);
            assert_eq!(did(&h), (None, false, false), "{keys} over {name}");
            h.state_mut().0.dialog = None;
            press(&mut h, "Escape");
            h.run_steps(6);
            assert_eq!(did(&h), (None, false, false), "{keys} after {name}");
            press(&mut h, keys);
            assert_eq!(did(&h), want, "control: {keys} works again after {name}");
        }
    }
}

/// Half a formula in the open cell: none of the new or moved rows enters it, drops it or changes a cell.
#[test]
fn an_unfinished_formula_stays_open_and_as_it_is() {
    for id in ["panel:share", "panel:rename", "edit.selectAll", "panel:versions", "panel:bin"] {
        let mut h = on_server(SaveState::Saved);
        let before = book(&h);
        h.state_mut().0.begin_edit(Some("=A1*".into()), false);
        h.run_steps(2);
        let ctx = h.ctx.clone();
        shell::run_entry(&mut h.state_mut().0, &ctx, id);
        h.run_steps(4);
        assert_eq!(h.state().0.editor.as_ref().map(|e| e.text.as_str()), Some("=A1*"), "{id}");
        assert_eq!(book(&h), before, "{id}");
    }
}

/// Somebody fast: the letter in the frame of the key goes in the cell, once; the key itself types nothing.
#[test]
fn what_is_typed_with_the_history_key_is_not_lost() {
    let mut h = on_server(SaveState::Saved);
    let mut events = menus::press(HISTORY).unwrap();
    events.push(Event::Text("z".into()));
    h.input_mut().events.extend(events);
    h.run_steps(5);
    assert_eq!(asked(&h).as_deref(), Some("versions"));
    press(&mut h, "Enter");
    assert_eq!(book(&h).matches("\"z\"").count(), 1, "{}", book(&h));
}

#[test]
fn a_cell_being_typed_in_keeps_its_words_at_the_history_key() {
    let mut h = on_server(SaveState::Saved);
    type_text(&mut h, "half a wor");
    press(&mut h, HISTORY);
    assert_eq!(asked(&h).as_deref(), Some("versions"));
    type_text(&mut h, "d");
    press(&mut h, "Enter");
    assert!(book(&h).contains("half a word"), "{}", book(&h));
}

/// Ctrl+H stays Find and replace's.
#[test]
fn the_key_without_alt_and_shift_is_not_the_historys() {
    let mut h = on_server(SaveState::Saved);
    h.key_press_modifiers(Modifiers::COMMAND, Key::H);
    h.run_steps(4);
    assert_eq!(asked(&h), None);
}

// ---- Select all, the tick, the search

/// First the block of filled cells, then the whole sheet, by the row as by the key.
#[test]
fn select_all_does_what_ctrl_a_does() {
    let (mut by_key, mut by_row) = (sheet(), sheet());
    for h in [&mut by_key, &mut by_row] {
        for cell in ["B2", "C3"] {
            h.state_mut().0.session.execute("cell.set", json!({"cell": cell, "input": "1"})).unwrap();
        }
        h.state_mut().0.session.execute("selection.set", json!({"range": "B2"})).unwrap();
        h.run_steps(2);
    }
    let picked = |h: &Sheet| format!("{:?}", h.state().0.session.active().unwrap().selection);
    let mut steps = vec![picked(&by_key)];
    for _ in 0..2 {
        press(&mut by_key, "Ctrl+A");
        choose(&mut by_row, "Edit", "Select all");
        assert_eq!(picked(&by_key), picked(&by_row));
        steps.push(picked(&by_key));
    }
    assert!(steps[0] != steps[1] && steps[1] != steps[2], "{steps:?}");
}

#[test]
fn show_the_menus_is_ticked_while_they_show() {
    let mut h = sheet();
    assert_eq!(shell::ticked(&h.ctx, "panel:compact"), Some(true));
    press(&mut h, menus::SHOW_MENUS.keys);
    assert_eq!(shell::ticked(&h.ctx, "panel:compact"), Some(false));
    let settings: Vec<_> = shell::entry_ids().into_iter().filter(|id| shell::ticked(&h.ctx, id).is_some()).collect();
    assert_eq!(settings, ["panel:compact"]);
}

#[test]
fn the_search_finds_the_rows_by_their_old_words() {
    for (words, path) in [
        ("pdf", "File › Download › PDF document (.pdf)"),
        ("bin", "File › Move to bin"),
        ("rename", "File › Rename"),
        ("select all", "Edit › Select all"),
        ("share", "File › Share"),
        ("version history", "File › Version history"),
    ] {
        assert!(crate::shortcuts::search(words).iter().any(|e| e.path == path), "{words}");
    }
}

/// Only the menu bar takes the shared icons: "Left" or "Rename" in a right-click menu keeps its look.
#[test]
fn right_click_menus_gain_no_icons() {
    for name in ["Share", "Rename", "Select all", "Full screen", "Bold", "Italic", "Underline", "Strikethrough", "Left", "Centre", "Right"] {
        let drawn = |label| shell::own_icon(label, true).and_then(|i| i.uri().map(str::to_string));
        assert!(drawn("Delete").is_some(), "control");
        assert_ne!(drawn("Delete"), drawn("No such row"), "control: a row with an icon of its own");
        assert_eq!(drawn(name), drawn("No such row"), "{name}: the blank");
    }
}

// ---- Keys while a menu is open

fn type_in(h: &mut Sheet, text: &str) {
    h.input_mut().events.push(Event::Text(text.into()));
    h.run_steps(3);
}

/// The cells behind an open menu take no letter and no Delete, also not once it is closed.
#[test]
fn letters_and_delete_over_an_open_menu_leave_the_cells_alone() {
    let a1 = gridcraft_engine::core::CellRef { row: 0, col: 0 };
    let value = |h: &Sheet| h.state().0.session.active().and_then(|d| d.wb.sheet(0)).map(|s| s.value(a1)).unwrap();
    for menu in ["File", "Format"] {
        let mut h = sheet();
        h.state_mut().0.session.execute("cell.set", json!({"cell": "A1", "input": "7"})).unwrap();
        h.run_steps(2);
        let before = value(&h);
        open_menu(&mut h, menu);
        type_in(&mut h, "q");
        assert!(egui::Popup::is_any_open(&h.ctx), "control: {menu} is still open");
        assert!(h.state().0.editor.is_none(), "{menu}: a letter opened a cell");
        press(&mut h, "Delete");
        assert_eq!(value(&h), before, "{menu}: Delete emptied the cell");
        press(&mut h, "Escape");
        assert!(!egui::Popup::is_any_open(&h.ctx), "control: Escape closed {menu}");
        assert!(h.state().0.editor.is_none(), "{menu}: the letter came after all");
        type_in(&mut h, "x");
        assert_eq!(h.state().0.editor.as_ref().map(|e| e.text.as_str()), Some("x"), "{menu}: the next letter counts");
    }
}

fn open_cell(h: &Sheet) -> Option<&str> {
    h.state().0.editor.as_ref().map(|e| e.text.as_str())
}

/// Keys as the canvas sends them (a letter's text before its key), all in one frame.
fn in_one_frame(h: &mut Sheet, keys: &[&str]) {
    for k in keys {
        if k.chars().count() == 1 {
            h.input_mut().events.push(Event::Text((*k).into()));
        }
        h.input_mut().events.extend(menus::press(k).unwrap_or_else(|| panic!("no such key: {k}")));
    }
    h.run_steps(4);
}

/// Somebody fast: what comes after the Escape that closes the menu is for the cell, what came before it isn't.
#[test]
fn letters_in_the_frame_of_the_escape_reach_the_cell_once() {
    for menu in ["File", "Format"] {
        let mut h = sheet();
        open_menu(&mut h, menu);
        in_one_frame(&mut h, &["9", "Escape", "1", "2"]);
        assert!(!egui::Popup::is_any_open(&h.ctx), "control: Escape closed {menu}");
        in_one_frame(&mut h, &["3"]);
        assert_eq!(open_cell(&h), Some("123"), "{menu}");
    }
}

/// The same after Enter on a row; the Enter itself is the menu's.
#[test]
fn letters_in_the_frame_of_a_pick_by_enter_reach_the_cell_once() {
    let mut h = on_server(SaveState::Saved);
    open_menu(&mut h, "File");
    row(&h, "Version history").focus();
    h.run_steps(2);
    in_one_frame(&mut h, &["Enter", "1", "2"]);
    assert_eq!(asked(&h).as_deref(), Some("versions"), "control: the row was picked");
    assert_eq!(open_cell(&h), Some("12"));
}

/// A menu opened over a cell being typed in: what was typed stays, closing the menu doesn't cancel it.
#[test]
fn a_menu_over_an_open_cell_leaves_its_words() {
    let mut h = sheet();
    type_in(&mut h, "ab");
    open_menu(&mut h, "File");
    assert!(egui::Popup::is_any_open(&h.ctx), "control: File is open");
    type_in(&mut h, "c");
    press(&mut h, "Escape");
    assert!(!egui::Popup::is_any_open(&h.ctx), "control: Escape closed File");
    assert_eq!(open_cell(&h), Some("ab"), "the letter over the menu is for no cell");
    type_in(&mut h, "d");
    assert_eq!(open_cell(&h), Some("abd"), "typing goes on in the cell");
    open_menu(&mut h, "File");
    in_one_frame(&mut h, &["Escape", "e", "f"]);
    assert_eq!(open_cell(&h), Some("abdef"), "also in the frame of the Escape");
}

/// The borders stay open after a pick, for the next one: a letter then is for the cell.
#[test]
fn a_letter_after_picking_borders_reaches_the_cell() {
    let mut h = sheet();
    let at = crate::house::targets(&h.ctx)["toolbar:borders"].clone();
    let at = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
    for pressed in [true, false] {
        h.event(Event::PointerMoved(at));
        h.event(Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.step();
    }
    h.run_steps(4);
    assert!(egui::Popup::is_any_open(&h.ctx), "control: the borders are open");
    type_in(&mut h, "5");
    assert_eq!(open_cell(&h), Some("5"));
}
