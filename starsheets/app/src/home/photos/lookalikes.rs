//! Photos > Duplicates > Look-alikes (card #199 PR-b): smaller, re-saved, turned and edited
//! copies of a picture, grouped around a best copy. Server: `GET /api/photos/lookalikes`
//! (crates/server/src/photos/lookalike_route.rs). Ticked copies go to the Drive's bin (Undo works).

use egui::{RichText, Ui};
use serde_json::{Value as Json, json};

use super::albums::post;
use super::dups::human;
use super::keepdetails::{self as kd, Preview};
use super::{PhotoMode, Pic};
use crate::house;
use crate::store::Backend;
use crate::theme;

/// One picture in a look-alike group.
#[derive(Clone, Debug, Default)]
pub(in crate::home) struct LPic {
    pub pic: Pic,
    pub best: bool,
    pub ticked: bool,
    pub can_bin: bool,
    pub why_not: Option<String>,
    pub reason: String,
    /// Exact copies of this picture (same content) inside the folder: they go with it.
    pub copies: Vec<String>,
    pub all_size: u64,
    /// The folder it is in, as the Drive shows it to me (card 218).
    pub folder: String,
    pub w: u64,
    pub h: u64,
}

#[derive(Clone, Debug, Default)]
pub(in crate::home) struct LGroup {
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // read by the wasm test hook
    pub key: String,
    pub kind: String,
    pub pics: Vec<LPic>,
    pub pairs: Json,
    /// What Keep will put in the kept copy (card 260), asked for `preview_for` (best, bins, choices).
    pub preview: Option<Preview>,
    pub preview_for: String,
    /// The person's own choices in Compare details: field -> the copy whose value goes in.
    pub choose: std::collections::BTreeMap<String, String>,
}

impl LGroup {
    /// An Exact copies group in the same shape: the first copy is kept, every other copy I may
    /// bin is ticked (card 288: both tabs use the Keep details screens in keepui.rs).
    pub fn from_exact(g: &super::dups::Group) -> LGroup {
        let key = format!("x:{}", g.pics.first().map(|(p, _, _)| p.id.as_str()).unwrap_or(""));
        let pics = g
            .pics
            .iter()
            .enumerate()
            .map(|(i, (p, folder, can_bin))| LPic {
                pic: p.clone(),
                best: i == 0,
                // The server's reason line and why a copy stays (starred, in an album, edited ...):
                // such a copy is not ticked, so Keep best and Clear many leave it (card 302 B2).
                reason: g.info.get(i).map(|x| x.0.clone()).unwrap_or_default(),
                why_not: g.info.get(i).and_then(|x| x.1.clone()),
                ticked: i > 0 && *can_bin && g.info.get(i).is_none_or(|x| x.1.is_none()),
                can_bin: *can_bin,
                folder: folder.clone(),
                all_size: p.size,
                w: g.px.get(i).map_or(0, |x| x.0),
                h: g.px.get(i).map_or(0, |x| x.1),
                ..LPic::default()
            })
            .collect();
        LGroup { key, kind: "exact".into(), pics, ..LGroup::default() }
    }
    pub fn best_id(&self) -> Option<String> {
        self.pics.iter().find(|p| p.best).map(|p| p.pic.id.clone())
    }
    /// The Keep (and preview) body for this group as it stands now, `etag` when known.
    pub fn keep_body(&self, etag: &str) -> Option<Json> {
        let keep = self.best_id()?;
        let bins = self.bin_ids();
        let mut body = (!bins.is_empty()).then(|| kd::keep_body(&keep, &bins, etag, &self.choose))?;
        // Ticked by the person although the server left it (e.g. taken a moment apart, card 320):
        // the server bins such a picture only when it is named here.
        let chosen: Vec<String> = self
            .pics
            .iter()
            .filter(|p| p.ticked && !p.best && p.can_bin && p.why_not.is_some())
            .flat_map(|p| std::iter::once(p.pic.id.clone()).chain(p.copies.iter().cloned()))
            .collect();
        if !chosen.is_empty() {
            body["chosen"] = serde_json::json!(chosen);
        }
        Some(body)
    }
    /// Files "Keep best, bin N" moves to the bin: ticked pictures and their exact copies.
    pub fn bin_ids(&self) -> Vec<String> {
        self.pics
            .iter()
            .filter(|p| p.ticked && !p.best && p.can_bin)
            .flat_map(|p| std::iter::once(p.pic.id.clone()).chain(p.copies.iter().cloned()))
            .collect()
    }
    /// The group chip: "frees X", or why not when no copy may be binned (card 288).
    pub fn free_chip(&self) -> String {
        let any_bin = self.pics.iter().any(|p| !p.best && p.can_bin);
        if !any_bin && self.pics.iter().any(|p| !p.best) {
            "nothing to free: not yours to bin".into()
        } else {
            format!("frees {}", human(self.free()))
        }
    }
    pub fn free(&self) -> u64 {
        self.pics.iter().filter(|p| p.ticked && !p.best && p.can_bin).map(|p| p.all_size).sum()
    }
    /// "Make best copy": the badge moves; the old best copy is ticked if it may be binned.
    pub fn make_best(&mut self, i: usize) {
        if i >= self.pics.len() {
            return;
        }
        for (k, p) in self.pics.iter_mut().enumerate() {
            if k == i {
                p.best = true;
                p.ticked = false;
            } else if p.best {
                p.best = false;
                p.ticked = p.can_bin && p.why_not.is_none();
            }
        }
    }
}

