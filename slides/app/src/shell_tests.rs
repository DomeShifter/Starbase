//! Native tests of the window (egui_kittest's accessibility tree, no GPU): our menus and toolbar
//! around DeckCraft's slides, with DeckCraft's own title bar, ribbon and status bar off.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use std::cell::RefCell;
use std::rc::Rc;

use deckcraft_engine::Session;
use deckcraft_ui_egui::{Services, SlideApp};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;

use crate::shell::{Drive, Saved, Shell};
use crate::theme::Mode;

pub(crate) struct State {
    pub(crate) app: SlideApp,
    pub(crate) shell: Shell,
}

fn app_with(services: Services) -> SlideApp {
    let mut app = SlideApp::new(Session::new(), services).with_chrome(crate::shell::chrome());
    app.run("file.new", json!({})).unwrap_or_default();
    app
}

fn harness_with(app: SlideApp, mode: Mode) -> Harness<'static, State> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
        |ui, s: &mut State| {
            s.app.logic(ui.ctx());
            s.shell.ui(&mut s.app, ui, None);
            s.app.ui(ui);
        },
        State { app, shell: Shell::new(mode) },
    );
    egui_extras::install_image_loaders(&h.ctx);
    h.run_steps(4);
    h
}

fn harness() -> Harness<'static, State> {
    harness_with(app_with(Services::default()), Mode::Light)
}

fn slides(app: &SlideApp) -> usize {
    app.session.active().map_or(0, |d| d.doc.slides.len())
}

#[test]
fn every_menu_command_exists() {
    for id in crate::shell::menu_ids() {
        assert!(id.starts_with("slides.") || deckcraft_ui_egui::ribbon::known(id), "menu command `{id}` doesn't exist in DeckCraft");
    }
}

#[test]
fn every_icon_the_window_uses_exists() {
    // The toolbar's own are in `shell/tools_tests.rs`.
    let mut missing = Vec::new();
    for name in ["add", "undo", "redo", "slideshow", "check", "arrow_right", "comment", "shapes", "text_fields", "arrow_selector_tool"] {
        if !crate::icons::has(name) {
            missing.push(name.to_string());
        }
    }
    assert!(missing.is_empty(), "icons not in icons.rs: {missing:?}");
}

#[test]
fn shape_presets_in_the_menus_exist() {
    for p in ["rect", "roundRect", "ellipse", "triangle", "rightArrow", "star5", "line"] {
        assert!(deckcraft_geom_has(p), "no shape preset `{p}`");
    }
}

fn deckcraft_geom_has(preset: &str) -> bool {
    let mut app = app_with(Services::default());
    app.session.execute("shape.insert", &json!({"preset": preset, "rect": [40, 40, 120, 80]})).is_ok()
}

#[test]
fn our_menus_replace_deckcrafts_title_bar_ribbon_and_status_bar() {
    let h = harness();
    for menu in ["File", "Edit", "View", "Insert", "Format", "Slide", "Arrange", "Help"] {
        assert!(h.query_by_label(menu).is_some(), "menu {menu}");
    }
    assert!(h.query_by_label("Slideshow").is_some(), "Slideshow button");
    assert!(!h.query_all_by_label_contains("Failed loading").any(|_| true), "every picture loads");
    assert!(h.query_by_label("New slide (Ctrl+M)").is_some(), "toolbar");
    assert!(h.query_by_label("Window title bar").is_none(), "DeckCraft's title bar is off");
    assert!(h.query_by_label("Animations").is_none(), "DeckCraft's ribbon is off");
    assert!(h.query_by_label("Zoom level").is_none(), "DeckCraft's status bar is off");
}

#[test]
fn the_toolbar_runs_deckcraft_commands() {
    let mut h = harness();
    let before = slides(&h.state().app);
    h.get_by_label("New slide (Ctrl+M)").click();
    h.run_steps(3);
    assert_eq!(slides(&h.state().app), before + 1, "New slide added one");
    h.get_by_label("Undo (Ctrl+Z)").click();
    h.run_steps(3);
    assert_eq!(slides(&h.state().app), before, "Undo took it away");
}

#[test]
fn our_commands_set_the_drawing_tool() {
    let mut h = harness();
    let s = h.state_mut();
    s.shell.command(&mut s.app, None, "slides.shape", json!({"preset": "ellipse"})).unwrap_or_default();
    assert!(matches!(&s.app.session.tool.kind, deckcraft_engine::ToolKind::Shape { preset } if preset == "ellipse"));
    s.shell.command(&mut s.app, None, "slides.textBox", json!({})).unwrap_or_default();
    assert!(matches!(s.app.session.tool.kind, deckcraft_engine::ToolKind::TextBox));
    assert!(s.shell.command(&mut s.app, None, "slides.nope", json!({})).is_err(), "unknown own command");
}

#[test]
fn light_is_the_default_and_dark_still_switches_both_halves() {
    assert_eq!(Mode::default(), Mode::Light, "light-only like Drive, Sheets and Docs");
    assert_eq!(Mode::parse("system"), Mode::Light);
    let mut h = harness();
    assert!(!h.state().app.ui.brightness.eq(&deckcraft_ui_egui::theme::Brightness::Dark), "light to start");
    {
        let s = h.state_mut();
        s.shell.command(&mut s.app, None, "slides.theme", json!({"mode": "dark"})).unwrap_or_default();
    }
    h.run_steps(3);
    assert_eq!(h.state().shell.mode, Mode::Dark);
    assert_eq!(h.state().app.ui.brightness, deckcraft_ui_egui::theme::Brightness::Dark, "DeckCraft's half is dark too");
    assert!(h.ctx.global_style().visuals.dark_mode, "egui restyled dark");
    {
        let s = h.state_mut();
        s.shell.command(&mut s.app, None, "slides.theme", json!({"mode": "light"})).unwrap_or_default();
    }
    h.run_steps(3);
    assert_eq!(h.state().app.ui.brightness, deckcraft_ui_egui::theme::Brightness::Light);
    assert!(!h.ctx.global_style().visuals.dark_mode);
}

