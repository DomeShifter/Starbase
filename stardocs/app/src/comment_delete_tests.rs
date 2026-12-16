//! Card 359: deleting ALL the text a comment is on deletes the comment and its replies; Undo
//! brings text and comment back, Redo takes them away again; deleting part of the text leaves
//! the comment on what is left. Run against WordCraft's real session (no window needed).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use serde_json::{Value, json};
use wordcraft_doc::para::InlineObject;
use wordcraft_doc::{Document, StoryRef};
use wordcraft_engine::Session;

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn comment_on(s: &mut Session, text: &str, note: &str) -> u32 {
    run(s, "select.text", json!({"text": text}));
    u32::try_from(run(s, "review.newComment", json!({"text": note}))["id"].as_u64().unwrap()).unwrap()
}

/// "one two three four" with comments on "two" (and a reply to it) and on "four".
fn doc() -> (Session, u32, u32, u32) {
    let mut s = Session::new(Document::from_text("one two three four"));
    s.view.proofing = false;
    let two = comment_on(&mut s, "two", "about two");
    let reply = u32::try_from(run(&mut s, "review.reply", json!({"id": two, "text": "a reply"}))["id"].as_u64().unwrap()).unwrap();
    let four = comment_on(&mut s, "four", "about four");
    (s, two, reply, four)
}

