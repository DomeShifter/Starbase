//! Hands a PDF to the browser to print, for Sheets, Docs and Slides alike (card 648).
//!
//! [`print`] loads the PDF in a hidden frame and asks the browser to print it. Where the browser refuses that,
//! or doesn't show PDFs itself, the PDF opens in a new tab. When that tab is blocked too, the message bar says
//! so with an Open button: a fresh click, which the browser allows. An app calls [`frame`] once a frame.
//!
//! No browser tells the page when its print window closes, and a long print can still be reading the frame then.
//! So the last PDF's frame stays until the next print, never more than one. The last tab's PDF stays too: that
//! tab can be loaded again, or save the PDF from its viewer. The next print takes its address back, though not in
//! the tab's first minute, when it may still be reading; the tab goes on showing its pages.

#![cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code, reason = "the rules are used in the browser and in tests"))]

/// The message bar's owner of what is said here.
pub const OWNER: &str = "print";
/// Said when the browser blocked the new tab.
pub const BLOCKED: &str = "The browser blocked the tab with the pages to print";
/// Its button, as on "Made \u{201c}Budget\u{201d}.   Open".
pub const OPEN: &str = "Open";
/// Said when the PDF could not be handed over at all.
pub const FAILED: &str = "Couldn't print, try again";

/// How long (ms) another press for the same pages is the same press: a double one, or a key that bounced.
const AGAIN: f64 = 1_000.0;
/// How long (ms) a frame gets to load its PDF, which is in the browser already. Then the PDF goes to a tab.
const LOADS: f64 = 5_000.0;
/// When (ms) a tab or a frame has surely read its PDF.
const READ: f64 = 60_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// In the frame, not asked to print yet, or on its way to a tab.
    Loading,
    /// The browser was asked to print the frame.
    Printing,
    /// Open in a tab.
    Tab,
    /// The new tab was blocked. `told`: the message was up at some time; `up`: it was up last frame.
    Blocked { told: bool, up: bool },
}

/// What is on the message bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bar {
    Free,
    /// The message about the blocked tab.
    Ours,
    /// One that goes by itself ("Moved to the bin   Undo").
    Passing,
    /// One that stays until it is closed: something was not saved. Nothing here takes its place.
    Stays,
}

struct Job {
    n: u64,
    /// The PDF's address in the browser.
    url: String,
    /// Which PDF: the same pages have the same one.
    pages: u64,
    since: f64,
    stage: Stage,
    framed: bool,
}

/// What the browser has to do, in order. A `Frame` answers with [`Rules::framed`], a `Tab` with [`Rules::tabbed`].
#[derive(Clone, Debug, PartialEq, Eq)]
enum Do {
    Frame(u64, String),
    RemoveFrame,
    Tab(u64, String),
    GiveBack(String),
    /// Once the tab or the frame has surely read it.
    GiveBackLater(String),
    /// Draw a frame: [`Rules::frame`] has something to say.
    Wake,
    Say,
    /// Our message goes: its Open is for pages that are no longer there.
    Unsay,
}

/// What happens to the one PDF that is being printed. No browser in here: the tests play it.
#[derive(Default)]
struct Rules {
    job: Option<Job>,
    count: u64,
}

impl Rules {
    /// Whether a press for `pages` at `now` starts a print; `false`: it belongs to the press just before.
    fn starts(&self, pages: u64, now: f64) -> bool {
        !self.job.as_ref().is_some_and(|j| j.pages == pages && now - j.since < AGAIN)
    }

    fn start(&mut self, url: String, pages: u64, now: f64, framed: bool) -> Vec<Do> {
        // Asked again for pages whose frame isn't there yet: a tab answers this press at once.
        let stuck = self.job.as_ref().is_some_and(|j| j.pages == pages && j.framed && j.stage == Stage::Loading);
        let framed = framed && !stuck;
        let mut out = self.finish(now);
        self.count += 1;
        let n = self.count;
        out.push(if framed { Do::Frame(n, url.clone()) } else { Do::Tab(n, url.clone()) });
        self.job = Some(Job { n, url, pages, since: now, stage: Stage::Loading, framed });
        out
    }

