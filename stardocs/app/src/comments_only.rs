//! Do two versions of a .docx differ only in their comments (card 495)? If so the page may take
//! the comments in and save over the newer file; a wrong "yes" overwrites somebody's work, so
//! everything here answers "different" when in doubt.
//!
//! The files' PARTS are compared, not the opened documents: WordCraft's reader skips what it can't
//! read and drops names it doesn't know. Every part must be the same byte for byte, except the ones
//! named in [`same`].

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Cursor, Read};

use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const REL_CORE: &str = "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
const CT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.";
const TYPES: &str = "[Content_Types].xml";
const ROOT_RELS: &str = "_rels/.rels";
/// The parts that hold comments: relationship kind, end of the content type.
const COMMENT_PARTS: [(&str, &str); 5] = [
    ("http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments", "comments+xml"),
    ("http://schemas.microsoft.com/office/2011/relationships/commentsExtended", "commentsExtended+xml"),
    ("http://schemas.microsoft.com/office/2016/09/relationships/commentsIds", "commentsIds+xml"),
    ("http://schemas.microsoft.com/office/2018/08/relationships/commentsExtensible", "commentsExtensible+xml"),
    ("http://schemas.microsoft.com/office/2011/relationships/people", "people+xml"),
];
/// Limits on what is read: parts, bytes in one part, bytes in all, XML elements, nesting.
const MAX_ENTRIES: usize = 10_000;
const MAX_PART: u64 = 64 * 1024 * 1024;
const MAX_TOTAL: u64 = 512 * 1024 * 1024;
const MAX_ELEMENTS: usize = 4_000_000;
const MAX_DEPTH: usize = 256;

/// A comment as a file has it. The same comment in two files has the same number, date AND author:
/// a number is used again after a delete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub number: u32,
    pub date: String,
    pub author: String,
    /// The text, paragraph by paragraph (tabs as '\t', line breaks as '\n').
    pub words: Vec<String>,
    pub resolved: bool,
    /// The number of the comment this one replies to.
    pub parent: Option<u32>,
    /// Stands for all that is in the comment, formatting and pictures too: another number is
    /// another content. Only for comparing within one run of the program.
    pub whole: u64,
}

/// Whether `newer` is `start` with other comments and nothing else. `start` counts in two forms:
/// as it was read, and as our own program writes it (a colleague's save rewrites a Word file).
pub fn only_comments_differ(start: &[u8], newer: &[u8]) -> bool {
    compare(start, newer).unwrap_or(false)
}

/// The comments in a .docx, by number. `Err` when any of it can't be read.
pub fn comments_in(bytes: &[u8]) -> Result<Vec<Comment>, String> {
    Package::open(bytes)?.comments()
}

fn compare(start: &[u8], newer: &[u8]) -> Result<bool, String> {
    let mut new = Package::open(newer)?;
    new.can_be_judged()?;
    let mut old = Package::open(start)?;
    old.can_be_judged()?;
    if same(&mut old, &mut new)? {
        return Ok(true);
    }
    let ours = wordcraft_engine::io::save_bytes("start.docx", &wordcraft_engine::io::open_bytes("start.docx", start)?)?;
    same(&mut Package::open(&ours)?, &mut new)
}

/// Section 3 of the plan: what may differ in each kind of part.
fn same(old: &mut Package, new: &mut Package) -> Result<bool, String> {
    let kept = |p: &Package| p.names.difference(&p.left_out).cloned().collect::<Vec<_>>();
    let names = kept(old);
    if names != kept(new) {
        return Ok(false);
    }
    // Good for both: what the roles come from is compared too.
    let roles = old.roles.clone();
    for name in &names {
        let (a, b) = (old.read(name)?, new.read(name)?);
        let equal = if a == b {
            true
        } else if name == TYPES {
            content_types(&a, &old.left_out)? == content_types(&b, &new.left_out)?
        } else if *name == roles.rels {
            same_relationships(&a, &b, &old.read(&roles.main)?)?
        } else if roles.texts.contains(name) {
            text_of(&a)? == text_of(&b)?
        } else if roles.settings.as_ref() == Some(name) {
            without(&a, &["zoom"])? == without(&b, &["zoom"])?
        } else if roles.core.as_ref() == Some(name) {
            same_details(&a, &b)?
        } else {
            false
        };
        if !equal {
            return Ok(false);
        }
    }
    Ok(true)
}

