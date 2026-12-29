//! Drive's right-hand panel (card 236): Sharing · Details · Activity · Versions for one file or
//! folder, on the one side panel every app uses (card 54). It replaced the Details dialog, so
//! "Details" anywhere in Drive and a click on the Sharing page open the same panel. On a narrow
//! window (640 px or less) it is a bottom sheet no taller than 45 % of the page.
//!
//! Small sharing changes (a person's role, removing a person, turning off the signed-in link)
//! happen at once with Undo in the message bar; turning off the public link and stopping sharing
//! with everyone ask first. Each change sends only its own key to the item's sharing address
//! (the server changes only what is sent: server sharing.rs `update`).

use super::sharing::MyShare;
use super::*;

/// Room kept at the right of a Sharing-tab row for its "Turn off" button or role menu.
const ROW_BUTTON: f32 = 96.0;

pub(super) const PANEL_ID: &str = "drive_panel";
/// Every tab the panel can show, in order; an item shows those that apply to it.
pub(super) const TABS: [&str; 4] = ["Sharing", "Details", "Activity", "Versions"];
pub(super) const TAB_SHARING: usize = 0;
pub(super) const TAB_DETAILS: usize = 1;
pub(super) const TAB_ACTIVITY: usize = 2;
pub(super) const TAB_VERSIONS: usize = 3;
/// At this page width or less the panel is a bottom sheet.
pub(super) const SHEET_BELOW: f32 = 640.0;

/// What the panel remembers besides the item it shows (card 348 H7). The item itself stays in
/// `Home.details`: six files read it.
#[derive(Default)]
pub(super) struct DetailsPanel {
    /// The tab shown, an index into [`TABS`].
    pub(super) tab: usize,
    /// The "Turn off the public link?" question is open for this item (card 236).
    pub(super) confirm_public: Option<Item>,
    /// The "Stop sharing?" question is open for this item.
    pub(super) confirm_stop: Option<Item>,
    /// The Activity list once it arrives (file id, list).
    pub(super) activity: Option<(String, Json)>,
    /// The number of the latest question who has the item; an older one's answer is dropped.
    pub(super) access_asked: std::cell::Cell<u64>,
    /// Details › Versions: the file's history (file id, the shared version client with the panel's state).
    pub(super) versions: Option<(String, starbase_design::ui::version_client::Client)>,
}

impl DetailsPanel {
    /// A question is only about the item it was asked for: any other is closed, so it can't come
    /// back over the next file opened.
    fn forget_questions_except(&mut self, shown: Option<&Item>) {
        for q in [&mut self.confirm_public, &mut self.confirm_stop] {
            if q.as_ref() != shown {
                *q = None;
            }
        }
    }
}

/// One thing asked for in the panel's Sharing tab.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum ShareAct {
    /// Give this person this role ("view" | "comment" | "edit").
    Role(String, String),
    Remove(String),
    LinkOff,
    /// Asks first.
    PublicOff,
    /// Asks first.
    StopAll,
    /// Opens the Share window.
    Share,
}

/// A role in the Share window's words (card 159).
pub(super) fn role_word(role: &str) -> &'static str {
    match role {
        "edit" => "Can change",
        "comment" => "Can comment",
        _ => "Can view",
    }
}

/// The item's sharing address; a folder's has the id it was chosen with (chosen_folder.rs).
pub(super) fn sharing_url(item: &Item) -> String {
    match item {
        Item::File(id) => format!("api/files/{id}/sharing"),
        Item::Folder(p) => format!("api/folders/sharing?{}", p.query()),
    }
}

/// What the Share window is opened with: the item's sharing address and its page link. `link_dir`:
/// what a folder's link names it by (card 252: its id and own name, never its path;
/// [`Home::folder_link`]); unused for a file.
pub(in crate::home) fn share_addresses(item: &Item, link_dir: &str) -> (String, String) {
    let page = match item {
        Item::File(id) => format!("?file={id}"),
        Item::Folder(_) => format!("?dir={}", enc(link_dir)),
    };
    (sharing_url(item), page)
}

fn people(user: &str, role: &str) -> Json {
    let mut m = serde_json::Map::new();
    m.insert(user.to_string(), Json::from(role));
    serde_json::json!({ "people": m })
}

