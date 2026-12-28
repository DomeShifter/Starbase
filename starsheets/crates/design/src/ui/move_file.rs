//! Move to… / Copy to… as one shared part (card 310 slice 3): Drive's dialog, moved here so the
//! title-bar folder icon of Sheets, Docs and Slides opens the very same flow.
//!
//! Like `new_dialog`, it holds state and draws, and never fetches anything. The host supplies the
//! places (My files, folders shared with you that you can change, for the server's owner everyone's
//! files), the folder list it already has (`GET api/files`) as [`MoveFolder`] rows, the folder the
//! file is in now, and the owners of what is being moved. [`MoveFlow::ui`] answers with
//! [`MoveEvent`]s: `Browse` (call [`MoveFlow::answer`] with the folders), `Use` (move it there;
//! `owner` set = ask [`OWNER_TITLE`] first, with [`owner_question`]) and `Cancel`.
//!
//! The owner check reads the server's `owner` of each folder, never the first part of a path: with
//! card 252's stand-ins (`~<id>/…`) a path's first part is not its owner, and a move inside a share
//! must not ask "Change who owns it?".

use super::folder_browse::{Ask, Folder, FolderBrowse, Place};
use super::folder_picker::filter_rows;
use super::{Confirm, Look, PickAction, PickRow, PickView, folder_picker, question_dialog};
use egui::Color32;

/// The question before a move that gives the items to someone else.
pub const OWNER_TITLE: &str = "Change who owns it?";
/// Why a folder you can only view is greyed.
pub const VIEW_ONLY: &str = "You can only view this folder";
/// Why Move here is off in the folder the items are in now.
pub const ALREADY_HERE: &str = "Already in this folder";
/// What Move here reads while the file's own edits are still being saved.
pub const SAVING_FIRST: &str = "Saving first\u{2026}";
/// The list when the folders could not be loaded (never an empty list: card 310 §6 class 7).
pub const LOAD_FAILED: &str = "Couldn't load folders";

/// One folder of the host's list (Drive's `GET api/files` folder rows).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MoveFolder {
    /// Full path, as the server names it to this person ("ada/Work", "~12/Holiday").
    pub path: String,
    /// The server's owner of the folder (a username; empty when unknown).
    pub owner: String,
    /// Your role on it ("owner", "editor", "viewer", …).
    pub role: String,
    /// Shared with others (shown as "shared" on the row).
    pub shared: bool,
}

/// What the host should do.
#[derive(Clone, Debug, PartialEq)]
pub enum MoveEvent {
    /// The flow is looking somewhere new: call [`MoveFlow::answer`].
    Browse,
    /// Move (or copy) into `to`. `owner` is the new owner when the move changes who owns the
    /// items: the flow has already asked [`OWNER_TITLE`] and the person said Move (card 310: the
    /// question lives here, so no app can skip it). The host just sends it.
    Use {
        to: String,
        owner: Option<String>,
    },
    Cancel,
    /// "+ New folder": make a folder inside `parent` (full path), then call
    /// [`MoveFlow::select_when_listed`] with its path.
    NewFolder {
        parent: String,
    },
}

/// The open Move to… / Copy to… dialog.
pub struct MoveFlow {
    /// The browsing state (places, where it is looking, the rows).
    pub pick: FolderBrowse,
    /// Move (true) or copy (false).
    pub cut: bool,
    /// "My files › Work": where the items are now.
    pub now_in: String,
    /// The folder they are in now (its full path).
    pub current: String,
    /// The search box.
    pub search: String,
    /// Folders being moved (a folder can't go into itself).
    pub moving: Vec<String>,
    /// The server's owners of the items; empty = no owner check (a server without accounts).
    pub owners: Vec<String>,
    /// Set when the folder list could not be loaded ([`LOAD_FAILED`]); Move is off.
    pub error: Option<String>,
    /// The last folder list, for the owner check.
    folders: Vec<MoveFolder>,
    /// The folder just made with "+ New folder" (full path): picked, Move here goes into it.
    pub selected: Option<String>,
    /// The file has unsaved edits: Move reads "Saving first…" and is off until they are saved.
    pub saving: bool,
    /// A folder made and not listed yet: picked as soon as an answer lists it.
    waiting: Option<String>,
    /// "\u{201c}Budget\u{201d}" or "3 items", for the owner question.
    what: String,
    /// Move here was clicked for a folder of another owner: (to, new owner) while
    /// [`OWNER_TITLE`] is asked. Nothing is sent until the person says Move.
    asking: Option<(String, String)>,
    /// A username as the owner question names it ("Ann", "me", "someone"); the host sets it
    /// (Drive: display names, "me" for yourself). Default: the username, "someone" for none
    /// or a card 252 stand-in (`~<id>`).
    pub person: Box<dyn Fn(&str) -> String>,
    /// What to know about the folder that would be used ([`Self::target`]); the host sets it (card 586).
    pub note: Option<String>,
}

