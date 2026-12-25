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
#[cfg(any(test, target_arch = "wasm32"))]
use {
    gridcraft_engine::model::Workbook,
    starsheets_sync::{self as sync, Change, queue::Heard},
};

use crate::messages::NOT_ENTERED;

#[derive(Clone, Debug, PartialEq)]
pub struct OwnSheet {
    doc: u64,
    uid: u64,
    name: String,
    /// The uid it had when the box opened: the box's widgets keep their ids (and the caret) by it.
    first: u64,
    /// Rows, columns or cells moved, and it can't be told where the box's cell went.
    lost: bool,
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
    /// The sheet is there, but the box's cell was deleted, or nobody can tell where it went.
    CellGone,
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
        Some(OwnSheet { doc: d.uid, uid, name: sh.name.clone(), first: uid, lost: false })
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
        if self.lost {
            Where::CellGone
        } else if i == d.wb.active_sheet() {
            Where::InFront
        } else {
            Where::Behind
        }
    }

    /// Nobody can tell where the box's cell is now.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn lose_cell(&mut self) {
        self.lost = true;
    }

    /// The sheet itself, as `look` last found it.
    pub fn of<'a>(&self, app: &'a SheetApp) -> Option<&'a Sheet> {
        app.session.active().filter(|d| d.uid == self.doc)?.wb.sheets.iter().find(|sh| sh.uid.get() == self.uid).map(|sh| &**sh)
    }

    /// Its name, as `look` last found it.
    pub fn name(&self) -> &str {
        &self.name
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

    /// Somebody else's change arrived (as for the cell being typed in, `opencell::arrived`): the
    /// box goes with its cell, so that what is typed for it never lands on a neighbour's.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn arrived(&mut self, app: &SheetApp, shown: &Workbook, change: Option<&Change>, heard: &Heard) {
        let own = &mut self.sheet;
        let Some(d) = app.session.active().filter(|d| d.uid == own.doc) else { return };
        let find =
            |wb: &Workbook| wb.sheets.iter().position(|sh| sh.uid.get() == own.uid).or_else(|| wb.sheets.iter().position(|sh| sh.name == own.name));
        let Some(was) = find(shown) else { return };
        let now = d.wb.sheets.iter().position(|sh| sh.uid.get() == own.uid).or_else(|| crate::opencell::same_sheet(shown, was, &d.wb));
        let (Some(was), Some(now)) = (shown.sheet(was), now.and_then(|i| d.wb.sheet(i))) else { return };
        let (before, after) = crate::opencell::by_others(heard, was, now);
        let before = before.as_deref().unwrap_or(was);
        let after = after.as_deref().unwrap_or(now);
        let to = if heard.own_waits {
            None
        } else if heard.edits.is_empty() {
            Some(self.cell).filter(|at| sync::cell_still_there(before, after, *at, change, &[]))
        } else {
            sync::follow(self.cell, &before.name, &heard.edits)
        };
        (own.uid, own.name) = (now.uid.get(), now.name.clone());
        match to {
            Some(cell) => self.cell = cell,
            None => own.lost = true,
        }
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
            Where::CellGone => "Somebody changed the rows or columns while you were writing".to_string(),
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