/// What one small change sends, and what puts it back (for Undo): only that key. None when it
/// changes nothing (the same role again, an unknown person, a link already off).
pub(super) fn change_bodies(share: &MyShare, act: &ShareAct) -> Option<(Json, Json)> {
    let was = |u: &str| share.people.iter().find(|p| p.0 == u).map(|p| p.1.clone());
    match act {
        ShareAct::Role(u, r) => was(u).filter(|old| old != r).map(|old| (people(u, r), people(u, &old))),
        ShareAct::Remove(u) => was(u).map(|old| (people(u, "remove"), people(u, &old))),
        ShareAct::LinkOff => (share.link != "none").then(|| (serde_json::json!({ "link": "none" }), serde_json::json!({ "link": share.link }))),
        _ => None,
    }
}

impl Home {
    /// Opens the Share window on `item` (it lives in the web app only).
    pub(in crate::home) fn open_share(&self, ctx: &egui::Context, item: &Item, name: &str) {
        let link_dir = if let Item::Folder(p) = item { self.folder_link(p) } else { String::new() };
        let at = share_addresses(item, &link_dir);
        #[cfg(target_arch = "wasm32")]
        crate::share::share_item(ctx, at, name);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (ctx, at, name);
    }

    /// Opens the panel on `item` at `tab` (loading its details unless it already shows it).
    pub(super) fn open_panel(&mut self, ctx: &egui::Context, item: Item, tab: usize) {
        if self.details.as_ref().map(|d| &d.0) != Some(&item) {
            self.show_details(ctx, item);
        }
        self.panel.tab = tab;
    }

    /// Asks the server again who has the item in the panel (after a change or an Undo).
    pub(super) fn reload_access(&self, ctx: &egui::Context) {
        let Some((item, _)) = self.details.clone() else { return };
        if self.accounts && !matches!(&item, Item::Folder(p) if !p.contains('/')) {
            let url = sharing_url(&item);
            let n = self.panel.access_asked.get() + 1;
            self.panel.access_asked.set(n);
            call(&self.store, &self.inbox, ctx, Method::Get, url, None, move |b| {
                Reply::Access(n, item, serde_json::from_slice(&b).unwrap_or_default())
            });
        }
    }

    /// Who has the item: the server's sharing reply once it is here, else my list's own share.
    pub(super) fn share_of(&self, item: &Item, access: Option<&Json>) -> MyShare {
        if let Some(a) = access {
            return MyShare::from_access(a);
        }
        let listed = match item {
            Item::File(id) => self.file(id).and_then(|f| f.sharing.clone()),
            Item::Folder(p) => self.folder(p).and_then(|f| f.sharing.clone()),
        };
        listed.unwrap_or_default()
    }

    /// Posts `body` to the item's sharing address; with `undo`, the message bar says `label` and
    /// offers Undo (posting the other body). The list and the panel reload after the answer.
    pub(super) fn post_sharing(&mut self, ctx: &egui::Context, item: &Item, body: &Json, label: String, undo: Option<Json>) {
        let url = sharing_url(item);
        let group = self.undo.start(label, 1, undo.is_some());
        let step = undo.map(|b| undo::Step::Share { url: url.clone(), body: b.to_string() });
        call_any(&self.store, &self.inbox, ctx, Method::Post, url, Some(body.to_string().into_bytes()), move |r| match r {
            Ok(_) if step.is_none() => Reply::DidForGood(group, "Change it back under Share instead.".into(), None),
            r => Reply::did(group, r.map(|_| step), "at who has access"),
        });
    }

    pub(super) fn share_act(&mut self, ctx: &egui::Context, item: &Item, share: &MyShare, act: ShareAct) {
        let name = self.label_of(item);
        match &act {
            ShareAct::Share => self.open_share(ctx, item, &name),
            ShareAct::PublicOff => self.panel.confirm_public = Some(item.clone()),
            ShareAct::StopAll => {
                self.panel.confirm_stop = Some(item.clone());
                self.reload_access(ctx); // the question names who is on it now (card 471)
            }
            ShareAct::Role(u, _) | ShareAct::Remove(u) => {
                let Some((body, back)) = change_bodies(share, &act) else { return };
                let who = self.person(u);
                let label = match &act {
                    ShareAct::Role(_, r) => format!("{who}: {}", role_word(r).to_lowercase()),
                    _ => format!("Removed {who} from \"{name}\""),
                };
                self.post_sharing(ctx, item, &body, label, Some(back));
            }
            ShareAct::LinkOff => {
                let Some((body, back)) = change_bodies(share, &act) else { return };
                self.post_sharing(ctx, item, &body, "Turned off the signed-in link".into(), Some(back));
            }
        }
    }

