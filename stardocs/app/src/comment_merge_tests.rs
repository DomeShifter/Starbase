//! Card 495: somebody else's comments into the open document and its undo steps.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use serde_json::json;
use wordcraft_engine::Session;
use wordcraft_engine::doc::{Block, Document, InlineObject, Path, Pos, StoryRef};
use wordcraft_engine::io::{open_bytes, save_bytes};

use super::{Gone, Taken, letters, mark, plain_words, take_in};
use crate::comments_only::tests::{BODY, comment_on, saved, session, word_file};

/// A file of these paragraphs, as our program writes it.
fn file(text: &str) -> Vec<u8> {
    saved(&mut Session::new(Document::from_text(text)))
}

/// Bob opens `file`, does `f` and saves.
fn bob(file: &[u8], f: impl FnOnce(&mut Session)) -> Vec<u8> {
    let mut s = session(file, "Bob");
    f(&mut s);
    saved(&mut s)
}

fn ada(file: &[u8]) -> Session {
    let mut s = session(file, "Ada");
    s.random_comment_ids = true;
    s
}

fn run(s: &mut Session, id: &str, v: serde_json::Value) -> serde_json::Value {
    s.run(id, &v).unwrap()
}

/// Selects `words` in the body, also over the comment marks between them.
fn pick(s: &mut Session, words: &str) {
    run(s, "caret.docStart", json!({})); // as a click does: what comes is a step of its own
    pick_only(s, words);
}

fn pick_only(s: &mut Session, words: &str) {
    pick_part(s, words, 0..words.chars().count());
}

/// Selects these letters of `words`.
fn pick_part(s: &mut Session, words: &str, part: std::ops::Range<usize>) {
    let found = s.doc.para_paths(StoryRef::Body).into_iter().find_map(|path| {
        let letters: Vec<(usize, char)> = letters(s.doc.para(StoryRef::Body, &path)?).collect();
        let text: String = letters.iter().map(|l| l.1).collect();
        let first = text[..text.find(words)?].chars().count();
        let (from, (last, c)) = (letters[first + part.start].0, letters[first + part.end - 1]);
        let pos = |off| Pos { story: StoryRef::Body, path: path.clone(), off };
        Some(wordcraft_engine::Selection { anchor: pos(from), focus: pos(last + c.len_utf8()) })
    });
    s.sel = found.unwrap_or_else(|| panic!("{words} isn't there"));
    s.pending = None;
}

/// Puts `new` in place of the words `old`.
fn replace(s: &mut Session, old: &str, new: &str) {
    pick(s, old);
    if new.is_empty() {
        run(s, "text.delete", json!({}));
    } else {
        run(s, "text.insert", json!({ "text": new }));
    }
}

/// The last of the places where `old` stands: the copy.
fn in_copy(s: &mut Session, old: &str, new: &str) {
    run(s, "caret.docStart", json!({}));
    let path = s.doc.para_paths(StoryRef::Body).into_iter().rfind(|p| s.doc.para(StoryRef::Body, p).unwrap().text.contains(old)).unwrap();
    let off = s.doc.para(StoryRef::Body, &path).unwrap().text.rfind(old).unwrap();
    let pos = |off| Pos { story: StoryRef::Body, path: path.clone(), off };
    s.sel = wordcraft_engine::Selection { anchor: pos(off), focus: pos(off + old.len()) };
    if new.is_empty() {
        run(s, "text.delete", json!({}))
    } else {
        run(s, "text.insert", json!({ "text": new }))
    };
}

/// A document's text without its objects, and what each comment says and is on: "says|on".
fn seen(doc: &Document) -> (String, Vec<String>) {
    let mut text = String::new();
    let mut on: std::collections::BTreeMap<u32, (String, bool)> = Default::default();
    let mut open: Vec<u32> = Vec::new();
    for story in doc.shown_stories() {
        for path in doc.para_paths(story) {
            let p = doc.para(story, &path).unwrap();
            let mut objects = p.objects.iter();
            for c in p.text.chars() {
                match if c == '\u{FFFC}' { objects.next() } else { None } {
                    Some(o) => match mark(o) {
                        Some((id, true)) => {
                            open.push(id);
                            on.entry(id).or_default();
                        }
                        Some((id, false)) => {
                            open.retain(|x| *x != id);
                            on.get_mut(&id).expect("an end without a start").1 = true;
                        }
                        None => open.iter().for_each(|id| on.get_mut(id).unwrap().0.push('#')),
                    },
                    None => {
                        text.push(c);
                        open.iter().for_each(|id| on.get_mut(id).unwrap().0.push(c));
                    }
                }
            }
            text.push('\n');
        }
    }
    assert!(open.is_empty() && on.keys().all(|id| doc.comments.contains_key(id)), "marks without a comment: {on:?}");
    let mut said: Vec<String> = doc
        .comments
        .iter()
        .map(|(id, c)| {
            let words = doc.plain_text(StoryRef::Part(c.part));
            let on = on.get(id).map_or(if c.parent.is_some() { "reply" } else { "no place" }, |(t, _)| t.as_str());
            format!("{words}|{on}{}", if c.resolved { "|resolved" } else { "" })
        })
        .collect();
    said.sort();
    (text, said)
}

fn comments(doc: &Document) -> Vec<String> {
    seen(doc).1
}

/// Every state of the document, from the first undo step to the last redo step, by undoing and
/// redoing; the session is as it was afterwards.
fn states(s: &mut Session) -> Vec<Document> {
    let (depth, sel) = (s.undo_depth(), s.sel.clone());
    while s.undo() {}
    let mut out = vec![s.doc.clone()];
    while s.redo() {
        out.push(s.doc.clone());
    }
    while s.undo_depth() > depth {
        s.undo();
    }
    s.sel = sel;
    out
}

/// A document without any comment.
fn bare(doc: &Document) -> Document {
    let mut d = doc.clone();
    for story in std::iter::once(StoryRef::Body).chain(doc.parts.keys().map(|k| StoryRef::Part(*k))) {
        for path in doc.para_paths(story) {
            let p = d.para_mut(story, &path).unwrap();
            let look = p.mark.clone();
            for (off, _) in p.clone().objects_with_offsets().filter(|(_, o)| mark(o).is_some()).collect::<Vec<_>>().into_iter().rev() {
                p.delete(off, off + 3).unwrap();
            }
            p.mark = look;
            p.normalize();
        }
    }
    for c in doc.comments.values() {
        d.parts.remove(&c.part);
    }
    d.comments.clear();
    d
}

/// The caret and selection as the letters before them (comment marks don't count).
fn carets(s: &Session) -> Vec<(StoryRef, Path, usize)> {
    [&s.sel.anchor, &s.sel.focus]
        .map(|p| {
            let marks = s.doc.para_at(p).unwrap().objects_with_offsets().filter(|(off, o)| *off < p.off && mark(o).is_some()).count();
            (p.story, p.path.clone(), p.off - 3 * marks)
        })
        .to_vec()
}

/// As [`take_with`], without what went with its text: that is checked there.
fn take(s: &mut Session, start: &[u8], newer: &[u8]) -> Result<Taken, String> {
    take_with(s, start, newer, &[]).map(|t| Taken { gone: Vec::new(), ..t })
}

/// Takes `newer` in and checks what must hold every time.
fn take_with(s: &mut Session, start: &[u8], newer: &[u8], replying: &[u32]) -> Result<Taken, String> {
    let (before, caret) = (states(s), carets(s));
    let (doc, depth, rev, clean) = (s.doc.clone(), s.undo_depth(), s.rev(), s.dirty);
    let in_text = s.sel.focus.story == StoryRef::Body;
    let taken = take_in(s, start, newer, replying);
    if taken.is_err() {
        assert!(s.doc == doc && s.rev() == rev && s.dirty == clean, "refused, and changed all the same");
        assert!(states(s) == before, "refused, and a step changed");
        return taken;
    }
    assert_eq!(s.undo_depth(), depth, "an undo step of its own");
    let after = states(s);
    assert_eq!(after.len(), before.len());
    for (i, (a, b)) in before.iter().zip(&after).enumerate() {
        assert!(bare(a) == bare(b), "step {i}: more than comments");
        seen(b);
    }
    if in_text {
        assert_eq!(carets(s), caret, "the caret");
    }
    let (old, new) = (open_bytes("t.docx", start).unwrap(), open_bytes("t.docx", newer).unwrap());
    let unseen = new.comments.keys().filter(|id| !old.comments.contains_key(id) && !s.doc.comments.contains_key(id)).count();
    assert!(taken.as_ref().unwrap().gone.len() >= unseen, "a comment that nobody saw went unsaid");
    taken
}

/// Said when a new comment isn't there because its text was deleted here, and whether Undo has it.
#[test]
fn comment_merge_says_what_went_with_its_text() {
    let start = file(TEXT);
    let newer = bob(&start, |s| _ = comment_on(s, "memory", "New"));
    let gone = |comes_back| Ok(Taken { no_place: Vec::new(), gone: vec![Gone { author: "Bob".into(), comes_back }] });
    let mut s = ada(&start);
    replace(&mut s, "memory ", "");
    assert_eq!(take_with(&mut s, &start, &newer, &[]), gone(true));
    s.undo();
    assert_eq!(comments(&s.doc), ["New|memory"]);
    // It is there: nothing is said, also when Redo would take it away.
    let mut s = ada(&start);
    replace(&mut s, "memory ", "");
    s.undo();
    assert_eq!(take_with(&mut s, &start, &newer, &[]), Ok(Taken::default()));
}

/// Deleted there while an answer to it is being typed here: it stays. The other answers go, as when it was
/// answered here.
#[test]
fn comment_merge_a_comment_being_answered_stays() {
    let (start, why, answer) = with_thread();
    let newer = bob(&start, |s| _ = run(s, "review.deleteComment", json!({ "id": why })));
    for (replying, left) in [(vec![], 0), (vec![why], 1), (vec![answer], 2)] {
        let mut s = ada(&start);
        assert_eq!(take_with(&mut s, &start, &newer, &replying), Ok(Taken::default()));
        assert_eq!(s.doc.comments.len(), left, "{replying:?}");
    }
}

const TEXT: &str =
    "The first line stands here alone.\nSleep and memory in students is the title.\nPeople forget less when they sleep.\n\nThe last line of all.";

/// Ada wrote (`mine`) while Bob did `theirs`; what her document says about comments then.
fn both(before: &[u8], mine: impl FnOnce(&mut Session), theirs: impl FnOnce(&mut Session)) -> (Session, Result<Taken, String>) {
    let mut s = ada(before);
    mine(&mut s);
    let newer = bob(before, theirs);
    let taken = take(&mut s, before, &newer);
    (s, taken)
}

/// A file with Ada's comment "Why" on "memory" and Bob's answer "Because".
fn with_thread() -> (Vec<u8>, u32, u32) {
    let first = file(TEXT);
    let mut s = ada(&first);
    let why = u32::try_from(comment_on(&mut s, "memory", "Why")).unwrap();
    let second = saved(&mut s);
    let mut answer = 0;
    let third = bob(&second, |s| answer = run(s, "review.reply", json!({"id": why, "text": "Because"}))["id"].as_u64().unwrap());
    (third, why, u32::try_from(answer).unwrap())
}

#[test]
fn comment_merge_a_new_comment_wherever_the_text_changed() {
    let rows: [(&str, &str, &str, &str); 9] = [
        ("before it, same line", "Sleep", "Good sleep", "New|memory"),
        ("inside it", "memo", "memorise", "New|memorisery"),
        ("after it", "title", "name", "New|memory"),
        ("another line", "forget", "remember", "New|memory"),
        ("a line more", "alone.", "alone.\nTwo", "New|memory"),
        ("beside it, no space", " memory", "", ""),
        ("all of it", "memory", "", ""),
        ("its whole line", "Sleep and memory in students is the title.", "", ""),
        ("nothing", "", "", "New|memory"),
    ];
    for (what, old, new, wanted) in rows {
        let (s, taken) = both(
            &file(TEXT),
            |s| {
                if !old.is_empty() {
                    replace(s, old, new);
                }
            },
            |s| {
                comment_on(s, "memory", "New");
                comment_on(s, "last line", "");
            },
        );
        assert_eq!(taken, Ok(Taken::default()), "{what}");
        let wanted: Vec<&str> = [wanted, "|last line"].into_iter().filter(|w| !w.is_empty()).collect();
        assert_eq!(comments(&s.doc), wanted, "{what}; an empty comment comes too");
    }
}