// ---------------------------------------------------------------- the package

/// Which part is what, by the relationships (names are only a habit).
#[derive(Clone, Default)]
struct Roles {
    main: String,
    /// The main document's relationships.
    rels: String,
    /// The main document, headers, footers and notes.
    texts: BTreeSet<String>,
    settings: Option<String>,
    core: Option<String>,
}

struct Package<'a> {
    zip: zip::ZipArchive<Cursor<&'a [u8]>>,
    names: BTreeSet<String>,
    roles: Roles,
    /// The comment parts, with their own relationships.
    left_out: BTreeSet<String>,
    comments: Option<String>,
    extended: Option<String>,
}

impl<'a> Package<'a> {
    fn open(bytes: &'a [u8]) -> Result<Package<'a>, String> {
        wordcraft_doc::zip_guard::check(bytes, MAX_ENTRIES as u64)?;
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "not a .docx file")?;
        // The zip reader keeps one of two equal names: the entries it lists are counted too.
        if zip.len() > MAX_ENTRIES || entries_listed(bytes) != Some(zip.len()) {
            return Err("too many parts, or two with the same name".into());
        }
        let names: BTreeSet<String> = zip.file_names().map(str::to_string).collect();
        if names.iter().map(|n| n.to_lowercase()).collect::<HashSet<_>>().len() != zip.len() {
            return Err("two parts with the same name".into());
        }
        let mut total: u64 = 0;
        for i in 0..zip.len() {
            total = total.saturating_add(zip.by_index_raw(i).map_err(|_| "a damaged part")?.size());
        }
        if total > MAX_TOTAL {
            return Err("too big".into());
        }
        let mut p = Package { zip, names, roles: Roles::default(), left_out: BTreeSet::new(), comments: None, extended: None };
        p.find_roles()?;
        Ok(p)
    }

    fn find_roles(&mut self) -> Result<(), String> {
        let root = relationships(&self.read(ROOT_RELS)?)?;
        let main = one_target(&root, &format!("{REL}officeDocument"), "")?.ok_or("no main document")?;
        let dir = main.rfind('/').map_or("", |i| &main[..=i]).to_string();
        let rels_name = rels_of(&main);
        let rels = if self.names.contains(&rels_name) { relationships(&self.read(&rels_name)?)? } else { Vec::new() };
        let mut texts = BTreeSet::from([main.clone()]);
        for kind in ["header", "footer", "footnotes", "endnotes"] {
            for r in rels.iter().filter(|r| r.kind.strip_prefix(REL) == Some(kind)) {
                texts.insert(r.part(&dir)?);
            }
        }
        // A part is left out only when its relationship AND its content type say it holds comments.
        let types = content_types(&self.read(TYPES)?, &BTreeSet::new())?;
        for (i, (kind, ct)) in COMMENT_PARTS.iter().enumerate() {
            let Some(name) = one_target(&rels, kind, &dir)? else { continue };
            if !types.contains(&("PartName".into(), format!("/{name}"), format!("{CT}{ct}"))) {
                return Err("a comment part of another kind".into());
            }
            self.read(&name)?;
            let own_rels = rels_of(&name);
            if self.names.contains(&own_rels) {
                self.read(&own_rels)?;
                self.left_out.insert(own_rels);
            }
            match i {
                0 => self.comments = Some(name.clone()),
                1 => self.extended = Some(name.clone()),
                _ => {}
            }
            self.left_out.insert(name);
        }
        let settings = one_target(&rels, &format!("{REL}settings"), &dir)?;
        let core = one_target(&root, REL_CORE, "")?;
        self.roles = Roles { main, rels: rels_name, texts, settings, core };
        Ok(())
    }

