//! A Word file as a template, and a document from one (card 629): "Make a copy" with a fresh
//! author and dates and without comments. Nothing else is touched: every other part of the package
//! goes over byte for byte.
//!
//! Left out are the comments: their marks in the text, the parts that hold them (with the pictures
//! only they use), and those parts' relations and content types, as in a file that never had any.
//! Refused are files whose copy would not be what the person expects: open suggestions, a digital
//! signature (it would no longer hold), and packages that can't be read (a password, damage).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{Cursor, Read};
use std::ops::Range;
use std::rc::Rc;

use roxmltree::Node;

use crate::docx_comments::{
    Edit, REL, REL_COMMENTS, REL_COMMENTS_EX, REL_COMMENTS_EXT, REL_COMMENTS_IDS, REL_PEOPLE, REL_STRICT, W, apply, close_tag_start, esc, is, open,
    open_tag_name_end, parse, text, write_zip,
};

const CT_DOCUMENT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
const CT_TEMPLATE: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml";
const NS_TYPES: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const NS_CP: &str = "http://schemas.openxmlformats.org/package/2006/metadata/core-properties";
const NS_DC: &str = "http://purl.org/dc/elements/1.1/";
const NS_TERMS: &str = "http://purl.org/dc/terms/";
const NS_XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";
/// The parts that hold comments: by their relation, and by the end of their content type.
const COMMENT_RELS: [&str; 5] = [REL_COMMENTS, REL_COMMENTS_EX, REL_COMMENTS_IDS, REL_COMMENTS_EXT, REL_PEOPLE];
const COMMENT_TYPES: [&str; 5] = ["comments+xml", "commentsExtended+xml", "commentsIds+xml", "commentsExtensible+xml", "people+xml"];

/// Why no copy can be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum No {
    /// Not a readable Word package: damaged, or it has a password.
    Damaged,
    Signed,
    /// More text than [`MAX_TEXT`].
    TooLarge,
    /// Somebody's suggestions (tracked changes) are still in it.
    Suggestions,
}

impl From<String> for No {
    fn from(_: String) -> No {
        No::Damaged
    }
}

/// One relation of the package.
struct Rel {
    /// The part it belongs to ("" = the package itself), and the part it is written in.
    owner: String,
    file: String,
    ty: String,
    /// The part it names, if that is in the package.
    to: Option<String>,
    external: bool,
    at: Range<usize>,
}

impl Rel {
    fn is(&self, ty: &str) -> bool {
        self.ty == ty || self.ty == ty.replace(REL, REL_STRICT)
    }
    fn of_comments(&self) -> bool {
        COMMENT_RELS.iter().any(|t| self.is(t))
    }
}

/// `target` as written in a relation of a part in folder `dir`, as a part name.
fn resolve(dir: &str, target: &str) -> Option<String> {
    let (mut path, rest) = match target.strip_prefix('/') {
        Some(abs) => (Vec::new(), abs),
        None => (dir.split('/').filter(|s| !s.is_empty()).collect(), target),
    };
    for s in rest.split('/') {
        match s {
            "" | "." => {}
            ".." => {
                path.pop()?;
            }
            s => path.push(s),
        }
    }
    Some(path.join("/"))
}

/// The part a relations file is about: "word/_rels/document.xml.rels" -> "word/document.xml".
fn owner_of(file: &str) -> String {
    let (dir, base) = file.rsplit_once('/').unwrap_or(("", file));
    let base = base.get(..base.len().saturating_sub(".rels".len())).unwrap_or("");
    let dir = dir.get(..dir.len().saturating_sub("_rels".len())).unwrap_or("");
    format!("{dir}{base}")
}

/// Every part that can be reached from `from`, along the relations `follow` allows.
fn reach(rels: &[Rel], from: impl IntoIterator<Item = String>, follow: impl Fn(&Rel) -> bool) -> BTreeSet<String> {
    let mut by_owner: HashMap<&str, Vec<&Rel>> = HashMap::new();
    for r in rels.iter().filter(|r| follow(r)) {
        by_owner.entry(&r.owner).or_default().push(r);
    }
    let mut todo: Vec<String> = from.into_iter().collect();
    let mut seen: BTreeSet<String> = todo.iter().cloned().collect();
    while let Some(p) = todo.pop() {
        for to in by_owner.get(p.as_str()).into_iter().flatten().filter_map(|r| r.to.clone()) {
            if seen.insert(to.clone()) {
                todo.push(to);
            }
        }
    }
    seen
}

