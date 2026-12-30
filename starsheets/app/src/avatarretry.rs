//! Card 289: asking again for people's pictures (avatar.rs) after a failed fetch, through the
//! same back-off queue as the page's loads. Kept apart from avatar.rs so the tests run natively.

use std::cell::RefCell;

use starbase_design::reconnect::Reconnect;

thread_local! {
    /// Pictures whose fetch failed, waiting for the server (same back-off as the page's loads:
    /// one probe after each wait; the first answer brings the rest back).
    static WAITING: RefCell<Reconnect<String>> = RefCell::new(Reconnect::default());
}

/// Which answers to `api/avatar/<name>` mean what: only "none" (204) or "no such person" (404)
/// is remembered as no picture; anything else is asked again later.
pub(crate) fn judge(answer: &Result<u16, String>) -> Option<bool> {
    match answer {
        Ok(200) => Some(true),
        Ok(204 | 404) => Some(false),
        _ => None,
    }
}

/// An answer about `who` arrived at `now`: what to remember, and the names to ask again.
pub(crate) fn settle(who: &str, failed: bool, probe: bool, now: f64) -> (Option<f64>, Vec<String>) {
    WAITING.with(|w| {
        let mut w = w.borrow_mut();
        if failed { (Some(w.failed(who.to_string(), now, probe)), Vec::new()) } else { (None, w.answered().0) }
    })
}

/// A retry whose wait is over, if any (one at a time).
pub(crate) fn due(now: f64) -> Option<String> {
    WAITING.with(|w| w.borrow_mut().due(now))
}

pub(crate) const TOO_BIG: &str = "That picture is over 10 MB. Choose a smaller one.";

/// Why a picture was refused as too large (413): by Starbase, which gives a reason, or before it.
pub(crate) fn too_large(body: &[u8]) -> &'static str {
    let ours = serde_json::from_slice::<serde_json::Value>(body).is_ok_and(|v| v["error"].is_string());
    if ours {
        TOO_BIG
    } else {
        "That picture is too large for a proxy in front of the server. Choose a smaller one, or ask the person who runs the server: the install guide says what to set."
    }
}

#[cfg(test)]
mod retry_tests {
    //! Card 289: a picture that failed to load while the server was away is asked for again,
    //! and only a real "no picture" answer is remembered for good.
    use super::*;

    #[test]
    fn only_204_and_404_mean_no_picture() {
        assert_eq!(judge(&Ok(200)), Some(true));
        assert_eq!(judge(&Ok(204)), Some(false));
        assert_eq!(judge(&Ok(404)), Some(false));
        for failed in [Ok(500), Ok(502), Ok(503), Ok(504), Ok(401), Err("offline".to_string())] {
            assert_eq!(judge(&failed), None, "{failed:?} must be retried, not remembered");
        }
    }

    /// Card 692: nginx refuses anything over 1 MB by itself, so a small picture isn't "over 10 MB".
    #[test]
    fn a_proxy_that_refuses_a_picture_is_named() {
        assert_eq!(too_large(br#"{"error":"request too large"}"#), TOO_BIG, "Starbase itself: its limit");
        for page in ["<html>413 Request Entity Too Large</html>", "", "{}"] {
            let said = too_large(page.as_bytes());
            assert!(said.contains("proxy") && !said.contains("10 MB"), "{page:?}: {said}");
        }
    }

    #[test]
    fn a_failed_picture_is_asked_for_again_once_the_server_answers() {
        WAITING.with(|w| *w.borrow_mut() = Reconnect::default());
        // Two pictures fail while the server is down: one wait (1 s), nothing due before it.
        assert_eq!(settle("ada", true, false, 0.0).0, Some(1.0));
        settle("bob", true, false, 0.2);
        assert_eq!(due(0.5), None);
        // After the wait one of them is the probe; it fails again: the wait doubles.
        assert_eq!(due(1.0).as_deref(), Some("ada"));
        assert_eq!(due(1.0), None, "one probe at a time");
        assert_eq!(settle("ada", true, true, 1.0).0, Some(2.0));
        assert_eq!(due(2.9), None);
        // The server is back: the probe answers and brings the other one back too.
        assert_eq!(due(3.0).as_deref(), Some("ada"));
        let (wait, again) = settle("ada", false, true, 3.0);
        assert_eq!((wait, again), (None, vec!["bob".to_string()]));
        assert_eq!(due(100.0), None, "nothing left waiting");
    }
}
