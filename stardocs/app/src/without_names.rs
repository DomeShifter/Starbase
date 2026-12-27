//! Card 628: a copy of a document, Word or PDF, without the names it carries where nobody looks for them. Two steps,
//! and then a check: [`clean`] empties a copy of the document in memory, the engine writes that as a .docx, and [`package`]
//! goes through the written parts for what the engine passes on as it found it. [`check`] reads the finished file
//! again; a file that fails it is not given to anybody. The PDF is the ordinary export of the document after the same
//! [`clean`], and is made only when the Word copy passes.
//!
//! What stays in the copy on purpose stands in the window (without_names_window.rs): change both together.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Write};

use quick_xml::events::Event;
use quick_xml::events::attributes::Attribute;
use quick_xml::name::{QName, ResolveResult};
use quick_xml::reader::NsReader;
use quick_xml::writer::Writer;
use wordcraft_doc::{Document, InlineObject, Pos, StoryRef};
use wordcraft_engine::io::{self, ExportOptions};

/// What the person reads when there is no copy.
pub const NOT_MADE: &str = "This copy could not be made without names, so nothing was downloaded.";

/// The engine's word for "somebody" where a file must name one, and the initials that go with it.
const SOMEBODY: &str = "Author";
const INITIALS: &str = "A";

/// What the engine keeps from the file outside its own model, by its own keys: other properties of the program
/// that made the file (company, manager, template), parts it doesn't know, custom XML, quick parts.
const KEPT_BY_ENGINE: [&str; 4] = ["wordcraft:app.kept", "wordcraft:unmodelled.roots", "wordcraft:customXml.roots", "wordcraft:glossary.read"];

/// Settings that stay: how the document is laid out and shown. Any other goes: document variables, mail merge
/// (addresses of data and queries), schemas and transforms (paths), the template, and what we don't know.
const SETTINGS_KEPT: &str = " writeProtection view zoom removeDateAndTime doNotDisplayPageBoundaries \
    displayBackgroundShape printPostScriptOverText printFractionalCharacterWidth printFormsData embedTrueTypeFonts \
    embedSystemFonts saveSubsetFonts saveFormsData mirrorMargins alignBordersAndEdges bordersDoNotSurroundHeader \
    bordersDoNotSurroundFooter gutterAtTop hideSpellingErrors hideGrammaticalErrors activeWritingStyle proofState \
    formsDesign linkStyles stylePaneFormatFilter stylePaneSortMethod documentType revisionView trackRevisions \
    doNotTrackMoves doNotTrackFormatting documentProtection autoFormatOverride styleLockTheme styleLockQFSet \
    defaultTabStop autoHyphenation consecutiveHyphenLimit hyphenationZone doNotHyphenateCaps showEnvelope \
    summaryLength clickAndTypeStyle defaultTableStyle evenAndOddHeaders bookFoldRevPrinting bookFoldPrinting \
    bookFoldPrintingSheets drawingGridHorizontalSpacing drawingGridVerticalSpacing displayHorizontalDrawingGridEvery \
    displayVerticalDrawingGridEvery doNotUseMarginsForDrawingGridOrigin drawingGridHorizontalOrigin \
    drawingGridVerticalOrigin doNotShadeFormData noPunctuationKerning characterSpacingControl printTwoOnOne \
    strictFirstAndLastChars noLineBreaksAfter noLineBreaksBefore savePreviewPicture doNotValidateAgainstSchema \
    saveInvalidXml ignoreMixedContent alwaysShowPlaceholderText doNotDemarcateInvalidXml saveXmlDataOnly \
    showXMLTags alwaysMergeEmptyNamespace updateFields hdrShapeDefaults footnotePr endnotePr compat rsids mathPr \
    themeFontLang clrSchemeMapping doNotIncludeSubdocsInStats doNotAutoCompressPictures forceUpgrade captions \
    readModeInkLockDown shapeDefaults doNotEmbedSmartTags decimalSymbol listSeparator docId chartTrackingRefBased \
    defaultImageDpi discardImageEditingData conflictMode ";

/// Relationships (the last word of their kind) that lead to a name and nothing else.
const RELATIONS_OUT: &str = " attachedTemplate mailMergeSource mailMergeHeaderSource recipientData transform people \
    glossaryDocument custom-properties thumbnail origin signature ";

