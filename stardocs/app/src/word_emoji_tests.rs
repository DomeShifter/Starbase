//! Card 517: an emoji typed in Word is still there after Docs opened the file and saved it. The saved XML is
//! read here piece by piece, never with the engine's own reader: it may be blind in the same way.
//!
//! The markup is Word's: a `w16se:symEx` in a Choice and the plain text in its Fallback, as printed at
//! office-watch.com/2017/outlook-discovers-emoji-goodbye-j-hello-color-smiley. The element, also straight in
//! a run and with an eight-digit code, is in [MS-DOCX] 2.7.1.1 and 2.7.3.1. The files are made up.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::io::{Read, Write};

use serde_json::json;
use wordcraft_engine::Session;
use wordcraft_engine::io::save_bytes;

const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006";
const TYPES: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
const NAMES: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" "#,
    r#"xmlns:w16se="http://schemas.microsoft.com/office/word/2015/wordml/symex" mc:Ignorable="w16se""#
);

/// The parts of the test file beside the body: name, root element, what is in it.
type Part<'a> = (&'a str, &'a str, String);

fn word_file(body: &str, parts: &[Part<'_>]) -> Vec<u8> {
    let (mut types, mut rels) = (String::new(), String::new());
    for (i, (name, _, _)) in parts.iter().enumerate() {
        let kind = name.trim_end_matches(|c: char| c.is_ascii_digit());
        types.push_str(&format!(r#"<Override PartName="/word/{name}.xml" ContentType="{TYPES}.{kind}+xml"/>"#));
        rels.push_str(&format!(r#"<Relationship Id="rId{}" Type="{RELS}/{kind}" Target="{name}.xml"/>"#, i + 1));
    }
    let mut files = vec![
        (
            "[Content_Types].xml".to_string(),
            format!(
                r#"<Types xmlns="{PACKAGE}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{TYPES}.document.main+xml"/>{types}</Types>"#
            ),
        ),
        (
            "_rels/.rels".to_string(),
            format!(
                r#"<Relationships xmlns="{PACKAGE}/relationships"><Relationship Id="rId1" Type="{RELS}/officeDocument" Target="word/document.xml"/></Relationships>"#
            ),
        ),
        ("word/_rels/document.xml.rels".to_string(), format!(r#"<Relationships xmlns="{PACKAGE}/relationships">{rels}</Relationships>"#)),
        ("word/document.xml".to_string(), format!("<w:document {NAMES}><w:body>{body}</w:body></w:document>")),
    ];
    for (name, root, inner) in parts {
        files.push((format!("word/{name}.xml"), format!("<w:{root} {NAMES}>{inner}</w:{root}>")));
    }
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, text) in files {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

/// `file` opened as the page opens it and saved; with `typed`, after one letter at the end.
fn opened_and_saved(file: &[u8], typed: bool) -> Vec<u8> {
    let mut s = Session::new(Default::default());
    let data = wordcraft_engine::cmd::insert::base64_encode(file);
    s.run("file.open", &json!({ "path": "t.docx", "data": data })).unwrap();
    if typed {
        s.run("caret.docEnd", &json!({})).unwrap();
        s.run("text.insert", &json!({ "text": "x" })).unwrap();
    }
    s.stamp_save();
    save_bytes("t.docx", &s.doc).unwrap()
}

/// The XML of the saved parts whose name starts with `word/<part>`.
fn xml_of(saved: &[u8], part: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(saved)).unwrap();
    let mut names: Vec<String> = z.file_names().filter(|n| n.starts_with(&format!("word/{part}"))).map(str::to_string).collect();
    names.sort();
    let mut xml = String::new();
    for n in names {
        z.by_name(&n).unwrap().read_to_string(&mut xml).unwrap();
    }
    xml
}

/// What `w:t` and `w:delText` hold in `xml`, in order. A tag that isn't text adds nothing.
fn letters(xml: &str) -> String {
    let text = |piece: &str| {
        let (tag, text) = piece.split_once('>')?;
        matches!(tag.split(' ').next()?, "w:t" | "w:delText").then(|| text.to_string())
    };
    xml.split('<').filter_map(text).collect()
}

/// The part of `xml` from the first `<name ` or `<name>` to its end tag.
fn inside<'a>(xml: &'a str, name: &str) -> &'a str {
    let start = xml.find(&format!("<{name} ")).or_else(|| xml.find(&format!("<{name}>"))).unwrap_or_else(|| panic!("no {name} in {xml}"));
    let rest = xml.get(start..).unwrap();
    rest.split(&format!("</{name}>")).next().unwrap()
}

/// The letters of the body after opening and saving; the same with a letter typed, and after a second round.
fn body_letters(body: &str) -> String {
    let file = word_file(body, &[]);
    let once = opened_and_saved(&file, false);
    let out = letters(&xml_of(&once, "document"));
    assert_eq!(letters(&xml_of(&opened_and_saved(&once, false), "document")), out, "a second round changes the text");
    assert_eq!(letters(&xml_of(&opened_and_saved(&file, true), "document")), format!("{out}x"), "typing changes the text");
    out
}

fn text(t: &str) -> String {
    format!(r#"<w:r><w:t xml:space="preserve">{t}</w:t></w:r>"#)
}

/// What Word puts in a run for an emoji: the symbol, and `fallback` for a program that doesn't know it.
fn symbol(code: &str, fallback: &str) -> String {
    format!(
        r#"<mc:AlternateContent><mc:Choice Requires="w16se"><w16se:symEx w16se:font="Segoe UI Emoji" w16se:char="{code}"/></mc:Choice>{fallback}</mc:AlternateContent>"#
    )
}

fn emoji(code: &str, shown: &str) -> String {
    format!("<w:r>{}</w:r>", symbol(code, &format!("<mc:Fallback><w:t>{shown}</w:t></mc:Fallback>")))
}

fn smile() -> String {
    emoji("1F60A", "😊")
}

fn para(inner: &str) -> String {
    format!("<w:p>{inner}</w:p>")
}

#[test]
fn word_emoji_between_words_stays() {
    assert_eq!(body_letters(&para(&format!("{}{}{}", text("Hello "), smile(), text(" there")))), "Hello 😊 there");
}

#[test]
fn word_emoji_alone_in_a_paragraph_stays() {
    assert_eq!(body_letters(&para(&smile())), "😊");
}

#[test]
fn word_emoji_several_in_one_paragraph_keep_their_order() {
    let body = para(&format!("{}{}{}{}{}", smile(), text("a"), emoji("1F600", "😀"), emoji("1F389", "🎉"), text("b")));
    assert_eq!(body_letters(&body), "😊a😀🎉b");
}

#[test]
fn word_emoji_in_the_same_run_as_text_stays_in_its_place() {
    let run = format!(
        r#"<w:r><w:t xml:space="preserve">one </w:t>{}<w:t xml:space="preserve"> two</w:t></w:r>"#,
        symbol("1F60A", "<mc:Fallback><w:t>😊</w:t></mc:Fallback>")
    );
    assert_eq!(body_letters(&para(&run)), "one 😊 two");
}

/// The words around it keep their formatting, and so does the emoji.
#[test]
fn word_emoji_among_formatted_text() {
    let bold = |inner: &str| format!("<w:r><w:rPr><w:b/></w:rPr>{inner}</w:r>");
    let symbol = symbol("1F60A", "<mc:Fallback><w:t>😊</w:t></mc:Fallback>");
    let body = para(&format!("{}{}{}{}", text("plain "), bold(r#"<w:t xml:space="preserve">bold </w:t>"#), bold(&symbol), text(" plain")));
    assert_eq!(body_letters(&body), "plain bold 😊 plain");
    let xml = xml_of(&opened_and_saved(&word_file(&body, &[]), false), "document");
    let bold: String = xml.split("<w:r>").filter(|r| r.contains("<w:b/>")).map(letters).collect();
    assert_eq!(bold, "bold 😊");
}

#[test]
fn word_emoji_in_a_link_stays_in_the_link() {
    let link = format!(r#"<w:hyperlink w:anchor="there">{}{}</w:hyperlink>"#, text("go "), smile());
    let body = para(&format!("{link}{}", text(" now")));
    assert_eq!(body_letters(&body), "go 😊 now");
    let xml = xml_of(&opened_and_saved(&word_file(&body, &[]), false), "document");
    assert_eq!(letters(inside(&xml, "w:hyperlink")), "go 😊");
}

#[test]
fn word_emoji_in_a_table_cell_stays_in_the_cell() {
    let cell = |inner: &str| format!("<w:tc>{}</w:tc>", para(inner));
    let grid = r#"<w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>"#;
    let body =
        format!("<w:tbl>{grid}<w:tr>{}{}</w:tr></w:tbl>{}", cell(&format!("{}{}", text("yes "), smile())), cell(&text("no")), para(&text("end")));
    assert_eq!(body_letters(&body), "yes 😊noend");
    let xml = xml_of(&opened_and_saved(&word_file(&body, &[]), false), "document");
    assert_eq!(letters(inside(&xml, "w:tc")), "yes 😊");
}

#[test]
fn word_emoji_in_header_footer_notes_and_comment() {
    let with = |t: &str| para(&format!("{}{}", text(t), smile()));
    let parts = [
        ("header1", "hdr", with("head ")),
        ("footer1", "ftr", with("foot ")),
        ("footnotes", "footnotes", format!(r#"<w:footnote w:id="1">{}</w:footnote>"#, with("note "))),
        ("endnotes", "endnotes", format!(r#"<w:endnote w:id="1">{}</w:endnote>"#, with("last "))),
        ("comments", "comments", format!(r#"<w:comment w:id="7" w:author="Ann" w:date="2026-12-01T09:00:00Z">{}</w:comment>"#, with("why "))),
    ];
    let marked = format!(r#"<w:commentRangeStart w:id="7"/>{}<w:commentRangeEnd w:id="7"/><w:r><w:commentReference w:id="7"/></w:r>"#, text("word"));
    let notes = r#"<w:r><w:footnoteReference w:id="1"/></w:r><w:r><w:endnoteReference w:id="1"/></w:r>"#;
    let section = r#"<w:sectPr><w:headerReference w:type="default" r:id="rId1"/><w:footerReference w:type="default" r:id="rId2"/></w:sectPr>"#;
    let saved = opened_and_saved(&word_file(&format!("{}{section}", para(&format!("{marked}{notes}"))), &parts), false);
    for (part, wanted) in
        [("header", "head 😊"), ("footer", "foot 😊"), ("footnotes", "note 😊"), ("endnotes", "last 😊"), ("comments.xml", "why 😊")]
    {
        assert_eq!(letters(&xml_of(&saved, part)), wanted, "{part}");
    }
}

#[test]
fn word_emoji_in_a_tracked_change_stays_in_it() {
    let by = r#"w:author="Ann" w:date="2026-12-01T09:00:00Z""#;
    let gone = format!("<w:r>{}</w:r>", symbol("1F389", "<mc:Fallback><w:delText>🎉</w:delText></mc:Fallback>"));
    let body = para(&format!(r#"{}<w:ins w:id="1" {by}>{}</w:ins><w:del w:id="2" {by}>{gone}</w:del>{}"#, text("a"), smile(), text("b")));
    let xml = xml_of(&opened_and_saved(&word_file(&body, &[]), false), "document");
    assert_eq!(letters(&xml), "a😊🎉b");
    assert_eq!(letters(inside(&xml, "w:ins")), "😊");
    let deleted = inside(&xml, "w:del");
    assert_eq!(letters(deleted), "🎉");
    assert!(deleted.contains("<w:delText"), "{deleted}");
}

/// An emoji of several code points, in one piece and in a piece for each code point.
#[test]
fn word_emoji_of_more_than_one_code_point() {
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
    let thumb = "\u{1F44D}\u{1F3FD}";
    assert_eq!(body_letters(&para(&format!("{}{}", text("we "), emoji("1F468", family)))), format!("we {family}"));
    let pieces = para(&format!("{}{}", emoji("1F44D", "\u{1F44D}"), emoji("1F3FD", "\u{1F3FD}")));
    assert_eq!(body_letters(&pieces), thumb);
}

/// Nothing to fall back on: the character comes from the symbol itself.
#[test]
fn word_emoji_without_a_fallback() {
    for fallback in
        ["", "<mc:Fallback/>", "<mc:Fallback>\n  </mc:Fallback>", "<mc:Fallback><w:t/></mc:Fallback>", "<mc:Fallback><w:t></w:t></mc:Fallback>"]
    {
        let body = para(&format!("{}<w:r>{}</w:r>{}", text("a"), symbol("1F60A", fallback), text("b")));
        assert_eq!(body_letters(&body), "a😊b", "{fallback}");
    }
}

/// The symbol straight in the run, with the eight-digit code of the specification.
#[test]
fn word_emoji_symbol_straight_in_a_run() {
    let run = r#"<w:r><w:t>[</w:t><w16se:symEx w16se:font="Segoe UI Emoji" w16se:char="0001F600"/><w:t>]</w:t></w:r>"#;
    assert_eq!(body_letters(&para(run)), "[😀]");
}

/// A symbol with a four-digit code is what `w:sym` is for: it is saved as one, in its own font.
#[test]
fn word_emoji_symbol_with_a_short_code() {
    let run = r#"<w:r><w:t>a</w:t><w16se:symEx w16se:font="Segoe UI Emoji" w16se:char="263A"/><w:t>b</w:t></w:r>"#;
    let xml = xml_of(&opened_and_saved(&word_file(&para(run), &[]), false), "document");
    let around = xml.find(">a</w:t>").zip(xml.find(r#"<w:sym w:font="Segoe UI Emoji" w:char="263A"/>"#)).zip(xml.find(">b</w:t>"));
    assert!(around.is_some_and(|((a, sym), b)| a < sym && sym < b), "{xml}");
}

/// The branch may stand around the whole run, and hold more than one letter.
#[test]
fn word_emoji_branch_around_a_run() {
    let body = para(&format!(
        r#"{}<mc:AlternateContent><mc:Choice Requires="w16se"><w:r><w16se:symEx w16se:font="Segoe UI Emoji" w16se:char="1F60A"/></w:r></mc:Choice><mc:Fallback>{}</mc:Fallback></mc:AlternateContent>"#,
        text("a "),
        text("😊")
    ));
    assert_eq!(body_letters(&body), "a 😊");
}