/// Card 117: with the account's dark setting on, the title row, menus and toolbar go dark, and they
/// follow the setting when it changes while the presentation is open (as Sheets and Docs do).
#[test]
fn the_bars_follow_the_accounts_dark_setting() {
    let dark = std::rc::Rc::new(std::cell::Cell::new(false));
    let mut h = harness();
    h.state_mut().shell.appearance = Some(dark.clone());
    h.run_steps(2);
    assert_eq!(h.state().shell.mode, Mode::Light);
    dark.set(true);
    h.run_steps(3);
    assert_eq!(h.state().shell.mode, Mode::Dark, "the bars follow the setting");
    assert_eq!(h.state().shell.palette(), crate::theme::Palette::dark());
    assert!(h.ctx.global_style().visuals.dark_mode, "menus and popups draw with dark visuals");
    assert_eq!(h.state().app.ui.brightness, deckcraft_ui_egui::theme::Brightness::Dark);
    dark.set(false);
    h.run_steps(3);
    assert_eq!(h.state().shell.mode, Mode::Light);
    assert!(!h.ctx.global_style().visuals.dark_mode);
}

/// Text on every bar and menu reads at 4.5:1 or more, light and dark (shared design colours).
#[test]
fn bar_text_contrast_is_at_least_4_5() {
    use starbase_design::current::slides::{DARK, LIGHT};
    for p in [LIGHT, DARK] {
        for bg in [p.head, p.toolbar, p.menu, p.menu_hover, p.hover] {
            for fg in [p.text, p.text_dim] {
                let c = starbase_design::contrast(fg, bg);
                assert!(c >= 4.5, "{fg:06x} on {bg:06x} is {c:.2}:1");
            }
        }
    }
}

#[test]
fn download_hands_over_a_pptx() {
    let got: Rc<RefCell<Vec<(String, Vec<u8>)>>> = Rc::default();
    let keep = got.clone();
    let services = Services {
        download: Some(Box::new(move |name: &str, bytes: &[u8]| keep.borrow_mut().push((name.to_string(), bytes.to_vec())))),
        ..Default::default()
    };
    let mut h = harness_with(app_with(services), Mode::Light);
    let s = h.state_mut();
    let r = s.shell.command(&mut s.app, None, "slides.download", json!({"format": "pptx"}));
    assert!(r.is_ok(), "{r:?}");
    let got = got.borrow();
    assert_eq!(got.len(), 1);
    assert!(got[0].0.ends_with(".pptx"), "{}", got[0].0);
    assert!(got[0].1.starts_with(b"PK"), "a zip package");
}

/// A pretend server link, to see the title row and what a viewer may do.
pub(crate) struct FakeDrive {
    pub(crate) view_only: bool,
    /// Card 303: the drive reason and the not-saved line a demotion brings.
    reason: Option<String>,
    lost: Option<String>,
    pub(crate) moving: bool,
    /// The Drive picker was asked for.
    asked: std::cell::Cell<bool>,
    /// A picture "chosen" in it, waiting for the shell.
    picked: RefCell<Option<(String, Vec<u8>)>>,
    /// What the New popup asked to make (card 293 S9), and the answer the fake gives back.
    created: RefCell<Vec<starbase_design::ui::new_dialog::NewAsk>>,
    answer: RefCell<Option<Result<(String, String, bool), String>>>,
    /// A window with one box, as Share and the picture picker are in the browser (theirs is built for it alone).
    pub(crate) window: RefCell<Option<String>>,
    /// How often Version history was opened.
    pub(crate) histories: std::cell::Cell<u32>,
    /// Its panel is open.
    pub(crate) panel: std::cell::Cell<bool>,
    /// The presentation is still being fetched: every change is refused.
    pub(crate) opening: std::cell::Cell<bool>,
    /// The file on the server.
    pub(crate) file: RefCell<String>,
    /// Move to bin went on (""), or why it did not.
    pub(crate) binned: RefCell<Option<String>>,
    /// The new names the file was given.
    pub(crate) renamed: RefCell<Vec<String>>,
    /// The real Version history panel, and what was done in it.
    pub(crate) history: RefCell<Option<starbase_design::ui::version_history::HistoryState>>,
    pub(crate) history_did: RefCell<Vec<starbase_design::ui::version_history::Action>>,
    /// An older version is on the page.
    pub(crate) older: std::cell::Cell<bool>,
    pub(crate) copy: CopySide,
}

/// The server's side of Make a copy: what `server.rs` keeps for it in the browser.
#[derive(Default)]
pub(crate) struct CopySide {
    pub(crate) steps: crate::make_copy::MakeCopy,
    pub(crate) saves: std::cell::Cell<starbase_design::to_bin::Saves>,
    /// How often what was typed went into a copy beside the file.
    pub(crate) beside: std::cell::Cell<u32>,
    /// The copies asked for: the file, and the number of the choice.
    pub(crate) asked: RefCell<Vec<(String, u32)>>,
    /// A copy to offer on the bar.
    pub(crate) offered: RefCell<Option<(String, String, bool)>>,
    pub(crate) tabs: RefCell<Vec<String>>,
    /// The browser blocks a tab the page opens by itself.
    pub(crate) blocked: std::cell::Cell<bool>,
}

