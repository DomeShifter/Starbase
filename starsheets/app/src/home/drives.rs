//! Shared drives in Drive (card 303 slice 4): the "Shared drives" part of the side menu, the
//! Shared drives page, browsing a drive (`View::Drive(id, path)`, path = `+<id>/…`), the drive's
//! bar (members, role, Bin, Members) and the drive's own Bin (`View::DriveBin(id)`).
//! The server routes are `api/drives` (slices 1-3) and `api/bin?drive=<id>`.

use super::*;
use crate::foldertree;

/// One drive I'm in, as `GET api/drives` lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct DriveInfo {
    pub id: String,
    pub name: String,
    /// The server's role word: "owner" (Manager), "edit" (Editor) or "view" (Viewer).
    pub role: String,
    pub members: u64,
}

impl DriveInfo {
    pub(super) fn manager(&self) -> bool {
        starbase_design::Role::or_viewer(Some(&self.role)).is_owner()
    }
    pub(super) fn editor_or_more(&self) -> bool {
        starbase_design::Role::or_viewer(Some(&self.role)).can_edit()
    }
}

/// The label of the create button, menu row and dialog.
pub(super) const NEW_DRIVE: &str = "New shared drive";

/// Under the greyed New of a Viewer (design v2 Minor 3).
pub(super) const DRIVE_VIEW_ONLY: &str = "You can only view this drive";
/// The Viewer's note under the drive bar (design v2 Minor 5).
pub(super) const DRIVE_VIEWER_NOTE: &str = "You can open and download files here. To add or change files, ask a Manager to make you an Editor.";
/// Why a Viewer's Bin button is greyed (critic Minor: greyed with a reason, never hidden).
pub(super) const DRIVE_BIN_VIEWER: &str = "Only Managers and Editors can open this drive's bin";
/// Why an Editor's Delete forever and Empty bin are greyed.
pub(super) const DRIVE_BIN_MANAGER_ONLY: &str = "Only a Manager can delete forever";
/// The top line of a drive's Bin page.
pub(super) const DRIVE_BIN_LINE: &str = "Things in this drive's bin are deleted for good after 30 days. Managers and Editors can restore them.";

/// The role as people read it.
pub(super) fn role_label(role: &str) -> &'static str {
    match role {
        "owner" => "Manager",
        "edit" => "Editor",
        _ => "Viewer",
    }
}

/// The drive id of a drive path (`+k3j9/Trips` → `k3j9`).
pub(super) fn drive_id_of(path: &str) -> Option<&str> {
    let rest = path.strip_prefix('+')?;
    Some(rest.split('/').next().unwrap_or(rest)).filter(|s| !s.is_empty())
}

/// Reads `GET api/drives` (`{drives:[{id,name,role,members}]}`), sorted as the server sends it.
pub(super) fn parse_drives(v: &Json) -> Vec<DriveInfo> {
    v["drives"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| {
            Some(DriveInfo {
                id: d["id"].as_str()?.to_string(),
                name: d["name"].as_str().unwrap_or("").to_string(),
                // The server names roles manager/editor/viewer; the app's own words are owner/edit/view.
                role: match d["role"].as_str() {
                    Some("manager" | "owner") => "owner",
                    Some("editor" | "edit") => "edit",
                    _ => "view",
                }
                .to_string(),
                members: d["members"].as_u64().unwrap_or(0),
            })
        })
        .collect()
}

/// "1 member" / "4 members".
pub(super) fn members_words(n: u64) -> String {
    if n == 1 { "1 member".into() } else { format!("{n} members") }
}

impl Home {
    pub(super) fn load_drives(&self, ctx: &egui::Context) {
        if !self.accounts {
            return;
        }
        call_any(&self.store, &self.inbox, ctx, Method::Get, "api/drives".into(), None, |r| match r {
            Ok(b) => Reply::Drives(Some(parse_drives(&serde_json::from_slice(&b).unwrap_or_default()))),
            // A server without shared drives (or one that can't answer) shows no section.
            Err(_) => Reply::Drives(None),
        });
    }

    pub(super) fn drive_info(&self, id: &str) -> Option<&DriveInfo> {
        self.drives.as_ref()?.iter().find(|d| d.id == id)
    }

    /// The drive the shown page belongs to (a drive folder or a drive's Bin).
    pub(super) fn shown_drive(&self) -> Option<&DriveInfo> {
        match self.view.as_ref()? {
            View::Drive(id, _) | View::DriveBin(id) => self.drive_info(id),
            _ => None,
        }
    }

    /// The shown page is a Bin (mine or a drive's).
    pub(super) fn bin_view(&self) -> bool {
        matches!(self.view, Some(View::Bin | View::DriveBin(_)))
    }

