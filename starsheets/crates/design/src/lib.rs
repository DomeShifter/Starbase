//! The one source of every Starbase look value (design language, card #50).
//!
//! Colours are plain `0xRRGGBB` numbers (no egui here, so every app can use this crate whatever egui
//! build it links); each app turns them into its own colour type with a one-line `rgb()` helper.
//!
//! Two sets live here:
//! - [`current`]: the values the apps draw with today, moved here unchanged from each app's
//!   `theme.rs` / `house.rs`. Changing one of these changes what users see.
//! - [`deep_space`], [`grid`] and [`guide`]: the approved "Deep Space" design guide (2026-11-29):
//!   colours light and dark, alignment edges and icon boxes for Comfortable and Compact, and the
//!   guide's spacing, corner and text-size tables. Data only for now: no app reads them yet.

/// A colour as `0xRRGGBB`.
pub type Hex = u32;

/// A colour with transparency, not premultiplied: `[r, g, b, a]`.
pub type Rgba = [u8; 4];

/// The red, green and blue parts of a [`Hex`] colour.
pub const fn parts(hex: Hex) -> [u8; 3] {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8]
}

/// Today's look, as the apps draw it.
pub mod current {
    use super::{Hex, Rgba};

    /// The 4 px spacing scale (`house::XS` … `house::XL`).
    pub mod space {
        pub const XS: f32 = 4.0;
        pub const S: f32 = 8.0;
        pub const M: f32 = 12.0;
        pub const L: f32 = 16.0;
        pub const XL: f32 = 24.0;
    }

    /// Text sizes in points.
    pub mod text {
        pub const TITLE: f32 = 22.0;
        pub const LABEL: f32 = 14.0;
        pub const BODY: f32 = 14.0;
        pub const NOTE: f32 = 12.0;
        pub const CAPS: f32 = 11.0;
        /// The heading of an empty page ([`crate::ui::empty_page`]).
        pub const HEADING: f32 = 16.0;
        /// The Drive / Photos search box.
        pub const SEARCH: f32 = 16.0;
        /// The folder title in the Drive / Photos content card (card tree, mockup A).
        pub const FOLDER_TITLE: f32 = 20.0;
        /// The access chip and count line under the folder title (card tree, mockup A).
        pub const CHIP: f32 = 13.0;
        /// List column headings and the dim detail line in a list row (Drive "Shared" list).
        pub const LIST_META: f32 = 13.0;
        /// Info panel section headings (card-info option A).
        pub const INFO_HEAD: f32 = 16.0;
        /// The title of a side panel ("Info", card-info option A mockup).
        pub const PANEL_TITLE: f32 = 22.0;
    }

    /// Corner radii in pixels.
    pub mod radius {
        pub const PANEL: u8 = 8;
        pub const FIELD: u8 = 4;
        pub const BUTTON: u8 = 18;
    }

    /// Fixed heights and boxes in pixels.
    pub mod size {
        pub const BUTTON_HEIGHT: f32 = 36.0;
        pub const FIELD_HEIGHT: f32 = 36.0;
        pub const ROW_HEIGHT: f32 = 32.0;
        pub const SCROLL_ROOM: f32 = 14.0;
        pub const MENU_INSET: i8 = 16;
        pub const VIEW_BAR_HEIGHT: f32 = 56.0;
        pub const ICON: f32 = 24.0;
        /// The viewer bar's round buttons and pills (card-info round 3).
        pub const VIEW_BAR_BTN: f32 = 40.0;
        /// The gap between the viewer bar's buttons, and between a pill's icon and word.
        pub const VIEW_BAR_GAP: f32 = 8.0;
        /// The icon in front of an Info panel section heading.
        pub const INFO_HEAD_ICON: f32 = 18.0;
        /// The Info panel's label column.
        pub const INFO_LABEL_W: f32 = 88.0;
    }

