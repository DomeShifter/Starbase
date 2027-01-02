//! Card 639: Slides' File, Edit, View, Insert and Format are the shared menus (`starbase_design::menus`), in the
//! shared face, with keys that work.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use egui::{FontFamily, Rect};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;
use starbase_design::menus::{self, Seen};

use crate::help_menu_tests::{Deck, WINDOWS, press, ready, slides, steps};
use crate::shell::{Item, MENUS, menu_icon};
use crate::shell_tests::{State, harness_on_server};

const FIVE: [&str; 5] = ["File", "Edit", "View", "Insert", "Format"];

/// Shared rows Slides hasn't got: menu, row, and why.
const MISSING: &[(&str, &str, &str)] = &[("File", menus::SETTINGS.name, "delivery 5 of card 639")];

/// Every menu and sub-menu, by its path.
fn all_menus() -> Vec<(String, &'static [Item])> {
    fn add(path: String, items: &'static [Item], out: &mut Vec<(String, &'static [Item])>) {
        out.push((path.clone(), items));
        for i in items {
            if let Item::Sub(name, inner) = i {
                add(format!("{path} › {name}"), inner, out);
            }
        }
    }
    let mut out = Vec::new();
    for (menu, items) in MENUS {
        add((*menu).to_string(), items, &mut out);
    }
    out
}

/// The rows of a menu as the shared check reads them. The desktop's and the themes' own rows are lists.
fn seen(path: &str, items: &'static [Item]) -> Vec<Seen<'static>> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Cmd(name, id, _, keys) => Some(Seen::Row { name, icon: menu_icon(path, id, name), keys }),
            Item::Check(name, _, _, keys, _) => Some(Seen::Tick { name, keys }),
            Item::Sub(name, _) => Some(Seen::Sub { name, icon: menu_icon(path, "", name) }),
            Item::Sep => Some(Seen::Line),
            Item::Themes | Item::Desktop => None,
        })
        .collect()
}

#[test]
fn the_menus_are_the_shared_ones() {
    let mut bad = Vec::new();
    for (path, items) in all_menus() {
        let missing: Vec<&str> = MISSING.iter().filter(|(m, ..)| *m == path).map(|(_, n, _)| *n).collect();
        bad.extend(menus::check("Slides", &path, &seen(&path, items), &missing));
    }
    assert_eq!(bad, Vec::<String>::new());
    for (path, _) in menus::ALL {
        assert!(all_menus().iter().any(|(p, _)| p == path), "Slides has no menu {path}");
    }
}

/// Slides tints its icons, so a file that isn't white comes out too dark.
#[test]
fn every_icon_of_a_menu_has_a_white_file() {
    let mut bad = Vec::new();
    for (path, items) in all_menus() {
        for row in seen(&path, items) {
            if let Seen::Row { name, icon: Some(icon), .. } | Seen::Sub { name, icon: Some(icon) } = row
                && !crate::icons::is_white(icon)
            {
                bad.push(format!("{path} › {name}: {icon}"));
            }
        }
    }
    assert_eq!(bad, Vec::<String>::new());
}

