//! The browser shell: web `Services`, drag-and-drop, the unsaved-changes guard and the eframe web
//! runner. Adapted from DeckCraft's apps/deckcraft-web/src/web.rs (MIT OR Apache-2.0): our window
//! (`shell`) draws the menus and toolbar around DeckCraft's slides, and a presentation opened
//! from the Starbase home screen is read and saved through the server (`server`).

use std::cell::Cell;
use std::rc::Rc;

use deckcraft_engine::Session;
use deckcraft_ui_egui::{Inbox, InboxEvent, InboxFile, Services, SlideApp};
use starbase_design::browser_file::query_param;
use wasm_bindgen::JsCast as _;

use crate::server::Link;
use crate::shell::{Drive, Shell};

const PRESENTATION_EXTS: &[&str] = &["pptx", "potx", "ppsx", "txt", "md"];
const PICTURE_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp"];
const AUDIO_EXTS: &[&str] = &["wav", "mp3", "m4a", "aac", "flac", "ogg", "opus", "aif", "aiff"];
const VIDEO_EXTS: &[&str] = &["mp4", "m4v", "mov", "webm"];
const CANVAS_ID: &str = "starslides_canvas";
const LOADING_ID: &str = "starslides_loading";

pub fn start() {
    eframe::WebLogger::init(log::LevelFilter::Info).ok();
    wasm_bindgen_futures::spawn_local(async {
        let Some(document) = web_sys::window().and_then(|w| w.document()) else {
            log::error!("no document");
            return;
        };
        let Some(canvas) = document.get_element_by_id(CANVAS_ID).and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok()) else {
            log::error!("missing <canvas id=\"{CANVAS_ID}\">");
            return;
        };
        // Card 355 S3e: a public link (`?view=public#pl=<token>`) is the read-only viewer and nothing
        // else: this check comes first, so none of the editor's set-up below (unload guard, preview
        // on leaving, settings sync, host bridge, server link) ever runs for a visitor.
        if let Some(token) = crate::public_web::token() {
            crate::public_web::start(canvas, token).await;
            return;
        }
        starbase_design::page_person::install();
        crate::menu_keys::keep();
        // Opened from the Starbase home screen (`?file=` / `?new=`): the server keeps the file
        // (server.rs). Otherwise a page framing the app (`?host=parent`, `data-host="page"`) may
        // keep it (host.rs); the presenter popup is neither.
        let popup = crate::presenter::token().is_some();
        let from_server = !popup && (query_param("file").is_some() || query_param("new").is_some());
        let bridge = if popup || from_server { None } else { crate::host::Bridge::detect(&canvas) };
        let app_bridge = bridge.clone();
        let dirty = Rc::new(Cell::new(false));
        if !popup
            && bridge.is_none()
            && let Err(e) = guard_unload(dirty.clone())
        {
            log::error!("no unsaved-changes guard: {e}");
        }
        if !popup && let Err(e) = send_preview_on_leave() {
            log::error!("no preview send on leaving: {e}");
        }
        // WebGL2 through glow: no WebGPU path, a smaller download (docs/research/wordcraft-trim.md).
        let options = eframe::WebOptions::default();
        let runner = eframe::WebRunner::new();
        // Card 403: a crash, also one while starting, puts a message with Reload over the page.
        let crash = starbase_design::crash::watch({
            let runner = runner.clone();
            move || runner.has_panicked()
        });
        let result = runner
            .start(
                canvas,
                options,
                Box::new(move |cc| {
                    egui_extras::install_image_loaders(&cc.egui_ctx);
                    crate::fonts::add();
                    deckcraft_ui_egui::install_ime_pass_hooks(&cc.egui_ctx);
                    if let Some(token) = crate::presenter::token() {
                        let presenter = crate::presenter::Popup::new(token, cc.egui_ctx.clone()).map_err(std::io::Error::other)?;
                        return Ok(Box::new(presenter) as Box<dyn eframe::App>);
                    }
                    starbase_clipboard::watch_focus();
                    // Copying to other programs works on plain http too (card 430).
                    starbase_clipboard::install_copy_bridge();
                    let inbox: Inbox = Inbox::default();
                    let appearance = watch_appearance(&cc.egui_ctx);
                    let mode = if appearance.get() { crate::theme::Mode::Dark } else { crate::theme::Mode::Light };
                    let mut shell = Shell::new(mode);
                    shell.appearance = Some(appearance);
                    let mut services = services(inbox.clone(), cc.egui_ctx.clone(), shell.presenter_flag());
                    if let Some(bridge) = &app_bridge {
                        bridge.connect(&mut services, cc.egui_ctx.clone());
                    }
                    let link = if from_server { Link::detect(cc.egui_ctx.clone()) } else { None };
                    if let Some(link) = &link {
                        link.connect(&mut services);
                    }
                    let mut app = SlideApp::new(Session::new(), services).with_chrome(crate::shell::chrome());
                    // The server or the host page sends the presentation; an empty one meanwhile,
                    // which the first file takes the place of.
                    if link.is_some() || app_bridge.is_some() {
                        // The empty one is also what `?new=1` saves as the new file (`Link::open`), so it
                        // starts in the shared default font too; a file that arrives replaces it.
                        match app.start_for_host() {
                            Ok(_) => crate::fonts::default_look(&mut app.session),
                            Err(e) => log::error!("new presentation: {e}"),
                        }
                    } else if query_has("sample") {
                        if let Err(e) = deckcraft_engine::sample::open_sample(&mut app.session) {
                            log::error!("sample deck: {e}");
                        }
                    } else if let Err(e) = app.run("file.new", serde_json::json!({})).map(|_| crate::fonts::default_look(&mut app.session)) {
                        log::error!("new presentation: {e}");
                    }
                    if let Some(link) = &link {
                        link.stands_in(&app);
                        link.open(&mut app);
                    }
                    if app_bridge.is_some()
                        && let Some(author) = query_param("author")
                    {
                        crate::host::Bridge::set_author(&mut app, &author);
                    }
                    crate::api::install(&mut app, cc.egui_ctx.clone());
                    let hook = crate::testhook::TestHook::install(&cc.egui_ctx);
                    let fonts = Rc::new(Cell::new(0));
                    crate::fonts::fetch_more(fonts.clone(), cc.egui_ctx.clone());
                    // Spelling starts from `logic` once the account's choice is known (card 142 slice 6b).
                    let comment = shell.comment.for_page();
                    Ok(Box::new(WebShell {
                        app,
                        inbox,
                        bridge: app_bridge,
                        link,
                        shell,
                        once: crate::once::Once::default(),
                        hook,
                        dirty,
                        fonts,
                        fonts_seen: 0,
                        fullscreen: crate::fullscreen::Fullscreen::new(comment),
                    }))
                }),
            )
            .await;
        if result.is_ok() {
            crash.started(|target, name, mut heard| runner.add_event_listener::<web_sys::Event>(target, name, move |_, _| heard()).is_ok());
        }
        if let Some(bridge) = &bridge {
            match &result {
                Ok(()) => bridge.post_ready(),
                Err(e) => bridge.post_failed(&format!("{e:?}")),
            }
        }
        if let Some(el) = document.get_element_by_id(LOADING_ID) {
            match result {
                // After the first frame is on screen, so the bare page never shows between the two (card 256).
                Ok(()) => starbase_design::scheme::remove_after_first_paint(el),
                Err(e) => el.set_inner_html(&format!("<p>Starbase Slides failed to start: {e:?}</p><p>A browser with WebGL2 is required.</p>")),
            }
        }
    });
}

