//! The one side menu of Drive and Photos (card 170, option 1, [`side_menu`]): New/Upload, the
//! folders (My files, added folders, folders shared with me, a gap, Everyone's files), a line, the
//! views and Storage. Folder rows carry an access word on the rows that are the exception ("Shared with 2", "Can
//! view"), counts that always include subfolders, a "Find a folder" box, indent that stops at six
//! levels, the ARIA tree keys, the always-visible switch "This folder | Include subfolders" with its
//! count line, and the path crumbs with the middle folded into "… ▾".
//!
//! The model is plain data so it can be tested; `tree_ui`, `scope_ui` and `crumbs_ui` draw it.
//! Each app owns its own `Tree` (and remembers its own scope); this file holds no app state.
//! Wired into Drive and Photos by the next two PRs of the card.
// Not called yet: Drive and Photos wire it in the next two PRs of the card.
#![allow(dead_code)]

use crate::{house, theme};
use egui::{FontId, Rect, RichText, Sense, Ui, vec2};
use std::collections::BTreeSet;

pub mod sources;
#[cfg(test)]
mod sources_tests;

/// Indent stops growing after this many levels (deeper rows line up with level six).
pub const MAX_INDENT: usize = 6;
/// Pixels per indent level.
pub const INDENT: f32 = 16.0;
/// Height of a tree row.
pub const ROW_H: f32 = 34.0;

/// What a top folder is: its icon, its note and its place in the menu (card 170 D1: My files,
/// then added folders in Settings order, then folders shared with me, a gap, Everyone's files).
/// Folders inside a top folder keep their top folder's kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    #[default]
    MyFiles,
    Added,
    Shared,
    /// Shared drives (card 303 fills it; the heading is absent until then).
    Drives,
    Everyone,
}

impl Kind {
    /// The icon of a top row of this kind (rows inside use `folder`).
    pub fn icon(self) -> &'static str {
        match self {
            Kind::MyFiles => "home",
            Kind::Added => "folder",
            Kind::Shared | Kind::Drives => "folder_shared",
            Kind::Everyone => "group",
        }
    }
}

/// More top folders than this and "Find a folder" shows (card 170 A8).
pub const FIND_ABOVE: usize = 8;
/// A shorter column than this scrolls as one piece, like the drawer (card 170 A9).
pub const ONE_SCROLL_BELOW: f32 = 560.0;
/// The words of an unreachable row, in place of its count (card 170 A11).
pub const UNREACHABLE: &str = "Can't reach this folder";

/// Who can see or change a folder. Only the exceptions carry a word on their row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Access {
    #[default]
    OnlyYou,
    Shared(u32),
    CanView,
    /// Shared with me as "Can edit": said on the top row's note and the chip, not on every row.
    CanEdit,
}

impl Access {
    /// The word shown on the row, or none for the usual case.
    pub fn row_word(self) -> Option<String> {
        match self {
            Access::OnlyYou | Access::CanEdit => None,
            Access::Shared(n) => Some(format!("Shared with {n}")),
            Access::CanView => Some("Can view".to_string()),
        }
    }

    /// The words in the chip under a folder's title (every case, "Only you" too).
    pub fn chip_word(self) -> String {
        match self {
            Access::CanEdit => "Can edit".to_string(),
            _ => self.row_word().unwrap_or_else(|| "Only you".to_string()),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Access::OnlyYou => "lock",
            Access::Shared(_) | Access::CanEdit => "group",
            Access::CanView => "visibility",
        }
    }
}

/// Whether a folder's contents could be read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Load {
    #[default]
    Ready,
    Loading,
    Failed,
}

/// One folder in the tree.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    /// The app's own id for the folder (its path); used in targets and events.
    pub id: String,
    /// The folder above it, or none for a top folder of its section.
    pub parent: Option<String>,
    pub name: String,
    pub kind: Kind,
    /// Who shared it with me (shared-with-me rows: "From Sam · Can view").
    pub owner: Option<String>,
    pub access: Access,
    /// Pictures (Photos) or items (Drive), subfolders included. None = not known yet.
    pub count: Option<u64>,
    pub load: Load,
    /// It has folders inside (they may not be listed yet: lazy loading).
    pub has_children: bool,
    /// The colour set for this folder (right-click, Folder colour); its icon wears it, as in the list.
    pub colour: Option<egui::Color32>,
}

/// The arrow at the start of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrow {
    None,
    Closed,
    Open,
}

/// One line of the drawn tree, top to bottom.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// The 10 px gap (no line) before Everyone's files.
    Gap,
    Row {
        id: String,
        depth: usize,
        arrow: Arrow,
    },
    /// "Find a folder" matched nothing.
    NoMatch,
}

/// The tree's state, kept by each app.
#[derive(Clone, Debug, Default)]
pub struct Tree {
    pub nodes: Vec<Node>,
    pub expanded: BTreeSet<String>,
    /// Text in "Find a folder".
    pub find: String,
    /// Headings whose open/closed default was already set this session (never set twice, so
    /// the user's own clicks win).
    pub defaulted: BTreeSet<String>,
    /// Keyboard focus (a row id).
    pub focus: Option<String>,
    /// The folder shown on the right.
    pub selected: Option<String>,
    /// Rows whose name was too long and is drawn cut with "…" (last frame; full name on hover).
    pub cut: BTreeSet<String>,
    /// Rows are hidden below the bottom of the left list (last frame): "More folders below" shows.
    pub more_below: bool,
    /// The side menu as drawn last frame (for the test hook), see [`side_menu`].
    pub menu: MenuSeen,
    /// Measured last frame: the height of the line, views and Storage (gaps included), and
    /// what the folder part took beyond its scroll room ("More folders below"). The folder part
    /// gets what is left, so Storage always ends inside the column (card 170 acceptance 6).
    menu_bottom: f32,
    part_extra: f32,
    /// A folder [`Tree::reveal`] was asked for before its row was known (the listing was
    /// still loading): opened down to as soon as it is.
    reveal_wait: Option<String>,
    /// The open folder whose row was last brought fully into sight; a newly opened folder is
    /// scrolled to once, by the least amount (card 170 mockup gate, rows 02/03).
    scrolled_for: Option<String>,
    /// The open folder's row last frame: its top inside the folder list and its height.
    sel_at: Option<(String, f32, f32)>,
    /// How far the folder list was scrolled last frame.
    list_offset: f32,
    /// A row being renamed in place (card 229): its id, the text typed so far, and whether the
    /// box still has to take the keyboard (its first frame). Enter gives [`Event::Rename`],
    /// Escape or a click elsewhere leaves it unchanged.
    pub renaming: Option<(String, String, bool)>,
    /// While the app drags files (card 230): `Some(rows that refuse them)`, e.g. the folder they
    /// are in already. The row under the pointer is then outlined and becomes [`Tree::drop_on`].
    pub drag_refuse: Option<BTreeSet<String>>,
    /// The row the dragged files would land on this frame (see [`Tree::drag_refuse`]).
    pub drop_on: Option<String>,
    /// Every row drawn this frame with its response, so the app can hang its right-click menu
    /// on them with [`row_menus`] (card 229).
    pub row_seen: Vec<(String, egui::Response)>,
}

/// The app's right-click menu on the tree's rows (card 229, Drive and Photos): `menu` draws the
/// menu for the row id it is given. Call after [`side_menu`], every frame.
pub fn row_menus(rows: Vec<(String, egui::Response)>, mut menu: impl FnMut(&mut Ui, &str)) {
    for (id, resp) in rows {
        crate::house::context_menu(&resp, |ui| menu(ui, &id));
    }
}

/// What [`side_menu`] drew last frame.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct MenuSeen {
    /// The view rows, top to bottom (their keys).
    pub views: Vec<String>,
    /// The highlighted view, if a view (not a folder) is open.
    pub view: Option<String>,
    /// The whole column scrolls as one (drawer or a short window).
    pub one_scroll: bool,
    /// "Find a folder" was shown (more than [`FIND_ABOVE`] top folders).
    pub find: bool,
    /// The folders part (My files / Everyone's files) was drawn (hidden while Photos searches).
    pub folders: bool,
    /// The views and Storage were fully inside the column.
    pub views_in_sight: bool,
    pub storage: bool,
    /// Each view row's count, in row order (null = no count shown).
    pub counts: Vec<Option<u64>>,
}

/// What a click or key asked the app to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Open(String),
    /// A row was opened up: the app should list its folders if it has not yet.
    Expand(String),
    /// A row was renamed in place (card 229): its id and the new name (trimmed, not empty).
    Rename(String, String),
}

/// A tree key (the standard ARIA tree pattern).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    Enter,
    Char(char),
}

impl Tree {
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// Top folders in menu order (kind, then the order given: Settings order); folders inside
    /// a folder by name.
    fn kids(&self, parent: Option<&str>) -> Vec<&Node> {
        let mut k: Vec<&Node> = self.nodes.iter().filter(|n| n.parent.as_deref() == parent).collect();
        if parent.is_none() {
            k.sort_by_key(|n| n.kind);
        } else {
            k.sort_by_key(|n| n.name.to_lowercase());
        }
        k
    }

    /// How many top folders the menu has (My files, added, shared, Everyone's files).
    pub fn top_count(&self) -> usize {
        self.nodes.iter().filter(|n| n.parent.is_none()).count()
    }

    /// The rows that make the folder part long: the tops plus the folders under the Shared with
    /// me and Shared drives headings. "Find a folder" shows above [`FIND_ABOVE`] (card 316).
    pub fn source_count(&self) -> usize {
        let under_heading = |n: &&Node| matches!(n.parent.as_deref(), Some(sources::HEAD_SHARED | sources::HEAD_DRIVES));
        self.top_count() + self.nodes.iter().filter(under_heading).count()
    }

    /// Sets the open/closed start of the headings, once per session: Shared with me is open
    /// when it holds up to [`sources::SHARED_OPEN_UP_TO`] folders and closed above that; Shared
    /// drives and Everyone's files start closed. It waits for the first folder under Shared
    /// with me, and never touches a heading again after that (card 316).
    pub fn apply_defaults(&mut self) {
        let shared = self.nodes.iter().filter(|n| n.parent.as_deref() == Some(sources::HEAD_SHARED)).count();
        if shared > 0 && self.defaulted.insert(sources::HEAD_SHARED.to_string()) && shared <= sources::SHARED_OPEN_UP_TO {
            self.expanded.insert(sources::HEAD_SHARED.to_string());
        }
    }

    /// The grey words of a row: "All accounts" (Everyone's files), "From Sam · Can view"
    /// (shared with me), else the access word of an exception; an unreachable row says so.
    pub fn note(&self, n: &Node) -> Option<String> {
        if n.load == Load::Failed {
            return Some(UNREACHABLE.to_string());
        }
        match (n.parent.is_none(), n.kind, &n.owner) {
            // A folder under the Shared with me heading: the heading says "shared", so the note
            // is just who and what ("Sam · Can view").
            (false, Kind::Shared, Some(o)) if n.parent.as_deref() == Some(sources::HEAD_SHARED) => Some(match n.access {
                Access::CanView => format!("{o} · Can view"),
                Access::CanEdit => format!("{o} · Can edit"),
                _ => o.clone(),
            }),
            (true, Kind::Everyone, _) => Some("All accounts".to_string()),
            // A shared drive's row (card 303): my role in it ("Manager").
            (false, Kind::Drives, Some(role)) if n.parent.as_deref() == Some(sources::HEAD_DRIVES) => Some(role.clone()),
            (true, Kind::Shared, Some(o)) => Some(match n.access {
                Access::CanView => format!("From {o} · Can view"),
                Access::CanEdit => format!("From {o} · Can edit"),
                _ => format!("From {o}"),
            }),
            _ => n.access.row_word(),
        }
    }

    fn arrow(&self, n: &Node, open: bool) -> Arrow {
        // A failed folder stays closed with no children; an empty folder has no arrow.
        if n.load == Load::Failed || !n.has_children {
            Arrow::None
        } else if open {
            Arrow::Open
        } else {
            Arrow::Closed
        }
    }

    /// The ids that match "Find a folder", plus every folder above them.
    fn find_keep(&self) -> Option<BTreeSet<String>> {
        let q = self.find.trim().to_lowercase();
        if q.is_empty() {
            return None;
        }
        let mut keep = BTreeSet::new();
        for n in self.nodes.iter().filter(|n| n.name.to_lowercase().contains(&q)) {
            let mut at = Some(n);
            while let Some(x) = at {
                if !keep.insert(x.id.clone()) {
                    break;
                }
                at = x.parent.as_deref().and_then(|p| self.node(p));
            }
        }
        Some(keep)
    }

    /// The lines to draw: the top folders in menu order, a gap before Everyone's files.
    pub fn lines(&self) -> Vec<Line> {
        let keep = self.find_keep();
        let mut out = Vec::new();
        for n in self.kids(None).into_iter().filter(|n| keep.as_ref().is_none_or(|k| k.contains(&n.id))) {
            if n.kind == Kind::Everyone && !out.is_empty() && !out.contains(&Line::Gap) {
                out.push(Line::Gap);
            }
            self.push_rows(&mut out, n, 0, keep.as_ref());
        }
        if keep.is_some() && !out.iter().any(|l| matches!(l, Line::Row { .. })) {
            out.push(Line::NoMatch);
        }
        out
    }

    fn push_rows(&self, out: &mut Vec<Line>, n: &Node, depth: usize, keep: Option<&BTreeSet<String>>) {
        // While finding, every kept folder is shown open so the match is in sight.
        let open = n.load != Load::Failed && (keep.is_some() || self.expanded.contains(&n.id));
        let arrow = self.arrow(n, open);
        out.push(Line::Row { id: n.id.clone(), depth, arrow });
        if arrow == Arrow::Open {
            for k in self.kids(Some(&n.id)) {
                if keep.is_none_or(|s| s.contains(&k.id)) {
                    self.push_rows(out, k, depth + 1, keep);
                }
            }
        }
    }

    fn row_ids(&self) -> Vec<String> {
        self.lines()
            .into_iter()
            .filter_map(|l| match l {
                Line::Row { id, .. } => Some(id),
                _ => None,
            })
            .collect()
    }

    /// Opens or closes a row; opening asks the app to list it.
    pub fn toggle(&mut self, id: &str) -> Option<Event> {
        if self.expanded.remove(id) {
            None
        } else {
            self.expanded.insert(id.to_string());
            Some(Event::Expand(id.to_string()))
        }
    }

