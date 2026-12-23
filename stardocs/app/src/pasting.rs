//! The Paste standard in Starbase Docs (crate starbase-clipboard, as in Starbase Sheets; see
//! starsheets/docs/house-style.md "Paste"). Menu Paste (Edit › Paste, the toolbar and the page's
//! right-click menu) comes here through WordCraft's host hook ([`WordApp::set_menu_paste`]):
//! Docs' own copy while it is still current is pasted at once (with its formatting); else, where
//! the browser lets a page read the clipboard (https), it is read; on plain http (or a refused
//! read) the "Press Ctrl+V now" prompt shows, and the key pastes at the caret. The desktop app
//! reads the system clipboard directly and never shows the prompt. Ctrl+V itself brings its text
//! and never comes here (it pastes once, #114).

use std::cell::RefCell;

use serde_json::{Value, json};
use starbase_clipboard::{self as clip, PasteRoute};
use wordcraft_ui_egui::WordApp;

use crate::looks;

thread_local! {
    /// The engine's copied text as last seen, to notice a new copy (`remember_copies`).
    static SEEN: RefCell<String> = const { RefCell::new(String::new()) };
    /// A copy or cut happened this frame (Ctrl+C/X, or our menus): remember it next frame even
    /// when it copied the same text again.
    static COPIED: RefCell<bool> = const { RefCell::new(false) };
    /// The clipboard's text read for a menu Paste (https), waiting to be pasted.
    static READ: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The newest menu Paste's read (its ticket): an answer to an older one is dropped, and so is
    /// one that comes after a newer paste of any kind ([`begin_read`], [`supersede`]).
    static LATEST: RefCell<u64> = const { RefCell::new(0) };
    /// A note for the title row, kept until the window takes it ([`take_note`]): the status line is
    /// overwritten by later messages.
    static NOTE: RefCell<Option<&'static str>> = const { RefCell::new(None) };
    /// The page's formatted copy for the paste of this frame (see [`offer_html_slot`]).
    static HTML_SLOT: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The window's context, to wake it when the read finishes.
    #[cfg(target_arch = "wasm32")]
    static CTX: RefCell<Option<egui::Context>> = const { RefCell::new(None) };
}

/// WordCraft's host hook for menu Paste (`edit.paste` without text).
pub fn menu_paste(app: &mut WordApp) -> Option<Result<Value, String>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        // The desktop reads the system clipboard itself (it may hold another program's copy);
        // nothing there: WordCraft pastes its own copy as before.
        clip::read_native().map(|text| app.run("edit.paste", json!({ "text": text })))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let route = clip::decide(clip::own_copy().as_deref(), clip::can_read(), false);
        Some(paste_by(app, route))
    }
}

/// Pastes by the route the Paste standard chose. Never pastes WordCraft's own older copy
/// behind the person's back: without a current copy of ours it reads, or asks for Ctrl+V.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn paste_by(app: &mut WordApp, route: PasteRoute) -> Result<Value, String> {
    match route {
        // The engine pastes its own copy (with formatting) when the text matches it.
        PasteRoute::Own(text) => {
            supersede();
            app.run("edit.paste", json!({ "text": text }))
        }
        PasteRoute::Read => {
            #[cfg(target_arch = "wasm32")]
            read();
            #[cfg(not(target_arch = "wasm32"))]
            clip::show_prompt();
            Ok(json!({ "pending": "clipboardRead" }))
        }
        PasteRoute::Prompt => {
            supersede();
            clip::show_prompt();
            Ok(json!({ "pending": "pasteKey" }))
        }
    }
}

/// Starts the page's clipboard read (https): `navigator.clipboard.read()` for the HTML and the
/// text; a browser without it (Firefox before 127) gives the text only. A refused or empty read
/// shows the prompt ([`read_done`]).
#[cfg(target_arch = "wasm32")]
fn read() {
    let Some(w) = web_sys::window() else {
        read_done(begin_read(), None);
        return;
    };
    let clipboard = w.navigator().clipboard();
    let ticket = begin_read();
    wasm_bindgen_futures::spawn_local(async move {
        read_done(ticket, read_clipboard(&clipboard).await);
        if let Some(ctx) = CTX.with(|c| c.borrow().clone()) {
            ctx.request_repaint();
        }
    });
}

