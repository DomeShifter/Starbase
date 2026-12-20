//! Card 340 slice 2: the server agrees with the desktop opener (`starbase-open` map.rs
//! `program_for`) about which files Docs and Slides open (James 19 Dec: `.docm` is a Docs file,
//! `.potx` a Slides file). Slice 2c: `.doc` and `.rtf` open in Docs but are never edited in
//! place (not editable, not a document the server thumbnails): Save writes a `.docx` beside them.

use super::{is_board, is_doc, is_editable, is_sheet_ext, renamed};
use starbase_templates::kinds::opens_in_docs;

/// (name, opens in: "sheet", "doc", "slides", "board" or "plain").
const TABLE: [(&str, &str); 20] = [
    ("Budget.xlsx", "sheet"),
    ("Budget.XLSM", "sheet"),
    ("Old.xls", "sheet"),
    ("rows.csv", "sheet"),
    ("Calc.ods", "sheet"),
    ("Letter.docx", "doc"),
    ("Macro.DOCM", "doc"),
    ("Form.dotx", "doc"),
    ("Form.dotm", "doc"),
    ("Note.odt", "doc"),
    ("Talk.pptx", "slides"),
    ("Theme.POTX", "slides"),
    ("Show.ppsx", "slides"),
    ("Plan.kanban", "board"),
    ("Old.doc", "legacy"),
    ("Old.rtf", "legacy"),
    ("photo.jpg", "plain"),
    ("a.pdf", "plain"),
    ("docx", "plain"),
    ("x.potx.zip", "plain"),
];

#[test]
fn each_ending_means_what_the_desktop_opener_says() {
    for (name, kind) in TABLE {
        let editable = matches!(kind, "sheet" | "doc" | "slides");
        assert_eq!(is_editable(name), editable, "{name} editable");
        assert_eq!(is_doc(name), matches!(kind, "doc" | "slides"), "{name} opens in Docs or Slides");
        assert_eq!(is_board(name), kind == "board", "{name} board");
        assert_eq!(opens_in_docs(name), matches!(kind, "doc" | "legacy"), "{name} opens in the Docs page");
        if let Some((_, ext)) = name.rsplit_once('.') {
            assert_eq!(is_sheet_ext(&format!(".{ext}")), editable, "{name} ending");
        }
    }
}

#[test]
fn renaming_a_template_keeps_its_ending() {
    assert_eq!(renamed("Theme.potx", "Q4.potx"), ("Q4".into(), ".potx".into()));
    assert_eq!(renamed("Macro.docm", "Plan.docx"), ("Plan".into(), ".docm".into()));
    assert_eq!(renamed("Old.rtf", "New.rtf"), ("New".into(), ".rtf".into()), "plain files keep theirs as before");
}
