//! Card 554: the sheet and cell a box was opened on. A note, a comment or a side panel stays open
//! while the person goes to another sheet; each of them keeps one of these and asks it where its
//! sheet is now, instead of taking the sheet in front.
//!
//! A sheet is known by its uid. One that somebody changed, or that an undo brought back, can arrive
//! as a new sheet with a new uid: then by its name. Never by its place in the row of tabs.
use gridcraft_engine::core::CellRef;
use gridcraft_engine::model::Sheet;
use gridcraft_ui_egui::SheetApp;
use serde_json::{Value as Json, json};

use crate::messages::NOT_ENTERED;

#[derive(Clone, Debug, PartialEq)]
pub struct OwnSheet {
    doc: u64,
    uid: u64,
    name: String,
    /// The uid it had when the box opened: the box's widgets keep their ids (and the caret) by it.
    first: u64,
}

/// Where a box's own sheet is now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Where {
    InFront,
    /// Behind another sheet of the open file.
    Behind,
    /// It was deleted.
    SheetGone,
    /// Another file is open.
    FileGone,
    /// The sheet is in front, but the comment was deleted or another one is in its place.
    CommentGone,
    /// The person may no longer write here.
    ViewOnly,
}

impl Where {
    pub fn gone(self) -> bool {
        !matches!(self, Where::InFront | Where::Behind)
    }
}

impl OwnSheet {
    /// The sheet in front.
    pub fn in_front(app: &SheetApp) -> Option<OwnSheet> {
        let d = app.session.active()?;
        let sh = d.wb.active()?;
        let uid = sh.uid.get();
        Some(OwnSheet { doc: d.uid, uid, name: sh.name.clone(), first: uid })
    }

    /// Where it is now. Learns its new name when it was renamed, and its new uid when it came again.
    pub fn look(&mut self, app: &SheetApp) -> Where {
        let Some(d) = app.session.active().filter(|d| d.uid == self.doc) else { return Where::FileGone };
        let sheets = &d.wb.sheets;
        let at = sheets.iter().position(|sh| sh.uid.get() == self.uid).or_else(|| sheets.iter().position(|sh| sh.name == self.name));
        let Some(i) = at else { return Where::SheetGone };
        self.uid = sheets[i].uid.get();
        if self.name != sheets[i].name {
            self.name.clone_from(&sheets[i].name);
        }
        if i == d.wb.active_sheet() { Where::InFront } else { Where::Behind }
    }

    /// The sheet itself, as `look` last found it.
    pub fn of<'a>(&self, app: &'a SheetApp) -> Option<&'a Sheet> {
        app.session.active().filter(|d| d.uid == self.doc)?.wb.sheets.iter().find(|sh| sh.uid.get() == self.uid).map(|sh| &**sh)
    }

    /// For the ids of the box's widgets.
    pub fn id(&self) -> (u64, u64) {
        (self.doc, self.first)
    }
}

/// A cell on its own sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct At {
    pub sheet: OwnSheet,
    pub cell: CellRef,
}

impl At {
    /// `cell` on the sheet in front.
    pub fn in_front(app: &SheetApp, cell: CellRef) -> Option<At> {
        Some(At { sheet: OwnSheet::in_front(app)?, cell })
    }

    /// The `cell` parameter of a command, with the sheet's name when it isn't in front.
    pub fn params(&mut self, app: &SheetApp) -> Json {
        let mut p = json!({ "cell": self.cell.a1() });
        if self.sheet.look(app) != Where::InFront {
            p["sheet"] = json!(self.sheet.name);
        }
        p
    }

    /// What the box "Not entered" says about `text`, written for this cell (`what`: "note").
    fn lost(&self, why: Where, what: &str, text: &str) -> String {
        let cell = self.cell.a1();
        let why = match why {
            Where::FileGone => "Another file was opened".to_string(),
            Where::ViewOnly => "You can only view this file now".to_string(),
            Where::CommentGone => "The comment there was deleted or changed".to_string(),
            _ => format!("The sheet \"{}\" is no longer there", self.sheet.name),
        };
        format!("{why}, so your {what} on {cell} was not entered:\n\n{text}")
    }
}

/// Text whose place is gone, for [`say_lost`].
pub struct Lost<'a> {
    pub at: &'a At,
    pub why: Where,
    pub what: &'static str,
    pub text: &'a str,
}

/// Shows them all in one box "Not entered", as card 528 does for a cell. False: a dialog is open or
/// another message waits, so ask again on the next frame and keep the text until then (a message
/// that waits is thrown away by the next command that succeeds).
pub fn say_lost(app: &mut SheetApp, ctx: &egui::Context, lost: &[Lost]) -> bool {
    if lost.is_empty() {
        return true;
    }
    if app.message.is_some() || crate::input::modal_showing(ctx) {
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        return false;
    }
    let all: Vec<String> = lost.iter().map(|l| l.at.lost(l.why, l.what, l.text)).collect();
    app.message = Some((NOT_ENTERED.into(), all.join("\n\n")));
    true
}
