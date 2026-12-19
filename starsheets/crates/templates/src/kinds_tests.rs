//! Card 340 slice 2: the one table of file kinds (see `kinds`).

use crate::kinds::{FileKind, TABLE, is_board, is_doc, is_editable, is_slides, kind_of, program_for};

#[test]
fn every_ending_has_one_kind_and_one_program() {
    let want = [
        ("Budget.XLSX", Some(FileKind::Sheet), "starsheets"),
        ("Old.xls", Some(FileKind::Sheet), "starsheets"),
        ("rows.csv", Some(FileKind::Sheet), "starsheets"),
        ("a/Letter.Docx", Some(FileKind::Doc), "stardocs"),
        ("Macro.docm", Some(FileKind::Doc), "stardocs"),
        ("Form.DOTM", Some(FileKind::Doc), "stardocs"),
        ("Note.odt", Some(FileKind::Doc), "stardocs"),
        ("Talk.pptx", Some(FileKind::Slides), "starslides"),
        ("Theme.potx", Some(FileKind::Slides), "starslides"),
        ("Show.PPSX", Some(FileKind::Slides), "starslides"),
        ("Plan.KANBAN", Some(FileKind::Board), "starsheets"),
        ("Old.doc", None, "starsheets"),
        ("Old.rtf", None, "starsheets"),
        ("photo.jpg", None, "starsheets"),
        ("x.potx.zip", None, "starsheets"),
        ("", None, "starsheets"),
    ];
    for (name, kind, program) in want {
        assert_eq!(kind_of(name), kind, "{name}");
        assert_eq!(program_for(name), program, "{name}");
        assert_eq!(is_editable(name), matches!(kind, Some(FileKind::Sheet | FileKind::Doc | FileKind::Slides)), "{name}");
        assert_eq!(is_doc(name), matches!(kind, Some(FileKind::Doc | FileKind::Slides)), "{name}");
        assert_eq!(is_slides(name), kind == Some(FileKind::Slides), "{name}");
        assert_eq!(is_board(name), kind == Some(FileKind::Board), "{name}");
    }
}

#[test]
fn the_table_is_lower_case_and_each_ending_once() {
    for (i, (end, kind)) in TABLE.iter().enumerate() {
        assert!(end.starts_with('.') && *end == end.to_lowercase(), "{end}");
        assert_eq!(kind_of(end), Some(*kind), "{end} is found as itself");
        assert!(TABLE[i + 1..].iter().all(|(other, _)| other != end), "{end} twice");
    }
}
