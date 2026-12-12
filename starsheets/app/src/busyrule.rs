//! Card 331 B8: the "busy" flag of Settings and Copy to. A save sets it; only the save's own answer
//! (or its error) clears it. A quiet read arriving meanwhile (a list, a preview) must not, or a
//! second click could send the same write twice. Native, so the rule is tested without a browser.

/// What `busy` becomes when one answer arrives. `background_read` = a quiet read nobody waits for.
#[allow(dead_code)]
pub fn after_reply(busy: bool, background_read: bool) -> bool {
    let _ = (busy, background_read);
    false
}

/// A button asks to send a write: false (and nothing changes) when one is already in flight.
#[allow(dead_code)]
pub fn try_submit(busy: &mut bool) -> bool {
    if *busy {
        return false;
    }
    *busy = true;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unrelated_reply_does_not_clear_busy_so_a_second_click_does_not_submit() {
        let mut busy = false;
        let mut sent = 0;
        if try_submit(&mut busy) {
            sent += 1;
        }
        busy = after_reply(busy, true); // a list or preview arrives
        if try_submit(&mut busy) {
            sent += 1;
        }
        assert!(busy);
        assert_eq!(sent, 1, "the second click must not submit");
    }

    #[test]
    fn the_saves_own_reply_or_error_clears_busy_and_allows_the_next_save() {
        for _ in ["reply", "error"] {
            let mut busy = false;
            assert!(try_submit(&mut busy));
            busy = after_reply(busy, false);
            assert!(!busy);
            assert!(try_submit(&mut busy));
        }
    }

    #[test]
    fn several_background_replies_in_a_row_keep_busy() {
        let mut busy = false;
        assert!(try_submit(&mut busy));
        for _ in 0..3 {
            busy = after_reply(busy, true);
        }
        assert!(busy);
    }
}
