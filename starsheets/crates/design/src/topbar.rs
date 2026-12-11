//! The editors' top bar (card #51): the same pieces, sizes and order in Sheets, Docs and Slides,
//! as the design guide's mockups (proposed-sheets-light/dark) draw it.
//!
//! - Top left: the app logo; a click opens the app switcher (the same seven apps as Drive's).
//! - Top right, ONE order: save state (floppy coloured by status, a short word while something is
//!   happening), version history (clock), comments (speech bubble; Docs and Slides), Share (filled
//!   accent pill), account.
//!
//! Each app passes its own state in and gets the clicks and the rects back (the rects go into the
//! app's test hook as `bar:save`, `bar:history`, `bar:comments`, `bar:share`, `bar:account`,
//! `bar:logo`, `bar:apps-panel`, `bar:app:<slug>`).

use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, Ui, vec2};
use starbase_savestate::{SaveInfo, SaveKind, SavePalette};

use crate::ui::Look;

/// Every icon button's square box (save, history, comments), and the logo box.
pub const ICON_BOX: f32 = 36.0;
/// The drawn icon inside the box.
pub const ICON: f32 = 20.0;
/// The gap between the right-hand pieces.
pub const GAP: f32 = 8.0;
/// One height for the right-hand controls on the header line: Search menus, Share and the
/// account picture (James 2026-11-30: Share stood taller than the other two).
pub const CONTROL_H: f32 = 32.0;
/// The account picture (round, this wide and tall).
pub const ACCOUNT: f32 = CONTROL_H;
/// The Share pill.
pub const SHARE: [f32; 2] = [96.0, CONTROL_H];
/// The app logo top left.
pub const LOGO: f32 = 36.0;
/// How long "Saved" stays beside the icon after a save, in seconds.
pub const SAVED_WORD_SECS: f64 = 4.0;

/// The apps of the switcher, in Drive's order: (slug, name).
pub const APPS: [(&str, &str); 7] = [
    ("drive", "Drive"),
    ("photos", "Photos"),
    ("sheets", "Sheets"),
    ("docs", "Docs"),
    ("slides", "Slides"),
    ("kanban", "Kanban"),
    ("notes", "Notes"),
];

/// The three parts of the top bar every app must place alike (card 216): the automatic check
/// (testing/topbar-align.py) reads their boxes from each app's test hook as `bar_boxes`.
pub const BAR_PARTS: [&str; 3] = ["logo", "search", "avatar"];

#[derive(Clone, Default)]
struct BarBoxes(std::collections::BTreeMap<&'static str, (u64, Rect)>);

/// Remembers where the shared top bar drew `part` (one of [`BAR_PARTS`]) this pass. Called only by
/// the shared bar code (the logo, the account picture, the search boxes), never by an app.
pub fn mark(ctx: &egui::Context, part: &'static str, rect: Rect) {
    debug_assert!(BAR_PARTS.contains(&part), "unknown bar part {part}");
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.get_temp_mut_or_default::<BarBoxes>(egui::Id::NULL.with("starbase_bar_boxes")).0.insert(part, (pass, rect)));
}

/// The bar parts drawn in the latest pass (or the one before, like the hooks' `targets`):
/// part → `[x, y, width, height]` in points, for the test hooks' `bar_boxes`.
pub fn bar_boxes(ctx: &egui::Context) -> Vec<(&'static str, [f32; 4])> {
    let all = ctx.data(|d| d.get_temp::<BarBoxes>(egui::Id::NULL.with("starbase_bar_boxes"))).unwrap_or_default().0;
    let last = ctx.cumulative_pass_nr();
    all.into_iter().filter(|(_, (p, _))| p + 1 >= last).map(|(k, (_, r))| (k, [r.min.x, r.min.y, r.width(), r.height()])).collect()
}

/// The guide's status colours (make_guide.py STATUS): ochre, green, red; grey for offline / view only.
pub fn save_palette(dark: bool, look: &Look, page: Color32) -> SavePalette {
    let (ochre, green, red) = if dark {
        (Color32::from_rgb(0xE7, 0xB3, 0x4A), Color32::from_rgb(0x6F, 0xD3, 0x9A), Color32::from_rgb(0xFF, 0x8E, 0x85))
    } else {
        (Color32::from_rgb(0x8A, 0x5A, 0x00), Color32::from_rgb(0x1E, 0x7A, 0x46), Color32::from_rgb(0xB3, 0x26, 0x1E))
    };
    SavePalette { ochre, green, red, grey: look.dim, page }
}