    /// Part `name`, whole and undamaged (the zip reader checks its sum at the end).
    fn read(&mut self, name: &str) -> Result<Vec<u8>, String> {
        let f = self.zip.by_name(name).map_err(|_| format!("{name} is missing or damaged"))?;
        let mut out = Vec::new();
        f.take(MAX_PART + 1).read_to_end(&mut out).map_err(|_| format!("{name} is damaged"))?;
        if out.len() as u64 > MAX_PART { Err(format!("{name} is too big")) } else { Ok(out) }
    }

    /// `Err` when it can't be said which comment is which: the file hides names or dates, or a
    /// comment has none.
    fn can_be_judged(&mut self) -> Result<(), String> {
        if let Some(name) = self.roles.settings.clone() {
            let hides = |k: &Node| matches!(k, Node::El(e) if matches!(local(&e.name), "removePersonalInformation" | "removeDateAndTime"));
            if parse(&self.read(&name)?)?.kids.iter().any(hides) {
                return Err("names or dates are hidden".into());
            }
        }
        if self.comments()?.iter().any(|c| c.date.is_empty() || c.author.is_empty()) {
            return Err("a comment without a name or date".into());
        }
        Ok(())
    }

    fn comments(&mut self) -> Result<Vec<Comment>, String> {
        let Some(name) = self.comments.clone() else { return Ok(Vec::new()) };
        let root = parse(&self.read(&name)?)?;
        let w = w_prefix(&root)?;
        let own_rels = rels_of(&name);
        let targets: BTreeMap<String, String> = if self.names.contains(&own_rels) {
            relationships(&self.read(&own_rels)?)?.into_iter().map(|r| (r.id, format!("{} {}", r.kind, r.target))).collect()
        } else {
            BTreeMap::new()
        };
        // By the id of the comment's last paragraph: resolved, the paragraph it replies to.
        let mut extra: BTreeMap<String, (bool, Option<String>)> = BTreeMap::new();
        if let Some(name) = self.extended.clone() {
            for e in parse(&self.read(&name)?)?.elements().filter(|e| local(&e.name) == "commentEx") {
                let done = match e.attr("done") {
                    None | Some("0" | "false" | "off") => false,
                    Some("1" | "true" | "on") => true,
                    Some(_) => return Err("a comment neither resolved nor open".into()),
                };
                let id = e.attr("paraId").ok_or("a comment's state without a comment")?.to_uppercase();
                if extra.insert(id, (done, e.attr("paraIdParent").map(str::to_uppercase))).is_some() {
                    return Err("two states for one comment".into());
                }
            }
        }
        let mut found: BTreeMap<u32, (Comment, Option<String>)> = BTreeMap::new();
        let mut by_para: BTreeMap<String, u32> = BTreeMap::new();
        for c in root.elements() {
            if c.name != format!("{w}:comment") {
                return Err("something else between the comments".into());
            }
            let number: u32 = c.attr("id").and_then(|v| v.trim().parse().ok()).ok_or("a comment without a number")?;
            let last = c.elements().filter(|e| e.name == format!("{w}:p")).last();
            let para = last.and_then(|p| p.attr("paraId")).map(str::to_uppercase);
            if para.as_ref().is_some_and(|p| by_para.insert(p.clone(), number).is_some()) {
                return Err("two comments with one paragraph".into());
            }
            let (resolved, parent) = para.and_then(|p| extra.get(&p).cloned()).unwrap_or_default();
            let mut words = Vec::new();
            spoken(c, &w, &mut words);
            // As in the text, by what it says: paragraph ids and relationship ids are given anew by
            // each save.
            let mut whole = c.clone();
            clean(&mut whole, &w)?;
            whole.name_targets(&targets);
            let mut hash = DefaultHasher::new();
            whole.kids.hash(&mut hash);
            let text = |name: &str| c.attr(name).map(unescape).transpose().map(Option::unwrap_or_default);
            let comment = Comment { number, date: text("date")?, author: text("author")?, words, resolved, parent: None, whole: hash.finish() };
            if found.insert(number, (comment, parent)).is_some() {
                return Err("two comments with one number".into());
            }
        }
        found
            .into_values()
            .map(|(c, parent)| match parent {
                Some(p) => by_para.get(&p).map(|n| Comment { parent: Some(*n), ..c }).ok_or_else(|| "a reply to nothing".to_string()),
                None => Ok(c),
            })
            .collect()
    }
}

