//! Card 495, slice 1b2: when a refused save is joined with the newer file, and that nothing is lost by it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;
use starbase_design::save::Reply;
use wordcraft_engine::Session;
use wordcraft_engine::doc::{Document, StoryRef};
use wordcraft_engine::io::open_bytes;

use super::*;
use crate::comment_merge::Gone;
use crate::comments_only::tests::{comment_on, saved, session};
use crate::saves::{Answer, Saves};

const LIVE: Page = Page::Live;

fn file(text: &str) -> Vec<u8> {
    saved(&mut Session::new(Document::from_text(text)))
}

fn save(base: &str, bytes: &[u8]) -> Save {
    Save { bytes: bytes.to_vec(), base: base.into(), made: Default::default() }
}

fn newer(save: Save, version: &str, bytes: &[u8]) -> Newer {
    Newer { save, version: version.into(), folder: "f".into(), bytes: bytes.to_vec() }
}

fn bob(file: &[u8], f: impl FnOnce(&mut Session)) -> Vec<u8> {
    let mut s = session(file, "Bob");
    s.random_comment_ids = true;
    f(&mut s);
    saved(&mut s)
}

fn body(doc: &Document) -> String {
    doc.plain_text(StoryRef::Body).replace('\u{FFFC}', "")
}

fn said(doc: &Document) -> Vec<String> {
    let mut all: Vec<String> = doc.comments.values().map(|c| doc.plain_text(StoryRef::Part(c.part))).collect();
    all.sort();
    all
}

/// Every comment by its number: what it says, and whether it is resolved.
type Notes = BTreeMap<u32, (String, bool)>;

fn notes(doc: &Document) -> Notes {
    doc.comments.iter().map(|(id, c)| (*id, (doc.plain_text(StoryRef::Part(c.part)), c.resolved))).collect()
}

fn opened(bytes: &[u8]) -> Document {
    open_bytes("t.docx", bytes).unwrap()
}