/// The word beside the save icon: shown while something is happening, and for a few seconds after
/// a save; none once it has been saved for a while (the guide's answer to its own question).
pub fn save_word(kind: SaveKind, secs_since_saved: f64) -> Option<&'static str> {
    match kind {
        SaveKind::Unsaved | SaveKind::Saving => Some("Saving…"),
        SaveKind::Saved if secs_since_saved < SAVED_WORD_SECS => Some("Saved"),
        SaveKind::Saved => None,
        SaveKind::Offline => Some("Offline"),
        SaveKind::Problem => Some("Not saved"),
        SaveKind::ViewOnly => Some("View only"),
        SaveKind::Opening => Some("Opening…"),
    }
}

/// What the right-hand cluster shows.
pub struct Right<'a> {
    pub save: &'a SaveInfo,
    pub dark: bool,
    /// The page colour behind the bar (the offline dot's ring).
    pub page: Color32,
    /// Version history exists for this file (a server file).
    pub history: bool,
    /// `Some(open)` shows the comments button (Docs, Slides); `None` hides it (Sheets).
    pub comments: Option<bool>,
    /// `Some(enabled)` shows Share; `None` hides it (desktop files).
    pub share: Option<bool>,
}

/// What was clicked, and where everything is (for the test hook).
#[derive(Default)]
pub struct RightOut {
    pub history: bool,
    pub comments: bool,
    pub share: bool,
    pub word: Option<&'static str>,
    pub targets: Vec<(&'static str, Rect)>,
}

/// The right-hand cluster. Call it inside a right-to-left layout; `account` draws the app's own
/// account button (it differs per app) and goes rightmost.
pub fn right_cluster(ui: &mut Ui, look: &Look, bar: &Right, account: impl FnOnce(&mut Ui)) -> RightOut {
    let mut out = RightOut::default();
    ui.spacing_mut().item_spacing.x = 0.0;
    let acc = ui.scope(account).response.rect;
    out.targets.push(("bar:account", acc));
    if let Some(enabled) = bar.share {
        ui.add_space(GAP);
        let pill = egui::Button::new(RichText::new("Share").size(14.0).strong().color(look.on_accent))
            .fill(look.accent)
            .corner_radius(SHARE[1] / 2.0)
            .min_size(vec2(SHARE[0], SHARE[1]));
        let r = ui.add_enabled(enabled, pill).on_hover_text("Share with people or by link");
        out.share = r.clicked();
        out.targets.push(("bar:share", r.rect));
    }
    if let Some(open) = bar.comments {
        ui.add_space(GAP);
        let r = icon_button(ui, look, "bar_comments", open, true, "Comments (Ctrl+Alt+M)", speech_bubble);
        out.comments = r.clicked();
        out.targets.push(("bar:comments", r.rect));
    }
    ui.add_space(GAP);
    let r = icon_button(ui, look, "bar_history", false, bar.history, "Version history (Ctrl+Alt+Shift+H)", clock);
    out.history = r.clicked();
    out.targets.push(("bar:history", r.rect));
    ui.add_space(GAP);
    // The save icon, then its word to its left.
    let pal = save_palette(bar.dark, look, bar.page);
    let icon = starbase_savestate::disk_save_icon(ui, bar.save, &pal);
    let said = starbase_savestate::card_lines(bar.save)[0].clone();
    icon.response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &said));
    if icon.response.clicked() && bar.save.history {
        out.history = true;
    }
    out.targets.push(("bar:save", icon.response.rect));
    let now = ui.input(|i| i.time);
    let id = egui::Id::unique("starbase_bar_saved_at");
    let since = ui.ctx().data_mut(|d| {
        let at = d.get_temp_mut_or_insert_with(id, || (bar.save.kind, now));
        if at.0 != bar.save.kind {
            *at = (bar.save.kind, now);
        }
        now - at.1
    });
    out.word = save_word(bar.save.kind, since);
    if let Some(word) = out.word {
        ui.add_space(6.0);
        let colour = match bar.save.kind {
            SaveKind::Unsaved | SaveKind::Saving => pal.ochre,
            SaveKind::Saved => pal.green,
            SaveKind::Problem => pal.red,
            SaveKind::Offline | SaveKind::ViewOnly | SaveKind::Opening => pal.grey,
        };
        let w = ui.add(egui::Label::new(RichText::new(word).size(12.0).color(colour)).selectable(false));
        out.targets.push(("bar:save-word", w.rect));
        if bar.save.kind == SaveKind::Saved {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((SAVED_WORD_SECS - since).max(0.1)));
        }
    }
    out
}

