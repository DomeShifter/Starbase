//! Photos > Duplicates: pictures with exactly the same content, side by side in groups (the shared
//! card and tile: dupcard.rs). "Keep best, bin N" moves the ticked copies to the bin (the Drive's own bin, so Undo works). The server side is
//! `GET /api/photos/duplicates` (crates/server/src/photos/routes.rs). Both tabs look at the whole
//! library (card 218): every folder Photos is on for, whatever folder is open, 100 groups at a time.

use std::rc::Rc;

use egui::{RichText, Ui};
use serde_json::Value as Json;

use super::albums::{get_or, post, post_get};
use super::{Got, PhotoMode, Pic};
use crate::house;
use crate::store::Backend;
use crate::theme;

/// One group: pictures with the same content, each with the folder it lives in (as the Drive
/// shows it to me) and whether I may bin it.
#[derive(Clone, Debug, Default)]
pub(in crate::home) struct Group {
    pub pics: Vec<(Pic, String, bool)>,
    /// Each copy's width and height in pixels (card 302: the tile's size line, as Look-alikes).
    pub px: Vec<(u64, u64)>,
    pub wasted: u64,
    /// The server's group key ("Keep all" marks it, card 302 B2).
    pub key: String,
    /// Per copy, from the server: its reason line and why it stays unticked (starred, in an album,
    /// edited, rated, its edits couldn't be checked, someone else's).
    pub info: Vec<(String, Option<String>)>,
    /// Card 319 S10: each copy's `v3` part from the server (null from an older server), the group's
    /// stamp and the list page (offset, hidden_offset) the answer came with: Keep sends all three
    /// back so the server checks the page the person saw.
    pub v3: Vec<Json>,
    pub stamp: String,
    pub page: (usize, usize),
}

impl Group {
    /// The folder of a copy other than `index` that I may only view ("Keep this one" would bin it).
    pub fn view_only_other(&self, index: usize) -> Option<&str> {
        self.pics.iter().enumerate().find(|(i, (_, _, bin))| *i != index && !bin).map(|(_, (_, f, _))| f.as_str())
    }
}

/// Asked for, and a page has come in: the whole library has no folder, so this marks one visit.
pub(super) const ALL: &str = "*";

/// Clear many covers at most this many shown groups (the server's own cap, one page).
pub(super) const MANY: usize = 100;

/// A copy's folder line (both tabs): a long path keeps its END, the part that differs between
/// copies ("…/Photos from 2025"; card 302: keeping the start showed "james/starba…" on every copy).
/// The full path is on hover and in Compare details.
pub(super) fn where_line(folder: &str) -> String {
    const MAX: usize = 26;
    let chars: Vec<char> = folder.chars().collect();
    if chars.len() <= MAX {
        return folder.to_string();
    }
    let mut out = String::new();
    for part in folder.rsplit('/') {
        let next = if out.is_empty() { part.to_string() } else { format!("{part}/{out}") };
        if next.chars().count() + 2 > MAX {
            break;
        }
        out = next;
    }
    if out.is_empty() {
        return format!("…{}", chars[chars.len() - (MAX - 1)..].iter().collect::<String>());
    }
    format!("…/{out}")
}

/// Paging shared by both tabs: the true total and how many groups the SERVER has sent (the next
/// page starts there, so a group binned on screen never makes the next page skip one).
#[derive(Default, Clone, Copy)]
pub(in crate::home) struct Paging {
    pub total: usize,
    pub sent: usize,
    pub asking: bool,
}

impl Paging {
    pub fn take(&mut self, v: &Json, got: usize) {
        self.total = v["total"].as_u64().unwrap_or(0) as usize;
        self.sent = v["offset"].as_u64().unwrap_or(0) as usize + got;
        self.asking = false;
    }
    pub fn more(&self) -> bool {
        self.sent < self.total
    }
}

#[derive(Default)]
pub(in crate::home) struct Dups {
    /// Whether this visit asked yet ([`ALL`]; None: not asked yet).
    pub asked: Option<String>,
    pub loaded: bool,
    /// The first page could not be loaded (card 331 B11): say so, never "empty".
    pub failed: bool,
    pub enabled: bool,
    /// The server is still putting back choices from the decisions file (card 332 S6c); the
    /// newest reply says.
    pub restoring: bool,
    pub wasted: u64,
    /// Held behind an Rc: drawing takes a cheap handle, not a copy of every group each frame.
    pub groups: Rc<Vec<Group>>,
    /// The same groups as Look-alike-style groups (first copy = the one kept), so Exact copies
    /// share the Keep details screens (keepui.rs) with Look-alikes. Index-for-index with `groups`.
    pub exact: Rc<Vec<super::lookalikes::LGroup>>,
    pub page: Paging,
    /// The grid's own list while the viewer shows a group from elsewhere: back on close.
    pub saved_pics: Option<super::PicList>,
    /// The tab: 0 Exact copies, 1 Look-alikes (card #199).
    pub tab: usize,
    pub look: super::lookalikes::Looks,
    /// Exact groups kept on purpose ("Keep all", card 302 B2) and whether their list is open.
    pub hidden: Vec<Group>,
    pub hidden_total: usize,
    pub show_hidden: bool,
    /// The last "Keep all": its key and ids, for the Undo bar, and when the bar goes.
    pub keep_all_undo: Option<(String, Vec<String>, f64)>,
    /// "Keep best in N groups" asked: the confirm box is open.
    pub confirm_many: bool,
    /// The preview requests that are out (keepui.rs); kept over a reset, as they are still out.
    pub previews_out: super::keepui::Places,
}

/// Card 332 S6c: the one notice line People, Exact copies and Look-alikes show while the server
/// says (`"restoring": true`) it is still putting back choices from the decisions file. Target
/// `<page>:restoring`.
pub(super) fn restoring_line(ui: &mut Ui, ctx: &egui::Context, page: &str) {
    let r = ui.label(RichText::new("Putting back your People choices…").size(house::NOTE).color(theme::text_dim()));
    house::target(ctx, &format!("{page}:restoring"), r.rect);
}

pub(super) fn human(b: u64) -> String {
    let (b, units) = (b as f64, ["B", "KB", "MB", "GB", "TB"]);
    let mut v = b;
    let mut i = 0;
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{} B", b as u64) } else { format!("{v:.1} {}", units[i]) }
}

impl Dups {
    /// Tab `tab`'s list could not be loaded (a 503 or no answer): it shows a plain message and a
    /// way to try again. A later page that fails leaves the groups already shown alone.
    pub fn failed_to_load(&mut self, tab: usize, _why: String) {
        let (loaded, failed, asking) = if tab == 0 {
            (self.loaded, &mut self.failed, &mut self.page.asking)
        } else {
            (self.look.loaded, &mut self.look.failed, &mut self.look.page.asking)
        };
        *asking = false;
        *failed = !loaded;
    }

    /// "Try again": ask for the tab's first page once more.
    fn retry(&mut self, tab: usize) {
        if tab == 0 {
            (self.failed, self.asked) = (false, None);
        } else {
            (self.look.failed, self.look.asked) = (false, None);
        }
    }

