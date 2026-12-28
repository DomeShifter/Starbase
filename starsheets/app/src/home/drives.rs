//! Shared drives in Drive (card 303 slice 4): the "Shared drives" part of the side menu, the
//! Shared drives page, browsing a drive (`View::Drive(id, path)`, path = `+<id>/…`), the drive's
//! bar (members, role, Bin, Members) and the drive's own Bin (`View::DriveBin(id)`).
//! The server routes are `api/drives` (slices 1-3) and `api/bin?drive=<id>`.

use super::*;
use crate::foldertree;
use starbase_design::Role;
use starbase_design::ui::share_dialog::{Kind, ShareDialog, ShareEvent, SharePerson};

/// Everything Home remembers about shared drives (card 348 H1a; moved out of `Home`, same names).
#[derive(Default)]
pub(super) struct DriveState {
    /// Shared drives I'm in (card 303); None until `api/drives` answers, or none on this server.
    pub(super) drives: Option<Vec<DriveInfo>>,
    /// Drives may be missing from that list: the server couldn't read a drive's record, or didn't answer.
    pub(super) drives_lost: bool,
    /// The "New shared drive" dialog's name while it is open.
    pub(super) new_drive: Option<String>,
    pub(super) new_drive_err: Option<String>,
    /// The Members window of the shown drive (card 303 S5).
    pub(super) drive_members: Option<DriveMembers>,
    /// Every opening of the Members window has its own number: only its own answers count.
    members_no: u64,
    /// Card 303 7b-B: a drive's Activity window.
    pub(super) drive_activity: Option<DriveActivity>,
    /// A Leave / Delete drive question (card 303 S5).
    pub(super) drive_ask: Option<DriveAsk>,
    /// The "added you" notice on show (drive id, name), and the drives already told this visit.
    pub(super) drive_notice: Option<(String, String)>,
    /// Who added me, for the notice on show (put back in the queue if another message takes the bar).
    pub(super) drive_notice_by: String,
    pub(super) drive_notice_seen: std::collections::HashSet<String>,
    /// Card 355 S6: "Ada shared Budget.xlsx with you" (share_notices.rs).
    pub(super) share_notices: starbase_design::ui::share_notice::ShareNotices,
    /// More "added you" notices waiting to be shown, one after another.
    pub(super) drive_notice_queue: std::collections::VecDeque<(String, String, String)>,
}

/// The answers about shared drives that come back to Home's inbox (card 348 H1c; were eight loose
/// `Home` reply kinds). Inside this file `Reply` is this enum; Home's own is `super::Reply`.
pub(super) enum Reply {
    /// `api/drives` (card 303); None = no shared drives on this server. Last: some may be missing.
    List(Option<Vec<DriveInfo>>, Vec<(String, String, String)>, bool),
    /// A move into a drive: the drive's members (`GET api/drives/<id>`), or None when the server
    /// could not say.
    MoveMembers(u64, Result<Json, Option<String>>),
    /// A move into a drive: one item's sharing (index).
    MoveShare(u64, usize, Result<Json, Option<String>>),
    /// A new shared drive was made (its id) or refused (why).
    Made(Result<String, String>),
    /// A drive's members (`api/drives/<id>`), the accounts (`api/users`), and the server's answer to
    /// a member save, Leave or Delete: (what, which drive, status, body). The number is the
    /// Members window's that asked.
    Detail(u64, Json),
    Users(u64, Json),
    /// A page of a drive's Activity: (drive id, an older page, status, body).
    Activity(String, bool, u16, Json),
    Answer(Step, AskedOf, u16, Json),
}

impl From<Reply> for super::Reply {
    fn from(r: Reply) -> Self {
        super::Reply::Drive(r)
    }
}

impl Home {
    /// One answer about shared drives arrived (each arm is what Home's inbox did before the move).
    pub(super) fn take_drive_reply(&mut self, ctx: &egui::Context, r: Reply) {
        match r {
            Reply::List(d, n, lost) => {
                (self.drv.drives, self.drv.drives_lost) = (d, lost);
                self.drive_notice_arrived(ctx, n);
            }
            Reply::MoveMembers(seq, v) => self.drive_move_answer(seq, v.map(|v| (None, v))),
            Reply::MoveShare(seq, i, v) => self.drive_move_answer(seq, v.map(|v| (Some(i), v))),
            Reply::Made(Ok(id)) => {
                self.load_drives(ctx);
                if !id.is_empty() {
                    self.navigate(View::Drive(id.clone(), format!("+{id}")));
                }
            }
            Reply::Detail(no, v) => self.take_drive_detail(no, v),
            Reply::Users(no, v) => self.take_drive_users(no, v),
            Reply::Activity(id, older, status, v) => self.take_drive_activity(&id, older, status, &v),
            Reply::Answer(step, of, status, v) => self.take_drive_answer(ctx, step, &of, status, &v),
            Reply::Made(Err(e)) => {
                self.drv.new_drive = Some(String::new());
                self.drv.new_drive_err = Some(e);
            }
        }
    }
}