/// The shared Starbase colour scheme (Match system, Light or Dark, chosen in Settings): the one
/// reader in the design crate, kept current when the choice or the computer's setting changes.
fn watch_appearance(ctx: &egui::Context) -> Rc<Cell<bool>> {
    starbase_design::scheme::watch_dark(ctx)
}

fn query() -> String {
    web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default()
}

/// Whether the URL has the flag `key` (a whole parameter, never a substring).
fn query_has(key: &str) -> bool {
    web_sys::UrlSearchParams::new_with_str(&query()).is_ok_and(|q| q.has(key))
}

struct WebShell {
    app: SlideApp,
    inbox: Inbox,
    bridge: Option<crate::host::Bridge>,
    link: Option<Link>,
    shell: Shell,
    /// Cut, copy and paste happen once (card 430).
    once: crate::once::Once,
    hook: Option<crate::testhook::TestHook>,
    /// Unsaved changes, for the leave-page guard.
    dirty: Rc<Cell<bool>>,
    /// Font faces fetched after start so far (`fonts::fetch_more`), and how many the slides were
    /// last drawn with: when more arrive, the slides are drawn again in them.
    fonts: Rc<Cell<usize>>,
    fonts_seen: usize,
    /// A slideshow fills the screen.
    fullscreen: crate::fullscreen::Fullscreen,
}

