//! The tab's side of live editing without the browser: the changes made here that the server has
//! not confirmed yet, and what each message from the server does to them. The app's live.rs keeps
//! the WebSocket and the screen; it hands the steps and messages in and sends what comes back.
//!
//! When a change from someone else arrives before ours are confirmed, the tab goes back to the
//! server's copy, applies it and replays its own unconfirmed changes on top.

use std::cell::OnceCell;
use std::collections::VecDeque;
use std::sync::Arc;

use gridcraft_engine::formula::adjust::Edit;
use gridcraft_engine::model::Workbook;
use gridcraft_engine::{KeptComments, Session, SyncStep};
use serde_json::Value as Json;

use crate::taken::Done;
use crate::{Change, Since, ToServer, Undid};

#[cfg(test)]
#[path = "queue_tests.rs"]
mod tests;

/// A change made here that the server has not confirmed.
struct Pending {
    cseq: u64,
    /// The command it was, whatever it travels as.
    id: String,
    change: Change,
    /// The server's revision it was really made on (0: before this tab had joined), never a newer
    /// one: from this the server alone judges whether whole sheets may still go in. A command is
    /// run again on every newer copy, so its revision goes up with that.
    base: u64,
    /// The same for every change, and it never goes up (card 529): from this the server judges
    /// whether the cells it names are still the ones the person meant.
    made: u64,
    /// The cell it was typed into, as it was named then, and the text.
    typed: Option<(String, String)>,
    /// Whole sheets made on an older copy are not on screen until the server took them: they would
    /// cover what others did since.
    hidden: bool,
    /// Where a paste went, to name it: "D4 on Sheet2".
    pasted: Option<String>,
    before: Arc<Workbook>,
    after: Arc<Workbook>,
    /// The notes and comments it left when it was run again on what others did (card 580).
    kept: Option<KeptComments>,
    /// It went out on a connection: the server may have it. One that never did is always sent.
    sent: bool,
}

/// An undo or redo the server has not answered. One is only made while connected.
struct Asked {
    cseq: u64,
    redo: bool,
    /// The newest revision heard of when it was asked for, also when it is sent again.
    heard: u64,
    /// As `Pending::sent`.
    sent: bool,
    /// The connection was lost before its answer.
    again: bool,
    /// When it was last asked (`Queue::now`).
    at: f64,
}

impl Asked {
    fn message(&self) -> ToServer {
        let (cseq, heard) = (self.cseq, Some(self.heard));
        if self.redo { ToServer::Redo { cseq, heard } } else { ToServer::Undo { cseq, heard } }
    }
}

/// What the tab does after the queue took a step or a message.
#[derive(Default)]
pub struct Heard {
    /// The workbook on screen may be another one now.
    pub changed: bool,
    /// It was put together again from the server's copy (its sheets may be new ones).
    pub rebuilt: bool,
    /// To send, in this order.
    pub send: Vec<ToServer>,
    /// Why someone's change could not be applied here (the file is then asked for again).
    pub problem: Option<String>,
    /// Some of our changes were refused and we never heard: they are undone here, and why.
    pub refused: Option<(Refusal, String)>,
    /// The server can't say whether some of our changes are in the file; they are not sent again.
    /// What the person is told, with what was given up because of it.
    pub unsure: Option<String>,
    /// Why an undo or redo was not done, or that it can't be told.
    pub undo: Option<String>,
    /// For the cell being typed in, as `Refusal::draft`, after either of the first two.
    pub draft: Option<bool>,
    /// The rows, columns and cells someone else's change put in, took out or moved: the sheet's
    /// name and the edit (`apply_noting`), or what the server says that an undo did.
    pub edits: Vec<(String, Edit)>,
    /// The server's change came in while one of this tab's own that `could_move` cells still waits:
    /// `edits` count the server's rows, not the ones on screen.
    pub own_waits: bool,
    /// After `welcome`: the server's copy as this tab had it before and as it is now, both without
    /// what waited here: a value of this tab's that is not in the file after all is no change by
    /// somebody else. None before there was one, or when a change that `could_move` cells waited.
    pub server: Option<(Arc<Workbook>, Arc<Workbook>)>,
    /// The answer to this tab's own undo or redo: nobody else did anything.
    pub own_undo: bool,
    /// Every cell is where it was, as the server says: after an undo or redo, or (`since`) a lost connection.
    pub stays: bool,
    /// Deletes of ours that are in the file now, but left notes or comments that others changed.
    pub kept: Vec<KeptComments>,
}

/// The title when it can't be told what is in the file.
pub const CHECK_LAST: &str = "Please check your last changes";

impl Heard {
    /// Does someone else's change, and notes its `edits`.
    fn apply(&mut self, s: &mut Session, change: &Change) -> Result<(), String> {
        let (done, edits) = crate::apply_noting(s, change);
        self.edits = edits;
        done
    }

    /// After `Queue::applied`, with what the server said of an undo or redo (`ToClient::Applied`); `you`:
    /// this tab's connection. The finished state it came as tells nothing of this.
    pub fn undid(self, undo: Option<&Undid>, you: &str) -> Heard {
        let Some(undo) = undo else { return self };
        Heard { own_undo: undo.by == you, stays: !undo.moves, edits: undo.edits(), ..self }
    }

    /// After `Queue::welcome`, with what the server says of the cells since the `Queue::last` it was told.
    /// It counts the server's rows, so it says nothing when a row change of this tab's own waited (`server`).
    pub fn since(self, since: Option<Since>) -> Heard {
        Heard { stays: since == Some(Since::NothingMoved) && self.server.is_some(), ..self }
    }

