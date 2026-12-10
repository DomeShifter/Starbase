//! Moving into and out of a shared drive (card 303 slice 6, D8).
//!
//! INTO a drive (Move to…, drag, cut and paste all end in `really_send`): nothing moves until the
//! person has read who loses access (everyone the item is shared with who is not a member, and
//! any link) and who gains it (the drive's members). The server removes those shares in the same
//! step and Undo does not bring them back. If the sharing or the members cannot be read, the move
//! is dropped with a message (fail closed). OUT of a drive: Managers only; for anyone else it is
//! greyed with a reason (the server refuses too).

use super::drives::drive_id_of;
use super::*;
use starbase_design::ui::drive_move::{DriveMoveAsk, MOVE_OUT_MANAGER_ONLY, drive_move_dialog, loses_heading};

/// A move into a drive waiting for the sharing answers and then for "Move".
pub(super) struct DriveMove {
    pub(super) seq: u64,
    items: Vec<Item>,
    /// Every item being moved (some may already be in the drive).
    all: Vec<Item>,
    to: String,
    drive: String,
    /// The drive's members as (username, name); None until read.
    members: Option<Vec<(String, String)>>,
    /// One sharing answer per outside item; None until read.
    shares: Vec<Option<Json>>,
    /// Items inside a moved folder that have sharing, as the server's own list says (D8).
    inner: Vec<Inner>,
    /// A move OUT of a drive: the question is ready at once (the member count is known).
    out: Option<DriveMoveAsk>,
}

/// One file or folder inside a moved folder that is shared (from the server's `api/files` rows).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Inner {
    pub(super) folder: bool,
    /// (username, name) of everyone it is shared with by name.
    pub(super) people: Vec<(String, String)>,
    /// A link (signed-in or public) is on.
    pub(super) link: bool,
}

impl DriveMove {
    pub(super) fn ready(&self) -> bool {
        self.members.is_some() && self.shares.iter().all(Option::is_some)
    }
}

