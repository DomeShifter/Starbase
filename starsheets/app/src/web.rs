//! StarSheets browser shell. Adapted from GridCraft's `apps/gridcraft-web/src/web.rs` (v0.19.1,
//! MIT OR Apache-2.0, (c) ArtCraft Team and the GridCraft contributors): host bridge and page API
//! removed, StarSheets' own menus, toolbar and theme added around the shared `SheetApp`.
//! The browser shell: web `Services`, drag-and-drop, and the eframe web runner.

use gridcraft_engine::Session;
use gridcraft_ui_egui::{Inbox, Services, SheetApp};
use wasm_bindgen::JsCast as _;
use wasm_bindgen::JsValue;

pub(crate) const CANVAS_ID: &str = "starsheets_canvas";
const LOADING_ID: &str = "starsheets_loading";

/// Starts the eframe web runner. A public link (`?view=public#pl=…`) starts the read-only viewer instead (public.rs).
pub fn start() {
    // Before eframe listens: it must hear a press sent again, not the first one.
    starbase_design::browser::install_shortcuts(Some(crate::kept_keys::on_digit), crate::kept_keys::ours);
    // Card 355 S3f: a public link is decided before anything else starts, so none of the editor's
    // start-up (host bridge, preferences, sign-in) can run in it.
    if let Some(token) = public_token() {
        crate::public::start(token);
        return;
    }
    starbase_design::page_person::install();
    crate::fonts::install();
    eframe::WebLogger::init(log::LevelFilter::Info).ok();
    launch(Box::new(move |cc| {
        let inbox: Inbox = Inbox::default();
        let mut session = Session::new();
        // In host mode the host sends the workbook to edit; no sample meanwhile.
        let q = query();
        if let Some(name) = q.split(['?', '&']).find_map(|kv| kv.strip_prefix("sample=")) {
            let _ = session.execute("file.new", serde_json::json!({"sample": name}));
        } else if q.contains("sample") {
            let _ = session.execute("file.new", serde_json::json!({"sample": "sales"}));
        }
        let services = services(inbox.clone(), cc.egui_ctx.clone());
        let mut app = SheetApp::new(session, services);
        // Every path that removes a comment thread asks the thread card's own Delete rule (card 400).
        app.session.thread_rule = Some(crate::notes::thread_rule());
        // Light theme only for now: the Sheets palette is light (dark mode comes later).
        app.ui.system_theme = false;
        // StarSheets draws its own title row, menus and toolbar (crate::shell).
        // Its alerts and questions too (crate::messages, as house dialogs).
        app.chrome = gridcraft_ui_egui::Chrome { title_bar: false, file_tab: false, ribbon: false, sheet_tabs: false, questions: false };
        // Follow the browser's language, except a CJK one. CJK coverage comes from
        // optional craft-fonts input, not a guaranteed web font set, so a CJK browser
        // cannot be assumed to render localized labels without tofu. Users can still
        // choose a language explicitly.
        let browser = gridcraft_ui_egui::i18n::Language::system();
        if !matches!(browser, gridcraft_ui_egui::i18n::Language::Zh | gridcraft_ui_egui::i18n::Language::Ja | gridcraft_ui_egui::i18n::Language::Ko) {
            app.ui.language = browser;
        }
        // Preferences from an earlier visit (#1562), as the desktop app reads `ui.json`
        // and `prefs.json`; a saved language replaces the browser's.
        let (stored_ui, stored_prefs) = (stored(crate::prefs::UI_KEY), stored(crate::prefs::PREFS_KEY));
        crate::prefs::restore(&mut app, stored_ui.as_deref(), stored_prefs.as_deref());
        // Sheets behaviour, applied after stored preferences so they can't turn it back:
        // no gliding selection outline, Google's cell keys (Enter edits, Backspace only clears).
        app.ui.animations = false;
        app.ui.sheets_keys = true;
        // Not on a phone or tablet: there the keyboard would cover the sheet at every tap (card 710).
        app.ui.cells_take_text = !touch_only();
        app.ui.paste_pictures_in_cell = true;
        app.ui.menu_look = Some(crate::shell::MENU_LOOK);
        crate::settings::Prefs::load().apply(&mut app);
        gridcraft_ui_egui::spelling::set(crate::spelling::known);
        let prefs = crate::prefs::PrefsSync::new(stored_ui, stored_prefs);
        SheetApp::setup_context_for_language(&cc.egui_ctx, false, app.ui.language);
        crate::theme::install(&cc.egui_ctx);
        // Start in the loading screen's look (dark when it was dark), so the first frame does not
        // flash light before the Drive or Photos decides (card 256).
        if starbase_design::scheme::page_starts_dark() {
            crate::theme::sync_dark(&cc.egui_ctx, true);
        }
        egui_extras::install_image_loaders(&cc.egui_ctx);
        install_wake(&cc.egui_ctx);
        starbase_clipboard::watch_focus();
        starbase_clipboard::install_copy_bridge();
        starbase_clipboard::install_html_paste();
        // `?test`: window.starsheets for agents and scripts (testhook.rs, TESTING.md).
        let test = crate::testhook::TestHook::install(&cc.egui_ctx);
        let mut shell = WebShell { test, ..WebShell::new(app, inbox, prefs) };
        let (wait, fonts, ctx) = (shell.pdf_wait.clone(), shell.webfonts.asked.clone(), cc.egui_ctx.clone());
        shell.app.services.hold_pdf = Some(Box::new(move |app, id, params| wait.hold(app, id, params, &fonts, &ctx)));
        Ok(Box::new(shell))
    }));
}

/// The public link this page was opened with, if any.
fn public_token() -> Option<String> {
    let location = web_sys::window()?.location();
    crate::public::token(&location.search().unwrap_or_default(), &location.hash().unwrap_or_default())
}

/// Runs one app in the page's canvas (the editor, or the public viewer): the WebGPU limits, the loading screen.
pub(crate) fn launch(make: eframe::AppCreator<'static>) {
    wasm_bindgen_futures::spawn_local(async {
        let Some(document) = web_sys::window().and_then(|w| w.document()) else {
            log::error!("no document");
            return;
        };
        let Some(canvas) = document.get_element_by_id(CANVAS_ID).and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok()) else {
            log::error!("missing <canvas id=\"{CANVAS_ID}\">");
            return;
        };
        let mut options = eframe::WebOptions::default();
        if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
            let default_descriptor = std::sync::Arc::clone(&setup.device_descriptor);

            setup.device_descriptor = std::sync::Arc::new(move |adapter| {
                let mut descriptor = default_descriptor(adapter);

                descriptor.required_limits = descriptor.required_limits.or_worse_values_from(&adapter.limits());

                descriptor
            });
        }
        if query().contains("webgl")
            && let eframe::egui_wgpu::WgpuSetup::CreateNew(create) = &mut options.wgpu_options.wgpu_setup
        {
            create.instance_descriptor.backends = eframe::wgpu::Backends::GL;
        }
        let runner = eframe::WebRunner::new();
        // Card 403: a crash, also one while starting, puts a message with Reload over the page. Not in
        // the public viewer: the words are about unsaved changes, which a visitor has none of.
        let editor = public_token().is_none();
        let crash = editor.then(|| {
            let runner = runner.clone();
            starbase_design::crash::watch(move || runner.has_panicked())
        });
        let result = runner.start(canvas, options, make).await;
        if let (Ok(()), Some(crash)) = (&result, &crash) {
            crash.started(|target, name, mut heard| runner.add_event_listener::<web_sys::Event>(target, name, move |_, _| heard()).is_ok());
        }
        if let Some(el) = document.get_element_by_id(LOADING_ID) {
            match result {
                // After the first frame is on screen, so the bare page never shows between the two (card 256).
                Ok(()) => starbase_design::scheme::remove_after_first_paint(el),
                Err(e) => el.set_inner_html(&format!("<p>Starbase failed to start: {e:?}</p><p>A browser with WebGPU or WebGL2 is required.</p>")),
            }
        }
    });
}

fn query() -> String {
    web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default()
}