    /// Sheets' chrome (the GridCraft tokens it overrides) and the Drive / Photos / Kanban shell.
    pub mod sheets {
        use super::{Hex, Rgba};
        pub const BLUE: Hex = 0x1A73E8;
        pub const PAGE: Hex = 0xF9FBFD;
        pub const TOOLBAR: Hex = 0xEDF2FA;
        pub const SHARE: Hex = 0xC2E7FF;
        pub const TEXT: Hex = 0x1F1F1F;
        pub const TEXT_DIM: Hex = 0x444746;
        pub const HOVER: Hex = 0xDDE3EA;
        pub const MENU_HOVER: Hex = 0xF1F3F4;
        pub const DIVIDER: Hex = 0xDADCE0;
        pub const PRESSED: Hex = 0xC9D3DF;
        pub const ON: Hex = 0xD3E3FD;
        pub const BOX: Hex = 0x747775;
        pub const ACTIVE_TAB: Hex = 0xE1E9F7;
        pub const RIBBON_BORDER: Hex = 0xE1E3E1;
        pub const ACCENT_DARK: Hex = 0x0B57D0;
        pub const ACCENT_SOFT: Hex = 0xD3E3FD;
        pub const GRIDLINE: Hex = 0xE2E3E3;
        pub const HEADER_BG: Hex = 0xF8F9FA;
        pub const HEADER_LINE: Hex = 0xC4C7C5;
        pub const HEADER_SEL_BG: Hex = 0xD3E3FD;
        pub const HEADER_SEL_TEXT: Hex = 0x0B57D0;
        pub const HEADER_ALL_BG: Hex = 0xD3E3FD;
        pub const SEL_FILL: Rgba = [0x1A, 0x73, 0xE8, 0x1A];
        pub const ACTIVE_ROW: Rgba = [0x1A, 0x73, 0xE8, 0x26];
        pub const ERROR_CHECK_GREEN: Hex = 0x188038;
        pub const ON_ACCENT: Hex = 0xFFFFFF;
        pub const CARD: Hex = 0xFFFFFF;

        /// Drive / Photos / Kanban in dark mode (the light side is the constant above).
        pub mod dark {
            use crate::Hex;
            pub const TEXT: Hex = 0xE8EAED;
            pub const TEXT_DIM: Hex = 0xA6ABB1;
            pub const SHARE: Hex = 0x2B4465;
            pub const EDGE: Hex = 0x5F6368;
            pub const DIVIDER: Hex = 0x3C4043;
            pub const PAGE: Hex = 0x101114;
            pub const MENU_HOVER: Hex = 0x2A2D32;
            pub const HOVER: Hex = 0x33363B;
            pub const CARD: Hex = 0x1B1D21;
            pub const DRIVE_SURFACE: Hex = 0x2B3038;
            pub const DRIVE_SELECTION: Hex = 0x34516D;
        }
    }

    /// The shared house style of Sheets, Drive, Photos and Kanban (`house.rs`).
    pub mod house {
        use super::Hex;
        pub const GREEN: Hex = 0x146C2E;
        /// [`GREEN`] as text or a line on the dark look (the dark green is 2.6:1 on the dark card).
        pub const GREEN_ON_DARK: Hex = 0x6DD58C;
        pub const BLUE: Hex = 0x0B57D0;
        pub const SELECTED: Hex = 0xE8F0FE;
        pub const SCROLL_HANDLE: Hex = 0xDADCE0;
        /// The same handle (and resting widget fill) in the dark look: a light grey there hid the
        /// light tick of a ticked box (Photos > Duplicates, 2026-12-03).
        pub const SCROLL_HANDLE_DARK: Hex = 0x4A4E54;
        /// A dialog's scroll handle (`ui::dialog_scroll`): at least 3:1 against the dialog card, so a
        /// long Settings tab plainly scrolls (card 205; DADCE0 on white was 1.4:1).
        pub const DIALOG_SCROLL_HANDLE: Hex = 0x80868B;
        /// The same in the dark look (card 205: the handle was near-invisible on the 1B1D21 card).
        pub const DIALOG_SCROLL_HANDLE_DARK: Hex = 0x6B7079;
        pub const ERROR: Hex = 0xB3261E;
        /// Drive's "Delete forever" red.
        pub const DELETE: Hex = 0xC53929;
        pub const TIP_BG: Hex = 0x3C4043;
        pub const TIP_PICKED: Hex = 0x0B57D0;
        pub const TIP_HOVER: Hex = 0x5F6368;
        /// Premultiplied, as egui stores it.
        pub const TIP_EDGE_PREMULTIPLIED: [u8; 4] = [70, 70, 70, 70];
        pub const VIEW_BAR: Hex = 0x202124;
        pub const VIEW_BAR_TEXT: Hex = 0xFFFFFF;
        /// Premultiplied, as egui stores it.
        pub const VIEW_BAR_HOVER_PREMULTIPLIED: [u8; 4] = [31, 31, 31, 31];
        pub const VIEW_BAR_DIM: Hex = 0xBDC1C6;
        pub const VIEW_BAR_LINK: Hex = 0x8AB4F8;
        /// A viewer bar button under the pointer (card-info round 3).
        pub const VIEW_BAR_BTN_HOVER: Hex = 0x3C4043;
        /// A viewer bar toggle that is on (Info open): navy.
        pub const VIEW_BAR_ON: Hex = 0x394457;
        /// The 1 px outline of an outlined viewer bar pill (Edit).
        pub const VIEW_BAR_OUTLINE: Hex = 0x80868B;
        /// Info panel section headings on the dark viewer.
        pub const VIEW_BAR_HEAD: Hex = 0xE8EAED;
        /// Folder colours a user can pick, in menu order.
        pub const FOLDER_COLOURS: [(&str, Hex); 14] = [
            ("Slate", 0x5B6B7F),
            ("Ink", 0x34495E),
            ("Ocean", 0x2E7DA3),
            ("Periwinkle", 0x6C7FD1),
            ("Lavender", 0x8E7CC3),
            ("Plum", 0x8E4A87),
            ("Rose", 0xC2577A),
            ("Coral", 0xE07A5F),
            ("Terracotta", 0xB5523B),
            ("Sand", 0xB08D57),
            ("Mustard", 0xC9A227),
            ("Olive", 0x8A9A3B),
            ("Sage", 0x6E9E75),
            ("Teal", 0x2A9D8F),
        ];
    }

