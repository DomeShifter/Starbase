//! The Google Slides-style window around DeckCraft's slides: a title row with the menu bar and
//! the Slideshow button, and a one-row toolbar. DeckCraft's own title bar, ribbon and status bar
//! are switched off (`HostChrome`, fork change "Starbase Slides 0001"); every item here runs a
//! DeckCraft command by id (`SlideApp::run`), opens one of its dialogs (`app.dialog`), or is one of
//! our own `slides.*` commands ([`Shell::own`]). DeckCraft's keyboard shortcuts keep working.

use std::cell::Cell;
use std::rc::Rc;

use deckcraft_ui_egui::{SlideApp, ViewMode};
use egui::{Align, Button, Color32, Layout, RichText, Stroke, Ui, vec2};
use serde_json::{Value, json};
use starbase_design::current::text::BODY;
use starbase_design::menus;
use starbase_design::ui::{menu_row_button, menu_sub_button, menu_words};

use crate::icons;
use crate::theme::{Mode, Palette};
use crate::waiting::{NOT_OPEN, NoFile, works_without};

/// What the title row says about saving.
// Saving and Failed come from the server link, which only the browser build has.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Saved {
    #[default]
    Nothing,
    Saving,
    Done,
    Failed(String),
}

/// Where the presentation lives, seen from the window: the Starbase server (`server::Link`, in
/// the browser), or a file on this computer or a connected server (`localfile::Link`, the
/// desktop program, which also has Open, Open recent and Connect).
pub trait Drive {
    /// Card 310: the folder icon follows the open file (its place on the server, or its folder on
    /// this computer); a move the server made comes back to the file code here.
    fn follow_place(&self, _ctx: &egui::Context) {}
    /// The file's name on the server ("Plan.pptx"); empty until it is known.
    fn name(&self) -> String;
    fn saved(&self) -> Saved;
    /// A message from the last little while, for the title row.
    fn notice(&self) -> Option<String>;
    /// The signed-in person may only look at this presentation.
    fn view_only(&self) -> bool;
    /// Card 429: the slides on the page are not the file, which is being read or can't be opened.
    fn no_file(&self) -> Option<NoFile> {
        None
    }
    /// "Try again" on the page of a presentation that isn't open (card 647).
    fn read_again(&self) {}
    /// Something was typed or asked for then: said, as it goes nowhere.
    fn say_not_open(&self) {}
    /// Card 303: why it is read-only, inside a shared drive ("You are a Viewer in Team").
    fn view_reason(&self) -> Option<String> {
        None
    }
    /// Card 177 B4: this presentation's folder is being moved: the band shows under the toolbar and
    /// `view_only` is true until the move ends.
    fn moving(&self) -> bool {
        false
    }
    /// The signed-in person may change this presentation (editor or owner): only they may share.
    fn can_change(&self) -> bool {
        !self.view_only()
    }
    /// The Starbase home screen (Drive), at this presentation's folder.
    fn home(&self);
    /// File › New presentation on the desktop: a new window (its own New; card 293 AR #11).
    fn new_presentation(&self) {}
    /// File › New presentation in the browser (card 293 S9): the New popup's place, (this
    /// presentation's folder, the signed-in person's own folder); `None` on the desktop. Also starts
    /// fetching the folder listing the popup needs.
    fn new_place(&self) -> Option<(String, String)> {
        None
    }
    /// The folders and files (folder, name) the popup's Save in and name check use.
    fn new_listing(&self) -> (Vec<String>, Vec<(String, String)>) {
        (Vec::new(), Vec::new())
    }
    /// Create pressed in the popup: open the blank tab on the click, make the file, point the tab at it.
    fn create_in_new_tab(&self, _ask: starbase_design::ui::new_dialog::NewAsk) {}
    /// The server's answer to [`Drive::create_in_new_tab`], once: (id, name, a tab was opened) or the words.
    fn take_new_result(&self) -> Option<Result<(String, String, bool), String>> {
        None
    }
    /// The "Made … Open" bar's Open: the file in a new tab.
    fn open_file_tab(&self, _id: &str) {}
    fn rename(&self, stem: &str);
    /// What the title row says once saved.
    fn saved_text(&self) -> String {
        "Saved to Starbase".into()
    }
    /// The desktop program: File has Open…, Open recent and Connect to a server.
    fn desktop(&self) -> bool {
        false
    }
    /// File › Open recent (desktop), newest first.
    fn recent(&self) -> Vec<std::path::PathBuf> {
        Vec::new()
    }
    /// Opens a file (File › Open recent).
    fn open_path(&self, _path: std::path::PathBuf) {}
    /// The server this computer is connected to (desktop), as File shows it.
    fn server(&self) -> Option<String> {
        None
    }
    /// File › Connect to a server… (`true`) or Disconnect (`false`).
    fn ask_connect(&self, _connect: bool) {}
    /// Who is signed in (name, username, avatar colour), once the server has said so; None on the desktop.
    fn me(&self) -> Option<(String, String, String)> {
        None
    }
    /// The file's id on the server (None until it is saved there, and on the desktop).
    fn file_id(&self) -> Option<String> {
        None
    }
    /// Opens the Share dialog.
    fn share(&self) {}
    /// Opens the Version history dialog.
    fn history(&self) {}
    /// The Version history dialog is open (for the test hook).
    fn history_open(&self) -> bool {
        false
    }
    /// Draws the Version history panel (card 151) over `area`; returns its test targets.
    fn history_panel(&self, _ctx: &egui::Context, _look: &starbase_design::ui::Look, _area: egui::Rect) -> Vec<(String, egui::Rect)> {
        Vec::new()
    }
    /// Reserves room in `ui` for the Version history panel and read-only strip, before the
    /// slide engine draws (so the slide re-fits beside them); returns the slide's area.
    fn history_room(&self, ui: &mut Ui) -> egui::Rect {
        ui.available_rect_before_wrap()
    }
    /// The Version history panel's state as JSON, for the test hook.
    fn history_snapshot(&self) -> String {
        "null".into()
    }
    /// The share notice's state as JSON, for the test hook (card 355 S6b).
    fn notice_snapshot(&self) -> String {
        "null".into()
    }
    /// Draws the Share and Version history dialogs when open (every frame).
    fn dialogs(&self, _ctx: &egui::Context) {}
    /// Insert › Image › From Drive: opens the picker of the person's Drive pictures.
    fn pick_image(&self) {}
    /// The picture chosen in that picker since the last call (file name, bytes), once.
    fn take_picture(&self) -> Option<(String, Vec<u8>)> {
        None
    }
    /// Whether the Drive picture picker is open.
    fn picking(&self) -> bool {
        false
    }
}

