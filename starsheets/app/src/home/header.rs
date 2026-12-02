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

/// The apps behind the "other apps" button (four rounded squares), in the order shown.
#[cfg(target_arch = "wasm32")]
pub(super) const OTHER_APPS: [Workspace; 5] = [Workspace::Sheets, Workspace::Docs, Workspace::Slides, Workspace::Kanban, Workspace::Notes];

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

    fn logo(self, size: f32) -> Option<egui::Image<'static>> {
        match self {
            Self::Drive => crate::icons::drive_logo(size),
            Self::Photos => crate::icons::photos_logo(size),
            Self::Sheets => crate::icons::app_logo("sheets", size),
            Self::Docs => crate::icons::app_logo("docs", size),
            Self::Slides => crate::icons::app_logo("slides", size),
            Self::Kanban => crate::icons::kanban_logo(size),
            Self::Notes => crate::icons::notes_logo(size),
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

    /// The Drive file type a file-type page lists (Sheets, Docs, Slides), as in the Type chip.
    pub(super) fn kind(self) -> Option<&'static str> {
        match self {
            Self::Sheets => Some("sheet"),
            Self::Docs => Some("doc"),
            Self::Slides => Some("slides"),
            _ => None,
        }
    }

    /// The app whose file-type page lists `kind`.
    pub(super) fn of_slug(slug: &str) -> Option<Self> {
        [Self::Drive, Self::Photos, Self::Sheets, Self::Docs, Self::Slides, Self::Kanban, Self::Notes].into_iter().find(|w| w.slug() == slug)
    }

    pub(super) fn of_kind(kind: &str) -> Option<Self> {
        [Self::Sheets, Self::Docs, Self::Slides].into_iter().find(|w| w.kind() == Some(kind))
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    /// Whether this server makes presentations (the Slides icon shows only then); set by the home screen.
    static SLIDES: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    /// Whether the other-apps panel was open in the last frame (for the test hook).
    static APPS_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Esc closed the apps panel: focus goes back to its button on the next pass.
    static REFOCUS_APPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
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

/// The approved Deep Space palette (design guide, shared token package): light or dark look.
#[cfg(target_arch = "wasm32")]
fn palette() -> &'static starbase_design::deep_space::Palette {
    if theme::photo_dark() { &starbase_design::deep_space::DARK } else { &starbase_design::deep_space::LIGHT }
}

/// The Deep Space accent (#25338F light, #AEB8FF dark), from the token package.
#[cfg(target_arch = "wasm32")]
fn accent() -> egui::Color32 {
    let [r, g, b] = starbase_design::parts(palette().accent);
    egui::Color32::from_rgb(r, g, b)
}

/// The Deep Space focus ring colour.
#[cfg(target_arch = "wasm32")]
fn focus() -> egui::Color32 {
    let [r, g, b] = starbase_design::parts(palette().focus);
    egui::Color32::from_rgb(r, g, b)
}

/// Top-bar sizes from the design guide's Comfortable grid: every app button shares one box,
/// logos at the guide's logo size, the guide's gap between them.
#[cfg(target_arch = "wasm32")]
const GRID: starbase_design::grid::Grid = starbase_design::grid::COMFORTABLE;
#[cfg(target_arch = "wasm32")]
const BOX: f32 = GRID.new_h;
#[cfg(target_arch = "wasm32")]
const RADIUS: u8 = starbase_design::guide::radius::MEDIUM;

/// One square app button of the top bar: hover and keyboard-focus tint, then the caller paints inside.
#[cfg(target_arch = "wasm32")]
fn app_button(ui: &mut Ui, id: &str, label: &str, size: f32, enabled: bool) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let response = ui.interact(rect, egui::Id::unique(("app_button", id)), sense).on_hover_text(label);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, RADIUS, theme::menu_hover());
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect, RADIUS, egui::Stroke::new(2.0, focus()), egui::StrokeKind::Inside);
        // For the test hook: which app button has keyboard focus.
        house::target(ui.ctx(), &format!("focused:{id}"), rect);
    }
    response
}

