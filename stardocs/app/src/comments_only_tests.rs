//! Card 495: "only the comments differ", on files our own program and the server really write.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::io::{Read, Write};

use serde_json::json;
use wordcraft_engine::Session;
use wordcraft_engine::doc::para::OBJ;
use wordcraft_engine::doc::{Document, InlineObject, Path, Pos, StoryRef};
use wordcraft_engine::io::{open_bytes, save_bytes};

use super::{Comment, comments_in, only_comments_differ};

const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
const PNG: &[u8] = include_bytes!("../apple-touch-icon.png");

/// The two files the server's own test merges, and what its merge gives: made by calling
/// `merge(wordcraft-s.docx, wordcraft-u.docx)` in starsheets/crates/server/src/docx_comments_tests.rs
/// (`a_comment_and_reply_as_starbase_docs_writes_them`) and writing the bytes to
/// testdata/server-merged.docx.
const SERVER_START: &[u8] = include_bytes!("../../../starsheets/crates/server/src/testdata/wordcraft-s.docx");
const SERVER_SENT: &[u8] = include_bytes!("../../../starsheets/crates/server/src/testdata/wordcraft-u.docx");
const SERVER_MERGED: &[u8] = include_bytes!("testdata/server-merged.docx");

type Parts = Vec<(String, Vec<u8>)>;

fn zipped(parts: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in parts {
        z.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(bytes).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn unzipped(bytes: &[u8]) -> Parts {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut b = Vec::new();
            f.read_to_end(&mut b).unwrap();
            (f.name().to_string(), b)
        })
        .collect()
}

/// `file` with the first `from` in `part` made `to`; the test is blind if it isn't there.
fn changed(file: &[u8], part: &str, from: &str, to: &str) -> Vec<u8> {
    let mut parts = unzipped(file);
    let p = parts.iter_mut().find(|(n, _)| n == part).unwrap_or_else(|| panic!("no {part}"));
    let text = String::from_utf8(p.1.clone()).unwrap();
    assert!(text.contains(from), "{from} is not in {part}: {text}");
    p.1 = text.replacen(from, to, 1).into_bytes();
    zipped(&parts)
}

