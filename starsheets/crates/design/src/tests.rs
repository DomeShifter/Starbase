//! Every value in the Current set equals the constant it replaced (card #50: no visible change).
//! The right-hand numbers are copied from the apps' theme.rs / house.rs as they were before the move.

use crate::current::{docs, house, photos, sheets, slides};

#[test]
fn sheets_colours_match_old_theme() {
    let table: &[(&str, u32, u32)] = &[
        ("BLUE", sheets::BLUE, 0x1A73E8),
        ("PAGE", sheets::PAGE, 0xF9FBFD),
        ("TOOLBAR", sheets::TOOLBAR, 0xEDF2FA),
        ("SHARE", sheets::SHARE, 0xC2E7FF),
        ("TEXT", sheets::TEXT, 0x1F1F1F),
        ("TEXT_DIM", sheets::TEXT_DIM, 0x444746),
        ("HOVER", sheets::HOVER, 0xDDE3EA),
        ("MENU_HOVER", sheets::MENU_HOVER, 0xF1F3F4),
        ("DIVIDER", sheets::DIVIDER, 0xDADCE0),
        ("PRESSED", sheets::PRESSED, 0xC9D3DF),
        ("ON", sheets::ON, 0xD3E3FD),
        ("BOX", sheets::BOX, 0x747775),
        ("ACTIVE_TAB", sheets::ACTIVE_TAB, 0xE1E9F7),
        ("ribbon_border", sheets::RIBBON_BORDER, 0xE1E3E1),
        ("accent_dark", sheets::ACCENT_DARK, 0x0B57D0),
        ("accent_soft", sheets::ACCENT_SOFT, 0xD3E3FD),
        ("gridline", sheets::GRIDLINE, 0xE2E3E3),
        ("header_bg", sheets::HEADER_BG, 0xF8F9FA),
        ("header_line", sheets::HEADER_LINE, 0xC4C7C5),
        ("header_sel_bg", sheets::HEADER_SEL_BG, 0xD3E3FD),
        ("header_sel_text", sheets::HEADER_SEL_TEXT, 0x0B57D0),
        ("header_all_bg", sheets::HEADER_ALL_BG, 0xD3E3FD),
        ("error_check_green", sheets::ERROR_CHECK_GREEN, 0x188038),
        ("on_accent", sheets::ON_ACCENT, 0xFFFFFF),
        ("card", sheets::CARD, 0xFFFFFF),
        ("dark text", sheets::dark::TEXT, 0xE8EAED),
        ("dark text_dim", sheets::dark::TEXT_DIM, 0xA6ABB1),
        ("dark share", sheets::dark::SHARE, 0x2B4465),
        ("dark edge", sheets::dark::EDGE, 0x5F6368),
        ("dark divider", sheets::dark::DIVIDER, 0x3C4043),
        ("dark page", sheets::dark::PAGE, 0x101114),
        ("dark menu_hover", sheets::dark::MENU_HOVER, 0x2A2D32),
        ("dark hover", sheets::dark::HOVER, 0x33363B),
        ("dark card", sheets::dark::CARD, 0x1B1D21),
        ("dark drive_surface", sheets::dark::DRIVE_SURFACE, 0x2B3038),
        ("dark drive_selection", sheets::dark::DRIVE_SELECTION, 0x34516D),
        ("house GREEN", house::GREEN, 0x146C2E),
        ("house BLUE", house::BLUE, 0x0B57D0),
        ("house SELECTED", house::SELECTED, 0xE8F0FE),
        ("house SCROLL_HANDLE", house::SCROLL_HANDLE, 0xDADCE0),
        ("house SCROLL_HANDLE_DARK", house::SCROLL_HANDLE_DARK, 0x4A4E54),
        ("house DIALOG_SCROLL_HANDLE", house::DIALOG_SCROLL_HANDLE, 0x80868B),
        ("house DIALOG_SCROLL_HANDLE_DARK", house::DIALOG_SCROLL_HANDLE_DARK, 0x6B7079),
        ("house ERROR", house::ERROR, 0xB3261E),
        ("drive DELETE", house::DELETE, 0xC53929),
        ("house TIP_BG", house::TIP_BG, 0x3C4043),
        ("house TIP_PICKED", house::TIP_PICKED, 0x0B57D0),
        ("house TIP_HOVER", house::TIP_HOVER, 0x5F6368),
        ("house VIEW_BAR", house::VIEW_BAR, 0x202124),
        ("house VIEW_BAR_TEXT", house::VIEW_BAR_TEXT, 0xFFFFFF),
        ("house VIEW_BAR_DIM", house::VIEW_BAR_DIM, 0xBDC1C6),
        ("house VIEW_BAR_LINK", house::VIEW_BAR_LINK, 0x8AB4F8),
        ("map SEA", photos::MAP_SEA, 0x171A1F),
        ("map LAND", photos::MAP_LAND, 0x2B3037),
        ("map COAST", photos::MAP_COAST, 0x5F6670),
        ("map BORDER", photos::MAP_BORDER, 0x4A5058),
        ("map LABEL", photos::MAP_LABEL, 0x9AA0A6),
        ("map GREEN", photos::MAP_GREEN, 0x2E3B38),
        ("map ICE", photos::MAP_ICE, 0x3B434C),
        ("map COUNTRY_LINE", photos::MAP_COUNTRY_LINE, 0x8A8098),
        ("map REGION_LINE", photos::MAP_REGION_LINE, 0x505468),
        ("map ROAD_SMALL", photos::MAP_ROAD_SMALL, 0x444A54),
        ("map ROAD", photos::MAP_ROAD, 0x5C636E),
        ("map HIGHWAY", photos::MAP_HIGHWAY, 0xB8925A),
        ("map TOWN", photos::MAP_TOWN, 0xDCE0E6),
        ("photo loading", photos::LOADING, 0xE8EAED),
        ("photo video box", photos::VIDEO_BOX, 0x3C4043),
    ];
    for (name, now, old) in table {
        assert_eq!(now, old, "{name}");
    }
    assert_eq!(sheets::SEL_FILL, [0x1A, 0x73, 0xE8, 0x1A]);
    assert_eq!(sheets::ACTIVE_ROW, [0x1A, 0x73, 0xE8, 0x26]);
    assert_eq!(house::TIP_EDGE_PREMULTIPLIED, [70, 70, 70, 70]);
    assert_eq!(house::VIEW_BAR_HOVER_PREMULTIPLIED, [31, 31, 31, 31]);
    let folders: [u32; 14] =
        [0x5B6B7F, 0x34495E, 0x2E7DA3, 0x6C7FD1, 0x8E7CC3, 0x8E4A87, 0xC2577A, 0xE07A5F, 0xB5523B, 0xB08D57, 0xC9A227, 0x8A9A3B, 0x6E9E75, 0x2A9D8F];
    for ((name, now), old) in house::FOLDER_COLOURS.iter().zip(folders) {
        assert_eq!(*now, old, "folder {name}");
    }
}

