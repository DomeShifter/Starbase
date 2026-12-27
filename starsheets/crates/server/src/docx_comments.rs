//! A commenter's save, rebuilt on the server (commenting.rs). The file a commenter's editor
//! sends is never kept: it is only read for the commenter's own comment changes, which are
//! written into the server's copy of the document. Every other byte of the result comes from the
//! server's copy, so nothing else a commenter sends (text, formatting, pictures, links, settings,
//! macros, properties, other parts) can reach the document.
//!
//! What is taken from the sent file ([`merge`]):
//!
//! - **New comments and replies**: comments whose id the server's copy doesn't have. Only their
//!   text is taken, written as plain paragraphs (no formatting, links or pictures); the author,
//!   initials and date are the server's (the signed-in person, now). A reply's parent comes from
//!   `commentsExtended.xml`. Where a comment sits comes from its `commentRangeStart` /
//!   `commentRangeEnd` marks in the sent document: each is turned into (paragraph number, characters
//!   before it), and the marks are put at that place in the server's document, splitting a run if
//!   they fall inside one. The texts are compared by their letters, since the program writes a file in
//!   its own way, and a paragraph that still reads otherwise is looked for by the shared rule
//!   ([`comment_place`]), never on other text. A comment on no letters (a picture, a date alone, an empty
//!   paragraph, a symbol) has a place only where the paragraphs around it are alike in their objects too
//!   ([`Both::find`]). A reply without marks of its own goes beside its parent's. One whose place can't be
//!   told (no marks, in a text box or a note) is kept without a place and named in [`Merged::no_place`],
//!   never left out (card 495).
//! - **The commenter's own comments** (ones the server recorded them adding this way, still
//!   under their name; a display name alone could be copied): new text, resolved or not, or
//!   deleted (with their marks, their entries in commentsIds / commentsExtensible, and the
//!   author's entry in people.xml once they have no comment left), unless a reply that stays
//!   hangs on it. An edited comment keeps its date, which is part of how the server knows it is
//!   theirs (commenting.rs).
//! - **Ids**: the server gives every new comment its own id, one past the largest comment id
//!   used in the document's text, comments, headers, footers and notes (marks included),
//!   whatever id the commenter's file gave it, so a new comment can never take or touch someone
//!   else's. Word reads ids as signed 32-bit numbers, so none goes past `i32::MAX`. The ids that
//!   differ from the sent ones are in [`Merged::ids`] (sent → server); the commenter's program
//!   keeps them and sends them with every later save ([`Me::alias`]), so its own ids never have
//!   to change: a sent id named there is read as the server's.
//!
//! What the person changed and may not is never dropped in silence (cards 482 and 495): a change to
//! somebody else's comment refuses the save when there is nothing else in it, and is named in
//! [`Merged::left_out`] when there is. Other text never refuses it (a person who may only comment can't
//! type any, so it is the program's own rewriting) and is never taken: [`other_text`] says whether there
//! is any. It reads the body's letters, and apart from them its pictures, other objects and symbols (that
//! they are there, not which). Blank paragraphs, spaces, formatting, notes, headers and text boxes are
//! ignored unsaid, as everything else in the sent file is.
//! After building, the server's text is checked to be unchanged (a guard against a mistake here).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{Cursor, Read, Write};

use roxmltree::{Document, Node, ParsingOptions};
use starbase_design::comment_place::{self, Found, Span, Spot};

pub(super) const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
/// The same in a "Strict Open XML" file: another name for each of these two, the elements are the same.
const W_STRICT: &str = "http://purl.oclc.org/ooxml/wordprocessingml/main";
pub(super) const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
pub(super) const REL_STRICT: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships/";
const W14: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const W15: &str = "http://schemas.microsoft.com/office/word/2012/wordml";
const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const REL_DOC: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
pub(super) const REL_COMMENTS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";
pub(super) const REL_COMMENTS_EX: &str = "http://schemas.microsoft.com/office/2011/relationships/commentsExtended";
const CT_COMMENTS: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml";
const CT_COMMENTS_EX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.commentsExtended+xml";
pub(super) const REL_COMMENTS_IDS: &str = "http://schemas.microsoft.com/office/2016/09/relationships/commentsIds";
pub(super) const REL_COMMENTS_EXT: &str = "http://schemas.microsoft.com/office/2018/08/relationships/commentsExtensible";
pub(super) const REL_PEOPLE: &str = "http://schemas.microsoft.com/office/2011/relationships/people";
const W16CID: &str = "http://schemas.microsoft.com/office/word/2016/wordml/cid";
const W16CEX: &str = "http://schemas.microsoft.com/office/word/2018/wordml/cex";

/// Limits on what is read: parts in a file, bytes in one part, XML nodes, nesting, comments.
const MAX_ENTRIES: usize = 10_000;
const MAX_PART: u64 = 64 * 1024 * 1024;
const MAX_NODES: u32 = 4_000_000;
const MAX_DEPTH: usize = 256;
/// Attributes in one tag, names for namespaces in a part, and those names times the places that declare one.
const MAX_ATTRS: usize = 1_000;
const MAX_NS: usize = 500;
const MAX_NS_USES: usize = 50_000_000;
const MAX_NEW: usize = 500;
/// Bytes read, all parts together, when looking for the largest comment id in use.
const MAX_SCAN: u64 = 64 * 1024 * 1024;
/// The largest comment id Word reads (a signed 32-bit number).
const MAX_ID: u32 = 0x7FFF_FFFF;
const MAX_COMMENT_CHARS: usize = 20_000;
/// Paragraphs in one comment.
const MAX_COMMENT_PARAS: usize = 200;
/// Bytes of the sent comment parts read (they are small: a lot of text is a few hundred KB).
const MAX_COMMENT_PART: usize = 4 * 1024 * 1024;
/// How much one save may make the document bigger, in bytes.
const MAX_GROWTH: usize = 2 * 1024 * 1024;
/// Comments one person may have added to one document this way.
pub const MAX_OWNED: usize = 2_000;

/// Who is commenting, as the comments will say, and which comments are theirs.
pub struct Me {
    pub name: String,
    pub initials: String,
    /// ISO 8601, UTC.
    pub date: String,
    /// The comments the server recorded this person adding to this document: id → the date
    /// the server gave it (an id alone can be used again for someone else's comment).
    pub own: HashMap<u32, String>,
    /// The commenter's program's ids for comments the server gave other ids in earlier saves:
    /// sent id → the server's (from earlier [`Merged::ids`]).
    pub alias: BTreeMap<u32, u32>,
}

/// A rebuilt document, and the comments it added and deleted (for the record of whose they are).
#[derive(Debug, PartialEq)]
pub struct Merged {
    pub bytes: Vec<u8>,
    /// This person's comments in the result: id → date (the new record of whose they are).
    pub own: HashMap<u32, String>,
    /// New comments whose id on the server isn't the one sent: sent id → the server's. The
    /// sent id is the commenter's program's own (before [`Me::alias`]); an entry mapping an id to
    /// itself means "no longer renamed".
    pub ids: BTreeMap<u32, u32>,
    pub left_out: LeftOut,
    /// New comments kept without a place in the text, by the sent file's ids.
    pub no_place: Vec<u32>,
}

/// Changes to comments that are not this person's to change, by the sent file's ids. ("Changed" is
/// by the words: the program writes other people's comments again in its own way.)
#[derive(Debug, Default, PartialEq)]
pub struct LeftOut {
    /// Also their own, when somebody else's reply hangs on it.
    pub deleted: Vec<u32>,
    pub changed: Vec<u32>,
    pub resolved: Vec<u32>,
}

impl LeftOut {
    /// Why it can't be saved (`None`: nothing was left out).
    fn why(&self) -> Option<String> {
        let what = [
            (&self.deleted, "delete your own comments that nobody else answered"),
            (&self.changed, "change your own comments"),
            (&self.resolved, "resolve your own comments"),
        ];
        let said: Vec<&str> = what.iter().filter(|(ids, _)| !ids.is_empty()).map(|(_, may)| *may).collect();
        (!said.is_empty()).then(|| format!("you can only {}", said.join(", and ")))
    }
}

/// What differs from the server's file in the body of the sent one: the text, by its paragraphs' letters,
/// and the text or its objects ([`Letters::seen`]). Both when one can't be read: then nobody can say it is the same.
pub fn other_text(server: &[u8], sent: &[u8]) -> (bool, bool) {
    let paras = |file: &[u8], main: Option<&str>| -> Result<Vec<Letters>, String> {
        let mut zip = open(file)?;
        let name = match main {
            Some(n) => n.to_string(),
            None => main_part(&mut zip)?,
        };
        let doc = text(&read(&mut zip, &name)?.ok_or("no text part")?)?;
        let d = parse(&doc)?;
        Ok(walk(&d)?.0.iter().map(letters).collect())
    };
    let (Ok(a), Ok(b)) = (paras(server, None), paras(sent, Some("word/document.xml"))) else { return (true, true) };
    let differs = |of: fn(&Letters) -> &String| a.iter().map(of).filter(|t| !t.is_empty()).ne(b.iter().map(of).filter(|t| !t.is_empty()));
    (differs(|p| &p.text), differs(|p| &p.seen))
}

/// The name of the package's text part.
fn main_part(zip: &mut zip::ZipArchive<Cursor<&[u8]>>) -> Result<String, String> {
    let rels = read(zip, "_rels/.rels")?;
    Ok(rels.as_deref().and_then(|r| target_of(r, "", REL_DOC)).unwrap_or_else(|| "word/document.xml".into()))
}

