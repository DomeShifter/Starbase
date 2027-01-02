//! The Google Docs-style window around WordCraft's page: a title row, the menu bar and a one-row
//! toolbar. WordCraft's own title bar, ribbon and status bar are switched off
//! (`HostChrome`, fork change StarDocs 0001); every item here runs a WordCraft command by id
//! (`WordApp::run`), or opens one of its dialogs (`ui.dialog`).

use egui::{Align, Button, Color32, Layout, RichText, Stroke, Ui, vec2};
use serde_json::{Value, json};
use starbase_design::current::text::BODY;
use starbase_design::half_written::{Agreed, ThisDocument};
use starbase_design::menus;
use starbase_design::saved::{Facts, Info, Kind};
use starbase_design::ui::character_picker::Half;
use starbase_design::ui::{Look, MENU_KEYS_SIZE, menu_words};
use wordcraft_ui_egui::{CommentsBeside, WordApp};

use crate::own_windows::{self, OwnWindow};
use crate::{icons, theme::palette as chrome_palette};

pub const BLUE: Color32 = Color32::from_rgb(0x0B, 0x57, 0xD0);

/// A menu entry: a command (label, id, params as JSON text, shortcut shown), a sub-menu, a line,
/// an on/off setting with a tick (label, command id, what it reads, shortcut shown; see
/// [`is_on`]), a command whose wording follows a setting (label when off, label when on, command
/// id, what it reads: Docs' "Add/Remove space before paragraph"), or Docs' grid for picking a
/// table's size, a choice with a tick when the selection has it (label, command id, params; see
/// [`crate::line_spacing`]), or the field for a line spacing of one's own. Commands are greyed out where WordCraft would refuse them ([`greyed`]).
pub enum Item {
    Cmd(&'static str, &'static str, &'static str, &'static str),
    Sub(&'static str, &'static [Item]),
    Sep,
    Toggle(&'static str, &'static str, &'static str, &'static str),
    Flip(&'static str, &'static str, &'static str, &'static str),
    TableGrid,
    Choice(&'static str, &'static str, &'static str),
    CustomSpacing,
}
use Item::{Choice, Cmd, CustomSpacing, Flip, Sep, Sub, TableGrid, Toggle};

const NO: &str = "{}";
/// Accept / Reject the whole suggestion at the caret, not one run of it.
const WHOLE: &str = r#"{"group": true}"#;

/// Format › Image, which the page's right-click menu also shows for a selected picture
/// ([`picture_menu`]).
pub const IMAGE: &[Item] = &[
    Cmd("Crop image", "ui.crop", NO, ""),
    Cmd("Size and rotation", "picture.size", NO, ""),
    Sub(
        "Rotate",
        &[
            Cmd("Rotate clockwise 90°", "arrange.rotate", r#"{"direction":"right"}"#, ""),
            Cmd("Rotate anticlockwise 90°", "arrange.rotate", r#"{"direction":"left"}"#, ""),
            Cmd("Flip horizontally", "arrange.rotate", r#"{"direction":"flipHorizontal"}"#, ""),
            Cmd("Flip vertically", "arrange.rotate", r#"{"direction":"flipVertical"}"#, ""),
        ],
    ),
    Sub(
        "Text wrapping",
        &[
            Cmd("In line with text", "arrange.wrap", r#"{"wrap":"inline"}"#, ""),
            Cmd("Wrap text", "arrange.wrap", r#"{"wrap":"square"}"#, ""),
            Cmd("Break text", "arrange.wrap", r#"{"wrap":"topAndBottom"}"#, ""),
            Cmd("Behind text", "arrange.wrap", r#"{"wrap":"behindText"}"#, ""),
            Cmd("In front of text", "arrange.wrap", r#"{"wrap":"inFrontOfText"}"#, ""),
        ],
    ),
    Sep,
    Cmd("Alt text", "view.altTextPane", r#"{"value":true}"#, ""),
    Cmd("Replace image", "ui.changePicture", NO, ""),
    Cmd("Reset image", "picture.reset", NO, ""),
];

/// The page's right-click menu for a selected picture: Format › Image's items in place of
/// WordCraft's own, whose Size and Crop would open a ribbon tab StarDocs hides (fork change
/// StarDocs 0007, `WordApp::set_picture_menu`). They are all WordCraft commands.
pub fn picture_menu(app: &mut WordApp, ui: &mut Ui) {
    context_items(app, ui, IMAGE);
}

/// The page's right-click menus (text, spelling, table, link, equation, picture) drawn with the
/// shared menu rows, dividers and submenu rows Sheets' menus use (design crate `menu_row_button`,
/// `menu_sub_button`, `menu_divider`, `menu_style`; fork change StarDocs 0021,
/// `WordApp::set_menu_look`). WordCraft still decides what is in them.
pub const MENU_LOOK: wordcraft_ui_egui::MenuLook = wordcraft_ui_egui::MenuLook {
    style: |ui| starbase_design::ui::menu_style(ui, &menu_colours(), CONTEXT_WIDTH),
    row: context_row,
    sub: |label| {
        starbase_design::ui::menu_sub_button(
            context_icon(label),
            context_wording(label),
            icons::icon("arrow_right"),
            menu_colours().text,
            CONTEXT_WIDTH,
        )
    },
    // The person's own dictionary has its rows before some of them.
    sep: |ui| crate::own_word_menu::divider(ui, context_divider),
};

fn context_divider(ui: &mut Ui) {
    starbase_design::ui::menu_divider(ui, starbase_design::ui::menu_line(crate::theme::is_dark()), ui.min_rect().width().max(1.0));
}

/// A right-click menu's width: Sheets' cell menu's (320 px, icons and shortcuts).
const CONTEXT_WIDTH: f32 = 320.0;

fn menu_colours() -> starbase_design::ui::Look {
    *starbase_design::ui::Look::pick(crate::theme::is_dark())
}

/// A right-click row's icon, or the same space blank so every label lines up, as in Sheets.
fn context_icon(label: &str) -> Option<egui::Image<'static>> {
    icons::context_entry(label)
        .map(|(_, n)| n)
        .or_else(|| icons::menu_icon_name(label))
        .and_then(icons::icon)
        .or_else(|| icons::icon("check").map(|b| b.tint(Color32::TRANSPARENT)))
}

/// A right-click entry's wording in Sheets' sentence case ("Paste special" for WordCraft's
/// "Paste Special…"); an entry WordCraft doesn't name the Word way is drawn as it comes.
fn context_wording(label: &str) -> &str {
    icons::context_entry(label).map_or(label, |(w, _)| w)
}

/// One right-click row: the shared menu row Sheets' cell menu uses, with its icon and wording.
pub(crate) fn context_row(label: &str, keys: &str) -> Button<'static> {
    crate::own_word_menu::row(label);
    #[cfg(any(target_arch = "wasm32", test))]
    let keys = crate::keys_out::shown(keys);
    starbase_design::ui::menu_row_button(context_icon(label), context_wording(label), keys, menu_colours().text)
}

/// StarDocs' own items (Format › Image for a picture) inside a right-click menu, with the same
/// shared rows as WordCraft's items around them.
fn context_items(app: &mut WordApp, ui: &mut Ui, items: &[Item]) {
    for item in items {
        match item {
            Cmd(label, id, p, keys) => {
                let r = ui.add_enabled(!greyed(app, id), context_row(label, keys));
                target(ui.ctx(), label, r.rect);
                if r.clicked() {
                    run_menu(app, ui.ctx(), &mut Flags::default(), None, id, params(p));
                    ui.close();
                }
            }
            Sub(label, sub) => {
                let (r, _) = egui::containers::menu::SubMenuButton::from_button((MENU_LOOK.sub)(label)).ui(ui, |ui| {
                    (MENU_LOOK.style)(ui);
                    context_items(app, ui, sub)
                });
                target(ui.ctx(), label, r.rect);
            }
            Sep => (MENU_LOOK.sep)(ui),
            _ => {}
        }
    }
}

/// Format › Paragraph styles › Options, also at the foot of the toolbar's style box, as in Docs
/// (`mystyles.rs`).
pub const STYLE_OPTIONS: &[Item] = &[
    Cmd("Save as my default styles", "stardocs.saveMyStyles", NO, ""),
    Cmd("Use my default styles", "stardocs.useMyStyles", NO, ""),
    Cmd("Reset styles", "stardocs.resetStyles", NO, ""),
];

/// Format › Paragraph styles, and the toolbar's style box, above Options: the panel of `styles_panel.rs`.
pub const STYLES_ROW: &[Item] = &[Cmd("Styles", crate::styles_panel::COMMAND, NO, "")];

/// Format › Line and paragraph spacing, and the toolbar's line spacing button.
pub const LINE_SPACING: &[Item] = &[
    Choice("Single", "para.lineSpacing", r#"{"value":1.0}"#),
    Choice("1.15", "para.lineSpacing", r#"{"value":1.15}"#),
    Choice("1.25", "para.lineSpacing", r#"{"value":1.25}"#),
    Choice("1.5", "para.lineSpacing", r#"{"value":1.5}"#),
    Choice("1.75", "para.lineSpacing", r#"{"value":1.75}"#),
    Choice("Double", "para.lineSpacing", r#"{"value":2.0}"#),
    Choice("2.5", "para.lineSpacing", r#"{"value":2.5}"#),
    Choice("Triple", "para.lineSpacing", r#"{"value":3.0}"#),
    Sep,
    CustomSpacing,
    Sep,
    Flip("Add space before paragraph", "Remove space before paragraph", "para.addSpaceBefore", "para.spaceBefore"),
    Flip("Add space after paragraph", "Remove space after paragraph", "para.removeSpaceAfter", "para.spaceAfter"),
    Cmd("Paragraph…", "ui.dialog:paragraph", NO, ""),
    Sep,
    Toggle("Keep with next", "para.keepNext", "para.keepNext", ""),
    Toggle("Keep lines together", "para.keepLines", "para.keepLines", ""),
];

/// The menus. The rows that Sheets and Slides have too come from the shared list (`starbase_design::menus`),
/// by name and keys; Docs' own stand between them. Keys written out here are the list's exceptions for Docs.
/// An id starting `ui.dialog:` opens that WordCraft dialog.
pub const MENUS: &[(&str, &[Item])] = &[
    (
        "File",
        &[
            Cmd("New document", "file.new", NO, ""),
            Cmd(menus::OPEN.name, "file.open", NO, menus::OPEN.keys),
            Cmd(menus::MAKE_COPY.name, "stardocs.makeCopy", NO, menus::MAKE_COPY.keys),
            Cmd("Save as template", "stardocs.saveTemplate", NO, ""),
            Sep,
            Cmd(menus::SHARE.name, "stardocs.share", NO, menus::SHARE.keys),
            Sub(
                menus::DOWNLOAD.name,
                &[
                    Cmd("Microsoft Word (.docx)", "stardocs.download", NO, ""),
                    Cmd("Word, without names", "stardocs.withoutNames", NO, ""),
                    Cmd("OpenDocument format (.odt)", "stardocs.downloadAs", r#"{"ext":"odt"}"#, ""),
                    Cmd("Rich Text Format (.rtf)", "stardocs.downloadAs", r#"{"ext":"rtf"}"#, ""),
                    Cmd("PDF document (.pdf)", "file.exportPdf", r#"{"markup":false}"#, ""),
                    Cmd("PDF, without names", "stardocs.withoutNames", r#"{"ext":"pdf"}"#, ""),
                    Cmd("Plain text (.txt)", "stardocs.downloadAs", r#"{"ext":"txt"}"#, ""),
                    Cmd("Web page (.html)", "stardocs.downloadAs", r#"{"ext":"html"}"#, ""),
                    Cmd("Markdown (.md)", "stardocs.downloadAs", r#"{"ext":"md"}"#, ""),
                ],
            ),
            Cmd(menus::RENAME.name, "stardocs.rename", NO, menus::RENAME.keys),
            Cmd(menus::BIN.name, "stardocs.bin", NO, menus::BIN.keys),
            Sep,
            Sub(
                menus::HISTORY.name,
                &[
                    Cmd("Name current version", "stardocs.nameVersion", NO, ""),
                    Cmd("See version history", "stardocs.versionHistory", NO, menus::HISTORY.keys),
                ],
            ),
            Cmd("Document details", "stardocs.details", NO, ""),
            Cmd(menus::SETTINGS.name, "stardocs.settings", NO, menus::SETTINGS.keys),
            Sep,
            Cmd("Page setup", "stardocs.pageSetup", NO, ""),
            Cmd(menus::PRINT.name, "file.print", NO, menus::PRINT.keys),
        ],
    ),
    (
        "Edit",
        &[
            Cmd(menus::UNDO.name, "edit.undo", NO, menus::UNDO.keys),
            Cmd(menus::REDO.name, "edit.redo", NO, menus::REDO.keys),
            Sep,
            Cmd(menus::CUT.name, "edit.cut", NO, menus::CUT.keys),
            Cmd(menus::COPY.name, "edit.copy", NO, menus::COPY.keys),
            Cmd(menus::PASTE.name, "edit.paste", NO, menus::PASTE.keys),
            Cmd(menus::PASTE_PLAIN.name, "edit.pasteText", NO, menus::PASTE_PLAIN.keys),
            Sep,
            Cmd(menus::SELECT_ALL.name, "select.all", NO, menus::SELECT_ALL.keys),
            Sep,
            Cmd(menus::FIND_REPLACE.name, "ui.dialog:replace", NO, menus::FIND_REPLACE.keys),
        ],
    ),
    (
        "View",
        &[
            Sub(
                "Mode",
                &[
                    Cmd("Editing: edit the document directly", "stardocs.editing", NO, ""),
                    Cmd("Suggesting: edits become suggestions", "stardocs.suggesting", NO, ""),
                    Cmd("Viewing: read the text with all suggestions accepted", "stardocs.viewing", NO, ""),
                ],
            ),
            Sep,
            Toggle("Print layout", "view.printLayout", "stardocs.print", ""),
            Toggle(menus::SHOW_RULER.name, "view.ruler", "ruler", menus::SHOW_RULER.keys),
            Toggle("Show outline", "view.navigationPane", "navPane", "Ctrl+Alt+H"),
            Sub(
                "Comments options",
                &[
                    Toggle("Hide comments", "stardocs.commentsHide", "stardocs.commentsHide", ""),
                    Toggle("Minimise comments", "stardocs.commentsMinimise", "stardocs.commentsMinimise", ""),
                    Toggle("Expand comments", "stardocs.commentsExpand", "stardocs.commentsExpand", ""),
                    Toggle("Show comment side-bar", "stardocs.commentsSideBar", "stardocs.commentsSideBar", ""),
                ],
            ),
            Toggle("Show details bar", "stardocs.words", "stardocs.words", ""),
            Toggle("Show non-printing characters", "view.marks", "marks", "Ctrl+8"),
            Cmd("Page colour in dark mode...", "stardocs.pageColour", NO, ""),
            Sep,
            // Without the shared keys: with those the browser zooms the whole page.
            Cmd(menus::ZOOM_IN.name, "view.zoomIn", NO, ""),
            Cmd(menus::ZOOM_OUT.name, "view.zoomOut", NO, ""),
            Cmd("Fit page width", "view.zoom", r#"{"value":"pageWidth"}"#, ""),
            Sub(
                "Pages side by side",
                &[
                    Toggle("1 page", "stardocs.pages1", "stardocs.pages1", ""),
                    Toggle("2 pages", "stardocs.pages2", "stardocs.pages2", ""),
                    Toggle("Auto: as many as fit", "stardocs.pagesAuto", "stardocs.pagesAuto", ""),
                ],
            ),
            Sep,
            Toggle(menus::SHOW_MENUS.name, "stardocs.compact", "stardocs.menus", menus::SHOW_MENUS.keys),
            Cmd(menus::FULL_SCREEN.name, "view.fullScreen", NO, menus::FULL_SCREEN.keys),
        ],
    ),
    (
        "Insert",
        &[
            Cmd(menus::IMAGE.name, "insert.picture", NO, menus::IMAGE.keys),
            Sub(menus::TABLE.name, &[TableGrid, Sep, Cmd("Table options", "ui.dialog:insertTable", NO, "")]),
            Sub(
                menus::CHART.name,
                &[
                    Cmd("Column", "insert.chart", r#"{"type":"column"}"#, ""),
                    Cmd("Bar", "insert.chart", r#"{"type":"bar"}"#, ""),
                    Cmd("Line", "insert.chart", r#"{"type":"line"}"#, ""),
                    Cmd("Area", "insert.chart", r#"{"type":"area"}"#, ""),
                    Cmd("Pie", "insert.chart", r#"{"type":"pie"}"#, ""),
                    Cmd("Scatter", "insert.chart", r#"{"type":"scatter"}"#, ""),
                ],
            ),
            Sub(
                "Drawing",
                &[
                    Cmd("New drawing canvas", "insert.canvas", NO, ""),
                    Sep,
                    Cmd("Rectangle", "insert.shape", r#"{"kind":"rectangle"}"#, ""),
                    Cmd("Rounded rectangle", "insert.shape", r#"{"kind":"roundedRectangle"}"#, ""),
                    Cmd("Ellipse", "insert.shape", r#"{"kind":"ellipse"}"#, ""),
                    Cmd("Triangle", "insert.shape", r#"{"kind":"triangle"}"#, ""),
                    Cmd("Diamond", "insert.shape", r#"{"kind":"diamond"}"#, ""),
                    Cmd("Star", "insert.shape", r#"{"kind":"star"}"#, ""),
                    Cmd("Heart", "insert.shape", r#"{"kind":"heart"}"#, ""),
                    Cmd("Line", "insert.shape", r#"{"kind":"line"}"#, ""),
                    Cmd("Arrow", "insert.shape", r#"{"kind":"arrow"}"#, ""),
                ],
            ),
            Cmd("Emoji", "stardocs.emoji", NO, ""),
            Cmd("Date", "insert.dateTime", r#"{"format":"d MMMM yyyy"}"#, ""),
            Sep,
            Cmd(menus::LINK.name, "ui.dialog:link", NO, menus::LINK.keys),
            Cmd(menus::COMMENT.name, "review.newComment", NO, menus::COMMENT.keys),
            Cmd(menus::SPECIAL_CHARACTERS.name, "insert.symbol", NO, menus::SPECIAL_CHARACTERS.keys),
            Sep,
            Cmd("Horizontal line", "insert.horizontalLine", NO, ""),
            Sub(
                "Break",
                &[
                    Cmd("Page break", "insert.pageBreak", NO, "Ctrl+Enter"),
                    Cmd("Column break", "text.columnBreak", NO, "Ctrl+Shift+Enter"),
                    Sep,
                    Cmd("Section break (next page)", "layout.break", r#"{"kind":"nextPage"}"#, ""),
                    Cmd("Section break (continuous)", "layout.break", r#"{"kind":"continuous"}"#, ""),
                ],
            ),
            Sub(
                "Headers and footers",
                &[
                    Cmd("Header", "insert.editHeader", NO, ""),
                    Cmd("Footer", "insert.editFooter", NO, ""),
                    Sep,
                    Toggle("Different first page", "layout.differentFirstPage", "layout.firstPage", ""),
                    Toggle("Different odd and even", "layout.differentOddEven", "layout.oddEven", ""),
                    Sep,
                    Cmd("Remove header", "insert.removeHeader", NO, ""),
                    Cmd("Remove footer", "insert.removeFooter", NO, ""),
                ],
            ),
            Sub(
                "Page numbers",
                &[
                    Cmd("Top of page", "insert.pageNumber", r#"{"position":"top","align":"right"}"#, ""),
                    Cmd("Bottom of page", "insert.pageNumber", r#"{"position":"bottom","align":"right"}"#, ""),
                    Cmd("Page count", "insert.field", r#"{"instr":"NUMPAGES"}"#, ""),
                    Sep,
                    Sub(
                        "Number format",
                        &[
                            Cmd("1, 2, 3", "layout.pageNumberFormat", r#"{"format":"decimal"}"#, ""),
                            Cmd("i, ii, iii", "layout.pageNumberFormat", r#"{"format":"lowerRoman"}"#, ""),
                            Cmd("I, II, III", "layout.pageNumberFormat", r#"{"format":"upperRoman"}"#, ""),
                            Cmd("a, b, c", "layout.pageNumberFormat", r#"{"format":"lowerLetter"}"#, ""),
                            Cmd("A, B, C", "layout.pageNumberFormat", r#"{"format":"upperLetter"}"#, ""),
                        ],
                    ),
                    Cmd("More options", "ui.dialog:pageNumbers", NO, ""),
                ],
            ),
            Cmd("Footnote", "references.footnote", NO, "Ctrl+Alt+F"),
            Sep,
            Cmd("Equation", "insert.equation", NO, ""),
            Cmd("Bookmark", "ui.dialog:bookmark", NO, ""),
            Sub(
                "Table of contents",
                &[
                    Cmd("With page numbers", "references.toc", r#"{"pageNumbers":true,"hyperlinks":true}"#, ""),
                    Cmd("With links", "references.toc", r#"{"pageNumbers":false,"hyperlinks":true}"#, ""),
                    Sep,
                    Cmd("Update table of contents", "references.updateToc", NO, ""),
                    Cmd("Delete table of contents", "references.removeToc", NO, ""),
                ],
            ),
        ],
    ),
    (
        "Format",
        &[
            Sub(
                menus::TEXT.name,
                &[
                    Cmd(menus::BOLD.name, "format.bold", NO, menus::BOLD.keys),
                    Cmd(menus::ITALIC.name, "format.italic", NO, menus::ITALIC.keys),
                    Cmd(menus::UNDERLINE.name, "format.underline", NO, menus::UNDERLINE.keys),
                    Cmd(menus::STRIKETHROUGH.name, "format.strikethrough", NO, menus::STRIKETHROUGH.keys),
                    Cmd("Small caps", "format.smallCaps", NO, ""),
                    Cmd(menus::SUPERSCRIPT.name, "format.superscript", NO, menus::SUPERSCRIPT.keys),
                    Cmd(menus::SUBSCRIPT.name, "format.subscript", NO, menus::SUBSCRIPT.keys),
                    Sep,
                    Sub(
                        "Size",
                        &[
                            Cmd("Increase font size", "format.growFont1", NO, "Ctrl+Shift+."),
                            Cmd("Decrease font size", "format.shrinkFont1", NO, "Ctrl+Shift+,"),
                        ],
                    ),
                    Sub(
                        "Capitalisation",
                        &[
                            Cmd("lowercase", "format.changeCase", r#"{"mode":"lower"}"#, ""),
                            Cmd("UPPERCASE", "format.changeCase", r#"{"mode":"upper"}"#, ""),
                            Cmd("Title Case", "format.changeCase", r#"{"mode":"title"}"#, ""),
                        ],
                    ),
                ],
            ),
            Sub(
                "Paragraph styles",
                &[
                    Sub(
                        "Normal text",
                        &[
                            Cmd("Apply 'Normal text'", "para.style", r#"{"style":"Normal"}"#, "Ctrl+Alt+0"),
                            Cmd("Update 'Normal text' to match", "styles.updateToMatch", r#"{"style":"Normal"}"#, ""),
                        ],
                    ),
                    Sub(
                        "Title",
                        &[
                            Cmd("Apply 'Title'", "para.style", r#"{"style":"Title"}"#, ""),
                            Cmd("Update 'Title' to match", "styles.updateToMatch", r#"{"style":"Title"}"#, ""),
                        ],
                    ),
                    Sub(
                        "Subtitle",
                        &[
                            Cmd("Apply 'Subtitle'", "para.style", r#"{"style":"Subtitle"}"#, ""),
                            Cmd("Update 'Subtitle' to match", "styles.updateToMatch", r#"{"style":"Subtitle"}"#, ""),
                        ],
                    ),
                    Sub(
                        "Heading 1",
                        &[
                            Cmd("Apply 'Heading 1'", "para.style", r#"{"style":"Heading 1"}"#, "Ctrl+Alt+1"),
                            Cmd("Update 'Heading 1' to match", "styles.updateToMatch", r#"{"style":"Heading 1"}"#, ""),
                        ],
                    ),
                    Sub(
                        "Heading 2",
                        &[
                            Cmd("Apply 'Heading 2'", "para.style", r#"{"style":"Heading 2"}"#, "Ctrl+Alt+2"),
                            Cmd("Update 'Heading 2' to match", "styles.updateToMatch", r#"{"style":"Heading 2"}"#, ""),
                        ],
                    ),
                    Sub(
                        "Heading 3",
                        &[
                            Cmd("Apply 'Heading 3'", "para.style", r#"{"style":"Heading 3"}"#, "Ctrl+Alt+3"),
                            Cmd("Update 'Heading 3' to match", "styles.updateToMatch", r#"{"style":"Heading 3"}"#, ""),
                        ],
                    ),
                    Sub(
                        "Heading 4",
                        &[
                            Cmd("Apply 'Heading 4'", "para.style", r#"{"style":"Heading 4"}"#, "Ctrl+Alt+4"),
                            Cmd("Update 'Heading 4' to match", "styles.updateToMatch", r#"{"style":"Heading 4"}"#, ""),
                        ],
                    ),
                    Sub(
                        "Heading 5",
                        &[
                            Cmd("Apply 'Heading 5'", "para.style", r#"{"style":"Heading 5"}"#, "Ctrl+Alt+5"),
                            Cmd("Update 'Heading 5' to match", "styles.updateToMatch", r#"{"style":"Heading 5"}"#, ""),
                        ],
                    ),
                    Sub(
                        "Heading 6",
                        &[
                            Cmd("Apply 'Heading 6'", "para.style", r#"{"style":"Heading 6"}"#, "Ctrl+Alt+6"),
                            Cmd("Update 'Heading 6' to match", "styles.updateToMatch", r#"{"style":"Heading 6"}"#, ""),
                        ],
                    ),
                    Sep,
                    Cmd("Styles", crate::styles_panel::COMMAND, NO, ""),
                    Sub("Options", STYLE_OPTIONS),
                ],
            ),
            Sub(
                menus::ALIGN.name,
                &[
                    Cmd(menus::LEFT.name, "para.alignLeft", NO, "Ctrl+L"),
                    Cmd(menus::CENTRE.name, "para.alignCenter", NO, "Ctrl+E"),
                    Cmd(menus::RIGHT.name, "para.alignRight", NO, "Ctrl+R"),
                    Cmd(menus::JUSTIFIED.name, "para.justify", NO, "Ctrl+J"),
                    Sep,
                    Cmd(menus::INDENT_MORE.name, "para.indent", NO, menus::INDENT_MORE.keys),
                    Cmd(menus::INDENT_LESS.name, "para.outdent", NO, menus::INDENT_LESS.keys),
                    Cmd("Indentation options…", "ui.dialog:paragraph", NO, ""),
                ],
            ),
            Sub(menus::LINE_SPACING.name, LINE_SPACING),
            Sub(
                "Columns",
                &[
                    Toggle("One", "stardocs.columns1", "stardocs.columns1", ""),
                    Toggle("Two", "stardocs.columns2", "stardocs.columns2", ""),
                    Toggle("Three", "stardocs.columns3", "stardocs.columns3", ""),
                    Sep,
                    Cmd("More options…", "ui.dialog:columns", NO, ""),
                ],
            ),
            Sub(
                menus::LISTS.name,
                &[
                    Cmd(menus::BULLETS.name, "para.bullets", NO, "Ctrl+Shift+8"),
                    Cmd(menus::NUMBERS.name, "para.numbering", NO, "Ctrl+Shift+7"),
                    Cmd("Checklist", "list.checklist", NO, "Ctrl+Shift+9"),
                    Sep,
                    Sub(
                        "Bullet style",
                        &[
                            Cmd("Disc, circle, square", "para.bullets", r#"{"kind":"bullet"}"#, ""),
                            Cmd("Diamond", "para.bullets", r#"{"kind":"❖"}"#, ""),
                            Cmd("Arrowhead", "para.bullets", r#"{"kind":"➢"}"#, ""),
                            Cmd("Arrow", "para.bullets", r#"{"kind":"➔"}"#, ""),
                            Cmd("Star", "para.bullets", r#"{"kind":"★"}"#, ""),
                            Cmd("Square", "para.bullets", r#"{"kind":"■"}"#, ""),
                            Cmd("Dash", "para.bullets", r#"{"kind":"–"}"#, ""),
                        ],
                    ),
                    Sub(
                        "Numbering style",
                        &[
                            Cmd("1.  2.  3.", "para.numbering", r#"{"kind":"numbered"}"#, ""),
                            Cmd("1)  2)  3)", "para.numbering", r#"{"kind":"numberedParen"}"#, ""),
                            Cmd("A.  B.  C.", "para.numbering", r#"{"kind":"upperLetter"}"#, ""),
                            Cmd("a.  b.  c.", "para.numbering", r#"{"kind":"lowerLetterDot"}"#, ""),
                            Cmd("i.  ii.  iii.", "para.numbering", r#"{"kind":"lowerRoman"}"#, ""),
                            Cmd("1.  a.  i.", "para.numbering", r#"{"kind":"outline"}"#, ""),
                        ],
                    ),
                    Sub("List options", &[Cmd("Restart numbering", "stardocs.restartNumbering", NO, "")]),
                ],
            ),
            Sep,
            Sub(
                "Table",
                &[
                    Cmd("Insert row above", "table.insertRowAbove", NO, ""),
                    Cmd("Insert row below", "table.insertRowBelow", NO, ""),
                    Cmd("Insert column left", "table.insertColumnLeft", NO, ""),
                    Cmd("Insert column right", "table.insertColumnRight", NO, ""),
                    Sep,
                    Cmd("Delete row", "table.deleteRow", NO, ""),
                    Cmd("Delete column", "table.deleteColumn", NO, ""),
                    Cmd("Delete table", "table.deleteTable", NO, ""),
                    Sep,
                    Cmd("Merge cells", "table.merge", NO, ""),
                    Cmd("Split cells", "table.split", NO, ""),
                    Sep,
                    Cmd("Distribute rows", "table.distributeRows", NO, ""),
                    Cmd("Distribute columns", "table.distributeColumns", NO, ""),
                    Sep,
                    Toggle("Pin header row", "table.repeatHeader", "table.header", ""),
                    Cmd("Table properties", "table.properties", NO, ""),
                ],
            ),
            Sub("Image", IMAGE),
            Cmd("Borders and shading", "stardocs.borders", NO, ""),
            Cmd("Page border", "stardocs.pageBorder", NO, ""),
            Sep,
            Cmd(menus::CLEAR_FORMATTING.name, "format.clear", NO, menus::CLEAR_FORMATTING.keys),
        ],
    ),
    (
        "Tools",
        &[
            Cmd("Spelling and grammar", "review.spelling", NO, ""),
            Cmd("AutoCorrect…", "tools.autocorrect", NO, ""),
            Cmd("Word count", "ui.dialog:wordCount", NO, "Ctrl+Shift+C"),
            Sep,
            Toggle("Suggesting (track changes)", "review.trackChanges", "trackChanges", ""),
            Toggle("Synonyms on double-click", "stardocs.synonyms", "stardocs.synonyms", ""),
            // Card 360 S3: the findable way in: the Comments panel lists every suggestion with its tick and cross.
            Cmd("Review suggestions", "view.commentsPane", r#"{"value":true}"#, ""),
            Sub(
                "Review suggested edits",
                &[
                    // The whole suggestion at the caret (card 360): a replace is one step.
                    Cmd("Accept suggestion", "review.accept", WHOLE, ""),
                    Cmd("Reject suggestion", "review.reject", WHOLE, ""),
                    Sep,
                    Cmd("Next suggestion", "review.nextChange", NO, ""),
                    Cmd("Previous suggestion", "review.previousChange", NO, ""),
                    Sep,
                    Cmd("Accept all", "review.acceptAll", NO, ""),
                    Cmd("Reject all", "review.rejectAll", NO, ""),
                ],
            ),
            Sub(
                "Citations",
                &[
                    Sub(
                        "Citation style",
                        &[
                            Cmd("MLA", "references.citationStyle", r#"{"style":"MLA"}"#, ""),
                            Cmd("APA", "references.citationStyle", r#"{"style":"APA"}"#, ""),
                            Cmd("Chicago", "references.citationStyle", r#"{"style":"Chicago"}"#, ""),
                            Cmd("Harvard", "references.citationStyle", r#"{"style":"Harvard (Anglia)"}"#, ""),
                        ],
                    ),
                    Cmd("Add citation source", "references.citation", NO, ""),
                    Cmd("Manage sources", "references.sources", NO, ""),
                    Sep,
                    Cmd("Insert bibliography", "references.bibliography", NO, ""),
                ],
            ),
            Sep,
            Cmd("Read aloud", "review.readAloud", NO, ""),
        ],
    ),
    (
        "Help",
        &[
            Cmd(menus::SEARCH.name, "tools.search", NO, menus::SEARCH.keys),
            Cmd(menus::SHORTCUTS.name, "stardocs.shortcuts", NO, menus::SHORTCUTS.keys),
            Sep,
            Cmd(menus::ABOUT.name, "stardocs.about", NO, menus::ABOUT.keys),
        ],
    ),
];

const STYLES: &[(&str, &str)] = &[
    ("Normal text", "Normal"),
    ("Title", "Title"),
    ("Subtitle", "Subtitle"),
    ("Heading 1", "Heading 1"),
    ("Heading 2", "Heading 2"),
    ("Heading 3", "Heading 3"),
];
const ZOOMS: &[u32] = &[50, 75, 90, 100, 125, 150, 200];
/// Google Docs' first palette row and its brighter row, enough for a prototype.
const COLOURS: &[&str] = &[
    "000000", "434343", "666666", "999999", "B7B7B7", "CCCCCC", "D9D9D9", "EFEFEF", "F3F3F3", "FFFFFF", "980000", "FF0000", "FF9900", "FFFF00",
    "00FF00", "00FFFF", "4A86E8", "0000FF", "9900FF", "FF00FF",
];
const HIGHLIGHTS: &[(&str, &str)] = &[
    ("yellow", "FFFF00"),
    ("brightGreen", "00FF00"),
    ("turquoise", "00FFFF"),
    ("pink", "FF00FF"),
    ("blue", "0000FF"),
    ("red", "FF0000"),
    ("green", "008000"),
    ("lightGray", "C0C0C0"),
];

/// Our part of the window. Fonts are listed once from WordCraft (`font.list`).
#[derive(Default)]
pub struct Shell {
    /// A table change refused while suggesting, and its message (card 497).
    table_refusal: crate::table_refusal::TableRefusal,
    /// Synonyms on double-click (card 239, synonyms.rs).
    pub(crate) synonyms: crate::synonyms::Synonyms,
    fonts: Option<Vec<String>>,
    /// Fonts the document uses that this app maps to stand-ins, with the revision they were read at (card 283).
    pub(crate) used_fonts: Option<(u64, Vec<String>)>,
    /// What the toolbar shows about the selection, rebuilt only when its inputs change (card 342).
    pub(crate) fmt: FormatCache,
    /// The title being typed over (server documents: the file's name).
    renaming: Option<String>,
    /// The top bar's save state and its word, for the test hook (card #51).
    bar: Option<(&'static str, &'static str)>,
    /// Card 52: the header's state for the test hook: (chip words, menus shown, menus in all, gap).
    header: Option<(String, Vec<String>, usize, usize, f32)>,
    share: crate::share::Share,
    /// File › New document (card 293 S8): the shared New popup, while it is open.
    new_popup: Option<starbase_design::ui::editor_new::EditorNew>,
    /// The file the "Made … Open" bar offers (the browser blocked its tab).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "only the browser opens the file"))]
    made_id: Option<String>,
    flags: Flags,
    comments_given: CommentsGiven,
    /// The shared side panel's last frame, for the test hook: (open, width, pushed over the page).
    comments_side: (bool, f32, bool),
    /// Tools › Spelling and grammar's panel (card 621), drawn in the place of Comments while it is open.
    pub(crate) spelling: crate::spelling_panel::SpellingPanel,
    /// Format › Paragraph styles › Styles (card 568), in the same place.
    pub(crate) styles: crate::styles_panel::StylesPanel,
    /// Whether Comments was switched on at the last frame: switching it on shuts the panel in its place.
    comments_were_on: bool,
    /// The comments there were at the last frame, and in which document: [`Shell::comment_begun`].
    comments_seen: (Option<u64>, u64, std::collections::BTreeSet<u32>),
    pub(crate) shortcuts: crate::shortcuts::Shortcuts,
    /// Gives the keyboard back to the text when a window of ours closes.
    after_window: crate::after_window::AfterWindow,
    pub(crate) settings: crate::settings_window::SettingsWindow,
    pub(crate) borders: crate::borders_window::BordersWindow,
    pub(crate) page_setup: crate::page_setup::PageSetup,
    pub(crate) columns: crate::columns_window::ColumnsWindow,
    pub(crate) paragraph: crate::paragraph_window::ParagraphWindow,
    pub(crate) link_window: crate::link_window::LinkWindow,
    pub(crate) details: crate::details::Details,
    pub(crate) without_names: crate::without_names_window::WithoutNames,
    /// The account's English, for paper and units, while a window with lengths is open.
    pub(crate) region: crate::account_region::Waiting,
    /// Alt+/: the shared command search (crates/cmdsearch).
    palette: starbase_cmdsearch::Palette,
    pub(crate) word_count: crate::wordcount::WordCount,
    /// The colour being mixed in the Custom colour dialog, while it is open.
    custom: Option<Color32>,
    /// File › Version history's panel and naming dialog (`versions.rs`).
    pub(crate) history: crate::versions::History,
    /// The mode the document was in when the history opened: the history shows it read-only,
    /// and closing it gives this back.
    history_mode: Option<Mode>,
    /// The number typed in the Restart numbering dialog, while it is open.
    restart: Option<String>,
    /// The dialog has just opened: its box takes the keyboard.
    restart_focus: bool,
    /// Move to bin is asking, saving or on its way (card 679).
    bin_open: bool,
    pub(crate) sign_out: starbase_design::half_written::SignOutQuestion,
    /// Insert › Emoji and Insert › Special characters: the panel beside the text (cards 625, 626, characters.rs).
    pub(crate) characters: crate::characters::Characters,
    /// How many toolbar groups didn't fit and are in the ⋮ menu.
    in_more: usize,
    /// Whether the toolbar showed the picture tools last frame.
    picture_shown: bool,
    /// The mode box and arrow's width last frame, and the room the groups had.
    right_end: f32,
    room: f32,
    /// The window's egui context, kept from the last frame for the test hook.
    ctx: Option<egui::Context>,
    /// The document last seen (WordCraft's id for it), to notice one being opened.
    opened: Option<u64>,
    /// Frames left in which an opened document's zoom follows the window's width (the window
    /// may still be settling its size), and the zoom and fit last set then.
    open_zoom: u8,
    zoom_set: Option<(f32, String)>,
}

/// How many frames after opening the zoom keeps following the window's width.
const OPEN_ZOOM_FRAMES: u8 = 10;
/// Points to the page's pixels at 100 % (WordCraft's canvas), and the room around a page.
const PX_PER_PT: f32 = 96.0 / 72.0;
const PAGE_ROOM: f32 = 2.0 * 18.0 + 20.0;

/// StarDocs' own on/off settings, kept in the browser between visits ([`FLAGS_KEY`]).
#[derive(Clone, PartialEq, Default)]
struct Flags {
    /// The window a menu row or a key asked for ([`own_windows::WINDOWS`]), with the row's parameters.
    asked: Option<(&'static str, Value)>,
    /// A share is being saved, so File › Share is grey as the button is. Set each frame.
    sharing: bool,
    /// The live word count box at the bottom left.
    words: bool,
    /// Compact mode: the title row and menus hidden, only the toolbar shown (Docs' Ctrl+Shift+F).
    compact: bool,
    /// Help › Search the menus was chosen.
    search: bool,
    /// Asks for Insert › Emoji or Insert › Special characters.
    characters: Option<Half>,
    /// F7 in the search of Special characters asks for Spelling and grammar.
    spelling: bool,
    /// Asks for File › New document: the New popup, in this document's folder (card 293 S8).
    new_here: bool,
    /// Asks for File › Save as template, or for a new document from the open template (card 629).
    save_template: bool,
    from_template: bool,
    /// Asks for File › Version history: the panel, or the Name current version dialog.
    history: bool,
    name_version: bool,
    /// How many pages sit side by side in Print layout (View › Pages side by side).
    pages: Pages,
    /// The View switches as `sync` last left them: a change is a difference from THIS, not from
    /// the frame's start (`sync` runs twice a frame; the first frame's defaults and the account's
    /// follow must not be sent back as a choice, card 142 slice 7b).
    seen: (bool, Pages, Comments),
    /// How comments show (View › Comments options).
    comments: Comments,
    /// Read from storage yet.
    loaded: bool,
}

/// View › Pages side by side: one page per row, two, or (the default, as before) as many whole pages as
/// fit the window's width. Kept with the other flags, so each browser remembers its user's pick.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Pages {
    One,
    Two,
    #[default]
    Auto,
}

impl Pages {
    /// The command id (also the menu key) and the stored word for each choice.
    const ALL: [(Pages, &'static str, &'static str); 3] =
        [(Pages::One, "stardocs.pages1", "pages1"), (Pages::Two, "stardocs.pages2", "pages2"), (Pages::Auto, "stardocs.pagesAuto", "pagesAuto")];

    fn from_id(id: &str) -> Option<Pages> {
        Self::ALL.iter().find(|(_, i, _)| *i == id).map(|(p, _, _)| *p)
    }

    fn word(self) -> &'static str {
        Self::ALL.iter().find(|(p, _, _)| *p == self).map_or("pages1", |(_, _, w)| w)
    }

    /// The most pages across WordCraft may show, 0 for as many as fit.
    fn max_cols(self) -> usize {
        match self {
            Pages::One => 1,
            Pages::Two => 2,
            Pages::Auto => 0,
        }
    }

    /// Sets the choice on the view; a fit mode that keeps one page per row (Page Width, One
    /// Page) gives way to the zoom it shows, so the pages can sit side by side at that zoom.
    fn choose(self, app: &mut WordApp) {
        let v = &mut app.session.view;
        v.max_page_cols = self.max_cols();
        if self != Pages::One {
            v.single_column = false;
            if v.fit == "pageWidth" || v.fit == "onePage" {
                v.fit.clear();
            }
        }
    }
}

/// View › Comments options: the four ways comments show, one at a time. Kept with the other
/// flags, so each browser remembers its user's pick.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) enum Comments {
    /// Nothing: no cards, no icons, no fill behind the commented text.
    Hidden,
    /// A small icon at the page's right edge per thread; its card opens while the pointer is on it.
    Minimised,
    /// Each thread's card right of the page (the default, as before).
    #[default]
    Expanded,
    /// Only in the comments side-bar; nothing right of the page.
    SideBar,
}

impl Comments {
    /// The command id (also the menu key) and the stored word for each choice.
    pub(crate) const ALL: [(Comments, &'static str, &'static str); 4] = [
        (Comments::Hidden, "stardocs.commentsHide", "commentsHide"),
        (Comments::Minimised, "stardocs.commentsMinimise", "commentsMinimise"),
        (Comments::Expanded, "stardocs.commentsExpand", "commentsExpand"),
        (Comments::SideBar, "stardocs.commentsSideBar", "commentsSideBar"),
    ];

    fn from_id(id: &str) -> Option<Comments> {
        Self::ALL.iter().find(|(_, i, _)| *i == id).map(|(c, _, _)| *c)
    }

    fn from_stored(v: &str) -> Comments {
        Self::ALL.iter().find(|(_, _, w)| v.split(',').any(|x| x == *w)).map_or(Comments::Expanded, |(c, _, _)| *c)
    }

    pub(crate) fn word(self) -> &'static str {
        Self::ALL.iter().find(|(c, _, _)| *c == self).map_or("commentsExpand", |(_, _, w)| w)
    }

    /// What WordCraft shows right of the page for this choice. The side-bar keeps the fill
    /// behind commented text (the cards themselves give way to the open side-bar).
    fn beside(self) -> CommentsBeside {
        match self {
            Comments::Hidden => CommentsBeside::Hidden,
            Comments::Minimised => CommentsBeside::Icons,
            Comments::Expanded | Comments::SideBar => CommentsBeside::Cards,
        }
    }
}

/// What [`Shell::settle_comments`] last gave WordCraft: for which document, and which choice.
#[derive(Clone, Copy, PartialEq, Default)]
struct CommentsGiven {
    at: Option<(u64, Comments)>,
    /// The choice to go back to when the side-bar is closed with its own button.
    back: Comments,
}

/// Since card 142 slice 7b the View switches follow the account (engine name `docs.flags`).
const FLAGS_KEY: &str = starbase_design::settings_view::DOCS_FLAGS_KEY;

/// Where the flags are kept: the browser's `localStorage`, or a per-thread map in native tests.
#[cfg(target_arch = "wasm32")]
pub(crate) mod store {
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }
    pub fn get(key: &str) -> Option<String> {
        storage()?.get_item(key).ok().flatten()
    }
    pub fn set(key: &str, value: &str) {
        if let Some(s) = storage() {
            let _ = s.set_item(key, value);
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod store {
    use std::{cell::RefCell, collections::HashMap};
    thread_local!(static MAP: RefCell<HashMap<String, String>> = RefCell::default());
    pub fn get(key: &str) -> Option<String> {
        MAP.with(|m| m.borrow().get(key).cloned())
    }
    pub fn set(key: &str, value: &str) {
        MAP.with(|m| m.borrow_mut().insert(key.into(), value.into()));
    }
}

/// The app name in the shared compact-mode key (`starbase.compact.docs`).
const COMPACT_APP: &str = "docs";

/// Compact mode at start: the shared key wins; otherwise the old `stardocs.flags` word (so
/// nobody loses the setting they had).
pub(crate) fn initial_compact(shared: Option<bool>, old: Option<&str>) -> bool {
    shared.unwrap_or_else(|| old.is_some_and(|v| v.contains("compact")))
}

impl Flags {
    /// Fills in the stored settings the first time; afterwards writes them back when they change.
    fn sync(&mut self, before: &Flags) {
        self.sync_inner(before);
        self.seen = self.view();
    }

    fn sync_inner(&mut self, before: &Flags) {
        // Card 142 slice 5b: compact mode follows the account once it is known (one for all
        // apps); a change made this frame is kept and sent below.
        if self.loaded
            && self.compact == before.compact
            && let Some(on) = starbase_design::settings_view::compact_read()
        {
            self.compact = on;
        }
        // Card 142 slice 7b: so do the details bar, pages side by side and comments (view only:
        // the document is never touched); a change made this frame is kept and sent below.
        if self.loaded
            && self.view() == self.seen
            && let Some(word) = starbase_design::settings_view::read(FLAGS_KEY)
        {
            self.take_words(word.as_deref());
        }
        if !self.loaded {
            self.loaded = true;
            let old = store::get(FLAGS_KEY);
            self.compact = initial_compact(starbase_design::browser::load_compact(COMPACT_APP), old.as_deref());
            if old.as_deref().is_some_and(|v| v.contains("compact")) {
                // Move the old stored word to the shared key (it is no longer written to FLAGS_KEY):
                // this browser's only, never sent to the account unasked (card 142 slice 5b).
                starbase_design::browser::keep_compact_here(COMPACT_APP, self.compact);
            }
            // The account's once it answers (slice 7b), else this browser's.
            let word = starbase_design::settings_view::read(FLAGS_KEY).unwrap_or(old);
            self.take_words(word.as_deref());
        } else {
            if self.compact != before.compact {
                starbase_design::browser::save_compact(COMPACT_APP, self.compact);
            }
            if self.view() != self.seen {
                let comments = (self.comments != Comments::Expanded).then_some(self.comments.word());
                let pages = (self.pages != Pages::Auto).then_some(self.pages.word());
                let v =
                    [("words", self.words)].iter().filter(|(_, on)| *on).map(|(k, _)| *k).chain(pages).chain(comments).collect::<Vec<_>>().join(",");
                // To the account when it answers, else this browser (and the account as soon as
                // it answers: a click while the settings load is kept, card 142 slice 7b).
                if !starbase_design::settings_view::write(FLAGS_KEY, &v) {
                    store::set(FLAGS_KEY, &v);
                }
            }
        }
    }

    /// The switches that follow the account in `docs.flags` (compact mode is its own setting).
    fn view(&self) -> (bool, Pages, Comments) {
        (self.words, self.pages, self.comments)
    }

    /// The switches from their stored words (`None` = never chosen: details bar on, as many pages
    /// as fit, comments expanded).
    fn take_words(&mut self, v: Option<&str>) {
        // Details bar (card #238): on unless the old word count was stored off. Never stored = on.
        self.words = v.is_none_or(|v| v.contains("words"));
        self.pages = match v {
            Some(v) if v.contains("pages1") => Pages::One,
            Some(v) if v.contains("pages2") => Pages::Two,
            _ => Pages::Auto,
        };
        self.comments = v.map_or(Comments::Expanded, Comments::from_stored);
    }
}

use crate::server::{Link, Saved};
use crate::versions::Req;

/// Asks the title row to start renaming (File › Rename), for the next frame.
pub(crate) const RENAME: &str = "stardocs_rename";

/// Whether a ticked menu item is on: StarDocs' own settings (`stardocs.*`), suggesting
/// (`trackChanges`, kept in the document), or a field of WordCraft's `view.state`.
fn is_on(app: &mut WordApp, flags: &Flags, key: &str) -> bool {
    match key {
        "stardocs.words" => flags.words,
        "stardocs.synonyms" => crate::synonyms::is_on(),
        "stardocs.menus" => !flags.compact,
        k if crate::columns::count_of(k).is_some() => crate::columns::count_of(k).is_some_and(|n| crate::columns::is_on(app, n)),
        k if Pages::from_id(k).is_some() => Pages::from_id(k) == Some(flags.pages),
        k if Comments::from_id(k).is_some() => Comments::from_id(k) == Some(flags.comments),
        "stardocs.print" => app.run("view.state", json!({})).ok().is_some_and(|v| v["mode"] == "print"),
        "trackChanges" => app.session.doc.settings.track_changes,
        "para.spaceBefore" => selection_para(app).space_before > 0.0,
        "para.spaceAfter" => selection_para(app).space_after > 0.0,
        "para.keepNext" => selection_para(app).keep_next,
        "para.keepLines" => selection_para(app).keep_lines,
        "table.header" => header_row(app),
        "layout.firstPage" => wordcraft_engine::cmd::page::sect(&app.session).title_page,
        "layout.oddEven" => app.session.doc.settings.even_odd_headers,
        _ => app.run("view.state", json!({})).ok().and_then(|v| v.get(key).and_then(Value::as_bool)).unwrap_or(false),
    }
}

/// The caret paragraph's formatting, its style's included (what WordCraft's own buttons read).
pub(crate) fn selection_para(app: &WordApp) -> wordcraft_doc::resolve::ResolvedPara {
    wordcraft_engine::cmd::para::selection_para(&app.session)
}

/// Whether the caret's table row is a header row repeated on each page (Docs' pinned row).
fn header_row(app: &WordApp) -> bool {
    let focus = &app.session.sel.focus;
    focus.path.cell().and_then(|(t, r, _)| app.session.doc.table(focus.story, &t)?.rows.get(r).map(|row| row.props.header)).unwrap_or(false)
}

/// Whether the caret is in a numbered (not bulleted) list.
fn in_numbered_list(app: &WordApp) -> bool {
    selection_para(app)
        .numbering
        .filter(|n| n.num != 0)
        .and_then(|n| app.session.doc.numbering.level(n.num, n.level))
        .is_some_and(|l| l.format != wordcraft_doc::section::NumFormat::Bullet)
}

/// The engine command behind a menu row of ours, or behind OK in the window a row opens (card 631, 0b):
/// where that is refused (a document open for viewing or commenting), the row is grey too.
fn behind(id: &str) -> Option<&'static str> {
    Some(match id {
        "ui.dialog:pageSetup" => "layout.pageSetup",
        "ui.dialog:insertTable" => "insert.table",
        "ui.dialog:pageNumbers" => "layout.pageNumberFormat",
        "ui.dialog:bookmark" => "insert.bookmark",
        "stardocs.columns1" | "stardocs.columns2" | "stardocs.columns3" => "layout.columns",
        "stardocs.emoji" => "text.insert",
        "stardocs.useMyStyles" | "stardocs.resetStyles" => "styles.updateToMatch",
        _ => return None,
    })
}

/// Rows that change the file itself, by who somebody is (`changes`: they may edit it), not by the mode
/// chosen: whoever may only view or comment gets them grey.
pub(crate) fn for_editors(id: &str) -> bool {
    matches!(id, "stardocs.rename" | "stardocs.bin" | "stardocs.nameVersion")
}

/// Why this person can't change the document now: it is open for viewing, or only for comments.
fn refused(app: &WordApp, link: Option<&Link>) -> Option<&'static str> {
    let view = &app.session.view;
    if link.is_some_and(Link::view_only) || view.viewing {
        Some(crate::spelling_panel::CANT_CHANGE)
    } else if link.is_some_and(Link::comment_only) || view.commenting {
        Some(crate::spelling_panel::ONLY_COMMENT)
    } else {
        None
    }
}

/// [`greyed`], and what the person's own rights to the file leave out.
fn row_greyed(app: &WordApp, link: Option<&Link>, sharing: bool, id: &str) -> bool {
    greyed(app, id)
        || for_editors(id) && link.is_some_and(|l| l.view_only() || l.comment_only())
        || own_windows::of(id).is_some_and(|w| (w.file)(link, sharing))
}

/// Whether this person can share the document, for the header's button and File › Share (`sharing`: a share
/// is being saved). None: there is no sharing here.
fn may_share(link: Option<&Link>, sharing: bool) -> Option<bool> {
    link.map_or(Some(false), |l| {
        let opened = l.id().is_none() || !l.name().is_empty();
        share_state(opened, sharing, l.can_share(), l.view_only(), l.comment_only())
    })
}

/// [`may_share`] from what the document says of itself.
pub(crate) fn share_state(opened: bool, sharing: bool, sharing_here: bool, view_only: bool, comment_only: bool) -> Option<bool> {
    // Opening failed (or hasn't finished), or a share is being saved: greyed.
    if !opened || sharing {
        return Some(false);
    }
    // A document on this computer (the desktop program's local mode) has no Share. Viewers and commenters:
    // greyed with the note, never hidden (share_rule, James 2026-11-30).
    sharing_here.then(|| starbase_design::share_rule::enabled(view_only, comment_only, true))
}

/// File › Share: the header's window.
pub(crate) const SHARE_WINDOW: OwnWindow = OwnWindow {
    command: "stardocs.share",
    grey: |_| false,
    file: |link, sharing| may_share(link, sharing) != Some(true),
    is_open: |shell, _| shell.share.is_open(),
    covers: false,
    takes: None,
    open: |shell, app, ctx, link, _| match link {
        Some(l) if may_share(link, shell.share.waiting()) == Some(true) => shell.share.ask(app, l, ctx),
        Some(_) => {}
        None => app.status("Sharing needs a Starbase server"),
    },
};

/// Format › Bullets and numbering › List options › Restart numbering.
pub(crate) const RESTART_WINDOW: OwnWindow = OwnWindow {
    command: "stardocs.restartNumbering",
    grey: |app| app.session.why_disabled("para.numbering").is_some() || !in_numbered_list(app),
    file: |_, _| false,
    is_open: |shell, _| shell.restart.is_some(),
    covers: false,
    takes: None,
    open: |shell, _, _, _, _| {
        shell.restart = Some("1".into());
        shell.restart_focus = true;
    },
};

/// Help › About Starbase. WordCraft's own (its File page links to it, and so do its key tips) is never shown.
pub(crate) const ABOUT_WINDOW: OwnWindow = OwnWindow {
    command: "stardocs.about",
    grey: |_| false,
    file: |_, _| false,
    is_open: |_, ctx| starbase_design::about::is_open(ctx),
    covers: true,
    takes: Some(|d| matches!(d, wordcraft_ui_egui::dialogs::Dialog::About { .. }).then(|| json!({ "over": true }))),
    open: |_, _, ctx, _, p| {
        if p.get("over").is_some() { starbase_design::about::take_over(ctx) } else { starbase_design::about::open(ctx) }
    },
};

/// Whether a menu command is greyed out, as Docs greys what doesn't apply where the caret is:
/// WordCraft's own check (`why_disabled`: table commands outside a table, …), plus Docs' rules
/// that WordCraft only checks when the command runs.
pub fn greyed(app: &WordApp, id: &str) -> bool {
    if let Some(window) = own_windows::of(id) {
        return (window.grey)(app);
    }
    if behind(id).is_some_and(|c| app.session.why_disabled(c).is_some()) {
        return true;
    }
    match id {
        "table.merge" => wordcraft_engine::cmd::table::selected_cells(&app.session).len() < 2,
        "stardocs.useMyStyles" => !crate::mystyles::have_saved(),
        // It changes the text, so it is for those who may (card 621).
        "review.spelling" => app.session.view.viewing || app.session.view.commenting,
        // The browser's full screen is ours, not an engine command: the engine would grey it out.
        "view.fullScreen" => false,
        // Format › Image: WordCraft's crop mode, and the items it keys to a selected picture.
        "ui.crop" => !wordcraft_ui_egui::widgets::enabled(app, id),
        "ui.changePicture" | "view.altTextPane" => app.session.why_disabled("picture.reset").is_some(),
        _ if id.starts_with("stardocs.") || id.starts_with("ui.") => false,
        _ => app.session.why_disabled(id).is_some(),
    }
}

/// Docs' three modes (the mode box and View › Mode).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Editing,
    Suggesting,
    Viewing,
}

impl Mode {
    pub fn of(app: &WordApp) -> Mode {
        if app.session.view.viewing {
            Mode::Viewing
        } else if app.session.doc.settings.track_changes {
            Mode::Suggesting
        } else {
            Mode::Editing
        }
    }
}

/// Switches mode. Editing or suggesting is WordCraft's track changes; Viewing is its read-only
/// state for this session (`view.viewing`, fork change StarDocs 0005, never saved in the
/// document), showing the text with the open suggestions accepted. Who may only read the document
/// gets [`read_only`] instead.
pub fn set_mode(app: &mut WordApp, mode: Mode) {
    let viewing = mode == Mode::Viewing;
    if app.session.view.viewing != viewing {
        run(app, "view.viewing", json!({ "value": viewing }));
        run(app, "review.markup", json!({ "value": if viewing { "noMarkup" } else { "all" } }));
    }
    let suggesting = mode == Mode::Suggesting;
    if !viewing && app.session.doc.settings.track_changes != suggesting {
        run(app, "review.trackChanges", json!({ "value": suggesting }));
    }
}

/// One frame of a document this person may only read: Viewing, with the open suggestions as marks
/// (an older version, shown without them, may have been on the page before this frame).
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the server link's, browser and tests only"))]
pub(crate) fn read_only(app: &mut WordApp) {
    hold(app);
    if !app.session.view.show_markup {
        run(app, "review.markup", json!({ "value": "all" }));
    }
}

/// Read-only while the document's folder is being moved, with the suggestions shown as they were:
/// nothing on the page jumps for those seconds.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the server link's, browser and tests only"))]
pub(crate) fn hold(app: &mut WordApp) {
    if !app.session.view.viewing {
        run(app, "view.viewing", json!({ "value": true }));
    }
}

/// The version history shows the document read-only: the mode to go back to when it closes (from
/// the one `kept` so far), and the mode to switch to now. While the page is held (`held`: the file is
/// still being read, or its folder is being moved) its Viewing is not the reader's own, so it is not kept.
pub(crate) fn history_mode(open: bool, kept: Option<Mode>, now: Mode, held: bool) -> (Option<Mode>, Option<Mode>) {
    match (open, kept) {
        (true, None) if held => (None, (now != Mode::Viewing).then_some(Mode::Viewing)),
        (true, None) => (Some(now), Some(Mode::Viewing)),
        (true, Some(_)) => (kept, (now != Mode::Viewing).then_some(Mode::Viewing)),
        (false, mode) => (None, mode),
    }
}

/// While the document's folder is being moved it is read-only. Which mode to switch to, for a move
/// that begins and ends and for a page that was held (`was_held`: the file was not on it).
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the server link's, browser and tests only"))]
#[derive(Default)]
pub(crate) struct MoveHold {
    applied: bool,
    /// The Viewing on screen during the move is the person's own choice.
    own_viewing: bool,
}

#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the server link's, browser and tests only"))]
impl MoveHold {
    /// One frame: `now` is the mode on screen, `tracking` the document's own switch, which nothing
    /// here changes: who was editing or suggesting goes on with what the document says.
    pub(crate) fn frame(&mut self, moving: bool, was_held: bool, now: Mode, tracking: bool) -> Option<Mode> {
        let before = std::mem::replace(&mut self.applied, moving);
        if moving {
            // A held page is in Viewing too, and that isn't the person's either.
            self.own_viewing = now == Mode::Viewing && !was_held && (self.own_viewing || !before);
            return (now != Mode::Viewing).then_some(Mode::Viewing);
        }
        let ended = before && !std::mem::take(&mut self.own_viewing);
        (ended || was_held).then_some(if tracking { Mode::Suggesting } else { Mode::Editing })
    }
}

/// StarDocs' own menu commands, which [`run_menu`] handles itself: every `stardocs.*` row there is.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the test hook's, browser and tests only"))]
pub(crate) fn is_own(id: &str) -> bool {
    fn has(items: &[Item], id: &str) -> bool {
        items.iter().any(|item| match item {
            Cmd(_, own, ..) | Toggle(_, own, ..) | Flip(_, _, own, _) | Choice(_, own, _) => *own == id,
            Sub(_, sub) => has(sub, id),
            Sep | TableGrid | CustomSpacing => false,
        })
    }
    id.starts_with("stardocs.") && MENUS.iter().any(|(_, items)| has(items, id))
}

/// Menu commands: a few mean something else when the Starbase server keeps the document.
fn run_menu(app: &mut WordApp, ctx: &egui::Context, flags: &mut Flags, link: Option<&Link>, id: &str, p: Value) {
    if let Some(window) = own_windows::of(id) {
        flags.asked = Some((window.command, p));
        return;
    }
    match (id, link) {
        ("stardocs.words", _) => flags.words = !flags.words,
        ("stardocs.synonyms", _) => crate::synonyms::set_on(!crate::synonyms::is_on()),
        ("stardocs.compact", _) => flags.compact = !flags.compact,
        (id, _) if Pages::from_id(id).is_some() => {
            flags.pages = Pages::from_id(id).unwrap_or_default();
            flags.pages.choose(app);
        }
        // Given to WordCraft by `Shell::settle_comments` on the next frame.
        (id, _) if Comments::from_id(id).is_some() => flags.comments = Comments::from_id(id).unwrap_or_default(),
        // WordCraft's own opens its search in the title bar, which Docs hasn't got.
        ("tools.search", _) => flags.search = true,
        (crate::characters::EMOJI_COMMAND, _) => flags.characters = Some(Half::Emoji),
        (id, _) if crate::columns::count_of(id).is_some() => match crate::columns::count_of(id).and_then(|n| crate::columns::pick(app, n)) {
            Some(p) => run(app, "layout.columns", p),
            None => app.canvas.want_focus = true,
        },
        // Whoever can't change the text gets Find alone, as Ctrl+F: Replace would only fail.
        ("ui.dialog:replace", _) if app.session.why_disabled("edit.replaceAll").is_some() => run(app, "edit.find", json!({})),
        (crate::characters::COMMAND, _) => flags.characters = Some(Half::Characters),
        ("stardocs.versionHistory", _) => flags.history = true,
        ("stardocs.nameVersion", _) => flags.name_version = true,
        ("stardocs.saveMyStyles", _) => crate::mystyles::save(app, ctx),
        (crate::styles_panel::COMMAND, _) => crate::styles_panel::ask(ctx),
        ("stardocs.useMyStyles", _) => crate::mystyles::use_saved(app, ctx),
        ("stardocs.resetStyles", _) => crate::mystyles::reset(app),
        // Someone who may only view the document stays in Viewing.
        ("stardocs.editing" | "stardocs.suggesting", Some(link)) if link.view_only() => app.status(crate::spelling_panel::CANT_CHANGE),
        ("stardocs.editing" | "stardocs.suggesting", Some(link)) if link.comment_only() => {
            app.status(crate::spelling_panel::ONLY_COMMENT);
        }
        ("stardocs.editing", _) => set_mode(app, Mode::Editing),
        ("stardocs.suggesting", _) => set_mode(app, Mode::Suggesting),
        ("stardocs.viewing", _) => set_mode(app, Mode::Viewing),
        ("stardocs.download", Some(link)) => {
            link.download_next();
            run(app, "file.save", json!({}));
        }
        ("stardocs.download", None) => run(app, "file.save", json!({})),
        ("stardocs.downloadAs", _) => {
            let ext = p.get("ext").and_then(Value::as_str).unwrap_or("odt");
            if let Err(e) = crate::download::download_as(app, link, ext, "") {
                log::warn!("download .{ext}: {e}");
                app.status(e);
            }
        }
        ("stardocs.rename", Some(_)) => {
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique(RENAME), true));
        }
        ("stardocs.rename", None) => run(app, "ui.dialog:renameDocument", json!({})),
        // To the Bin, then Drive (the shared call Sheets uses too).
        ("stardocs.bin", Some(link)) => link.move_to_bin(app),
        ("stardocs.bin", None) => app.status("Move to bin needs a Starbase server"),
        // File › New document: the shared New popup in the browser (card 293 S8); the desktop
        // program keeps its own New.
        ("file.new", Some(_)) => flags.new_here = true,
        ("file.new", None) => {
            run(app, "file.new", p);
            let mut doc = app.session.doc.clone();
            docs_defaults(&mut doc);
            app.session.set_document(doc);
        }
        ("file.open", Some(link)) => link.home(),
        ("stardocs.saveTemplate", Some(_)) => flags.save_template = true,
        ("stardocs.saveTemplate", None) => app.status(crate::template::NO_SERVER),
        // File › Make a copy: the server's copy (or, on this computer, the file's) in a new tab or
        // window; without either, a download of the copy.
        ("stardocs.makeCopy", Some(link)) => link.make_copy(app),
        ("stardocs.makeCopy", None) => match crate::download::download_as(app, None, "docx", "Copy of ") {
            Ok(name) => app.status(format!("Downloaded \"{name}\"")),
            Err(e) => app.status(format!("Couldn't make a copy: {e}")),
        },
        _ => run(app, id, p),
    }
}

/// A new blank document: Docs' look ([`docs_look`]), then my default styles if saved
/// (Format › Paragraph styles › Options, `mystyles.rs`).
pub fn docs_defaults(doc: &mut wordcraft_doc::Document) {
    docs_look(doc);
    crate::mystyles::apply_saved(doc);
}

/// The look of a new blank document: the shared default font ([`starbase_design::DEFAULT_FONT`],
/// Roboto; card 143), 12 pt body text (card 567; it was 11), and the same font for the headings too. The
/// margins are 2 cm all round on A4, as on the server's blank document (card 630), and 1 inch on Letter.
pub fn docs_look(doc: &mut wordcraft_doc::Document) {
    use wordcraft_doc::styles::{BODY_FONT, HEADING_FONT};
    const FONT: &str = starbase_design::DEFAULT_FONT;
    let styles = std::sync::Arc::make_mut(&mut doc.styles);
    styles.default_chr.font = Some(FONT.into());
    styles.default_chr.size = Some(12.0);
    // Headings 1 to 6 (card 567: they were 20, 16, 14, 12, 12, 12, so 4 to 6 were as big as the text).
    for (id, size) in [("Heading1", 22.0), ("Heading2", 18.0), ("Heading3", 16.0), ("Heading4", 14.0), ("Heading5", 13.0), ("Heading6", 12.0)] {
        if let Some(st) = styles.get_mut(id) {
            st.chr.size = Some(size);
        }
    }
    for st in &mut styles.styles {
        if matches!(st.chr.font.as_deref(), Some(BODY_FONT | HEADING_FONT)) {
            st.chr.font = Some(FONT.into());
        }
    }
    let s = &mut doc.last_section;
    let a4 = wordcraft_geom::paper_name(s.page_w, s.page_h) == Some("A4");
    let m = if a4 { 2.0 * 72.0 / 2.54 } else { 72.0 };
    (s.margin_top, s.margin_bottom, s.margin_left, s.margin_right) = (m, m, m, m);
}

/// `items` without Read aloud (and the line above it) where it isn't offered: the browser.
fn offered<'a>(app: &WordApp, items: &'a [Item]) -> &'a [Item] {
    match items {
        [rest @ .., Sep, Cmd(_, "review.readAloud", ..)] if !app.offers_read_aloud => rest,
        _ => items,
    }
}

/// Every menu command as (menu path, id, parameters, keys), in menu order, for the command search.
pub(crate) fn menu_commands(app: &WordApp) -> Vec<(String, &'static str, &'static str, &'static str)> {
    fn walk(items: &[Item], path: &str, out: &mut Vec<(String, &'static str, &'static str, &'static str)>) {
        for item in items {
            match item {
                Cmd(label, id, p, keys) => out.push((format!("{path} › {label}"), id, p, keys)),
                Toggle(label, id, _, keys) => out.push((format!("{path} › {label}"), id, NO, keys)),
                Flip(off, _, id, _) => out.push((format!("{path} › {off}"), id, NO, "")),
                Choice(label, id, p) => out.push((format!("{path} › {label}"), id, p, "")),
                Sub(label, sub) => walk(sub, &format!("{path} › {label}"), out),
                Sep | TableGrid | CustomSpacing => {}
            }
        }
    }
    let mut out = Vec::new();
    for (menu, items) in MENUS {
        walk(offered(app, items), menu, &mut out);
    }
    out
}

#[cfg(test)]
pub(crate) fn menu_paths(app: &WordApp) -> Vec<String> {
    menu_commands(app).into_iter().map(|c| c.0).collect()
}

/// The menu commands as (menu path, id, parameters), for tests.
#[cfg(test)]
pub(crate) fn menu_rows(app: &WordApp) -> Vec<(String, &'static str, &'static str)> {
    menu_commands(app).into_iter().map(|(label, id, params, _)| (label, id, params)).collect()
}

fn cmdsearch_state(ctx: &egui::Context) -> Value {
    let s = starbase_cmdsearch::last_state(ctx);
    json!({ "open": s.open, "mode": s.mode, "query": s.query, "pick": s.pick, "results": s.results, "hints": s.hints, "recents": s.recents })
}

fn palette_card() -> egui::Color32 {
    crate::theme::palette().card
}

fn params(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| json!({}))
}

/// With exactly one object (picture, shape, chart, drawing) selected, puts the caret at the end
/// of its paragraph, so a page break typed next goes after the object instead of replacing it.
pub fn caret_off_object(app: &mut WordApp) {
    let (a, b) = app.session.sel.ordered();
    if a.story != b.story || a.path != b.path || b.off != a.off + wordcraft_doc::para::OBJ.len_utf8() {
        return;
    }
    let Some(para) = app.session.doc.para_at(&a) else { return };
    if para.object_at(a.off).is_none() {
        return;
    }
    let end = wordcraft_doc::Pos { off: para.len(), ..a.clone() };
    if let Err(e) = app.run("caret.set", json!({ "pos": end })) {
        log::warn!("caret.set: {e}");
    }
}

/// Card 366: Docs hides WordCraft's status line, so the notes a paste leaves there (a table cut to
/// the editor's 63 columns, [`wordcraft_ui_egui::CUT_COLUMNS_NOTE`]; a copy too big for its formatting) is taken from it here, once, for
/// the title row's notice (`Link::news`). Nothing else on the status line is forwarded.
pub fn take_paste_note(app: &mut WordApp) -> Option<String> {
    if let Some(note) = crate::pasting::take_note() {
        return Some(note);
    }
    match &app.status_msg {
        Some((m, _)) if m == wordcraft_ui_egui::CUT_COLUMNS_NOTE => app.status_msg.take().map(|(m, _)| m),
        _ => None,
    }
}

/// Runs a command; a refusal goes to the app's status line instead of vanishing.
pub fn run(app: &mut WordApp, id: &str, p: Value) {
    if matches!(id, "insert.pageBreak" | "text.pageBreak") {
        caret_off_object(app);
    }
    if matches!(id, "edit.copy" | "edit.cut") {
        crate::pasting::copied();
    }
    if id == "view.fullScreen" {
        // The browser's own full screen for the whole page (the engine has no such command).
        starbase_design::browser::toggle_fullscreen();
        return;
    }
    let r = match id.strip_prefix("ui.dialog:") {
        Some(name) => app.run("ui.dialog", json!({ "name": name })),
        None => app.run(id, p),
    };
    if let Err(e) = r {
        log::warn!("{id}: {e}");
        app.status(e);
    }
    // A click on our toolbar or menus leaves the page without the keyboard (WordCraft gives it
    // back only after clicks on its own chrome): hand it back, unless a dialog took over.
    if app.dialog.is_none() && !id.starts_with("ui.dialog") {
        app.canvas.want_focus = true;
    }
}

/// What the toolbar shows about the selection.
#[derive(Default, Clone)]
pub(crate) struct Current {
    /// The selection's font as the document names it; blank when it mixes fonts.
    font: String,
    /// The face it is drawn in when that font isn't available.
    shown_as: Option<String>,
    /// Points; 0 when the selection mixes sizes.
    pub(crate) size: f64,
    /// The caret paragraph's style name, as the style box shows it; blank when the selection mixes styles.
    style: String,
    bold: bool,
    italic: bool,
    underline: bool,
    zoom: f64,
}

/// A style's name as the style box shows it: Google Docs' wording for the styles it lists
/// ("Normal" is "Normal text"; Word files name headings "heading 1"), others as they are.
fn style_label(name: &str) -> String {
    STYLES.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)).map_or(name, |(label, _)| label).to_string()
}

/// Everything `format.state` reads: the document, its revision, the selection, formatting picked at
/// a collapsed caret, and the fonts installed (a font arriving changes the face a font is shown in).
#[derive(PartialEq)]
struct FormatKey {
    document: u64,
    rev: u64,
    sel: wordcraft_engine::Selection,
    pending: Option<String>,
    fonts: u64,
}

/// The toolbar's reading of the selection (card 342: it used to run `format.state` and `view.state`,
/// two JSON round trips, every frame), kept until one of [`FormatKey`]'s inputs changes.
#[derive(Default)]
pub(crate) struct FormatCache {
    key: Option<FormatKey>,
    cur: Current,
    /// How many times it was rebuilt (tests read it).
    pub(crate) builds: u32,
}

impl FormatCache {
    pub(crate) fn current(&mut self, app: &mut WordApp) -> Current {
        let s = &app.session;
        let key = FormatKey {
            document: s.document_id(),
            rev: s.rev(),
            sel: s.sel.clone(),
            pending: s.pending.as_ref().map(|p| format!("{p:?}")),
            fonts: crate::bundled_fonts::epoch(),
        };
        if self.key.as_ref() != Some(&key) {
            self.cur = read_current(app);
            self.builds += 1;
            // Read again after the call: a read that bumped the revision would be rebuilt every frame.
            let s = &app.session;
            self.key = Some(FormatKey { rev: s.rev(), ..key });
        }
        // The zoom is read as it is (a plain field), so a zoom change shows at once.
        Current { zoom: f64::from(app.session.view.zoom), ..self.cur.clone() }
    }
}

pub(crate) fn read_current(app: &mut WordApp) -> Current {
    let f = app.run("format.state", json!({})).unwrap_or_default();
    let on = |k: &str| f.get(k).and_then(Value::as_bool).unwrap_or(false);
    Current {
        // `format.state` gives null for a font or size the selection mixes.
        font: f.get("font").and_then(Value::as_str).unwrap_or("").to_string(),
        shown_as: f.get("fontShownAs").and_then(Value::as_str).map(str::to_string),
        size: f.get("size").and_then(Value::as_f64).unwrap_or(0.0),
        // Paragraphs of different styles selected (null): an empty box, as Google Docs shows.
        style: match f.get("styleName").or_else(|| f.get("style")) {
            Some(Value::Null) => String::new(),
            v => style_label(v.and_then(Value::as_str).unwrap_or("Normal")),
        },
        bold: on("bold"),
        italic: on("italic"),
        underline: f.get("underline").is_some_and(|u| u.as_bool().unwrap_or(!u.is_null() && u != "none")),
        zoom: 1.0,
    }
}

/// File > Print is open: the only one of the engine's File pages in our program (`print-page-only`).
pub(crate) fn printing(app: &WordApp) -> bool {
    app.ui.backstage && app.ui.backstage_page == "print"
}

/// The files dropped on the window since the last frame; none while Print covers the document, where a
/// drop would change it out of sight.
pub fn take_drops(app: &WordApp, ctx: &egui::Context) -> Vec<egui::DroppedFileHandle> {
    let dropped = ctx.input_mut(|i| std::mem::take(&mut i.raw.dropped_files));
    if printing(app) { Vec::new() } else { dropped }
}

/// A copy that wasn't made, on the message bar: the engine says it in its status bar, which Docs hides.
pub fn say_copy_failed(ctx: &egui::Context, why: &str) {
    // What the browser threw is for the log, not for reading.
    let why = why.split(": JsValue(").next().unwrap_or(why);
    let text = if why.starts_with("Couldn't") { why.to_string() } else { format!("Couldn't save the copy: {why}") };
    starbase_design::ui::message_bar::say(ctx, "copy-failed", &text, None);
}

/// What the page is, for [`save_kind`].
#[derive(Clone, Copy, Default)]
struct PageIs {
    view_only: bool,
    comment_only: bool,
    /// Changed since the last save was made from it.
    dirty: bool,
    /// Never saved.
    new: bool,
    opening: bool,
}

/// Where saving stands, and the server's own words when it couldn't save.
fn save_kind(saved: &Saved, facts: &Facts, page: PageIs) -> (Kind, String) {
    let kind = match saved {
        _ if facts.gone => Kind::Gone,
        _ if page.view_only => Kind::ViewOnly,
        Saved::Failed(why) => return facts.failed(why),
        // Until this one is answered too: it may hang.
        Saved::Saving if facts.foreign() => return facts.failed(""),
        Saved::Saving => Kind::Saving,
        Saved::Offline => Kind::Offline,
        _ if page.dirty => Kind::Unsaved,
        Saved::Done | Saved::Nothing if page.comment_only => Kind::CommentOnly,
        Saved::Nothing if page.new => Kind::New,
        Saved::Nothing if page.opening => Kind::Opening,
        Saved::Done | Saved::Nothing => Kind::Saved,
    };
    (kind, String::new())
}

#[cfg(test)]
#[path = "saved_message_tests.rs"]
mod saved_message_tests;

impl Shell {
    /// Forget the details bar count, so the next frame recounts at once (tests skip the debounce).
    #[cfg(test)]
    pub(crate) fn reset_word_count(&mut self) {
        self.word_count = Default::default();
    }

    /// What the window shows, as JSON, for tests and AI agents (the test hook, `testhook.rs`):
    /// filled in by the lead; keys are stable names, values plain JSON.
    /// Runs one of StarDocs' own commands (`stardocs.*`, as the menus do) for the test hook.
    /// `stardocs.rename` takes `{"name": …}` and renames at once; `stardocs.share` opens the
    /// Share dialog; `stardocs.customColour` opens the Custom colour dialog.
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the test hook's, browser and tests only"))]
    pub fn test_command(&mut self, app: &mut WordApp, link: Option<&Link>, id: &str, params: Value) -> Result<Value, String> {
        let ctx = self.ctx.clone().ok_or("the window hasn't been drawn yet")?;
        match (id, link) {
            ("stardocs.rename", Some(link)) if params.get("name").is_some() => {
                let name = params["name"].as_str().ok_or("name must be text")?;
                link.rename(name);
            }
            ("stardocs.share", Some(link)) => self.share.ask(app, link, &ctx),
            ("stardocs.share", None) => return Err("sharing needs a Starbase server document".into()),
            ("stardocs.customColour", _) => self.custom = Some(BLUE),
            _ if is_own(id) => run_menu(app, &ctx, &mut self.flags, link, id, params),
            _ => return Err(format!("{id}: not a Starbase Docs command")),
        }
        ctx.request_repaint();
        Ok(json!(true))
    }

    /// The facts for the text beside the name.
    fn save_info(app: &WordApp, link: &Link) -> Info {
        let local = link.saved_text().contains("this computer");
        let facts = link.facts();
        let page = PageIs {
            view_only: link.view_only(),
            comment_only: link.comment_only(),
            dirty: app.session.dirty,
            new: !local && link.id().is_none(),
            opening: !local && link.name().is_empty(),
        };
        let (kind, said) = save_kind(&link.saved(), &facts, page);
        let not_open = kind == Kind::ViewOnly && link.not_open();
        let back = if not_open { Some(starbase_design::saved::NOT_OPEN) } else { facts.back() };
        let why = back.map(str::to_string).or_else(|| link.view_reason()).filter(|_| kind == Kind::ViewOnly).unwrap_or_default();
        Info {
            kind,
            said,
            why,
            keeping: (kind == Kind::Offline).then(|| link.keeping(app.session.dirty)).flatten(),
            retry: link.can_retry(),
            local,
            history: !local && kind != Kind::New,
            last: facts.last,
        }
    }

    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the test hook's, browser and tests only"))]
    pub fn test_state(&mut self, app: &mut WordApp, link: Option<&Link>) -> Value {
        let cur = self.fmt.current(app);
        let saved = link.map(|l| match l.saved() {
            Saved::Nothing => "nothing".to_string(),
            Saved::Saving => "saving".to_string(),
            Saved::Done => "saved".to_string(),
            Saved::Offline => "offline".to_string(),
            Saved::Failed(why) => format!("failed: {why}"),
        });
        // Card 353: the Navigation pane's search marks (live), how many matches, how many marks the
        // last frame painted, and how many searches it has run. Its own json! (the big one below is
        // at the macro recursion limit).
        let find = json!({
            "live": app.session.find.live,
            "query": app.session.find.query,
            "count": app.session.find.results.len(),
            "current": app.session.find.current,
            "painted": app.canvas.find_painted,
            "searches": app.session.find.searches,
            "painted_current": app.canvas.find_painted_current,
            "rects": app.canvas.find_rects.iter().map(|(k, r)| json!({"kind": k, "rect": r})).collect::<Vec<_>>(),
        });
        let mut state = json!({
            "title": link.map(Link::name),
            "saved": saved,
            "notice": link.and_then(Link::notice),
            // Card 174: the offline bar and the unsent-changes question (targets save:unsent-*).
            "offlineBar": link.and_then(|l| l.offline_words(app.session.dirty)),
            "unsent": link.and_then(Link::unsent_words),
            "saveIcon": link.map(|l| Self::save_info(app, l).kind.word()),
            "bar": self.bar.map(|(k, w)| json!({"save": k, "word": w})),
            "header": self.header.as_ref().map(|(chip, more, shown, all, gap)| json!({"chip": chip, "more": more, "menus_shown": shown, "menus": all, "gap": gap})),
            "viewOnly": link.is_some_and(Link::view_only),
            // The line the save icon's hover card gives for a read-only file in a shared drive.
            "viewReason": link.and_then(Link::view_reason),
            "commentOnly": link.is_some_and(Link::comment_only),
            "mode": match Mode::of(app) {
                _ if link.is_some_and(Link::view_only) => "viewing",
                Mode::Viewing => "viewing",
                _ if app.session.view.commenting => "commenting",
                Mode::Suggesting => "suggesting",
                Mode::Editing => "editing",
            },
            "compact": self.flags.compact,
            // The command search (Alt+/), at the top as Sheets reports it.
            "cmdsearch": self.ctx.as_ref().map_or(Value::Null, cmdsearch_state),
            "fullscreen": starbase_design::browser::is_fullscreen(),
            "wordCountShown": self.flags.words,
            "detailsBar": { "recountMs": self.word_count.last_recount_ms, "countNotes": app.session.prefs.count_notes, "unit": format!("{:?}", app.ui.status_count), "language": crate::wordcount::caret_checked(app).code(), "spelling": crate::wordcount::caret_checked(app).line() },
            "pagesSideBySide": self.flags.pages.word(),
            "commentsMode": self.flags.comments.word(),
            "commentsPaneOpen": app.session.view.comments_pane,
            // The shared Version history panel's state (card 151), as in every app.
            "history": self.history.snapshot(),
            "spelling": self.spelling.state(app),
            "styles": self.styles.state(app),
            "link": self.link_window.state(),
            "details": self.details.state(),
            "withoutNames": self.without_names.state(),
            "commentsPanel": {
                "open": self.comments_side.0,
                "width": self.comments_side.1,
                "pushed": self.comments_side.2,
            },
            "pageCols": app.canvas.cols,
            "canvasRect": app.canvas.canvas_rect.map(|r| [r.min.x, r.min.y, r.width(), r.height()]),
            "pageRects": app.canvas.page_rects.iter().map(|r| [r.min.x, r.min.y, r.width(), r.height()]).collect::<Vec<_>>(),
            "renaming": self.renaming,
            "dialogs": {
                "share": self.share.is_open(),
                "shareDialog": self.share.state(),
                "shareNotice": self.share.notice_state(),
                "versionHistory": self.history.open,
                "nameVersion": self.history.naming(),
                "shortcuts": self.shortcuts.open,
                "settings": self.settings.is_open(),
                "borders": self.borders.state(),
                "pageSetup": self.page_setup.state(),
                "cmdsearch": self.ctx.as_ref().map_or(Value::Null, cmdsearch_state),
                "about": self.ctx.as_ref().is_some_and(starbase_design::about::is_open),
                "customColour": self.custom.is_some(),
                "restartNumbering": self.restart.is_some(),
                "wordcraft": app.dialog.is_some(),
            },
            "toolbar": {
                "font": cur.font, "fontShownAs": cur.shown_as, "size": cur.size, "style": cur.style,
                "bold": cur.bold, "italic": cur.italic, "underline": cur.underline, "zoom": cur.zoom,
                "painting": app.session.painter.is_some(),
                "pictureTools": self.picture_shown,
                "groupsInMoreMenu": self.in_more,
                "groupRoom": self.room,
                "rightEndWidth": self.right_end,
            },
            "fontsListed": self.fonts.as_ref().map_or(0, Vec::len),
            "fontMenu": self.fonts.clone().unwrap_or_default(),
            "versions": {
                "listed": self.history.list.as_ref().map(Vec::len),
                "selected": self.history.open.then(|| self.history.selected.clone()),
                "panel": self.history.snapshot(),
                "rows": self.history.rows().iter().map(|r| serde_json::json!({"who": r.who, "line": r.second_line(), "time": r.time})).collect::<Vec<_>>(),
                "error": self.history.error,
                "previewing": link.is_some_and(Link::previewing),
            },
        });
        // On its own: json! can take no more lines above.
        state["dialogs"]["wordCount"] = json!(self.word_count.is_open());
        state["dialogs"]["columns"] = self.columns.state();
        state["dialogs"]["paragraph"] = self.paragraph.state(app);
        state["filePage"] = json!(app.ui.backstage.then(|| app.ui.backstage_page.clone()));
        state["find"] = find;
        // Card 418: "live" (the file), "older", "returning" or "not opened".
        state["page"] = json!(link.map(Link::page_word));
        state
    }

    /// Draws the title row, menus and toolbar above the page. Call before `WordApp::ui`.
    /// Opens the New popup for a document, saving in `folder` (the open file's folder); `root` is
    /// the signed-in person's own folder.
    pub(crate) fn open_new(&mut self, folder: &str, root: &str) {
        use starbase_design::ui::new_dialog::NewKind;
        let token = new_token();
        self.new_popup = Some(starbase_design::ui::editor_new::EditorNew::open(NewKind::Document, folder, root, &token));
    }

    /// File › Save as template, or (`from_it`) a new document from the open template: `file` is its id and name.
    pub(crate) fn open_template(&mut self, folder: &str, root: &str, file: (&str, &str), from_it: bool) {
        use starbase_design::ui::editor_new::EditorNew;
        let (id, name) = file;
        let token = new_token();
        self.new_popup =
            Some(if from_it { EditorNew::from_template(root, &token, id, name) } else { EditorNew::save_template(folder, root, &token, id, name) });
    }

    /// The strip above an open template.
    fn template_strip(&mut self, ui: &mut Ui, link: Option<&Link>) {
        let Some(link) = link.filter(|l| !l.previewing()) else { return };
        let Some(words) = crate::template::strip_words(&link.name(), link.view_only(), link.comment_only()) else { return };
        ui.add_space(6.0);
        let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
        let (at, clicked) = starbase_design::ui::notice_strip_button(ui, look, crate::icons::icon("description"), words, crate::template::FROM_IT);
        target(ui.ctx(), "template:from-it", at);
        self.flags.from_template |= clicked;
    }

    /// The file is made. If the browser blocked its tab, the "Made … Open" bar offers it (card 293, test 30).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "only the browser makes the file; tests call it"))]
    pub(crate) fn new_made(&mut self, ctx: &egui::Context, id: &str, name: &str, opened: bool) {
        if !opened {
            starbase_design::ui::editor_new::say_made(ctx, name);
            self.made_id = Some(id.to_string());
        }
    }

    /// The New popup, each frame while it is open; Create goes to the server link (browser only).
    #[cfg_attr(not(target_arch = "wasm32"), allow(unused_variables, reason = "only the browser has a server to ask"))]
    fn new_popup_ui(&mut self, app: &mut WordApp, ctx: &egui::Context, link: Option<&Link>) {
        use starbase_design::ui::editor_new::{EditorListing, EditorOut};
        #[cfg(target_arch = "wasm32")]
        if starbase_design::ui::editor_new::made_open_clicked(ctx)
            && let (Some(link), Some(id)) = (link, self.made_id.take())
        {
            link.open_file_tab(&id);
        }
        let Some(mut n) = self.new_popup.take() else { return };
        // Opened from the strip, the page would take the keyboard back from the name (as after any click on the bars).
        app.canvas.want_focus = false;
        app.canvas.focused = false;
        #[cfg(target_arch = "wasm32")]
        let (folders, files) = link.map(Link::new_listing).unwrap_or_default();
        #[cfg(not(target_arch = "wasm32"))]
        let (folders, files): (Vec<String>, Vec<(String, String)>) = (Vec::new(), Vec::new());
        #[cfg(target_arch = "wasm32")]
        if let Some(own) = link.and_then(Link::own_templates) {
            n.offer(&own);
        }
        let l = EditorListing { folders: &folders, files: &files };
        let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
        let out = n.show(ctx, look, &|name, _| crate::icons::icon(name), &l);
        for (name, rect) in &n.targets {
            target(ctx, name, *rect);
        }
        match out {
            EditorOut::Cancel => {
                #[cfg(target_arch = "wasm32")]
                link.map(Link::forget_make);
                return;
            }
            #[cfg_attr(not(target_arch = "wasm32"), allow(unused_variables, reason = "only the browser makes the file"))]
            EditorOut::Create(ask) =>
            {
                #[cfg(target_arch = "wasm32")]
                if let Some(link) = link {
                    link.create_new(app, ask, n.state.purpose != starbase_design::ui::new_dialog::Purpose::New);
                }
            }
            EditorOut::Nothing => {}
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(link) = link
            && !n.state.creating()
            && link.forget_make()
        {
            // The popup gave up while the document was still being saved: nothing was sent, nothing will be.
            n.not_sent();
            ctx.request_repaint();
        }
        #[cfg(target_arch = "wasm32")]
        if let Some((token, r)) = link.and_then(Link::take_new_result)
            && n.answers(&token)
        {
            match r {
                Ok((_, name, _)) if matches!(n.state.purpose, starbase_design::ui::new_dialog::Purpose::SaveTemplate { .. }) => {
                    crate::template::made(ctx, &name);
                    return;
                }
                Ok((id, name, opened)) => {
                    self.new_made(ctx, &id, &name, opened);
                    return;
                }
                Err(words) => n.failed(&words),
            }
        }
        self.new_popup = Some(n);
    }

    pub fn ui(&mut self, app: &mut WordApp, ui: &mut Ui, link: Option<&Link>) {
        crate::theme::page_colour(app);
        self.ctx = Some(ui.ctx().clone());
        #[cfg(not(target_arch = "wasm32"))]
        crate::theme::keep_light(app);
        crate::theme::install(ui.ctx());
        self.flags.sharing = self.share.waiting();
        let before = self.flags.clone();
        if !self.flags.loaded {
            // Docs has no floating mini toolbar over selected text.
            app.ui.mini_toolbar = false;
            // F11 = View > Full screen.
            starbase_design::browser::install_f11();
            // A selected picture's right-click menu: Format › Image's items.
            app.set_picture_menu(Some(picture_menu));
            // Every right-click menu with the shared menu rows, as Sheets' (StarDocs 0021).
            app.set_menu_look(Some(MENU_LOOK));
            // Menu Paste by the Paste standard (pasting.rs, crate starbase-clipboard).
            app.set_menu_paste(Some(crate::pasting::menu_paste));
            // The Find pane's "n of N" and arrows are the row Sheets' find bar draws (card 353 C).
            app.set_find_stepper(Some(crate::find_row::find_row));
            // Word count as Google Docs counts it: no footnotes or text boxes (card #238, James 2026-12-04).
            // The Word count window's tick box can still turn them on for this visit.
            app.session.prefs.count_notes = false;
        }
        self.flags.sync(&before);
        self.settle_comments(app);
        if self.table_refusal.frame(app, ui.ctx()) {
            // As the menu's Editing, which knows who may.
            run_menu(app, ui.ctx(), &mut self.flags, link, "stardocs.editing", json!({}));
            app.canvas.want_focus = true;
        }
        crate::pasting::frame(app, ui.ctx());
        self.synonyms.before(app, ui.ctx());
        crate::own_word_menu::before(app, ui.ctx());
        crate::words::from_text(ui.ctx());
        crate::borders::install(&mut app.session);
        self.take_dialogs(app, ui.ctx(), link);
        // Special characters goes when a dialog or the version history opens.
        let busy = self.window_over(ui.ctx());
        self.characters.follow(app, ui.ctx(), busy || self.palette.is_open(), self.spelling.has_keyboard());
        // Print takes the whole window, with its own way back: no toolbar, menus, keys or panels
        // that would change a document nobody can see at that moment (card 540).
        if let Some(why) = app.copy_failed.take() {
            say_copy_failed(ui.ctx(), &why);
        }
        if printing(app) {
            drop(take_drops(app, ui.ctx()));
            self.share.logic(link, ui.ctx());
            self.share.ui(ui.ctx());
            self.after_window.forget();
            return;
        }
        self.after_window.begin(ui.ctx());
        self.link_window.begin(app, ui.ctx(), !self.window_over(ui.ctx()));
        // Before everything that reads keys: what was typed around a click on a character belongs
        // to the box or the page it goes into.
        self.characters.ui(app, ui.ctx(), busy);
        if !self.covered(ui.ctx()) {
            self.keys(app, ui.ctx());
        }
        self.show_the_name(ui.ctx(), link);
        egui::Panel::top("stardocs_head").frame(starbase_design::header::frame(chrome_palette().page, 6)).show(ui, |ui| {
            self.share.logic(link, ui.ctx());
            // Version history is a mode of its own, as in Google Docs: its bar replaces the
            // title, menus and toolbar until ← goes back to the document.
            if self.history.open {
                self.history.top_bar(ui);
                return;
            }
            if !self.flags.compact {
                self.title_and_menus(app, ui, link);
                ui.add_space(6.0);
            }
            // A view-only document, or Viewing chosen: the toolbar is shown greyed, like
            // Google Docs' viewer. Only someone who may edit can leave Viewing.
            let may_edit = !link.is_some_and(Link::view_only) && !app.session.view.commenting;
            self.toolbar(app, ui, may_edit);
            self.template_strip(ui, link);
        });
        // Card 177 B4: where the toolbar ends, for the "being moved" band.
        {
            let bottom = ui.available_rect_before_wrap().top();
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("sd_head_bottom"), bottom));
        }
        // The details bar (card #238) takes its room at the bottom before the page is drawn.
        if self.flags.words {
            let may_edit = !link.is_some_and(Link::view_only) && !app.session.view.commenting;
            self.word_count.ui(app, ui, may_edit);
        }
        self.version_history(app, ui, link);
        let spelling_has_it = self.spelling(app, ui, link);
        self.styles(app, ui, link);
        if !self.spelling.is_open() && !self.styles.is_open() {
            self.comments_panel(app, ui);
        }
        self.zoom_on_open(app, ui.available_width());
        app.session.view.max_page_cols = self.flags.pages.max_cols();
        self.share.ui(ui.ctx());
        // Card 355 S6b: the share notice, for a signed-in server document (the browser only).
        #[cfg(target_arch = "wasm32")]
        let on_server = link.is_some_and(|l| l.me().is_some());
        #[cfg(not(target_arch = "wasm32"))]
        let on_server = false;
        self.share.notices(ui.ctx(), on_server);
        self.new_popup_ui(app, ui.ctx(), link);
        self.custom_colour(app, ui.ctx());
        self.open_asked(app, ui.ctx(), link);
        self.restart_numbering(app, ui.ctx());
        self.bin_open = link.is_some_and(|l| l.bin_ui(app, ui.ctx(), |window| to_bin_window(ui.ctx(), window)));
        let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
        if let Some(agreed) = self.sign_out_ui(app, ui.ctx(), look, link) {
            starbase_design::browser_file::sign_out(ui.ctx(), agreed);
        }
        if std::mem::take(&mut self.flags.new_here)
            && let Some(link) = link
        {
            match link.new_place() {
                Some((folder, root)) => self.open_new(&folder, &root),
                #[cfg(not(target_arch = "wasm32"))]
                None => link.new_document(),
                #[cfg(target_arch = "wasm32")]
                None => {}
            }
        }
        let from_it = std::mem::take(&mut self.flags.from_template);
        if (std::mem::take(&mut self.flags.save_template) || from_it)
            && let Some(link) = link
        {
            match link.new_place() {
                Some((folder, root)) => self.open_template(&folder, &root, (&link.id().unwrap_or_default(), &link.name()), from_it),
                None => app.status(crate::template::NO_SERVER),
            }
        }
        self.shortcuts.ui(ui.ctx(), MENUS);
        if std::mem::take(&mut self.flags.search) {
            self.palette.open(starbase_cmdsearch::Mode::Search);
        }
        self.command_search(app, ui.ctx(), link);
        // What was picked in it.
        self.open_asked(app, ui.ctx(), link);
        self.settings.automatic = self.region.automatic(app);
        self.settings.ui(app, ui.ctx());
        // Chosen this very frame.
        crate::theme::page_colour(app);
        // What a button or the command search asked for just now.
        self.take_dialogs(app, ui.ctx(), link);
        self.borders.ui(app, ui.ctx());
        self.page_setup.ui(app, ui.ctx());
        self.columns.ui(app, ui.ctx(), self.history.open);
        self.paragraph.ui(app, ui.ctx(), self.history.open);
        self.link_window.wait(ui.ctx());
        self.link_window.ui(app, ui.ctx(), self.history.open);
        self.details.ui(app, ui.ctx(), crate::details::may_change(link));
        self.without_names.ui(app, ui.ctx(), link);
        if spelling_has_it {
            // The window that closed asked for it on the page.
            app.canvas.want_focus = false;
        }
        self.region.settle(app, self.busy(app, ui.ctx()));
        crate::corrections::settle(app);
        let look = *starbase_design::ui::Look::pick(crate::theme::is_dark());
        self.synonyms.show(app, ui.ctx(), &look);
        if let Some(half) = self.flags.characters.take() {
            // One panel at a time. What was typed as a correction and not used goes, as for Comments.
            self.spelling.give_way(app, ui.ctx());
            self.styles.close();
            self.characters.open_next(app, ui.ctx(), half);
        }
        let panel = self.spelling.has_keyboard() || self.characters.picker.has_keyboard();
        self.word_count.window(app, ui.ctx(), !panel);
        for (name, rect) in starbase_design::about::ui(ui.ctx(), &look, "../") {
            target(ui.ctx(), &name, rect);
        }
        let over = self.window_over(ui.ctx());
        let closed = self.columns.just_closed()
            || self.paragraph.just_closed()
            || self.link_window.just_closed()
            || self.details.just_closed()
            || self.without_names.just_closed();
        self.after_window.end(app, ui.ctx(), over, closed);
        self.flags.sync(&before);
    }

    /// File › Rename, from the command search while the menus are hidden: the name is typed above them, so they
    /// show again. Where there is no name to type (the version history, or no right to), the request goes.
    fn show_the_name(&mut self, ctx: &egui::Context, link: Option<&Link>) {
        let id = egui::Id::unique(RENAME);
        if ctx.data(|d| d.get_temp::<bool>(id)).is_none() {
            return;
        }
        if self.history.open || link.is_some_and(|l| l.view_only() || l.comment_only()) {
            ctx.data_mut(|d| d.remove::<bool>(id));
        } else {
            self.flags.compact = false;
        }
    }

    /// WordCraft's own window, by any way that leads to one Docs has too: ours opens instead. Called before and
    /// after WordCraft draws.
    pub(crate) fn take_dialogs(&mut self, app: &mut WordApp, ctx: &egui::Context, link: Option<&Link>) {
        let Some((window, params)) = own_windows::take(app) else { return };
        if !(window.is_open)(self, ctx) && !row_greyed(app, link, self.flags.sharing, window.command) {
            (window.open)(self, app, ctx, link, &params);
        }
        ctx.request_repaint();
    }

    /// Opens the window that was asked for, if one was.
    fn open_asked(&mut self, app: &mut WordApp, ctx: &egui::Context, link: Option<&Link>) {
        if let Some((id, params)) = self.flags.asked.take()
            && let Some(window) = own_windows::of(id)
        {
            (window.open)(self, app, ctx, link, &params);
            ctx.request_repaint();
        }
    }

    /// View › Comments options › Show comment side-bar: Comments in the shared right-hand side
    /// panel (card #54), the same width, header, close button and resize edge as every other
    /// panel. The room it takes is left free on the right before the page is drawn, so on a wide
    /// window the page moves aside; narrower, the panel lies over it. The threads are WordCraft's
    /// (`WordApp::comments_body`); everything else here is the panel.
    fn comments_panel(&mut self, app: &mut WordApp, ui: &mut Ui) {
        self.comments_panel_for(app, ui, false);
    }

    /// The same panel for the public viewer (card 355 S3d): the threads only, no "Add a comment".
    #[cfg(any(target_arch = "wasm32", test))]
    pub fn public_comments(&mut self, app: &mut WordApp, ui: &mut Ui) {
        self.comments_panel_for(app, ui, true);
    }

    fn comments_panel_for(&mut self, app: &mut WordApp, ui: &mut Ui, public: bool) {
        const ID: &str = "docs-comments";
        app.set_comments_hosted(true);
        // One colour per account: comment avatars match the account avatar and history dots.
        app.set_person_colour(starbase_design::ui::account_colour);
        let ctx = ui.ctx().clone();
        let mut open = app.session.view.comments_pane;
        let area = ui.available_rect_before_wrap();
        restore_side(&ctx, ID);
        let room = starbase_design::ui::side_room(&ctx, ID, area.width(), open);
        if room > 0.0 {
            egui::Panel::right("stardocs_comments_room").exact_size(room).frame(egui::Frame::NONE).show_separator_line(false).show(ui, |_| ());
        }
        let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
        let mut add = false;
        // The shared layer above the page (card #109): an Area of our own sized to the whole page
        // area, drawn every frame even with the panel shut, lay over the page and took its clicks
        // (it was movable, so it sensed drags) and its wheel scrolling: Docs could not be typed in.
        let sp = starbase_design::ui::side_panel_on_top(&ctx, look, ID, "Comments", area, &mut open, |c| {
            if !public {
                let r = c.add(starbase_design::ui::secondary_button(look, "Add a comment"));
                target(c.ctx(), "comments:add", r.rect);
                add = r.clicked();
                c.add_space(8.0);
            }
            if !app.comments_body(c) {
                starbase_design::ui::empty_state(c, look, "No comments or suggestions yet", "Select some text, then add a comment.", None);
            }
        });
        if add {
            run(app, "review.newComment", json!({"text": ""}));
        }
        if open != app.session.view.comments_pane {
            run(app, "view.commentsPane", json!({"value": open}));
        }
        self.comments_side = (sp.inner.is_some(), sp.width, sp.pushed);
        if sp.inner.is_some() {
            target(&ctx, "comments:panel", sp.rect);
            if let Some(c) = &sp.close {
                target(&ctx, "comments:close", c.rect);
            }
            if let Some(g) = sp.grip {
                target(&ctx, "comments:resize", g);
            }
        }
        if sp.changed {
            save_side(&ctx, ID);
        }
    }

    /// Before the app reads its keys (each host calls it first): while the spelling panel has the keyboard, a
    /// letter must not reach the text. Not while Print covers them both: its keys are its own.
    pub fn before_keys(&mut self, app: &WordApp, ctx: &egui::Context) {
        self.word_count.before_keys(ctx);
        if self.window_over(ctx) {
            // F7 works from anywhere, so it would open the panel behind the window.
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { key: egui::Key::F7, .. })));
        } else if !self.palette.is_open() && !printing(app) {
            self.spelling.keys(app, ctx);
            self.flags.spelling |= self.characters.takes_f7(ctx);
        }
    }

    /// Whether somebody just began a comment, by whatever way in (a menu, a key, a right-click): an empty one that
    /// wasn't there at the last frame. Its box is in Comments or beside the page, so what stands in that place must
    /// go, or the words typed next are nowhere to be seen. Comments that come from others have words in them.
    fn comment_begun(&mut self, app: &WordApp) -> bool {
        let s = &app.session;
        let (document, rev, seen) = &self.comments_seen;
        let same = *document == Some(s.document_id());
        if same && *rev == s.rev() {
            return false;
        }
        let empty = |c: &wordcraft_doc::Comment| s.doc.plain_text(wordcraft_doc::StoryRef::Part(c.part)).trim().is_empty();
        let begun = same && s.doc.comments.iter().any(|(id, c)| !seen.contains(id) && empty(c));
        self.comments_seen = (Some(s.document_id()), s.rev(), s.doc.comments.keys().copied().collect());
        begun
    }

    /// The page took in a colleague's comments; `before`: those there were till then. None of them was begun here, not
    /// even an empty one, so what stands in the place of Comments stays, with what is half typed in it.
    #[cfg(any(target_arch = "wasm32", test))]
    pub fn comments_came(&mut self, app: &WordApp, before: &std::collections::BTreeSet<u32>) {
        self.comments_seen.2.extend(app.session.doc.comments.keys().filter(|id| !before.contains(id)));
    }

    /// The Spelling and grammar panel: opened by its menu row, its button and F7. True in the frame in which
    /// it takes the keyboard back from a window that closed.
    fn spelling(&mut self, app: &mut WordApp, ui: &mut Ui, link: Option<&Link>) -> bool {
        app.set_proofing_hosted(true);
        let refused = refused(app, link);
        let comments = app.session.view.comments_pane;
        // Comments or Version history in its place: it goes. A comment just begun too, wherever comments show: with
        // the side-bar off its card stands right of the page, where a panel leaves no room for it.
        let begun = self.comment_begun(app);
        if self.history.open || begun || (comments && !self.comments_were_on) {
            self.spelling.close(app);
            self.styles.close();
        }
        self.comments_were_on = comments;
        let f7 = std::mem::take(&mut self.flags.spelling);
        if (app.take_proofing_ask() || f7) && !self.history.open {
            match refused {
                Some(why) => crate::spelling_panel::say(ui.ctx(), why),
                None => {
                    self.styles.close();
                    self.spelling.ask(app);
                    if f7 || self.characters.picker.is_open() {
                        // One panel at a time, and the keyboard goes from the one to the other.
                        self.characters.give_way(app);
                        self.spelling.take_keyboard();
                    }
                }
            }
        }
        let over = self.window_over(ui.ctx());
        let back = self.spelling.back_from_window(app, ui.ctx(), over);
        self.spelling.ui(app, ui, refused);
        back && self.spelling.is_open()
    }

    /// Format › Paragraph styles › Styles: the panel, opened by its rows and by "Show" on the message after
    /// Save as my default styles.
    fn styles(&mut self, app: &mut WordApp, ui: &mut Ui, link: Option<&Link>) {
        let asked = crate::styles_panel::take_ask(ui.ctx()) | crate::mystyles::wants_panel(ui.ctx());
        if asked && !self.history.open {
            // One panel at a time.
            self.spelling.give_way(app, ui.ctx());
            self.characters.give_way(app);
            self.styles.show();
            app.canvas.want_focus = true;
        }
        self.styles.ui(app, ui, refused(app, link));
    }

    /// Opens File › Version history, as the menu does (tests).
    #[cfg(test)]
    pub fn open_history(&mut self) {
        self.flags.history = true;
    }

    /// File › Version history: the panel on the right (drawn before the page, so the page takes
    /// the room left), the naming dialog, and what they ask of the server link.
    fn version_history(&mut self, app: &mut WordApp, ui: &mut Ui, link: Option<&Link>) {
        if std::mem::take(&mut self.flags.history) && !self.history.open {
            self.history.show();
        }
        if std::mem::take(&mut self.flags.name_version) {
            self.history.name_current();
        }
        let server = link.filter(|l| l.has_history());
        if server.is_some_and(Link::take_not_restored) {
            self.history.panel.toast = None;
        }
        if let Some((r, more)) = server.and_then(Link::take_history) {
            self.history.loaded(r, more);
        }
        self.history.panel(ui);
        self.history.dialog(ui.ctx());
        for ask in self.history.take_reqs() {
            let Some(link) = server else {
                if let Req::Load | Req::More(_) = ask {
                    self.history.loaded(Err(crate::versions::NO_SERVER.to_string()), false);
                } else if let Req::Name(..) = ask {
                    app.status(crate::versions::NO_SERVER.to_string());
                }
                continue;
            };
            match ask {
                Req::Load => link.load_history(None),
                Req::More(before) => link.load_history(Some(before)),
                Req::Show(v) if v == crate::versions::CURRENT => link.end_preview(),
                Req::Show(v) => {
                    // Edits not saved yet go to the server before the earlier version is shown.
                    if app.session.dirty && !link.view_only() && !link.previewing() {
                        run(app, "file.save", json!({}));
                    }
                    link.show_version(&v);
                }
                Req::Restore(v) => {
                    self.history.restoring(&v);
                    link.restore_version(&v);
                }
                // Undo of a restore: no `restoring` (it would show a second "Restored …" message
                // for the version just selected).
                Req::Undo => {
                    self.history.panel.toast = None;
                    if let Some(v) = self.history.undo_id() {
                        link.restore_version(&v);
                    }
                }
                Req::Copy(v) => link.copy_version(&v),
                Req::Name(v, name) => link.name_version(&v, &name),
                Req::Close => link.end_preview(),
            }
        }
        // While the history shows, the document is read-only (whichever version is shown).
        // Checked every frame, not only when the history opens: showing an older version loads
        // it as a new session (not viewing), and in Chromium that can land after the history
        // opened, which left the old version editable.
        let held = link.is_some_and(|l| l.previewing() || l.moving());
        let (kept, mode) = history_mode(self.history.open, self.history_mode, Mode::of(app), held);
        self.history_mode = kept;
        if let Some(mode) = mode {
            set_mode(app, mode);
        }
    }

    /// A document just opened shows at 100 %, or at the page's width when a page at 100 % is
    /// wider than the window (`width`), as Google Docs opens every document. WordCraft would show
    /// the zoom the file was saved at, as Word does: a python-docx file says 146 %, wider than most
    /// windows. Once the user picks a zoom it is theirs.
    fn zoom_on_open(&mut self, app: &mut WordApp, width: f32) {
        let id = app.session.document_id();
        if self.opened != Some(id) {
            self.opened = Some(id);
            self.open_zoom = if app.session.path.is_some() { OPEN_ZOOM_FRAMES } else { 0 };
            self.zoom_set = None;
        }
        if self.open_zoom == 0 {
            return;
        }
        self.open_zoom -= 1;
        let v = &mut app.session.view;
        if let Some((zoom, fit)) = &self.zoom_set
            && (v.fit != *fit || (fit.is_empty() && v.zoom != *zoom))
        {
            self.open_zoom = 0;
            return;
        }
        let doc = &app.session.doc;
        let page = doc.sections().iter().map(|(_, p)| p.page_w).fold(doc.last_section.page_w, f32::max);
        let fit = if page * PX_PER_PT + PAGE_ROOM <= width { "" } else { "pageWidth" };
        v.zoom = 1.0;
        v.fit = fit.into();
        v.multi_page = false;
        v.single_column = !fit.is_empty();
        self.zoom_set = Some((v.zoom, v.fit.clone()));
    }

    /// StarDocs' own shortcuts, taken before WordCraft sees the keys.
    fn keys(&mut self, app: &mut WordApp, ctx: &egui::Context) {
        if self.word_count.is_open() {
            return;
        }
        use egui::{Key, KeyboardShortcut, Modifiers};
        let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let ctrl_alt = Modifiers::COMMAND | Modifiers::ALT;
        // Docs' version history, Ctrl+Alt+Shift+H: taken before Ctrl+Alt+H (the outline), which
        // would otherwise match it too (egui ignores an extra Shift).
        if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(ctrl_alt | Modifiers::SHIFT, Key::H))) {
            self.flags.history = true;
        }
        // Escape leaves the version history, like its back arrow (the naming dialog takes its own Escape).
        if self.history.open && !self.history.naming() && starbase_design::typing::consume_escape(ctx) {
            self.history.close();
        }
        // Ctrl+Enter on a selected picture, shape or chart: Docs keeps the object and breaks the
        // page after it. WordCraft would type the break over the selection (deleting the object),
        // so move the caret off it first; WordCraft's own Ctrl+Enter then inserts the break.
        let brk = ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::Key { key: Key::Enter, pressed: true, modifiers: m, .. } if m.command && !m.shift && !m.alt))
        });
        // Keys that change the document do nothing while a text box is typed in (the characters'
        // search, Find, a comment).
        let in_box = ctx.text_edit_focused();
        if brk && app.dialog.is_none() && !in_box {
            caret_off_object(app);
        }
        let (menus, outline, help, count) = ctx.input_mut(|i| {
            (
                i.consume_shortcut(&KeyboardShortcut::new(ctrl_shift, Key::F)),
                i.consume_shortcut(&KeyboardShortcut::new(ctrl_alt, Key::H)),
                i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Slash)),
                // Docs' word count; WordCraft would copy formatting (Word's Ctrl+Shift+C).
                i.consume_shortcut(&KeyboardShortcut::new(ctrl_shift, Key::C)),
            )
        });
        // Docs' text size up and down by one point (WordCraft's keys step through Word's size
        // list), and Headings 4 to 6, which WordCraft has no keys for.
        let more: [(Modifiers, Key, &str, Value); 6] = [
            (ctrl_shift, Key::Period, "format.growFont1", json!({})),
            (ctrl_shift, Key::Comma, "format.shrinkFont1", json!({})),
            (ctrl_alt, Key::Num4, "para.style", json!({"style": "Heading 4"})),
            (ctrl_alt, Key::Num5, "para.style", json!({"style": "Heading 5"})),
            (ctrl_alt, Key::Num6, "para.style", json!({"style": "Heading 6"})),
            // Docs' checklist (fork change StarDocs 0006).
            (ctrl_shift, Key::Num9, "list.checklist", json!({})),
        ];
        for (m, k, id, p) in more {
            if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k))) && !in_box {
                run(app, id, p);
            }
        }
        // Docs' superscript and subscript, which the menu names. Not with Alt: Alt Gr with these types a
        // character on some keyboards. After Ctrl+Shift+. and Ctrl+Shift+, above, which these would match.
        for (k, id) in [(Key::Period, "format.superscript"), (Key::Comma, "format.subscript")] {
            // The modifiers of the press itself: those of the frame may be let go again by now.
            let pressed = ctx.input_mut(|i| {
                let all = i.events.len();
                i.events.retain(|e| !matches!(e, egui::Event::Key { key, pressed: true, modifiers: m, .. } if *key == k && m.command && !m.alt));
                i.events.len() < all
            });
            if pressed && !in_box {
                run(app, id, json!({}));
            }
        }
        if count {
            run(app, "ui.dialog:wordCount", json!({}));
        }
        if menus {
            self.flags.compact = !self.flags.compact;
        }
        if outline {
            run(app, "view.navigationPane", json!({}));
        }
        if help {
            self.flags.asked = Some((crate::shortcuts::WINDOW.command, Value::Null));
        }
    }

    /// Card 631: before the engine reads the frame's keys, WordCraft's own that have no place in Docs
    /// are taken out (keys_out.rs), and all shortcuts while Word count lies over the page.
    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) fn before_engine(&mut self, app: &mut WordApp, ctx: &egui::Context, link: Option<&Link>) {
        let over = self.word_count.is_open();
        let copy = ctx.input_mut(|i| {
            let copy = crate::keys_out::take(&mut i.events, i.modifiers);
            if over {
                crate::keys_out::hold_back(&mut i.events);
            }
            copy
        });
        if copy && !over && !self.busy(app, ctx) {
            run_menu(app, ctx, &mut self.flags, link, "stardocs.makeCopy", json!({}));
        }
    }

    /// A window that covers the document is open.
    fn covered(&self, ctx: &egui::Context) -> bool {
        own_windows::WINDOWS.iter().any(|w| w.covers && (w.is_open)(self, ctx))
            || self.bin_open
            || self.sign_out.is_open()
            || crate::words::dictionary_open()
    }

    /// Whether any window of Docs' own, or the version history, is open.
    fn window_over(&self, ctx: &egui::Context) -> bool {
        self.covered(ctx)
            || own_windows::WINDOWS.iter().any(|w| (w.is_open)(self, ctx))
            || self.history.open
            || self.history.naming()
            || self.new_popup.is_some()
            || self.custom.is_some()
    }

    #[cfg(test)]
    pub(crate) fn over(&self) -> bool {
        self.ctx.as_ref().is_some_and(|c| self.window_over(c))
    }

    /// Opens a window that no menu row opens.
    #[cfg(test)]
    pub(crate) fn open_window(&mut self, name: &str) {
        match name {
            "Custom colour" => self.custom = Some(Color32::RED),
            "New document" => self.open_new("ann/Home projects", "ann"),
            _ => {}
        }
    }

    /// A window, a panel with lengths, an open menu or Print is on the screen.
    pub(crate) fn busy(&self, app: &WordApp, ctx: &egui::Context) -> bool {
        let v = &app.session.view;
        app.dialog.is_some()
            || v.alt_text_pane
            || v.format_shape_pane
            || v.styles_pane
            || printing(app)
            || self.window_over(ctx)
            || self.palette.is_open()
            || egui::Popup::is_any_open(ctx)
    }

    /// Card 458: a key by which the engine would open another document does what our menu does.
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
    pub(crate) fn door(&mut self, app: &mut WordApp, ctx: &egui::Context, link: Option<&Link>, door: starbase_design::own_doc::Door) {
        use starbase_design::own_doc::Door;
        if self.covered(ctx) {
            return;
        }
        // What the door opens is drawn over the document, so Print makes room for it.
        app.ui.backstage = false;
        match door {
            Door::Open => run_menu(app, ctx, &mut self.flags, link, "file.open", json!({})),
            Door::New => run_menu(app, ctx, &mut self.flags, link, "file.new", json!({})),
            Door::Search => self.palette.open(starbase_cmdsearch::Mode::Search),
        }
    }

    /// A menu row picked, without a server.
    #[cfg(test)]
    pub(crate) fn row(&mut self, app: &mut WordApp, id: &str, p: Value) {
        if let Some(ctx) = self.ctx.clone() {
            run_menu(app, &ctx, &mut self.flags, None, id, p);
        }
    }

    #[cfg(test)]
    pub(crate) fn compact(&self) -> bool {
        self.flags.compact
    }

    #[cfg(test)]
    pub(crate) fn searching(&self) -> bool {
        self.palette.is_open()
    }

    /// Alt+/: every menu command in one searchable list (the shared box); a pick runs as the menu would.
    fn command_search(&mut self, app: &mut WordApp, ctx: &egui::Context, link: Option<&Link>) {
        if !starbase_design::about::is_open(ctx) {
            self.palette.keys(ctx, false);
        }
        if !self.palette.is_open() {
            return;
        }
        let all = menu_commands(app);
        let commands: Vec<starbase_cmdsearch::Command> = all
            .iter()
            .enumerate()
            .map(|(i, (label, id, _, keys))| {
                starbase_cmdsearch::Command::new(i.to_string(), label.clone(), *keys).enabled(!row_greyed(app, link, self.flags.sharing, id))
            })
            .collect();
        let look = starbase_cmdsearch::Look {
            card: palette_card(),
            text: chrome_palette().text,
            dim: chrome_palette().text_dim,
            hover: chrome_palette().menu_hover,
            radius: 8,
        };
        let picked = self.palette.ui(ctx, &look, &commands);
        if !self.palette.is_open() {
            // The page takes the keyboard back once the box has gone (canvas.rs waits for modals).
            app.canvas.want_focus = true;
        }
        if let Some(i) = picked
            && let Some((_, id, p, _)) = i.parse::<usize>().ok().and_then(|i| all.get(i))
        {
            run_menu(app, ctx, &mut self.flags, link, id, params(p));
        }
    }

    fn toolbar(&mut self, app: &mut WordApp, ui: &mut Ui, may_edit: bool) {
        let editable = may_edit && Mode::of(app) != Mode::Viewing;
        let cur = self.fmt.current(app);
        let fonts = self.fonts.get_or_insert_with(|| font_names(app)).clone();
        let flags = &mut self.flags;
        // A selected picture: Docs swaps the text tools for the picture's (crop, replace, wrapping).
        let picture = editable && picture_wrap(app).is_some();
        self.picture_shown = picture;
        let groups: &[Group] = if picture { &PICTURE_GROUPS } else { &GROUPS };
        let salt = if picture { "docs-picture" } else { "docs-text" };
        let in_more = &mut self.in_more;
        let right_end = &mut self.right_end;
        let room_seen = &mut self.room;
        // The document's other fonts: asked of the engine only when the document changed (its revision), not every frame.
        let rev = app.session.rev();
        if self.used_fonts.as_ref().map(|(r, _)| *r) != Some(rev) {
            let used = app.run("font.missing", json!({})).ok().and_then(|v| v.get("missing").and_then(Value::as_array).cloned()).unwrap_or_default();
            let names = used.iter().filter_map(|m| m.get("font").and_then(Value::as_str).map(str::to_string)).collect();
            // The revision is read again after the call: a read that bumped it would otherwise be repeated (and repainted) every frame.
            self.used_fonts = Some((app.session.rev(), names));
        }
        let used: Vec<String> = self.used_fonts.as_ref().map(|(_, n)| n.clone()).unwrap_or_default();
        let tools = std::cell::RefCell::new(Tools { app, cur: &cur, fonts: &fonts, used: &used, custom: &mut self.custom });
        let framed =
            egui::Frame::NONE.fill(chrome_palette().toolbar).corner_radius(24.0).inner_margin(egui::Margin::symmetric(10, 4)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    flat(ui);
                    tight(ui);
                    // As many groups as fit, in order; the rest go into the "..." menu (the shared
                    // overflow_toolbar), leaving room for the mode box and arrow at the right end
                    // (its width as drawn last frame, a guess before the first).
                    // The width includes the spare room for the longest mode word, which is also the slack.
                    let reserve = if *right_end > 0.0 { *right_end } else { RIGHT_END };
                    *room_seen = ui.available_width() - reserve;
                    let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
                    let n = groups.len();
                    let mut items: Vec<starbase_design::ui::ToolbarItem> = groups
                        .iter()
                        .enumerate()
                        .map(|(i, g)| {
                            let g = *g;
                            let tools = &tools;
                            starbase_design::ui::ToolbarItem {
                                name: g.name(),
                                draw: Box::new(move |ui: &mut Ui, place| match place {
                                    starbase_design::ui::Place::Bar => {
                                        tools.borrow_mut().draw(ui, g);
                                        if i + 1 < n {
                                            bar(ui);
                                        }
                                    }
                                    starbase_design::ui::Place::Menu => {
                                        ui.horizontal(|ui| {
                                            flat(ui);
                                            tight(ui);
                                            tools.borrow_mut().draw(ui, g);
                                        });
                                    }
                                }),
                            }
                        })
                        .collect();
                    let out = ui.add_enabled_ui(editable, |ui| starbase_design::ui::overflow_toolbar(ui, look, salt, reserve, &mut items)).inner;
                    *in_more = out.hidden;
                    if let Some(r) = out.more {
                        target(ui.ctx(), "toolbar:more", r);
                    }
                    // The right end: the mode switch and the compact-mode arrow (Docs' "Hide the menus").
                    let end = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let start = ui.cursor().right();
                        let (icon, tip) = if flags.compact {
                            ("keyboard_arrow_down", "Show the menus (Ctrl+Shift+F)")
                        } else {
                            ("keyboard_arrow_up", "Hide the menus (Ctrl+Shift+F)")
                        };
                        // Card 52: in compact mode the way back is labelled ("Show menus").
                        let arrow = if flags.compact {
                            let b = starbase_design::ui::quiet_button(
                                starbase_design::ui::Look::pick(crate::theme::is_dark()),
                                None,
                                "Show menus",
                                false,
                            );
                            ui.add(b.min_size(vec2(32.0, 28.0))).on_hover_text(tip)
                        } else {
                            icon_button(ui, icon, false).on_hover_text(tip)
                        };
                        target(ui.ctx(), "toolbar:compact", arrow.rect);
                        if arrow.clicked() {
                            flags.compact = !flags.compact;
                        }
                        let spare = mode_switch(tools.borrow_mut().app, ui, may_edit);
                        start - ui.cursor().right() + spare
                    });
                    *right_end = end.inner;
                });
            });
        target(ui.ctx(), "chrome:toolbar", framed.response.rect);
    }

    /// Docs' custom colour: a small dialog with a colour picker, opened from the text colour menu.
    /// Docs' Restart numbering dialog: the caret's numbered list starts again here, at the number
    /// typed (`para.setNumberingValue`).
    fn restart_numbering(&mut self, app: &mut WordApp, ctx: &egui::Context) {
        let Some(mut text) = self.restart.take() else { return };
        let mut done = None;
        let modal = egui::Modal::new(egui::Id::unique("stardocs_restart_numbering"))
            .frame(egui::Frame::popup(&ctx.global_style()).fill(chrome_palette().card).corner_radius(8.0).inner_margin(20.0));
        let shown = modal.show(ctx, |ui| {
            ui.label(RichText::new("Restart numbering").size(18.0).color(chrome_palette().text));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Start at").size(14.0).color(chrome_palette().text));
                let r =
                    ui.add(starbase_design::half_written::edit_line(&mut starbase_design::half_written::WindowField(&mut text)).desired_width(80.0));
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Start at"));
                if std::mem::take(&mut self.restart_focus) {
                    r.request_focus();
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    done = Some(true);
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    done = Some(false);
                }
                if ui.add(Button::new(RichText::new("Restart").color(Color32::WHITE)).fill(BLUE)).clicked() {
                    done = Some(true);
                }
            });
        });
        if shown.should_close() {
            done.get_or_insert(false);
        }
        match done {
            Some(true) => match text.trim().parse::<u32>() {
                Ok(n) => run(app, "para.setNumberingValue", json!({ "value": n })),
                Err(_) => {
                    app.status("Type a whole number to start the list at".to_string());
                    self.restart = Some(text);
                }
            },
            Some(false) => {}
            None => self.restart = Some(text),
        }
    }

    fn custom_colour(&mut self, app: &mut WordApp, ctx: &egui::Context) {
        let Some(mut c) = self.custom else { return };
        let mut done = None;
        let modal = egui::Modal::new(egui::Id::unique("stardocs_custom_colour"))
            .frame(egui::Frame::popup(&ctx.global_style()).fill(chrome_palette().card).corner_radius(8.0).inner_margin(20.0));
        let shown = modal.show(ctx, |ui| {
            ui.label(RichText::new("Custom colour").size(18.0).color(chrome_palette().text));
            ui.add_space(8.0);
            egui::widgets::color_picker::color_picker_color32(ui, &mut c, egui::widgets::color_picker::Alpha::Opaque);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    done = Some(false);
                }
                if ui.add(Button::new(RichText::new("Save").color(Color32::WHITE)).fill(BLUE)).clicked() {
                    done = Some(true);
                }
            });
        });
        if shown.should_close() {
            done.get_or_insert(false);
        }
        match done {
            Some(true) => {
                run(app, "format.color", json!({ "color": format!("{:02X}{:02X}{:02X}", c.r(), c.g(), c.b()) }));
                self.custom = None;
            }
            Some(false) => self.custom = None,
            None => self.custom = Some(c),
        }
    }
}

/// The toolbar's groups, left to right, with a first guess at their widths (measured after
/// the first frame).
#[derive(Clone, Copy)]
enum Group {
    History,
    Zoom,
    Style,
    Font,
    Size,
    Text,
    Insert,
    Align,
    Lists,
    /// A selected picture's tools: crop, image options, replace, reset.
    Picture,
    /// Its text wrapping, one button a way as Docs shows them.
    Wrap,
}
impl Group {
    /// The group's name for the test hook.
    fn name(self) -> &'static str {
        match self {
            Group::History => "history",
            Group::Zoom => "zoom",
            Group::Style => "style",
            Group::Font => "font",
            Group::Size => "size",
            Group::Text => "text",
            Group::Insert => "insert",
            Group::Align => "align",
            Group::Lists => "lists",
            Group::Picture => "picture",
            Group::Wrap => "wrap",
        }
    }
}
const GROUPS: [Group; 9] =
    [Group::History, Group::Zoom, Group::Style, Group::Font, Group::Size, Group::Text, Group::Insert, Group::Align, Group::Lists];
/// The toolbar while a picture is selected, as Docs': the text tools give way to the picture's.
const PICTURE_GROUPS: [Group; 5] = [Group::History, Group::Zoom, Group::Insert, Group::Picture, Group::Wrap];
/// The picture tools' wrapping buttons: Format › Image › Text wrapping's ways, with their icons.
const WRAPS: [(&str, &str, &str); 5] = [
    ("art_track", "In line with text", "inline"),
    ("format_image_left", "Wrap text", "square"),
    ("horizontal_split", "Break text", "topAndBottom"),
    ("flip_to_back", "Behind text", "behindText"),
    ("flip_to_front", "In front of text", "inFrontOfText"),
];

/// The selected picture's text wrapping, as `arrange.wrap` names it, or none when no picture is
/// selected.
fn picture_wrap(app: &WordApp) -> Option<&'static str> {
    use wordcraft_doc::para::{InlineObject, Wrap};
    match wordcraft_engine::cmd::objects::selected(&app.session) {
        Some((_, InlineObject::Image { float, .. })) => Some(match float.wrap {
            Wrap::Inline => "inline",
            // Tight and Through (from Word files) look like Docs' Wrap text.
            Wrap::Square | Wrap::Tight | Wrap::Through => "square",
            Wrap::TopAndBottom => "topAndBottom",
            Wrap::BehindText => "behindText",
            Wrap::InFrontOfText => "inFrontOfText",
        }),
        _ => None,
    }
}
/// Room kept for the mode box and the compact-mode arrow, and for the ⋮ button.
const RIGHT_END: f32 = 170.0;

/// What the toolbar's groups draw with.
struct Tools<'a> {
    app: &'a mut WordApp,
    cur: &'a Current,
    fonts: &'a [String],
    /// The document's fonts that this app draws with stand-ins (cached per revision).
    used: &'a [String],
    custom: &'a mut Option<Color32>,
}

impl Tools<'_> {
    fn draw(&mut self, ui: &mut Ui, g: Group) {
        let (app, cur) = (&mut *self.app, self.cur);
        match g {
            Group::History => {
                tool(app, ui, "undo", "Undo (Ctrl+Z)", "edit.undo", json!({}), false);
                tool(app, ui, "redo", "Redo (Ctrl+Y)", "edit.redo", json!({}), false);
                tool(app, ui, "print", "Print (Ctrl+P)", "file.print", json!({}), false);
                tool(app, ui, "spellcheck", "Spelling and grammar", "review.spelling", json!({}), false);
                let painting = app.session.painter.is_some();
                let tip = "Paint format: copy this text's look, then select where it goes";
                tool(app, ui, "format_paint", tip, "edit.formatPainter", json!({}), painting);
            }
            Group::Zoom => {
                let zoom = format!("{}%", (cur.zoom * 100.0).round());
                drop_menu(ui, &zoom, 66.0, |ui| {
                    for z in ZOOMS {
                        if ui.button(format!("{z}%")).clicked() {
                            run(app, "view.zoom", json!({ "value": z }));
                            ui.close();
                        }
                    }
                    if ui.button("Fit").clicked() {
                        run(app, "view.zoom", json!({ "value": "pageWidth" }));
                        ui.close();
                    }
                });
            }
            Group::Style => {
                let r = drop_menu(ui, &cur.style, 116.0, |ui| {
                    ui.set_min_width(180.0);
                    for (label, name) in STYLES {
                        let size = match *name {
                            "Title" => 22.0,
                            "Heading 1" => 18.0,
                            "Heading 2" | "Subtitle" => 16.0,
                            "Heading 3" => 14.0,
                            _ => 13.0,
                        };
                        if ui.button(RichText::new(*label).size(size)).clicked() {
                            run(app, "para.style", json!({ "style": name }));
                            ui.close();
                        }
                    }
                    ui.separator();
                    menu_items(app, ui, &mut Flags::default(), "", STYLES_ROW, None);
                    ui.menu_button("Options", |ui| menu_items(app, ui, &mut Flags::default(), "", STYLE_OPTIONS, None));
                });
                target(ui.ctx(), "toolbar:style", r.rect);
            }
            Group::Font => {
                let fonts = self.fonts;
                let ctx = ui.ctx().clone();
                // The fonts the document uses are fetched when they are first needed (card 283).
                crate::bundled_fonts::ensure(&ctx, &cur.font);
                for f in self.used {
                    crate::bundled_fonts::ensure(&ctx, f);
                }
                let font = drop_menu(ui, &cur.font, 96.0, |ui| {
                    ui.set_min_width(200.0);
                    egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                        // The document's own font, when this app has none by that name.
                        if let Some(face) =
                            cur.shown_as.as_deref().filter(|_| !cur.font.is_empty() && crate::bundled_fonts::stand_in(&cur.font).is_none())
                        {
                            let line = crate::bundled_fonts::missing_line(&cur.font, face);
                            let r = ui.add(egui::Button::new(RichText::new(&line).size(14.0).italics()));
                            target(ui.ctx(), "font:document", r.rect);
                            if r.clicked() {
                                ui.close();
                            }
                            ui.separator();
                        }
                        for f in fonts {
                            let mut r = ui.button(RichText::new(f).size(14.0));
                            if let Some(tip) = crate::bundled_fonts::tip(f) {
                                r = r.on_hover_text(tip);
                            }
                            target(ui.ctx(), &format!("font:{f}"), r.rect);
                            if r.clicked() {
                                crate::bundled_fonts::ensure(&ctx, f);
                                run(app, "format.font", json!({ "name": f }));
                                ui.close();
                            }
                        }
                    });
                });
                target(ui.ctx(), "toolbar:font", font.rect);
                match &cur.shown_as {
                    Some(face) => font.on_hover_text(format!("Font: {} (not available, shown as {face})", cur.font)),
                    None => font.on_hover_text("Font"),
                };
            }
            Group::Size => {
                tool(app, ui, "remove", "Decrease font size", "format.shrinkFont1", json!({}), false);
                size_box(app, ui, cur.size);
                tool(app, ui, "add", "Increase font size", "format.growFont1", json!({}), false);
            }
            Group::Text => {
                tool(app, ui, "format_bold", "Bold (Ctrl+B)", "format.bold", json!({}), cur.bold);
                tool(app, ui, "format_italic", "Italic (Ctrl+I)", "format.italic", json!({}), cur.italic);
                tool(app, ui, "format_underlined", "Underline (Ctrl+U)", "format.underline", json!({}), cur.underline);
                let custom = &mut *self.custom;
                icon_menu(ui, "format_color_text", "Text colour", |ui| {
                    palette(ui, COLOURS.iter().map(|c| (*c, *c)), |c| run(app, "format.color", json!({ "color": c })));
                    ui.horizontal(|ui| {
                        if ui.button("Automatic").clicked() {
                            run(app, "format.color", json!({ "color": "auto" }));
                            ui.close();
                        }
                        // Opens its own dialog (Shell::custom_colour): a click in a menu closes it.
                        if ui.button("Custom…").clicked() {
                            *custom = Some(BLUE);
                            ui.close();
                        }
                    });
                    wordcraft_ui_egui::mini_toolbar::for_everyone_else(ui, app);
                });
                icon_menu(ui, "ink_highlighter", "Highlight colour", |ui| {
                    palette(ui, HIGHLIGHTS.iter().copied(), |c| run(app, "format.highlight", json!({ "color": c })));
                    if ui.button("None").clicked() {
                        run(app, "format.highlight", json!({ "color": "none" }));
                        ui.close();
                    }
                    wordcraft_ui_egui::mini_toolbar::for_everyone_else(ui, app);
                });
            }
            Group::Insert => {
                tool(app, ui, "link", "Insert link (Ctrl+K)", "ui.dialog:link", json!({}), false);
                tool(app, ui, "add_comment", "Add comment (Ctrl+Alt+M)", "review.newComment", json!({}), false);
                tool(app, ui, "image", "Insert image", "insert.picture", json!({}), false);
            }
            Group::Align => {
                tool(app, ui, "format_align_left", "Left align (Ctrl+L)", "para.alignLeft", json!({}), false);
                tool(app, ui, "format_align_center", "Centre align (Ctrl+E)", "para.alignCenter", json!({}), false);
                tool(app, ui, "format_align_right", "Right align (Ctrl+R)", "para.alignRight", json!({}), false);
                tool(app, ui, "format_align_justify", "Justify (Ctrl+J)", "para.justify", json!({}), false);
                line_spacing_menu(app, ui);
            }
            Group::Lists => {
                tool(app, ui, "format_list_bulleted", "Bulleted list (Ctrl+Shift+8)", "para.bullets", json!({}), false);
                list_styles(app, ui, "Bullet styles", "para.bullets", BULLET_STYLES);
                tool(app, ui, "format_list_numbered", "Numbered list (Ctrl+Shift+7)", "para.numbering", json!({}), false);
                list_styles(app, ui, "Numbering styles", "para.numbering", NUMBER_STYLES);
                tool(app, ui, "checklist", "Checklist (Ctrl+Shift+9)", "list.checklist", json!({}), false);
                tool(app, ui, "format_indent_decrease", "Decrease indent (Ctrl+[)", "para.outdent", json!({}), false);
                tool(app, ui, "format_indent_increase", "Increase indent (Ctrl+])", "para.indent", json!({}), false);
                tool(app, ui, "format_clear", "Clear formatting (Ctrl+\\)", "format.clear", json!({}), false);
            }
            Group::Picture => {
                tool(app, ui, "crop", "Crop image", "ui.crop", json!({}), false);
                tool(app, ui, "tune", "Image options", "picture.size", json!({}), false);
                tool(app, ui, "swap_horiz", "Replace image", "ui.changePicture", json!({}), false);
                tool(app, ui, "restart_alt", "Reset image", "picture.reset", json!({}), false);
            }
            Group::Wrap => {
                let now = picture_wrap(app);
                for (icon, tip, wrap) in WRAPS {
                    tool(app, ui, icon, tip, "arrange.wrap", json!({ "wrap": wrap }), now == Some(wrap));
                }
            }
        }
    }
}

/// Docs' mode box at the right of the toolbar: Editing, Suggesting or Viewing ([`set_mode`]),
/// or a fixed "Viewing" for someone who may only view the document ("Commenting" for someone
/// who may comment on it: WordCraft's `view.commenting`, fork change StarDocs 0010).
///
/// Returns how much wider the box would be with the longest of the three words, so the toolbar
/// can decide what fits as if that word stood there (nothing comes or goes when the mode changes).
fn mode_switch(app: &mut WordApp, ui: &mut Ui, may_edit: bool) -> f32 {
    use starbase_design::ui::{MenuChoice, menu_choices};
    let commenting = app.session.view.commenting;
    let mode = if may_edit { Mode::of(app) } else { Mode::Viewing };
    let (icon, label) = match mode {
        _ if commenting => ("add_comment", "Commenting"),
        Mode::Viewing => ("visibility", "Viewing"),
        Mode::Suggesting => ("rate_review", "Suggesting"),
        Mode::Editing => ("edit", "Editing"),
    };
    let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
    let button = starbase_design::ui::dropdown_button(look, icons::icon(icon), label).height(28.0);
    // In colour while Suggesting, so nobody suggests or edits by mistake. The accent doesn't read on
    // the dark fill: the word keeps the text's colour there, as in `icon_chip`.
    let button = if mode == Mode::Suggesting && !commenting {
        button.fill(look.selected).colour(if crate::theme::is_dark() { look.text } else { look.accent })
    } else {
        button
    };
    let longest = ["Editing", "Suggesting", "Viewing"].iter().map(|w| button.width_with(ui, w)).fold(0.0, f32::max);
    let spare = (longest - button.width_with(ui, label)).max(0.0);
    if !may_edit {
        let why = if commenting { "You can comment on this document but not change it" } else { "You can view this document but not change it" };
        let r = ui.add_enabled(false, button).on_disabled_hover_text(why);
        target(ui.ctx(), "mode:dropdown", r.rect);
        return spare;
    }
    let r = ui.add(button);
    target(ui.ctx(), "mode:dropdown", r.rect);
    let tip = match mode {
        Mode::Viewing => "Viewing: read the text with all suggestions accepted",
        Mode::Suggesting => "Suggesting: your edits show as suggestions others can accept",
        Mode::Editing => "Editing: you change the document directly",
    };
    let r = r.on_hover_text(tip);
    egui::Popup::menu(&r).show(|ui| {
        ui.set_width(300.0);
        let modes = [
            (Mode::Editing, "edit", "Editing", "Edit the document directly"),
            (Mode::Suggesting, "rate_review", "Suggesting", "Edits become suggestions"),
            (Mode::Viewing, "visibility", "Viewing", "Read the text with all suggestions accepted"),
        ];
        let rows = modes
            .iter()
            .map(|(to, icon, title, about)| MenuChoice { icon: icons::icon(icon), ..MenuChoice::new(title, about, *to == mode) })
            .collect();
        for (row, (to, _, title, _)) in menu_choices(ui, look, rows).into_iter().zip(modes) {
            target(ui.ctx(), &format!("mode:{title}"), row.rect);
            if row.clicked() {
                set_mode(app, to);
            }
        }
    });
    spare
}

fn font_names(app: &mut WordApp) -> Vec<String> {
    let v = app.run("font.list", json!({ "all": true })).unwrap_or_default();
    // "families" is every font it can draw; "fonts" only the ones the user added.
    let list = v.get("families").or_else(|| v.get("fonts")).unwrap_or(&v);
    let out: Vec<String> = list
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|f| {
                    f.as_str().map(str::to_string).or_else(|| f.get("family").or_else(|| f.get("name")).and_then(Value::as_str).map(str::to_string))
                })
                .collect()
        })
        .unwrap_or_default();
    // Word and Google Docs fonts by name, weights folded into their family (card 283).
    crate::bundled_fonts::font_menu(&out, cfg!(target_arch = "wasm32"))
}

impl Shell {
    /// Card 52 (design A5, shared with Sheets and Slides: starbase_design::header): logo spanning
    /// two lines; line 1 = name (middle truncated, full name on hover, click to rename) + save chip
    /// (= version history); line 2 = the menus, overflowing into "More"; right block = Search
    /// menus, comments, Share, account, always visible.
    fn title_and_menus(&mut self, app: &mut WordApp, ui: &mut Ui, link: Option<&Link>) {
        let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
        let info = link.map_or_else(|| Info::new(Kind::Offline), |l| Self::save_info(app, l));
        let share = may_share(link, self.share.waiting()).map(|enabled| starbase_design::header::Share { enabled, shared_with: None });
        // Your avatar (the header draws it, card "One shared app header").
        #[cfg(target_arch = "wasm32")]
        let me = link.and_then(Link::me);
        #[cfg(not(target_arch = "wasm32"))]
        let me: Option<(String, String, String)> = None;
        // Card 310: the folder icon, once the server has said where the file is (or, on this
        // computer, the file's folder).
        if let Some(l) = link {
            l.place_sync(ui.ctx(), "docs");
        }
        let place_info = starbase_design::ui::place_move::place();
        let place = place_info.as_ref().map(|p| starbase_design::header::Place { crumbs: &p.crumbs, text: &p.text, can_move: p.can_move });
        let ctx_for_picture = &ui.ctx().clone();
        let bar = starbase_design::header::Bar {
            save: &info,
            dark: crate::theme::is_dark(),
            page: chrome_palette().page,
            comments: Some(is_on(app, &self.flags, "commentsPane")),
            share,
            search: true,
            app: "docs",
            me: me.as_ref().map(|(name, username, colour)| {
                let (has_password, owner) = starbase_design::account::remembered();
                // Card 326: your own picture, loaded the same way in every app that has no loader of its own.
                let picture = starbase_design::avatar_pic::picture(ctx_for_picture, username);
                starbase_design::account::Me { name, username, colour, has_password, owner, picture, ..Default::default() }
            }),
            place,
        };
        let titles: Vec<&str> = MENUS.iter().map(|(t, _)| *t).collect();
        let (out, rect) = starbase_design::header::place(ui, |ui| {
            starbase_design::header::two_line(ui, look, &bar, &titles, &mut |ui, part| match part {
                starbase_design::header::Part::Name(room) => {
                    ui.scope(|ui| {
                        ui.set_max_width(room);
                        self.title(app, ui, link, room);
                    });
                    None
                }
                starbase_design::header::Part::Menu(i) => {
                    let (title, items) = MENUS[i];
                    Some(menu_bar_menu(ui, look, title, |ui| menu_items(app, ui, &mut self.flags, title, items, link)))
                }
                starbase_design::header::Part::MoreGroup(i) => {
                    menu_items(app, ui, &mut self.flags, MENUS[i].0, MENUS[i].1, link);
                    None
                }
                starbase_design::header::Part::BeforeShare => None,
                starbase_design::header::Part::Extras => {
                    // The other people with this file open (card 661).
                    for (name, rect) in starbase_design::here_line::circles(ui, look) {
                        target(ui.ctx(), &name, rect);
                    }
                    None
                }
            })
        });
        // A row of the shared account menu (card 155): Sign out here, in place; the dialogs
        // (People, Your profile…) open in Drive for now.
        if out.account.action == Some(starbase_design::account::Action::SignOut) {
            self.sign_out.chosen(ui.ctx(), "../");
        }
        #[cfg(target_arch = "wasm32")]
        match out.account.action {
            Some(starbase_design::account::Action::SignOut) => {} // above
            Some(starbase_design::account::Action::Settings) => self.flags.asked = Some((crate::settings_window::SETTINGS.command, Value::Null)),
            Some(action) => {
                if let Some(w) = web_sys::window() {
                    let _ = w.location().set_href(&starbase_design::account::drive_address(action));
                }
            }
            None => {}
        }
        if let Some(slug) = out.switch {
            go_app(link, slug);
        }
        for (name, rect) in &out.targets {
            target(ui.ctx(), name, *rect);
        }
        // The old names the tests and scripts know.
        for (old, new) in [("save-icon", "bar:save"), ("comments-button", "bar:comments")] {
            if let Some((_, r)) = out.targets.iter().find(|t| t.0 == new) {
                target(ui.ctx(), old, *r);
            }
        }
        target(ui.ctx(), "chrome:title-menus", rect);
        if out.place {
            starbase_design::ui::place_move::click();
        }
        let tint = |n: &str, c: egui::Color32| icons::icon(n).map(|i| i.tint(c));
        // Before a `.doc`/`.rtf`'s first save there is nothing to leave behind: a folder can be picked
        // with edits waiting, and again after the server refused the last pick (card 340 S2d).
        let may_move = matches!(info.kind, Kind::Saved | Kind::New | Kind::CommentOnly) || link.is_some_and(Link::first_pick_open);
        starbase_design::ui::place_move::ui_with_bar(ui.ctx(), may_move, look, &tint, &target);
        if let Some(l) = link {
            l.take_first_pick();
        }
        self.bar = Some((info.kind.word(), ""));
        self.header = Some((out.chip.clone(), out.more.clone(), out.menus_shown, MENUS.len(), out.gap));
        if out.retry
            && let Some(l) = link
        {
            l.retry_save();
        }
        if out.comments && (self.spelling.is_open() || self.styles.is_open()) {
            // Comments may be on already, behind the other panel: the button shows them.
            self.spelling.close(app);
            self.styles.close();
            run(app, "view.commentsPane", json!({"value": true}));
        } else if out.comments {
            run(app, "view.commentsPane", json!({}));
        }
        if out.history && link.is_some() && info.history {
            self.flags.history = true;
        }
        if out.search {
            self.palette.open(starbase_cmdsearch::Mode::Search);
        }
        if out.share
            && let Some(l) = link
        {
            self.share.ask(app, l, ui.ctx());
        }
    }

    /// The document's name (click to rename a server document) and, beside it, how saving is going.
    fn title(&mut self, app: &mut WordApp, ui: &mut Ui, link: Option<&Link>, room: f32) {
        let server_name = link.map(Link::name).filter(|n| !n.is_empty());
        let stem = match &server_name {
            Some(n) => n.rsplit_once('.').map_or(n.as_str(), |(s, _)| s).to_string(),
            None if link.is_some() => {
                // A new document has no name until its first save: Docs' "Untitled document",
                // which the first save keeps as the file's name unless it is renamed here.
                #[cfg(target_arch = "wasm32")]
                if app.session.file_name.is_none() && app.session.path.is_none() && app.session.doc.core.title.is_empty() {
                    app.session.file_name = Some(UNTITLED.to_string());
                }
                app.title_stem()
            }
            None => app.title_stem(),
        };
        let new_doc = link.is_some() && server_name.is_none();
        let asked = ui.ctx().data_mut(|d| d.remove_temp::<bool>(egui::Id::unique(RENAME))).unwrap_or(false);
        if asked && (server_name.is_some() || new_doc) {
            self.renaming = Some(stem.clone());
        }
        // The shared name box (header.rs): same text start as Sheets and Slides, and it keeps
        // the keyboard while renaming, so the letters never reach the page.
        let may = link.is_some() && (server_name.is_some() || new_doc);
        if !may {
            self.renaming = None;
        }
        if let Some(new) = starbase_design::header::name_box(ui, &stem, &mut self.renaming, room, may, chrome_palette().text)
            && let Some(link) = link
        {
            if new_doc {
                app.session.file_name = Some(new);
            } else {
                link.rename(&new);
            }
        }
        if let Some(notice) = link.and_then(Link::notice) {
            ui.add_space(10.0);
            ui.add(starbase_design::ui::copyable(RichText::new(&notice).size(13.0).color(chrome_palette().notice)).truncate());
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        }
    }
}

/// What Docs calls a document that has no name yet.
#[cfg(target_arch = "wasm32")]
pub const UNTITLED: &str = "Untitled document";

/// Docs' menu rows: 32 px tall whatever they hold, 16 px from the sides.
const ROW: f32 = 32.0;
const ROW_INSET: f32 = 16.0;
/// The icon column: 20 px icons (or ticks), 12 px before the label.
const ICON: f32 = 20.0;
const ICON_GAP: f32 = 12.0;
/// Sets a menu's `Ui` up the Docs way: flat full-width one-line rows, 32 px tall, grey on
/// hover (the frame round it is [`docs_menu_style`]).
fn menu_look(ui: &mut Ui) {
    let st = ui.style_mut();
    // One line per row, always (a wrapped label made a taller row).
    st.wrap_mode = Some(egui::TextWrapMode::Extend);
    st.spacing.button_padding = vec2(ROW_INSET, 6.0);
    st.spacing.item_spacing = vec2(ICON_GAP, 0.0);
    st.spacing.icon_spacing = ICON_GAP;
    st.spacing.interact_size.y = ROW;
    let w = &mut st.visuals.widgets;
    for (state, fill) in [
        (&mut w.inactive, Color32::TRANSPARENT),
        (&mut w.hovered, chrome_palette().menu_hover),
        (&mut w.active, chrome_palette().hover),
        (&mut w.open, chrome_palette().menu_hover),
    ] {
        state.bg_stroke = Stroke::NONE;
        state.weak_bg_fill = fill;
        state.corner_radius = egui::CornerRadius::ZERO;
        state.expansion = 0.0;
    }
}

/// The frame of our menus (and of their submenus, which inherit it): 8 px top and bottom, none at
/// the sides so rows and dividers reach the edges, 8 px corners. A pop-up's frame takes the
/// window's style (WordCraft's 6 px all round) plus this.
fn docs_menu_style() -> egui::style::StyleModifier {
    egui::style::StyleModifier::new(|s: &mut egui::Style| {
        egui::containers::menu::menu_style(s);
        s.spacing.menu_margin = egui::Margin::symmetric(0, 8);
        s.visuals.menu_corner_radius = egui::CornerRadius::same(8);
    })
}

/// One of the menu bar's menus with [`docs_menu_style`].
fn menu_bar_menu(ui: &mut Ui, look: &starbase_design::ui::Look, title: &str, add: impl FnOnce(&mut Ui)) -> egui::Response {
    let r = starbase_design::header::menu_title(ui, look, title, Some(docs_menu_style()), add);
    target(ui.ctx(), &format!("menu:{title}"), r.rect);
    r
}

/// Where the labelled controls were last drawn, keyed by label, with the pass that drew them.
#[derive(Clone, Default)]
struct Targets(std::collections::BTreeMap<String, (u64, egui::Rect)>);

/// A side panel's remembered open state and width, put back on the web the first time it is
/// asked for (desktop: the egui memory is persisted by the shell).
pub(crate) fn restore_side(ctx: &egui::Context, id: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        let done = egui::Id::unique(("side-panel-restored", id));
        if !ctx.data(|d| d.get_temp::<bool>(done).unwrap_or(false)) {
            ctx.data_mut(|d| d.insert_temp(done, true));
            if let Some(st) = web_sys::window()
                .and_then(|w| w.local_storage().ok().flatten())
                .and_then(|s| s.get_item(&format!("starbase.side.{id}")).ok().flatten())
                .and_then(|t| starbase_design::ui::SideState::from_text(&t))
            {
                starbase_design::ui::set_side_state(ctx, id, st);
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (ctx, id);
}

/// Saves a side panel's open state and width for the next visit (web: local storage).
pub(crate) fn save_side(ctx: &egui::Context, id: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.set_item(&format!("starbase.side.{id}"), &starbase_design::ui::side_state(ctx, id).to_text());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (ctx, id);
}

/// The save bars (cards 174 and 546): "Offline." and what is kept, while the server can't be reached
/// (`typing`: changes no save was made of yet), else "Unsent changes found, up to today 14:05. Discard
/// / Send" when this browser kept some from an earlier visit. House parts only (message bar).
#[cfg(target_arch = "wasm32")]
pub(crate) fn save_bars(ctx: &egui::Context, link: &Link, typing: bool) {
    use starbase_design::{save, ui::message_bar};
    let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
    if let Some(words) = link.unsent_words() {
        let out = message_bar::choice_bar(ctx, look, link.unsent_about(), &words, save::UNSENT_DISCARD, save::UNSENT_SEND);
        if let Some(r) = out.bar {
            target(ctx, "save:unsent", r);
        }
        if let Some(r) = out.action {
            target(ctx, "save:unsent-discard", r);
        }
        if let Some(r) = out.second {
            target(ctx, "save:unsent-send", r);
        }
        if out.action_clicked {
            link.discard_unsent();
        } else if out.second_clicked {
            link.send_unsent();
        }
    } else {
        let out = message_bar::offline_bar(ctx, look, link.offline_words(typing).as_deref());
        if let Some(r) = out.bar {
            target(ctx, "save:offline-bar", r);
        }
    }
    // The two below have their place at the top: also shown beside the question.
    // Card 177 B4: under the toolbar while the document's folder is being moved.
    let top = ctx.data(|d| d.get_temp::<f32>(egui::Id::unique("sd_head_bottom")).unwrap_or(96.0));
    let out = message_bar::moving_bar(ctx, look, link.moving(), top);
    if let Some(r) = out.bar {
        target(ctx, "save:moving-bar", r);
    }
    // Card 661: at the same place, while somebody else is editing it too.
    let may_edit = !link.moving() && !link.view_only() && !link.comment_only() && !link.previewing();
    for (name, rect) in starbase_design::here_line::bar(ctx, look, may_edit, top) {
        target(ctx, &name, rect);
    }
}

impl Shell {
    /// Sign out's question, with the document's own changes named; Stay sends them.
    fn sign_out_ui(&mut self, app: &WordApp, ctx: &egui::Context, look: &Look, link: Option<&Link>) -> Option<Agreed> {
        let document = document_unsaved(app);
        let mut this = ThisDocument { unsent: document, ..Default::default() };
        if let Some(link) = link.filter(|_| self.sign_out.is_open()) {
            this = link.for_sign_out(document);
        }
        let agreed = self.sign_out.ui_with(ctx, look, reply(app), dictionary_unsaved(), &this, target);
        if let (Some(earlier), Some(link)) = (self.sign_out.stayed(), link) {
            link.send_or_say_why(earlier);
        }
        agreed
    }
}

/// A reply being typed in the engine's comments, which can't be a `Draft`.
fn reply(app: &WordApp) -> Option<&'static str> {
    (!app.replies_typed().is_empty()).then_some("a reply to a comment")
}

/// A word for the person's dictionary isn't on the server yet.
fn dictionary_unsaved() -> bool {
    cfg!(target_arch = "wasm32") && crate::words::unsent()
}

/// Signing out now would lose a change to the document.
fn document_unsaved(app: &WordApp) -> bool {
    #[cfg(target_arch = "wasm32")]
    if crate::server::unsaved() {
        return true;
    }
    app.session.dirty
}

/// What is half written in this tab, for Move to bin: the page's own words, or a [`reply`].
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn half_written(app: &WordApp) -> Option<&'static str> {
    starbase_design::half_written::half_written().or_else(|| reply(app))
}

/// The windows of Move to bin (card 679).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the browser's"))]
pub(crate) fn to_bin_window(ctx: &egui::Context, window: starbase_design::to_bin::Window) -> starbase_design::ui::Confirm {
    let (answer, rects) = starbase_design::to_bin::draw(ctx, starbase_design::ui::Look::pick(crate::theme::is_dark()), window);
    for (rect, which) in rects.into_iter().zip(["cancel", "ok"]) {
        target(ctx, &format!("tobin:{which}"), rect);
    }
    answer
}

/// Remembers where a menu or menu entry was drawn, for the test hook's `targets`: real-click
/// tests read the spot from there instead of guessing positions (as in Starbase Sheets).
pub(crate) fn target(ctx: &egui::Context, label: &str, rect: egui::Rect) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Targets>(egui::Id::NULL).0.insert(label.to_owned(), (pass, rect)));
}

/// The controls drawn in the latest passes: label → centre `[x, y]` in points.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn targets(ctx: &egui::Context) -> serde_json::Value {
    let all = ctx.data(|d| d.get_temp::<Targets>(egui::Id::NULL)).unwrap_or_default().0;
    let last = all.values().map(|(p, _)| *p).max().unwrap_or(0);
    let mut map: serde_json::Map<String, serde_json::Value> =
        all.into_iter().filter(|(_, (p, _))| p + 1 >= last).map(|(k, (_, r))| (k, serde_json::json!([r.center().x, r.center().y]))).collect();
    for (name, x, y) in starbase_cmdsearch::targets(ctx) {
        map.insert(name, serde_json::json!([x, y]));
    }
    serde_json::Value::Object(map)
}

/// The wording a menu entry shows, and its shortcut.
fn wording<'a>(app: &mut WordApp, flags: &Flags, item: &'a Item) -> (&'a str, &'a str) {
    match item {
        Cmd(label, _, _, keys) | Toggle(label, _, _, keys) => (*label, *keys),
        Flip(off, on, _, key) => (if is_on(app, flags, key) { *on } else { *off }, ""),
        Sub(label, _) | Choice(label, ..) => (*label, ""),
        Sep | TableGrid | CustomSpacing => ("", ""),
    }
}

/// The icon of a row of `path` ("Format › Text"; nothing for a menu of the toolbar): the shared one, or Docs' own.
pub(crate) fn row_icon(path: &str, label: &str) -> Option<&'static str> {
    menus::icon(path, label).or_else(|| icons::menu_icon_name(label))
}

/// Whether a menu has the icon column (any icon or tick in it): then every label lines up after it.
fn has_icons(items: &[Item], path: &str) -> bool {
    items.iter().any(|i| match i {
        Toggle(..) | Choice(..) => true,
        Cmd(label, ..) | Sub(label, _) => row_icon(path, label).is_some(),
        _ => false,
    })
}

/// A menu row: the icon column (an icon, a tick, or the same space blank), the label, and the
/// shortcut in grey at the right.
pub(crate) fn menu_row(ui: &Ui, icon: Option<&str>, column: bool, label: &str, keys: &str, width: f32) -> Button<'static> {
    let b = row_start(ui, icon, column, label);
    // The shortcut's stretch keeps the label at the left; without one an empty growing space
    // does (an empty shortcut text would add a space to the entry's name).
    let b =
        if keys.is_empty() { b.right_text(egui::Atom::grow()) } else { b.shortcut_text(menu_words(ui, keys, MENU_KEYS_SIZE, chrome_palette().meta)) };
    b.min_size(vec2(width, ROW))
}

/// A row that opens a submenu: Docs' `arrow_right` at the right edge (a picture, so the entry is
/// still named just by its wording). One stretch only before the arrow: with a second (an empty
/// shortcut's) the space was shared and each arrow stopped at its own distance from the label,
/// so a menu's arrows stood in two columns.
fn sub_row(ui: &Ui, icon: Option<&str>, column: bool, label: &str, width: f32) -> Button<'static> {
    let b = row_start(ui, icon, column, label);
    let b = match icons::icon_px("arrow_right", ICON) {
        Some(arrow) => b.right_text(arrow),
        None => b.right_text(egui::containers::menu::SubMenuButton::arrow_atom(Some(chrome_palette().meta))),
    };
    b.min_size(vec2(width, ROW))
}

/// A menu row's icon column (an icon, a tick, or the same space blank) and label.
fn row_start(ui: &Ui, icon: Option<&str>, column: bool, label: &str) -> Button<'static> {
    let text = menu_words(ui, label, BODY, chrome_palette().text);
    match icon.and_then(|n| icons::icon_px(n, ICON)) {
        Some(img) if column => Button::image_and_text(img, text),
        // Keeps the label lined up with its iconed neighbours.
        _ if column => match icons::icon_px("check", ICON) {
            Some(blank) => Button::image_and_text(blank.tint(Color32::TRANSPARENT), text),
            None => Button::new(text),
        },
        _ => Button::new(text),
    }
}

/// How wide a menu is: its longest label plus shortcut, the icon column and the padding (at
/// least 240 px, as Docs' shortest menus).
fn menu_width(app: &mut WordApp, ui: &Ui, flags: &Flags, items: &[Item], column: bool) -> f32 {
    let measure = |t: &str, size: f32| starbase_design::ui::menu_words_width(ui, t, size);
    let widest = items
        .iter()
        .map(|i| {
            let (label, keys) = wording(app, flags, i);
            let keys = if keys.is_empty() { 0.0 } else { 32.0 + measure(keys, MENU_KEYS_SIZE) };
            measure(label, BODY) + keys + if matches!(i, Sub(..)) { ICON + ICON_GAP + 8.0 } else { 0.0 }
        })
        .fold(0.0_f32, f32::max);
    (widest + 2.0 * ROW_INSET + if column { ICON + ICON_GAP } else { 0.0 } + 8.0).max(240.0).ceil()
}

/// A menu divider: a light line with 8 px above and below, the menu's full width.
fn menu_sep(ui: &mut Ui, width: f32) {
    ui.add_space(8.0);
    let (r, _) = ui.allocate_exact_size(vec2(width, 1.0), egui::Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, chrome_palette().menu_line));
    ui.add_space(8.0);
}

fn menu_items(app: &mut WordApp, ui: &mut Ui, flags: &mut Flags, path: &str, items: &[Item], link: Option<&Link>) {
    menu_look(ui);
    starbase_design::ui::menu_face(ui);
    let items = offered(app, items);
    let column = has_icons(items, path);
    // Every row takes the menu's full width, so the arrows and shortcuts stand in one column at
    // its right edge. The measured width can come out a little short of what a row really needs;
    // the menu then grew under the rows after it, and their arrows stood further right than the
    // ones before (looks review 2, item 6). So the width the menu really took is remembered and
    // used from the next frame on.
    let grown = ui.scope_id().with("stardocs_menu_width");
    let width = menu_width(app, ui, flags, items, column).max(ui.data(|d| d.get_temp::<f32>(grown)).unwrap_or(0.0));
    ui.set_min_width(width);
    ui.set_max_width(width);
    for item in items {
        let (label, keys) = wording(app, flags, item);
        match item {
            Cmd(_, id, p, _) => {
                let b = menu_row(ui, row_icon(path, label), column, label, keys, width);
                let r = ui.add_enabled(!row_greyed(app, link, flags.sharing, id), b);
                target(ui.ctx(), label, r.rect);
                if r.clicked() {
                    run_menu(app, ui.ctx(), flags, link, id, params(p));
                    ui.close();
                }
                // The desktop program: File › Open recent, under Open.
                #[cfg(not(target_arch = "wasm32"))]
                if *id == "file.open"
                    && let Some(link) = link
                {
                    recent_menu(ui, link, width, column);
                    server_menu(ui, link, width, column);
                }
                #[cfg(not(target_arch = "wasm32"))]
                if *id == "stardocs.about" && link.is_some() {
                    crate::updates::menu(app, ui, width, column);
                }
            }
            Toggle(_, id, key, _) => {
                // A tick in the icon column when it is on, as Docs' View menu shows.
                let tick = is_on(app, flags, key).then_some("check");
                let r = ui.add_enabled(!row_greyed(app, link, flags.sharing, id), menu_row(ui, tick, column, label, keys, width));
                target(ui.ctx(), label, r.rect);
                if r.clicked() {
                    run_menu(app, ui.ctx(), flags, link, id, json!({}));
                    ui.close();
                }
            }
            Flip(_, _, id, _) => {
                if ui.add_enabled(!greyed(app, id), menu_row(ui, None, column, label, "", width)).clicked() {
                    run_menu(app, ui.ctx(), flags, link, id, json!({}));
                    ui.close();
                }
            }
            Choice(_, id, p) => {
                let p = params(p);
                let on = crate::line_spacing::is_chosen(app, ui.ctx(), &p);
                let enabled = !greyed(app, id);
                let r = ui.add_enabled(enabled, menu_row(ui, on.then_some("check"), column, label, "", width));
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, on, label));
                target(ui.ctx(), &format!("spacing:{label}"), r.rect);
                if r.clicked() {
                    // The ticked one again changes nothing, so it leaves nothing to undo.
                    if on {
                        app.canvas.want_focus = true;
                    } else {
                        run_menu(app, ui.ctx(), flags, link, id, p);
                    }
                    ui.close();
                }
            }
            CustomSpacing => crate::line_spacing::custom_row(app, ui, ROW_INSET + if column { ICON + ICON_GAP } else { 0.0 }),
            TableGrid => {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(ROW_INSET);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        table_grid(app, ui);
                    });
                });
                ui.add_space(4.0);
            }
            Sub(_, sub) => {
                let b = sub_row(ui, row_icon(path, label), column, label, width);
                let mut b = egui::containers::menu::SubMenuButton::from_button(b);
                if sub.iter().any(|i| matches!(i, CustomSpacing)) {
                    // Its rows close the menu themselves; a click in the field must not.
                    let stay = egui::PopupCloseBehavior::CloseOnClickOutside;
                    b = b.config(egui::containers::menu::MenuConfig::find(ui).close_behavior(stay));
                }
                let (r, _) = b.ui(ui, |ui| menu_items(app, ui, flags, &format!("{path} › {label}"), sub, link));
                target(ui.ctx(), label, r.rect);
            }
            Sep => menu_sep(ui, width),
        }
    }
    let used = ui.min_rect().width().ceil();
    if used > width + 0.5 {
        ui.data_mut(|d| d.insert_temp(grown, used));
        ui.ctx().request_repaint();
    }
}

/// File › Connect to a server… / Disconnect from <server> (desktop, native.rs's dialog).
#[cfg(not(target_arch = "wasm32"))]
fn server_menu(ui: &mut Ui, link: &Link, width: f32, column: bool) {
    let server = link.server();
    let label = match &server {
        Some(url) => format!("Disconnect from {}", url.split_once("://").map_or(url.as_str(), |(_, h)| h)),
        None => "Connect to a server…".to_string(),
    };
    if ui.add(menu_row(ui, None, column, &label, "", width)).clicked() {
        link.ask_connect(server.is_none());
        ui.close();
    }
}

/// File › Open recent (desktop): the files opened lately, each in a window of its own.
#[cfg(not(target_arch = "wasm32"))]
fn recent_menu(ui: &mut Ui, link: &Link, width: f32, column: bool) {
    let recent = link.recent();
    let b = sub_row(ui, None, column, "Open recent", width);
    if recent.is_empty() {
        ui.add_enabled(false, b);
        return;
    }
    egui::containers::menu::SubMenuButton::from_button(b).ui(ui, |ui| {
        menu_look(ui);
        starbase_design::ui::menu_face(ui);
        for path in recent {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let row = menu_row(ui, None, false, &name, "", width.max(280.0));
            if ui.add(row).on_hover_text(path.display().to_string()).clicked() {
                link.open_path(path);
                ui.close();
            }
        }
    });
}

/// Docs' Insert › Table grid: hover to choose rows × columns (up to 10 × 10), click to insert.
fn table_grid(app: &mut WordApp, ui: &mut Ui) {
    const N: usize = 10;
    const CELL: f32 = 18.0;
    const GAP: f32 = 3.0;
    let id = ui.scope_id().with("stardocs_table_grid");
    let side = N as f32 * (CELL + GAP);
    let (rect, resp) = ui.allocate_exact_size(vec2(side, side), egui::Sense::click());
    named(ui, &resp, "Table size");
    // The size under the pointer, kept while the pointer is outside so the label doesn't flicker.
    let mut pick: (usize, usize) = ui.data(|d| d.get_temp(id)).unwrap_or((1, 1));
    if let Some(p) = resp.hover_pos() {
        let col = (((p.x - rect.left()) / (CELL + GAP)) as usize).min(N - 1) + 1;
        let row = (((p.y - rect.top()) / (CELL + GAP)) as usize).min(N - 1) + 1;
        pick = (row, col);
        ui.data_mut(|d| d.insert_temp(id, pick));
    }
    let painter = ui.painter();
    for r in 0..N {
        for c in 0..N {
            let min = rect.min + vec2(c as f32 * (CELL + GAP), r as f32 * (CELL + GAP));
            let cell = egui::Rect::from_min_size(min, vec2(CELL, CELL));
            let lit = r < pick.0 && c < pick.1;
            painter.rect_filled(cell, 2.0, if lit { chrome_palette().active } else { chrome_palette().card });
            painter.rect_stroke(
                cell,
                2.0,
                Stroke::new(1.0, if lit { chrome_palette().accent } else { chrome_palette().divider }),
                egui::StrokeKind::Inside,
            );
        }
    }
    ui.label(RichText::new(format!("{} × {}", pick.1, pick.0)).size(13.0).color(chrome_palette().text_dim));
    if resp.clicked() {
        run(app, "insert.table", json!({ "rows": pick.0, "cols": pick.1 }));
        ui.close();
    }
}

/// Docs' toolbar spacing: icon buttons 26 px wide (an 18 px icon and 4 px each side) with 2 px
/// between them, so the whole toolbar fits a 1400 px window.
fn tight(ui: &mut Ui) {
    let s = ui.spacing_mut();
    s.item_spacing.x = 2.0;
    s.button_padding = vec2(4.0, 2.0);
}

/// Toolbar and menu bar buttons are flat until hovered, as in Docs: a rounded 4 px grey on hover
/// and a stronger shade while pressed or while its menu is open. A selected button uses blue.
fn flat(ui: &mut Ui) {
    let w = &mut ui.visuals_mut().widgets;
    for (state, fill) in [
        (&mut w.inactive, Color32::TRANSPARENT),
        (&mut w.hovered, chrome_palette().hover),
        (&mut w.active, chrome_palette().pressed),
        (&mut w.open, chrome_palette().pressed),
    ] {
        state.bg_stroke = Stroke::NONE;
        state.weak_bg_fill = fill;
        state.corner_radius = egui::CornerRadius::same(4);
        state.expansion = 0.0;
    }
}

fn bar(ui: &mut Ui) {
    ui.add_space(4.0);
    let (r, _) = ui.allocate_exact_size(vec2(1.0, 20.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, chrome_palette().divider);
    ui.add_space(4.0);
}

/// The app switcher's pick: Drive's page for that app (`../?app=<slug>`). The desktop program has
/// no Drive, so there the logo opens a document as before.
fn go_app(link: Option<&Link>, slug: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = link;
        if slug != "docs"
            && let Some(w) = web_sys::window()
        {
            let _ = w.location().set_href(&starbase_design::topbar::switch_url("../", slug));
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = slug;
        if let Some(l) = link {
            l.home();
        }
    }
}

fn icon_button(ui: &mut Ui, name: &str, on: bool) -> egui::Response {
    let b = match icons::icon(name) {
        Some(img) => Button::image(img),
        None => Button::new(name),
    };
    // A set fill would also replace the hover and pressed fills: only a button that is on has one.
    let b = if on { b.fill(chrome_palette().active) } else { b };
    ui.add(b.corner_radius(4.0).min_size(vec2(26.0, 28.0)))
}

fn tool(app: &mut WordApp, ui: &mut Ui, icon: &str, tip: &str, id: &str, p: Value, on: bool) {
    let r = icon_button(ui, icon, on);
    named(ui, &r, tip);
    if r.on_hover_text(tip).clicked() {
        run(app, id, p);
    }
}

/// Bullet styles of the toolbar's little arrow beside the bulleted-list button (label, kind).
const BULLET_STYLES: &[(&str, &str)] = &[
    ("\u{25CF}", "bullet"),
    ("\u{25CB}", "\u{25CB}"),
    ("\u{25A0}", "\u{25A0}"),
    ("\u{25B6}", "\u{27A2}"),
    ("\u{25C6}", "\u{2756}"),
    ("\u{2605}", "\u{2605}"),
];
/// Numbering styles of the arrow beside the numbered-list button (label, kind).
const NUMBER_STYLES: &[(&str, &str)] = &[
    ("1. 2. 3.", "numbered"),
    ("1) 2) 3)", "numberedParen"),
    ("a. b. c.", "lowerLetterDot"),
    ("i. ii. iii.", "lowerRoman"),
    ("A. B. C.", "upperLetter"),
    ("1. 1.1. 1.1.1.", "legal"),
];

/// Docs' small arrow after a list button: a grid of styles applied to the caret's list.
fn list_styles(app: &mut WordApp, ui: &mut Ui, tip: &str, id: &str, styles: &[(&str, &str)]) {
    // Narrow, so the arrow reads as part of the list button before it.
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
        let arrow = starbase_design::ui::Dropdown::quiet(look, "").name(tip).colour(chrome_palette().text_dim).height(28.0);
        let r = ui.add(arrow).on_hover_text(tip);
        starbase_design::ui::menu_below(ui, &r, None, |ui| {
            egui::Grid::new(tip).spacing(vec2(4.0, 4.0)).show(ui, |ui| {
                for (i, (label, kind)) in styles.iter().enumerate() {
                    if ui.add(Button::new(RichText::new(*label).size(15.0)).min_size(vec2(64.0, 36.0))).on_hover_text(*label).clicked() {
                        run(app, id, json!({ "kind": kind, "apply": true }));
                        ui.close();
                    }
                    if i % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
        });
    });
}

fn icon_menu(ui: &mut Ui, icon: &str, tip: &str, add: impl FnOnce(&mut Ui)) {
    let img = icons::icon(icon);
    let r = match img {
        Some(img) => ui.menu_image_button(img, add).response,
        None => ui.menu_button(icon, add).response,
    };
    named(ui, &r, tip);
    r.on_hover_text(tip);
}

/// The toolbar's line spacing button: the same menu as Format › Line and paragraph spacing. Its rows close it
/// themselves, so it stays open while a value is typed or stepped. In the toolbar's "..." menu it is a submenu.
fn line_spacing_menu(app: &mut WordApp, ui: &mut Ui) {
    use egui::containers::menu::{MenuButton, MenuConfig, SubMenuButton, is_in_menu};
    let button = icons::icon("format_line_spacing").map_or_else(|| Button::new("Spacing"), Button::image);
    let config = MenuConfig::new().style(docs_menu_style()).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let mut flags = Flags::default();
    let rows = |ui: &mut Ui| menu_items(app, ui, &mut flags, "", LINE_SPACING, None);
    let r = if is_in_menu(ui) {
        SubMenuButton::from_button(button).config(config).ui(ui, rows).0
    } else {
        MenuButton::from_button(button).config(config).ui(ui, rows).0
    };
    named(ui, &r, "Line and paragraph spacing");
    target(ui.ctx(), "toolbar:line-spacing", r.rect);
    r.on_hover_text("Line and paragraph spacing");
    // The toolbar can't open Docs' own window itself: asked for as WordCraft's, `take_dialogs` opens ours.
    if let Some((id, params)) = flags.asked {
        run(app, id, params);
    }
}

/// Names a picture-only control for screen readers (and the window's tests) by its tooltip.
fn named(ui: &Ui, r: &egui::Response, name: &str) {
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
}

/// The square the drop-down arrow sits in, in Docs' zoom, style and font boxes.
const ARROW: f32 = 20.0;

/// A toolbar box of a fixed `width` showing `text` (cut short with "…" when too long) and a
/// drop-down arrow that opens a menu, as Docs' zoom, style and font boxes do. The menu's rows
/// are flat and full width.
fn drop_menu(ui: &mut Ui, text: &str, width: f32, add: impl FnOnce(&mut Ui)) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 28.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
        let p = ui.painter();
        if open || resp.is_pointer_button_down_on() {
            p.rect_filled(rect, 4.0, chrome_palette().pressed);
        } else if resp.hovered() {
            p.rect_filled(rect, 4.0, chrome_palette().hover);
        }
        let room = rect.width() - 6.0 - ARROW - 2.0;
        let galley = egui::WidgetText::from(RichText::new(text).size(14.0).color(chrome_palette().text_dim)).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            room,
            egui::TextStyle::Button,
        );
        p.galley(egui::pos2(rect.left() + 6.0, rect.center().y - galley.size().y / 2.0), galley, chrome_palette().text_dim);
        let centre = egui::pos2(rect.right() - 2.0 - ARROW / 2.0, rect.center().y);
        starbase_design::ui::paint_dropdown_arrow(ui.painter(), centre, chrome_palette().text_dim);
    }
    starbase_design::ui::menu_below(ui, &resp, Some(docs_menu_style()), |ui| {
        menu_look(ui);
        ui.with_layout(Layout::top_down_justified(Align::LEFT), add);
    });
    resp
}

/// The shared font size box (design crate), applied through Docs' own command.
fn size_box(app: &mut WordApp, ui: &mut Ui, size: f64) {
    let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
    let shown = if size > 0.0 { starbase_design::ui::SizeShown::Size(size) } else { starbase_design::ui::SizeShown::Mixed };
    let out = starbase_design::ui::size_box(ui, look, shown);
    if let Some(v) = out.chosen {
        run(app, "format.size", json!({ "size": v }));
    }
    if out.done {
        app.canvas.want_focus = true;
    }
}

fn palette<'a>(ui: &mut Ui, colours: impl Iterator<Item = (&'a str, &'a str)>, mut pick: impl FnMut(&str)) {
    let all: Vec<_> = colours.collect();
    egui::Grid::new(ui.next_auto_id()).spacing(vec2(4.0, 4.0)).show(ui, |ui| {
        for (i, (value, hex)) in all.iter().enumerate() {
            let c = u32::from_str_radix(hex, 16).unwrap_or(0);
            let colour = Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
            let (r, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::click());
            ui.painter().circle_filled(r.center(), 9.0, colour);
            ui.painter().circle_stroke(r.center(), 9.0, Stroke::new(1.0, chrome_palette().divider));
            if resp.on_hover_text(*value).clicked() {
                pick(value);
                ui.close();
            }
            if i % 10 == 9 {
                ui.end_row();
            }
        }
    });
}

/// Whether leaving the page now would lose something: the editor's unsaved flag, a save still in the
/// browser's picker, or one not yet on the server. All saved: never prompt.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn should_guard_unload(dirty: bool, save_pending: bool, server_unsaved: bool) -> bool {
    dirty || save_pending || server_unsaved
}

impl Shell {
    /// Keeps View › Comments options and WordCraft in step, every frame. A choice just made in
    /// the menu, or restored for a document just opened, is given to WordCraft: the side-bar open
    /// or shut, and cards, icons or nothing right of the page. After that WordCraft's own changes
    /// are followed: the comments button and the side-bar's close button open and shut the
    /// side-bar (closing it goes back to the choice before it), and a comment added while
    /// comments are hidden shows them again.
    fn settle_comments(&mut self, app: &mut WordApp) {
        let doc = app.session.document_id();
        let mut pick = self.flags.comments;
        if self.comments_given.at != Some((doc, pick)) {
            app.session.view.comments_pane = pick == Comments::SideBar;
            app.set_comments_beside(pick.beside());
        } else if app.session.view.comments_pane != (pick == Comments::SideBar) {
            pick = if app.session.view.comments_pane { Comments::SideBar } else { self.comments_given.back };
            app.set_comments_beside(pick.beside());
        } else if pick == Comments::Hidden && app.comments_beside() != CommentsBeside::Hidden {
            pick = Comments::Expanded;
        }
        if pick != Comments::SideBar {
            self.comments_given.back = pick;
        }
        self.flags.comments = pick;
        self.comments_given.at = Some((doc, pick));
    }
}

#[cfg(test)]
mod share_rule_tests {
    fn share_allowed(view_only: bool, comment_only: bool) -> bool {
        starbase_design::share_rule::enabled(view_only, comment_only, true)
    }

    #[test]
    fn viewer_and_commenter_greyed_editor_enabled() {
        assert!(!share_allowed(true, false), "viewer greyed");
        assert!(!share_allowed(false, true), "commenter greyed");
        assert!(share_allowed(false, false), "editor/owner enabled");
    }

    /// Card 159 E: the whole (role x owner) table, pinned on main's behaviour before the rule moved.
    /// (role, is the owner, Share enabled). Docs asks "view only / comment only" flags, never the role.
    #[test]
    fn greying_table_by_role() {
        let flags = |role: &str| match role {
            "viewer" => (true, false),
            "commenter" => (false, true),
            _ => (false, false),
        };
        for (role, owner, enabled) in
            [("viewer", false, false), ("commenter", false, false), ("editor", false, true), ("editor", true, true), ("owner", true, true)]
        {
            let (v, c) = flags(role);
            assert_eq!(share_allowed(v, c), enabled, "Docs {role} owner={owner}");
        }
    }

    /// Docs' header: viewer and commenter see Share greyed and the note on click; an editor opens it.
    #[test]
    fn header_viewer_greyed_with_note_editor_enabled() {
        use starbase_design::header::{Share, ShareProbe, probe_share};
        let state = |v, c| Some(Share { enabled: share_allowed(v, c), shared_with: None });
        let greyed = ShareProbe { shown: true, opened: false, note: true };
        assert_eq!(probe_share(state(true, false)), greyed, "viewer");
        assert_eq!(probe_share(state(false, true)), greyed, "commenter");
        assert_eq!(probe_share(state(false, false)), ShareProbe { shown: true, opened: true, note: false }, "editor");
    }
}

/// 16 random hex digits: one New popup's token (kept across retries, so a retry makes no second file).
fn new_token() -> String {
    #[cfg(target_arch = "wasm32")]
    let (a, b) = ((js_sys::Math::random() * 4_294_967_296.0) as u64, (js_sys::Math::random() * 4_294_967_296.0) as u64);
    #[cfg(not(target_arch = "wasm32"))]
    let (a, b) = {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        (t & 0xffff_ffff, t >> 32)
    };
    format!("{:016x}", (a << 32) | (b & 0xffff_ffff))
}

#[cfg(test)]
mod shared_menu_tests {
    /// The right-click menus use the design crate's shared rows (call-site count), and the host
    /// hook is installed, so Docs' right-click looks like Sheets'.
    #[test]
    fn right_click_menus_use_the_shared_rows() {
        let src = include_str!("shell.rs");
        let body = &src[..src.find("mod shared_menu_tests").unwrap()];
        for (part, at_least) in [("ui::menu_row_button(", 1), ("ui::menu_sub_button(", 1), ("ui::menu_divider(", 1), ("ui::menu_style(", 1)] {
            assert!(body.matches(part).count() >= at_least, "{part} not used by Docs' right-click menus");
        }
        assert!(body.contains("app.set_menu_look(Some(MENU_LOOK))"), "the shared look is not installed");
        assert!(body.contains("context_items(app, ui, IMAGE)"), "the picture items don't use the shared rows");
    }
}

#[cfg(test)]
mod s7b_flags_tests {
    use super::*;

    /// The first frames (sync runs twice a frame, the second time with the frame's start as
    /// `before`) must not send the defaults back as the person's choice: it would beat the
    /// account's switches on a computer with nothing stored (found by the browser check).
    #[test]
    fn s7b_first_frames_never_write_the_default_view_switches() {
        let mut f = Flags::default();
        for _ in 0..3 {
            let before = f.clone();
            f.sync(&before);
            f.sync(&before);
        }
        assert!(f.loaded);
        assert_eq!(store::get(FLAGS_KEY), None, "nothing written by Docs itself");
        let before = f.clone();
        f.pages = Pages::Two;
        f.sync(&before);
        assert_eq!(store::get(FLAGS_KEY).as_deref(), Some("words,pages2"), "a real change is written");
    }
}