    /// Moves the keyboard focus or opens/closes rows, like the ARIA tree pattern.
    pub fn key(&mut self, key: Key) -> Option<Event> {
        let ids = self.row_ids();
        if ids.is_empty() {
            return None;
        }
        let at = self.focus.as_ref().and_then(|f| ids.iter().position(|i| i == f));
        let go = |i: usize| Some(ids[i].clone());
        match key {
            Key::Up => self.focus = go(at.map_or(0, |i| i.saturating_sub(1))),
            Key::Down => self.focus = go(at.map_or(0, |i| (i + 1).min(ids.len() - 1))),
            Key::Home => self.focus = go(0),
            Key::End => self.focus = go(ids.len() - 1),
            Key::Right => {
                let id = self.focus.clone()?;
                let n = self.node(&id)?;
                if self.arrow(n, false) == Arrow::None {
                    return None;
                }
                if !self.expanded.contains(&id) {
                    return self.toggle(&id);
                }
                // Already open: into its first folder.
                if let Some(next) = at.and_then(|i| ids.get(i + 1))
                    && self.node(next).and_then(|c| c.parent.as_deref()) == Some(id.as_str())
                {
                    self.focus = Some(next.clone());
                }
            }
            Key::Left => {
                let id = self.focus.clone()?;
                if self.expanded.contains(&id) && self.find.trim().is_empty() {
                    self.expanded.remove(&id);
                } else if let Some(p) = self.node(&id).and_then(|n| n.parent.clone()) {
                    self.focus = Some(p);
                }
            }
            Key::Enter => {
                let id = self.focus.clone()?;
                self.selected = Some(id.clone());
                return Some(Event::Open(id));
            }
            Key::Char(c) => {
                // Type-ahead: the next row (after the focus) whose name starts with the letter.
                let c = c.to_lowercase().to_string();
                let start = at.map_or(0, |i| i + 1);
                let hit = (0..ids.len())
                    .map(|k| (start + k) % ids.len())
                    .find(|&i| self.node(&ids[i]).is_some_and(|n| n.name.to_lowercase().starts_with(&c)));
                if let Some(i) = hit {
                    self.focus = go(i);
                }
            }
        }
        None
    }

    /// Opens every folder above `id`, so a folder opened from elsewhere is in sight. My files
    /// itself opened (its root, or any own folder) shows its folders: it is never closed by
    /// default (card 170 mockup gate, row 09); the shared rows follow its folders.
    pub fn reveal(&mut self, id: &str) {
        self.reveal_wait = Some(id.to_string());
        self.apply_reveal();
    }

    /// Does a waiting [`Tree::reveal`] once its row is known.
    fn apply_reveal(&mut self) {
        let Some(id) = self.reveal_wait.clone() else { return };
        let Some((parent, kind)) = self.node(&id).map(|n| (n.parent.clone(), n.kind)) else { return };
        self.reveal_wait = None;
        if parent.is_none() && kind == Kind::MyFiles {
            self.expanded.insert(id.clone());
        }
        let mut at = parent;
        while let Some(p) = at {
            at = self.node(&p).and_then(|n| n.parent.clone());
            self.expanded.insert(p);
        }
    }

    /// State for the test hook.
    pub fn snapshot(&self) -> serde_json::Value {
        serde_json::json!({
            "rows": self.row_ids(),
            // The shown name of each row, in row order (card 170: "My files" first).
            "labels": self.row_ids().iter().map(|id| self.nodes.iter().find(|n| &n.id == id).map(|n| n.name.clone()).unwrap_or_default()).collect::<Vec<_>>(),
            "expanded": self.expanded.iter().collect::<Vec<_>>(),
            "find": self.find,
            "focus": self.focus,
            "selected": self.selected,
            "no_match": self.lines().contains(&Line::NoMatch),
            "cut_rows": self.cut.iter().collect::<Vec<_>>(),
            "more_below": self.more_below,
            // The open folder whose row was brought fully into sight (null while it is not yet).
            "in_sight": self.scrolled_for,
            "counts": self.nodes.iter().filter_map(|n| n.count.map(|c| (n.id.clone(), c))).collect::<std::collections::BTreeMap<_, _>>(),
            // Card 170 side menu: each row's grey words, the gap, unreachable rows and the menu parts.
            "notes": self.row_ids().iter().map(|id| self.node(id).and_then(|n| self.note(n)).unwrap_or_default()).collect::<Vec<_>>(),
            "gap": self.lines().contains(&Line::Gap),
            "unreachable": self.nodes.iter().filter(|n| n.load == Load::Failed).map(|n| n.id.clone()).collect::<Vec<_>>(),
            "menu": self.menu,
            // Card 251: the folder colour each row's icon wears ("#RRGGBB"), coloured rows only.
            "colours": self.nodes.iter().filter_map(|n| n.colour.map(|c| (n.id.clone(), house::hex(c)))).collect::<std::collections::BTreeMap<_, _>>(),
        })
    }
}

/// How much the right side shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Scope {
    ThisFolder,
    WithSubfolders,
}

impl Scope {
    pub fn word(self) -> &'static str {
        match self {
            Scope::ThisFolder => "This folder",
            Scope::WithSubfolders => "Include subfolders",
        }
    }
}

/// 10482 → "10,482" (the design crate's, shared with Photos People).
pub use starbase_design::ui::thousands;

/// Whose folder the count line is about: yours (or one you can change), or one you can only view,
/// which names its owner ("388 items · owner Sam"). `Owner(None)`: the owner's account was removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who<'a> {
    Me,
    Owner(Option<&'a str>),
}

/// The one count line beside the chip, shared by Drive and Photos (card 170, mockup A).
/// `noun`: ("item", "items") or ("picture", "pictures"); `all` none = subfolders still counting.
/// - subfolders hold more: both numbers, the switch's side first ("6 items in this folder · 214
///   with subfolders" / "214 items with subfolders · 6 in this folder");
/// - no subfolders at all: the number and "no subfolders" ("42 items · no subfolders", mockup
///   frames 00 and 02: the same words in Drive and Photos, only the noun differs);
/// - subfolders that hold nothing more: ONE number ("12 items"), as two equal numbers read like a bug;
/// - still counting: "224 in this folder · counting subfolders…";
/// - a folder you can only view: the chosen side's number and its owner ("388 items · owner Sam").
///
/// An empty folder's count line says "Empty folder" (see [`is_empty`]); the chip still says who has access.
pub fn count_line(scope: Scope, here: u64, all: Option<u64>, subfolders: bool, noun: (&str, &str), who: Who<'_>) -> String {
    let n = |c: u64| format!("{} {}", thousands(c), if c == 1 { noun.0 } else { noun.1 });
    let Some(all) = all else {
        return format!("{} in this folder · counting subfolders…", thousands(here));
    };
    if let Who::Owner(owner) = who {
        let c = if scope == Scope::WithSubfolders { all.max(here) } else { here };
        return format!("{} · owner {}", n(c), owner.filter(|o| !o.is_empty()).unwrap_or("(removed account)"));
    }
    if !subfolders {
        return format!("{} · no subfolders", n(here));
    }
    if all <= here {
        return n(here);
    }
    match scope {
        Scope::ThisFolder => format!("{} in this folder · {} with subfolders", n(here), thousands(all)),
        Scope::WithSubfolders => format!("{} with subfolders · {} in this folder", n(all), thousands(here)),
    }
}

/// Nothing in the folder or below it: the count line says "Empty folder" (card 241).
pub fn is_empty(here: u64, all: Option<u64>) -> bool {
    here == 0 && all == Some(0)
}

/// The note under a view-only folder's chip row (mockup A, viewer).
pub fn view_note(owner: Option<&str>) -> String {
    match owner.filter(|o| !o.is_empty()) {
        Some(who) => format!("You can view this folder. To add or change files, ask {who}, who owns it."),
        None => "You can view this folder. To add or change files, ask its owner.".to_string(),
    }
}

/// Why Share (and the switch, for a failed folder) is greyed, or none when it is not.
pub fn share_blocked(access: Access, load: Load) -> Option<&'static str> {
    if load == Load::Failed {
        Some("Can't share while the folder can't be reached")
    } else if access == Access::CanView {
        Some("Only people who can change this folder can share it")
    } else {
        None
    }
}

/// One crumb of the path line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Crumb {
    /// The part at this index.
    Part(usize),
    /// "… ▾": the folded parts (indexes), opened as a menu.
    More(Vec<usize>),
}

/// The crumbs for `len` parts, at most `max` shown: the first, "… ▾", then the last ones.
pub fn crumbs(len: usize, max: usize) -> Vec<Crumb> {
    let max = max.max(3);
    if len <= max {
        return (0..len).map(Crumb::Part).collect();
    }
    let tail = max - 2;
    let mut out = vec![Crumb::Part(0), Crumb::More((1..len - tail).collect())];
    out.extend((len - tail..len).map(Crumb::Part));
    out
}

/// Draws the tree under a "Find a folder" box. Targets: `<p>:tree:find`, `<p>:tree:row:<id>`,
/// `<p>:tree:toggle:<id>`.
pub fn tree_ui(ui: &mut Ui, p: &str, tree: &mut Tree) -> Option<Event> {
    let find = find_ui(ui, p, tree);
    rows_ui(ui, p, tree, find)
}

/// The tree as it sits in the left list, under the pages (card tree, mockup A): "Find a folder"
/// and the note stay put; the rows scroll in the `height` left, with "More folders below" while
/// some are hidden. Targets as [`tree_ui`], plus `<p>:tree:more`.
pub fn tree_list_ui(ui: &mut Ui, p: &str, tree: &mut Tree, height: f32) -> Option<Event> {
    let top = ui.cursor().top();
    tree.apply_reveal();
    let find = find_ui(ui, p, tree);
    let cue = if tree.more_below { 24.0 } else { 0.0 };
    let room = (height - (ui.cursor().top() - top) - cue).max(ROW_H * 2.0);
    folder_part(ui, p, tree, room, find)
}

/// The folder rows in their own scroll area `room` high, with "More folders below" while some
/// are hidden. Target `<p>:tree:more`.
fn folder_part(ui: &mut Ui, p: &str, tree: &mut Tree, room: f32, find: egui::Id) -> Option<Event> {
    let mut area = egui::ScrollArea::vertical().id_salt((p, "tree_list")).auto_shrink([false, true]).max_height(room);
    // A newly opened folder's row out of sight: scroll by the least amount that shows it whole
    // (mockup gate rows 02/03). In sight, or everything fits: the list stays where it is.
    if let Some((id, y, h)) = tree.sel_at.clone()
        && tree.selected.as_deref() == Some(id.as_str())
        && tree.scrolled_for.as_deref() != Some(id.as_str())
    {
        let off = tree.list_offset;
        let to = if y < off {
            y
        } else if y + h > off + room {
            y + h - room
        } else {
            off
        };
        if (to - off).abs() > 0.5 {
            area = area.vertical_scroll_offset(to.max(0.0));
            ui.ctx().request_repaint();
        }
    }
    let out = area.show(ui, |ui| {
        let e = rows_ui(ui, p, tree, find);
        // Rows end below the visible part: some are hidden.
        (e, ui.min_rect().bottom() > ui.clip_rect().bottom() + 1.0)
    });
    house::target(ui.ctx(), &format!("{p}:menu:folders"), out.inner_rect);
    tree.list_offset = out.state.clamped_offset().y;
    let (event, more) = out.inner;
    tree.more_below = more;
    if tree.more_below {
        let r = ui.label(RichText::new("More folders below").size(house::NOTE).color(theme::text_dim()));
        house::target(ui.ctx(), &format!("{p}:tree:more"), r.rect);
    }
    event
}

/// One view row of the side menu, passed in by each app with its real icon (card 170 D2).
#[derive(Clone, Copy, Debug)]
pub struct ViewRow<'a> {
    /// The app's key for the view; used in targets and [`MenuEvent::View`].
    pub key: &'a str,
    pub label: &'a str,
    pub icon: &'a str,
    pub count: Option<u64>,
}

/// A folder row's count: like the views, only above 0 (no "From Bob 0"); an unreachable row
/// says so in place of its count (A11).
fn row_count(n: &Node, bad: bool) -> Option<String> {
    if bad { None } else { n.count.filter(|c| *c > 0).map(thousands) }
}

/// What [`side_menu`] is given besides the tree.
pub struct Menu<'a> {
    pub views: &'a [ViewRow<'a>],
    /// The open view's key. A view open means no folder is highlighted.
    pub view: Option<&'a str>,
    /// The Storage row at the bottom, with its words ("412 GB used of 2 TB") when known.
    pub storage: Option<Option<&'a str>>,
    /// Height of the whole column.
    pub height: f32,
    /// Drawn in the narrow window's drawer: the column scrolls as one piece (D7).
    pub drawer: bool,
    /// The folders part (My files, Everyone's files, the added folders) is drawn. Photos hides
    /// it while a search is on, as a search looks everywhere (card 181 row 5); Drive always shows it.
    pub folders: bool,
}

/// What a click in the side menu asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEvent {
    Folder(Event),
    View(String),
    Storage,
}

