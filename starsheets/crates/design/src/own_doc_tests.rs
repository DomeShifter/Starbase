use super::{Own, Turn};

#[cfg(feature = "egui")]
#[test]
fn ctrl_w_and_ctrl_f4_close_once_per_press() {
    use egui::{Event, Key, Modifiers};
    let key = |key, repeat, modifiers| Event::Key { key, physical_key: None, pressed: true, repeat, modifiers };
    let ctrl = Modifiers { ctrl: true, command: true, ..Default::default() };
    for (event, closes, left) in [
        (key(Key::W, false, ctrl), true, 0),
        (key(Key::F4, false, ctrl), true, 0),
        (key(Key::W, true, ctrl), false, 0),
        (key(Key::W, false, Modifiers::default()), false, 1),
        (key(Key::W, false, Modifiers { alt: true, ..ctrl }), false, 1),
        (key(Key::W, false, Modifiers { shift: true, ..ctrl }), false, 1),
    ] {
        let mut events = vec![event.clone()];
        assert_eq!((super::take_close(&mut events), events.len()), (closes, left), "{event:?}");
    }
}

#[test]
fn only_the_files_own_document_may_be_saved() {
    let mut own = Own::default();
    assert!(!own.may_save(), "nothing is known yet");
    assert_eq!(own.look(Some(1), |_| true), Turn::Gone, "never put here by the page");
    assert!(!own.may_save(), "a document nobody placed is not the file's");
    own.placed(1);
    assert!(own.may_save());
    assert_eq!(own.look(Some(1), |_| true), Turn::Ours);
    assert!(own.may_save());
    assert_eq!(own.look(Some(2), |id| id == 1), Turn::Back(1));
    assert!(!own.may_save(), "another document is on the page");
    assert_eq!(own.look(Some(1), |_| true), Turn::Ours);
    assert!(own.may_save(), "back again");
}

#[test]
fn a_closed_document_is_gone_until_the_page_places_the_next() {
    let mut own = Own::default();
    own.placed(1);
    assert_eq!(own.look(Some(2), |_| false), Turn::Gone);
    assert!(!own.may_save());
    assert_eq!(own.look(None, |_| false), Turn::Gone, "no document at all");
    assert!(!own.may_save());
    own.placed(3);
    assert!(own.may_save());
}

#[test]
fn a_page_without_the_file_stays_and_is_never_saved() {
    let mut own = Own::default();
    own.stand_in(1);
    assert!(!own.may_save(), "it is not the file");
    assert_eq!(own.look(Some(1), |_| true), Turn::Ours, "but it stays on the page");
    assert!(!own.may_save(), "however often it is looked at");
    assert_eq!(own.look(Some(2), |_| true), Turn::Back(1));
    own.placed(3);
    assert!(own.may_save(), "the file is there now");
}

#[cfg(feature = "egui")]
mod keys {
    use super::super::{Door, take_doors};
    use egui::{Event, Key, Modifiers};

    fn key(key: Key, modifiers: Modifiers, pressed: bool, repeat: bool) -> Event {
        Event::Key { key, physical_key: None, pressed, repeat, modifiers }
    }

    fn took(k: Key, m: Modifiers) -> (Option<Door>, usize) {
        let mut events = vec![key(k, m, true, false), key(k, m, false, false)];
        let door = take_doors(&mut events, false);
        (door, events.len())
    }

    const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };

    #[test]
    fn the_keys_that_open_another_document_are_taken_out() {
        let ctrl_alt = Modifiers { alt: true, ..CTRL };
        for (k, m, door) in [
            (Key::O, CTRL, Door::Open),
            (Key::F12, CTRL, Door::Open),
            (Key::F2, ctrl_alt, Door::Open),
            (Key::N, CTRL, Door::New),
            (Key::Q, Modifiers::ALT, Door::Search),
        ] {
            assert_eq!(took(k, m), (Some(door), 0), "{k:?}");
        }
    }

    #[test]
    fn other_keys_stay() {
        let ctrl_alt = Modifiers { alt: true, ..CTRL };
        let ctrl_shift = Modifiers { shift: true, ..CTRL };
        for (k, m) in [
            (Key::O, Modifiers::NONE),
            (Key::O, ctrl_alt),
            (Key::O, ctrl_shift),
            (Key::N, Modifiers::NONE),
            (Key::N, ctrl_alt),
            (Key::F12, Modifiers::NONE),
            (Key::F12, ctrl_shift),
            (Key::F2, Modifiers::ALT),
            (Key::Q, Modifiers::NONE),
            // AltGr+Q is @ on a German keyboard.
            (Key::Q, ctrl_alt),
        ] {
            assert_eq!(took(k, m), (None, 2), "{k:?} {m:?}");
        }
        let mut events = vec![key(Key::Q, Modifiers::ALT, true, false), Event::Text("œ".into())];
        assert_eq!(take_doors(&mut events, true), None, "a letter on a Mac");
        assert_eq!(events.len(), 2);
    }

    #[test]
    fn a_held_key_counts_once_and_only_its_own_letter_goes() {
        let mut events = vec![key(Key::O, CTRL, true, true)];
        assert_eq!(take_doors(&mut events, false), None, "the key is still held");
        assert!(events.is_empty());
        let mut events = vec![Event::Text("q".into()), key(Key::Q, Modifiers::ALT, true, false), Event::Text("q".into()), Event::Text("q".into())];
        assert_eq!(take_doors(&mut events, false), Some(Door::Search));
        assert_eq!(events, vec![Event::Text("q".into()), Event::Text("q".into())], "the one before and the next one were typed");
    }
}

#[test]
fn only_the_same_ending_is_the_same_type() {
    for (a, b, same) in [
        ("Report.docx", "Other.docx", true),
        ("REPORT.ODT", "a.b.odt", true),
        ("Report.odt", "Report.docx", false),
        ("Report.docm", "Report.docx", false),
        ("Report", "Report.docx", false),
        ("Report", "Report", false),
        ("", "", false),
        ("/a.docx/Report", "/a.docx/Report", false),
    ] {
        assert_eq!((super::same_type(a, b), super::same_type(b, a)), (same, same), "{a:?} {b:?}");
    }
}