impl FakeDrive {
    /// The server answers a copy.
    pub(crate) fn copy_answer(&self, ctx: &egui::Context, number: u32, got: Result<(u16, Vec<u8>), String>) {
        let heard = self.copy.steps.answered(number, crate::make_copy::answer(got));
        let open = |id: &str| {
            if !self.copy.blocked.get() {
                self.copy.tabs.borrow_mut().push(id.into());
            }
            !self.copy.blocked.get()
        };
        *self.copy.offered.borrow_mut() = crate::make_copy::show(ctx, heard, open);
    }

    fn copy_page<'a>(&self, id: &'a str) -> starbase_design::to_bin::Page<'a> {
        starbase_design::to_bin::Page { id, saves: self.copy.saves.get(), copies: self.copy.beside.get(), refused: 0 }
    }
}

impl Drive for FakeDrive {
    fn name(&self) -> String {
        "Quarterly plan.pptx".into()
    }
    fn saved(&self) -> Saved {
        Saved::Done
    }
    fn notice(&self) -> Option<String> {
        self.lost.clone()
    }
    fn view_only(&self) -> bool {
        self.view_only || self.moving || self.older.get()
    }
    fn view_reason(&self) -> Option<String> {
        self.reason.clone()
    }
    fn moving(&self) -> bool {
        self.moving
    }
    fn no_file(&self) -> Option<crate::waiting::NoFile> {
        self.opening.get().then_some(crate::waiting::NoFile::Opening { slow: false })
    }
    fn say_not_open(&self) {}
    fn home(&self) {}
    fn file_id(&self) -> Option<String> {
        Some(self.file.borrow().clone())
    }
    fn history(&self) {
        self.histories.set(self.histories.get() + 1);
    }
    fn move_to_bin(&self, _app: &mut SlideApp) {
        *self.binned.borrow_mut() = Some(String::new());
    }
    fn may_copy(&self) -> bool {
        let shown = if self.older.get() { crate::savequeue::Page::Older { restored: false } } else { crate::savequeue::Page::Live };
        crate::make_copy::may(shown, false, self.moving, if self.opening.get() { "" } else { "v1" })
    }
    fn make_copy(&self, _app: &mut SlideApp) {
        let id = self.file.borrow().clone();
        self.copy.steps.start(0.0, self.copy_page(&id), self.view_only);
    }
    fn copy_ui(&self, _app: &SlideApp, ctx: &egui::Context) {
        let id = self.file.borrow().clone();
        let asked = self.copy.steps.frame(ctx, self.copy_page(&id), |w| crate::shell::copy_window(ctx, w));
        self.copy.asked.borrow_mut().extend(asked);
        // The bar itself, as the page draws it, to press Open on.
        if starbase_design::ui::message_bar::current(ctx).is_some_and(|m| m.owner == starbase_design::ui::editor_new::MADE_OWNER) {
            starbase_design::ui::message_bar::show_editor(ctx);
        }
    }
    fn take_copied(&self) -> Option<(String, String, bool)> {
        self.copy.offered.borrow_mut().take()
    }
    fn open_file_tab(&self, id: &str) {
        self.copy.tabs.borrow_mut().push(id.into());
    }
    fn say_not_binned(&self, words: &str) {
        *self.binned.borrow_mut() = Some(words.into());
    }
    fn history_open(&self) -> bool {
        self.panel.get()
    }
    fn dialogs(&self, ctx: &egui::Context) {
        let mut open = self.window.borrow_mut();
        let Some(text) = open.as_mut() else { return };
        let shown = egui::Modal::new(egui::Id::unique("fake_share")).show(ctx, |ui| {
            let r = ui.add(egui::TextEdit::singleline(text));
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Add people"));
        });
        if shown.should_close() {
            *open = None;
        }
    }
    fn new_place(&self) -> Option<(String, String)> {
        Some(("ann/Home projects".into(), "ann".into()))
    }
    fn create_in_new_tab(&self, ask: starbase_design::ui::new_dialog::NewAsk) {
        self.created.borrow_mut().push(ask);
    }
    fn take_new_result(&self) -> Option<Result<(String, String, bool), String>> {
        self.answer.borrow_mut().take()
    }
    fn rename(&self, stem: &str) {
        self.renamed.borrow_mut().push(stem.into());
    }
    fn history_panel(&self, ctx: &egui::Context, look: &starbase_design::ui::Look, area: egui::Rect) -> Vec<(String, egui::Rect)> {
        use starbase_design::ui::version_history::{Mark, VersionRow, Ymd, version_history};
        let mut open = self.history.borrow_mut();
        let Some(st) = open.as_mut() else { return Vec::new() };
        let row = |v, mark| VersionRow { v, date: Ymd::new(2026, 11, 30), time: "10:00".into(), who: "Ann".into(), name: None, summary: None, mark };
        let out = version_history(ctx, look, area, &[row(9, Mark::Current), row(8, Mark::Saved), row(7, Mark::BeforeRestore)], st);
        self.history_did.borrow_mut().extend(out.actions);
        out.targets
    }
    fn pick_image(&self) {
        self.asked.set(true);
    }
    fn take_picture(&self) -> Option<(String, Vec<u8>)> {
        self.picked.borrow_mut().take()
    }
}

