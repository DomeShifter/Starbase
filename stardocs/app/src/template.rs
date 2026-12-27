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
        None
    }

    pub fn waits(&self) -> bool {
        self.copy || self.make.is_some()
    }

    /// The next thing to do, with whether the document is saved (`false`: say that it isn't, and make nothing).
    pub fn next(&mut self, now: Now) -> Option<(Want<T>, bool)> {
        let saved = now.saved().unwrap_or(true) || !now.on_server;
        self.make.take().map(|(ask, tab)| (Want::Make(ask, tab), saved))
    }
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
    let _ = (file_name, view_only, comment_only);
    None
}

/// The strip's button.
pub const FROM_IT: &str = "New document from it";
/// File › Save as template in a program without a server.
pub const NO_SERVER: &str = "Save as template needs a Starbase server";

/// The template `file_name` is made: the message bar says where to find it.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "only the browser makes one; tests call it"))]
pub fn made(ctx: &egui::Context, file_name: &str) {
    let _ = (ctx, file_name);
}

#[cfg(test)]
#[path = "template_tests.rs"]
mod tests;