/// A menu entry: a command (label, id, params as JSON text, shortcut shown), a sub-menu, a line,
/// an on/off setting with a tick (label, id, params, shortcut shown, what it reads: [`is_on`]), or the theme
/// list (filled from DeckCraft's `design.themes`).
pub enum Item {
    Cmd(&'static str, &'static str, &'static str, &'static str),
    Sub(&'static str, &'static [Item]),
    Sep,
    Check(&'static str, &'static str, &'static str, &'static str, &'static str),
    Themes,
    /// The desktop program's Open recent and Connect entries (nothing in the browser).
    Desktop,
}
use Item::{Check, Cmd, Desktop, Sep, Sub, Themes};

const NO: &str = "{}";

/// The menu bar. Ids starting `slides.` are ours ([`Shell::own`]); the rest are DeckCraft's.
pub const MENUS: &[(&str, &[Item])] = &[
    (
        "File",
        &[
            Cmd("New presentation", "slides.new", NO, ""),
            Cmd(menus::OPEN.name, "slides.home", NO, menus::OPEN.keys),
            Desktop,
            Sep,
            Cmd(menus::SHARE.name, "slides.share", NO, menus::SHARE.keys),
            Sub(
                menus::DOWNLOAD.name,
                &[
                    Cmd("Microsoft PowerPoint (.pptx)", "slides.download", r#"{"format":"pptx"}"#, ""),
                    Cmd("PDF document (.pdf)", "slides.download", r#"{"format":"pdf"}"#, ""),
                    Cmd("Plain text outline (.txt)", "slides.download", r#"{"format":"outline"}"#, ""),
                ],
            ),
            Cmd("Export…", "app.exportDialog", NO, ""),
            Cmd(menus::RENAME.name, "slides.rename", NO, menus::RENAME.keys),
            Sep,
            Cmd(menus::HISTORY.name, "slides.history", NO, menus::HISTORY.keys),
            Sep,
            Cmd("Page setup", "app.dialog", r#"{"id":"slideSize"}"#, ""),
            Cmd("Slide numbers, date and footer", "app.dialog", r#"{"id":"headerFooter"}"#, ""),
            Cmd(menus::PRINT.name, "slides.print", NO, menus::PRINT.keys),
        ],
    ),
    (
        "Edit",
        &[
            Cmd(menus::UNDO.name, "edit.undo", NO, menus::UNDO.keys),
            Cmd(menus::REDO.name, "edit.redo", NO, menus::REDO.keys),
            Sep,
            Cmd(menus::CUT.name, "edit.cut", NO, menus::CUT.keys),
            Cmd(menus::COPY.name, "edit.copy", NO, menus::COPY.keys),
            Cmd(menus::PASTE.name, "edit.paste", NO, menus::PASTE.keys),
            Cmd(menus::PASTE_PLAIN.name, "edit.pasteText", NO, menus::PASTE_PLAIN.keys),
            Sep,
            Cmd(menus::SELECT_ALL.name, "edit.selectAll", NO, menus::SELECT_ALL.keys),
            Cmd("Delete", "edit.delete", NO, ""),
            Cmd("Duplicate", "edit.duplicate", NO, "Ctrl+D"),
            Sep,
            Cmd(menus::FIND_REPLACE.name, "app.replace", NO, menus::FIND_REPLACE.keys),
        ],
    ),
    (
        "View",
        &[
            Cmd("Slideshow", "show.fromStart", NO, "Ctrl+Shift+Enter"),
            Cmd("Presenter view", "slides.presenter", NO, ""),
            Sep,
            Check("Normal", "view.normal", NO, "", "normal"),
            Check("Grid view", "view.sorter", NO, "", "sorter"),
            Sep,
            Check("Speaker notes", "view.notes", NO, "", "notes"),
            Check("Comments", "view.pane", r#"{"pane":"comments","toggle":true}"#, "", "comments"),
            Check("Guides", "view.guides", NO, "", "guides"),
            Check(menus::SHOW_RULER.name, "view.ruler", NO, menus::SHOW_RULER.keys, "ruler"),
            Sep,
            Cmd(menus::ZOOM_IN.name, "view.zoomIn", NO, menus::ZOOM_IN.keys),
            Cmd(menus::ZOOM_OUT.name, "view.zoomOut", NO, menus::ZOOM_OUT.keys),
            Cmd("Fit", "view.fit", NO, ""),
            Sep,
            Check(menus::SHOW_MENUS.name, "slides.compact", NO, menus::SHOW_MENUS.keys, "menus"),
            Cmd(menus::FULL_SCREEN.name, "slides.fullscreen", NO, menus::FULL_SCREEN.keys),
        ],
    ),
    (
        "Insert",
        &[
            Sub(menus::IMAGE.name, &[Cmd("Upload from computer", "app.insertPictureDialog", NO, ""), Cmd("From Drive", "slides.driveImage", NO, "")]),
            Cmd(menus::TABLE.name, "app.dialog", r#"{"id":"table"}"#, menus::TABLE.keys),
            Cmd(menus::CHART.name, "app.dialog", r#"{"id":"chartData"}"#, menus::CHART.keys),
            Cmd("Text box", "slides.textBox", NO, ""),
            Sub(
                "Shape",
                &[
                    Cmd("Rectangle", "slides.shape", r#"{"preset":"rect"}"#, ""),
                    Cmd("Rounded rectangle", "slides.shape", r#"{"preset":"roundRect"}"#, ""),
                    Cmd("Oval", "slides.shape", r#"{"preset":"ellipse"}"#, ""),
                    Cmd("Triangle", "slides.shape", r#"{"preset":"triangle"}"#, ""),
                    Cmd("Arrow", "slides.shape", r#"{"preset":"rightArrow"}"#, ""),
                    Cmd("Star", "slides.shape", r#"{"preset":"star5"}"#, ""),
                    Cmd("Line", "slides.shape", r#"{"preset":"line"}"#, ""),
                ],
            ),
            Cmd("Diagram", "app.dialog", r#"{"id":"smartart"}"#, ""),
            Sep,
            Cmd("Audio", "app.insertAudioDialog", NO, ""),
            Cmd("Video", "app.insertVideoDialog", NO, ""),
            Sep,
            Cmd(menus::LINK.name, "app.dialog", r#"{"id":"hyperlink"}"#, menus::LINK.keys),
            Cmd(menus::COMMENT.name, "app.dialog", r#"{"id":"comment"}"#, menus::COMMENT.keys),
            Cmd(menus::SPECIAL_CHARACTERS.name, "app.dialog", r#"{"id":"symbol"}"#, menus::SPECIAL_CHARACTERS.keys),
            Sep,
            Cmd("New slide", "slide.new", NO, "Ctrl+M"),
            Cmd("Slide numbers", "app.dialog", r#"{"id":"headerFooter"}"#, ""),
        ],
    ),
    (
        "Format",
        &[
            Sub(
                menus::TEXT.name,
                &[
                    Cmd(menus::BOLD.name, "format.bold", NO, menus::BOLD.keys),
                    Cmd(menus::ITALIC.name, "format.italic", NO, menus::ITALIC.keys),
                    Cmd(menus::UNDERLINE.name, "format.underline", NO, menus::UNDERLINE.keys),
                    Cmd(menus::STRIKETHROUGH.name, "format.strikethrough", NO, menus::STRIKETHROUGH.keys),
                    Cmd(menus::SUPERSCRIPT.name, "format.superscript", NO, ""),
                    Cmd(menus::SUBSCRIPT.name, "format.subscript", NO, ""),
                    Sep,
                    Cmd("Increase font size", "format.grow", NO, "Ctrl+Shift+."),
                    Cmd("Decrease font size", "format.shrink", NO, "Ctrl+Shift+,"),
                ],
            ),
            Sub(
                menus::ALIGN.name,
                &[
                    Cmd(menus::LEFT.name, "format.alignLeft", NO, menus::LEFT.keys),
                    Cmd(menus::CENTRE.name, "format.alignCenter", NO, menus::CENTRE.keys),
                    Cmd(menus::RIGHT.name, "format.alignRight", NO, menus::RIGHT.keys),
                    Cmd(menus::JUSTIFIED.name, "format.justify", NO, menus::JUSTIFIED.keys),
                    Sep,
                    Cmd(menus::INDENT_MORE.name, "format.indent", NO, ""),
                    Cmd(menus::INDENT_LESS.name, "format.outdent", NO, ""),
                ],
            ),
            Cmd(menus::LINE_SPACING.name, "app.dialog", r#"{"id":"paragraph"}"#, menus::LINE_SPACING.keys),
            Sub(
                menus::LISTS.name,
                &[
                    Cmd(menus::BULLETS.name, "format.bullets", NO, menus::BULLETS.keys),
                    Cmd(menus::NUMBERS.name, "format.numbering", NO, menus::NUMBERS.keys),
                    Cmd("List options", "app.dialog", r#"{"id":"bullets"}"#, ""),
                ],
            ),
            Sep,
            Cmd("Font…", "app.dialog", r#"{"id":"font"}"#, ""),
            Cmd("Size and position", "app.dialog", r#"{"id":"sizePosition"}"#, ""),
            Cmd("Alt text", "app.dialog", r#"{"id":"altText"}"#, ""),
            Sep,
            Cmd(menus::CLEAR_FORMATTING.name, "format.clear", NO, "Ctrl+Space"),
        ],
    ),
    (
        "Slide",
        &[
            Cmd("New slide", "slide.new", NO, "Ctrl+M"),
            Cmd("Duplicate slide", "slide.duplicate", NO, ""),
            Cmd("Delete slide", "slide.delete", NO, ""),
            Check("Skip slide", "slide.hide", NO, "", "hidden"),
            Sep,
            Sub(
                "Apply layout",
                &[
                    Cmd("Title slide", "slide.layout", r#"{"layout":"title"}"#, ""),
                    Cmd("Title and body", "slide.layout", r#"{"layout":"titleAndContent"}"#, ""),
                    Cmd("Section header", "slide.layout", r#"{"layout":"sectionHeader"}"#, ""),
                    Cmd("Title and two columns", "slide.layout", r#"{"layout":"twoContent"}"#, ""),
                    Cmd("Comparison", "slide.layout", r#"{"layout":"comparison"}"#, ""),
                    Cmd("Title only", "slide.layout", r#"{"layout":"titleOnly"}"#, ""),
                    Cmd("Caption", "slide.layout", r#"{"layout":"contentWithCaption"}"#, ""),
                    Cmd("Blank", "slide.layout", r#"{"layout":"blank"}"#, ""),
                ],
            ),
            Sub(
                "Transition",
                &[
                    Cmd("None", "transition.set", r#"{"kind":"none"}"#, ""),
                    Cmd("Fade", "transition.set", r#"{"kind":"fade"}"#, ""),
                    Cmd("Push", "transition.set", r#"{"kind":"push"}"#, ""),
                    Cmd("Wipe", "transition.set", r#"{"kind":"wipe"}"#, ""),
                    Cmd("Cover", "transition.set", r#"{"kind":"cover"}"#, ""),
                    Cmd("Morph", "transition.set", r#"{"kind":"morph"}"#, ""),
                    Sep,
                    Cmd("Apply to all slides", "transition.applyAll", NO, ""),
                ],
            ),
            Sub("Change theme", &[Themes]),
            Cmd("Edit theme", "view.slideMaster", NO, ""),
            Sep,
            Cmd("Next slide", "slide.next", NO, "Page Down"),
            Cmd("Previous slide", "slide.previous", NO, "Page Up"),
        ],
    ),
    (
        "Arrange",
        &[
            Sub(
                "Order",
                &[
                    Cmd("Bring to front", "arrange.bringToFront", NO, "Ctrl+Shift+↑"),
                    Cmd("Bring forward", "arrange.bringForward", NO, "Ctrl+↑"),
                    Cmd("Send backward", "arrange.sendBackward", NO, "Ctrl+↓"),
                    Cmd("Send to back", "arrange.sendToBack", NO, "Ctrl+Shift+↓"),
                ],
            ),
            Sub(
                "Align",
                &[
                    Cmd("Left", "arrange.align", r#"{"edge":"left"}"#, ""),
                    Cmd("Centre", "arrange.align", r#"{"edge":"center"}"#, ""),
                    Cmd("Right", "arrange.align", r#"{"edge":"right"}"#, ""),
                    Sep,
                    Cmd("Top", "arrange.align", r#"{"edge":"top"}"#, ""),
                    Cmd("Middle", "arrange.align", r#"{"edge":"middle"}"#, ""),
                    Cmd("Bottom", "arrange.align", r#"{"edge":"bottom"}"#, ""),
                ],
            ),
            Sub(
                "Distribute",
                &[
                    Cmd("Horizontally", "arrange.distribute", r#"{"dir":"horizontal"}"#, ""),
                    Cmd("Vertically", "arrange.distribute", r#"{"dir":"vertical"}"#, ""),
                ],
            ),
            Sub(
                "Rotate",
                &[
                    Cmd("Rotate clockwise 90°", "arrange.rotateRight", NO, ""),
                    Cmd("Rotate anticlockwise 90°", "arrange.rotateLeft", NO, ""),
                    Cmd("Flip horizontally", "arrange.flipHorizontal", NO, ""),
                    Cmd("Flip vertically", "arrange.flipVertical", NO, ""),
                ],
            ),
            Sep,
            Cmd("Group", "arrange.group", NO, "Ctrl+G"),
            Cmd("Ungroup", "arrange.ungroup", NO, "Ctrl+Shift+G"),
        ],
    ),
    (
        "Help",
        &[
            Cmd(menus::SEARCH.name, "app.palette", NO, menus::SEARCH.keys),
            Cmd(menus::SHORTCUTS.name, "slides.shortcuts", NO, menus::SHORTCUTS.keys),
            Sep,
            Cmd(menus::ABOUT.name, "slides.about", NO, menus::ABOUT.keys),
        ],
    ),
];

/// What `format.state` reads: which presentation, its revision (every edit, undo and redo bumps it) and the selection.
#[derive(PartialEq)]
struct FormatKey {
    uid: u64,
    revision: u64,
    selection: deckcraft_engine::Selection,
}

/// The toolbars' reading of the selection's formatting (card 342: it was a JSON round trip per toolbar per frame).
#[derive(Default)]
pub(crate) struct FormatCache {
    key: Option<FormatKey>,
    state: serde_json::Value,
    /// How many times it was read from the engine (tests read it).
    pub(crate) builds: u32,
}

impl FormatCache {
    pub(crate) fn state(&mut self, app: &mut SlideApp) -> serde_json::Value {
        let key = app.session.active().map(|d| FormatKey { uid: d.uid, revision: d.revision, selection: d.selection.clone() });
        if key.is_none() || self.key != key {
            self.state = app.session.execute("format.state", &json!({})).unwrap_or_default();
            self.builds += 1;
            // Read again after the call: a read that bumped the revision would be repeated every frame.
            self.key = app.session.active().map(|d| FormatKey { uid: d.uid, revision: d.revision, selection: d.selection.clone() });
        }
        self.state.clone()
    }
}

/// Our window's own state.
#[derive(Default)]
pub struct Shell {
    pub mode: Mode,
    /// `format.state` for the toolbars, read again only when the document or its selection changed (card 342).
    pub(crate) fmt: FormatCache,
    /// The account's light/dark choice as the browser holds it; when set, `mode` follows it every
    /// frame, so flipping Settings › Appearance › Dark restyles an open presentation (card 117).
    pub appearance: Option<Rc<Cell<bool>>>,
    /// File › New presentation (card 293 S9): the shared New popup, while it is open.
    new_popup: Option<starbase_design::ui::editor_new::EditorNew>,
    /// The file the "Made … Open" bar offers (the browser blocked its tab).
    made_id: Option<String>,
    /// Alt+/ was taken out of the raw input (see [`Self::help_keys`]): open the menu search.
    pub search_key: bool,
    /// Ctrl+/ was: open the Keyboard shortcuts window.
    shortcuts_key: bool,
    /// Ctrl+Alt+Shift+H was pressed: Version history.
    history_key: bool,
    /// Help › Keyboard shortcuts, the window every app shares.
    pub(crate) shortcuts: starbase_design::ui::ShortcutsWindow,
    /// An Esc for that window, kept from DeckCraft.
    shortcuts_esc: bool,
    /// What was typed after one of these keys in the same frame: it comes in the next one.
    pub(crate) typed_after: Vec<egui::Event>,
    /// The window in which a comment is written (card 645).
    pub(crate) comment: crate::comment_window::CommentWindow,
    /// Keeps the keys from the slides while a window of ours lies over them.
    under: crate::under_window::UnderWindow,
    /// Nothing may be changed now (a viewer, a file that is moving): the keys of `menu_keys` rest.
    keys_rest: bool,
    /// The menu search itself, the box every app shares.
    search: starbase_cmdsearch::Palette,
    /// Help › About Starbase was chosen: the window opens this frame.
    about: bool,
    /// The rename box's text while renaming.
    renaming: Option<String>,
    /// The top bar's save state and its word, for the test hook (card #51).
    bar: Option<(&'static str, &'static str)>,
    /// Card 52: the header's state for the test hook: (chip words, menus shown, menus in all, gap).
    header: Option<(String, usize, usize, f32)>,
    /// DeckCraft's built-in themes, read once (`design.themes`).
    themes: Option<Vec<String>>,
    /// View › Presenter view asked for this show's presenter window: the browser build's
    /// `Services::displays` reads it (without it, DeckCraft opens that window only on a second
    /// screen, as Google Slides' Slideshow shows just the slides).
    presenter: Rc<Cell<bool>>,
    /// A show has been seen since [`Self::presenter`] was set (it is cleared when that show ends).
    presenting: bool,
    /// Compact mode: the name and menus row hidden, only the toolbar shown (Ctrl+Shift+F), kept
    /// per browser under the shared key `starbase.compact.slides`.
    compact: bool,
    /// The remembered compact flag has been read.
    compact_loaded: bool,
    /// Toolbar groups last frame: (in the bar, in the "..." menu), for the test hook.
    tools_split: (usize, usize),
}

/// The app name in the shared compact-mode key (`starbase.compact.slides`).
const COMPACT_APP: &str = "slides";
/// Room kept at the toolbar's right end for the compact-mode arrow.
const ARROW_ROOM: f32 = 40.0;
/// Room kept in compact mode for the labelled "Show menus" control (40 px clipped it off the bar).
const SHOW_MENUS_ROOM: f32 = 120.0;

/// Where the Slideshow button was drawn last (egui points, which are CSS pixels), in egui's
/// temporary data: the browser build asks for full screen when a click lands there (`fullscreen`).
/// Drops the stored Slideshow button rect (the menus are hidden, so there is no button).
pub fn forget_slideshow_rect(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<egui::Rect>(slideshow_rect_id()));
}

pub fn slideshow_rect_id() -> egui::Id {
    egui::Id::unique("starslides_slideshow_rect")
}

/// The parts of DeckCraft's window we draw ourselves.
pub fn chrome() -> deckcraft_ui_egui::HostChrome {
    deckcraft_ui_egui::HostChrome { title_bar: false, ribbon: false, status_bar: false }
}

impl Shell {
    pub fn new(mode: Mode) -> Self {
        Shell { mode, ..Default::default() }
    }

    /// Set while View › Presenter view starts a show (see [`Shell::presenter`]).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn presenter_flag(&self) -> Rc<Cell<bool>> {
        self.presenter.clone()
    }

    /// The palette for this frame.
    pub fn palette(&self) -> Palette {
        Palette::of(self.mode.is_dark())
    }

    /// Draws the title row, menus and toolbar (nothing during a slideshow, which is full screen).
    /// Call before `SlideApp::ui`, which takes the room left.
    pub fn ui(&mut self, app: &mut SlideApp, ui: &mut Ui, drive: Option<&dyn Drive>) {
        let ctx = ui.ctx().clone();
        if let Some(dark) = &self.appearance {
            self.mode = if dark.get() { Mode::Dark } else { Mode::Light };
        }
        let pal = self.palette();
        self.keys_rest = drive.is_some_and(|d| d.view_only());
        self.own_windows(app, &ctx);
        crate::theme::sync(app, pal.dark);
        starbase_design::ui::arrow_over_words(&ctx);
        // Card 129: the selected slide in the strip is outlined in the house accent (blue), not DeckCraft's orange.
        deckcraft_ui_egui::theme::set_selection_outline(&ctx, Some(starbase_design::ui::Look::pick(pal.dark).accent));
        // The account's choice, whatever the OS prefers (egui would follow the OS otherwise).
        let want = if pal.dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light };
        if ctx.options(|o| o.theme_preference) != want {
            ctx.set_theme(want);
        }
        // Bars that show whenever something doesn't fit, as in the other apps.
        starbase_design::ui::keep_scroll_bars(&ctx);
        crate::pasteprompt::before(&ctx);
        if app.show.is_some() {
            self.presenting = self.presenter.get();
        } else if self.presenting {
            self.presenting = false;
            self.presenter.set(false);
        }
        if app.show.is_some() {
            // None of them opens over a show, nor when it ends.
            self.search_key = false;
            self.shortcuts_key = false;
            self.history_key = false;
            self.shortcuts.open = false;
            self.under = crate::under_window::UnderWindow::default();
            return;
        }
        self.under.begin(app, &ctx, self.keys_rest);
        if !self.compact_loaded {
            self.compact_loaded = true;
            self.compact = starbase_design::browser::load_compact(COMPACT_APP).unwrap_or(false);
            // F11 = View > Full screen (once; nothing off the browser).
            starbase_design::browser::install_f11();
        }
        // Card 142 slice 5b: compact mode follows the account once it is known (one for all apps).
        if let Some(on) = starbase_design::settings_view::compact_read() {
            self.compact = on;
        }
        // Alt+/ opens the menu search and Ctrl+/ the shortcuts, as in Docs and Sheets, but never on top
        // of another window.
        let covered = self.covered(app, &ctx);
        if std::mem::take(&mut self.search_key) && !covered {
            self.run(app, drive, "app.palette", json!({}));
        }
        if std::mem::take(&mut self.shortcuts_key) && !covered {
            self.run(app, drive, "slides.shortcuts", json!({}));
        }
        // The panel is there already: opening it again would throw away the name being typed for a version.
        let shown = drive.is_some_and(|d| d.history_open());
        if std::mem::take(&mut self.history_key) && !shown && !covered && !self.search.is_open() && self.allowed(app, drive, "slides.history") {
            self.run(app, drive, "slides.history", json!({}));
        }
        self.shortcuts_ui(&ctx, pal.dark);
        // Ctrl+Shift+F hides or shows the menus, as in Docs and Google Slides.
        let flip = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::F);
        let about = starbase_design::about::is_open(&ctx);
        if !about && ctx.input_mut(|i| i.consume_shortcut(&flip)) {
            self.set_compact(!self.compact);
        }
        egui::Panel::top("slides_head").frame(starbase_design::header::frame(pal.head, 6)).show(ui, |ui| {
            if !self.compact {
                self.title_and_menus(app, ui, drive, &pal);
                ui.add_space(6.0);
            } else {
                // The Slideshow button isn't drawn: forget its rect, or the browser's
                // full-screen click listener (fullscreen.rs) starts a show on "Show menus".
                forget_slideshow_rect(ui.ctx());
            }
            self.toolbar(app, ui, drive, &pal);
        });
        if let Some(d) = drive {
            d.dialogs(&ctx);
            self.new_popup_ui(&ctx, d, pal.dark);
            let look = starbase_design::ui::Look::pick(pal.dark);
            let top = ui.available_rect_before_wrap().top();
            let out = starbase_design::ui::message_bar::moving_bar(&ctx, look, d.moving(), top);
            if let Some(r) = out.bar {
                target(&ctx, "save:moving-bar", r);
            }
            let page = egui::Rect::from_min_max(egui::pos2(ctx.content_rect().left(), top), ctx.content_rect().max);
            let room = d.history_room(ui);
            target(&ctx, "history:content", room);
            for (name, rect) in d.history_panel(&ctx, look, page) {
                target(&ctx, &name, rect);
            }
            if let Some((name, bytes)) = d.take_picture() {
                let data = deckcraft_engine::cmd::base64_encode(&bytes);
                self.run(app, drive, "insert.picture", json!({"name": name, "data": data}));
            }
        }
        self.menu_search(app, &ctx, drive, &pal);
        self.comment_ui(app, &ctx, drive, pal.dark);
        if std::mem::take(&mut self.about) {
            starbase_design::about::open(&ctx);
        }
        for (name, rect) in starbase_design::about::ui(&ctx, starbase_design::ui::Look::pick(pal.dark), "../") {
            target(&ctx, &name, rect);
        }
        self.under.end(app, &ctx);
    }

    /// DeckCraft's own About (a box, and a page of its File view) and its own command list, which names
    /// that About, are never shown: ours are. Called before and after DeckCraft draws.
    pub fn own_windows(&mut self, app: &mut SlideApp, ctx: &egui::Context) {
        use deckcraft_ui_egui::backstage::Page;
        let mut about = false;
        if app.dialog.as_ref().is_some_and(|d| d.id == "about") {
            app.dialog = None;
            about = true;
        }
        if let Some(file) = app.backstage.as_mut().filter(|b| b.page == Page::About) {
            file.page = Page::Home;
            app.close_backstage();
            about = true;
        }
        if about {
            starbase_design::about::take_over(ctx);
        }
        if self.take_comment_dialog(app) {
            ctx.request_discard("our comment window instead of DeckCraft's");
        }
        if app.palette.take().is_some() {
            self.search.open(starbase_cmdsearch::Mode::Search);
            ctx.request_discard("the shared menu search instead of DeckCraft's");
        }
    }

    /// Whether a window lies over the slides (the menu search doesn't count: its own key works in it).
    fn covered(&self, app: &SlideApp, ctx: &egui::Context) -> bool {
        !self.search.is_open()
            && (app.dialog.is_some() || self.shortcuts.open || starbase_design::about::is_open(ctx) || ctx.memory(|m| m.top_modal_layer()).is_some())
    }

    /// Alt+/, Ctrl+/, Ctrl+Alt+Shift+H and the shortcuts window's Esc, in `raw_input_hook`: DeckCraft reads the keys before
    /// this window is drawn. What was typed after such a key in the same frame waits for the next frame, so
    /// it lands where that key puts the keyboard.
    pub fn help_keys(&mut self, app: &SlideApp, ctx: &egui::Context, events: &mut Vec<egui::Event>) {
        if !self.typed_after.is_empty() {
            let mut all = std::mem::take(&mut self.typed_after);
            all.append(events);
            *events = all;
        }
        let free = app.show.is_none() && !self.covered(app, ctx);
        let after = self.comment.keys(events, free, ctx.input(|i| i.time));
        if !after.is_empty() || self.comment.is_open() {
            self.typed_after = after;
            return ctx.request_repaint();
        }
        // A click in DeckCraft's Comments panel or a menu can open our comment window: what was typed after it in
        // the same frame waits until that is known.
        let release = |e: &egui::Event| matches!(e, egui::Event::PointerButton { pressed: false, .. });
        if (app.ui.pane.as_deref() == Some("comments") || egui::Popup::is_any_open(ctx))
            && app.show.is_none()
            && let Some(at) = events.iter().rposition(release)
        {
            self.typed_after = crate::comment_window::split_keys(events, at);
            ctx.request_repaint();
        }
        if app.show.is_none() && !self.keys_rest && !ctx.text_edit_focused() {
            crate::menu_keys::translate(events, app.session.active().is_some_and(|d| d.selection.text.is_some()));
        }
        let taken = if self.shortcuts.open && app.show.is_none() { take_esc(events).map(|at| (Help::Esc, at)) } else { None };
        // Over another window, and in a show, the keys do nothing.
        let taken = match take_help(events) {
            Some((which, at)) if taken.is_none() && app.show.is_none() && !self.covered(app, ctx) => Some((which, at)),
            _ => taken,
        };
        let Some((which, at)) = taken else { return };
        match which {
            Help::Search => self.search_key = true,
            Help::Shortcuts => self.shortcuts_key = true,
            Help::History => self.history_key = true,
            Help::Esc => self.shortcuts_esc = true,
        }
        let (mut typed, rest): (Vec<_>, Vec<_>) = events.split_off(at.min(events.len())).into_iter().partition(starbase_design::ui::is_typing);
        typed.append(&mut self.typed_after);
        self.typed_after = typed;
        events.extend(rest);
        ctx.request_repaint();
    }

    /// Help › Keyboard shortcuts (Ctrl+/). Drawn before the slides, which get no keys while it is open.
    fn shortcuts_ui(&mut self, ctx: &egui::Context, dark: bool) {
        if std::mem::take(&mut self.shortcuts_esc) {
            let esc = egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
            ctx.input_mut(|i| i.events.push(esc));
        }
        let look = starbase_design::ui::Look::pick(dark);
        let shown = self.shortcuts.ui(ctx, look, shortcut_groups, &|name, colour| icons::icon(name, colour));
        for (name, rect) in &shown.targets {
            target(ctx, name, *rect);
        }
    }

    /// Help › Search the menus (Alt+/): our menus' entries, then DeckCraft's other commands.
    fn menu_search(&mut self, app: &mut SlideApp, ctx: &egui::Context, drive: Option<&dyn Drive>, pal: &Palette) {
        self.search.settle(ctx);
        if !self.search.is_open() {
            return;
        }
        let all = search_entries(app);
        let commands: Vec<starbase_cmdsearch::Command> = all
            .iter()
            .enumerate()
            .map(|(i, e)| starbase_cmdsearch::Command::new(i.to_string(), e.label.clone(), e.keys).enabled(self.usable(app, drive, e.id, e.params)))
            .collect();
        let look = starbase_cmdsearch::Look { card: pal.menu, text: pal.text, dim: pal.text_dim, hover: pal.menu_hover, radius: 8 };
        let picked = self.search.ui(ctx, &look, &commands);
        for (name, x, y) in starbase_cmdsearch::targets(ctx) {
            target(ctx, &name, egui::Rect::from_center_size(egui::pos2(x, y), egui::Vec2::ZERO));
        }
        if let Some(e) = picked.and_then(|i| i.parse::<usize>().ok()).and_then(|i| all.get(i)) {
            self.run(app, drive, e.id, params(e.params));
        }
    }

    /// Other names in the list of themes (tests).
    #[cfg(test)]
    pub(crate) fn set_themes(&mut self, names: Vec<String>) {
        self.themes = Some(names);
    }

    /// Opens the New popup for a presentation, saving in `folder` (the open file's folder); `root`
    /// is the signed-in person's own folder.
    pub(crate) fn open_new(&mut self, folder: &str, root: &str) {
        use starbase_design::ui::new_dialog::NewKind;
        self.new_popup = Some(starbase_design::ui::editor_new::EditorNew::open(NewKind::Presentation, folder, root, &new_token()));
    }

    /// The file is made. If the browser blocked its tab, the "Made … Open" bar offers it (card 293, test 30).
    pub(crate) fn new_made(&mut self, ctx: &egui::Context, id: &str, name: &str, opened: bool) {
        if !opened {
            starbase_design::ui::editor_new::say_made(ctx, name);
            self.made_id = Some(id.to_string());
        }
    }

    /// The New popup, each frame while it is open; Create goes to the server link.
    fn new_popup_ui(&mut self, ctx: &egui::Context, d: &dyn Drive, dark: bool) {
        use starbase_design::ui::editor_new::{EditorListing, EditorOut};
        if starbase_design::ui::editor_new::made_open_clicked(ctx)
            && let Some(id) = self.made_id.take()
        {
            d.open_file_tab(&id);
        }
        let Some(mut n) = self.new_popup.take() else { return };
        let (folders, files) = d.new_listing();
        let l = EditorListing { folders: &folders, files: &files };
        let look = starbase_design::ui::Look::pick(dark);
        let out = n.show(ctx, look, &|name, c| icons::icon(name, c), &l);
        for (name, rect) in &n.targets {
            target(ctx, name, *rect);
        }
        match out {
            EditorOut::Cancel => return,
            EditorOut::Create(ask) => d.create_in_new_tab(ask),
            EditorOut::Nothing => {}
        }
        match d.take_new_result() {
            Some(Ok((id, name, opened))) => {
                self.new_made(ctx, &id, &name, opened);
                return;
            }
            Some(Err(words)) => n.failed(&words),
            None => {}
        }
        self.new_popup = Some(n);
    }

    /// Hides or shows the menus and remembers the choice in this browser.
    fn set_compact(&mut self, on: bool) {
        if on != self.compact {
            self.compact = on;
            starbase_design::browser::save_compact(COMPACT_APP, on);
        }
    }

    /// Card 52 (design A5, shared with Sheets and Docs: starbase_design::header): logo spanning
    /// two lines; line 1 = name (middle truncated, full name on hover, click to rename) + save chip
    /// (= version history); line 2 = the menus, overflowing into "More"; right block = Search
    /// menus, comments, Share, Slideshow and your avatar (rightmost, as in Sheets and Docs).
    fn title_and_menus(&mut self, app: &mut SlideApp, ui: &mut Ui, drive: Option<&dyn Drive>, pal: &Palette) {
        let look = starbase_design::ui::Look::pick(pal.dark);
        let info = drive.map_or_else(
            || starbase_savestate::SaveInfo { kind: starbase_savestate::SaveKind::Offline, ..Default::default() },
            |d| save_info(app, d),
        );
        let viewer = info.kind == starbase_savestate::SaveKind::ViewOnly;
        let share = drive.filter(|d| !d.desktop()).map(|d| share_state(viewer, d.can_change(), d.file_id().is_some()));
        // Your avatar (the header draws it, card "One shared app header").
        let me = drive.and_then(|d| d.me());
        // Card 310: the folder icon, once the server has said where the file is (or, on this
        // computer, the file's folder).
        if let Some(d) = drive {
            d.follow_place(ui.ctx());
        }
        let place_info = starbase_design::ui::place_move::place();
        let place = place_info.as_ref().map(|p| starbase_design::header::Place { crumbs: &p.crumbs, text: &p.text, can_move: p.can_move });
        let ctx_for_picture = &ui.ctx().clone();
        let bar = starbase_design::header::Bar {
            save: &info,
            dark: pal.dark,
            page: pal.head,
            comments: Some(app.ui.pane.as_deref() == Some("comments")),
            share,
            search: true,
            app: "slides",
            me: me.as_ref().map(|(name, username, colour)| {
                let (has_password, owner) = starbase_design::account::remembered();
                // Card 326: your own picture, loaded the same way in every app that has no loader of its own.
                let picture = starbase_design::avatar_pic::picture(ctx_for_picture, username);
                starbase_design::account::Me { name, username, colour, has_password, owner, picture, ..Default::default() }
            }),
            place,
        };
        let titles: Vec<&str> = MENUS.iter().map(|(t, _)| *t).collect();
        let mut slideshow = false;
        let (out, rect) = starbase_design::header::place(ui, |ui| {
            starbase_design::header::two_line(ui, look, &bar, &titles, &mut |ui, part| match part {
                starbase_design::header::Part::Name(room) => {
                    ui.scope(|ui| {
                        ui.set_max_width(room);
                        self.title(app, ui, drive, pal, room);
                    });
                    None
                }
                starbase_design::header::Part::Menu(i) => {
                    let (title, items) = MENUS[i];
                    Some(menu_bar_menu(ui, look, title, pal, |ui| self.menu_items(app, ui, drive, title, items, pal)))
                }
                starbase_design::header::Part::MoreGroup(i) => {
                    self.menu_items(app, ui, drive, MENUS[i].0, MENUS[i].1, pal);
                    None
                }
                starbase_design::header::Part::BeforeShare => {
                    // Slideshow: the house outlined button just left of Share (card 129).
                    if share.is_some() {
                        ui.add_space(starbase_design::topbar::GAP);
                    }
                    let level = if starbase_design::headerfit::share_wide(ui.ctx().content_rect().width()) { 0 } else { 4 };
                    let words = starbase_design::ui::section_head::slideshow_word(level);
                    let present =
                        starbase_design::ui::plain_button(look, words).min_size(vec2(0.0, 32.0)).exact_height(starbase_design::topbar::CONTROL_H);
                    let r = ui.add_enabled(deckcraft_ui_egui::ribbon::enabled(app, "show.fromStart"), present);
                    named(ui, &r, "Slideshow");
                    target(ui.ctx(), "Slideshow", r.rect);
                    // For the browser's full screen, which must be asked for in the click itself.
                    ui.ctx().data_mut(|d| d.insert_temp(slideshow_rect_id(), r.rect));
                    let r = r.on_hover_text("Slideshow: present from the current slide (Ctrl+Enter); from the start: Ctrl+Shift+Enter");
                    slideshow = r.clicked();
                    Some(r)
                }
                starbase_design::header::Part::Extras => None,
            })
        });
        // A row of the shared account menu (card 155): Sign out here, in place; the dialogs
        // (Settings, People…) open in Drive for now.
        #[cfg(target_arch = "wasm32")]
        match out.account.action {
            Some(starbase_design::account::Action::SignOut) => crate::server::sign_out(),
            Some(action) => {
                if let Some(w) = web_sys::window() {
                    let _ = w.location().set_href(&starbase_design::account::drive_address(action));
                }
            }
            None => {}
        }
        if let (Some(slug), Some(d)) = (out.switch, drive) {
            go_app(d, slug);
        }
        if out.place {
            starbase_design::ui::place_move::click();
        }
        let tint = |n: &str, c: egui::Color32| crate::icons::icon(n, c);
        starbase_design::ui::place_move::ui_with_bar(ui.ctx(), info.kind == starbase_savestate::SaveKind::Saved, look, &tint, &target);
        for (name, rect) in &out.targets {
            target(ui.ctx(), name, *rect);
        }
        // The old names the tests and scripts know.
        for (old, new) in [("save-icon", "bar:save"), ("Share", "bar:share")] {
            if let Some((_, r)) = out.targets.iter().find(|t| t.0 == new) {
                target(ui.ctx(), old, *r);
            }
        }
        target(ui.ctx(), "chrome:title-menus", rect);
        self.bar = Some((info.kind.word(), ""));
        self.header = Some((out.chip.clone(), out.menus_shown, MENUS.len(), out.gap));
        if slideshow {
            self.run(app, drive, "show.fromCurrent", json!({}));
        }
        if out.comments {
            self.run(app, drive, "view.pane", json!({"pane": "comments", "toggle": true}));
        }
        if out.search {
            self.run(app, drive, "app.palette", json!({}));
        }
        if let Some(d) = drive {
            if out.history && info.history {
                d.history();
            }
            if out.share {
                d.share();
            }
        }
    }

    /// The presentation's name (click to rename one on the server) and how saving is going.
    fn title(&mut self, app: &mut SlideApp, ui: &mut Ui, drive: Option<&dyn Drive>, pal: &Palette, room: f32) {
        let stem = self.stem(app, drive);
        // The shared name box (header.rs): same text start as Sheets and Docs, and it keeps the keyboard.
        if drive.is_none() {
            self.renaming = None;
        }
        if let Some(new) = starbase_design::header::name_box(ui, &stem, &mut self.renaming, room, drive.is_some(), pal.text)
            && let Some(d) = drive
        {
            d.rename(&new);
        }
        if let Some(notice) = drive.and_then(|d| d.notice()) {
            ui.add_space(10.0);
            ui.add(starbase_design::ui::copyable(RichText::new(&notice).size(13.0).color(pal.notice)).truncate()).on_hover_text(&notice);
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    /// The name shown: the server's file name without .pptx, else DeckCraft's title.
    pub fn stem(&self, app: &SlideApp, drive: Option<&dyn Drive>) -> String {
        match drive.map(|d| d.name()).filter(|n| !n.is_empty()) {
            Some(n) => n.rsplit_once('.').map_or(n.as_str(), |(s, _)| s).to_string(),
            None if drive.is_some() => "Untitled presentation".to_string(),
            None => app.session.active().map(|d| d.title()).unwrap_or_else(|| "Untitled presentation".into()),
        }
    }

    fn toolbar(&mut self, app: &mut SlideApp, ui: &mut Ui, drive: Option<&dyn Drive>, pal: &Palette) {
        // Not grey while the file is simply on its way: that would only flash. `command` refuses then.
        let may_edit = !drive.is_some_and(|d| d.view_only() || matches!(d.no_file(), Some(NoFile::Failed(_))));
        let look = starbase_design::ui::Look::pick(pal.dark);
        let compact = self.compact;
        let mut flip = false;
        let mut split = (0, 0);
        // The groups draw through one RefCell so each item's closure can borrow the window and app.
        let cell = std::cell::RefCell::new((&mut *self, &mut *app));
        let framed = egui::Frame::NONE.fill(pal.toolbar).corner_radius(24.0).inner_margin(egui::Margin::symmetric(10, 3)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                flat(ui, pal);
                let s = ui.spacing_mut();
                s.item_spacing.x = 2.0;
                s.button_padding = vec2(4.0, 2.0);
                // As many groups as fit, in order; the rest go into the "..." menu (the shared
                // overflow_toolbar), leaving room at the right end for the compact-mode arrow.
                let mut items: Vec<starbase_design::ui::ToolbarItem> = TOOL_GROUPS
                    .iter()
                    .enumerate()
                    .map(|(i, name)| {
                        let cell = &cell;
                        starbase_design::ui::ToolbarItem {
                            name,
                            draw: Box::new(move |ui: &mut Ui, place| {
                                let mut g = cell.borrow_mut();
                                let (me, app) = &mut *g;
                                let draw = |ui: &mut Ui, me: &mut Shell, app: &mut SlideApp| match i {
                                    0 => ui.add_enabled_ui(may_edit, |ui| me.tools_history(app, ui, drive, pal)).response,
                                    1 => ui.scope(|ui| me.tools_zoom(app, ui, drive, pal)).response,
                                    2 => {
                                        ui.scope(|ui| {
                                            ui.add_enabled_ui(may_edit, |ui| me.tools_insert(app, ui, drive, pal));
                                            let comment = may_edit || me.comment_to_read(drive);
                                            ui.add_enabled_ui(comment, |ui| me.tool_comment(app, ui, drive, pal));
                                        })
                                        .response
                                    }
                                    3 => ui.add_enabled_ui(may_edit, |ui| me.tools_font(app, ui, drive, pal)).response,
                                    4 => ui.add_enabled_ui(may_edit, |ui| me.tools_text(app, ui, drive, pal)).response,
                                    5 => ui.add_enabled_ui(may_edit, |ui| me.tools_look(app, ui, drive, pal)).response,
                                    _ => ui.add_enabled_ui(may_edit, |ui| me.tools_slide(app, ui, drive, pal)).response,
                                };
                                match place {
                                    starbase_design::ui::Place::Bar => {
                                        draw(ui, me, app);
                                        if i + 1 < TOOL_GROUPS.len() {
                                            bar(ui, pal);
                                        }
                                    }
                                    starbase_design::ui::Place::Menu => {
                                        ui.horizontal(|ui| {
                                            flat(ui, pal);
                                            draw(ui, me, app);
                                        });
                                    }
                                }
                            }),
                        }
                    })
                    .collect();
                let out =
                    starbase_design::ui::overflow_toolbar(ui, look, "slides-tools", if compact { SHOW_MENUS_ROOM } else { ARROW_ROOM }, &mut items);
                split = (out.shown, out.hidden);
                if let Some(r) = out.more {
                    target(ui.ctx(), "toolbar:more", r);
                }
                // The right end: the compact-mode arrow ("Hide the menus").
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (icon, tip) = if compact {
                        ("keyboard_arrow_down", "Show the menus (Ctrl+Shift+F)")
                    } else {
                        ("keyboard_arrow_up", "Hide the menus (Ctrl+Shift+F)")
                    };
                    // Card 52: in compact mode the way back is labelled ("Show menus").
                    let r = if compact {
                        let b = starbase_design::ui::quiet_button(starbase_design::ui::Look::pick(pal.dark), None, "Show menus", false);
                        ui.add(b.min_size(vec2(32.0, 28.0))).on_hover_text(tip)
                    } else {
                        icon_button(ui, icon, false, pal).on_hover_text(tip)
                    };
                    target(ui.ctx(), "toolbar:compact", r.rect);
                    if r.clicked() {
                        flip = true;
                    }
                });
            });
        });
        target(ui.ctx(), "chrome:toolbar", framed.response.rect);
        self.tools_split = split;
        if flip {
            self.set_compact(!self.compact);
        }
    }

    /// New slide, Undo, Redo.
    fn tools_history(&mut self, app: &mut SlideApp, ui: &mut Ui, drive: Option<&dyn Drive>, pal: &Palette) {
        for (icon, tip, id) in
            [("add", "New slide (Ctrl+M)", "slide.new"), ("undo", "Undo (Ctrl+Z)", "edit.undo"), ("redo", "Redo (Ctrl+Y)", "edit.redo")]
        {
            if tool(ui, pal, icon, tip, false) {
                self.run(app, drive, id, json!({}));
            }
        }
    }

    /// Zoom out, Fit, Zoom in.
    fn tools_zoom(&mut self, app: &mut SlideApp, ui: &mut Ui, drive: Option<&dyn Drive>, pal: &Palette) {
        if tool(ui, pal, "zoom_out", "Zoom out", false) {
            self.run(app, drive, "view.zoomOut", json!({}));
        }
        let fit = Button::new(RichText::new("Fit").size(14.0).color(pal.text)).min_size(vec2(36.0, 28.0));
        if ui.add(fit).on_hover_text("Fit the slide to the window").clicked() {
            self.run(app, drive, "view.fit", json!({}));
        }
        if tool(ui, pal, "zoom_in", "Zoom in", false) {
            self.run(app, drive, "view.zoomIn", json!({}));
        }
    }

    /// Select, Text box, Image, Shape (DeckCraft's shape gallery), Table.
    fn tools_insert(&mut self, app: &mut SlideApp, ui: &mut Ui, drive: Option<&dyn Drive>, pal: &Palette) {
        use deckcraft_engine::ToolKind;
        let kind = app.session.tool.kind.clone();
        if tool(ui, pal, "arrow_selector_tool", "Select", matches!(kind, ToolKind::Select)) {
            app.session.set_tool(ToolKind::Select);
        }
        if tool(ui, pal, "text_fields", "Text box", matches!(kind, ToolKind::TextBox)) {
            self.run(app, drive, "slides.textBox", json!({}));
        }
        // Insert image: upload from this computer, or pick one from the Drive (browser only).
        let r = icon_button(ui, "image", false, pal);
        named(ui, &r, "Insert image");
        let r = r.on_hover_text("Insert image");
        egui::Popup::menu(&r).show(|ui| {
            if ui.button("Upload from computer").clicked() {
                self.run(app, drive, "app.insertPictureDialog", json!({}));
                ui.close();
            }
            if drive.is_some_and(|d| !d.desktop()) && ui.button("From Drive").clicked() {
                self.run(app, drive, "slides.driveImage", json!({}));
                ui.close();
            }
        });
        let r = icon_button(ui, "shapes", matches!(kind, ToolKind::Shape { .. }), pal);
        named(ui, &r, "Shape");
        let r = r.on_hover_text("Shape");
        egui::Popup::menu(&r).show(|ui| {
            if let Some(p) = deckcraft_ui_egui::ribbon::shapes_gallery(ui) {
                app.session.set_tool(ToolKind::Shape { preset: p.to_string() });
            }
        });
        if tool(ui, pal, "table", "Insert table", false) {
            self.run(app, drive, "app.dialog", json!({"id": "table"}));
        }
    }

    fn tool_comment(&mut self, app: &mut SlideApp, ui: &mut Ui, drive: Option<&dyn Drive>, pal: &Palette) {
        if tool(ui, pal, "add_comment", "Add comment", false) {
            self.run(app, drive, "app.dialog", json!({"id": "comment"}));
        }
    }

    /// Font family, font size with - and +, as in Docs (DeckCraft's own font list and sizes).
    fn tools_font(&mut self, app: &mut SlideApp, ui: &mut Ui, drive: Option<&dyn Drive>, pal: &Palette) {
        let f = self.fmt.state(app);
        let family = f.get("font").and_then(Value::as_str).unwrap_or("").to_string();
        let config = || egui::containers::menu::MenuConfig::new().style(menu_style(*pal));
        let label = if family.is_empty() { "Font".to_string() } else { family };
        let b = Button::new(RichText::new(label).size(14.0).color(pal.text)).min_size(vec2(110.0, 28.0));
        let r = egui::containers::menu::MenuButton::from_button(b).config(config()).ui(ui, |ui| {
            menu_look(ui, pal);
            ui.set_max_height(360.0);
            egui::ScrollArea::vertical().show(ui, |ui| {
                for fam in deckcraft_ui_egui::ribbon::font_families(app) {
                    if ui.add(Button::new(RichText::new(&fam).size(14.0).color(pal.text)).min_size(vec2(180.0, ROW))).clicked() {
                        self.run(app, drive, "format.font", json!({ "family": fam }));
                        ui.close();
                    }
                }
            });
        });
        named(ui, &r.0, "Font family");
        if tool(ui, pal, "remove", "Decrease font size", false) {
            self.run(app, drive, "format.shrink", json!({}));
        }
        let look = starbase_design::ui::Look::pick(pal.dark);
        let shown = f
            .get("size")
            .and_then(Value::as_f64)
            .map_or(starbase_design::ui::SizeShown::Default(18.0), |s| starbase_design::ui::SizeShown::Size((s * 10.0).round() / 10.0));
        let sizes: Vec<f64> = deckcraft_engine::cmd::format::SIZES.iter().copied().chain([72.0, 96.0]).collect();
        let out = starbase_design::ui::size_box(ui, look, shown, &sizes);
        if let Some(v) = out.chosen {
            self.run(app, drive, "format.size", json!({ "size": v }));
        }
        if let Some(r) = &out.response {
            target(ui.ctx(), "toolbar:size", r.rect);
        }
        if tool(ui, pal, "add", "Increase font size", false) {
            self.run(app, drive, "format.grow", json!({}));
        }
    }

    /// Text colour and highlight (for the selected text), then fill colour and border colour and
    /// weight (for the selected shape or text box), each with DeckCraft's colour grid.
    fn tools_look(&mut self, app: &mut SlideApp, ui: &mut Ui, drive: Option<&dyn Drive>, pal: &Palette) {
        use deckcraft_ui_egui::{ribbon::cref_param, widgets};
        let Some(sc) = app.session.active().and_then(|d| d.doc.masters.first().map(|m| m.scheme())) else { return };
        let picks: [(&str, &str, &str, Option<&str>); 4] = [
            ("format_color_text", "Text colour", "format.color", None),
            ("ink_highlighter", "Highlight colour", "format.highlight", Some("No Color")),
            ("format_color_fill", "Fill colour", "shape.fill", Some("No Fill")),
            ("border_color", "Border colour", "shape.line", Some("No Outline")),
        ];
        for (icon, tip, id, none) in picks {
            let r = icon_button(ui, icon, false, pal);
            named(ui, &r, tip);
            let r = r.on_hover_text(tip);
            widgets::color_popup(&r).show(|ui| {
                menu_look(ui, pal);
                if let Some(c) = widgets::color_grid(ui, &sc, none) {
                    let p = match (c, id) {
                        (Some(c), _) => json!({ "color": cref_param(&c) }),
                        (None, "shape.line" | "shape.fill") => json!({ "none": true }),
                        (None, _) => json!({}),
                    };
                    self.run(app, drive, id, p);
                }
            });
        }
        let r = icon_button(ui, "drive_file_rename_outline", false, pal);
        named(ui, &r, "Border weight");
        let r = r.on_hover_text("Border weight");
        egui::Popup::menu(&r).show(|ui| {
            menu_look(ui, pal);
            for w in [0.5, 1.0, 2.0, 3.0, 4.5, 6.0] {
                if ui.add(Button::new(RichText::new(format!("{w} pt")).size(14.0).color(pal.text)).min_size(vec2(90.0, ROW))).clicked() {
                    self.run(app, drive, "shape.line", json!({ "width": w }));
                    ui.close();
                }
            }
        });
    }

    /// Bold, Italic, Underline (lit while on), alignment, lists, indents, Clear formatting.
    fn tools_text(&mut self, app: &mut SlideApp, ui: &mut Ui, drive: Option<&dyn Drive>, pal: &Palette) {
        let f = self.fmt.state(app);
        let on = |k: &str| f.get(k).and_then(Value::as_bool).unwrap_or(false);
        let tools = [
            ("format_bold", "Bold (Ctrl+B)", "format.bold", on("bold")),
            ("format_italic", "Italic (Ctrl+I)", "format.italic", on("italic")),
            ("format_underlined", "Underline (Ctrl+U)", "format.underline", on("underline")),
            ("format_align_left", "Left align", "format.alignLeft", false),
            ("format_align_center", "Centre align", "format.alignCenter", false),
            ("format_align_right", "Right align", "format.alignRight", false),
            ("format_list_bulleted", "Bulleted list", "format.bullets", false),
            ("format_list_numbered", "Numbered list", "format.numbering", false),
            ("format_indent_decrease", "Decrease indent", "format.outdent", false),
            ("format_indent_increase", "Increase indent", "format.indent", false),
            ("format_clear", "Clear formatting", "format.clear", false),
        ];
        for (i, (icon, tip, id, lit)) in tools.into_iter().enumerate() {
            if i == 3 {
                bar(ui, pal);
            }
            if tool(ui, pal, icon, tip, lit) {
                self.run(app, drive, id, json!({}));
            }
        }
    }

    /// Google Slides' text buttons for the slide as a whole: Layout, Theme, Transition.
    fn tools_slide(&mut self, app: &mut SlideApp, ui: &mut Ui, drive: Option<&dyn Drive>, pal: &Palette) {
        for (label, sub) in [("Layout", "Apply layout"), ("Theme", "Change theme"), ("Transition", "Transition")] {
            let items = slide_sub(sub);
            let b = starbase_design::ui::Dropdown::quiet(starbase_design::ui::Look::pick(pal.dark), label).height(28.0);
            let r = ui.add(b);
            starbase_design::ui::menu_below(ui, &r, Some(menu_style(*pal)), |ui| {
                self.menu_items(app, ui, drive, &format!("Slide › {sub}"), items, pal)
            });
        }
    }

    /// The rows of the menu or sub-menu at `path` ("Format › Text").
    fn menu_items(&mut self, app: &mut SlideApp, ui: &mut Ui, drive: Option<&dyn Drive>, path: &str, items: &[Item], pal: &Palette) {
        menu_look(ui, pal);
        starbase_design::ui::menu_face(ui);
        let width = menu_width(ui, items);
        for item in items {
            match item {
                // So are the Drive's pictures.
                Cmd(_, "slides.driveImage", ..) if drive.is_none_or(|d| d.desktop()) => {}
                Cmd(label, id, p, keys) => {
                    let enabled = self.usable(app, drive, id, p);
                    // The desktop program opens files on this computer.
                    let icon = menu_icon(path, id, label);
                    let label = if *id == "slides.home" && drive.is_some_and(|d| d.desktop()) { "Open…" } else { *label };
                    let r = ui.add_enabled(enabled, row(ui, icon, label, keys, width, pal));
                    target(ui.ctx(), &format!("item:{label}"), r.rect);
                    if r.clicked() {
                        self.run(app, drive, id, params(p));
                        ui.close();
                    }
                }
                Check(label, id, p, keys, key) => {
                    let on = self.is_on(app, key);
                    let tick = on.then_some("check");
                    let enabled = self.allowed(app, drive, id);
                    let r = ui.add_enabled(enabled, row(ui, tick, label, keys, width, pal));
                    target(ui.ctx(), &format!("item:{label}"), r.rect);
                    if r.clicked() {
                        self.run(app, drive, id, params(p));
                        ui.close();
                    }
                }
                Sub(label, inner) => {
                    let b = sub_row(ui, menu_icon(path, "", label), label, width, pal);
                    let (r, _) = egui::containers::menu::SubMenuButton::from_button(b)
                        .ui(ui, |ui| self.menu_items(app, ui, drive, &format!("{path} › {label}"), inner, pal));
                    target(ui.ctx(), &format!("item:{label}"), r.rect);
                }
                Sep => starbase_design::ui::menu_divider(ui, pal.menu_line, width),
                Desktop => {
                    if let Some(d) = drive.filter(|d| d.desktop()) {
                        self.desktop_items(app, ui, d, width, pal);
                    }
                }
                Themes => {
                    let themes = self.themes.get_or_insert_with(|| theme_names(app)).clone();
                    for name in themes {
                        if ui.add_enabled(drive.is_none_or(|d| !d.view_only()), row(ui, None, &name, "", width, pal)).clicked() {
                            self.run(app, drive, "design.theme", json!({ "name": name }));
                            ui.close();
                        }
                    }
                }
            }
        }
    }

    /// File's desktop entries: Open recent (a sub-menu of files) and Connect to a server… or
    /// Disconnect from it.
    fn desktop_items(&mut self, app: &mut SlideApp, ui: &mut Ui, d: &dyn Drive, width: f32, pal: &Palette) {
        let recent = d.recent();
        let b = sub_row(ui, None, "Open recent", width, pal);
        let _ = egui::containers::menu::SubMenuButton::from_button(b).ui(ui, |ui| {
            menu_look(ui, pal);
            starbase_design::ui::menu_face(ui);
            if recent.is_empty() {
                ui.add_enabled(false, row(ui, None, "No recent presentations", "", 280.0, pal));
            }
            for path in recent {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let r = ui.add(row(ui, None, &name, "", 280.0, pal)).on_hover_text(path.display().to_string());
                if r.clicked() {
                    let _ = self.command(app, Some(d), "slides.openRecent", json!({ "path": path }));
                    ui.close();
                }
            }
        });
        let connected = d.server();
        let label = connected.as_ref().map_or_else(|| "Connect to a server…".to_string(), |s| format!("Disconnect from {s}"));
        if ui.add(row(ui, None, &label, "", width, pal)).clicked() {
            let _ = self.command(app, Some(d), if connected.is_some() { "slides.disconnect" } else { "slides.connect" }, json!({}));
            ui.close();
        }
    }

    /// Whether a menu entry can be used now: DeckCraft's own check for its commands; nothing that
    /// changes the presentation for someone who may only view it.
    pub(crate) fn allowed(&self, app: &SlideApp, drive: Option<&dyn Drive>, id: &str) -> bool {
        if drive.is_some_and(|d| d.no_file().is_some()) && !works_without(id) {
            return false;
        }
        if drive.is_some_and(|d| d.view_only())
            && !READ_ONLY_OK.contains(&id)
            && !matches!(id, "slides.share" | "slides.print" | "slides.home")
            && !id.starts_with("view.")
            && !id.starts_with("show.")
        {
            return false;
        }
        if let Some(own) = id.strip_prefix("slides.") {
            return match own {
                "rename" | "home" | "new" => drive.is_some() || own == "new",
                "share" => drive.is_some_and(|d| d.file_id().is_some() && !d.desktop()),
                "history" => drive.is_some_and(|d| d.file_id().is_some() && !d.desktop()),
                _ => true,
            };
        }
        deckcraft_ui_egui::ribbon::enabled(app, id)
    }

    /// Whether a ticked entry is on now.
    fn is_on(&self, app: &mut SlideApp, key: &str) -> bool {
        match key {
            "normal" => app.ui.view == ViewMode::Normal,
            "sorter" => app.ui.view == ViewMode::Sorter,
            "notes" => app.ui.notes,
            "comments" => app.ui.pane.as_deref() == Some("comments"),
            "ruler" => app.ui.ruler,
            "guides" => app.ui.guides,
            "menus" => !self.compact,
            "hidden" => app.session.active().is_some_and(|d| d.doc.slides.get(d.selection.slide).is_some_and(|s| s.hidden)),
            k => k.strip_prefix("theme:").is_some_and(|m| Mode::parse(m) == self.mode),
        }
    }

    /// Runs a menu or toolbar entry; a refusal goes to DeckCraft's status line, as upstream.
    pub fn run(&mut self, app: &mut SlideApp, drive: Option<&dyn Drive>, id: &str, p: Value) {
        if let Err(e) = self.command(app, drive, id, p) {
            app.set_status(e);
        }
    }

    /// One command: ours (`slides.*`) or DeckCraft's. The answer is what the test hook reports.
    pub fn command(&mut self, app: &mut SlideApp, drive: Option<&dyn Drive>, id: &str, p: Value) -> Result<Value, String> {
        let comment = id == "app.dialog" && p["id"] == "comment" && self.comment_to_read(drive);
        if let Some(d) = drive.filter(|d| d.no_file().is_some() && !works_without(id) && !comment) {
            d.say_not_open();
            return Err(NOT_OPEN.into());
        }
        if id == "app.palette" {
            self.search.open(starbase_cmdsearch::Mode::Search);
            return Ok(Value::Null);
        }
        match id.strip_prefix("slides.") {
            Some(own) => self.own(app, drive, own, p),
            None => app.run(id, p),
        }
    }

    /// Card 458: a key by which the engine would open another presentation does what our menu does.
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
    pub(crate) fn door(&mut self, app: &mut SlideApp, drive: &dyn Drive, door: starbase_design::own_doc::Door) {
        use starbase_design::own_doc::Door;
        // The page is not to be left, nor a box opened behind the slides, in the middle of a show.
        if app.show.is_some() {
            return;
        }
        match door {
            Door::Open => self.run(app, Some(drive), "slides.home", json!({})),
            Door::New => self.run(app, Some(drive), "slides.new", json!({})),
            Door::Search => self.search_key = true,
        }
    }

    /// Our own commands.
    fn own(&mut self, app: &mut SlideApp, drive: Option<&dyn Drive>, id: &str, p: Value) -> Result<Value, String> {
        match id {
            "about" => self.about = true,
            "shortcuts" => self.shortcuts.open = true,
            "compact" => self.set_compact(!self.compact),
            "fullscreen" => starbase_design::browser::toggle_fullscreen(),
            "new" => match drive {
                Some(d) => match d.new_place() {
                    Some((folder, root)) => self.open_new(&folder, &root),
                    None => d.new_presentation(),
                },
                None => {
                    app.run("file.new", json!({}))?;
                    crate::fonts::default_look(&mut app.session);
                }
            },
            "home" => drive.ok_or("not opened from Starbase")?.home(),
            "driveImage" => drive.filter(|d| !d.desktop()).ok_or("the Drive's pictures need a presentation opened from Starbase")?.pick_image(),
            "share" => drive.filter(|d| d.file_id().is_some()).ok_or("sharing needs a presentation saved on a Starbase server")?.share(),
            "history" => drive.filter(|d| d.file_id().is_some()).ok_or("version history needs a presentation saved on a Starbase server")?.history(),
            "print" => {
                let doc = app.session.active().map(|d| d.doc.clone()).ok_or("no presentation open")?;
                let bytes = deckcraft_engine::cmd::file::save_bytes(&doc, "pdf").map_err(|e| e.to_string())?;
                // The browser's own PDF viewer prints it, one slide per page; elsewhere it is saved.
                if !print_pdf(&bytes) {
                    let name = format!("{}.pdf", self.stem(app, drive));
                    let download = app.services.download.as_mut().ok_or("printing is unavailable here")?;
                    download(&name, &bytes);
                }
            }
            "openRecent" => {
                let path = p.get("path").and_then(Value::as_str).ok_or("missing `path`")?;
                drive.filter(|d| d.desktop()).ok_or("the desktop program opens files")?.open_path(path.into());
            }
            "connect" | "disconnect" => drive.filter(|d| d.desktop()).ok_or("the desktop program connects to a server")?.ask_connect(id == "connect"),
            "rename" => {
                drive.ok_or("only a presentation on the server can be renamed")?;
                match p.get("name").and_then(Value::as_str) {
                    Some(name) if !name.trim().is_empty() => drive.ok_or("no server")?.rename(name.trim()),
                    _ => {
                        self.set_compact(false); // the name's box is beside the menus
                        self.renaming = Some(self.stem(app, drive));
                    }
                }
            }
            "download" => {
                let format = p.get("format").and_then(Value::as_str).unwrap_or("pptx");
                let doc = app.session.active().map(|d| d.doc.clone()).ok_or("no presentation open")?;
                let bytes = deckcraft_engine::cmd::file::save_bytes(&doc, format).map_err(|e| e.to_string())?;
                let ext = match format {
                    "outline" => "txt",
                    f => f,
                };
                let name = format!("{}.{ext}", self.stem(app, drive));
                let size = bytes.len();
                let download = app.services.download.as_mut().ok_or("downloads are unavailable here")?;
                download(&name, &bytes);
                return Ok(json!({ "name": name, "bytes": size }));
            }
            // Normally the account's choice (`appearance`) decides; this sets it by hand (tests, test hook).
            "theme" => {
                self.mode = Mode::parse(p.get("mode").and_then(Value::as_str).unwrap_or("light"));
                if let Some(dark) = &self.appearance {
                    dark.set(self.mode.is_dark());
                }
            }
            "presenter" => {
                // The slides here, the presenter window (notes, next slide, timer) beside them.
                self.presenter.set(true);
                app.ui.presenter_view = true;
                app.run("show.fromCurrent", json!({}))?;
            }
            "textBox" => app.session.set_tool(deckcraft_engine::ToolKind::TextBox),
            "shape" => {
                let preset = p.get("preset").and_then(Value::as_str).ok_or("missing `preset`")?;
                app.session.set_tool(deckcraft_engine::ToolKind::Shape { preset: preset.to_string() });
            }
            _ => return Err(format!("unknown command `slides.{id}`")),
        }
        Ok(Value::Null)
    }

    /// The window's own state, for the test hook (browser only).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn state(&self, app: &SlideApp, drive: Option<&dyn Drive>) -> Value {
        json!({
            "title": self.stem(app, drive),
            "renaming": self.renaming.is_some(),
            "theme": self.mode.name(),
            "saved": drive.map(|d| match d.saved() {
                Saved::Nothing => "".to_string(),
                Saved::Saving => "saving".to_string(),
                Saved::Done => "saved".to_string(),
                Saved::Failed(why) => format!("failed: {why}"),
            }),
            "serverName": drive.map(|d| d.name()),
            "viewOnly": drive.is_some_and(|d| d.view_only()),
            // Card 303: the drive reason and the title row's line (the not-saved line included).
            "viewReason": drive.and_then(|d| d.view_reason()),
            "notice": drive.and_then(|d| d.notice()),
            "picking": drive.is_some_and(|d| d.picking()),
            "saveIcon": drive.map(|d| save_info(app, d).kind.word()),
            "bar": self.bar.map(|(k, w)| json!({"save": k, "word": w})),
            "header": self.header.as_ref().map(|(chip, shown, all, gap)| json!({"chip": chip, "menus_shown": shown, "menus": all, "gap": gap})),
            "historyOpen": drive.is_some_and(|d| d.history_open()),
            "history": drive.map_or(Value::Null, |d| serde_json::from_str(&d.history_snapshot()).unwrap_or(Value::Null)),
            "shareNotice": drive.map_or(Value::Null, |d| serde_json::from_str(&d.notice_snapshot()).unwrap_or(Value::Null)),
            "compact": self.compact,
            "comment": self.comment.state(app),
            "fullscreen": starbase_design::browser::is_fullscreen(),
            "toolbar": {"groupsInBar": self.tools_split.0, "groupsInMoreMenu": self.tools_split.1},
        })
    }
}

/// One line of the menu search.
struct SearchEntry {
    label: String,
    id: &'static str,
    params: &'static str,
    keys: &'static str,
}

/// DeckCraft's commands the menu search leaves out: its File view, its own About, update check and
/// command list, and the ways by which it would open or close a presentation (our menus do those).
const NOT_SEARCHED: &[&str] = &[
    "app.about",
    "app.backstage",
    "app.home",
    "app.checkUpdates",
    "app.palette",
    "app.openDialog",
    "app.closePresentation",
    "file.new",
    "file.close",
];

fn search_entries(app: &SlideApp) -> Vec<SearchEntry> {
    fn walk(items: &'static [Item], path: &str, out: &mut Vec<SearchEntry>) {
        for item in items {
            match item {
                Cmd(label, id, params, keys) => out.push(SearchEntry { label: format!("{path} › {label}"), id, params, keys }),
                Check(label, id, params, keys, _) => out.push(SearchEntry { label: format!("{path} › {label}"), id, params, keys }),
                Sub(label, inner) => walk(inner, &format!("{path} › {label}"), out),
                Sep | Themes | Desktop => {}
            }
        }
    }
    let mut out = Vec::new();
    for (menu, items) in MENUS {
        walk(items, menu, &mut out);
    }
    let ours: std::collections::BTreeSet<&str> = out.iter().map(|e| e.id).collect();
    let engine = app.session.commands().into_iter().filter(|c| c.enabled).map(|c| (c.id, c.label, c.params));
    let window = deckcraft_ui_egui::UI_COMMANDS.iter().map(|c| (c.0, c.1, c.3));
    let mut names = std::collections::BTreeSet::new();
    // The window's commands first: where both have a name, the engine's needs a path nobody can give here.
    let rest: Vec<SearchEntry> = window
        .chain(engine)
        .filter(|(id, _, params)| !ours.contains(id) && !NOT_SEARCHED.contains(id) && !deckcraft_engine::cmd::needs_arguments(params))
        .filter(|(_, label, _)| names.insert(*label))
        .map(|(id, label, _)| SearchEntry { label: label.to_string(), id, params: NO, keys: "" })
        .collect();
    out.extend(rest);
    out
}

/// What the save-state icon shows for this presentation.
fn save_info(app: &SlideApp, d: &dyn Drive) -> starbase_savestate::SaveInfo {
    use starbase_savestate::{SaveInfo, SaveKind};
    let dirty = app.session.documents().iter().any(|doc| doc.is_dirty());
    let (kind, detail) = match d.saved() {
        _ if matches!(d.no_file(), Some(NoFile::Opening { slow: true })) => (SaveKind::Opening, String::new()),
        _ if d.view_only() => (SaveKind::ViewOnly, d.view_reason().unwrap_or_default()),
        Saved::Failed(why) => (SaveKind::Problem, why),
        Saved::Saving => (SaveKind::Saving, String::new()),
        _ if dirty => (SaveKind::Unsaved, String::new()),
        Saved::Done | Saved::Nothing => (SaveKind::Saved, String::new()),
    };
    // Version history lives on the server (the same rule as its menu entry).
    let history = d.file_id().is_some() && !d.desktop();
    SaveInfo { kind, when: None, version: None, detail, local: d.saved_text().contains("this computer"), history }
}

/// The toolbar's groups, left to right (names for the test hook).
const TOOL_GROUPS: [&str; 7] = ["history", "zoom", "insert", "font", "text", "look", "slide"];

/// One of the menu bar's menus, in the window's menu style; its place is a test-hook target.
fn menu_bar_menu(ui: &mut Ui, look: &starbase_design::ui::Look, title: &str, pal: &Palette, add: impl FnOnce(&mut Ui)) -> egui::Response {
    let r = starbase_design::header::menu_title(ui, look, title, Some(menu_style(*pal)), add);
    target(ui.ctx(), &format!("menu:{title}"), r.rect);
    r
}

#[derive(Clone, Default)]
struct Targets(std::collections::BTreeMap<String, (u64, egui::Rect)>);

/// Remembers where a control was drawn, for the test hook's `targets`: real-click tests read
/// the spot from there instead of guessing positions (as in Starbase Sheets and Docs).
pub(crate) fn target(ctx: &egui::Context, label: &str, rect: egui::Rect) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Targets>(egui::Id::NULL).0.insert(label.to_owned(), (pass, rect)));
}

/// The controls drawn in the latest passes: label → centre `[x, y]` in points.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn targets(ctx: &egui::Context) -> Value {
    let all = ctx.data(|d| d.get_temp::<Targets>(egui::Id::NULL)).unwrap_or_default().0;
    let last = all.values().map(|(p, _)| *p).max().unwrap_or(0);
    let map: serde_json::Map<String, Value> =
        all.into_iter().filter(|(_, (p, _))| p + 1 >= last).map(|(k, (_, r))| (k, json!([r.center().x, r.center().y]))).collect();
    Value::Object(map)
}

/// Commands that don't change the presentation: a viewer may still use them.
const READ_ONLY_OK: &[&str] = &[
    "slides.download",
    "slides.theme",
    "slides.compact",
    "slides.fullscreen",
    "slides.home",
    "slides.new",
    "app.exportDialog",
    "app.palette",
    "slides.shortcuts",
    "slides.about",
    "edit.copy",
    "edit.selectAll",
    "slide.next",
    "slide.previous",
];

/// Opens the PDF in a new browser tab, where its viewer prints it (browser only).
#[cfg(target_arch = "wasm32")]
fn print_pdf(bytes: &[u8]) -> bool {
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type("application/pdf");
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let Ok(blob) = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts) else { return false };
    let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else { return false };
    web_sys::window().is_some_and(|w| w.open_with_url_and_target(&url, "_blank").is_ok_and(|t| t.is_some()))
}

#[cfg(not(target_arch = "wasm32"))]
fn print_pdf(_bytes: &[u8]) -> bool {
    false
}

/// One of the Slide menu's sub-menus, which the toolbar's text buttons also show.
fn slide_sub(label: &str) -> &'static [Item] {
    for (title, items) in MENUS {
        if *title == "Slide" {
            for i in *items {
                if let Sub(l, inner) = i
                    && *l == label
                {
                    return inner;
                }
            }
        }
    }
    &[]
}

/// DeckCraft's built-in themes, by name.
fn theme_names(app: &mut SlideApp) -> Vec<String> {
    let v = app.session.execute("design.themes", &json!({})).unwrap_or_default();
    v["themes"].as_array().map(|a| a.iter().filter_map(|t| t["name"].as_str().map(str::to_string)).collect()).unwrap_or_default()
}

fn params(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| json!({}))
}

/// Google's menu rows: 32 px tall, 16 px from the sides.
const ROW: f32 = 32.0;
const ROW_INSET: f32 = 16.0;
const ICON: f32 = 20.0;
const ICON_GAP: f32 = 12.0;

fn menu_look(ui: &mut Ui, pal: &Palette) {
    let st = ui.style_mut();
    st.wrap_mode = Some(egui::TextWrapMode::Extend);
    st.spacing.button_padding = vec2(ROW_INSET, 6.0);
    st.spacing.item_spacing = vec2(ICON_GAP, 0.0);
    st.spacing.icon_spacing = ICON_GAP;
    st.spacing.interact_size.y = ROW;
    let w = &mut st.visuals.widgets;
    for (state, fill) in
        [(&mut w.inactive, Color32::TRANSPARENT), (&mut w.hovered, pal.menu_hover), (&mut w.active, pal.hover), (&mut w.open, pal.menu_hover)]
    {
        state.bg_stroke = Stroke::NONE;
        state.weak_bg_fill = fill;
        state.corner_radius = egui::CornerRadius::ZERO;
        state.expansion = 0.0;
        state.fg_stroke.color = pal.text;
    }
}

/// Our menus' frame: 8 px top and bottom, 8 px corners, our menu colour.
fn menu_style(pal: Palette) -> egui::style::StyleModifier {
    egui::style::StyleModifier::new(move |s: &mut egui::Style| {
        egui::containers::menu::menu_style(s);
        s.spacing.menu_margin = egui::Margin::symmetric(0, 8);
        s.visuals.menu_corner_radius = egui::CornerRadius::same(8);
        s.visuals.window_fill = pal.menu;
        s.visuals.window_stroke = Stroke::new(1.0, pal.menu_line);
    })
}

/// How wide a menu is: its longest label plus shortcut, the tick column and the padding.
fn menu_width(ui: &Ui, items: &[Item]) -> f32 {
    let measure = |t: &str, size: f32| starbase_design::ui::menu_words_width(ui, t, size);
    let widest = items
        .iter()
        .map(|i| match i {
            Cmd(label, _, _, keys) | Check(label, _, _, keys, _) => {
                measure(label, BODY) + if keys.is_empty() { 2.0 * ICON_GAP } else { 32.0 + measure(keys, starbase_design::ui::MENU_KEYS_SIZE) }
            }
            // The shared row keeps a gap on both sides of its (empty) keys and before the arrow.
            Sub(label, _) => measure(label, BODY) + ICON + 4.0 * ICON_GAP,
            Sep | Themes | Desktop => 120.0,
        })
        .fold(0.0_f32, f32::max);
    (widest + 2.0 * ROW_INSET + ICON + ICON_GAP + 8.0).max(240.0).ceil()
}

/// The icon at the left of a menu entry, as in Docs and Sheets' menus (none: the column stays blank).
pub(crate) fn menu_icon(menu: &str, id: &str, label: &str) -> Option<&'static str> {
    if let Some(shared) = menus::icon(menu, label) {
        return Some(shared);
    }
    Some(match (id, label) {
        ("slides.new", _) => "note_add",
        ("slides.download" | "app.exportDialog", _) => "download",
        ("app.dialog", "Page setup") => "aspect_ratio",
        ("edit.duplicate", _) => "content_copy",
        ("edit.delete", _) => "delete",
        ("show.fromStart" | "slides.presenter", _) => "slideshow",
        ("slide.new", _) => "add",
        _ => return None,
    })
}

/// A menu row: the icon column (an icon, a tick, or the same space blank), the label, the shortcut in grey.
fn row(ui: &Ui, icon: Option<&str>, label: &str, keys: &str, width: f32, pal: &Palette) -> Button<'static> {
    let keys = menu_words(ui, keys, starbase_design::ui::MENU_KEYS_SIZE, pal.keys);
    menu_row_button(row_icon(icon, pal), menu_words(ui, label, BODY, pal.text), keys, pal.text).min_size(vec2(width, ROW))
}

/// A row that opens a sub-menu.
fn sub_row(ui: &Ui, icon: Option<&str>, label: &str, width: f32, pal: &Palette) -> Button<'static> {
    let arrow = icons::icon_px("arrow_right", ICON, pal.keys);
    menu_sub_button(row_icon(icon, pal), menu_words(ui, label, BODY, pal.text), arrow, pal.text, width)
}

fn row_icon(icon: Option<&str>, pal: &Palette) -> Option<egui::Image<'static>> {
    icons::icon_px(icon.unwrap_or("check"), ICON, if icon.is_some() { pal.text } else { Color32::TRANSPARENT })
}

/// Toolbar and menu bar buttons are flat until hovered, as in Google's apps.
fn flat(ui: &mut Ui, pal: &Palette) {
    let w = &mut ui.visuals_mut().widgets;
    for (state, fill) in
        [(&mut w.inactive, Color32::TRANSPARENT), (&mut w.hovered, pal.hover), (&mut w.active, pal.pressed), (&mut w.open, pal.pressed)]
    {
        state.bg_stroke = Stroke::NONE;
        state.weak_bg_fill = fill;
        state.corner_radius = egui::CornerRadius::same(4);
        state.expansion = 0.0;
        state.fg_stroke.color = pal.text;
    }
}

fn bar(ui: &mut Ui, pal: &Palette) {
    ui.add_space(4.0);
    let (r, _) = ui.allocate_exact_size(vec2(1.0, 20.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, pal.divider);
    ui.add_space(4.0);
}

/// The app switcher's pick: Drive's page for that app (`../?app=<slug>`). The desktop program has
/// no Drive, so there the logo opens a presentation as before.
fn go_app(d: &dyn Drive, slug: &str) {
    #[cfg(target_arch = "wasm32")]
    if !d.desktop() {
        if slug != "slides"
            && let Some(w) = web_sys::window()
        {
            let _ = w.location().set_href(&starbase_design::topbar::switch_url("../", slug));
        }
        return;
    }
    let _ = slug;
    d.home();
}

fn icon_button(ui: &mut Ui, name: &str, on: bool, pal: &Palette) -> egui::Response {
    let tint = if ui.is_enabled() { pal.icon } else { pal.icon.gamma_multiply(0.4) };
    let b = match icons::icon(name, tint) {
        Some(img) => Button::image(img),
        None => Button::new(name),
    };
    let b = if on { b.fill(pal.on) } else { b };
    ui.add(b.corner_radius(4.0).min_size(vec2(28.0, 28.0)))
}

/// A toolbar icon button named and tipped `tip`; whether it was clicked.
fn tool(ui: &mut Ui, pal: &Palette, icon: &str, tip: &str, on: bool) -> bool {
    let r = icon_button(ui, icon, on, pal);
    named(ui, &r, tip);
    r.on_hover_text(tip).clicked()
}

/// Names a picture-only control for screen readers (and the window's tests) by its tooltip.
fn named(ui: &Ui, r: &egui::Response, name: &str) {
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    target(ui.ctx(), &format!("tool:{name}"), r.rect);
}

/// Every command id the menus use (the tests check that each one exists).
/// Whether leaving the page now would lose something: a presentation with unsaved changes, or a
/// save not yet on the server. All saved: never prompt.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn should_guard_unload(dirty: bool, server_unsaved: bool) -> bool {
    dirty || server_unsaved
}

/// Something in this page would be lost with it: changes not saved, or a comment not sent.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn unsaved_here(app: &SlideApp, shell: &Shell) -> bool {
    app.session.documents().iter().any(|d| d.is_dirty()) || shell.comment.unsent()
}

/// The keys [`Shell::help_keys`] takes out of the raw input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Help {
    Search,
    Shortcuts,
    History,
    Esc,
}

/// Takes the first Esc out of `events`; where it stood.
fn take_esc(events: &mut Vec<egui::Event>) -> Option<usize> {
    let esc = |e: &egui::Event| matches!(e, egui::Event::Key { key: egui::Key::Escape, pressed: true, modifiers, .. } if *modifiers == egui::Modifiers::NONE);
    let at = events.iter().position(esc)?;
    events.remove(at);
    Some(at)
}

/// Takes Alt+/ (and the "/" the browser types before it), Ctrl+/ and Ctrl+Alt+Shift+H out of this pass's raw input: which
/// was pressed first, and where it stood. Done in `raw_input_hook`, before DeckCraft's slide editor sees
/// the keys: after a click on the slide or thumbnail area the editor took them, so a check in `Shell::ui`
/// never fired (card 52). Ctrl+/ may have Shift with it: some keyboards have "/" on a shifted key.
fn take_help(events: &mut Vec<egui::Event>) -> Option<(Help, usize)> {
    let mut hit = None;
    let mut i = 0;
    while i < events.len() {
        let which = match &events[i] {
            egui::Event::Key { key: egui::Key::Slash, modifiers: m, pressed, .. } => match (m.alt, m.ctrl || m.command) {
                (true, false) => Some((Help::Search, *pressed)),
                (false, true) => Some((Help::Shortcuts, *pressed)),
                _ => None,
            },
            egui::Event::Key { key: egui::Key::H, modifiers: m, pressed, .. } if m.alt && m.shift && (m.ctrl || m.command) => {
                Some((Help::History, *pressed))
            }
            _ => None,
        };
        let Some((which, pressed)) = which else {
            i += 1;
            continue;
        };
        events.remove(i);
        if which == Help::Search && i > 0 && matches!(&events[i - 1], egui::Event::Text(t) if t == "/") {
            events.remove(i - 1);
            i -= 1;
        }
        if pressed && hit.is_none() {
            hit = Some((which, i));
        }
    }
    hit
}

/// The shortcuts window's rows: every menu entry with keys, by menu; one in a sub-menu reads "Align and
/// indent › Left".
pub(crate) fn shortcut_groups() -> Vec<starbase_design::ui::ShortcutGroup> {
    fn walk(items: &[Item], path: &str, out: &mut Vec<starbase_design::ui::Shortcut>) {
        let named = |label: &str| if path.is_empty() { label.to_string() } else { format!("{path} › {label}") };
        for item in items {
            match item {
                Cmd(label, _, _, keys) | Check(label, _, _, keys, _) if !keys.is_empty() => {
                    out.push(starbase_design::ui::Shortcut::new(named(label), keys))
                }
                Sub(label, inner) => walk(inner, &named(label), out),
                _ => {}
            }
        }
    }
    MENUS
        .iter()
        .map(|(menu, items)| {
            let mut rows = Vec::new();
            walk(items, "", &mut rows);
            starbase_design::ui::ShortcutGroup { title: (*menu).to_string(), rows }
        })
        .collect()
}

#[cfg(test)]
pub fn menu_ids() -> Vec<&'static str> {
    fn walk(items: &[Item], out: &mut Vec<&'static str>) {
        for i in items {
            match i {
                Cmd(_, id, ..) | Check(_, id, ..) => out.push(id),
                Sub(_, inner) => walk(inner, out),
                Sep | Themes | Desktop => {}
            }
        }
    }
    let mut out = Vec::new();
    for (_, items) in MENUS {
        walk(items, &mut out);
    }
    out
}

#[cfg(test)]
mod slash_tests {
    use super::{Help, take_help};
    use egui::{Event, Key, Modifiers};

    fn key(pressed: bool, m: Modifiers) -> Event {
        Event::Key { key: Key::Slash, physical_key: None, pressed, repeat: false, modifiers: m }
    }

    #[test]
    fn alt_slash_is_taken_with_its_text() {
        let mut ev = vec![Event::Text("/".into()), key(true, Modifiers::ALT), key(false, Modifiers::ALT)];
        assert_eq!(take_help(&mut ev), Some((Help::Search, 0)));
        assert!(ev.is_empty());
    }

    #[test]
    fn ctrl_slash_is_taken_with_shift_but_not_with_alt() {
        for m in [Modifiers::CTRL, Modifiers::COMMAND, Modifiers::COMMAND | Modifiers::SHIFT] {
            let mut ev = vec![Event::Text("a".into()), key(true, m), Event::Text("b".into()), key(false, m)];
            assert_eq!(take_help(&mut ev), Some((Help::Shortcuts, 1)), "{m:?}");
            assert_eq!(ev, [Event::Text("a".into()), Event::Text("b".into())]);
        }
        let mut ev = vec![key(true, Modifiers::CTRL | Modifiers::ALT)];
        assert_eq!((take_help(&mut ev), ev.len()), (None, 1));
    }

    #[test]
    fn plain_slash_is_left_alone() {
        let mut ev = vec![Event::Text("/".into()), key(true, Modifiers::NONE)];
        assert_eq!(take_help(&mut ev), None);
        assert_eq!(ev.len(), 2);
    }
}

/// The one Share rule (starbase_design::share_rule): greyed, never hidden, for viewers,
/// commenters and presentations that failed to open; enabled for editors and owners.
fn share_state(viewer: bool, can_change: bool, opened: bool) -> starbase_design::header::Share {
    starbase_design::share_rule::button(starbase_design::share_rule::role_from(viewer || !can_change, false), opened)
}

#[cfg(test)]
mod share_rule_tests {
    use super::share_state;

    #[test]
    fn viewer_and_commenter_greyed_editor_enabled() {
        assert!(!share_state(true, false, true).enabled, "viewer greyed");
        assert!(!share_state(false, false, true).enabled, "commenter greyed");
        assert!(!share_state(false, true, false).enabled, "failed to open: greyed");
        assert!(share_state(false, true, true).enabled, "editor/owner enabled");
    }

    /// Slides' header: viewer and commenter see Share greyed and the note on click; an editor opens it.
    #[test]
    fn header_viewer_greyed_with_note_editor_enabled() {
        use starbase_design::header::{ShareProbe, probe_share};
        let greyed = ShareProbe { shown: true, opened: false, note: true };
        assert_eq!(probe_share(Some(share_state(true, false, true))), greyed, "viewer");
        assert_eq!(probe_share(Some(share_state(false, false, true))), greyed, "commenter");
        assert_eq!(probe_share(Some(share_state(false, true, true))), ShareProbe { shown: true, opened: true, note: false }, "editor");
    }
}

/// 16 random hex digits: one New popup's token (kept across retries, so a retry makes no second file).
fn new_token() -> String {
    #[cfg(target_arch = "wasm32")]
    let (a, b) = ((js_sys::Math::random() * 4_294_967_296.0) as u64, (js_sys::Math::random() * 4_294_967_296.0) as u64);
    #[cfg(not(target_arch = "wasm32"))]
    let (a, b) = {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        (t & 0xffff_ffff, t >> 32)
    };
    format!("{:016x}", (a << 32) | (b & 0xffff_ffff))
}