/// The server's document with the commenter's comment changes from `sent`, or `None` when there
/// are none. `Err` says why the save can't be kept.
pub fn merge(server: &[u8], sent: &[u8], me: &Me) -> Result<Option<Merged>, String> {
    let mut szip = open(server).map_err(|e| format!("the document on the server can't be read ({e})"))?;
    let mut uzip = open(sent)?;
    // The server's parts: the main document, its comments and their extra state.
    let main = main_part(&mut szip)?;
    let dir = main.rsplit_once('/').map_or(String::new(), |(d, _)| format!("{d}/"));
    let rels_name = format!("{dir}_rels/{}.rels", main.rsplit('/').next().unwrap_or("document.xml"));
    let doc_rels = read(&mut szip, &rels_name)?;
    let c_name = doc_rels.as_deref().and_then(|r| target_of(r, &dir, REL_COMMENTS));
    let x_name = doc_rels.as_deref().and_then(|r| target_of(r, &dir, REL_COMMENTS_EX));
    let s_doc = read(&mut szip, &main)?.ok_or("the document on the server has no text part")?;
    let s_com = match &c_name {
        Some(n) => read(&mut szip, n)?,
        None => None,
    };
    let s_ext = match &x_name {
        Some(n) => read(&mut szip, n)?,
        None => None,
    };
    // The sent file, as Starbase Docs writes it.
    let u_doc = read(&mut uzip, "word/document.xml")?.ok_or("not a document")?;
    let u_com = read(&mut uzip, "word/comments.xml")?;
    let u_ext = read(&mut uzip, "word/commentsExtended.xml")?;
    if u_com.as_ref().map_or(0, Vec::len) > MAX_COMMENT_PART || u_ext.as_ref().map_or(0, Vec::len) > MAX_COMMENT_PART {
        return Err("too many comments at once".into());
    }

    let s_doc = text(&s_doc)?;
    let s_com = s_com.as_deref().map(text).transpose()?;
    let s_ext = s_ext.as_deref().map(text).transpose()?;
    let u_doc = text(&u_doc)?;
    let u_com = u_com.as_deref().map(text).transpose()?;
    let u_ext = u_ext.as_deref().map(text).transpose()?;

    let s_comments = match &s_com {
        // The program gives such a comment a number of its own: whose it is could not be told any more.
        Some(t) => comments(&parse(t)?).ok_or("two comments in this document have the same number, or one has a number that can't be read")?,
        None => BTreeMap::new(),
    };
    let u_comments = match &u_com {
        // One of them would be left out.
        Some(t) => comments(&parse(t)?).ok_or("a comment can't be read")?,
        None => BTreeMap::new(),
    };
    // The sent ids as the server's (`me.alias`), and back (for the reply).
    let taken = s_comments.keys().next_back().copied();
    let to_server = rename(&me.alias, u_comments.keys().copied().collect(), taken)?;
    let targets: HashSet<u32> = me.alias.values().copied().collect();
    // A mark whose comment isn't sent: named in the alias, or ignored if it has a server id.
    let mark_id = |id: u32| match me.alias.get(&id) {
        Some(t) => Some(*t),
        None => (!targets.contains(&id)).then_some(id),
    };
    let back: HashMap<u32, u32> = to_server.iter().map(|(sent, id)| (*id, *sent)).collect();
    let u_comments: BTreeMap<u32, Comment> = u_comments.into_iter().map(|(k, c)| (to_server.get(&k).copied().unwrap_or(k), c)).collect();
    let s_extra = match &s_ext {
        Some(t) => extended(&parse(t)?),
        None => HashMap::new(),
    };
    let u_extra = u_ext.as_deref().map(|t| parse(t).map(|d| extended(&d))).transpose()?;

    // Parent and done, by comment id.
    let s_pid: HashMap<u32, String> = s_comments.iter().filter_map(|(id, c)| Some((*id, c.para_id.clone()?))).collect();
    let s_by_pid: HashMap<&str, u32> = s_pid.iter().map(|(id, p)| (p.as_str(), *id)).collect();
    let s_state = |id: u32| s_pid.get(&id).and_then(|p| s_extra.get(p));
    let s_parent = |id: u32| s_state(id).and_then(|e| e.parent.as_deref()).and_then(|p| s_by_pid.get(p).copied());
    let u_by_pid: HashMap<&str, u32> = u_comments.iter().filter_map(|(id, c)| Some((c.para_id.as_deref()?, *id))).collect();
    let u_state = |id: u32| -> Option<&Extra> { u_extra.as_ref()?.get(u_comments.get(&id)?.para_id.as_ref()?) };
    let u_parent = |id: u32| u_state(id).and_then(|e| e.parent.as_deref()).and_then(|p| u_by_pid.get(p).copied());

    let mine = |id: &u32| me.own.get(id).is_some_and(|date| s_comments.get(id).is_some_and(|c| !c.date.is_empty() && c.date == *date));
    let new: Vec<u32> = u_comments.keys().filter(|id| !s_comments.contains_key(id)).copied().collect();
    if new.len() > MAX_NEW {
        return Err("too many new comments at once".into());
    }
    // Own comments gone from the sent file are deleted, unless a reply that stays (or a new one)
    // hangs on them: each kept reply keeps its parent, and so on up (one pass, a worklist).
    let mut deleted: BTreeSet<u32> = s_comments.keys().filter(|id| mine(id) && !u_comments.contains_key(id)).copied().collect();
    let mut stay: Vec<(u32, Option<u32>)> = s_comments.keys().filter(|c| !deleted.contains(c)).map(|c| (*c, s_parent(*c))).collect();
    stay.extend(new.iter().map(|c| (*c, u_parent(*c))));
    while let Some((_, parent)) = stay.pop() {
        if let Some(p) = parent
            && deleted.remove(&p)
        {
            stay.push((p, s_parent(p)));
        }
    }
    // A new reply's parent: an existing comment that stays, or a new one that is no reply itself.
    let parent_ok = |id: u32| -> Option<u32> {
        let p = u_parent(id).filter(|p| *p != id)?;
        let existing = s_comments.contains_key(&p) && !deleted.contains(&p);
        let new_top = new.contains(&p) && u_parent(p).is_none();
        (existing || new_top).then_some(p)
    };
    let edited: BTreeMap<u32, Vec<String>> = s_comments
        .iter()
        .filter(|(id, c)| mine(id) && u_comments.get(id).is_some_and(|u| u.paras != c.paras))
        .filter_map(|(id, _)| Some((*id, u_comments.get(id)?.paras.clone())))
        .collect();
    let done_changed: BTreeMap<u32, bool> = s_comments
        .keys()
        .filter(|id| mine(id) && u_comments.contains_key(id))
        .filter_map(|id| {
            let u = u_state(*id)?.done;
            (u != s_state(*id).is_some_and(|e| e.done)).then_some((*id, u))
        })
        .collect();
    let long = |id: &u32| {
        u_comments
            .get(id)
            .is_some_and(|c| c.paras.len() > MAX_COMMENT_PARAS || c.paras.iter().map(|p| p.chars().count()).sum::<usize>() > MAX_COMMENT_CHARS)
    };
    if me.own.len() + new.len() > MAX_OWNED {
        return Err("you have too many comments on this document".into());
    }
    if new.iter().chain(edited.keys()).any(long) {
        return Err("a comment is too long".into());
    }
    // Somebody else's, changed in the sent file (by the sent file's ids).
    let ours: HashMap<u32, u32> = me.alias.iter().map(|(sent, id)| (*id, *sent)).collect();
    let sent_id = |id: u32| back.get(&id).or_else(|| ours.get(&id)).copied().unwrap_or(id);
    let theirs = |differs: &dyn Fn(u32, &Comment, &Comment) -> bool| -> Vec<u32> {
        let both = s_comments.iter().filter(|(id, _)| !mine(id)).filter_map(|(id, s)| Some((*id, s, u_comments.get(id)?)));
        both.filter(|(id, s, u)| differs(*id, s, u)).map(|(id, ..)| sent_id(id)).collect()
    };
    let left_out = LeftOut {
        deleted: s_comments.keys().filter(|id| !u_comments.contains_key(id) && !deleted.contains(id)).map(|id| sent_id(*id)).collect(),
        changed: theirs(&|_, s, u| !same_words(s, u)),
        // A thread is resolved by its first comment.
        resolved: theirs(&|id, _, _| s_parent(id).is_none() && u_state(id).is_some_and(|u| u.done != s_state(id).is_some_and(|s| s.done))),
    };
    if new.is_empty() && deleted.is_empty() && edited.is_empty() && done_changed.is_empty() {
        return left_out.why().map_or(Ok(None), Err);
    }

    // ---- document.xml: take out the deleted comments' marks, then put in the new ones.
    let s_parsed = parse(&s_doc)?;
    let w = prefix_of(&s_parsed, W).ok_or("this document's layout isn't supported for comments")?;
    let strict = s_parsed.root_element().tag_name().namespace() == Some(W_STRICT);
    let (s_paras, _) = walk(&s_parsed)?;
    let s_texts: Vec<String> = s_paras.iter().map(|p| p.text.clone()).collect();
    let mut edits = Vec::new();
    for n in s_parsed.descendants().filter(|n| is(n, W, "commentRangeStart") || is(n, W, "commentRangeEnd") || is(n, W, "commentReference")) {
        let Some(id) = attr_id(&n) else { continue };
        if !deleted.contains(&id) {
            continue;
        }
        // A run holding only the reference goes with it.
        let whole_run = is(&n, W, "commentReference")
            && n.parent().is_some_and(|r| is(&r, W, "r") && r.children().filter(Node::is_element).all(|c| c == n || is(&c, W, "rPr")));
        let target = if whole_run { n.parent().unwrap_or(n) } else { n };
        edits.push(Edit { at: target.range(), seq: 0, text: String::new() });
    }
    let doc1 = apply(&s_doc, edits)?;
    drop(s_parsed);

    let d1 = parse(&doc1)?;
    let (d1_paras, _) = walk(&d1)?;
    let u_parsed = parse(&u_doc)?;
    let (u_paras, u_marks) = walk(&u_parsed)?;
    // Where each new comment goes: (paragraph, characters before) of its start and end.
    let mut first_mark: HashMap<(u32, bool), Option<Place>> = HashMap::new();
    for m in &u_marks {
        let Some(id) = to_server.get(&m.id).copied().or_else(|| mark_id(m.id)) else { continue };
        first_mark.entry((id, m.start)).or_insert(m.para.map(|p| (p, m.off)));
    }
    let mut places: BTreeMap<u32, (Place, Place)> = BTreeMap::new();
    let of = |paras: &[Para]| paras.iter().map(letters).collect::<Vec<Letters>>();
    let (theirs, ours) = (of(&u_paras), of(&d1_paras));
    let both = Both::of(&theirs, &ours);
    for id in &new {
        let find = |start: bool| first_mark.get(&(*id, start)).copied().flatten();
        if let (Some(a), Some(b)) = (find(true), find(false))
            && a <= b
            && let Some(at) = both.find(a, b)
        {
            places.insert(*id, at);
        }
    }
    // Every new comment is kept: at its place, a reply beside its parent, else without a place.
    let keep = &new;
    let mut beside: Vec<(u32, u32)> = Vec::new(); // (reply, existing parent)
    for id in keep {
        if places.contains_key(id) {
            continue;
        }
        match parent_ok(*id) {
            Some(p) if places.contains_key(&p) => {
                let at = places[&p];
                places.insert(*id, at);
            }
            Some(p) if s_comments.contains_key(&p) => beside.push((*id, p)),
            _ => {}
        }
    }
    // The server's ids for the new comments: one past the largest used, in order (looked for
    // only when there are new comments: it reads several parts).
    let used_max = if keep.is_empty() { None } else { largest_id(&mut szip)? };
    let mut sid_of: HashMap<u32, u32> = HashMap::new();
    let mut next = used_max.map_or(Some(0), |m| m.checked_add(1));
    for id in keep {
        let n = next.filter(|n| *n <= MAX_ID).ok_or("no free comment id")?;
        sid_of.insert(*id, n);
        next = n.checked_add(1);
    }
    let sid = |id: u32| sid_of.get(&id).copied().unwrap_or(id);
    let mut cuts: Vec<Cut> = Vec::new();
    for (seq, id) in keep.iter().enumerate() {
        if let Some((a, b)) = places.get(id) {
            let n = sid(*id);
            cuts.push(Cut { para: a.0, off: a.1, seq: (0, seq), xml: format!("<{w}:commentRangeStart {w}:id=\"{n}\"/>") });
            cuts.push(Cut { para: b.0, off: b.1, seq: (1, seq), xml: end_marks(&w, n) });
        }
    }
    let mut edits = place(&doc1, &d1_paras, &cuts)?;
    // The existing comments' marks, found in one pass.
    let mut starts: HashMap<u32, Node> = HashMap::new();
    let mut refruns: HashMap<u32, Node> = HashMap::new();
    if !beside.is_empty() {
        for n in d1.descendants() {
            if is(&n, W, "commentRangeStart")
                && let Some(id) = attr_id(&n)
            {
                starts.entry(id).or_insert(n);
            } else if is(&n, W, "commentReference")
                && let Some(id) = attr_id(&n)
                && let Some(r) = n.parent().filter(|r| is(r, W, "r"))
            {
                refruns.entry(id).or_insert(r);
            }
        }
    }
    let mut no_place: BTreeSet<u32> = keep.iter().filter(|id| !places.contains_key(id)).copied().collect();
    for (seq, (id, parent)) in beside.iter().enumerate() {
        if let (Some(s), Some(r)) = (starts.get(parent), refruns.get(parent)) {
            no_place.remove(id);
            let seq = 1000 + seq as u32;
            let n = sid(*id);
            edits.push(Edit { at: s.range().end..s.range().end, seq, text: format!("<{w}:commentRangeStart {w}:id=\"{n}\"/>") });
            edits.push(Edit { at: r.range().end..r.range().end, seq, text: end_marks(&w, n) });
        }
    }
    let doc2 = apply(&doc1, edits)?;
    drop(u_parsed);
    // The guard: the text reads exactly as on the server.
    let check = parse(&doc2)?;
    let (check_paras, _) = walk(&check)?;
    if check_paras.iter().map(|p| &p.text).ne(s_texts.iter()) {
        return Err("internal error: the comment marks would have changed the text".into());
    }

    // ---- comments.xml: new comments, edited and deleted own ones, paragraph ids for parents.
    let mut taken: HashSet<String> = HashSet::new();
    collect_para_ids(&doc2, &mut taken);
    if let Some(t) = &s_com {
        collect_para_ids(t, &mut taken);
    }
    let mut fresh = || fresh_id(&mut taken);
    let mut pid_of: HashMap<u32, String> = s_pid.clone();
    let mut need_pid: HashSet<u32> = HashSet::new();
    for id in keep {
        pid_of.insert(*id, fresh());
    }
    for id in edited.keys() {
        pid_of.entry(*id).or_insert_with(&mut fresh);
    }
    let parent_of_new: HashMap<u32, u32> = keep.iter().filter_map(|id| Some((*id, parent_ok(*id)?))).collect();
    for p in parent_of_new.values() {
        if !s_pid.contains_key(p) && s_comments.contains_key(p) && !edited.contains_key(p) {
            pid_of.entry(*p).or_insert_with(&mut fresh);
            need_pid.insert(*p);
        }
    }
    for id in done_changed.keys() {
        if !s_pid.contains_key(id) && !edited.contains_key(id) {
            pid_of.entry(*id).or_insert_with(&mut fresh);
            need_pid.insert(*id);
        }
    }
    // An edited comment keeps its date (part of how the server knows it is theirs).
    let new_comment = |w: &str, w14: &str, id: u32, paras: &[String], pid: &str, date: &str| -> String {
        let mut s = format!(
            "<{w}:comment {w}:id=\"{id}\" {w}:author=\"{}\" {w}:date=\"{}\" {w}:initials=\"{}\">",
            esc(&me.name),
            esc(date),
            esc(&me.initials)
        );
        let paras: Vec<String> = if paras.is_empty() { vec![String::new()] } else { paras.to_vec() };
        let last = paras.len() - 1;
        for (i, p) in paras.iter().enumerate() {
            if i == last {
                s.push_str(&format!("<{w}:p {w14}:paraId=\"{pid}\">"));
            } else {
                s.push_str(&format!("<{w}:p>"));
            }
            s.push_str(&runs(w, p));
            s.push_str(&format!("</{w}:p>"));
        }
        s.push_str(&format!("</{w}:comment>"));
        s
    };
    let new_comments_part;
    let com_out: String = match &s_com {
        Some(t) => {
            let d = parse(t)?;
            let root = d.root_element();
            let cw = prefix_of(&d, W).ok_or("this document's comments can't be changed")?;
            let mut edits = Vec::new();
            let (w14, declare) = match prefix_of(&d, W14) {
                Some(p) => (p, false),
                None if root.lookup_namespace_uri(Some("w14")).is_none() => ("w14".to_string(), true),
                None => return Err("this document's comments can't be changed".into()),
            };
            if declare {
                let at = open_tag_name_end(t, &root);
                edits.push(Edit { at: at..at, seq: 0, text: format!(" xmlns:w14=\"{W14}\"") });
            }
            for c in root.children().filter(|n| is(n, W, "comment")) {
                let Some(id) = attr_id(&c) else { continue };
                if deleted.contains(&id) {
                    edits.push(Edit { at: c.range(), seq: 0, text: String::new() });
                } else if let Some(paras) = edited.get(&id) {
                    let pid = pid_of.get(&id).cloned().unwrap_or_else(&mut fresh);
                    let date = s_comments.get(&id).map_or(me.date.as_str(), |c| c.date.as_str());
                    edits.push(Edit { at: c.range(), seq: 0, text: new_comment(&cw, &w14, id, paras, &pid, date) });
                } else if need_pid.contains(&id)
                    && let Some(last) = c.children().rfind(|n| is(n, W, "p"))
                    && let Some(pid) = pid_of.get(&id)
                {
                    let at = open_tag_name_end(t, &last);
                    edits.push(Edit { at: at..at, seq: 0, text: format!(" {w14}:paraId=\"{pid}\"") });
                }
            }
            let close = close_tag_start(t, &root).ok_or("the comments part is damaged")?;
            let added: String = keep
                .iter()
                .map(|id| new_comment(&cw, &w14, sid(*id), &u_comments[id].paras, pid_of.get(id).map_or("", String::as_str), &me.date))
                .collect();
            edits.push(Edit { at: close..close, seq: 1, text: added });
            new_comments_part = false;
            apply(t, edits)?
        }
        None => {
            if keep.is_empty() {
                new_comments_part = false;
                String::new()
            } else {
                new_comments_part = true;
                let ns = if strict { W_STRICT } else { W };
                let mut s =
                    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:comments xmlns:w=\"{ns}\" xmlns:w14=\"{W14}\">");
                for id in keep {
                    s.push_str(&new_comment("w", "w14", sid(*id), &u_comments[id].paras, pid_of.get(id).map_or("", String::as_str), &me.date));
                }
                s.push_str("</w:comments>");
                s
            }
        }
    };
    if !com_out.is_empty() {
        parse(&com_out)?;
    }

    // ---- commentsExtended.xml: replies and resolved, for the new and own comments.
    let entry = |p: &str, id: u32, parent: Option<u32>, done: bool| -> String {
        let parent = parent.and_then(|p| pid_of.get(&p)).map(|pp| format!(" {p}:paraIdParent=\"{pp}\"")).unwrap_or_default();
        format!("<{p}:commentEx {p}:paraId=\"{}\"{parent} {p}:done=\"{}\"/>", pid_of.get(&id).map_or("", String::as_str), u8::from(done))
    };
    let mut wanted: Vec<(u32, Option<u32>, bool)> =
        keep.iter().map(|id| (*id, parent_of_new.get(id).copied(), u_state(*id).is_some_and(|e| e.done))).collect();
    // Own comments: resolved or not; an edited one keeps its place in a thread under its new id.
    let mut rewrite: HashMap<u32, (Option<u32>, bool)> = HashMap::new();
    for id in edited.keys().chain(done_changed.keys()) {
        let done = done_changed.get(id).copied().unwrap_or_else(|| s_state(*id).is_some_and(|e| e.done));
        rewrite.insert(*id, (s_parent(*id), done));
    }
    let mut new_ext_part = false;
    let ext_out: Option<String> = match &s_ext {
        Some(t) => {
            let d = parse(t)?;
            let root = d.root_element();
            let p = prefix_of(&d, W15).ok_or("this document's comments can't be changed")?;
            let mut edits = Vec::new();
            let mut written: HashSet<u32> = HashSet::new();
            for e in root.children().filter(|n| is(n, W15, "commentEx")) {
                let Some(pid) = e.attribute((W15, "paraId")) else { continue };
                let Some(id) = s_by_pid.get(pid.to_uppercase().as_str()).copied() else { continue };
                if deleted.contains(&id) {
                    edits.push(Edit { at: e.range(), seq: 0, text: String::new() });
                } else if let Some((parent, done)) = rewrite.get(&id) {
                    edits.push(Edit { at: e.range(), seq: 0, text: entry(&p, id, *parent, *done) });
                    written.insert(id);
                }
            }
            for (id, (parent, done)) in &rewrite {
                if !written.contains(id) {
                    wanted.push((*id, *parent, *done));
                }
            }
            let close = close_tag_start(t, &root).ok_or("the comments part is damaged")?;
            let added: String = wanted.iter().map(|(id, parent, done)| entry(&p, *id, *parent, *done)).collect();
            edits.push(Edit { at: close..close, seq: 1, text: added });
            Some(apply(t, edits)?)
        }
        None => {
            for (id, (parent, done)) in &rewrite {
                wanted.push((*id, *parent, *done));
            }
            if wanted.is_empty() {
                None
            } else {
                new_ext_part = true;
                let mut s = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w15:commentsEx xmlns:w15=\"{W15}\">");
                for (id, parent, done) in &wanted {
                    s.push_str(&entry("w15", *id, *parent, *done));
                }
                s.push_str("</w15:commentsEx>");
                Some(s)
            }
        }
    };
    if let Some(t) = &ext_out {
        parse(t)?;
    }

    // ---- New parts need a relationship and a content type.
    let mut replace: HashMap<String, Vec<u8>> = HashMap::new();
    let mut add: Vec<(String, Vec<u8>)> = Vec::new();
    replace.insert(main.clone(), doc2.into_bytes());
    let names: HashSet<String> = szip.file_names().map(|n| n.to_lowercase()).collect();
    let free = |want: &str| -> Result<String, String> {
        if !names.contains(&want.to_lowercase()) {
            return Ok(want.to_string());
        }
        (2..100)
            .map(|i| want.replace(".xml", &format!("{i}.xml")))
            .find(|n| !names.contains(&n.to_lowercase()))
            .ok_or("no free part name".to_string())
    };
    let mut rel_adds: Vec<(&str, String)> = Vec::new();
    let mut ct_adds: Vec<(String, &str)> = Vec::new();
    if !com_out.is_empty() {
        match &c_name {
            Some(n) if !new_comments_part => {
                replace.insert(n.clone(), com_out.into_bytes());
            }
            _ => {
                let n = free(&format!("{dir}comments.xml"))?;
                rel_adds.push((REL_COMMENTS, n[dir.len()..].to_string()));
                ct_adds.push((format!("/{n}"), CT_COMMENTS));
                add.push((n, com_out.into_bytes()));
            }
        }
    }
    if let Some(t) = ext_out {
        match &x_name {
            Some(n) if !new_ext_part => {
                replace.insert(n.clone(), t.into_bytes());
            }
            _ => {
                let n = free(&format!("{dir}commentsExtended.xml"))?;
                rel_adds.push((REL_COMMENTS_EX, n[dir.len()..].to_string()));
                ct_adds.push((format!("/{n}"), CT_COMMENTS_EX));
                add.push((n, t.into_bytes()));
            }
        }
    }
    if !rel_adds.is_empty() {
        let rels = doc_rels.as_deref().map(text).transpose()?.unwrap_or_else(|| {
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"></Relationships>".into()
        });
        let d = parse(&rels)?;
        let ids: HashSet<&str> = d.descendants().filter_map(|n| n.attribute("Id")).collect();
        let mut next = 1;
        let mut rel_text = String::new();
        for (ty, target) in &rel_adds {
            let ty = if strict { ty.replace(REL, REL_STRICT) } else { (*ty).to_string() };
            while ids.contains(format!("rId{next}").as_str()) {
                next += 1;
            }
            rel_text.push_str(&format!("<Relationship Id=\"rId{next}\" Type=\"{ty}\" Target=\"{}\"/>", esc(target)));
            next += 1;
        }
        let close = close_tag_start(&rels, &d.root_element()).ok_or("the relationships part is damaged")?;
        let out = apply(&rels, vec![Edit { at: close..close, seq: 0, text: rel_text }])?;
        parse(&out)?;
        if doc_rels.is_some() {
            replace.insert(rels_name.clone(), out.into_bytes());
        } else {
            add.push((rels_name.clone(), out.into_bytes()));
        }
        let ct = read(&mut szip, "[Content_Types].xml")?.ok_or("the document has no content types")?;
        let ct = text(&ct)?;
        let d = parse(&ct)?;
        let close = close_tag_start(&ct, &d.root_element()).ok_or("the content types are damaged")?;
        let have: HashSet<String> = d.descendants().filter_map(|n| n.attribute("PartName")).map(str::to_lowercase).collect();
        let added: String = ct_adds
            .iter()
            .filter(|(n, _)| !have.contains(&n.to_lowercase()))
            .map(|(n, t)| format!("<Override PartName=\"{}\" ContentType=\"{t}\"/>", esc(n)))
            .collect();
        let out = apply(&ct, vec![Edit { at: close..close, seq: 0, text: added }])?;
        parse(&out)?;
        replace.insert("[Content_Types].xml".into(), out.into_bytes());
    }
    // ---- Deleted comments' entries in commentsIds, commentsExtensible and people.xml.
    if !deleted.is_empty() {
        prune(&mut szip, doc_rels.as_deref(), &dir, &deleted, &s_pid, &s_comments, (!keep.is_empty()).then_some(me.name.as_str()), &mut replace)?;
    }
    drop(uzip);
    let bytes = write_zip(&mut szip, &replace, &add, &BTreeSet::new())?;
    if bytes.len() > server.len().saturating_add(MAX_GROWTH) {
        return Err("too much added at once".into());
    }
    // Whose comments these are now: the recorded ones still there, and the new ones.
    let mut own: HashMap<u32, String> = me.own.iter().filter(|(id, _)| mine(id) && !deleted.contains(id)).map(|(i, d)| (*i, d.clone())).collect();
    own.extend(keep.iter().map(|id| (sid(*id), me.date.clone())));
    let ids: BTreeMap<u32, u32> = keep
        .iter()
        .filter_map(|id| {
            let sent = back.get(id).copied().unwrap_or(*id);
            (sent != sid(*id) || sent != *id).then_some((sent, sid(*id)))
        })
        .collect();
    let no_place = no_place.into_iter().map(sent_id).collect();
    Ok(Some(Merged { bytes, own, ids, left_out, no_place }))
}

