//! One-line change summaries for version history (card 151): what a save changed compared
//! with the version before it, e.g. "Edited 14 cells, added tab Summary". Worked out after
//! a version is kept (store/change_line.rs), bounded in bytes, and optional: unknown formats or anything too big give
//! no summary, and the app then shows only "Saved by X".

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};

use crate::xmldoc;

/// Most bytes read out of one file's zip parts; past this, no summary.
pub(crate) const MAX_BYTES: u64 = 32 * 1024 * 1024;

/// The parts of a zip whose names pass `want`, read whole; None if not a zip or too big.
fn parts(bytes: &[u8], want: impl Fn(&str) -> bool) -> Option<BTreeMap<String, String>> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    let mut out = BTreeMap::new();
    let mut left = MAX_BYTES;
    for i in 0..z.len() {
        let f = z.by_index(i).ok()?;
        let name = f.name().to_string();
        if !want(&name) {
            continue;
        }
        let mut s = String::new();
        f.take(left + 1).read_to_string(&mut s).ok()?;
        left = left.checked_sub(s.len() as u64)?;
        out.insert(name, s);
    }
    Some(out)
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Sentence-cases a list of changes: "Edited 3 cells, added tab X".
fn join(items: Vec<String>) -> Option<String> {
    let s = items.join(", ");
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect())
}

/// The summary of going from `old` to `new`, both files of type `ext` (".xlsx", ".docx", ".pptx").
pub fn summarize(old: &[u8], new: &[u8], ext: &str) -> Option<String> {
    if old == new {
        return None;
    }
    match ext {
        ".xlsx" => sheet(old, new),
        ".docx" => doc(old, new),
        ".pptx" => slides(old, new),
        _ => None,
    }
}

/// Tab names in a workbook, in order, with the worksheet part each one points at.
fn tabs(p: &BTreeMap<String, String>) -> Option<Vec<(String, String)>> {
    let wb = xmldoc::parse(p.get("xl/workbook.xml")?)?;
    let rels = p.get("xl/_rels/workbook.xml.rels").and_then(|r| xmldoc::parse(r));
    let target = |id: &str| -> Option<String> {
        let rels = rels.as_ref()?;
        let t = rels.descendants().find(|n| n.attribute("Id") == Some(id))?.attribute("Target")?;
        Some(if let Some(abs) = t.strip_prefix('/') { abs.to_string() } else { format!("xl/{t}") })
    };
    Some(
        wb.descendants()
            .filter(|n| n.tag_name().name() == "sheet")
            .filter_map(|n| {
                let name = n.attribute("name")?.to_string();
                let rid = n.attributes().find(|a| a.name() == "id")?.value();
                Some((name, target(rid).unwrap_or_default()))
            })
            .collect(),
    )
}

/// Each cell of a worksheet part by reference, as its XML (value, formula and style).
fn cells(xml: Option<&String>) -> BTreeMap<String, String> {
    let Some(doc) = xml.and_then(|x| xmldoc::parse(x)) else { return BTreeMap::new() };
    let src = doc.input_text();
    doc.descendants()
        .filter(|n| n.tag_name().name() == "c")
        .filter_map(|n| Some((n.attribute("r")?.to_string(), src[n.range()].to_string())))
        .collect()
}

