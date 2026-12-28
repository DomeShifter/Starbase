//! The toolbar icons: Material Symbols (app/icons, Apache License 2.0), drawn by egui_extras' SVG loader,
//! and StarDocs' own logo.

use egui::{Image, ImageSource, vec2};

macro_rules! icons {
    ($($n:literal),* $(,)?) => { &[$(($n, include_bytes!(concat!("../icons/", $n, ".svg")))),*] };
}

pub(crate) static ICONS: &[(&str, &[u8])] = icons!(
    "delete",
    "settings",
    "undo",
    "redo",
    "print",
    "spellcheck",
    "format_bold",
    "format_italic",
    "format_underlined",
    "format_color_text",
    "ink_highlighter",
    "link",
    "add_comment",
    "image",
    "format_align_left",
    "format_align_center",
    "format_align_right",
    "format_align_justify",
    "format_line_spacing",
    "checklist",
    "format_list_bulleted",
    "format_list_numbered",
    "format_indent_decrease",
    "format_indent_increase",
    "format_clear",
    "add",
    "remove",
    "format_paint",
    "edit",
    "rate_review",
    "visibility",
    "comment",
    "keyboard_arrow_up",
    "keyboard_arrow_down",
    "check",
    "more_vert",
    // The menus' icon column, and the submenu arrow.
    "arrow_right",
    "arrow_back",
    "close",
    "article",
    "bookmark",
    "border_all",
    "calendar_today",
    "content_copy",
    "content_cut",
    "content_paste",
    "content_paste_go",
    "crop",
    "description",
    "download",
    "drive_file_rename_outline",
    "find_replace",
    "fit_page_width",
    "folder_open",
    "format_quote",
    "format_size",
    "fullscreen",
    "functions",
    "horizontal_rule",
    "info",
    "insert_page_break",
    "keyboard",
    "match_case",
    "notes",
    "numbers_123",
    "page_header",
    "record_voice_over",
    "search",
    "select_all",
    "special_character",
    "strikethrough_s",
    "subscript",
    "superscript",
    "table",
    "tag",
    "toc",
    "view_column",
    "zoom_in",
    "zoom_out",
    "note_add",
    "share",
    "history",
    "insert_chart",
    // The toolbar's picture tools, while a picture is selected.
    "tune",
    "swap_horiz",
    "restart_alt",
    "art_track",
    "format_image_left",
    "horizontal_split",
    "flip_to_back",
    "flip_to_front",
    // The page's right-click menus: Sheets' icons for the same actions.
    "cell_merge",
    "table_rows",
    "text_rotation_angleup",
);