/// One square icon button of the bar: hover tint, a selected tint when its panel is open.
pub(crate) fn icon_button(
    ui: &mut Ui,
    look: &Look,
    id: &str,
    open: bool,
    enabled: bool,
    tip: &str,
    draw: fn(&egui::Painter, Rect, Color32),
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(vec2(ICON_BOX, ICON_BOX), Sense::hover());
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let r = ui.interact(rect, ui.scope_id().with(id), sense).on_hover_text(tip);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tip));
    if open {
        ui.painter().circle_filled(rect.center(), ICON_BOX / 2.0, look.selected);
    } else if r.hovered() && enabled {
        ui.painter().circle_filled(rect.center(), ICON_BOX / 2.0, look.hover);
    }
    let colour = if enabled { look.text } else { look.dim };
    draw(ui.painter(), Rect::from_center_size(rect.center(), vec2(ICON, ICON)), colour);
    r
}

/// The version-history clock: a ring and two hands.
pub fn clock(p: &egui::Painter, r: Rect, c: Color32) {
    let s = Stroke::new(1.8, c);
    let centre = r.center();
    p.circle_stroke(centre, r.width() * 0.42, s);
    p.line_segment([centre, centre + vec2(0.0, -r.height() * 0.26)], s);
    p.line_segment([centre, centre + vec2(r.width() * 0.2, r.height() * 0.1)], s);
}

/// The comments speech bubble: a rounded box with a tail at the bottom left.
pub fn speech_bubble(p: &egui::Painter, r: Rect, c: Color32) {
    let s = Stroke::new(1.8, c);
    let body = Rect::from_min_max(r.min + vec2(1.0, 2.0), Pos2::new(r.max.x - 1.0, r.max.y - 5.0));
    p.rect_stroke(body, 3.0, s, egui::StrokeKind::Middle);
    let a = Pos2::new(body.min.x + 4.0, body.max.y);
    p.line_segment([a, a + vec2(0.0, 4.0)], s);
    p.line_segment([a + vec2(0.0, 4.0), a + vec2(5.0, 0.0)], s);
}

/// What the logo / app switcher did.
#[derive(Default)]
pub struct SwitchOut {
    /// The app picked in the panel (a slug of [`APPS`]).
    pub chosen: Option<&'static str>,
    pub targets: Vec<(String, Rect)>,
}

/// The seven app logos, one copy for every editor (the SVGs in starsheets/app/icons), by [`APPS`]
/// slug: (slug, icon name, full logo, simplified `-small` logo for 24 px and below).
const APP_LOGOS: [(&str, &str, &[u8], &[u8]); 7] = [
    ("drive", "stardrive", include_bytes!("../../../app/icons/stardrive.svg"), include_bytes!("../../../app/icons/stardrive-small.svg")),
    ("photos", "starphotos", include_bytes!("../../../app/icons/starphotos.svg"), include_bytes!("../../../app/icons/starphotos-small.svg")),
    ("sheets", "starsheets", include_bytes!("../../../app/icons/starsheets.svg"), include_bytes!("../../../app/icons/starsheets-small.svg")),
    ("docs", "stardocs", include_bytes!("../../../app/icons/stardocs.svg"), include_bytes!("../../../app/icons/stardocs-small.svg")),
    ("slides", "starslides", include_bytes!("../../../app/icons/starslides.svg"), include_bytes!("../../../app/icons/starslides-small.svg")),
    ("kanban", "starkanban", include_bytes!("../../../app/icons/starkanban.svg"), include_bytes!("../../../app/icons/starkanban-small.svg")),
    ("notes", "starnotes", include_bytes!("../../../app/icons/starnotes.svg"), include_bytes!("../../../app/icons/starnotes-small.svg")),
];

