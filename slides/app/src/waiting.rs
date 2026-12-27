//! Card 429: until the file is on the page (and when it can't be opened) an empty presentation
//! stands there for it. Nothing typed, clicked or run reaches that one: it would be gone without a
//! word when the file comes. After a moment a loading sign covers it, or why the file isn't there.

use deckcraft_ui_egui::SlideApp;
use egui::{Event, Sense, Ui};
use starbase_design::ui::not_open::{Act, NotOpen, Thing, Why, not_open_page};
use starbase_design::ui::{Look, pages};

use crate::shell::Drive;

/// Said when something is typed or asked for then.
pub const NOT_OPEN: &str = "This presentation isn't open yet, so nothing can be typed";
/// A file that comes sooner than this shows no loading sign, which would only flash (milliseconds).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the browser's"))]
pub const SIGN_AFTER_MS: f64 = 400.0;

/// Why the presentation on the page is not the file.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
pub enum NoFile {
    /// It is being read. `slow`: long enough to say so.
    Opening { slow: bool },
    /// It could not be read or opened, and why.
    Failed(Why),
}

/// Whether a menu or toolbar entry can be used without the file: only what has nothing to do with
/// the slides on the page.
pub fn works_without(id: &str) -> bool {
    matches!(
        id,
        "slides.home"
            | "slides.new"
            | "slides.share"
            | "slides.history"
            | "slides.rename"
            | "slides.compact"
            | "slides.fullscreen"
            | "slides.theme"
            | "slides.about"
            | "slides.shortcuts"
    )
}

pub(crate) fn from_keyboard(e: &Event) -> bool {
    matches!(e, Event::Key { .. } | Event::Text(_) | Event::Paste(_) | Event::PasteImage(_) | Event::Copy | Event::Cut | Event::Ime(_))
}

/// The slides, or what stands there while the file isn't. The window above them is drawn first, so
/// its own boxes and shortcuts have had their keys.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
pub fn page(app: &mut SlideApp, shell: &mut crate::shell::Shell, ui: &mut Ui, drive: Option<&dyn Drive>, look: &Look) {
    let Some((drive, none)) = drive.and_then(|d| d.no_file().map(|n| (d, n))) else { return slides(app, ui) };
    let typed = ui.input_mut(|i| {
        let typed = i.events.iter().any(|e| matches!(e, Event::Text(_) | Event::Paste(_) | Event::PasteImage(_)));
        i.events.retain(|e| !from_keyboard(e));
        typed
    });
    if typed && !starbase_design::typing::is_typing(ui.ctx()) {
        drive.say_not_open();
    }
    let area = ui.available_rect_before_wrap();
    slides(app, ui);
    // Over all of it, so it takes every click.
    let _ = ui.interact(area, egui::Id::unique("slides_no_file"), Sense::click_and_drag());
    let mut over = ui.new_child(egui::UiBuilder::new().max_rect(area));
    match none {
        NoFile::Opening { slow: false } => ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)),
        NoFile::Opening { slow: true } => {
            over.painter().rect_filled(area, 0.0, look.card);
            for (name, rect) in pages::loading_page(&mut over, look, "Opening the presentation…") {
                crate::shell::target(ui.ctx(), &name, rect);
            }
        }
        NoFile::Failed(why) => {
            let page = NotOpen { thing: Thing::Presentation, why: &why, keeps_trying: false, kept: &[] };
            let (pressed, targets) = not_open_page(&mut over, look, &page);
            for (name, rect) in targets {
                crate::shell::target(ui.ctx(), &name, rect);
            }
            use starbase_design::own_doc::Door;
            match pressed {
                Some(Act::Home) => shell.door(app, drive, Door::Open),
                Some(Act::New) => shell.door(app, drive, Door::New),
                Some(Act::Again) => drive.read_again(),
                Some(Act::Download(_)) | None => {}
            }
        }
    }
}

/// Where [`slides`] leaves which text box of the slides has the keyboard.
fn slides_box_id() -> egui::Id {
    egui::Id::unique("slides_box_with_the_keys")
}

/// The slides with all that DeckCraft draws around them. A text box that has the keyboard says so
/// when it is drawn, so one that speaks up in here is DeckCraft's.
fn slides(app: &mut SlideApp, ui: &mut Ui) {
    let speaks = |ui: &Ui| ui.ctx().output(|o| o.ime.as_ref().map(|i| i.owner));
    let above = speaks(ui);
    app.ui(ui);
    let here = speaks(ui).filter(|id| above != Some(*id));
    ui.data_mut(|d| d.insert_temp(slides_box_id(), here));
}

/// The text box of the slides (notes, outline, alt text…) that has the keyboard.
fn box_of_the_slides(ctx: &egui::Context) -> Option<egui::Id> {
    let here = ctx.data(|d| d.get_temp::<Option<egui::Id>>(slides_box_id())).flatten();
    here.filter(|id| ctx.memory(|m| m.has_focus(*id)))
}

/// Whether the keyboard is in a box of the window itself (the name, Share…). What is typed in one
/// of the slides' boxes belongs to the presentation on the page, and goes when that one goes.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
pub fn in_own_box(ctx: &egui::Context) -> bool {
    starbase_design::typing::is_typing(ctx) && box_of_the_slides(ctx).is_none()
}

/// Another presentation goes on the page: the slides' boxes are the same ones for it, so they let go
/// of the keyboard, or the next letters would go into its first slide.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
pub fn let_go(ctx: &egui::Context) {
    if let Some(id) = box_of_the_slides(ctx) {
        ctx.memory_mut(|m| m.surrender_focus(id));
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "waiting_tests.rs"]
mod tests;
