//! Card 355 S3d: Docs opened from a public link (`/docs/?view=public#pl=<token>`), read only.
//!
//! This mode is chosen FIRST in `web::start`, before anything of the normal app starts: it has no
//! server `Link`, no save, no live room, no preview upload, no preferences sync, no grammar, no
//! host bridge, no account or word-list calls. It asks the server only for
//! `api/public/T/meta` and `api/public/T/content` (plus the `download` address when the Download
//! button is clicked). The state machine and the header are the design crate's (`public_view`,
//! `public_bar`), shared with Slides and Sheets.
//!
//! [`PublicDocs`] is the whole mode apart from the browser calls: it queues requests ([`Req`]) and
//! is fed their answers ([`Reply`]), so tests can play the server.

use starbase_design::public_bar::{self, Bar};
use starbase_design::public_view::{PublicView, State};
use wordcraft_ui_egui::{Inbox, WordApp};

/// A server call the mode wants made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Req {
    Meta,
    /// Sent with the header `X-Starbase-Viewer: 1`.
    Content,
}

/// The server's answer to a [`Req`].
pub enum Reply {
    Meta(u16, String),
    Content(u16, Vec<u8>),
}

/// The token from `?view=public` and `#pl=<token>`; `None` = the normal app.
pub fn token_from(search: &str, hash: &str) -> Option<String> {
    let public = search.trim_start_matches('?').split('&').any(|p| p == "view=public");
    let token = hash.trim_start_matches('#').split('&').find_map(|p| p.strip_prefix("pl="))?;
    let clean = !token.is_empty() && token.len() <= 128 && token.bytes().all(|b| b.is_ascii_alphanumeric());
    (public && clean).then(|| token.to_string())
}

/// The address of one of this link's public routes (relative to `/docs/`).
pub fn route(token: &str, what: &str) -> String {
    format!("../api/public/{token}/{what}")
}

/// What the address of a public route is for a request.
pub fn path_of(token: &str, req: Req) -> String {
    route(token, if req == Req::Meta { "meta" } else { "content" })
}

pub struct PublicDocs {
    pub app: WordApp,
    inbox: Inbox,
    view: PublicView<()>,
    token: String,
    pending: Vec<Req>,
    /// Every address this mode ever asked for (the privacy test reads it).
    pub asked: Vec<String>,
    started: bool,
    /// Asked and not answered yet: not asked again meanwhile.
    meta_out: bool,
    content_asked: bool,
    /// The document was handed to the app and is waiting to be put in Viewing mode.
    opening: bool,
    cleared: bool,
    /// The window's own comments panel, drawn read-only when the document has comments.
    shell: crate::shell::Shell,
    has_comments: bool,
}

impl PublicDocs {
    pub fn new(token: &str, inbox: Inbox, mut app: WordApp) -> Self {
        // Nothing of the normal app's extras: no spelling, no autosave, no mini toolbar.
        app.autosave = false;
        app.session.view.proofing = false;
        app.session.prefs.check_spelling = false;
        PublicDocs {
            app,
            inbox,
            view: PublicView::new(),
            token: token.to_string(),
            pending: Vec::new(),
            asked: Vec::new(),
            started: false,
            meta_out: false,
            content_asked: false,
            opening: false,
            cleared: false,
            shell: crate::shell::Shell::default(),
            has_comments: false,
        }
    }

    #[cfg(test)]
    pub fn state(&self) -> State {
        self.view.state()
    }

    /// True when the link lets the visitor download the original (View only is off).
    pub fn download_allowed(&self) -> bool {
        self.view.meta().is_some_and(|m| m.download)
    }

    /// The calls to make now. `now` is in seconds; `became_visible` is true for the frame the tab
    /// shows again. The first call asks for `meta` and `content`; later ones only `meta`, every
    /// minute and when the tab is visible again.
    pub fn due(&mut self, now: f64, became_visible: bool) -> Vec<Req> {
        if !self.started {
            self.started = true;
            (self.meta_out, self.content_asked) = (true, true);
            self.pending.extend([Req::Meta, Req::Content]);
        } else {
            if self.view.recheck_due(now, became_visible) && !self.meta_out {
                self.meta_out = true;
                self.pending.push(Req::Meta);
            }
            if self.view.content_due() && !self.content_asked {
                self.content_asked = true;
                self.pending.push(Req::Content);
            }
        }
        let out = std::mem::take(&mut self.pending);
        for r in &out {
            self.asked.push(path_of(&self.token, *r));
        }
        out
    }

    /// In how many seconds the page must be drawn again, also when nothing else wakes it.
    #[cfg(any(target_arch = "wasm32", test))]
    pub fn wake_in(&self, now: f64) -> f64 {
        self.view.wake_in(now, 5.0)
    }

