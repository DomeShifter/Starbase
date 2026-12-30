//! template_copy.rs: the copy has no comments and a fresh author and dates; everything else is the same bytes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use super::*;
use crate::docx_comments::tests::{NS, part, parts, zip_of};

const NOW: &str = "2026-12-26T10:00:00Z";
const MAIN: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
const TEMPLATE: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml";
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn rels(list: &[(&str, &str)]) -> String {
    let each: String = list
        .iter()
        .enumerate()
        .map(|(i, (ty, to))| {
            let ty = if ty.starts_with("http") { ty.to_string() } else { format!("{OFFICE}/{ty}") };
            let mode = if to.starts_with("http") { r#" TargetMode="External""# } else { "" };
            format!(r#"<Relationship Id="rId{i}" Type="{ty}" Target="{to}"{mode}/>"#)
        })
        .collect();
    format!(r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{each}</Relationships>"#)
}

fn root_rels() -> String {
    rels(&[
        ("officeDocument", "word/document.xml"),
        ("http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties", "docProps/core.xml"),
    ])
}

fn types(main: &str) -> String {
    let over = |part: &str, ty: &str| format!(r#"<Override PartName="{part}" ContentType="{ty}"/>"#);
    format!(
        r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/>{}{}{}</Types>"#,
        over("/word/document.xml", main),
        over("/word/comments.xml", "application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"),
        over("/word/people.xml", "application/vnd.openxmlformats-officedocument.wordprocessingml.people+xml"),
    )
}

/// The text a person sees: a comment on "world" (with a reply's marks), and one in a footnote.
const BODY: &str = r#"<w:p><w:r><w:t xml:space="preserve">Hello </w:t></w:r><w:commentRangeStart w:id="5"/><w:commentRangeStart w:id="6"/><w:r><w:t>world</w:t></w:r><w:commentRangeEnd w:id="5"/><w:r><w:rPr><w:rStyle w:val="CommentReference"/></w:rPr><w:commentReference w:id="5"/></w:r><w:commentRangeEnd w:id="6"/><w:r><w:t>!</w:t><w:commentReference w:id="6"/></w:r></w:p>"#;
const BODY_CLEAN: &str = r#"<w:p><w:r><w:t xml:space="preserve">Hello </w:t></w:r><w:r><w:t>world</w:t></w:r><w:r><w:t>!</w:t></w:r></w:p>"#;
const NOTE: &str = r#"<w:footnote w:id="2"><w:p><w:commentRangeStart w:id="7"/><w:r><w:t>A note</w:t></w:r><w:commentRangeEnd w:id="7"/><w:r><w:commentReference w:id="7"/></w:r></w:p></w:footnote>"#;

pub(crate) fn doc(body: &str) -> String {
    format!(r#"<?xml version="1.0"?><w:document {NS}><w:body>{body}</w:body></w:document>"#)
}

/// A whole Word file with everything the copy has to deal with; `change` replaces, adds or (with "") removes parts.
pub(crate) fn file(change: &[(&str, &str)]) -> Vec<u8> {
    let doc_rels = rels(&[
        ("styles", "styles.xml"),
        ("settings", "settings.xml"),
        ("footnotes", "footnotes.xml"),
        ("header", "header1.xml"),
        ("comments", "comments.xml"),
        ("http://schemas.microsoft.com/office/2011/relationships/commentsExtended", "commentsExtended.xml"),
        ("http://schemas.microsoft.com/office/2016/09/relationships/commentsIds", "commentsIds.xml"),
        ("http://schemas.microsoft.com/office/2018/08/relationships/commentsExtensible", "commentsExtensible.xml"),
        ("http://schemas.microsoft.com/office/2011/relationships/people", "people.xml"),
        ("image", "media/both.png"),
        ("hyperlink", "https://example.org/"),
    ]);
    let com_rels = rels(&[("image", "media/only.png"), ("image", "media/both.png"), ("hyperlink", "https://example.net/")]);
    let mut all: Vec<(String, String)> = [
        ("[Content_Types].xml", types(MAIN)),
        ("_rels/.rels", root_rels()),
        ("word/_rels/document.xml.rels", doc_rels),
        ("word/_rels/comments.xml.rels", com_rels),
        ("word/document.xml", doc(BODY)),
        ("word/styles.xml", format!("<w:styles {NS}><!-- kept -->  </w:styles>")),
        ("word/settings.xml", format!(r#"<w:settings {NS}><w:zoom w:percent="90"/><w:trackRevisions/><w:evenAndOddHeaders/></w:settings>"#)),
        ("word/footnotes.xml", format!("<w:footnotes {NS}>{NOTE}</w:footnotes>")),
        ("word/header1.xml", format!("<w:hdr {NS}><w:p><w:r><w:t>Club</w:t></w:r></w:p></w:hdr>")),
        ("word/comments.xml", format!(r#"<w:comments {NS}><w:comment w:id="5" w:author="Bob"><w:p><w:r><w:t>SECRETWORDS</w:t></w:r></w:p></w:comment></w:comments>"#)),
        ("word/commentsExtended.xml", "<x>SECRETWORDS</x>".into()),
        ("word/commentsIds.xml", "<x>SECRETWORDS</x>".into()),
        ("word/commentsExtensible.xml", "<x>SECRETWORDS</x>".into()),
        ("word/people.xml", "<x>SECRETWORDS Bob</x>".into()),
        ("word/media/only.png", "SECRETWORDS picture".into()),
        ("word/media/both.png", "a picture of the text too".into()),
        (
            "docProps/core.xml",
            r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>Plan</dc:title><dc:creator>Old Author</dc:creator><cp:lastModifiedBy>Old Editor</cp:lastModifiedBy><dcterms:created xsi:type="dcterms:W3CDTF">2001-01-01T00:00:00Z</dcterms:created><dcterms:modified xsi:type="dcterms:W3CDTF">2002-02-02T00:00:00Z</dcterms:modified></cp:coreProperties>"#.into(),
        ),
    ]
    .map(|(n, t)| (n.to_string(), t))
    .to_vec();
    for (name, t) in change {
        all.retain(|(n, _)| n != name);
        if !t.is_empty() {
            all.push((name.to_string(), t.to_string()));
        }
    }
    let list: Vec<(&str, Vec<u8>)> = all.iter().map(|(n, t)| (n.as_str(), t.clone().into_bytes())).collect();
    zip_of(&list)
}

fn made(bytes: &[u8], as_template: bool) -> Vec<u8> {
    make(bytes, "Ann <Lee>", NOW, as_template).expect("a copy")
}

#[test]
fn comments_go_with_everything_only_they_use() {
    let out = made(&file(&[]), true);
    let all = parts(&out);
    for gone in [
        "comments.xml",
        "commentsExtended.xml",
        "commentsIds.xml",
        "commentsExtensible.xml",
        "people.xml",
        "media/only.png",
        "_rels/comments.xml.rels",
    ] {
        assert!(!all.contains_key(&format!("word/{gone}")), "{gone} stayed");
    }
    for (name, b) in &all {
        assert!(!String::from_utf8_lossy(b).contains("SECRETWORDS"), "a comment's words are still in {name}");
    }
    assert_eq!(part(&out, "word/document.xml"), doc(BODY_CLEAN), "only the marks go; a run that holds text stays");
    let notes = part(&out, "word/footnotes.xml");
    assert!(notes.contains("A note") && !notes.contains("comment"), "{notes}");
    // Nothing points to a part that is no longer there.
    let (r, t) = (part(&out, "word/_rels/document.xml.rels"), part(&out, "[Content_Types].xml"));
    assert!(!r.contains("omments") && !r.contains("people") && r.contains("styles.xml") && r.contains("https://example.org/"), "{r}");
    assert!(!t.contains("omments") && !t.contains("people") && t.contains("image/png"), "{t}");
}

#[test]
fn every_other_part_is_the_same_bytes() {
    let before = file(&[]);
    let out = made(&before, true);
    let (a, b) = (parts(&before), parts(&out));
    for same in ["word/styles.xml", "word/header1.xml", "word/media/both.png"] {
        assert_eq!(a[same], b[same], "{same}");
    }
    assert!(b.keys().all(|n| a.contains_key(n)), "nothing is added");
    // A file without comments and tracking: only who and when, and what kind it is.
    let plain = file(&[
        ("word/document.xml", &doc("<w:p/>")),
        ("word/footnotes.xml", &format!("<w:footnotes {NS}/>")),
        ("word/settings.xml", &format!("<w:settings {NS}/>")),
        ("word/_rels/document.xml.rels", &rels(&[("styles", "styles.xml"), ("settings", "settings.xml")])),
        ("[Content_Types].xml", &types(MAIN).replace("comments", "other").replace("people", "other2")),
    ]);
    let (a, b) = (parts(&plain), parts(&made(&plain, false)));
    let changed: Vec<&String> = a.iter().filter(|(n, v)| b.get(*n) != Some(v)).map(|(n, _)| n).collect();
    assert_eq!(changed, ["docProps/core.xml"]);
}

#[test]
fn author_dates_and_tracking_are_fresh() {
    let out = made(&file(&[]), false);
    let core = part(&out, "docProps/core.xml");
    let d = parse(&core).unwrap();
    let all = |name: &str| d.descendants().filter(|n| n.tag_name().name() == name).map(|n| n.text().unwrap_or("").to_string()).collect::<Vec<_>>();
    assert_eq!((all("creator"), all("lastModifiedBy")), (vec!["Ann <Lee>".to_string()], vec!["Ann <Lee>".to_string()]));
    assert_eq!((all("created"), all("modified"), all("title")), (vec![NOW.to_string()], vec![NOW.to_string()], vec!["Plan".to_string()]));
    let s = part(&out, "word/settings.xml");
    assert!(!s.contains("trackRevisions") && s.contains("zoom") && s.contains("evenAndOddHeaders"), "{s}");
    // Fields that aren't there are added, also to an empty list of properties.
    for empty in [
        r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties"/>"#,
        r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties"></cp:coreProperties>"#,
    ] {
        let core = part(&made(&file(&[("docProps/core.xml", empty)]), false), "docProps/core.xml");
        let d = parse(&core).unwrap();
        assert_eq!(d.root_element().children().filter(|n| n.is_element()).count(), 4, "{core}");
        assert!(core.contains("Ann &lt;Lee&gt;") && core.contains(NOW), "{core}");
    }
    // No properties at all: left so.
    let none = file(&[("docProps/core.xml", ""), ("_rels/.rels", &rels(&[("officeDocument", "word/document.xml")]))]);
    assert!(!parts(&made(&none, true)).contains_key("docProps/core.xml"));
}

#[test]
fn the_content_type_fits_the_ending_both_ways() {
    let t = made(&file(&[]), true);
    assert!(part(&t, "[Content_Types].xml").contains(TEMPLATE) && !part(&t, "[Content_Types].xml").contains(MAIN));
    let d = made(&t, false);
    assert!(part(&d, "[Content_Types].xml").contains(MAIN) && !part(&d, "[Content_Types].xml").contains(TEMPLATE));
    // Named only by its ending, as Microsoft's own library writes it.
    let by_ending = format!(
        r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="{MAIN}"/></Types>"#
    );
    let types = part(&made(&file(&[("[Content_Types].xml", &by_ending)]), true), "[Content_Types].xml");
    assert!(types.contains(&format!(r#"PartName="/word/document.xml" ContentType="{TEMPLATE}""#)), "{types}");
    // A macro file under this ending would not open in Word.
    let macros = types_of_macro();
    assert_eq!(make(&file(&[("[Content_Types].xml", &macros)]), "Ann", NOW, true), Err(No::Damaged));
}

fn types_of_macro() -> String {
    types("application/vnd.ms-word.document.macroEnabled.main+xml")
}

#[test]
fn open_suggestions_are_refused_wherever_they_are() {
    let who = r#"w:id="9" w:author="Bob""#;
    for s in [
        format!("<w:p><w:ins {who}><w:r><w:t>x</w:t></w:r></w:ins></w:p>"),
        format!("<w:p><w:del {who}><w:r><w:delText>x</w:delText></w:r></w:del></w:p>"),
        format!("<w:p><w:moveFrom {who}/></w:p>"),
        format!("<w:p><w:moveTo {who}/></w:p>"),
        format!("<w:tbl><w:tr><w:tc><w:tcPr><w:cellIns {who}/></w:tcPr><w:p/></w:tc></w:tr></w:tbl>"),
        format!("<w:tbl><w:tr><w:tc><w:tcPr><w:cellDel {who}/></w:tcPr><w:p/></w:tc></w:tr></w:tbl>"),
        format!("<w:tbl><w:tr><w:tc><w:tcPr><w:cellMerge {who}/></w:tcPr><w:p/></w:tc></w:tr></w:tbl>"),
        format!("<w:p><w:r><w:rPr><w:rPrChange {who}><w:rPr/></w:rPrChange></w:rPr></w:r></w:p>"),
        format!("<w:p><w:pPr><w:pPrChange {who}><w:pPr/></w:pPrChange></w:pPr></w:p>"),
        format!("<w:tbl><w:tblGrid><w:tblGridChange {who}/></w:tblGrid></w:tbl>"),
        format!("<w:p><w:pPr><w:numPr><w:numberingChange {who}/></w:numPr></w:pPr></w:p>"),
    ] {
        let f = file(&[("word/document.xml", &doc(&s))]);
        assert_eq!(make(&f, "Ann", NOW, true), Err(No::Suggestions), "{s}");
        assert_eq!(make(&f, "Ann", NOW, false), Err(No::Suggestions), "at use: {s}");
    }
    let ins = format!("<w:p><w:ins {who}><w:r><w:t>x</w:t></w:r></w:ins></w:p>");
    let note = format!("<w:footnotes {NS}><w:footnote w:id=\"2\">{ins}</w:footnote></w:footnotes>");
    assert_eq!(make(&file(&[("word/footnotes.xml", &note)]), "Ann", NOW, true), Err(No::Suggestions), "in a note");
    let head = format!("<w:hdr {NS}>{ins}</w:hdr>");
    assert_eq!(make(&file(&[("word/header1.xml", &head)]), "Ann", NOW, true), Err(No::Suggestions), "in a header");
    // Words that only look alike are no suggestion.
    assert!(make(&file(&[("word/document.xml", &doc("<w:p><w:r><w:t>ins del moveTo</w:t></w:r></w:p>"))]), "Ann", NOW, true).is_ok());
}

#[test]
fn signed_locked_and_damaged_files_are_refused() {
    assert_eq!(make(&file(&[("_xmlsignatures/sig1.xml", "<s/>")]), "Ann", NOW, true), Err(No::Signed));
    // A file with a password is not a zip but an OLE file.
    let mut ole = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    ole.resize(4096, 0);
    let half = file(&[]);
    for bad in [ole, Vec::new(), b"just text".to_vec(), half[..half.len() / 2].to_vec()] {
        assert_eq!(make(&bad, "Ann", NOW, true), Err(No::Damaged));
    }
    for (what, change) in [
        ("no main text part", vec![("word/document.xml", "")]),
        ("nothing says which part is the text", vec![("_rels/.rels", "")]),
        ("comments that can't be found", vec![("word/comments.xml", "")]),
        ("unreadable text", vec![("word/document.xml", "<w:document")]),
        ("no list of content types", vec![("[Content_Types].xml", "")]),
    ] {
        assert_eq!(make(&file(&change), "Ann", NOW, true), Err(No::Damaged), "{what}");
    }
    let twisted = rels(&[("comments", "document.xml")]);
    assert_eq!(
        make(&file(&[("word/_rels/document.xml.rels", &twisted)]), "Ann", NOW, true),
        Err(No::Damaged),
        "the text itself named as the comments"
    );
}

#[test]
fn the_same_file_twice_is_a_template_and_back_with_the_same_text() {
    let t = made(&file(&[]), true);
    let d = made(&t, false);
    assert_eq!(part(&t, "word/document.xml"), part(&d, "word/document.xml"));
}

/// Room for the ordinary file of these tests, and for little more.
const ROOM: u64 = 40_000;

fn within(change: &[(&str, &str)]) -> Result<(), No> {
    make_within(&file(change), "Ann", NOW, true, ROOM).map(drop)
}

/// One limit for all the text that is read, whichever parts it is in.
#[test]
fn one_limit_for_all_the_text_of_a_document() {
    assert!(within(&[]).is_ok(), "an ordinary file fits");
    let pad = |n: usize| " ".repeat(n);
    // Each of these parts fits by itself.
    let padded = rels(&[]) + &pad(3_000);
    let names: Vec<String> = (0..30).map(|i| format!("word/_rels/other{i}.xml.rels")).collect();
    let many: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), padded.as_str())).collect();
    assert!(within(&many[..3]).is_ok(), "a few more parts are fine");
    assert_eq!(within(&many), Err(No::TooLarge), "many relations files");

    let names: Vec<String> = (0..30).map(|i| format!("header{i}.xml")).collect();
    let list: Vec<(&str, &str)> = names.iter().map(|n| ("header", n.as_str())).collect();
    let doc_rels = rels(&list);
    let head = format!("<w:hdr {NS}/>{}", pad(3_000));
    let paths: Vec<String> = names.iter().map(|n| format!("word/{n}")).collect();
    let mut many: Vec<(&str, &str)> = paths.iter().map(|n| (n.as_str(), head.as_str())).collect();
    many.push(("word/_rels/document.xml.rels", &doc_rels));
    many.push(("word/comments.xml", ""));
    assert_eq!(within(&many), Err(No::TooLarge), "many headers");

    for one in ["word/document.xml", "word/settings.xml", "docProps/core.xml", "[Content_Types].xml"] {
        let long = match one {
            "[Content_Types].xml" => types(MAIN),
            "docProps/core.xml" => "<x/>".into(),
            _ => doc(""),
        } + &pad(ROOM as usize);
        assert_eq!(within(&[(one, &long)]), Err(No::TooLarge), "{one}");
    }
    // Parts that go over as they are don't count: pictures, styles.
    let picture = pad(3 * ROOM as usize);
    assert!(within(&[("word/media/both.png", &picture), ("word/styles.xml", &picture)]).is_ok());
}

/// The size a file gives for a part is only what it says.
#[test]
fn the_limit_counts_what_is_read_not_what_the_file_claims() {
    let mut f = file(&[("word/document.xml", &(doc("") + &" ".repeat(2 * ROOM as usize)))]);
    let name = b"word/document.xml";
    let mut changed = 0;
    // The two places that name the part: before its data (size at 22), and in the list at the end (24).
    for (mark, size, at) in [(b"PK\x03\x04", 22, 30), (b"PK\x01\x02", 24, 46)] {
        for i in 0..f.len().saturating_sub(at + name.len()) {
            if f[i..].starts_with(mark) && f[i + at..].starts_with(name) {
                f[i + size..i + size + 4].copy_from_slice(&100u32.to_le_bytes());
                changed += 1;
            }
        }
    }
    assert_eq!(changed, 2);
    assert_eq!(make_within(&f, "Ann", NOW, true, ROOM).map(drop), Err(No::TooLarge));
}

/// A long name counts each time it is used.
#[test]
fn names_of_parts_count_too() {
    let dir = "d".repeat(2_000);
    let (part, own) = (format!("{dir}/a.xml"), format!("{dir}/_rels/a.xml.rels"));
    let list = rels(&vec![("x", "a.xml"); 100]);
    assert_eq!(within(&[(&part, "<x/>"), (&own, &list)]), Err(No::TooLarge));
}

/// Capital letters in the list of content types make no other part of it.
#[test]
fn the_list_of_content_types_loses_the_comments_whatever_their_case() {
    let odd = types(MAIN).replace("/word/comments.xml", "/Word/Comments.XML");
    let out = part(&made(&file(&[("[Content_Types].xml", &odd)]), true), "[Content_Types].xml");
    assert!(!out.contains("Comments.XML") && !out.contains("people"), "{out}");
    let gone = BTreeSet::from(["word/Comments.xml".to_string()]);
    let out = fresh_types(&types(MAIN), "word/document.xml", true, &gone).unwrap_or_default();
    assert!(!out.contains("comments.xml") && out.contains("people"), "the part's own name has the capital: {out}");
}

/// A part nested beyond any document is met as a damaged one: no copy is made of what has to be read, and a
/// part that isn't read goes over as it is. Never a copy with less in it.
#[test]
fn a_part_nested_beyond_any_document_is_met_as_a_damaged_one() {
    use crate::xmldoc::tests::{broken, deeper, nested_by_hand};
    let all = parts(&file(&[]));
    let xml: Vec<&String> = all.iter().filter(|(_, b)| b.starts_with(b"<")).map(|(n, _)| n).collect();
    let refused = |change: fn(&str) -> String| -> Vec<&str> {
        let mut out = Vec::new();
        for name in &xml {
            let odd = change(std::str::from_utf8(&all[*name]).unwrap());
            match make(&file(&[(name.as_str(), &odd)]), "Ann", NOW, true) {
                Err(why) => {
                    assert_eq!(why, No::Damaged, "{name}");
                    out.push(name.as_str());
                }
                Ok(copy) => assert!([String::new(), odd].contains(&part(&copy, name)), "{name} came out changed"),
            }
        }
        out
    };
    let read = [
        "[Content_Types].xml",
        "_rels/.rels",
        "docProps/core.xml",
        "word/_rels/comments.xml.rels",
        "word/_rels/document.xml.rels",
        "word/document.xml",
        "word/footnotes.xml",
        "word/header1.xml",
        "word/settings.xml",
    ];
    assert_eq!(refused(broken), read);
    assert_eq!(refused(deeper), read);
    let by_hand = doc(&nested_by_hand("kangaroo"));
    let marked = by_hand.replace("<w:r><w:t>", r#"<w:commentRangeStart w:id="5"/><w:r><w:t>"#);
    assert_ne!(marked, by_hand);
    assert_eq!(part(&made(&file(&[("word/document.xml", &marked)]), true), "word/document.xml"), by_hand, "only the mark goes");
}
