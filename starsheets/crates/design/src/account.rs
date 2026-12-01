//! Card "One shared app header": the account button (your picture or letter, top right of every
//! app) and its menu head. Moved here from Sheets' `account.rs` and the copies in Docs' `share.rs`
//! and Slides' `shell.rs`, so every app draws the same circle in the same place.
//!
//! The app gives only data ([`Me`]) and its own menu rows (a closure); the crate draws the button,
//! the popup, the big picture with the optional pencil, "Hi, name!" and the username.
//!
//! Test-hook names: `bar:account` (= `account:avatar`), `account:avatar-edit`.

use egui::{Align2, Color32, FontId, Rect, RichText, Sense, Stroke, Ui, vec2};

use crate::ui::Look;

/// Who is signed in, as the app knows it.
#[derive(Clone, Default)]
pub struct Me<'a> {
    pub name: &'a str,
    pub username: &'a str,
    /// `#rrggbb`.
    pub colour: &'a str,
    /// The uploaded picture, when the app has loaded it; else the letter on the colour.
    pub picture: Option<egui::TextureHandle>,
    /// Shows the pencil on the big picture (the app has a picture editor).
    pub can_edit_picture: bool,
}

/// What the account button did this frame.
#[derive(Default, Clone, Copy)]
pub struct Out {
    pub rect: Option<Rect>,
    /// The pencil on the big picture was clicked.
    pub edit_picture: bool,
    /// Right-click on the button (Sheets opens Settings).
    pub secondary: bool,
}

/// The button's size (same as Share and the search box).
pub const SIZE: f32 = crate::topbar::ACCOUNT;
/// The big picture in the menu.
pub const BIG: f32 = 64.0;

/// `#rrggbb` → colour; grey when it can't be read.
pub fn parse_colour(hex: &str) -> Color32 {
    Color32::from_hex(hex.trim()).unwrap_or(Color32::from_rgb(0x5F, 0x63, 0x68))
}

/// The capital first letter (or digit) of a name; `?` when it has none.
pub fn letter(name: &str) -> String {
    name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into())
}

/// A round avatar: the picture when given, else the first letter of `name` on `colour`.
pub fn avatar(ui: &mut Ui, name: &str, colour: &str, picture: Option<&egui::TextureHandle>, size: f32) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    paint_avatar(ui, rect, name, colour, picture);
    r
}

/// Paints an avatar into `rect` (for lists that place it themselves).
pub fn paint_avatar(ui: &Ui, rect: Rect, name: &str, colour: &str, picture: Option<&egui::TextureHandle>) {
    let size = rect.width();
    if let Some(tex) = picture {
        egui::Image::new(egui::load::SizedTexture::new(tex.id(), rect.size()))
            .corner_radius(egui::CornerRadius::same((size / 2.0).round() as u8))
            .paint_at(ui, rect);
        return;
    }
    let p = ui.painter();
    p.circle_filled(rect.center(), size / 2.0, parse_colour(colour));
    p.text(rect.center(), Align2::CENTER_CENTER, letter(name), FontId::proportional(size * 0.5), Color32::WHITE);
}

/// The account menu's popup id (the test hooks open it and report whether it is open).
pub fn menu_id() -> egui::Id {
    egui::Id::unique("starbase_account_menu")
}

/// The round pencil on the bottom right of the big picture. True when clicked.
fn edit_button(ui: &Ui, look: &Look, icon: Rect, out: &mut Vec<(String, Rect)>) -> bool {
    let centre = icon.right_bottom() - vec2(10.0, 10.0);
    let rect = Rect::from_center_size(centre, vec2(26.0, 26.0));
    let r = ui.interact(rect, egui::Id::unique("starbase_avatar_edit"), Sense::click()).on_hover_text("Change your picture");
    out.push(("account:avatar-edit".into(), rect));
    let p = ui.painter();
    p.circle(centre, 13.0, if r.hovered() { look.hover } else { look.card }, Stroke::new(1.0, look.edge));
    let (tip, end) = (centre + vec2(-5.0, 5.0), centre + vec2(4.5, -4.5));
    p.line_segment([tip + vec2(2.5, -2.5), end], Stroke::new(3.0, look.text));
    p.line_segment([tip, tip + vec2(1.5, -1.5)], Stroke::new(1.5, look.text));
    r.clicked()
}

/// The account button and its menu: the head (username, big picture, "Hi, name!") then the
/// app's own `rows`. Pushes its hook targets into `targets`.
pub fn button(ui: &mut Ui, look: &Look, me: &Me, targets: &mut Vec<(String, Rect)>, rows: &mut dyn FnMut(&mut Ui)) -> Out {
    let mut out = Out::default();
    let r = avatar(ui, me.name, me.colour, me.picture.as_ref(), SIZE).on_hover_text(format!("{} ({})", me.name, me.username));
    out.rect = Some(r.rect);
    out.secondary = r.secondary_clicked();
    targets.push(("bar:account".into(), r.rect));
    targets.push(("account:avatar".into(), r.rect));
    egui::Popup::menu(&r).id(menu_id()).show(|ui| {
        ui.set_min_width(280.0);
        ui.vertical_centered(|ui| {
            ui.add_space(8.0);
            ui.label(RichText::new(me.username).size(13.0).color(look.dim));
            ui.add_space(12.0);
            let big = avatar(ui, me.name, me.colour, me.picture.as_ref(), BIG);
            if me.can_edit_picture && edit_button(ui, look, big.rect, targets) {
                out.edit_picture = true;
                ui.close();
            }
            ui.add_space(8.0);
            ui.label(RichText::new(format!("Hi, {}!", me.name)).size(22.0).color(look.text));
            ui.add_space(8.0);
        });
        rows(ui);
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_colours() {
        assert_eq!(letter("james"), "J");
        assert_eq!(letter("  _1x"), "1");
        assert_eq!(letter("--"), "?");
        assert_eq!(parse_colour("#ff0000"), Color32::from_rgb(255, 0, 0));
        assert_eq!(parse_colour("nope"), Color32::from_rgb(0x5F, 0x63, 0x68));
    }
}
