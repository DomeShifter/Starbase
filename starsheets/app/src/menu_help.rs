//! Card 396: one plain sentence for what each menu item does, kept next to the menus. Search the menus
//! (Alt+/) and the hover tip on a menu row read it today; a Help page reads it in a later slice.
//!
//! The key is the RAW menu path exactly as `shell::entries()` joins it, with " › " between the
//! parts and placeholders such as `{row}` as written in the menu table (before
//! `menuactions::label` swaps them for the real row or column). A sentence is one plain line that
//! says what happens and promises no more.
//!
//! Work goes in slices: `PENDING` lists the paths that still have no sentence. The tests make the
//! list shrink only: a path is in the table or in `PENDING`, never both, and a new menu item with
//! no sentence and no `PENDING` line fails the coverage test.

/// Path -> sentence.
const SENTENCES: &[(&str, &str)] = &[
    ("Edit › Redo", "Brings back the last change you undid."),
    ("Edit › Paste special › Values only", "Pastes only the values you copied, without formulas or formatting."),
    ("Edit › Paste special › Format only", "Pastes only the formatting you copied, not what is in the cells."),
    ("Edit › Find and replace", "Looks for words or numbers and can swap them for something else."),
    ("View › Freeze › Up to row {row}", "Keeps every row down to and including the one you are on in view while you scroll."),
    ("Insert › Pivot table", "Sums up the data on a new sheet, with totals for each group you pick."),
    ("Insert › Function › SUM", "Totals the numbers above or left of this cell; with none there, opens =SUM() to type in."),
    ("Data › Create a filter", "Adds drop-downs to the top row of the data to hide rows; if a filter is on, removes it."),
    ("Data › Refresh pivot tables", "Brings every pivot table up to date with the data it sums up."),
    ("Data › Data clean-up › Remove duplicates", "Deletes rows that repeat an earlier row in every column of the selected data."),
    ("Tools › Calculation controls › Calculate now", "Works out every formula again now, so the totals are up to date."),
    ("Help › Search the menus", "Finds a menu item by its name or by what it does."),
    ("File › New spreadsheet", "Opens the New box to make a spreadsheet in this file's folder."),
    ("File › Open", "Shows your files so you can open another spreadsheet."),
    ("File › Import", "Brings in a spreadsheet file from your computer, such as an Excel or CSV file."),
    ("File › Make a copy", "Saves a copy of this spreadsheet as \"Copy of ...\" and opens it."),
    ("File › Download › Microsoft Excel (.xlsx)", "Downloads this spreadsheet to your computer as an Excel file."),
    ("File › Download › PDF (.pdf)", "Downloads only the open sheet to your computer, as a PDF file."),
    ("File › Download › Web page (.html)", "Downloads only the open sheet to your computer, as a web page."),
    ("File › Download › Comma-separated values (.csv)", "Downloads only the open sheet to your computer, as a plain-text CSV file."),
    ("File › Move to bin", "Moves this spreadsheet to the Bin and takes you back to your files."),
    ("File › Version history", "Lists earlier saved versions of this spreadsheet so you can look at one."),
    ("File › Details", "Shows when it was last saved and how many sheets, formulas and charts it holds."),
    ("File › Settings", "Sets the region (how dates are read), the default formats and number style."),
    ("File › Print", "Opens the print window with the sheet laid out as pages."),
    ("Edit › Undo", "Takes back your last change."),
    ("Edit › Cut", "Takes the selected cells to the clipboard, to paste somewhere else."),
    ("Edit › Copy", "Copies the selected cells to the clipboard, to paste somewhere else."),
    ("Edit › Paste", "Puts what you last copied or cut into the selected cell."),
    ("Edit › Paste special › Formula only", "Pastes the formulas and typed values you copied, without their formatting."),
    ("Edit › Paste special › Data validation only", "Pastes only the rules, such as drop-down lists, of the cells you copied."),
    ("Edit › Paste special › Transposed", "Pastes what you copied with its rows and columns swapped."),
    ("Edit › Paste special › Column widths only", "Pastes only the column widths of what you copied."),
    ("Edit › Paste special › All except borders", "Pastes everything you copied except the cell borders."),
    ("Edit › Move › Row up", "Swaps the selected rows with the row above; the selection moves with them."),
    ("Edit › Move › Row down", "Swaps the selected rows with the row below; the selection moves with them."),
    ("Edit › Move › Column left", "Swaps the selected columns with the column to the left; the selection follows."),
    ("Edit › Move › Column right", "Swaps the selected columns with the column to the right; the selection follows."),
    ("Edit › Delete › Values", "Clears what is typed in the selected cells."),
    ("Edit › Delete › Row", "Deletes the selected rows; the rows below move up."),
    ("Edit › Delete › Column", "Deletes the selected columns; the columns to the right move left."),
    ("Edit › Delete › Cells and shift", "Deletes the selected cells; the cells below them move up to fill the gap."),
    ("View › Show › Gridlines", "Shows or hides the lines between cells on this sheet."),
    ("View › Show › Formula bar", "Shows or hides the bar where you see and edit a cell's contents."),
    ("View › Show › Formulas", "Shows each cell's formula instead of its result on this sheet; use again to go back."),
    ("View › Freeze › No rows", "Unfreezes the top rows so they scroll with the rest."),
    ("View › Freeze › 1 row", "Keeps the top row in view while you scroll."),
    ("View › Freeze › 2 rows", "Keeps the top two rows in view while you scroll."),
    ("View › Freeze › No columns", "Unfreezes the left columns so they scroll with the rest."),
    ("View › Freeze › 1 column", "Keeps the first column in view while you scroll."),
    ("View › Freeze › 2 columns", "Keeps the first two columns in view while you scroll."),
    ("View › Freeze › Up to column {col}", "Keeps every column up to and including the one you are on in view while you scroll."),
    ("View › Group › Group", "Groups the selected rows (or columns) so they can be folded away together."),
    ("View › Group › Ungroup", "Takes the selected rows (or columns) out of their group."),
    ("View › Protected ranges", "Opens the panel for locking sheets and ranges so they can't be changed."),
    ("View › Hidden sheets › Show all hidden sheets", "Brings back every sheet you hid from the tabs at the bottom."),
    ("View › Zoom › 50%", "Shows this sheet at half its normal size."),
    ("View › Zoom › 75%", "Shows this sheet at 75% of its normal size."),
    ("View › Zoom › 90%", "Shows this sheet at 90% of its normal size."),
    ("View › Zoom › 100%", "Shows this sheet at its normal size."),
    ("View › Zoom › 125%", "Shows this sheet at 125% of its normal size."),
    ("View › Zoom › 150%", "Shows this sheet at 150% of its normal size."),
    ("View › Zoom › 200%", "Shows this sheet at twice its normal size."),
    ("View › Show the menus", "Hides or shows the top rows (file name, menus and Share), for more room for the cells."),
    ("View › Full screen", "Fills the whole screen with this page; choose it again to go back."),
];

