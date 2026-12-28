//! Shared positions for workspace titles, search, account and the return control.

use egui::{RichText, Ui, vec2};

use super::LEFT;
use crate::{house, theme};

#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Workspace {
    Drive,
    Photos,
    Sheets,
    Docs,
    Slides,
    Kanban,
    Notes,
}

#[cfg(target_arch = "wasm32")]
impl Workspace {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Drive => "Drive",
            Self::Photos => "Photos",
            Self::Sheets => "Sheets",
            Self::Docs => "Docs",
            Self::Slides => "Slides",
            Self::Kanban => "Kanban",
            Self::Notes => "Notes",
        }
    }

    pub(super) fn slug(self) -> &'static str {
        match self {
            Self::Drive => "drive",
            Self::Photos => "photos",
            Self::Sheets => "sheets",
            Self::Docs => "docs",
            Self::Slides => "slides",
            Self::Kanban => "kanban",
            Self::Notes => "notes",
        }
    }

    /// The Drive file type a file-type page lists (Sheets, Docs, Slides, Kanban), as in the Type chip.
    pub(super) fn kind(self) -> Option<&'static str> {
        match self {
            Self::Sheets => Some("sheet"),
            Self::Docs => Some("doc"),
            Self::Slides => Some("slides"),
            Self::Kanban => Some("board"),
            _ => None,
        }
    }

    /// The app whose file-type page lists `kind`.
    pub(super) fn of_slug(slug: &str) -> Option<Self> {
        [Self::Drive, Self::Photos, Self::Sheets, Self::Docs, Self::Slides, Self::Kanban, Self::Notes].into_iter().find(|w| w.slug() == slug)
    }

    pub(super) fn of_kind(kind: &str) -> Option<Self> {
        [Self::Sheets, Self::Docs, Self::Slides, Self::Kanban].into_iter().find(|w| w.kind() == Some(kind))
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    /// Whether this server makes presentations (the Slides icon shows only then); set by the home screen.
    static SLIDES: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    /// Whether the other-apps panel was open in the last frame (for the test hook).
    static APPS_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(target_arch = "wasm32")]
pub(super) fn set_slides(on: bool) {
    SLIDES.with(|c| c.set(on));
}

/// Whether the other-apps panel is open (test hook).
#[cfg(target_arch = "wasm32")]
pub(super) fn apps_open() -> bool {
    APPS_OPEN.with(|c| c.get())
}