#[test]
fn comment_merge_undo_and_redo_keep_the_comment() {
    let start = file(TEXT);
    let mut s = ada(&start);
    replace(&mut s, "alone", "all alone");
    replace(&mut s, "memory", "");
    replace(&mut s, "People", "Many people");
    s.undo();
    let newer = bob(&start, |s| {
        comment_on(s, "memory", "On what goes");
        comment_on(s, "forget", "Stays");
    });
    take(&mut s, &start, &newer).unwrap();
    let all: Vec<Vec<String>> = states(&mut s).iter().map(comments).collect();
    let (two, one) = (vec!["On what goes|memory", "Stays|forget"], vec!["Stays|forget"]);
    assert_eq!(all, [two.clone(), two, one.clone(), one], "with its text, and back with it");
    // To the end each way, and saved: the words are exact and the comments are in the file.
    while s.undo() {}
    let back = open_bytes("t.docx", &saved(&mut s)).unwrap();
    assert_eq!(seen(&back), (format!("{TEXT}\n"), vec!["On what goes|memory".into(), "Stays|forget".into()]));
    while s.redo() {}
    let again = open_bytes("t.docx", &saved(&mut s)).unwrap();
    assert_eq!(comments(&again), ["Stays|forget"]);
    assert!(seen(&again).0.contains("Many people forget"));
}

/// Selects `words` as a click and drag in the middle of typing: what comes stays in the same step.
fn go_on(s: &mut Session, words: &str, new: &str) {
    pick_only(s, words);
    run(s, "text.insert", json!({ "text": new }));
}

/// Its words were edited in one step, before, inside and after them: that isn't deleted. It stays,
/// and is reported; Undo has it at its words.
#[test]
fn comment_merge_edited_text_is_not_deleted() {
    const PLAN: &str = "The first line stands here alone.\nAll participants met: two participants in the group slept, other participants read.\nThe last line of all.";
    type Mine = fn(&mut Session);
    let all: Mine = |s| assert_eq!(run(s, "edit.replaceAll", json!({"text": "participants", "with": "people"}))["replaced"], 3);
    let case: Mine = |s| {
        pick(s, "participants in the group");
        run(s, "format.changeCase", json!({"mode": "upper"}));
    };
    let pasted: Mine = |s| {
        let line = "All participants met: two participants in the group slept, other participants read.";
        pick(s, line);
        run(s, "edit.paste", json!({"text": "Everybody met. A few of those participating in this group were asleep, some had a book."}));
    };
    for (what, mine, now) in [
        ("Replace All", all, "two people in the group"),
        ("Change Case", case, "PARTICIPANTS IN THE GROUP"),
        ("pasted over", pasted, "in this group"),
    ] {
        let (mut s, t) = both(&file(PLAN), mine, |s| _ = comment_on(s, "participants in the group", "New"));
        assert!(seen(&s.doc).0.contains(now), "{what}: {}", seen(&s.doc).0);
        assert_eq!(s.undo_depth(), 1, "{what}: one step");
        let lost = t.unwrap().no_place;
        assert_eq!((lost.len(), comments(&s.doc)), (1, vec!["New|no place".to_string()]), "{what}");
        let back = open_bytes("t.docx", &saved(&mut s)).unwrap();
        assert_eq!(comments(&back), ["New|no place"], "{what}: the file keeps it");
        s.undo();
        assert_eq!(comments(&s.doc), ["New|participants in the group"], "{what}: Undo");
    }
}

/// Saved in the middle of typing, and typed on: no step has the text of the file any more.
#[test]
fn comment_merge_saved_in_the_middle_of_typing() {
    let mut s = ada(&file(TEXT));
    pick(&mut s, "alone");
    run(&mut s, "text.insert", json!({"text": "there"}));
    let start = saved(&mut s);
    let depth = s.undo_depth();
    go_on(&mut s, "Sleep", "Much sleep");
    go_on(&mut s, "memo", "good memo");
    go_on(&mut s, "in stud", "of stud");
    go_on(&mut s, "title", "name");
    assert_eq!(s.undo_depth(), depth, "one step with what was typed before");
    let newer = bob(&start, |s| _ = comment_on(s, "memory in", "New"));
    let taken = take(&mut s, &start, &newer).unwrap();
    assert_eq!((taken.no_place.len(), comments(&s.doc)), (1, vec!["New|no place".to_string()]));
}

/// Moved in one step and edited in another: from the file straight to now it looks deleted.
#[test]
fn comment_merge_moved_and_then_edited() {
    let before = file(
        "The first line stands here alone.\nAll of us met, two participants in the group slept, others read.\nA line between.\nThe last line of all.",
    );
    let mine = |s: &mut Session| {
        pick(s, "two participants in the group slept, ");
        run(s, "edit.cut", json!({}));
        run(s, "caret.docEnd", json!({}));
        run(s, "edit.paste", json!({}));
        pick(s, "first");
        run(s, "edit.copy", json!({}));
        replace(s, "participants", "participant");
    };
    let (mut s, t) = both(&before, mine, |s| _ = comment_on(s, "participants in the group", "New"));
    assert!(seen(&s.doc).0.contains("two participant in the group slept"), "{}", seen(&s.doc).0);
    assert_eq!((t.unwrap().no_place.len(), comments(&s.doc)), (1, vec!["New|no place".to_string()]));
    while s.undo() {}
    assert_eq!(comments(&s.doc), ["New|participants in the group"]);
}

/// Edited first, then moved: what is pasted reads otherwise than in the file. Found by the random test.
#[test]
fn comment_merge_edited_and_then_moved() {
    for pasted in [true, false] {
        let mine = |s: &mut Session| {
            pick(s, "memory");
            s.sel.anchor.off += 3;
            s.sel.focus = s.sel.anchor.clone();
            run(s, "text.insert", json!({"text": "X"}));
            pick(s, "memXory ");
            run(s, "edit.cut", json!({}));
            if pasted {
                run(s, "caret.docEnd", json!({}));
                run(s, "edit.paste", json!({}));
                pick(s, "first");
                run(s, "edit.copy", json!({}));
            }
        };
        let (s, t) = both(&file(TEXT), mine, |s| _ = comment_on(s, "memory", "New"));
        assert_eq!(seen(&s.doc).0.contains("memXory"), pasted);
        assert_eq!((t.unwrap().no_place.len(), comments(&s.doc)), (1, vec!["New|no place".to_string()]), "pasted: {pasted}");
    }
}

/// An empty line that was moved: it has no words to count, and it isn't deleted.
#[test]
fn comment_merge_on_an_empty_line_that_was_moved() {
    let mine = |s: &mut Session| {
        s.sel = wordcraft_engine::Selection { anchor: Pos::body(3, 0), focus: Pos::body(4, 0) };
        run(s, "edit.cut", json!({}));
        s.sel = wordcraft_engine::Selection::caret(Pos::body(1, 0));
        run(s, "edit.paste", json!({}));
        s.clipboard_text.clear();
    };
    let theirs = |s: &mut Session| {
        s.sel = wordcraft_engine::Selection::caret(Pos::body(3, 0));
        run(s, "review.newComment", json!({"text": "Empty"}));
    };
    let (s, t) = both(&file(TEXT), mine, theirs);
    assert!(seen(&s.doc).0.starts_with("The first line stands here alone.\n\nSleep"), "{:?}", seen(&s.doc).0);
    assert_eq!((t.unwrap().no_place.len(), s.doc.comments.len()), (1, 1));
}