    /// The box after `welcome` (title, text), None when nothing is said. `closed`: the cell being
    /// typed in that was closed as well, and what was typed: that is always said.
    pub fn says(&self, closed: Option<(&str, &str)>) -> Option<(&'static str, String)> {
        let refused = self.refused.as_ref().and_then(|(undone, why)| undone.text(why, closed.is_some()));
        let title = match (&refused, &self.unsure, closed, &self.undo) {
            (Some(_), ..) => "Change not saved",
            (None, None, None, Some(_)) => "Starbase Sheets",
            _ => CHECK_LAST,
        };
        let mut said: Vec<String> = refused.into_iter().chain(self.unsure.clone()).chain(self.undo.clone()).collect();
        if let Some((cell, text)) = closed {
            said.push(closed_text(cell, text));
        }
        (!said.is_empty()).then(|| (title, said.join("\n\n")))
    }
}

fn closed_text(cell: &str, text: &str) -> String {
    format!("The cell you were typing in was closed, and this was not put in: {}. Please type it again.", typed_text(cell, text))
}

/// A change of ours that was undone here, refused by the server or too big to send: what the
/// person is told about it.
pub struct Refusal {
    /// The command it was.
    id: String,
    /// Something done after it was undone too.
    followed: bool,
    /// Something done after it was not.
    kept: bool,
    /// What to do again, by name: what was typed, whole, and what was taken off the screen before it
    /// was refused.
    again: String,
    /// Whether cells may have moved, for the cell being typed in (`draft_stays`). None: that cell
    /// stays open whatever is there now.
    pub draft: Option<bool>,
}

impl Refusal {
    /// The box, None when nothing is said. `closed`: the cell being typed in was closed as well.
    pub fn text(&self, why: &str, closed: bool) -> Option<String> {
        crate::refusal_box(Some(&self.id), why, self.followed || closed, self.kept).map(|text| text + &self.again)
    }

    /// The same with what was typed in the cell that was closed: it is nowhere else any more.
    pub fn says(&self, why: &str, closed: Option<(&str, &str)>) -> Option<String> {
        let text = self.text(why, closed.is_some())?;
        Some(closed.map_or(text.clone(), |(cell, typed)| format!("{text}\n\n{}", closed_text(cell, typed))))
    }
}

#[derive(Default)]
pub struct Queue {
    /// The server's newest revision this tab has heard of.
    seq: u64,
    /// `confirmed` is the server's copy at `seq` for certain: only from a whole file until a message that
    /// can't be read or doesn't apply (`doubt`), whatever comes after that.
    sure: bool,
    /// The number of this tab's last change.
    cseq: u64,
    confirmed: Option<Arc<Workbook>>,
    /// Our changes the server confirmed since `confirmed` was last brought up to date.
    acked: Vec<Change>,
    pending: VecDeque<Pending>,
    asked: Vec<Asked>,
    /// What an undo took back here because it had never gone out, newest last, for redo.
    taken_back: Vec<Pending>,
    /// A column or row resize still being dragged: its steps are merged into one change, sent when
    /// the mouse is released, so one drag is one undo step on the server (to-do 2 row 13). With the
    /// revision its first step was made on.
    held: Option<(SyncStep, u64)>,
    /// Our last change when an undo or redo was last asked for.
    undo_after: u64,
    /// Changes that can't be sent (`fits`), until `drop_too_big`.
    too_big: Vec<u64>,
    /// One of them could move cells (`could_move`).
    too_big_moved: bool,
    /// This connection had its Welcome.
    welcomed: bool,
    /// Seconds, on any clock that only goes on (`clock`).
    now: f64,
}

/// An undo without an answer for this many seconds: the connection is taken for dead, and no more
/// are asked for.
const NO_ANSWER: f64 = 2.0;

impl Queue {
    /// Whether every change was confirmed (one still being dragged is not a change yet).
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// For Hello: the revision of the server's copy this tab has, None when that isn't sure.
    pub fn last(&self) -> Option<u64> {
        (self.sure && self.confirmed.is_some()).then_some(self.seq)
    }

    /// Something from the server could not be read: this tab's copy may miss it.
    pub fn doubt(&mut self) {
        self.sure = false;
    }

    /// Whether something done here is not with the server, a drag still going included.
    pub fn unsaved(&self) -> bool {
        !self.pending.is_empty() || !self.asked.is_empty() || self.held.is_some()
    }

    /// What was typed among the waiting changes, for the person to read when they are dropped; empty
    /// when nothing was typed.
    pub fn typed_waiting(&self) -> String {
        typed_in(&self.pending.iter().collect::<Vec<_>>()).0.unwrap_or_default()
    }

    /// Drops the waiting changes (the file is not this person's to change any more).
    pub fn clear(&mut self) {
        self.pending.clear();
        self.asked.clear();
        self.taken_back.clear();
    }

    /// The time now, before the steps and messages of this moment.
    pub fn clock(&mut self, now: f64) {
        self.now = now;
    }

    /// The server's copy at `seq` is the file as this tab opened it: what was done here before
    /// joining was made on that revision. Later, revision 0 means what it says.
    pub fn opened_at(&mut self, seq: u64) {
        if self.confirmed.is_some() {
            return;
        }
        let bases = self.pending.iter_mut().chain(&mut self.taken_back).flat_map(|p| [&mut p.base, &mut p.made]);
        bases.chain(self.held.iter_mut().map(|(_, base)| base)).for_each(|base| *base = seq);
    }

