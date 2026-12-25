//! Insert › Special characters (card 626): the shared character picker beside the text. Here is
//! what it needs from Docs: where the caret is, what the page can draw, a painter for one
//! character, the recently used ones (kept on the account) and putting the chosen one in, as
//! ordinary text in the text's own format.
use std::cell::RefCell;
use std::collections::HashMap;

use egui::{Color32, Context, Rect, TextureHandle, Ui, pos2, vec2};
use serde_json::json;
use starbase_design::ui::Look;
use starbase_design::ui::character_picker::{self as picker, Answer, Host, Picker, RECENT, special_characters};
use wordcraft_doc::props::{Align, CharProps, LineSpacing};
use wordcraft_fonts::FontDb;
use wordcraft_ui_egui::{WordApp, previews};

use crate::shell::{run, store, target};

/// The menu's command: WordCraft's own, which types a character when one is given with it.
pub const COMMAND: &str = "insert.symbol";
/// The account setting (and, signed out, this browser's): the last used, newest first, as codes
/// ("2013 3C7+B2"), so that a character nobody can see is still readable there.
pub const RECENT_KEY: &str = "stardocs.recentCharacters";
/// New pictures drawn in one frame: a first screen has about 60, so opening never waits for all of them.
const NEW_PICTURES: usize = 24;

#[derive(Default)]
pub struct Characters {
    pub(crate) picker: Picker,
    /// The document it was opened for.
    document: u64,
    pictures: Pictures,
    can_draw: RefCell<(u64, HashMap<char, bool>)>,
}

/// One character's picture: only how much ink each point has, so it takes any colour.
#[derive(Default)]
struct Pictures {
    of: (u64, u32),
    made: HashMap<(String, u32), Option<TextureHandle>>,
}

/// The recently used characters, newest first.
pub(crate) fn recent() -> Vec<String> {
    let word = starbase_design::settings_view::read(RECENT_KEY).unwrap_or_else(|| store::get(RECENT_KEY)).unwrap_or_default();
    word.split_whitespace().filter_map(|t| t.split('+').map(|c| u32::from_str_radix(c, 16).ok().and_then(char::from_u32)).collect()).collect()
}

fn used(text: &str) {
    let mut all = recent();
    all.retain(|t| t != text);
    all.insert(0, text.to_string());
    all.truncate(RECENT);
    let code = |t: &String| t.chars().map(|c| format!("{:X}", u32::from(c))).collect::<Vec<_>>().join("+");
    let word = all.iter().map(code).collect::<Vec<_>>().join(" ");
    if !starbase_design::settings_view::write(RECENT_KEY, &word) {
        store::set(RECENT_KEY, &word);
    }
}

/// The keys that type an unseen character without the panel. Only those a browser leaves to the page:
/// Ctrl+- (the optional hyphen) is its zoom.
fn shortcut(text: &str) -> Option<&'static str> {
    match text {
        "\u{A0}" => Some("Ctrl+Shift+Space"),
        "\u{2011}" => Some("Ctrl+Shift+-"),
        _ => None,
    }
}

impl Characters {
    /// Opens the panel with the keyboard in its search box.
    pub fn open(&mut self, app: &WordApp) {
        self.document = app.session.document_id();
        self.picker.open();
    }

    /// Every frame, after the menus and before the page reads its keys. `busy`: something else is
    /// open over the page (a dialog, the version history).
    pub fn ui(&mut self, app: &mut WordApp, ctx: &Context, busy: bool) {
        self.picker.before(ctx);
        if !self.picker.is_open() {
            return;
        }
        if busy || app.dialog.is_some() || self.document != app.session.document_id() || crate::shell::greyed(app, COMMAND) {
            self.picker.close();
            app.canvas.want_focus |= !busy;
            return;
        }
        let had = self.picker.has_keyboard();
        let page = app.canvas.canvas_rect.unwrap_or_else(|| ctx.content_rect());
        let caret = wordcraft_ui_egui::canvas::caret_screen(app).map(|(p, h)| Rect::from_min_size(p, vec2(2.0, h)));
        let props = app.session.typing_props();
        let family = props.font.unwrap_or_else(|| starbase_design::DEFAULT_FONT.to_string());
        let face = wordcraft_fonts::word::resolve(&family, props.bold.unwrap_or(false), props.italic.unwrap_or(false)).face.get();
        let fonts = FontDb::global().generation();
        // The page looks in the text's font first and then in all it has. A letter with a separate
        // mark (x̄) is only right when one font has both, and that is only sure of the text's own.
        let can = &self.can_draw;
        let can_draw = |t: &str| {
            let mut c = t.chars();
            match (c.next(), c.next()) {
                (Some(c), None) => {
                    face.covers(c) || {
                        let mut known = can.borrow_mut();
                        if known.0 != fonts {
                            *known = (fonts, HashMap::new());
                        }
                        *known.1.entry(c).or_insert_with(|| crate::bundled_fonts::body_can_draw(t))
                    }
                }
                _ => t.chars().all(|c| face.covers(c)),
            }
        };
        let look = *Look::pick(crate::theme::is_dark());
        let pictures = &mut self.pictures;
        pictures.frame(ctx, fonts);
        let mut left = NEW_PICTURES;
        let mut paint = |ui: &Ui, r: Rect, t: &str, size: f32, colour: Color32| pictures.paint(ui, r, t, size, colour, &mut left);
        let recent = recent();
        let answers = self.picker.show(
            ctx,
            Host {
                look: &look,
                title: "Special characters",
                hint: "Search by name",
                nothing: "No character found",
                no_font: "The fonts in Docs do not have this character",
                library: special_characters(),
                recent: &recent,
                epoch: fonts.wrapping_mul(31).wrapping_add(hash(&family)),
                can_draw: &can_draw,
                paint: &mut paint,
                shortcut: &shortcut,
                caret: caret.filter(|c| page.intersects(*c)),
                page,
                escape: !egui::Popup::is_any_open(ctx),
            },
        );
        let answered = !answers.is_empty();
        for a in answers {
            match a {
                Answer::Insert(t) => {
                    // One Undo step of its own: not part of the typing before it or after it.
                    app.session.close_typing();
                    run(app, COMMAND, json!({ "char": t }));
                    app.session.close_typing();
                    used(&t);
                }
                Answer::Undo => run(app, "edit.undo", json!({})),
                Answer::Redo => run(app, "edit.redo", json!({})),
            }
        }
        // One of the two reads the keys: the search box, or the page (from this frame on, so that
        // the first letter after a pick isn't lost).
        if self.picker.has_keyboard() {
            app.canvas.want_focus = false;
            app.canvas.focused = false;
        } else if had && (answered || !self.picker.is_open()) || answered {
            app.canvas.want_focus = true;
            app.canvas.focused = true;
        }
        if let Some(r) = self.picker.rect() {
            target(ctx, "characters:panel", r);
        }
    }

