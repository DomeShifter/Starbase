//! Card 340 slice 2: the one table of file kinds (see `kinds`).

use crate::kinds::{
    FileKind, TABLE, docx_copy_name, first_save_name, holds_one_sheet, is_board, is_doc, is_editable, is_legacy, is_slides, kind_of, not_text,
    opens_in_docs, other_spreadsheet, program_for, saved_beside_note, saved_elsewhere_note, whole_letters,
};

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
        ("Old.doc", Some(FileKind::Legacy), "stardocs"),
        ("Letter.RTF", Some(FileKind::Legacy), "stardocs"),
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

#[test]
fn legacy_files_open_in_docs_but_are_never_edited_in_place() {
    for name in ["Old.doc", "Letter.RTF", "a/b/Memo.Doc"] {
        assert!(is_legacy(name) && opens_in_docs(name), "{name}");
        assert!(!is_editable(name) && !is_doc(name), "{name}: only a copy is written");
    }
    for name in ["x.docx", "x.docm", "x.odt"] {
        assert!(opens_in_docs(name) && !is_legacy(name), "{name}");
    }
    for name in ["x.xlsx", "x.pptx", "x.kanban", "x.txt", "x.docs", "rtf", "doc", "x.rtf.zip", "x.doc.bak"] {
        assert!(!opens_in_docs(name), "{name}");
    }
}

#[test]
fn a_legacy_file_saves_as_a_docx_beside_it() {
    assert_eq!(docx_copy_name("Letter.doc").as_deref(), Some("Letter.docx"));
    assert_eq!(docx_copy_name("My.Report.RTF").as_deref(), Some("My.Report.docx"));
    assert_eq!(docx_copy_name(".rtf").as_deref(), Some("Document.docx"));
    for name in ["Letter.docx", "Letter.odt", "notes.txt", ""] {
        assert_eq!(docx_copy_name(name), None, "{name}: saves in place or is no document");
    }
    assert_eq!(saved_beside_note("Letter (2).docx", "Letter.doc"), "Saved as \"Letter (2).docx\" beside \"Letter.doc\", which is unchanged.");
}

/// Card 340 S2d: the first Save's name, from the original's name or one typed in the title row,
/// never has two endings (the bug made `Letter.rtf.xlsx`).
#[test]
fn the_first_save_name_has_one_docx_ending() {
    for (typed, want) in [
        ("Letter.rtf", "Letter.docx"),
        ("Letter.RTF", "Letter.docx"),
        ("Letter.doc", "Letter.docx"),
        ("Plan", "Plan.docx"),
        ("Plan.docx", "Plan.docx"),
        ("Letter.rtf.docx", "Letter.docx"),
        ("Letter.docx.rtf", "Letter.docx"),
        ("My.Report.rtf", "My.Report.docx"),
        ("Budget.xlsx", "Budget.xlsx.docx"),
        ("  Plan  ", "Plan.docx"),
        ("", "Document.docx"),
        (".rtf", "Document.docx"),
    ] {
        assert_eq!(first_save_name(typed), want, "{typed:?}");
    }
    assert_eq!(
        saved_elsewhere_note("Letter.docx", "Letter.rtf", "your own folder"),
        "Saved as \"Letter.docx\" in your own folder; \"Letter.rtf\" is unchanged."
    );
}

/// Card 667: what clearly isn't the spreadsheet its name says. In doubt, no.
#[test]
fn another_kind_of_file_under_a_spreadsheets_name() {
    let (zip, ole, xlsx): (&[u8], &[u8], &[u8]) =
        (b"PK\x03\x04 any zip", b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1 old", b"PK\x03\x04....[Content_Types].xml...");
    for (name, bytes, other) in [
        ("a.csv", zip, true),
        ("A.TSV", ole, true),
        ("a.csv", b"PK;1".as_slice(), false),
        ("a.xlsx", b"a;b", true),
        ("a.xlsm", b"a;b", true),
        ("a.xlsx", zip, false),
        ("a.xlsx", ole, false),
        ("a.ods", xlsx, true),
        ("a.ods", zip, false),
        ("a.xls", xlsx, true),
        ("a.xls", b"<html>", false),
        ("a.xlsb", xlsx, false),
        ("a.docx", b"a;b", false),
        ("a.csv/b", zip, false),
        ("csv", zip, false),
    ] {
        assert_eq!(other_spreadsheet(name, bytes), other, "{name}: {bytes:?}");
        assert!(!other_spreadsheet(name, b""), "{name}: nothing is not another kind");
    }
}

#[test]
fn text_and_web_pages_hold_one_sheet() {
    for name in ["a.csv", "Work/a.CSV", "a.tsv", "a.tab", "a.txt", "a.html", "a.htm", "a.slk", "a.xlsx.csv"] {
        assert!(holds_one_sheet(name), "{name}");
    }
    for name in ["a.xlsx", "a.xlsm", "a.ods", "a.xls", "a.csv.xlsx", "csv", "a", "", "a.json"] {
        assert!(!holds_one_sheet(name), "{name}");
    }
}

/// Card 682: bytes that can't be a text file's.
#[test]
fn what_is_clearly_no_text() {
    let wide: Vec<u8> = [0xFF, 0xFE].into_iter().chain("a;b".encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let few = [b"name,place\r\n".repeat(20), b"\0\0\0".to_vec()].concat();
    let no_mark: Vec<u8> = "a;b".encode_utf16().flat_map(u16::to_le_bytes).collect();
    for (name, bytes, no) in [
        ("a.csv", b"a,b\0\0\0".as_slice(), true),
        ("Work/A.TSV", b"\0", true),
        ("a.csv", &wide, false),
        ("a.csv", b"Zo\xEB;caf\xE9", false),
        ("a.csv", b"PK;1", false),
        ("a.csv", b"", false),
        ("a.xlsx", b"\0\0\0", true),
        ("a.csv", b"PK\x03\x04\0\0", false),
        ("a.csv", b"\xD0\xCF\x11\xE0\0", false),
        ("a.xls", b"\x09\0\x04\0", false),
        // One stray zero is no reason, however short the text; nor are a few in a long one.
        ("a.csv", b"a,\0b", false),
        ("a.csv", b"a,b\0", false),
        ("a.csv", &few, false),
        ("a.csv", &no_mark, true),
        ("a.csv", b"\x89PNG\r\n\x1A\n\0\0\0\rIHDR\0\0\x02\x01", true),
    ] {
        assert_eq!(not_text(name, bytes).is_some(), no, "{name}: {bytes:?}");
    }
}

/// Card 682: a text cut in the middle of its last letter.
#[test]
fn half_a_letter_at_the_end_is_left_out() {
    let text = whole_letters;
    assert_eq!(text("a.csv", b"Zo\xC3\xAB;caf\xC3"), b"Zo\xC3\xAB;caf");
    // Whole ones, and Windows-1252, which may end in such a letter.
    for whole in [b"Zo\xC3\xAB".as_slice(), b"abc", b"caf\xE9", b"Zo\xEB;caf\xE9", b""] {
        assert_eq!(text("a.csv", whole), whole);
    }
    assert_eq!(text("a.xlsx", b"\xC3\xAB\xC3"), b"\xC3\xAB\xC3");
}