/// Types ` word` at the end of the document, as a step of its own.
fn write(s: &mut Session, word: &str) {
    s.run("caret.docStart", &json!({})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("text.insert", &json!({ "text": format!(" {word}") })).unwrap();
}

#[test]
fn joining_what_becomes_of_a_refused_save() {
    let older = |restored| Page::Older { restored };
    let returning = |restored| Page::Returning { restored };
    let rows = [
        (LIVE, "v1", Refused::Read),
        (LIVE, "v0", Refused::Copy),
        (LIVE, "", Refused::Copy),
        (older(false), "v1", Refused::Later),
        (returning(false), "v1", Refused::Later),
        (older(false), "v0", Refused::Copy),
        (older(true), "v1", Refused::Copy),
        (returning(true), "v1", Refused::Copy),
        (Page::NotOpened, "v1", Refused::Copy),
    ];
    let mut j = Joins::default();
    assert_eq!(j.refused(&save("v1", b""), LIVE), Refused::Copy, "nothing was read yet");
    assert_eq!(j.refused(&save("", b""), LIVE), Refused::Copy);
    j.read("", b"a".to_vec());
    assert_eq!(j.refused(&save("", b""), LIVE), Refused::Copy, "a file without a version");
    j.read("v1", b"a".to_vec());
    for (page, base, wanted) in rows {
        assert_eq!(j.refused(&save(base, b"b"), page), wanted, "{page:?}, made on {base:?}");
    }
    j.stored("v2", b"b".to_vec());
    assert_eq!(j.refused(&save("v2", b"c"), LIVE), Refused::Read);
    assert_eq!(j.refused(&save("v1", b"c"), LIVE), Refused::Copy, "made on what the page doesn't know any more");
    j.forget();
    assert_eq!(j.refused(&save("v2", b"c"), LIVE), Refused::Copy);
}

/// At a pause, else after a while; never while a button is down or a word is composed.
#[test]
fn joining_waits_for_a_pause() {
    let hands = |last_work, busy| Hands { last_work, busy };
    let mut j = Joins::default();
    assert_eq!(j.turn(LIVE, true, hands(0.0, false), 100.0), Turn::Nothing);
    j.came(newer(save("v1", b"b"), "v2", b"c"), 100.0);
    let rows = [
        (hands(99.9, false), 100.0, Turn::Wait),
        (hands(99.0, false), 100.0, Turn::PutIn),
        (hands(105.0, false), 105.5, Turn::Wait),
        (hands(109.9, false), 109.9, Turn::Wait),
        (hands(110.0, false), 110.0, Turn::PutIn),
        (hands(100.0, true), 105.0, Turn::Wait),
        (hands(100.0, true), 500.0, Turn::Wait),
    ];
    for (hands, now, wanted) in rows {
        assert_eq!(j.turn(LIVE, true, hands, now), wanted, "{hands:?} at {now}");
    }
    let idle = hands(0.0, false);
    assert_eq!(j.turn(LIVE, false, idle, 500.0), Turn::GiveBack, "the document may not be changed");
    for page in [Page::Older { restored: false }, Page::Returning { restored: true }, Page::NotOpened] {
        assert_eq!(j.turn(page, true, idle, 500.0), Turn::GiveBack, "{page:?}");
    }
    assert!(j.take().is_some() && j.take().is_none());
    assert_eq!(j.turn(LIVE, true, idle, 500.0), Turn::Nothing, "once");
}

/// Two joins one after the other: the second is compared with the file the first one took in.
#[test]
fn joining_again_and_again_then_a_copy() {
    let start = file("One two three");
    let mut s = session(&start, "Ada");
    s.random_comment_ids = true;
    let mut j = Joins::default();
    j.read("v0", start.clone());
    write(&mut s, "mine");
    let mut server = start;
    for i in 0..ROUNDS {
        let refused = save(&format!("v{i}"), &saved(&mut s));
        assert_eq!(j.refused(&refused, LIVE), Refused::Read, "{i}");
        server = bob(&server, |b| _ = comment_on(b, "two", &format!("c{i}")));
        let taken = j.put_in(&mut s, &newer(refused, &format!("v{}", i + 1), &server), &[]);
        assert_eq!(taken, Ok(Taken::default()), "{i}");
    }
    assert_eq!(said(&s.doc).len(), ROUNDS as usize);
    let at = format!("v{ROUNDS}");
    assert_eq!(j.refused(&save(&at, b""), LIVE), Refused::Copy, "not for ever");
    j.stored(&at, saved(&mut s));
    assert_eq!(j.refused(&save(&at, b""), LIVE), Refused::Read, "its own save got through: from the start");
}

/// The save got through, its answer didn't, and somebody commented on that.
#[test]
fn joining_after_a_lost_answer() {
    let start = file("One two three");
    let mut s = session(&start, "Ada");
    let mut j = Joins::default();
    j.read("v1", start);
    write(&mut s, "mine");
    let sent = save("v1", &saved(&mut s));
    j.heard(&sent, &no_answer());
    let server = bob(&sent.bytes, |b| _ = comment_on(b, "two", "New"));
    write(&mut s, "more");
    assert_eq!(j.put_in(&mut s, &newer(sent, "v3", &server), &[]), Ok(Taken::default()));
    assert_eq!((body(&s.doc).trim(), said(&s.doc)), ("One two three mine more", vec!["New".to_string()]));
}

/// Somebody changed the text: nothing moves, and the page still knows the file it was made on.
#[test]
fn joining_refuses_other_changes() {
    let start = file("One two three");
    let mut s = session(&start, "Ada");
    let mut j = Joins::default();
    j.read("v1", start.clone());
    write(&mut s, "mine");
    let theirs = bob(&start, |b| write(b, "theirs"));
    let (doc, sent) = (s.doc.clone(), save("v1", &saved(&mut s)));
    assert!(j.put_in(&mut s, &newer(sent, "v2", &theirs), &[]).is_err());
    assert_eq!(body(&s.doc), body(&doc));
    assert_eq!(j.refused(&save("v2", b""), LIVE), Refused::Copy, "never over their words");
    assert_eq!(j.refused(&save("v1", b""), LIVE), Refused::Read);
}

#[test]
fn joining_says_what_cannot_be_seen() {
    let start = file("One two three");
    let doc = opened(&bob(&start, |b| {
        comment_on(b, "two", "A");
        comment_on(b, "three", "B");
    }));
    let ids: Vec<u32> = doc.comments.keys().copied().collect();
    let gone = |author: &str, comes_back| Gone { author: author.into(), comes_back };
    let no_place = "Bob's comment: its place in the text couldn't be found. It stays in the Comments panel.";
    let rows = [
        (vec![], vec![], None),
        (vec![], vec![gone("Bob Lee (bob)", true)], Some("Bob Lee's comment went with the text you deleted. Undo brings both back.".to_string())),
        (vec![], vec![gone("", false)], Some("A comment went with the text you deleted.".into())),
        (vec![], vec![gone("Bob", true); 2], Some("2 comments went with the text you deleted. Undo brings them back.".into())),
        (vec![], vec![gone("Bob", true), gone("Bob", false)], Some("2 comments went with the text you deleted.".into())),
        (ids[..1].to_vec(), vec![], Some(no_place.into())),
        (ids[..1].to_vec(), vec![gone("Bob", false)], Some(format!("Bob's comment went with the text you deleted. {no_place}"))),
        (ids, vec![], Some("2 comments: their places in the text couldn't be found. They stay in the Comments panel.".into())),
    ];
    for (no_place, gone, wanted) in rows {
        assert_eq!(words(&Taken { no_place, gone }, &doc), wanted);
    }
}

/// What the page saves by itself is what File > Save would, comments and all.
#[test]
fn joining_saves_the_page_as_it_is() {
    let start = file("One two three");
    let mut s = session(&bob(&start, |b| _ = comment_on(b, "two", "New")), "Ada");
    write(&mut s, "mine");
    s.dirty = true;
    let doc = opened(&page_bytes(&mut s, "t.docx").unwrap());
    assert_eq!((body(&doc), said(&doc)), (body(&s.doc), said(&s.doc)));
    assert!(s.dirty, "what is still being typed elsewhere is saved in its own time");
}

/// A page in the background draws nothing: the save waits there only when this browser has its words.
#[test]
fn joining_waits_only_with_the_words_kept_or_the_page_shown() {
    let rows = [(true, true, true), (true, false, true), (false, false, true), (false, true, false)];
    for (kept, hidden, wanted) in rows {
        assert_eq!(may_wait(kept, hidden), wanted, "kept: {kept}, hidden: {hidden}");
    }
}

/// Without a version nothing could be saved over it; and what somebody else is given isn't this page's.
#[test]
fn joining_uses_only_an_answer_that_is_for_this_page() {
    let some = |s: &str| Some(s.to_string());
    assert_eq!(version_of(some("v2"), None), Ok("v2".into()));
    assert!(version_of(some(""), None).is_err());
    assert!(version_of(None, None).is_err());
    assert_eq!(version_of(some("v2"), some("Bob is signed in now")), Err("Bob is signed in now".into()));
}

/// The comments are in, but the page can't be written: her refused save is still there, and tried again.
#[test]
fn joining_keeps_the_save_when_the_page_cannot_be_written() {
    for waiting in [false, true] {
        let mut saves = Saves::default();
        let sent = saves.queue(save("v1", b"mine")).unwrap();
        if waiting {
            assert_eq!(saves.queue(save("v1", b"mine and more")), None);
        }
        let next = saves.answered(sent, joined(&Err("too large".into())), 100.0);
        let left = next.as_ref().or(saves.kept()).map(|s| s.bytes.clone());
        assert_eq!(left.as_deref(), Some(if waiting { &b"mine and more"[..] } else { b"mine" }));
        assert!(saves.unsaved());
        // And with the page written, only that is sent.
        let mut saves = Saves::default();
        let sent = saves.queue(save("v1", b"mine")).unwrap();
        saves.queue(save("v1", b"mine and more"));
        assert_eq!(saves.answered(sent, joined(&Ok(b"all".to_vec())), 100.0), None);
        assert!(!saves.unsaved());
    }
}

/// The save that is tried again after that, on a version the page has left: a copy, never over the file.
#[test]
fn joining_a_save_of_before_becomes_a_copy() {
    let start = file("One two three");
    let mut s = session(&start, "Ada");
    let mut j = Joins::default();
    j.read("v1", start.clone());
    write(&mut s, "mine");
    let sent = save("v1", &saved(&mut s));
    let server = bob(&start, |b| _ = comment_on(b, "two", "New"));
    j.put_in(&mut s, &newer(sent.clone(), "v2", &server), &[]).unwrap();
    assert_eq!(j.refused(&sent, LIVE), Refused::Copy);
    assert_eq!(j.refused(&save("v2", b""), LIVE), Refused::Read, "what the page saves from now on");
}

/// His second comment comes after her page was saved with his first.
#[test]
fn joining_a_second_comment_after_her_save() {
    let start = file("One two three");
    let mut s = session(&start, "Ada");
    let mut j = Joins::default();
    j.read("v1", start.clone());
    write(&mut s, "mine");
    let server = bob(&start, |b| _ = comment_on(b, "two", "First"));
    let sent = save("v1", &saved(&mut s));
    j.put_in(&mut s, &newer(sent, "v2", &server), &[]).unwrap();
    let hers = page_bytes(&mut s, "t.docx").unwrap();
    j.stored("v3", hers.clone());
    let server = bob(&hers, |b| _ = comment_on(b, "three", "Second"));
    write(&mut s, "more");
    let sent = save("v3", &saved(&mut s));
    assert_eq!(j.refused(&sent, LIVE), Refused::Read);
    assert_eq!(j.put_in(&mut s, &newer(sent, "v4", &server), &[]), Ok(Taken::default()));
    let end = opened(&page_bytes(&mut s, "t.docx").unwrap());
    assert_eq!((body(&end).trim(), said(&end)), ("One two three mine more", vec!["First".to_string(), "Second".into()]));
}

/// One person with the document in two tabs: comments in one, writing in the other. A comment of this tab
/// that isn't saved yet stays too.
#[test]
fn joining_two_tabs_of_one_person() {
    let start = file("One two three");
    let tab = |f: &dyn Fn(&mut Session)| {
        let mut s = session(&start, "Ada");
        s.random_comment_ids = true;
        f(&mut s);
        s
    };
    let mut other = tab(&|s| _ = comment_on(s, "two", "Other tab"));
    let server = saved(&mut other);
    let mut s = tab(&|s| {
        write(s, "mine");
        comment_on(s, "three", "This tab");
    });
    let mut j = Joins::default();
    j.read("v1", start.clone());
    let sent = save("v1", &saved(&mut s));
    assert_eq!(j.put_in(&mut s, &newer(sent, "v2", &server), &[]), Ok(Taken::default()));
    assert_eq!((body(&s.doc).trim(), said(&s.doc)), ("One two three mine", vec!["Other tab".to_string(), "This tab".into()]));
}

/// The same comment is reworded in two tabs, and nothing else is changed: the save that was refused looks like the file
/// without the other one's change, but nobody built on it. Neither side's words may go.
#[test]
fn joining_never_takes_the_refused_save_for_the_file() {
    let start = file("One two three");
    let start = bob(&start, |b| _ = comment_on(b, "two", "Old"));
    let reword = |s: &mut Session, text: &str| {
        let id = *s.doc.comments.keys().next().unwrap();
        s.run("review.editComment", &json!({ "id": id, "text": text })).unwrap();
    };
    let theirs = bob(&start, |b| reword(b, "Theirs"));
    let mut s = session(&start, "Ada");
    let mut j = Joins::default();
    j.read("v1", start);
    reword(&mut s, "Mine");
    let sent = save("v1", &saved(&mut s));
    assert!(j.put_in(&mut s, &newer(sent, "v2", &theirs), &[]).is_err());
    assert_eq!(said(&s.doc), ["Mine"]);
    assert_eq!(j.refused(&save("v2", b""), LIVE), Refused::Copy, "never over their words");
}

/// Only a comment was saved, the answer to that was lost, and then somebody commented on it.
#[test]
fn joining_after_a_lost_answer_about_a_comment() {
    let start = file("One two three");
    let mut s = session(&start, "Ada");
    s.random_comment_ids = true;
    let mut j = Joins::default();
    j.read("v1", start);
    comment_on(&mut s, "two", "Mine");
    let sent = save("v1", &saved(&mut s));
    j.heard(&sent, &no_answer());
    let server = bob(&sent.bytes, |b| _ = comment_on(b, "three", "New"));
    write(&mut s, "more");
    assert_eq!(j.put_in(&mut s, &newer(sent, "v3", &server), &[]), Ok(Taken::default()));
    assert_eq!((body(&s.doc).trim(), said(&s.doc)), ("One two three more", vec!["Mine".to_string(), "New".into()]));
}

/// A file with a password isn't read here: a copy, as ever, and the page is as it was.
#[test]
fn joining_leaves_a_file_with_a_password_alone() {
    let mut s = Session::new(Document::from_text("One two three"));
    s.password = Some(wordcraft_engine::Password::new("secret"));
    let start = page_bytes(&mut s, "t.docx").unwrap();
    let mut theirs = Session::new(Document::from_text("One two three"));
    theirs.password = s.password.clone();
    comment_on(&mut theirs, "two", "New");
    let server = page_bytes(&mut theirs, "t.docx").unwrap();
    let mut j = Joins::default();
    j.read("v1", start);
    write(&mut s, "mine");
    let sent = save("v1", &page_bytes(&mut s, "t.docx").unwrap());
    assert!(j.put_in(&mut s, &newer(sent, "v2", &server), &[]).is_err());
    assert_eq!((body(&s.doc).trim(), said(&s.doc).len()), ("One two three mine", 0));
    assert_eq!(j.refused(&save("v2", b""), LIVE), Refused::Copy, "never over their file");
}

/// Card 542: what this browser keeps of a file with a password can't be read there without it.
#[test]
fn the_kept_copy_of_a_file_with_a_password_is_locked() {
    for password in [None, Some("secret")] {
        let mut s = Session::new(Document::from_text("One two three"));
        s.password = password.map(wordcraft_engine::Password::new);
        write(&mut s, "mine");
        let bytes = page_bytes(&mut s, "t.docx").unwrap();
        let kept = starbase_design::save::Unsent { at: 1.0, version: "v1".into(), name: "t.docx".into(), bytes, comments_only: false };
        let back = starbase_design::save::Unsent::parse(&kept.to_text()).unwrap();
        let read = open_bytes("t.docx", &back.bytes).ok().map(|d| body(&d).trim().to_string());
        assert_eq!(read, password.is_none().then(|| "One two three mine".to_string()), "{password:?}");
    }
}

/// The file with one part changed.
fn with_part(bytes: &[u8], name: &str, change: impl Fn(&str) -> String) -> Vec<u8> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let names: Vec<String> = zip.file_names().map(str::to_string).collect();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for n in names {
        let mut part = Vec::new();
        std::io::Read::read_to_end(&mut zip.by_name(&n).unwrap(), &mut part).unwrap();
        if n == name {
            let new = change(std::str::from_utf8(&part).unwrap());
            assert_ne!(new.as_bytes(), part, "control: {name} is changed");
            part = new.into_bytes();
        }
        out.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut out, &part).unwrap();
    }
    out.finish().unwrap().into_inner()
}

