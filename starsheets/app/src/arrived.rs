//! Messages that arrive by themselves (card 516). For now as before the card: one at a time, a new
//! one replaces the last, in a box that takes the keys and closes on Enter or Escape.
#![allow(dead_code)]

use std::cell::RefCell;

use gridcraft_engine::model::Workbook;
use gridcraft_ui_egui::SheetApp;

use crate::house;

thread_local! {
    static WAITING: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
}

pub fn say(_app: &SheetApp, title: &str, text: String, _place: Option<String>) {
    WAITING.set(Some((title.into(), text)));
}

pub fn not_saved(app: &SheetApp, why: &str) {
    say(app, "Starbase Sheets", format!("Couldn't save: {why}"), None);
}

pub fn save_works(_app: &SheetApp) {}

pub fn cells_changed(_before: &Workbook, _now: &Workbook) -> Option<String> {
    None
}

pub fn state(_app: &SheetApp) -> serde_json::Value {
    WAITING
        .with_borrow(|m| m.as_ref().map_or(serde_json::Value::Null, |(title, text)| serde_json::json!({ "title": title, "text": text, "count": 1 })))
}

#[derive(Default)]
pub struct Bar {
    pub(crate) escape: bool,
}

impl Bar {
    pub fn before(&mut self, _app: &SheetApp, ctx: &egui::Context, _menu: bool) {
        let Some((title, text)) = WAITING.with_borrow(Clone::clone) else { return };
        let mut closed = false;
        let mut ok = false;
        house::dialog(ctx, "starsheets_message", 420.0, &title, Some(&mut closed), |ui| {
            house::text(ui, &text);
            ok = house::actions(ui, &["Close"]).is_some() || ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape));
        });
        if closed || ok {
            WAITING.set(None);
        }
    }

    pub fn ui(&mut self, _app: &SheetApp, _ctx: &egui::Context, _inside: Option<egui::Rect>) {}
}

/// Tests can share a thread, and with it what waits.
#[cfg(test)]
pub fn empty() {
    WAITING.set(None);
}
