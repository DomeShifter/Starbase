//! Card 312 S2: the picture request dispatcher. `want()` queues requests (on-screen first, the
//! viewer's big pictures before any grid picture) and pumps; a finished reply pumps again from its
//! own callback, so the next request goes out with no frame in between. The queue is rebuilt every
//! frame (`PhotoMode::logic` clears it, drawing refills it), so a request for a picture the grid
//! scrolled past is never sent.
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use super::{Got, Key, PhotoMode, decode, stats};
use crate::store::{Method, Store};

/// One picture request, ready to send.
pub(super) struct Req {
    pub k: Key,
    pub url: String,
    pub max: u32,
    pub inbox: Arc<Mutex<Vec<Got>>>,
    pub ctx: egui::Context,
}

pub(super) struct Dispatch {
    limit: Cell<usize>,
    inflight: Cell<usize>,
    sent: Cell<u64>,
    /// Viewer pictures (1024, 2560, original): before the grid's.
    hi: RefCell<VecDeque<Req>>,
    lo: RefCell<VecDeque<Req>>,
    pumping: Cell<bool>,
    /// When a reply freed a slot while requests waited (ms), until the next request goes out.
    freed_ms: Cell<Option<f64>>,
    gaps: RefCell<Vec<f64>>,
}

impl Default for Dispatch {
    fn default() -> Dispatch {
        Dispatch {
            limit: Cell::new(super::AT_ONCE),
            inflight: Cell::new(0),
            sent: Cell::new(0),
            hi: RefCell::default(),
            lo: RefCell::default(),
            pumping: Cell::new(false),
            freed_ms: Cell::new(None),
            gaps: RefCell::default(),
        }
    }
}

impl Dispatch {
    pub fn set_limit(&self, n: usize) {
        self.limit.set(n.max(1));
    }
    pub fn limit(&self) -> usize {
        self.limit.get()
    }
    pub fn inflight(&self) -> usize {
        self.inflight.get()
    }
    pub fn sent(&self) -> u64 {
        self.sent.get()
    }
    pub fn queued(&self) -> usize {
        self.hi.borrow().len() + self.lo.borrow().len()
    }

    pub fn push(&self, r: Req, viewer: bool) {
        if viewer { self.hi.borrow_mut() } else { self.lo.borrow_mut() }.push_back(r);
    }

    /// Forgets every request not yet sent; their keys, to stop counting them as asked.
    pub fn clear(&self) -> Vec<Key> {
        let mut keys: Vec<Key> = self.hi.borrow_mut().drain(..).map(|r| r.k).collect();
        keys.extend(self.lo.borrow_mut().drain(..).map(|r| r.k));
        keys
    }

    /// The reply-to-next-request gaps since the last call (ms).
    pub fn take_gaps(&self) -> Vec<f64> {
        std::mem::take(&mut *self.gaps.borrow_mut())
    }

    /// Sends queued requests while fewer than `limit` are in flight.
    pub fn pump(self: &Rc<Self>, store: &Rc<dyn Store>) {
        // A store that answers inside `call` comes back here from its own callback: the loop below goes on.
        if self.pumping.replace(true) {
            return;
        }
        while self.inflight.get() < self.limit.get() {
            let next = self.hi.borrow_mut().pop_front().or_else(|| self.lo.borrow_mut().pop_front());
            let Some(Req { k, url, max, inbox, ctx }) = next else { break };
            self.inflight.set(self.inflight.get() + 1);
            self.sent.set(self.sent.get() + 1);
            if let Some(t) = self.freed_ms.take() {
                self.gaps.borrow_mut().push((stats::now_ms() - t).max(0.0));
            }
            let (me, st, ctx2) = (self.clone(), store.clone(), ctx.clone());
            store.call(
                &ctx,
                Method::Get,
                &url,
                None,
                Box::new(move |a| {
                    me.inflight.set(me.inflight.get().saturating_sub(1));
                    if me.queued() > 0 {
                        me.freed_ms.set(Some(stats::now_ms()));
                    }
                    match a {
                        Ok((200, bytes)) if k.1 == super::finemap::NAMES => PhotoMode::push(&inbox, &ctx2, Got::MapNames(k, bytes)),
                        // The server has another world map now (card 45).
                        Ok((409, _)) if k.0.starts_with("map/") => PhotoMode::push(&inbox, &ctx2, Got::MapOld(k)),
                        Ok((200, bytes)) => decode(bytes, max, k, inbox, ctx2),
                        Ok((202, _)) => PhotoMode::push(&inbox, &ctx2, Got::NotYet(k)),
                        _ => PhotoMode::push(&inbox, &ctx2, Got::Image(k, None)),
                    }
                    me.pump(&st);
                }),
            );
        }
        self.pumping.set(false);
    }
}