pub(crate) fn harness_on_server(view_only: bool) -> Harness<'static, (State, FakeDrive)> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
        |ui, (s, d): &mut (State, FakeDrive)| {
            starbase_design::header::note_root(ui);
            s.app.logic(ui.ctx());
            s.shell.ui(&mut s.app, ui, Some(&*d));
            s.app.ui(ui);
            s.shell.own_windows(&mut s.app, ui.ctx());
        },
        (
            State { app: app_with(Services::default()), shell: Shell::new(Mode::Light) },
            FakeDrive {
                view_only,
                reason: None,
                lost: None,
                moving: false,
                asked: Default::default(),
                picked: Default::default(),
                created: Default::default(),
                answer: Default::default(),
                window: Default::default(),
                histories: Default::default(),
                panel: Default::default(),
                opening: Default::default(),
                file: RefCell::new("f1".into()),
                binned: Default::default(),
                renamed: Default::default(),
                history: Default::default(),
                history_did: Default::default(),
                older: Default::default(),
                copy: Default::default(),
            },
        ),
    );
    egui_extras::install_image_loaders(&h.ctx);
    h.run_steps(4);
    h
}

#[test]
fn the_title_row_shows_the_server_name_without_pptx_and_the_save_state() {
    let h = harness_on_server(false);
    assert!(h.query_by_label("Quarterly plan").is_some(), "name without .pptx");
    assert!(h.query_by_label_contains("saved").is_some() || h.query_by_label_contains("Saved").is_some(), "the save chip says it is saved");
}

#[test]
fn a_viewer_gets_a_greyed_toolbar() {
    let h = harness_on_server(true);
    assert!(
        h.query_by_label("View only. You can read this file but not change it. Click for version history").is_some(),
        "the chip says it, and what it means"
    );
    let new_slide = h.get_by_label("New slide (Ctrl+M)");
    assert!(new_slide.accesskit_node().is_disabled(), "New slide is greyed for a viewer");
}

/// Card 177 B4: an open presentation inside a folder that is being moved shows the band under the
/// toolbar and can't be changed; when the move ends the band is gone and editing is back.
#[test]
fn a_presentation_in_a_moving_folder_shows_the_band_and_cannot_be_changed() {
    let mut h = harness_on_server(false);
    assert!(h.query_by_label("This file is being moved. Changes are paused until the move ends.").is_none(), "no band normally");
    assert!(!h.get_by_label("New slide (Ctrl+M)").accesskit_node().is_disabled());
    h.state_mut().1.moving = true;
    h.run_steps(3);
    assert!(h.query_by_label("This file is being moved. Changes are paused until the move ends.").is_some(), "the band shows");
    assert!(h.get_by_label("New slide (Ctrl+M)").accesskit_node().is_disabled(), "the toolbar is greyed");
    let (s, d) = h.state_mut();
    assert!(!s.shell.allowed(&s.app, Some(&*d), "slides.driveImage"), "nothing can be inserted");
    h.state_mut().1.moving = false;
    h.run_steps(3);
    assert!(h.query_by_label("This file is being moved. Changes are paused until the move ends.").is_none(), "the band goes");
    assert!(!h.get_by_label("New slide (Ctrl+M)").accesskit_node().is_disabled(), "editing is back");
}

/// Card 303: an editor made a Viewer while the presentation is open: it turns View only (toolbar
/// greyed) and the line about typing that was not saved shows in the title row.
#[test]
fn an_editor_made_a_viewer_while_open_goes_view_only_and_says_what_was_not_saved() {
    let mut h = harness_on_server(false);
    assert!(h.query_all_by_label_contains("View only").next().is_none(), "an editor first");
    assert!(!h.get_by_label("New slide (Ctrl+M)").accesskit_node().is_disabled());
    let d = &mut h.state_mut().1;
    d.view_only = true;
    d.reason = Some("You are a Viewer in Team".into());
    d.lost = Some(starbase_design::role_watch::NOT_SAVED.into());
    h.run_steps(3);
    assert!(h.query_by_label("View only. You are a Viewer in Team. Click for version history").is_some(), "the chip says View only, and why");
    assert!(h.get_by_label("New slide (Ctrl+M)").accesskit_node().is_disabled(), "the toolbar is greyed");
    assert!(h.query_by_label(starbase_design::role_watch::NOT_SAVED).is_some(), "the not-saved line shows");
}

#[test]
fn the_default_slide_font_is_in_the_program() {
    crate::fonts::add();
    let families = crate::fonts::families();
    assert!(families.iter().any(|f| f == "Inter"), "Inter stays bundled for existing decks: {families:?}");
    assert!(families.iter().any(|f| f == "Roboto"), "Roboto is bundled: {families:?}");
    let mut app = app_with(Services::default());
    crate::fonts::default_look(&mut app.session);
    assert!(!app.session.active().unwrap().is_dirty(), "the default font is no unsaved change");
    let f = app.session.execute("format.state", &json!({})).unwrap_or_default();
    assert_eq!(f["font"], starbase_design::DEFAULT_FONT, "a new presentation's text is the shared default");
    let more = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts/more");
    assert!(crate::fonts::MORE.iter().all(|f| more.join(f).is_file()), "every fetched face is in fonts/more");
}

#[test]
fn presenter_view_asks_for_the_presenter_window_for_one_show() {
    let mut h = harness();
    {
        let s = h.state_mut();
        s.app.ui.presenter_view = false;
        s.shell.command(&mut s.app, None, "slides.presenter", json!({})).unwrap_or_default();
        assert!(s.shell.presenter_flag().get(), "the presenter window is asked for");
        assert!(s.app.ui.presenter_view);
    }
    h.run_steps(3);
    assert!(h.state().app.show.is_some(), "the show runs");
    let _ = h.state_mut().app.run("show.end", json!({}));
    h.run_steps(3);
    assert!(h.state().app.show.is_none());
    assert!(!h.state().shell.presenter_flag().get(), "only for that show: Slideshow shows the slides alone again");
}