/// (plain, html) from the clipboard; `None` when refused, failed or empty. Written with
/// `Reflect` calls so it needs no unstable web-sys types.
#[cfg(target_arch = "wasm32")]
async fn read_clipboard(clipboard: &web_sys::Clipboard) -> Option<(String, Option<String>)> {
    use js_sys::{Array, Function, Promise, Reflect};
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let call = |target: &wasm_bindgen::JsValue, name: &str, arg: Option<&wasm_bindgen::JsValue>| -> Option<Promise> {
        let f = Reflect::get(target, &name.into()).ok()?.dyn_into::<Function>().ok()?;
        let r = match arg {
            Some(a) => f.call1(target, a),
            None => f.call0(target),
        };
        r.ok()?.dyn_into::<Promise>().ok()
    };
    let target: &wasm_bindgen::JsValue = clipboard.as_ref();
    let Some(read) = call(target, "read", None) else {
        // No clipboard.read(): the text alone.
        let text = JsFuture::from(clipboard.read_text()).await.ok()?.as_string().filter(|t| !t.is_empty())?;
        return Some((text, None));
    };
    let items: Array = JsFuture::from(read).await.ok()?.dyn_into().ok()?;
    let (mut plain, mut html, mut too_big) = (None, None, false);
    for item in items.iter() {
        let types: Array = Reflect::get(&item, &"types".into()).ok()?.dyn_into().ok()?;
        for t in types.iter().filter_map(|t| t.as_string()) {
            if t != "text/plain" && t != "text/html" {
                continue;
            }
            let blob = JsFuture::from(call(&item, "getType", Some(&t.as_str().into()))?).await.ok()?;
            let text = JsFuture::from(call(&blob, "text", None)?).await.ok()?;
            if t == "text/plain" {
                plain = Some(text.as_string()?);
            } else {
                // Counted in UTF-16 units on the JavaScript side, as Ctrl+V's listener counts, so an
                // oversize copy never reaches wasm memory: its plain text pastes, with a note.
                let units = text.dyn_ref::<js_sys::JsString>()?.length();
                if clip::html_fits(units) {
                    html = Some(text.as_string()?);
                } else if units > 0 {
                    too_big = true;
                }
            }
        }
    }
    if let (true, Some(p)) = (too_big, &plain) {
        clip::offer_paste_html_dropped(p);
    }
    plain.map(|p| (p, html))
}

/// The end of a menu Paste's clipboard read: `Some((plain, html))` is what the clipboard holds
/// (HTML only when it has some), `None` a refused, failed or empty read. The text waits for the
/// next frame, which pastes it exactly as Ctrl+V's text is (`paste_late`); its formatted copy is
/// offered the way the Ctrl+V listener offers it, so both give the same document. A refusal
/// shows the "Press Ctrl+V now" note, never nothing.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub(crate) fn read_done(ticket: u64, got: Option<(String, Option<String>)>) {
    if LATEST.with(|l| *l.borrow()) != ticket {
        return;
    }
    match got.filter(|(plain, _)| !plain.is_empty()) {
        Some((plain, html)) => {
            // Over the cap the plain text pastes alone, and the note says why (as for Ctrl+V).
            let html = html.filter(|h| {
                let fits = html_fits(h);
                if !fits {
                    clip::offer_paste_html_dropped(&plain);
                }
                fits
            });
            clip::offer_paste_html(&plain, html.as_deref().unwrap_or_default());
            READ.with(|r| *r.borrow_mut() = Some(plain));
        }
        None => clip::show_prompt(),
    }
}

/// A menu Paste starts a read: its ticket. Only the newest ticket's answer is pasted, so two
/// Pastes while one waits paste once, and a late answer after a newer paste is dropped.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub(crate) fn begin_read() -> u64 {
    LATEST.with(|l| {
        let mut l = l.borrow_mut();
        *l += 1;
        *l
    })
}

/// Another paste (Ctrl+V, a paste of Docs' own copy, the prompt's key) happened: a read still
/// waiting is for an older Paste and is dropped when it answers.
fn supersede() {
    LATEST.with(|l| *l.borrow_mut() += 1);
}

