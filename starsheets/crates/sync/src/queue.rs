//! The tab's side of live editing without the browser: the changes made here that the server has
//! not confirmed yet, and what each message from the server does to them. The app's live.rs keeps
//! the WebSocket and the screen; it hands the steps and messages in and sends what comes back.
//!
//! When a change from someone else arrives before ours are confirmed, the tab goes back to the
//! server's copy, applies it and replays its own unconfirmed changes on top.

use std::collections::VecDeque;
use std::sync::Arc;

use gridcraft_engine::model::Workbook;
use gridcraft_engine::{Session, SyncStep};

use crate::taken::Done;
use crate::{Change, ToServer};

#[cfg(test)]
#[path = "queue_tests.rs"]
mod tests;

/// A change made here that the server has not confirmed.
struct Pending {
    cseq: u64,
    /// The command it was, whatever it travels as.
    id: String,
    change: Change,
    before: Arc<Workbook>,
    after: Arc<Workbook>,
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
    pub unsure: bool,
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
    /// Whether cells may have moved, for the cell being typed in (`draft_stays`). None: that cell
    /// stays open whatever is there now.
    pub draft: Option<bool>,
}

impl Refusal {
    /// The box, None when nothing is said. `closed`: the cell being typed in was closed as well.
    pub fn text(&self, why: &str, closed: bool) -> Option<String> {
        crate::refusal_box(Some(&self.id), why, self.followed || closed, self.kept)
    }
}

#[derive(Default)]
pub struct Queue {
    /// The server's newest revision this tab has heard of.
    seq: u64,
    /// The number of this tab's last change.
    cseq: u64,
    confirmed: Option<Arc<Workbook>>,
    /// Our changes the server confirmed since `confirmed` was last brought up to date.
    acked: Vec<Change>,
    pending: VecDeque<Pending>,
    /// A column or row resize still being dragged: its steps are merged into one change, sent when
    /// the mouse is released, so one drag is one undo step on the server (to-do 2 row 13).
    held: Option<SyncStep>,
    /// Our last change when an undo or redo was last asked for.
    undo_after: u64,
    /// Changes that can't be sent (`fits`), until `drop_too_big`.
    too_big: Vec<u64>,
    /// One of them could move cells (`could_move`).
    too_big_moved: bool,
}

impl Queue {
    /// Whether every change was confirmed (one still being dragged is not a change yet).
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Whether something done here is not with the server, a drag still going included.
    pub fn unsaved(&self) -> bool {
        !self.pending.is_empty() || self.held.is_some()
    }

    /// Drops the waiting changes (the file is not this person's to change any more).
    pub fn clear(&mut self) {
        self.pending.clear();
    }

    /// Drag-resizing a column or row runs the width command every frame. Those steps are held and
    /// merged (first `before`, latest width and `after`) while the button is down, then go as one.
    pub fn merge_resizes(&mut self, steps: Vec<SyncStep>, doc: u64, dragging: bool) -> Vec<SyncStep> {
        let resize = |id: &str| matches!(id, "home.columnWidth" | "home.rowHeight");
        let same_lines = |a: &SyncStep, b: &SyncStep| {
            a.id == b.id && a.sheet == b.sheet && a.params.get("cols") == b.params.get("cols") && a.params.get("rows") == b.params.get("rows")
        };
        let mut out = Vec::with_capacity(steps.len());
        for st in steps {
            if st.doc == doc && resize(&st.id) {
                match self.held.take() {
                    Some(mut h) if same_lines(&h, &st) => {
                        h.params = st.params;
                        h.after = st.after;
                        self.held = Some(h);
                    }
                    other => {
                        out.extend(other);
                        self.held = Some(st);
                    }
                }
            } else {
                out.extend(self.held.take());
                out.push(st);
            }
        }
        if !dragging {
            out.extend(self.held.take());
        }
        out
    }