/// One rule: a comment goes only when its words were taken away and nothing else was done to them
/// since they were last whole. Who types over them, moves them or types where they were keeps it.
/// The same for an answer to it, and in the cells of a table.
#[test]
fn comment_merge_goes_only_with_deleted_words() {
    const LINES: [&str; 6] = [
        "The first line stands here alone.",
        "Others read, two participants in the group, and slept.",
        "A line in the middle.",
        "Results and discussion",
        "A line between.",
        "The last line of all.",
    ];
    type Mine = fn(&mut Session);
    fn moved(s: &mut Session, words: &str, how: &str) {
        pick(s, words);
        run(s, how, json!({}));
        run(s, "caret.docEnd", json!({}));
        run(s, "edit.paste", json!({}));
        pick(s, "first");
        run(s, "edit.copy", json!({}));
    }
    /// As a step of its own, in the text or in the table: its row goes, or comes.
    fn change(s: &mut Session, f: impl Fn(&mut Document)) {
        s.checkpoint("Lines");
        f(&mut s.doc);
        s.touch();
    }
    fn without_line(s: &mut Session, n: usize) {
        change(s, |d| if let Block::Table(t) = std::sync::Arc::make_mut(&mut d.body[0]) { drop(t.rows.remove(n)) } else { drop(d.body.remove(n)) });
    }
    fn new_line(s: &mut Session, n: usize) {
        change(s, |d| {
            let mut other = Document::from_text("Outcome").body[0].clone();
            if let Block::Table(t) = std::sync::Arc::make_mut(&mut d.body[0]) {
                let mut row = t.rows[0].clone();
                std::mem::swap(&mut row.cells[0].blocks[0], &mut other);
                t.rows.insert(n, row);
            } else {
                d.body.insert(n, other);
            }
        });
    }
    fn quiet(s: &mut Session) {
        replace(s, "alone", "all alone");
        replace(s, "middle", "centre");
        replace(s, "between", "after it");
    }
    let (heading, phrase) = ("Results and discussion", "participants in the group");
    /// Copies `words` to the end of the last line, and something else after that.
    fn copied(s: &mut Session, words: &str) {
        moved(s, words, "edit.copy");
    }
    let rows: [(&str, &str, bool, Mine); 33] = [
        ("deleted", heading, true, |s| replace(s, "Results and discussion", "")),
        ("deleted in two steps", heading, true, |s| {
            replace(s, "Results", "");
            replace(s, " and discussion", "");
        }),
        ("in a line, in two steps", phrase, true, |s| {
            replace(s, " in the group", "");
            replace(s, "participants", "");
        }),
        ("with quiet steps between and after", phrase, true, |s| {
            replace(s, " in the group", "");
            quiet(s);
            replace(s, "participants", "");
            replace(s, "last", "final");
        }),
        ("typed over, the rest deleted", heading, false, |s| {
            replace(s, "Results", "Outcome");
            replace(s, " and discussion", "");
        }),
        ("the end typed over, the rest deleted", heading, false, |s| {
            replace(s, "and discussion", "Outcome");
            replace(s, "Results ", "");
        }),
        ("before a comma", phrase, false, |s| {
            replace(s, "participants", "everybody");
            replace(s, " in the group", "");
        }),
        ("edited early, quiet steps, all deleted", heading, false, |s| {
            replace(s, "Results", "Outcome");
            quiet(s);
            replace(s, "Outcome and discussion", "");
        }),
        ("one letter edited, then deleted", heading, false, |s| {
            replace(s, "discussion", "Discussion");
            replace(s, "Results and Discussion", "");
        }),
        ("half moved, the rest deleted", phrase, false, |s| {
            moved(s, "participants ", "edit.cut");
            replace(s, "in the group", "");
        }),
        ("half deleted, the other half moved", phrase, false, |s| {
            replace(s, " in the group", "");
            moved(s, "participants", "edit.cut");
        }),
        ("copied elsewhere, then deleted here", heading, false, |s| {
            moved(s, "Results and discussion", "edit.copy");
            replace(s, "Results and discussion", "");
        }),
        ("a half copied, then all deleted", phrase, false, |s| {
            copied(s, "in the group");
            replace(s, "participants in the group", "");
        }),
        ("a part of a word copied, then all deleted", phrase, false, |s| {
            pick_part(s, "participants", 0..7);
            run(s, "edit.copy", json!({}));
            run(s, "caret.docEnd", json!({}));
            run(s, "edit.paste", json!({}));
            copied(s, "A line in");
            replace(s, "participants in the group", "");
        }),
        ("a half copied, deleted in two steps", phrase, false, |s| {
            replace(s, " in the group", "");
            copied(s, "participants");
            replace(s, "participants", "");
        }),
        ("the copy edited, then deleted here", heading, false, |s| {
            copied(s, "Results and discussion");
            in_copy(s, "Results and discussion", "What we found");
            replace(s, "Results and discussion", "");
        }),
        ("the copy edited bit by bit, quiet steps, then deleted here", heading, false, |s| {
            copied(s, "Results and discussion");
            in_copy(s, "Results", "What we found");
            quiet(s);
            in_copy(s, "discussion", "what it means");
            replace(s, "Results and discussion", "");
        }),
        ("a half copied and edited, then deleted here", phrase, false, |s| {
            copied(s, "in the group");
            in_copy(s, "in the group", "among them");
            replace(s, "participants in the group", "");
        }),
        ("all but three letters deleted, and those moved", phrase, false, |s| {
            replace(s, "ticipants in the group", "");
            moved(s, "par", "edit.cut");
        }),
        ("one short word of it copied, then all deleted", phrase, false, |s| {
            copied(s, "group");
            replace(s, "participants in the group", "");
        }),
        ("two small words of it copied, then all deleted", phrase, false, |s| {
            copied(s, "in the");
            replace(s, "participants in the group", "");
        }),
        ("a very short one copied, the copy edited, then deleted", "two", false, |s| {
            copied(s, "two");
            in_copy(s, "two", "six");
            replace(s, "two", "");
        }),
        ("a word of it typed elsewhere in two steps, then all deleted", phrase, false, |s| {
            for typed in [" gro", "up"] {
                run(s, "caret.docStart", json!({}));
                run(s, "caret.docEnd", json!({}));
                run(s, "text.insert", json!({ "text": typed }));
            }
            replace(s, "participants in the group", "");
        }),
        ("a word typed right before it, then deleted", phrase, true, |s| {
            replace(s, ", two", ", two or so");
            replace(s, "or so ", "or so tired ");
            replace(s, "participants in the group", "");
        }),
        ("a word typed right after it, then deleted", phrase, true, |s| {
            replace(s, ", and slept", " there, and slept");
            replace(s, "participants in the group", "");
        }),
        ("a letter put in and taken out again, then deleted", heading, true, |s| {
            replace(s, "discussion", "discusssion");
            quiet(s); // else the text would be the file's again
            replace(s, "discusssion", "discussion");
            replace(s, "Results and discussion", "");
        }),
        ("half deleted, typed there, the rest deleted", heading, false, |s| {
            replace(s, "Results", "");
            replace(s, " and", "Outcome and");
            replace(s, " discussion", "");
            replace(s, "Outcome and", "Outcome");
        }),
        ("a word typed inside, then all deleted", heading, false, |s| {
            replace(s, "and discussion", "and long discussion");
            replace(s, "Results and long discussion", "");
        }),
        ("half deleted, a line put after it, the rest deleted", heading, false, |s| {
            replace(s, "Results and ", "");
            new_line(s, 4);
            replace(s, "discussion", "");
        }),
        ("half deleted, typed over right beside it, the rest deleted", phrase, false, |s| {
            replace(s, "participants ", "");
            replace(s, ", and slept", "; so slept");
            replace(s, "in the group", "");
        }),
        ("its whole line deleted, another line put there", heading, false, |s| {
            without_line(s, 3);
            new_line(s, 3);
        }),
        ("the last line deleted, another one put there", "The last line of all.", false, |s| {
            without_line(s, 5);
            new_line(s, 5);
        }),
        ("deleted, then other words typed there", heading, false, |s| {
            replace(s, "Results and discussion", "");
            run(s, "caret.docStart", json!({}));
            let path = s.doc.para_paths(StoryRef::Body).into_iter().find(|p| s.doc.para(StoryRef::Body, p).unwrap().text.is_empty()).unwrap();
            s.sel = wordcraft_engine::Selection::caret(Pos { story: StoryRef::Body, path, off: 0 });
            run(s, "text.insert", json!({"text": "Outcome"}));
        }),
    ];
    let cell = |l: &str| format!("<w:tr><w:tc><w:p><w:r><w:t>{l}</w:t></w:r></w:p></w:tc></w:tr>");
    let table = format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"4000\"/></w:tblGrid>{}</w:tbl><w:p/>", LINES.map(cell).concat());
    let table = saved(&mut session(&word_file(&table), "Ada"));
    let mut wrong = Vec::new();
    for (place, before) in [("in lines", file(&LINES.join("\n"))), ("in cells", table)] {
        for (what, on, goes, mine) in rows {
            let theirs = |s: &mut Session| {
                let id = comment_on(s, on, "New");
                run(s, "review.reply", json!({"id": id, "text": "Answer"}));
            };
            let (mut s, t) = both(&before, mine, theirs);
            let said = comments(&s.doc);
            let unsaid = said.iter().any(|c| c == "New|no place") && t.as_ref().unwrap().no_place.is_empty();
            if unsaid || said.len() != if goes { 0 } else { 2 } {
                wrong.push(format!("{place}, {what}: {said:?}, {t:?}"));
            }
            while s.undo() {}
            assert_eq!(comments(&s.doc), ["Answer|reply".to_string(), format!("New|{on}")], "{place}, {what}: Undo");
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// As many of its words stand here as in the file, though its own were deleted: they were copied first,
/// in ways that don't read as "put elsewhere". A line doubled right above itself, and signs.
#[test]
fn comment_merge_as_many_as_in_the_file() {
    fn select(s: &mut Session, from: (usize, usize), to: (usize, usize)) {
        run(s, "caret.docStart", json!({}));
        let pos = |(line, at): (usize, usize)| Pos::body(line, at);
        s.sel = wordcraft_engine::Selection { anchor: pos(from), focus: pos(to) };
    }
    let line = "Participants in the group slept.";
    for whole in [true, false] {
        let mine = |s: &mut Session| {
            select(s, (1, 0), (2, 0));
            run(s, "edit.copy", json!({}));
            select(s, (1, 0), (1, 0));
            run(s, "edit.paste", json!({}));
            pick(s, "first");
            run(s, "edit.copy", json!({}));
            select(s, (2, 0), if whole { (3, 0) } else { (2, line.len()) });
            run(s, "text.delete", json!({}));
        };
        let (mut s, t) = both(&file(&format!("The first line.\n{line}\nA line between.\nThe last line.")), mine, |s| _ = comment_on(s, line, "New"));
        assert_eq!((t, comments(&s.doc)), (Ok(Taken::default()), vec![format!("New|{line}")]), "the line above, whole line {whole}");
        while s.undo() {}
        assert_eq!(comments(&s.doc), [format!("New|{line}")], "Undo");
    }
    for signs in ["------------", "\u{1F642}\u{1F643}\u{1F600}\u{1F601}\u{1F602}\u{1F603}\u{1F604}\u{1F605}"] {
        let mine = |s: &mut Session| {
            pick(s, signs);
            run(s, "edit.copy", json!({}));
            run(s, "caret.docEnd", json!({}));
            run(s, "edit.paste", json!({}));
            pick(s, "first");
            run(s, "edit.copy", json!({}));
            replace(s, signs, "");
        };
        let (mut s, t) = both(&file(&format!("The first line.\nSo {signs} here\nThe last line.")), mine, |s| _ = comment_on(s, signs, "New"));
        assert_eq!((t.unwrap().no_place.len(), comments(&s.doc)), (1, vec!["New|no place".to_string()]), "{signs}");
        while s.undo() {}
        assert_eq!(comments(&s.doc), [format!("New|{signs}")], "Undo");
    }
}

/// The copy was there before the comment was: it is in the file, and only then he goes on.
#[test]
fn comment_merge_a_copy_that_is_in_the_file() {
    let start = file("Two participants in the group slept.\nA line between.\nWe met participants in the group later.");
    let phrase = "participants in the group";
    type Mine = fn(&mut Session, &str);
    let rows: [(&str, bool, Mine); 5] = [
        ("the copy edited, then deleted here", false, |s, p| {
            in_copy(s, p, "people");
            replace(s, p, "");
        }),
        ("the copy cut short, then deleted here", false, |s, p| {
            in_copy(s, " in the group", "");
            replace(s, p, "");
        }),
        ("deleted here, the copy left alone", true, |s, p| replace(s, p, "")),
        ("deleted here, then the copy edited", true, |s, p| {
            replace(s, p, "");
            replace(s, p, "people");
        }),
        ("both in one step", true, |s, _| {
            run(s, "caret.docStart", json!({}));
            s.sel = wordcraft_engine::Selection { anchor: Pos::body(0, 4), focus: Pos::body(2, "We met participants in the group".len()) };
            run(s, "text.delete", json!({}));
        }),
    ];
    let mut wrong = Vec::new();
    for (what, goes, mine) in rows {
        let (mut s, t) = both(&start, |s| mine(s, phrase), |s| _ = comment_on(s, phrase, "New"));
        let (said, t) = (comments(&s.doc), t.unwrap());
        if said != if goes { vec![] } else { vec!["New|no place".to_string()] } || t.no_place.len() != usize::from(!goes) {
            wrong.push(format!("{what}: {said:?}, {t:?}"));
        }
        while s.undo() {}
        assert_eq!(comments(&s.doc), [format!("New|{phrase}")], "{what}: Undo");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Ordinary text has the same words in many places: that they are changed elsewhere, one by one,
/// makes no copy of them. A comment whose text is purely deleted goes with it.
#[test]
fn comment_merge_the_same_words_changed_elsewhere() {
    let start =
        file("People forget less when they sleep.\nThis is what people forget.\nThis is when they sleep more.\nPeople read when they are awake.");
    for on in ["People forget less when they sleep.", "This is what people forget.", "sleep"] {
        let mine = |s: &mut Session| {
            replace(s, "when they are", "while");
            replace(s, "is when they", "says they");
            replace(s, "People read", "Many read");
            replace(s, "sleep more", "rest more");
            replace(s, on, "");
        };
        let (mut s, t) = both(&start, mine, |s| _ = comment_on(s, on, "New"));
        assert_eq!((t, comments(&s.doc)), (Ok(Taken::default()), Vec::new()), "{on}");
        s.undo();
        assert_eq!(comments(&s.doc), [format!("New|{on}")], "Undo");
    }
}

/// Other words typed beside its words first, then its own words deleted and nothing else: it goes
/// with them, and Undo brings both back.
#[test]
fn comment_merge_typed_beside_first() {
    for (what, old, new) in [("before", "two participants", "two or three participants"), ("after", "group, and", "group of ours, and")] {
        let before = file("The first line.\nOthers read, two participants in the group, and slept.\nThe last line.");
        let mine = |s: &mut Session| {
            let at = if what == "before" { ("two ", "two or three ") } else { (", and", " of ours, and") };
            replace(s, at.0, at.1);
            assert!(seen(&s.doc).0.contains(new) && !seen(&s.doc).0.contains(old));
            replace(s, "participants in the group", "");
        };
        let (mut s, t) = both(&before, mine, |s| _ = comment_on(s, "participants in the group", "New"));
        assert_eq!((t, comments(&s.doc)), (Ok(Taken::default()), Vec::new()), "{what}");
        s.undo();
        assert_eq!(comments(&s.doc), ["New|participants in the group"], "{what}: Undo");
    }
}

/// One of two equal words side by side goes, and which one can't be told: the comment stays.
#[test]
fn comment_merge_one_of_two_equal_words() {
    let (s, t) = both(&file("so so good\nThe end."), |s| replace(s, " so", ""), |s| _ = comment_on(s, "so", "New"));
    t.unwrap();
    assert_eq!((seen(&s.doc).0.lines().next(), comments(&s.doc).len()), (Some("so good"), 1));
}

/// The last line goes, and the header reads the same: nothing in the header is this comment's.
#[test]
fn comment_merge_a_header_with_the_same_words() {
    let mut s = session(&word_file("<w:p><w:r><w:t>First</w:t></w:r></w:p><w:p><w:r><w:t>On top</w:t></w:r></w:p>"), "Ada");
    s.doc.body.truncate(2);
    let start = saved(&mut s);
    let lines = open_bytes("t.docx", &start).unwrap().shown_stories();
    assert_eq!(lines[0], StoryRef::Body);
    let mine = |s: &mut Session| {
        s.checkpoint("Line");
        s.doc.body.remove(1);
        s.touch();
        s.checkpoint("Header");
        let header = *s.doc.shown_stories().iter().find(|t| **t != StoryRef::Body && s.doc.plain_text(**t).trim() == "On top").unwrap();
        s.doc.para_mut(header, &Path::top(0)).unwrap().delete(0, 6).unwrap();
        s.touch();
    };
    let (s, t) = both(&start, mine, |s| _ = comment_on(s, "On top", "New"));
    assert_eq!((t.unwrap().no_place.len(), comments(&s.doc)), (1, vec!["New|no place".to_string()]));
}

/// Typed right before it, a word with the same first letter: it isn't in the comment.
#[test]
fn comment_merge_a_word_with_the_same_first_letter() {
    let typed = |s: &mut Session| {
        s.sel = wordcraft_engine::Selection::caret(Pos::body(2, 0));
        run(s, "text.insert", json!({"text": "Plainly "}));
        replace(s, "sleep", "are awake");
    };
    let theirs = |s: &mut Session| _ = comment_on(s, "People forget", "New");
    let (mut s, t) = both(&file(TEXT), typed, theirs);
    assert_eq!((t, comments(&s.doc)), (Ok(Taken::default()), vec!["New|People forget".to_string()]));
    assert!(states(&mut s).iter().all(|d| comments(d) == ["New|People forget"]));
    // And taken away again.
    let back = |s: &mut Session| {
        typed(s);
        replace(s, "Plainly ", "");
    };
    let (mut s, t) = both(&file(TEXT), back, theirs);
    t.unwrap();
    assert!(states(&mut s).iter().all(|d| comments(d) == ["New|People forget"]));
    let deleted = |s: &mut Session| {
        typed(s);
        replace(s, "People forget", "");
    };
    let (s, t) = both(&file(TEXT), deleted, theirs);
    assert_eq!((t, comments(&s.doc)), (Ok(Taken::default()), Vec::new()));
}

/// On the end of a line and nothing else: there are no words that can be deleted.
#[test]
fn comment_merge_on_the_end_of_a_line() {
    let on_end = |s: &mut Session| {
        let end = s.doc.para(StoryRef::Body, &Path::top(0)).unwrap().len();
        s.sel = wordcraft_engine::Selection { anchor: Pos::body(0, end), focus: Pos::body(1, 0) };
        run(s, "review.newComment", json!({"text": "Join these"}));
    };
    let (s, t) = both(&file(TEXT), |s| replace(s, "last", "final"), on_end);
    assert_eq!((t, comments(&s.doc)), (Ok(Taken::default()), vec!["Join these|".to_string()]));
    let (s, t) = both(&file(TEXT), |s| replace(s, "alone.", "with others"), on_end);
    assert_eq!((t.unwrap().no_place.len(), comments(&s.doc)), (1, vec!["Join these|no place".to_string()]));
}

/// Undone to where the text isn't, then on: a comment whose place can't be told isn't lost.
#[test]
fn comment_merge_a_place_that_cant_be_told() {
    let start = file("Yes\nNo\nYes\nNo\nYes");
    let (mut s, taken) = both(
        &start,
        |s| {
            // In one step, at both ends.
            s.checkpoint("Paste");
            s.doc.body = Document::from_text("Yes\nNo\nYes\nNo\nYes\nNo\nYes\nNo\nYes").body;
            s.touch();
        },
        |s| {
            s.sel = wordcraft_engine::Selection { anchor: Pos::body(2, 0), focus: Pos::body(2, 3) };
            run(s, "review.newComment", json!({"text": "Which"}));
        },
    );
    let taken = taken.unwrap();
    assert_eq!((taken.no_place.len(), comments(&s.doc)), (1, vec!["Which|no place".to_string()]));
    let back = open_bytes("t.docx", &saved(&mut s)).unwrap();
    assert_eq!(comments(&back), ["Which|no place"], "the file keeps it");
}

#[test]
fn comment_merge_words_and_resolved() {
    let (start, why, because) = with_thread();
    let edit = |id: u32, text: &'static str| move |s: &mut Session| drop(run(s, "review.editComment", json!({"id": id, "text": text})));
    let resolve = |s: &mut Session| drop(run(s, "review.resolveComment", json!({"id": why, "value": true})));
    // Changed there: taken, also in the steps.
    let (mut s, t) = both(&start, |s| replace(s, "alone", "x"), edit(because, "So"));
    t.unwrap();
    assert!(states(&mut s).iter().all(|d| comments(d) == ["So|reply", "Why|memory"]));
    // Only its look changed there: that counts too.
    let bold = |s: &mut Session| {
        let part = s.doc.comments[&because].part;
        let end = s.doc.end_of(StoryRef::Part(part));
        s.sel = wordcraft_engine::Selection { anchor: Pos { off: 0, ..end.clone() }, focus: end };
        run(s, "format.bold", json!({}));
    };
    let (s, t) = both(&start, |_| {}, bold);
    t.unwrap();
    let p = s.doc.para(StoryRef::Part(s.doc.comments[&because].part), &Path::top(0)).unwrap();
    assert!(p.runs.iter().all(|r| r.props.bold == Some(true)), "{p:?}");
    // Changed on both sides: neither may be saved over the other unsaid, so it becomes a copy.
    let (s, t) = both(&start, edit(why, "Why so"), edit(why, "Why not"));
    assert_eq!(t, Err("a comment was changed on both sides".into()));
    assert_eq!(comments(&s.doc), ["Because|reply", "Why so|memory"], "nothing has changed");
    // To the same words: nothing is in doubt.
    let (s, t) = both(&start, edit(why, "Why so"), edit(why, "Why so"));
    t.unwrap();
    assert_eq!(comments(&s.doc), ["Because|reply", "Why so|memory"]);
    // Changed here and undone: theirs, in every step that had the old words.
    let undone = |s: &mut Session| {
        edit(why, "Why so")(s);
        s.undo();
    };
    let (s, t) = both(&start, undone, edit(why, "Why not"));
    t.unwrap();
    assert_eq!(comments(&s.doc), ["Because|reply", "Why not|memory"]);
    // Words here, resolved there: both.
    let (s, t) = both(&start, edit(why, "Why so"), resolve);
    t.unwrap();
    assert_eq!(comments(&s.doc), ["Because|reply", "Why so|memory|resolved"]);
    // Resolved here, words there: both.
    let (s, t) = both(&start, resolve, edit(why, "Why not"));
    t.unwrap();
    assert_eq!(comments(&s.doc), ["Because|reply", "Why not|memory|resolved"]);
}

#[test]
fn comment_merge_deleted_there() {
    let (start, why, because) = with_thread();
    let delete = |s: &mut Session| drop(run(s, "review.deleteComment", json!({"id": why})));
    let nothing: Vec<String> = Vec::new();
    // Unchanged here: gone, and Undo doesn't bring it back.
    let (mut s, t) = both(&start, |s| replace(s, "alone", "x"), delete);
    t.unwrap();
    assert!(states(&mut s).iter().all(|d| comments(d) == nothing));
    // Deleted here too: Undo of that doesn't either.
    let (mut s, t) = both(&start, delete, delete);
    t.unwrap();
    assert!(states(&mut s).iter().all(|d| comments(d) == nothing));
    // Its words changed here: it stays; the answer goes.
    let (s, t) = both(&start, |s| drop(run(s, "review.editComment", json!({"id": why, "text": "Why so"}))), delete);
    t.unwrap();
    assert_eq!(comments(&s.doc), ["Why so|memory"]);
    // Answered here: it stays with my answer.
    let (s, t) = both(&start, |s| drop(run(s, "review.reply", json!({"id": because, "text": "Oh"}))), delete);
    t.unwrap();
    assert_eq!(comments(&s.doc), ["Because|reply", "Oh|reply", "Why|memory"]);
    // An answer that was undone doesn't come back without what it answers.
    let answered = |s: &mut Session| {
        run(s, "review.reply", json!({"id": because, "text": "Oh"}));
        s.undo();
    };
    let (mut s, t) = both(&start, answered, delete);
    t.unwrap();
    assert!(states(&mut s).iter().all(|d| comments(d) == nothing));
    // Mine and still empty: its box is open.
    let mut a = ada(&file(TEXT));
    let empty = comment_on(&mut a, "memory", "");
    let start = saved(&mut a);
    let gone = |s: &mut Session| drop(run(s, "review.deleteComment", json!({"id": empty})));
    let (s, t) = both(&start, |_| {}, gone);
    t.unwrap();
    assert_eq!(comments(&s.doc), ["|memory"]);
    // Not mine: it goes.
    let mut s = session(&start, "Mal");
    take(&mut s, &start, &bob(&start, gone)).unwrap();
    assert_eq!(comments(&s.doc), nothing);
}

/// A comment made on this page and saved from it, then answered, resolved or deleted by Bob.
#[test]
fn comment_merge_my_own_comment_of_this_session() {
    let with_mine = |hide: serde_json::Value| {
        let mut s = ada(&file(TEXT));
        if !hide.is_null() {
            run(&mut s, "file.privacyOptions", hide);
        }
        let id = comment_on(&mut s, "memory", "Mine");
        let start = saved(&mut s);
        replace(&mut s, "alone", "x");
        (s, start, id)
    };
    let does = |what: &str, start: &[u8], id: u64| {
        bob(start, |s| match what {
            "answer" => drop(run(s, "review.reply", json!({"id": id, "text": "Yes"}))),
            "resolve" => drop(run(s, "review.resolveComment", json!({"id": id, "value": true}))),
            "edit" => drop(run(s, "review.editComment", json!({"id": id, "text": "Other"}))),
            "delete" => drop(run(s, "review.deleteComment", json!({ "id": id }))),
            _ => _ = comment_on(s, "forget", "New"),
        })
    };
    let rows: [(&str, &[&str]); 5] = [
        ("answer", &["Mine|memory", "Yes|reply"]),
        ("resolve", &["Mine|memory|resolved"]),
        ("edit", &["Other|memory"]),
        ("delete", &[]),
        ("another", &["Mine|memory", "New|forget"]),
    ];
    for (what, wanted) in rows {
        let (mut s, start, id) = with_mine(json!(null));
        take(&mut s, &start, &does(what, &start, id)).unwrap();
        assert_eq!(comments(&s.doc), wanted, "{what}");
    }
    // "Remove my name (or the date) when saving": the file says something else about this comment
    // than the page, so what Bob did to it can't be told. Refused, never left out in silence.
    for hide in [json!({"removePersonalInfo": true}), json!({"removeDateTime": true})] {
        for (what, _) in rows {
            let (mut s, start, id) = with_mine(hide.clone());
            let taken = take(&mut s, &start, &does(what, &start, id));
            assert_eq!(taken, Err("more than comments differs".into()), "{hide}: {what}");
        }
    }
}

#[test]
fn comment_merge_deleted_here() {
    let (start, why, because) = with_thread();
    let delete = |id: u32| move |s: &mut Session| drop(run(s, "review.deleteComment", json!({"id": id})));
    let reply = |s: &mut Session| drop(run(s, "review.reply", json!({"id": why, "text": "Really"})));
    // Nothing new there: it stays deleted.
    let (s, t) = both(&start, delete(why), |s| _ = comment_on(s, "last", "New"));
    t.unwrap();
    assert_eq!(comments(&s.doc), ["New|last"]);
    // Answered there: the thread is back, on its words.
    let (mut s, t) = both(&start, delete(why), reply);
    t.unwrap();
    assert!(states(&mut s).iter().all(|d| comments(d) == ["Because|reply", "Really|reply", "Why|memory"]));
    // Changed there: back too.
    let (s, t) = both(&start, delete(why), |s| drop(run(s, "review.editComment", json!({"id": why, "text": "Why not"}))));
    t.unwrap();
    assert_eq!(comments(&s.doc), ["Because|reply", "Why not|memory"]);
    // Only an answer deleted here: what is new comes, that answer doesn't.
    let (s, t) = both(&start, delete(because), reply);
    t.unwrap();
    assert_eq!(comments(&s.doc), ["Really|reply", "Why|memory"]);
    // Its text deleted here: it goes with it, and Undo brings both back (James, 23 Dec).
    let (mut s, t) = both(&start, |s| replace(s, "memory ", ""), reply);
    t.unwrap();
    assert_eq!(comments(&s.doc), Vec::<String>::new());
    s.undo();
    assert_eq!(comments(&s.doc), ["Because|reply", "Really|reply", "Why|memory"]);
}

/// Cut, somebody comments on those words, pasted elsewhere: the comment isn't lost.
#[test]
fn comment_merge_text_that_was_cut() {
    let cut = |s: &mut Session| {
        pick(s, "memory ");
        run(s, "edit.cut", json!({}));
    };
    let (s, t) = both(&file(TEXT), cut, |s| _ = comment_on(s, "memory", "New"));
    assert_eq!(t.unwrap().no_place.len(), 1);
    assert_eq!(comments(&s.doc), ["New|no place"]);
    // A thread that was cut would be pasted without the new answer: refused.
    let (start, why, _) = with_thread();
    let (_, t) = both(&start, cut, |s| drop(run(s, "review.reply", json!({"id": why, "text": "Really"}))));
    assert_eq!(t, Err("a comment that was cut and may be pasted again".into()));
    let (s, t) = both(&start, cut, |s| _ = comment_on(s, "last", "New"));
    t.unwrap();
    assert_eq!(comments(&s.doc), ["New|last"], "another thread is no matter");
}

/// Gives comment `id` of a file another number, date or author.
fn renamed(bytes: &[u8], id: u32, to: u32, date: Option<&str>, author: Option<&str>) -> Vec<u8> {
    let mut d = open_bytes("t.docx", bytes).unwrap();
    let mut c = d.comments.remove(&id).unwrap();
    c.date = date.map_or(c.date, str::to_string);
    c.author = author.map_or(c.author, str::to_string);
    d.comments.insert(to, c);
    for path in d.para_paths(StoryRef::Body) {
        for o in &mut d.para_mut(StoryRef::Body, &path).unwrap().objects {
            if let InlineObject::CommentStart { id: x } | InlineObject::CommentEnd { id: x } = o
                && *x == id
            {
                *x = to;
            }
        }
    }
    save_bytes("t.docx", &d).unwrap()
}

#[test]
fn comment_merge_one_number_for_two_comments() {
    let bare = file(TEXT);
    let mut a = ada(&bare);
    let id = u32::try_from(comment_on(&mut a, "memory", "Old")).unwrap();
    let start = saved(&mut a);
    // Deleted there, and its number given again to another one.
    let other = bob(&bare, |s| _ = comment_on(s, "forget", "Other"));
    let other = |date, author| {
        let d = open_bytes("t.docx", &other).unwrap();
        renamed(&other, *d.comments.keys().next().unwrap(), id, date, author)
    };
    for (what, newer) in [("author", other(None, None)), ("date", other(Some("2020-01-02T03:04:05Z"), Some("Ada")))] {
        let mut s = ada(&start);
        replace(&mut s, "alone", "x");
        take(&mut s, &start, &newer).unwrap();
        assert!(states(&mut s).iter().all(|d| comments(d) == ["Other|forget"]), "{what}");
        // The old one was changed here, so both should stay: they can't.
        let mut s = ada(&start);
        run(&mut s, "review.editComment", json!({"id": id, "text": "Mine"}));
        assert!(take(&mut s, &start, &newer).unwrap_err().contains("the number"), "{what}");
    }
    // A comment of mine that isn't in the file yet, or only in a redo step.
    for undone in [false, true] {
        let mut s = ada(&bare);
        let mine = u32::try_from(comment_on(&mut s, "memory", "Mine")).unwrap();
        if undone {
            s.undo();
        }
        let theirs = bob(&bare, |s| _ = comment_on(s, "forget", "Other"));
        let theirs = renamed(&theirs, 0, mine, None, None);
        assert!(take(&mut s, &bare, &theirs).unwrap_err().contains("the number"), "undone: {undone}");
    }
}

#[test]
fn comment_merge_refuses_what_isnt_only_comments() {
    let start = file(TEXT);
    let newer = bob(&start, |s| {
        comment_on(s, "forget", "New");
        replace(s, "alone", "x");
    });
    let mut s = ada(&start);
    assert_eq!(take(&mut s, &start, &newer), Err("more than comments differs".into()));
    assert_eq!(take(&mut s, &start, &start), Ok(Taken::default()));
    assert!(take(&mut s, &start, b"PK").is_err());
}

/// Tables, headers, footnotes, links, pictures, a suggestion, and the look of the text.
#[test]
fn comment_merge_in_a_word_file() {
    let word = word_file(BODY);
    for (what, start) in [("a Word file", word.clone()), ("a Starbase file", saved(&mut session(&word, "Ada")))] {
        let mut s = ada(&start);
        run(&mut s, "review.trackChanges", json!({"on": true}));
        replace(&mut s, "Second", "Third");
        let newer = bob(&start, |s| {
            comment_on(s, "Cell", "In a table");
            comment_on(s, "good world of", "Over bold");
            comment_on(s, "site", "In a link");
            for (story, says) in s.doc.shown_stories().into_iter().skip(1).zip(["A", "B", "C"]) {
                let (anchor, focus) = (s.doc.start_of(story), s.doc.end_of(story));
                s.sel = wordcraft_engine::Selection { anchor, focus };
                run(s, "review.newComment", json!({"text": says}));
            }
        });
        let wanted = comments(&open_bytes("t.docx", &newer).unwrap());
        assert!(wanted.len() >= 5, "{wanted:?}");
        assert_eq!(take(&mut s, &start, &newer), Ok(Taken::default()), "{what}");
        assert_eq!(comments(&s.doc), wanted, "{what}");
        // Without the change here, what is saved is Bob's file but for nothing.
        let mut s = ada(&start);
        take(&mut s, &start, &newer).unwrap();
        assert!(crate::comments_only::only_comments_differ(&start, &saved(&mut s)), "{what}: the text as it was");
    }
}

/// Written on at three places of one line since the file was read, step by step: followed all the same.
#[test]
fn comment_merge_a_line_changed_in_many_places() {
    let mine = |s: &mut Session| {
        replace(s, "Sleep", "Good sleep");
        replace(s, "title", "name");
        replace(s, "in students", "of students");
    };
    let (mut s, t) = both(&file(TEXT), mine, |s| _ = comment_on(s, "memory", "New"));
    assert_eq!(t, Ok(Taken::default()));
    assert!(states(&mut s).iter().all(|d| comments(d) == ["New|memory"]));
    // Deleted on the way: gone with its text, also after more was changed.
    let mine = |s: &mut Session| {
        replace(s, "memory ", "");
        replace(s, "Sleep", "Good sleep");
        replace(s, "title", "name");
    };
    let (mut s, t) = both(&file(TEXT), mine, |s| _ = comment_on(s, "memory", "New"));
    assert_eq!(t, Ok(Taken::default()));
    let had: Vec<usize> = states(&mut s).iter().map(|d| comments(d).len()).collect();
    assert_eq!((had.first(), had.last()), (Some(&1), Some(&0)));
}

/// Gone with its text, then lines beside it changed, so that the file alone doesn't tell any more.
#[test]
fn comment_merge_gone_stays_gone() {
    let mine = |s: &mut Session| {
        replace(s, "well", "");
        replace(s, "One", "Two");
    };
    let (s, t) = both(&file("Start\nSleep well\nOne\nEnd"), mine, |s| _ = comment_on(s, "well", "New"));
    assert_eq!((t, comments(&s.doc)), (Ok(Taken::default()), Vec::new()));
}

/// A suggested word: the marks beside it are no suggestion, or refusing it would take them.
#[test]
fn comment_merge_on_a_suggestion() {
    let mut s = ada(&file(TEXT));
    run(&mut s, "review.trackChanges", json!({"on": true}));
    replace(&mut s, "alone", "zebra");
    let start = saved(&mut s);
    let (s, t) = both(&start, |_| {}, |s| _ = comment_on(s, "zebra", "New"));
    t.unwrap();
    assert_eq!(comments(&s.doc), ["New|zebra"]);
    let p = s.doc.para(StoryRef::Body, &Path::top(0)).unwrap();
    assert!(p.props_of_char(p.text.find("zebra").unwrap()).ins.is_some(), "it is a suggestion");
    for (off, _) in p.objects_with_offsets().filter(|(_, o)| mark(o).is_some()) {
        let props = p.props_of_char(off);
        assert!(props.ins.is_none() && props.del.is_none(), "{props:?}");
    }
}

/// What needs more of the file than its words isn't taken in half.
#[test]
fn comment_merge_a_picture_in_a_comment() {
    let mut s = ada(&file(TEXT));
    let id = u32::try_from(comment_on(&mut s, "memory", "Look")).unwrap();
    assert!(plain_words(&s.doc, id).is_ok());
    let media = s.doc.add_media(vec![1; 40], "png");
    let image = InlineObject::Image {
        media,
        w: 50.0,
        h: 50.0,
        alt: String::new(),
        float: Default::default(),
        crop: [0.0; 4],
        fx: Default::default(),
        ole: None,
    };
    let part = StoryRef::Part(s.doc.comments[&id].part);
    s.doc.insert_object(&s.doc.end_of(part), image, &Default::default()).unwrap();
    assert_eq!(plain_words(&s.doc, id).unwrap_err(), "a comment with a picture, a list or a table");
}

/// The same through the whole way: a list and a table the text has too, so that only comments differ.
#[test]
fn comment_merge_a_list_or_a_table_in_a_comment() {
    let start = saved(&mut session(&word_file(BODY), "Ada"));
    let with = |change: &dyn Fn(&mut Document, u32)| {
        bob(&start, |s| {
            let id = u32::try_from(comment_on(s, "site", "Look")).unwrap();
            let part = s.doc.comments[&id].part;
            change(&mut s.doc, part);
        })
    };
    let list = with(&|d, part| {
        let paths = d.para_paths(StoryRef::Body);
        let numbering = paths.iter().find_map(|p| d.para(StoryRef::Body, p)?.props.numbering.clone());
        assert!(numbering.is_some());
        d.para_mut(StoryRef::Part(part), &Path::top(0)).unwrap().props.numbering = numbering;
    });
    let table = with(&|d, part| {
        let table = d.body.iter().find(|b| b.as_para().is_none()).unwrap().clone();
        d.parts.get_mut(&part).unwrap().blocks.insert(0, table);
    });
    for (what, newer) in [("a list", list), ("a table", table)] {
        assert!(crate::comments_only::only_comments_differ(&start, &newer), "{what}: refused for another reason");
        let mut s = ada(&start);
        replace(&mut s, "Second", "Third");
        assert_eq!(take(&mut s, &start, &newer), Err("a comment with a picture, a list or a table".into()), "{what}");
    }
    // The same way takes plain words.
    let mut s = ada(&start);
    take(&mut s, &start, &with(&|_, _| {})).unwrap();
    assert_eq!(comments(&s.doc), ["Look|site"]);
}

/// Whatever goes wrong on the way: a comment that came in is never missing unsaid.
#[test]
fn comment_merge_every_comment_is_accounted_for() {
    let start = file(TEXT);
    let newer = bob(&start, |s| _ = comment_on(s, "memory", "New"));
    let mut s = ada(&start);
    replace(&mut s, "alone", "x");
    SPOIL.set(Some(|d| *d = bare(d)));
    let left_out = take(&mut s, &start, &newer);
    // The comment without its marks.
    SPOIL.set(Some(|d| {
        let (comments, parts) = (d.comments.clone(), d.parts.clone());
        *d = bare(d);
        (d.comments, d.parts) = (comments, parts);
    }));
    let no_marks = take(&mut s, &start, &newer);
    SPOIL.set(None);
    assert_eq!(left_out, Err("a comment would be left out".into()));
    assert_eq!((no_marks.unwrap().no_place.len(), comments(&s.doc)), (1, vec!["New|no place".to_string()]));
}

thread_local!(static SPOIL: std::cell::Cell<Option<fn(&mut Document)>> = const { std::cell::Cell::new(None) });

/// A mistake of the program, for the test of the check that comes after it.
pub(super) fn spoiled(mut doc: Document) -> Document {
    if let Some(spoil) = SPOIL.get() {
        spoil(&mut doc);
    }
    doc
}

/// The last check: if more than the comments would change, nothing does.
#[test]
fn comment_merge_a_mistake_is_seen_before_anything_changes() {
    let start = saved(&mut session(&word_file(BODY), "Ada"));
    let newer = bob(&start, |s| _ = comment_on(s, "site", "New"));
    fn first(d: &mut Document) -> &mut wordcraft_engine::doc::Paragraph {
        d.para_mut(StoryRef::Body, &Path::top(0)).unwrap()
    }
    let spoils: [(&str, fn(&mut Document)); 4] = [
        ("a letter", |d| drop(first(d).delete(0, 1).unwrap())),
        ("a look", |d| first(d).runs.first_mut().unwrap().props.italic = Some(true)),
        ("a paragraph", |d| drop(d.body.remove(1))),
        ("the header", |d| {
            let header = *d.shown_stories().iter().find(|t| d.plain_text(**t).trim() == "On top").unwrap();
            d.para_mut(header, &Path::top(0)).unwrap().delete(0, 1).unwrap();
        }),
    ];
    for (what, spoil) in spoils {
        let mut s = ada(&start);
        replace(&mut s, "Second", "Third");
        SPOIL.set(Some(spoil));
        let taken = take(&mut s, &start, &newer);
        SPOIL.set(None);
        assert_eq!(taken, Err("more than the comments would change".into()), "{what}");
        take(&mut s, &start, &newer).unwrap();
        assert_eq!(comments(&s.doc), ["New|site"], "{what}: without the mistake it is taken");
    }
}

/// The line went from the text to the header: no comment follows it there.
#[test]
fn comment_merge_never_into_a_header() {
    const LINE: &str = "A line of text that is long enough";
    let start = saved(&mut session(&word_file(&format!("<w:p><w:r><w:t>{LINE}</w:t></w:r></w:p>")), "Ada"));
    let mine = |s: &mut Session| {
        s.checkpoint("Move");
        let header = *s.doc.shown_stories().iter().find(|t| s.doc.plain_text(**t).trim() == "On top").unwrap();
        let top = Path::top(0);
        s.doc.para_mut(header, &top).unwrap().delete(0, 6).unwrap();
        s.doc.insert_text(&Pos { story: header, path: top.clone(), off: 0 }, LINE, &Default::default()).unwrap();
        s.doc.para_mut(StoryRef::Body, &top).unwrap().delete(0, LINE.len()).unwrap();
        s.touch();
    };
    let (s, t) = both(&start, mine, |s| _ = comment_on(s, "text", "New"));
    assert_eq!((t.unwrap().no_place.len(), comments(&s.doc)), (1, vec!["New|no place".to_string()]));
}

/// A picture is what the comment is on: never another one.
#[test]
fn comment_merge_on_a_picture() {
    let mut s = Session::new(Document::from_text("Pictures of this and that, long enough\n\n\nThe end of the pictures, long enough"));
    for (line, byte) in [(1, 1u8), (2, 2)] {
        let media = s.doc.add_media(vec![byte; 40], "png");
        let image = InlineObject::Image {
            media,
            w: 50.0,
            h: 50.0,
            alt: String::new(),
            float: Default::default(),
            crop: [0.0; 4],
            fx: Default::default(),
            ole: None,
        };
        s.doc.insert_object(&Pos::body(line, 0), image, &Default::default()).unwrap();
    }
    let start = saved(&mut s);
    let on_first = |s: &mut Session| {
        s.sel = wordcraft_engine::Selection { anchor: Pos::body(1, 0), focus: Pos::body(1, 3) };
        run(s, "review.newComment", json!({"text": "This one"}));
    };
    let (s, t) = both(&start, |s| replace(s, "The end", "End"), on_first);
    t.unwrap();
    assert_eq!(comments(&s.doc), ["This one|#"]);
    // The two change places.
    let swap = |s: &mut Session| {
        s.checkpoint("Swap");
        s.doc.body.swap(1, 2);
        s.touch();
    };
    let (s, t) = both(&start, swap, on_first);
    t.unwrap();
    let first = s.doc.para(StoryRef::Body, &Path::top(1)).unwrap();
    assert!(first.objects.iter().all(|o| mark(o).is_none()), "on the other picture: {:?}", comments(&s.doc));
}

/// The caret at every letter, and a selection, stay where they are; what is typed at the end of
/// the new comment isn't in it, and looks as before.
#[test]
fn comment_merge_the_caret_stays() {
    let start = file("one two three\nfour");
    let newer = bob(&start, |s| _ = comment_on(s, "two", "New"));
    for at in 0..=13 {
        for to in [at, 13] {
            let mut s = ada(&start);
            s.sel = wordcraft_engine::Selection { anchor: Pos::body(0, at), focus: Pos::body(0, to) };
            take(&mut s, &start, &newer).unwrap();
        }
    }
    let mut s = ada(&start);
    run(&mut s, "select.text", json!({"text": "two"}));
    run(&mut s, "format.bold", json!({}));
    s.sel = wordcraft_engine::Selection::caret(Pos::body(0, 7));
    take(&mut s, &start, &newer).unwrap();
    run(&mut s, "text.insert", json!({"text": "X"}));
    assert_eq!((seen(&s.doc).0.as_str(), comments(&s.doc)), ("one twoX three\nfour\n", vec!["New|two".to_string()]));
    let p = s.doc.para(StoryRef::Body, &Path::top(0)).unwrap();
    assert_eq!(p.props_of_char(p.text.find('X').unwrap()).bold, Some(true));
    // Typing went on in the step it was in.
    let mut s = ada(&start);
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "text.insert", json!({"text": "a"}));
    let depth = s.undo_depth();
    take_in(&mut s, &start, &newer, &[]).unwrap();
    run(&mut s, "text.insert", json!({"text": "b"}));
    assert_eq!(s.undo_depth(), depth);
    // In the box of a comment that is deleted there: at the words it was on.
    let mut s = ada(&newer);
    let part = s.doc.comments.values().next().unwrap().part;
    s.sel = wordcraft_engine::Selection::caret(s.doc.end_of(StoryRef::Part(part)));
    take(&mut s, &newer, &bob(&newer, |s| drop(run(s, "review.deleteComment", json!({"id": 0}))))).unwrap();
    assert_eq!(s.sel.focus, Pos::body(0, 4));
}

/// The look of an empty line isn't lost with a comment on it.
#[test]
fn comment_merge_the_look_of_an_empty_line() {
    let mut s = Session::new(Document::from_text("A line that is long enough\n\nAnother line, long enough"));
    s.doc.para_mut(StoryRef::Body, &Path::top(1)).unwrap().mark.bold = Some(true);
    s.sel = wordcraft_engine::Selection::caret(Pos::body(1, 0));
    run(&mut s, "review.newComment", json!({"text": "Empty"}));
    let start = saved(&mut s);
    let newer = save_bytes("t.docx", &bare(&open_bytes("t.docx", &start).unwrap())).unwrap();
    let mut s = ada(&start);
    take(&mut s, &start, &newer).unwrap();
    assert!(s.doc.comments.is_empty());
    assert_eq!(s.doc.para(StoryRef::Body, &Path::top(1)).unwrap().mark.bold, Some(true));
}

/// Random numbers, the same each time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((self.0 >> 33) % (n as u64)).unwrap()
    }
}

/// What the writer did to one word, by his own account: the test's, not the program's.
#[derive(Clone, Debug)]
struct Word {
    /// How it reads now (nothing: it isn't there).
    now: String,
    /// What he did: its number, whether it was more than deleting, whether the word was whole after.
    log: Vec<(usize, bool, bool)>,
    /// What he typed over it, or over a part of it.
    over: Vec<String>,
}

/// The words he did something to, in one state of the document.
type Words = std::collections::BTreeMap<String, Word>;

/// His account of every state, by the number of undo steps before it.
#[derive(Default)]
struct Account {
    states: Vec<Words>,
    ops: usize,
}

impl Account {
    fn here(&self, s: &Session) -> Words {
        self.states.get(s.undo_depth()).cloned().unwrap_or_default()
    }

    /// The state he is in now; what was undone before is no more.
    fn write(&mut self, s: &Session, words: &Words) {
        self.states.truncate(s.undo_depth() + 1);
        self.states.resize(s.undo_depth() + 1, words.clone());
        self.states[s.undo_depth()] = words.clone();
    }

    /// All that read `old` read `new` now.
    fn did(&mut self, words: &mut Words, old: &str, new: &str, more_than_deleted: bool) {
        self.ops += 1;
        words.entry(old.to_string()).or_insert_with(|| Word { now: old.to_string(), log: Vec::new(), over: Vec::new() });
        for (key, w) in words.iter_mut().filter(|(_, w)| w.now == old) {
            w.now = new.to_string();
            w.log.push((self.ops, more_than_deleted, key == new));
        }
    }

    /// A word that is there because he typed it over another one, or what is left of it.
    fn typed_over(&mut self, words: &mut Words, new: &str) {
        for w in words.values_mut().filter(|w| w.log.last().is_some_and(|e| e.0 == self.ops)) {
            w.over.push(new.to_string());
        }
        words.insert(new.to_string(), Word { now: new.to_string(), log: vec![(self.ops, true, true)], over: Vec::new() });
    }
}

/// Whether more was done to the word than deleting it, on the way from one state to another (back to
/// the state they share, and on from there), since it was last whole.
fn more_than_deleted(from: &Words, to: &Words, word: &str) -> bool {
    let log = |w: &Words| w.get(word).map(|w| w.log.clone()).unwrap_or_default();
    let (back, on) = (log(from), log(to));
    let shared = back.iter().zip(&on).take_while(|(a, b)| a == b).count();
    let first = back.first().or(on.first());
    let whole = if shared > 0 { back[shared - 1].2 } else { !first.is_some_and(|e| e.1 && e.2) };
    let since = on[shared..].iter().rposition(|e| e.2).map(|i| shared + i + 1);
    on[since.unwrap_or(shared)..].iter().any(|e| e.1) || (since.is_none() && !whole && back[shared..].iter().any(|e| e.1))
}

/// Whether a comment put on `words` is on them now, or on three letters or more of them, and on
/// nothing but them and what was typed over them.
fn is_on(on: &str, words: &str, over: &[String]) -> bool {
    let long = |t: &str| t.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() >= 3).map(str::to_string).collect::<Vec<_>>();
    let shared = |a: &str, b: &str| a.contains(b) || b.contains(a) || a[..3] == b[..3] || a[a.len() - 3..] == b[b.len() - 3..];
    let known: Vec<String> = long(words).into_iter().chain(over.iter().cloned()).collect();
    !long(on).is_empty() && long(on).iter().all(|a| known.iter().any(|b| shared(a, b)))
}

