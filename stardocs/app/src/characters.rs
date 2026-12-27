//! Insert › Special characters (card 626): the shared character picker beside the text. Here is
//! what it needs from Docs: where the caret is, what the page can draw, a painter for one
//! character, the recently used ones (kept on the account) and putting the chosen one in: in the
//! document as ordinary text in the text's own format, or in the text box one was typing in.
use std::cell::RefCell;
use std::collections::HashMap;

use egui::{Color32, Context, Event, Id, Key, Modifiers, Rect, TextureHandle, Ui, pos2, vec2};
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

/// Where one was typing last, so where a character goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Place {
    #[default]
    Page,
    /// A text box: a comment, a reply, Find, a field of a window beside the page.
    Box(Id),
    /// That box has gone and nothing was clicked since.
    Nowhere,
}

#[derive(Default)]
pub struct Characters {
    pub(crate) picker: Picker,
    place: Place,
    /// egui's own setting, while a press on the panel leaves the keyboard where it is.
    surrender: Option<egui::SurrenderFocusOn>,
    /// The pointer went down on the panel, and what is under the panel may have taken the keyboard.
    pressed: bool,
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
/// Ctrl+- and Ctrl+Shift+- (the two hyphens) also make the whole page smaller there.
fn shortcut(text: &str) -> Option<&'static str> {
    match text {
        "\u{A0}" => Some("Ctrl+Shift+Space"),
        _ => None,
    }
}

/// Takes the typing at those places in the frame's events out: keys pressed, text, a paste. What was typed
/// after the key or click that ended a box is nobody's.
pub fn drop_typing(events: &mut Vec<Event>, at: impl std::ops::RangeBounds<usize>) {
    let mut n = 0;
    events.retain(|e| {
        n += 1;
        !at.contains(&(n - 1))
            || !matches!(e, Event::Key { pressed: true, .. } | Event::Text(_) | Event::Paste(_) | Event::PasteImage(_) | Event::Cut | Event::Ime(_))
    });
}

impl Characters {
    /// Opens the panel with the keyboard in its search box.
    pub fn open(&mut self, app: &WordApp) {
        self.document = app.session.document_id();
        self.picker.open();
    }

    /// The menu's row, in a frame whose [`Self::ui`] has run: the panel comes with the next one.
    pub fn open_next(&mut self, app: &mut WordApp, ctx: &Context) {
        self.open(app);
        self.picker.hold(ctx);
        app.canvas.want_focus = false;
        app.canvas.focused = false;
    }

    /// F7 while the search box has the keyboard, where WordCraft doesn't see it: whether it was pressed. What
    /// was typed after it in the same frame was not for the search any more, and is nobody's.
    pub fn takes_f7(&self, ctx: &Context) -> bool {
        self.picker.has_keyboard()
            && ctx.input_mut(|i| {
                let f7 = |e: &Event| matches!(e, Event::Key { key: Key::F7, pressed: true, repeat: false, modifiers, .. } if modifiers.is_none());
                let Some(at) = i.events.iter().position(f7) else { return false };
                drop_typing(&mut i.events, at..);
                true
            })
    }

    /// Another panel takes its place, and the keyboard: the page doesn't get it.
    pub fn give_way(&mut self, app: &mut WordApp) {
        self.picker.close();
        self.pressed = false;
        app.canvas.want_focus = false;
        app.canvas.focused = false;
    }