    /// The job `n` while it is loading: an answer for an older one is dropped.
    fn loading(&mut self, n: u64) -> Option<&mut Job> {
        self.job.as_mut().filter(|j| j.n == n && j.stage == Stage::Loading)
    }

    /// The frame has loaded and was asked to print; `false`: the browser refused, or it never loaded.
    fn framed(&mut self, n: u64, asked: bool) -> Vec<Do> {
        let Some(j) = self.loading(n).filter(|j| j.framed) else { return Vec::new() };
        if asked {
            j.stage = Stage::Printing;
            return vec![Do::GiveBackLater(j.url.clone())];
        }
        j.framed = false;
        vec![Do::RemoveFrame, Do::Tab(n, j.url.clone())]
    }

    /// The new tab opened, or was blocked.
    fn tabbed(&mut self, n: u64, opened: bool) -> Vec<Do> {
        let Some(j) = self.loading(n) else { return Vec::new() };
        j.stage = if opened { Stage::Tab } else { Stage::Blocked { told: false, up: false } };
        if opened { Vec::new() } else { vec![Do::Wake] }
    }

    /// Open was pressed on the message.
    fn open(&mut self, now: f64) -> Vec<Do> {
        let Some(j) = self.job.as_mut().filter(|j| matches!(j.stage, Stage::Blocked { .. })) else { return Vec::new() };
        (j.stage, j.since) = (Stage::Loading, now);
        vec![Do::Tab(j.n, j.url.clone())]
    }

    /// Ends the job: nothing of it stays in the browser.
    fn finish(&mut self, now: f64) -> Vec<Do> {
        let Some(j) = self.job.take() else { return Vec::new() };
        let mut out = Vec::new();
        if j.framed {
            out.push(Do::RemoveFrame);
        }
        if matches!(j.stage, Stage::Blocked { up: true, .. }) {
            out.push(Do::Unsay);
        }
        let reading = j.stage == Stage::Tab && now - j.since < READ;
        out.push(if reading { Do::GiveBackLater(j.url) } else { Do::GiveBack(j.url) });
        out
    }

    /// Once a frame: Open was pressed (`open`), and what the message bar shows.
    fn frame(&mut self, now: f64, open: bool, bar: Bar) -> Vec<Do> {
        if open {
            return self.open(now);
        }
        let Some(j) = self.job.as_mut() else { return Vec::new() };
        match &mut j.stage {
            Stage::Loading if j.framed && now - j.since >= LOADS => {
                let n = j.n;
                self.framed(n, false)
            }
            Stage::Blocked { told, up } => match bar {
                Bar::Ours => {
                    (*told, *up) = (true, true);
                    Vec::new()
                }
                // Closed.
                Bar::Free if *up => self.finish(now),
                Bar::Free => vec![Do::Say],
                // The answer to a press just made comes before a passing one; one that comes by later goes first.
                Bar::Passing if !*told => vec![Do::Say],
                Bar::Passing | Bar::Stays => {
                    *up = false;
                    Vec::new()
                }
            },
            _ => Vec::new(),
        }
    }
}

/// Where a PDF says when it was made, and what ends that. Docs writes the time of the print in it.
const CLOCK: [(&[u8], u8); 5] = [(b"(D:", b')'), (b"Date>", b'<'), (b"InstanceID>", b'<'), (b"DocumentID>", b'<'), (b"/ID[", b']')];
/// More than any of those takes. What is longer is something else, and counts.
const CLOCK_LONG: usize = 120;