impl eframe::App for WebShell {
    /// What shows wherever a frame draws nothing: the panel colour of the current look. eframe's
    /// default is a near-black grey, which flashed dark between the light loading screen and the
    /// page (card 256).
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Settings that follow the account (card 142): send due saves, catch up on focus.
        starbase_design::settings_sync::tick("../", ctx.input(|i| i.focused));
        crate::spelling::follow(ctx);
        // The colour scheme follows the account: a change refreshes the shared dark flag.
        // Not before the one-time question (asked in Drive) is settled (card 142 slice 4).
        if !starbase_design::settings_ask::hold() {
            let _ = starbase_design::scheme::follow_account();
        }
        if let Some(bridge) = &self.bridge {
            bridge.open_files(&mut self.app);
        }
        if let Some(link) = &self.link {
            link.before(&mut self.app);
        }
        if self.fonts.get() != self.fonts_seen {
            self.fonts_seen = self.fonts.get();
            self.app.textures.invalidate();
            self.shell.print.fonts_came();
        }
        // Card 458: the keys by which the engine would put another presentation on the page do what
        // our own menu does.
        let mac = ctx.os().is_mac();
        if let Some(link) = &self.link
            && let Some(door) = ctx.input_mut(|i| starbase_design::own_doc::take_doors(&mut i.events, mac))
        {
            self.shell.door_key(&mut self.app, link, door, ctx);
        }
        self.app.logic(ctx);
        if let Some(link) = &self.link {
            link.tick(&mut self.app, ctx);
        }
        if let Some(bridge) = &self.bridge {
            bridge.report_dirty(&self.app);
        }
        let no_file = self.link.as_ref().is_some_and(|l| l.no_file().is_some());
        self.dirty.set(crate::shell::unsaved_here(&self.app, &self.shell));
        self.fullscreen.tick(&mut self.app, ctx, no_file, self.shell.window_over(&self.app, ctx));
        if self.app.show.is_none()
            && let Some(host) = self.app.services.presenter.as_mut()
        {
            host.close();
        }
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        crate::emacs_keys::strip(ctx, raw);
        let refused = starbase_clipboard::last_copy().is_some_and(|(ok, _)| !ok);
        let only_here = web_sys::window().is_some_and(|w| !w.is_secure_context()) && refused && starbase_clipboard::own_copy_current();
        let own = crate::once::Own::of(ctx, &self.app, only_here);
        self.once.frame(ctx, &mut raw.events, &own);
        // Card 417: on the way back from an older version the page is not the file yet: keys go
        // nowhere, and typing is answered with why.
        if let Some(link) = self.link.as_ref().filter(|l| l.holds_keys()) {
            if raw.events.iter().any(|e| matches!(e, egui::Event::Text(_) | egui::Event::Paste(_))) {
                link.say_not_open();
            }
            raw.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::Key { pressed: true, .. } | egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Cut | egui::Event::Ime(_)
                )
            });
        }
        starbase_design::copy_out::begin(ctx, &mut raw.events);
        self.shell.help_keys(&self.app, ctx, &mut raw.events);
        // Browsers cannot read dropped files synchronously: consume this pass's drops here and
        // deliver them through the inbox once read.
        for f in std::mem::take(&mut raw.dropped_files) {
            // It would go into the empty presentation that stands there for the file.
            if let Some(link) = self.link.as_ref().filter(|l| l.no_file().is_some()) {
                link.say_not_open();
                continue;
            }
            if let Some(link) = &self.link
                && f.path().file_name().is_some_and(|n| !crate::own::drop_belongs(&n.to_string_lossy()))
            {
                link.news(starbase_design::own_doc::DROPPED.into());
                continue;
            }
            let id = self.app.begin_external_file("drop");
            let inbox = self.inbox.clone();
            let ctx = ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let name = f.path().file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "dropped".into());
                match f.bytes_async().await {
                    Ok(bytes) => push_inbox(&inbox, InboxEvent::File(InboxFile { id, name, bytes })),
                    Err(e) => {
                        log::error!("couldn't read dropped file {name}: {e}");
                        push_inbox(&inbox, InboxEvent::Cancelled { id });
                    }
                }
                ctx.request_repaint();
            });
        }
        self.app.raw_input_hook(ctx, raw);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let drive = self.link.as_ref().map(|l| l as &dyn Drive);
        if let Some(hook) = &self.hook {
            hook.process(&mut self.app, &mut self.shell, drive, ui.ctx());
        }
        self.shell.ui(&mut self.app, ui, drive);
        let look = starbase_design::ui::Look::pick(self.shell.mode.is_dark());
        crate::waiting::page(&mut self.app, &mut self.shell, ui, drive, look);
        self.shell.own_windows(&mut self.app, ui.ctx());
        self.fullscreen.cover(self.shell.window_over(&self.app, ui.ctx()));
        self.dirty.set(crate::shell::unsaved_here(&self.app, &self.shell));
        if let Some(link) = &self.link {
            link.keep_own(&mut self.app);
        }
        crate::pasteprompt::ui(ui.ctx());
        crate::pasteprompt::note_copies(ui.ctx());
        let mark = self.app.session.active().map_or(0, |d| d.revision);
        let taken = starbase_design::copy_out::taken(ui.ctx(), mark);
        starbase_design::copy_out::end_frame(ui.ctx(), None, taken);
    }
}

