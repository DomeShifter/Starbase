//! Card 355 S3e: the browser side of the public-link viewer (`public.rs`): the three fetches, the
//! tab-visible hook, the key refusals for View only (Ctrl+C / X / P / S), and full screen. This is
//! the whole start-up in public mode: it runs INSTEAD of `web::start`'s editor set-up, so the
//! unload guard, preview-on-leave, settings sync, grammar, host bridge and server link never exist.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use deckcraft_engine::Session;
use deckcraft_ui_egui::{Services, SlideApp};
use wasm_bindgen::JsCast as _;
use wasm_bindgen_futures::JsFuture;

use crate::public::{Inbox, Net, Page, Reply, Route};

/// The token of this page, when it was opened as a public link (`?view=public#pl=<token>`).
pub fn token() -> Option<String> {
    let loc = web_sys::window()?.location();
    crate::public::token_from(&loc.search().ok()?, &loc.hash().ok()?)
}

struct WebNet {
    token: String,
    inbox: Inbox,
    ctx: egui::Context,
}

impl Net for WebNet {
    fn get(&self, route: Route) {
        // Relative to `slides/`: the server's own public routes, nothing else.
        let url = format!("../api/public/{}/{}", self.token, route.path());
        let (inbox, ctx) = (self.inbox.clone(), self.ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let (status, body) = fetch(&url, route == Route::Content).await.unwrap_or((0, Vec::new()));
            inbox.borrow_mut().push(Reply { route, status, body });
            ctx.request_repaint();
        });
    }
}

/// GET with the sign-in-free cookies of this site only (the unlock cookie of a password link).
/// `viewer`: the `X-Starbase-Viewer` header the content route asks for.
async fn fetch(url: &str, viewer: bool) -> Result<(u16, Vec<u8>), String> {
    let init = web_sys::RequestInit::new();
    init.set_method("GET");
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    if viewer {
        let headers = web_sys::Headers::new().map_err(|e| format!("{e:?}"))?;
        headers.set("X-Starbase-Viewer", "1").map_err(|e| format!("{e:?}"))?;
        init.set_headers(&headers);
    }
    let req = web_sys::Request::new_with_str_and_init(url, &init).map_err(|e| format!("{e:?}"))?;
    let window = web_sys::window().ok_or("no window")?;
    let resp: web_sys::Response = JsFuture::from(window.fetch_with_request(&req))
        .await
        .map_err(|_| "the network request failed".to_string())?
        .dyn_into()
        .map_err(|_| "bad reply")?;
    let buf = JsFuture::from(resp.array_buffer().map_err(|e| format!("{e:?}"))?).await.map_err(|e| format!("{e:?}"))?;
    Ok((resp.status(), js_sys::Uint8Array::new(&buf).to_vec()))
}

/// Starts the viewer on `canvas`.
pub async fn start(canvas: web_sys::HtmlCanvasElement, token: String) {
    let window = web_sys::window();
    let document = window.as_ref().and_then(|w| w.document());
    // A light app: never the dark class the page's script may have set. `sb-noprint` hides the page
    // when printing (index.html); it is set from the start and lifted only when the link allows copies.
    if let Some(root) = document.as_ref().and_then(|d| d.document_element()) {
        root.set_class_name("sb-noprint");
    }
    let visible = Rc::new(Cell::new(false));
    if let (Some(w), Some(d)) = (window.as_ref(), document.as_ref()) {
        let (flag, d2) = (visible.clone(), d.clone());
        let on_change = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
            if !d2.hidden() {
                flag.set(true);
            }
        });
        let _ = d.add_event_listener_with_callback("visibilitychange", on_change.as_ref().unchecked_ref());
        on_change.forget();
        let _ = w;
    }
    let result = eframe::WebRunner::new()
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(move |cc| {
                egui_extras::install_image_loaders(&cc.egui_ctx);
                crate::fonts::add();
                let inbox: Inbox = Rc::new(RefCell::new(Vec::new()));
                let net = WebNet { token, inbox: inbox.clone(), ctx: cc.egui_ctx.clone() };
                let app = SlideApp::new(Session::new(), Services::default()).with_chrome(crate::shell::chrome());
                let page = Page::new(app, Box::new(net), inbox);
                keys(page.view_only_flag());
                listen_full_screen();
                let fonts = Rc::new(Cell::new(0));
                crate::fonts::fetch_more(fonts.clone(), cc.egui_ctx.clone());
                Ok(Box::new(Web { page, visible, fonts, fonts_seen: 0, noprint: None }))
            }),
        )
        .await;
    if let Some(el) = document.as_ref().and_then(|d| d.get_element_by_id("starslides_loading")) {
        match result {
            Ok(()) => starbase_design::scheme::remove_after_first_paint(el),
            Err(e) => el.set_inner_html(&format!("<p>Starbase Slides failed to start: {e:?}</p><p>A browser with WebGL2 is required.</p>")),
        }
    }
}

