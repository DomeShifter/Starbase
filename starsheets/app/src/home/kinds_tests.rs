//! Card 340: every place in Drive and Sheets that sorts files by ending asks the one table
//! (`starbase_templates::kinds::TABLE`). A new ending there fails here until each place answers.

use starbase_design::group::GroupBy;
use starbase_templates::kinds::{FileKind, TABLE};

use super::filepreview::FilePreview;
use super::filters::{kind_label, kind_of};
use super::viewopts::type_label;
use super::{Backend, FileRow, Home, Item, View};
use crate::store::in_open_list;

/// (the Type column, the Type chip, the heading of Group by, File > Open lists it).
fn wanted(kind: FileKind) -> (&'static str, &'static str, &'static str, bool) {
    match kind {
        FileKind::Sheet => ("Spreadsheet", "Spreadsheets", "Spreadsheets", true),
        FileKind::Doc | FileKind::Legacy => ("Document", "Documents", "Documents", true),
        FileKind::Slides => ("Presentation", "Presentations", "Presentations", true),
        FileKind::Board => ("Kanban board", "Kanban boards", "Kanban boards", false),
    }
}

/// The heading a file stands under when the folder is grouped by type.
fn heading(name: &str) -> String {
    let mut home = Home { view: Some(View::Mine("ada".into())), ..Home::default() };
    home.set_group(Some(GroupBy::Type));
    let row = FileRow { id: "f".into(), name: name.into(), folder: "ada".into(), ..FileRow::default() };
    let key = home.group_key().expect("a folder can be grouped by type");
    home.group_items(&key, (&[], &[row]), vec![Item::File("f".into())], true).1[0].words.clone()
}

fn preview_type(name: &str) -> String {
    let p = FilePreview::open(&egui::Context::default(), &Backend::default(), "x", name, 10, 0, String::new(), (0, 1));
    p.details().into_iter().find(|(k, _)| *k == "Type").unwrap().1
}

#[test]
fn every_ending_of_the_table_is_the_same_kind_in_every_list() {
    let mut wrong = Vec::new();
    for (ending, kind) in TABLE {
        for name in [format!("Plan{ending}"), format!("PLAN{}", ending.to_uppercase())] {
            let want = wanted(kind);
            let item = Item::File("f".into());
            let got = (type_label(&item, &name), kind_label(kind_of(&name)), heading(&name), in_open_list(&name));
            if (got.0, got.1, got.2.as_str(), got.3) != want {
                wrong.push(format!("{name}: {got:?}, wanted {want:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Details in the preview uses the words of the Type column, never the program's own ("doc", "other").
#[test]
fn the_previews_type_is_the_type_columns() {
    for (name, want) in [
        ("a.png", "Image"),
        ("a.mp3", "Audio"),
        ("a.mp4", "Video"),
        ("a.pdf", "PDF"),
        ("a.txt", "Text"),
        ("a.zip", "File"),
        ("a.csv", "Spreadsheet"),
        ("a.docx", "Document"),
        ("a.pptx", "Presentation"),
        ("a.kanban", "Kanban board"),
    ] {
        assert_eq!(type_label(&Item::File("f".into()), name), want, "{name}: the Type column");
        assert_eq!(preview_type(name), want, "{name}: Preview > Details");
    }
}

/// What isn't in the table is not listed by File > Open.
#[test]
fn other_files_stay_out_of_file_open() {
    for name in ["a.png", "a.pdf", "a.txt", "a.zip", "xlsx", "a.xlsx.zip", ""] {
        assert!(!in_open_list(name), "{name}");
    }
}