struct WebShell {
    app: SheetApp,
    inbox: Inbox,
    shell: crate::shell::Shell,
    bottom: crate::bottom::Bottom,
    /// Conditional formatting, data validation, charts, named and protected ranges (panels.rs).
    panels: crate::panels::SidePanels,
    find: crate::findreplace::FindReplace,
    messages: crate::messages::Messages,
    /// What arrived by itself, in a bar that takes no keys (arrived.rs).
    arrived: crate::arrived::Bar,
    link: crate::linkcard::LinkCard,
    autolink: crate::autolink::AutoLink,
    dates: crate::datepicker::DatePicker,
    custom_date: crate::customdate::CustomDate,
    custom_number: crate::customnumber::CustomNumber,
    settings: crate::settings::SettingsWindow,
    /// Who gets the keyboard each frame: the grid or a dialog (input.rs).
    input: crate::input::Router,
    notes: crate::notes::Notes,
    calc: crate::formulabox::FormulaBox,
    merge: crate::merge::MergeGuard,
    files: crate::files::Files,
    copyto: crate::copyto::CopyTo,
    /// Spelling suggestions for a clicked misspelt word (spelling.rs).
    spell: crate::spelling::Suggest,
    /// Cut / Copy / Paste on a right-click in the text being edited (editmenu.rs).
    edit_menu: crate::editmenu::EditMenu,
    /// The home screen, shown instead of a spreadsheet when the page has no file (home.rs).
    home: crate::home::Home,
    live: crate::live::Live,
    account: crate::account::Account,
    share: crate::share::Share,
    error_tip: crate::errortip::ErrorTip,
    webfonts: crate::fonts::WebFontLoader,
    /// A PDF or a print that waits for a font.
    pdf_wait: crate::pdf_wait::PdfWait,
    /// File › Print, over the whole window (print.rs).
    print: crate::print::Print,
    /// When preferences were last compared with what's stored, and whether last frame had input.
    prefs_checked: f64,
    prefs_input: bool,
    prefs: crate::prefs::PrefsSync,
    /// `window.starsheets`, only when the URL has `test` (testhook.rs).
    test: Option<crate::testhook::TestHook>,
}

impl WebShell {
    fn new(app: SheetApp, inbox: Inbox, prefs: crate::prefs::PrefsSync) -> WebShell {
        WebShell {
            app,
            inbox,
            prefs,
            home: crate::home::Home::new(),
            error_tip: crate::errortip::ErrorTip,
            shell: Default::default(),
            bottom: Default::default(),
            panels: Default::default(),
            find: Default::default(),
            messages: Default::default(),
            arrived: Default::default(),
            link: Default::default(),
            autolink: Default::default(),
            dates: Default::default(),
            custom_date: Default::default(),
            custom_number: Default::default(),
            settings: Default::default(),
            input: Default::default(),
            notes: Default::default(),
            calc: Default::default(),
            merge: Default::default(),
            files: Default::default(),
            copyto: Default::default(),
            spell: Default::default(),
            edit_menu: Default::default(),
            live: Default::default(),
            account: Default::default(),
            share: Default::default(),
            webfonts: Default::default(),
            pdf_wait: Default::default(),
            print: Default::default(),
            prefs_checked: 0.0,
            prefs_input: false,
            test: None,
        }
    }
}

impl WebShell {
    /// A right-click menu is showing (a cell's, a header's, an object's or the edit menu): only
    /// it shows, no link card, note or tip beside it (to-do 3 row 22).
    fn menu_open(&self) -> bool {
        let g = &self.app.grid;
        g.context_menu.is_some() || g.header_menu.is_some() || g.object_menu.is_some() || g.fill_menu.is_some() || self.edit_menu.is_open()
    }
}

fn local_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// A value stored on an earlier visit, if the browser allows storage.
fn stored(key: &str) -> Option<String> {
    local_storage()?.get_item(key).ok()?
}

impl WebShell {
    /// Opens our side panels in place of GridCraft's dialogs; the newest one wins (panels.rs).
    fn side_panels(&mut self, ctx: &egui::Context) {
        self.panels.intercept(&mut self.app, ctx);
        // The link card isn't a side panel, but takes GridCraft's link dialog the same way.
        self.link.intercept(&mut self.app);
    }
}

