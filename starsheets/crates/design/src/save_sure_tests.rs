//! A save whose answer never came (card 402): each row of the rule, the time limits, and a small
//! model server that loses, delays and doubles requests in many random orders.

use super::*;
use crate::save::{After, RETRY_SECS, Status};
use std::cell::Cell;
use std::collections::BTreeMap;

thread_local! {
    /// Contents hashed so far by this test.
    pub(super) static HASHED: Cell<u32> = const { Cell::new(0) };
}

impl From<&str> for Content {
    fn from(text: &str) -> Self {
        text.as_bytes().to_vec().into()
    }
}

/// The content as words, for the log.
fn words(text: &[u8]) -> String {
    format!("{:?}", String::from_utf8_lossy(text))
}

fn print(text: &str) -> Fingerprint {
    Fingerprint::of(text.as_bytes())
}

fn is(version: &str, holds: Option<&str>) -> Told {
    Told::Is { version: version.into(), holds: holds.map(print) }
}

fn offline(why: &str) -> Step {
    Step::Not(Reply::Offline(why.into()))
}

const LOST: Result<u16, NoAnswer> = Err(NoAnswer::Limit);

/// A loop whose save of `text` over `named` got no answer.
fn unclear(text: &str, named: &str) -> SaveLoop<Content> {
    let mut l = SaveLoop::default();
    assert_eq!(l.begin(&text.into(), named), Step::Put(named.into()));
    assert_eq!(l.heard(&text.into(), named, LOST, None, ""), offline("no answer"));
    l
}

#[test]
fn a_fingerprint_is_the_length_and_the_sha256() {
    let text = "3-ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert_eq!(print("abc").to_text(), text);
    assert_eq!(Fingerprint::from_text(text), Some(print("abc")));
    for bad in ["", "3", "3-", "x-ba", &text[..60], &text.replace('b', "é"), &text.replace("3-", "-")] {
        assert_eq!(Fingerprint::from_text(bad), None, "{bad}");
    }
}

#[test]
fn nothing_unclear_saves_as_before_without_a_question() {
    let mut l: SaveLoop<Content> = SaveLoop::default();
    assert_eq!(l.begin(&"A".into(), "v1"), Step::Put("v1".into()));
    assert_eq!(l.heard(&"A".into(), "v1", Ok(200), Some("v2"), ""), Step::Saved("v2".into()));
    assert_eq!(l.begin(&"B".into(), "v2"), Step::Put("v2".into()));
}

#[test]
fn each_answer_to_the_question_has_its_next_step() {
    // A was sent over v1 with no answer; B is typed since.
    for (newest, told, want) in [
        ("A", is("v2", Some("A")), Step::Saved("v2".into())),
        ("B", is("v2", Some("A")), Step::Put("v2".into())),
        ("B", is("v1", None), Step::Put("v1".into())),
        ("A", is("v3", None), Step::Conflict),
        ("B", is("v3", None), Step::Conflict),
        // Content nobody asked about is not ours.
        ("B", is("v3", Some("else")), Step::Conflict),
        ("B", Told::Nothing(NoAnswer::Limit), offline("no answer")),
        ("B", Told::Nothing(NoAnswer::Network("down".into())), offline("down")),
        // Never a save that names no version, or any version.
        ("B", is("", Some("A")), offline("the answer had no version")),
        ("B", is("*", Some("A")), offline("the answer had no version")),
        ("B", Told::refused(401, true, ""), Step::Not(Reply::SignedOut)),
        ("B", Told::refused(403, true, "view only"), Step::Not(Reply::NotAllowed("view only".into()))),
        ("B", Told::refused(404, true, "in the Bin"), Step::Not(Reply::Failed("in the Bin".into()))),
        ("B", Told::refused(500, true, "boom"), offline("boom")),
        // A server without the question: today's save.
        ("B", Told::refused(404, false, ""), Step::Put("v1".into())),
    ] {
        let mut l = unclear("A", "v1");
        let asked = if newest == "A" { vec![print("A")] } else { vec![print("B"), print("A")] };
        assert_eq!(l.begin(&newest.into(), "v1"), Step::Ask(asked));
        let saved = matches!(want, Step::Saved(_));
        assert_eq!(l.told(&newest.into(), "v1", told.clone()), want, "{newest} {told:?}");
        // Only "it is there" ends the doubt.
        assert_eq!(matches!(l.begin(&newest.into(), "v2"), Step::Put(_)), saved, "{newest} {told:?}");
    }
}

