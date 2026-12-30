//! The ONE Share window (cards 159, 355): the same in every app. One search over everyone with
//! "Add as" (starts at Can view); "Who has access" lists only people who have it, each with a role
//! menu; people without access show as matches with Add (or "+ name" chips on a small server);
//! a fixed status line says who can open the item; the Link access card holds General access and
//! the public link; the bottom bar has Copy link, "Adding N · Changing N · Removing N", Cancel and
//! Save. With changes, Cancel / Escape / a click outside asks "Discard changes?".
//!
//! This file is the model and its rules; `share_window.rs` draws it. No network here (the design
//! crate has none): the app fetches `GET …/sharing` and `api/users`,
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

use std::collections::BTreeMap;

use super::people_picker::ROW;
use super::{
    Confirm, Look, avatar, chip, drill_row, globe_icon, group_icon, house_dropdown, link_icon, lock_icon, primary_button, question_dialog,
    search_field_painted, search_icon, secondary_button,
};
use crate::Role;
use crate::current::{space, text};
use crate::saved::FOREIGN;
use crate::share_rule::{may_set_general, may_set_person};
use egui::{Color32, CornerRadius, Frame, Margin, Rect, RichText, vec2};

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
    /// Whether the item can have a public link: files only (never folders, albums, notebooks, drives).
    pub fn has_public_link(self) -> bool {
        matches!(self, Kind::Sheet | Kind::Doc | Kind::Slides | Kind::File)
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
/// The top line while the public link is on and saved.
pub const PUBLIC_STATUS: &str = "Public link on: anyone with the link can view, no sign-in";
/// The top line when the switch was turned on but not saved yet.
pub const PUBLIC_STATUS_AFTER_SAVE: &str = "After you press Save, anyone with the link can view it, no sign-in";
/// The top line when the switch was turned off but not saved yet (the link still works until Save).
pub const PUBLIC_OFF_AFTER_SAVE: &str = "The public link stays on until you press Save";
pub const ALBUM_LINK: &str = "Anyone signed in with the link can view";
/// Under the album's link switch while it is on.
pub const ALBUM_LINK_NOTE: &str = "Anyone you send it to signs in here first. Press Save to switch the link on.";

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
    /// Copy [`ShareDialog::link_url`]; with `copy_out::button(ctx, "link", ..)`; the window hears the answer itself.
    CopyLink,
    /// The load failed and "Try again" was pressed: fetch again.
    Retry,
}

/// What one Escape does (a menu that is open closes first, by itself).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EscapeStep {
    ClearedSearch,
    AskedDiscard,
    Close,
}

/// Which of the three lines the status line shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusKind {
    Restricted,
    Group,
    Public,
}

/// The fixed line under the title: who can open the item, in warning colour while the public link is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub kind: StatusKind,
    pub text: String,
    pub warn: bool,
}

