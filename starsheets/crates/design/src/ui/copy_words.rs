//! What Photos and Drive say about copying pictures of others into a folder of one's own (card 586):
//! the job bar while it copies and when it has ended, and the question about pictures that are in that
//! folder already. The words are here, so that both apps say the same.

use super::job_bar::{JobBar, JobRow, JobState, gb_words, thousands};
use super::{Look, question_dialog_later};
use crate::current::{space, text};
use egui::{RichText, Ui};

/// What a bar offers to click ("Undo" is never one of them).
pub const OPEN_FOLDER: &str = "Open folder";
pub const CHOOSE: &str = "Choose";
const CANCEL: &str = "Cancel";
const AGAIN: &str = "Copy them all again: you will be asked about the ones already there.";
const ASK: &str = "Skip them or copy them anyway?";

/// A copy that is on its way.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CopyRun {
    /// The folder's name.
    pub place: String,
    pub total: usize,
    pub done: usize,
    /// It hasn't begun: another copy runs, or big moves hold the places.
    pub waiting: bool,
    pub cancelling: bool,
    pub reloaded: bool,
}

/// Why a copy stopped before its end.
#[derive(Clone, Debug, PartialEq)]
pub enum CopyStop {
    /// Checked before the first one: bytes needed, bytes free.
    NoRoom(u64, u64),
    DiskFull,
    FolderGone,
    /// The server couldn't read who shares what.
    Unsure,
    /// The server lost the thread of it: it goes on when the server starts again, unless it is cancelled.
    Stalled,
    /// In the server's own words.
    Other(String),
}

/// A copy that has ended.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CopyEnd {
    pub place: String,
    pub cancelled: bool,
    pub stop: Option<CopyStop>,
    pub total: usize,
    pub copied: usize,
    /// In the folder already, and nobody has said what to do with them.
    pub there: usize,
    /// In the folder already, and skipped.
    pub skipped: usize,
    /// Refused: the picture's name ("" when it isn't known here) and the server's reason.
    pub refused: Vec<(String, String)>,
    /// Not asked for at all: from a shared album, only to look at.
    pub left_out: usize,
    /// Some may have been left out like that: this page lost the count.
    pub maybe_left_out: bool,
    /// Left out by the server: in the person's own Locked folder.
    pub locked: usize,
    /// Photos shows the folder.
    pub in_photos: bool,
}

/// "1 picture", "12 pictures".
fn pictures(n: usize) -> String {
    format!("{} picture{}", thousands(n), if n == 1 { "" } else { "s" })
}

fn bar(state: JobState, title: String, detail: String) -> JobBar {
    JobBar {
        state,
        title,
        detail: (!detail.is_empty()).then_some(detail),
        warn: false,
        action: None,
        progress: None,
        refused: vec![],
        sweep: false,
        rows: vec![],
        close: false,
    }
}

/// The bar of one running copy.
pub fn copy_run_words(c: &CopyRun, app: &str) -> JobBar {
    let title = if c.waiting {
        format!("Copying {} to {}", pictures(c.total), c.place)
    } else {
        format!("Copying {} of {} to {}", thousands(c.done), thousands(c.total), c.place)
    };
    let detail = if c.cancelling {
        "Cancelling\u{2026}".to_string()
    } else if c.waiting {
        "Waiting to copy. Another move or copy is running.".to_string()
    } else if c.reloaded {
        "Still running. Reloading the page didn't stop it.".to_string()
    } else {
        format!("You can keep using {app}.")
    };
    JobBar {
        action: (!c.cancelling).then(|| CANCEL.to_string()),
        progress: (!c.waiting).then(|| c.done as f32 / c.total.max(1) as f32),
        sweep: c.waiting,
        ..bar(JobState::Running, title, detail)
    }
}

/// One card for several copies: a line for each.
pub fn copy_runs_words(runs: &[CopyRun]) -> JobBar {
    let row = |c: &CopyRun| JobRow {
        label: format!("{} to {}", pictures(c.total), c.place),
        status: if c.cancelling {
            "Cancelling\u{2026}".to_string()
        } else if c.waiting {
            "Waiting to copy".to_string()
        } else {
            format!("{} of {}", thousands(c.done), thousands(c.total))
        },
        action: (!c.cancelling).then(|| CANCEL.to_string()),
    };
    let title = format!("Copying {}", pictures(runs.iter().map(|c| c.total).sum()));
    let detail = "The next one starts when another move or copy ends.".to_string();
    JobBar { rows: runs.iter().map(row).collect(), ..bar(JobState::Running, title, detail) }
}

