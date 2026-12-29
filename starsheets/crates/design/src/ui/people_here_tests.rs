//! Card 661: the circles of who else has the file open.

use super::people_here::EDITING;
use super::*;
use egui::{Align, Layout, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

const NAMES: [&str; 9] = ["Ada", "Ben", "Cara", "Dan", "Eve", "Finn", "Gus", "Hana", "Ivo"];

fn who(name: &str, username: &str, can: &str) -> Here {
    Here { username: username.into(), name: name.into(), colour: String::new(), can: can.into() }
}

fn some(n: usize) -> Vec<Here> {
    NAMES[..n].iter().map(|n| who(n, &n.to_lowercase(), "edit")).collect()
}

type H = Harness<'static, Vec<(String, Rect)>>;

fn drawn(people: Vec<Here>, rtl: bool) -> H {
    let mut h = Harness::builder().with_size(vec2(600.0, 400.0)).build_ui_state(
        move |ui, at: &mut Vec<(String, Rect)>| {
            ui.style_mut().interaction.tooltip_delay = 0.0;
            let way = if rtl { Layout::right_to_left(Align::Center) } else { Layout::left_to_right(Align::Center) };
            ui.allocate_ui_with_layout(vec2(500.0, 40.0), way, |ui| *at = people_here(ui, &Look::LIGHT, &people, |_, _| None));
        },
        Vec::new(),
    );
    h.run();
    h
}

/// Where each stands, from left to right.
fn order(h: &H) -> Vec<String> {
    let mut at = h.state().clone();
    at.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    at.into_iter().map(|(k, _)| k.trim_start_matches("here:").to_string()).collect()
}

/// The words that show when the pointer rests on `key`: its own label and the hint both say them.
fn rests_on(h: &mut H, key: &str, words: &str) -> bool {
    let at = h.state().iter().find(|(k, _)| k == &format!("here:{key}")).unwrap_or_else(|| panic!("no {key}")).1.center();
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(5);
    h.query_all_by_label(words).count() == 2
}

#[test]
fn the_circles_and_the_rest_name_everybody_once() {
    for rtl in [true, false] {
        for n in [1, 5, 6, 9] {
            let mut h = drawn(some(n), rtl);
            let mut want: Vec<String> = NAMES[..n.min(CIRCLES)].iter().map(|n| n.to_lowercase()).collect();
            if n > CIRCLES {
                want.push("more".into());
                let rest: Vec<String> = NAMES[CIRCLES..n].iter().map(|n| format!("{n}: can edit")).collect();
                assert!(rests_on(&mut h, "more", &rest.join("\n")), "{n} people: the rest is {rest:?}");
            }
            assert_eq!(order(&h), want, "{n} people, right to left {rtl}");
        }
        assert!(order(&drawn(some(0), rtl)).is_empty());
    }
}

#[test]
fn resting_on_a_circle_says_what_they_may_do() {
    let people = vec![
        who("Ada", "ada", "edit"),
        who("Ben", "ben", "comment"),
        who("Cara", "cara", "view"),
        who("Dan", "dan", "something new"),
        who("", "eve", "view"),
    ];
    let mut h = drawn(people, true);
    for (key, words) in
        [("ada", "Ada: can edit"), ("ben", "Ben: can comment"), ("cara", "Cara: viewing"), ("dan", "Dan is here"), ("eve", "eve: viewing")]
    {
        assert!(rests_on(&mut h, key, words), "{words}");
    }
    let mut h = drawn(vec![who("Finn", "finn", EDITING)], true);
    assert!(rests_on(&mut h, "finn", "Finn: editing"));
}

#[test]
fn two_with_the_same_name_are_told_apart() {
    let mut h = drawn(vec![who("Ann", "ann1", "edit"), who("ann ", "ann2", "view"), who("Guest 1", "", "edit")], true);
    assert!(rests_on(&mut h, "ann1", "Ann (ann1): can edit"));
    assert!(rests_on(&mut h, "ann2", "ann (ann2): viewing"));
    assert!(rests_on(&mut h, "Guest 1", "Guest 1: can edit"));
}

#[test]
fn a_person_with_several_tabs_is_one_entry() {
    let tab = |c: &str, p: Here| (c.to_string(), p);
    let tabs = [
        tab("c1", who("Ada", "ada", "edit")),
        tab("c2", who("Ben", "ben", "view")),
        tab("c3", who("Ben", "ben", "edit")),
        tab("c4", who("Ada", "ada", "edit")),
        tab("c5", who("Guest 1", "", "edit")),
        tab("c6", who("Guest 2", "", "edit")),
    ];
    let names = |you: &str, me: &str| others_here(tabs.clone(), you, me).into_iter().map(|p| format!("{} {}", p.name, p.can)).collect::<Vec<_>>();
    assert_eq!(names("c1", "ada"), ["Ben edit", "Guest 1 edit", "Guest 2 edit"], "his strongest right; not your own other tab");
    assert_eq!(names("c5", ""), ["Ada edit", "Ben edit", "Guest 2 edit"]);
}

/// In a header of 1200 px, the smallest window: everything else stays where the shared header has
/// it, and the circles cover nothing.
#[test]
fn the_header_holds_nobody_one_and_nine_people() {
    use crate::header::{Bar, Part, Share, check_app, frame, last_targets, name_box, place, two_line};
    use crate::saved::{Info, Kind};
    for (app, n) in ["sheets", "docs", "slides"].into_iter().flat_map(|app| [0, 1, 9].map(|n| (app, n))) {
        let ctx = egui::Context::default();
        let mut at = Vec::new();
        let people = some(n);
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1200.0, 800.0))), ..Default::default() };
        let mut drawn = ctx.run_ui(input, |ui| {
            egui::Panel::top("h").show_separator_line(false).frame(frame(egui::Color32::WHITE, 0)).show(ui, |ui| {
                place(ui, |ui| {
                    let info = Info::new(Kind::Saved);
                    let bar = Bar {
                        save: &info,
                        dark: false,
                        page: egui::Color32::WHITE,
                        comments: Some(false),
                        share: Some(Share { enabled: true, shared_with: None }),
                        search: true,
                        app,
                        me: Some(crate::account::Me { name: "Zoe", username: "zoe", colour: "#3366cc", ..Default::default() }),
                        place: None,
                    };
                    two_line(ui, &Look::LIGHT, &bar, &["File", "Edit"], &mut |ui, part| {
                        match part {
                            Part::Name(room) => drop(name_box(ui, "Budget", &mut None, room, true, egui::Color32::BLACK)),
                            Part::Menu(_) => drop(ui.label("File")),
                            Part::BeforeShare if app == "slides" => {
                                ui.add_space(crate::topbar::GAP);
                                return Some(ui.add(crate::ui::plain_button(&Look::LIGHT, "Slideshow").min_size(vec2(0.0, 32.0))));
                            }
                            Part::Extras => at = people_here(ui, &Look::LIGHT, &people, |_, _| None),
                            _ => {}
                        }
                        None
                    });
                })
            });
        });
        drawn.textures_delta.clear();
        assert_eq!(check_app(&ctx, 1200.0), Vec::<String>::new(), "{app}, {n} people");
        assert_eq!(at.len(), n.min(CIRCLES + 1), "{app}, {n} people");
        for (key, r) in &at {
            for (name, t) in last_targets(&ctx).iter().filter(|(name, t)| name.starts_with("bar:") && t.is_positive()) {
                assert!(!r.shrink(0.5).intersects(*t), "{app}, {n} people: {key} {r:?} covers {name} {t:?}");
            }
        }
    }
}
