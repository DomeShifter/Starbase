//! File › Version history in the browser (card 151): the shared panel on the right of the
//! slides, an older version shown read only in place of the presentation, Restore + Undo.
//! Replaces the old `History` dialog. Viewers see the list and previews, never Restore or Name
//! (the server says so in `can_restore`).

use crate::history::{CURRENT, Listing, listing};
use crate::server::{api, enc, fetch};
use serde_json::Value as Json;
use starbase_design::ui::Look;
use starbase_design::ui::version_history::{self as vh, Action, HistoryState, Ymd};
use std::cell::RefCell;
use std::rc::Rc;

/// What the presentation should do after this frame.
pub enum Show {
    /// Show these bytes read only (an older version).
    Version(Vec<u8>),
    /// Back to the file as it is now (re-read from the server).
    Current,
}

enum Reply {
    List(Result<Listing, ()>, bool),
    Bytes(Vec<u8>),
    Restored(u64),
    Reload,
    Failed(String),
}

pub struct Panel {
    inbox: Rc<RefCell<Vec<Reply>>>,
    id: String,
    pub st: HistoryState,
    list: Listing,
    /// The newest "Before restore" version after a restore (Undo restores it).
    undo_to: Option<String>,
    show: Vec<Show>,
    pub note: Option<String>,
    /// Height of the bar + read-only strip last frame (the room reserved above the slide).
    strip_h: f32,
}

impl Default for Panel {
    fn default() -> Self {
        Panel {
            inbox: Rc::default(),
            id: String::new(),
            st: HistoryState::new(today()),
            list: Listing::default(),
            undo_to: None,
            show: Vec::new(),
            note: None,
            strip_h: 0.0,
        }
    }
}

fn local(secs: i64) -> (Ymd, String) {
    let t = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(secs as f64 * 1000.0));
    (Ymd::new(t.get_full_year() as i32, t.get_month() as u8 + 1, t.get_date() as u8), format!("{:02}:{:02}", t.get_hours(), t.get_minutes()))
}

fn today() -> Ymd {
    local((js_sys::Date::now() / 1000.0) as i64).0
}

impl Panel {
    pub fn is_open(&self) -> bool {
        self.st.open
    }

    /// An older version is on screen (saving is off until it closes).
    pub fn previewing(&self) -> bool {
        self.st.selected.is_some_and(|v| v != CURRENT)
    }

    /// Reserves the room beside the panel and under the strip in `ui`, before the slide
    /// engine draws, so the slide and thumbnails re-fit instead of hiding under them.
    pub fn reserve(&self, ui: &mut egui::Ui) -> egui::Rect {
        vh::reserve_room(ui, &self.st, if self.previewing() { self.strip_h } else { 0.0 })
    }

    pub fn start(&mut self, id: &str, ctx: &egui::Context) {
        let toast = self.st.toast.take();
        *self = Panel { inbox: self.inbox.clone(), id: id.to_string(), ..Panel::default() };
        self.st.toast = toast;
        self.st.open = true;
        self.load(ctx, None);
    }

    fn load(&self, ctx: &egui::Context, before: Option<&str>) {
        let url = match before {
            Some(b) => api(&format!("api/files/{}/history?before={}&limit=100", self.id, enc(b))),
            None => api(&format!("api/files/{}/history", self.id)),
        };
        let (inbox, ctx, more) = (self.inbox.clone(), ctx.clone(), before.is_some());
        wasm_bindgen_futures::spawn_local(async move {
            let r = match fetch("GET", &url, None, None).await {
                Ok((200, _, body)) => Ok(listing(&serde_json::from_slice::<Json>(&body).unwrap_or_default(), &local)),
                _ => Err(()),
            };
            inbox.borrow_mut().push(Reply::List(r, more));
            ctx.request_repaint();
        });
    }