/// Menu paths that have no sentence yet (shrinks as the sentence slices land).
#[cfg_attr(not(test), allow(dead_code))]
pub const PENDING: &[&str] = &[
    "Insert › Cells › Insert cells",
    "Insert › Rows › Insert row above",
    "Insert › Rows › Insert row below",
    "Insert › Columns › Insert column left",
    "Insert › Columns › Insert column right",
    "Insert › Sheet",
    "Insert › Chart",
    "Insert › Sparkline",
    "Insert › Image › Insert image in cell",
    "Insert › Image › Insert image over cells",
    "Insert › Function › AVERAGE",
    "Insert › Function › COUNT",
    "Insert › Function › MAX",
    "Insert › Function › MIN",
    "Insert › Function › All functions…",
    "Insert › Link",
    "Insert › Tick box",
    "Insert › Drop-down",
    "Insert › Comment",
    "Insert › Note",
    "Format › Number › Automatic",
    "Format › Number › Plain text",
    "Format › Number › Number",
    "Format › Number › Percent",
    "Format › Number › Scientific",
    "Format › Number › Accounting",
    "Format › Number › Financial",
    "Format › Number › Currency",
    "Format › Number › Currency rounded",
    "Format › Number › Date",
    "Format › Number › Time",
    "Format › Number › Date time",
    "Format › Number › Duration",
    "Format › Number › Custom currency",
    "Format › Number › Custom date and time",
    "Format › Number › Custom number format",
    "Format › Text › Bold",
    "Format › Text › Italic",
    "Format › Text › Underline",
    "Format › Text › Strikethrough",
    "Format › Alignment › Left",
    "Format › Alignment › Centre",
    "Format › Alignment › Right",
    "Format › Alignment › Top",
    "Format › Alignment › Middle",
    "Format › Alignment › Bottom",
    "Format › Wrapping › Overflow",
    "Format › Wrapping › Wrap",
    "Format › Wrapping › Clip",
    "Format › Rotation › None",
    "Format › Rotation › Tilt up",
    "Format › Rotation › Tilt down",
    "Format › Rotation › Stack vertically",
    "Format › Rotation › Rotate up",
    "Format › Rotation › Rotate down",
    "Format › Font size › 6",
    "Format › Font size › 8",
    "Format › Font size › 9",
    "Format › Font size › 10",
    "Format › Font size › 11",
    "Format › Font size › 12",
    "Format › Font size › 14",
    "Format › Font size › 18",
    "Format › Font size › 24",
    "Format › Font size › 36",
    "Format › Merge cells › Merge all",
    "Format › Merge cells › Merge vertically",
    "Format › Merge cells › Merge horizontally",
    "Format › Merge cells › Unmerge",
    "Format › Convert to table",
    "Format › Conditional formatting",
    "Format › Alternating colours",
    "Format › Clear formatting",
    "Data › Sort sheet › Sort sheet by column {col} (A to Z)",
    "Data › Sort sheet › Sort sheet by column {col} (Z to A)",
    "Data › Sort range › Sort range by column {col} (A to Z)",
    "Data › Sort range › Sort range by column {col} (Z to A)",
    "Data › Sort range › Advanced range sorting options",
    "Data › Filter views › Create new filter view",
    "Data › Filter views › Save as filter view",
    "Data › Add a slicer",
    "Data › Protect sheets and ranges",
    "Data › Named ranges",
    "Data › Randomise range",
    "Data › Data validation",
    "Data › Data clean-up › Trim whitespace",
    "Data › Split text to columns",
    "Tools › Spelling › Spell check",
    "Tools › Suggestion controls › Smart Fill",
    "Tools › Suggestion controls › Turn off Smart Fill suggestions",
    "Tools › Accessibility",
    "Help › Function list",
    "Help › Keyboard shortcuts",
];

