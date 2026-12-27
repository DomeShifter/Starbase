//! Grammar checking in Docs (web), through Starbase's server (`/api/grammar`, LanguageTool).
//!
//! WordCraft marks grammar issues in blue (spelling is a red wave) and its right-click menu shows
//! an issue's explanation and suggestions. The engine queues every English paragraph it lays out
//! and has no answer for (`layout::para::take_external_grammar_requests`); here they wait until
//! typing pauses (about a second), go to the server a few at a time, and the answers go back
//! (`put_external_grammar`), which marks them.
//!
//! While an edited paragraph waits for its answer, the findings of its previous version are
//! carried over (`starbase_grammar::map_findings`), so underlines don't blink on every key.
//! Nothing is asked while the document is view-only, signed out or the browser is offline; a
//! server without a grammar checker answers `"off": true` and nothing is marked, quietly.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use starbase_grammar::{BATCH, Dialect, Feeder, Finding, MAX_TEXT, State, map_findings};
use wordcraft_engine::layout::para as engine;

/// The server route.
const URL: &str = "/api/grammar";
/// Seconds without a new paragraph version before asking (typing has paused).
const PAUSE: f64 = 1.0;
/// Seconds to wait after a failed call (offline, busy, server error) before asking again.
const BACKOFF: f64 = 5.0;
/// Answered paragraphs kept to carry findings over to their next version.
const KNOWN: usize = 64;
/// How many answers the test hook keeps.
const RECENT: usize = 16;

type Inbox = Rc<RefCell<Option<Result<(u16, String), String>>>>;

#[derive(Default)]
pub struct Grammar {
    feeder: Feeder,
    dialect: Dialect,
    /// Handed out by the engine, waiting for typing to pause.
    waiting: Vec<String>,
    /// When the engine last handed out a paragraph (egui time, seconds).
    last_new: f64,
    /// No call before this time (after a failure).
    not_before: f64,
    inbox: Inbox,
    /// The latest answers, newest last: (paragraph, findings).
    known: VecDeque<(String, Vec<Finding>)>,
    /// Whether the last frame was allowed to ask (editable, signed in, online), for the test hook.
    allowed: bool,
    /// Some of `waiting` may be older versions of others.
    maybe_old: bool,
    /// The server said this person may not ask.
    refused: bool,
    /// The newest answers (paragraph, its findings' rules and byte ranges), for the test hook.
    recent: VecDeque<serde_json::Value>,
}

thread_local! {
    /// For the test hook's snapshot (`grammar`).
    static INFO: RefCell<serde_json::Value> = const { RefCell::new(serde_json::Value::Null) };
}

/// The test hook's `grammar` entry: on/off, the checker's state, and paragraph counts.
pub fn info() -> serde_json::Value {
    INFO.with(|i| i.borrow().clone())
}

fn online() -> bool {
    web_sys::window().is_none_or(|w| w.navigator().on_line())
}

impl Grammar {
    /// `on`: Starbase's spelling switch and its grammar switch are both on. `lang`: the one
    /// spelling language (`en-GB`, `en-US`…).
    pub fn new(on: bool, lang: &str) -> Grammar {
        // A language without grammar rules isn't checked as if it were English.
        let on = on && starbase_spell::Language::from_code(lang).unwrap_or_default().row().grammar.is_some();
        engine::set_external_grammar(on);
        let mut g = Grammar { dialect: Dialect::from_code(lang), ..Default::default() };
        g.feeder.ready();
        g.note(on);
        g
    }