/// Web services: the browser file picker (bytes arrive through the inbox) and downloads.
fn services(inbox: Inbox, ctx: egui::Context, asked_presenter: Rc<Cell<bool>>) -> Services {
    let open_inbox = inbox.clone();
    let presenter = match crate::presenter::BrowserHost::new(ctx.clone()) {
        Ok(host) => Some(Box::new(host) as Box<dyn deckcraft_ui_egui::presenter::Host>),
        Err(error) => {
            log::error!("Presenter window: {error}");
            None
        }
    };
    let paste_inbox = inbox.clone();
    let paste_ctx = ctx.clone();
    Services {
        menu_paste: Some(crate::pasteprompt::menu_paste_hook(paste_inbox, paste_ctx)),
        copied: Some(crate::pasteprompt::copied_hook()),
        presenter,
        open_async: Some(Box::new(move |purpose: &str, request: u64| {
            let inbox = open_inbox.clone();
            let ctx = ctx.clone();
            let dialog = match purpose {
                "picture" => rfd::AsyncFileDialog::new().add_filter("Pictures", PICTURE_EXTS),
                "audio" => rfd::AsyncFileDialog::new().add_filter("Audio", AUDIO_EXTS),
                "video" => rfd::AsyncFileDialog::new().add_filter("Video", VIDEO_EXTS),
                _ => rfd::AsyncFileDialog::new().add_filter("Presentations", PRESENTATION_EXTS),
            };
            wasm_bindgen_futures::spawn_local(async move {
                let Some(file) = dialog.pick_file().await else {
                    push_inbox(&inbox, InboxEvent::Cancelled { id: request });
                    ctx.request_repaint();
                    return;
                };
                let bytes = file.read().await;
                push_inbox(&inbox, InboxEvent::File(InboxFile { id: request, name: file.file_name(), bytes }));
                ctx.request_repaint();
            });
        })),
        write: Some(Box::new(|name: &str, bytes: &[u8]| download(name, bytes))),
        download: Some(Box::new(|name: &str, bytes: &[u8]| {
            if let Err(e) = download(name, bytes) {
                log::error!("download of {name} failed: {e}");
            }
        })),
        inbox: Some(inbox),
        // DeckCraft opens its presenter window when there are two screens. A browser tells only
        // through `screen.isExtended` (Chromium); otherwise only View › Presenter view asks for it,
        // and Slideshow shows the slides alone, full screen, as Google Slides does.
        displays: Some(Box::new(move || Some(if asked_presenter.get() || screen_extended() { 2 } else { 1 }))),
        ..Default::default()
    }
}