#[derive(Default)]
pub(in crate::home) struct Looks {
    pub asked: Option<String>,
    pub loaded: bool,
    pub enabled: bool,
    pub ai_on: bool,
    /// Sketched pictures, all pictures, pairs waiting for the close check.
    pub checking: (i64, i64, i64),
    /// Held behind an Rc: drawing takes a cheap handle, not a copy of every group each frame.
    pub groups: std::rc::Rc<Vec<LGroup>>,
    pub page: super::dups::Paging,
    /// What binning the ticked copies of EVERY group frees (the server's total, card 302).
    pub free_all: u64,
    pub hidden: Vec<LGroup>,
    pub show_hidden: bool,
    /// The last "Not duplicates" (its pairs), for the Undo bar.
    pub undo: Option<(Json, f64)>,
    /// Compare details open: the group and the choices being made (Save keeps them).
    pub compare: Option<(usize, std::collections::BTreeMap<String, String>)>,
    /// The Keep toast: its words, the Undo body (None after Undo) and when it goes.
    pub kept: Option<(String, Option<Json>, f64)>,
    /// Compare details was opened from the Exact copies tab (its groups are `Dups::exact`).
    pub compare_exact: bool,
}

fn parse(g: &Json) -> LGroup {
    let pics = PhotoMode::parse_pics(g);
    let raw = g["photos"].as_array().cloned().unwrap_or_default();
    LGroup {
        key: g["key"].as_str().unwrap_or("").into(),
        kind: g["kind"].as_str().unwrap_or("").into(),
        pairs: g["pairs"].clone(),
        preview: None,
        preview_for: String::new(),
        choose: Default::default(),
        pics: pics
            .into_iter()
            .zip(raw)
            .map(|(pic, j)| LPic {
                pic,
                best: j["best"].as_bool().unwrap_or(false),
                ticked: j["ticked"].as_bool().unwrap_or(false),
                can_bin: j["can_bin"].as_bool().unwrap_or(false),
                why_not: j["why_not"].as_str().map(str::to_string),
                reason: j["reason"].as_str().unwrap_or("").into(),
                copies: j["copies"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(str::to_string)).collect(),
                all_size: j["size"].as_u64().unwrap_or(0) + j["copies_size"].as_u64().unwrap_or(0),
                folder: j["where"].as_str().unwrap_or("").into(),
                w: j["pixels"][0].as_u64().unwrap_or(0),
                h: j["pixels"][1].as_u64().unwrap_or(0),
            })
            .collect(),
    }
}

