//! The "Insert image from Drive" dialog of Starbase Slides (web). Share is the shared Share
//! window (share.rs, card 159); Version history is history_web.rs.

use std::cell::RefCell;
use std::rc::Rc;

use egui::{RichText, Ui, vec2};
use serde_json::Value as Json;

use starbase_design::current::{radius, space, text};
use starbase_design::half_written::Search;

use crate::dialog_kit::{self as kit, look};
use crate::newest::Newest;
use crate::server::{api, fetch};

fn note(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(text::NOTE).color(look().dim));
}

/// The white card every dialog sits on.
fn card(ctx: &egui::Context) -> egui::Frame {
    egui::Frame::popup(&ctx.global_style()).fill(look().card).corner_radius(radius::PANEL).inner_margin(space::XL)
}

/// The dialog's title, in the shared title size.
fn title(ui: &mut Ui, t: &str) {
    starbase_design::ui::page_title(ui, look(), t);
}

fn error(ui: &mut Ui, e: &str) {
    ui.add(starbase_design::ui::copyable(RichText::new(e).size(text::NOTE).color(look().danger)));
}

/// Image types the picker lists (what Insert › Image › Upload from computer accepts).
const IMAGE_EXTS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "bmp"];
/// Bigger pictures are not offered (they would make the deck slow to open).
const MAX_IMAGE_BYTES: u64 = 25 * 1024 * 1024;

/// Whether a file name is a picture the deck can hold.
fn is_image(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| IMAGE_EXTS.contains(&e.to_lowercase().as_str()))
}

#[derive(Clone)]
struct Img {
    id: String,
    name: String,
    folder: String,
}

/// An answer, with the number of the request it belongs to.
enum PickReply {
    Listed(u64, Result<Vec<Img>, String>),
    Got(u64, Result<Vec<u8>, String>),
}

/// Insert › Image › From Drive: the person's own Drive pictures, searchable; a click takes the
/// picture and hands it to the shell ([`Pick::take`]), which puts it on the current slide.
#[derive(Default)]
pub struct Pick {
    inbox: Rc<RefCell<Vec<PickReply>>>,
    open: bool,
    loaded: bool,
    files: Vec<Img>,
    filter: String,
    error: Option<String>,
    /// The file being fetched (name), so a second click waits.
    fetching: Option<String>,
    listing: Newest,
    picture: Newest,
    chosen: Rc<RefCell<Option<(String, Vec<u8>)>>>,
}

impl Pick {
    pub fn start(&mut self, ctx: &egui::Context) {
        // The numbers go on: an answer to a window closed before must not fit this one.
        let (listing, picture) = (std::mem::take(&mut self.listing), std::mem::take(&mut self.picture));
        *self = Pick { inbox: self.inbox.clone(), chosen: self.chosen.clone(), open: true, listing, picture, ..Pick::default() };
        self.picture.cancel();
        let number = self.listing.ask();
        let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let r = match fetch("GET", &api("api/files"), None, None).await {
                Ok((200, _, bytes)) => {
                    let v: Json = serde_json::from_slice(&bytes).unwrap_or_default();
                    let mut files: Vec<Img> = v["files"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|f| is_image(f["name"].as_str().unwrap_or("")) && f["size"].as_u64().unwrap_or(0) <= MAX_IMAGE_BYTES)
                        .map(|f| Img {
                            id: f["id"].as_str().unwrap_or("").into(),
                            name: f["name"].as_str().unwrap_or("").into(),
                            folder: f["folder"].as_str().unwrap_or("").into(),
                        })
                        .collect();
                    files.sort_by_key(|f| f.name.to_lowercase());
                    Ok(files)
                }
                Ok((code, ..)) => Err(format!("Couldn't list your Drive ({code}).")),
                Err(e) => Err(format!("Couldn't reach the server: {e}")),
            };
            inbox.borrow_mut().push(PickReply::Listed(number, r));
            ctx.request_repaint();
        });
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The picture chosen since the last call: (file name, bytes).
    pub fn take(&self) -> Option<(String, Vec<u8>)> {
        self.chosen.borrow_mut().take()
    }

    pub fn ui(&mut self, ctx: &egui::Context) {
        for r in std::mem::take(&mut *self.inbox.borrow_mut()) {
            match r {
                PickReply::Listed(number, files) if self.listing.answered(number) => match files {
                    Ok(f) => {
                        self.files = f;
                        self.loaded = true;
                    }
                    Err(e) => self.error = Some(e),
                },
                PickReply::Got(number, picture) if self.picture.answered(number) => match (self.fetching.take(), picture) {
                    (Some(name), Ok(bytes)) => {
                        *self.chosen.borrow_mut() = Some((name, bytes));
                        self.open = false;
                    }
                    (None, Ok(_)) => {}
                    (_, Err(e)) => self.error = Some(e),
                },
                // Cancelled, or another was picked since.
                PickReply::Listed(..) | PickReply::Got(..) => {}
            }
        }
        if !self.open {
            return;
        }
        let mut close = false;
        let mut pick: Option<Img> = None;
        let id = egui::Id::unique("starslides_pick");
        let top = (ctx.content_rect().height() * 0.12).clamp(24.0, 120.0);
        let modal = egui::Modal::new(id).area(egui::Modal::default_area(id).anchor(egui::Align2::CENTER_TOP, vec2(0.0, top))).frame(card(ctx));
        let shown = modal.show(ctx, |ui| {
            ui.set_width(460.0);
            title(ui, "Insert image from Drive");
            ui.add_space(8.0);
            kit::text_box(ui, "Search your images", &mut Search(&mut self.filter), "Search your images");
            ui.add_space(8.0);
            let needle = self.filter.trim().to_lowercase();
            if !self.loaded {
                note(ui, "Loading…");
            } else {
                let shown: Vec<&Img> = self.files.iter().filter(|f| needle.is_empty() || f.name.to_lowercase().contains(&needle)).collect();
                if shown.is_empty() {
                    note(ui, if self.files.is_empty() { "No pictures in your Drive yet." } else { "No picture matches." });
                }
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for f in shown {
                        let detail = Some(f.folder.as_str()).filter(|d| !d.is_empty());
                        let r = ui.add_enabled_ui(self.fetching.is_none(), |ui| kit::pick_row(ui, &f.name, detail)).inner;
                        if r.clicked() {
                            pick = Some(f.clone());
                        }
                    }
                });
            }
            if self.fetching.is_some() {
                note(ui, "Adding the picture…");
            }
            if let Some(e) = &self.error {
                error(ui, e);
            }
            if kit::close_only(ui, "Cancel") {
                close = true;
            }
        });
        if close || shown.should_close() {
            self.open = false;
            self.fetching = None;
            self.listing.cancel();
            self.picture.cancel();
        } else if let Some(f) = pick {
            let number = self.picture.ask();
            self.error = None;
            self.fetching = Some(f.name.clone());
            let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
            wasm_bindgen_futures::spawn_local(async move {
                let r = match fetch("GET", &api(&format!("api/files/{}", f.id)), None, None).await {
                    Ok((200, _, bytes)) => Ok(bytes),
                    Ok((code, ..)) => Err(format!("Couldn't get that picture ({code}).")),
                    Err(e) => Err(format!("Couldn't reach the server: {e}")),
                };
                inbox.borrow_mut().push(PickReply::Got(number, r));
                ctx.request_repaint();
            });
        }
    }
}
