//! Takes the comments of a newer file into the open document (card 495): somebody else commented
//! while this page was being written on. The text, its look, the caret and the undo steps stay as
//! they are; the comments go into the document AND into every undo and redo step, because Undo puts
//! back a whole earlier document and the next save would then delete them.
//!
//! Three sides, comment by comment (the same number, date and author): `start` (the file as last
//! read or stored), `newer` (the file now) and the page. What only one side changed is taken; words
//! of one comment changed on both sides are such a doubt. A comment whose text was deleted here goes with that text
//! and is there again in the steps that have it (James, 23 Dec): only if nothing else was done to
//! its words ([`Fate`]), and nothing of them was put elsewhere ([`Step::elsewhere`]). One whose place can't be told stays, without a place. All or nothing: any
//! doubt is an error, and nothing has changed.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

use starbase_design::comment_place::{Found, Search, Span, Spot};
use wordcraft_engine::Session;
use wordcraft_engine::doc::para::OBJ;
use wordcraft_engine::doc::props::CharProps;
use wordcraft_engine::doc::{Block, Blocks, Document, InlineObject, Paragraph, Part, PartKind, Path, Pos, StoryRef};
use wordcraft_engine::io::{open_bytes, save_bytes};

use crate::comments_only::{Comment, comments_in, only_comments_differ};

/// What was taken in.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Taken {
    /// Comments now in the document whose place in the text couldn't be told.
    pub no_place: Vec<u32>,
    /// New or changed ones that aren't in the document shown: their text was deleted here.
    pub gone: Vec<Gone>,
}

/// A comment that went with its text before anybody here saw it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gone {
    pub author: String,
    /// Undo or Redo brings it back, with its text.
    pub comes_back: bool,
}

/// Takes the comments of `newer` into the page's document and its undo and redo steps. `Err`: it
/// can't be done for certain, and nothing has changed. `replying`: comments whose reply box here has
/// words in it; they count as answered, so they stay when they were deleted there.
pub fn take_in(s: &mut Session, start: &[u8], newer: &[u8], replying: &[u32]) -> Result<Taken, String> {
    if start == newer {
        return Ok(Taken::default());
    }
    if !only_comments_differ(start, newer) {
        return Err("more than comments differs".into());
    }
    let (start_doc, newer_doc) = (open_bytes("start.docx", start)?, open_bytes("newer.docx", newer)?);
    let cut = s.cut_comments();
    let (author, clipboard) = (s.author.clone(), s.clipboard_text.clone());
    let mut taken = Taken::default();
    let done = s.rewrite_states(
        |docs, at| -> Result<_, String> {
            let plan = Plan::new(&Sides { start: &start_doc, docs, at, author: &author, replying }, start, newer)?;
            if cut.iter().any(|id| plan.touches(*id)) {
                return Err("a comment that was cut and may be pasted again".into());
            }
            let (out, no_place) = plan.carry_out(&newer_doc, docs, at, &clipboard)?;
            taken = Taken { no_place, gone: plan.gone(&out, at) };
            Ok(out)
        },
        moved,
    )?;
    if done { Ok(taken) } else { Err("a step was left out".into()) }
}

struct Sides<'a> {
    start: &'a Document,
    /// Every undo step, the page's document (`at`), every redo step.
    docs: &'a [&'a Document],
    at: usize,
    /// Who writes on this page.
    author: &'a str,
    /// The comments that are being answered on it.
    replying: &'a [u32],
}

type Comments = BTreeMap<u32, Comment>;

/// What is to be done, decided on the document shown and carried out in every step.
struct Plan {
    start: Comments,
    newer: Comments,
    /// Deleted in the newer file, and nothing here speaks against it.
    removed: BTreeSet<u32>,
    /// New in the newer file.
    added: BTreeSet<u32>,
    /// Other words in the newer file.
    changed: BTreeSet<u32>,
    /// Of those: here they were changed too, to the same. Taken only where a step has the old ones.
    kept_words: BTreeSet<u32>,
    /// Resolved or opened again in the newer file.
    resolved: BTreeSet<u32>,
    /// The words that count as "not changed here", as the program writes them.
    old_words: BTreeMap<u32, BTreeSet<u64>>,
    /// Every step's words of the comments that matter, as the program writes them.
    words: HashMap<BlocksKey, u64>,
}

fn is_same(a: &Comment, b: &Comment) -> bool {
    a.date == b.date && a.author == b.author
}

/// Whether `doc` has this very comment, not another one with its number.
fn has(doc: &Document, c: &Comment) -> bool {
    doc.comments.get(&c.number).is_some_and(|x| x.date == c.date && x.author == c.author)
}

/// Comment `id` and all above it.
fn upwards(id: u32, parent: impl Fn(u32) -> Option<u32>) -> Vec<u32> {
    let mut out = vec![id];
    while let Some(p) = out.last().and_then(|id| parent(*id)).filter(|p| !out.contains(p)) {
        out.push(p);
    }
    out
}