/// The part that holds part `name`'s own relationships.
fn rels_of(name: &str) -> String {
    let (dir, file) = name.rfind('/').map_or(("", name), |i| name.split_at(i + 1));
    format!("{dir}_rels/{file}.rels")
}

/// How many entries the package's end record lists; `None` when it can't be read (or is zip64,
/// which a document never needs).
fn entries_listed(bytes: &[u8]) -> Option<usize> {
    let from = bytes.len().saturating_sub(22 + 65_535);
    let at = (from..bytes.len().saturating_sub(21)).rev().find(|&i| bytes.get(i..i + 4) == Some(&b"PK\x05\x06"[..]))?;
    let n = u16::from_le_bytes([*bytes.get(at + 10)?, *bytes.get(at + 11)?]);
    (n != u16::MAX).then_some(usize::from(n))
}

// ---------------------------------------------------------------- relationships, types, details

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Rel {
    kind: String,
    target: String,
    mode: Option<String>,
    id: String,
}

impl Rel {
    /// The part it names, seen from folder `dir`.
    fn part(&self, dir: &str) -> Result<String, String> {
        let path = self.target.strip_prefix('/').map_or_else(|| format!("{dir}{}", self.target), str::to_string);
        if self.mode.is_some() || path.split('/').any(|s| matches!(s, "" | "." | "..")) {
            return Err("a part outside the file".into());
        }
        Ok(path)
    }
}

fn relationships(xml: &[u8]) -> Result<Vec<Rel>, String> {
    let root = parse(xml)?;
    let mut ids = HashSet::new();
    root.elements()
        .map(|e| {
            let get = |k: &str| e.attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
            let r = Rel {
                kind: get("Type").unwrap_or_default(),
                target: get("Target").ok_or("no target")?,
                mode: get("TargetMode"),
                id: get("Id").ok_or("no id")?,
            };
            let known = 3 + usize::from(r.mode.is_some());
            if e.name != "Relationship" || e.attrs.len() != known || !e.kids.is_empty() || !ids.insert(r.id.clone()) {
                return Err("an unknown relationship".into());
            }
            Ok(r)
        })
        .collect()
}

/// The part the one relationship of `kind` names; two of them can't be judged.
fn one_target(rels: &[Rel], kind: &str, dir: &str) -> Result<Option<String>, String> {
    let mut of_kind = rels.iter().filter(|r| r.kind == kind);
    match (of_kind.next(), of_kind.next()) {
        (None, _) => Ok(None),
        (Some(r), None) => r.part(dir).map(Some),
        _ => Err(format!("two parts of kind {kind}")),
    }
}

/// The same relationships but for the comments', and every id the text `main` uses means the same.
/// The ids themselves may move: a file with comments numbers the parts after them one on.
fn same_relationships(a: &[u8], b: &[u8], main: &[u8]) -> Result<bool, String> {
    let split = |xml: &[u8]| -> Result<(Vec<Rel>, BTreeMap<String, Rel>), String> {
        let all = relationships(xml)?;
        let ids = all.iter().map(|r| (r.id.clone(), Rel { id: String::new(), ..r.clone() })).collect::<BTreeMap<_, _>>();
        let mut kept: Vec<Rel> = ids.values().filter(|r| !COMMENT_PARTS.iter().any(|(k, _)| *k == r.kind)).cloned().collect();
        kept.sort();
        Ok((kept, ids))
    };
    let ((kept_a, ids_a), (kept_b, ids_b)) = (split(a)?, split(b)?);
    let main = std::str::from_utf8(main).map_err(|_| "not UTF-8")?;
    let used = |id: &str| main.contains(&format!("\"{id}\"")) || main.contains(&format!("'{id}'"));
    Ok(kept_a == kept_b && ids_a.keys().chain(ids_b.keys()).all(|id| ids_a.get(id) == ids_b.get(id) || !used(id)))
}

