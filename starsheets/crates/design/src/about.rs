//! Card 540: the one "About Starbase" window. The row under the user icon and Help › About Starbase
//! open it in every app, in place; no app has an About of its own, and an engine's is never shown
//! (each app calls [`take_over`] when its engine wants to open one).
//!
//! The version is this workspace's (starsheets/Cargo.toml), so it is the suite's and not an engine's.
//! Test-hook names: `about:github`, `about:licences`, `about:close`.

use egui::{Context, Label, Rect, Response, RichText, Sense, Stroke, Ui};

use crate::current::{space, text};
use crate::ui::Look;

/// The window's title, and the words of every menu row that opens it.
pub const TITLE: &str = "About Starbase";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The public source page (the workspace's `repository`).
pub const GITHUB: &str = env!("CARGO_PKG_REPOSITORY");
/// The notices of everything Starbase is built with, on our own server beside Drive's page
/// (made by starsheets/scripts/make-licences.py).
pub const LICENCES_PAGE: &str = "licences.html";

const WIDTH: f32 = 300.0;

fn open_id() -> egui::Id {
    egui::Id::unique("starbase_about_open")
}

/// Opens the window; [`ui`] draws it.
pub fn open(ctx: &Context) {
    ctx.data_mut(|d| d.insert_temp(open_id(), true));
    ctx.request_repaint();
}

/// While it is open the app's own keys wait, as for any other window over the page.
pub fn is_open(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp(open_id())).unwrap_or(false)
}

fn close(ctx: &Context) {
    ctx.data_mut(|d| d.remove::<bool>(open_id()));
}

/// An engine opened its own About and the app has just taken that away: ours instead. The pass is drawn
/// again, so the engine's window isn't seen for a frame either.
pub fn take_over(ctx: &Context) {
    open(ctx);
    ctx.request_discard("the engine's About gives way to ours");
}

/// Where "Open-source licences" goes. `root` leads from the app's page to Drive's (`""` or `"../"`);
/// the desktop programs have no server and show the notice on GitHub.
fn licences_address(root: &str) -> String {
    if cfg!(any(target_arch = "wasm32", test)) { format!("{root}{LICENCES_PAGE}") } else { format!("{GITHUB}/blob/main/NOTICE") }
}

/// Text that opens an address in a new tab: a link for the mouse, the keyboard (Tab, Enter) and a
/// screen reader.
fn link(ui: &mut Ui, look: &Look, label: &str, size: f32, address: &str) -> Response {
    let r = ui.add(Label::new(RichText::new(label).size(size).color(look.accent)).sense(Sense::click()));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, ui.is_enabled(), format!("{label} (opens in a new tab)")));
    if r.hovered() || r.has_focus() {
        ui.painter().hline(r.rect.x_range(), r.rect.bottom(), Stroke::new(1.0, look.accent));
    }
    if r.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(address));
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Draws the window when it is open. Every app calls it once a frame, after its header. Returns what
/// was drawn where, for the test hooks.
pub fn ui(ctx: &Context, look: &Look, root: &str) -> Vec<(String, Rect)> {
    if !is_open(ctx) {
        return Vec::new();
    }
    let frame = egui::Frame::new()
        .fill(look.dialog)
        .inner_margin(egui::Margin::same(space::XL as i8))
        .corner_radius(egui::CornerRadius::same(crate::ui::DIALOG_RADIUS))
        .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 24, spread: 0, color: egui::Color32::from_black_alpha(60) });
    // The window and its margins, with room beside it on a phone.
    let width = WIDTH.min(ctx.content_rect().width() - 4.0 * space::XL);
    let shown = egui::Modal::new(egui::Id::unique("starbase_about")).frame(frame).backdrop_color(crate::ui::scrim()).show(ctx, |ui| {
        ui.set_width(width);
        ui.style_mut().override_font_id = Some(crate::header::font(ui.ctx(), text::BODY));
        ui.label(RichText::new(TITLE).size(text::TITLE).color(look.text));
        ui.add_space(space::S);
        ui.label(RichText::new(format!("Version {VERSION}")).size(text::BODY).color(look.dim));
        ui.add_space(space::L);
        let github = link(ui, look, "Starbase on GitHub", text::BODY, GITHUB);
        ui.add_space(space::S);
        let licences = link(ui, look, "Open-source licences", text::NOTE, &licences_address(root));
        let close = crate::ui::dialog_footer(ui, look, &["Close"], true).remove(0);
        // The keyboard stays in the window: without this the page behind it would get what is typed.
        if ui.ctx().memory(|m| m.focused().is_none()) {
            close.request_focus();
        }
        (github.rect, licences.rect, close)
    });
    let (github, licences, button) = &shown.inner;
    let targets = [("github", *github), ("licences", *licences), ("close", button.rect), ("window", shown.response.rect)];
    if button.clicked() || shown.should_close() {
        close(ctx);
        // The Esc that closed it does nothing else.
        ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        ctx.request_repaint();
    }
    targets.into_iter().map(|(n, r)| (format!("about:{n}"), r)).collect()
}

#[cfg(test)]
#[path = "about_tests.rs"]
mod tests;