/// Limits on what is unpacked: parts, and bytes in all of them together.
const MAX_ENTRIES: usize = 10_000;
const MAX_TOTAL: u64 = 512 * 1024 * 1024;

/// `doc` as a .docx without the names that the window says are left out. `doc` itself is only read.
pub fn without_names(doc: &Document, opts: &ExportOptions) -> Result<Vec<u8>, String> {
    word_copy(doc, opts).map_err(not_made)
}

/// The same as a PDF. Printed from memory, not from the Word copy: written and read back, footnotes made since the
/// document was opened stand a little lower or higher, and the pages could differ from the ordinary PDF's.
pub fn pdf_without_names(doc: &Document, opts: &ExportOptions) -> Result<Vec<u8>, String> {
    let made = || {
        word_copy(doc, opts)?;
        let mut copy = doc.clone();
        clean(&mut copy);
        nobody_in(&copy)?;
        io::save_bytes_with("copy.pdf", &copy, None, opts)
    };
    made().map_err(not_made)
}

fn not_made(why: String) -> String {
    log::warn!("no copy without names: {why}");
    NOT_MADE.into()
}

fn word_copy(doc: &Document, opts: &ExportOptions) -> Result<Vec<u8>, String> {
    let mut copy = doc.clone();
    clean(&mut copy);
    let bytes = package(&io::save_bytes_with("copy.docx", &copy, None, opts)?)?;
    check(&bytes)?;
    Ok(bytes)
}

/// The part that the engine has in its model.
fn clean(doc: &mut Document) {
    doc.core.creator.clear();
    doc.core.last_modified_by.clear();
    doc.core.description.clear();
    doc.core.category.clear();
    doc.custom_props.clear();
    // Quick parts: text the page never shows. The engine writes them anew when only its kept copy is gone.
    doc.glossary.clear();
    doc.settings.attached_template = None;
    // A template's own name ends up here.
    doc.settings.theme_name = wordcraft_doc::Settings::default().theme_name;
    for key in KEPT_BY_ENGINE {
        doc.passthrough.remove(key);
    }
    doc.comments.values_mut().for_each(|c| c.author = SOMEBODY.into());
    doc.revisions.iter_mut().for_each(|r| r.author = SOMEBODY.into());
    for story in fields_with_names(doc) {
        empty_fields(doc, story);
    }
    // While writing only: the engine writes "Author" and "A" wherever a file must name somebody. [`package`] takes the
    // mark out again, or whoever goes on with the copy would lose their names at every save.
    doc.settings.remove_personal_info = true;
}

// ---------------------------------------------------------------- the written file

/// The parts of a .docx, unpacked under one limit for all of them together, counted while reading.
struct Parts<'a> {
    zip: zip::ZipArchive<Cursor<&'a [u8]>>,
    names: Vec<String>,
    left: u64,
}

impl<'a> Parts<'a> {
    fn open(bytes: &'a [u8], limit: u64) -> Result<Parts<'a>, String> {
        wordcraft_doc::zip_guard::check(bytes, MAX_ENTRIES as u64)?;
        let zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        let names = zip.file_names().map(str::to_owned).collect();
        Ok(Parts { zip, names, left: limit })
    }

    fn read(&mut self, name: &str) -> Result<Vec<u8>, String> {
        let part = self.zip.by_name(name).map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        part.take(self.left + 1).read_to_end(&mut out).map_err(|e| e.to_string())?;
        self.left = self.left.checked_sub(out.len() as u64).ok_or("too big when unpacked")?;
        Ok(out)
    }
}

fn is_xml(name: &str) -> bool {
    ending(name).is_some_and(|e| matches!(&*e.to_ascii_lowercase(), "xml" | "rels" | "vml"))
}

fn ending(name: &str) -> Option<&str> {
    last(name).rsplit_once('.').map(|(_, e)| e)
}

fn last(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, n)| n)
}