    fn post(&self, ctx: &egui::Context, url: String, done: Reply, what: &'static str) {
        let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let r = match fetch("POST", &url, None, None).await {
                Ok((200, ..)) => done,
                Ok((code, ..)) => Reply::Failed(format!("Couldn't {what} ({code}).")),
                Err(e) => Reply::Failed(format!("Couldn't reach the server: {e}")),
            };
            inbox.borrow_mut().push(r);
            ctx.request_repaint();
        });
    }

    fn fetch_version(&self, ctx: &egui::Context, v: &str) {
        let url = api(&format!("api/files/{}/versions/{}", self.id, enc(v)));
        let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let r = match fetch("GET", &url, None, None).await {
                Ok((200, _, body)) => Reply::Bytes(body),
                Ok((code, ..)) => Reply::Failed(format!("Couldn't open that version ({code}).")),
                Err(e) => Reply::Failed(format!("Couldn't reach the server: {e}")),
            };
            inbox.borrow_mut().push(r);
            ctx.request_repaint();
        });
    }

    /// What to show after this frame (taken once).
    pub fn take_show(&mut self) -> Vec<Show> {
        std::mem::take(&mut self.show)
    }

    /// JSON for the test hook (`"history": {…}`): the panel's state plus what Slides knows.
    pub fn snapshot(&self) -> String {
        let st = self.st.snapshot();
        // The panel's own keys at the top level (the shared real-input script reads them there).
        let st = st.strip_suffix('}').unwrap_or("{");
        let ids: Vec<&str> = self.list.ids.iter().map(|i| i.1.as_str()).collect();
        format!(
            "{},\"versions\":{},\"previewing\":{},\"undo\":{},\"note\":{}}}",
            st,
            serde_json::to_string(&ids).unwrap_or_default(),
            self.previewing(),
            self.undo_to.is_some(),
            serde_json::to_string(&self.note).unwrap_or_default()
        )
    }

    /// Draws the panel, the bar + read-only strip over the page, and the Undo message; returns
    /// the named rectangles for the test hook. `area` is the page under the menus.
    pub fn ui(&mut self, ctx: &egui::Context, look: &Look, area: egui::Rect) -> Vec<(String, egui::Rect)> {
        for r in std::mem::take(&mut *self.inbox.borrow_mut()) {
            match r {
                Reply::List(Ok(l), more) => {
                    if more {
                        self.list.append(l);
                    } else {
                        self.list = l;
                    }
                    self.st.error = false;
                    self.st.can_restore = self.list.can_restore;
                    self.st.can_copy = false;
                    self.st.has_more = self.list.more;
                }
                Reply::List(Err(()), _) => self.st.error = true,
                Reply::Bytes(b) => self.show.push(Show::Version(b)),
                Reply::Restored(v) => {
                    if let Some(row) = self.list.rows.iter().find(|r| r.v == v).cloned() {
                        self.st.restored(&row);
                    }
                    self.undo_to = None;
                    self.show.push(Show::Current);
                    // Find the "Before restore" version the server just kept, for Undo.
                    self.list = Listing::default();
                    self.load(ctx, None);
                }
                Reply::Reload => self.load(ctx, None),
                Reply::Failed(e) => {
                    self.st.restoring = false;
                    self.note = Some(e);
                }
            }
        }
        if self.undo_to.is_none() && self.st.toast.is_some() {
            self.undo_to =
                self.list.rows.iter().find(|r| r.mark == vh::Mark::BeforeRestore).and_then(|r| self.list.server_id(r.v)).map(str::to_string);
        }
        let mut outs = Vec::new();
        if self.st.open && self.st.selected.is_some_and(|v| v != CURRENT) {
            let shown = egui::Area::new(egui::Id::unique("slides-history-bar")).order(egui::Order::Foreground).fixed_pos(area.min).show(ctx, |ui| {
                ui.set_width(area.width() - vh::panel_width(area.width()));
                egui::Frame::new().fill(look.card).inner_margin(8).show(ui, |ui| {
                    outs.push(vh::history_bar(ui, look, &self.list.rows, &mut self.st));
                    outs.push(vh::read_only_strip(ui, look, None, &mut self.st));
                });
            });
            let h = shown.response.rect.height();
            if (h - self.strip_h).abs() > 0.5 {
                self.strip_h = h;
                ctx.request_repaint();
            }
            outs.push(vh::HistoryOut { targets: vec![("history:strip-room".into(), shown.response.rect)], ..Default::default() });
        }
        outs.push(vh::version_history(ctx, look, area, &self.list.rows, &mut self.st));
        outs.push(vh::restore_toast(ctx, look, area, &mut self.st));
        let mut targets = Vec::new();
        for out in outs {
            targets.extend(out.targets);
            for a in out.actions {
                self.act(ctx, a);
            }
        }
        targets
    }

    fn act(&mut self, ctx: &egui::Context, a: Action) {
        let sid = |v: u64| self.list.server_id(v).map(str::to_string);
        match a {
            Action::Select(v) if v == CURRENT => {
                self.st.selected = Some(CURRENT);
                self.show.push(Show::Current);
            }
            Action::Select(v) => {
                if let Some(s) = sid(v) {
                    self.st.selected = Some(v);
                    self.fetch_version(ctx, &s);
                }
            }
            Action::Close => {
                let was = self.previewing();
                self.st.open = false;
                self.st.selected = None;
                if was {
                    self.show.push(Show::Current);
                }
            }
            Action::Restore(v) if self.st.can_restore => {
                if let Some(s) = sid(v) {
                    self.st.restoring = true;
                    self.post(ctx, api(&format!("api/files/{}/versions/{}/restore", self.id, enc(&s))), Reply::Restored(v), "restore that version");
                }
            }
            Action::Name(v, name) if self.st.can_restore => {
                if let Some(s) = sid(v) {
                    let url = api(&format!("api/files/{}/versions/{}/name?name={}", self.id, enc(&s), enc(&name)));
                    self.st.naming = None;
                    self.post(ctx, url, Reply::Reload, "name that version");
                }
            }
            Action::Undo => {
                self.st.toast = None;
                if let Some(s) = self.undo_to.take() {
                    self.post(
                        ctx,
                        api(&format!("api/files/{}/versions/{}/restore", self.id, enc(&s))),
                        Reply::Restored(u64::MAX - 1),
                        "undo the restore",
                    );
                }
            }
            Action::LoadMore => {
                if let Some(b) = self.list.oldest().map(str::to_string) {
                    self.load(ctx, Some(&b));
                }
            }
            Action::Retry => self.load(ctx, None),
            // Compare and Make a copy are not offered in Slides yet (can_copy is off).
            _ => {}
        }
    }
}
