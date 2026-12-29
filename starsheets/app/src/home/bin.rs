//! The home screen's bin: what was deleted, to restore or remove for good.

use super::*;

/// One read of a Bin: which Bin (`bin_query()`: "" = mine, `drive=<id>`) and which read of it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct BinAsk {
    of: String,
    n: u64,
}

/// A Bin read that has not answered after this long is told as failed, with Try again (the server
/// gives each slow folder 30 s). Its answer still counts if it does come.
const BIN_TIMEOUT_MS: f64 = 60_000.0;

/// How the Bin's read went.
#[derive(Clone, Debug, Default, PartialEq)]
enum BinRead {
    #[default]
    Waiting,
    Ready,
    Failed(String),
}

/// The Bin page's list (card 446). The rows belong to the Bin in `ask`, and are shown, restored
/// and deleted only while that is the Bin the page names ([`Home::bin_rows`]).
#[derive(Default)]
pub(super) struct BinList {
    /// The newest read of the Bin shown; `None` while no Bin page is.
    ask: Option<BinAsk>,
    asked: u64,
    /// When the read that is out was sent (ms); `None` = none is. One at a time.
    out: Option<f64>,
    /// Another read was wanted meanwhile: sent once this one is over.
    again: bool,
    rows: Vec<BinRow>,
    /// Rows whose Restore is on its way: a second click sends nothing.
    restoring: Vec<BinRow>,
    read: BinRead,
    /// How many items my own Bin held when last read: the side menus' number.
    mine: Option<u64>,
}

/// An open "Delete forever?" question, with the rows as they were when it was asked: what it says
/// is what is sent, or it closes.
#[derive(Clone)]
pub(super) struct PurgeAsk {
    /// Empty bin (else: one row).
    pub(super) all: bool,
    rows: Vec<BinRow>,
}

/// Emptying the Bin, as Home remembers it (card 348 H3c).
#[derive(Default)]
pub(super) struct Purge {
    /// The bin's "Delete forever?" dialog: what it asked about.
    pub(super) confirm: Option<PurgeAsk>,
    /// Which empty page was drawn in the last frame ("folder", "recent", "starred", "search", "bin", ...), for the test hook.
    /// Any Drive page's, not only the Bin's.
    pub(super) empty_kind: Option<&'static str>,
}

/// The rows of a `GET /api/bin` answer. Anything but a list is a failed read, never an empty Bin.
fn read_rows(b: &[u8]) -> Result<Vec<BinRow>, String> {
    let v: Json = serde_json::from_slice(b).unwrap_or_default();
    let rows = v.as_array().ok_or("The server\u{2019}s answer could not be read.")?;
    Ok(rows
        .iter()
        .map(|x| BinRow {
            name: x["name"].as_str().unwrap_or("").into(),
            original: x["original"].as_str().unwrap_or("").into(),
            deleted: x["deleted"].as_i64().unwrap_or(0),
            folder: x["folder"].as_bool().unwrap_or(false),
            by: x["deleted_by"].as_str().unwrap_or("").into(),
        })
        .collect())
}

impl Home {
    /// "deleted", or "deleted by Ann" when somebody else put it there.
    fn binned_by(&self, b: &BinRow) -> String {
        if b.by.is_empty() || b.by == self.space { "deleted".into() } else { format!("deleted by {}", self.person(&b.by)) }
    }

    /// The Bin the page shows now, as its `bin_query()`; `None` on any other page.
    fn bin_shown(&self) -> Option<String> {
        self.bin_view().then(|| self.bin_query())
    }

    /// The list is the shown Bin's (not yet, in the frame that changes the page).
    fn bin_is_shown(&self) -> bool {
        let of = self.bin.ask.as_ref().map(|a| &a.of);
        of.is_some() && of == self.bin_shown().as_ref()
    }

    /// The rows of the Bin shown: none while the list still belongs to another one. Everything
    /// that draws, counts, restores or deletes goes through here.
    pub(super) fn bin_rows(&self) -> &[BinRow] {
        if self.bin_is_shown() { &self.bin.rows } else { &[] }
    }

    /// How the shown Bin's read went; another Bin's list says nothing about it.
    fn bin_read(&self) -> BinRead {
        if self.bin_is_shown() { self.bin.read.clone() } else { BinRead::Waiting }
    }

    /// The Bin shown has been read (its rows, or that it has none, may be told).
    pub(super) fn bin_ready(&self) -> bool {
        self.bin_read() == BinRead::Ready
    }

