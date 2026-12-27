//! Card 495, slice 1b2: when a refused save is joined with the newer file, and that nothing is lost by it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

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

/// Byte for byte what the editor's own Save hands to the page, an empty header just made and all.
#[test]
fn joining_writes_what_file_save_writes() {
    let mut s = Session::new(Document::from_text("One two three"));
    s.run("insert.createHeader", &json!({})).unwrap();
    let ours = opened(&page_bytes(&mut s, "t.docx").unwrap());
    let mut app = wordcraft_ui_egui::WordApp::new(s, Default::default());
    let got = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let to = got.clone();
    app.services.download = Some(Box::new(|_: &str, _: &[u8]| Ok(())));
    app.services.host_save = Some(Box::new(move |_: &str, bytes: &[u8], _: bool| {
        *to.borrow_mut() = bytes.to_vec();
        Ok(())
    }));
    app.run("file.save", json!({})).unwrap();
    let theirs = opened(&got.borrow());
    assert_eq!((ours.parts.len(), ours.body), (theirs.parts.len(), theirs.body));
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

/// One writer who types, pauses, undoes and drags; one reader who comments, and now and then somebody who
/// writes in the text; a network that is slow and loses answers.
#[test]
fn joining_random_page_and_server() {
    let rounds = std::env::var("JOINING_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(60);
    let (mut joined, mut by_deadline, mut same) = (0, 0, 0);
    let (mut of_their_text, mut of_a_lost_answer, mut of_many_rounds) = (0, 0, 0);
    for seed in 0..rounds {
        let mut d = Dice(seed * 7919 + 1);
        let start = file("One two three\nFour five six\nSeven eight nine");
        let mut server = Server { n: 1, bytes: start.clone() };
        let mut s = session(&start, "Ada");
        s.random_comment_ids = true;
        let (mut j, mut saves, mut version) = (Joins::default(), Saves::default(), server.version());
        j.read(&version, start);
        let (mut now, mut hands, mut dirty) = (100.0, Hands::default(), None::<f64>);
        let mut way: Option<Sent> = None;
        let (mut bobs, mut wrote, mut lost, mut copy): (Vec<String>, bool, bool, Option<Vec<u8>>) = Default::default();
        let (writer, bad_network) = (seed % 6 == 0, seed % 4 == 1);
        for step in 0..400 {
            let ctx = format!("seed {seed}, step {step}");
            let calm = step >= 150;
            now += 0.1 + d.roll(8) as f64 / 10.0;
            hands.busy = !calm && d.roll(6) == 0;
            if !calm {
                match d.roll(12) {
                    0..=5 => {
                        write(&mut s, &format!("w{step}"));
                        (hands.last_work, dirty) = (now, dirty.or(Some(now)));
                    }
                    6 => {
                        if if d.roll(2) == 0 { s.undo() } else { s.redo() } {
                            (hands.last_work, dirty) = (now, dirty.or(Some(now)));
                        }
                    }
                    7 => {
                        let says = format!("c{step}");
                        let on = ["two", "five", "eight"][d.roll(3) as usize];
                        server.put(&bob(&server.bytes, |b| _ = comment_on(b, on, &says)));
                        bobs.push(says);
                    }
                    9 if writer && d.roll(8) == 0 => {
                        server.put(&bob(&server.bytes, |b| write(b, "THEIRS")));
                        wrote = true;
                    }
                    _ => {}
                }
            }
            // The page's frame: a newer file, then its own saves.
            let turn = j.turn(LIVE, true, hands, now);
            if turn == Turn::PutIn {
                let since = j.newer.as_ref().unwrap().1;
                let newer = j.take().unwrap();
                assert!(!hands.busy, "{ctx}: in the middle of something");
                by_deadline += usize::from(now - hands.last_work < PAUSE);
                assert!(now - hands.last_work >= PAUSE || now - since >= LONGEST, "{ctx}: too early");
                let text = body(&s.doc);
                if j.put_in(&mut s, &newer, &[]).is_ok() {
                    assert_eq!(body(&s.doc), text, "{ctx}: the text is the writer's");
                    joined += 1;
                    version = newer.version;
                    assert_eq!(saves.answered(newer.save, Answer::Joined, now), None, "{ctx}: an old save is sent");
                    let next = save(&version, &page_bytes(&mut s, "t.docx").unwrap());
                    way = saves.queue(next).map(Sent::Save);
                    assert!(way.is_some(), "{ctx}: the page isn't saved");
                } else {
                    assert!(wrote || lost, "{ctx}: a copy without a reason");
                    copy = Some(newer.save.bytes);
                }
            }
            if copy.is_some() {
                break;
            }
            if dirty.is_some_and(|since| now - since >= 2.0) {
                dirty = None;
                if let Some(next) = saves.queue(save(&version, &saved(&mut s))) {
                    way = Some(Sent::Save(next));
                }
            }
            if way.is_none() {
                way = saves.due(now, false).map(Sent::Save);
            }
            if d.roll(2) == 0 {
                continue; // the network is slow
            }
            let (sent, answer) = match way.take() {
                None => continue,
                Some(Sent::Save(sent)) if sent.base != server.version() => match j.refused(&sent, LIVE) {
                    Refused::Read => {
                        way = Some(Sent::Read(sent));
                        continue;
                    }
                    _ => {
                        assert!(j.rounds == ROUNDS, "{ctx}: a copy without a reason");
                        copy = Some(sent.bytes);
                        break;
                    }
                },
                Some(Sent::Save(sent)) => {
                    let (before, after) = (opened(&server.bytes), opened(&sent.bytes));
                    let here = said(&after);
                    assert!(said(&before).iter().all(|c| here.contains(c)), "{ctx}: a comment is lost");
                    assert!(!body(&before).contains("THEIRS") || body(&after).contains("THEIRS"), "{ctx}: their words are lost");
                    server.put(&sent.bytes);
                    if bad_network && d.roll(10) == 0 {
                        lost = true;
                        (sent, Answer::TryAgain(Reply::Offline("lost".into())))
                    } else {
                        version = server.version();
                        j.stored(&version, sent.bytes.clone());
                        (sent, Answer::Stored(version.clone()))
                    }
                }
                Some(Sent::Read(sent)) if sent.bytes == server.bytes => {
                    same += 1;
                    version = server.version();
                    j.stored(&version, sent.bytes.clone());
                    (sent, Answer::Stored(version.clone()))
                }
                Some(Sent::Read(sent)) => {
                    j.came(newer(sent, &server.version(), &server.bytes), now);
                    continue;
                }
            };
            way = saves.answered(sent, answer, now).map(Sent::Save);
        }
        if copy.is_some() {
            match (wrote, lost) {
                (true, _) => of_their_text += 1,
                (_, true) => of_a_lost_answer += 1,
                _ => of_many_rounds += 1,
            }
            continue;
        }
        let end = opened(&server.bytes);
        assert!(!saves.unsaved() && dirty.is_none(), "seed {seed}: never saved");
        assert_eq!(body(&end), body(&s.doc), "seed {seed}: the writer's words");
        bobs.sort();
        assert_eq!(said(&end), bobs, "seed {seed}: the reader's comments");
    }
    let tally = format!(
        "{joined} joined ({by_deadline} without a pause), {same} answers found again; copies in {rounds} runs: {of_their_text} their text, {of_a_lost_answer} a lost answer, {of_many_rounds} too many rounds"
    );
    println!("{tally}");
    assert!(joined > 0 && by_deadline > 0 && same > 0 && of_their_text > 0, "the test looks at too little: {tally}");
    assert!(of_their_text + of_a_lost_answer + of_many_rounds < rounds / 2 && of_many_rounds == 0, "too many copies: {tally}");
}