/// The content types as (Extension or PartName, its value, type), without the parts in `skip`.
fn content_types(xml: &[u8], skip: &BTreeSet<String>) -> Result<BTreeSet<(String, String, String)>, String> {
    let root = parse(xml)?;
    let mut out = BTreeSet::new();
    for e in root.elements() {
        let [(key, value), (ct, kind)] = e.attrs.as_slice() else { return Err("an unknown content type".into()) };
        let known = matches!((e.name.as_str(), key.as_str()), ("Default", "Extension") | ("Override", "PartName")) && ct == "ContentType";
        if !known || !e.kids.is_empty() {
            return Err("an unknown content type".into());
        }
        if !(key == "PartName" && value.strip_prefix('/').is_some_and(|n| skip.contains(n)))
            && !out.insert((key.clone(), value.clone(), kind.clone()))
        {
            return Err("a content type given twice".into());
        }
    }
    Ok(out)
}

/// The document's details: our save writes the saved date, who saved and the count, and fills in
/// the creation date only when `old` has none.
fn same_details(old: &[u8], new: &[u8]) -> Result<bool, String> {
    let mut skip = vec!["modified", "lastModifiedBy", "revision"];
    if !parse(old)?.elements().any(|e| local(&e.name) == "created" && !e.kids.is_empty()) {
        skip.push("created");
    }
    Ok(without(old, &skip)? == without(new, &skip)?)
}

/// A part without the elements straight under its root that have one of these names.
fn without(xml: &[u8], names: &[&str]) -> Result<El, String> {
    let mut root = parse(xml)?;
    root.kids.retain(|k| !matches!(k, Node::El(e) if names.contains(&local(&e.name))));
    root.drop_layout();
    Ok(root)
}

// ---------------------------------------------------------------- text

/// What a comment mark cuts in two around it; only neighbours equal in all else are joined again.
const CUT: [&str; 6] = ["r", "hyperlink", "ins", "del", "moveFrom", "moveTo"];
/// Suggested changes: counted through anew in each save, and nothing refers to the number.
const COUNTED: [&str; 7] = ["ins", "del", "moveFrom", "moveTo", "rPrChange", "pPrChange", "sectPrChange"];

/// A text part without its comment marks, neighbours cut in two around one joined.
fn text_of(xml: &[u8]) -> Result<El, String> {
    let mut root = parse(xml)?;
    let w = w_prefix(&root)?;
    clean(&mut root, &w)?;
    Ok(root)
}

fn clean(el: &mut El, w: &str) -> Result<(), String> {
    el.drop_layout();
    let mut kids: Vec<Node> = Vec::with_capacity(el.kids.len());
    for kid in std::mem::take(&mut el.kids) {
        let Node::El(mut e) = kid else {
            kids.push(kid);
            continue;
        };
        if is(&e, w, "commentRangeStart") || is(&e, w, "commentRangeEnd") {
            continue;
        }
        if e.attrs.iter().any(|(k, v)| (v == W) != (k.strip_prefix("xmlns:") == Some(w))) {
            return Err("names that mean something else further on".into());
        }
        if is(&e, w, "r") {
            e.drop_layout();
            let all = e.kids.len();
            e.kids.retain(|k| !matches!(k, Node::El(c) if is(c, w, "commentReference")));
            // A run that held only the mark goes with it.
            if e.kids.len() < all && e.kids.iter().all(|k| matches!(k, Node::El(c) if is(c, w, "rPr"))) {
                continue;
            }
        }
        if COUNTED.iter().any(|n| is(&e, w, n)) {
            e.attrs.retain(|(k, _)| k.strip_prefix(w) != Some(":id"));
        }
        clean(&mut e, w)?;
        if is(&e, w, "t") || is(&e, w, "delText") {
            e.show_text();
        }
        add(&mut kids, Node::El(e), w);
    }
    el.kids = kids;
    Ok(())
}

