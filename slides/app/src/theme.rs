//! Starbase Slides' colours, light and dark. The bars we draw (title row, menus, toolbar) use the
//! Starbase house colours (the same light colours as Starbase Docs and Sheets; a Google-style
//! dark set); DeckCraft draws the slide list, the canvas and its dialogs with its own light or
//! dark tokens, switched with its `view.dark` command so both halves always match.
//!
//! Web Slides takes its appearance from the browser preference in Starbase settings.
//! Native Slides uses the light appearance.

use deckcraft_ui_egui::SlideApp;
use egui::Color32;
use serde_json::json;
use starbase_design::current::slides as d;

/// A design-crate colour (`0xRRGGBB`) as an egui colour (all look values live in crates/design).
pub(crate) const fn rgb(hex: u32) -> Color32 {
    let [r, g, b] = starbase_design::parts(hex);
    Color32::from_rgb(r, g, b)
}

/// The appearance of the editor shell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Light,
    Dark,
}

impl Mode {
    pub fn parse(s: &str) -> Mode {
        match s {
            "dark" => Mode::Dark,
            _ => Mode::Light,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Light => "light",
            Mode::Dark => "dark",
        }
    }

    /// Whether this means dark (never the system's preference).
    pub fn is_dark(self) -> bool {
        self == Mode::Dark
    }
}

/// The colours of our bars.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// The title row and menu bar.
    pub head: Color32,
    /// The toolbar's rounded strip.
    pub toolbar: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    /// Icons.
    pub icon: Color32,
    pub divider: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    /// A toolbar button that is on (Bold in bold text).
    pub on: Color32,
    pub menu: Color32,
    pub menu_hover: Color32,
    pub menu_line: Color32,
    pub keys: Color32,
    /// The Slideshow button.
    pub present: Color32,
    pub present_text: Color32,
    pub error: Color32,
    pub notice: Color32,
    /// Links and the main button in a dialog (Connect), and the text on that button.
    pub link: Color32,
    pub on_link: Color32,
}

impl Palette {
    pub fn light() -> Self {
        Palette {
            dark: false,
            head: rgb(d::LIGHT.head),
            toolbar: rgb(d::LIGHT.toolbar),
            text: rgb(d::LIGHT.text),
            text_dim: rgb(d::LIGHT.text_dim),
            icon: rgb(d::LIGHT.icon),
            divider: rgb(d::LIGHT.divider),
            hover: rgb(d::LIGHT.hover),
            pressed: rgb(d::LIGHT.pressed),
            on: rgb(d::LIGHT.on),
            menu: rgb(d::LIGHT.menu),
            menu_hover: rgb(d::LIGHT.menu_hover),
            menu_line: rgb(d::LIGHT.menu_line),
            keys: rgb(d::LIGHT.keys),
            present: rgb(d::LIGHT.present),
            present_text: rgb(d::LIGHT.present_text),
            error: rgb(d::LIGHT.error),
            notice: rgb(d::LIGHT.notice),
            link: rgb(d::LIGHT.link),
            on_link: rgb(d::LIGHT.on_link),
        }
    }

    pub fn dark() -> Self {
        Palette {
            dark: true,
            head: rgb(d::DARK.head),
            toolbar: rgb(d::DARK.toolbar),
            text: rgb(d::DARK.text),
            text_dim: rgb(d::DARK.text_dim),
            icon: rgb(d::DARK.icon),
            divider: rgb(d::DARK.divider),
            hover: rgb(d::DARK.hover),
            pressed: rgb(d::DARK.pressed),
            on: rgb(d::DARK.on),
            menu: rgb(d::DARK.menu),
            menu_hover: rgb(d::DARK.menu_hover),
            menu_line: rgb(d::DARK.menu_line),
            keys: rgb(d::DARK.keys),
            present: rgb(d::DARK.present),
            present_text: rgb(d::DARK.present_text),
            error: rgb(d::DARK.error),
            notice: rgb(d::DARK.notice),
            link: rgb(d::DARK.link),
            on_link: rgb(d::DARK.on_link),
        }
    }

    pub fn of(dark: bool) -> Self {
        if dark { Self::dark() } else { Self::light() }
    }
}

/// Makes DeckCraft's own tokens match `dark` (its `view.dark` command restyles on the next frame).
/// Only runs the command when they differ, so it costs nothing on most frames.
pub fn sync(app: &mut SlideApp, dark: bool) {
    #[cfg(any(target_arch = "wasm32", test))]
    crate::dialog_kit::set_dark(dark);
    if app.ui.brightness != brightness(dark) {
        let _ = app.run("view.dark", json!({ "on": dark }));
    }
}

fn brightness(dark: bool) -> deckcraft_ui_egui::theme::Brightness {
    if dark { deckcraft_ui_egui::theme::Brightness::Dark } else { deckcraft_ui_egui::theme::Brightness::Light }
}

/// The theme as the test hook (browser only) reports it.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn state(app: &SlideApp, mode: Mode, ctx: &egui::Context) -> serde_json::Value {
    json!({
        "mode": mode.name(),
        "dark": mode.is_dark(),
        "deckcraftDark": app.ui.brightness == brightness(true),
        "eguiDark": ctx.global_style().visuals.dark_mode,
    })
}