/// How the owner question names a person: "me" for the account itself, the display name when the
/// server's people list has one (never the username), "someone" for a shared-folder id or no owner.
/// Drive and every app that moves a file use this one.
pub fn person_namer(me: String, names: std::collections::HashMap<String, String>) -> Box<dyn Fn(&str) -> String> {
    Box::new(move |u: &str| {
        if u == me {
            "me".into()
        } else if u.is_empty() || u.starts_with('~') {
            "someone".into()
        } else {
            names.get(u).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| u.to_string())
        }
    })
}

impl MoveFlow {
    /// A flow for `what` ("\u{201c}Budget\u{201d}", "3 items") now in `here`, opened at `here`
    /// inside the place holding it. Call [`Self::answer`] next.
    pub fn new(what: &str, cut: bool, prefix: &str, places: Vec<Place>, here: &str) -> Self {
        let (place, at) = start_at(&places, here);
        let (title, verb) = if cut { (format!("Move {what}"), "Move to") } else { (format!("Copy {what}"), "Copy to") };
        // Like the mockup: "Now in:" names the folder the items are in, and the dialog opens one
        // level up, so that folder is a row marked "Current location".
        let now_in = FolderBrowse::new(&title, verb, prefix, places.clone(), &place, &at).crumbs().join(" \u{203a} ");
        let up = at.rsplit_once('/').map_or("", |(p, _)| p).to_string();
        let pick = FolderBrowse::new(&title, verb, prefix, places, &place, &up);
        MoveFlow {
            pick,
            cut,
            now_in,
            current: here.to_string(),
            search: String::new(),
            moving: Vec::new(),
            owners: Vec::new(),
            error: None,
            folders: Vec::new(),
            selected: None,
            saving: false,
            waiting: None,
            what: what.to_string(),
            asking: None,
            person: Box::new(|u: &str| if u.is_empty() || u.starts_with('~') { "someone".to_string() } else { u.to_string() }),
            note: None,
        }
    }

    /// A copy of things that lie somewhere else (`now_in`, words): it opens INSIDE `at`, and no folder
    /// is the one they are in now (card 586). `title` is the window's.
    pub fn copy_into(title: &str, prefix: &str, places: Vec<Place>, at: &str, now_in: &str) -> Self {
        let mut flow = Self::new("", false, prefix, places.clone(), at);
        let (place, inside) = start_at(&places, at);
        flow.pick = FolderBrowse::new(title, "Copy to", prefix, places, &place, &inside);
        flow.now_in = now_in.to_string();
        flow.current = String::new();
        flow
    }

    /// The folder the main button would use now: the picked row, else the one being looked at.
    pub fn target(&self) -> String {
        self.selected.clone().unwrap_or_else(|| self.looking_at())
    }

    /// After a "+ New folder": pick `full` (and let Move here go into it) as soon as an answer lists it.
    pub fn select_when_listed(&mut self, full: String) {
        self.waiting = Some(full);
    }

    /// The [`OWNER_TITLE`] question while it is asked (test hooks), else None.
    pub fn owner_asked(&self) -> Option<String> {
        self.asking.as_ref().map(|(_, o)| owner_question(&self.what, &(self.person)(o)))
    }

    /// The folder being looked at (full path).
    pub fn looking_at(&self) -> String {
        join_path(self.pick.place_id(), &self.pick.at())
    }

