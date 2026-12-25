//! Card 540: the one About window, at a desk's and a phone's width, light and dark.
use super::*;
use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT, Queryable};

const ON_GITHUB: &str = "Starbase on GitHub (opens in a new tab)";
const LICENCES: &str = "Open-source licences (opens in a new tab)";

#[derive(Default)]
struct Page {
    targets: Vec<(String, Rect)>,
    text: String,
}

fn window(size: egui::Vec2, look: &'static Look) -> Harness<'static, Page> {
    let mut h = Harness::builder().with_size(size).build_ui_state(
        move |ui, p: &mut Page| {
            let name = ui.label("Page").id;
            ui.add(egui::TextEdit::singleline(&mut p.text)).labelled_by(name);
            p.targets = super::ui(ui.ctx(), look, "../");
        },
        Page::default(),
    );
    super::open(&h.ctx);
    h.run_steps(4);
    h
}

/// Down and up in one frame: `Harness::event` draws a frame for each, and `output` keeps only the last.
fn key(h: &mut Harness<'static, Page>, key: Key) {
    for pressed in [true, false] {
        h.input_mut().events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
    }
    h.step();
}

fn opened(h: &Harness<'static, Page>) -> Option<(String, bool)> {
    h.output().platform_output.commands.iter().find_map(|c| match c {
        egui::OutputCommand::OpenUrl(o) => Some((o.url.clone(), o.new_tab)),
        _ => None,
    })
}

/// The suite's version, read from the file the release is made from; the engines have their own.
#[test]
fn it_shows_the_suites_version_and_one_close_at_every_width() {
    let release = include_str!("../../../Cargo.toml").lines().find_map(|l| l.strip_prefix("version = \"")?.strip_suffix('"')).expect("a version");
    for look in [&Look::LIGHT, &Look::DARK] {
        for size in [vec2(1280.0, 800.0), vec2(360.0, 640.0), vec2(320.0, 480.0)] {
            let h = window(size, look);
            assert!(h.query_by_label(TITLE).is_some());
            assert!(h.query_by_label(&format!("Version {release}")).is_some(), "not version {release}");
            assert_eq!(h.query_all(By::new().role(Role::Button)).count(), 1, "one Close");
            for name in [ON_GITHUB, LICENCES] {
                assert_eq!(h.get_by_label(name).accesskit_node().role(), Role::Link, "{name}");
            }
            let whole = Rect::from_min_size(Pos2::ZERO, size);
            assert_eq!(h.state().targets.len(), 4);
            for (name, r) in &h.state().targets {
                assert!(whole.contains_rect(*r), "{name} {r:?} outside {size:?}");
            }
        }
    }
}

#[test]
fn the_links_open_new_tabs_by_mouse_and_by_keyboard() {
    let mut h = window(vec2(1280.0, 800.0), &Look::LIGHT);
    h.get_by_label(ON_GITHUB).click();
    h.step();
    assert_eq!(opened(&h), Some(("https://github.com/DomeShifter/Starbase".into(), true)));
    h.get_by_label(LICENCES).focus();
    h.step();
    key(&mut h, Key::Enter);
    assert_eq!(opened(&h), Some(("../licences.html".into(), true)));
    assert!(is_open(&h.ctx), "a link leaves the window open");
}

#[test]
fn close_esc_and_a_click_beside_it_close_it() {
    let mut h = window(vec2(1280.0, 800.0), &Look::LIGHT);
    h.get_by_label("Close").click();
    h.run_steps(2);
    assert!(!is_open(&h.ctx), "Close");
    super::open(&h.ctx);
    h.run_steps(3);
    key(&mut h, Key::Escape);
    h.run_steps(2);
    assert!(!is_open(&h.ctx), "Esc");
    super::open(&h.ctx);
    h.run_steps(3);
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos: egui::pos2(20.0, 700.0), button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        h.step();
    }
    h.run_steps(2);
    assert!(!is_open(&h.ctx), "beside it");
    assert!(h.query_by_label(TITLE).is_none());
}

/// Opened while somebody types in a field: what is typed next doesn't land in it, and the window has
/// the keyboard from the start.
#[test]
fn the_page_behind_gets_no_keys() {
    let mut h = window(vec2(1280.0, 800.0), &Look::LIGHT);
    key(&mut h, Key::Escape);
    h.run_steps(2);
    h.get_by_role(Role::TextInput).focus();
    h.step();
    h.event(Event::Text("typed".into()));
    h.run_steps(2);
    assert_eq!(h.state().text, "typed", "control: the field had the keyboard");
    super::open(&h.ctx);
    h.run_steps(2);
    assert!(h.get_by_label("Close").is_focused(), "the window has the keyboard at once");
    for _ in 0..3 {
        h.event(Event::Text("x".into()));
        key(&mut h, Key::Tab);
        assert!(h.ctx.memory(|m| m.focused()).is_some(), "the window keeps the keyboard");
    }
    assert_eq!(h.state().text, "typed");
}

/// The row in the menu under the user icon opens it itself: the app is told nothing, so no app can
/// send the browser elsewhere for it.
#[test]
fn the_account_row_opens_it_in_place() {
    let mut h = Harness::builder().with_size(vec2(800.0, 600.0)).build_ui_state(
        |ui, seen: &mut Vec<crate::account::Action>| {
            egui_extras::install_image_loaders(ui.ctx());
            let me = crate::account::Me { name: "Ada", username: "ada", colour: "#336699", ..Default::default() };
            let out = crate::account::button(ui, &Look::LIGHT, &me, &mut Vec::new());
            seen.extend(out.action);
            super::ui(ui.ctx(), &Look::LIGHT, "../");
        },
        Vec::new(),
    );
    egui::Popup::open_id(&h.ctx, crate::account::menu_id());
    h.run_steps(4);
    h.get_by_label(TITLE).click();
    h.run_steps(4);
    assert!(h.query_by_label(&format!("Version {VERSION}")).is_some());
    assert!(h.state().is_empty(), "{:?}", h.state());
}
