//! Comments the Google Sheets way: a cell with a comment has an orange corner (GridCraft draws
//! it); hovering over it or selecting it shows the thread beside the cell on the shared thread
//! card (design `ui::comment_thread`, card 113): who wrote each part, a Resolve tick, a ⋮ menu
//! (Edit, Delete) and a Reply box, each shown only as `comment_rule` allows. Insert › Comment
//! (Ctrl+Alt+M) opens an empty card to write a new one. Everything runs GridCraft's `review.*`
//! commands, so comments are undoable, live-synced and saved in the .xlsx as threaded comments.

use egui::{Align2, Rect, Ui};
use gridcraft_engine::core::CellRef;
use gridcraft_engine::model::Comment;
use gridcraft_engine::model::threads::threads_mark;
use gridcraft_ui_egui::SheetApp;
use serde_json::json;
use starbase_design::Role;
use starbase_design::comment_rule::{Act, Change, Whose, act_for, may, whose};
use starbase_design::ui::comment_composer::{ComposerEvent, ComposerView, Person, comment_composer};
use starbase_design::ui::comment_thread::{Anchor, Entry, ThreadAction, ThreadView, entry_head, thread_card};

use starbase_design::ui::version_client;

use crate::ownsheet::{At, Lost, OwnSheet, Where, say_lost};
use crate::{house, theme};

/// Asks for a new comment on the active cell (Insert › Comment, Ctrl+Alt+M), through egui's memory.
pub const REQUEST: &str = "starsheets_comment";
const WIDTH: f32 = 300.0;
/// A comment was put on a cell with a note (card 580): a cell has one place for the two, as in Excel.
const NOTE_IN_THREAD: &str = "The note on this cell is now the first comment of the thread.";

/// What the box on the card is being written for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Writing {
    /// A new comment on the cell.
    New,
    /// The thread's first entry, changed (⋮ › Edit).
    Edit,
    /// A reply to the thread.
    Reply,
}

/// A box being written in.
struct Draft {
    at: At,
    what: Writing,
    text: String,
    /// The text the box opened with (⋮ › Edit).
    was: String,
    /// The thread it answers or changes (`Comment::id`); None: a new comment. The thread's place,
    /// words, name and date say nothing: another one can have the same.
    of: Option<String>,
    /// The cell it was opened on: its widgets keep their ids (and the caret) when rows move it.
    first: CellRef,
    /// Where its sheet is: the box shows only on that sheet.
    now: Where,
}

impl Draft {
    /// Whether closing it would lose something.
    fn typed(&self) -> bool {
        !self.text.trim().is_empty() && self.text != self.was
    }
}

#[derive(Default)]
pub struct Comments {
    /// What is being written. Each stays with its sheet and cell (card 554): the last one of the
    /// sheet in front shows, those of other sheets wait until the person is back there.
    drafts: Vec<Draft>,
    focus: bool,
    /// The card shown last frame (cell, rect): it stays while the pointer is over it, so its
    /// buttons and Reply box can be reached after leaving the cell.
    last: Option<(CellRef, Rect)>,
    /// The selected cell whose card was closed (Esc, or a click elsewhere): it stays closed
    /// until another cell is selected, as in Sheets.
    dismissed: Option<(u64, CellRef)>,
    /// The thread the open ⋮ menu is about, as it was when the menu opened: its id and what stood
    /// in it. Delete is about that, not about a reply that came under the menu.
    menu: Option<(String, String)>,
}

/// Whether `c` is a comment (GridCraft keeps notes and comments in one map).
pub fn is_comment(c: &Comment) -> bool {
    c.threaded
}

/// The name comments are signed with: the signed-in person's, else GridCraft's default.
#[cfg(target_arch = "wasm32")]
fn my_name() -> Option<String> {
    // "Name (username)", as the server signs Docs comments: the colour follows the account, not the name.
    crate::account::me().map(|m| starbase_design::comment_rule::signature(&m.name, &m.username))
}