    /// Answers a `Browse`: the rows inside the folder being looked at, from `folders` (or the
    /// error from loading them). `shown(path)` hides folders the host doesn't list;
    /// `already_here(full)` says the items are in `full` now (Move here is off there).
    pub fn answer(&mut self, folders: Result<&[MoveFolder], &str>, shown: impl Fn(&str) -> bool, already_here: impl Fn(&str) -> bool) {
        let (place, at) = (self.pick.place_id().to_string(), self.pick.at());
        let full = join_path(&place, &at);
        match folders {
            Err(_) => {
                self.error = Some(LOAD_FAILED.into());
                self.pick.set_folders(&place, &at, Vec::new());
                self.pick.block_here(&place, &at, Some(LOAD_FAILED.into()));
            }
            Ok(list) => {
                self.error = None;
                let moving: Vec<&str> = self.moving.iter().map(String::as_str).collect();
                let (kids, mut here) = move_folders(list, &full, &moving, self.cut, shown);
                if self.cut && here.is_none() && already_here(&full) {
                    here = Some(ALREADY_HERE.into());
                }
                self.folders = list.to_vec();
                if let Some(w) = self.waiting.take_if(|w| kids.iter().any(|k| join_path(&full, &k.name) == *w)) {
                    self.selected = Some(w);
                }
                // A picked folder the new list no longer has (or now greys) is not picked any more.
                let _ = self.selected.take_if(|s| !kids.iter().any(|k| k.blocked.is_none() && join_path(&full, &k.name) == *s));
                self.pick.set_folders(&place, &at, kids);
                self.pick.block_here(&place, &at, here);
            }
        }
    }

    /// The new owner when moving into `to` would change who owns the items (None: same owner, or
    /// no owner check).
    pub fn owner_change(&self, to: &str) -> Option<String> {
        // Into a shared drive the drive question (ui::drive_move) is asked instead (card 303 D8).
        if !self.cut || self.owners.is_empty() || to.starts_with('+') {
            return None;
        }
        let owner = owner_in(&self.folders, to);
        self.owners.iter().any(|o| *o != owner).then_some(owner)
    }

    /// The rows the dialog shows (also for tests): the folders, then at the top of a place the
    /// other places.
    pub fn rows(&self) -> Vec<PickRow> {
        let here = self.pick.at();
        let mut rows: Vec<PickRow> = self
            .pick
            .folders
            .iter()
            .map(|f| PickRow {
                name: f.name.clone(),
                current: join_path(&join_path(self.pick.place_id(), &here), &f.name) == self.current,
                blocked: f.blocked.clone(),
                picked: self.selected.as_deref() == Some(join_path(&join_path(self.pick.place_id(), &here), &f.name).as_str()),
            })
            .collect();
        rows.extend(self.other_places().iter().map(|i| PickRow {
            name: self.pick.places[*i].label.clone(),
            current: false,
            blocked: None,
            picked: false,
        }));
        rows
    }

    fn other_places(&self) -> Vec<usize> {
        if self.pick.at.is_empty() && self.pick.places.len() > 1 {
            (0..self.pick.places.len()).filter(|i| *i != self.pick.place).collect()
        } else {
            Vec::new()
        }
    }