/// One drive I'm in, as `GET api/drives` lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct DriveInfo {
    pub id: String,
    pub name: String,
    /// The server's role word: "owner" (Manager), "edit" (Editor) or "view" (Viewer).
    pub role: String,
    pub members: u64,
    /// When something in the drive last changed (seconds); 0 = the server couldn't say.
    pub changed: i64,
}

impl DriveInfo {
    pub(super) fn manager(&self) -> bool {
        starbase_design::Role::or_viewer(Some(&self.role)).is_owner()
    }
    pub(super) fn editor_or_more(&self) -> bool {
        starbase_design::Role::or_viewer(Some(&self.role)).can_edit()
    }
}

/// The drives table's last column.
pub(super) const LAST_CHANGED: &str = "Last changed";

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
pub(super) const DRIVE_BIN_LINE: &str = "Managers and Editors can restore things from this drive's bin.";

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
                changed: d["changed"].as_i64().unwrap_or(0),
            })
        })
        .collect()
}

/// Every "Ada added you to the shared drive Family" notice (`api/drives` "notices", card 303 S7b):
/// (drive id, drive name, who added me), in the server's order. Other kinds are not shown yet and
/// are left alone.
pub(super) fn parse_notices(v: &Json) -> Vec<(String, String, String)> {
    let Some(list) = v["notices"].as_array() else { return Vec::new() };
    list.iter()
        .filter(|n| n["kind"] == "added")
        .filter_map(|n| Some((n["drive"].as_str()?.to_string(), n["name"].as_str()?.to_string(), n["by"].as_str().unwrap_or("").to_string())))
        .collect()
}

/// The owner name of the "added you" toast (house::toast_two).
pub(super) const NOTICE_OWNER: &str = "drive-notice";

/// "1 member" / "4 members".
pub(super) fn members_words(n: u64) -> String {
    if n == 1 { "1 member".into() } else { format!("{n} members") }
}

impl Home {
    pub(super) fn load_drives(&self, ctx: &egui::Context) {
        if !self.accounts {
            return;
        }
        self.load_share_notices(ctx);
        call_any(&self.store, &self.inbox, ctx, Method::Get, "api/drives".into(), None, |r| match r {
            Ok(b) => {
                let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                Reply::List(Some(parse_drives(&v)), parse_notices(&v), v["incomplete"].as_bool() == Some(true)).into()
            }
            // A server without shared drives (or one that can't answer) shows no section.
            Err(_) => Reply::List(None, Vec::new(), true).into(),
        });
    }

    /// New "added you" notices: each is shown once this visit as a toast with Open and Dismiss,
    /// one after another (the next appears after Open or Dismiss). A notice stays on the server
    /// until its own Open or Dismiss is clicked.
    pub(super) fn drive_notice_arrived(&mut self, ctx: &egui::Context, list: Vec<(String, String, String)>) {
        for n in list {
            if self.drv.drive_notice_seen.insert(n.0.clone()) {
                self.drv.drive_notice_queue.push_back(n);
            }
        }
        self.drive_notice_next(ctx);
    }

    /// Shows the next waiting notice, when none is on show.
    fn drive_notice_next(&mut self, ctx: &egui::Context) {
        // Never pushes another message out unseen (the share notice, an Undo): waits its turn,
        // `drive_notice_ui` tries again every frame.
        if self.drv.drive_notice.is_some()
            || self.own_message(ctx)
            || starbase_design::ui::message_bar::current(ctx).is_some_and(|m| m.owner != NOTICE_OWNER)
        {
            return;
        }
        let Some((id, name, by)) = self.drv.drive_notice_queue.pop_front() else { return };
        let who = if by.is_empty() { "Someone".to_string() } else { self.person(&by) };
        crate::house::toast_two(ctx, NOTICE_OWNER, &format!("{who} added you to the shared drive {name}"), "Open", "Dismiss");
        self.drv.drive_notice = Some((id, name));
        self.drv.drive_notice_by = by;
    }

    /// Open goes to the drive; Open and Dismiss both clear ONLY the notice that was shown (by its
    /// drive id), then the next waiting one is shown.
    pub(super) fn drive_notice_ui(&mut self, ctx: &egui::Context) {
        if self.own_message(ctx) {
            if let Some((id, name)) = self.drv.drive_notice.take() {
                self.drv.drive_notice_queue.push_front((id, name, self.drv.drive_notice_by.clone()));
                starbase_design::ui::message_bar::clear(ctx, NOTICE_OWNER);
            }
            return;
        }
        let open = crate::house::toast_first(ctx, NOTICE_OWNER);
        if !open && !crate::house::toast_second(ctx, NOTICE_OWNER) {
            match (&self.drv.drive_notice, starbase_design::ui::message_bar::current(ctx)) {
                (None, _) => self.drive_notice_next(ctx),
                (Some(_), Some(m)) if m.owner == NOTICE_OWNER => {}
                // Another message took the bar before it was read: it goes back to wait its turn.
                (Some((id, name)), Some(_)) => {
                    self.drv.drive_notice_queue.push_front((id.clone(), name.clone(), self.drv.drive_notice_by.clone()));
                    self.drv.drive_notice = None;
                }
                // The bar timed out: it stays on the server (and in `drive_notice_seen`), so it is
                // not shown again this visit, but the next one is not held up behind it.
                (Some(_), None) => {
                    self.drv.drive_notice = None;
                    self.drive_notice_next(ctx);
                }
            }
            return;
        }
        self.drive_notice_closed(ctx, open);
    }