impl Looks {
    pub fn take(&mut self, folder: &str, v: &Json) {
        if self.asked.as_deref() != Some(folder) {
            return;
        }
        self.loaded = true;
        self.enabled = v["enabled"].as_bool().unwrap_or(false);
        self.ai_on = v["ai_tags"] == "on";
        self.free_all = v["free"].as_u64().unwrap_or(0);
        let c = &v["checking"];
        self.checking = (c["done"].as_i64().unwrap_or(0), c["total"].as_i64().unwrap_or(0), c["waiting"].as_i64().unwrap_or(0));
        let page: Vec<LGroup> = v["groups"].as_array().into_iter().flatten().map(parse).collect();
        let n = page.len();
        let groups = std::rc::Rc::make_mut(&mut self.groups);
        if v["offset"].as_u64().unwrap_or(0) == 0 {
            groups.clear();
        }
        groups.extend(page);
        self.page.take(v, n);
        self.hidden = v["hidden"].as_array().into_iter().flatten().map(parse).collect();
    }

    /// Space the loaded groups free (the page line uses the server's total; kept for the test hook).
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn free(&self) -> u64 {
        self.groups.iter().map(LGroup::free).sum()
    }

    /// The server's preview for a group, if it is still the one asked for.
    pub fn take_preview(&mut self, key: &str, sig: &str, v: &Json) {
        if let Some(g) = std::rc::Rc::make_mut(&mut self.groups).iter_mut().find(|g| g.key == key && g.preview_for == sig) {
            g.preview = Some(Preview::parse(v));
        }
    }

    /// "Keep best, bin N": the files to bin; the group goes (the screen now asks the server: keepui.rs).
    #[cfg(test)]
    pub fn keep_best(&mut self, g: usize) -> Option<Vec<String>> {
        let ids = self.groups.get(g)?.bin_ids();
        if ids.is_empty() {
            return None;
        }
        std::rc::Rc::make_mut(&mut self.groups).remove(g);
        self.page.total = self.page.total.saturating_sub(1);
        self.page.sent = self.page.sent.saturating_sub(1);
        Some(ids)
    }

    /// "Not duplicates": the group moves to the hidden list; returns its pairs.
    pub fn dismiss(&mut self, g: usize) -> Option<Json> {
        if g >= self.groups.len() {
            return None;
        }
        let grp = std::rc::Rc::make_mut(&mut self.groups).remove(g);
        self.page.total = self.page.total.saturating_sub(1);
        self.page.sent = self.page.sent.saturating_sub(1);
        let pairs = grp.pairs.clone();
        self.hidden.push(grp);
        Some(pairs)
    }

    /// "Show again" (or Undo): a hidden group comes back, found by its pairs.
    pub fn show_again(&mut self, pairs: &Json) -> bool {
        let Some(i) = self.hidden.iter().position(|h| &h.pairs == pairs) else { return false };
        let grp = self.hidden.remove(i);
        std::rc::Rc::make_mut(&mut self.groups).push(grp);
        self.page.total += 1;
        self.page.sent += 1;
        true
    }

    #[cfg(target_arch = "wasm32")]
    pub fn test_state(&self) -> Json {
        let g = |g: &LGroup| {
            json!({"key": g.key, "kind": g.kind, "bin_n": g.bin_ids().len(), "free": g.free(),
                "photos": g.pics.iter().map(|p| json!({"id": p.pic.id, "name": p.pic.name, "best": p.best, "ticked": p.ticked,
                    "can_bin": p.can_bin, "folder": p.folder, "why_not": p.why_not, "reason": p.reason, "copies": p.copies.len()})).collect::<Vec<_>>(),
                "summary": g.preview.as_ref().map(kd::summary), "choose": g.choose, "etag": g.preview.as_ref().map(|p| p.etag.clone())})
        };
        json!({"loaded": self.loaded, "enabled": self.enabled, "ai_on": self.ai_on, "free": self.free(),
            "checking": [self.checking.0, self.checking.1, self.checking.2], "total": self.page.total, "sent": self.page.sent, "more": self.page.more(), "show_hidden": self.show_hidden, "undo": self.undo.is_some(),
            "compare": self.compare.as_ref().map(|c| json!({"group": c.0, "choose": c.1})), "kept": self.kept.as_ref().map(|k| json!({"text": k.0, "undo": k.1.is_some()})),
            "groups": self.groups.iter().map(g).collect::<Vec<_>>(), "hidden": self.hidden.iter().map(g).collect::<Vec<_>>()})
    }
}

