//! The StarSheets palette: GridCraft's tokens with Sheets-style colours (docs/sheets-reference.md §1).
//! Only colours change here; sizes and fonts follow later in phase 1.

use egui::Color32;
use gridcraft_ui_egui::theme::{self, Tokens};
use starbase_design::scheme::Scheme;

use starbase_design::current::sheets as ds;

/// A design-crate colour (`0xRRGGBB`) as an egui colour.
pub const fn rgb(hex: u32) -> Color32 {
    let [r, g, b] = starbase_design::parts(hex);
    Color32::from_rgb(r, g, b)
}

/// A design-crate colour with transparency (not premultiplied) as an egui colour.
pub fn rgba([r, g, b, a]: starbase_design::Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Sheets blue (selection, accent).
pub const BLUE: Color32 = rgb(ds::BLUE);
/// Page background behind the chrome.
pub const PAGE: Color32 = rgb(ds::PAGE);
/// The toolbar pill.
pub const TOOLBAR: Color32 = rgb(ds::TOOLBAR);

thread_local! {
    /// The toolbar background chosen in Settings › Style (None = TOOLBAR).
    static TOOLBAR_CHOICE: std::cell::Cell<Option<Color32>> = const { std::cell::Cell::new(None) };
}

/// The toolbar's background: the Settings › Style choice, or Google's pale blue.
pub fn toolbar() -> Color32 {
    TOOLBAR_CHOICE.with(|c| c.get()).unwrap_or(TOOLBAR)
}

/// Sets (or with None, resets) the toolbar background; the next frame draws it.
pub fn set_toolbar(colour: Option<Color32>) {
    TOOLBAR_CHOICE.with(|c| c.set(colour));
}
/// The Share button.
pub const SHARE: Color32 = rgb(ds::SHARE);
pub const TEXT: Color32 = rgb(ds::TEXT);
pub const TEXT_DIM: Color32 = rgb(ds::TEXT_DIM);
pub const HOVER: Color32 = rgb(ds::HOVER);
/// Menu row hover.
pub const MENU_HOVER: Color32 = rgb(ds::MENU_HOVER);
/// Menu dividers.
pub const DIVIDER: Color32 = rgb(ds::DIVIDER);
/// Pressed buttons.
pub const PRESSED: Color32 = rgb(ds::PRESSED);
/// A toolbar button that is on (Bold on a bold cell): Google's light blue, as in Starbase Docs.
pub const ON: Color32 = rgb(ds::ON);
/// The thin box round the font size.
pub const BOX: Color32 = rgb(ds::BOX);
/// The active sheet tab's background.
pub const ACTIVE_TAB: Color32 = rgb(ds::ACTIVE_TAB);

/// The look of the shared command search (crates/cmdsearch), Deep Space like the other dialogs.
pub fn cmd_look() -> starbase_cmdsearch::Look {
    starbase_cmdsearch::Look { card: card(), text: text(), dim: text_dim(), hover: menu_hover(), radius: 8 }
}

pub fn light() -> Tokens {
    let mut t = Tokens::light();
    t.window = PAGE;
    t.ribbon = PAGE;
    t.ribbon_border = rgb(ds::RIBBON_BORDER);
    t.text = TEXT;
    t.text_dim = TEXT_DIM;
    t.accent = BLUE;
    t.accent_dark = rgb(ds::ACCENT_DARK);
    t.accent_soft = rgb(ds::ACCENT_SOFT);
    t.hover = HOVER;
    t.pressed = PRESSED;
    t.gridline = rgb(ds::GRIDLINE);
    t.header_bg = rgb(ds::HEADER_BG);
    t.header_text = TEXT_DIM;
    t.header_line = rgb(ds::HEADER_LINE);
    t.header_sel_bg = rgb(ds::HEADER_SEL_BG);
    t.header_sel_text = rgb(ds::HEADER_SEL_TEXT);
    t.header_all_bg = rgb(ds::HEADER_ALL_BG);
    t.sel_fill = rgba(ds::SEL_FILL);
    t.active_row = rgba(ds::ACTIVE_ROW);
    t.sel_border = BLUE;
    t.tab_bar = PAGE;
    t.tab_active = rgb(ds::ACTIVE_TAB);
    t.status_bar = PAGE;
    t.sheet_fill = BLUE;
    t.sheet_focus = BLUE;
    t.error_check_green = rgb(ds::ERROR_CHECK_GREEN);
    t.sheets_marks = true;
    t.sheets_formula_bar = true;
    t.on_accent = rgb(ds::ON_ACCENT);
    t
}

/// Installs the palette (dark keeps GridCraft's for now) and re-applies egui's visuals.
pub fn install(ctx: &egui::Context) {
    let mut dark = Tokens::dark();
    dark.sheets_marks = true;
    dark.sheets_formula_bar = true;
    Tokens::install(ctx, light(), dark);
    theme::apply(ctx, false);
    // Padding, corners and shadows for every window, menu and dialog (house.rs).
    crate::house::install(ctx);
}

thread_local! {
    /// Photo Mode's dark look is on (home/photos/shell.rs): the colour functions below answer dark.
    static PHOTO_DARK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether Photo Mode's dark look is showing.
pub fn photo_dark() -> bool {
    PHOTO_DARK.with(|c| c.get())
}

/// Turns Photo Mode's dark look on or off (the caller re-applies the egui visuals, see `sync_dark`).
pub fn set_photo_dark(on: bool) {
    PHOTO_DARK.with(|c| c.set(on));
}

/// Re-applies the visuals when Photo Mode's dark look changed: dark egui visuals, then the house style over them.
pub fn sync_dark(ctx: &egui::Context, want: bool) {
    if want != photo_dark() {
        set_photo_dark(want);
        theme::apply(ctx, want);
        crate::house::install(ctx);
        // The new look shows on the next frame even if nothing else moves.
        ctx.request_repaint();
    }
}

thread_local! {
    /// The person's colour scheme choice (card 121), read from this browser on first use.
    static SCHEME: std::cell::Cell<Option<Scheme>> = const { std::cell::Cell::new(None) };
}

/// The colour scheme choice: Match system, Light or Dark.
pub fn scheme() -> Scheme {
    SCHEME.with(|c| {
        c.get().unwrap_or_else(|| {
            let s = starbase_design::scheme::load();
            c.set(Some(s));
            s
        })
    })
}

/// Remembers a new colour scheme choice (in this browser, and for the next frame).
pub fn set_scheme(s: Scheme) {
    SCHEME.with(|c| c.set(Some(s)));
    starbase_design::scheme::save(s);
}

/// Takes the choice saved to the account (on sign-in): shown at once and cached in this browser,
/// without saving it back.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the account reply that calls it is browser-only"))]
pub fn adopt_scheme(s: Scheme) {
    if scheme() != s {
        set_scheme(s);
    }
}

/// Whether the Drive and the apps draw dark: the choice wins over the computer's setting.
/// (Photos is dark whatever this says, see `sync_dark`.)
pub fn drive_dark() -> bool {
    scheme().is_dark(starbase_design::scheme::system_dark())
}

/// Like `TEXT`, but dark in Photo Mode's dark look.
pub fn text() -> Color32 {
    if photo_dark() { rgb(ds::dark::TEXT) } else { TEXT }
}

/// Like `TEXT_DIM`, but dark in Photo Mode's dark look.
pub fn text_dim() -> Color32 {
    if photo_dark() { rgb(ds::dark::TEXT_DIM) } else { TEXT_DIM }
}

/// Like `SHARE`, but dark in Photo Mode's dark look.
pub fn share() -> Color32 {
    if photo_dark() { rgb(ds::dark::SHARE) } else { SHARE }
}

/// Like `BOX`, but dark in Photo Mode's dark look.
pub fn edge() -> Color32 {
    if photo_dark() { rgb(ds::dark::EDGE) } else { BOX }
}

/// Like `DIVIDER`, but dark in Photo Mode's dark look.
pub fn divider() -> Color32 {
    if photo_dark() { rgb(ds::dark::DIVIDER) } else { DIVIDER }
}

/// Like `PAGE`, but dark in Photo Mode's dark look.
pub fn page() -> Color32 {
    if photo_dark() { rgb(ds::dark::PAGE) } else { PAGE }
}

/// Like `MENU_HOVER`, but dark in Photo Mode's dark look.
pub fn menu_hover() -> Color32 {
    if photo_dark() { rgb(ds::dark::MENU_HOVER) } else { MENU_HOVER }
}

/// Like `HOVER`, but dark in Photo Mode's dark look.
pub fn hover() -> Color32 {
    if photo_dark() { rgb(ds::dark::HOVER) } else { HOVER }
}

/// A card, field or panel: white, or a step lighter than the page in the dark look.
pub fn card() -> Color32 {
    if photo_dark() { rgb(ds::dark::CARD) } else { rgb(ds::CARD) }
}

/// Raised surfaces and selected items in the Drive layout.
pub fn drive_surface() -> Color32 {
    if photo_dark() { rgb(ds::dark::DRIVE_SURFACE) } else { TOOLBAR }
}

pub fn drive_selection() -> Color32 {
    if photo_dark() { rgb(ds::dark::DRIVE_SELECTION) } else { SHARE }
}

/// The colours for the shared design pieces (`starbase_design::ui`, card #70): dark in Photo Mode's
/// dark look, light everywhere else (the same switch as `text()`).
pub fn look() -> &'static starbase_design::ui::Look {
    starbase_design::ui::Look::pick(photo_dark())
}

#[cfg(test)]
mod dialog_text_tests {
    use super::*;

    /// Dialog values (Drive Details: Type, Owner, Size, Your access) use `text()` and labels
    /// `text_dim()` on `card()`: both must pass 4.5:1 in the dark look and the light one.
    #[test]
    fn dialog_text_passes_contrast_in_dark_and_light() {
        for dark in [true, false] {
            set_photo_dark(dark);
            let hex = |c: Color32| [c.r(), c.g(), c.b()];
            let ratio = |a: Color32, b: Color32| {
                let (a, b) = (hex(a), hex(b));
                starbase_design::contrast(u32::from_be_bytes([0, a[0], a[1], a[2]]), u32::from_be_bytes([0, b[0], b[1], b[2]]))
            };
            assert!(ratio(text(), card()) >= 4.5, "values, dark={dark}");
            assert!(ratio(text_dim(), card()) >= 4.5, "labels, dark={dark}");
        }
        set_photo_dark(false);
    }
}

#[cfg(test)]
mod start_look_tests {
    /// Card 256: a dark loading screen must not turn light on the way into the app.
    #[test]
    fn the_pages_follow_the_loading_screens_look() {
        let sheets = include_str!("../index.html");
        // The sign-in page follows the class the head script sets (the saved choice), not only the computer.
        assert!(!sheets.contains("@media (prefers-color-scheme: dark) {"), "sign-in page must follow html.sb-dark");
        assert!(sheets.contains("html.sb-dark #ss_signin_back { background: #0F1117;"));
        for page in [sheets, include_str!("../../../stardocs/app/index.html"), include_str!("../../../slides/app/index.html")] {
            assert!(page.contains("html.sb-dark, html.sb-dark body { background: #0F1117;"), "dark loading screen");
            assert!(!page.contains(r#"<meta name="color-scheme" content="light">"#), "the browser may draw dark (Docs had light only)");
        }
    }

    /// The first frame in a dark start is already dark: the page colour follows `sync_dark`.
    #[test]
    fn a_dark_start_paints_a_dark_page() {
        let ctx = egui::Context::default();
        super::sync_dark(&ctx, true);
        assert_eq!(super::page(), super::rgb(super::ds::dark::PAGE));
        super::sync_dark(&ctx, false);
        assert_eq!(super::page(), super::PAGE);
    }
}