impl Plan {
    fn new(sides: &Sides, start: &[u8], newer: &[u8]) -> Result<Plan, String> {
        let by_number = |bytes| Ok::<Comments, String>(comments_in(bytes)?.into_iter().map(|c| (c.number, c)).collect());
        let (start, newer) = (by_number(start)?, by_number(newer)?);
        let page = sides.docs.get(sides.at).ok_or("no document")?;
        let deleted: BTreeSet<u32> = start.values().filter(|c| !newer.get(&c.number).is_some_and(|n| is_same(c, n))).map(|c| c.number).collect();
        // One that a step has already is the page's own.
        let is_new = |c: &&Comment| !start.get(&c.number).is_some_and(|s| is_same(c, s)) && !sides.docs.iter().any(|d| has(d, c));
        let added = newer.values().filter(is_new).map(|c| c.number).collect();
        let both = || start.values().filter(|c| !deleted.contains(&c.number)).filter_map(|c| Some((c, newer.get(&c.number)?)));
        let resolved = both().filter(|(a, b)| a.resolved != b.resolved).map(|(c, _)| c.number).collect();
        let mut changed: BTreeSet<u32> = both().filter(|(a, b)| a.whole != b.whole).map(|(c, _)| c.number).collect();
        let mut plan = Plan {
            removed: BTreeSet::new(),
            added,
            changed: BTreeSet::new(),
            kept_words: BTreeSet::new(),
            resolved,
            old_words: BTreeMap::new(),
            words: HashMap::new(),
            start,
            newer,
        };
        if deleted.is_empty() && changed.is_empty() {
            return Ok(plan);
        }
        // A file from Word says the same words in another way than our program does.
        let doubtful: Vec<u32> = deleted.union(&changed).copied().collect();
        let of_start: Vec<&Blocks> = doubtful.iter().filter_map(|id| words_of(sides.start, *id)).collect();
        let written = as_written(sides.start, &of_start)?;
        for id in &doubtful {
            let ours = words_of(sides.start, *id).and_then(|b| written.get(&key(b)).copied());
            let read = plan.start.get(id).map(|c| c.whole);
            plan.old_words.insert(*id, ours.into_iter().chain(read).collect());
        }
        changed.retain(|id| plan.newer.get(id).is_some_and(|c| !plan.old_words.get(id).is_some_and(|w| w.contains(&c.whole))));
        plan.changed = changed;
        let here = sides.docs.iter().flat_map(|d| doubtful.iter().filter_map(|id| words_of(d, *id)));
        let here: HashMap<BlocksKey, &Blocks> = here.map(|b| (key(b), b)).collect();
        plan.words = as_written(page, &here.into_values().collect::<Vec<_>>())?;
        plan.kept_words = plan.changed.iter().copied().filter(|id| page.comments.contains_key(id) && !plan.has_old_words(page, *id)).collect();
        // Saved, one side's words would replace the other's, and nobody would hear of it.
        let here = |id: u32| words_of(page, id).and_then(|b| plan.words.get(&key(b)));
        if plan.kept_words.iter().any(|id| here(*id) != plan.newer.get(id).map(|c| &c.whole)) {
            return Err("a comment was changed on both sides".into());
        }
        // What was deleted there stays here if its words were changed here, if somebody answers it
        // here, or if it was made here and is still being written; with all it answers itself.
        let mut stays = BTreeSet::new();
        for (id, c) in &page.comments {
            let known = plan.start.get(id).filter(|s| has(page, s));
            let own = match known {
                Some(_) if !deleted.contains(id) => false,
                Some(_) => !plan.has_old_words(page, *id) || (c.author == sides.author && page.plain_text(StoryRef::Part(c.part)).trim().is_empty()),
                None => true,
            };
            if own || sides.replying.contains(id) {
                stays.extend(upwards(*id, |id| page.comments.get(&id)?.parent));
            }
        }
        plan.removed = deleted.difference(&stays).copied().collect();
        Ok(plan)
    }

    /// Whether `doc` has comment `id` with the words the start file has.
    fn has_old_words(&self, doc: &Document, id: u32) -> bool {
        let here = words_of(doc, id).and_then(|b| self.words.get(&key(b)));
        here.is_some_and(|h| self.old_words.get(&id).is_some_and(|w| w.contains(h)))
    }

    /// The thread of the newer file that comment `id` is in: its first comment.
    fn root(&self, id: u32) -> u32 {
        upwards(id, |id| self.newer.get(&id)?.parent).last().copied().unwrap_or(id)
    }

    /// Whether comment `id` is changed, or is in a thread with something new.
    fn touches(&self, id: u32) -> bool {
        let threads: BTreeSet<u32> = self.added.union(&self.changed).map(|c| self.root(*c)).collect();
        self.removed.contains(&id) || self.resolved.contains(&id) || self.changed.contains(&id) || threads.contains(&self.root(id))
    }

    /// Every document with the comments in it, and which of them have no place in the one shown.
    fn carry_out(&self, newer_doc: &Document, docs: &[&Document], at: usize, clipboard: &str) -> Result<(Vec<Document>, Vec<u32>), String> {
        // In every step the same story for the same comment: a caret in it stays there after Undo.
        let first = docs.iter().filter_map(|d| d.parts.keys().next_back()).max().map_or(1, |m| m.saturating_add(1));
        let parts: BTreeMap<u32, u32> = self.newer.keys().copied().zip(first..u32::MAX).collect();
        if parts.len() < self.newer.len() {
            return Err("no free story number".into());
        }
        let mut reader = Reader::default();
        let newer_text = reader.read(newer_doc);
        let places = newer_text.places();
        let mut work = Work { plan: self, newer_doc, newer_text: &newer_text, places: &places, parts: &parts, blocks: HashMap::new() };
        let mut out: Vec<Option<Document>> = docs.iter().map(|_| None).collect();
        let mut no_place = Vec::new();
        // From the step that has the newer file's text (it was saved there) outwards: from one step
        // to the next little changes, so a comment is followed through all that was written since.
        let near = |i: &usize| i.abs_diff(at);
        let same = (0..docs.len()).filter(|i| docs.get(*i).is_some_and(|d| reader.read(d).is_like(&newer_text)));
        let from = same.min_by_key(near).unwrap_or(at);
        let back = (0..from).rev();
        let forth = from + 1..docs.len();
        let mut run = |order: &mut dyn Iterator<Item = usize>, before: Option<Rc<Step>>| -> Result<Option<Rc<Step>>, String> {
            let mut before = before;
            for i in order {
                let doc = docs.get(i).ok_or("no document")?;
                let (new, step) = work.step(doc, &reader.read(doc), before.as_deref(), if i == at { clipboard } else { "" })?;
                #[cfg(test)]
                let new = tests::spoiled(new);
                if !same_but_for_comments(doc, &new) {
                    return Err("more than the comments would change".into());
                }
                if i == at {
                    no_place = self.account(doc, &new, &step)?;
                }
                if let Some(o) = out.get_mut(i) {
                    *o = Some(new);
                }
                before = Some(Rc::new(step));
            }
            Ok(before)
        };
        let first = run(&mut std::iter::once(from), None)?;
        run(&mut { back }, first.clone())?;
        run(&mut { forth }, first)?;
        Ok((out.into_iter().flatten().collect(), no_place))
    }

    /// The new and changed comments that are not in the document shown ([`Plan::account`] says why).
    fn gone(&self, docs: &[Document], at: usize) -> Vec<Gone> {
        let new = self.added.union(&self.changed).filter_map(|id| self.newer.get(id));
        let not_shown = new.filter(|c| docs.get(at).is_some_and(|d| !has(d, c)));
        not_shown.map(|c| Gone { author: c.author.clone(), comes_back: docs.iter().any(|d| has(d, c)) }).collect()
    }

    /// The new and changed comments of the newer file, and all they answer.
    fn wanted(&self) -> BTreeSet<u32> {
        self.added.union(&self.changed).flat_map(|id| upwards(*id, |id| self.newer.get(&id)?.parent)).collect()
    }