/// The desktop app's local mode has no accounts: the name of this computer's user.
#[cfg(not(target_arch = "wasm32"))]
fn my_name() -> Option<String> {
    Some(crate::localstore::os_user_name())
}

/// The parameters that sign a command with my name, when there is one, and the moment it was
/// written (GridCraft keeps it as the comment's date; the .xlsx gets it as `dT`).
fn signed(mut p: serde_json::Value) -> serde_json::Value {
    if let Some(name) = my_name() {
        p["author"] = json!(name);
    }
    p["date"] = json!(version_client::iso_utc(version_client::now()));
    p
}

/// When entry `k` (0 = the thread, then each reply) was written, as the card shows it; empty
/// when the file or an older app gave no date.
fn entry_when(c: &Comment, k: usize) -> String {
    c.dates.get(k).and_then(|d| version_client::iso_secs(d)).map(version_client::comment_when).unwrap_or_default()
}

impl Comments {
    /// Starts a new comment on the active cell (or editing the one there, as Sheets opens it).
    pub fn start(&mut self, app: &SheetApp) {
        let Some(d) = app.session.active() else { return };
        let at = d.selection.active;
        let of = d.wb.active().and_then(|sh| sh.comments.get(&at)).filter(|c| is_comment(c)).map(|c| c.id.clone());
        let what = if of.is_some() { Writing::Reply } else { Writing::New };
        // Someone who can only view has no box to write in (comment_rule).
        if !may_write(role(app), what) {
            return;
        }
        let Some(at) = At::in_front(app, at) else { return };
        self.open(at, what, String::new(), of);
    }

    /// Opens a box, or the one already open there for the same thing with what was typed in it.
    fn open(&mut self, at: At, what: Writing, text: String, of: Option<String>) {
        self.drafts.retain(Draft::typed);
        let first = at.cell;
        let same = |d: &Draft| d.now == Where::InFront && d.at.cell == at.cell && d.what == what;
        let d = match self.drafts.iter().position(same) {
            Some(i) => self.drafts.remove(i),
            None => Draft { at, what, was: text.clone(), text, of, first, now: Where::InFront },
        };
        self.drafts.push(d);
        self.focus = true;
    }

    /// The box that shows: the last one opened on the sheet in front.
    fn shown(&self) -> Option<usize> {
        self.drafts.iter().rposition(|d| d.now == Where::InFront)
    }

