//! Card 484: Docs' engine puts its own copies on the clipboard, formatted. One that works takes away the
//! message of the refused one before it, by key and from the menu.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use egui::{Event, Key, Modifiers};
use serde_json::json;
use starbase_design::copy_out::{Taken, say};
use starbase_design::ui::message_bar::current;

use crate::shell_tests::{keys, run, steps, type_text, window};

#[test]
fn card484_docs_a_copy_that_works_takes_the_refused_message_away() {
    for by_menu in [false, true] {
        let mut h = window(1400.0);
        let (takes, got) = (Rc::new(Cell::new(false)), Rc::new(RefCell::new(Vec::new())));
        let (t, g) = (takes.clone(), got.clone());
        let ctx = h.ctx.clone();
        crate::pasting::wire_copy(&mut h.state_mut().app.services, ctx, move |text, html| {
            g.borrow_mut().push((text.trim_end().to_string(), html.is_some_and(|h| h.contains("hello"))));
            t.get()
        });
        type_text(&mut h, "hello");
        keys(&mut h, Modifiers::COMMAND, Key::A);
        let copy = |h: &mut _| {
            if by_menu {
                run(h, "edit.copy", json!({}));
            } else {
                h.input_mut().events.push(Event::Copy);
            }
            steps(h, 2);
        };
        copy(&mut h);
        // Refused: the frame's end says so (web.rs).
        say(&h.ctx, Taken::Copy);
        steps(&mut h, 3);
        assert_eq!(current(&h.ctx).map(|m| m.text).as_deref(), Some(Taken::Copy.refused()), "positive control: it stays by itself (menu {by_menu})");
        takes.set(true);
        copy(&mut h);
        assert_eq!(*got.borrow(), vec![("hello".to_string(), true); 2], "both copies went to the clipboard (menu {by_menu})");
        assert_eq!(current(&h.ctx).map(|m| m.text), None, "the copy worked, the message goes (menu {by_menu})");
    }
}
