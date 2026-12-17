//! Insert › Emoji: a small picker (search box + grid) that types the chosen emoji at the caret,
//! as Docs' emoji picker does. The emoji go in as ordinary text (`insert.symbol`).

use egui::{RichText, vec2};
use serde_json::json;
use wordcraft_ui_egui::WordApp;

use crate::shell::run;
use crate::theme::palette;

/// (emoji, words it is found by).
const LIST: &[(&str, &str)] = &[
    ("😀", "grinning smile happy"),
    ("😂", "joy laugh tears"),
    ("😌", "relieved calm slight smile"),
    ("😉", "wink"),
    ("😊", "blush smile"),
    ("😍", "heart eyes love"),
    ("😘", "kiss"),
    ("😎", "cool sunglasses"),
    ("😕", "confused thinking unsure"),
    ("😐", "neutral"),
    ("😢", "cry sad"),
    ("😭", "sob"),
    ("😡", "angry"),
    ("😱", "scream shock"),
    ("😴", "sleep"),
    ("🎊", "party celebrate confetti"),
    ("😃", "happy big smile grin"),
    ("😒", "unamused eye roll"),
    ("👍", "thumbs up yes good"),
    ("👎", "thumbs down no bad"),
    ("👏", "clap applause"),
    ("🙏", "pray thanks please"),
    ("💪", "strong muscle"),
    ("👋", "wave hello"),
    ("✌️", "peace victory"),
    ("👌", "ok perfect agree deal"),
    ("👀", "eyes look"),
    ("❤️", "heart love red"),
    ("💔", "broken heart"),
    ("💙", "blue heart"),
    ("💚", "green heart"),
    ("⭐", "star"),
    ("✨", "sparkles"),
    ("🔥", "fire hot"),
    ("💡", "idea light bulb"),
    ("🎉", "party popper tada"),
    ("🎂", "birthday cake"),
    ("🎁", "gift present"),
    ("🏆", "trophy win"),
    ("✅", "check done tick"),
    ("❌", "cross wrong no"),
    ("⚠️", "warning"),
    ("❓", "question"),
    ("❗", "exclamation"),
    ("📌", "pin"),
    ("📎", "paperclip attach"),
    ("📅", "calendar date"),
    ("⏰", "alarm clock time"),
    ("📧", "email mail"),
    ("📞", "phone call"),
    ("💻", "laptop computer"),
    ("📱", "mobile phone"),
    ("📷", "camera photo"),
    ("🎵", "music note"),
    ("📚", "books study"),
    ("📝", "memo note write"),
    ("🔒", "lock secure"),
    ("🔑", "key"),
    ("💰", "money bag"),
    ("🚀", "rocket launch"),
    ("🚗", "car"),
    ("✈️", "plane travel"),
    ("🏠", "home house"),
    ("🌍", "earth world globe"),
    ("☀️", "sun sunny"),
    ("🌙", "moon night"),
    ("☁️", "cloud"),
    ("☔", "rain umbrella"),
    ("❄️", "snow cold"),
    ("🌈", "rainbow"),
    ("🌱", "seedling plant grow"),
    ("🌸", "flower blossom"),
    ("🍕", "pizza food"),
    ("🍔", "burger food"),
    ("☕", "coffee tea hot drink"),
    ("🍺", "beer drink"),
    ("🍎", "apple fruit"),
    ("🐶", "dog"),
    ("🐱", "cat"),
    ("🐻", "bear"),
    ("🐼", "panda animal"),
    ("🐢", "turtle"),
];

#[derive(Default)]
pub struct Emoji {
    pub open: bool,
    filter: String,
    /// The picker was drawn last frame, so opening it clears and focuses the search box.
    shown: bool,
}

/// The emoji whose words contain every word of `filter` (all of them when it is empty).
pub fn matching(filter: &str) -> Vec<&'static str> {
    let words: Vec<String> = filter.split_whitespace().map(str::to_lowercase).collect();
    LIST.iter().filter(|(_, names)| words.iter().all(|w| names.contains(w.as_str()))).map(|(e, _)| *e).collect()
}

impl Emoji {
    pub fn ui(&mut self, app: &mut WordApp, ctx: &egui::Context) {
        if !self.open {
            self.shown = false;
            return;
        }
        let opening = !self.shown;
        self.shown = true;
        if opening {
            self.filter.clear();
        }
        let mut close = false;
        let mut pick = None;
        let modal = egui::Modal::new(egui::Id::unique("stardocs_emoji")).frame(crate::looks::dialog_frame());
        let shown = modal.show(ctx, |ui| {
            ui.set_width(360.0);
            let look = starbase_design::ui::Look::pick(crate::theme::is_dark());
            crate::looks::title(ui, "Emoji");
            ui.add_space(8.0);
            let search = starbase_design::ui::search_field(ui, look, "emoji_search", &mut self.filter, "Search emoji");
            crate::shell::target(ui.ctx(), "emoji: search", search.rect);
            if opening {
                search.request_focus();
            }
            ui.add_space(8.0);
            // Only emoji the interface fonts AND the page's fonts can draw: egui refuses a missing glyph, and the page would show a box.
            let font = egui::FontId::proportional(22.0);
            let found: Vec<&str> = matching(&self.filter)
                .into_iter()
                .filter(|e| ui.fonts_mut(|f| f.has_glyphs(&font, e)) && crate::bundled_fonts::body_can_draw(e))
                .collect();
            if found.is_empty() {
                ui.label(RichText::new("No emoji found").color(palette().text_dim));
            }
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for e in found {
                        let r = ui.add(egui::Button::new(RichText::new(e).size(22.0)).frame(false).min_size(vec2(36.0, 36.0)));
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, e));
                        if r.clicked() {
                            pick = Some(e);
                        }
                    }
                });
            });
            let buttons = starbase_design::ui::dialog_footer(ui, look, &["Close"], true);
            crate::shell::target(ui.ctx(), "emoji: close", buttons[0].rect);
            if buttons[0].clicked() {
                close = true;
            }
        });
        if shown.should_close() {
            close = true;
        }
        if let Some(e) = pick {
            self.open = false;
            run(app, "insert.symbol", json!({ "char": e }));
        } else if close {
            self.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::matching;

    #[test]
    fn search_finds_by_every_word() {
        assert_eq!(matching("").len(), super::LIST.len());
        assert!(matching("thumbs up").contains(&"👍"));
        assert!(!matching("thumbs up").contains(&"👎"));
        assert!(matching("zzzz").is_empty());
    }

    #[test]
    fn the_page_can_draw_the_emoji_it_offers() {
        crate::bundled_fonts::add();
        assert!(crate::bundled_fonts::body_can_draw("👍"), "the thumbs up needs a face in the page");
        let ok = super::LIST.iter().filter(|(e, _)| crate::bundled_fonts::body_can_draw(e)).count();
        assert!(ok * 10 >= super::LIST.len() * 8, "only {ok} of {} emoji drawable", super::LIST.len());
    }
}