#[test]
fn the_text_toolbar_sets_size_and_colour_and_they_survive_a_pptx() {
    let mut h = harness();
    {
        let app = &mut h.state_mut().app;
        let id = app.run("insert.textBox", json!({"rect": [100, 50, 400, 40]})).unwrap()["id"].as_u64().unwrap();
        app.run("text.edit", json!({"id": id})).unwrap();
        app.run("text.insert", json!({"text": "Hello"})).unwrap();
        app.run("text.move", json!({"to": "start", "extend": true})).unwrap();
    }
    h.run_steps(3);
    let size = |h: &mut Harness<'static, State>| h.state_mut().app.session.execute("format.state", &json!({})).unwrap()["size"].as_f64().unwrap();
    let before = size(&mut h);
    h.get_by_label("Increase font size").click();
    h.run_steps(3);
    assert!(size(&mut h) > before, "the + button made the text bigger");
    // Fill colour, typed into the colour grid's hex field.
    h.get_by_label("Fill colour").click();
    h.run_steps(3);
    // The toolbar's shared font-size box is a text input too (card 129); the colour grid's hex field opened last.
    h.get_all_by_role(egui::accesskit::Role::TextInput).last().expect("the colour grid's hex field").click();
    h.run_steps(2);
    h.get_all_by_role(egui::accesskit::Role::TextInput).last().expect("the colour grid's hex field").type_text("FF0000");
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    let s = h.state_mut();
    let doc = s.app.session.active().unwrap().doc.clone();
    let bytes = deckcraft_engine::cmd::file::save_bytes(&doc, "pptx").unwrap();
    let mut back = Session::new();
    let p = deckcraft_engine::cmd::file::open_presentation("t.pptx", &bytes).unwrap();
    deckcraft_engine::cmd::file::add_opened(&mut back, "t.pptx", None, p);
    let shapes = format!("{:?}", back.active().unwrap().doc.slides[0].shapes);
    assert!(shapes.contains("255, g: 0") || shapes.to_uppercase().contains("FF0000"), "the red fill reopened");
}

/// A 1x1 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
    0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0xC9, 0xFE, 0x92, 0xEF, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

#[test]
fn insert_image_from_drive_opens_the_picker_and_puts_the_chosen_picture_on_the_slide() {
    let mut h = harness_on_server(false);
    {
        let (s, d) = h.state_mut();
        s.shell.command(&mut s.app, Some(&*d), "slides.driveImage", json!({})).unwrap();
        assert!(d.asked.get(), "the command opens the picker");
    }
    let before = format!("{:?}", h.state().0.app.session.active().unwrap().doc);
    *h.state().1.picked.borrow_mut() = Some(("logo.png".into(), PNG.to_vec()));
    h.run_steps(3);
    let after = format!("{:?}", h.state().0.app.session.active().unwrap().doc);
    assert_ne!(before, after, "the chosen picture was inserted: {:?}", h.state().0.app.status);
    assert!(after.contains("logo.png") || after.len() > before.len());
    // Nothing is left to insert a second time.
    assert!(h.state().1.picked.borrow().is_none());
}

#[test]
fn insert_image_from_drive_needs_the_server_and_an_editor() {
    let mut h = harness();
    let s = h.state_mut();
    assert!(s.shell.command(&mut s.app, None, "slides.driveImage", json!({})).is_err(), "no server, no Drive");
    let mut v = harness_on_server(true);
    let (s, d) = v.state_mut();
    assert!(!s.shell.allowed(&s.app, Some(&*d), "slides.driveImage"), "a viewer can't insert");
}

/// An idle window must not keep repainting: after it settles, every frame may only ask for the next
/// one at least 200 ms later (at most 5 repaints a second), e.g. a caret blink or a clock.
#[test]
fn idle_window_does_not_repaint() {
    let mut h = harness();
    h.run_steps(20);
    let mut fast = Vec::new();
    for _ in 0..20 {
        h.step();
        let delay = h.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        if delay < std::time::Duration::from_millis(200) {
            let causes: Vec<String> = h.ctx.repaint_causes().iter().map(|c| format!("{}:{} {}", c.file, c.line, c.reason)).collect();
            fast.push(format!("{delay:?} {causes:?}"));
        }
    }
    assert!(fast.is_empty(), "idle frames asked to repaint again within 200 ms: {fast:#?}");
}

#[test]
fn title_and_menus_share_one_row_above_the_toolbar() {
    let mut h = harness();
    h.run_steps(4);
    let t = crate::shell::targets(&h.ctx);
    let row = t["chrome:title-menus"].clone();
    let bar = t["chrome:toolbar"].clone();
    let menu = t["menu:View"].clone();
    assert!(row.is_array() && bar.is_array() && menu.is_array(), "{t}");
    assert!((menu[1].as_f64().unwrap() - row[1].as_f64().unwrap()).abs() < 20.0, "menus in the title row: {t}");
    assert!(bar[1].as_f64().unwrap() > row[1].as_f64().unwrap() + 20.0, "toolbar below: {t}");
}

fn compact(h: &Harness<'static, State>) -> bool {
    h.state().shell.state(&h.state().app, None)["compact"].as_bool().unwrap()
}

#[test]
fn compact_mode_hides_the_menus_and_a_second_press_brings_them_back() {
    let mut h = harness();
    let flip = |h: &mut Harness<'static, State>| {
        h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::F);
        h.run_steps(3);
    };
    assert!(!compact(&h));
    flip(&mut h);
    assert!(compact(&h), "Ctrl+Shift+F hides the menus");
    let t = crate::shell::targets(&h.ctx);
    assert!(t.get("menu:View").is_none() && t.get("chrome:toolbar").is_some(), "toolbar stays: {t}");
    flip(&mut h);
    assert!(!compact(&h));
    assert!(crate::shell::targets(&h.ctx).get("menu:View").is_some());
}