    pub(super) fn drive_notice_closed(&mut self, ctx: &egui::Context, open: bool) {
        let Some((id, _)) = self.drv.drive_notice.take() else { return };
        let body = serde_json::to_vec(&serde_json::json!({ "drive": id })).ok();
        call_any(&self.store, &self.inbox, ctx, Method::Delete, "api/drives/notices".into(), body, |_| Reply::Made(Ok(String::new())).into());
        if open {
            self.navigate(View::Drive(id.clone(), format!("+{id}")));
        }
        self.drive_notice_next(ctx);
    }

    pub(super) fn drive_info(&self, id: &str) -> Option<&DriveInfo> {
        self.drv.drives.as_ref()?.iter().find(|d| d.id == id)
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
        let drives = self.drv.drives.as_ref()?;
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
        let drives = self.drv.drives.clone().unwrap_or_default();
        if drives.is_empty() {
            let hint = "A shared drive holds files that belong to a group, not to one person. Everyone you add can see them, and the files stay when someone leaves.";
            if house::empty_state(ui, Some("folder_shared"), "No shared drives yet", hint, Some(NEW_DRIVE)) {
                self.drv.new_drive = Some(String::new());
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
                    self.drv.new_drive = Some(String::new());
                }
            });
        });
        ui.add_space(house::M);
        let w = ui.available_width();
        let (c2, c3, c4) = (w * 0.42, w * 0.60, w * 0.78);
        let head = ui.allocate_exact_size(egui::vec2(w, 24.0), Sense::hover()).0;
        for (x, t) in [(0.0, "Name"), (c2, "Your role"), (c3, "Members"), (c4, LAST_CHANGED)] {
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
                ui.painter().text(
                    mid + egui::vec2(c3 + 8.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    members_words(d.members),
                    font.clone(),
                    theme::text_dim(),
                );
                let when = if d.changed > 0 { ago(d.changed) } else { "-".to_string() };
                ui.painter().text(mid + egui::vec2(c4 + 8.0, 0.0), egui::Align2::LEFT_CENTER, when, font, theme::text_dim());
                house::target(ui.ctx(), &format!("drive:drives:row:{}", d.name), rect);
                if r.clicked() {
                    self.navigate(View::Drive(d.id.clone(), format!("+{}", d.id)));
                }
            }
        });
    }

    /// "New shared drive" dialog: a name, then Create (POST api/drives). The person is the Manager.
    pub(super) fn new_drive_ui(&mut self, ctx: &egui::Context) {
        let Some(mut name) = self.drv.new_drive.take() else { return };
        let (mut close, mut create, mut cancel) = (false, false, false);
        house::dialog(ctx, "new_shared_drive", 420.0, NEW_DRIVE, Some(&mut close), |ui| {
            let f = ui.add(
                house::field(&mut starbase_design::half_written::WindowField(&mut name), 15.0)
                    .hint_text("Name")
                    .desired_width(f32::INFINITY)
                    .return_key(None),
            );
            starbase_design::ui::keep_keys(ui, &f, egui::Rect::EVERYTHING, false);
            house::target(ui.ctx(), "drive:new:name", f.rect);
            ui.add_space(house::S);
            house::note(ui, "You'll be its Manager. You can add people next.");
            if let Some(e) = &self.drv.new_drive_err {
                ui.add(starbase_design::ui::copyable(RichText::new(e).color(house::ERROR).size(house::NOTE)));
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
            self.drv.new_drive_err = None;
            return;
        }
        if create || enter {
            let body = serde_json::json!({ "name": name.trim(), "request_id": format!("{:x}", ctx.input(|i| i.time.to_bits())) });
            call_any(&self.store, &self.inbox, ctx, Method::Post, "api/drives".into(), Some(body.to_string().into_bytes()), |r| match r {
                Ok(b) => {
                    Reply::Made(Ok(serde_json::from_slice::<Json>(&b).ok().and_then(|v| v["id"].as_str().map(str::to_string)).unwrap_or_default()))
                        .into()
                }
                Err((_, e)) => Reply::Made(Err(e)).into(),
            });
            self.drv.new_drive_err = None;
            return;
        }
        self.drv.new_drive = Some(name);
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
                if mem.clicked() {
                    self.open_drive_members(ui.ctx(), &d);
                }
                let more = ui.add(house::secondary("More"));
                house::target(ui.ctx(), "drive:bar:more", more.rect);
                egui::Popup::menu(&more).show(|ui| {
                    house::menu(ui, 260.0);
                    // Card 303 7b-B: every member, Viewers too, reads the drive's Activity.
                    if house::menu_row(ui, Some("history"), "Activity", "", true) {
                        self.open_drive_activity(ui.ctx(), &d);
                        ui.close();
                    }
                    if house::menu_row(ui, Some("group"), "Members", "", true) {
                        self.open_drive_members(ui.ctx(), &d);
                        ui.close();
                    }
                    if house::menu_row(ui, Some("logout"), "Leave drive", "", true) {
                        self.drv.drive_ask = Some(DriveAsk::new(&d, Step::Leave));
                        ui.close();
                    }
                    house::menu_sep(ui);
                    if house::menu_row_danger(ui, Some("delete"), "Delete drive", "", d.manager()) {
                        let of = AskedOf { id: d.id.clone(), name: d.name.clone(), ..Default::default() };
                        self.drive_call(
                            ui.ctx(),
                            Method::Delete,
                            format!("api/drives/{}", enc(&d.id)),
                            Some(serde_json::json!({})),
                            Step::Delete,
                            of,
                        );
                        self.drv.drive_ask = Some(DriveAsk::new(&d, Step::Delete));
                        ui.close();
                    }
                    if !d.manager() {
                        house::note(ui, DRIVE_DELETE_MANAGERS);
                    }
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
            "drives": self.drv.drives.as_ref().map(|v| v.iter().map(|d| serde_json::json!({ "id": d.id, "name": d.name, "role": role_label(&d.role), "changed": if d.changed > 0 { ago(d.changed) } else { "-".to_string() } })).collect::<Vec<_>>()),
            "shown": shown.map(|d| serde_json::json!({ "id": d.id, "name": d.name, "role": role_label(&d.role) })),
            "bin_purge": self.bin_purge_allowed(),
            "move_in": self.drive_move_state(),
            "share_notice": self.drv.share_notices.snapshot(),
            "notice": self.drv.drive_notice.as_ref().map(|(id, name)| serde_json::json!({ "drive": id, "name": name })),
            // The Leave / Delete question: what step, whether it is the "this deletes the empty drive" warning, and the server's refusal words.
            "ask": self.drv.drive_ask.as_ref().map(|a| serde_json::json!({ "step": format!("{:?}", a.step), "confirm": a.confirm, "refused": a.refused, "waiting": a.waiting })),
            "members_open": self.drv.drive_members.as_ref().map(|m| m.id.clone()),
            // The Activity window: its drive, rows as shown, whether older lines wait, and the 404 page.
            "activity": self.drv.drive_activity.as_ref().map(|a| serde_json::json!({
                "id": a.id, "loaded": a.loaded, "gone": a.gone, "more": a.more, "waiting": a.waiting, "error": a.error,
                "rows": a.lines.iter().filter_map(|e| super::activity::drive_row(e, &self.space, &a.name)).collect::<Vec<_>>(),
            })),
        })
    }
}

/// A drive's Activity window (card 303 slice 7b-B): the lines read so far, newest first.
#[derive(Default)]
pub(super) struct DriveActivity {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) lines: Vec<Json>,
    /// The server has older lines (`before=<n>` of the last one).
    pub(super) more: bool,
    pub(super) loaded: bool,
    pub(super) waiting: bool,
    /// 404: not a member (any more), or the drive is gone.
    pub(super) gone: bool,
    pub(super) error: Option<String>,
}