/// Every part of the file by name. The time of saving is left out: two saves can be a second apart.
fn parts(bytes: &[u8]) -> BTreeMap<String, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let names: Vec<String> = zip.file_names().map(str::to_string).collect();
    let read = |name: String| {
        let mut part = Vec::new();
        std::io::Read::read_to_end(&mut zip.by_name(&name).unwrap(), &mut part).unwrap();
        let mut part = String::from_utf8(part).unwrap();
        if name == "docProps/core.xml" {
            let at = part.find("<dcterms:modified").unwrap();
            let end = at + part[at..].find("</dcterms:modified>").unwrap();
            part.replace_range(at..end, "");
        }
        (name, part)
    };
    names.into_iter().map(read).collect()
}

/// Every part is byte for byte what the editor's own Save hands to the page: an empty header just made and
/// a comment.
#[test]
fn joining_writes_what_file_save_writes() {
    let start = bob(&file("One two three"), |b| _ = comment_on(b, "two", "New"));
    let page = || {
        let mut s = session(&start, "Ada");
        s.run("insert.createHeader", &json!({})).unwrap();
        s
    };
    let ours = parts(&page_bytes(&mut page(), "t.docx").unwrap());
    let mut app = wordcraft_ui_egui::WordApp::new(page(), Default::default());
    let got = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let to = got.clone();
    app.services.download = Some(Box::new(|_: &str, _: &[u8]| Ok(())));
    app.services.host_save = Some(Box::new(move |_: &str, bytes: &[u8], _: bool| {
        *to.borrow_mut() = bytes.to_vec();
        Ok(())
    }));
    app.run("file.save", json!({})).unwrap();
    let theirs = parts(&got.borrow());
    assert_eq!(ours.keys().collect::<Vec<_>>(), theirs.keys().collect::<Vec<_>>());
    assert!(ours.keys().any(|n| n.contains("header")) && ours.contains_key("word/comments.xml"), "{:?}", ours.keys());
    for (name, part) in &ours {
        assert_eq!(Some(part), theirs.get(name), "{name}");
    }
}