/// Whether the browser says the screen is part of a multi-screen setup (`screen.isExtended`).
fn screen_extended() -> bool {
    web_sys::window()
        .and_then(|w| w.screen().ok())
        .and_then(|s| js_sys::Reflect::get(&s, &"isExtended".into()).ok())
        .is_some_and(|v| v.as_bool() == Some(true))
}

fn push_inbox(inbox: &Inbox, event: InboxEvent) {
    inbox.lock().unwrap_or_else(|e| e.into_inner()).push(event);
}

/// Asks before leaving the page while something isn't saved (the server link's saves, or
/// changes in a presentation that has no server behind it).
/// Leaving the page (tab closed, back to Drive) or hiding it sends a preview picture that is
/// still waiting for its 30 s, so Drive never keeps the generic icon after a quick edit (card 266).
fn send_preview_on_leave() -> Result<(), String> {
    let window = web_sys::window().ok_or("no window")?;
    let on_hide = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(crate::server::flush_thumb);
    window.add_event_listener_with_callback("pagehide", on_hide.as_ref().unchecked_ref()).map_err(|e| format!("{e:?}"))?;
    on_hide.forget();
    let on_change = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(|| {
        if web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.hidden()) {
            crate::server::flush_thumb();
        }
    });
    if let Some(doc) = window.document() {
        doc.add_event_listener_with_callback("visibilitychange", on_change.as_ref().unchecked_ref()).map_err(|e| format!("{e:?}"))?;
    }
    on_change.forget();
    Ok(())
}

fn guard_unload(dirty: Rc<Cell<bool>>) -> Result<(), String> {
    let window = web_sys::window().ok_or("no window")?;
    let guard = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::BeforeUnloadEvent)>::new(move |e: web_sys::BeforeUnloadEvent| {
        if !starbase_design::crash::reloading()
            && crate::shell::should_guard_unload(dirty.get() || crate::spelling::unsent(), crate::server::unsaved())
        {
            e.prevent_default();
            e.set_return_value("unsaved");
        }
    });
    window.add_event_listener_with_callback("beforeunload", guard.as_ref().unchecked_ref()).map_err(|e| format!("{e:?}"))?;
    guard.forget();
    Ok(())
}

/// Trigger a browser download of `bytes` named after the last component of `path`.
pub(crate) fn download(path: &str, bytes: &[u8]) -> Result<(), String> {
    let js = |e: wasm_bindgen::JsValue| format!("{e:?}");
    let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "presentation".into());
    let window = web_sys::window().ok_or("no window")?;
    let document = window.document().ok_or("no document")?;
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type(mime_for(&name));
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts).map_err(js)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(js)?;
    let a: web_sys::HtmlAnchorElement = document.create_element("a").map_err(js)?.dyn_into().map_err(|_| "not an anchor")?;
    a.set_href(&url);
    a.set_download(&name);
    a.style().set_property("display", "none").map_err(js)?;
    let body = document.body().ok_or("no body")?;
    body.append_child(&a).map_err(js)?;
    a.click();
    a.remove();
    let revoke = wasm_bindgen::closure::Closure::once_into_js(move || {
        web_sys::Url::revoke_object_url(&url).ok();
    });
    window.set_timeout_with_callback_and_timeout_and_arguments_0(revoke.unchecked_ref(), 10_000).map_err(js)?;
    Ok(())
}

fn mime_for(name: &str) -> &'static str {
    match name.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("pdf") => "application/pdf",
        Some("gif") => "image/gif",
        Some("txt") => "text/plain",
        Some("pptx") => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}