/// Docs' own icons by a menu entry's wording (Material Symbols names): in the menu bar the shared list goes first
/// (`shell::row_icon`).
static MENU_ICONS: &[(&str, &str)] = &[
    // File
    ("New document", "note_add"),
    ("Document details", "info"),
    ("Open", "folder_open"),
    ("Download", "download"),
    ("Rename", "drive_file_rename_outline"),
    ("Move to bin", "delete"),
    ("Settings", "settings"),
    ("Page setup", "article"),
    ("Print", "print"),
    // Edit
    ("Undo", "undo"),
    ("Redo", "redo"),
    ("Cut", "content_cut"),
    ("Copy", "content_copy"),
    ("Paste", "content_paste"),
    ("Paste without formatting", "content_paste_go"),
    ("Select all", "select_all"),
    ("Find and replace", "find_replace"),
    // View
    ("Mode", "edit"),
    ("Zoom in", "zoom_in"),
    ("Zoom out", "zoom_out"),
    ("Fit page width", "fit_page_width"),
    ("Full screen", "fullscreen"),
    // Insert
    ("Image", "image"),
    ("Table", "table"),
    ("Date", "calendar_today"),
    ("Link", "link"),
    ("Comment", "add_comment"),
    ("Horizontal line", "horizontal_rule"),
    ("Break", "insert_page_break"),
    ("Headers and footers", "page_header"),
    ("Page numbers", "tag"),
    ("Footnote", "notes"),
    ("Special characters", "special_character"),
    ("Equation", "functions"),
    ("Bookmark", "bookmark"),
    ("Table of contents", "toc"),
    // Format
    ("Text", "format_bold"),
    ("Paragraph styles", "format_size"),
    ("Align and indent", "format_align_left"),
    ("Line and paragraph spacing", "format_line_spacing"),
    ("Columns", "view_column"),
    ("Bullets and numbering", "format_list_numbered"),
    ("Borders and shading", "border_all"),
    ("Page border", "border_all"),
    ("Clear formatting", "format_clear"),
    ("Bold", "format_bold"),
    ("Italic", "format_italic"),
    ("Underline", "format_underlined"),
    ("Strikethrough", "strikethrough_s"),
    ("Superscript", "superscript"),
    ("Subscript", "subscript"),
    ("Size", "format_size"),
    ("Capitalisation", "match_case"),
    ("Left", "format_align_left"),
    ("Centre", "format_align_center"),
    ("Right", "format_align_right"),
    ("Justified", "format_align_justify"),
    ("Increase indent", "format_indent_increase"),
    ("Decrease indent", "format_indent_decrease"),
    ("Bulleted list", "format_list_bulleted"),
    ("Numbered list", "format_list_numbered"),
    ("Checklist", "checklist"),
    ("Crop image", "crop"),
    // Tools
    ("Spelling and grammar", "spellcheck"),
    ("Word count", "numbers_123"),
    ("Review suggested edits", "rate_review"),
    ("Citations", "format_quote"),
    ("Read aloud", "record_voice_over"),
    // Help
];

/// The page's right-click menus (WordCraft's, StarDocs 0021): WordCraft's Word-style Title Case
/// wording, the sentence case Sheets' cell menu uses, and the icon (Sheets' icon for the same
/// action). Entries WordCraft already words in sentence case (Cut, Copy, Paste) are listed too
/// for their icons. Anything not here (a synonym, an equation action) is drawn as it comes.
static CONTEXT_MENU: &[(&str, &str, &str)] = &[
    // Text
    ("Cut", "Cut", "content_cut"),
    ("Copy", "Copy", "content_copy"),
    ("Paste", "Paste", "content_paste"),
    ("Keep Text Only", "Keep text only", "content_paste_go"),
    ("Merge Formatting", "Merge formatting", "format_paint"),
    ("Paste Special…", "Paste special", "content_paste"),
    ("Synonyms", "Synonyms", "swap_horiz"),
    ("Font…", "Font…", "format_size"),
    ("Paragraph…", "Paragraph…", "format_line_spacing"),
    ("Link…", "Link…", "link"),
    ("New Comment", "New comment", "add_comment"),
    // Spelling and grammar
    ("Ignore", "Ignore", "close"),
    ("Ignore All", "Ignore all", "close"),
    ("Add to Dictionary", "Add to dictionary", "add"),
    // Fields and tables of contents
    ("Update Field", "Update field", "restart_alt"),
    ("Edit Field…", "Edit field…", "edit"),
    ("Toggle Field Codes", "Toggle field codes", "functions"),
    ("Remove Table of Contents", "Remove table of contents", "delete"),
    // Equations
    ("Equation Number", "Equation number", "numbers_123"),
    ("Close Equation", "Close equation", "close"),
    // Pictures and shapes
    ("View Alt Text…", "View alt text…", "visibility"),
    ("Change Picture…", "Change picture…", "swap_horiz"),
    ("Reset Picture", "Reset picture", "restart_alt"),
    ("Size and Crop…", "Size and crop…", "crop"),
    ("Crop", "Crop", "crop"),
    ("Insert Caption…", "Insert caption…", "notes"),
    ("Wrap Text", "Wrap text", "format_image_left"),
    ("Format Shape…", "Format shape…", "tune"),
    // Tables
    ("Insert", "Insert", "add"),
    ("Insert Columns to the Left", "Insert columns to the left", "add"),
    ("Insert Columns to the Right", "Insert columns to the right", "add"),
    ("Insert Rows Above", "Insert rows above", "add"),
    ("Insert Rows Below", "Insert rows below", "add"),
    ("Delete", "Delete", "delete"),
    ("Delete Cells", "Delete cells", "delete"),
    ("Delete Columns", "Delete columns", "delete"),
    ("Delete Rows", "Delete rows", "delete"),
    ("Delete Table", "Delete table", "delete"),
    ("Split Cells", "Split cells", "horizontal_split"),
    ("Merge Cells", "Merge cells", "cell_merge"),
    ("Distribute Rows", "Distribute rows", "table_rows"),
    ("Distribute Columns", "Distribute columns", "view_column"),
    ("AutoFit", "Autofit", "fit_page_width"),
    ("AutoFit Contents", "Autofit contents", "fit_page_width"),
    ("AutoFit Window", "Autofit window", "fit_page_width"),
    ("Fixed Column Width", "Fixed column width", "view_column"),
    ("Text Direction", "Text direction", "text_rotation_angleup"),
    ("Table Properties…", "Table properties…", "table"),
];