fn sheet(old: &[u8], new: &[u8]) -> Option<String> {
    let want =
        |n: &str| n.starts_with("xl/worksheets/") || n == "xl/workbook.xml" || n == "xl/_rels/workbook.xml.rels" || n == "xl/sharedStrings.xml";
    let (a, b) = (parts(old, want)?, parts(new, want)?);
    let (ta, tb) = (tabs(&a)?, tabs(&b)?);
    let names_a: BTreeSet<&String> = ta.iter().map(|t| &t.0).collect();
    let names_b: BTreeSet<&String> = tb.iter().map(|t| &t.0).collect();
    let mut items = Vec::new();
    let mut edited = 0;
    // Shared strings are stored by index, so a cell's text is compared through them.
    let strings = |p: &BTreeMap<String, String>| -> Vec<String> {
        p.get("xl/sharedStrings.xml")
            .and_then(|x| xmldoc::parse(x))
            .map(|d| d.descendants().filter(|n| n.tag_name().name() == "si").map(|n| n.descendants().filter_map(|t| t.text()).collect()).collect())
            .unwrap_or_default()
    };
    let (sa, sb) = (strings(&a), strings(&b));
    let resolve = |xml: &str, ss: &[String]| -> String {
        if xml.contains("t=\"s\"")
            && let Some(i) = xml.split("<v>").nth(1).and_then(|v| v.split('<').next()).and_then(|v| v.parse::<usize>().ok())
        {
            return format!("{}|{}", xml.split("<v>").next().unwrap_or(""), ss.get(i).map_or("", String::as_str));
        }
        xml.to_string()
    };
    for (name, part) in &tb {
        if !names_a.contains(name) {
            continue;
        }
        let old_part = ta.iter().find(|t| &t.0 == name).map(|t| &t.1)?;
        let (ca, cb) = (cells(a.get(old_part)), cells(b.get(part)));
        let refs: BTreeSet<&String> = ca.keys().chain(cb.keys()).collect();
        edited += refs.into_iter().filter(|r| ca.get(*r).map(|x| resolve(x, &sa)) != cb.get(*r).map(|x| resolve(x, &sb))).count();
    }
    if edited > 0 {
        items.push(format!("edited {}", plural(edited, "cell", "cells")));
    }
    for (name, _) in &tb {
        if !names_a.contains(name) {
            items.push(format!("added tab {name}"));
        }
    }
    for (name, _) in &ta {
        if !names_b.contains(name) {
            items.push(format!("removed tab {name}"));
        }
    }
    join(items)
}

/// Paragraph texts of a document part (w:p), in order.
fn paragraphs(xml: Option<&String>) -> Vec<String> {
    let Some(doc) = xml.and_then(|x| xmldoc::parse(x)) else { return Vec::new() };
    doc.descendants().filter(|n| n.tag_name().name() == "p").map(|n| n.descendants().filter_map(|t| t.text()).collect()).collect()
}

fn doc(old: &[u8], new: &[u8]) -> Option<String> {
    let want = |n: &str| n == "word/document.xml";
    let (a, b) = (parts(old, want)?, parts(new, want)?);
    let (pa, pb) = (paragraphs(a.get("word/document.xml")), paragraphs(b.get("word/document.xml")));
    // Paragraphs of the new text not matched by one of the old (as a multiset), or the other way.
    let mut left: BTreeMap<&String, usize> = BTreeMap::new();
    for p in &pa {
        *left.entry(p).or_default() += 1;
    }
    let mut added = 0;
    for p in &pb {
        match left.get_mut(p) {
            Some(n) if *n > 0 => *n -= 1,
            _ => added += 1,
        }
    }
    let removed: usize = left.values().sum();
    let changed = added.max(removed);
    if changed == 0 {
        return join(vec!["changed formatting".into()]);
    }
    join(vec![format!("changed {}", plural(changed, "paragraph", "paragraphs"))])
}