    /// Notes: the soft tints a note card can have. A note stores the name; the light and the dark
    /// look each draw their own shade: `(name, light, dark)`.
    pub mod notes {
        use super::Hex;
        pub const COLOURS: [(&str, Hex, Hex); 8] = [
            ("blue", 0xD9E6FA, 0x1F3556),
            ("teal", 0xD3EEEA, 0x12403C),
            ("sage", 0xDBEFD9, 0x21452A),
            ("amber", 0xFBEBCB, 0x4F3A12),
            ("red", 0xF8DAD9, 0x552326),
            ("pink", 0xF8DAE8, 0x51233A),
            ("purple", 0xE4DCF5, 0x35295A),
            ("grey", 0xE9EBEE, 0x3A3D42),
        ];
    }

    /// Photos: the map view, the grey box drawn while a picture loads and the dark box behind a video.
    pub mod photos {
        use super::{Hex, Rgba};
        pub const MAP_SEA: Hex = 0x171A1F;
        pub const MAP_LAND: Hex = 0x2B3037;
        pub const MAP_COAST: Hex = 0x5F6670;
        pub const MAP_BORDER: Hex = 0x4A5058;
        pub const MAP_LABEL: Hex = 0x9AA0A6;
        /// The detailed map (card 45): parks and reserves, glaciers, the two kinds of border, the three
        /// kinds of road, and the names of towns.
        pub const MAP_GREEN: Hex = 0x2E3B38;
        pub const MAP_ICE: Hex = 0x3B434C;
        pub const MAP_COUNTRY_LINE: Hex = 0x8A8098;
        pub const MAP_REGION_LINE: Hex = 0x505468;
        pub const MAP_ROAD_SMALL: Hex = 0x444A54;
        pub const MAP_ROAD: Hex = 0x5C636E;
        pub const MAP_HIGHWAY: Hex = 0xB8925A;
        pub const MAP_TOWN: Hex = 0xDCE0E6;
        /// The grey square that stands for a picture still loading on the map.
        pub const MAP_MARKER: Hex = 0x5F6368;
        /// The red pin of a single place.
        pub const MAP_PIN: Hex = 0xEA4335;
        /// The dark, slightly see-through disc behind the round map buttons and the top strip.
        pub const MAP_SCRIM: Rgba = [0x10, 0x11, 0x14, 235];
        /// A faint dark wash over a picture on the map list tile.
        pub const MAP_TILE_SHADE: Rgba = [0, 0, 0, 40];
        pub const LOADING: Hex = 0xE8EAED;
        pub const VIDEO_BOX: Hex = 0x3C4043;
        /// The photo editor (card #95, mockup card95-main.svg): the stage behind the picture, a step
        /// darker than the dark page, and the accent with the text that sits on it.
        pub const EDIT_STAGE: Hex = 0x0A0B0D;
        pub const EDIT_ACCENT: Hex = 0x8AB4F8;
        pub const EDIT_ON_ACCENT: Hex = 0x062E6F;
    }