    /// At the start of every frame, also while closed: which place has the keyboard. `covered`:
    /// something over the page has it for now, so what had it before still counts. `proofing`: the Spelling
    /// panel has it, which works on the page.
    pub fn follow(&mut self, app: &mut WordApp, ctx: &Context, covered: bool, proofing: bool) {
        if let Some(on) = self.surrender.take() {
            ctx.options_mut(|o| o.input_options.surrender_focus_on = on);
        }
        // egui takes the keyboard from a text box at any press (or click, as it is set) elsewhere.
        let (press, held) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.any_down() || i.pointer.any_released()));
        if self.picker.is_open() && held && picker::on_panel(ctx) {
            self.pressed |= press;
            self.surrender = Some(ctx.options(|o| o.input_options.surrender_focus_on));
            ctx.options_mut(|o| o.input_options.surrender_focus_on = egui::SurrenderFocusOn::Never);
        }
        if covered {
            return;
        }
        if self.pressed {
            // The Find pane takes the keyboard at a press anywhere over it, also through the panel.
            self.pressed = held;
            if !held && !self.picker.has_keyboard() {
                self.give_back(app, ctx);
            }
        } else if proofing {
            self.place = Place::Page;
        } else if let Some(id) = ctx.memory(|m| m.focused()) {
            if !ctx.text_edit_focused() {
                if app.canvas.focused {
                    self.place = Place::Page;
                }
            } else if id != Picker::box_id() {
                self.place = Place::Box(id);
            }
        }
        if let Place::Box(id) = self.place
            && ctx.read_response(id).is_none()
        {
            self.place = if self.picker.is_open() { Place::Nowhere } else { Place::Page };
        }
    }

    /// The keyboard is again where it was before the press on the panel.
    fn give_back(&self, app: &mut WordApp, ctx: &Context) {
        match self.place {
            Place::Box(id) if ctx.read_response(id).is_some() => ctx.memory_mut(|m| m.request_focus(id)),
            Place::Page if ctx.text_edit_focused() => {
                ctx.memory_mut(|m| m.focused().inspect(|id| m.surrender_focus(*id)));
                app.canvas.want_focus = true;
                app.canvas.focused = true;
            }
            _ => {}
        }
    }

    /// Every frame, before anything else reads its keys. `busy`: something else is open over the
    /// page (a dialog, the version history).
    pub fn ui(&mut self, app: &mut WordApp, ctx: &Context, busy: bool) {
        self.picker.before(ctx);
        if !self.picker.is_open() {
            return;
        }
        // Find and replace and the like leave the page usable, and the panel with it.
        let blocked = app.dialog.as_ref().is_some_and(wordcraft_ui_egui::dialogs::Dialog::is_modal);
        if busy || blocked || self.document != app.session.document_id() || crate::shell::greyed(app, COMMAND) {
            self.picker.close();
            app.canvas.want_focus |= !busy && self.place == Place::Page;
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
        // A window beside the page, which the panel keeps clear of: all its boxes can be typed in.
        let window =
            app.dialog.is_some().then(|| ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle).and_then(|l| m.area_rect(l.id)))).flatten();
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
                caret: window.or_else(|| match self.place {
                    Place::Box(id) => ctx.read_response(id).map(|r| r.rect),
                    _ => caret.filter(|c| page.intersects(*c)),
                }),
                page,
                // The first Escape in another text box is that box's.
                escape: !egui::Popup::is_any_open(ctx) && (had || !starbase_design::typing::is_typing(ctx)),
                no_place: (self.place == Place::Nowhere).then_some("Click in the text first"),
            },
        );
        let answered = !answers.is_empty();
        let mut typed = Vec::new();
        for a in answers {
            if let Place::Box(id) = self.place {
                // The box types it itself, at its own caret and with its own Undo.
                let undo = |shift| Modifiers { shift, ..Modifiers::COMMAND };
                // egui makes a step only after a second's rest. Undo and Redo of what came since the
                // last one make it now, so that this pick is not joined to it.
                let unsaved = || egui::TextEdit::load_state(ctx, id).is_some_and(|s| s.undoer().is_in_flux());
                if typed.is_empty() && matches!(a, Answer::Insert(_)) && unsaved() {
                    typed.extend([press(Key::Z, undo(false)), press(Key::Z, undo(true))]);
                }
                typed.push(match a {
                    Answer::Insert(t) => {
                        used(&t);
                        Event::Text(t)
                    }
                    Answer::Undo => press(Key::Z, undo(false)),
                    Answer::Redo => press(Key::Z, undo(true)),
                });
                continue;
            }
            match a {
                Answer::Insert(t) => {
                    // A command, not typing: the engine makes it one Undo step of its own.
                    run(app, COMMAND, json!({ "char": t }));
                    used(&t);
                }
                // The pick went into a box that is not there now: the document has nothing to take back.
                Answer::Undo | Answer::Redo if self.place == Place::Nowhere => {}
                Answer::Undo => run(app, "edit.undo", json!({})),
                Answer::Redo => run(app, "edit.redo", json!({})),
            }
        }
        if let Place::Box(id) = self.place {
            if answered || had && !self.picker.has_keyboard() && !self.picker.is_open() {
                app.canvas.want_focus = false;
                app.canvas.focused = false;
                ctx.memory_mut(|m| m.request_focus(id));
                // Before what was typed after the pick in the same frame.
                ctx.input_mut(|i| i.events.splice(0..0, typed).for_each(drop));
                if self.picker.has_keyboard() {
                    self.picker.take_back(ctx);
                }
            } else if self.picker.has_keyboard() {
                app.canvas.want_focus = false;
                app.canvas.focused = false;
            }
            self.mark(ctx);
            return;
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
        self.mark(ctx);
    }

    fn mark(&self, ctx: &Context) {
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
            "refusal": self.picker.refusal(),
        })
    }
}

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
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
