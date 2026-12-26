//! Card 182 PR 5: choosing several things at once on People (frames 6.1-6.3, 2.3). On the list,
//! Select ticks cards (people and not-named groups mixed); the selection bar offers Merge into
//! one (pick the name to keep; one server call, one Undo), Hide and Cancel. On a person's page,
//! Select ticks faces; the bar is only about whose faces they are (card 651, words in people_face_menu.rs).

use serde_json::json;
use starbase_design::ui::{SelectionAction, plural, selection_bar, tick_mark};

use super::super::albums::Card;
use super::super::{Got, PhotoMode};
use super::face_menu::{self, FaceAct, MARKS};
use super::fix::Job;
use super::pictures;
use crate::house;
use crate::store::Backend;
use crate::theme;

/// The "Merge into one" dialog's width (dialog S).
const MANY_W: f32 = 460.0;

/// The list's select mode: on, the ticked cards (in the order ticked) and, while the Merge into
/// one dialog is open, the chosen name to keep (an index into [`keep_choices`]).
#[derive(Default)]
pub(in crate::home) struct Many {
    pub on: bool,
    pub ids: Vec<String>,
    pub keep: Option<usize>,
}

impl Many {
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn test_state(&self) -> serde_json::Value {
        json!({"on": self.on, "ids": self.ids, "count": self.ids.len(), "dialog": self.keep.is_some(), "keep": self.keep})
    }

    pub fn toggle(&mut self, id: &str) {
        if let Some(i) = self.ids.iter().position(|x| x == id) {
            self.ids.remove(i);
        } else {
            self.ids.push(id.to_string());
        }
    }

    pub fn close(&mut self) {
        *self = Self::default();
    }
}

/// "3 selected" on the list's bar.
pub(super) fn count_words(n: usize) -> String {
    format!("{n} selected")
}

/// "1 face selected", "2 faces selected" on a person page's bar.
pub(super) fn faces_words(n: usize) -> String {
    plural(n as u64, "face selected", "faces selected")
}

/// The names offered to keep: named people first, then not-named groups, each by most pictures.
/// The first one is the default (a named one always wins over a group).
pub(super) fn keep_choices(cards: &[Card]) -> Vec<Card> {
    let mut v = cards.to_vec();
    v.sort_by(|a, b| a.name.is_empty().cmp(&b.name.is_empty()).then(b.count.cmp(&a.count)));
    v
}

/// A keep choice's label: the name, or "Not named yet (14 pictures)".
pub(super) fn keep_label(c: &Card) -> String {
    if c.name.is_empty() { format!("Not named yet ({})", pictures(c.count)) } else { c.name.clone() }
}

/// The dialog's title and line: "Merge 3 into one person?" / "All 242 pictures become one person.
/// You can undo this."
pub(super) fn many_words(cards: &[Card]) -> (String, String) {
    let all: u64 = cards.iter().map(|c| c.count).sum();
    (format!("Merge {} into one person?", cards.len()), format!("All {} become one person. You can undo this.", pictures(all)))
}

/// The Undo bar after it: "Merged 3 into Sam" (or "into one person" when a group is kept).
pub(super) fn many_done(n: usize, kept: &Card) -> String {
    if kept.name.is_empty() { format!("Merged {n} into one person") } else { format!("Merged {n} into {}", kept.name) }
}

impl PhotoMode {
    /// The ticked cards that are still on the list (a merge or hide elsewhere may have taken some).
    pub(super) fn many_cards(&mut self) -> Vec<Card> {
        let ppl = &self.alb.ppl;
        let all: Vec<&Card> = ppl.named.iter().chain(ppl.groups.iter()).collect();
        let cards: Vec<Card> = ppl.many.ids.iter().filter_map(|id| all.iter().find(|c| &c.id == id).map(|c| (*c).clone())).collect();
        if cards.len() != ppl.many.ids.len() && !ppl.named.is_empty() {
            self.alb.ppl.many.ids = cards.iter().map(|c| c.id.clone()).collect();
        }
        cards
    }

