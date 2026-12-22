//! Card 430: a letter pressed as its box closes is typed once, not lost and not doubled.
use crate::key_order_late::{At, Late};

/// What the app is given, from the browser's events: "down", "press" or "text" (an input event).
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
            _ => {
                late.text();
                out.push_str(key);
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

#[test]
fn a_shortcut_types_nothing() {
    let mut late = Late::default();
    late.key_down(At::Hidden, "b", false);
    assert!(!late.key_press(At::Canvas, "b"));
}
