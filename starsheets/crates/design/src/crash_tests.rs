//! Card 403: the words, the look and the "real crash only, once" rule of the crash message.

use crate::crash::{Look, MESSAGE, RELOAD, Watch, html};
use crate::deep_space::{DARK, LIGHT};

const FINE: Look = Look { panicked: false, error: false, answers: Some(true) };

#[test]
fn crash_message_says_the_agreed_words_with_one_button() {
    assert_eq!(MESSAGE, "Starbase stopped working. Changes that were not saved yet may be lost.");
    assert_eq!(RELOAD, "Reload");
    for dark in [false, true] {
        let page = html(dark);
        assert_eq!(page.matches(MESSAGE).count(), 1, "{page}");
        assert_eq!(page.matches("<button").count(), 1, "{page}");
        assert!(page.contains(&format!(">{RELOAD}</button>")), "{page}");
    }
}

#[test]
fn crash_message_follows_light_and_dark() {
    for (dark, p) in [(false, LIGHT), (true, DARK)] {
        let page = html(dark);
        for colour in [p.bg, p.text, p.fill, p.on, p.hover, p.pressed] {
            assert!(page.contains(&format!("#{colour:06X}")), "dark {dark}: no #{colour:06X} in {page}");
        }
        assert!(crate::contrast(p.text, p.bg) >= 4.5 && crate::contrast(p.on, p.fill) >= 4.5, "dark {dark}");
    }
}

#[test]
fn crash_message_shows_once_after_a_panic() {
    let mut watch = Watch::default();
    assert!(!watch.look(FINE));
    let panicked = Look { panicked: true, ..FINE };
    assert!(watch.look(panicked), "the first look after the crash shows it");
    watch.drawn();
    for _ in 0..3 {
        assert!(!watch.look(panicked), "never a second one");
    }
}

#[test]
fn crash_message_shows_when_starting_panicked() {
    assert!(Watch::default().look(Look { panicked: true, error: true, answers: None }));
}

/// Out of memory stops the program without a panic: the browser reports an error and the app,
/// stopped halfway through a frame, takes no more events.
#[test]
fn crash_message_shows_when_the_app_stopped_without_a_panic() {
    let mut watch = Watch::default();
    let stopped = Look { panicked: false, error: true, answers: Some(false) };
    assert!(watch.look(stopped));
    watch.drawn();
    assert!(!watch.look(stopped), "once");
}

/// A message that could not be drawn is tried again at the next looks, though the browser reports
/// its error only once; and not for ever.
#[test]
fn crash_message_is_tried_again_until_it_is_drawn() {
    let stopped = Look { panicked: false, error: true, answers: Some(false) };
    let later = Look { error: false, answers: None, ..stopped };
    let mut watch = Watch::default();
    assert!(watch.look(stopped));
    assert!(watch.look(later), "the first drawing failed: again");
    watch.drawn();
    assert!(!watch.look(later), "drawn: never a second one");

    let mut watch = Watch::default();
    let tries = (0..100).filter(|_| watch.look(stopped)).count();
    assert_eq!(tries, 10, "a drawing that always fails is given up");
}

#[test]
fn crash_message_never_shows_without_a_crash() {
    let mut watch = Watch::default();
    for (what, seen) in [
        ("a page that is fine, slow, hidden or was asleep", FINE),
        ("still loading", Look { answers: None, ..FINE }),
        ("an error in the page while the app goes on", Look { error: true, ..FINE }),
        ("an error while loading", Look { error: true, answers: None, ..FINE }),
        ("busy with no error (the browser's print window)", Look { answers: Some(false), ..FINE }),
    ] {
        for _ in 0..100 {
            assert!(!watch.look(seen), "{what}");
        }
    }
    assert!(watch.look(Look { panicked: true, ..FINE }), "and the same watch still sees a crash");
}

/// The start-up is browser-only code, so its wiring is read from the source: every app keeps its
/// runner and watches it before starting, and gives the test hook its way to force a crash.
#[test]
fn crash_message_is_wired_into_every_app() {
    let sheets_guard = include_str!("../../../app/src/unload_guard.rs");
    for (app, web, hook) in [
        ("Sheets", include_str!("../../../app/src/web.rs"), include_str!("../../../app/src/testhook.rs")),
        ("Docs", include_str!("../../../../stardocs/app/src/web.rs"), include_str!("../../../../stardocs/app/src/testhook.rs")),
        ("Slides", include_str!("../../../../slides/app/src/web.rs"), include_str!("../../../../slides/app/src/testhook.rs")),
    ] {
        let web: String = web.split_whitespace().collect();
        let at = |needle: &str| web.find(needle).unwrap_or_else(|| panic!("{app}: no {needle} in web.rs"));
        assert!(at("crash::watch(") < at(".start(canvas"), "{app}: watched before it starts");
        assert!(at(".start(canvas") < at(".started("), "{app}: can be asked once it has started");
        assert!(hook.contains("crash::install_test("), "{app}: no crash in the test hook");
        let guard = if app == "Sheets" { sheets_guard } else { web.as_str() };
        assert!(guard.contains("!starbase_design::crash::reloading()"), "{app}: Reload would ask 'Leave site?'");
    }
    // Sheets' page has a guard of its own (changes on their way to the server).
    let page = include_str!("../../../app/index.html");
    let guards: Vec<&str> = page.lines().filter(|l| l.contains("addEventListener('beforeunload'")).collect();
    assert_eq!(guards.len(), 1, "{guards:?}");
    assert!(guards[0].contains("if (window.__ssUnsaved && !window.__sbReloading)"), "Reload would ask 'Leave site?': {}", guards[0]);
    assert!(include_str!("crash.rs").contains("Reflect::set(&window, &\"__sbReloading\".into(), &true.into())"), "Reload does not tell the page");
}
