//! Card 629: templates in Docs. File › Save as template, the strip above an open template, and
//! what waits until the document is saved: both are made of the file on the server, so what is on
//! screen is saved first. No browser in here, so the rules are tested on the desktop.

use starbase_design::ui::new_dialog::NewAsk;

/// What the document's saves look like at this moment.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    /// A save is on its way.
    pub busy: bool,
    /// The last one failed, and what it held is not on the server.
    pub failing: bool,
    /// The file is on the server.
    pub on_server: bool,
    /// Nothing on screen has to be saved.
    pub clean: bool,
}

impl Now {
    /// Saved (`true`), not saved and not about to be (`false`), or not known yet.
    fn saved(self) -> Option<bool> {
        if self.busy {
            None
        } else if self.failing {
            Some(false)
        } else {
            self.clean.then_some(self.on_server)
        }
    }
}

/// What is made once the document is saved: File › Make a copy, and the New popup's request with the
/// tab it opened (`T`).
#[derive(Debug, PartialEq)]
pub enum Want<T> {
    Copy,
    Make(NewAsk, Option<T>),
}

pub struct AfterSave<T> {
    copy: bool,
    make: Option<(NewAsk, Option<T>)>,
}

impl<T> Default for AfterSave<T> {
    fn default() -> Self {
        AfterSave { copy: false, make: None }
    }
}

impl<T> AfterSave<T> {
    pub fn copy(&mut self) {
        self.copy = true;
    }

    pub fn make(&mut self, ask: NewAsk, tab: Option<T>) {
        self.make = Some((ask, tab));
    }

    /// The popup no longer waits for its request: it is not sent any more.
    pub fn forget_make(&mut self) -> Option<(NewAsk, Option<T>)> {
        self.make.take()
    }

    pub fn waits(&self) -> bool {
        self.copy || self.make.is_some()
    }

    /// The next thing to do, with whether the document is saved (`false`: say that it isn't, and make nothing).
    pub fn next(&mut self, now: Now) -> Option<(Want<T>, bool)> {
        if !self.waits() {
            return None;
        }
        let saved = now.saved()?;
        if std::mem::take(&mut self.copy) {
            return Some((Want::Copy, saved));
        }
        self.make.take().map(|(ask, tab)| (Want::Make(ask, tab), saved))
    }
}

/// Whether what is on screen is saved at the click itself: with the new document's tab in front there is no next frame.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "only the browser saves to a server; tests call it"))]
pub fn save_at_click(typed: bool, on_server: bool, busy: bool) -> bool {
    // Typed since: it waits its turn behind the save on its way. Nothing typed: that save (the first one) is enough.
    typed || (!on_server && !busy)
}

/// Whether `ask` is made of the open document, so that its save comes first. `from_page`: the window was opened for it
/// (Save as template, the strip's button); its file may have become a "(conflicted copy)" with another id since.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "only the browser makes one; tests call it"))]
pub fn is_of_open_file(ask: &NewAsk, from_page: bool, open: Option<&str>) -> bool {
    let _ = from_page;
    ask.as_template || open.is_some_and(|id| ask.template == starbase_design::ui::new_dialog::Purpose::file_key(id))
}

/// `ask`, for the file the open document is by now: a `.doc` is one of ours only since its save, and a save over
/// somebody else's change became a "(conflicted copy)".
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "only the browser makes one; tests call it"))]
pub fn of_open_file(mut ask: NewAsk, id: &str) -> NewAsk {
    ask.template = starbase_design::ui::new_dialog::Purpose::file_key(id);
    ask
}

/// The popup's words when the document could not be saved first.
pub fn not_saved(as_template: bool) -> &'static str {
    if as_template {
        "This document isn't saved yet, so no template was made. Your changes are still here."
    } else {
        "This template isn't saved yet, so no document was made. Your changes are still here."
    }
}

/// The words above an open template; `None` for any other document.
pub fn strip_words(file_name: &str, view_only: bool, comment_only: bool) -> Option<&'static str> {
    file_name.to_lowercase().ends_with(starbase_templates::names::TEMPLATE_ENDING).then_some(if view_only {
        "This is a template. You can only view it."
    } else if comment_only {
        "This is a template. You can comment on it, not change it."
    } else {
        "This is a template."
    })
}

/// The strip's button.
pub const FROM_IT: &str = "New document from it";
/// File › Save as template in a program without a server.
pub const NO_SERVER: &str = "Save as template needs a Starbase server";

/// The template `file_name` is made: the message bar says where to find it.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "only the browser makes one; tests call it"))]
pub fn made(ctx: &egui::Context, file_name: &str) {
    let words = starbase_design::ui::new_dialog::template_saved(starbase_design::ui::editor_new::stem(file_name));
    starbase_design::ui::message_bar::say_until_closed(ctx, "template", &words);
}

#[cfg(test)]
#[path = "template_tests.rs"]
mod tests;
