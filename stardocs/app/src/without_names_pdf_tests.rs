//! Card 628: the PDF without names. The file with a made-up name in every place goes to PDF, and every object of the
//! result is searched, also what is packed, with the text its pages show. `Zq…` must be gone.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, reason = "tests")]

use super::tests::{opened, unreadable};
use super::*;
use serde_json::json;

/// A picture of 4 by 2 dots.
const JPEG: &[u8] = b"\xff\xd8\xff\xe0\x00\x10\x4a\x46\x49\x46\x00\x01\x01\x00\x00\x01\x00\x01\x00\x00\xff\xdb\x00\x43\x00\x50\x37\x3c\x46\x3c\x32\x50\x46\x41\x46\x5a\x55\x50\x5f\x78\xc8\x82\x78\x6e\x6e\x78\xf5\xaf\xb9\x91\xc8\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xdb\x00\x43\x01\x55\x5a\x5a\x78\x69\x78\xeb\x82\x82\xeb\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xc0\x00\x11\x08\x00\x02\x00\x04\x03\x01\x22\x00\x02\x11\x01\x03\x11\x01\xff\xc4\x00\x15\x00\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x03\xff\xc4\x00\x14\x10\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xff\xc4\x00\x15\x01\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x04\xff\xc4\x00\x14\x11\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xff\xda\x00\x0c\x03\x01\x00\x02\x11\x03\x11\x00\x3f\x00\x90\x00\xa1\xff\xd9";

/// Names that an ordinary PDF brings along: the search would find them.
const IN_AN_ORDINARY_ONE: &str = "ZqCreator ZqDescription ZqShownAuthor ZqShownSaver ZqShownCompany ZqShownManager ZqShownUser ZqShownHead";
const BESIDE_THE_PAGE: &str = "ZqComment ZqReply";
/// What stays: the window tells to check it ...
const STAYS: &str = "KxTitle KxKeyword KxBody KxInserted KxHeader KxFooter KxNote KxPropertyText KxLink KxBookmark KxAltText KxInside KxProject";
/// ... and what no PDF has: the window doesn't speak of it.
const NOT_IN_A_PDF: &str = "KxHidden KxStyle KxField KxTableTitle KxTableText";