#[test]
fn undone_to_what_the_file_holds_is_saved_again_while_the_lost_save_can_still_arrive() {
    // The file holds X as v1. A is sent, unclear; X again by undo. "It holds X" is true now, but A
    // names v1 and would still be let in: X goes over v1, which shuts A out.
    let mut l = unclear("A", "v1");
    l.begin(&"X".into(), "v1");
    assert_eq!(l.told(&"X".into(), "v1", is("v1", Some("X"))), Step::Put("v1".into()));
    // Also when the version it could still use is one learned from the server since.
    let mut l = unclear("A", "v1");
    l.begin(&"B".into(), "v1");
    assert_eq!(l.told(&"B".into(), "v1", is("v2", Some("A"))), Step::Put("v2".into()));
    l.heard(&"B".into(), "v2", LOST, None, "");
    l.begin(&"A".into(), "v1");
    assert_eq!(l.told(&"A".into(), "v1", is("v2", Some("A"))), Step::Put("v2".into()));
}

#[test]
fn a_saves_answer_says_stored_not_stored_or_unclear() {
    for (answer, version, unclear) in [
        (Ok(200), Some("v2"), false),
        (Ok(201), Some("v2"), false),
        (Ok(200), None, true),
        (Ok(200), Some(""), true),
        (Ok(500), None, true),
        (Ok(502), None, true),
        (Ok(503), None, true),
        (Ok(504), None, true),
        (Ok(0), None, true),
        (Ok(418), None, true),
        (LOST, None, true),
        (Err(NoAnswer::Network("reset".into())), None, true),
        (Ok(401), None, false),
        (Ok(403), None, false),
        (Ok(404), None, false),
        (Ok(408), None, false),
        (Ok(413), None, false),
        (Ok(422), None, false),
        (Ok(428), None, false),
    ] {
        let mut l: SaveLoop<Content> = SaveLoop::default();
        let step = l.heard(&"A".into(), "v1", answer.clone(), version, "why");
        assert_eq!(matches!(step, Step::Saved(_)), version == Some("v2"), "{answer:?}");
        if version != Some("v2") {
            assert!(matches!(step, Step::Not(ref r) if !matches!(r, Reply::Saved | Reply::Changed)), "{answer:?} {step:?}");
        }
        assert_eq!(matches!(l.begin(&"A".into(), "v1"), Step::Ask(_)), unclear, "{answer:?}");
    }
    // A stored save ends every doubt before it.
    let mut l = unclear("A", "v1");
    l.heard(&"B".into(), "v1", Ok(200), Some("v2"), "");
    assert_eq!(l.begin(&"C".into(), "v2"), Step::Put("v2".into()));
}

#[test]
fn a_save_sent_twice_is_known_again_whichever_answer_came() {
    // The first of the two is in as v2; only the refusal of the second is heard, then B is typed.
    for refusal in [401, 409] {
        let mut l: SaveLoop<Content> = SaveLoop::default();
        l.heard(&"A".into(), "v1", Ok(refusal), None, "");
        l.begin(&"B".into(), "v1");
        assert_eq!(l.heard(&"B".into(), "v1", Ok(409), None, ""), Step::Ask(vec![print("B"), print("A")]), "{refusal}");
        assert_eq!(l.told(&"B".into(), "v1", is("v2", Some("A"))), Step::Put("v2".into()), "{refusal}");
    }
}

#[test]
fn a_refusal_is_asked_about_three_times_then_waits_for_the_next_try() {
    // Every time the file has moved on to another save of A, sent more than once.
    let (mut l, a, b) = (unclear("A", "v0"), "A".into(), "B".into());
    let mut at = 1;
    for _ in 0..2 {
        // The next try has its own three.
        l.begin(&b, "v0");
        for _ in 0..MOST_REFUSALS {
            assert_eq!(l.heard(&b, &format!("v{at}"), Ok(409), None, "changed"), Step::Ask(vec![print("B"), print("A")]));
            at += 1;
            assert_eq!(l.told(&b, "v0", is(&format!("v{at}"), Some("A"))), Step::Put(format!("v{at}")));
        }
        assert_eq!(l.heard(&b, &format!("v{at}"), Ok(409), None, "changed"), Step::Not(Reply::Failed("changed".into())));
    }
    // A real conflict is one after one question, and with a server that has no question.
    for told in [is("v2", None), Told::OldServer] {
        let mut l: SaveLoop<Content> = SaveLoop::default();
        l.begin(&a, "v1");
        l.heard(&a, "v1", Ok(409), None, "");
        assert_eq!(l.told(&a, "v1", told), Step::Conflict);
    }
}

