//! File › Version history in the browser (card 151): the shared panel on the right of the
//! slides, an older version shown read only in place of the presentation, Restore + Undo.
//! Replaces the old `History` dialog. Viewers see the list and previews, never Restore or Name
//! (the server says so in `can_restore`).

use crate::newest::Newest;
use crate::server::{api, fetch};
use starbase_design::browser_file::{checked, no_answer};
use starbase_design::ui::Look;
use starbase_design::ui::version_client::{self as vc, CURRENT, Client, Listing, Method, Req};
use starbase_design::ui::version_history::{self as vh};
use std::cell::RefCell;
use std::rc::Rc;

/// What the presentation should do after this frame.
pub enum Show {
    /// Show these bytes read only (an older version).
    Version(Vec<u8>),
    /// Back to the file as it is now (re-read from the server).
    Current,
    /// The same, after a Restore (or its Undo) changed the file with this id, which is in this folder.
    Restored(String, Option<String>),
}

enum Reply {
    /// The file it lists, the list, and whether it is the older rest of one.
    List(String, Result<Listing, String>, bool),
    /// The number of the request, and the version's bytes or why it can't be shown.
    Bytes(u64, Result<Vec<u8>, String>),
    /// The version, the file it was restored in, and the folder that file is in.
    Restored(String, String, Option<String>),
    Reload,
    /// What went wrong; `true`: a Restore did.
    Failed(String, bool),
}

pub struct Panel {
    inbox: Rc<RefCell<Vec<Reply>>>,
    id: String,
    /// The shared version client (list, selection, rules); Slides adds the preview and the calls.
    client: Client,
    show: Vec<Show>,
    /// The version asked for last. While it is on its way the page still shows another one.
    opening: Newest,
    /// The restore in flight is an Undo (no second "Restored" message).
    undoing: bool,
    /// The file a Restore was asked for that has no answer yet.
    asked: Option<String>,
    pub note: Option<String>,
    /// What went wrong, for the title row.
    news: Option<String>,
    /// Height of the bar + read-only strip last frame (the room reserved above the slide).
    strip_h: f32,
}

impl Default for Panel {
    fn default() -> Self {
        Panel {
            inbox: Rc::default(),
            id: String::new(),
            client: Client::default(),
            show: Vec::new(),
            opening: Newest::default(),
            undoing: false,
            asked: None,
            note: None,
            news: None,
            strip_h: 0.0,
        }
    }
}

impl Panel {
    pub fn is_open(&self) -> bool {
        self.client.open
    }

    /// An older version is on screen (saving is off until it closes).
    pub fn previewing(&self) -> bool {
        self.client.open && self.client.selected != CURRENT
    }

    /// Reserves the room beside the panel and under the strip in `ui`, before the slide
    /// engine draws, so the slide and thumbnails re-fit instead of hiding under them.
    pub fn reserve(&self, ui: &mut egui::Ui) -> egui::Rect {
        vh::reserve_room(ui, &self.client.panel, if self.previewing() { self.strip_h } else { 0.0 })
    }

    pub fn start(&mut self, id: &str, _ctx: &egui::Context) {
        let toast = self.client.panel.toast.take();
        self.id = id.to_string();
        self.note = None;
        self.opening.cancel();
        self.client.show();
        self.client.panel.toast = toast;
        // Compare and Make a copy are not offered in Slides yet.
        self.client.panel.can_copy = false;
    }

    /// The page moved to another file (a conflicted copy): the open panel shows that one's versions.
    pub fn follow(&mut self, id: &str, ctx: &egui::Context) {
        if self.client.open && !self.previewing() && self.id != id {
            self.start(id, ctx);
        }
    }

    /// Runs one of the shared client's requests: the call, and what its answer does.
    fn run(&mut self, ctx: &egui::Context, req: Req) {
        let Some((method, url)) = vc::request("api/files", &self.id, &req) else { return };
        let restore = matches!(req, Req::Restore(_));
        let shows = matches!(req, Req::Show(_));
        let number = if shows { self.opening.ask() } else { 0 };
        if restore {
            self.asked = Some(self.id.clone());
        }
        let (inbox, ctx, file) = (self.inbox.clone(), ctx.clone(), self.id.clone());
        let url = api(&url);
        wasm_bindgen_futures::spawn_local(async move {
            let post = method == Method::Post;
            let r = match checked(fetch(if post { "POST" } else { "GET" }, &url, None, None).await, vc::needs(&req)) {
                Ok((200, _, body)) => match req {
                    Req::Load | Req::Undo => Reply::List(file, Ok(Listing::parse_bytes(&body)), false),
                    Req::More(_) => Reply::List(file, Ok(Listing::parse_bytes(&body)), true),
                    Req::Show(_) | Req::Copy(_) => Reply::Bytes(number, Ok(body)),
                    Req::Restore(v) => {
                        let said: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                        Reply::Restored(v, file, said["folder"].as_str().map(str::to_string))
                    }
                    Req::Name(..) => Reply::Reload,
                    Req::Close => return,
                },
                Ok((code, ..)) => match req {
                    Req::Load | Req::More(_) => {
                        Reply::List(file, Err(format!("Couldn't load the version history ({code})")), matches!(req, Req::More(_)))
                    }
                    Req::Show(_) => Reply::Bytes(number, Err(format!("Couldn't open that version ({code})."))),
                    _ => Reply::Failed(format!("Couldn't {} ({code}).", what(&req)), restore),
                },
                Err(e) if shows => Reply::Bytes(number, Err(no_answer("Couldn't open that version", &e))),
                Err(e) => Reply::Failed(no_answer(&format!("Couldn't {}", what(&req)), &e), restore),
            };
            inbox.borrow_mut().push(r);
            ctx.request_repaint();
        });
    }

