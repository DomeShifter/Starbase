//! Card 430: the menu's Paste brings what was copied last, on a slide or in a text box.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use crate::pasteprompt::{copied_hook, note_copies, paste_own};
use deckcraft_ui_egui::{Inbox, InboxEvent};
use egui::{Context, OutputCommand, RawInput};

/// A frame in which `text` is copied; what goes to the clipboard.
fn copied(ctx: &Context, text: &str) -> Vec<String> {
    let mut out = ctx.run_ui(RawInput::default(), |ui| {
        ui.ctx().copy_text(text.into());
        note_copies(ui.ctx());
    });
    out.textures_delta.clear();
    out.platform_output.commands.iter().filter_map(|c| if let OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None }).collect()
}

/// The menu's Paste: whether the text went in as text, or Slides' own copy is to go in.
fn paste(inbox: &Inbox) -> Option<String> {
    let handled = paste_own(inbox, starbase_clipboard::own_copy().unwrap());
    let got = inbox.lock().unwrap().pop().map(|e| if let InboxEvent::Paste(t) = e { t } else { panic!("not a paste") });
    assert_eq!(handled, got.is_some());
    got
}

#[test]
fn card430_menu_paste_brings_text_copied_in_a_text_box_and_not_the_older_shape() {
    let (ctx, inbox) = (Context::default(), Inbox::default());
    // A shape: DeckCraft tells its mark, and the menu's Copy hands out empty text.
    copied_hook()("\u{2060}");
    assert_eq!(copied(&ctx, ""), ["\u{2060}"], "empty text would leave older text on the clipboard");
    assert_eq!(paste(&inbox), None, "the shape goes in");
    // A text box of a dialog.
    assert_eq!(copied(&ctx, "from a box\r\nof text"), ["from a box\r\nof text"]);
    assert_eq!(paste(&inbox).as_deref(), Some("from a box\nof text"));
    // And a shape again.
    copied_hook()("\u{2060}");
    copied(&ctx, "\u{2060}");
    assert_eq!(paste(&inbox), None);
}