    /// Docs' interface palette, light and dark.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct DocsPalette {
        pub page: Hex,
        pub toolbar: Hex,
        pub card: Hex,
        pub text: Hex,
        pub text_dim: Hex,
        pub meta: Hex,
        pub divider: Hex,
        pub menu_line: Hex,
        pub hover: Hex,
        pub pressed: Hex,
        pub menu_hover: Hex,
        pub active: Hex,
        pub share: Hex,
        pub accent: Hex,
        pub notice: Hex,
        pub error: Hex,
    }

    pub mod docs {
        use super::{DocsPalette, Hex};
        /// The page surround (and the strip behind the rulers).
        pub const SURROUND: Hex = 0xF9FBFD;
        /// Behind commented text where the usual yellows can't be told from the page (card 638).
        pub const COMMENT_ORANGE: Hex = 0xF09300;
        pub const COMMENT_BROWN: Hex = 0xC05A00;
        pub const TIP_BG: Hex = 0x3C4043;
        pub const TIP_PICKED: Hex = 0x0B57D0;
        pub const TIP_HOVER: Hex = 0x5F6368;
        pub const LIGHT: DocsPalette = DocsPalette {
            page: SURROUND,
            toolbar: 0xEDF2FA,
            card: 0xFFFFFF,
            text: 0x1F1F1F,
            text_dim: 0x444746,
            meta: 0x5F6368,
            divider: 0xC7C7C7,
            menu_line: 0xDADCE0,
            hover: 0xDDE3EA,
            pressed: 0xC9D3DF,
            menu_hover: 0xF1F3F4,
            active: 0xD3E3FD,
            share: 0xC2E7FF,
            accent: 0x0B57D0,
            notice: 0x8A5A00,
            error: 0xB3261E,
        };
        pub const DARK: DocsPalette = DocsPalette {
            page: 0x1B1B1B,
            toolbar: 0x2D2F31,
            card: 0x2D2F31,
            text: 0xE3E3E3,
            text_dim: 0xC4C7C5,
            meta: 0x9AA0A6,
            divider: 0x5F6368,
            menu_line: 0x44474A,
            hover: 0x3C4043,
            pressed: 0x4A4E51,
            menu_hover: 0x3C4043,
            active: 0x004A77,
            share: 0x2B4465,
            accent: 0xA8C7FA,
            notice: 0xF6C35B,
            error: 0xF2B8B5,
        };
    }

    /// Slides' interface palette, light and dark.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct SlidesPalette {
        pub head: Hex,
        pub toolbar: Hex,
        pub text: Hex,
        pub text_dim: Hex,
        pub icon: Hex,
        pub divider: Hex,
        pub hover: Hex,
        pub pressed: Hex,
        pub on: Hex,
        pub menu: Hex,
        pub menu_hover: Hex,
        pub menu_line: Hex,
        pub keys: Hex,
        pub present: Hex,
        pub present_text: Hex,
        pub error: Hex,
        pub notice: Hex,
        pub link: Hex,
        pub on_link: Hex,
    }

    pub mod slides {
        use super::SlidesPalette;
        pub const LIGHT: SlidesPalette = SlidesPalette {
            head: 0xF9FBFD,
            toolbar: 0xEDF2FA,
            text: 0x1F1F1F,
            text_dim: 0x444746,
            icon: 0x444746,
            divider: 0xC7C7C7,
            hover: 0xDDE3EA,
            pressed: 0xC9D3DF,
            on: 0xD3E3FD,
            menu: 0xFFFFFF,
            menu_hover: 0xF1F3F4,
            menu_line: 0xDADCE0,
            keys: 0x5F6368,
            present: 0xFEEFC3,
            present_text: 0x1F1F1F,
            error: 0xB3261E,
            notice: 0x8A5A00,
            link: 0x0B57D0,
            on_link: 0xFFFFFF,
        };
        pub const DARK: SlidesPalette = SlidesPalette {
            head: 0x1B1B1B,
            toolbar: 0x2D2F31,
            text: 0xE3E3E3,
            text_dim: 0xC4C7C5,
            icon: 0xC4C7C5,
            divider: 0x5F6368,
            hover: 0x3C4043,
            pressed: 0x4A4E51,
            on: 0x004A77,
            menu: 0x2D2F31,
            menu_hover: 0x3C4043,
            menu_line: 0x44474A,
            keys: 0x9AA0A6,
            present: 0x5C4500,
            present_text: 0xFEEFC3,
            error: 0xF2B8B5,
            notice: 0xF6C35B,
            link: 0xA8C7FA,
            on_link: 0x062E6F,
        };
    }
}

