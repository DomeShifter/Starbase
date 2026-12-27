//! The browser shell: web `Services`, drag-and-drop, the unsaved-changes guard and the eframe
//! web runner.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use starbase_design::browser_file::query_param;
use wasm_bindgen::JsCast as _;
use wordcraft_engine::Session;
use wordcraft_ui_egui::async_saves::{AsyncSaves, SaveOutcome};
use wordcraft_ui_egui::{HostChrome, Inbox, Services, WordApp};

const DOC_EXTS: &[&str] =
    &["docx", "docm", "dotx", "dotm", "doc", "dot", "odt", "ott", "fodt", "rtf", "txt", "md", "html", "htm", "mht", "mhtml", "tex", "json", "xml"];
const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "wmf", "emf"];
const RECIPIENT_EXTS: &[&str] = wordcraft_engine::cmd::mailings::RECIPIENT_EXTENSIONS;
mod font_store;
const CANVAS_ID: &str = "stardocs_canvas";
const LOADING_ID: &str = "stardocs_loading";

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
        // Card 355 S3d: a public link opens a read-only viewer that shares nothing with the app
        // below (no link, save, preview, preferences, grammar, host bridge): decided FIRST.
        let location = web_sys::window().map(|w| w.location());
        let (search, hash) = location.map(|l| (l.search().unwrap_or_default(), l.hash().unwrap_or_default())).unwrap_or_default();
        if let Some(token) = crate::public::token_from(&search, &hash) {
            crate::public::start(canvas, token).await;
            return;
        }
        starbase_design::page_person::install();
        // Host modes (`craft-web-host`): `?host=parent`, a same-origin page framing WordCraft, opens documents in
        // it and stores what it saves (`host`); unframed there is no parent, so that URL on its
        // own stays the normal app with downloads. `data-host="page"` on the canvas opts a page
        // in instead: it runs WordCraft in its own document and talks over DOM `CustomEvent`s
        // on the canvas (`host`). The host guards leaving the page, so this one doesn't.
        // Opened from the Starbase home screen (`?file=` / `?new=`): the server keeps the file
        // (server.rs) and no host page is involved.
        let from_server = query_param("file").is_some() || query_param("new").is_some();
        let bridge = if from_server { None } else { crate::host::Bridge::detect(&canvas) };
        let app_bridge = bridge.clone();
        let dirty = Rc::new(Cell::new(false));
        let saves = AsyncSaves::default();
        if bridge.is_none()
            && let Err(e) = guard_unload(dirty.clone(), saves.clone())
        {
            log::error!("no unsaved-changes guard: {e}");
        }
        if let Err(e) = send_preview_on_leave() {
            log::error!("no preview send on leaving: {e}");
        }
        if let Err(e) = keep_app_shortcuts() {
            log::error!("browser shortcuts not held back: {e}");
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
                    crate::bundled_fonts::add();
                    crate::bundled_fonts::fetch_office(cc.egui_ctx.clone());
                    // Fonts the user added on an earlier visit (#582); the app notices them arrive.
                    font_store::load_all(cc.egui_ctx.clone());
                    let inbox: Inbox = Inbox::default();
                    let pasted: Inbox = Inbox::default();
                    if let Err(e) = listen_for_pasted_pictures(pasted.clone(), cc.egui_ctx.clone()) {
                        log::error!("pasting pictures is unavailable: {e}");
                    }
                    // The browser's locale picks the new document's paper, the units and the
                    // decimal separator (#838).
                    let mut region = wordcraft_ui_egui::i18n::system_region();
                    // An English browser's paper and units are those of the account's English (card 630).
                    let spelling = starbase_design::settings_view::spell_text();
                    crate::account_region::set(&mut region, &starbase_design::settings_view::spell_parts(spelling.as_deref()).1);
                    // In host mode the parent sends the document to edit; no sample meanwhile.
                    let sample = app_bridge.is_none() && query().contains("sample");
                    let mut doc = if sample { wordcraft_engine::sample::sample_document() } else { wordcraft_engine::blank_document(&region) };
                    if !sample {
                        crate::shell::docs_defaults(&mut doc); // Roboto 12 pt
                    }
                    let mut session = Session::new(doc);
                    session.system_region = region;
                    let messages = Rc::new(RefCell::new(Vec::new()));
                    let link = crate::server::Link::detect(cc.egui_ctx.clone());
                    let pdf_wait = crate::pdf_wait::PdfWait::default();
                    let mut services = services(inbox.clone(), cc.egui_ctx.clone(), dirty, saves.clone(), messages.clone(), pdf_wait.clone());
                    if let Some(link) = &link {
                        link.connect(&mut services);
                    }
                    if let Some(bridge) = &app_bridge {
                        bridge.connect(&mut services, inbox.clone(), cc.egui_ctx.clone());
                    }
                    let control = crate::api::install(cc.egui_ctx.clone());
                    egui_extras::install_image_loaders(&cc.egui_ctx);
                    // Our own title row, menus and toolbar replace WordCraft's (shell.rs).
                    let mut app = WordApp::new(session, services).with_control(control).with_chrome(HostChrome {
                        title_bar: false,
                        ribbon: false,
                        status_bar: false,
                    });
                    // Pasted pictures wait apart from dropped files: the app inserts one only when the page is the edit target (#1349).
                    app.services.pasted = Some(pasted);
                    // Ctrl+V keeps the formatting of what other programs copied (card 366): the listener
                    // goes first, the prompt's own paste listener ends the event and would hide it.
                    starbase_clipboard::install_html_paste();
                    crate::pasting::wire(&mut app.services);
                    // The Paste standard: Docs' own copy is forgotten once the tab loses the focus.
                    starbase_clipboard::watch_focus();
                    {
                        let ctx = cc.egui_ctx.clone();
                        starbase_clipboard::install_prompt_paste(move || ctx.request_repaint());
                    }
                    // Copying works on plain http too (#20): Ctrl+C/X and menu Copy fill the
                    // clipboard through the shared bridge, with the formatting as HTML.
                    starbase_clipboard::install_copy_bridge();
                    crate::pasting::wire_copy(&mut app.services, cc.egui_ctx.clone(), starbase_clipboard::copy);
                    app.autosave = false;
                    // Preferences from an earlier visit (#2132), as the desktop app reads `ui.json`.
                    let stored = stored_prefs();
                    let moved = stored.as_deref().map(|s| crate::prefs::move_words(s, &starbase_spell::web::Browser));
                    let (rest, words_left) = moved.unzip();
                    crate::prefs::restore(&mut app, rest.as_deref());
                    let dark = watch_appearance(&cc.egui_ctx);
                    crate::theme::set_browser_dark(&mut app, dark.get());
                    // Google Docs' look for WordCraft's own dialogs and Comments pane.
                    crate::looks::apply(&mut app);
                    // A region chosen in File › Options replaces the browser's for the first blank
                    // document too (#838).
                    if !sample && app.session.prefs.region.is_some() {
                        let mut doc = app.session.blank_document();
                        crate::shell::docs_defaults(&mut doc);
                        app.session.set_document(doc);
                    }
                    let mut prefs = crate::prefs::PrefsSync::new(stored).without_words(words_left.unwrap_or_default());
                    // No document to show: start on File › Home, as the desktop app does (#766).
                    // StarDocs opens on a blank document, as Google Docs does (no File › Home page).
                    // The host's name for the user signs this visit's work, but isn't stored as the
                    // browser's own preference, which a visit outside the host would restore.
                    if app_bridge.is_some()
                        && let Some(author) = query_param("author")
                    {
                        let own = app.session.author.clone();
                        crate::host::Bridge::set_author(&mut app, &author);
                        prefs.keep_own_author(&app.session.author, &own);
                    }
                    if let Some(link) = &link {
                        link.owns(app.session.document_id());
                        link.open();
                    }
                    // `?test`: window.stardocs for agents and scripts (testhook.rs, TESTING.md).
                    let test = crate::testhook::TestHook::install(&cc.egui_ctx);
                    // Language rule (card #238): each document keeps its own spelling language (its tag wins).
                    // The Starbase-wide choice (the key Sheets' Spelling tab writes) is only the language
                    // for NEW documents: WordCraft reads `default_language` when it makes a blank document.
                    // Card 142 slice 6b: the choice follows the account; `logic` takes the account's
                    // once it answers (it is not read yet here).
                    let grammar = use_spell(&mut app, starbase_design::settings_view::spell_text().as_deref());
                    // English dictionaries are downloaded, not built in (dict.rs): nothing is marked
                    // until they arrive. Fetched when spelling is first on (sync_words).
                    crate::dict::start_loading();
                    // The account's own words, from the server (words.rs).
                    let words_inbox: WordsInbox = Rc::new(RefCell::new(None));
                    crate::words::ask_read();
                    Ok(Box::new(WebShell {
                        app,
                        inbox,
                        messages,
                        pdf_wait,
                        prefs,
                        shell: crate::shell::Shell::default(),
                        plain_who: (link.is_none() && app_bridge.is_none()).then(|| crate::server::Link::ask_who_plain(cc.egui_ctx.clone())),
                        link,
                        test,
                        dark,
                        words_inbox,
                        words_focused: true,
                        grammar,
                    }))
                }),
            )
            .await;
        if result.is_ok() {
            crash.started(|target, name, mut heard| runner.add_event_listener::<web_sys::Event>(target, name, move |_, _| heard()).is_ok());
        }
        // Ready only once the runner is up: starting can still fail after the app is made.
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
                Err(e) => el.set_inner_html(&format!("<p>Starbase Docs failed to start: {e:?}</p><p>It needs a browser with WebGPU or WebGL2.</p>")),
            }
        }
    });
}