    /// Whether closing the page would lose something.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn typed(&self) -> bool {
        self.drafts.iter().any(Draft::typed)
    }

    /// Where the boxes are.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn places(&mut self) -> impl Iterator<Item = &mut At> {
        // A box of a thread finds it by its id, wherever it went.
        self.drafts.iter_mut().filter(|d| d.of.is_none()).map(|d| &mut d.at)
    }

    /// Finds each draft's own sheet and comment. One whose place is gone is shown in a box and
    /// dropped; one with nothing typed in it goes when its sheet does.
    fn settle(&mut self, app: &mut SheetApp, ctx: &egui::Context, moving: bool) {
        for d in &mut self.drafts {
            d.now = d.at.sheet.look(app);
            // While the file is being moved nobody may write; that comes back by itself.
            if !d.now.gone() && !moving && !may_write(role(app), d.what) {
                d.now = Where::ViewOnly;
            }
            if d.now != Where::InFront {
                continue;
            }
            let Some(sh) = d.at.sheet.of(app) else { continue };
            let Some(of) = &d.of else {
                // Somebody commented there meanwhile: a new comment would be written over theirs.
                if let Some(c) = sh.comments.get(&d.at.cell).filter(|c| is_comment(c)) {
                    (d.what, d.of) = (Writing::Reply, Some(c.id.clone()));
                }
                continue;
            };
            // Its thread, also where rows, a sort or a cut took it.
            let its = |(_, c): &(&CellRef, &Comment)| is_comment(c) && c.id == *of;
            match sh.comments.get_key_value(&d.at.cell).filter(its).or_else(|| sh.comments.iter().find(its)) {
                Some((cell, c)) if d.what != Writing::Edit || c.text == d.was => d.at.cell = *cell,
                _ => d.now = Where::CommentGone,
            }
        }
        self.drafts.retain(|d| d.now == Where::InFront || d.typed());
        let kind = |w| if w == Writing::Reply { "reply" } else { "comment" };
        let lost: Vec<Lost> =
            self.drafts.iter().filter(|d| d.now.gone()).map(|d| Lost { at: &d.at, why: d.now, what: kind(d.what), text: &d.text }).collect();
        if say_lost(app, ctx, &lost) {
            self.drafts.retain(|d| !d.now.gone());
        }
    }

    /// True while a comment is being written on this sheet (the note card then stays away).
    pub fn writing(&self) -> bool {
        self.shown().is_some()
    }

    /// `moving`: the file is being moved, so writing waits. `look`: a cell whose card shows by itself.
    pub fn ui(&mut self, app: &mut SheetApp, ui: &mut Ui, moving: bool, look: Option<CellRef>) {
        self.settle(app, ui.ctx(), moving);
        let Some(here) = OwnSheet::in_front(app) else { return };
        let Some(d) = app.session.active() else { return };
        let uid = d.uid;
        let Some(sh) = d.wb.active() else { return };
        let has = |c: &CellRef| sh.comments.get(c).is_some_and(is_comment);
        let shown = self.shown();
        let drafting = shown.map(|i| self.drafts[i].at.cell);
        // The box's widgets keep their ids while it is open, also when its sheet comes again as a new one.
        let id = shown.map_or(here.id(), |i| self.drafts[i].at.sheet.id());
        let pointer = ui.ctx().pointer_hover_pos();
        // The card's ⋮ menu is wider than what is left of the card. While it is open the card stays, and
        // a press or Escape is the menu's.
        let menu = self.last.filter(|(c, _)| has(c) && egui::Popup::is_any_open(ui.ctx())).map(|l| l.0);
        let looked_at = menu.and_then(|c| sh.comments.get(&c));
        match (looked_at, &self.menu) {
            (None, _) => self.menu = None,
            (Some(c), Some((id, _))) if c.id == *id => {}
            (Some(c), _) => self.menu = Some((c.id.clone(), threads_mark([c]))),
        }
        let over_card = self.last.filter(|(c, r)| has(c) && pointer.is_some_and(|p| r.contains(p))).map(|l| l.0);
        self.last = None;
        if self.dismissed.is_some_and(|x| x != (uid, d.selection.active)) {
            self.dismissed = None;
        }
        // A closed card stays closed while its cell is selected, also with the pointer on it.
        let open = |c: &CellRef| self.dismissed != Some((uid, *c));
        let over_card = over_card.filter(open);
        let hovered = app.grid.hover_cell.filter(&has).filter(open);
        let selected = Some(d.selection.active).filter(|c| has(c) && app.editor.is_none() && open(c));
        // No card over a dialog (Keyboard shortcuts, Custom currency…): it would sit on top of it.
        if crate::input::modal_showing(ui.ctx()) {
            return;
        }
        let Some(cell) = drafting.or(menu).or(over_card).or(look.filter(&has)).or(hovered).or(selected) else { return };
        let own = At { sheet: here, cell };
        let first = shown.map_or(cell, |i| self.drafts[i].first);
        let from_selection = drafting.is_none() && cell == d.selection.active;
        let thread = sh.comments.get(&cell).filter(|c| is_comment(c)).cloned();
        let Some(cell_rect) = crate::linkcard::cell_rect(app, cell) else { return };
        if app.grid.cells_rect.is_some_and(|r| !r.intersects(cell_rect)) {
            return;
        }
        let mut action: Option<(&'static str, serde_json::Value)> = None;
        let mut send: Option<(Writing, String, Vec<String>)> = None;
        let mut start: Option<(Writing, String)> = None;
        let mut cancel = false;
        let role = role(app);
        let editing = shown.is_some_and(|i| self.drafts[i].what == Writing::Edit);
        let mut view = view_of(thread.as_ref(), cell, &sh.name, editing, from_selection, &mine);
        // A resolved thread is folded, without a box: open while something is being written to it.
        view.resolved &= shown.is_none();
        // Near the bottom of the window the card goes up, by its height in the last frame, so that its box
        // can be reached.
        let card_id = egui::Id::unique("starsheets_comment_card");
        let window = ui.ctx().content_rect();
        let top = |high: f32| cell_rect.top().min(window.bottom() - 8.0 - high).max(window.top());
        let high = ui.ctx().memory(|m| m.area_rect(card_id)).map_or(0.0, |r| r.height());
        let at = egui::pos2(cell_rect.right() + 6.0, top(high));
        let area =
            egui::Area::new(card_id).fixed_pos(at).constrain(false).pivot(Align2::LEFT_TOP).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
                // The house's fields: a thin grey outline, 2 px blue while typing.
                house::form_style(ui);
                let out = thread_card(ui, theme::look(), egui::Id::unique(("starsheets_comment_thread", id, first)), &view, role, WIDTH, |ui| {
                    // The box: a new comment, an edit of the first entry, or a reply (none for a viewer).
                    let what = shown.map(|i| self.drafts[i].what);
                    let what_now = what.unwrap_or(if thread.is_some() { Writing::Reply } else { Writing::New });
                    if !may_write(role, what_now) {
                        return;
                    }
                    if thread.is_none() {
                        ui.horizontal(|ui| entry_head(ui, theme::look(), &my_name().unwrap_or_default(), None));
                    }
                    self.reply_box(ui, &own, (id, first), what, what_now, thread.as_ref(), &mut send, &mut cancel);
                });
                for (name, rect) in &out.targets {
                    house::target(ui.ctx(), name, *rect);
                }
                match out.action {
                    Some(ThreadAction::Edit(_)) => start = thread.as_ref().map(edit_start),
                    Some(a) => action = thread.as_ref().and_then(|c| command(a, cell, c, self.menu.as_ref())),
                    None => {}
                }
            });
        let card = area.response.rect;
        if top(card.height()) != top(high) {
            ui.ctx().request_repaint();
        }
        self.last = Some((cell, card.expand(8.0)));
        if let Some((w, text)) = start {
            self.open(own, w, text, thread.as_ref().map(|c| c.id.clone()));
        }
        // A press outside the card drops an empty draft; one with text in it stays, as in Sheets. A press
        // on a message that came by itself does neither this nor the next.
        let on_bar = starbase_design::ui::message_bar::on_notice_bar(ui.ctx());
        let pressed_away =
            !on_bar && menu.is_none() && ui.input(|i| i.pointer.any_pressed() && i.pointer.press_origin().is_some_and(|p| !card.contains(p)));
        if pressed_away && self.shown().is_some_and(|i| self.drafts[i].text.trim().is_empty()) {
            cancel = true;
        }
        // Esc, or a click away from both the card and its cell, closes a card shown because its
        // cell is selected.
        let away = |p: egui::Pos2| !card.contains(p) && !cell_rect.contains(p);
        let away_from_cell = !on_bar && menu.is_none() && ui.input(|i| i.pointer.any_pressed() && i.pointer.press_origin().is_some_and(away));
        let escape = menu.is_none() && ui.input(|i| i.key_pressed(egui::Key::Escape));
        if from_selection && !self.writing() && (escape || away_from_cell) {
            self.dismissed = Some((uid, cell));
        }
        if let Some((what, text, named)) = send {
            let (was, of) = shown.map(|i| (self.drafts[i].was.clone(), self.drafts[i].of.clone())).unwrap_or_default();
            let of = of.or_else(|| thread.map(|c| c.id));
            let (cmd, p) = sent(what, cell, &text, &was, of.as_deref());
            let note = has_note(app, cell);
            match app.run(cmd, p) {
                Ok(_) => {
                    if note {
                        house::toast(ui.ctx(), NOTE_IN_THREAD);
                    }
                    super::mentions::record(named);
                    cancel = true;
                }
                // Refused: it says why, and the box stays with its text.
                Err(e) => app.message = Some((String::new(), gridcraft_ui_egui::clean_error(&e))),
            }
        }
        if cancel && let Some(i) = self.shown() {
            self.drafts.remove(i);
        }
        if let Some((cmd, p)) = action {
            self.drafts.retain(Draft::typed);
            app.run_or_alert(cmd, p);
        }
    }

    /// The box under the thread and its Cancel / Comment (Save, Reply) buttons. `writing` is what
    /// a draft is open for (None: the resting Reply box), `what` what the box is for now.
    #[allow(clippy::too_many_arguments)]
    fn reply_box(
        &mut self,
        ui: &mut Ui,
        own: &At,
        id: ((u64, u64), CellRef),
        writing: Option<Writing>,
        what: Writing,
        thread: Option<&Comment>,
        send: &mut Option<(Writing, String, Vec<String>)>,
        cancel: &mut bool,
    ) {
        let mut text = self.shown().map(|i| self.drafts[i].text.clone()).unwrap_or_default();
        let people = super::mentions::people();
        let view = composer_view(what, writing.is_some() || what == Writing::New, self.focus && writing.is_some(), &people);
        if view.focus {
            self.focus = false;
        }
        // The shared box: "@" lists the people who can be mentioned; Ctrl+Enter sends, Escape drops the draft.
        let out = comment_composer(ui, theme::look(), egui::Id::unique(("starsheets_comment_box", id)), &mut text, &view);
        super::mentions::set_shown(out.list.clone());
        for (name, rect) in &out.targets {
            house::target(ui.ctx(), name, *rect);
        }
        if out.changed || (out.has_focus && writing.is_none()) {
            match self.shown() {
                Some(i) => self.drafts[i].text.clone_from(&text),
                None => {
                    self.drafts.push(Draft {
                        at: own.clone(),
                        what,
                        text: text.clone(),
                        was: String::new(),
                        of: thread.map(|c| c.id.clone()),
                        first: own.cell,
                        now: Where::InFront,
                    });
                }
            }
        }
        match out.event {
            Some(ComposerEvent::Cancelled) => *cancel = true,
            Some(ComposerEvent::Sent { text, named }) => *send = Some((what, text, named)),
            None => {}
        }
    }
}