/// The body text with the comment marks left out.
fn text(s: &Session) -> String {
    s.doc
        .para_paths(StoryRef::Body)
        .iter()
        .map(|p| s.doc.para(StoryRef::Body, p).unwrap().text.replace('\u{FFFC}', ""))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The text a comment's range holds, `None` when it has no (or half a) range.
fn range(s: &Session, id: u32) -> Option<String> {
    for p in s.doc.para_paths(StoryRef::Body) {
        let para = s.doc.para(StoryRef::Body, &p).unwrap();
        let (mut start, mut end) = (None, None);
        for (off, o) in para.objects_with_offsets() {
            match o {
                InlineObject::CommentStart { id: x } if *x == id => start = Some(off),
                InlineObject::CommentEnd { id: x } if *x == id => end = Some(off),
                _ => {}
            }
        }
        if let (Some(a), Some(b)) = (start, end) {
            return Some(para.text[a..b].replace('\u{FFFC}', ""));
        }
    }
    None
}

/// Selects visible characters `a..b` of the first paragraph, comment marks not counted (a search
/// can't match across a mark): a mark at the edge is inside the selection when `b` is past it.
fn select_visible(s: &mut Session, a: usize, b: usize) {
    let path = s.doc.para_paths(StoryRef::Body)[0].clone();
    let t = s.doc.para(StoryRef::Body, &path).unwrap().text.clone();
    let off = |k: usize| t.char_indices().filter(|(_, c)| *c != '\u{FFFC}').nth(k).map_or(t.len(), |(i, _)| i);
    let pos = |o: usize| wordcraft_doc::Pos { story: StoryRef::Body, path: path.clone(), off: o };
    s.sel = wordcraft_engine::Selection { anchor: pos(off(a)), focus: pos(off(b)) };
}

fn ids(s: &Session) -> Vec<u32> {
    s.doc.comments.keys().copied().collect()
}

/// Every comment mark in the body, as (comment id, is the start).
fn marks(s: &Session) -> Vec<(u32, bool)> {
    let mut out = Vec::new();
    for p in s.doc.para_paths(StoryRef::Body) {
        for (_, o) in s.doc.para(StoryRef::Body, &p).unwrap().objects_with_offsets() {
            match o {
                InlineObject::CommentStart { id } => out.push((*id, true)),
                InlineObject::CommentEnd { id } => out.push((*id, false)),
                _ => {}
            }
        }
    }
    out
}

#[test]
fn deleting_all_of_a_comments_text_deletes_the_comment_and_its_replies() {
    let (mut s, two, reply, four) = doc();
    assert_eq!(range(&s, two).as_deref(), Some("two"));
    let parts: Vec<u32> = [two, reply].iter().map(|k| s.doc.comments[k].part).collect();
    run(&mut s, "select.text", json!({"text": "two"}));
    run(&mut s, "text.delete", json!({}));
    assert_eq!(text(&s), "one  three four");
    assert_eq!(ids(&s), vec![four], "the comment and its reply are gone, the other stays");
    assert!(parts.iter().all(|p| !s.doc.parts.contains_key(p)), "their text is gone too");
    assert_eq!(marks(&s), vec![(four, true), (four, false)], "no mark is left for the deleted comment");
    assert_eq!(range(&s, four).as_deref(), Some("four"), "the other comment is unaffected");
}

#[test]
fn undo_brings_the_text_the_comment_and_its_replies_back_and_redo_deletes_them_again() {
    let (mut s, two, reply, four) = doc();
    let before = (text(&s), ids(&s), marks(&s));
    run(&mut s, "select.text", json!({"text": "two"}));
    run(&mut s, "text.delete", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!((text(&s), ids(&s), marks(&s)), before, "exactly as before");
    assert_eq!(range(&s, two).as_deref(), Some("two"), "back on the same text");
    assert_eq!(s.doc.comments[&reply].parent, Some(two), "the reply is back under it");
    assert_eq!(s.doc.comments[&two].author, s.doc.comments[&four].author, "the same author");
    assert_eq!(s.doc.plain_text(StoryRef::Part(s.doc.comments[&two].part)), "about two", "and the same text");
    assert_eq!(s.doc.plain_text(StoryRef::Part(s.doc.comments[&reply].part)), "a reply");
    assert_eq!(range(&s, four).as_deref(), Some("four"));
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(ids(&s), vec![four]);
    assert_eq!(text(&s), "one  three four");
}

#[test]
fn deleting_part_of_the_text_leaves_the_comment_on_what_is_left() {
    let (mut s, two, reply, _) = doc();
    run(&mut s, "select.text", json!({"text": "tw"}));
    run(&mut s, "text.delete", json!({}));
    assert_eq!(text(&s), "one o three four");
    assert_eq!(range(&s, two).as_deref(), Some("o"));
    assert!(ids(&s).contains(&reply));
    // The other end too.
    let (mut s, two, _, _) = doc();
    run(&mut s, "select.text", json!({"text": "wo"}));
    run(&mut s, "text.delete", json!({}));
    assert_eq!(range(&s, two).as_deref(), Some("t"));
}

#[test]
fn a_selection_that_takes_one_end_of_the_comment_with_it_leaves_it_on_the_rest() {
    // "one t" takes the comment's start mark and its first letter.
    let (mut s, two, _, _) = doc();
    select_visible(&mut s, 0, 5);
    run(&mut s, "text.delete", json!({}));
    assert_eq!(range(&s, two).as_deref(), Some("wo"), "the comment is on what is left, not moved");
    // "o three" takes the comment's last letter, its end mark and the text after it.
    let (mut s, two, _, four) = doc();
    select_visible(&mut s, 6, 13);
    run(&mut s, "text.delete", json!({}));
    assert_eq!(range(&s, two).as_deref(), Some("tw"));
    assert_eq!(range(&s, four).as_deref(), Some("four"));
}

#[test]
fn a_selection_that_covers_the_whole_comment_takes_it_and_its_replies_away() {
    let (mut s, _, _, four) = doc();
    select_visible(&mut s, 0, 13);
    run(&mut s, "text.delete", json!({}));
    assert_eq!(text(&s), " four");
    assert_eq!(ids(&s), vec![four]);
    assert_eq!(marks(&s), vec![(four, true), (four, false)]);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(text(&s), "one two three four");
    assert_eq!(ids(&s).len(), 3);
}

#[test]
fn the_caret_stays_where_the_text_was_and_typing_goes_there() {
    let (mut s, _, _, four) = doc();
    run(&mut s, "select.text", json!({"text": "two"}));
    run(&mut s, "text.delete", json!({}));
    run(&mut s, "text.insert", json!({"text": "2"}));
    assert_eq!(text(&s), "one 2 three four");
    assert_eq!(range(&s, four).as_deref(), Some("four"));
}

#[test]
fn backspace_over_a_comments_only_letter_deletes_it_and_typing_over_it_does_too() {
    let mut s = Session::new(Document::from_text("a b c"));
    s.view.proofing = false;
    let b = comment_on(&mut s, "b", "just b");
    run(&mut s, "select.text", json!({"text": "b"}));
    run(&mut s, "text.insert", json!({"text": "X"}));
    assert!(!ids(&s).contains(&b), "typing over all of the text replaces the comment's text: it goes");
    assert_eq!(text(&s), "a X c");
    run(&mut s, "edit.undo", json!({}));
    assert!(ids(&s).contains(&b));
    assert_eq!(range(&s, b).as_deref(), Some("b"));
}

#[test]
fn a_comment_with_no_text_before_stays_when_something_else_is_deleted() {
    let mut s = Session::new(Document::from_text("one two"));
    s.view.proofing = false;
    run(&mut s, "caret.docStart", json!({}));
    let empty = u32::try_from(run(&mut s, "review.newComment", json!({"text": "here"}))["id"].as_u64().unwrap()).unwrap();
    assert_eq!(range(&s, empty).as_deref(), Some("one"), "a caret comment takes the word at it");
    run(&mut s, "select.text", json!({"text": "two"}));
    run(&mut s, "text.delete", json!({}));
    assert!(ids(&s).contains(&empty), "a deletion elsewhere never touches it");
}

#[test]
fn cut_deletes_a_fully_cut_comment_like_delete_does() {
    let (mut s, _, _, four) = doc();
    run(&mut s, "select.text", json!({"text": "two"}));
    let _ = s.run("edit.cut", &json!({}));
    assert_eq!(ids(&s), vec![four]);
}

// James 16 Dec: Cut + Paste moves the comment with its text (same document only); Delete deletes it.

#[test]
fn cut_and_paste_moves_the_comment_and_its_reply_with_the_text() {
    let (mut s, two, reply, four) = doc();
    run(&mut s, "select.text", json!({"text": "two"}));
    run(&mut s, "edit.cut", json!({}));
    assert_eq!(ids(&s), vec![four], "cut takes the comment out with the text");
    run(&mut s, "select.text", json!({"text": "four"}));
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "edit.paste", json!({}));
    assert_eq!(text(&s), "one  three fourtwo");
    assert_eq!(range(&s, two).as_deref(), Some("two"), "the comment is on the pasted text, with its own id");
    assert_eq!(s.doc.comments[&reply].parent, Some(two), "its reply came too");
    assert_eq!(s.doc.plain_text(StoryRef::Part(s.doc.comments[&two].part)), "about two");
    assert_eq!(s.doc.plain_text(StoryRef::Part(s.doc.comments[&reply].part)), "a reply");
    assert_eq!(range(&s, four).as_deref(), Some("four"));
}

#[test]
fn undo_of_the_paste_takes_text_and_comment_away_in_one_step() {
    let (mut s, two, reply, four) = doc();
    run(&mut s, "select.text", json!({"text": "two"}));
    run(&mut s, "edit.cut", json!({}));
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "edit.paste", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(text(&s), "one  three four");
    assert_eq!(ids(&s), vec![four], "one Undo takes the pasted text and its comments away");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(text(&s), "one two three four", "the next Undo brings the cut back");
    assert_eq!(ids(&s).len(), 3);
    assert_eq!(range(&s, two).as_deref(), Some("two"));
    assert_eq!(s.doc.comments[&reply].parent, Some(two));
}

#[test]
fn a_second_paste_of_the_same_cut_carries_no_comment() {
    let (mut s, _, _, four) = doc();
    run(&mut s, "select.text", json!({"text": "two"}));
    run(&mut s, "edit.cut", json!({}));
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "edit.paste", json!({}));
    let n = ids(&s).len();
    run(&mut s, "edit.paste", json!({}));
    assert_eq!(text(&s), "one  three fourtwotwo");
    assert_eq!(ids(&s).len(), n, "no comment was added by the second paste");
    assert!(ids(&s).contains(&four));
    assert_eq!(marks(&s).len(), 2 * (n - 1), "a mark pair for each comment but the reply");
}