    /// The panel, beside the list in `area` (or a bottom sheet when `sheet`), and its questions.
    pub(super) fn panel_ui(&mut self, ctx: &egui::Context, area: Rect, sheet: bool) {
        self.panel.forget_questions_except(self.details.as_ref().map(|d| &d.0));
        let Some((item, access)) = self.details.clone() else { return };
        let Some((title, rows, access_lines)) = self.detail_rows(&item, access.as_ref()) else {
            self.details = None;
            self.panel.forget_questions_except(None);
            return;
        };
        let is_file = matches!(&item, Item::File(_));
        let shareable = self.accounts && !matches!(&item, Item::Folder(p) if !p.contains('/'));
        let tabs: Vec<usize> = [TAB_SHARING, TAB_DETAILS, TAB_ACTIVITY, TAB_VERSIONS]
            .into_iter()
            .filter(|t| match *t {
                TAB_SHARING => shareable,
                TAB_DETAILS => true,
                TAB_ACTIVITY => self.accounts,
                _ => is_file,
            })
            .collect();
        if !tabs.contains(&self.panel.tab) {
            self.panel.tab = TAB_DETAILS;
        }
        let share = self.share_of(&item, access.as_ref());
        let may = self.may_share_item(&item);
        let key = match &item {
            Item::File(k) => k.clone(),
            Item::Folder(k) => k.to_string(),
        };
        let mut open = true;
        let mut act: Option<ShareAct> = None;
        let mut version_act = Vec::new();
        let look = crate::theme::look();
        let body = |ui: &mut Ui| {
            if tabs.len() > 1 {
                let mut i = tabs.iter().position(|t| *t == self.panel.tab).unwrap_or(0);
                let labels: Vec<&str> = tabs.iter().map(|t| TABS[*t]).collect();
                // Four tabs are wider than a narrow panel: the strip scrolls sideways instead of widening the whole body.
                let rects = egui::ScrollArea::horizontal()
                    .id_salt("drive_panel_tabs")
                    .auto_shrink([false, true])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| house::tabs_rects(ui, &mut i, &labels).1)
                    .inner;
                self.panel.tab = tabs[i];
                for (l, r) in labels.iter().zip(&rects) {
                    house::target(ui.ctx(), &format!("details tab {l}"), *r);
                }
                ui.add_space(house::M);
            }
            match self.panel.tab {
                TAB_SHARING => self.sharing_tab(ui, &item, &key, &share, may, &mut act),
                TAB_VERSIONS => {
                    // A narrow bottom sheet is shorter than the list: the whole tab scrolls (the rows were out of reach at 640).
                    version_act = egui::ScrollArea::vertical()
                        .id_salt("drive_panel_versions")
                        .auto_shrink([false, false])
                        .show(ui, |ui| history::ui(ui, self.panel.versions.as_mut().map(|(_, c)| c)))
                        .inner;
                }
                TAB_ACTIVITY if is_file => {
                    let list = self.panel.activity.as_ref().map(|(_, j)| j);
                    activity::ui(ui, list);
                }
                TAB_ACTIVITY => house::note(ui, "Activity is kept for files; open a file in this folder to see what happened to it."),
                _ => {
                    egui::ScrollArea::vertical().id_salt("drive_panel_details").auto_shrink([false, false]).show(ui, |ui| {
                        egui::Grid::new("home_details_grid").num_columns(2).spacing(vec2(house::L, house::S)).show(ui, |ui| {
                            for (k, v) in &rows {
                                ui.label(RichText::new(*k).size(house::BODY).color(theme::text_dim()));
                                ui.add(starbase_design::ui::copyable(RichText::new(v).size(house::BODY).color(theme::text())));
                                ui.end_row();
                            }
                            if shareable {
                                ui.label(RichText::new("Who has access").size(house::BODY).color(theme::text_dim()));
                                ui.vertical(|ui| {
                                    if access.is_none() {
                                        starbase_design::ui::loading_line(ui, crate::theme::look());
                                    }
                                    for l in &access_lines {
                                        ui.add(starbase_design::ui::copyable(RichText::new(l).size(house::BODY).color(theme::text())));
                                    }
                                });
                                ui.end_row();
                            }
                        });
                    });
                }
            }
        };
        let sp = if sheet {
            starbase_design::ui::bottom_sheet(ctx, look, PANEL_ID, &title, area, &mut open, body)
        } else {
            starbase_design::ui::side_panel_on_top(ctx, look, PANEL_ID, &title, area, &mut open, body)
        };
        if let Some(c) = &sp.close {
            house::target(ctx, "panel:close", c.rect);
        }
        house::target(ctx, "panel:panel", sp.rect);
        if sp.changed {
            house::remember_side(ctx, PANEL_ID);
        }
        if let Item::File(id) = &item {
            for a in version_act {
                self.version_act(ctx, id, a);
            }
        }
        if let Some(a) = act {
            self.share_act(ctx, &item, &share, a);
        }
        self.stop_sharing_dialog(ctx);
        self.public_off_dialog(ctx);
        let asking = self.panel.confirm_stop.is_some() || self.panel.confirm_public.is_some();
        if !open || (!asking && starbase_design::typing::escape_pressed(ctx)) {
            self.details = None;
        }
    }

    /// The Sharing tab: Share…, the links, the people (each with a role menu) and, pinned at the
    /// bottom, "Stop sharing with everyone…".
    fn sharing_tab(&self, ui: &mut Ui, item: &Item, key: &str, share: &MyShare, may: bool, act: &mut Option<ShareAct>) {
        let shared = !share.people.is_empty() || share.link != "none" || share.public;
        let kind = if matches!(item, Item::Folder(_)) { "folder" } else { "file" };
        starbase_design::ui::with_pinned_footer(
            ui,
            act,
            |ui, act| {
                // All of it scrolls above the pinned button (a short sheet never lets rows run under it).
                egui::ScrollArea::vertical().id_salt("drive_panel_sharing").auto_shrink([false, false]).show(ui, |ui| {
                    // Stacked, not side by side: the note wraps inside the panel instead of widening it.
                    let (hit, r) = super::actions::share_button(ui, may);
                    house::target(ui.ctx(), &format!("sharing:manage:{key}"), r);
                    if hit {
                        *act = Some(ShareAct::Share);
                    }
                    if may {
                        house::note(ui, "Add people or change the link in the Share window");
                    }
                    if kind == "folder" {
                        house::note(ui, "Changes here apply to everything in this folder.");
                    }
                    ui.add_space(house::M);
                    if !shared {
                        if share.known {
                            house::note(ui, &format!("Nobody is added to this {kind} itself. Share… adds people or makes a link."));
                        }
                        return;
                    }
                    if share.link != "none" || share.public {
                        heading(ui, "Links");
                    }
                    let mut link_row = |ui: &mut Ui, title: &str, sub: String, target: &str, what: ShareAct| {
                        // The words wrap in the room the button leaves, so the row never widens the panel.
                        ui.horizontal(|ui| {
                            let words = (ui.available_width() - if may { ROW_BUTTON } else { 0.0 }).max(ROW_BUTTON);
                            ui.allocate_ui_with_layout(vec2(words, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.add(egui::Label::new(RichText::new(title).size(house::BODY).color(theme::text())).wrap());
                                ui.add(egui::Label::new(RichText::new(sub).size(house::NOTE).color(theme::text_dim())).wrap());
                            });
                            if may {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let b = ui.add(starbase_design::ui::danger_text_button(crate::theme::look(), "Turn off"));
                                    house::target(ui.ctx(), target, b.rect);
                                    if b.clicked() {
                                        *act = Some(what);
                                    }
                                });
                            }
                        });
                        ui.add_space(house::S);
                    };
                    if share.link != "none" {
                        let mut sub = format!("{} · needs an account here", role_word(&share.link));
                        if let Some(on) = shared_on(share.link_since) {
                            sub = format!("{sub} · {on}");
                        }
                        link_row(ui, "Anyone signed in with the link", sub, "sharing:linkoff", ShareAct::LinkOff);
                    }
                    if share.public {
                        link_row(ui, "Public link", public_sub(share), "sharing:publicoff", ShareAct::PublicOff);
                    }
                    if !share.people.is_empty() {
                        heading(ui, &format!("People ({})", share.people.len()));
                    }
                    // Compared with everybody, so a person is called the same here as in the Share window.
                    let all: Vec<(String, &str)> = self
                        .people
                        .keys()
                        .map(String::as_str)
                        .chain(share.people.iter().map(|(u, _)| u.as_str()).filter(|u| !self.people.contains_key(*u)))
                        .map(|u| (self.person(u), u))
                        .collect();
                    let same = starbase_design::people::SameNames::of_people(all.iter().map(|(n, u)| (n.as_str(), *u)));
                    for (u, r) in &share.people {
                        let name = self.person(u);
                        let on = shared_on(share.since.get(u).copied());
                        // A long name is cut short in the room the role menu leaves. The row's height is
                        // fixed, so the name (and its date) stand centred beside the picture.
                        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 40.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            starbase_design::ui::avatar(ui, &name, "", 28.0);
                            let room = (ui.available_width() - ROW_BUTTON).max(ROW_BUTTON);
                            let line = |ui: &Ui, s: f32| ui.fonts_mut(|f| f.row_height(&egui::FontId::proportional(s)));
                            let h = line(ui, house::BODY) + on.as_ref().map_or(0.0, |_| 2.0 + line(ui, house::NOTE));
                            ui.allocate_ui_with_layout(egui::vec2(room, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                let tag = same.username_shown(&name, u, "");
                                let who = starbase_design::ui::PersonName { name: &name, username: u, tag, ..Default::default() };
                                starbase_design::ui::person_name(ui, crate::theme::look(), who, room);
                                // Only when the server recorded it: older shares show nothing here.
                                if let Some(on) = on {
                                    ui.add(egui::Label::new(RichText::new(on).size(house::NOTE).color(theme::text_dim())).truncate());
                                }
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if !may {
                                    ui.label(RichText::new(role_word(r)).size(house::BODY).color(theme::text_dim()));
                                    return;
                                }
                                let m = starbase_design::ui::dropdown_menu(
                                    ui,
                                    starbase_design::ui::Dropdown::outlined(theme::look(), role_word(r))
                                        .colour(ACCENT)
                                        .corner(house::FIELD_RADIUS)
                                        .height(28.0),
                                    |ui| {
                                        house::menu(ui, 220.0);
                                        for role in ["view", "comment", "edit"] {
                                            let icon = if role == r { "check" } else { "blank" };
                                            if house::menu_row(ui, Some(icon), role_word(role), "", true) {
                                                *act = Some(ShareAct::Role(u.clone(), role.to_string()));
                                                ui.close();
                                            }
                                        }
                                        ui.separator();
                                        if house::menu_row(ui, None, &format!("Remove from this {kind}"), "", true) {
                                            *act = Some(ShareAct::Remove(u.clone()));
                                            ui.close();
                                        }
                                    },
                                );
                                house::target(ui.ctx(), &format!("sharing:role:{u}"), m.rect);
                            });
                        });
                        ui.add_space(house::XS);
                    }
                });
            },
            |ui, act| {
                if !(shared && may) {
                    return;
                }
                ui.add_space(house::S);
                let b = ui.add(starbase_design::ui::danger_outline_button(crate::theme::look(), "Stop sharing with everyone…"));
                house::target(ui.ctx(), &format!("sharing:stop:{key}"), b.rect);
                if b.clicked() {
                    *act = Some(ShareAct::StopAll);
                }
                ui.add_space(house::S);
            },
        );
    }

    /// The name and share of the item a question was asked for: its words and what Yes sends both
    /// come from here. `None` unless that item is the one in the panel, still in the list.
    fn asked_about(&self, asked: &Item) -> Option<(String, MyShare)> {
        let (item, access) = self.details.as_ref().filter(|d| d.0 == *asked)?;
        let (title, ..) = self.detail_rows(item, access.as_ref())?;
        Some((title, self.share_of(item, access.as_ref())))
    }

    /// "Turn off the public link?": the address can't come back (a new link gets a new one).
    pub(super) fn public_off_dialog(&mut self, ctx: &egui::Context) {
        let Some(item) = self.panel.confirm_public.clone() else { return };
        let Some((name, _)) = self.asked_about(&item) else {
            self.panel.confirm_public = None;
            return;
        };
        let line = format!(
            "Anyone with the public address of \"{name}\" won't be able to open it any more. The people it's shared with keep their access. A new public link would get a new address."
        );
        match house::confirm(ctx, "sharing:public", "Turn off the public link?", &line, "Turn off") {
            starbase_design::ui::Confirm::Open => {}
            starbase_design::ui::Confirm::Cancel => self.panel.confirm_public = None,
            starbase_design::ui::Confirm::Yes => {
                self.panel.confirm_public = None;
                self.post_sharing(ctx, &item, &serde_json::json!({ "public": { "on": false } }), String::new(), None);
            }
        }
    }

    /// Who keeps `item` after its own share ends, through a folder it is in: a sentence for the
    /// question ("" when no folder of mine above it is shared). In somebody else's folders I can't
    /// see that, so it is only said that it may be.
    fn kept_through_folders(&self, item: &Item) -> String {
        let owner = match item {
            Item::File(id) => self.file(id).map(|f| f.owner.as_str()),
            Item::Folder(p) => self.folder(p).map(|f| f.owner.as_str()),
        };
        if owner != Some(self.space.as_str()) {
            return " Anyone who has it through a shared folder keeps that access.".into();
        }
        let mut out = String::new();
        let mut above = self.item_path(item).unwrap_or_default();
        while let Some((up, _)) = above.rsplit_once('/') {
            if let Some(s) = self.folder(up).and_then(|f| f.sharing.as_ref()) {
                out += &format!(" Through the folder \"{}\" it stays open to {}.", name_of(up), self.sharing_names(s));
            }
            above = up.to_string();
        }
        out
    }

    /// "Stop sharing?": names who loses access; Cancel keeps the share, the red button ends it.
    pub(super) fn stop_sharing_dialog(&mut self, ctx: &egui::Context) {
        let Some(item) = self.panel.confirm_stop.clone() else { return };
        let Some((name, share)) = self.asked_about(&item) else {
            self.panel.confirm_stop = None;
            return;
        };
        let who = self.sharing_names(&share);
        let kept = self.kept_through_folders(&item);
        let line = match (who.is_empty(), kept.is_empty()) {
            (true, _) => format!("\"{name}\" itself isn't shared with anyone now.{kept}"),
            (false, true) => format!("{who} will lose access to \"{name}\". You can share it again later."),
            (false, false) => format!("{who} will be taken off \"{name}\".{kept} You can share it again later."),
        };
        match house::confirm(ctx, "sharing:confirm", "Stop sharing?", &line, "Stop sharing") {
            starbase_design::ui::Confirm::Open => {}
            starbase_design::ui::Confirm::Cancel => self.panel.confirm_stop = None,
            starbase_design::ui::Confirm::Yes => {
                self.panel.confirm_stop = None;
                self.post_sharing(ctx, &item, &share.stop_body(), String::new(), None);
            }
        }
    }
}