/// Takes the `deleted` comments out of commentsIds.xml and commentsExtensible.xml, and their
/// authors out of people.xml when no comment of theirs is left (`adding`: the author of new
/// comments in this save).
#[allow(clippy::too_many_arguments, reason = "the merge's state, passed through once")]
fn prune(
    szip: &mut zip::ZipArchive<Cursor<&[u8]>>,
    doc_rels: Option<&[u8]>,
    dir: &str,
    deleted: &BTreeSet<u32>,
    s_pid: &HashMap<u32, String>,
    s_comments: &BTreeMap<u32, Comment>,
    adding: Option<&str>,
    replace: &mut HashMap<String, Vec<u8>>,
) -> Result<(), String> {
    let gone_pids: HashSet<&str> = deleted.iter().filter_map(|id| s_pid.get(id)).map(String::as_str).collect();
    let mut gone_durable: HashSet<String> = HashSet::new();
    let mut drop_from = |szip: &mut zip::ZipArchive<Cursor<&[u8]>>,
                         rel: &str,
                         ns: &str,
                         name: &str,
                         attr: &str,
                         gone: &dyn Fn(&str) -> bool,
                         found: &mut Vec<String>|
     -> Result<(), String> {
        let Some(n) = doc_rels.and_then(|r| target_of(r, dir, rel)) else { return Ok(()) };
        let Some(b) = read(szip, &n)? else { return Ok(()) };
        let t = text(&b)?;
        let d = parse(&t)?;
        let mut edits = Vec::new();
        for e in d.root_element().children().filter(|e| is(e, ns, name)) {
            if e.attribute((ns, attr)).is_some_and(gone) {
                if ns == W16CID {
                    found.extend(e.attribute((W16CID, "durableId")).map(str::to_uppercase));
                }
                edits.push(Edit { at: e.range(), seq: 0, text: String::new() });
            }
        }
        if !edits.is_empty() {
            replace.insert(n, apply(&t, edits)?.into_bytes());
        }
        Ok(())
    };
    let mut durable = Vec::new();
    drop_from(szip, REL_COMMENTS_IDS, W16CID, "commentId", "paraId", &|p| gone_pids.contains(p.to_uppercase().as_str()), &mut durable)?;
    gone_durable.extend(durable);
    if !gone_durable.is_empty() {
        drop_from(szip, REL_COMMENTS_EXT, W16CEX, "commentExtensible", "durableId", &|x| gone_durable.contains(&x.to_uppercase()), &mut Vec::new())?;
    }
    let mut left: HashSet<&str> = s_comments.iter().filter(|(id, _)| !deleted.contains(id)).map(|(_, c)| c.author.as_str()).collect();
    left.extend(adding);
    let gone_authors: HashSet<&str> =
        deleted.iter().filter_map(|id| s_comments.get(id)).map(|c| c.author.as_str()).filter(|a| !left.contains(a)).collect();
    if !gone_authors.is_empty() {
        drop_from(szip, REL_PEOPLE, W15, "person", "author", &|a| gone_authors.contains(a), &mut Vec::new())?;
    }
    Ok(())
}

