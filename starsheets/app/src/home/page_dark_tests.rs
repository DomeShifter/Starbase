//! Card 638: a document's preview has the page its owner of the screen chose: dark in dark mode, or
//! white. The two pictures are kept apart, and one that comes too late is not shown.

use serde_json::json;
use starbase_design::page_dark::{PageDark, choose};
use starbase_design::scheme::Scheme;

use super::Thumb;
use super::driver::{Driver, FakeServer, Reply};
use crate::store::Method;

const THUMB: &str = "api/files/d1/thumb";

fn drive() -> (std::rc::Rc<FakeServer>, Driver) {
    let s = FakeServer::new();
    s.on(
        Method::Get,
        "api/files",
        json!({"files": [{"id": "d1", "name": "Letter.docx", "folder": "", "size": 10, "modified": 1, "version": "7-1"}], "folders": []}),
    );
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
