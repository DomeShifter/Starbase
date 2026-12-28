//! The starter templates of "New › From a template…" (Drive and each app's File menu).
//!
//! Each one is an ordinary Office file in `files/`, written by `scripts/make-templates.py`
//! (original content). Choosing one makes "<name> (copy).<ext>" in the folder: the server and
//! this computer's own files both answer `POST api/templates/<key>?folder=…` with
//! [`upload_name`] and [`bytes`]. The web app only needs the list, so the file bytes sit behind
//! [`bytes`] and stay out of it.

pub mod kinds;
#[cfg(test)]
mod kinds_tests;
pub mod names;
#[cfg(test)]
mod names_tests;

/// Which app a template opens in (the gallery's groups).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Document,
    Spreadsheet,
    Presentation,
}

impl Kind {
    /// The gallery's heading for the group.
    pub fn heading(self) -> &'static str {
        match self {
            Kind::Document => "Documents",
            Kind::Spreadsheet => "Spreadsheets",
            Kind::Presentation => "Presentations",
        }
    }

    /// The file ending its copies get.
    pub fn ext(self) -> &'static str {
        match self {
            Kind::Document => "docx",
            Kind::Spreadsheet => "xlsx",
            Kind::Presentation => "pptx",
        }
    }
}

/// One starter template.
#[derive(Clone, Copy, Debug)]
pub struct Template {
    /// Its id in `api/templates/<key>` (the file's name in `files/` without the ending).
    pub key: &'static str,
    /// The name shown on its card; the copy is "<name> (copy)".
    pub name: &'static str,
    pub kind: Kind,
    /// The icon on its card (one the apps ship: app/src/icons.rs).
    pub icon: &'static str,
    /// One line under the name.
    pub blurb: &'static str,
}

/// Every template, grouped by kind in this order.
pub const ALL: &[Template] = &[
    Template { key: "cv", name: "CV", kind: Kind::Document, icon: "description", blurb: "Profile, experience, education, skills" },
    Template { key: "letter", name: "Letter", kind: Kind::Document, icon: "description", blurb: "A formal letter with both addresses" },
    Template { key: "meeting-notes", name: "Meeting notes", kind: Kind::Document, icon: "description", blurb: "Agenda, notes and action items" },
    Template { key: "report", name: "Report", kind: Kind::Document, icon: "description", blurb: "Contents, findings, sources" },
    Template {
        key: "monthly-budget",
        name: "Monthly budget",
        kind: Kind::Spreadsheet,
        icon: "note_add",
        blurb: "Planned against actual, with totals",
    },
    Template { key: "todo-tracker", name: "To-do tracker", kind: Kind::Spreadsheet, icon: "note_add", blurb: "Tasks, who, due date and status" },
    Template { key: "plain-deck", name: "Plain deck", kind: Kind::Presentation, icon: "slideshow", blurb: "Title, two points slides, questions" },
];

/// The template with this key.
pub fn find(key: &str) -> Option<&'static Template> {
    ALL.iter().find(|t| t.key == key)
}

/// The templates of one kind (an app's own File › New › From a template…).
pub fn of(kind: Kind) -> impl Iterator<Item = &'static Template> {
    ALL.iter().filter(move |t| t.kind == kind)
}

/// The name its copy is made with: "Monthly budget (copy).xlsx" (the store numbers it if taken).
pub fn upload_name(t: &Template) -> String {
    format!("{} (copy).{}", t.name, t.kind.ext())
}

/// The English a document starts in (card 499): the two Starbase's `spell` setting has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum English {
    #[default]
    British,
    American,
}

impl English {
    /// The one with this code; British for anything else, as the setting's own default.
    pub fn of(code: &str) -> Self {
        if code == "en-US" { English::American } else { English::British }
    }
}

/// [`bytes`] for someone whose usual language is `english` (only documents name one).
pub fn bytes_in(key: &str, english: English) -> Option<&'static [u8]> {
    match (english, key) {
        (English::American, "cv") => Some(include_bytes!("../files/cv-us.docx")),
        (English::American, "letter") => Some(include_bytes!("../files/letter-us.docx")),
        (English::American, "meeting-notes") => Some(include_bytes!("../files/meeting-notes-us.docx")),
        (English::American, "report") => Some(include_bytes!("../files/report-us.docx")),
        _ => bytes(key),
    }
}

/// [`blank`] for someone whose usual language is `english`; an American document is US Letter.
pub fn blank_in(kind: Kind, english: English) -> &'static [u8] {
    match (english, kind) {
        (English::American, Kind::Document) => include_bytes!("../files/blank-document-us.docx"),
        _ => blank(kind),
    }
}