/// While View only: Ctrl/Cmd + C, X, P or S do nothing (the page never installs the clipboard bridge,
/// and the browser's own Print is swallowed here; `index.html` blanks the page for print anyway).
fn keys(view_only: Rc<Cell<bool>>) {
    let Some(window) = web_sys::window() else { return };
    let key = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |e: web_sys::KeyboardEvent| {
        let Some(press) = starbase_design::browser::read_press(&e) else { return };
        if crate::public::refuses(!view_only.get(), e.ctrl_key() || e.meta_key(), &press.key) {
            e.prevent_default();
            e.stop_immediate_propagation();
        }
    });
    let opts = web_sys::AddEventListenerOptions::new();
    opts.set_capture(true);
    let _ = window.add_event_listener_with_callback_and_add_event_listener_options("keydown", key.as_ref().unchecked_ref(), &opts);
    key.forget();
}

struct Web {
    page: Page,
    visible: Rc<Cell<bool>>,
    fonts: Rc<Cell<usize>>,
    fonts_seen: usize,
    /// The print class last set (None = the start-up one, View only).
    noprint: Option<bool>,
}

impl eframe::App for Web {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.957, 0.961, 0.980, 1.0]
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let became_visible = self.visible.replace(false);
        self.page.logic(ctx, js_sys::Date::now() / 1000.0, became_visible);
        if self.fonts.get() != self.fonts_seen {
            self.fonts_seen = self.fonts.get();
            self.page.fonts_changed();
        }
        for (name, bytes) in self.page.take_saved() {
            if let Err(e) = crate::web::download(&name, &bytes) {
                log::error!("download of {name} failed: {e}");
            }
        }
        // Copy and print are allowed only when the link allows a download.
        let view_only = self.page.view_only_flag().get();
        if self.noprint != Some(view_only) {
            self.noprint = Some(view_only);
            if let Some(root) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element()) {
                root.set_class_name(if view_only { "sb-noprint" } else { "" });
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.page.ui(ui);
        // The Full screen button: the click listener below reads its place.
        if let Some(r) = ui.ctx().data(|d| d.get_temp::<egui::Rect>(crate::shell::slideshow_rect_id())) {
            FULL.with(|f| f.set(Some(r)));
        }
    }
}

thread_local! {
    /// Where the Full screen button is, for the page's own click listener.
    static FULL: Cell<Option<egui::Rect>> = const { Cell::new(None) };
}

/// Full screen on a click on the button, inside the click (see the module note).
pub fn listen_full_screen() {
    let Some(window) = web_sys::window() else { return };
    let click = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::PointerEvent)>::new(move |e: web_sys::PointerEvent| {
        let at = egui::pos2(e.client_x() as f32, e.client_y() as f32);
        if FULL.with(Cell::get).is_some_and(|r| r.contains(at)) {
            if starbase_design::browser::is_fullscreen() {
                starbase_design::browser::exit_fullscreen();
            } else {
                starbase_design::browser::request_fullscreen();
            }
        }
    });
    let opts = web_sys::AddEventListenerOptions::new();
    opts.set_capture(true);
    let _ = window.add_event_listener_with_callback_and_add_event_listener_options("pointerup", click.as_ref().unchecked_ref(), &opts);
    click.forget();
}
