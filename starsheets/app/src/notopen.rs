//! Card 647: while the file the address names is not on the page (it is being read, or it can't be
//! opened), an empty spreadsheet stands there for it. It is never shown: what is typed in it would be
//! gone when the file comes, or be saved as a file nobody asked for. A page stands in its place.

use egui::Ui;
use gridcraft_ui_egui::SheetApp;
use starbase_design::ui::not_open::{Act, KeptHere, NotOpen, Thing, Why, not_open_page};
use starbase_design::ui::pages;

use crate::shell::{SaveState, SaveStatus};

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
    /// What this tab kept of it; None: not looked for yet.
    kept: Option<Vec<KeptHere>>,
    /// The sign-in had ended when it was read: the sign-ins (`account::came_back`) counted by then.
    waits: Option<u32>,
}

impl Absent {
    /// The file is being read.
    pub fn opening() -> Absent {
        Absent { state: State::Opening, stand_in: None, since: None, kept: None, waits: None }
    }

    /// It could not be.
    pub fn failed(&mut self, why: Why) {
        self.state = State::Failed(why);
        self.kept = None;
    }

    /// Whether to look for what was being typed in it when the page was last loaded again
    /// ([`Self::found`]). Not while somebody else is signed in here.
    pub fn looks_for_kept(&self) -> bool {
        self.kept.is_none() && matches!(&self.state, State::Failed(why) if *why != Why::SomebodyElse)
    }

    /// The words this tab kept of it, if any.
    pub fn found(&mut self, words: Option<String>) {
        self.kept = Some(words.into_iter().map(KeptHere::Text).collect());
    }

    /// Nobody was signed in when it was read. `times`: how often the page's person has come back.
    pub fn signed_out(&mut self, times: u32) {
        self.waits = Some(times);
    }

    /// Whether that person is signed in again since: the file is to be read now. True once.
    pub fn signed_in(&mut self, times: u32) -> bool {
        self.waits.take_if(|was| *was != times).is_some()
    }

    /// Asked for again.
    pub fn again(&mut self) {
        self.state = State::Opening;
        self.since = None;
    }

    /// What the title bar says once the file could not be opened, as in Docs and Slides: nothing here
    /// was saved, waits to be, or can be tried again. None while it is being read.
    pub fn status(&self) -> Option<SaveStatus> {
        matches!(self.state, State::Failed(_))
            .then(|| SaveStatus::new(SaveState::ViewOnly, format!("View only: {}", starbase_design::saved::NOT_OPEN)))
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
        let pass = ui.ctx().cumulative_pass_nr();
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique(STANDS_IN), pass));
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
                let page = NotOpen { thing: Thing::Spreadsheet, why, keeps_trying: false, kept: self.kept.as_deref().unwrap_or_default() };
                let (pressed, targets) = not_open_page(ui, look, &page);
                for (name, rect) in targets {
                    crate::house::target(ui.ctx(), &name, rect);
                }
                pressed
            }
        }
    }
}

const STANDS_IN: &str = "starsheets_file_not_open";

/// Whether the page of a file that isn't open is up (drawn in this pass or the one before). Printing the empty
/// spreadsheet under it would give a blank page (card 648).
pub fn stands_in(ctx: &egui::Context) -> bool {
    let drawn = ctx.data(|d| d.get_temp::<u64>(egui::Id::unique(STANDS_IN)));
    drawn.is_some_and(|pass| pass + 1 >= ctx.cumulative_pass_nr())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "notopen_tests.rs"]
mod tests;
