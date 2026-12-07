//! The ONE Settings window (card 130, mockup card130-switcher-settings): the same size and place in
//! every app. "Settings" and a close X on top, a tab row (the account's tabs, then a thin divider and
//! the tabs for the app you are in, e.g. "This spreadsheet"), the tab's content, and Cancel / Save
//! pinned to the bottom. Drive, Sheets (and Docs/Slides, card 217) all draw it with these parts.

use super::{DIALOG_RADIUS, Look, close_button, primary_button, scrim, text_button};
use crate::current::{size, space, text};
use egui::{CornerRadius, Frame, Margin, Rect, Response, RichText, Sense, Stroke, Ui, vec2};

/// The window's width and its tallest height (it is shorter only when the browser is).
pub const SETTINGS_WIDTH: f32 = 560.0;
pub const SETTINGS_HEIGHT: f32 = 640.0;
/// Room the title row, the tab row and the footer take, so a tab knows how tall its content may be.
pub const SETTINGS_CHROME: f32 = 210.0;

/// The window's height in a browser `screen_h` px tall: [`SETTINGS_HEIGHT`], or less in a short window.
pub fn settings_height(screen_h: f32) -> f32 {
    SETTINGS_HEIGHT.min((screen_h - 160.0).max(240.0))
}

/// How tall a tab's content (its one scroll area) may be in a browser `screen_h` px tall.
pub fn settings_room(screen_h: f32) -> f32 {
    settings_height(screen_h) - SETTINGS_CHROME
}

/// What the user did in the Settings window this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SettingsAct {
    /// The X, Escape or a click on the dimmed page.
    pub close: bool,
    pub cancel: bool,
    pub save: bool,
}

/// What [`settings_window`] drew: the caller's result, the action and every part's rect for the test hook.
pub struct SettingsOut<R> {
    pub inner: R,
    pub act: SettingsAct,
    pub rect: Rect,
    /// ("settings:window" | "settings:close" | "settings:cancel" | "settings:save", rect).
    pub targets: Vec<(String, Rect)>,
}

/// The Settings window. `id` keeps it in one place across apps (use "starbase_settings" everywhere);
/// `body` draws the tab row ([`settings_tabs`]) and the tab's content; the body is padded so the
/// window is always [`settings_height`] tall, and Cancel / Save sit at the bottom. `save_enabled`
/// greys Save out (nothing to save yet).
pub fn settings_window<R>(ctx: &egui::Context, look: &Look, id: &str, save_enabled: bool, body: impl FnOnce(&mut Ui) -> R) -> SettingsOut<R> {
    let screen = ctx.content_rect();
    let height = settings_height(screen.height());
    let frame = Frame::new()
        .fill(look.dialog)
        .inner_margin(Margin::same(space::XL as i8))
        .corner_radius(CornerRadius::same(DIALOG_RADIUS))
        .shadow(super::shadow_of(crate::deep_space::shadow::DIALOG));
    let mut act = SettingsAct::default();
    let mut targets = Vec::new();
    let shown = egui::Modal::new(egui::Id::unique(("starbase_settings", id))).frame(frame).backdrop_color(scrim()).show(ctx, |ui| {
        ui.set_width(SETTINGS_WIDTH - 2.0 * space::XL);
        let top = ui.min_rect().top();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Settings").size(text::TITLE).color(look.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let x = close_button(ui, look, "Close settings");
                targets.push(("settings:close".to_string(), x.rect));
                act.close |= x.clicked();
            });
        });
        ui.add_space(space::S);
        // The body gets EXACTLY the room between the tab row's top and the footer, whatever it draws:
        // the window is the same height in every app and on every tab (a taller body is clipped; its
        // tab scrolls its own content, see `settings_room`).
        let footer_h = space::XL + size::BUTTON_HEIGHT;
        let want = height - 2.0 * space::XL - footer_h;
        let body_h = (want - (ui.min_rect().bottom() - top)).max(0.0);
        let body_rect = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), body_h));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body_rect));
        child.set_clip_rect(body_rect.intersect(ui.clip_rect()));
        let inner = body(&mut child);
        ui.advance_cursor_after_rect(body_rect);
        let line_y = ui.min_rect().bottom() + space::S;
        let r = ui.min_rect();
        ui.painter().hline((r.left() - space::XL)..=(r.right() + space::XL), line_y, Stroke::new(1.0, look.edge));
        let buttons =
            super::footer(
                ui,
                &["Cancel", "Save"],
                |i, l| if i == 0 { (text_button(look, l), true) } else { (primary_button(look, l), save_enabled) },
            );
        if let [cancel, save] = &buttons[..] {
            targets.push(("settings:cancel".to_string(), cancel.rect));
            targets.push(("settings:save".to_string(), save.rect));
            act.cancel = cancel.clicked();
            act.save = save.clicked();
        }
        inner
    });
    if shown.should_close() {
        act.close = true;
    }
    let rect = shown.response.rect;
    targets.push(("settings:window".to_string(), rect));
    SettingsOut { inner: shown.inner, act, rect, targets }
}