/// The box's words for `what`: the mockup's "Reply or add others with @" and the main button.
fn composer_view(what: Writing, open: bool, focus: bool, people: &[Person]) -> ComposerView<'_> {
    let (hint, send) = match what {
        Writing::New => ("Comment or add others with @", "Comment"),
        Writing::Edit => ("Edit comment", "Save"),
        Writing::Reply => ("Reply or add others with @", "Reply"),
    };
    ComposerView { hint, send, open, focus, width: WIDTH, people }
}

/// Whether `cell` of the sheet in front holds a note with something in it.
fn has_note(app: &SheetApp, cell: CellRef) -> bool {
    let note = |c: &Comment| !is_comment(c) && !c.text.trim().is_empty();
    app.session.active().and_then(|d| d.wb.active()?.comments.get(&cell)).is_some_and(note)
}

/// The GridCraft command a sent box runs. It says what the person saw, so that the server, where
/// somebody else's change may be there first, never writes over it either (card 580). `of`: the
/// thread a reply or an edit is for.
fn sent(what: Writing, cell: CellRef, text: &str, was: &str, of: Option<&str>) -> (&'static str, serde_json::Value) {
    let mut p = json!({ "cell": cell.a1(), "text": text });
    if let Some(of) = of.filter(|_| what != Writing::New) {
        p["of"] = json!(of);
    }
    match what {
        Writing::New => {
            p["new"] = json!(true);
            ("review.newComment", signed(p))
        }
        // Editing keeps who wrote it.
        Writing::Edit => {
            p["was"] = json!(was);
            ("review.newComment", p)
        }
        Writing::Reply => ("review.replyComment", signed(p)),
    }
}