fn cut(at: Range<usize>) -> Edit {
    Edit { at, seq: 0, text: String::new() }
}

/// A suggestion of Word's or Starbase's: an insertion, a deletion, a move, or changed formatting.
fn is_suggestion(n: &Node) -> bool {
    let name = n.tag_name().name();
    let named = matches!(name, "ins" | "del" | "moveFrom" | "moveTo" | "cellIns" | "cellDel" | "cellMerge") || name.ends_with("Change");
    named && is(n, W, name)
}

/// The text part `t` without the marks of comments; refused when it holds suggestions and `check` says so.
fn without_marks(t: &str, check: bool) -> Result<String, No> {
    let d = parse(t)?;
    let mut edits = Vec::new();
    for n in d.descendants().filter(Node::is_element) {
        if check && is_suggestion(&n) {
            return Err(No::Suggestions);
        }
        let reference = is(&n, W, "commentReference");
        if !(reference || is(&n, W, "commentRangeStart") || is(&n, W, "commentRangeEnd")) {
            continue;
        }
        // A run holding only the reference goes with it.
        let only = |r: &Node| r.children().nth(8).is_none() && r.children().filter(Node::is_element).all(|c| c == n || is(&c, W, "rPr"));
        let run = n.parent().filter(|r| reference && is(r, W, "r") && only(r));
        edits.push(cut(run.unwrap_or(n).range()));
    }
    Ok(apply(t, edits)?)
}

