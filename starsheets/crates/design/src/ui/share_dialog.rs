//! The ONE Share window (card 159): the same in every app. People list with search, ticks that
//! survive searches, a "Selected (N)" chip, a role menu per person, General access, Copy link,
//! a summary of what Done will do ("Adding 12 · Changing 3 · Removing 1") and Cancel / Done; with
//! changes, Cancel / Escape / a click outside asks "Discard changes?".
//!
//! No network here (the design crate has none): the app fetches `GET …/sharing` and `api/users`,
//! calls [`ShareDialog::load`], draws it with [`ShareDialog::show`] every frame, and acts on the
//! [`ShareEvent`]: [`ShareEvent::Save`] carries ONLY what changed (E17), so two people saving at
//! once never wipe each other's work. After the server says yes, [`ShareDialog::saved`] gives the
//! message-bar words and the reverse changes for Undo.
//!
//! Who may change what is `share_rule` (the server enforces the same rule, #411): menus only offer
//! roles up to your own, the owner's row has no menu. Roles come from the item's [`Kind`].
//! Photos albums ([`Kind::Album`], step D) use the same window with the album roles Viewer,
//! Editor and Manager (a Manager is [`Role::Owner`] here, the album's owner is named by
//! [`ShareDialog::owner`]), the same sharing rule as files ([`may_set_person`]: up to your own
//! role) and, instead of General access, the album's own switch "Anyone signed in with the link
//! can view" ([`ALBUM_LINK`]) with Copy link while it is on. No public link for albums.

use std::collections::{BTreeMap, BTreeSet};

use super::people_picker::{ROW, SEARCH_FROM};
use super::{
    Confirm, Look, avatar, chip, dialog_footer_left_with, dialog_footer_note, drill_row, house_dropdown, link_icon, lock_icon, question_dialog,
    search_field_painted, search_icon, secondary_button, share_icon,
};
use crate::Role;
use crate::current::{space, text};
use crate::share_rule::{may_set_general, may_set_person};
use egui::{Color32, CornerRadius, Frame, Margin, Rect, RichText, vec2};

/// Rows seen before the list scrolls.
const ROWS_SEEN: f32 = 7.0;
/// Where the people added find the item (no email is sent, card 159 spec "Users 2").
pub const SHARED_NOTE: &str = "They'll see it under Shared with me";

/// Below this window height General access folds into one "Link settings" row (E2).
pub const FOLD_BELOW: f32 = 560.0;

/// What is being shared: decides the words and which roles exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Sheet,
    Doc,
    Slides,
    File,
    Folder,
    /// A Photos album: Viewer, Editor, Manager; the album link switch instead of General access, no public link.
    Album,
    /// A Notes notebook (card 311): named people only, Can view / Can edit, no link of any kind.
    Notebook,
    /// A shared drive's members (card 303): Viewer, Editor, Manager; named people only, no link.
    Drive,
}

impl Kind {
    /// The name shown when the item has none yet.
    pub fn untitled(self) -> &'static str {
        match self {
            Kind::Sheet => "Untitled spreadsheet",
            Kind::Doc => "Untitled document",
            Kind::Slides => "Untitled presentation",
            Kind::File => "Untitled file",
            Kind::Folder => "Untitled folder",
            Kind::Album => "Untitled album",
            Kind::Notebook => "Untitled notebook",
            Kind::Drive => "Untitled shared drive",
        }
    }
    /// The roles a person can be given, weakest first. "Can comment" only where comments exist.
    pub fn roles(self) -> &'static [Role] {
        match self {
            Kind::Doc | Kind::Slides => &[Role::Viewer, Role::Commenter, Role::Editor],
            Kind::Album | Kind::Drive => &[Role::Viewer, Role::Editor, Role::Owner],
            _ => &[Role::Viewer, Role::Editor],
        }
    }
    /// A line under the title, if this kind needs one.
    pub fn hint(self) -> Option<&'static str> {
        match self {
            Kind::Folder => Some("People you add see this folder and everything in it."),
            Kind::Album => Some(ALBUM_HINT),
            Kind::Notebook => Some(NOTEBOOK_HINT),
            Kind::Drive => Some(DRIVE_HINT),
            _ => None,
        }
    }
    /// Whether the window has General access: not for albums (they have [`ALBUM_LINK`]).
    pub fn general(self) -> bool {
        !matches!(self, Kind::Album | Kind::Notebook | Kind::Drive)
    }
    /// A role's words in this kind's menus.
    pub fn label(self, r: Role) -> &'static str {
        match (self, r) {
            (Kind::Album | Kind::Drive, Role::Viewer | Role::Commenter) => "Viewer",
            (Kind::Album | Kind::Drive, Role::Editor) => "Editor",
            (Kind::Album | Kind::Drive, Role::Owner) => "Manager",
            _ => role_label(r),
        }
    }
    /// The grey line under a role in its menu.
    pub fn role_note(self, r: Role) -> &'static str {
        match (self, r) {
            (Kind::Album, Role::Viewer | Role::Commenter) => "See the pictures",
            (Kind::Album, Role::Editor) => "Also add and remove pictures",
            (Kind::Album, Role::Owner) => "Also rename the album and share it",
            (Kind::Drive, Role::Viewer | Role::Commenter) => "Open and download files",
            (Kind::Drive, Role::Editor) => "Also add, change, organise and bin files",
            (Kind::Drive, Role::Owner) => "Also manage members, empty the bin, delete the drive",
            _ => role_sub(r),
        }
    }
    /// The server's word for a role ("remove" for none).
    pub fn word(self, r: Option<Role>) -> &'static str {
        match (self, r) {
            (Kind::Album | Kind::Drive, None) => "remove",
            (Kind::Album | Kind::Drive, Some(Role::Viewer | Role::Commenter)) => "viewer",
            (Kind::Album | Kind::Drive, Some(Role::Editor)) => "editor",
            (Kind::Album | Kind::Drive, Some(Role::Owner)) => "manager",
            _ => role_word(r),
        }
    }
}