/// May `role` have the box open for `what` (comment_rule)? An edit reaches here only from ⋮ › Edit,
/// which the card shows only on an own entry.
fn may_write(role: Role, what: Writing) -> bool {
    let act = match what {
        Writing::New => Act::Add,
        Writing::Edit => Act::EditOwn,
        Writing::Reply => Act::Reply,
    };
    may(role, act).is_ok()
}

/// The GridCraft command a click on the card of thread `c` runs (Edit opens the box instead: None).
/// `menu`: that thread as the person saw it on opening the ⋮ menu; Delete refuses another state.
fn command(a: ThreadAction, cell: CellRef, c: &Comment, menu: Option<&(String, String)>) -> Option<(&'static str, serde_json::Value)> {
    let mut p = json!({ "cell": cell.a1(), "of": c.id });
    let id = match a {
        ThreadAction::Resolve | ThreadAction::Reopen => {
            p["resolved"] = json!(matches!(a, ThreadAction::Resolve));
            "review.resolveComment"
        }
        ThreadAction::Delete(_) => {
            let seen = menu.filter(|(id, _)| *id == c.id).map_or_else(|| threads_mark([c]), |(_, seen)| seen.clone());
            p["seen"] = json!({ c.id.as_str(): seen });
            "review.deleteComment"
        }
        ThreadAction::Edit(_) => return None,
    };
    Some((id, p))
}