    /// The workbook as it was before what waits here. None: nothing does.
    pub fn before_ours(&self) -> Option<Arc<Workbook>> {
        self.pending.front().map(|p| &p.before).or(self.held.as_ref().map(|(st, _)| &st.before)).cloned()
    }

    /// Before this tab ever joined, the file was saved whole, as `sent` (a new spreadsheet whose page was being left): what
    /// waits and is in it doesn't go out any more, or an inserted row would be there twice. What was done after it does.
    pub fn saved_whole(&mut self, s: &Session, sent: &Arc<Workbook>) {
        let Some(now) = s.active().map(|d| d.wb.clone()).filter(|_| self.confirmed.is_none()) else { return };
        if let Some(at) = self.pending.iter().position(|p| Arc::ptr_eq(&p.before, sent)) {
            self.pending.drain(..at);
        } else if self.held.as_ref().is_some_and(|(st, _)| Arc::ptr_eq(&st.before, sent)) {
            self.pending.clear();
        } else {
            // An undo since then took back something that is in the file, or a drag was half way: what differs goes as one
            // finished state.
            (self.held, self.pending) = (None, VecDeque::new());
            self.taken_back.clear();
            if !Arc::ptr_eq(&now, sent) && !crate::same_content(&now, sent) {
                self.cseq += 1;
                let id = crate::NEW_FILE_STATE.to_string();
                self.pending.push_back(Pending {
                    cseq: self.cseq,
                    change: crate::state_change(&id, sent, &now),
                    id,
                    base: 0,
                    made: 0,
                    typed: None,
                    hidden: false,
                    pasted: None,
                    before: sent.clone(),
                    after: now,
                    kept: None,
                    sent: false,
                });
            }
        }
    }

    /// This tab never joined, and the server's copy is `wb` at `seq`: whether what waits here was made on that file, and can go
    /// out. `opened`: the revision and fingerprint the server gave of the version this tab opened. `whole`: the file as this tab
    /// last sent it whole. False: somebody else changed the file, or it can't be told, and what waits belongs in a copy of it.
    pub fn made_on(&mut self, s: &Session, seq: u64, wb: &Workbook, opened: Option<(u64, &str)>, whole: Option<&Arc<Workbook>>) -> bool {
        if self.confirmed.is_some() || !self.unsaved() {
            return true;
        }
        // Never by the fingerprint: it leaves things out (a comment, a rule), and differs when a save only settled a row's height.
        let back = OnceCell::new();
        let holds = |ours: &Workbook| crate::same_file(ours, wb, &back);
        if let Some(sent) = whole.filter(|sent| holds(sent)) {
            self.saved_whole(s, sent);
        } else if opened != Some((seq, crate::fingerprint(wb).as_str())) && !self.before_ours().is_some_and(|b| holds(&b)) {
            return false;
        }
        self.opened_at(seq);
        true
    }

    /// Drag-resizing a column or row runs the width command every frame. Those steps are held and
    /// merged (first `before`, latest width and `after`) while the button is down, then go as one.
    /// Each step comes back with the revision it was made on, for `step`.
    pub fn merge_resizes(&mut self, steps: Vec<SyncStep>, doc: u64, dragging: bool) -> Vec<(SyncStep, u64)> {
        let resize = |id: &str| matches!(id, "home.columnWidth" | "home.rowHeight");
        let same_lines = |a: &SyncStep, b: &SyncStep| {
            a.id == b.id && a.sheet == b.sheet && a.params.get("cols") == b.params.get("cols") && a.params.get("rows") == b.params.get("rows")
        };
        let mut out = Vec::with_capacity(steps.len());
        for st in steps {
            if st.doc == doc && resize(&st.id) {
                match self.held.take() {
                    Some((mut h, base)) if same_lines(&h, &st) => {
                        h.params = st.params;
                        h.after = st.after;
                        self.held = Some((h, base));
                    }
                    other => {
                        out.extend(other);
                        self.held = Some((st, self.seq));
                    }
                }
            } else {
                out.extend(self.held.take());
                out.push((st, self.seq));
            }
        }
        if !dragging {
            out.extend(self.held.take());
        }
        out
    }

    /// Something done here on revision `base` (`merge_resizes`). `online`: the server knows this
    /// tab, so it goes out at once; otherwise it waits for `welcome`.
    pub fn step(&mut self, s: &mut Session, (st, base): (SyncStep, u64), online: bool) -> Heard {
        if matches!(st.id.as_str(), "edit.undo" | "edit.redo") {
            return self.undo_or_redo(s, st, online);
        }
        let change = make_change(&st);
        self.cseq += 1;
        self.taken_back.clear();
        let (pasted, typed) = (pasted_at(&st), typed_at(&st));
        // Cells of its own that it moved are off the screen, but may still be moved in the file: what
        // is done now names other cells than it will there (0: no room can place it).
        let made = if self.pending.iter().any(|p| p.hidden && crate::could_move(&p.change)) { 0 } else { base };
        // Whole sheets made while others are off the screen don't hold those: made on no copy the
        // server has, or they would take them away again.
        let base = if matches!(change, Change::State { .. }) && self.pending.iter().any(|p| p.hidden) { 0 } else { base };
        let p = Pending {
            cseq: self.cseq,
            id: st.id,
            change,
            base,
            made,
            typed,
            hidden: false,
            pasted,
            before: st.before,
            after: st.after,
            kept: None,
            sent: online,
        };
        let send = if online { vec![p.message()] } else { Vec::new() };
        self.pending.push_back(p);
        Heard { send, ..Heard::default() }
    }