    /// For the test hook.
    #[cfg(target_arch = "wasm32")]
    pub fn probe(&self) -> serde_json::Value {
        let r4 = |r: Rect| json!([r.min.x, r.min.y, r.width(), r.height()]);
        let tiles: Vec<_> = self.picker.tiles(special_characters()).into_iter().map(|(t, r)| json!({ "text": t, "rect": r4(r) })).collect();
        json!({
            "open": self.picker.is_open(),
            "keyboard": self.picker.has_keyboard(),
            "query": self.picker.query(),
            "marked": self.picker.marked(special_characters()),
            "rect": self.picker.rect().map(r4),
            "tiles": tiles,
            "recent": recent(),
        })
    }
}

fn hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

impl Pictures {
    /// Pictures made with other fonts or for another screen are thrown away.
    fn frame(&mut self, ctx: &Context, fonts: u64) {
        let of = (fonts, ctx.pixels_per_point().to_bits());
        if self.of != of {
            *self = Pictures { of, made: HashMap::new() };
        }
    }

    fn paint(&mut self, ui: &Ui, r: Rect, t: &str, size: f32, colour: Color32, left: &mut usize) {
        let ctx = ui.ctx();
        let key = (t.to_string(), size.to_bits());
        if !self.made.contains_key(&key) {
            if *left == 0 {
                ctx.request_repaint();
                return;
            }
            *left -= 1;
            let made = picture(t, size, ctx.pixels_per_point()).map(|i| ctx.load_texture(format!("character {t}"), i, egui::TextureOptions::LINEAR));
            self.made.insert(key.clone(), made);
        }
        if let Some(Some(tex)) = self.made.get(&key) {
            let area = Rect::from_center_size(r.center(), tex.size_vec2() / ctx.pixels_per_point());
            // On whole points of the screen, or the thin lines blur.
            let ppp = ctx.pixels_per_point();
            let min = pos2((area.min.x * ppp).round() / ppp, (area.min.y * ppp).round() / ppp);
            ui.painter().image(tex.id(), Rect::from_min_size(min, area.size()), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), colour);
        }
    }
}

/// `t` drawn by the page's own renderer in the middle of a tile, as ink on nothing. `size` is in
/// screen points (the page's own are 1/72 inch, as the snippet takes them, one for one).
fn picture(t: &str, size: f32, ppp: f32) -> Option<egui::ColorImage> {
    // A mark that sits on a letter is shown on the dotted circle Unicode has for that.
    let mark = t.chars().next().is_some_and(
        |c| matches!(u32::from(c), 0x300..=0x36F | 0x483..=0x489 | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20F0 | 0xFE20..=0xFE2F),
    );
    let shown = if mark { format!("\u{25CC}{t}") } else { t.to_string() };
    let side = picker::TILE - 2.0;
    let props = CharProps { font: Some(starbase_design::DEFAULT_FONT.to_string()), size: Some(size), ..Default::default() };
    let mut p = wordcraft_doc::Paragraph::with_text(&shown, props);
    p.props.align = Some(Align::Center);
    p.props.space_before = Some(((side - size * 1.172) / 2.0).max(0.0));
    p.props.space_after = Some(0.0);
    p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
    let mut img = previews::snippet(&wordcraft_doc::Document::new(), p, side, side, ppp, 0.0)?;
    previews::ink_mask(&mut img);
    Some(img)
}