#[test]
fn a_narrow_window_moves_tool_groups_into_the_more_menu() {
    let mut h = harness();
    h.set_size(egui::vec2(700.0, 800.0));
    h.run_steps(6);
    let st = h.state().shell.state(&h.state().app, None);
    let narrow = st["toolbar"]["groupsInMoreMenu"].as_u64().unwrap();
    assert!(narrow > 1, "{st}");
    let t = crate::shell::targets(&h.ctx);
    assert!(t.get("toolbar:more").is_some(), "{t}");
    // Card 52 (A5): no one-button fold; the menus stay under the name (extra ones go into More).
    assert!(t.get("menu:Menu").is_none() && t.get("menu:File").is_some(), "menus stay in the header: {t}");
    assert!(t["menu:File"][1].as_f64().unwrap() > t["header:name"][1].as_f64().unwrap() + 15.0, "menus under the name: {t}");
    assert_eq!(st["header"]["menus"].as_u64(), Some(crate::shell::MENUS.len() as u64), "{st}");
    h.set_size(egui::vec2(1400.0, 900.0));
    h.run_steps(6);
    let st = h.state().shell.state(&h.state().app, None);
    assert!(st["toolbar"]["groupsInMoreMenu"].as_u64().unwrap() < narrow, "a wide window shows more groups: {st}");
}

/// Card 52: with the menus hidden no Slideshow rect may stay stored, or a click on
/// "Show menus" (same place) starts a show through the full-screen listener.
#[test]
fn hidden_menus_forget_slideshow_rect() {
    let ctx = egui::Context::default();
    let id = crate::shell::slideshow_rect_id();
    ctx.data_mut(|d| d.insert_temp(id, egui::Rect::from_min_size(egui::pos2(1150.0, 4.0), egui::vec2(118.0, 36.0))));
    crate::shell::forget_slideshow_rect(&ctx);
    assert!(ctx.data(|d| d.get_temp::<egui::Rect>(id)).is_none());
}

/// Card "One shared app header": the real Slides frame (signed in, on the server: Share and the
/// picture shown) puts every shared header piece where the shared header does, at 1280 and 640.
#[test]
fn every_app_gets_the_same_header() {
    for w in [1280.0, 640.0] {
        let mut h = harness_on_server(false);
        h.set_size(egui::vec2(w, 900.0));
        h.run_steps(4);
        let bad = starbase_design::header::check_app(&h.ctx, w);
        assert!(bad.is_empty(), "Slides {w}: {bad:?}");
        assert!(starbase_design::header::last_targets(&h.ctx).iter().any(|t| t.0 == "bar:share"), "Slides {w}: Share shown");
    }
}

/// A drive whose Version history panel is open and showing an older version (strip 40 px).
struct HistoryDrive(FakeDrive);

impl Drive for HistoryDrive {
    fn name(&self) -> String {
        self.0.name()
    }
    fn saved(&self) -> Saved {
        Saved::Done
    }
    fn notice(&self) -> Option<String> {
        None
    }
    fn view_only(&self) -> bool {
        true
    }
    fn home(&self) {}
    fn new_presentation(&self) {}
    fn rename(&self, _stem: &str) {}
    fn pick_image(&self) {}
    fn take_picture(&self) -> Option<(String, Vec<u8>)> {
        None
    }
    fn history_room(&self, ui: &mut egui::Ui) -> egui::Rect {
        let mut st = starbase_design::ui::version_history::HistoryState::new(starbase_design::ui::version_history::Ymd::new(2026, 11, 30));
        st.open = true;
        starbase_design::ui::version_history::reserve_room(ui, &st, 40.0)
    }
}

#[test]
fn the_slide_area_fits_beside_the_history_panel_and_under_the_strip() {
    use starbase_design::ui::version_history::panel_width;
    for w in [1280.0_f32, 640.0] {
        let mut h = Harness::builder().with_size(egui::vec2(w, 800.0)).build_ui_state(
            |ui, (s, d, left): &mut (State, HistoryDrive, egui::Rect)| {
                s.app.logic(ui.ctx());
                let top = ui.available_rect_before_wrap().top();
                s.shell.ui(&mut s.app, ui, Some(&*d));
                // What the engine gets for the slide and the thumbnail list.
                *left = ui.available_rect_before_wrap();
                assert!(left.top() >= top);
                s.app.ui(ui);
            },
            (
                State { app: app_with(Services::default()), shell: Shell::new(Mode::Light) },
                HistoryDrive(FakeDrive {
                    view_only: true,
                    reason: None,
                    lost: None,
                    moving: false,
                    asked: Default::default(),
                    picked: Default::default(),
                    created: Default::default(),
                    answer: Default::default(),
                    window: Default::default(),
                    histories: Default::default(),
                    panel: Default::default(),
                    opening: Default::default(),
                    file: RefCell::new("f1".into()),
                    binned: Default::default(),
                    renamed: Default::default(),
                    history: Default::default(),
                    history_did: Default::default(),
                    older: Default::default(),
                    copy: Default::default(),
                }),
                egui::Rect::NOTHING,
            ),
        );
        h.run_steps(4);
        let left = h.state().2;
        assert!(left.right() <= w - panel_width(w) + 0.5, "w={w}: slide area {left:?} runs under the panel");
        assert!(left.width() > 100.0 && left.height() > 100.0, "w={w}: room left {left:?}");
        let content = crate::shell::targets(&h.ctx);
        assert!(content.get("history:content").is_some(), "content target is published");
    }
}

