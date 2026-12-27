//! Move to bin from inside an open file, step by step (card 679), the same in Sheets, Docs and Slides: whoever can't
//! take the file back is asked first, then what was just typed is saved, and only then the file goes. Anything that
//! goes wrong on the way leaves the file where it is, with the reason in words. One [`ToBin`] per page; the app tells
//! it every frame how far the saving is, and sends the requests.
use std::cell::RefCell;
use std::rc::Rc;

use crate::drive::{NO_ANSWER, SIGN_IN};
use crate::ui::{Confirm, Look};

/// How long the last edits may take in Docs and Slides, which send the whole file at once.
pub const FILE_LIMIT_S: f64 = 10.0;
/// The same in Sheets: its server writes the file after 2 s of rest, or after 30 s while anybody goes on typing.
pub const LIVE_LIMIT_S: f64 = 40.0;
/// How long the server's list may take before the person is asked without it.
const LOOK_LIMIT_S: f64 = 5.0;
/// How long the bin may take to answer before the file can be chosen again.
const GO_LIMIT_S: f64 = 20.0;

const LATE_BUT_GONE: &str = "The file is in the bin now. You can bring it back from the bin in Drive.";
const OFFLINE: &str =
    "Not moved to the bin: there is no connection to the server, so your last changes can't be saved yet. Try again when it is back.";
const FAILED: &str = "Not moved to the bin: your last changes couldn't be saved. You can still move the file to the bin from Drive.";
const TOO_LONG: &str = "Not moved to the bin: the file is still being saved, perhaps because someone is typing. Try again in a moment, or move it to the bin from Drive.";
const REFUSED: &str = "Not moved to the bin: one of your last changes was not saved. Look at what is on the page, then try again.";
const COPIED: &str =
    "Not moved to the bin: your last changes were saved in another file, or under another name. Look at which file is open, then try again.";
/// Something half-written is open that isn't part of the file yet; `what`: "a comment".
pub fn half_written(what: &str) -> String {
    format!("Not moved to the bin: you are still writing {what}. Finish or cancel it, then try again.")
}

/// How far the page is with what was typed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Saves {
    #[default]
    Done,
    Coming,
    Offline,
    SignedOut,
    Failed,
}

/// The page as it is in this frame. `copies` and `refused` only ever count up: what was typed went into another file
/// (a copy beside this one), or was not taken at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Page<'a> {
    pub id: &'a str,
    pub saves: Saves,
    pub copies: u32,
    pub refused: u32,
}

/// What the page does now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Do {
    Nothing,
    /// Send this file to the bin, and bring the answer to [`ToBin::answered`] with this number.
    Bin {
        id: String,
        number: u32,
    },
    /// It stays; say why.
    Stop(&'static str),
}

/// What the bin's answer means for the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    /// It is in the bin: go to Drive.
    Leave,
    Say(String),
    /// An answer to an earlier choice that was already said to have failed.
    Nothing,
}

