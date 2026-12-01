//! The one folder tree of Drive and Photos (card tree, Option A): sections "Your folders" and
//! "Server folders", an access word on the rows that are the exception ("Shared with 2", "Can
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

/// Indent stops growing after this many levels (deeper rows line up with level six).
pub const MAX_INDENT: usize = 6;
/// Pixels per indent level.
pub const INDENT: f32 = 16.0;
/// Height of a tree row.
pub const ROW_H: f32 = 34.0;

/// Which part of the tree a folder sits in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Yours,
    Server,
}

impl Section {
    pub fn heading(self) -> &'static str {
        match self {
            Section::Yours => "Your folders",
            Section::Server => "Server folders",
        }
    }
}

/// Who can see or change a folder. Only the exceptions carry a word on their row; "Only you" is
/// said once, on the "Your folders" heading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    OnlyYou,
    Shared(u32),
    CanView,
}

impl Access {
    /// The word shown on the row, or none for the usual case.
    pub fn row_word(self) -> Option<String> {
        match self {
            Access::OnlyYou => None,
            Access::Shared(n) => Some(format!("Shared with {n}")),
            Access::CanView => Some("Can view".to_string()),
        }
    }

    /// The words in the chip under a folder's title (every case, "Only you" too).
    pub fn chip_word(self) -> String {
        self.row_word().unwrap_or_else(|| "Only you".to_string())
    }

    pub fn icon(self) -> &'static str {
        match self {
            Access::OnlyYou => "lock",
            Access::Shared(_) => "group",
            Access::CanView => "visibility",
        }
    }
}

/// Whether a folder's contents could be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    Ready,
    Loading,
    Failed,
}

/// One folder in the tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// The app's own id for the folder (its path); used in targets and events.
    pub id: String,
    /// The folder above it, or none for a top folder of its section.
    pub parent: Option<String>,
    pub name: String,
    pub section: Section,
    pub access: Access,
    /// Pictures (Photos) or items (Drive), subfolders included. None = not known yet.
    pub count: Option<u64>,
    pub load: Load,
    /// It has folders inside (they may not be listed yet: lazy loading).
    pub has_children: bool,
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
    Heading(Section),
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
    /// Keyboard focus (a row id).
    pub focus: Option<String>,
    /// The folder shown on the right.
    pub selected: Option<String>,
    /// Rows whose name was too long and is drawn cut with "…" (last frame; full name on hover).
    pub cut: BTreeSet<String>,
    /// Rows are hidden below the bottom of the left list (last frame): "More folders below" shows.
    pub more_below: bool,
}

