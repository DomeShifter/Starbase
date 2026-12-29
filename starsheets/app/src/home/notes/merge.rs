//! Two people (or two pages) changed one notebook (card 700): note by note and field by field, so that every word
//! anybody typed is in the notebook, in a copy beside it, or in the Bin. Pure: no page, no server.

use std::collections::HashMap;

use super::book::{BIN_FIELDS, FORMAT, Item, MAX_ITEMS, MAX_NOTES, Note, Notebook, State, to_items};
use super::state::ItemOp;
use crate::home::kanban_model::fields::merge_checklist;

/// Words typed here that could not go into their note.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Copied {
    pub note: String,
    /// The note that has them now: a new one beside it, or the same one if the server had it no more.
    pub copy: String,
    /// They deleted the note.
    pub gone: bool,
}

pub(super) struct Merged {
    pub book: Notebook,
    pub copies: Vec<Copied>,
    /// Copies of notes that were deleted here: they go to the Bin too, once they are saved.
    pub to_bin: Vec<String>,
    /// Notes to be deleted for good from here, with words this page never showed: they stay in the Bin.
    pub unseen: Vec<String>,
}

type Extra = serde_json::Map<String, serde_json::Value>;

/// Which side a value comes from; `None`: both changed it, differently. `known` is what the server may have had without
/// anybody else's doing, the oldest first: theirs among them is no change of theirs, whatever I did since.
fn side<T: PartialEq + ?Sized>(known: &[&T], mine: &T, theirs: &T) -> Option<bool> {
    if mine == theirs || (!known.contains(&theirs) && known.first() == Some(&mine)) {
        Some(false)
    } else if known.contains(&theirs) {
        Some(true)
    } else {
        None
    }
}

/// The value both sides agree on, else theirs.
fn pick<T: PartialEq + Clone>(known: &[&T], mine: &T, theirs: &T) -> T {
    if side(known, mine, theirs) == Some(true) { mine.clone() } else { theirs.clone() }
}

/// What theirs was most likely made from: the one of `known` that shares the most with it. Without what only saves of mine
/// had that nobody answered: it is not known that they arrived, so it never counts as deleted by them. If one did arrive,
/// and they did delete it, it comes back: that is the right way to be wrong.
fn nearest<T: PartialEq + Clone>(known: &[&Vec<T>], theirs: &[T], same: impl Fn(&T, &T) -> bool) -> Vec<T> {
    let shared = |k: &Vec<T>| k.iter().filter(|x| theirs.contains(x)).count();
    let count = |of: &[T], x: &T| of.iter().filter(|o| same(o, x)).count();
    // The oldest of equals.
    let (Some(sure), Some(base)) = (known.first(), known.iter().rev().max_by_key(|k| shared(k))) else { return vec![] };
    let mut out: Vec<T> = vec![];
    for x in base.iter() {
        if count(&out, x) < count(sure, x).max(count(theirs, x)) {
            out.push(x.clone());
        }
    }
    out
}

/// Theirs, with what I added and without what I took off.
fn merge_labels(known: &[&Vec<String>], mine: &Vec<String>, theirs: &Vec<String>) -> Vec<String> {
    if let Some(is_mine) = side(known, mine, theirs) {
        return if is_mine { mine } else { theirs }.clone();
    }
    let base = nearest(known, theirs, |a, b| a == b);
    let kept = theirs.iter().filter(|l| mine.contains(l) || !base.contains(l));
    let added = mine.iter().filter(|l| !base.contains(l) && !theirs.contains(l));
    kept.chain(added).cloned().collect()
}

/// What a newer version keeps there, key by key; both changed: theirs.
fn merge_extra(known: &[&Extra], mine: &Extra, theirs: &Extra) -> Extra {
    let mut out = theirs.clone();
    for key in mine.keys().chain(theirs.keys()).filter(|k| !BIN_FIELDS.contains(&k.as_str())) {
        let was: Vec<Option<&serde_json::Value>> = known.iter().map(|k| k.get(key)).collect();
        match pick(&was.iter().collect::<Vec<_>>(), &mine.get(key), &theirs.get(key)) {
            Some(value) => out.insert(key.clone(), value.clone()),
            None => out.remove(key),
        };
    }
    out
}

/// The note's state, and the Bin fields that belong to it, as `from` has them.
fn take_state(note: &mut Note, from: &Note) {
    note.state = from.state;
    note.extra.retain(|k, _| !BIN_FIELDS.contains(&k.as_str()));
    for key in BIN_FIELDS {
        if let Some(v) = from.extra.get(key) {
            note.extra.insert(key.into(), v.clone());
        }
    }
}

