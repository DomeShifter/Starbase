//! Card 702: the top of the window for a server's first account. A data folder that isn't connected
//! looks like a new server, and an account made then would start a second, empty one. A file of its
//! own, declared in main.rs, so its tests run on the build box too (`account/mod.rs` is for the browser only).

use egui::{RichText, Ui};

use crate::{house, theme};

pub(crate) const ASK: &str = "Did this server have accounts before?";

/// `had`: the server knows that it had accounts (`had_accounts` in /api/info).
pub(crate) fn ui(ui: &mut Ui, had: bool) {
    if had {
        ui.label(RichText::new("This server had accounts before").size(house::BODY).strong().color(theme::text()));
        for line in [
            "Their list, users.json in the folder .starsheets of the data folder (/data), is missing or damaged. Don't make an account yet: that would start a new list.",
            "Stop Starbase and keep a copy of .starsheets. If your files were copied or moved here, copy .starsheets again from the old place. If not, put users.json back from a backup. Then start Starbase again.",
        ] {
            ui.label(RichText::new(line).size(house::NOTE).color(theme::text()));
        }
        return;
    }
    house::note(ui, "This server has no accounts yet. Make yours: you'll be its owner and can add other people afterwards.");
    let id = egui::Id::unique("setup-had-accounts");
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let r = ui.link(RichText::new(ASK).size(house::NOTE)).on_hover_cursor(egui::CursorIcon::Default);
    house::target(ui.ctx(), "setup:had-accounts", r.rect);
    if r.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    if open {
        house::note(
            ui,
            "Then don't make an account here. The folder with your files is probably not connected, or its hidden folder .starsheets wasn't copied along. Stop Starbase, check the folder before :/data in your Docker settings (-v or volumes), and start it again.",
        );
    }
}

/// The title, the margins and the button's row of the window: what the form can't have of its height.
const AROUND: f32 = 156.0;

/// The form under the window's title. On a low screen it scrolls, so the title, what went wrong (`said`)
/// and "Create account" stay in view.
pub(crate) fn form<R>(ui: &mut Ui, said: &[&str], body: impl FnOnce(&mut Ui) -> R) -> R {
    let font = egui::FontId::proportional(house::NOTE);
    let line =
        |l: &&str| ui.painter().layout(l.to_string(), font.clone(), theme::text(), ui.available_width()).size().y + ui.spacing().item_spacing.y;
    let room = (ui.ctx().content_rect().height() - AROUND - said.iter().map(line).sum::<f32>()).max(120.0);
    starbase_design::ui::dialog_scroll(ui, starbase_design::ui::window_scroll("setup-form", room), body).inner
}

/// A field reached with Tab scrolls into view.
pub(crate) fn in_view(r: egui::Response) -> egui::Response {
    if r.gained_focus() {
        r.scroll_to_me(None);
    }
    r
}

#[cfg(test)]
#[path = "had_accounts_tests.rs"]
mod tests;
