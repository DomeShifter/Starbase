//! #1099 follow-up: `public_change` is the owner's alone (the server refuses anyone else).
use super::*;
use crate::role::Role;
use crate::ui::share_dialog::{Kind, ShareDialog};

fn dialog(you: Role) -> ShareDialog {
    let mut d = ShareDialog::new(Kind::Doc, "Plan");
    d.load(Vec::new(), Vec::new(), None, you);
    d.load_extras(Some(PublicLink { on: false, url: "x".into(), ..PublicLink::default() }));
    // The switch is turned on in the draft (what a click does).
    d.public.as_mut().unwrap().now.on = true;
    d
}

#[test]
fn only_the_owner_sends_a_public_change() {
    assert_eq!(dialog(Role::Owner).public_change().map(|c| c.on), Some(true), "positive control: the owner's change is sent");
    for you in [Role::Editor, Role::Commenter, Role::Viewer] {
        let d = dialog(you);
        assert!(d.public_change().is_none(), "{you:?} sends no public change");
        assert!(d.extras_undo().is_none(), "{you:?} has nothing to undo");
        assert!(!d.extras_changed());
    }
}

/// James, 25 Dec 2026: a public link sends the file as it is, with a clear warning. Every kind that can have a
/// public link has one, and it names what people forget is in there.
#[test]
fn every_kind_with_a_public_link_says_what_the_link_gives_away() {
    for kind in [Kind::Sheet, Kind::Doc, Kind::Slides, Kind::File, Kind::Folder, Kind::Album, Kind::Notebook, Kind::Drive] {
        assert_eq!(public_warning(kind, "x").is_empty(), !kind.has_public_link(), "{kind:?}");
    }
    let has = |kind, name: &str, words: &[&str]| words.iter().all(|w| public_warning(kind, name).contains(w));
    assert!(has(Kind::Doc, "Plan", &["comments", "suggested changes", "usernames", "saved it last", "hidden text", "View only", "latest version"]));
    assert!(has(Kind::Sheet, "Plan", &["comments and notes", "usernames", "hidden sheets, rows and columns", "View only", "latest version"]));
    assert!(has(Kind::Slides, "Plan", &["comments", "usernames", "speaker notes", "hidden slides", "View only", "latest version"]));
    assert!(has(Kind::File, "a.jpg", &["whole file", "where a photo was taken", "latest version"]));
}

/// Shared from Drive the window only knows "a file": a document still gets a document's words.
#[test]
fn a_file_shared_from_drive_gets_the_words_of_what_it_is() {
    for (name, kind) in [
        ("Plan.docx", Kind::Doc),
        ("PLAN.ODT", Kind::Doc),
        ("old.doc", Kind::Doc),
        ("a.docm", Kind::Doc),
        ("a.dotx", Kind::Doc),
        ("a.rtf", Kind::Doc),
        ("a.b.xlsx", Kind::Sheet),
        ("a.xlsm", Kind::Sheet),
        ("a.xlsb", Kind::Sheet),
        ("a.xls", Kind::Sheet),
        ("a.xltx", Kind::Sheet),
        ("a.ods", Kind::Sheet),
        ("Talk.pptx", Kind::Slides),
        ("a.pptm", Kind::Slides),
        ("a.ppsx", Kind::Slides),
        ("a.ppt", Kind::Slides),
        ("a.potx", Kind::Slides),
        ("a.odp", Kind::Slides),
        ("docx", Kind::File),
        ("a.jpg", Kind::File),
    ] {
        assert_eq!(public_warning(Kind::File, name), public_warning(kind, ""), "{name}");
    }
}

/// Card 340: every ending the apps open (the one table) gets the warning of its kind. A .csv is plain text:
/// it has no comments, hidden sheets or names to warn about, so it keeps the words for a file.
#[test]
fn every_ending_the_apps_open_has_the_warning_of_its_kind() {
    use starbase_templates::kinds::{FileKind, TABLE};
    let mut wrong = Vec::new();
    for (ending, kind) in TABLE {
        let want = match kind {
            _ if ending == ".csv" => Kind::File,
            FileKind::Sheet => Kind::Sheet,
            FileKind::Doc | FileKind::Legacy => Kind::Doc,
            FileKind::Slides => Kind::Slides,
            FileKind::Board => Kind::File,
        };
        for name in [format!("Plan{ending}"), format!("PLAN{}", ending.to_uppercase())] {
            if public_warning(Kind::File, &name) != public_warning(want, "") {
                wrong.push(format!("{name}: not the words of {want:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