    /// Every comment that came in is at its words, or without a place (those are given back), or
    /// its text was deleted ([`Fate`]). None is missing for another reason.
    fn account(&self, old: &Document, new: &Document, step: &Step) -> Result<Vec<u32>, String> {
        let placed = Reader::default().read(new).places();
        let mut no_place = Vec::new();
        for id in self.wanted() {
            let c = self.newer.get(&id).ok_or("a comment that wasn't read")?;
            if !has(new, c) {
                if step.found.get(&self.root(id)) != Some(&Found::Gone) {
                    return Err("a comment would be left out".into());
                }
            } else if c.parent.is_none() && !has(old, c) && !placed.contains_key(&id) {
                no_place.push(id);
            }
        }
        Ok(no_place)
    }
}

/// One step's text, and where the comments that were looked for are in it.
struct Step {
    text: Text,
    found: BTreeMap<u32, Found>,
    /// Only of those whose words were left alone or deleted.
    fates: BTreeMap<u32, Fate>,
    /// Those of whose words something was put elsewhere, or changed elsewhere: perhaps they were
    /// moved, by copy, paste and delete. It stays so in every step after that, and such a comment is
    /// never taken for deleted.
    elsewhere: BTreeSet<u32>,
}

/// What became of a comment's words since they were last whole: some were taken away, nothing was
/// typed or put where they were (whether any were put elsewhere: [`Step::elsewhere`]). As soon as a step does
/// anything else to them there is no fate any more, and the comment is never taken for deleted.
#[derive(Clone)]
struct Fate {
    /// The words that are left, or the point where they were.
    left: Span,
    taken: Vec<String>,
}

/// A comment mark to put in: before the letter `at`, or after the one before it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Mark {
    id: u32,
    at: usize,
    kind: MarkKind,
}

/// In the order in which they are put in at one and the same place, the last one first in the text.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum MarkKind {
    Start,
    /// Both marks of a comment on no text.
    Both,
    End,
}

/// What is done to a block: the marks taken out, and put in (at a path inside the block).
#[derive(Clone, Default, PartialEq, Eq, Hash)]
struct Edit {
    out: Vec<u32>,
    into: Vec<(Vec<u32>, Mark)>,
}

struct Work<'a> {
    plan: &'a Plan,
    newer_doc: &'a Document,
    newer_text: &'a Text,
    /// Where each comment is in the newer file (none: without a place there too).
    places: &'a BTreeMap<u32, Span>,
    parts: &'a BTreeMap<u32, u32>,
    /// Blocks changed so far: steps share theirs, and go on sharing them.
    blocks: HashMap<(*const Block, Edit), Arc<Block>>,
}

impl Work<'_> {
    fn step(&mut self, old: &Document, text: &Text, before: Option<&Step>, clipboard: &str) -> Result<(Document, Step), String> {
        let plan = self.plan;
        let mut doc = old.clone();
        // Out: with all that only an undone step says in answer.
        let gone: BTreeSet<u32> = old
            .comments
            .keys()
            .copied()
            .filter(|id| {
                let gone = |id: &u32| plan.removed.contains(id) && plan.start.get(id).is_some_and(|c| has(old, c));
                !plan.newer.get(id).is_some_and(|c| has(old, c)) && upwards(*id, |id| old.comments.get(&id)?.parent).iter().any(gone)
            })
            .collect();
        for id in &gone {
            if let Some(c) = doc.comments.remove(id) {
                doc.parts.remove(&c.part);
            }
        }
        for (id, c) in plan.newer.iter().filter(|(_, c)| has(old, c)) {
            if plan.changed.contains(id) && (!plan.kept_words.contains(id) || plan.has_old_words(old, *id)) {
                let words = plain_words(self.newer_doc, *id)?;
                let part = old.comments.get(id).and_then(|c| doc.parts.get_mut(&c.part)).ok_or("a comment without words")?;
                part.blocks = words;
            }
            if let Some(here) = doc.comments.get_mut(id).filter(|_| plan.resolved.contains(id)) {
                here.resolved = c.resolved;
            }
        }
        let (mut found, mut fates, mut elsewhere) = (BTreeMap::new(), BTreeMap::new(), BTreeSet::new());
        let mut put: Vec<(u32, Span)> = Vec::new();
        let (file, lines) = (self.newer_text.lines(), text.lines());
        let look = Look {
            file: &file,
            lines: &lines,
            newer: self.newer_text,
            places: self.places,
            text,
            before,
            direct: Default::default(),
            beside: Default::default(),
            change: Default::default(),
            at: Default::default(),
        };
        let wanted = plan.wanted();
        let roots: BTreeSet<u32> = wanted.iter().map(|id| plan.root(*id)).collect();
        for root in roots {
            // Also those that need no mark in this step: the step beside it goes by them.
            for id in self.places.keys().filter(|id| plan.root(**id) == root) {
                let (at, fate, other) = look.find(*id);
                found.insert(*id, at);
                elsewhere.extend(other.then_some(*id));
                fates.extend(fate.map(|f| (*id, f)));
            }
            let place = |id: u32| found.get(&id).copied().unwrap_or(Found::Unsure);
            let there = plan.newer.get(&root).is_some_and(|c| has(old, c));
            // Its text was deleted here: it goes with it. Not when it was cut and may be pasted.
            let cut = fates.get(&root).is_some_and(|f: &Fate| f.taken.iter().any(|w| clipboard.contains(w.as_str())));
            if !there && place(root) == Found::Gone && !cut {
                continue;
            }
            // Where the thread was deleted all of it is back; where only an answer was, only what is
            // new, or has something new below it.
            let missing = plan.newer.iter().filter(|(id, c)| plan.root(**id) == root && !has(old, c) && (!there || wanted.contains(id)));
            for (id, _) in missing {
                if doc.comments.contains_key(id) {
                    return Err(format!("two comments with the number {id}"));
                }
                let part = *self.parts.get(id).ok_or("no story number")?;
                let from = self.newer_doc.comments.get(id).ok_or("a comment that wasn't read")?;
                doc.parts.insert(part, Part { kind: PartKind::Comment, blocks: plain_words(self.newer_doc, *id)?, ..Default::default() });
                doc.comments.insert(*id, wordcraft_engine::doc::Comment { part, ..from.clone() });
                if let Found::At(span) = place(*id) {
                    put.push((*id, span));
                }
            }
        }
        self.marks(&mut doc, text, &gone, &put)?;
        Ok((doc, Step { text: text.clone(), found, fates, elsewhere }))
    }

    /// Takes the marks of `gone` out of `doc` and puts in those of `put`.
    fn marks(&mut self, doc: &mut Document, text: &Text, gone: &BTreeSet<u32>, put: &[(u32, Span)]) -> Result<(), String> {
        let mut edits: BTreeMap<(StoryRef, u32), Edit> = BTreeMap::new();
        let block = |p: &Para| Some((p.story, *p.path.0.first()?));
        let new: BTreeSet<u32> = put.iter().map(|(id, _)| *id).collect();
        for p in text.paras.iter() {
            for (id, ..) in p.seen.marks.iter().filter(|(id, ..)| gone.contains(id) || new.contains(id)) {
                let edit = edits.entry(block(p).ok_or("no block")?).or_default();
                if !edit.out.contains(id) {
                    edit.out.push(*id);
                }
            }
        }
        for (id, span) in put {
            let marks = if span.start == span.end {
                vec![(span.start, MarkKind::Both)]
            } else {
                vec![(span.start, MarkKind::Start), (span.end, MarkKind::End)]
            };
            for (spot, kind) in marks {
                let p = text.paras.get(spot.para).ok_or("no paragraph")?;
                let path = p.path.0.get(1..).unwrap_or_default().to_vec();
                edits.entry(block(p).ok_or("no block")?).or_default().into.push((path, Mark { id: *id, at: spot.at, kind }));
            }
        }
        for ((story, at), edit) in edits {
            let blocks = doc.story_mut(story).map_err(|e| e.to_string())?;
            let slot = usize::try_from(at).ok().and_then(|i| blocks.get_mut(i)).ok_or("no block")?;
            // The old block lives as long as the step it is in, so its address names it.
            let key = (Arc::as_ptr(slot), edit);
            if let Some(done) = self.blocks.get(&key) {
                *slot = done.clone();
                continue;
            }
            let mut new = (**slot).clone();
            let mut result = Ok(());
            each_para(&mut new, &mut Vec::new(), &mut |path, p| {
                let into: Vec<Mark> = key.1.into.iter().filter(|(at, _)| at == path).map(|(_, m)| *m).collect();
                if let Err(e) = remark(p, |id| key.1.out.contains(&id), into) {
                    result = Err(e);
                }
            });
            result?;
            let new = Arc::new(new);
            *slot = new.clone();
            self.blocks.insert(key, new);
        }
        Ok(())
    }
}