impl PhotoMode {
    /// The Look-alikes tab body (under the Duplicates tabs): the shared group cards (dupcard.rs),
    /// then the groups marked not duplicates.
    pub(super) fn looks_ui(&mut self, ui: &mut Ui, store: &Backend) {
        let ctx = ui.ctx().clone();
        let dim = |t: &str| RichText::new(t.to_string()).size(house::BODY).color(theme::text_dim());
        let l = &self.dups.look;
        if !l.loaded {
            ui.label(dim("Looking for look-alikes…"));
            return;
        }
        if !l.enabled {
            ui.label(dim("Turn Photos on for a folder first (Photos tab)."));
            return;
        }
        self.ask_previews(&ctx, store);
        let l = &self.dups.look;
        let n = l.page.total;
        // The server's total over every group (card 302: it was the sum of the loaded page only).
        let summary = if n == 0 { "No look-alikes found.".to_string() } else { super::dupcard::page_line(n, l.free_all) };
        ui.label(RichText::new(summary).size(house::BODY).color(theme::text()));
        let (done, total, waiting) = l.checking;
        if done < total || waiting > 0 {
            let t = |n: i64| starbase_design::ui::thousands(n.max(0) as u64);
            ui.label(dim(&format!("Still checking {} of {} pictures; more may appear.", t(done), t(total))));
        }
        if !l.ai_on {
            ui.label(dim("Turn on AI tags to also find cropped copies and strong colour changes (the owner can turn on AI tags)."));
        }
        ui.add_space(house::S);
        let groups = std::rc::Rc::clone(&self.dups.look.groups);
        let hidden = self.dups.look.hidden.clone();
        let show_hidden = self.dups.look.show_hidden;
        let (mut act, mut more, mut toggle_hidden, mut again) = (None, false, false, None);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            act = self.dup_groups(ui, store, false, &groups);
            more = Self::more_button(ui, "look", self.dups.look.page);
            if !hidden.is_empty() {
                let r = ui.add(house::link(&if show_hidden {
                    "Hide groups marked not duplicates".to_string()
                } else {
                    format!("Show groups marked not duplicates ({})", hidden.len())
                }));
                house::target(&ctx, "look:hidden-link", r.rect);
                if r.clicked() {
                    toggle_hidden = true;
                }
                if show_hidden {
                    for (hi, g) in hidden.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let names: Vec<&str> = g.pics.iter().map(|p| p.pic.name.as_str()).collect();
                            ui.label(RichText::new(format!("{}: {}", g.kind, names.join(", "))).size(house::BODY).color(theme::text_dim()));
                            let r = ui.add(house::link("Show again"));
                            house::target(&ctx, &format!("look:show-again:{hi}"), r.rect);
                            if r.clicked() {
                                again = Some(hi);
                            }
                        });
                    }
                }
            }
        });
        if toggle_hidden {
            self.dups.look.show_hidden = !show_hidden;
        }
        let now = ctx.input(|i| i.time);
        if let Some(super::dupcard::Act::Secondary(g)) = act.and_then(|a| self.dup_act(&ctx, store, false, a))
            && let Some(pairs) = self.dups.look.dismiss(g)
        {
            // "Not duplicates": the group moves to the hidden list, with Undo.
            post(&ctx, store, &self.library_inbox, "api/photos/lookalikes/dismiss", json!({ "pairs": pairs }));
            let until = starbase_design::ui::Message::new(now, "photos-looks", "", Some("Undo")).until;
            self.dups.look.undo = Some((pairs, until));
        }
        if let Some(pairs) = again.and_then(|h| hidden.get(h)).map(|g| g.pairs.clone())
            && self.dups.look.show_again(&pairs)
        {
            post(&ctx, store, &self.library_inbox, "api/photos/lookalikes/undismiss", json!({ "pairs": pairs }));
        }
        if more {
            self.ask_dups(&ctx, store, 1, self.dups.look.page.sent);
        }
        self.looks_note(&ctx, store);
        self.compare_ui(&ctx);
        self.kept_note(&ctx, store);
    }

    /// The shared message bar after "Not duplicates": "Marked as not duplicates · Undo".
    fn looks_note(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some((pairs, until)) = self.dups.look.undo.clone() else { return };
        let mut msg = Some(starbase_design::ui::Message {
            second: None,
            text: "Marked as not duplicates".into(),
            action: Some("Undo".into()),
            owner: "photos-looks".into(),
            until,
        });
        let out = starbase_design::ui::message_bar(ctx, theme::look(), &mut msg);
        house::name_message_targets(ctx, &out);
        if out.action_clicked {
            self.dups.look.undo = None;
            if self.dups.look.show_again(&pairs) {
                post(ctx, store, &self.library_inbox, "api/photos/lookalikes/undismiss", json!({ "pairs": pairs }));
            }
        } else if out.closed || msg.is_none() {
            self.dups.look.undo = None;
        } else if let (Some(u), Some(m)) = (self.dups.look.undo.as_mut(), msg) {
            u.1 = m.until;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pic(id: &str, best: bool, ticked: bool, can_bin: bool) -> LPic {
        LPic { pic: Pic { id: id.into(), size: 100, ..Pic::default() }, best, ticked, can_bin, all_size: 100, ..LPic::default() }
    }

    #[test]
    fn untick_make_best_keep_and_undo() {
        let mut l = Looks::default();
        let mut c = pic("c", false, true, true);
        c.copies = vec!["c2".into()];
        c.all_size = 200;
        std::rc::Rc::make_mut(&mut l.groups).push(LGroup {
            key: "k".into(),
            pairs: json!([["x", "y"]]),
            pics: vec![pic("a", true, false, true), pic("b", false, true, true), c],
            ..LGroup::default()
        });
        assert_eq!(l.groups[0].bin_ids(), vec!["b", "c", "c2"], "exact copies go with their picture");
        assert_eq!(l.free(), 300);
        std::rc::Rc::make_mut(&mut l.groups)[0].pics[1].ticked = false;
        assert_eq!(l.groups[0].bin_ids().len(), 2, "unticking drops the count");
        std::rc::Rc::make_mut(&mut l.groups)[0].make_best(2);
        assert!(l.groups[0].pics[2].best && !l.groups[0].pics[0].best && l.groups[0].pics[0].ticked);
        let pairs = l.dismiss(0).unwrap();
        assert!(l.groups.is_empty() && l.hidden.len() == 1);
        assert!(l.show_again(&pairs));
        assert_eq!(l.groups.len(), 1);
        assert_eq!(l.keep_best(0).unwrap(), vec!["a"]);
        assert!(l.groups.is_empty());
    }

    #[test]
    fn the_free_chip_says_why_nothing_can_be_freed() {
        let mut g = LGroup { pics: vec![pic("a", true, false, true), pic("b", false, false, false)], ..LGroup::default() };
        assert_eq!(g.free_chip(), "nothing to free: not yours to bin");
        g.pics[1].can_bin = true;
        g.pics[1].ticked = true;
        assert!(g.free_chip().starts_with("frees "));
    }

    #[test]
    fn view_only_pictures_are_never_binned() {
        let g = LGroup { pics: vec![pic("a", true, false, true), pic("b", false, true, false)], ..LGroup::default() };
        assert!(g.bin_ids().is_empty());
    }
}