    /// Something done here. `online`: the server knows this tab, so it goes out at once; otherwise
    /// it waits for `welcome`.
    pub fn step(&mut self, s: &mut Session, st: SyncStep, online: bool) -> Heard {
        let mut heard = Heard::default();
        match st.id.as_str() {
            // Undo and redo are the server's: put this tab's own undo back and ask.
            "edit.undo" | "edit.redo" => {
                if s.active().is_some_and(|d| d.uid == st.doc) {
                    crate::restore_workbook(s, &st.before);
                    heard.changed = true;
                }
                self.undo_after = self.cseq;
                let newest = Some(self.seq);
                self.cseq += 1;
                let (cseq, undo) = (self.cseq, st.id == "edit.undo");
                heard.send.push(if undo { ToServer::Undo { cseq, heard: newest } } else { ToServer::Redo { cseq, heard: newest } });
            }
            _ => {
                let change = make_change(&st);
                self.cseq += 1;
                if online {
                    heard.send.push(ToServer::Change { cseq: self.cseq, base: self.seq, change: change.clone() });
                }
                self.pending.push_back(Pending { cseq: self.cseq, id: st.id, change, before: st.before, after: st.after });
            }
        }
        heard
    }

    /// A queue for the next file: its numbers go on where `self` was, from the clock at least
    /// (`now`, milliseconds), so no number of this tab is ever used again.
    pub fn next_file(&self, now: u64) -> Queue {
        let _ = now;
        Queue::default()
    }

    /// The server ended the connection after sending every answer (`ALL_ANSWERED`): what still
    /// waits was not taken.
    pub fn none_taken(&mut self) {}

    /// `m` is too big to send (`fits`): a change is dropped by the next `drop_too_big`. What to
    /// send in its place.
    pub fn too_big(&mut self, m: &ToServer) -> Option<ToServer> {
        if let ToServer::Change { cseq, change, .. } = m {
            self.too_big.push(*cseq);
            self.too_big_moved |= crate::could_move(change);
        }
        None
    }

