//! Grammar checking for the Starbase apps: the small part each app carries.
//!
//! The checker itself (Harper, crates/grammar-worker) is one separate wasm file served at
//! `/spell/grammar/`, started in a background worker the first time an app has text to check and
//! then cached by the browser. An app never waits for it: it hands paragraphs over
//! ([`Feeder::send`]), carries on, and marks the findings when the answer arrives
//! ([`Feeder::receive`]). This crate holds what both sides share: [`Finding`], the rule policy
//! ([`RULES_OFF`], [`KINDS_OFF`]) and the messages (JSON text, so the worker needs no shared memory).
//!
//! Spelling is not done here: starbase-spell stays the one spell checker.

#[cfg(all(feature = "web", target_arch = "wasm32"))]
pub mod web;

use serde_json::{Value, json};

/// Where the worker script is served (one copy for all apps, next to the spelling files).
pub const WORKER_URL: &str = "/spell/grammar/worker.js";

/// Rules switched off by name (2026-11-29). `SpellCheck`: starbase-spell is our speller.
/// `PronounVerbAgreement` marks the British past tenses "She learnt" and "He spilt";
/// `CompoundNouns` turns "the car goes" into "cargoes". Both to be reported to Harper.
pub const RULES_OFF: &[&str] = &["SpellCheck", "PronounVerbAgreement", "CompoundNouns"];

/// Kinds of finding not shown: advice, not mistakes. (A later "Style advice" switch turns them on.)
pub const KINDS_OFF: &[&str] = &["Style", "Redundancy", "WordChoice", "Enhancement", "Readability", "Spelling"];

/// Rules shown although Harper files them under a hidden kind: plain mistakes, not advice.
/// `ModalOf` is "could of" for "could have" (kind WordChoice).
pub const RULES_KEPT: &[&str] = &["ModalOf"];

/// Whether a finding of `rule`, of Harper's `kind`, is shown.
pub fn shown(rule: &str, kind: &str) -> bool {
    RULES_KEPT.contains(&rule) || !KINDS_OFF.contains(&kind)
}

/// A paragraph longer than this (bytes) is not sent: it is answered at once with no findings.
pub const MAX_TEXT: usize = 20_000;

/// How many paragraphs go to the worker in one message.
pub const BATCH: usize = 8;

/// The English being checked. Follows Starbase's one spelling choice; British unless set to US.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Dialect {
    #[default]
    British,
    American,
}

impl Dialect {
    /// From a language code such as `en-GB` or `en-US` (any case); British for anything else.
    pub fn from_code(code: &str) -> Dialect {
        if code.eq_ignore_ascii_case("en-US") { Dialect::American } else { Dialect::British }
    }

    pub fn code(self) -> &'static str {
        match self {
            Dialect::British => "en-GB",
            Dialect::American => "en-US",
        }
    }
}

/// One thing the checker found in a paragraph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// Byte range in the paragraph's text, on character boundaries.
    pub start: usize,
    pub end: usize,
    /// One line for the right-click menu.
    pub message: String,
    /// What to put in place of `start..end`, best first.
    pub suggestions: Vec<String>,
    /// The rule's name (for "stop checking this rule" later).
    pub rule: String,
}

impl Finding {
    fn to_json(&self) -> Value {
        json!({"start": self.start, "end": self.end, "message": self.message, "suggestions": self.suggestions, "rule": self.rule})
    }

    fn from_json(v: &Value) -> Option<Finding> {
        Some(Finding {
            start: usize::try_from(v.get("start")?.as_u64()?).ok()?,
            end: usize::try_from(v.get("end")?.as_u64()?).ok()?,
            message: v.get("message")?.as_str()?.to_string(),
            suggestions: v.get("suggestions")?.as_array()?.iter().filter_map(|s| s.as_str().map(str::to_string)).collect(),
            rule: v.get("rule").and_then(Value::as_str).unwrap_or("").to_string(),
        })
    }

    /// Whether the range is a real, non-empty piece of `text`.
    pub fn fits(&self, text: &str) -> bool {
        self.start < self.end && self.end <= text.len() && text.is_char_boundary(self.start) && text.is_char_boundary(self.end)
    }
}