impl eframe::App for WebShell {
    /// What shows wherever a frame draws nothing: the page colour. eframe's default is a
    /// near-black grey, which flashed in the grid area each time a file was opened or the page
    /// reloaded (the menus and tabs are drawn before the file arrives; the grid is not).
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        crate::theme::page().to_normalized_gamma_f32()
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Settings that follow the account (card 142): send due saves, catch up on focus.
        let wake = ctx.clone();
        starbase_design::settings_sync::tick("", ctx.input(|i| i.focused), move || wake.request_repaint());
        // Sheets' formats follow the account for new sheets only (card 142 slice 7a).
        crate::settings::follow_account(&mut self.app, self.home.active);
        // Spelling follows the account once it answers (card 142 slice 6b).
        crate::spelling::follow_account(starbase_design::settings_view::spell_read());
        crate::spelling::tell(ctx);
        crate::spelling::try_again(ctx);
        // The colour scheme follows the account (card 142 slice 3a), never before the one-time
        // question about this computer's own choices is settled (slice 4).
        if !starbase_design::settings_ask::hold()
            && let Some(scheme) = starbase_design::scheme::follow_account()
        {
            crate::theme::adopt_scheme(scheme);
        }
        let dropped = ctx.input_mut(|i| std::mem::take(&mut i.raw.dropped_files));
        // A drop on the print screen would open a file under it.
        let refused = !dropped.is_empty() && !self.home.active && self.print.refuses_drop(ctx);
        for f in dropped.into_iter().filter(|_| !refused) {
            let name = f.path().file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "dropped.xlsx".into());
            let shown = name.clone();
            // Card 193 S4 data review 3: a drop onto the home screen (an upload) carries the
            // file's own date; the fork's DroppedFile has no date, but its browser File does
            // (`lastModified`; none = 0, unknown).
            let (size, modified) = f.web_file().map_or((0, 0), |w| (w.size() as u64, w.last_modified() as u64));
            let read = async move {
                let read = f.bytes_async().await;
                if let Err(e) = &read {
                    log::error!("couldn't read dropped file {shown}: {e}");
                }
                read.ok()
            };
            if self.home.active {
                // Card 675: it goes to the folder open now, and is on the upload bar from now on.
                // Reading a big file takes seconds, and another folder may be open by then.
                let to = self.home.drop_target();
                let read = Box::new(move |got: crate::store::GotRead| wasm_bindgen_futures::spawn_local(async move { got(read.await) }));
                self.home.take_files(ctx, to, vec![crate::store::PickedFile::new(name, size, modified, read)]);
                continue;
            }
            let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
            wasm_bindgen_futures::spawn_local(async move {
                if let Some(bytes) = read.await {
                    inbox.lock().unwrap_or_else(|e| e.into_inner()).push((name, bytes));
                    ctx.request_repaint();
                }
            });
        }
        // Files first: it takes Ctrl+O for its Open dialog before GridCraft's keymap sees it.
        starbase_design::scheme::observe(ctx.input(|i| i.raw.system_theme).map(|t| t == egui::Theme::Dark));
        crate::account::set_holds_work(self.home.holds_work());
        self.account.logic(ctx);
        if self.home.active {
            // The home screen: no spreadsheet runs; dropped files are uploaded where you are.
            self.home.logic(ctx);
            crate::account::set_typing(false);
            crate::spelling::guard_unload(None, self.home.asks_before_leaving());
            self.share.logic(&self.app, ctx, &self.files);
            let dropped: Vec<(String, Vec<u8>)> = std::mem::take(&mut *self.inbox.lock().unwrap_or_else(|e| e.into_inner()));
            for (name, bytes) in dropped {
                self.home.upload(ctx, name, bytes, 0);
            }
            crate::house::keep(ctx);
            return;
        }
        let dark = crate::theme::drive_dark();
        self.app.ui.dark = dark;
        crate::theme::sync_dark(ctx, dark);
        self.files.keep_one_sheet(&mut self.app, ctx);
        self.files.logic(&mut self.app, ctx);
        // External content (IMAGE pictures): blocked in spreadsheets that aren't this person's own.
        if let Some(d) = self.app.session.active() {
            let file = self.files.linked().filter(|(uid, _)| *uid == d.uid).map(|(_, id)| id);
            crate::external::note_doc(d.uid, file.as_deref(), d.path.is_some(), ctx);
            // IMPORTRANGE: the Allow bar and Loading state (importbar.rs).
            crate::importbar::note(&mut self.app, file);
        }
        // Live editing: send this tab's changes, apply everyone else's (live.rs).
        self.live.logic(&mut self.app, &mut self.notes, ctx, &self.files);
        self.files.one_sheet.note(&self.app.session);
        self.share.logic(&self.app, ctx, &self.files);
        self.copyto.logic(&self.app, ctx, &self.files);
        take_menu_paste(&mut self.app);
        self.files.take_imports(&mut self.app, &self.inbox, ctx);
        self.webfonts.logic(&self.app, ctx);
        self.pdf_wait.tick(&mut self.app, &self.webfonts.asked, ctx);
        crate::spelling::logic(&self.app, ctx);
        crate::images::logic(&mut self.app, ctx);
        crate::house::keep(ctx);
        self.app.logic(ctx);
        // A cell being typed in: renewing the sign-in waits (account.rs).
        crate::account::set_typing(self.app.editor.is_some());
        // Leaving the tab (Ctrl+W, close, reload) asks first while a cell, note or comment is being typed in or the
        // open file has changes not saved yet; never when everything is saved.
        let dirty = self.app.session.active().is_some_and(|doc| {
            if let Some(live) = crate::live::status_for(doc.uid) {
                // Live editing saves on the server without updating the local saved snapshot.
                // Keep changes made after this frame's live tick protected until it sends them.
                live.unsaved || self.app.session.sync_log.as_ref().is_some_and(|steps| steps.iter().any(|step| step.doc == doc.uid))
            } else {
                doc.is_dirty()
            }
        });
        crate::spelling::guard_unload(crate::shell::typed_in_sheet(&self.app), dirty || crate::arrived::unread_changes());
        // Store changed preferences straight away: a reload or closed tab runs no exit code (#1562).
        // Settings change after input (the frame of a click or key and the one after it, as the
        // change happens in `ui`), so only then, and once a second for anything else.
        let input = ctx.input(|i| !i.events.is_empty() || i.pointer.any_down() || i.pointer.any_released());
        let now = ctx.input(|i| i.time);
        let due = input || self.prefs_input || now - self.prefs_checked >= 1.0;
        self.prefs_input = input;
        let changed = if due {
            self.prefs_checked = now;
            self.prefs.changed(&self.app)
        } else {
            Vec::new()
        };
        if !changed.is_empty() {
            match local_storage() {
                Some(store) => {
                    for (key, json) in changed {
                        if let Err(e) = store.set_item(key, &json) {
                            log::warn!("preferences: cannot save {key}: {e:?}");
                        }
                    }
                }
                None => log::warn!("preferences: browser storage is unavailable"),
            }
        }
    }

    /// Forwards a browser frame's raw input to the shared app before eframe handles it.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        // First: a click that waits a frame for the keys before it is seen by nothing yet.
        self.app.raw_input_hook(ctx, raw);
        starbase_design::typing::install(ctx);
        crate::emacs_keys::strip(ctx, raw);
        drop_alt_text(raw);
        starbase_design::copy_out::begin(ctx, &mut raw.events);
        self.print.keep_from_the_sheet(&mut raw.events);
        self.input.raw_input(raw);
        self.autolink.saw_input(raw);
        crate::textmenu::raw_input(raw);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Told to the page when this frame ends, whichever way it does.
        let mut tell = TellPage::default();
        // The one-time question (card 142 slice 4): this computer's choices or the account's. It
        // waits for the Drive home (no file open) and for no other dialog to be open.
        if let [keep_account, keep_here] = starbase_design::settings_ask::ui(ui.ctx(), crate::theme::look(), self.home.active)[..] {
            crate::house::target(ui.ctx(), "settings_ask:use_account", keep_account);
            crate::house::target(ui.ctx(), "settings_ask:keep_here", keep_here);
        }
        // Card 171 slice 5: the page's pasted HTML goes to the note editor (taken every frame, so it never goes stale).
        if let Some((plain, html)) = starbase_clipboard::take_paste_html() {
            starbase_design::rich_note::edit::paste::offer_html(&plain, html);
        }
        if let Some(test) = &self.test {
            let parts = crate::testhook::Parts {
                app: &mut self.app,
                home: &mut self.home,
                files: &self.files,
                compact: self.shell.compact,
                toolbar_hidden: self.shell.toolbar_hidden,
                menus_folded: self.shell.menus_folded,
                share: self.share.state(),
                share_notice: self.share.notice_state(),
                message: self.messages.shown().map(|(title, text)| serde_json::json!({ "title": title, "text": text })).into(),
                print: self.print.state(),
                copy_to: self.copyto.says().into(),
            };
            test.process(ui.ctx(), parts);
            // `?gallery&test`: the house style's component gallery (house_kit.rs), no sign-in needed.
            if query().contains("gallery") {
                crate::house::gallery(ui);
                return;
            }
        }
        // Signed out, or not yet known: the sign-in page (index.html) or first-time setup and
        // sign-up (account.rs dialogs) on a plain page, with nothing of Drive or a file behind.
        // The page follows the dark look: a fixed light page flashed white on every dark load (card 256).
        if !crate::account::app_shown() {
            let ctx = ui.ctx().clone();
            ui.painter().rect_filled(ui.max_rect(), 0.0, crate::theme::page());
            self.account.start_ui(ui);
            self.account.ui(&ctx);
            return;
        }
        crate::spelling::from_text(&ui.ctx().clone());
        let open = (!self.home.active).then(|| self.app.session.active().map(|d| d.display_title())).flatten();
        set_tab_title(
            open.as_deref(),
            self.home.active && self.home.in_photo_mode(),
            self.home.active && self.home.in_kanban(),
            self.home.active && self.home.in_notes(),
        );
        if self.home.active {
            self.print.close();
            let ctx = ui.ctx().clone();
            // The Paste standard's "Press Ctrl+V now" card (a Photos folder's menu Paste on http).
            crate::pasteprompt::before(&ctx);
            self.home.ui(ui);
            crate::pasteprompt::ui(&ctx);
            self.share.ui(&ctx);
            self.account.ui(&ctx);
            crate::shell::about_ui(&ctx);
            crate::house::style_tooltips(&ctx);
            hand_out_copy(&ctx, false);
            return;
        }
        // "Restored … Undo" after a restore (version history is closed by then).
        self.files.history_toast(&mut self.app, ui.ctx());
        // Version history takes the whole window (versions.rs); the open file stays underneath.
        if self.files.history_open() {
            let ctx = ui.ctx().clone();
            self.files.history_ui(&mut self.app, ui);
            self.messages.ui(&mut self.app, &ctx);
            self.arrived.ui(&mut self.app, &ctx, Some(ctx.content_rect()));
            self.account.ui(&ctx);
            crate::house::style_tooltips(&ctx);
            hand_out_copy(&ctx, false);
            return;
        }
        // Printing takes the whole window too.
        let file = self.files.linked().map(|(_, id)| id);
        self.print.come(&mut self.app, ui.ctx(), file.clone());
        if self.print.is_open() {
            let ctx = ui.ctx().clone();
            self.print.ui(&mut self.app, &ctx, crate::theme::drive_dark(), file, &self.webfonts.asked);
            self.messages.ui(&mut self.app, &ctx);
            self.arrived.ui(&mut self.app, &ctx, Some(ctx.content_rect()));
            self.account.ui(&ctx);
            crate::house::style_tooltips(&ctx);
            hand_out_copy(&ctx, false);
            return;
        }
        // Which box had the keyboard as this frame began (see the check before the grid).
        let focus_at_start = ui.ctx().memory(|m| m.focused());
        self.files.history_paste(ui.ctx());
        // Our panels first, so they sit above GridCraft's formula bar and grid.
        self.shell.ui(&mut self.app, ui);
        let focus_at_start = self.find.ui(&mut self.app, ui, focus_at_start);
        crate::moving::band(ui.ctx(), self.live.moving());
        self.bottom.ui(&mut self.app, ui);
        // Conditional formatting opens our Sheets-style side panel, not GridCraft's dialogs.
        // Data validation likewise; only one side panel shows at a time.
        let ctx = ui.ctx().clone();
        self.side_panels(&ctx);
        self.panels.ui(&mut self.app, ui);
        // What was typed in a cell that lost its place (card 528), in our own words.
        crate::opencell::say(&mut self.app);
        if let Some((place, text)) = composed_nowhere() {
            crate::opencell::composed(&self.app, &place, &text);
        }
        self.files.reword(&mut self.app);
        // Before GridCraft draws: its alerts are shown as house dialogs instead.
        self.messages.ui(&mut self.app, &ctx);
        self.spell.before(&ctx);
        // The browser's own menu for text being edited (textmenu.rs); one menu at a time.
        crate::textmenu::install(&ctx);
        if crate::textmenu::before(&mut self.app) {
            self.spell.close();
            self.edit_menu.close();
        }
        if self.menu_open() {
            // A card or tip for the cell the pointer was over would show beside the menu (row 22).
            self.app.grid.hover_cell = None;
        }
        crate::pasteprompt::before(&ctx);
        self.edit_menu.before(&mut self.app, &ctx);
        self.files.history_keys(&ctx);
        crate::dvpanel::delete_key(&mut self.app);
        // Whether the grid gets this frame's keys: not when a box just let go of them, nor while
        // a dialog is showing (input.rs has the rules).
        self.calc.before(&ctx);
        self.input.before_grid(&ctx, focus_at_start);
        self.input.cell_again(&ctx, &mut self.app);
        // The file of the address isn't open: a page in place of the cells (card 647).
        self.app.grid.text_goes = Default::default(); // the grid says it again when it is drawn
        if !self.files.absent_ui(&mut self.app, ui) {
            self.app.ui(ui);
        }
        crate::shell::own_about(&mut self.app, &ctx);
        self.messages.wake(&self.app, &ctx);
        self.input.after_grid(&ctx);
        self.find.after_page(&mut self.app, &ctx);
        browser_double_click(&mut self.app, &ctx);
        self.side_panels(&ctx);
        self.autolink.after_frame(&mut self.app);
        if !self.menu_open() {
            self.link.ui(&mut self.app, ui);
        }
        self.link.confirm_ui(&mut self.app, &ctx);
        // Other people's cursors on the grid, and the account dialogs (sign-in on top of all).
        self.live.draw(&self.app, &ctx);
        self.share.ui(&ctx);
        // Card 355 S6b: the share notice, after the message bar was drawn.
        self.share.notices(&ctx, crate::account::me().is_some());
        // Card 130: the shared Settings window shows "This spreadsheet" after the account's tabs.
        starbase_design::ui::set_settings_app_tabs(&ctx, &[crate::settings::APP_TAB]);
        self.account.ui(&ctx);
        self.dates.ui(&mut self.app, ui);
        crate::notes::mentions::set_file(self.files.linked().map(|l| l.1), &ctx);
        self.notes.moving = self.live.moving();
        self.notes.intercept(&mut self.app, &ctx);
        self.notes.ui(&mut self.app, ui);
        self.error_tip.ui(&self.app, &ctx);
        self.settings.ui(&mut self.app, &ctx);
        self.custom_date.ui(&mut self.app, &ctx);
        self.custom_number.ui(&mut self.app, &ctx);
        self.find.intercept(&mut self.app);
        self.calc.ui(&self.app, &ctx);
        self.merge.ui(&mut self.app, &ctx);
        self.files.ui(&mut self.app, ui);
        self.copyto.ui(&self.app, &ctx);
        self.panels.protect.warning_ui(&mut self.app, &ctx);
        self.spell.ui(&mut self.app, &ctx);
        self.edit_menu.ui(&mut self.app, &ctx);
        crate::textmenu::after(&self.app, &ctx);
        crate::pasteprompt::ui(&ctx);
        self.arrived.ui(&mut self.app, &ctx, None);
        crate::house::style_tooltips(&ctx);
        note_copies(ui.ctx());
        hand_out_copy(ui.ctx(), self.app.session.clipboard.as_ref().is_some_and(|c| c.cut));
        self.input.end_frame(&ctx);
        if self.app.ui.cells_take_text && !crate::input::modal_now(&ctx) {
            tell.goes = self.app.grid.text_goes;
        }
        tell.place = (self.app.session.active().map_or(0, |d| d.uid), self.live.places_lost);
        let t = gridcraft_ui_egui::theme::Tokens::get(&ctx);
        tell.ink = (!self.app.session.read_only).then_some([t.cell_text, t.grid_bg]);
    }
}