    /// One group as the server sends it.
    fn group_of(g: &Json) -> Group {
        Group {
            pics: PhotoMode::parse_pics(g)
                .into_iter()
                .zip(g["photos"].as_array().into_iter().flatten())
                .map(|(p, j)| (p, j["where"].as_str().unwrap_or("").to_string(), j["can_bin"].as_bool().unwrap_or(false)))
                .collect(),
            px: g["photos"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|j| (j["pixels"][0].as_u64().unwrap_or(0), j["pixels"][1].as_u64().unwrap_or(0)))
                .collect(),
            wasted: g["wasted"].as_u64().unwrap_or(0),
            key: g["key"].as_str().unwrap_or("").to_string(),
            info: g["photos"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|j| (j["reason"].as_str().unwrap_or("").to_string(), j["why_not"].as_str().map(str::to_string)))
                .collect(),
            v3: g["photos"].as_array().into_iter().flatten().map(|j| j["v3"].clone()).collect(),
            stamp: g["stamp"].as_str().unwrap_or("").to_string(),
            page: (0, 0),
        }
    }

    pub fn take(&mut self, folder: &str, v: &Json) {
        if self.asked.as_deref() != Some(folder) {
            return;
        }
        (self.loaded, self.failed) = (true, false);
        self.enabled = v["enabled"].as_bool().unwrap_or(false);
        self.restoring = v["restoring"].as_bool() == Some(true);
        self.wasted = v["wasted"].as_u64().unwrap_or(0);
        // Card 319 S10: the list page this answer is for (the server remembers its stamps per page).
        let at = (v["offset"].as_u64().unwrap_or(0) as usize, v["hidden_offset"].as_u64().unwrap_or(0) as usize);
        let of = |g: &Json| Group { page: at, ..Self::group_of(g) };
        let page: Vec<Group> = v["groups"].as_array().into_iter().flatten().map(of).collect();
        if v["offset"].as_u64().unwrap_or(0) == 0
            && let Some(h) = v["hidden"].as_array()
        {
            // The groups kept on purpose ("Keep all"), for the "Show again" list.
            self.hidden = h.iter().map(of).collect();
            self.hidden_total = v["hidden_total"].as_u64().unwrap_or(h.len() as u64) as usize;
        }
        let n = page.len();
        let groups = Rc::make_mut(&mut self.groups);
        if v["offset"].as_u64().unwrap_or(0) == 0 {
            groups.clear();
        }
        let exact = Rc::make_mut(&mut self.exact);
        if v["offset"].as_u64().unwrap_or(0) == 0 {
            exact.clear();
        }
        exact.extend(page.iter().map(super::lookalikes::LGroup::from_exact));
        groups.extend(page);
        self.page.take(v, n);
    }

    /// The server's preview for a group of either tab (Exact copies' keys start "x:").
    pub fn take_preview(&mut self, key: &str, sig: &str, v: &Json) {
        if key.starts_with("x:") {
            if let Some(g) = Rc::make_mut(&mut self.exact).iter_mut().find(|g| g.key == key && g.preview_for == sig) {
                g.preview = Some(super::keepdetails::Preview::parse(v));
            }
        } else {
            self.look.take_preview(key, sig, v);
        }
    }

    /// "Keep all" on Exact group `g`: it moves to the kept-on-purpose list; returns its key and ids
    /// for the server (and the Undo bar).
    pub fn keep_all(&mut self, g: usize) -> Option<(String, Vec<String>)> {
        let grp = self.groups.get(g)?;
        let (key, ids) = (grp.key.clone(), grp.pics.iter().map(|(p, _, _)| p.id.clone()).collect::<Vec<_>>());
        let grp = Rc::make_mut(&mut self.groups).remove(g);
        Rc::make_mut(&mut self.exact).remove(g);
        self.wasted = self.wasted.saturating_sub(grp.wasted);
        self.page.total = self.page.total.saturating_sub(1);
        self.page.sent = self.page.sent.saturating_sub(1);
        self.hidden.push(grp);
        self.hidden_total += 1;
        Some((key, ids))
    }

    /// "Show again" (or Undo): a kept-on-purpose group comes back to the list.
    pub fn show_again(&mut self, key: &str) -> Option<Vec<String>> {
        let i = self.hidden.iter().position(|h| h.key == key)?;
        let grp = self.hidden.remove(i);
        self.hidden_total = self.hidden_total.saturating_sub(1);
        let ids = grp.pics.iter().map(|(p, _, _)| p.id.clone()).collect();
        self.wasted += grp.wasted;
        self.page.total += 1;
        self.page.sent += 1;
        Rc::make_mut(&mut self.exact).push(super::lookalikes::LGroup::from_exact(&grp));
        Rc::make_mut(&mut self.groups).push(grp);
        Some(ids)
    }

    /// Clear many (card 302 B2, James 7 Dec): the shown Exact groups (at most [`MANY`]) that have
    /// something ticked to bin. Returns the keepmany body, the copies it bins and the bytes it frees.
    pub fn many(&self) -> Option<(Json, usize, u64)> {
        let (mut groups, mut n, mut bytes) = (Vec::new(), 0, 0);
        for g in self.exact.iter().take(MANY) {
            // Card 319 S10: a group on the v3 answer goes by its ticks (`exact{..}`, `bin`, `chosen`).
            if g.is_v3() {
                let bin = g.v3_bin();
                let Some(body) = g.v3_keep_body().filter(|_| !bin.is_empty()) else { continue };
                n += bin.len();
                bytes += g.v3_free();
                groups.push(body);
                continue;
            }
            let (Some(body), Some(_)) = (g.keep_body(g.preview.as_ref().map_or("", |p| p.etag.as_str())), g.best_id()) else { continue };
            n += g.bin_ids().len();
            bytes += g.pics.iter().filter(|p| p.ticked && !p.best && p.can_bin).map(|p| p.pic.size).sum::<u64>();
            groups.push(body);
        }
        (!groups.is_empty()).then(|| (serde_json::json!({ "groups": groups }), n, bytes))
    }

    /// What binning the ticked copies frees: the loaded groups' ticked copies (they follow the
    /// boxes), plus, for groups on pages not loaded yet, the server's own figure for them.
    pub fn ticked_free(&self) -> u64 {
        let loaded: u64 = self.exact.iter().map(|g| g.free()).sum();
        let loaded_all: u64 = self.groups.iter().map(|g| g.wasted).sum();
        loaded + self.wasted.saturating_sub(loaded_all)
    }

    /// How many groups Clear many covers now.
    pub fn many_groups(&self) -> usize {
        self.exact.iter().take(MANY).filter(|g| g.best_id().is_some() && !g.bin_ids().is_empty()).count()
    }