#[test]
fn a_save_refused_over_the_version_the_file_still_has_waits_for_the_next_try() {
    let mut l: SaveLoop<Content> = SaveLoop::default();
    let a = "A".into();
    assert_eq!(l.begin(&a, "v1"), Step::Put("v1".into()));
    for _ in 0..2 {
        assert_eq!(l.heard(&a, "v1", Ok(409), None, "being moved"), Step::Ask(vec![print("A")]));
        assert_eq!(l.told(&a, "v1", is("v1", None)), Step::Not(Reply::Failed("being moved".into())), "not again at once");
        assert_eq!(l.begin(&a, "v1"), Step::Ask(vec![print("A")]));
        assert_eq!(l.told(&a, "v1", is("v1", None)), Step::Put("v1".into()), "the next try sends it");
    }
    // Someone else's save meanwhile is still a conflict, and no answer is still "not known".
    l.heard(&a, "v1", Ok(409), None, "being moved");
    assert_eq!(l.told(&a, "v1", Told::Nothing(NoAnswer::Limit)), offline("no answer"));
    assert_eq!(l.told(&a, "v1", is("v2", None)), Step::Conflict);
    // Only the version that was refused waits: over another one that a save of ours names it goes now.
    let mut l = unclear("B", "v2");
    l.heard(&a, "v1", Ok(409), None, "");
    assert_eq!(l.told(&a, "v1", is("v2", None)), Step::Put("v2".into()));
}

#[test]
fn a_file_being_moved_gets_one_upload_per_try() {
    // For five minutes every save is refused, and the file stays as it was.
    let (mut l, mut now, mut uploads) = (SaveLoop::default(), 0.0, vec![]);
    let mut bytes: Content = l.queue("A".into()).expect("sent now");
    loop {
        let (mut step, mut sent) = (l.begin(&bytes, "v1"), 0);
        let result = loop {
            step = match step {
                Step::Ask(_) => l.told(&bytes, "v1", is("v1", None)),
                Step::Put(v) => {
                    sent += 1;
                    let (status, new) = if now < 300.0 { (409, None) } else { (200, Some("v2")) };
                    l.heard(&bytes, &v, Ok(status), new, "being moved")
                }
                Step::Saved(_) => break Ok(()),
                Step::Not(why) => break Err((bytes.clone(), why)),
                Step::Conflict => panic!("a copy, though nobody changed the file"),
            };
        };
        uploads.push(sent);
        let saved = result.is_ok();
        assert!(matches!(l.answered(result, now), After::Idle));
        if saved {
            break;
        }
        now = l.retry_at().expect("tried again");
        bytes = l.due(now).expect("its time");
    }
    // At 0, 2, 6, 14, 30, 60 ... 300 seconds.
    assert_eq!(uploads, [1; 14]);
    assert_eq!(l.status(), &Status::Saved);
}

/// How many contents `run` hashes.
fn hashed(run: impl FnOnce()) -> u32 {
    let before = HASHED.get();
    run();
    HASHED.get() - before
}

#[test]
fn one_content_is_hashed_once_however_often_it_is_tried() {
    let mut l: SaveLoop<Content> = SaveLoop::default();
    let (a, b): (Content, Content) = ("A".into(), "B".into());
    let holds_a = is("v2", Some("A"));
    // A save that just works needs none.
    let plain = || {
        l.begin(&a, "v1");
        l.heard(&a, "v1", Ok(200), Some("v1"), "");
    };
    assert_eq!(hashed(plain), 0);
    // Refused, asked, not sent again; then the next try with the same content, and no answer.
    let mut kept = None;
    let long = || {
        l.begin(&a, "v1");
        l.heard(&a, "v1", Ok(409), None, "");
        l.told(&a, "v1", is("v1", None));
        l.answered(Err((a.clone(), Reply::Failed("".into()))), 0.0);
        let again = l.due(RETRY_SECS[0]).expect("its time");
        l.begin(&again, "v1");
        l.told(&again, "v1", is("v1", None));
        l.heard(&again, "v1", LOST, None, "");
        kept = Some(again);
    };
    assert_eq!(hashed(long), 1);
    // Other content is never taken for it.
    let mut asked = None;
    let other = || {
        asked = Some(l.begin(&b, "v1"));
        assert_eq!(l.told(&b, "v1", holds_a.clone()), Step::Put("v2".into()));
    };
    assert_eq!(hashed(other), 1);
    assert_eq!(asked, Some(Step::Ask(vec![print("B"), print("A")])));
    assert_eq!(kept.map(|k| k.print()), Some(print("A")));
}

#[test]
fn no_question_names_more_than_the_server_takes() {
    let mut l = unclear("0", "v1");
    for n in 1..40 {
        l.heard(&n.to_string().as_str().into(), "v1", LOST, None, "");
    }
    let Step::Ask(prints) = l.begin(&"new".into(), "v1") else { panic!("asks") };
    assert_eq!(prints.len(), MOST_SENT);
    assert_eq!(prints[..2], [print("new"), print("39")], "the newest stay");
}