/// What was composed for a cell that is another one now or under a dialog, and where it began: the page entered it nowhere
/// (`__ssNotEntered`, index.html; card 710).
fn composed_nowhere() -> Option<(String, String)> {
    let w = web_sys::window()?;
    let told = js_sys::Reflect::get(&w, &"__ssNotEntered".into()).ok()?.dyn_into::<js_sys::Array>().ok()?;
    let _ = js_sys::Reflect::set(&w, &"__ssNotEntered".into(), &JsValue::NULL);
    told.get(0).as_string().zip(told.get(1).as_string())
}

/// Whether the device is mostly used with a finger: there the focus in a text box brings up the keyboard on
/// the screen. Not asked: whether it has a mouse too (some phones say so without one).
fn touch_only() -> bool {
    web_sys::window().and_then(|w| w.match_media("(pointer: coarse)").ok().flatten()).is_some_and(|m| m.matches())
}

/// Where typed text goes, and the colours it shows in while it is being composed: index.html reads
/// them (`__ssText`, `__ssInk`, `__ssPlace`; card 710). Dropped at the end of a frame, whichever way that ends, so
/// Drive, a print preview or a version's page never leaves the last sheet's answer behind.
#[derive(Default)]
struct TellPage {
    goes: gridcraft_ui_egui::grid::TextGoes,
    /// The cell's text and paper; none when nothing may be typed there.
    ink: Option<[egui::Color32; 2]>,
    /// The file, and how often the active cell became another one by what others did: a word begun
    /// under another answer isn't for the cell that is active now.
    place: (u64, u32),
}

type Told = (gridcraft_ui_egui::grid::TextGoes, Option<[egui::Color32; 2]>, (u64, u32));

thread_local! {
    /// What the page was told last.
    static TOLD: std::cell::Cell<Option<Told>> = const { std::cell::Cell::new(None) };
}

impl Drop for TellPage {
    fn drop(&mut self) {
        use gridcraft_ui_egui::grid::TextGoes;
        let tell = (self.goes, self.ink, self.place);
        if TOLD.replace(Some(tell)) == Some(tell) {
            return;
        }
        let Some(w) = web_sys::window() else { return };
        let number = match self.goes {
            TextGoes::Elsewhere => 0,
            TextGoes::Cells => 1,
            TextGoes::OpenCell => 2,
        };
        let css = |c: egui::Color32| JsValue::from_str(&format!("rgb({} {} {})", c.r(), c.g(), c.b()));
        let ink = self.ink.map_or(JsValue::NULL, |[text, paper]| js_sys::Array::of2(&css(text), &css(paper)).into());
        let _ = js_sys::Reflect::set(&w, &"__ssText".into(), &number.into());
        let _ = js_sys::Reflect::set(&w, &"__ssInk".into(), &ink);
        let place = format!("{} {}", self.place.0, self.place.1);
        let _ = js_sys::Reflect::set(&w, &"__ssPlace".into(), &place.into());
        if let Ok(told) = js_sys::Reflect::get(&w, &"__ssTold".into())
            && let Some(told) = told.dyn_ref::<js_sys::Function>()
        {
            let _ = told.call0(&w);
        }
    }
}

