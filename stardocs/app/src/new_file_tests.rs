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

fn same_text(name: &str, doc: &Document, own: &Document) {
    let (got, want) = (&doc.styles.default_chr, &own.styles.default_chr);
    assert_eq!((&got.lang, &got.font, got.size), (&want.lang, &want.font, want.size), "{name}");
}

fn same_look(name: &str, file: &[u8], lang: &str) {
    let (doc, own) = (read(name, file), own(lang));
    same_text(name, &doc, &own);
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
    let [(_, british), (_, us)] = reports();
    assert_eq!(text(us), text(british), "report: the same words");
}

/// The report (card 629), British and American.
fn reports() -> [(&'static str, &'static [u8]); 2] {
    [("en-GB", English::British), ("en-US", English::American)].map(|(lang, e)| (lang, bytes_in("report", e).expect("the report")))
}

/// The body's paragraphs: style, words, and the look of the first letter as drawn.
fn lines(d: &Document) -> Vec<(String, String, Look)> {
    d.body
        .iter()
        .filter_map(|b| b.as_para())
        .map(|p| {
            let (chr, para) = (d.styles.resolve_char(p.props.style.as_deref(), p.props_of_char(0)), d.styles.resolve_para(&p.props));
            let look = Look {
                size: chr.size,
                bold: chr.bold,
                colour: format!("{:?}", chr.color),
                font: format!("{:?}", chr.font),
                around: (para.space_before, para.space_after),
            };
            (p.props.style.clone().unwrap_or_default(), p.plain_text().trim().to_string(), look)
        })
        .collect()
}

#[derive(Debug, PartialEq)]
struct Look {
    size: f32,
    bold: bool,
    colour: String,
    font: String,
    around: (f32, f32),
}

/// One hand made all four: the report's headings, title, text and grey line look as the CV's do, but as real styles.
#[test]
fn the_report_looks_like_the_other_templates() {
    let cv = lines(&read("cv", bytes("cv").expect("the CV")));
    let of = |all: &[(String, String, Look)], words: &str| all.iter().position(|l| l.1.starts_with(words)).unwrap_or_else(|| panic!("no {words}"));
    for (lang, file) in reports() {
        let doc = read("report", file);
        same_text("report", &doc, &own(lang));
        let report = lines(&doc);
        for (mine, style, theirs) in [
            ("Report title", "Title", "Your Name"),
            ("Introduction", "Heading1", "Experience"),
            ("Conclusions", "Heading1", "Experience"),
            ("Say why the report", "Normal", "Two or three sentences"),
        ] {
            // The contents list names the headings first.
            let at = report.iter().rposition(|l| l.1.starts_with(mine)).unwrap_or_else(|| panic!("no {mine}"));
            assert_eq!(report[at].0, style, "{mine}: a real style");
            assert_eq!(report[at].2, cv[of(&cv, theirs)].2, "{lang}: {mine} looks like {theirs}");
        }
        let grey = &report[of(&report, "Your Name")].2;
        assert_eq!((grey.size, &grey.colour), (cv[of(&cv, "Town, Country")].2.size, &cv[of(&cv, "Town, Country")].2.colour));
    }
}

fn contents(d: &Document) -> Vec<String> {
    let entry = |p: &wordcraft_doc::Paragraph| p.props.style.as_deref().is_some_and(|s| s.starts_with("TOC") && s != "TOCHeading");
    let result = |p: &wordcraft_doc::Paragraph| {
        p.objects.iter().find_map(|o| match o {
            wordcraft_doc::para::InlineObject::Field { instr, result, .. } if instr.trim().starts_with("PAGEREF") => Some(result.clone()),
            _ => None,
        })
    };
    let words = |p: &wordcraft_doc::Paragraph| p.plain_text().split('\t').next().unwrap_or_default().trim().to_string();
    d.body.iter().filter_map(|b| b.as_para()).filter(|p| entry(p)).map(|p| format!("{} {}", words(p), result(p).unwrap_or_default())).collect()
}

/// As it opens, the contents list is the one Docs makes itself (words and page numbers); after a heading is
/// changed, Update makes the new one, and it is still there after saving.
#[test]
fn the_reports_contents_list_is_right_as_it_opens() {
    for (lang, file) in reports() {
        let mut s = wordcraft_engine::Session::new(read("report", file));
        let opened = contents(&s.doc);
        let want = ["Summary", "Introduction", "Findings", "First finding", "Second finding", "Conclusions", "References"];
        assert_eq!(opened, want.map(|w| format!("{w} 2")), "{lang}");
        assert_eq!(s.layout().pages.len(), 2, "{lang}");
        let run = |s: &mut wordcraft_engine::Session, id: &str, v: serde_json::Value| {
            s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"));
        };
        run(&mut s, "references.updateToc", serde_json::json!({}));
        assert_eq!(contents(&s.doc), opened, "{lang}: as Docs makes it");
        let at = s.doc.body.iter().rposition(|b| b.as_para().is_some_and(|p| p.plain_text().trim() == "Findings")).expect("the heading");
        let end = s.doc.body[at].as_para().expect("a paragraph").len();
        let pos = wordcraft_doc::Pos { story: wordcraft_doc::StoryRef::Body, path: wordcraft_doc::Path::top(at), off: end };
        s.sel = wordcraft_engine::Selection::caret(pos);
        run(&mut s, "text.insert", serde_json::json!({"text": " so far"}));
        run(&mut s, "references.updateToc", serde_json::json!({}));
        let changed = contents(&s.doc);
        assert_eq!((changed.len(), changed[2].as_str()), (7, "Findings so far 2"), "{lang}");
        let saved = wordcraft_engine::io::save_bytes("report.docx", &s.doc).expect("saved");
        assert_eq!(contents(&read("again", &saved)), changed, "{lang}: after saving");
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