/// App to worker: check these paragraphs.
pub fn request_json(id: u64, dialect: Dialect, texts: &[String]) -> String {
    json!({"id": id, "dialect": dialect.code(), "texts": texts}).to_string()
}

/// Worker side: reads [`request_json`].
pub fn parse_request(msg: &str) -> Option<(u64, Dialect, Vec<String>)> {
    let v: Value = serde_json::from_str(msg).ok()?;
    let texts = v.get("texts")?.as_array()?.iter().map(|t| t.as_str().map(str::to_string)).collect::<Option<Vec<_>>>()?;
    Some((v.get("id")?.as_u64()?, Dialect::from_code(v.get("dialect").and_then(Value::as_str).unwrap_or("")), texts))
}

/// The language a [`request_json`] names, as it is written there; `None` when it names none.
pub fn request_language(msg: &str) -> Option<String> {
    let v: Value = serde_json::from_str(msg).ok()?;
    v.get("dialect")?.as_str().filter(|c| !c.is_empty()).map(str::to_string)
}

/// Worker to app: the findings for each paragraph of request `id`, in the same order.
pub fn reply_json(id: u64, results: &[Vec<Finding>]) -> String {
    let results: Vec<Vec<Value>> = results.iter().map(|r| r.iter().map(Finding::to_json).collect()).collect();
    json!({"id": id, "results": results}).to_string()
}

/// Worker to app: it has started and can take requests.
pub fn ready_json() -> String {
    json!({"ready": true}).to_string()
}

/// Worker (or its loader script) to app: it cannot work.
pub fn error_json(what: &str) -> String {
    json!({"error": what}).to_string()
}

/// A message from the worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Ready,
    Results { id: u64, results: Vec<Vec<Finding>> },
    Error(String),
}

pub fn parse_reply(msg: &str) -> Option<Reply> {
    let v: Value = serde_json::from_str(msg).ok()?;
    if let Some(e) = v.get("error") {
        return Some(Reply::Error(e.as_str().unwrap_or("unknown error").to_string()));
    }
    if v.get("ready").and_then(Value::as_bool) == Some(true) {
        return Some(Reply::Ready);
    }
    let results = v
        .get("results")?
        .as_array()?
        .iter()
        .map(|r| Some(r.as_array()?.iter().filter_map(Finding::from_json).collect()))
        .collect::<Option<Vec<_>>>()?;
    Some(Reply::Results { id: v.get("id")?.as_u64()?, results })
}

/// The findings of `old` carried over to `new`, an edited version of the same paragraph, while
/// `new` waits for its own answer (so the underlines don't blink off on every key). The edit is
/// taken as one changed stretch between the longest common start and end: findings wholly before
/// it keep their place, findings wholly after it move by the change in length, findings touching
/// it are dropped. `None` when the two texts share too little to be the same paragraph.
pub fn map_findings(old: &str, new: &str, found: &[Finding]) -> Option<Vec<Finding>> {
    let (ob, nb) = (old.as_bytes(), new.as_bytes());
    let mut pre = ob.iter().zip(nb).take_while(|(a, b)| a == b).count();
    while !old.is_char_boundary(pre) || !new.is_char_boundary(pre) {
        pre -= 1;
    }
    let room = old.len().min(new.len()) - pre;
    let mut suf = ob.iter().rev().zip(nb.iter().rev()).take(room).take_while(|(a, b)| a == b).count();
    while !old.is_char_boundary(old.len() - suf) || !new.is_char_boundary(new.len() - suf) {
        suf -= 1;
    }
    if (pre + suf) * 2 < old.len().max(new.len()) {
        return None;
    }
    let (old_end, new_end) = (old.len() - suf, new.len() - suf);
    // A finding right next to the edit goes too when the edit joins its word ("a" -> "an").
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let before_ok = !word(new[pre..].chars().next());
    let after_ok = !word(new[..new_end].chars().next_back());
    let carried = found.iter().filter_map(|f| {
        if f.end < pre || f.end == pre && before_ok {
            Some(f.clone())
        } else if f.start > old_end || f.start == old_end && after_ok {
            Some(Finding { start: f.start - old_end + new_end, end: f.end - old_end + new_end, ..f.clone() })
        } else {
            None
        }
        // The same words must sit under the moved range (an edit can't make it point elsewhere).
        .filter(|m| f.fits(old) && m.fits(new) && old[f.start..f.end] == new[m.start..m.end])
    });
    Some(carried.collect())
}