/// Remembers this frame's copied text for menu Paste (crate starbase-clipboard, which forgets it
/// once the tab loses the focus: `watch_focus`).
fn note_copies(ctx: &egui::Context) {
    let last = ctx.output(|o| {
        o.commands.iter().rev().find_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
    });
    if let Some(t) = last {
        crate::editmenu::remember_copy(&t);
    }
}

thread_local! {
    /// The clipboard refused the cells copied or cut last (`copy_html`).
    static CELLS_REFUSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Hands this frame's copy to the clipboard, or says that it was refused. A copy from a note with formatting
/// has its HTML form too (card 171 slice 5). `cut_cells`: the cells copied last are cut.
fn hand_out_copy(ctx: &egui::Context, cut_cells: bool) {
    use starbase_design::copy_out;
    let mut taken = copy_out::taken(ctx, 0);
    if CELLS_REFUSED.take() {
        taken = if cut_cells { copy_out::Taken::CutLater } else { copy_out::Taken::Copy };
        // Refused later, by the browser's own way: nothing is left to try in this frame.
        if !ctx.output(|o| o.commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(_)))) {
            copy_out::say(ctx, taken);
        }
    }
    copy_out::end_frame(ctx, starbase_design::rich_note::edit::paste::take_copy(), taken);
}

/// Puts text (and HTML) on the clipboard through the shared copy bridge (works on plain http);
/// true when the text reached the clipboard.
fn page_copy(text: &str, html: Option<&str>) -> bool {
    starbase_clipboard::copy(text, html)
}

/// What a page clipboard read gave: text and HTML, or nothing.
type PageClip = Option<(String, Option<String>)>;

thread_local! {
    /// Answers of the page's clipboard reads, waiting for the next frame (`take_menu_paste`).
    static MENU_PASTE: std::cell::RefCell<Vec<PageClip>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Menu Paste (Edit > Paste, a cell's right-click Paste): start the page's async clipboard read
/// (index.html `__ssPasteRead`) inside the click; the answer is queued and `take_menu_paste`
/// pastes it next frame the way Ctrl+V does. False when the page can't read at all.
/// By the Paste standard (crate starbase-clipboard): StarSheets' own copy while current is
/// pasted at once; else the read; on http (or a refused read) the "Press Ctrl+V now" prompt,
/// whose Ctrl+V pastes at the selected cell. Always answers true: the engine does nothing more.
fn menu_paste_start(ctx: &egui::Context) -> bool {
    use starbase_clipboard::{PasteRoute, decide};
    match decide(crate::editmenu::last_copy().as_deref(), starbase_clipboard::can_read(), false) {
        PasteRoute::Own(text) => {
            MENU_PASTE.with(|q| q.borrow_mut().push(Some((text, None))));
            ctx.request_repaint();
        }
        PasteRoute::Read => {
            if !menu_paste_read(ctx) {
                starbase_clipboard::show_prompt();
            }
        }
        PasteRoute::Prompt => starbase_clipboard::show_prompt(),
    }
    true
}

/// Starts the page's clipboard read; false when the page has no reader.
fn menu_paste_read(ctx: &egui::Context) -> bool {
    let Some(w) = web_sys::window() else { return false };
    let Some(f) = js_sys::Reflect::get(&w, &"__ssPasteRead".into()).ok().and_then(|f| f.dyn_into::<js_sys::Function>().ok()) else {
        return false;
    };
    let Ok(promise) = f.call0(&JsValue::NULL).and_then(|p| p.dyn_into::<js_sys::Promise>()) else { return false };
    let ctx = ctx.clone();
    wasm_bindgen_futures::spawn_local(async move {
        let got = wasm_bindgen_futures::JsFuture::from(promise).await.ok().and_then(|v| {
            let text = js_sys::Reflect::get(&v, &"text".into()).ok()?.as_string().filter(|t| !t.is_empty())?;
            let html = js_sys::Reflect::get(&v, &"html".into()).ok().and_then(|h| h.as_string());
            Some((text, html))
        });
        MENU_PASTE.with(|q| q.borrow_mut().push(got));
        ctx.request_repaint();
    });
    true
}

/// Applies the clipboard read a menu Paste started: its text and HTML through the same
/// `paste_external` as Ctrl+V; when the page couldn't read, the "Press Ctrl+V now" prompt.
fn take_menu_paste(app: &mut gridcraft_ui_egui::SheetApp) {
    let answers: Vec<_> = MENU_PASTE.with(|q| std::mem::take(&mut *q.borrow_mut()));
    for answer in answers {
        match answer {
            Some((text, html)) => {
                if let Some(w) = web_sys::window() {
                    let _ = js_sys::Reflect::set(&w, &"__ssPasteHtml".into(), &html.map_or(JsValue::NULL, |h| JsValue::from_str(&h)));
                }
                // Another cell is open or selected by now: Ctrl+V pastes where the person means.
                if !app.paste_answer(text.replace("\r\n", "\n")) {
                    starbase_clipboard::show_prompt();
                }
            }
            // Refused or empty: Ctrl+V can still paste it.
            None => starbase_clipboard::show_prompt(),
        }
    }
}

fn services(inbox: Inbox, ctx: egui::Context) -> Services {
    let open_inbox = inbox.clone();
    let (picture_ctx, copy_ctx) = (ctx.clone(), ctx.clone());
    Services {
        copy_html: Some(Box::new(move |html, text| {
            let done = copy_html(&copy_ctx, html, text);
            CELLS_REFUSED.set(done.is_err());
            done
        })),
        // Menu Paste: the Paste standard (menu_paste_start; answered next frame, take_menu_paste).
        paste_start: Some(Box::new({
            let ctx = ctx.clone();
            move || menu_paste_start(&ctx)
        })),
        paste_text: Some(Box::new(crate::editmenu::last_copy)),
        // The HTML that came with this paste (index.html keeps it from the browser's paste event).
        paste_html: Some(Box::new(take_paste_html)),
        open_async: Some(Box::new(move || {
            let inbox = open_inbox.clone();
            let ctx = ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let Some(file) = rfd::AsyncFileDialog::new()
                    .add_filter("Spreadsheets", &["xlsx", "xlsm", "xls", "xlsb", "ods", "csv", "tsv", "txt", "slk", "json"])
                    .pick_file()
                    .await
                else {
                    return;
                };
                let bytes = file.read().await;
                inbox.lock().unwrap_or_else(|e| e.into_inner()).push((file.file_name(), bytes));
                ctx.request_repaint();
            });
        })),
        pick_picture_async: Some(Box::new(move |inbox| {
            let ctx = picture_ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let Some(file) = rfd::AsyncFileDialog::new().add_filter("Pictures (PNG, JPEG)", &["png", "jpg", "jpeg"]).pick_file().await else {
                    return;
                };
                let bytes = file.read().await;
                inbox.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((file.file_name(), bytes));
                ctx.request_repaint();
            });
        })),
        download: Some(Box::new(|name: &str, bytes: &[u8]| {
            if let Err(e) = download(name, bytes) {
                log::error!("download of {name} failed: {e}");
            }
        })),
        print: Some(Box::new(starbase_design::browser_print::print)),
        own_print_fonts: true,
        draw_letter: Some(crate::print_letters::drawer()),
        open_url: Some(Box::new(|url: &str| {
            if let Some(w) = web_sys::window()
                && let gridcraft_engine::links::LinkKind::External(url) = gridcraft_engine::links::classify(url)
            {
                // With `noopener` the new browsing context can't hold a reference back to the
                // editor window and navigate it while the user reads the linked page. It must be a
                // window *feature*: inside the target string it would only name the new window.
                let _ = w.open_with_url_and_target_and_features(&url, "_blank", "noopener,noreferrer");
            }
        })),
        inbox: Some(inbox),
        ..Default::default()
    }
}

/// Clipboard HTML longer than this (UTF-16 units, as the browser counts) is left out of a paste:
/// the cells' data is at most ~2.7 MB of it, and a huge page copied elsewhere would only be
/// copied into the app and scanned for nothing. The plain text still pastes.
const MAX_PASTE_HTML: u32 = 8 * 1024 * 1024;

