//! File > Make a copy (card 639): what was just typed is saved first, as for Move to bin, then the server copies the
//! file as it is saved there. Somebody who may only look has nothing to save. The copy is only made of the file that
//! was open at the click: when the saving went into another file, nothing is copied, and the person is told.
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use starbase_design::browser_file::{FOREIGN, names, reason};
use starbase_design::page_person::STATUS as OTHER_PERSON;
use starbase_design::save_rules::Page as Shown;
use starbase_design::to_bin::{FILE_LIMIT_S, Page, Saves};
use starbase_design::ui::{Confirm, Look, message_bar, not_open};

/// How long the server may take to answer before the row can be used again.
const ANSWER_LIMIT_S: f64 = 20.0;

const OFFLINE: &str = "No copy made: there is no connection to the server, so your last changes can't be saved yet. Try again when it is back.";
const SIGNED_OUT: &str = "No copy made: you're signed out. Sign in on the home screen in another tab, then try again.";
pub const FAILED: &str = "No copy made: your last changes couldn't be saved.";
const TOO_LONG: &str = "No copy made: the file isn't saved yet. Try again in a moment.";
const MOVED_ON: &str =
    "No copy made: your last changes were saved in another file, or under another name. Look at which file is open, then try again.";
const GONE: &str = "No copy made: this file was deleted, or you can't open it any more.";
const NO_ANSWER: &str = "The server didn't answer, so the copy may have been made or not. Look in Drive before you try again.";
const BEING_MADE: &str = "The copy is being made. Look for it in Drive.";
const NEWER: &str = "It has newer changes than this page shows: the file was changed somewhere else.";

/// Whether the row can be used: for everybody who sees the file itself, also who may only look at it. `version`: of
/// the file on the page, empty until it is there.
pub fn may(shown: Shown, previewing: bool, moving: bool, version: &str) -> bool {
    shown == Shown::Live && !previewing && !moving && !version.is_empty()
}

/// What the server made. No id: a big file, still being copied. `newer`: it was saved since the page read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    pub id: Option<String>,
    pub name: String,
    pub newer: bool,
}

/// The server's answer, or why there is no copy, in words.
pub fn answer(got: Result<(u16, Vec<u8>), String>) -> Result<Made, String> {
    let (code, body) = got.map_err(|why| if why == FOREIGN { format!("No copy made: {FOREIGN}.") } else { NO_ANSWER.into() })?;
    let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
    let text = |key: &str| v[key].as_str().filter(|t| !t.is_empty()).map(str::to_string);
    match code {
        200..=299 if text("id").is_some() || text("job").is_some() => {
            Ok(Made { id: text("id"), name: text("name").unwrap_or_default(), newer: v["newer"] == true })
        }
        200..=299 => Err(format!("No copy made: {FOREIGN}.")),
        401 => Err(SIGNED_OUT.into()),
        404 => Err(GONE.into()),
        OTHER_PERSON => Err(format!("No copy made. {}", not_open::SOMEBODY_ELSE)),
        // Something between the page and the server gave up waiting.
        500.. if !names(&body, &["error"]) => Err(NO_ANSWER.into()),
        _ => Err(format!("No copy made: {}", reason(code, &body))),
    }
}

/// What the page does now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Do {
    Nothing,
    /// Ask for a copy of this file, and bring the answer to [`MakeCopy::answered`] with this number.
    Copy {
        id: String,
        number: u32,
    },
    /// No copy; say why.
    Stop(&'static str),
}

/// What an answer means for the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    /// Open the copy beside this page.
    Open {
        id: String,
        name: String,
    },
    /// Say that it is there, and let the person open it.
    Offer {
        id: String,
        name: String,
        newer: bool,
    },
    Say(String),
    /// A late "no": it was already said that nothing was heard.
    Nothing,
}

/// The window over the page. Nothing can be typed meanwhile that would be missing in the copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    Saving,
    Copying,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Step {
    #[default]
    Idle,
    /// `quiet`: nothing was left to save in the frame before; two in a row are needed (`to_bin.rs` says why).
    Saving {
        quiet: bool,
    },
    Copying,
}

#[derive(Default)]
struct Run {
    step: Step,
    since: f64,
    /// Counts the choices, so that a late answer to an earlier one is known.
    number: u32,
    /// The file that was open at the click, and the count then.
    id: String,
    copies: u32,
    /// Nothing this person types is ever saved: nothing to wait for.
    viewer: bool,
}

impl Run {
    fn to(&mut self, step: Step, now: f64) {
        (self.step, self.since) = (step, now);
    }

    fn stop(&mut self, why: &'static str) -> Do {
        self.step = Step::Idle;
        Do::Stop(why)
    }
}

#[derive(Clone, Default)]
pub struct MakeCopy(Rc<RefCell<Run>>);

impl MakeCopy {
    /// Make a copy was chosen, `now` in seconds. Nothing while an earlier choice still runs.
    pub fn start(&self, now: f64, page: Page, viewer: bool) {
        let mut r = self.0.borrow_mut();
        if r.step != Step::Idle {
            return;
        }
        r.number += 1;
        (r.id, r.copies, r.viewer) = (page.id.to_string(), page.copies, viewer);
        r.to(Step::Saving { quiet: false }, now);
    }