/// Every paragraph of a block with its path inside it.
fn each_para(b: &mut Block, path: &mut Vec<u32>, f: &mut dyn FnMut(&[u32], &mut Paragraph)) {
    match b {
        Block::Para(p) => f(path, p),
        Block::Table(t) => {
            for (r, row) in (0..).zip(&mut t.rows) {
                for (c, cell) in (0..).zip(&mut row.cells) {
                    for (i, b) in (0..).zip(&mut cell.blocks) {
                        path.extend([r, c, i]);
                        each_para(Arc::make_mut(b), path, f);
                        path.truncate(path.len() - 3);
                    }
                }
            }
        }
    }
}

/// Takes the comment marks out of a paragraph for which `out` says so, and puts `into` in.
fn remark(p: &mut Paragraph, out: impl Fn(u32) -> bool, mut into: Vec<Mark>) -> Result<(), String> {
    let gone: Vec<usize> = p.objects_with_offsets().filter(|(_, o)| mark(o).is_some_and(|(id, _)| out(id))).map(|(off, _)| off).collect();
    if gone.is_empty() && into.is_empty() {
        return Ok(());
    }
    // Emptying a paragraph gives its mark the look of what was in it: here that was nothing.
    let look = p.mark.clone();
    for off in gone.into_iter().rev() {
        p.delete(off, off + OBJ.len_utf8()).map_err(|e| e.to_string())?;
    }
    p.mark = look;
    into.sort_by_key(|m| (std::cmp::Reverse(m.at), m.kind));
    // The last one in the text first, so the letters before it stay where they are.
    let letters: Vec<(usize, char)> = letters(p).collect();
    for m in into {
        let before = m.at.checked_sub(1).and_then(|i| letters.get(i));
        let after_before = before.map_or(0, |(off, c)| off + c.len_utf8());
        let off = if m.kind == MarkKind::Start { letters.get(m.at).map_or(p.len(), |(off, _)| *off) } else { after_before };
        // The look of the text beside it: what is typed there next takes it over.
        let beside = if m.kind == MarkKind::Start { p.props_of_char(off) } else { before.map_or(&p.mark, |(off, _)| p.props_of_char(*off)) };
        let props = CharProps { ins: None, del: None, fmt_change: None, ..beside.clone() };
        let mut put = |o| p.insert_object(off, o, &props).map_err(|e| e.to_string());
        if m.kind != MarkKind::Start {
            put(InlineObject::CommentEnd { id: m.id })?;
        }
        if m.kind != MarkKind::End {
            put(InlineObject::CommentStart { id: m.id })?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- places

/// A paragraph's text as [`starbase_design::comment_place`] reads it, and the comment marks in it
/// (number, whether it is the start, the letters before it).
#[derive(Debug)]
struct Seen {
    text: String,
    hash: u64,
    marks: Vec<(u32, bool, usize)>,
}

#[derive(Clone, Debug)]
struct Para {
    story: StoryRef,
    path: Path,
    /// Its address: a paragraph nobody touched is the same one in the next step.
    is: *const Paragraph,
    seen: Rc<Seen>,
}

/// The document's text: the body, then headers, footers, notes and text boxes as they are read.
#[derive(Clone, Debug)]
struct Text {
    paras: Rc<Vec<Para>>,
}

impl Text {
    fn lines(&self) -> Vec<&str> {
        self.paras.iter().map(|p| p.seen.text.as_str()).collect()
    }

    /// Where the comments are; not those that have only one mark, or marks in two stories.
    fn places(&self) -> BTreeMap<u32, Span> {
        let (mut starts, mut ends) = (BTreeMap::new(), BTreeMap::new());
        for (para, p) in self.paras.iter().enumerate() {
            for (id, start, at) in &p.seen.marks {
                if *start {
                    starts.entry(*id).or_insert(Spot { para, at: *at });
                } else {
                    ends.insert(*id, Spot { para, at: *at });
                }
            }
        }
        let pair = |(id, start): (u32, Spot)| Some((id, Span { start, end: *ends.get(&id)? }));
        starts.into_iter().filter_map(pair).filter(|(_, s)| s.start <= s.end && self.one_story(*s).is_some()).collect()
    }

    /// The same text, whatever comments are on it.
    fn is_like(&self, other: &Text) -> bool {
        self.paras.len() == other.paras.len() && self.paras.iter().zip(other.paras.iter()).all(|(a, b)| a.seen.hash == b.seen.hash)
    }

    /// The words at `s`, a piece for each paragraph that has some of them.
    fn pieces(&self, s: Span) -> Vec<String> {
        let piece = |i: usize| -> String {
            let from = if i == s.start.para { s.start.at } else { 0 };
            let to = if i == s.end.para { s.end.at } else { usize::MAX };
            self.paras.get(i).map(|p| p.seen.text.chars().take(to).skip(from).collect()).unwrap_or_default()
        };
        (s.start.para..=s.end.para).map(piece).filter(|p| !p.is_empty()).collect()
    }

    fn one_story(&self, s: Span) -> Option<StoryRef> {
        let (a, b) = (self.paras.get(s.start.para)?.story, self.paras.get(s.end.para)?.story);
        (a == b).then_some(a)
    }
}

/// Reads documents; a paragraph many steps share is read once.
#[derive(Default)]
struct Reader {
    seen: HashMap<*const Paragraph, Rc<Seen>>,
}

impl Reader {
    fn read(&mut self, doc: &Document) -> Text {
        let only_body = doc.parts.values().all(|p| p.kind == PartKind::Comment);
        let stories = if only_body { vec![StoryRef::Body] } else { doc.shown_stories() };
        let mut paras = Vec::new();
        for story in stories {
            for path in doc.para_paths(story) {
                let Some(p) = doc.para(story, &path) else { continue };
                let is = std::ptr::from_ref(p);
                let seen = self.seen.entry(is).or_insert_with(|| Rc::new(see(doc, p))).clone();
                paras.push(Para { story, path, is, seen });
            }
        }
        Text { paras: Rc::new(paras) }
    }
}

fn mark(o: &InlineObject) -> Option<(u32, bool)> {
    match o {
        InlineObject::CommentStart { id } => Some((*id, true)),
        InlineObject::CommentEnd { id } => Some((*id, false)),
        _ => None,
    }
}

/// A mark that comes and goes without the text changing.
fn is_no_letter(o: &InlineObject) -> bool {
    use InlineObject::{BookmarkEnd, BookmarkStart, PermEnd, PermStart};
    mark(o).is_some() || matches!(o, BookmarkStart { .. } | BookmarkEnd { .. } | PermStart { .. } | PermEnd { .. })
}

/// What counts as a letter in a paragraph, with its place: pictures and other objects too.
fn letters(p: &Paragraph) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut objects = p.objects.iter();
    p.text.char_indices().filter(move |(_, c)| *c != OBJ || !objects.next().is_some_and(is_no_letter))
}

fn see(doc: &Document, p: &Paragraph) -> Seen {
    let mut seen = Seen { text: String::with_capacity(p.text.len()), hash: 0, marks: Vec::new() };
    let mut objects = p.objects.iter();
    let mut count = 0;
    for c in p.text.chars() {
        let o = if c == OBJ { objects.next() } else { None };
        if let Some((id, start)) = o.and_then(mark) {
            seen.marks.push((id, start, count));
        }
        if !o.is_some_and(is_no_letter) {
            seen.text.push(o.map_or(c, |o| sign(doc, o)));
            count += 1;
        }
    }
    let mut h = DefaultHasher::new();
    seen.text.hash(&mut h);
    seen.hash = h.finish();
    seen
}

/// A letter that stands for an object, the same for the same kind with the same content: so a
/// comment on a picture is not found again on another picture.
fn sign(doc: &Document, o: &InlineObject) -> char {
    let mut h = DefaultHasher::new();
    std::mem::discriminant(o).hash(&mut h);
    o.plain_text().hash(&mut h);
    if let InlineObject::Image { media, .. } = o {
        doc.media.get(media).hash(&mut h);
    }
    // A plane of Unicode for private use.
    u32::try_from(h.finish() % 0xFFFD).ok().and_then(|n| char::from_u32(0xF0000 + n)).unwrap_or(OBJ)
}

/// Looks for the newer file's places in one step.
struct Look<'a> {
    newer: &'a Text,
    places: &'a BTreeMap<u32, Span>,
    text: &'a Text,
    /// The step beside it, done already.
    before: Option<&'a Step>,
    /// The newer file's lines, and this step's.
    file: &'a [&'a str],
    lines: &'a [&'a str],
    direct: std::cell::OnceCell<Search<'a>>,
    beside: std::cell::OnceCell<BTreeMap<u32, Found>>,
    change: std::cell::OnceCell<Change<'a>>,
    /// Where each paragraph is, in the step beside it and in this one (`None`: at more than one place).
    at: std::cell::OnceCell<[HashMap<*const Paragraph, Option<usize>>; 2]>,
}