    /// Clear many's reply: the groups done leave the list; returns the toast and the one Undo body.
    pub fn take_many(&mut self, v: &Json) -> (String, Option<Json>) {
        let done = v["done"].as_array().cloned().unwrap_or_default();
        // A v3 group answers by the server's group key, an older one by the copy it kept.
        let gone: Vec<usize> = self
            .exact
            .iter()
            .enumerate()
            .filter(|(_, g)| {
                done.iter().any(|d| match d["keep"].as_str() {
                    Some(k) => g.best_id().is_some_and(|b| b == k),
                    None => !g.exact_key.is_empty() && d["key"].as_str() == Some(g.exact_key.as_str()),
                })
            })
            .map(|(i, _)| i)
            .collect();
        // v3 (rule 16): what stayed, in files, from each finished group's own count.
        let v3_done: Vec<&Json> = done.iter().filter(|d| d["keep"].is_null()).collect();
        let mut kept_files = 0u64;
        for d in &v3_done {
            let files = self.exact.iter().find(|g| d["key"].as_str() == Some(g.exact_key.as_str())).map_or(0, |g| g.v3_files());
            kept_files += files.saturating_sub(d["reply"]["binned"].as_array().map_or(0, Vec::len) as u64);
        }
        for &i in gone.iter().rev() {
            Rc::make_mut(&mut self.exact).remove(i);
            let g = Rc::make_mut(&mut self.groups).remove(i);
            self.wasted = self.wasted.saturating_sub(g.wasted);
            self.page.total = self.page.total.saturating_sub(1);
            self.page.sent = self.page.sent.saturating_sub(1);
        }
        let binned: usize = done.iter().map(|d| d["reply"]["binned"].as_array().map_or(0, Vec::len)).sum();
        let left: usize = done.iter().map(|d| d["reply"]["skipped"].as_array().map_or(0, Vec::len)).sum();
        let refused = v["refused"].as_array().map_or(0, Vec::len);
        let plural = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        let words = super::lookalikes::files_word;
        let mut t = if v3_done.is_empty() {
            format!("Kept the best copy in {}, moved {} to the bin.", plural(done.len(), "group", "groups"), plural(binned, "copy", "copies"))
        } else {
            // Exact copies' toast (card 319 S10): the same words as one group's Keep.
            format!("Kept {}. Moved {} to the Bin.", words(kept_files), words(binned as u64))
        };
        if left > 0 && v3_done.is_empty() {
            t.push_str(&format!(" {} kept: starred, in an album, edited, or not yours.", plural(left, "copy", "copies")));
        }
        if refused > 0 {
            t.push_str(&format!(" {} left as they were.", plural(refused, "group", "groups")));
        }
        let undo: Vec<Json> = done
            .iter()
            .map(|d| match d["keep"].is_null() {
                // v3: the server's own record of that Keep, by its id.
                true => serde_json::json!({"keep_id": d["reply"]["keep_id"], "binned": d["reply"]["binned"]}),
                false => serde_json::json!({"keep": d["keep"], "etag": d["reply"]["etag"], "keep_id": d["reply"]["keep_id"], "binned": d["reply"]["binned"]}),
            })
            .collect();
        (t, (!undo.is_empty()).then(|| serde_json::json!({ "groups": undo })))
    }

    pub fn reset(&mut self) {
        let (tab, previews_out) = (self.tab, self.previews_out.clone());
        *self = Dups { tab, previews_out, ..Dups::default() };
    }

