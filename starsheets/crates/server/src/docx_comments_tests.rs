//! docx_comments.rs: a commenter's save keeps only their comment changes. Every attack the
//! security review of PR #44 listed is tried here and must not reach the document.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::collections::BTreeMap;
use std::io::{Read, Write};

use super::*;

pub(crate) const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#;
const CT: &str = r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
const ROOT_RELS: &str = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
const DOC_RELS: &str = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;

fn me() -> Me {
    me_owning(&[])
}

fn me_owning(own: &[u32]) -> Me {
    Me {
        name: "Mal".into(),
        initials: "M".into(),
        date: "2026-11-25T10:00:00Z".into(),
        own: own.iter().map(|id| (*id, "2026-11-25T10:00:00Z".to_string())).collect(),
        alias: BTreeMap::new(),
    }
}

pub(crate) fn zip_of(parts: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in parts {
        z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(bytes).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn document(body: &str) -> Vec<u8> {
    format!(r#"<?xml version="1.0"?><w:document {NS}><w:body>{body}</w:body></w:document>"#).into_bytes()
}

/// The server's file: `body`, plus standard parts and `extra`.
fn server(body: &str, extra: &[(&str, &str)]) -> Vec<u8> {
    let mut parts: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", CT.into()),
        ("_rels/.rels", ROOT_RELS.into()),
        ("word/_rels/document.xml.rels", DOC_RELS.into()),
        ("word/document.xml", document(body)),
        ("word/styles.xml", format!("<w:styles {NS}/>").into_bytes()),
        ("word/settings.xml", format!("<w:settings {NS}/>").into_bytes()),
        ("docProps/core.xml", b"<cp:coreProperties xmlns:cp=\"x\"><title>Plan</title></cp:coreProperties>".to_vec()),
    ];
    for (n, t) in extra {
        parts.retain(|(p, _)| p != n);
        parts.push((n, t.as_bytes().to_vec()));
    }
    zip_of(&parts)
}

/// What Starbase Docs sends: `body`, `comments` (inside w:comments) and commentsExtended
/// entries, plus `extra` parts.
fn sent(body: &str, comments: &str, ext: &str, extra: &[(&str, &str)]) -> Vec<u8> {
    let mut parts: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", CT.into()),
        ("_rels/.rels", ROOT_RELS.into()),
        ("word/_rels/document.xml.rels", DOC_RELS.into()),
        ("word/document.xml", document(body)),
        ("word/comments.xml", format!("<w:comments {NS}>{comments}</w:comments>").into_bytes()),
        (
            "word/commentsExtended.xml",
            format!(r#"<w15:commentsEx xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml">{ext}</w15:commentsEx>"#).into_bytes(),
        ),
    ];
    for (n, t) in extra {
        parts.retain(|(p, _)| p != n);
        parts.push((n, t.as_bytes().to_vec()));
    }
    zip_of(&parts)
}

fn comment(id: u32, author: &str, text: &str, pid: &str) -> String {
    format!(r#"<w:comment w:id="{id}" w:author="{author}"><w:p w14:paraId="{pid}"><w:r><w:t>{text}</w:t></w:r></w:p></w:comment>"#)
}

pub(crate) fn parts(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = BTreeMap::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let mut b = Vec::new();
        f.read_to_end(&mut b).unwrap();
        out.insert(f.name().to_string(), b);
    }
    out
}

pub(crate) fn part(bytes: &[u8], name: &str) -> String {
    String::from_utf8(parts(bytes).remove(name).unwrap_or_default()).unwrap()
}

fn texts(xml: &str) -> Vec<String> {
    let d = parse(xml).unwrap();
    walk(&d).unwrap().0.iter().map(|p| p.text.clone()).collect()
}

/// The merge result, checked: only the comment parts (and their relationship and content type
/// when new) differ from the server's file, and the text reads the same.
fn merged(s: &[u8], u: &[u8]) -> Vec<u8> {
    merged_as(s, u, &me())
}

fn merged_as(s: &[u8], u: &[u8], me: &Me) -> Vec<u8> {
    let out = merge(s, u, me).unwrap().expect("a change").bytes;
    let (before, after) = (parts(s), parts(&out));
    let may_change = ["word/document.xml", "word/comments.xml", "word/commentsExtended.xml", "word/_rels/document.xml.rels", "[Content_Types].xml"];
    for (name, bytes) in &after {
        match before.get(name) {
            Some(b) if !may_change.contains(&name.as_str()) => assert_eq!(b, bytes, "{name} changed"),
            None => assert!(may_change.contains(&name.as_str()), "{name} added"),
            _ => {}
        }
    }
    assert_eq!(before.keys().filter(|n| !after.contains_key(*n)).count(), 0, "nothing removed");
    let (sd, od) = (part(s, "word/document.xml"), part(&out, "word/document.xml"));
    assert_eq!(texts(&sd), texts(&od), "the text reads the same");
    out
}

const PLAIN: &str = r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Hello world</w:t></w:r></w:p><w:p><w:r><w:t>Second</w:t></w:r></w:p>"#;
/// "world" commented (id 5), as Starbase Docs writes it.
const MARKED: &str = r#"<w:p><w:r><w:t xml:space="preserve">Hello </w:t></w:r><w:commentRangeStart w:id="5"/><w:r><w:t>world</w:t></w:r><w:commentRangeEnd w:id="5"/><w:r><w:commentReference w:id="5"/></w:r></w:p><w:p><w:r><w:t>Second</w:t></w:r></w:p>"#;

#[test]
fn a_new_comment_lands_on_the_servers_text_with_the_servers_author() {
    let s = server(PLAIN, &[]);
    let u = sent(MARKED, &comment(5, "Ann (forged)", "Nice", "10000001"), r#"<w15:commentEx w15:paraId="10000001" w15:done="0"/>"#, &[]);
    let out = merged(&s, &u);
    assert_eq!(merge(&s, &u, &me()).unwrap().unwrap().ids, [(5, 0)].into_iter().collect(), "sent as 5, the server's first id is 0");
    let d = part(&out, "word/document.xml");
    // The run is split where the comment starts, both halves keep their bold.
    assert!(d.contains(r#"<w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">Hello </w:t></w:r><w:commentRangeStart w:id="0"/><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">world</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r>"#), "{d}");
    let c = part(&out, "word/comments.xml");
    assert!(c.contains(r#"w:author="Mal""#) && c.contains(r#"w:initials="M""#) && c.contains(">Nice<") && !c.contains("forged"), "{c}");
    assert!(part(&out, "word/_rels/document.xml.rels").contains("relationships/comments\" Target=\"comments.xml\""));
    assert!(part(&out, "[Content_Types].xml").contains("/word/comments.xml"));
    assert!(part(&out, "word/commentsExtended.xml").contains("w15:done=\"0\""));
    // Opened again (the server's ids) and saved unchanged: nothing written.
    let again = sent(
        &MARKED.replace("w:id=\"5\"", "w:id=\"0\""),
        &comment(0, "Mal", "Nice", "10000001"),
        r#"<w15:commentEx w15:paraId="10000001" w15:done="0"/>"#,
        &[],
    );
    assert_eq!(merge(&out, &again, &me()).unwrap(), None, "the same comment again is not new");
}

/// A commenter's comment on the words just before a field: its end goes to the next letter, so into the field.
/// Docs reads the very file this gives (stardocs/app/src/field_comments_tests.rs) and must not let the comment grow.
#[test]
fn a_comment_that_ends_before_a_field_as_docs_reads_it() {
    let mark = |kind: &str| format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#);
    let code = r#"<w:r><w:instrText xml:space="preserve"> REF a </w:instrText></w:r>"#;
    let run = |text: &str| format!(r#"<w:r><w:t xml:space="preserve">{text}</w:t></w:r>"#);
    let field = format!("{}{code}{}{}{}{}", mark("begin"), mark("separate"), run("Smith 2020"), mark("end"), run(" there"));
    let s = server(&format!("<w:p>{}{field}</w:p>", run("see ")), &[]);
    let (start, end) = (r#"<w:commentRangeStart w:id="5"/>"#, r#"<w:commentRangeEnd w:id="5"/><w:r><w:commentReference w:id="5"/></w:r>"#);
    let u = sent(&format!("<w:p>{start}{}{end}{field}</w:p>", run("see ")), &comment(5, "x", "Nice", "10000001"), "", &[]);
    assert_eq!(part(&merged(&s, &u), "word/document.xml"), include_str!("testdata/comment-before-a-field.xml").trim_end());
}

#[test]
fn comment_marks_at_a_paragraphs_end_and_in_an_empty_paragraph() {
    let s = server(r#"<w:p><w:r><w:t>One</w:t></w:r></w:p><w:p/><w:p><w:r><w:t>Two</w:t></w:r></w:p>"#, &[]);
    let u = sent(
        r#"<w:p><w:r><w:t>One</w:t></w:r><w:commentRangeStart w:id="1"/></w:p><w:p><w:commentRangeEnd w:id="1"/></w:p><w:p><w:r><w:t>Two</w:t></w:r></w:p>"#,
        &comment(1, "x", "Gap", "10000001"),
        "",
        &[],
    );
    let out = merged(&s, &u);
    let d = part(&out, "word/document.xml");
    assert!(d.contains(r#"<w:t>One</w:t></w:r><w:commentRangeStart w:id="0"/></w:p><w:p><w:commentRangeEnd w:id="0"/>"#), "{d}");
}

/// Each attack goes with a real new comment, so the save is otherwise accepted.
fn attack(body: &str, extra: &[(&str, &str)]) -> Vec<u8> {
    let s = server(PLAIN, &[]);
    let u = sent(body, &comment(5, "Mal", "Nice", "10000001"), "", extra);
    merged(&s, &u)
}

fn nowhere(out: &[u8], needle: &str) {
    for (name, bytes) in parts(out) {
        assert!(!String::from_utf8_lossy(&bytes).contains(needle), "{needle:?} reached {name}");
    }
}

#[test]
fn text_formatting_and_alternate_content_in_the_sent_body_are_ignored() {
    // Word shows mc:Fallback where it can't read the Choice; the server's body is kept as it is.
    let ac = MARKED.replace(
        "<w:t>Second</w:t>",
        "<w:t>Second</w:t></w:r><mc:AlternateContent><mc:Choice Requires=\"w14\"><w:r><w:t>EVILC</w:t></w:r></mc:Choice><mc:Fallback><w:r><w:t>EVILF</w:t></w:r></mc:Fallback></mc:AlternateContent><w:r><w:t/>",
    );
    let out = attack(&ac, &[]);
    nowhere(&out, "EVIL");
    // Hidden, coloured and resized text; an altChunk. (A text change: `changed_text_…`.)
    let fmt = MARKED.replace("<w:t>world</w:t>", "<w:rPr><w:vanish/><w:color w:val=\"FFFFFF\"/><w:sz w:val=\"2\"/></w:rPr><w:t>world</w:t>")
        + "<w:altChunk r:id=\"rId9\"/>";
    let out = attack(&fmt, &[("word/afchunk.html", "<p>EVILA</p>")]);
    for needle in ["vanish", "FFFFFF", "w:sz", "altChunk", "EVIL"] {
        nowhere(&out, needle);
    }
}

#[test]
fn other_parts_and_relationships_in_the_sent_file_are_ignored() {
    let evil_rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject" Target="http://evil.example/x.bin" TargetMode="External"/><Relationship Id="rId8" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="http://evil.example/p.png" TargetMode="External"/><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="http://evil.example/" TargetMode="External"/><Relationship Id="rId10" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header9.xml"/><Relationship Id="rId11" Type="http://schemas.microsoft.com/office/2006/relationships/vbaProject" Target="vbaProject.bin"/></Relationships>"#;
    let out = attack(
        MARKED,
        &[
            ("word/_rels/document.xml.rels", evil_rels),
            (
                "word/_rels/settings.xml.rels",
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/attachedTemplate" Target="http://evil.example/t.dotm" TargetMode="External"/></Relationships>"#,
            ),
            (
                "word/settings.xml",
                "<w:settings xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:documentProtection w:edit=\"readOnly\" w:enforcement=\"1\"/><w:attachedTemplate r:id=\"rId1\"/></w:settings>",
            ),
            ("word/vbaProject.bin", "EVILVBA"),
            ("customXml/item1.xml", "<x>EVILXML</x>"),
            ("docProps/core.xml", "<cp:coreProperties xmlns:cp=\"x\"><title>EVILTITLE</title></cp:coreProperties>"),
            (
                "word/header9.xml",
                "<w:hdr xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:p><w:r><w:t>EVILH</w:t></w:r></w:p></w:hdr>",
            ),
            (
                "word/numbering.xml",
                "<w:numbering xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:lvlText w:val=\"EVILN\"/></w:numbering>",
            ),
            ("word/media/image1.png", "EVILPNG"),
        ],
    );
    for needle in ["evil.example", "documentProtection", "attachedTemplate", "EVIL", "vbaProject", "customXml", "header9"] {
        nowhere(&out, needle);
    }
}

#[test]
fn a_new_comment_is_plain_text_only() {
    let s = server(PLAIN, &[]);
    let rich = r#"<w:comment w:id="5" w:author="Mal"><w:p><w:hyperlink r:id="rId9"><w:r><w:rPr><w:vanish/></w:rPr><w:t>Link</w:t></w:r></w:hyperlink><w:r><w:drawing><a r:embed="rId8"/></w:drawing></w:r></w:p><w:altChunk r:id="rId3"/></w:comment>"#;
    let out = merged(&s, &sent(MARKED, rich, "", &[]));
    let c = part(&out, "word/comments.xml");
    assert!(c.contains(">Link<"), "{c}");
    for needle in ["hyperlink", "r:id", "r:embed", "vanish", "drawing", "altChunk"] {
        assert!(!c.contains(needle), "{needle} in {c}");
    }
}

#[test]
fn other_peoples_comments_stay_as_they_are() {
    let marked_ann = r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>Hello world</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p><w:p><w:r><w:t>Second</w:t></w:r></w:p>"#;
    let ann = comment(0, "Ann", "Ann says", "00000AAA");
    let s = server(
        marked_ann,
        &[
            ("word/comments.xml", &format!("<w:comments {NS}>{ann}</w:comments>")),
            (
                "word/commentsExtended.xml",
                r#"<w15:commentsEx xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml"><w15:commentEx w15:paraId="00000AAA" w15:done="0"/></w15:commentsEx>"#,
            ),
            (
                "word/_rels/document.xml.rels",
                r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/><Relationship Id="rId3" Type="http://schemas.microsoft.com/office/2011/relationships/commentsExtended" Target="commentsExtended.xml"/></Relationships>"#,
            ),
        ],
    );
    // Deleted, edited or resolved by the commenter: refused.
    let none = sent(PLAIN, "", "", &[]);
    assert!(merge(&s, &none, &me()).unwrap_err().contains("delete"), "can't delete Ann's");
    let edited = sent(marked_ann, &comment(0, "Ann", "EVIL", "10000001"), r#"<w15:commentEx w15:paraId="10000001" w15:done="1"/>"#, &[]);
    assert!(merge(&s, &edited, &me()).unwrap_err().contains("change"), "can't edit or resolve Ann's");
    // A reply to Ann's (no marks of its own): beside her marks, linked to her comment.
    let reply = sent(
        marked_ann,
        &format!("{}{}", comment(0, "Ann", "Ann says", "10000001"), comment(1, "Mal", "Agreed", "10000002")),
        r#"<w15:commentEx w15:paraId="10000001" w15:done="0"/><w15:commentEx w15:paraId="10000002" w15:paraIdParent="10000001" w15:done="0"/>"#,
        &[],
    );
    let out = merged(&s, &reply);
    let d = part(&out, "word/document.xml");
    assert!(d.contains(r#"<w:commentRangeStart w:id="0"/><w:commentRangeStart w:id="1"/>"#), "{d}");
    assert!(d.contains(r#"<w:r><w:commentReference w:id="0"/></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r>"#), "{d}");
    let x = part(&out, "word/commentsExtended.xml");
    assert!(x.contains(r#"w15:paraIdParent="00000AAA""#), "{x}");
    assert!(part(&out, "word/comments.xml").contains("Ann says"));
    // Only a comment the server recorded as Mal's is his: one merely under his name isn't.
    let forged = sent(marked_ann, &comment(0, "Ann", "Ann says", "10000001"), r#"<w15:commentEx w15:paraId="10000001" w15:done="0"/>"#, &[]);
    assert!(merge(&out, &forged, &me()).unwrap_err().contains("delete"), "comment 1 isn't recorded as his");
    // Recorded with another date (the id used again for someone else's comment): not his either.
    let other = Me { own: [(1, "2020-01-01T00:00:00Z".to_string())].into_iter().collect(), ..me() };
    assert!(merge(&out, &forged, &other).unwrap_err().contains("delete"), "same id, another comment");
    // Mal now owns comment 1: may edit, resolve and delete it; Ann's stays.
    let edit = sent(
        marked_ann,
        &format!("{}{}", comment(0, "Ann", "Ann says", "10000001"), comment(1, "Mal", "Agreed, twice", "10000002")),
        r#"<w15:commentEx w15:paraId="10000001" w15:done="0"/><w15:commentEx w15:paraId="10000002" w15:paraIdParent="10000001" w15:done="1"/>"#,
        &[],
    );
    let out2 = merged_as(&out, &edit, &me_owning(&[1]));
    let c = part(&out2, "word/comments.xml");
    assert!(c.contains("Agreed, twice") && c.contains("Ann says") && !c.contains(">Agreed<"), "{c}");
    let x = part(&out2, "word/commentsExtended.xml");
    assert!(x.contains(r#"w15:paraIdParent="00000AAA" w15:done="1""#), "resolved, still a reply: {x}");
    let gone = sent(marked_ann, &comment(0, "Ann", "Ann says", "10000001"), r#"<w15:commentEx w15:paraId="10000001" w15:done="0"/>"#, &[]);
    let out3 = merged_as(&out2, &gone, &me_owning(&[1]));
    let (c, d) = (part(&out3, "word/comments.xml"), part(&out3, "word/document.xml"));
    assert!(!c.contains("Agreed") && c.contains("Ann says"), "{c}");
    assert!(!d.contains(r#"w:id="1""#) && d.contains(r#"w:id="0""#), "{d}");
}

/// Somebody in comment mode can't change text, so other text is the program's own rewriting: the
/// comment is kept on its words, the server's text stays.
#[test]
fn another_text_before_the_comment_never_refuses_it() {
    let s = server(PLAIN, &[]);
    let u = sent(&MARKED.replace("Hello ", "Goodbye "), &comment(5, "Mal", "Nice", "10000001"), "", &[]);
    let out = merged(&s, &u);
    assert_eq!(marked(&out, 0).as_deref(), Some("world"));
    nowhere(&out, "Goodbye");
}

#[test]
fn damaged_or_doubled_parts_are_refused() {
    let s = server(PLAIN, &[]);
    let good = sent(MARKED, &comment(5, "Mal", "Nice", "10000001"), "", &[]);
    // Two parts named alike, differing only in case.
    let case = sent(MARKED, &comment(5, "Mal", "Nice", "10000001"), "", &[("Word/document.xml", "<x/>")]);
    assert!(merge(&s, &case, &me()).is_err());
    // Two parts with exactly the same name (the second name patched in after writing).
    let twice = sent(MARKED, &comment(5, "Mal", "Nice", "10000001"), "", &[("word/document.xmX", "<x/>")]);
    let twice = twice.windows(12).enumerate().filter(|(_, w)| *w == b"document.xmX").map(|(i, _)| i).collect::<Vec<_>>().iter().fold(
        twice.clone(),
        |mut b, i| {
            b[i + 11] = b'l';
            b
        },
    );
    assert!(merge(&s, &twice, &me()).is_err());
    assert!(merge(&s, b"not a zip", &me()).is_err());
    assert!(merge(b"not a zip", &good, &me()).is_err());
    let deep = format!("<w:p>{}{}</w:p>", "<w:ins>".repeat(300), "</w:ins>".repeat(300));
    assert!(merge(&s, &sent(&deep, &comment(5, "Mal", "Nice", "10000001"), "", &[]), &me()).is_err());
    let long = comment(5, "Mal", &"x".repeat(MAX_COMMENT_CHARS + 1), "10000001");
    assert!(merge(&s, &sent(MARKED, &long, "", &[]), &me()).is_err());
}

/// Files as Starbase Docs (WordCraft) really writes them: the server's document, and the same
/// opened, "world" commented and the comment replied to (a reply has no marks of its own).
#[test]
fn a_comment_and_reply_as_starbase_docs_writes_them() {
    let s: &[u8] = include_bytes!("testdata/wordcraft-s.docx");
    let u: &[u8] = include_bytes!("testdata/wordcraft-u.docx");
    let out = merged(s, u);
    let d = part(&out, "word/document.xml");
    assert!(
        d.contains(r#"<w:t xml:space="preserve">Hello </w:t></w:r><w:commentRangeStart w:id="0"/><w:commentRangeStart w:id="1"/><w:r><w:rPr><w:b/><w:bCs/></w:rPr><w:t xml:space="preserve">world</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r></w:p>"#),
        "{d}"
    );
    let c = part(&out, "word/comments.xml");
    assert!(c.contains(">Nice<") && c.contains(">Agreed<") && !c.contains("WordCraft User"), "{c}");
    let x = part(&out, "word/commentsExtended.xml");
    assert_eq!(x.matches("paraIdParent").count(), 1, "{x}");
    // Saved again unchanged: nothing to do.
    assert_eq!(merge(&out, u, &me_owning(&[0, 1])).unwrap(), None);
}

/// Second review: threads that can't be, many paragraphs, a parent deleted under a new reply,
/// marks beside math, and spaces Word drops at the ends of text.
#[test]
fn threads_paragraphs_math_and_spaces() {
    let s = server(PLAIN, &[]);
    // A comment of 201 empty paragraphs (no characters, but each one written out).
    let many = format!(r#"<w:comment w:id="5" w:author="Mal">{}</w:comment>"#, "<w:p/>".repeat(MAX_COMMENT_PARAS + 1));
    assert!(merge(&s, &sent(MARKED, &many, "", &[]), &me()).is_err());
    // Its own parent: kept as a comment of its own, no thread.
    let selfish =
        sent(MARKED, &comment(5, "Mal", "Me", "10000001"), r#"<w15:commentEx w15:paraId="10000001" w15:paraIdParent="10000001" w15:done="0"/>"#, &[]);
    let out = merged(&s, &selfish);
    assert!(!part(&out, "word/commentsExtended.xml").contains("paraIdParent"));
    // Math (m:r holds w:t): the marks go before the math, never inside it.
    let math = r#"<w:p><m:oMath><m:r><w:t>x</w:t></m:r></m:oMath><w:r><w:t>y</w:t></w:r></w:p>"#;
    let s2 = server(math, &[]);
    let u2 = sent(
        r#"<w:p><w:commentRangeStart w:id="1"/><m:oMath><m:r><w:t>x</w:t></m:r></m:oMath><w:r><w:t>y</w:t></w:r><w:commentRangeEnd w:id="1"/></w:p>"#,
        &comment(1, "Mal", "Sum", "10000001"),
        "",
        &[],
    );
    let d = part(&merged(&s2, &u2), "word/document.xml");
    assert!(d.contains(r#"<w:p><w:commentRangeStart w:id="0"/><m:oMath>"#), "{d}");
    // Without xml:space="preserve" Word drops the text's outer spaces: the halves do too.
    let spaced = r#"<w:p><w:r><w:t> Hello world </w:t></w:r></w:p>"#;
    let s3 = server(spaced, &[]);
    let u3 = sent(
        r#"<w:p><w:r><w:t xml:space="preserve">Hello </w:t></w:r><w:commentRangeStart w:id="1"/><w:r><w:t>world</w:t></w:r><w:commentRangeEnd w:id="1"/></w:p>"#,
        &comment(1, "Mal", "Hi", "10000001"),
        "",
        &[],
    );
    let d = part(&merged(&s3, &u3), "word/document.xml");
    assert!(
        d.contains(r#"<w:t xml:space="preserve">Hello </w:t></w:r><w:commentRangeStart w:id="0"/><w:r><w:t xml:space="preserve">world</w:t>"#),
        "{d}"
    );
}

/// Review of PR #56 (M1): a new comment gets the server's id, one past the largest used in any
/// part (marks without a comment, a header's marks), so it can't take or touch anyone else's.
#[test]
fn new_comments_get_the_servers_ids() {
    let marked_ann = r#"<w:p><w:commentRangeStart w:id="3"/><w:r><w:t>Hello world</w:t></w:r><w:commentRangeEnd w:id="3"/><w:r><w:commentReference w:id="3"/></w:r></w:p><w:p><w:r><w:t>Second</w:t></w:r></w:p>"#;
    let ann = comment(3, "Ann", "Ann says", "00000AAA");
    let rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/></Relationships>"#;
    let comments = format!("<w:comments {NS}>{ann}</w:comments>");
    // A header holding marks of comment 9 (no such comment): new ids go past it.
    let header = format!(r#"<w:hdr {NS}><w:p><w:commentRangeStart w:id="9"/><w:r><w:t>Head</w:t></w:r><w:commentRangeEnd w:id="9"/></w:p></w:hdr>"#);
    let s = server(marked_ann, &[("word/comments.xml", &comments), ("word/_rels/document.xml.rels", rels), ("word/header1.xml", &header)]);
    // Two new comments sent as 3 (Ann's id: not new, ignored) and 4 and 9.
    let body = marked_ann.replace(
        "<w:r><w:t>Second</w:t></w:r>",
        r#"<w:commentRangeStart w:id="4"/><w:commentRangeStart w:id="9"/><w:r><w:t>Second</w:t></w:r><w:commentRangeEnd w:id="4"/><w:commentRangeEnd w:id="9"/>"#,
    );
    let u = sent(
        &body,
        &format!("{}{}{}", comment(3, "Ann", "EVIL", "10000001"), comment(4, "Mal", "Four", "10000002"), comment(9, "Mal", "Nine", "10000003")),
        "",
        &[],
    );
    let m = merge(&s, &u, &me()).unwrap().unwrap();
    assert_eq!(m.ids, [(4, 10), (9, 11)].into_iter().collect());
    let mut own: Vec<u32> = m.own.keys().copied().collect();
    own.sort_unstable();
    assert_eq!(own, vec![10, 11], "the server's ids are Mal's");
    let out = merged(&s, &u);
    let c = part(&out, "word/comments.xml");
    assert!(c.contains(r#"w:id="10""#) && c.contains(r#"w:id="11""#) && c.contains("Ann says") && !c.contains("EVIL"), "{c}");
    assert!(!c.contains(r#"w:id="4""#) && !c.contains(r#"w:id="9""#), "{c}");
    let d = part(&out, "word/document.xml");
    assert!(d.contains(r#"<w:commentRangeStart w:id="10"/>"#) && d.contains(r#"<w:commentRangeStart w:id="11"/>"#), "{d}");
    assert_eq!(d.matches(r#"w:id="3""#).count(), 3, "Ann's marks as they were: {d}");
    assert_eq!(part(&out, "word/header1.xml"), header, "the header as it was");
    // A file that already uses the largest id: refused, never wrapped round to 0.
    let full = server(PLAIN, &[("word/header1.xml", &header.replace("w:id=\"9\"", "w:id=\"4294967295\""))]);
    assert!(merge(&full, &sent(MARKED, &comment(5, "Mal", "Nice", "10000001"), "", &[]), &me()).is_err());
}

/// Review of PR #56 (M2): editing your own comment keeps its date, so it stays yours, saved
/// again and again; a line break in it is a w:br.
#[test]
fn an_edited_comment_keeps_its_date_and_stays_yours() {
    let s = server(PLAIN, &[]);
    let first = Me { date: "2026-11-25T09:00:00Z".into(), ..me() };
    let m = merge(&s, &sent(&MARKED.replace("w:id=\"5\"", "w:id=\"0\""), &comment(0, "Mal", "One", "10000001"), "", &[]), &first).unwrap().unwrap();
    assert_eq!(m.own.get(&0).map(String::as_str), Some("2026-11-25T09:00:00Z"));
    let mut doc = m.bytes;
    let mut own = m.own;
    for (i, text) in ["Two", "Three"].iter().enumerate() {
        let later = Me { date: format!("2026-11-25T1{i}:00:00Z"), own: own.clone(), ..me() };
        let u = sent(&MARKED.replace("w:id=\"5\"", "w:id=\"0\""), &comment(0, "Mal", text, "10000001"), "", &[]);
        let m = merge(&doc, &u, &later).unwrap().expect("an edit of Mal's own comment");
        let c = part(&m.bytes, "word/comments.xml");
        assert!(c.contains(&format!(">{text}<")) && c.contains(r#"w:date="2026-11-25T09:00:00Z""#), "{c}");
        assert_eq!(m.own.get(&0).map(String::as_str), Some("2026-11-25T09:00:00Z"), "still his");
        (doc, own) = (m.bytes, m.own);
    }
    // A line break.
    let later = Me { own: own.clone(), ..me() };
    let br = r#"<w:comment w:id="0" w:author="Mal"><w:p w14:paraId="10000001"><w:r><w:t>Line</w:t><w:br/><w:t>next</w:t></w:r></w:p></w:comment>"#;
    let m = merge(&doc, &sent(&MARKED.replace("w:id=\"5\"", "w:id=\"0\""), br, "", &[]), &later).unwrap().unwrap();
    let c = part(&m.bytes, "word/comments.xml");
    assert!(c.contains(r#"Line</w:t><w:br/><w:t xml:space="preserve">next"#), "{c}");
}

/// Review of PR #56 (low): a deleted comment's entries in commentsIds, commentsExtensible and
/// (its author having no comment left) people.xml go with it.
#[test]
fn a_deleted_comment_leaves_no_entries_behind() {
    let marked = MARKED.replace("w:id=\"5\"", "w:id=\"0\"");
    let rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/><Relationship Id="rId3" Type="http://schemas.microsoft.com/office/2016/09/relationships/commentsIds" Target="commentsIds.xml"/><Relationship Id="rId4" Type="http://schemas.microsoft.com/office/2018/08/relationships/commentsExtensible" Target="commentsExtensible.xml"/><Relationship Id="rId5" Type="http://schemas.microsoft.com/office/2011/relationships/people" Target="people.xml"/></Relationships>"#;
    let mine =
        r#"<w:comment w:id="0" w:author="Mal" w:date="2026-11-25T10:00:00Z"><w:p w14:paraId="0000000A"><w:r><w:t>Mine</w:t></w:r></w:p></w:comment>"#;
    let ids = r#"<w16cid:commentsIds xmlns:w16cid="http://schemas.microsoft.com/office/word/2016/wordml/cid"><w16cid:commentId w16cid:paraId="0000000A" w16cid:durableId="1111AAAA"/><w16cid:commentId w16cid:paraId="0000000B" w16cid:durableId="2222BBBB"/></w16cid:commentsIds>"#;
    let ext = r#"<w16cex:commentsExtensible xmlns:w16cex="http://schemas.microsoft.com/office/word/2018/wordml/cex"><w16cex:commentExtensible w16cex:durableId="1111AAAA" w16cex:dateUtc="2026-11-25T10:00:00Z"/><w16cex:commentExtensible w16cex:durableId="2222BBBB"/></w16cex:commentsExtensible>"#;
    let people = r#"<w15:people xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml"><w15:person w15:author="Mal"/><w15:person w15:author="Ann"/></w15:people>"#;
    let comments = format!("<w:comments {NS}>{mine}</w:comments>");
    let s = server(
        &marked,
        &[
            ("word/comments.xml", &comments),
            ("word/_rels/document.xml.rels", rels),
            ("word/commentsIds.xml", ids),
            ("word/commentsExtensible.xml", ext),
            ("word/people.xml", people),
        ],
    );
    let out = merge(&s, &sent(PLAIN, "", "", &[]), &me_owning(&[0])).unwrap().unwrap().bytes;
    let (i, x, p) = (part(&out, "word/commentsIds.xml"), part(&out, "word/commentsExtensible.xml"), part(&out, "word/people.xml"));
    assert!(!i.contains("0000000A") && i.contains("0000000B"), "{i}");
    assert!(!x.contains("1111AAAA") && x.contains("2222BBBB"), "{x}");
    assert!(!p.contains("\"Mal\"") && p.contains("\"Ann\""), "{p}");
    assert!(!part(&out, "word/comments.xml").contains("Mine"));
}

/// Review of PR #56 (2nd, M1): a save that was already waiting when the first one's reply gave
/// its comment a new id still uses the program's own ids. Named in `alias`, they are read as the
/// server's: the first comment is edited (not deleted and added again), and a newer comment that
/// happens to have the server's id is new, not taken for it.
#[test]
fn a_waiting_save_after_new_ids_keeps_every_comment() {
    let s = server(PLAIN, &[]);
    let first = merge(&s, &sent(MARKED, &comment(5, "Mal", "Nice", "10000001"), "", &[]), &me()).unwrap().unwrap();
    assert_eq!(first.ids, [(5, 0)].into_iter().collect());
    // The program still calls it 5; its next comment it called 0.
    let body =
        MARKED.replace("<w:r><w:t>Second</w:t></w:r>", r#"<w:commentRangeStart w:id="0"/><w:r><w:t>Second</w:t></w:r><w:commentRangeEnd w:id="0"/>"#);
    let u = sent(&body, &format!("{}{}", comment(5, "Mal", "Nicer", "10000001"), comment(0, "Mal", "Two", "10000002")), "", &[]);
    let later = Me { own: first.own.clone(), alias: [(5, 0)].into_iter().collect(), date: "2026-11-25T11:00:00Z".into(), ..me() };
    let m = merge(&first.bytes, &u, &later).unwrap().unwrap();
    assert_eq!(m.ids, [(0, 1)].into_iter().collect(), "its 0 is the server's 1");
    let c = part(&m.bytes, "word/comments.xml");
    assert!(c.contains(r#"w:id="0""#) && c.contains(">Nicer<") && c.contains(r#"w:id="1""#) && c.contains(">Two<"), "{c}");
    assert!(c.contains(r#"w:date="2026-11-25T10:00:00Z""#) && c.contains(r#"w:date="2026-11-25T11:00:00Z""#), "the first keeps its date: {c}");
    assert_eq!(m.own.len(), 2);
    let d = part(&m.bytes, "word/document.xml");
    assert_eq!(d.matches(r#"w:id="0""#).count(), 3, "{d}");
    assert_eq!(d.matches(r#"w:id="1""#).count(), 3, "{d}");
    // Without the alias the same file is read wrongly: the first comment would be added again
    // as new (its date lost), and the newer one's text taken for the first.
    let bad = merge(&first.bytes, &u, &Me { alias: BTreeMap::new(), ..later }).unwrap().unwrap();
    assert!(bad.ids.contains_key(&5), "{:?}", bad.ids);
    // Two ids named as one server id: refused.
    let twice = Me { alias: [(5, 0), (6, 0)].into_iter().collect(), ..me() };
    assert!(merge(&first.bytes, &u, &twice).is_err());
}

/// Review of PR #56 (2nd): Word reads comment ids as signed 32-bit numbers, and the largest id in
/// use is looked for only in the parts that hold comments, at most 64 MiB of them.
#[test]
fn ids_stay_under_i32_max_and_the_id_scan_is_bounded() {
    let header = |id: u32| format!(r#"<w:hdr {NS}><w:p><w:commentRangeStart w:id="{id}"/><w:r><w:t>Head</w:t></w:r></w:p></w:hdr>"#);
    let u = sent(MARKED, &comment(5, "Mal", "Nice", "10000001"), "", &[]);
    let ok = server(PLAIN, &[("word/header1.xml", &header(0x7FFF_FFFE))]);
    assert_eq!(merge(&ok, &u, &me()).unwrap().unwrap().ids, [(5, 0x7FFF_FFFF)].into_iter().collect());
    let full = server(PLAIN, &[("word/header1.xml", &header(0x7FFF_FFFF))]);
    assert!(merge(&full, &u, &me()).is_err(), "past i32::MAX");
    // A part that holds no comments isn't read for ids.
    let other = server(PLAIN, &[("customXml/item1.xml", &header(900))]);
    assert_eq!(merge(&other, &u, &me()).unwrap().unwrap().ids, [(5, 0)].into_iter().collect());
    // Comment parts bigger than the limit together: refused.
    let big = format!("<w:ftr {NS}>{}</w:ftr>", " ".repeat(33 << 20));
    let huge = server(PLAIN, &[("word/footer1.xml", &big), ("word/footer2.xml", &big)]);
    let e = merge(&huge, &u, &me()).unwrap_err();
    assert!(e.contains("too large"), "{e}");
    // ... but only looked at when there is a new comment.
    assert!(merge(&huge, &sent(PLAIN, "", "", &[]), &me()).unwrap().is_none());
}

/// `server(body)` that already has `comments` (inside w:comments).
fn server_with(body: &str, comments: &str) -> Vec<u8> {
    let rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/></Relationships>"#;
    server(body, &[("word/comments.xml", &format!("<w:comments {NS}>{comments}</w:comments>")), ("word/_rels/document.xml.rels", rels)])
}

/// Card 495: a new comment whose place isn't in the document's own text (no marks, only one, the
/// wrong way round, in a text box) was left out while the page read "Saved". It is kept without a place.
#[test]
fn a_new_comment_without_a_place_is_kept() {
    let s = server(PLAIN, &[]);
    let box_ = r#"<w:p><w:r><w:t>Hello world</w:t></w:r></w:p><w:p><w:r><w:t>Second</w:t></w:r><w:r><w:pict><w:txbxContent><w:p><w:commentRangeStart w:id="5"/><w:r><w:t>In a box</w:t></w:r><w:commentRangeEnd w:id="5"/></w:p></w:txbxContent></w:pict></w:r></w:p>"#;
    let one = PLAIN.replace("<w:r><w:t>Second", r#"<w:commentRangeStart w:id="5"/><w:r><w:t>Second"#);
    let backwards = one.replace("<w:p><w:r><w:rPr>", r#"<w:p><w:commentRangeEnd w:id="5"/><w:r><w:rPr>"#);
    for body in [PLAIN, box_, &one, &backwards] {
        let out = merged(&s, &sent(body, &comment(5, "Mal", "Nice", "10000001"), "", &[]));
        assert!(part(&out, "word/comments.xml").contains(">Nice<"), "{body}");
        let d = part(&out, "word/document.xml");
        assert!(!d.contains("comment"), "no place, so no marks: {d}");
    }
    // Beside one that has a place, and with a reply: all three are kept, and only that one is marked.
    let u = sent(
        MARKED,
        &[(5, "Placed", "10000001"), (6, "Nowhere", "10000002"), (7, "Reply", "10000003")].map(|(i, t, p)| comment(i, "Mal", t, p)).concat(),
        r#"<w15:commentEx w15:paraId="10000003" w15:paraIdParent="10000002" w15:done="0"/>"#,
        &[],
    );
    let m = merge(&s, &u, &me()).unwrap().unwrap();
    assert_eq!(m.ids, [(5, 0), (6, 1), (7, 2)].into_iter().collect());
    assert_eq!(m.own.len(), 3, "all three are his");
    let (c, d) = (part(&m.bytes, "word/comments.xml"), part(&m.bytes, "word/document.xml"));
    assert!([">Placed<", ">Nowhere<", ">Reply<"].iter().all(|t| c.matches(t).count() == 1), "{c}");
    assert_eq!((d.matches(r#"w:id="0""#).count(), d.matches(r#"w:id="1""#).count(), d.matches(r#"w:id="2""#).count()), (3, 0, 0), "{d}");
    assert_eq!(part(&m.bytes, "word/commentsExtended.xml").matches("paraIdParent").count(), 1, "still a reply");
    // Sent again with the ids of that answer: the same three, nothing new.
    let again = Me { own: m.own.clone(), alias: m.ids.clone(), ..me() };
    assert_eq!(merge(&m.bytes, &u, &again).unwrap(), None);
}

/// Card 495: a reply was left out when the comment it answers has no place, or can't be told.
#[test]
fn a_reply_is_kept_whatever_it_answers() {
    let s = server_with(PLAIN, &comment(0, "Ann", "Ann says", "00000AAA"));
    let ann = comment(0, "Ann", "Ann says", "10000001");
    let ex = |pid: &str, parent: &str| format!(r#"<w15:commentEx w15:paraId="{pid}" w15:paraIdParent="{parent}" w15:done="0"/>"#);
    let u = sent(PLAIN, &format!("{ann}{}", comment(1, "Mal", "Agreed", "10000002")), &ex("10000002", "10000001"), &[]);
    let out = merged(&s, &u);
    let (c, x) = (part(&out, "word/comments.xml"), part(&out, "word/commentsExtended.xml"));
    assert!(c.contains(">Agreed<") && c.contains("Ann says"), "{c}");
    assert!(x.contains(r#"w15:paraIdParent="00000AAA""#), "a reply to hers: {x}");
    assert!(!part(&out, "word/document.xml").contains("comment"));
    // Only a thread's first comment says whether it is resolved: her reply alone doesn't.
    let done = ex("10000002", "10000001").replace("w15:done=\"0\"", "w15:done=\"1\"");
    let u = sent(PLAIN, &format!("{ann}{}", comment(1, "Mal", "Agreed", "10000002")), &done, &[]);
    assert_eq!(merge(&out, &u, &me()).unwrap(), None);
    // To a comment that isn't there, and to a new reply: comments of their own.
    let u = sent(
        PLAIN,
        &[comment(1, "Mal", "One", "10000002"), comment(2, "Mal", "Two", "10000003"), comment(3, "Mal", "Three", "10000004"), ann].concat(),
        &[ex("10000002", "0000DEAD"), ex("10000003", "10000001"), ex("10000004", "10000003")].concat(),
        &[],
    );
    let c = part(&merged(&s, &u), "word/comments.xml");
    assert!([">One<", ">Two<", ">Three<"].iter().all(|t| c.contains(t)), "{c}");
}

/// Card 495: what was sent and can't be told apart is refused, not left out.
#[test]
fn a_sent_comment_that_cant_be_read_is_refused() {
    let s = server(PLAIN, &[]);
    let good = comment(5, "Mal", "Nice", "10000001");
    for bad in [good.replace("w:id=\"5\"", "w:id=\"-5\""), good.replace("w:id=\"5\" ", ""), good.replace("Nice", "Twice")] {
        assert!(merge(&s, &sent(MARKED, &format!("{good}{bad}"), "", &[]), &me()).is_err(), "{bad}");
    }
    assert!(merge(&s, &sent(MARKED, &good, "", &[]), &me()).is_ok());
}

/// Card 495, slice 1s point 3: without xml:space only XML's own spaces go at a text's ends. A
/// no-break space is a letter there: a comment took it away.
#[test]
fn a_no_break_space_at_a_texts_end_stays() {
    let s = server("<w:p><w:r><w:t> \u{a0}Hello world\u{a0} </w:t></w:r></w:p>", &[]);
    let u = sent(
        "<w:p><w:r><w:t xml:space=\"preserve\"> \u{a0}Hello </w:t></w:r><w:commentRangeStart w:id=\"1\"/><w:r><w:t>world</w:t></w:r><w:commentRangeEnd w:id=\"1\"/><w:r><w:t xml:space=\"preserve\">\u{a0} </w:t></w:r></w:p>",
        &comment(1, "Mal", "Hi", "10000001"),
        "",
        &[],
    );
    let m = merge(&s, &u, &me()).unwrap().unwrap();
    let d = part(&m.bytes, "word/document.xml");
    assert_eq!(texts(&d), ["\u{a0}Hello world\u{a0}"], "{d}");
    assert_eq!(marked(&m.bytes, 0).as_deref(), Some("world"), "the outer space the program keeps moves nothing");
    // And without that space.
    let u = sent(
        "<w:p><w:r><w:t xml:space=\"preserve\">\u{a0}Hello </w:t></w:r><w:commentRangeStart w:id=\"1\"/><w:r><w:t>world</w:t></w:r><w:commentRangeEnd w:id=\"1\"/><w:r><w:t xml:space=\"preserve\">\u{a0}</w:t></w:r></w:p>",
        &comment(1, "Mal", "Hi", "10000001"),
        "",
        &[],
    );
    let d = part(&merged(&s, &u), "word/document.xml");
    assert!(
        d.contains(
            "<w:t xml:space=\"preserve\">\u{a0}Hello </w:t></w:r><w:commentRangeStart w:id=\"0\"/><w:r><w:t xml:space=\"preserve\">world</w:t>"
        ),
        "{d}"
    );
    assert!(d.contains("<w:t xml:space=\"preserve\">\u{a0}</w:t>"), "{d}");
}

/// The package's text part.
fn main_xml(file: &[u8]) -> String {
    part(file, &main_part(&mut open(file).unwrap()).unwrap())
}

/// The words between the marks of comment `id` ("¶" between paragraphs), `None` without both marks.
fn marked(file: &[u8], id: u32) -> Option<String> {
    let xml = main_xml(file);
    let d = parse(&xml).unwrap();
    let (paras, marks) = walk(&d).unwrap();
    let at = |start: bool| marks.iter().find(|m| m.id == id && m.start == start).and_then(|m| Some((m.para?, m.off)));
    let (a, b) = (at(true)?, at(false)?);
    let cut = |p: usize| {
        let to = if p == b.0 { b.1 } else { usize::MAX };
        paras[p].text.chars().take(to).skip(if p == a.0 { a.1 } else { 0 }).collect::<String>()
    };
    Some((a.0..=b.0).map(cut).collect::<Vec<_>>().join("¶"))
}

/// The server's `before` and what a reader sends (their comment 5 in it): the comment is kept, and is on `words`.
fn lands(before: &str, sent_body: &str, words: Option<&str>) {
    let s = server(before, &[]);
    let out = merged(&s, &sent(sent_body, &comment(5, "Mal", "Nice", "10000001"), "", &[]));
    assert!(part(&out, "word/comments.xml").contains(">Nice<"));
    assert_eq!(marked(&out, 0).as_deref(), words, "{sent_body}");
}

/// `text` as a paragraph; "[" and "]" are the comment's marks.
fn para(text: &str) -> String {
    let run = |t: &str| if t.is_empty() { String::new() } else { format!(r#"<w:r><w:t xml:space="preserve">{t}</w:t></w:r>"#) };
    let (mut out, mut rest) = ("<w:p>".to_string(), text);
    while let Some(i) = rest.find(['[', ']']) {
        let kind = if rest[i..].starts_with('[') { "Start" } else { "End" };
        out += &format!("{}<w:commentRange{kind} w:id=\"5\"/>", run(&rest[..i]));
        rest = &rest[i + 1..];
    }
    out + &run(rest) + "</w:p>"
}

/// Other text than the server's is never taken and never refuses a comment, wherever it is.
#[test]
fn changed_text_is_left_alone_and_the_comment_kept() {
    let s = server(PLAIN, &[]);
    let nice = comment(5, "Mal", "Nice", "10000001");
    for to in ["Second, and more", "", "Second\u{a0}", "Second</w:t><w:br/><w:t>"] {
        assert_eq!(merge(&s, &sent(&PLAIN.replace("Second", to), "", "", &[]), &me()).unwrap(), None, "{to}");
        let out = merged(&s, &sent(&MARKED.replace("Second", to), &nice, "", &[]));
        assert_eq!(marked(&out, 0).as_deref(), Some("world"), "{to}");
    }
    // A comment on words the server doesn't have: kept, without a place.
    lands(PLAIN, &format!("{PLAIN}{}", para("[Third] line, which the server never had")), None);
}

/// The program writes some things in another way than the file it opened: the comment still finds its words.
#[test]
fn the_same_text_written_another_way_is_no_change() {
    let theirs = "<w:p><w:r><w:t> co\u{ad}op\u{2011}ted </w:t></w:r></w:p><w:p/><w:p><w:r><w:t>Next</w:t><w:drawing/></w:r></w:p>";
    let ours = r#"<w:p><w:r><w:t xml:space="preserve"> co</w:t><w:softHyphen/><w:t>op</w:t><w:noBreakHyphen/><w:t xml:space="preserve">ted </w:t></w:r></w:p><w:p><w:commentRangeStart w:id="5"/><w:r><w:t>Next</w:t></w:r><w:commentRangeEnd w:id="5"/></w:p>"#;
    lands(theirs, ours, Some("Next"));
    let inside = ours.replace(r#"<w:commentRangeStart w:id="5"/>"#, "").replace(r#"<w:commentRangeEnd w:id="5"/>"#, "");
    let inside = inside
        .replace("<w:t>op</w:t>", r#"<w:commentRangeStart w:id="5"/><w:t>op</w:t>"#)
        .replace("<w:noBreakHyphen/>", r#"<w:noBreakHyphen/><w:commentRangeEnd w:id="5"/>"#);
    lands(theirs, &inside, Some("op\u{2011}"));
    // An empty paragraph more, lines ended in the file's own text, a drop cap cut one letter in.
    lands(&para("One\nline"), &format!("<w:p/>{}", para("One [line]")), Some("line"));
    lands(
        &format!("{}{}", para("Th"), para("e quick brown fox jumps")),
        &format!("{}{}", para("T"), para("he quick [brown] fox jumps")),
        Some("brown"),
    );
}

/// A line end inside the text itself (other programs write one) was lost when a run was split, so every
/// comment on such a file was refused.
#[test]
fn a_line_end_in_the_text_itself_stays() {
    lands(&para("One line\nand &#13;more"), &para("One [line] and more"), Some("line"));
}

/// A "Strict Open XML" file has other names for the same things: a comment there was refused.
#[test]
fn a_strict_file_takes_a_comment() {
    let strict = |t: &str| t.replace(W, W_STRICT).replace(REL, REL_STRICT);
    let ann = format!("<w:comments {NS}>{}</w:comments>", comment(0, "Ann", "Ann says", "00000AAA"));
    let with = part(&server_with(PLAIN, ""), "word/_rels/document.xml.rels");
    for (comments, rels, id) in [("", DOC_RELS, 0), (ann.as_str(), with.as_str(), 1)] {
        let doc = String::from_utf8(document(PLAIN)).unwrap();
        let mut own = vec![("_rels/.rels", strict(ROOT_RELS)), ("word/document.xml", strict(&doc)), ("word/_rels/document.xml.rels", strict(rels))];
        if !comments.is_empty() {
            own.push(("word/comments.xml", strict(comments)));
        }
        let own: Vec<(&str, &str)> = own.iter().map(|(n, t)| (*n, t.as_str())).collect();
        let s = server(PLAIN, &own);
        let hers = if id == 1 { comment(0, "Ann", "Ann says", "00000AAA") } else { String::new() };
        let u = sent(MARKED, &format!("{hers}{}", comment(5, "Mal", "Nice", "10000001")), "", &[]);
        let m = merge(&s, &u, &me()).unwrap().unwrap();
        assert_eq!(marked(&m.bytes, id).as_deref(), Some("world"));
        let (c, r) = (part(&m.bytes, "word/comments.xml"), part(&m.bytes, "word/_rels/document.xml.rels"));
        assert!(c.contains(W_STRICT) && !c.contains(W) && c.contains(">Nice<") && c.matches("Ann says").count() == id as usize, "{c}");
        assert!(r.contains(&format!("{REL_STRICT}comments")) && !r.contains(REL_COMMENTS), "{r}");
        // Read again: the reader's own comment, nothing new.
        assert_eq!(merge(&m.bytes, &u, &Me { own: m.own, alias: m.ids, ..me() }).unwrap(), None);
    }
}

fn date_field(code: &str, attrs: &str, result: &str) -> String {
    let char = |kind: &str, more: &str| format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"{more}/></w:r>"#);
    format!(
        "{}<w:r><w:instrText>{code}</w:instrText></w:r>{}<w:r><w:t>{result}</w:t></w:r>{}",
        char("begin", attrs),
        char("separate", ""),
        char("end", "")
    )
}

/// Card 495, review: Docs brings an unlocked date up to today on opening. Every comment on a letter was refused.
#[test]
fn a_date_the_program_brought_up_to_today_moves_no_comment() {
    let letter = |date: &str, a: &str, b: &str| {
        format!("<w:p><w:r><w:t xml:space=\"preserve\">Keele, </w:t></w:r>{date}</w:p>{}<w:p>{date}</w:p>{}", para(a), para(b))
    };
    let simple = |d: &str| format!(r#"<w:fldSimple w:instr=" time \@ &quot;H:mm&quot; "><w:r><w:t>{d}</w:t></w:r></w:fldSimple>"#);
    let field = |d: &str| date_field(r#" DATE \@ "d MMMM yyyy" "#, "", d);
    for (was, now) in [(field("1 May 2020"), field("23 December 2026")), (simple("9:01"), simple("16:45"))] {
        let s = letter(&was, "Dear Ann", "Yes");
        lands(&s, &letter(&now, "Dear [Ann]", "Yes"), Some("Ann"));
        lands(&s, &letter(&now, "Dear Ann", "[Yes]"), Some("Yes"));
        // On the date itself, which now reads otherwise: no place. From the words before it: all of the date, as the server has it.
        let start = r#"<w:commentRangeStart w:id="5"/>"#;
        let end = r#"<w:commentRangeEnd w:id="5"/>"#;
        let old = if was.contains("May") { "1 May 2020" } else { "9:01" };
        lands(&s, &letter(&now, "Dear Ann", "Yes").replacen(&now, &format!("{start}{now}{end}"), 1), None);
        lands(&s, &letter(&was, "Dear Ann", "Yes").replacen(&was, &format!("{start}{was}{end}"), 1), Some(old));
        let from = letter(&now, "Dear Ann", "Yes").replacen("<w:p>", &format!("<w:p>{start}"), 1).replacen(&now, &format!("{now}{end}"), 1);
        lands(&s, &from, Some(&format!("Keele, {old}")));
        // On the word before the date, ending ahead of the space: only that word, never the date too.
        let split = format!("Keele,</w:t></w:r>{end}<w:r><w:t xml:space=\"preserve\"> </w:t></w:r>");
        let word = letter(&now, "Dear Ann", "Yes").replacen("<w:p>", &format!("<w:p>{start}"), 1).replacen("Keele, </w:t></w:r>", &split, 1);
        lands(&s, &word, Some("Keele,"));
        // Ending or beginning inside the date, where the two read otherwise: still all of it (and the space before it).
        let (shown, cut) = if old.contains("May") { ("23 December 2026", "23 Dec") } else { ("16:45", "16:") };
        let halves = |mark: &str| now.replace(shown, &format!("{cut}</w:t></w:r>{mark}<w:r><w:t>{}", &shown[cut.len()..]));
        let upto = letter(&now, "Dear Ann", "Yes").replacen("<w:p>", &format!("<w:p>{start}"), 1).replacen(&now, &halves(end), 1);
        lands(&s, &upto, Some(&format!("Keele, {old}")));
        let onward = letter(&now, "Dear]", "Yes").replacen(&now, &halves(start), 1);
        lands(&letter(&was, "Dear", "Yes"), &onward, Some(&format!(" {old}¶Dear")));
    }
}

/// What a field's code shows inside itself (a mail merge's IF) isn't text, on either side.
#[test]
fn a_fields_code_is_no_text() {
    let inner = date_field(" MERGEFIELD Name ", "", "Ann");
    let whole = date_field(&format!(" IF </w:instrText></w:r>{inner}<w:r><w:instrText> = 1 "), "", "Dear Ann");
    let flat = date_field(" IF Ann = 1 ", "", "Dear Ann");
    let body = |f: &str, t: &str| format!("<w:p>{f}</w:p>{}{}", para("Yes"), para(t));
    lands(&body(&whole, "Yes"), &body(&flat, "[Yes]"), Some("Yes"));
    let said = |shown: &str| other_text(&server(&body(&whole, "Yes"), &[]), &sent(&body(&flat, shown), "", "", &[])).0;
    assert!(!said("Yes") && said("No"), "and the answer speaks of other text only when there is some");
}

/// Card 495, review: the program writes the two hyphens as elements of their own, and "co‑opted"
/// was stored as "coopted", answered "saved". The file is one our program wrote.
#[test]
fn both_hyphens_in_a_readers_own_comment_stay() {
    let s: &[u8] = include_bytes!("testdata/wordcraft-s.docx");
    let u: &[u8] = include_bytes!("testdata/wordcraft-hyphens.docx");
    let sent = part(u, "word/comments.xml");
    assert!(sent.contains("<w:noBreakHyphen/>") && sent.contains("<w:softHyphen/>"), "{sent}");
    let m = merge(s, u, &me()).unwrap().unwrap();
    let c = part(&m.bytes, "word/comments.xml");
    assert!(c.contains(">co\u{2011}opted, hy\u{ad}phen<"), "{c}");
    // Sent again: nothing changed.
    assert_eq!(merge(&m.bytes, u, &Me { own: m.own, alias: m.ids, ..me() }).unwrap(), None);
}

/// Word writes an emoji with a copy for older programs, and ours leaves that out: nobody changed the comment.
#[test]
fn a_colleagues_emoji_is_not_changed_by_the_reader() {
    let emoji = r#"<mc:AlternateContent><mc:Choice Requires="w16se"><w16se:symEx xmlns:w16se="http://schemas.microsoft.com/office/word/2015/wordml/symex" w16se:font="Segoe UI Emoji" w16se:char="1F60A"/></mc:Choice><mc:Fallback><w:t>😊</w:t></mc:Fallback></mc:AlternateContent>"#;
    let ann = |text: &str| comment(0, "Ann", "Fine", "00000AAA").replace("</w:t>", &format!("</w:t>{text}"));
    let s = server_with(PLAIN, &ann(emoji));
    for kept in ["", "<w:t>😊</w:t>", emoji] {
        assert_eq!(merge(&s, &sent(PLAIN, &ann(kept), "", &[]), &me()).unwrap(), None, "{kept}");
    }
    assert!(merge(&s, &sent(PLAIN, &ann("<w:t>, not</w:t>"), "", &[]), &me()).unwrap_err().contains("change"));
}

/// A comment on the server without a number of its own (or with another's): the program gives it another
/// one, and it came back under the reader's name. Such a file takes no comments, and says why.
#[test]
fn a_file_with_a_doubled_or_unreadable_comment_number_is_refused() {
    let ann = comment(4, "Ann", "First", "000000A1");
    let bob = comment(77, "Bob", "Second", "000000B1");
    let mine = comment(5, "Mal", "Nice", "10000001");
    for bad in ["w:id=\"-1\"", "w:id=\"x\"", "w:id=\"4\"", "w:id=\"04\"", ""] {
        let s = server_with(PLAIN, &format!("{ann}{}", bob.replace("w:id=\"77\"", bad)));
        for said in ["", &mine] {
            // The reader owns 4, the number two of them have: neither is changed or deleted.
            let why = merge(&s, &sent(MARKED, &format!("{ann}{said}"), "", &[]), &me_owning(&[4])).unwrap_err();
            assert!(why.contains("number"), "{bad}: {why}");
        }
    }
    let fine = server_with(PLAIN, &format!("{ann}{bob}"));
    assert!(merge(&fine, &sent(MARKED, &format!("{ann}{bob}{mine}"), "", &[]), &me()).unwrap().is_some());
}

const PIC: &str = "<w:p><w:r><w:drawing/></w:r></w:p>";

/// Paragraph `p` with the marks of comment 5 around all that is in it.
fn on(p: &str) -> String {
    let inside = p.strip_prefix("<w:p>").and_then(|t| t.strip_suffix("</w:p>")).unwrap_or("");
    format!(r#"<w:p><w:commentRangeStart w:id="5"/>{inside}<w:commentRangeEnd w:id="5"/></w:p>"#)
}

/// Where a reader's comment 5 went: its paragraph and what it is on. Without a place it must be named.
fn went(before: &str, sent_body: &str) -> Option<(usize, String)> {
    let (s, u) = (server(before, &[]), sent(sent_body, &comment(5, "Mal", "Nice", "10000001"), "", &[]));
    let out = merged(&s, &u);
    let xml = main_xml(&out);
    let d = parse(&xml).unwrap();
    let at = walk(&d).unwrap().1.iter().find(|m| m.id == 0).and_then(|m| m.para);
    assert_eq!(merge(&s, &u, &me()).unwrap().unwrap().no_place, if at.is_none() { vec![5] } else { vec![] }, "{sent_body}");
    Some((at?, marked(&out, 0)?))
}

/// Card 495, second review: a picture, a date alone, an empty paragraph and a symbol have no letters, so
/// nothing told one from the next, and a comment went to another one unsaid.
#[test]
fn a_comment_on_no_letters_never_goes_to_another_one() {
    let dated = |d: &str| format!("<w:p>{}</w:p>", date_field(" DATE ", "", d));
    let (date, today) = (dated("1 May 2020"), dated("23 December 2026"));
    let sym = r#"<w:p><w:r><w:sym w:font="Wingdings" w:char="F04A"/></w:r></w:p>"#;
    let shown = |p: &str| {
        if p == PIC {
            "\u{fffc}"
        } else if p == sym {
            "\u{fffd}"
        } else if p == date {
            "1 May 2020"
        } else {
            ""
        }
        .to_string()
    };
    let all = |between: &[&str]| format!("{}{}{}", para("Intro"), between.concat(), para("End"));
    let none = "<w:p/>";
    let two = [[PIC, PIC], [PIC, none], [none, PIC], [&date, none], [none, &date], [&date, PIC], [sym, none], [none, sym], [none, none]];
    for [a, b] in two {
        let (s, on_a, on_b) = (all(&[a, b]), on(a), on(b));
        assert_eq!(went(&s, &all(&[&on_a, b])), Some((1, shown(a))), "{a} {b}");
        assert_eq!(went(&s, &all(&[a, &on_b])), Some((2, shown(b))), "{a} {b}");
        // One without letters more above it, or one fewer.
        for more in [PIC, none, &date, sym] {
            assert_eq!(went(&s, &all(&[more, &on_a, b])), None, "{more} above {a}, then {b}");
            assert_eq!(went(&s, &all(&[more, a, &on_b])), None, "{more} and {a} above {b}");
            assert_eq!(went(&s, &all(&[a, more, &on_b])), None, "{a} and {more} above {b}");
        }
        assert_eq!(went(&s, &all(&[&on_b])), None, "{b} without {a}");
        // Other text above; the same at the document's end.
        assert_eq!(went(&s, &format!("{}{}", para("New"), all(&[a, &on_b]))), None);
        let ends = |list: &[&str]| format!("{}{}", para("Intro"), list.concat());
        assert_eq!(went(&ends(&[a, b]), &ends(&[a, &on_b])), Some((2, shown(b))));
        assert_eq!(went(&ends(&[a, b]), &ends(&[&on_b])), None, "{b} without {a}, at the end");
        assert_eq!(went(&ends(&[a]), &ends(&[&on_a, b])), None, "{b} below {a}, at the end");
        assert_eq!(went(&ends(&[a, b]), &ends(&[&on_a])), None, "{a} without {b}, at the end");
    }
    // The other way round: no more of them, in another order.
    assert_eq!(went(&all(&[PIC, none]), &all(&[none, &on(PIC)])), None);
    assert_eq!(went(&all(&[&date, none]), &all(&[none, &on(&date)])), None);
    // A date above it that was brought up to today changes nothing; on the date itself it does.
    assert_eq!(went(&all(&[&date, PIC]), &all(&[&today, &on(PIC)])), Some((2, shown(PIC))));
    assert_eq!(went(&all(&[&date, PIC]), &all(&[&on(&today), PIC])), None);
    // Beside a picture that wasn't there, in one paragraph.
    let (start, end, pic) = (r#"<w:commentRangeStart w:id="5"/>"#, r#"<w:commentRangeEnd w:id="5"/>"#, "<w:r><w:drawing/></w:r>");
    let line = |t: &str| para("Hello world").replace("</w:p>", &format!("{t}</w:p>"));
    assert_eq!(went(&line(pic), &line(&format!("{start}{pic}{end}"))), Some((0, shown(PIC))));
    assert_eq!(went(&line(pic), &line(&format!("{start}{pic}{end}{pic}"))), None);
    assert_eq!(went(&line(pic), &line(&format!("{pic}{start}{pic}{end}"))), None);
}

/// From one paragraph into another: on no letters when none stand between, whatever the two themselves have.
#[test]
fn a_comment_from_one_blank_to_the_next() {
    let (start, end) = (r#"<w:commentRangeStart w:id="5"/>"#, r#"<w:commentRangeEnd w:id="5"/>"#);
    let opens = |p: &str| p.replacen("<w:p>", &format!("<w:p>{start}"), 1);
    let ends = |p: &str| p.replacen("</w:p>", &format!("{end}</w:p>"), 1);
    let (intro, last) = (para("Intro"), para("End"));
    let s = format!("{intro}{PIC}{PIC}{last}");
    assert_eq!(went(&s, &format!("{intro}{}{}{last}", opens(PIC), ends(PIC))), Some((1, "\u{fffc}¶\u{fffc}".to_string())));
    assert_eq!(went(&s, &format!("{intro}{PIC}{}{}{last}", opens(PIC), ends(PIC))), None, "one more above");
    let three = format!("{intro}{PIC}{PIC}{PIC}{last}");
    assert_eq!(went(&three, &format!("{intro}{}{}{last}", opens(PIC), ends(PIC))), None, "one fewer above");
    // With letters in it, it goes by them: what is put in or taken out below or above them moves nothing.
    let at_start = |p: &str| p.replacen("<w:p>", &format!("<w:p>{end}"), 1);
    assert_eq!(went(&s, &format!("{}{}{last}", para("In[tro"), at_start(PIC))), Some((0, "tro¶".to_string())));
    assert_eq!(went(&s, &format!("{}{PIC}{}", para("Intro["), para("E]nd"))), Some((0, "¶\u{fffc}¶\u{fffc}¶E".to_string())));
    let s = format!("{intro}{PIC}{}{last}", para("Middle"));
    assert_eq!(went(&s, &format!("{}{}{}", para("Intro["), para("Middle"), at_start(&last))), Some((0, "¶\u{fffc}¶Middle¶".to_string())));
}

/// What can't be read can't be called the same.
#[test]
fn an_unreadable_file_counts_as_other_text() {
    let s = server(PLAIN, &[]);
    assert_eq!(other_text(&s, &sent(MARKED, "", "", &[])), (false, false));
    assert_eq!(other_text(&s, b"no document"), (true, true));
    assert_eq!(other_text(&s, &sent(PLAIN, "", "", &[("word/document.xml", "<w:document")])), (true, true));
}

/// By hand: how long one save with 300 new comments takes.
#[test]
#[ignore = "by hand: prints times"]
fn the_time_for_300_comments() {
    let line = |i: usize| format!("Paragraph {i} of a long document, with some words in it");
    let long = |first: &str, on_each: bool| {
        let paras = (0..5000).map(|i| match (on_each && i % 16 == 8 && i / 16 < 300, i % 16 == 9) {
            (true, _) => para(&format!("[{}]", line(i))).replace("w:id=\"5\"", &format!("w:id=\"{}\"", i / 16)),
            (_, true) => "<w:p/>".to_string(),
            _ => para(&line(i)),
        });
        format!("{}{}", para(first), paras.collect::<String>())
    };
    let s = server(&long("First", false), &[]);
    let comments: String = (0..300).map(|i| comment(i, "Mal", "Nice", &format!("{:08X}", 0x1000_0000 + i))).collect();
    for (what, first) in [("the same text", "First"), ("other text above them all", "Changed")] {
        let u = sent(&long(first, true), &comments, "", &[]);
        let start = std::time::Instant::now();
        let m = merge(&s, &u, &me()).unwrap().unwrap();
        println!("TIME {what}: {} ms, {} comments, {} without a place", start.elapsed().as_millis(), m.own.len(), m.no_place.len());
    }
}

/// The trial of card 495, second part: `$COMMENT_TRIAL/out/<name>/` as the page's half wrote it
/// (`the_trial_writes_its_files` in stardocs/app/src/comments_only_tests.rs). Merges each reader's save into
/// `<what>.merged.docx` and counts what became of the document; where the comments are is read by the page's
/// half again (`the_trial_reads_the_results`). Public test documents only, never in this repository.
#[test]
#[ignore = "by hand: needs the folder the other half wrote"]
fn the_trial() {
    let out = std::path::PathBuf::from(std::env::var("COMMENT_TRIAL").unwrap()).join("out");
    let mut dirs: Vec<_> = std::fs::read_dir(out).unwrap().map(|e| e.unwrap().path()).collect();
    dirs.sort();
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    let mut say = |what: &str, file: &str, why: &str| {
        *count.entry(what.to_string()).or_default() += 1;
        if !why.is_empty() {
            println!("{what}\t{file}\t{}", why.chars().take(300).collect::<String>().replace('\n', " "));
        }
    };
    // Files damaged on purpose (a wrong checksum) can't be compared part by part: counted apart.
    let whole = |file: &[u8]| {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();
        (0..z.len()).all(|i| z.by_index(i).is_ok_and(|mut f| f.read_to_end(&mut Vec::new()).is_ok()))
    };
    for dir in dirs {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let s = std::fs::read(dir.join("server.docx")).unwrap();
        for what in ["unchanged", "first", "middle", "last", "start", "picture", "empty"] {
            let Ok(u) = std::fs::read(dir.join(format!("{what}.docx"))) else { continue };
            let file = format!("{name}/{what}");
            say(if what == "unchanged" { "1 saves unchanged" } else { "1 saves with a comment" }, &file, "");
            let m = match merge(&s, &u, &me()) {
                Err(e) => {
                    say("2 REFUSED", &file, &e);
                    continue;
                }
                Ok(None) if what == "unchanged" => {
                    let (text, any) = other_text(&s, &u);
                    if text {
                        say("A unchanged, yet the answer says other text", &file, "-");
                    }
                    if any {
                        say("B unchanged, yet refused without X-Docs-Mode", &file, "-");
                    }
                    continue;
                }
                Ok(None) => {
                    say("3 COMMENT LOST", &file, "nothing to save");
                    continue;
                }
                Ok(Some(_)) if what == "unchanged" => {
                    say("4 UNCHANGED, YET SOMETHING SAVED", &file, "-");
                    continue;
                }
                Ok(Some(m)) => m,
            };
            std::fs::write(dir.join(format!("{what}.merged.docx")), &m.bytes).unwrap();
            // The server's text and every other part, byte for byte; other people's comments and their marks.
            if !whole(&s) {
                say("0 a damaged part: not compared", &file, "-");
                continue;
            }
            let (before, after) = (parts(&s), parts(&m.bytes));
            let doc = main_part(&mut open(&s).unwrap()).unwrap();
            let (a, b) = (main_xml(&s), main_xml(&m.bytes));
            if texts(&a) != texts(&b) {
                say("5 SERVER TEXT CHANGED", &file, "text");
            }
            let may = |n: &str| *n == doc || n.contains("comments") || n.ends_with(".rels") || n == "[Content_Types].xml";
            if let Some((n, _)) = before.iter().find(|(n, b)| !may(n) && after.get(*n) != Some(b)) {
                say("5 SERVER TEXT CHANGED", &file, n);
            }
            for (n, b) in before.iter().filter(|(n, _)| n.contains("comments") && !n.ends_with(".rels")) {
                let (old, new) = (String::from_utf8_lossy(b), String::from_utf8_lossy(after.get(n).map_or(&[][..], |b| b)));
                let (old_d, new) = (parse(&old).unwrap(), new);
                if old_d.root_element().children().filter(Node::is_element).any(|c| !new.contains(&old[c.range()])) {
                    say("6 OTHER COMMENTS CHANGED", &file, n);
                }
            }
            let ids: Vec<u32> = m.own.keys().copied().collect();
            assert_eq!(ids.len(), 1, "{file}: one comment sent, {ids:?} kept");
            let marks = |t: &str| {
                let d = parse(t).unwrap();
                d.descendants()
                    .filter(|n| n.tag_name().name().starts_with("commentR"))
                    .filter_map(|n| attr_id(&n))
                    .filter(|i| *i != ids[0])
                    .collect::<Vec<_>>()
            };
            if marks(&a) != marks(&b) {
                say("6 OTHER COMMENTS CHANGED", &file, "marks");
            }
        }
    }
    for (what, n) in &count {
        println!("TRIAL {n:6} {what}");
    }
}

/// Text with more names than any document has is not read; an ordinary one with many pictures is.
#[test]
fn only_as_many_names_as_a_document_has() {
    let many = |n: usize, f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<String>();
    let pictures = many(5_000, &|i| format!(r#"<a:x xmlns:a="u:a" n="{i}" t="a &gt; b"><p:y xmlns:p='u:p'/></a:x>"#));
    assert!(parse(&format!("<w:d {NS}>{pictures} it's \"so\" = {}</w:d>", "= ".repeat(5_000))).is_ok());
    let attrs = many(2_000, &|i| format!(r#" a{i}="""#));
    assert!(parse(&format!("<d{attrs}/>")).is_err(), "in one tag");
    let spaces = many(900, &|i| format!(r#" xmlns:n{i}="u:{i}""#));
    assert!(parse(&format!("<d{spaces}/>")).is_err(), "names in all");
    assert!(
        !plain_enough(&format!("<d{}>{}</d>", many(400, &|i| format!(r#" xmlns:n{i}="u""#)), r#"<a xmlns:b="u"/>"#.repeat(130_000))),
        "names times uses"
    );
}

/// A part nested beyond any document is met as a damaged one: the save is refused when the part has to be
/// read, and a part of the server's file that isn't stays as it is.
#[test]
fn a_part_nested_beyond_any_document_is_met_as_a_damaged_one() {
    use crate::xmldoc::tests::{broken, deeper, nested_by_hand};
    type Save<'a> = &'a dyn Fn(&[u8]) -> Result<Option<Merged>, String>;
    let link = |id: u8, ty: &str, to: &str| format!(r#"<Relationship Id="rId{id}" Type="{ty}" Target="{to}"/>"#);
    let rels =
        DOC_RELS.replace("</Rel", &format!("{}{}</Rel", link(2, REL_COMMENTS, "comments.xml"), link(3, REL_COMMENTS_EX, "commentsExtended.xml")));
    let theirs = comment(0, "Ann", "Hers", "10000009");
    let ext = |list: &str| format!(r#"<w15:commentsEx xmlns:w15="{W15}">{list}</w15:commentsEx>"#);
    let state = |pid: &str| format!(r#"<w15:commentEx w15:paraId="{pid}" w15:done="0"/>"#);
    let s = server(
        PLAIN,
        &[
            ("word/_rels/document.xml.rels", &rels),
            ("word/comments.xml", &format!("<w:comments {NS}>{theirs}</w:comments>")),
            ("word/commentsExtended.xml", &ext(&state("10000009"))),
        ],
    );
    let u = sent(MARKED, &format!("{theirs}{}", comment(5, "Mal", "Nice", "10000001")), &format!("{}{}", state("10000009"), state("10000001")), &[]);
    assert!(part(&merged(&s, &u), "word/comments.xml").contains("Nice"), "control");
    let refused = |of: &[u8], change: fn(&str) -> String, save: Save| -> Vec<String> {
        let all = parts(of);
        let mut out = Vec::new();
        for (name, b) in all.iter().filter(|(_, b)| b.windows(2).any(|w| w == b"</")) {
            let odd = change(std::str::from_utf8(b).unwrap());
            let file =
                zip_of(&all.iter().map(|(n, b)| (n.as_str(), if n == name { odd.clone().into_bytes() } else { b.clone() })).collect::<Vec<_>>());
            match save(&file) {
                Err(why) => {
                    assert_eq!(why, "a part isn't readable XML", "{name}");
                    out.push(name.clone());
                }
                Ok(m) => {
                    let m = m.expect("the comment is kept").bytes;
                    assert!(part(&m, "word/comments.xml").contains("Hers") && part(&m, "word/comments.xml").contains("Nice"), "{name}");
                    // The server's part, or the sent one that was not looked at.
                    assert!(part(&m, name) == odd || part(&m, name) == part(&merged(&s, &u), name), "{name} came out changed");
                }
            }
        }
        out
    };
    for change in [broken as fn(&str) -> String, deeper] {
        assert_eq!(
            refused(&s, change, &|file| merge(file, &u, &me())),
            ["word/_rels/document.xml.rels", "word/comments.xml", "word/commentsExtended.xml", "word/document.xml"],
            "the server's file"
        );
        assert_eq!(
            refused(&u, change, &|file| merge(&s, file, &me())),
            ["word/comments.xml", "word/commentsExtended.xml", "word/document.xml"],
            "the sent file"
        );
        // The first comment of a file: the list of content types is read too.
        let first = server(PLAIN, &[("[Content_Types].xml", &change(CT))]);
        assert!(merge(&first, &u, &me()).is_err());
    }
    // Tables, a text box and content controls inside each other: a comment lands beside them.
    let by_hand = nested_by_hand("kangaroo");
    let (s, u) = (server(&format!("{PLAIN}{by_hand}"), &[]), sent(&format!("{MARKED}{by_hand}"), &comment(5, "Mal", "Nice", "10000001"), "", &[]));
    assert!(part(&merged(&s, &u), "word/document.xml").contains(&by_hand), "all of it is still there");
}