/// The one side menu of Drive and Photos (card 170 D1, D7, D8), top to bottom: the app's
/// New/Upload button (`slot`), "Find a folder" (more than [`FIND_ABOVE`] top folders), the
/// folders (scrolling on their own), a line, the views and Storage. A window shorter than
/// [`ONE_SCROLL_BELOW`], or the drawer, scrolls the whole column as one.
/// Targets: `<p>:tree:find`, `<p>:tree:row:<id>`, `<p>:tree:toggle:<id>`, `<p>:menu:folders`,
/// `<p>:menu:line`, `<p>:menu:view:<key>`, `<p>:menu:storage`, `<p>:tree:more`.
pub fn side_menu(ui: &mut Ui, p: &str, tree: &mut Tree, menu: Menu<'_>, slot: impl FnOnce(&mut Ui)) -> Option<MenuEvent> {
    if menu.view.is_some() {
        tree.selected = None;
    }
    tree.apply_reveal();
    let one = menu.drawer || menu.height < ONE_SCROLL_BELOW;
    let show_find = menu.folders && tree.source_count() > FIND_ABOVE;
    if !show_find {
        tree.find.clear();
    }
    tree.menu = MenuSeen {
        views: menu.views.iter().map(|v| v.key.to_string()).collect(),
        view: menu.view.map(str::to_string),
        one_scroll: one,
        find: show_find,
        folders: menu.folders,
        views_in_sight: false,
        storage: menu.storage.is_some(),
        counts: menu.views.iter().map(|v| v.count).collect(),
    };
    let top = ui.cursor().top();
    let mut event = None;
    // The drawer and a short window scroll the column as one piece, under the app's
    // Upload/New button, which stays put at the top (card 170 sidemenu mockup, 640 frame).
    let mut slot = Some(slot);
    if one && let Some(slot) = slot.take() {
        slot(ui);
    }
    let pinned = ui.cursor().top() - top;
    let body = |ui: &mut Ui, tree: &mut Tree, room: Option<f32>| {
        if let Some(slot) = slot {
            slot(ui);
        }
        let find = if show_find { Some(menu_find_ui(ui, p, tree, &mut event)) } else { None };
        let find_id = find.unwrap_or(egui::Id::NULL);
        let e = match room {
            // No folders part (a search is on): the views and Storage still sit at the bottom.
            Some(bottom) if !menu.folders => {
                let bottom = if tree.menu_bottom > 0.0 { tree.menu_bottom } else { bottom };
                ui.add_space((top + menu.height - bottom - ui.cursor().top()).max(0.0));
                tree.more_below = false;
                None
            }
            None if !menu.folders => {
                tree.more_below = false;
                None
            }
            Some(bottom) => {
                // First frame: the sizes the parts are drawn at, plus egui's gaps; then measured.
                let gap = ui.spacing().item_spacing.y;
                let bottom = if tree.menu_bottom > 0.0 { tree.menu_bottom } else { bottom + gap * (menu.views.len() as f32 + 2.0) };
                let extra = if tree.more_below { tree.part_extra.max(24.0) } else { 0.0 };
                let room = (menu.height - (ui.cursor().top() - top) - bottom - extra).max(ROW_H * 3.0);
                let start = ui.cursor().top();
                let e = folder_part(ui, p, tree, room, find_id);
                tree.part_extra = (ui.cursor().top() - start - room).max(0.0);
                // Card 242: a short tree is followed directly by the line, views and Storage (no
                // gap). A tree taller than its room scrolls inside `room`, which already ends
                // where the views start, so they stay at the bottom edge of the window.
                e
            }
            None => {
                let r = ui.vertical(|ui| rows_ui(ui, p, tree, find_id));
                house::target(ui.ctx(), &format!("{p}:menu:folders"), r.response.rect);
                tree.more_below = false;
                r.inner
            }
        };
        if let Some(e) = e {
            event = Some(MenuEvent::Folder(e));
        }
        let line_top = ui.cursor().top();
        let bottom_from = line_top;
        house::side_line(ui);
        house::target(
            ui.ctx(),
            &format!("{p}:menu:line"),
            Rect::from_min_size(egui::pos2(ui.cursor().left(), line_top), vec2(ui.available_width(), 23.0)),
        );
        for v in menu.views {
            let count = v.count.map(thousands);
            let out = house::side_row(
                ui,
                house::SideRow {
                    indent: 6.0,
                    arrow: None,
                    icon: crate::icons::icon(v.icon),
                    icon_colour: None,
                    busy: false,
                    name: v.label,
                    note: None,
                    count: count.as_deref(),
                    sub: None,
                    selected: menu.view == Some(v.key),
                    bad: false,
                },
            );
            house::target(ui.ctx(), &format!("{p}:menu:view:{}", v.key), out.response.rect);
            if out.response.clicked() {
                event = Some(MenuEvent::View(v.key.to_string()));
            }
        }
        let mut last = ui.cursor().top();
        if let Some(words) = menu.storage {
            let out = house::side_row(
                ui,
                house::SideRow {
                    indent: 6.0,
                    arrow: None,
                    icon: crate::icons::icon("storage"),
                    icon_colour: None,
                    busy: false,
                    name: "Storage",
                    note: None,
                    count: None,
                    sub: words,
                    selected: menu.view == Some("storage"),
                    bad: false,
                },
            );
            house::target(ui.ctx(), &format!("{p}:menu:storage"), out.response.rect);
            if out.response.clicked() {
                event = Some(MenuEvent::Storage);
            }
            last = out.response.rect.bottom();
        }
        tree.menu.views_in_sight = last <= ui.clip_rect().bottom() + 0.5 && last <= top + menu.height + 0.5;
        tree.menu_bottom = if room.is_some() { ui.cursor().top().max(last) - bottom_from } else { 0.0 };
    };
    if one {
        egui::ScrollArea::vertical()
            .id_salt((p, "side_all"))
            .auto_shrink([false, true])
            .max_height((menu.height - pinned).max(ROW_H * 3.0))
            .show(ui, |ui| body(ui, tree, None));
    } else {
        let storage_h = match menu.storage {
            Some(Some(_)) => starbase_design::ui::SIDE_ROW_TALL,
            Some(None) => ROW_H,
            None => 0.0,
        };
        let bottom = 23.0 + menu.views.len() as f32 * ROW_H + storage_h;
        body(ui, tree, Some(bottom));
    }
    event
}

/// "Find a folder" in the side menu: Escape empties it, Enter opens the first folder that matches
/// (E11: the only keys of the box).
fn menu_find_ui(ui: &mut Ui, p: &str, tree: &mut Tree, event: &mut Option<MenuEvent>) -> egui::Id {
    let find = house::search_box(ui, &format!("{p}:tree:find"), &mut tree.find, "Find a folder");
    ui.add_space(house::XS);
    if find.has_focus() || find.lost_focus() {
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            tree.find.clear();
        } else if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let q = tree.find.trim().to_lowercase();
            let hit = tree.row_ids().into_iter().find(|id| !q.is_empty() && tree.node(id).is_some_and(|n| n.name.to_lowercase().contains(&q)));
            if let Some(id) = hit {
                tree.selected = Some(id.clone());
                *event = Some(MenuEvent::Folder(Event::Open(id)));
            }
        }
    }
    find.id
}

/// The thin rule between the pages and the folder tree in the left list.
pub fn list_divider(ui: &mut Ui) {
    ui.add_space(house::S);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, egui::Stroke::new(1.0, theme::divider()));
    ui.add_space(house::S);
}

fn find_ui(ui: &mut Ui, p: &str, tree: &mut Tree) -> egui::Id {
    let find = house::search_box(ui, &format!("{p}:tree:find"), &mut tree.find, "Find a folder");
    house::target(ui.ctx(), &format!("{p}:tree:find"), find.rect);
    if tree.nodes.iter().any(|n| n.count.is_some()) {
        ui.add_space(house::XS);
        let r = ui.label(RichText::new("Counts include subfolders").size(house::NOTE).color(theme::text_dim()));
        house::target(ui.ctx(), &format!("{p}:tree:note"), r.rect);
    }
    find.id
}

fn rows_ui(ui: &mut Ui, p: &str, tree: &mut Tree, find: egui::Id) -> Option<Event> {
    let mut event = None;
    tree.row_seen.clear();
    tree.drop_on = None;
    if tree.selected.is_none() {
        tree.scrolled_for = None;
    }
    // Rows sit edge to edge, ROW_H apart (mockup: 34 px), not ROW_H plus egui's item gap.
    ui.spacing_mut().item_spacing.y = 0.0;
    for line in tree.lines() {
        match line {
            Line::Gap => {
                ui.add_space(10.0);
            }
            Line::NoMatch => {
                ui.label(RichText::new("No folders match").size(house::NOTE).color(theme::text_dim()));
            }
            Line::Row { id, depth, arrow } => {
                if let Some(e) = row_ui(ui, p, tree, &id, depth, arrow) {
                    event = Some(e);
                }
            }
        }
    }
    // A press anywhere else (a photo's tile, a file, the viewer over the page) moves the keys on:
    // the tree lets go of its focus row. It kept it for good after one click on a folder, and took
    // Left/Right, Home/End and Enter every frame from what was clicked later (card 327: the photo
    // viewer's arrows did nothing after a folder had been clicked in the side menu).
    // The layer under the press: panels (no Area) are the background layer.
    let area = ui.min_rect().intersect(ui.clip_rect());
    let pressed_at = ui.input(|i| if i.pointer.any_pressed() { i.pointer.press_origin() } else { None });
    if let Some(at) = pressed_at
        && (!area.contains(at) || ui.ctx().layer_id_at(at).unwrap_or_else(egui::LayerId::background) != ui.layer_id())
    {
        tree.focus = None;
    }
    // A text box has the keys (Find a folder, or a box drawn after the tree such as Drive's
    // rename box for a new folder): the tree's focus row must not take its Enter and arrows,
    // or Enter never reaches the box and the name is not saved (card 228).
    let typing = ui.memory(|m| m.focused()).is_some_and(|f| f == find || egui::TextEdit::load_state(ui.ctx(), f).is_some());
    if typing {
        return event;
    }
    let keys = [
        (egui::Key::ArrowUp, Key::Up),
        (egui::Key::ArrowDown, Key::Down),
        (egui::Key::ArrowLeft, Key::Left),
        (egui::Key::ArrowRight, Key::Right),
        (egui::Key::Home, Key::Home),
        (egui::Key::End, Key::End),
        (egui::Key::Enter, Key::Enter),
    ];
    if tree.focus.is_some() {
        for (k, tk) in keys {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k))
                && let Some(e) = tree.key(tk)
            {
                event = Some(e);
            }
        }
    }
    event
}

fn row_ui(ui: &mut Ui, p: &str, tree: &mut Tree, id: &str, depth: usize, arrow: Arrow) -> Option<Event> {
    let n = tree.node(id)?.clone();
    let note = tree.note(&n);
    let bad = n.load == Load::Failed;
    let icon = if bad {
        "cloud_off"
    } else if n.colour.is_some() {
        "folder_fill"
    } else if n.parent.is_none() {
        n.kind.icon()
    } else {
        "folder"
    };
    // An unreachable row says so in place of its count (A11); the count is never cut.
    let count = row_count(&n, bad);
    let out = house::side_row(
        ui,
        house::SideRow {
            indent: 6.0 + depth.min(MAX_INDENT) as f32 * INDENT,
            arrow: match arrow {
                Arrow::None => None,
                Arrow::Open => Some(true),
                Arrow::Closed => Some(false),
            },
            icon: crate::icons::icon(icon),
            icon_colour: n.colour,
            busy: n.load == Load::Loading,
            name: &n.name,
            note: note.as_deref(),
            count: count.as_deref(),
            sub: None,
            selected: tree.selected.as_deref() == Some(id),
            bad,
        },
    );
    let r = out.response.rect;
    house::target(ui.ctx(), &format!("{p}:tree:row:{id}"), r);
    tree.row_seen.push((id.to_string(), out.response.clone()));
    // Files dragged over a row that takes them: outlined, and it is where they land (card 230).
    if tree.drag_refuse.as_ref().is_some_and(|no| !no.contains(id)) && !bad && ui.rect_contains_pointer(r) {
        ui.painter().rect_stroke(r, 17, egui::Stroke::new(2.0, house::BLUE), egui::StrokeKind::Inside);
        tree.drop_on = Some(id.to_string());
    }
    if let Some(done) = rename_ui(ui, p, tree, id, r, depth) {
        return done;
    }
    // The open folder's row: where it sits in the list, for [`folder_part`]'s scroll to it.
    // Once it is wholly in sight it is left alone, so the wheel is never fought ("More
    // folders below" may take room the frame after the scroll: then it scrolls again).
    if tree.selected.as_deref() == Some(id) {
        tree.sel_at = Some((id.to_string(), r.top() - ui.min_rect().top(), r.height()));
        if tree.scrolled_for.as_deref() != Some(id) && ui.clip_rect().contains_rect(r) {
            tree.scrolled_for = Some(id.to_string());
        }
    }
    if tree.focus.as_deref() == Some(id) && tree.selected.as_deref() != Some(id) {
        ui.painter().rect_stroke(r, 17, egui::Stroke::new(1.0, theme::text_dim()), egui::StrokeKind::Inside);
    }
    let mut toggled = None;
    if let Some(arrow_r) = out.arrow {
        house::target(ui.ctx(), &format!("{p}:tree:toggle:{id}"), arrow_r);
        if ui.input(|i| i.pointer.primary_clicked() && i.pointer.interact_pos().is_some_and(|q| arrow_r.expand(4.0).contains(q))) {
            toggled = Some(tree.toggle(id));
        }
    }
    if out.cut {
        house::target(ui.ctx(), &format!("{p}:tree:cut:{id}"), r);
        tree.cut.insert(id.to_string());
    } else {
        tree.cut.remove(id);
    }
    if let Some(t) = toggled {
        return t;
    }
    // A click on an unreachable row is the retry: the app opens it again (A11).
    if out.response.clicked() {
        tree.focus = Some(id.to_string());
        tree.selected = Some(id.to_string());
        return Some(Event::Open(id.to_string()));
    }
    None
}

/// The in-place name box over a row being renamed (card 229), target `<p>:tree:rename`.
/// `Some(event)` ends the row's drawing: `Some(None)` while typing or when left unchanged.
fn rename_ui(ui: &mut Ui, p: &str, tree: &mut Tree, id: &str, r: egui::Rect, depth: usize) -> Option<Option<Event>> {
    let (rid, text, focus) = tree.renaming.as_mut()?;
    if rid != id {
        return None;
    }
    let left = r.left() + 6.0 + depth.min(MAX_INDENT) as f32 * INDENT + 40.0;
    let at = egui::Rect::from_min_max(egui::pos2(left.min(r.right() - 60.0), r.top() + 4.0), egui::pos2(r.right() - 8.0, r.bottom() - 4.0));
    let tid = ui.make_persistent_id(("tree_rename", id));
    let te = starbase_design::ui::line_field_at(ui, theme::look(), at, text, tid, house::BODY, "Name");
    house::target(ui.ctx(), &format!("{p}:tree:rename"), at);
    if *focus {
        te.request_focus();
        *focus = false;
        ui.ctx().request_repaint();
        return Some(None);
    }
    if !te.lost_focus() {
        return Some(None);
    }
    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
    let name = text.trim().to_string();
    let id = id.to_string();
    tree.renaming = None;
    if enter {
        ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    }
    let old = tree.node(&id).map(|n| n.name.clone());
    Some((enter && !name.is_empty() && old.as_deref() != Some(name.as_str())).then_some(Event::Rename(id, name)))
}

/// A tree row's name: always one line, cut with "…" to `width`.
pub fn name_galley(painter: &egui::Painter, name: &str, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), FontId::proportional(house::BODY), theme::text());
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    painter.layout_job(job)
}

/// The two-part switch. Returns true when it changed. Targets `<p>:scope:this`, `<p>:scope:all`.
pub fn scope_ui(ui: &mut Ui, p: &str, scope: &mut Scope, enabled: bool) -> bool {
    let mut changed = false;
    let all = [Scope::ThisFolder, Scope::WithSubfolders];
    let chosen = all.iter().position(|s| s == scope).unwrap_or(0);
    let (picked, parts) = ui
        .add_enabled_ui(enabled, |ui| {
            house::segmented(ui, &[Scope::ThisFolder.word(), Scope::WithSubfolders.word()], chosen, &[SWITCH_W.0, SWITCH_W.1])
        })
        .inner;
    for (r, key) in parts.iter().zip(["this", "all"]) {
        house::target(ui.ctx(), &format!("{p}:scope:{key}"), r.rect);
    }
    if let Some(i) = picked {
        *scope = all[i];
        changed = true;
    }
    changed
}

/// Below this window width Drive and Photos fold their pages and folder tree into the "Menu" drawer.
pub const DRAWER_BELOW: f32 = 760.0;
/// Width of the open drawer.
pub const DRAWER_W: f32 = 320.0;
/// The drawer starts under the top bar (mockup A 640).
pub const DRAWER_TOP: f32 = 64.0;
/// The drawer frame's margin on each side (house panel frame: 16 px).
const DRAWER_PAD: f32 = 16.0;