/// A refusal in the few words that fit beside a name.
fn why_words(why: &str) -> String {
    let short = [
        ("only look at it", "You can't copy it"),
        ("already yours", "Already yours"),
        ("couldn't be read", "Couldn't be read"),
        ("kept changing", "Kept changing"),
        ("too long", "Name too long"),
        ("couldn't be put", "Couldn't be saved"),
        ("being moved", "Is being moved"),
    ];
    short.iter().find(|(has, _)| why.contains(has)).map_or("Couldn't be copied", |(_, w)| w).to_string()
}

/// The bar of a copy that has ended: what is where now, what isn't and why.
pub fn copy_end_words(c: &CopyEnd) -> JobBar {
    let place = &c.place;
    let copied = format!("{} copied to {place}", pictures(c.copied));
    let nothing = "Nothing was copied".to_string();
    let title = if c.copied > 0 { copied } else { nothing.clone() };
    let not = |n: usize| if n == 1 { "1 wasn't copied".to_string() } else { format!("{} weren't copied", thousands(n)) };
    let rest = c.total.saturating_sub(c.copied);
    let open = (c.copied > 0).then(|| OPEN_FOLDER.to_string());
    if c.cancelled {
        let detail = match c.copied {
            0 => "Nothing was copied.".to_string(),
            1 => format!("1 picture is in {place}. {}.", not(rest)),
            n => format!("{} are in {place}. {}.", pictures(n), not(rest)),
        };
        return JobBar { action: open, ..bar(JobState::Cancelled, "Cancelled".into(), detail) };
    }
    if let Some(stop) = &c.stop {
        let some = c.copied > 0;
        let (title, detail) = match stop {
            CopyStop::NoRoom(needed, free) if !some => {
                (nothing, format!("There isn't enough free space. It needs {} and {} is free.", gb_words(*needed), gb_words(*free)))
            }
            CopyStop::NoRoom(..) | CopyStop::DiskFull if some => (title, format!("{}: there isn't enough free space. {AGAIN}", not(rest))),
            CopyStop::NoRoom(..) | CopyStop::DiskFull => (nothing, "There isn't enough free space.".into()),
            CopyStop::FolderGone => {
                let what = match c.copied {
                    0 => "Nothing was copied.".to_string(),
                    1 => format!("1 copy was already in it; {}.", not(rest)),
                    n => format!("{} copies were already in it; {}.", thousands(n), not(rest)),
                };
                ("Copying stopped".into(), format!("The folder {place} is gone, or no longer yours to change. {what}"))
            }
            CopyStop::Stalled => {
                let words = "Starbase couldn't save that it stopped. The rest is copied the next time Starbase starts, unless you close this.";
                (if some { title } else { "Copying stopped".into() }, if some { format!("Then it stopped. {words}") } else { words.into() })
            }
            CopyStop::Unsure if some => (title, format!("Then it stopped: the server couldn't check what you may copy. {}. {AGAIN}", not(rest))),
            CopyStop::Unsure => (nothing, "The server couldn't check what you may copy. Try again.".into()),
            CopyStop::Other(words) if some => (title, format!("{}. {}. {AGAIN}", words.trim_end_matches('.'), not(rest))),
            CopyStop::Other(words) => (nothing, words.clone()),
        };
        // A folder that is gone can't be opened.
        let action = open.filter(|_| *stop != CopyStop::FolderGone);
        return JobBar { warn: true, close: true, action, ..bar(JobState::Finished, title, detail) };
    }
    if c.there > 0 {
        let (title, detail) = match (c.copied, c.there) {
            (0, 1) if c.total == 1 => (format!("This picture is already in {place}"), "Skip it or copy it anyway?".to_string()),
            (0, n) if n == c.total => (format!("All {} are already in {place}", thousands(n)), ASK.to_string()),
            (_, 1) => (title, "1 is already there. Skip it or copy it anyway?".to_string()),
            (_, n) => (title, format!("{} are already there. {ASK}", thousands(n))),
        };
        return JobBar { warn: true, close: true, action: Some(CHOOSE.into()), ..bar(JobState::Finished, title, detail) };
    }
    let mut detail: Vec<String> = Vec::new();
    match c.skipped {
        0 => {}
        1 => detail.push("1 was already there and was skipped.".into()),
        n => detail.push(format!("{} were already there and were skipped.", thousands(n))),
    }
    let refused = c.refused.len();
    let not_shared = c.refused.iter().all(|(_, why)| why.contains("only look at it"));
    if refused > 0 && refused == c.total && not_shared {
        detail.push(if refused == 1 {
            "This picture is no longer shared with you, or only to look at.".into()
        } else {
            "These pictures are no longer shared with you, or only to look at.".into()
        });
    } else if refused > 0 {
        let why = if not_shared && c.skipped == 0 { ": no longer shared with you, or only to look at" } else { "" };
        detail.push(format!("{} couldn't be copied{why}.", thousands(refused)));
    }
    if c.left_out > 0 {
        detail.push(format!("{} left out: from a shared album, only to look at.", thousands(c.left_out)));
    } else if c.maybe_left_out {
        detail.push("Pictures from a shared album, only to look at, may have been left out.".into());
    }
    if c.locked > 0 {
        detail.push(format!("{} left out: in your Locked folder.", thousands(c.locked)));
    }
    if c.copied > 0 && !c.in_photos {
        detail.push("Photos doesn't show this folder. The pictures are in Drive.".into());
    }
    let warn = refused + c.left_out + c.locked > 0 || c.maybe_left_out;
    let named = c.refused.iter().filter(|(name, _)| !name.is_empty());
    JobBar {
        warn,
        close: warn,
        action: (c.copied + c.skipped > 0).then(|| OPEN_FOLDER.to_string()),
        refused: named.map(|(name, why)| (name.clone(), why_words(why))).collect(),
        ..bar(JobState::Finished, title, detail.join(" "))
    }
}

