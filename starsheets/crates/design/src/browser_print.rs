//! Hands a PDF to the browser to print, for Sheets, Docs and Slides alike (card 648).
//!
//! [`print`] loads the PDF in a hidden frame and asks the browser to print it. Where the browser refuses that,
//! or doesn't show PDFs itself, the PDF opens in a new tab. When that tab is blocked too, the message bar says
//! so with an Open button: a fresh click, which the browser allows. An app calls [`frame`] once a frame.
//!
//! No browser tells the page when its print window closes, and a long print can still be reading the frame then.
//! So the last PDF's frame stays until the next print, never more than one.

/// The message bar's owner of what is said here.
pub const OWNER: &str = "print";
/// Said when the browser blocked the new tab.
pub const BLOCKED: &str = "The browser blocked the tab with the pages to print";
/// Its button, as on "Made \u{201c}Budget\u{201d}.   Open".
pub const OPEN: &str = "Open";
/// Said when the PDF could not be handed over at all.
pub const FAILED: &str = "Couldn't print, try again";

/// How long (ms) a second press counts as the same one while the PDF still loads. After that the frame is not
/// going to load, and a press starts again.
const LOADS: f64 = 10_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// In the frame, not asked to print yet, or on its way to a tab.
    Loading,
    /// The browser was asked to print the frame.
    Printing,
    /// The new tab was blocked: the message is up.
    Blocked,
}

struct Job {
    n: u64,
    /// The PDF's address in the browser.
    url: String,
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
    Say,
}

/// What happens to the one PDF that is being printed. No browser in here: the tests play it.
#[derive(Default)]
struct Rules {
    job: Option<Job>,
    count: u64,
}

impl Rules {
    /// Whether a press at `now` starts a print; `false`: the one that is still loading is its answer.
    fn starts(&self, now: f64) -> bool {
        !self.job.as_ref().is_some_and(|j| j.stage == Stage::Loading && now - j.since < LOADS)
    }

    fn start(&mut self, url: String, now: f64, framed: bool) -> Vec<Do> {
        let mut out = self.finish();
        self.count += 1;
        let n = self.count;
        out.push(if framed { Do::Frame(n, url.clone()) } else { Do::Tab(n, url.clone()) });
        self.job = Some(Job { n, url, since: now, stage: Stage::Loading, framed });
        out
    }

    /// The job `n` while it is loading: an answer for an older one is dropped.
    fn loading(&mut self, n: u64) -> Option<&mut Job> {
        self.job.as_mut().filter(|j| j.n == n && j.stage == Stage::Loading)
    }

    /// The frame has loaded and was asked to print; `false`: the browser refused.
    fn framed(&mut self, n: u64, asked: bool) -> Vec<Do> {
        let Some(j) = self.loading(n) else { return Vec::new() };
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
        if !opened {
            j.stage = Stage::Blocked;
            return vec![Do::Say];
        }
        let url = j.url.clone();
        self.job = None;
        vec![Do::GiveBackLater(url)]
    }

    fn blocked(&self) -> bool {
        self.job.as_ref().is_some_and(|j| j.stage == Stage::Blocked)
    }

    /// Open was pressed on the message.
    fn open(&mut self, now: f64) -> Vec<Do> {
        let Some(j) = self.job.as_mut().filter(|j| j.stage == Stage::Blocked) else { return Vec::new() };
        (j.stage, j.since) = (Stage::Loading, now);
        vec![Do::Tab(j.n, j.url.clone())]
    }

    /// Ends the job: nothing of it stays in the browser.
    fn finish(&mut self) -> Vec<Do> {
        let Some(j) = self.job.take() else { return Vec::new() };
        let mut out = Vec::new();
        if j.framed {
            out.push(Do::RemoveFrame);
        }
        out.push(Do::GiveBack(j.url));
        out
    }

    /// Once a frame: Open was pressed (`open`), or the message is gone (`shown`: it is still up).
    fn frame(&mut self, now: f64, open: bool, shown: bool) -> Vec<Do> {
        if open {
            self.open(now)
        } else if self.blocked() && !shown {
            self.finish()
        } else {
            Vec::new()
        }
    }
}

/// Says that the tab was blocked. It stays until it is answered: the press of Print has no other answer.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "only a browser blocks a tab; tests say it"))]
fn say_blocked(ctx: &egui::Context) {
    crate::ui::message_bar::say_until_closed_with(ctx, OWNER, BLOCKED, OPEN);
}

/// Whether the message about the blocked tab is up.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "only a browser blocks a tab; tests ask it"))]
fn shown(ctx: &egui::Context) -> bool {
    crate::ui::message_bar::current(ctx).is_some_and(|m| m.owner == OWNER)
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
    use super::{Do, FAILED, OWNER, Rules, say_blocked, shown};
    use crate::ui::message_bar;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use wasm_bindgen::JsCast as _;
    use wasm_bindgen::JsValue;
    use wasm_bindgen::closure::Closure;

    const FRAME_ID: &str = "starbase-print-frame";
    /// When (ms) a tab or a frame has surely read its PDF.
    const READ: i32 = 60_000;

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
        let now = js_sys::Date::now();
        if !RULES.with_borrow(|r| r.starts(now)) {
            return;
        }
        match address(pdf) {
            Ok(url) => run(RULES.with_borrow_mut(|r| r.start(url, now, framed))),
            Err(e) => {
                log::error!("print: {e:?}");
                with_ctx(|ctx| message_bar::say(ctx, OWNER, FAILED, None));
            }
        }
    }

    pub fn frame(ctx: &egui::Context) {
        CTX.with_borrow_mut(|c| {
            if c.is_none() {
                *c = Some(ctx.clone());
            }
        });
        let open = message_bar::take_action(ctx, OWNER);
        let shown = shown(ctx);
        run(RULES.with_borrow_mut(|r| r.frame(js_sys::Date::now(), open, shown)));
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
                Do::GiveBackLater(url) => {
                    let later = Closure::once_into_js(move || give_back(&url));
                    if let Some(w) = web_sys::window() {
                        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(later.unchecked_ref(), READ);
                    }
                }
                Do::Say => with_ctx(say_blocked),
            }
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