/// The approved Deep Space colours (design guide, tokens.json "A-deep-space"), extended by the house
/// style (starsheets/docs/house-style.md, card 139 step 1). The house buttons use them; the rest of
/// the apps move over app by app (#55). Contrast ratios are checked in `tests.rs`.
pub mod deep_space {
    use super::Hex;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Palette {
        pub accent: Hex,
        pub fill: Hex,
        pub on: Hex,
        pub hover: Hex,
        pub pressed: Hex,
        pub sel: Hex,
        pub sel_text: Hex,
        pub focus: Hex,
        pub bg: Hex,
        pub chrome: Hex,
        pub pill: Hex,
        pub line: Hex,
        pub text: Hex,
        pub muted: Hex,
        /// Edges of text boxes, drop-downs, outlined buttons, chips (3:1 on `bg`).
        pub outline: Hex,
        /// Error text and outlines, the danger button's fill, dot badges.
        pub error: Hex,
        /// Text on a danger (`error`) button.
        pub on_error: Hex,
        /// "Valid" ticks and done states: text and icons only, never a button.
        pub success: Hex,
        /// Warning icons and lines.
        pub warning: Hex,
        /// Snackbar background (the inverse of the page), its text and its action (Undo).
        pub toast_bg: Hex,
        pub toast_text: Hex,
        pub toast_action: Hex,
        /// Tooltip background (white text), the same in both modes.
        pub tip_bg: Hex,
        /// Black behind a dialog, alpha 0–255.
        pub scrim_alpha: u8,
        /// Shadow alpha in percent of the light one (dark shows shadows less, so they are stronger there).
        pub shadow_percent: u8,
    }

    pub const LIGHT: Palette = Palette {
        accent: 0x25338F,
        fill: 0x25338F,
        on: 0xFFFFFF,
        hover: 0x1E2A78,
        pressed: 0x18215F,
        sel: 0xE4E7F8,
        sel_text: 0x1A2470,
        focus: 0x4F5FD6,
        bg: 0xFFFFFF,
        chrome: 0xF4F5FA,
        pill: 0xE9EBF5,
        line: 0xDADDEA,
        text: 0x161A2E,
        muted: 0x5A6078,
        outline: 0x767B93,
        error: 0xB3261E,
        on_error: 0xFFFFFF,
        success: 0x1E6B3A,
        warning: 0x8A5300,
        toast_bg: 0x2E3350,
        toast_text: 0xFFFFFF,
        toast_action: 0xC3CBFF,
        tip_bg: 0x3C4043,
        scrim_alpha: 82,
        shadow_percent: 100,
    };

    pub const DARK: Palette = Palette {
        accent: 0xAEB8FF,
        fill: 0xAEB8FF,
        on: 0x101A4A,
        hover: 0xC3CBFF,
        pressed: 0x97A2F0,
        sel: 0x26305F,
        sel_text: 0xD7DCFF,
        focus: 0xC3CBFF,
        bg: 0x0E1226,
        chrome: 0x151A33,
        pill: 0x1F2543,
        line: 0x2C3254,
        text: 0xE8EAF6,
        muted: 0xA0A6C2,
        outline: 0x7A80A6,
        error: 0xF2B8B5,
        on_error: 0x601410,
        success: 0x8FD5A4,
        warning: 0xF5C26B,
        toast_bg: 0xE8EAF6,
        toast_text: 0x161A2E,
        toast_action: 0x25338F,
        tip_bg: 0x3C4043,
        scrim_alpha: 128,
        shadow_percent: 150,
    };

    /// The light or dark palette.
    pub const fn palette(dark: bool) -> Palette {
        if dark { DARK } else { LIGHT }
    }

    /// Background of a raised panel (dialogs, the app switcher panel): white, navy in dark. One token, so a
    /// panel never takes the host app's own window colour (Docs and Slides had grey, the rest navy).
    pub const fn dialog_bg(dark: bool) -> Hex {
        if dark { 0x1A1F3A } else { 0xFFFFFF }
    }

    /// Disabled content is `text` at this many percent, a disabled container at `DISABLED_FILL`.
    pub const DISABLED_TEXT: u8 = 38;
    pub const DISABLED_FILL: u8 = 12;
    /// State layers: the content colour at this many percent over the resting fill.
    pub const STATE_HOVER: u8 = 8;
    pub const STATE_PRESSED: u8 = 12;
    pub const STATE_DRAGGED: u8 = 16;