    /// The side menus' number at Bin: my own Bin's, whichever Bin the page shows.
    pub(super) fn my_bin_count(&self) -> Option<u64> {
        self.bin.mine.filter(|n| *n > 0)
    }

    /// Each frame, before the answers: a Bin page whose list is another Bin's (Back, Forward, any
    /// way in) starts empty and is read. Leaving the Bin forgets its rows.
    pub(super) fn sync_bin(&mut self, ctx: &egui::Context) {
        if self.bin.ask.as_ref().map(|a| &a.of) != self.bin_shown().as_ref() {
            self.load_bin(ctx);
        }
        if self.bin.out.is_some_and(|since| gridcraft_ui_egui::monotonic_ms() - since > BIN_TIMEOUT_MS) {
            self.bin.out = None;
            self.bin.again = false;
            self.bin_failed("The server didn\u{2019}t answer in time.".into());
        }
    }

    /// Reads the Bin shown. Another Bin than the list's: its rows, an open question and the
    /// selection go first. While a read of this Bin is out the wish waits for its answer (a slow
    /// Bin would never show if each wish dropped the answer before it).
    pub(super) fn load_bin(&mut self, ctx: &egui::Context) {
        let shown = self.bin_shown();
        if self.bin.ask.as_ref().map(|a| &a.of) != shown.as_ref() {
            self.bin.rows.clear();
            self.bin.read = BinRead::Waiting;
            self.bin.restoring.clear();
            self.bin.out = None;
            self.purge.confirm = None;
            if shown.is_some() {
                self.selected.clear();
            }
        }
        if self.bin.out.is_some() {
            self.bin.again = true;
            return;
        }
        self.bin.again = false;
        self.bin.asked += 1;
        self.bin.ask = shown.map(|of| BinAsk { of, n: self.bin.asked });
        let Some(ask) = self.bin.ask.clone() else { return };
        if self.bin.read != BinRead::Ready {
            self.bin.read = BinRead::Waiting;
        }
        self.bin.out = Some(gridcraft_ui_egui::monotonic_ms());
        ctx.request_repaint_after(std::time::Duration::from_millis(BIN_TIMEOUT_MS as u64 + 100));
        let url = if ask.of.is_empty() { "api/bin".to_string() } else { format!("api/bin?{}", ask.of) };
        call_any(&self.store, &self.inbox, ctx, Method::Get, url, None, move |r| Reply::Bin(ask, r.map_err(|(_, e)| e).and_then(|b| read_rows(&b))));
    }

    /// An answer counts only for the newest read of the Bin shown; a late one is dropped.
    pub(super) fn take_bin(&mut self, ctx: &egui::Context, ask: &BinAsk, answer: Result<Vec<BinRow>, String>) {
        if self.bin.ask.as_ref() != Some(ask) {
            return;
        }
        self.bin.out = None;
        self.bin.restoring.clear();
        match answer {
            Ok(rows) => {
                if ask.of.is_empty() {
                    self.bin.mine = Some(rows.len() as u64);
                }
                self.bin.rows = rows;
                self.bin.read = BinRead::Ready;
            }
            Err(e) => self.bin_failed(e),
        }
        if self.bin.again {
            self.load_bin(ctx);
        }
    }

    /// The read failed. Read before: this Bin's own rows stay, with the reason above them.
    fn bin_failed(&mut self, why: String) {
        if !self.bin_ready() {
            self.bin.read = BinRead::Failed(why);
        } else if !why.is_empty() {
            self.error = Some(why);
        }
    }

    /// Open the "Delete forever?" dialog for the bin shown now (`None` = the whole bin).
    pub(super) fn open_purge(&mut self, which: Option<BinRow>) {
        let all = which.is_none();
        self.purge.confirm = Some(PurgeAsk { all, rows: which.map_or_else(|| self.bin_rows().to_vec(), |r| vec![r]) });
    }

    /// The `&drive=<id>` a request about the Bin shown ends with ("" for mine).
    fn bin_amp(&self) -> String {
        let q = self.bin_query();
        if q.is_empty() { q } else { format!("&{q}") }
    }