#[test]
fn a_new_file_starts_clean_or_with_what_was_sent_to_make_it() {
    let mut l = unclear("A", "v1");
    l.on_new_file(vec![]);
    assert_eq!(l.begin(&"B".into(), ""), Step::Ask(vec![print("B")]), "never over no version");
    assert_eq!(l.begin(&"B".into(), "c1"), Step::Put("c1".into()));
    // Already made, by an earlier try: which content went in is not known, nor who saved since.
    l.on_new_file(vec![print("A")]);
    assert_eq!(l.begin(&"B".into(), ""), Step::Ask(vec![print("B"), print("A")]));
    assert_eq!(l.told(&"B".into(), "", is("c1", Some("A"))), Step::Put("c1".into()));
    assert_eq!(l.told(&"B".into(), "", is("c2", None)), Step::Conflict);
    // No version known and no question to ask: never a blind save.
    assert_eq!(l.told(&"B".into(), "", Told::OldServer), Step::Conflict);
}

#[test]
fn limits_follow_size_and_double_up_to_ten_minutes() {
    let mut l: SaveLoop<Content> = SaveLoop::default();
    assert_eq!((l.save_limit(SMALL - 1, false), l.save_limit(SMALL - 1, true)), (20.0, 20.0));
    assert_eq!((l.save_limit(20_000_000, false), l.save_limit(20_000_000, true)), (45.0, 50.0));
    assert_eq!(l.ask_limit(), 15.0);
    for want in [40.0, 80.0, 160.0, 320.0, 600.0, 600.0] {
        l.heard(&"A".into(), "v1", LOST, None, "");
        assert_eq!(l.save_limit(1, false), want);
    }
    // No answer from the server itself: the limit stays as it was. Its own answer resets it.
    l.heard(&"A".into(), "v1", Err(NoAnswer::Network("reset".into())), None, "");
    l.heard(&"A".into(), "v1", Ok(504), None, "");
    assert_eq!(l.save_limit(1, false), 600.0);
    l.heard(&"A".into(), "v1", Ok(500), None, "");
    assert_eq!(l.save_limit(1, false), 20.0);
    // The question has its own count.
    l.told(&"A".into(), "v1", Told::Nothing(NoAnswer::Limit));
    assert_eq!((l.ask_limit(), l.save_limit(1, false)), (30.0, 20.0));
    l.told(&"A".into(), "v1", Told::Nothing(NoAnswer::Network("reset".into())));
    assert_eq!(l.ask_limit(), 30.0);
    l.told(&"A".into(), "v1", is("v1", None));
    assert_eq!(l.ask_limit(), 15.0);
}