    /// Undo and redo are the server's: this tab's own is put back, and the server asked. Only what
    /// it never got is taken back here. While not connected nothing more can be done, and nothing is
    /// kept for later: nobody sees it wait, so it gets pressed again, and later all of them would be
    /// done.
    fn undo_or_redo(&mut self, s: &mut Session, st: SyncStep, online: bool) -> Heard {
        let redo = st.id == "edit.redo";
        let shown = s.active().is_some_and(|d| d.uid == st.doc);
        // Not a change an earlier undo is still waiting for: that one would then reach the step before.
        let last_asked = self.asked.last().map_or(0, |a| a.cseq);
        let ours = if redo { !self.taken_back.is_empty() } else { self.pending.back().is_some_and(|p| !p.sent && p.cseq > last_asked) };
        let unanswered = self.asked.iter().find(|a| self.now - a.at > NO_ANSWER).map(|a| a.redo);
        if (!online || unanswered.is_some()) && !ours {
            if shown {
                // The engine's own list goes back too, or later presses would find nothing there.
                let log = s.sync_log.take();
                let _ = s.execute(if redo { "edit.undo" } else { "edit.redo" }, Json::Object(serde_json::Map::new()));
                s.sync_log = log;
                crate::restore_workbook(s, &st.before);
            }
            let why = match unanswered.filter(|_| online) {
                Some(true) => REDO_UNANSWERED,
                Some(false) => UNDO_UNANSWERED,
                None if redo => NO_REDO_NOW,
                None => NO_UNDO_NOW,
            };
            return Heard { changed: shown, undo: Some(why.into()), ..Heard::default() };
        }
        if shown {
            // A copy of its own: a redo pressed before the answer comes back to `before` itself,
            // which the engine would not count as a step.
            crate::restore_workbook(s, &Arc::new((*st.before).clone()));
        }
        let mut heard = Heard { changed: shown, ..Heard::default() };
        if redo && let Some(mut p) = self.taken_back.pop() {
            self.cseq += 1;
            (p.cseq, p.sent) = (self.cseq, online);
            let after = p.after.clone();
            self.pending.push_back(p);
            self.put_back(s, &after);
            // As it is now: put on the server's copy again.
            heard.send.extend(self.pending.back().filter(|_| online).map(Pending::message));
            return heard;
        }
        if !redo
            && ours
            && let Some(p) = self.pending.pop_back()
        {
            self.put_back(s, &p.before);
            self.taken_back.push(p);
            return heard;
        }
        if !redo {
            self.taken_back.clear();
        }
        self.undo_after = self.cseq;
        self.cseq += 1;
        let ask = Asked { cseq: self.cseq, redo, heard: self.seq, sent: true, again: false, at: self.now };
        heard.send.push(ask.message());
        self.asked.push(ask);
        heard
    }

    /// The screen after the last waiting change was taken away or put back: the server's copy with
    /// what waits, or `wb` before there is one.
    fn put_back(&mut self, s: &mut Session, wb: &Arc<Workbook>) {
        if self.confirmed.is_some() {
            self.rebuild(s, None);
        } else {
            crate::restore_workbook(s, wb);
        }
    }

    /// The server answered undo or redo `cseq`; `why` it was not done. What the person is told.
    pub fn undone(&mut self, cseq: u64, why: Option<String>) -> Option<String> {
        let at = self.asked.iter().position(|a| a.cseq == cseq)?;
        let ask = self.asked.remove(at);
        let nothing = [crate::NOTHING_TO_UNDO, crate::NOTHING_TO_REDO].contains(&why.as_deref()?);
        match (nothing, ask.again) {
            // As in Google Sheets.
            (true, false) => None,
            (true, true) => Some(if ask.redo { REDO_LOST } else { UNDO_LOST }.into()),
            (false, _) => why,
        }
    }

    /// The connection ended, with this code. After `ALL_ANSWERED` what still waits was not taken,
    /// if this connection had its Welcome; without one the server may end it the same way, and
    /// what went out on an earlier connection may be in the file.
    pub fn closed(&mut self, code: u16) {
        if std::mem::take(&mut self.welcomed) && code == crate::ALL_ANSWERED {
            self.pending.iter_mut().for_each(|p| p.sent = false);
            self.asked.iter_mut().for_each(|a| a.sent = false);
        }
    }

    /// `m` is too big to send (`fits`): a change is dropped by the next `drop_too_big`. What to
    /// send in its place.
    pub fn too_big(&mut self, m: &ToServer) -> Option<ToServer> {
        if let ToServer::Undo { cseq, .. } | ToServer::Redo { cseq, .. } = m {
            self.too_big.push(*cseq);
            self.asked.retain(|a| a.cseq != *cseq);
        }
        let ToServer::Change { cseq, change, .. } = m else { return None };
        self.too_big.push(*cseq);
        self.too_big_moved |= crate::could_move(change);
        // The server may be waiting for it as a finished state (`need_state`).
        Some(ToServer::Dropped { cseq: *cseq })
    }

    /// Whether `m` is not sent because a change before it was too big: what was done after that
    /// goes with it, as after a refusal, unless it only adds (`only_adds`). An undo was meant for it.
    pub fn goes_with_too_big(&mut self, m: &ToServer) -> bool {
        let adds = match m {
            ToServer::Change { change, .. } => self.confirmed.as_ref().is_some_and(|wb| crate::only_adds(wb, change, self.too_big_moved)),
            ToServer::Undo { .. } | ToServer::Redo { .. } => false,
            _ => return false,
        };
        if self.too_big.is_empty() || adds {
            return false;
        }
        self.too_big(m);
        true
    }

    pub fn any_too_big(&self) -> bool {
        !self.too_big.is_empty()
    }