    /// The request that does what the question asked, if its rows are still on show (Empty bin:
    /// exactly those) and I may. What was shown goes with it, for the server to compare.
    fn purge_url(&self, ask: &PurgeAsk) -> Option<String> {
        let shown = self.bin_rows();
        let same = if ask.all { ask.rows == shown } else { ask.rows.iter().all(|r| shown.contains(r)) };
        if !same || !self.bin_purge_allowed() {
            return None;
        }
        let first = ask.rows.first()?;
        Some(if ask.all {
            let newest = ask.rows.iter().map(|r| r.deleted).max()?;
            let mark = starbase_api::bin_mark(ask.rows.iter().map(|r| (r.name.as_str(), r.original.as_str(), r.deleted)));
            format!("api/bin?newest={newest}&shown={mark}{}", self.bin_amp())
        } else {
            format!("api/bin?name={}&expect={}&deleted={}{}", enc(&first.name), enc(&first.original), first.deleted, self.bin_amp())
        })
    }

    /// Puts `row` back where it was, if it is among the rows shown now. The server refuses when
    /// something else is in the Bin under that name (`expect`).
    pub(super) fn restore_from_bin(&mut self, ctx: &egui::Context, row: &BinRow) {
        if !self.bin_rows().contains(row) || self.bin.restoring.contains(row) {
            return;
        }
        self.bin.restoring.push(row.clone());
        self.undo.for_good("Delete it again instead.");
        let url = format!("api/bin/restore?name={}&expect={}{}", enc(&row.name), enc(&row.original), self.bin_amp());
        self.change_bin(ctx, Method::Post, url);
    }

    /// Sends a Restore or a delete for good. Done: everything is read again. Refused: the reason
    /// shows and the Bin is read again, as it isn't what the page showed.
    fn change_bin(&mut self, ctx: &egui::Context, method: Method, url: String) {
        call_any(&self.store, &self.inbox, ctx, method, url, None, |r| match r {
            Ok(_) => Reply::Refresh,
            Err((_, e)) => Reply::BinRefused(e),
        });
    }

    pub(super) fn bin_refused(&mut self, ctx: &egui::Context, why: String) {
        if !why.is_empty() {
            self.error = Some(why);
        }
        if self.bin_view() {
            self.load_bin(ctx);
        }
    }

    /// The question's title and line: which Bin, and how many items or which one.
    fn purge_words(&self, ask: &PurgeAsk) -> (String, String) {
        let bin = match &self.view {
            Some(View::DriveBin(id)) => format!("the bin of {}", self.drive_info(id).map_or("this shared drive", |d| d.name.as_str())),
            _ => "your bin".to_string(),
        };
        match ask.rows.first().filter(|_| !ask.all) {
            Some(row) => {
                ("Delete forever?".into(), format!("\u{201c}{}\u{201d} will be gone from {bin}. This can't be undone.", name_of(&row.original)))
            }
            None => {
                let n = ask.rows.len();
                (format!("Empty {bin}?"), format!("{n} {} will be gone. This can't be undone.", if n == 1 { "item" } else { "items" }))
            }
        }
    }

    /// The shared "Delete forever?" dialog for one bin item or the whole bin.
    fn purge_dialog(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.purge.confirm.clone() else { return };
        // Checked in every frame, so also in the one that sends: what is asked about must be on
        // show in the Bin the page names.
        let Some(url) = self.purge_url(&ask) else {
            self.purge.confirm = None;
            return;
        };
        let (title, line) = self.purge_words(&ask);
        match house::confirm(ctx, "bin_purge", &title, &line, "Delete forever") {
            starbase_design::ui::Confirm::Yes => {
                self.change_bin(ctx, Method::Delete, url);
                self.purge.confirm = None;
            }
            starbase_design::ui::Confirm::Cancel => self.purge.confirm = None,
            starbase_design::ui::Confirm::Open => {}
        }
    }

    /// The Bin page without rows: being read, could not be read (with Try again), or empty.
    fn bin_without_rows(&mut self, ui: &mut Ui) {
        match self.bin_read() {
            BinRead::Waiting => {
                ui.label(RichText::new("Loading\u{2026}").color(theme::text_dim()));
            }
            BinRead::Failed(why) => {
                self.purge.empty_kind = Some("error");
                let icon = crate::icons::icon_in("cloud_off", theme::look().dim);
                let line = format!("{} Check your connection, then try again.", items::sentence(&why));
                let page = starbase_design::ui::error_page(ui, theme::look(), icon, "Couldn\u{2019}t load this bin", line.trim_start(), None);
                for (n, r) in &page.targets {
                    house::target(ui.ctx(), n, *r);
                }
                if page.buttons[0].clicked() {
                    self.load_bin(ui.ctx());
                }
            }
            BinRead::Ready => {
                self.purge.empty_kind = Some("bin");
                house::empty_state(ui, Some("delete"), "The bin is empty", "Things you delete wait here for 30 days.", None);
            }
        }
    }

