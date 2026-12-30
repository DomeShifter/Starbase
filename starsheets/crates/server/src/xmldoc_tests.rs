//! xmldoc.rs: what it reads and leaves out, and that no other file parses XML by itself. What each place does
//! with a part it doesn't get is tested beside that place, with [`deeper`] and [`broken`].
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::path::Path;

use super::*;
use crate::photolink::tests::{product, rust_files};

/// `xml` with elements inside its last one, nested beyond any document.
pub(crate) fn deeper(xml: &str) -> String {
    let at = xml.rfind("</").unwrap();
    format!("{}{}{}{}", &xml[..at], "<x>".repeat(300), "</x>".repeat(300), &xml[at..])
}

/// `xml` without its last end tag, as in a damaged file.
pub(crate) fn broken(xml: &str) -> String {
    xml[..xml.rfind("</").unwrap()].to_string()
}

/// What goes in a document's body when somebody nests as much as they can think of: `word` in ten content
/// controls, in ten tables, in a text box, in ten tables.
pub(crate) fn nested_by_hand(word: &str) -> String {
    let tables = |inner: &str| format!("{}{inner}{}", "<w:tbl><w:tr><w:tc>".repeat(10), "<w:p/></w:tc></w:tr></w:tbl>".repeat(10));
    let controls = format!(
        "{}<w:p><w:r><w:t>{word}</w:t></w:r></w:p>{}",
        r#"<w:sdt><w:sdtPr><w:alias w:val="Part"/></w:sdtPr><w:sdtContent>"#.repeat(10),
        "</w:sdtContent></w:sdt>".repeat(10)
    );
    tables(&format!(
        r#"<w:p><w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><wp:inline xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:txbx><w:txbxContent>{}</w:txbxContent></wps:txbx></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></mc:Choice></mc:AlternateContent></w:r></w:p>"#,
        tables(&controls)
    ))
}

#[test]
fn a_part_nested_beyond_any_document_is_left_out() {
    let levels = |n: usize| format!("{}{}", "<a>".repeat(n), "</a>".repeat(n));
    assert!(parse(&levels(LIMITS.depth)).is_some());
    assert!(parse(&levels(LIMITS.depth + 1)).is_none());
    assert!(parse("<a><b/>").is_none(), "damaged");
    assert!(parse("<!DOCTYPE a><a/>").is_none(), "no document has one");
    assert!(parse_within("<a><b/><b/></a>", 10).is_some() && parse_within("<a><b/><b/></a>", 2).is_none(), "the most nodes");
}

/// A document nested by hand as far as it goes stays far below the limit.
#[test]
fn a_document_nested_by_hand_is_read() {
    let xml = crate::template_copy::tests::doc(&nested_by_hand("kangaroo"));
    let d = parse(&xml).unwrap();
    let deepest = d.descendants().map(|n| n.ancestors().filter(|a| a.is_element()).count()).max().unwrap();
    assert!((90..=LIMITS.depth / 2).contains(&deepest), "{deepest}");
}

