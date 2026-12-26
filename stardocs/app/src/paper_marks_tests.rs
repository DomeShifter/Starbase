//! Card 638: commented and selected text can be told from every paper, and read on it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use super::*;

/// The six colours Settings offers, the ones that failed when this was written, and a net over all colours.
fn papers() -> Vec<Rgb> {
    let own = starbase_design::page_dark::COLOURS.map(|(_, [r, g, b])| Rgb(r, g, b));
    let named = [Rgb::WHITE, Rgb(0x33, 0x33, 0x33), Rgb(0x75, 0x75, 0x75), Rgb(0x76, 0x76, 0x76), Rgb(0x80, 0x80, 0x80)];
    let marks = [Tokens::dark().accent, HIGHLIGHT, HIGHLIGHT_ACTIVE].map(|c| Rgb(c.r(), c.g(), c.b()));
    let step = || (0..=255_u8).step_by(17);
    let net = step().flat_map(move |r| step().flat_map(move |g| step().map(move |b| Rgb(r, g, b))));
    own.into_iter().chain(named).chain(marks).chain(net).collect()
}

fn none_of(what: &str, bad: Vec<(Rgb, String)>) {
    assert!(bad.is_empty(), "{what}: {} papers, such as {:?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
}

#[test]
fn the_measures_are_right() {
    assert!((apart(Rgb::WHITE, Rgb::BLACK) - 1.0).abs() < 0.001);
    assert_eq!(apart(Rgb(1, 2, 3), Rgb(1, 2, 3)), 0.0);
    assert_eq!(covered(Rgb::WHITE, Tokens::dark().selection), Rgb(211, 219, 250));
    assert_eq!(covered(Rgb(9, 99, 200), Color32::TRANSPARENT), Rgb(9, 99, 200));
}

#[test]
fn commented_text_is_seen_on_every_paper() {
    // As clearly as on white pages, and the comment in use as clearly beside another one.
    let least = apart(Rgb(0xFE, 0xF2, 0xCD), Rgb::WHITE);
    let mut bad = Vec::new();
    for p in papers() {
        let page = look(p);
        let [plain, used] = on(p).comments.map(|c| page.ink_fill(Rgb(c.r(), c.g(), c.b())));
        let far = [apart(plain, p), apart(used, p), apart(plain, used)];
        let read = contrast(letters(p), plain).min(contrast(letters(p), used));
        if far.iter().any(|d| *d < least) || read < 4.5 {
            bad.push((p, format!("{far:.3?} of {least:.3}, text {read:.2}")));
        }
    }
    none_of("commented text", bad);
}

#[test]
fn a_selection_is_seen_and_read_on_every_paper() {
    let least = contrast(Rgb::WHITE, Rgb(211, 219, 250));
    let mut bad = Vec::new();
    for p in papers() {
        let (wash, edge) = on(p).selection;
        let (paper, text) = (covered(p, wash), covered(letters(p), wash));
        let lined = edge.width >= 1.0 && contrast(Rgb(edge.color.r(), edge.color.g(), edge.color.b()), p) >= 4.5;
        let (seen, read) = (contrast(paper, p), contrast(text, paper));
        if (seen < least && !lined) || read < 4.5 {
            bad.push((p, format!("seen {seen:.2} of {least:.2}, line {lined}, text {read:.2}")));
        }
    }
    none_of("selected text", bad);
}

/// The engine's rule for text (StarDocs 0075), as Docs uses it: what reads on white reads on every paper,
/// also where it is commented on.
#[test]
fn text_of_every_colour_is_read_on_every_paper() {
    let stored = [Rgb::BLACK, Rgb(0x59, 0x59, 0x59), Rgb(0xC0, 0, 0), Rgb(0x2F, 0x54, 0x96), Rgb(0, 0x61, 0), Rgb(0x70, 0x30, 0xA0)];
    let mut bad = Vec::new();
    for p in papers() {
        let page = look(p);
        let fill = on(p).comments[0];
        let fill = Rgb(fill.r(), fill.g(), fill.b());
        for c in stored {
            let (plain, noted) = (contrast(page.ink_text(c, None), p), contrast(page.ink_text(c, Some(fill)), page.ink_fill(fill)));
            let wanted = contrast(c, fill).min(4.5);
            if plain < 4.5 || noted < wanted {
                bad.push((p, format!("{c:?}: {plain:.2}, commented {noted:.2}")));
            }
        }
    }
    none_of("coloured text", bad);
}
