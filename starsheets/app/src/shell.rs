//! StarSheets' own chrome: the title row, the menu bar and the toolbar, drawn above GridCraft's
//! formula bar and grid. Menus and toolbar are data tables (`MENUS`, `TOOLBAR`): adding an item is
//! one line naming its label and the GridCraft command it runs (`Session::execute` ids).
//! Target layout: docs/sheets-reference.md §1-3.

use egui::{Align, Button, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, vec2};
use gridcraft_ui_egui::SheetApp;
use serde_json::json;
use starbase_design::menus;
use starbase_design::saved::{Info, Kind, LastSave};

use crate::{house, icons, theme};

pub mod filterviews;

/// One menu entry.
pub enum Item {
    /// Label, command id, shortcut hint shown on the right.
    Cmd(&'static str, &'static str, &'static str),
    /// A command that takes fixed parameters (JSON text).
    CmdWith(&'static str, &'static str, &'static str, &'static str),
    /// A submenu.
    Sub(&'static str, &'static [Item]),
    Sep,
}
use Item::{Cmd, CmdWith, Sep, Sub};

/// Rows that more than their menu runs or asks about.
const SHARE: &str = "panel:share";
const RENAME: &str = "panel:rename";
const VERSIONS: &str = "panel:versions";

/// What a download holds, at the right of its row (card 408).
const THIS_SHEET: &str = "This sheet";

/// The menu bar. The rows every app has are named, ordered and keyed by the shared list (`menus`, card 639);
/// Sheets' own rows stand between them.
pub const MENUS: &[(&str, &[Item])] = &[
    (
        "File",
        &[
            Cmd("New spreadsheet", "panel:new", ""),
            Cmd(menus::OPEN.name, "panel:open", menus::OPEN.keys),
            Cmd("Import", "file.open", ""),
            Cmd(menus::MAKE_COPY.name, "panel:copy", menus::MAKE_COPY.keys),
            Sep,
            Cmd(menus::SHARE.name, SHARE, menus::SHARE.keys),
            Sub(
                menus::DOWNLOAD.name,
                &[
                    // On the right: what the file holds (card 408).
                    Cmd("Microsoft Excel (.xlsx)", "file.saveAs", "All sheets"),
                    Cmd("PDF document (.pdf)", "file.exportPdf", THIS_SHEET),
                    Cmd("Web page (.html)", "file.exportHtml", THIS_SHEET),
                    Cmd("Comma-separated values (.csv)", "file.exportCsv", THIS_SHEET),
                ],
            ),
            Cmd(menus::RENAME.name, RENAME, menus::RENAME.keys),
            Cmd(menus::BIN.name, "panel:bin", menus::BIN.keys),
            Sep,
            Cmd(menus::HISTORY.name, VERSIONS, menus::HISTORY.keys),
            Cmd("Details", "panel:details", ""),
            Cmd(menus::SETTINGS.name, "panel:settings", menus::SETTINGS.keys),
            Sep,
            Cmd(menus::PRINT.name, "file.print", menus::PRINT.keys),
        ],
    ),
    (
        "Edit",
        &[
            Cmd(menus::UNDO.name, "edit.undo", menus::UNDO.keys),
            Cmd(menus::REDO.name, "edit.redo", menus::REDO.keys),
            Sep,
            Cmd(menus::CUT.name, "edit.cut", menus::CUT.keys),
            Cmd(menus::COPY.name, "edit.copy", menus::COPY.keys),
            Cmd(menus::PASTE.name, "edit.paste", menus::PASTE.keys),
            Sub(
                "Paste special",
                &[
                    CmdWith("Values only", "edit.pasteSpecial", "Ctrl+Shift+V", r#"{"what":"values"}"#),
                    CmdWith("Format only", "edit.pasteSpecial", "", r#"{"what":"formats"}"#),
                    CmdWith("Formula only", "edit.pasteSpecial", "", r#"{"what":"formulas"}"#),
                    CmdWith("Data validation only", "edit.pasteSpecial", "", r#"{"what":"validation"}"#),
                    Sep,
                    CmdWith("Transposed", "edit.pasteSpecial", "", r#"{"what":"all","transpose":true}"#),
                    CmdWith("Column widths only", "edit.pasteSpecial", "", r#"{"what":"columnWidths"}"#),
                    CmdWith("All except borders", "edit.pasteSpecial", "", r#"{"what":"allExceptBorders"}"#),
                ],
            ),
            Cmd(menus::SELECT_ALL.name, "edit.selectAll", menus::SELECT_ALL.keys),
            Sep,
            Sub(
                "Move",
                &[
                    Cmd("Row up", "panel:moveRowUp", ""),
                    Cmd("Row down", "panel:moveRowDown", ""),
                    Cmd("Column left", "panel:moveColumnLeft", ""),
                    Cmd("Column right", "panel:moveColumnRight", ""),
                ],
            ),
            Sub(
                "Delete",
                &[
                    Cmd("Values", "edit.clearContents", "Delete"),
                    Cmd("Row", "home.deleteRows", ""),
                    Cmd("Column", "home.deleteColumns", ""),
                    Cmd("Cells and shift", "home.deleteCells", ""),
                ],
            ),
            Sep,
            Cmd(menus::FIND_REPLACE.name, "ui:find", menus::FIND_REPLACE.keys),
        ],
    ),
    (
        "View",
        &[
            Sub(
                "Show",
                &[
                    Cmd("Gridlines", "view.gridlines", ""),
                    Cmd("Formula bar", "view.formulaBar", ""),
                    Cmd("Formulas", "formulas.showFormulas", "Ctrl+~"),
                ],
            ),
            Sub(
                "Freeze",
                &[
                    CmdWith("No rows", "panel:freeze", "", r#"{"rows":0}"#),
                    CmdWith("1 row", "panel:freeze", "", r#"{"rows":1}"#),
                    CmdWith("2 rows", "panel:freeze", "", r#"{"rows":2}"#),
                    CmdWith("Up to row {row}", "panel:freeze", "", r#"{"rows":"current"}"#),
                    Sep,
                    CmdWith("No columns", "panel:freeze", "", r#"{"cols":0}"#),
                    CmdWith("1 column", "panel:freeze", "", r#"{"cols":1}"#),
                    CmdWith("2 columns", "panel:freeze", "", r#"{"cols":2}"#),
                    CmdWith("Up to column {col}", "panel:freeze", "", r#"{"cols":"current"}"#),
                ],
            ),
            Sub("Group", &[Cmd("Group", "data.group", "Alt+Shift+→"), Cmd("Ungroup", "data.ungroup", "Alt+Shift+←")]),
            Cmd("Protected ranges", "panel:protect", ""),
            Sep,
            Sub("Hidden sheets", &[Cmd("Show all hidden sheets", "panel:unhideSheets", "")]),
            Sep,
            Sub(
                "Zoom",
                &[
                    CmdWith("50%", "view.zoom", "", r#"{"percent":50}"#),
                    CmdWith("75%", "view.zoom", "", r#"{"percent":75}"#),
                    CmdWith("90%", "view.zoom", "", r#"{"percent":90}"#),
                    CmdWith("100%", "view.zoom", "", r#"{"percent":100}"#),
                    CmdWith("125%", "view.zoom", "", r#"{"percent":125}"#),
                    CmdWith("150%", "view.zoom", "", r#"{"percent":150}"#),
                    CmdWith("200%", "view.zoom", "", r#"{"percent":200}"#),
                ],
            ),
            Cmd(menus::SHOW_MENUS.name, "panel:compact", menus::SHOW_MENUS.keys),
            Cmd(menus::FULL_SCREEN.name, "panel:fullscreen", menus::FULL_SCREEN.keys),
        ],
    ),
    (
        "Insert",
        &[
            Sub("Cells", &[Cmd("Insert cells", "home.insertCells", "")]),
            Sub("Rows", &[Cmd("Insert row above", "home.insertRows", "Ctrl+Alt+="), Cmd("Insert row below", "panel:insertBelow", "")]),
            Sub("Columns", &[Cmd("Insert column left", "home.insertColumns", "Ctrl+Alt+="), Cmd("Insert column right", "panel:insertRight", "")]),
            Cmd("Sheet", "home.insertSheet", "Shift+F11"),
            Sep,
            Sub(
                menus::IMAGE.name,
                &[Cmd("Insert image in cell", "panel:imageInCell", ""), Cmd("Insert image over cells", "panel:imageOverCells", "")],
            ),
            Cmd(menus::CHART.name, "panel:chart", menus::CHART.keys),
            Cmd("Pivot table", "insert.pivotTable", ""),
            Cmd("Sparkline", "panel:sparkline", ""),
            Sep,
            Cmd(menus::LINK.name, "insert.link", menus::LINK.keys),
            Cmd(menus::COMMENT.name, "panel:comment", menus::COMMENT.keys),
            Cmd("Note", "panel:note", "Shift+F2"),
            Sep,
            Sub(
                "Function",
                &[
                    CmdWith("SUM", "formulas.autoSum", "", r#"{"function":"SUM"}"#),
                    CmdWith("AVERAGE", "formulas.autoSum", "", r#"{"function":"AVERAGE"}"#),
                    CmdWith("COUNT", "formulas.autoSum", "", r#"{"function":"COUNT"}"#),
                    CmdWith("MAX", "formulas.autoSum", "", r#"{"function":"MAX"}"#),
                    CmdWith("MIN", "formulas.autoSum", "", r#"{"function":"MIN"}"#),
                    Sep,
                    Cmd("All functions…", "formulas.insertFunction", ""),
                ],
            ),
            Cmd("Tick box", "insert.checkbox", ""),
            Cmd("Drop-down", "panel:dropdown", ""),
        ],
    ),
    (
        "Format",
        &[
            Sub(
                "Number",
                &[
                    CmdWith("Automatic", "home.numberFormat", "", r#"{"format":"General"}"#),
                    CmdWith("Plain text", "home.numberFormat", "", r#"{"format":"Text"}"#),
                    Sep,
                    CmdWith("Number", "home.numberFormat", "1,000.12", r##"{"code":"#,##0.00"}"##),
                    CmdWith("Percent", "home.numberFormat", "10.12%", r#"{"code":"0.00%"}"#),
                    CmdWith("Scientific", "home.numberFormat", "1.01E+03", r#"{"code":"0.00E+00"}"#),
                    Sep,
                    CmdWith("Accounting", "home.numberFormat", "£ (1,000.12)", r#"{"format":"Accounting"}"#),
                    CmdWith("Financial", "home.numberFormat", "(1,000.12)", r##"{"code":"#,##0.00;(#,##0.00)"}"##),
                    CmdWith("Currency", "home.numberFormat", "£1,000.12", r##"{"code":"£#,##0.00"}"##),
                    CmdWith("Currency rounded", "home.numberFormat", "£1,000", r##"{"code":"£#,##0"}"##),
                    Sep,
                    CmdWith("Date", "home.numberFormat", "26/09/2008", r#"{"code":"@date"}"#),
                    CmdWith("Time", "home.numberFormat", "15:59:00", r#"{"code":"@time"}"#),
                    CmdWith("Date time", "home.numberFormat", "26/09/2008 15:59:00", r#"{"code":"@datetime"}"#),
                    CmdWith("Duration", "home.numberFormat", "24:01:00", r#"{"code":"[h]:mm:ss"}"#),
                    Sep,
                    Cmd("Custom currency", "panel:customcurrency", ""),
                    Cmd("Custom date and time", "panel:customdate", ""),
                    Cmd("Custom number format", "panel:customnumber", ""),
                ],
            ),
            Sub(
                menus::TEXT.name,
                &[
                    Cmd(menus::BOLD.name, "home.bold", menus::BOLD.keys),
                    Cmd(menus::ITALIC.name, "home.italic", menus::ITALIC.keys),
                    Cmd(menus::UNDERLINE.name, "home.underline", menus::UNDERLINE.keys),
                    Cmd(menus::STRIKETHROUGH.name, "home.strikethrough", "Alt+Shift+5"),
                ],
            ),
            Sub(
                "Alignment",
                &[
                    CmdWith(menus::LEFT.name, "home.alignLeft", menus::LEFT.keys, r#"{"on":true}"#),
                    CmdWith(menus::CENTRE.name, "home.alignCenter", menus::CENTRE.keys, r#"{"on":true}"#),
                    CmdWith(menus::RIGHT.name, "home.alignRight", menus::RIGHT.keys, r#"{"on":true}"#),
                    Sep,
                    Cmd("Top", "home.alignTop", ""),
                    Cmd("Middle", "home.alignMiddle", ""),
                    Cmd("Bottom", "home.alignBottom", ""),
                ],
            ),
            Sub(
                "Wrapping",
                &[
                    CmdWith("Overflow", "home.wrapText", "", r#"{"on":false}"#),
                    CmdWith("Wrap", "home.wrapText", "", r#"{"on":true}"#),
                    CmdWith("Clip", "home.wrapText", "", r#"{"on":false,"clip":true}"#),
                ],
            ),
            Sub(
                "Rotation",
                &[
                    CmdWith("None", "home.orientation", "", r#"{"angle":0}"#),
                    CmdWith("Tilt up", "home.orientation", "", r#"{"angle":45}"#),
                    CmdWith("Tilt down", "home.orientation", "", r#"{"angle":-45}"#),
                    CmdWith("Stack vertically", "home.orientation", "", r#"{"angle":"vertical"}"#),
                    CmdWith("Rotate up", "home.orientation", "", r#"{"angle":90}"#),
                    CmdWith("Rotate down", "home.orientation", "", r#"{"angle":-90}"#),
                ],
            ),
            Sep,
            Sub(
                "Font size",
                &[
                    CmdWith("6", "home.fontSize", "", r#"{"size":6}"#),
                    CmdWith("8", "home.fontSize", "", r#"{"size":8}"#),
                    CmdWith("9", "home.fontSize", "", r#"{"size":9}"#),
                    CmdWith("10", "home.fontSize", "", r#"{"size":10}"#),
                    CmdWith("11", "home.fontSize", "", r#"{"size":11}"#),
                    CmdWith("12", "home.fontSize", "", r#"{"size":12}"#),
                    CmdWith("14", "home.fontSize", "", r#"{"size":14}"#),
                    CmdWith("18", "home.fontSize", "", r#"{"size":18}"#),
                    CmdWith("24", "home.fontSize", "", r#"{"size":24}"#),
                    CmdWith("36", "home.fontSize", "", r#"{"size":36}"#),
                ],
            ),
            Sub(
                "Merge cells",
                &[
                    Cmd("Merge all", "home.mergeCells", ""),
                    Cmd("Merge vertically", "home.mergeDown", ""),
                    Cmd("Merge horizontally", "home.mergeAcross", ""),
                    Cmd("Unmerge", "home.unmergeCells", ""),
                ],
            ),
            Cmd("Convert to table", "insert.table", "Ctrl+Alt+T"),
            Cmd("Conditional formatting", "ui:manageRules", ""),
            Cmd("Alternating colours", "panel:alternatingColours", ""),
            Sep,
            Cmd(menus::CLEAR_FORMATTING.name, "edit.clearFormats", menus::CLEAR_FORMATTING.keys),
        ],
    ),
    (
        "Data",
        &[
            Sub(
                "Sort sheet",
                &[
                    CmdWith("Sort sheet by column {col} (A to Z)", "panel:sortSheet", "", r#"{"desc":false}"#),
                    CmdWith("Sort sheet by column {col} (Z to A)", "panel:sortSheet", "", r#"{"desc":true}"#),
                ],
            ),
            Sub(
                "Sort range",
                &[
                    Cmd("Sort range by column {col} (A to Z)", "data.sortAscending", ""),
                    Cmd("Sort range by column {col} (Z to A)", "data.sortDescending", ""),
                    Sep,
                    Cmd("Advanced range sorting options", "data.sort", ""),
                ],
            ),
            Sep,
            Cmd("Create a filter", "data.filter", ""),
            Sub("Filter views", &[Cmd("Create new filter view", "panel:filterViewNew", ""), Cmd("Save as filter view", "panel:filterViewSave", "")]),
            Cmd("Add a slicer", "insert.slicer", ""),
            Cmd("Refresh pivot tables", "data.refreshAll", ""),
            Sep,
            Cmd("Protect sheets and ranges", "panel:protect", ""),
            Cmd("Named ranges", "ui:nameManager", ""),
            Cmd("Randomise range", "panel:randomise", ""),
            Sep,
            Cmd("Data validation", "ui:dataValidation", ""),
            Sub("Data clean-up", &[Cmd("Remove duplicates", "data.removeDuplicates", ""), Cmd("Trim whitespace", "panel:trimWhitespace", "")]),
            Cmd("Split text to columns", "data.textToColumns", ""),
        ],
    ),
    (
        "Tools",
        &[
            Sub("Spelling", &[Cmd("Spell check", "review.spelling", "")]),
            Sub(
                "Suggestion controls",
                &[Cmd("Smart Fill", "panel:smartFill", "Ctrl+Alt+Y"), Cmd("Turn off Smart Fill suggestions", "panel:smartFillToggle", "")],
            ),
            Sub("Calculation controls", &[CmdWith("Calculate now", "formulas.calculateNow", "", "{}")]),
            Sep,
            Cmd("Accessibility", "review.checkAccessibility", ""),
        ],
    ),
    (
        "Help",
        &[
            Cmd(menus::SEARCH.name, "panel:searchMenus", menus::SEARCH.keys),
            Cmd(menus::SHORTCUTS.name, "panel:shortcuts", menus::SHORTCUTS.keys),
            Cmd("Function list", "formulas.insertFunction", ""),
            Sep,
            Cmd(menus::ABOUT.name, ABOUT, menus::ABOUT.keys),
        ],
    ),
];

/// One toolbar control.
pub enum Tool {
    /// Icon name, tooltip, command id, parameters (JSON text).
    Btn(&'static str, &'static str, &'static str, &'static str),
    /// Text instead of an icon (e.g. "£", "123"), tooltip, command id, parameters.
    Txt(&'static str, &'static str, &'static str, &'static str),
    /// Icon (or text when no icon of that name), tooltip, items: (label or icon:<name>, command id, parameters).
    Menu(&'static str, &'static str, &'static [(&'static str, &'static str, &'static str)]),
    /// Icon, tooltip, command id taking `color`, the "reset" label and value.
    Colour(&'static str, &'static str, &'static str, &'static str, &'static str),
    /// Sheets' borders menu: the presets, plus border colour and line style for the next one.
    Borders,
    Font,
    FontSize,
    Zoom,
    Gap,
}
use Tool::{Borders, Btn, Colour, Font, FontSize, Gap, Menu, Txt, Zoom};

/// The toolbar, left to right (docs/sheets-reference.md §3).
pub const TOOLBAR: &[Tool] = &[
    Btn("undo", "Undo (Ctrl+Z)", "edit.undo", "{}"),
    Btn("redo", "Redo (Ctrl+Y)", "edit.redo", "{}"),
    Btn("print", "Print (Ctrl+P)", "file.print", "{}"),
    Btn("format_paint", "Paint format", "edit.formatPainter", "{}"),
    Zoom,
    Gap,
    Txt("£", "Format as currency", "home.numberFormat", r#"{"code":"£#,##0.00"}"#),
    Btn("percent", "Format as percent", "home.numberFormat", r#"{"code":"0.00%"}"#),
    Btn("decimal_decrease", "Decrease decimal places", "home.decreaseDecimal", "{}"),
    Btn("decimal_increase", "Increase decimal places", "home.increaseDecimal", "{}"),
    Menu("123", "More formats", NUMBER_FORMATS),
    Gap,
    Font,
    Gap,
    FontSize,
    Gap,
    Btn("format_bold", "Bold (Ctrl+B)", "home.bold", "{}"),
    Btn("format_italic", "Italic (Ctrl+I)", "home.italic", "{}"),
    Btn("strikethrough_s", "Strikethrough (Alt+Shift+5)", "home.strikethrough", "{}"),
    Colour("format_color_text", "Text colour", "home.fontColor", "Reset", "auto"),
    Gap,
    Colour("format_color_fill", "Fill colour", "home.fillColor", "Reset", "none"),
    Borders,
    Menu("cell_merge", "Merge cells", MERGE),
    Gap,
    Menu("format_align_left", "Horizontal align", H_ALIGN),
    Menu("vertical_align_bottom", "Vertical align", V_ALIGN),
    Menu("wrap_text", "Text wrapping", WRAP),
    Menu("text_rotation_angleup", "Text rotation", ROTATION),
    Gap,
    Btn("link", "Insert link (Ctrl+K)", "insert.link", "{}"),
    Btn("insert_chart", "Insert chart", "panel:chart", "{}"),
    Btn("filter_alt", "Create a filter", "data.filter", "{}"),
    Menu("functions", "Functions", FUNCTIONS),
];

/// The app's name in the shared compact-mode key (`starbase.compact.sheets`, card 52).
pub const COMPACT_APP: &str = "sheets";
/// Room kept at the toolbar's right end for the "Hide the menus" arrow.
const COMPACT_ARROW_ROOM: f32 = 40.0;
/// Asks the shell to flip "Hide the menus" (View › Show the menus).
pub const COMPACT_REQUEST: &str = "starsheets_compact_request";
/// Asks the shell to open the name in the header for typing (File › Rename).
const RENAME_REQUEST: &str = "starsheets_rename_request";
/// Whether the menus are hidden, for the View menu's tick (the shell sets it each frame).
pub(crate) const COMPACT_STATE: &str = "starsheets_compact_state";

/// The toolbar as overflow units: every tool but `Gap`, each with whether a divider follows it.
pub fn toolbar_units() -> Vec<(&'static Tool, bool)> {
    let mut out: Vec<(&'static Tool, bool)> = Vec::new();
    for tool in TOOLBAR {
        match (tool, out.last_mut()) {
            (Gap, Some(last)) => last.1 = true,
            (Gap, None) => {}
            _ => out.push((tool, false)),
        }
    }
    out
}

/// A toolbar unit's stable name: its icon (or text), or the control's kind.
pub fn tool_name(tool: &Tool) -> &'static str {
    match tool {
        Btn(icon, ..) | Txt(icon, ..) | Menu(icon, ..) | Colour(icon, ..) => icon,
        Borders => "borders",
        Font => "font",
        FontSize => "fontsize",
        Zoom => "zoom",
        Gap => "gap",
    }
}

/// A toolbar unit's name in words, without its shortcut (the "..." menu's label).
pub fn tool_tip(tool: &Tool) -> &'static str {
    match tool {
        Btn(_, tip, ..) | Txt(_, tip, ..) | Menu(_, tip, _) | Colour(_, tip, ..) => split_tip(tip).0,
        Borders => "Borders",
        Font => "Font",
        FontSize => "Font size",
        Zoom => "Zoom",
        Gap => "",
    }
}

/// "Undo (Ctrl+Z)" → ("Undo", "Ctrl+Z"); a tip without a shortcut keeps all its words.
pub fn split_tip(tip: &'static str) -> (&'static str, &'static str) {
    match tip.strip_suffix(')').and_then(|t| t.rsplit_once(" (")) {
        Some((label, keys)) if keys.contains('+') || keys.starts_with('F') => (label, keys),
        _ => (tip, ""),
    }
}

const NUMBER_FORMATS: &[(&str, &str, &str)] = &[
    ("Automatic", "home.numberFormat", r#"{"format":"General"}"#),
    ("Plain text", "home.numberFormat", r#"{"format":"Text"}"#),
    ("-", "", ""),
    ("Number|1,000.12", "home.numberFormat", r##"{"code":"#,##0.00"}"##),
    ("Percent|10.12%", "home.numberFormat", r#"{"code":"0.00%"}"#),
    ("Scientific|1.01E+03", "home.numberFormat", r#"{"code":"0.00E+00"}"#),
    ("-", "", ""),
    ("Accounting|£ (1,000.12)", "home.numberFormat", r#"{"format":"Accounting"}"#),
    ("Financial|(1,000.12)", "home.numberFormat", r##"{"code":"#,##0.00;(#,##0.00)"}"##),
    ("Currency|£1,000.12", "home.numberFormat", r##"{"code":"£#,##0.00"}"##),
    ("Currency rounded|£1,000", "home.numberFormat", r##"{"code":"£#,##0"}"##),
    ("-", "", ""),
    ("Date|26/09/2008", "home.numberFormat", r#"{"code":"@date"}"#),
    ("Time|15:59:00", "home.numberFormat", r#"{"code":"@time"}"#),
    ("Date time|26/09/2008 15:59:00", "home.numberFormat", r#"{"code":"@datetime"}"#),
    ("Duration|24:01:00", "home.numberFormat", r#"{"code":"[h]:mm:ss"}"#),
    ("-", "", ""),
    ("Custom currency", "panel:customcurrency", "{}"),
    ("Custom date and time", "panel:customdate", "{}"),
    ("Custom number format", "panel:customnumber", "{}"),
];

/// Border line styles: menu name and GridCraft's style id.
const BORDER_STYLES: &[(&str, &str)] =
    &[("Thin", "thin"), ("Medium", "medium"), ("Thick", "thick"), ("Dashed", "dashed"), ("Dotted", "dotted"), ("Double", "double")];

/// Draws one border style as a line across `r`, with a ✓ on the left when it's the current one.
fn line_sample(ui: &Ui, r: egui::Rect, k: usize, on: bool) {
    let p = ui.painter();
    let (x0, x1, y) = (r.left(), r.right(), r.center().y);
    let c = theme::text();
    match BORDER_STYLES[k].1 {
        "medium" => {
            p.hline(x0..=x1, y, Stroke::new(2.0, c));
        }
        "thick" => {
            p.hline(x0..=x1, y, Stroke::new(3.0, c));
        }
        "dashed" | "dotted" => {
            let (dash, gap) = if BORDER_STYLES[k].1 == "dashed" { (6.0, 3.0) } else { (1.5, 2.5) };
            let mut x = x0;
            while x < x1 {
                p.hline(x..=(x + dash).min(x1), y, Stroke::new(1.0, c));
                x += dash + gap;
            }
        }
        "double" => {
            p.hline(x0..=x1, y - 1.5, Stroke::new(1.0, c));
            p.hline(x0..=x1, y + 1.5, Stroke::new(1.0, c));
        }
        _ => {
            p.hline(x0..=x1, y, Stroke::new(1.0, c));
        }
    }
    if on {
        p.text(egui::pos2(r.left() - 20.0, y), egui::Align2::LEFT_CENTER, "✔", egui::FontId::proportional(16.0), c);
    }
}

const BORDERS: &[(&str, &str, &str)] = &[
    ("icon:border_all|All borders", "home.borders", r#"{"preset":"all"}"#),
    ("icon:border_inner|Inner borders", "home.borders", r#"{"preset":"inside"}"#),
    ("icon:border_horizontal|Horizontal borders", "home.borders", r#"{"preset":"insideHorizontal"}"#),
    ("icon:border_vertical|Vertical borders", "home.borders", r#"{"preset":"insideVertical"}"#),
    ("icon:border_outer|Outer borders", "home.borders", r#"{"preset":"outside"}"#),
    ("icon:border_left|Left border", "home.borders", r#"{"preset":"left"}"#),
    ("icon:border_top|Top border", "home.borders", r#"{"preset":"top"}"#),
    ("icon:border_right|Right border", "home.borders", r#"{"preset":"right"}"#),
    ("icon:border_bottom|Bottom border", "home.borders", r#"{"preset":"bottom"}"#),
    ("icon:border_clear|Clear borders", "home.borders", r#"{"preset":"none"}"#),
];

const MERGE: &[(&str, &str, &str)] = &[
    ("Merge all", "home.mergeCells", "{}"),
    ("Merge vertically", "home.mergeDown", "{}"),
    ("Merge horizontally", "home.mergeAcross", "{}"),
    ("Unmerge", "home.unmergeCells", "{}"),
];

// `on`: picking the alignment a cell already has keeps it (Sheets), not back to General.
const H_ALIGN: &[(&str, &str, &str)] = &[
    ("icon:format_align_left|Left", "home.alignLeft", r#"{"on":true}"#),
    ("icon:format_align_center|Centre", "home.alignCenter", r#"{"on":true}"#),
    ("icon:format_align_right|Right", "home.alignRight", r#"{"on":true}"#),
];

const V_ALIGN: &[(&str, &str, &str)] = &[
    ("icon:vertical_align_top|Top", "home.alignTop", "{}"),
    ("icon:vertical_align_center|Middle", "home.alignMiddle", "{}"),
    ("icon:vertical_align_bottom|Bottom", "home.alignBottom", "{}"),
];

// Sheets also has Clip; GridCraft has no clip mode yet.
const WRAP: &[(&str, &str, &str)] = &[
    ("icon:keyboard_tab|Overflow", "home.wrapText", r#"{"on":false}"#),
    ("icon:wrap_text|Wrap", "home.wrapText", r#"{"on":true}"#),
    ("icon:format_text_clip|Clip", "home.wrapText", r#"{"on":false,"clip":true}"#),
];

const ROTATION: &[(&str, &str, &str)] = &[
    ("icon:text_rotation_none|None", "home.orientation", r#"{"angle":0}"#),
    ("icon:text_rotation_angleup|Tilt up", "home.orientation", r#"{"angle":45}"#),
    ("icon:text_rotation_angledown|Tilt down", "home.orientation", r#"{"angle":-45}"#),
    ("icon:text_rotate_vertical|Stack vertically", "home.orientation", r#"{"angle":"vertical"}"#),
    ("icon:text_rotate_up|Rotate up", "home.orientation", r#"{"angle":90}"#),
    ("icon:text_rotation_down|Rotate down", "home.orientation", r#"{"angle":-90}"#),
];

const FUNCTIONS: &[(&str, &str, &str)] = &[
    ("SUM", "formulas.autoSum", r#"{"function":"SUM"}"#),
    ("AVERAGE", "formulas.autoSum", r#"{"function":"AVERAGE"}"#),
    ("COUNT", "formulas.autoSum", r#"{"function":"COUNT"}"#),
    ("MAX", "formulas.autoSum", r#"{"function":"MAX"}"#),
    ("MIN", "formulas.autoSum", r#"{"function":"MIN"}"#),
    ("-", "", ""),
    ("More functions…", "formulas.insertFunction", "{}"),
];

/// The font list, Sheets-like with Roboto first (Roboto is bundled; sans-serif names render in it
/// until more faces are bundled, serif and monospace names use built-in faces).
/// The font menu: the bundled Roboto, then the web fonts (app/webfonts.txt) A–Z, as in Sheets.
fn fonts() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = crate::fonts::WEB_FONTS.iter().map(|(menu, _)| *menu).collect();
    v.push("Roboto");
    v.sort_by_key(|f| f.to_lowercase());
    v
}

const FONT_SIZES: &[u32] = &[6, 7, 8, 9, 10, 11, 12, 14, 18, 24, 36];
const ZOOMS: &[u32] = &[50, 75, 90, 100, 125, 150, 200];

/// Per-session state of the chrome.
#[derive(Default)]
pub struct Shell {
    /// "Hide the menus" (Ctrl+Shift+F in Sheets): only the toolbar shows.
    pub compact: bool,
    /// The font size box while it's being typed in.
    size_draft: Option<String>,
    /// The spreadsheet's name while it's being renamed (click the title).
    title_draft: Option<String>,
    /// The document `title_draft` names; the draft goes when another one is on the page.
    title_doc: Option<u64>,
    /// The custom colour picker (⊕ in the colour menus).
    custom: crate::colourpicker::CustomPicker,
    /// Format › Number › Custom currency.
    currency: crate::currency::CustomCurrency,
    /// Help › Keyboard shortcuts and Help › Search the menus.
    help: crate::shortcuts::Help,
    /// Smart Fill's suggestion card under the next empty cell of a column being typed.
    smart: crate::smartfill::SmartFill,
    /// The bar of the filter view open in this tab (Data › Filter views).
    views: filterviews::Bar,
    /// Borders menu: the colour and line style the next border is drawn with (to-do row 66).
    border_colour: Option<u32>,
    border_style: usize,
    /// Card 52: compact mode was read from this browser and F11 was set up (first frame).
    pub(crate) started: bool,
    /// How many toolbar tools are in the "..." menu now (test hook).
    pub toolbar_hidden: usize,
    /// Whether the menus are folded into one "Menu" button now (test hook).
    pub menus_folded: bool,
}

/// What the toolbar shows for the active cell.
struct Current {
    font: String,
    size: f32,
    zoom: u16,
    bold: bool,
    italic: bool,
    strike: bool,
}

impl Current {
    /// Whether the toolbar button that runs `id` is on for the active cell.
    fn on(&self, id: &str) -> bool {
        match id {
            "home.bold" => self.bold,
            "home.italic" => self.italic,
            "home.strikethrough" => self.strike,
            _ => false,
        }
    }
}

fn current(app: &SheetApp) -> Current {
    let d = app.session.active();
    let style = d.and_then(|d| {
        let sh = d.wb.active()?;
        Some(d.wb.styles.get(sh.style_id(d.selection.active)).clone())
    });
    let zoom = d.and_then(|d| d.wb.active().map(|sh| sh.zoom)).unwrap_or(100);
    match style {
        Some(st) => {
            Current { font: st.font.name.clone(), size: st.font.size, zoom, bold: st.font.bold, italic: st.font.italic, strike: st.font.strike }
        }
        None => Current { font: starbase_design::DEFAULT_FONT.into(), size: 10.0, zoom, bold: false, italic: false, strike: false },
    }
}

/// A menu entry's parameters; `@date`, `@time` and `@datetime` become the default formats from
/// File › Settings.
fn params(text: &str) -> serde_json::Value {
    let (date, time, datetime) = crate::settings::default_codes();
    let text =
        text.replace("\"@datetime\"", &format!("{datetime:?}")).replace("\"@date\"", &format!("{date:?}")).replace("\"@time\"", &format!("{time:?}"));
    serde_json::from_str(&text).unwrap_or_else(|_| json!({}))
}

/// Sheets-style flat buttons for the menu bar and toolbar: no border or fill at rest, a soft
/// rounded grey on hover (#DDE3EA), darker while pressed or while its menu is open (#C9D3DF),
/// the same as Starbase Docs. (A button drawn with `.frame(false)` would get no fill at all.)
fn flat(ui: &mut Ui) {
    // In dark the light HOVER/PRESSED fills would sit under light text and hide an open menu's name.
    let (hover, pressed) = if theme::photo_dark() { (theme::hover(), theme::drive_selection()) } else { (theme::HOVER, theme::PRESSED) };
    let w = &mut ui.style_mut().visuals.widgets;
    for (state, fill) in [(&mut w.inactive, egui::Color32::TRANSPARENT), (&mut w.hovered, hover), (&mut w.active, pressed), (&mut w.open, pressed)] {
        state.bg_stroke = Stroke::NONE;
        state.weak_bg_fill = fill;
        state.corner_radius = egui::CornerRadius::same(4);
        state.expansion = 0.0;
    }
}

fn icon_or_text(ui: &mut Ui, name: &str, tip: &str) -> egui::Response {
    tool_button(ui, name, tip, false)
}

/// A toolbar button (inside [`flat`]): grey on hover and press; light blue (#D3E3FD) when `on`
/// (Bold on a bold cell), as in Google Sheets and Starbase Docs.
fn tool_button(ui: &mut Ui, name: &str, tip: &str, on: bool) -> egui::Response {
    let b = match icons::icon(name) {
        Some(img) => Button::image(img),
        None => Button::new(RichText::new(name).size(crate::house::BODY).color(theme::text_dim())),
    };
    // A set fill replaces the hover and pressed fills too: only a button that is on has one.
    let b = if on { b.fill(if theme::photo_dark() { theme::drive_selection() } else { theme::ON }) } else { b };
    ui.add(b.min_size(vec2(28.0, 28.0))).on_hover_text(tip)
}

/// Help › About Starbase.
const ABOUT: &str = "panel:about";

/// GridCraft's own About (its File page and ribbon have one) is never shown: ours is.
pub(crate) fn own_about(app: &mut SheetApp, ctx: &egui::Context) {
    if app.dialog.as_ref().is_some_and(|d| d.name == "about") {
        app.dialog = None;
        starbase_design::about::take_over(ctx);
    }
}

/// The About window, over a sheet or Drive; the page behind it gets no keys.
pub(crate) fn about_ui(ctx: &egui::Context) {
    if starbase_design::about::is_open(ctx) {
        crate::input::note_modal(ctx);
    }
    for (name, rect) in starbase_design::about::ui(ctx, theme::look(), "") {
        crate::house::target(ctx, &name, rect);
    }
}

impl Shell {
    /// The name being typed in the header.
    #[cfg(test)]
    pub(crate) fn renaming(&self) -> Option<&str> {
        self.title_draft.as_deref()
    }

    pub fn ui(&mut self, app: &mut SheetApp, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        own_about(app, &ctx);
        about_ui(&ctx);
        self.custom.ui(app, &ctx);
        self.currency.ui(app, &ctx);
        // First, so that what is typed right after Ctrl+/ is already the search box's.
        sheets_keys(app, &ctx, &mut self.smart, &self.help);
        if let Some(found) = self.help.ui(app, &ctx) {
            run_found(app, &ctx, &found);
        }
        self.smart.ui(app, &ctx);
        crate::formulaimages::fetch_wanted(&ctx);
        if !self.started {
            // Card 52: compact mode is remembered per browser; F11 = View › Full screen.
            self.started = true;
            self.compact = starbase_design::browser::load_compact(COMPACT_APP).unwrap_or(false);
            starbase_design::browser::install_f11();
        }
        // Card 142 slice 5b: compact mode follows the account once it is known (one for all apps).
        if let Some(on) = starbase_design::settings_view::compact_read() {
            self.compact = on;
        }
        // View › Show the menus, and its key (`sheets_keys`).
        if ctx.data_mut(|m| m.remove_temp::<bool>(egui::Id::unique(COMPACT_REQUEST))).is_some() {
            self.set_compact(!self.compact);
        }
        let doc = app.session.active().map(|d| d.uid);
        if self.title_doc != doc {
            self.title_doc = doc;
            self.title_draft = None;
        }
        // File › Rename: the name stands above the menus, so they show again.
        if ctx.data_mut(|m| m.remove_temp::<bool>(egui::Id::unique(RENAME_REQUEST))).is_some() && can_rename(save_info(&ctx, false).kind) {
            if self.compact {
                self.set_compact(false);
            }
            self.title_draft = Some(header_name(app));
        }
        ctx.data_mut(|m| m.insert_temp(egui::Id::unique(COMPACT_STATE), self.compact));
        if !self.compact {
            // No separator lines: Sheets' title, menus and toolbar sit on one plain background.
            // Card 52: the name and the menus share one row.
            egui::Panel::top("starsheets_title")
                .show_separator_line(false)
                .frame(starbase_design::header::frame(theme::page(), 2))
                .show(ui, |ui| self.menus_folded = starbase_design::header::place(ui, |ui| title_and_menus(app, ui, &mut self.title_draft)).0);
        } else {
            self.menus_folded = false;
        }
        egui::Panel::top("starsheets_toolbar")
            .show_separator_line(false)
            .exact_size(48.0)
            .frame(Frame::NONE.fill(theme::page()).inner_margin(Margin { left: 12, right: 12, top: 4, bottom: 6 }))
            .show(ui, |ui| self.toolbar(app, ui));
        crate::external::bar(ui);
        crate::importbar::bar(ui);
        self.views.ui(app, ui);
        // Card 177 B4: where the toolbar ends, for the "being moved" band.
        crate::moving::set_head_bottom(&ctx, ui.available_rect_before_wrap().top());
    }

    fn toolbar(&mut self, app: &mut SheetApp, ui: &mut Ui) {
        let cur = current(app);
        let framed = Frame::NONE
            .fill(if theme::photo_dark() { theme::drive_surface() } else { theme::toolbar() })
            .corner_radius(24.0)
            .inner_margin(Margin::symmetric(12, 4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_centered(|ui| {
                    flat(ui);
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let look = theme::look();
                    // Card 52: single buttons overflow into "..." from the right (a Gap line goes
                    // with the tool before it, so a divider never stands alone).
                    let out = {
                        let both = std::cell::RefCell::new((&mut *self, &mut *app));
                        let cur = &cur;
                        let mut items: Vec<starbase_design::ui::ToolbarItem> = toolbar_units()
                            .into_iter()
                            .map(|(tool, gap)| {
                                let both = &both;
                                starbase_design::ui::ToolbarItem {
                                    name: tool_name(tool),
                                    draw: Box::new(move |ui: &mut Ui, place| {
                                        let (shell, app) = &mut *both.borrow_mut();
                                        match place {
                                            starbase_design::ui::Place::Bar => {
                                                shell.tool(app, ui, tool, cur);
                                                if gap {
                                                    shell.tool(app, ui, &Gap, cur);
                                                }
                                            }
                                            starbase_design::ui::Place::Menu => shell.menu_tool(app, ui, tool, cur),
                                        }
                                    }),
                                }
                            })
                            .collect();
                        starbase_design::ui::overflow_toolbar(ui, look, "sheets-toolbar", COMPACT_ARROW_ROOM, &mut items)
                    };
                    self.toolbar_hidden = out.hidden;
                    if let Some(r) = out.more {
                        house::target(ui.ctx(), "toolbar:more", r);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (icon, tip) = if self.compact {
                            ("keyboard_arrow_down", "Show the menus (Ctrl+Shift+F)")
                        } else {
                            ("keyboard_arrow_up", "Hide the menus (Ctrl+Shift+F)")
                        };
                        // Card 52: in compact mode the way back is labelled ("Show menus").
                        let arrow = if self.compact {
                            ui.add(house::quiet_with(None, "Show menus", false).min_size(vec2(32.0, 28.0))).on_hover_text(tip)
                        } else {
                            icon_or_text(ui, icon, tip)
                        };
                        house::target(ui.ctx(), "toolbar:compact", arrow.rect);
                        if arrow.clicked() {
                            self.set_compact(!self.compact);
                        }
                    });
                });
            });
        house::target(ui.ctx(), "chrome:toolbar", framed.response.rect);
    }

    /// One toolbar control, drawn in the bar.
    fn tool(&mut self, app: &mut SheetApp, ui: &mut Ui, tool: &Tool, cur: &Current) {
        match tool {
            Btn(icon, tip, id, p) => {
                let r = tool_button(ui, icon, tip, cur.on(id));
                house::target(ui.ctx(), &format!("toolbar:{icon}"), r.rect);
                if r.clicked() {
                    run_tool(app, ui.ctx(), id, params(p));
                }
            }
            Txt(text, tip, id, p) => {
                let b = ui.add(Button::new(RichText::new(*text).size(15.0).color(theme::text_dim())).min_size(vec2(28.0, 28.0)));
                if b.on_hover_text(*tip).clicked() {
                    app.run_or_alert(id, params(p));
                }
            }
            Menu(icon, tip, items) => {
                let r = match icons::icon(icon) {
                    Some(img) => ui.menu_button(img, |ui| tool_menu(app, ui, items)).response,
                    None => {
                        ui.menu_button(RichText::new(*icon).size(crate::house::BODY).color(theme::text_dim()), |ui| tool_menu(app, ui, items))
                            .response
                    }
                };
                house::target(ui.ctx(), &format!("toolbar:{tip}"), r.rect);
                r.on_hover_text(*tip);
            }
            Colour(icon, tip, id, reset_label, reset_value) => {
                let img = icons::icon(icon);
                let _ = reset_label;
                let body = |ui: &mut Ui| crate::colourpicker::menu(app, ui, id, reset_value);
                let r = match img {
                    Some(img) => ui.menu_button(img, body).response,
                    None => ui.menu_button(*icon, body).response,
                };
                r.on_hover_text(*tip);
            }
            Borders => self.borders(app, ui),
            Font => {
                let r = starbase_design::ui::dropdown_menu(
                    ui,
                    starbase_design::ui::Dropdown::quiet(theme::look(), cur.font.to_string()).height(28.0),
                    |ui| {
                        // Sheets' font menu: each name in its own font, a ✓ by the current one.
                        menu_style_width(ui, 220.0);
                        ui.spacing_mut().button_padding.x = 44.0;
                        egui::ScrollArea::vertical().max_height(crate::house::menu_max_height(ui.ctx()) - 80.0).show(ui, |ui| {
                            for f in fonts() {
                                let base = egui::FontId::proportional(crate::house::BODY + 1.0);
                                let font = match crate::fonts::preview_font(ui.ctx(), f, base.size) {
                                    // Capitals already match Roboto's height; also meet Roboto's width halfway,
                                    // so narrow fonts (Impact) and wide ones (Verdana) look about as big.
                                    Some(p) => {
                                        let width =
                                            |id: egui::FontId| ui.painter().layout_no_wrap(f.to_string(), id, theme::text()).size().x.max(1.0);
                                        let k = (width(base.clone()) / width(p.clone())).sqrt().clamp(0.85, 1.25);
                                        egui::FontId::new(p.size * k, p.family)
                                    }
                                    None => base,
                                };
                                let r = ui.add(
                                    Button::new(RichText::new(f).font(font).color(theme::text()))
                                        .shortcut_text("")
                                        .frame_when_inactive(false)
                                        .min_size(vec2(220.0, crate::house::ROW_HEIGHT)),
                                );
                                if f == cur.font {
                                    ui.painter().text(
                                        r.rect.left_center() + vec2(16.0, 0.0),
                                        egui::Align2::LEFT_CENTER,
                                        "✔",
                                        egui::FontId::proportional(16.0),
                                        theme::text(),
                                    );
                                }
                                if r.clicked() {
                                    app.run_or_alert("home.fontName", json!({ "name": f }));
                                    ui.close();
                                }
                            }
                        });
                    },
                );
                r.on_hover_text("Font");
            }
            FontSize => self.font_size(app, ui, cur.size),
            Zoom => {
                let button = starbase_design::ui::Dropdown::quiet(theme::look(), format!("{}%", cur.zoom)).height(28.0);
                let r = starbase_design::ui::dropdown_menu(ui, button, |ui| {
                    let labels: Vec<String> = ZOOMS.iter().map(|z| format!("{z}%")).collect();
                    let now = ZOOMS.iter().position(|z| *z == u32::from(cur.zoom));
                    if let Some(i) = pick_rows(ui, 120.0, &labels, now) {
                        app.run_or_alert("view.zoom", json!({ "percent": ZOOMS[i] }));
                    }
                });
                r.on_hover_text("Zoom");
            }
            Gap => {
                ui.add_space(4.0);
                let (r, _) = ui.allocate_exact_size(vec2(1.0, 20.0), Sense::hover());
                ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, theme::hover()));
                ui.add_space(4.0);
            }
        }
    }

    /// One toolbar control that did not fit, drawn as a row of the "..." menu: buttons become a
    /// labelled menu row (icon, name, shortcut); controls with their own menu keep it, with their
    /// name beside them.
    fn menu_tool(&mut self, app: &mut SheetApp, ui: &mut Ui, tool: &Tool, cur: &Current) {
        match tool {
            Btn(icon, tip, id, p) | Txt(icon, tip, id, p) => {
                let (label, keys) = split_tip(tip);
                let text = RichText::new(label).size(crate::house::BODY).color(theme::text());
                let b = match icons::icon(icon) {
                    Some(img) => Button::image_and_text(img, text),
                    None => Button::new(RichText::new(format!("{icon}   {label}")).size(crate::house::BODY).color(theme::text())),
                };
                let b = b.shortcut_text(RichText::new(keys).size(13.0).color(MENU_GREY)).frame_when_inactive(false);
                let r = ui.add(b.min_size(vec2(ui.available_width(), 32.0)));
                house::target(ui.ctx(), &format!("more:{}", tool_name(tool)), r.rect);
                if r.clicked() {
                    run_tool(app, ui.ctx(), id, params(p));
                    ui.close();
                }
            }
            _ => {
                let r = ui.horizontal(|ui| {
                    flat(ui);
                    self.tool(app, ui, tool, cur);
                    ui.label(RichText::new(tool_tip(tool)).size(crate::house::BODY).color(theme::text()));
                });
                house::target(ui.ctx(), &format!("more:{}", tool_name(tool)), r.response.rect);
            }
        }
    }

    /// Turns "Hide the menus" on or off and remembers it in this browser (card 52).
    pub fn set_compact(&mut self, on: bool) {
        self.compact = on;
        starbase_design::browser::save_compact(COMPACT_APP, on);
    }

    /// Sheets' borders menu: the border presets on the left; on the right the colour and the
    /// line style (thin, medium, thick, dashed, dotted, double) that the next preset uses.
    fn borders(&mut self, app: &mut SheetApp, ui: &mut Ui) {
        let body = |ui: &mut Ui| {
            flat(ui);
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            ui.horizontal_top(|ui| {
                egui::Grid::new("starsheets_border_presets").spacing(vec2(4.0, 4.0)).show(ui, |ui| {
                    for (i, (label, id, p)) in BORDERS.iter().enumerate() {
                        let (name, tip) = label.trim_start_matches("icon:").split_once('|').unwrap_or((label, ""));
                        let r = icon_or_text(ui, name, tip);
                        house::target(ui.ctx(), &format!("borders:{tip}"), r.rect);
                        if r.clicked() {
                            let mut params = params(p);
                            params["style"] = json!(BORDER_STYLES[self.border_style].1);
                            if let Some(rgb) = self.border_colour {
                                params["color"] = json!(format!("#{rgb:06X}"));
                            }
                            app.run_or_alert(id, params);
                        }
                        if (i + 1) % 5 == 0 {
                            ui.end_row();
                        }
                    }
                });
                let (r, _) = ui.allocate_exact_size(vec2(1.0, 64.0), Sense::hover());
                ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, theme::divider()));
                ui.vertical(|ui| {
                    // The colour button shows the colour in a bar under the pencil.
                    let colour =
                        self.border_colour.map_or(theme::text(), |rgb| egui::Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8));
                    let cr = match icons::icon("border_color_pen") {
                        Some(img) => ui.menu_button(img, |ui| match crate::colourpicker::palette_open(ui, self.border_colour, false, false) {
                            Some(crate::colourpicker::Choice::Colour(rgb)) => self.border_colour = Some(rgb),
                            Some(crate::colourpicker::Choice::Reset) => self.border_colour = None,
                            _ => {}
                        }),
                        None => ui.menu_button("Colour", |_| {}),
                    }
                    .response;
                    // Where border_color's own bar sits in the 18 px icon (the icon starts one button
                    // padding in from the left, centred top to bottom): 1.5-16.5 px across, the
                    // bottom 3 px (to-do row 77).
                    let (x, y) = (cr.rect.left() + ui.spacing().button_padding.x, cr.rect.center().y - 9.0);
                    ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(x + 1.5, y + 15.0), egui::pos2(x + 16.5, y + 18.0)), 0.0, colour);
                    cr.on_hover_text("Border colour");
                    let sr = match icons::icon("line_style") {
                        Some(img) => ui.menu_button(img, |ui| {
                            menu_style_width(ui, 120.0);
                            for (k, (name, _)) in BORDER_STYLES.iter().enumerate() {
                                let r =
                                    ui.add_sized([120.0, crate::house::ROW_HEIGHT], Button::new("").frame_when_inactive(false)).on_hover_text(*name);
                                line_sample(ui, r.rect.shrink2(vec2(28.0, 0.0)), k, self.border_style == k);
                                if r.clicked() {
                                    self.border_style = k;
                                }
                            }
                        }),
                        None => ui.menu_button("Style", |_| {}),
                    }
                    .response;
                    sr.on_hover_text("Border style");
                });
            });
        };
        // Picking a preset, colour or line style keeps the menus open (to-do 2 row 26): they close
        // only on a click outside. The submenus inherit this from the outer menu.
        let stay = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        // So a letter is for the cell, also while this is still open after a pick.
        let ctx = ui.ctx().clone();
        let r = crate::input::not_a_menu(&ctx, || match icons::icon("border_all") {
            Some(img) => egui::containers::menu::MenuButton::new(img).config(stay).ui(ui, body).0,
            None => egui::containers::menu::MenuButton::new("Borders").config(stay).ui(ui, body).0,
        });
        house::target(ui.ctx(), "toolbar:borders", r.rect);
        r.on_hover_text("Borders");
    }

    /// Sheets' size box: − [10] +, type a size and press Enter; the arrow lists common sizes.
    fn font_size(&mut self, app: &mut SheetApp, ui: &mut Ui, size: f32) {
        let shown = if size.fract() == 0.0 { format!("{}", size as i32) } else { format!("{size}") };
        if icon_or_text(ui, "remove", "Decrease font size").clicked() {
            app.run_or_alert("home.decreaseFontSize", json!({}));
        }
        let mut text = self.size_draft.clone().unwrap_or_else(|| shown.clone());
        // Sheets' size box: the number and its ▾ inside one thin grey box (to-do row 68).
        let (r, picked) = Frame::NONE
            .stroke(Stroke::new(1.0, theme::edge()))
            .corner_radius(f32::from(crate::house::FIELD_RADIUS))
            .inner_margin(Margin { left: 2, right: 0, top: 0, bottom: 0 })
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.horizontal(|ui| {
                    let r = ui.add(
                        starbase_design::half_written::edit_line(&mut starbase_design::half_written::WindowField(&mut text))
                            .frame(Frame::NONE)
                            .desired_width(26.0)
                            .min_size(vec2(26.0, 24.0))
                            .align(egui::Align2::CENTER_CENTER),
                    );
                    let mut picked = None;
                    let arrow = starbase_design::ui::Dropdown::quiet(theme::look(), "").name("Font sizes").colour(theme::text_dim()).height(24.0);
                    starbase_design::ui::dropdown_menu(ui, arrow, |ui| {
                        let labels: Vec<String> = FONT_SIZES.iter().map(u32::to_string).collect();
                        let now = FONT_SIZES.iter().position(|s| f64::from(*s) == f64::from(size));
                        picked = pick_rows(ui, 96.0, &labels, now).map(|i| FONT_SIZES[i]);
                    })
                    .on_hover_text("Font sizes");
                    (r, picked)
                })
                .inner
            })
            .inner;
        if let Some(s) = picked {
            app.run_or_alert("home.fontSize", json!({ "size": s }));
        }
        if r.changed() {
            self.size_draft = Some(text.clone());
        }
        if r.lost_focus() {
            if ui.input(|i| i.key_pressed(egui::Key::Enter))
                && let Ok(v) = text.trim().parse::<f64>()
            {
                app.run_or_alert("home.fontSize", json!({ "size": v }));
            }
            self.size_draft = None;
        }
        r.on_hover_text("Font size");
        if icon_or_text(ui, "add", "Increase font size").clicked() {
            app.run_or_alert("home.increaseFontSize", json!({}));
        }
    }
}

/// A toolbar dropdown, Sheets style: a strip of icons (borders, alignment, wrapping, rotation)
/// or a list whose entries may show a grey example on the right ("Currency|£1,000.12").
fn tool_menu(app: &mut SheetApp, ui: &mut Ui, items: &[(&str, &str, &str)]) {
    let icon_row = items.iter().all(|(l, _, _)| l.starts_with("icon:"));
    let run = |app: &mut SheetApp, ui: &mut Ui, id: &str, p: &str| {
        run_entry_with(app, ui.ctx(), id, params(p));
        ui.close();
    };
    if icon_row {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        flat(ui);
        let per_row = if items.len() > 6 { 5 } else { items.len() };
        egui::Grid::new(ui.scope_id().with("strip")).spacing(vec2(4.0, 4.0)).show(ui, |ui| {
            for (i, (label, id, p)) in items.iter().enumerate() {
                let (name, tip) = label.trim_start_matches("icon:").split_once('|').unwrap_or((label.trim_start_matches("icon:"), ""));
                let tip = if tip.is_empty() { name } else { tip };
                if icon_or_text(ui, name, tip).clicked() {
                    run(app, ui, id, p);
                }
                if (i + 1) % per_row == 0 {
                    ui.end_row();
                }
            }
        });
        return;
    }
    let width = menu_style(ui, false).max(if items.iter().any(|(l, _, _)| l.contains('|')) { 280.0 } else { 0.0 });
    ui.set_min_width(width);
    ui.set_max_width(width);
    for (label, id, p) in items {
        if *label == "-" {
            menu_sep_width(ui, width);
            continue;
        }
        let (name, sample) = label.split_once('|').unwrap_or((label, ""));
        let on = !crate::merge::is_merge(id) || entry_enabled(app, ui.ctx(), id);
        if ui.add_enabled_ui(on, |ui| ui.add_sized([width, 32.0], menu_row(name, sample, false))).inner.clicked() {
            run(app, ui, id, p);
        }
    }
}

/// The name in the title row: the file's name without its extension ("Budget", not
/// "Budget.xlsx"), as Sheets shows it; Drive's details are where the extension shows.
pub(crate) fn header_name(app: &SheetApp) -> String {
    let Some(d) = app.session.active() else { return "Untitled spreadsheet".into() };
    if !d.title.trim().is_empty() {
        return d.title.clone();
    }
    let shown = d.display_title();
    std::path::Path::new(&shown).file_stem().map_or(shown.clone(), |s| s.to_string_lossy().into_owned())
}

/// Card 52 (design A5): the two-line header. Logo spanning both lines; line 1 = name (middle
/// truncated, full name on hover, click to rename) + save chip (= version history); line 2 = the
/// menus, overflowing into "More"; right block = Search menus, Share, account, always visible.
/// Returns false (the menus are never folded into one button any more).
fn title_and_menus(app: &mut SheetApp, ui: &mut Ui, title_draft: &mut Option<String>) -> bool {
    let name = header_name(app);
    let dirty = app.session.active().is_some_and(|d| d.is_dirty());
    let look = theme::look();
    let info = save_info(ui.ctx(), dirty);
    let share = share_button(ui.ctx());
    #[cfg(target_arch = "wasm32")]
    let me = crate::account::header_me(ui.ctx()).map(|(m, pic)| (m.name, m.username, m.colour, pic, m.owner));
    #[cfg(not(target_arch = "wasm32"))]
    let me: Option<(String, String, String, Option<egui::TextureHandle>, bool)> = None;
    let me = me.as_ref().map(|(name, username, colour, pic, owner)| starbase_design::account::Me {
        name,
        username,
        colour,
        picture: pic.clone(),
        can_edit_picture: true,
        #[cfg(target_arch = "wasm32")]
        has_password: crate::account::has_password(),
        #[cfg(not(target_arch = "wasm32"))]
        has_password: true,
        owner: *owner,
    });
    // Card 310: the folder icon, once the server has said where the file is.
    let place_info = crate::placemove::place();
    let place = place_info.as_ref().map(|p| starbase_design::header::Place { crumbs: &p.crumbs, text: &p.text, can_move: p.can_move });
    let bar = starbase_design::header::Bar {
        save: &info,
        dark: theme::photo_dark(),
        page: theme::page(),
        comments: None,
        share,
        search: true,
        app: "sheets",
        me,
        place,
    };
    let titles: Vec<&str> = MENUS.iter().map(|(t, _)| *t).collect();
    let out = starbase_design::header::two_line(ui, look, &bar, &titles, &mut |ui, part| match part {
        starbase_design::header::Part::Name(room) => {
            rename_box(app, ui, &name, title_draft, room, can_rename(info.kind));
            None
        }
        starbase_design::header::Part::Menu(i) => {
            let (title, items) = MENUS[i];
            Some(starbase_design::header::menu_title(ui, look, title, None, |ui| menu_items(app, ui, items, title)))
        }
        starbase_design::header::Part::MoreGroup(i) => {
            menu_items(app, ui, MENUS[i].1, MENUS[i].0);
            None
        }
        starbase_design::header::Part::BeforeShare => None,
        starbase_design::header::Part::Extras => {
            // The other people with this file open, left of your picture.
            #[cfg(target_arch = "wasm32")]
            if !crate::live::others().is_empty() {
                crate::account::others_ui(ui);
                ui.add_space(8.0);
            }
            #[cfg(not(target_arch = "wasm32"))]
            let _ = ui;
            None
        }
    });
    if out.place {
        crate::placemove::click();
    }
    crate::placemove::ui(ui.ctx(), matches!(info.kind, Kind::Saved | Kind::New));
    #[cfg(target_arch = "wasm32")]
    crate::account::header_done(ui.ctx(), &out.account);
    if let Some(slug) = out.switch {
        ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique("starsheets_files_request"), format!("app:{slug}")));
    }
    for (name, rect) in &out.targets {
        house::target(ui.ctx(), name, *rect);
    }
    // The old name the tests and scripts know.
    if let Some((_, r)) = out.targets.iter().find(|t| t.0 == "bar:save") {
        house::target(ui.ctx(), "save-icon", *r);
    }
    house::target(ui.ctx(), "chrome:title-menus", ui.min_rect());
    ui.ctx().data_mut(|m| {
        m.insert_temp(egui::Id::unique("starbase_bar_state"), (info.kind.word(), ""));
        m.insert_temp(egui::Id::unique(HEADER_STATE), (out.chip.clone(), out.more.clone(), out.menus_shown, MENUS.len(), out.gap));
    });
    if out.history && info.history {
        ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique("starsheets_files_request"), "versions".to_string()));
    }
    if out.search {
        ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique(crate::shortcuts::SEARCH_REQUEST), true));
    }
    if out.share {
        run_entry(app, ui.ctx(), SHARE);
    }
    false
}

/// Whether this person may only look at (or comment on) the open file. Not `read_only`: that is also on while
/// the owner's own file loads.
fn views_only(ctx: &egui::Context) -> bool {
    save_info(ctx, false).kind == Kind::ViewOnly
}

/// Whether Rename and Move to bin can do anything: not for somebody who may not change the file, nor for a file that
/// can't be found any more, nor while it is still coming: an empty spreadsheet stands for it then, and its name would
/// become the file's. Saving that waits (offline, signed out, a problem) takes nothing away from its owner.
fn can_rename(kind: Kind) -> bool {
    !matches!(kind, Kind::Opening | Kind::ViewOnly | Kind::CommentOnly | Kind::Refused | Kind::Gone)
}

/// Why a row is grey, where its sentence alone would leave somebody guessing.
fn why_grey(ctx: &egui::Context, id: &str) -> Option<&'static str> {
    (matches!(id, SHARE | RENAME | "panel:bin") && save_info(ctx, false).kind == Kind::Gone)
        .then_some("Not now: this file can't be found where it was. It is in the Bin, it was moved, or it isn't shared with you any more.")
}

/// The header's Share button, which File › Share follows: greyed, never hidden, for viewers and commenters
/// (share_rule, James 2026-11-30). None where files aren't shared (the desktop program).
fn share_button(ctx: &egui::Context) -> Option<starbase_design::header::Share> {
    use starbase_design::share_rule;
    #[cfg(target_arch = "wasm32")]
    let available = Some(crate::share::can_share());
    #[cfg(all(test, not(target_arch = "wasm32")))]
    let available = ctx.data(|m| m.get_temp::<bool>(egui::Id::unique(CAN_SHARE)));
    #[cfg(not(any(test, target_arch = "wasm32")))]
    let available: Option<bool> = None;
    Some(share_rule::button(share_rule::role_from(views_only(ctx), false), available?))
}

/// Card 52: the header's state for the test hook: (chip words, menus shown, menus in all, gap).
pub const HEADER_STATE: &str = "starbase_header_state";

/// Where the open file's saving stands, for the save symbol and the test hook. The words differ
/// by place ("Saved", "Saved to this computer") but the state doesn't, so nothing matches on the
/// words (looks review 2 item 4: desktop showed a red dot on a saved file).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
// The live editing states are only made in the web app (live.rs); the desktop app has none.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "live editing states are web-only"))]
pub enum SaveState {
    Saved,
    Saving,
    /// Live editing: this person may only read the file.
    ViewOnly,
    /// Live editing: not connected yet, nothing waiting to be sent.
    Connecting,
    /// Live editing: not connected, with changes waiting to be sent.
    Offline,
    /// The same, because the person is signed out.
    SignedOut,
    /// The server couldn't save it.
    Problem,
    /// Live editing: in the Bin, or not shared with this person any more.
    Gone,
    /// The file is being read and calculated: nothing is written, so the bar must not say
    /// "Saving…" (a slow sheet showed it for 6 s on every open).
    Opening,
}

/// The state and the words the save symbol shows (files.rs, live.rs and native.rs set it).
#[derive(Clone, Debug, PartialEq)]
pub struct SaveStatus {
    pub state: SaveState,
    pub text: String,
}

impl SaveStatus {
    pub fn new(state: SaveState, text: impl Into<String>) -> SaveStatus {
        SaveStatus { state, text: text.into() }
    }
}

/// The egui memory key holding a [`SaveStatus`].
pub const SAVE_STATUS: &str = "starsheets_save_status";

/// The save symbol's status for a file this tab saves by itself (no live link, files.rs): an
/// error, a file being opened (`opening`), changes on their way (`unsaved`), or saved to the
/// server (`linked`).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "files.rs is web-only; tests call it"))]
pub fn file_status(opening: bool, error: Option<&str>, unsaved: bool, linked: bool) -> Option<SaveStatus> {
    if let Some(e) = error {
        Some(SaveStatus::new(SaveState::Problem, format!("Not saved: {e}")))
    } else if opening {
        // Reading and calculating a big file keeps the tab busy for seconds, and writes nothing:
        // never "Saving…" (the tab is busy, so `unsaved` may be set too).
        Some(SaveStatus::new(SaveState::Opening, "Opening…"))
    } else if unsaved {
        Some(SaveStatus::new(SaveState::Saving, "Saving…"))
    } else if linked {
        Some(SaveStatus::new(SaveState::Saved, "Saved"))
    } else {
        None
    }
}

/// Sets the save symbol's status; `None` leaves it to the workbook's own changed flag.
pub fn set_save_status(ctx: &egui::Context, status: Option<SaveStatus>) {
    let id = egui::Id::unique(SAVE_STATUS);
    ctx.data_mut(|m| {
        if let Some(s) = status {
            m.insert_temp(id, s);
        } else {
            m.remove::<SaveStatus>(id);
        }
    });
}

/// The save symbol's status: what was set, else saved or not by the workbook's changed flag.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the web test hook's only"))]
pub fn save_status(ctx: &egui::Context, dirty: bool) -> SaveStatus {
    let set = ctx.data(|m| m.get_temp::<SaveStatus>(egui::Id::unique(SAVE_STATUS)));
    set.unwrap_or_else(|| if dirty { SaveStatus::new(SaveState::Problem, "Not saved") } else { SaveStatus::new(SaveState::Saved, "Saved") })
}

/// The facts for the text beside the name: the [`SaveStatus`] with when and who (files.rs, native.rs).
pub fn save_info(ctx: &egui::Context, dirty: bool) -> Info {
    let set = ctx.data(|m| m.get_temp::<SaveStatus>(egui::Id::unique(SAVE_STATUS)));
    let last = ctx.data(|m| m.get_temp::<Option<LastSave>>(egui::Id::unique(LAST_SAVE))).flatten();
    let local = set.as_ref().is_some_and(|s| s.text.contains("this computer"));
    let mut info = Info { last, local, history: !local, ..Info::default() };
    info.kind = match set {
        None if dirty => Kind::Unsaved,
        None => Kind::New,
        Some(s) => match s.state {
            SaveState::Saved => Kind::Saved,
            SaveState::Saving => Kind::Saving,
            // Inside a shared drive the line says why ("View only: you are a Viewer in Team").
            SaveState::ViewOnly => {
                info.why = starbase_design::drive_reason::why_line(&s.text).unwrap_or_default();
                Kind::ViewOnly
            }
            // Nothing waiting to be sent: the file on the server is up to date while the live
            // link (re)connects, so the chip says Saved (as Docs does), not Offline.
            SaveState::Connecting => Kind::Saved,
            SaveState::Offline => {
                info.keeping = Some(starbase_design::unsent::Keeping::Nothing);
                Kind::Offline
            }
            SaveState::SignedOut => Kind::SignedOut,
            SaveState::Opening => Kind::Opening,
            SaveState::Gone => Kind::Gone,
            SaveState::Problem => {
                info.said = starbase_design::saved::plain(&s.text).to_string();
                Kind::Problem
            }
        },
    };
    info.history &= info.kind != Kind::New;
    info
}

/// The egui memory key holding the file's last save (`Option<LastSave>`).
pub const LAST_SAVE: &str = "starsheets_last_save";

/// The Material Symbols icon Sheets shows beside a menu item (docs/sheets-menus.md).
pub const MENU_ICONS: &[(&str, &str)] = &[
    ("New spreadsheet", "note_add"),
    ("Open", "folder_open"),
    ("Import", "upload"),
    ("Make a copy", "content_copy"),
    ("Move to bin", "delete"),
    ("Version history", "history"),
    ("Download", "download"),
    ("Details", "info"),
    ("Settings", "settings"),
    ("Print", "print"),
    ("Undo", "undo"),
    ("Redo", "redo"),
    ("Cut", "content_cut"),
    ("Copy", "content_copy"),
    ("Paste", "content_paste"),
    ("Paste special", "content_paste"),
    ("Delete", "delete"),
    ("Find and replace", "find_replace"),
    ("Show", "visibility"),
    ("Freeze", "grid_on"),
    ("Group", "add_box"),
    ("Zoom", "zoom_in"),
    ("Cells", "check_box_outline_blank"),
    ("Rows", "table_rows"),
    ("Columns", "view_column"),
    ("Sheet", "tab"),
    ("Chart", "insert_chart"),
    ("Pivot table", "pivot_table_chart"),
    ("Image", "image"),
    ("Function", "functions"),
    ("Link", "link"),
    ("Comment", "add_comment"),
    ("Note", "sticky_note_2"),
    ("Table", "table"),
    ("Number", "numbers_123"),
    ("Text", "format_bold"),
    ("Alignment", "format_align_left"),
    ("Wrapping", "wrap_text"),
    ("Merge cells", "cell_merge"),
    ("Convert to table", "table"),
    ("Conditional formatting", "format_paint"),
    ("Alternating colours", "format_color_fill"),
    ("Clear formatting", "format_clear"),
    ("Sort range A → Z", "sort_by_alpha"),
    ("Sort range Z → A", "sort_by_alpha"),
    ("Advanced range sorting options", "sort"),
    ("Create a filter", "filter_alt"),
    ("Add a slicer", "filter_list"),
    ("Protect sheets and ranges", "lock"),
    ("Named ranges", "label"),
    ("Data validation", "rule"),
    ("Split text to columns", "call_split"),
    ("Spelling", "spellcheck"),
    ("Accessibility", "accessibility_new"),
    ("Calculate now", "calculate"),
    ("Function list", "functions"),
    (starbase_design::about::TITLE, "info"),
    ("Rotation", "text_rotation_angleup"),
    ("Font size", "format_size"),
    ("Sort range", "sort"),
    ("Sort sheet", "sort_by_alpha"),
    ("Remove filter", "filter_alt"),
    ("Filter views", "filter_list"),
    ("Create new filter view", "add"),
    ("Save as filter view", "filter_alt"),
    ("Data clean-up", "cleaning_services"),
    ("Calculation controls", "functions"),
    ("Tick box", "check_box"),
    // Right-click menus (cells, row and column headers, sheet tabs).
    ("Insert cells", "add"),
    ("Delete cells", "delete"),
    ("Delete row", "delete"),
    ("Delete column", "delete"),
    ("Clear row", "close"),
    ("Clear column", "close"),
    ("Hide row", "visibility_off"),
    ("Hide column", "visibility_off"),
    ("Unhide rows", "visibility"),
    ("Unhide columns", "visibility"),
    ("Resize the row", "aspect_ratio"),
    ("Resize the column", "aspect_ratio"),
    ("Sort sheet A to Z", "sort_by_alpha"),
    ("Sort sheet Z to A", "sort_by_alpha"),
    ("Edit chart", "edit"),
    ("Delete chart", "delete"),
    ("Delete", "delete"),
    ("Insert link", "link"),
    ("Insert note", "sticky_note_2"),
    ("Drop-down", "arrow_drop_down_circle"),
    ("Filter by cell value", "filter_list"),
];

/// The icon of the menu row worded `label`: the one every app has for a shared row, else Sheets' own.
pub(crate) fn menu_icon_name(label: &str) -> Option<&'static str> {
    let exact = menus::icon("Help", label).or_else(|| MENU_ICONS.iter().find(|(l, _)| *l == label).map(|(_, n)| *n));
    // GridCraft's counted labels ("Insert 3 rows above", "Delete rows 3 - 5", patch 0015).
    exact.or_else(|| {
        if label.starts_with("Insert ") && (label.contains(" row") || label.contains(" column")) {
            Some("add")
        } else if label.starts_with("Delete rows") || label.starts_with("Delete columns") {
            Some("delete")
        } else {
            None
        }
    })
}

/// The icon of a row of the menu bar, by the path of its menu ("Format › Text").
/// The shared list's comes first; right-click menus and sheet tabs ask [`menu_icon_name`] and keep their look.
pub(crate) fn row_icon(path: &str, label: &str) -> Option<&'static str> {
    let shared = if path == "Format › Alignment" { "Format › Align and indent" } else { path };
    menus::icon(shared, label).or_else(|| menu_icon_name(label))
}

/// Whether the setting a menu row turns on and off is on; None for a row that is no setting.
pub(crate) fn ticked(ctx: &egui::Context, id: &str) -> Option<bool> {
    (id == "panel:compact").then(|| !ctx.data(|m| m.get_temp::<bool>(egui::Id::unique(COMPACT_STATE))).unwrap_or(false))
}

/// Asks for the Share window.
pub(crate) const SHARE_REQUEST: &str = "starsheets_share_request";
/// Tests: whether the file can be shared now, which only the web app knows.
#[cfg(test)]
pub(crate) const CAN_SHARE: &str = "starsheets_test_can_share";

/// Grey for shortcuts and the submenu arrow, as in Sheets.
const MENU_GREY: egui::Color32 = starbase_design::ui::MENU_KEYS;

/// One menu row: icon (or the same space blank when the menu has icons), 14 px label, and the
/// shortcut in grey on the right. Rows are 32 px tall and fill the menu's width.
pub fn menu_row(label: &str, keys: &str, with_icons: bool) -> Button<'static> {
    starbase_design::ui::menu_row_button(own_icon(label, with_icons), label, keys, theme::text())
}

/// The icon of a row outside the menu bar: only Sheets' own ones.
pub(crate) fn own_icon(label: &str, with_icons: bool) -> Option<egui::Image<'static>> {
    icon_slot(menu_icon_name(label), with_icons)
}

/// A row's icon in a menu with icons; without one of its own a blank, which keeps the label lined up with
/// its iconed neighbours.
fn icon_slot(name: Option<&str>, with_icons: bool) -> Option<egui::Image<'static>> {
    let blank = || icons::icon("add").map(|blank| blank.tint(egui::Color32::TRANSPARENT));
    with_icons.then(|| name.and_then(icons::icon).or_else(blank)).flatten()
}

/// Sheets-style menu: flat full-width rows with icons, grey shortcuts, ▸ for submenus, and
/// dividers with breathing room (docs/sheets-menus.md).
/// Sets a menu `Ui` up the Sheets way (flat full-width rows, grey hover) and returns its width:
/// ~320 px with icons, 220 px for plain submenus.
pub fn menu_style(ui: &mut Ui, with_icons: bool) -> f32 {
    let width = if with_icons { 320.0 } else { 220.0 };
    menu_style_width(ui, width);
    width
}

/// The Sheets menu look for a menu of any width (house.rs: 16 px side padding, 32 px rows).
pub fn menu_style_width(ui: &mut Ui, width: f32) {
    crate::house::menu(ui, width);
}

/// A toolbar drop-down list in the house style (docs/house-style.md, "Drop-down lists"): 32 px
/// rows, 16 px side padding, a ✓ by the current entry. Closes the menu on a pick.
pub fn pick_rows(ui: &mut Ui, width: f32, items: &[String], current: Option<usize>) -> Option<usize> {
    pick_rows_from(ui, width, items, current, 40.0)
}

/// [`pick_rows`] with the labels starting `text_x` from the left: 48 lines them up with the
/// labels of a menu with icons (Data › Filter views lists its views under two such rows).
pub fn pick_rows_from(ui: &mut Ui, width: f32, items: &[String], current: Option<usize>, text_x: f32) -> Option<usize> {
    menu_style_width(ui, width);
    ui.spacing_mut().button_padding.x = text_x;
    let mut hit = None;
    for (i, label) in items.iter().enumerate() {
        let r = ui.add(
            Button::new(RichText::new(label).size(crate::house::BODY).color(theme::text()))
                .frame_when_inactive(false)
                .min_size(vec2(width, crate::house::ROW_HEIGHT)),
        );
        if Some(i) == current {
            ui.painter().text(
                r.rect.left_center() + vec2(14.0, 0.0),
                egui::Align2::LEFT_CENTER,
                "✔",
                egui::FontId::proportional(16.0),
                theme::text(),
            );
        }
        if r.clicked() {
            hit = Some(i);
            ui.close();
        }
    }
    hit
}

/// A Sheets menu divider: a light line with 8 px above and below.
pub fn menu_sep_width(ui: &mut Ui, width: f32) {
    starbase_design::ui::menu_divider(ui, theme::divider(), width);
}

/// GridCraft's cell and header menus drawn with our rows (patch 0015).
pub const MENU_LOOK: gridcraft_ui_egui::MenuLook = gridcraft_ui_egui::MenuLook {
    style: |ui| menu_style(ui, true),
    row: |label, keys| menu_row(label, keys, true),
    // As wide as the menu itself (320 for cell menus; a drop-down list is only as wide as its
    // choices, and a fixed 320 made it wider than its rows' highlight).
    sep: |ui| menu_sep_width(ui, ui.min_rect().width().max(1.0)),
    list_style,
    // The empty shortcut's stretch keeps the label at the left (as in menu_row).
    list_row: |label| Button::new(RichText::new(label.to_string()).size(crate::house::BODY).color(theme::text())).shortcut_text(""),
    list_item: Some(list_item),
};

/// A data-validation drop-down list: only as wide as its longest choice, plus the 16 px row
/// padding each side and room for the scroll bar (James, to-do row 75).
fn list_style(ui: &mut Ui, items: &[String]) -> f32 {
    // "Edit rule" sits under the choices (patch 0074): the list is at least as wide as it. Room
    // too for a tick box and a chip's padding (list_item).
    let width = crate::house::fit_width(ui, items.iter().map(String::as_str).chain(["Edit rule"]), false) + LIST_EXTRA;
    menu_style_width(ui, width);
    width
}

/// What a drop-down row needs beyond its text: a tick box and the gap after it, and a chip's
/// padding.
const LIST_EXTRA: f32 = LIST_TICK + house::M + 2.0 * LIST_CHIP_PAD;
const LIST_TICK: f32 = 20.0;
const LIST_CHIP_PAD: f32 = 10.0;
const LIST_CHIP_HEIGHT: f32 = 24.0;
/// Google's grey for a choice without a colour of its own (GridCraft's chips use the same).
const CHIP_GREY: egui::Color32 = egui::Color32::from_rgb(0xE8, 0xEA, 0xED);

/// One drop-down choice, as in Google Sheets: for multiple selections a tick box (blue when
/// ticked), then the choice as its coloured chip (grey without a colour). A choice of a rule
/// without chips and without a colour is plain text. Grey behind the row on hover or keyboard.
fn list_item(ui: &mut Ui, it: &gridcraft_ui_egui::ListItem<'_>) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(it.size, egui::Sense::click());
    house::target(ui.ctx(), &format!("list:{}", it.text), rect);
    if r.hovered() || it.selected {
        ui.painter().rect_filled(rect, 0.0, theme::menu_hover());
    }
    let mut x = rect.left() + f32::from(house::MENU_INSET);
    if let Some(ticked) = it.ticked {
        let tick = egui::Rect::from_min_size(egui::pos2(x, rect.center().y - LIST_TICK / 2.0), vec2(LIST_TICK, LIST_TICK));
        let icon = if ticked { icons::icon_in("check_box", house::BLUE) } else { icons::icon("check_box_outline_blank") };
        if let Some(img) = icon {
            img.paint_at(ui, tick);
        }
        x += LIST_TICK + house::M;
    }
    let p = ui.painter().with_clip_rect(rect);
    let font = egui::FontId::proportional(house::BODY);
    if it.chips || it.color.is_some() {
        let fill = it.color.unwrap_or(CHIP_GREY);
        // Dark text on a light chip, white on a dark one.
        let light = 0.299 * f32::from(fill.r()) + 0.587 * f32::from(fill.g()) + 0.114 * f32::from(fill.b()) >= 150.0;
        let ink = if light { theme::TEXT } else { egui::Color32::WHITE };
        let galley = p.layout_no_wrap(it.text.to_string(), font, ink);
        let pill = egui::Rect::from_min_size(
            egui::pos2(x, rect.center().y - LIST_CHIP_HEIGHT / 2.0),
            vec2(galley.size().x + 2.0 * LIST_CHIP_PAD, LIST_CHIP_HEIGHT),
        );
        p.rect_filled(pill, LIST_CHIP_HEIGHT / 2.0, fill);
        p.galley(egui::pos2(pill.left() + LIST_CHIP_PAD, pill.center().y - galley.size().y / 2.0), galley, ink);
    } else {
        p.text(egui::pos2(x, rect.center().y), egui::Align2::LEFT_CENTER, it.text, font, theme::text());
    }
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, it.ticked.unwrap_or(it.selected), it.text));
    r
}

/// The spreadsheet's name: click it to rename, like Sheets (Enter keeps, Esc cancels).
fn rename_box(app: &mut SheetApp, ui: &mut Ui, name: &str, draft: &mut Option<String>, room: f32, may_rename: bool) {
    // The shared name box (header.rs): same text start as Docs and Slides, and it keeps the keyboard.
    if let Some(new) = starbase_design::header::name_box(ui, name, draft, room, may_rename, theme::text()) {
        rename_doc(app, &new);
    }
}

/// Renames the active spreadsheet: the title, and a file keeps its folder and extension (the
/// download uses the new name; the desktop app renames the file on disk, native.rs).
fn rename_doc(app: &mut SheetApp, new: &str) {
    let Some(d) = app.session.active_mut() else { return };
    d.title = new.to_string();
    if let Some(p) = d.path.as_deref() {
        let p = std::path::Path::new(p);
        let has_ext = std::path::Path::new(new).extension().is_some();
        let file = match p.extension() {
            Some(e) if !has_ext => format!("{new}.{}", e.to_string_lossy()),
            _ => new.to_string(),
        };
        d.path = Some(p.with_file_name(file).to_string_lossy().into_owned());
    }
}

/// Does what choosing a menu entry with this id does: `panel:` and `ui:` ids open our panels and
/// GridCraft's dialogs, Copy/Cut/Paste go through the clipboard, anything else runs as a command.
/// The test hook's `run` takes this path too (testhook.rs), so tests do what the menus do.
pub fn run_entry(app: &mut SheetApp, ctx: &egui::Context, id: &str) {
    run_entry_with(app, ctx, id, json!({}));
}

/// Our own entries that leave a cell being typed in as it is: they open a window that reads no cells, or change how
/// the page looks. Any other `panel:` or `ui:` entry enters it first; the engine's commands have their own list
/// (`gridcraft_ui_egui::open_cell_rule`).
pub const KEEPS_OPEN_CELL: &[&str] = &[
    ABOUT,
    RENAME,
    SHARE,
    VERSIONS,
    "panel:bin",
    "panel:compact",
    "panel:details",
    "panel:freeze",
    "panel:fullscreen",
    "panel:new",
    "panel:open",
    "panel:searchMenus",
    "panel:settings",
    "panel:shortcuts",
    "panel:smartFillToggle",
    "ui:find",
];

/// `run_entry` with the parameters a menu entry carries (Freeze 2 rows, Sort sheet Z to A…).
pub fn run_entry_with(app: &mut SheetApp, ctx: &egui::Context, id: &str, params: serde_json::Value) {
    // Print and the downloads would hand out the empty spreadsheet that stands there (card 648). Opening one is
    // no matter of the file that isn't there. The desktop program opens no file by its address.
    #[cfg(any(target_arch = "wasm32", test))]
    if id.starts_with("file.") && !matches!(id, "file.open" | "file.new") && crate::notopen::stands_in(ctx) {
        return crate::arrived::say(app, "Not open", crate::notopen::NOT_OPEN.into(), None);
    }
    // A print may wait for a font (pdf_wait.rs): what it prints is entered at the press.
    if matches!(id, "file.print" | "file.exportPdf") {
        if app.settle_drafts().is_err() {
            return;
        }
        // The print screen; Download as PDF starts with the same choices. The desktop program keeps its own way.
        #[cfg(any(target_arch = "wasm32", test))]
        {
            if id == "file.print" {
                return crate::print::ask(ctx);
            }
            crate::print::start_with(app);
        }
    }
    // Our own entries follow the rule of the engine's commands (card 674): what is being typed is entered first. When
    // it can't be, GridCraft has said why, and nothing else happens.
    let ours = id.starts_with("panel:") || id.starts_with("ui:") || crate::merge::handles(id);
    if ours && !KEEPS_OPEN_CELL.contains(&id) && app.enter_open_cell().is_err() {
        return;
    }
    if crate::menuactions::handles(id) {
        return run_steps(app, id, &params);
    }
    if filterviews::handles(id) {
        return filterviews::run(app, id, &params);
    }
    // Merging and splitting ask before anything is lost (cards 413 and 414).
    if crate::merge::handles(id) {
        return crate::merge::request(ctx, id);
    }
    match id {
        "panel:smartFill" => return crate::smartfill::accept(app),
        "panel:smartFillToggle" => return crate::smartfill::set_off(!crate::smartfill::off()),
        // With parameters (the test hook) it applies them; from the menu it opens the panel.
        "panel:alternatingColours" if params.as_object().is_some_and(|o| !o.is_empty()) => {
            if let Err(e) = crate::altcolours::run(app, &params) {
                app.message = Some(("Alternating colours".into(), e));
            }
            return;
        }
        "panel:alternatingColours" => {
            ctx.data_mut(|m| m.insert_temp(egui::Id::unique(crate::altcolours::REQUEST), true));
            return;
        }
        // The engine's own commands write to a file path, which a web page hasn't got (card 408):
        // without one, the same export the Excel and PDF rows get, a browser download.
        "file.exportHtml" | "file.exportCsv" if params.get("path").is_none() => {
            gridcraft_ui_egui::backstage::export_as(app, if id == "file.exportCsv" { "csv" } else { "html" });
            return;
        }
        _ => {}
    }
    if !id.starts_with("panel:") && !id.starts_with("ui:") && !matches!(id, "edit.copy" | "edit.cut" | "edit.paste") {
        app.run_or_alert(id, params);
        // Undo and Redo are the open cell's own: it does them in the next frame.
        return ctx.request_repaint();
    }
    let request = match id {
        "panel:customcurrency" => Some(crate::currency::REQUEST),
        "panel:shortcuts" => Some(crate::shortcuts::SHORTCUTS_REQUEST),
        "panel:searchMenus" => Some(crate::shortcuts::SEARCH_REQUEST),
        RENAME => Some(RENAME_REQUEST),
        _ => None,
    };
    if let Some(key) = request {
        ctx.data_mut(|m| m.insert_temp(egui::Id::unique(key), true));
        return;
    }
    if id == SHARE {
        ctx.data_mut(|m| m.insert_temp(egui::Id::unique(SHARE_REQUEST), ()));
        return;
    }
    // "ui:<dialog>" opens one of GridCraft's dialogs (some, like conditional
    // formatting, are then shown as our own side panel).
    // "panel:dropdown" opens the data-validation panel on a new drop-down.
    if id == "panel:customdate" {
        ctx.data_mut(|m| m.insert_temp(egui::Id::unique(crate::customdate::REQUEST), true));
    } else if id == "panel:settings" {
        ctx.data_mut(|m| m.insert_temp(egui::Id::unique(crate::settings::REQUEST), true));
    } else if id == "panel:comment" {
        ctx.data_mut(|m| m.insert_temp(egui::Id::unique(crate::notes::COMMENT_REQUEST), true));
    } else if id == "panel:note" {
        ctx.data_mut(|m| m.insert_temp(egui::Id::unique(crate::notes::REQUEST), true));
    } else if id == "panel:protect" {
        ctx.data_mut(|m| m.insert_temp(egui::Id::unique(crate::protectpanel::REQUEST), -1i64));
    } else if id == "panel:customnumber" {
        ctx.data_mut(|m| m.insert_temp(egui::Id::unique(crate::customnumber::REQUEST), true));
    } else if id == ABOUT {
        starbase_design::about::open(ctx);
    } else if id == "panel:fullscreen" {
        starbase_design::browser::toggle_fullscreen();
    } else if id == "panel:compact" {
        ctx.data_mut(|m| m.insert_temp(egui::Id::unique(COMPACT_REQUEST), true));
    } else if id == "panel:chart" {
        ctx.data_mut(|m| m.insert_temp(egui::Id::unique(crate::chartpanel::REQUEST), true));
    } else if id == "panel:dropdown" {
        ctx.data_mut(|m| m.insert_temp(egui::Id::unique(crate::dvpanel::DROPDOWN_REQUEST), true));
    } else if id == "panel:imageInCell" || id == "panel:imageOverCells" {
        #[cfg(target_arch = "wasm32")]
        crate::images::pick(if id == "panel:imageInCell" { "cell" } else { "overCells" });
    } else if id == "panel:insertBelow" || id == "panel:insertRight" {
        gridcraft_ui_egui::grid::insert_after(app, id == "panel:insertBelow");
    } else if let Some(what) = id.strip_prefix("panel:") {
        // File actions (files.rs reads this from egui memory).
        ctx.data_mut(|m| m.insert_temp(egui::Id::unique("starsheets_files_request"), what.to_string()));
    } else {
        match id.strip_prefix("ui:") {
            Some(dialog) => app.open_dialog(dialog, json!({})),
            // Through the clipboard, as the cell menu does: Copy/Cut also fill the
            // system clipboard, Paste takes the last copy (cells or text).
            None if matches!(id, "edit.copy" | "edit.cut") => app.copy_to_clipboard(ctx, id),
            None if id == "edit.paste" => app.paste_from_clipboard(),
            None => app.run_or_alert(id, json!({})),
        }
    }
}

/// A press on a toolbar button, or on its row in the "..." menu.
fn run_tool(app: &mut SheetApp, ctx: &egui::Context, id: &str, params: serde_json::Value) {
    run_entry_with(app, ctx, id, params);
}

/// What is typed in the spreadsheet itself and entered nowhere yet, for the page's questions.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn typed_in_sheet(app: &SheetApp) -> Option<&'static str> {
    let cell = app.editor.iter().chain(&app.held_editor).any(|e| e.text != e.original.as_deref().unwrap_or_default());
    if cell { Some("in a cell") } else { typed_in_text_box(app).then_some("in a text box") }
}

/// The same for what can't be kept or entered by itself: on the tab's list, or in a text box.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn half_written(app: &SheetApp) -> Option<&'static str> {
    starbase_design::half_written::half_written().or_else(|| typed_in_text_box(app).then_some("in a text box"))
}

#[cfg(any(target_arch = "wasm32", test))]
fn typed_in_text_box(app: &SheetApp) -> bool {
    let sheet = app.session.active().and_then(|d| d.wb.active());
    app.text_box_editor.as_ref().is_some_and(|ed| {
        let shape = sheet.and_then(|sh| sh.shapes.iter().find(|s| s.id == ed.id));
        shape.is_none_or(|s| s.text != ed.text)
    })
}

/// Before Move to bin (card 679): what is being typed in a cell is entered, so that it is saved with the file. `false`:
/// something half-written is open, or the cell takes nothing; it stays open and the file stays, with the reason.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn settle_for_bin(app: &mut SheetApp) -> bool {
    use starbase_design::to_bin;
    let changed = app.editor.as_ref().filter(|e| e.original.as_ref() != Some(&e.text));
    let why = if crate::arrived::unread_changes() {
        // Those words are only in that message: they would not be in the file that comes back.
        Some("Not moved to the bin: a change you typed was not saved. Read and close that message first, then try again.".into())
    } else if let Some(what) = half_written(app) {
        Some(to_bin::half_written(what))
    } else if changed.is_some_and(|e| e.python || e.text.starts_with('=')) {
        Some(to_bin::half_written("a formula"))
    } else if changed.is_some_and(|e| app.session.locked_cell_message(e.sheet, e.cell).is_some()) {
        Some("Not moved to the bin: the cell you are typing in is locked, so your text can't be saved. Copy it if you need it and press Escape, then try again.".into())
    } else {
        None
    };
    if let Some(why) = why {
        app.message = Some(("Move to bin".into(), why));
        return false;
    }
    // Also when it says yes: a cell whose sheet is gone takes nothing, and only the message tells.
    let entered = app.settle_drafts().is_ok() && app.message.is_none();
    if let Some((_, words)) = app.message.as_mut().filter(|_| !entered) {
        *words += " The file was not moved to the bin.";
    }
    entered
}

/// Ctrl+P does what File > Print does wherever the keyboard is. The grid's own key is deaf while a cell or a box is
/// being typed in, so that press had no answer (card 648). The print comes a frame later: letters of this frame
/// are in the cell then, and like every File command it enters the cell first. `covered`: a window came over the
/// page, so what was asked is dropped; printing when it closes would come out of nowhere.
fn print_key(app: &mut SheetApp, ctx: &egui::Context, covered: bool) {
    let asked = egui::Id::unique("starsheets_print_key");
    let print = ctx.data_mut(|d| d.remove_temp::<bool>(asked)).is_some();
    if covered {
        return;
    }
    if print {
        run_entry(app, ctx, "file.print");
    }
    let pressed = ctx.input_mut(|i| {
        let mut pressed = false;
        i.events.retain(|e| match e {
            egui::Event::Key { key: egui::Key::P, pressed: true, repeat, modifiers: m, .. } if m.command && !m.shift && !m.alt => {
                pressed |= !repeat;
                false
            }
            _ => true,
        });
        pressed
    });
    if pressed {
        ctx.data_mut(|d| d.insert_temp(asked, true));
        ctx.request_repaint();
    }
}

/// Sheets' keys that GridCraft doesn't have, taken before the grid sees them: Ctrl+/ (keyboard
/// shortcuts), Alt+/ (search the menus), Ctrl+Alt+Shift+H (version history), Ctrl+Shift+F (show the menus),
/// Ctrl+Alt+M (comment), Ctrl+Alt+Y (Smart Fill) and Ctrl+Shift+V (paste values only). `card` says whether the Smart Fill key fills or first shows
/// its card ([`crate::smartfill::SmartFill::key`]).
fn sheets_keys(app: &mut SheetApp, ctx: &egui::Context, card: &mut crate::smartfill::SmartFill, help_windows: &crate::shortcuts::Help) {
    use egui::{Key, KeyboardShortcut, Modifiers};
    let about = starbase_design::about::is_open(ctx);
    // Over an open window (Insert function, Share, About) they do nothing, then or later (card 639): behind it
    // they would change cells, or open something on top of it.
    let (searching, listing) = (help_windows.palette.is_open(), help_windows.shortcuts.open);
    let covered = about || app.dialog.is_some() || crate::input::modal_showing(ctx) || ctx.memory(|m| m.top_modal_layer()).is_some();
    let covered = covered && !searching;
    print_key(app, ctx, about || covered || listing || app.message.is_some());
    // Holding Ctrl+Alt+Y down is one press: it must not show the card and then fill it.
    let held = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Y, pressed: true, repeat: true, .. })));
    let own = [
        // The longest first: egui lets Ctrl+H stand for it too.
        (Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT, Key::H),
        (Modifiers::COMMAND | Modifiers::SHIFT, Key::F),
        (Modifiers::COMMAND | Modifiers::ALT, Key::M),
        (Modifiers::COMMAND | Modifiers::ALT, Key::Y),
    ];
    let own = ctx.input_mut(|i| own.map(|(held, key)| i.consume_shortcut(&KeyboardShortcut::new(held, key))));
    let [history, compact, comment, smart] = own.map(|pressed| pressed && !(covered || searching || listing));
    if about {
        return;
    }
    let (help, search) = ctx.input_mut(|i| {
        (
            i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Slash)),
            i.consume_shortcut(&KeyboardShortcut::new(Modifiers::ALT, Key::Slash)),
        )
    });
    let (help, search) = (help && !covered, search && !covered);
    if listing {
        return;
    }
    if history {
        run_entry(app, ctx, VERSIONS);
    }
    if compact {
        run_entry(app, ctx, "panel:compact");
    }
    if smart && !held && app.editor.is_none() && card.key(app, ctx) {
        run_entry(app, ctx, "panel:smartFill");
    }
    if comment {
        run_entry(app, ctx, "panel:comment");
    }
    if help {
        run_entry(app, ctx, "panel:shortcuts");
    }
    if search {
        run_entry(app, ctx, "panel:searchMenus");
    }
    // The browser turns Ctrl+Shift+V into a paste event like Ctrl+V's; with Shift held it pastes
    // values only. Not while a cell or a text box is being typed in (the text goes there).
    if app.editor.is_some() || ctx.memory(|m| m.focused()).is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some()) {
        return;
    }
    let text = ctx.input_mut(|i| {
        if !(i.modifiers.command && i.modifiers.shift) {
            return None;
        }
        let at = i.events.iter().position(|e| matches!(e, egui::Event::Paste(_)))?;
        match i.events.remove(at) {
            egui::Event::Paste(t) => Some(t),
            _ => None,
        }
    });
    if let Some(text) = text {
        paste_values(app, &text);
    }
}

/// Ctrl+Shift+V, Google's "paste values only": the copied cells' results, without their
/// formulas, formatting or validation; the destination keeps its own formatting and rules. A copy
/// made here, or in another Starbase Sheets tab (its data rides in the clipboard's HTML), pastes
/// its values; anything else pastes as plain text. The engine's `edit.paste` decides which.
pub(crate) fn paste_values(app: &mut SheetApp, text: &str) {
    let html = app.services.paste_html.as_mut().and_then(|read| read());
    let mut params = json!({"text": text, "what": "values"});
    if let Some(html) = html {
        params["html"] = json!(html);
    }
    app.run_or_alert("edit.paste", params);
}

/// Runs one of menuactions' entries: its commands in order, stopping at the first that fails.
fn run_steps(app: &mut SheetApp, id: &str, params: &serde_json::Value) {
    let steps = match crate::menuactions::steps(&app.session, id, params) {
        Ok(steps) => steps,
        Err(e) => {
            app.message = Some(("Starbase Sheets".into(), e));
            return;
        }
    };
    let n = steps.len();
    for (cmd, p) in steps {
        if let Err(e) = app.run(cmd, p) {
            app.message = Some(("Starbase Sheets".into(), e));
            return;
        }
    }
    if id == "panel:trimWhitespace" {
        let msg = match n {
            0 => "No cells needed trimming.".to_string(),
            1 => "1 cell trimmed of whitespace.".to_string(),
            n => format!("{n} cells trimmed of whitespace."),
        };
        app.message = Some(("Trim whitespace".into(), msg));
    }
}

/// One menu entry with where it sits: "Edit › Paste special › Values only".
#[derive(Clone, Debug)]
pub struct Entry {
    pub path: String,
    pub id: &'static str,
    pub keys: &'static str,
    pub params: &'static str,
}

/// Every runnable menu entry, in menu order (Help › Search the menus and the shortcuts list).
pub fn entries() -> Vec<Entry> {
    fn walk(items: &[Item], path: &str, out: &mut Vec<Entry>) {
        for item in items {
            match item {
                Cmd(label, id, keys) => out.push(Entry { path: format!("{path} › {label}"), id, keys, params: "{}" }),
                CmdWith(label, id, keys, params) => out.push(Entry { path: format!("{path} › {label}"), id, keys, params }),
                Sub(label, sub) => walk(sub, &format!("{path} › {label}"), out),
                Sep => {}
            }
        }
    }
    let mut out = Vec::new();
    for (menu, items) in MENUS {
        walk(items, menu, &mut out);
    }
    out
}

/// Runs an entry found by Help › Search the menus: exactly what a click on its row does
/// ([`run_entry_with`], questions and all).
pub fn run_found(app: &mut SheetApp, ctx: &egui::Context, e: &Entry) {
    run_entry_with(app, ctx, e.id, params(e.params));
}

/// Whether a menu entry can run here (greyed out when not): Paste special needs something
/// copied, Move column left can't move column A, and so on. Undo/redo and the clipboard trio are
/// always on (the live server keeps undo; Paste reads the system clipboard).
pub fn entry_enabled(app: &SheetApp, ctx: &egui::Context, id: &str) -> bool {
    match id {
        SHARE => return share_button(ctx).is_some_and(|b| b.enabled) && save_info(ctx, false).kind != Kind::Gone,
        RENAME | "panel:bin" => return can_rename(save_info(ctx, false).kind),
        _ => {}
    }
    if let Some(on) = crate::menuactions::enabled(&app.session, id) {
        return on;
    }
    if crate::merge::is_merge(id) {
        return crate::merge::enabled(app, id);
    }
    if id.starts_with("panel:") || id.starts_with("ui:") || matches!(id, "edit.copy" | "edit.cut" | "edit.paste" | "edit.undo" | "edit.redo") {
        return true;
    }
    gridcraft_engine::find_command(id).is_none_or(|c| (c.enabled)(&app.session).is_ok())
}

/// Every id the menus and toolbar use (`panel:` and `ui:` ones too), for the test hook.
#[cfg(any(target_arch = "wasm32", test))]
pub fn entry_ids() -> Vec<&'static str> {
    fn walk(items: &[Item], out: &mut Vec<&'static str>) {
        for item in items {
            match item {
                Cmd(_, id, _) | CmdWith(_, id, _, _) => out.push(id),
                Sub(_, sub) => walk(sub, out),
                Sep => {}
            }
        }
    }
    let mut out = Vec::new();
    for (_, items) in MENUS {
        walk(items, &mut out);
    }
    for tool in TOOLBAR {
        match tool {
            Btn(_, _, id, _) | Txt(_, _, id, _) | Colour(_, _, id, _, _) => out.push(id),
            Menu(_, _, items) => out.extend(items.iter().map(|(_, id, _)| *id).filter(|id| !id.is_empty())),
            Borders => out.extend(BORDERS.iter().map(|(_, id, _)| *id)),
            Font | FontSize | Zoom | Gap => {}
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Draws a menu's entries; returns its width. `path` is the menu's raw path ("Edit", "Edit › Move"):
/// each row's hover tip is the sentence for `path › label` (card 396), read with the raw label,
/// before `{row}` / `{col}` are filled in. Sub-menu titles get none: hovering one opens it.
pub(crate) fn menu_items(app: &mut SheetApp, ui: &mut Ui, items: &[Item], path: &str) -> f32 {
    menu_items_in(app, ui, items, path, None)
}

/// [`menu_items`] of a sub-menu: `parents` is the box round the menus it opened from. The tips open
/// beside all of them.
fn menu_items_in(app: &mut SheetApp, ui: &mut Ui, items: &[Item], path: &str, parents: Option<egui::Rect>) -> f32 {
    // Menus are pop-ups; anywhere else (the tests' bare rows) the area is the whole page.
    let own = Some(ui.layer_id()).filter(|l| l.order == egui::Order::Foreground).and_then(|l| ui.ctx().memory(|m| m.area_rect(l.id)));
    let menus = own.map(|o| parents.map_or(o, |p| p.union(o)));
    let with_icons = items.iter().any(|i| match i {
        Cmd(l, ..) | CmdWith(l, ..) | Sub(l, _) => row_icon(path, l).is_some(),
        Sep => false,
    });
    // File › Download's rows say what the file holds: they need the wide menu, icons or not.
    let width = menu_style(ui, with_icons || items.iter().any(|i| matches!(i, Cmd(_, _, THIS_SHEET))));
    for item in items {
        match item {
            Cmd(label, id, keys) | CmdWith(label, id, keys, _) => {
                let on = entry_enabled(app, ui.ctx(), id);
                let text = crate::menuactions::label(&app.session, label);
                let r = ui.add_enabled_ui(on, |ui| {
                    // A setting has its tick where another row has its icon.
                    let icon = ticked(ui.ctx(), id).map_or_else(|| row_icon(path, label), |on| on.then_some("check"));
                    let row = starbase_design::ui::menu_row_button(icon_slot(icon, with_icons), &text, *keys, theme::text());
                    ui.add_sized([width, 32.0], row)
                });
                let r = r.inner;
                let r = crate::menu_help::hover(r, &format!("{path} › {label}"), why_grey(ui.ctx(), id), menus);
                house::target(ui.ctx(), &text, r.rect);
                if r.clicked() {
                    let p = match item {
                        CmdWith(.., p) => self::params(p),
                        _ => json!({}),
                    };
                    run_entry_with(app, ui.ctx(), id, p);
                    ui.close();
                }
            }
            Sub(label, sub) => {
                // Google's submenu arrow: `arrow_right` the size of the icons (a picture, so the
                // entry is still named just by its wording), as in Starbase Docs.
                let icon = icon_slot(row_icon(path, label), with_icons);
                let b = starbase_design::ui::menu_sub_button(icon, *label, icons::icon("arrow_right"), theme::text(), width);
                let (r, _) = egui::containers::menu::SubMenuButton::from_button(b).ui(ui, |ui| {
                    let width = menu_items_in(app, ui, sub, &format!("{path} › {label}"), menus);
                    // Data › Filter views also lists the sheet's views.
                    if *label == "Filter views" {
                        filterviews::menu_list(app, ui, width);
                    }
                });
                // Its own name for tests: a row in it, or a toolbar button, may read the same.
                house::target(ui.ctx(), &format!("submenu:{label}"), r.rect);
            }
            Sep => menu_sep_width(ui, width),
        }
    }
    width
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(items: &[Item], out: &mut Vec<&'static str>) {
        for item in items {
            match item {
                // "ui:" and "panel:" entries open a dialog or panel, not a command.
                Cmd(_, id, _) | CmdWith(_, id, _, _) if !id.starts_with("ui:") && !id.starts_with("panel:") => out.push(id),
                Cmd(..) | CmdWith(..) => {}
                Sub(_, sub) => ids(sub, out),
                Sep => {}
            }
        }
    }

    /// Every menu and toolbar entry names a command GridCraft's engine knows.
    #[test]
    fn every_menu_icon_is_embedded() {
        for (label, name) in MENU_ICONS {
            assert!(icons::has(name), "menu icon {name} for {label} isn't in app/icons");
        }
    }

    #[test]
    fn every_entry_names_a_real_command() {
        let mut all = Vec::new();
        for (_, items) in MENUS {
            ids(items, &mut all);
        }
        for tool in TOOLBAR {
            match tool {
                Btn(icon, _, id, _) => {
                    assert!(icons::has(icon), "missing icon {icon}");
                    all.push(id);
                }
                Txt(_, _, id, _) | Colour(_, _, id, _, _) => all.push(id),
                Menu(_, _, items) => {
                    for (label, id, _) in *items {
                        if let Some(icon) = label.strip_prefix("icon:") {
                            let icon = icon.split('|').next().unwrap_or(icon);
                            assert!(icons::has(icon), "missing icon {icon}");
                        }
                        if !id.is_empty() {
                            all.push(id);
                        }
                    }
                }
                Borders => {
                    for icon in ["border_all", "border_color", "line_style"] {
                        assert!(icons::has(icon), "missing icon {icon}");
                    }
                    for (label, id, _) in BORDERS {
                        let icon = label.trim_start_matches("icon:").split('|').next().unwrap_or(label);
                        assert!(icons::has(icon), "missing icon {icon}");
                        all.push(id);
                    }
                }
                Font | FontSize | Zoom | Gap => {}
            }
        }
        let missing: Vec<_> = all.into_iter().filter(|id| !id.starts_with("panel:") && gridcraft_engine::find_command(id).is_none()).collect();
        assert!(missing.is_empty(), "unknown command ids: {missing:?}");
    }

    /// The Sheets menu batch 1 entries are where Sheets has them, and every entry's parameters
    /// are valid JSON.
    #[test]
    fn sheets_menu_entries_are_in_place() {
        let paths: Vec<String> = entries().iter().map(|e| e.path.clone()).collect();
        for want in [
            "Edit › Paste special › Values only",
            "Edit › Paste special › Format only",
            "Edit › Paste special › Formula only",
            "Edit › Paste special › Data validation only",
            "Edit › Paste special › Transposed",
            "Edit › Paste special › Column widths only",
            "Edit › Paste special › All except borders",
            "Edit › Move › Column left",
            "Edit › Move › Column right",
            "View › Freeze › 2 rows",
            "View › Freeze › Up to row {row}",
            "View › Freeze › 2 columns",
            "View › Freeze › Up to column {col}",
            "View › Freeze › No columns",
            "Format › Number › Custom currency",
            "Data › Sort sheet › Sort sheet by column {col} (A to Z)",
            "Data › Sort range › Sort range by column {col} (Z to A)",
            "Data › Randomise range",
            "Data › Data clean-up › Trim whitespace",
            "Data › Data clean-up › Remove duplicates",
            "Help › Search the menus",
            "Help › Keyboard shortcuts",
            "Insert › Comment",
        ] {
            assert!(paths.iter().any(|p| p == want), "missing {want}");
        }
        for e in entries() {
            assert!(serde_json::from_str::<serde_json::Value>(e.params).is_ok(), "{}: bad params {}", e.path, e.params);
        }
        // Every id that menuactions runs is on a menu, and every panel: id a menu uses is one
        // run_entry knows (menuactions, a dialog request, or a file action in files.rs).
        let ids = entry_ids();
        for id in crate::menuactions::IDS {
            assert!(ids.contains(id), "{id} is not on any menu");
        }
        let known = [
            "panel:new",
            "panel:open",
            "panel:copy",
            "panel:bin",
            SHARE,
            RENAME,
            VERSIONS,
            "panel:details",
            "panel:settings",
            "panel:insertBelow",
            "panel:insertRight",
            "panel:chart",
            "panel:imageInCell",
            "panel:imageOverCells",
            "panel:dropdown",
            "panel:note",
            "panel:comment",
            "panel:customdate",
            "panel:customnumber",
            "panel:customcurrency",
            "panel:protect",
            "panel:fullscreen",
            "panel:compact",
            "panel:shortcuts",
            "panel:searchMenus",
            ABOUT,
            "panel:alternatingColours",
            "panel:smartFill",
            "panel:smartFillToggle",
        ];
        for id in ids.iter().filter(|id| id.starts_with("panel:")) {
            assert!(crate::menuactions::handles(id) || filterviews::handles(id) || known.contains(id), "{id}: nothing opens it");
        }
    }

    /// Greyed by context: Paste special needs a copy first; Move column left not from column A.
    #[test]
    fn entries_grey_out_by_context() {
        let mut s = gridcraft_engine::Session::new();
        s.execute("file.new", json!({})).unwrap();
        let on = |s: &gridcraft_engine::Session, id: &str| {
            crate::menuactions::enabled(s, id).unwrap_or_else(|| gridcraft_engine::find_command(id).is_none_or(|c| (c.enabled)(s).is_ok()))
        };
        assert!(!on(&s, "edit.pasteSpecial"), "nothing copied yet");
        assert!(!on(&s, "panel:moveColumnLeft"));
        assert!(!on(&s, "panel:sortSheet"), "an empty sheet");
        s.execute("cell.set", json!({"cell": "B2", "input": "x"})).unwrap();
        s.execute("edit.copy", json!({"range": "B2"})).unwrap();
        s.execute("selection.set", json!({"range": "B2"})).unwrap();
        assert!(on(&s, "edit.pasteSpecial") && on(&s, "panel:moveColumnLeft") && on(&s, "panel:sortSheet"));
        s.execute("edit.pasteSpecial", json!({"what": "values", "at": "D4"})).unwrap();
        assert_eq!(s.active().unwrap().wb.active().unwrap().input_text(gridcraft_engine::core::CellRef::new(3, 3)), "x");
    }

    /// To-do row 21: Ctrl+V pastes the cells whole (formula, bold, drop-down rule); Ctrl+Shift+V
    /// pastes only their results and leaves the destination's formatting and rules alone, for a
    /// copy made here and one from another tab (its cells come in the clipboard's HTML).
    #[test]
    fn ctrl_v_pastes_whole_and_ctrl_shift_v_pastes_values() {
        let new_app = |html: Option<String>| {
            let services = gridcraft_ui_egui::Services { paste_html: Some(Box::new(move || html.clone())), ..Default::default() };
            let mut app = SheetApp::new(gridcraft_engine::Session::new(), services);
            app.session.execute("file.new", json!({})).unwrap();
            app
        };
        let get = |app: &mut SheetApp, c: &str| app.session.execute("cell.get", json!({"cell": c})).unwrap();
        let rules = |app: &SheetApp| app.session.active().unwrap().wb.active().unwrap().validations.len();
        let covered = |app: &SheetApp, row: u32| {
            let at = gridcraft_engine::core::CellRef::new(row, 0);
            app.session.active().unwrap().wb.active().unwrap().validations.iter().any(|dv| dv.ranges.iter().any(|r| r.contains(at)))
        };
        let mut a = new_app(None);
        a.session.execute("cell.set", json!({"cell": "A1", "input": "5"})).unwrap();
        a.session.execute("cell.set", json!({"cell": "B1", "input": "=A1+1"})).unwrap();
        a.session.execute("home.bold", json!({"range": "A1:B1"})).unwrap();
        a.session.execute("data.validation", json!({"range": "A1", "type": "list", "formula1": "\"5,6\""})).unwrap();
        a.session.execute("selection.set", json!({"range": "A1:B1"})).unwrap();
        let copied = a.session.execute("edit.copy", json!({"html": true})).unwrap();
        let (text, html) = (copied["text"].as_str().unwrap().to_string(), copied["html"].as_str().unwrap().to_string());
        // Same tab, Ctrl+V: everything.
        a.session.execute("selection.set", json!({"range": "A3"})).unwrap();
        a.paste_external(text.clone());
        assert_eq!(get(&mut a, "B3")["formula"], json!("=A3+1"));
        assert_eq!(get(&mut a, "A3")["style"]["font"]["bold"], json!(true));
        assert!(covered(&a, 2), "A3 gets the drop-down rule");
        // Same tab, Ctrl+Shift+V: results only.
        a.session.execute("selection.set", json!({"range": "A5"})).unwrap();
        paste_values(&mut a, &text);
        let (a5, b5) = (get(&mut a, "A5"), get(&mut a, "B5"));
        assert_eq!(
            (b5["formula"].clone(), b5["value"].clone(), a5["style"]["font"]["bold"].clone()),
            (serde_json::Value::Null, json!(6.0), json!(false))
        );
        assert!(!covered(&a, 4), "values only brings no rule");
        // Another tab, Ctrl+V: the HTML brings the cells.
        let mut b = new_app(Some(html.clone()));
        b.paste_external(text.clone());
        assert_eq!(get(&mut b, "B1")["formula"], json!("=A1+1"));
        assert_eq!(get(&mut b, "A1")["style"]["font"]["bold"], json!(true));
        assert!(covered(&b, 0));
        // Another tab, Ctrl+Shift+V.
        let mut c = new_app(Some(html));
        paste_values(&mut c, &text);
        let (a1, b1) = (get(&mut c, "A1"), get(&mut c, "B1"));
        assert_eq!(
            (b1["formula"].clone(), b1["value"].clone(), a1["style"]["font"]["bold"].clone()),
            (serde_json::Value::Null, json!(6.0), json!(false))
        );
        assert_eq!(rules(&c), 0);
    }

    #[test]
    fn toolbar_units_are_single_tools_with_their_divider() {
        let units = toolbar_units();
        assert!(units.iter().all(|(t, _)| !matches!(t, Gap)), "a divider is never a unit of its own");
        let tools = TOOLBAR.iter().filter(|t| !matches!(t, Gap)).count();
        assert_eq!(units.len(), tools);
        let gaps = TOOLBAR.iter().filter(|t| matches!(t, Gap)).count();
        assert_eq!(units.iter().filter(|u| u.1).count(), gaps, "every divider rides on the tool before it");
        let mut names: Vec<&str> = units.iter().map(|(t, _)| tool_name(t)).collect();
        let n = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), n, "toolbar names are unique (hook targets more:<name>)");
        for (t, _) in &units {
            assert!(!tool_tip(t).is_empty() && !tool_tip(t).contains('('), "menu label for {}", tool_name(t));
        }
    }

    #[test]
    fn tips_split_into_label_and_keys() {
        for (tip, want) in [
            ("Undo (Ctrl+Z)", ("Undo", "Ctrl+Z")),
            ("Strikethrough (Alt+Shift+5)", ("Strikethrough", "Alt+Shift+5")),
            ("Insert chart", ("Insert chart", "")),
            ("Format as currency", ("Format as currency", "")),
        ] {
            assert_eq!(split_tip(tip), want);
        }
    }

    fn shell_at(width: f32, compact: bool) -> (serde_json::Value, usize, bool) {
        use gridcraft_engine::Session;
        use gridcraft_ui_egui::Services;
        let mut app = SheetApp::new(Session::new(), Services::default());
        let mut shell = Shell { started: true, compact, ..Default::default() };
        let mut h = egui_kittest::Harness::builder()
            .with_size(vec2(width, 600.0))
            // The web fonts (with ▾ and friends) load in the browser; a bare harness has egui's only.
            .allow_missing_glyphs()
            .build_ui(|ui| shell.ui(&mut app, ui));
        h.run();
        let t = house::targets(&h.ctx);
        drop(h);
        (t, shell.toolbar_hidden, shell.menus_folded)
    }

    /// Card 589: Zoom and Font size are drop-downs; inside the "..." menu of a narrow window they open
    /// as a submenu of it, and a pick still applies (a menu opened from a menu used to close both).
    #[test]
    fn zoom_and_font_size_work_inside_the_more_menu() {
        use egui_kittest::kittest::Queryable;
        use gridcraft_engine::Session;
        use gridcraft_ui_egui::Services;
        type H<'a> = egui_kittest::Harness<'a, (SheetApp, Shell)>;
        fn window(width: f32) -> H<'static> {
            let mut app = SheetApp::new(Session::new(), Services::default());
            app.session.execute("file.new", serde_json::json!({})).unwrap();
            let mut h = egui_kittest::Harness::builder()
                .with_size(vec2(width, 600.0))
                .allow_missing_glyphs()
                .build_ui_state(|ui, (app, shell): &mut (SheetApp, Shell)| shell.ui(app, ui), (app, Shell { started: true, ..Default::default() }));
            steps(&mut h);
            h
        }
        fn steps(h: &mut H<'_>) {
            for _ in 0..6 {
                h.step();
            }
        }
        // The menu bar folds its own "More" at these widths, above the toolbar's.
        fn toolbar_more<'a>(h: &'a H<'_>) -> egui_kittest::Node<'a> {
            h.query_all_by_role_and_label(egui::Role::Button, "More").max_by(|a, b| a.rect().top().total_cmp(&b.rect().top())).expect("a More button")
        }
        // Zoom is the first drop-down to fold into "..." (the narrowest window).
        let mut h = window(260.0);
        assert!(h.query_by_label("100%").is_none(), "control: Zoom is not in the bar at this width");
        toolbar_more(&h).click();
        steps(&mut h);
        h.get_by_label("100%").click();
        steps(&mut h);
        h.get_by_label("50%").click();
        steps(&mut h);
        let zoom = h.state().0.session.active().and_then(|d| d.wb.active().map(|s| s.zoom));
        assert_eq!(zoom, Some(50), "Zoom's list opened from the More menu and applied its pick");
        let mut h = window(480.0);
        toolbar_more(&h).click();
        steps(&mut h);
        h.get_by_label("Font sizes").click();
        steps(&mut h);
        h.get_by_label("18").click();
        steps(&mut h);
        let size = (|| {
            let d = h.state().0.session.active()?;
            let sh = d.wb.active()?;
            Some(d.wb.styles.get(sh.style_id(d.selection.active)).font.size)
        })();
        assert_eq!(size, Some(18.0), "Font size's list opened from the More menu and applied its pick");
    }

    /// Card 648: Print's row in the "..." menu, by itself: a page so narrow that Print is in there can't be drawn.
    #[test]
    fn print_in_the_more_menu_asks_whether_the_file_is_open() {
        use egui_kittest::kittest::Queryable;
        use gridcraft_engine::Session;
        use gridcraft_ui_egui::Services;
        crate::arrived::empty();
        let mut app = SheetApp::new(Session::new(), Services::default());
        app.session.execute("file.new", json!({})).unwrap();
        app.session.execute("cell.set", json!({"cell": "A1", "input": "x"})).unwrap();
        let tool = TOOLBAR.iter().find(|t| tool_name(t) == "print").unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(vec2(600.0, 400.0)).allow_missing_glyphs().build_ui_state(
            |ui, (app, shell, absent): &mut (SheetApp, Shell, Option<crate::notopen::Absent>)| {
                let cur = current(app);
                shell.menu_tool(app, ui, tool, &cur);
                if let Some(absent) = absent {
                    absent.ui(ui);
                }
            },
            (app, Shell::default(), Some(crate::notopen::Absent::opening())),
        );
        for open in [false, true] {
            if open {
                h.state_mut().2 = None;
            }
            h.run_steps(3);
            h.get_by_label("Print Ctrl+P").click();
            h.run_steps(3);
            assert_eq!(crate::print::take_asked(&h.ctx), open, "the print screen comes only for a file that is there");
            assert_eq!(crate::arrived::state(&h.state().0)["count"], 1, "said once, while it was not open");
        }
    }

    /// Card 177 B4: a spreadsheet inside a folder that is being moved shows the band under the
    /// toolbar and refuses changes; when the move ends the band is gone and editing is back.
    #[test]
    fn a_sheet_in_a_moving_folder_shows_the_band_and_cannot_be_changed() {
        use egui_kittest::kittest::Queryable;
        use gridcraft_engine::Session;
        use gridcraft_ui_egui::Services;
        const BAND: &str = "This file is being moved. Changes are paused until the move ends.";
        let mut app = SheetApp::new(Session::new(), Services::default());
        app.session.execute("file.new", serde_json::json!({})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 600.0)).allow_missing_glyphs().build_ui_state(
            |ui, (app, shell, watch): &mut (SheetApp, Shell, crate::moving::Watch)| {
                shell.ui(app, ui);
                crate::moving::band(ui.ctx(), watch.on());
                // What Live does each frame.
                app.session.read_only = crate::moving::read_only(true, watch.on());
            },
            (app, Shell { started: true, ..Default::default() }, crate::moving::Watch::default()),
        );
        let set = |h: &mut egui_kittest::Harness<'_, (SheetApp, Shell, crate::moving::Watch)>| {
            h.state_mut().0.session.execute("range.setValues", serde_json::json!({"range": "A1", "values": [["x"]]})).is_ok()
        };
        h.run();
        assert!(h.query_by_label(BAND).is_none(), "no band normally");
        assert!(set(&mut h), "editing works normally");
        h.state_mut().2.set(true);
        h.run_steps(3);
        assert!(h.query_by_label(BAND).is_some(), "the band shows");
        assert!(!set(&mut h), "a change is refused while the folder is moving");
        h.state_mut().2.set(false);
        h.run_steps(3);
        assert!(h.query_by_label(BAND).is_none(), "the band goes");
        assert!(set(&mut h), "editing is back");
    }

    /// A slow sheet showed "Saving…" for its whole 6 s open, though opening writes nothing: the
    /// header says "Opening…" while a file is read (files.rs passes `opening` and, as the tab is
    /// busy, `unsaved`), and never "Saving".
    #[test]
    fn opening_a_file_never_says_saving() {
        use egui_kittest::kittest::Queryable;
        use gridcraft_engine::Session;
        use gridcraft_ui_egui::Services;
        let app = SheetApp::new(Session::new(), Services::default());
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 600.0)).allow_missing_glyphs().build_ui_state(
            |ui, (app, shell): &mut (SheetApp, Shell)| {
                // What files.rs sets each frame while the file is on its way and being read.
                set_save_status(ui.ctx(), file_status(true, None, true, false));
                shell.ui(app, ui);
            },
            (app, Shell { started: true, ..Default::default() }),
        );
        h.run_steps(3);
        assert!(h.query_by_label_contains("Saving").is_none(), "nothing is being saved while the file opens");
        assert!(h.query_by_label_contains("Opening").is_some(), "the header says the file is opening");
    }

    /// Once the open is answered (files.rs clears its status on Opened and Failed), "Opening…"
    /// goes: an error, a save on its way or "Saved" shows again, never a stuck "Opening…".
    #[test]
    fn after_opening_the_status_is_never_opening() {
        let state = |s: Option<SaveStatus>| s.map(|s| s.state);
        assert_eq!(state(file_status(false, Some("File not found"), true, false)), Some(SaveState::Problem), "a failed open");
        assert_eq!(state(file_status(true, Some("File not found"), true, false)), Some(SaveState::Problem), "an error outranks opening");
        assert_eq!(state(file_status(false, None, true, true)), Some(SaveState::Saving), "an edit after opening");
        assert_eq!(state(file_status(false, None, false, true)), Some(SaveState::Saved), "opened and linked");
        assert_eq!(state(file_status(false, None, false, false)), None);
    }

    /// Card "One shared app header": the real Sheets frame puts every shared header piece exactly
    /// where the shared header (starbase_design::header::reference) does, at 1280 and 640 px.
    #[test]
    fn every_app_gets_the_same_header() {
        use gridcraft_engine::Session;
        use gridcraft_ui_egui::Services;
        for w in [1280.0, 640.0] {
            let mut app = SheetApp::new(Session::new(), Services::default());
            let mut shell = Shell { started: true, ..Default::default() };
            let mut h = egui_kittest::Harness::builder().with_size(vec2(w, 600.0)).allow_missing_glyphs().build_ui(|ui| {
                starbase_design::header::note_root(ui);
                shell.ui(&mut app, ui)
            });
            h.run();
            let bad = starbase_design::header::check_app(&h.ctx, w);
            assert!(bad.is_empty(), "Sheets {w}: {bad:?}");
        }
    }

    /// Card 52 (A5): a two-line header (name + save chip over the menus) above the toolbar;
    /// nothing in "..." on a wide screen.
    #[test]
    fn menus_sit_under_the_name_above_the_toolbar() {
        let (t, hidden, folded) = shell_at(2000.0, false);
        let y = |k: &str| t[k][1].as_f64().unwrap_or_else(|| panic!("{k} in {t}"));
        assert!(y("menu:View") > y("header:name") + 15.0, "menus under the name: {t}");
        assert!(y("chrome:toolbar") > y("menu:View") + 15.0, "toolbar below: {t}");
        assert!(y("bar:save") < y("menu:View"), "save chip on the name line: {t}");
        assert_eq!(hidden, 0, "all tools fit at 2000 px");
        assert!(!folded);
        assert!(t.get("toolbar:more").is_none_or(|v| v.is_null()));
        assert!(t.get("menu:More").is_none_or(|v| v.is_null()), "all 8 menus fit: {t}");
    }

    /// Card 52 (A5): at every width the chip, the search box and the menus stay on screen, the
    /// right block is never covered, and menus that don't fit go into "More" (never one "Menu").
    #[test]
    fn header_holds_at_every_width() {
        for w in [1280.0, 960.0, 640.0, 500.0] {
            let (t, _, folded) = shell_at(w, false);
            let x = |k: &str| t[k][0].as_f64().unwrap_or_else(|| panic!("{w}: {k} in {t}"));
            assert!(!folded && t.get("menu:Menu").is_none_or(|v| v.is_null()), "{w}: {t}");
            for k in ["bar:save", "bar:search", "menu:File"] {
                assert!(x(k) > 0.0 && x(k) < w as f64, "{w}: {k} off screen {t}");
            }
            // The left block (chip) ends before the right block (search) starts.
            assert!(x("bar:save") < x("bar:search"), "{w}: {t}");
            if w < 600.0 {
                assert!(t.get("menu:More").is_some_and(|v| !v.is_null()), "{w}: More {t}");
            }
        }
    }

    /// Card 52: compact mode hides the title row; the toolbar (and its arrow) stays.
    #[test]
    fn compact_mode_hides_only_the_title_row() {
        let (t, _, _) = shell_at(1280.0, true);
        assert!(t.get("chrome:title-menus").is_none_or(|v| v.is_null()), "{t}");
        assert!(t.get("toolbar:compact").is_some() && t.get("chrome:toolbar").is_some(), "{t}");
    }
}

#[cfg(test)]
mod share_rule_tests {
    use starbase_design::header::{ShareProbe, probe_share};
    use starbase_design::share_rule::{button, role_from};

    /// Card 159 E: (role, owner, shareable file) -> Share enabled, pinned on main. Sheets' save state
    /// is View only for viewers AND commenters, so both pass `viewer = true`.
    #[test]
    fn greying_table_by_role() {
        for (role, owner, viewer, shareable, enabled) in [
            ("viewer", false, true, true, false),
            ("commenter", false, true, true, false),
            ("editor", false, false, true, true),
            ("editor", true, false, true, true),
            ("owner", true, false, true, true),
            ("editor", false, false, false, false),
            ("owner", true, false, false, false),
        ] {
            assert_eq!(button(role_from(viewer, false), shareable).enabled, enabled, "Sheets {role} owner={owner} shareable={shareable}");
        }
    }

    /// Sheets' header: a viewer or commenter sees Share greyed and the note on click; an editor opens it.
    #[test]
    fn viewer_greyed_with_note_editor_enabled() {
        assert_eq!(probe_share(Some(button(role_from(true, false), true))), ShareProbe { shown: true, opened: false, note: true });
        assert_eq!(probe_share(Some(button(role_from(false, false), true))), ShareProbe { shown: true, opened: true, note: false });
    }
}
