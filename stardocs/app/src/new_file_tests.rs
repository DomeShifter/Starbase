//! Card 499: the blank document and the templates the server hands out, read by the real engine:
//! a language is named inside, and the look is the one Docs gives its own new documents (card 143).
#![allow(clippy::expect_used, clippy::panic, reason = "tests")]
use starbase_templates::{English, Kind, blank, blank_in, bytes, bytes_in};
use wordcraft_doc::Document;

fn read(name: &str, file: &[u8]) -> Document {
    wordcraft_engine::io::open_bytes("new.docx", file).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Docs' own new document in `lang`.
fn own(lang: &str) -> Document {
    let mut d = wordcraft_engine::blank_document(&Default::default());
    crate::shell::docs_look(&mut d);
    let styles = std::sync::Arc::make_mut(&mut d.styles);
    styles.default_chr.lang = Some(lang.into());
    // Card 567: Docs' new blank document is 12, but the templates stay wholly as they were: 11, and the old heading sizes.
    styles.default_chr.size = Some(11.0);
    for (id, size) in [("Heading1", 20.0), ("Heading2", 16.0), ("Heading3", 14.0), ("Heading4", 12.0), ("Heading5", 12.0), ("Heading6", 12.0)] {
        styles.get_mut(id).expect("a heading").chr.size = Some(size);
    }
    d
}

fn same_look(name: &str, file: &[u8], lang: &str) {
    let (doc, own) = (read(name, file), own(lang));
    let (got, want) = (&doc.styles.default_chr, &own.styles.default_chr);
    assert_eq!((&got.lang, &got.font, got.size), (&want.lang, &want.font, want.size), "{name}");
    for st in &own.styles.styles {
        let mine = doc.styles.get(&st.id).unwrap_or_else(|| panic!("{name}: no style {}", st.id));
        assert_eq!((&mine.chr.font, mine.chr.size, &mine.name), (&st.chr.font, st.chr.size, &st.name), "{name}: {}", st.id);
        assert_eq!((mine.para.space_before, mine.para.space_after), (st.para.space_before, st.para.space_after), "{name}: {}", st.id);
    }
    let (p, q) = (&doc.styles.default_para, &own.styles.default_para);
    assert_eq!((p.space_after, &p.line_spacing), (q.space_after, &q.line_spacing), "{name}: spacing");
}

#[test]
fn new_documents_are_british_and_look_like_docs_own() {
    same_look("blank", blank(Kind::Document), "en-GB");
    for key in ["letter", "cv", "meeting-notes"] {
        same_look(key, bytes(key).expect("a template"), "en-GB");
    }
}

/// The American templates differ from the British in their language only (the blank document in its
/// paper too: `usual_language_tests.rs` of the server).
#[test]
fn american_ones_are_the_same_but_for_the_language() {
    let text = |file: &[u8]| read("text", file).plain_text(wordcraft_doc::StoryRef::Body);
    same_look("blank", blank_in(Kind::Document, English::American), "en-US");
    assert_eq!(blank_in(Kind::Document, English::British), blank(Kind::Document));
    for key in ["letter", "cv", "meeting-notes"] {
        let us = bytes_in(key, English::American).expect("a template");
        same_look(key, us, "en-US");
        assert_eq!(text(us), text(bytes(key).expect("a template")), "{key}: the same words");
        assert_eq!(bytes_in(key, English::British), bytes(key));
    }
}

/// Writes nothing: prints the `word/styles.xml` that `starsheets/scripts/docs-styles.xml` holds, for when
/// Docs' look changes (`cargo test -p stardocs print_the_styles -- --ignored --nocapture`).
#[test]
#[ignore = "prints a file for make-templates.py"]
fn print_the_styles() {
    use std::io::Read;
    let file = wordcraft_engine::io::save_bytes("new.docx", &own("en-GB")).expect("saved");
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(file)).expect("a zip");
    let mut s = String::new();
    z.by_name("word/styles.xml").expect("styles").read_to_string(&mut s).expect("text");
    println!("STYLES {s}");
}
