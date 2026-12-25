//! Card 535: which folder the person chose. A folder is shown and acted on by its path, but
//! somebody else can rename it and make another folder with the old name while this page has not
//! noticed. So everything that holds a chosen folder (the selection, Cut and Copy, a drag, a name
//! box, "Move to…", the questions before a move, a right-click menu) keeps the server's id of it
//! from the moment it was chosen, and Delete, Rename, Move and Copy send that id: the server
//! refuses when another folder is at the path now. The id is never looked up again when sending:
//! by then the list may already give the other folder's.
//!
//! When a list comes in which such a path has another id, the page lets go of the folder and says
//! which one it was ([`Home::let_go_of_replaced`]).

use super::*;

/// A folder as it was chosen: its path (what it derefs to) and its id. The id is empty where the
/// server gives none (without accounts); then the path is all there is, as before.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Dir {
    path: String,
    id: String,
}

impl std::ops::Deref for Dir {
    type Target = String;
    fn deref(&self) -> &String {
        &self.path
    }
}

impl From<&FolderRow> for Dir {
    fn from(f: &FolderRow) -> Dir {
        Dir { path: f.path.clone(), id: f.id.clone() }
    }
}

/// A path alone: nothing is known about which folder it is.
impl From<String> for Dir {
    fn from(path: String) -> Dir {
        Dir { path, id: String::new() }
    }
}

impl From<&str> for Dir {
    fn from(path: &str) -> Dir {
        path.to_string().into()
    }
}

impl Dir {
    /// Its id ("" where the server gives none).
    pub(super) fn id(&self) -> &str {
        &self.id
    }

    /// A folder just made: the server's answer to New folder.
    pub(super) fn made(answer: &[u8]) -> Dir {
        let v: Json = serde_json::from_slice(answer).unwrap_or_default();
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        Dir { path: s("path"), id: s("id") }
    }

    /// `path=…&id=…`: how a request names the folder it acts on.
    pub(super) fn query(&self) -> String {
        format!("path={}{}", enc(&self.path), super::undo::id_q(&self.id))
    }
}

/// Folders held outside the selection and the move windows.
#[derive(Default)]
pub(super) struct Held {
    /// The folder whose name is being typed in a side menu (Drive's or Photos').
    pub(super) tree: Option<Dir>,
    /// The folder the right-click menu was last drawn for.
    pub(super) menu: Option<Dir>,
}

impl Home {
    /// The folder at `path` as the list on screen gives it: for choosing it, never for sending.
    pub(super) fn dir(&self, path: &str) -> Dir {
        self.folder(path).map_or_else(|| path.into(), Dir::from)
    }

    /// The folder whose name was typed in a side menu row at `path`.
    pub(super) fn tree_named(&mut self, path: &str) -> Item {
        Item::Folder(self.held.tree.take().filter(|d| **d == path).unwrap_or_else(|| self.dir(path)))
    }

    /// After every new list: a chosen folder whose path now belongs to another folder is let go
    /// of everywhere, open windows and menus about it close, and the message line names it.
    pub(super) fn let_go_of_replaced(&mut self, ctx: &egui::Context) {
        let now: HashMap<&str, &str> = self.folders.iter().filter(|f| !f.id.is_empty()).map(|f| (f.path.as_str(), f.id.as_str())).collect();
        let mut gone = std::collections::BTreeSet::new();
        let mut dir_gone = |d: &Dir| {
            let other = !d.id.is_empty() && now.get(d.path.as_str()).is_some_and(|id| *id != d.id);
            if other {
                gone.insert(format!("\u{201c}{}\u{201d}", name_of(d)));
            }
            other
        };
        let mut item_gone = |i: &Item| matches!(i, Item::Folder(d) if dir_gone(d));
        self.selected.retain(|i| !item_gone(i));
        if let Some(items) = &mut self.dragging {
            items.retain(|i| !item_gone(i));
        }
        self.dragging.take_if(|items| items.is_empty());
        if let Some((items, _)) = &mut self.clipboard {
            items.retain(|i| !item_gone(i));
        }
        self.clipboard.take_if(|(items, _)| items.is_empty());
        if self.renaming.take_if(|(i, ..)| item_gone(i)).is_some() {
            self.just_made = None;
        }
        // A window about several things closes when one of them is gone: its words name them all.
        self.moves.move_to.take_if(|m| m.items.iter().any(&mut item_gone));
        self.moves.pending_move.take_if(|m| m.items.iter().any(&mut item_gone));
        self.moves.drive_move.take_if(|m| m.all_items().any(&mut item_gone));
        // The name box is closed already (typed or left): nothing is chosen there any more.
        self.held.tree.take_if(|_| self.ftree.renaming.is_none() && self.photos.ftree.renaming.is_none());
        if self.held.tree.take_if(|d| dir_gone(d)).is_some() {
            self.ftree.renaming = None;
            self.photos.ftree.renaming = None;
        }
        if self.held.menu.is_some() {
            if !egui::Popup::is_any_open(ctx) {
                self.held.menu = None;
            } else if self.held.menu.take_if(|d| dir_gone(d)).is_some() {
                egui::Popup::close_all(ctx);
            }
        }
        if !gone.is_empty() {
            let names = gone.into_iter().collect::<Vec<_>>().join(", ");
            self.error = Some(format!("{names} has changed: another folder has that name now. Nothing was done with it; choose again."));
        }
    }
}