fn query() -> String {
    web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default()
}

/// Wraps the app to read dropped files asynchronously (browsers can't read them synchronously)
/// and feed them through the inbox.
struct WebShell {
    app: WordApp,
    inbox: Inbox,
    messages: Rc<RefCell<Vec<String>>>,
    /// A PDF that waits for the colour emoji (card 625).
    pdf_wait: crate::pdf_wait::PdfWait,
    prefs: crate::prefs::PrefsSync,
    shell: crate::shell::Shell,
    /// The Starbase server keeping this document, when opened from the home screen.
    link: Option<crate::server::Link>,
    /// The plain app on a Starbase server: the signed-in account, once known, signs comments.
    plain_who: Option<Rc<RefCell<Option<String>>>>,
    /// `window.stardocs`, only when the URL has `test` (testhook.rs).
    test: Option<crate::testhook::TestHook>,
    dark: Rc<Cell<bool>>,
    /// The account's own spelling words (words.rs).
    words_inbox: WordsInbox,
    /// The page had the focus last frame (another tab may change the words meanwhile).
    words_focused: bool,
    /// Grammar checking in the background (grammar.rs).
    grammar: crate::grammar::Grammar,
}

/// The answer of the words request that is out.
type WordsInbox = Rc<RefCell<Option<starbase_spell::word_sync::Answer>>>;

thread_local! {
    /// The spelling choice in use on this page (on, language, grammar).
    static SPELL: RefCell<Option<(bool, String, bool)>> = const { RefCell::new(None) };
}

/// Starbase's one spelling choice (`{"on", "lang", "grammar"}`, written by Sheets' Spelling tab,
/// following the account since card 142 slice 6b; `text` = its stored words, `None` = the
/// default: on, British English, grammar on). Puts it in use and gives the grammar checker for it.
fn use_spell(app: &mut WordApp, text: Option<&str>) -> crate::grammar::Grammar {
    let (on, lang, grammar) = starbase_design::settings_view::spell_parts(text);
    SPELL.with(|s| *s.borrow_mut() = Some((on, lang.clone(), grammar)));
    // Grammar follows the same choice: on with spelling (unless switched off), same English.
    let g = crate::grammar::Grammar::new(on && grammar, &lang);
    app.session.prefs.default_language = Some(lang);
    // Either way: Off must not stay saved in Docs' own prefs once Sheets turns it back on.
    app.session.prefs.check_spelling = on;
    app.session.view.proofing = on;
    g
}

fn local_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// The same colour scheme choice as Drive (Match system, Light or Dark), kept current by the one
/// shared reader in the design crate.
fn watch_appearance(ctx: &egui::Context) -> Rc<Cell<bool>> {
    starbase_design::scheme::watch_dark(ctx)
}

