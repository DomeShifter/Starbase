//! Card "One shared app header": the account button (your picture or letter, top right of every
//! app) and its menu head. Moved here from Sheets' `account.rs` and the copies in Docs' `share.rs`
//! and Slides' `shell.rs`, so every app draws the same circle in the same place.
//!
//! The app gives only data ([`Me`]); the crate draws the button, the popup, the big picture with the
//! optional pencil, "Hi, name!", the username AND the rows under them ([`rows`], card 155 follow-up,
//! James 2026-12-01: Drive's menu is the one, the same in Drive, Photos, Sheets, Docs, Slides, Notes
//! and Kanban). The app only carries out the [`Action`] a row asked for ([`Out::action`]).
//!
//! Test-hook names: `bar:account` (= `account:avatar`), `account:avatar-edit`, and one
//! `account:row:<key>` per row ([`Action::key`]).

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
    /// The account has a password ("Change password…"; else "Set a password…", single sign-on).
    pub has_password: bool,
    /// The server's owner (adds "People…").
    pub owner: bool,
}

/// What a row of the account menu asked for. The app carries it out: Sheets and Drive open their
/// dialogs, Docs and Slides send the browser to Drive with `?account=<key>` (sign out they do
/// themselves).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// "Your profile": picture, name and colour.
    Profile,
    /// "Sign-in and security…": one window with Password, Two-step sign-in and Your devices.
    Security,
    Password,
    TwoStep,
    Devices,
    Settings,
    People,
    /// "About Starbase": [`button`] opens the one window itself ([`crate::about`]), so no app sees it.
    About,
    SignOut,
}

impl Action {
    /// The request name the apps already use (`?account=<key>`, Sheets' dialog requests).
    pub fn key(self) -> &'static str {
        match self {
            Action::Profile => "profile",
            Action::Security => "security",
            Action::Password => "password",
            Action::TwoStep => "twostep",
            Action::Devices => "devices",
            Action::Settings => "settings",
            Action::People => "people",
            Action::About => "about",
            Action::SignOut => "signout",
        }
    }

    /// The other way round (`?account=` in Drive's address); `None` for anything else.
    pub fn from_key(key: &str) -> Option<Action> {
        ALL.iter().copied().find(|a| a.key() == key)
    }
}

const ALL: [Action; 9] = [
    Action::Profile,
    Action::Security,
    Action::Password,
    Action::TwoStep,
    Action::Devices,
    Action::Settings,
    Action::People,
    Action::About,
    Action::SignOut,
];

/// The menu's rows for `me`, top to bottom: (icon, label, action). `None` = a divider. The one list
/// every app shows (a test checks Docs/Slides/Sheets all get this from here).
pub fn row_list(me: &Me) -> Vec<Option<(&'static str, &'static str, Action)>> {
    let mut v = vec![None];
    // Password, two-step sign-in and devices live in one window (card 215, James 2026-12-03).
    v.push(Some(("verified_user", "Sign-in and security…", Action::Security)));
    v.push(None);
    v.push(Some(("settings", "Settings…", Action::Settings)));
    if me.owner {
        v.push(Some(("group", "People…", Action::People)));
    }
    v.push(Some(("info", crate::about::TITLE, Action::About)));
    v.push(None);
    v.push(Some(("logout", "Sign out", Action::SignOut)));
    v
}

thread_local! {
    static FLAGS: std::cell::Cell<(bool, bool)> = const { std::cell::Cell::new((true, false)) };
}

/// Docs and Slides: remember from `api/info` whether the account has a password (`sso.password`,
/// true when there is no single sign-on) and is the owner (`user.owner`), for [`remembered`].
pub fn remember(has_password: bool, owner: bool) {
    FLAGS.with(|f| f.set((has_password, owner)));
}

/// What [`remember`] kept: (has a password, owner). Before it: (true, false).
pub fn remembered() -> (bool, bool) {
    FLAGS.with(|f| f.get())
}

