//! What an empty folder offers below "No photos yet": a drawn "OR" divider, then ways to see
//! pictures that are elsewhere (in this folder's subfolders, or anywhere).
//!
//! - "Show photos in subfolders" is offered only when a subfolder really holds pictures: an
//!   empty folder listing is followed by one quiet look at the same folder with its subfolders
//!   (`GET api/photos?folder=…&sub=1`), and only its count is kept.
//! - Both buttons do what the View menu's SET rows do ([`shell::Scope`]).

use super::shell::Scope;
use super::{Got, PhotoMode};
use crate::house;
use crate::store::{Backend, Method, enc};
use crate::theme;
use egui::{Align2, FontId, Sense, Stroke, Ui, pos2, vec2};

/// A way out of an empty folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Offer {
    Subfolders,
    All,
}

impl Offer {
    pub(super) fn label(self) -> &'static str {
        match self {
            Offer::Subfolders => "Show photos in subfolders",
            Offer::All => "Show all photos",
        }
    }

    fn scope(self) -> Scope {
        match self {
            Offer::Subfolders => Scope::Sub,
            Offer::All => Scope::All,
        }
    }
}

/// What an empty listing of `scope` offers; `below` is how many pictures the subfolders hold
/// (None: not known yet).
pub(super) fn offers(scope: Scope, below: Option<usize>) -> Vec<Offer> {
    match scope {
        Scope::Folder if below.is_some_and(|n| n > 0) => vec![Offer::Subfolders, Offer::All],
        Scope::Folder | Scope::Sub => vec![Offer::All],
        Scope::All => Vec::new(),
    }
}

/// The look into the subfolders of one folder: which folder, and how many pictures (None while asking).
#[derive(Default)]
pub(super) struct Below {
    folder: Option<String>,
    count: Option<usize>,
}

impl Below {
    fn count_for(&self, folder: Option<&str>) -> Option<usize> {
        if self.folder.as_deref() == folder { self.count } else { None }
    }
}

impl PhotoMode {
    /// After a listing: an empty folder is looked at once more with its subfolders.
    pub(super) fn look_below(&mut self, ctx: &egui::Context, store: &Backend) {
        let empty = self.shell.full.is_empty() && self.shell.scope == Scope::Folder && self.enabled == Some(true);
        let Some(folder) = self.folder.clone().filter(|_| empty && self.shared_page().is_none()) else {
            self.below = Below::default();
            return;
        };
        // A repeated listing keeps the count it had until the new one arrives (no flicker).
        let count = self.below.count_for(Some(&folder));
        self.below = Below { folder: Some(folder.clone()), count };
        let url = format!("api/photos?folder={}&sub=1", enc(&folder));
        let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
        store.call(
            ctx,
            Method::Get,
            &url,
            None,
            Box::new(move |a| {
                let n = match a {
                    Ok((200, b)) => {
                        serde_json::from_slice::<serde_json::Value>(&b).ok().and_then(|v| v["photos"].as_array().map(Vec::len)).unwrap_or(0)
                    }
                    _ => 0,
                };
                Self::push(&inbox, &ctx2, Got::Below(folder, n));
            }),
        );
    }

    /// The answer of [`PhotoMode::look_below`].
    pub(super) fn take_below(&mut self, folder: &str, n: usize) {
        if self.below.folder.as_deref() == Some(folder) {
            self.below.count = Some(n);
        }
    }

    /// What the empty state offers now (nothing unless the "No photos yet" state shows).
    pub(super) fn empty_offers(&self) -> Vec<Offer> {
        if !self.pics.is_empty()
            || self.months_laid()
            || self.loading
            || self.enabled != Some(true)
            || (self.shell.filtering() && !self.shell.full.is_empty())
        {
            return Vec::new();
        }
        offers(self.shell.scope, self.below.count_for(self.folder.as_deref()))
    }