/// Which pages a PDF holds: the same ones give the same number, whenever the PDF was made.
pub fn pages(pdf: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hasher as _};
    let mut h = DefaultHasher::new();
    let (mut from, mut at) = (0, 0);
    while at < pdf.len() {
        let rest = &pdf[at..];
        let clock = CLOCK.iter().find(|(open, _)| rest.starts_with(open)).and_then(|(open, close)| {
            let long = rest[open.len()..].iter().take(CLOCK_LONG).position(|b| b == close)?;
            Some((at + open.len(), long))
        });
        match clock {
            Some((start, long)) => {
                h.write(&pdf[from..start]);
                (from, at) = (start + long, start + long);
            }
            None => at += 1,
        }
    }
    h.write(&pdf[from..]);
    h.finish()
}

/// Says that the tab was blocked. It stays until it is answered: the press of Print has no other answer.
fn say_blocked(ctx: &egui::Context) {
    crate::ui::message_bar::say_until_closed_with(ctx, OWNER, BLOCKED, OPEN);
}

/// What the message bar shows now.
fn bar(ctx: &egui::Context) -> Bar {
    match crate::ui::message_bar::current(ctx) {
        None => Bar::Free,
        Some(m) if m.owner == OWNER => Bar::Ours,
        Some(m) if m.until.is_infinite() => Bar::Stays,
        Some(_) => Bar::Passing,
    }
}

/// Once a frame, beside the message bar: answers its Open button.
pub fn frame(ctx: &egui::Context) {
    #[cfg(target_arch = "wasm32")]
    web::frame(ctx);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = ctx;
}

#[cfg(target_arch = "wasm32")]
pub use web::{in_tab, print};

#[cfg(target_arch = "wasm32")]
mod web {
    use super::{Bar, Do, FAILED, LOADS, OWNER, READ, Rules, bar, pages, say_blocked};
    use crate::ui::message_bar;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use wasm_bindgen::JsCast as _;
    use wasm_bindgen::JsValue;
    use wasm_bindgen::closure::Closure;

    const FRAME_ID: &str = "starbase-print-frame";

    thread_local! {
        static RULES: RefCell<Rules> = RefCell::default();
        /// The page's, from its last frame.
        static CTX: RefCell<Option<egui::Context>> = const { RefCell::new(None) };
    }

    /// Prints the PDF `pdf` with the browser's print window.
    pub fn print(pdf: &[u8]) {
        start(pdf, shows_pdfs());
    }

    /// Opens the PDF `pdf` in a new tab, where the browser's viewer prints it.
    pub fn in_tab(pdf: &[u8]) {
        start(pdf, false);
    }

    fn start(pdf: &[u8], framed: bool) {
        let (now, pages) = (now(), pages(pdf));
        if !RULES.with_borrow(|r| r.starts(pages, now)) {
            return;
        }
        match address(pdf) {
            Ok(url) => run(RULES.with_borrow_mut(|r| r.start(url, pages, now, framed))),
            Err(e) => {
                log::error!("print: {e:?}");
                with_ctx(|ctx| {
                    if bar(ctx) != Bar::Stays {
                        message_bar::say(ctx, OWNER, FAILED, None);
                    }
                });
            }
        }
    }

    /// Milliseconds since the page came. Not the clock on the wall, which can be set back.
    fn now() -> f64 {
        web_sys::window().and_then(|w| w.performance()).map_or(0.0, |p| p.now())
    }

    pub fn frame(ctx: &egui::Context) {
        CTX.with_borrow_mut(|c| {
            if c.is_none() {
                *c = Some(ctx.clone());
            }
        });
        let open = message_bar::take_action(ctx, OWNER);
        let bar = bar(ctx);
        run(RULES.with_borrow_mut(|r| r.frame(now(), open, bar)));
    }

    fn with_ctx(say: impl FnOnce(&egui::Context)) {
        // A copy: what is said may draw a frame, which asks for it again.
        if let Some(ctx) = CTX.with_borrow(Clone::clone) {
            say(&ctx);
            ctx.request_repaint();
        }
    }