#[test]
fn paste_into_another_document_is_text_only() {
    let (mut s, _, _, _) = doc();
    run(&mut s, "select.text", json!({"text": "two"}));
    run(&mut s, "edit.cut", json!({}));
    // A second document in the same window: the clipboard is shared, the comment is not.
    run(&mut s, "file.new", json!({}));
    s.view.proofing = false;
    run(&mut s, "text.insert", json!({"text": "elsewhere"}));
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "edit.paste", json!({}));
    assert_eq!(text(&s), "elsewheretwo");
    assert!(s.doc.comments.is_empty(), "nothing of the comment leaks into the other document");
    assert!(marks(&s).is_empty());
}

#[test]
fn delete_not_cut_still_deletes_the_comment_for_good() {
    let (mut s, _, _, four) = doc();
    run(&mut s, "select.text", json!({"text": "two"}));
    run(&mut s, "text.delete", json!({}));
    run(&mut s, "caret.docEnd", json!({}));
    let _ = s.run("edit.paste", &json!({}));
    assert_eq!(ids(&s), vec![four]);
}

#[test]
fn cutting_one_of_two_identical_comments_and_pasting_loses_neither() {
    // .docx dates are rounded to the minute: two comments by one person with the same words look alike.
    let mut s = Session::new(Document::from_text("one two three four"));
    s.view.proofing = false;
    let a = comment_on(&mut s, "two", "ok");
    let ra = u32::try_from(run(&mut s, "review.reply", json!({"id": a, "text": "re a"}))["id"].as_u64().unwrap()).unwrap();
    let b = comment_on(&mut s, "four", "ok");
    let rb = u32::try_from(run(&mut s, "review.reply", json!({"id": b, "text": "re b"}))["id"].as_u64().unwrap()).unwrap();
    let (author, date, utc) = (s.doc.comments[&a].author.clone(), s.doc.comments[&a].date.clone(), s.doc.comments[&a].date_utc.clone());
    for k in [b, ra, rb] {
        let c = s.doc.comments.get_mut(&k).unwrap();
        (c.author, c.date, c.date_utc) = (author.clone(), date.clone(), utc.clone());
    }
    run(&mut s, "select.text", json!({"text": "two"}));
    run(&mut s, "edit.cut", json!({}));
    assert_eq!(ids(&s).len(), 2, "the cut one and its reply went");
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "edit.paste", json!({}));
    assert_eq!(ids(&s).len(), 4, "both comments and both replies are there: {:?}", ids(&s));
    let texts: Vec<String> = ids(&s).iter().map(|k| s.doc.plain_text(StoryRef::Part(s.doc.comments[k].part))).collect();
    assert_eq!(texts.iter().filter(|t| *t == "ok").count(), 2);
    assert!(texts.contains(&"re a".to_string()) && texts.contains(&"re b".to_string()));
    assert_eq!(range(&s, b).as_deref(), Some("four"));
}