#[test]
fn docs_and_slides_palettes_match_old_theme() {
    let d = |p: &crate::current::DocsPalette| {
        [
            p.page,
            p.toolbar,
            p.card,
            p.text,
            p.text_dim,
            p.meta,
            p.divider,
            p.menu_line,
            p.hover,
            p.pressed,
            p.menu_hover,
            p.active,
            p.share,
            p.accent,
            p.notice,
            p.error,
        ]
    };
    assert_eq!(
        d(&docs::LIGHT),
        [
            0xF9FBFD, 0xEDF2FA, 0xFFFFFF, 0x1F1F1F, 0x444746, 0x5F6368, 0xC7C7C7, 0xDADCE0, 0xDDE3EA, 0xC9D3DF, 0xF1F3F4, 0xD3E3FD, 0xC2E7FF,
            0x0B57D0, 0x8A5A00, 0xB3261E
        ]
    );
    assert_eq!(
        d(&docs::DARK),
        [
            0x1B1B1B, 0x2D2F31, 0x2D2F31, 0xE3E3E3, 0xC4C7C5, 0x9AA0A6, 0x5F6368, 0x44474A, 0x3C4043, 0x4A4E51, 0x3C4043, 0x004A77, 0x2B4465,
            0xA8C7FA, 0xF6C35B, 0xF2B8B5
        ]
    );
    assert_eq!([docs::SURROUND, docs::TIP_BG, docs::TIP_PICKED, docs::TIP_HOVER], [0xF9FBFD, 0x3C4043, 0x0B57D0, 0x5F6368]);
    let s = |p: &crate::current::SlidesPalette| {
        [
            p.head,
            p.toolbar,
            p.text,
            p.text_dim,
            p.icon,
            p.divider,
            p.hover,
            p.pressed,
            p.on,
            p.menu,
            p.menu_hover,
            p.menu_line,
            p.keys,
            p.present,
            p.present_text,
            p.error,
            p.notice,
            p.link,
            p.on_link,
        ]
    };
    assert_eq!(
        s(&slides::LIGHT),
        [
            0xF9FBFD, 0xEDF2FA, 0x1F1F1F, 0x444746, 0x444746, 0xC7C7C7, 0xDDE3EA, 0xC9D3DF, 0xD3E3FD, 0xFFFFFF, 0xF1F3F4, 0xDADCE0, 0x5F6368,
            0xFEEFC3, 0x1F1F1F, 0xB3261E, 0x8A5A00, 0x0B57D0, 0xFFFFFF
        ]
    );
    assert_eq!(
        s(&slides::DARK),
        [
            0x1B1B1B, 0x2D2F31, 0xE3E3E3, 0xC4C7C5, 0xC4C7C5, 0x5F6368, 0x3C4043, 0x4A4E51, 0x004A77, 0x2D2F31, 0x3C4043, 0x44474A, 0x9AA0A6,
            0x5C4500, 0xFEEFC3, 0xF2B8B5, 0xF6C35B, 0xA8C7FA, 0x062E6F
        ]
    );
}