// ---------------------------------------------------------------- the package

pub(super) fn open(bytes: &[u8]) -> Result<zip::ZipArchive<Cursor<&[u8]>>, String> {
    let zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "not a .docx file".to_string())?;
    if zip.len() > MAX_ENTRIES {
        return Err("too many parts".into());
    }
    // Two parts of one name (or names differing only in case) could show one thing here and
    // another to Word. The zip reader keeps one of two equal names, so the entries the package
    // says it has are counted too.
    if entries_listed(bytes) != Some(zip.len()) {
        return Err("two parts with the same name".into());
    }
    let mut seen = HashSet::new();
    for i in 0..zip.len() {
        let Some(name) = zip.name_for_index(i) else { return Err("a damaged part".into()) };
        if !seen.insert(name.to_lowercase()) {
            return Err("two parts with the same name".into());
        }
    }
    Ok(zip)
}

/// How many entries the package's end record lists (`None` when it can't be read, or for a
/// zip64 package, which a document never needs).
fn entries_listed(bytes: &[u8]) -> Option<usize> {
    const END: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
    let from = bytes.len().saturating_sub(22 + 65_535);
    let at = (from..bytes.len().saturating_sub(21)).rev().find(|&i| bytes.get(i..i + 4) == Some(&END[..]))?;
    let n = u16::from_le_bytes([*bytes.get(at + 10)?, *bytes.get(at + 11)?]);
    (n != u16::MAX).then_some(usize::from(n))
}