    pub fn reply(&mut self, reply: Reply, now: f64) {
        let content = matches!(reply, Reply::Content(..));
        self.meta_out &= content;
        match reply {
            Reply::Meta(status, body) => self.view.meta_reply(status, &body, now),
            Reply::Content(200, bytes) if !matches!(self.view.state(), State::Gone(_)) => {
                let name = self.view.meta().map_or_else(|| "Document.docx".to_string(), |m| m.name.clone());
                self.inbox.lock().unwrap_or_else(|e| e.into_inner()).push((name, bytes));
                self.opening = true;
                self.view.content_reply(200, Some(()));
            }
            Reply::Content(status, _) => self.view.content_reply(status, None),
        }
        if content {
            // Still opening: the server gave no answer, so it is asked again.
            self.content_asked = self.view.state() != State::Loading;
        }
        if matches!(self.view.state(), State::Gone(_) | State::TooBig) && !self.cleared {
            // The document leaves memory: a turned-off link ends open tabs.
            self.cleared = true;
            self.has_comments = false;
            self.opening = false;
            self.inbox.lock().unwrap_or_else(|e| e.into_inner()).clear();
            let mut blank = wordcraft_engine::blank_document(&Default::default());
            crate::shell::docs_defaults(&mut blank);
            self.app.session.set_document(blank);
        }
    }

    /// One frame of the app's own work, then (once the document is in) Viewing mode: typing and
    /// formatting refused, tracked changes and comments shown with their authors.
    pub fn logic(&mut self, ctx: &egui::Context) {
        if !self.download_allowed() {
            refuse_copy_input(ctx);
        }
        self.app.logic(ctx);
        if self.opening && self.inbox.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
            self.opening = false;
            crate::shell::run(&mut self.app, "view.viewing", serde_json::json!({ "value": true }));
            crate::shell::run(&mut self.app, "review.markup", serde_json::json!({ "value": "all" }));
            // James Q1: comments are shown with their authors, as a signed-in View-only person sees them.
            let list = self.app.session.run("review.comments", &serde_json::json!({})).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
            // Suggestions are listed in the same panel (card 360 S3), so a document with only those opens it too.
            let suggested = !wordcraft_engine::cmd::review::suggestion_groups(&self.app.session, wordcraft_doc::StoryRef::Body).is_empty();
            self.has_comments = suggested || list.iter().any(|c| c.get("parent").is_none_or(serde_json::Value::is_null));
            self.app.session.view.comments_pane = self.has_comments;
            // The approved mockup: no menus and no ruler.
            self.app.session.view.ruler = false;
        }
        // Nothing a visitor does is ever a change to keep.
        self.app.session.dirty = false;
    }

    /// The page: the public header, then the document or the message. `true` for the frame the
    /// Download button was clicked (the caller then goes to the download address).
    pub fn ui(&mut self, ui: &mut egui::Ui) -> bool {
        let look = *starbase_design::ui::Look::pick(false);
        match self.view.state() {
            State::Loading => {
                ui.centered_and_justified(|ui| ui.label(self.view.opening("Opening the shared file")));
                false
            }
            State::Shown => {
                let (name, download) = self.view.meta().map(|m| (m.name.clone(), m.download)).unwrap_or_default();
                let mut clicked = false;
                egui::Panel::top("public_head").frame(egui::Frame::NONE).show_separator_line(false).show(ui, |ui| {
                    clicked = public_bar::show(ui, &Bar { app: "docs", name: &name, download }).download;
                });
                if self.has_comments {
                    self.shell.public_comments(&mut self.app, ui);
                }
                self.app.ui(ui);
                if !download {
                    // The page copies in its own drawing (Ctrl+C, Copy in its menu), after `logic`:
                    // whatever it asked the browser to copy is dropped here, the frame's last step.
                    refuse_copy(ui.ctx());
                }
                clicked
            }
            State::Gone(why) => {
                starbase_design::ui::status_page(ui, &look, None, why.heading(), why.line(), &[]);
                false
            }
            State::TooBig => {
                starbase_design::ui::status_page(
                    ui,
                    &look,
                    None,
                    starbase_design::public_view::TOO_BIG_HEADING,
                    "Ask the person who shared it for another way to see it.",
                    &[],
                );
                false
            }
        }
    }

    #[cfg(test)]
    pub fn gone(&self) -> Option<starbase_design::public_view::Gone> {
        match self.view.state() {
            State::Gone(g) => Some(g),
            _ => None,
        }
    }
}

/// View only: whatever the app asked the browser to copy is dropped before it leaves the frame.
pub fn refuse_copy(ctx: &egui::Context) {
    ctx.output_mut(|o| o.commands.retain(|c| !matches!(c, egui::OutputCommand::CopyText(_))));
}

/// View only, before the app sees the frame's input: the browser's Copy and Cut never reach the
/// page, nor WordCraft's own Print keys (Ctrl+P and its other shortcuts open its Print page).
pub fn refuse_copy_input(ctx: &egui::Context) {
    ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Copy | egui::Event::Cut) && !is_print_key(e)));
}

