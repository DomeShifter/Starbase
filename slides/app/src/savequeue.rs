//! The server save queue, without the browser: one save on its way, the newest one waiting, and
//! one that failed, to try again. Plain data so it is tested on the desktop (card 329).

/// One presentation's saves. `retry` holds a failed save and the time (ms) it failed.
#[derive(Default)]
pub struct SaveQueue {
    busy: bool,
    waiting: Option<Vec<u8>>,
    retry: Option<(Vec<u8>, f64)>,
}

impl SaveQueue {
    /// Something is not on the server yet: on its way, waiting, or failed.
    pub fn unsaved(&self) -> bool {
        self.busy || self.waiting.is_some() || self.retry.is_some()
    }

    /// A new save: `Some` = send it now (the queue is then busy); `None` = it waits for the one on
    /// its way, replacing any older waiting one.
    pub fn queue(&mut self, bytes: Vec<u8>) -> Option<Vec<u8>> {
        self.retry = None;
        if self.busy {
            self.waiting = Some(bytes);
            return None;
        }
        self.busy = true;
        Some(bytes)
    }

    /// The save on its way has its answer at `now` (ms); a failed one hands its bytes back.
    /// `Some` = the save that waited, to send next (the queue stays busy).
    pub fn answered(&mut self, result: Result<(), Vec<u8>>, now: f64) -> Option<Vec<u8>> {
        if let Err(bytes) = result {
            self.retry = Some((bytes, now));
        }
        if let Some(next) = self.waiting.take() {
            // Newer bytes go now: a failed older save must never be sent after them.
            self.retry = None;
            return Some(next);
        }
        self.busy = false;
        None
    }

    /// The failed save to try again, if idle and `wait` ms have passed. It is queued again by the
    /// caller (through [`SaveQueue::queue`]), which clears it here.
    pub fn take_due(&mut self, now: f64, wait: f64) -> Option<Vec<u8>> {
        match &self.retry {
            Some((_, at)) if !self.busy && now - at >= wait => self.retry.take().map(|(b, _)| b),
            _ => None,
        }
    }

    /// [`SaveQueue::take_due`] for the page's tick: while the page cannot save (`blocked`: a
    /// version preview is open or a folder move is running) the failed save stays queued, so the
    /// newest edits are sent once it can again (card 329 review M1).
    pub fn take_due_unless(&mut self, now: f64, wait: f64, blocked: bool) -> Option<Vec<u8>> {
        if blocked {
            return None;
        }
        self.take_due(now, wait)
    }

    /// A failed save is waiting for its time.
    pub fn retrying(&self) -> bool {
        self.retry.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAIT: f64 = 15_000.0;

    /// Card 329: A is on its way, B waits, A fails, B is sent and saved. Fifteen seconds later
    /// nothing may be sent again: A's older bytes must never replace B's.
    #[test]
    fn failed_older_save_is_never_resent_after_a_newer_one_saved() {
        let mut q = SaveQueue::default();
        assert_eq!(q.queue(b"A".to_vec()), Some(b"A".to_vec()));
        assert_eq!(q.queue(b"B".to_vec()), None, "B waits for A");
        let next = q.answered(Err(b"A".to_vec()), 1_000.0);
        assert_eq!(next, Some(b"B".to_vec()), "B goes next");
        assert_eq!(q.answered(Ok(()), 2_000.0), None, "B saved");
        assert_eq!(q.take_due(2_000.0 + 2.0 * WAIT, WAIT), None, "A is never sent again");
        assert!(!q.unsaved(), "everything is on the server");
    }

    /// A failed save with nothing newer is still tried again, once, after the wait.
    #[test]
    fn newest_failed_save_is_retried_once() {
        let mut q = SaveQueue::default();
        assert_eq!(q.queue(b"A".to_vec()), Some(b"A".to_vec()));
        assert_eq!(q.answered(Err(b"A".to_vec()), 1_000.0), None);
        assert!(q.unsaved() && q.retrying());
        assert_eq!(q.take_due(1_000.0 + WAIT - 1.0, WAIT), None, "not yet");
        assert_eq!(q.take_due(1_000.0 + WAIT, WAIT), Some(b"A".to_vec()));
        assert_eq!(q.take_due(1_000.0 + 2.0 * WAIT, WAIT), None, "taken once");
    }

    /// B fails too after A failed: only B (the newest) is kept to try again.
    #[test]
    fn only_the_newest_failed_save_is_kept() {
        let mut q = SaveQueue::default();
        q.queue(b"A".to_vec());
        q.queue(b"B".to_vec());
        assert_eq!(q.answered(Err(b"A".to_vec()), 1_000.0), Some(b"B".to_vec()));
        assert_eq!(q.answered(Err(b"B".to_vec()), 2_000.0), None);
        assert_eq!(q.take_due(2_000.0 + WAIT, WAIT), Some(b"B".to_vec()));
    }

    /// Review M1: an edit, a failed save, then a preview or folder move while the retry is due.
    /// The retry must stay queued (still unsaved) and go out once the preview closes or the move ends.
    #[test]
    fn due_retry_is_kept_while_preview_or_move_and_saved_after() {
        let mut q = SaveQueue::default();
        assert_eq!(q.queue(b"NEWEST".to_vec()), Some(b"NEWEST".to_vec()));
        assert_eq!(q.answered(Err(b"NEWEST".to_vec()), 1_000.0), None);
        let due = 1_000.0 + WAIT;
        assert_eq!(q.take_due_unless(due, WAIT, true), None, "blocked: not sent");
        assert!(q.unsaved() && q.retrying(), "the newest edits are still kept");
        assert_eq!(q.take_due_unless(due + 5_000.0, WAIT, true), None, "still blocked");
        assert_eq!(
            q.take_due_unless(due + 6_000.0, WAIT, false),
            Some(b"NEWEST".to_vec()),
            "preview closed or move ended: the newest content is saved"
        );
    }
}