/// Part `name`, or `None` when there is none; at most [`MAX_PART`] bytes.
pub(super) fn read(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Option<Vec<u8>>, String> {
    let f = match zip.by_name(name) {
        Ok(f) => f,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(_) => return Err("a damaged part".into()),
    };
    let mut out = Vec::new();
    f.take(MAX_PART + 1).read_to_end(&mut out).map_err(|_| "a damaged part".to_string())?;
    if out.len() as u64 > MAX_PART {
        return Err("a part is too large".into());
    }
    Ok(Some(out))
}

/// The server's parts, each copied as it is, except those in `replace` and those in `leave_out`; then `add`.
pub(super) fn write_zip(
    src: &mut zip::ZipArchive<Cursor<&[u8]>>,
    replace: &HashMap<String, Vec<u8>>,
    add: &[(String, Vec<u8>)],
    leave_out: &BTreeSet<String>,
) -> Result<Vec<u8>, String> {
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let bad = |_| "couldn't write the document".to_string();
    for i in 0..src.len() {
        let name = src.name_for_index(i).ok_or("a damaged part")?.to_string();
        if leave_out.contains(&name) {
            continue;
        }
        if let Some(bytes) = replace.get(&name) {
            out.start_file(name, opts).map_err(bad)?;
            out.write_all(bytes).map_err(|_| "couldn't write the document".to_string())?;
        } else {
            let f = src.by_index_raw(i).map_err(|_| "a damaged part".to_string())?;
            out.raw_copy_file(f).map_err(bad)?;
        }
    }
    for (name, bytes) in add {
        out.start_file(name.clone(), opts).map_err(bad)?;
        out.write_all(bytes).map_err(|_| "couldn't write the document".to_string())?;
    }
    Ok(out.finish().map_err(bad)?.into_inner())
}

pub(super) fn text(bytes: &[u8]) -> Result<String, String> {
    let b = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    String::from_utf8(b.to_vec()).map_err(|_| "a part isn't UTF-8 text".to_string())
}

/// Whether `t` has no more tags and names than a document has: attributes in one tag and in all, and
/// names for namespaces (Word declares some 40 at the top, and a few again at each picture).
fn plain_enough(t: &str) -> bool {
    let (mut tags, mut attrs, mut uses, mut names) = (0usize, 0usize, 0usize, HashSet::new());
    for mut rest in t.split('<').skip(1) {
        tags += 1;
        let mut here = 0;
        // Up to the end of the tag; a `>` inside quotes is part of a value.
        while let Some(q) = rest.find(['"', '\'', '>']).filter(|q| rest.as_bytes()[*q] != b'>') {
            here += 1;
            let name = rest[..q].trim_end_matches(|c: char| c == '=' || c.is_whitespace());
            let name = name.rsplit(char::is_whitespace).next().unwrap_or("");
            if name.starts_with("xmlns") {
                uses += 1;
                names.insert(name);
            }
            let Some(end) = rest[q + 1..].find(rest.as_bytes()[q] as char) else { break };
            rest = &rest[q + 1 + end + 1..];
        }
        attrs += here;
        if here > MAX_ATTRS || names.len() > MAX_NS {
            return false;
        }
    }
    tags <= 2 * MAX_NODES as usize && attrs <= MAX_NODES as usize && names.len().saturating_mul(uses) <= MAX_NS_USES
}

pub(super) fn parse(t: &str) -> Result<Document<'_>, String> {
    if !plain_enough(t) {
        return Err("a part has too many names".into());
    }
    Document::parse_with_options(t, ParsingOptions { allow_dtd: false, nodes_limit: MAX_NODES }).map_err(|_| "a part isn't readable XML".to_string())
}

/// The target of the relationship of type `ty`, as a part name (relative to `dir`). External
/// targets don't count.
fn target_of(rels: &[u8], dir: &str, ty: &str) -> Option<String> {
    let t = std::str::from_utf8(rels).ok()?;
    let d = parse(t).ok()?;
    let strict = ty.replace(REL, REL_STRICT);
    let r = d.descendants().find(|n| {
        n.tag_name().name() == "Relationship"
            && n.attribute("Type").is_some_and(|t| t == ty || t == strict)
            && n.attribute("TargetMode") != Some("External")
    })?;
    let target = r.attribute("Target")?;
    let path = match target.strip_prefix('/') {
        Some(abs) => abs.to_string(),
        None => format!("{dir}{target}"),
    };
    // No way out of the package's folders.
    (!path.split('/').any(|s| s == ".." || s == ".")).then_some(path)
}

// ---------------------------------------------------------------- XML helpers

pub(super) fn is(n: &Node, ns: &str, name: &str) -> bool {
    n.is_element() && n.tag_name().name() == name && n.tag_name().namespace().is_some_and(|of| is_ns(of, ns))
}

/// Whether namespace `of` is `ns`, or its name in a strict file.
fn is_ns(of: &str, ns: &str) -> bool {
    of == ns || (ns == W && of == W_STRICT)
}

/// The `w:` attribute `name`.
fn w_attr<'a>(n: &Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.attribute((W, name)).or_else(|| n.attribute((W_STRICT, name)))
}

fn attr_id(n: &Node) -> Option<u32> {
    w_attr(n, "id")?.trim().parse().ok()
}

/// The prefix the root element binds to `ns` (never the default namespace).
fn prefix_of(d: &Document, ns: &str) -> Option<String> {
    d.root_element().namespaces().find(|n| is_ns(n.uri(), ns)).and_then(|n| n.name()).map(str::to_string)
}

pub(super) fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            // A line end of the text itself: kept, or the text would read otherwise.
            '\r' => o.push_str("&#13;"),
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n') => {}
            c => o.push(c),
        }
    }
    o
}

/// Where an element's start tag name ends (for adding an attribute after it).
pub(super) fn open_tag_name_end(src: &str, n: &Node) -> usize {
    let s = n.range().start;
    s + 1 + src[s + 1..].find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(0)
}

/// Where an element's end tag starts; `None` for an empty-element tag.
pub(super) fn close_tag_start(src: &str, n: &Node) -> Option<usize> {
    let r = n.range();
    let body = &src[r.clone()];
    if body.ends_with("/>") {
        return None;
    }
    body.rfind("</").map(|i| r.start + i)
}