/// The clipboard HTML of the paste being handled, taken so a later paste never sees it.
fn take_paste_html() -> Option<String> {
    let w = web_sys::window()?;
    let value = js_sys::Reflect::get(&w, &"__ssPasteHtml".into()).ok()?;
    let _ = js_sys::Reflect::set(&w, &"__ssPasteHtml".into(), &JsValue::NULL);
    // Measured on the JavaScript side, before the text is copied into the app's memory.
    let text = value.dyn_into::<js_sys::JsString>().ok()?;
    if text.length() == 0 || text.length() > MAX_PASTE_HTML {
        return None;
    }
    text.as_string()
}

/// Start inside the copy gesture; deferring `write` can lose browser user activation.
fn copy_html(ctx: &egui::Context, html: &str, text: &str) -> Result<(), String> {
    crate::editmenu::remember_copy(text);
    let js = |e: wasm_bindgen::JsValue| format!("{e:?}");
    let window = web_sys::window().ok_or("no window")?;
    // The page's copy bridge first (see index.html), on https too: it fills the browser's own
    // copy event, which keeps the HTML as written. The async clipboard API cleans HTML up on
    // write, which may drop the data another Starbase Sheets tab pastes the cells from.
    if page_copy(text, Some(html)) {
        starbase_design::copy_out::took(ctx);
        return Ok(());
    }
    // Plain http: no clipboard API either.
    if !window.is_secure_context() {
        return Err("the browser refused to copy (plain http)".into());
    }
    let clipboard = window.navigator().clipboard();
    if clipboard.is_undefined() || clipboard.is_null() {
        return Err("browser clipboard is unavailable (a secure context is required)".into());
    }
    if !js_sys::Reflect::get(&clipboard, &"write".into()).map_err(js)?.is_function() {
        return Err("browser does not support rich clipboard writes".into());
    }
    let data = js_sys::Object::new();
    for (mime, value) in [("text/html", html), ("text/plain", text)] {
        let opts = web_sys::BlobPropertyBag::new();
        opts.set_type(mime);
        let parts = js_sys::Array::of1(&wasm_bindgen::JsValue::from_str(value));
        let blob = web_sys::Blob::new_with_str_sequence_and_options(&parts, &opts).map_err(js)?;
        js_sys::Reflect::set(&data, &mime.into(), &blob).map_err(js)?;
    }
    let item = web_sys::ClipboardItem::new_with_record_from_str_to_blob_promise(&data).map_err(js)?;
    let promise = clipboard.write(&js_sys::Array::of1(&item));
    let (text, ctx) = (text.to_owned(), ctx.clone());
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(e) = wasm_bindgen_futures::JsFuture::from(promise).await {
            log::warn!("Rich clipboard write failed; trying plain text: {e:?}");
            if let Err(e) = wasm_bindgen_futures::JsFuture::from(clipboard.write_text(&text)).await {
                log::error!("Plain-text clipboard fallback also failed: {e:?}");
                CELLS_REFUSED.set(true);
                ctx.request_repaint();
                return;
            }
        }
        starbase_design::copy_out::took(&ctx);
    });
    Ok(())
}

fn mime_for(name: &str) -> &'static str {
    match name.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("xlsm") => "application/vnd.ms-excel.sheet.macroEnabled.12",
        Some("xlsb") => "application/vnd.ms-excel.sheet.binary.macroEnabled.12",
        Some("ods") => "application/vnd.oasis.opendocument.spreadsheet",
        Some("csv") => "text/csv",
        Some("tsv" | "txt") => "text/plain",
        Some("pdf") => "application/pdf",
        Some("html" | "htm") => "text/html",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        _ => "application/octet-stream",
    }
}

/// The browser's file picker for pictures and videos: `accept="image/*,video/*" multiple`, which
/// on a phone offers the camera roll and the camera. `got` gets those picked.
pub(crate) fn pick_media(got: crate::store::GotFile) {
    pick(Some("image/*,video/*"), Some("starbase_photo_upload"), true, got);
}

/// Pictures on the computer's clipboard (index.html `__sbPasteImages`): from the Ctrl+V paste
/// event when `from_key`, else read through the Clipboard API (https only, browser permission).
/// `got` is called once, also when there is nothing or the browser refused (never silent).
pub(crate) fn paste_pictures(from_key: bool, got: Box<dyn FnOnce(crate::store::Pasted)>) {
    let fail = crate::store::Pasted { status: "denied".into(), files: Vec::new() };
    let Some(w) = web_sys::window() else { return got(fail) };
    let Some(f) = js_sys::Reflect::get(&w, &"__sbPasteImages".into()).ok().and_then(|f| f.dyn_into::<js_sys::Function>().ok()) else {
        return got(fail);
    };
    let Ok(promise) = f.call1(&JsValue::NULL, &JsValue::from_bool(from_key)).and_then(|p| p.dyn_into::<js_sys::Promise>()) else { return got(fail) };
    wasm_bindgen_futures::spawn_local(async move {
        let Ok(res) = wasm_bindgen_futures::JsFuture::from(promise).await else { return got(fail) };
        let status = js_sys::Reflect::get(&res, &"status".into()).ok().and_then(|s| s.as_string()).unwrap_or_else(|| "denied".into());
        let list = js_sys::Reflect::get(&res, &"files".into()).unwrap_or(JsValue::UNDEFINED);
        let mut files = Vec::new();
        for item in js_sys::Array::from(&list).iter() {
            let name = js_sys::Reflect::get(&item, &"name".into()).ok().and_then(|n| n.as_string());
            let bytes = js_sys::Reflect::get(&item, &"bytes".into()).ok().map(|b| js_sys::Uint8Array::new(&b).to_vec());
            if let (Some(name), Some(bytes)) = (name, bytes) {
                files.push((name, bytes));
            }
        }
        got(crate::store::Pasted { status, files });
    });
}

/// Switches index.html's paste catcher (`__sbPasteCatchOn`) on or off; the first time it is
/// switched on, its Ctrl+V listener goes on the canvas (after eframe's own, so eframe still gets the key).
pub(crate) fn paste_catch(on: bool) {
    let Some(w) = web_sys::window() else { return };
    let was = js_sys::Reflect::get(&w, &"__sbPasteCatchOn".into()).ok().and_then(|v| v.as_bool()).unwrap_or(false);
    if was == on {
        return;
    }
    let _ = js_sys::Reflect::set(&w, &"__sbPasteCatchOn".into(), &JsValue::from_bool(on));
    if on
        && let Some(f) = js_sys::Reflect::get(&w, &"__sbPasteCatchInstall".into()).ok().and_then(|f| f.dyn_into::<js_sys::Function>().ok())
        && let Some(c) = w.document().and_then(|d| d.query_selector("canvas").ok().flatten())
    {
        let _ = f.call1(&JsValue::NULL, &c);
    }
}

/// Puts `text` on the computer's clipboard to stand for Starbase's own Copy or Cut (index.html
/// `__sbClipMark`), and says `refused` when the clipboard does not take it.
pub(crate) fn clip_mark(ctx: &egui::Context, text: &str, refused: Option<starbase_design::copy_out::Taken>) {
    let Some(w) = web_sys::window() else { return };
    let done = move |ctx: &egui::Context, ok: bool| match refused {
        _ if ok => starbase_design::copy_out::took(ctx),
        Some(refused) => starbase_design::copy_out::say(ctx, refused),
        None => {}
    };
    let mark = js_sys::Reflect::get(&w, &"__sbClipMark".into()).ok().and_then(|f| f.dyn_into::<js_sys::Function>().ok());
    let written = mark.and_then(|f| f.call1(&JsValue::NULL, &text.into()).ok()).and_then(|p| p.dyn_into::<js_sys::Promise>().ok());
    let Some(written) = written else {
        // Plain http: the page's copy bridge.
        done(ctx, page_copy(text, None));
        return;
    };
    let ctx = ctx.clone();
    wasm_bindgen_futures::spawn_local(async move {
        done(&ctx, wasm_bindgen_futures::JsFuture::from(written).await.is_ok());
    });
}

