//! Card 355 S3f: Sheets opened from a public link (`/?view=public#pl=<token>`), read-only, signed out.
//!
//! This is a mode of its own, chosen before anything else starts (web.rs `start`): it never builds
//! the Drive home, Files, Live, account, share, preferences sync or the `/api/info` call, so nothing
//! in it can write to the server. It asks only for `GET /api/public/T/meta`, `GET /api/public/T/content`
//! (with the viewer header) and, from the Download button when the link allows it,
//! `GET /api/public/T/download`.
//!
//! The pure part ([`Viewer`]) holds the state and says which requests to make; the browser part
//! (bottom of the file, wasm only) makes them. The shared header, wording and "link gone" rule
//! come from `starbase_design::{public_bar, public_view}`.

use egui::Ui;
use gridcraft_engine::{DocState, Session, Trust};
use gridcraft_ui_egui::{Services, SheetApp};
use starbase_design::public_bar;
use starbase_design::public_view::{Meta, PublicView, State, TOO_BIG_HEADING};

/// The three addresses the viewer may ask for, and nothing else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Meta,
    Content,
    Download,
}

/// The address of a route for a link's token.
pub fn url(token: &str, route: Route) -> String {
    let what = match route {
        Route::Meta => "meta",
        Route::Content => "content",
        Route::Download => "download",
    };
    format!("/api/public/{token}/{what}")
}

/// The token when the page address asks for public mode: the query is exactly `view=public` and the
/// fragment is `pl=<token>` (the token is in the fragment, so a browser never sends it anywhere).
pub fn token(search: &str, hash: &str) -> Option<String> {
    if search.strip_prefix('?') != Some("view=public") {
        return None;
    }
    let t = hash.strip_prefix("#pl=")?;
    (!t.is_empty() && t.len() <= 64 && t.chars().all(|c| c.is_ascii_alphanumeric())).then(|| t.to_string())
}

/// Takes the copy and cut keys' events out of this frame's input: View only forbids copying.
pub fn refuse_copy(raw: &mut egui::RawInput) {
    raw.events.retain(|e| !matches!(e, egui::Event::Copy | egui::Event::Cut));
}

/// Takes out of this frame's input everything that starts a cell edit: typed text, pasted text,
/// Enter, F2, Delete and Backspace. (GridCraft's `begin_edit` does not look at read-only; a double-click
/// is stopped after the frame, see [`Viewer::block_editing`].)
pub fn refuse_edit_keys(raw: &mut egui::RawInput) {
    raw.events.retain(|e| {
        !matches!(
            e,
            egui::Event::Text(_)
                | egui::Event::Paste(_)
                | egui::Event::Ime(_)
                | egui::Event::Key { key: egui::Key::Enter | egui::Key::F2 | egui::Key::Delete | egui::Key::Backspace, .. }
        )
    });
}

/// Takes copied text out of this frame's output (the page would put it on the clipboard).
pub fn drop_copied_text(ctx: &egui::Context) {
    ctx.output_mut(|o| o.commands.retain(|c| !matches!(c, egui::OutputCommand::CopyText(_))));
}

/// The public viewer: state, the document, and which requests are due.
pub struct Viewer {
    token: String,
    view: PublicView<SheetApp>,
    tabs: crate::bottom::Bottom,
    /// Requests made so far (their addresses), for the tests: only `meta` and `content` appear here
    /// unless the visitor clicked Download.
    pub sent: Vec<String>,
    started: bool,
    /// `meta` was asked and has not answered yet: not asked again meanwhile.
    meta_pending: bool,
    content_asked: bool,
    /// The tab came back to the front since the last check.
    visible_again: bool,
    /// The Download button was clicked and the link allows it.
    download_due: bool,
}

impl Viewer {
    pub fn new(token: String) -> Viewer {
        Viewer {
            token,
            view: PublicView::new(),
            tabs: crate::bottom::Bottom::read_only(),
            sent: Vec::new(),
            started: false,
            meta_pending: false,
            content_asked: false,
            visible_again: false,
            download_due: false,
        }
    }

    #[cfg(test)]
    pub fn state(&self) -> State {
        self.view.state()
    }

    pub fn meta(&self) -> Option<&Meta> {
        self.view.meta()
    }

    #[cfg(test)]
    pub fn app(&self) -> Option<&SheetApp> {
        self.view.doc()
    }