/// A run holding plain `text` (tabs as w:tab, line breaks as w:br).
fn runs(w: &str, text: &str) -> String {
    let mut s = format!("<{w}:r>");
    for (l, line) in text.split('\n').enumerate() {
        if l > 0 {
            s.push_str(&format!("<{w}:br/>"));
        }
        for (i, part) in line.split('\t').enumerate() {
            if i > 0 {
                s.push_str(&format!("<{w}:tab/>"));
            }
            if !part.is_empty() {
                s.push_str(&format!("<{w}:t xml:space=\"preserve\">{}</{w}:t>", esc(part)));
            }
        }
    }
    s.push_str(&format!("</{w}:r>"));
    s
}

/// The sent comments' ids as the server reads them (sent → read). An id `alias` names is the
/// server's id it gives; a sent id that is one of those server ids without being named itself (a
/// newer comment of the program's own that happens to have it) gets a free id past every other
/// one, so it is new. `taken`: the server's largest comment id.
fn rename(alias: &BTreeMap<u32, u32>, sent: BTreeSet<u32>, taken: Option<u32>) -> Result<BTreeMap<u32, u32>, String> {
    if alias.len() > MAX_OWNED {
        return Err("too many comment ids".into());
    }
    let targets: HashSet<u32> = alias.values().copied().collect();
    if targets.len() != alias.len() {
        return Err("two comments with one id".into());
    }
    let top = [taken, sent.last().copied(), targets.iter().max().copied()].into_iter().flatten().max();
    let mut next = top.map_or(Some(0), |t| t.checked_add(1));
    let mut map = BTreeMap::new();
    for id in sent {
        let to = match alias.get(&id) {
            Some(t) => *t,
            None if targets.contains(&id) => {
                let n = next.ok_or("no free comment id")?;
                next = n.checked_add(1);
                n
            }
            None => id,
        };
        map.insert(id, to);
    }
    Ok(map)
}

/// The largest comment id used in the server's document: its text, comments, headers, footers
/// and notes (any of those parts, by name), at most [`MAX_SCAN`] bytes of them in all.
fn largest_id(zip: &mut zip::ZipArchive<Cursor<&[u8]>>) -> Result<Option<u32>, String> {
    const KINDS: [&str; 6] = ["document", "comments", "header", "footer", "footnotes", "endnotes"];
    let names: Vec<String> = zip
        .file_names()
        .filter(|n| {
            let base = n.rsplit('/').next().unwrap_or(n).to_lowercase();
            base.ends_with(".xml") && KINDS.iter().any(|k| base.starts_with(k))
        })
        .map(str::to_string)
        .collect();
    let mut left = MAX_SCAN;
    let mut best = None;
    for n in names {
        let f = match zip.by_name(&n) {
            Ok(f) => f,
            Err(_) => return Err("a damaged part".into()),
        };
        let mut b = Vec::new();
        f.take(left.saturating_add(1)).read_to_end(&mut b).map_err(|_| "a damaged part".to_string())?;
        left = left.checked_sub(b.len() as u64).ok_or("the document is too large to comment on")?;
        best = best.max(max_comment_id(&b));
    }
    Ok(best)
}

/// The largest comment id in a part: on any comment, commentRangeStart, commentRangeEnd or
/// commentReference element, read from the raw text whatever the prefix (one too many read is
/// harmless: new ids only go higher).
fn max_comment_id(part: &[u8]) -> Option<u32> {
    let t = String::from_utf8_lossy(part);
    let mut best: Option<u32> = None;
    let mut rest: &str = &t;
    while let Some(i) = rest.find('<') {
        rest = &rest[i + 1..];
        let end = rest.find('>').unwrap_or(rest.len());
        let tag = &rest[..end];
        let name_end = tag.find(|c: char| c.is_whitespace() || c == '/').unwrap_or(tag.len());
        let local = tag[..name_end].rsplit(':').next().unwrap_or("");
        if matches!(local, "comment" | "commentRangeStart" | "commentRangeEnd" | "commentReference") {
            let mut attrs = &tag[name_end..];
            while let Some(eq) = attrs.find('=') {
                let key = attrs[..eq].trim().rsplit(':').next().unwrap_or("");
                let after = attrs[eq + 1..].trim_start();
                let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else { break };
                let val_end = after[1..].find(q).map_or(after.len(), |k| k + 1);
                if key == "id"
                    && let Ok(v) = after[1..val_end].trim().parse::<u32>()
                {
                    best = best.max(Some(v));
                }
                attrs = after.get(val_end + 1..).unwrap_or("");
            }
        }
        rest = &rest[end..];
    }
    best
}

fn end_marks(w: &str, id: u32) -> String {
    format!("<{w}:commentRangeEnd {w}:id=\"{id}\"/><{w}:r><{w}:commentReference {w}:id=\"{id}\"/></{w}:r>")
}

fn collect_para_ids(t: &str, out: &mut HashSet<String>) {
    if let Ok(d) = parse(t) {
        out.extend(d.descendants().filter_map(|n| n.attribute((W14, "paraId"))).map(str::to_uppercase));
    }
}

/// A paragraph id not used yet (8 hex digits below 0x80000000, as Word's).
fn fresh_id(taken: &mut HashSet<String>) -> String {
    loop {
        let v: u32 = rand::random::<u32>() & 0x7FFF_FFFF;
        let s = format!("{:08X}", v.max(1));
        if taken.insert(s.clone()) {
            return s;
        }
    }
}

/// One change to a part's text: `at` replaced by `text`. Edits at the same place go in `seq`
/// order.
pub(super) struct Edit {
    pub(super) at: std::ops::Range<usize>,
    pub(super) seq: u32,
    pub(super) text: String,
}

pub(super) fn apply(src: &str, mut edits: Vec<Edit>) -> Result<String, String> {
    edits.sort_by_key(|e| (e.at.start, e.at.end, e.seq));
    let mut out = String::with_capacity(src.len() + 1024);
    let mut pos = 0;
    for e in edits {
        if e.at.start < pos || e.at.end > src.len() {
            return Err("internal error: overlapping changes".into());
        }
        out.push_str(&src[pos..e.at.start]);
        out.push_str(&e.text);
        pos = e.at.end;
    }
    out.push_str(&src[pos..]);
    Ok(out)
}

// ---------------------------------------------------------------- comments

struct Comment {
    author: String,
    /// The w:date the comment carries (the server's, for comments added by commenters).
    date: String,
    /// The text, paragraph by paragraph (tabs as '\t', breaks as '\n').
    paras: Vec<String>,
    /// The words without spaces, and the same without the copies kept for older programs (Word
    /// writes an emoji that way), which our program leaves out.
    bare: [String; 2],
    /// The last paragraph's id (w14:paraId), which commentsExtended refers to.
    para_id: Option<String>,
}

/// Whether the sent comment `u` says what the server's `s` does.
fn same_words(s: &Comment, u: &Comment) -> bool {
    s.bare.contains(&u.bare[0])
}

/// The comments by number, `None` when one has none of its own (it can't be read, or another has it too).
fn comments(d: &Document) -> Option<BTreeMap<u32, Comment>> {
    let mut out = BTreeMap::new();
    for c in d.root_element().children().filter(|n| is(n, W, "comment")) {
        // The comment's own paragraphs (not ones nested inside them, which would be read twice).
        let paras: Vec<Node> = c.children().filter(|n| is(n, W, "p")).collect();
        let mut texts = Vec::new();
        let mut bare = [String::new(), String::new()];
        for p in &paras {
            let mut s = String::new();
            for n in p.descendants() {
                if is(&n, W, "t") {
                    let t = n.text().unwrap_or("");
                    s.push_str(t);
                    let copy = n.ancestors().any(|a| is(&a, MC, "AlternateContent"));
                    bare[..if copy { 1 } else { 2 }].iter_mut().for_each(|b| b.extend(t.chars().filter(|c| !c.is_whitespace())));
                } else if let Some(hyphen) = hyphen(&n) {
                    s.push(hyphen);
                    bare.iter_mut().for_each(|b| b.push(hyphen));
                } else if is(&n, W, "tab") && n.parent().is_some_and(|r| is(&r, W, "r")) {
                    s.push('\t');
                } else if is(&n, W, "br") || is(&n, W, "cr") {
                    s.push('\n');
                }
            }
            texts.push(s);
        }
        let para_id = paras.last().and_then(|p| p.attribute((W14, "paraId"))).map(str::to_uppercase);
        let said = Comment {
            author: w_attr(&c, "author").unwrap_or("").to_string(),
            date: w_attr(&c, "date").unwrap_or("").to_string(),
            paras: texts,
            bare,
            para_id,
        };
        if out.insert(attr_id(&c)?, said).is_some() {
            return None;
        }
    }
    Some(out)
}

/// The character of a hyphen written as an element of its own.
fn hyphen(n: &Node) -> Option<char> {
    if is(n, W, "noBreakHyphen") { Some('\u{2011}') } else { is(n, W, "softHyphen").then_some('\u{AD}') }
}

struct Extra {
    done: bool,
    parent: Option<String>,
}

/// commentsExtended.xml by paragraph id.
fn extended(d: &Document) -> HashMap<String, Extra> {
    d.root_element()
        .children()
        .filter(|n| is(n, W15, "commentEx"))
        .filter_map(|e| {
            let pid = e.attribute((W15, "paraId"))?.to_uppercase();
            let done = matches!(e.attribute((W15, "done")), Some("1" | "true"));
            Some((pid, Extra { done, parent: e.attribute((W15, "paraIdParent")).map(str::to_uppercase) }))
        })
        .collect()
}

// ---------------------------------------------------------------- the document's paragraphs