    /// A drop shadow: offset down, blur and black alpha (0–255) in the light look; dark multiplies
    /// the alpha by `Palette::shadow_percent` %.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Shadow {
        pub y: i8,
        pub blur: u8,
        pub alpha: u8,
    }

    pub mod shadow {
        use super::Shadow;
        /// Elevation 1: menus, cards, snackbars, the drag card.
        pub const MENU: Shadow = Shadow { y: 2, blur: 6, alpha: 38 };
        /// Elevation 2: dialogs.
        pub const DIALOG: Shadow = Shadow { y: 8, blur: 24, alpha: 51 };
    }

    /// How long things move, in milliseconds. With "reduce motion" all are 0.
    pub mod motion {
        /// Hover and pressed fades; things leaving.
        pub const FAST: u32 = 100;
        /// Menus, tooltips, snackbars coming in (fade + 4 px slide).
        pub const NORMAL: u32 = 150;
        /// Side panels, dialogs.
        pub const SLOW: u32 = 200;
        /// Before a spinner may show.
        pub const SPINNER_DELAY: u32 = 300;
        /// Snackbar on screen: plain / with an action (Undo).
        pub const SNACKBAR: u32 = 4000;
        pub const SNACKBAR_ACTION: u32 = 8000;
    }
}

/// Alignment edges and icon boxes for a 1280 px window (design guide, grid.json). Not used yet (#55).
pub mod grid {
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Grid {
        /// E1: outer left edge (logo, + New, side-menu rows, editor toolbar).
        pub gutter: f32,
        /// E1i: inner left edge (the first icon inside anything on E1).
        pub inner: f32,
        /// Side-menu text edge.
        pub text: f32,
        /// E2: content edge (search box, page title, first card).
        pub col: f32,
        /// Card column width.
        pub col_w: f32,
        /// Gap between card columns.
        pub col_gap: f32,
        /// E3: right edge for a 1280 px window (W minus the gutter).
        pub right: f32,
        /// Title edge (app or file name next to the logo).
        pub top: f32,
        /// Centre line of the top row.
        pub cy: f32,
        /// Square box of every icon button.
        pub icon_box: f32,
        /// Icon size inside that box.
        pub icon: f32,
        /// Gap between neighbouring buttons.
        pub gap: f32,
        pub logo: f32,
        /// Editor toolbar row height.
        pub toolbar_row: f32,
        pub pill: f32,
        pub formula: f32,
        /// Right-hand side panel width.
        pub panel: f32,
        /// + New button height.
        pub new_h: f32,
        /// Side-menu row height.
        pub nav_row: f32,
    }

    pub const COMFORTABLE: Grid = Grid {
        gutter: 16.0,
        inner: 24.0,
        text: 52.0,
        col: 256.0,
        col_w: 240.0,
        col_gap: 16.0,
        right: 1264.0,
        top: 64.0,
        cy: 32.0,
        icon_box: 32.0,
        icon: 20.0,
        gap: 8.0,
        logo: 36.0,
        toolbar_row: 52.0,
        pill: 40.0,
        formula: 32.0,
        panel: 340.0,
        new_h: 40.0,
        nav_row: 40.0,
    };

    pub const COMPACT: Grid = Grid {
        gutter: 12.0,
        inner: 16.0,
        text: 40.0,
        col: 232.0,
        col_w: 246.0,
        col_gap: 12.0,
        right: 1268.0,
        top: 52.0,
        cy: 26.0,
        icon_box: 28.0,
        icon: 16.0,
        gap: 4.0,
        logo: 28.0,
        toolbar_row: 44.0,
        pill: 32.0,
        formula: 28.0,
        panel: 300.0,
        new_h: 32.0,
        nav_row: 32.0,
    };
}

/// The guide's spacing, corner and text-size tables. Not used yet (#55).
pub mod guide {
    /// All spacing is a multiple of 4 px.
    pub mod space {
        pub const XS: f32 = 4.0;
        pub const S: f32 = 8.0;
        pub const M: f32 = 12.0;
        pub const L: f32 = 16.0;
        pub const XL: f32 = 24.0;
        pub const XXL: f32 = 32.0;
    }

    pub mod radius {
        pub const NONE: u8 = 0;
        pub const SMALL: u8 = 4;
        pub const MEDIUM: u8 = 8;
        pub const LARGE: u8 = 12;
        /// Fully round (egui clamps a radius to half the shape's height).
        pub const PILL: u8 = 255;
    }