/// Whether a formatted copy is within the cap, counted in UTF-16 units as Ctrl+V's listener does.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
fn html_fits(html: &str) -> bool {
    clip::html_fits(u32::try_from(html.encode_utf16().count()).unwrap_or(u32::MAX))
}

/// A copy or cut through our own menus: remember it even when the text is the same as before.
pub fn copied() {
    COPIED.with(|c| *c.borrow_mut() = true);
}

/// Once a frame, before the page: remembers Docs' own copies, pastes a finished clipboard read,
/// lets Ctrl+V or Esc close the prompt, and draws the prompt while it waits.
pub fn frame(app: &mut WordApp, ctx: &egui::Context) {
    remember_copies(app, ctx);
    #[cfg(target_arch = "wasm32")]
    CTX.with(|c| *c.borrow_mut() = Some(ctx.clone()));
    // A paste that comes without a Paste event: a finished clipboard read, or the prompt's Ctrl+V.
    let read = READ.with(|r| r.borrow_mut().take());
    #[cfg(target_arch = "wasm32")]
    let late = {
        clip::suppress_prompt(false);
        let caught = clip::take_prompt_paste();
        clip::suppress_prompt(caught.is_some());
        read.or(caught)
    };
    #[cfg(not(target_arch = "wasm32"))]
    let late = read;
    // A Ctrl+V (a Paste event) is newer than a menu Paste still waiting for its read.
    if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)))) {
        supersede();
    }
    paste_late(app, ctx, late);
    if clip::prompt_shown() {
        let pasted = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))));
        // Esc is taken only while the prompt shows, so it doesn't also act on the page.
        let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        clip::prompt_frame(pasted, esc);
        clip::hold_page_focus();
    }
    prompt_ui(ctx);
}

/// Gives the engine the page's formatted copy of this frame's paste, if it belongs to it.
/// The listener (`starbase_clipboard::install_html_paste`) keeps what the last paste event
/// carried; it is used only when its plain text is the text being pasted (a Paste event this
/// frame, or `late`), and never after Ctrl+Shift+V (plain). Anything else is dropped, so an old
/// copy never shows up in a later plain paste.
pub(crate) fn offer_html_slot(ctx: &egui::Context, late: Option<&str>) -> bool {
    let dropped = clip::take_paste_html_dropped();
    let Some((plain, html)) = clip::take_paste_html() else {
        return dropped.is_some_and(|plain| paste_is(ctx, late, &plain));
    };
    // Ctrl+Shift+V pastes plain text: the shift is held, or the key press itself says so.
    let plain_key = ctx.input(|i| {
        let ctrl_shift = |m: &egui::Modifiers| m.command && m.shift;
        ctrl_shift(&i.modifiers)
            || i.events.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::V, pressed: true, modifiers, .. } if ctrl_shift(modifiers)))
    });
    let belongs = paste_is(ctx, late, &plain);
    HTML_SLOT.with(|s| *s.borrow_mut() = (belongs && !plain_key).then_some(html));
    false
}

/// Whether this frame pastes `plain`: a Paste event with that text, or the `late` text.
fn paste_is(ctx: &egui::Context, late: Option<&str>, plain: &str) -> bool {
    let matches = |t: &str| clip::same_text(plain, t);
    ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(t) if matches(t)))) || late.is_some_and(matches)
}

/// Pastes a text that came without a Paste event (`late`), after offering the formatted copy.
pub(crate) fn paste_late(app: &mut WordApp, ctx: &egui::Context, late: Option<String>) {
    let too_big = offer_html_slot(ctx, late.as_deref());
    if let Some(text) = late
        && let Err(e) = app.run("edit.paste", json!({ "text": text }))
    {
        app.status(e);
    }
    if too_big {
        NOTE.with(|n| *n.borrow_mut() = Some(TOO_BIG_NOTE));
    }
}

/// The note a paste left for the title row, once.
pub fn take_note() -> Option<String> {
    NOTE.with(|n| n.borrow_mut().take()).map(str::to_string)
}

/// The note when a paste's formatted copy was over the size cap and only its text was pasted. Docs
/// hides WordCraft's status line, so [`crate::shell::take_paste_note`] shows it in the title row.
pub const TOO_BIG_NOTE: &str = "Pasted without its formatting: the copy was too big";