/// The preferences stored on an earlier visit, if the browser allows storage.
fn stored_prefs() -> Option<String> {
    local_storage()?.get_item(crate::prefs::KEY).ok()?
}

/// Download the shared English dictionaries, once per page: the default language's first, then
/// the other (a document may hold text in both). The browser's cache keeps them for later visits.
fn fetch_dictionaries(ctx: &egui::Context, default_language: Option<&str>) {
    use starbase_spell::Language;
    thread_local! {
        static STARTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if STARTED.replace(true) {
        return;
    }
    let first = default_language.and_then(Language::from_code).unwrap_or(Language::EnGb);
    let second = if first == Language::EnGb { Language::EnUs } else { Language::EnGb };
    let ctx = ctx.clone();
    wasm_bindgen_futures::spawn_local(async move {
        for lang in [first, second] {
            match starbase_spell::web::fetch_dictionary(lang).await {
                Ok(speller) => crate::dict::install(speller),
                Err(e) => crate::dict::failed(lang, &e),
            }
            ctx.request_repaint();
        }
    });
}

/// Download the synonyms list (card 239) once per page, after the document has opened and drawn.
/// Its URL carries the build hash, so the browser keeps it for offline use; a failed fetch is
/// tried again on a later frame (no strip until it arrives).
fn fetch_thesaurus(ctx: &egui::Context) {
    thread_local! {
        static STARTED: std::cell::Cell<f64> = const { std::cell::Cell::new(f64::NEG_INFINITY) };
    }
    let now = ctx.input(|i| i.time);
    if starbase_spell::thesaurus::get().is_some() || now - STARTED.get() < 60.0 {
        return;
    }
    STARTED.set(now);
    wasm_bindgen_futures::spawn_local(async move {
        match starbase_spell::web::fetch_thesaurus().await {
            Ok(t) => starbase_spell::thesaurus::install(t),
            Err(e) => log::warn!("synonyms: {e}"),
        }
    });
}

impl WebShell {
    /// Own spelling words: one round of `words.rs` per frame (the answer that came, the next request).
    fn sync_words(&mut self, ctx: &egui::Context) {
        // The spelling panel checks also when nothing is marked while typing.
        if self.app.session.view.proofing || self.shell.spelling.is_open() {
            fetch_dictionaries(ctx, self.app.session.prefs.default_language.as_deref());
        }
        fetch_thesaurus(ctx);
        let focused = ctx.input(|i| i.focused);
        if focused && !self.words_focused {
            crate::words::ask_read();
        }
        self.words_focused = focused;
        let answer = self.words_inbox.borrow_mut().take();
        if let Some(who) = starbase_design::page_person::current() {
            crate::words::opened_by(&who, starbase_design::page_person::account().as_deref());
        }
        // What failed is tried again by itself, at once when the connection is back.
        let wake = ctx.clone();
        let back = starbase_spell::web::came_back(move || wake.request_repaint());
        if let Some(left) = crate::words::due(ctx.input(|i| i.time), back).filter(|left| *left > 0.0) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
        let doc = &self.app.session.doc;
        let op = crate::words::step(answer, || doc.plain_text(wordcraft_doc::StoryRef::Body));
        crate::words::tell(ctx);
        let Some(op) = op else { return };
        let (slot, ctx) = (self.words_inbox.clone(), ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let answer = starbase_spell::web::send(&op, starbase_design::page_person::other).await;
            if let Err(e) = &answer {
                log::warn!("spelling words: {e}");
            }
            *slot.borrow_mut() = Some(answer);
            ctx.request_repaint();
        });
    }
}

impl WebShell {
    /// The document of the address isn't open: a page in place of the paper (card 647). True when drawn.
    fn not_open(&mut self, ui: &mut egui::Ui) -> bool {
        use starbase_design::ui::not_open::{Act, NotOpen, Thing, not_open_page};
        let Some((link, (why, keeps_trying, kept))) = self.link.as_ref().and_then(|l| Some((l, l.stands_there()?))) else { return false };
        let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
        let (pressed, targets) = not_open_page(ui, look, &NotOpen { thing: Thing::Document, why: &why, keeps_trying, kept: &kept });
        for (name, rect) in targets {
            crate::shell::target(ui.ctx(), &name, rect);
        }
        use starbase_design::own_doc::Door;
        match pressed {
            Some(Act::Home) => self.shell.door(&mut self.app, ui.ctx(), self.link.as_ref(), Door::Open),
            Some(Act::New) => self.shell.door(&mut self.app, ui.ctx(), self.link.as_ref(), Door::New),
            Some(Act::Download(i)) => {
                if let Some((name, bytes)) = link.left_here(i)
                    && let Some(window) = web_sys::window()
                    && let Err(e) = trigger_anchor_download(&window, &name, &bytes)
                {
                    link.news(format!("Couldn't download it: {e}"));
                }
            }
            Some(Act::Again) => link.read_again(),
            None => {}
        }
        true
    }
}