    pub mod text {
        pub const PAGE_TITLE: f32 = 22.0;
        pub const FILE_NAME: f32 = 18.0;
        /// Bold.
        pub const SECTION_TITLE: f32 = 16.0;
        pub const BODY: f32 = 14.0;
        pub const SMALL: f32 = 12.0;
        pub const TINY: f32 = 11.0;
    }
}

/// Version history panel tints (card 151, contrast in the design notes: all pairs >= 4.5:1).
pub mod history {
    use super::Hex;

    /// One theme's version history tints.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Tints {
        /// The picked row.
        pub selected: Hex,
        /// The error box.
        pub warn: Hex,
        /// The "Read only" strip over an older version.
        pub read_only: Hex,
        /// A changed cell, paragraph or slide.
        pub changed: Hex,
        /// The "Restored … Undo" message: background, text and the Undo word.
        pub toast: Hex,
        pub toast_text: Hex,
        pub toast_accent: Hex,
    }

    pub const LIGHT: Tints = Tints {
        selected: 0xE3E6FA,
        warn: 0xFCEEEE,
        read_only: 0xEEF0FB,
        changed: 0xFFF0B3,
        toast: 0x303134,
        toast_text: 0xE8EAED,
        toast_accent: 0xAEB8FF,
    };

    pub const DARK: Tints = Tints {
        selected: 0x2B3566,
        warn: 0x3A2A20,
        read_only: 0x26283A,
        changed: 0x4A3F12,
        toast: 0xE8EAED,
        toast_text: 0x1F1F1F,
        toast_accent: 0x25338F,
    };
}

pub mod days;
#[cfg(test)]
mod days_year_tests;
pub mod group;
pub mod people;
pub mod photo_search;

#[cfg(test)]
mod tests;

#[cfg(feature = "egui")]
pub mod about;
#[cfg(feature = "egui")]
pub mod account;
#[cfg(feature = "egui")]
pub mod avatar_pic;
pub mod fonts;
pub use fonts::DEFAULT_FONT;
#[cfg(feature = "egui")]
pub mod browser_print;
/// Card 495: where a comment goes in changed text.
pub mod comment_place;
#[cfg(test)]
mod comment_place_tests;
/// Card 113: who may do what with comments; no egui, so the server can use it too.
pub mod comment_rule;
#[cfg(test)]
mod comment_rule_tests;
#[cfg(feature = "egui")]
pub mod copy_out;
#[cfg(all(test, feature = "egui"))]
mod copy_out_tests;
#[cfg(feature = "egui")]
pub mod half_written;
#[cfg(all(test, feature = "egui"))]
mod half_written_tests;
#[cfg(feature = "egui")]
pub mod header;
pub mod headerfit;
/// Who else has the open file open, in Docs and Slides (card 661).
#[cfg(feature = "history-client")]
pub mod here_line;
#[cfg(all(test, feature = "history-client"))]
mod here_line_tests;
/// What a typed address becomes (Docs' Link window, links in notes), pure.
pub mod link_address;
/// Card 319 v3 S5b: what arrives on each kept copy (rule 8 target order), pure.
pub mod lookalike_arrive;
/// Card 368 S3b-A2: the three lead decisions of 17 Dec on the giver rule, table tests.
#[cfg(test)]
mod lookalike_arrive_a2_tests;
/// Card 368 S3b: the giver rule's table tests (`lookalike_arrive::arriving_all`).
#[cfg(test)]
mod lookalike_arrive_all_tests;
/// Card 368 S12-B: every version's kept copy gets the group's earliest date taken.
#[cfg(test)]
mod lookalike_arrive_s12_tests;
/// Card 368 S11: the shared `blocked` / `lost_for_ticks` rule (page and Keep), table tests.
#[cfg(test)]
mod lookalike_lost_ticks_tests;
/// Card 319: may Keep bin a Look-alikes copy; the server's Keep check and the app's tick box.
pub mod lookalike_rule;
/// Card 319 v3: Look-alikes versions (stars around each best copy), pure.
pub mod lookalike_versions;
#[cfg(feature = "egui")]
pub mod menus;
#[cfg(feature = "note")]
pub mod note;
#[cfg(feature = "settings")]
pub mod note_copy;
pub mod note_ids;
/// Card 458: which open document is the file's, and the ways in for another one.
pub mod own_doc;
#[cfg(all(feature = "egui", feature = "note"))]
pub mod rich_note;
/// No egui in its rules: the server uses them too (card 159); the egui note is gated inside.
pub mod share_rule;
#[cfg(all(feature = "egui", not(target_arch = "wasm32")))]
pub mod shot;
#[cfg(all(test, feature = "egui"))]
mod sign_out_unsent_tests;
/// The details bar at the bottom of a document app (card #238).
#[cfg(feature = "egui")]
pub mod status_bar;
/// Taken dates and places as the detail rules read them (earlier, same moment, how exact).
pub mod taken;
/// Card 679: Move to bin from inside an open file: ask, save what was typed, then the bin.
#[cfg(feature = "egui")]
pub mod to_bin;
#[cfg(feature = "egui")]
pub mod toolbar;
#[cfg(feature = "egui")]
pub mod topbar;
/// "Is the person typing?": every app asks it before Escape closes anything (card 167).
#[cfg(feature = "egui")]
pub mod typing;
#[cfg(feature = "egui")]
pub mod ui;
pub mod vscroll;

