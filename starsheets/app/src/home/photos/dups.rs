//! Photos > Duplicates: pictures with exactly the same content, side by side in groups (the shared
//! card and tile: dupcard.rs). "Keep best, bin N" moves the ticked copies to the bin (the Drive's own bin, so Undo works). The server side is
//! `GET /api/photos/duplicates` (crates/server/src/photos/routes.rs). Both tabs look at the whole
//! library (card 218): every folder Photos is on for, whatever folder is open, 100 groups at a time.

use std::rc::Rc;

use egui::{RichText, Ui};
use serde_json::Value as Json;

use super::albums::{get, post_get};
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
    #[cfg_attr(not(test), allow(dead_code))] // read by the unit-test Keep
    pub wasted: u64,
}

impl Group {
    /// The folder of a copy other than `index` that I may only view ("Keep this one" would bin it).
    pub fn view_only_other(&self, index: usize) -> Option<&str> {
        self.pics.iter().enumerate().find(|(i, (_, _, bin))| *i != index && !bin).map(|(_, (_, f, _))| f.as_str())
    }
}

/// Asked for, and a page has come in: the whole library has no folder, so this marks one visit.
pub(super) const ALL: &str = "*";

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
    pub enabled: bool,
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
    pub fn take(&mut self, folder: &str, v: &Json) {
        if self.asked.as_deref() != Some(folder) {
            return;
        }
        self.loaded = true;
        self.enabled = v["enabled"].as_bool().unwrap_or(false);
        self.wasted = v["wasted"].as_u64().unwrap_or(0);
        let page: Vec<Group> = v["groups"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|g| Group {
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
            })
            .collect();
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

    pub fn reset(&mut self) {
        let tab = self.tab;
        *self = Dups { tab, ..Dups::default() };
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

    #[cfg(target_arch = "wasm32")]
    pub fn test_state(&self) -> Json {
        serde_json::json!({
            "loaded": self.loaded, "enabled": self.enabled, "wasted": self.wasted, "tab": self.tab, "look": self.look.test_state(),
            "total": self.page.total, "sent": self.page.sent, "more": self.page.more(), "viewer_saved": self.saved_pics.is_some(),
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
            get(ctx, store, &self.library_inbox, &format!("api/photos/duplicates?offset={offset}"), move |v| Got::Dups(all, v));
        } else {
            self.dups.look.page.asking = true;
            get(ctx, store, &self.library_inbox, &format!("api/photos/lookalikes?offset={offset}"), move |v| Got::Looks(all, v));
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
        if self.dups.tab == 1 {
            self.looks_ui(ui, store);
            return;
        }
        let dim = |t: String| RichText::new(t).size(house::BODY).color(theme::text_dim());
        if !self.dups.loaded {
            ui.label(dim("Looking for duplicates…".into()));
            return;
        }
        if !self.dups.enabled {
            ui.label(dim("Turn Photos on for a folder first (Photos tab).".into()));
            return;
        }
        if self.dups.groups.is_empty() {
            ui.label(dim("No duplicates found.".into()));
            return;
        }
        self.ask_previews(&ctx, store);
        // The same page line, group card and tile as Look-alikes (dupcard.rs, card 302).
        ui.label(RichText::new(super::dupcard::page_line(self.dups.page.total, self.dups.wasted)).size(house::BODY).color(theme::text()));
        ui.add_space(house::S);
        let exact = Rc::clone(&self.dups.exact);
        let (mut act, mut more) = (None, false);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            act = self.dup_groups(ui, store, true, &exact);
            more = Self::more_button(ui, "dups", self.dups.page);
        });
        if more {
            self.ask_dups(&ctx, store, 0, self.dups.page.sent);
        }
        if let Some(a) = act {
            self.dup_act(&ctx, store, true, a);
        }
        self.compare_ui(&ctx);
        self.kept_note(&ctx, store);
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
mod tests {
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

    fn harness(p: PhotoMode) -> egui_kittest::Harness<'static, PhotoMode> {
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

    fn base(tab: usize) -> PhotoMode {
        let mut p = PhotoMode::default();
        p.dups.tab = tab;
        p.dups.asked = Some(ALL.into());
        p.dups.look.asked = Some(ALL.into());
        p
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
        p.dups
            .look
            .take(ALL, &serde_json::json!({"enabled": true, "offset": 0, "total": 1, "groups": [{"key": "k", "kind": "x", "photos": photos}]}));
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

    fn exact_page(n: usize, folders: &[&str]) -> Json {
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
            &serde_json::json!({"enabled": true, "ai_tags": "on", "offset": 0, "total": 1886, "free": free, "groups": [{"key": "k", "kind": "Smaller copies", "photos": photos}]}),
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
                {"id": "p0", "folder": "james/A", "d": {"taken": "2019-06-01T14:03:00"}},
                {"id": "p1", "folder": "james/B", "d": {"taken": "2019-06-01T14:03:00"}}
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
        h.get_by_label("Make best copy: IMG_2.jpg in B").click();
        h.run_steps(3);
        assert!(h.query_by_label("Make best copy: IMG_2.jpg in B").is_none(), "tile 2 is the best copy now");
        assert!(h.query_by_label("Make best copy: IMG_1.jpg in A").is_some(), "tile 1 is not");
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
    fn kittest_tile_controls_have_names_per_copy() {
        let h = exact(1, &["james/A", "james/B"]);
        let _ = h.get_by_label("Bin this copy: IMG_2.jpg in B");
        let _ = h.get_by_label("Open IMG_1.jpg in A");
        let h = looks(1, None);
        let _ = h.get_by_label("Bin this copy: b.jpg in B");
        let _ = h.get_by_label("Make best copy: b.jpg in B");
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
}