impl Look<'_> {
    /// Where comment `id` is, what became of its words, and whether some of them were put or changed
    /// elsewhere. Gone: only by its fate, and only if there was nothing elsewhere.
    fn find(&self, id: u32) -> (Found, Option<Fate>, bool) {
        let Some(place) = self.places.get(&id) else { return (Found::Unsure, None, false) };
        let words = self.newer.pieces(*place);
        if words.iter().all(|w| w.trim().is_empty()) {
            return (self.place(id), None, false); // on no words: there is nothing that can be deleted
        }
        let none_left = |f: &Fate| self.text.pieces(f.left).iter().all(|w| w.trim().is_empty());
        let fate = self.fate(id, &words);
        if let Some(gone) = fate.as_ref().filter(|f| none_left(f))
            && !self.elsewhere(id, &words, Some(gone.left))
        {
            return (Found::Gone, fate, false);
        }
        let (at, fate) = match self.place(id) {
            Found::At(left) if self.text.pieces(left) == words => (Found::At(left), Some(Fate { left, taken: Vec::new() })),
            at => (at, fate),
        };
        let own = if let Found::At(own) = at { Some(own) } else { fate.as_ref().map(|f| f.left) };
        (at, fate, self.elsewhere(id, &words, own))
    }

    /// Whether some of the words of comment `id` were put elsewhere since the file, in this step or
    /// before it; or whether all of them stood elsewhere too, a copy, and were changed there while
    /// its own (at `own` now) stayed. Single words changed elsewhere say nothing: text is full of them.
    fn elsewhere(&self, id: u32, words: &[String], own: Option<Span>) -> bool {
        let Some(b) = self.before else { return false };
        if b.elsewhere.contains(&id) {
            return true;
        }
        let change = self.change.get_or_init(|| Change::new(&b.text, self.text));
        let was = if let Some(Found::At(own)) = b.found.get(&id) { Some(*own) } else { b.fates.get(&id).map(|f| f.left) };
        let text = |t: &Text, own: Option<Span>| own.map(|o| t.pieces(o)).filter(|p| !p.is_empty());
        let stayed = text(&b.text, was).is_some_and(|w| text(self.text, own).is_some_and(|o| o == w));
        let count = |p: &str| (beside(&b.text.paras, &change.was, was, p), beside(&self.text.paras, &change.is, own, p));
        let more = |p: &str| {
            let (before, now) = count(p);
            now > before
        };
        let less = |p: &str| {
            let (before, now) = count(p);
            now < before
        };
        let copies = words.iter().map(|w| w.trim()).filter(|w| w.split_whitespace().nth(1).is_some());
        let came = change.came();
        parts(words).into_iter().any(|p| came.contains(p) && more(p)) || (stayed && copies.into_iter().any(less))
    }

    /// Where the words at `span` of the step beside it are, if they are whole and there as often.
    fn whole(&self, span: Span) -> Option<Span> {
        let b = self.before?;
        let words = b.text.pieces(span);
        let to = self.change.get_or_init(|| Change::new(&b.text, self.text)).follow(&Fate { left: span, taken: Vec::new() })?;
        let same =
            !words.is_empty() && self.text.pieces(to.left) == words && words.iter().all(|w| count(&b.text.paras, w) == count(&self.text.paras, w));
        same.then_some(to.left)
    }

    /// What became of its words. None when that can't be told, or when as many as in the file still
    /// stand here as its own go: they were copied first. [`Look::elsewhere`] doesn't see all of that:
    /// a line doubled right above itself reads as one put in below, and it knows no words of signs.
    fn fate(&self, id: u32, words: &[String]) -> Option<Fate> {
        let b = self.before?;
        let old = b.fates.get(&id)?;
        let untouched = if old.taken.is_empty() { self.untouched(&b.text, old.left) } else { None };
        let fate = match untouched {
            Some(left) => Fate { left, taken: Vec::new() },
            _ => self.change.get_or_init(|| Change::new(&b.text, self.text)).follow(old)?,
        };
        // Not from the text into a header.
        let stays = matches!(self.checked(&b.text, old.left, Found::At(fate.left)), Found::At(_));
        let copied = || words.iter().any(|w| !w.trim().is_empty() && count(&self.text.paras, w.trim()) >= count(&self.newer.paras, w.trim()));
        (stays && !(old.taken.is_empty() && !fate.taken.is_empty() && copied())).then_some(fate)
    }

    /// Where it is, if that is certain.
    fn place(&self, id: u32) -> Found {
        let beside = self.before.and_then(|b| match b.found.get(&id)? {
            Found::At(span) => Some((b, *span)),
            _ => None,
        });
        if let Some(span) = beside.and_then(|(b, span)| self.untouched(&b.text, span).or_else(|| self.whole(span))) {
            return Found::At(span);
        }
        // From one step to the next there is little to compare; the file can be far away.
        let beside = self.beside.get_or_init(|| {
            let Some(b) = self.before else { return BTreeMap::new() };
            let (old, new) = (b.text.lines(), self.text.lines());
            let search = Search::new(&old, &new);
            let known = b.found.iter().filter_map(|(id, f)| if let Found::At(s) = f { Some((*id, *s)) } else { None });
            known.map(|(id, s)| (id, self.checked(&b.text, s, search.find(s)))).collect()
        });
        if let Some(found) = beside.get(&id).filter(|f| matches!(f, Found::At(_))) {
            return *found;
        }
        let Some(place) = self.places.get(&id) else { return Found::Unsure };
        let found = self.direct.get_or_init(|| Search::new(self.file, self.lines)).find(*place);
        // Whether it was deleted the file can't tell: only its fate.
        if found == Found::Gone { Found::Unsure } else { self.checked(self.newer, *place, found) }
    }

    /// The same paragraphs, not only the same words, as in the step beside it.
    fn untouched(&self, old: &Text, span: Span) -> Option<Span> {
        let run = old.paras.get(span.start.para..=span.end.para)?;
        let new = &self.text.paras;
        let first = run.first()?.is;
        let places = |t: &Text| {
            let mut out = HashMap::with_capacity(t.paras.len());
            t.paras.iter().enumerate().for_each(|(i, p)| _ = out.entry(p.is).and_modify(|x| *x = None).or_insert(Some(i)));
            out
        };
        let [there, here] = self.at.get_or_init(|| [places(old), places(self.text)]);
        let (Some(Some(_)), Some(Some(at))) = (there.get(&first), here.get(&first)) else { return None };
        let at = *at;
        let same = new.get(at..at + run.len())?.iter().zip(run).all(|(a, b)| a.is == b.is && a.story == b.story);
        let to = |s: Spot| Spot { para: s.para - span.start.para + at, at: s.at };
        same.then(|| Span { start: to(span.start), end: to(span.end) })
    }

    /// Never from the text into a header or a note, and never over two of them.
    fn checked(&self, old: &Text, from: Span, found: Found) -> Found {
        let Found::At(to) = found else { return found };
        let body = |t: &Text, s| t.one_story(s).map(|s| s == StoryRef::Body);
        if body(self.text, to).is_some() && body(self.text, to) == body(old, from) { found } else { Found::Unsure }
    }
}