/// Puts `kid` after `kids`; two neighbouring texts are one text, two halves of one thing one.
fn add(kids: &mut Vec<Node>, kid: Node, w: &str) {
    let Node::El(mut e) = kid else { return kids.push(kid) };
    let format = |e: &El| e.elements().find(|c| is(c, w, "rPr")).cloned();
    match kids.last_mut() {
        Some(Node::El(before)) if before.name == e.name && before.attrs == e.attrs => {
            if is(&e, w, "t") || is(&e, w, "delText") {
                before.kids.append(&mut e.kids);
                return before.join_text();
            }
            if CUT.iter().any(|n| is(&e, w, n)) && format(before) == format(&e) {
                e.kids.retain(|k| !matches!(k, Node::El(c) if is(c, w, "rPr")));
                return e.kids.into_iter().for_each(|k| add(&mut before.kids, k, w));
            }
        }
        _ => {}
    }
    kids.push(Node::El(e));
}

fn is(e: &El, w: &str, name: &str) -> bool {
    e.name.strip_prefix(w).and_then(|n| n.strip_prefix(':')) == Some(name)
}

/// A comment's words, one entry per paragraph.
fn spoken(el: &El, w: &str, out: &mut Vec<String>) {
    for e in el.elements() {
        let said = match e.name.strip_prefix(w).and_then(|n| n.strip_prefix(':')) {
            Some("p") => {
                out.push(String::new());
                None
            }
            Some("t") => {
                let mut t = e.clone();
                t.show_text();
                Some(t.kids.into_iter().filter_map(|k| if let Node::Text(t) = k { Some(t) } else { None }).collect())
            }
            Some("tab") if el.name.ends_with(":r") => Some("\t".to_string()),
            Some("br" | "cr") => Some("\n".to_string()),
            Some("noBreakHyphen") => Some("-".to_string()),
            _ => None,
        };
        if let (Some(said), Some(p)) = (said, out.last_mut()) {
            p.push_str(&said);
        }
        spoken(e, w, out);
    }
}

// ---------------------------------------------------------------- XML, names and values as written

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct El {
    name: String,
    /// Names and values as they stand in the file.
    attrs: Vec<(String, String)>,
    kids: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Node {
    El(El),
    Text(String),
}

impl El {
    /// Relationship ids become what they stand for, and paragraph ids go.
    fn name_targets(&mut self, targets: &BTreeMap<String, String>) {
        self.attrs.retain(|(k, _)| !matches!(local(k), "paraId" | "textId"));
        for (_, v) in &mut self.attrs {
            if let Some(t) = targets.get(v) {
                v.clone_from(t);
            }
        }
        for k in &mut self.kids {
            if let Node::El(e) = k {
                e.name_targets(targets);
            }
        }
    }

    fn elements(&self) -> impl Iterator<Item = &El> {
        self.kids.iter().filter_map(|k| if let Node::El(e) = k { Some(e) } else { None })
    }

    /// The attribute with this name, whatever its prefix.
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| local(k) == name).map(|(_, v)| v.as_str())
    }

    /// White space between elements is only how the file is laid out.
    fn drop_layout(&mut self) {
        if self.elements().next().is_some() {
            self.kids.retain(|k| !matches!(k, Node::Text(t) if t.trim_matches(BLANK).is_empty()));
        }
    }

    /// A text as Word shows it: without xml:space="preserve" its outer spaces don't count.
    fn show_text(&mut self) {
        let before = self.attrs.len();
        self.attrs.retain(|(k, v)| !(k == "xml:space" && v == "preserve"));
        if self.attrs.len() == before {
            for k in &mut self.kids {
                if let Node::Text(t) = k {
                    *t = t.trim_matches(BLANK).to_string();
                }
            }
        }
        // So a text already shown is not cut again when its run is joined to the next.
        self.attrs.push(("xml:space".into(), "preserve".into()));
        self.join_text();
    }

    /// Neighbouring pieces of text become one; an empty text says nothing.
    fn join_text(&mut self) {
        let mut out: Vec<Node> = Vec::with_capacity(self.kids.len());
        for k in std::mem::take(&mut self.kids) {
            match (out.last_mut(), k) {
                (Some(Node::Text(a)), Node::Text(b)) => a.push_str(&b),
                (_, Node::Text(t)) if t.is_empty() => {}
                (_, k) => out.push(k),
            }
        }
        self.kids = out;
    }
}