/// The Activity window's words.
pub(super) const ACTIVITY_EMPTY: &str = "Nothing has happened in this drive since you joined.";
pub(super) const ACTIVITY_GONE: &str = "This drive is no longer available to you.";

impl Home {
    pub(super) fn open_drive_activity(&mut self, ctx: &egui::Context, d: &DriveInfo) {
        self.drv.drive_activity = Some(DriveActivity { id: d.id.clone(), name: d.name.clone(), ..Default::default() });
        self.load_drive_activity(ctx, None);
    }

    /// Asks for a page: the newest, or the one before line `before`.
    fn load_drive_activity(&mut self, ctx: &egui::Context, before: Option<u64>) {
        let Some(a) = self.drv.drive_activity.as_mut() else { return };
        a.waiting = true;
        let id = a.id.clone();
        let url = format!("api/drives/{}/activity{}", enc(&id), before.map(|n| format!("?before={n}")).unwrap_or_default());
        let (inbox, c2) = (self.inbox.clone(), ctx.clone());
        self.store.call_if(
            ctx,
            Method::Get,
            &url,
            None,
            None,
            Box::new(move |answer| {
                let (s, v) = match answer {
                    Ok((s, b)) => (s, serde_json::from_slice(&b).unwrap_or_default()),
                    Err(e) => (0, serde_json::json!({ "error": e })),
                };
                inbox.borrow_mut().push(Reply::Activity(id, before.is_some(), s, v).into());
                c2.request_repaint();
            }),
        );
    }