    /// The list's selection bar (it replaces the count line): "3 selected · Merge into one · Hide
    /// · Cancel". Esc cancels too.
    pub(super) fn many_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, store: &Backend) {
        let cards = self.many_cards();
        let n = cards.len();
        let acts = [SelectionAction::main("Merge into one", n >= 2), SelectionAction::plain("Hide", n >= 1), SelectionAction::plain("Cancel", true)];
        let (bar, b) = selection_bar(ui, theme::look(), &count_words(n), &acts);
        house::target(ctx, "people:select-bar", bar.rect);
        for (r, t) in b.iter().zip(["people:select-merge", "people:select-hide", "people:select-cancel-list"]) {
            house::target(ctx, t, r.rect);
        }
        if b[0].clicked() {
            self.alb.ppl.many.keep = Some(0);
        } else if b[1].clicked() {
            for c in &cards {
                self.people_post_quiet(ctx, store, &format!("api/photos/people/{}/ignore", c.id));
            }
            self.alb.ppl.many.close();
        } else if b[2].clicked() || (self.alb.ppl.many.keep.is_none() && starbase_design::typing::escape_pressed(ctx)) {
            self.alb.ppl.many.close();
        }
        self.many_dialog(ctx, store, &cards);
    }

    fn people_post_quiet(&mut self, ctx: &egui::Context, store: &Backend, url: &str) {
        self.people_post(ctx, store, url, json!({}));
    }

    /// "Merge 3 into one person?": pick the name to keep (radios), then one merge call; its answer
    /// shows the shared Undo bar.
    fn many_dialog(&mut self, ctx: &egui::Context, store: &Backend, cards: &[Card]) {
        let Some(mut keep) = self.alb.ppl.many.keep else { return };
        let choices = keep_choices(cards);
        if choices.len() < 2 {
            self.alb.ppl.many.keep = None;
            return;
        }
        let (title, line) = many_words(cards);
        let width = MANY_W.min(ctx.content_rect().width() - 2.0 * house::L);
        let (mut close, mut go, mut cancel) = (false, false, false);
        house::dialog(ctx, "people_many_merge", width, &title, Some(&mut close), |ui| {
            house::note(ui, &line);
            ui.add_space(house::M);
            let h = house::group_heading(ui, "Keep the name", "");
            house::target(ctx, "people:keep-heading", h.rect);
            for (i, c) in choices.iter().enumerate() {
                house::radio_row(ui, &format!("people:keep:{i}"), &mut keep, i, &keep_label(c), "");
            }
            ui.add_space(house::M);
            let b = starbase_design::ui::dialog_footer(ui, theme::look(), &["Cancel", "Merge"], true);
            house::target(ctx, "people:many-cancel", b[0].rect);
            house::target(ctx, "people:many-go", b[1].rect);
            cancel = b[0].clicked();
            go = b[1].clicked();
        });
        self.alb.ppl.many.keep = Some(keep);
        if go {
            let kept = choices[keep.min(choices.len() - 1)].clone();
            let ids: Vec<&str> = choices.iter().filter(|c| c.id != kept.id).map(|c| c.id.as_str()).collect();
            let ids_owned: Vec<String> = ids.iter().map(|s| s.to_string()).collect();
            let (words, name) = (many_done(choices.len(), &kept), kept.name.clone());
            let body = json!({"ids": ids, "into": kept.id});
            self.merge_call(ctx, store, "api/photos/people/merge".into(), body, Some("merge"), move |v| Got::Merged(v, words, name));
            let moved: Vec<String> = ids_owned;
            self.merge_now(&moved, &kept);
            self.alb.ppl.many.close();
        } else if cancel || close || starbase_design::typing::escape_pressed(ctx) {
            self.alb.ppl.many.keep = None;
        }
    }

    /// A person page's face bar (frame 2.3, card 651): "2 faces selected · Not Sam… · Yes, this is
    /// Sam · three dots · Cancel", in place of the toolbar while choosing. Not Sam asks first.
    pub(super) fn faces_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, store: &Backend, c: &Card) {
        let n = self.alb.ppl.selected.len();
        let (not, yes) = (face_menu::words(FaceAct::Not, &c.name, n), face_menu::words(FaceAct::Confirm, &c.name, n));
        // White: the button tints it in the colour of its words (a grey icon would look switched off).
        let dots = crate::icons::icon_in("more_vert", egui::Color32::WHITE);
        let acts = [
            SelectionAction::main(&not.label, n >= 1).tip(&not.tip),
            SelectionAction::plain(&yes.label, n >= 1).short("Yes").tip(&yes.tip),
            SelectionAction::plain(face_menu::MORE, true).icon(dots).tip(face_menu::MORE_TIP),
            SelectionAction::plain("Cancel", true).tip(face_menu::cancel_tip(n)),
        ];
        let (bar, b) = selection_bar(ui, theme::look(), &faces_words(n), &acts);
        house::target(ctx, "people:faces-bar", bar.rect);
        for (r, t) in b.iter().zip(["people:remove-selected", "people:confirm-selected", "people:select-more", "people:select-cancel"]) {
            house::target(ctx, t, r.rect);
        }
        // Esc belongs to an open menu first.
        let over = egui::Popup::is_any_open(ctx);
        let mut chosen = None;
        egui::Popup::menu(&b[2]).show(|ui| {
            let rows = MARKS.into_iter().chain([FaceAct::OnScreen]).zip(["people:notface-selected", "people:hide-selected", "people:select-shown"]);
            let acts: Vec<FaceAct> = rows.clone().map(|r| r.0).collect();
            house::menu(ui, face_menu::width(ui, &acts, &c.name, n));
            for (act, target) in rows {
                if act == FaceAct::OnScreen {
                    ui.separator();
                }
                if face_menu::row(ui, act, &c.name, n, target) {
                    chosen = Some(act);
                }
            }
        });
        let ids: Vec<i64> = self.alb.ppl.selected.iter().copied().collect();
        let ppl = &mut self.alb.ppl;
        if b[0].clicked() {
            ppl.fix.name.clear();
            ppl.confirm = Some(ids);
        } else if b[1].clicked() {
            self.fix_faces(ctx, store, c, Job::Confirm, ids, "");
        } else if chosen == Some(FaceAct::NotFace) {
            self.fix_faces(ctx, store, c, Job::NotFace, ids, "");
        } else if chosen == Some(FaceAct::Hide) {
            self.fix_faces(ctx, store, c, Job::Hide, ids, "");
        } else if chosen == Some(FaceAct::OnScreen) {
            let (lo, hi) = ppl.pages.shown;
            ppl.selected.extend(super::fix::shown_ids(&ppl.pages, lo..hi));
        } else if b[3].clicked() || (!over && ppl.confirm.is_none() && starbase_design::typing::escape_pressed(ctx)) {
            ppl.selected.clear();
            ppl.picking = false;
        }
    }

    /// A card's tick while choosing (frame 6.1): the circle at the top left (the card's tint is
    /// drawn under its face by the card).
    pub(super) fn many_mark(&self, p: &egui::Painter, rect: egui::Rect, on: bool) {
        tick_mark(p, theme::look(), rect.left_top() + egui::vec2(23.0, 23.0), 11.0, on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: &str, name: &str, count: u64) -> Card {
        Card { id: id.into(), name: name.into(), count, ..Default::default() }
    }

    #[test]
    fn named_comes_first_and_wins_by_default() {
        let cards = [card("g1", "", 14), card("p1", "Mae", 61), card("g2", "", 300), card("p2", "Sam", 214)];
        let k = keep_choices(&cards);
        assert_eq!(k.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["p2", "p1", "g2", "g1"]);
        assert_eq!(keep_label(&k[3]), "Not named yet (14 pictures)");
        assert_eq!(keep_label(&k[0]), "Sam");
    }

    #[test]
    fn words_count_everything() {
        let cards = [card("p1", "Sam", 214), card("g1", "", 14), card("g2", "", 14)];
        let (t, l) = many_words(&cards);
        assert_eq!(t, "Merge 3 into one person?");
        assert_eq!(l, "All 242 pictures become one person. You can undo this.");
        assert_eq!(count_words(3), "3 selected");
        assert_eq!(faces_words(1), "1 face selected");
        assert_eq!(faces_words(2), "2 faces selected");
        assert_eq!(many_done(3, &cards[0]), "Merged 3 into Sam");
        assert_eq!(many_done(2, &cards[1]), "Merged 2 into one person");
    }

    #[test]
    fn toggling_keeps_the_order_ticked() {
        let mut m = Many { on: true, ..Default::default() };
        for id in ["a", "b", "c", "a"] {
            m.toggle(id);
        }
        assert_eq!(m.ids, ["b", "c"]);
        m.close();
        assert!(!m.on && m.ids.is_empty());
    }
}