impl eframe::App for WebShell {
    /// What shows wherever a frame draws nothing: the panel colour of the current look. eframe's
    /// default is a near-black grey, which flashed dark between the light loading screen and the
    /// page (card 256).
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    /// Runs one browser frame: forwards queued host messages to the status bar, advances the app,
    /// then writes changed preferences to browser storage immediately, because a reload or closed
    /// tab never runs the exit path.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        crate::bundled_fonts::fetch_emoji_if_met(ctx);
        // Settings that follow the account (card 142): send due saves, catch up on focus.
        starbase_design::settings_sync::tick("../", ctx.input(|i| i.focused));
        // Spelling follows the account once it answers (card 142 slice 6b): another computer's
        // choice, Reset or Undo takes effect in this open document.
        let picked = crate::settings_window::take_picked().map(Some);
        if let Some(account) = picked.or_else(starbase_design::settings_view::spell_read) {
            let p = starbase_design::settings_view::spell_parts(account.as_deref());
            if SPELL.with(|s| s.borrow().as_ref() != Some(&p)) {
                self.shell.region.want(&p.1);
                self.grammar = use_spell(&mut self.app, account.as_deref());
            }
        }
        // The colour scheme follows the account: a change refreshes the shared dark flag.
        // Not before the one-time question (asked in Drive) is settled (card 142 slice 4).
        if !starbase_design::settings_ask::hold() {
            let _ = starbase_design::scheme::follow_account();
        }
        let msgs = std::mem::take(&mut *self.messages.borrow_mut());
        for msg in msgs {
            self.app.status(msg);
        }
        crate::theme::set_browser_dark(&mut self.app, self.dark.get());
        self.sync_words(ctx);
        // Grammar is asked only for a document this person can change (signed in, not view-only).
        let editable = self.link.as_ref().is_some_and(|l| !l.view_only());
        let doc = &self.app.session.doc;
        self.grammar.tick(ctx, editable, &|| crate::grammar::texts(doc));
        self.shell.before_engine(&mut self.app, ctx, self.link.as_ref());
        self.shell.before_keys(&self.app, ctx);
        // Card 458: the keys by which the engine would put another document on the page do what our
        // own menu does.
        let mac = ctx.os().is_mac();
        if self.link.is_some()
            && let Some(door) = ctx.input_mut(|i| starbase_design::own_doc::take_doors(&mut i.events, mac))
        {
            self.shell.door(&mut self.app, ctx, self.link.as_ref(), door);
        }
        self.app.logic(ctx);
        if let Some(link) = &self.link {
            // Comments and tracked changes are signed with the server account's name; the name
            // chosen in File › Options stays stored for documents opened without the server.
            if let Some(author) = link.take_author() {
                let own = self.app.session.author.clone();
                crate::host::Bridge::set_author(&mut self.app, &author);
                self.prefs.keep_own_author(&self.app.session.author, &own);
            }
            link.tick(&mut self.app, ctx);
            if let Some(before) = link.take_came() {
                self.shell.comments_came(&self.app, &before);
            }
            crate::shell::save_bars(ctx, link, self.app.session.dirty);
        }
        // After the link has put the file's own document back on the page.
        self.pdf_wait.tick(&mut self.app, ctx, crate::bundled_fonts::emoji_font());
        if let Some(author) = self.plain_who.as_ref().and_then(|w| w.borrow_mut().take()) {
            let own = self.app.session.author.clone();
            crate::host::Bridge::set_author(&mut self.app, &author);
            self.prefs.keep_own_author(&self.app.session.author, &own);
        }
        // Store changed preferences straight away: a reload or closed tab runs no exit code (#2132).
        if let Some(json) = self.prefs.changed(&self.app) {
            match local_storage() {
                Some(store) => {
                    if let Err(e) = store.set_item(crate::prefs::KEY, &json) {
                        log::warn!("preferences: cannot save: {e:?}");
                    }
                }
                None => log::warn!("preferences: browser storage is unavailable"),
            }
        }
    }

    /// Forwards this frame's raw browser input to the app before widgets run.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        crate::emacs_keys::strip(ctx, raw);
        starbase_design::copy_out::begin(ctx, &mut raw.events);
        self.app.raw_input_hook(ctx, raw);
    }

    /// Draws the app. On the first pass of a visible frame it takes the browser's dropped files and
    /// spawns asynchronous byte reads into the inbox; later passes only draw.
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Test hook requests from the page run before anything draws, so a snapshot shows this frame.
        if let Some(test) = &self.test {
            test.process(&mut self.app, &mut self.shell, self.link.as_ref());
        }
        // Browser drops are input: take them only in the first real UI pass, never in a hidden
        // `run_logic` tick that still sees the previous shown frame's RawInput.
        if ui.ctx().current_pass_index() == 0 {
            let ctx = ui.ctx().clone();
            for f in crate::shell::take_drops(&self.app, &ctx) {
                let name = f.path().file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                if let Some(link) = &self.link
                    && !crate::opening::drop_belongs(&name)
                {
                    link.news(crate::opening::turned_away(&name).into());
                    ctx.request_repaint();
                    continue;
                }
                let inbox = self.inbox.clone();
                let ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let name = f.path().file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "dropped".into());
                    match f.bytes_async().await {
                        Ok(bytes) => {
                            inbox.lock().unwrap_or_else(|e| e.into_inner()).push((name, bytes));
                            ctx.request_repaint();
                        }
                        Err(e) => log::error!("couldn't read dropped file {name}: {e}"),
                    }
                });
            }
        }
        self.shell.ui(&mut self.app, ui, self.link.as_ref());
        if !self.not_open(ui) {
            self.app.ui(ui);
        }
        crate::shell::own_about(&mut self.app, ui.ctx());
        if let Some(link) = &self.link {
            link.keep_own(&mut self.app);
        }
        crate::pasting::end_frame();
        // The page's right-click menu entries as test targets ("context: Copy", …).
        let items = ui.ctx().data_mut(|d| d.remove_temp::<Vec<(String, egui::Rect)>>(egui::Id::unique(wordcraft_ui_egui::CONTEXT_MENU_ITEMS)));
        for (label, rect) in items.unwrap_or_default() {
            crate::shell::target(ui.ctx(), &format!("context: {label}"), rect);
        }
        let taken = starbase_design::copy_out::taken(ui.ctx(), self.app.session.undo_mark());
        starbase_design::copy_out::end_frame(ui.ctx(), None, taken);
    }
}

/// Largest picture pasted from the browser's clipboard (as `insert.picture` allows).
const MAX_PASTED_BYTES: f64 = (200u32 << 20) as f64;
/// Most pictures one paste inserts.
const MAX_PASTED_PICTURES: u32 = 20;

/// Pasting a picture (#45): eframe's paste handler only reads text, so a clipboard holding just
/// pictures (a screenshot, a browser's Copy Image) is read here and the pictures arrive through
/// the app's `pasted` queue, which inserts them only when the page is the edit target (#1349). A clipboard with text is left to eframe.
fn listen_for_pasted_pictures(inbox: Inbox, ctx: egui::Context) -> Result<(), String> {
    let document = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
    let on_paste = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::ClipboardEvent)>::new(move |e: web_sys::ClipboardEvent| {
        // The target is always eframe's hidden text input while the page has focus; the app decides (#1349).
        let Some(data) = e.clipboard_data() else { return };
        if !data.get_data("text").unwrap_or_default().is_empty() {
            return;
        }
        let Some(files) = data.files() else { return };
        for i in 0..files.length().min(MAX_PASTED_PICTURES) {
            let Some(file) = files.get(i) else { continue };
            if !file.type_().starts_with("image/") {
                continue;
            }
            if file.size() > MAX_PASTED_BYTES {
                log::warn!("pasted picture is larger than 200 MB; not inserted");
                continue;
            }
            let inbox = inbox.clone();
            let ctx = ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                match wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await {
                    Ok(buf) => {
                        let bytes = js_sys::Uint8Array::new(&buf).to_vec();
                        // The engine reads the format from the bytes; the name is ignored.
                        inbox.lock().unwrap_or_else(|e| e.into_inner()).push(("pasted.png".into(), bytes));
                        ctx.request_repaint();
                    }
                    Err(e) => log::error!("couldn't read the pasted picture: {e:?}"),
                }
            });
        }
    });
    document.add_event_listener_with_callback("paste", on_paste.as_ref().unchecked_ref()).map_err(|e| format!("{e:?}"))?;
    // The listener lives as long as the page.
    on_paste.forget();
    Ok(())
}