    /// Draws the dialog (the approved Move dialog, shared parts F). Returns what the host should do
    /// this frame and the click targets, named under the flow's prefix ("drive:move:main").
    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        look: &Look,
        new_folder: bool,
        icon: &dyn Fn(&str, Color32) -> Option<egui::Image<'static>>,
    ) -> (Option<MoveEvent>, Vec<(String, egui::Rect)>) {
        // "Change who owns it?" is asked in place of the picker; Use is sent only after Move.
        if let Some(text) = self.owner_asked() {
            let (answer, targets) = owner_dialog(ctx, look, &self.pick.prefix, &text);
            let event = match answer {
                Confirm::Yes => self.asking.take().map(|(to, owner)| MoveEvent::Use { to, owner: Some(owner) }),
                Confirm::Cancel => {
                    self.asking = None;
                    Some(MoveEvent::Cancel)
                }
                Confirm::Open => None,
            };
            return (event, targets);
        }
        let others = self.other_places();
        // A picked folder that the search hides is not picked any more (Move here must never go
        // where the person cannot see).
        if self.selected.is_some() {
            let hidden = !filter_rows(&self.rows(), &self.search).iter().any(|(_, r)| r.picked);
            if hidden {
                self.selected = None;
            }
        }
        let rows = self.rows();
        let main = if self.saving {
            SAVING_FIRST
        } else if self.cut {
            "Move here"
        } else {
            "Copy here"
        };
        // The whole way to it, as "Now in" has it: two folders of one name are told apart (card 586).
        let heading = self.pick.crumbs().join(" \u{203a} ");
        let view = PickView {
            title: &self.pick.title,
            now_in: &self.now_in,
            here: &heading,
            can_back: !self.pick.at.is_empty() || self.pick.place > 0,
            rows: &rows,
            loading: self.pick.loading,
            main,
            main_on: (self.selected.is_some() || self.pick.main_on()) && self.error.is_none() && !self.saving,
            // Only where Move here is allowed (the folder the items are in now is fine: the new folder is picked).
            new_folder: new_folder
                && self.error.is_none()
                && !self.pick.loading
                && matches!(self.pick.here_blocked.as_deref(), None | Some(ALREADY_HERE)),
            error: self.error.as_deref(),
            note: self.note.as_deref().filter(|_| self.error.is_none() && !self.pick.loading),
        };
        let mut search = std::mem::take(&mut self.search);
        let out = folder_picker(ctx, look, &mut search, &view, icon);
        self.search = search;
        let p = self.pick.prefix.clone();
        let targets = out.targets.into_iter().map(|(n, r)| (n.replacen("picker:", &format!("{p}:"), 1), r)).collect();
        let mut ask = None;
        let mut ask_new = None;
        for a in out.actions {
            match a {
                PickAction::Cancel => ask = Some(Ask::Cancel),
                PickAction::Main if self.saving => {}
                PickAction::Main => match self.selected.clone() {
                    // A greyed picked row is refused.
                    Some(_) if rows.iter().any(|r| r.picked && r.blocked.is_some()) => self.selected = None,
                    Some(to) => ask = Some(Ask::Use { place: String::new(), at: to }),
                    None => ask = self.pick.chosen().or(ask),
                },
                PickAction::Back => {
                    self.selected = None;
                    ask = if self.pick.at.is_empty() { Some(self.pick.go(0, Vec::new())) } else { self.pick.up() };
                }
                PickAction::Retry => ask = Some(self.pick.go(self.pick.place, self.pick.at.clone())),
                PickAction::Enter(i) if i < self.pick.folders.len() => {
                    self.search.clear();
                    self.selected = None;
                    ask = self.pick.enter(i);
                }
                PickAction::Enter(i) => {
                    self.search.clear();
                    self.selected = None;
                    ask = others.get(i - self.pick.folders.len()).map(|pl| self.pick.go(*pl, Vec::new()));
                }
                PickAction::NewFolder => ask_new = Some(self.looking_at()),
            }
        }
        let event = match ask {
            None => None,
            Some(Ask::Browse { .. }) => Some(MoveEvent::Browse),
            Some(Ask::Cancel) => Some(MoveEvent::Cancel),
            Some(Ask::Use { place, at }) => {
                let to = join_path(&place, &at);
                match self.owner_change(&to) {
                    // Ask first (drawn from the next frame); nothing goes to the host yet.
                    Some(owner) => {
                        self.asking = Some((to, owner));
                        ctx.request_repaint();
                        None
                    }
                    None => Some(MoveEvent::Use { owner: None, to }),
                }
            }
        };
        let event = event.or(ask_new.map(|parent| MoveEvent::NewFolder { parent }));
        (event, targets)
    }
}

/// Where a flow opens: the place holding `here` (the longest one it is under), at `here` inside it.
fn start_at(places: &[Place], here: &str) -> (String, String) {
    places
        .iter()
        .filter(|p| p.id.is_empty() || under(here, &p.id))
        .max_by_key(|p| p.id.len())
        .map(|p| (p.id.clone(), here.strip_prefix(&p.id).unwrap_or("").trim_start_matches('/').to_string()))
        .unwrap_or_default()
}

