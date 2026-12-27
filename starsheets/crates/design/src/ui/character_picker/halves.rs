//! What the character picker has besides its one list (card 625): the switch between its two halves,
//! the skin tone, and what stands under the emoji when their pictures can't be had.
use egui::{CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};

use super::{Answer, EMOJI_GLYPH, Half, Host, Keyboard, Picker, TILE};
use crate::current::{radius, size, space, text};
use crate::ui::{Look, focus_ring, segmented};

/// The hand on the button, and the names of its six skins.
const HAND: &str = "hand with fingers splayed";
const SKINS: [&str; 6] = ["Yellow", "Light", "Medium light", "Medium", "Medium dark", "Dark"];
/// The line that says the pictures did not come.
pub(super) const BANNER: f32 = 40.0;

/// Where the pictures of the emoji are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pictures {
    #[default]
    Here,
    Coming,
    Missing,
    /// They could not be had, and are being fetched once more.
    Again,
}

/// The emoji half's hand, in skin `tone`.
fn hand(tone: u8) -> std::borrow::Cow<'static, str> {
    Half::Emoji.library().entries.iter().find(|e| e.name == HAND).map_or("".into(), |e| e.toned(tone))
}

impl Picker {
    /// "Emoji | Special characters". The search box has the keyboard after a click on either.
    pub(super) fn switch(&mut self, ui: &mut Ui, h: &Host<'_>) {
        let (picked, parts) = segmented(ui, h.look, &Half::ALL.map(Half::name), self.half as usize, &[]);
        if let Some(half) = picked.and_then(|i| Half::ALL.get(i)) {
            self.half = *half;
            self.recent_now(h);
            self.tones = false;
            (self.over, self.shown) = (None, None);
        }
        if picked.is_some() || parts.iter().any(|r| r.clicked() || r.has_focus()) {
            self.focus_box(ui.ctx());
        }
    }

    /// The search box has the keyboard. Also when Tab came from elsewhere on the page to a button of the panel:
    /// there it would be neither the box's nor the page's.
    pub(super) fn focus_box(&mut self, ctx: &egui::Context) {
        self.keyboard = Keyboard::Box;
        self.fresh = true;
        ctx.memory_mut(|m| m.request_focus(Self::box_id()));
    }

    /// The button beside the search box.
    pub(super) fn tone_button(&mut self, ui: &Ui, r: Rect, h: &mut Host<'_>) {
        let look = h.look;
        let resp = ui.interact(r, ui.scope_id().with("picker_tone"), Sense::CLICK);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, self.tones, "Skin tone"));
        let corner = CornerRadius::same(radius::BUTTON.min(radius::PANEL));
        ui.painter().rect_filled(r, corner, if self.tones || resp.hovered() { look.hover } else { look.card });
        ui.painter().rect_stroke(r, corner, Stroke::new(1.0, look.edge), egui::StrokeKind::Inside);
        (h.paint)(ui, r, Half::Emoji, &hand(h.tone), 20.0, look.text);
        if resp.clicked() {
            self.tones = !self.tones;
        }
        resp.on_hover_text("Skin tone");
    }

    /// Six hands in a row under their button, over the list.
    pub(super) fn tone_list(&mut self, ui: &mut Ui, button: Rect, h: &mut Host<'_>) {
        if !self.tones {
            return;
        }
        let look = h.look;
        let pad = space::XS;
        let least = vec2(SKINS.len() as f32 * TILE + 2.0 * pad, TILE + 2.0 * pad);
        let area = Rect::from_min_size(pos2(button.right() - least.x, button.bottom() + pad), least);
        // What is under it can't be clicked through it.
        ui.interact(area, ui.scope_id().with("picker_tones"), Sense::CLICK);
        ui.painter().add(crate::ui::raised_box(look.card, look.edge).inner_margin(0).paint(area));
        for (tone, name) in (0u8..).zip(SKINS) {
            let r = Rect::from_min_size(area.min + vec2(pad + f32::from(tone) * TILE, pad), vec2(TILE, TILE));
            let resp = ui.interact(r, ui.scope_id().with(("picker_tone", tone)), Sense::CLICK);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, tone == h.tone, name));
            let (at, corner) = (r.shrink(1.0), CornerRadius::same(radius::PANEL));
            if tone == h.tone {
                ui.painter().rect_filled(at, corner, look.selected);
                focus_ring(ui.painter(), look, at, corner);
            } else if resp.hovered() {
                ui.painter().rect_filled(at, corner, look.hover);
            }
            (h.paint)(ui, r, Half::Emoji, &hand(tone), EMOJI_GLYPH, look.text);
            if resp.clicked() {
                self.asked.push(Answer::Tone(tone));
                self.tones = false;
            }
            resp.on_hover_text(name);
        }
        let away = |at: egui::Pos2| !area.contains(at) && !button.contains(at);
        if ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(away)) {
            self.tones = false;
            ui.ctx().request_repaint();
        }
    }

    /// The words under the list when the pictures did not come; `again`: they are being fetched once more.
    pub(super) fn banner(&mut self, ui: &mut Ui, r: Rect, look: &Look, again: bool) {
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("picker_banner").max_rect(r).layout(layout));
        let words = if again { "Loading the colour emoji again…" } else { "The colour emoji did not load." };
        ui.label(egui::RichText::new(words).size(text::BODY).color(look.text));
        ui.add_space(space::S);
        if !again && link(&ui, look, pos2(ui.cursor().left(), r.center().y), egui::Align2::LEFT_CENTER, "Try again") {
            self.asked.push(Answer::Retry);
        }
    }
}

/// Words in the accent colour that do something. They never take the keyboard, as nothing on the panel does.
pub(super) fn link(ui: &Ui, look: &Look, at: egui::Pos2, align: egui::Align2, words: &str) -> bool {
    let font = crate::header::bold(ui.ctx(), text::NOTE);
    let g = ui.painter().layout_no_wrap(words.to_string(), font, look.accent);
    let r = align.anchor_size(at, g.size() + vec2(2.0 * space::S, space::S));
    let resp = ui.interact(r, ui.scope_id().with(("picker_link", words)), Sense::CLICK);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, words));
    if resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(radius::PANEL), look.hover);
    }
    ui.painter().galley(r.center() - g.size() / 2.0, g, look.accent);
    resp.clicked()
}

/// The search box, and the skin tone's button at its right.
pub(super) fn button_beside(search: Rect) -> (Rect, Rect) {
    let button = Rect::from_min_max(pos2(search.right() - size::FIELD_HEIGHT, search.top()), search.max);
    (Rect::from_min_max(search.min, pos2(button.left() - space::S, search.bottom())), button)
}