    /// The `api/bin…` query part for the shown Bin ("" for mine, `drive=<id>` for a drive's).
    pub(super) fn bin_query(&self) -> String {
        match &self.view {
            Some(View::DriveBin(id)) => format!("drive={}", enc(id)),
            _ => String::new(),
        }
    }

    /// Delete forever and Empty bin may be used here (my Bin, or a drive's Bin as its Manager).
    pub(super) fn bin_purge_allowed(&self) -> bool {
        match &self.view {
            Some(View::DriveBin(id)) => self.drive_info(id).is_some_and(DriveInfo::manager),
            _ => true,
        }
    }

    /// The drives part of the side menu: each drive (its name, the role as its grey words) and
    /// the folders inside it, ids `d:<path>`.
    pub(super) fn drive_nodes(&self, node: &dyn Fn(&str, &str, foldertree::Kind) -> foldertree::Node) -> Option<Vec<foldertree::Node>> {
        let drives = self.drives.as_ref()?;
        let mut out = Vec::new();
        for d in drives {
            let top = format!("+{}", d.id);
            let mut stack = vec![(top.clone(), None::<String>)];
            while let Some((path, parent)) = stack.pop() {
                let mut n = node("d", &path, foldertree::Kind::Drives);
                n.parent = parent;
                if path == top {
                    n.name = d.name.clone();
                    n.owner = Some(role_label(&d.role).to_string());
                }
                let kids = self.folder_children(&path);
                n.has_children = n.has_children || !kids.is_empty();
                let id = n.id.clone();
                out.push(n);
                for k in kids.into_iter().rev() {
                    stack.push((k, Some(id.clone())));
                }
            }
        }
        Some(out)
    }