/// The file without what [`Rules`] leaves out, and with neutral names for pictures and files inside it.
fn package(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut parts = Parts::open(bytes, MAX_TOTAL)?;
    let names = parts.names.clone();
    let mut rules = Rules { renamed: neutral_names(&names), ..Rules::default() };
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(bytes.len())));
    for name in &names {
        let new = rules.new_name(name);
        if is_xml(name) {
            let old = parts.read(name)?;
            let xml = rules.scrub(name, &old)?.unwrap_or(old);
            out.start_file(new, zip::write::SimpleFileOptions::default()).map_err(|e| e.to_string())?;
            out.write_all(&xml).map_err(|e| e.to_string())?;
        } else {
            // Pictures and fonts go over as they are packed.
            let part = parts.zip.by_name(name).map_err(|e| e.to_string())?;
            out.raw_copy_file_rename(part, new).map_err(|e| e.to_string())?;
        }
    }
    if rules.renamed.keys().any(|n| !rules.met.contains(n)) {
        return Err("a renamed part that nothing leads to".into());
    }
    Ok(out.finish().map_err(|e| e.to_string())?.into_inner())
}

/// New names for the pictures and other files whose own name may say something ("word/media/jane.jpg").
fn neutral_names(names: &[String]) -> BTreeMap<String, String> {
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let plain =
        |stem: &str| stem.starts_with("Microsoft_") || ["image", "oleObject", "font"].iter().any(|w| stem.strip_prefix(w).is_some_and(digits));
    let mut out = BTreeMap::new();
    let mut n = 0;
    for name in names.iter().filter(|n| !is_xml(n) && !n.ends_with('/')) {
        let (stem, end) = last(name).rsplit_once('.').unwrap_or((last(name), ""));
        if plain(stem) {
            continue;
        }
        let folder = name.strip_suffix(last(name)).unwrap_or_default();
        let dot = if end.is_empty() { "" } else { "." };
        let new = std::iter::repeat_with(|| {
            n += 1;
            format!("{folder}file{n}{dot}{end}")
        })
        .find(|new| !names.contains(new));
        out.extend(new.map(|new| (name.clone(), new)));
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Ns {
    None,
    Word,
    Word15,
    Office,
    Picture,
    Drawing,
    Relations,
    Types,
    Ink,
    Other,
}

fn space(r: &ResolveResult) -> Ns {
    let ResolveResult::Bound(ns) = r else { return Ns::None };
    match ns.as_ref() {
        b"http://schemas.openxmlformats.org/wordprocessingml/2006/main" | b"http://purl.oclc.org/ooxml/wordprocessingml/main" => Ns::Word,
        b"http://schemas.microsoft.com/office/word/2012/wordml" => Ns::Word15,
        b"urn:schemas-microsoft-com:office:office" => Ns::Office,
        b"http://schemas.openxmlformats.org/drawingml/2006/picture" | b"http://purl.oclc.org/ooxml/drawingml/picture" => Ns::Picture,
        b"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
        | b"http://purl.oclc.org/ooxml/drawingml/wordprocessingDrawing"
        | b"http://schemas.microsoft.com/office/word/2010/wordprocessingShape"
        | b"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" => Ns::Drawing,
        b"http://schemas.openxmlformats.org/package/2006/relationships" => Ns::Relations,
        b"http://schemas.openxmlformats.org/package/2006/content-types" => Ns::Types,
        b"http://www.w3.org/2003/InkML" => Ns::Ink,
        _ => Ns::Other,
    }
}

fn listed(list: &str, word: &str) -> bool {
    list.split_ascii_whitespace().any(|w| w == word)
}

/// A name that is a picture's file name ("jane-holiday.jpg").
fn is_file_name(name: &str) -> bool {
    ending(name).is_some_and(|e| listed("jpg jpeg jpe jfif png gif bmp tif tiff webp heic svg emf wmf avif jxl", &e.to_ascii_lowercase()))
}

/// What is left out of the written XML, element by element.
#[derive(Default)]
struct Rules {
    renamed: BTreeMap<String, String>,
    /// The renamed parts that a relationship leads to.
    met: BTreeSet<String>,
}

impl Rules {
    /// Whether the element goes, with all that is in it. `top`: a setting, right under the root of the settings part.
    fn goes(&self, ns: Ns, name: &str, top: bool, kind: Option<&str>) -> bool {
        match ns {
            // A control filled from a property would be emptied in Word with it: without the link its text stays.
            Ns::Word | Ns::Word15 if matches!(name, "dataBinding" | "smartTagPr" | "customXmlPr" | "presenceInfo") => true,
            Ns::Relations if name == "Relationship" => kind.is_some_and(|k| listed(RELATIONS_OUT, last(k))),
            Ns::Ink => name == "annotation",
            _ => top && !listed(SETTINGS_KEPT, name),
        }
    }

    /// What becomes of an attribute: `None` = it stays as it is, `Some("")` = it goes.
    fn instead(&mut self, part: &str, (ns, el): (Ns, &str), (ans, attr): (Ns, &str), value: &str) -> Option<String> {
        let own = ans == Ns::None;
        let word = ans == Ns::Word || own && ns == Ns::Word;
        let new = match attr {
            // Comments, tracked changes, the list of people, and who may change a protected part.
            "author" if word || ans == Ns::Word15 || own && ns == Ns::Word15 => SOMEBODY,
            "initials" if word => INITIALS,
            "ed" if word => SOMEBODY,
            // A signature line's signer; an old picture's file name.
            "suggestedsigner" | "suggestedsigner2" | "suggestedsigneremail" | "signinginstructions" | "title" if ans == Ns::Office => "",
            "name" if own && el == "cNvPr" && ns == Ns::Picture => "Picture",
            "name" if own && matches!(el, "docPr" | "cNvPr") && ns == Ns::Drawing && is_file_name(value) => "Picture",
            "Target" if ns == Ns::Relations => return self.new_target(part, value),
            "PartName" if ns == Ns::Types => return self.renamed.get(value.trim_start_matches('/')).map(|n| format!("/{n}")),
            _ => return None,
        };
        (new != value).then(|| new.to_owned())
    }

    /// A relationship's target under its new name.
    fn new_target(&mut self, part: &str, target: &str) -> Option<String> {
        if self.renamed.is_empty() {
            return None;
        }
        let from = part.rsplit_once("_rels/").map_or("", |(d, _)| d);
        // A part's own name can hold a "%20" too.
        let old = [whole_path(from, target), whole_path(from, &plain_letters(target))].into_iter().find(|p| self.renamed.contains_key(p))?;
        let new = self.renamed.get(&old)?;
        self.met.insert(old);
        Some(format!("{}{}", target.strip_suffix(last(target)).unwrap_or_default(), last(new)))
    }

    /// A part's own new name; a part's relationships go by its name.
    fn new_name(&self, name: &str) -> String {
        if let Some(new) = self.renamed.get(name) {
            return new.clone();
        }
        let owner = name.strip_suffix(".rels").and_then(|n| n.split_once("_rels/")).map(|(d, n)| (d, self.renamed.get(&format!("{d}{n}"))));
        match owner {
            Some((folder, Some(new))) => format!("{folder}_rels/{}.rels", last(new)),
            _ => name.to_owned(),
        }
    }

    /// `xml` without what goes; `None` = there was nothing.
    fn scrub(&mut self, part: &str, xml: &[u8]) -> Result<Option<Vec<u8>>, String> {
        let bad = |what: &str| format!("{part}: {what}");
        // Another encoding would go through unread.
        if std::str::from_utf8(xml).is_err() || xml.contains(&0) {
            return Err(bad("not UTF-8"));
        }
        let settings = last(part) == "settings.xml";
        let mut r = NsReader::from_reader(xml);
        let mut out = Writer::new(Vec::with_capacity(xml.len()));
        let (mut buf, mut skipped) = (Vec::new(), Vec::new());
        let (mut depth, mut changed) = (0usize, false);
        loop {
            buf.clear();
            let (ns, ev) = r.read_resolved_event_into(&mut buf).map_err(|e| bad(&e.to_string()))?;
            let ns = space(&ns);
            let new = match &ev {
                Event::Eof => break,
                Event::DocType(_) => return Err(bad("a document type")),
                Event::Comment(_) | Event::PI(_) => {
                    changed = true;
                    continue;
                }
                Event::Start(e) | Event::Empty(e) => {
                    let local = e.local_name();
                    let name = text(local.as_ref())?;
                    let mut kind = None;
                    let mut outside = false;
                    let mut attrs = Vec::new();
                    for a in e.attributes().with_checks(false) {
                        let a = a.map_err(|e| bad(&e.to_string()))?;
                        let (ans, key) = r.resolver().resolve_attribute(a.key);
                        let key = text(key.as_ref())?.to_owned();
                        if ns == Ns::Relations {
                            match &*key {
                                "Type" => kind = Some(text(&a.value)?.to_owned()),
                                "TargetMode" => outside = a.value.as_ref() == b"External",
                                _ => {}
                            }
                        }
                        attrs.push((space(&ans), key, a));
                    }
                    let is_start = matches!(ev, Event::Start(_));
                    if self.goes(ns, name, settings && depth == 1, kind.as_deref()) {
                        changed = true;
                        if is_start {
                            let end = e.name().as_ref().to_vec();
                            skipped.clear();
                            r.read_to_end_into(QName(&end), &mut skipped).map_err(|e| bad(&e.to_string()))?;
                        }
                        continue;
                    }
                    depth += usize::from(is_start);
                    let mut el = e.to_owned();
                    el.clear_attributes();
                    let mut other = false;
                    for (ans, key, a) in &attrs {
                        let raw = text(&a.value)?;
                        let value = quick_xml::escape::unescape(raw).map_err(|e| bad(&e.to_string()))?;
                        let new = if outside { None } else { self.instead(part, (ns, name), (*ans, key), &value) };
                        other |= new.is_some();
                        match new {
                            Some(v) if v.is_empty() => {}
                            Some(v) => {
                                el.push_attribute(Attribute { key: a.key, value: quick_xml::escape::escape(v).into_owned().into_bytes().into() })
                            }
                            // As it was written, but for the quote that `push_attribute` puts around it.
                            None => el.push_attribute(Attribute { key: a.key, value: raw.replace('"', "&quot;").into_bytes().into() }),
                        }
                    }
                    changed |= other;
                    other.then_some(if is_start { Event::Start(el) } else { Event::Empty(el) })
                }
                Event::End(_) => {
                    depth = depth.saturating_sub(1);
                    None
                }
                _ => None,
            };
            out.write_event(new.unwrap_or(ev)).map_err(|e| bad(&e.to_string()))?;
        }
        Ok(changed.then(|| out.into_inner()))
    }
}

fn text(b: &[u8]) -> Result<&str, String> {
    std::str::from_utf8(b).map_err(|_| "not UTF-8".into())
}

/// Where a relationship of a part in `folder` ("word/") leads: the name of the part.
fn whole_path(folder: &str, target: &str) -> String {
    let whole = if target.starts_with('/') { target.to_owned() } else { format!("{folder}{target}") };
    let mut out: Vec<&str> = Vec::new();
    for step in whole.split('/') {
        match step {
            "" | "." => {}
            ".." => drop(out.pop()),
            s => out.push(s),
        }
    }
    out.join("/")
}

/// "%20" and the like as the letters they stand for.
fn plain_letters(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let mut rest = s.as_bytes();
    while let Some((&b, after)) = rest.split_first() {
        let code = after.get(..2).filter(|_| b == b'%').and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(code.unwrap_or(b));
        rest = if code.is_some() { after.get(2..).unwrap_or_default() } else { after };
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

// ---------------------------------------------------------------- the check

/// Whether the finished file keeps what the window promises: read again from its bytes, both as the parts it is
/// made of and as the document that whoever gets it will open.
fn check(bytes: &[u8]) -> Result<(), String> {
    let mut parts = Parts::open(bytes, MAX_TOTAL)?;
    for name in parts.names.clone().iter().filter(|n| is_xml(n)) {
        let xml = parts.read(name)?;
        if Rules::default().scrub(name, &xml)?.is_some() {
            return Err(format!("{name} still has something that should be left out"));
        }
        let has = |s: &str| xml.windows(s.len()).any(|w| w == s.as_bytes());
        let hidden = name.starts_with("customXml/") && !name.contains("/_rels/") && !name.contains("itemProps");
        // The works a text cites are kept as custom XML too.
        if hidden && !has("Sources") || name == "docProps/app.xml" && ["Company>", "Manager>", "Template>", "HyperlinkBase>"].iter().any(|t| has(t)) {
            return Err(format!("{name} is still there"));
        }
    }
    let gone = ["docProps/custom.xml", "word/people.xml", "word/glossary", "docProps/thumbnail", "_xmlsignatures/"];
    if let Some(name) = parts.names.iter().find(|n| gone.iter().any(|g| n.starts_with(g))) {
        return Err(format!("{name} is still there"));
    }
    let doc = io::open_bytes("copy.docx", bytes)?;
    nobody_in(&doc)?;
    if doc.settings.remove_personal_info { Err("the mark is left on".into()) } else { Ok(()) }
}

/// Fields that show what is left out. Word keeps in a field the text it last showed, so it would stay on the page.
/// Fields of the file's own properties stay: any text can stand there, and it is seen on the page.
fn shows_a_name(instr: &str) -> bool {
    let mut words = instr.split_whitespace().map(|w| w.trim_matches('"').to_ascii_uppercase());
    match words.next().unwrap_or_default().as_str() {
        "AUTHOR" | "LASTSAVEDBY" | "USERNAME" | "USERINITIALS" | "COMMENTS" => true,
        "INFO" | "DOCPROPERTY" => {
            let property: String = words.take_while(|w| !w.starts_with('\\')).collect();
            let gone =
                ["AUTHOR", "CREATOR", "LASTAUTHOR", "LASTMODIFIEDBY", "LASTSAVEDBY", "MANAGER", "COMPANY", "COMMENTS", "DESCRIPTION", "CATEGORY"];
            gone.contains(&property.as_str())
        }
        _ => false,
    }
}

/// The stories with such a field that shows something.
pub fn fields_with_names(doc: &Document) -> Vec<StoryRef> {
    let stories = std::iter::once(StoryRef::Body).chain(doc.parts.keys().map(|k| StoryRef::Part(*k)));
    let filled = |story: &StoryRef| {
        let paths = doc.para_paths(*story);
        let mut objects = paths.iter().filter_map(|p| doc.para(*story, p)).flat_map(|p| &p.objects);
        objects.any(filled_field) || !long_fields(doc, *story).is_empty()
    };
    stories.filter(filled).collect()
}

fn filled_field(o: &InlineObject) -> bool {
    matches!(o, InlineObject::Field { instr, result, .. } if !result.is_empty() && shows_a_name(instr))
}

/// The same, of fields whose text is ordinary content between two marks (it holds a tracked change or a picture):
/// from where to where that content goes, the last one first.
fn long_fields(doc: &Document, story: StoryRef) -> Vec<(Pos, Pos)> {
    let inside = |f: wordcraft_doc::fields::FieldRange| {
        let from = Pos { off: f.start.off + wordcraft_doc::para::OBJ.len_utf8(), ..f.start };
        (from != f.end).then_some((from, f.end))
    };
    doc.field_ranges(story).into_iter().rev().filter(|f| shows_a_name(&f.instr)).filter_map(inside).collect()
}

/// Whatever can't be emptied is found by [`nobody_in`], and then there is no copy.
fn empty_fields(doc: &mut Document, story: StoryRef) {
    // One at a time: a field inside another goes with it. A form box that reaches out of the field leaves its mark
    // in it, so the field never gets empty: the same place twice ends it.
    let mut before = None;
    while let Some(range) = long_fields(doc, story).into_iter().next() {
        if before.as_ref() == Some(&range) || doc.delete_range(&range.0, &range.1).is_err() {
            break;
        }
        before = Some(range);
    }
    for path in doc.para_paths(story) {
        if doc.para(story, &path).is_none_or(|p| !p.objects.iter().any(filled_field)) {
            continue;
        }
        let Ok(p) = doc.para_mut(story, &path) else { continue };
        for o in p.objects.iter_mut().filter(|o| filled_field(o)) {
            if let InlineObject::Field { result, .. } = o {
                result.clear();
            }
        }
    }
}

/// Whether the engine's model of a cleaned document names anybody where the window says it doesn't.
fn nobody_in(doc: &Document) -> Result<(), String> {
    let c = &doc.core;
    let emptied = [&c.creator, &c.last_modified_by, &c.description, &c.category].iter().all(|t| t.is_empty());
    let nobody = doc.comments.values().map(|c| &c.author).chain(doc.revisions.iter().map(|r| &r.author)).all(|a| a == SOMEBODY);
    let rest = doc.custom_props.is_empty() && doc.glossary.is_empty() && doc.settings.attached_template.is_none();
    match (emptied && rest, nobody, fields_with_names(doc).is_empty()) {
        (false, ..) => Err("properties are left".into()),
        (_, false, _) => Err("an author is left".into()),
        (.., false) => Err("a field still shows a name".into()),
        _ => Ok(()),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "without_names_tests.rs"]
pub(crate) mod tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "without_names_pdf_tests.rs"]
pub(crate) mod pdf_tests;