    /// Below "No photos yet": the OR divider and the offers.
    pub(super) fn empty_offers_ui(&mut self, ui: &mut Ui, store: &Backend) {
        let offers = self.empty_offers();
        if offers.is_empty() {
            return;
        }
        let mut picked = None;
        ui.vertical_centered(|ui| {
            ui.add_space(house::L);
            or_divider(ui);
            ui.add_space(house::L);
            for o in offers {
                let r = ui.add(house::secondary_in(o.label(), theme::BLUE));
                house::target(ui.ctx(), &format!("empty:{}", o.label()), r.rect);
                if r.clicked() {
                    picked = Some(o);
                }
                ui.add_space(house::S);
            }
        });
        if let Some(o) = picked {
            self.set_scope(&ui.ctx().clone(), store, o.scope());
        }
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub(super) fn empty_test_state(&self) -> serde_json::Value {
        serde_json::json!({
            "offers": self.empty_offers().iter().map(|o| o.label()).collect::<Vec<_>>(),
            "below": self.below.count_for(self.folder.as_deref()),
        })
    }
}

/// "OR" between two drawn hairlines that fade towards the outside.
fn or_divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(240.0, 18.0), Sense::hover());
    house::target(ui.ctx(), "empty:or", rect);
    let c = rect.center();
    let painter = ui.painter();
    let galley = painter.layout_no_wrap("OR".to_string(), FontId::proportional(house::NOTE), theme::text_dim());
    let half = galley.size().x / 2.0 + 12.0;
    painter.text(c, Align2::CENTER_CENTER, "OR", FontId::proportional(house::NOTE), theme::text_dim());
    // Each line in short pieces, fainter the further from the word.
    const PIECES: usize = 12;
    let line = theme::text_dim();
    for side in [-1.0f32, 1.0] {
        let (from, to) = (c.x + side * half, if side < 0.0 { rect.min.x } else { rect.max.x });
        for i in 0..PIECES {
            let (a, b) = (i as f32 / PIECES as f32, (i + 1) as f32 / PIECES as f32);
            let alpha = 0.7 * (1.0 - a);
            painter
                .line_segment([pos2(from + (to - from) * a, c.y), pos2(from + (to - from) * b, c.y)], Stroke::new(1.0, line.gamma_multiply(alpha)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scope_offers_the_right_ways_out() {
        use Offer::{All, Subfolders};
        let cases: [(Scope, Option<usize>, &[Offer]); 7] = [
            (Scope::Folder, None, &[All]),
            (Scope::Folder, Some(0), &[All]),
            (Scope::Folder, Some(1), &[Subfolders, All]),
            (Scope::Folder, Some(40), &[Subfolders, All]),
            (Scope::Sub, None, &[All]),
            (Scope::Sub, Some(3), &[All]),
            (Scope::All, Some(3), &[]),
        ];
        for (scope, below, want) in cases {
            assert_eq!(offers(scope, below), want, "{scope:?} with {below:?} below");
        }
        assert_eq!(Subfolders.label(), "Show photos in subfolders");
        assert_eq!(All.label(), "Show all photos");
        assert_eq!((Subfolders.scope(), All.scope()), (Scope::Sub, Scope::All));
    }

    #[test]
    fn the_count_belongs_to_one_folder() {
        let b = Below { folder: Some("a".into()), count: Some(2) };
        assert_eq!(b.count_for(Some("a")), Some(2));
        assert_eq!(b.count_for(Some("b")), None);
        assert_eq!(b.count_for(None), None);
    }

    /// Card 292: an empty folder shared with me as "Can view" says so and offers no Upload (I
    /// can't add files there); a folder I may edit still offers it.
    #[test]
    fn kittest_a_view_only_folder_offers_no_upload() {
        use egui_kittest::kittest::Queryable;
        for (role, upload) in [("view", false), ("edit", true)] {
            let store = Backend::default();
            let mut p = PhotoMode::default();
            p.shell.scope = Scope::Folder;
            p.folder = Some("ann/Dupes".into());
            p.take_list(&serde_json::json!({"folder": "ann/Dupes", "role": role, "enabled": true, "photos": []}));
            let mut h = egui_kittest::Harness::builder()
                .with_size(egui::vec2(900.0, 700.0))
                .with_accessibility_check(false)
                .build_ui_state(move |ui, p: &mut PhotoMode| p.folder_ui(ui, &store, "ann/Dupes"), p);
            crate::fonts::install();
            h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
            theme::install(&h.ctx);
            h.run_steps(3);
            assert_eq!(h.query_by_label("Upload").is_some(), upload, "{role}: Upload button");
            assert_eq!(h.query_by_label("No photos in this folder yet").is_some(), !upload, "{role}: view-only words");
            assert_eq!(h.query_by_label("No photos yet").is_some(), upload, "{role}: upload words");
            h.get_by_label("Show all photos");
        }
    }
}