    pub fn app_mut(&mut self) -> Option<&mut SheetApp> {
        self.view.doc_mut()
    }

    /// The link allows downloading (View only is off).
    pub fn may_download(&self) -> bool {
        self.view.meta().is_some_and(|m| m.download)
    }

    /// Takes copy and cut out of this frame's input while View only is on.
    pub fn filter_input(&self, raw: &mut egui::RawInput) {
        refuse_edit_keys(raw);
        if !self.may_download() {
            refuse_copy(raw);
        }
    }

    /// Takes copied text out of this frame's output while View only is on.
    pub fn filter_output(&self, ctx: &egui::Context) {
        if !self.may_download() {
            drop_copied_text(ctx);
        }
    }

    /// The Download button was pressed (the next [`Viewer::due`] makes the request, if the link allows it).
    #[cfg(test)]
    pub fn ask_download(&mut self) {
        self.download_due = true;
    }

    /// The tab became visible again: ask `meta` at the next frame.
    pub fn tab_visible_again(&mut self) {
        self.visible_again = true;
    }

    /// The requests to make now (each is also recorded in [`Viewer::sent`]): `meta` first, `content` once
    /// `meta` says the link is good, `meta` again every minute and when the tab comes back, and
    /// `download` after the button.
    pub fn due(&mut self, now: f64) -> Vec<Route> {
        let mut out = Vec::new();
        let first = !self.started;
        let again = self.view.recheck_due(now, std::mem::take(&mut self.visible_again));
        if first || (again && !self.meta_pending) {
            self.started = true;
            self.meta_pending = true;
            out.push(Route::Meta);
        }
        if self.view.content_due() && !self.content_asked {
            self.content_asked = true;
            out.push(Route::Content);
        }
        if std::mem::take(&mut self.download_due) && self.may_download() {
            out.push(Route::Download);
        }
        self.sent.extend(out.iter().map(|r| url(&self.token, *r)));
        out
    }

    /// The answer to `meta`.
    pub fn meta_reply(&mut self, status: u16, body: &str, now: f64) {
        self.meta_pending = false;
        self.view.meta_reply(status, body, now);
        // A link to another kind of file is not ours to draw.
        if self.view.meta().is_some_and(|m| m.app != "sheets") && self.view.state() == State::Loading {
            self.view.content_reply(200, None);
        }
    }

    /// The answer to `content`: the file's bytes when `status` is 200.
    pub fn content_reply(&mut self, status: u16, bytes: &[u8]) {
        let name = self.view.meta().map_or_else(|| "file.xlsx".to_string(), |m| m.name.clone());
        let opened = (status == 200).then(|| open(&name, bytes).ok()).flatten();
        self.view.content_reply(status, opened);
        // Still opening: the server gave no answer, so it is asked again.
        self.content_asked = self.view.state() != State::Loading;
    }

    /// In how many seconds the page must be drawn again, also when nothing else wakes it.
    #[cfg(any(target_arch = "wasm32", test))]
    pub fn wake_in(&self, now: f64) -> f64 {
        self.view.wake_in(now, 10.0)
    }

    /// Draws the viewer: the bar, the grid and the sheet tabs, or the message in place of them.
    pub fn ui(&mut self, ui: &mut Ui) {
        match self.view.state() {
            State::Loading => {
                ui.painter().rect_filled(ui.max_rect(), 0.0, crate::theme::page());
                ui.vertical_centered(|ui| {
                    ui.add_space(120.0);
                    crate::house::note(ui, self.view.opening("Opening…"));
                });
            }
            State::Gone(why) => self.message(ui, why.heading(), why.line(), false),
            State::TooBig => {
                let line = if self.may_download() { "Download it to open it." } else { "" };
                self.message(ui, TOO_BIG_HEADING, line, true);
            }
            State::Shown => self.shown(ui),
        }
    }

    fn bar(&mut self, ui: &mut Ui) {
        let Some(meta) = self.view.meta() else { return };
        egui::Panel::top("sb_public_bar").exact_size(starbase_design::header::HEIGHT).frame(egui::Frame::NONE).show_separator_line(false).show(
            ui,
            |ui| {
                let out = public_bar::show(ui, &public_bar::Bar { app: "sheets", name: &meta.name, download: meta.download });
                for (name, rect) in &out.targets {
                    crate::house::target(ui.ctx(), name, *rect);
                }
                if out.download {
                    self.download_due = true;
                }
            },
        );
    }

