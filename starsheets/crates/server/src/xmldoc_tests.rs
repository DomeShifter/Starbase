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
