//! Card 293 step 5: Drive's side of the shared New popup (`starbase_design::ui::new_dialog`) for
//! documents, spreadsheets, presentations and Kanban boards, from Drive's New menu, the folder's right-click
//! menu, the app home pills and `?new=<kind>&dir=<folder>`.
//!
//! The file is made when Create is pressed (`POST api/new` with the popup's token, so a second
//! press or a retry makes no second file); Cancel, ✕ and Esc make nothing. The new file opens in
//! this same tab (James, card 293 Q5: Back returns to Drive).

use super::*;
use starbase_design::ui::folder_browse::{Ask, Place};
use starbase_design::ui::new_dialog::{Choice, GIVE_UP_AFTER, NewEvent, NewKind, NewState, NewView, OFFLINE, new_dialog};

/// The open popup.
pub(super) struct NewPopup {
    pub(super) state: NewState,
    choices: Vec<Choice>,
    /// The default folder was view-only, so the popup saves in My files: that folder's name.
    fell_back_from: Option<String>,
}

/// The kind `?new=` / an app home names ("doc", "sheet", "slides", "board"). Notebooks are not
/// Drive files since card 311: the Notes app makes them (`notes/app.rs`).
pub(super) fn kind_of(api: &str) -> Option<NewKind> {
    match api {
        "doc" => Some(NewKind::Document),
        "sheet" => Some(NewKind::Spreadsheet),
        "slides" => Some(NewKind::Presentation),
        "board" => Some(NewKind::Board),
        _ => None,
    }
}

/// The templates offered in the popup for `kind` (Blank is added by the popup).
pub(super) fn choices(kind: NewKind) -> Vec<Choice> {
    use starbase_templates::Kind;
    let k = match kind {
        NewKind::Document => Kind::Document,
        NewKind::Spreadsheet => Kind::Spreadsheet,
        NewKind::Presentation => Kind::Presentation,
        NewKind::Board | NewKind::Notebook => return Vec::new(),
    };
    starbase_templates::of(k).map(|t| Choice::new(t.key, t.name, t.blurb).with_preview(starbase_templates::preview(t.key))).collect()
}

/// 16 random hex digits: the popup's `token` (one per popup, kept across retries).
fn token() -> String {
    #[cfg(target_arch = "wasm32")]
    let (a, b) = ((js_sys::Math::random() * 4_294_967_296.0) as u64, (js_sys::Math::random() * 4_294_967_296.0) as u64);
    #[cfg(not(target_arch = "wasm32"))]
    let (a, b) = {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        (t & 0xffff_ffff, (t >> 32) ^ N.fetch_add(0x9e37_79b9, Ordering::Relaxed))
    };
    format!("{:016x}", (a << 32) | (b & 0xffff_ffff))
}

/// "a" + "b/c" → "a/b/c" (either may be empty).
fn joined(place: &str, at: &str) -> String {
    match (place.is_empty(), at.is_empty()) {
        (true, _) => at.to_string(),
        (_, true) => place.to_string(),
        _ => format!("{place}/{at}"),
    }
}

impl Home {
    /// The places the popup's Save in offers (the Move picker's: My files, folders shared with
    /// me that I can edit, and for the server's owner everyone's).
    fn new_places(&self) -> Vec<Place> {
        self.move_places().into_iter().map(|(id, label)| Place { id, label }).collect()
    }

    /// The place holding `folder` (the longest one it is under) and the path inside it.
    fn place_of(&self, folder: &str) -> (String, String) {
        self.new_places()
            .iter()
            .filter(|p| p.id.is_empty() || under(folder, &p.id))
            .max_by_key(|p| p.id.len())
            .map(|p| (p.id.clone(), folder.strip_prefix(&p.id).unwrap_or("").trim_start_matches('/').to_string()))
            .unwrap_or_else(|| (String::new(), folder.to_string()))
    }

    /// I may make files in `folder` (a folder not listed yet counts as yes: the server decides).
    fn may_make_in(&self, folder: &str) -> bool {
        self.folder(folder).is_none_or(|f| may_edit(&f.role))
    }

    /// Opens the popup for `kind`, saving in `folder` (My files when that is view-only).
    pub(super) fn open_new(&mut self, ctx: &egui::Context, kind: NewKind, folder: &str) {
        let Some(mine) = self.mine_root().map(str::to_string) else {
            self.error = Some("My files is unavailable.".into());
            return;
        };
        let (folder, fell_back_from) = if self.may_make_in(folder) { (folder.to_string(), None) } else { (mine, Some(name_of(folder).to_string())) };
        let (place, at) = self.place_of(&folder);
        self.new_popup = Some(NewPopup { state: NewState::new(kind, &place, &at, &token()), choices: choices(kind), fell_back_from });
        ctx.request_repaint();
    }

    /// Answers the Save in picker's "what's inside" from the folders Drive has loaded.
    fn answer_new_browse(&self, p: &mut NewPopup, ask: Ask) {
        let Ask::Browse { place, at } = ask else { return };
        let full = joined(&place, &at);
        let (folders, here) = self.new_folders(&full);
        if let Some(b) = p.state.picker.as_mut() {
            b.set_folders(&place, &at, folders);
            b.block_here(&place, &at, here);
        }
    }