    /// A page of Activity. Only a 200 with a list changes the rows; 404 shows the not-available
    /// words; anything else keeps what is shown and says why.
    pub(super) fn take_drive_activity(&mut self, id: &str, older: bool, status: u16, v: &Json) {
        let Some(a) = self.drv.drive_activity.as_mut().filter(|a| a.id == id) else { return };
        a.waiting = false;
        match (status, v["activity"].as_array()) {
            (404, _) => {
                a.gone = true;
                a.lines.clear();
                a.more = false;
            }
            (200, Some(list)) => {
                if !older {
                    a.lines.clear();
                }
                a.lines.extend(list.iter().cloned());
                a.more = v["more"].as_bool() == Some(true);
                a.loaded = true;
                a.error = None;
            }
            _ => a.error = Some(crate::home::photos::said(v, status)),
        }
    }

    pub(super) fn drive_activity_ui(&mut self, ctx: &egui::Context) {
        let Some(a) = self.drv.drive_activity.as_ref() else { return };
        let (mut close, mut older) = (false, None);
        let title = format!("Activity in {}", a.name);
        house::dialog(ctx, "drive_activity", 560.0, &title, None, |ui| {
            if a.gone {
                let r = ui.label(RichText::new(ACTIVITY_GONE).size(house::BODY).color(theme::text()));
                house::target(ui.ctx(), "drive:activity:gone", r.rect);
            } else if !a.loaded && a.error.is_none() {
                starbase_design::ui::loading_line(ui, crate::theme::look());
            } else if a.loaded && a.lines.is_empty() {
                let r = ui.label(RichText::new(ACTIVITY_EMPTY).size(house::BODY).color(theme::text_dim()));
                house::target(ui.ctx(), "drive:activity:empty", r.rect);
            }
            if let Some(e) = &a.error {
                ui.add(starbase_design::ui::copyable(RichText::new(e).size(house::NOTE).color(theme::text_dim())));
            }
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                let bold = starbase_design::header::bold(ui.ctx(), house::BODY);
                let rows = a.lines.iter().filter_map(|e| Some((e, super::activity::drive_parts(e, &self.space, &a.name)?)));
                for (i, (e, parts)) in rows.enumerate() {
                    let row = ui.horizontal(|ui| {
                        let by = e["by"].as_str().unwrap_or("");
                        let shown = parts.first().map_or("", |p| p.0.as_str());
                        starbase_design::account::avatar(
                            ui,
                            shown,
                            &starbase_design::people::css(starbase_design::people::person_colour(by)),
                            None,
                            32.0,
                        );
                        let mut job = egui::text::LayoutJob::default();
                        for (w, strong) in &parts {
                            let font = if *strong { bold.clone() } else { egui::FontId::proportional(house::BODY) };
                            job.append(w, 0.0, egui::text::TextFormat::simple(font, theme::text()));
                        }
                        job.wrap.max_width = ui.available_width() - 110.0;
                        ui.label(job);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(super::activity::drive_time(e)).size(house::NOTE).color(theme::text_dim()));
                        });
                    });
                    house::target(ui.ctx(), &format!("drive:activity:row:{i}"), row.response.rect);
                    ui.separator();
                }
                if a.more {
                    let r = ui.add_enabled(!a.waiting, house::secondary("Show older"));
                    house::target(ui.ctx(), "drive:activity:older", r.rect);
                    if r.clicked() {
                        older = a.lines.last().and_then(|l| l["n"].as_u64());
                    }
                }
            });
            ui.add_space(house::M);
            if house::actions(ui, &["Close"]) == Some(0) {
                close = true;
            }
        });
        if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.drv.drive_activity = None;
        } else if older.is_some() {
            self.load_drive_activity(ctx, older);
        }
    }
}

/// Why Delete drive is greyed for an Editor or a Viewer.
pub(super) const DRIVE_DELETE_MANAGERS: &str = "Only the drive's Managers can delete it.";

/// What a drive request was for (its answer is told apart by this).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Save,
    Leave,
    Delete,
}

/// Which drive a Save, Leave or Delete was for, and which opening of the Members window sent it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct AskedOf {
    pub id: String,
    pub name: String,
    pub members_no: u64,
}

/// The state of the Members window: the drive, the server's two answers, the window.
pub(super) struct DriveMembers {
    no: u64,
    id: String,
    name: String,
    detail: Option<Json>,
    users: Option<Json>,
    dialog: Option<ShareDialog>,
}

/// A Leave or Delete question. `confirm` = the server said "this deletes the empty drive".
pub(super) struct DriveAsk {
    id: String,
    name: String,
    step: Step,
    members: u64,
    /// The server asked for the second, clear warning (empty drive).
    confirm: bool,
    /// The server refused: its words are shown with only a Close button.
    refused: Option<String>,
    /// Asked, waiting for the answer (no window yet for a Delete).
    waiting: bool,
}