    fn message(&mut self, ui: &mut Ui, heading: &str, line: &str, with_bar: bool) {
        if with_bar {
            self.bar(ui);
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(crate::theme::page())).show(ui, |ui| {
            starbase_design::ui::status_page(ui, crate::theme::look(), None, heading, line, &[]);
        });
    }

    fn shown(&mut self, ui: &mut Ui) {
        self.bar(ui);
        let Some(app) = self.view.doc_mut() else { return };
        // The editor's own sheet tab strip, read-only (bottom.rs): clicking a tab switches sheets.
        self.tabs.ui(app, ui);
        app.ui(ui);
        // Whatever opened a cell editor anyway (a double-click) is closed before the next frame.
        self.block_editing();
    }

    /// No cell editor in a public view: closes one the grid opened.
    fn block_editing(&mut self) {
        if let Some(app) = self.view.doc_mut() {
            app.editor = None;
        }
    }
}

/// Opens the shared file's bytes as a spreadsheet that can only be looked at. Formulas are kept
/// (James, Q4: values and formulas, as a signed-in viewer sees them).
fn open(name: &str, bytes: &[u8]) -> Result<SheetApp, String> {
    let (mut wb, _) = gridcraft_engine::io::open_bytes(name, bytes).map_err(|e| gridcraft_ui_egui::clean_error(&e.to_string()))?;
    let imports = starsheets_sync::from_host(&mut wb);
    let mut doc = DocState::from_saved(wb, None, stem(name), Trust::FromFile);
    if imports {
        doc.calc.recalc_all(std::sync::Arc::make_mut(&mut doc.wb));
    }
    let mut session = Session::new();
    session.add_document(doc);
    session.read_only = true;
    let mut app = SheetApp::new(session, Services::default());
    // Sheets' own title row, menus and toolbar are never drawn here; the public bar replaces them.
    app.chrome = gridcraft_ui_egui::Chrome { title_bar: false, file_tab: false, ribbon: false, sheet_tabs: false, questions: false };
    app.ui.system_theme = false;
    app.ui.animations = false;
    app.ui.sheets_keys = true;
    app.ui.menu_look = Some(crate::shell::MENU_LOOK);
    app.after_engine();
    Ok(app)
}

fn stem(name: &str) -> String {
    name.rsplit_once('.').map_or(name, |(s, _)| s).to_string()
}

#[cfg(test)]
#[path = "public_tests.rs"]
mod tests;

#[cfg(target_arch = "wasm32")]
pub use web::start;

/// The browser part: the page, the requests and the frame loop. Wasm only; the browser check
/// (list E) covers it, the rules it applies are tested above.
#[cfg(target_arch = "wasm32")]
mod web {
    use super::{Route, Viewer, url};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use wasm_bindgen::JsCast as _;

    /// Replies from the network, taken each frame.
    type Inbox = Rc<RefCell<Vec<(Route, u16, Vec<u8>)>>>;

    thread_local!(static TAB_BACK: Cell<bool> = const { Cell::new(false) });

    pub fn start(token: String) {
        crate::fonts::install();
        eframe::WebLogger::init(log::LevelFilter::Info).ok();
        crate::web::launch(Box::new(move |cc| {
            SheetAppSetup::run(&cc.egui_ctx);
            Ok(Box::new(Shell { viewer: Viewer::new(token), inbox: Inbox::default(), webfonts: Default::default(), printing_off: false }))
        }));
    }