/// What stands on a page, as somebody who copies it gets it.
fn page_text(pdf: &[u8]) -> String {
    use hayro_interpret::font::Glyph;
    use hayro_interpret::{
        BlendMode, ClipPath, Context, Device, GlyphDrawMode, Image, InterpreterCache, InterpreterSettings, Paint, PathDrawMode, SoftMask,
        interpret_page,
    };
    struct Text(String);
    impl Device<'_> for Text {
        fn set_soft_mask(&mut self, _: Option<SoftMask<'_>>) {}
        fn set_blend_mode(&mut self, _: BlendMode) {}
        fn draw_path(&mut self, _: &kurbo::BezPath, _: kurbo::Affine, _: &Paint<'_>, _: &PathDrawMode) {}
        fn push_clip_path(&mut self, _: &ClipPath) {}
        fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'_>>, _: BlendMode) {}
        fn draw_glyph(&mut self, g: &Glyph<'_>, _: kurbo::Affine, _: kurbo::Affine, _: &Paint<'_>, mode: &GlyphDrawMode) {
            if matches!(mode, GlyphDrawMode::Stroke(_)) {
                return;
            }
            match g.as_unicode() {
                Some(hayro_cmap::BfString::Char(c)) => self.0.push(c),
                Some(hayro_cmap::BfString::String(s)) => self.0.push_str(&s),
                None => self.0.push('\u{FFFD}'),
            }
        }
        fn draw_image(&mut self, _: Image<'_, '_>, _: kurbo::Affine) {}
        fn pop_clip_path(&mut self) {}
        fn pop_transparency_group(&mut self) {}
    }
    let pdf = hayro_syntax::Pdf::new(pdf.to_vec()).expect("a PDF");
    let cache = InterpreterCache::new();
    let mut out = Text(String::new());
    for page in pdf.pages().iter() {
        let mut ctx = Context::new(kurbo::Affine::IDENTITY, kurbo::Rect::new(0.0, 0.0, 1.0, 1.0), &cache, pdf.xref(), InterpreterSettings::default());
        interpret_page(page, &mut ctx, &mut out);
        out.0.push('\n');
    }
    out.0
}

/// All there is in a PDF: the bytes as they stand but for what is packed, every packed part unpacked, strings in UTF-16
/// and in hexadecimal as letters, and the text of the pages.
pub(crate) fn all_of(pdf: &[u8]) -> Vec<(String, String)> {
    let mut out = vec![("page text".to_owned(), page_text(pdf))];
    out.extend(unpacked(pdf));
    out
}

fn unpacked(pdf: &[u8]) -> Vec<(String, String)> {
    let find = |from: usize, what: &[u8]| pdf[from..].windows(what.len()).position(|w| w == what).map(|i| from + i);
    let (mut parts, mut open, mut shown) = (Vec::new(), Vec::new(), 0);
    let mut at = 0;
    while let Some(start) = find(at, b"stream") {
        let data = start + 6 + pdf[start + 6..].iter().take_while(|b| matches!(b, b'\r' | b'\n')).count();
        let end = find(data, b"endstream").expect("a part has an end");
        let head = String::from_utf8_lossy(&pdf[pdf[..start].windows(4).rposition(|w| w == b" obj").unwrap()..start]).into_owned();
        if head.contains("FlateDecode") {
            open.extend(&pdf[shown..data]);
            shown = end;
            let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&pdf[data..end]).expect("a part that can be unpacked");
            parts.push((format!("part at {start}{}", if head.contains("XObject") { " (picture)" } else { "" }), raw));
        }
        at = end + 9;
    }
    open.extend(&pdf[shown..]);
    parts.insert(0, ("bytes".to_owned(), open));
    let mut out = Vec::new();
    for (name, raw) in parts {
        let hex = |s: &[u8]| -> Option<Vec<u8>> { s.chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect() };
        let mut letters: Vec<u8> = raw.iter().copied().filter(|b| *b != 0).collect();
        for s in raw.split(|b| *b == b'<').filter_map(|s| s.split(|b| *b == b'>').next()) {
            letters.push(b'\n');
            letters.extend(hex(s).unwrap_or_default().into_iter().filter(|b| *b != 0));
        }
        out.push((name, String::from_utf8_lossy(&letters).into_owned()));
    }
    out
}