/// What came in, at its words, without a place, gone; those without a place that might have gone, and
/// those also on a word typed before theirs; those also on one typed after it.
type Sum = [i32; 7];

/// Takes `newer` in (its text is the state `then`, the writer's is `now`) and looks at every comment
/// that came in: at its words, named as without a place, or gone. Gone only if the writer did nothing
/// but delete its words, and none is left.
fn take_all(
    s: &mut Session,
    start: &[u8],
    newer: &[u8],
    said_on: &std::collections::BTreeMap<u32, String>,
    then: &Words,
    now: &Words,
    ctx: &str,
) -> Sum {
    if !s.cut_comments().is_empty() {
        copy_one(s); // else it may be refused: a copy, nothing lost
    }
    let old = s.doc.comments.clone();
    let taken = take(s, start, newer).unwrap_or_else(|e| panic!("{ctx}: {e}"));
    let (from, to) = (open_bytes("t.docx", start).unwrap(), open_bytes("t.docx", newer).unwrap());
    let (text, lines) = (seen(&s.doc).0, comments(&s.doc));
    let mut sum = [0; 7];
    for (id, c) in to.comments.iter().filter(|(id, c)| c.parent.is_none() && !from.comments.contains_key(id) && !old.contains_key(id)) {
        sum[0] += 1;
        let (says, on) = (to.plain_text(StoryRef::Part(c.part)), said_on[id].as_str());
        let words = || on.split(' ');
        let read = |w: &str| now.get(w).map_or(w.to_string(), |w| w.now.clone());
        let left = words().any(|w| !read(w).is_empty() && text.contains(&read(w)));
        let keep = left || words().any(|w| more_than_deleted(then, now, w));
        let mut over: Vec<String> = words().filter_map(|w| now.get(w)).flat_map(|w| w.over.clone()).collect();
        // And what he typed over that in turn.
        let mut i = 0;
        while let Some(w) = over.get(i).cloned() {
            let more = now.get(&w).map(|w| w.over.clone()).unwrap_or_default();
            more.into_iter().for_each(|m| {
                if !over.contains(&m) {
                    over.push(m)
                }
            });
            i += 1;
        }
        let is = lines.iter().find(|l| l.split('|').next() == Some(&says)).map(|l| l.split('|').nth(1).unwrap());
        match (is, taken.no_place.contains(id)) {
            (Some("no place"), true) => {
                sum[2] += 1;
                sum[4] += i32::from(!keep);
            }
            (Some(is), false)
                if is_on(&unedited(is), &unedited(on), &over) || words().any(|w| !is.trim().is_empty() && read(w).contains(is.trim())) =>
            {
                sum[1] += 1
            }
            // Its word was edited and another one typed before it in one step. With the same first letter
            // that reads as if all of it was typed over: "w" + "iktclbm w" + "ords". Its own may be deleted
            // after that.
            (Some(is), false)
                if words().any(|w| more_than_deleted(then, now, w))
                    && is[..1] == on[..1]
                    && is
                        .split_once(' ')
                        .is_some_and(|(_, after)| is_on(&unedited(after), &unedited(on), &over) || (after.trim().is_empty() && !left)) =>
            {
                sum[1] += 1;
                sum[5] += 1;
            }
            // The other way round: typed over, and another word typed after that in the same step, with the
            // same last letters. It is on what came in its place, and on that word too.
            (Some(is), false) if words().any(|w| more_than_deleted(then, now, w)) && is.split(' ').any(|p| over.iter().any(|o| o == p)) => {
                sum[1] += 1;
                sum[6] += 1;
            }
            (None, false) if !keep => sum[3] += 1,
            other => panic!("{ctx}: {says}, put on {on}: {other:?}, left {left}, keep {keep}, in {text:?}"),
        }
    }
    sum
}

