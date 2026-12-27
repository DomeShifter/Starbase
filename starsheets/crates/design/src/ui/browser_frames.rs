//! For tests: a quick burst of input, split into frames the way a browser splits it.
//!
//! The web build runs the app inside the browser's own press, release, copy and cut events, so each
//! of those ENDS a frame: nothing done after it can be in the same one. Keys, letters, pastes and
//! moves only wait for the next frame, so any number of them can come together, also just before a
//! press. Measured in Chromium and Firefox with a mouse. A finger is different: its press and its
//! release can share a frame, so a test about touch writes its frames by hand. Test code only: every
//! app takes this same file in by path, like `pointer_check.rs`.

use egui::Event;

/// `events` as the frames a browser would make of them on a page too slow to draw in between.
/// Give each frame to the test window in one go, and run it once for each.
pub fn as_browser(events: Vec<Event>) -> Vec<Vec<Event>> {
    let mut frames = Vec::new();
    let mut frame = Vec::new();
    for event in events {
        let ends = matches!(event, Event::PointerButton { .. } | Event::Copy | Event::Cut);
        frame.push(event);
        if ends {
            frames.push(std::mem::take(&mut frame));
        }
    }
    if !frame.is_empty() {
        frames.push(frame);
    }
    frames
}