    /// The changes that could not be sent are undone here. None: there were none.
    pub fn drop_too_big(&mut self, s: &mut Session) -> Option<(Heard, Refusal)> {
        let dropped = std::mem::take(&mut self.too_big);
        let moved = std::mem::take(&mut self.too_big_moved);
        let first = *dropped.first()?;
        let (gone, waits): (Vec<Pending>, _) = self.pending.drain(..).partition(|p| dropped.contains(&p.cseq));
        self.pending = waits.into();
        let heard = self.rebuild(s, None);
        let kept = self.pending.iter().any(|p| p.cseq > first);
        let again = typed_again(&gone.iter().collect::<Vec<_>>());
        Some((heard, Refusal { id: String::new(), followed: dropped.len() > 1, kept, again, draft: Some(moved) }))
    }

    /// What waits from number `from` on, in order, to send (again).
    fn waiting(&self, from: u64) -> Vec<ToServer> {
        let changes = self.pending.iter().map(|p| (p.cseq, p.message()));
        let mut all: Vec<(u64, ToServer)> = changes.chain(self.asked.iter().map(|a| (a.cseq, a.message()))).filter(|(n, _)| *n >= from).collect();
        all.sort_by_key(|(n, _)| *n);
        all.into_iter().map(|(_, m)| m).collect()
    }

    /// Joined (again): `wb` is the server's copy at `seq`, `done` what became of what was sent.
    /// Everything the server did not get goes (again) on top of what it has. A change it can't
    /// tell about is not sent again, and like after a refusal, what was done on top of a lost one
    /// goes with it unless it only adds.
    /// What never went out gets a number above all the server knows: with an older one, a server
    /// that forgot this tab could not tell about it either, once it is sent.
    /// An undo that was not done is asked for again, unless a change before it is lost: it was
    /// meant for that one, and would reach the step before.
    pub fn welcome(&mut self, s: &mut Session, seq: u64, wb: Arc<Workbook>, done: &Done) -> Heard {
        self.welcomed = true;
        let view = View::of(s);
        let mut unsent: Vec<u64> = self.pending.iter().filter(|p| !p.sent).map(|p| p.cseq).collect();
        unsent.extend(self.asked.iter().filter(|a| !a.sent).map(|a| a.cseq));
        unsent.sort_unstable();
        let top = self.cseq.max(done.upto);
        self.cseq = top + unsent.len() as u64;
        // The new number of the last one that never went out, up to `n`.
        let renumbered = |n: u64| top + unsent.partition_point(|u| *u <= n) as u64;
        if unsent.first().is_some_and(|u| *u <= self.undo_after) {
            self.undo_after = renumbered(self.undo_after);
        }
        // The lost ones: why refused, None when the server can't tell.
        let (mut lost, mut waits, mut kept) = (Vec::new(), VecDeque::new(), Vec::new());
        for mut p in self.pending.drain(..) {
            if !p.sent {
                p.cseq = renumbered(p.cseq);
                waits.push_back(p);
            } else if p.cseq > done.upto {
                waits.push_back(p);
            } else if let Some((_, why)) = done.refused.iter().find(|(n, _)| *n == p.cseq) {
                lost.push((p, Some(why)));
            } else if p.cseq <= done.unsure_to {
                lost.push((p, None));
            } else if gridcraft_engine::COMMENT_DELETES.contains(&p.id.as_str()) {
                // Done, but its answer never came: what it left is what it would leave now.
                crate::restore_workbook(s, &wb);
                kept.extend(crate::apply_own(s, &p.change).ok().flatten());
            }
        }
        self.pending = waits;
        // The same for undo and redo: `undo` is what is said of the last one that wasn't done.
        let (mut undo, mut unsure_undo, mut fell) = (None, false, false);
        self.asked.retain_mut(|a| {
            if a.sent && a.cseq <= done.upto {
                if let Some((_, why)) = done.refused.iter().find(|(n, _)| *n == a.cseq) {
                    undo = Some(why.clone());
                }
                unsure_undo |= a.cseq <= done.unsure_to;
                return false;
            }
            if !a.sent {
                a.cseq = renumbered(a.cseq);
            }
            a.again = true;
            a.sent = true;
            a.at = self.now;
            let meant = lost.iter().any(|(p, _): &(Pending, _)| p.cseq < a.cseq);
            fell |= meant;
            !meant
        });
        let moves = |p: &Pending| crate::could_move(&p.change);
        let own_moves = self.pending.iter().chain(lost.iter().map(|(p, _)| p)).any(moves);
        let server = self.server_copy(s).filter(|_| !own_moves).map(|was| (was, wb.clone()));
        self.confirmed = Some(wb);
        self.acked.clear();
        (self.seq, self.sure) = (seq, true);
        let typing = |p: &Pending| crate::is_typing(&p.change);
        // A typed value the server can't tell about may well be in: what followed it stays.
        let from = lost.iter().find(|(p, why)| !typing(p) || why.is_some()).map(|(p, _)| p.cseq);
        let moved = lost.iter().any(|(p, _)| crate::could_move(&p.change));
        let (mut heard, given_up, moved) = self.rebuild_without(s, None, from.map(|n| (n, moved)));
        view.back(s);
        let unsure: Vec<&Pending> = lost.iter().filter(|(p, why)| why.is_none() && !crate::is_recalculation(&p.id)).map(|(p, _)| p).collect();
        if !unsure.is_empty() {
            heard.unsure = Some(format!("{}{}", unsure_text(&unsure), given_up_text(&given_up.iter().collect::<Vec<_>>())));
        } else if unsure_undo && undo.is_none() {
            undo = Some(UNDO_UNSURE.into());
        }
        heard.undo = undo;
        heard.kept = kept;
        heard.server = server;
        heard.draft = from.and_then(|_| draft_after(lost.iter().all(|(p, _)| typing(p)), moved));
        let refused = || lost.iter().filter_map(|(p, why)| Some((p, (*why)?)));
        // One box, for the first that is more than a typed value.
        if let Some((p, why)) = refused().find(|(p, _)| !typing(p)).or_else(|| refused().next()) {
            let others = refused().any(|(o, _)| o.cseq != p.cseq && !crate::is_recalculation(&o.id));
            let followed = others || !given_up.is_empty() || self.undo_after >= p.cseq;
            let kept = self.pending.iter().any(|w| w.cseq > p.cseq);
            // What was given up is named once: with what can't be told, if there is any.
            let given_up = given_up.iter().filter(|_| unsure.is_empty());
            let again = typed_again(&refused().map(|(p, _)| p).chain(given_up).collect::<Vec<_>>());
            heard.refused = Some((Refusal { id: p.id.clone(), followed: followed || fell, kept, again, draft: heard.draft }, why.clone()));
        }
        self.pending.iter_mut().for_each(|p| p.sent = true);
        heard.send.extend(self.waiting(0));
        heard
    }