/// The Settings tab row: `tabs` (the account's: Appearance, Photos, Folders, Backups), then a thin
/// divider and `app_tabs` (the app you are in, e.g. "This spreadsheet"). `current` counts across both
/// lists. The chosen tab is accent-coloured with a 3 px bar under it; a 1 px line runs under the row.
/// Returns the clicked tab's index when it changed, and pushes "settings:tab:<label>" targets.
pub fn settings_tabs(ui: &mut Ui, look: &Look, current: usize, tabs: &[&str], app_tabs: &[&str], targets: &mut Vec<(String, Rect)>) -> Option<usize> {
    let mut picked = None;
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (i, label) in tabs.iter().chain(app_tabs.iter()).enumerate() {
            if i == tabs.len() && !app_tabs.is_empty() && !tabs.is_empty() {
                let (d, _) = ui.allocate_exact_size(vec2(1.0 + 2.0 * space::S, size::BUTTON_HEIGHT), Sense::hover());
                ui.painter().vline(d.center().x, d.y_range().shrink(4.0), Stroke::new(1.0, look.edge));
            }
            let on = i == current;
            let colour = if on { look.accent } else { look.dim };
            let font = egui::FontId::proportional(text::BODY);
            let galley = ui.painter().layout_no_wrap(label.to_string(), font, colour);
            let w = galley.size().x + 2.0 * space::M;
            let (rect, r): (Rect, Response) = ui.allocate_exact_size(vec2(w, size::BUTTON_HEIGHT + space::XS), Sense::click());
            let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, *label));
            if r.hovered() && !on {
                ui.painter().rect_filled(rect.shrink2(vec2(0.0, 2.0)), 6.0, look.hover);
            }
            ui.painter().galley(rect.center() - galley.size() / 2.0, galley, colour);
            if on {
                let bar = Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - 3.0), rect.max);
                ui.painter().rect_filled(bar, 2.0, look.accent);
            }
            targets.push((format!("settings:tab:{label}"), rect));
            if r.clicked() && !on {
                picked = Some(i);
            }
        }
    });
    let r = row.response.rect;
    ui.painter().hline((r.left() - space::XL)..=(r.right().max(ui.max_rect().right()) + space::XL), r.bottom(), Stroke::new(1.0, look.edge));
    ui.add_space(space::L);
    picked
}

/// The app's own Settings tabs (e.g. "This spreadsheet"), set by the app every frame it has them, so the
/// account's tab row shows them too after the divider. Cleared at the start of every frame by [`settings_app_tabs`]'s
/// reader keeping only this frame's value.
pub fn set_settings_app_tabs(ctx: &egui::Context, tabs: &[&str]) {
    let v: Vec<String> = tabs.iter().map(|t| t.to_string()).collect();
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("starbase_settings_app_tabs"), (frame, v)));
}

/// The app tabs set this frame or the one before (an app that stopped setting them loses them).
pub fn settings_app_tabs(ctx: &egui::Context) -> Vec<String> {
    let now = ctx.cumulative_frame_nr();
    ctx.data(|d| d.get_temp::<(u64, Vec<String>)>(egui::Id::unique("starbase_settings_app_tabs")))
        .filter(|(f, _)| now.saturating_sub(*f) <= 1)
        .map(|(_, v)| v)
        .unwrap_or_default()
}