/// The sentence for a menu path (raw, with " › "), or None.
pub fn describe(path: &str) -> Option<&'static str> {
    SENTENCES.iter().find(|(k, _)| *k == path).map(|(_, v)| *v)
}

/// The gap between the menu's edge and the tip, and how far the tip's top is below its row's top.
const GAP: f32 = 6.0;
const DOWN: f32 = 4.0;
/// The widest tip (a longer sentence wraps), and the narrowest worth showing.
const WIDEST: f32 = 270.0;
const NARROWEST: f32 = 120.0;

/// Which side of `menus` a tip that would like to be `wanted` wide opens on, and its width there:
/// right if it fits, else left if it fits, else the roomier side, wrapped. None: no room beside the
/// menus at all (a phone-wide window), where a tip could only cover rows.
fn beside(menus: egui::Rect, screen: egui::Rect, wanted: f32) -> Option<(egui::RectAlign, f32)> {
    let right = (egui::RectAlign::RIGHT_START, screen.right() - menus.right() - GAP);
    let left = (egui::RectAlign::LEFT_START, menus.left() - screen.left() - GAP);
    let (side, room) = if right.1 >= wanted || (left.1 < wanted && right.1 >= left.1) { right } else { left };
    (room >= wanted.min(NARROWEST)).then_some((side, room.min(wanted)))
}

/// Shows the sentence for `path` as the hover tip of menu row `r`, greyed or not, beside the open
/// menus and level with the row, so it never covers a row. `menus` is the box round the row's menu
/// and the menus it opened from (None: the rows are drawn outside a menu). No sentence: no tip.
pub fn hover(r: egui::Response, path: &str, menus: Option<egui::Rect>) -> egui::Response {
    let Some(sentence) = describe(path) else { return r };
    if !egui::Tooltip::should_show_tooltip(&r, false) {
        return r;
    }
    let style = r.ctx.global_style();
    // What the tip's box adds to its text: egui's frame, and the side padding `style_tooltips` paints.
    let frame = egui::Frame::popup(&style).total_margin().sum().x;
    let pad = 2.0 * crate::house::TIP_SIDE;
    let font = egui::TextStyle::Body.resolve(&style);
    let text = r.ctx.layer_painter(r.layer_id).layout_no_wrap(sentence.to_string(), font, egui::Color32::WHITE).size().x.ceil() + 1.0;
    let menus = menus.map_or(r.rect, |m| m.union(r.rect));
    let Some((side, width)) = beside(menus, r.ctx.content_rect(), (text + frame + pad).min(WIDEST)) else { return r };
    let row = egui::Rect::from_x_y_ranges(menus.x_range(), r.rect.top() + DOWN..=r.rect.bottom());
    let mut tip = egui::Tooltip::for_widget(&r).gap(GAP + crate::house::TIP_SIDE).width(width - pad);
    tip.popup = tip.popup.anchor(row).align(side).align_alternatives(&[]);
    tip.show(|ui| {
        ui.set_max_width(width - pad - frame);
        ui.label(sentence);
    });
    r
}

/// Every (path, sentence) pair, for the tests.
#[cfg(test)]
pub fn all() -> &'static [(&'static str, &'static str)] {
    SENTENCES
}
