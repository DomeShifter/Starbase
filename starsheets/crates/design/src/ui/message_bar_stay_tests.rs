//! Card 495: a message without a timer, on the app-wide bar.

use super::*;
use egui_kittest::Harness;

#[test]
fn a_message_without_a_timer_stays_until_it_is_taken_down() {
    let words = "Not saved: what you changed in the text. You can only comment on this document. Copy what you typed, then load the page again.\nNot saved: a change to a comment. You can only change your own comments.";
    for width in [1280.0, 400.0] {
        let mut h = Harness::builder()
            .with_size(vec2(width, 800.0))
            .with_step_dt(1.0)
            .build_ui_state(|ui, st: &mut MessageBarOut| *st = show_editor(&ui.ctx().clone()), MessageBarOut::default());
        // One with a timer goes meanwhile, so this can tell.
        say(&h.ctx, "t", "Saved a copy", None);
        h.run_steps(20);
        assert_eq!(current(&h.ctx), None);
        say_until_closed(&h.ctx, "save", words);
        h.run_steps(60);
        assert_eq!(current(&h.ctx).map(|m| m.text).as_deref(), Some(words));
        let out = *h.state();
        let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 800.0));
        let (bar, said, close) = (out.bar.unwrap(), out.words.unwrap(), out.close.unwrap());
        assert!(window.contains_rect(bar) && bar.contains_rect(said) && bar.contains_rect(close), "{width}: {bar:?} {said:?} {close:?}");
        clear(&h.ctx, "somebody else");
        assert!(current(&h.ctx).is_some());
        clear(&h.ctx, "save");
        h.run_steps(2);
        assert!(h.state().bar.is_none(), "{width}");
    }
}
