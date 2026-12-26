//! "This spreadsheet isn't open": the whole page an app shows in place of a file (or board, or
//! notebook) that its address names and that can't be opened. There is nothing to type into there:
//! it could not be saved.
//!
//! The words never claim more than is known. A file that is gone and one that isn't shared with this
//! person get the same words, as the server gives a person without access the same answer for both:
//! the page must not tell somebody that a file exists. A server that can't be reached says nothing
//! about the file at all.

use super::{Look, copyable, secondary_button, sentence, status_page};
use crate::current::{space, text};
use egui::{Rect, RichText, Ui};

/// What the address names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    Spreadsheet,
    Document,
    Presentation,
    Board,
    Notebook,
}

impl Thing {
    pub fn word(self) -> &'static str {
        match self {
            Thing::Spreadsheet => "spreadsheet",
            Thing::Document => "document",
            Thing::Presentation => "presentation",
            Thing::Board => "board",
            Thing::Notebook => "notebook",
        }
    }

    /// The button that leads away from here.
    fn home(self) -> &'static str {
        match self {
            Thing::Board => "All boards",
            Thing::Notebook => "Open Notes",
            _ => "Open Drive",
        }
    }

    fn new_words(self) -> Option<&'static str> {
        match self {
            Thing::Spreadsheet => Some("New spreadsheet"),
            Thing::Document => Some("New document"),
            Thing::Presentation => Some("New presentation"),
            Thing::Board | Thing::Notebook => None,
        }
    }
}

/// Said of [`Why::SomebodyElse`].
pub const SOMEBODY_ELSE: &str = "Somebody else is signed in on this browser now: sign in as yourself again, or reload the page to go on as them.";

/// Why it isn't open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// The server has nothing there for this person: it is gone, or not shared with them. Which of
    /// the two is not known.
    NotHere,
    /// The server can't be reached: nothing is known about the file.
    Away,
    /// The server answered that it can't give it now, and what it said.
    Trouble(String),
    /// Another person is signed in on this browser now: the answer was theirs, and says nothing to
    /// the person whose page this is.
    SomebodyElse,
    /// It came, and could not be read.
    Damaged,
    /// Something else, in the app's own words.
    Said(String),
}

impl Why {
    /// What the server's refusal means. Only 403 and 404 say something about the file.
    pub fn refused(status: u16, reason: &str) -> Why {
        match status {
            403 | 404 => Why::NotHere,
            _ => Why::Trouble(reason.to_string()),
        }
    }

    /// Asking again can help.
    pub fn may_pass(&self) -> bool {
        matches!(self, Why::Away | Why::Trouble(_) | Why::SomebodyElse)
    }

    pub fn line(&self, thing: Thing) -> String {
        let word = thing.word();
        match self {
            Why::NotHere => "It may have been deleted, or it isn't shared with you. Look in the Bin, or ask whoever gave you the link.".into(),
            Why::Away => format!("The server can't be reached just now. That says nothing about the {word}: it may well be there."),
            Why::Trouble(said) => format!("The server couldn't give this {word} just now ({said}). It may well be there."),
            Why::SomebodyElse => SOMEBODY_ELSE.into(),
            Why::Damaged => format!("The file is damaged, or isn't really a {word}. Its version history may have an older one."),
            Why::Said(why) => why.clone(),
        }
    }
}

/// What this browser still holds for the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeptHere {
    /// A copy of the file with changes that never reached the server, to download: when it is from.
    Copy(String),
    /// Words that were being typed: shown, to select and copy.
    Text(String),
}

/// A button of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// To Drive, the list of boards, or Notes.
    Home,
    New,
    Again,
    /// Download the kept copy of this place in the list.
    Download(usize),
}

pub struct NotOpen<'a> {
    pub thing: Thing,
    pub why: &'a Why,
    /// The app asks again by itself: said, and no "Try again".
    pub keeps_trying: bool,
    pub kept: &'a [KeptHere],
}

impl NotOpen<'_> {
    pub fn heading(&self) -> String {
        format!("This {} isn't open", self.thing.word())
    }

    fn acts(&self) -> Vec<(Act, &'static str)> {
        let mut acts = Vec::new();
        if self.why.may_pass() && !self.keeps_trying {
            acts.push((Act::Again, "Try again"));
        }
        acts.push((Act::Home, self.thing.home()));
        // Storage that is away for a moment can look the same: asking again may still help.
        if *self.why == Why::NotHere && !self.keeps_trying {
            acts.push((Act::Again, "Try again"));
        }
        if !self.why.may_pass()
            && let Some(new) = self.thing.new_words()
        {
            acts.push((Act::New, new));
        }
        acts
    }
}

/// Draws the page over everything in `area` of `ui`. Returns the button pressed, and named
/// rectangles for the test hook (`page:not-open`, `page:not-open:home`, …).
pub fn not_open_page(ui: &mut Ui, look: &Look, page: &NotOpen<'_>) -> (Option<Act>, Vec<(String, Rect)>) {
    let area = ui.available_rect_before_wrap();
    ui.painter().rect_filled(area, 0.0, look.card);
    let mut targets = vec![("page:not-open".to_string(), area)];
    let mut pressed = None;
    let mut line = page.why.line(page.thing);
    if page.keeps_trying && page.why.may_pass() {
        line.push_str(" Starbase keeps trying.");
    }
    egui::ScrollArea::vertical().id_salt("not_open_page").auto_shrink([false, false]).show(ui, |ui| {
        let acts = page.acts();
        let labels: Vec<(&str, bool)> = acts.iter().enumerate().map(|(i, a)| (a.1, i == 0)).collect();
        let buttons = status_page(ui, look, None, &page.heading(), &line, &labels);
        for ((act, _), r) in acts.iter().zip(&buttons) {
            let name = match act {
                Act::Again => "again",
                Act::New => "new",
                _ => "home",
            };
            targets.push((format!("page:not-open:{name}"), r.rect));
            if r.clicked() {
                pressed = Some(*act);
            }
        }
        if page.kept.is_empty() {
            return;
        }
        ui.add_space(space::XL);
        ui.vertical_centered(|ui| {
            ui.set_max_width(ui.available_width().min(560.0));
            ui.label(RichText::new("Kept in this browser, and not on the server").size(text::BODY).strong().color(look.text));
            for (i, kept) in page.kept.iter().enumerate() {
                ui.add_space(space::S);
                match kept {
                    KeptHere::Copy(when) => {
                        ui.add(copyable(RichText::new(when).size(text::BODY).color(look.dim)));
                        ui.add_space(space::XS);
                        let r = ui.add(secondary_button(look, "Download"));
                        targets.push((format!("page:not-open:kept:{i}"), r.rect));
                        if r.clicked() {
                            pressed = Some(Act::Download(i));
                        }
                    }
                    KeptHere::Text(words) => {
                        let r = sentence(ui, look, words);
                        targets.push((format!("page:not-open:kept:{i}"), r.rect));
                    }
                }
            }
        });
    });
    (pressed, targets)
}

#[cfg(test)]
#[path = "not_open_tests.rs"]
mod tests;