/// A body paragraph (not one in a text box or a part kept for older programs): its text, one
/// char per character, tab, break and picture or other object (U+FFFC), and where each comes from.
struct Para<'a, 'i> {
    node: Node<'a, 'i>,
    text: String,
    /// (node, first character, characters): a w:t / w:delText, or a one-character item.
    items: Vec<(Node<'a, 'i>, usize, usize)>,
    len: usize,
    /// The fields open here (their code; whether their result has begun), while it is read.
    fields: Vec<(String, bool)>,
    /// Characters (from, to) that are no text of the document's own: what stands in a field's code, and
    /// (`true`) the result of an unlocked DATE or TIME, which our program brings up to today on opening.
    passing: Vec<(usize, usize, bool)>,
}

impl Para<'_, '_> {
    fn in_passing(&self) -> Option<bool> {
        let date = |code: &str| code.split_whitespace().next().is_some_and(|n| n.eq_ignore_ascii_case("DATE") || n.eq_ignore_ascii_case("TIME"));
        let code = self.fields.iter().any(|(_, result)| !result);
        (code || self.fields.iter().any(|(code, _)| date(code))).then_some(!code)
    }
}

/// A paragraph's letters, and where in it each stands: without what the program may write in another
/// way than the file it opened (spaces, line ends, objects, soft hyphens, symbol letters, the kind of
/// hyphen) and without [`Para::passing`].
struct Letters {
    text: String,
    at: Vec<usize>,
    /// The letters with the objects (U+FFFC), symbols (U+FFFD) and dates ([`DATE`]) between them.
    seen: String,
    /// All characters, as in [`Para::text`].
    chars: Vec<char>,
}

/// An unlocked date or time in [`Letters::seen`], whatever it says (no character XML can hold).
const DATE: char = '\u{1}';

fn letters(p: &Para) -> Letters {
    let mut out = Letters { text: String::new(), at: Vec::new(), seen: String::new(), chars: p.text.chars().collect() };
    let mut passing = p.passing.iter().peekable();
    for (i, c) in out.chars.iter().enumerate() {
        while passing.next_if(|(_, to, _)| *to <= i).is_some() {}
        let c = match (passing.peek().filter(|(from, ..)| *from <= i), *c) {
            (Some((.., true)), _) => DATE,
            (Some(_), _) | (_, ' ' | '\n' | '\r' | '\u{AD}' | '\u{2029}') => continue,
            (_, '\u{FFFD}' | '\u{E000}'..='\u{F8FF}') => '\u{FFFD}',
            (_, '\u{2011}') => '-',
            (_, c) => c,
        };
        if c != DATE || !out.seen.ends_with(DATE) {
            out.seen.push(c);
        }
        if !matches!(c, DATE | '\u{FFFC}' | '\u{FFFD}') {
            out.text.push(c);
            out.at.push(i);
        }
    }
    out
}

impl Letters {
    /// What stands between the letters `k - 1` and `k`: where it begins, and the characters.
    fn between(&self, k: usize) -> (usize, &[char]) {
        let from = k.checked_sub(1).map_or(0, |i| self.at[i] + 1);
        (from, &self.chars[from..self.at.get(k).copied().unwrap_or(self.chars.len())])
    }
}

/// Two documents side by side, to find places of the old one in the new: made once for all of a save's comments.
struct Both<'t> {
    old: &'t [Letters],
    new: &'t [Letters],
    /// This many paragraphs from the beginning on are alike, objects included (one more when all are: the end too).
    alike: usize,
    /// The paragraphs with letters, and all of them.
    lists: [Lists<'t>; 2],
}

/// Some of the paragraphs of both: where they stand, their letters, and how many from the beginning on are the same.
struct Lists<'t> {
    old_at: Vec<usize>,
    new_at: Vec<usize>,
    old: Vec<&'t str>,
    new: Vec<&'t str>,
    same: usize,
}

impl<'t> Both<'t> {
    fn of(old: &'t [Letters], new: &'t [Letters]) -> Self {
        let lists = [false, true].map(|all| {
            let at = |t: &[Letters]| (0..t.len()).filter(|i| all || !t[*i].text.is_empty()).collect::<Vec<usize>>();
            let (old_at, new_at) = (at(old), at(new));
            let texts = |t: &'t [Letters], at: &[usize]| at.iter().map(|i| t[*i].text.as_str()).collect::<Vec<&'t str>>();
            let (old, new) = (texts(old, &old_at), texts(new, &new_at));
            let same = old.iter().zip(&new).take_while(|(x, y)| x == y).count();
            Lists { old_at, new_at, old, new, same }
        });
        let alike = old.iter().zip(new).take_while(|(x, y)| x.seen == y.seen).count();
        let whole = alike == old.len() && alike == new.len();
        Both { old, new, alike: alike + usize::from(whole), lists }
    }

    /// Where what stands from `a` to `b` in the old one is in the new, `None` when it can't be told.
    fn find(&self, a: Place, b: Place) -> Option<(Place, Place)> {
        let in_letters = |(para, off): Place| {
            let k = self.old[para].at.partition_point(|at| *at < off);
            let (from, between) = self.old[para].between(k);
            (k, off - from, between)
        };
        let ((ka, into_a, gap_a), (kb, into_b, gap_b)) = (in_letters(a), in_letters(b));
        let has_letters = |i: usize| !self.old[i].text.is_empty();
        // On no letters: nothing but its place tells one picture, date or empty paragraph from the next. So all
        // must be alike from the beginning up to the next letters (or the end), and it itself the same.
        let blank = if a.0 == b.0 { ka == kb } else { ka == self.old[a.0].at.len() && kb == 0 && !(a.0 + 1..b.0).any(has_letters) };
        if blank {
            let next = (b.0..self.old.len()).find(|i| has_letters(*i)).unwrap_or(self.old.len());
            let there = |(para, _): Place, k: usize, into: usize, gap: &[char]| {
                let (from, is) = self.new[para].between(k);
                (is == gap).then_some((para, from + into))
            };
            return if next < self.alike { Some((there(a, ka, into_a, gap_a)?, there(b, kb, into_b, gap_b)?)) } else { None };
        }
        // The program may add or leave out an empty paragraph: they count only when the comment is on one.
        let list = &self.lists[usize::from(!has_letters(a.0) || !has_letters(b.0))];
        let spot = |para: usize, at: usize| Some(Spot { para: list.old_at.binary_search(&para).ok()?, at });
        let span = Span { start: spot(a.0, ka)?, end: spot(b.0, kb)? };
        // All up to there reads the same: the same place.
        let span = if span.end.para < list.same {
            span
        } else if let Found::At(found) = comment_place::find(&list.old, &list.new, span) {
            found
        } else {
            return None;
        };
        // Back among the characters: what stands between two letters may differ (a space, an object, a
        // date). A place at the same distance from one of the two is kept, else all of it is taken in.
        let back = |s: Spot, into: usize, was: &[char], start: bool| {
            let (from, is) = self.new[list.new_at[s.para]].between(s.at);
            let before = into <= was.iter().zip(is).take_while(|(x, y)| x == y).count();
            let after = was.len() - into;
            let after = (after <= was.iter().rev().zip(is.iter().rev()).take_while(|(x, y)| x == y).count()).then(|| is.len() - after);
            let into = match after {
                Some(at) if start || !before => at,
                _ if before => into,
                _ if start => 0,
                _ => is.len(),
            };
            (list.new_at[s.para], from + into)
        };
        let (start, end) = (back(span.start, into_a, gap_a, true), back(span.end, into_b, gap_b, false));
        Some((start.min(end), end))
    }
}

/// A comment mark: which comment, start or end, and where (paragraph, characters before it).
struct Mark {
    id: u32,
    start: bool,
    para: Option<usize>,
    off: usize,
}

fn walk<'a, 'i>(d: &'a Document<'i>) -> Result<(Vec<Para<'a, 'i>>, Vec<Mark>), String> {
    let mut paras = Vec::new();
    let mut marks = Vec::new();
    visit(d.root_element(), 0, None, &mut paras, &mut marks)?;
    Ok((paras, marks))
}