/// "Shared 4 Dec", or None when the day was never recorded.
/// The day is the person's own local day (the server sends the moment, in seconds).
fn shared_on(secs: Option<f64>) -> Option<String> {
    secs.map(|s| format!("Shared {}", starbase_design::ui::version_client::secs_day_words(s)))
}

/// The public link's line: who can open it, when it was made and when it ends.
fn public_sub(share: &MyShare) -> String {
    use starbase_design::ui::version_client::iso_day_words as words;
    let mut s = String::from("Anyone on the internet with the address · no sign-in");
    if let Some(on) = shared_on(share.public_since) {
        s = format!("{s} · {on}");
    }
    let ends = words(&share.public_ends);
    if !ends.is_empty() {
        s = format!("{s} · Link ends {ends}");
    }
    s
}

fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(house::S);
    ui.label(RichText::new(text).size(house::BODY).strong().color(theme::text()));
    ui.add_space(house::XS);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn share() -> MyShare {
        MyShare {
            people: vec![("sam".into(), "edit".into()), ("ann".into(), "view".into())],
            link: "view".into(),
            public: true,
            ..Default::default()
        }
    }

    /// Every role for a person: only that person is sent, and Undo sends their old role back.
    #[test]
    fn a_role_change_sends_only_that_person_and_undo_puts_the_old_role_back() {
        for role in ["view", "comment"] {
            let (body, back) = change_bodies(&share(), &ShareAct::Role("sam".into(), role.into())).unwrap();
            assert_eq!(body, json!({ "people": { "sam": role } }));
            assert_eq!(back, json!({ "people": { "sam": "edit" } }));
            let step = undo::Step::Share { url: sharing_url(&Item::File("f1".into())), body: back.to_string() };
            let (m, url, b) = step.undo_request();
            assert!(matches!(m, Method::Post));
            assert_eq!(url, "api/files/f1/sharing");
            assert_eq!(serde_json::from_slice::<Json>(&b.unwrap()).unwrap(), back);
        }
        assert_eq!(change_bodies(&share(), &ShareAct::Role("sam".into(), "edit".into())), None, "the same role changes nothing");
        assert_eq!(change_bodies(&share(), &ShareAct::Role("zed".into(), "view".into())), None, "not shared with zed");
    }

    /// kittest: in a narrow panel every button and role menu of the Sharing tab stays inside it
    /// (a long note beside Share… used to widen the content off the right edge).
    #[test]
    fn kittest_sharing_tab_fits_a_narrow_panel() {
        const W: f32 = 320.0;
        const WANT: [&str; 5] = [
            "sharing:manage:f1",
            "sharing:linkoff",
            "sharing:publicoff",
            "sharing:role:someone_with_a_very_long_user_name_indeed",
            "sharing:stop:f1",
        ];
        let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen2 = seen.clone();
        let mut home = Home::default();
        home.files = vec![FileRow { id: "f1".into(), name: "plan.txt".into(), folder: "ada".into(), ..Default::default() }];
        let long = MyShare { people: vec![("someone_with_a_very_long_user_name_indeed".into(), "comment".into())], ..share() };
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(W, 600.0)).build_ui_state(
            move |ui, home: &mut Home| {
                // "▾" is in the app's fonts but not the harness's defaults.
                ui.ctx().set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                let mut act = None;
                home.sharing_tab(ui, &Item::File("f1".into()), "f1", &long, true, &mut act);
                // Read the spots in the pass that drew them (target_rect only answers for the current pass).
                let mut seen = seen2.borrow_mut();
                seen.clear();
                for t in WANT {
                    seen.push((t.to_string(), house::target_rect(ui.ctx(), t)));
                }
            },
            home,
        );
        h.run();
        for (t, r) in seen.borrow().iter() {
            let r = r.unwrap_or_else(|| panic!("{t} drawn"));
            assert!(r.left() >= 0.0 && r.right() <= W, "{t} at {r:?} is outside the {W} px panel");
        }
    }

    /// kittest (card 237): the Sharing tab says when each person, the link and the public link
    /// were shared and when the public link ends; an older share with no dates shows no date.
    #[test]
    fn kittest_sharing_tab_shows_shared_and_link_end_dates() {
        use egui_kittest::kittest::Queryable;
        let draw = |share: MyShare| {
            let mut home = Home::default();
            home.files = vec![FileRow { id: "f1".into(), name: "plan.txt".into(), folder: "ada".into(), ..Default::default() }];
            let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(420.0, 600.0)).build_ui_state(
                move |ui, home: &mut Home| {
                    ui.ctx().set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                    home.sharing_tab(ui, &Item::File("f1".into()), "f1", &share, true, &mut None);
                },
                home,
            );
            h.run();
            h
        };
        let dated = MyShare {
            since: [("sam".to_string(), 1607083200.0)].into(),
            link_since: Some(1609588800.0),
            public_since: Some(1646827200.0),
            public_ends: "2099-12-31".into(),
            ..share()
        };
        let h = draw(dated);
        h.get_by_label("Shared 4 Dec 2020");
        h.get_by_label_contains("Shared 2 Jan 2021");
        h.get_by_label_contains("Shared 9 Mar 2022");
        h.get_by_label_contains("Link ends 31 Dec 2099");
        assert_eq!(h.query_all_by_label_contains("Shared ").count(), 3, "ann has no recorded date: nothing is shown for her");
        let h = draw(share());
        assert_eq!(h.query_all_by_label_contains("Shared ").count(), 0, "an old share shows no made-up date");
        assert_eq!(h.query_all_by_label_contains("Link ends").count(), 0);
    }

    /// Card 684: "Nobody is added" is said once the server has said so, not while it is asked nor when it failed.
    #[test]
    fn kittest_sharing_tab_says_nobody_only_when_it_is_known() {
        use egui_kittest::kittest::Queryable;
        let item = Item::File("f1".into());
        let empty = json!({ "people": [], "link": "none", "public": { "on": false } });
        for (access, says) in [(None, false), (Some(Json::Null), false), (Some(empty), true)] {
            let share = Home::default().share_of(&item, access.as_ref());
            let item = item.clone();
            let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(420.0, 600.0)).build_ui_state(
                move |ui, home: &mut Home| {
                    ui.ctx().set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                    home.sharing_tab(ui, &item, "f1", &share, true, &mut None);
                },
                Home::default(),
            );
            h.run();
            assert_eq!(h.query_by_label_contains("Nobody is added").is_some(), says, "{access:?}");
        }
    }

    /// Card 575: picture, name and role menu on one centre line; the username only for two of one name.
    #[test]
    fn kittest_sharing_tab_people_stand_on_one_line_with_one_name() {
        use egui_kittest::kittest::Queryable;
        let person = |n: &str| super::super::Person { name: n.into() };
        let mut home = Home::default();
        home.people = [("ann".to_string(), person("Ann")), ("bob".to_string(), person("Bob")), ("bob2".to_string(), person("Bob"))].into();
        let who = ["ann", "bob", "bob2"].map(|u| (u.to_string(), "view".to_string())).to_vec();
        let share = MyShare { people: who, since: [("bob".to_string(), 1607083200.0)].into(), ..share() };
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(420.0, 700.0)).build_ui_state(
            move |ui, home: &mut Home| {
                ui.ctx().set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                home.sharing_tab(ui, &Item::File("f1".into()), "f1", &share, true, &mut None);
            },
            home,
        );
        h.run();
        let (picture, name) = (h.get_by_label("Avatar Ann").rect(), h.get_by_label("Ann").rect());
        assert!((picture.center().y - name.center().y).abs() <= 1.0, "{picture:?} vs {name:?}");
        assert!(h.query_by_label_contains("(ann)").is_none(), "one Ann");
        assert!(h.query_by_label("(bob)").is_some() && h.query_by_label("(bob2)").is_some(), "two Bobs are told apart");
        // With a date under the name, the two lines together are centred.
        let pictures: Vec<_> = h.get_all_by_label("Avatar Bob").map(|n| n.rect()).collect();
        let (top, date) = (h.get_by_label("(bob)").rect(), h.get_by_label("Shared 4 Dec 2020").rect());
        assert!((pictures[0].center().y - (top.top() + date.bottom()) / 2.0).abs() <= 1.0);
    }

    #[test]
    fn kittest_sharing_tab_names_a_person_as_the_share_window_does() {
        use egui_kittest::kittest::Queryable;
        let person = |n: &str| super::super::Person { name: n.into() };
        let mut home = Home::default();
        home.people = [("ann".to_string(), person("Ann")), ("bob".to_string(), person("Bob")), ("bob2".to_string(), person("Bob"))].into();
        // Shared with one Bob only: he is still told from the other Bob, as in the Share window.
        let share = MyShare { people: ["ann", "bob2"].map(|u| (u.to_string(), "view".to_string())).to_vec(), ..share() };
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(420.0, 700.0)).build_ui_state(
            move |ui, home: &mut Home| {
                ui.ctx().set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                home.sharing_tab(ui, &Item::File("f1".into()), "f1", &share, true, &mut None);
            },
            home,
        );
        h.run();
        assert!(h.query_by_label("(bob2)").is_some(), "the other Bob is not in this share, yet this one is told apart");
        assert!(h.query_by_label_contains("(ann)").is_none());
    }

    #[test]
    fn remove_and_link_off_touch_only_their_own_key() {
        let (body, back) = change_bodies(&share(), &ShareAct::Remove("ann".into())).unwrap();
        assert_eq!((body, back), (json!({ "people": { "ann": "remove" } }), json!({ "people": { "ann": "view" } })));
        let (body, back) = change_bodies(&share(), &ShareAct::LinkOff).unwrap();
        assert_eq!((body, back), (json!({ "link": "none" }), json!({ "link": "view" })));
        assert_eq!(change_bodies(&MyShare { link: "none".into(), ..share() }, &ShareAct::LinkOff), None);
        assert_eq!(change_bodies(&share(), &ShareAct::PublicOff), None, "the public link asks first: no Undo body");
        assert_eq!(sharing_url(&Item::Folder("ada/a b".into())), format!("api/folders/sharing?path={}", enc("ada/a b")));
    }
}
