//! Grammar checking in Docs (web).
//!
//! WordCraft marks grammar issues in blue (a double underline; spelling is a red wave) and its
//! right-click menu shows an issue's explanation and suggestions. Built in it only knows five
//! simple rules. This module adds Starbase's shared checker (Harper, crate starbase-grammar): the
//! engine queues every English paragraph it lays out and has no answer for
//! (`layout::para::take_external_grammar_requests`); here they go to the background worker a few
//! at a time, and the answers go back (`put_external_grammar`), which marks them.
//!
//! Typing never waits: the checker is a separate wasm file fetched on first use and runs in a
//! worker; the page thread only posts and reads short messages, once a frame.

use starbase_grammar::{BATCH, Dialect, MAX_TEXT, State, web::Checker};
use wordcraft_engine::layout::para as engine;

#[derive(Default)]
pub struct Grammar {
    checker: Checker,
    dialect: Dialect,
    /// Handed out by the engine, waiting for the worker to be ready.
    waiting: Vec<String>,
    /// The newest answers (paragraph, its findings' rules and byte ranges), for the test hook:
    /// the counts below only ever grow, so "this text is clean" needs the answer itself.
    recent: std::collections::VecDeque<serde_json::Value>,
}

/// How many answers the test hook keeps.
const RECENT: usize = 16;

thread_local! {
    /// For the test hook's snapshot (`grammar`).
    static INFO: std::cell::RefCell<serde_json::Value> = const { std::cell::RefCell::new(serde_json::Value::Null) };
}

/// The test hook's `grammar` entry: on/off, the worker's state, and paragraph counts.
pub fn info() -> serde_json::Value {
    INFO.with(|i| i.borrow().clone())
}

impl Grammar {
    /// `on`: Starbase's spelling switch and its grammar switch are both on. `lang`: the one
    /// spelling language (`en-GB` or `en-US`).
    pub fn new(on: bool, lang: &str) -> Grammar {
        engine::set_external_grammar(on);
        let g = Grammar { dialect: Dialect::from_code(lang), ..Default::default() };
        g.note(on);
        g
    }

    /// Once a frame: answers in, the next few paragraphs out.
    pub fn tick(&mut self, ctx: &egui::Context) {
        if !engine::external_grammar_enabled() {
            return;
        }
        let mut marked = false;
        for (text, found) in self.checker.poll() {
            marked |= !found.is_empty();
            if self.recent.len() == RECENT {
                self.recent.pop_front();
            }
            let marks: Vec<_> = found.iter().map(|f| serde_json::json!({"rule": f.rule, "start": f.start, "end": f.end})).collect();
            self.recent.push_back(serde_json::json!({"text": text, "marks": marks}));
            let issues = found
                .into_iter()
                .map(|f| engine::ExternalIssue { start: f.start, end: f.end, message: f.message, suggestions: f.suggestions })
                .collect();
            engine::put_external_grammar(&text, issues);
        }
        if self.waiting.is_empty() {
            for text in engine::take_external_grammar_requests(BATCH) {
                // Too long to be worth the wait (a pasted wall of text): answered as clean.
                if text.len() > MAX_TEXT {
                    engine::put_external_grammar(&text, Vec::new());
                } else {
                    self.waiting.push(text);
                }
            }
        }
        if !self.waiting.is_empty() {
            match self.checker.state() {
                // First use: fetch and start the checker in the background.
                State::Idle => {
                    let ctx = ctx.clone();
                    self.checker.start(move || ctx.request_repaint());
                }
                State::Ready if self.checker.wants_work() => {
                    if let Err(back) = self.checker.check(self.dialect, std::mem::take(&mut self.waiting)) {
                        self.waiting = back;
                    }
                }
                // No checker this visit: nothing is marked, and nothing is left asking.
                State::Failed => {
                    for text in self.waiting.drain(..) {
                        engine::put_external_grammar(&text, Vec::new());
                    }
                    ctx.request_repaint();
                }
                State::Loading | State::Ready => {}
            }
        }
        if marked {
            // The engine lays the marked paragraphs out again on the next frame.
            ctx.request_repaint();
        }
        self.note(true);
    }

    fn note(&self, on: bool) {
        let f = self.checker.feeder();
        let v = serde_json::json!({
            "on": on, "dialect": self.dialect.code(), "state": self.checker.state().name(),
            "sent": f.sent, "answered": f.answered, "findings": f.findings, "waiting": self.waiting.len(), "error": f.error,
            "recent": self.recent,
        });
        INFO.with(|i| *i.borrow_mut() = v);
    }
}