    /// The server replaced the whole file by `wb`.
    pub fn reset(&mut self, s: &mut Session, seq: u64, wb: Arc<Workbook>) -> Heard {
        self.confirmed = Some(wb);
        self.acked.clear();
        (self.seq, self.sure) = (seq, true);
        self.rebuild(s, None)
    }

    /// The server applied a change: from this tab (`mine`, with its `cseq`) or someone else's.
    pub fn applied(&mut self, s: &mut Session, seq: u64, mine: bool, cseq: u64, change: &Change) -> Heard {
        let view = View::of(s);
        let heard = self.took(s, seq, mine, cseq, change);
        view.back(s);
        heard
    }

    fn took(&mut self, s: &mut Session, seq: u64, mine: bool, cseq: u64, change: &Change) -> Heard {
        self.seq = seq;
        // Ours, unless it was given up here with a refused one and the server took it after all:
        // then it comes as news, like someone else's.
        if mine && self.pending.front().is_some_and(|p| p.cseq == cseq) {
            let mut p = self.pending.pop_front();
            let kept = p.as_mut().and_then(|p| p.kept.take()).into_iter().collect();
            if p.as_ref().is_some_and(|p| p.hidden) {
                return self.rebuild(s, Some(change));
            }
            if self.pending.is_empty() {
                self.confirmed = s.active().map(|d| d.wb.clone());
                self.acked.clear();
            } else if let Some(p) = p {
                self.acked.push(p.change);
            }
            Heard { kept, ..Heard::default() }
        } else if self.pending.is_empty() && self.acked.is_empty() {
            let mut heard = Heard { changed: true, ..Heard::default() };
            if let Err(e) = heard.apply(s, change) {
                self.doubt();
                heard.problem = Some(e);
                heard.send.push(ToServer::Resync);
            }
            self.confirmed = s.active().map(|d| d.wb.clone());
            heard
        } else {
            self.rebuild(s, Some(change))
        }
    }

    /// The server refused our change `cseq`: it is undone here. None when it does not wait any
    /// more: it went with an earlier refusal, which said so.
    pub fn rejected(&mut self, s: &mut Session, cseq: u64) -> Option<(Heard, Refusal)> {
        let at = self.pending.iter().position(|p| p.cseq == cseq)?;
        let p = self.pending.remove(at)?;
        // What was done on top of it goes too, by the server's own rule (`Room::unheard`): now, so
        // that it is never sent again after a reconnect.
        let (heard, given_up, moved) = self.rebuild_without(s, None, Some((cseq, crate::could_move(&p.change))));
        let draft = draft_after(crate::is_typing(&p.change), moved);
        let followed = !given_up.is_empty() || self.undo_after >= cseq;
        let kept = self.pending.iter().any(|p| p.cseq > cseq);
        let again = if p.hidden { again_text(&p, &given_up) } else { typed_again(&std::iter::once(&p).chain(&given_up).collect::<Vec<_>>()) };
        Some((heard, Refusal { id: p.id, followed, kept, again, draft }))
    }

    /// The server's replay of `cseq` came out differently: that change goes as its finished state,
    /// then the changes after it again.
    pub fn need_state(&mut self, cseq: u64) -> Heard {
        let mut heard = Heard::default();
        match self.pending.iter_mut().find(|p| p.cseq == cseq) {
            Some(p) => p.change = crate::state_change(&p.id, &p.before, &p.after),
            // Given up here since: the server must not wait for it, or it takes nothing more.
            None => heard.send.push(ToServer::Dropped { cseq }),
        }
        heard.send.extend(self.waiting(cseq));
        heard
    }

    /// Whether this tab's copy differs from the server's at `seq` (`hash`: its fingerprint). Only
    /// asked when both are at the same point: nothing of ours waits.
    pub fn differs(&mut self, s: &Session, seq: u64, hash: &str) -> bool {
        let differs =
            seq == self.seq && self.pending.is_empty() && self.acked.is_empty() && s.active().is_some_and(|d| crate::fingerprint(&d.wb) != hash);
        self.sure &= !differs;
        differs
    }

    /// The server's copy as this tab knows it, without what waits here. The screen is put together
    /// again after this.
    fn server_copy(&self, s: &mut Session) -> Option<Arc<Workbook>> {
        let confirmed = self.confirmed.clone()?;
        if self.acked.is_empty() {
            return Some(confirmed);
        }
        crate::restore_workbook(s, &confirmed);
        for c in &self.acked {
            let _ = crate::apply(s, c);
        }
        s.active().map(|d| d.wb.clone())
    }