/// `dirty` is the flag the `beforeunload` guard reads ([`guard_unload`]).
fn services(
    inbox: Inbox,
    ctx: egui::Context,
    dirty: Rc<Cell<bool>>,
    saves: AsyncSaves,
    messages: Rc<RefCell<Vec<String>>>,
    pdf_wait: crate::pdf_wait::PdfWait,
) -> Services {
    let open_inbox = inbox.clone();
    let save_ctx = ctx.clone();
    let font_ctx = ctx.clone();
    let font_messages = messages.clone();
    Services {
        open_async: Some(Box::new(move |purpose: &str| {
            let inbox = open_inbox.clone();
            let ctx = ctx.clone();
            let dialog = if purpose == "picture" {
                rfd::AsyncFileDialog::new().add_filter("Pictures", IMAGE_EXTS)
            } else if purpose == "font" {
                rfd::AsyncFileDialog::new().add_filter("Fonts", wordcraft_fonts::FONT_FILE_EXTS)
            } else if purpose == "recipients" {
                rfd::AsyncFileDialog::new().add_filter("Recipient lists", RECIPIENT_EXTS)
            } else {
                rfd::AsyncFileDialog::new().add_filter("Documents", DOC_EXTS)
            };
            let many = purpose == "font";
            wasm_bindgen_futures::spawn_local(async move {
                // Add Font takes every selected file (#1789); the others one.
                let files = if many { dialog.pick_files().await.unwrap_or_default() } else { dialog.pick_file().await.into_iter().collect() };
                for file in files.into_iter().take(MAX_PICKED_FILES) {
                    let mut bytes = file.read().await;
                    let mut pending = inbox.lock().unwrap_or_else(|e| e.into_inner());
                    // Fonts waiting for the app to drain them stay under a byte cap. A file
                    // over it is queued empty, so Add Font reports that file on its own.
                    let held: usize = pending.iter().map(|(_, b)| b.len()).fold(0, usize::saturating_add);
                    if many && held.saturating_add(bytes.len()) > MAX_PENDING_PICKED_BYTES {
                        bytes = Vec::new();
                    }
                    pending.push((file.file_name(), bytes));
                    drop(pending);
                    ctx.request_repaint();
                }
            });
        })),
        // Exports ask for a name; the browser decides where the download goes.
        pick_save: Some(Box::new(|name: &str| Some(name.to_string()))),
        async_saves: Some(saves.clone()),
        download: Some(Box::new(move |path: &str, bytes: &[u8]| download(&saves, &save_ctx, path, bytes))),
        print: Some(Box::new(print_pdf)),
        hold_pdf: Some(Box::new(move |ask| {
            if ask.emoji {
                crate::bundled_fonts::want_emoji_now();
            }
            pdf_wait.hold(ask, crate::bundled_fonts::emoji_font())
        })),
        inbox: Some(inbox),
        on_dirty: Some(Box::new(move |d| dirty.set(d))),
        animations_enabled: Some(animations_enabled()),
        store_font: Some(Box::new(font_store::store)),
        forget_font: Some(Box::new(font_store::forget)),
        load_system_fonts: Some(Box::new(move || {
            load_system_fonts(font_ctx.clone(), font_messages.clone());
        })),
        ..Default::default()
    }
}

/// Most files one multi-select pick (Add Font) reads.
const MAX_PICKED_FILES: usize = 2000;
/// Most bytes of picked fonts held in the inbox before the app drains them.
const MAX_PENDING_PICKED_BYTES: usize = 256 << 20;
/// Most local fonts one Load System Installed Fonts installs (a designer's machine has thousands).
const MAX_SYSTEM_FONTS: usize = 500;
/// Most font bytes one Load System Installed Fonts reads into memory (wasm memory is small).
const MAX_SYSTEM_FONT_BYTES: usize = 256 << 20;
/// Most local fonts looked at, installed or not (already available, unreadable, too big).
const MAX_SYSTEM_FONTS_TRIED: u32 = 4000;