    /// The Shared drives page: a table of every drive I'm in (name, my role, members), with
    /// "New shared drive" at the top right. With none, the empty state offers the same button.
    pub(super) fn drives_page_ui(&mut self, ui: &mut Ui) {
        let drives = self.drives.clone().unwrap_or_default();
        if drives.is_empty() {
            let hint = "A shared drive holds files that belong to a group, not to one person. Everyone you add can see them, and the files stay when someone leaves.";
            if house::empty_state(ui, Some("folder_shared"), "No shared drives yet", hint, Some(NEW_DRIVE)) {
                self.new_drive = Some(String::new());
            }
            return;
        }
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_max_width((ui.available_width() - 220.0).max(200.0));
                house::note(ui, "Files in a shared drive belong to the drive, not to one person. They stay when someone leaves.");
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let b = ui.add(house::secondary(NEW_DRIVE));
                house::target(ui.ctx(), "drive:drives:new", b.rect);
                if b.clicked() {
                    self.new_drive = Some(String::new());
                }
            });
        });
        ui.add_space(house::M);
        let w = ui.available_width();
        let (c2, c3) = (w * 0.55, w * 0.78);
        let head = ui.allocate_exact_size(egui::vec2(w, 24.0), Sense::hover()).0;
        for (x, t) in [(0.0, "Name"), (c2, "Your role"), (c3, "Members")] {
            house::target(
                ui.ctx(),
                &format!("drive:drives:col:{t}"),
                egui::Rect::from_min_size(head.left_top() + egui::vec2(x, 0.0), egui::vec2(80.0, 24.0)),
            );
            ui.painter().text(
                head.left_center() + egui::vec2(x + 8.0, 0.0),
                egui::Align2::LEFT_CENTER,
                t,
                egui::FontId::proportional(house::NOTE),
                theme::text_dim(),
            );
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for d in drives {
                let (rect, r) = ui.allocate_exact_size(egui::vec2(w, 44.0), Sense::click());
                if r.hovered() {
                    ui.painter().rect_filled(rect, 6, theme::hover());
                }
                let mid = rect.left_center();
                let font = egui::FontId::proportional(house::BODY);
                ui.painter().text(mid + egui::vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, &d.name, font.clone(), theme::text());
                ui.painter().text(mid + egui::vec2(c2 + 8.0, 0.0), egui::Align2::LEFT_CENTER, role_label(&d.role), font.clone(), theme::text_dim());
                ui.painter().text(mid + egui::vec2(c3 + 8.0, 0.0), egui::Align2::LEFT_CENTER, members_words(d.members), font, theme::text_dim());
                house::target(ui.ctx(), &format!("drive:drives:row:{}", d.name), rect);
                if r.clicked() {
                    self.navigate(View::Drive(d.id.clone(), format!("+{}", d.id)));
                }
            }
        });
    }

    /// "New shared drive" dialog: a name, then Create (POST api/drives). The person is the Manager.
    pub(super) fn new_drive_ui(&mut self, ctx: &egui::Context) {
        let Some(mut name) = self.new_drive.take() else { return };
        let (mut close, mut create, mut cancel) = (false, false, false);
        house::dialog(ctx, "new_shared_drive", 420.0, NEW_DRIVE, Some(&mut close), |ui| {
            let f = ui.add(house::field(&mut name, 15.0).hint_text("Name").desired_width(f32::INFINITY));
            f.request_focus();
            house::target(ui.ctx(), "drive:new:name", f.rect);
            ui.add_space(house::S);
            house::note(ui, "You'll be its Manager. You can add people next.");
            if let Some(e) = &self.new_drive_err {
                ui.label(RichText::new(e).color(house::ERROR).size(house::NOTE));
            }
            ui.add_space(house::M);
            match house::actions_gated(ui, &["Cancel", "Create"], !name.trim().is_empty()) {
                Some(0) => cancel = true,
                Some(1) => create = true,
                _ => {}
            }
        });
        close |= cancel;
        let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter)) && !name.trim().is_empty();
        if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.new_drive_err = None;
            return;
        }
        if create || enter {
            let body = serde_json::json!({ "name": name.trim(), "request_id": format!("{:x}", ctx.input(|i| i.time.to_bits())) });
            call_any(&self.store, &self.inbox, ctx, Method::Post, "api/drives".into(), Some(body.to_string().into_bytes()), |r| match r {
                Ok(b) => Reply::DriveMade(Ok(serde_json::from_slice::<Json>(&b)
                    .ok()
                    .and_then(|v| v["id"].as_str().map(str::to_string))
                    .unwrap_or_default())),
                Err((_, e)) => Reply::DriveMade(Err(e)),
            });
            self.new_drive_err = None;
            return;
        }
        self.new_drive = Some(name);
    }

    /// The bar under a drive folder's title: "4 members", "You're a Manager", then Bin and
    /// Members on the right. A Viewer's Bin is greyed with its reason (never hidden), and a
    /// Viewer reads what they can do under it.
    pub(super) fn drive_bar_ui(&mut self, ui: &mut Ui) {
        let Some(d) = self.shown_drive().cloned() else { return };
        ui.horizontal(|ui| {
            let m = ui.add(starbase_design::ui::chip(&house::house_look(), &members_words(d.members), false));
            house::target(ui.ctx(), "drive:bar:members", m.rect);
            let r = ui.add(starbase_design::ui::chip(
                &house::house_look(),
                &format!(
                    "You're {} {}",
                    if starbase_design::Role::or_viewer(Some(&d.role)) == starbase_design::Role::Editor { "an" } else { "a" },
                    role_label(&d.role)
                ),
                false,
            ));
            house::target(ui.ctx(), "drive:bar:role", r.rect);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Members keeps its word at every width (critic Minor: never icon-only at 640).
                let mem = ui.add(house::secondary("Members"));
                house::target(ui.ctx(), "drive:bar:members-button", mem.rect);
                egui::Popup::menu(&mem).show(|ui| {
                    house::menu(ui, 240.0);
                    house::note(ui, &format!("{} in this drive.", members_words(d.members)));
                });
                let bin = ui.add_enabled(d.editor_or_more(), house::secondary("Bin"));
                house::target(ui.ctx(), "drive:bar:bin", bin.rect);
                if !d.editor_or_more() {
                    bin.on_disabled_hover_text(DRIVE_BIN_VIEWER);
                } else if bin.clicked() {
                    self.navigate(View::DriveBin(d.id.clone()));
                    self.load_bin(ui.ctx());
                }
            });
        });
        if !d.editor_or_more() {
            let r = ui.label(RichText::new(DRIVE_VIEWER_NOTE).color(theme::text_dim()).size(house::NOTE));
            house::target(ui.ctx(), "drive:bar:viewer-note", r.rect);
        }
        ui.add_space(house::S);
    }

    /// What the test hook says about shared drives.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(super) fn drives_state(&self) -> Json {
        let shown = self.shown_drive();
        serde_json::json!({
            "drives": self.drives.as_ref().map(|v| v.iter().map(|d| serde_json::json!({ "id": d.id, "name": d.name, "role": role_label(&d.role) })).collect::<Vec<_>>()),
            "shown": shown.map(|d| serde_json::json!({ "id": d.id, "name": d.name, "role": role_label(&d.role) })),
            "bin_purge": self.bin_purge_allowed(),
            "move_in": self.drive_move_state(),
        })
    }
}