/// The signed-in person's role here, as far as the comment card goes: a read-only session can
/// only look, unless it may comment (GridCraft's `comment_only`; the server has no "Can comment"
/// for spreadsheets yet: card 113 slice 5); otherwise they can change it.
fn role(app: &SheetApp) -> Role {
    role_of(app.session.read_only, app.session.commenting())
}

fn role_of(read_only: bool, commenting: bool) -> Role {
    match (read_only, commenting) {
        (_, true) => Role::Commenter,
        (true, false) => Role::Viewer,
        (false, false) => Role::Editor,
    }
}

/// May `role` delete thread `c` (comment_rule: the card's ⋮ Delete): own or not, and whether
/// someone else has replied, as [`view_of`] shows the card.
fn may_delete(c: &Comment, role: Role, mine: &dyn Fn(&str) -> Whose) -> Result<(), &'static str> {
    let others_replied = c.replies.iter().any(|(a, _)| mine(a) != Whose::Own);
    may(role, act_for(Change::Delete, mine(&c.author), others_replied))
}

/// The rule GridCraft asks before any command removes a thread (card 400: Delete Comment on the
/// ribbon or by keytip, the Comments pane, Clear, deleting rows or columns, Remove Duplicates):
/// the same [`may_delete`] as the card's ⋮ Delete. GridCraft runs a command only with editing on
/// or as a commenter, so the role is one of those two.
pub fn thread_rule() -> gridcraft_engine::ThreadRule {
    std::sync::Arc::new(|c: &Comment, commenting: bool| may_delete(c, role_of(false, commenting), &mine).map_err(str::to_string))
}

/// Whose `author` is for the signed-in person (comment_rule::whose, the mirror of how
/// [`my_name`] signs). The desktop's local mode signs with the computer user's name alone.
fn mine(author: &str) -> Whose {
    #[cfg(target_arch = "wasm32")]
    {
        whose(author, &crate::account::me().map(|m| m.username).unwrap_or_default())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if my_name().is_some_and(|me| author.trim() == me) { Whose::Own } else { whose(author, "") }
    }
}

/// The draft ⋮ › Edit opens: the comment's FULL stored text (the card may show it cut).
fn edit_start(c: &Comment) -> (Writing, String) {
    (Writing::Edit, c.text.clone())
}