    /// Back to the server's copy (plus our confirmed changes and `remote`), then our unconfirmed
    /// changes on top, each again from where it now starts.
    fn rebuild(&mut self, s: &mut Session, remote: Option<&Change>) -> Heard {
        self.rebuild_without(s, remote, None).0
    }

    /// The same, giving up what was done after our `refused` change (its number, and whether it
    /// `could_move` cells) unless it only adds (`only_adds`). Also what the person did that was given up, and whether it or the
    /// refused change could move cells.
    fn rebuild_without(&mut self, s: &mut Session, remote: Option<&Change>, refused: Option<(u64, bool)>) -> (Heard, Vec<Pending>, bool) {
        let mut heard = Heard { changed: true, ..Heard::default() };
        let mut moved = refused.is_some_and(|(_, moved)| moved);
        let Some(confirmed) = self.confirmed.clone() else { return (heard, Vec::new(), moved) };
        let mut given_up = Vec::new();
        heard.rebuilt = true;
        let view = View::of(s);
        crate::restore_workbook(s, &confirmed);
        for c in std::mem::take(&mut self.acked) {
            self.sure &= crate::apply(s, &c).is_ok();
        }
        if let Some(r) = remote
            && let Err(e) = heard.apply(s, r)
        {
            self.doubt();
            heard.problem = Some(e);
            heard.send.push(ToServer::Resync);
        }
        self.confirmed = s.active().map(|d| d.wb.clone());
        let mut kept = VecDeque::new();
        // What is done on top of whole sheets counts as made when they were.
        let mut base = self.seq;
        for mut p in self.pending.drain(..) {
            let Some(before) = s.active().map(|d| d.wb.clone()) else { break };
            if refused.is_some_and(|(n, _)| p.cseq > n) && !crate::only_adds(&before, &p.change, moved) {
                moved |= crate::could_move(&p.change);
                if !crate::is_recalculation(&p.id) {
                    given_up.push(p);
                }
                continue;
            }
            if matches!(p.change, Change::State { .. }) {
                base = base.min(p.base);
                p.hidden = p.base != self.seq;
                if p.hidden {
                    kept.push_back(p);
                    continue;
                }
            }
            p.base = base;
            match crate::apply_own(s, &p.change) {
                Ok(left) => p.kept = left,
                // It no longer applies (its sheet went): the server will reject it too.
                Err(_) => {
                    kept.push_back(p);
                    continue;
                }
            }
            let Some(after) = s.active().map(|d| d.wb.clone()) else { break };
            if let Change::Cmd { fp, .. } = &mut p.change {
                *fp = crate::change_fingerprint(&before, &after);
            }
            p.before = before;
            p.after = after;
            kept.push_back(p);
        }
        self.pending = kept;
        view.back(s);
        heard.own_waits = remote.is_some() && self.pending.iter().any(|p| crate::could_move(&p.change));
        (heard, given_up, moved)
    }
}

/// The sheet in view: a new one of this tab's own is not in the server's copy, and comes back on top
/// of it. The workbook that was on screen says again which sheet was in view: somebody else's change is
/// done on their sheet, and a workbook that is shared remembers that.
struct View(Option<(Arc<Workbook>, usize)>);

impl View {
    fn of(s: &Session) -> View {
        View(s.active().map(|d| (d.wb.clone(), d.wb.active_sheet())))
    }

    fn back(self, s: &Session) {
        let Some((d, (shown, view))) = s.active().zip(self.0) else { return };
        shown.set_active_sheet(view);
        if let Some(i) = crate::same_sheet(&shown, view, &d.wb) {
            d.wb.set_active_sheet(i);
        }
    }
}

impl Pending {
    fn message(&self) -> ToServer {
        ToServer::Change { cseq: self.cseq, base: self.base, made: Some(self.made), change: self.change.clone() }
    }
}

const NO_UNDO_NOW: &str = "You're not connected right now, so this can't be undone. Please try again when you're connected.";
const NO_REDO_NOW: &str = "You're not connected right now, so this can't be redone. Please try again when you're connected.";
const UNDO_UNANSWERED: &str = "The server hasn't answered your last undo yet. Please wait a moment.";
const REDO_UNANSWERED: &str = "The server hasn't answered your last redo yet. Please wait a moment.";
const UNDO_LOST: &str = "The connection was lost just as you undid something, and it can't be undone any more. This is the file as it is now.";
const REDO_LOST: &str = "The connection was lost just as you redid something, and it can't be redone any more. This is the file as it is now.";
const UNDO_UNSURE: &str =
    "The connection was lost, and we can't tell whether your last undo or redo was done. This is the file as it is now: please look at it.";

/// Where a paste goes, for the person to read; None for any other command.
fn pasted_at(st: &SyncStep) -> Option<String> {
    if !matches!(st.id.as_str(), "edit.paste" | "edit.pasteSpecial") {
        return None;
    }
    let at = st.params.get("at").and_then(Json::as_str).map_or_else(|| st.selection.active.to_string(), str::to_string);
    Some(on_sheet(at, &st.before, st.sheet))
}