/// How often `words` stand in these paragraphs.
fn count(paras: &[Para], words: &str) -> usize {
    paras.iter().map(|p| p.seen.text.matches(words).count()).sum()
}

/// The parts of a comment's words by which they are known elsewhere: each word of four letters or
/// more, every six letters of a longer one, two words in a row, and all of them if they are fewer.
fn parts(words: &[String]) -> BTreeSet<&str> {
    let mut out = BTreeSet::new();
    for line in words {
        out.extend(Some(line.trim()).filter(|l| l.chars().count() < 8 && !l.is_empty()));
        let mut last: Option<usize> = None;
        for (from, word) in
            line.split(|c: char| !c.is_alphanumeric()).map(|w| (w.as_ptr().addr() - line.as_ptr().addr(), w)).filter(|(_, w)| !w.is_empty())
        {
            let to = from + word.len();
            out.extend(last.and_then(|l| line.get(l..to)));
            last = Some(from);
            let ends: Vec<usize> = word.char_indices().map(|(i, _)| i).chain([word.len()]).collect();
            if ends.len() > 4 {
                out.insert(word);
            }
            out.extend(ends.iter().zip(ends.iter().skip(6)).filter_map(|(a, b)| word.get(*a..*b)));
        }
    }
    out
}

/// How often `part` stands in these paragraphs beside the words at `own`.
fn beside(paras: &[Para], these: &std::ops::Range<usize>, own: Option<Span>, part: &str) -> usize {
    let count = |t: &str| t.matches(part).count();
    let letter = |t: &str, at: usize| t.char_indices().nth(at).map_or(t.len(), |(i, _)| i);
    let one = |(i, p): (usize, &Para)| {
        let text = p.seen.text.as_str();
        match own.filter(|o| o.start.para <= i && i <= o.end.para) {
            Some(o) => {
                let before = if i == o.start.para { letter(text, o.start.at) } else { 0 };
                let after = if i == o.end.para { letter(text, o.end.at) } else { text.len() };
                count(text.get(..before).unwrap_or_default()) + count(text.get(after..).unwrap_or_default())
            }
            None => count(text),
        }
    };
    paras.iter().enumerate().skip(these.start).take(these.len()).map(one).sum()
}

