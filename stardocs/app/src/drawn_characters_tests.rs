//! Card 618: a ticked box in Docs showed a question mark, because no font Docs brings has Word's
//! ticked box, and a browser has no other fonts to ask. Every character Docs itself puts in a
//! document must be in the fonts it brings, or be drawn by the page.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use serde_json::{Value, json};
use wordcraft_doc::ControlKind;
use wordcraft_fonts::FontDb;
use wordcraft_render::{RenderOptions, render_page};

use crate::shell::{Item, MENUS};
use crate::shell_tests::{Win, body_text, run, steps, window};

type H = egui_kittest::Harness<'static, Win>;

/// Not in our fonts yet, and still shown as a missing character: the bullet "Arrowhead" and the
/// face AutoCorrect makes of ":(". Nothing may be added here; take one out once it is drawn.
const STILL_MISSING: [char; 2] = ['\u{27A2}', '\u{2639}'];

/// The fonts Docs has in a browser at its first frame, with none of this computer's.
fn browser_fonts() -> FontDb {
    let db = FontDb::with_font_dirs(Vec::new());
    for (files, what) in crate::bundled_fonts::at_start() {
        let n = files.len();
        assert_eq!(db.add_document_fonts(files), n, "{what}");
    }
    db
}

/// The bullets the menus offer.
fn menu_bullets(items: &[Item], out: &mut Vec<(char, &'static str)>) {
    for i in items {
        match i {
            Item::Sub(_, sub) => menu_bullets(sub, out),
            Item::Cmd(label, "para.bullets", params, _) => {
                let kind = serde_json::from_str::<Value>(params).unwrap()["kind"].as_str().unwrap_or_default().to_string();
                let mut c = kind.chars();
                if let (Some(bullet), None) = (c.next(), c.next()) {
                    out.push((bullet, label));
                }
            }
            _ => {}
        }
    }
}

/// Every character Docs puts in a document without the writer typing it, and where it comes from.
fn inserted() -> Vec<(char, &'static str)> {
    let mut out: Vec<(char, &'static str)> = Vec::new();
    for (_, items) in MENUS {
        menu_bullets(items, &mut out);
    }
    assert!(out.len() >= 5, "the bullets in the menus: {out:?}");
    out.extend((0..3).map(|level| (wordcraft_doc::numbering::default_bullet(level), "a list's own bullet")));
    let autocorrect = wordcraft_engine::cmd::tools::AUTOCORRECT;
    out.extend(autocorrect.iter().flat_map(|(from, to)| to.chars().map(move |c| (c, *from))));
    // As typed: quotes, dashes, and "> ", "-> ", "=> " at the start of a line.
    out.extend("\u{2018}\u{2019}\u{201C}\u{201D}\u{2013}\u{2014}\u{2026}\u{27A2}\u{2794}\u{21E8}".chars().map(|c| (c, "as typed")));
    if let ControlKind::CheckBox { checked_char, unchecked_char, .. } = ControlKind::check_box() {
        out.extend([(checked_char, "a ticked box"), (unchecked_char, "an empty box")]);
    }
    out
}

#[test]
fn every_character_docs_inserts_has_a_glyph() {
    let db = browser_fonts();
    let drawn = |c: char| c.is_whitespace() || db.fallback_for(c, u32::MAX).is_some();
    let missing: Vec<_> = inserted().into_iter().filter(|(c, _)| !drawn(*c) && !STILL_MISSING.contains(c)).collect();
    assert!(missing.is_empty(), "no bundled font has {missing:?}");
    for c in STILL_MISSING {
        assert!(!drawn(c), "{c} is drawn now: take it out of STILL_MISSING");
    }
}

/// A page with only a check box on it.
fn page_with_box() -> H {
    let mut h = window(1400.0);
    run(&mut h, "developer.checkBox", json!({"tag": "b"}));
    steps(&mut h, 2);
    h
}

fn tick(h: &mut H, value: bool) {
    run(h, "developer.toggleCheckBox", json!({"control": "b", "value": value}));
}

/// What is on the page, painted `scale` pixels to the point: the pixels it takes (left, top,
/// right, bottom) and how many are at least half as strong as the strongest.
fn ink(h: &mut H, scale: f32, dark: bool) -> ([u32; 4], usize) {
    let s = &mut h.state_mut().app.session;
    let l = s.layout();
    let img = render_page(&s.doc, &l.pages[0], scale, &RenderOptions { dark, ..RenderOptions::default() });
    let px = img.pixels.as_chunks::<4>().0;
    let paper = i32::from(px[0][1]);
    let strength = |p: &[u8; 4]| (i32::from(p[1]) - paper).abs();
    let full = px.iter().map(strength).max().unwrap();
    assert!(full > 60, "something is painted");
    let (mut at, mut n) = ([u32::MAX, u32::MAX, 0, 0], 0);
    for (i, p) in px.iter().enumerate() {
        let (x, y) = (i as u32 % img.width, i as u32 / img.width);
        if strength(p) * 2 >= full {
            at = [at[0].min(x), at[1].min(y), at[2].max(x), at[3].max(y)];
            n += 1;
        }
    }
    (at, n)
}

#[test]
fn ticking_a_box_changes_neither_its_size_nor_its_place() {
    let mut h = page_with_box();
    for dark in [false, true] {
        for scale in [1.0, 4.0 / 3.0, 1.5, 2.0, 8.0 / 3.0, 4.0] {
            tick(&mut h, false);
            let (empty, line) = ink(&mut h, scale, dark);
            tick(&mut h, true);
            let (ticked, filled) = ink(&mut h, scale, dark);
            assert_eq!(empty, ticked, "at {scale}, dark {dark}");
            assert_eq!(empty[2] - empty[0], empty[3] - empty[1], "a square at {scale}");
            assert!(filled > line, "ticked looks different at {scale}: {filled} and {line} pixels");
        }
    }
    assert_eq!(body_text(&mut h), "\u{2612}", "the document keeps Word's character");
}

#[test]
fn a_ticked_box_is_no_missing_character() {
    let mut h = page_with_box();
    tick(&mut h, true);
    let s = &mut h.state_mut().app.session;
    let l = s.layout();
    let m = l.missing_glyphs(&s.doc, &RenderOptions::default().display, None);
    assert!(m.chars.is_empty(), "{:?}", m.chars);
}