/// What a click or key asked the app to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Open(String),
    /// A row was opened up: the app should list its folders if it has not yet.
    Expand(String),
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

    fn kids(&self, parent: Option<&str>, section: Section) -> Vec<&Node> {
        let mut k: Vec<&Node> = self.nodes.iter().filter(|n| n.section == section && n.parent.as_deref() == parent).collect();
        k.sort_by_key(|n| n.name.to_lowercase());
        k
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

    /// The lines to draw. The "Server folders" heading is left out when there are none.
    pub fn lines(&self) -> Vec<Line> {
        let keep = self.find_keep();
        let mut out = Vec::new();
        for section in [Section::Yours, Section::Server] {
            let tops = self.kids(None, section);
            let shown: Vec<&Node> = tops.into_iter().filter(|n| keep.as_ref().is_none_or(|k| k.contains(&n.id))).collect();
            if shown.is_empty() && (section == Section::Server || keep.is_some()) {
                continue;
            }
            out.push(Line::Heading(section));
            for n in shown {
                self.push_rows(&mut out, n, 0, keep.as_ref());
            }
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
            for k in self.kids(Some(&n.id), n.section) {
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

    /// Opens every folder above `id`, so a folder opened from elsewhere is in sight.
    pub fn reveal(&mut self, id: &str) {
        let mut at = self.node(id).and_then(|n| n.parent.clone());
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
            "counts": self.nodes.iter().filter_map(|n| n.count.map(|c| (n.id.clone(), c))).collect::<std::collections::BTreeMap<_, _>>(),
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

/// 10482 → "10,482".
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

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
/// - no subfolders: ONE number ("12 items"), as two equal numbers read like a bug;
/// - still counting: "224 in this folder · counting subfolders…";
/// - a folder you can only view: the chosen side's number and its owner ("388 items · owner Sam").
///
/// An empty folder has no count line: the chip says "Empty" (see [`is_empty`]).
pub fn count_line(scope: Scope, here: u64, all: Option<u64>, noun: (&str, &str), who: Who<'_>) -> String {
    let n = |c: u64| format!("{} {}", thousands(c), if c == 1 { noun.0 } else { noun.1 });
    let Some(all) = all else {
        return format!("{} in this folder · counting subfolders…", thousands(here));
    };
    if let Who::Owner(owner) = who {
        let c = if scope == Scope::WithSubfolders { all.max(here) } else { here };
        return format!("{} · owner {}", n(c), owner.filter(|o| !o.is_empty()).unwrap_or("(removed account)"));
    }
    if all <= here {
        return n(here);
    }
    match scope {
        Scope::ThisFolder => format!("{} in this folder · {} with subfolders", n(here), thousands(all)),
        Scope::WithSubfolders => format!("{} with subfolders · {} in this folder", n(all), thousands(here)),
    }
}

/// Nothing in the folder or below it: the chip row says "Empty" instead of a count.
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
/// `<p>:tree:toggle:<id>`, `<p>:tree:heading:<yours|server>`.
pub fn tree_ui(ui: &mut Ui, p: &str, tree: &mut Tree) -> Option<Event> {
    let find = find_ui(ui, p, tree);
    rows_ui(ui, p, tree, find)
}

/// The tree as it sits in the left list, under the pages (card tree, mockup A): "Find a folder"
/// and the note stay put; the rows scroll in the `height` left, with "More folders below" while
/// some are hidden. Targets as [`tree_ui`], plus `<p>:tree:more`.
pub fn tree_list_ui(ui: &mut Ui, p: &str, tree: &mut Tree, height: f32) -> Option<Event> {
    let top = ui.cursor().top();
    let find = find_ui(ui, p, tree);
    let cue = if tree.more_below { 24.0 } else { 0.0 };
    let room = (height - (ui.cursor().top() - top) - cue).max(ROW_H * 2.0);
    let out = egui::ScrollArea::vertical().id_salt((p, "tree_list")).auto_shrink([false, true]).max_height(room).show(ui, |ui| {
        let e = rows_ui(ui, p, tree, find);
        // Rows end below the visible part: some are hidden.
        (e, ui.min_rect().bottom() > ui.clip_rect().bottom() + 1.0)
    });
    let (event, more) = out.inner;
    tree.more_below = more;
    if tree.more_below {
        let r = ui.label(RichText::new("More folders below").size(house::NOTE).color(theme::text_dim()));
        house::target(ui.ctx(), &format!("{p}:tree:more"), r.rect);
    }
    event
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
    for line in tree.lines() {
        match line {
            Line::Heading(s) => {
                let r = ui.horizontal(|ui| {
                    ui.label(RichText::new(s.heading()).size(house::NOTE).strong().color(theme::text_dim()));
                    if s == Section::Yours {
                        if let Some(img) = crate::icons::icon("lock") {
                            ui.add(img.fit_to_exact_size(vec2(14.0, 14.0)));
                        }
                        ui.label(RichText::new("Only you").size(house::NOTE).color(theme::text_dim()));
                    }
                });
                let key = if s == Section::Yours { "yours" } else { "server" };
                house::target(ui.ctx(), &format!("{p}:tree:heading:{key}"), r.response.rect);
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
    if ui.memory(|m| m.has_focus(find)) {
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
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    house::target(ui.ctx(), &format!("{p}:tree:row:{id}"), r);
    let painter = ui.painter().clone();
    if tree.selected.as_deref() == Some(id) {
        painter.rect_filled(r, 17, theme::drive_selection());
    } else if resp.hovered() || tree.focus.as_deref() == Some(id) {
        painter.rect_filled(r, 17, theme::hover());
    }
    let x = r.left() + 4.0 + depth.min(MAX_INDENT) as f32 * INDENT;
    let arrow_r = Rect::from_center_size(egui::pos2(x + 10.0, r.center().y), vec2(20.0, 20.0));
    let mut toggled = None;
    if arrow != Arrow::None {
        house::target(ui.ctx(), &format!("{p}:tree:toggle:{id}"), arrow_r);
        if let Some(img) = crate::icons::icon(if arrow == Arrow::Open { "expand_more" } else { "chevron_right" }) {
            img.paint_at(ui, arrow_r);
        }
        if ui.input(|i| i.pointer.primary_clicked() && i.pointer.interact_pos().is_some_and(|q| arrow_r.expand(4.0).contains(q))) {
            toggled = Some(tree.toggle(id));
        }
    }
    let icon = match n.load {
        Load::Failed => "warning",
        Load::Loading => "progress_activity",
        Load::Ready => "folder",
    };
    if let Some(img) = crate::icons::icon(icon) {
        img.paint_at(ui, Rect::from_center_size(egui::pos2(x + 34.0, r.center().y), vec2(20.0, 20.0)));
    }
    // Right side: the access word (exceptions only) and the count.
    let mut right = String::new();
    if let Some(w) = n.access.row_word() {
        right.push_str(&w);
    }
    if let Some(c) = n.count {
        if !right.is_empty() {
            right.push_str("  ");
        }
        right.push_str(&thousands(c));
    }
    let side = painter.layout_no_wrap(right, FontId::proportional(house::NOTE), theme::text_dim());
    let side_w = side.size().x;
    painter.galley(egui::pos2(r.right() - 8.0 - side_w, r.center().y - side.size().y / 2.0), side, theme::text_dim());
    // One line; a long name ends in "…" and shows in full on hover (or a long press).
    let room = (r.right() - x - 64.0 - side_w).max(0.0);
    let name = name_galley(&painter, &n.name, room);
    let cut = name.elided;
    painter.galley(egui::pos2(x + 52.0, r.center().y - name.size().y / 2.0), name, theme::text());
    let resp = if cut {
        house::target(ui.ctx(), &format!("{p}:tree:cut:{id}"), r);
        tree.cut.insert(id.to_string());
        resp.on_hover_text(&n.name)
    } else {
        tree.cut.remove(id);
        resp
    };
    if let Some(t) = toggled {
        return t;
    }
    if resp.clicked() {
        tree.focus = Some(id.to_string());
        tree.selected = Some(id.to_string());
        return Some(Event::Open(id.to_string()));
    }
    None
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

/// The narrow-window "Menu" button and, when `open`, a drawer over the left edge holding
/// `contents` (pages first, then folders: the caller draws them in that order). Escape, the
/// "Close" button or a click outside closes it. Shared by Drive and Photos.
/// Targets `<p>:menu`, `<p>:menu:close`.
pub fn drawer_ui(ui: &mut Ui, p: &str, open: &mut bool, contents: impl FnOnce(&mut Ui)) {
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
            ui.set_min_size(rect.size() - vec2(32.0, 32.0));
            ui.set_max_width(rect.width() - 32.0);
            let close = ui
                .horizontal(|ui| {
                    ui.label(RichText::new("Menu").size(house::SEARCH_TEXT).strong().color(theme::text()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| house::icon_button(ui, "close", "Close", false)).inner
                })
                .inner;
            house::target(ui.ctx(), &format!("{p}:menu:close"), close.rect);
            if close.clicked() {
                *open = false;
            }
            ui.add_space(house::S);
            egui::ScrollArea::vertical().id_salt((p, "menu_scroll")).show(ui, contents);
        })
    });
    let outside = ctx.input(|i| i.pointer.any_click() && i.pointer.interact_pos().is_some_and(|q| !area.response.rect.contains(q)));
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) || outside {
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
    /// The chip under the title ("Only you", "Shared with 3", "Can view"); none outside folders.
    pub access: Option<Access>,
    /// "11,686 pictures with subfolders · 224 in this folder".
    pub count: Option<String>,
    /// The two-part switch and whether it can be used; none outside folders.
    pub scope: Option<(Scope, bool)>,
    /// Share, and whether it can be used; none where there is nothing to share.
    pub share: Option<bool>,
    /// Nothing in the folder: the chip says "Empty" (folder icon) and there is no count line.
    pub empty: bool,
    /// Why Share is greyed, in small dim words under it ("Only people who can change this folder
    /// can share it"); none when it can be used.
    pub reason: Option<&'a str>,
    /// A notice strip under the chip row ("You can view this folder. To add or change files, ask
    /// Sam, who owns it."); none for your own folders.
    pub note: Option<String>,
}

impl Head<'_> {
    /// What the block shows, for the test hook (`head`: chip, count, reason, note).
    pub fn snapshot(&self) -> serde_json::Value {
        serde_json::json!({
            "title": self.title,
            "chip": if self.empty { Some("Empty".to_string()) } else { self.access.map(Access::chip_word) },
            "count": if self.empty { None } else { self.count.clone() },
            "reason": self.reason,
            "note": self.note,
        })
    }
}

/// What the title block was asked to do this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeadOut {
    pub crumb: Option<usize>,
    pub scope: Option<Scope>,
    pub share: bool,
}

/// Crumbs (link colour), the 20 px title, then the access chip and the count line with, on the
/// right, the "This folder | Include subfolders" switch and Share. Below [`HEAD_ONE_ROW`] the
/// switch and Share wrap onto their own row; below [`DRAWER_BELOW`] Share is an icon.
/// Under Share, the reason it is greyed; under the chip row, a notice strip (view-only folders).
/// Targets `<p>:head:title`, `<p>:head:chip`, `<p>:scope:count`, `<p>:scope:this|all`, `<p>:share`,
/// `<p>:share:why`, `<p>:head:note`.
pub fn head_ui(ui: &mut Ui, p: &str, head: Head<'_>) -> HeadOut {
    let mut out = HeadOut::default();
    let w = ui.ctx().content_rect().width();
    if !head.crumbs.is_empty() {
        out.crumb = crumbs_ui(ui, p, head.crumbs, if w < DRAWER_BELOW { 3 } else { 5 });
    }
    let t = ui.add(egui::Label::new(RichText::new(head.title).size(starbase_design::current::text::FOLDER_TITLE).color(theme::text())).truncate());
    house::target(ui.ctx(), &format!("{p}:head:title"), t.rect);
    let icon_share = w < DRAWER_BELOW;
    let controls_w =
        head.scope.map_or(0.0, |_| SWITCH_W.0 + SWITCH_W.1) + head.share.map_or(0.0, |_| house::S + if icon_share { 40.0 } else { 108.0 });
    let controls = |ui: &mut Ui, out: &mut HeadOut| {
        if let Some((mut scope, enabled)) = head.scope
            && scope_ui(ui, p, &mut scope, enabled)
        {
            out.scope = Some(scope);
        }
        if let Some(enabled) = head.share {
            ui.add_space(house::S);
            let r = if icon_share {
                ui.add_enabled_ui(enabled, |ui| house::icon_button(ui, "share", "Share", false)).inner
            } else {
                ui.add_enabled(enabled, house::secondary("Share").icon(crate::icons::icon("share")))
            };
            house::target(ui.ctx(), &format!("{p}:share"), r.rect);
            out.share = r.clicked();
        }
    };
    let one_row = w >= HEAD_ONE_ROW;
    ui.add_space(house::S);
    ui.horizontal(|ui| {
        let chip = if head.empty { Some(("folder", "Empty".to_string())) } else { head.access.map(|a| (a.icon(), a.chip_word())) };
        if let Some((icon, word)) = chip {
            let r = starbase_design::ui::status_chip(ui, theme::look(), crate::icons::icon(icon), &word);
            house::target(ui.ctx(), &format!("{p}:head:chip"), r.rect);
            ui.add_space(house::S);
        }
        let room = if one_row { (ui.available_width() - controls_w - house::M).max(0.0) } else { ui.available_width() };
        if let Some(c) = head.count.as_ref().filter(|_| !head.empty) {
            let r = ui
                .scope(|ui| {
                    ui.set_max_width(room);
                    ui.add(egui::Label::new(RichText::new(c).size(starbase_design::current::text::CHIP).color(theme::text_dim())).truncate())
                })
                .inner;
            house::target(ui.ctx(), &format!("{p}:scope:count"), r.rect);
        }
        if one_row && controls_w > 0.0 {
            ui.add_space((ui.available_width() - controls_w).max(0.0));
            controls(ui, &mut out);
        }
    });
    if !one_row && controls_w > 0.0 {
        ui.add_space(house::S);
        ui.horizontal(|ui| controls(ui, &mut out));
    }
    if let Some(why) = head.reason {
        // Under the switch and Share, from the switch's left edge (mockup viewer); on its own row when narrow.
        let r = ui
            .horizontal(|ui| {
                if one_row {
                    ui.add_space((ui.available_width() - controls_w).max(0.0));
                }
                ui.label(RichText::new(why).size(house::NOTE).color(theme::text_dim()))
            })
            .inner;
        house::target(ui.ctx(), &format!("{p}:share:why"), r.rect);
    }
    if let Some(note) = &head.note {
        ui.add_space(house::S);
        let r = starbase_design::ui::notice_strip(ui, theme::look(), crate::icons::icon("visibility"), note);
        house::target(ui.ctx(), &format!("{p}:head:note"), r.rect);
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
                    let r = ui.add(house::quiet("… ▾"));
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
    use super::*;

    fn node(id: &str, parent: Option<&str>, section: Section, kids: bool) -> Node {
        Node {
            id: id.into(),
            parent: parent.map(Into::into),
            name: id.rsplit('/').next().unwrap().into(),
            section,
            access: Access::OnlyYou,
            count: Some(1),
            load: Load::Ready,
            has_children: kids,
        }
    }

    fn sample() -> Tree {
        Tree {
            nodes: vec![
                node("me/Holidays", None, Section::Yours, true),
                node("me/Holidays/Cornwall", Some("me/Holidays"), Section::Yours, false),
                node("me/Tax", None, Section::Yours, false),
                node("nas/Team", None, Section::Server, true),
                node("nas/Team/Raw", Some("nas/Team"), Section::Server, false),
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
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(260.0, 400.0))
            .with_accessibility_check(false)
            .build_ui_state(|ui, t: &mut Tree| _ = tree_ui(ui, "t", t), t);
        h.run();
        let sizes = house::target_sizes(&h.ctx);
        assert!(sizes.get("t:tree:cut:me/Tax").is_some(), "long name not cut: {sizes}");
        assert!(sizes.get("t:tree:cut:me/Holidays").is_none(), "short name cut");
        let row_h = sizes["t:tree:row:me/Tax"][1].as_f64().unwrap() as f32;
        assert_eq!(row_h, ROW_H);
        // The cut name is one line, no taller than the row.
        let g = name_galley(&h.ctx.layer_painter(egui::LayerId::background()), long, 120.0);
        assert!(g.elided && g.rows.len() == 1 && g.size().y <= ROW_H, "{:?}", g.size());
    }

    fn rows(t: &Tree) -> Vec<String> {
        t.row_ids()
    }

    #[test]
    fn sections_sorted_closed() {
        let t = sample();
        let l = t.lines();
        assert_eq!(l[0], Line::Heading(Section::Yours));
        assert_eq!(rows(&t), ["me/Holidays", "me/Tax", "nas/Team"]);
        assert!(l.contains(&Line::Heading(Section::Server)));
    }

    #[test]
    fn server_heading_hidden_when_none() {
        let mut t = sample();
        t.nodes.retain(|n| n.section == Section::Yours);
        assert!(!t.lines().contains(&Line::Heading(Section::Server)));
        assert!(t.lines().contains(&Line::Heading(Section::Yours)));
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
            t.nodes.push(node(&id, parent.as_deref(), Section::Yours, i < 8));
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
        assert!(!t.lines().contains(&Line::Heading(Section::Server)));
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
        assert_eq!(count_line(Scope::ThisFolder, 6, Some(214), it, Who::Me), "6 items in this folder · 214 with subfolders");
        assert_eq!(count_line(Scope::WithSubfolders, 6, Some(214), it, Who::Me), "214 items with subfolders · 6 in this folder");
        assert_eq!(count_line(Scope::WithSubfolders, 224, Some(11686), pics, Who::Me), "11,686 pictures with subfolders · 224 in this folder");
        // No subfolders: one number, whichever side is chosen.
        assert_eq!(count_line(Scope::ThisFolder, 12, Some(12), it, Who::Me), "12 items");
        assert_eq!(count_line(Scope::WithSubfolders, 1, Some(1), pics, Who::Me), "1 picture");
        // Still counting the subfolders.
        assert_eq!(count_line(Scope::WithSubfolders, 224, None, pics, Who::Me), "224 in this folder · counting subfolders…");
        // View-only: the chosen side's number and the owner; a removed owner is never blank.
        assert_eq!(count_line(Scope::ThisFolder, 388, Some(388), it, Who::Owner(Some("Sam"))), "388 items · owner Sam");
        assert_eq!(count_line(Scope::WithSubfolders, 3, Some(388), it, Who::Owner(Some("Sam"))), "388 items · owner Sam");
        assert_eq!(count_line(Scope::ThisFolder, 2, Some(2), it, Who::Owner(None)), "2 items · owner (removed account)");
        assert_eq!(count_line(Scope::ThisFolder, 2, Some(2), it, Who::Owner(Some(""))), "2 items · owner (removed account)");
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
                    drawer_ui(ui, "photos", &mut st.open, |ui| {
                        if ui.add(house::link("Library")).clicked() {
                            st.pages += 1;
                        }
                        ui.label("Your folders");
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
            assert!(pages < h.get_by_label("Your folders").rect().top());
            h.get_by_label("Library").click();
            h.run();
            assert_eq!(h.state().pages, 1);
            h.get_by_label("Close").click();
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

        /// Mockup A: crumbs above the 20 px title; at 1280 the switch and Share sit on the chip's
        /// row (Share right of the switch), at 960 they wrap to a row of their own.
        #[test]
        fn the_title_block_matches_the_mockup_at_1280_and_960() {
            for (w, one_row) in [(1280.0, true), (960.0, false)] {
                let mut h = Harness::builder().with_size(vec2(w, 400.0)).build_ui_state(
                    |ui, _: &mut ()| {
                        let crumbs = ["Library".to_string(), "My files".to_string()];
                        head_ui(
                            ui,
                            "photos",
                            Head {
                                crumbs: &crumbs,
                                title: "Holidays",
                                access: Some(Access::OnlyYou),
                                count: Some("11,686 pictures with subfolders · 224 in this folder".into()),
                                scope: Some((Scope::WithSubfolders, true)),
                                share: Some(true),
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
                assert_eq!((this.center().y - chip.center().y).abs() < 8.0, one_row, "switch row at {w}");
                assert!(share.left() > this.right() && (share.center().y - this.center().y).abs() < 8.0, "{w}");
            }
        }

        /// In the left list the rows scroll under a fixed "Find a folder"; hidden rows say so.
        #[test]
        fn a_short_left_list_says_more_folders_below() {
            let mut t = sample();
            for i in 0..30 {
                t.nodes.push(node(&format!("me/F{i:02}"), None, Section::Yours, false));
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
                t.nodes.push(node(&format!("me/{long}"), None, Section::Yours, false));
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
    }
}