/// Whether the page may read the computer's clipboard from a menu (an https page with the Clipboard API).
pub(crate) fn can_read_clipboard() -> bool {
    let Some(w) = web_sys::window() else { return false };
    let secure = js_sys::Reflect::get(&w, &"isSecureContext".into()).ok().and_then(|v| v.as_bool()).unwrap_or(false);
    let read = js_sys::Reflect::get(&w.navigator(), &"clipboard".into())
        .ok()
        .filter(|c| !c.is_undefined())
        .and_then(|c| js_sys::Reflect::get(&c, &"read".into()).ok())
        .is_some_and(|r| r.is_function());
    secure && read
}

/// The browser's file picker for any kind of file. `got` is called for each file picked.
/// Asks for one picture file of the given types (the avatar editor).
pub(crate) fn pick_picture(types: &str, got: Box<dyn Fn(String, Vec<u8>)>) {
    let got: std::rc::Rc<dyn Fn(String, Vec<u8>)> = std::rc::Rc::from(got);
    pick(
        Some(types),
        Some("starbase_avatar_upload"),
        false,
        Box::new(move |files| {
            for file in files {
                let (got, name) = (got.clone(), file.name.clone());
                file.read(Box::new(move |bytes| {
                    if let Some(bytes) = bytes {
                        got(name, bytes);
                    }
                }));
            }
        }),
    );
}

pub(crate) fn pick_any(got: crate::store::GotFile) {
    pick(None, None, true, got);
}

/// The same for one file only.
pub(crate) fn pick_one(got: crate::store::GotFile) {
    pick(None, None, false, got);
}

/// A picked file's bytes; `None` when the browser can't read it (open in another program, moved
/// since it was picked, too big): the caller says so by name (card 675).
async fn read_file(file: &web_sys::File) -> crate::store::FileRead {
    match wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await {
        Ok(buf) => Some(js_sys::Uint8Array::new(&buf).to_vec()),
        Err(e) => {
            log::error!("couldn't read picked file {}: {e:?}", file.name());
            None
        }
    }
}

/// A file of the browser's, to be read when it is asked for. Its own date goes with it (card 193 S4
/// data review 3).
fn picked(name: String, file: web_sys::File) -> crate::store::PickedFile {
    let (size, modified) = (file.size() as u64, file.last_modified() as u64);
    let read = Box::new(move |got: crate::store::GotRead| wasm_bindgen_futures::spawn_local(async move { got(read_file(&file).await) }));
    crate::store::PickedFile::new(name, size, modified, read)
}

/// The browser's folder picker: `got` gets every file in the chosen folder at once, named by its path
/// from the folder picked (`Pics/2024/a.jpg`).
pub(crate) fn pick_folder(got: crate::store::GotFile) {
    use wasm_bindgen::closure::Closure;
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
    let Some(input) = doc.create_element("input").ok().and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok()) else { return };
    input.set_type("file");
    let _ = input.set_attribute("webkitdirectory", "");
    let _ = input.set_attribute("style", "display:none");
    let _ = input.set_attribute("id", "starbase_folder_upload");
    if let Some(body) = doc.body() {
        let _ = body.append_child(&input);
    }
    let i2 = input.clone();
    let done = Closure::<dyn FnMut()>::new(move || {
        let files = i2.files();
        i2.remove();
        let Some(files) = files else { return };
        let all: Vec<_> = (0..files.length())
            .filter_map(|n| files.get(n))
            .map(|file| {
                let rel = js_sys::Reflect::get(&file, &JsValue::from_str("webkitRelativePath")).ok().and_then(|v| v.as_string()).unwrap_or_default();
                picked(if rel.is_empty() { file.name() } else { rel }, file)
            })
            .collect();
        if !all.is_empty() {
            got(all);
        }
    });
    let _ = input.add_event_listener_with_callback("change", done.as_ref().unchecked_ref());
    let _ = input.add_event_listener_with_callback("cancel", done.as_ref().unchecked_ref());
    done.forget();
    input.click();
}

/// A hidden `<input type=file>` (several files when `many`) clicked at once (inside the user's click), read with
/// `Blob.arrayBuffer`. (The `rfd` crate's picker opened in Firefox but never delivered the files.)
fn pick(accept: Option<&str>, id: Option<&str>, many: bool, got: crate::store::GotFile) {
    use wasm_bindgen::closure::Closure;
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
    let Some(input) = doc.create_element("input").ok().and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok()) else { return };
    input.set_type("file");
    if let Some(accept) = accept {
        input.set_accept(accept);
    }
    // The picture editor (avatar.rs) and "Upload new version" take one.
    input.set_multiple(many);
    let _ = input.set_attribute("style", "display:none");
    if let Some(id) = id {
        let _ = input.set_attribute("id", id);
    }
    if let Some(body) = doc.body() {
        let _ = body.append_child(&input);
    }
    let i2 = input.clone();
    let done = Closure::<dyn FnMut()>::new(move || {
        if let Some(files) = i2.files() {
            let all: Vec<_> = (0..files.length()).filter_map(|n| files.get(n)).map(|file| picked(file.name(), file)).collect();
            if !all.is_empty() {
                got(all);
            }
        }
        i2.remove();
    });
    let _ = input.add_event_listener_with_callback("change", done.as_ref().unchecked_ref());
    let _ = input.add_event_listener_with_callback("cancel", done.as_ref().unchecked_ref());
    done.forget();
    input.click();
}

/// Trigger a browser save dialog or download of `bytes` named after `name`.
pub(crate) fn download_file(name: &str, bytes: &[u8]) -> Result<(), String> {
    download(name, bytes)
}

fn download(name: &str, bytes: &[u8]) -> Result<(), String> {
    let js = |e: wasm_bindgen::JsValue| format!("{e:?}");
    let window = web_sys::window().ok_or("no window")?;

    let show_picker_fn: Option<js_sys::Function> =
        js_sys::Reflect::get(&window, &JsValue::from_str("showSaveFilePicker")).ok().and_then(|v| v.dyn_into().ok());

    if let Some(picker_fn) = show_picker_fn {
        let ext = std::path::Path::new(name).extension().and_then(std::ffi::OsStr::to_str).unwrap_or("xlsx").to_ascii_lowercase();
        let dot_ext = format!(".{ext}");
        let mime = mime_for(name);

        let accept_obj = js_sys::Object::new();
        let exts_arr = js_sys::Array::new();
        exts_arr.push(&JsValue::from_str(&dot_ext));
        let _ = js_sys::Reflect::set(&accept_obj, &JsValue::from_str(mime), &exts_arr);

        let type_desc = match ext.as_str() {
            "xlsx" => "Excel Workbook (*.xlsx)",
            "xlsm" => "Excel Macro-Enabled Workbook (*.xlsm)",
            "xlsb" => "Excel Binary Workbook (*.xlsb)",
            "ods" => "OpenDocument Spreadsheet (*.ods)",
            "csv" => "CSV (Comma delimited) (*.csv)",
            "tsv" => "Tab Delimited Text (*.tsv)",
            "txt" => "Plain Text (*.txt)",
            "pdf" => "PDF Document (*.pdf)",
            "html" | "htm" => "HTML Document (*.html)",
            "json" => "JSON Document (*.json)",
            "png" => "PNG Image (*.png)",
            "jpg" | "jpeg" => "JPEG Image (*.jpeg)",
            _ => "Spreadsheet",
        };

        let type_obj = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&type_obj, &JsValue::from_str("description"), &JsValue::from_str(type_desc));
        let _ = js_sys::Reflect::set(&type_obj, &JsValue::from_str("accept"), &accept_obj);

        let types_arr = js_sys::Array::new();
        types_arr.push(&type_obj);

        let picker_opts = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&picker_opts, &JsValue::from_str("suggestedName"), &JsValue::from_str(name));
        let _ = js_sys::Reflect::set(&picker_opts, &JsValue::from_str("types"), &types_arr);

        let prom_val = picker_fn.call1(&window, &picker_opts).map_err(js)?;
        let prom: js_sys::Promise = prom_val.dyn_into().map_err(|_| "not a promise".to_string())?;

        let bytes_vec = bytes.to_vec();
        let name_owned = name.to_string();
        // Anything but the user cancelling (no user gesture, a denied permission, a failed write)
        // falls back to an ordinary download, so a save never fails silently.
        let fallback = move |bytes: &[u8]| {
            if let Some(w) = web_sys::window()
                && let Err(e) = trigger_anchor_download(&w, &name_owned, bytes)
            {
                log::error!("download fallback failed: {e}");
            }
        };
        wasm_bindgen_futures::spawn_local(async move {
            match wasm_bindgen_futures::JsFuture::from(prom).await {
                Ok(handle_val) => {
                    if let Err(e) = write_file_handle(&handle_val, &bytes_vec).await {
                        log::error!("failed writing to file handle: {e}");
                        fallback(&bytes_vec);
                    } else {
                        log::info!("Successfully saved file through save file picker");
                    }
                }
                Err(e) => {
                    let err_name = js_sys::Reflect::get(&e, &JsValue::from_str("name")).ok().and_then(|v| v.as_string()).unwrap_or_default();
                    if err_name == "AbortError" {
                        log::info!("Save file dialog cancelled by user");
                    } else {
                        log::warn!("showSaveFilePicker refused ({err_name}); downloading instead");
                        fallback(&bytes_vec);
                    }
                }
            }
        });
        return Ok(());
    }

    // Fallback for browsers without showSaveFilePicker (e.g. Firefox, Safari):
    trigger_anchor_download(&window, name, bytes)
}