    /// The popup, each frame while it is open.
    pub(super) fn new_popup_ui(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.new_popup.take() else { return };
        let now = ctx.input(|i| i.time);
        if let starbase_design::ui::new_dialog::Phase::Creating { since } = p.state.phase {
            if now - since > GIVE_UP_AFTER {
                p.state.failed(OFFLINE);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
        }
        let full = joined(&p.state.place, &p.state.folder);
        let place_label = self.new_places().into_iter().find(|x| x.id == p.state.place).map_or_else(|| "My files".to_string(), |x| x.label);
        let place_words = std::iter::once(place_label.clone())
            .chain(p.state.folder.split('/').filter(|s| !s.is_empty()).map(str::to_string))
            .collect::<Vec<_>>()
            .join(" \u{203a} ");
        let place_name = if p.state.folder.is_empty() { place_label } else { name_of(&p.state.folder).to_string() };
        let taken: Vec<String> = self.files.iter().filter(|f| f.folder == full).map(|f| f.name.clone()).collect();
        let owner = (!self.may_make_in(&full)).then(|| self.person(space_of(&full)));
        let view = NewView {
            place_words: &place_words,
            place_name: &place_name,
            taken: &taken,
            view_only: owner.as_deref(),
            fell_back_from: p.fell_back_from.as_deref(),
            choices: &p.choices,
            new_tab: false,
        };
        let out = new_dialog(ctx, theme::look(), &mut p.state, &view, &|n, c| crate::icons::icon_in(n, c));
        for (name, rect) in &out.targets {
            house::target(ctx, name, *rect);
        }
        let mut keep = true;
        for e in out.events {
            match e {
                NewEvent::Create(mut ask) => {
                    ask.folder = joined(&ask.place, &ask.folder);
                    let token = ask.token.clone();
                    call_any(&self.store, &self.inbox, ctx, Method::Post, ask.query(), None, move |r| {
                        Reply::Made(
                            token,
                            match r {
                                Ok(b) => {
                                    let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                                    Ok((v["id"].as_str().unwrap_or("").to_string(), v["name"].as_str().unwrap_or("").to_string()))
                                }
                                Err((0, _)) => Err(OFFLINE.to_string()),
                                Err((_, words)) if words.is_empty() => Err(OFFLINE.to_string()),
                                Err((_, words)) => Err(words),
                            },
                        )
                    });
                }
                NewEvent::Cancel => keep = false,
                NewEvent::Change => {
                    let ask = p.state.open_picker(self.new_places());
                    self.answer_new_browse(&mut p, ask);
                }
                NewEvent::Browse(ask) => self.answer_new_browse(&mut p, ask),
                // The Move picker offers no "+ New folder" here either (folderpick.rs).
                NewEvent::NewFolder | NewEvent::Chosen { .. } | NewEvent::Picked(_) | NewEvent::NameEdited => {}
            }
        }
        if keep {
            self.new_popup = Some(p);
        }
    }

    /// `api/new` answered: open the new file in this tab, or show why not in the popup.
    pub(super) fn new_made(&mut self, ctx: &egui::Context, token: &str, made: Result<(String, String), String>) {
        // Cancelled after a failure: a late answer opens nothing (the file stays, card 293 Q2). An
        // answer for another ask (a popup cancelled and opened again, or an older try) is not this
        // popup's: it is ignored too.
        let Some(p) = self.new_popup.as_mut() else { return };
        if p.state.token != token {
            return;
        }
        match made {
            Ok((id, name)) => {
                let board = p.state.kind == NewKind::Board;
                self.new_popup = None;
                // A board opens in this view (card 293 Q5), with a history entry (Kanban is
                // web-only: elsewhere it opens like any other file).
                #[cfg(target_arch = "wasm32")]
                if board {
                    self.open_made_board(ctx, &id, &name);
                    return;
                }
                let _ = (board, ctx);
                if let Err(e) = self.store.open_here(&id, &name) {
                    self.error = Some(e);
                }
            }
            Err(words) => p.state.failed(&words),
        }
    }

    /// The desktop's `--home --new <kind>`: the popup opens on the first frame, as `?new=` does.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn ask_new(&mut self, kind: &str) {
        self.want_new = Some(kind.to_string());
    }

    /// `?new=<kind>` on arrival (or the desktop's `--new <kind>`): the popup in `?dir=` (or My files).
    pub(super) fn start_new(&mut self, ctx: &egui::Context) {
        let asked = self.want_new.take().or_else(|| self.store.start_new());
        let Some(kind) = asked.as_deref().and_then(kind_of) else { return };
        if kind == NewKind::Presentation && !self.store.has_slides() {
            return;
        }
        let folder = self.open_dir.clone().or_else(|| self.mine_root().map(str::to_string)).unwrap_or_default();
        self.open_new(ctx, kind, &folder);
    }
}

#[cfg(test)]
#[path = "newfile_tests.rs"]
mod tests;
