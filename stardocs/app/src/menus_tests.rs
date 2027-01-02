//! Card 639: Docs' File, Edit, View, Insert, Format and Help are the shared menus (`starbase_design::menus`),
//! and every row still does what it did before.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use egui::{Id, Key, Modifiers};
use egui_kittest::Harness;
use serde_json::json;
use starbase_design::menus::{self, Seen};

use crate::shell::{self, Item, MENUS};
use crate::shell_tests::{Win, close_menus, is_greyed, keys, menu, steps, type_text, window};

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

/// The rows of a menu as the shared check reads them.
fn seen(path: &str, items: &'static [Item]) -> Vec<Seen<'static>> {
    items
        .iter()
        .map(|i| match i {
            Item::Cmd(name, _, _, keys) => Seen::Row { name, icon: shell::row_icon(path, name), keys },
            Item::Toggle(name, _, _, keys) => Seen::Tick { name, keys },
            Item::Flip(name, ..) | Item::Choice(name, ..) => Seen::Tick { name, keys: "" },
            Item::Sub(name, _) => Seen::Sub { name, icon: shell::row_icon(path, name) },
            Item::TableGrid => Seen::Tick { name: "(the grid of a new table)", keys: "" },
            Item::CustomSpacing => Seen::Tick { name: "(a spacing of your own)", keys: "" },
            Item::Sep => Seen::Line,
        })
        .collect()
}

/// Docs has every shared row, so none is excused.
#[test]
fn the_menus_are_the_shared_ones() {
    let mut bad = Vec::new();
    for (path, items) in all_menus() {
        bad.extend(menus::check("Docs", &path, &seen(&path, items), &[]));
    }
    assert_eq!(bad, Vec::<String>::new());
    for (path, _) in menus::ALL {
        assert!(all_menus().iter().any(|(p, _)| p == path), "Docs has no menu {path}");
    }
}

/// Docs' own rows have their places beside the shared ones.
#[test]
fn docs_own_rows_stand_in_their_places() {
    let names = |menu: &str| -> Vec<&'static str> {
        let items = MENUS.iter().find(|(m, _)| *m == menu).unwrap().1;
        seen(menu, items)
            .iter()
            .map(|r| match r {
                Seen::Row { name, .. } | Seen::Tick { name, .. } | Seen::Sub { name, .. } => *name,
                Seen::Line => "|",
            })
            .collect()
    };
    #[rustfmt::skip]
    assert_eq!(names("File"), [
        "New document", "Open", "Make a copy", "Save as template", "|", "Share", "Download", "Rename", "Move to bin", "|",
        "Version history", "Document details", "Settings", "|", "Page setup", "Print",
    ]);
    let view = names("View");
    assert_eq!(view[view.len() - 3..], ["|", "Show the menus", "Full screen"]);
    #[rustfmt::skip]
    assert_eq!(names("Insert")[..11], [
        "Image", "Table", "Chart", "Drawing", "Emoji", "Date", "|", "Link", "Comment", "Special characters", "|",
    ]);
    let format = names("Format");
    assert_eq!(format[format.len() - 3..], ["Page border", "|", "Clear formatting"]);
}

#[test]
fn every_icon_of_a_menu_has_a_file() {
    let mut bad = Vec::new();
    for (path, items) in all_menus() {
        for row in seen(&path, items) {
            if let Seen::Row { name, icon: Some(icon), .. } | Seen::Sub { name, icon: Some(icon) } = row
                && crate::icons::icon(icon).is_none()
            {
                bad.push(format!("{path} › {name}: {icon}"));
            }
        }
    }
    assert_eq!(bad, Vec::<String>::new());
}