/// The narrow-window "Menu" button and, when `open`, a drawer over the left edge holding
/// `contents` (pages first, then folders: the caller draws them in that order). Escape, the Menu
/// button again or a click outside closes it. Shared by Drive and Photos. `contents` gets the
/// height left in the drawer, down to the window's bottom, and scrolls itself as one piece in it
/// (the side menu does: [`Menu::drawer`]); the drawer adds no scroll area of its own, so no inner
/// list can catch the wheel before the whole drawer has scrolled (card 170, 640 px).
/// Targets `<p>:menu`, `<p>:menu:drawer`.
pub fn drawer_ui(ui: &mut Ui, p: &str, open: &mut bool, contents: impl FnOnce(&mut Ui, f32)) {
    let b = ui.add(house::secondary("Menu").icon(crate::icons::icon("menu")).min_size(vec2(96.0, 36.0)));
    house::target(ui.ctx(), &format!("{p}:menu"), b.rect);
    if b.clicked() {
        *open = !*open;
        return;
    }
    if !*open {
        return;
    }
    let ctx = ui.ctx().clone();
    let screen = ctx.content_rect();
    // Under the top bar (mockup A 640: y 64), the page beside it dimmed.
    let top = screen.top() + DRAWER_TOP;
    let rect = Rect::from_min_max(egui::pos2(screen.left(), top), egui::pos2(screen.left() + DRAWER_W.min(screen.width()), screen.bottom()));
    let dim = Rect::from_min_max(egui::pos2(screen.left(), top), screen.max);
    ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::unique((p, "menu_dim")))).rect_filled(dim, 0.0, house::scrim());
    let area = egui::Area::new(egui::Id::unique((p, "menu_drawer"))).order(egui::Order::Foreground).fixed_pos(rect.min).show(&ctx, |ui| {
        house::panel_frame().show(ui, |ui| {
            ui.set_min_size(rect.size() - vec2(2.0 * DRAWER_PAD, 2.0 * DRAWER_PAD));
            ui.set_max_width(rect.width() - 2.0 * DRAWER_PAD);
            // No title row: New / Upload is the first thing in the drawer (card 170 full mockup, 640);
            // Escape, a click beside it or the Menu button close it. The frame's inner bottom edge
            // is the window's bottom less the frame's margin.
            let room = (rect.bottom() - DRAWER_PAD - ui.cursor().top()).max(ROW_H * 3.0);
            ui.set_max_height(rect.height() - 2.0 * DRAWER_PAD);
            contents(ui, room);
        })
    });
    house::target(&ctx, &format!("{p}:menu:drawer"), area.response.rect);
    let outside = ctx.input(|i| i.pointer.any_click() && i.pointer.interact_pos().is_some_and(|q| !area.response.rect.contains(q)));
    if starbase_design::typing::escape_pressed(&ctx) || outside {
        *open = false;
    }
}

/// Widths of the switch's two halves (mockup A: 110 + 156).
pub const SWITCH_W: (f32, f32) = (110.0, 156.0);
/// From this window width the switch and Share sit on the chip's row (mockup 1280); narrower,
/// on a row of their own under it (mockup 960 and 640).
pub const HEAD_ONE_ROW: f32 = 1100.0;

/// Width of the left list (pages, then the folder tree) in a window `w` wide: 300 from 1100 px
/// (mockup 1280: rows 280 wide), 260 below (mockup 960).
pub fn left_width(w: f32) -> f32 {
    if w >= HEAD_ONE_ROW { 300.0 } else { 260.0 }
}

/// The folder title block at the top of the content card, shared by Drive and Photos.
pub struct Head<'a> {
    /// The folders above this one ("Library", "My files", …), drawn as links; may be empty.
    pub crumbs: &'a [String],
    pub title: &'a str,
    /// The title is a page's title (a view, not a folder: Photos' All photos), drawn by
    /// [`house::page_title_row`] so it sits and reads like every other page's title (card 201);
    /// false: a folder's 20 px title under its crumbs.
    pub page: bool,
    /// The chip under the title ("Only you", "Shared with 3", "Can view"); none outside folders.
    pub access: Option<Access>,
    /// "11,686 pictures with subfolders · 224 in this folder".
    pub count: Option<String>,
    /// The two-part switch and whether it can be used; none outside folders (and on views such as
    /// All photos, which are not a folder).
    pub scope: Option<(Scope, bool)>,
    /// The folder has subfolders. Without any, the switch shows "This folder", greyed, with the
    /// hover note "This folder has no subfolders" (spec D5, mockup Cornwall).
    pub subfolders: bool,
    /// Share, and whether it can be used; none where there is nothing to share.
    pub share: Option<bool>,
    /// "▶ Slideshow" after Share (Photos, mockup frames 00 and 10), and whether there are pictures
    /// to play; none in Drive.
    pub slideshow: Option<bool>,
    /// Background work line ("Finding faces: 3,085 left, about 3 h"), Photos home only (card 194).
    pub progress: Option<String>,
    /// Nothing in the folder: the count line says "Empty folder"; the chip still says who has access.
    pub empty: bool,
    /// Why Share is greyed, in small dim words under it ("Only people who can change this folder
    /// can share it"); none when it can be used.
    pub reason: Option<&'a str>,
    /// A notice strip under the chip row ("You can view this folder. To add or change files, ask
    /// Sam, who owns it."); none for your own folders.
    pub note: Option<String>,
}

impl Head<'_> {
    /// The grey line beside the chip: the count, or "Empty folder" when there is nothing here.
    pub fn count_text(&self) -> Option<String> {
        if self.empty { Some("Empty folder".to_string()) } else { self.count.clone() }
    }

    /// The switch as drawn: the side shown and whether it can be used. No subfolders: "This
    /// folder", greyed, whatever side is remembered.
    pub fn switch(&self) -> Option<(Scope, bool)> {
        self.scope.map(|(s, on)| if self.subfolders { (s, on) } else { (Scope::ThisFolder, false) })
    }

    /// What the block shows, for the test hook (`head`: chip, count, reason, note, switch).
    pub fn snapshot(&self) -> serde_json::Value {
        serde_json::json!({
            "switch": self.switch().map(|(s, on)| serde_json::json!({"side": s.word(), "enabled": on, "subfolders": self.subfolders})),
            "title": self.title,
            "page": self.page,
            "chip": self.access.map(Access::chip_word),
            "count": self.count_text(),
            "reason": self.reason,
            "note": self.note,
            "slideshow": self.slideshow,
            "progress": self.progress,
        })
    }
}

/// What the title block was asked to do this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeadOut {
    pub crumb: Option<usize>,
    pub scope: Option<Scope>,
    pub share: bool,
    pub slideshow: bool,
    /// Slideshow was on the row this frame; false when the row had no room for it (it then lives
    /// in the app's ⋮ menu, mockup frame 06) or the header has none.
    pub slideshow_shown: bool,
}

/// The wordings of the background-work line from longest to shortest: full, without ", about 3 h",
/// without " left".
pub fn progress_variants(full: &str) -> Vec<String> {
    let mut v = vec![full.to_string()];
    if let Some(i) = full.find(", about") {
        v.push(full[..i].to_string());
    }
    let last = v.last().cloned().unwrap_or_default();
    if let Some(t) = last.strip_suffix(" left") {
        v.push(t.to_string());
    }
    v
}

/// The least the count line keeps before Slideshow gives up its place on the row.
const COUNT_KEEP: f32 = 120.0;

/// Crumbs (link colour), the 20 px title, then one wrapping row: the "This folder | Include
/// subfolders" switch, the count line, the access chip and Share (with its word, 640 included).
/// Under Share, the reason it is greyed; under the chip row, a notice strip (view-only folders).
/// Targets `<p>:head:title`, `<p>:head:chip`, `<p>:scope:count`, `<p>:scope:this|all`, `<p>:share`,
/// `<p>:share:why`, `<p>:head:note`, `<p>:slideshow`.
pub fn head_ui(ui: &mut Ui, p: &str, head: Head<'_>) -> HeadOut {
    let mut out = HeadOut::default();
    let w = ui.ctx().content_rect().width();
    if !head.crumbs.is_empty() {
        out.crumb = crumbs_ui(ui, p, head.crumbs, if w < DRAWER_BELOW { 3 } else { 5 });
    }
    let t = if head.page {
        house::page_title_row(ui, p, head.title, |_| {})
    } else {
        ui.add(egui::Label::new(RichText::new(head.title).size(starbase_design::current::text::FOLDER_TITLE).color(theme::text())).truncate())
    };
    house::target(ui.ctx(), &format!("{p}:head:title"), t.rect);
    // One row in the mockup's order (card 170 full mockup): the switch, the count line, the
    // access chip, Share with its word (mockup frames 3, 4 and 9: 1280, 960 and 640 alike). The
    // reason Share is greyed goes under the row. The row never wraps: the count line gets only
    // the room the chip and Share leave (measured last frame) and is cut with "…" (full text on
    // hover), so the chip stays on one line and Share stays inside the files area.
    ui.add_space(house::XS);
    let reserve_id = egui::Id::unique((p, "head_row_reserve"));
    let show_w_id = egui::Id::unique((p, "head_row_slideshow_w"));
    // Measured last frame: the chip and Share (`reserve`), and Slideshow on its own.
    let reserve = ui.ctx().data(|d| d.get_temp::<f32>(reserve_id)).unwrap_or(200.0);
    let show_w = ui.ctx().data(|d| d.get_temp::<f32>(show_w_id)).unwrap_or(130.0);
    let body = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if let Some((mut scope, enabled)) = head.switch() {
            let changed = ui
                .scope(|ui| {
                    let changed = scope_ui(ui, p, &mut scope, enabled);
                    if !head.subfolders {
                        let r = ui.min_rect();
                        ui.interact(r, ui.scope_id().with("no_sub"), Sense::hover()).on_hover_text("This folder has no subfolders");
                    }
                    changed
                })
                .inner;
            if changed {
                out.scope = Some(scope);
            }
        }
        // Slideshow stays on the row only while the count line keeps COUNT_KEEP and everything
        // stays inside the files area; else it moves to the ⋮ menu (decided by measured width, not
        // a window breakpoint). Share always keeps its word.
        let count_text = head.count_text();
        let keep = if count_text.is_some() { COUNT_KEEP } else { 0.0 };
        let show_here = head.slideshow.is_some() && ui.available_width() - reserve - show_w >= keep;
        let reserve = if show_here { reserve + show_w } else { reserve };
        if let Some(c) = count_text.as_ref() {
            let room = (ui.available_width() - reserve).max(40.0);
            let r = ui
                .scope(|ui| {
                    ui.set_max_width(room);
                    ui.add(egui::Label::new(RichText::new(c).size(starbase_design::current::text::CHIP).color(theme::text_dim())).truncate())
                })
                .inner;
            house::target(ui.ctx(), &format!("{p}:scope:count"), r.rect);
        }
        if let Some(text) = head.progress.as_ref() {
            // Dim chip-size words, not a button; the variant that fits the measured room, never
            // pushing Slideshow off the row (card 194).
            let room = (ui.available_width() - reserve - 16.0).max(0.0);
            let font = egui::TextStyle::Body.resolve(ui.style());
            let font = egui::FontId::new(starbase_design::current::text::CHIP, font.family);
            let width = |t: &str| ui.painter().layout_no_wrap(t.to_string(), font.clone(), theme::text_dim()).size().x;
            let shown = progress_variants(text).into_iter().find(|v| width(v) <= room);
            if let Some(v) = shown {
                let r = ui.add(
                    egui::Label::new(RichText::new(v).size(starbase_design::current::text::CHIP).color(theme::text_dim()))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
                house::target(ui.ctx(), &format!("{p}:scope:progress"), r.rect);
            }
        }
        let rest_from = ui.cursor().min.x;
        let chip = head.access.map(|a| (a.icon(), a.chip_word()));
        match (head.share, chip) {
            // One two-part pill, Share first: [Share | Shared with 1] (card 232); either half
            // opens the share window.
            (Some(enabled), Some((icon, word))) => {
                let (s, a) = house::share_pill(ui, &format!("{p}:share"), &format!("{p}:head:chip"), icon, &word, enabled);
                out.share = s.clicked() || a.clicked();
            }
            (Some(enabled), None) => {
                let r = ui.add_enabled(enabled, house::secondary("Share").icon(crate::icons::icon("share")));
                house::target(ui.ctx(), &format!("{p}:share"), r.rect);
                out.share = r.clicked();
            }
            (None, Some((icon, word))) => {
                let r = starbase_design::ui::status_chip(ui, theme::look(), crate::icons::icon(icon), &word);
                house::target(ui.ctx(), &format!("{p}:head:chip"), r.rect);
            }
            (None, None) => {}
        }
        let used = (ui.min_rect().max.x - rest_from).max(0.0) + ui.spacing().item_spacing.x;
        ui.ctx().data_mut(|d| d.insert_temp(reserve_id, used));
        if let Some(enabled) = head.slideshow.filter(|_| show_here) {
            let r = ui.add_enabled(enabled, house::plain("Slideshow").icon(crate::icons::icon("play_arrow")));
            house::target(ui.ctx(), &format!("{p}:slideshow"), r.rect);
            out.slideshow = r.clicked();
            out.slideshow_shown = true;
            let w = r.rect.width() + ui.spacing().item_spacing.x;
            ui.ctx().data_mut(|d| d.insert_temp(show_w_id, w));
        }
    };
    // One fixed-height row, every part centred on it: a plain `horizontal` centres the count line
    // in a shorter row than the 36 px buttons, leaving it ~7 px above Slideshow (card 181 F5).
    let row_h = ui.spacing().interact_size.y.max(starbase_design::current::size::BUTTON_HEIGHT);
    ui.allocate_ui_with_layout(vec2(ui.available_width(), row_h), egui::Layout::left_to_right(egui::Align::Center), body);
    if let Some(note) = &head.note {
        ui.add_space(house::S);
        let r = starbase_design::ui::notice_strip(ui, theme::look(), crate::icons::icon("visibility"), note);
        house::target(ui.ctx(), &format!("{p}:head:note"), r.rect);
    }
    if let Some(why) = head.reason {
        // A view-only folder: "Share is off: …" on its own line under the notice strip (mockup
        // viewer). Otherwise (a folder that can't be reached) under the one row.
        let r = if head.note.is_some() {
            ui.add_space(house::S);
            ui.label(RichText::new(format!("Share is off: {}.", why.to_lowercase())).size(house::NOTE).color(theme::text_dim()))
        } else {
            ui.label(RichText::new(why).size(house::NOTE).color(theme::text_dim()))
        };
        house::target(ui.ctx(), &format!("{p}:share:why"), r.rect);
    }
    out
}