/// What a person says to the question about pictures that are there already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyAnswer {
    /// Still open.
    Open,
    Again,
    Skip,
    /// Escape or a click outside: nothing is answered, the bar keeps asking.
    Later,
}

/// The question's title, its line, and what its filled button says.
pub fn copy_question_words(c: &CopyEnd) -> (String, String, &'static str) {
    let place = &c.place;
    let title = match c.there {
        1 if c.total == 1 => format!("This picture is already in {place}"),
        n if n == c.total => format!("All {} are already in {place}", thousands(n)),
        1 => format!("1 of these is already in {place}"),
        n => format!("{} of these are already in {place}", thousands(n)),
    };
    let done = match c.copied {
        _ if c.total == 1 => String::new(),
        0 => "Nothing has been copied. ".to_string(),
        1 => "1 picture was copied. ".to_string(),
        n => format!("{} were copied. ", pictures(n)),
    };
    let what = if c.there == 1 { "it" } else { "these" };
    (title, format!("{done}Copy anyway adds {what} a second time; nothing is replaced."), if c.there == 1 { "Skip it" } else { "Skip them" })
}

/// Asks what to do with the pictures that are in the folder already; `there`: (the picture's name, the name of
/// the one that is there). Also returns the places of the two buttons: Copy anyway, Skip.
pub fn copy_question(ctx: &egui::Context, look: &Look, c: &CopyEnd, there: &[(String, String)]) -> (CopyAnswer, Vec<egui::Rect>) {
    let (title, line, skip) = copy_question_words(c);
    let (picked, rects, closed) = question_dialog_later(ctx, look, "copy-there", &title, &line, "Copy anyway", skip, |ui: &mut Ui| {
        if c.total == 1 && there.iter().all(|(a, b)| a == b) {
            return;
        }
        ui.add_space(space::S);
        for (name, other) in there.iter().take(5) {
            let row = if other.is_empty() || other == name { name.clone() } else { format!("{name} (as {other})") };
            ui.add(super::copyable(RichText::new(row).size(text::BODY).color(look.text)).truncate());
        }
        if there.len() > 5 {
            ui.label(RichText::new(format!("and {} more", thousands(there.len() - 5))).size(text::BODY).color(look.dim));
        }
    });
    let answer = match picked {
        Some(0) => CopyAnswer::Again,
        Some(_) => CopyAnswer::Skip,
        None if closed => CopyAnswer::Later,
        None => CopyAnswer::Open,
    };
    (answer, rects)
}

#[cfg(test)]
#[path = "copy_words_tests.rs"]
mod tests;
