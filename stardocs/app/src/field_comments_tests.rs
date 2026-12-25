//! Card 524: a comment that lies in a field (cross-reference, citation, date...) stays on its words when a
//! writer opens a Word file and saves it. The marks are read from the saved XML, never with the engine's
//! own reader: it may be blind in the same way.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::io::{Read, Write};

use serde_json::json;
use wordcraft_doc::{InlineObject, Paragraph, Pos, StoryRef};
use wordcraft_engine::Session;
use wordcraft_engine::io::save_bytes;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
const START: &str = r#"<w:commentRangeStart w:id="7"/>"#;
const END: &str = r#"<w:commentRangeEnd w:id="7"/><w:r><w:commentReference w:id="7"/></w:r>"#;

fn word_file(body: &str) -> Vec<u8> {
    word_file_of(format!(r#"<w:document xmlns:w="{W}"><w:body>{body}</w:body></w:document>"#), &[7])
}

/// A file with this document.xml and a comment by Ann for each of `ids`.
fn word_file_of(document: String, ids: &[u32]) -> Vec<u8> {
    let comment = |id: &u32| {
        format!(r#"<w:comment w:id="{id}" w:author="Ann" w:date="2026-12-01T09:00:00Z"><w:p><w:r><w:t>Which one?</w:t></w:r></w:p></w:comment>"#)
    };
    let comments: String = ids.iter().map(comment).collect();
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
        ("word/document.xml", document),
        ("word/comments.xml", format!(r#"<w:comments xmlns:w="{W}">{comments}</w:comments>"#)),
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
    let mut s = opened(file)?;
    if typed {
        s.run("caret.docEnd", &json!({})).map_err(|e| e.to_string())?;
        s.run("text.insert", &json!({ "text": "x" })).map_err(|e| e.to_string())?;
    }
    saved(&mut s)
}

fn opened(file: &[u8]) -> Result<Session, String> {
    let mut s = Session::new(Default::default());
    s.author = "Writer".into();
    let data = wordcraft_engine::cmd::insert::base64_encode(file);
    s.run("file.open", &json!({ "path": "t.docx", "data": data })).map_err(|e| e.to_string())?;
    Ok(s)
}

fn saved(s: &mut Session) -> Result<Vec<u8>, String> {
    s.stamp_save();
    save_bytes("t.docx", &s.doc).map_err(|e| e.to_string())
}

fn document_xml(saved: &[u8]) -> String {
    let mut xml = String::new();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(saved)).unwrap();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    xml
}

/// The saved text with its marks in place: `<a:` and `:a>` around the first comment's words, `b` for the next
/// one, `{` and `}` for a bookmark, `(` and `)` for a part others may edit.
fn layout(saved: &[u8]) -> String {
    let (xml, mut ids, mut out) = (document_xml(saved), Vec::new(), String::new());
    for piece in xml.split('<').skip(1) {
        let (tag, text) = piece.split_once('>').unwrap();
        let mut letter = || {
            let id = tag.split_once("w:id=\"").unwrap().1.split('"').next().unwrap().to_string();
            let n = ids.iter().position(|x| *x == id).unwrap_or_else(|| {
                ids.push(id);
                ids.len() - 1
            });
            char::from(b'a' + u8::try_from(n).unwrap())
        };
        match tag.split([' ', '/']).next().unwrap() {
            "w:commentRangeStart" => out.push_str(&format!("<{}:", letter())),
            "w:commentRangeEnd" => out.push_str(&format!(":{}>", letter())),
            "w:bookmarkStart" => out.push('{'),
            "w:bookmarkEnd" => out.push('}'),
            "w:permStart" => out.push('('),
            "w:permEnd" => out.push(')'),
            "w:t" => out.push_str(text),
            _ => {}
        }
    }
    out
}

/// "see ", `inner`, " there" opened and saved, as [`layout`] shows it.
fn see_there(inner: &str) -> String {
    let body = format!("<w:p>{}{inner}{}</w:p>", run("see "), run(" there"));
    layout(&opened_and_saved(&word_file(&body), false).unwrap())
}

/// The letters between `from` and `to` in the saved document.xml.
fn letters_between(saved: &[u8], from: &str, to: &str) -> String {
    let xml = document_xml(saved);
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

// Right before the repair too, and to stay so.

#[test]
fn field_guard_a_comment_that_ends_just_before_a_field_does_not_grow() {
    let body = format!("<w:p>{START}{}{}{}</w:p>", run("see "), field("REF a", &format!("{END}{}", run("Smith 2020"))), run(" there"));
    assert_eq!(layout(&opened_and_saved(&word_file(&body), false).unwrap()), "<a:see :a>Smith 2020 there");
}

/// The document the server makes of a commenter's save, byte for byte: its own test
/// (`a_comment_that_ends_before_a_field_as_docs_reads_it`) compares `merge`'s answer with this file.
#[test]
fn field_guard_the_servers_own_merge() {
    let document = include_str!("../../../starsheets/crates/server/src/testdata/comment-before-a-field.xml");
    assert!(document.contains(r#"w:fldCharType="separate"/></w:r><w:commentRangeEnd"#), "the end is no longer in the field: {document}");
    let file = word_file_of(document.trim_end().to_string(), &[0]);
    assert_eq!(layout(&opened_and_saved(&file, false).unwrap()), "<a:see :a>Smith 2020 there");
}

/// A table of contents and a citation manager's field keep their text as text, so marks stay exact.
#[test]
fn field_guard_marks_in_a_contents_table_and_an_addin_field() {
    for code in ["TOC \\o &quot;1-1&quot;", "ADDIN ZOTERO_ITEM CSL_CITATION {}"] {
        let part = field(code, &format!("{START}{}{END}{}", run("Smith "), run("2020")));
        assert_eq!(see_there(&part), "see <a:Smith :a>2020 there", "{code}");
        let out_of = field(code, &format!("{}{START}{}", run("Smith "), run("2020")));
        assert_eq!(see_there(&format!("{out_of}{END}")), "see Smith <a:2020:a> there", "{code}");
    }
}

#[test]
fn field_guard_marks_in_a_fields_code() {
    let mark = |kind: &str| format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#);
    let code = |text: &str| format!(r#"<w:r><w:instrText xml:space="preserve">{text}</w:instrText></w:r>"#);
    let with = |code: &str| format!("{}{code}{}{}{}", mark("begin"), mark("separate"), run("Smith"), mark("end"));
    let starts = with(&format!("{}{START}{}", code(" REF "), code("a ")));
    assert_eq!(see_there(&format!("{starts}{END}")), "see <a:Smith:a> there");
    // In a field in the code of another: that field's text is code, so the marks have no words, but stay.
    let nested = with(&format!("{}{}{}", code(" IF "), field("REF a", &format!("{START}{}{END}", run("1"))), code(" = 1 x y ")));
    assert_eq!(see_there(&nested), "see <a::a>Smith there");
}

/// Word starts a citation's text with the space before it: a comment that ends after that space is on the words
/// before the field.
#[test]
fn field_guard_a_comment_that_ends_at_the_fields_first_word_does_not_grow() {
    let f = field("CITATION Smi20", &format!("{}{END}{}", run(" "), run("(Smith 2020)")));
    let body = format!("<w:p>{START}{}{f}</w:p>", run("see"));
    assert_eq!(layout(&opened_and_saved(&word_file(&body), false).unwrap()), "<a:see:a> (Smith 2020)");
}

// The repair.

/// A mark in the code of a field that is itself in a field's text: before the inner one, in its place there.
#[test]
fn field_comment_in_the_code_of_a_field_in_a_link() {
    let mark = |kind: &str| format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#);
    let code = r#"<w:r><w:instrText xml:space="preserve"> REF a </w:instrText></w:r>"#;
    let inner = format!("{}{code}{START}{END}{}{}{}", mark("begin"), mark("separate"), run("Smith"), mark("end"));
    let link = field("HYPERLINK &quot;http://example.com/a&quot;", &format!("{}{inner}", run("Mr ")));
    assert_eq!(see_there(&link), "see Mr <a::a>Smith there");
}

#[test]
fn field_comment_that_starts_after_the_fields_last_word() {
    let f = field("REF a", &format!("{}{START}{}", run("Smith 2020"), run(" ")));
    assert_eq!(see_there(&format!("{f}{}{END}", run("and"))), "see Smith 2020 <a:and:a> there");
}

#[test]
fn field_comment_on_a_field_that_shows_only_a_space() {
    assert_eq!(see_there(&field("REF a", &format!("{START}{}{END}", run(" ")))), "see <a: :a> there");
}

/// Marks are kept, in place, in a field with more pieces than Docs keeps text of.
#[test]
fn field_comment_past_the_last_piece_kept() {
    let inside = format!("{START}{}{END}", run("a").repeat(100_001));
    let link_in_a_reference = field("REF b", &field("HYPERLINK &quot;http://example.com/a&quot;", &inside));
    for long in [field("REF a", &inside), link_in_a_reference] {
        let on = see_there(&long);
        assert!(on.starts_with("see <a:aaa") && on.ends_with("aaa:a> there"), "{} letters, ending {:?}", on.len(), on.get(on.len() - 20..));
    }
}

#[test]
fn field_comment_that_starts_just_before_the_fields_end() {
    let f = field("REF a", &format!("{}{START}", run("Smith 2020")));
    let body = format!("<w:p>{}{f}{}{END}</w:p>", run("see "), run(" there"));
    assert_eq!(layout(&opened_and_saved(&word_file(&body), false).unwrap()), "see Smith 2020<a: there:a>");
}

#[test]
fn field_comments_two_in_one_field() {
    let (start, end) = (START.replace('7', "8"), END.replace('7', "8"));
    let f = field("CITATION Smi20", &format!("{}{START}{}{END}{start}{}{end}{}", run("("), run("Smith "), run("2020"), run(")")));
    let document = format!(r#"<w:document xmlns:w="{W}"><w:body><w:p>{}{f}</w:p></w:body></w:document>"#, run("see "));
    let saved = opened_and_saved(&word_file_of(document, &[7, 8]), false).unwrap();
    assert_eq!(layout(&saved), "see <a:<b:(Smith 2020):a>:b>");
}

#[test]
fn field_comment_from_one_field_into_another() {
    let a = field("REF a", &format!("{}{START}{}", run("Smith "), run("2020")));
    let b = field("REF b", &format!("{}{END}{}", run("Young "), run("2021")));
    assert_eq!(see_there(&format!("{a}{}{b}", run(" and "))), "see <a:Smith 2020 and Young 2021:a> there");
}

#[test]
fn field_comment_in_a_cross_reference_in_a_link() {
    let inner = field("REF a", &format!("{START}{}{END}{}", run("Smith "), run("2020")));
    let link = field("HYPERLINK &quot;http://example.com/a&quot;", &format!("{}{inner}{}", run("Mr "), run(" too")));
    assert_eq!(see_there(&link), "see Mr <a:Smith 2020:a> too there");
}

fn first_paragraph(s: &Session) -> &Paragraph {
    let path = s.doc.para_paths(StoryRef::Body).into_iter().next().unwrap();
    s.doc.para(StoryRef::Body, &path).unwrap()
}

/// Word leaves the marks outside `w:ins`; the field stays one thing all the same.
#[test]
fn field_comment_in_a_field_somebody_inserted() {
    let ins = |x: &str| format!(r#"<w:ins w:id="90" w:author="Ann" w:date="2026-12-01T09:00:00Z">{x}</w:ins>"#);
    let whole = field("REF a", "|");
    let (before, after) = whole.split_once('|').unwrap();
    let f = format!("{}{START}{}{END}{}", ins(before), ins(&run("Smith 2020")), ins(after));
    let file = word_file(&format!("<w:p>{}{f}{}</w:p>", run("see "), run(" there")));
    assert_eq!(layout(&opened_and_saved(&file, false).unwrap()), "see <a:Smith 2020:a> there");
    let s = opened(&file).unwrap();
    let one = |o: &InlineObject| matches!(o, InlineObject::Field { result, .. } if result == "Smith 2020");
    assert!(first_paragraph(&s).objects.iter().any(one), "{:?}", first_paragraph(&s).objects);
}

/// A comment with no range, only its reference: it is at a place, and that place is after the field.
#[test]
fn field_comment_that_is_only_a_reference() {
    let f = field("REF a", &format!(r#"{}<w:r><w:commentReference w:id="7"/></w:r>"#, run("Smith 2020")));
    assert_eq!(see_there(&f), "see Smith 2020:a> there");
}

#[test]
fn field_permission_marks_on_a_cross_reference() {
    let f = field("REF a", &format!(r#"<w:permStart w:id="5" w:edGrp="everyone"/>{}<w:permEnd w:id="5"/>"#, run("Smith 2020")));
    assert_eq!(see_there(&f), "see (Smith 2020) there");
}

#[test]
fn field_comment_stays_on_a_second_save() {
    let f = field("REF a", &format!("{}{START}{}{END}", run("Smith "), run("2020")));
    let first = opened_and_saved(&word_file(&format!("<w:p>{}{f}</w:p>", run("see "))), false).unwrap();
    let second = opened_and_saved(&first, false).unwrap();
    assert_eq!(layout(&first), "see <a:Smith 2020:a>");
    assert_eq!(document_xml(&first), document_xml(&second));
}

/// The date is made today's on opening, and Update writes a cross-reference anew: the comment stays on it.
#[test]
fn field_comment_stays_when_the_field_is_refreshed() {
    let on = |text: &str| format!("{START}{}{END}", run(text));
    let date = see_there(&field("DATE \\@ &quot;yyyy&quot;", &on("1999")));
    assert!(date.starts_with("see <a:2") && date.ends_with(":a> there") && date.len() == "see <a:1999:a> there".len(), "{date}");
    let target = format!(r#"<w:p><w:bookmarkStart w:id="3" w:name="here"/>{}<w:bookmarkEnd w:id="3"/></w:p>"#, run("Young"));
    let mut s = opened(&word_file(&format!("<w:p>{}{}</w:p>{target}", run("see "), field("REF here", &on("Smith"))))).unwrap();
    s.run("references.updateFields", &json!({ "all": true })).unwrap();
    assert_eq!(layout(&saved(&mut s).unwrap()), "see <a:Young:a>{Young}");
}

/// Deleting a commented field deletes its comment, as for any words; Undo brings both back.
#[test]
fn field_comment_goes_and_comes_back_with_its_field() {
    let f = field("REF a", &format!("{START}{}{END}", run("Smith 2020")));
    let mut s = opened(&word_file(&format!("<w:p>{}{f}{}</w:p>", run("see "), run(" there")))).unwrap();
    let before = layout(&saved(&mut s).unwrap());
    let p = first_paragraph(&s);
    let k = p.objects.iter().position(|o| matches!(o, InlineObject::Field { .. })).unwrap();
    let at = p.object_offsets()[k];
    s.run("select.range", &json!({ "anchor": Pos::body(0, at), "focus": Pos::body(0, at + wordcraft_doc::para::OBJ.len_utf8()) })).unwrap();
    s.run("text.delete", &json!({})).unwrap();
    assert_eq!((layout(&saved(&mut s).unwrap()).as_str(), s.doc.comments.len()), ("see  there", 0));
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!((layout(&saved(&mut s).unwrap()), s.doc.comments.len()), (before.clone(), 1));
    assert_eq!(before, "see <a:Smith 2020:a> there");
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

/// Card 621: the last word of a citation manager's commented citation corrected in the Spelling panel's way, saved as Word and
/// opened again: the corrected text is in a field that still is one, and the comment is on it.
#[test]
fn field_a_corrected_word_in_a_citation_is_still_in_it_after_word() {
    let inside = format!("{START}{}{END}", run("Smith and teh"));
    let body = format!("<w:p>{}{}{}</w:p>", run("see "), field("ADDIN ZOTERO_ITEM CSL_CITATION {}", &inside), run(" there"));
    let mut s = opened(&word_file(&body)).unwrap();
    let path = s.doc.para_paths(StoryRef::Body)[0].clone();
    let off = s.doc.para(StoryRef::Body, &path).unwrap().text.find("teh").unwrap();
    let at = |off| Pos { story: StoryRef::Body, path: path.clone(), off };
    s.sel = wordcraft_engine::Selection { anchor: at(off), focus: at(off + 3) };
    s.run("review.applySuggestion", &json!({"text": "the"})).unwrap();
    let file = saved(&mut s).unwrap();
    assert_eq!(layout(&file), "see <a:Smith and the:a> there");
    let again = opened(&file).unwrap();
    let p = again.doc.para(StoryRef::Body, &again.doc.para_paths(StoryRef::Body)[0]).unwrap();
    let field: Vec<(usize, bool)> = p
        .objects_with_offsets()
        .filter_map(|(at, o)| match o {
            InlineObject::FieldStart { instr, .. } => Some((at, instr.contains("ZOTERO_ITEM"))),
            InlineObject::FieldEnd => Some((at, true)),
            _ => None,
        })
        .collect();
    let [(from, true), (to, true)] = field[..] else { panic!("one citation: {field:?}") };
    let shows: String = p.text[from..to].chars().filter(|c| *c != wordcraft_doc::para::OBJ).collect();
    assert_eq!((shows.as_str(), again.doc.comments.len()), ("Smith and the", 1));
}
