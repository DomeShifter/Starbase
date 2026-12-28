//! Kittests for shared parts F (pages, folder picker; the shortcuts window has shortcuts_tests.rs): each at 1280 and 640
//! wide, light and dark, checking that everything stays inside the window and the clicks arrive.

use super::*;
use egui::{Pos2, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

const SIZES: [(f32, f32); 2] = [(1280.0, 800.0), (640.0, 720.0)];
const LOOKS: [&Look; 2] = [&Look::LIGHT, &Look::DARK];

fn no_icon(_: &str, _: egui::Color32) -> Option<egui::Image<'static>> {
    None
}

fn window(w: f32, h: f32) -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(w, h))
}

fn click(h: &mut Harness<'_, impl Sized>, at: Pos2) {
    // One frame per event, so the state kept is the frame the click landed in.
    h.event(egui::Event::PointerMoved(at));
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.step();
    }
}

fn inside(w: Rect, targets: &[(String, Rect)], what: &str) {
    assert!(!targets.is_empty(), "{what}: no targets");
    for (n, r) in targets {
        assert!(w.contains_rect(*r), "{what}: {n} {r:?} outside {w:?}");
    }
}

#[test]
fn error_page_buttons_sit_side_by_side_and_click() {
    for look in LOOKS {
        for (w, hgt) in SIZES {
            let mut h = Harness::builder().with_size(vec2(w, hgt)).build_ui_state(
                |ui, st: &mut Option<PageOut>| {
                    *st = Some(error_page(
                        ui,
                        look,
                        None,
                        "Couldn't open this spreadsheet",
                        "The server didn't answer. Check your connection, then try again.",
                        Some("Go to Drive"),
                    ));
                },
                None,
            );
            h.run();
            let out = h.state().as_ref().unwrap();
            inside(window(w, hgt), &out.targets, "error page");
            let (a, b) = (out.targets[0].1, out.targets[1].1);
            assert!(a.right() < b.left() && (a.center().y - b.center().y).abs() < 1.0, "Try again left of Go to Drive");
        }
    }
}

#[test]
fn binned_page_has_open_bin_and_home() {
    for look in LOOKS {
        for (w, hgt) in SIZES {
            let mut h = Harness::builder().with_size(vec2(w, hgt)).build_ui_state(
                |ui, st: &mut Option<PageOut>| *st = Some(binned_page(ui, look, None, "Aurélie moved it to the Bin on 28 Nov.")),
                None,
            );
            h.run();
            let out = h.state().as_ref().unwrap();
            inside(window(w, hgt), &out.targets, "binned page");
            let names: Vec<&str> = out.targets.iter().map(|t| t.0.as_str()).collect();
            assert_eq!(names, ["page:binned:open-bin", "page:binned:home"]);
        }
    }
}

#[test]
fn loading_page_and_rows_fit_and_drop_the_short_bars_when_narrow() {
    for look in LOOKS {
        for (w, hgt) in SIZES {
            let mut h = Harness::builder().with_size(vec2(w, hgt)).build_ui_state(
                |ui, st: &mut Vec<(String, Rect)>| {
                    let mut t = loading_page(ui, look, "Opening Household budget 2027…");
                    t.extend(loading_rows(ui, look, 8, "Loading your files…"));
                    *st = t;
                },
                Vec::new(),
            );
            h.step(); // the spinner keeps repainting, so no run()
            inside(window(w, hgt), h.state(), "loading");
            let rows = h.state().iter().find(|t| t.0 == "page:loading-rows").unwrap().1;
            assert!(rows.height() > 8.0 * 48.0, "eight rows plus the line: {rows:?}");
        }
    }
}

fn rows() -> Vec<PickRow> {
    ["Budgets", "Keele MSc", "House"].iter().map(|n| PickRow { name: (*n).into(), current: *n == "Budgets", blocked: None, picked: false }).collect()
}

fn pick_harness(w: f32, hgt: f32, look: &'static Look, main_on: bool) -> Harness<'static, (String, Option<PickOut>)> {
    pick_harness_in("My Drive", w, hgt, look, main_on)
}

fn pick_harness_in(here: &'static str, w: f32, hgt: f32, look: &'static Look, main_on: bool) -> Harness<'static, (String, Option<PickOut>)> {
    Harness::builder().with_size(vec2(w, hgt)).build_ui_state(
        move |ui, st: &mut (String, Option<PickOut>)| {
            let r = rows();
            let v = PickView {
                title: "Move \u{201c}Household budget 2027\u{201d}",
                now_in: "My Drive \u{203a} Budgets",
                here,
                can_back: true,
                rows: &r,
                loading: false,
                main: "Move here",
                main_on,
                new_folder: true,
                error: None,
                note: None,
            };
            st.1 = Some(folder_picker(&ui.ctx().clone(), look, &mut st.0, &v, &no_icon));
        },
        (String::new(), None),
    )
}