    /// A Restore of the file `id` was asked for, and the page does not know its outcome yet.
    pub fn restoring(&self, id: &str) -> bool {
        self.asked.as_deref() == Some(id) || self.show.iter().any(|s| matches!(s, Show::Restored(f, _) if f == id))
    }

    /// What to show after this frame (taken once).
    pub fn take_show(&mut self) -> Vec<Show> {
        std::mem::take(&mut self.show)
    }

    /// The version picked did not come on the page: back to the file as it is now, so that the list and
    /// Restore never name a version nobody sees.
    pub fn not_shown(&mut self) {
        self.client.select(CURRENT);
    }

    /// Something that went wrong, to tell the person (taken once).
    pub fn take_news(&mut self) -> Option<String> {
        self.news.take()
    }

    /// JSON for the test hook (`"history": {…}`): the panel's state plus what Slides knows.
    pub fn snapshot(&self) -> String {
        let st = self.client.panel.snapshot();
        // The panel's own keys at the top level (the shared real-input script reads them there).
        let st = st.strip_suffix('}').unwrap_or("{");
        let ids: Vec<&str> = self.client.list.iter().flatten().map(|v| v.id.as_str()).collect();
        format!(
            "{},\"versions\":{},\"previewing\":{},\"undo\":{},\"note\":{}}}",
            st,
            serde_json::to_string(&ids).unwrap_or_default(),
            self.previewing(),
            self.client.undo_id().is_some(),
            serde_json::to_string(&self.note).unwrap_or_default()
        )
    }

    /// Draws the panel, the bar + read-only strip over the page, and the Undo message; returns
    /// the named rectangles for the test hook. `area` is the page under the menus.
    pub fn ui(&mut self, ctx: &egui::Context, look: &Look, area: egui::Rect) -> Vec<(String, egui::Rect)> {
        let replies = std::mem::take(&mut *self.inbox.borrow_mut());
        for r in replies {
            match r {
                // The page may have moved on to another file since.
                Reply::List(file, page, more) => {
                    if file == self.id {
                        self.client.loaded(page, more);
                    }
                }
                // Only if it is still the one asked for (another may have been picked since).
                Reply::Bytes(number, version) => {
                    if self.opening.answered(number) && self.previewing() {
                        match version {
                            Ok(b) => self.show.push(Show::Version(b)),
                            Err(e) => {
                                self.note = Some(e.clone());
                                self.news = Some(e);
                                self.not_shown();
                            }
                        }
                    }
                }
                Reply::Restored(id, file, folder) => {
                    self.asked = None;
                    self.opening.cancel();
                    if std::mem::take(&mut self.undoing) {
                        self.client.close();
                        self.client.take_reqs();
                        self.client.panel.toast = None;
                    } else {
                        self.client.restored(&id);
                    }
                    self.show.push(Show::Restored(file, folder));
                    // Find the "Before restore" version the server just kept, for Undo.
                    self.run(ctx, Req::Load);
                }
                Reply::Reload => self.run(ctx, Req::Load),
                Reply::Failed(e, restore) => {
                    if restore {
                        self.asked = None;
                        self.undoing = false;
                    }
                    self.client.panel.restoring = false;
                    self.note = Some(e.clone());
                    self.news = Some(e);
                }
            }
        }
        // Restore restores the version picked in the list, so not while the page still shows another.
        self.client.panel.opening = self.opening.waiting() || !self.show.is_empty();
        let mut outs = Vec::new();
        let rows = self.client.rows();
        if self.previewing() {
            let shown = egui::Area::new(egui::Id::unique("slides-history-bar")).order(egui::Order::Foreground).fixed_pos(area.min).show(ctx, |ui| {
                ui.set_width(area.width() - vh::panel_width(area.width()));
                egui::Frame::new().fill(look.card).inner_margin(8).show(ui, |ui| {
                    outs.push(vh::history_bar(ui, look, &rows, &mut self.client.panel));
                    outs.push(vh::read_only_strip(ui, look, None, &mut self.client.panel));
                });
            });
            let h = shown.response.rect.height();
            if (h - self.strip_h).abs() > 0.5 {
                self.strip_h = h;
                ctx.request_repaint();
            }
            outs.push(vh::HistoryOut { targets: vec![("history:strip-room".into(), shown.response.rect)], ..Default::default() });
        }
        outs.push(vh::version_history(ctx, look, area, &rows, &mut self.client.panel));
        outs.push(vh::restore_toast(ctx, look, area, &mut self.client.panel));
        let mut targets = Vec::new();
        let mut actions = Vec::new();
        for out in outs {
            targets.extend(out.targets);
            actions.extend(out.actions);
        }
        let was = self.previewing();
        self.client.act(actions);
        for req in self.client.take_reqs() {
            match req {
                Req::Show(v) if v == CURRENT => {
                    self.opening.cancel();
                    self.show.push(Show::Current);
                }
                Req::Close => {
                    self.opening.cancel();
                    if was {
                        self.show.push(Show::Current);
                    }
                }
                // Undo restores the newest "Before restore" version of the list loaded after the restore.
                Req::Undo => {
                    if let Some(v) = self.client.undo_id() {
                        self.undoing = true;
                        self.run(ctx, Req::Restore(v));
                    }
                }
                req => self.run(ctx, req),
            }
        }
        targets
    }
}

/// What a failed call was trying to do ("Couldn't restore that version (500).").
fn what(req: &Req) -> &'static str {
    match req {
        Req::Restore(_) => "restore that version",
        Req::Name(..) => "name that version",
        Req::Show(_) | Req::Copy(_) => "open that version",
        _ => "load the version history",
    }
}