/// The line under an album's title.
pub const ALBUM_HINT: &str = "Viewers see the pictures. Editors also add and remove pictures. Managers also rename the album and share it.";
/// The line under a shared drive's title (card 303, mockup 3-members).
pub const DRIVE_HINT: &str = "Viewers open and download. Editors also add, change, organise and bin files. Managers also manage members, empty the bin and delete the drive once it's empty.";
/// Where the people added find a shared drive.
pub const DRIVE_SHARED_NOTE: &str = "They'll see it under Shared drives";
/// The line under a notebook's title (card 311).
pub const NOTEBOOK_HINT: &str = "Only the people you add can open this notebook. They can view it or edit it.";
/// The album's second note (as before step D).
pub const ALBUM_FOLDERS: &str = "Your folders are never shown to the people you share with.";
/// The album's link switch (card 127 step 10), in place of General access.
pub const ALBUM_LINK: &str = "Anyone signed in with the link can view";
/// Under the album's link switch while it is on.
pub const ALBUM_LINK_NOTE: &str = "Anyone you send it to signs in here first. Press Done to switch the link on.";

/// A role's words in the window.
pub fn role_label(r: Role) -> &'static str {
    match r {
        Role::Viewer => "Can view",
        Role::Commenter => "Can comment",
        Role::Editor => "Can change",
        Role::Owner => "Owner",
    }
}

/// The grey line under each role in its menu.
pub fn role_sub(r: Role) -> &'static str {
    match r {
        Role::Viewer => "Open and read",
        Role::Commenter => "Read and add comments",
        Role::Editor => "Edit, delete, share",
        Role::Owner => "",
    }
}

/// The server's word for a person's role ("remove" for none).
pub fn role_word(r: Option<Role>) -> &'static str {
    match r {
        None => "remove",
        Some(Role::Viewer) => "view",
        Some(Role::Commenter) => "comment",
        Some(Role::Editor) => "edit",
        Some(Role::Owner) => "owner",
    }
}

/// General access words: `None` = restricted.
pub fn link_label(l: Option<Role>) -> &'static str {
    match l {
        None => "Restricted",
        Some(Role::Viewer) => "Anyone here can view",
        Some(Role::Commenter) => "Anyone here can comment",
        Some(_) => "Anyone here can change",
    }
}

/// The line under General access.
pub fn link_sub(l: Option<Role>) -> &'static str {
    match l {
        None => "Only people added above can open it",
        Some(_) => "Anyone with an account on this server who has the link",
    }
}

/// The server's word for General access.
pub fn link_word(l: Option<Role>) -> &'static str {
    match l {
        None => "none",
        Some(r) => role_word(Some(r)),
    }
}

/// One account in the list.
#[derive(Clone, Debug, Default)]
pub struct SharePerson {
    pub username: String,
    /// Shown name; empty = the username.
    pub name: String,
    /// Saved avatar colour ("#RRGGBB" or empty).
    pub colour: String,
    /// Their access when the window opened (`None`: none; `Some(Owner)`: the owner).
    pub role: Option<Role>,
    /// The signed-in person: "(you)".
    pub you: bool,
}