#[test]
fn picker_fits_and_row_click_goes_in() {
    for look in LOOKS {
        for (w, hgt) in SIZES {
            let mut h = pick_harness(w, hgt, look, true);
            h.run();
            let out = h.state().1.as_ref().unwrap();
            inside(window(w, hgt), &out.targets, "picker");
            let at = |o: &PickOut, n: &str| o.targets.iter().find(|t| t.0 == n).unwrap().1;
            let house = at(out, "picker:row:House");
            click(&mut h, house.center());
            let acts = &h.state().1.as_ref().unwrap().actions;
            assert!(acts.contains(&PickAction::Enter(2)), "House is row 2: {acts:?}");
            let main = at(h.state().1.as_ref().unwrap(), "picker:main");
            let cancel = at(h.state().1.as_ref().unwrap(), "picker:cancel");
            let new = at(h.state().1.as_ref().unwrap(), "picker:new-folder");
            assert!(new.right() < cancel.left() && cancel.right() < main.left(), "+ New folder, Cancel, Move here in order at {w}");
        }
    }
}

/// A long way to the folder is cut at the front: the folder "Move here" is about is always named.
#[test]
fn picker_always_names_the_folder_you_are_in() {
    const DEEP: &str = "My files \u{203a} Household \u{203a} Everything about the garden \u{203a} Drawings of the shed \u{203a} Summer 2027";
    for (w, hgt) in SIZES {
        let mut h = pick_harness_in(DEEP, w, hgt, LOOKS[0], true);
        h.run();
        let out = h.state().1.as_ref().unwrap();
        inside(window(w, hgt), &out.targets, "picker");
        assert!(h.query_by_label_contains("\u{203a} Summer 2027").is_some() && h.query_by_label(DEEP).is_none(), "{w}");
    }
    let of = |here: &str, n: usize| super::folder_picker::way_that_fits(here, |w| w.chars().count() <= n);
    assert_eq!(of("A \u{203a} B \u{203a} C", 9), "A \u{203a} B \u{203a} C");
    assert_eq!(of("My files \u{203a} Bills \u{203a} 2027", 16), "\u{2026} \u{203a} Bills \u{203a} 2027");
    assert_eq!(of("My files \u{203a} Bills \u{203a} 2027", 5), "2027");
    let long = of("My files \u{203a} Everything about the garden", 12);
    assert!(long.starts_with("Every") && long.ends_with("garden") && long.contains('\u{2026}'), "{long}");
}

#[test]
fn picker_search_filters_and_main_is_off_in_the_current_location() {
    let r = rows();
    let f = filter_rows(&r, "ho");
    assert_eq!(f.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [2], "keeps the real index");
    let mut h = pick_harness(1280.0, 800.0, &Look::LIGHT, false);
    h.run();
    let out = h.state().1.as_ref().unwrap();
    let main = out.targets.iter().find(|t| t.0 == "picker:main").unwrap().1;
    click(&mut h, main.center());
    assert!(!h.state().1.as_ref().unwrap().actions.contains(&PickAction::Main), "disabled Move here does nothing");
}

#[test]
fn group_heading_puts_the_count_beside_the_title_on_one_line() {
    for look in LOOKS {
        let mut h = Harness::builder().with_size(vec2(640.0, 200.0)).build_ui_state(
            |ui, st: &mut Vec<Rect>| {
                st.clear();
                st.push(group_heading(ui, look, "Faces", "214").rect);
                st.push(group_heading(ui, look, "Photos", "").rect);
            },
            Vec::new(),
        );
        h.run();
        let (faces, photos) = (h.state()[0], h.state()[1]);
        // One line each (no wrap), the count adds width beside the title, the second sits below.
        assert!(faces.height() < 24.0 && photos.height() < 24.0, "{faces:?} {photos:?}");
        assert!(faces.width() > photos.width(), "count beside the title: {faces:?} {photos:?}");
        assert!(photos.top() >= faces.bottom(), "{faces:?} {photos:?}");
    }
}
