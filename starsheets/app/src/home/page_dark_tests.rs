//! Card 638: a document's preview has the page its owner of the screen chose: dark in dark mode, or
//! white, or a colour, for which the two are repainted. The two pictures are kept apart, and one that comes too late is not shown.

use serde_json::json;
use starbase_design::page_dark::{PageDark, choose};
use starbase_design::scheme::Scheme;

use super::Thumb;
use super::driver::{Driver, FakeServer, Reply};
use crate::store::Method;

const THUMB: &str = "api/files/d1/thumb";

fn server() -> std::rc::Rc<FakeServer> {
    let s = FakeServer::new();
    s.on(
        Method::Get,
        "api/files",
        json!({"files": [{"id": "d1", "name": "Letter.docx", "folder": "", "size": 10, "modified": 1, "version": "7-1"}], "folders": []}),
    );
    s
}

fn drive() -> (std::rc::Rc<FakeServer>, Driver) {
    let s = server();
    s.on_fn(Method::Get, THUMB, |_| Reply::Hold);
    let mut d = Driver::drive(&s);
    d.frames(4);
    (s, d)
}

/// Whether each picture asked for so far was the dark one.
fn asked(s: &FakeServer) -> Vec<bool> {
    s.sent(Method::Get, THUMB).iter().map(|r| r.query("dark").is_some()).collect()
}

/// A picture `width` wide, to know it by.
fn png(width: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, width, 2);
    e.set_color(png::ColorType::Rgba);
    e.write_header().unwrap().write_image_data(&vec![200; width as usize * 8]).unwrap();
    out
}

fn shown(d: &Driver) -> Option<usize> {
    match &d.home().thumbs.get("d1")?.1 {
        Thumb::Ready(t) => Some(t.size()[0]),
        _ => None,
    }
}

#[test]
fn dark_asks_for_the_dark_picture_and_white_for_the_light_one() {
    let (s, mut d) = drive();
    assert_eq!(asked(&s), [false], "light mode");
    crate::theme::set_scheme(Scheme::Dark);
    d.frames(3);
    assert_eq!(asked(&s), [false, true], "dark mode");
    choose(PageDark::White);
    d.frames(3);
    assert_eq!(asked(&s), [false, true, false], "white pages in dark mode");
    crate::theme::set_scheme(Scheme::Light);
    d.frames(3);
    assert_eq!(asked(&s).len(), 3, "light mode has the same one");
}

#[test]
fn a_late_picture_of_the_other_look_is_dropped() {
    let (s, mut d) = drive();
    s.answer_held(THUMB, |_| Reply::Bytes(200, png(9)));
    s.on_fn(Method::Get, THUMB, |r| if r.query("dark").is_some() { Reply::Hold } else { Reply::Bytes(200, png(9)) });
    d.frames(2);
    assert_eq!(shown(&d), Some(9), "light mode");
    crate::theme::set_scheme(Scheme::Dark);
    d.frames(2);
    choose(PageDark::White);
    d.frames(3);
    assert_eq!(asked(&s), [false, true, false]);
    assert_eq!(s.answer_held(THUMB, |_| Reply::Bytes(200, png(6))), 1);
    d.frames(3);
    assert_eq!(shown(&d), Some(9), "the dark one came after it was no longer wanted");
    assert_eq!(asked(&s).len(), 3, "and never took the place of the right one, which would be asked for again");
    // Wanted again, it is asked for again and shown.
    choose(PageDark::Dark);
    d.frames(3);
    s.answer_held(THUMB, |_| Reply::Bytes(200, png(6)));
    d.frames(3);
    assert_eq!(shown(&d), Some(6));
    crate::theme::set_scheme(Scheme::Light);
}

const PAPER_LIGHT: [u8; 3] = [255; 3];
const PAPER_DARK: [u8; 3] = [0x33; 3];
const PHOTO: [u8; 3] = [200, 120, 40];
const MIDNIGHT: [u8; 3] = [0x14, 0x21, 0x3D];
const CREAM: [u8; 3] = [0xFA, 0xF0, 0xDC];

/// A page with its paper, a letter and a photo, one pixel each.
fn page(paper: [u8; 3], letter: [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, 3, 1);
    e.set_color(png::ColorType::Rgb);
    e.write_header().unwrap().write_image_data(&[paper, letter, PHOTO].concat()).unwrap();
    out
}

fn light_page() -> Vec<u8> {
    page(PAPER_LIGHT, [0; 3])
}

fn dark_page() -> Vec<u8> {
    page(PAPER_DARK, [255; 3])
}

thread_local! {
    /// The last picture put on a card in this test (the harness keeps no textures to look at).
    static ON_CARD: std::cell::RefCell<Option<egui::ColorImage>> = const { std::cell::RefCell::new(None) };
}

/// Called by Drive's own code, in tests only, with the picture it is about to show.
pub(super) fn note(img: Option<&egui::ColorImage>) {
    ON_CARD.with(|c| *c.borrow_mut() = img.cloned());
}