/// The top bar's app selector: the shared switcher (`starbase_design::topbar::app_switcher`, the same
/// one every other app uses): the current app's own logo opens the panel with all seven apps, then the
/// app's name. Returns the app picked. Picking the app already showing does nothing, except Drive (back to
/// My files); Photos and Slides only when this server has them.
#[cfg(target_arch = "wasm32")]
pub(super) fn workspace(ui: &mut Ui, current: Workspace, photos: bool, enabled: bool) -> Option<Workspace> {
    let compact = ui.available_width() < 740.0;
    // Narrow (640): the logo and the app's name still show (mockup frames 06/08), just less room.
    let (rect, _) = ui.allocate_exact_size(vec2(if compact { COMPACT_BRAND_W } else { LEFT - 24.0 }, 48.0), egui::Sense::hover());
    let mut bar =
        ui.new_child(egui::UiBuilder::new().id_salt("workspace_title").max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let logo = starbase_design::topbar::app_logo(current.slug(), starbase_design::topbar::LOGO);
    let out = starbase_design::topbar::app_switcher(&mut bar, theme::look(), logo, current.slug());
    let mut panel_open = false;
    for (name, r) in &out.targets {
        panel_open |= name == "bar:apps-panel";
        house::target(ui.ctx(), name, *r);
        // The names the earlier scripts and the test hook know.
        match name.as_str() {
            "bar:logo" => {
                house::target(ui.ctx(), "workspace:switch", *r);
                house::target(ui.ctx(), "workspace:apps", *r);
                if current == Workspace::Photos {
                    house::target(ui.ctx(), "photo-logo", *r);
                }
            }
            "bar:apps-panel" => house::target(ui.ctx(), "apps:panel", *r),
            other => {
                if let Some(slug) = other.strip_prefix("bar:app:") {
                    house::target(ui.ctx(), &format!("apps:{slug}"), *r);
                }
            }
        }
    }
    APPS_OPEN.with(|c| c.set(panel_open));
    // The app's name beside the logo at every width (sidemenu mockup, 640 frame: "Drive",
    // "Photos"); narrow, a little smaller in the [`COMPACT_BRAND_W`] box.
    bar.add_space(house::S);
    let name = bar.add(
        egui::Label::new(RichText::new(current.name()).size(if compact { 16.0 } else { 17.0 }).line_height(Some(20.0)).color(theme::text()))
            .truncate(),
    );
    house::target(ui.ctx(), "bar:app-name", name.rect);
    let usable = |app: Workspace| enabled && (app != Workspace::Photos || photos) && (app != Workspace::Slides || SLIDES.with(|c| c.get()));
    out.chosen.and_then(Workspace::of_slug).filter(|app| usable(*app) && (*app != current || matches!(app, Workspace::Drive)))
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn brand(ui: &mut Ui, logo: Option<egui::Image<'static>>, name: &str, target: Option<&str>) {
    let compact = ui.available_width() < 740.0;
    let width = if compact { COMPACT_BRAND_W } else { LEFT - 32.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(width, 48.0), egui::Sense::hover());
    let mut title =
        ui.new_child(egui::UiBuilder::new().id_salt("workspace_title").max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    if let Some(logo) = logo {
        let image = title.add(logo.fit_to_exact_size(vec2(36.0, 36.0)));
        if let Some(target) = target {
            house::target(ui.ctx(), target, image.rect);
        }
    }
    title.add_space(house::S);
    title.add(egui::Label::new(RichText::new(name).size(if compact { 18.0 } else { 22.0 }).color(theme::text())).truncate());
}

/// The logo and app name's width below 740 px (room for "Photos" beside the 36 px logo).
pub(super) const COMPACT_BRAND_W: f32 = 140.0;

/// A blue pill with an icon and a word in a top bar (Kanban's "New column").
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn pill_button(ui: &mut Ui, target: &str, icon: &str, word: &str) -> egui::Response {
    let look = theme::look();
    let label = RichText::new(word).size(15.0).color(look.on_accent);
    // The "+" is filled with the label's colour: a tint only multiplies the SVG's grey #444746, which
    // left it dark on the blue pill in the dark theme (card 79).
    let button = match crate::icons::icon_in(icon, look.on_accent) {
        Some(img) => egui::Button::image_and_text(img.fit_to_exact_size(vec2(24.0, 24.0)), label),
        None => egui::Button::new(label),
    };
    // No drop shadow: the frame's shadow showed as a square grey box behind the rounded pill (James 2026-11-29).
    let new = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding = vec2(house::L, house::S);
            ui.add(button.fill(look.accent).corner_radius(16).min_size(vec2(0.0, NEW_HEIGHT)).stroke(egui::Stroke::NONE))
        })
        .inner;
    house::target(ui.ctx(), target, new.rect);
    ui.add_space(house::M);
    new
}

/// Height of the "+ New" button: a little under the 48 px search bar beside it.
pub(super) const NEW_HEIGHT: f32 = 44.0;

/// Where the search box starts beside the side menu: the content panel's left edge (the side
/// column's width), so the box lines up with the panel below it (card 181 row 13). None in the
/// narrow window, where there is no side column.
pub(super) fn panel_edge(window: f32) -> Option<f32> {
    (window >= crate::foldertree::DRAWER_BELOW).then(|| crate::foldertree::left_width(window))
}

/// Moves the top bar's cursor to [`panel_edge`] (the shared Drive and Photos top bar, card 200).
pub(super) fn to_panel_edge(ui: &mut Ui) {
    if let Some(x) = panel_edge(ui.ctx().content_rect().width()) {
        ui.add_space((x - ui.cursor().left()).max(0.0));
    }
}

/// The shared top bar as last drawn (test hook `home.top`, cards 200 and 213).
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub(super) struct TopShown {
    /// "drive", "photos" or "kanban".
    pub(super) app: &'static str,
    /// The search box (the round bar, not only its text field); None in the narrow window's icon,
    /// or while the app shows no search (Kanban before a board is open).
    pub(super) search: Option<egui::Rect>,
    /// The content panel's left edge; None in the narrow window.
    pub(super) panel_edge: Option<f32>,
}

/// The ONE top bar of every app in the Drive page: Drive, Photos and Kanban (cards 200, 213). From
/// the left: `left` draws the app logo and name, then the search box (drawn by `middle`, normally
/// with [`search`]) starts at the content panel's left edge; from the right edge inwards, `right`
/// draws the account picture first, then the app's own buttons. So the logo, search box and
/// picture never move when switching apps. `state` is handed to each part in turn.
pub(super) fn app_bar<S>(
    ui: &mut Ui,
    state: &mut S,
    app: &'static str,
    left: impl FnOnce(&mut S, &mut Ui),
    middle: impl FnOnce(&mut S, &mut Ui),
    right: impl FnOnce(&mut S, &mut Ui),
) -> TopShown {
    let mut shown = TopShown { app, search: None, panel_edge: None };
    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        left(state, ui);
        to_panel_edge(ui);
        // No stale box from another app when this one draws none.
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique(SEARCH_RECT), None::<egui::Rect>));
        middle(state, ui);
        shown.search = last_search_rect(ui.ctx());
        shown.panel_edge = panel_edge(ui.ctx().content_rect().width());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = house::S;
            right(state, ui);
        });
    });
    shown
}