/// The path line; returns the index of a clicked part. Targets `<p>:crumb:<n>`, `<p>:crumb:more`.
pub fn crumbs_ui(ui: &mut Ui, p: &str, parts: &[String], max: usize) -> Option<usize> {
    let mut hit = None;
    ui.horizontal_wrapped(|ui| {
        for (k, c) in crumbs(parts.len(), max).into_iter().enumerate() {
            if k > 0 {
                ui.label(RichText::new("›").color(theme::text_dim()));
            }
            match c {
                Crumb::Part(i) => {
                    let r = ui.add(house::link(&parts[i]));
                    house::target(ui.ctx(), &format!("{p}:crumb:{i}"), r.rect);
                    if r.clicked() {
                        hit = Some(i);
                    }
                }
                Crumb::More(hidden) => {
                    let r = ui.add(starbase_design::ui::Dropdown::quiet(crate::theme::look(), "…").name("More folders"));
                    house::target(ui.ctx(), &format!("{p}:crumb:more"), r.rect);
                    egui::Popup::menu(&r).show(|ui| {
                        house::menu(ui, 220.0);
                        for i in hidden {
                            if house::menu_row(ui, Some("folder"), &parts[i], "", true) {
                                hit = Some(i);
                            }
                        }
                    });
                }
            }
        }
    });
    hit
}

#[cfg(test)]
mod tests {
    /// kittest (card 170 mockup frames 4 and 9): at 960 and 640 the folder header keeps the chip
    /// and Share (with its word) on the switch's row; the count line is cut instead.
    fn header_row(window: f32, content: f32) -> (serde_json::Value, serde_json::Value) {
        header_row_with(window, content, None)
    }