/// Docs draws an icon's own colour, and changes that one colour in dark mode: a white one is lost on a white menu.
#[test]
fn every_icon_has_the_colour_that_docs_draws() {
    let bad: Vec<&str> =
        crate::icons::ICONS.iter().filter(|(_, svg)| !String::from_utf8_lossy(svg).contains(r##"fill="#444746""##)).map(|(name, _)| *name).collect();
    assert_eq!(bad, Vec::<&str>::new());
}

/// The menu bar alone takes its icons by menu: a row of the same name in a right-click menu keeps its look.
#[test]
fn the_other_menus_keep_their_icons() {
    for (name, icon) in [("Share", None), ("Version history", None), ("Chart", None), ("Left", Some("format_align_left")), ("Table", Some("table"))] {
        assert_eq!(crate::icons::menu_icon_name(name), icon, "{name}");
        assert_eq!(shell::row_icon("", name), icon, "{name}");
    }
}

/// Every row as it was before the menus became the shared ones: row, command, its settings, keys.
#[rustfmt::skip]
const BEFORE: &[(&str, &str, &str, &str)] = &[
    ("File › New document", "file.new", "{}", ""),
    ("File › Open", "file.open", "{}", "Ctrl+O"),
    ("File › Make a copy", "stardocs.makeCopy", "{}", ""),
    ("File › Save as template", "stardocs.saveTemplate", "{}", ""),
    ("File › Download › Microsoft Word (.docx)", "stardocs.download", "{}", ""),
    ("File › Download › Word, without names", "stardocs.withoutNames", "{}", ""),
    ("File › Download › OpenDocument format (.odt)", "stardocs.downloadAs", r#"{"ext":"odt"}"#, ""),
    ("File › Download › Rich Text Format (.rtf)", "stardocs.downloadAs", r#"{"ext":"rtf"}"#, ""),
    ("File › Download › PDF document (.pdf)", "file.exportPdf", r#"{"markup":false}"#, ""),
    ("File › Download › PDF, without names", "stardocs.withoutNames", r#"{"ext":"pdf"}"#, ""),
    ("File › Download › Plain text (.txt)", "stardocs.downloadAs", r#"{"ext":"txt"}"#, ""),
    ("File › Download › Web page (.html)", "stardocs.downloadAs", r#"{"ext":"html"}"#, ""),
    ("File › Download › Markdown (.md)", "stardocs.downloadAs", r#"{"ext":"md"}"#, ""),
    ("File › Rename", "stardocs.rename", "{}", ""),
    ("File › Version history › Name current version", "stardocs.nameVersion", "{}", ""),
    ("File › Version history › See version history", "stardocs.versionHistory", "{}", "Ctrl+Alt+Shift+H"),
    ("File › Document details", "stardocs.details", "{}", ""),
    ("File › Move to bin", "stardocs.bin", "{}", ""),
    ("File › Settings", "stardocs.settings", "{}", ""),
    ("File › Page setup", "stardocs.pageSetup", "{}", ""),
    ("File › Print", "file.print", "{}", "Ctrl+P"),
    ("Edit › Undo", "edit.undo", "{}", "Ctrl+Z"),
    ("Edit › Redo", "edit.redo", "{}", "Ctrl+Y"),
    ("Edit › Cut", "edit.cut", "{}", "Ctrl+X"),
    ("Edit › Copy", "edit.copy", "{}", "Ctrl+C"),
    ("Edit › Paste", "edit.paste", "{}", "Ctrl+V"),
    ("Edit › Paste without formatting", "edit.pasteText", "{}", "Ctrl+Shift+V"),
    ("Edit › Select all", "select.all", "{}", "Ctrl+A"),
    ("Edit › Find and replace", "ui.dialog:replace", "{}", "Ctrl+H"),
    ("View › Mode › Editing: edit the document directly", "stardocs.editing", "{}", ""),
    ("View › Mode › Suggesting: edits become suggestions", "stardocs.suggesting", "{}", ""),
    ("View › Mode › Viewing: read the text with all suggestions accepted", "stardocs.viewing", "{}", ""),
    ("View › Print layout", "view.printLayout", "{}", ""),
    ("View › Show ruler", "view.ruler", "{}", ""),
    ("View › Show outline", "view.navigationPane", "{}", "Ctrl+Alt+H"),
    ("View › Comments options › Hide comments", "stardocs.commentsHide", "{}", ""),
    ("View › Comments options › Minimise comments", "stardocs.commentsMinimise", "{}", ""),
    ("View › Comments options › Expand comments", "stardocs.commentsExpand", "{}", ""),
    ("View › Comments options › Show comment side-bar", "stardocs.commentsSideBar", "{}", ""),
    ("View › Show details bar", "stardocs.words", "{}", ""),
    ("View › Show non-printing characters", "view.marks", "{}", "Ctrl+8"),
    ("View › Show the menus", "stardocs.compact", "{}", "Ctrl+Shift+F"),
    ("View › Page colour in dark mode...", "stardocs.pageColour", "{}", ""),
    ("View › Zoom in", "view.zoomIn", "{}", ""),
    ("View › Zoom out", "view.zoomOut", "{}", ""),
    ("View › Fit page width", "view.zoom", r#"{"value":"pageWidth"}"#, ""),
    ("View › Pages side by side › 1 page", "stardocs.pages1", "{}", ""),
    ("View › Pages side by side › 2 pages", "stardocs.pages2", "{}", ""),
    ("View › Pages side by side › Auto: as many as fit", "stardocs.pagesAuto", "{}", ""),
    ("View › Full screen", "view.fullScreen", "{}", "F11"),
    ("Insert › Image", "insert.picture", "{}", ""),
    ("Insert › Drawing › New drawing canvas", "insert.canvas", "{}", ""),
    ("Insert › Drawing › Rectangle", "insert.shape", r#"{"kind":"rectangle"}"#, ""),
    ("Insert › Drawing › Rounded rectangle", "insert.shape", r#"{"kind":"roundedRectangle"}"#, ""),
    ("Insert › Drawing › Ellipse", "insert.shape", r#"{"kind":"ellipse"}"#, ""),
    ("Insert › Drawing › Triangle", "insert.shape", r#"{"kind":"triangle"}"#, ""),
    ("Insert › Drawing › Diamond", "insert.shape", r#"{"kind":"diamond"}"#, ""),
    ("Insert › Drawing › Star", "insert.shape", r#"{"kind":"star"}"#, ""),
    ("Insert › Drawing › Heart", "insert.shape", r#"{"kind":"heart"}"#, ""),
    ("Insert › Drawing › Line", "insert.shape", r#"{"kind":"line"}"#, ""),
    ("Insert › Drawing › Arrow", "insert.shape", r#"{"kind":"arrow"}"#, ""),
    ("Insert › Chart › Column", "insert.chart", r#"{"type":"column"}"#, ""),
    ("Insert › Chart › Bar", "insert.chart", r#"{"type":"bar"}"#, ""),
    ("Insert › Chart › Line", "insert.chart", r#"{"type":"line"}"#, ""),
    ("Insert › Chart › Area", "insert.chart", r#"{"type":"area"}"#, ""),
    ("Insert › Chart › Pie", "insert.chart", r#"{"type":"pie"}"#, ""),
    ("Insert › Chart › Scatter", "insert.chart", r#"{"type":"scatter"}"#, ""),
    ("Insert › Emoji", "stardocs.emoji", "{}", ""),
    ("Insert › Table › Table options", "ui.dialog:insertTable", "{}", ""),
    ("Insert › Date", "insert.dateTime", r#"{"format":"d MMMM yyyy"}"#, ""),
    ("Insert › Link", "ui.dialog:link", "{}", "Ctrl+K"),
    ("Insert › Comment", "review.newComment", "{}", "Ctrl+Alt+M"),
    ("Insert › Horizontal line", "insert.horizontalLine", "{}", ""),
    ("Insert › Break › Page break", "insert.pageBreak", "{}", "Ctrl+Enter"),
    ("Insert › Break › Column break", "text.columnBreak", "{}", "Ctrl+Shift+Enter"),
    ("Insert › Break › Section break (next page)", "layout.break", r#"{"kind":"nextPage"}"#, ""),
    ("Insert › Break › Section break (continuous)", "layout.break", r#"{"kind":"continuous"}"#, ""),
    ("Insert › Headers and footers › Header", "insert.editHeader", "{}", ""),
    ("Insert › Headers and footers › Footer", "insert.editFooter", "{}", ""),
    ("Insert › Headers and footers › Different first page", "layout.differentFirstPage", "{}", ""),
    ("Insert › Headers and footers › Different odd and even", "layout.differentOddEven", "{}", ""),
    ("Insert › Headers and footers › Remove header", "insert.removeHeader", "{}", ""),
    ("Insert › Headers and footers › Remove footer", "insert.removeFooter", "{}", ""),
    ("Insert › Page numbers › Top of page", "insert.pageNumber", r#"{"position":"top","align":"right"}"#, ""),
    ("Insert › Page numbers › Bottom of page", "insert.pageNumber", r#"{"position":"bottom","align":"right"}"#, ""),
    ("Insert › Page numbers › Page count", "insert.field", r#"{"instr":"NUMPAGES"}"#, ""),
    ("Insert › Page numbers › Number format › 1, 2, 3", "layout.pageNumberFormat", r#"{"format":"decimal"}"#, ""),
    ("Insert › Page numbers › Number format › i, ii, iii", "layout.pageNumberFormat", r#"{"format":"lowerRoman"}"#, ""),
    ("Insert › Page numbers › Number format › I, II, III", "layout.pageNumberFormat", r#"{"format":"upperRoman"}"#, ""),
    ("Insert › Page numbers › Number format › a, b, c", "layout.pageNumberFormat", r#"{"format":"lowerLetter"}"#, ""),
    ("Insert › Page numbers › Number format › A, B, C", "layout.pageNumberFormat", r#"{"format":"upperLetter"}"#, ""),
    ("Insert › Page numbers › More options", "ui.dialog:pageNumbers", "{}", ""),
    ("Insert › Footnote", "references.footnote", "{}", "Ctrl+Alt+F"),
    ("Insert › Special characters", "insert.symbol", "{}", ""),
    ("Insert › Equation", "insert.equation", "{}", ""),
    ("Insert › Bookmark", "ui.dialog:bookmark", "{}", ""),
    ("Insert › Table of contents › With page numbers", "references.toc", r#"{"pageNumbers":true,"hyperlinks":true}"#, ""),
    ("Insert › Table of contents › With links", "references.toc", r#"{"pageNumbers":false,"hyperlinks":true}"#, ""),
    ("Insert › Table of contents › Update table of contents", "references.updateToc", "{}", ""),
    ("Insert › Table of contents › Delete table of contents", "references.removeToc", "{}", ""),
    ("Format › Text › Bold", "format.bold", "{}", "Ctrl+B"),
    ("Format › Text › Italic", "format.italic", "{}", "Ctrl+I"),
    ("Format › Text › Underline", "format.underline", "{}", "Ctrl+U"),
    ("Format › Text › Strikethrough", "format.strikethrough", "{}", "Ctrl+Shift+X"),
    ("Format › Text › Small caps", "format.smallCaps", "{}", ""),
    ("Format › Text › Superscript", "format.superscript", "{}", "Ctrl+."),
    ("Format › Text › Subscript", "format.subscript", "{}", "Ctrl+,"),
    ("Format › Text › Size › Increase font size", "format.growFont1", "{}", "Ctrl+Shift+."),
    ("Format › Text › Size › Decrease font size", "format.shrinkFont1", "{}", "Ctrl+Shift+,"),
    ("Format › Text › Capitalisation › lowercase", "format.changeCase", r#"{"mode":"lower"}"#, ""),
    ("Format › Text › Capitalisation › UPPERCASE", "format.changeCase", r#"{"mode":"upper"}"#, ""),
    ("Format › Text › Capitalisation › Title Case", "format.changeCase", r#"{"mode":"title"}"#, ""),
    ("Format › Paragraph styles › Normal text › Apply 'Normal text'", "para.style", r#"{"style":"Normal"}"#, "Ctrl+Alt+0"),
    ("Format › Paragraph styles › Normal text › Update 'Normal text' to match", "styles.updateToMatch", r#"{"style":"Normal"}"#, ""),
    ("Format › Paragraph styles › Title › Apply 'Title'", "para.style", r#"{"style":"Title"}"#, ""),
    ("Format › Paragraph styles › Title › Update 'Title' to match", "styles.updateToMatch", r#"{"style":"Title"}"#, ""),
    ("Format › Paragraph styles › Subtitle › Apply 'Subtitle'", "para.style", r#"{"style":"Subtitle"}"#, ""),
    ("Format › Paragraph styles › Subtitle › Update 'Subtitle' to match", "styles.updateToMatch", r#"{"style":"Subtitle"}"#, ""),
    ("Format › Paragraph styles › Heading 1 › Apply 'Heading 1'", "para.style", r#"{"style":"Heading 1"}"#, "Ctrl+Alt+1"),
    ("Format › Paragraph styles › Heading 1 › Update 'Heading 1' to match", "styles.updateToMatch", r#"{"style":"Heading 1"}"#, ""),
    ("Format › Paragraph styles › Heading 2 › Apply 'Heading 2'", "para.style", r#"{"style":"Heading 2"}"#, "Ctrl+Alt+2"),
    ("Format › Paragraph styles › Heading 2 › Update 'Heading 2' to match", "styles.updateToMatch", r#"{"style":"Heading 2"}"#, ""),
    ("Format › Paragraph styles › Heading 3 › Apply 'Heading 3'", "para.style", r#"{"style":"Heading 3"}"#, "Ctrl+Alt+3"),
    ("Format › Paragraph styles › Heading 3 › Update 'Heading 3' to match", "styles.updateToMatch", r#"{"style":"Heading 3"}"#, ""),
    ("Format › Paragraph styles › Heading 4 › Apply 'Heading 4'", "para.style", r#"{"style":"Heading 4"}"#, "Ctrl+Alt+4"),
    ("Format › Paragraph styles › Heading 4 › Update 'Heading 4' to match", "styles.updateToMatch", r#"{"style":"Heading 4"}"#, ""),
    ("Format › Paragraph styles › Heading 5 › Apply 'Heading 5'", "para.style", r#"{"style":"Heading 5"}"#, "Ctrl+Alt+5"),
    ("Format › Paragraph styles › Heading 5 › Update 'Heading 5' to match", "styles.updateToMatch", r#"{"style":"Heading 5"}"#, ""),
    ("Format › Paragraph styles › Heading 6 › Apply 'Heading 6'", "para.style", r#"{"style":"Heading 6"}"#, "Ctrl+Alt+6"),
    ("Format › Paragraph styles › Heading 6 › Update 'Heading 6' to match", "styles.updateToMatch", r#"{"style":"Heading 6"}"#, ""),
    ("Format › Paragraph styles › Styles", "stardocs.styles", "{}", ""),
    ("Format › Paragraph styles › Options › Save as my default styles", "stardocs.saveMyStyles", "{}", ""),
    ("Format › Paragraph styles › Options › Use my default styles", "stardocs.useMyStyles", "{}", ""),
    ("Format › Paragraph styles › Options › Reset styles", "stardocs.resetStyles", "{}", ""),
    ("Format › Align and indent › Left", "para.alignLeft", "{}", "Ctrl+L"),
    ("Format › Align and indent › Centre", "para.alignCenter", "{}", "Ctrl+E"),
    ("Format › Align and indent › Right", "para.alignRight", "{}", "Ctrl+R"),
    ("Format › Align and indent › Justified", "para.justify", "{}", "Ctrl+J"),
    ("Format › Align and indent › Increase indent", "para.indent", "{}", "Ctrl+]"),
    ("Format › Align and indent › Decrease indent", "para.outdent", "{}", "Ctrl+["),
    ("Format › Align and indent › Indentation options…", "ui.dialog:paragraph", "{}", ""),
    ("Format › Line and paragraph spacing › Single", "para.lineSpacing", r#"{"value":1.0}"#, ""),
    ("Format › Line and paragraph spacing › 1.15", "para.lineSpacing", r#"{"value":1.15}"#, ""),
    ("Format › Line and paragraph spacing › 1.25", "para.lineSpacing", r#"{"value":1.25}"#, ""),
    ("Format › Line and paragraph spacing › 1.5", "para.lineSpacing", r#"{"value":1.5}"#, ""),
    ("Format › Line and paragraph spacing › 1.75", "para.lineSpacing", r#"{"value":1.75}"#, ""),
    ("Format › Line and paragraph spacing › Double", "para.lineSpacing", r#"{"value":2.0}"#, ""),
    ("Format › Line and paragraph spacing › 2.5", "para.lineSpacing", r#"{"value":2.5}"#, ""),
    ("Format › Line and paragraph spacing › Triple", "para.lineSpacing", r#"{"value":3.0}"#, ""),
    ("Format › Line and paragraph spacing › Add space before paragraph", "para.addSpaceBefore", "{}", ""),
    ("Format › Line and paragraph spacing › Add space after paragraph", "para.removeSpaceAfter", "{}", ""),
    ("Format › Line and paragraph spacing › Paragraph…", "ui.dialog:paragraph", "{}", ""),
    ("Format › Line and paragraph spacing › Keep with next", "para.keepNext", "{}", ""),
    ("Format › Line and paragraph spacing › Keep lines together", "para.keepLines", "{}", ""),
    ("Format › Columns › One", "stardocs.columns1", "{}", ""),
    ("Format › Columns › Two", "stardocs.columns2", "{}", ""),
    ("Format › Columns › Three", "stardocs.columns3", "{}", ""),
    ("Format › Columns › More options…", "ui.dialog:columns", "{}", ""),
    ("Format › Bullets and numbering › Bulleted list", "para.bullets", "{}", "Ctrl+Shift+8"),
    ("Format › Bullets and numbering › Numbered list", "para.numbering", "{}", "Ctrl+Shift+7"),
    ("Format › Bullets and numbering › Checklist", "list.checklist", "{}", "Ctrl+Shift+9"),
    ("Format › Bullets and numbering › Bullet style › Disc, circle, square", "para.bullets", r#"{"kind":"bullet"}"#, ""),
    ("Format › Bullets and numbering › Bullet style › Diamond", "para.bullets", r#"{"kind":"❖"}"#, ""),
    ("Format › Bullets and numbering › Bullet style › Arrowhead", "para.bullets", r#"{"kind":"➢"}"#, ""),
    ("Format › Bullets and numbering › Bullet style › Arrow", "para.bullets", r#"{"kind":"➔"}"#, ""),
    ("Format › Bullets and numbering › Bullet style › Star", "para.bullets", r#"{"kind":"★"}"#, ""),
    ("Format › Bullets and numbering › Bullet style › Square", "para.bullets", r#"{"kind":"■"}"#, ""),
    ("Format › Bullets and numbering › Bullet style › Dash", "para.bullets", r#"{"kind":"–"}"#, ""),
    ("Format › Bullets and numbering › Numbering style › 1.  2.  3.", "para.numbering", r#"{"kind":"numbered"}"#, ""),
    ("Format › Bullets and numbering › Numbering style › 1)  2)  3)", "para.numbering", r#"{"kind":"numberedParen"}"#, ""),
    ("Format › Bullets and numbering › Numbering style › A.  B.  C.", "para.numbering", r#"{"kind":"upperLetter"}"#, ""),
    ("Format › Bullets and numbering › Numbering style › a.  b.  c.", "para.numbering", r#"{"kind":"lowerLetterDot"}"#, ""),
    ("Format › Bullets and numbering › Numbering style › i.  ii.  iii.", "para.numbering", r#"{"kind":"lowerRoman"}"#, ""),
    ("Format › Bullets and numbering › Numbering style › 1.  a.  i.", "para.numbering", r#"{"kind":"outline"}"#, ""),
    ("Format › Bullets and numbering › List options › Restart numbering", "stardocs.restartNumbering", "{}", ""),
    ("Format › Table › Insert row above", "table.insertRowAbove", "{}", ""),
    ("Format › Table › Insert row below", "table.insertRowBelow", "{}", ""),
    ("Format › Table › Insert column left", "table.insertColumnLeft", "{}", ""),
    ("Format › Table › Insert column right", "table.insertColumnRight", "{}", ""),
    ("Format › Table › Delete row", "table.deleteRow", "{}", ""),
    ("Format › Table › Delete column", "table.deleteColumn", "{}", ""),
    ("Format › Table › Delete table", "table.deleteTable", "{}", ""),
    ("Format › Table › Merge cells", "table.merge", "{}", ""),
    ("Format › Table › Split cells", "table.split", "{}", ""),
    ("Format › Table › Distribute rows", "table.distributeRows", "{}", ""),
    ("Format › Table › Distribute columns", "table.distributeColumns", "{}", ""),
    ("Format › Table › Pin header row", "table.repeatHeader", "{}", ""),
    ("Format › Table › Table properties", "table.properties", "{}", ""),
    ("Format › Image › Crop image", "ui.crop", "{}", ""),
    ("Format › Image › Size and rotation", "picture.size", "{}", ""),
    ("Format › Image › Rotate › Rotate clockwise 90°", "arrange.rotate", r#"{"direction":"right"}"#, ""),
    ("Format › Image › Rotate › Rotate anticlockwise 90°", "arrange.rotate", r#"{"direction":"left"}"#, ""),
    ("Format › Image › Rotate › Flip horizontally", "arrange.rotate", r#"{"direction":"flipHorizontal"}"#, ""),
    ("Format › Image › Rotate › Flip vertically", "arrange.rotate", r#"{"direction":"flipVertical"}"#, ""),
    ("Format › Image › Text wrapping › In line with text", "arrange.wrap", r#"{"wrap":"inline"}"#, ""),
    ("Format › Image › Text wrapping › Wrap text", "arrange.wrap", r#"{"wrap":"square"}"#, ""),
    ("Format › Image › Text wrapping › Break text", "arrange.wrap", r#"{"wrap":"topAndBottom"}"#, ""),
    ("Format › Image › Text wrapping › Behind text", "arrange.wrap", r#"{"wrap":"behindText"}"#, ""),
    ("Format › Image › Text wrapping › In front of text", "arrange.wrap", r#"{"wrap":"inFrontOfText"}"#, ""),
    ("Format › Image › Alt text", "view.altTextPane", r#"{"value":true}"#, ""),
    ("Format › Image › Replace image", "ui.changePicture", "{}", ""),
    ("Format › Image › Reset image", "picture.reset", "{}", ""),
    ("Format › Borders and shading", "stardocs.borders", "{}", ""),
    ("Format › Page border", "stardocs.pageBorder", "{}", ""),
    ("Format › Clear formatting", "format.clear", "{}", "Ctrl+\\"),
    ("Tools › Spelling and grammar", "review.spelling", "{}", ""),
    ("Tools › AutoCorrect…", "tools.autocorrect", "{}", ""),
    ("Tools › Word count", "ui.dialog:wordCount", "{}", "Ctrl+Shift+C"),
    ("Tools › Suggesting (track changes)", "review.trackChanges", "{}", ""),
    ("Tools › Synonyms on double-click", "stardocs.synonyms", "{}", ""),
    ("Tools › Review suggestions", "view.commentsPane", r#"{"value":true}"#, ""),
    ("Tools › Review suggested edits › Accept suggestion", "review.accept", r#"{"group": true}"#, ""),
    ("Tools › Review suggested edits › Reject suggestion", "review.reject", r#"{"group": true}"#, ""),
    ("Tools › Review suggested edits › Next suggestion", "review.nextChange", "{}", ""),
    ("Tools › Review suggested edits › Previous suggestion", "review.previousChange", "{}", ""),
    ("Tools › Review suggested edits › Accept all", "review.acceptAll", "{}", ""),
    ("Tools › Review suggested edits › Reject all", "review.rejectAll", "{}", ""),
    ("Tools › Citations › Citation style › MLA", "references.citationStyle", r#"{"style":"MLA"}"#, ""),
    ("Tools › Citations › Citation style › APA", "references.citationStyle", r#"{"style":"APA"}"#, ""),
    ("Tools › Citations › Citation style › Chicago", "references.citationStyle", r#"{"style":"Chicago"}"#, ""),
    ("Tools › Citations › Citation style › Harvard", "references.citationStyle", r#"{"style":"Harvard (Anglia)"}"#, ""),
    ("Tools › Citations › Add citation source", "references.citation", "{}", ""),
    ("Tools › Citations › Manage sources", "references.sources", "{}", ""),
    ("Tools › Citations › Insert bibliography", "references.bibliography", "{}", ""),
    ("Tools › Read aloud", "review.readAloud", "{}", ""), // the desktop window only
    ("Help › Search the menus", "tools.search", "{}", "Alt+/"),
    ("Help › Keyboard shortcuts", "stardocs.shortcuts", "{}", "Ctrl+/"),
    ("Help › About Starbase", "stardocs.about", "{}", ""),
];

/// What came on purpose.
const NEW: [(&str, &str, &str, &str); 1] = [("File › Share", "stardocs.share", "{}", "")];

#[test]
fn each_row_still_runs_its_own_command() {
    let mut want: Vec<[String; 4]> =
        BEFORE.iter().chain(&NEW).map(|(row, id, params, keys)| [row, id, params, keys].map(|s| s.to_string())).collect();
    want.sort();
    let h = window(1400.0);
    let mut now: Vec<[String; 4]> =
        shell::menu_commands(&h.state().app).into_iter().map(|(row, id, params, keys)| [row, id.into(), params.into(), keys.into()]).collect();
    now.sort();
    assert_eq!(now, want);
}

fn status(h: &Harness<'static, Win>) -> String {
    h.state().app.status_msg.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
}

/// Docs' commands reach Docs, by the test hook too, and none of them falls through to the engine.
#[test]
fn every_command_of_docs_in_the_menus_is_known() {
    let mut h = window(1400.0);
    let rows = shell::menu_rows(&h.state().app);
    let own: Vec<_> = rows.into_iter().filter(|(_, id, _)| id.starts_with("stardocs.")).collect();
    let unknown: Vec<&str> = own.iter().filter(|(_, id, _)| !shell::is_own(id)).map(|(row, ..)| row.as_str()).collect();
    assert_eq!(unknown, Vec::<&str>::new());
    assert!(!shell::is_own("stardocs.nope") && !shell::is_own("edit.undo"));

    let mut run = |id: &str, p: &str| {
        let w = h.state_mut();
        w.app.status_msg = None;
        w.shell.row(&mut w.app, id, serde_json::from_str(p).unwrap());
        status(&h)
    };
    let refused = run("stardocs.nope", "{}");
    assert!(refused.contains("stardocs.nope"), "control: {refused:?}");
    for (row, id, p) in own {
        // They write a file.
        if !["stardocs.download", "stardocs.makeCopy"].iter().any(|n| id.starts_with(n)) {
            assert_ne!(run(id, p), refused.replace("stardocs.nope", id), "{row}");
        }
    }
}

// ---- Share, Rename

/// Without a server there is nobody to share with: grey, as the button is.
#[test]
fn share_is_grey_where_the_button_is() {
    let mut h = window(1400.0);
    menu(&mut h, &["File"]);
    assert!(is_greyed(&h, "Share"));
    assert!(!is_greyed(&h, "Rename") && !is_greyed(&h, "Version history"));
    close_menus(&mut h);
    let w = h.state_mut();
    w.shell.row(&mut w.app, "stardocs.share", json!({}));
    steps(&mut h, 2);
    assert_eq!(status(&h), "Sharing needs a Starbase server");
}

/// Only an editor shares, and not while the document opens or a share is being saved.
#[test]
fn only_an_editor_may_share() {
    use crate::shell::share_state;
    assert_eq!(share_state(true, false, true, false, false), Some(true));
    for (view_only, comment_only) in [(true, false), (false, true), (true, true)] {
        assert_eq!(share_state(true, false, true, view_only, comment_only), Some(false), "{view_only} {comment_only}");
    }
    for (opened, sharing) in [(false, false), (true, true), (false, true)] {
        assert_eq!(share_state(opened, sharing, true, false, false), Some(false), "{opened} {sharing}");
    }
    assert_eq!(share_state(true, false, false, false, false), None, "a document on this computer");
}

fn asked_to_rename(h: &Harness<'static, Win>) -> bool {
    h.ctx.data(|d| d.get_temp::<bool>(Id::unique(shell::RENAME))).is_some()
}

/// The name stands above the menus: with those hidden they show again, and no request waits for later.
#[test]
fn rename_shows_the_hidden_menus() {
    let mut h = window(1400.0);
    type_text(&mut h, "Kept");
    keys(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::F);
    steps(&mut h, 3);
    assert!(h.state().shell.compact(), "control: hidden");
    h.ctx.data_mut(|d| d.insert_temp(Id::unique(shell::RENAME), true));
    steps(&mut h, 4);
    assert!(!h.state().shell.compact());
    assert!(!asked_to_rename(&h));
}

#[test]
fn the_search_finds_the_rows_that_moved() {
    for (words, name) in [("share", "Share"), ("move to bin", "Move to bin"), ("version history", "See version history")] {
        let mut h = window(1400.0);
        keys(&mut h, Modifiers::ALT, Key::Slash);
        type_text(&mut h, words);
        steps(&mut h, 2);
        let found = h.state_mut().state()["cmdsearch"]["results"].to_string();
        assert!(found.contains(name), "{words}: {found}");
    }
}

/// A window's entry in `own_windows` is what opens it, so each has a row, and no two have the same command.
#[test]
fn every_window_of_docs_has_its_row() {
    let h = window(1400.0);
    let rows = shell::menu_rows(&h.state().app);
    for (i, w) in crate::own_windows::WINDOWS.iter().enumerate() {
        assert!(rows.iter().any(|(_, id, _)| *id == w.command), "{} has no row", w.command);
        assert!(crate::own_windows::WINDOWS[..i].iter().all(|other| other.command != w.command), "{} twice", w.command);
    }
}