const SEARCH_RECT: &str = "header_search_rect";

/// The round search bar last drawn by [`search`] (None while the narrow window shows only its icon).
pub(super) fn last_search_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<Option<egui::Rect>>(egui::Id::unique(SEARCH_RECT))).flatten()
}

/// The search box; returns the text field's response (Photos hangs its suggestions under it).
pub(super) fn search(ui: &mut Ui, text: &mut String, id: &'static str, hint: &str, target: &str) -> egui::Response {
    let room = ui.available_width();
    // Narrow window (card 170 full mockup, 640): only a round search icon at the right, before the
    // account picture; a click opens the box (it stays open while it has words or focus).
    let open_id = egui::Id::unique((id, "narrow_open"));
    let field_id = egui::Id::unique(id);
    if ui.ctx().content_rect().width() < crate::foldertree::DRAWER_BELOW {
        let open = ui.ctx().data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
        let focused = ui.ctx().memory(|m| m.has_focus(field_id));
        if text.is_empty() && !open && !focused {
            ui.add_space((room - 40.0 - 96.0).max(0.0));
            let b = house::icon_button(ui, "search", hint, false);
            house::target(ui.ctx(), target, b.rect);
            house::target(ui.ctx(), "workspace:search", b.rect);
            starbase_design::topbar::mark(ui.ctx(), "search", b.rect);
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique(SEARCH_RECT), None::<egui::Rect>));
            if b.clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(open_id, true));
                ui.ctx().memory_mut(|m| m.request_focus(field_id));
            }
            return b;
        }
        if open && !focused && text.is_empty() && ui.input(|i| i.pointer.any_click()) {
            ui.ctx().data_mut(|d| d.insert_temp(open_id, false));
        }
    }
    let reserve = if room < 770.0 { 218.0 } else { 490.0 };
    let width = (room - reserve).clamp(100.0, 600.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 48.0), egui::Sense::hover());
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique(SEARCH_RECT), Some(rect)));
    let mut search = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    // Room for the clear X at the end while there is text (card 181 mockup F5).
    let clear_room = if text.is_empty() { 0.0 } else { starbase_design::ui::SEARCH_CLEAR + house::S };
    let surface = if theme::photo_dark() { theme::menu_hover() } else { theme::drive_surface() };
    let input = egui::Frame::NONE.fill(surface).corner_radius(24).inner_margin(egui::Margin::symmetric(16, 12)).show(&mut search, |ui| {
        // The bar fills its slot whatever is inside (the X comes and goes): one width, both edges fixed.
        ui.set_min_width(ui.available_width());
        if let Some(img) = crate::icons::icon("search") {
            ui.add(img.fit_to_exact_size(vec2(20.0, 20.0)));
        }
        ui.add_space(house::S);
        let mut words = starbase_design::half_written::Search(text);
        let field = house::field(&mut words, house::SEARCH_TEXT)
            .id(field_id)
            .hint_text(RichText::new(hint).size(house::SEARCH_TEXT))
            .frame(egui::Frame::NONE)
            .margin(vec2(0.0, 0.0))
            .min_size(vec2(0.0, 24.0))
            // What is left of the bar after the icon (and the X): the bar keeps one width with or without text.
            .desired_width((ui.available_width() - clear_room).max(40.0));
        let input = ui.add(field);
        house::target(ui.ctx(), target, input.rect);
        if let Some(x) = starbase_design::ui::search_clear(ui, theme::look(), text) {
            house::target(ui.ctx(), &format!("{target}:clear"), x.rect);
        }
        input
    });
    house::target(ui.ctx(), "workspace:search", rect);
    starbase_design::topbar::mark(ui.ctx(), "search", rect);
    if target == "photo-search" {
        house::target(ui.ctx(), target, rect);
    }
    input.inner
}