#[test]
fn sizes_match_old_house() {
    use crate::current::{radius, size, space, text};
    let table: &[(&str, f32, f32)] = &[
        ("XS", space::XS, 4.0),
        ("S", space::S, 8.0),
        ("M", space::M, 12.0),
        ("L", space::L, 16.0),
        ("XL", space::XL, 24.0),
        ("TITLE", text::TITLE, 22.0),
        ("LABEL", text::LABEL, 14.0),
        ("BODY", text::BODY, 14.0),
        ("NOTE", text::NOTE, 12.0),
        ("CAPS", text::CAPS, 11.0),
        ("SEARCH_TEXT", text::SEARCH, 16.0),
        ("BUTTON_HEIGHT", size::BUTTON_HEIGHT, 36.0),
        ("FIELD_HEIGHT", size::FIELD_HEIGHT, 36.0),
        ("ROW_HEIGHT", size::ROW_HEIGHT, 32.0),
        ("SCROLL_ROOM", size::SCROLL_ROOM, 14.0),
        ("VIEW_BAR_HEIGHT", size::VIEW_BAR_HEIGHT, 56.0),
        ("ICON", size::ICON, 24.0),
    ];
    for (name, now, old) in table {
        assert_eq!(now, old, "{name}");
    }
    assert_eq!([radius::PANEL, radius::FIELD, radius::BUTTON], [8, 4, 18]);
    assert_eq!(size::MENU_INSET, 16);
}