/// XML's own white space (a no-break space is a letter like any other).
const BLANK: [char; 4] = [' ', '\t', '\r', '\n'];

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// The one prefix the root gives WordprocessingML's names.
fn w_prefix(root: &El) -> Result<String, String> {
    let mut bound = root.attrs.iter().filter(|(_, v)| v == W);
    match (bound.next().and_then(|(k, _)| k.strip_prefix("xmlns:")), bound.next()) {
        (Some(w), None) => Ok(w.to_string()),
        _ => Err("names given in an unknown way".into()),
    }
}

fn unescape(raw: &str) -> Result<String, String> {
    quick_xml::escape::unescape(raw).map(|s| s.into_owned()).map_err(|_| "an unknown character".into())
}

fn parse(bytes: &[u8]) -> Result<El, String> {
    let text = std::str::from_utf8(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)).map_err(|_| "not UTF-8")?;
    let bad = |_| "not readable XML".to_string();
    let mut reader = quick_xml::Reader::from_str(text);
    // Above the root element: an element that is never closed.
    let mut open: Vec<El> = vec![El { name: String::new(), attrs: Vec::new(), kids: Vec::new() }];
    let mut count = 0;
    loop {
        let event = reader.read_event().map_err(|_| "not readable XML")?;
        let top = open.last_mut().ok_or("not readable XML")?;
        match event {
            Event::Start(e) => {
                let el = element(&e)?;
                open.push(el);
                count += 1;
            }
            Event::Empty(e) => {
                top.kids.push(Node::El(element(&e)?));
                count += 1;
            }
            Event::End(_) => {
                let el = open.pop().ok_or("not readable XML")?;
                open.last_mut().ok_or("not readable XML")?.kids.push(Node::El(el));
            }
            Event::Text(t) => top.push_text(&t.xml_content(XmlVersion::Explicit1_0).map_err(|_| "not readable XML")?),
            Event::CData(t) => top.push_text(&t.xml_content(XmlVersion::Explicit1_0).map_err(|_| "not readable XML")?),
            Event::GeneralRef(r) => {
                let c = match r.resolve_char_ref().map_err(bad)? {
                    Some(c) => c.to_string(),
                    None => {
                        let name = r.decode().map_err(|_| "not readable XML")?;
                        quick_xml::escape::resolve_predefined_entity(&name).ok_or("an unknown character")?.to_string()
                    }
                };
                top.push_text(&c);
            }
            Event::Decl(_) => {}
            Event::Eof => break,
            // Never in a file of Word's or ours.
            Event::Comment(_) | Event::PI(_) | Event::DocType(_) => return Err("something unknown in the XML".into()),
        }
        if count > MAX_ELEMENTS || open.len() > MAX_DEPTH {
            return Err("too big".into());
        }
    }
    let mut above = open.pop().filter(|_| open.is_empty()).ok_or("cut off")?;
    above.drop_layout();
    match (above.kids.pop(), above.kids.is_empty()) {
        (Some(Node::El(root)), true) => Ok(root),
        _ => Err("not one root element".into()),
    }
}

impl El {
    fn push_text(&mut self, t: &str) {
        match self.kids.last_mut() {
            Some(Node::Text(before)) => before.push_str(t),
            _ => self.kids.push(Node::Text(t.to_string())),
        }
    }
}

fn element(e: &BytesStart) -> Result<El, String> {
    let utf8 = |b: &[u8]| std::str::from_utf8(b).map(str::to_string).map_err(|_| "not UTF-8".to_string());
    let attrs = e
        .attributes()
        .map(|a| {
            let a = a.map_err(|_| "not readable XML")?;
            Ok((utf8(a.key.as_ref())?, utf8(&a.value)?))
        })
        .collect::<Result<_, String>>()?;
    Ok(El { name: utf8(e.name().as_ref())?, attrs, kids: Vec::new() })
}

#[cfg(test)]
#[path = "comments_only_tests.rs"]
pub(crate) mod tests;