impl DriveAsk {
    pub(super) fn new(d: &DriveInfo, step: Step) -> Self {
        DriveAsk { id: d.id.clone(), name: d.name.clone(), step, members: d.members, confirm: false, refused: None, waiting: step == Step::Delete }
    }
}

impl Home {
    /// One drive request; the answer comes back as `Reply::Answer(step, of, status, body)`.
    pub(super) fn drive_call(&self, ctx: &egui::Context, method: Method, url: String, body: Option<Json>, step: Step, of: AskedOf) {
        let (inbox, c2) = (self.inbox.clone(), ctx.clone());
        self.store.call_if(
            ctx,
            method,
            &url,
            body.map(|b| b.to_string().into_bytes()),
            None,
            Box::new(move |answer| {
                let (s, v) = match answer {
                    Ok((s, b)) => (s, serde_json::from_slice(&b).unwrap_or_default()),
                    Err(e) => (0, serde_json::json!({ "error": e })),
                };
                inbox.borrow_mut().push(Reply::Answer(step, of, s, v).into());
                c2.request_repaint();
            }),
        );
    }

    fn get_drive(&self, ctx: &egui::Context, url: String, make: impl FnOnce(Json) -> Reply + 'static) {
        call_any(&self.store, &self.inbox, ctx, Method::Get, url, None, move |r| match r {
            Ok(b) => make(serde_json::from_slice(&b).unwrap_or_default()).into(),
            Err(_) => make(Json::Null).into(),
        });
    }

    pub(super) fn open_drive_members(&mut self, ctx: &egui::Context, d: &DriveInfo) {
        let read_only = !d.manager();
        let dialog = (!read_only).then(|| {
            let mut s = ShareDialog::new(Kind::Drive, &d.name);
            // No one is "the owner": every Manager can change every other member.
            s.owner = Some(String::new());
            s
        });
        self.drv.members_no += 1;
        let no = self.drv.members_no;
        self.drv.drive_members = Some(DriveMembers { no, id: d.id.clone(), name: d.name.clone(), detail: None, users: None, dialog });
        self.get_drive(ctx, format!("api/drives/{}", enc(&d.id)), move |v| Reply::Detail(no, v));
        self.get_drive(ctx, "api/users".into(), move |v| Reply::Users(no, v));
    }

    pub(super) fn take_drive_detail(&mut self, no: u64, v: Json) {
        if let Some(m) = self.drv.drive_members.as_mut().filter(|m| m.no == no) {
            m.detail = Some(v);
            m.load();
        }
    }

    pub(super) fn take_drive_users(&mut self, no: u64, v: Json) {
        if let Some(m) = self.drv.drive_members.as_mut().filter(|m| m.no == no) {
            m.users = Some(v);
            m.load();
        }
    }

    /// The server's answer to a member save, Leave or Delete. Anything but a clear yes leaves
    /// everything as it was and says why. A window or question about something else stays as it is.
    pub(super) fn take_drive_answer(&mut self, ctx: &egui::Context, step: Step, of: &AskedOf, status: u16, v: &Json) {
        let words = crate::home::photos::said(v, status);
        // 0 = no answer at all (the request failed): not a yes.
        let yes = (200..400).contains(&status);
        match step {
            Step::Save => {
                let own = self.drv.drive_members.as_mut().filter(|m| m.no == of.members_no);
                if yes {
                    if own.is_some() {
                        self.drv.drive_members = None;
                        house::toast(ctx, "Members saved");
                    } else {
                        house::toast(ctx, &format!("Members of {} saved", of.name));
                    }
                    self.load_drives(ctx);
                } else if let Some(d) = own.and_then(|m| m.dialog.as_mut()) {
                    d.failed(&words);
                } else {
                    house::toast(ctx, &format!("Members of {}: {words}", of.name));
                }
            }
            Step::Leave | Step::Delete => {
                let own = self.drv.drive_ask.as_mut().filter(|a| a.step == step && a.id == of.id);
                if yes {
                    let verb = if step == Step::Leave && v["left"] == true { "You left" } else { "Deleted" };
                    if own.is_some() {
                        self.drv.drive_ask = None;
                    }
                    if self.drv.drive_members.as_ref().is_some_and(|m| m.id == of.id) {
                        self.drv.drive_members = None;
                    }
                    house::toast(ctx, &format!("{verb} {}", of.name));
                    self.load_drives(ctx);
                    if !matches!(&self.view, Some(View::Drive(id, _) | View::DriveBin(id)) if *id != of.id) {
                        self.navigate(View::Drives);
                    }
                    return;
                }
                let Some(ask) = own else {
                    // Asking "really delete it?" about a question that is gone would be a new question.
                    if v["confirm"] != "delete" {
                        house::toast(ctx, &format!("{}: {words}", of.name));
                    }
                    return;
                };
                ask.waiting = false;
                if status == 409 && v["confirm"] == "delete" {
                    ask.confirm = true;
                    ask.refused = None;
                } else {
                    ask.refused = Some(words);
                }
            }
        }
    }