/// The "other apps" mark: four rounded squares outlined in the accent colour.
#[cfg(target_arch = "wasm32")]
fn paint_apps_mark(painter: &egui::Painter, centre: egui::Pos2) {
    // Fills the guide's icon size (20 px): two 8 px squares and a 4 px gap each way.
    let gap = starbase_design::guide::space::XS;
    let side = (GRID.icon - gap) / 2.0;
    let stroke = egui::Stroke::new(2.0, accent());
    for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let c = centre + vec2(dx * (side + gap) / 2.0, dy * (side + gap) / 2.0);
        painter.rect_stroke(
            egui::Rect::from_center_size(c, vec2(side, side)),
            starbase_design::guide::radius::SMALL / 2,
            stroke,
            egui::StrokeKind::Middle,
        );
    }
}

/// The top bar's app selector (James's design, card 68): Drive and Photos always showing as their
/// logos, then the "other apps" button (four rounded squares) whose panel shows the other apps as
/// icons only, then the current app's title. Returns the app picked.
#[cfg(target_arch = "wasm32")]
pub(super) fn workspace(ui: &mut Ui, current: Workspace, photos: bool, enabled: bool) -> Option<Workspace> {
    let compact = ui.available_width() < 740.0;
    let (rect, _) = ui.allocate_exact_size(vec2(if compact { 3.0 * BOX + 2.0 * GRID.gap } else { LEFT - 24.0 }, 48.0), egui::Sense::hover());
    let mut bar =
        ui.new_child(egui::UiBuilder::new().id_salt("workspace_title").max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    bar.spacing_mut().item_spacing.x = GRID.gap;
    let mut choice = None;
    for app in [Workspace::Drive, Workspace::Photos] {
        let available = enabled && (app != Workspace::Photos || photos);
        let button = app_button(&mut bar, app.slug(), app.name(), BOX, available);
        if let Some(logo) = app.logo(GRID.logo) {
            let logo = if available || app == current { logo } else { logo.tint(egui::Color32::from_white_alpha(110)) };
            let logo_rect = egui::Rect::from_center_size(button.rect.center(), vec2(GRID.logo, GRID.logo));
            logo.paint_at(&bar, logo_rect);
            if app == Workspace::Photos {
                house::target(ui.ctx(), "photo-logo", logo_rect);
            }
        }
        house::target(ui.ctx(), &format!("workspace:{}", app.slug()), button.rect);
        if button.clicked() {
            choice = Some(app);
        }
    }
    let more = app_button(&mut bar, "apps", "Other apps", BOX, enabled);
    paint_apps_mark(bar.painter(), more.rect.center());
    house::target(ui.ctx(), "workspace:switch", more.rect);
    house::target(ui.ctx(), "workspace:apps", more.rect);
    let mut popup = egui::Popup::menu(&more).id(egui::Id::unique("apps_panel"));
    if !enabled {
        popup = popup.open(false);
    }
    let shown = popup.show(|ui| {
        house::menu(ui, 3.0 * (GRID.logo + GRID.gap * 2.0) + 2.0 * GRID.gap);
        let slides = SLIDES.with(|c| c.get());
        let apps: Vec<Workspace> = OTHER_APPS.into_iter().filter(|a| *a != Workspace::Slides || slides).collect();
        egui::Grid::new("apps_grid").spacing(vec2(GRID.gap, GRID.gap)).show(ui, |ui| {
            for (i, app) in apps.into_iter().enumerate() {
                let cell = app_button(ui, &format!("other:{}", app.slug()), app.name(), GRID.logo + GRID.gap * 2.0, true);
                if app == current {
                    ui.painter().rect_filled(cell.rect, RADIUS, theme::drive_selection());
                }
                if let Some(logo) = app.logo(GRID.logo) {
                    logo.paint_at(ui, egui::Rect::from_center_size(cell.rect.center(), vec2(GRID.logo, GRID.logo)));
                }
                house::target(ui.ctx(), &format!("apps:{}", app.slug()), cell.rect);
                if cell.clicked() {
                    choice = Some(app);
                    ui.close();
                }
                if i % 3 == 2 {
                    ui.end_row();
                }
            }
        });
    });
    // Keyboard: a panel just opened by Enter/Space takes focus on its first icon (after every widget of this pass
    // handled its input, so the Enter that opened it does not also press the icon). Esc gives focus back
    // to the button, so Enter reopens it.
    let was_open = APPS_OPEN.with(|c| c.replace(shown.is_some()));
    let by_key = ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));
    if shown.is_some() && !was_open && by_key {
        let first = OTHER_APPS[0].slug();
        ui.ctx().memory_mut(|m| m.request_focus(egui::Id::unique(("app_button", format!("other:{first}").as_str()))));
    }
    if (was_open || shown.is_some()) && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        REFOCUS_APPS.with(|c| c.set(true));
    }
    if shown.is_none() && REFOCUS_APPS.with(|c| c.take()) {
        more.request_focus();
    }
    if let Some(shown) = &shown {
        house::target(ui.ctx(), "apps:panel", shown.response.rect);
    }
    if !compact {
        bar.add_space(house::S);
        bar.add(
            egui::Label::new(RichText::new(current.name()).size(17.0).line_height(Some(20.0)).color(theme::text()))
                .wrap_mode(egui::TextWrapMode::Extend),
        );
    }
    // Picking the app already showing does nothing, except Drive (back to My files) and Photos.
    choice.filter(|app| *app != current || matches!(app, Workspace::Drive))
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn brand(ui: &mut Ui, logo: Option<egui::Image<'static>>, name: &str, target: Option<&str>) {
    let compact = ui.available_width() < 740.0;
    let width = if compact { 52.0 } else { LEFT - 32.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(width, 48.0), egui::Sense::hover());
    let mut title =
        ui.new_child(egui::UiBuilder::new().id_salt("workspace_title").max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    if let Some(logo) = logo {
        let image = title.add(logo.fit_to_exact_size(vec2(36.0, 36.0)));
        if let Some(target) = target {
            house::target(ui.ctx(), target, image.rect);
        }
    }
    if !compact {
        title.add_space(house::S);
        title.label(RichText::new(name).size(22.0).color(theme::text()));
    }
}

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
    let mut search = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let field = house::field(text, house::SEARCH_TEXT)
        .id(field_id)
        .hint_text(RichText::new(hint).size(house::SEARCH_TEXT))
        .frame(egui::Frame::NONE)
        .margin(vec2(0.0, 0.0))
        .min_size(vec2(0.0, 24.0))
        .desired_width((width - 57.0).max(40.0));
    let surface = if theme::photo_dark() { theme::menu_hover() } else { theme::drive_surface() };
    let input = egui::Frame::NONE.fill(surface).corner_radius(24).inner_margin(egui::Margin::symmetric(16, 12)).show(&mut search, |ui| {
        if let Some(img) = crate::icons::icon("search") {
            ui.add(img.fit_to_exact_size(vec2(20.0, 20.0)));
        }
        ui.add_space(house::S);
        let input = ui.add(field);
        house::target(ui.ctx(), target, input.rect);
        input
    });
    house::target(ui.ctx(), "workspace:search", rect);
    if target == "photo-search" {
        house::target(ui.ctx(), target, rect);
    }
    input.inner
}

pub(super) fn switch(ui: &mut Ui, label: &str, target: &str, enabled: bool) -> bool {
    let button = ui.add_enabled_ui(enabled, |ui| ui.add_sized(vec2(126.0, house::BUTTON_HEIGHT), house::quiet_with(None, label, false))).inner;
    house::target(ui.ctx(), target, button.rect);
    button.clicked()
}