    /// Keeps picture `index` of group `group`: the others are returned (to be binned) and the group goes.
    #[cfg(test)]
    pub fn keep(&mut self, group: usize, index: usize) -> Option<Vec<String>> {
        let g = self.groups.get(group)?;
        g.pics.get(index)?;
        if g.view_only_other(index).is_some() {
            return None;
        }
        let ids = g.pics.iter().enumerate().filter(|(i, _)| *i != index).map(|(_, (p, _, _))| p.id.clone()).collect();
        let g = Rc::make_mut(&mut self.groups).remove(group);
        self.wasted = self.wasted.saturating_sub(g.wasted);
        self.page.total = self.page.total.saturating_sub(1);
        self.page.sent = self.page.sent.saturating_sub(1);
        Some(ids)
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn test_state(&self) -> Json {
        serde_json::json!({
            "loaded": self.loaded, "enabled": self.enabled, "restoring": self.restoring, "wasted": self.wasted, "tab": self.tab, "look": self.look.test_state(),
            "total": self.page.total, "sent": self.page.sent, "more": self.page.more(), "viewer_saved": self.saved_pics.is_some(),
            // Card 319 S10: the Exact groups as the page draws them (ticks, tally, the v3 Keep body).
            "exact": self.exact.iter().map(|g| serde_json::json!({
                "key": g.exact_key, "button": g.is_v3().then(|| g.v3_button()), "tally": g.tally(), "keep_v3": g.is_v3().then(|| g.v3_keep_body()),
                "photos": g.pics.iter().map(|p| serde_json::json!({"id": p.pic.id, "name": p.pic.name, "ticked": p.ticked, "best": p.best,
                    "verdict": super::lookalikes::verdict(p).map(|v| v.1)})).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "groups": self.groups.iter().map(|g| serde_json::json!({
                "keep_note": (0..g.pics.len()).map(|i| g.view_only_other(i)).collect::<Vec<_>>(),
                "photos": g.pics.iter().map(|(p, f, b)| serde_json::json!({"id": p.id, "name": p.name, "folder": f, "size": p.size, "can_bin": b})).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })
    }
}

impl PhotoMode {
    /// Asks for the next page of one tab (0 Exact copies, 1 Look-alikes) from `offset`.
    pub(super) fn ask_dups(&mut self, ctx: &egui::Context, store: &Backend, tab: usize, offset: usize) {
        let all = ALL.to_string();
        if tab == 0 {
            self.dups.page.asking = true;
            get_or(
                ctx,
                store,
                &self.library_inbox,
                &format!("api/photos/duplicates?offset={offset}"),
                move |v| Got::Dups(all, v),
                |e| Got::ListFailed(0, e),
            );
        } else {
            self.dups.look.page.asking = true;
            get_or(
                ctx,
                store,
                &self.library_inbox,
                &format!("api/photos/lookalikes?offset={offset}"),
                move |v| Got::Looks(all, v),
                |e| Got::ListFailed(1, e),
            );
        }
    }

    /// The grid's own list comes back once the viewer over a group from elsewhere is closed.
    pub(super) fn restore_dups_pics(&mut self) {
        if self.viewer.is_none()
            && let Some(old) = self.dups.saved_pics.take()
        {
            self.pics = old;
        }
    }

    /// "Show next 100" under a tab's groups (its target: `<what>:more`).
    pub(super) fn more_button(ui: &mut Ui, what: &str, page: Paging) -> bool {
        if !page.more() {
            return false;
        }
        ui.add_space(house::S);
        // Greyed out while the next page is on its way; the label stays put (no hand-made loading text).
        let label = format!("Show next {}", (page.total - page.sent).min(100));
        let r = ui.add_enabled(!page.asking, house::secondary(&label));
        house::target(ui.ctx(), &format!("{what}:more"), r.rect);
        r.clicked()
    }

    /// The Duplicates tab: the whole library, whatever folder is open (card 218).
    /// The plain message when a tab's list could not be loaded, with "Try again".
    pub(super) fn load_failed(ui: &mut Ui, ctx: &egui::Context, what: &str, tab: usize, d: &mut Dups) {
        ui.label(RichText::new(format!("Couldn't load {what}. Try again.")).size(house::BODY).color(theme::text()));
        let r = ui.add(house::link("Try again"));
        house::target(ctx, &format!("dups:retry:{tab}"), r.rect);
        if r.clicked() {
            d.retry(tab);
        }
    }

    pub(super) fn dups_ui(&mut self, ui: &mut Ui, store: &Backend, _folder: &str) {
        let ctx = ui.ctx().clone();
        self.restore_dups_pics();
        if self.dups.asked.is_none() {
            self.dups.asked = Some(ALL.into());
            self.ask_dups(&ctx, store, 0, 0);
        }
        // Look-alikes are asked for only when their tab is opened.
        if self.dups.tab == 1 && self.dups.look.asked.is_none() {
            self.dups.look.asked = Some(ALL.into());
            self.ask_dups(&ctx, store, 1, 0);
        }
        house::page_title_row(ui, "dups", "Duplicates", |_| {});
        ui.add_space(house::S);
        // Two tabs (card #199): Exact copies (below) and Look-alikes (lookalikes.rs), each with its true total.
        let count = |loaded: bool, n: usize| if loaded { format!(" · {}", starbase_design::ui::thousands(n as u64)) } else { String::new() };
        let labels = [
            format!("Exact copies{}", count(self.dups.loaded, self.dups.page.total)),
            format!("Look-alikes{}", count(self.dups.look.loaded, self.dups.look.page.total)),
        ];
        house::tabs(ui, &mut self.dups.tab, &[labels[0].as_str(), labels[1].as_str()]);
        ui.add_space(house::S);
        // Card 332 S6c: the open tab's reply says choices are still being put back.
        if if self.dups.tab == 1 { self.dups.look.restoring } else { self.dups.restoring } {
            restoring_line(ui, &ctx, if self.dups.tab == 1 { "looks" } else { "exact" });
            ui.add_space(house::S);
        }
        if self.dups.tab == 1 {
            self.looks_ui(ui, store);
            return;
        }
        let dim = |t: String| RichText::new(t).size(house::BODY).color(theme::text_dim());
        if !self.dups.loaded {
            if self.dups.failed {
                Self::load_failed(ui, &ctx, "duplicates", 0, &mut self.dups);
            } else {
                ui.label(dim("Looking for duplicates…".into()));
            }
            return;
        }
        if !self.dups.enabled {
            ui.label(dim("Turn Photos on for a folder first (Photos tab).".into()));
            return;
        }
        if self.dups.groups.is_empty() && self.dups.hidden.is_empty() {
            ui.label(dim("No duplicates found.".into()));
            self.kept_note(&ctx, store);
            self.keep_all_note(&ctx, store);
            return;
        }
        self.mark_previews();
        // The same page line, group card and tile as Look-alikes (dupcard.rs, card 302).
        let line = if self.dups.groups.is_empty() {
            "No duplicates left to clear.".to_string()
        } else {
            super::dupcard::page_line(self.dups.page.total, self.dups.ticked_free())
        };
        let mut ask_many = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(line).size(house::BODY).color(theme::text()));
            // Clear many (James 7 Dec, Q3): Exact copies only, the groups shown (at most 100).
            let n = self.dups.many_groups();
            if n > 1 {
                let r = ui.add(house::secondary(&format!("Keep best in {} groups", starbase_design::ui::thousands(n as u64))));
                house::target(&ctx, "dups:many", r.rect);
                ask_many = r.clicked();
            }
        });
        if ask_many {
            self.dups.confirm_many = true;
        }
        ui.add_space(house::S);
        let exact = Rc::clone(&self.dups.exact);
        let (mut act, mut more, mut toggle, mut again, mut near) = (None, false, false, None, Vec::new());
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            (act, near) = self.dup_groups(ui, store, true, &exact);
            more = Self::more_button(ui, "dups", self.dups.page);
            again = self.kept_list(ui, &mut toggle);
        });
        drop(exact); // else the list would be copied to note what was asked
        self.send_previews(&ctx, store, true, &near);
        if toggle {
            self.dups.show_hidden = !self.dups.show_hidden;
        }
        if let Some(ids) = again.and_then(|k| self.dups.show_again(&k).map(|ids| (k, ids))) {
            post(&ctx, store, &self.library_inbox, "api/photos/duplicates/unkeepall", serde_json::json!({"key": ids.0, "ids": ids.1}));
        }
        if more {
            self.ask_dups(&ctx, store, 0, self.dups.page.sent);
        }
        if let Some(super::dupcard::Act::Secondary(g)) = act.and_then(|a| self.dup_act(&ctx, store, true, a))
            && let Some((key, ids)) = self.dups.keep_all(g)
        {
            // "Keep all": the group is kept on purpose and hidden, with Undo and a Show again list.
            post(&ctx, store, &self.library_inbox, "api/photos/duplicates/keepall", serde_json::json!({"key": key, "ids": ids}));
            let until = starbase_design::ui::Message::new(ctx.input(|i| i.time), "photos-keepall", "", Some("Undo")).until;
            self.dups.keep_all_undo = Some((key, ids, until));
        }
        self.many_confirm(&ctx, store);
        self.compare_ui(&ctx, store);
        self.kept_note(&ctx, store);
        self.keep_all_note(&ctx, store);
    }

    /// The groups kept on purpose, under the list: a link that opens them, each with "Show again".
    /// Returns the key of the group to show again.
    fn kept_list(&self, ui: &mut Ui, toggle: &mut bool) -> Option<String> {
        let d = &self.dups;
        if d.hidden.is_empty() {
            return None;
        }
        ui.add_space(house::S);
        let text = if d.show_hidden {
            "Hide groups kept on purpose".to_string()
        } else {
            format!("Show groups kept on purpose ({})", d.hidden_total.max(d.hidden.len()))
        };
        let r = ui.add(house::link(&text));
        house::target(ui.ctx(), "dups:hidden-link", r.rect);
        *toggle = r.clicked();
        let mut again = None;
        if d.show_hidden {
            for (hi, g) in d.hidden.iter().enumerate() {
                ui.horizontal(|ui| {
                    let names: Vec<String> = g.pics.iter().map(|(p, f, _)| format!("{} in {}", p.name, where_line(f))).collect();
                    ui.label(RichText::new(names.join(", ")).size(house::BODY).color(theme::text_dim()));
                    let r = ui.add(house::link("Show again"));
                    house::target(ui.ctx(), &format!("dups:show-again:{hi}"), r.rect);
                    if r.clicked() {
                        again = Some(g.key.clone());
                    }
                });
            }
        }
        again
    }

    /// The confirm box for "Keep best in N groups": how many groups and copies, the space
    /// freed, and that starred and album copies are kept. One Undo afterwards.
    fn many_confirm(&mut self, ctx: &egui::Context, store: &Backend) {
        if !self.dups.confirm_many {
            return;
        }
        let Some((body, n, bytes)) = self.dups.many() else {
            self.dups.confirm_many = false;
            return;
        };
        let groups = body["groups"].as_array().map_or(0, Vec::len);
        let v3 = body["groups"].as_array().is_some_and(|g| g.iter().any(|x| x["exact"].is_object()));
        let line = if v3 {
            // Card 319 S10: the ticks decide, a star or album moves to the kept copy, one copy always stays.
            format!(
                "Move {} to the Bin in {groups} groups, freeing {}. Every group keeps at least one copy, and stars and albums move to it. You can undo this.",
                super::lookalikes::files_word(n as u64),
                human(bytes)
            )
        } else {
            format!(
                "Keep the best copy in {groups} groups and move {n} {} to the bin, freeing {}. Starred copies and copies in an album are kept. You can undo this.",
                if n == 1 { "copy" } else { "copies" },
                human(bytes)
            )
        };
        let (answer, rects) = starbase_design::ui::confirm_dialog_at(ctx, theme::look(), "dups-many", "Clear many groups", &line, "Keep best");
        if let (Some(c), Some(k)) = (rects.first(), rects.get(1)) {
            house::target(ctx, "dups:many:cancel", *c);
            house::target(ctx, "dups:many:yes", *k);
        }
        match answer {
            starbase_design::ui::Confirm::Open => {}
            starbase_design::ui::Confirm::Cancel => self.dups.confirm_many = false,
            starbase_design::ui::Confirm::Yes => {
                self.dups.confirm_many = false;
                post_get(ctx, store, &self.library_inbox, "api/photos/duplicates/keepmany", body, Got::DupsKeptMany);
            }
        }
    }

    /// The bar after "Keep all": "Kept all copies of this picture · Undo".
    fn keep_all_note(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some((key, ids, until)) = self.dups.keep_all_undo.clone() else { return };
        let mut msg = Some(starbase_design::ui::Message {
            second: None,
            text: "Kept all copies of this picture".into(),
            action: Some("Undo".into()),
            owner: "photos-keepall".into(),
            until,
        });
        let out = starbase_design::ui::message_bar(ctx, theme::look(), &mut msg);
        house::name_message_targets(ctx, &out);
        if out.action_clicked {
            self.dups.keep_all_undo = None;
            if self.dups.show_again(&key).is_some() {
                post(ctx, store, &self.library_inbox, "api/photos/duplicates/unkeepall", serde_json::json!({"key": key, "ids": ids}));
            }
        } else if out.closed || msg.is_none() {
            self.dups.keep_all_undo = None;
        } else if let (Some(u), Some(m)) = (self.dups.keep_all_undo.as_mut(), msg) {
            u.2 = m.until;
        }
    }

    /// Opens picture `i` of a Duplicates group in the viewer: over the grid's own list when it is
    /// in it, else over the group's pictures, the grid's list put back when the viewer closes.
    pub(super) fn open_from_dups(&mut self, pics: Vec<Pic>, i: usize) {
        let id = &pics[i].id;
        if let Some(k) = self.pics.iter().position(|p| &p.id == id) {
            self.viewer = Some(super::Viewer::new(k, self.pics.len()));
        } else {
            self.viewer = Some(super::Viewer::new(i, pics.len()));
            let old = std::mem::replace(&mut self.pics, pics.into());
            self.dups.saved_pics.get_or_insert(old);
        }
        self.info_detail = None;
    }

    /// Keeps one picture of a group through the same Keep call as Look-alikes (card 288): the
    /// details go into the kept copy, the others go to the bin, and the toast offers Undo. Only the
    /// test hook calls this now: on screen it is "Make best copy" then "Keep best, bin N" (card 302).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // only the wasm test hook calls it now
    pub(super) fn keep_dup(&mut self, ctx: &egui::Context, store: &Backend, group: usize, index: usize) {
        if self.dups.groups.get(group).is_none_or(|g| g.view_only_other(index).is_some()) {
            return;
        }
        let Some(g) = Rc::make_mut(&mut self.dups.exact).get_mut(group) else { return };
        // The preview's etag only counts while the preview is for this very copy.
        let fresh = g.pics.get(index).is_some_and(|p| p.best);
        g.make_best(index);
        let etag = g.preview.as_ref().filter(|_| fresh).map_or("", |p| p.etag.as_str()).to_string();
        for p in g.pics.iter_mut().filter(|p| !p.best) {
            p.ticked = p.can_bin;
        }
        if let (Some(mut body), Some(keep)) = (g.keep_body(&etag), g.best_id()) {
            // Exact copies: the server proves every copy byte-identical before binning it.
            body["exact"] = serde_json::json!(true);
            post_get(ctx, store, &self.library_inbox, "api/photos/duplicates/keep", body, move |v| Got::DupKept(keep, v));
        }
    }
}

#[cfg(test)]
#[path = "dups_exact_tests.rs"]
mod exact_tests;

#[cfg(test)]
#[path = "compare_exact_tests.rs"]
mod exact_cmp_tests;

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use egui::vec2;
    use egui_kittest::kittest::Queryable;

    fn group(bins: &[bool]) -> Json {
        let photos: Vec<Json> = bins
            .iter()
            .enumerate()
            .map(|(i, b)| serde_json::json!({"id": format!("p{i}"), "name": format!("p{i}.jpg"), "size": 10, "where": format!("F{i}"), "can_bin": b}))
            .collect();
        serde_json::json!({"key": "k", "wasted": 10, "photos": photos})
    }

    #[test]
    fn pages_append_and_keep_counts_from_what_the_server_sent() {
        let mut d = Dups { asked: Some(ALL.into()), ..Dups::default() };
        d.take(
            ALL,
            &serde_json::json!({"enabled": true, "wasted": 30, "total": 3, "offset": 0, "groups": [group(&[true, true]), group(&[true, true])]}),
        );
        assert_eq!((d.groups.len(), d.page.sent, d.page.total, d.page.more()), (2, 2, 3, true));
        assert_eq!(d.groups[0].pics[1].1, "F1");
        // Binning one on screen: the next page must start at the first group not yet sent.
        assert!(d.keep(0, 0).is_some());
        assert_eq!((d.page.sent, d.page.total, d.wasted), (1, 2, 20));
        d.take(ALL, &serde_json::json!({"enabled": true, "wasted": 20, "total": 2, "offset": 1, "groups": [group(&[true, true])]}));
        assert_eq!((d.groups.len(), d.page.more()), (2, false));
    }

    #[test]
    fn keep_is_refused_while_another_copy_is_view_only() {
        let mut d = Dups { asked: Some(ALL.into()), ..Dups::default() };
        d.take(ALL, &serde_json::json!({"enabled": true, "total": 1, "offset": 0, "groups": [group(&[true, false])]}));
        assert_eq!(d.groups[0].view_only_other(0), Some("F1"));
        assert_eq!(d.groups[0].view_only_other(1), None);
        assert!(d.keep(0, 0).is_none());
        assert!(d.keep(0, 1).is_some());
    }

    #[test]
    fn long_folders_keep_their_end() {
        assert_eq!(where_line("ann/Trip"), "ann/Trip");
        assert_eq!(where_line("james/starbase/Photos/Phone/Photos from 2025"), "…/Phone/Photos from 2025");
        assert_eq!(where_line("a/b/c/Summer holiday in Wales/Day 2"), "…/Day 2");
        let w = where_line("x/A folder name far longer than any tile is wide");
        assert!(w.starts_with('…') && w.ends_with("is wide") && w.chars().count() == 26, "{w}");
        // File names: shortened in the middle, the extension kept.
        let n = super::super::dupcard::name_line("IMG_20260102_101206_very_long_burst_0001.HEIC");
        assert!(n.contains('…') && n.ends_with("0001.HEIC") && n.starts_with("IMG_2026") && n.chars().count() == 26, "{n}");
    }

    // ---- card 288: both tabs show what Keep keeps, from the same shared code (keepui.rs) ----

    fn preview_json() -> Json {
        serde_json::json!({
            "copies": [
                {"id": "p0", "folder": "james/A", "d": {"taken": "2019-06-01T14:03:00"}},
                {"id": "p1", "folder": "james/B", "d": {"taken": "2019-06-01T14:03:00", "caption": "Bikes"}}
            ],
            "new": {"taken": "2019-06-01T14:03:00", "caption": "Bikes"},
            "added": [{"field": "caption", "from": "james/B", "replaced": false, "count": 1}],
            "say": "Added caption", "etag": "t1", "writable": true
        })
    }

    pub(super) fn harness(p: PhotoMode) -> egui_kittest::Harness<'static, PhotoMode> {
        let store = Backend::default();
        let mut h = egui_kittest::Harness::builder()
            .with_size(vec2(900.0, 700.0))
            .with_accessibility_check(false)
            .build_ui_state(move |ui, p: &mut PhotoMode| p.dups_ui(ui, &store, ""), p);
        crate::fonts::install();
        h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
        theme::install(&h.ctx);
        h
    }