/// The [`OWNER_TITLE`] dialog (the flow's own, and Drive's for a paste or drag): `text` from
/// [`owner_question`], then Cancel and the blue Move. Targets "<prefix>:owner:cancel" and
/// "<prefix>:owner:move".
pub fn owner_dialog(ctx: &egui::Context, look: &Look, prefix: &str, text: &str) -> (Confirm, Vec<(String, egui::Rect)>) {
    let (answer, rects) = question_dialog(ctx, look, &format!("{prefix}:owner"), OWNER_TITLE, text, "Cancel", "Move");
    let targets = ["cancel", "move"].iter().zip(rects).map(|(n, r)| (format!("{prefix}:owner:{n}"), r)).collect();
    (answer, targets)
}

/// "Move \u{201c}Budget\u{201d} into Ann's folder? …": the [`OWNER_TITLE`] question. `who` is the
/// new owner's name, or "me".
pub fn owner_question(what: &str, who: &str) -> String {
    if who == "me" {
        format!("Move {what} into your own folder? You'll own it, and the people it was shared with through its old folder lose access.")
    } else {
        format!("Move {what} into {who}'s folder? {who} will own it and decide who else can open it.")
    }
}

/// The server's owner of `path`: the owner of the deepest listed folder holding it; for a path
/// not listed, its first part (a space), except a stand-in (`~…`), whose first part is no one.
pub fn owner_in(folders: &[MoveFolder], path: &str) -> String {
    folders
        .iter()
        .filter(|f| !f.owner.is_empty() && under(path, &f.path))
        .max_by_key(|f| f.path.len())
        .map(|f| f.owner.clone())
        .unwrap_or_else(|| if path.starts_with('~') { String::new() } else { path.split('/').next().unwrap_or("").to_string() })
}

/// "a" + "b/c" → "a/b/c" (either may be empty).
pub fn join_path(place: &str, at: &str) -> String {
    match (place.is_empty(), at.is_empty()) {
        (true, _) => at.to_string(),
        (_, true) => place.to_string(),
        _ => format!("{place}/{at}"),
    }
}

/// Whether a role may add or change things.
pub fn may_change(role: &str) -> bool {
    crate::Role::from_you(Some(role)).can_edit()
}

/// The folders inside `full`, and why `full` itself can't be used (if it can't). A folder you can
/// only view, or one being moved/copied (or inside it), is greyed with the reason; you can still go
/// inside it.
pub fn move_folders(folders: &[MoveFolder], full: &str, moving: &[&str], cut: bool, shown: impl Fn(&str) -> bool) -> (Vec<Folder>, Option<String>) {
    let why = |path: &str| {
        let role = folders.iter().find(|f| f.path == path).map_or("owner", |f| f.role.as_str());
        if !may_change(role) {
            Some(VIEW_ONLY.to_string())
        } else if moving.iter().any(|m| under(path, m)) {
            Some(format!("You can't {} a folder into itself", if cut { "move" } else { "copy" }))
        } else {
            None
        }
    };
    let mut kids: Vec<Folder> = folders
        .iter()
        .filter(|f| !full.is_empty() || !f.path.is_empty())
        .filter(|f| f.path != full && parent_of(&f.path) == full && shown(&f.path))
        .map(|f| Folder {
            name: name_of(&f.path).to_string(),
            note: if f.shared { "shared".into() } else { String::new() },
            inside: folders.iter().any(|g| parent_of(&g.path) == f.path && g.path != f.path),
            blocked: why(&f.path),
        })
        .collect();
    kids.sort_by_key(|f| f.name.to_lowercase());
    (kids, why(full))
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(p, _)| p)
}

fn under(path: &str, top: &str) -> bool {
    path.strip_prefix(top).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The top places of Move to…: your files, then folders shared with you that you can change, then
/// (for the server's owner) everyone's. One list for Drive and for the editors' folder icon.
pub fn places_from(
    mine: Option<&str>,
    shared: impl Iterator<Item = (String, String)>,
    everyone: impl Iterator<Item = (String, String)>,
) -> Vec<(String, String)> {
    mine.map(|root| (root.to_string(), "My files".to_string())).into_iter().chain(shared).chain(everyone).collect()
}