/// The cell or cells typed into and the text: a value, a formula, a comment, a note, a link, a text
/// box; None for any other command. By its name when it was typed: later its address may be another cell's.
fn typed_at(st: &SyncStep) -> Option<(String, String)> {
    let text = match st.id.as_str() {
        "cell.set" | "range.fill" => "input",
        "review.newComment" | "review.replyComment" | "review.newNote" | "shape.setText" => "text",
        "insert.link" => "target",
        _ => return None,
    };
    let text = st.params.get(text).map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string)).unwrap_or_default();
    let named = ["cell", "range"].iter().find_map(|at| st.params.get(*at)?.as_str());
    let selected = || match st.id.as_str() {
        "shape.setText" => "a text box".to_string(),
        "range.fill" => st.selection.ranges.iter().map(|r| r.a1()).collect::<Vec<_>>().join(" and "),
        _ => st.selection.active.a1(),
    };
    Some((on_sheet(named.map_or_else(selected, str::to_string), &st.before, st.sheet), text))
}

/// Whether the cell being typed in may stay open after a refusal (`Refusal::draft`): a refused
/// typed value took nothing away from under it, unless something that `moved` cells went with it.
fn draft_after(only_typing: bool, moved: bool) -> Option<bool> {
    (!only_typing || moved).then_some(moved)
}

/// `cell`, with its sheet when there are more.
fn on_sheet(cell: String, wb: &Workbook, sheet: usize) -> String {
    match wb.sheet(sheet).filter(|_| wb.sheets.len() > 1) {
        Some(sh) => format!("{cell} on {}", sh.name),
        None => cell,
    }
}

/// Names what went with `refused` (itself included) and is to be done again: where was pasted,
/// what was typed, and how many other changes.
fn again_text(refused: &Pending, given_up: &[Pending]) -> String {
    let pastes: Vec<&str> = std::iter::once(refused).chain(given_up).filter_map(|p| p.pasted.as_deref()).collect();
    let others: Vec<&Pending> = given_up.iter().filter(|p| p.pasted.is_none()).collect();
    let pasted = if pastes.is_empty() { String::new() } else { format!(" To paste again: {}.", pastes.join(", ")) };
    pasted + &given_up_text(&others)
}

/// What was typed into `cell`, for the person to read: `B5 (\u{201c}120\u{201d})`. Whole, however long:
/// it is nowhere else any more.
fn typed_text(cell: &str, text: &str) -> String {
    if text.is_empty() { format!("{cell} (emptied)") } else { format!("{cell} (\u{201c}{text}\u{201d})") }
}

/// A line for each cell typed in among what is not in the file: the refused changes and what went
/// with them. Empty when nothing was typed.
fn typed_again(gone: &[&Pending]) -> String {
    let Some(cells) = typed_cells(gone).0 else { return String::new() };
    let lines: Vec<String> = cells.iter().map(|c| format!("\nNot put in: {c}")).collect();
    lines.concat()
}

/// The cells typed in, each once with what was typed last, None if there are none; and how many
/// other changes there are.
fn typed_in(changes: &[&Pending]) -> (Option<String>, usize) {
    let (cells, others) = typed_cells(changes);
    (cells.map(|cells| cells.join(", ")), others)
}

fn typed_cells(changes: &[&Pending]) -> (Option<Vec<String>>, usize) {
    // Whether it is the cell's own content: a comment typed there is another text.
    let mut cells: Vec<(String, String, bool)> = Vec::new();
    let mut others = 0;
    for p in changes {
        let Some((cell, text)) = p.typed.clone() else {
            others += 1;
            continue;
        };
        let content = crate::is_typing(&p.change);
        match cells.iter_mut().find(|(c, _, own)| content && *own && *c == cell) {
            Some(known) => known.1 = text,
            None => cells.push((cell, text, content)),
        }
    }
    let named: Vec<String> = cells.iter().map(|(c, t, _)| typed_text(c, t)).collect();
    ((!named.is_empty()).then_some(named), others)
}

/// Says which changes the server can't tell about. They are not sent again (that could do them
/// twice), so the person has to look.
fn unsure_text(unsure: &[&Pending]) -> String {
    let lost = "The connection was lost, and we can't tell whether";
    match typed_in(unsure) {
        (Some(cells), others) => {
            let more = match others {
                0 => String::new(),
                1 => " We can't tell about one other change you made then either.".into(),
                n => format!(" We can't tell about {n} other changes you made then either."),
            };
            format!("{lost} these arrived. Look at them and type again what is missing: {cells}.{more}")
        }
        (None, 1) => format!("{lost} your last change arrived. This is the file as it is now: look at it and do the change again if it is missing."),
        (None, n) => format!("{lost} your last {n} changes arrived. This is the file as it is now: look at it and do again what is missing."),
    }
}

/// Says what was given up because a change before it could have moved the cells: which cells the
/// person typed in (so it can be typed again), and how many other changes.
fn given_up_text(given_up: &[&Pending]) -> String {
    let (cells, others) = typed_in(given_up);
    let mut text = String::new();
    if let Some(cells) = cells {
        text += &format!(" What you typed after that was not put in, because it could have landed in the wrong cell. Please type it again: {cells}.");
    }
    match others {
        0 => {}
        1 => text += " One other change you made after that was not done either.",
        n => text += &format!(" {n} other changes you made after that were not done either."),
    }
    text
}

/// What a step becomes on the wire: the command itself when it replays exactly, else the
/// finished state of what it changed.
fn make_change(st: &SyncStep) -> Change {
    if crate::replayable(&st.id) && crate::server_allows(&st.id) {
        let fp = crate::change_fingerprint(&st.before, &st.after);
        let (sel, params) = (st.selection.clone(), st.params.clone());
        Change::Cmd { sheet: st.sheet, sel, id: st.id.clone(), params, locale: crate::InputLocale::current(), fp }
    } else {
        crate::state_change(&st.id, &st.before, &st.after)
    }
}