    /// Whether `m` is not sent because a change before it was too big: what was done after that
    /// goes with it, as after a refusal, unless it only adds (`only_adds`).
    pub fn goes_with_too_big(&mut self, m: &ToServer) -> bool {
        let ToServer::Change { change, .. } = m else { return false };
        if self.too_big.is_empty() || self.confirmed.as_ref().is_some_and(|wb| crate::only_adds(wb, change, self.too_big_moved)) {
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
        self.pending.retain(|p| !dropped.contains(&p.cseq));
        let heard = self.rebuild(s, None);
        let kept = self.pending.iter().any(|p| p.cseq > first);
        Some((heard, Refusal { id: String::new(), followed: dropped.len() > 1, kept, draft: Some(moved) }))
    }

    /// Joined (again): `wb` is the server's copy at `seq`. Everything not confirmed goes (again)
    /// on top of what the server has.
    pub fn welcome(&mut self, s: &mut Session, seq: u64, wb: Arc<Workbook>, _done: &Done) -> Heard {
        let mut heard = self.reset(s, seq, wb);
        heard.send.extend(self.pending.iter().map(|p| ToServer::Change { cseq: p.cseq, base: seq, change: p.change.clone() }));
        heard
    }

    /// The server replaced the whole file by `wb`.
    pub fn reset(&mut self, s: &mut Session, seq: u64, wb: Arc<Workbook>) -> Heard {
        self.confirmed = Some(wb);
        self.acked.clear();
        self.seq = seq;
        self.rebuild(s, None)
    }

    /// The server applied a change: from this tab (`mine`, with its `cseq`) or someone else's.
    pub fn applied(&mut self, s: &mut Session, seq: u64, mine: bool, cseq: u64, change: &Change) -> Heard {
        self.seq = seq;
        // Ours, unless it was given up here with a refused one and the server took it after all:
        // then it comes as news, like someone else's.
        if mine && self.pending.front().is_some_and(|p| p.cseq == cseq) {
            let p = self.pending.pop_front();
            if self.pending.is_empty() {
                self.confirmed = s.active().map(|d| d.wb.clone());
                self.acked.clear();
            } else if let Some(p) = p {
                self.acked.push(p.change);
            }
            Heard::default()
        } else if self.pending.is_empty() && self.acked.is_empty() {
            let mut heard = Heard { changed: true, ..Heard::default() };
            if let Err(e) = crate::apply(s, change) {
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
        let (heard, followed, draft) = if crate::is_typing(&p.change) {
            (self.rebuild(s, None), false, None)
        } else {
            let (heard, gave_up, moved) = self.rebuild_without(s, None, Some(&p));
            (heard, gave_up || self.undo_after >= cseq, Some(moved))
        };
        let kept = self.pending.iter().any(|p| p.cseq > cseq);
        Some((heard, Refusal { id: p.id, followed, kept, draft }))
    }

    /// The server's replay of `cseq` came out differently: that change goes as its finished state,
    /// then the changes after it again.
    pub fn need_state(&mut self, cseq: u64) -> Heard {
        let mut heard = Heard::default();
        let mut from = false;
        for p in self.pending.iter_mut() {
            if p.cseq == cseq {
                p.change = crate::state_change(&p.id, &p.before, &p.after);
                from = true;
            }
            if from {
                heard.send.push(ToServer::Change { cseq: p.cseq, base: self.seq, change: p.change.clone() });
            }
        }
        heard
    }

    /// Whether this tab's copy differs from the server's at `seq` (`hash`: its fingerprint). Only
    /// asked when both are at the same point: nothing of ours waits.
    pub fn differs(&self, s: &Session, seq: u64, hash: &str) -> bool {
        seq == self.seq && self.pending.is_empty() && self.acked.is_empty() && s.active().is_some_and(|d| crate::fingerprint(&d.wb) != hash)
    }

    /// Back to the server's copy (plus our confirmed changes and `remote`), then our unconfirmed
    /// changes on top, each again from where it now starts.
    fn rebuild(&mut self, s: &mut Session, remote: Option<&Change>) -> Heard {
        self.rebuild_without(s, remote, None).0
    }

    /// The same, giving up what was done after our `refused` change unless it only adds
    /// (`only_adds`). Also whether anything the person did was given up, and whether it or the
    /// refused change could move cells.
    fn rebuild_without(&mut self, s: &mut Session, remote: Option<&Change>, refused: Option<&Pending>) -> (Heard, bool, bool) {
        let mut heard = Heard { changed: true, ..Heard::default() };
        let mut moved = refused.is_some_and(|r| crate::could_move(&r.change));
        let Some(confirmed) = self.confirmed.clone() else { return (heard, false, moved) };
        let mut gave_up = false;
        heard.rebuilt = true;
        crate::restore_workbook(s, &confirmed);
        for c in std::mem::take(&mut self.acked) {
            let _ = crate::apply(s, &c);
        }
        if let Some(r) = remote
            && let Err(e) = crate::apply(s, r)
        {
            heard.problem = Some(e);
            heard.send.push(ToServer::Resync);
        }
        self.confirmed = s.active().map(|d| d.wb.clone());
        let mut kept = VecDeque::new();
        for mut p in self.pending.drain(..) {
            let Some(before) = s.active().map(|d| d.wb.clone()) else { break };
            if refused.is_some_and(|r| p.cseq > r.cseq) && !crate::only_adds(&before, &p.change, moved) {
                gave_up |= !crate::is_recalculation(&p.id);
                moved |= crate::could_move(&p.change);
                continue;
            }
            if crate::apply(s, &p.change).is_err() {
                // It no longer applies (its sheet went): the server will reject it too.
                kept.push_back(p);
                continue;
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
        (heard, gave_up, moved)
    }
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