    /// The Bin page for the test hook: its state and the names of the rows shown.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(super) fn bin_state(&self) -> Json {
        let read = match self.bin_read() {
            BinRead::Waiting => "waiting",
            BinRead::Ready => "ready",
            BinRead::Failed(_) => "failed",
        };
        serde_json::json!({
            "of": self.bin.ask.as_ref().map(|a| &a.of),
            "read": read,
            "names": self.bin_rows().iter().map(|r| &r.name).collect::<Vec<_>>(),
            "question": self.purge.confirm.as_ref().map(|a| self.purge_words(a)),
        })
    }

    /// The question for the test hook: "all" (Empty bin) or the item's name.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(super) fn purge_state(&self) -> Option<&str> {
        self.purge.confirm.as_ref().map(|a| if a.all { "all" } else { a.rows.first().map_or("", |r| r.name.as_str()) })
    }

    /// Tests only: the read that is out was sent `ms` earlier.
    #[cfg(test)]
    pub(super) fn age_bin_read(&mut self, ms: f64) {
        self.bin.out = self.bin.out.map(|t| t - ms);
    }

    /// Older tests that seed a page by hand: `rows` as the answer to the Bin shown.
    #[cfg(test)]
    pub(super) fn seed_bin(&mut self, rows: Vec<BinRow>) {
        let ask = BinAsk { of: self.bin_query(), n: 0 };
        self.bin.ask = Some(ask.clone());
        self.take_bin(&egui::Context::default(), &ask, Ok(rows));
    }

    pub(super) fn bin_ui(&mut self, ui: &mut Ui) {
        self.purge.empty_kind = None;
        self.purge_dialog(ui.ctx());
        // The count line and Empty bin are in the page's top section now (card 250, items.rs).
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
            let n = self.bin_rows().len();
            if n == 0 {
                self.bin_without_rows(ui);
            }
            let (w, tall) = (ui.available_width() - 8.0, ROW + 6.0);
            // Card 350: only the rows on screen (and a few either side) are copied and drawn; the
            // page is as tall as with all of them. A row ends with its buttons, ROW below its top.
            let step = ROW + ui.spacing().item_spacing.y;
            let (at, clip) = (ui.cursor().min, ui.clip_rect());
            let seen = starbase_design::virt::rows_in(clip.top() - at.y, clip.bottom() - at.y, step, n, 4);
            if n > 0 {
                ui.expand_to_include_rect(Rect::from_min_size(at, vec2(w, (n - 1) as f32 * step + tall)));
            }
            ui.add_space(seen.start as f32 * step);
            // Every row keeps its own three ids (itself, Restore, Delete forever) while the list
            // moves, so a press on one row never counts as a click on another.
            ui.skip_ahead_auto_ids(3 * seen.start);
            let rows = self.bin_rows()[seen].to_vec();
            for b in rows {
                let (r, _) = ui.allocate_exact_size(vec2(w, tall), Sense::hover());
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
                    format!("from {from} · {} {}", self.binned_by(&b), ago(b.deleted)),
                    FontId::proportional(12.0),
                    theme::text_dim(),
                );
                let restore = Rect::from_min_size(r.right_top() + vec2(-260.0, 6.0), vec2(96.0, ROW - 6.0));
                let purge = Rect::from_min_size(r.right_top() + vec2(-156.0, 6.0), vec2(150.0, ROW - 6.0));
                let rr = ui.put(restore, house::secondary_in("Restore", ACCENT));
                house::target(ui.ctx(), &format!("bin:restore:{}", b.name), rr.rect);
                if rr.clicked() {
                    self.restore_from_bin(ui.ctx(), &b);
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
                    self.open_purge(Some(b.clone()));
                }
            }
        });
    }
}

impl Home {
    /// The top of the Storage view: what my files and my bin take, and the link to the bin.
    pub(super) fn storage_header(&mut self, ui: &mut Ui) {
        let words = match self.storage {
            None => "Your files, biggest first.".to_string(),
            Some((used, bin, _, _)) => {
                let used = used.map(|n| format!("{} used by your files, biggest first.", size_text(n)));
                let bin = bin.map(|n| format!("The bin holds {} more.", size_text(n)));
                let used = used.unwrap_or_else(|| "How much your files use is not known right now.".into());
                format!("{used} {}", bin.unwrap_or_else(|| "How much the bin holds is not known right now.".into()))
            }
        };
        ui.horizontal(|ui| {
            house::note(ui, &words);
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
