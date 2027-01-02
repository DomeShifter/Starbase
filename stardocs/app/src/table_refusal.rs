//! Card 497: a table change that can't be a suggestion (a column, merged cells, a column's width)
//! is refused by the editor while Suggesting is on. Docs hides the editor's status line, so the
//! refusal is taken from it here and said in a message that stays, with a button to Editing. So is
//! a reader's copy of words that are only suggested.

use starbase_design::ui::message_bar;
use wordcraft_engine::cmd::edit::ONLY_SUGGESTED;
use wordcraft_engine::cmd::table::{ALREADY_DELETED, NOT_A_SUGGESTION};
use wordcraft_ui_egui::WordApp;

use crate::shell::Mode;

/// Who said the message, for its button.
const OWNER: &str = "table-refusal";
/// Where nobody may edit without suggesting, there is no Editing to switch to.
const ONLY_SUGGESTIONS: &str = "This table change can't be a suggestion, and this document only allows suggestions.";

/// The document the message on the screen is about.
#[derive(Default)]
pub(crate) struct TableRefusal(Option<u64>);

impl TableRefusal {
    /// Once a frame. `true`: the message's button was pressed, so switch to Editing.
    pub(crate) fn frame(&mut self, app: &mut WordApp, ctx: &egui::Context) -> bool {
        let here = app.session.document_id();
        let pressed = message_bar::take_action(ctx, OWNER);
        if self.0.is_some_and(|doc| doc != here) || (self.0.is_some() && Mode::of(app) != Mode::Suggesting) {
            message_bar::clear(ctx, OWNER);
            self.0 = None;
        }
        let said = app.status_msg.as_ref().map(|m| m.0.as_str());
        if let Some(short) = [ALREADY_DELETED, ONLY_SUGGESTED].into_iter().find(|m| said == Some(*m)) {
            app.status_msg = None;
            message_bar::say(ctx, OWNER, short, None);
        } else if said == Some(NOT_A_SUGGESTION) {
            app.status_msg = None;
            self.0 = Some(here);
            if app.session.doc.settings.protection.as_deref() == Some("trackedChanges") {
                message_bar::say_until_closed(ctx, OWNER, ONLY_SUGGESTIONS);
            } else {
                message_bar::say_until_closed_with(ctx, OWNER, NOT_A_SUGGESTION, "Switch to Editing");
            }
        }
        pressed && Mode::of(app) == Mode::Suggesting
    }
}