impl SharePerson {
    pub fn shown(&self) -> &str {
        if self.name.is_empty() { &self.username } else { &self.name }
    }
}

/// A draft change to one person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Give(Role),
    Remove,
}

/// What the app must do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShareEvent {
    /// Send these: per person the server word ("view"/"comment"/"edit"/"remove"), and General
    /// access only if it changed. Then call [`ShareDialog::saved`] or [`ShareDialog::failed`].
    Save { people: Vec<(String, &'static str)>, link: Option<&'static str> },
    /// Closed without saving (no changes, or "Discard").
    Close,
    /// Copy [`ShareDialog::link_url`]; then call [`ShareDialog::copied`].
    CopyLink,
    /// The load failed and "Try again" was pressed: fetch again.
    Retry,
}

/// Where things were drawn (screen rects), for test hooks.
#[derive(Clone, Debug, Default)]
pub struct ShareOut {
    pub event: Option<ShareEvent>,
    pub dialog: Option<Rect>,
    pub search: Option<Rect>,
    pub selected_chip: Option<Rect>,
    /// username, tick, role menu, in list order (rows drawn).
    pub rows: Vec<(String, Rect, Rect)>,
    /// The open role menu's choices: username, server word, rect.
    pub options: Vec<(String, &'static str, Rect)>,
    pub general: Option<Rect>,
    /// The open General access menu's choices: server word, rect.
    pub general_options: Vec<(&'static str, Rect)>,
    pub link_settings: Option<Rect>,
    /// The public link and location parts (share_public.rs).
    pub extras: super::share_public::ExtrasOut,
    pub copy: Option<Rect>,
    /// The footer note "They'll see it under Shared with me" (short window, instead of Copy link).
    pub note: Option<Rect>,
    /// Cancel, Done (or Try again / Close while loading).
    pub buttons: Vec<Rect>,
    /// Keep editing, Discard.
    pub discard: Vec<Rect>,
}

/// The window's state; keep it while it is open.
#[derive(Clone, Debug)]
pub struct ShareDialog {
    pub kind: Kind,
    pub name: String,
    pub you: Role,
    /// Everyone: people with access first as the server sent them, then every other account.
    pub people: Vec<SharePerson>,
    pub search: String,
    /// The "Selected (N)" chip is on: only ticked people are listed.
    pub selected_only: bool,
    /// Changes not sent yet, by username.
    pub draft: BTreeMap<String, Pick>,
    /// Role shown (dim) for people not ticked; applies when ticked.
    unticked: BTreeMap<String, Role>,
    pub link_start: Option<Role>,
    pub link: Option<Role>,
    pub loaded: bool,
    pub error: Option<String>,
    pub busy: bool,
    /// The address Copy link copies.
    pub link_url: String,
    /// When "Copied" was shown (input time).
    copied_at: Option<f64>,
    pub copy_failed: bool,
    pub discard: bool,
    pub link_settings_open: bool,
    /// The owner-only public link (Sheets and Drive files; `None` elsewhere), see share_public.rs.
    pub public: Option<super::share_public::PublicDraft>,
    /// "Remove location when sharing" as (loaded, now), Drive items only.
    pub location: Option<(bool, bool)>,
    /// The item's owner when roles alone can't say (albums: a Manager is [`Role::Owner`] too).
    pub owner: Option<String>,
    /// The list order, fixed when the window opened (people with access first; ticking never moves a row).
    first: BTreeSet<String>,
}

impl ShareDialog {
    /// A window still loading.
    pub fn new(kind: Kind, name: &str) -> Self {
        let name = if name.trim().is_empty() { kind.untitled().to_string() } else { name.to_string() };
        ShareDialog {
            kind,
            name,
            you: Role::Viewer,
            people: Vec::new(),
            search: String::new(),
            selected_only: false,
            draft: BTreeMap::new(),
            unticked: BTreeMap::new(),
            link_start: None,
            link: None,
            loaded: false,
            error: None,
            busy: false,
            link_url: String::new(),
            copied_at: None,
            copy_failed: false,
            discard: false,
            link_settings_open: false,
            public: None,
            location: None,
            owner: None,
            first: BTreeSet::new(),
        }
    }

    /// The server's answers: who has access (with roles), every account, General access and your role.
    pub fn load(&mut self, with_access: Vec<SharePerson>, everyone: Vec<SharePerson>, link: Option<Role>, you: Role) {
        let mut people = with_access;
        for p in everyone {
            if !people.iter().any(|q| q.username == p.username) {
                people.push(SharePerson { role: None, ..p });
            }
        }
        self.first = people.iter().filter(|p| p.role.is_some()).map(|p| p.username.clone()).collect();
        self.people = people;
        self.link_start = link;
        self.link = link;
        self.you = you;
        self.loaded = true;
        self.error = None;
    }

    fn person(&self, u: &str) -> Option<&SharePerson> {
        self.people.iter().find(|p| p.username == u)
    }

    fn start(&self, u: &str) -> Option<Role> {
        self.person(u).and_then(|p| p.role)
    }

    fn is_owner(&self, u: &str) -> bool {
        match &self.owner {
            Some(o) => o == u,
            None => self.start(u) == Some(Role::Owner),
        }
    }

    /// Ticked in the window now (the owner always counts as ticked).
    pub fn ticked(&self, u: &str) -> bool {
        match self.draft.get(u) {
            Some(Pick::Give(_)) => true,
            Some(Pick::Remove) => false,
            None => self.start(u).is_some(),
        }
    }

    /// The role shown in a person's menu; `None` = "Removed".
    pub fn shown_role(&self, u: &str) -> Option<Role> {
        match self.draft.get(u) {
            Some(Pick::Give(r)) => Some(*r),
            Some(Pick::Remove) => None,
            None => self.start(u).or_else(|| Some(self.unticked.get(u).copied().unwrap_or(Role::Editor))),
        }
    }

    /// May you change this person at all (owner and people above you: no).
    pub fn may_edit(&self, u: &str) -> bool {
        let from = self.start(u);
        !self.is_owner(u) && self.kind.roles().iter().any(|r| Some(*r) != from && may_set_person(self.you, from, Some(*r)).is_ok())
    }

    /// The choices in a person's menu: roles up to yours, and Remove for people who have access.
    pub fn choices(&self, u: &str) -> Vec<Option<Role>> {
        let from = self.start(u);
        let mut out: Vec<Option<Role>> =
            self.kind.roles().iter().filter(|r| may_set_person(self.you, from, Some(**r)).is_ok()).map(|r| Some(*r)).collect();
        if from.is_some() && may_set_person(self.you, from, None).is_ok() {
            out.push(None);
        }
        out
    }

    /// General access choices you may pick.
    pub fn link_choices(&self) -> Vec<Option<Role>> {
        std::iter::once(None)
            .chain(self.kind.roles().iter().map(|r| Some(*r)))
            .filter(|l| may_set_general(self.you, self.link_start, *l).is_ok())
            .collect()
    }

    /// A click on someone's tick.
    pub fn toggle(&mut self, u: &str) {
        if !self.may_edit(u) {
            return;
        }
        let start = self.start(u);
        if self.ticked(u) {
            match start {
                Some(_) => {
                    self.draft.insert(u.into(), Pick::Remove);
                }
                None => {
                    if let Some(Pick::Give(r)) = self.draft.remove(u) {
                        self.unticked.insert(u.into(), r);
                    }
                }
            }
        } else if start.is_some() {
            self.draft.remove(u);
        } else {
            let r = self.unticked.remove(u).unwrap_or(Role::Editor);
            let r = if may_set_person(self.you, None, Some(r)).is_ok() { r } else { Role::Viewer };
            self.draft.insert(u.into(), Pick::Give(r));
        }
    }

    /// A pick in someone's menu (`None` = Remove).
    pub fn set(&mut self, u: &str, to: Option<Role>) {
        let start = self.start(u);
        if may_set_person(self.you, start, to).is_err() || self.is_owner(u) {
            return;
        }
        match (start, to) {
            (s, t) if s == t => {
                self.draft.remove(u);
            }
            (Some(_), None) => {
                self.draft.insert(u.into(), Pick::Remove);
            }
            (None, None) => {
                self.draft.remove(u);
            }
            (_, Some(r)) if start.is_none() && !self.ticked(u) => {
                self.unticked.insert(u.into(), r);
            }
            (_, Some(r)) => {
                self.draft.insert(u.into(), Pick::Give(r));
            }
        }
    }

    /// The real changes: (adding, changing, removing), people only.
    pub fn counts(&self) -> (usize, usize, usize) {
        let (mut add, mut change, mut remove) = (0, 0, 0);
        for (u, p) in &self.draft {
            match (self.start(u), p) {
                (None, Pick::Give(_)) => add += 1,
                (Some(s), Pick::Give(r)) if s != *r => change += 1,
                (Some(_), Pick::Remove) => remove += 1,
                _ => {}
            }
        }
        (add, change, remove)
    }

    pub fn has_changes(&self) -> bool {
        self.counts() != (0, 0, 0) || self.link != self.link_start || self.extras_changed()
    }

    /// "Adding 12 · Changing 3 · Removing 1" (and "General access changed"); empty with no changes.
    pub fn summary(&self) -> String {
        let (a, c, r) = self.counts();
        let mut parts = Vec::new();
        if a > 0 {
            parts.push(format!("Adding {a}"));
        }
        if c > 0 {
            parts.push(format!("Changing {c}"));
        }
        if r > 0 {
            parts.push(format!("Removing {r}"));
        }
        if self.link != self.link_start {
            parts.push("General access changed".into());
        }
        parts.extend(self.extras_summary());
        parts.join(" \u{b7} ")
    }

    /// The changes Done sends, or `None` when there are none.
    pub fn changes(&self) -> Option<ShareEvent> {
        if !self.has_changes() {
            return None;
        }
        let people = self
            .draft
            .iter()
            .filter_map(|(u, p)| {
                let to = match p {
                    Pick::Give(r) => Some(*r),
                    Pick::Remove => None,
                };
                (to != self.start(u)).then(|| (u.clone(), self.kind.word(to)))
            })
            .collect();
        let link = (self.link != self.link_start).then(|| link_word(self.link));
        Some(ShareEvent::Save { people, link })
    }

    /// The server said yes: the message-bar words ("Shared with 12 people · 3 changed · 1 removed")
    /// and the Undo changes (the reverse of what was sent, as a [`ShareEvent::Save`]).
    pub fn saved(&mut self) -> (String, ShareEvent) {
        let (a, c, r) = self.counts();
        let mut parts = Vec::new();
        if a > 0 {
            parts.push(if a == 1 { "Shared with 1 person".to_string() } else { format!("Shared with {a} people") });
        }
        if c > 0 {
            parts.push(format!("{c} changed"));
        }
        if r > 0 {
            parts.push(format!("{r} removed"));
        }
        if self.link != self.link_start {
            parts.push("General access changed".into());
        }
        parts.extend(self.extras_summary());
        let undo_people = self.draft.iter().filter_map(|(u, p)| {
            let now = match p {
                Pick::Give(r) => Some(*r),
                Pick::Remove => None,
            };
            (now != self.start(u)).then(|| (u.clone(), self.kind.word(self.start(u))))
        });
        let undo = ShareEvent::Save { people: undo_people.collect(), link: (self.link != self.link_start).then(|| link_word(self.link_start)) };
        self.busy = false;
        (parts.join(" \u{b7} "), undo)
    }

    /// The server said no: the window stays, picks kept, red line.
    pub fn failed(&mut self, why: &str) {
        self.busy = false;
        self.error = Some(why.to_string());
    }

    /// Copy link was done (`ok`) or the browser refused (the link is then shown to copy by hand).
    pub fn copied(&mut self, ok: bool, now: f64) {
        self.copied_at = ok.then_some(now);
        self.copy_failed = !ok;
    }

    /// Indexes into `people` in list order: who had access first (owner on top), then everyone
    /// else, each by name; filtered by the search and the Selected chip. Ticking never moves a row.
    pub fn order(&self) -> Vec<usize> {
        let q = self.search.trim().to_lowercase();
        let mut idx: Vec<usize> = (0..self.people.len())
            .filter(|&i| {
                let p = &self.people[i];
                (q.is_empty() || p.shown().to_lowercase().contains(&q) || p.username.to_lowercase().contains(&q))
                    && (!self.selected_only || self.ticked(&p.username))
            })
            .collect();
        idx.sort_by_key(|&i| {
            let p = &self.people[i];
            (!self.is_owner(&p.username), !self.first.contains(&p.username), p.shown().to_lowercase())
        });
        idx
    }

    /// Ticked people, the owner left out ("Selected (N)").
    pub fn selected(&self) -> usize {
        self.people.iter().filter(|p| !self.is_owner(&p.username) && self.ticked(&p.username)).count()
    }

    /// "5 of 140 have access", plus " · 3 match “an”" while searching.
    pub fn count_line(&self) -> String {
        let have = self.people.iter().filter(|p| p.role.is_some()).count();
        let mut s = format!("{have} of {} have access", self.people.len());
        let q = self.search.trim();
        if !q.is_empty() {
            s.push_str(&format!(" \u{b7} {} match \u{201c}{q}\u{201d}", self.order().len()));
        }
        s
    }

    fn close_asked(&mut self, out: &mut ShareOut) {
        if self.has_changes() {
            self.discard = true;
        } else {
            out.event = Some(ShareEvent::Close);
        }
    }

    /// Draws the window (a modal, its top edge fixed so it never jumps while people are added).
    pub fn show(&mut self, ctx: &egui::Context, look: &Look, id: &str) -> ShareOut {
        let mut out = ShareOut::default();
        let screen = ctx.content_rect();
        let width = (screen.width() - 2.0 * space::XL - 48.0).clamp(280.0, 472.0);
        let top = (screen.height() * 0.05).clamp(space::XL, 40.0);
        let fold = screen.height() < FOLD_BELOW;
        let frame = Frame::new()
            .fill(look.dialog)
            .inner_margin(Margin::same(space::XL as i8))
            .corner_radius(CornerRadius::same(super::DIALOG_RADIUS))
            .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 24, spread: 0, color: Color32::from_black_alpha(60) });
        let mid = egui::Id::unique(("starbase_share_dialog", id));
        let modal = egui::Modal::new(mid).area(egui::Modal::default_area(mid).anchor(egui::Align2::CENTER_TOP, vec2(0.0, top))).frame(frame);
        let esc = crate::typing::escape_pressed(ctx);
        let mut close = false;
        let shown = modal.show(ctx, |ui| {
            ui.set_width(width);
            // Card 294: the design face, sizes and spacing, whatever the app installed.
            super::shared_style(ui);
            let title = format!("Share \"{}\"", self.name);
            let (g, _) = super::one_line(ui.painter(), &title, super::ui_font(ui.style(), text::TITLE), look.text, width);
            ui.label(RichText::new(g.text()).size(text::TITLE).color(look.text));
            if let Some(h) = self.kind.hint() {
                ui.label(RichText::new(h).size(text::NOTE).color(look.dim));
            }
            ui.add_space(space::M);
            if !self.loaded {
                let words = self.error.as_deref().unwrap_or("Loading\u{2026}");
                ui.label(RichText::new(words).size(text::BODY).color(if self.error.is_some() { look.danger } else { look.dim }));
                let labels: &[&str] = if self.error.is_some() { &["Close", "Try again"] } else { &["Close"] };
                let b = super::dialog_footer(ui, look, labels, true);
                out.buttons = b.iter().map(|r| r.rect).collect();
                if b.first().is_some_and(|r| r.clicked()) {
                    out.event = Some(ShareEvent::Close);
                } else if b.get(1).is_some_and(|r| r.clicked()) {
                    out.event = Some(ShareEvent::Retry);
                }
                return;
            }
            let kind = self.kind;
            let many = self.people.len() > SEARCH_FROM;
            if many {
                let r = search_field_painted(ui, look, &format!("{id}:search"), &mut self.search, "Search people by name", search_icon);
                out.search = Some(r.rect);
                ui.add_space(space::S);
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(self.count_line()).size(text::NOTE).color(look.dim));
                if many {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let c = ui.add(chip(look, &format!("Selected ({})", self.selected()), self.selected_only));
                        out.selected_chip = Some(c.rect);
                        if c.clicked() {
                            self.selected_only = !self.selected_only;
                        }
                    });
                }
            });
            ui.add_space(space::XS);
            // The list gets what the window leaves: 3 to 7 rows.
            let fixed = 2.0 * top + 300.0 + if many { 56.0 } else { 0.0 } + if fold { 0.0 } else { 40.0 };
            let list_h = (screen.height() - fixed).clamp(ROW * 3.0, ROW * ROWS_SEEN);
            let order = self.order();
            let mut toggle = None;
            let mut set = None;
            egui::ScrollArea::vertical().id_salt((id, "share_people")).max_height(list_h).auto_shrink([false, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if order.is_empty() {
                    let none = if self.people.len() <= 1 { "No one else has an account on this server yet" } else { "No one matches" };
                    ui.label(RichText::new(none).size(text::BODY).color(look.dim));
                }
                for i in order {
                    let p = self.people[i].clone();
                    let u = p.username.as_str();
                    let owner = self.is_owner(u);
                    let on = self.ticked(u);
                    let start = self.start(u);
                    let role = self.shown_role(u);
                    let new = start.is_none() && on;
                    let removed = start.is_some() && !on;
                    let editable = self.may_edit(u);
                    let r = ui.allocate_ui_with_layout(vec2(ui.available_width(), ROW), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if new {
                            let row = Rect::from_min_size(ui.max_rect().min, vec2(ui.available_width(), ROW - 4.0));
                            ui.painter().rect_filled(row, CornerRadius::same(6), look.selected.gamma_multiply(0.5));
                        }
                        ui.spacing_mut().item_spacing.x = space::M;
                        let tick = if owner {
                            {
                                // A lock, not a greyed tick: the owner can't be unticked (mockup).
                                // The tick box's square and a little: not the app's own egui sizes (card 294).
                                let side = super::TICK_SIZE + 2.0;
                                let (r, t) = ui.allocate_exact_size(vec2(side, side), egui::Sense::hover());
                                lock_icon(ui, r.shrink(2.0), look.dim);
                                t.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, false, "Owner (always has access)"));
                                r
                            }
                        } else {
                            let mut v = on;
                            let t = ui.add_enabled_ui(editable, |ui| super::tick_box(ui, look, &mut v, "")).inner;
                            let named = format!("Share with {}", p.shown());
                            t.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, editable, v, &named));
                            if t.clicked() {
                                toggle = Some(p.username.clone());
                            }
                            t.rect
                        };
                        avatar(ui, p.shown(), &p.colour, 28.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.horizontal(|ui| {
                                let name = if p.you { format!("{} (you)", p.shown()) } else { p.shown().to_string() };
                                let mut t = RichText::new(name).size(text::BODY).color(if removed { look.dim } else { look.text });
                                if removed {
                                    t = t.strikethrough();
                                }
                                ui.label(t);
                                if new {
                                    ui.add_enabled(false, chip(look, "New", true));
                                }
                            });
                            let (under, ink) = if removed {
                                ("Will be removed".to_string(), look.danger)
                            } else if start.is_some() && !owner && role != start {
                                (format!("{} \u{b7} was {}", p.username, kind.label(start.unwrap_or_default())), look.dim)
                            } else {
                                (p.username.clone(), look.dim)
                            };
                            ui.label(RichText::new(under).size(text::NOTE).color(ink));
                        });
                        let menu = ui
                            .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.add_space(space::S);
                                if owner || !editable {
                                    let w = if owner { role_label(Role::Owner) } else { kind.label(start.unwrap_or_default()) };
                                    return ui.label(RichText::new(w).size(text::BODY).color(look.dim)).rect;
                                }
                                let ink = if on { look.text } else { look.dim };
                                let label = role.map_or("Removed", |r| kind.label(r));
                                let choices = self.choices(u);
                                let m = house_dropdown(
                                    ui,
                                    look,
                                    (id, "share_role", u),
                                    128.0,
                                    true,
                                    RichText::new(label).size(text::BODY).color(ink),
                                    |ui| {
                                        super::shared_style(ui);
                                        for c in choices {
                                            let words = c.map_or("Remove access", |r| kind.label(r));
                                            let o = ui.selectable_label(role == c && on, words);
                                            if let Some(r) = c {
                                                ui.label(RichText::new(kind.role_note(r)).size(text::NOTE).color(look.dim));
                                            }
                                            out.options.push((p.username.clone(), kind.word(c), o.rect));
                                            if o.clicked() {
                                                set = Some((p.username.clone(), c));
                                            }
                                        }
                                    },
                                );
                                let what = format!("Access for {}", p.shown());
                                m.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, &what));
                                m.rect
                            })
                            .inner;
                        (tick, menu)
                    });
                    let (tick, menu) = r.inner;
                    out.rows.push((p.username.clone(), tick, menu));
                }
            });
            if let Some(u) = toggle {
                self.toggle(&u);
            }
            if let Some((u, to)) = set {
                self.set(&u, to);
            }
            ui.separator();
            if kind == Kind::Album {
                // The album's own link switch and notes, as before step D (no General access).
                ui.label(RichText::new(ALBUM_FOLDERS).size(text::NOTE).color(look.dim));
                let mut on = self.link.is_some();
                let r = super::tick_box(ui, look, &mut on, RichText::new(ALBUM_LINK).size(text::BODY));
                out.general = Some(r.rect);
                if r.changed() {
                    self.link = on.then_some(Role::Viewer);
                }
                if on {
                    ui.label(RichText::new(ALBUM_LINK_NOTE).size(text::NOTE).color(look.dim));
                }
            }
            // General access (folded into "Link settings" on a short window); albums have their switch above.
            let show_general = if !kind.general() {
                false
            } else if fold {
                let r = drill_row(ui, look, lock_icon, "Link settings", link_label(self.link), self.link_settings_open);
                out.link_settings = Some(r.rect);
                if r.clicked() {
                    self.link_settings_open = !self.link_settings_open;
                }
                self.link_settings_open
            } else {
                ui.label(RichText::new("General access").size(text::BODY).color(look.text));
                true
            };
            if show_general {
                let choices = self.link_choices();
                let mut pick = None;
                let restricted = self.link.is_none();
                // Mockup: an icon in a soft circle, then the choice as text + chevron, the line under it.
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(32.0, 32.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 16.0, look.hover);
                    if restricted {
                        lock_icon(ui, r.shrink(8.0), look.dim);
                    } else {
                        share_icon(ui, r.shrink(8.0), look.dim);
                    }
                    ui.add_space(space::S);
                    ui.vertical(|ui| {
                        let words = RichText::new(link_label(self.link)).size(text::BODY).color(look.text);
                        let g = house_dropdown(ui, look, (id, "share_general"), 0.0, false, words, |ui| {
                            super::shared_style(ui);
                            for c in choices.iter().copied() {
                                let o = ui.selectable_label(self.link == c, link_label(c));
                                out.general_options.push((link_word(c), o.rect));
                                if o.clicked() {
                                    pick = Some(c);
                                }
                            }
                        });
                        g.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "General access"));
                        out.general = Some(g.rect);
                        ui.label(RichText::new(link_sub(self.link)).size(text::NOTE).color(look.dim));
                    });
                });
                if let Some(c) = pick {
                    self.link = c;
                }
                self.show_extras(ui, look, &mut out.extras);
            }
            if self.copy_failed {
                ui.add_space(space::S);
                let mut url = self.link_url.clone();
                ui.add(egui::TextEdit::singleline(&mut url).desired_width(f32::INFINITY));
                ui.label(RichText::new("Couldn't copy here: select the link above and press Ctrl+C.").size(text::NOTE).color(look.dim));
            }
            let summary = self.summary();
            if !summary.is_empty() {
                ui.add_space(space::S);
                // One line high: a bare right-to-left layout here took half the height left in the window,
                // so the window grew every frame and pushed Done off the screen (card 159 click tests).
                let line = vec2(ui.available_width(), ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(line, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(&summary).size(text::BODY).color(look.text));
                });
            }
            if let Some(e) = &self.error {
                ui.label(RichText::new(e).size(text::NOTE).color(look.danger));
            }
            let now = ui.input(|i| i.time);
            let copied = self.copied_at.is_some_and(|t| now - t < 2.0);
            if self.copied_at.is_some() && !copied {
                self.copied_at = None;
            } else if copied {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
            }
            // A short window has no room for Copy link next to General access: the footer says
            // where the people added find it instead (mockup 640x480), until Link settings is open.
            // An album shows Copy link only while its link is on (as before step D).
            let note = if kind.general() { fold && !self.link_settings_open } else { self.link.is_none() };
            let (copy, b) = if note {
                let (r, b) =
                    dialog_footer_note(ui, look, if kind == Kind::Drive { DRIVE_SHARED_NOTE } else { SHARED_NOTE }, &["Cancel", "Done"], !self.busy);
                out.note = Some(r);
                (None, b)
            } else {
                let left = secondary_button(look, if copied { "Copied" } else { "Copy link" }).painted_icon(link_icon);
                let (c, b) = dialog_footer_left_with(ui, look, left, &["Cancel", "Done"], !self.busy);
                out.copy = Some(c.rect);
                (Some(c), b)
            };
            out.buttons = b.iter().map(|r| r.rect).collect();
            if copy.is_some_and(|c| c.clicked()) {
                out.event = Some(ShareEvent::CopyLink);
            } else if b[1].clicked() {
                match self.changes() {
                    Some(save) => {
                        self.busy = true;
                        self.error = None;
                        out.event = Some(save);
                    }
                    None => out.event = Some(ShareEvent::Close),
                }
            } else if b[0].clicked() {
                close = true;
            }
        });
        out.dialog = Some(shown.response.rect);
        if self.discard {
            let line = format!("{} won't be saved.", self.summary());
            let (a, rects) = question_dialog(ctx, look, &format!("{id}:discard"), "Discard changes?", &line, "Keep editing", "Discard");
            out.discard = rects;
            match a {
                Confirm::Yes => out.event = Some(ShareEvent::Close),
                Confirm::Cancel => self.discard = false,
                Confirm::Open => {}
            }
        } else if close || (shown.should_close() && out.event.is_none()) {
            // Escape clears the search first (E11); then it closes, asking first if anything changed.
            if esc && !self.search.is_empty() && !close {
                self.search.clear();
            } else if self.loaded {
                self.close_asked(&mut out);
            } else {
                out.event = Some(ShareEvent::Close);
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "share_dialog_tests.rs"]
mod tests;
