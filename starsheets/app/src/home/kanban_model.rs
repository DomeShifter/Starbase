//! The Kanban board model (board, columns, cards, search, numbering, moving) and the small pure
//! pieces that need no browser, compiled on every target so their tests run in the normal checks
//! (card 165). `kanban.rs` (the page itself) stays web-only.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use egui::Ui;
use serde::{Deserialize, Serialize};
use starbase_design::ui as blocks;

use crate::{house, theme};

pub(in crate::home) mod merge;

#[cfg(target_arch = "wasm32")]
fn random_52_bits() -> u64 {
    (js_sys::Math::random() * 2f64.powi(52)) as u64
}

#[cfg(not(target_arch = "wasm32"))]
fn random_52_bits() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish() >> 12
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Board {
    pub(super) columns: Vec<Column>,
    #[serde(default)]
    pub(super) numbering: bool,
    #[serde(default)]
    pub(super) last_number: u64,
    #[serde(default)]
    pub(super) archive: Vec<Card>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Column {
    pub(super) name: String,
    pub(super) limit: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) colour: Option<[u8; 3]>,
    pub(super) cards: Vec<Card>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Card {
    /// Stable id, so a merge can tell cards apart (card #112); 0 on boards saved before it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub(super) uid: u64,
    pub(super) title: String,
    #[serde(default)]
    pub(super) number: Option<u64>,
    pub(super) description: String,
    pub(super) label: String,
    pub(super) due: String,
    pub(super) checklist: Vec<(bool, String)>,
}

/// The note after a same-card clash: wraps to the window width, Dismiss on its own line so it is
/// always reachable (400-640 px windows). Returns true when Dismiss was clicked.
pub(super) fn merge_notice(ui: &mut Ui, notice: &str) -> bool {
    let mut dismiss = false;
    ui.vertical(|ui| {
        let label = ui.add(egui::Label::new(notice).wrap());
        house::target(ui.ctx(), "kanban:merge-notice", label.rect);
        let ok = ui.add(blocks::secondary_button(theme::look(), "Dismiss note"));
        dismiss = target(ui, "kanban:merge-notice-ok", ok);
    });
    dismiss
}

/// The "changed by someone else" note inside the card panel; true when Reload was clicked.
/// Drawn after the footer so it adds space below the buttons instead of pushing them down.
pub(super) fn remote_note(ui: &mut Ui, has_remote: bool) -> bool {
    if !has_remote {
        return false;
    }
    ui.separator();
    ui.label("Board changed by someone else. Your edits are kept until you reload.");
    let button = ui.add(blocks::secondary_button(theme::look(), "Reload"));
    target(ui, "kanban:reload-dialog", button)
}

pub(super) fn is_zero(n: &u64) -> bool {
    *n == 0
}

pub(super) fn new_uid() -> u64 {
    random_52_bits().max(1)
}

impl Default for Board {
    fn default() -> Self {
        Self {
            numbering: false,
            last_number: 0,
            archive: Vec::new(),
            columns: ["To do", "In progress", "Done"]
                .into_iter()
                .map(|name| Column { name: name.into(), limit: None, colour: None, cards: Vec::new() })
                .collect(),
        }
    }
}

pub(super) fn target(ui: &Ui, label: &str, response: egui::Response) -> bool {
    house::target(ui.ctx(), label, response.rect);
    response.clicked()
}

pub(super) type CardPosition = (usize, usize);

impl Board {
    pub(super) fn number_cards(&mut self) {
        let cards = self.columns.iter_mut().flat_map(|column| &mut column.cards).chain(&mut self.archive);
        for card in cards {
            if card.number.is_none()
                && let Some(number) = self.last_number.checked_add(1)
            {
                self.last_number = number;
                card.number = Some(number);
            }
        }
    }

    pub(super) fn normalize_numbering(&mut self) {
        let cards = self.columns.iter().flat_map(|column| &column.cards).chain(&self.archive);
        self.last_number = self.last_number.max(cards.filter_map(|card| card.number).max().unwrap_or_default());
        if self.numbering {
            self.number_cards();
        }
    }

    pub(super) fn move_card(&mut self, (from, index): CardPosition, (to, target): CardPosition) {
        if from == to && (index == target || index + 1 == target) {
            return;
        }
        let card = self.columns[from].cards.remove(index);
        let target = if from == to && index < target { target - 1 } else { target };
        self.columns[to].cards.insert(target, card);
    }
}

pub(super) fn same_card(a: &Card, b: &Card) -> bool {
    a.title == b.title && a.description == b.description && a.label == b.label && a.due == b.due && a.checklist == b.checklist
}

impl Card {
    /// Search filter (lower-cased query): text in the title, description or label, or the card's
    /// number typed as `120` or `#120` (card #120).
    pub(super) fn matches(&self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        let number = query.strip_prefix('#').unwrap_or(query).trim();
        if !number.is_empty() && self.number.is_some_and(|n| number.parse::<u64>() == Ok(n)) {
            return true;
        }
        [&self.title, &self.description, &self.label].iter().any(|text| text.to_lowercase().contains(query))
    }
}

/// Card 268: the checklist's Remove and Add buttons are shown only to someone who can save the board.
/// Here, not in the browser-only card window, so a native test covers it.
pub fn offers_checklist_changes(writable: bool) -> bool {
    writable
}

#[cfg(test)]
mod viewer_tests {
    use super::*;

    #[test]
    fn viewer_card_offers_no_checklist_editing() {
        assert!(offers_checklist_changes(true));
        assert!(!offers_checklist_changes(false));
    }
}

#[cfg(test)]
mod search_tests {
    use super::*;

    /// Card #120: a card is found by its number, with or without '#', and by text as before.
    #[test]
    fn search_finds_card_by_number() {
        let card = Card { title: "Kanban search".into(), number: Some(120), description: "Find it".into(), ..Default::default() };
        for (query, found) in [
            ("120", true),
            ("#120", true),
            ("# 120", true),
            ("12", false),
            ("121", false),
            ("#", false),
            ("kanban", true),
            ("find", true),
            ("", true),
            ("zzz", false),
        ] {
            assert_eq!(card.matches(query), found, "query {query:?}");
        }
        let unnumbered = Card { title: "Old".into(), ..Default::default() };
        assert!(!unnumbered.matches("120"));
    }
}

#[cfg(test)]
mod notice_tests {
    use super::*;
    use egui::vec2;

    /// Card #112: at 640 and 400 px the merge note wraps and Dismiss stays inside the window.
    #[test]
    fn merge_notice_wraps_and_dismiss_reachable() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let text = "Someone else changed the card \"A fairly long card title here\" at the same time as you. Both versions are kept: yours is the card marked \"(your copy)\".";
        for width in [640.0, 400.0] {
            let mut h = Harness::builder().with_size(vec2(width, 300.0)).build_ui(|ui| {
                merge_notice(ui, text);
            });
            h.run();
            let r = h.get_by_label("Dismiss note").rect();
            assert!(r.right() <= width && r.left() >= 0.0, "Dismiss off screen at {width}: {r:?}");
        }
    }
}

#[cfg(test)]
mod blank_board_tests {
    use super::*;

    /// Card 293 test 28: the board the server makes (`api/new?kind=board`) is today's new board.
    #[test]
    fn the_servers_blank_board_is_the_default_board() {
        let made: serde_json::Value = serde_json::from_str(starbase_templates::BLANK_BOARD).unwrap();
        assert_eq!(made, serde_json::to_value(Board::default()).unwrap());
        let read: Board = serde_json::from_str(starbase_templates::BLANK_BOARD).unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), starbase_templates::BLANK_BOARD);
    }
}