/// How a right-click entry WordCraft words `label` reads in StarDocs (Sheets' sentence case),
/// and its icon; `None` for an entry not in [`CONTEXT_MENU`].
pub fn context_entry(label: &str) -> Option<(&'static str, &'static str)> {
    CONTEXT_MENU.iter().find(|(l, ..)| *l == label).map(|(_, w, n)| (*w, *n))
}

/// Every right-click entry: WordCraft's wording, StarDocs' wording, the icon (for tests).
#[cfg(test)]
pub fn context_entries() -> &'static [(&'static str, &'static str, &'static str)] {
    CONTEXT_MENU
}

/// The Material Symbols name of the menu entry worded `label`, if Docs shows it with an icon: the one
/// every app has for a shared row, else Docs' own.
pub fn menu_icon_name(label: &str) -> Option<&'static str> {
    starbase_design::menus::icon("Help", label).or_else(|| MENU_ICONS.iter().find(|(l, _)| *l == label).map(|(_, n)| *n))
}

/// The icon called `name` at `px` pixels square, or none for an unknown name.
pub fn icon_px(name: &str, px: f32) -> Option<Image<'static>> {
    icon(name).map(|i| i.fit_to_exact_size(vec2(px, px)))
}

/// The icon called `name` at 18 px, or none for an unknown name.
pub fn icon(name: &str) -> Option<Image<'static>> {
    let (n, bytes) = ICONS.iter().find(|(n, _)| *n == name)?;
    #[cfg(target_arch = "wasm32")]
    if crate::theme::browser_dark() {
        use std::cell::RefCell;
        use std::collections::HashMap;
        use std::sync::Arc;

        thread_local! {
            static DARK_ICONS: RefCell<HashMap<&'static str, Arc<[u8]>>> = RefCell::new(HashMap::new());
        }
        // Material assets have a grey source fill. Recolour once per icon because a tint can
        // only darken that fill. A separate URI lets egui cache each mode independently.
        let bytes = DARK_ICONS.with(|cache| {
            cache.borrow_mut().entry(n).or_insert_with(|| String::from_utf8_lossy(bytes).replace("#444746", "#c4c7c5").into_bytes().into()).clone()
        });
        return Some(
            Image::new(ImageSource::Bytes { uri: format!("bytes://stardocs/dark/{n}.svg").into(), bytes: bytes.into() })
                .fit_to_exact_size(vec2(18.0, 18.0)),
        );
    }
    Some(
        Image::new(ImageSource::Bytes { uri: format!("bytes://stardocs/{n}.svg").into(), bytes: (*bytes).into() })
            .fit_to_exact_size(vec2(18.0, 18.0)),
    )
}
