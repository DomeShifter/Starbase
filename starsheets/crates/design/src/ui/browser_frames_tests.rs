use super::browser_frames::as_browser;
use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
use egui_kittest::kittest::Queryable;

fn key(key: Key) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

/// Every event is still there, in its order, and no frame is empty.
fn sizes(events: &[Event]) -> Vec<usize> {
    let frames = as_browser(events.to_vec());
    assert_eq!(frames.concat(), events, "nothing lost, nothing moved");
    frames.iter().map(Vec::len).collect()
}

#[test]
fn a_press_a_release_a_copy_and_a_cut_each_end_a_frame() {
    let at = pos2(10.0, 10.0);
    let (press, release) = (button(at, true), button(at, false));
    let text = || Event::Text("a".into());
    assert_eq!(sizes(&[]), [0; 0]);
    assert_eq!(sizes(&[key(Key::Enter), text(), Event::Paste("b".into()), key(Key::Delete)]), [4]);
    assert_eq!(sizes(&[key(Key::Enter), Event::PointerMoved(at), press.clone()]), [3]);
    assert_eq!(sizes(&[press.clone(), release.clone(), key(Key::Enter)]), [1, 1, 1]);
    assert_eq!(sizes(&[press.clone(), key(Key::Escape), release.clone()]), [1, 2]);
    assert_eq!(sizes(&[press.clone(), release.clone(), press, release]), [1, 1, 1, 1]);
    assert_eq!(sizes(&[key(Key::A), Event::Copy, text()]), [2, 1]);
    assert_eq!(sizes(&[key(Key::A), Event::Cut, text()]), [2, 1]);
}

/// In a real window: a click on a box, then a letter. In one frame (no mouse can do that) the letter
/// is lost, because the box has no focus yet; as a browser sends it, the letter is in the box.
#[test]
fn a_letter_after_a_click_reaches_the_box_that_was_clicked() {
    let typed = |frames: fn(Vec<Event>) -> Vec<Vec<Event>>| {
        let mut h = egui_kittest::Harness::new_ui_state(
            |ui, text: &mut String| {
                let name = ui.label("Name").id;
                ui.text_edit_singleline(text).labelled_by(name);
            },
            String::new(),
        );
        h.run();
        let at = h.get_by_role(Role::TextInput).rect().center();
        let burst = vec![Event::PointerMoved(at), button(at, true), button(at, false), Event::Text("a".into())];
        for frame in frames(burst) {
            h.input_mut().events.extend(frame);
            h.step();
        }
        h.run();
        h.state().clone()
    };
    assert_eq!(typed(|burst| vec![burst]), "", "a burst no mouse can send");
    assert_eq!(typed(as_browser), "a");
}