/// At this size and below an app's logo is its simplified `-small` drawing (fewer details, readable).
pub const SMALL_LOGO_MAX_PX: f32 = 24.0;

/// Which logo file an app shows at `px`: (icon name, with `-small` when small; svg bytes).
pub fn logo_source(slug: &str, px: f32) -> Option<(String, &'static [u8])> {
    let (_, name, full, small) = APP_LOGOS.iter().find(|(s, ..)| *s == slug)?;
    Some(if px <= SMALL_LOGO_MAX_PX { (format!("{name}-small"), small) } else { (name.to_string(), full) })
}

/// An app's logo by its [`APPS`] slug (drive, photos, sheets, ...) at `px` px, in colour (the
/// simplified drawing at 24 px and below). Needs the app to have installed egui_extras' image
/// loaders (every editor does).
pub fn app_logo(slug: &str, px: f32) -> Option<egui::Image<'static>> {
    let (name, bytes) = logo_source(slug, px)?;
    Some(
        egui::Image::new(egui::ImageSource::Bytes { uri: format!("bytes://starbase_design/{name}_app_logo.svg").into(), bytes: bytes.into() })
            .fit_to_exact_size(vec2(px, px)),
    )
}

/// Like [`app_logo`] for a caller that has a fixed, known slug (an unknown slug shows Drive's logo).
pub fn app_logo_or_drive(slug: &str, px: f32) -> egui::Image<'static> {
    app_logo(slug, px).or_else(|| app_logo("drive", px)).unwrap_or_else(|| {
        egui::Image::new(egui::ImageSource::Bytes { uri: "bytes://starbase_design/none.svg".into(), bytes: APP_LOGOS[0].2.into() })
    })
}

/// The switcher panel: one cell is a square, the logo 44 px, the name 13 px bold under it.
pub const PANEL_CELL: f32 = 96.0;
pub const PANEL_ICON: f32 = 44.0;
pub const PANEL_NAME: f32 = 13.0;

/// The bold UI font at `size`: the design crate's own Roboto Medium ([`crate::header::bold`]), the same in
/// every app whatever fonts the app installs.
pub fn bold_font(ctx: &egui::Context, size: f32) -> egui::FontId {
    crate::header::bold(ctx, size)
}