async fn write_file_handle(handle: &JsValue, bytes: &[u8]) -> Result<(), String> {
    let js = |e: wasm_bindgen::JsValue| format!("{e:?}");
    let create_fn: js_sys::Function = js_sys::Reflect::get(handle, &JsValue::from_str("createWritable"))
        .map_err(js)?
        .dyn_into()
        .map_err(|_| "createWritable is not a function".to_string())?;
    let stream_prom: js_sys::Promise = create_fn.call0(handle).map_err(js)?.dyn_into().map_err(|_| "not a promise".to_string())?;
    let stream = wasm_bindgen_futures::JsFuture::from(stream_prom).await.map_err(js)?;

    let write_fn: js_sys::Function =
        js_sys::Reflect::get(&stream, &JsValue::from_str("write")).map_err(js)?.dyn_into().map_err(|_| "write is not a function".to_string())?;
    let uint8 = js_sys::Uint8Array::from(bytes);
    let write_prom: js_sys::Promise = write_fn.call1(&stream, &uint8).map_err(js)?.dyn_into().map_err(|_| "not a promise".to_string())?;
    wasm_bindgen_futures::JsFuture::from(write_prom).await.map_err(js)?;

    let close_fn: js_sys::Function =
        js_sys::Reflect::get(&stream, &JsValue::from_str("close")).map_err(js)?.dyn_into().map_err(|_| "close is not a function".to_string())?;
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
    let revoke = wasm_bindgen::closure::Closure::once_into_js(move || {
        web_sys::Url::revoke_object_url(&url).ok();
    });
    window.set_timeout_with_callback_and_timeout_and_arguments_0(revoke.unchecked_ref(), 10_000).map_err(js)?;
    Ok(())
}

/// A double-click on a cell that GridCraft's own timer missed (a slow touchpad double-tap) still
/// starts editing it: the browser reports its `dblclick` (index.html), which follows the
/// computer's double-click speed. The first click has already selected the cell.
fn browser_double_click(app: &mut SheetApp, ctx: &egui::Context) {
    let Some(w) = web_sys::window() else { return };
    let v = js_sys::Reflect::get(&w, &"__ssDbl".into()).unwrap_or(JsValue::NULL);
    if v.is_null() || v.is_undefined() {
        return;
    }
    let _ = js_sys::Reflect::set(&w, &"__ssDbl".into(), &JsValue::NULL);
    let arr = js_sys::Array::from(&v);
    let (Some(x), Some(y)) = (arr.get(0).as_f64(), arr.get(1).as_f64()) else { return };
    let p = egui::pos2(x as f32, y as f32) / ctx.zoom_factor();
    let on_grid = app.grid.cells_rect.is_some_and(|r| r.contains(p)) && ctx.layer_id_at(p).is_none_or(|l| l.order == egui::Order::Background);
    if on_grid && app.editor.is_none() && app.dialog.is_none() && app.selected_object.is_none() && app.grid.list_picker.is_none() {
        app.begin_edit(None, false);
        ctx.request_repaint();
    }
}

/// For Alt (without Ctrl) the browser layer sends the typed character before the key press, so
/// the grid started editing with "5" or "%" and Alt+Shift+5 (strikethrough) never ran (to-do row
/// 67). The character right before an Alt shortcut key is dropped. AltGr typing (é, €) is left
/// alone: browsers report it with Ctrl+Alt or as AltGraph, not as Alt alone.
fn drop_alt_text(raw: &mut egui::RawInput) {
    let mut i = 1;
    while i < raw.events.len() {
        let alt_key = matches!(&raw.events[i], egui::Event::Key { pressed: true, modifiers: m, .. } if m.alt && !m.ctrl && !m.command);
        if alt_key && matches!(raw.events[i - 1], egui::Event::Text(_)) {
            raw.events.remove(i - 1);
        } else {
            i += 1;
        }
    }
}

/// `window.__ssWake()` asks for a frame at once. index.html calls it after counting something the
/// app reads each frame (the mouse's back and forward buttons, the sign-up link): a synthetic
/// window event doesn't wake eframe, so those waited for the next timed repaint, up to a second
/// (to-do row 81: Back was sometimes slow, sometimes quick).
fn install_wake(ctx: &egui::Context) {
    let ctx = ctx.clone();
    let wake = wasm_bindgen::closure::Closure::<dyn Fn()>::new(move || ctx.request_repaint());
    if let Some(w) = web_sys::window() {
        let _ = js_sys::Reflect::set(&w, &"__ssWake".into(), wake.as_ref());
    }
    // Lives as long as the page.
    wake.forget();
}

/// The browser tab's title and icon: the open file's name only (no ".xlsx", no "Starbase Sheets") with
/// the StarSheets icon, as Google Sheets' tab shows the file's name; "Starbase Drive" with the
/// Starbase Drive icon on the home screen. eframe's web runner ignores `ViewportCommand::Title`, so the
/// page's own `document.title` and icon links (index.html) are set here, and only when they change.
fn set_tab_title(file: Option<&str>, photos: bool, kanban: bool, notes: bool) {
    thread_local!(static SHOWN: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) });
    let title = match file {
        Some(name) => {
            let lower = name.to_ascii_lowercase();
            let stem = [".xlsx", ".xlsm", ".xls", ".csv", ".tsv", ".ods"]
                .iter()
                .find(|e| lower.ends_with(*e))
                .map_or(name, |e| &name[..name.len() - e.len()]);
            if stem.trim().is_empty() { "Untitled spreadsheet".to_string() } else { stem.to_string() }
        }
        None if photos => "Starbase Photos".to_string(),
        None if kanban => "Starbase Kanban".to_string(),
        None if notes => "Starbase Notes".to_string(),
        None => "Starbase Drive".to_string(),
    };
    let icon = crate::tabicon::tab_icon(file.is_some(), photos, kanban, notes);
    let shown = format!("{icon}\n{title}");
    SHOWN.with(|s| {
        if *s.borrow() != shown
            && let Some(doc) = web_sys::window().and_then(|w| w.document())
        {
            doc.set_title(&title);
            for (id, ext) in [("tab_icon_ico", "ico"), ("tab_icon_svg", "svg")] {
                if let Some(link) = doc.get_element_by_id(id) {
                    let _ = link.set_attribute("href", &crate::tabicon::href(icon, ext));
                }
            }
            *s.borrow_mut() = shown;
        }
    });
}