/// The document's properties with `who` as author and `now` as its dates.
fn fresh_core(t: &str, who: &str, now: &str) -> Result<String, No> {
    let d = parse(t)?;
    let root = d.root_element();
    let (who, now) = (esc(who), esc(now));
    let date =
        |name: &str| format!(r#"<dcterms:{name} xmlns:dcterms="{NS_TERMS}" xmlns:xsi="{NS_XSI}" xsi:type="dcterms:W3CDTF">{now}</dcterms:{name}>"#);
    let fields = [
        (NS_DC, "creator", format!(r#"<dc:creator xmlns:dc="{NS_DC}">{who}</dc:creator>"#)),
        (NS_CP, "lastModifiedBy", format!(r#"<cp:lastModifiedBy xmlns:cp="{NS_CP}">{who}</cp:lastModifiedBy>"#)),
        (NS_TERMS, "created", date("created")),
        (NS_TERMS, "modified", date("modified")),
    ];
    let (mut edits, mut add) = (Vec::new(), String::new());
    for (ns, name, new) in fields {
        let mut old = root.children().filter(|n| n.is_element() && n.tag_name().name() == name && n.tag_name().namespace() == Some(ns));
        match old.next() {
            Some(n) => edits.push(Edit { at: n.range(), seq: 0, text: new }),
            None => add.push_str(&new),
        }
        edits.extend(old.map(|n| cut(n.range())));
    }
    if !add.is_empty() {
        edits.push(match close_tag_start(t, &root) {
            Some(end) => Edit { at: end..end, seq: 1, text: add },
            None => {
                let r = root.range();
                let name = &t[r.start + 1..open_tag_name_end(t, &root)];
                Edit { at: r.end - 2..r.end, seq: 1, text: format!(">{add}</{name}>") }
            }
        });
    }
    Ok(apply(t, edits)?)
}

/// The list of content types without the parts in `gone`, and with the text part's own type.
fn fresh_types(t: &str, main: &str, as_template: bool, gone: &BTreeSet<String>) -> Result<String, No> {
    let d = parse(t)?;
    let root = d.root_element();
    let want = if as_template { CT_TEMPLATE } else { CT_DOCUMENT };
    let gone: HashSet<String> = gone.iter().map(|g| g.to_lowercase()).collect();
    let part = |n: &Node| n.attribute("PartName").map(|p| p.trim_start_matches('/').to_lowercase());
    let over = || root.children().filter(|n| n.tag_name().name() == "Override");
    let mut edits: Vec<Edit> = over().filter(|n| part(n).is_some_and(|p| gone.contains(&p))).map(|n| cut(n.range())).collect();
    let main_lower = main.to_lowercase();
    let own = over().find(|n| part(n).is_some_and(|p| p == main_lower));
    let ending = main.rsplit('.').next().unwrap_or("");
    let by_ending =
        || root.children().find(|n| n.tag_name().name() == "Default" && n.attribute("Extension").is_some_and(|e| e.eq_ignore_ascii_case(ending)));
    let now = own.or_else(by_ending).and_then(|n| n.attribute("ContentType")).unwrap_or("");
    if now != CT_DOCUMENT && now != CT_TEMPLATE {
        // A macro file under another ending, for one: Word would not open the copy.
        return Err(No::Damaged);
    }
    if now != want {
        let line = format!(r#"<Override xmlns="{NS_TYPES}" PartName="/{main}" ContentType="{want}"/>"#);
        edits.push(match own {
            Some(n) => Edit { at: n.range(), seq: 0, text: line },
            None => {
                let end = close_tag_start(t, &root).ok_or(No::Damaged)?;
                Edit { at: end..end, seq: 0, text: line }
            }
        });
    }
    Ok(apply(t, edits)?)
}

/// The text read for one copy, all parts together, unpacked: as much as a document one can comment on
/// may have. Word writes 20 to 120 bytes a word, so this is over 500,000 words.
const MAX_TEXT: u64 = 64 << 20;

type Zip<'a> = zip::ZipArchive<Cursor<&'a [u8]>>;

/// The parts read so far, and how many bytes more may be read.
struct Texts {
    parts: HashMap<String, Rc<String>>,
    left: u64,
}

impl Texts {
    fn spend(&mut self, bytes: usize) -> Result<(), No> {
        self.left = self.left.checked_sub(bytes as u64).ok_or(No::TooLarge)?;
        Ok(())
    }

    /// The text of part `name`. What comes out of the package counts, not the size it gives.
    fn load(&mut self, zip: &mut Zip<'_>, name: &str) -> Result<Rc<String>, No> {
        if let Some(t) = self.parts.get(name) {
            return Ok(t.clone());
        }
        let mut b = Vec::new();
        let read = zip.by_name(name).map_err(|_| No::Damaged)?.take(self.left.saturating_add(1)).read_to_end(&mut b);
        self.spend(b.len())?;
        read.map_err(|_| No::Damaged)?;
        let t = Rc::new(text(&b)?);
        self.parts.insert(name.to_string(), t.clone());
        Ok(t)
    }
}

/// `bytes` (a `.docx` or `.dotx`) as a new template (`as_template`) or a new document, made by `who` at `now` (ISO 8601, UTC).
pub(crate) fn make(bytes: &[u8], who: &str, now: &str, as_template: bool) -> Result<Vec<u8>, No> {
    make_within(bytes, who, now, as_template, MAX_TEXT)
}

/// [`make`], reading at most `left` bytes of text (the names of parts count each time a relation uses them).
fn make_within(bytes: &[u8], who: &str, now: &str, as_template: bool, left: u64) -> Result<Vec<u8>, No> {
    let mut zip = open(bytes)?;
    // Part names are the same whatever their case.
    let names: BTreeMap<String, String> = zip.file_names().map(|n| (n.to_lowercase(), n.to_string())).collect();
    if names.keys().any(|n| n.starts_with("_xmlsignatures/")) {
        return Err(No::Signed);
    }
    let mut texts = Texts { parts: HashMap::new(), left };

    let mut rels: Vec<Rel> = Vec::new();
    for file in names.values().filter(|n| n.to_lowercase().ends_with(".rels")) {
        let t = texts.load(&mut zip, file)?;
        let owner = owner_of(file);
        let owner = names.get(&owner.to_lowercase()).cloned().unwrap_or(owner);
        let dir = owner.rsplit_once('/').map_or("", |(d, _)| d);
        for r in parse(&t)?.descendants().filter(|n| n.tag_name().name() == "Relationship") {
            texts.spend(owner.len() + file.len() + dir.len() + r.attribute("Target").map_or(0, str::len))?;
            let external = r.attribute("TargetMode") == Some("External");
            let to = r.attribute("Target").filter(|_| !external).and_then(|to| resolve(dir, to));
            rels.push(Rel {
                owner: owner.clone(),
                file: file.clone(),
                ty: r.attribute("Type").unwrap_or("").to_string(),
                to: to.and_then(|p| names.get(&p.to_lowercase()).cloned()),
                external,
                at: r.range(),
            });
        }
    }
    let types_name = names.get("[content_types].xml").cloned().ok_or(No::Damaged)?;
    let types = texts.load(&mut zip, &types_name)?;
    let main = rels.iter().find(|r| r.owner.is_empty() && r.is(&format!("{REL}officeDocument"))).and_then(|r| r.to.clone()).ok_or(No::Damaged)?;

    // The comments: what their relations name, and any part that says it is one.
    let kept = reach(&rels, [String::new()], |r| !r.of_comments());
    let mut comments: BTreeSet<String> = BTreeSet::new();
    for r in rels.iter().filter(|r| r.of_comments() && !r.external) {
        comments.insert(r.to.clone().ok_or(No::Damaged)?);
    }
    for n in parse(&types)?
        .descendants()
        .filter(|n| n.attribute("ContentType").is_some_and(|c| COMMENT_TYPES.iter().any(|t| c.ends_with(&format!(".{t}")))))
    {
        let part = n.attribute("PartName").map(|p| p.trim_start_matches('/').to_lowercase());
        comments.extend(part.and_then(|p| names.get(&p).cloned()));
    }
    if comments.iter().any(|c| kept.contains(c)) {
        // The text itself named as the comments, say.
        return Err(No::Damaged);
    }
    let mut gone: BTreeSet<String> = reach(&rels, comments, |_| true).difference(&kept).cloned().collect();
    gone.extend(rels.iter().filter(|r| gone.contains(&r.owner)).map(|r| r.file.clone()).collect::<Vec<_>>());

    let mut new: BTreeMap<String, String> = BTreeMap::new();
    let mut cuts: BTreeMap<&str, Vec<Edit>> = BTreeMap::new();
    for r in rels.iter().filter(|r| r.of_comments() && !gone.contains(&r.file)) {
        cuts.entry(&r.file).or_default().push(cut(r.at.clone()));
    }
    for (file, edits) in cuts {
        new.insert(file.to_string(), apply(&texts.load(&mut zip, file)?, edits)?);
    }
    // The text: the document, its headers, footers and notes, and its building blocks.
    let mut bodies: BTreeMap<String, bool> = BTreeMap::from([(main.clone(), true)]);
    for r in rels.iter().filter(|r| ["header", "footer", "footnotes", "endnotes", "glossaryDocument"].iter().any(|k| r.is(&format!("{REL}{k}")))) {
        if let Some(to) = r.to.as_ref().filter(|to| kept.contains(*to)) {
            // Suggestions in a building block can't be seen or settled in the document: they don't refuse it.
            let seen = r.owner == main && !r.is(&format!("{REL}glossaryDocument"));
            *bodies.entry(to.clone()).or_default() |= seen;
        }
    }
    for (name, check) in bodies {
        let t = texts.load(&mut zip, &name)?;
        new.insert(name, without_marks(&t, check)?);
    }
    if let Some(name) = rels.iter().find(|r| r.owner == main && r.is(&format!("{REL}settings"))).and_then(|r| r.to.clone()) {
        let t = texts.load(&mut zip, &name)?;
        let edits = parse(&t)?.root_element().children().filter(|n| is(n, W, "trackRevisions")).map(|n| cut(n.range())).collect();
        new.insert(name, apply(&t, edits)?);
    }
    if let Some(name) = rels.iter().find(|r| r.owner.is_empty() && r.ty.ends_with("/metadata/core-properties")).and_then(|r| r.to.clone()) {
        let t = texts.load(&mut zip, &name)?;
        new.insert(name, fresh_core(&t, who, now)?);
    }
    new.insert(types_name, fresh_types(&types, &main, as_template, &gone)?);

    // A part that reads the same goes over as it is.
    let replace: HashMap<String, Vec<u8>> =
        new.into_iter().filter(|(n, t)| texts.parts.get(n).is_none_or(|was| **was != *t)).map(|(n, t)| (n, t.into_bytes())).collect();
    Ok(write_zip(&mut zip, &replace, &[], &gone)?)
}

#[cfg(test)]
#[path = "template_copy_tests.rs"]
pub(super) mod tests;