/// Desktop only: Photos' way back to Drive (the web build returns with the Drive logo).
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn switch(ui: &mut Ui, label: &str, target: &str, enabled: bool) -> bool {
    let button = ui.add_enabled_ui(enabled, |ui| ui.add_sized(vec2(126.0, house::BUTTON_HEIGHT), house::quiet_with(None, label, false))).inner;
    house::target(ui.ctx(), target, button.rect);
    button.clicked()
}

#[cfg(test)]
mod card181_search_edge_tests {
    /// Row 13: at 1280 and 960 the search box starts where the content panel starts.
    #[test]
    fn search_starts_at_the_panel_edge() {
        for w in [1280.0, 960.0] {
            assert_eq!(super::panel_edge(w), Some(crate::foldertree::left_width(w)), "at {w}");
        }
        assert_eq!(super::panel_edge(crate::foldertree::DRAWER_BELOW - 1.0), None, "narrow: no side column");
    }
}

/// Card 213: whatever an app draws as its logo and buttons, the shared bar puts the search box
/// and the account picture in the same place (Kanban's logo and Drive's differ on desktop).
#[cfg(test)]
mod card213_app_bar_tests {
    use egui::{Rect, vec2};

    /// (search box, picture) rects for an app whose left part is `left` wide and that has
    /// `buttons` extra buttons beside the picture.
    fn bar(width: f32, left: f32, buttons: usize, search: bool) -> (Option<Rect>, Rect) {
        let mut text = String::new();
        let mut picture = Rect::NOTHING;
        let mut shown = None;
        let mut h = egui_kittest::Harness::builder().with_size(vec2(width, super::super::TOP)).build_ui(|ui| {
            shown = Some(super::app_bar(
                ui,
                &mut text,
                "test",
                |_, ui| {
                    ui.allocate_exact_size(vec2(left, 36.0), egui::Sense::hover());
                },
                |text, ui| {
                    if search {
                        super::search(ui, text, "t_search", "Search", "t:search");
                    }
                },
                |_, ui| {
                    picture = ui.allocate_exact_size(vec2(40.0, 40.0), egui::Sense::hover()).0;
                    for _ in 0..buttons {
                        ui.allocate_exact_size(vec2(90.0, 36.0), egui::Sense::hover());
                    }
                },
            ));
        });
        h.run_steps(3);
        drop(h);
        (shown.expect("drawn").search, picture)
    }

    #[test]
    fn search_and_picture_stay_put_across_apps() {
        for w in [1280.0, 960.0] {
            let (drive_search, drive_pic) = bar(w, 180.0, 0, true);
            let (kanban_search, kanban_pic) = bar(w, 140.0, 1, true);
            assert_eq!(drive_search.expect("search"), kanban_search.expect("search"), "at {w}: same search box");
            assert_eq!(drive_pic, kanban_pic, "at {w}: same picture");
            assert_eq!(drive_search.map(|r| r.min.x), super::panel_edge(w), "at {w}: box at the panel edge");
        }
        let (none, _) = bar(1280.0, 140.0, 0, false);
        assert!(none.is_none(), "no stale search box when the app draws none");
    }
}