    pub fn running(&self) -> bool {
        self.0.borrow().step != Step::Idle
    }

    /// Every frame. `draw` shows the window over the page and says what was pressed in it.
    pub fn step(&self, now: f64, page: Page, draw: impl FnOnce(Window) -> Confirm) -> Do {
        let step = self.0.borrow().step;
        let pressed = match step {
            Step::Idle => return Do::Nothing,
            Step::Saving { .. } => draw(Window::Saving),
            Step::Copying => draw(Window::Copying),
        };
        let mut r = self.0.borrow_mut();
        let waited = now - r.since;
        let Step::Saving { quiet } = step else {
            return if waited > ANSWER_LIMIT_S { r.stop(NO_ANSWER) } else { Do::Nothing };
        };
        if pressed == Confirm::Cancel {
            r.step = Step::Idle;
            return Do::Nothing;
        }
        if page.id != r.id || page.copies != r.copies {
            return r.stop(MOVED_ON);
        }
        // Before the saves: a page in a hidden tab draws nothing, and must not copy the file minutes later.
        if waited > FILE_LIMIT_S {
            return r.stop(TOO_LONG);
        }
        match if r.viewer { Saves::Done } else { page.saves } {
            Saves::Offline => r.stop(OFFLINE),
            Saves::SignedOut => r.stop(SIGNED_OUT),
            Saves::Failed => r.stop(FAILED),
            Saves::Done if quiet => {
                r.to(Step::Copying, now);
                Do::Copy { id: r.id.clone(), number: r.number }
            }
            saves => {
                r.step = Step::Saving { quiet: saves == Saves::Done };
                Do::Nothing
            }
        }
    }

    /// The server answered choice `number`.
    pub fn answered(&self, number: u32, answer: Result<Made, String>) -> Heard {
        let mut r = self.0.borrow_mut();
        let waited_for = r.step == Step::Copying && r.number == number;
        if waited_for {
            r.step = Step::Idle;
        }
        match answer {
            Ok(Made { id: Some(id), name, newer: false }) if waited_for => Heard::Open { id, name },
            Ok(Made { id: Some(id), name, newer }) => Heard::Offer { id, name, newer },
            Ok(Made { id: None, newer: true, .. }) => Heard::Say(format!("{BEING_MADE} {NEWER}")),
            Ok(Made { id: None, .. }) => Heard::Say(BEING_MADE.into()),
            Err(why) if waited_for => Heard::Say(why),
            Err(_) => Heard::Nothing,
        }
    }

    /// Every frame: [`Self::step`] with its window. Says why there is no copy; otherwise the request to send now.
    pub fn frame(&self, ctx: &egui::Context, page: Page, draw: impl FnOnce(Window) -> Confirm) -> Option<(String, u32)> {
        if !self.running() {
            return None;
        }
        // The limits are reached although nothing moves.
        ctx.request_repaint_after(Duration::from_millis(100));
        match self.step(ctx.input(|i| i.time), page, draw) {
            Do::Nothing => None,
            Do::Copy { id, number } => Some((id, number)),
            Do::Stop(why) => {
                say(ctx, why);
                None
            }
        }
    }
}

/// Opens the copy with `open_tab` (false: the browser blocked it). The copy to offer on the bar, if it isn't open.
pub fn show(ctx: &egui::Context, heard: Heard, open_tab: impl FnOnce(&str) -> bool) -> Option<(String, String, bool)> {
    match heard {
        Heard::Open { id, .. } if open_tab(&id) => None,
        Heard::Open { id, name } => Some((id, name, false)),
        Heard::Offer { id, name, newer } => Some((id, name, newer)),
        Heard::Say(words) => {
            say(ctx, &words);
            None
        }
        Heard::Nothing => None,
    }
}

/// On the bar until it is closed: nothing else on the page tells.
pub fn say(ctx: &egui::Context, words: &str) {
    message_bar::say_until_closed(ctx, "make-copy", words);
}

/// The bar with Open, for a copy that isn't open yet. With newer changes in it, it stays until it is closed.
pub fn offer(ctx: &egui::Context, name: &str, newer: bool) {
    use starbase_design::ui::editor_new::{MADE_OWNER, say_made, stem};
    if newer {
        message_bar::say_until_closed_with(ctx, MADE_OWNER, &format!("Made \u{201c}{}\u{201d}. {NEWER}", stem(name)), "Open");
    } else {
        say_made(ctx, name);
    }
}

/// Draws `window`: what was pressed, and where its Cancel is.
pub fn draw(ctx: &egui::Context, look: &Look, window: Window) -> (Confirm, Vec<egui::Rect>) {
    let (line, cancel) = match window {
        Window::Saving => ("Saving your last changes first\u{2026}", true),
        Window::Copying => ("Making a copy\u{2026}", false),
    };
    starbase_design::ui::wait_dialog_at(ctx, look, "make_copy", "Make a copy", line, cancel)
}