    /// Once a frame: answers in, edited paragraphs queued, a batch out once typing pauses.
    /// `editable`: the document can be changed by this person (signed in, not view-only).
    /// `texts`: the paragraphs of the document as the checker reads them ([`texts`]).
    pub fn tick(&mut self, ctx: &egui::Context, editable: bool, texts: &dyn Fn() -> std::collections::HashSet<String>) {
        if !engine::external_grammar_enabled() {
            return;
        }
        let now = ctx.input(|i| i.time);
        let mut marked = false;
        let answer = self.inbox.borrow_mut().take();
        if let Some(answer) = answer {
            let found = match answer {
                Ok((200, body)) => self.feeder.receive(&body),
                // Signed out (or the session ended): nothing to mark, quietly.
                Ok((401 | 403, _)) => {
                    self.feeder.set_off();
                    self.refused = true;
                    Vec::new()
                }
                Ok((code, _)) => self.failed(&format!("server answered {code}"), now),
                Err(why) => self.failed(&why, now),
            };
            for (text, found) in found {
                marked = true;
                self.answer(text, found);
            }
        }
        for text in engine::take_external_grammar_requests(BATCH * 4) {
            // Too long to be worth the wait (a pasted wall of text): answered as clean.
            if text.len() > MAX_TEXT {
                engine::put_external_grammar(&text, Vec::new());
                continue;
            }
            // Maybe an older version of this paragraph still waits, maybe only one that is like it: see `prune`.
            self.maybe_old |= self.waiting.iter().any(|w| map_findings(w, &text, &[]).is_some());
            if let Some(carried) = self.known.iter().rev().find_map(|(old, f)| map_findings(old, &text, f))
                && !carried.is_empty()
            {
                marked = true;
                put(&text, carried);
            }
            self.waiting.push(text);
            self.last_new = now;
        }
        self.allowed = editable && online();
        match self.feeder.state() {
            State::Off | State::Failed => self.waiting.clear(),
            _ if self.waiting.is_empty() || !self.allowed => {}
            _ => {
                let due = (self.last_new + PAUSE).max(self.not_before);
                if now < due {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(due - now));
                } else if self.feeder.wants_work() {
                    if std::mem::take(&mut self.maybe_old) {
                        let now_there = texts();
                        self.waiting.retain(|w| {
                            let there = now_there.contains(w);
                            if !there {
                                // Asked for again should an undo bring it back.
                                engine::forget_external_grammar_request(w);
                            }
                            there
                        });
                    }
                    let n = BATCH.min(self.waiting.len());
                    let batch: Vec<String> = self.waiting.drain(..n).collect();
                    if let Some(body) = self.feeder.send(self.dialect, batch) {
                        let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
                        wasm_bindgen_futures::spawn_local(async move {
                            *inbox.borrow_mut() = Some(post(&body).await);
                            ctx.request_repaint();
                        });
                    }
                }
            }
        }
        if marked {
            // The engine lays the marked paragraphs out again on the next frame.
            ctx.request_repaint();
        }
        self.note(true);
    }

    /// A call that failed: its paragraphs wait again, and nothing is asked for a few seconds.
    fn failed(&mut self, why: &str, now: f64) -> Vec<(String, Vec<Finding>)> {
        let back = self.feeder.retry(why);
        self.waiting.splice(0..0, back);
        self.not_before = now + BACKOFF;
        Vec::new()
    }

    fn answer(&mut self, text: String, found: Vec<Finding>) {
        if self.recent.len() == RECENT {
            self.recent.pop_front();
        }
        let marks: Vec<_> = found.iter().map(|f| serde_json::json!({"rule": f.rule, "start": f.start, "end": f.end})).collect();
        self.recent.push_back(serde_json::json!({"text": text, "marks": marks}));
        put(&text, found.clone());
        if self.known.len() == KNOWN {
            self.known.pop_front();
        }
        self.known.push_back((text, found));
    }

    fn note(&self, on: bool) {
        use crate::spelling_panel::Grammar as Is;
        let f = &self.feeder;
        crate::spelling_panel::set_grammar(match f.state() {
            _ if !on => Is::None,
            // Signed out says "off" as well, but then there is a checker that wasn't asked.
            State::Off if !self.refused => Is::None,
            State::Off | State::Failed => Is::Failing,
            _ if !self.allowed || f.error.is_some() => Is::Failing,
            _ => Is::Answering,
        });
        let v = serde_json::json!({
            "on": on, "via": "server", "dialect": self.dialect.code(), "state": f.state().name(), "allowed": self.allowed,
            "sent": f.sent, "answered": f.answered, "findings": f.findings, "waiting": self.waiting.len(), "error": f.error,
            "recent": self.recent,
        });
        INFO.with(|i| *i.borrow_mut() = v);
    }
}

/// Every paragraph of `doc` as the checker is asked about it.
pub fn texts(doc: &wordcraft_doc::Document) -> std::collections::HashSet<String> {
    use wordcraft_doc::StoryRef;
    let stories = std::iter::once(StoryRef::Body).chain(doc.parts.keys().map(|id| StoryRef::Part(*id)));
    stories.flat_map(|st| doc.para_paths(st).into_iter().filter_map(move |p| doc.para(st, &p)).map(engine::proof_text).collect::<Vec<_>>()).collect()
}

fn put(text: &str, found: Vec<Finding>) {
    let issues =
        found.into_iter().map(|f| engine::ExternalIssue { start: f.start, end: f.end, message: f.message, suggestions: f.suggestions }).collect();
    engine::put_external_grammar(text, issues);
}

/// POST to the grammar route: (status, body), or why it could not be reached.
async fn post(body: &str) -> Result<(u16, String), String> {
    use wasm_bindgen::JsCast;
    let js = |e: wasm_bindgen::JsValue| format!("{e:?}");
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    let headers = web_sys::Headers::new().map_err(js)?;
    headers.set("Content-Type", "application/json").map_err(js)?;
    init.set_headers(&headers);
    init.set_body(&wasm_bindgen::JsValue::from_str(body));
    let req = web_sys::Request::new_with_str_and_init(URL, &init).map_err(js)?;
    let w = web_sys::window().ok_or("no window")?;
    let resp: web_sys::Response = wasm_bindgen_futures::JsFuture::from(w.fetch_with_request(&req))
        .await
        .map_err(|_| "the server can't be reached".to_string())?
        .dyn_into()
        .map_err(js)?;
    let text = wasm_bindgen_futures::JsFuture::from(resp.text().map_err(js)?).await.map_err(js)?;
    Ok((resp.status(), text.as_string().unwrap_or_default()))
}