/// The request got no answer: nobody knows whether the server has it.
fn no_answer() -> Result<u16, String> {
    Err("no connection".into())
}

fn first_id(s: &Session) -> u32 {
    *s.doc.comments.keys().next().unwrap()
}

fn edit(s: &mut Session, id: u32, text: &str) {
    s.run("review.editComment", &json!({ "id": id, "text": text })).unwrap();
}

/// Her save A is stored and its answer lost; Bob comments; then another save W of hers is refused. W and the file
/// differ in comments only, but nobody built on W: taken for the file, what she did since would count as undone there.
/// `before`: also a comment of hers in the file from the start.
fn after_a_lost_one(before: bool, a: impl Fn(&mut Session), then: impl Fn(&mut Session)) {
    for with_bob in [true, false] {
        let mut start = file("One two three");
        if before {
            start = saved(&mut {
                let mut s = session(&start, "Ada");
                comment_on(&mut s, "One", "Hers");
                s
            });
        }
        let mut s = session(&start, "Ada");
        s.random_comment_ids = true;
        let mut j = Joins::default();
        j.read("v1", start);
        a(&mut s);
        let lost = save("v1", &saved(&mut s));
        j.heard(&lost, &no_answer());
        let server = if with_bob { bob(&lost.bytes, |b| _ = comment_on(b, "three", "New")) } else { lost.bytes.clone() };
        then(&mut s);
        let sent = save("v1", &saved(&mut s));
        let page = (body(&s.doc), said(&s.doc));
        assert_eq!(j.refused(&sent, LIVE), Refused::Read);
        assert!(j.put_in(&mut s, &newer(sent, "v3", &server), &[]).is_err(), "Bob: {with_bob}: a copy, as nobody knows");
        assert_eq!((body(&s.doc), said(&s.doc)), page, "Bob: {with_bob}");
        assert_eq!(j.refused(&save("v3", b""), LIVE), Refused::Copy);
    }
}

#[test]
fn joining_a_comment_added_after_a_lost_answer() {
    after_a_lost_one(false, |s| write(s, "mine"), |s| _ = comment_on(s, "two", "Added"));
}

#[test]
fn joining_a_comment_reworded_after_a_lost_answer() {
    after_a_lost_one(true, |s| write(s, "mine"), |s| edit(s, first_id(s), "Reworded"));
}

/// The save with the lost answer changed only a comment, and she takes that back: what she sees stays. `again`: the very
/// save is sent again and refused; else the newer one.
fn taken_back(does: impl Fn(&mut Session, u32), heard: bool) {
    let start = bob(&file("One two three"), |b| _ = comment_on(b, "two", "Old"));
    let mut s = session(&start, "Ada");
    let before = notes(&s.doc);
    let mut j = Joins::default();
    j.read("v1", start);
    let id = first_id(&s);
    does(&mut s, id);
    let sent = save("v1", &saved(&mut s));
    if heard {
        j.heard(&sent, &no_answer());
    }
    let server = bob(&sent.bytes, |b| _ = comment_on(b, "three", "New"));
    assert!(s.undo());
    assert_eq!(notes(&s.doc), before);
    if heard {
        let next = save("v1", &saved(&mut s));
        assert!(j.put_in(&mut s, &newer(next, "v3", &server), &[]).is_err(), "another save than the lost one");
        assert_eq!(notes(&s.doc), before);
    }
    assert_eq!(j.put_in(&mut s, &newer(sent, "v3", &server), &[]), Ok(Taken::default()));
    assert_eq!(notes(&s.doc).get(&id), before.get(&id), "she brought it back");
    assert_eq!(said(&s.doc), ["New", "Old"]);
}