    /// `slideshow`: the Photos header (Share, then "▶ Slideshow"; mockup frames 00 and 04).
    fn header_row_with(window: f32, content: f32, slideshow: Option<bool>) -> (serde_json::Value, serde_json::Value) {
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(window, 300.0)).build_ui(|ui| {
            ui.ctx().set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
            let rect = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(content, 280.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                super::head_ui(
                    ui,
                    "drive",
                    super::Head {
                        crumbs: &[],
                        title: "My files",
                        page: false,
                        access: Some(super::Access::OnlyYou),
                        count: Some("10 items in this folder · 156 with subfolders".into()),
                        scope: Some((super::Scope::ThisFolder, true)),
                        subfolders: true,
                        share: Some(true),
                        slideshow,
                        progress: None,
                        empty: false,
                        reason: None,
                        note: None,
                    },
                );
            });
        });
        h.run();
        h.run();
        h.run();
        (crate::house::targets(&h.ctx), crate::house::target_sizes(&h.ctx))
    }

    /// Card 181 F5: All photos' row (count line + Slideshow, no switch/chip/Share): the count
    /// line's centre is level with Slideshow's, within 1 px, at 1280 and 960.
    #[test]
    fn kittest_card181_count_level_with_slideshow() {
        for (window, content) in [(1280.0, 960.0), (960.0, 640.0)] {
            let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(window, 300.0)).build_ui(|ui| {
                ui.ctx().set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                let rect = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(content, 280.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                    super::head_ui(
                        ui,
                        "photos",
                        super::Head {
                            crumbs: &[],
                            title: "All photos",
                            page: false,
                            access: None,
                            count: Some("3 pictures".into()),
                            scope: None,
                            subfolders: false,
                            share: None,
                            slideshow: Some(true),
                            progress: None,
                            empty: false,
                            reason: None,
                            note: None,
                        },
                    );
                });
            });
            h.run();
            h.run();
            h.run();
            let c = crate::house::targets(&h.ctx);
            let y = |k: &str| c[k][1].as_f64().unwrap_or_else(|| panic!("no {k}: {c}"));
            assert!((y("photos:scope:count") - y("photos:slideshow")).abs() <= 1.0, "at {window}: count not level with Slideshow: {c}");
        }
    }

    /// Card 194: the background-work line sits level with the count, is dim text (no button), and
    /// at every width Slideshow stays on the row: the line shortens, Slideshow never moves.
    #[test]
    fn kittest_card194_progress_line_keeps_slideshow() {
        let full = "Finding faces: 3,085 left, about 3 h";
        assert_eq!(super::progress_variants(full), vec![full.to_string(), "Finding faces: 3,085 left".into(), "Finding faces: 3,085".into()]);
        for (window, content) in [(1280.0, 960.0), (960.0, 640.0)] {
            let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(window, 300.0)).build_ui(|ui| {
                ui.ctx().set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                let rect = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(content, 280.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                    super::head_ui(
                        ui,
                        "photos",
                        super::Head {
                            crumbs: &[],
                            title: "All photos",
                            page: false,
                            access: None,
                            count: Some("16 pictures".into()),
                            scope: None,
                            subfolders: false,
                            share: None,
                            slideshow: Some(true),
                            progress: Some(full.into()),
                            empty: false,
                            reason: None,
                            note: None,
                        },
                    );
                });
            });
            h.run();
            h.run();
            h.run();
            let c = crate::house::targets(&h.ctx);
            let y = |k: &str| c[k][1].as_f64().unwrap_or_else(|| panic!("no {k}: {c}"));
            assert!((y("photos:scope:progress") - y("photos:slideshow")).abs() <= 1.0, "at {window}: progress not level: {c}");
            assert!(
                c["photos:scope:progress"][0].as_f64().unwrap_or(1e9) < c["photos:slideshow"][0].as_f64().unwrap_or(0.0),
                "at {window}: progress right of Slideshow: {c}"
            );
        }
    }

    /// Card 201: All photos' title is a page title, drawn by the same `house::page_title_row` as
    /// People, Places and Duplicates: same left edge, same top, same text height (it was 20 px
    /// and sat 7 px higher), at 1280 and 960. A folder's title keeps its 20 px.
    #[test]
    fn kittest_card201_all_photos_title_is_the_page_title() {
        let head = |page: bool, title: &'static str| Head {
            crumbs: &[],
            title,
            page,
            access: None,
            count: Some("3 pictures".into()),
            scope: None,
            subfolders: false,
            share: None,
            slideshow: Some(true),
            progress: None,
            empty: false,
            reason: None,
            note: None,
        };
        for (window, content) in [(1280.0, 960.0), (960.0, 640.0)] {
            let draw = |which: u8| {
                let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(window, 300.0)).build_ui(move |ui| {
                    ui.ctx().set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                    let rect = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(content, 280.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| match which {
                        0 => {
                            super::head_ui(ui, "photos", head(true, "All photos"));
                        }
                        1 => {
                            crate::house::page_title_row(ui, "people", "People", |_| {});
                        }
                        _ => {
                            super::head_ui(ui, "photos", head(false, "Cornwall"));
                        }
                    });
                });
                h.run();
                h.run();
                (crate::house::targets(&h.ctx), crate::house::target_sizes(&h.ctx))
            };
            let (lc, ls) = draw(0);
            let (pc, ps) = draw(1);
            let (fc, fs) = draw(2);
            let edge = |c: &serde_json::Value, s: &serde_json::Value, k: &str, i: usize| {
                c[k][i].as_f64().unwrap_or_else(|| panic!("no {k}: {c}")) - s[k][i].as_f64().unwrap() / 2.0
            };
            let (lib, ppl) = ("photos:head:title", "people:title");
            assert!(lc["photos:page-title"].is_array(), "All photos has no photos:page-title at {window}: {lc}");
            assert!((edge(&lc, &ls, lib, 0) - edge(&pc, &ps, ppl, 0)).abs() < 0.5, "left edge differs at {window}: {lc} {pc}");
            assert!((edge(&lc, &ls, lib, 1) - edge(&pc, &ps, ppl, 1)).abs() < 0.5, "top differs at {window}: {lc} {pc}");
            assert!((ls[lib][1].as_f64().unwrap() - ps[ppl][1].as_f64().unwrap()).abs() < 0.5, "text height differs at {window}: {ls} {ps}");
            // A folder's title stays the smaller folder title.
            assert!(fs[lib][1].as_f64().unwrap() < ps[ppl][1].as_f64().unwrap(), "folder title grew at {window}: {fs}");
        }
    }

    #[test]
    fn kittest_card170_share_on_the_header_row_at_960() {
        // 960 window: the files area is about 960 - side menu (~260) - margins = ~640 (the switch alone is ~270).
        let (c, s) = header_row(960.0, 640.0);
        let y = |k: &str| c[k][1].as_f64().unwrap();
        let right = |k: &str| c[k][0].as_f64().unwrap() + s[k][0].as_f64().unwrap() / 2.0;
        assert!((y("drive:share") - y("drive:head:chip")).abs() < 4.0, "Share wrapped: {c}");
        assert!((y("drive:share") - y("drive:scope:count")).abs() < 4.0, "Share not on the count row: {c}");
        // The area starts at the panel margin (the title's left edge).
        let left = c["drive:head:title"][0].as_f64().unwrap() - s["drive:head:title"][0].as_f64().unwrap() / 2.0;
        assert!(right("drive:share") <= left + 640.5, "Share past the files area: {c} {s}");
    }

    #[test]
    fn kittest_card170_header_row_fits_at_640() {
        // 640 window, menu folded: the files area is 640 - 2 x 24 margins = 592.
        let (c, s) = header_row(640.0, 592.0);
        let y = |k: &str| c[k][1].as_f64().unwrap();
        let right = |k: &str| c[k][0].as_f64().unwrap() + s[k][0].as_f64().unwrap() / 2.0;
        assert!((y("drive:share") - y("drive:head:chip")).abs() < 4.0, "Share wrapped at 640: {c}");
        assert!((y("drive:share") - y("drive:scope:count")).abs() < 4.0, "Share not on the count row at 640: {c}");
        // The chip is one line: no taller than Share.
        assert!(s["drive:head:chip"][1].as_f64().unwrap() <= s["drive:share"][1].as_f64().unwrap() + 0.5, "chip wrapped at 640: {s}");
        // Share keeps its word (mockup frame 4): wider than a round icon.
        assert!(s["drive:share"][0].as_f64().unwrap() > 60.0, "Share lost its word at 640: {s}");
        let left = c["drive:head:title"][0].as_f64().unwrap() - s["drive:head:title"][0].as_f64().unwrap() / 2.0;
        assert!(right("drive:share") <= left + 592.5, "Share past the files area at 640: {c} {s}");
    }

    /// Photos (mockup frames 00, 04 and 06): "▶ Slideshow" right after Share on the same row with
    /// its word when the row has room (1280); where it has not (960, 640) it leaves the row for the
    /// ⋮ menu instead of running past the files area. Share keeps its word at every width.
    #[test]
    fn kittest_card170_slideshow_beside_share() {
        for (window, content, must_show) in [(1280.0, 900.0, true), (960.0, 640.0, false), (640.0, 592.0, false)] {
            let (c, s) = header_row_with(window, content, Some(true));
            let y = |k: &str| c[k][1].as_f64().unwrap();
            let x = |k: &str| c[k][0].as_f64().unwrap();
            let right = |k: &str| x(k) + s[k][0].as_f64().unwrap() / 2.0;
            let left = c["drive:head:title"][0].as_f64().unwrap() - s["drive:head:title"][0].as_f64().unwrap() / 2.0;
            assert!(s["drive:share"][0].as_f64().unwrap() > 60.0, "Share lost its word at {window}: {s}");
            assert!(right("drive:share") <= left + f64::from(content) + 0.5, "Share past the files area at {window}: {c} {s}");
            let shown = c.get("drive:slideshow").is_some_and(|v| !v.is_null());
            assert_eq!(shown, must_show, "Slideshow on the row at {window}: {c}");
            if shown {
                assert!((y("drive:slideshow") - y("drive:share")).abs() < 4.0, "Slideshow not beside Share at {window}: {c}");
                assert!(x("drive:slideshow") > x("drive:share"), "Slideshow before Share at {window}: {c}");
                assert!(s["drive:slideshow"][0].as_f64().unwrap() > 80.0, "Slideshow lost its word at {window}: {s}");
                assert!(right("drive:slideshow") <= left + f64::from(content) + 0.5, "Slideshow past the files area at {window}: {c} {s}");
            }
        }
    }

    #[test]
    fn head_snapshot_names_the_slideshow() {
        let h = |slideshow| Head {
            crumbs: &[],
            title: "Cornwall",
            page: false,
            access: Some(Access::OnlyYou),
            count: Some("96 pictures · no subfolders".into()),
            scope: Some((Scope::ThisFolder, true)),
            subfolders: false,
            share: Some(true),
            slideshow,
            progress: None,
            empty: false,
            reason: None,
            note: None,
        };
        assert_eq!(h(Some(true)).snapshot()["slideshow"], serde_json::json!(true));
        assert_eq!(h(None).snapshot()["slideshow"], serde_json::Value::Null);
        assert_eq!(h(None).snapshot()["switch"]["enabled"], serde_json::json!(false));
    }

    #[test]
    fn kittest_card170_share_on_the_header_row_wide() {
        let (c, _) = header_row(1280.0, 900.0);
        let y = |k: &str| c[k][1].as_f64().unwrap();
        assert!((y("drive:share") - y("drive:scope:count")).abs() < 4.0, "Share wrapped at 1280: {c}");
    }
    use super::*;

    fn node(id: &str, parent: Option<&str>, kind: Kind, kids: bool) -> Node {
        Node {
            id: id.into(),
            parent: parent.map(Into::into),
            name: id.rsplit('/').next().unwrap().into(),
            kind,
            count: Some(1),
            has_children: kids,
            ..Default::default()
        }
    }

    fn sample() -> Tree {
        Tree {
            nodes: vec![
                node("me/Holidays", None, Kind::MyFiles, true),
                node("me/Holidays/Cornwall", Some("me/Holidays"), Kind::MyFiles, false),
                node("me/Tax", None, Kind::MyFiles, false),
                node("nas/Team", None, Kind::Added, true),
                node("nas/Team/Raw", Some("nas/Team"), Kind::Added, false),
            ],
            ..Default::default()
        }
    }

    /// kittest: a long folder name stays on one row (ends in "…", full name on hover); a short one is not cut.
    #[test]
    fn kittest_long_name_one_line() {
        let long = "A very long folder name that would wrap onto three lines in the tree";
        let mut t = sample();
        t.nodes[2].name = long.into();
        let mut h =
            egui_kittest::Harness::builder().with_size(egui::vec2(260.0, 400.0)).build_ui_state(|ui, t: &mut Tree| _ = tree_ui(ui, "t", t), t);
        h.run();
        let sizes = house::target_sizes(&h.ctx);
        assert!(sizes.get("t:tree:cut:me/Tax").is_some(), "long name not cut: {sizes}");
        assert!(sizes.get("t:tree:cut:me/Holidays").is_none(), "short name cut");
        let row_h = sizes["t:tree:row:me/Tax"][1].as_f64().unwrap() as f32;
        assert_eq!(row_h, ROW_H);
        // Rows sit ROW_H apart, no gap between them (mockup: 34 px rows, live had 38).
        let t = house::targets(&h.ctx);
        let mut ys: Vec<f32> =
            t.as_object().unwrap().iter().filter(|(k, _)| k.starts_with("t:tree:row:")).map(|(_, v)| v[1].as_f64().unwrap() as f32).collect();
        ys.sort_by(f32::total_cmp);
        assert!(ys.len() >= 2 && ys.windows(2).all(|w| (w[1] - w[0] - ROW_H).abs() < 0.5 || w[1] - w[0] > ROW_H + 5.0), "{ys:?}");
        assert!(ys.windows(2).any(|w| (w[1] - w[0] - ROW_H).abs() < 0.5), "{ys:?}");
        // The cut name is one line, no taller than the row.
        let g = name_galley(&h.ctx.layer_painter(egui::LayerId::background()), long, 120.0);
        assert!(g.elided && g.rows.len() == 1 && g.size().y <= ROW_H, "{:?}", g.size());
    }

    fn rows(t: &Tree) -> Vec<String> {
        t.row_ids()
    }

    #[test]
    fn tops_in_kind_order_closed() {
        let t = sample();
        assert_eq!(rows(&t), ["me/Holidays", "me/Tax", "nas/Team"]);
        assert!(!t.lines().contains(&Line::Gap));
    }

    /// D1: My files, added folders in the given (Settings) order, shared with me, a gap, then
    /// Everyone's files; the family member has no Everyone's files and so no gap.
    #[test]
    fn menu_order_and_notes() {
        let mut t = menu_tree();
        assert_eq!(rows(&t), ["m:", "x:Zeta", "x:Alpha", "s:sam/Holiday", "e:"]);
        let l = t.lines();
        assert_eq!(l[4], Line::Gap, "{l:?}");
        assert_eq!(t.snapshot()["notes"], serde_json::json!(["", "Shared with 2", "", "From Sam · Can view", "All accounts"]));
        t.nodes.retain(|n| n.kind != Kind::Everyone);
        assert!(!t.lines().contains(&Line::Gap));
    }

    #[test]
    fn unreachable_row_says_so_without_count() {
        let mut t = menu_tree();
        t.nodes[2].load = Load::Failed;
        assert_eq!(t.note(&t.nodes[2]).as_deref(), Some(UNREACHABLE));
        assert_eq!(t.snapshot()["unreachable"], serde_json::json!(["x:Zeta"]));
    }

    /// The card 170 F-frames' menu: My files, two added (Settings order: Zeta before Alpha),
    /// one shared with me (view only), Everyone's files.
    fn menu_tree() -> Tree {
        let n = |id: &str, name: &str, kind: Kind| Node { id: id.into(), name: name.into(), kind, count: Some(3), ..Default::default() };
        Tree {
            nodes: vec![
                n("e:", "Everyone's files", Kind::Everyone),
                n("m:", "My files", Kind::MyFiles),
                Node { access: Access::Shared(2), ..n("x:Zeta", "Zeta", Kind::Added) },
                n("x:Alpha", "Alpha", Kind::Added),
                Node { owner: Some("Sam".into()), access: Access::CanView, ..n("s:sam/Holiday", "Holiday", Kind::Shared) },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn expand_lists_children_and_asks() {
        let mut t = sample();
        assert_eq!(t.toggle("me/Holidays"), Some(Event::Expand("me/Holidays".into())));
        assert_eq!(rows(&t), ["me/Holidays", "me/Holidays/Cornwall", "me/Tax", "nas/Team"]);
        assert_eq!(t.toggle("me/Holidays"), None);
        assert_eq!(rows(&t).len(), 3);
    }

    #[test]
    fn failed_row_closed_empty_row_no_arrow() {
        let mut t = sample();
        t.expanded.insert("nas/Team".into());
        t.nodes[3].load = Load::Failed;
        let l = t.lines();
        assert!(l.contains(&Line::Row { id: "nas/Team".into(), depth: 0, arrow: Arrow::None }));
        assert!(!rows(&t).contains(&"nas/Team/Raw".to_string()));
        assert!(l.contains(&Line::Row { id: "me/Tax".into(), depth: 0, arrow: Arrow::None }));
    }

    #[test]
    fn depth_keeps_counting_indent_caps() {
        let mut t = Tree::default();
        let mut parent: Option<String> = None;
        for i in 0..9 {
            let id = format!("d{i}");
            t.nodes.push(node(&id, parent.as_deref(), Kind::MyFiles, i < 8));
            t.expanded.insert(id.clone());
            parent = Some(id);
        }
        let last = t.lines().into_iter().rev().find_map(|l| if let Line::Row { depth, .. } = l { Some(depth) } else { None });
        assert_eq!(last, Some(8));
        assert_eq!(8usize.min(MAX_INDENT), 6);
    }

    #[test]
    fn find_keeps_ancestors_and_says_no_match() {
        let mut t = sample();
        t.find = "corn".into();
        assert_eq!(rows(&t), ["me/Holidays", "me/Holidays/Cornwall"]);
        t.find = "zzz".into();
        assert_eq!(t.lines(), vec![Line::NoMatch]);
        assert_eq!(t.snapshot()["no_match"], true);
    }

    #[test]
    fn keys_follow_aria_tree() {
        let mut t = sample();
        t.key(Key::Down);
        assert_eq!(t.focus.as_deref(), Some("me/Holidays"));
        assert_eq!(t.key(Key::Right), Some(Event::Expand("me/Holidays".into())));
        t.key(Key::Right);
        assert_eq!(t.focus.as_deref(), Some("me/Holidays/Cornwall"));
        t.key(Key::Left);
        assert_eq!(t.focus.as_deref(), Some("me/Holidays"));
        t.key(Key::Left);
        assert!(!t.expanded.contains("me/Holidays"));
        t.key(Key::End);
        assert_eq!(t.focus.as_deref(), Some("nas/Team"));
        t.key(Key::Home);
        t.key(Key::Char('T'));
        assert_eq!(t.focus.as_deref(), Some("me/Tax"));
        assert_eq!(t.key(Key::Enter), Some(Event::Open("me/Tax".into())));
        assert_eq!(t.selected.as_deref(), Some("me/Tax"));
    }

    /// Mockup gate row 09: at the My files root, and with any own folder open, My files is
    /// open, its folders listed, the added and shared rows after them; never closed by default.
    #[test]
    fn my_files_open_at_root_and_under_it() {
        let mine = |t: &Tree| rows(t);
        let menu_tree = || {
            let mut t = menu_tree();
            t.nodes.iter_mut().find(|n| n.id == "m:").unwrap().has_children = true;
            for name in ["Holidays", "Tax"] {
                t.nodes.push(Node { parent: Some("m:".into()), ..node(&format!("m:{name}"), None, Kind::MyFiles, false) });
            }
            t
        };
        let mut t = menu_tree();
        assert_eq!(rows(&t)[0], "m:");
        t.reveal("m:");
        let r = mine(&t);
        assert!(t.expanded.contains("m:"), "{r:?}");
        let first_other = r.iter().position(|id| !id.starts_with("m:")).unwrap();
        assert!(first_other > 1, "My files lists its folders first: {r:?}");
        assert!(r[first_other..].iter().all(|id| !id.starts_with("m:")), "shared rows after My files' folders: {r:?}");
        // An own folder opened: My files open too.
        let mut t = menu_tree();
        let own = t.nodes.iter().find(|n| n.parent.as_deref() == Some("m:")).unwrap().id.clone();
        t.reveal(&own);
        assert!(t.expanded.contains("m:"));
        // Asked before the listing came: done once the row is known.
        let mut t = menu_tree();
        let nodes = std::mem::take(&mut t.nodes);
        t.reveal("m:");
        assert!(t.expanded.is_empty());
        t.nodes = nodes;
        t.apply_reveal();
        assert!(t.expanded.contains("m:"));
        // An added folder (not My files) opened at its own top stays as it was.
        let mut t = menu_tree();
        let added = t.nodes.iter().find(|n| n.parent.is_none() && n.kind == Kind::Added).unwrap().id.clone();
        t.reveal(&added);
        assert!(!t.expanded.contains("m:") && !t.expanded.contains(&added));
    }

    /// 40 own folders under My files, a list 300 px high (the tree scrolls).
    fn tall_tree() -> Tree {
        let mut nodes = vec![node("m:", None, Kind::MyFiles, true)];
        for i in 0..40 {
            nodes.push(node(&format!("m:/F{i:02}"), Some("m:"), Kind::MyFiles, false));
        }
        Tree { nodes, ..Default::default() }
    }

    fn rect_of(h: &egui_kittest::Harness<'_, Tree>, key: &str) -> egui::Rect {
        let (c, z) = (&house::targets(&h.ctx)[key], &house::target_sizes(&h.ctx)[key]);
        let f = |v: &serde_json::Value, i: usize| v[i].as_f64().unwrap_or_else(|| panic!("no target {key}")) as f32;
        egui::Rect::from_center_size(egui::pos2(f(c, 0), f(c, 1)), egui::vec2(f(z, 0), f(z, 1)))
    }

    fn tall_harness(t: Tree) -> egui_kittest::Harness<'static, Tree> {
        egui_kittest::Harness::builder()
            .with_size(egui::vec2(260.0, 400.0))
            // The scroll to the open row is animated over a few frames.
            .with_max_steps(30)
            .build_ui_state(|ui, t: &mut Tree| _ = tree_list_ui(ui, "t", t, 300.0), t)
    }

    /// Mockup gate rows 02/03: the open folder's row is scrolled to only when out of sight,
    /// by the least amount, fully visible (not under "More folders below"); a folder already
    /// in sight leaves the tree at the top, My files the first row.
    #[test]
    fn kittest_scrolls_only_to_bring_open_row_into_sight() {
        // In sight: no scroll, My files stays first at the top.
        let mut t = tall_tree();
        t.reveal("m:/F02");
        t.selected = Some("m:/F02".into());
        let mut h = tall_harness(t);
        h.run();
        let list = rect_of(&h, "t:menu:folders");
        let top = rect_of(&h, "t:tree:row:m:");
        assert!((top.top() - list.top()).abs() < 1.0, "My files first at the top: {top:?} in {list:?}");
        assert_eq!(h.state().scrolled_for.as_deref(), Some("m:/F02"));
        // Far below: scrolled until the row is wholly inside the list, its bottom at the
        // list's bottom (the least scroll), and the list is not scrolled further.
        let mut t = tall_tree();
        t.reveal("m:/F30");
        t.selected = Some("m:/F30".into());
        let mut h = tall_harness(t);
        h.run();
        let list = rect_of(&h, "t:menu:folders");
        let row = rect_of(&h, "t:tree:row:m:/F30");
        assert!(list.contains_rect(row), "row fully in sight: {row:?} in {list:?}");
        assert!((row.bottom() - list.bottom()).abs() < ROW_H, "least scroll: {row:?} in {list:?}");
        assert!(h.state().more_below, "rows below the open one stay hidden");
        assert_eq!(h.state().scrolled_for.as_deref(), Some("m:/F30"));
        // Done once: the wheel (or anything else) is not fought afterwards.
        let before = row;
        h.run();
        assert_eq!(rect_of(&h, "t:tree:row:m:/F30"), before);
    }

    /// Card 228: once a side-menu folder was clicked (the tree keeps a keyboard focus row), Enter
    /// and the arrows typed in a box drawn after the tree (Drive's rename box for a new folder)
    /// belong to that box: Enter saves the name and does not open the tree's folder.
    #[test]
    fn kittest_keys_typed_in_a_text_box_are_not_taken_by_the_tree() {
        struct St {
            t: Tree,
            name: String,
            first: bool,
            saved: Option<String>,
            opened: bool,
        }
        let mut t = tall_tree();
        t.focus = Some("m:/F02".into());
        let st = St { t, name: String::new(), first: true, saved: None, opened: false };
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(260.0, 400.0)).with_accessibility_check(false).build_ui_state(
            |ui, s: &mut St| {
                s.opened |= tree_list_ui(ui, "t", &mut s.t, 300.0).is_some();
                let r = ui.add(house::field(&mut s.name, house::BODY));
                if s.first {
                    r.request_focus();
                    s.first = false;
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    s.saved = Some(s.name.clone());
                }
            },
            st,
        );
        h.run();
        h.event(egui::Event::Text("Tax".into()));
        h.run();
        h.key_press(egui::Key::ArrowLeft);
        h.run();
        h.event(egui::Event::Text("e".into()));
        h.run();
        assert_eq!(h.state().name, "Taex", "the arrow moved the box's cursor");
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(h.state().saved.as_deref(), Some("Taex"), "Enter saved the name");
        assert!(!h.state().opened, "the tree did not open its folder on that Enter");
        assert_eq!(h.state().t.focus.as_deref(), Some("m:/F02"), "the tree's focus row did not move");
    }

    /// Card 327: a folder clicked in the side menu gives the tree its keyboard focus row (the
    /// arrows walk the tree), but a click anywhere else (a photo's tile, which opens the viewer)
    /// moves the keys on: Left/Right then reach the page (the viewer steps), not the tree.
    #[test]
    fn kittest_card327_a_click_outside_the_tree_gives_the_arrows_back() {
        struct St {
            t: Tree,
            page_rights: u32,
        }
        let page = egui::Rect::from_min_size(egui::pos2(320.0, 20.0), egui::vec2(280.0, 300.0));
        let mut t = tall_tree();
        t.expanded.insert("m:".into());
        let st = St { t, page_rights: 0 };
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(640.0, 400.0)).with_accessibility_check(false).build_ui_state(
            move |ui, s: &mut St| {
                let left = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(260.0, 380.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| _ = tree_list_ui(ui, "t", &mut s.t, 300.0));
                // The page beside the menu (the photo grid, then the viewer), drawn after the tree as Home does.
                _ = ui.interact(page, egui::Id::new("page"), egui::Sense::click());
                if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                    s.page_rights += 1;
                }
            },
            st,
        );
        h.run();
        let click = |h: &mut egui_kittest::Harness<'_, St>, at: egui::Pos2| {
            h.event(egui::Event::PointerMoved(at));
            h.run();
            for pressed in [true, false] {
                h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
                h.run();
            }
        };
        let c = &house::targets(&h.ctx)["t:tree:row:m:/F02"];
        let row = egui::pos2(c[0].as_f64().expect("x") as f32, c[1].as_f64().expect("y") as f32);
        click(&mut h, row);
        assert_eq!(h.state().t.focus.as_deref(), Some("m:/F02"), "the click gave the tree its focus row");
        h.key_press(egui::Key::ArrowDown);
        h.run();
        assert_eq!(h.state().t.focus.as_deref(), Some("m:/F03"), "the arrows still walk the tree after a click on it");
        click(&mut h, page.center());
        h.key_press(egui::Key::ArrowRight);
        h.run();
        assert_eq!(h.state().page_rights, 1, "Right reached the page clicked last, not the tree");
        assert_eq!(h.state().t.focus, None, "the tree let go of its focus row");
    }

    #[test]
    fn reveal_opens_parents() {
        let mut t = sample();
        t.reveal("me/Holidays/Cornwall");
        assert!(rows(&t).contains(&"me/Holidays/Cornwall".to_string()));
    }

    #[test]
    fn count_line_chosen_side_first() {
        let it = ("item", "items");
        let pics = ("picture", "pictures");
        assert_eq!(count_line(Scope::ThisFolder, 6, Some(214), true, it, Who::Me), "6 items in this folder · 214 with subfolders");
        assert_eq!(count_line(Scope::WithSubfolders, 6, Some(214), true, it, Who::Me), "214 items with subfolders · 6 in this folder");
        assert_eq!(count_line(Scope::WithSubfolders, 224, Some(11686), true, pics, Who::Me), "11,686 pictures with subfolders · 224 in this folder");
        // No subfolders: one number, whichever side is chosen.
        // No subfolders at all: the mockup's words, the same in Drive and Photos (frames 00, 02).
        assert_eq!(count_line(Scope::ThisFolder, 42, Some(42), false, it, Who::Me), "42 items · no subfolders");
        assert_eq!(count_line(Scope::WithSubfolders, 96, Some(96), false, pics, Who::Me), "96 pictures · no subfolders");
        assert_eq!(count_line(Scope::ThisFolder, 1, Some(1), false, pics, Who::Me), "1 picture · no subfolders");
        assert_eq!(count_line(Scope::ThisFolder, 12, Some(12), true, it, Who::Me), "12 items");
        assert_eq!(count_line(Scope::WithSubfolders, 1, Some(1), true, pics, Who::Me), "1 picture");
        // Still counting the subfolders.
        assert_eq!(count_line(Scope::WithSubfolders, 224, None, true, pics, Who::Me), "224 in this folder · counting subfolders…");
        // View-only: the chosen side's number and the owner; a removed owner is never blank.
        assert_eq!(count_line(Scope::ThisFolder, 388, Some(388), true, it, Who::Owner(Some("Sam"))), "388 items · owner Sam");
        assert_eq!(count_line(Scope::WithSubfolders, 3, Some(388), true, it, Who::Owner(Some("Sam"))), "388 items · owner Sam");
        assert_eq!(count_line(Scope::ThisFolder, 2, Some(2), true, it, Who::Owner(None)), "2 items · owner (removed account)");
        assert_eq!(count_line(Scope::ThisFolder, 2, Some(2), true, it, Who::Owner(Some(""))), "2 items · owner (removed account)");
        assert!(is_empty(0, Some(0)) && !is_empty(0, Some(3)) && !is_empty(0, None));
        assert_eq!(view_note(Some("Sam")), "You can view this folder. To add or change files, ask Sam, who owns it.");
        assert_eq!(view_note(None), "You can view this folder. To add or change files, ask its owner.");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1022), "1,022");
        assert_eq!(thousands(1_000_000), "1,000,000");
    }

    #[test]
    fn access_words_and_share_reasons() {
        assert_eq!(Access::OnlyYou.row_word(), None);
        assert_eq!(Access::Shared(2).row_word().as_deref(), Some("Shared with 2"));
        assert_eq!(Access::CanView.row_word().as_deref(), Some("Can view"));
        assert_eq!(share_blocked(Access::OnlyYou, Load::Ready), None);
        assert_eq!(share_blocked(Access::CanView, Load::Ready), Some("Only people who can change this folder can share it"));
        assert_eq!(share_blocked(Access::OnlyYou, Load::Failed), Some("Can't share while the folder can't be reached"));
    }

    #[test]
    fn crumbs_fold_the_middle() {
        assert_eq!(crumbs(3, 4), vec![Crumb::Part(0), Crumb::Part(1), Crumb::Part(2)]);
        assert_eq!(crumbs(7, 4), vec![Crumb::Part(0), Crumb::More(vec![1, 2, 3, 4]), Crumb::Part(5), Crumb::Part(6)]);
        assert_eq!(crumbs(5, 0).len(), 3);
    }

    mod kit {
        use super::super::*;
        use super::{node, sample};
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;

        struct St {
            open: bool,
            scope: Scope,
            pages: u32,
        }

        fn harness() -> Harness<'static, St> {
            let mut h = Harness::builder().with_size(vec2(640.0, 600.0)).build_ui_state(
                |ui, st: &mut St| {
                    drawer_ui(ui, "photos", &mut st.open, |ui, _| {
                        if ui.add(house::link("Library")).clicked() {
                            st.pages += 1;
                        }
                        ui.label("My files");
                    });
                    scope_ui(ui, "photos", &mut st.scope, true);
                },
                St { open: false, scope: Scope::ThisFolder, pages: 0 },
            );
            h.run();
            h
        }

        #[test]
        fn menu_opens_the_drawer_with_pages_then_folders_and_close_shuts_it() {
            let mut h = harness();
            assert!(h.query_by_label("Library").is_none());
            h.get_by_label("Menu").click();
            h.run();
            assert!(h.state().open);
            let pages = h.get_by_label("Library").rect().top();
            assert!(pages < h.get_by_label("My files").rect().top());
            h.get_by_label("Library").click();
            h.run();
            assert_eq!(h.state().pages, 1);
            h.get_by_label("Menu").click();
            h.run();
            assert!(!h.state().open);
            assert!(h.query_by_label("Library").is_none());
        }

        #[test]
        fn escape_closes_the_drawer() {
            let mut h = harness();
            h.get_by_label("Menu").click();
            h.run();
            h.key_press(egui::Key::Escape);
            h.run();
            assert!(!h.state().open);
        }

        #[test]
        fn the_switch_click_changes_the_scope() {
            let mut h = harness();
            assert_eq!(h.state().scope, Scope::ThisFolder);
            h.get_by_label(Scope::WithSubfolders.word()).click();
            h.run();
            assert_eq!(h.state().scope, Scope::WithSubfolders);
        }

        /// greyed, even when "Include subfolders" is the remembered side; a click on it does nothing.
        /// A view-only folder: "Share is off: …" sits under the notice strip.
        #[test]
        fn no_subfolders_greys_the_switch_and_the_reason_sits_under_the_note() {
            #[derive(Default)]
            struct St {
                picked: Option<Scope>,
                snap: serde_json::Value,
            }
            let mut h = Harness::builder().with_size(vec2(1280.0, 400.0)).build_ui_state(
                |ui, st: &mut St| {
                    let head = Head {
                        crumbs: &[],
                        title: "Cornwall",
                        page: false,
                        access: Some(Access::CanView),
                        count: Some("96 pictures".into()),
                        scope: Some((Scope::WithSubfolders, true)),
                        subfolders: false,
                        share: Some(false),
                        slideshow: None,
                        progress: None,
                        empty: false,
                        reason: share_blocked(Access::CanView, Load::Ready),
                        note: Some(view_note(Some("Sam"))),
                    };
                    st.snap = head.snapshot();
                    if let Some(s) = head_ui(ui, "photos", head).scope {
                        st.picked = Some(s);
                    }
                },
                St::default(),
            );
            h.run();
            assert_eq!(h.state().snap["switch"], serde_json::json!({"side": "This folder", "enabled": false, "subfolders": false}));
            h.get_by_label("Include subfolders").click();
            h.run();
            assert_eq!(h.state().picked, None, "a greyed switch changed side");
            let note = h.get_by_label("You can view this folder. To add or change files, ask Sam, who owns it.").rect();
            let why = h.get_by_label("Share is off: only people who can change this folder can share it.").rect();
            assert!(why.top() >= note.bottom() - 1.0, "reason {why:?} not under the note {note:?}");
        }

        /// Card 232: Share and the access words are one two-part pill, Share first; a click on
        /// either half opens the share window; a view-only folder greys only the Share half.
        #[test]
        fn share_and_access_are_one_pill_share_first() {
            use egui_kittest::kittest::NodeT;
            for (access, can) in [(Access::Shared(1), true), (Access::CanView, false)] {
                let mut h = Harness::builder().with_size(vec2(1280.0, 300.0)).build_ui_state(
                    move |ui, opened: &mut u32| {
                        let head = Head {
                            crumbs: &[],
                            title: "Cornwall",
                            page: false,
                            access: Some(access),
                            count: None,
                            scope: None,
                            subfolders: true,
                            share: Some(can),
                            slideshow: None,
                            progress: None,
                            empty: false,
                            reason: None,
                            note: None,
                        };
                        if head_ui(ui, "drive", head).share {
                            *opened += 1;
                        }
                    },
                    0,
                );
                h.run();
                let words = access.chip_word();
                let share = h.get_by_label("Share");
                let (s, enabled) = (share.rect(), !share.accesskit_node().is_disabled());
                let a = h.get_by_label(&words).rect();
                assert!(a.left() >= s.right() - 1.0 && (a.center().y - s.center().y).abs() < 1.0, "{words}: Share then words");
                assert_eq!(enabled, can, "{words}: only the Share half greys");
                assert!(!h.get_by_label(&words).accesskit_node().is_disabled(), "{words}: words stay readable");
                h.get_by_label("Share").click();
                h.run();
                h.get_by_label(&words).click();
                h.run();
                assert_eq!(*h.state(), if can { 2 } else { 0 }, "{words}: each half opens the share window");
            }
        }

        /// Full mockup: crumbs above the 20 px title, then one row in the mockup's order: the switch,
        /// the count, the access chip and Share (at 1280 and at 960).
        #[test]
        fn the_title_block_matches_the_mockup_at_1280_and_960() {
            for w in [1280.0, 960.0] {
                let mut h = Harness::builder().with_size(vec2(w, 400.0)).build_ui_state(
                    |ui, _: &mut ()| {
                        let crumbs = ["Library".to_string(), "My files".to_string()];
                        head_ui(
                            ui,
                            "photos",
                            Head {
                                crumbs: &crumbs,
                                title: "Holidays",
                                page: false,
                                access: Some(Access::OnlyYou),
                                count: Some("11,686 pictures with subfolders · 224 in this folder".into()),
                                scope: Some((Scope::WithSubfolders, true)),
                                subfolders: true,
                                share: Some(true),
                                slideshow: None,
                                progress: None,
                                empty: false,
                                reason: None,
                                note: None,
                            },
                        );
                    },
                    (),
                );
                h.run();
                let crumb = h.get_by_label("My files").rect();
                let title = h.get_by_label("Holidays").rect();
                let chip = h.get_by_label("Only you").rect();
                let this = h.get_by_label("This folder").rect();
                let share = h.get_by_label("Share").rect();
                assert!(crumb.bottom() <= title.top() + 1.0 && title.bottom() <= chip.top() + 1.0, "{w}");
                assert!((this.center().y - chip.center().y).abs() < 8.0, "switch row at {w}");
                assert!(share.left() > this.right() && chip.left() >= share.right() - 1.0, "order at {w}");
                assert!((share.center().y - this.center().y).abs() < 8.0, "{w}");
            }
        }

        /// In the left list the rows scroll under a fixed "Find a folder"; hidden rows say so.
        #[test]
        fn a_short_left_list_says_more_folders_below() {
            let mut t = sample();
            for i in 0..30 {
                t.nodes.push(node(&format!("me/F{i:02}"), None, Kind::MyFiles, false));
            }
            let mut h = Harness::builder().with_size(vec2(300.0, 600.0)).build_ui_state(
                |ui, t: &mut Tree| {
                    tree_list_ui(ui, "photos", t, 300.0);
                },
                t,
            );
            h.run();
            h.run();
            assert!(h.state().more_below);
            assert!(h.query_by_label("More folders below").is_some());
            assert!(h.query_by_label("Counts include subfolders").is_some());
        }

        #[test]
        fn a_150_character_name_stays_one_row_and_ends_in_an_ellipsis() {
            for w in [1280.0, 640.0] {
                let long = "W".repeat(150);
                let mut t = sample();
                t.nodes.push(node(&format!("me/{long}"), None, Kind::MyFiles, false));
                let mut h = Harness::builder().with_size(vec2(w, 600.0)).build_ui_state(
                    |ui, t: &mut Tree| {
                        tree_ui(ui, "photos", t);
                    },
                    t,
                );
                h.run();
                let id = format!("me/{long}");
                assert!(h.state().cut.contains(&id), "long row is cut at {w}");
                assert!(!h.state().cut.contains("me/Tax"), "short row is not cut at {w}");
                let ctx = h.ctx.clone();
                let p = ctx.layer_painter(egui::LayerId::background());
                let (g, cut) = starbase_design::ui::one_line(&p, &long, FontId::proportional(house::BODY), theme::text(), w - 100.0);
                assert!(cut && g.rows.len() == 1);
                assert_eq!(starbase_design::ui::last_char(&g), Some('…'));
            }
        }

        /// Card 170 side menu harness: Drive's views, Storage with its words, a "New" slot.
        struct M {
            tree: Tree,
            view: Option<&'static str>,
            drawer: bool,
            ev: Vec<MenuEvent>,
        }

        fn menu_h(tree: Tree, size: egui::Vec2, view: Option<&'static str>, drawer: bool) -> Harness<'static, M> {
            let mut h = Harness::builder().with_size(size).build_ui_state(
                |ui, m: &mut M| {
                    let views = [
                        ViewRow { key: "recent", label: "Recent", icon: "schedule", count: None },
                        ViewRow { key: "starred", label: "Starred", icon: "star", count: Some(18) },
                        ViewRow { key: "bin", label: "Bin", icon: "delete", count: Some(23) },
                    ];
                    let height = ui.available_height();
                    let menu =
                        Menu { views: &views, view: m.view, storage: Some(Some("412 GB used of 2 TB")), height, drawer: m.drawer, folders: true };
                    let e = side_menu(ui, "drive", &mut m.tree, menu, |ui| {
                        let r = ui.add(house::secondary("New"));
                        house::target(ui.ctx(), "drive:new", r.rect);
                    });
                    m.ev.extend(e);
                },
                M { tree, view, drawer, ev: Vec::new() },
            );
            // Steps, not run(): a loading row's spinner keeps repainting.
            h.run_steps(3);
            h
        }

        fn at(h: &Harness<'static, M>, name: &str) -> Option<egui::Pos2> {
            let t = house::targets(&h.ctx);
            t.get(name).map(|v| egui::pos2(v[0].as_f64().unwrap() as f32, v[1].as_f64().unwrap() as f32))
        }

        fn y(h: &Harness<'static, M>, name: &str) -> f32 {
            at(h, name).unwrap_or_else(|| panic!("{name} not drawn: {}", house::targets(&h.ctx))).y
        }

        fn click(h: &mut Harness<'static, M>, name: &str) {
            let p = at(h, name).unwrap();
            h.event(egui::Event::PointerMoved(p));
            h.run();
            for pressed in [true, false] {
                h.event(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
                h.run();
            }
        }

        fn many(n: usize) -> Tree {
            let mut t = super::menu_tree();
            for i in 0..n {
                t.nodes.push(Node {
                    id: format!("x:F{i:02}"),
                    name: format!("Folder {i:02}"),
                    kind: Kind::Added,
                    count: Some(7),
                    ..Default::default()
                });
            }
            t
        }

        /// F owner frame: New, the folders in D1 order, the gap, Everyone's files, the line, the
        /// views, Storage; no Find (5 top folders); everything in sight at 1280x800.
        #[test]
        fn owner_menu_top_to_bottom() {
            let h = menu_h(super::menu_tree(), vec2(300.0, 800.0), None, false);
            let order = [
                "drive:new",
                "drive:tree:row:m:",
                "drive:tree:row:x:Zeta",
                "drive:tree:row:x:Alpha",
                "drive:tree:row:s:sam/Holiday",
                "drive:tree:row:e:",
                "drive:menu:line",
                "drive:menu:view:recent",
                "drive:menu:view:starred",
                "drive:menu:view:bin",
                "drive:menu:storage",
            ];
            let ys: Vec<f32> = order.iter().map(|n| y(&h, n)).collect();
            assert!(ys.windows(2).all(|w| w[0] < w[1]), "{order:?} {ys:?}");
            // The 10 px gap before Everyone's files (rows are 34 apart otherwise).
            assert_eq!((ys[5] - ys[4]) - (ys[3] - ys[2]), 10.0, "{ys:?}");
            assert!(at(&h, "drive:tree:find").is_none());
            let m = &h.state().tree.menu;
            assert!(m.views_in_sight && !m.one_scroll && !m.find && m.storage, "{m:?}");
            assert_eq!(m.views, ["recent", "starred", "bin"]);
        }

        /// F family frame: no Everyone's files, no gap.
        #[test]
        fn family_member_has_no_everyones_files() {
            let mut t = super::menu_tree();
            t.nodes.retain(|n| n.kind != Kind::Everyone);
            let h = menu_h(t, vec2(300.0, 800.0), None, false);
            assert!(at(&h, "drive:tree:row:e:").is_none());
            assert_eq!(h.state().tree.snapshot()["gap"], false);
        }

        /// F view frame (All photos / Bin): the view is highlighted, no folder is.
        #[test]
        fn a_view_open_highlights_no_folder() {
            let mut t = super::menu_tree();
            t.selected = Some("x:Alpha".into());
            let h = menu_h(t, vec2(300.0, 800.0), Some("bin"), false);
            assert_eq!(h.state().tree.selected, None);
            assert_eq!(h.state().tree.menu.view.as_deref(), Some("bin"));
        }

        /// Clicks: a folder opens it, a view and Storage say so.
        #[test]
        fn clicks_open_folders_views_and_storage() {
            let mut h = menu_h(super::menu_tree(), vec2(300.0, 800.0), None, false);
            click(&mut h, "drive:tree:row:x:Alpha");
            click(&mut h, "drive:menu:view:starred");
            click(&mut h, "drive:menu:storage");
            assert_eq!(h.state().ev, [MenuEvent::Folder(Event::Open("x:Alpha".into())), MenuEvent::View("starred".into()), MenuEvent::Storage]);
        }

        /// F unreachable frame: no arrow, "Can't reach this folder" in place of the count, a click retries.
        #[test]
        fn unreachable_row_click_retries() {
            let mut t = super::menu_tree();
            t.nodes[2].load = Load::Failed;
            t.nodes[2].has_children = true;
            let mut h = menu_h(t, vec2(300.0, 800.0), None, false);
            assert!(at(&h, "drive:tree:toggle:x:Zeta").is_none());
            assert_eq!(h.state().tree.snapshot()["notes"][1], UNREACHABLE);
            click(&mut h, "drive:tree:row:x:Zeta");
            assert_eq!(h.state().ev, [MenuEvent::Folder(Event::Open("x:Zeta".into()))]);
        }

        /// Photos/Drive verify of #435/#436: after the folder part is wheel-scrolled, clicking a
        /// row's target opens that row (the target sits where the row is drawn).
        #[test]
        fn click_after_scroll_opens_the_row() {
            let mut h = menu_h(many(12), vec2(300.0, 736.0), None, false);
            let f = at(&h, "drive:menu:folders").unwrap();
            h.event(egui::Event::PointerMoved(f + vec2(40.0, 40.0)));
            h.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -400.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            });
            h.run_steps(20);
            let id = "x:F10";
            assert!(at(&h, &format!("drive:tree:row:{id}")).is_some());
            h.state_mut().ev.clear();
            click(&mut h, &format!("drive:tree:row:{id}"));
            assert_eq!(h.state().ev, [MenuEvent::Folder(Event::Open(id.into()))]);
        }

        /// Acceptance 6 (verify of #435): Drive's five views, Storage with its words and 14 top
        /// rows in the 1280x800 column: Storage ends inside the column at every frame after the first.
        #[test]
        fn fourteen_tops_five_views_storage_in_sight() {
            let mut h = Harness::builder().with_size(vec2(288.0, 720.0)).build_ui_state(
                |ui, t: &mut Tree| {
                    let views = [
                        ViewRow { key: "recent", label: "Recent", icon: "schedule", count: None },
                        ViewRow { key: "starred", label: "Starred", icon: "star", count: None },
                        ViewRow { key: "shared", label: "Shared with me", icon: "folder_shared", count: Some(13) },
                        ViewRow { key: "sharing", label: "Sharing", icon: "group", count: Some(1) },
                        ViewRow { key: "bin", label: "Bin", icon: "delete", count: None },
                    ];
                    let height = ui.available_height();
                    let menu =
                        Menu { views: &views, view: None, storage: Some(Some("346 KB used of 249.9 GB")), height, drawer: false, folders: true };
                    side_menu(ui, "drive", t, menu, |ui| {
                        ui.add(house::secondary("New"));
                    });
                },
                many(14 - super::menu_tree().top_count()),
            );
            for _ in 0..4 {
                h.run_steps(1);
                // Targets give the centre; the Storage row (with its words) is SIDE_ROW_TALL high.
                let c = house::targets(&h.ctx)["drive:menu:storage"][1].as_f64().expect("Storage drawn") as f32;
                let bottom = c + starbase_design::ui::SIDE_ROW_TALL / 2.0;
                assert!(bottom <= 720.5, "Storage cut off: ends at {bottom}");
            }
            assert_eq!(h.state().top_count(), 14);
            assert!(h.state().menu.views_in_sight && h.state().more_below, "{:?}", h.state().menu);
        }

        /// Card 181 row 5: with `folders: false` (Photos while a search is on) the folders part
        /// is not drawn and the views do not move up (card 242: with a short tree they follow the folders); back on, it returns with
        /// the same selection.
        #[test]
        fn folders_part_hides_and_comes_back() {
            use std::sync::atomic::{AtomicBool, Ordering};
            static SHOW: AtomicBool = AtomicBool::new(true);
            let mut h = Harness::builder().with_size(vec2(288.0, 720.0)).build_ui_state(
                |ui, t: &mut Tree| {
                    let views = [ViewRow { key: "all", label: "All photos", icon: "photo_library", count: Some(57) }];
                    let height = ui.available_height();
                    let menu = Menu { views: &views, view: None, storage: Some(None), height, drawer: false, folders: SHOW.load(Ordering::SeqCst) };
                    side_menu(ui, "photos", t, menu, |_| {});
                },
                many(2),
            );
            h.run_steps(2);
            assert!(house::targets(&h.ctx).get("photos:menu:folders").is_some() && h.state().menu.folders);
            let chosen = h.state().selected.clone();
            let view_at = house::targets(&h.ctx)["photos:menu:view:all"][1].as_f64();
            SHOW.store(false, Ordering::SeqCst);
            h.run_steps(2);
            assert!(house::targets(&h.ctx).get("photos:menu:folders").is_none(), "switch hidden while searching");
            assert!(!h.state().menu.folders);
            let hidden_at = house::targets(&h.ctx)["photos:menu:view:all"][1].as_f64();
            assert!(hidden_at >= view_at, "views do not jump up while the folders part is hidden");
            SHOW.store(true, Ordering::SeqCst);
            h.run_steps(2);
            assert_eq!(house::targets(&h.ctx)["photos:menu:view:all"][1].as_f64(), view_at, "short tree: views follow the folders again");
            assert!(house::targets(&h.ctx).get("photos:menu:folders").is_some());
            assert_eq!(h.state().selected, chosen, "same choice as before the search");
        }

        /// Shared-with-me rows (verify of #435): the note says what was given, no "0" count.
        #[test]
        fn shared_note_says_the_share_and_no_zero_count() {
            let t = Tree::default();
            let n = |access| Node { owner: Some("Bob".into()), access, kind: Kind::Shared, ..Default::default() };
            assert_eq!(t.note(&n(Access::CanView)).as_deref(), Some("From Bob · Can view"));
            assert_eq!(t.note(&n(Access::CanEdit)).as_deref(), Some("From Bob · Can edit"));
            assert_eq!(Access::CanEdit.chip_word(), "Can edit");
            assert_eq!(Access::CanView.chip_word(), "Can view");
            assert_eq!(Access::CanEdit.row_word(), None);
            assert_eq!(share_blocked(Access::CanEdit, Load::Ready), None);
            let zero = Node { count: Some(0), ..n(Access::CanView) };
            assert_eq!(row_count(&zero, false), None);
            assert_eq!(row_count(&Node { count: Some(1234), ..zero.clone() }, false).as_deref(), Some("1,234"));
            assert_eq!(row_count(&Node { count: Some(5), ..zero }, true), None);
        }

        /// Card 242: with few folders the line, views and Storage follow the tree directly (no
        /// gap); with many they stay at the bottom edge.
        #[test]
        fn views_follow_a_short_tree_and_stick_for_a_tall_one() {
            let short = menu_h(many(2), vec2(300.0, 736.0), None, false);
            let tall = menu_h(many(12), vec2(300.0, 736.0), None, false);
            let gap = y(&short, "drive:menu:storage") - y(&short, "drive:tree:row:m:");
            assert!(gap < 400.0, "storage follows the short tree, gap {gap}");
            assert!(y(&short, "drive:menu:storage") < y(&tall, "drive:menu:storage") - 100.0, "short tree: views float up");
            assert!(y(&tall, "drive:menu:storage") < 736.0 && y(&tall, "drive:menu:storage") > 600.0, "tall tree: views at the bottom");
        }

        /// F twelve-folders frame (1280x800): "Find a folder" shows, the folders scroll on their
        /// own and the views and Storage stay fully in sight.
        #[test]
        fn many_folders_find_and_views_stay() {
            let h = menu_h(many(12), vec2(300.0, 736.0), None, false);
            assert!(at(&h, "drive:tree:find").is_some());
            let m = &h.state().tree.menu;
            assert!(m.find && m.views_in_sight && !m.one_scroll, "{m:?}");
            assert!(h.state().tree.more_below);
            assert!(y(&h, "drive:menu:storage") < 736.0);
            assert!(y(&h, "drive:tree:find") < y(&h, "drive:tree:row:m:"));
        }

        /// Find a folder keeps matches (with their parents) and says when nothing matches.
        #[test]
        fn find_filters_the_folder_part() {
            let mut t = many(12);
            t.find = "folder 03".into();
            let h = menu_h(t, vec2(300.0, 736.0), None, false);
            assert_eq!(h.state().tree.snapshot()["rows"], serde_json::json!(["x:F03"]));
        }

        /// F narrow frame: in the drawer the column scrolls as one piece (Storage below the fold).
        #[test]
        fn drawer_scrolls_as_one() {
            let h = menu_h(many(12), vec2(320.0, 416.0), None, true);
            let m = &h.state().tree.menu;
            assert!(m.one_scroll && !m.views_in_sight, "{m:?}");
            assert!(!h.state().tree.more_below);
        }

        /// Card 170 at 640 × 800: the real drawer with 30 folders. Wheeling over the folders
        /// scrolls the whole drawer down to Recent and Storage (no inner list keeps the wheel),
        /// and the New slot stays pinned at the top.
        #[test]
        fn the_drawer_wheels_down_to_storage_with_new_pinned() {
            let mut h = Harness::builder().with_size(vec2(640.0, 800.0)).build_ui_state(
                |ui, m: &mut M| {
                    let mut open = true;
                    drawer_ui(ui, "drive", &mut open, |ui, room| {
                        let views = [ViewRow { key: "recent", label: "Recent", icon: "schedule", count: None }];
                        let menu = Menu {
                            views: &views,
                            view: m.view,
                            storage: Some(Some("412 GB used of 2 TB")),
                            height: room,
                            drawer: true,
                            folders: true,
                        };
                        let e = side_menu(ui, "drive", &mut m.tree, menu, |ui| {
                            let r = ui.add(house::secondary("New"));
                            house::target(ui.ctx(), "drive:new", r.rect);
                        });
                        m.ev.extend(e);
                    });
                },
                M { tree: many(30), view: None, drawer: true, ev: Vec::new() },
            );
            h.run_steps(3);
            let new_y = y(&h, "drive:new");
            assert!(y(&h, "drive:menu:storage") > 800.0, "storage starts below the window");
            let over = egui::pos2(160.0, 400.0);
            for _ in 0..20 {
                h.event(egui::Event::PointerMoved(over));
                h.event(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -400.0),
                    modifiers: Default::default(),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                });
                h.run_steps(2);
            }
            // Storage is a tall row (two lines): its middle at least half a row above the bottom.
            let storage = y(&h, "drive:menu:storage");
            assert!(storage <= 800.0 - starbase_design::ui::SIDE_ROW_TALL / 2.0 + 0.5, "Storage reached: {storage}");
            assert!(y(&h, "drive:menu:view:recent") < 800.0);
            assert!((y(&h, "drive:new") - new_y).abs() < 0.5, "New stays put");
            assert!(h.state().tree.menu.views_in_sight);
        }

        /// F loading frame: rows without counts, a spinner in place of the icon, nothing breaks.
        #[test]
        fn loading_rows_have_no_counts() {
            let mut t = super::menu_tree();
            for n in &mut t.nodes {
                n.count = None;
                n.load = Load::Loading;
            }
            let h = menu_h(t, vec2(300.0, 800.0), None, false);
            assert_eq!(h.state().tree.snapshot()["counts"], serde_json::json!({}));
            assert!(at(&h, "drive:tree:row:m:").is_some());
        }

        /// A long name ends in "…" at 260 px; the note and the count stay.
        #[test]
        fn long_name_cut_count_kept() {
            let mut t = super::menu_tree();
            t.nodes[4].name = "Kids' school letters and reports 2019-2026".into();
            let h = menu_h(t, vec2(260.0, 800.0), None, false);
            assert!(h.state().tree.cut.contains("s:sam/Holiday"), "{:?}", h.state().tree.cut);
        }
    }
}