/// Between two paragraphs, where they are read as one text.
const PARA: char = '\u{2029}';

/// What one step did to the text: all between the first and the last paragraph that is another one.
struct Change<'a> {
    old: &'a [Para],
    new: &'a [Para],
    /// Those paragraphs, before and after.
    was: std::ops::Range<usize>,
    is: std::ops::Range<usize>,
    came: std::cell::OnceCell<String>,
}

impl<'a> Change<'a> {
    fn new(old: &'a Text, new: &'a Text) -> Change<'a> {
        let (old, new) = (old.paras.as_slice(), new.paras.as_slice());
        let same = |(a, b): &(&Para, &Para)| a.seen.text == b.seen.text;
        let most = old.len().min(new.len());
        let begin = old.iter().zip(new).take_while(same).count();
        let end = old.iter().rev().zip(new.iter().rev()).take_while(same).count().min(most - begin);
        Change { old, new, was: begin..old.len() - end, is: begin..new.len() - end, came: Default::default() }
    }

    /// The text that came, with some of what stands beside it: a word may have been written on.
    fn came(&self) -> &str {
        self.came.get_or_init(|| {
            let read = |paras: &[Para], r: &std::ops::Range<usize>| -> Vec<char> {
                let lines: Vec<&str> = paras.get(r.clone()).unwrap_or_default().iter().map(|p| p.seen.text.as_str()).collect();
                lines.join("\u{2029}").chars().collect()
            };
            let (a, b) = (read(self.old, &self.was), read(self.new, &self.is));
            let begin = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
            let end = a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count();
            const BESIDE: usize = 60;
            let (from, to) = (begin.min(b.len() - end).saturating_sub(BESIDE), begin.max(b.len() - end) + BESIDE);
            b.iter().skip(from).take(to - from).collect()
        })
    }

    /// The fate of the same words after this step.
    fn follow(&self, fate: &Fate) -> Option<Fate> {
        let (left, taken) = (fate.left, &fate.taken);
        let part = |paras: &'a [Para], r: &std::ops::Range<usize>| paras.get(r.clone()).unwrap_or_default();
        // However few letters they are: what is asked in `parts` is longer.
        if taken.iter().any(|w| count(part(self.new, &self.is), w) > count(part(self.old, &self.was), w)) {
            return None; // there they are
        }
        let shift = |para: usize| (para + self.is.end).checked_sub(self.was.end);
        // A line put in right before or after it may be in its place.
        if left.end.para + 1 < self.was.start {
            return Some(fate.clone());
        }
        if left.start.para > self.was.end {
            let to = |s: Spot| Some(Spot { para: shift(s.para)?, ..s });
            return Some(Fate { left: Span { start: to(left.start)?, end: to(left.end)? }, taken: taken.clone() });
        }
        let first = self.was.start.min(left.start.para);
        let was = first..self.was.end.max(left.end.para + 1);
        let read = |paras: &[Para]| -> Option<Vec<char>> {
            let lines: Vec<&str> = paras.iter().map(|p| p.seen.text.as_str()).collect();
            (!lines.iter().any(|l| l.contains(PARA))).then(|| lines.join("\u{2029}").chars().collect())
        };
        let (a, b) = (read(part(self.old, &was))?, read(part(self.new, &(first..shift(was.end)?)))?);
        let skip = |s: Spot| part(self.old, &(first..s.para)).iter().map(|p| p.seen.text.chars().count() + 1).sum::<usize>() + s.at;
        let (from, to) = (skip(left.start), skip(left.end));
        let begin = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
        let end = a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count();
        // One letter of two alike went: which one can't be told, so it is a range of places.
        let first_at = |len: usize| len.saturating_sub(end).min(begin);
        let gone = a.len().saturating_sub(b.len());
        let (start, stop, more) = if begin + end < a.len().min(b.len()) {
            // Other text in place of `begin..`: whole again only if that is beside the words.
            let (before, after) = (a.len() - end <= from, begin >= to);
            let touches = !taken.is_empty() && (a.len() - end == from || begin == to);
            let beside = (before || after) && !touches;
            if !beside {
                return None;
            }
            (begin, a.len() - end, b.len() - end - begin)
        } else if b.len() > a.len() {
            // Something put in, somewhere in this range.
            let (low, high) = (first_at(a.len()), begin);
            if taken.is_empty() {
                let at = if low <= from { low } else { high };
                if at > from && at < to {
                    return None;
                }
                (at, at, b.len() - a.len())
            } else if low <= to && high >= from {
                return None;
            } else {
                (high, high, b.len() - a.len())
            }
        } else {
            // Only deleted: beside the words, if it can be read so.
            let (low, high) = (first_at(b.len()), begin);
            let at = if low + gone <= from { low } else { high };
            (at, at + gone, 0)
        };
        let to_new = |x: usize| if x <= start { x } else { x.max(stop) - stop + start + more };
        // Put in right before the words, not into them.
        let to_new_start = |x: usize| if x == start && more > 0 { x + more } else { to_new(x) };
        let mut taken = taken.clone();
        if let Some(words) = a.get(from.max(start)..to.min(stop)).filter(|_| from.max(start) < to.min(stop)) {
            taken.extend(words.split(|c| *c == PARA).map(|w| w.iter().collect::<String>().trim().to_string()).filter(|w| !w.is_empty()));
        }
        let spot = |x: usize| {
            let before = b.get(..x)?;
            let line = before.iter().rposition(|c| *c == PARA).map_or(0, |i| i + 1);
            Some(Spot { para: first + before.iter().filter(|c| **c == PARA).count(), at: x - line })
        };
        let start_at = to_new_start(from);
        Some(Fate { left: Span { start: spot(start_at)?, end: spot(to_new(to).max(start_at))? }, taken })
    }
}

// ---------------------------------------------------------------- words

/// The addresses of a comment's blocks: the same ones are the same words.
type BlocksKey = Vec<*const Block>;

fn key(b: &Blocks) -> BlocksKey {
    b.iter().map(Arc::as_ptr).collect()
}

fn words_of(doc: &Document, id: u32) -> Option<&Blocks> {
    doc.parts.get(&doc.comments.get(&id)?.part).map(|p| &p.blocks)
}

