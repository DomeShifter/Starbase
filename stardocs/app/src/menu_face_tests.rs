//! Card 639: the menu bar's menus in Docs are in the house face, and keep their icons and keys until they are
//! the shared menus too.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
use egui::{FontFamily, Rect};
use egui_kittest::Harness;
use starbase_design::menus;

use crate::icons::menu_icon_name;
use crate::shell::{Item, MENUS};
use crate::shell_tests::{Win, entry, menu, type_text, window};

/// Every text drawn last: where, what, and the font of each run.
fn painted(h: &Harness<'static, Win>) -> Vec<(Rect, String, Vec<FontFamily>)> {
    fn add(shape: &egui::Shape, out: &mut Vec<(Rect, String, Vec<FontFamily>)>) {
        match shape {
            egui::Shape::Vec(all) => all.iter().for_each(|s| add(s, out)),
            egui::Shape::Text(t) => {
                let runs = t.galley.job.sections.iter().map(|s| s.format.font_id.family.clone()).collect();
                out.push((t.visual_bounding_rect(), t.galley.job.text.clone(), runs));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|s| add(&s.shape, &mut out));
    out
}

fn house() -> FontFamily {
    FontFamily::Name(starbase_design::header::FAMILY.into())
}

fn rows_at(path: &[&str]) -> &'static [Item] {
    let mut items = MENUS.iter().find(|(m, _)| *m == path[0]).unwrap().1;
    for name in &path[1..] {
        items = items.iter().find_map(|i| if let Item::Sub(n, inner) = i { (n == name).then_some(*inner) } else { None }).unwrap();
    }
    items
}

#[test]
fn the_rows_are_in_the_house_face_at_each_level_and_fit_their_menu() {
    for path in [&["File"][..], &["Edit"], &["View"], &["Format"], &["Format", "Text"], &["Format", "Text", "Size"], &["Help"]] {
        let mut h = window(1400.0);
        menu(&mut h, path);
        let drawn = painted(&h);
        let mut widths = Vec::new();
        for i in rows_at(path) {
            let (Item::Cmd(name, _, _, keys) | Item::Toggle(name, _, _, keys)) = i else { continue };
            let at = entry(&h, name).rect();
            widths.push(at.width());
            for text in [*name, *keys].into_iter().filter(|t| !t.is_empty()) {
                let (_, _, runs) =
                    drawn.iter().find(|(r, t, _)| at.contains(r.center()) && t == text).unwrap_or_else(|| panic!("{text} isn't drawn whole"));
                assert!(runs.iter().all(|f| *f == house()), "{path:?} › {name}: {text} in {runs:?}");
            }
        }
        assert!(widths.len() > 1 && widths.windows(2).all(|w| (w[0] - w[1]).abs() < 0.5), "{path:?}: {widths:?}");
    }
}

/// The house face has no arrows and bullets: a row that needs one takes `ui::menu_words`, as Slides does.
#[test]
fn the_house_face_has_every_sign_of_the_menus() {
    fn walk(items: &[Item], out: &mut Vec<&'static str>) {
        for i in items {
            match i {
                Item::Cmd(a, _, _, b) | Item::Toggle(a, _, _, b) | Item::Flip(a, b, ..) => out.extend([*a, *b]),
                Item::Sub(a, inner) => {
                    out.push(*a);
                    walk(inner, out);
                }
                Item::Choice(a, ..) => out.push(*a),
                Item::Sep | Item::TableGrid | Item::CustomSpacing => {}
            }
        }
    }
    let mut words = Vec::new();
    MENUS.iter().for_each(|(_, items)| walk(items, &mut words));
    let h = window(1400.0);
    let face = egui::FontId::new(14.0, house());
    let lacks: Vec<&str> = words.into_iter().filter(|w| !h.ctx.fonts_mut(|f| f.has_glyphs(&face, w))).collect();
    assert_eq!(lacks, Vec::<&str>::new());
    assert!(!h.ctx.fonts_mut(|f| f.has_glyphs(&face, "↑")), "control: it can tell");
}

/// The face is the menu's alone.
#[test]
fn the_page_and_the_toolbar_keep_their_fonts() {
    let mut h = window(1400.0);
    type_text(&mut h, "Kept");
    let others = |h: &Harness<'static, Win>| -> Vec<(String, Vec<FontFamily>)> {
        painted(h).into_iter().filter(|(_, t, runs)| !t.is_empty() && runs.iter().any(|f| *f != house())).map(|(_, t, r)| (t, r)).collect()
    };
    let before = others(&h);
    assert!(!before.is_empty(), "control: something is in the app's own font");
    menu(&mut h, &["Format", "Text"]);
    assert_eq!(others(&h), before);
}

/// Until Docs takes the shared menus, only its Help menu does: the others keep their icons.
#[test]
fn the_other_menus_keep_their_icons() {
    let none = ["Make a copy", "Share", "Version history", "Chart", "Show ruler", "Show the menus"];
    for (menu, rows) in menus::ALL.iter().filter(|(m, _)| *m != "Help") {
        for s in *rows {
            assert_eq!(menu_icon_name(s.name), (!none.contains(&s.name)).then_some(s.icon), "{menu} › {}", s.name);
        }
    }
}
