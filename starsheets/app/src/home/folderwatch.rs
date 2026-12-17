//! Card 296, part 2: open Drive tabs hear about changes in the folders they show.
//!
//! The tab keeps one WebSocket (`api/folders/live`) and tells the server which folders it is
//! looking at (the one shown and the open ones in the left tree), numbered 1, 2, 3 ... The server
//! answers only with those numbers: `{"live":[n]}` (that folder is watched live) and
//! `{"changed":[n]}` (that folder changed): never a path, a name or a person. A change re-reads
//! just that folder, quietly (no Loading, the selection stays).

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use super::{Home, View, in_extra};

/// What the tab knows about its folder socket.
#[derive(Default)]
pub(super) struct FolderWatch {
    /// Messages from the socket, read in `Home::logic`.
    pub(super) inbox: Rc<RefCell<Vec<String>>>,
    /// The list last sent (tag = position + 1), so a message's numbers mean these folders.
    sent: Vec<String>,
    /// Folders the server watches live: the tab need not poll them (card 26-B).
    #[allow(dead_code)] // read by 26-B (tabs stop polling a folder the server watches live)
    pub(super) live: HashSet<String>,
    #[cfg(target_arch = "wasm32")]
    sock: wasm::Sock,
}

impl FolderWatch {
    /// The folders for one message's numbers (`key` = "changed" or "live"); others are dropped.
    fn paths(&self, v: &serde_json::Value, key: &str) -> Vec<String> {
        v[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|n| n.as_u64())
            .filter_map(|n| self.sent.get((n as usize).checked_sub(1)?).cloned())
            .collect()
    }

    /// Takes one message from the server. Returns the folders that changed.
    pub(super) fn on_message(&mut self, text: &str) -> Vec<String> {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return Vec::new() };
        if v.get("live").is_some() {
            self.live = self.paths(&v, "live").into_iter().collect();
        }
        self.paths(&v, "changed")
    }

    /// A new list is being sent (the old numbers mean other folders now).
    fn sending(&mut self, wanted: &[String]) {
        self.sent = wanted.to_vec();
        self.live.clear();
    }
}

impl Home {
    /// The folders this tab looks at: the one shown, and the open ones in the left tree.
    pub(super) fn watched_folders(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if let Some(View::Mine(p)) = self.view.as_ref().filter(|v| !matches!(v, View::Mine(p) if p.is_empty())) {
            out.push(p.clone());
        }
        let mut open: Vec<&str> = self.ftree.expanded.iter().filter_map(|k| k.strip_prefix("m:")).collect();
        open.sort_unstable();
        for p in open {
            if !p.is_empty() && !out.iter().any(|o| o == p) {
                out.push(p.to_string());
            }
        }
        out.truncate(200);
        out
    }

    /// Once a frame: keep the socket and the list it was given up to date, act on its messages.
    pub(super) fn folder_watch_tick(&mut self, ctx: &egui::Context) {
        let wanted = if self.accounts { self.watched_folders() } else { Vec::new() };
        #[cfg(target_arch = "wasm32")]
        {
            let now = ctx.input(|i| i.time);
            if let Some(list) = self.folderwatch.sock.tick(ctx, now, &wanted, &self.folderwatch.inbox) {
                self.folderwatch.sending(&list);
            }
        }
        // No socket here (the desktop app, the tests): the list is "sent" at once, so the numbers
        // in a message mean the same folders as on the web.
        #[cfg(not(target_arch = "wasm32"))]
        if self.folderwatch.sent != wanted {
            self.folderwatch.sending(&wanted);
        }
        let msgs: Vec<String> = std::mem::take(&mut *self.folderwatch.inbox.borrow_mut());
        for m in msgs {
            self.folder_message(ctx, &m);
        }
    }

    /// One message from the folder socket (the kittest sends the same text).
    pub(super) fn folder_message(&mut self, ctx: &egui::Context, text: &str) {
        for path in self.folderwatch.on_message(text) {
            self.folder_changed(ctx, &path);
        }
    }

    /// Something changed in `path` (someone added, removed, renamed a file): read only it again.
    pub(super) fn folder_changed(&mut self, ctx: &egui::Context, path: &str) {
        if self.accounts && in_extra(path) {
            // A folder opened by itself: its own listing patches just that folder in place.
            let prefix = format!("{path}\n");
            self.lazy_asked.retain(|k| !k.starts_with(&prefix));
            self.ask_lazy(ctx, path, "");
            return;
        }
        self.relist_quiet(ctx);
    }