fn relationships(list: &[(&str, &str)]) -> String {
    let all: String = list.iter().enumerate().map(|(i, (k, t))| format!(r#"<Relationship Id="rId{}" Type="{k}" Target="{t}"/>"#, i + 1)).collect();
    format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{all}</Relationships>"#)
}

/// A document as Word writes one: names our reader doesn't know, one of every kind of part.
pub(crate) fn word_file(body: &str) -> Vec<u8> {
    let ns = format!(
        r#"xmlns:w="{}" xmlns:r="{RELS}" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#,
        super::W
    );
    let over = |part: &str, kind: &str| format!(r#"<Override PartName="/{part}" ContentType="{kind}"/>"#);
    let types = [
        over("word/document.xml", &format!("{CT}.document.main+xml")),
        over("word/header1.xml", &format!("{CT}.header+xml")),
        over("word/footnotes.xml", &format!("{CT}.footnotes+xml")),
        over("word/styles.xml", &format!("{CT}.styles+xml")),
        over("word/numbering.xml", &format!("{CT}.numbering+xml")),
        over("word/settings.xml", &format!("{CT}.settings+xml")),
        over("docProps/core.xml", "application/vnd.openxmlformats-package.core-properties+xml"),
    ]
    .concat();
    let picture = r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="900000" cy="900000"/><wp:docPr id="1" name="Logo"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="1" name="Logo"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId6"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="900000" cy="900000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#;
    let parts = [
        ("[Content_Types].xml", format!(r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="bin" ContentType="application/octet-stream"/>{types}</Types>"#)),
        ("_rels/.rels", relationships(&[(&format!("{RELS}/officeDocument"), "word/document.xml"), (super::REL_CORE, "docProps/core.xml")])),
        ("word/_rels/document.xml.rels", relationships(&[
            (&format!("{RELS}/styles"), "styles.xml"), (&format!("{RELS}/numbering"), "numbering.xml"), (&format!("{RELS}/settings"), "settings.xml"),
            (&format!("{RELS}/header"), "header1.xml"), (&format!("{RELS}/footnotes"), "footnotes.xml"), (&format!("{RELS}/image"), "media/image1.png"),
            ("http://example.com/relationships/thing", "thing.bin"),
        ]).replace("</Relationships>", &format!(r#"<Relationship Id="link" Type="{RELS}/hyperlink" Target="http://example.com/a" TargetMode="External"/></Relationships>"#))),
        ("word/document.xml", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {ns}><w:body>{body}{picture}<w:sectPr><w:headerReference w:type="default" r:id="rId4"/><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:body></w:document>"#)),
        ("word/header1.xml", format!("<w:hdr {ns}><w:p><w:r><w:t>On top</w:t></w:r></w:p></w:hdr>")),
        ("word/footnotes.xml", format!(r#"<w:footnotes {ns}><w:footnote w:id="2"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t>Below</w:t></w:r></w:p></w:footnote></w:footnotes>"#)),
        ("word/styles.xml", format!(r#"<w:styles {ns}><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:rPr><w:sz w:val="22"/></w:rPr></w:style></w:styles>"#)),
        ("word/numbering.xml", format!(r#"<w:numbering {ns}><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#)),
        ("word/settings.xml", format!(r#"<w:settings {ns}><w:zoom w:percent="90"/><w:defaultTabStop w:val="720"/></w:settings>"#)),
        ("docProps/core.xml", r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Plan</dc:title><cp:revision>4</cp:revision></cp:coreProperties>"#.to_string()),
    ];
    let mut parts: Parts = parts.into_iter().map(|(n, t)| (n.to_string(), t.into_bytes())).collect();
    parts.push(("word/media/image1.png".into(), PNG.to_vec()));
    parts.push(("word/thing.bin".into(), b"nobody knows".to_vec()));
    zipped(&parts)
}

pub(crate) const BODY: &str = r#"<w:p w:rsidR="00AB12CD"><w:proofErr w:type="spellStart"/><w:r><w:t xml:space="preserve">Hello &amp; good </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>world</w:t></w:r><w:r><w:t xml:space="preserve"> of ours</w:t></w:r><w:r><w:footnoteReference w:id="2"/></w:r></w:p><w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Second</w:t></w:r></w:p><w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>Cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p><w:hyperlink r:id="link"><w:r><w:t>our site is there</w:t></w:r></w:hyperlink></w:p>"#;

pub(crate) fn session(file: &[u8], who: &str) -> Session {
    let mut s = Session::new(open_bytes("t.docx", file).unwrap());
    s.author = who.into();
    s
}

/// What the page's File > Save writes (commands.rs: `stamp_save`, then the bytes).
pub(crate) fn saved(s: &mut Session) -> Vec<u8> {
    s.stamp_save();
    save_bytes("t.docx", &s.doc).unwrap()
}

pub(crate) fn comment_on(s: &mut Session, text: &str, words: &str) -> u64 {
    s.run("select.text", &json!({ "text": text })).unwrap();
    s.run("review.newComment", &json!({ "text": words })).unwrap()["id"].as_u64().unwrap()
}

/// A colleague opens `file`, comments, replies and resolves, and saves.
fn commented(file: &[u8]) -> Vec<u8> {
    let mut s = session(file, "Bob");
    let id = comment_on(&mut s, "wor", "Nice");
    s.run("review.reply", &json!({ "id": id, "text": "Yes" })).unwrap();
    comment_on(&mut s, "Cell", "");
    saved(&mut s)
}

/// The Word file, and the same as Starbase wrote it.
fn starts() -> [(&'static str, Vec<u8>); 2] {
    let word = word_file(BODY);
    let ours = saved(&mut session(&word, "Ada"));
    [("a Word file", word), ("a Starbase file", ours)]
}

#[test]
fn comments_only_the_servers_own_merge() {
    assert!(only_comments_differ(SERVER_START, SERVER_MERGED));
    assert!(only_comments_differ(SERVER_MERGED, SERVER_START), "all comments deleted again");
    let found = comments_in(SERVER_MERGED).unwrap();
    let said: Vec<_> = found.iter().map(|c| (c.number, c.author.as_str(), c.words.concat(), c.parent)).collect();
    assert_eq!(said, [(0, "Mal", "Nice".to_string(), None), (1, "Mal", "Agreed".to_string(), Some(0))]);
    assert!(comments_in(SERVER_START).unwrap().is_empty());
    // The same document opened, commented on and saved by our program.
    assert!(only_comments_differ(SERVER_START, SERVER_SENT));
}

#[test]
fn comments_only_our_own_saves() {
    for (what, start) in starts() {
        let first = commented(&start);
        assert!(only_comments_differ(&start, &first), "{what}: comments added");
        assert!(only_comments_differ(&start, &start), "{what}: nothing changed");
        // On from there: another reply, one resolved, one deleted, one changed.
        let mut s = session(&first, "Ada");
        let ids: Vec<u32> = s.doc.comments.keys().copied().collect();
        s.run("review.reply", &json!({ "id": ids[0], "text": "Again" })).unwrap();
        s.run("review.editComment", &json!({ "id": ids[0], "text": "Nicer" })).unwrap();
        s.run("review.deleteComment", &json!({ "id": ids[2] })).unwrap();
        let second = saved(&mut s);
        assert!(only_comments_differ(&first, &second), "{what}: comments changed");
        // The same, and one letter typed.
        s.run("select.text", &json!({ "text": "Second" })).unwrap();
        s.run("text.insert", &json!({ "text": "Third" })).unwrap();
        assert!(!only_comments_differ(&first, &saved(&mut s)), "{what}: a word typed");
    }
}

/// Section 8 of the plan: our program writes a file it wrote the same way again.
#[test]
fn comments_only_writing_twice_gives_the_same() {
    for (what, start) in starts() {
        let once = save_bytes("t.docx", &open_bytes("t.docx", &start).unwrap()).unwrap();
        let twice = save_bytes("t.docx", &open_bytes("t.docx", &once).unwrap()).unwrap();
        for ((name, a), (other, b)) in unzipped(&once).iter().zip(&unzipped(&twice)) {
            assert_eq!(name, other, "{what}");
            assert!(a == b, "{what}, {name}:\n{}\n{}", String::from_utf8_lossy(a), String::from_utf8_lossy(b));
        }
        assert_eq!(unzipped(&once).len(), unzipped(&twice).len(), "{what}");
    }
}

/// One thing changed beside the comments, in every kind of part.
#[test]
fn comments_only_sees_everything_else() {
    const DOC: &str = "word/document.xml";
    let rows = [
        ("a letter", DOC, "Second", "Secons"),
        ("a space", DOC, ">Second<", " xml:space=\"preserve\">Second <"),
        ("bold gone", DOC, "<w:b/>", ""),
        ("an attribute nobody knows", DOC, "<w:body>", "<w:body w:new=\"1\">"),
        ("an element nobody knows", DOC, "</w:body>", "<w:new/></w:body>"),
        ("a list left", DOC, "<w:ilvl w:val=\"0\"/>", ""),
        ("the picture's size", DOC, "<wp:extent cx=\"900000\"", "<wp:extent cx=\"800000\""),
        ("the header", "word/header1.xml", "On top", "On to"),
        ("a footnote", "word/footnotes.xml", "Below", "Belo"),
        ("a style", "word/styles.xml", "<w:style ", "<w:style w:custom=\"1\" "),
        ("the numbering", "word/numbering.xml", "%1.", "%1)"),
        ("a setting", "word/settings.xml", "720", "710"),
        ("the title", "docProps/core.xml", "Plan", "Plans"),
        ("a part nobody knows", "word/thing.bin", "nobody", "somebody"),
        ("a content type", "[Content_Types].xml", "image/png", "image/gif"),
        ("a relationship", "word/_rels/document.xml.rels", "relationships/thing", "relationships/things"),
        ("a link's address", "word/_rels/document.xml.rels", "example.com/a", "example.com/b"),
        ("where the document is", "_rels/.rels", "core-properties", "core-propertie"),
    ];
    for (file, start) in starts() {
        // Both as our program rewrites it and as the server keeps it (every other part as it was).
        let rewritten = commented(&start);
        assert!(only_comments_differ(&start, &rewritten), "{file}: the unchanged file is only comments");
        for (what, part, from, to) in rows {
            assert!(!only_comments_differ(&start, &changed(&rewritten, part, from, to)), "{file}, rewritten: {what}");
            assert!(!only_comments_differ(&start, &changed(&start, part, from, to)), "{file}, as it was: {what}");
        }
        let with = |f: &dyn Fn(&mut Parts)| {
            let mut parts = unzipped(&rewritten);
            f(&mut parts);
            only_comments_differ(&start, &zipped(&parts))
        };
        assert!(with(&|_| ()), "{file}: zipped again");
        assert!(with(&|p| p.reverse()), "{file}: the parts in another order");
        assert!(!with(&|p| p.push(("word/new.xml".into(), b"<x/>".to_vec()))), "{file}: a part more");
        assert!(!with(&|p| p.retain(|(n, _)| n != "word/thing.bin")), "{file}: a part less");
        assert!(!with(&|p| p.push(("word/Thing.bin".into(), b"x".to_vec()))), "{file}: a name twice");
        let picture = |p: &mut Parts| p.iter_mut().filter(|(n, _)| n.ends_with(".png")).for_each(|(_, b)| b.push(0));
        assert!(!with(&picture), "{file}: the picture");
    }
}

/// Two pictures change places in the relationships: the list is the same, the document isn't.
#[test]
fn comments_only_sees_ids_that_mean_something_else() {
    let start = saved(&mut session(&word_file(BODY), "Ada"));
    let newer = commented(&start);
    let rels = "word/_rels/document.xml.rels";
    let swapped = |file: &[u8]| {
        let text = unzipped(file).into_iter().find(|(n, _)| n == rels).map(|(_, b)| String::from_utf8(b).unwrap()).unwrap();
        let id = |kind: &str| {
            let one = text.split("<Relationship ").find(|r| r.contains(&format!("/{kind}\""))).unwrap();
            one.split("Id=\"").nth(1).unwrap().split('"').next().unwrap().to_string()
        };
        let (a, b) = (format!("\"{}\"", id("image")), format!("\"{}\"", id("styles")));
        let new = text.replace(&a, "\"?\"").replace(&b, &a).replace("\"?\"", &b);
        changed(file, rels, &text, &new)
    };
    assert!(only_comments_differ(&start, &newer));
    assert!(!only_comments_differ(&start, &swapped(&newer)));
}

/// Our save fills in a missing creation date; one that was there must stay.
#[test]
fn comments_only_and_the_creation_date() {
    let core = "docProps/core.xml";
    let dated = |f: &[u8], date: &str| {
        changed(
            f,
            core,
            "</cp:coreProperties>",
            &format!(
                "<dcterms:created xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:type=\"dcterms:W3CDTF\">{date}</dcterms:created></cp:coreProperties>"
            ),
        )
    };
    let bare = word_file(BODY);
    assert!(only_comments_differ(&bare, &commented(&bare)), "filled in by the save");
    let start = dated(&bare, "2026-01-02T03:04:05Z");
    let newer = commented(&start);
    assert!(only_comments_differ(&start, &newer), "kept by the save");
    assert!(!only_comments_differ(&start, &changed(&newer, core, "2026-01-02", "2026-01-03")), "another date");
    assert!(!only_comments_differ(&start, &dated(&bare, "2026-01-03T03:04:05Z")), "another date, nothing else");
}

#[test]
fn comments_only_never_judges_what_it_cant_read() {
    let start = saved(&mut session(&word_file(BODY), "Ada"));
    let newer = commented(&start);
    assert!(only_comments_differ(&start, &newer));
    // A damaged entry, in either file, also one that is left out of the comparison.
    for name in ["word/styles.xml", "word/comments.xml", "word/commentsIds.xml", "word/thing.bin"] {
        let mut parts = unzipped(&newer);
        let at = parts.iter().position(|(n, _)| n == name).unwrap();
        parts[at].1 = b"a part stored as it is, so one byte can be changed".to_vec();
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (n, b) in &parts {
            z.start_file(n.as_str(), zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).unwrap();
            z.write_all(b).unwrap();
        }
        let mut broken = z.finish().unwrap().into_inner();
        let hit = broken.windows(6).position(|w| w == b"stored").unwrap();
        broken[hit] = b'S';
        assert!(!only_comments_differ(&start, &broken), "{name} damaged in the newer file");
        assert!(!only_comments_differ(&broken, &newer), "{name} damaged in the start file");
        assert!(!only_comments_differ(&broken, &broken), "{name} damaged in both");
    }
    for bad in [&b""[..], b"PK", b"not a file", &newer[..newer.len() / 2], b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1"] {
        assert!(!only_comments_differ(bad, bad) && comments_in(bad).is_err());
    }
    let locked =
        wordcraft_engine::io::save_bytes_with("t.docx", &open_bytes("t.docx", &start).unwrap(), Some("secret"), &Default::default()).unwrap();
    assert!(!only_comments_differ(&locked, &locked), "a password");
    // Names or dates hidden, and a comment that has none.
    for hides in ["removePersonalInformation", "removeDateAndTime"] {
        let hide = |f: &[u8]| changed(f, "word/settings.xml", "</w:settings>", &format!("<w:{hides}/></w:settings>"));
        assert!(!only_comments_differ(&hide(&start), &hide(&newer)), "{hides}");
    }
    let c = "word/comments.xml";
    assert!(!only_comments_differ(&start, &changed(&newer, c, "w:author=\"Bob\"", "w:author=\"\"")), "no name");
    assert!(!only_comments_differ(&start, &changed(&newer, c, "w:date=\"", "w:day=\"")), "no date");
    assert!(comments_in(&changed(&newer, c, "w:id=\"1\"", "w:id=\"0\"")).is_err(), "two with one number");
    let extended = "word/commentsExtended.xml";
    assert!(comments_in(&changed(&newer, extended, "paraIdParent=\"1", "paraIdParent=\"2")).is_err(), "a reply to nothing");
    // One name written in two ways: programs may each read another one.
    let twice = |f: &[u8]| {
        let mut parts = unzipped(f);
        parts.push(("word/Thing.bin".into(), b"x".to_vec()));
        zipped(&parts)
    };
    assert!(!only_comments_differ(&twice(&start), &twice(&newer)), "a name twice in both");
    // The very same name twice: patched in afterwards, no program writes it.
    let doubled = |f: &[u8]| {
        let mut parts = unzipped(f);
        parts.push(("word/thing.biX".into(), b"nobody knows".to_vec()));
        let mut b = zipped(&parts);
        while let Some(at) = b.windows(9).position(|w| w == b"thing.biX") {
            b[at + 8] = b'n';
        }
        b
    };
    assert!(!only_comments_differ(&doubled(&start), &doubled(&newer)), "the same name twice in both");
    // Another part called a comment one, by its relationship only.
    let people = |f: &[u8]| changed(f, "word/_rels/document.xml.rels", "http://example.com/relationships/thing", super::COMMENT_PARTS[4].0);
    let other = changed(&people(&start), "word/thing.bin", "nobody", "somebody");
    assert!(!only_comments_differ(&people(&start), &other), "an unknown part called people");
    let rels = "word/_rels/document.xml.rels";
    let styles = changed(&changed(&start, rels, &format!("{RELS}/styles"), &format!("{RELS}/comments")), "word/styles.xml", "Normal", "Other");
    assert!(!only_comments_differ(&start, &styles), "the styles called comments");
}

/// The server cuts a run in two around its marks, and writes a text's characters its own way.
#[test]
fn comments_only_joins_only_what_was_cut() {
    let p = |runs: &str| word_file(&format!("<w:p>{runs}</w:p>"));
    let start = p(r#"<w:r w:rsidR="1"><w:rPr><w:i/></w:rPr><w:t> one &#8220;two&quot; three </w:t><w:tab/></w:r>"#);
    let cut = |mark: &str, second: &str| {
        p(&format!(
            r#"<w:r w:rsidR="1"><w:rPr><w:i/></w:rPr><w:t xml:space="preserve">one </w:t></w:r><w:commentRangeStart w:id="7"/>{second}<w:commentRangeEnd w:id="7"/>{mark}<w:r w:rsidR="1"><w:rPr><w:i/></w:rPr><w:t xml:space="preserve"> three</w:t><w:tab/></w:r>"#
        ))
    };
    let two = "<w:r w:rsidR=\"1\"><w:rPr><w:i/></w:rPr><w:t xml:space=\"preserve\">\u{201C}two\"</w:t></w:r>";
    let mark = r#"<w:r><w:rPr><w:rStyle w:val="CommentReference"/></w:rPr><w:commentReference w:id="7"/></w:r>"#;
    assert!(only_comments_differ(&start, &cut(mark, two)));
    // A run with a mark AND a letter keeps the letter.
    assert!(!only_comments_differ(&start, &cut(&mark.replace("</w:r>", "<w:t>x</w:t></w:r>"), two)), "a letter beside the mark");
    assert!(!only_comments_differ(&start, &cut("<w:r><w:br/></w:r>", two)), "a line break, no mark");
    assert!(!only_comments_differ(&start, &cut(mark, &two.replace("<w:i/>", "<w:b/>"))), "other formatting");
    assert!(!only_comments_differ(&start, &cut(mark, &two.replace("rsidR=\"1\"", "rsidR=\"2\""))), "another run attribute");
    assert!(!only_comments_differ(&start, &cut(mark, &two.replace("two", "two "))), "a space");
    assert!(!only_comments_differ(&p("<w:r><w:t>\u{A0}one</w:t></w:r>"), &p("<w:r><w:t>one</w:t></w:r>")), "a no-break space");
    // Further on the same letters may stand for something else.
    let renamed = |inner: &str| p(&format!("<w:r><w:t>one</w:t></w:r><x xmlns:w=\"urn:other\">{inner}</x>"));
    assert!(!only_comments_differ(&renamed(""), &renamed("<w:commentRangeStart w:id=\"1\"/>")), "not a mark");
}

#[test]
fn comments_only_reads_every_field() {
    let mut s = session(&word_file(BODY), "Bob \u{201C}B\u{201D} & Co");
    let id = u32::try_from(comment_on(&mut s, "wor", "One\ttab")).unwrap();
    s.run("review.reply", &json!({ "id": id, "text": "Yes & no" })).unwrap();
    s.doc.comments.get_mut(&id).unwrap().resolved = true;
    let dates: Vec<String> = s.doc.comments.values().map(|c| c.date.clone()).collect();
    let one = |number: u32, words: &str, resolved, parent| Comment {
        number,
        date: dates[usize::from(parent != None)].clone(),
        author: "Bob \u{201C}B\u{201D} & Co".into(),
        words: vec![words.into()],
        resolved,
        parent,
        whole: 0,
    };
    let found: Vec<Comment> = comments_in(&saved(&mut s)).unwrap().into_iter().map(|c| Comment { whole: 0, ..c }).collect();
    assert_eq!(found, [one(id, "One\ttab", true, None), one(id + 1, "Yes & no", false, Some(id))]);
}

/// `words` says nothing of bold or a picture in a comment; `whole` does.
#[test]
fn comments_only_notices_formatting_inside_a_comment() {
    let mut s = session(&word_file(BODY), "Bob");
    comment_on(&mut s, "Cell", "Nice");
    let one = saved(&mut s);
    let c = "word/comments.xml";
    let of = |f: &[u8]| comments_in(f).unwrap().into_iter().find(|c| c.words == ["Nice"]).unwrap();
    let bold = of(&changed(&one, c, "<w:r>", "<w:r><w:rPr><w:b/></w:rPr>"));
    assert_eq!((of(&one).words, of(&one).number), (bold.words.clone(), bold.number));
    assert_ne!(of(&one).whole, bold.whole, "bold");
    assert_ne!(of(&one).whole, of(&changed(&one, c, "</w:r>", "<w:sym w:char=\"F04A\"/></w:r>")).whole, "a symbol");
    // A comment before it that goes moves the paragraph ids; that is no change.
    let mut s = session(&word_file(BODY), "Bob");
    let first = comment_on(&mut s, "wor", "Before it");
    comment_on(&mut s, "Cell", "Nice");
    let with = saved(&mut s);
    s.run("review.deleteComment", &json!({ "id": first })).unwrap();
    let without = saved(&mut s);
    let ids = |f: &[u8]| String::from_utf8(unzipped(f).into_iter().find(|(n, _)| n == c).unwrap().1).unwrap().matches("10000002").count();
    assert_eq!((ids(&with), ids(&without)), (1, 0), "the id did move");
    assert_eq!(of(&with).whole, of(&without).whole, "only its paragraph id");
    // A picture or link by its address, not by its number in this file.
    let pointing = |id: &str, target: &str| {
        let f = changed(&one, c, "<w:r>", &format!("<w:hyperlink r:id=\"{id}\"/><w:r>"));
        let mut parts = unzipped(&f);
        let rel = format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="{id}" Type="{RELS}/hyperlink" Target="{target}" TargetMode="External"/></Relationships>"#
        );
        parts.push(("word/_rels/comments.xml.rels".into(), rel.into_bytes()));
        of(&zipped(&parts)).whole
    };
    assert_eq!(pointing("rId1", "http://a"), pointing("rId2", "http://a"), "another number");
    assert_ne!(pointing("rId1", "http://a"), pointing("rId1", "http://b"), "another address");
}

/// A comment on a part of a link or of a suggested text: our program cuts these in two around it.
#[test]
fn comments_only_inside_links_and_suggestions() {
    let link = word_file(BODY);
    let mut s = session(&link, "Bob");
    comment_on(&mut s, "site", "Which?");
    assert!(only_comments_differ(&link, &saved(&mut s)), "part of a link");
    let change = |id: u32, tag: &str, who: &str, inner: &str| {
        format!(r#"<w:{tag} w:id="{id}" w:author="{who}" w:date="2026-11-25T10:00:00Z">{inner}</w:{tag}>"#)
    };
    let run = |t: &str| format!(r#"<w:r><w:t xml:space="preserve">{t}</w:t></w:r>"#);
    let gone = r#"<w:r><w:delText xml:space="preserve">old words</w:delText></w:r>"#;
    let bold = format!("<w:r><w:rPr><w:b/>{}</w:rPr><w:t>made bold later</w:t></w:r>", change(9, "rPrChange", "Ann", "<w:rPr/>"));
    let file = |who: &str| {
        word_file(&format!(
            "{}<w:p>{}{}</w:p><w:p>{bold}</w:p>",
            BODY,
            change(3, "ins", who, &run("some new words here")),
            change(4, "del", "Ann", gone)
        ))
    };
    for start in [file("Ann"), saved(&mut session(&file("Ann"), "Ada"))] {
        for part in ["new", "bold"] {
            let mut s = session(&start, "Bob");
            comment_on(&mut s, part, "Sure?");
            let newer = saved(&mut s);
            assert!(only_comments_differ(&start, &newer), "part of a suggestion: {part}");
            assert!(!only_comments_differ(&file("Eve"), &newer), "somebody else's suggestion");
            let day = changed(&start, "word/document.xml", "2026-11-25T10:00:00Z", "2026-11-26T10:00:00Z");
            assert!(!only_comments_differ(&day, &newer), "a suggestion of another day");
            assert!(!only_comments_differ(&start, &changed(&newer, "word/document.xml", "old words", "old word")), "its text");
        }
    }
}

/// How long it takes: 100 pages, 40 pictures. Run by hand; the bar is judged in the browser.
#[test]
#[ignore = "a measurement"]
fn comments_only_time_for_100_pages() {
    let para = |i: usize| {
        format!(
            "<w:p><w:r><w:t xml:space=\"preserve\">Paragraph {i} says </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>something</w:t></w:r><w:r><w:t xml:space=\"preserve\"> about the plan for next year, in a line or two of text that fills the page.</w:t></w:r></w:p>"
        )
    };
    let body = BODY.to_string() + &(0..2_500).map(para).collect::<String>();
    let mut parts = unzipped(&word_file(&body));
    let mut x = 1_u32;
    let noise: Vec<u8> = std::iter::repeat_with(|| {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x.to_le_bytes()[0]
    })
    .take(200_000)
    .collect();
    for i in 0..40_u8 {
        let mut b = noise.clone();
        b[0] = i;
        parts.push((format!("word/media/photo{i}.png"), b));
        let (n, k) = (format!("photo{i}"), format!("{RELS}/image"));
        let rels = parts.iter_mut().find(|(n, _)| n == "word/_rels/document.xml.rels").unwrap();
        rels.1 = String::from_utf8(rels.1.clone())
            .unwrap()
            .replace("</Relationships>", &format!("<Relationship Id=\"{n}\" Type=\"{k}\" Target=\"media/{n}.png\"/></Relationships>"))
            .into_bytes();
        let doc = parts.iter_mut().find(|(n, _)| n == "word/document.xml").unwrap();
        let text = String::from_utf8(doc.1.clone()).unwrap();
        let from = text.find("<w:p><w:r><w:drawing>").unwrap();
        let end = from + text[from..].find("</w:p>").unwrap() + 6;
        doc.1 = format!("{}{}{}", &text[..end], text[from..end].replace("rId6", &n), &text[end..]).into_bytes();
    }
    let word = zipped(&parts);
    let ours = saved(&mut session(&word, "Ada"));
    let timed = |what: &str, start: &[u8], newer: &[u8]| {
        let mut ms: Vec<u128> = (0..9)
            .map(|_| {
                let t = std::time::Instant::now();
                assert!(only_comments_differ(start, newer));
                t.elapsed().as_millis()
            })
            .collect();
        ms.sort_unstable();
        println!("TIME {what}: median {} ms, {} to {} ms, {} KB", ms[4], ms[0], ms[8], newer.len() / 1024);
    };
    timed("a Starbase file", &ours, &commented(&ours));
    timed("a Word file a colleague saved", &word, &commented(&word));
}

/// The trial of card 495, first part: every .docx in `$COMMENT_TRIAL/docs` opened as the page opens it
/// and saved again, unchanged and with one comment (on a word near the beginning, in the middle, at the
/// end, from a paragraph's very start, on a picture and on an empty paragraph), into `$COMMENT_TRIAL/out/<name>/`,
/// with what was selected in `places.txt`. The server merges them (`the_trial` in its docx_comments_tests.rs),
/// and [`the_trial_reads_the_results`]. Public test documents only, never in this repository.
#[test]
#[ignore = "by hand: needs a folder of documents"]
fn the_trial_writes_its_files() {
    let root = std::path::PathBuf::from(std::env::var("COMMENT_TRIAL").unwrap());
    let mut files: Vec<_> = std::fs::read_dir(root.join("docs")).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    let (mut written, mut unopened, mut crashed) = (0, 0, 0);
    for file in files {
        let name = file.file_stem().unwrap().to_string_lossy().into_owned();
        let bytes = std::fs::read(&file).unwrap();
        match std::panic::catch_unwind(|| trial_files(&bytes)) {
            Ok(Ok(list)) => {
                let out = root.join("out").join(&name);
                std::fs::create_dir_all(&out).unwrap();
                std::fs::write(out.join("server.docx"), &bytes).unwrap();
                let mut places = String::new();
                for (what, sent, place) in list {
                    std::fs::write(out.join(format!("{what}.docx")), sent).unwrap();
                    places += &place.map_or(String::new(), |p| format!("{what}\t{}\n", json!(p)));
                }
                std::fs::write(out.join("places.txt"), places).unwrap();
                written += 1;
            }
            Ok(Err(e)) => {
                unopened += 1;
                println!("NOT OPENED {name}: {e}");
            }
            Err(_) => {
                crashed += 1;
                println!("CRASHED {name}");
            }
        }
    }
    println!("TRIAL written {written}, not opened {unopened}, crashed {crashed}");
    assert!(written > 0);
}

/// What a comment is on: the characters, how often they stand in the text before it (an empty paragraph:
/// how many paragraphs do), and where they begin.
type On = (String, usize, usize);

/// The body up to `off` in paragraph `path`, as a person sees it: objects count, marks that show nothing don't.
fn upto(doc: &Document, path: &Path, off: usize) -> String {
    let mut out = String::new();
    for p in doc.para_paths(StoryRef::Body) {
        let para = doc.para(StoryRef::Body, &p).unwrap();
        for (i, c) in para.text.char_indices().take_while(|(i, _)| p != *path || *i < off) {
            if c != OBJ || !para.object_at(i).is_some_and(InlineObject::is_marker) {
                out.push(c);
            }
        }
        if p == *path {
            break;
        }
        out.push('\u{2029}');
    }
    out
}

fn on(doc: &Document, a: &Pos, b: &Pos) -> On {
    let (before, all) = (upto(doc, &a.path, a.off), upto(doc, &b.path, b.off));
    let words = all.strip_prefix(&before).expect("the end is after the start").to_string();
    let count = before.matches(if words.is_empty() { "\u{2029}" } else { &words }).count();
    (words, count, before.chars().count())
}

fn opened(bytes: &[u8]) -> Result<Session, String> {
    let mut s = Session::new(Default::default());
    s.author = "Reader".into();
    let data = wordcraft_engine::cmd::insert::base64_encode(bytes);
    s.run("file.open", &json!({ "path": "t.docx", "data": data })).map_err(|e| e.to_string())?;
    Ok(s)
}

fn trial_files(bytes: &[u8]) -> Result<Vec<(&'static str, Vec<u8>, Option<On>)>, String> {
    let save = |s: &mut Session| -> Result<Vec<u8>, String> {
        s.stamp_save();
        save_bytes("t.docx", &s.doc).map_err(|e| e.to_string())
    };
    let mut s = opened(bytes)?;
    // Every body paragraph with a word in it, and its words; the pictures; the empty paragraphs.
    let (mut paras, mut pictures, mut empty) = (Vec::new(), Vec::new(), Vec::new());
    for path in s.doc.para_paths(StoryRef::Body) {
        let para = s.doc.para(StoryRef::Body, &path).unwrap();
        let mut words: Vec<(usize, usize)> = Vec::new();
        for (i, c) in para.text.char_indices().filter(|(_, c)| c.is_alphanumeric()) {
            match words.last_mut().filter(|w| w.1 == i) {
                Some(w) => w.1 = i + c.len_utf8(),
                None => words.push((i, i + c.len_utf8())),
            }
        }
        let seen = |o: &InlineObject| {
            matches!(o, InlineObject::Image { .. } | InlineObject::Graphic { .. } | InlineObject::Shape { .. } | InlineObject::Group { .. })
        };
        let objects = para.text.char_indices().filter(|(i, c)| *c == OBJ && para.object_at(*i).is_some_and(seen));
        pictures.extend(objects.map(|(i, _)| (path.clone(), i, i + OBJ.len_utf8())));
        if para.text.is_empty() {
            empty.push((path.clone(), 0, 0));
        }
        if !words.is_empty() {
            paras.push((path, words));
        }
    }
    let mut chosen = Vec::new();
    if let Some(last) = paras.len().checked_sub(1) {
        for (what, para) in [("first", 0), ("middle", last / 2), ("last", last), ("start", last / 3)] {
            let (path, words) = &paras[para];
            let (a, b) = match what {
                "first" => words[0],
                "middle" => words[words.len() / 2],
                "last" => words[words.len() - 1],
                _ => (0, words[0].1),
            };
            chosen.push((what, (path.clone(), a, b)));
        }
    }
    chosen.extend(pictures.get(pictures.len() / 2).map(|p| ("picture", p.clone())));
    chosen.extend(empty.get(empty.len() / 2).map(|p| ("empty", p.clone())));
    let mut out = vec![("unchanged", save(&mut s)?, None)];
    for (what, (path, a, b)) in chosen {
        let mut s = opened(bytes)?;
        s.sel.anchor = Pos::new(StoryRef::Body, path.clone(), a);
        s.sel.focus = Pos::new(StoryRef::Body, path, b);
        let place = on(&s.doc, &s.sel.anchor, &s.sel.focus);
        s.run("review.newComment", &json!({ "text": "Trial" })).map_err(|e| e.to_string())?;
        out.push((what, save(&mut s)?, Some(place)));
    }
    Ok(out)
}

/// The body of `file` as Docs reads it, and what the comment by `who` is on there.
fn read_back(file: &std::path::Path, who: &str) -> Option<(String, Option<On>)> {
    let s = opened(&std::fs::read(file).ok()?).unwrap();
    let id = s.doc.comments.iter().find(|(_, c)| c.author.starts_with(who)).map(|(id, _)| *id);
    let mut ends = [None, None];
    let paths = s.doc.para_paths(StoryRef::Body);
    for path in &paths {
        let para = s.doc.para(StoryRef::Body, path).unwrap();
        for (i, _) in para.text.char_indices().filter(|(_, c)| *c == OBJ) {
            let end = match para.object_at(i) {
                Some(InlineObject::CommentStart { id: of }) if Some(*of) == id => 0,
                Some(InlineObject::CommentEnd { id: of }) if Some(*of) == id => 1,
                _ => continue,
            };
            ends[end] = Some(Pos::new(StoryRef::Body, path.clone(), i));
        }
    }
    let [a, b] = ends;
    let place = a.zip(b).map(|(a, b)| on(&s.doc, &a, &b));
    Some((upto(&s.doc, paths.last()?, usize::MAX), place))
}

/// The trial, third part: every `<what>.merged.docx` the server made is opened again as the page opens it, and
/// what the comment is on there is compared with what was selected in the server's own file; the text too.
#[test]
#[ignore = "by hand: needs the folder the other two wrote"]
fn the_trial_reads_the_results() {
    let mut dirs: Vec<_> = std::fs::read_dir(std::env::var("COMMENT_TRIAL").unwrap() + "/out").unwrap().map(|e| e.unwrap().path()).collect();
    dirs.sort();
    let mut count: std::collections::BTreeMap<String, usize> = Default::default();
    for dir in dirs {
        let server = read_back(&dir.join("server.docx"), "\0").map_or(String::new(), |(text, _)| text);
        for line in std::fs::read_to_string(dir.join("places.txt")).unwrap().lines() {
            let (what, place) = line.split_once('\t').unwrap();
            let want: On = serde_json::from_str(place).unwrap();
            let kind = if matches!(what, "picture" | "empty") { what } else { "word" };
            let got = read_back(&dir.join(format!("{what}.merged.docx")), "Mal");
            let words = |on: &On| on.0.replace(OBJ, "");
            let near = |got: &On| got.2.abs_diff(want.2) <= got.0.chars().count().abs_diff(want.0.chars().count());
            let said = match &got {
                None => "no result (refused)",
                Some((_, None)) => "without a place",
                Some((_, Some(got))) if *got == want => "on what was selected",
                Some((_, Some(got))) if kind == "word" && words(got) == words(&want) && near(got) => {
                    "on its words, a field or note mark beside them more or fewer"
                }
                Some((_, got)) if read_back(&dir.join(format!("{what}.docx")), "Reader").is_some_and(|(_, sent)| sent == *got) => {
                    "not on it, but where Docs itself reads it in the file it sent"
                }
                _ => "ON SOMETHING ELSE",
            };
            *count.entry(format!("{kind}: {said}")).or_default() += 1;
            let name = format!("{}/{what}", dir.file_name().unwrap().to_string_lossy());
            if let Some((text, _)) = got.as_ref().filter(|(text, _)| *text != server) {
                *count.entry("the text reads otherwise in Docs".to_string()).or_default() += 1;
                let at = text.chars().zip(server.chars()).take_while(|(a, b)| a == b).count();
                let part = |t: &str| t.chars().skip(at.saturating_sub(8)).take(20).collect::<String>();
                println!("TEXT\t{name}\t{:?} {:?}", part(&server), part(text));
            }
            if !matches!(&got, Some((_, Some(got))) if *got == want) {
                println!("{kind}: {said}\t{name}\t{want:?} {:?}", got.and_then(|(_, on)| on));
            }
        }
    }
    count.iter().for_each(|(what, n)| println!("TRIAL {n:6} {what}"));
    assert!(!count.is_empty());
}

/// A reader's comment with a no-break and a soft hyphen, as our program writes it: made into the
/// server's testdata/wordcraft-hyphens.docx (over its wordcraft-s.docx).
#[test]
#[ignore = "by hand: writes a file"]
fn the_hyphens_file_for_the_server() {
    let mut s = session(SERVER_START, "Reader");
    comment_on(&mut s, "world", "co\u{2011}opted, hy\u{ad}phen");
    std::fs::write(std::env::var("COMMENT_TRIAL").unwrap() + "/wordcraft-hyphens.docx", saved(&mut s)).unwrap();
}