    pub(super) fn base(tab: usize) -> PhotoMode {
        let mut p = PhotoMode::default();
        p.dups.tab = tab;
        p.dups.asked = Some(ALL.into());
        p.dups.look.asked = Some(ALL.into());
        p
    }

    /// Card 331 B11: a list that could not be loaded says so (and offers Try again), never an
    /// empty list or an endless "Looking for ...".
    #[test]
    fn kittest_a_list_that_could_not_load_says_so_and_never_shows_empty() {
        for (tab, words) in [(0, "Couldn't load duplicates. Try again."), (1, "Couldn't load look-alikes. Try again.")] {
            let mut p = base(tab);
            p.dups.failed_to_load(tab, "server said 503".into());
            let mut h = harness(p);
            h.run_steps(3);
            assert!(h.query_by_label(words).is_some(), "tab {tab}: the plain message");
            assert!(h.query_by_label_contains("No duplicates found").is_none() && h.query_by_label_contains("No look-alikes found").is_none());
            assert!(h.query_by_label_contains("Looking for").is_none(), "tab {tab}: not waiting for ever");
            h.get_by_label("Try again").click();
            h.run_steps(3);
            let (failed, asked) = if tab == 0 {
                (h.state().dups.failed, h.state().dups.asked.is_some())
            } else {
                (h.state().dups.look.failed, h.state().dups.look.asked.is_some())
            };
            assert!(!failed, "tab {tab}: Try again clears the message");
            let _ = asked;
        }
    }

