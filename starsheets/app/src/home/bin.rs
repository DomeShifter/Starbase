//! The home screen's bin: what was deleted, to restore or remove for good.

use super::*;

impl Home {
    /// The shared "Delete forever?" dialog for one bin item or the whole bin.
    fn purge_dialog(&mut self, ctx: &egui::Context) {
        let Some(which) = self.confirm_purge.clone() else { return };
        let line = if which.is_none() { "Everything in the bin will be gone. This can't be undone." } else { "This can't be undone." };
        match house::confirm(ctx, "bin_purge", "Delete forever?", line, "Delete forever") {
            starbase_design::ui::Confirm::Yes => {
                let url = match &which {
                    Some(name) => format!("api/bin?name={}", enc(name)),
                    None => "api/bin".to_string(),
                };
                call(&self.store, &self.inbox, ctx, Method::Delete, url, None, refresh_after);
                self.confirm_purge = None;
            }
            starbase_design::ui::Confirm::Cancel => self.confirm_purge = None,
            starbase_design::ui::Confirm::Open => {}
        }
    }

    pub(super) fn bin_ui(&mut self, ui: &mut Ui) {
        self.empty_kind = None;
        self.purge_dialog(ui.ctx());
        ui.horizontal(|ui| {
            house::note(ui, "Things in the bin are deleted for good after 30 days.");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let r = ui.add_enabled(!self.bin.is_empty(), egui::Button::new(RichText::new("Empty bin").color(house::ERROR)).frame(false));
                house::target(ui.ctx(), "bin:empty", r.rect);
                if r.clicked() {
                    self.confirm_purge = Some(None);
                }
            });
        });
        ui.add_space(house::S);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if self.loading && self.bin.is_empty() {
                ui.label(RichText::new("Loading…").color(theme::text_dim()));
            } else if self.bin.is_empty() {
                self.empty_kind = Some("bin");
                house::empty_state(ui, Some("delete"), "The bin is empty", "Things you delete wait here for 30 days.", None);
            }
            let w = ui.available_width() - 8.0;
            for b in self.bin.clone() {
                let (r, _) = ui.allocate_exact_size(vec2(w, ROW + 6.0), Sense::hover());
                let p = ui.painter().clone();
                if let Some(img) = crate::icons::icon(if b.folder { "folder" } else { super::items::kind_icon(&b.original) }) {
                    img.paint_at(ui, Rect::from_center_size(r.left_center() + vec2(20.0, 0.0), vec2(20.0, 20.0)));
                }
                p.text(r.left_center() + vec2(44.0, -8.0), Align2::LEFT_CENTER, name_of(&b.original), FontId::proportional(14.0), theme::text());
                let from = parent_of(&b.original);
                let from = if from.is_empty() || from == self.space {
                    "My files".to_string()
                } else {
                    from.strip_prefix(&format!("{}/", self.space)).unwrap_or(from).to_string()
                };
                p.text(
                    r.left_center() + vec2(44.0, 10.0),
                    Align2::LEFT_CENTER,
                    format!("from {from} · deleted {}", ago(b.deleted)),
                    FontId::proportional(12.0),
                    theme::text_dim(),
                );
                let restore = Rect::from_min_size(r.right_top() + vec2(-260.0, 6.0), vec2(96.0, ROW - 6.0));
                let purge = Rect::from_min_size(r.right_top() + vec2(-156.0, 6.0), vec2(150.0, ROW - 6.0));
                let rr = ui.put(restore, house::secondary_in("Restore", ACCENT));
                house::target(ui.ctx(), &format!("bin:restore:{}", b.name), rr.rect);
                if rr.clicked() {
                    call(&self.store, &self.inbox, ui.ctx(), Method::Post, format!("api/bin/restore?name={}", enc(&b.name)), None, refresh_after);
                }
                let r = ui.put(purge, egui::Button::new(RichText::new("Delete forever").color(house::ERROR)).frame(false));
                house::target(ui.ctx(), &format!("bin:purge:{}", b.name), r.rect);
                if r.clicked() {
                    self.confirm_purge = Some(Some(b.name.clone()));
                }
            }
        });
    }
}

impl Home {
    /// The top of the Storage view: what my files and my bin take, and the link to the bin.
    pub(super) fn storage_header(&mut self, ui: &mut Ui) {
        let (used, bin) = self.storage.map_or((0, 0), |(u, b, _, _)| (u, b));
        ui.horizontal(|ui| {
            house::note(ui, &format!("{} used by your files, biggest first. The bin holds {} more.", size_text(used), size_text(bin)));
            let link = ui.add(house::link("Empty bin"));
            house::target(ui.ctx(), "Empty bin", link.rect);
            if link.clicked() {
                self.navigate(View::Bin);
                self.load_bin(ui.ctx());
            }
        });
        ui.add_space(house::S);
    }
}