/// After `POST api/logout` (Docs, Slides; same call as Drive): the provider's sign-out address when
/// the server gave a web one (single sign-on), else Drive's start (the sign-in form).
pub fn signed_out_address(logout_url: Option<&str>) -> String {
    logout_url.filter(|u| u.starts_with("https://") || u.starts_with("http://")).map_or_else(|| "../".to_string(), str::to_string)
}

/// Where Docs and Slides send the browser for a row: Drive, which opens that dialog (or signs out).
pub fn drive_address(action: Action) -> String {
    format!("../?account={}", action.key())
}

/// The account menu's icons (the same files as Sheets' toolbar set), so Docs and Slides draw them too.
const ICONS: &[(&str, &[u8])] = &[
    ("verified_user", include_bytes!("../../../app/icons/verified_user.svg")),
    ("key", include_bytes!("../../../app/icons/key.svg")),
    ("devices", include_bytes!("../../../app/icons/devices.svg")),
    ("computer", include_bytes!("../../../app/icons/computer.svg")),
    ("smartphone", include_bytes!("../../../app/icons/smartphone.svg")),
    ("logout", include_bytes!("../../../app/icons/logout.svg")),
    ("settings", include_bytes!("../../../app/icons/settings.svg")),
    ("group", include_bytes!("../../../app/icons/group.svg")),
    ("info", include_bytes!("../../../app/icons/info.svg")),
];

/// An account icon (menu rows, the "Sign-in and security" window's sections and device kinds) in
/// the menu's grey. `None` for a name not in the set: no silent stand-in (a test checks every row
/// has one).
pub fn icon(look: &Look, name: &str) -> Option<egui::Image<'static>> {
    let (n, bytes) = ICONS.iter().find(|(n, _)| *n == name).copied()?;
    let c = look.dim;
    let hex = format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b());
    let svg = String::from_utf8_lossy(bytes).replace("#444746", &hex);
    let img = egui::Image::new(egui::ImageSource::Bytes {
        uri: format!("bytes://starbase-account/{n}-{}.svg", &hex[1..]).into(),
        bytes: svg.into_bytes().into(),
    });
    Some(img)
}

/// The rows under the head: "Your profile", then [`row_list`]. Returns the row clicked.
pub fn rows(ui: &mut Ui, look: &Look, me: &Me, targets: &mut Vec<(String, Rect)>) -> Option<Action> {
    let mut hit = None;
    ui.vertical_centered(|ui| {
        let r = ui.add(crate::ui::secondary_button(look, PROFILE).font(crate::header::font(ui.ctx(), crate::current::text::BODY)));
        targets.push((format!("account:row:{}", Action::Profile.key()), r.rect));
        if r.clicked() {
            hit = Some(Action::Profile);
        }
        ui.add_space(8.0);
    });
    // The rows are an ordinary menu: the shared menu setup (guide section 8: 32 px rows, 16 px
    // padding, no gap between rows) and the shared divider, like every other menu in every app.
    ui.scope(|ui| {
        crate::ui::menu_style(ui, look, ui.available_width());
        for row in row_list(me) {
            let Some((name, label, action)) = row else {
                crate::ui::menu_divider(ui, look.edge, ui.available_width());
                continue;
            };
            let r = crate::ui::menu_row(ui, look, icon(look, name), label, "", true);
            targets.push((format!("account:row:{}", action.key()), r.rect));
            targets.push((label.to_string(), r.rect));
            if r.clicked() {
                hit = Some(action);
            }
        }
    });
    if hit.is_some() {
        ui.close();
    }
    hit
}

/// The button under the name in the menu's head.
pub const PROFILE: &str = "Your profile";

