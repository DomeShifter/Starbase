//! Card 430: a copy reaches the clipboard, or the person is told.
use crate::copy_out::{Taken, answer, answered, begin, deliver, note_cut, say, taken, took};
use crate::ui::message_bar::current;
use egui::{Context, Event, RawInput};
use std::cell::RefCell;

type Write = fn(String);

fn said(ctx: &Context) -> Option<String> {
    current(ctx).map(|m| m.text)
}

/// One frame with `events`, in which the app copies `texts` and then does `then`.
fn frame(ctx: &Context, events: Vec<Event>, texts: &[&str], mut then: impl FnMut(&Context)) -> Vec<egui::OutputCommand> {
    let mut raw = RawInput { events, ..RawInput::default() };
    begin(ctx, &mut raw.events);
    let mut out = ctx.run_ui(raw, |ui| {
        for t in texts {
            ui.ctx().copy_text((*t).into());
        }
        then(ui.ctx());
    });
    out.textures_delta.clear();
    out.platform_output.commands
}

#[test]
fn on_plain_http_the_last_copy_goes_out_once_through_the_page() {
    let (ctx, got) = (Context::default(), RefCell::new(Vec::new()));
    let left = frame(&ctx, vec![], &["one", "two"], |ctx| {
        let bridge = |t: &str, h: Option<&str>| {
            got.borrow_mut().push((t.to_string(), h.map(str::to_string)));
            true
        };
        deliver(ctx, None, Taken::Copy, bridge, None::<Write>);
    });
    assert_eq!(got.into_inner(), [("two".to_string(), None)]);
    assert!(left.is_empty(), "the drawing library would copy it again: {left:?}");
    assert_eq!(said(&ctx), None);
}

#[test]
fn a_copy_or_cut_nothing_took_is_said() {
    for (kind, words) in [
        (Taken::Copy, "Couldn't copy, press Ctrl+C again"),
        (Taken::CutLater, "Couldn't cut, press Ctrl+X again"),
        (Taken::CutText, "Couldn't cut. Undo brings it back"),
    ] {
        let ctx = Context::default();
        let left = frame(&ctx, vec![], &["one"], |ctx| deliver(ctx, None, kind, |_, _| false, None::<Write>));
        assert!(left.is_empty());
        assert_eq!(said(&ctx).as_deref(), Some(words));
    }
}

#[test]
fn on_https_a_plain_copy_goes_the_browsers_own_way_as_before() {
    let (ctx, wrote) = (Context::default(), RefCell::new(Vec::new()));
    frame(&ctx, vec![], &["one"], |ctx| {
        deliver(ctx, None, Taken::Copy, |_, _| panic!("not through the page"), Some(|t| wrote.borrow_mut().push(t)));
    });
    assert_eq!(wrote.into_inner(), ["one"]);
    assert_eq!(said(&ctx), None);
}

#[test]
fn a_formatted_copy_goes_out_with_its_html_and_not_a_second_time_without() {
    let (ctx, got) = (Context::default(), RefCell::new(Vec::new()));
    let rich = Some(("one".to_string(), "<b>one</b>".to_string()));
    let left = frame(&ctx, vec![], &["one"], |ctx| {
        let bridge = |t: &str, h: Option<&str>| {
            got.borrow_mut().push((t.to_string(), h.map(str::to_string)));
            true
        };
        deliver(ctx, rich.clone(), Taken::Copy, bridge, Some(|t| panic!("copied again: {t}")));
    });
    assert_eq!(got.into_inner(), [("one".to_string(), Some("<b>one</b>".to_string()))]);
    assert!(left.is_empty());
}

#[test]
fn a_formatted_copy_the_page_refused_goes_out_as_text_on_https_and_is_said_on_http() {
    let (ctx, wrote) = (Context::default(), RefCell::new(Vec::new()));
    let rich = || Some(("one".to_string(), "<b>one</b>".to_string()));
    frame(&ctx, vec![], &[], |ctx| deliver(ctx, rich(), Taken::Copy, |_, _| false, Some(|t| wrote.borrow_mut().push(t))));
    assert_eq!(wrote.into_inner(), ["one"]);
    assert_eq!(said(&ctx), None);
    frame(&ctx, vec![], &[], |ctx| deliver(ctx, rich(), Taken::Copy, |_, _| false, None::<Write>));
    assert_eq!(said(&ctx).as_deref(), Some(Taken::Copy.refused()));
}

#[test]
fn a_frame_without_a_copy_touches_nothing() {
    let ctx = Context::default();
    frame(&ctx, vec![], &[], |ctx| deliver(ctx, None, Taken::Copy, |_, _| panic!("nothing was copied"), None::<Write>));
    assert_eq!(said(&ctx), None);
}

/// What `taken` says at the end of a frame with `events`, the document's undo history standing at `mark`.
fn told(ctx: &Context, events: Vec<Event>, mark: u64) -> Taken {
    let mut got = None;
    frame(ctx, events, &[], |ctx| got = Some(taken(ctx, mark)));
    got.unwrap()
}

