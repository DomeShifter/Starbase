//! Moving into and out of a shared drive (card 303 slice 6, D8).
//!
//! INTO a drive (Move to…, drag, cut and paste all end in `really_send`): nothing moves until the
//! person has read who loses access and who gains it (the drive's members). The list of who
//! loses it comes from the SERVER (`GET api/drives/<id>/move-preview`), read off the same lists
//! the move itself ends, never worked out here from what the app happens to have loaded. The
//! server removes those shares in the same step and Undo does not bring them back. If the
//! preview or the members cannot be read, or are still loading, nothing moves (fail closed).
//! Undo of a move OUT goes back into the drive, so it asks the same question first. OUT of a drive: Managers only; for anyone else it is
//! greyed with a reason (the server refuses too).

use super::drives::drive_id_of;
use super::*;
use starbase_design::ui::drive_move::{DriveMoveAsk, MOVE_OUT_MANAGER_ONLY, drive_move_dialog, loses_heading};

/// Home's state for moving files (card 348 H2): the questions a move waits for and the folder picker.
#[derive(Default)]
pub(super) struct MoveState {
    /// A move that hands things to someone else, waiting for its question.
    pub(super) pending_move: Option<PendingMove>,
    /// A move into a shared drive waiting for the warning to be answered (card 303 slice 6).
    pub(super) drive_move: Option<DriveMove>,
    pub(super) drive_move_seq: u64,
    /// Move to…: the folder picker, open for these items.
    pub(super) move_to: Option<MoveTo>,
}

/// A move into a drive waiting for the server's preview and then for "Move".
pub(super) struct DriveMove {
    pub(super) seq: u64,
    items: Vec<Item>,
    /// Every item being moved (some may already be in the drive).
    all: Vec<Item>,
    to: String,
    drive: String,
    /// The drive's members as (username, name); None until read.
    members: Option<Vec<(String, String)>>,
    /// The paths asked about (what the preview is for).
    froms: Vec<String>,
    /// The server's `move-preview` answer; None until read.
    preview: Option<Json>,
    /// A move OUT of a drive: the question is ready at once (the member count is known).
    out: Option<DriveMoveAsk>,
    /// An Undo of a move out that goes back into the drive: runs after "Move" (D8).
    undo: Option<super::undo::Action>,
}

impl DriveMove {
    /// Everything this question is about.
    pub(super) fn all_items(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().chain(&self.all)
    }

    pub(super) fn ready(&self) -> bool {
        self.members.is_some() && (self.preview.is_some() || self.out.is_some())
    }
}

