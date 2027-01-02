//! File > Make a copy (card 639). Only the shape the tests need; the steps come next.
#![allow(dead_code, unused_variables, reason = "the steps come next")]
use std::cell::RefCell;
use std::rc::Rc;

use starbase_design::save_rules::Page as Shown;
use starbase_design::to_bin::Page;
use starbase_design::ui::{Confirm, Look};

pub const FAILED: &str = "";

pub fn may(shown: Shown, previewing: bool, moving: bool, version: &str) -> bool {
    false
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    pub id: Option<String>,
    pub name: String,
    pub newer: bool,
}

pub fn answer(got: Result<(u16, Vec<u8>), String>) -> Result<Made, String> {
    Err(String::new())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Do {
    Nothing,
    Copy { id: String, number: u32 },
    Stop(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    Open { id: String, name: String },
    Offer { id: String, name: String, newer: bool },
    Say(String),
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    Saving,
    Copying,
}

#[derive(Clone, Default)]
pub struct MakeCopy(Rc<RefCell<u32>>);

impl MakeCopy {
    pub fn start(&self, now: f64, page: Page, viewer: bool) {}

    pub fn running(&self) -> bool {
        false
    }

    pub fn step(&self, now: f64, page: Page, draw: impl FnOnce(Window) -> Confirm) -> Do {
        Do::Nothing
    }

    pub fn answered(&self, number: u32, answer: Result<Made, String>) -> Heard {
        Heard::Nothing
    }

    pub fn frame(&self, ctx: &egui::Context, page: Page, draw: impl FnOnce(Window) -> Confirm) -> Option<(String, u32)> {
        None
    }
}

pub fn show(ctx: &egui::Context, heard: Heard, open_tab: impl FnOnce(&str) -> bool) -> Option<(String, String, bool)> {
    None
}

pub fn say(ctx: &egui::Context, words: &str) {}

pub fn offer(ctx: &egui::Context, name: &str, newer: bool) {}

pub fn draw(ctx: &egui::Context, look: &Look, window: Window) -> (Confirm, Vec<egui::Rect>) {
    (Confirm::Open, Vec::new())
}