/// `false`: the network sent the save twice, so the answer she got was the refusal of the second.
#[test]
fn joining_a_comment_brought_back_after_a_lost_answer() {
    for heard in [true, false] {
        taken_back(|s, id| _ = s.run("review.deleteComment", &json!({ "id": id })).unwrap(), heard);
        taken_back(|s, id| _ = s.run("review.resolveComment", &json!({ "id": id, "value": true })).unwrap(), heard);
        taken_back(|s, id| edit(s, id, "Reworded"), heard);
    }
}

/// The network sent her save twice, so the answer was the refusal of the second, and the newer file couldn't be
/// read. Then she takes back what she did and another save is refused: nobody knows which one they commented on.
#[test]
fn joining_after_a_refusal_that_led_to_nothing() {
    let start = bob(&file("One two three"), |b| _ = comment_on(b, "two", "Old"));
    let mut s = session(&start, "Ada");
    let mut j = Joins::default();
    j.read("v1", start);
    let id = first_id(&s);
    s.run("review.deleteComment", &json!({ "id": id })).unwrap();
    let doubled = save("v1", &saved(&mut s));
    j.heard(&doubled, &Ok(409));
    let server = bob(&doubled.bytes, |b| _ = comment_on(b, "three", "New"));
    assert!(s.undo());
    let next = save("v1", &saved(&mut s));
    j.heard(&next, &Ok(409));
    assert!(j.put_in(&mut s, &newer(next, "v3", &server), &[]).is_err());
    assert_eq!(said(&s.doc), ["Old"]);
}

/// The save never reached the server: what it says of comments isn't in the file, and nobody deleted it there.
#[test]
fn joining_a_comment_that_never_got_there() {
    let start = file("One two three");
    let mut s = session(&start, "Ada");
    s.random_comment_ids = true;
    let mut j = Joins::default();
    j.read("v1", start.clone());
    comment_on(&mut s, "two", "Mine");
    let sent = save("v1", &saved(&mut s));
    j.heard(&sent, &no_answer());
    let server = bob(&start, |b| _ = comment_on(b, "three", "New"));
    assert_eq!(j.put_in(&mut s, &newer(sent, "v2", &server), &[]), Ok(Taken::default()));
    assert_eq!(said(&s.doc), ["Mine", "New"]);
}

/// Bob reworded the comment that she had just made, in the save with the lost answer: his words come in.
#[test]
fn joining_her_new_comment_reworded_there() {
    let start = file("One two three");
    let mut s = session(&start, "Ada");
    s.random_comment_ids = true;
    let mut j = Joins::default();
    j.read("v1", start);
    comment_on(&mut s, "two", "Mine");
    let sent = save("v1", &saved(&mut s));
    j.heard(&sent, &no_answer());
    let server = bob(&sent.bytes, |b| edit(b, first_id(b), "Better"));
    assert_eq!(j.put_in(&mut s, &newer(sent, "v3", &server), &[]), Ok(Taken::default()));
    assert_eq!(said(&s.doc), ["Better"]);
}