/// Query the browser's Local Font Access API (`window.queryLocalFonts()`) and install the faces
/// into the global font database, up to [`MAX_SYSTEM_FONTS`] faces and [`MAX_SYSTEM_FONT_BYTES`].
fn load_system_fonts(ctx: egui::Context, messages: Rc<RefCell<Vec<String>>>) {
    wasm_bindgen_futures::spawn_local(async move {
        let Some(window) = web_sys::window() else {
            return;
        };
        let query_fn = match js_sys::Reflect::get(&window, &wasm_bindgen::JsValue::from_str("queryLocalFonts")) {
            Ok(val) if val.is_function() => js_sys::Function::from(val),
            _ => {
                messages.borrow_mut().push(wordcraft_ui_egui::i18n::t("Local font access is not supported by your browser.").to_string());
                ctx.request_repaint();
                return;
            }
        };
        let fonts_promise = match query_fn.call0(&window) {
            Ok(p) => js_sys::Promise::from(p),
            Err(e) => {
                log::warn!("queryLocalFonts call failed: {e:?}");
                messages.borrow_mut().push(wordcraft_ui_egui::i18n::t("Local font access was denied.").to_string());
                ctx.request_repaint();
                return;
            }
        };
        let fonts_val = match wasm_bindgen_futures::JsFuture::from(fonts_promise).await {
            Ok(val) => val,
            Err(e) => {
                log::warn!("queryLocalFonts promise rejected: {e:?}");
                messages.borrow_mut().push(wordcraft_ui_egui::i18n::t("Local font access was denied.").to_string());
                ctx.request_repaint();
                return;
            }
        };
        let font_list = js_sys::Array::from(&fonts_val);
        let len = font_list.length();
        let mut loaded = 0usize;
        let mut total_bytes = 0usize;
        for i in 0..len.min(MAX_SYSTEM_FONTS_TRIED) {
            if loaded >= MAX_SYSTEM_FONTS || total_bytes >= MAX_SYSTEM_FONT_BYTES {
                log::warn!("local fonts: stopped after {loaded} fonts ({total_bytes} bytes)");
                break;
            }
            let font_data = font_list.get(i);
            let Ok(blob_fn) = js_sys::Reflect::get(&font_data, &wasm_bindgen::JsValue::from_str("blob")) else {
                continue;
            };
            if !blob_fn.is_function() {
                continue;
            }
            let Ok(blob_val) = js_sys::Function::from(blob_fn).call0(&font_data) else {
                continue;
            };
            let Ok(blob_js) = wasm_bindgen_futures::JsFuture::from(js_sys::Promise::from(blob_val)).await else {
                continue;
            };
            let Ok(blob) = blob_js.dyn_into::<web_sys::Blob>() else {
                continue;
            };
            // Skip a face too big on its own or for what is left of the budget, before reading it.
            let size = blob.size().clamp(0.0, usize::MAX as f64) as usize;
            if size > wordcraft_fonts::MAX_FONT_FILE_BYTES || total_bytes.saturating_add(size) > MAX_SYSTEM_FONT_BYTES {
                continue;
            }
            let Ok(array_buffer) = wasm_bindgen_futures::JsFuture::from(blob.array_buffer()).await else {
                continue;
            };
            let bytes = js_sys::Uint8Array::new(&array_buffer).to_vec();
            if bytes.len() > wordcraft_fonts::MAX_FONT_FILE_BYTES {
                continue;
            }
            total_bytes = total_bytes.saturating_add(bytes.len());
            let ps_name = js_sys::Reflect::get(&font_data, &wasm_bindgen::JsValue::from_str("postscriptName"))
                .ok()
                .and_then(|v| v.as_string())
                .unwrap_or_else(|| format!("local-font-{i}"));
            let name = format!("{ps_name}.ttf");
            match wordcraft_fonts::FontDb::global().install_font(&name, &bytes) {
                Ok(_) => loaded += 1,
                Err(wordcraft_fonts::UserFontError::AlreadyAvailable(_)) => {}
                Err(e) => log::warn!("local font {name} skipped: {e}"),
            }
        }
        if loaded > 0 {
            let msg = wordcraft_ui_egui::i18n::fmt(wordcraft_ui_egui::i18n::t("Loaded {count} system fonts."), &[("count", &loaded.to_string())]);
            messages.borrow_mut().push(msg);
        } else {
            messages.borrow_mut().push(wordcraft_ui_egui::i18n::t("All system fonts are already available.").to_string());
        }
        ctx.request_repaint();
    });
}

/// Whether the system has animation effects on, as the browser passes it on: off while the
/// `prefers-reduced-motion: reduce` media query matches. `None` when the browser can't say. The
/// query is made once and asked every frame; it follows the system's setting by itself.
fn animations_enabled() -> Box<dyn Fn() -> Option<bool>> {
    let reduce = web_sys::window().and_then(|w| w.match_media("(prefers-reduced-motion: reduce)").ok().flatten());
    Box::new(move || reduce.as_ref().map(|query| !query.matches()))
}

/// Closing, reloading or leaving the tab with unsaved changes asks first. Browsers show their own
/// confirmation (a page can only ask for it), so there is no Save button: Cancel, then File › Save.
fn guard_unload(dirty: Rc<Cell<bool>>, saves: AsyncSaves) -> Result<(), String> {
    let window = web_sys::window().ok_or("no window")?;
    let on_unload = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::BeforeUnloadEvent)>::new(move |e: web_sys::BeforeUnloadEvent| {
        // A save still in the browser's picker hasn't written anything yet, nor has one still on
        // its way to the Starbase server (or one that failed there).
        if !starbase_design::crash::reloading()
            && crate::shell::should_guard_unload(dirty.get() || crate::words::unsent(), saves.pending() > 0, crate::server::unsaved())
        {
            e.prevent_default();
            // Older browsers ask only when `returnValue` is set.
            e.set_return_value("unsaved changes");
        }
    });
    window.add_event_listener_with_callback("beforeunload", on_unload.as_ref().unchecked_ref()).map_err(|e| format!("{e:?}"))?;
    // The listener lives as long as the page.
    on_unload.forget();
    Ok(())
}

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

/// The browser's own Ctrl/Cmd+letter shortcuts that are also WordCraft's (Word's): Ctrl+K
/// (Insert Link) went to Chromium's search box and took the keyboard away from the page. The
/// listener only stops the browser's action; eframe still receives the key.
fn keep_app_shortcuts() -> Result<(), String> {
    let window = web_sys::window().ok_or("no window")?;
    let on_key = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |e: web_sys::KeyboardEvent| {
        if is_app_shortcut(&e.key(), &e.code(), e.ctrl_key() || e.meta_key(), e.alt_key(), e.shift_key()) {
            e.prevent_default();
        }
    });
    // Capture phase on `window`: eframe stops the keydown from bubbling past its text input, so a
    // `document` bubble listener never ran (measured in Firefox: Ctrl+B opened the bookmarks
    // sidebar, which took the keyboard, and Ctrl+I/U then never reached the page).
    window.add_event_listener_with_callback_and_bool("keydown", on_key.as_ref().unchecked_ref(), true).map_err(|e| format!("{e:?}"))?;
    // The listener lives as long as the page.
    on_key.forget();
    Ok(())
}