type Body = (String, Vec<Item>);

/// What a note says.
pub(super) fn words(n: &Note) -> (&str, &str, &[Item]) {
    (&n.title, &n.text, &n.items)
}

fn out_of_bin(note: &mut Note) {
    if note.state == State::Binned {
        note.state = State::Active;
    }
    note.extra.retain(|k, _| !BIN_FIELDS.contains(&k.as_str()));
}

fn copy_of(title: &str) -> String {
    match title {
        "" => "Copy".into(),
        t if t.ends_with(" (copy)") => t.into(),
        t => format!("{t} (copy)"),
    }
}

/// A note's text or rows; `None`: both wrote there and it can't be one note.
fn merge_body(known: &[&Note], mine: &Note, theirs: &Note) -> Option<Body> {
    let of = |n: &Note| (n.text.clone(), n.items.clone());
    let was: Vec<Body> = known.iter().map(|n| of(n)).collect();
    let was: Vec<&Body> = was.iter().collect();
    let (my, their) = (of(mine), of(theirs));
    if let Some(is_mine) = side(&was, &my, &their) {
        return Some(if is_mine { my } else { their });
    }
    // A text that both turned into rows counts as those rows.
    let rows: Vec<Vec<Item>> = known.iter().map(|n| if n.is_list() { n.items.clone() } else { to_items(&n.text) }).collect();
    if mine.is_list() && theirs.is_list() && rows.iter().any(|r| !r.is_empty()) {
        let base = nearest(&rows.iter().collect::<Vec<_>>(), &theirs.items, |a, b| a.1 == b.1);
        let (items, _) = merge_checklist(&base, &mine.items, &theirs.items);
        return (items.len() <= MAX_ITEMS).then_some((String::new(), items));
    }
    // My words were saved (only that answer was lost) and they wrote on: theirs has all of them.
    let written_on = was.contains(&&my) && !my.0.is_empty() && their.0.contains(&my.0);
    written_on.then_some(their)
}

/// Whether I wrote in the note: its title, text or rows are neither theirs nor as the server had them.
fn typed(known: &[&Note], mine: &Note, theirs: Option<&Note>) -> bool {
    let mine = words(mine);
    theirs.is_none_or(|t| words(t) != mine) && known.first().is_none_or(|k| words(k) != mine)
}

/// Puts a note only this side has behind the note it stands behind here.
fn place(out: &mut Vec<Note>, mine: &[Note], i: usize, note: Note) {
    let after = mine[..i].iter().rev().find_map(|n| out.iter().position(|o| o.id == n.id));
    out.insert(after.map_or(0, |at| at + 1), note);
}