/// The words of the question from the server's own answers (`GET api/drives/<id>` and the items'
/// `…/sharing`). Members never lose access; the mover (`owner` rows) is not listed.
pub(super) fn build_ask(what: &str, many: bool, drive_name: &str, members: &[(String, String)], shares: &[Json], inner: &[Inner]) -> DriveMoveAsk {
    let mut names: Vec<String> = Vec::new();
    let mut kept: Vec<String> = Vec::new();
    let mut links = false;
    for s in shares {
        for p in s["people"].as_array().into_iter().flatten() {
            let (u, role) = (p["username"].as_str().unwrap_or(""), p["role"].as_str().unwrap_or(""));
            if starbase_design::Role::or_viewer(Some(role)).is_owner() || u.is_empty() {
                continue;
            }
            let name = p["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(u).to_string();
            let list = if members.iter().any(|(m, _)| m == u) { &mut kept } else { &mut names };
            if !list.contains(&name) {
                list.push(name);
            }
        }
        links |= s["public"]["on"] == true || !matches!(s["link"].as_str(), None | Some("none" | ""));
    }
    // Inside a folder: every item that someone outside the drive (or a link) can open.
    let (mut inside_files, mut inside_folders, mut inside_people): (usize, usize, Vec<&str>) = (0, 0, Vec::new());
    let mut inside_links = false;
    for it in inner {
        let outsiders: Vec<&(String, String)> = it.people.iter().filter(|(u, _)| !members.iter().any(|(m, _)| m == u)).collect();
        if outsiders.is_empty() && !it.link {
            continue;
        }
        if it.folder {
            inside_folders += 1;
        } else {
            inside_files += 1;
        }
        inside_links |= it.link;
        for (u, name) in outsiders {
            if !inside_people.contains(&u.as_str()) {
                inside_people.push(u);
                if !names.contains(name) {
                    names.push(name.clone());
                }
            }
        }
    }
    links |= inside_links;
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
    let n = members.len();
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

impl Home {
    /// The drive (and my role in it) that holds `item`, if any.
    pub(super) fn item_drive(&self, item: &Item) -> Option<&drives::DriveInfo> {
        self.item_path(item).and_then(|p| drive_id_of(&p).and_then(|id| self.drive_info(id)))
    }

    /// Why moving these items out of their drive is greyed (None: allowed or not in a drive).
    pub(super) fn move_out_reason(&self, items: &[Item]) -> Option<&'static str> {
        items.iter().any(|i| self.item_drive(i).is_some_and(|d| !d.manager())).then_some(MOVE_OUT_MANAGER_ONLY)
    }

    /// Whether a move of `items` into `folder` leaves a drive an Editor or Viewer is in.
    pub(super) fn leaves_drive_unallowed(&self, items: &[Item], folder: &str) -> bool {
        items.iter().any(|i| self.item_drive(i).is_some_and(|d| !d.manager() && drive_id_of(folder) != Some(d.id.as_str())))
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
        // Folders: what the server's list says is shared INSIDE them. A list that has not been read
        // (still loading, or it failed) can't be trusted: drop the move, as for an unreadable share.
        let folders: Vec<&str> = outside.iter().filter_map(|i| if let Item::Folder(p) = i { Some(p.as_str()) } else { None }).collect();
        if !folders.is_empty() && (self.loading || self.load_failed.is_some()) {
            self.error = Some("Couldn't check who has access, so nothing was moved. Try again.".into());
            return true;
        }
        let inner = self.inner_shares(&folders);
        self.drive_move_seq += 1;
        let seq = self.drive_move_seq;
        call_any(&self.store, &self.inbox, ctx, Method::Get, format!("api/drives/{drive}"), None, move |r| {
            Reply::DriveMoveMembers(seq, r.ok().and_then(|b| serde_json::from_slice(&b).ok()))
        });
        for (i, item) in outside.iter().enumerate() {
            let url = match item {
                Item::File(id) => format!("api/files/{id}/sharing"),
                Item::Folder(p) => format!("api/folders/sharing?path={}", enc(p)),
            };
            call_any(&self.store, &self.inbox, ctx, Method::Get, url, None, move |r| {
                Reply::DriveMoveShare(seq, i, r.ok().and_then(|b| serde_json::from_slice(&b).ok()))
            });
        }
        self.drive_move = Some(DriveMove {
            seq,
            shares: vec![None; outside.len()],
            items: outside,
            all: items.to_vec(),
            to: folder.to_string(),
            drive,
            members: None,
            inner,
            out: None,
        });
        true
    }

    /// Files and folders inside `folders` that have sharing, from the server's `api/files` rows.
    fn inner_shares(&self, folders: &[&str]) -> Vec<Inner> {
        let name = |u: &str| self.people.get(u).map(|p| p.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| u.to_string());
        let make = |folder: bool, s: &sharing::MyShare| Inner {
            folder,
            people: s.people.iter().map(|(u, _)| (u.clone(), name(u))).collect(),
            link: s.public || !matches!(s.link.as_str(), "" | "none"),
        };
        let mut out = Vec::new();
        for top in folders {
            out.extend(self.files.iter().filter(|f| under(&f.folder, top)).filter_map(|f| f.sharing.as_ref().map(|s| make(false, s))));
            out.extend(
                self.folders.iter().filter(|f| f.path != *top && under(&f.path, top)).filter_map(|f| f.sharing.as_ref().map(|s| make(true, s))),
            );
        }
        out
    }

    /// A move OUT of a drive into somewhere that is not that drive (Managers only; D8): the
    /// members lose access and the item becomes the mover's. Asks first; false = not a move out.
    fn start_move_out(&mut self, items: &[Item], folder: &str) -> bool {
        let Some(from) = items.iter().find_map(|i| self.item_drive(i).filter(|d| drive_id_of(folder) != Some(d.id.as_str())).cloned()) else {
            return false;
        };
        if from.members == 0 {
            self.error = Some("Couldn't check who is in the drive, so nothing was moved. Try again.".into());
            return true;
        }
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
        self.drive_move_seq += 1;
        self.drive_move = Some(DriveMove {
            seq: self.drive_move_seq,
            items: items.to_vec(),
            all: items.to_vec(),
            to: folder.to_string(),
            drive: from.id.clone(),
            members: Some(Vec::new()),
            shares: Vec::new(),
            inner: Vec::new(),
            out: Some(ask),
        });
        true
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
        if !self.undo.waiting.contains_key(&group) {
            self.refresh(ctx);
            self.reload_access(ctx);
        }
    }

    /// A sharing or members answer. `None` = the server could not tell: the move is dropped.
    pub(super) fn drive_move_answer(&mut self, seq: u64, what: Result<(Option<usize>, Json), ()>) {
        let Some(dm) = self.drive_move.as_mut().filter(|d| d.seq == seq) else { return };
        match what {
            Err(()) => {
                self.drive_move = None;
                self.error = Some("Couldn't check who has access, so nothing was moved. Try again.".into());
            }
            Ok((Some(i), v)) => dm.shares[i] = Some(v),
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
        let dm = self.drive_move.as_ref().filter(|d| d.ready())?;
        if let Some(out) = &dm.out {
            return Some(out.clone());
        }
        let name = self.drive_info(&dm.drive).map_or_else(|| "the drive".to_string(), |d| d.name.clone());
        let what = if dm.items.len() == 1 { format!("\u{201c}{}\u{201d}", self.label_of(&dm.items[0])) } else { format!("{} items", dm.items.len()) };
        let shares: Vec<Json> = dm.shares.iter().flatten().cloned().collect();
        Some(build_ask(&what, dm.items.len() > 1, &name, dm.members.as_deref().unwrap_or(&[]), &shares, &dm.inner))
    }

    pub(super) fn drive_move_ui(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.drive_move_ask() else { return };
        crate::input::note_modal(ctx);
        let (answer, targets) = drive_move_dialog(ctx, theme::look(), "drive:movein", &ask);
        for (n, r) in targets {
            house::target(ctx, &n, r);
        }
        match answer {
            starbase_design::ui::Confirm::Cancel => self.drive_move = None,
            starbase_design::ui::Confirm::Yes => {
                if let Some(dm) = self.drive_move.take() {
                    self.send_unchecked(ctx, dm.all, &dm.to, true);
                }
            }
            starbase_design::ui::Confirm::Open => {}
        }
    }

    /// For the test hook: is a move into a drive waiting for an answer?
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(super) fn drive_move_state(&self) -> Json {
        serde_json::json!({
            "waiting": self.drive_move.is_some(),
            "asked": self.drive_move_ask().map(|a| serde_json::json!({ "title": a.title, "loses": a.loses.as_ref().map(|l| l.0.clone()), "loses_line": a.loses.map(|l| l.1), "gains": a.gains.0 })),
        })
    }
}