/// What the account button did this frame.
#[derive(Default, Clone, Copy)]
pub struct Out {
    pub rect: Option<Rect>,
    /// The pencil on the big picture was clicked.
    pub edit_picture: bool,
    /// Right-click on the button (Sheets opens Settings).
    pub secondary: bool,
    /// The menu row clicked this frame.
    pub action: Option<Action>,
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

thread_local! {
    static KINDS: std::cell::RefCell<std::collections::BTreeMap<String, &'static str>> = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

/// How each avatar was last drawn, name -> "image" (their picture) or "letter" (test hooks, card 326).
pub fn avatar_kinds() -> std::collections::BTreeMap<String, &'static str> {
    KINDS.with(|k| k.borrow().clone())
}

/// Paints an avatar into `rect` (for lists that place it themselves).
pub fn paint_avatar(ui: &Ui, rect: Rect, name: &str, colour: &str, picture: Option<&egui::TextureHandle>) {
    let size = rect.width();
    KINDS.with(|k| k.borrow_mut().insert(name.to_string(), if picture.is_some() { "image" } else { "letter" }));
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

/// The account button and its menu: the head (username, big picture, "Hi, name!") then the shared
/// [`rows`]. Pushes its hook targets into `targets`. The menu's text is the header font
/// ([`crate::header::font`]), so Docs' and Slides' own font installs cannot make it look different.
pub fn button(ui: &mut Ui, look: &Look, me: &Me, targets: &mut Vec<(String, Rect)>) -> Out {
    let mut out = Out::default();
    let r = avatar(ui, me.name, me.colour, me.picture.as_ref(), SIZE).on_hover_text(format!("{} ({})", me.name, me.username));
    out.rect = Some(r.rect);
    out.secondary = r.secondary_clicked();
    targets.push(("bar:account".into(), r.rect));
    crate::topbar::mark(ui.ctx(), "avatar", r.rect);
    targets.push(("account:avatar".into(), r.rect));
    // Own fill (Drive's card colour), so Docs' and Slides' own menu colour (dark: grey) cannot change it.
    let frame = egui::Frame::menu(ui.style()).fill(look.card);
    egui::Popup::menu(&r).id(menu_id()).frame(frame).show(|ui| {
        ui.set_width(280.0);
        ui.style_mut().override_font_id = Some(crate::header::font(ui.ctx(), crate::current::text::BODY));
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
        out.action = rows(ui, look, me, targets);
    });
    // In place in every app: Docs and Slides send every other row's action to Drive.
    if out.action == Some(Action::About) {
        out.action = None;
        crate::about::open(ui.ctx());
    }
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

    /// Drive's menu, for everyone: password row by kind, People only for the owner, Sign out last.
    #[test]
    fn one_row_list() {
        let labels = |me: &Me| row_list(me).into_iter().map(|r| r.map_or("-", |(_, l, _)| l)).collect::<Vec<_>>();
        let plain = Me { has_password: true, ..Default::default() };
        assert_eq!(labels(&plain), ["-", "Sign-in and security…", "-", "Settings…", "About Starbase", "-", "Sign out"]);
        let sso_owner = Me { owner: true, ..Default::default() };
        assert_eq!(labels(&sso_owner), ["-", "Sign-in and security…", "-", "Settings…", "People…", "About Starbase", "-", "Sign out"]);
        // Every row has its own icon from the set: none missing, no two the same (card 215).
        let names: Vec<_> = row_list(&sso_owner).into_iter().flatten().map(|(n, _, _)| n).collect();
        for n in &names {
            assert!(ICONS.iter().any(|(i, _)| i == n), "{n} not in ICONS");
        }
        let mut uniq = names.clone();
        uniq.sort();
        uniq.dedup();
        assert_eq!(uniq.len(), names.len());
        assert!(!names.contains(&"lock"));
        assert!(icon(&Look::LIGHT, "nope").is_none());
        for a in ALL {
            assert_eq!(Action::from_key(a.key()), Some(a));
        }
        assert_eq!(Action::from_key("bogus"), None);
        assert_eq!(drive_address(Action::Settings), "../?account=settings");
        assert_eq!(signed_out_address(None), "../");
        assert_eq!(signed_out_address(Some("javascript:x")), "../");
        assert_eq!(signed_out_address(Some("https://id.example/end")), "https://id.example/end");
    }
}