/// The app logo top left; a click opens the switcher panel with the seven apps (their shared
/// logo from [`app_logo`], and the name).
pub fn app_switcher(ui: &mut Ui, look: &Look, logo: Option<egui::Image<'static>>, current: &str) -> SwitchOut {
    let mut out = SwitchOut::default();
    let (rect, _) = ui.allocate_exact_size(vec2(LOGO, LOGO), Sense::hover());
    let button = ui.interact(rect, ui.scope_id().with("bar_logo"), Sense::click()).on_hover_text("Starbase apps");
    button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Starbase apps"));
    let panel_id = ui.scope_id().with("bar_apps_panel");
    // the logo stays tinted while its panel is open (mockup card130-switcher-settings)
    if button.hovered() || button.has_focus() || egui::Popup::is_id_open(ui.ctx(), panel_id) {
        ui.painter().rect_filled(rect.expand(2.0), 8.0, look.hover);
    }
    match logo {
        Some(img) => img.paint_at(ui, rect),
        None => letter_tile(ui.painter(), rect, look, current),
    }
    out.targets.push(("bar:logo".into(), rect));
    mark(ui.ctx(), "logo", rect);
    // Esc closes the panel even when the app took the key first (Sheets' grid consumes Escape).
    if egui::Popup::is_id_open(ui.ctx(), panel_id) && escape_pressed(ui.ctx()) {
        egui::Popup::close_id(ui.ctx(), panel_id);
    }
    let pc = panel_colours(look.text == Look::DARK.text);
    let shown = egui::Popup::menu(&button).id(panel_id).frame(pc.frame()).show(|ui| {
        ui.set_min_width(3.0 * PANEL_CELL + 2.0 * GAP);
        egui::Grid::new("bar_apps_grid").spacing(vec2(GAP, GAP)).show(ui, |ui| {
            for (i, (slug, name)) in APPS.iter().enumerate() {
                let (cell, _) = ui.allocate_exact_size(vec2(PANEL_CELL, PANEL_CELL), Sense::hover());
                let r = ui.interact(cell, ui.scope_id().with(("bar_app", *slug)), Sense::click()).on_hover_text(*name);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, *name));
                let on = *slug == current;
                if on {
                    ui.painter().rect_filled(cell, 10.0, pc.sel);
                } else if r.hovered() || r.has_focus() {
                    ui.painter().rect_filled(cell, 10.0, pc.hover);
                }
                let icon = Rect::from_center_size(Pos2::new(cell.center().x, cell.min.y + 12.0 + PANEL_ICON / 2.0), vec2(PANEL_ICON, PANEL_ICON));
                match app_logo(slug, PANEL_ICON) {
                    Some(img) => img.paint_at(ui, icon),
                    None => letter_tile(ui.painter(), icon, look, slug),
                }
                let name_font = bold_font(ui.ctx(), PANEL_NAME);
                let name_rect = ui.painter().text(
                    Pos2::new(cell.center().x, cell.max.y - 14.0),
                    egui::Align2::CENTER_CENTER,
                    *name,
                    name_font.clone(),
                    if on { pc.sel_text } else { pc.text },
                );
                out.targets.push((format!("bar:app:{slug}"), cell));
                if i == 0 {
                    // For the real-input check: which face the names are drawn in (sb-ui-bold in every app).
                    let fam = match &name_font.family {
                        egui::FontFamily::Name(n) => n.to_string(),
                        other => format!("{other:?}").to_lowercase(),
                    };
                    out.targets.push((format!("bar:apps-name-font:{fam}"), name_rect));
                }
                if r.clicked() {
                    out.chosen = Some(slug);
                    ui.close();
                }
                if i % 3 == 2 {
                    ui.end_row();
                }
            }
        });
    });
    if let Some(shown) = shown {
        out.targets.push(("bar:apps-panel".into(), shown.response.rect));
        // For the real-input check: the panel fill as #RRGGBB (#1A1F3A dark in every app).
        let f = pc.fill;
        out.targets.push((format!("bar:apps-fill:#{:02X}{:02X}{:02X}", f.r(), f.g(), f.b()), shown.response.rect));
    }
    out
}

/// The switcher panel's colours, all from the shared design tokens ([`crate::deep_space`]), never from the
/// host app's egui visuals, so the panel looks the same from every app.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelColours {
    pub fill: Color32,
    pub line: Color32,
    pub text: Color32,
    pub sel: Color32,
    pub sel_text: Color32,
    pub hover: Color32,
}

impl PanelColours {
    /// The panel's frame: 14 px corners, 12 px inside, a one-pixel edge and the dialog shadow.
    pub fn frame(&self) -> egui::Frame {
        egui::Frame::new()
            .fill(self.fill)
            .stroke(Stroke::new(1.0, self.line))
            .corner_radius(14)
            .inner_margin(12)
            .shadow(crate::ui::shadow_of(crate::deep_space::shadow::DIALOG))
    }
}

/// [`PanelColours`] for light or dark.
pub fn panel_colours(dark: bool) -> PanelColours {
    let p = crate::deep_space::palette(dark);
    let c = crate::ui::rgb;
    let t = c(p.text);
    let a = (255 * crate::deep_space::STATE_HOVER as u32 / 100) as u8;
    PanelColours {
        fill: c(crate::deep_space::dialog_bg(dark)),
        line: c(p.line),
        text: t,
        sel: c(p.sel),
        sel_text: c(p.sel_text),
        hover: Color32::from_rgba_unmultiplied(t.r(), t.g(), t.b(), a),
    }
}

/// Escape went down this frame, read from the raw events so an app that consumed the key still closes
/// the panel.
fn escape_pressed(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.raw.events.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::Escape, pressed: true, repeat: false, .. })))
}

/// A rounded accent tile with the app's first letter, for an app without a built-in logo.
fn letter_tile(p: &egui::Painter, r: Rect, look: &Look, slug: &str) {
    p.rect_filled(r, 8.0, look.accent);
    let letter: String = slug.chars().next().map(|c| c.to_ascii_uppercase()).into_iter().collect();
    p.text(r.center(), egui::Align2::CENTER_CENTER, letter, egui::FontId::proportional(r.height() * 0.5), look.on_accent);
}

