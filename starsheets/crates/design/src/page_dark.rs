//! Card 638: the colour a document's pages have on this person's screen in dark mode, kept on the
//! account (`docs.page_dark`). It is paint: nothing of it reaches the file, a print or a download.
//! Docs draws its pages by it, Drive asks for the matching preview picture. In light mode pages are
//! always white. No egui.

use serde_json::Value;
use std::cell::RefCell;

/// The account setting: `"dark"`, `"white"` or a colour, `"#RRGGBB"`. Never chosen = dark.
pub const NAME: &str = "docs.page_dark";
/// Its row in the Settings window.
pub const ROW: &str = "docs.page.dark";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PageDark {
    #[default]
    Dark,
    White,
}

impl PageDark {
    /// A colour can only come from a later version of the page than this one: dark, as if nothing
    /// was chosen, and it stays on the account.
    fn read(v: Option<&Value>) -> PageDark {
        if v.and_then(Value::as_str) == Some("white") { PageDark::White } else { PageDark::Dark }
    }

    fn word(self) -> &'static str {
        match self {
            PageDark::Dark => "dark",
            PageDark::White => "white",
        }
    }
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

/// Whether pages are drawn dark, in an app that is in dark mode or not.
pub fn dark_pages(dark_mode: bool) -> bool {
    dark_mode && chosen() == PageDark::Dark
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_unless_white_was_chosen_and_never_in_light_mode() {
        assert_eq!(PageDark::read(None), PageDark::Dark);
        for (stored, want) in [("dark", PageDark::Dark), ("white", PageDark::White), ("#FFEEDD", PageDark::Dark)] {
            let v = Value::from(stored);
            assert!(crate::settings::check(NAME, &v).is_ok(), "{stored} can be kept");
            assert_eq!(PageDark::read(Some(&v)), want, "{stored}");
        }
        assert!(dark_pages(true) && !dark_pages(false), "never chosen");
        choose(PageDark::White);
        assert!(!dark_pages(true) && !dark_pages(false), "used before the account answers");
        choose(PageDark::Dark);
        assert!(dark_pages(true) && !dark_pages(false));
    }

    #[test]
    fn junk_is_refused() {
        for v in [Value::from("White"), Value::from(""), Value::from("#FFF"), Value::from("#GGGGGG"), Value::from(1), Value::from(true)] {
            assert!(crate::settings::check(NAME, &v).is_err(), "{v}");
        }
    }
}