#[test]
fn a_save_queued_behind_big_uploads_lands_in_the_end() {
    // Each time it joins the queue it waits 100 s for its turn; the question is answered at once.
    let (mut l, mut now, bytes): (_, _, Content) = (SaveLoop::default(), 0.0, "A".into());
    l.queue(bytes.clone());
    let mut step = l.begin(&bytes, "v1");
    while now < 3600.0 {
        let limit = l.save_limit(bytes.bytes().len(), true);
        step = match step {
            Step::Ask(_) => l.told(&bytes, "v1", is("v1", None)),
            Step::Put(v) if limit < 100.0 => {
                now += limit;
                l.heard(&bytes, &v, LOST, None, "")
            }
            Step::Put(_) => return,
            Step::Not(why) => {
                assert!(matches!(l.answered(Err((bytes.clone(), why)), now), After::Idle));
                now = l.retry_at().expect("tried again");
                l.due(now).expect("its time");
                l.begin(&bytes, "v1")
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("cut off for an hour");
}

#[test]
fn the_wait_starts_again_on_progress_and_after_sleep() {
    let mut w = Watch::start(0.0);
    assert!(!w.over(20.0, 19.0));
    assert!(w.over(20.0, 20.0));
    // A small save's progress does not count, a larger one's does, but only when more went out.
    let mut w = Watch::start(0.0);
    w.progress(10, SMALL - 1, 15.0);
    assert!(w.over(20.0, 20.0));
    let mut w = Watch::start(0.0);
    w.progress(10, SMALL, 15.0);
    assert!(!w.over(20.0, 34.0));
    w.progress(10, SMALL, 34.0);
    assert!(w.over(20.0, 35.0));
    // A hidden tab looks once a minute: awake. A longer gap, or a clock set back: count again.
    let mut w = Watch::start(0.0);
    assert!(w.over(45.0, 60.0));
    let mut w = Watch::start(0.0);
    assert!(!w.over(45.0, 3600.0));
    assert!(w.over(45.0, 3645.0));
    let mut w = Watch::start(1000.0);
    assert!(!w.over(45.0, 10.0));
    assert!(w.over(45.0, 55.0));
}

// ------------------------------------------------------------------ the model server

/// How the model's tabs decide what a save's answer means.
#[derive(Clone, Copy, PartialEq)]
enum Rule {
    Sure,
    /// Before card 402: send again over the same version; a 409 is a conflict.
    Today,
}

/// Fixed-seed random numbers (xorshift).
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % n
    }

    fn one_in(&mut self, n: u64) -> bool {
        self.below(n) == 0
    }
}

/// One write of a file. `by`: the tab's number, or [`OTHER`] for another person.
#[derive(Debug)]
struct Write {
    version: u32,
    by: usize,
    text: Vec<u8>,
}
const OTHER: usize = 99;

#[derive(Clone, Debug)]
enum Ask {
    Put { named: String, text: Vec<u8> },
    Holds(Vec<Fingerprint>),
    Copy { token: u32, text: Vec<u8> },
}

#[derive(Clone, Debug)]
enum Got {
    Save(u16, Option<String>),
    Told(Told),
    Made { file: usize, version: String, already: bool },
    None(NoAnswer),
}

#[derive(Clone, Debug)]
enum Mail {
    ToServer { tab: usize, try_no: u32, file: usize, ask: Ask },
    ToTab { tab: usize, try_no: u32, got: Got },
}

struct Tab {
    file: usize,
    /// The version of its last sure save (or of opening).
    version: String,
    saves: SaveLoop<Content>,
    screen: Vec<u8>,
    /// Everything it has had on screen.
    seen: Vec<Vec<u8>>,
    /// The request on its way: its content, itself, and when the tab stops waiting.
    doing: Option<(Content, Ask, f64)>,
    /// The versions its saves named in this try.
    named: Vec<String>,
    try_no: u32,
    token: Option<u32>,
    tried: Vec<Fingerprint>,
    /// It says "Saved" and nothing newer was typed.
    says_saved: bool,
    /// What is on screen was typed here, not read from the file.
    typed: bool,
    /// The last save was "not allowed": not tried again by itself.
    barred: bool,
}

struct World {
    rule: Rule,
    rng: Rng,
    now: f64,
    calm: bool,
    down_until: f64,
    files: Vec<Vec<Write>>,
    copies: BTreeMap<u32, usize>,
    mail: Vec<(f64, Mail)>,
    tabs: Vec<Tab>,
    count: u32,
    log: Vec<String>,
    wrong: Option<String>,
    /// Questions, conflicts, other people's saves, late saves refused, other people's restores, files
    /// read again, saves started again by hand: shows the model does its work.
    met: [u32; 7],
}

impl World {
    fn new(seed: u64, rule: Rule) -> World {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let start = b"start".to_vec();
        let tab = || Tab {
            file: 0,
            version: "1".into(),
            saves: SaveLoop::default(),
            screen: start.clone(),
            seen: vec![start.clone()],
            doing: None,
            named: vec![],
            try_no: 0,
            token: None,
            tried: vec![],
            says_saved: false,
            typed: false,
            barred: false,
        };
        let tabs = (0..=rng.below(2)).map(|_| tab()).collect();
        World {
            rule,
            rng,
            now: 0.0,
            calm: false,
            down_until: 0.0,
            files: vec![vec![Write { version: 1, by: OTHER, text: start }]],
            copies: BTreeMap::new(),
            mail: vec![],
            tabs,
            count: 1,
            log: vec![],
            wrong: None,
            met: [0; 7],
        }
    }

    fn note(&mut self, what: String) {
        self.log.push(format!("{:>4} {what}", self.now));
    }

    fn fail(&mut self, what: String) {
        self.note(format!("WRONG: {what}"));
        self.wrong.get_or_insert(what);
    }

    fn fresh(&mut self) -> u32 {
        self.count += 1;
        self.count
    }

    /// Puts mail on its way: lost, late or doubled until the calm.
    fn post(&mut self, mail: Mail) {
        let copies = match self.rng.below(8) {
            _ if self.calm => 1,
            0 | 1 => 0,
            2 => 2,
            _ => 1,
        };
        for _ in 0..copies {
            let late = if !self.calm && self.rng.one_in(3) { 90 } else { 4 };
            let at = self.now + 1.0 + self.rng.below(late) as f64;
            self.mail.push((at, mail.clone()));
        }
    }

    fn write(&mut self, file: usize, by: usize, text: Vec<u8>) -> String {
        let last = self.files[file].last().expect("never empty");
        let (last_by, last_text) = (last.by, words(&last.text));
        if by != OTHER {
            if last_by != by && !self.tabs[by].seen.contains(&last.text) {
                self.fail(format!("tab {by} overwrote {last_text}, which it never had"));
            }
            if self.tabs[by].says_saved && self.tabs[by].file == file {
                self.fail(format!("tab {by}: a late save landed over what it calls saved"));
            }
        }
        let version = self.fresh();
        self.note(format!("file {file} v{version} = {} by {by}", words(&text)));
        self.files[file].push(Write { version, by, text });
        version.to_string()
    }

    fn version(&self, file: usize) -> String {
        self.files[file].last().expect("never empty").version.to_string()
    }

    /// The server gets a request; `None`: it stops before answering.
    fn serve(&mut self, tab: usize, file: usize, ask: Ask) -> Option<Got> {
        if self.now < self.down_until {
            return Some(Got::None(NoAnswer::Network("refused".into())));
        }
        let luck = if self.calm { 99 } else { self.rng.below(30) };
        if luck == 0 {
            // Refused before anything is written.
            let status = [400, 401, 403, 404, 408, 413][self.rng.below(6) as usize];
            return Some(match ask {
                Ask::Holds(_) => Got::Told(Told::refused(status, true, "refused")),
                _ => Got::Save(status, None),
            });
        }
        let got = match ask {
            // Refused for another reason than a change ("being moved").
            Ask::Put { .. } if luck == 1 => Got::Save(409, None),
            Ask::Put { .. } if luck == 2 => Got::Save(500, None),
            Ask::Put { named, .. } if named != self.version(file) => {
                self.met[3] += 1;
                Got::Save(409, None)
            }
            Ask::Put { text, .. } => {
                let v = self.write(file, tab, text);
                match luck {
                    3 => Got::Save(500, None),
                    4 => Got::Save(200, None),
                    _ => Got::Save(200, Some(v)),
                }
            }
            Ask::Holds(prints) => {
                let now = self.files[file].iter().rev().take(1);
                let holds = now.map(|w| Fingerprint::of(&w.text)).find(|p| prints.contains(p));
                Got::Told(Told::Is { version: self.version(file), holds })
            }
            Ask::Copy { token, text } => match self.copies.get(&token) {
                Some(&file) => Got::Made { file, version: self.version(file), already: true },
                None => {
                    let (file, version) = (self.files.len(), self.fresh());
                    self.note(format!("copy {file} v{version} = {} by {tab}", words(&text)));
                    self.files.push(vec![Write { version, by: tab, text }]);
                    self.copies.insert(token, file);
                    Got::Made { file, version: version.to_string(), already: false }
                }
            },
        };
        if luck == 5 {
            // Stops after the write, before the answer; what it had sent out is gone too.
            self.note("server restarts".into());
            self.down_until = self.now + 10.0;
            self.mail.retain(|(_, m)| matches!(m, Mail::ToServer { .. }));
            return None;
        }
        Some(got)
    }

    fn send(&mut self, tab: usize, text: Content, ask: Ask, limit: f64) {
        let t = &mut self.tabs[tab];
        t.try_no += 1;
        t.doing = Some((text, ask.clone(), self.now + limit));
        let (try_no, file) = (t.try_no, t.file);
        let what = match &ask {
            Ask::Put { named, text } => format!("save {} over v{named}", words(text)),
            Ask::Holds(prints) => format!("ask about {}", prints.len()),
            Ask::Copy { token, .. } => format!("copy, token {token}"),
        };
        self.note(format!("tab {tab} file {file}: {what}"));
        self.post(Mail::ToServer { tab, try_no, file, ask });
    }

    fn start(&mut self, tab: usize, text: Content) {
        let t = &mut self.tabs[tab];
        t.says_saved = false;
        t.barred = false;
        t.named.clear();
        let step = match self.rule {
            Rule::Sure => t.saves.begin(&text, &t.version),
            Rule::Today => Step::Put(t.version.clone()),
        };
        self.act(tab, text, step);
    }

    fn act(&mut self, tab: usize, text: Content, step: Step) {
        let t = &mut self.tabs[tab];
        let file = t.file;
        match step {
            Step::Ask(prints) => {
                self.met[0] += 1;
                let limit = t.saves.ask_limit();
                self.send(tab, text, Ask::Holds(prints), limit);
            }
            Step::Put(named) => {
                let limit = t.saves.save_limit(text.bytes().len(), true);
                let again = t.named.contains(&named);
                t.named.push(named.clone());
                if again {
                    self.fail(format!("tab {tab} saves over v{named} twice in one try"));
                }
                if blind(&named) {
                    self.fail(format!("tab {tab} saves over any version"));
                }
                let ask = Ask::Put { named, text: text.bytes().to_vec() };
                self.send(tab, text, ask, limit);
            }
            Step::Saved(version) => {
                t.version = version.clone();
                t.says_saved = text.bytes() == t.screen;
                self.note(format!("tab {tab}: saved as v{version}"));
                if !self.files[file].iter().any(|w| w.version.to_string() == version && w.text == text.bytes()) {
                    self.fail(format!("tab {tab} says saved, but v{version} is something else"));
                }
                self.done(tab, Ok(()));
            }
            Step::Conflict => {
                let base = t.version.parse().unwrap_or(0);
                let token = t.token.unwrap_or(self.count + 1);
                t.token = Some(token);
                t.tried.push(text.print());
                self.count = self.count.max(token);
                self.met[1] += 1;
                if !self.files[file].iter().any(|w| w.version > base && w.by != tab) {
                    self.fail(format!("tab {tab} makes a copy, but nobody else saved"));
                }
                let ask = Ask::Copy { token, text: text.bytes().to_vec() };
                self.send(tab, text, ask, SMALL_SECS);
            }
            Step::Not(why) => {
                t.barred = matches!(why, Reply::NotAllowed(_));
                self.note(format!("tab {tab}: not saved, {why:?}"));
                self.done(tab, Err((text, why)));
            }
        }
    }

    fn done(&mut self, tab: usize, result: Result<(), (Content, Reply)>) {
        let saved = result.is_ok();
        match self.tabs[tab].saves.answered(result, self.now) {
            After::Send(next) => self.start(tab, next),
            After::Idle if saved && *self.tabs[tab].saves.status() != Status::Saved => {
                self.fail(format!("tab {tab}: saved, but the status does not say so"));
            }
            After::Idle => {}
        }
    }

    /// The tab reads its file again (none of its saves is on its way as far as it knows): what
    /// waited or failed is dropped, and a new conflict makes a new copy.
    fn read_again(&mut self, tab: usize) {
        let file = self.tabs[tab].file;
        let (version, text) = (self.version(file), self.files[file].last().expect("never empty").text.clone());
        self.met[5] += 1;
        self.note(format!("tab {tab} reads file {file} again: v{version}"));
        let t = &mut self.tabs[tab];
        t.saves.drop_pending();
        t.version = version;
        t.seen.push(text.clone());
        t.screen = text;
        t.token = None;
        t.tried.clear();
        (t.says_saved, t.typed, t.barred) = (false, false, false);
    }

    /// Saves what is on screen.
    fn save(&mut self, tab: usize) {
        let t = &mut self.tabs[tab];
        if let Some(text) = t.saves.queue(t.screen.clone().into()) {
            self.start(tab, text);
        }
    }

    /// Not saved, and it will not try again by itself.
    fn stopped(&self, tab: usize) -> bool {
        let t = &self.tabs[tab];
        t.barred && t.typed && !t.saves.unsaved()
    }

    /// The tab's request has its answer, or was given up.
    fn got(&mut self, tab: usize, got: Got) {
        let t = &mut self.tabs[tab];
        let Some((text, ask, _)) = t.doing.take() else { return };
        let step = match (ask, got) {
            (Ask::Put { named, .. }, got) => {
                let (answer, version) = match got {
                    Got::Save(status, version) => (Ok(status), version),
                    Got::None(why) => (Err(why), None),
                    other => unreachable!("{other:?}"),
                };
                match self.rule {
                    Rule::Sure => t.saves.heard(&text, &named, answer, version.as_deref(), "refused"),
                    Rule::Today => match (classify(answer.map_err(NoAnswer::why), "refused"), version) {
                        (Reply::Saved, Some(v)) => Step::Saved(v),
                        (Reply::Saved, None) => offline("no version"),
                        (Reply::Changed, _) => Step::Conflict,
                        (reply, _) => Step::Not(reply),
                    },
                }
            }
            (Ask::Holds(_), Got::Told(told)) => t.saves.told(&text, &t.version, told),
            (Ask::Holds(_), Got::None(why)) => t.saves.told(&text, &t.version, Told::Nothing(why)),
            (Ask::Copy { .. }, Got::Made { file, version, already }) => {
                t.file = file;
                t.token = None;
                let tried = std::mem::take(&mut t.tried);
                if already && self.rule == Rule::Sure {
                    t.saves.on_new_file(tried);
                    t.version = String::new();
                    return self.start(tab, text);
                }
                t.saves.on_new_file(vec![]);
                Step::Saved(version)
            }
            (Ask::Copy { .. }, Got::Save(status, _)) => Step::Not(classify(Ok(status), "refused")),
            (Ask::Copy { .. }, Got::None(why)) => offline(&why.why()),
            (ask, got) => unreachable!("{ask:?} {got:?}"),
        };
        self.act(tab, text, step);
    }

    fn deliver(&mut self) {
        while let Some(i) = self.mail.iter().position(|(at, _)| *at <= self.now) {
            match self.mail.swap_remove(i).1 {
                Mail::ToServer { tab, try_no, file, ask } => {
                    if let Some(got) = self.serve(tab, file, ask) {
                        self.post(Mail::ToTab { tab, try_no, got });
                    }
                }
                // Only the request it still waits for.
                Mail::ToTab { tab, try_no, got } if self.tabs[tab].try_no == try_no => self.got(tab, got),
                Mail::ToTab { .. } => {}
            }
        }
    }

    /// Types something new, or undoes to something it had before.
    fn edit(&mut self, tab: usize) {
        let n = self.fresh();
        let back = self.rng.below(self.tabs[tab].seen.len() as u64) as usize;
        let undo = self.rng.one_in(3);
        let t = &mut self.tabs[tab];
        let text = if undo { t.seen[back].clone() } else { format!("tab {tab} text {n}").into_bytes() };
        if text == t.screen {
            return;
        }
        t.screen = text.clone();
        t.seen.push(text.clone());
        (t.says_saved, t.typed) = (false, true);
        self.note(format!("tab {tab} types {}", words(&text)));
        self.save(tab);
    }

    fn second(&mut self) {
        self.now += 1.0;
        self.deliver();
        for tab in 0..self.tabs.len() {
            if self.tabs[tab].doing.as_ref().is_some_and(|d| d.2 <= self.now) {
                self.got(tab, Got::None(NoAnswer::Limit));
            }
            if let Some(text) = self.tabs[tab].saves.due(self.now) {
                self.start(tab, text);
            }
            if !self.calm && self.rng.one_in(15) {
                self.edit(tab);
            }
            if !self.calm && self.now >= self.down_until && !self.tabs[tab].saves.busy() && self.rng.one_in(80) {
                self.read_again(tab);
            }
            // The person saves once more; in the calm it is allowed again.
            if self.stopped(tab) && (self.calm || self.rng.one_in(5)) {
                self.met[6] += 1;
                self.save(tab);
            }
        }
    }

    fn run(mut self, others: bool) -> Result<[u32; 7], String> {
        for _ in 0..300 {
            self.second();
            if others && self.rng.one_in(60) {
                let (file, n) = (self.rng.below(self.files.len() as u64) as usize, self.fresh());
                self.met[2] += 1;
                let text = if self.rng.one_in(3) {
                    self.met[4] += 1;
                    let kept = self.rng.below(self.files[file].len() as u64) as usize;
                    self.files[file][kept].text.clone()
                } else {
                    format!("other {n}").into_bytes()
                };
                self.write(file, OTHER, text);
            }
        }
        self.calm = true;
        self.note("calm".into());
        let mut left = 3000;
        while left > 0 && (!self.mail.is_empty() || (0..self.tabs.len()).any(|t| self.tabs[t].saves.unsaved() || self.stopped(t))) {
            self.second();
            left -= 1;
        }
        for tab in 0..self.tabs.len() {
            let t = &self.tabs[tab];
            if t.typed && !t.says_saved {
                self.fail(format!("tab {tab}: its last text was never saved"));
            }
        }
        match self.wrong.take() {
            Some(what) => Err(format!("{what}: {}", self.log.join("; "))),
            None => Ok(self.met),
        }
    }
}

fn seeds(rule: Rule, others: bool) -> Result<[u32; 7], String> {
    let mut met = [0; 7];
    for seed in 1..=2000 {
        let one = World::new(seed, rule).run(others).map_err(|e| format!("seed {seed}, other people {others}: {e}"))?;
        for (all, n) in met.iter_mut().zip(one) {
            *all += n;
        }
    }
    Ok(met)
}

#[test]
fn no_order_of_lost_late_and_doubled_requests_loses_an_edit_or_makes_a_false_copy() {
    for others in [false, true] {
        let met = seeds(Rule::Sure, others).unwrap_or_else(|e| panic!("{e}"));
        // Not vacuous: it asked, late saves were refused, files were read again, saves "not allowed"
        // were started again; and with other people it did make copies, also after a restore.
        assert!(met[0] > 1000 && met[3] > 500 && met[5] > 1000 && met[6] > 10, "{met:?}");
        assert!(!others || (met[1] > 200 && met[2] > 1000 && met[4] > 1000), "{met:?}");
    }
}

#[test]
fn the_model_server_catches_the_rule_from_before() {
    let false_copy = |seed| World::new(seed, Rule::Today).run(false).is_err_and(|e| e.contains("nobody else saved"));
    assert!((1..=100).any(false_copy), "the model no longer shows the old fault");
}