/// WordCraft's Print shortcuts: Ctrl+P, Ctrl+Shift+F12, Ctrl+F2, Ctrl+Alt+I.
fn is_print_key(e: &egui::Event) -> bool {
    use egui::Key;
    let egui::Event::Key { key, modifiers: m, .. } = e else { return false };
    m.command
        && match key {
            Key::P => !m.alt && !m.shift,
            Key::F12 => m.shift && !m.alt,
            Key::F2 => !m.alt && !m.shift,
            Key::I => m.alt && !m.shift,
            _ => false,
        }
}

#[cfg(target_arch = "wasm32")]
pub use browser::start;

/// The browser half: fetches, the visibility hook, the eframe runner. Public mode only.
#[cfg(target_arch = "wasm32")]
mod browser {
    use super::{PublicDocs, Reply, Req, path_of, route};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use wordcraft_ui_egui::{HostChrome, Inbox, Services, WordApp};

    pub async fn start(canvas: web_sys::HtmlCanvasElement, token: String) {
        let visible = Rc::new(Cell::new(false));
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            let flag = visible.clone();
            let d = doc.clone();
            let on = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
                if d.visibility_state() == web_sys::VisibilityState::Visible {
                    flag.set(true);
                }
            });
            let _ = doc.add_event_listener_with_callback("visibilitychange", wasm_bindgen::JsCast::unchecked_ref(on.as_ref()));
            on.forget();
        }
        let result = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(move |cc| {
                    crate::bundled_fonts::add();
                    crate::bundled_fonts::fetch_office(cc.egui_ctx.clone());
                    egui_extras::install_image_loaders(&cc.egui_ctx);
                    let inbox: Inbox = Inbox::default();
                    let services = Services { inbox: Some(inbox.clone()), ..Services::default() };
                    let mut app = WordApp::new(
                        wordcraft_engine::Session::new({
                            let mut d = wordcraft_engine::blank_document(&wordcraft_ui_egui::i18n::system_region());
                            crate::shell::docs_defaults(&mut d);
                            d
                        }),
                        services,
                    )
                    .with_chrome(HostChrome { title_bar: false, ribbon: false, status_bar: false });
                    crate::looks::apply(&mut app);
                    crate::theme::install(&cc.egui_ctx);
                    Ok(Box::new(Shell {
                        docs: PublicDocs::new(&token, inbox, app),
                        token: token.clone(),
                        replies: Rc::default(),
                        visible,
                        copy_bridge: false,
                    }))
                }),
            )
            .await;
        if let Err(e) = result {
            log::error!("public view failed to start: {e:?}");
        } else if let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("stardocs_loading")) {
            starbase_design::scheme::remove_after_first_paint(el);
        }
    }

    struct Shell {
        docs: PublicDocs,
        token: String,
        replies: Rc<RefCell<Vec<Reply>>>,
        visible: Rc<Cell<bool>>,
        copy_bridge: bool,
    }

    impl Shell {
        fn fetch(&self, req: Req, ctx: &egui::Context) {
            let (url, replies, ctx) = (path_of(&self.token, req), self.replies.clone(), ctx.clone());
            wasm_bindgen_futures::spawn_local(async move {
                let extra = (req == Req::Content).then_some(("X-Starbase-Viewer", "1"));
                let reply = match crate::server::fetch_with("GET", &url, None, extra, None).await {
                    Ok((s, _, body)) if req == Req::Meta => Reply::Meta(s, String::from_utf8_lossy(&body).into_owned()),
                    Ok((s, _, body)) => Reply::Content(s, body),
                    // A network blip: not a verdict on the link, so the document stays.
                    Err(_) if req == Req::Meta => Reply::Meta(0, String::new()),
                    Err(_) => Reply::Content(0, Vec::new()),
                };
                replies.borrow_mut().push(reply);
                ctx.request_repaint();
            });
        }
    }

    impl eframe::App for Shell {
        fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
            let now = ctx.input(|i| i.time);
            let replies = std::mem::take(&mut *self.replies.borrow_mut());
            for r in replies {
                self.docs.reply(r, now);
            }
            for req in self.docs.due(now, self.visible.replace(false)) {
                self.fetch(req, ctx);
            }
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(self.docs.wake_in(now)));
            self.docs.logic(ctx);
            crate::bundled_fonts::fetch_emoji_if_met(ctx);
            if !self.copy_bridge && self.docs.download_allowed() {
                // Copy and Print are allowed only when View only is off.
                self.copy_bridge = true;
                starbase_clipboard::install_copy_bridge();
            }
            if !self.docs.download_allowed()
                && let Some(root) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element())
            {
                let class = root.class_name();
                if !class.split(' ').any(|c| c == "sb-noprint") {
                    root.set_class_name(&format!("{class} sb-noprint"));
                }
            }
        }

        /// As the Slides viewer: without it the lines before the file is there stand on dark grey.
        fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
            [0.957, 0.961, 0.980, 1.0]
        }

        fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
            if self.docs.ui(ui)
                && let Some(w) = web_sys::window()
            {
                let _ = w.location().set_href(&route(&self.token, "download"));
            }
        }
    }
}

#[cfg(test)]
#[path = "public_tests.rs"]
mod tests;