/// `levels` elements in each other that declare `each` names of their own, with `inner` in the last.
fn declaring(levels: usize, each: usize, inner: &str) -> String {
    let names = |level: usize| (0..each).map(|i| format!(r#" xmlns:n{level}x{i}="u""#)).collect::<String>();
    let open: String = (0..levels).map(|level| format!("<a{}>", names(level))).collect();
    format!("{open}{inner}{}", "</a>".repeat(levels))
}

/// The limits also count the names in force. Only the counting: nothing here is parsed.
#[test]
fn names_in_force_are_counted() {
    let within = |xml: &str| !odd_xml(xml.as_bytes(), &LIMITS);
    // Each element that declares a name counts those in force with each other: 80 levels of 100 come to 903 million, and
    // one more declaration in there to 32 million.
    let one = r#"<b xmlns:z="u"/>"#;
    assert!(within(&declaring(80, 100, &one.repeat(2))));
    assert!(!within(&declaring(80, 100, &one.repeat(4))));
    for other in [r#"<b p:xmlns="u"/>"#, r#"<b :xmlns="u"/>"#, "<b\n\txmlns = 'u'/>"] {
        assert!(!within(&declaring(80, 100, &other.repeat(4))), "{other}");
    }
    // Each tag and attribute counts them once: 40 levels come to 119 million, and 4,000 names are in force in there.
    assert!(within(&declaring(40, 100, &"<b/>".repeat(200_000))));
    assert!(!within(&declaring(40, 100, &"<b/>".repeat(230_000))));
    assert!(within(&declaring(40, 100, &r#"<b c=""/>"#.repeat(100_000))));
    assert!(!within(&declaring(40, 100, &r#"<b c=""/>"#.repeat(115_000))));
    // What an element declares is no longer in force after it.
    let apart = declaring(1, 100, "");
    assert!(within(&format!("<r>{}</r>", apart.repeat(450))));
    assert!(within(&format!("<r>{}</r>", apart.replace("></a>", "/>").repeat(450))), "without an end tag");
}

/// A long name or address counts more, for the names in force and for the attributes of one element.
#[test]
fn long_names_in_force_count_more() {
    let within = |xml: &str| !odd_xml(xml.as_bytes(), &LIMITS);
    let attrs: String = (0..900).map(|i| format!(r#" p:a{i}="""#)).collect();
    let with = |address: usize| format!(r#"<r xmlns:p="{}">{}</r>"#, "u".repeat(address), format!("<b{attrs}/>").repeat(20));
    assert!(within(&with(200)));
    assert!(!within(&with(100_000)));
    let last = |address: usize| format!(r#"<r xmlns:p="{}"/>"#, "u".repeat(address));
    assert!(within(&last(1_000_000)), "one, however long");
}

/// Every `<` and `=` counts, wherever it stands; the biggest sheet full of the shortest cells has far fewer.
#[test]
fn tags_and_attributes_are_counted_wherever_they_stand() {
    let max = XmlLimits { marks: 1_000, ..LIMITS };
    let within = |xml: String| !odd_xml(xml.as_bytes(), &max);
    // `more`: how many there are around the repeated ones.
    for (open, mark, close, more) in [
        ("<a>", "=", "</a>", 2),
        ("<a><!--", "<", "--></a>", 3),
        ("<a><![CDATA[", "=", "]]></a>", 3),
        ("<a b='", "=", "'/>", 2),
        ("<a>", "<b/>", "</a>", 2),
    ] {
        assert!(within(format!("{open}{}{close}", mark.repeat(1_000 - more))), "{open}{mark}");
        assert!(!within(format!("{open}{}{close}", mark.repeat(1_001 - more))), "{open}{mark}");
    }
    // With room for a quarter more tags and attributes, and 15 in 100 more nodes: a cell is three, `c`, `v` and the text.
    for (cell, marks, nodes) in [(r#"<c r="A1" s="1"><v>1</v></c>"#, 6, 3), ("<c><v>1</v></c>", 4, 3)] {
        assert_eq!(cell.matches(['<', '=']).count(), marks);
        assert_eq!(parse(cell).unwrap().root().descendants().count(), nodes + 1, "and the root");
        let cells = crate::summary::MAX_BYTES as usize / cell.len();
        assert!(cells * marks * 5 / 4 < LIMITS.marks, "{cell}: {}", cells * marks);
        assert!(cells * nodes * 115 / 100 < MAX_NODES as usize, "{cell}: {}", cells * nodes);
    }
}

/// The namespaces of a Word document declared again and again, one in the other, stay far below the limit.
#[test]
fn a_document_that_repeats_its_namespaces_is_read() {
    let names: String = (0..35).map(|i| format!(r#" xmlns:n{i}="http://schemas.example.org/drawingml/2006/part{i}""#)).collect();
    let inner = format!("{}{}", format!("<n0:p{names}/>").repeat(300), r#"<n1:r n2:id="1"/>"#.repeat(10_000));
    let xml = format!("{}{inner}{}", format!("<n3:a{names}>").repeat(30), "</n3:a>".repeat(30));
    assert!(parse(&xml).is_some());
    let quarter = XmlLimits { lookups: LIMITS.lookups / 4, ..LIMITS };
    assert!(!odd_xml(xml.as_bytes(), &quarter));
}

/// Whether product code parses XML by itself, or gives the reader another name.
fn parses_itself(text: &str) -> bool {
    let code: String = product(text).split_whitespace().collect();
    let ways = ["Document::parse", "parse_with_options", "ParsingOptions", "Documentas", "roxmltreeas", "roxmltree::*"];
    code.contains("roxmltree") && ways.iter().any(|w| code.contains(w))
}

#[test]
fn xml_is_parsed_in_one_place() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    assert!(files.len() > 100, "scanned too few files: {}", files.len());
    let mut found: Vec<String> = Vec::new();
    for f in files {
        let name = f.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
        let test = name.ends_with("_tests.rs") || name.ends_with("/tests.rs");
        if !test && parses_itself(&std::fs::read_to_string(&f).unwrap()) {
            found.push(name);
        }
    }
    found.sort();
    assert_eq!(found, ["photos/sidecar.rs", "xmldoc.rs"], "parse XML with crate::xmldoc::parse (left: files that parse it)");
}

#[test]
fn the_scan_sees_every_way_to_parse() {
    for bad in [
        "let d = roxmltree::Document::parse(&t);",
        "use roxmltree::{Document, Node};\nfn a() { Document::parse(t).ok() }",
        "use roxmltree::Document;\nfn a() { t.and_then(\n    Document\n        ::parse) }",
        "use roxmltree::{Document as D, Node};",
        "use roxmltree as x;",
        "use roxmltree::*;",
        "roxmltree::Document::parse_with_options(t, o)",
    ] {
        assert!(parses_itself(bad), "{bad}");
    }
    for fine in [
        "use roxmltree::{Document, Node};\nfn a(d: &Document) { xmldoc::parse(t) }",
        "// roxmltree::Document::parse(t)",
        "let u = url::Url::parse(s);",
        "mod tests {\n    roxmltree::Document::parse(t);\n}",
    ] {
        assert!(!parses_itself(fine), "{fine}");
    }
}