/// Where the worker is, as the test hooks show it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Not started: nothing has needed checking yet.
    #[default]
    Idle,
    /// Started; the wasm file is loading.
    Loading,
    Ready,
    /// Could not load or crashed: grammar stays unmarked for this visit, nothing else is affected.
    Failed,
    /// The server has no grammar checker (its reply said `"off": true`): nothing is marked and
    /// nothing more is asked this visit. Not an error.
    Off,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::Idle => "idle",
            State::Loading => "loading",
            State::Ready => "ready",
            State::Failed => "failed",
            State::Off => "off",
        }
    }
}

/// The app's side of the conversation, without the browser: one batch in flight at a time, each
/// answer matched to the paragraphs it was asked about. `web::Checker` drives it with a real worker.
#[derive(Debug, Default)]
pub struct Feeder {
    state: State,
    next_id: u64,
    in_flight: Option<(u64, Vec<String>)>,
    /// Paragraphs sent and answered so far (test hooks).
    pub sent: u64,
    pub answered: u64,
    pub findings: u64,
    pub error: Option<String>,
}

impl Feeder {
    pub fn state(&self) -> State {
        self.state
    }

    /// The worker was created; its wasm is loading.
    pub fn started(&mut self) {
        if self.state == State::Idle {
            self.state = State::Loading;
        }
    }

    /// Whether [`Feeder::send`] may be called now.
    pub fn wants_work(&self) -> bool {
        self.state == State::Ready && self.in_flight.is_none()
    }

    /// The message for the worker asking about `texts`; `None` while it is busy or not ready, or
    /// for an empty batch.
    pub fn send(&mut self, dialect: Dialect, texts: Vec<String>) -> Option<String> {
        if !self.wants_work() || texts.is_empty() {
            return None;
        }
        self.next_id = self.next_id.wrapping_add(1);
        let msg = request_json(self.next_id, dialect, &texts);
        self.sent = self.sent.saturating_add(texts.len() as u64);
        self.in_flight = Some((self.next_id, texts));
        Some(msg)
    }

    /// A message from the worker: the (paragraph, findings) pairs it answers, if any. Findings
    /// that are not a real range of their paragraph are dropped. An error fails the checker and
    /// answers what was in flight with nothing, so no paragraph waits for ever.
    pub fn receive(&mut self, msg: &str) -> Vec<(String, Vec<Finding>)> {
        // The server route answers `"off": true` (with empty results) when it has no checker.
        let off = serde_json::from_str::<Value>(msg).ok().and_then(|v| v.get("off")?.as_bool()) == Some(true);
        let answered = self.answered;
        let out = self.receive_reply(msg);
        if off && self.state != State::Failed {
            self.state = State::Off;
        } else if self.answered != answered {
            // It answers again after a failed call.
            self.error = None;
        }
        out
    }

    fn receive_reply(&mut self, msg: &str) -> Vec<(String, Vec<Finding>)> {
        match parse_reply(msg) {
            Some(Reply::Ready) => {
                if self.state != State::Failed {
                    self.state = State::Ready;
                }
                Vec::new()
            }
            Some(Reply::Results { id, results }) => {
                let Some((_, texts)) = self.in_flight.take_if(|(want, texts)| *want == id && texts.len() == results.len()) else {
                    return Vec::new();
                };
                self.answered = self.answered.saturating_add(texts.len() as u64);
                let out: Vec<(String, Vec<Finding>)> = texts
                    .into_iter()
                    .zip(results)
                    .map(|(text, found)| {
                        let found: Vec<Finding> = found.into_iter().filter(|f| f.fits(&text)).collect();
                        (text, found)
                    })
                    .collect();
                self.findings = self.findings.saturating_add(out.iter().map(|(_, f)| f.len() as u64).sum());
                out
            }
            Some(Reply::Error(e)) => self.fail(&e),
            None => Vec::new(),
        }
    }