    struct SheetAppSetup;
    impl SheetAppSetup {
        fn run(ctx: &egui::Context) {
            let lang = gridcraft_ui_egui::i18n::Language::system();
            gridcraft_ui_egui::SheetApp::setup_context_for_language(ctx, false, lang);
            crate::theme::install(ctx);
            egui_extras::install_image_loaders(ctx);
            // The tab coming back to the front asks `meta` again (a turned-off link ends open tabs).
            let wake = ctx.clone();
            let back = wasm_bindgen::closure::Closure::<dyn Fn()>::new(move || {
                let hidden = web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| js_sys::Reflect::get(&d, &"visibilityState".into()).ok())
                    .and_then(|v| v.as_string())
                    .is_some_and(|s| s != "visible");
                if !hidden {
                    TAB_BACK.with(|t| t.set(true));
                    wake.request_repaint();
                }
            });
            if let Some(d) = web_sys::window().and_then(|w| w.document()) {
                let _ = d.add_event_listener_with_callback("visibilitychange", back.as_ref().unchecked_ref());
            }
            back.forget();
        }
    }

    struct Shell {
        viewer: Viewer,
        inbox: Inbox,
        webfonts: crate::fonts::WebFontLoader,
        printing_off: bool,
    }

    impl Shell {
        fn fetch(&self, route: Route, ctx: &egui::Context) {
            let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
            let address = url(&self.viewer.token, route);
            wasm_bindgen_futures::spawn_local(async move {
                let (status, bytes) = get(&address, route == Route::Content).await.unwrap_or((0, Vec::new()));
                inbox.borrow_mut().push((route, status, bytes));
                ctx.request_repaint();
            });
        }
    }

    /// One GET (nothing else is ever sent from this page). `viewer` adds the header the content
    /// address requires.
    async fn get(address: &str, viewer: bool) -> Result<(u16, Vec<u8>), String> {
        let js = |e: wasm_bindgen::JsValue| format!("{e:?}");
        let init = web_sys::RequestInit::new();
        init.set_method("GET");
        let headers = web_sys::Headers::new().map_err(js)?;
        if viewer {
            headers.set("X-Starbase-Viewer", "1").map_err(js)?;
        }
        init.set_headers(&headers);
        let w = web_sys::window().ok_or("no window")?;
        let req = web_sys::Request::new_with_str_and_init(address, &init).map_err(js)?;
        let resp: web_sys::Response = wasm_bindgen_futures::JsFuture::from(w.fetch_with_request(&req))
            .await
            .map_err(|_| "the server can't be reached".to_string())?
            .dyn_into()
            .map_err(js)?;
        let buf = wasm_bindgen_futures::JsFuture::from(resp.array_buffer().map_err(js)?).await.map_err(js)?;
        Ok((resp.status(), js_sys::Uint8Array::new(&buf).to_vec()))
    }

    impl eframe::App for Shell {
        fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
            crate::theme::page().to_normalized_gamma_f32()
        }

        fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
            starbase_design::typing::install(ctx);
            self.viewer.filter_input(raw);
            if let Some(app) = self.viewer.app_mut() {
                app.raw_input_hook(ctx, raw);
            }
        }

        fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
            let now = ctx.input(|i| i.time);
            if TAB_BACK.with(|t| t.replace(false)) {
                self.viewer.tab_visible_again();
            }
            for (route, status, bytes) in std::mem::take(&mut *self.inbox.borrow_mut()) {
                match route {
                    Route::Meta => self.viewer.meta_reply(status, &String::from_utf8_lossy(&bytes), now),
                    Route::Content => self.viewer.content_reply(status, &bytes),
                    Route::Download => {
                        let name = self.viewer.meta().map(|m| m.name.clone()).unwrap_or_default();
                        if status == 200 {
                            let _ = crate::web::download_file(&name, &bytes);
                        }
                    }
                }
            }
            for route in self.viewer.due(now) {
                self.fetch(route, ctx);
            }
            // Asks `meta` again after a minute even when nothing else wakes the page.
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(self.viewer.wake_in(now)));
            if !self.printing_off && self.viewer.meta().is_some_and(|m| !m.download) {
                self.printing_off = true;
                if let Some(root) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element()) {
                    let was = root.get_attribute("class").unwrap_or_default();
                    let _ = root.set_attribute("class", &format!("{was} sb-noprint"));
                }
            }
            if let Some(m) = self.viewer.meta() {
                web_title(&m.name);
            }
            if let Some(app) = self.viewer.app_mut() {
                crate::external::note_doc(app.session.active().map_or(0, |d| d.uid), None, true, ctx);
                self.webfonts.logic(app, ctx);
                crate::house::keep(ctx);
                app.logic(ctx);
            }
        }

        fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
            let ctx = ui.ctx().clone();
            self.viewer.ui(ui);
            crate::house::style_tooltips(&ctx);
            self.viewer.filter_output(&ctx);
        }
    }

    fn web_title(name: &str) {
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            doc.set_title(name);
        }
    }
}