    /// My files folders only come with the whole list: read it again, quietly (no Loading
    /// state, no storage bar). Reading one folder alone for My files = spec step 6 / 26-B.
    /// Only a wish here: the read goes out once per frame, and never while another list read is
    /// out (card 346: changes that arrive together make one read, not one each).
    pub(super) fn relist_quiet(&mut self, ctx: &egui::Context) {
        self.list_flight.quiet = true;
        ctx.request_repaint();
    }

    /// Sends the wished quiet read, if no list read is out; otherwise it waits for the answer.
    pub(super) fn flush_quiet_relist(&mut self, ctx: &egui::Context) {
        if !self.list_flight.quiet || self.list_flight.out {
            return;
        }
        self.list_flight.quiet = false;
        self.list_flight.out = true;
        super::call(&self.store, &self.inbox, ctx, super::Method::Get, "api/files".into(), None, |b| {
            super::Reply::Listed(serde_json::from_slice(&b).unwrap_or_default())
        });
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use std::cell::RefCell;
    use std::rc::Rc;

    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::*;

    #[derive(Default)]
    pub(super) struct Sock {
        ws: Option<web_sys::WebSocket>,
        handlers: Vec<Closure<dyn FnMut(web_sys::Event)>>,
        /// Set by the open/close handlers.
        state: Rc<RefCell<(bool, bool)>>,
        sent: Vec<String>,
        retry_at: f64,
        failures: u32,
    }

    fn url() -> Option<String> {
        let href = web_sys::window()?.location().href().ok()?;
        let url = web_sys::Url::new_with_base("api/folders/live", &href).ok()?;
        url.set_protocol(if url.protocol() == "https:" { "wss:" } else { "ws:" });
        url.set_search("");
        Some(url.href())
    }

    impl Sock {
        /// Connects (again, after a pause that grows) and sends the list when it changed or the
        /// socket is new. Returns the list when one was sent.
        pub(super) fn tick(&mut self, ctx: &egui::Context, now: f64, wanted: &[String], inbox: &Rc<RefCell<Vec<String>>>) -> Option<Vec<String>> {
            let (opened, closed) = *self.state.borrow();
            if closed && self.ws.is_some() {
                self.ws = None;
                self.handlers.clear();
                self.failures += 1;
                self.retry_at = now + f64::from(2u32.pow(self.failures.min(5)));
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(self.retry_at - now));
            }
            if self.ws.is_none() {
                if wanted.is_empty() || now < self.retry_at {
                    return None;
                }
                let ws = web_sys::WebSocket::new(&url()?).ok()?;
                *self.state.borrow_mut() = (false, false);
                let flag = |st: Rc<RefCell<(bool, bool)>>, ctx: egui::Context, open: bool| {
                    Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
                        let mut s = st.borrow_mut();
                        if open {
                            s.0 = true;
                        } else {
                            s.1 = true;
                        }
                        ctx.request_repaint();
                    })
                };
                let on_open = flag(self.state.clone(), ctx.clone(), true);
                let on_close = flag(self.state.clone(), ctx.clone(), false);
                let (inbox, c2) = (inbox.clone(), ctx.clone());
                let on_msg = Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
                    if let Some(t) = e.dyn_into::<web_sys::MessageEvent>().ok().and_then(|m| m.data().as_string()) {
                        inbox.borrow_mut().push(t);
                        c2.request_repaint();
                    }
                });
                ws.set_onopen(Some(on_open.as_ref().unchecked_ref()));
                ws.set_onclose(Some(on_close.as_ref().unchecked_ref()));
                ws.set_onerror(Some(on_close.as_ref().unchecked_ref()));
                ws.set_onmessage(Some(on_msg.as_ref().unchecked_ref()));
                self.handlers = vec![on_open, on_close, on_msg];
                self.ws = Some(ws);
                self.sent.clear();
                return None;
            }
            if !opened || (self.sent == wanted && !self.sent.is_empty()) || (wanted.is_empty() && self.sent.is_empty()) {
                return None;
            }
            self.failures = 0;
            let msg = serde_json::json!({ "watch": wanted.iter().enumerate().map(|(i, p)| serde_json::json!([i + 1, p])).collect::<Vec<_>>() });
            self.ws.as_ref()?.send_with_str(&msg.to_string()).ok()?;
            self.sent = wanted.to_vec();
            Some(self.sent.clone())
        }
    }
}