    /// The worker cannot work (failed to load, crashed).
    /// No checker for this visit (signed out, or the server has none): not an error.
    pub fn set_off(&mut self) {
        self.in_flight = None;
        self.state = State::Off;
    }

    /// For a checker that needs no start-up (the server route): ready straight away.
    pub fn ready(&mut self) {
        if self.state == State::Idle {
            self.state = State::Ready;
        }
    }

    /// The batch in flight could not be answered this time (offline, busy, server error): its
    /// paragraphs come back to be asked again later, and the feeder stays ready.
    pub fn retry(&mut self, why: &str) -> Vec<String> {
        self.error = Some(why.to_string());
        self.in_flight.take().map(|(_, texts)| texts).unwrap_or_default()
    }

    pub fn fail(&mut self, why: &str) -> Vec<(String, Vec<Finding>)> {
        self.state = State::Failed;
        self.error = Some(why.to_string());
        self.in_flight.take().map(|(_, texts)| texts.into_iter().map(|t| (t, Vec::new())).collect()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(start: usize, end: usize) -> Finding {
        Finding { start, end, message: "Did you mean \"were\"?".into(), suggestions: vec!["were".into()], rule: "WasWere".into() }
    }

    #[test]
    fn findings_follow_edits() {
        let old = "Their is a apple. We was here.";
        let found = [finding(0, 5), finding(9, 10), finding(21, 24)];
        let words = |text: &str, f: &[Finding]| f.iter().map(|x| text[x.start..x.end].to_string()).collect::<Vec<_>>();
        // (new text, the words still underlined)
        for (new, want) in [
            (old, vec!["Their", "a", "was"]),
            ("Their is a apple. Then we was here.", vec!["Their", "a", "was"]),
            ("Their is a apple! We was here.", vec!["Their", "a", "was"]),
            ("Hello. Their is a apple. We was here.", vec!["Their", "a", "was"]),
            ("Their is a red apple. We was here.", vec!["Their", "a", "was"]),
            ("There is a apple. We was here.", vec!["a", "was"]),
            ("Their is an apple. We was here.", vec!["Their", "was"]),
            ("Their is a apple. We were here.", vec!["Their", "a"]),
            ("Their is a äpple. We was here.", vec!["Their", "a", "was"]),
        ] {
            let got = map_findings(old, new, &found).expect(new);
            assert_eq!(words(new, &got), want, "{new}");
            assert!(got.iter().all(|f| f.fits(new)));
        }
        assert_eq!(map_findings(old, "Something else entirely.", &found), None, "a different paragraph");
        assert_eq!(map_findings("", "", &[]), Some(vec![]));
    }

    #[test]
    fn server_off_and_retry() {
        let mut f = Feeder::default();
        f.ready();
        assert!(f.wants_work());
        let msg = f.send(Dialect::British, vec!["We was here.".into()]).unwrap();
        let id = parse_request(&msg).unwrap().0;
        assert_eq!(f.retry("offline"), vec!["We was here.".to_string()]);
        assert!(f.wants_work(), "a failed call does not stop checking");
        f.send(Dialect::British, vec!["We was here.".into()]).unwrap();
        let reply = format!(r#"{{"id":{},"results":[[]],"off":true}}"#, id + 1);
        assert_eq!(f.receive(&reply), vec![("We was here.".to_string(), vec![])]);
        assert_eq!(f.state(), State::Off);
        assert!(!f.wants_work());
        assert_eq!(f.error, Some("offline".into()));
    }

    /// After a failed call the error stands until a real answer: one for an older question doesn't count.
    #[test]
    fn an_answer_ends_the_error_of_a_failed_call() {
        let mut f = Feeder::default();
        f.ready();
        let old = parse_request(&f.send(Dialect::British, vec!["One.".into()]).unwrap()).unwrap().0;
        f.retry("offline");
        let new = parse_request(&f.send(Dialect::British, vec!["One.".into()]).unwrap()).unwrap().0;
        f.receive(&format!(r#"{{"id":{old},"results":[[]]}}"#));
        assert_eq!(f.error, Some("offline".into()));
        assert_eq!(f.receive(&format!(r#"{{"id":{new},"results":[[]]}}"#)).len(), 1);
        assert_eq!(f.error, None);
    }

    #[test]
    fn dialect_is_british_unless_us() {
        for (code, want) in [
            ("en-GB", Dialect::British),
            ("en-US", Dialect::American),
            ("en-us", Dialect::American),
            ("", Dialect::British),
            ("fr", Dialect::British),
        ] {
            assert_eq!(Dialect::from_code(code), want, "{code}");
        }
        assert_eq!(Dialect::from_code(Dialect::American.code()), Dialect::American);
        assert_eq!(Dialect::default(), Dialect::British);
    }

    #[test]
    fn mistakes_are_shown_and_advice_is_not() {
        for (rule, kind, want) in [
            ("TheirToTheyre", "Grammar", true),
            ("PronounInflectionBe", "Agreement", true),
            ("CommaFixes", "Punctuation", true),
            ("AnA", "Miscellaneous", true),
            ("ModalOf", "WordChoice", true),
            ("CondenseAllThe", "Redundancy", false),
            ("SomeStyleRule", "Style", false),
            ("SomeWordRule", "WordChoice", false),
            ("SomeSpellingRule", "Spelling", false),
        ] {
            assert_eq!(shown(rule, kind), want, "{rule} / {kind}");
        }
    }

    #[test]
    fn messages_round_trip() {
        let texts = vec!["We was here.".to_string(), "Fine \"quoted\" é.".to_string()];
        assert_eq!(parse_request(&request_json(7, Dialect::American, &texts)), Some((7, Dialect::American, texts)));
        let results = vec![vec![finding(3, 6)], vec![]];
        assert_eq!(parse_reply(&reply_json(7, &results)), Some(Reply::Results { id: 7, results }));
        assert_eq!(parse_reply(&ready_json()), Some(Reply::Ready));
        assert_eq!(parse_reply(&error_json("no wasm")), Some(Reply::Error("no wasm".into())));
        assert_eq!(parse_reply("not json"), None);
        assert_eq!(parse_request(r#"{"id":1,"texts":[1]}"#), None);
    }

    #[test]
    fn feeder_sends_one_batch_at_a_time_and_matches_answers() {
        let mut f = Feeder::default();
        assert_eq!(f.send(Dialect::British, vec!["a".into()]), None, "not started");
        f.started();
        assert_eq!((f.state(), f.wants_work()), (State::Loading, false));
        assert!(f.receive(&ready_json()).is_empty());
        assert!(f.wants_work());
        assert_eq!(f.send(Dialect::British, Vec::new()), None, "nothing to ask");
        let msg = f.send(Dialect::British, vec!["We was here.".into(), "Fine.".into()]).expect("sent");
        let (id, dialect, texts) = parse_request(&msg).expect("a request");
        assert_eq!((dialect, texts.len()), (Dialect::British, 2));
        assert_eq!(f.send(Dialect::British, vec!["later".into()]), None, "busy");
        // A stale or wrong-sized answer is ignored; 9..99 and 0..0 are not ranges of the text.
        assert!(f.receive(&reply_json(id.wrapping_add(1), &[vec![], vec![]])).is_empty());
        assert!(f.receive(&reply_json(id, &[vec![]])).is_empty());
        let got = f.receive(&reply_json(id, &[vec![finding(3, 6), finding(9, 99), finding(0, 0)], vec![]]));
        assert_eq!(got, vec![("We was here.".to_string(), vec![finding(3, 6)]), ("Fine.".to_string(), vec![])]);
        assert_eq!((f.sent, f.answered, f.findings), (2, 2, 1));
        assert!(f.wants_work());
    }

    #[test]
    fn an_error_answers_what_was_waiting_and_stops() {
        let mut f = Feeder::default();
        f.started();
        f.receive(&ready_json());
        f.send(Dialect::British, vec!["one".into(), "two".into()]).expect("sent");
        let got = f.receive(&error_json("out of memory"));
        assert_eq!(got, vec![("one".to_string(), vec![]), ("two".to_string(), vec![])]);
        assert_eq!((f.state(), f.wants_work(), f.error.as_deref()), (State::Failed, false, Some("out of memory")));
        assert!(f.receive(&ready_json()).is_empty());
        assert_eq!(f.state(), State::Failed, "stays failed");
    }
}
