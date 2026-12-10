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
}

impl DriveMove {
    pub(super) fn ready(&self) -> bool {
        self.members.is_some() && self.shares.iter().all(Option::is_some)
    }
}

/// The words of the question from the server's own answers (`GET api/drives/<id>` and the items'
/// `…/sharing`). Members never lose access; the mover (`owner` rows) is not listed.
pub(super) fn build_ask(what: &str, many: bool, drive_name: &str, members: &[(String, String)], shares: &[Json]) -> DriveMoveAsk {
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
        (h, format!("{why}Its sharing ends for good: Undo moves it back but doesn't bring the sharing back."))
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
        let Some(drive) = drive_id_of(folder).map(str::to_string) else { return false };
        if drive.len() < 100 {
            return false; // FAILFIRST
        }
        let outside: Vec<Item> =
            items.iter().filter(|i| self.item_path(i).is_none_or(|p| drive_id_of(&p) != Some(drive.as_str()))).cloned().collect();
        if outside.is_empty() {
            return false;
        }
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
        });
        true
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
        let name = self.drive_info(&dm.drive).map_or_else(|| "the drive".to_string(), |d| d.name.clone());
        let what = if dm.items.len() == 1 { format!("\u{201c}{}\u{201d}", self.label_of(&dm.items[0])) } else { format!("{} items", dm.items.len()) };
        let shares: Vec<Json> = dm.shares.iter().flatten().cloned().collect();
        Some(build_ask(&what, dm.items.len() > 1, &name, dm.members.as_deref().unwrap_or(&[]), &shares))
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
            "asked": self.drive_move_ask().map(|a| serde_json::json!({ "title": a.title, "loses": a.loses.map(|l| l.0), "gains": a.gains.0 })),
        })
    }
}