/// The five menus as they were before they became the shared ones: row, command, its settings, keys.
#[rustfmt::skip]
const BEFORE: &[(&str, &str, &str, &str)] = &[
    ("File › New presentation", "slides.new", "{}", ""),
    ("File › Open from Starbase", "slides.home", "{}", ""),
    ("File › Share", "slides.share", "{}", ""),
    ("File › Rename", "slides.rename", "{}", ""),
    ("File › Download › Microsoft PowerPoint (.pptx)", "slides.download", r#"{"format":"pptx"}"#, ""),
    ("File › Download › PDF document (.pdf)", "slides.download", r#"{"format":"pdf"}"#, ""),
    ("File › Download › Plain text outline (.txt)", "slides.download", r#"{"format":"outline"}"#, ""),
    ("File › Export…", "app.exportDialog", "{}", ""),
    ("File › Version history", "slides.history", "{}", ""),
    ("File › Page setup", "app.dialog", r#"{"id":"slideSize"}"#, ""),
    ("File › Slide numbers, date and footer", "app.dialog", r#"{"id":"headerFooter"}"#, ""),
    ("File › Print", "slides.print", "{}", "Ctrl+P"),
    ("Edit › Undo", "edit.undo", "{}", "Ctrl+Z"),
    ("Edit › Redo", "edit.redo", "{}", "Ctrl+Y"),
    ("Edit › Cut", "edit.cut", "{}", "Ctrl+X"),
    ("Edit › Copy", "edit.copy", "{}", "Ctrl+C"),
    ("Edit › Paste", "edit.paste", "{}", "Ctrl+V"),
    ("Edit › Paste without formatting", "edit.pasteText", "{}", "Ctrl+Shift+V"),
    ("Edit › Select all", "edit.selectAll", "{}", "Ctrl+A"),
    ("Edit › Delete", "edit.delete", "{}", ""),
    ("Edit › Duplicate", "edit.duplicate", "{}", "Ctrl+D"),
    ("Edit › Find and replace", "app.replace", "{}", "Ctrl+H"),
    ("View › Slideshow", "show.fromStart", "{}", "Ctrl+Shift+Enter"),
    ("View › Presenter view", "slides.presenter", "{}", ""),
    ("View › Normal", "view.normal", "{}", ""),
    ("View › Grid view", "view.sorter", "{}", ""),
    ("View › Speaker notes", "view.notes", "{}", ""),
    ("View › Comments", "view.pane", r#"{"pane":"comments","toggle":true}"#, ""),
    ("View › Ruler", "view.ruler", "{}", ""),
    ("View › Guides", "view.guides", "{}", ""),
    ("View › Zoom in", "view.zoomIn", "{}", "Ctrl++"),
    ("View › Zoom out", "view.zoomOut", "{}", "Ctrl+-"),
    ("View › Fit", "view.fit", "{}", ""),
    ("View › Show the menus", "slides.compact", "{}", ""),
    ("View › Full screen", "slides.fullscreen", "{}", "F11"),
    ("Insert › Image › Upload from computer", "app.insertPictureDialog", "{}", ""),
    ("Insert › Image › From Drive", "slides.driveImage", "{}", ""),
    ("Insert › Text box", "slides.textBox", "{}", ""),
    ("Insert › Shape › Rectangle", "slides.shape", r#"{"preset":"rect"}"#, ""),
    ("Insert › Shape › Rounded rectangle", "slides.shape", r#"{"preset":"roundRect"}"#, ""),
    ("Insert › Shape › Oval", "slides.shape", r#"{"preset":"ellipse"}"#, ""),
    ("Insert › Shape › Triangle", "slides.shape", r#"{"preset":"triangle"}"#, ""),
    ("Insert › Shape › Arrow", "slides.shape", r#"{"preset":"rightArrow"}"#, ""),
    ("Insert › Shape › Star", "slides.shape", r#"{"preset":"star5"}"#, ""),
    ("Insert › Shape › Line", "slides.shape", r#"{"preset":"line"}"#, ""),
    ("Insert › Table", "app.dialog", r#"{"id":"table"}"#, ""),
    ("Insert › Chart", "app.dialog", r#"{"id":"chartData"}"#, ""),
    ("Insert › Diagram", "app.dialog", r#"{"id":"smartart"}"#, ""),
    ("Insert › Audio", "app.insertAudioDialog", "{}", ""),
    ("Insert › Video", "app.insertVideoDialog", "{}", ""),
    ("Insert › Special characters", "app.dialog", r#"{"id":"symbol"}"#, ""),
    ("Insert › Link", "app.dialog", r#"{"id":"hyperlink"}"#, "Ctrl+K"),
    ("Insert › Comment", "app.dialog", r#"{"id":"comment"}"#, ""),
    ("Insert › New slide", "slide.new", "{}", "Ctrl+M"),
    ("Insert › Slide numbers", "app.dialog", r#"{"id":"headerFooter"}"#, ""),
    ("Format › Text › Bold", "format.bold", "{}", "Ctrl+B"),
    ("Format › Text › Italic", "format.italic", "{}", "Ctrl+I"),
    ("Format › Text › Underline", "format.underline", "{}", "Ctrl+U"),
    ("Format › Text › Strikethrough", "format.strikethrough", "{}", ""),
    ("Format › Text › Superscript", "format.superscript", "{}", ""),
    ("Format › Text › Subscript", "format.subscript", "{}", ""),
    ("Format › Text › Increase font size", "format.grow", "{}", "Ctrl+Shift+."),
    ("Format › Text › Decrease font size", "format.shrink", "{}", "Ctrl+Shift+,"),
    ("Format › Align and indent › Left", "format.alignLeft", "{}", "Ctrl+Shift+L"),
    ("Format › Align and indent › Centre", "format.alignCenter", "{}", "Ctrl+Shift+E"),
    ("Format › Align and indent › Right", "format.alignRight", "{}", "Ctrl+Shift+R"),
    ("Format › Align and indent › Justified", "format.justify", "{}", "Ctrl+Shift+J"),
    ("Format › Align and indent › Increase indent", "format.indent", "{}", ""),
    ("Format › Align and indent › Decrease indent", "format.outdent", "{}", ""),
    ("Format › Line and paragraph spacing", "app.dialog", r#"{"id":"paragraph"}"#, ""),
    ("Format › Bullets and numbering › Bulleted list", "format.bullets", "{}", ""),
    ("Format › Bullets and numbering › Numbered list", "format.numbering", "{}", ""),
    ("Format › Bullets and numbering › List options", "app.dialog", r#"{"id":"bullets"}"#, ""),
    ("Format › Font…", "app.dialog", r#"{"id":"font"}"#, ""),
    ("Format › Size and position", "app.dialog", r#"{"id":"sizePosition"}"#, ""),
    ("Format › Alt text", "app.dialog", r#"{"id":"altText"}"#, ""),
    ("Format › Clear formatting", "format.clear", "{}", "Ctrl+Space"),
];

/// What changed on purpose.
const RENAMED: [(&str, &str); 2] = [("File › Open from Starbase", "File › Open"), ("View › Ruler", "View › Show ruler")];
const NEW_KEYS: [(&str, &str); 5] = [
    ("File › Open", "Ctrl+O"),
    ("File › Version history", "Ctrl+Alt+Shift+H"),
    ("View › Show the menus", "Ctrl+Shift+F"),
    ("Insert › Comment", "Ctrl+Alt+M"),
    ("Format › Text › Strikethrough", "Ctrl+Shift+X"),
];

/// Rows that weren't there before. The capitals had only a key, which is the Find bar's now (card 645).
const ADDED: [(&str, &str, &str, &str); 5] = [
    ("File › Make a copy", "slides.makeCopy", "{}", ""),
    ("File › Move to bin", "slides.bin", "{}", ""),
    ("Format › Text › Capitalisation › lowercase", "format.case", r#"{"mode":"lower"}"#, ""),
    ("Format › Text › Capitalisation › UPPERCASE", "format.case", r#"{"mode":"upper"}"#, ""),
    ("Format › Text › Capitalisation › Title Case", "format.case", r#"{"mode":"title"}"#, ""),
];

/// Row, command, settings, keys of the five menus now.
fn now() -> Vec<[String; 4]> {
    let mut out = Vec::new();
    for (path, items) in all_menus().into_iter().filter(|(p, _)| FIVE.contains(&p.split(" › ").next().unwrap())) {
        for i in items {
            if let Item::Cmd(name, id, p, keys) | Item::Check(name, id, p, keys, _) = i {
                out.push([format!("{path} › {name}"), (*id).to_string(), (*p).to_string(), (*keys).to_string()]);
            }
        }
    }
    out.sort();
    out
}

#[test]
fn each_row_still_runs_its_own_command() {
    let mut want: Vec<[String; 4]> = BEFORE
        .iter()
        .map(|(row, id, params, keys)| {
            let row = RENAMED.iter().find(|(old, _)| old == row).map_or(*row, |(_, new)| *new);
            let keys = NEW_KEYS.iter().find(|(r, _)| *r == row).map_or(*keys, |(_, k)| *k);
            [row, id, params, keys].map(str::to_string)
        })
        .chain(ADDED.iter().map(|(row, id, params, keys)| [*row, *id, *params, *keys].map(str::to_string)))
        .collect();
    want.sort();
    assert_eq!(now(), want);
}

/// The rows on for somebody who may only look, as they were before, and since card 645 also Find, which
/// opens without Replace, and Make a copy. (Copy waits for something picked.)
const FOR_A_VIEWER: &[&str] = &[
    "Edit › Copy",
    "Edit › Find and replace",
    "Edit › Select all",
    "File › Download › Microsoft PowerPoint (.pptx)",
    "File › Download › PDF document (.pdf)",
    "File › Download › Plain text outline (.txt)",
    "File › Export…",
    "File › Make a copy",
    "File › New presentation",
    "File › Open",
    "File › Print",
    "File › Share",
    "View › Comments",
    "View › Fit",
    "View › Full screen",
    "View › Grid view",
    "View › Guides",
    "View › Normal",
    "View › Show ruler",
    "View › Show the menus",
    "View › Slideshow",
    "View › Speaker notes",
    "View › Zoom in",
    "View › Zoom out",
];

#[test]
fn a_viewer_has_the_rows_he_had() {
    let h = harness_on_server(true);
    let (State { app, shell }, drive) = h.state();
    let on: Vec<String> = now().into_iter().filter(|[_, id, ..]| shell.allowed(app, Some(drive), id)).map(|[row, ..]| row).collect();
    let on: Vec<&str> = on.iter().map(|r| RENAMED.iter().find(|(old, _)| old == r).map_or(r.as_str(), |(_, new)| *new)).collect();
    assert_eq!(on, FOR_A_VIEWER);
}

// ---- Version history's key

const HISTORY: &str = "Ctrl+Alt+Shift+H";

fn histories(h: &Deck) -> u32 {
    h.state().1.histories.get()
}

#[test]
fn the_history_key_does_what_its_row_does() {
    let (mut by_key, mut by_row) = (ready(), ready());
    let before = slides(&by_key);
    press(&mut by_key, HISTORY);
    open_menu(&mut by_row, &["File"]);
    row(&by_row, "Version history").click();
    steps(&mut by_row, 4);
    assert_eq!((histories(&by_key), histories(&by_row)), (1, 1));
    assert_eq!(slides(&by_key), before);
}

#[test]
fn the_history_key_does_nothing_for_a_viewer_whose_row_is_grey() {
    let mut h = harness_on_server(true);
    open_menu(&mut h, &["File"]);
    assert!(row(&h, "Version history").accesskit_node().is_disabled());
    press(&mut h, "Escape");
    press(&mut h, HISTORY);
    assert_eq!(histories(&h), 0);
}

#[test]
fn the_history_key_opens_nothing_over_a_window_or_a_show_nor_after_it() {
    for (name, open_it) in WINDOWS {
        let mut h = ready();
        open_it(&mut h);
        steps(&mut h, 4);
        press(&mut h, HISTORY);
        assert_eq!(histories(&h), 0, "over {name}");
        for _ in 0..3 {
            if h.ctx.memory(|m| m.top_modal_layer()).is_some() {
                press(&mut h, "Escape");
            }
        }
        steps(&mut h, 4);
        assert_eq!(histories(&h), 0, "after {name}");
        press(&mut h, HISTORY);
        assert_eq!(histories(&h), 1, "control: it works again after {name}");
    }
    let mut h = ready();
    h.state_mut().0.app.run("show.fromStart", json!({})).unwrap();
    steps(&mut h, 2);
    press(&mut h, HISTORY);
    h.state_mut().0.app.show = None;
    steps(&mut h, 5);
    assert_eq!(histories(&h), 0, "in a show");
}

/// Opening the panel again would throw away the name being typed for a version.
#[test]
fn the_history_key_leaves_an_open_history_alone() {
    let mut h = ready();
    h.state().1.panel.set(true);
    press(&mut h, HISTORY);
    assert_eq!(histories(&h), 0);
    h.state().1.panel.set(false);
    steps(&mut h, 4);
    assert_eq!(histories(&h), 0, "the key is not kept for later");
    press(&mut h, HISTORY);
    assert_eq!(histories(&h), 1, "control: it works again");
}

/// Somebody fast: what is typed in the frame of the key is the slide's, once; the key itself types nothing.
#[test]
fn what_is_typed_with_the_history_key_is_not_lost() {
    let mut h = ready();
    let count = |h: &Deck| h.state().0.app.session.active().unwrap().doc.slides.len();
    let before = count(&h);
    let mut events = menus::press(HISTORY).unwrap();
    events.extend(menus::press("Ctrl+M").unwrap());
    h.input_mut().events.extend(events);
    steps(&mut h, 5);
    assert_eq!((histories(&h), count(&h)), (1, before + 1));
}

// ---- Starting a show

/// Three slides, the one numbered `on` (from 0) picked.
fn three_slides(on: usize) -> Deck {
    let mut h = ready();
    let app = &mut h.state_mut().0.app;
    // One screen: the slides alone, also for Presenter view.
    app.services.displays = Some(Box::new(|| Some(1)));
    app.run("slide.new", json!({})).unwrap();
    app.run("slide.go", json!({ "index": on })).unwrap();
    steps(&mut h, 3);
    let d = h.state().0.app.session.active().unwrap();
    assert_eq!((d.doc.slides.len(), d.selection.slide), (3, on), "the deck of this test");
    h
}

/// The slide on the screen in the show, and whether it says "End of slide show".
fn showing(h: &Deck) -> Option<(usize, bool)> {
    h.state().0.app.show.as_ref().map(|s| (s.state.slide, s.ended || s.state.ended))
}

/// A real click: the move, the press and the release each in a frame of their own, `held` frames down.
/// With no frame between, press and release share one, as a finger's tap can.
fn click_at(h: &mut Deck, at: egui::Pos2, held: usize) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    steps(h, 1);
    h.input_mut().events.push(button(true));
    if held > 0 {
        steps(h, held);
    }
    h.input_mut().events.push(button(false));
    steps(h, 5);
}

/// However a show is started, it begins on its own slide: the click or key that starts it is not its first
/// "next slide" too. A click in the show then goes on by one.
#[test]
fn a_show_begins_on_the_slide_it_should_however_it_is_started() {
    type Start = fn(&mut Deck, usize);
    let ways: [(&str, bool, Start); 6] = [
        ("the button", false, |h, held| {
            let at = h.get_by_label("Slideshow").rect().center();
            click_at(h, at, held);
        }),
        ("View > Slideshow", true, |h, held| {
            open_menu(h, &["View"]);
            let at = row(h, "Slideshow").rect().center();
            click_at(h, at, held);
        }),
        ("View > Presenter view", false, |h, held| {
            open_menu(h, &["View"]);
            let at = row(h, "Presenter view").rect().center();
            click_at(h, at, held);
        }),
        ("the menu search and Enter", true, |h, _| {
            press(h, "Alt+/");
            h.input_mut().events.push(egui::Event::Text("slideshow".into()));
            steps(h, 3);
            press(h, "Enter");
        }),
        ("Ctrl+Enter", false, |h, _| press(h, "Ctrl+Enter")),
        ("Ctrl+Shift+Enter", true, |h, _| press(h, "Ctrl+Shift+Enter")),
    ];
    let mut bad = Vec::new();
    for (name, from_start, start) in ways {
        for on in 0..3 {
            for held in [0, 1, 2] {
                let mut h = three_slides(on);
                start(&mut h, held);
                let want = if from_start { 0 } else { on };
                let began = showing(&h);
                if began != Some((want, false)) {
                    bad.push(format!("{name}, slide {on} picked, held {held}: {began:?}, not slide {want}"));
                    continue;
                }
                click_at(&mut h, egui::pos2(700.0, 450.0), 1);
                let next = if want == 2 { (2, true) } else { (want + 1, false) };
                if showing(&h) != Some(next) {
                    bad.push(format!("{name}, slide {on} picked, a click in the show: {:?}, not {next:?}", showing(&h)));
                }
            }
        }
    }
    assert_eq!(bad, Vec::<String>::new());
}

/// Presses or lets go at a time of its own: `after` seconds after the last frame.
fn button_after(h: &mut Deck, at: egui::Pos2, after: f64, pressed: bool) {
    let now = h.ctx.input(|i| i.time);
    h.input_mut().time = Some(now + after);
    h.input_mut().events.push(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    });
    steps(h, 1);
}

/// A frame of its own, `after` seconds after the last one.
fn frame_after(h: &mut Deck, after: f64) {
    let now = h.ctx.input(|i| i.time);
    h.input_mut().time = Some(now + after);
    steps(h, 1);
}

/// Newcomers double-click: the second click is not "next slide", wherever it falls. A click after that is, at once.
#[test]
fn a_show_started_with_a_double_click_begins_on_its_own_slide() {
    let mut bad = Vec::new();
    for (menu, name) in [(None, "Slideshow"), (Some("View"), "Slideshow"), (Some("View"), "Presenter view")] {
        for on in 0..3 {
            // Frames without input before the second press, and between it and its release; the seconds each takes.
            for (before, between, each) in [(0, 0, 0.1), (0, 1, 0.1), (1, 0, 0.1), (1, 1, 0.1), (3, 1, 0.08), (1, 1, 0.9)] {
                let mut h = three_slides(on);
                let at = match menu {
                    None => h.get_by_label(name).rect().center(),
                    Some(m) => {
                        open_menu(&mut h, &[m]);
                        row(&h, name).rect().center()
                    }
                };
                h.input_mut().events.push(egui::Event::PointerMoved(at));
                steps(&mut h, 1);
                button_after(&mut h, at, 0.1, true);
                button_after(&mut h, at, 0.1, false);
                for _ in 0..before {
                    frame_after(&mut h, each);
                }
                button_after(&mut h, at, 0.05, true);
                for _ in 0..between {
                    frame_after(&mut h, 0.05);
                }
                button_after(&mut h, at, 0.05, false);
                frame_after(&mut h, 0.05);
                frame_after(&mut h, 0.05);
                let case = format!("{menu:?} {name}, slide {on} picked, {before} and {between} frames of {each} s");
                let want = if menu.is_some() && name == "Slideshow" { 0 } else { on };
                if showing(&h) != Some((want, false)) {
                    bad.push(format!("{case}: {:?}, not slide {want}", showing(&h)));
                    continue;
                }
                // Past the double click: one step, in the very frame of its release.
                button_after(&mut h, at, 0.5, true);
                button_after(&mut h, at, 0.05, false);
                let next = if want == 2 { (2, true) } else { (want + 1, false) };
                if showing(&h) != Some(next) {
                    bad.push(format!("{case}, then a click: {:?}, not {next:?}", showing(&h)));
                }
            }
        }
    }
    assert_eq!(bad, Vec::<String>::new());
}

/// Enter held down in the menu search starts the show and stops there; pressed again it goes on.
#[test]
fn a_show_started_with_enter_held_down_stays_on_its_first_slide() {
    let enter = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
    let mut h = three_slides(1);
    press(&mut h, "Alt+/");
    h.input_mut().events.push(egui::Event::Text("slideshow".into()));
    steps(&mut h, 3);
    for _ in 0..6 {
        h.input_mut().events.push(enter(true));
        steps(&mut h, 2);
    }
    assert_eq!(showing(&h), Some((0, false)), "held down");
    h.input_mut().events.push(enter(false));
    steps(&mut h, 1);
    assert_eq!(showing(&h), Some((0, false)), "let go");
    press(&mut h, "Enter");
    assert_eq!(showing(&h), Some((1, false)), "pressed again");
}

/// The show that was asked for starts once: ending it does not bring it back.
#[test]
fn a_show_that_ended_does_not_start_again() {
    let mut h = three_slides(1);
    let at = h.get_by_label("Slideshow").rect().center();
    click_at(&mut h, at, 1);
    assert!(showing(&h).is_some(), "it runs");
    h.state_mut().0.app.run("show.end", json!({})).unwrap();
    steps(&mut h, 5);
    assert_eq!(showing(&h), None);
}

// ---- The face

/// The texts drawn last, each with the font of every run.
pub(crate) fn painted(h: &Deck) -> Vec<(Rect, Vec<(String, FontFamily)>)> {
    fn add(shape: &egui::Shape, out: &mut Vec<(Rect, Vec<(String, FontFamily)>)>) {
        match shape {
            egui::Shape::Vec(all) => all.iter().for_each(|s| add(s, out)),
            egui::Shape::Text(t) => {
                let job = &t.galley.job;
                let runs = job
                    .sections
                    .iter()
                    .map(|s| (job.text[s.byte_range.start.0..s.byte_range.end.0].to_string(), s.format.font_id.family.clone()))
                    .collect();
                out.push((t.visual_bounding_rect(), runs));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|s| add(&s.shape, &mut out));
    out
}

/// How long the menu's lines are, by where the menu starts.
fn lines(h: &Deck, left: f32) -> Vec<f32> {
    fn add(shape: &egui::Shape, left: f32, out: &mut Vec<f32>) {
        match shape {
            egui::Shape::Vec(all) => all.iter().for_each(|s| add(s, left, out)),
            egui::Shape::LineSegment { points: [a, b], .. } if a.y == b.y && (a.x - left).abs() < 0.5 && b.x - a.x > 100.0 => out.push(b.x - a.x),
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|s| add(&s.shape, left, &mut out));
    out
}

fn whole(runs: &[(String, FontFamily)]) -> String {
    runs.iter().map(|(t, _)| t.as_str()).collect()
}

/// The open menu's row called `name`: as wide as a menu, unlike the toolbar's buttons.
pub(crate) fn row<'h>(h: &'h Deck, name: &'h str) -> egui_kittest::Node<'h> {
    let fits = |label: &str| label.trim_end() == name || label.strip_prefix(name).is_some_and(|k| menus::press(k.trim()).is_some());
    h.query_all_by_label_contains(name)
        .rfind(|n| n.rect().width() >= 200.0 && n.accesskit_node().label().is_some_and(|l| fits(&l)))
        .unwrap_or_else(|| panic!("no row {name}"))
}

pub(crate) fn open_menu(h: &mut Deck, path: &[&str]) {
    h.get_by_label(path[0]).click();
    steps(h, 4);
    for name in &path[1..] {
        row(h, name).click();
        steps(h, 4);
    }
}

pub(crate) fn house() -> FontFamily {
    FontFamily::Name(starbase_design::header::FAMILY.into())
}

#[test]
fn the_rows_of_every_menu_are_in_the_house_face_and_as_wide_as_the_menu() {
    for (path, items) in all_menus() {
        let names: Vec<&str> = path.split(" › ").collect();
        let mut h = ready();
        open_menu(&mut h, &names);
        let drawn = painted(&h);
        let (mut widths, mut left) = (Vec::new(), 0.0);
        for i in items {
            let (name, keys) = match i {
                Item::Cmd(name, _, _, keys) | Item::Check(name, _, _, keys, _) => (*name, *keys),
                Item::Sub(name, _) => (*name, ""),
                _ => continue,
            };
            let at = row(&h, name).rect();
            widths.push(at.width());
            left = at.left();
            for text in [name, keys].into_iter().filter(|t| !t.is_empty()) {
                let (_, runs) = drawn
                    .iter()
                    .find(|(r, runs)| at.contains(r.center()) && whole(runs) == text)
                    .unwrap_or_else(|| panic!("{path}: {text} isn't drawn whole"));
                for (run, family) in runs {
                    let sign = run.chars().all(|c| "↑↓".contains(c));
                    assert_eq!(*family, if sign { FontFamily::Proportional } else { house() }, "{path} › {name}: {run}");
                }
            }
        }
        assert!(widths.windows(2).all(|w| (w[0] - w[1]).abs() < 0.5), "{path}: a row is wider than its menu {widths:?}");
        // The lines are as wide as the menu was measured: a wider row makes the menu grow past them.
        let lines = lines(&h, left);
        assert_eq!(lines.len(), items.iter().filter(|i| matches!(i, Item::Sep)).count(), "{path}");
        assert!(lines.iter().all(|w| (w - widths[0]).abs() < 0.5), "{path}: lines {lines:?}, rows {}", widths[0]);
    }
}

/// A theme's name can hold signs the house face hasn't got (this harness has no Chinese font at all, so arrows).
#[test]
fn a_theme_with_a_sign_the_house_face_lacks_is_drawn_whole() {
    let mut h = ready();
    h.state_mut().0.shell.set_themes(vec!["↑ North 2026".into(), "Up ↓ down".into()]);
    open_menu(&mut h, &["Slide", "Change theme"]);
    for (name, count) in [("↑ North 2026", 2), ("Up ↓ down", 3)] {
        let drawn = painted(&h);
        let (_, runs) = drawn.iter().find(|(_, runs)| whole(runs) == name).unwrap_or_else(|| panic!("{name} isn't drawn whole"));
        assert_eq!(runs.len(), count, "{runs:?}");
        for (run, family) in runs {
            assert_eq!(*family == FontFamily::Proportional, "↑↓".contains(run.as_str()), "{runs:?}");
        }
    }
}

/// The face is the menu's alone: what else the window writes keeps its own.
#[test]
fn the_notes_keep_their_font() {
    let mut h = ready();
    h.state_mut().0.app.run("slide.notes", json!({"text": "Words for the speaker"})).unwrap();
    if !h.state().0.app.ui.notes {
        h.state_mut().0.app.run("view.notes", json!({})).unwrap();
    }
    steps(&mut h, 4);
    let notes = |h: &Deck| painted(h).into_iter().find(|(_, runs)| whole(runs) == "Words for the speaker").expect("the notes are drawn");
    let before = notes(&h);
    assert!(before.1.iter().all(|(_, f)| *f == FontFamily::Proportional));
    open_menu(&mut h, &["Format", "Text"]);
    assert_eq!(notes(&h), before);
    press(&mut h, "Escape");
    steps(&mut h, 4);
    assert_eq!(notes(&h), before);
}