#[test]
fn a_cut_is_told_from_a_copy_by_key_and_from_a_menu() {
    let ctx = Context::default();
    assert_eq!(told(&ctx, vec![], 7), Taken::Copy, "the first frame has nothing to compare with");
    assert_eq!(told(&ctx, vec![Event::Cut], 8), Taken::CutText);
    told(&ctx, vec![], 8);
    assert_eq!(told(&ctx, vec![], 8), Taken::Copy, "a menu's Copy changes nothing");
    assert_eq!(told(&ctx, vec![], 9), Taken::CutText, "a menu's Cut took the text out");
    assert_eq!(told(&ctx, vec![], 9), Taken::CutText, "Slides hands a menu's Cut out one frame later");
    assert_eq!(told(&ctx, vec![], 9), Taken::Copy);
    // A letter and Ctrl+C in one frame.
    assert_eq!(told(&ctx, vec![Event::Text("a".into()), Event::Copy], 10), Taken::Copy);
}

#[test]
fn a_cut_an_app_did_itself_counts_for_that_frame_only() {
    let ctx = Context::default();
    told(&ctx, vec![], 1);
    let mut got = None;
    frame(&ctx, vec![], &[], |ctx| {
        note_cut(ctx);
        got = Some(taken(ctx, 1));
    });
    assert_eq!(got, Some(Taken::CutText));
    assert_eq!(told(&ctx, vec![], 1), Taken::Copy);
}

#[test]
fn a_button_hears_once_whether_the_clipboard_took_it() {
    let ctx = Context::default();
    assert_eq!(answered(&ctx, "link"), None);
    starbase_clipboard::remember("older");
    answer(&ctx, "link", false);
    assert!(starbase_clipboard::own_copy_current(), "nothing newer was copied");
    assert_eq!(answered(&ctx, "public link"), None);
    assert_eq!((answered(&ctx, "link"), answered(&ctx, "link")), (Some(false), None));
    answer(&ctx, "link", true);
    assert!(!starbase_clipboard::own_copy_current(), "the link is newer: a menu's Paste must not bring the older copy");
    assert_eq!(answered(&ctx, "link"), Some(true));
}

#[test]
fn a_copy_that_works_takes_the_message_of_the_refused_one_away() {
    let ctx = Context::default();
    let refuse = |ctx: &Context| {
        frame(ctx, vec![], &["one"], |ctx| deliver(ctx, None, Taken::Copy, |_, _| false, None::<Write>));
        assert_eq!(said(ctx).as_deref(), Some(Taken::Copy.refused()));
    };
    refuse(&ctx);
    frame(&ctx, vec![], &["two"], |ctx| deliver(ctx, None, Taken::Copy, |_, _| true, None::<Write>));
    assert_eq!(said(&ctx), None);
    refuse(&ctx);
    answer(&ctx, "link", true);
    assert_eq!(said(&ctx), None, "a link button's copy too");
    crate::ui::message_bar::say(&ctx, "other", "Moved to the Bin", Some("Undo"));
    answer(&ctx, "link", true);
    assert_eq!(said(&ctx).as_deref(), Some("Moved to the Bin"), "another message stays");
}

#[test]
fn a_copy_that_works_asks_for_a_frame_only_when_a_message_goes() {
    let ctx = Context::default();
    let settle = || (0..5).for_each(|_| drop(frame(&ctx, vec![], &[], |_| {})));
    settle();
    assert!(!ctx.has_requested_repaint(), "positive control: the page is at rest");
    took(&ctx);
    assert!(!ctx.has_requested_repaint(), "nothing to take away, no frame");
    say(&ctx, Taken::Copy);
    settle();
    assert!(!ctx.has_requested_repaint(), "at rest with the message up");
    took(&ctx);
    assert!(ctx.has_requested_repaint(), "the message goes from the screen at once");
}

#[test]
fn an_answer_nobody_was_there_for_is_dropped() {
    let ctx = Context::default();
    answer(&ctx, "link", true);
    frame(&ctx, vec![], &[], |ctx| assert_eq!(answered(ctx, "link"), Some(true)));
    answer(&ctx, "link", true);
    for _ in 0..3 {
        frame(&ctx, vec![], &[], |_| {});
    }
    assert_eq!(answered(&ctx, "link"), None, "Share was closed; opened again it must not say Copied");
}

/// Card 578: what Ctrl+X, Shift+Delete and a keyboard's Cut key become while words are marked, and that letters,
/// Delete and other shortcuts stay.
#[test]
fn s578_a_cut_becomes_a_copy_with_its_key_press_gone() {
    use egui::{Key, Modifiers};
    let key = |key, modifiers| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
    let (ctrl_x, shift_delete) = (key(Key::X, Modifiers::COMMAND), key(Key::Delete, Modifiers::SHIFT));
    for (events, left) in [
        (vec![ctrl_x.clone(), Event::Cut], vec![Event::Copy]),
        (vec![ctrl_x], vec![]),
        (vec![shift_delete.clone(), Event::Cut], vec![Event::Copy]),
        (vec![shift_delete.clone()], vec![shift_delete]),
        (vec![key(Key::Cut, Modifiers::NONE), Event::Cut], vec![Event::Copy]),
    ] {
        let mut got = events.clone();
        crate::copy_out::copy_not_cut(&mut got);
        assert_eq!(got, left, "{events:?}");
    }
    let mut others = vec![
        key(Key::X, Modifiers::NONE),
        Event::Text("x".into()),
        key(Key::Delete, Modifiers::NONE),
        key(Key::C, Modifiers::COMMAND),
        Event::Copy,
        Event::Paste("p".into()),
    ];
    let before = others.clone();
    crate::copy_out::copy_not_cut(&mut others);
    assert_eq!(others, before);
}