/// The shared card's view of `c` on `cell` of the sheet named `sheet` (None: a new comment).
fn view_of(c: Option<&Comment>, cell: CellRef, sheet: &str, editing: bool, selected: bool, mine: &dyn Fn(&str) -> Whose) -> ThreadView {
    let entries = c.map_or_else(Vec::new, |c| {
        std::iter::once((&c.author, &c.text))
            .chain(c.replies.iter().map(|(a, t)| (a, t)))
            .enumerate()
            // When each entry was written (card 113 slice 4); none when the file gave no date.
            .map(|(k, (a, t))| Entry { author: a.clone(), when: Some(entry_when(c, k)).filter(|w| !w.is_empty()), text: t.clone(), whose: mine(a) })
            .collect()
    });
    ThreadView {
        anchor: Anchor::Cell,
        anchor_label: format!("Cell {} on {sheet}", cell.a1()),
        others_replied: c.is_some_and(|c| c.replies.iter().any(|(a, _)| mine(a) != Whose::Own)),
        entries,
        resolved: c.is_some_and(|c| c.resolved),
        resolved_by: None,
        selected,
        editing: editing.then_some(0),
    }
}

#[cfg(test)]
#[path = "comments_tests.rs"]
mod card_tests;

#[cfg(test)]
#[path = "comments_time_tests.rs"]
mod time_tests;

#[cfg(test)]
#[path = "thread_delete_tests.rs"]
mod thread_delete_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// What the card's buttons run: a new comment, a reply, an edit that keeps the author,
    /// resolve and re-open, delete; and the note card leaves comments alone.
    #[test]
    fn comment_commands_build_a_thread() {
        let mut s = gridcraft_engine::Session::new();
        s.execute("file.new", json!({})).unwrap();
        s.execute("review.newComment", json!({ "cell": "B2", "text": "Is this right?", "author": "Ann" })).unwrap();
        s.execute("review.replyComment", json!({ "cell": "B2", "text": "Yes", "author": "Bob" })).unwrap();
        s.execute("review.newComment", json!({ "cell": "B2", "text": "Is this total right?" })).unwrap();
        let c = |s: &gridcraft_engine::Session| s.active().unwrap().wb.active().unwrap().comments.get(&CellRef::new(1, 1)).cloned().unwrap();
        let t = c(&s);
        assert!(is_comment(&t));
        assert_eq!((t.author.as_str(), t.text.as_str()), ("Ann", "Is this total right?"), "an edit keeps who wrote it");
        assert_eq!(t.replies, vec![("Bob".to_string(), "Yes".to_string())]);
        s.execute("review.resolveComment", json!({ "cell": "B2", "resolved": true })).unwrap();
        assert!(c(&s).resolved);
        s.execute("review.resolveComment", json!({ "cell": "B2", "resolved": false })).unwrap();
        assert!(!c(&s).resolved);
        s.execute("review.newNote", json!({ "cell": "C3", "text": "a note" })).unwrap();
        let note = s.active().unwrap().wb.active().unwrap().comments.get(&CellRef::new(2, 2)).cloned().unwrap();
        assert!(!is_comment(&note), "notes stay notes");
        s.execute("review.deleteComment", json!({ "cell": "B2" })).unwrap();
        assert!(s.active().unwrap().wb.active().unwrap().comments.get(&CellRef::new(1, 1)).is_none());
    }

    #[test]
    fn names_get_steady_colours() {
        use starbase_design::ui::comment_thread::shown_name;
        assert_eq!(shown_name(""), "Unknown");
        assert_eq!(shown_name("Ann Lee (ann)"), "Ann Lee", "the username only picks the colour");
    }

    /// The desktop app signs comments with the computer user's name, never GridCraft's default.
    #[test]
    fn local_comments_are_signed_with_the_users_name() {
        let me = crate::localstore::os_user_name();
        assert_eq!(signed(json!({ "text": "x" }))["author"], json!(me));
        let mut s = gridcraft_engine::Session::new();
        s.execute("file.new", json!({})).unwrap();
        s.execute("review.newComment", signed(json!({ "cell": "A1", "text": "Hi" }))).unwrap();
        let c = s.active().unwrap().wb.active().unwrap().comments.get(&CellRef::new(0, 0)).cloned().unwrap();
        assert_eq!(c.author, me);
        assert_ne!(c.author, gridcraft_engine::Prefs::default().user_name);
    }
}
