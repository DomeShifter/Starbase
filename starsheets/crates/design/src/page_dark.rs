//! Card 638: the colour a document's pages have on this person's screen in dark mode, kept on the
//! account (`docs.page_dark`). It is paint: nothing of it reaches the file, a print or a download.
//! Docs draws its pages by it, Drive shows the matching preview picture. In light mode pages are
//! always white. No egui.

use serde_json::Value;
use std::cell::RefCell;

/// The account setting: `"dark"`, `"white"` or a colour, `"#RRGGBB"`. Never chosen = dark.
pub const NAME: &str = "docs.page_dark";
/// Its row in the Settings window.
pub const ROW: &str = "docs.page.dark";

/// Red, green, blue.
pub type Rgb = [u8; 3];

/// The colours Settings offers, by name. The first is the one "Colour" starts with.
pub const COLOURS: [(&str, Rgb); 6] = [
    ("Cream", [0xFA, 0xF0, 0xDC]),
    ("Soft green", [0xCC, 0xE8, 0xCF]),
    ("Light grey", [0xE8, 0xEA, 0xED]),
    ("Black", [0x00, 0x00, 0x00]),
    ("Midnight", [0x14, 0x21, 0x3D]),
    ("Warm dark", [0x2B, 0x26, 0x22]),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PageDark {
    #[default]
    Dark,
    White,
    Colour(Rgb),
}

impl PageDark {
    /// Anything unknown can only come from a later version of the page than this one: dark, as if
    /// nothing was chosen, and it stays on the account.
    fn read(v: Option<&Value>) -> PageDark {
        match v.and_then(Value::as_str) {
            Some("white") => PageDark::White,
            Some(s) => hex(s).map_or(PageDark::Dark, PageDark::Colour),
            None => PageDark::Dark,
        }
    }

    fn word(self) -> String {
        match self {
            PageDark::Dark => "dark".into(),
            PageDark::White => "white".into(),
            PageDark::Colour([r, g, b]) => format!("#{r:02X}{g:02X}{b:02X}"),
        }
    }
}

/// `"#RRGGBB"`.
fn hex(s: &str) -> Option<Rgb> {
    let digits = s.strip_prefix('#').filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

thread_local! {
    /// A choice made before the account answered: used at once, kept on the account when it does.
    static EARLY: RefCell<Option<PageDark>> = const { RefCell::new(None) };
}

/// The choice in use. Before the account answers: one made on this page, else the browser's copy.
pub fn chosen() -> PageDark {
    if let Some(early) = EARLY.with(|e| *e.borrow()) {
        if crate::settings_sync::set(NAME, early.word().into()).is_ok() {
            EARLY.with(|e| *e.borrow_mut() = None);
        }
        return early;
    }
    PageDark::read(crate::settings_sync::get_or_kept(NAME).as_ref())
}

pub fn choose(to: PageDark) {
    if crate::settings_sync::set(NAME, to.word().into()).is_err() {
        EARLY.with(|e| *e.borrow_mut() = Some(to));
    }
}

/// Whether pages are drawn dark (dark paper, the colours turned), in an app that is in dark mode or not.
pub fn dark_pages(dark_mode: bool) -> bool {
    dark_mode
        && match chosen() {
            PageDark::Dark => true,
            PageDark::White => false,
            PageDark::Colour(c) => is_dark(c),
        }
}

/// The paper this person chose for the pages; `None` = the usual dark or white one.
pub fn paper(dark_mode: bool) -> Option<Rgb> {
    match chosen() {
        PageDark::Colour(c) if dark_mode => Some(c),
        _ => None,
    }
}

/// Whether white letters read better on `c` than black ones: a page of this colour is a dark page.
pub fn is_dark(c: Rgb) -> bool {
    let lin = |v: u8| {
        let s = f32::from(v) / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    let light = 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2]);
    // WCAG contrast: 1.05 / (light + 0.05) for white, (light + 0.05) / 0.05 for black.
    (light + 0.05) * (light + 0.05) < 1.05 * 0.05
}

/// The grey of the usual dark page, which the dark preview picture is drawn on.
const DARK_PAPER: i32 = 51;

/// Repaints a preview for the paper `to`: made once per picture, then asked for each pixel, from the
/// same pixel of the light and the dark picture of one version. Where the two are equal it belongs
/// to a picture, or is a colour that stays on every page: it is kept.
pub fn repainter(to: Rgb) -> impl Fn(Rgb, Rgb) -> Rgb {
    let turned = is_dark(to);
    move |light, dark| {
        if light == dark {
            return light;
        }
        std::array::from_fn(|i| {
            let p = i32::from(to[i]);
            let v = if turned { p + (i32::from(dark[i]) - DARK_PAPER) * (255 - p) / (255 - DARK_PAPER) } else { i32::from(light[i]) * p / 255 };
            v.clamp(0, 255) as u8
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CREAM: Rgb = COLOURS[0].1;
    const MIDNIGHT: Rgb = COLOURS[4].1;

    fn repaint(light: Rgb, dark: Rgb, to: Rgb) -> Rgb {
        repainter(to)(light, dark)
    }

    #[test]
    fn dark_unless_another_was_chosen_and_never_in_light_mode() {
        assert_eq!(PageDark::read(None), PageDark::Dark);
        let all =
            [("dark", PageDark::Dark), ("white", PageDark::White), ("#14213D", PageDark::Colour(MIDNIGHT)), ("#faf0dc", PageDark::Colour(CREAM))];
        for (stored, want) in all {
            let v = Value::from(stored);
            assert!(crate::settings::check(NAME, &v).is_ok(), "{stored} can be kept");
            assert_eq!(PageDark::read(Some(&v)), want, "{stored}");
            assert_eq!(want.word().to_lowercase(), stored.to_lowercase(), "and is written the same");
        }
        assert!(dark_pages(true) && !dark_pages(false), "never chosen");
        for (c, dark, own) in [
            (PageDark::White, false, None),
            (PageDark::Colour(MIDNIGHT), true, Some(MIDNIGHT)),
            (PageDark::Colour(CREAM), false, Some(CREAM)),
            (PageDark::Dark, true, None),
        ] {
            choose(c);
            assert_eq!((chosen(), dark_pages(true), paper(true)), (c, dark, own), "used before the account answers");
            assert_eq!((dark_pages(false), paper(false)), (false, None), "{c:?} in light mode");
        }
    }

    #[test]
    fn junk_is_refused() {
        let junk = ["White", "", "#FFF", "#GGGGGG", "14213D", "#14213D0", "#14213D ", "#+14213", "#é4213", "url(#14213D)", "Midnight"];
        for v in junk.map(Value::from).into_iter().chain([Value::from(1), Value::from(true), serde_json::json!(["#14213D"])]) {
            assert!(crate::settings::check(NAME, &v).is_err(), "{v}");
            assert_eq!(PageDark::read(Some(&v)), PageDark::Dark, "{v} is not used either");
        }
    }

    #[test]
    fn a_colour_is_dark_where_white_reads_better() {
        for (name, c) in COLOURS {
            assert_eq!(is_dark(c), ["Black", "Midnight", "Warm dark"].contains(&name), "{name}");
        }
        assert!(is_dark([0x75; 3]) && !is_dark([0x76; 3]), "the two are equal between these greys");
        assert!(is_dark([0, 0, 255]) && !is_dark([0, 255, 0]));
    }

    #[test]
    fn a_preview_is_repainted_as_docs_draws_the_page() {
        let (white, black, grey) = ([255; 3], [0; 3], [51; 3]);
        for (name, p) in COLOURS {
            assert_eq!(repaint(white, grey, p), p, "{name}: the paper");
            let letters = if is_dark(p) { white } else { black };
            assert_eq!(repaint(black, white, p), letters, "{name}: the letters");
            for photo in [white, black, grey, [200, 10, 90], [20, 20, 20]] {
                assert_eq!(repaint(photo, photo, p), photo, "{name}: a photo's pixel");
            }
        }
        // Darker than the usual dark paper, as a dimmed highlight: never below nothing.
        assert_eq!(repaint([255, 255, 0], [0x4A, 0x4A, 0x10], MIDNIGHT), [46, 58, 28]);
        assert_eq!(repaint([255, 255, 0], [0x4A, 0x4A, 0x10], [0; 3]), [28, 28, 0]);
        assert_eq!(repaint([255, 0, 0], [255, 106, 106], CREAM), [250, 0, 0]);
    }
}
