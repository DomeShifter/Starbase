//! `window.stardocs`: a test hook so AI agents and scripts can drive and inspect the app without
//! clicking at pixel positions in screenshots. Only installed when the page URL has a `test`
//! parameter (`?test` or `&test`); normal visits never see it. How to use it: `TESTING.md`.
//!
//! JavaScript runs outside egui's frame, so each call only queues a request and asks for a
//! repaint; [`TestHook::process`] answers the queue at the start of the next frame and writes each
//! answer to `stardocs.last` (`{"ok": value}` or `{"err": "message"}`), `stardocs.done` (the
//! request number) and a short history that `stardocs.wait(n)` reads.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use serde_json::{Value, json};
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;
use wordcraft_ui_egui::WordApp;

use crate::server::Link;
use crate::shell::Shell;

/// Most document text a snapshot carries, in bytes.
const MAX_TEXT: usize = 100 * 1024;
/// How many answers `stardocs.wait` can still find.
const KEEP_RESULTS: usize = 64;
/// How long `stardocs.wait` waits for an answer, in milliseconds.
const WAIT_MS: i32 = 10_000;
/// How often `stardocs.wait` looks for the answer, in milliseconds (about a frame).
const POLL_MS: i32 = 16;

/// One queued call from the page.
enum Request {
    /// A WordCraft command id, `ui.dialog:<name>`, or a StarDocs `stardocs.*` menu id.
    Run(String, Value),
    /// A snapshot of the app and document.
    State,
    /// Text typed at the caret.
    Type(String),
    /// One named key (Enter, Tab, Backspace, Delete, arrows, Home, End).
    Key(String),
}

type Queue = Rc<RefCell<VecDeque<(u32, Request)>>>;
type Results = Rc<RefCell<BTreeMap<u32, Value>>>;

/// The queue the page fills and the answers it reads back.
pub struct TestHook {
    queue: Queue,
    results: Results,
    object: js_sys::Object,
    ctx: egui::Context,
}

impl TestHook {
    /// Puts `window.stardocs` on the page when the URL asks for it (`test` parameter).
    pub fn install(ctx: &egui::Context) -> Option<Self> {
        let window = web_sys::window()?;
        let search = window.location().search().ok()?;
        if !web_sys::UrlSearchParams::new_with_str(&search).ok()?.has("test") {
            return None;
        }
        let queue: Queue = Rc::default();
        let results: Results = Rc::default();
        let next = Rc::new(RefCell::new(0u32));
        let object = js_sys::Object::new();
        let push = {
            let queue = queue.clone();
            let ctx = ctx.clone();
            move |request: Request| -> u32 {
                let mut n = next.borrow_mut();
                *n += 1;
                queue.borrow_mut().push_back((*n, request));
                ctx.request_repaint();
                *n
            }
        };
        let push = Rc::new(push);
        let run = {
            let push = push.clone();
            Closure::<dyn Fn(String, JsValue) -> u32>::new(move |id: String, params: JsValue| push(Request::Run(id, params_json(&params))))
        };
        let state = {
            let push = push.clone();
            Closure::<dyn Fn() -> u32>::new(move || push(Request::State))
        };
        let type_text = {
            let push = push.clone();
            Closure::<dyn Fn(String) -> u32>::new(move |text: String| push(Request::Type(text)))
        };
        let key = {
            let push = push.clone();
            Closure::<dyn Fn(String) -> u32>::new(move |name: String| push(Request::Key(name)))
        };
        let wait = {
            let results = results.clone();
            Closure::<dyn Fn(u32) -> js_sys::Promise>::new(move |n: u32| {
                let results = results.clone();
                wasm_bindgen_futures::future_to_promise(async move {
                    let mut waited = 0;
                    loop {
                        if let Some(v) = results.borrow().get(&n) {
                            return Ok(JsValue::from_str(&v.to_string()));
                        }
                        if waited >= WAIT_MS {
                            return Ok(JsValue::from_str(&json!({"err": format!("no answer to request {n} within {WAIT_MS} ms")}).to_string()));
                        }
                        sleep(POLL_MS).await;
                        waited += POLL_MS;
                    }
                })
            })
        };
        let set = |name: &str, value: &JsValue| {
            if let Err(e) = js_sys::Reflect::set(&object, &JsValue::from_str(name), value) {
                log::warn!("test hook: cannot set stardocs.{name}: {e:?}");
            }
        };
        set("run", run.as_ref());
        set("state", state.as_ref());
        set("type", type_text.as_ref());
        set("key", key.as_ref());
        set("wait", wait.as_ref());
        set("done", &JsValue::from(0));
        set("last", &JsValue::NULL);
        // `crash(how)`: stops the app for real, to see what the page says then (card 403).
        starbase_design::crash::install_test(ctx, &object);
        // The functions live as long as the page.
        run.forget();
        state.forget();
        type_text.forget();
        key.forget();
        wait.forget();
        if let Err(e) = js_sys::Reflect::set(&window, &JsValue::from_str("stardocs"), &object) {
            log::warn!("test hook: cannot install window.stardocs: {e:?}");
            return None;
        }
        log::info!("test hook: window.stardocs is on");
        Some(Self { queue, results, object, ctx: ctx.clone() })
    }

