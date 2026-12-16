//! Card 355 S6b: the "Ada shared Budget.xlsx with you" notice in the Sheets, Docs and Slides
//! editors, one code for all three. The look, the one-at-a-time rule and the buttons are
//! [`super::share_notice`]; this file adds what an editor needs on top: when to ask the server
//! (once, on load: no editor has a poll, and none gets a faster one), what a click does, and where
//! Open goes. The app owns the network (its own fetch) and the browser tab.
//!
//! Fail closed: a GET that failed (no answer, 401, 404, an error body) shows nothing and clears
//! nothing; a kind the editor cannot open shows only Dismiss.

use serde_json::Value as Json;

use super::share_notice::{self as sn, Action, Notice, ShareNotices};

/// Percent-encodes a key for an address (like `encodeURIComponent`).
fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Whether an editor can open a notice's item: a file of a type one of the apps edits, a notebook
/// (Notes) or a folder (Drive). An album or anything unknown has no Open.
pub fn editor_can_open(n: &Notice) -> bool {
    open_url(n, "/").is_some()
}

/// The site root (`/`, or `/sub/` behind a prefix) from an editor page's path: Docs sits in
/// `docs/` and Slides in `slides/` beside the Sheets page.
pub fn site_root(pathname: &str) -> String {
    let dir = pathname.rfind('/').map_or("/", |i| &pathname[..=i]);
    let dir = dir.strip_suffix("docs/").or_else(|| dir.strip_suffix("slides/")).unwrap_or(dir);
    if dir.is_empty() { "/".into() } else { dir.into() }
}

/// The address Open goes to (opened in a new tab, so the document being edited is never left
/// behind), or None when no editor can open it. `root` is [`site_root`].
pub fn open_url(n: &Notice, root: &str) -> Option<String> {
    let id = enc(&n.key);
    match n.item.as_str() {
        "file" => {
            let lower = n.name.to_lowercase();
            let ends = |x: &[&str]| x.iter().any(|e| lower.ends_with(e));
            if ends(&[".pptx"]) {
                Some(format!("{root}slides/?file={id}"))
            } else if ends(&[".docx", ".odt"]) {
                Some(format!("{root}docs/?file={id}"))
            } else if ends(&[".xlsx", ".xlsm", ".xls", ".csv", ".ods"]) {
                Some(format!("{root}?file={id}"))
            } else if ends(&[".kanban"]) {
                Some(format!("{root}?board={id}"))
            } else {
                None
            }
        }
        "folder" => Some(format!("{root}?app=drive")),
        "notebook" => Some(format!("{root}?notes={id}")),
        _ => None,
    }
}

/// The site root of the page the editor runs on (browser only; "/" elsewhere).
pub fn page_root() -> String {
    #[cfg(target_arch = "wasm32")]
    return site_root(&web_sys::window().and_then(|w| w.location().pathname().ok()).unwrap_or_default());
    #[cfg(not(target_arch = "wasm32"))]
    "/".into()
}

/// Opens `url` in a new browser tab, so the document being edited is never left behind (does
/// nothing outside the browser: the desktop is paused).
pub fn open_tab(url: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(w) = web_sys::window() {
        let _ = w.open_with_url_and_target(url, "_blank");
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = url;
}

/// What a click did: send `delete` (always; Open and Dismiss both clear the one notice) and, for
/// Open, open `open` in a new tab.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Click {
    notice: Notice,
    /// The body of `DELETE api/share-notices`.
    delete: Vec<u8>,
    open: Option<String>,
}

/// The answer of a call: `Some((HTTP status, body))`, or None when nothing answered.
pub type Answer = Option<(u16, Vec<u8>)>;
/// Where the answer goes; the app's `send` calls it, then asks for a repaint.
pub type Done = Box<dyn FnOnce(Answer)>;
/// The app's network: `(method, route, body, done)`. Its own fetch, spawned in the browser.
pub type Send<'a> = &'a dyn Fn(&'static str, &str, Option<Vec<u8>>, Done);

enum Reply {
    List(Answer),
    Cleared(Notice, bool),
}

/// An editor's notices: asked for once on load.
pub struct EditorNotices {
    notices: ShareNotices,
    asked: bool,
    inbox: std::rc::Rc<std::cell::RefCell<Vec<Reply>>>,
}

impl Default for EditorNotices {
    fn default() -> Self {
        EditorNotices { notices: ShareNotices::with_open(editor_can_open), asked: false, inbox: Default::default() }
    }
}

impl EditorNotices {
    /// Every frame, AFTER the editor drew the message bar. `on_server`: the editor has a signed-in
    /// server document (the first frame it does, the list is asked for: once, no poll). `root` is
    /// [`site_root`]; `open` opens an address in a new tab.
    pub fn frame(&mut self, ctx: &egui::Context, on_server: bool, root: &str, send: Send, open: &dyn Fn(&str)) {
        let replies: Vec<Reply> = std::mem::take(&mut *self.inbox.borrow_mut());
        for r in replies {
            match r {
                Reply::List(a) => self.answered(ctx, a),
                Reply::Cleared(n, ok) => self.notices.deleted(ctx, &n, ok),
            }
        }
        if on_server && !self.asked {
            self.asked = true;
            let inbox = self.inbox.clone();
            send("GET", sn::ROUTE, None, Box::new(move |a| inbox.borrow_mut().push(Reply::List(a))));
        }
        let Some(c) = self.click(ctx, root) else { return };
        let (inbox, n) = (self.inbox.clone(), c.notice.clone());
        send("DELETE", sn::ROUTE, Some(c.delete), Box::new(move |a| inbox.borrow_mut().push(Reply::Cleared(n, a.is_some_and(|(s, _)| s < 400)))));
        if let Some(url) = c.open {
            open(&url);
        }
    }

    /// The GET was answered. Anything but a good list (no answer, an error status, not JSON, no
    /// `notices` array) shows nothing and takes nothing down.
    fn answered(&mut self, ctx: &egui::Context, answer: Answer) {
        let Some((status, body)) = answer else { return };
        if status >= 400 {
            return;
        }
        let Ok(v) = serde_json::from_slice::<Json>(&body) else { return };
        if v.get("notices").is_some_and(Json::is_array) {
            self.notices.arrived(ctx, sn::parse(&v));
        }
    }

    fn click(&mut self, ctx: &egui::Context, root: &str) -> Option<Click> {
        let action = self.notices.ui(ctx)?;
        let notice = action.notice().clone();
        let open = if matches!(action, Action::Open(_)) { open_url(&notice, root) } else { None };
        Some(Click { delete: sn::delete_body(&notice), notice, open })
    }

    /// The test-hook part ("shareNotice").
    pub fn snapshot(&self) -> Json {
        self.notices.snapshot()
    }
}

#[path = "share_notice_editor_tests.rs"]
#[cfg(test)]
mod tests;