fn slides(old: &[u8], new: &[u8]) -> Option<String> {
    let want = |n: &str| n.starts_with("ppt/slides/slide") && n.ends_with(".xml");
    let (a, b) = (parts(old, want)?, parts(new, want)?);
    let mut items = Vec::new();
    let changed = b.iter().filter(|(k, v)| a.get(*k).is_some_and(|o| o != *v)).count();
    let added = b.len().saturating_sub(a.len());
    let removed = a.len().saturating_sub(b.len());
    if changed > 0 {
        items.push(format!("changed {}", plural(changed, "slide", "slides")));
    }
    if added > 0 {
        items.push(format!("added {}", plural(added, "slide", "slides")));
    }
    if removed > 0 {
        items.push(format!("removed {}", plural(removed, "slide", "slides")));
    }
    join(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (n, s) in files {
            w.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(s.as_bytes()).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn book(tabs: &[(&str, &str)]) -> Vec<u8> {
        let mut sheets = String::new();
        let mut rels = String::new();
        let mut files = Vec::new();
        for (i, (name, cells)) in tabs.iter().enumerate() {
            sheets += &format!(r#"<sheet name="{name}" sheetId="{}" r:id="rId{i}"/>"#, i + 1);
            rels += &format!(r#"<Relationship Id="rId{i}" Target="worksheets/sheet{i}.xml"/>"#);
            files.push((format!("xl/worksheets/sheet{i}.xml"), format!("<worksheet><sheetData><row>{cells}</row></sheetData></worksheet>")));
        }
        let wb = format!(
            r#"<workbook xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>{sheets}</sheets></workbook>"#
        );
        let rels = format!("<Relationships>{rels}</Relationships>");
        let mut all: Vec<(&str, &str)> = vec![("xl/workbook.xml", &wb), ("xl/_rels/workbook.xml.rels", &rels)];
        all.extend(files.iter().map(|(a, b)| (a.as_str(), b.as_str())));
        zip_of(&all)
    }

    #[test]
    fn sheets_count_cells_and_tabs() {
        let a = book(&[("Data", r#"<c r="A1"><v>1</v></c><c r="B1"><v>2</v></c>"#)]);
        let b = book(&[("Data", r#"<c r="A1"><v>5</v></c><c r="B1"><v>2</v></c><c r="C1"><v>3</v></c>"#), ("Summary", "")]);
        assert_eq!(summarize(&a, &b, ".xlsx").as_deref(), Some("Edited 2 cells, added tab Summary"));
        assert_eq!(summarize(&b, &a, ".xlsx").as_deref(), Some("Edited 2 cells, removed tab Summary"));
        let c = book(&[("Data", r#"<c r="A1"><v>1</v></c><c r="B1"><v>3</v></c>"#)]);
        assert_eq!(summarize(&a, &c, ".xlsx").as_deref(), Some("Edited 1 cell"));
        assert_eq!(summarize(&a, &a, ".xlsx"), None);
    }

    #[test]
    fn docs_and_slides() {
        let d = |ps: &str| zip_of(&[("word/document.xml", &format!("<document><body>{ps}</body></document>"))]);
        let a = d("<p><t>One</t></p><p><t>Two</t></p>");
        let b = d("<p><t>One</t></p><p><t>Too</t></p><p><t>Three</t></p>");
        assert_eq!(summarize(&a, &b, ".docx").as_deref(), Some("Changed 2 paragraphs"));
        let s = |n: &[&str]| {
            let names: Vec<String> = (1..=n.len()).map(|i| format!("ppt/slides/slide{i}.xml")).collect();
            zip_of(&names.iter().zip(n).map(|(a, b)| (a.as_str(), *b)).collect::<Vec<_>>())
        };
        assert_eq!(summarize(&s(&["a", "b"]), &s(&["a", "c", "d"]), ".pptx").as_deref(), Some("Changed 1 slide, added 1 slide"));
        assert_eq!(summarize(b"x", b"y", ".txt"), None, "other formats: no summary");
        assert_eq!(summarize(b"not a zip", b"neither", ".xlsx"), None);
    }

    /// A part nested beyond any document gives the line a damaged one gives; one nested by hand is compared.
    #[test]
    fn a_part_nested_beyond_any_document_is_met_as_a_damaged_one() {
        use crate::xmldoc::tests::{broken, deeper, nested_by_hand};
        let cell = |v: u8| format!(r#"<c r="A1"><v>{v}</v></c>"#);
        let (old, new) = (book(&[("Data", &cell(1))]), book(&[("Data", &cell(2))]));
        let with = |name: &str, change: fn(&str) -> String| {
            let all: Vec<(String, String)> =
                parts(&new, |_| true).unwrap().into_iter().map(|(n, t)| (n.clone(), if n == name { change(&t) } else { t })).collect();
            zip_of(&all.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect::<Vec<_>>())
        };
        assert_eq!(summarize(&old, &new, ".xlsx").as_deref(), Some("Edited 1 cell"), "control");
        for name in ["xl/workbook.xml", "xl/_rels/workbook.xml.rels", "xl/worksheets/sheet0.xml"] {
            assert_eq!(summarize(&old, &with(name, deeper), ".xlsx"), summarize(&old, &with(name, broken), ".xlsx"), "{name}");
        }
        assert_eq!(summarize(&old, &with("xl/workbook.xml", deeper), ".xlsx"), None);
        let d = |xml: &str| zip_of(&[("word/document.xml", xml)]);
        let text = |word: &str| crate::template_copy::tests::doc(&nested_by_hand(word));
        let old = d(&text("One"));
        assert_eq!(
            summarize(&old, &d(&text("Two")), ".docx").as_deref(),
            Some("Changed 2 paragraphs"),
            "the one with the text box, and the one in it"
        );
        assert_eq!(summarize(&old, &d(&deeper(&text("Two"))), ".docx"), summarize(&old, &d(&broken(&text("Two"))), ".docx"));
    }
}