    /// Answers every queued request. Call at the start of `WebShell::ui`, before the shell draws.
    pub fn process(&self, app: &mut WordApp, shell: &mut Shell, link: Option<&Link>) {
        loop {
            // Take one at a time: a command may not hold the queue while the page adds to it.
            let Some((n, request)) = self.queue.borrow_mut().pop_front() else { break };
            let answer = match request {
                Request::Run(id, params) => {
                    starbase_design::settings_sync::test_run(&id, &params).unwrap_or_else(|| run(app, shell, link, &id, params))
                }
                Request::State => {
                    let mut v = with_settings(snapshot(app, shell, link, &self.ctx));
                    v["tables"] = crate::pasting::tables_state(&app.session.doc);
                    v["unit"] = app.session.units().suffix().trim().into();
                    Ok(v)
                }
                Request::Type(text) => app.run("text.insert", json!({ "text": text })),
                Request::Key(name) => match key_command(&name) {
                    Some(id) => app.run(id, json!({})),
                    None => Err(format!("unknown key `{name}`")),
                },
            };
            let answer = match answer {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            let js = js_sys::JSON::parse(&answer.to_string()).unwrap_or(JsValue::NULL);
            let mut results = self.results.borrow_mut();
            results.insert(n, answer);
            while results.len() > KEEP_RESULTS {
                results.pop_first();
            }
            drop(results);
            for (name, value) in [("last", js), ("done", JsValue::from(n))] {
                if let Err(e) = js_sys::Reflect::set(&self.object, &JsValue::from_str(name), &value) {
                    log::warn!("test hook: cannot set stardocs.{name}: {e:?}");
                }
            }
        }
    }
}

/// Runs one command id as the menus would, but hands back its result or error.
fn run(app: &mut WordApp, shell: &mut Shell, link: Option<&Link>, id: &str, params: Value) -> Result<Value, String> {
    if id.starts_with("stardocs.") {
        return stardocs_command(shell, app, link, id, params);
    }
    // As `shell::run`, which returns nothing: the same `ui.dialog:` form and the same status line.
    let result = match id.strip_prefix("ui.dialog:") {
        Some(name) => app.run("ui.dialog", json!({ "name": name })),
        None => app.run(id, params),
    };
    if let Err(e) = &result {
        app.status(e.clone());
    }
    result
}

/// StarDocs' own menu ids (`stardocs.*`).
fn stardocs_command(shell: &mut Shell, app: &mut WordApp, link: Option<&Link>, id: &str, params: Value) -> Result<Value, String> {
    shell.test_command(app, link, id, params)
}

/// The app and document as JSON: what the window shows, the formatting and view at the caret,
/// the word count, the plain text (first 100 KB), unsaved changes and the status line.
/// Adds the shared settings engine's state (card 142) to a snapshot.
fn with_settings(mut v: Value) -> Value {
    starbase_design::settings_sync::test_state(&mut v);
    v
}

fn snapshot(app: &mut WordApp, shell: &mut Shell, link: Option<&Link>, ctx: &egui::Context) -> Value {
    let shell_state = shell.test_state(app, link);
    let mut engine = |id: &str| app.session.run(id, &json!({})).unwrap_or_else(|e| json!({ "err": e.to_string() }));
    let format = engine("format.state");
    let view = engine("view.state");
    let words = engine("review.wordCount");
    let mut text = engine("document.text").get("text").and_then(Value::as_str).unwrap_or_default().to_string();
    let truncated = text.len() > MAX_TEXT;
    if truncated {
        let mut end = MAX_TEXT;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    // Screen rects (egui points, [x, y, w, h]) of the pages and comment cards drawn last frame.
    let r4 = |r: &egui::Rect| json!([r.min.x, r.min.y, r.width(), r.height()]);
    let pages: Vec<Value> = app.canvas.page_rects.iter().map(r4).collect();
    // WordCraft keeps the last drawn cards after the side-bar is shut: report none then.
    let pane_cards: Vec<Value> =
        app.canvas.pane_card_rects.iter().filter(|_| app.session.view.comments_pane).map(|(id, r)| json!({ "id": id, "rect": r4(r) })).collect();
    let balloons: Vec<Value> = app.canvas.balloon_rects.iter().map(|(id, r)| json!({ "id": id, "rect": r4(r) })).collect();
    let probe: Vec<Value> = ["colour", "color", "organise", "aardvark", "wrld", "teh"]
        .iter()
        .map(|w| json!({ "word": w, "gb": crate::dict::is_correct(w, Some("en-GB")), "us": crate::dict::is_correct(w, Some("en-US")) }))
        .collect();
    json!({
        "shell": shell_state,
        "targets": crate::shell::targets(ctx),
        "here": starbase_design::here_line::test_state(),
        // Card 310: the folder icon by the title (place, Move dialog, Undo).
        "place": starbase_design::ui::place_move::test_state(),
        // Card 216: where the shared top bar drew the logo, search box and account picture.
        "bar_boxes": starbase_design::topbar::bar_boxes(ctx).into_iter().collect::<std::collections::BTreeMap<_, _>>(),
        "pages": pages,
        // The caret on screen (egui points): after typing a word it sits just past the word's end,
        // so a click a few points to its left lands on that word (spelling click tests).
        "caret": wordcraft_ui_egui::canvas::caret_screen(app).map(|(p, h)| json!({ "x": p.x, "y": p.y, "h": h })),
        "synonyms": shell.synonyms.probe(),
        "characters": shell.characters.probe(),
        "bar": starbase_design::ui::message_bar::current(ctx).map(|m| json!({ "text": m.text, "action": m.action })),
        "balloons": balloons,
        "paneCards": pane_cards,
        // The suggestion card open beside the page (card 360): null when closed.
        "suggestionCard": app.canvas.suggestion.as_ref().map(|c| json!({ "author": c.author, "line": c.line, "buttons": c.buttons, "rect": r4(&c.rect), "accept": r4(&c.accept_rect), "reject": r4(&c.reject_rect) })),
        // The Comments panel's suggestion rows (card 360 S3): who, the line, buttons or not, and where the tick and cross are.
        "suggestionRows": app.canvas.pane_suggestion_rows.iter().filter(|_| app.session.view.comments_pane).map(|r| json!({ "author": r.author, "line": r.line, "buttons": r.buttons, "rect": r4(&r.rect), "accept": r4(&r.accept), "reject": r4(&r.reject) })).collect::<Vec<_>>(),
        // The panel header's Accept all / Reject all (card 360 S4): where they are, null when not shown.
        "settleAll": app.canvas.pane_settle_all.filter(|_| app.session.view.comments_pane).map(|(a, r)| json!({ "acceptAll": r4(&a), "rejectAll": r4(&r) })),
        // The panel's last line (card 497): how many changes have no row, and where Go to is (null without one).
        "otherChanges": app.canvas.pane_other_changes.filter(|_| app.session.view.comments_pane).map(|(n, go)| json!({ "count": n, "goTo": go.map(|r| r4(&r)) })),
        "selectedText": app.session.selected_text(),
        // The comment drawn as active (its text highlighted): the clicked card, else the one at the caret.
        "shownComment": app.canvas.balloon.or_else(|| wordcraft_engine::cmd::review::comment_range_at_caret(&app.session)),
        "format": format,
        "view": view,
        "words": words,
        // Grammar (grammar.rs): the background checker's state and counts; null outside the browser.
        "grammar": grammar_info(),
        // Spelling (words.rs): language, and the account words load/sends.
        "spell": {
            "defaultLanguage": app.session.prefs.default_language,
            "proofing": app.session.view.proofing,
            // Words of the text the checker marks (not in the dictionary for the default language, own words included).
            "misspelled": text
                .split(|c: char| !c.is_alphabetic() && c != '\'')
                .filter(|w| !w.is_empty() && !crate::dict::is_correct(w, app.session.prefs.default_language.as_deref()))
                .collect::<Vec<_>>(),
            // The downloaded English dictionaries (dict.rs): "loading" | "ready" | "failed", and which are in.
            "dictionary": crate::dict::status(),
            "dictionaryLanguages": crate::dict::loaded_languages(),
            "userWords": wordcraft_engine::proof::user_dictionary(),
            "generation": wordcraft_engine::proof::dictionary_generation(),
            "myWords": crate::words::info().words,
            "myDictionary": crate::words::dictionary_state(),
            "load": match crate::words::info().kept {
                starbase_spell::word_sync::Kept::Server => "ok",
                starbase_spell::word_sync::Kept::SignedOut => "signed-out",
                starbase_spell::word_sync::Kept::Unread | starbase_spell::word_sync::Kept::SomeoneElse => "offline",
                _ => "pending",
            },
            "sentAdd": crate::words::info().sent_add,
            "sentRemove": crate::words::info().sent_remove,
            "failed": crate::words::info().failed,
            // Is the full English dictionary in the build? Each word checked as UK / US English.
            "probe": probe,
        },
        "text": text,
        "textTruncated": truncated,
        "dirty": app.session.dirty,
        // The Paste standard (pasting.rs, crate starbase-clipboard).
        "pastePromptShown": starbase_clipboard::prompt_shown(),
        "ownCopyCurrent": starbase_clipboard::own_copy_current(),
        "lastCopy": starbase_clipboard::last_copy().map(|(ok, chars)| serde_json::json!({ "ok": ok, "chars": chars })),
        "title": app.title_stem(),
        "me": link.and_then(Link::me).map(|(name, username, _)| json!({ "name": name, "username": username })),
        "status": app.session.status,
        "theme": crate::theme::state(ctx),
        "avatars": starbase_design::ui::avatars_drawn().into_iter().collect::<std::collections::BTreeMap<_, _>>(), "avatar_kinds": starbase_design::account::avatar_kinds(),
    })
}

/// Command parameters from the page: a JSON string, an object, or nothing (`{}`).
fn params_json(params: &JsValue) -> Value {
    if params.is_undefined() || params.is_null() {
        return json!({});
    }
    let text = match params.as_string() {
        Some(s) => s,
        None => js_sys::JSON::stringify(params).ok().and_then(|s| s.as_string()).unwrap_or_default(),
    };
    serde_json::from_str(&text).unwrap_or_else(|_| json!({}))
}

/// The engine command a named key runs.
fn key_command(name: &str) -> Option<&'static str> {
    Some(match name {
        "Enter" => "text.newParagraph",
        "Tab" => "text.tab",
        "Backspace" => "text.backspace",
        "Delete" => "text.delete",
        "Left" | "ArrowLeft" => "caret.left",
        "Right" | "ArrowRight" => "caret.right",
        "Up" | "ArrowUp" => "caret.up",
        "Down" | "ArrowDown" => "caret.down",
        "Home" => "caret.home",
        "End" => "caret.end",
        "ctrl+Home" => "caret.docStart",
        "ctrl+End" => "caret.docEnd",
        _ => return None,
    })
}

async fn sleep(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

/// The background grammar checker's state (grammar.rs), web only.
fn grammar_info() -> Value {
    #[cfg(target_arch = "wasm32")]
    {
        crate::grammar::info()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Value::Null
    }
}
