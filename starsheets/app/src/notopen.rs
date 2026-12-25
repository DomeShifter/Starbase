//! Card 647: while the file the address names is not on the page (it is being read, or it can't be
//! opened), an empty spreadsheet stands there for it. It is never shown: what is typed in it would be
//! gone when the file comes, or be saved as a file nobody asked for. A page stands in its place.

use egui::Ui;
use gridcraft_ui_egui::SheetApp;
use starbase_design::ui::not_open::{Act, KeptHere, NotOpen, Thing, Why, not_open_page};
use starbase_design::ui::pages;

/// A file that comes sooner than this shows no loading sign, which would only flash (seconds).
const SIGN_AFTER: f64 = 0.4;
/// Said when something is asked of the file then.
pub const NOT_OPEN: &str = "This spreadsheet isn't open, so that can't be done now.";

#[derive(Clone, Debug, PartialEq, Eq)]
enum State {
    Opening,
    Failed(Why),
}

/// The file of the address, while it is not on the page.
pub struct Absent {
    state: State,
    /// The empty spreadsheet standing there.
    stand_in: Option<u64>,
    /// When the page first said that it is opening (seconds).
    since: Option<f64>,
    kept: Vec<KeptHere>,
}

impl Absent {
    /// The file is being read.
    pub fn opening() -> Absent {
        Absent { state: State::Opening, stand_in: None, since: None, kept: Vec::new() }
    }

    /// It could not be. `kept`: what was being typed in it when the page was last reloaded.
    pub fn failed(&mut self, why: Why, kept: Option<String>) {
        self.state = State::Failed(why);
        self.kept = kept.into_iter().map(KeptHere::Text).collect();
    }

    /// Asked for again.
    pub fn again(&mut self) {
        self.state = State::Opening;
        self.since = None;
    }

    pub fn has_failed(&self) -> bool {
        matches!(self.state, State::Failed(_))
    }

    /// Whether the page still stands for the file: false once another spreadsheet is on it (one
    /// dropped or imported), which is that person's own and works as any new one.
    pub fn holds(&mut self, app: &mut SheetApp) -> bool {
        let Some(uid) = app.session.active().map(|d| d.uid) else { return true };
        let held = *self.stand_in.get_or_insert(uid) == uid;
        app.session.read_only = held;
        held
    }

    /// The engine's answer to a menu entry speaks of a spreadsheet one may only view: said right, before
    /// the message shows.
    pub fn reword(app: &mut SheetApp) {
        if let Some((_, text)) = app.message.as_mut().filter(|m| m.1.contains(gridcraft_engine::VIEW_ONLY)) {
            *text = NOT_OPEN.into();
        }
    }

    /// Draws the page where the cells would be. The button pressed, if any.
    pub fn ui(&mut self, ui: &mut Ui) -> Option<Act> {
        let look = crate::theme::look();
        match &self.state {
            State::Opening => {
                let now = ui.input(|i| i.time);
                let since = *self.since.get_or_insert(now);
                if now - since < SIGN_AFTER {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                } else {
                    for (name, rect) in pages::loading_page(ui, look, "Opening the spreadsheet…") {
                        crate::house::target(ui.ctx(), &name, rect);
                    }
                }
                None
            }
            State::Failed(why) => {
                let page = NotOpen { thing: Thing::Spreadsheet, why, keeps_trying: false, kept: &self.kept };
                let (pressed, targets) = not_open_page(ui, look, &page);
                for (name, rect) in targets {
                    crate::house::target(ui.ctx(), &name, rect);
                }
                pressed
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "notopen_tests.rs"]
mod tests;