fn visit<'a, 'i>(n: Node<'a, 'i>, depth: usize, cur: Option<usize>, paras: &mut Vec<Para<'a, 'i>>, marks: &mut Vec<Mark>) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err("nested too deeply".into());
    }
    let ns = n.tag_name().namespace();
    let name = n.tag_name().name();
    let w = ns.is_some_and(|of| is_ns(of, W));
    // Text boxes, pictures and the copies kept for older programs: one object in a paragraph,
    // never paragraphs of the body.
    let object = (w && matches!(name, "drawing" | "pict" | "object" | "txbxContent")) || (ns == Some(MC) && name == "AlternateContent");
    if w && matches!(name, "commentRangeStart" | "commentRangeEnd") {
        if let Some(id) = attr_id(&n) {
            let off = cur.and_then(|p| paras.get(p)).map_or(0, |p| p.len);
            marks.push(Mark { id, start: name == "commentRangeStart", para: cur, off });
        }
        return Ok(());
    }
    let Some(p) = cur else {
        if object {
            return Ok(());
        }
        if w && name == "p" {
            paras.push(Para { node: n, text: String::new(), items: Vec::new(), len: 0, fields: Vec::new(), passing: Vec::new() });
            let idx = paras.len() - 1;
            for c in n.children().filter(Node::is_element) {
                visit(c, depth + 1, Some(idx), paras, marks)?;
            }
            return Ok(());
        }
        for c in n.children().filter(Node::is_element) {
            visit(c, depth + 1, None, paras, marks)?;
        }
        return Ok(());
    };
    let push = |paras: &mut Vec<Para<'a, 'i>>, node: Node<'a, 'i>, s: &str| {
        if let Some(para) = paras.get_mut(p) {
            let len = s.chars().count();
            if let Some(date) = para.in_passing() {
                para.passing.push((para.len, para.len + len, date));
            }
            para.items.push((node, para.len, len));
            para.text.push_str(s);
            para.len += len;
        }
    };
    if object {
        push(paras, n, "\u{FFFC}");
        return Ok(());
    }
    if w {
        let locked = || matches!(w_attr(&n, "fldLock"), Some("1" | "true" | "on"));
        // A locked field's result is kept as it is, whatever its code.
        let code = |of: &str| if locked() { "locked".to_string() } else { of.to_string() };
        match name {
            "fldChar" => {
                let fields = &mut paras[p].fields;
                match w_attr(&n, "fldCharType") {
                    Some("begin") => fields.push((code(""), false)),
                    Some("separate") => fields.last_mut().into_iter().for_each(|f| f.1 = true),
                    Some("end") => drop(fields.pop()),
                    _ => {}
                }
                return Ok(());
            }
            "instrText" => {
                if let Some(f) = paras[p].fields.last_mut().filter(|f| !f.1) {
                    f.0.push_str(n.text().unwrap_or(""));
                }
                return Ok(());
            }
            "fldSimple" => {
                paras[p].fields.push((code(w_attr(&n, "instr").unwrap_or("")), true));
                for c in n.children().filter(Node::is_element) {
                    visit(c, depth + 1, cur, paras, marks)?;
                }
                paras[p].fields.pop();
                return Ok(());
            }
            "t" | "delText" => {
                push(paras, n, shown_text(&n));
                return Ok(());
            }
            "tab" if n.parent().is_some_and(|r| is(&r, W, "r")) => {
                push(paras, n, "\t");
                return Ok(());
            }
            "br" | "cr" => {
                push(paras, n, "\n");
                return Ok(());
            }
            "noBreakHyphen" => {
                push(paras, n, "-");
                return Ok(());
            }
            "sym" => {
                push(paras, n, "\u{FFFD}");
                return Ok(());
            }
            "pPr" | "rPr" | "delInstrText" | "p" | "fldData" => return Ok(()),
            _ => {}
        }
    }
    for c in n.children().filter(Node::is_element) {
        visit(c, depth + 1, cur, paras, marks)?;
    }
    Ok(())
}

/// A place in the document: (paragraph, characters before it).
type Place = (usize, usize);
/// The order of marks put at one place: (0 starts, 1 ends; then by comment).
type Order = (u32, usize);
/// A cut inside a run: (the run's child it is in, characters into that child, order, marks).
type RunCut<'x> = (usize, usize, Order, &'x str);

/// XML's own white space. A no-break space is none: Word keeps it at a text's ends (card 495).
fn xml_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}

/// A w:t's text as Word shows it: without xml:space="preserve", the spaces at its two ends are
/// dropped.
fn shown_text<'a>(n: &Node<'a, '_>) -> &'a str {
    let raw = n.text().unwrap_or("");
    if n.attribute(("http://www.w3.org/XML/1998/namespace", "space")) == Some("preserve") { raw } else { raw.trim_matches(xml_space) }
}

/// A place to put comment marks: paragraph, characters before, order, the marks.
struct Cut {
    para: usize,
    off: usize,
    seq: Order,
    xml: String,
}

/// The edits putting `cuts` into the document `src` (whose paragraphs are `paras`): between runs,
/// inside a run (split in two, each half keeping its formatting), or at a paragraph's end.
fn place(src: &str, paras: &[Para], cuts: &[Cut]) -> Result<Vec<Edit>, String> {
    // Cuts by run (the run, the child it is before, characters into that child) or by place.
    let mut in_runs: BTreeMap<usize, (Node, Vec<RunCut>)> = BTreeMap::new();
    let mut edits = Vec::new();
    let mut para_ends: BTreeMap<usize, Vec<(Order, &str)>> = BTreeMap::new();
    for cut in cuts {
        let para = paras.get(cut.para).ok_or("internal error: no such paragraph")?;
        let seq = cut.seq.0.saturating_mul(100_000).saturating_add(u32::try_from(cut.seq.1).unwrap_or(u32::MAX));
        let Some((item, start, _)) = para.items.iter().find(|(_, s, l)| *s <= cut.off && cut.off < s + l) else {
            if cut.off == para.len {
                para_ends.entry(cut.para).or_default().push((cut.seq, &cut.xml));
                continue;
            }
            return Err("internal error: no such place".into());
        };
        let into = cut.off - start;
        // The run it is in, and the run's child that holds it.
        let mut child = *item;
        let mut run = None;
        while let Some(parent) = child.parent() {
            if parent == para.node {
                break;
            }
            if is(&parent, W, "r") {
                run = Some(parent);
                break;
            }
            child = parent;
        }
        match run {
            Some(r) => {
                if child != *item && into != 0 {
                    return Err("internal error: a place inside an object".into());
                }
                let idx = r.children().filter(|c| c.is_element() && !is(c, W, "rPr")).position(|c| c == child).ok_or("internal error: run")?;
                in_runs.entry(r.range().start).or_insert((r, Vec::new())).1.push((idx, into, cut.seq, &cut.xml));
            }
            None => {
                if into != 0 {
                    return Err("internal error: a place inside an object".into());
                }
                // Not in a run (an object, or math): before the paragraph's child that holds it,
                // never inside something that can't hold a run.
                let at = child.range().start;
                edits.push(Edit { at: at..at, seq, text: cut.xml.clone() });
            }
        }
    }
    for (_, (r, mut list)) in in_runs {
        list.sort_by_key(|(i, o, s, _)| (*i, *o, *s));
        edits.push(Edit { at: r.range(), seq: 0, text: split_run(src, &r, &list)? });
    }
    for (p, mut list) in para_ends {
        list.sort_by_key(|(s, _)| *s);
        let node = paras[p].node;
        let marks: String = list.iter().map(|(_, x)| *x).collect();
        match close_tag_start(src, &node) {
            Some(at) => edits.push(Edit { at: at..at, seq: u32::MAX, text: marks }),
            None => {
                // An empty paragraph written as <w:p/>.
                let r = node.range();
                let open = src[r.start..r.end - 2].trim_end().to_string();
                let s = r.start;
                let qname = &src[s + 1..s + 1 + src[s + 1..].find(|ch: char| ch.is_whitespace() || ch == '>' || ch == '/').unwrap_or(0)];
                edits.push(Edit { at: r, seq: 0, text: format!("{open}>{marks}</{qname}>") });
            }
        }
    }
    Ok(edits)
}

/// Run `r` cut at each (child, characters into it): the pieces each keep the run's own
/// properties, with the marks between them.
fn split_run(src: &str, r: &Node, cuts: &[RunCut]) -> Result<String, String> {
    let first = r.first_child().ok_or("internal error: empty run")?;
    let last = r.last_child().ok_or("internal error: empty run")?;
    let open = &src[r.range().start..first.range().start];
    let close = &src[last.range().end..r.range().end];
    let rpr = r.children().find(|c| is(c, W, "rPr")).map_or("", |c| &src[c.range()]);
    let mut out = String::new();
    let mut cur = String::new();
    let flush = |out: &mut String, cur: &mut String| {
        if !cur.is_empty() {
            out.push_str(open);
            out.push_str(rpr);
            out.push_str(cur);
            out.push_str(close);
            cur.clear();
        }
    };
    let children: Vec<Node> = r.children().filter(|c| c.is_element() && !is(c, W, "rPr")).collect();
    for (i, c) in children.iter().enumerate() {
        let here: Vec<&RunCut> = cuts.iter().filter(|(ci, ..)| *ci == i).collect();
        let text_child = is(c, W, "t") || is(c, W, "delText");
        if here.is_empty() {
            cur.push_str(&src[c.range()]);
            continue;
        }
        if !text_child {
            for (_, _, _, x) in &here {
                flush(&mut out, &mut cur);
                out.push_str(x);
            }
            cur.push_str(&src[c.range()]);
            continue;
        }
        let s = c.range().start;
        let qname_end = s + 1 + src[s + 1..].find(|ch: char| ch.is_whitespace() || ch == '>' || ch == '/').unwrap_or(0);
        let qname = &src[s + 1..qname_end];
        let chars: Vec<char> = c.text().unwrap_or("").chars().collect();
        // Without xml:space="preserve" Word drops spaces at the text's two ends: the pieces keep
        // that (the outer ends trimmed) and keep the spaces at the cuts.
        let preserve = c.attribute(("http://www.w3.org/XML/1998/namespace", "space")) == Some("preserve");
        let (lo, hi) = if preserve {
            (0, chars.len())
        } else {
            let lo = chars.iter().position(|ch| !xml_space(*ch)).unwrap_or(chars.len());
            let hi = chars.iter().rposition(|ch| !xml_space(*ch)).map_or(lo, |i| i + 1);
            (lo, hi.max(lo))
        };
        let mut from = 0;
        let piece = |cur: &mut String, a: usize, b: usize| {
            let (a, b) = (a.max(lo), b.min(hi));
            if b > a {
                let t: String = chars[a..b].iter().collect();
                cur.push_str(&format!("<{qname} xml:space=\"preserve\">{}</{qname}>", esc(&t)));
            }
        };
        for (_, off, _, x) in &here {
            // Places count the text as shown (see [`shown_text`]): from its first kept character.
            let off = (lo + *off).min(hi);
            piece(&mut cur, from, off);
            from = off;
            flush(&mut out, &mut cur);
            out.push_str(x);
        }
        piece(&mut cur, from, chars.len());
    }
    flush(&mut out, &mut cur);
    Ok(out)
}

#[cfg(test)]
#[path = "docx_comments_tests.rs"]
pub(super) mod tests;
