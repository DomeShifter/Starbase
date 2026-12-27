//! Insert › Emoji (card 625) and Insert › Special characters (card 626): the shared character picker beside the text. Here is
//! what it needs from Docs: where the caret is, what the page can draw, a painter for one
//! character, the recently used ones (kept on the account) and putting the chosen one in: in the
//! document as ordinary text in the text's own format, or in the text box one was typing in.
use std::cell::RefCell;
use std::collections::HashMap;

use egui::{Color32, Context, Event, Id, Key, Modifiers, Rect, Ui, vec2};
use serde_json::json;
use starbase_design::ui::Look;
use starbase_design::ui::character_picker::{self as picker, Answer, Half, Host, Picker, RECENT};
use wordcraft_fonts::FontDb;
use wordcraft_ui_egui::WordApp;

use crate::shell::{run, store, target};

/// The menu's command: WordCraft's own, which types a character when one is given with it.
pub const COMMAND: &str = "insert.symbol";
/// The account setting (and, signed out, this browser's): the last used, newest first, as codes
/// ("2013 3C7+B2"), so that a character nobody can see is still readable there.
pub const RECENT_KEY: &str = "stardocs.recentCharacters";
/// The same for the emoji (without their skin tone), and the tone that was chosen ("0" to "5").
pub const RECENT_EMOJI_KEY: &str = "stardocs.recentEmoji";
pub const TONE_KEY: &str = "stardocs.emojiTone";
/// Insert › Emoji.
pub const EMOJI_COMMAND: &str = "stardocs.emoji";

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
    pictures: crate::character_pictures::Pictures,
    can_draw: RefCell<(u64, HashMap<char, bool>)>,
}

fn kept(key: &str) -> String {
    starbase_design::settings_view::read(key).unwrap_or_else(|| store::get(key)).unwrap_or_default()
}

fn keep(key: &str, word: &str) {
    if !starbase_design::settings_view::write(key, word) {
        store::set(key, word);
    }
}

fn recent_key(half: Half) -> &'static str {
    if half == Half::Emoji { RECENT_EMOJI_KEY } else { RECENT_KEY }
}

/// The recently used ones of this half, newest first.
pub(crate) fn recent(half: Half) -> Vec<String> {
    let word = kept(recent_key(half));
    word.split_whitespace().filter_map(|t| t.split('+').map(|c| u32::from_str_radix(c, 16).ok().and_then(char::from_u32)).collect()).collect()
}

fn used(text: &str, half: Half) {
    // An emoji is kept without its tone: all of them have the tone that is chosen now.
    let l = half.library();
    let text = l.find(text).and_then(|i| l.entries.get(i as usize)).map_or(text, |e| e.text);
    let mut all = recent(half);
    all.retain(|t| t != text);
    all.insert(0, text.to_string());
    all.truncate(RECENT);
    let code = |t: &String| t.chars().map(|c| format!("{:X}", u32::from(c))).collect::<Vec<_>>().join("+");
    keep(recent_key(half), &all.iter().map(code).collect::<Vec<_>>().join(" "));
}

/// The skin tone of the emoji: 0 is yellow, then 1 to 5, light to dark.
pub(crate) fn tone() -> u8 {
    kept(TONE_KEY).parse().ok().filter(|t| *t <= 5).unwrap_or(0)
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
    pub fn open(&mut self, app: &WordApp, half: Half) {
        self.document = app.session.document_id();
        self.picker.open(half);
    }

    /// The menu's row, in a frame whose [`Self::ui`] has run: the panel comes with the next one.
    pub fn open_next(&mut self, app: &mut WordApp, ctx: &Context, half: Half) {
        self.open(app, half);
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
        let mut paint =
            |ui: &Ui, r: Rect, half: Half, t: &str, size: f32, colour: Color32| pictures.paint(ui, r, half == Half::Emoji, t, size, colour);
        let recent = Half::ALL.map(recent);
        let answers = self.picker.show(
            ctx,
            Host {
                look: &look,
                nothing: "No emoji or character found",
                no_font: "The fonts in Docs do not have this character",
                recent: [&recent[0], &recent[1]],
                tone: tone(),
                pictures: crate::bundled_fonts::emoji_pictures(),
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
        if self.picker.shows_emoji() && !wordcraft_fonts::emoji::emoji_met() {
            // The font of the emoji is fetched for the panel too, not only for a text that has one: also for
            // those a search in the special characters finds.
            wordcraft_fonts::emoji::note_emoji();
            ctx.request_repaint();
        }
        // What the panel asks for itself is nothing for the page.
        let (own, answers): (Vec<_>, Vec<_>) = answers.into_iter().partition(|a| matches!(a, Answer::Tone(_) | Answer::Retry));
        for a in own {
            match a {
                Answer::Tone(t) => keep(TONE_KEY, &t.to_string()),
                _ => crate::bundled_fonts::want_emoji_now(),
            }
            ctx.request_repaint();
        }
        let answered = !answers.is_empty();
        let mut typed = Vec::new();
        for a in answers {
            if let Place::Box(id) = self.place {
                // The box types it itself, at its own caret and with its own Undo.
                let undo = |shift| Modifiers { shift, ..Modifiers::COMMAND };
                // egui makes a step only after a second's rest. Undo and Redo of what came since the
                // last one make it now, so that this pick is not joined to it.
                let unsaved = || egui::TextEdit::load_state(ctx, id).is_some_and(|s| s.undoer().is_in_flux());
                if typed.is_empty() && matches!(a, Answer::Insert(..)) && unsaved() {
                    typed.extend([press(Key::Z, undo(false)), press(Key::Z, undo(true))]);
                }
                typed.push(match a {
                    Answer::Insert(t, half) => {
                        used(&t, half);
                        Event::Text(t)
                    }
                    Answer::Tone(_) | Answer::Retry => continue,
                    Answer::Undo => press(Key::Z, undo(false)),
                    Answer::Redo => press(Key::Z, undo(true)),
                });
                continue;
            }
            match a {
                Answer::Insert(t, half) => {
                    // A command, not typing: the engine makes it one Undo step of its own.
                    run(app, COMMAND, json!({ "char": t }));
                    used(&t, half);
                }
                Answer::Tone(_) | Answer::Retry => {}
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
        let tiles: Vec<_> = self.picker.tiles().into_iter().map(|(t, r)| json!({ "text": t, "rect": r4(r) })).collect();
        json!({
            "open": self.picker.is_open(),
            "keyboard": self.picker.has_keyboard(),
            "query": self.picker.query(),
            "marked": self.picker.marked(),
            "rect": self.picker.rect().map(r4),
            "tiles": tiles,
            "half": self.picker.half().name(),
            "recent": recent(Half::Characters),
            "recentEmoji": recent(Half::Emoji),
            "tone": tone(),
            "font": format!("{:?}", crate::bundled_fonts::emoji_pictures()),
            "waiting": self.pictures.waiting(),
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