/// Asks whichever part owns tab `label` to show the Settings window on it (the account's part owns
/// Appearance/Photos/Folders/Backups, the app owns its own tabs): the window is handed over in place.
pub fn request_settings_tab(ctx: &egui::Context, label: &str) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("starbase_settings_request"), label.to_string()));
}

/// Takes a pending [`request_settings_tab`] when it names one of `labels`.
pub fn take_settings_request(ctx: &egui::Context, labels: &[&str]) -> Option<String> {
    let id = egui::Id::unique("starbase_settings_request");
    let want = ctx.data(|d| d.get_temp::<String>(id)).filter(|l| labels.contains(&l.as_str()))?;
    ctx.data_mut(|d| d.remove::<String>(id));
    Some(want)
}

/// The music bar's colours (card 130): it follows the app's look, light or dark (Photos is always dark).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MusicBarColours {
    pub fill: egui::Color32,
    pub text: egui::Color32,
    pub dim: egui::Color32,
    /// The sliders' rail and their filled part.
    pub rail: egui::Color32,
    pub played: egui::Color32,
    /// The square under the note when a song has no cover picture.
    pub cover: egui::Color32,
}

/// [`MusicBarColours`] from the shared design tokens for light or dark.
pub fn music_bar_colours(dark: bool) -> MusicBarColours {
    let p = crate::deep_space::palette(dark);
    let c = super::rgb;
    MusicBarColours { fill: c(p.chrome), text: c(p.text), dim: c(p.muted), rail: c(p.line), played: c(p.text), cover: c(p.accent) }
}

#[cfg(test)]
mod tests {
    /// The window is one size everywhere: 640 tall in a tall browser, shorter only in a short one,
    /// and a tab's content always gets the room left under the title, tabs and footer.
    #[test]
    fn settings_window_is_one_size() {
        assert_eq!(super::settings_height(1000.0), super::SETTINGS_HEIGHT);
        assert_eq!(super::settings_height(600.0), 440.0);
        assert_eq!(super::settings_height(100.0), 240.0);
        assert_eq!(super::settings_room(1000.0), super::SETTINGS_HEIGHT - super::SETTINGS_CHROME);
    }

    /// The music bar follows the look: light and dark differ, text stands out from the fill.
    #[test]
    fn music_bar_follows_the_look() {
        let (l, d) = (super::music_bar_colours(false), super::music_bar_colours(true));
        assert_ne!(l.fill, d.fill);
        assert_ne!(l.text, l.fill);
        assert_ne!(d.text, d.fill);
    }

    /// Clicking a tab picks it, across the account tabs and the app's own tabs (after the divider).
    #[test]
    fn settings_tabs_pick_across_both_lists() {
        let ctx = egui::Context::default();
        let look = super::Look::LIGHT;
        let mut targets = Vec::new();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let _ = super::settings_tabs(ui, &look, 4, &["Appearance", "Photos", "Folders", "Backups"], &["This spreadsheet"], &mut targets);
        });
        out.textures_delta.clear();
        let names: Vec<_> = targets.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            ["settings:tab:Appearance", "settings:tab:Photos", "settings:tab:Folders", "settings:tab:Backups", "settings:tab:This spreadsheet"]
        );
        // the app tab sits after the divider, so there is a gap before it
        assert!(targets[4].1.left() > targets[3].1.right());
    }

    /// A tab request reaches only the part that owns that tab, once.
    #[test]
    fn a_tab_request_is_taken_once_by_its_owner() {
        let ctx = egui::Context::default();
        super::request_settings_tab(&ctx, "This spreadsheet");
        assert_eq!(super::take_settings_request(&ctx, &["Appearance"]), None);
        assert_eq!(super::take_settings_request(&ctx, &["This spreadsheet"]).as_deref(), Some("This spreadsheet"));
        assert_eq!(super::take_settings_request(&ctx, &["This spreadsheet"]), None);
    }
}