/// Draws `n` frames. The colours of the picture put on the card in them, if one was.
fn card(d: &mut Driver, n: usize) -> Option<Vec<[u8; 3]>> {
    note(None);
    d.frames(n);
    let img = ON_CARD.with(|c| c.borrow_mut().take())?;
    Some(img.pixels.iter().map(|c| [c.r(), c.g(), c.b()]).collect())
}

/// Every picture asked for since dark mode came on (light mode asked for one before): whether it is
/// the dark one, with the version when it had to be exact.
fn wanted(s: &FakeServer) -> Vec<(bool, Option<String>)> {
    s.sent(Method::Get, THUMB).iter().skip(1).map(|r| (r.query("dark").is_some(), r.query("exact").and_then(|_| r.query("version")))).collect()
}

#[test]
fn a_colour_repaints_the_two_pictures_of_this_version() {
    for (paper, letter) in [(MIDNIGHT, [255; 3]), (CREAM, [0; 3])] {
        let (s, mut d) = drive();
        choose(PageDark::Colour(paper));
        // The nearer one comes first: alone it is not shown.
        let turned = letter == [255; 3];
        s.on_fn(Method::Get, THUMB, move |r| match r.query("dark").is_some() {
            true if turned => Reply::Bytes(200, dark_page()),
            false if !turned => Reply::Bytes(200, light_page()),
            _ => Reply::Hold,
        });
        crate::theme::set_scheme(Scheme::Dark);
        assert_eq!(card(&mut d, 5), None);
        let v = Some("7-1".to_string());
        assert_eq!(wanted(&s), [(false, v.clone()), (true, v)]);
        // With the one light mode asked for, which nobody waits for any more.
        assert_eq!(s.answer_held(THUMB, |_| Reply::Bytes(200, if turned { light_page() } else { dark_page() })), 2);
        assert_eq!(card(&mut d, 3), Some(vec![paper, letter, PHOTO]), "the paper, the letter, and the photo as it is");
        assert_eq!(wanted(&s).len(), 2, "nothing more is asked");
        assert_eq!(d.home().fetching, 0);
        crate::theme::set_scheme(Scheme::Light);
        choose(PageDark::Dark);
        d.frames(1); // the next one starts in light mode
    }
}

/// The server has only one picture of this version (or none): it is never mixed with another
/// version's; the nearest is shown as it is.
#[test]
fn without_both_pictures_the_nearest_is_shown_unpainted() {
    let old = page([9; 3], [8; 3]);
    for (paper, there, asks, shown) in [
        (MIDNIGHT, "dark", 2, dark_page()),
        (MIDNIGHT, "light", 3, old.clone()),
        (MIDNIGHT, "none", 3, old.clone()),
        (CREAM, "light", 2, light_page()),
        (CREAM, "dark", 3, old.clone()),
    ] {
        let (s, mut d) = drive();
        choose(PageDark::Colour(paper));
        let old2 = old.clone();
        s.on_fn(Method::Get, THUMB, move |r| match (r.query("exact"), r.query("dark").is_some()) {
            // Without exact, the server gives the last picture it has.
            (None, _) => Reply::Bytes(200, old2.clone()),
            (_, true) if there == "dark" => Reply::Bytes(200, dark_page()),
            (_, false) if there == "light" => Reply::Bytes(200, light_page()),
            _ => Reply::Json(404, json!({"error": "no picture of this version"})),
        });
        crate::theme::set_scheme(Scheme::Dark);
        let got = card(&mut d, 6);
        let want = super::decode_png(&shown).unwrap().pixels.iter().map(|c| [c.r(), c.g(), c.b()]).collect::<Vec<_>>();
        assert_eq!(got, Some(want), "{paper:?}, only {there}");
        let asked = wanted(&s);
        assert_eq!(asked.len(), asks, "{paper:?}, only {there}");
        if asks == 3 {
            assert_eq!(asked[2], (paper == MIDNIGHT, None), "the look nearest to the colour");
        }
        s.answer_held(THUMB, |_| Reply::Bytes(200, light_page()));
        d.frames(2);
        assert_eq!(d.home().fetching, 0);
        crate::theme::set_scheme(Scheme::Light);
        choose(PageDark::Dark);
        d.frames(1); // the next one starts in light mode
    }
}

/// Another colour, or White, while the pictures are on their way: the old answers change nothing.
#[test]
fn a_late_pair_for_another_colour_is_dropped() {
    let (s, mut d) = drive();
    crate::theme::set_scheme(Scheme::Dark);
    choose(PageDark::Colour(MIDNIGHT));
    d.frames(2);
    choose(PageDark::Colour(CREAM));
    d.frames(2);
    assert_eq!(wanted(&s).len(), 4);
    let give = |s: &FakeServer| s.answer_held(THUMB, |r| Reply::Bytes(200, if r.query("dark").is_some() { dark_page() } else { light_page() }));
    assert_eq!(give(&s), 5);
    assert_eq!(card(&mut d, 3).unwrap()[0], CREAM);
    choose(PageDark::White);
    d.frames(2);
    give(&s);
    assert_eq!(card(&mut d, 3).unwrap()[0], PAPER_LIGHT);
    assert_eq!(d.home().fetching, 0);
    crate::theme::set_scheme(Scheme::Light);
}