/// A comment made in Word is written in another way by our program: that isn't something she did to it.
#[test]
fn joining_an_old_comment_from_word_is_no_change() {
    let ours = bob(&file("One two three"), |b| _ = comment_on(b, "One", "Old"));
    let start = with_part(&ours, "word/comments.xml", |xml| xml.replace("<w:t", r#"<w:proofErr w:type="spellStart"/><w:t"#));
    let mut s = session(&start, "Ada");
    s.random_comment_ids = true;
    let mut j = Joins::default();
    j.read("v1", start.clone());
    comment_on(&mut s, "two", "Mine");
    let sent = save("v1", &saved(&mut s));
    let old = |bytes: &[u8]| comments_in(bytes).unwrap().into_iter().find(|c| c.words == ["Old"]).unwrap();
    assert_ne!(old(&start), old(&sent.bytes), "control: it is written in another way");
    let server = bob(&start, |b| _ = comment_on(b, "three", "New"));
    assert_eq!(j.put_in(&mut s, &newer(sent, "v2", &server), &[]), Ok(Taken::default()));
    assert_eq!(said(&s.doc), ["Mine", "New", "Old"]);
}

/// Of two things she did to comments the file has one: somebody else did the same, or her save got there and the
/// other was taken back. Nobody knows, so a copy.
#[test]
fn joining_when_the_file_has_half_of_what_she_did() {
    let start = bob(&file("One two three"), |b| {
        comment_on(b, "One", "A");
        comment_on(b, "two", "B");
    });
    let mut s = session(&start, "Ada");
    let mut j = Joins::default();
    j.read("v1", start.clone());
    let ids: Vec<u32> = s.doc.comments.keys().copied().collect();
    let delete = |s: &mut Session, id: u32| _ = s.run("review.deleteComment", &json!({ "id": id })).unwrap();
    ids.iter().for_each(|id| delete(&mut s, *id));
    let sent = save("v1", &saved(&mut s));
    let server = bob(&start, |b| delete(b, ids[0]));
    assert!(j.put_in(&mut s, &newer(sent, "v2", &server), &[]).is_err());
}

/// Both deleted one comment; and to another one she gave new words while he resolved it, or gave it others. That the
/// first is gone doesn't mean that her save is what he worked on: her words would go for his.
#[test]
fn joining_when_both_did_the_same_to_one_comment() {
    let start = bob(&file("One two three"), |b| {
        comment_on(b, "One", "A");
        comment_on(b, "two", "B");
    });
    let resolve = |s: &mut Session, id: u32| _ = s.run("review.resolveComment", &json!({ "id": id, "value": true })).unwrap();
    let other = |s: &mut Session, id: u32| edit(s, id, "His words");
    for his in [&resolve as &dyn Fn(&mut Session, u32), &other] {
        let mut s = session(&start, "Ada");
        let mut j = Joins::default();
        j.read("v1", start.clone());
        let ids: Vec<u32> = s.doc.comments.keys().copied().collect();
        let delete = |s: &mut Session| _ = s.run("review.deleteComment", &json!({ "id": ids[0] })).unwrap();
        delete(&mut s);
        edit(&mut s, ids[1], "Her words");
        let sent = save("v1", &saved(&mut s));
        j.heard(&sent, &Ok(409));
        let server = bob(&start, |b| {
            delete(b);
            his(b, ids[1]);
        });
        assert!(j.put_in(&mut s, &newer(sent, "v2", &server), &[]).is_err());
        assert_eq!(said(&s.doc), ["Her words"]);
    }
}

/// She gave a comment new words and took that back; he gave it others. The file shows neither the old ones nor hers.
/// Only with an answer is it known that he didn't work on her save.
#[test]
fn joining_when_nothing_tells_whether_a_save_got_there() {
    let start = bob(&file("One two three"), |b| _ = comment_on(b, "two", "Old"));
    for lost in [true, false] {
        let mut s = session(&start, "Ada");
        let mut j = Joins::default();
        j.read("v1", start.clone());
        let id = first_id(&s);
        edit(&mut s, id, "Hers");
        let sent = save("v1", &saved(&mut s));
        assert!(s.undo());
        if lost {
            j.heard(&sent, &no_answer());
        }
        j.heard(&sent, &Ok(409));
        let server = bob(&start, |b| edit(b, first_id(b), "His"));
        assert_eq!(j.put_in(&mut s, &newer(sent, "v2", &server), &[]).is_err(), lost);
        assert_eq!(said(&s.doc), [if lost { "Old" } else { "His" }]);
    }
}

/// Her save had no answer. He gave the comment that she had resolved other words, and it isn't resolved in the file: so
/// it was never there, and both stand.
#[test]
fn joining_what_is_not_there_tells_that_a_save_never_got_there() {
    let start = bob(&file("One two three"), |b| _ = comment_on(b, "two", "Old"));
    let mut s = session(&start, "Ada");
    let mut j = Joins::default();
    j.read("v1", start.clone());
    s.run("review.resolveComment", &json!({ "id": first_id(&s), "value": true })).unwrap();
    let sent = save("v1", &saved(&mut s));
    j.heard(&sent, &no_answer());
    let server = bob(&start, |b| edit(b, first_id(b), "Better"));
    assert_eq!(j.put_in(&mut s, &newer(sent, "v2", &server), &[]), Ok(Taken::default()));
    assert_eq!(notes(&s.doc).into_values().collect::<Vec<_>>(), [("Better".to_string(), true)]);
}

/// Which answers leave it open whether the server has the save, and until when that matters.
#[test]
fn joining_remembers_saves_without_a_definite_answer() {
    let start = file("One two three");
    let server = bob(&start, |b| _ = comment_on(b, "two", "New"));
    let joins = |answer: &Result<u16, String>, base: &str, after: fn(&mut Joins, &[u8])| {
        let mut j = Joins::default();
        j.read("v1", start.clone());
        j.heard(&save(base, b"another"), answer);
        after(&mut j, &start);
        let mut s = session(&start, "Ada");
        write(&mut s, "mine");
        let sent = save("v1", &saved(&mut s));
        j.put_in(&mut s, &newer(sent, "v2", &server), &[]).is_ok()
    };
    for code in [200, 401, 403, 404, 413, 423, 429] {
        assert!(joins(&Ok(code), "v1", |_, _| {}), "{code} is an answer");
    }
    for code in [0, 302, 408, 409, 500, 502, 503, 504] {
        assert!(!joins(&Ok(code), "v1", |_, _| {}), "{code} says nothing about the file");
    }
    assert!(!joins(&no_answer(), "v1", |_, _| {}));
    assert!(joins(&no_answer(), "v0", |_, _| {}), "over a version that the file has left it can't be stored any more");
    assert!(!joins(&no_answer(), "v1", |j, start| j.read("v1", start.to_vec())), "read again, and it may still come");
    assert!(joins(&no_answer(), "v1", |j, start| {
        j.stored("v2", b"other".to_vec());
        j.read("v1", start.to_vec());
    }));
}

struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
}

/// The server: it takes a save only on its newest version. It must never lose a word or a comment.
struct Server {
    n: u32,
    bytes: Vec<u8>,
}
impl Server {
    fn version(&self) -> String {
        format!("v{}", self.n)
    }
    fn put(&mut self, bytes: &[u8]) {
        self.bytes = bytes.to_vec();
        self.n += 1;
    }
}

/// What is on its way between the page and the server.
enum Sent {
    Save(Save),
    Read(Save),
}

/// What one person did to a comment since `base`: other words (or none), or resolved or opened again.
fn touched(base: &Notes, now: &Notes, id: u32) -> bool {
    base.get(&id) != now.get(&id)
}

/// `after` is what the page shows once `newer` came in; `base` is the last thing both sides knew, `page` what she had
/// made of it, and `sent` her save that was refused. What one side did stands, and of two wordings none goes. `unsure`: an
/// answer was lost in between; then a comment she made or kept may be there again, and "resolved" may be as she has it.
/// So too when both did the same to it and she took that back.
fn check_join(base: &Notes, [page, sent]: [&Notes; 2], newer: &Notes, after: &Notes, unsure: bool, ctx: &str) {
    let ids: BTreeSet<u32> = [base, page, newer, after].iter().flat_map(|n| n.keys().copied()).collect();
    for id in ids {
        let unsure = unsure || (touched(base, sent, id) && !touched(sent, newer, id));
        let [b, p, n, a] = [base, page, newer, after].map(|x| x.get(&id).map(|c| c.0.as_str()));
        let wanted = match () {
            () if p == b => n,
            () if n == b || p == n => p,
            // One deleted it, the other gave it new words: those stay.
            () if p.is_none() => n,
            () if n.is_none() => p,
            () => panic!("{ctx}: comment {id} has other words on both sides: {b:?}, {p:?}, {n:?}"),
        };
        let again = unsure && n.is_none() && a == p;
        assert!(a == wanted || again, "{ctx}: comment {id} was {b:?}, she has {p:?}, the file {n:?}: now {a:?}");
        if let [Some(b), Some(p), Some(n), Some(a)] = [base, page, newer, after].map(|x| x.get(&id).map(|c| c.1)) {
            let wanted = if p == b { n } else { p };
            assert!(a == wanted || (unsure && a == p), "{ctx}: comment {id}: resolved was {b}, she has {p}, the file {n}: now {a}");
        }
    }
}

/// Everybody's words are different, so the same twice is one comment twice.
fn check_once(n: &Notes, ctx: &str) {
    let mut words: Vec<&String> = n.values().map(|c| &c.0).collect();
    words.sort();
    let all = words.len();
    words.dedup();
    assert_eq!(words.len(), all, "{ctx}: a comment stands twice: {n:?}");
}

/// Adds, rewords, deletes, resolves or opens again. The comment it was done to.
fn comment_work(s: &mut Session, d: &mut Dice, words: &str) -> Option<u32> {
    // By their words, not their random numbers: a seed is the same run every time.
    let mut ids: Vec<u32> = s.doc.comments.keys().copied().collect();
    ids.sort_by_key(|id| s.doc.plain_text(StoryRef::Part(s.doc.comments[id].part)));
    let what = d.roll(6);
    if what < 2 || ids.is_empty() {
        let on = ["two", "five", "eight"][d.roll(3) as usize];
        return u32::try_from(comment_on(s, on, words)).ok();
    }
    let id = ids[d.roll(ids.len() as u64) as usize];
    let done = match what {
        2 | 3 => s.run("review.editComment", &json!({ "id": id, "text": words })),
        4 => s.run("review.deleteComment", &json!({ "id": id })),
        _ => s.run("review.resolveComment", &json!({ "id": id, "value": !s.doc.comments[&id].resolved })),
    };
    done.unwrap();
    Some(id)
}

/// How often each thing happened in the random runs.
#[derive(Default)]
struct Tally {
    joined: usize,
    by_deadline: usize,
    same: usize,
    unsure_joined: usize,
    of_their_text: usize,
    of_a_lost_answer: usize,
    of_one_comment: usize,
    of_many_rounds: usize,
}

impl Tally {
    fn all(&self) -> [usize; 8] {
        [
            self.joined,
            self.by_deadline,
            self.same,
            self.unsure_joined,
            self.of_their_text,
            self.of_a_lost_answer,
            self.of_one_comment,
            self.of_many_rounds,
        ]
    }
}

/// A writer who types, comments, rewords, deletes, resolves, undoes, pauses and drags; a second person who does the same
/// to the comments, and now and then somebody who writes in the text. The network is slow and loses questions and
/// answers, brings a save late or twice. Nobody's words go but by somebody's own hand, or there is a copy.
fn random_run(seed: u64) -> Tally {
    let mut n = Tally::default();
    let mut d = Dice(seed * 7919 + 1);
    let start = file("One two three\nFour five six\nSeven eight nine");
    let mut server = Server { n: 1, bytes: start.clone() };
    let mut s = session(&start, "Ada");
    s.random_comment_ids = true;
    let (mut j, mut saves, mut version) = (Joins::default(), Saves::default(), server.version());
    j.read(&version, start.clone());
    // The last file her page and the server both know, as the test sees it: its version and content.
    let mut base = (version.clone(), start);
    let mut base_says = None::<(String, String, Notes)>;
    let (mut now, mut hands, mut dirty) = (100.0, Hands::default(), None::<f64>);
    let (mut way, mut late) = (None::<Sent>, None::<Save>);
    // The versions over which a save had no answer, another one's, or a refusal that led to nothing.
    let mut odd: BTreeSet<String> = BTreeSet::new();
    let mut hers: BTreeSet<u32> = BTreeSet::new();
    let (writer, bad_network) = (seed % 6 == 0, seed % 3 != 0);
    for step in 0..400 {
        let ctx = format!("JOINING_SEED={seed} JOINING_ROUNDS=1, step {step}");
        let calm = step >= 150;
        now += 0.1 + d.roll(8) as f64 / 10.0;
        hands.busy = !calm && d.roll(6) == 0;
        if !calm {
            let mut worked = true;
            match d.roll(16) {
                0..=3 => write(&mut s, &format!("w{step}")),
                4..=6 => hers.extend(comment_work(&mut s, &mut d, &format!("a{step}"))),
                7 | 8 => {
                    let before = notes(&s.doc);
                    worked = if d.roll(3) > 0 { s.undo() } else { s.redo() };
                    let after = notes(&s.doc);
                    let other = before.keys().chain(after.keys()).find(|id| touched(&before, &after, **id) && !hers.contains(id));
                    assert_eq!(other, None, "{ctx}: Undo changed what she never touched");
                }
                9 | 10 => {
                    worked = false;
                    server.put(&bob(&server.bytes, |b| _ = comment_work(b, &mut d, &format!("b{step}"))));
                }
                11 if writer && d.roll(8) == 0 => {
                    worked = false;
                    server.put(&bob(&server.bytes, |b| write(b, "THEIRS")));
                }
                _ => worked = false,
            }
            if worked {
                (hands.last_work, dirty) = (now, dirty.or(Some(now)));
            }
        }
        // A save that was long on its way.
        if d.roll(6) == 0
            && let Some(sent) = late.take().filter(|l| l.base == server.version())
        {
            server.put(&sent.bytes);
            base = (server.version(), sent.bytes);
        }
        // The page's frame: a newer file, then its own saves.
        let mut copy = None;
        if j.turn(LIVE, true, hands, now) == Turn::PutIn {
            let since = j.newer.as_ref().unwrap().1;
            let newer = j.take().unwrap();
            assert!(!hands.busy, "{ctx}: in the middle of something");
            n.by_deadline += usize::from(now - hands.last_work < PAUSE);
            assert!(now - hands.last_work >= PAUSE || now - since >= LONGEST, "{ctx}: too early");
            let (text, page) = (body(&s.doc), notes(&s.doc));
            let (known, there) = (opened(&base.1), opened(&newer.bytes));
            let (known_text, known, there_text, there) = (body(&known), notes(&known), body(&there), notes(&there));
            let unsure = odd.contains(&newer.save.base);
            match j.put_in(&mut s, &newer, &[]) {
                Ok(_) => {
                    assert_eq!(body(&s.doc), text, "{ctx}: the text is the writer's");
                    assert_eq!(known_text, there_text, "{ctx}: their words would be lost");
                    check_join(&known, [&page, &notes(&opened(&newer.save.bytes))], &there, &notes(&s.doc), unsure, &ctx);
                    n.joined += 1;
                    n.unsure_joined += usize::from(unsure);
                    version = newer.version;
                    base = (version.clone(), newer.bytes);
                    assert_eq!(saves.answered(newer.save, Answer::Joined, now), None, "{ctx}: an old save is sent");
                    let next = save(&version, &page_bytes(&mut s, "t.docx").unwrap());
                    way = saves.queue(next).map(Sent::Save);
                    assert!(way.is_some(), "{ctx}: the page isn't saved");
                }
                Err(why) => {
                    let sent = notes(&opened(&newer.save.bytes));
                    let one = [&page, &sent]
                        .iter()
                        .any(|h| there.keys().chain(h.keys()).chain(known.keys()).any(|id| touched(&known, h, *id) && touched(&known, &there, *id)));
                    match () {
                        () if known_text != there_text => n.of_their_text += 1,
                        () if unsure => n.of_a_lost_answer += 1,
                        () if one => n.of_one_comment += 1,
                        () => panic!("{ctx}: a copy without a reason: {why}"),
                    }
                    copy = Some(newer.save);
                }
            }
        }
        if dirty.is_some_and(|since| now - since >= 2.0) {
            dirty = None;
            if let Some(next) = saves.queue(save(&version, &saved(&mut s))) {
                way = Some(Sent::Save(next));
            }
        }
        if way.is_none() && copy.is_none() {
            way = saves.due(now, false).map(Sent::Save);
        }
        // The network is slow, and a bad one loses, delays and repeats.
        let sent = if d.roll(2) == 0 && copy.is_none() { None } else { way.take() };
        let bad = |d: &mut Dice| if bad_network && !calm { d.roll(12) } else { 12 };
        let mut answered = None;
        match sent {
            None => {}
            Some(Sent::Save(sent)) => {
                let luck = bad(&mut d);
                let stored = sent.base == server.version() && luck != 0 && luck != 1;
                if stored {
                    assert_eq!(base.0, server.version(), "{ctx}: she saves over a file she doesn't know");
                    check_once(&notes(&opened(&sent.bytes)), &ctx);
                    server.put(&sent.bytes);
                    base = (server.version(), sent.bytes.clone());
                }
                let answer = match luck {
                    0..=2 => Err("lost".to_string()),
                    _ if stored && luck != 3 => Ok(200),
                    _ => Ok(409),
                };
                if luck == 1 {
                    late = Some(sent.clone());
                }
                if luck <= 3 {
                    odd.insert(sent.base.clone());
                }
                j.heard(&sent, &answer);
                match answer {
                    Err(why) => answered = Some((sent, Answer::TryAgain(Reply::Offline(why)))),
                    Ok(200) => {
                        version = server.version();
                        j.stored(&version, sent.bytes.clone());
                        answered = Some((sent, Answer::Stored(version.clone())));
                    }
                    Ok(_) if j.refused(&sent, LIVE) == Refused::Read => way = Some(Sent::Read(sent)),
                    Ok(_) => {
                        assert_eq!(j.rounds, ROUNDS, "{ctx}: a copy without a reason");
                        n.of_many_rounds += 1;
                        copy = Some(sent);
                    }
                }
            }
            Some(Sent::Read(sent)) if bad(&mut d) == 0 => {
                // Refused, and nothing came of it: perhaps another save is the next one.
                odd.insert(sent.base.clone());
                answered = Some((sent, Answer::TryAgain(Reply::Offline("lost".into()))));
            }
            Some(Sent::Read(sent)) if sent.bytes == server.bytes => {
                n.same += 1;
                version = server.version();
                j.stored(&version, sent.bytes.clone());
                answered = Some((sent, Answer::Stored(version.clone())));
            }
            Some(Sent::Read(sent)) => j.came(newer(sent, &server.version(), &server.bytes), now),
        }
        // A copy: the page goes on with that, and the other file stays as the others have it.
        if let Some(sent) = copy {
            server.put(&sent.bytes);
            version = server.version();
            j.stored(&version, sent.bytes.clone());
            base = (version.clone(), sent.bytes.clone());
            late = None;
            answered = Some((sent, Answer::Stored(version.clone())));
        }
        if let Some((sent, answer)) = answered
            && let Some(next) = saves.answered(sent, answer, now)
        {
            way = Some(Sent::Save(next));
        }
        if dirty.is_none() && !saves.unsaved() {
            let says = base_says.take().filter(|b| b.0 == base.0).unwrap_or_else(|| {
                let there = opened(&base.1);
                (base.0.clone(), body(&there), notes(&there))
            });
            assert_eq!((&says.1, &says.2), (&body(&s.doc), &notes(&s.doc)), "{ctx}: it says Saved");
            base_says = Some(says);
            if calm && late.is_none() {
                break;
            }
        }
        check_once(&notes(&s.doc), &ctx);
    }
    assert!(!saves.unsaved() && dirty.is_none(), "JOINING_SEED={seed}: never saved");
    assert!(base.0 == server.version() || version == base.0, "JOINING_SEED={seed}: the page is behind");
    n
}

#[test]
fn joining_random_page_and_server() {
    let env = |name: &str| std::env::var(name).ok().and_then(|n| n.parse::<u64>().ok());
    let (first, rounds) = (env("JOINING_SEED").unwrap_or(0), env("JOINING_ROUNDS").unwrap_or(60));
    let runs = |thread: u64| (first..first + rounds).filter(move |seed| seed % 4 == thread).map(random_run).collect::<Vec<_>>();
    let done: Vec<Tally> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..4).map(|t| s.spawn(move || runs(t))).collect();
        threads.into_iter().flat_map(|t| t.join().expect("the run whose seed is named above")).collect()
    });
    let sum = |i: usize| done.iter().map(|n| n.all()[i]).sum::<usize>();
    let [joined, by_deadline, same, unsure_joined, of_their_text, of_a_lost_answer, of_one_comment, of_many_rounds] = std::array::from_fn(sum);
    let tally = format!(
        "seeds {first}..{}: {joined} joined ({by_deadline} without a pause, {unsure_joined} after a lost or doubled answer), {same} answers found again; copies: {of_their_text} their text, {of_a_lost_answer} a lost answer, {of_one_comment} one comment on both sides, {of_many_rounds} too many rounds",
        first + rounds
    );
    println!("{tally}");
    if rounds >= 60 {
        assert!(
            joined > 0 && by_deadline > 0 && same > 0 && unsure_joined > 0 && of_their_text > 0 && of_a_lost_answer > 0,
            "the test looks at too little: {tally}"
        );
        assert!(of_many_rounds == 0 && joined > 2 * (of_their_text + of_a_lost_answer + of_one_comment), "too many copies: {tally}");
    }
}
