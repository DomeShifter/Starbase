//! Shared positions for workspace titles, search, account and the return control.

use egui::{RichText, Ui, vec2};

use super::LEFT;
use crate::{house, theme};

#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Workspace {
    Drive,
    Photos,
    Kanban,
    Notes,
}

#[cfg(target_arch = "wasm32")]
impl Workspace {
    fn name(self) -> &'static str {
        match self {
            Self::Drive => "Drive",
            Self::Photos => "Photos",
            Self::Kanban => "Kanban",
            Self::Notes => "Notes",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Drive => "Starbase Drive",
            Self::Photos => "Photos",
            Self::Kanban => "Starbase Kanban",
            Self::Notes => "Starbase Notes",
        }
    }

    fn logo(self, size: f32) -> Option<egui::Image<'static>> {
        match self {
            Self::Drive => crate::icons::drive_logo(size),
            Self::Photos => crate::icons::photos_logo(size),
            Self::Kanban => crate::icons::kanban_logo(size),
            Self::Notes => crate::icons::notes_logo(size),
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Self::Drive => "drive",
            Self::Photos => "photos",
            Self::Kanban => "kanban",
            Self::Notes => "notes",
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) fn workspace(ui: &mut Ui, current: Workspace, photos: bool, enabled: bool) -> Option<Workspace> {
    let compact = ui.available_width() < 740.0;
    let (rect, _) = ui.allocate_exact_size(vec2(if compact { 78.0 } else { LEFT - 24.0 }, 48.0), egui::Sense::hover());
    let mut title =
        ui.new_child(egui::UiBuilder::new().id_salt("workspace_title").max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let (button, _) = title.allocate_exact_size(vec2(66.0, 44.0), egui::Sense::hover());
    let response = title.interact(button, egui::Id::unique("workspace_switcher").with(current.slug()), egui::Sense::click());
    let response = response.on_hover_text("Switch app");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, "Switch app"));
    let painter = title.painter();
    painter.rect_filled(button, 10, if response.hovered() { theme::menu_hover() } else { theme::drive_surface() });
    if let Some(logo) = current.logo(36.0) {
        let logo_rect = egui::Rect::from_center_size(button.left_center() + vec2(23.0, 0.0), vec2(36.0, 36.0));
        logo.paint_at(&title, logo_rect);
        if current == Workspace::Photos {
            house::target(ui.ctx(), "photo-logo", logo_rect);
        }
        if current == Workspace::Kanban {
            house::target(ui.ctx(), "kanban-logo", logo_rect);
        }
        if current == Workspace::Notes {
            house::target(ui.ctx(), "notes-logo", logo_rect);
        }
    }
    if let Some(arrow) = crate::icons::icon("expand_more") {
        let arrow_rect = egui::Rect::from_center_size(button.right_center() - vec2(14.0, 0.0), vec2(18.0, 18.0));
        arrow.paint_at(&title, arrow_rect);
        house::target(ui.ctx(), "workspace:arrow", arrow_rect);
    }
    house::target(ui.ctx(), "workspace:switch", button);
    let mut choice = None;
    let mut popup = egui::Popup::menu(&response);
    if !enabled {
        popup = popup.open(false);
    }
    popup.show(|ui| {
        house::menu(ui, 180.0);
        for app in [Workspace::Drive, Workspace::Photos, Workspace::Kanban, Workspace::Notes] {
            let available = app != current && (app != Workspace::Photos || photos);
            let text = RichText::new(app.name()).size(house::BODY);
            let mut item = egui::Button::new(text);
            if let Some(icon) = app.logo(20.0) {
                item = egui::Button::image_and_text(icon.fit_to_exact_size(vec2(20.0, 20.0)), RichText::new(app.name()).size(house::BODY));
            }
            let row = ui.add_enabled(available, item.min_size(vec2(ui.available_width(), 32.0)).selected(app == current));
            house::target(ui.ctx(), &format!("workspace:{}", app.slug()), row.rect);
            if row.clicked() {
                choice = Some(app);
                ui.close();
            }
        }
    });
    if !compact {
        title.add_space(house::S);
        title.label(RichText::new(current.title()).size(20.0).color(theme::text()));
    }
    choice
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

/// The common "+ New" button of Drive and Photos: it sits in the top bar where the search bar used
/// to start, only as wide as its icon and word need, with the search bar to its right. The house's
/// raised button with a light blue tint ("Compose" blue), or the selection tint in the dark theme.
/// The caller hangs its own menu on the returned response.
pub(super) fn new_button(ui: &mut Ui, target: &str) -> egui::Response {
    let label = RichText::new("New").size(15.0).color(theme::text());
    let button = match crate::icons::icon("add") {
        Some(img) => egui::Button::image_and_text(img.fit_to_exact_size(vec2(24.0, 24.0)), label),
        None => egui::Button::new(label),
    };
    let new = egui::Frame::NONE
        .corner_radius(16)
        .shadow(egui::epaint::Shadow { offset: [0, 1], blur: 4, spread: 0, color: egui::Color32::from_black_alpha(36) })
        .show(ui, |ui| {
            ui.spacing_mut().button_padding = vec2(house::L, house::S);
            ui.add(
                button
                    .fill(if theme::photo_dark() { theme::drive_selection() } else { theme::ON })
                    .corner_radius(16)
                    .min_size(vec2(0.0, NEW_HEIGHT))
                    .stroke(egui::Stroke::NONE),
            )
        })
        .inner;
    house::target(ui.ctx(), target, new.rect);
    ui.add_space(house::M);
    new
}

/// Height of the "+ New" button: a little under the 48 px search bar beside it.
pub(super) const NEW_HEIGHT: f32 = 44.0;

pub(super) fn search(ui: &mut Ui, text: &mut String, id: &'static str, hint: &str, target: &str) {
    let room = ui.available_width();
    let reserve = if room < 770.0 { 218.0 } else { 490.0 };
    let width = (room - reserve).clamp(100.0, 600.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 48.0), egui::Sense::hover());
    let mut search = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let field = house::field(text, house::SEARCH_TEXT)
        .id(egui::Id::unique(id))
        .hint_text(RichText::new(hint).size(house::SEARCH_TEXT))
        .frame(egui::Frame::NONE)
        .margin(vec2(0.0, 0.0))
        .min_size(vec2(0.0, 24.0))
        .desired_width((width - 57.0).max(40.0));
    let surface = if theme::photo_dark() { theme::menu_hover() } else { theme::drive_surface() };
    egui::Frame::NONE.fill(surface).corner_radius(24).inner_margin(egui::Margin::symmetric(16, 12)).show(&mut search, |ui| {
        if let Some(img) = crate::icons::icon("search") {
            ui.add(img.fit_to_exact_size(vec2(20.0, 20.0)));
        }
        ui.add_space(house::S);
        let input = ui.add(field);
        house::target(ui.ctx(), target, input.rect);
    });
    house::target(ui.ctx(), "workspace:search", rect);
    if target == "photo-search" {
        house::target(ui.ctx(), target, rect);
    }
}

pub(super) fn switch(ui: &mut Ui, label: &str, target: &str, enabled: bool) -> bool {
    let button = ui.add_enabled_ui(enabled, |ui| ui.add_sized(vec2(126.0, 34.0), house::quiet_with(None, label, false))).inner;
    house::target(ui.ctx(), target, button.rect);
    button.clicked()
}