/// The window over the page. While one is open nothing can be typed that would not go with the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    /// Title, sentence, button.
    Question([&'static str; 3]),
    Saving,
    Going,
}

/// Whether this person can bring the file back from the bin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Back {
    Yes,
    No,
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Step {
    #[default]
    Idle,
    /// The server's list is asked for: may this person take it back?
    Looking,
    Asking(Back),
    /// `quiet`: nothing was left to save in the frame before. Two in a row are needed, as an edit made by the click
    /// itself is only seen by the saving in the next frame.
    Saving {
        quiet: bool,
    },
    Going,
}

#[derive(Default)]
struct Run {
    step: Step,
    /// When this step began, in seconds.
    since: f64,
    /// Counts the choices, so that an answer to an earlier one is known.
    number: u32,
    limit: f64,
    /// The file that was open at the click, and the counts then.
    id: String,
    copies: u32,
    refused: u32,
    /// The bin said yes. The page can still be here: the browser asked, and Stay was pressed.
    gone: bool,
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
pub struct ToBin(Rc<RefCell<Run>>);

impl ToBin {
    /// Move to bin was chosen, `now` in seconds. A number: the server's list is needed first ([`Self::looked`]).
    /// `own`: the file is in this person's own Drive. Nothing while an earlier choice still runs.
    pub fn start(&self, now: f64, page: Page, limit: f64, own: bool) -> Option<u32> {
        let mut r = self.0.borrow_mut();
        if r.step != Step::Idle {
            return None;
        }
        r.number += 1;
        r.gone = false;
        (r.limit, r.id, r.copies, r.refused) = (limit, page.id.to_string(), page.copies, page.refused);
        r.to(if own { Step::Saving { quiet: false } } else { Step::Looking }, now);
        (!own).then_some(r.number)
    }

    /// The server's file list (`GET api/files`), or nothing when it could not be read.
    pub fn looked(&self, now: f64, number: u32, list: Option<&str>) {
        let mut r = self.0.borrow_mut();
        if r.step == Step::Looking && r.number == number {
            let step = match list.map_or(Back::Unknown, |l| may_put_back(l, &r.id)) {
                Back::Yes => Step::Saving { quiet: false },
                back => Step::Asking(back),
            };
            r.to(step, now);
        }
    }

    /// Whether anything of it is still to come: the page keeps drawing, and takes no typing.
    pub fn running(&self) -> bool {
        self.0.borrow().step != Step::Idle
    }

    /// Every frame, `now` in seconds. `draw` shows the window over the page and says what was pressed in it.
    pub fn step(&self, now: f64, page: Page, draw: impl FnOnce(Window) -> Confirm) -> Do {
        let step = self.0.borrow().step;
        let answer = match step {
            Step::Idle => return Do::Nothing,
            Step::Asking(Back::No) => draw(Window::Question(["Move to bin?", "Only the owner can bring this file back.", "Move to bin"])),
            Step::Asking(_) => draw(Window::Question(["Move to bin?", "You may not be able to bring this file back yourself.", "Move to bin"])),
            Step::Looking | Step::Saving { .. } => draw(Window::Saving),
            Step::Going => draw(Window::Going),
        };
        let mut r = self.0.borrow_mut();
        let waited = now - r.since;
        if step == Step::Going {
            let why = if r.gone { LATE_BUT_GONE } else { NO_ANSWER };
            return if waited > GO_LIMIT_S { r.stop(why) } else { Do::Nothing };
        }
        if answer == Confirm::Cancel {
            r.step = Step::Idle;
            return Do::Nothing;
        }
        if page.id != r.id || page.copies != r.copies {
            return r.stop(COPIED);
        }
        if page.refused != r.refused {
            return r.stop(REFUSED);
        }
        match step {
            Step::Looking if waited > LOOK_LIMIT_S => r.to(Step::Asking(Back::Unknown), now),
            Step::Asking(_) if answer == Confirm::Yes => r.to(Step::Saving { quiet: false }, now),
            // First of all: a page in a hidden tab draws nothing, and must not bin the file minutes later.
            Step::Saving { .. } if waited > r.limit => return r.stop(TOO_LONG),
            Step::Saving { quiet } => match page.saves {
                Saves::Offline => return r.stop(OFFLINE),
                Saves::SignedOut => return r.stop(SIGN_IN),
                Saves::Failed => return r.stop(FAILED),
                Saves::Done if quiet => {
                    r.to(Step::Going, now);
                    return Do::Bin { id: r.id.clone(), number: r.number };
                }
                saves => r.step = Step::Saving { quiet: saves == Saves::Done },
            },
            _ => {}
        }
        Do::Nothing
    }

    /// Move to bin was chosen: [`Self::start`], with the server's list read from `list_url` when it is needed. `folder`
    /// is the file's, `me` the person's username.
    pub fn begin(&self, ctx: &egui::Context, page: Page, limit: f64, folder: &str, me: Option<&str>, list_url: &str) {
        let own = me.is_some_and(|me| !me.is_empty() && folder.split('/').next() == Some(me));
        if let Some(number) = self.start(ctx.input(|i| i.time), page, limit, own) {
            let (this, ctx) = (self.clone(), ctx.clone());
            crate::drive::read_list(list_url, move |list| {
                this.looked(ctx.input(|i| i.time), number, list.as_deref());
                ctx.request_repaint();
            });
        }
        ctx.request_repaint();
    }

    /// Every frame, while [`Self::running`]: [`Self::step`], and the request to the bin when it is time for it.
    /// `files` is the address of the server's files; `say` shows words; `leave` clears the page's own question
    /// about unsaved changes before it goes to `home`.
    pub fn frame(
        &self,
        ctx: &egui::Context,
        page: Page,
        draw: impl FnOnce(Window) -> Confirm,
        (files, home): (&str, &str),
        say: impl Fn(String) + 'static,
        leave: impl FnOnce() + 'static,
    ) {
        if !self.running() {
            return;
        }
        // The limits are reached although nothing moves.
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        match self.step(ctx.input(|i| i.time), page, draw) {
            Do::Nothing => {}
            Do::Stop(why) => say(why.into()),
            Do::Bin { id, number } => {
                let (this, ctx) = (self.clone(), ctx.clone());
                crate::drive::move_to_bin_then_go(&format!("{files}/{id}"), home, move |answer| {
                    ctx.request_repaint();
                    match this.answered(number, answer) {
                        Heard::Leave => {
                            leave();
                            return true;
                        }
                        Heard::Say(words) => say(words),
                        Heard::Nothing => {}
                    }
                    false
                });
            }
        }
    }

    /// The bin answered choice `number`.
    pub fn answered(&self, number: u32, answer: Result<(), String>) -> Heard {
        let mut r = self.0.borrow_mut();
        let waited_for = r.step == Step::Going && r.number == number;
        if waited_for {
            r.gone = answer.is_ok();
            r.step = if r.gone { Step::Going } else { Step::Idle };
        }
        match answer {
            Ok(()) if waited_for => Heard::Leave,
            // The person was told that it may be in the bin, and may be typing again: the page stays.
            Ok(()) => Heard::Say(LATE_BUT_GONE.into()),
            Err(e) if waited_for && (e == NO_ANSWER || e == SIGN_IN) => Heard::Say(e),
            Err(e) if waited_for => Heard::Say(format!("Not moved to the bin: {e}")),
            Err(_) => Heard::Nothing,
        }
    }
}

/// Says why the file is not in the bin on the bar, until it is closed: nothing else on the page tells. Docs and Slides
/// have no sign-in window, so the words say where to sign in.
pub fn say(ctx: &egui::Context, words: &str) {
    let signed_out = "Not moved to the bin: you're signed out. Sign in on the home screen in another tab, then try again.";
    crate::ui::message_bar::say_until_closed(ctx, "tobin", if words == SIGN_IN { signed_out } else { words });
}

/// Draws `window`: what was pressed, and where its buttons are (Cancel first), for test hooks.
pub fn draw(ctx: &egui::Context, look: &Look, window: Window) -> (Confirm, Vec<egui::Rect>) {
    match window {
        Window::Question([title, line, action]) => crate::ui::confirm_dialog_at(ctx, look, "tobin", title, line, action),
        Window::Saving => crate::ui::wait_dialog_at(ctx, look, "tobin_wait", "Move to bin", "Saving your last changes first\u{2026}", true),
        Window::Going => crate::ui::wait_dialog_at(ctx, look, "tobin_wait", "Move to bin", "Moving the file to the bin\u{2026}", false),
    }
}

/// From the server's list: taking a file back from the bin asks for the right to edit in the folder it goes back to,
/// not only in the file. The server decides; this only tells whether to ask first.
fn may_put_back(list: &str, id: &str) -> Back {
    let v: serde_json::Value = serde_json::from_str(list).unwrap_or_default();
    let Some(file) = v["files"].as_array().and_then(|f| f.iter().find(|f| f["id"] == id)) else { return Back::Unknown };
    // Without accounts there is one Drive, and everything in it is this person's.
    let Some(folders) = v["folder_info"].as_object() else { return Back::Yes };
    let folder = file["folder"].as_str().unwrap_or_default();
    match folders.get(folder).and_then(|f| f["role"].as_str()) {
        Some("owner") => Back::Yes,
        // A folder of the server's own disks that somebody else linked: the list doesn't tell.
        Some("edit") if folder.split('/').nth(1) == Some("starbase-mounts") => Back::Unknown,
        Some("edit") => Back::Yes,
        // Not listed: the file was shared by itself, not with its folder.
        _ => Back::No,
    }
}

#[cfg(test)]
#[path = "to_bin_tests.rs"]
mod tests;
