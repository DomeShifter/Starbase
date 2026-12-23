//! Card 524: a comment that lies in a field (cross-reference, citation, date...) stays on its words when a
//! writer opens a Word file and saves it. The marks are read from the saved XML, never with the engine's
//! own reader: it may be blind in the same way.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::io::{Read, Write};

use serde_json::json;
use wordcraft_engine::Session;
use wordcraft_engine::io::save_bytes;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
const START: &str = r#"<w:commentRangeStart w:id="7"/>"#;
const END: &str = r#"<w:commentRangeEnd w:id="7"/><w:r><w:commentReference w:id="7"/></w:r>"#;

fn word_file(body: &str) -> Vec<u8> {
    let parts = [
        (
            "[Content_Types].xml",
            format!(
                r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{CT}.document.main+xml"/><Override PartName="/word/comments.xml" ContentType="{CT}.comments+xml"/></Types>"#
            ),
        ),
        (
            "_rels/.rels",
            format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{RELS}/officeDocument" Target="word/document.xml"/></Relationships>"#
            ),
        ),
        (
            "word/_rels/document.xml.rels",
            format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{RELS}/comments" Target="comments.xml"/></Relationships>"#
            ),
        ),
        ("word/document.xml", format!(r#"<w:document xmlns:w="{W}"><w:body>{body}</w:body></w:document>"#)),
        (
            "word/comments.xml",
            format!(
                r#"<w:comments xmlns:w="{W}"><w:comment w:id="7" w:author="Ann" w:date="2026-12-01T09:00:00Z"><w:p><w:r><w:t>Which one?</w:t></w:r></w:p></w:comment></w:comments>"#
            ),
        ),
    ];
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, text) in parts {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn run(text: &str) -> String {
    format!(r#"<w:r><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}

/// A field as Word writes one: its code, then what it shows.
fn field(code: &str, shows: &str) -> String {
    let mark = |kind: &str| format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#);
    let code = format!(r#"<w:r><w:instrText xml:space="preserve"> {code} </w:instrText></w:r>"#);
    format!("{}{code}{}{shows}{}", mark("begin"), mark("separate"), mark("end"))
}

/// `file` opened as the page opens it, one letter typed at the end if `typed`, and saved.
fn opened_and_saved(file: &[u8], typed: bool) -> Result<Vec<u8>, String> {
    let mut s = Session::new(Default::default());
    s.author = "Writer".into();
    let data = wordcraft_engine::cmd::insert::base64_encode(file);
    s.run("file.open", &json!({ "path": "t.docx", "data": data })).map_err(|e| e.to_string())?;
    if typed {
        s.run("caret.docEnd", &json!({})).map_err(|e| e.to_string())?;
        s.run("text.insert", &json!({ "text": "x" })).map_err(|e| e.to_string())?;
    }
    s.stamp_save();
    save_bytes("t.docx", &s.doc).map_err(|e| e.to_string())
}

/// The letters between `from` and `to` in the saved document.xml.
fn letters_between(saved: &[u8], from: &str, to: &str) -> String {
    let mut xml = String::new();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(saved)).unwrap();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    let start = xml.find(from).unwrap_or_else(|| panic!("no {from} in {xml}"));
    let end = xml.find(to).unwrap_or_else(|| panic!("no {to} in {xml}"));
    let inside = xml.get(start..end).unwrap_or_else(|| panic!("the end stands before the start: {xml}"));
    inside
        .split("<w:t")
        .skip(1)
        .filter(|t| t.starts_with([' ', '>']))
        .filter_map(|t| t.split_once('>')?.1.split_once("</w:t>"))
        .map(|t| t.0)
        .collect()
}

fn commented_words(body: &str) -> String {
    let saved = opened_and_saved(&word_file(body), false).unwrap();
    letters_between(&saved, "<w:commentRangeStart", "<w:commentRangeEnd")
}

/// What a comment on the whole of a field's text is on after a save.
fn on_all_of(code: &str) -> String {
    let inside = format!("{START}{}{END}", run("Smith 2020"));
    commented_words(&format!("<w:p>{}{}{}</w:p>", run("see "), field(code, &inside), run(" there")))
}

#[test]
fn field_comment_control_beside_and_in_a_link_or_box() {
    let p = |inner: String| format!("<w:p>{}{inner}{}</w:p>", run("see "), run(" there"));
    let on = format!("{START}{}{END}", run("Smith 2020"));
    assert_eq!(commented_words(&p(on.clone())), "Smith 2020");
    assert_eq!(commented_words(&p(format!("{START}{}{END}", field("REF a", &run("Smith 2020"))))), "Smith 2020");
    assert_eq!(commented_words(&p(format!(r#"<w:hyperlink w:anchor="a">{on}</w:hyperlink>"#))), "Smith 2020");
    assert_eq!(commented_words(&p(format!("<w:sdt><w:sdtPr/><w:sdtContent>{on}</w:sdtContent></w:sdt>"))), "Smith 2020");
}

#[test]
fn field_comment_on_a_cross_reference() {
    assert_eq!(on_all_of("REF a \\h"), "Smith 2020");
}

#[test]
fn field_comment_on_a_citation() {
    assert_eq!(on_all_of("CITATION Smi20 \\l 2057"), "Smith 2020");
}

#[test]
fn field_comment_on_a_link_written_as_a_field() {
    assert_eq!(on_all_of("HYPERLINK \"http://example.com/a\""), "Smith 2020");
}

#[test]
fn field_comment_on_a_simple_field() {
    let inside = format!("{START}{}{END}", run("Smith 2020"));
    let body = format!(r#"<w:p>{}<w:fldSimple w:instr=" REF a ">{inside}</w:fldSimple>{}</w:p>"#, run("see "), run(" there"));
    assert_eq!(commented_words(&body), "Smith 2020");
}

/// The field is one thing in Docs, so a comment on some of its words may take in the rest, never nothing.
#[test]
fn field_comment_on_some_of_the_words() {
    let inside = format!("{}{START}{}{END}", run("Smith "), run("2020"));
    let on = commented_words(&format!("<w:p>{}{}{}</w:p>", run("see "), field("REF a", &inside), run(" there")));
    assert!(on == "2020" || on == "Smith 2020", "on {on:?}");
}

#[test]
fn field_comment_that_begins_or_ends_in_a_field() {
    let into = format!("<w:p>{START}{}{}{}</w:p>", run("see "), field("REF a", &format!("{}{END}", run("Smith 2020"))), run(" there"));
    let out_of = format!("<w:p>{}{}{}{END}</w:p>", run("see "), field("REF a", &format!("{START}{}", run("Smith 2020"))), run(" there"));
    assert_eq!([commented_words(&into), commented_words(&out_of)], ["see Smith 2020", "Smith 2020 there"]);
}

#[test]
fn field_comment_in_a_bibliography_of_two_paragraphs() {
    let f = field("BIBLIOGRAPHY", &format!("{START}{}{END}</w:p><w:p>{}", run("Smith 2020"), run("Young 2021")));
    assert_eq!(commented_words(&format!("<w:p>{f}</w:p>")), "Smith 2020");
}

#[test]
fn field_bookmark_on_a_cross_reference() {
    let inside = format!(r#"<w:bookmarkStart w:id="3" w:name="here"/>{}<w:bookmarkEnd w:id="3"/>"#, run("Smith 2020"));
    let saved = opened_and_saved(&word_file(&format!("<w:p>{}{}</w:p>", run("see "), field("REF a", &inside))), false).unwrap();
    assert_eq!(letters_between(&saved, "<w:bookmarkStart", "<w:bookmarkEnd"), "Smith 2020");
}

/// The meter's half: every .docx in `$FIELD_TRIAL_IN` opened and saved, unchanged and with one letter typed at
/// the end, into `$FIELD_TRIAL_OUT`. A script outside this program compares the marks in the XML.
#[test]
#[ignore = "by hand: needs a folder of documents"]
fn field_trial_writes_its_files() {
    let folder = |name: &str| std::path::PathBuf::from(std::env::var(name).unwrap());
    let (from, to) = (folder("FIELD_TRIAL_IN"), folder("FIELD_TRIAL_OUT"));
    std::fs::create_dir_all(&to).unwrap();
    let (mut written, mut failed) = (0, 0);
    for file in std::fs::read_dir(from).unwrap().map(|e| e.unwrap().path()) {
        let (name, bytes) = (file.file_stem().unwrap().to_string_lossy().into_owned(), std::fs::read(&file).unwrap());
        for (what, typed) in [("same", false), ("typed", true)] {
            match std::panic::catch_unwind(|| opened_and_saved(&bytes, typed)) {
                Ok(Ok(saved)) => {
                    std::fs::write(to.join(format!("{name}.{what}.docx")), saved).unwrap();
                    written += 1;
                }
                other => {
                    failed += 1;
                    println!("NOT SAVED {name} {what}: {}", other.map_or("crashed".into(), |r| r.unwrap_err()));
                }
            }
        }
    }
    println!("TRIAL written {written}, failed {failed}");
    assert!(written > 0);
}