/// The words of the question from the server's own answers (`GET api/drives/<id>` and
/// `…/move-preview`). Members never lose access; the mover is not listed (the server leaves both out).
pub(super) fn build_ask(what: &str, many: bool, drive_name: &str, members: usize, tops: &[String], preview: &Json) -> DriveMoveAsk {
    let mut names: Vec<String> = Vec::new();
    let mut links = false;
    let (mut inside_files, mut inside_folders, mut inside_people): (usize, usize, Vec<&str>) = (0, 0, Vec::new());
    let mut inside_links = false;
    let mut inside_seen: Vec<&str> = Vec::new();
    for l in preview["loses"].as_array().into_iter().flatten() {
        let path = l["path"].as_str().unwrap_or("");
        let inside = !tops.iter().any(|t| t == path);
        if inside && !inside_seen.contains(&path) {
            inside_seen.push(path);
            if l["folder"] == true {
                inside_folders += 1;
            } else {
                inside_files += 1;
            }
        }
        if let Some(u) = l["person"].as_str() {
            let name = l["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(u).to_string();
            if !names.contains(&name) {
                names.push(name);
            }
            if inside && !inside_people.contains(&u) {
                inside_people.push(u);
            }
        } else {
            links = true;
            inside_links |= inside;
        }
    }
    let kept: Vec<String> = preview["kept"].as_array().into_iter().flatten().filter_map(|k| k.as_str().map(str::to_string)).collect();
    let inside = inside_files + inside_folders;
    let inside_line = (inside > 0).then(|| {
        let what = match (inside_files, inside_folders) {
            (1, 0) => "1 file inside is".to_string(),
            (n, 0) => format!("{n} files inside are"),
            (0, 1) => "1 folder inside is".to_string(),
            _ => format!("{inside} items inside are"),
        };
        let who = match (inside_people.len(), inside_links) {
            (0, _) => "shared by a link".to_string(),
            (1, false) => "shared with 1 person".to_string(),
            (n, false) => format!("shared with {n} people"),
            (1, true) => "shared with 1 person and a link".to_string(),
            (n, true) => format!("shared with {n} people and a link"),
        };
        format!("{what} {who}.")
    });
    let n = members;
    let gains = (
        format!("The {n} members of {drive_name} will have access"),
        match kept.as_slice() {
            [] => "They can open and change it, as their role allows.".to_string(),
            [a] => format!("{a} already had it shared with them. They are a member, so they keep access."),
            _ => format!("{} already had it shared with them. They are members, so they keep access.", kept.join(", ")),
        },
    );
    let loses = loses_heading(&names, links).map(|h| {
        let why = match names.as_slice() {
            [] => String::new(),
            [a] => format!("{a} isn't in {drive_name}. "),
            _ => format!("They aren't in {drive_name}. "),
        };
        let tail = "Its sharing ends for good: Undo moves it back but doesn't bring the sharing back.";
        (h, format!("{why}{}{tail}", inside_line.map(|l| format!("{l} ")).unwrap_or_default()))
    });
    DriveMoveAsk {
        title: format!("Move {what} into {drive_name}?"),
        intro: if many {
            "They will belong to the drive, not to you. Their earlier versions go with them.".into()
        } else {
            "It will belong to the drive, not to you. Its earlier versions go with it.".into()
        },
        loses,
        gains,
    }
}

/// Shown instead of a move whose selection holds both drive items and other files.
pub(super) const MIXED_DRIVE_MOVE: &str = "Move items from a shared drive separately from your other files";

impl Home {
    /// Whether `items` hold BOTH things in a shared drive and things outside one. Decided by the
    /// path alone (a "+<id>" first segment, the server's own rule), never by the drive list.
    pub(super) fn mixed_drive_selection(&self, items: &[Item]) -> bool {
        let n = items.iter().filter(|i| self.item_in_drive(i)).count();
        n > 0 && n < items.len()
    }

    /// The drive id in `item`'s path (None: not in a drive). Needs no drive list, so a search
    /// result or a drive made a moment ago is still seen as a drive item (card 303 S6 round 3).
    pub(super) fn item_drive_id(&self, item: &Item) -> Option<String> {
        self.item_path(item).and_then(|p| drive_id_of(&p).map(str::to_string))
    }

    pub(super) fn item_in_drive(&self, item: &Item) -> bool {
        self.item_drive_id(item).is_some()
    }

    /// Whether `item` is in a drive where I am NOT known to be a Manager: an unknown drive (list
    /// not loaded, or not up to date) counts as no Manager, so nothing leaves it (fail closed).
    pub(super) fn item_in_drive_without_manager(&self, item: &Item) -> bool {
        self.item_drive_id(item).is_some_and(|id| !self.drive_info(&id).is_some_and(|d| d.manager()))
    }

    /// The drive's name for a sentence: its own name, or "a shared drive" when not known.
    pub(super) fn drive_name_or_generic(&self, id: &str) -> String {
        self.drive_info(id).map_or_else(|| "a shared drive".to_string(), |d| d.name.clone())
    }

    /// Search, Recent and Starred rows: the grey "in <drive>" line (with the drive icon) for a file
    /// inside a shared drive. Decided by the folder's "+<id>" path alone, like `item_drive_id`.
    pub(super) fn drive_row_line(&self, f: &FileRow) -> Option<String> {
        let listing = !self.finder.search.trim().is_empty() || matches!(self.view, Some(View::Recent | View::Starred));
        let id = drive_id_of(&f.folder).filter(|_| listing)?;
        Some(format!("in {}", self.drive_name_or_generic(id)))
    }

    /// "Show in <drive>" on a drive file's menu in Search, Recent and Starred: (drive id, the
    /// folder holding the file). Same listing rule as `drive_row_line`.
    pub(super) fn show_in_drive_target(&self, item: &Item) -> Option<(String, String)> {
        let Item::File(id) = item else { return None };
        let f = self.file(id)?;
        self.drive_row_line(f)?;
        Some((drive_id_of(&f.folder)?.to_string(), f.folder.clone()))
    }

    /// Why moving these items out of their drive is greyed (None: allowed or not in a drive).
    pub(super) fn move_out_reason(&self, items: &[Item]) -> Option<&'static str> {
        items.iter().any(|i| self.item_in_drive_without_manager(i)).then_some(MOVE_OUT_MANAGER_ONLY)
    }

    /// Whether a move of `items` into `folder` leaves a drive an Editor, a Viewer (or someone the
    /// drive list doesn't know) is in.
    pub(super) fn leaves_drive_unallowed(&self, items: &[Item], folder: &str) -> bool {
        items.iter().any(|i| self.item_in_drive_without_manager(i) && self.item_drive_id(i).as_deref() != drive_id_of(folder))
    }

    /// The first step of every move into a drive: ask the server who has the items and who the
    /// members are. Returns false when this move is not into a drive (go ahead).
    pub(super) fn start_drive_move(&mut self, ctx: &egui::Context, items: &[Item], folder: &str) -> bool {
        let Some(drive) = drive_id_of(folder).map(str::to_string) else { return self.start_move_out(items, folder) };
        let outside: Vec<Item> =
            items.iter().filter(|i| self.item_path(i).is_none_or(|p| drive_id_of(&p) != Some(drive.as_str()))).cloned().collect();
        if outside.is_empty() {
            return false;
        }
        // Who loses access is the server's to say (move-preview), asked about every outside item by
        // its path. An item the app can't place can't be checked: drop the move.
        let froms: Vec<String> = outside.iter().filter_map(|i| self.item_path(i)).collect();
        if froms.len() != outside.len() {
            self.error = Some("Couldn't check who has access, so nothing was moved. Try again.".into());
            return true;
        }
        self.ask_drive(ctx, outside, items.to_vec(), folder, drive, froms, None);
        true
    }

    /// Sends the two reads (members, preview) and waits for both. `undo`: an Undo that goes back
    /// into the drive, run after "Move".
    #[allow(clippy::too_many_arguments)]
    pub(super) fn ask_drive(
        &mut self,
        ctx: &egui::Context,
        outside: Vec<Item>,
        all: Vec<Item>,
        to: &str,
        drive: String,
        froms: Vec<String>,
        undo: Option<super::undo::Action>,
    ) {
        self.moves.drive_move_seq += 1;
        let seq = self.moves.drive_move_seq;
        call_any(&self.store, &self.inbox, ctx, Method::Get, format!("api/drives/{drive}"), None, move |r| {
            Reply::Drive(super::drives::Reply::MoveMembers(seq, server_answer(r)))
        });
        let url = format!("api/drives/{drive}/move-preview?from={}", enc(&froms.join("\n")));
        call_any(&self.store, &self.inbox, ctx, Method::Get, url, None, move |r| {
            Reply::Drive(super::drives::Reply::MoveShare(seq, 0, server_answer(r)))
        });
        self.moves.drive_move =
            Some(DriveMove { seq, items: outside, all, to: to.to_string(), drive, members: None, froms, preview: None, out: None, undo });
    }

    /// A move OUT of a drive into somewhere that is not that drive (Managers only; D8): the
    /// members lose access and the item becomes the mover's. Asks first; false = not a move out.
    fn start_move_out(&mut self, items: &[Item], folder: &str) -> bool {
        let Some(from_id) = items.iter().find_map(|i| self.item_drive_id(i).filter(|id| drive_id_of(folder) != Some(id.as_str()))) else {
            return false;
        };
        // A drive the list doesn't know has no member count to warn with: nothing moves.
        let Some(from) = self.drive_info(&from_id).cloned().filter(|d| d.members > 0) else {
            self.error = Some("Couldn't check who is in the drive, so nothing was moved. Try again.".into());
            return true;
        };
        let what = if items.len() == 1 { format!("\u{201c}{}\u{201d}", self.label_of(&items[0])) } else { format!("{} items", items.len()) };
        let (n, drive) = (from.members, from.name.clone());
        let ask = DriveMoveAsk {
            title: format!("Move {what} out of {drive}?"),
            intro: "Drive members lose access; it becomes yours.".into(),
            loses: Some((
                format!("The {n} members of {drive} will lose access"),
                "It stops being the drive's and becomes yours alone. Their stars and recent rows for it go too.".into(),
            )),
            gains: (format!("It goes into {}", self.folder_label(folder)), "Only you can open it, unless you share it again.".into()),
        };
        self.moves.drive_move_seq += 1;
        self.moves.drive_move = Some(DriveMove {
            seq: self.moves.drive_move_seq,
            items: items.to_vec(),
            all: items.to_vec(),
            to: folder.to_string(),
            drive: from.id.clone(),
            members: Some(Vec::new()),
            froms: Vec::new(),
            preview: None,
            out: Some(ask),
            undo: None,
        });
        true
    }

    /// One item of a move answered: what `did` does, and a refused one is kept to say which stayed.
    pub(super) fn did_move(&mut self, ctx: &egui::Context, group: u64, name: &str, r: Result<Option<undo::Step>, String>) {
        if let Err(e) = &r {
            self.undo.stayed(group, name, e);
        }
        let many = self.undo.is_many(group);
        self.did(ctx, group, r, many);
    }

    /// One item of a move answered (see `Reply::DidMove`); a refusal in a bigger move is summed up
    /// once all have answered ("Moved 2 of 3. Stayed where they were: …").
    pub(super) fn did(&mut self, ctx: &egui::Context, group: u64, r: Result<Option<undo::Step>, String>, quiet: bool) {
        let now = ctx.input(|i| i.time);
        let step = match r {
            Ok(step) => step,
            Err(e) => {
                if !e.is_empty() && !quiet {
                    self.error = Some(e);
                }
                None
            }
        };
        self.undo.answered(group, step, now);
        if let Some(all) = self.undo.all_stayed.take() {
            self.error = Some(all);
        }
        if self.undo.only_jobs_left(group) {
            if self.list_flight.renames.remove(&group) {
                self.refresh_rows(ctx);
            } else {
                self.refresh(ctx);
            }
            self.reload_access(ctx);
            self.photos.person_files_changed(ctx, &self.store, false);
        }
    }

    /// A sharing or members answer. `Err` = the server could not tell: the move is dropped, with
    /// the server's own words when it refused on purpose (too many items, a busy drive).
    pub(super) fn drive_move_answer(&mut self, seq: u64, what: Result<(Option<usize>, Json), Option<String>>) {
        let Some(dm) = self.moves.drive_move.as_mut().filter(|d| d.seq == seq) else { return };
        match what {
            Err(said) => {
                // Nothing was undone: the next Undo is for the same action.
                let undone = self.moves.drive_move.take().and_then(|d| d.undo);
                self.error = Some(match (said, &undone) {
                    (Some(said), _) => said,
                    (None, Some(_)) => "Couldn't check who has access, so Undo did nothing: the files stay where they are. Try Undo again.".into(),
                    (None, None) => "Couldn't check who has access, so nothing was moved. Try again.".into(),
                });
                if let Some(action) = undone {
                    self.undo.put_back(action);
                }
            }
            // The preview (the server's list of who loses access).
            Ok((Some(_), v)) => dm.preview = Some(v),
            Ok((None, v)) => {
                dm.members = Some(
                    v["members"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|m| {
                            let u = m["username"].as_str()?;
                            Some((u.to_string(), m["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(u).to_string()))
                        })
                        .collect(),
                )
            }
        }
    }

    /// The words the open question shows (None while the answers are still coming or no move waits).
    pub(super) fn drive_move_ask(&self) -> Option<DriveMoveAsk> {
        let dm = self.moves.drive_move.as_ref().filter(|d| d.ready())?;
        if let Some(out) = &dm.out {
            return Some(out.clone());
        }
        let name = self.drive_info(&dm.drive).map_or_else(|| "the drive".to_string(), |d| d.name.clone());
        let what = if dm.items.len() == 1 { format!("\u{201c}{}\u{201d}", self.label_of(&dm.items[0])) } else { format!("{} items", dm.items.len()) };
        let mut ask = build_ask(&what, dm.items.len() > 1, &name, dm.members.as_ref().map_or(0, Vec::len), &dm.froms, dm.preview.as_ref()?);
        if dm.undo.is_some() {
            ask.title = format!("Move {what} back into {name}?");
        }
        Some(ask)
    }

    pub(super) fn drive_move_ui(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.drive_move_ask() else { return };
        crate::input::note_modal(ctx);
        let (answer, targets) = drive_move_dialog(ctx, theme::look(), "drive:movein", &ask);
        for (n, r) in targets {
            house::target(ctx, &n, r);
        }
        match answer {
            starbase_design::ui::Confirm::Cancel => {
                // "Not now": that Undo can be asked for again.
                if let Some(action) = self.moves.drive_move.take().and_then(|dm| dm.undo) {
                    self.undo.put_back(action);
                }
            }
            starbase_design::ui::Confirm::Yes => {
                if let Some(dm) = self.moves.drive_move.take() {
                    match dm.undo {
                        Some(action) => self.run_undo(ctx, action),
                        None => self.send_unchecked(ctx, dm.all, &dm.to, true),
                    }
                }
            }
            starbase_design::ui::Confirm::Open => {}
        }
    }

    /// For the test hook: is a move into a drive waiting for an answer?
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(super) fn drive_move_state(&self) -> Json {
        serde_json::json!({
            "waiting": self.moves.drive_move.is_some(),
            "asked": self.drive_move_ask().map(|a| serde_json::json!({ "title": a.title, "loses": a.loses.as_ref().map(|l| l.0.clone()), "loses_line": a.loses.map(|l| l.1), "gains": a.gains.0 })),
        })
    }
}

/// A members or preview reply: its JSON, or why not. The server's own words come through for a
/// refusal it means (400: too many items; 409: busy or changed), never for a failure (None).
pub(super) fn server_answer(r: Result<Vec<u8>, (u16, String)>) -> Result<Json, Option<String>> {
    match r {
        Ok(b) => serde_json::from_slice(&b).map_err(|_| None),
        Err((400 | 409, said)) if !said.trim().is_empty() => Err(Some(said)),
        Err(_) => Err(None),
    }
}