/// Card 293 S9, test 23 (Slides): File > New opens the shared New popup saving in the open file's
/// folder with "Opens in a new tab", and the File menu has no "New from a template…".
#[test]
fn t23_slides_file_new_opens_the_popup_in_this_folder() {
    fn has_template_row(items: &[crate::shell::Item]) -> bool {
        use crate::shell::Item;
        items.iter().any(|i| match i {
            Item::Cmd(label, id, ..) => label.contains("template") || id.contains("template"),
            Item::Sub(_, inner) => has_template_row(inner),
            _ => false,
        })
    }
    assert!(!crate::shell::MENUS.iter().any(|(_, items)| has_template_row(items)), "no menu row mentions templates any more");
    let mut h = harness_on_server(false);
    {
        let (s, d) = h.state_mut();
        s.shell.command(&mut s.app, Some(&*d), "slides.new", json!({})).unwrap();
    }
    h.run_steps(6);
    h.get_by_label("New presentation");
    h.get_by_label_contains("Home projects");
    h.get_by_label("Opens in a new tab");
    h.get_by_label("Plain deck");
    h.get_by_label("Cancel").click();
    h.run_steps(6);
    assert!(h.query_by_label("Opens in a new tab").is_none(), "Cancel closes the popup");
    assert!(h.state().1.created.borrow().is_empty(), "Cancel makes nothing");
}

/// Card 293 S9 (dark): the popup draws in the dark look too, and Create asks once for the full folder.
#[test]
fn t23_slides_create_asks_once_in_the_dark_look() {
    let mut h = harness_on_server(false);
    h.state_mut().0.shell.mode = Mode::Dark;
    {
        let (s, d) = h.state_mut();
        s.shell.command(&mut s.app, Some(&*d), "slides.new", json!({})).unwrap();
    }
    h.run_steps(6);
    h.get_by_label("Create").click();
    h.run_steps(6);
    let made = h.state().1.created.borrow().clone();
    assert_eq!(made.len(), 1, "one request: {made:?}");
    assert_eq!(made[0].folder, "ann/Home projects");
    assert!(made[0].query().contains("kind=slides"), "{}", made[0].query());
}

/// Card 293 S9: a failed answer keeps the popup open with the words; a made one closes it, and with
/// the new tab blocked (spec test 30) the "Made … Open" bar shows.
#[test]
fn t30_slides_failure_stays_in_the_popup_and_a_blocked_tab_shows_the_bar() {
    let mut h = harness_on_server(false);
    {
        let (s, d) = h.state_mut();
        s.shell.command(&mut s.app, Some(&*d), "slides.new", json!({})).unwrap();
    }
    h.run_steps(6);
    h.get_by_label("Create").click();
    h.run_steps(4);
    *h.state().1.answer.borrow_mut() = Some(Err("You can only view this folder.".into()));
    h.run_steps(4);
    h.get_by_label_contains("You can only view this folder.");
    h.get_by_label("Create").click();
    h.run_steps(4);
    *h.state().1.answer.borrow_mut() = Some(Ok(("abc".into(), "Untitled presentation.pptx".into(), false)));
    h.run_steps(4);
    assert!(h.query_by_label("Opens in a new tab").is_none(), "made: the popup is gone");
    // The bar itself is drawn by the server link's dialogs (server.rs `dialogs`, which the fake does not
    // run), so the message the popup left for it is checked here, as the Docs test does.
    let said = starbase_design::ui::message_bar::current(&h.ctx).expect("the bar has a message");
    assert_eq!(said.text, "Made \u{201c}Untitled presentation\u{201d}.");
    assert_eq!(said.action.as_deref(), Some("Open"));
}

/// Card 129: Slideshow is an outlined house button and the toolbar has the shared size box
/// (the default size, 18, shows with nothing selected).
#[test]
fn slideshow_button_and_shared_size_box() {
    let h = harness();
    let b = h.get_by_label("Slideshow");
    let want = starbase_design::header::SHARE_H;
    assert!((b.rect().height() - want).abs() <= 1.0, "{want} px high like Share, got {}", b.rect().height());
    let size = h.get_by_label("Font size");
    assert_eq!(size.value().as_deref(), Some("18"), "the default size shows with nothing selected");
}

// Card 342: the toolbars read `format.state` through a cache, rebuilt only when the presentation, its
// revision or its selection changed. Each check compares the cache with a fresh engine read, so a cache
// that is never refreshed fails.

/// Adds a text box holding `text`, in edit mode with all of it selected; returns its id.
fn text_box(app: &mut deckcraft_ui_egui::SlideApp, rect: [u32; 4], text: &str) -> u64 {
    let id = app.run("insert.textBox", json!({"rect": rect})).unwrap()["id"].as_u64().unwrap();
    app.run("text.edit", json!({"id": id})).unwrap();
    app.run("text.insert", json!({"text": text})).unwrap();
    app.run("text.move", json!({"to": "start", "extend": true})).unwrap();
    id
}

/// The cached reading and the engine's own, side by side.
fn cached_and_fresh(h: &mut Harness<'static, State>) -> (serde_json::Value, serde_json::Value) {
    let s = h.state_mut();
    let cached = s.shell.fmt.state(&mut s.app);
    (cached, s.app.session.execute("format.state", &json!({})).unwrap())
}