#[test]
fn guide_data_follows_the_4px_scale() {
    use crate::grid::{COMFORTABLE, COMPACT};
    for g in [COMFORTABLE, COMPACT] {
        for v in [g.gutter, g.inner, g.col, g.top, g.icon_box, g.icon, g.gap, g.panel, g.nav_row] {
            assert_eq!(v % 4.0, 0.0, "{v} is not on the 4 px scale");
        }
        assert_eq!(g.right, 1280.0 - g.gutter);
    }
    assert_eq!(crate::deep_space::LIGHT.accent, 0x25338F);
    assert_eq!(crate::deep_space::DARK.bg, 0x0E1226);
    assert_eq!(crate::parts(0x1A73E8), [0x1A, 0x73, 0xE8]);
}

/// WCAG 2 contrast ratio of two colours.
fn contrast(a: crate::Hex, b: crate::Hex) -> f64 {
    let lum = |h: crate::Hex| {
        let c = crate::parts(h).map(|v| {
            let x = f64::from(v) / 255.0;
            if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The house style's contrast table (house-style.md, Colour): every value measured, light and dark,
/// to one decimal, and each one above its WCAG floor (text 4.5, control edges and icons 3).
#[test]
fn house_style_contrast() {
    use crate::deep_space::{DARK, LIGHT, Palette};
    type Pick = fn(&Palette) -> crate::Hex;
    let bg: Pick = |p| p.bg;
    // (name, colour, against, light, dark, floor)
    let rows: [(&str, Pick, Pick, f64, f64, f64); 15] = [
        ("accent", |p| p.accent, bg, 10.8, 9.8, 4.5),
        ("on on fill", |p| p.on, |p| p.fill, 10.8, 8.7, 4.5),
        ("sel_text on sel", |p| p.sel_text, |p| p.sel, 11.2, 9.3, 4.5),
        ("focus", |p| p.focus, bg, 5.3, 11.7, 3.0),
        ("text", |p| p.text, bg, 17.2, 15.5, 4.5),
        ("muted", |p| p.muted, bg, 6.2, 7.7, 4.5),
        ("muted on chrome", |p| p.muted, |p| p.chrome, 5.7, 7.1, 4.5),
        ("outline", |p| p.outline, bg, 4.2, 4.8, 3.0),
        ("error", |p| p.error, bg, 6.5, 10.9, 4.5),
        ("on_error on error", |p| p.on_error, |p| p.error, 6.5, 7.7, 4.5),
        ("success", |p| p.success, bg, 6.5, 10.8, 4.5),
        ("warning", |p| p.warning, bg, 6.3, 11.3, 4.5),
        ("toast_text on toast_bg", |p| p.toast_text, |p| p.toast_bg, 12.3, 14.4, 4.5),
        ("toast_action on toast_bg", |p| p.toast_action, |p| p.toast_bg, 7.8, 9.0, 4.5),
        ("white on tip_bg", |_| 0xFFFFFF, |p| p.tip_bg, 10.5, 10.5, 4.5),
    ];
    for (name, colour, against, light, dark, floor) in rows {
        for (mode, p, want) in [("light", &LIGHT, light), ("dark", &DARK, dark)] {
            let got = contrast(colour(p), against(p));
            assert!((got - want).abs() < 0.051, "{name} ({mode}): measured {got:.2}, the guide says {want}");
            assert!(got >= floor, "{name} ({mode}): {got:.2} is under {floor}");
        }
    }
    // Dividers are exempt but must stay faint and visible.
    for p in [&LIGHT, &DARK] {
        let line = contrast(p.line, p.bg);
        assert!((1.2..2.0).contains(&line), "line contrast {line:.2}");
    }
    assert_eq!(crate::deep_space::palette(true), DARK);
    // Dark shows the scrim and shadows stronger (house-style.md, Elevation).
    assert_eq!((LIGHT.scrim_alpha, DARK.scrim_alpha), (82, 128));
    assert_eq!((LIGHT.shadow_percent, DARK.shadow_percent), (100, 150));
}