/// The address an editor goes to for a picked app: Drive's home with `?app=<slug>` (Drive opens
/// that app's page), relative to the editor's own folder (`../` from /docs/, /slides/; `./` from
/// Sheets, which shares Drive's page).
pub fn switch_url(home: &str, slug: &str) -> String {
    if slug == "drive" { home.to_string() } else { format!("{home}?app={slug}") }
}

#[cfg(test)]
mod tests {
    /// Each app resolves to its own new logo, and the simplified one is used at 24 px and below.
    #[test]
    fn app_logos_use_the_small_drawing_at_24_px_and_below() {
        for (slug, name) in [
            ("drive", "stardrive"),
            ("photos", "starphotos"),
            ("sheets", "starsheets"),
            ("docs", "stardocs"),
            ("slides", "starslides"),
            ("kanban", "starkanban"),
            ("notes", "starnotes"),
        ] {
            let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../app/icons/");
            let full = std::fs::read(format!("{dir}{name}.svg")).unwrap();
            let small = std::fs::read(format!("{dir}{name}-small.svg")).unwrap();
            assert_ne!(full, small, "{name}: the small drawing differs from the full one");
            for px in [16.0, 20.0, 24.0] {
                let (n, b) = logo_source(slug, px).unwrap();
                assert_eq!((n.as_str(), b), (format!("{name}-small").as_str(), &small[..]), "{slug} at {px}");
            }
            for px in [25.0, 36.0, 40.0] {
                let (n, b) = logo_source(slug, px).unwrap();
                assert_eq!((n.as_str(), b), (name, &full[..]), "{slug} at {px}");
            }
        }
        assert!(logo_source("nope", 24.0).is_none());
    }

    use super::*;

    #[test]
    fn share_search_and_account_share_one_height() {
        assert_eq!(SHARE[1], CONTROL_H);
        assert_eq!(ACCOUNT, CONTROL_H);
        assert_eq!(crate::header::SHARE_H, CONTROL_H);
        assert_eq!(crate::header::SEARCH_H, CONTROL_H);
    }

    #[test]
    fn every_save_kind_has_the_guide_word() {
        let rows = [
            (SaveKind::Unsaved, 0.0, Some("Saving…")),
            (SaveKind::Saving, 0.0, Some("Saving…")),
            (SaveKind::Saved, 0.0, Some("Saved")),
            (SaveKind::Saved, SAVED_WORD_SECS + 0.1, None),
            (SaveKind::Offline, 99.0, Some("Offline")),
            (SaveKind::Problem, 99.0, Some("Not saved")),
            (SaveKind::ViewOnly, 99.0, Some("View only")),
            (SaveKind::Opening, 0.0, Some("Opening…")),
        ];
        for (kind, secs, want) in rows {
            assert_eq!(save_word(kind, secs), want, "{kind:?} after {secs}s");
        }
    }

    #[test]
    fn guide_status_colours() {
        for dark in [false, true] {
            let p = save_palette(dark, Look::pick(dark), Color32::WHITE);
            let rgb = |c: Color32| u32::from_be_bytes([0, c.r(), c.g(), c.b()]);
            let want = if dark { [0xE7B34A, 0x6FD39A, 0xFF8E85] } else { [0x8A5A00, 0x1E7A46, 0xB3261E] };
            assert_eq!([rgb(p.ochre), rgb(p.green), rgb(p.red)], want);
        }
    }

    #[test]
    fn switcher_panel_fits_icon_and_bold_name_in_its_cell() {
        assert_eq!((PANEL_ICON, PANEL_NAME), (44.0, 13.0));
        assert!(12.0 + PANEL_ICON + 4.0 + PANEL_NAME + 14.0 - PANEL_NAME / 2.0 <= PANEL_CELL);
    }

    #[test]
    fn switcher_lists_every_app_once_and_links_home() {
        let slugs: Vec<_> = APPS.iter().map(|a| a.0).collect();
        assert_eq!(slugs, ["drive", "photos", "sheets", "docs", "slides", "kanban", "notes"]);
        assert_eq!(switch_url("../", "drive"), "../");
        assert_eq!(switch_url("../", "docs"), "../?app=docs");
    }