#[test]
fn format_cache_follows_bold_undo_and_redo() {
    let mut h = harness();
    text_box(&mut h.state_mut().app, [100, 50, 400, 40], "Hello");
    h.run_steps(3);
    let (c, f) = cached_and_fresh(&mut h);
    assert_eq!(c["bold"], f["bold"]);
    let was = f["bold"].as_bool().unwrap_or(false);
    for (step, id, bold) in [("bold", "format.bold", !was), ("undo", "edit.undo", was), ("redo", "edit.redo", !was)] {
        h.state_mut().app.run(id, json!({})).unwrap();
        h.run_steps(3);
        let (c, f) = cached_and_fresh(&mut h);
        assert_eq!(f["bold"].as_bool().unwrap_or(false), bold, "{step}: the engine");
        assert_eq!(c["bold"], f["bold"], "{step}: the cache is stale: {c} vs {f}");
    }
}

#[test]
fn format_cache_follows_a_selection_change() {
    let mut h = harness();
    text_box(&mut h.state_mut().app, [100, 50, 400, 40], "Hello");
    h.run_steps(3);
    h.get_by_label("Increase font size").click();
    h.run_steps(3);
    let (c1, f1) = cached_and_fresh(&mut h);
    assert_eq!(c1["size"], f1["size"], "after the bigger text");
    // A second box (its own, smaller text) takes the selection: no revision of the first changes.
    let app = &mut h.state_mut().app;
    app.run("text.move", json!({"to": "end"})).unwrap();
    text_box(app, [100, 200, 400, 40], "Other");
    h.run_steps(3);
    let (c2, f2) = cached_and_fresh(&mut h);
    assert_ne!(f1["size"], f2["size"], "the two boxes differ in size, so the test can tell");
    assert_eq!(c2["size"], f2["size"], "the cache followed the selection: {c2} vs {f2}");
}

#[test]
fn format_cache_is_not_rebuilt_while_nothing_changes() {
    let mut h = harness();
    text_box(&mut h.state_mut().app, [100, 50, 400, 40], "Steady");
    h.run_steps(4);
    let before = h.state().shell.fmt.builds;
    h.run_steps(30);
    assert_eq!(h.state().shell.fmt.builds, before, "30 idle frames read format.state again");
    h.state_mut().app.run("format.bold", json!({})).unwrap();
    h.run_steps(3);
    assert!(h.state().shell.fmt.builds > before, "an edit is read again");
}

/// Card 342's numbers: `format.state` read every frame by both toolbars (old) against the cache (new), on a 300-slide deck.
/// The times are printed only: on a busy machine they say little. What must hold is counted: reads without a change ask the engine once at most.
#[test]
fn bench_format_reading() {
    let mut h = harness();
    for i in 0..300 {
        let app = &mut h.state_mut().app;
        app.run("slide.new", json!({})).unwrap();
        text_box(app, [100, 50, 400, 40], &format!("Slide {i} has some words in it"));
    }
    h.run_steps(3);
    let n = 200;
    let s = h.state_mut();
    let t = std::time::Instant::now();
    for _ in 0..n {
        for _ in 0..2 {
            let _ = s.app.session.execute("format.state", &json!({})).unwrap_or_default();
        }
    }
    let old = t.elapsed().as_secs_f64() * 1000.0 / f64::from(n);
    let before = s.shell.fmt.builds;
    let t = std::time::Instant::now();
    for _ in 0..n {
        for _ in 0..2 {
            let _ = s.shell.fmt.state(&mut s.app);
        }
    }
    let new = t.elapsed().as_secs_f64() * 1000.0 / f64::from(n);
    let line = format!("BENCH slides toolbars, 300 slides: old {old:.4} ms/frame, cached {new:.4} ms/frame, rebuilds {}", s.shell.fmt.builds);
    println!("{line}");
    assert!(s.shell.fmt.builds <= before + 1, "{} reads of an unchanged deck asked the engine again: {line}", n * 2);
}

/// The slide list's bar shows wherever the pointer is, once the slides don't fit, and covers no slide.
#[test]
fn the_slide_list_shows_its_scroll_bar_only_when_it_does_not_fit() {
    for mode in [Mode::Light, Mode::Dark] {
        let mut h = harness_with(app_with(Services::default()), mode);
        let bars = |h: &Harness<'static, State>| {
            let want = starbase_design::ui::scroll_handle(&h.ctx.global_style().visuals);
            let bar = |c: &egui::epaint::ClippedShape| matches!(&c.shape, egui::Shape::Rect(r) if r.fill == want && r.rect.width() == 10.0 && r.rect.height() >= 24.0 && r.rect.left() < 420.0);
            h.output().shapes.iter().filter(|c| bar(c)).count()
        };
        h.hover_at(egui::pos2(900.0, 500.0));
        h.run_steps(3);
        assert_eq!(bars(&h), 0, "one slide fits");
        for _ in 0..15 {
            h.state_mut().app.run("slide.new", json!({})).unwrap();
        }
        h.run_steps(4);
        assert_eq!(slides(&h.state().app), 16);
        assert_eq!(bars(&h), 1, "sixteen don't");
    }
}

#[path = "pointer_tests.rs"]
mod pointer_tests;

/// Card 648: a double press of Print is known by its pages, so the same slides give the same ones.
#[test]
fn the_same_slides_print_as_the_same_pages() {
    let mut session = Session::new();
    session.execute("file.new", &json!({})).unwrap();
    let doc = &session.active().unwrap().doc;
    let pages = || starbase_design::browser_print::pages(&deckcraft_engine::cmd::file::save_bytes(doc, "pdf").unwrap());
    let first = pages();
    std::thread::sleep(std::time::Duration::from_millis(1_100));
    assert_eq!(first, pages());
}