    pub(super) fn drive_members_ui(&mut self, ctx: &egui::Context) {
        let Some(m) = self.drv.drive_members.as_mut() else { return };
        let mut save = None;
        let mut close = false;
        if let Some(d) = m.dialog.as_mut() {
            let out = d.show(ctx, &house::house_look(), "drive_members");
            if let Some(r) = out.dialog {
                house::target(ctx, "drive:members:dialog", r);
            }
            for (name, rect) in [
                ("share: search", out.search),
                ("share: cancel", out.buttons.first().copied().filter(|_| out.buttons.len() == 2)),
                ("share: close", out.buttons.first().copied().filter(|_| !d.loaded)),
                ("share: save", out.buttons.get(1).copied().filter(|_| d.loaded)),
            ] {
                if let Some(r) = rect {
                    house::target(ctx, name, r);
                }
            }
            for (u, tick, menu) in &out.rows {
                house::target(ctx, &format!("share: add {u}"), *tick);
                house::target(ctx, &format!("share: role {u}"), *menu);
            }
            for (u, w, r) in &out.options {
                house::target(ctx, &format!("share: option {u} {w}"), *r);
            }
            starbase_design::typing::consume_escape(ctx);
            match out.event {
                Some(ShareEvent::Close) => close = true,
                Some(ShareEvent::Save { .. }) => save = Some((AskedOf { id: m.id.clone(), name: m.name.clone(), members_no: m.no }, m.to_send())),
                Some(ShareEvent::Retry) => {
                    let d = DriveInfo { id: m.id.clone(), name: m.name.clone(), role: "owner".into(), ..Default::default() };
                    self.open_drive_members(ctx, &d);
                    return;
                }
                _ => {}
            }
        } else {
            let (id, name) = (m.id.clone(), m.name.clone());
            let list: Vec<(String, String, String)> = m
                .detail
                .as_ref()
                .map(|d| {
                    d["members"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|p| {
                            (
                                p["name"].as_str().unwrap_or("").to_string(),
                                p["username"].as_str().unwrap_or("").to_string(),
                                role_label(&parse_role(p["role"].as_str())).to_string(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            let loaded = m.detail.is_some();
            house::dialog(ctx, "drive_members_read", 460.0, &format!("Members of {name}"), None, |ui| {
                house::note(ui, "Only a Manager can add people, change roles or remove members.");
                ui.add_space(house::S);
                if !loaded {
                    starbase_design::ui::loading_line(ui, crate::theme::look());
                }
                let same = starbase_design::people::SameNames::of_people(list.iter().map(|(n, u, _)| (n.as_str(), u.as_str())));
                for (n, u, r) in &list {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(r).size(house::NOTE).color(theme::text_dim()));
                            let room = ui.available_width();
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                let who = starbase_design::ui::PersonName {
                                    name: n,
                                    username: u,
                                    tag: same.username_shown(n, u, ""),
                                    ..Default::default()
                                };
                                let l = starbase_design::ui::person_name(ui, crate::theme::look(), who, room);
                                house::target(ui.ctx(), &format!("drive:members:row:{u}"), l.rect);
                            });
                        });
                    });
                }
                ui.add_space(house::M);
                if house::actions(ui, &["Close"]) == Some(0) {
                    close = true;
                }
            });
            let _ = id;
            close |= ctx.input(|i| i.key_pressed(egui::Key::Escape));
        }
        if close {
            self.drv.drive_members = None;
        }
        if let Some((of, body)) = save {
            self.drive_call(ctx, Method::Put, format!("api/drives/{}/members", enc(&of.id)), Some(body), Step::Save, of);
        }
    }

    /// The Leave / Delete windows. Enter never confirms: only a click on the button does.
    pub(super) fn drive_ask_ui(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.drv.drive_ask.as_ref() else { return };
        if ask.waiting {
            return;
        }
        let (id, name, step, others) = (ask.id.clone(), ask.name.clone(), ask.step, ask.members.saturating_sub(1));
        let (confirm, refused) = (ask.confirm, ask.refused.clone());
        let title = match (&refused, confirm, step) {
            (Some(_), _, Step::Delete) => format!("{name} can't be deleted yet"),
            (Some(_), _, _) => format!("You can't leave {name} yet"),
            (None, true, Step::Delete) => format!("Delete {name}?"),
            (None, true, _) => format!("Leave and delete {name}?"),
            (None, false, _) => format!("Leave {name}?"),
        };
        let (mut close, mut go) = (false, false);
        house::dialog(ctx, "drive_ask", 460.0, &title, None, |ui| {
            let line = match (&refused, confirm, step) {
                (Some(w), _, _) => w.clone(),
                (None, true, Step::Delete) => {
                    format!("{name} is empty. Deleting it removes it for its {} too. This can't be undone here.", members_words(others + 1))
                }
                (None, true, _) if others == 0 => format!("{name} is empty, so leaving deletes it. This can't be undone here."),
                (None, true, _) => format!(
                    "{name} is empty, so leaving deletes it, and {} lose it too. This can't be undone here.",
                    if others == 1 { "the 1 other member".to_string() } else { format!("the {others} other members") }
                ),
                (None, false, _) => format!("You'll lose access to its files. They stay in the drive for the other {}.", members_words(others)),
            };
            let l = ui.label(RichText::new(line).size(house::BODY).color(theme::text()));
            house::target(ui.ctx(), "drive:ask:text", l.rect);
            ui.add_space(house::M);
            if refused.is_some() {
                if house::actions(ui, &["Close"]) == Some(0) {
                    close = true;
                }
            } else {
                let go_label = match (confirm, step) {
                    (true, Step::Delete) => "Delete drive",
                    (true, _) => "Leave and delete drive",
                    _ => "Leave",
                };
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let b = if confirm { ui.add(house::danger(go_label)) } else { ui.add(house::primary(go_label)) };
                        house::target(ui.ctx(), "drive:ask:go", b.rect);
                        go = b.clicked();
                        let c = ui.add(house::secondary("Cancel"));
                        house::target(ui.ctx(), "drive:ask:cancel", c.rect);
                        close |= c.clicked();
                    });
                });
            }
        });
        close |= ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if close {
            self.drv.drive_ask = None;
        } else if go {
            if let Some(a) = self.drv.drive_ask.as_mut() {
                a.waiting = true;
            }
            let body = if confirm { serde_json::json!({ "confirm": "delete" }) } else { serde_json::json!({}) };
            let url = format!("api/drives/{}", enc(&id));
            let of = AskedOf { id, name, ..Default::default() };
            match step {
                Step::Delete => self.drive_call(ctx, Method::Delete, url, Some(body), Step::Delete, of),
                _ => self.drive_call(ctx, Method::Post, format!("{url}/leave"), Some(body), Step::Leave, of),
            }
        }
    }
}