/// The words of a comment of the newer file, if they need nothing else of that file.
fn plain_words(newer: &Document, id: u32) -> Result<Blocks, String> {
    use InlineObject::{Equation, Field, FieldEnd, FieldStart, Opaque, PositionalTab, Ruby};
    let words = words_of(newer, id).ok_or("a comment without words")?;
    let plain = |o: &InlineObject| match o {
        Opaque { xml, .. } => !xml.contains(" r:"),
        _ => matches!(o, Equation { .. } | Field { .. } | FieldStart { .. } | FieldEnd | PositionalTab { .. } | Ruby { .. }),
    };
    let ok = words.iter().all(|b| b.as_para().is_some_and(|p| p.props.numbering.is_none() && p.section.is_none() && p.objects.iter().all(plain)));
    if ok { Ok(words.clone()) } else { Err("a comment with a picture, a list or a table".into()) }
}

/// What each of these words is once our program has written it ([`Comment::whole`]): the one form
/// in which words read from a file and words typed here can be compared.
fn as_written(like: &Document, words: &[&Blocks]) -> Result<HashMap<BlocksKey, u64>, String> {
    let mut doc = like.clone();
    doc.body = Document::new().body;
    doc.last_section = Default::default();
    doc.comments.clear();
    doc.parts.retain(|_, p| p.kind == PartKind::TextBox);
    for (id, words) in (0..).zip(words) {
        let part = doc.try_add_part(PartKind::Comment, (*words).clone()).map_err(|e| e.to_string())?;
        doc.comments.insert(id, wordcraft_engine::doc::Comment { part, ..Default::default() });
    }
    let written = comments_in(&save_bytes("words.docx", &doc)?)?;
    if written.len() != words.len() {
        return Err("a comment wasn't written".into());
    }
    Ok(words.iter().map(|w| key(w)).zip(written.into_iter().map(|c| c.whole)).collect())
}

// ---------------------------------------------------------------- the rest stays

/// Whether two documents are the same but for their comments.
fn same_but_for_comments(old: &Document, new: &Document) -> bool {
    let (mut a, mut b) = (old.clone(), new.clone());
    for d in [&mut a, &mut b] {
        d.comments.clear();
        d.parts.retain(|_, p| p.kind != PartKind::Comment);
    }
    if !a.parts.keys().eq(b.parts.keys()) {
        return false;
    }
    let stories = std::iter::once((&mut a.body, &mut b.body))
        .chain(a.parts.values_mut().zip(b.parts.values_mut()).map(|(a, b)| (&mut a.blocks, &mut b.blocks)));
    for (a, b) in stories {
        if a.len() != b.len() {
            return false;
        }
        // A block both share is the same: only the others are compared.
        let others: (Vec<_>, Vec<_>) = a.iter().zip(b.iter()).filter(|(a, b)| !Arc::ptr_eq(a, b)).map(|(a, b)| (a.clone(), b.clone())).unzip();
        (*a, *b) = (others.0.into_iter().collect(), others.1.into_iter().collect());
        for block in a.iter_mut().chain(b.iter_mut()) {
            each_para(Arc::make_mut(block), &mut Vec::new(), &mut |_, p| {
                // Never an error: it takes out marks where they are.
                let _ = remark(p, |_| true, Vec::new());
                p.normalize();
            });
        }
    }
    a.same_content(&b)
}

/// Where a place of `old` is in `new`, the same document with other comments.
fn moved(old: &Document, new: &Document, at: &Pos) -> Pos {
    if let StoryRef::Part(part) = at.story
        && !new.parts.contains_key(&part)
    {
        // In a comment that was deleted: to the text it was on.
        let id = old.comments.iter().find(|(_, c)| c.part == part).map(|(id, _)| *id);
        let thread = id.map(|id| upwards(id, |id| old.comments.get(&id)?.parent)).unwrap_or_default();
        let on = thread.iter().find_map(|id| mark_of(old, *id));
        return on.map_or_else(|| new.start_of(StoryRef::Body), |p| moved(old, new, &p));
    }
    let (Some(a), Some(b)) = (old.para_at(at), new.para_at(at)) else { return new.clamp(at) };
    if std::ptr::eq(a, b) || a.text == b.text {
        return new.clamp(at);
    }
    if let StoryRef::Part(part) = at.story
        && old.parts.get(&part).is_some_and(|p| p.kind == PartKind::Comment)
    {
        return new.clamp(at);
    }
    let marks = |p: &Paragraph| -> Vec<(usize, Option<(u32, bool)>)> {
        let mut objects = p.objects.iter();
        p.text.char_indices().map(|(off, c)| (off, if c == OBJ { objects.next().and_then(mark) } else { None })).collect()
    };
    let (a, b) = (marks(a), marks(b));
    let letters = a.iter().filter(|(off, m)| *off < at.off && m.is_none()).count();
    // The marks between the letter before it and the place itself.
    let passed: Vec<_> = a.iter().take_while(|(off, _)| *off < at.off).filter_map(|(_, m)| *m).collect();
    let gap = b.iter().filter(|(_, m)| m.is_none()).nth(letters).map_or(b.len(), |(off, _)| b.iter().position(|(o, _)| o == off).unwrap_or(b.len()));
    let from = b.get(..gap).unwrap_or_default().iter().rposition(|(_, m)| m.is_none()).map_or(0, |i| i + 1);
    let here = b.get(from..gap).unwrap_or_default();
    // After what it was after, and after the end of a new comment: what is typed next isn't in it.
    let known: Vec<_> = a.iter().filter_map(|(_, m)| *m).collect();
    let mut i = here.iter().rposition(|(_, m)| m.is_some_and(|m| passed.contains(&m))).map_or(0, |i| i + 1);
    while here.get(i).is_some_and(|(_, m)| m.is_some_and(|m| !m.1 && !known.contains(&m))) {
        i += 1;
    }
    let off = b.get(from + i).map_or_else(|| new.para_at(at).map_or(0, Paragraph::len), |(off, _)| *off);
    Pos { off, ..at.clone() }
}

/// Where a comment begins.
fn mark_of(doc: &Document, id: u32) -> Option<Pos> {
    std::iter::once(StoryRef::Body).chain(doc.parts.keys().map(|k| StoryRef::Part(*k))).find_map(|story| {
        doc.para_paths(story).into_iter().find_map(|path| {
            let off = doc.para(story, &path)?.objects_with_offsets().find(|(_, o)| mark(o) == Some((id, true)))?.0;
            Some(Pos { story, path, off })
        })
    })
}

#[cfg(test)]
#[path = "comment_merge_tests.rs"]
mod tests;