/// Whether `file` is a blank file or a template of ours, byte for byte: made here and not saved since.
pub fn is_own_file(file: &[u8]) -> bool {
    [English::British, English::American].into_iter().any(|e| {
        [Kind::Document, Kind::Spreadsheet, Kind::Presentation].into_iter().any(|kind| file == blank_in(kind, e))
            || ALL.iter().any(|t| bytes_in(t.key, e) == Some(file))
    })
}

/// The template's file (a document's is British; see [`bytes_in`]).
pub fn bytes(key: &str) -> Option<&'static [u8]> {
    Some(match key {
        "cv" => include_bytes!("../files/cv.docx"),
        "letter" => include_bytes!("../files/letter.docx"),
        "meeting-notes" => include_bytes!("../files/meeting-notes.docx"),
        "report" => include_bytes!("../files/report.docx"),
        "monthly-budget" => include_bytes!("../files/monthly-budget.xlsx"),
        "todo-tracker" => include_bytes!("../files/todo-tracker.xlsx"),
        "plain-deck" => include_bytes!("../files/plain-deck.pptx"),
        _ => return None,
    })
}

/// The small picture on the template's card in the New popup (card 293): a 240x144 PNG, drawn
/// by `scripts/make-template-previews.py`.
pub fn preview(key: &str) -> Option<&'static [u8]> {
    Some(match key {
        "cv" => include_bytes!("../previews/cv.png"),
        "letter" => include_bytes!("../previews/letter.png"),
        "meeting-notes" => include_bytes!("../previews/meeting-notes.png"),
        "report" => include_bytes!("../previews/report.png"),
        "monthly-budget" => include_bytes!("../previews/monthly-budget.png"),
        "todo-tracker" => include_bytes!("../previews/todo-tracker.png"),
        "plain-deck" => include_bytes!("../previews/plain-deck.png"),
        _ => return None,
    })
}

/// The blank file behind "New › Document / Spreadsheet / Presentation" (card 293): an empty
/// page (British; see [`blank_in`]), an empty "Sheet1", one empty slide.
pub fn blank(kind: Kind) -> &'static [u8] {
    match kind {
        Kind::Document => include_bytes!("../files/blank-document.docx"),
        Kind::Spreadsheet => include_bytes!("../files/blank-spreadsheet.xlsx"),
        Kind::Presentation => include_bytes!("../files/blank-deck.pptx"),
    }
}

/// A new Kanban board: To do / In progress / Done, card numbering off (the app's
/// `Board::default()`, which an app test holds this to).
pub const BLANK_BOARD: &str = r#"{"columns":[{"name":"To do","limit":null,"cards":[]},{"name":"In progress","limit":null,"cards":[]},{"name":"Done","limit":null,"cards":[]}],"numbering":false,"last_number":0,"archive":[]}"#;

/// A new notebook with no notes (the app's `Notebook::default()`).
pub const BLANK_NOTEBOOK: &str = r#"{"format":1,"notes":[]}"#;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// Every template (table test): its file exists, is a zip with the main part of its kind,
    /// and its copy's name ends in the right type.
    #[test]
    fn every_template_is_a_real_office_file() {
        assert_eq!(ALL.len(), 7);
        for t in ALL {
            let b = bytes(t.key).unwrap_or_else(|| panic!("{}: no file", t.key));
            let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap_or_else(|e| panic!("{}: {e}", t.key));
            let main = match t.kind {
                Kind::Document => "word/document.xml",
                Kind::Spreadsheet => "xl/workbook.xml",
                Kind::Presentation => "ppt/presentation.xml",
            };
            let mut text = String::new();
            z.by_name(main).unwrap_or_else(|e| panic!("{}: {main}: {e}", t.key)).read_to_string(&mut text).unwrap();
            assert!(text.len() > 100, "{}", t.key);
            assert!(upload_name(t).ends_with(&format!(" (copy).{}", t.kind.ext())), "{}", t.key);
            assert!(find(t.key).is_some());
        }
        assert!(bytes("../secret").is_none() && find("nope").is_none());
        // The blanks too: real files of their kind, and not one of the templates.
        for (kind, main) in
            [(Kind::Document, "word/document.xml"), (Kind::Spreadsheet, "xl/workbook.xml"), (Kind::Presentation, "ppt/presentation.xml")]
        {
            let mut z = zip::ZipArchive::new(std::io::Cursor::new(blank(kind))).unwrap();
            assert!(z.by_name(main).is_ok(), "{kind:?}");
            assert!(ALL.iter().all(|t| bytes(t.key) != Some(blank(kind))));
        }
        assert_eq!(of(Kind::Document).count(), 4);
        assert_eq!(of(Kind::Spreadsheet).count(), 2);
        assert_eq!(of(Kind::Presentation).count(), 1);
    }
}