/// The body's tables for the test hook (`tables`): rows, columns, whether a run is bold and the
/// link targets. Built here so the kittests and the browser kit read the same answer.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub(crate) fn tables_state(doc: &wordcraft_doc::Document) -> Value {
    let Some(body) = doc.story(wordcraft_doc::StoryRef::Body) else { return json!([]) };
    let tables = body.iter().filter_map(|b| b.as_table()).map(|t| {
        let paras: Vec<_> = t.rows.iter().flat_map(|r| r.cells.iter()).flat_map(|c| c.blocks.iter()).filter_map(|b| b.as_para()).collect();
        let runs = || paras.iter().flat_map(|p| p.runs.iter());
        let links: Vec<String> = runs().filter_map(|r| r.props.link.clone()).collect();
        json!({ "rows": t.rows.len(), "cols": t.grid.len(), "bold": runs().any(|r| r.props.bold == Some(true)), "links": links })
    });
    Value::Array(tables.collect())
}

#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
/// End of the frame: a formatted copy nobody took is dropped.
pub fn end_frame() {
    HTML_SLOT.with(|s| *s.borrow_mut() = None);
}

#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
/// Hooks the formatted copy into the engine's services (`clipboard_html`), taken once.
pub fn wire(services: &mut wordcraft_ui_egui::Services) {
    services.clipboard_html = Some(Box::new(|| HTML_SLOT.with(|s| s.borrow_mut().take())));
}

#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
/// Hooks the engine's own copies, with their formatting, to `bridge`, which says whether the clipboard took
/// them. One it took never reaches `copy_out::end_frame`, so the message about a refused one is taken away
/// here; one it refused comes there as plain text.
pub fn wire_copy(services: &mut wordcraft_ui_egui::Services, ctx: egui::Context, bridge: impl Fn(&str, Option<&str>) -> bool + 'static) {
    services.set_clipboard_rich = Some(Box::new(move |text, html, _rtf, _mathml| {
        let ok = bridge(text, Some(html));
        if ok {
            starbase_design::copy_out::took(&ctx);
        }
        ok
    }));
}

/// Remembers the engine's copy as Docs' own when it changed, or a copy happened last frame.
fn remember_copies(app: &WordApp, ctx: &egui::Context) {
    let text = &app.session.clipboard_text;
    let again = COPIED.with(|c| std::mem::take(&mut *c.borrow_mut()));
    let changed = SEEN.with(|s| *s.borrow() != *text);
    if (again || changed) && !text.is_empty() {
        clip::remember(text);
    }
    if changed {
        SEEN.with(|s| s.borrow_mut().clone_from(text));
    }
    if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy | egui::Event::Cut))) {
        copied();
    }
}

/// The "Press Ctrl+V now" card at the top of the window: not a dialog, so the caret keeps the
/// keyboard and Ctrl+V pastes there. Closes on the paste, on Esc or on its close button.
fn prompt_ui(ctx: &egui::Context) {
    if !clip::prompt_shown() {
        return;
    }
    let mut close = false;
    let area = egui::Area::new(egui::Id::unique("stardocs_paste_prompt"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 72.0))
        .interactable(true)
        .show(ctx, |ui| {
            looks::dialog_frame().inner_margin(egui::Margin::same(16)).show(ui, |ui| {
                ui.set_max_width(360.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(clip::PROMPT_TITLE).size(16.0).strong().color(crate::theme::palette().text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let x = match crate::icons::icon_px("close", 20.0) {
                            Some(img) => egui::Button::image(img),
                            None => egui::Button::new("×"),
                        };
                        let r = ui.add(x.frame(false));
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Close"));
                        crate::shell::target(ui.ctx(), "paste prompt: close", r.rect);
                        close = r.clicked();
                    });
                });
                if clip::explain() {
                    ui.label(egui::RichText::new(clip::PROMPT_REASON).size(13.0).color(crate::theme::palette().text));
                    let mut off = false;
                    let r = ui.checkbox(&mut off, clip::DONT_EXPLAIN);
                    crate::shell::target(ui.ctx(), "paste prompt: don't explain again", r.rect);
                    if r.changed() && off {
                        clip::set_explain(false);
                    }
                }
            });
        });
    crate::shell::target(ctx, "paste prompt", area.response.rect);
    if close {
        clip::close_prompt();
    }
}