/// Copies the first word: what was cut before is no longer in the clipboard.
fn copy_one(s: &mut Session) {
    let sel = s.sel.clone();
    let all = tokens(&seen(&s.doc).0);
    if let Some(w) = all.first() {
        pick(s, w);
        run(s, "edit.copy", json!({}));
        s.sel = sel;
    }
}

/// Word `n`: "w" and letters that have little to do with those of the word before it.
fn token(n: usize) -> String {
    let mut d = Dice(n as u64 * 104_729 + 5);
    d.roll(2);
    std::iter::once('w').chain((0..7).map(|_| char::from(b'a' + d.roll(22) as u8))).collect()
}

/// The words of a document that begin with `w` (each is used once), in order.
fn tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|t| t.starts_with('w')).map(str::to_string).collect()
}

/// The text without what the random writer put inside words: a word that was edited reads as before.
fn unedited(text: &str) -> String {
    text.replace('X', "")
}

/// What the reader did to one comment, as he meant it.
#[derive(Clone, Debug)]
struct Meant {
    says: String,
    /// The words it was put on (none: an answer).
    on: Vec<String>,
    parent: Option<u32>,
    resolved: bool,
}

/// One writer, one reader, one file on a server that takes a save only on its newest version. The
/// writer's page fetches the newer file when a save is refused, which can take a while (he writes
/// on), and can come twice.
#[test]
fn comment_merge_random_writer_and_reader() {
    let rounds = std::env::var("COMMENT_MERGE_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
    let (mut placed, mut unplaced, mut with_text, mut merges) = (0, 0, 0, 0);
    let (mut came, mut at_words, mut no_place, mut deleted_text, mut in_doubt, mut wide, mut after) = (0, 0, 0, 0, 0, 0, 0);
    let mut add = |n: Sum| {
        came += n[0];
        at_words += n[1];
        no_place += n[2];
        deleted_text += n[3];
        in_doubt += n[4];
        wide += n[5];
        after += n[6];
    };
    for seed in 0..rounds {
        let mut d = Dice(seed * 7919 + 1);
        let mut word = 0;
        let mut fresh = |n: usize| {
            let words: Vec<String> = (word..word + n).map(token).collect();
            word += n;
            words.join(" ")
        };
        let lines: Vec<String> = (0..4 + d.roll(5)).map(|i| if i % 4 == 3 { String::new() } else { fresh(3 + d.roll(6)) }).collect();
        let mut server = file(&lines.join("\n"));
        let mut start = server.clone();
        let mut s = ada(&start);
        let mut meant: std::collections::BTreeMap<u32, Meant> = Default::default();
        let mut deleted: Vec<String> = Vec::new();
        // What each comment was put on, also of those deleted since.
        let mut said_on: std::collections::BTreeMap<u32, String> = Default::default();
        let mut fetched: Option<Vec<u8>> = None;
        // His account, also of the text on the server; what is left to delete; what he moved or typed over.
        let mut account = Account::default();
        let mut on_server = Words::new();
        let mut rest: Vec<(String, std::ops::Range<usize>)> = Vec::new();
        let mut moved: std::collections::BTreeSet<String> = Default::default();
        for step in 0..40 {
            let ctx = format!("seed {seed}, step {step}");
            let mut words = account.here(&s);
            let text = seen(&s.doc).0;
            // What reads the same elsewhere can't be picked.
            let all: Vec<String> = tokens(&text).into_iter().filter(|w| text.matches(w.as_str()).count() == 1).collect();
            match d.roll(20) {
                // The writer: types, deletes, splits a line, undoes, redoes.
                0..=2 => {
                    let paths = s.doc.para_paths(StoryRef::Body);
                    let path = paths[d.roll(paths.len())].clone();
                    let len = s.doc.para(StoryRef::Body, &path).unwrap().len();
                    let off = if d.roll(2) == 0 { len } else { 0 };
                    if d.roll(3) > 0 {
                        run(&mut s, "caret.docStart", json!({})); // else it is one step with what was typed before
                    }
                    s.sel = wordcraft_engine::Selection::caret(Pos { story: StoryRef::Body, path, off });
                    let text = if off == 0 { format!("{} ", fresh(1)) } else { format!(" {}", fresh(1)) };
                    run(&mut s, "text.insert", json!({ "text": text }));
                    account.write(&s, &words);
                    if d.roll(3) == 0 {
                        run(&mut s, "text.newParagraph", json!({}));
                        account.write(&s, &words);
                    }
                }
                3 | 4 => {
                    if all.len() > 3 {
                        let w = &all[d.roll(all.len())];
                        pick(&mut s, w);
                        run(&mut s, "text.delete", json!({}));
                        account.did(&mut words, w, "", false);
                        account.write(&s, &words);
                    }
                }
                5 => (0..=d.roll(3)).for_each(|_| _ = s.undo()),
                6 => (0..=d.roll(3)).for_each(|_| _ = s.redo()),
                // The reader, always on the newest file: comments, answers, resolves, deletes.
                7..=9 => {
                    let mut b = session(&server, "Bob");
                    b.random_comment_ids = true;
                    let here: Vec<u32> = b.doc.comments.keys().copied().collect();
                    let one = (!here.is_empty()).then(|| here[d.roll(here.len())]);
                    let says = format!("c{seed}x{step}");
                    match (d.roll(5), one) {
                        (0, Some(id)) => {
                            let new = run(&mut b, "review.reply", json!({"id": id, "text": says}))["id"].as_u64().unwrap();
                            meant.insert(new as u32, Meant { says, on: Vec::new(), parent: Some(id), resolved: false });
                        }
                        (1, Some(id)) => {
                            let value = !b.doc.comments[&id].resolved;
                            run(&mut b, "review.resolveComment", json!({"id": id, "value": value}));
                            meant.get_mut(&id).unwrap().resolved = value;
                        }
                        (2, Some(id)) => {
                            let before: Vec<u32> = here.clone();
                            run(&mut b, "review.deleteComment", json!({ "id": id }));
                            for id in before.iter().filter(|id| !b.doc.comments.contains_key(id)) {
                                deleted.push(meant.remove(id).unwrap().says);
                            }
                        }
                        _ => {
                            // A copied part of a word is found in that word first: it can't be picked.
                            let text = seen(&b.doc).0;
                            let all: Vec<String> = tokens(&text).into_iter().filter(|w| text.matches(w.as_str()).count() == 1).collect();
                            let mut w = all[d.roll(all.len())].clone();
                            // On two words now and then.
                            let next = all.iter().map(|n| format!("{w} {n}")).find(|two| seen(&b.doc).0.contains(two.as_str()));
                            if let Some(two) = next.filter(|_| d.roll(2) == 0) {
                                w = two;
                            }
                            pick(&mut b, &w);
                            let new = run(&mut b, "review.newComment", json!({ "text": says }))["id"].as_u64().unwrap();
                            said_on.insert(new as u32, w.clone());
                            meant.insert(
                                new as u32,
                                Meant { says, on: unedited(&w).split(' ').map(str::to_string).collect(), parent: None, resolved: false },
                            );
                        }
                    }
                    server = saved(&mut b);
                }
                // The writer's page saves: taken, or refused and the newer file asked for.
                10 => {
                    if server == start {
                        server = saved(&mut s);
                        start = server.clone();
                        on_server = words;
                    } else {
                        fetched = Some(server.clone());
                    }
                }
                // The writer edits a word inside, often in the step of what was typed before.
                12 => {
                    if let Some(w) = (!all.is_empty()).then(|| &all[d.roll(all.len())]) {
                        let at = 1 + d.roll(w.len() - 1);
                        // At a caret: typed over as a whole, the word would take its comment along.
                        if d.roll(2) == 0 {
                            run(&mut s, "caret.docStart", json!({}));
                        }
                        pick_part(&mut s, w, 0..at);
                        s.sel = wordcraft_engine::Selection::caret(s.sel.focus.clone());
                        run(&mut s, "text.insert", json!({"text": "X"}));
                        account.did(&mut words, w, &format!("{}X{}", &w[..at], &w[at..]), true);
                        account.write(&s, &words);
                    }
                }
                // He types over a word, or a part of it; or deletes only a part.
                15 | 16 => {
                    if let Some(w) = (all.len() > 3).then(|| &all[d.roll(all.len())]).filter(|w| w.len() >= 6) {
                        let at = 3 + d.roll(w.len() - 5);
                        let (part, other) = if d.roll(2) == 0 { (0..at, at..w.len()) } else { (at..w.len(), 0..at) };
                        match d.roll(3) {
                            0 => {
                                pick_part(&mut s, w, part.clone());
                                run(&mut s, "text.delete", json!({}));
                                let new = w[other.clone()].to_string();
                                account.did(&mut words, w, &new, false);
                                rest.push((new, 0..other.len()));
                            }
                            1 => {
                                let new = fresh(1);
                                pick(&mut s, w);
                                run(&mut s, "text.insert", json!({ "text": new }));
                                moved.extend(words.iter().filter(|(_, x)| x.now == *w).map(|(k, _)| unedited(k)).chain([unedited(w)]));
                                account.did(&mut words, w, "", true);
                                account.typed_over(&mut words, &new);
                                // What stands beside it may have been in the same comment.
                                let i = all.iter().position(|x| x == w).unwrap();
                                rest.extend(all.get(i + 1).map(|n| (n.clone(), 0..n.len())));
                            }
                            _ => {
                                let typed = fresh(1);
                                pick(&mut s, "w"); // a step of its own
                                pick_part(&mut s, w, part.clone());
                                run(&mut s, "text.insert", json!({ "text": typed }));
                                let (new, left) = if part.start == 0 {
                                    (format!("{typed}{}", &w[other]), typed.len()..typed.len() + w.len() - at)
                                } else {
                                    (format!("{}{typed}", &w[..at]), 0..at)
                                };
                                moved.extend(words.iter().filter(|(_, x)| x.now == *w).map(|(k, _)| unedited(k)).chain([unedited(w)]));
                                account.did(&mut words, w, &new, true);
                                account.typed_over(&mut words, &new);
                                rest.push((new, left));
                            }
                        }
                        account.write(&s, &words);
                    }
                }
                // Then he deletes the rest.
                17 => {
                    if let Some((w, left)) = rest.pop().filter(|(w, _)| text.matches(w.as_str()).count() == 1) {
                        pick(&mut s, &w);
                        pick_part(&mut s, &w, left.clone());
                        run(&mut s, "text.delete", json!({}));
                        let stays = format!("{}{}", &w[..left.start], &w[left.end..]);
                        // Of the word itself some is left; of what it was made from, nothing.
                        account.did(&mut words, &w, "", false);
                        if !stays.is_empty() {
                            words.get_mut(&w).unwrap().now = stays.clone();
                            account.typed_over(&mut words, &stays);
                        }
                        account.write(&s, &words);
                    }
                }
                // He moves a word to the end of another line, and may copy another one after that.
                13 => {
                    if all.len() > 3 {
                        let w = &all[d.roll(all.len())];
                        pick(&mut s, w);
                        run(&mut s, "edit.cut", json!({}));
                        let was = words.clone();
                        moved.extend(words.iter().filter(|(_, x)| x.now == *w).map(|(k, _)| unedited(k)).chain([unedited(w)]));
                        account.did(&mut words, w, "", false);
                        account.write(&s, &words);
                        let paths = s.doc.para_paths(StoryRef::Body);
                        let path = paths[d.roll(paths.len())].clone();
                        let off = s.doc.para(StoryRef::Body, &path).unwrap().len();
                        s.sel = wordcraft_engine::Selection::caret(Pos { story: StoryRef::Body, path, off });
                        run(&mut s, "text.insert", json!({"text": " "}));
                        account.write(&s, &words);
                        run(&mut s, "edit.paste", json!({}));
                        account.ops += 1;
                        for (key, x) in words.iter_mut().filter(|(k, _)| was.get(*k).map_or(*k == w, |x| x.now == *w)) {
                            x.now = w.clone();
                            x.log.push((account.ops, true, key == w));
                        }
                        account.write(&s, &words);
                        if d.roll(2) == 0 {
                            copy_one(&mut s);
                        }
                    }
                }
                // He copies a part of a word to the end of another line, and may edit the copy.
                18 => {
                    if let Some(w) = (!all.is_empty()).then(|| &all[d.roll(all.len())]).filter(|w| w.len() >= 8) {
                        pick_part(&mut s, w, 0..6 + d.roll(2));
                        run(&mut s, "edit.copy", json!({}));
                        let paths = s.doc.para_paths(StoryRef::Body);
                        let path = paths[d.roll(paths.len())].clone();
                        let off = s.doc.para(StoryRef::Body, &path).unwrap().len();
                        run(&mut s, "caret.docStart", json!({}));
                        s.sel = wordcraft_engine::Selection::caret(Pos { story: StoryRef::Body, path, off });
                        run(&mut s, "text.insert", json!({"text": " "}));
                        account.write(&s, &words);
                        run(&mut s, "edit.paste", json!({}));
                        // The word stands as it did; deleted from now on, more was done than that.
                        account.ops += 1;
                        words.entry(w.clone()).or_insert_with(|| Word { now: w.clone(), log: Vec::new(), over: Vec::new() });
                        for x in words.values_mut().filter(|x| x.now == *w) {
                            x.log.push((account.ops, true, false));
                        }
                        account.write(&s, &words);
                        if d.roll(2) == 0 {
                            run(&mut s, "text.insert", json!({"text": "X"}));
                            account.write(&s, &words);
                        }
                        if d.roll(2) == 0 {
                            rest.push((w.clone(), 0..w.len()));
                        }
                    }
                }
                // The answer is there, perhaps twice.
                _ => {
                    if let Some(newer) = fetched.take() {
                        for _ in 0..=d.roll(2) {
                            add(take_all(&mut s, &start, &newer, &said_on, &on_server, &words, &ctx));
                            start = newer.clone();
                            merges += 1;
                        }
                    }
                }
            }
            // What the reader deleted is in no step, once the page has heard of it.
            if server == start {
                for doc in states(&mut s) {
                    let said = comments(&doc);
                    assert!(!deleted.iter().any(|x| said.iter().any(|c| c.split('|').next() == Some(x))), "{ctx}: back again: {said:?}");
                }
            }
        }
        // It settles: refused, fetched, taken in, saved.
        let text = seen(&s.doc).0;
        if server != start {
            let words = account.here(&s);
            add(take_all(&mut s, &start, &server, &said_on, &on_server, &words, &format!("seed {seed}, at the end")));
            merges += 1;
        }
        let last = saved(&mut s);
        let end = open_bytes("t.docx", &last).unwrap();
        assert_eq!(seen(&end).0, text, "seed {seed}: the text is the writer's");
        let text = unedited(&text);
        for (id, m) in &meant {
            let root = {
                let mut r = *id;
                while let Some(p) = meant[&r].parent {
                    r = p;
                }
                r
            };
            // All of them: what is half moved and half deleted the editor itself takes for deleted.
            // A part of a word that was copied is left only as a word of its own, not in the one it is from.
            let stands =
                |w: &String| if w.len() < 8 { text.split(|c: char| !c.is_alphanumeric()).any(|t| t == w) } else { text.contains(w.as_str()) };
            let words_left = !meant[&root].on.is_empty() && meant[&root].on.iter().all(stands);
            let Some(c) = end.comments.get(id) else {
                assert!(!words_left, "seed {seed}: lost: {m:?}, {:?}", comments(&end));
                with_text += 1;
                continue;
            };
            let part = StoryRef::Part(c.part);
            assert_eq!((end.plain_text(part), c.resolved, c.parent, c.author.as_str()), (m.says.clone(), m.resolved, m.parent, "Bob"), "seed {seed}");
            let line = comments(&end).into_iter().find(|l| l.split('|').next() == Some(&m.says)).unwrap();
            let on = unedited(line.split('|').nth(1).unwrap());
            let on = on.as_str();
            if on == "no place" {
                unplaced += 1;
            } else if m.parent.is_none() {
                // Typed over or moved, the editor itself says what the comment is on then.
                assert!(is_on(on, &m.on.join(" "), &[]) || m.on.iter().any(|w| moved.contains(w)) || !words_left, "seed {seed}: {m:?} is on {on}");
                placed += 1;
            }
        }
        assert!(end.comments.keys().all(|id| meant.contains_key(id)), "seed {seed}: {:?}", comments(&end));
        // All the way back and forth again: the same document.
        let now = s.doc.clone();
        let depth = s.undo_depth();
        while s.undo() {}
        while s.undo_depth() < depth && s.redo() {}
        assert!(s.doc == now, "seed {seed}: undo and redo");
    }
    println!(
        "{came} new comments came in = {at_words} at their words + {no_place} reported + {deleted_text} whose text was deleted; {in_doubt} without a place might have gone, {wide} are also on a word before theirs, {after} on one after"
    );
    assert_eq!(came, at_words + no_place + deleted_text);
    assert!(wide * 50 <= at_words && in_doubt <= deleted_text, "too much doubt");
    assert!(after * 1000 <= at_words.max(1000), "on a word typed after it");
    assert!(at_words > 0 && no_place > 0 && deleted_text > 0, "the test looks at too little");
    println!("{merges} times taken in: {placed} at their words, {unplaced} without a place, {with_text} gone with their text");
    assert!(placed > rounds as i32 && merges > rounds as i32, "the test looks at too little");
}

/// Section 8 of the plan, measured by hand: 100 pages, 500 steps.
#[test]
#[ignore = "a measurement"]
fn comment_merge_how_long_it_takes() {
    let line = "This is a line of a long document, with about as many words in it as a sentence in an essay has when it is done. ".repeat(4);
    let text: Vec<String> = (0..1000).map(|i| format!("\u{2009}{i}. {line}")).collect();
    let start = file(&text.join("\n"));
    for (what, at) in [("on text that stayed", "5. "), ("on lines that were changed", "49. "), ("on words that were deleted", "49. This")] {
        let mut s = ada(&start);
        for i in 0..500 {
            replace(&mut s, &format!("\u{2009}{}. This", (i * 7) % 1000), &format!("\u{2009}{}. That", (i * 7) % 1000));
        }
        let newer = bob(&start, |s| {
            for i in 1..10 {
                comment_on(s, &format!("\u{2009}{i}{at}"), "New");
            }
        });
        let began = std::time::Instant::now();
        let taken = take_in(&mut s, &start, &newer, &[]).unwrap();
        println!(
            "test SPEED {what}: {:?} for {} steps, file {} KB, {taken:?}, {} in it",
            began.elapsed(),
            s.undo_depth(),
            start.len() / 1024,
            s.doc.comments.len()
        );
    }
    // 200 comments whose words were deleted one by one, and 300 quiet steps after that; and 200 others.
    for (what, on) in [("200 deleted", 0), ("200 not deleted", 4)] {
        let mut s = ada(&start);
        for i in 0..200 {
            replace(&mut s, &format!("\u{2009}{}. This is", i * 5), "");
        }
        for i in 0..300 {
            replace(&mut s, &format!("\u{2009}{}. This", i * 3 + 1 + usize::from((i * 3 + 1) % 5 == 0)), "Now");
        }
        let newer = bob(&start, |s| {
            (0..200).for_each(|i| _ = comment_on(s, &format!("\u{2009}{}. {}", i * 5 + on, if on == 0 { "This is" } else { "" }), "New"))
        });
        let began = std::time::Instant::now();
        let taken = take_in(&mut s, &start, &newer, &[]).unwrap();
        println!(
            "test SPEED {what}: {:?} for {} steps, {} without a place, {} in it",
            began.elapsed(),
            s.undo_depth(),
            taken.no_place.len(),
            s.doc.comments.len()
        );
        assert_eq!(s.doc.comments.len(), on * 50, "purely deleted: gone; else there");
    }
}