    #[test]
    fn kittest_exact_copies_show_the_keep_details_box() {
        let mut p = base(0);
        p.dups.take(ALL, &serde_json::json!({"enabled": true, "wasted": 10, "offset": 0, "total": 1, "groups": [group(&[true, true])]}));
        let sig = p.dups.exact[0].keep_body("").unwrap().to_string();
        let g = &mut Rc::make_mut(&mut p.dups.exact)[0];
        g.preview_for = sig;
        g.preview = Some(super::super::keepdetails::Preview::parse(&preview_json()));
        let mut h = harness(p);
        h.run_steps(3);
        assert!(h.query_by_label_contains("Compare details").is_some(), "Exact copies: Compare details link");
        assert!(h.query_by_label_contains("Keeping adds").is_some(), "Exact copies: what Keep adds");
    }

    #[test]
    fn kittest_look_alikes_show_the_keep_details_box() {
        let mut p = base(1);
        let photos = serde_json::json!([
            {"id": "p0", "name": "a.jpg", "size": 10, "where": "A", "can_bin": true, "best": true},
            {"id": "p1", "name": "b.jpg", "size": 10, "where": "B", "can_bin": true, "ticked": true}
        ]);
        p.dups.look.take(
            ALL,
            &serde_json::json!({"enabled": true, "offset": 0, "total": 1, "groups": [{"key": "k", "kind": "x", "stamp": "s1", "photos": photos}]}),
        );
        let g = &mut Rc::make_mut(&mut p.dups.look.groups)[0];
        g.preview_for = g.keep_body("").unwrap().to_string();
        g.preview = Some(super::super::keepdetails::Preview::parse(&preview_json()));
        let mut h = harness(p);
        h.run_steps(3);
        assert!(h.query_by_label_contains("Compare details").is_some(), "Look-alikes: Compare details link");
        assert!(h.query_by_label_contains("Keeping adds").is_some(), "Look-alikes: what Keep adds");
    }

    #[test]
    fn a_detail_row_no_copy_has_is_left_out() {
        use super::super::keepdetails::{Preview, rows};
        // Only a date and a caption anywhere: place and camera rows (empty for every copy) are left out.
        let p = Preview::parse(&preview_json());
        assert_eq!(rows(Some(&p)), vec!["date"]);
        assert!(rows(None).is_empty());
        // A place on just one copy keeps the place row for all (rows line up across tiles).
        let mut j = preview_json();
        j["copies"][1]["d"]["lat"] = 51.885.into();
        j["copies"][1]["d"]["lon"] = (-1.758).into();
        assert_eq!(rows(Some(&Preview::parse(&j))), vec!["date", "place"]);
    }

    // ---- card 302: one group card and one tile for both tabs (dupcard.rs) ----

    const LINE: &str = "groups across your Photos folders · binning the ticked copies frees";

    pub(super) fn exact_page(n: usize, folders: &[&str]) -> Json {
        let groups: Vec<Json> = (0..n)
            .map(|g| {
                let photos: Vec<Json> = folders
                    .iter()
                    .enumerate()
                    .map(|(i, f)| serde_json::json!({"id": format!("g{g}p{i}"), "name": format!("IMG_{}.jpg", i + 1), "size": 1000, "where": f, "can_bin": true, "pixels": [4000, 3000]}))
                    .collect();
                serde_json::json!({"key": format!("k{g}"), "wasted": 2000, "photos": photos})
            })
            .collect();
        serde_json::json!({"enabled": true, "wasted": 5_368_709_120u64, "offset": 0, "total": 1642, "groups": groups})
    }