    /// Does what the rules say. The rules are never held meanwhile: the browser may run the page while it opens a tab.
    fn run(list: Vec<Do>) {
        let mut list = VecDeque::from(list);
        while let Some(what) = list.pop_front() {
            match what {
                Do::Frame(n, url) => {
                    // A page at rest draws nothing, and egui forgets a later frame once a sooner one is drawn: the
                    // browser's own timer wakes it when the frame should have loaded.
                    later(LOADS + 50.0, || with_ctx(|_| ()));
                    if let Err(e) = load(n, &url) {
                        log::warn!("print frame: {e:?}");
                        list.extend(RULES.with_borrow_mut(|r| r.framed(n, false)));
                    }
                }
                Do::RemoveFrame => {
                    if let Some(f) = document().and_then(|d| d.get_element_by_id(FRAME_ID)) {
                        f.remove();
                    }
                }
                Do::Tab(n, url) => {
                    let opened = web_sys::window().and_then(|w| w.open_with_url_and_target(&url, "_blank").ok().flatten()).is_some();
                    list.extend(RULES.with_borrow_mut(|r| r.tabbed(n, opened)));
                }
                Do::GiveBack(url) => give_back(&url),
                Do::GiveBackLater(url) => later(READ, move || give_back(&url)),
                Do::Wake => with_ctx(|_| ()),
                Do::Say => with_ctx(say_blocked),
                Do::Unsay => with_ctx(|ctx| message_bar::clear(ctx, OWNER)),
            }
        }
    }

    /// Does `what` in `ms` milliseconds.
    fn later(ms: f64, what: impl FnOnce() + 'static) {
        let what = Closure::once_into_js(what);
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(what.unchecked_ref(), ms as i32);
        }
    }

    fn document() -> Option<web_sys::Document> {
        web_sys::window()?.document()
    }

    /// Whether the browser shows PDFs itself; one set to download them never loads the frame.
    fn shows_pdfs() -> bool {
        web_sys::window()
            .and_then(|w| js_sys::Reflect::get(&w.navigator(), &"pdfViewerEnabled".into()).ok())
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    }

    fn address(pdf: &[u8]) -> Result<String, JsValue> {
        let opts = web_sys::BlobPropertyBag::new();
        opts.set_type("application/pdf");
        let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(pdf));
        let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts)?;
        web_sys::Url::create_object_url_with_blob(&blob)
    }

    fn give_back(url: &str) {
        web_sys::Url::revoke_object_url(url).ok();
    }

    /// Loads the PDF in a hidden frame, and asks the browser to print it once it is there: before that the
    /// paper would be blank.
    fn load(n: u64, url: &str) -> Result<(), JsValue> {
        let document = document().ok_or("no document")?;
        let f: web_sys::HtmlIFrameElement = document.create_element("iframe")?.dyn_into()?;
        f.set_id(FRAME_ID);
        f.set_attribute("style", "display:none")?;
        document.body().ok_or("no body")?.append_child(&f)?;
        let of = f.clone();
        let loaded = Closure::once_into_js(move || {
            of.set_onload(None);
            // `print` and nothing else: Firefox lets a page ask its PDF viewer to print, but refuses every other
            // call on that window, `addEventListener("afterprint")` too.
            let asked = of.content_window().ok_or_else(|| JsValue::from_str("no window")).and_then(|w| w.print());
            if let Err(e) = &asked {
                log::info!("printing in the page isn't allowed here ({e:?}): opening the PDF in a new tab");
            }
            run(RULES.with_borrow_mut(|r| r.framed(n, asked.is_ok())));
        });
        // The handler before the address: a fast load can't come before it.
        f.set_onload(Some(loaded.unchecked_ref()));
        f.set_src(url);
        Ok(())
    }
}

#[cfg(test)]
#[path = "browser_print_tests.rs"]
mod tests;