/// Whether a key with these modifiers is one of the editor's shortcuts the browser would take
/// (Ctrl+B bookmarks, Ctrl+I page info, Ctrl+U page source, Ctrl+L address bar, Ctrl+R reload,
/// Ctrl+K search box, …). Ctrl+C/V/X stay the browser's: the clipboard events need them, and
/// Ctrl+Shift+J (browser tools) and Ctrl+N/T/W (which a page can't keep) aren't listed. Letters
/// are matched by the character typed, digits and brackets by the key's place (`code`), since
/// Shift changes the character (Ctrl+Shift+7 types "&" on a US keyboard). Plain F7 (Spelling and
/// grammar) is the browsers' caret browsing: its question box took the next key or click.
fn is_app_shortcut(key: &str, code: &str, command: bool, alt: bool, shift: bool) -> bool {
    if !command {
        return key == "F7" && !alt && !shift;
    }
    let key = key.to_ascii_lowercase();
    match (alt, shift) {
        (false, false) => {
            matches!(key.as_str(), "b" | "i" | "u" | "k" | "h" | "d" | "e" | "l" | "r" | "j" | "g" | "f" | "y" | "m" | "s" | "p" | "o")
                || matches!(code, "Backslash" | "BracketLeft" | "BracketRight" | "Period" | "Comma")
        }
        (false, true) => matches!(key.as_str(), "x" | "z") || matches!(code, "Digit7" | "Digit8" | "Digit9" | "Period" | "Comma"),
        (true, false) => matches!(code, "Digit0" | "Digit1" | "Digit2" | "Digit3" | "Digit4" | "Digit5" | "Digit6"),
        (true, true) => false,
    }
}

/// Trigger a browser save dialog or download of `bytes` named after the last component of `path`.
fn download(saves: &AsyncSaves, ctx: &egui::Context, path: &str, bytes: &[u8]) -> Result<(), String> {
    let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "document".into());
    let window = web_sys::window().ok_or("no window")?;

    // The save picker opens only just after a click. A PDF that waited for a font (card 625) is past
    // that, and goes to the downloads.
    let get = |o: &wasm_bindgen::JsValue, k: &str| js_sys::Reflect::get(o, &wasm_bindgen::JsValue::from_str(k)).unwrap_or_default();
    if get(&get(&window.navigator(), "userActivation"), "isActive").as_bool() == Some(false) {
        return trigger_anchor_download(&window, &name, bytes);
    }

    // On browsers supporting the File System Access API (Chromium: Chrome, Edge, etc.),
    // `showSaveFilePicker` lets the user choose the save location and filename natively.
    if let Ok(picker_val) = js_sys::Reflect::get(&window, &wasm_bindgen::JsValue::from_str("showSaveFilePicker"))
        && let Ok(picker_fn) = picker_val.dyn_into::<js_sys::Function>()
    {
        match trigger_save_file_picker(saves, ctx, &window, &picker_fn, &name, bytes) {
            Ok(()) => return Ok(()),
            Err(e) => {
                log::warn!("showSaveFilePicker failed: {e}; falling back to anchor download");
            }
        }
    }

    // Fallback for browsers without showSaveFilePicker (e.g. Firefox, Safari):
    trigger_anchor_download(&window, &name, bytes)
}

fn trigger_save_file_picker(
    saves: &AsyncSaves,
    ctx: &egui::Context,
    window: &web_sys::Window,
    picker_fn: &js_sys::Function,
    name: &str,
    bytes: &[u8],
) -> Result<(), String> {
    let js = |e: wasm_bindgen::JsValue| format!("{e:?}");
    let ext = std::path::Path::new(name).extension().and_then(std::ffi::OsStr::to_str).unwrap_or("docx").to_ascii_lowercase();
    let dot_ext = format!(".{ext}");
    let mime = mime_for(name);

    let accept_obj = js_sys::Object::new();
    let exts_arr = js_sys::Array::new();
    exts_arr.push(&wasm_bindgen::JsValue::from_str(&dot_ext));
    let _ = js_sys::Reflect::set(&accept_obj, &wasm_bindgen::JsValue::from_str(mime), &exts_arr);

    // Our own neutral description: the format's name, as its extension says it.
    let type_desc = match ext.as_str() {
        "htm" => "HTML".to_string(),
        "txt" => "Text".to_string(),
        e if !e.is_empty() && e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric()) => e.to_ascii_uppercase(),
        _ => "Document".to_string(),
    };

    let type_obj = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&type_obj, &wasm_bindgen::JsValue::from_str("description"), &wasm_bindgen::JsValue::from_str(&type_desc));
    let _ = js_sys::Reflect::set(&type_obj, &wasm_bindgen::JsValue::from_str("accept"), &accept_obj);

    let types_arr = js_sys::Array::new();
    types_arr.push(&type_obj);

    let picker_opts = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&picker_opts, &wasm_bindgen::JsValue::from_str("suggestedName"), &wasm_bindgen::JsValue::from_str(name));
    let _ = js_sys::Reflect::set(&picker_opts, &wasm_bindgen::JsValue::from_str("types"), &types_arr);

    // Call showSaveFilePicker synchronously while transient user activation is active:
    let prom_val = picker_fn.call1(window, &picker_opts).map_err(js)?;
    let prom: js_sys::Promise = prom_val.dyn_into().map_err(|_| "not a promise".to_string())?;

    let bytes_vec = bytes.to_vec();
    let window = window.clone();
    let saves = saves.clone();
    let ctx = ctx.clone();
    let name = name.to_string();
    // The app holds back a Save Changes prompt's New/Open until this ticket ends (#1315).
    let ticket = saves.start();
    wasm_bindgen_futures::spawn_local(async move {
        // The document counts as saved only once the file is written and closed.
        let outcome = match wasm_bindgen_futures::JsFuture::from(prom).await {
            Ok(handle_val) => match write_file_handle(&handle_val, &bytes_vec).await {
                Ok(()) => {
                    log::info!("saved {name} through the save picker");
                    SaveOutcome::Saved
                }
                Err(e) => {
                    log::error!("couldn't write {name}: {e}");
                    crate::shell::say_copy_failed(&ctx, &format!("Couldn't save {name}: {e}"));
                    SaveOutcome::Failed(e)
                }
            },
            Err(e) => {
                let err_name =
                    js_sys::Reflect::get(&e, &wasm_bindgen::JsValue::from_str("name")).ok().and_then(|v| v.as_string()).unwrap_or_default();
                // A browser can expose the picker but reject its promise (for example in
                // a cross-origin iframe). Use the same download path as an absent API;
                // cancelling a picker must never start an unwanted download (#1246).
                crate::save_fallback::picker_rejected(&err_name, || trigger_anchor_download(&window, &name, &bytes_vec))
            }
        };
        saves.finish(ticket, outcome);
        ctx.request_repaint();
    });
    Ok(())
}