    fn exact(n: usize, folders: &[&str]) -> egui_kittest::Harness<'static, PhotoMode> {
        let mut p = base(0);
        p.dups.take(ALL, &exact_page(n, folders));
        let mut h = harness(p);
        h.run_steps(3);
        h
    }

    fn looks(free: u64, preview: Option<Json>) -> egui_kittest::Harness<'static, PhotoMode> {
        let mut p = base(1);
        let photos = serde_json::json!([
            {"id": "p0", "name": "a.jpg", "size": 10, "where": "james/A", "can_bin": true, "best": true, "pixels": [800, 600]},
            {"id": "p1", "name": "b.jpg", "size": 10, "where": "james/B", "can_bin": true, "ticked": true, "pixels": [400, 300]}
        ]);
        p.dups.look.take(
            ALL,
            &serde_json::json!({"enabled": true, "ai_tags": "on", "offset": 0, "total": 1886, "free": free, "groups": [{"key": "k", "kind": "Smaller copies", "stamp": "s1", "photos": photos}]}),
        );
        if let Some(pv) = preview {
            let g = &mut Rc::make_mut(&mut p.dups.look.groups)[0];
            g.preview_for = g.keep_body("").unwrap().to_string();
            g.preview = Some(super::super::keepdetails::Preview::parse(&pv));
        }
        let mut h = harness(p);
        h.run_steps(3);
        h
    }

    /// Two copies with the same date and nothing for Keep to add.
    fn same_preview() -> Json {
        serde_json::json!({
            "copies": [
                {"id": "p0", "folder": "james/A", "d": {"taken": "2019-06-01T14:03:00", "lat": 51.885, "lon": -1.758, "make": "Canon", "model": "EOS"}},
                {"id": "p1", "folder": "james/B", "d": {"taken": "2019-06-01T14:03:00", "lat": 51.885, "lon": -1.758, "make": "Canon", "model": "EOS"}}
            ],
            "new": {"taken": "2019-06-01T14:03:00"}, "added": [], "etag": "t1", "writable": true
        })
    }

    #[test]
    fn kittest_exact_group_has_keep_best_and_a_best_copy() {
        let h = exact(1, &["A", "B", "C"]);
        assert!(h.query_by_label("Keep best, bin 2").is_some(), "Exact copies: the group's Keep button");
        assert!(h.query_by_label_contains("Best copy").is_some(), "Exact copies: the Best copy badge");
        assert!(h.query_by_label("Same picture in 3 folders").is_some(), "Exact copies: the title");
        assert_eq!(h.query_all_by_label("4000 × 3000 · 1000 B").count(), 3, "size line on each tile: pixels and size, no date");
    }

    #[test]
    fn kittest_no_keep_this_one_anywhere() {
        let h = exact(2, &["A", "B", "C"]);
        assert!(h.query_by_label_contains("Keep this one").is_none());
    }

    #[test]
    fn kittest_make_best_copy_moves_the_badge_and_keeps_the_count() {
        let mut h = exact(1, &["A", "B", "C"]);
        h.get_by_label("Make this the best copy: IMG_2.jpg in B").click();
        h.run_steps(3);
        assert!(h.query_by_label("Make this the best copy: IMG_2.jpg in B").is_none(), "tile 2 is the best copy now");
        assert!(h.query_by_label("Make this the best copy: IMG_1.jpg in A").is_some(), "tile 1 is not");
        assert!(h.state().dups.exact[0].pics[1].best && !h.state().dups.exact[0].pics[0].best);
        assert!(h.query_by_label("Keep best, bin 2").is_some(), "still two copies to bin");
    }

    #[test]
    fn kittest_a_long_folder_shows_its_end() {
        let h = exact(1, &["a/b/c/Summer holiday in Wales/Day 2", "B"]);
        assert!(h.query_by_label("…/Day 2").is_some(), "the end of the path is shown");
    }

    #[test]
    fn kittest_look_alike_tile_shows_its_file_name() {
        let h = looks(1, None);
        assert!(h.query_by_label("a.jpg").is_some() && h.query_by_label("b.jpg").is_some());
    }

    #[test]
    fn kittest_both_tabs_share_the_page_line_with_server_totals() {
        let h = exact(1, &["A", "B"]);
        assert!(h.query_by_label(&format!("1,642 {LINE} 5.0 GB")).is_some(), "Exact copies: server total, commas");
        assert!(h.query_by_label_contains("Exact copies · 1,642").is_some(), "tab label with commas");
        // Look-alikes: the server's free over EVERY group (1 GB), not the loaded group's 10 B.
        let h = looks(1_073_741_824, None);
        assert!(h.query_by_label(&format!("1,886 {LINE} 1.0 GB")).is_some(), "Look-alikes: server total");
        assert!(h.query_by_label_contains("Look-alikes · 1,886").is_some());
    }

    #[test]
    fn kittest_details_box_only_when_it_has_news() {
        let mut p = base(0);
        p.dups.take(ALL, &exact_page(1, &["A", "B"]));
        let pv = {
            let mut j = same_preview();
            j["copies"][0]["id"] = "g0p0".into();
            j["copies"][1]["id"] = "g0p1".into();
            j
        };
        let sig = p.dups.exact[0].keep_body("").unwrap().to_string();
        let g = &mut Rc::make_mut(&mut p.dups.exact)[0];
        g.preview_for = sig;
        g.preview = Some(super::super::keepdetails::Preview::parse(&pv));
        let mut h = harness(p);
        h.run_steps(3);
        assert!(h.query_by_label_contains("Compare details").is_none(), "Exact copies, nothing to add: no box");
        assert!(h.query_by_label_contains("Same date, place and camera").is_none());
        let h = looks(1, Some(same_preview()));
        assert!(h.query_by_label("Same date, place and camera on every copy.").is_some(), "Look-alikes: the dim line");
        assert!(h.query_by_label("Compare details").is_some());
    }

    #[test]
    fn kittest_the_details_line_reads_every_copy_not_only_the_ticked_ones() {
        // Card 319 S0: James's group. The ticked copies agree, but an unticked copy (in `all`) has
        // no date and no camera: the page must not say "Same ... on every copy".
        let mut pv = same_preview();
        pv["all"] = serde_json::json!([
            pv["copies"][0].clone(),
            pv["copies"][1].clone(),
            {"id": "p2", "folder": "james/C", "d": {"lat": 51.885, "lon": -1.758}}
        ]);
        let h = looks(1, Some(pv));
        assert!(h.query_by_label_contains("Same date, place and camera").is_none(), "the line over-claimed");
        assert!(h.query_by_label("Date and camera: on 2 of 3 copies only.").is_some());
        // The positive control: every copy has all three and they agree.
        let mut pv = same_preview();
        pv["all"] = pv["copies"].clone();
        let h = looks(1, Some(pv));
        assert!(h.query_by_label("Same date, place and camera on every copy.").is_some());
        // Nothing recorded in any file.
        let pv = serde_json::json!({"copies": [{"id": "p0", "folder": "james/A", "d": {}}, {"id": "p1", "folder": "james/B", "d": {}}],
            "new": {}, "added": [], "etag": "t1", "writable": true});
        let h = looks(1, Some(pv));
        assert!(h.query_by_label("Date, place and camera: not recorded in any file.").is_some());
    }

    #[test]
    fn kittest_tile_controls_have_names_per_copy() {
        let h = exact(1, &["james/A", "james/B"]);
        let _ = h.get_by_label("Bin this copy: IMG_2.jpg in B");
        let _ = h.get_by_label("Open IMG_1.jpg in A");
        let h = looks(1, None);
        let _ = h.get_by_label("Bin this copy: b.jpg in B");
        let _ = h.get_by_label("Make this the best copy: b.jpg in B");
    }

    #[test]
    fn kittest_groups_off_screen_are_not_drawn() {
        let mut h = exact(100, &["A", "B"]);
        h.run_steps(3);
        let drawn = h.query_all_by_label_contains("Open IMG_").count();
        assert!(drawn > 0 && drawn < 20, "only the visible groups' tiles are drawn: {drawn} of 200");
        // Only visible tiles ask for thumbnails (the asking set holds ids of drawn tiles only).
        let asked: Vec<String> = h.state().asking.iter().map(|k| k.0.clone()).collect();
        assert!(asked.iter().all(|id| id.starts_with("g0p") || id.starts_with("g1p") || id.starts_with("g2p")), "{asked:?}");
    }

    // ---- card 302 B2: best copy reason, Keep all, clear many ----

    fn page_with(photos: Json, hidden: Json) -> PhotoMode {
        let mut p = base(0);
        let n = hidden.as_array().map_or(0, Vec::len);
        p.dups.take(
            ALL,
            &serde_json::json!({"enabled": true, "wasted": 2000, "offset": 0, "total": 1, "groups": [{"key": "h1", "wasted": 2000, "photos": photos}],
                "hidden": hidden, "hidden_total": n}),
        );
        p
    }

    fn three(why: Option<&str>) -> Json {
        serde_json::json!([
            {"id": "p0", "name": "IMG_1.jpg", "size": 1000, "where": "james/A", "can_bin": true, "best": true, "reason": "Has place"},
            {"id": "p1", "name": "IMG_2.jpg", "size": 1000, "where": "james/B", "can_bin": true, "reason": "Same file", "why_not": why},
            {"id": "p2", "name": "IMG_3.jpg", "size": 1000, "where": "james/C", "can_bin": true, "reason": "Same file"}
        ])
    }

    fn run(p: PhotoMode) -> egui_kittest::Harness<'static, PhotoMode> {
        let mut h = harness(p);
        h.run_steps(3);
        h
    }

    #[test]
    fn kittest_best_copy_says_why_from_the_server() {
        let h = run(page_with(three(None), serde_json::json!([])));
        assert!(h.query_by_label("Same picture in 3 folders").is_some());
        assert!(h.query_by_label("Has place").is_some(), "the best copy's reason line");
        assert_eq!(h.query_all_by_label("Same file").count(), 2);
    }

    #[test]
    fn kittest_a_starred_copy_is_kept_and_says_so() {
        let h = run(page_with(three(Some("Starred, so it is kept")), serde_json::json!([])));
        assert!(h.query_by_label("Starred, so it is kept").is_some(), "the starred copy says why it is kept");
        assert!(h.query_by_label("Keep best, bin 1").is_some(), "only the plain copy is binned");
        assert_eq!(h.state().dups.exact[0].bin_ids(), vec!["p2".to_string()]);
    }

    #[test]
    fn kittest_keep_all_hides_the_group_and_undo_brings_it_back() {
        let mut h = run(page_with(three(None), serde_json::json!([])));
        h.get_by_label("Keep all").click();
        h.run_steps(3);
        assert!(h.state().dups.groups.is_empty() && h.state().dups.exact.is_empty(), "the group is hidden");
        assert!(h.query_by_label("Kept all copies of this picture").is_some());
        assert!(h.query_by_label("Same picture in 3 folders").is_none());
        h.get_by_label("Undo").click();
        h.run_steps(3);
        assert_eq!(h.state().dups.groups.len(), 1, "Undo brings the group back");
        assert!(h.query_by_label("Same picture in 3 folders").is_some());
    }

    #[test]
    fn kittest_show_again_lists_groups_kept_on_purpose() {
        let hidden = serde_json::json!([{"key": "h2", "wasted": 1000, "photos": [
            {"id": "q0", "name": "dog.jpg", "size": 1000, "where": "james/X", "can_bin": true, "best": true},
            {"id": "q1", "name": "dog.jpg", "size": 1000, "where": "james/Y", "can_bin": true}]}]);
        let mut h = run(page_with(three(None), hidden));
        h.get_by_label("Show groups kept on purpose (1)").click();
        h.run_steps(3);
        h.get_by_label("Show again").click();
        h.run_steps(3);
        assert_eq!(h.state().dups.groups.len(), 2, "the kept group is back in the list");
        assert!(h.state().dups.hidden.is_empty());
    }

    #[test]
    fn kittest_clear_many_confirms_count_and_space_then_one_undo() {
        let mut h = exact(3, &["A", "B"]);
        h.get_by_label("Keep best in 3 groups").click();
        h.run_steps(3);
        let _ = h.get_by_label_contains("Keep the best copy in 3 groups and move 3 copies to the bin, freeing 2.9 KB.");
        let _ = h.get_by_label_contains("Starred copies and copies in an album are kept.");
        h.get_by_label("Cancel").click();
        h.run_steps(3);
        assert!(!h.state().dups.confirm_many && h.state().dups.groups.len() == 3, "Cancel changes nothing");
        // The server's answer: two groups done, one refused. They leave the list, one Undo for both.
        let reply = serde_json::json!({"done": [
            {"keep": "g0p0", "reply": {"binned": [{"id": "g0p1"}], "etag": "e0", "keep_id": "k0"}},
            {"keep": "g1p0", "reply": {"binned": [{"id": "g1p1"}], "etag": "e1", "keep_id": "k1"}}],
            "refused": [{"keep": "g2p0", "error": "x"}]});
        let (text, undo) = h.state_mut().dups.take_many(&reply);
        assert_eq!(h.state().dups.groups.len(), 1, "the groups done are gone");
        assert!(text.starts_with("Kept the best copy in 2 groups, moved 2 copies to the bin.") && text.contains("1 group left"), "{text}");
        let undo = undo.unwrap();
        assert_eq!(undo["groups"].as_array().unwrap().len(), 2, "one Undo puts back every group: {undo}");
        assert_eq!(undo["groups"][1]["keep_id"], "k1");
    }

    #[test]
    fn clear_many_sends_only_the_shown_groups_at_most_100() {
        let mut d = Dups { asked: Some(ALL.into()), ..Dups::default() };
        d.take(ALL, &exact_page(150, &["A", "B"]));
        let (body, n, bytes) = d.many().unwrap();
        assert_eq!((body["groups"].as_array().unwrap().len(), n, bytes), (100, 100, 100_000));
        assert_eq!(d.many_groups(), 100);
        assert_eq!(body["groups"][0]["keep"], "g0p0");
        assert_eq!(body["groups"][0]["others"], serde_json::json!(["g0p1"]));
    }

    #[test]
    fn kittest_header_total_is_only_the_ticked_copies_and_follows_the_boxes() {
        // The group's server "wasted" is 2000 (every non-best copy); the starred copy is kept and
        // not ticked, so only IMG_3 (1000 B) is going to the bin (James 8 Dec).
        let mut h = run(page_with(three(Some("Starred, so it is kept")), serde_json::json!([])));
        assert!(
            h.query_by_label("1 group across your Photos folders · binning the ticked copies frees 1000 B").is_some(),
            "header counts only the ticked copy"
        );
        h.get_by_label("Bin this copy: IMG_3.jpg in C").click();
        h.run_steps(3);
        assert!(h.query_by_label_contains("binning the ticked copies frees 0 B").is_some(), "unticked: nothing frees");
        h.get_by_label("Bin this copy: IMG_3.jpg in C").click();
        h.run_steps(3);
        assert!(h.query_by_label_contains("binning the ticked copies frees 1000 B").is_some(), "ticked again: back");
    }

    #[test]
    fn kittest_keep_best_in_all_counts_only_groups_with_something_ticked() {
        let mut h = exact(3, &["A", "B"]);
        let _ = h.get_by_label("Keep best in 3 groups");
        assert!(h.query_by_label_contains("shown groups").is_none());
        h.get_by_label("Keep best in 3 groups").click();
        h.run_steps(3);
        let _ = h.get_by_label_contains("Keep the best copy in 3 groups and move 3 copies");
    }
}

#[cfg(test)]
#[path = "lookalikes_header_tests.rs"]
mod header_tests;
#[cfg(test)]
#[path = "dups_restoring_tests.rs"]
mod restoring_tests;
#[cfg(test)]
#[path = "lookalikes_tile_tests.rs"]
mod tile_tests;
#[cfg(test)]
#[path = "lookalike_v3_tests.rs"]
mod v3_tests;
#[cfg(test)]
#[path = "lookalike_words_tests.rs"]
mod words_tests;
#[cfg(test)]
#[path = "lookalike_wrap_tests.rs"]
mod wrap_tests;