/// The notebook with `mine` (as it is on this page, words in the open note and in the box laid over it) and `theirs` (as
/// the server has it) in one. `known`: what the server may have had without anybody else's doing, the oldest first,
/// with the Bin ops it answered done to each. `ops`: the Bin ops the server hasn't answered; what they do stays as shown
/// here. `Err`: it can't be one notebook.
pub(super) fn merge(
    known: &[Notebook],
    mine: &Notebook,
    theirs: &Notebook,
    ops: &[ItemOp],
    mut new_id: impl FnMut() -> String,
) -> Result<Merged, ()> {
    if theirs.format > FORMAT {
        return Err(());
    }
    let waits = |id: &str| ops.iter().rfind(|o| o.note == id).map(|o| o.what);
    let mut m = Merged { book: theirs.clone(), copies: vec![], to_bin: vec![], unseen: vec![] };
    m.book.notes.retain_mut(|n| {
        if waits(&n.id) != Some("forget") {
            return true;
        }
        if known.iter().filter_map(|k| k.get(&n.id)).any(|k| words(k) == words(n)) {
            return false;
        }
        if n.state != State::Binned {
            let from = if n.state == State::Archived { "archived" } else { "active" };
            n.extra.insert("from_state".into(), from.into());
            n.state = State::Binned;
        }
        m.unseen.push(n.id.clone());
        true
    });
    let blank = Note::default();
    // Each note is looked up in each notebook: walking the lists takes most of a second for 5,000 notes.
    let by_id: Vec<HashMap<&str, &Note>> = known.iter().map(|k| k.notes.iter().rev().map(|n| (n.id.as_str(), n)).collect()).collect();
    let sure = |id: &str| by_id.first().map(|k| k.contains_key(id));
    for (i, my) in mine.notes.iter().enumerate() {
        let mut was: Vec<&Note> = by_id.iter().filter_map(|k| k.get(my.id.as_str()).copied()).collect();
        // Made here: all of it was written since, also what a save of this page has already tried to send.
        if !was.is_empty() && sure(&my.id) == Some(false) {
            was.insert(0, &blank);
        }
        let same_place = m.book.notes.get(i).is_some_and(|n| n.id == my.id).then_some(i);
        let Some(at) = same_place.or_else(|| m.book.notes.iter().position(|n| n.id == my.id)) else {
            // Gone on the server, or it never was there.
            let gone = sure(&my.id) == Some(true);
            let wrote = typed(&was, my, None);
            let waits = waits(&my.id);
            // Deleted for good from the Bin, where this page knew it was.
            let from_bin = my.state == State::Binned && waits.is_none();
            if gone && (from_bin || (!wrote && waits != Some("restore"))) {
                continue;
            }
            if gone && wrote {
                m.copies.push(Copied { note: my.id.clone(), copy: my.id.clone(), gone: true });
            }
            let mut note = my.clone();
            if waits != Some("bin") {
                out_of_bin(&mut note);
            }
            place(&mut m.book.notes, &mine.notes, i, note);
            continue;
        };
        let their = m.book.notes[at].clone();
        let wrote = typed(&was, my, Some(&their));
        let mut note = their.clone();
        // A note in the Bin stays as the server has it, unless its restore is on its way, also with another delete after it.
        let fixed = their.state == State::Binned && !ops.iter().any(|o| o.note == my.id && o.what == "restore");
        let title = side(&was.iter().map(|n| &n.title).collect::<Vec<_>>(), &my.title, &their.title);
        let body = merge_body(&was, my, &their);
        let all_there = title == Some(false) && body == Some((their.text.clone(), their.items.clone()));
        let copied = if fixed { wrote && !all_there } else { title.is_none() || body.is_none() };
        if !fixed {
            note.colour = pick(&was.iter().map(|n| &n.colour).collect::<Vec<_>>(), &my.colour, &their.colour);
            note.labels = merge_labels(&was.iter().map(|n| &n.labels).collect::<Vec<_>>(), &my.labels, &their.labels);
            note.extra = merge_extra(&was.iter().map(|n| &n.extra).collect::<Vec<_>>(), &my.extra, &their.extra);
            if let (false, Some(is_mine), Some((text, items))) = (copied, title, body) {
                if is_mine {
                    note.title.clone_from(&my.title);
                }
                (note.text, note.items) = (text, items);
            }
            let states: Vec<&State> = was.iter().map(|n| &n.state).collect();
            let is_mine = waits(&my.id).is_some() || side(&states, &my.state, &their.state) == Some(true);
            take_state(&mut note, if is_mine { my } else { &their });
            // The Archive has no pinned group.
            let pinned = pick(&was.iter().map(|n| &n.pinned).collect::<Vec<_>>(), &my.pinned, &their.pinned);
            note.pinned = pinned && note.state != State::Archived;
            if note != their {
                note.modified = my.modified.clone().max(their.modified.clone());
            }
        }
        m.book.notes[at] = note;
        if copied {
            let mut copy = my.clone();
            // Made in the same moment, two could be the same by chance.
            while m.book.get(&copy.id).is_some() || mine.get(&copy.id).is_some() {
                copy.id = new_id();
            }
            let to_bin = waits(&my.id) == Some("bin");
            // The one it is a copy of is still beside it, unless that was deleted on another page.
            if !fixed || to_bin {
                copy.title = copy_of(&my.title);
            }
            if to_bin {
                m.to_bin.push(copy.id.clone());
            } else {
                out_of_bin(&mut copy);
            }
            m.copies.push(Copied { note: my.id.clone(), copy: copy.id.clone(), gone: fixed });
            m.book.notes.insert(at + 1, copy);
        }
    }
    let lists: Vec<&Vec<String>> = known.iter().map(|k| &k.labels).collect();
    m.book.labels = merge_labels(&lists, &mine.labels, &theirs.labels);
    // Taken out of the list by one, put on a note by the other: it stays.
    for note in m.book.notes.iter().filter(|n| n.state != State::Binned) {
        for label in note.labels.iter().filter(|l| mine.labels.contains(l) || theirs.labels.contains(l)) {
            if !m.book.labels.contains(label) {
                m.book.labels.push(label.clone());
            }
        }
    }
    m.book.extra = merge_extra(&known.iter().map(|k| &k.extra).collect::<Vec<_>>(), &mine.extra, &theirs.extra);
    if m.book.notes.len() > MAX_NOTES { Err(()) } else { Ok(m) }
}