#[cfg(test)]
mod blocks_check;

/// Adding pictures to an album: how many one holds, and why some stay out; no egui.
pub mod album_adding;
pub mod browser;
/// Card 349: the browser helpers around one open file, for Docs and Slides.
#[cfg(feature = "history-client")]
pub mod browser_file;
#[cfg(all(test, feature = "history-client"))]
mod browser_file_tests;
pub mod browser_keys;
/// What is corrected while typing (card 627); no egui.
#[cfg(feature = "settings")]
pub mod corrections;
/// Card 403: the message and Reload button a crashed page shows; plain page elements, no egui.
pub mod crash;
#[cfg(test)]
mod crash_tests;
pub mod drive;
#[cfg(any(feature = "settings", feature = "history-client"))]
pub mod drive_reason;
/// The colour of Docs' pages in dark mode (card 638); no egui.
#[cfg(feature = "settings")]
pub mod page_dark;
/// Card 424: every request says whose page it comes from; no egui.
pub mod page_person;
/// "2-4, 7" in a print screen (card 648); no egui.
pub mod page_range;
/// Letter or A4 where nobody has chosen (card 648); no egui.
#[cfg(feature = "settings")]
pub mod paper_region;
/// Card 355 S3c: the public-link viewer's header (View only badge or Download).
#[cfg(feature = "egui")]
pub mod public_bar;
/// Card 355 S3c: the public-link viewer's reply parsing and state machine (no egui; needs serde_json).
#[cfg(feature = "egui")]
pub mod public_view;
/// One save loop, its words and the unsent-changes store (card 174 step 2a); no egui.
pub mod reconnect;
/// Card 303: when an open Docs or Slides file asks for its role again; no egui.
pub mod role_watch;
pub mod save;
/// Card 349: one open file's saves in the browser, for Docs and Slides; no egui.
pub mod save_queue;
#[cfg(test)]
mod save_queue_tests;
/// Card 349: what Docs and Slides decide around a save, written once; no egui.
pub mod save_rules;
#[cfg(test)]
mod save_rules_tests;
pub mod save_sure;
/// Card 640: what every app says beside a file's name about saving; no egui.
pub mod saved;
pub mod scheme;
/// Settings that follow your account (card 142): the fixed list, limits and merge; no egui.
#[cfg(feature = "settings")]
pub mod settings;
/// The one-time question on a computer whose own choices differ from the account's (card 142 slice 4).
#[cfg(feature = "settings")]
pub mod settings_ask;
/// Card 397: the shared Settings window's catalogue (every section and setting, as data) and its
/// shared open-window state; no I/O.
pub mod settings_catalogue;
/// The browser's copy of those settings, kept in step with the account (card 142 slice 2).
#[cfg(feature = "settings")]
pub mod settings_sync;
/// Drive's view choices (list/grid, sort, columns, cards, tree) follow the account (card 142 slice 5).
#[cfg(feature = "settings")]
pub mod settings_view;
pub mod thumb;
/// Centimetres or inches (card 627); no egui.
#[cfg(feature = "settings")]
pub mod units;
/// Card 546: what a page keeps in the browser while the server can't be reached; no egui.
pub mod unsent;
/// Which rows of a long list or grid are on screen (card 191).
pub mod virt;

/// WCAG contrast ratio of two palette colours (1.0 ..= 21.0); text needs at least 4.5.
pub fn contrast(a: Hex, b: Hex) -> f32 {
    let lum = |h| {
        let ch = parts(h).map(|v| {
            let x = f32::from(v) / 255.0;
            if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * ch[0] + 0.7152 * ch[1] + 0.0722 * ch[2]
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
pub mod role;
pub use role::Role;
