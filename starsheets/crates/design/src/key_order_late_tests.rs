//! Card 430: a letter pressed as its box closes is typed once, not lost and not doubled.
use crate::key_order_late::{At, Late, types};

/// What the app is given, from the browser's events: "down", "press", "text" (an input event),
/// or "compose" (an accent or a word from an input method is begun).
fn typed(events: &[(&str, At, &str)]) -> String {
    let (mut late, mut out) = (Late::default(), String::new());
    for (what, at, key) in events {
        match *what {
            "down" => {
                late.key_down(*at, key, true);
                // The drawing library reads the canvas's letters from the key itself.
                if *at == At::Canvas && key.chars().count() == 1 {
                    out.push_str(key);
                }
            }
            "press" => {
                if late.key_press(*at, key) {
                    out.push_str(key);
                }
            }
            "compose" => late.compose(),
            _ => {
                if !late.text(key) {
                    out.push_str(key);
                }
            }
        }
    }
    out
}

/// Firefox's events for "ee56" after an Enter, as logged on 22 December: the frame that closed the
/// cell came between the second e's keydown and its keypress. The sheet showed "e56".
#[test]
fn a_letter_pressed_as_its_box_closes_is_not_lost() {
    use At::{Canvas, Hidden};
    let log = [
        ("down", Canvas, "Enter"),
        ("press", Canvas, "Enter"),
        ("down", Hidden, "e"),
        ("press", Hidden, "e"),
        ("text", Hidden, "e"),
        ("down", Hidden, "e"),
        ("press", Canvas, "e"),
        ("down", Canvas, "5"),
        ("down", Hidden, "6"),
        ("press", Hidden, "6"),
        ("text", Hidden, "6"),
    ];
    assert_eq!(typed(&log), "ee56");
}

#[test]
fn a_letter_that_made_its_text_is_not_typed_twice() {
    use At::{Canvas, Hidden, Other};
    // The text came; a stray keypress on the canvas adds nothing.
    assert_eq!(typed(&[("down", Hidden, "a"), ("text", Hidden, "a"), ("press", Canvas, "a")]), "a");
    // The lost letter is given once, though the key is held or its press comes again.
    assert_eq!(typed(&[("down", Hidden, "a"), ("press", Canvas, "a"), ("press", Canvas, "a")]), "a");
    // The canvas read it from the key itself.
    assert_eq!(typed(&[("down", Canvas, "a"), ("press", Canvas, "a")]), "a");
    // A key pressed in another box of the page (a password) is never handed to the app.
    assert_eq!(typed(&[("down", Other, "a"), ("press", Canvas, "a")]), "");
    // Another key's press, or a key that types nothing.
    assert_eq!(typed(&[("down", Hidden, "a"), ("press", Canvas, "b")]), "");
    assert_eq!(typed(&[("down", Hidden, "Enter"), ("press", Canvas, "Enter")]), "");
}

/// The browser makes the text after all, once the letter was given: it is the same letter.
#[test]
fn a_text_that_comes_a_moment_later_is_not_a_second_letter() {
    use At::{Canvas, Hidden};
    let lost = [("down", Hidden, "a"), ("press", Canvas, "a")];
    assert_eq!(typed(&[&lost[..], &[("text", Hidden, "a")]].concat()), "a");
    // Only that one: what is typed next counts, also the same letter again.
    assert_eq!(typed(&[&lost[..], &[("text", Hidden, "a"), ("text", Hidden, "a")]].concat()), "aa");
    assert_eq!(typed(&[&lost[..], &[("down", Hidden, "a"), ("press", Hidden, "a"), ("text", Hidden, "a")]].concat()), "aa");
    assert_eq!(typed(&[&lost[..], &[("text", Hidden, "b")]].concat()), "ab");
}

/// A key held down: one letter for each time the browser repeats it, wherever the frame falls.
#[test]
fn a_held_key_gives_one_letter_for_each_repeat() {
    use At::{Canvas, Hidden};
    let whole = [("down", Hidden, "a"), ("press", Hidden, "a"), ("text", Hidden, "a")];
    let split = [("down", Hidden, "a"), ("press", Canvas, "a")];
    let canvas = [("down", Canvas, "a")];
    assert_eq!(typed(&[&whole[..], &split, &canvas, &canvas].concat()), "aaaa");
    assert_eq!(typed(&[&split[..], &split, &whole].concat()), "aaa");
}

/// While something is composed the text comes from the composition alone.
#[test]
fn a_key_of_a_composition_is_not_typed_by_itself() {
    use At::{Canvas, Hidden};
    assert_eq!(typed(&[("down", Hidden, "e"), ("compose", Hidden, ""), ("press", Canvas, "e"), ("text", Hidden, "ê")]), "ê");
    // The names browsers give to a dead key and to a key the input method took.
    assert_eq!(typed(&[("down", Hidden, "Dead"), ("press", Canvas, "Dead")]), "");
    assert_eq!(typed(&[("down", Hidden, "Process"), ("press", Canvas, "a")]), "");
    assert!(!types(false, false, false, false, true));
    assert!(!types(true, true, false, true, true));
}

#[test]
fn a_shortcut_types_nothing() {
    for (ctrl, alt, meta) in [(true, false, false), (false, true, false), (false, false, true), (true, true, false), (true, false, true)] {
        let letter = types(ctrl, alt, meta, false, false);
        assert!(!letter, "ctrl {ctrl}, alt {alt}, meta {meta}");
        let mut late = Late::default();
        late.key_down(At::Hidden, "b", letter);
        assert!(!late.key_press(At::Canvas, "b"));
    }
    // Plain and Shift type, and so does AltGr, which is Ctrl+Alt on Windows; not with Meta.
    assert!(types(false, false, false, false, false));
    assert!(types(true, true, false, true, false) && types(false, false, false, true, false));
    assert!(!types(false, false, true, true, false));
}