fn parse_role(w: Option<&str>) -> String {
    match w {
        Some("manager" | "owner") => "owner",
        Some("editor" | "edit") => "edit",
        _ => "view",
    }
    .to_string()
}

impl DriveMembers {
    /// Fills the window once both answers are in: the members with their roles, everyone else
    /// without access, and my own role.
    fn load(&mut self) {
        let (Some(d), Some(detail), Some(users)) = (self.dialog.as_mut(), &self.detail, &self.users) else { return };
        if d.loaded {
            return;
        }
        let me = detail["role"].as_str().map(|r| Role::or_viewer(Some(r))).unwrap_or(Role::Viewer);
        let person = |p: &Json, role: Option<Role>| SharePerson {
            username: p["username"].as_str().unwrap_or("").into(),
            name: p["name"].as_str().unwrap_or("").into(),
            colour: p["colour"].as_str().unwrap_or("").into(),
            role,
            you: false,
        };
        let with: Vec<SharePerson> =
            detail["members"].as_array().into_iter().flatten().map(|m| person(m, Some(Role::or_viewer(m["role"].as_str())))).collect();
        let everyone: Vec<SharePerson> = users.as_array().into_iter().flatten().map(|u| person(u, None)).collect();
        d.load(with, everyone, None, me);
    }

    /// The whole list Done sends: everyone ticked, with the server's role words, and the version
    /// the list was read at (a stale list is refused by the server).
    fn to_send(&self) -> Json {
        let (Some(d), Some(detail)) = (self.dialog.as_ref(), &self.detail) else { return Json::Null };
        let mut names: Vec<String> =
            detail["members"].as_array().into_iter().flatten().filter_map(|m| m["username"].as_str().map(String::from)).collect();
        for p in &d.people {
            if !names.contains(&p.username) {
                names.push(p.username.clone());
            }
        }
        let list: Vec<Json> =
            names.iter().filter(|u| d.ticked(u)).filter_map(|u| d.shown_role(u).map(|r| serde_json::json!([u, Kind::Drive.word(Some(r))]))).collect();
        serde_json::json!({ "members": list, "version": detail["version"] })
    }
}

impl DriveAsk {
    #[cfg(test)]
    pub(super) fn is_waiting(&self) -> bool {
        self.waiting
    }
}

#[cfg(test)]
impl Home {
    pub(super) fn drive_members_ui_for_test(&mut self, ctx: &egui::Context) {
        self.drive_members_ui(ctx);
    }
    pub(super) fn drive_activity_ui_for_test(&mut self, ctx: &egui::Context) {
        self.drive_activity_ui(ctx);
    }
    pub(super) fn drive_ask_ui_for_test(&mut self, ctx: &egui::Context) {
        self.drive_ask_ui(ctx);
    }
}