/// Where things were drawn (screen rects), for test hooks.
#[derive(Clone, Debug, Default)]
pub struct ShareOut {
    pub event: Option<ShareEvent>,
    pub dialog: Option<Rect>,
    pub search: Option<Rect>,
    /// The "Add as" menu.
    pub add_as: Option<Rect>,
    /// The open "Add as" menu's choices: server word, rect.
    pub add_as_options: Vec<(&'static str, Rect)>,
    /// The status line and its words.
    pub status: Option<Rect>,
    pub status_text: String,
    /// username, Add / Keep button (the row itself when it has none), role menu (empty rect when none), in list order.
    pub rows: Vec<(String, Rect, Rect)>,
    /// The "+ name" chips (small servers), username and rect.
    pub chips: Vec<(String, Rect)>,
    /// The open role menu's choices: username, server word, rect.
    pub options: Vec<(String, &'static str, Rect)>,
    pub general: Option<Rect>,
    /// The open General access menu's choices: server word, rect.
    pub general_options: Vec<(&'static str, Rect)>,
    pub link_settings: Option<Rect>,
    /// The Link access card (not drawn for kinds without any link).
    pub link_card: Option<Rect>,
    /// The public link part (share_public.rs).
    pub extras: super::share_public::ExtrasOut,
    /// Copy link (needs sign-in), in the bottom bar.
    pub copy: Option<Rect>,
    /// What the window says about that copy.
    pub copy_says: Option<(&'static str, Rect)>,
    /// The "They'll see it under Shared with me" line (while someone is being added).
    pub note: Option<Rect>,
    /// Cancel, Save (or Try again / Close while loading).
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
    /// Changes not sent yet, by username.
    pub draft: BTreeMap<String, Pick>,
    /// The role the next person added gets ("Add as"); starts at Can view and stays where you put it.
    pub add_as: Role,
    /// People added in this window, newest first: they sit just under the owner.
    added: Vec<String>,
    /// The list shows its top (the new row) on the next frame.
    scroll_new: bool,
    /// The search box takes the keyboard back on the next frame (after an add).
    refocus: bool,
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
    /// The owner-only public link (files only; `None` elsewhere), see share_public.rs.
    pub public: Option<super::share_public::PublicDraft>,
    /// The item's owner when roles alone can't say (albums: a Manager is [`Role::Owner`] too).
    pub owner: Option<String>,
}

/// Other accounts up to this many also show as "+ name" chips under the list.
pub const CHIPS_UP_TO: usize = 6;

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
            draft: BTreeMap::new(),
            add_as: Role::Viewer,
            added: Vec::new(),
            scroll_new: false,
            refocus: false,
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
            owner: None,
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
        self.people = people;
        self.added.clear();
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

    /// Has access once Save is pressed (the owner always does).
    pub fn ticked(&self, u: &str) -> bool {
        match self.draft.get(u) {
            Some(Pick::Give(_)) => true,
            Some(Pick::Remove) => false,
            None => self.start(u).is_some(),
        }
    }

    /// The role shown in a person's menu; `None` = no access (or marked for removal).
    pub fn shown_role(&self, u: &str) -> Option<Role> {
        match self.draft.get(u) {
            Some(Pick::Give(r)) => Some(*r),
            Some(Pick::Remove) => None,
            None => self.start(u),
        }
    }

    /// May you change this person at all (owner and people above you: no).
    pub fn may_edit(&self, u: &str) -> bool {
        let from = self.start(u);
        !self.is_owner(u) && self.kind.roles().iter().any(|r| Some(*r) != from && may_set_person(self.you, from, Some(*r)).is_ok())
    }

    /// The choices in a person's menu: roles up to yours, and Remove for people who have access
    /// (or who were just added here: Remove takes the add back).
    pub fn choices(&self, u: &str) -> Vec<Option<Role>> {
        let from = self.start(u);
        let mut out: Vec<Option<Role>> =
            self.kind.roles().iter().filter(|r| may_set_person(self.you, from, Some(**r)).is_ok()).map(|r| Some(*r)).collect();
        let removable = if from.is_some() { may_set_person(self.you, from, None).is_ok() } else { self.ticked(u) && !out.is_empty() };
        if removable {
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

    /// The roles "Add as" offers: up to your own, and none at all when you may not share.
    pub fn add_choices(&self) -> Vec<Role> {
        self.kind.roles().iter().copied().filter(|r| may_set_person(self.you, None, Some(*r)).is_ok()).collect()
    }

    /// Whether you can add people (the search box and Add as only show then).
    pub fn can_add(&self) -> bool {
        !self.add_choices().is_empty()
    }

    /// A read-only window: you may not share, so nothing here can be saved.
    pub fn read_only(&self) -> bool {
        self.loaded && !self.can_add()
    }

    /// Picks the "Add as" role (ignored when you may not give it).
    pub fn set_add_as(&mut self, r: Role) {
        if self.add_choices().contains(&r) {
            self.add_as = r;
        }
    }

    /// Gives someone with no access the "Add as" role: they join the list just under the owner as
    /// a New row, the search clears and keeps the keyboard. `false` = nothing happened.
    pub fn add(&mut self, u: &str) -> bool {
        let choices = self.add_choices();
        if choices.is_empty() || self.person(u).is_none() || self.is_owner(u) || self.start(u).is_some() || self.ticked(u) {
            return false;
        }
        let r = if choices.contains(&self.add_as) { self.add_as } else { choices[0] };
        self.draft.insert(u.into(), Pick::Give(r));
        self.added.retain(|a| a != u);
        self.added.insert(0, u.into());
        self.search.clear();
        self.scroll_new = true;
        self.refocus = true;
        true
    }

    /// Enter in the search box: adds the first person without access who matches. No match: nothing.
    pub fn add_first(&mut self) -> bool {
        match self.groups().1.first().map(|&i| self.people[i].username.clone()) {
            Some(u) => self.add(&u),
            None => false,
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
                self.added.retain(|a| a != u);
            }
            (_, Some(r)) => {
                self.draft.insert(u.into(), Pick::Give(r));
                if start.is_none() && !self.added.iter().any(|a| a == u) {
                    self.added.insert(0, u.into());
                }
            }
        }
    }

    /// "Keep" on a row marked "Will be removed": the person stays as they were.
    pub fn keep(&mut self, u: &str) {
        if self.draft.get(u) == Some(&Pick::Remove) {
            self.draft.remove(u);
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

    /// The changes Save sends, or `None` when there are none.
    pub fn changes(&self) -> Option<ShareEvent> {
        if self.read_only() || !self.has_changes() {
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
        self.error = Some(if why == FOREIGN { format!("Not saved: {why}.") } else { why.to_string() });
    }

    /// Copy link was done (`ok`) or the browser refused (the link is then shown to copy by hand).
    pub fn copied(&mut self, ok: bool, now: f64) {
        self.copied_at = ok.then_some(now);
        self.copy_failed = !ok;
    }

    fn matches(p: &SharePerson, q: &str) -> bool {
        q.is_empty() || p.shown().to_lowercase().contains(q) || p.username.to_lowercase().contains(q)
    }

    /// The list, as indexes into `people`: (has access, no access). "Has access" is the owner,
    /// then the people added here (newest first), then the rest by name; people marked for removal
    /// stay in it until Save. "No access" only fills while something is typed. Both follow the search.
    pub fn groups(&self) -> (Vec<usize>, Vec<usize>) {
        let q = self.search.trim().to_lowercase();
        let mut has: Vec<usize> = (0..self.people.len())
            .filter(|&i| {
                let p = &self.people[i];
                Self::matches(p, &q) && (self.start(&p.username).is_some() || self.ticked(&p.username))
            })
            .collect();
        has.sort_by_key(|&i| {
            let p = &self.people[i];
            (!self.is_owner(&p.username), self.added.iter().position(|a| *a == p.username).unwrap_or(usize::MAX), p.shown().to_lowercase())
        });
        let mut none: Vec<usize> = if q.is_empty() {
            Vec::new()
        } else {
            (0..self.people.len())
                .filter(|&i| {
                    let p = &self.people[i];
                    Self::matches(p, &q) && self.start(&p.username).is_none() && !self.ticked(&p.username) && !self.is_owner(&p.username)
                })
                .collect()
        };
        none.sort_by_key(|&i| self.people[i].shown().to_lowercase());
        (has, none)
    }

    /// How many people have access once Save is pressed.
    pub fn access_count(&self) -> usize {
        self.people.iter().filter(|p| self.ticked(&p.username)).count()
    }

    /// "Who has access · 3 people" (only you: "only you").
    pub fn access_line(&self) -> String {
        match self.access_count() {
            1 if self.people.iter().any(|p| p.you && self.ticked(&p.username)) => "Who has access \u{b7} only you".into(),
            1 => "Who has access \u{b7} 1 person".into(),
            n => format!("Who has access \u{b7} {n} people"),
        }
    }

    /// The search box's hint: "Search or add people (25 on this server)".
    pub fn search_hint(&self) -> String {
        format!("Search or add people ({} on this server)", self.people.len())
    }

    /// The "+ name" chips: `Some` (people with no access, by name) only on a small server, where
    /// every other account fits; `None` once there are more than [`CHIPS_UP_TO`].
    pub fn chips(&self) -> Option<Vec<usize>> {
        let others = self.people.iter().filter(|p| !self.is_owner(&p.username)).count();
        if others > CHIPS_UP_TO || !self.can_add() {
            return None;
        }
        let mut v: Vec<usize> = (0..self.people.len())
            .filter(|&i| {
                self.start(&self.people[i].username).is_none() && !self.ticked(&self.people[i].username) && !self.is_owner(&self.people[i].username)
            })
            .collect();
        v.sort_by_key(|&i| self.people[i].shown().to_lowercase());
        Some(v)
    }

    /// The fixed line under the title: who can open the item. The public link wins and is a warning.
    pub fn status(&self) -> Status {
        if let Some(p) = &self.public {
            // The words say what is true NOW: a switch not saved yet says what Save will do (card 355 S4c).
            match (p.start.on, p.now.on) {
                (true, true) => return Status { kind: StatusKind::Public, text: PUBLIC_STATUS.into(), warn: true },
                (false, true) => return Status { kind: StatusKind::Public, text: PUBLIC_STATUS_AFTER_SAVE.into(), warn: true },
                (true, false) => return Status { kind: StatusKind::Public, text: PUBLIC_OFF_AFTER_SAVE.into(), warn: true },
                (false, false) => {}
            }
        }
        match self.link {
            Some(_) if self.kind == Kind::Album => Status { kind: StatusKind::Group, text: ALBUM_LINK.into(), warn: false },
            Some(r) if self.kind.general() => {
                let can = match r {
                    Role::Viewer => "view",
                    Role::Commenter => "comment",
                    _ => "change",
                };
                Status { kind: StatusKind::Group, text: format!("Anyone signed in here with the link can {can}"), warn: false }
            }
            _ => Status { kind: StatusKind::Restricted, text: "Only the people listed below can open it".into(), warn: false },
        }
    }

    /// One Escape: clears the search, else asks "Discard changes?" when something is unsaved, else closes.
    pub fn escape(&mut self) -> EscapeStep {
        if !self.search.is_empty() {
            self.search.clear();
            EscapeStep::ClearedSearch
        } else if self.has_changes() {
            self.discard = true;
            EscapeStep::AskedDiscard
        } else {
            EscapeStep::Close
        }
    }

    fn close_asked(&mut self, out: &mut ShareOut) {
        if self.has_changes() {
            self.discard = true;
        } else {
            out.event = Some(ShareEvent::Close);
        }
    }
}

#[path = "share_window.rs"]
mod window;

#[cfg(test)]
#[path = "share_dialog_tests.rs"]
mod tests;
