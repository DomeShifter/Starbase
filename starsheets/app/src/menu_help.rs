//! Card 396: one plain sentence for what each menu item does, kept next to the menus. Search the menus
//! (Alt+/) and the hover tip on a menu row read it today; a Help page reads it in a later slice.
//!
//! The key is the RAW menu path exactly as `shell::entries()` joins it, with " › " between the
//! parts and placeholders such as `{row}` as written in the menu table (before
//! `menuactions::label` swaps them for the real row or column). A sentence is one plain line that
//! says what happens and promises no more.
//!
//! Every row has a sentence, but for the ones in `PENDING`. The tests make that list shrink only: a
//! path is in the table or in `PENDING`, never both, and a new menu item with neither fails the
//! coverage test. `menu_claims_tests` runs the rows whose sentence is easy to get wrong.

use starbase_design::menus;

/// Path -> sentence.
const SENTENCES: &[(&str, &str)] = &[
    ("Edit › Redo", "Brings back the last change you undid."),
    ("Edit › Paste special › Values only", "Pastes only the values you copied, without formulas or formatting."),
    ("Edit › Paste special › Format only", "Pastes only the formatting you copied, not what is in the cells."),
    ("Edit › Find and replace", "Opens the bar that looks for words or numbers and can swap them for something else."),
    ("View › Freeze › Up to row {row}", "Keeps every row down to and including the one you are on in view while you scroll."),
    ("Insert › Pivot table", "Sums up the data on a new sheet, with totals for each group you pick."),
    ("Insert › Function › SUM", "Totals the numbers in each selected column or row, or above or left up to a gap."),
    ("Data › Create a filter", "Adds drop-downs to the top row of the data to hide rows; if a filter is on, removes it."),
    ("Data › Refresh pivot tables", "Brings every pivot table up to date with the data it sums up."),
    ("Data › Data clean-up › Remove duplicates", "Deletes repeated rows in the selected cells; in a table or with one cell, the whole block."),
    ("Tools › Calculation controls › Calculate now", "Works out every formula again now, so the totals are up to date."),
    ("Help › Search the menus", menus::SEARCH.tip),
    ("File › New spreadsheet", "Opens the New box to make a spreadsheet in this file's folder."),
    ("File › Open", "Shows your files so you can open another spreadsheet."),
    ("File › Import", "Brings in a spreadsheet file from your computer, such as an Excel or CSV file."),
    ("File › Make a copy", "Saves a copy of this spreadsheet as \"Copy of ...\" and opens it."),
    ("File › Download › Microsoft Excel (.xlsx)", "Downloads all sheets as one Excel file; hidden rows and columns come too, still hidden."),
    ("File › Download › PDF document (.pdf)", "Downloads only the open sheet, as a PDF file; hidden rows and columns are left out."),
    ("File › Download › Web page (.html)", "Downloads only the open sheet, as a web page; hidden rows and columns are left out."),
    ("File › Download › Comma-separated values (.csv)", "Downloads only the open sheet, as a plain-text CSV file, with its hidden rows and columns."),
    ("File › Share", "Lets other people see or change this spreadsheet, and shows who can."),
    ("File › Rename", "Gives this spreadsheet another name: type it at the top."),
    ("File › Move to bin", "Moves this spreadsheet to the Bin and shows your files."),
    ("File › Version history", "Lists earlier saved versions of this spreadsheet so you can look at one."),
    ("File › Details", "Shows when it was last saved and how many sheets, formulas and charts it holds."),
    ("File › Settings", "Sets the region (how dates are read), the default formats and number style."),
    ("File › Print", "Shows the pages first, so you can choose what prints and how."),
    ("Edit › Undo", "Takes back your last change."),
    ("Edit › Cut", "Takes the selected cells to the clipboard, to paste somewhere else."),
    ("Edit › Copy", "Copies the selected cells to the clipboard, to paste somewhere else."),
    ("Edit › Paste", "Puts what you last copied or cut into the selected cell."),
    ("Edit › Select all", "Selects the filled cells around this one; choose it again for the whole sheet."),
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
    ("Insert › Cells › Insert cells", "Adds empty cells where you have selected; the cells there and below move down."),
    ("Insert › Rows › Insert row above", "Adds empty rows above the selection, as many as you have selected."),
    ("Insert › Rows › Insert row below", "Adds empty rows below the selection, as many as you have selected."),
    ("Insert › Columns › Insert column left", "Adds empty columns left of the selection, as many as you have selected."),
    ("Insert › Columns › Insert column right", "Adds empty columns right of the selection, as many as you have selected."),
    ("Insert › Sheet", "Adds an empty sheet after this one and opens it."),
    ("Insert › Chart", "Makes a chart from the selected cells, or the block you are in, and opens a panel for it."),
    ("Insert › Sparkline", "Draws a tiny chart of each selected row in the cell to its right, replacing what is there."),
    ("Insert › Image › Insert image in cell", "Puts a picture from your computer inside this cell, in place of what is there."),
    ("Insert › Image › Insert image over cells", "Puts a picture from your computer on top of the cells, where you can move it."),
    ("Insert › Function › AVERAGE", "Averages the numbers in each selected column or row, or above or left up to a gap."),
    ("Insert › Function › COUNT", "Counts the numbers in each selected column or row, or above or left up to a gap."),
    ("Insert › Function › MAX", "Finds the largest number in each selected column or row, or above or left up to a gap."),
    ("Insert › Function › MIN", "Finds the smallest number in each selected column or row, or above or left up to a gap."),
    ("Insert › Function › All functions…", "Opens a box to search the functions, read what each one does and start a formula."),
    ("Insert › Link", "Opens a box to link this cell to a web page, an e-mail address or another cell."),
    ("Insert › Tick box", "Puts tick boxes in the selected cells; an empty one starts unticked, words stay as words."),
    ("Insert › Drop-down", "Opens a panel to give the selected cells a list of choices to pick from."),
    ("Insert › Comment", "Starts a comment on this cell that others can answer, or a reply if it has one."),
    ("Insert › Note", "Adds a note that shows when you point at this cell; if it has one, lets you change it."),
    ("Format › Number › Automatic", "Takes the number style off: numbers show plainly, and a date shows as a number."),
    ("Format › Number › Plain text", "Keeps what you type next in these cells as you typed it, so 007 stays 007."),
    ("Format › Number › Number", "Shows numbers with a comma for thousands and two decimals, such as 1,000.12."),
    ("Format › Number › Percent", "Shows numbers as a percentage with two decimals, so 0.5 shows as 50.00%."),
    ("Format › Number › Scientific", "Shows numbers in short scientific form, so 1000 shows as 1.00E+03."),
    ("Format › Number › Accounting", "Puts the money sign at the left edge of the cell and negative amounts in brackets."),
    ("Format › Number › Financial", "Shows numbers with two decimals, and negative ones in brackets, such as (1,000.12)."),
    ("Format › Number › Currency", "Shows numbers as pounds and pence, such as £1,000.12."),
    ("Format › Number › Currency rounded", "Shows numbers as whole pounds, such as £1,000; the pence are still kept."),
    ("Format › Number › Date", "Shows dates in the style chosen in File, Settings, such as 26/09/2008."),
    ("Format › Number › Time", "Shows only the time of a date and time, in the style chosen in File, Settings."),
    ("Format › Number › Date time", "Shows the date and the time together, in the style chosen in File, Settings."),
    ("Format › Number › Duration", "Shows a length of time as hours, minutes and seconds; hours can go past 24."),
    ("Format › Number › Custom currency", "Opens a box to choose a currency and how its amounts are written."),
    ("Format › Number › Custom date and time", "Opens a box to build your own way of writing dates and times."),
    ("Format › Number › Custom number format", "Opens a box to type your own number style, or pick one from a list of examples."),
    ("Format › Text › Bold", "Makes the selected cells bold, or takes bold off if this cell has it."),
    ("Format › Text › Italic", "Makes the selected cells italic (slanted), or takes it off if this cell has it."),
    ("Format › Text › Underline", "Underlines the selected cells, or takes the line off if this cell has it."),
    ("Format › Text › Strikethrough", "Draws a line through the selected cells' text, or takes it off if this cell has it."),
    ("Format › Alignment › Left", "Lines up the selected cells' contents on the left."),
    ("Format › Alignment › Centre", "Puts the selected cells' contents in the middle, between left and right."),
    ("Format › Alignment › Right", "Lines up the selected cells' contents on the right."),
    ("Format › Alignment › Top", "Puts the selected cells' contents at the top of the cell."),
    ("Format › Alignment › Middle", "Puts the selected cells' contents halfway between top and bottom."),
    ("Format › Alignment › Bottom", "Puts the selected cells' contents at the bottom of the cell."),
    ("Format › Wrapping › Overflow", "Lets long text run on over the next cells while those are empty."),
    ("Format › Wrapping › Wrap", "Breaks long text into lines that fit the width of the cell."),
    ("Format › Wrapping › Clip", "Cuts long text off at the edge of the cell; the full text is still kept."),
    ("Format › Rotation › None", "Sets the text in the selected cells straight again."),
    ("Format › Rotation › Tilt up", "Slants the text in the selected cells upwards, at 45 degrees."),
    ("Format › Rotation › Tilt down", "Slants the text in the selected cells downwards, at 45 degrees."),
    ("Format › Rotation › Stack vertically", "Stacks the letters in the selected cells one under the other."),
    ("Format › Rotation › Rotate up", "Turns the text in the selected cells on its side, reading upwards."),
    ("Format › Rotation › Rotate down", "Turns the text in the selected cells on its side, reading downwards."),
    ("Format › Font size › 6", "Sets the text in the selected cells to size 6."),
    ("Format › Font size › 8", "Sets the text in the selected cells to size 8."),
    ("Format › Font size › 9", "Sets the text in the selected cells to size 9."),
    ("Format › Font size › 10", "Sets the text in the selected cells to size 10."),
    ("Format › Font size › 11", "Sets the text in the selected cells to size 11."),
    ("Format › Font size › 12", "Sets the text in the selected cells to size 12."),
    ("Format › Font size › 14", "Sets the text in the selected cells to size 14."),
    ("Format › Font size › 18", "Sets the text in the selected cells to size 18."),
    ("Format › Font size › 24", "Sets the text in the selected cells to size 24."),
    ("Format › Font size › 36", "Sets the text in the selected cells to size 36."),
    ("Format › Merge cells › Merge all", "Joins selected cells into one and keeps the first value; asks before losing others."),
    ("Format › Merge cells › Merge vertically", "Joins selected cells in each column and keeps the first value; asks before losing others."),
    ("Format › Merge cells › Merge horizontally", "Joins selected cells in each row and keeps the first value; asks before losing others."),
    ("Format › Merge cells › Unmerge", "Splits merged cells apart again; what they hold stays in the top-left cell."),
    ("Format › Convert to table", "Makes the data a table: a header row, filter buttons and striped rows."),
    ("Format › Conditional formatting", "Opens a panel for rules that colour cells by what they hold."),
    ("Format › Alternating colours", "Stripes the rows in two colours and opens a panel to change or remove them."),
    ("Format › Clear formatting", "Resets fonts, colours, borders and number styles; what the cells hold stays."),
    (
        "Data › Sort sheet › Sort sheet by column {col} (A to Z)",
        "Sorts whole rows by this column, smallest or A first; frozen rows at the top stay put.",
    ),
    (
        "Data › Sort sheet › Sort sheet by column {col} (Z to A)",
        "Sorts whole rows by this column, largest or Z first; frozen rows at the top stay put.",
    ),
    (
        "Data › Sort range › Sort range by column {col} (A to Z)",
        "Sorts selected cells, smallest or A first; in a table or with one cell, the whole block.",
    ),
    (
        "Data › Sort range › Sort range by column {col} (Z to A)",
        "Sorts selected cells, largest or Z first; in a table or with one cell, the whole block.",
    ),
    ("Data › Sort range › Advanced range sorting options", "Opens a box to sort by more than one column, and to say if there is a heading row."),
    ("Data › Filter views › Create new filter view", "Makes a named filter you can open or close without hiding rows for other people."),
    ("Data › Filter views › Save as filter view", "Saves the filter on this sheet as a named one that you can open again later."),
    ("Data › Add a slicer", "Adds buttons that filter the table you are in by this column; it needs a table."),
    ("Data › Protect sheets and ranges", "Opens a panel to lock sheets or cells, or to show a warning before they are changed."),
    ("Data › Named ranges", "Opens a panel to give a group of cells a name that you can use in formulas."),
    ("Data › Randomise range", "Shuffles the rows of the selected cells; the formatting stays where it is."),
    ("Data › Data validation", "Opens a panel for rules on what may be typed in cells, such as a list or a date."),
    ("Data › Data clean-up › Trim whitespace", "Takes extra spaces out of the text in the selected cells; formulas are left alone."),
    ("Data › Split text to columns", "Splits the first selected column at each tab; keeps formulas, asks before replacing cells."),
    ("Tools › Suggestion controls › Smart Fill", "Fills the empty cells in this column by following the pattern of the ones you filled."),
    ("Tools › Suggestion controls › Turn off Smart Fill suggestions", "Turns the grey suggestions for filling a column off, or back on."),
    ("Help › Function list", "Opens a box to search the functions, read what each one does and start a formula."),
    ("Help › Keyboard shortcuts", menus::SHORTCUTS.tip),
    ("Help › About Starbase", menus::ABOUT.tip),
];

/// Menu rows with no sentence, because they do nothing useful in the browser and a true sentence
/// would have to say so: Spell check only answers that there is no dictionary, and Accessibility
/// makes its list but never shows it. Give each one a sentence when it works.
#[cfg_attr(not(test), allow(dead_code))]
pub const PENDING: &[&str] = &["Tools › Spelling › Spell check", "Tools › Accessibility"];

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
pub fn hover(r: egui::Response, path: &str, why_grey: Option<&'static str>, menus: Option<egui::Rect>) -> egui::Response {
    let Some(sentence) = why_grey.or_else(|| describe(path)) else { return r };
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
