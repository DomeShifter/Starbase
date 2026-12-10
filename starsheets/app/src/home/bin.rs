//! The home screen's bin: what was deleted, to restore or remove for good.

use super::*;

impl Home {
    /// Open the "Delete forever?" dialog for the bin shown now (`None` = the whole bin).
    pub(super) fn open_purge(&mut self, which: Option<String>) {
        self.purge_bin = self.bin_query();
        self.confirm_purge = Some(which);
    }

    /// The shared "Delete forever?" dialog for one bin item or the whole bin.
    fn purge_dialog(&mut self, ctx: &egui::Context) {
        let Some(which) = self.confirm_purge.clone() else { return };
        // The dialog belongs to the bin it was opened on; if another bin (or page) is shown now, drop it.
        if self.purge_bin != self.bin_query() {
            self.confirm_purge = None;
            return;
        }
        let line = if which.is_none() { "Everything in the bin will be gone. This can't be undone." } else { "This can't be undone." };
        match house::confirm(ctx, "bin_purge", "Delete forever?", line, "Delete forever") {
            starbase_design::ui::Confirm::Yes => {
                let q = self.purge_bin.clone();
                let amp = if q.is_empty() { String::new() } else { format!("&{q}") };
                let url = match &which {
                    Some(name) => format!("api/bin?name={}{amp}", enc(name)),
                    None if q.is_empty() => "api/bin".to_string(),
                    None => format!("api/bin?{q}"),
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
        // The count line and Empty bin are in the page's top section now (card 250, items.rs).
        let q = self.bin_query();
        let amp = if q.is_empty() { String::new() } else { format!("&{q}") };
        let may_purge = self.bin_purge_allowed();
        if matches!(self.view, Some(View::DriveBin(_))) {
            ui.horizontal(|ui| {
                house::note(ui, drives::DRIVE_BIN_LINE);
                if !may_purge {
                    let r = ui.label(RichText::new(drives::DRIVE_BIN_MANAGER_ONLY).color(theme::text_dim()).size(house::NOTE));
                    house::target(ui.ctx(), "bin:manager-only", r.rect);
                }
            });
        }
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
                let from = if let Some(d) = drives::drive_id_of(from).and_then(|id| self.drive_info(id)) {
                    let top = format!("+{}", d.id);
                    if from == top { d.name.clone() } else { name_of(from).to_string() }
                } else if from.is_empty() || from == self.space {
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
                    call(
                        &self.store,
                        &self.inbox,
                        ui.ctx(),
                        Method::Post,
                        format!("api/bin/restore?name={}{amp}", enc(&b.name)),
                        None,
                        refresh_after,
                    );
                }
                let ink = if may_purge { house::ERROR } else { theme::text_dim() };
                let r = ui.put(
                    purge,
                    egui::Button::new(RichText::new("Delete forever").color(ink)).frame(false).sense(if may_purge {
                        Sense::click()
                    } else {
                        Sense::hover()
                    }),
                );
                house::target(ui.ctx(), &format!("bin:purge:{}", b.name), r.rect);
                let r = if may_purge { r } else { r.on_hover_text(drives::DRIVE_BIN_MANAGER_ONLY) };
                if may_purge && r.clicked() {
                    self.open_purge(Some(b.name.clone()));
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