    /// Kittest window with the top-bar logo; `eat_escape` plays an app (Sheets' grid) that consumes
    /// Escape before the bar is drawn. State: (look, eat_escape, panel shown this frame).
    fn switcher(look: &'static crate::ui::Look, eat_escape: bool) -> egui_kittest::Harness<'static, (&'static crate::ui::Look, bool, bool)> {
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
            |ui, st: &mut (&'static crate::ui::Look, bool, bool)| {
                if st.1 {
                    ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
                }
                let out = app_switcher(ui, st.0, None, "sheets");
                st.2 = out.targets.iter().any(|t| t.0 == "bar:apps-panel");
            },
            (look, eat_escape, false),
        );
        // As an app starts: image loaders (the panel's SVG logos; without them egui paints a warning glyph
        // the test fonts lack) and the shared faces, before the panel paints.
        egui_extras::install_image_loaders(&h.ctx);
        crate::fonts::install_shared_faces(&h.ctx);
        h.run();
        h
    }

    #[test]
    fn escape_closes_the_switcher_even_when_the_app_ate_the_key() {
        use egui_kittest::kittest::Queryable;
        for eat in [false, true] {
            let mut h = switcher(&crate::ui::Look::LIGHT, eat);
            h.get_by_label("Starbase apps").click();
            h.run_steps(3);
            assert!(h.state().2, "panel opens (eat={eat})");
            h.key_press(egui::Key::Escape);
            h.run_steps(3);
            assert!(!h.state().2, "Esc closes the panel (eat={eat})");
        }
    }

    #[test]
    fn switcher_panel_fill_is_the_shared_token_not_the_host_visuals() {
        use egui_kittest::kittest::Queryable;
        for (look, dark) in [(&crate::ui::Look::LIGHT, false), (&crate::ui::Look::DARK, true)] {
            let want = crate::ui::rgb(crate::deep_space::dialog_bg(dark));
            assert_eq!(panel_colours(dark).fill, want);
            let mut h = switcher(look, false);
            // A host app with its own grey window colour (Docs and Slides) must not change the panel.
            h.ctx.all_styles_mut(|st| {
                st.visuals.window_fill = Color32::from_gray(44);
                st.visuals.panel_fill = Color32::from_gray(44);
            });
            h.get_by_label("Starbase apps").click();
            h.run_steps(3);
            assert!(h.state().2);
            // The panel's own shapes: rects inside the token-filled panel rect (the host background and the
            // logo's hover tooltip keep the host's colours, as they should).
            // Frames with a shadow paint as Shape::Vec([shadow, rect]): flatten. Image rects (the logos, a
            // texture tinted white) are not fills.
            fn flat(s: &egui::Shape, out: &mut Vec<egui::epaint::RectShape>) {
                match s {
                    egui::Shape::Rect(r) if r.brush.is_none() => out.push(r.clone()),
                    egui::Shape::Vec(v) => v.iter().for_each(|s| flat(s, out)),
                    _ => {}
                }
            }
            let mut rects: Vec<egui::epaint::RectShape> = Vec::new();
            h.output().shapes.iter().for_each(|c| flat(&c.shape, &mut rects));
            let panel = rects.iter().find(|r| r.fill == want).map(|r| r.rect);
            assert!(panel.is_some(), "panel painted with the token (dark={dark})");
            let panel = panel.unwrap_or(egui::Rect::NOTHING);
            assert!(!rects.iter().any(|r| panel.contains_rect(r.rect) && r.fill == Color32::from_gray(44)), "host grey not used (dark={dark})");
        }
        assert_eq!(crate::deep_space::dialog_bg(true), 0x1A1F3A);
    }

    #[test]
    fn bold_names_use_the_shared_face_in_every_app() {
        let mut h =
            egui_kittest::Harness::builder().build_ui_state(|ui, got: &mut Option<egui::FontId>| *got = Some(bold_font(ui.ctx(), 13.0)), None);
        let want = egui::FontFamily::Name(crate::header::BOLD_FAMILY.into());
        // No app font setup at all (Docs, Slides), then an app that throws all fonts away for its own.
        for replace in [false, true] {
            if replace {
                h.ctx.set_fonts(egui::FontDefinitions::default());
            }
            h.run_steps(3);
            assert_eq!(h.state().as_ref().map(|f| f.family.clone()), Some(want.clone()), "replace={replace}");
        }
    }
}