/// The file's own number, twice in the trailer and again in its properties: a checksum in base64 over the whole file,
/// the time included, so its letters differ from second to second. Only what has exactly that form counts as one.
fn file_numbers(all: &[(String, String)]) -> Vec<&str> {
    let form = |n: &&str| {
        n.len() == 24 && n.strip_suffix("==").is_some_and(|n| n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/')))
    };
    let trailers = all.iter().filter_map(|(_, text)| text.rsplit_once("/ID")?.1.split_once(']'));
    trailers.flat_map(|(ids, _)| ids.split(['(', ')'])).filter(form).collect()
}

/// Every made-up name in it. (Two letters by themselves also come up in a font's tag; the file's number, where a whole
/// "name" comes up in about one file of two hundred, is left out.)
pub(crate) fn names_in(all: &[(String, String)]) -> Vec<String> {
    let numbers = file_numbers(all);
    let mut found = Vec::new();
    for (place, text) in all {
        let text = numbers.iter().fold(text.clone(), |text, number| text.replace(number, " "));
        for (i, _) in text.match_indices("Zq").chain(text.match_indices("zq")) {
            let word: String = text[i..].chars().take_while(char::is_ascii_alphabetic).collect();
            if word.len() > 4 {
                found.push(format!("{word} in {place}"));
            }
        }
    }
    found
}

/// The number that the PDF library gives a file is made of letters by chance: a name's first letters can be among them.
#[test]
fn a_file_s_own_number_is_not_taken_for_a_name() {
    let pdf = pdf_without_names(&Document::from_text("Tea"), &options(false)).unwrap();
    let mut all = all_of(&pdf);
    let bytes = all.iter().find(|(n, _)| n == "bytes").unwrap().1.clone();
    let number = bytes.rsplit_once("/ID").unwrap().1.split(['(', ')']).nth(1).unwrap().to_owned();
    assert!(number.len() == 24 && number.ends_with("=="), "{number}");
    assert!(all.iter().map(|(_, text)| text.matches(&number).count()).sum::<usize>() >= 4, "twice in the trailer, and in the properties");
    for (_, text) in &mut all {
        *text = text.replace(&number, "a7ZqKmtRwx/9pLzqBvHsEg==");
    }
    assert_eq!(names_in(&all), Vec::<String>::new());
    // A name beside it is still found, and so is one that stands where the number does.
    for (from, to) in [("/ID", "ZqBeside /ID"), ("a7ZqKmtRwx/9pLzqBvHsEg==", "ZqInstead")] {
        let named: Vec<_> = all.iter().map(|(n, text)| (n.clone(), text.replace(from, to))).collect();
        assert!(names_in(&named).iter().any(|f| f.starts_with("ZqBeside") || f.starts_with("ZqInstead")), "{to}");
    }
}

fn places(all: &[(String, String)], word: &str) -> Vec<String> {
    all.iter().filter(|(_, t)| t.contains(word)).map(|(n, _)| n.clone()).collect()
}

/// The document full of names. Without a subject: a PDF then takes the description. A photo with something inside.
fn full() -> Document {
    let mut d = opened();
    d.core.subject.clear();
    let inside = [&JPEG[..2], b"\xFF\xFE\0\x0AKxInside", &JPEG[2..]].concat();
    let photo = d.media.iter().find(|(name, _)| name.contains("zqphoto")).unwrap().0.clone();
    d.media.insert(photo, std::sync::Arc::new(inside));
    d
}

fn options(markup: bool) -> ExportOptions {
    ExportOptions { markup, comments: markup, ..Default::default() }
}

fn plain_pdf(doc: &Document, markup: bool) -> Vec<u8> {
    io::save_bytes_with("a.pdf", doc, None, &options(markup)).unwrap()
}

#[test]
fn no_name_is_left_in_any_object_and_what_the_window_tells_stays() {
    for markup in [false, true] {
        let before = all_of(&plain_pdf(&full(), markup));
        for word in IN_AN_ORDINARY_ONE.split_whitespace().chain(BESIDE_THE_PAGE.split_whitespace().filter(|_| markup)) {
            assert!(!places(&before, word).is_empty(), "the search finds {word} in an ordinary PDF");
        }
        let after = all_of(&pdf_without_names(&full(), &options(markup)).unwrap());
        assert_eq!(names_in(&after), Vec::<String>::new(), "markup {markup}");
        for word in STAYS.split_whitespace() {
            assert!(!places(&after, word).is_empty(), "{word}, markup {markup}");
        }
        for word in NOT_IN_A_PDF.split_whitespace() {
            assert_eq!(places(&after, word), Vec::<String>::new(), "{word}, markup {markup}");
        }
        assert_eq!(places(&after, "KxCommentWords").is_empty(), !markup, "comments are there when Print shows them");
        assert_eq!(after[0].1.contains("gone"), markup, "and so is what a suggestion takes away");
    }
}

/// The search itself: it reads packed parts, both kinds of letters, and the text on a page.
#[test]
fn the_search_finds_a_name_wherever_it_is() {
    let mut d = Document::from_text("ZqPage");
    d.core.title = "Zq\u{142}Title".into();
    let mut all = all_of(&plain_pdf(&d, false));
    assert!(all[0].1.contains("ZqPage"));
    assert!(places(&all, "Title").iter().any(|p| p == "bytes"), "a title in UTF-16");
    assert!(all.len() > 4, "parts were unpacked: {}", all.len());
    all.remove(0);
    let hidden = miniz_oxide::deflate::compress_to_vec_zlib(b"Author ZqPacked <FEFF005A0071004800650078>", 6);
    let mut pdf = plain_pdf(&Document::from_text("Tea"), false);
    let part =
        [format!("\n999 0 obj\n<</Length {}/Filter/FlateDecode>>\nstream\n", hidden.len()).as_bytes(), &hidden, b"\nendstream\nendobj\n"].concat();
    let end = pdf.windows(4).rposition(|w| w == b"xref").unwrap();
    pdf.splice(end..end, part);
    let raw = unpacked(&pdf);
    assert!(!places(&raw, "ZqPacked").is_empty() && !places(&raw, "ZqHex").is_empty());
}

/// What is on the pages: their text, and every packed part (drawing orders, pictures, letters).
fn pages(pdf: &[u8]) -> Vec<String> {
    all_of(pdf).into_iter().filter(|(n, _)| n != "bytes").map(|(_, t)| t).collect()
}

fn same_pages(name: &str, doc: &Document) {
    // One author for all: several have a colour each, and the copy has one "Author".
    let mut one = doc.clone();
    one.core.creator.clear();
    one.comments.values_mut().for_each(|c| c.author = SOMEBODY.into());
    one.revisions.iter_mut().for_each(|r| r.author = SOMEBODY.into());
    for story in fields_with_names(&one) {
        empty_fields(&mut one, story);
    }
    for markup in [false, true] {
        let made = pages(&pdf_without_names(doc, &options(markup)).unwrap());
        assert!(made == pages(&plain_pdf(&one, markup)), "{name}, markup {markup}");
        if !markup && name != "names" {
            // The document as it is. (That of all names shows its author on the page, in a field.)
            assert!(made == pages(&plain_pdf(doc, markup)), "{name}");
        }
    }
}

#[test]
fn the_pages_are_those_of_the_ordinary_pdf() {
    same_pages("names", &full());
    let here = env!("CARGO_MANIFEST_DIR");
    let mut files = 0;
    for folder in ["src/testdata", "../../starsheets/crates/templates/files", "../../starsheets/crates/server/src/testdata"] {
        for f in std::fs::read_dir(format!("{here}/{folder}")).unwrap().map(|f| f.unwrap().path()) {
            if f.extension().is_some_and(|e| e == "docx") {
                files += 1;
                same_pages(&f.display().to_string(), &io::open_bytes("a.docx", &std::fs::read(&f).unwrap()).unwrap());
            }
        }
    }
    assert!(files > 15);
    for template in ["sample", "letter", "resume", "report"] {
        let mut s = wordcraft_engine::Session::new(Document::new());
        s.run("file.new", &json!({ "template": template })).unwrap();
        same_pages(template, &s.doc);
    }
}

/// Things made since the document was opened, never yet written to a file.
#[test]
fn what_was_just_inserted_stands_where_it_stands() {
    for (id, p) in [
        ("references.footnote", json!({"text": "Note words"})),
        ("references.endnote", json!({"text": "End words"})),
        ("references.toc", json!({})),
        ("references.caption", json!({"text": "Cap"})),
        ("insert.table", json!({"rows": 2, "cols": 3})),
        ("insert.textBox", json!({"text": "In a box"})),
        ("insert.chart", json!({})),
        ("insert.equation", json!({"text": "a/b"})),
        ("insert.wordArt", json!({"text": "Art"})),
        ("insert.pageNumber", json!({"where": "footer"})),
        ("design.watermark", json!({"text": "DRAFT"})),
        ("review.newComment", json!({"text": "Hm"})),
    ] {
        let mut s = wordcraft_engine::Session::new(wordcraft_engine::blank_document(&Default::default()));
        s.run("text.insert", &json!({"text": "First line\nTea is on the long table and the soil is by the gate.\nLast"})).unwrap();
        s.run("select.range", &json!({"anchor": {"block": 1, "off": 4}, "focus": {"block": 1, "off": 9}})).unwrap();
        s.run(id, &p).unwrap();
        same_pages(id, &s.doc);
    }
}

#[test]
fn a_file_that_cannot_be_cleaned_gives_no_pdf() {
    assert!(plain_pdf(&unreadable(), false).starts_with(b"%PDF"), "the ordinary one can be made");
    assert_eq!(pdf_without_names(&unreadable(), &options(false)), Err(NOT_MADE.to_owned()));
}

#[test]
fn the_document_is_only_read() {
    let doc = full();
    let before = (doc.core.clone(), doc.settings.clone(), plain_pdf(&doc, true));
    pdf_without_names(&doc, &options(true)).unwrap();
    assert!(before == (doc.core.clone(), doc.settings.clone(), plain_pdf(&doc, true)));
}

/// A document from Word whose author, company ... are gone from its properties still shows them in its fields.
#[test]
fn a_field_shows_the_name_it_showed_last_until_it_is_emptied() {
    let mut d = full();
    d.core.creator.clear();
    d.core.last_modified_by.clear();
    let page = |pdf: &[u8]| page_text(pdf);
    assert!(page(&plain_pdf(&d, false)).contains("ZqShownAuthor") && page(&plain_pdf(&d, false)).contains("ZqShownSaver"));
    assert!(!fields_with_names(&d).is_empty() && nobody_in(&d).is_err());
    let copy = page(&pdf_without_names(&d, &options(false)).unwrap());
    assert!(!copy.contains("ZqShown") && copy.contains("KxProject") && copy.contains("KxBody"), "{copy}");
}

#[test]
fn which_fields_show_a_name() {
    for code in [
        "AUTHOR",
        "author",
        r"LASTSAVEDBY \* Upper",
        "USERINITIALS",
        "INFO  Author",
        r#"DOCPROPERTY "Last saved by" \* MERGEFORMAT"#,
        "DOCPROPERTY Company",
        "COMMENTS",
    ] {
        assert!(shows_a_name(code), "{code}");
    }
    for code in
        ["", "TITLE", "PAGE", "DOCPROPERTY Title", "DOCPROPERTY Project", "QUOTE Author", "REF Author", r"INFO Title \* Author", "DOCPROPERTY"]
    {
        assert!(!shows_a_name(code), "{code}");
    }
}

/// The check by itself: it stops a name that [`clean`] left.
#[test]
fn a_name_left_in_memory_is_noticed() {
    let mut d = full();
    assert!(nobody_in(&d).is_err());
    clean(&mut d);
    assert_eq!(nobody_in(&d), Ok(()));
    let clean_one = d.clone();
    d.comments.values_mut().next().unwrap().author = "Zq".into();
    assert!(nobody_in(&d).is_err());
    d = clean_one;
    let line = Document::from_text("By ");
    d.body.extend(line.body.iter().cloned());
    let path = d.para_paths(StoryRef::Body).pop().unwrap();
    let field = InlineObject::Field { instr: "AUTHOR".into(), result: "Zq".into(), locked: false, dirty: false, code: false, form: String::new() };
    d.para_mut(StoryRef::Body, &path).unwrap().insert_object(3, field, &Default::default()).unwrap();
    assert!(nobody_in(&d).is_err());
}

/// A form box that begins in a field and ends after it: its mark can't be taken out, so the field never gets empty.
#[test]
fn a_field_that_cannot_be_emptied_gives_no_copy_and_no_endless_wait() {
    let mut d = Document::from_text("Zq end");
    let p = d.para_mut(StoryRef::Body, &wordcraft_doc::Path::top(0)).unwrap();
    let mark = wordcraft_doc::para::OBJ.len_utf8();
    let start = InlineObject::FieldStart { instr: "AUTHOR".into(), locked: false, dirty: false };
    let marks = [(0, start), (mark, InlineObject::ControlStart { control: Default::default() }), (2 * mark + 2, InlineObject::FieldEnd)];
    for (at, o) in marks {
        p.insert_object(at, o, &Default::default()).unwrap();
    }
    let end = p.len();
    p.insert_object(end, InlineObject::ControlEnd, &Default::default()).unwrap();
    empty_fields(&mut d, StoryRef::Body);
    assert!(!d.plain_text(StoryRef::Body).contains("Zq"));
    assert_eq!(long_fields(&d, StoryRef::Body).len(), 1, "the mark is still in it");
    assert!(nobody_in(&d).is_err());
}