async fn write_file_handle(handle: &wasm_bindgen::JsValue, bytes: &[u8]) -> Result<(), String> {
    let js = |e: wasm_bindgen::JsValue| format!("{e:?}");
    let create_fn: js_sys::Function = js_sys::Reflect::get(handle, &wasm_bindgen::JsValue::from_str("createWritable"))
        .map_err(js)?
        .dyn_into()
        .map_err(|_| "createWritable is not a function".to_string())?;
    let stream_prom: js_sys::Promise = create_fn.call0(handle).map_err(js)?.dyn_into().map_err(|_| "not a promise".to_string())?;
    let stream = wasm_bindgen_futures::JsFuture::from(stream_prom).await.map_err(js)?;

    let write_fn: js_sys::Function = js_sys::Reflect::get(&stream, &wasm_bindgen::JsValue::from_str("write"))
        .map_err(js)?
        .dyn_into()
        .map_err(|_| "write is not a function".to_string())?;
    let uint8 = js_sys::Uint8Array::from(bytes);
    let write_prom: js_sys::Promise = write_fn.call1(&stream, &uint8).map_err(js)?.dyn_into().map_err(|_| "not a promise".to_string())?;
    wasm_bindgen_futures::JsFuture::from(write_prom).await.map_err(js)?;

    let close_fn: js_sys::Function = js_sys::Reflect::get(&stream, &wasm_bindgen::JsValue::from_str("close"))
        .map_err(js)?
        .dyn_into()
        .map_err(|_| "close is not a function".to_string())?;
    let close_prom: js_sys::Promise = close_fn.call0(&stream).map_err(js)?.dyn_into().map_err(|_| "not a promise".to_string())?;
    wasm_bindgen_futures::JsFuture::from(close_prom).await.map_err(js)?;
    Ok(())
}

fn trigger_anchor_download(window: &web_sys::Window, name: &str, bytes: &[u8]) -> Result<(), String> {
    let js = |e: wasm_bindgen::JsValue| format!("{e:?}");
    let document = window.document().ok_or("no document")?;
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type(mime_for(name));
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts).map_err(js)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(js)?;
    let a: web_sys::HtmlAnchorElement = document.create_element("a").map_err(js)?.dyn_into().map_err(|_| "not an anchor".to_string())?;
    a.set_href(&url);
    a.set_download(name);
    a.style().set_property("display", "none").map_err(js)?;
    let body = document.body().ok_or("no body")?;
    body.append_child(&a).map_err(js)?;
    a.click();
    a.remove();
    // Revoke after the click has been dispatched; the download keeps its own reference.
    let revoke = wasm_bindgen::closure::Closure::once_into_js(move || {
        web_sys::Url::revoke_object_url(&url).ok();
    });
    window.set_timeout_with_callback_and_timeout_and_arguments_0(revoke.unchecked_ref(), 10_000).map_err(js)?;
    Ok(())
}

/// The hidden iframe the last print loaded its PDF into.
const PRINT_FRAME_ID: &str = "wordcraft-print-frame";

/// Opens `bytes` (a PDF) as an object URL in a hidden iframe and calls the
/// iframe's own `print()` once it has finished loading — this is the
/// standard way to drive the browser's native print dialog on a PDF without
/// a download or a popup window the browser might block. The previous
/// print's iframe and object URL are removed first, so only one copy of the
/// document's PDF stays in the page (the last one may still be printing).
fn print_pdf(bytes: &[u8]) -> Result<(), String> {
    let js = |e: wasm_bindgen::JsValue| format!("{e:?}");
    let window = web_sys::window().ok_or("no window")?;
    let document = window.document().ok_or("no document")?;

    if let Some(old) = document.get_element_by_id(PRINT_FRAME_ID) {
        if let Ok(frame) = old.clone().dyn_into::<web_sys::HtmlIFrameElement>() {
            let src = frame.src();
            if src.starts_with("blob:") {
                web_sys::Url::revoke_object_url(&src).ok();
            }
        }
        old.remove();
    }

    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type("application/pdf");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts).map_err(js)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(js)?;

    let iframe: web_sys::HtmlIFrameElement =
        match document.create_element("iframe").map_err(js).and_then(|e| e.dyn_into().map_err(|_| "not an iframe".to_string())) {
            Ok(f) => f,
            Err(e) => {
                web_sys::Url::revoke_object_url(&url).ok();
                return Err(e);
            }
        };
    iframe.set_id(PRINT_FRAME_ID);
    let attached = iframe
        .style()
        .set_property("display", "none")
        .map_err(js)
        .and_then(|()| document.body().ok_or_else(|| "no body".to_string()))
        .and_then(|body| body.append_child(&iframe).map_err(js));
    if let Err(e) = attached {
        iframe.remove();
        web_sys::Url::revoke_object_url(&url).ok();
        return Err(e);
    }

    // `onload` fires once the PDF has actually rendered inside the iframe;
    // printing before that would show a blank page. Set the handler BEFORE
    // `src` so a fast/cached load can't fire before we're listening.
    let iframe_for_load = iframe.clone();
    let on_load = wasm_bindgen::closure::Closure::once_into_js(move || {
        if let Some(w) = iframe_for_load.content_window() {
            // Ignore errors: some browsers (notably Firefox with a built-in
            // PDF viewer) print fine but report a benign cross-origin-style
            // error back on this call.
            let _ = w.print();
        }
    });
    iframe.set_onload(Some(on_load.unchecked_ref()));
    iframe.set_src(&url);
    Ok(())
}

fn mime_for(name: &str) -> &'static str {
    match name.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("pdf") => "application/pdf",
        Some("docx") => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        Some("odt") => "application/vnd.oasis.opendocument.text",
        Some("ott") => "application/vnd.oasis.opendocument.text-template",
        Some("fodt") => "application/vnd.oasis.opendocument.text-flat-xml",
        Some("rtf") => "application/rtf",
        Some("html") => "text/html",
        Some("md" | "txt") => "text/plain",
        Some("tex") => "application/x-tex",
        Some("json") => "application/json",
        Some("xml") => "application/xml",
        _ => "application/octet-stream",
    }
}
